//! On-the-fly strategy backtest engine: 5 built-in strategies, fees and slippage from the
//! settings, and performance metrics.

use serde::{Deserialize, Serialize};

use crate::app::Candle;
use crate::indicators::{IndicatorConfig, bollinger, ema, macd, rsi, supertrend};
use crate::t;

/// The fees the `f` key of the backtest window steps through, in percent per side.
const FEES: [f64; 6] = [0.02, 0.04, 0.05, 0.07, 0.1, 0.2];

/// The slippage the `x` key steps through, in percent per side.
const SLIPPAGE: [f64; 5] = [0.0, 0.01, 0.02, 0.05, 0.1];

/// Costs and sides of a backtest.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BacktestSettings {
    /// Taker fee per side, in percent of the traded amount
    pub fee_pct: f64,
    /// Slippage per side, in percent of the price
    pub slippage_pct: f64,
    /// The sides the strategies may take
    pub direction: Direction,
}

impl Default for BacktestSettings {
    fn default() -> Self {
        Self {
            fee_pct: 0.04,
            slippage_pct: 0.0,
            direction: Direction::Both,
        }
    }
}

impl BacktestSettings {
    /// Cost of one side of a trade as a fraction of the traded amount: the fee and the slippage.
    #[must_use]
    pub fn side_cost(&self) -> f64 {
        ((self.fee_pct + self.slippage_pct) / 100.0).max(0.0)
    }
    /// The next fee of the usual ones (the first one again after the largest).
    pub fn next_fee(&mut self) {
        self.fee_pct = next_in(&FEES, self.fee_pct);
    }
    /// The next slippage of the usual ones (the first one again after the largest).
    pub fn next_slippage(&mut self) {
        self.slippage_pct = next_in(&SLIPPAGE, self.slippage_pct);
    }
    /// Values read from a file, kept to what a cost can be.
    #[must_use]
    pub fn sanitized(self) -> Self {
        Self {
            fee_pct: keep_cost(self.fee_pct, 0.04),
            slippage_pct: keep_cost(self.slippage_pct, 0.0),
            direction: self.direction,
        }
    }
}

/// A cost as read from a file: a number from 0 to 5 percent; anything else is `fallback`.
fn keep_cost(value: f64, fallback: f64) -> f64 {
    if value.is_finite() {
        value.clamp(0.0, 5.0)
    } else {
        fallback
    }
}

/// The first value of `list` greater than `value` (within a thousandth of a percent); the first
/// one when `value` is the greatest or not in the list at all.
fn next_in(list: &[f64], value: f64) -> f64 {
    list.iter()
        .copied()
        .find(|v| *v > value + 0.001)
        .or_else(|| list.first().copied())
        .unwrap_or(value)
}

/// Which sides a backtest may take.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    /// Long and short, as the strategy signals
    #[default]
    Both,
    /// Only long: a short signal closes the long position
    Long,
    /// Only short: a long signal closes the short position
    Short,
}

impl Direction {
    /// The next one in the cycle of the `d` key: both, long, short.
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Both => Self::Long,
            Self::Long => Self::Short,
            Self::Short => Self::Both,
        }
    }
    /// The name in the interface language.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Both => t!("long + short"),
            Self::Long => t!("long only"),
            Self::Short => t!("short only"),
        }
    }
    /// Whether a signal in this direction opens a position.
    #[must_use]
    pub const fn allows(self, long: bool) -> bool {
        match self {
            Self::Both => true,
            Self::Long => long,
            Self::Short => !long,
        }
    }
}

/// A built-in strategy to backtest.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StrategyId {
    /// EMA cross
    #[default]
    EmaCross,
    /// RSI reversal
    RsiReversal,
    /// Bollinger reversion
    BollingerRevert,
    /// MACD cross
    MacdCross,
    /// Supertrend flip
    Supertrend,
}

/// The strategies, in cycling order.
pub const ALL_STRATEGIES: [StrategyId; 5] = [
    StrategyId::EmaCross,
    StrategyId::RsiReversal,
    StrategyId::BollingerRevert,
    StrategyId::MacdCross,
    StrategyId::Supertrend,
];

impl StrategyId {
    /// Display name in the interface language.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::EmaCross => t!("EMA Cross"),
            Self::RsiReversal => t!("RSI Reversal"),
            Self::BollingerRevert => t!("Bollinger Revert"),
            Self::MacdCross => t!("MACD Cross"),
            Self::Supertrend => "Supertrend",
        }
    }

    /// The next strategy in the cycle.
    #[must_use]
    pub fn next(self) -> Self {
        let i = ALL_STRATEGIES.iter().position(|s| *s == self).unwrap_or(0);
        ALL_STRATEGIES[(i + 1) % ALL_STRATEGIES.len()]
    }

    /// The previous strategy in the cycle.
    #[must_use]
    pub fn prev(self) -> Self {
        let i = ALL_STRATEGIES.iter().position(|s| *s == self).unwrap_or(0);
        ALL_STRATEGIES[(i + ALL_STRATEGIES.len() - 1) % ALL_STRATEGIES.len()]
    }
}

