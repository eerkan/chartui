//! Oscillators: `RSI`, `MACD`, `ATR` and `StochRSI`.

use super::ma::ema;

use crate::app::Candle;

/// Default RSI period
pub const RSI_PERIOD: usize = 14;

/// Default MACD fast period
pub const MACD_FAST: usize = 12;

/// Default MACD slow period
pub const MACD_SLOW: usize = 26;

/// Default MACD signal period
pub const MACD_SIGNAL: usize = 9;

/// Default ATR period
pub const ATR_PERIOD: usize = 14;

/// RSI with Wilder smoothing (0..=100).
///
/// # Examples
///
/// ```
/// use tui_btc::indicators::rsi;
/// // Rising only: 100; falling only: 0
/// assert_eq!(rsi(&[1.0, 2.0, 3.0], 1), vec![None, Some(100.0), Some(100.0)]);
/// assert_eq!(rsi(&[3.0, 2.0, 1.0], 1), vec![None, Some(0.0), Some(0.0)]);
/// ```
#[must_use]
pub fn rsi(closes: &[f64], period: usize) -> Vec<Option<f64>> {
    let period = period.max(1);
    let mut out = vec![None; closes.len()];
    if closes.len() <= period {
        return out;
    }
    let mut gain = 0.0;
    let mut loss = 0.0;
    for i in 1..=period {
        let d = closes[i] - closes[i - 1];
        if d > 0.0 {
            gain += d;
        } else {
            loss -= d;
        }
    }
    let mut avg_gain = gain / period as f64;
    let mut avg_loss = loss / period as f64;
    out[period] = Some(rsi_from(avg_gain, avg_loss));

    let p = period as f64;
    for i in (period + 1)..closes.len() {
        let d = closes[i] - closes[i - 1];
        let g = d.max(0.0);
        let l = (-d).max(0.0);
        avg_gain = (avg_gain * (p - 1.0) + g) / p;
        avg_loss = (avg_loss * (p - 1.0) + l) / p;
        out[i] = Some(rsi_from(avg_gain, avg_loss));
    }
    out
}

fn rsi_from(avg_gain: f64, avg_loss: f64) -> f64 {
    if avg_loss <= 1e-12 {
        if avg_gain <= 1e-12 { 50.0 } else { 100.0 }
    } else {
        100.0 - 100.0 / (1.0 + avg_gain / avg_loss)
    }
}

/// MACD point: `(macd, signal, histogram)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MacdPoint {
    /// MACD line (fast − slow)
    pub macd: f64,
    /// Exponential moving average of the MACD
    pub signal: f64,
    /// MACD − signal
    pub hist: f64,
}

/// MACD (default 12, 26, 9).
#[must_use]
pub fn macd(closes: &[f64], fast: usize, slow: usize, signal: usize) -> Vec<Option<MacdPoint>> {
    let mut out = vec![None; closes.len()];
    let ef = ema(closes, fast);
    let es = ema(closes, slow);
    let mut macd_vals = Vec::new();
    let mut macd_indices = Vec::new();
    for i in 0..closes.len() {
        if let (Some(f), Some(s)) = (ef[i], es[i]) {
            macd_vals.push(f - s);
            macd_indices.push(i);
        }
    }
    let sig = ema(&macd_vals, signal);
    for (k, &orig_i) in macd_indices.iter().enumerate() {
        if let Some(s) = sig[k] {
            let m = macd_vals[k];
            out[orig_i] = Some(MacdPoint {
                macd: m,
                signal: s,
                hist: m - s,
            });
        }
    }
    out
}

/// ATR (Average True Range) with Wilder smoothing
#[must_use]
pub fn atr(candles: &[Candle], period: usize) -> Vec<Option<f64>> {
    let period = period.max(1);
    let mut out = vec![None; candles.len()];
    if candles.len() < period {
        return out;
    }
    let mut tr = Vec::with_capacity(candles.len());
    for i in 0..candles.len() {
        let c = candles[i];
        let range = if i == 0 {
            c.high - c.low
        } else {
            let pc = candles[i - 1].close;
            (c.high - c.low)
                .max((c.high - pc).abs())
                .max((c.low - pc).abs())
        };
        tr.push(range.max(0.0));
    }
    let mut cur: f64 = tr[..period].iter().sum::<f64>() / period as f64;
    out[period - 1] = Some(cur);
    let p = period as f64;
    for i in period..candles.len() {
        cur = (cur * (p - 1.0) + tr[i]) / p;
        out[i] = Some(cur);
    }
    out
}

/// Stochastic RSI values of one candle.
#[derive(Clone, Copy, Debug)]
pub struct StochRsiPoint {
    /// %K line
    pub k: f64,
    /// %D line
    pub d: f64,
}

/// Stochastic RSI (0..100). Defaults: RSI(14), Stoch(14), %K(3), %D(3).
#[must_use]
pub fn stoch_rsi(
    closes: &[f64],
    rsi_period: usize,
    stoch_period: usize,
    k_smooth: usize,
    d_smooth: usize,
) -> Vec<Option<StochRsiPoint>> {
    let n = closes.len();
    let r = rsi(closes, rsi_period);
    let mut raw_s = vec![None; n];
    let sp = stoch_period.max(2);
    for (i, raw) in raw_s.iter_mut().enumerate() {
        if i + 1 < sp {
            continue;
        }
        let Some(cur) = r[i] else { continue };
        let mut lo = f64::MAX;
        let mut hi = f64::MIN;
        let mut ok = true;
        for v in &r[(i + 1 - sp)..=i] {
            if let Some(v) = *v {
                lo = lo.min(v);
                hi = hi.max(v);
            } else {
                ok = false;
                break;
            }
        }
        if ok {
            let v = if (hi - lo).abs() < 1e-12 {
                50.0
            } else {
                (cur - lo) / (hi - lo) * 100.0
            };
            *raw = Some(v.clamp(0.0, 100.0));
        }
    }
    let ks = k_smooth.max(1);
    let ds = d_smooth.max(1);
    let mut k_line = vec![None; n];
    for (i, k) in k_line.iter_mut().enumerate() {
        if i + 1 < ks {
            continue;
        }
        let mut sum = 0.0;
        let mut cnt = 0usize;
        for v in raw_s[(i + 1 - ks)..=i].iter().flatten() {
            sum += v;
            cnt += 1;
        }
        if cnt == ks {
            *k = Some(sum / ks as f64);
        }
    }
    let mut out = vec![None; n];
    for (i, slot) in out.iter_mut().enumerate() {
        if let Some(kv) = k_line[i] {
            let mut sum = 0.0;
            let mut cnt = 0usize;
            for v in k_line[i.saturating_sub(ds - 1)..=i].iter().flatten() {
                sum += v;
                cnt += 1;
            }
            if cnt == ds {
                *slot = Some(StochRsiPoint {
                    k: kv,
                    d: sum / ds as f64,
                });
            }
        }
    }
    out
}
