//! Binance USDT-M WebSocket stream: real-time price, candles, order book, trade tape, and
//! liquidations.
//!
//! All symbols in the watch list are tracked over a single combined connection. When the list
//! changes (`sub_gen`), the connection is closed and re-established immediately with the new
//! subscription.

use std::io;
use std::net::TcpStream;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::Value;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Bytes, Error as WsError, Message, WebSocket};

use crate::app::{App, Level, SERIES_CAP, TF_1S, TIMEFRAMES, Ticker, now_ms, tf_by_interval};
use crate::binance::{field, num, parse_force_order, parse_kline_obj, parse_levels, parse_trade};
use crate::runtime::State;
use crate::t;

const READ_TIMEOUT: Duration = Duration::from_millis(400);
const PING_AFTER: Duration = Duration::from_secs(15);
const STALE_AFTER: Duration = Duration::from_secs(45);
const REPORT_EVERY: Duration = Duration::from_secs(30);

type WsStream = WebSocket<MaybeTlsStream<TcpStream>>;

/// WebSocket base address; can be changed via the `BINANCE_FAPI_WS` environment variable.
pub fn ws_base() -> String {
    std::env::var("BINANCE_FAPI_WS").unwrap_or_else(|_| "wss://fstream.binance.com".to_string())
}

/// Stream names subscribed to for one symbol (lowercase).
pub fn stream_names(pair: &str) -> Vec<String> {
    let p = pair.to_lowercase();
    let mut names = vec![
        format!("{p}@trade"),
        format!("{p}@bookTicker"),
        format!("{p}@depth20@100ms"),
        format!("{p}@ticker"),
        format!("{p}@markPrice@3s"),
        format!("{p}@forceOrder"),
    ];
    for tf in TIMEFRAMES.iter().filter(|t| t.interval.is_some()) {
        names.push(format!("{p}@kline_{}", tf.interval.unwrap_or_default()));
    }
    names
}

/// Combined stream URL covering the given symbols
pub fn combined_url(pairs: &[String]) -> String {
    let streams: Vec<String> = pairs.iter().flat_map(|s| stream_names(s)).collect();
    format!(
        "{}/stream?streams={}",
        ws_base().trim_end_matches('/'),
        streams.join("/")
    )
}

/// What a WebSocket message tells the application.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feed {
    /// Last trade
    Trade,
    /// Best bid/ask
    BookTicker,
    /// Candle update
    Kline,
    /// 24h summary
    Ticker,
    /// Mark price and funding
    Mark,
    /// Incremental depth
    Depth,
    /// Forced liquidation
    Liquidation,
    /// Unrecognized message
    Unknown,
}

fn parse_book_ticker(v: &Value) -> Option<(Level, Level)> {
    let bid = Level {
        price: num(field(v, "b")?)?,
        qty: num(field(v, "B")?)?,
    };
    let ask = Level {
        price: num(field(v, "a")?)?,
        qty: num(field(v, "A")?)?,
    };
    Some((bid, ask))
}

/// Extracts the 24h summary from the `ticker` stream; `None` if there is no last price.
pub fn parse_ticker(v: &Value) -> Option<Ticker> {
    let f = |k: &str| field(v, k).and_then(num);
    Some(Ticker {
        price: f("c")?,
        chg: f("p").unwrap_or(0.0),
        chg_pct: f("P").unwrap_or(0.0),
        open: f("o").unwrap_or(0.0),
        high: f("h").unwrap_or(0.0),
        low: f("l").unwrap_or(0.0),
        base_vol: f("v").unwrap_or(0.0),
        qvol: f("q").unwrap_or(0.0),
        trades: v.get("n").and_then(Value::as_u64).unwrap_or(0),
        ..Default::default()
    })
}

/// Parses and applies raw message text; returns `Feed::Unknown` if it is not JSON.
pub fn handle_message(app: &mut App, text: &str) -> Feed {
    match serde_json::from_str::<Value>(text) {
        Ok(v) => handle_value(app, &v),
        Err(_) => Feed::Unknown,
    }
}

/// Applies a parsed message and returns its kind.
pub fn handle_value(app: &mut App, v: &Value) -> Feed {
    let data = v.get("data").filter(|d| d.is_object()).unwrap_or(v);
    if let Some(e) = field(data, "E").and_then(Value::as_i64) {
        app.note_server_time(e);
    }
    let sym = field(data, "s")
        .and_then(Value::as_str)
        .and_then(|s| app.symbol_index(s));

    let kind = match field(data, "e").and_then(Value::as_str) {
        Some("aggTrade" | "trade") => {
            if let (Some(i), Some(t)) = (sym, parse_trade(data)) {
                app.push_trade(i, t);
            }
            Feed::Trade
        }
        Some("bookTicker") => {
            if let (Some(i), Some((bid, ask))) = (sym, parse_book_ticker(data)) {
                app.touch_book(i, bid, ask);
            }
            Feed::BookTicker
        }
        Some("kline") => {
            if let (Some(i), Some(k)) = (sym, data.get("k")) {
                let tf = field(k, "i")
                    .and_then(Value::as_str)
                    .and_then(tf_by_interval);
                if let (Some(c), Some(tf)) = (parse_kline_obj(k), tf) {
                    app.apply_kline(i, tf, c);
                }
            }
            Feed::Kline
        }
        Some("24hrTicker" | "24hrMiniTicker") => {
            if let (Some(i), Some(t)) = (sym, parse_ticker(data)) {
                app.apply_ticker(i, t);
            }
            Feed::Ticker
        }
        Some("markPriceUpdate") => {
            if let Some(i) = sym {
                app.set_mark(
                    i,
                    field(data, "p").and_then(num),
                    field(data, "r").and_then(num),
                    field(data, "T").and_then(Value::as_i64),
                );
            }
            Feed::Mark
        }
        Some("forceOrder") => {
            if let Some(liq) = parse_force_order(data)
                && let Some(i) = app.symbol_index(&liq.symbol)
            {
                app.push_liquidation(i, &liq);
            }
            Feed::Liquidation
        }
        _ => {
            let bids = field(data, "bids").or_else(|| field(data, "b"));
            let asks = field(data, "asks").or_else(|| field(data, "a"));
            match (
                sym,
                bids.and_then(parse_levels),
                asks.and_then(parse_levels),
            ) {
                (Some(i), Some(b), Some(a)) => {
                    app.set_book(i, b, a);
                    Feed::Depth
                }
                _ => Feed::Unknown,
            }
        }
    };
    if kind != Feed::Unknown {
        app.data_ok();
    }
    kind
}

