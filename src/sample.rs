//! Synthetic (seeded) market data for tests and the screenshot tool.

use std::collections::VecDeque;

use super::app::{
    App, Candle, ExchangeQuotes, FundingPoint, Level, LiveAccount, LivePosition, MarketMeta,
    OiPoint, Position, ScannerRow, Series, Side, TF_1S, TIMEFRAMES, Ticker, now_ms,
};
use super::binance::Trade;

const HOUR_MS: i64 = 3_600_000;
const BASE: [f64; 3] = [61_166.8, 0.08192, 1_153.50];
const TICK: [f64; 3] = [0.1, 0.00001, 0.01];
/// 9 timeframes: 1w, 1d, 4h, 1h, 30m, 15m, 5m, 1m, 1s
const MOVE: [f64; 9] = [
    0.05, 0.025, 0.012, 0.006, 0.004, 0.003, 0.0015, 0.0006, 0.00004,
];
const VOL: [f64; 3] = [1.0, 1e3, 10.0];
/// Number of last candles used for the daily open/extremum
const DAY_CANDLES: usize = 24;

/// Simple xorshift generator (xorshift64*). The same seed always yields the same sequence;
/// meant only for producing test data, not for statistical quality.
#[derive(Debug, Clone, Copy)]
pub struct Rng(u64);

impl Rng {
    /// Creates the generator with a fixed seed.
    pub const fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    const fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// A single value in `[0, 1)`.
    pub fn f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// A single symmetric value in `[-1, 1)`.
    pub fn sym(&mut self) -> f64 {
        self.f64() * 2.0 - 1.0
    }

    /// A single value in `[a, b)`.
    pub fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.f64()
    }
}

fn round_tick(p: f64, tick: f64) -> f64 {
    ((p / tick).round() * tick).max(tick)
}

fn path(rng: &mut Rng, si: usize, ti: usize, n: usize, step: i64, now: i64) -> Vec<Candle> {
    let (base, tick, mv) = (BASE[si], TICK[si], MOVE[ti]);
    let mut closes = vec![base];
    let mut p = base;
    for _ in 1..n {
        p /= 1.0 + rng.sym() * mv * 2.0 + 0.00002;
        closes.push(p);
    }
    closes.reverse();

    let last_open = now.div_euclid(step) * step;
    (0..n)
        .map(|k| {
            let close = round_tick(closes[k], tick);
            let open = if k == 0 {
                round_tick(close * (1.0 + rng.sym() * mv), tick)
            } else {
                round_tick(closes[k - 1], tick)
            };
            let wick = (close - open).abs() + base * mv * rng.f64();
            let volume = rng.range(0.2, 9.0) * VOL[si];
            let buy_frac = if close >= open {
                rng.range(0.52, 0.82)
            } else {
                rng.range(0.18, 0.48)
            };
            Candle {
                open_time: last_open - (n - 1 - k) as i64 * step,
                open,
                close,
                high: round_tick(open.max(close) + wick, tick),
                low: round_tick((open.min(close) - wick).max(tick), tick),
                volume,
                buy_volume: volume * buy_frac,
                quote_volume: volume * close,
                trades: (volume * 7.0) as u64,
            }
        })
        .collect()
}

fn qty(rng: &mut Rng, si: usize) -> f64 {
    VOL[si] * 10f64.powf(rng.range(-2.5, 1.5))
}

/// Open and high/low of the series' last [`DAY_CANDLES`] candles.
fn day_range(series: Option<&Series>) -> Option<(f64, f64, f64)> {
    let candles = &series?.candles;
    let day = &candles[candles.len().saturating_sub(DAY_CANDLES)..];
    let first = day.first()?;
    Some((
        first.close,
        day.iter().map(|c| c.high).fold(f64::MIN, f64::max),
        day.iter().map(|c| c.low).fold(f64::MAX, f64::min),
    ))
}