/// The candle where the strategy flips direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Signal {
    /// Candle index
    pub idx: usize,
    /// `true`: switching to long
    pub long: bool,
    /// The candle's close
    pub price: f64,
}

/// A closed backtest trade.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClosedTrade {
    /// Entry candle
    pub entry_idx: usize,
    /// Exit candle
    pub exit_idx: usize,
    /// `true`: long trade
    pub long: bool,
    /// Entry price
    pub entry_px: f64,
    /// Exit price
    pub exit_px: f64,
    /// Return after fees (%)
    pub pnl_pct: f64,
}

/// Backtest result of a single strategy; the equity curve starts at 100.
#[derive(Clone, Debug)]
pub struct BacktestReport {
    /// Which strategy
    pub strategy: StrategyId,
    /// Direction flips
    pub signals: Vec<Signal>,
    /// Closed trades
    pub trades: Vec<ClosedTrade>,
    /// Equity per candle (open position included)
    pub equity: Vec<f64>,
    /// Total return (%)
    pub net_return_pct: f64,
    /// Percentage of profitable trades
    pub win_rate_pct: f64,
    /// Gross profit / gross loss; `99.0` if there is no loss but a profit
    pub profit_factor: f64,
    /// Largest peak-to-trough drawdown (%)
    pub max_drawdown_pct: f64,
    /// Average return per trade (%)
    pub avg_trade_pct: f64,
    /// Sharpe ratio computed from trade returns
    pub sharpe: f64,
}

/// A trade's return on equity: costs are deducted and the result is capped at −100%. In the
/// unleveraged calculation the position can burn entirely; a sharp adverse move never pushes
/// equity below zero.
#[must_use]
fn net_return(raw: f64, costs: f64) -> f64 {
    (raw - costs).max(-1.0)
}

