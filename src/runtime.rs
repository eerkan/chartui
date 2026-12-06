//! Background threads: WebSocket stream, REST history/catalog/MTF loader, scanner and Spot Basis.

use std::collections::HashSet;
use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::app::{
    App, Candle, KLINE_CAP, LayoutMode, MTF_TIMEFRAMES, Modal, SERIES_CAP, Series, Severity,
    SubPane, TF_1M, TF_1S, TIMEFRAMES, now_ms,
};
use crate::binance::{Client, apply_trades};
use crate::stream;
use crate::t;

const SEC1_LOOKBACK_MS: i64 = 600_000;
const HISTORY_LEN: usize = 600;
const SEC1_STALE_MS: i64 = 5 * 60_000;

/// Application state shared between the UI and the background threads.
pub struct State {
    /// Application state; locked only for short spans
    pub app: Mutex<App>,
    /// Shared REST client; `None` if it cannot be created
    pub client: Option<Client>,
    quit: AtomicBool,
    epoch: AtomicU64,
}

// The application state is large and changes constantly; the `Debug` output shows only the flag
// without entering the lock.
impl fmt::Debug for State {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("State")
            .field("quit", &self.quit.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}

impl State {
    /// A `State` without background threads or a network client: for tests that exercise only the
    /// UI logic (key/mouse handling, lock scoping).
    #[must_use]
    pub const fn detached(app: App) -> Self {
        Self {
            app: Mutex::new(app),
            client: None,
            quit: AtomicBool::new(false),
            epoch: AtomicU64::new(0),
        }
    }

    /// Locks the application state. If the lock is poisoned (another thread panicked while
    /// holding it), the contained state is still used: a UI with working locks is better than a
    /// broken frame.
    pub fn lock(&self) -> MutexGuard<'_, App> {
        self.app
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Has the app been asked to quit?
    pub fn is_quit(&self) -> bool {
        self.quit.load(Ordering::Relaxed)
    }

    /// Flags the request to quit the app; the threads see it and leave their loops.
    pub fn quit(&self) {
        self.quit.store(true, Ordering::Relaxed);
    }

    /// Counts how many times the WebSocket connection has been established (history is refreshed
    /// on reconnect).
    pub fn epoch(&self) -> u64 {
        self.epoch.load(Ordering::Relaxed)
    }

