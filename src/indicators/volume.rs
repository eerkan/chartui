//! Volume-based indicators: VWAP, CVD and volume profile.

use crate::app::Candle;

use crate::num::{is_pos_finite, is_up};

const DAY_MS: i64 = 86_400_000;

/// Session VWAP reset at the UTC day start (typical price = (H + L + C) / 3).
#[must_use]
pub fn vwap(candles: &[Candle]) -> Vec<Option<f64>> {
    let mut out = Vec::with_capacity(candles.len());
    let mut cur_day: Option<i64> = None;
    let mut pv_sum = 0.0;
    let mut v_sum = 0.0;
    for c in candles {
        let day = c.open_time.div_euclid(DAY_MS);
        if cur_day != Some(day) {
            cur_day = Some(day);
            pv_sum = 0.0;
            v_sum = 0.0;
        }
        let typical = (c.high + c.low + c.close) / 3.0;
        let vol = c.volume.max(0.0);
        pv_sum += typical * vol;
        v_sum += vol;
        out.push(if v_sum > 0.0 {
            Some(pv_sum / v_sum)
        } else {
            Some(typical)
        });
    }
    out
}

/// CVD (Cumulative Volume Delta) point: the candle's net volume delta and the cumulative total.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CvdPoint {
    /// The candle's net volume delta (buy − sell)
    pub delta: f64,
    /// Cumulative total
    pub cum: f64,
}

/// For each candle `delta = buy_vol - sell_vol = 2 * buy_vol - vol`, plus the cumulative CVD
/// series. When `buy_volume` is unknown (0 with volume > 0) it is estimated from the candle's
/// direction.
///
/// # Examples
///
/// ```
/// use tui_btc::app::Candle;
/// use tui_btc::indicators::cvd;
/// let mk = |buy| Candle { volume: 10.0, buy_volume: buy, ..Candle::default() };
/// // 60% of the volume is buy: delta = 2 * 6 - 10 = +2; 40%: -2
/// let c = cvd(&[mk(6.0), mk(4.0)]);
/// let got: Vec<(f64, f64)> = c.iter().map(|p| (p.delta, p.cum)).collect();
/// assert_eq!(got, vec![(2.0, 2.0), (-2.0, 0.0)]);
/// ```
#[must_use]
pub fn cvd(candles: &[Candle]) -> Vec<CvdPoint> {
    let mut out = Vec::with_capacity(candles.len());
    let mut cum = 0.0;
    for c in candles {
        let delta = if c.buy_volume > 0.0 && c.volume > 0.0 {
            let buy = c.buy_volume.min(c.volume);
            2.0 * buy - c.volume
        } else if c.volume > 0.0 {
            if c.close >= c.open {
                c.volume * 0.5
            } else {
                -c.volume * 0.5
            }
        } else {
            0.0
        };
        cum += delta;
        out.push(CvdPoint { delta, cum });
    }
    out
}

/// Volume Profile (VPVR) bin
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VpBin {
    /// Price of the bin
    pub price: f64,
    /// Buy volume in the bin
    pub buy_vol: f64,
    /// Sell volume in the bin
    pub sell_vol: f64,
}

// ----------------------------------------------------------------------------
impl VpBin {
    /// Total volume of the bin.
    #[must_use]
    pub fn total(&self) -> f64 {
        self.buy_vol + self.sell_vol
    }
}

/// Visible-range volume profile (VPVR) and POC (highest-volume price level)
#[derive(Clone, Debug, PartialEq)]
pub struct VolumeProfile {
    /// Price bins (bottom to top)
    pub bins: Vec<VpBin>,
    /// Most heavily traded level
    pub poc_price: f64,
    /// Volume of the densest bin
    pub max_vol: f64,
}

/// Volume profile for the visible price range; `None` if there are no candles or bins, or the
/// range is invalid.
#[must_use]
pub fn volume_profile(
    candles: &[Candle],
    lo: f64,
    hi: f64,
    num_bins: usize,
) -> Option<VolumeProfile> {
    if candles.is_empty() || !is_up(lo, hi) || num_bins < 2 {
        return None;
    }
    let step = (hi - lo) / num_bins as f64;
    let mut bins: Vec<VpBin> = (0..num_bins)
        .map(|k| VpBin {
            price: lo + (k as f64 + 0.5) * step,
            buy_vol: 0.0,
            sell_vol: 0.0,
        })
        .collect();

    for c in candles {
        if !is_pos_finite(c.volume) || !c.low.is_finite() || !c.high.is_finite() {
            continue;
        }
        let b0 = (((c.low - lo) / step).floor() as isize).clamp(0, num_bins as isize - 1) as usize;
        let b1 = (((c.high - lo) / step).floor() as isize).clamp(0, num_bins as isize - 1) as usize;
        let count = (b1 - b0 + 1) as f64;
        let buy = if c.buy_volume > 0.0 {
            c.buy_volume.min(c.volume)
        } else if c.close >= c.open {
            c.volume * 0.65
        } else {
            c.volume * 0.35
        };
        let sell = (c.volume - buy).max(0.0);
        for bin in &mut bins[b0..=b1] {
            bin.buy_vol += buy / count;
            bin.sell_vol += sell / count;
        }
    }

    let (poc_idx, max_vol) = bins
        .iter()
        .enumerate()
        .fold((0usize, 0.0f64), |(bi, mv), (i, b)| {
            let t = b.total();
            if t > mv { (i, t) } else { (bi, mv) }
        });
    (max_vol > 0.0).then(|| VolumeProfile {
        poc_price: bins[poc_idx].price,
        bins,
        max_vol,
    })
}
