//! Application state: market data, dynamic symbol list, scanner, drawings, alerts, and positions.

mod account;
mod alerts;
mod backtest;
mod daterange;
mod enums;
mod feed;
mod format;
mod market;
mod merge;
mod position;
mod replay;
mod scanner;
mod symbol;
mod timeframe;
mod units;
mod view;

pub use account::{LiveAccount, LivePosition};
pub use alerts::{Alert, AlertKind, AlertNotice, AlertOptions};
pub use daterange::{
    ParsedDate, RangePlan, fmt_date, fmt_datetime, fmt_plan, fmt_span, parse_datetime, plan_range,
    resolve_range, year_start_ms,
};
use enums::TOAST_TTL_MS;
pub use enums::{ChartMode, LayoutMode, NameError, PriceChart, Severity, Side, SubPane, Toast};
pub use format::{
    arrow, date_pattern, date_time_pattern, fmt_duration, fmt_pct, fmt_pct_dec, fmt_price, fmt_qty,
    fmt_vol, full_date_pattern,
};
pub use market::{
    BOOK_GROUPS, Candle, DepthSnapshot, ExchangeQuotes, FundingPoint, KLINE_CAP, LIQ_CAP, Level,
    Liquidation, MarketMeta, OiPoint, OrderBook, RadarEvent, SERIES_CAP, Series, TAPE_CAP, Ticker,
    book_group_mult,
};
pub use merge::{Shown, merge_steps, unit_size, volume_target};
pub use position::{HLine, PendingTrend, Position, TrendLine};
pub use scanner::{SCANNER_TABS, ScannerRow, ScannerTab};
pub use symbol::{default_symbols, fallback_catalog};
pub use timeframe::{
    FIRST_MONDAY_MS, MTF_TIMEFRAMES, TF_1M, TF_1S, TIMEFRAMES, Timeframe, candle_countdown,
    fmt_countdown, tf_by_interval, tf_by_label,
};
pub(crate) use units::unit_size_command;
pub use units::{Anchors, MAX_ANCHORS, UnitSetting, UnitSize, UnitSizes};
pub use view::{
    AUTO_PITCH, Drag, MAX_PITCH, MIN_PITCH, Modal, PRICE_ZOOM_STEP, Replay, Ruler, View,
    WHEEL_STEP_MS, WorkspacePreset, ZoomAnchor, candles_that_fit, scale_price_range, sma_at,
    window,
};

use std::collections::{HashMap, VecDeque};

use serde::{Deserialize, Serialize};

use crate::binance::Trade;

pub use crate::indicators::{EMA_PERIODS, IndicatorConfig, MA_PERIODS, sma};

use crate::paper::PaperAccount;

/// Unix time (milliseconds). `0` if the system clock predates the Epoch.
#[must_use]
pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// A watched symbol: pair name, short label, and number of price decimal places.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymbolInfo {
    /// Binance pair name (`"BTCUSDT"`)
    pub pair: String,
    /// Short label (`"BTC"`)
    pub label: String,
    /// Number of decimal places used in the price display
    pub decimals: usize,
}

/// Produces a single volume-less candle within the given second, opening and closing at `px`.
#[must_use]
pub fn candle_at(sec: i64, px: f64) -> Candle {
    Candle {
        open_time: sec,
        open: px,
        high: px,
        low: px,
        close: px,
        ..Default::default()
    }
}

static EMPTY_SERIES: Series = Series {
    candles: Vec::new(),
    loaded: false,
    loading: false,
    load_started: 0,
    last_attempt: 0,
    fetched_at: 0,
    error: None,
    last_id: None,
    want_older: false,
    reached_start: false,
    range: None,
};

/// A forced liquidation from which on the app shows a toast.
pub const BIG_LIQ_USDT: f64 = 50_000.0;

/// Forced liquidations below this amount in USDT are not marked on the chart.
pub const SMALL_LIQ_USDT: f64 = 10_000.0;

