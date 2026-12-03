//! Teknik göstergeler, hacim profili (VPVR), CVD, Fibonacci ve Heikin-Ashi.
//!
//! Tamamı saf işlevlerdir; durum veya ekran bağımlılığı yoktur.

use serde::{Deserialize, Serialize};

use crate::app::Candle;
use crate::num::{is_pos, is_pos_finite, is_up};

const DAY_MS: i64 = 86_400_000;

/// Varsayılan hareketli ortalama (SMA) periyotları
pub const MA_PERIODS: [usize; 3] = [7, 25, 99];
/// Varsayılan üstel hareketli ortalama (EMA) periyotları
pub const EMA_PERIODS: [usize; 3] = [9, 21, 55];
/// Varsayılan Bollinger periyodu
pub const BB_PERIOD: usize = 20;
/// Varsayılan Bollinger çarpanı
pub const BB_MULT: f64 = 2.0;
/// Varsayılan RSI periyodu
pub const RSI_PERIOD: usize = 14;
/// Varsayılan MACD hızlı periyodu
pub const MACD_FAST: usize = 12;
/// Varsayılan MACD yavaş periyodu
pub const MACD_SLOW: usize = 26;
/// Varsayılan MACD sinyal periyodu
pub const MACD_SIGNAL: usize = 9;
/// Varsayılan Supertrend periyodu
pub const SUPERTREND_PERIOD: usize = 10;
/// Varsayılan Supertrend çarpanı
pub const SUPERTREND_MULT: f64 = 3.0;
/// Varsayılan ATR periyodu
pub const ATR_PERIOD: usize = 14;

/// `config.toml` üzerinden özelleştirilebilen gösterge parametreleri
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct IndicatorConfig {
    /// Hareketli ortalama periyotları
    pub ma: [usize; 3],
    /// EMA periyotları
    pub ema: [usize; 3],
    /// Bollinger periyodu
    pub bb_period: usize,
    /// Bollinger çarpanı
    pub bb_mult: f64,
    /// RSI periyodu
    pub rsi_period: usize,
    /// MACD hızlı periyodu
    pub macd_fast: usize,
    /// MACD yavaş periyodu
    pub macd_slow: usize,
    /// MACD sinyal periyodu
    pub macd_signal: usize,
    /// Supertrend periyodu
    pub supertrend_period: usize,
    /// Supertrend çarpanı
    pub supertrend_mult: f64,
    /// ATR periyodu
    pub atr_period: usize,
}

impl Default for IndicatorConfig {
    fn default() -> Self {
        Self {
            ma: MA_PERIODS,
            ema: EMA_PERIODS,
            bb_period: BB_PERIOD,
            bb_mult: BB_MULT,
            rsi_period: RSI_PERIOD,
            macd_fast: MACD_FAST,
            macd_slow: MACD_SLOW,
            macd_signal: MACD_SIGNAL,
            supertrend_period: SUPERTREND_PERIOD,
            supertrend_mult: SUPERTREND_MULT,
            atr_period: ATR_PERIOD,
        }
    }
}

impl IndicatorConfig {
    /// Parametreleri güvenli aralığa çeker (ör. periyotlar en az 2, MACD yavaşı hızlıdan büyük).
    #[must_use]
    pub fn sanitized(mut self) -> Self {
        for p in &mut self.ma {
            *p = (*p).clamp(2, 400);
        }
        for p in &mut self.ema {
            *p = (*p).clamp(2, 400);
        }
        self.bb_period = self.bb_period.clamp(2, 200);
        self.bb_mult = self.bb_mult.clamp(0.5, 5.0);
        self.rsi_period = self.rsi_period.clamp(2, 100);
        self.macd_fast = self.macd_fast.clamp(2, 100);
        self.macd_slow = self.macd_slow.clamp(self.macd_fast + 1, 200);
        self.macd_signal = self.macd_signal.clamp(2, 100);
        self.supertrend_period = self.supertrend_period.clamp(2, 100);
        self.supertrend_mult = self.supertrend_mult.clamp(0.5, 10.0);
        self.atr_period = self.atr_period.clamp(2, 100);
        self
    }
}

/// Basit hareketli ortalama; ilk `period - 1` değer için `None`.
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

/// Üstel hareketli ortalama (EMA); ilk değer ilk `period` örneğin SMA'sıyla başlatılır.
///
/// # Examples
///
/// ```
/// use tui_btc::indicators::ema;
/// // k = 2/4 = 0.5; ilk değer (1+2+3)/3 = 2, ikinci (10 - 2) * 0.5 + 2 = 6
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