/// Runs the selected strategy over the given candle series, with the costs and the sides of
/// `settings`.
#[must_use]
pub fn run_backtest(
    candles: &[Candle],
    strategy: StrategyId,
    cfg: IndicatorConfig,
    settings: &BacktestSettings,
) -> BacktestReport {
    // One side of a trade: the fee and the slippage; a round trip pays it twice
    let cost = settings.side_cost();
    let n = candles.len();
    let closes: Vec<f64> = candles.iter().map(|c| c.close).collect();
    // Desired direction per candle: Some(true)=Long, Some(false)=Short, None=no signal
    let mut desired: Vec<Option<bool>> = vec![None; n];

    match strategy {
        StrategyId::EmaCross => {
            let fast = ema(&closes, cfg.ema[0]);
            let slow = ema(&closes, cfg.ema[1]);
            for i in 1..n {
                if let (Some(f0), Some(s0), Some(f1), Some(s1)) =
                    (fast[i - 1], slow[i - 1], fast[i], slow[i])
                {
                    if f0 <= s0 && f1 > s1 {
                        desired[i] = Some(true);
                    } else if f0 >= s0 && f1 < s1 {
                        desired[i] = Some(false);
                    }
                }
            }
        }
        StrategyId::RsiReversal => {
            let r = rsi(&closes, cfg.rsi_period);
            for i in 1..n {
                if let (Some(r0), Some(r1)) = (r[i - 1], r[i]) {
                    if r0 <= 30.0 && r1 > 30.0 {
                        desired[i] = Some(true);
                    } else if r0 >= 70.0 && r1 < 70.0 {
                        desired[i] = Some(false);
                    }
                }
            }
        }
        StrategyId::BollingerRevert => {
            let bb = bollinger(&closes, cfg.bb_period, cfg.bb_mult);
            for i in 1..n {
                if let Some((hi, _, lo)) = bb[i] {
                    if candles[i].close <= lo {
                        desired[i] = Some(true);
                    } else if candles[i].close >= hi {
                        desired[i] = Some(false);
                    }
                }
            }
        }
        StrategyId::MacdCross => {
            let m = macd(&closes, cfg.macd_fast, cfg.macd_slow, cfg.macd_signal);
            for i in 1..n {
                if let (Some(p0), Some(p1)) = (m[i - 1], m[i]) {
                    if p0.hist <= 0.0 && p1.hist > 0.0 {
                        desired[i] = Some(true);
                    } else if p0.hist >= 0.0 && p1.hist < 0.0 {
                        desired[i] = Some(false);
                    }
                }
            }
        }
        StrategyId::Supertrend => {
            let st = supertrend(candles, cfg.supertrend_period, cfg.supertrend_mult);
            for i in 1..n {
                if let (Some(s0), Some(s1)) = (st[i - 1], st[i]) {
                    if !s0.bullish && s1.bullish {
                        desired[i] = Some(true);
                    } else if s0.bullish && !s1.bullish {
                        desired[i] = Some(false);
                    }
                }
            }
        }
    }

    let mut signals = Vec::new();
    let mut trades = Vec::new();
    let mut equity = Vec::with_capacity(n);
    let mut eq = 100.0f64;
    let mut peak = eq;
    let mut max_dd = 0.0f64;
    let mut open: Option<(usize, bool, f64)> = None;

    for i in 0..n {
        let px = candles[i].close;
        if let Some(dir) = desired[i] {
            // A side the settings leave out is not taken: its signal only closes the open trade
            let enter = settings.direction.allows(dir);
            if let Some((eidx, el, epx)) = open {
                if el != dir {
                    let raw = if el {
                        (px - epx) / epx
                    } else {
                        (epx - px) / epx
                    };
                    let net = net_return(raw, cost * 2.0);
                    eq *= 1.0 + net;
                    trades.push(ClosedTrade {
                        entry_idx: eidx,
                        exit_idx: i,
                        long: el,
                        entry_px: epx,
                        exit_px: px,
                        pnl_pct: net * 100.0,
                    });
                    open = enter.then_some((i, dir, px));
                    if enter {
                        signals.push(Signal {
                            idx: i,
                            long: dir,
                            price: px,
                        });
                    }
                }
            } else if enter {
                open = Some((i, dir, px));
                signals.push(Signal {
                    idx: i,
                    long: dir,
                    price: px,
                });
            }
        }
        let cur_eq = if let Some((_, el, epx)) = open {
            let raw = if el {
                (px - epx) / epx
            } else {
                (epx - px) / epx
            };
            eq * (1.0 + net_return(raw, cost))
        } else {
            eq
        };
        peak = peak.max(cur_eq);
        if peak > 0.0 {
            max_dd = max_dd.max((peak - cur_eq) / peak * 100.0);
        }
        equity.push(cur_eq);
    }

    // If a position is still open on the last candle, close it and count it in the statistics
    if let (Some((eidx, el, epx)), Some(last)) = (open, candles.last())
        && last.close > 0.0
        && eidx + 1 < n
    {
        let raw = if el {
            (last.close - epx) / epx
        } else {
            (epx - last.close) / epx
        };
        let net = net_return(raw, cost * 2.0);
        eq *= 1.0 + net;
        trades.push(ClosedTrade {
            entry_idx: eidx,
            exit_idx: n - 1,
            long: el,
            entry_px: epx,
            exit_px: last.close,
            pnl_pct: net * 100.0,
        });
    }

    let wins = trades.iter().filter(|t| t.pnl_pct > 0.0).count();
    let gross_win: f64 = trades
        .iter()
        .filter(|t| t.pnl_pct > 0.0)
        .map(|t| t.pnl_pct)
        .sum();
    let gross_loss: f64 = trades
        .iter()
        .filter(|t| t.pnl_pct < 0.0)
        .map(|t| -t.pnl_pct)
        .sum();
    let win_rate_pct = if trades.is_empty() {
        0.0
    } else {
        wins as f64 / trades.len() as f64 * 100.0
    };
    let profit_factor = if gross_loss <= 1e-9 {
        if gross_win > 0.0 { 99.0 } else { 0.0 }
    } else {
        gross_win / gross_loss
    };
    let avg_trade_pct = if trades.is_empty() {
        0.0
    } else {
        trades.iter().map(|t| t.pnl_pct).sum::<f64>() / trades.len() as f64
    };
    let sharpe = if trades.len() >= 2 {
        let var = trades
            .iter()
            .map(|t| (t.pnl_pct - avg_trade_pct).powi(2))
            .sum::<f64>()
            / (trades.len() - 1) as f64;
        let sd = var.sqrt();
        if sd > 1e-9 {
            (avg_trade_pct / sd) * (trades.len() as f64).sqrt()
        } else {
            0.0
        }
    } else {
        0.0
    };

    BacktestReport {
        strategy,
        signals,
        trades,
        equity,
        net_return_pct: eq - 100.0,
        win_rate_pct,
        profit_factor,
        max_drawdown_pct: max_dd,
        avg_trade_pct,
        sharpe,
    }
}

/// Runs all 5 strategies on one candle series and returns a comparison list sorted by net return.
#[must_use]
pub fn compare_all_strategies(
    candles: &[Candle],
    cfg: IndicatorConfig,
    settings: &BacktestSettings,
) -> Vec<BacktestReport> {
    let mut reps: Vec<_> = ALL_STRATEGIES
        .iter()
        .map(|&s| run_backtest(candles, s, cfg, settings))
        .collect();
    reps.sort_by(|a, b| b.net_return_pct.total_cmp(&a.net_return_pct));
    reps
}

