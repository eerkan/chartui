//! Trend indicators: Supertrend and Ichimoku.

use super::osc::atr;

use crate::app::Candle;

/// Default Supertrend period
pub const SUPERTREND_PERIOD: usize = 10;

/// Default Supertrend multiplier
pub const SUPERTREND_MULT: f64 = 3.0;

/// Supertrend value of one candle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SupertrendPoint {
    /// Value of the trend line
    pub value: f64,
    /// `true`: uptrend (line below the price)
    pub bullish: bool,
}

/// Standard Supertrend indicator (HL/2 ± mult * ATR)
#[must_use]
pub fn supertrend(candles: &[Candle], period: usize, mult: f64) -> Vec<Option<SupertrendPoint>> {
    let a = atr(candles, period);
    let mut out = vec![None; candles.len()];
    let mut final_upper = 0.0;
    let mut final_lower = 0.0;
    let mut bullish = true;
    let mut started = false;

    for i in 0..candles.len() {
        let Some(av) = a[i] else { continue };
        let c = candles[i];
        let hl2 = f64::midpoint(c.high, c.low);
        let basic_upper = hl2 + mult * av;
        let basic_lower = hl2 - mult * av;

        if started {
            let prev_close = candles[i - 1].close;
            final_upper = if basic_upper < final_upper || prev_close > final_upper {
                basic_upper
            } else {
                final_upper
            };
            final_lower = if basic_lower > final_lower || prev_close < final_lower {
                basic_lower
            } else {
                final_lower
            };
            if bullish && c.close < final_lower {
                bullish = false;
            } else if !bullish && c.close > final_upper {
                bullish = true;
            }
        } else {
            final_upper = basic_upper;
            final_lower = basic_lower;
            bullish = c.close >= hl2;
            started = true;
        }
        out[i] = Some(SupertrendPoint {
            value: if bullish { final_lower } else { final_upper },
            bullish,
        });
    }
    out
}

// ---- v0.6.0: Ichimoku, StochRSI, Market Structure (BOS/CHoCH), Candle Patterns, Liquidation --

/// Ichimoku values of one candle.
#[derive(Clone, Copy, Debug)]
pub struct IchimokuPoint {
    /// Tenkan-sen (9)
    pub tenkan: Option<f64>,
    /// Kijun-sen (26)
    pub kijun: Option<f64>,
    /// Senkou A (shifted 26 bars)
    pub span_a: Option<f64>,
    /// Senkou B (shifted 26 bars)
    pub span_b: Option<f64>,
}

/// How far ahead of its candle the Ichimoku cloud lies: a Senkou span is plotted
/// [`KUMO_SHIFT`] periods after the candle it is computed from.
pub const KUMO_SHIFT: usize = 26;

/// The cloud ahead: for each of the `count` periods after the newest candle, the Senkou A and
/// Senkou B spans the cloud takes there. They need nothing but the candles that exist: a span
/// is computed from a candle and plotted [`KUMO_SHIFT`] periods later.
///
/// # Examples
///
/// With 80 flat candles the cloud ahead is flat too. With 60 candles the candle behind the
/// cloud of the next period has enough behind it for the Senkou A span but not for the Senkou B
/// span (52); with 20 the spans plotted ahead would come from candles before the first one.
///
/// ```
/// use tui_btc::app::candle_at;
/// use tui_btc::indicators::ichimoku_forward;
///
/// let flat: Vec<_> = (0..80).map(|i| candle_at(i * 60_000, 100.0)).collect();
/// assert_eq!(ichimoku_forward(&flat, 3), vec![(Some(100.0), Some(100.0)); 3]);
/// assert_eq!(ichimoku_forward(&flat[..60], 1), vec![(Some(100.0), None)]);
/// assert_eq!(ichimoku_forward(&flat[..20], 1), vec![(None, None)]);
/// ```
#[must_use]
pub fn ichimoku_forward(candles: &[Candle], count: usize) -> Vec<(Option<f64>, Option<f64>)> {
    let newest = candles.len() as i64 - 1;
    (1..=count)
        .map(|k| {
            // The candle whose spans are plotted `k` periods after the newest one
            let at = newest + k as i64 - KUMO_SHIFT as i64;
            if at < 0 {
                return (None, None);
            }
            let at = at as usize;
            let span_a = match (mid_hl(candles, at, 9), mid_hl(candles, at, 26)) {
                (Some(t), Some(k)) => Some(f64::midpoint(t, k)),
                _ => None,
            };
            (span_a, mid_hl(candles, at, 52))
        })
        .collect()
}

fn mid_hl(candles: &[Candle], end: usize, period: usize) -> Option<f64> {
    if end + 1 < period {
        return None;
    }
    let slice = &candles[end + 1 - period..=end];
    let hi = slice.iter().map(|c| c.high).fold(f64::MIN, f64::max);
    let lo = slice.iter().map(|c| c.low).fold(f64::MAX, f64::min);
    Some(f64::midpoint(hi, lo))
}

/// Ichimoku Cloud (9 / 26 / 52). `span_a` and `span_b` are returned aligned under the current
/// candle (the Senkou A/B projection from [`KUMO_SHIFT`] bars ago; the current value if not
/// enough bars). The cloud over the candles after the last one is [`ichimoku_forward`].
#[must_use]
pub fn ichimoku(candles: &[Candle]) -> Vec<IchimokuPoint> {
    let n = candles.len();
    let mut raw_t = vec![None; n];
    let mut raw_k = vec![None; n];
    let mut raw_b = vec![None; n];
    for i in 0..n {
        raw_t[i] = mid_hl(candles, i, 9);
        raw_k[i] = mid_hl(candles, i, 26);
        raw_b[i] = mid_hl(candles, i, 52);
    }
    let shift = KUMO_SHIFT;
    (0..n)
        .map(|i| {
            let src = i.saturating_sub(shift);
            let span_a = if i >= shift {
                match (raw_t[src], raw_k[src]) {
                    (Some(t), Some(k)) => Some(f64::midpoint(t, k)),
                    _ => None,
                }
            } else {
                match (raw_t[i], raw_k[i]) {
                    (Some(t), Some(k)) => Some(f64::midpoint(t, k)),
                    _ => None,
                }
            };
            let span_b = if i >= shift { raw_b[src] } else { raw_b[i] };
            IchimokuPoint {
                tenkan: raw_t[i],
                kijun: raw_k[i],
                span_a,
                span_b,
            }
        })
        .collect()
}