/// Bollinger Bantları: `(üst, orta, alt)`.
///
/// # Examples
///
/// ```
/// use tui_btc::indicators::bollinger;
/// // Son pencere [3, 4]: orta 3.5, sapma 0.5; bantlar 2 sapma genişliğinde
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

/// UTC gün başlangıcına sıfırlanan oturum VWAP'ı (tipik fiyat = (H + L + C) / 3).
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

/// Wilder düzeltmeli RSI (0..=100).
///
/// # Examples
///
/// ```
/// use tui_btc::indicators::rsi;
/// // Yalnız yükseliş: 100; yalnız düşüş: 0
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

/// MACD noktası: `(macd, sinyal, histogram)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MacdPoint {
    /// MACD çizgisi (hızlı − yavaş)
    pub macd: f64,
    /// MACD'nin üstel ortalaması
    pub signal: f64,
    /// MACD − sinyal
    pub hist: f64,
}

/// MACD (varsayılan 12, 26, 9).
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

/// CVD (Cumulative Volume Delta) noktası: mumun net hacim farkı ve kümülatif toplamı.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CvdPoint {
    /// Mumun net hacim farkı (alış − satış)
    pub delta: f64,
    /// Birikimli toplam
    pub cum: f64,
}

/// Her mum için `delta = buy_vol - sell_vol = 2 * buy_vol - vol` ve birikimli CVD serisi.
/// `buy_volume` bilinmiyorsa (0 ve hacim > 0) mum yönüne göre kestirim yapılır.
///
/// # Examples
///
/// ```
/// use tui_btc::app::Candle;
/// use tui_btc::indicators::cvd;
/// let mk = |buy| Candle { volume: 10.0, buy_volume: buy, ..Candle::default() };
/// // Hacmin %60'ı alış: delta = 2 * 6 - 10 = +2; %40'ı: -2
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

/// Hacim Profili (VPVR) dilimi
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VpBin {
    /// Dilimin fiyatı
    pub price: f64,
    /// Dilimdeki alış hacmi
    pub buy_vol: f64,
    /// Dilimdeki satış hacmi
    pub sell_vol: f64,
}

impl VpBin {
    /// Dilimin toplam hacmi.
    #[must_use]
    pub fn total(&self) -> f64 {
        self.buy_vol + self.sell_vol
    }
}

/// Görünen aralık hacim profili (VPVR) ve POC (en yoğun işlem seviyesi)
#[derive(Clone, Debug, PartialEq)]
pub struct VolumeProfile {
    /// Fiyat dilimleri (alttan üste)
    pub bins: Vec<VpBin>,
    /// En yoğun işlem gören seviye
    pub poc_price: f64,
    /// En yoğun dilimin hacmi
    pub max_vol: f64,
}

/// Görünür fiyat aralığı için hacim profili; mum ya da dilim yoksa ya da aralık geçersizse `None`.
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

/// Fibonacci geri çekilme oranları.
pub const FIB_RATIOS: [f64; 5] = [0.236, 0.382, 0.5, 0.618, 0.786];

/// Görünür pencere için otomatik Fibonacci geri çekilme seviyeleri
#[derive(Clone, Debug, PartialEq)]
pub struct FibLevels {
    /// Pencerenin en yüksek fiyatı
    pub high: f64,
    /// Pencerenin en düşük fiyatı
    pub low: f64,
    /// `true`: dip tepeden önce (yükselişten geri çekilme)
    pub uptrend: bool,
    /// Her oran için (oran, fiyat)
    pub levels: [(f64, f64); 5],
}

/// Pencerenin en yüksek ve en düşük değerlerinden Fibonacci seviyeleri üretir; iki mumdan azsa `None`.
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

/// Standart Heikin-Ashi mum dönüşümü.
///
/// # Examples
///
/// ```
/// use tui_btc::app::Candle;
/// use tui_btc::indicators::heikin_ashi;
/// let c = Candle { open: 10.0, high: 12.0, low: 8.0, close: 14.0, ..Candle::default() };
/// // Kapanış = (10+12+8+14)/4 = 11; ilk açılış = (10+14)/2 = 12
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

/// Wilder düzeltmeli ATR (Average True Range)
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

/// Bir mumun Supertrend değeri.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SupertrendPoint {
    /// Trend çizgisinin değeri
    pub value: f64,
    /// `true`: yükseliş trendi (çizgi fiyatın altında)
    pub bullish: bool,
}