/// State of the entire application; screen-independent and guarded by the lock shared via `State`.
#[derive(Clone, Debug)]
pub struct App {
    /// Watched symbols (tabs); the same index is used in the `tickers`/`books`/… arrays
    pub symbols: Vec<SymbolInfo>,
    /// Searchable full symbol catalog (from the exchange or the built-in fallback)
    pub catalog: Vec<SymbolInfo>,
    /// Index of the selected symbol in `symbols`
    pub symbol: usize,
    /// Index of the selected timeframe in `TIMEFRAMES`
    pub timeframe: usize,
    /// Counter incremented on symbol/timeframe change; background work drops the stale request
    pub generation: u64,
    /// Counter incremented when the symbol list changes; refreshes WebSocket subscriptions
    pub sub_gen: u64,
    /// The persistent settings have unsaved changes
    pub config_dirty: bool,
    /// Indicator parameters
    pub indicators: IndicatorConfig,
    /// Candle series; keyed by (pair, timeframe index)
    pub series: HashMap<(String, usize), Series>,
    /// 24-hour price summary per symbol
    pub tickers: Vec<Ticker>,
    /// Order book per symbol
    pub books: Vec<OrderBook>,
    /// Latest trades per symbol (newest to oldest)
    pub tape: Vec<VecDeque<Trade>>,
    /// Extra market metrics per symbol
    pub meta: Vec<MarketMeta>,
    /// Latest forced liquidations per symbol (newest to oldest)
    pub liquidations: Vec<VecDeque<Liquidation>>,
    /// Latest scanner snapshot (all contracts)
    pub scanner: Vec<ScannerRow>,
    /// When the scanner was last updated (Unix ms); `0` = never fetched
    pub scanner_updated: i64,
    /// A background scanner fetch request is pending
    pub scanner_requested: bool,
    /// A multi-exchange comparison request is pending
    pub exchanges_requested: bool,
    /// An extra metrics (top trader, taker, histories) request is pending
    pub extra_meta_requested: bool,
    /// A read-only account fetch request is pending
    pub account_requested: bool,
    /// A wide order book request for the depth chart is pending
    pub depth_requested: bool,
    /// Latest snapshot of the depth chart
    pub depth_chart: DepthSnapshot,
    /// Anomaly radar events
    pub radar: Vec<RadarEvent>,
    /// Read-only real account summary; `None` = never fetched or no key
    pub live_account: Option<LiveAccount>,
    /// Workspaces the user saved to the F1–F4 slots
    pub custom_workspaces: [Option<WorkspacePreset>; 4],
    /// Horizontal support/resistance lines
    pub hlines: Vec<HLine>,
    /// Trend lines
    pub trendlines: Vec<TrendLine>,
    /// Trend line awaiting its second point
    pub pending_trend: Option<PendingTrend>,
    /// Alerts
    pub alerts: Vec<Alert>,
    /// Alerts that fired but have not been notified yet (for screen and webhook)
    pub pending_alerts: Vec<AlertNotice>,
    /// Unit sizes of the price-based charts chosen by the user
    pub unit_sizes: UnitSizes,
    /// Where the units of each series start, per pair and timeframe
    pub anchors: Anchors,
    /// Costs and sides of the backtests
    pub backtest: crate::strategy::BacktestSettings,
    /// Sessions of the settings, drawn next to the built-in ones
    pub sessions: Vec<crate::sessions::Session>,
    /// Tracked positions entered manually by the user (not real orders)
    pub positions: Vec<Position>,
    /// Paper (simulated) account
    pub paper: PaperAccount,
    /// The paper account ledger has unsaved changes
    pub paper_dirty: bool,
    /// View state
    pub view: View,
    /// Open dialog
    pub modal: Modal,
    /// Last toast shown on screen
    pub toast: Option<Toast>,
    /// Time of the last successful data reception (Unix ms); `0` = no data yet
    pub last_data: i64,
    /// Last data error and its time
    pub last_error: Option<(String, i64)>,
    /// Offset between the Binance server clock and the local clock (ms)
    pub clock_offset: i64,
    /// The WebSocket connection is open and the stream is live
    pub ws_online: bool,
    /// Round-trip time of the last REST request
    pub latency_ms: Option<u64>,
}

// ----------------------------------------------------------------------------
impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

