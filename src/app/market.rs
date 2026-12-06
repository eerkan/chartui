//! Market data types: candles, 24-hour summaries, order book, series, and derived metrics.

use super::candle_at;

/// A single candle (OHLCV); time is Unix milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Candle {
    /// Candle open time (Unix ms)
    pub open_time: i64,
    /// Open price
    pub open: f64,
    /// Highest price
    pub high: f64,
    /// Lowest price
    pub low: f64,
    /// Close price
    pub close: f64,
    /// Total volume in base asset
    pub volume: f64,
    /// Aggressive taker-buy volume — used for CVD and the VPVR buy/sell distribution
    pub buy_volume: f64,
    /// Volume in USDT
    pub quote_volume: f64,
    /// Number of trades in the candle
    pub trades: u64,
}

/// A single record from the Binance forced-liquidation (forceOrder) stream.
#[derive(Clone, Debug, PartialEq)]
pub struct Liquidation {
    /// Pair name
    pub symbol: String,
    /// Liquidation price
    pub price: f64,
    /// Closed base asset quantity
    pub qty: f64,
    /// USDT value of the close
    pub quote_qty: f64,
    /// Event time (Unix ms)
    pub ts: i64,
    /// `true`: a long position was closed (sell)
    pub sell: bool,
}

/// Comparison data fetched from other exchanges (Bybit, OKX)
#[derive(Clone, Debug, Default)]
pub struct ExchangeQuotes {
    /// Bybit last price
    pub bybit_price: Option<f64>,
    /// Bybit funding rate
    pub bybit_funding: Option<f64>,
    /// OKX last price
    pub okx_price: Option<f64>,
    /// OKX funding rate
    pub okx_funding: Option<f64>,
    /// Last successful update (Unix ms); `0` = no data
    pub updated: i64,
}

/// Historical funding rate record
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FundingPoint {
    /// Period start (Unix ms)
    pub ts: i64,
    /// Period funding rate (decimal; `0.0001` = 0.01%)
    pub rate: f64,
}

/// Historical Open Interest (OI) point
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OiPoint {
    /// Sample time (Unix ms)
    pub ts: i64,
    /// Open interest (base asset)
    pub oi: f64,
    /// Open interest value in USDT
    pub oi_val: f64,
}

/// Anomaly / sudden-move record: price movement between two consecutive scanner snapshots
#[derive(Clone, Debug, PartialEq)]
pub struct RadarEvent {
    /// Pair name
    pub pair: String,
    /// Short label
    pub label: String,
    /// Price at the moment of the event
    pub price: f64,
    /// Price change between snapshots (%)
    pub move_pct: f64,
    /// Elapsed time between snapshots (seconds)
    pub interval_s: u64,
    /// Movement speed normalized per minute (%/min)
    pub speed_per_min: f64,
    /// 24-hour change (%)
    pub chg_24h: f64,
    /// 24-hour volume (USDT)
    pub qvol: f64,
    /// Number of price decimal places
    pub decimals: usize,
    /// Event time (Unix ms)
    pub ts: i64,
    /// `true`: derived from two live snapshots; `false`: filled from the 24-hour movement
    pub live: bool,
}

/// Wide order book fetched separately for the depth chart. `bids` and `asks` are sorted by
/// ascending price (best bid at the end of `bids`, best ask at the start of `asks`).
#[derive(Clone, Debug, Default)]
pub struct DepthSnapshot {
    /// Bid levels sorted by ascending price (best bid last)
    pub bids: Vec<Level>,
    /// Ask levels sorted by ascending price (best ask first)
    pub asks: Vec<Level>,
    /// Fetch time (Unix ms)
    pub updated: i64,
}

/// Extra futures market metrics (OI, Long/Short, Top Trader, Taker, Spot, Multi-Exchange, History)
#[derive(Clone, Debug, Default)]
pub struct MarketMeta {
    /// Current open interest (base asset)
    pub open_interest: Option<f64>,
    /// Baseline of the change percentage (first positive OI reading)
    pub oi_baseline: Option<f64>,
    /// Long ratio of all traders (0..1)
    pub long_ratio: Option<f64>,
    /// Short ratio of all traders (0..1)
    pub short_ratio: Option<f64>,
    /// Top trader long/short account ratio
    pub ls_ratio: Option<f64>,
    /// Long ratio of the largest position holders
    pub top_long_ratio: Option<f64>,
    /// Short ratio of the largest position holders
    pub top_short_ratio: Option<f64>,
    /// Taker buy volume
    pub taker_buy_vol: Option<f64>,
    /// Taker sell volume
    pub taker_sell_vol: Option<f64>,
    /// Taker buy/sell ratio
    pub taker_buy_sell: Option<f64>,
    /// Spot (BINANCE) last price
    pub spot_price: Option<f64>,
    /// Comparison data from other exchanges
    pub exchanges: ExchangeQuotes,
    /// Historical funding rates
    pub funding_hist: Vec<FundingPoint>,
    /// Open interest history
    pub oi_hist: Vec<OiPoint>,
    /// Timeframe `oi_hist` was fetched with (`"5m"`, `"1h"`, …); refetched when it changes
    pub oi_hist_period: String,
    /// OI history last attempt (Unix ms)
    pub hist_updated: i64,
    /// Funding history last attempt (Unix ms)
    pub funding_hist_updated: i64,
    /// OI last update (Unix ms)
    pub oi_updated: i64,
    /// Long/short ratios last update (Unix ms)
    pub ls_updated: i64,
    /// Spot price last update (Unix ms)
    pub spot_updated: i64,
    /// Top-trader / taker data last update (Unix ms)
    pub extra_updated: i64,
}