/// Standart Supertrend göstergesi (HL/2 ± mult * ATR)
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

/// Uyumsuzluğun kaynağı gösterge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DivKind {
    /// RSI uyumsuzluğu
    Rsi,
    /// CVD uyumsuzluğu
    Cvd,
}

/// RSI / CVD boğa veya ayı uyumsuzluğu (divergence)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Divergence {
    /// Olayın mum indeksi
    pub idx: usize,
    /// `true`: boğa uyumsuzluğu
    pub bullish: bool,
    /// Kaynak gösterge
    pub kind: DivKind,
    /// Olay anındaki fiyat
    pub price: f64,
}

/// Pivot dip/tepe karşılaştırmasıyla RSI ve CVD uyumsuzluklarını bulur (gürültüsüz).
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
    // Boğa uyumsuzluğu: fiyat daha düşük dip, RSI veya CVD daha yüksek dip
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
    // Ayı uyumsuzluğu: fiyat daha yüksek tepe, RSI veya CVD daha düşük tepe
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

/// İki fiyat serisinin log-getiri Pearson korelasyonu (`-1.0..=1.0`).
#[must_use]
pub fn correlation(a: &[f64], b: &[f64]) -> Option<f64> {
    let n = a.len().min(b.len());
    if n < 6 {
        return None;
    }
    let a = &a[a.len() - n..];
    let b = &b[b.len() - n..];
    let mut ra = Vec::with_capacity(n - 1);
    let mut rb = Vec::with_capacity(n - 1);
    for i in 1..n {
        if a[i - 1] > 0.0 && a[i] > 0.0 && b[i - 1] > 0.0 && b[i] > 0.0 {
            ra.push((a[i] / a[i - 1]).ln());
            rb.push((b[i] / b[i - 1]).ln());
        }
    }
    let m = ra.len();
    if m < 5 {
        return None;
    }
    let ma = ra.iter().sum::<f64>() / m as f64;
    let mb = rb.iter().sum::<f64>() / m as f64;
    let mut num = 0.0;
    let mut da = 0.0;
    let mut db = 0.0;
    for i in 0..m {
        let xa = ra[i] - ma;
        let xb = rb[i] - mb;
        num += xa * xb;
        da += xa * xa;
        db += xb * xb;
    }
    let denom = (da * db).sqrt();
    (denom > 1e-12).then_some((num / denom).clamp(-1.0, 1.0))
}

// ---- v0.6.0: Ichimoku, StochRSI, Piyasa Yapısı (BOS/CHoCH), Mum Formasyonları, Likidasyon --

/// Bir mumun Ichimoku değerleri.
#[derive(Clone, Copy, Debug)]
pub struct IchimokuPoint {
    /// Tenkan-sen (9)
    pub tenkan: Option<f64>,
    /// Kijun-sen (26)
    pub kijun: Option<f64>,
    /// Senkou A (26 bar ötelenmiş)
    pub span_a: Option<f64>,
    /// Senkou B (26 bar ötelenmiş)
    pub span_b: Option<f64>,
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

/// Ichimoku Bulutu (9 / 26 / 52). `span_a` ve `span_b` mevcut mumun altına hizalı olarak
/// (26 bar önceki Senkou A/B projeksiyonu; yeterli bar yoksa güncel değer) döndürülür.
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
    let shift = 26usize;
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

/// Bir mumun Stokastik RSI değerleri.
#[derive(Clone, Copy, Debug)]
pub struct StochRsiPoint {
    /// %K çizgisi
    pub k: f64,
    /// %D çizgisi
    pub d: f64,
}

/// Stochastic RSI (0..100). Varsayılan: RSI(14), Stoch(14), %K(3), %D(3).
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

/// Piyasa yapısı olayının türü.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StructureKind {
    /// Yükseliş trendinde yapı kırılımı (Break of Structure)
    BosUp,
    /// Düşüş trendinde yapı kırılımı
    BosDown,
    /// Yukarı karakter değişimi (Change of Character)
    ChochUp,
    /// Aşağı karakter değişimi
    ChochDown,
}

impl StructureKind {
    /// Grafikteki kısa etiketi.
    #[must_use]
    pub fn tag(self) -> &'static str {
        match self {
            Self::BosUp => "BOS↑",
            Self::BosDown => "BOS↓",
            Self::ChochUp => "CHoCH↑",
            Self::ChochDown => "CHoCH↓",
        }
    }

    /// Olay yükseliş lehine mi.
    pub fn bullish(self) -> bool {
        matches!(self, Self::BosUp | Self::ChochUp)
    }
}