/// Returns an [`App`] at instant `now`, filled with seeded synthetic market data.
///
/// The output is deterministic: for the same `now` the screen is pixel-for-pixel identical.
pub fn sample_app_at(now: i64) -> App {
    let mut rng = Rng::new(0x5EED_1234_ABCD);
    let mut app = App::new();

    for si in 0..app.symbols.len() {
        for (ti, tf) in TIMEFRAMES.iter().enumerate() {
            let step = if ti == TF_1S { 1_000 } else { tf.ms };
            let n = if ti == TF_1S {
                420
            } else if ti <= 1 {
                180
            } else {
                480
            };
            let s = app.series_mut(si, ti);
            s.candles = path(&mut rng, si, ti, n, step, now);
            s.loaded = true;
            s.fetched_at = now;
        }

        // The 1h series is index 3; the series is always filled at this point, otherwise the
        // base price is used
        let (open, high, low) =
            day_range(app.series(si, 3)).unwrap_or((BASE[si], BASE[si], BASE[si]));
        let price = BASE[si];
        let chg = price - open;
        app.tickers[si] = Ticker {
            price,
            chg,
            chg_pct: chg / open * 100.0,
            open,
            high,
            low,
            base_vol: 12_345.6 * VOL[si],
            qvol: 754_000_000.0 / (si as f64 + 1.0),
            trades: 1_234_567,
            mark: Some(price * 1.00001),
            funding: Some([0.0001, -0.00027, 0.00034][si]),
            next_funding: Some((now + HOUR_MS).div_euclid(HOUR_MS) * HOUR_MS),
            tick: 1,
            updated: now,
        };

        // Sample OI history (48 x 5 min) and funding history (30 x 8 hours)
        let oi_base = [105_480.0, 2_450_000_000.0, 420_000.0][si];
        let oi_hist: Vec<OiPoint> = (0..48)
            .map(|k| OiPoint {
                ts: now - (48 - k) as i64 * 300_000,
                oi: oi_base * (1.0 + (k as f64 * 0.35).sin() * 0.03 + k as f64 * 0.0008),
                oi_val: 0.0,
            })
            .collect();
        let funding_hist: Vec<FundingPoint> = (0..30)
            .map(|k| FundingPoint {
                ts: now - (30 - k) as i64 * 8 * HOUR_MS,
                rate: [0.0001, -0.00027, 0.00034][si]
                    * (0.4 + 1.2 * (k as f64 * 0.6).cos().abs())
                    * if k % 7 == 3 { -1.0 } else { 1.0 },
            })
            .collect();

        app.meta[si] = MarketMeta {
            open_interest: Some([105_480.0, 2_450_000_000.0, 420_000.0][si]),
            oi_baseline: Some([104_900.0, 2_470_000_000.0, 418_000.0][si]),
            long_ratio: Some([0.64, 0.72, 0.54][si]),
            short_ratio: Some([0.36, 0.28, 0.46][si]),
            ls_ratio: Some([1.78, 2.57, 1.17][si]),
            top_long_ratio: Some([0.71, 0.58, 0.49][si]),
            top_short_ratio: Some([0.29, 0.42, 0.51][si]),
            taker_buy_vol: Some([1_240.0, 18_400.0, 96_000.0][si]),
            taker_sell_vol: Some([1_720.0, 16_100.0, 88_000.0][si]),
            taker_buy_sell: Some([0.72, 1.14, 1.09][si]),
            spot_price: Some(price * [0.9996, 1.0003, 0.9992][si]),
            funding_hist,
            oi_hist,
            oi_hist_period: "5m".to_string(),
            hist_updated: now,
            funding_hist_updated: now,
            oi_updated: now,
            ls_updated: now,
            spot_updated: now,
            extra_updated: now,
            exchanges: ExchangeQuotes {
                bybit_price: Some(price * [1.00018, 0.99985, 1.00025][si]),
                bybit_funding: Some([0.00014, -0.00019, 0.00029][si]),
                okx_price: Some(price * [0.99989, 1.00021, 0.99972][si]),
                okx_funding: Some([0.00005, -0.00031, 0.00018][si]),
                updated: now,
            },
        };

        let tick = TICK[si];
        let mut bids = Vec::new();
        let mut asks = Vec::new();
        for k in 0..20 {
            let bq = qty(&mut rng, si) * (1.0 + k as f64 * 0.12) * if k == 4 { 6.0 } else { 1.0 };
            let aq = qty(&mut rng, si) * (1.0 + k as f64 * 0.09) * if k == 6 { 5.5 } else { 1.0 };
            bids.push(Level {
                price: round_tick(price - tick * (k as f64 + 1.0), tick),
                qty: bq,
            });
            asks.push(Level {
                price: round_tick(price + tick * k as f64, tick),
                qty: aq,
            });
        }
        app.books[si].set(bids, asks, now);

        // Sample depth snapshot (BTC only): 120 levels on each side, with two walls
        if si == 0 {
            let (mut d_bids, mut d_asks) = (Vec::new(), Vec::new());
            for k in 0..120 {
                let t = k as f64;
                let bq = qty(&mut rng, si) * (1.0 + t * 0.05) * if k == 37 { 5.0 } else { 1.0 };
                let aq = qty(&mut rng, si) * (1.0 + t * 0.04) * if k == 52 { 4.0 } else { 1.0 };
                d_bids.push(Level {
                    price: round_tick(price - tick * 25.0 * (t + 1.0), tick),
                    qty: bq,
                });
                d_asks.push(Level {
                    price: round_tick(price + tick * 25.0 * t, tick),
                    qty: aq,
                });
            }
            app.set_depth_chart(d_bids, d_asks);
        }

        let mut tape = VecDeque::new();
        let mut ts = now;
        for k in 0..80u64 {
            ts -= rng.range(30.0, 900.0) as i64;
            let p = round_tick(price * (1.0 + rng.sym() * MOVE[TF_1S] * 2.5), tick);
            let q = qty(&mut rng, si);
            tape.push_back(Trade {
                id: 1_000_000 - k,
                price: p,
                qty: q,
                quote_qty: p * q,
                ts,
                sell: rng.f64() < 0.5,
            });
        }
        app.tape[si] = tape;
    }

    // Sample scanner, heatmap (Top 20), and Anomaly Radar
    let rows = vec![
        ScannerRow {
            pair: "BTCUSDT".into(),
            label: "BTC".into(),
            price: 61_166.8,
            chg_pct: 3.15,
            qvol: 9_850_000_000.0,
            funding: Some(0.00010),
            decimals: 1,
        },
        ScannerRow {
            pair: "ETHUSDT".into(),
            label: "ETH".into(),
            price: 3_120.45,
            chg_pct: 2.18,
            qvol: 6_140_000_000.0,
            funding: Some(0.00012),
            decimals: 2,
        },
        ScannerRow {
            pair: "SOLUSDT".into(),
            label: "SOL".into(),
            price: 184.25,
            chg_pct: 8.42,
            qvol: 2_310_000_000.0,
            funding: Some(0.00024),
            decimals: 2,
        },
        ScannerRow {
            pair: "BNBUSDT".into(),
            label: "BNB".into(),
            price: 598.40,
            chg_pct: 1.45,
            qvol: 1_450_000_000.0,
            funding: Some(0.00008),
            decimals: 2,
        },
        ScannerRow {
            pair: "DOGEUSDT".into(),
            label: "DOGE".into(),
            price: 0.08192,
            chg_pct: -6.25,
            qvol: 1_120_000_000.0,
            funding: Some(-0.00041),
            decimals: 5,
        },
        ScannerRow {
            pair: "XRPUSDT".into(),
            label: "XRP".into(),
            price: 0.6142,
            chg_pct: 4.82,
            qvol: 980_000_000.0,
            funding: Some(0.00015),
            decimals: 4,
        },
        ScannerRow {
            pair: "AVAXUSDT".into(),
            label: "AVAX".into(),
            price: 34.80,
            chg_pct: -2.14,
            qvol: 720_000_000.0,
            funding: Some(-0.00009),
            decimals: 2,
        },
        ScannerRow {
            pair: "LINKUSDT".into(),
            label: "LINK".into(),
            price: 16.45,
            chg_pct: 5.31,
            qvol: 640_000_000.0,
            funding: Some(0.00019),
            decimals: 3,
        },
        ScannerRow {
            pair: "SUIUSDT".into(),
            label: "SUI".into(),
            price: 1.924,
            chg_pct: 11.40,
            qvol: 590_000_000.0,
            funding: Some(0.00031),
            decimals: 4,
        },
        ScannerRow {
            pair: "ADAUSDT".into(),
            label: "ADA".into(),
            price: 0.4510,
            chg_pct: -0.84,
            qvol: 520_000_000.0,
            funding: Some(0.00004),
            decimals: 4,
        },
        ScannerRow {
            pair: "PEPEUSDT".into(),
            label: "PEPE".into(),
            price: 0.00942,
            chg_pct: -7.10,
            qvol: 495_000_000.0,
            funding: Some(-0.00028),
            decimals: 6,
        },
        ScannerRow {
            pair: "NEARUSDT".into(),
            label: "NEAR".into(),
            price: 5.24,
            chg_pct: 3.90,
            qvol: 460_000_000.0,
            funding: Some(0.00011),
            decimals: 3,
        },
        ScannerRow {
            pair: "ZECUSDT".into(),
            label: "ZEC".into(),
            price: 1_153.50,
            chg_pct: -4.12,
            qvol: 412_000_000.0,
            funding: Some(-0.00034),
            decimals: 2,
        },
        ScannerRow {
            pair: "APTUSDT".into(),
            label: "APT".into(),
            price: 9.85,
            chg_pct: 2.65,
            qvol: 390_000_000.0,
            funding: Some(0.00009),
            decimals: 3,
        },
        ScannerRow {
            pair: "ARBUSDT".into(),
            label: "ARB".into(),
            price: 0.784,
            chg_pct: -3.20,
            qvol: 365_000_000.0,
            funding: Some(-0.00012),
            decimals: 4,
        },
        ScannerRow {
            pair: "OPUSDT".into(),
            label: "OP".into(),
            price: 1.842,
            chg_pct: 0.45,
            qvol: 340_000_000.0,
            funding: Some(0.00006),
            decimals: 4,
        },
        ScannerRow {
            pair: "WIFUSDT".into(),
            label: "WIF".into(),
            price: 2.38,
            chg_pct: 9.15,
            qvol: 325_000_000.0,
            funding: Some(0.00027),
            decimals: 3,
        },
        ScannerRow {
            pair: "TONUSDT".into(),
            label: "TON".into(),
            price: 5.42,
            chg_pct: -1.35,
            qvol: 310_000_000.0,
            funding: Some(0.00003),
            decimals: 3,
        },
        ScannerRow {
            pair: "LTCUSDT".into(),
            label: "LTC".into(),
            price: 78.90,
            chg_pct: 0.92,
            qvol: 295_000_000.0,
            funding: Some(0.00007),
            decimals: 2,
        },
        ScannerRow {
            pair: "DOTUSDT".into(),
            label: "DOT".into(),
            price: 5.18,
            chg_pct: -5.40,
            qvol: 280_000_000.0,
            funding: Some(-0.00018),
            decimals: 3,
        },
    ];
    // The first snapshot has no previous data to compare against: the radar is filled with the
    // 24h moves and marked `live = false`
    app.apply_scanner_snapshot(rows, now);

    // Sample paper account & journal
    let _ = app.paper.open_market(Position {
        symbol: "BTCUSDT".into(),
        side: Side::Long,
        entry: 61_095.0,
        qty: 0.25,
        leverage: 10.0,
        tp: Some(61_290.0),
        sl: Some(60_960.0),
    });
    app.paper.journal.push(crate::paper::JournalEntry {
        symbol: "ETHUSDT".into(),
        side: Side::Long,
        entry: 3_040.0,
        exit: 3_125.0,
        qty: 2.0,
        leverage: 10.0,
        pnl: 162.4,
        roe_pct: 26.7,
        reason: "TP".into(),
        closed_at: now - 3_600_000,
    });
    app.paper.journal.push(crate::paper::JournalEntry {
        symbol: "SOLUSDT".into(),
        side: Side::Short,
        entry: 181.0,
        exit: 184.0,
        qty: 15.0,
        leverage: 5.0,
        pnl: -47.2,
        roe_pct: -8.7,
        reason: "SL".into(),
        closed_at: now - 1_800_000,
    });
    app.paper.equity_history = vec![10_000.0, 10_045.0, 10_162.4, 10_115.2, 10_244.4];

    // Sample read-only live account summary (for the section in the Portfolio screen)
    app.live_account = Some(LiveAccount {
        wallet_balance: 2_345.67,
        unrealized_pnl: 128.4,
        positions: vec![
            LivePosition {
                symbol: "BTCUSDT".into(),
                side: Side::Long,
                entry: 60_650.0,
                qty: 0.05,
                leverage: 10.0,
                mark: 61_166.8,
                pnl: 25.8,
            },
            LivePosition {
                symbol: "SOLUSDT".into(),
                side: Side::Short,
                entry: 190.40,
                qty: 12.0,
                leverage: 5.0,
                mark: 184.25,
                pnl: 73.8,
            },
            LivePosition {
                symbol: "ETHUSDT".into(),
                side: Side::Long,
                entry: 3_140.0,
                qty: 1.2,
                leverage: 20.0,
                mark: 3_120.45,
                pnl: 28.8,
            },
        ],
        updated: now,
        error: None,
    });

    app.last_data = now;
    app.ws_online = true;
    app.latency_ms = Some(42);
    app
}

/// Sample app state at the current time; see [`sample_app_at`].
pub fn sample_app() -> App {
    sample_app_at(now_ms())
}
