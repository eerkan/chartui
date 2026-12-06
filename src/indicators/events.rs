//! Event detection: divergences, market structure (BOS/CHoCH), and candle patterns.

use super::osc::rsi;
use super::volume::cvd;

use crate::app::Candle;
use crate::t;

/// The indicator the divergence comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DivKind {
    /// RSI divergence
    Rsi,
    /// CVD divergence
    Cvd,
}

/// RSI / CVD bullish or bearish divergence
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Divergence {
    /// Candle index of the event
    pub idx: usize,
    /// `true`: bullish divergence
    pub bullish: bool,
    /// Source indicator
    pub kind: DivKind,
    /// Price at the time of the event
    pub price: f64,
}

/// Finds RSI and CVD divergences by comparing pivot lows/highs (noise-free).
#[must_use]
pub fn divergences(candles: &[Candle], rsi_period: usize) -> Vec<Divergence> {
    const W: usize = 3;
    if candles.len() < rsi_period + W * 4 {
        return Vec::new();
    }
    let closes: Vec<f64> = candles.iter().map(|c| c.close).collect();
    let r = rsi(&closes, rsi_period);
    let cv = cvd(candles);

    let mut pivot_lows = Vec::new();
    let mut pivot_highs = Vec::new();
    for i in W..(candles.len().saturating_sub(W)) {
        let lo = candles[i].low;
        let hi = candles[i].high;
        let is_low = (i - W..=i + W).all(|j| j == i || candles[j].low >= lo);
        let is_high = (i - W..=i + W).all(|j| j == i || candles[j].high <= hi);
        if is_low {
            pivot_lows.push(i);
        }
        if is_high {
            pivot_highs.push(i);
        }
    }

    let mut out = Vec::new();
    // Bullish divergence: price makes a lower low, RSI or CVD a higher low
    for win in pivot_lows.windows(2) {
        let (p1, p2) = (win[0], win[1]);
        if p2 - p1 < 5 || p2 - p1 > 60 {
            continue;
        }
        if candles[p2].low < candles[p1].low * 0.9995 {
            if let (Some(r1), Some(r2)) = (r[p1], r[p2])
                && r2 > r1 + 2.0
                && r1 < 42.0
            {
                out.push(Divergence {
                    idx: p2,
                    bullish: true,
                    kind: DivKind::Rsi,
                    price: candles[p2].low,
                });
                continue;
            }
            if cv[p2].cum > cv[p1].cum {
                out.push(Divergence {
                    idx: p2,
                    bullish: true,
                    kind: DivKind::Cvd,
                    price: candles[p2].low,
                });
            }
        }
    }
    // Bearish divergence: price makes a higher high, RSI or CVD a lower high
    for win in pivot_highs.windows(2) {
        let (p1, p2) = (win[0], win[1]);
        if p2 - p1 < 5 || p2 - p1 > 60 {
            continue;
        }
        if candles[p2].high > candles[p1].high * 1.0005 {
            if let (Some(r1), Some(r2)) = (r[p1], r[p2])
                && r2 + 2.0 < r1
                && r1 > 58.0
            {
                out.push(Divergence {
                    idx: p2,
                    bullish: false,
                    kind: DivKind::Rsi,
                    price: candles[p2].high,
                });
                continue;
            }
            if cv[p2].cum < cv[p1].cum {
                out.push(Divergence {
                    idx: p2,
                    bullish: false,
                    kind: DivKind::Cvd,
                    price: candles[p2].high,
                });
            }
        }
    }
    out
}

/// The type of market structure event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StructureKind {
    /// Break of Structure in an uptrend
    BosUp,
    /// Break of Structure in a downtrend
    BosDown,
    /// Change of Character to the upside
    ChochUp,
    /// Change of Character to the downside
    ChochDown,
}

// ----------------------------------------------------------------------------
impl StructureKind {
    /// Short label on the chart.
    #[must_use]
    pub const fn tag(self) -> &'static str {
        match self {
            Self::BosUp => "BOS↑",
            Self::BosDown => "BOS↓",
            Self::ChochUp => "CHoCH↑",
            Self::ChochDown => "CHoCH↓",
        }
    }
    /// Whether the event is bullish.
    pub const fn bullish(self) -> bool {
        matches!(self, Self::BosUp | Self::ChochUp)
    }
}

/// A market structure event.
#[derive(Clone, Copy, Debug)]
pub struct StructureEvent {
    /// Candle index
    pub idx: usize,
    /// The broken level
    pub price: f64,
    /// Event type
    pub kind: StructureKind,
}