// ----------------------------------------------------------------------------
impl MarketMeta {
    /// Percentage change in open interest; `None` if OI or the baseline is missing.
    #[must_use]
    pub fn oi_change_pct(&self) -> Option<f64> {
        let cur = self.open_interest?;
        let base = self.oi_baseline.filter(|b| *b > 0.0)?;
        Some((cur - base) / base * 100.0)
    }
    /// Futures-spot spread (%)
    pub fn basis_pct(&self, futures_price: f64) -> Option<f64> {
        let spot = self.spot_price.filter(|s| *s > 0.0)?;
        (futures_price > 0.0).then_some((futures_price - spot) / spot * 100.0)
    }
}

/// The symbol's 24-hour price summary.
#[derive(Debug, Clone, Default)]
pub struct Ticker {
    /// Last price
    pub price: f64,
    /// 24-hour change
    pub chg: f64,
    /// 24-hour change (%)
    pub chg_pct: f64,
    /// 24-hour open
    pub open: f64,
    /// 24-hour high
    pub high: f64,
    /// 24-hour low
    pub low: f64,
    /// 24-hour base volume
    pub base_vol: f64,
    /// 24-hour USDT volume
    pub qvol: f64,
    /// 24-hour trade count
    pub trades: u64,
    /// Mark price
    pub mark: Option<f64>,
    /// Current funding rate
    pub funding: Option<f64>,
    /// Next funding time (Unix ms)
    pub next_funding: Option<i64>,
    /// Last tick direction: `1` up, `-1` down, `0` unchanged
    pub tick: i8,
    /// Last update (Unix ms); `0` = no data
    pub updated: i64,
}

// ----------------------------------------------------------------------------
impl Ticker {
    /// Whether data has been received.
    #[must_use]
    pub const fn ready(&self) -> bool {
        self.updated != 0
    }
    /// Whether the 24-hour change is non-negative.
    pub fn is_up(&self) -> bool {
        self.chg_pct >= 0.0
    }
}

/// A single price level in the order book.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Level {
    /// Price
    pub price: f64,
    /// Quantity (base asset)
    pub qty: f64,
}

/// Order book of the watched symbol.
#[derive(Clone, Debug, Default)]
pub struct OrderBook {
    /// Bid levels, from the best downward (descending)
    pub bids: Vec<Level>,
    /// Ask levels, from the best upward (ascending)
    pub asks: Vec<Level>,
    /// Last update (Unix ms); `0` = no data
    pub updated: i64,
}