/// One line of a parameter sweep: the parameters of a run and its result.
#[derive(Clone, Debug)]
pub struct SweepRow {
    /// The parameters as text: `9/21` for an EMA cross, `10 x 3.0` for Supertrend
    pub label: String,
    /// These are the parameters of the indicator settings, the ones the detail view uses
    pub current: bool,
    /// The backtest with these parameters
    pub report: BacktestReport,
}

/// The parameters a strategy reads from the indicator settings, as text: `9/21` for the EMA
/// cross, `14` for the RSI, `20 x 2.0` for the Bollinger bands, `12/26/9` for the MACD and
/// `10 x 3.0` for the Supertrend.
#[must_use]
pub fn parameter_label(strategy: StrategyId, cfg: &IndicatorConfig) -> String {
    match strategy {
        StrategyId::EmaCross => format!("{}/{}", cfg.ema[0], cfg.ema[1]),
        StrategyId::RsiReversal => cfg.rsi_period.to_string(),
        StrategyId::BollingerRevert => format!("{} x {:.1}", cfg.bb_period, cfg.bb_mult),
        StrategyId::MacdCross => {
            format!("{}/{}/{}", cfg.macd_fast, cfg.macd_slow, cfg.macd_signal)
        }
        StrategyId::Supertrend => {
            format!("{} x {:.1}", cfg.supertrend_period, cfg.supertrend_mult)
        }
    }
}

/// The classic parameter sets of a strategy, in rising order of their main period: the EMA
/// pairs `5/20` to `50/200`, the RSI periods `7` to `25`, and so on. The indicator settings of
/// the chart come first, marked as current, unless one of the sets is the same.
#[must_use]
pub fn parameter_sets(
    strategy: StrategyId,
    current: IndicatorConfig,
) -> Vec<(IndicatorConfig, String)> {
    let mut sets: Vec<(IndicatorConfig, String)> = Vec::new();
    let mut push = |cfg: IndicatorConfig| {
        sets.push((cfg, parameter_label(strategy, &cfg)));
    };
    match strategy {
        StrategyId::EmaCross => {
            for (fast, slow) in [
                (5, 20),
                (8, 21),
                (9, 21),
                (10, 50),
                (12, 26),
                (20, 50),
                (26, 99),
                (50, 200),
            ] {
                let mut cfg = current;
                cfg.ema = [fast, slow, current.ema[2]];
                push(cfg);
            }
        }
        StrategyId::RsiReversal => {
            for period in [7, 9, 14, 21, 25] {
                let mut cfg = current;
                cfg.rsi_period = period;
                push(cfg);
            }
        }
        StrategyId::BollingerRevert => {
            for (period, mult) in [
                (10, 2.0),
                (14, 2.0),
                (20, 2.0),
                (20, 2.5),
                (20, 3.0),
                (26, 2.0),
                (26, 2.5),
            ] {
                let mut cfg = current;
                cfg.bb_period = period;
                cfg.bb_mult = mult;
                push(cfg);
            }
        }
        StrategyId::MacdCross => {
            for (fast, slow, signal) in [
                (5, 35, 5),
                (8, 17, 9),
                (12, 26, 9),
                (12, 26, 5),
                (19, 39, 9),
            ] {
                let mut cfg = current;
                cfg.macd_fast = fast;
                cfg.macd_slow = slow;
                cfg.macd_signal = signal;
                push(cfg);
            }
        }
        StrategyId::Supertrend => {
            for (period, mult) in [
                (7, 2.0),
                (10, 2.0),
                (10, 3.0),
                (10, 4.0),
                (14, 2.0),
                (14, 3.0),
                (20, 3.0),
            ] {
                let mut cfg = current;
                cfg.supertrend_period = period;
                cfg.supertrend_mult = mult;
                push(cfg);
            }
        }
    }
    let mine = parameter_label(strategy, &current);
    if !sets.iter().any(|(_, label)| *label == mine) {
        sets.insert(0, (current, mine));
    }
    sets
}

/// Runs a strategy over its classic parameter sets ([`parameter_sets`]) with the costs and the
/// sides of `settings`. The rows keep the order of the parameters, so that a trend from a short
/// period to a long one is visible; the best net return is found by comparing the rows.
#[must_use]
pub fn sweep(
    candles: &[Candle],
    strategy: StrategyId,
    current: IndicatorConfig,
    settings: &BacktestSettings,
) -> Vec<SweepRow> {
    parameter_sets(strategy, current)
        .into_iter()
        .map(|(cfg, label)| {
            let is_current = cfg == current;
            SweepRow {
                label,
                current: is_current,
                report: run_backtest(candles, strategy, cfg, settings),
            }
        })
        .collect()
}
