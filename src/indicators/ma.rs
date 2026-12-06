//! Moving averages, Bollinger Bands and Heikin-Ashi transformation.

use crate::app::Candle;

/// Default moving average (SMA) periods
pub const MA_PERIODS: [usize; 3] = [7, 25, 99];

/// Default exponential moving average (EMA) periods
pub const EMA_PERIODS: [usize; 3] = [9, 21, 55];

/// Default Bollinger period
pub const BB_PERIOD: usize = 20;

/// Default Bollinger multiplier
pub const BB_MULT: f64 = 2.0;

/// Simple moving average; `None` for the first `period - 1` values.
///
/// # Examples
///
/// ```
/// use tui_btc::indicators::sma;
/// let s = sma(&[1.0, 2.0, 3.0, 4.0], 2);
/// assert_eq!(s, vec![None, Some(1.5), Some(2.5), Some(3.5)]);
/// ```
#[must_use]
pub fn sma(values: &[f64], period: usize) -> Vec<Option<f64>> {
    let period = period.max(1);
    let mut out = Vec::with_capacity(values.len());
    let mut sum = 0.0;
    for (i, &v) in values.iter().enumerate() {
        sum += v;
        if i >= period {
            sum -= values[i - period];
        }
        out.push(if i + 1 >= period {
            Some(sum / period as f64)
        } else {
            None
        });
    }
    out
}

/// Exponential moving average (EMA); the first value is seeded with the SMA of the first
/// `period` samples.
///
/// # Examples
///
/// ```
/// use tui_btc::indicators::ema;
/// // k = 2/4 = 0.5; first value (1+2+3)/3 = 2, second (10 - 2) * 0.5 + 2 = 6
/// let e = ema(&[1.0, 2.0, 3.0, 10.0], 3);
/// assert_eq!(e, vec![None, None, Some(2.0), Some(6.0)]);
/// ```
#[must_use]
pub fn ema(values: &[f64], period: usize) -> Vec<Option<f64>> {
    let period = period.max(1);
    let mut out = vec![None; values.len()];
    if values.len() < period {
        return out;
    }
    let k = 2.0 / (period as f64 + 1.0);
    let mut cur: f64 = values[..period].iter().sum::<f64>() / period as f64;
    out[period - 1] = Some(cur);
    for i in period..values.len() {
        cur = (values[i] - cur) * k + cur;
        out[i] = Some(cur);
    }
    out
}

/// Bollinger Bands: `(upper, middle, lower)`.
///
/// # Examples
///
/// ```
/// use tui_btc::indicators::bollinger;
/// // Last window [3, 4]: middle 3.5, deviation 0.5; bands are 2 deviations wide
/// let b = bollinger(&[1.0, 2.0, 3.0, 4.0], 2, 2.0);
/// assert_eq!(b[3], Some((4.5, 3.5, 2.5)));
/// ```
#[must_use]
pub fn bollinger(values: &[f64], period: usize, mult: f64) -> Vec<Option<(f64, f64, f64)>> {
    let period = period.max(2);
    let mut out = vec![None; values.len()];
    if values.len() < period {
        return out;
    }
    for i in (period - 1)..values.len() {
        let win = &values[i + 1 - period..=i];
        let mean = win.iter().sum::<f64>() / period as f64;
        let var = win.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / period as f64;
        let sd = var.sqrt();
        out[i] = Some((mean + mult * sd, mean, mean - mult * sd));
    }
    out
}

/// Standard Heikin-Ashi candle transformation.
///
/// # Examples
///
/// ```
/// use tui_btc::app::Candle;
/// use tui_btc::indicators::heikin_ashi;
/// let c = Candle { open: 10.0, high: 12.0, low: 8.0, close: 14.0, ..Candle::default() };
/// // Close = (10+12+8+14)/4 = 11; first open = (10+14)/2 = 12
/// let ha = heikin_ashi(std::slice::from_ref(&c))[0];
/// assert_eq!((ha.open, ha.high, ha.low, ha.close), (12.0, 12.0, 8.0, 11.0));
/// ```
#[must_use]
pub fn heikin_ashi(candles: &[Candle]) -> Vec<Candle> {
    let mut out = Vec::with_capacity(candles.len());
    let mut prev_open = 0.0;
    let mut prev_close = 0.0;
    for (i, c) in candles.iter().enumerate() {
        let ha_close = (c.open + c.high + c.low + c.close) / 4.0;
        let ha_open = if i == 0 {
            f64::midpoint(c.open, c.close)
        } else {
            f64::midpoint(prev_open, prev_close)
        };
        let ha_high = c.high.max(ha_open).max(ha_close);
        let ha_low = c.low.min(ha_open).min(ha_close);
        out.push(Candle {
            open_time: c.open_time,
            open: ha_open,
            high: ha_high,
            low: ha_low,
            close: ha_close,
            volume: c.volume,
            buy_volume: c.buy_volume,
            quote_volume: c.quote_volume,
            trades: c.trades,
        });
        prev_open = ha_open;
        prev_close = ha_close;
    }
    out
}