/// Piyasa yapısı olayı.
#[derive(Clone, Copy, Debug)]
pub struct StructureEvent {
    /// Mum indeksi
    pub idx: usize,
    /// Kırılan seviye
    pub price: f64,
    /// Olay türü
    pub kind: StructureKind,
}

/// Otomatik Piyasa Yapısı (BOS / CHoCH): 3-bar swing tepe/dipleri kırıldığında işaret üretir.
// Dip/tepe çiftleri için paralel adlar (`last_sl`/`last_sh`, `is_sl`/`is_sh`) kasıtlı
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
    let mut trend: i8 = 0; // +1 yükseliş, -1 düşüş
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

/// Tanınan mum formasyonu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CandlePatternKind {
    /// Boğa yutma (bullish engulfing)
    BullEngulf,
    /// Ayı yutma (bearish engulfing)
    BearEngulf,
    /// Çekiç
    Hammer,
    /// Kayan yıldız
    ShootingStar,
    /// Doji
    Doji,
}

impl CandlePatternKind {
    /// Grafikteki kısa etiketi.
    #[must_use]
    pub fn tag(self) -> &'static str {
        match self {
            Self::BullEngulf => "ENG↑",
            Self::BearEngulf => "ENG↓",
            Self::Hammer => "ÇEK↑",
            Self::ShootingStar => "YIL↓",
            Self::Doji => "DOJI",
        }
    }

    /// Formasyonun yönü; kararsız (Doji) için `None`.
    pub fn bullish(self) -> Option<bool> {
        match self {
            Self::BullEngulf | Self::Hammer => Some(true),
            Self::BearEngulf | Self::ShootingStar => Some(false),
            Self::Doji => None,
        }
    }
}

/// Tanınan bir mum formasyonu.
#[derive(Clone, Copy, Debug)]
pub struct CandlePattern {
    /// Mum indeksi
    pub idx: usize,
    /// Etiketin yazıldığı fiyat
    pub price: f64,
    /// Formasyon
    pub kind: CandlePatternKind,
}

/// Klasik mum formasyonları (Engulfing, Hammer, Shooting Star, Doji).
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

/// Tahmini likidasyon kümesi.
#[derive(Clone, Copy, Debug)]
pub struct LiqCluster {
    /// Tahmini likidasyon fiyatı
    pub price: f64,
    /// Kaldıraç
    pub leverage: u16,
    /// `true`: short pozisyonların likidasyonu
    pub is_short_liq: bool,
    /// Göreceli güç
    pub strength: f64, // 0..=1
}

/// Tahmini kaldıraçlı likidasyon kümeleri (10x / 25x / 50x / 100x).
///
/// Binance likidasyon seviyelerini yayımlamaz; bu nedenle seviyeler *tahmindir*. Son 120 mumun
/// içindeki 3 barlık swing dipleri (long girişleri) ve tepe noktaları (short girişleri) hacme göre
/// tartılır; en ağır swing noktası giriş bölgesi kabul edilir. İzole marjlı bir pozisyonun likidasyon
/// fiyatı yaklaşık `giriş × (1 − 1/kaldıraç + bakım marjı)`dır; bakım marjı `%0.5` alınır.
#[must_use]
pub fn liquidation_clusters(candles: &[Candle], last_price: f64) -> Vec<LiqCluster> {
    const WINDOW: usize = 120;
    const WING: usize = 3;
    const MAINT_MARGIN: f64 = 0.005;
    // (fiyat, hacim) çifti
    type WeightedPrice = (f64, f64);
    let n = candles.len();
    if n < 2 * WING + 1 || !is_pos(last_price) {
        return Vec::new();
    }
    let first = n.saturating_sub(WINDOW);

    // (fiyat, hacim) çiftleri: en ağır swing dibi / tepe noktası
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
            // Long likidasyonu girişin altında, short likidasyonu girişin üstündedir
            let dist = (1.0 / lev as f64 - MAINT_MARGIN).max(0.002);
            let price = if is_short_liq {
                entry * (1.0 + dist)
            } else {
                entry * (1.0 - dist)
            };
            // Yalnızca güncel fiyatın doğru tarafında kalanlar anlamlıdır (henüz tetiklenmemiş)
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