/// Automatic market structure (BOS / CHoCH): emits a signal when 3-bar swing highs/lows break.
// The parallel names for the low/high pairs (`last_sl`/`last_sh`, `is_sl`/`is_sh`) are intentional
#[allow(clippy::similar_names)]
#[must_use]
pub fn market_structure(candles: &[Candle]) -> Vec<StructureEvent> {
    let n = candles.len();
    if n < 12 {
        return Vec::new();
    }
    let w = 3usize;
    let mut last_sh: Option<f64> = None;
    let mut last_sl: Option<f64> = None;
    let mut trend: i8 = 0; // +1 uptrend, -1 downtrend
    let mut out = Vec::new();
    let mut sh_broken = false;
    let mut sl_broken = false;

    for i in w..n {
        if i >= 2 * w {
            let p = i - w;
            let is_sh = (p - w..=p + w).all(|j| j == p || candles[p].high >= candles[j].high);
            let is_sl = (p - w..=p + w).all(|j| j == p || candles[p].low <= candles[j].low);
            if is_sh {
                last_sh = Some(candles[p].high);
                sh_broken = false;
            }
            if is_sl {
                last_sl = Some(candles[p].low);
                sl_broken = false;
            }
        }
        let close = candles[i].close;
        if let Some(sh) = last_sh
            && !sh_broken
            && close > sh
        {
            let kind = if trend == -1 {
                StructureKind::ChochUp
            } else {
                StructureKind::BosUp
            };
            out.push(StructureEvent {
                idx: i,
                price: sh,
                kind,
            });
            trend = 1;
            sh_broken = true;
        }
        if let Some(sl) = last_sl
            && !sl_broken
            && close < sl
        {
            let kind = if trend == 1 {
                StructureKind::ChochDown
            } else {
                StructureKind::BosDown
            };
            out.push(StructureEvent {
                idx: i,
                price: sl,
                kind,
            });
            trend = -1;
            sl_broken = true;
        }
    }
    out
}

/// A recognized candle pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CandlePatternKind {
    /// Bullish engulfing
    BullEngulf,
    /// Bearish engulfing
    BearEngulf,
    /// Hammer
    Hammer,
    /// Shooting star
    ShootingStar,
    /// Doji
    Doji,
}

// ----------------------------------------------------------------------------
impl CandlePatternKind {
    /// Short label on the chart.
    #[must_use]
    pub fn tag(self) -> &'static str {
        match self {
            Self::BullEngulf => "ENG↑",
            Self::BearEngulf => "ENG↓",
            Self::Hammer => t!("HAM↑"),
            Self::ShootingStar => t!("SS↓"),
            Self::Doji => "DOJI",
        }
    }
    /// Direction of the pattern; `None` for the indecisive (Doji).
    pub const fn bullish(self) -> Option<bool> {
        match self {
            Self::BullEngulf | Self::Hammer => Some(true),
            Self::BearEngulf | Self::ShootingStar => Some(false),
            Self::Doji => None,
        }
    }
}

/// A recognized candle pattern.
#[derive(Clone, Copy, Debug)]
pub struct CandlePattern {
    /// Candle index
    pub idx: usize,
    /// Price where the label is drawn
    pub price: f64,
    /// The pattern
    pub kind: CandlePatternKind,
}

/// Classic candle patterns (Engulfing, Hammer, Shooting Star, Doji).
#[must_use]
pub fn candle_patterns(candles: &[Candle]) -> Vec<CandlePattern> {
    let mut out = Vec::new();
    let mut last_idx = 0usize;
    for i in 1..candles.len() {
        let p = candles[i - 1];
        let c = candles[i];
        let range = (c.high - c.low).max(1e-12);
        let body = (c.close - c.open).abs();
        let upper = c.high - c.open.max(c.close);
        let lower = c.open.min(c.close) - c.low;
        let p_body = (p.close - p.open).abs();

        let kind = if p.close < p.open
            && c.close > c.open
            && body > p_body * 1.15
            && c.open <= p.close
            && c.close >= p.open
        {
            Some((CandlePatternKind::BullEngulf, c.low))
        } else if p.close > p.open
            && c.close < c.open
            && body > p_body * 1.15
            && c.open >= p.close
            && c.close <= p.open
        {
            Some((CandlePatternKind::BearEngulf, c.high))
        } else if lower >= body * 2.4 && upper <= body * 0.5 && body / range >= 0.12 {
            Some((CandlePatternKind::Hammer, c.low))
        } else if upper >= body * 2.4 && lower <= body * 0.5 && body / range >= 0.12 {
            Some((CandlePatternKind::ShootingStar, c.high))
        } else if body / range <= 0.06 && range > 0.0 && i.saturating_sub(last_idx) >= 6 {
            Some((CandlePatternKind::Doji, c.high))
        } else {
            None
        };
        if let Some((kind, price)) = kind
            && (i.saturating_sub(last_idx) >= 3 || out.is_empty())
        {
            out.push(CandlePattern {
                idx: i,
                price,
                kind,
            });
            last_idx = i;
        }
    }
    out
}
