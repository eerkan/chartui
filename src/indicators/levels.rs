//! Price levels: Fibonacci retracements and liquidation clusters.

use crate::app::Candle;

use crate::num::{is_pos, is_pos_finite, is_up};

/// Fibonacci retracement ratios.
pub const FIB_RATIOS: [f64; 5] = [0.236, 0.382, 0.5, 0.618, 0.786];

/// Automatic Fibonacci retracement levels for the visible window
#[derive(Clone, Debug, PartialEq)]
pub struct FibLevels {
    /// Highest price in the window
    pub high: f64,
    /// Lowest price in the window
    pub low: f64,
    /// `true`: the low precedes the high (retracement of an uptrend)
    pub uptrend: bool,
    /// (ratio, price) for each ratio
    pub levels: [(f64, f64); 5],
}

/// Builds Fibonacci levels from the window high and low; `None` with fewer than two candles.
#[must_use]
pub fn fibonacci_levels(candles: &[Candle]) -> Option<FibLevels> {
    if candles.len() < 2 {
        return None;
    }
    let (mut lo, mut lo_i) = (f64::MAX, 0usize);
    let (mut hi, mut hi_i) = (f64::MIN, 0usize);
    for (i, c) in candles.iter().enumerate() {
        if c.low < lo {
            lo = c.low;
            lo_i = i;
        }
        if c.high > hi {
            hi = c.high;
            hi_i = i;
        }
    }
    if !is_up(lo, hi) {
        return None;
    }
    let uptrend = lo_i <= hi_i;
    let span = hi - lo;
    let mut levels = [(0.0, 0.0); 5];
    for (k, &r) in FIB_RATIOS.iter().enumerate() {
        let price = if uptrend {
            hi - span * r
        } else {
            lo + span * r
        };
        levels[k] = (r, price);
    }
    Some(FibLevels {
        high: hi,
        low: lo,
        uptrend,
        levels,
    })
}

/// Estimated liquidation cluster.
#[derive(Clone, Copy, Debug)]
pub struct LiqCluster {
    /// Estimated liquidation price
    pub price: f64,
    /// Leverage
    pub leverage: u16,
    /// `true`: liquidation of short positions
    pub is_short_liq: bool,
    /// Relative strength
    pub strength: f64, // 0..=1
}

/// Estimated leveraged liquidation clusters (10x / 25x / 50x / 100x).
///
/// Binance does not publish liquidation levels, so these levels are *estimates*. The 3-bar swing
/// lows (long entries) and swing highs (short entries) within the last 120 candles are weighted
/// by volume; the heaviest swing point is taken as the entry zone. The liquidation price of an
/// isolated-margin position is roughly `entry × (1 − 1/leverage + maintenance margin)`; the
/// maintenance margin is taken as `0.5%`.
#[must_use]
pub fn liquidation_clusters(candles: &[Candle], last_price: f64) -> Vec<LiqCluster> {
    const WINDOW: usize = 120;
    const WING: usize = 3;
    const MAINT_MARGIN: f64 = 0.005;
    // (price, volume) pair
    type WeightedPrice = (f64, f64);
    let n = candles.len();
    if n < 2 * WING + 1 || !is_pos(last_price) {
        return Vec::new();
    }
    let first = n.saturating_sub(WINDOW);

    // (price, volume) pairs: heaviest swing low / swing high
    let (mut lo_pt, mut hi_pt): (Option<WeightedPrice>, Option<WeightedPrice>) = (None, None);
    let mut max_vol = 0.0f64;
    for p in first + WING..n.saturating_sub(WING) {
        let c = candles[p];
        if !is_pos_finite(c.low) || !c.high.is_finite() {
            continue;
        }
        max_vol = max_vol.max(c.volume);
        let is_lo = (p - WING..=p + WING).all(|j| j == p || candles[j].low >= c.low);
        let is_hi = (p - WING..=p + WING).all(|j| j == p || candles[j].high <= c.high);
        if is_lo && lo_pt.is_none_or(|(_, v)| c.volume > v) {
            lo_pt = Some((c.low, c.volume));
        }
        if is_hi && hi_pt.is_none_or(|(_, v)| c.volume > v) {
            hi_pt = Some((c.high, c.volume));
        }
    }
    if !is_pos(max_vol) {
        return Vec::new();
    }

    let mut out = Vec::with_capacity(8);
    let push =
        |entry: f64, lev: u16, is_short_liq: bool, weight: f64, out: &mut Vec<LiqCluster>| {
            // A long liquidation sits below the entry, a short liquidation above it
            let dist = (1.0 / lev as f64 - MAINT_MARGIN).max(0.002);
            let price = if is_short_liq {
                entry * (1.0 + dist)
            } else {
                entry * (1.0 - dist)
            };
            // Only those on the correct side of the current price matter (not yet triggered)
            let relevant = if is_short_liq {
                price > last_price
            } else {
                price < last_price
            };
            if relevant && price.is_finite() && price > 0.0 {
                out.push(LiqCluster {
                    price,
                    leverage: lev,
                    is_short_liq,
                    strength: (0.3 + 0.7 * weight).clamp(0.0, 1.0),
                });
            }
        };

    for lev in [100u16, 50, 25, 10] {
        if let Some((entry, vol)) = lo_pt {
            push(entry, lev, false, vol / max_vol, &mut out);
        }
        if let Some((entry, vol)) = hi_pt {
            push(entry, lev, true, vol / max_vol, &mut out);
        }
    }
    out
}