// ----------------------------------------------------------------------------
impl App {
    /// Creates an empty application state with the default symbols (BTC, DOGE, ZEC).
    #[must_use]
    pub fn new() -> Self {
        Self::with_symbols(default_symbols())
    }
    /// Creates application state with the given symbols; uses the defaults if the list is empty.
    pub fn with_symbols(symbols: Vec<SymbolInfo>) -> Self {
        let symbols = if symbols.is_empty() {
            default_symbols()
        } else {
            symbols
        };
        let n = symbols.len();
        Self {
            symbols,
            catalog: fallback_catalog(),
            symbol: 0,
            timeframe: TF_1M,
            generation: 1,
            sub_gen: 1,
            config_dirty: false,
            indicators: IndicatorConfig::default(),
            series: HashMap::new(),
            tickers: vec![Ticker::default(); n],
            books: vec![OrderBook::default(); n],
            tape: vec![VecDeque::new(); n],
            meta: vec![MarketMeta::default(); n],
            liquidations: vec![VecDeque::new(); n],
            scanner: Vec::new(),
            scanner_updated: 0,
            scanner_requested: false,
            exchanges_requested: false,
            extra_meta_requested: false,
            account_requested: false,
            depth_requested: false,
            depth_chart: DepthSnapshot::default(),
            radar: Vec::new(),
            live_account: None,
            custom_workspaces: [None, None, None, None],
            hlines: Vec::new(),
            trendlines: Vec::new(),
            pending_trend: None,
            alerts: Vec::new(),
            pending_alerts: Vec::new(),
            positions: Vec::new(),
            unit_sizes: UnitSizes::default(),
            anchors: Anchors::default(),
            backtest: crate::strategy::BacktestSettings::default(),
            sessions: Vec::new(),
            paper: PaperAccount::default(),
            paper_dirty: false,
            view: View::default(),
            modal: Modal::None,
            toast: None,
            last_data: 0,
            last_error: None,
            clock_offset: 0,
            ws_online: false,
            latency_ms: None,
        }
    }
    /// The `tf` timeframe series of the symbol at index `sym`; `None` if not loaded.
    #[must_use]
    pub fn series(&self, sym: usize, tf: usize) -> Option<&Series> {
        let pair = &self.symbols.get(sym)?.pair;
        self.series.get(&(pair.clone(), tf))
    }
    /// Looks up a series by pair name.
    pub fn series_by_pair(&self, pair: &str, tf: usize) -> Option<&Series> {
        self.series.get(&(pair.to_string(), tf))
    }
    /// The `tf` series of the symbol at index `sym`; created empty if missing.
    pub fn series_mut(&mut self, sym: usize, tf: usize) -> &mut Series {
        let pair = self.symbols[sym].pair.clone();
        self.series.entry((pair, tf)).or_default()
    }
    /// Series by pair name; created empty if missing.
    pub fn series_mut_by_pair(&mut self, pair: &str, tf: usize) -> &mut Series {
        self.series.entry((pair.to_string(), tf)).or_default()
    }
    /// The selected symbol's selected timeframe series; returns the empty series if missing.
    pub fn cur(&self) -> &Series {
        self.series(self.symbol, self.timeframe)
            .unwrap_or(&EMPTY_SERIES)
    }
    /// The selected symbol's price summary.
    pub fn ticker(&self) -> &Ticker {
        &self.tickers[self.symbol]
    }
    /// The selected symbol's order book.
    pub fn book(&self) -> &OrderBook {
        &self.books[self.symbol]
    }
    /// The selected symbol's latest trades (newest to oldest).
    pub fn tape(&self) -> &VecDeque<Trade> {
        &self.tape[self.symbol]
    }
    /// The selected symbol's extra market metrics.
    pub fn meta(&self) -> &MarketMeta {
        &self.meta[self.symbol]
    }
    /// The selected symbol's latest forced liquidations.
    pub fn liquidations(&self) -> &VecDeque<Liquidation> {
        &self.liquidations[self.symbol]
    }
    // ---- View ---------------------------------------------------------------------

    // ---- Clock -----------------------------------------------------------------

    /// Estimated Binance server time (Unix ms).
    #[must_use]
    pub fn server_now(&self) -> i64 {
        now_ms() + self.clock_offset
    }
    /// Remaining time until the selected timeframe's candle closes (ms).
    pub fn countdown_ms(&self) -> i64 {
        candle_countdown(self.server_now(), self.tf().ms)
    }
    /// Updates the clock offset from the server-reported time; the first sample is used directly,
    /// later ones are averaged with weights.
    pub fn note_server_time(&mut self, server_ms: i64) {
        let offset = server_ms - now_ms();
        self.clock_offset = if self.last_data == 0 {
            offset
        } else {
            (self.clock_offset as f64 * 0.8 + offset as f64 * 0.2).round() as i64
        };
    }
    // ---- Data ------------------------------------------------------------------

    /// Marks that data arrived: updates the last-data time and clears the error.
    pub fn data_ok(&mut self) {
        self.last_data = now_ms();
        self.last_error = None;
    }
    /// Records the data error and shows it as a toast on screen.
    pub fn data_fail(&mut self, msg: impl Into<String>) {
        let msg = msg.into();
        self.last_error = Some((msg.clone(), now_ms()));
        self.toast(Severity::Error, msg);
    }
    /// Shows a short-lived toast; not repeated when the same text is already on screen.
    pub fn toast(&mut self, severity: Severity, msg: impl Into<String>) {
        let msg = msg.into();
        if let Some(t) = &self.toast
            && t.msg == msg
            && t.until > now_ms()
        {
            return;
        }
        self.toast = Some(Toast {
            msg,
            severity,
            until: now_ms() + TOAST_TTL_MS,
        });
    }
    /// Toast that has not expired yet.
    #[must_use]
    pub fn active_toast(&self) -> Option<&Toast> {
        self.toast.as_ref().filter(|t| t.until > now_ms())
    }
    /// Stores the fetched read-only account summary.
    pub fn set_live_account(&mut self, account: LiveAccount) {
        self.account_requested = false;
        self.live_account = Some(account);
    }
    /// Records an account fetch error; creates an empty errored record when there was none.
    pub fn fail_live_account(&mut self, reason: String) {
        self.account_requested = false;
        match &mut self.live_account {
            Some(a) => a.error = Some(reason),
            None => {
                self.live_account = Some(LiveAccount {
                    error: Some(reason),
                    ..Default::default()
                });
            }
        }
    }
}