// ----------------------------------------------------------------------------
impl OrderBook {
    /// Replaces the whole book and sorts both sides.
    pub fn set(&mut self, mut bids: Vec<Level>, mut asks: Vec<Level>, now: i64) {
        bids.sort_by(|a, b| b.price.total_cmp(&a.price));
        asks.sort_by(|a, b| a.price.total_cmp(&b.price));
        self.bids = bids;
        self.asks = asks;
        self.updated = now;
    }
    /// Updates only the best bid/ask levels; creates a one-level book if the book is empty.
    pub fn touch_best(&mut self, bid: Level, ask: Level, now: i64) {
        if self.bids.is_empty() {
            self.bids = vec![bid];
        } else {
            self.bids[0] = bid;
        }
        if self.asks.is_empty() {
            self.asks = vec![ask];
        } else {
            self.asks[0] = ask;
        }
        self.updated = now;
    }
    /// Best bid level.
    #[must_use]
    pub fn best_bid(&self) -> Option<Level> {
        self.bids.first().copied()
    }
    /// Best ask level.
    pub fn best_ask(&self) -> Option<Level> {
        self.asks.first().copied()
    }
    /// Whether data was received and both sides are non-empty.
    #[must_use]
    pub const fn ready(&self) -> bool {
        self.updated != 0 && !self.bids.is_empty() && !self.asks.is_empty()
    }
    /// Bid weight of the first `n` levels, total bid and total ask quantity; `None` if the
    /// total is zero.
    pub fn imbalance(&self, n: usize) -> Option<(f64, f64, f64)> {
        let b: f64 = self.bids.iter().take(n).map(|l| l.qty).sum();
        let a: f64 = self.asks.iter().take(n).map(|l| l.qty).sum();
        let tot = b + a;
        (tot > 0.0).then_some((b / tot, b, a))
    }
    /// Order book price grouping (tick aggregation): bids round down, asks round up.
    pub fn aggregated(&self, decimals: usize, group_level: u8) -> (Vec<Level>, Vec<Level>) {
        let mult = book_group_mult(group_level);
        if mult <= 1 {
            return (self.bids.clone(), self.asks.clone());
        }
        let step = 10f64.powi(-(decimals as i32)) * mult as f64;
        let group_side = |src: &[Level], ceil: bool| -> Vec<Level> {
            let mut out: Vec<Level> = Vec::new();
            for l in src {
                let bucket = if ceil {
                    (l.price / step).ceil() * step
                } else {
                    (l.price / step).floor() * step
                };
                if let Some(last) = out.last_mut()
                    && (last.price - bucket).abs() < step * 0.1
                {
                    last.qty += l.qty;
                    continue;
                }
                out.push(Level {
                    price: bucket,
                    qty: l.qty,
                });
            }
            out
        };
        (group_side(&self.bids, false), group_side(&self.asks, true))
    }
}

/// Order book price grouping multipliers (multiples of a tick); `book_group` indexes into them.
pub const BOOK_GROUPS: [u32; 5] = [1, 10, 50, 100, 500];

/// Multiplier of the grouping level; out-of-range levels are clamped to the last multiplier.
#[must_use]
pub fn book_group_mult(level: u8) -> u32 {
    BOOK_GROUPS[(level as usize).min(BOOK_GROUPS.len() - 1)]
}

/// A symbol's candle series for a single timeframe, with its load state.
#[derive(Clone, Debug, Default)]
pub struct Series {
    /// Candles, oldest to newest
    pub candles: Vec<Candle>,
    /// Initial load completed
    pub loaded: bool,
    /// A request is in flight in the background
    pub loading: bool,
    /// Start of the last request (Unix ms); used for timeout checks
    pub load_started: i64,
    /// Time of the last attempt (successful or not)
    pub last_attempt: i64,
    /// Last successful fetch (Unix ms)
    pub fetched_at: i64,
    /// Last error message
    pub error: Option<String>,
    /// Last known trade id (keeps consecutive 1s candles chained)
    pub last_id: Option<u64>,
    /// Request to fetch older candles when the user pans to the far left
    pub want_older: bool,
    /// The exchange's oldest stored candle has been reached; older data is not requested
    pub reached_start: bool,
    /// Historical range (`start ms`, `end ms`): when set, the series shows this range's candles
    /// instead of live data. Live price/kline updates and periodic refresh are not applied;
    /// `loaded` tells whether the range was loaded. Cleared when the user returns to live data.
    pub range: Option<(i64, i64)>,
}

/// Maximum number of candles kept in the chart (1s included; excludes candles fetched for
/// non-1s backtests).
pub const SERIES_CAP: usize = 720;

/// Maximum number of candles the series may hold for backtesting.
pub const KLINE_CAP: usize = 3_000;

/// Maximum number of trades kept in the tape.
pub const TAPE_CAP: usize = 240;

/// Maximum number of forced-liquidation records kept per symbol.
pub const LIQ_CAP: usize = 40;

// ----------------------------------------------------------------------------
impl Series {
    /// Appends a candle; drops the oldest one when `cap` is exceeded.
    pub fn push(&mut self, c: Candle, cap: usize) {
        self.candles.push(c);
        if self.candles.len() > cap {
            self.candles.remove(0);
        }
    }
    /// Fills missing 1s candles from the last candle up to `now`, using the last close price.
    pub fn fill_to(&mut self, now: i64, cap: usize) {
        let now_sec = now.div_euclid(1000) * 1000;
        let Some(last) = self.candles.last().copied() else {
            return;
        };
        let steps = (now_sec - last.open_time).div_euclid(1000);
        if steps <= 0 {
            return;
        }
        if steps as usize >= cap {
            self.candles.clear();
            self.push(candle_at(now_sec, last.close), cap);
            return;
        }
        for k in 1..=steps {
            self.push(candle_at(last.open_time + k * 1000, last.close), cap);
        }
    }
}