fn set_timeouts(ws: &mut WsStream) {
    let sock: &mut TcpStream = match ws.get_mut() {
        MaybeTlsStream::Plain(s) => s,
        MaybeTlsStream::Rustls(s) => &mut s.sock,
        _ => return,
    };
    let _ = sock.set_read_timeout(Some(READ_TIMEOUT));
    let _ = sock.set_write_timeout(Some(Duration::from_secs(5)));
}

fn fill_1s(state: &State) {
    let now = now_ms();
    let mut app = state.lock();
    let pairs = app.pairs();
    for pair in pairs {
        if let Some(s) = app.series.get_mut(&(pair, TF_1S)) {
            s.fill_to(now, SERIES_CAP);
        }
    }
}

/// Listens to the live stream until the application shuts down; reconnects with backoff when the
/// connection drops, fills 1s candles while blocked, and reports the status every 30 seconds.
pub fn ws_loop(state: &Arc<State>) {
    let mut failures: u32 = 0;
    // Started "one report interval ago" so the first report is issued immediately
    let mut last_report = Instant::now()
        .checked_sub(REPORT_EVERY)
        .unwrap_or_else(Instant::now);

    while !state.is_quit() {
        let (sub_gen, pairs) = {
            let app = state.lock();
            (app.sub_gen, app.pairs())
        };
        let url = combined_url(&pairs);
        let attempt = Instant::now();
        let mut resubscribe = false;

        match tungstenite::connect(url.as_str()) {
            Ok((mut ws, _)) => {
                set_timeouts(&mut ws);
                {
                    let mut app = state.lock();
                    app.ws_online = true;
                    app.data_ok();
                }
                state.bump_epoch();
                failures = 0;

                let mut last_msg = Instant::now();
                let mut last_fill = Instant::now();
                let mut ping_sent: Option<Instant> = None;
                while !state.is_quit() {
                    if state.lock().sub_gen != sub_gen {
                        resubscribe = true;
                        break;
                    }
                    match ws.read() {
                        Ok(Message::Text(txt)) => {
                            last_msg = Instant::now();
                            // Parsing is done outside the lock: the `App` lock is held only while
                            // the message is applied, so the UI never waits for frames.
                            if let Ok(v) = serde_json::from_str::<Value>(txt.as_str()) {
                                handle_value(&mut state.lock(), &v);
                            }
                        }
                        Ok(Message::Ping(_)) => {
                            let _ = ws.flush();
                            last_msg = Instant::now();
                        }
                        Ok(Message::Pong(_)) => {
                            if let Some(sent) = ping_sent.take() {
                                state.lock().latency_ms = Some(sent.elapsed().as_millis() as u64);
                            }
                            last_msg = Instant::now();
                        }
                        Ok(Message::Close(_)) => break,
                        Ok(_) => {}
                        Err(WsError::Io(ref e))
                            if matches!(
                                e.kind(),
                                io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                            ) =>
                        {
                            if last_fill.elapsed() >= Duration::from_secs(1) {
                                last_fill = Instant::now();
                                fill_1s(state);
                            }
                            let idle = last_msg.elapsed();
                            if idle > STALE_AFTER {
                                break;
                            }
                            if idle > PING_AFTER
                                && ping_sent.is_none()
                                && ws
                                    .write(Message::Ping(Bytes::new()))
                                    .and_then(|()| ws.flush())
                                    .is_ok()
                            {
                                ping_sent = Some(Instant::now());
                            }
                        }
                        Err(_) => break,
                    }
                }
                {
                    let mut app = state.lock();
                    app.ws_online = false;
                    app.latency_ms = None;
                }
                let _ = ws.close(None);
            }
            Err(e) => {
                failures += 1;
                if failures == 1 || last_report.elapsed() > REPORT_EVERY {
                    last_report = Instant::now();
                    state.lock().data_fail(t!(
                        "Could not connect to live stream: {}",
                        crate::binance::describe(&e.to_string())
                    ));
                }
            }
        }
        if state.is_quit() {
            break;
        }
        if resubscribe {
            failures = 0;
            continue;
        }
        if attempt.elapsed() > Duration::from_secs(30) {
            failures = 0;
        }
        let mut wait = Duration::from_secs(1u64 << failures.min(5)).min(Duration::from_secs(30));
        while wait > Duration::ZERO && !state.is_quit() {
            if state.lock().sub_gen != sub_gen {
                break;
            }
            let step = wait.min(Duration::from_millis(200));
            std::thread::sleep(step);
            wait -= step;
        }
    }
}