    /// Increments the connection counter by one.
    pub fn bump_epoch(&self) {
        self.epoch.fetch_add(1, Ordering::Relaxed);
    }
}

/// Starts the background threads with the default symbols and returns the shared state.
pub fn spawn() -> Arc<State> {
    spawn_with_app(App::new())
}

/// Starts the background threads with the given state and returns the shared state.
pub fn spawn_with_app(app: App) -> Arc<State> {
    let client = Client::new().ok();
    let state = Arc::new(State {
        app: Mutex::new(app),
        client,
        quit: AtomicBool::new(false),
        epoch: AtomicU64::new(0),
    });
    if state.client.is_none() {
        state
            .lock()
            .data_fail(t!("Could not build HTTP client; live stream only"));
    }

    let ws = Arc::clone(&state);
    spawn_thread("chartui-ws", move || stream::ws_loop(&ws));
    let hist = Arc::clone(&state);
    spawn_thread("chartui-history", move || history_loop(&hist));
    let poll = Arc::clone(&state);
    spawn_thread("chartui-poll", move || poll_loop(&poll));
    state
}

fn spawn_thread(name: &str, f: impl FnOnce() + Send + 'static) {
    if let Err(e) = std::thread::Builder::new().name(name.to_string()).spawn(f) {
        eprintln!("{}", t!("could not spawn thread ({}): {}", name, e));
    }
}

fn needs_load(app: &App, pair: &str, tf: usize) -> bool {
    let now = now_ms();
    let Some(s) = app.series_by_pair(pair, tf) else {
        return true;
    };
    if s.loading {
        return now - s.load_started > 20_000;
    }
    let retry_at = s.last_attempt + if s.error.is_some() { 4_000 } else { 0 };
    if !s.loaded {
        return now >= retry_at;
    }
    // The history range is static: it is excluded from periodic refreshing and reconnect refreshes
    if s.range.is_some() {
        return false;
    }
    if tf == TF_1S {
        return s
            .candles
            .last()
            .is_none_or(|c| now - c.open_time > SEC1_STALE_MS);
    }
    now >= retry_at && now - s.fetched_at > refresh_ms(TIMEFRAMES[tf].ms)
}

const fn refresh_ms(tf_ms: i64) -> i64 {
    match tf_ms {
        60_000 | 300_000 => 15_000,
        900_000 | 1_800_000 | 3_600_000 => 30_000,
        _ => 120_000,
    }
}

fn preload_order(app: &App) -> Vec<(String, usize)> {
    let mut order = Vec::new();
    let n = app.symbols.len();
    for d in 0..n {
        let sym = (app.symbol + d) % n;
        let pair = app.symbols[sym].pair.clone();
        let mut tfs: Vec<usize> = (0..TIMEFRAMES.len()).filter(|t| *t != TF_1S).collect();
        tfs.sort_by_key(|t| (*t != TF_1M, *t != app.timeframe, t.abs_diff(app.timeframe)));
        order.extend(tfs.into_iter().map(|t| (pair.clone(), t)));
    }
    order
}

fn load_series(state: &State, client: &Client, pair: &str, tf: usize) {
    let is_1s = tf == TF_1S;
    let range = {
        let mut app = state.lock();
        let s = app.series_mut_by_pair(pair, tf);
        s.loading = true;
        s.load_started = now_ms();
        s.last_attempt = s.load_started;
        s.range
    };
    let started = Instant::now();
    let result: anyhow::Result<(Vec<Candle>, Option<u64>)> = match range {
        // History range: the requested window is fetched instead of the live tail
        Some((start_ms, end_ms)) => client
            .klines_range(
                pair,
                TIMEFRAMES[tf].interval.unwrap_or_default(),
                start_ms,
                end_ms,
                TIMEFRAMES[tf].ms,
            )
            .map(|candles| (candles, None)),
        None if is_1s => client
            .agg_trades_since(pair, now_ms() - SEC1_LOOKBACK_MS)
            .map(|trades| {
                let mut fresh = Series::default();
                apply_trades(&mut fresh, &trades, now_ms(), SERIES_CAP);
                (fresh.candles, fresh.last_id)
            }),
        None => client
            .klines(
                pair,
                TIMEFRAMES[tf].interval.unwrap_or_default(),
                HISTORY_LEN,
            )
            .map(|candles| (candles, None)),
    };
    let took_ms = started.elapsed().as_millis() as u64;

    let mut app = state.lock();
    let is_current = app.info().pair == pair && app.timeframe == tf;
    let failure: Option<String> = {
        let s = app.series_mut_by_pair(pair, tf);
        s.loading = false;
        match result {
            Ok((candles, _)) if range.is_some() => {
                s.error = None;
                s.last_id = None;
                if candles.is_empty() {
                    // No candles in these dates (pre-listing or future): back to live data
                    s.range = None;
                    s.loaded = false;
                    s.last_attempt = 0;
                    Some(t!("No candles in this date range; back to live data").to_string())
                } else {
                    // The range replaces the whole series; the live stream does not write to it
                    s.loaded = true;
                    s.fetched_at = now_ms();
                    s.candles = candles;
                    None
                }
            }
            Ok((candles, last_id)) => {
                s.error = None;
                s.loaded = true;
                s.fetched_at = now_ms();
                // If older candles are already loaded, keep them and append the fresh ones at
                // the end
                if !is_1s
                    && !candles.is_empty()
                    && !s.candles.is_empty()
                    && s.candles[0].open_time < candles[0].open_time
                {
                    let cut = candles[0].open_time;
                    s.candles.retain(|c| c.open_time < cut);
                    s.candles.extend(candles);
                    if s.candles.len() > KLINE_CAP {
                        let drop_n = s.candles.len() - KLINE_CAP;
                        s.candles.drain(0..drop_n);
                    }
                } else {
                    s.candles = candles;
                }
                s.last_id = last_id;
                None
            }
            Err(e) => {
                let reason = crate::binance::short_error(&e);
                s.error = Some(reason.clone());
                Some(t!("Could not fetch data: {}", reason))
            }
        }
    };
    match failure {
        None => {
            app.data_ok();
            app.latency_ms.get_or_insert(took_ms);
        }
        Some(text) if is_current => {
            app.view.fit_pending = false;
            app.data_fail(text);
        }
        Some(text) => {
            app.view.fit_pending = false;
            app.last_error = Some((text, now_ms()));
        }
    }
}

/// Delay after the failed attempt number `attempt`: starts at 2 seconds, saturates at 60 seconds.
fn retry_delay(attempt: u32) -> Duration {
    Duration::from_secs(2u64.saturating_pow(attempt.min(6))).min(Duration::from_secs(60))
}

fn history_loop(state: &Arc<State>) {
    let mut seen_gen = 0;
    let mut seen_epoch = state.epoch();
    let mut resync_epoch = seen_epoch;
    let mut resynced: HashSet<(String, usize)> = HashSet::new();
    let mut clock_synced = false;
    let mut catalog_loaded = false;
    let mut catalog_failures: u32 = 0;
    let mut catalog_retry_at = Instant::now();

    loop {
        std::thread::sleep(Duration::from_millis(120));
        if state.is_quit() {
            return;
        }
        let Some(client) = state.client.clone() else {
            std::thread::sleep(Duration::from_secs(1));
            continue;
        };

        let (generation, primary, split_missing, want_older) = {
            let app = state.lock();
            let primary = app.key();
            let want_older = app
                .series_by_pair(&primary.0, primary.1)
                .is_some_and(|s| s.want_older && !s.loading && !s.reached_start);
            let missing = match app.view.layout {
                LayoutMode::Mtf4 => MTF_TIMEFRAMES
                    .iter()
                    .map(|&tf| (primary.0.clone(), tf))
                    .find(|(p, tf)| needs_load(&app, p, *tf)),
                LayoutMode::Split2 | LayoutMode::Grid4 => {
                    let panes = if app.view.layout == LayoutMode::Split2 {
                        2
                    } else {
                        4
                    };
                    app.visible_symbols(panes)
                        .into_iter()
                        .map(|i| (app.symbols[i].pair.clone(), app.timeframe))
                        .find(|(p, tf)| needs_load(&app, p, *tf))
                }
                LayoutMode::Single => None,
            };
            (app.generation, primary, missing, want_older)
        };
        let epoch = state.epoch();

        // 0) Unlimited history panning: fetch an older candle slice
        if want_older && primary.1 != TF_1S {
            load_older(state, &client, &primary.0, primary.1);
            continue;
        }

        // 1) The selected (and split / MTF) series
        let needed_primary =
            generation != seen_gen || needs_load(&state.lock(), &primary.0, primary.1);
        if needed_primary {
            seen_gen = generation;
            if !clock_synced {
                clock_synced = sync_clock(state, &client);
            }
            load_series(state, &client, &primary.0, primary.1);
            continue;
        }
        if let Some((pair, tf)) = split_missing {
            load_series(state, &client, &pair, tf);
            continue;
        }

        // 1b) Catalog (522+ USDT-M perpetual contracts). A failed attempt is retried with backoff;
        // otherwise a single network glitch at startup would confine the search to the built-in
        // list for the whole session.
        if !catalog_loaded && Instant::now() >= catalog_retry_at {
            match client.exchange_info() {
                Ok(cat) if !cat.is_empty() => {
                    state.lock().set_catalog(cat);
                    catalog_loaded = true;
                }
                _ => {
                    catalog_failures = catalog_failures.saturating_add(1);
                    catalog_retry_at = Instant::now() + retry_delay(catalog_failures);
                }
            }
        }

        // 2) The WS reconnected: refresh
        if epoch != seen_epoch {
            if resync_epoch != epoch {
                resync_epoch = epoch;
                resynced.clear();
            }
            let pick = pick_resync(&state.lock(), &resynced);
            match pick {
                Some((p, t)) => {
                    load_series(state, &client, &p, t);
                    resynced.insert((p, t));
                    std::thread::sleep(Duration::from_millis(150));
                }
                None => seen_epoch = epoch,
            }
            continue;
        }

        // 3) Preloading
        let pick = {
            let app = state.lock();
            preload_order(&app).into_iter().find(|(p, t)| {
                app.series_by_pair(p, *t)
                    .is_none_or(|s| !s.loaded && !s.loading)
            })
        };
        if let Some((p, t)) = pick {
            load_series(state, &client, &p, t);
            std::thread::sleep(Duration::from_millis(250));
        } else {
            std::thread::sleep(Duration::from_millis(400));
        }
    }
}

fn pick_resync(app: &App, done: &HashSet<(String, usize)>) -> Option<(String, usize)> {
    let order = preload_order(app);
    let rank = |k: &(String, usize)| order.iter().position(|o| o == k).unwrap_or(usize::MAX);
    app.series
        .iter()
        .filter(|(k, s)| k.1 != TF_1S && s.loaded && s.range.is_none() && !done.contains(*k))
        .map(|(k, _)| k.clone())
        .min_by_key(|k| rank(k))
}

fn sync_clock(state: &State, client: &Client) -> bool {
    match client.server_time() {
        Ok(t) if t > 0 => {
            let mut app = state.lock();
            if app.last_data == 0 {
                app.clock_offset = t - now_ms();
            }
            true
        }
        _ => false,
    }
}

/// Downloads the 500 candles preceding the oldest candle of the selected series and prepends them
/// (the offset stays fixed relative to the right edge).
fn load_older(state: &State, client: &Client, pair: &str, tf: usize) {
    let oldest_ms = {
        let mut app = state.lock();
        let s = app.series_mut_by_pair(pair, tf);
        s.want_older = false;
        s.loading = true;
        s.load_started = now_ms();
        s.candles.first().map(|c| c.open_time)
    };
    let Some(oldest) = oldest_ms else {
        state.lock().series_mut_by_pair(pair, tf).loading = false;
        return;
    };
    let interval = TIMEFRAMES[tf].interval.unwrap_or_default();
    let res = client.klines_before(pair, interval, oldest - 1, 500);
    let mut app = state.lock();
    let added = {
        let s = app.series_mut_by_pair(pair, tf);
        s.loading = false;
        match res {
            Ok(mut older) => {
                older.retain(|c| c.open_time < oldest);
                let n = older.len();
                if n < 50 {
                    s.reached_start = true;
                }
                if n > 0 {
                    older.append(&mut s.candles);
                    if older.len() > KLINE_CAP {
                        let drop_n = older.len() - KLINE_CAP;
                        older.drain(0..drop_n);
                        s.reached_start = true;
                    }
                    s.candles = older;
                }
                n
            }
            Err(_) => 0,
        }
    };
    if added > 0 {
        app.toast(Severity::Info, t!("+{} older candle{:p} loaded", added));
    }
}

// ---- REST base data -----------------------------------------------------------------

#[derive(Debug, Default, PartialEq, Eq)]
struct Plan {
    tickers: Vec<String>,
    book: Option<String>,
    tape: Option<String>,
    funding: Vec<String>,
    oi: Vec<String>,
    ls: Vec<String>,
    spot: Option<String>,
    exchanges: Option<String>,
    scanner: bool,
    trades_1s: Option<String>,
    /// Top Trader L/S + taker buy/sell flow (shares the same timer)
    extra: Option<String>,
    /// `(pair, period)` — only while the OI sub-pane is open
    oi_hist: Option<(String, String)>,
    funding_hist: Option<String>,
    /// Wide order book for the depth chart — only while the window is open
    depth: Option<String>,
    /// Read-only real account — when a key is defined and the Portfolio is open
    account: bool,
}

/// How often the scanner refreshes while the radar is open (movement between snapshots is
/// measured)
const RADAR_SCAN_MS: i64 = 8_000;
const SCAN_OPEN_MS: i64 = 25_000;
const EXTRA_REFRESH_MS: i64 = 60_000;
const HIST_REFRESH_MS: i64 = 30_000;
const FUNDING_HIST_MS: i64 = 600_000;
const DEPTH_MS: i64 = 5_000;
const ACCOUNT_MS: i64 = 15_000;
/// How long to wait before retrying when data is missing or the last request failed
const RETRY_DELAY_MS: i64 = 15_000;

/// Candles of symbols that received no trades for longer than this span are fed from the REST
/// price summary.
const REST_FEED_STALE_MS: i64 = 3_000;

/// Converts an account query error into a short, understandable reason for the user.
fn account_error(err: &anyhow::Error) -> String {
    let text = err.to_string();
    if text.contains("HTTP 401") || text.contains("HTTP 403") {
        t!("key rejected (permissions or IP restriction)").to_string()
    } else if text.contains("HTTP 400") {
        t!("request parameters/signature rejected").to_string()
    } else if text.contains("HTTP 429") || text.contains("HTTP 418") {
        t!("rate limit exceeded — wait a while").to_string()
    } else {
        crate::binance::describe(&text)
    }
}

fn plan(app: &App, tick: u64) -> Plan {
    plan_with(app, tick, crate::binance::api_keys().is_some())
}

/// `keys`: whether read-only account keys are defined (checked in tests independently of the
/// environment variable)
fn plan_with(app: &App, tick: u64, keys: bool) -> Plan {
    let now = now_ms();
    let online = app.ws_online;
    let sel = app.symbol;
    let sel_pair = app.symbols[sel].pair.clone();

    let baseline = tick == 1 || tick.is_multiple_of(5);
    let tickers: Vec<String> = app
        .symbols
        .iter()
        .enumerate()
        .filter(|&(i, _)| {
            baseline || !app.tickers[i].ready() || (!online && (i == sel || tick % 3 == 1))
        })
        .map(|(_, s)| s.pair.clone())
        .collect();

    let every_other = tick % 2 == 1;
    let book_stale = now - app.books[sel].updated > 10_000;
    let book = (every_other && (!online || book_stale)).then(|| sel_pair.clone());

    let tape_stale = app.tape[sel].front().is_none_or(|t| now - t.ts > 10_000);
    let tape = (every_other && (!online || app.tape[sel].is_empty())).then(|| sel_pair.clone());

    let funding_missing = app.tickers.iter().any(|t| t.funding.is_none());
    let funding =
        if tick == 1 || tick.is_multiple_of(60) || (funding_missing && tick.is_multiple_of(5)) {
            app.pairs()
        } else {
            Vec::new()
        };

    let oi_missing = app.meta[sel].open_interest.is_none();
    let oi = if tick == 1 || tick.is_multiple_of(30) || (oi_missing && tick % 4 == 1) {
        vec![sel_pair.clone()]
    } else {
        Vec::new()
    };

    let ls_missing = app.meta[sel].ls_ratio.is_none();
    let ls = if tick == 1 || tick.is_multiple_of(60) || (ls_missing && tick % 6 == 1) {
        vec![sel_pair.clone()]
    } else {
        Vec::new()
    };

    // Spot price (Basis): every 10 seconds, or when missing
    let spot_missing = app.meta[sel].spot_price.is_none();
    let spot = (tick == 1 || tick.is_multiple_of(10) || (spot_missing && tick % 5 == 2))
        .then(|| sel_pair.clone());

    // Scanner / Heatmap: when the window is open or a refresh was requested.
    // The Anomaly Radar refreshes more often because it compares consecutive snapshots.
    let radar_open = matches!(app.modal, Modal::Radar { .. });
    let scan_open = matches!(
        app.modal,
        Modal::Scanner { .. } | Modal::Heatmap { .. } | Modal::FundingHist
    );
    let scan_stale = now - app.scanner_updated
        > if radar_open {
            RADAR_SCAN_MS
        } else {
            SCAN_OPEN_MS
        };
    let scanner = app.scanner_requested || ((scan_open || radar_open) && scan_stale);

    // Multi-exchange (Bybit / OKX): when the window is open or on request
    let ex_open = matches!(app.modal, Modal::Exchanges);
    let exchanges = (app.exchanges_requested
        || (ex_open && now - app.meta[sel].exchanges.updated > 15_000))
        .then(|| sel_pair.clone());

    // Top Trader L/S and taker flow: try every 15 seconds when missing, refresh every minute
    // when full
    let m = &app.meta[sel];
    let extra_age = now.saturating_sub(m.extra_updated);
    let extra_missing = m.top_long_ratio.is_none() || m.taker_buy_sell.is_none();
    let extra = (app.extra_meta_requested
        || (extra_missing && extra_age >= RETRY_DELAY_MS)
        || extra_age >= EXTRA_REFRESH_MS)
        .then(|| sel_pair.clone());

    // OI history only while the sub-pane is visible; refetched when the period changes or the
    // data is missing
    let oi_period = app.oi_hist_period();
    let hist_age = now.saturating_sub(m.hist_updated);
    let oi_needs = m.oi_hist.is_empty() || m.oi_hist_period != oi_period;
    let oi_hist = (app.view.sub_pane == SubPane::Oi
        && (app.extra_meta_requested
            || (oi_needs && hist_age >= RETRY_DELAY_MS)
            || hist_age >= HIST_REFRESH_MS))
        .then(|| (sel_pair.clone(), oi_period.to_string()));

    // Funding history: while the window is open; every 15 seconds without data, every 10 minutes
    // with data
    let funding_open = matches!(app.modal, Modal::FundingHist);
    let fh_age = now.saturating_sub(m.funding_hist_updated);
    let funding_hist = (funding_open
        && (app.extra_meta_requested
            || (m.funding_hist.is_empty() && fh_age >= RETRY_DELAY_MS)
            || fh_age >= FUNDING_HIST_MS))
        .then(|| sel_pair.clone());

    // Depth chart: every 5 seconds while the window is open
    let depth_open = matches!(app.modal, Modal::DepthChart);
    let depth = (app.depth_requested || (depth_open && now - app.depth_chart.updated > DEPTH_MS))
        .then(|| sel_pair.clone());

    // Read-only account: every 15 seconds while a key is defined and the Portfolio is open.
    // After one error it is not retried automatically; it tries when explicitly requested.
    let portfolio_open = matches!(app.modal, Modal::Portfolio { .. });
    let account_ok = app.live_account.as_ref().is_none_or(|a| a.error.is_none());
    let account_age = now.saturating_sub(app.live_account.as_ref().map_or(0, |a| a.updated));
    let account =
        app.account_requested || (portfolio_open && account_ok && keys && account_age > ACCOUNT_MS);

    let trades_1s =
        (app.timeframe == TF_1S && (!online || (tape_stale && every_other))).then_some(sel_pair);

    Plan {
        tickers,
        book,
        tape,
        funding,
        oi,
        ls,
        spot,
        exchanges,
        scanner,
        trades_1s,
        extra,
        oi_hist,
        funding_hist,
        depth,
        account,
    }
}

fn poll_once(state: &State, client: &Client, tick: u64) {
    let plan = plan(&state.lock(), tick);

    for pair in plan.tickers {
        match client.ticker24h(&pair) {
            Ok(t) => {
                let price = t.price;
                let mut app = state.lock();
                if let Some(i) = app.symbol_index(&pair) {
                    app.apply_ticker(i, t);
                    // The REST summary can lag seconds behind the last stream trade; writing that
                    // price into the candles while fresh trades exist pulls the last candle back.
                    // Candles are fed from REST only while the stream is down or the symbol has
                    // gone without trades.
                    if app.rest_feed_needed(i, REST_FEED_STALE_MS) {
                        app.feed_price(i, price);
                    }
                }
            }
            Err(e) => state.lock().data_fail(t!(
                "Could not fetch ticker: {}",
                crate::binance::describe(&e.to_string())
            )),
        }
    }
    if let Some(pair) = plan.book {
        match client.depth(&pair, 20) {
            Ok((bids, asks)) => {
                let mut app = state.lock();
                if let Some(i) = app.symbol_index(&pair) {
                    app.set_book(i, bids, asks);
                }
            }
            Err(e) => state.lock().data_fail(t!(
                "Could not fetch order book: {}",
                crate::binance::describe(&e.to_string())
            )),
        }
    }
    if let Some(pair) = plan.tape
        && let Ok(trades) = client.recent_trades(&pair, 40)
    {
        let mut app = state.lock();
        if let Some(i) = app.symbol_index(&pair) {
            app.merge_tape(i, &trades);
        }
    }
    for pair in plan.funding {
        match client.premium_index(&pair) {
            Ok((mark, rate, next)) => {
                let mut app = state.lock();
                if let Some(i) = app.symbol_index(&pair) {
                    app.set_mark(i, mark, rate, next);
                }
            }
            Err(e) => state.lock().data_fail(t!(
                "Could not fetch funding: {}",
                crate::binance::describe(&e.to_string())
            )),
        }
    }
    for pair in plan.oi {
        if let Ok(oi) = client.open_interest(&pair) {
            let mut app = state.lock();
            if let Some(i) = app.symbol_index(&pair) {
                app.set_open_interest(i, oi);
            }
        }
    }
    for pair in plan.ls {
        if let Ok((l, s, r)) = client.long_short_ratio(&pair) {
            let mut app = state.lock();
            if let Some(i) = app.symbol_index(&pair) {
                app.set_long_short(i, l, s, r);
            }
        }
    }
    if let Some(pair) = plan.spot
        && let Ok(p) = client.spot_price(&pair)
    {
        let mut app = state.lock();
        if let Some(i) = app.symbol_index(&pair) {
            app.set_spot_price(i, p);
        }
    }
    if let Some(pair) = plan.exchanges {
        let bybit = client.bybit_quote(&pair).ok();
        let okx = client.okx_quote(&pair).ok();
        let mut app = state.lock();
        app.exchanges_requested = false;
        if let Some(i) = app.symbol_index(&pair) {
            app.set_exchanges(i, bybit, okx);
        }
    }
    if plan.scanner {
        let catalog = state.lock().catalog.clone();
        match client.scanner_snapshot(&catalog) {
            Ok(rows) => {
                let mut app = state.lock();
                let now = now_ms();
                app.apply_scanner_snapshot(rows, now);
            }
            Err(e) => {
                let mut app = state.lock();
                app.scanner_requested = false;
                app.data_fail(t!(
                    "Could not fetch scanner data: {}",
                    crate::binance::describe(&e.to_string())
                ));
            }
        }
    }
    if let Some(pair) = plan.extra {
        let top = client.top_trader_ratio(&pair).ok();
        let taker = client.taker_flow(&pair).ok();
        let mut app = state.lock();
        app.extra_meta_requested = false;
        if let Some(i) = app.symbol_index(&pair) {
            if top.is_some() || taker.is_some() {
                app.set_extra_meta(i, top, taker, None, None);
            } else {
                app.meta[i].extra_updated = now_ms();
            }
        }
    }
    if let Some((pair, period)) = plan.oi_hist {
        let res = client.oi_history(&pair, &period, 200);
        let mut app = state.lock();
        app.extra_meta_requested = false;
        if let Some(i) = app.symbol_index(&pair) {
            match res {
                Ok(hist) => app.set_extra_meta(i, None, None, Some((&period, hist)), None),
                Err(_) => app.meta[i].hist_updated = now_ms(),
            }
        }
    }
    if let Some(pair) = plan.funding_hist {
        let res = client.funding_history(&pair, 30);
        let mut app = state.lock();
        app.extra_meta_requested = false;
        if let Some(i) = app.symbol_index(&pair) {
            match res {
                Ok(hist) => app.set_extra_meta(i, None, None, None, Some(hist)),
                Err(_) => app.meta[i].funding_hist_updated = now_ms(),
            }
        }
    }
    if let Some(pair) = plan.depth {
        let res = client.depth(&pair, 500);
        let mut app = state.lock();
        app.depth_requested = false;
        match res {
            Ok((bids, asks)) => app.set_depth_chart(bids, asks),
            Err(e) => {
                app.depth_chart.updated = now_ms();
                app.toast(
                    Severity::Error,
                    t!(
                        "Could not fetch depth: {}",
                        crate::binance::describe(&e.to_string())
                    ),
                );
            }
        }
    }
    if plan.account {
        match crate::binance::api_keys() {
            Some((key, secret)) => match client.account_snapshot(&key, &secret) {
                Ok(acct) => state.lock().set_live_account(acct),
                Err(e) => {
                    let reason = account_error(&e);
                    let mut app = state.lock();
                    app.fail_live_account(reason.clone());
                    app.toast(
                        Severity::Error,
                        t!("Could not read live account: {}", reason),
                    );
                }
            },
            None => state.lock().account_requested = false,
        }
    }
    if let Some(pair) = plan.trades_1s {
        poll_trades(state, client, &pair);
    }
}

fn poll_loop(state: &Arc<State>) {
    let mut tick: u64 = 0;
    loop {
        if let Some(client) = state.client.clone() {
            tick += 1;
            poll_once(state, &client, tick);
        }
        for _ in 0..10 {
            std::thread::sleep(Duration::from_millis(100));
            if state.is_quit() {
                return;
            }
        }
    }
}

fn poll_trades(state: &State, client: &Client, pair: &str) {
    let now = now_ms();
    let last_id = {
        let mut app = state.lock();
        let s = app.series_mut_by_pair(pair, TF_1S);
        if s.candles
            .last()
            .is_none_or(|c| now - c.open_time > SEC1_STALE_MS)
            && !s.loading
        {
            s.candles.clear();
            s.last_id = None;
        }
        s.last_id
    };
    let result = match last_id {
        Some(id) => client.agg_trades_from(pair, id.wrapping_add(1)),
        None => client.agg_trades_since(pair, now - SEC1_LOOKBACK_MS),
    };
    match result {
        Ok(trades) => {
            let mut app = state.lock();
            let s = app.series_mut_by_pair(pair, TF_1S);
            s.loaded = true;
            s.fetched_at = now_ms();
            apply_trades(s, &trades, now_ms(), SERIES_CAP);
            app.data_ok();
        }
        Err(e) => state.lock().data_fail(t!(
            "Could not fetch trades: {}",
            crate::binance::describe(&e.to_string())
        )),
    }
}

// The load planner (`plan_with`, `preload_order`) and the refresh windows are private internals;
// that is why their tests stay next to the code. For public API tests see under `tests/`.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preload_starts_with_1m_then_selected() {
        let mut app = App::new();
        app.timeframe = 1; // 1d
        let order = preload_order(&app);
        assert_eq!(order.len(), app.symbols.len() * (TIMEFRAMES.len() - 1));
        assert_eq!(order[0], ("BTCUSDT".to_string(), TF_1M));
        assert_eq!(order[1], ("BTCUSDT".to_string(), 1));
        assert!(!order.iter().any(|(_, t)| *t == TF_1S));
    }

    fn wired_app() -> App {
        let mut app = App::new();
        let now = now_ms();
        app.last_data = now;
        app.ws_online = true;
        let fresh = crate::binance::Trade {
            id: 1,
            price: 1.0,
            qty: 1.0,
            quote_qty: 1.0,
            ts: now,
            sell: false,
        };
        for i in 0..app.symbols.len() {
            app.tickers[i].updated = now;
            app.tickers[i].funding = Some(0.0001);
            app.books[i].updated = now;
            app.tape[i].push_front(fresh);
            app.meta[i].open_interest = Some(10_000.0);
            app.meta[i].ls_ratio = Some(1.5);
            app.meta[i].spot_price = Some(60_000.0);
            app.meta[i].top_long_ratio = Some(0.6);
            app.meta[i].taker_buy_sell = Some(1.1);
            app.meta[i].extra_updated = now;
            app.meta[i].hist_updated = now;
            app.meta[i].funding_hist_updated = now;
            app.meta[i].oi_hist = vec![crate::app::OiPoint {
                ts: now,
                oi: 10_000.0,
                oi_val: 0.0,
            }];
        }
        app
    }

    #[test]
    fn plan_schedules_spot_scanner_oi_and_ls() {
        let mut app = wired_app();
        let first = plan_with(&app, 1, false);
        assert_eq!(first.spot, Some("BTCUSDT".to_string()));
        assert!(!first.scanner);
        assert!(!first.account);

        app.scanner_requested = true;
        assert!(plan_with(&app, 2, false).scanner);
    }

    #[test]
    fn plan_gates_new_streams_on_their_windows() {
        let mut app = wired_app();

        // While no relevant window/sub-pane is open, none of the new streams is scheduled
        let idle = plan_with(&app, 2, false);
        assert!(idle.extra.is_none() && idle.oi_hist.is_none() && idle.funding_hist.is_none());
        assert!(idle.depth.is_none() && !idle.account);

        // Fresh data is refetched only once its span has elapsed
        app.meta[0].extra_updated = now_ms() - 1_000;
        assert!(plan_with(&app, 4, false).extra.is_none());

        // OI history only while the OI sub-pane is selected
        app.view.sub_pane = SubPane::Cvd;
        app.meta[0].oi_hist_period = "1h".into();
        assert!(plan_with(&app, 5, false).oi_hist.is_none());
        app.view.sub_pane = SubPane::Oi;
        // Period mismatch but the last attempt is fresh: not requested before the backoff interval
        // elapses
        assert!(plan_with(&app, 6, false).oi_hist.is_none());
        app.meta[0].hist_updated = now_ms() - RETRY_DELAY_MS;
        let due = plan_with(&app, 7, false).oi_hist;
        assert_eq!(
            due.as_ref().map(|(_, p)| p.as_str()),
            Some("5m"),
            "5m OI history for the 1m timeframe"
        );
        // Matching and fresh: not refetched
        app.meta[0].oi_hist_period = "5m".into();
        app.meta[0].hist_updated = now_ms() - 1_000;
        assert!(plan_with(&app, 8, false).oi_hist.is_none());
        // Refreshed once the 30 seconds have elapsed
        app.meta[0].hist_updated = now_ms() - HIST_REFRESH_MS;
        assert!(plan_with(&app, 9, false).oi_hist.is_some());
        app.view.sub_pane = SubPane::None;

        // Depth and funding history only while their own windows are open
        app.modal = Modal::DepthChart;
        app.depth_requested = true;
        assert!(plan_with(&app, 10, false).depth.is_some());
        app.depth_requested = false;
        app.depth_chart.updated = now_ms();
        assert!(plan_with(&app, 11, false).depth.is_none());
        app.modal = Modal::FundingHist;
        app.meta[0].funding_hist.clear();
        app.meta[0].funding_hist_updated = now_ms() - RETRY_DELAY_MS;
        assert!(plan_with(&app, 12, false).funding_hist.is_some());
        assert!(
            plan_with(&app, 12, false).scanner,
            "the scanner is fetched for market breadth too"
        );
    }

    #[test]
    fn missing_data_backs_off_after_a_failed_attempt() {
        let mut app = wired_app();
        app.meta[0].top_long_ratio = None;
        app.meta[0].taker_buy_sell = None;
        app.meta[0].extra_updated = now_ms() - 60_000;
        assert!(
            plan_with(&app, 20, false).extra.is_some(),
            "missing and the attempt is old: fetched"
        );

        // The request failed → the timestamp was set to now: not requested until 15 seconds pass
        app.meta[0].extra_updated = now_ms() - 5_000;
        assert!(
            plan_with(&app, 21, false).extra.is_none(),
            "not requested on every round after a failure"
        );
        app.meta[0].extra_updated = now_ms() - RETRY_DELAY_MS;
        assert!(
            plan_with(&app, 22, false).extra.is_some(),
            "retried once the backoff interval has passed"
        );

        // When explicitly requested (the r key) the interval is not awaited
        app.meta[0].extra_updated = now_ms();
        app.extra_meta_requested = true;
        assert!(plan_with(&app, 23, false).extra.is_some());
    }

    #[test]
    fn range_series_is_never_refreshed_or_resynced() {
        let mut app = App::new();
        let pair = app.info().pair.clone();
        let s = app.series_mut_by_pair(&pair, TF_1M);
        s.loaded = true;
        // A very old fetch: a live series would be refreshed because of this
        s.fetched_at = 0;
        s.range = Some((1_000, 2_000));
        assert!(!needs_load(&app, &pair, TF_1M));
        assert!(pick_resync(&app, &HashSet::new()).is_none());

        // Once the range is closed the series returns to the normal flow
        app.series_mut_by_pair(&pair, TF_1M).range = None;
        assert!(needs_load(&app, &pair, TF_1M));
    }

    #[test]
    fn plan_schedules_read_only_account_only_with_keys_and_portfolio() {
        let mut app = wired_app();

        // Without a key no account query is made, even with the Portfolio open
        app.modal = Modal::Portfolio { cursor: 0 };
        assert!(!plan_with(&app, 11, false).account);

        // Key present but Portfolio closed: only when explicitly requested
        app.modal = Modal::None;
        assert!(!plan_with(&app, 12, true).account);
        app.account_requested = true;
        assert!(plan_with(&app, 13, true).account);

        // Portfolio open + key present + data older than 15 seconds
        app.account_requested = false;
        app.modal = Modal::Portfolio { cursor: 0 };
        assert!(plan_with(&app, 14, true).account);
        app.live_account = Some(crate::app::LiveAccount {
            updated: now_ms(),
            ..Default::default()
        });
        assert!(
            !plan_with(&app, 15, true).account,
            "a fresh account is not fetched again"
        );

        // After one error it does not try automatically; it tries when explicitly requested
        app.live_account.as_mut().unwrap().updated = now_ms() - 60_000;
        app.live_account.as_mut().unwrap().error = Some("x".into());
        assert!(!plan_with(&app, 16, true).account);
        app.account_requested = true;
        assert!(plan_with(&app, 17, true).account);
    }
}
