//! Grafik motoru: mum / Heikin-Ashi / çizgi-alan, log ölçek, SMA/EMA/Bollinger/VWAP,
//! VPVR (Hacim Profili + POC), Fibonacci, Ichimoku bulutu, piyasa yapısı (BOS/CHoCH) ve mum
//! formasyonları, oturum çizgileri, tahmini likidasyon bantları, destek/direnç & trend çizgileri,
//! hacim, RSI/MACD/CVD/StochRSI/OI alt bölmeleri, alarm & pozisyon çizgileri, ölçüm cetveli,
//! çapraz imleç.

use chrono::{Local, TimeZone, Timelike};
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::widgets::Widget;

use crate::app::{
    Alert, AlertKind, Candle, ChartMode, HLine, IndicatorConfig, MAX_VISIBLE, MIN_VISIBLE, OiPoint,
    PendingTrend, Position as TradePos, Ruler, SubPane, TrendLine, View, fmt_duration, fmt_pct,
    fmt_price, fmt_vol, window,
};
use crate::indicators::{
    DivKind, bollinger, candle_patterns, cvd, divergences, ema, fibonacci_levels, heikin_ashi,
    ichimoku, liquidation_clusters, macd, market_structure, rsi, sma, stoch_rsi, supertrend,
    volume_profile, vwap,
};
use crate::num::{is_pos, is_pos_finite, is_range};
use crate::strategy::{StrategyId, run_backtest};
use crate::theme::Theme;

/// Sağdaki fiyat ekseni genişliği (sütun)
pub const AXIS_W: u16 = 11;
const MAX_PITCH: usize = 9;
const DAY_MS: i64 = 86_400_000;
const HOUR_MS: i64 = 3_600_000;

/// Oturumlar (UTC, sabit; yaz saati uygulanmaz): (açılış, süre, etiket, kısa etiket)
const SESSIONS: [(i64, i64, &str, &str); 3] = [
    (0, 8 * HOUR_MS, "ASYA", "AY"),
    (8 * HOUR_MS, 8 * HOUR_MS, "LDN", "LD"),
    (13 * HOUR_MS + 1_800_000, 8 * HOUR_MS, "NY", "NY"),
];
/// Oturum çizgileri yalnızca 4 saat ve altı periyotlarda anlamlıdır
const SESSION_MAX_TF_MS: i64 = 4 * HOUR_MS;

/// Tek bir çizim için hesaplanan grafik geometrisi; fare işleme ve çizim aynı değerleri kullanır.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChartGeom {
    /// Grafiğe ayrılan tam alan
    pub area: Rect,
    /// Çizim alanı (eksenler hariç)
    pub plot: Rect,
    /// Fiyat bölümünün yüksekliği (satır)
    pub price_h: u16,
    /// Hacim bölümünün yüksekliği; `0` = kapalı
    pub vol_h: u16,
    /// Yardımcı panelin yüksekliği; `0` = kapalı
    pub sub_h: u16,
    /// Bir mumun sütun genişliği
    pub pitch: usize,
    /// Görünür ilk mumun serideki indeksi
    pub start: usize,
    /// Görünür mum sayısı
    pub n: usize,
    /// Görünür fiyat aralığının altı
    pub lo: f64,
    /// Görünür fiyat aralığının üstü
    pub hi: f64,
    /// Fiyat ekseni logaritmik
    pub log_scale: bool,
}

/// Görünür mum sayısına ve genişliğe göre mum genişliğini seçer (1..=9 sütun).
#[must_use]
pub fn pitch_for(visible: usize, plot_w: u16) -> usize {
    let visible = visible.clamp(MIN_VISIBLE, MAX_VISIBLE).max(1);
    (plot_w as usize / visible).clamp(1, MAX_PITCH)
}

/// Alan ve görünüm için geometri hesaplar; alan en küçük grafiğe yetmiyorsa `None`.
pub fn geom(area: Rect, total: usize, view: &View) -> Option<ChartGeom> {
    let plot_w = area.width.checked_sub(AXIS_W).filter(|w| *w >= 8)?;
    let plot_h = area.height.checked_sub(1).filter(|h| *h >= 8)?;
    let pitch = pitch_for(view.visible, plot_w);
    let fit = (plot_w as usize / pitch)
        .max(1)
        .min(view.visible.clamp(MIN_VISIBLE, MAX_VISIBLE));
    let (start, n) = window(total, fit, view.offset);

    let sub_h = if view.sub_pane != SubPane::None && plot_h >= 18 {
        (plot_h / 5).clamp(4, 7)
    } else {
        0
    };
    let sub_total = sub_h + u16::from(sub_h > 0);
    let vol_h = if view.show_volume && plot_h >= 14 + sub_total {
        if sub_h > 0 {
            (plot_h / 6).clamp(2, 6)
        } else {
            (plot_h / 5).clamp(2, 8)
        }
    } else {
        0
    };
    let vol_total = vol_h + u16::from(vol_h > 0);
    let price_h = plot_h
        .checked_sub(vol_total + sub_total)
        .filter(|h| *h >= 5)?;
    (n > 0).then(|| ChartGeom {
        area,
        plot: Rect::new(area.x, area.y, plot_w, plot_h),
        price_h,
        vol_h,
        sub_h,
        pitch,
        start,
        n,
        lo: 0.0,
        hi: 1.0,
        log_scale: view.log_scale,
    })
}

impl ChartGeom {
    /// Çizim alanının sağındaki ilk sütun (son mumun bittiği yer).
    #[must_use]
    pub fn right(&self) -> u16 {
        self.plot.x + self.plot.width
    }

    /// `i` indeksli mumun sol sütunu.
    pub fn x_of(&self, i: usize) -> u16 {
        self.right() - ((self.n - i) * self.pitch) as u16
    }

    /// `i` indeksli mumun merkez sütunu.
    pub fn center_x(&self, i: usize) -> u16 {
        self.x_of(i) + ((self.pitch - 1) / 2) as u16
    }

    /// `i` indeksli mumun gövdesinin (ilk, son) sütunları.
    #[must_use]
    pub fn body_cols(&self, i: usize) -> (u16, u16) {
        let x0 = self.x_of(i);
        let w = if self.pitch >= 3 {
            self.pitch - 1
        } else {
            self.pitch
        } as u16;
        (x0, x0 + w - 1)
    }

    /// `x` sütunundaki mumun indeksi; boşluktaysa `None`.
    pub fn candle_at(&self, x: u16) -> Option<usize> {
        let right = self.right();
        let first = right.checked_sub((self.n * self.pitch) as u16)?;
        if x < first || x >= right {
            return None;
        }
        Some(self.n - 1 - (right - 1 - x) as usize / self.pitch)
    }

    /// Hacim bölümünün ilk satırı.
    #[must_use]
    pub fn vol_top(&self) -> u16 {
        self.plot.y + self.price_h + u16::from(self.vol_h > 0)
    }

    /// Yardımcı panelin ilk satırı.
    pub fn sub_top(&self) -> u16 {
        let after_vol = self.plot.y + self.price_h + self.vol_h + u16::from(self.vol_h > 0);
        after_vol + u16::from(self.sub_h > 0)
    }

    /// Zaman ekseni satırı.
    pub fn time_y(&self) -> u16 {
        self.area.y + self.area.height - 1
    }

    fn max_hr(&self) -> i64 {
        self.price_h as i64 * 2 - 1
    }

    fn use_log(&self) -> bool {
        self.log_scale && self.lo > 0.0 && self.hi > self.lo
    }

    /// Fiyatın yarım satır birimindeki dikey konumu (0 = en üst).
    #[must_use]
    pub fn y2(&self, price: f64) -> i64 {
        let t = if self.use_log() {
            let lhi = self.hi.ln();
            let llo = self.lo.ln();
            ((lhi - price.max(1e-12).ln()) / (lhi - llo)).clamp(0.0, 1.0)
        } else {
            ((self.hi - price) / (self.hi - self.lo)).clamp(0.0, 1.0)
        };
        (t * self.max_hr() as f64).round() as i64
    }

    /// Yarım satır birimindeki dikey konumun fiyatı.
    pub fn price_at(&self, hr: i64) -> f64 {
        let max_hr = self.max_hr();
        let frac = hr.clamp(0, max_hr) as f64 / max_hr as f64;
        if self.use_log() {
            let lhi = self.hi.ln();
            let llo = self.lo.ln();
            (lhi - frac * (lhi - llo)).exp()
        } else {
            self.hi - frac * (self.hi - self.lo)
        }
    }
}

/// Mum diliminin (alt, üst) fiyat aralığını dolgulu hesaplar; geçerli veri yoksa `(0.0, 1.0)`.
#[must_use]
pub fn price_range(candles: &[Candle], start: usize, n: usize) -> (f64, f64) {
    let slice = candles.get(start..start + n).unwrap_or(&[]);
    let (mut lo, mut hi) = (f64::MAX, f64::MIN);
    for c in slice {
        if !c.low.is_finite() || !c.high.is_finite() {
            continue;
        }
        lo = lo.min(c.low);
        hi = hi.max(c.high);
    }
    if hi.is_nan() || lo.is_nan() || hi < lo {
        return (0.0, 1.0);
    }
    let span = (hi - lo).max(hi.abs() * 2e-4).max(1e-9);
    let pad_lo = (lo - span * 0.08).max(if lo > 0.0 { lo * 0.5 } else { lo - span * 0.08 });
    (pad_lo, hi + span * 0.12)
}

/// Ham adımı yuvarlak bir adıma (1, 2, 2.5, 5, 10 katları) yuvarlar.
#[must_use]
pub fn nice_step(raw: f64) -> f64 {
    if !is_pos_finite(raw) {
        return 1.0;
    }
    let exp = 10f64.powf(raw.log10().floor());
    let f = raw / exp;
    [1.0, 2.0, 2.5, 5.0, 10.0]
        .into_iter()
        .min_by(|a, b| {
            let da = (f / a).ln().abs();
            let db = (f / b).ln().abs();
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        })
        .unwrap_or(1.0)
        * exp
}

/// Fiyat ızgarası çizgileri; aralık geçersizse boş.
#[must_use]
pub fn grid_prices(lo: f64, hi: f64, price_h: u16) -> Vec<f64> {
    if !is_range(lo, hi) {
        return Vec::new();
    }
    let step = nice_step((hi - lo) / (price_h as f64 / 4.0).max(1.0));
    let first = (lo / step).ceil();
    let count = ((hi - lo) / step).ceil() as i64 + 2;
    (0..count)
        .map(|k| (first + k as f64) * step)
        .take_while(|p| *p <= hi + step * 1e-9)
        .filter(|p| *p >= lo - step * 1e-9)
        .collect()
}

fn fmt_local(ms: i64, pattern: &str) -> Option<String> {
    Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|d| d.format(pattern).to_string())
}

/// Zaman ekseni etiketleri: pencere içindeki göreli indeks ve metin. Aralık, etiketler üst üste binmesin diye
/// periyota ve mum genişliğine göre seçilir.
#[must_use]
pub fn time_ticks(
    candles: &[Candle],
    start: usize,
    n: usize,
    tf_ms: i64,
    pitch: usize,
) -> Vec<(usize, String)> {
    const MIN_PX: i64 = 12;
    let mults: &[i64] = match tf_ms {
        1_000 => &[5, 10, 15, 30, 60, 120, 300, 600],
        60_000 => &[1, 2, 5, 10, 15, 30, 60, 120, 240, 480, 1440],
        300_000 => &[1, 3, 6, 12, 24, 48, 96, 288],
        900_000 => &[1, 2, 4, 8, 16, 32, 48, 96, 192],
        1_800_000 => &[1, 2, 4, 8, 16, 48, 96],
        3_600_000 => &[1, 2, 3, 4, 6, 12, 24, 72, 168],
        14_400_000 => &[1, 3, 6, 18, 42, 84],
        86_400_000 => &[1, 2, 5, 7, 14, 30],
        _ => &[1, 2, 4, 8, 12],
    };
    let pitch = pitch.max(1) as i64;
    let mult = mults
        .iter()
        .copied()
        .find(|m| m * pitch >= MIN_PX)
        .unwrap_or(mults[mults.len() - 1]);
    let step = mult * tf_ms;

    let mut out = Vec::new();
    for i in 0..n {
        let Some(c) = candles.get(start + i) else {
            break;
        };
        if tf_ms < DAY_MS && c.open_time.rem_euclid(step) != 0 {
            continue;
        }
        if tf_ms >= DAY_MS && (start + i) as i64 % mult != 0 {
            continue;
        }
        let Some(d) = Local.timestamp_millis_opt(c.open_time).single() else {
            continue;
        };
        let text = if step >= DAY_MS || (step >= 3_600_000 && d.hour() == 0 && d.minute() == 0) {
            d.format("%d.%m").to_string()
        } else if tf_ms < 60_000 {
            d.format("%H:%M:%S").to_string()
        } else {
            d.format("%H:%M").to_string()
        };
        out.push((i, text));
    }
    out
}

/// Zaman etiketini periyoda göre biçimler (1m ve altı saat:dakika:saniye, 1d ve üstü tarih).
#[must_use]
pub fn fmt_time_tag(ms: i64, tf_ms: i64) -> String {
    let pattern = if tf_ms <= 60_000 {
        "%H:%M:%S"
    } else if tf_ms >= DAY_MS {
        "%d.%m.%y"
    } else {
        "%d.%m %H:%M"
    };
    fmt_local(ms, pattern).unwrap_or_default()
}

/// Yerel saat etiketi (`gg.aa ss:dd`); OI serisi gibi mum eksenine bağlı olmayan veriler için
fn fmt_clock(ms: i64) -> String {
    fmt_local(ms, "%d.%m %H:%M").unwrap_or_default()
}

fn put(buf: &mut Buffer, x: u16, y: u16, sym: &str, style: Style) {
    if let Some(c) = buf.cell_mut(Position::new(x, y)) {
        c.set_symbol(sym);
        c.set_style(style);
    }
}

fn put_str_clamped(buf: &mut Buffer, x: u16, y: u16, max_x: u16, text: &str, style: Style) {
    for (offset, ch) in text.chars().enumerate() {
        let Some(cx) = u16::try_from(offset)
            .ok()
            .and_then(|off| x.checked_add(off))
        else {
            break;
        };
        if cx >= max_x {
            break;
        }
        if let Some(c) = buf.cell_mut(Position::new(cx, y)) {
            let mut s = [0u8; 4];
            c.set_symbol(ch.encode_utf8(&mut s));
            c.set_style(style);
        }
    }
}

fn blank(buf: &Buffer, x: u16, y: u16) -> bool {
    buf.cell(Position::new(x, y))
        .is_some_and(|c| matches!(c.symbol(), " " | "┄" | "┊" | "░" | "▒"))
}

fn row_of(hr: i64) -> u16 {
    (hr / 2).max(0) as u16
}

fn tag(buf: &mut Buffer, x: u16, y: u16, w: u16, text: &str, style: Style) {
    for i in 0..w {
        if let Some(c) = buf.cell_mut(Position::new(x + i, y)) {
            c.reset();
            c.set_symbol(" ");
            c.set_style(style);
        }
    }
    let len = text.chars().count() as u16;
    let start = if len < w { x + w - 1 - len } else { x };
    put_str_clamped(buf, start, y, x + w, text, style);
}

fn axis_label(buf: &mut Buffer, g: ChartGeom, y: u16, text: &str, style: Style) {
    let x = g
        .area
        .right()
        .saturating_sub(text.chars().count() as u16 + 1)
        .max(g.right());
    put_str_clamped(buf, x, y, g.area.right(), text, style);
}

/// Hücrede başka bir etiketin metni var mı? Mum, eğri ve dolgu glifleri (blok, çizgi, tarama)
/// metin sayılmaz: üzerine etiket çizilebilir. Var olan bir etiketin üstüne ise yazılmaz.
fn cell_has_text(buf: &Buffer, x: u16, y: u16) -> bool {
    buf.cell(Position::new(x, y)).is_some_and(|c| {
        c.symbol().chars().next().is_some_and(|ch| {
            ch.is_alphanumeric() || matches!(ch, '%' | '.' | ',' | ':' | '★' | '◆')
        })
    })
}

/// Kısa bir etiketi satırda yazar: önce sol kenar; orada başka bir etiket varsa sağ kenar.
/// İki uçta da etiket varsa yazılmaz ve `false` döner. Mumların üstüne yazmaktan çekinmez.
fn put_tag_in_free_spot(buf: &mut Buffer, g: ChartGeom, y: u16, text: &str, style: Style) -> bool {
    let w = text.chars().count() as u16;
    if w == 0 || g.plot.width <= w + 2 {
        return false;
    }
    let left = g.plot.x + 1;
    let right = g.right() - w - 1;
    let is_free = |x: u16| (x..x + w).all(|cx| !cell_has_text(buf, cx, y));
    let (left_free, right_free) = (is_free(left), right > left && is_free(right));
    if left_free {
        put_str_clamped(buf, left, y, g.right(), text, style);
        true
    } else if right_free {
        put_str_clamped(buf, right, y, g.right(), text, style);
        true
    } else {
        false
    }
}

fn body_rows(g: ChartGeom, c: &Candle) -> (i64, i64) {
    let mut top = g.y2(c.open.max(c.close));
    let mut bot = g.y2(c.open.min(c.close));
    if top >= bot {
        if bot > 0 {
            top = bot - 1;
        } else {
            bot = top + 1;
        }
    }
    (top, bot)
}

fn draw_curve(
    buf: &mut Buffer,
    g: ChartGeom,
    values: &[Option<f64>],
    top_y: u16,
    height_rows: u16,
    map_hr: impl Fn(f64) -> i64,
    style: Style,
) {
    let w = g.plot.width as usize;
    if w == 0 || height_rows == 0 {
        return;
    }
    let max_half_rows = height_rows as i64 * 2 - 1;
    let mut px = vec![0u8; w * height_rows as usize];

    let mut plot = |x: u16, hr: i64| {
        if x < g.plot.x || x >= g.right() {
            return;
        }
        let hr = hr.clamp(0, max_half_rows);
        let idx = (x - g.plot.x) as usize + (hr / 2) as usize * w;
        px[idx] |= 1 << (hr % 2);
        let sym = match px[idx] {
            3 => "█",
            1 => "▀",
            _ => "▄",
        };
        put(buf, x, top_y + row_of(hr), sym, style);
    };

    let mut prev: Option<(u16, i64)> = None;
    for (i, val) in values.iter().enumerate().take(g.n) {
        let Some(v) = val.filter(|v| v.is_finite()) else {
            prev = None;
            continue;
        };
        let (x, hr) = (g.center_x(i), map_hr(v));
        if let Some((px0, phr)) = prev {
            for sx in px0 + 1..x {
                let t = (sx - px0) as f64 / (x - px0) as f64;
                let shr = (phr as f64 + (hr as f64 - phr as f64) * t).round() as i64;
                plot(sx, shr);
            }
            for shr in hr.min(phr)..=hr.max(phr) {
                plot(x, shr);
            }
        } else {
            plot(x, hr);
        }
        prev = Some((x, hr));
    }
}

/// Tek bir grafik bölmesinin çizim girdisi.
#[derive(Debug)]
pub struct CandleChart<'a> {
    /// Serinin tüm mumları; pencere `geom.start..` ile seçilir
    pub candles: &'a [Candle],
    /// Geometri
    pub geom: ChartGeom,
    /// Fare konumu (terminal sütun, satır)
    pub hover: Option<(u16, u16)>,
    /// Renk paleti
    pub theme: &'a Theme,
    /// Fiyat ondalık basamak sayısı
    pub decimals: usize,
    /// Periyot uzunluğu (ms)
    pub tf_ms: i64,
    /// Çizim modu
    pub mode: ChartMode,
    /// Gösterge parametreleri
    pub indicators: IndicatorConfig,
    /// Hareketli ortalamalar çizilsin
    pub ma: bool,
    /// EMA'lar çizilsin
    pub ema: bool,
    /// Bollinger bantları çizilsin
    pub bb: bool,
    /// VWAP çizilsin
    pub vwap: bool,
    /// Hacim profili çizilsin
    pub vpvr: bool,
    /// Fibonacci çizilsin
    pub fib: bool,
    /// Supertrend çizilsin
    pub supertrend: bool,
    /// Uyumsuzluk işaretleri çizilsin
    pub show_div: bool,
    /// Grafik üzerinde işaretlenecek geri test stratejisi
    pub backtest: Option<StrategyId>,
    /// Ichimoku bulutu çizilsin
    pub ichimoku: bool,
    /// Piyasa yapısı çizilsin
    pub structure: bool,
    /// Oturum çizgileri çizilsin
    pub sessions: bool,
    /// Likidasyon kümeleri çizilsin
    pub liq: bool,
    /// Açık yardımcı panel
    pub sub_pane: SubPane,
    /// Seçili sembolün açık Paper Trading pozisyonları (`PGİR`/`PTP`/`PSL`/`PLİK` çizgileri)
    pub paper_positions: &'a [TradePos],
    /// OI alt bölmesi için tarihsel açık pozisyon serisi (kendi zaman eksenine sahiptir)
    pub oi_hist: &'a [OiPoint],
    /// Son fiyat ve son mumun yönü (`true` = yukarı)
    pub last: Option<(f64, bool)>,
    /// 24 saatlik en yüksek
    pub hi24: Option<f64>,
    /// 24 saatlik en düşük
    pub lo24: Option<f64>,
    /// Çiftin alarmları
    pub alerts: &'a [Alert],
    /// Çiftin takip pozisyonu
    pub position: Option<&'a TradePos>,
    /// Yatay çizgiler
    pub hlines: &'a [HLine],
    /// Trend çizgileri
    pub trendlines: &'a [TrendLine],
    /// Yarım kalan trend çizgisi
    pub pending_trend: Option<PendingTrend>,
    /// Açık cetvel ölçümü
    pub ruler: Option<Ruler>,
}

impl CandleChart<'_> {
    fn ticks(&self) -> Vec<(usize, String)> {
        time_ticks(
            self.candles,
            self.geom.start,
            self.geom.n,
            self.tf_ms,
            self.geom.pitch,
        )
    }

    fn draw_grid(&self, buf: &mut Buffer) {
        let g = self.geom;
        let grid = Style::new().fg(self.theme.grid);
        let mut last_row: Option<u16> = None;
        for p in grid_prices(g.lo, g.hi, g.price_h) {
            let y = g.plot.y + row_of(g.y2(p));
            if Some(y) == last_row {
                continue;
            }
            last_row = Some(y);
            for x in g.plot.x..g.right() {
                if blank(buf, x, y) {
                    put(buf, x, y, "┄", grid);
                }
            }
        }
        for (i, _) in self.ticks() {
            let x = g.center_x(i);
            for y in g.plot.y..g.plot.y + g.price_h {
                if blank(buf, x, y) {
                    put(buf, x, y, "┊", grid);
                }
            }
        }
    }

    /// Görünen aralık hacim profili (VPVR) — mumların arkasında sağa yaslı; POC fiyatını döner.
    fn draw_vpvr(&self, buf: &mut Buffer) -> Option<f64> {
        if !self.vpvr {
            return None;
        }
        let g = self.geom;
        let slice = self.candles.get(g.start..g.start + g.n).unwrap_or(&[]);
        let vp = volume_profile(slice, g.lo, g.hi, g.price_h as usize)?;
        let max_w = (g.plot.width / 5).clamp(4, 24);
        let buy_st = Style::new().fg(self.theme.up_vol);
        let sell_st = Style::new().fg(self.theme.down_vol);

        for bin in &vp.bins {
            let tot = bin.total();
            if !is_pos(tot) {
                continue;
            }
            let y = g.plot.y + row_of(g.y2(bin.price));
            if y >= g.plot.y + g.price_h {
                continue;
            }
            let total_w = ((tot / vp.max_vol) * max_w as f64)
                .round()
                .clamp(1.0, max_w as f64) as u16;
            let buy_w = ((bin.buy_vol / tot) * total_w as f64).round() as u16;
            let start_x = g.right().saturating_sub(total_w);
            for k in 0..total_w {
                let x = start_x + k;
                let st = if k < buy_w { buy_st } else { sell_st };
                put(buf, x, y, "▒", st);
            }
        }
        Some(vp.poc_price)
    }

    fn draw_poc(&self, buf: &mut Buffer, poc_price: f64) {
        let g = self.geom;
        let poc_y = g.plot.y + row_of(g.y2(poc_price));
        let poc_st = Style::new().fg(self.theme.accent);
        for x in g.plot.x..g.right() {
            if blank(buf, x, poc_y) {
                put(buf, x, poc_y, "┈", poc_st);
            }
        }
        let bx = g.right().saturating_sub(6).max(g.plot.x);
        put_str_clamped(
            buf,
            bx,
            poc_y,
            g.right(),
            " POC ",
            self.theme.tag(self.theme.accent),
        );
    }

    /// Otomatik Fibonacci geri çekilme seviyeleri
    fn draw_fib(&self, buf: &mut Buffer) {
        if !self.fib {
            return;
        }
        let g = self.geom;
        let slice = self.candles.get(g.start..g.start + g.n).unwrap_or(&[]);
        let Some(fib) = fibonacci_levels(slice) else {
            return;
        };
        for (ratio, price) in fib.levels {
            if !(price > g.lo && price < g.hi) {
                continue;
            }
            let y = g.plot.y + row_of(g.y2(price));
            let golden = (ratio - 0.618).abs() < 0.01 || (ratio - 0.5).abs() < 0.01;
            let st = Style::new().fg(if golden {
                self.theme.accent
            } else {
                self.theme.muted
            });
            for x in g.plot.x..g.right() {
                if blank(buf, x, y) {
                    put(buf, x, y, "╌", st);
                }
            }
            let lbl = format!(" {:.1}% ", ratio * 100.0);
            put_str_clamped(
                buf,
                g.plot.x + 1,
                y,
                g.right(),
                &lbl,
                st.add_modifier(Modifier::BOLD),
            );
        }
    }

    fn draw_series(&self, buf: &mut Buffer) {
        match self.mode {
            ChartMode::Candles => self.draw_candles(buf, self.candles),
            ChartMode::HeikinAshi => {
                let end = (self.geom.start + self.geom.n).min(self.candles.len());
                let ha = heikin_ashi(&self.candles[..end]);
                self.draw_candles(buf, &ha);
            }
            ChartMode::Line => self.draw_line_area(buf),
        }
    }

    fn draw_candles(&self, buf: &mut Buffer, src: &[Candle]) {
        let g = self.geom;
        let up = Style::new().fg(self.theme.up);
        let down = Style::new().fg(self.theme.down);
        let mut flags = vec![0u8; g.price_h as usize];
        for i in 0..g.n {
            let Some(c) = src.get(g.start + i) else { break };
            let style = if c.close >= c.open { up } else { down };
            let cx = g.center_x(i);
            let (bx0, bx1) = g.body_cols(i);

            let wt = g.y2(c.high);
            let wb = g.y2(c.low);
            for hr in wt..=wb {
                let sym = match (hr == wt && hr % 2 == 1, hr == wb && hr % 2 == 0) {
                    (true, false) => "╵",
                    (false, true) => "╷",
                    _ => "│",
                };
                put(buf, cx, g.plot.y + row_of(hr), sym, style);
            }

            let (top, bot) = body_rows(g, c);
            flags.fill(0);
            for hr in top..=bot {
                flags[(hr / 2) as usize] |= if hr % 2 == 0 { 1 } else { 2 };
            }
            for (row, f) in flags.iter().enumerate() {
                let sym = match f {
                    3 => "█",
                    1 => "▀",
                    2 => "▄",
                    _ => continue,
                };
                let y = g.plot.y + row as u16;
                for x in bx0..=bx1 {
                    put(buf, x, y, sym, style);
                }
            }
        }
    }

    fn draw_line_area(&self, buf: &mut Buffer) {
        let g = self.geom;
        let slice = self.candles.get(g.start..g.start + g.n).unwrap_or(&[]);
        let Some((first, rest)) = slice.split_first() else {
            return;
        };
        let last_close = rest.last().map_or(first.close, |c| c.close);
        let rising = last_close >= first.close;
        let line_col = if rising {
            self.theme.up
        } else {
            self.theme.down
        };
        let fill_col = if rising {
            self.theme.up_vol
        } else {
            self.theme.down_vol
        };

        let fill_style = Style::new().fg(fill_col);
        let bottom_y = g.plot.y + g.price_h;
        for (i, c) in slice.iter().enumerate() {
            let row = g.plot.y + row_of(g.y2(c.close));
            let (x0, x1) = g.body_cols(i);
            for y in (row + 1)..bottom_y {
                for x in x0..=x1 {
                    put(buf, x, y, "░", fill_style);
                }
            }
        }
        let vals: Vec<Option<f64>> = slice.iter().map(|c| Some(c.close)).collect();
        draw_curve(
            buf,
            g,
            &vals,
            g.plot.y,
            g.price_h,
            |v| g.y2(v),
            Style::new().fg(line_col),
        );
    }

    fn draw_overlays(&self, buf: &mut Buffer) {
        let g = self.geom;
        let end = (g.start + g.n).min(self.candles.len());
        let hist = &self.candles[..end];
        let closes: Vec<f64> = hist.iter().map(|c| c.close).collect();
        let in_range = |v: Option<f64>| v.filter(|p| *p >= g.lo && *p <= g.hi);

        // Ichimoku Tenkan (9) / Kijun (26): mumların üstünde, kullanıcı hareketli ortalamalarının altında
        if self.ichimoku {
            let vis = &ichimoku(hist)[g.start..end];
            let tenkan: Vec<Option<f64>> = vis.iter().map(|p| in_range(p.tenkan)).collect();
            let kijun: Vec<Option<f64>> = vis.iter().map(|p| in_range(p.kijun)).collect();
            draw_curve(
                buf,
                g,
                &tenkan,
                g.plot.y,
                g.price_h,
                |v| g.y2(v),
                Style::new().fg(self.theme.ichi[0]),
            );
            draw_curve(
                buf,
                g,
                &kijun,
                g.plot.y,
                g.price_h,
                |v| g.y2(v),
                Style::new().fg(self.theme.ichi[1]),
            );
        }

        if self.bb {
            let bands = bollinger(&closes, self.indicators.bb_period, self.indicators.bb_mult);
            let vis = &bands[g.start..end];
            let hi: Vec<Option<f64>> = vis.iter().map(|b| in_range(b.map(|x| x.0))).collect();
            let mid: Vec<Option<f64>> = vis.iter().map(|b| in_range(b.map(|x| x.1))).collect();
            let lo: Vec<Option<f64>> = vis.iter().map(|b| in_range(b.map(|x| x.2))).collect();
            draw_curve(
                buf,
                g,
                &hi,
                g.plot.y,
                g.price_h,
                |v| g.y2(v),
                Style::new().fg(self.theme.bb),
            );
            draw_curve(
                buf,
                g,
                &lo,
                g.plot.y,
                g.price_h,
                |v| g.y2(v),
                Style::new().fg(self.theme.bb),
            );
            draw_curve(
                buf,
                g,
                &mid,
                g.plot.y,
                g.price_h,
                |v| g.y2(v),
                Style::new().fg(self.theme.muted),
            );
        }

        if self.vwap {
            let v = vwap(hist);
            let vis: Vec<Option<f64>> = v[g.start..end].iter().copied().map(in_range).collect();
            draw_curve(
                buf,
                g,
                &vis,
                g.plot.y,
                g.price_h,
                |p| g.y2(p),
                Style::new().fg(self.theme.vwap),
            );
        }

        if self.ema {
            for (k, &period) in self.indicators.ema.iter().enumerate().rev() {
                let e = ema(&closes, period);
                let vis: Vec<Option<f64>> = e[g.start..end].iter().copied().map(in_range).collect();
                draw_curve(
                    buf,
                    g,
                    &vis,
                    g.plot.y,
                    g.price_h,
                    |p| g.y2(p),
                    Style::new().fg(self.theme.ma[k]),
                );
            }
        }

        if self.ma {
            for (k, &period) in self.indicators.ma.iter().enumerate().rev() {
                let m = sma(&closes, period);
                let vis: Vec<Option<f64>> = m[g.start..end].iter().copied().map(in_range).collect();
                draw_curve(
                    buf,
                    g,
                    &vis,
                    g.plot.y,
                    g.price_h,
                    |p| g.y2(p),
                    Style::new().fg(self.theme.ma[k]),
                );
            }
        }

        if self.supertrend {
            let st = supertrend(
                hist,
                self.indicators.supertrend_period,
                self.indicators.supertrend_mult,
            );
            let vis = &st[g.start..end];
            let bull: Vec<Option<f64>> = vis
                .iter()
                .map(|p| {
                    p.filter(|x| x.bullish)
                        .and_then(|x| in_range(Some(x.value)))
                })
                .collect();
            let bear: Vec<Option<f64>> = vis
                .iter()
                .map(|p| {
                    p.filter(|x| !x.bullish)
                        .and_then(|x| in_range(Some(x.value)))
                })
                .collect();
            draw_curve(
                buf,
                g,
                &bull,
                g.plot.y,
                g.price_h,
                |p| g.y2(p),
                Style::new().fg(self.theme.up),
            );
            draw_curve(
                buf,
                g,
                &bear,
                g.plot.y,
                g.price_h,
                |p| g.y2(p),
                Style::new().fg(self.theme.down),
            );
        }

        if self.show_div {
            for d in divergences(hist, self.indicators.rsi_period) {
                if d.idx < g.start || d.idx >= end {
                    continue;
                }
                let vi = d.idx - g.start;
                let x = g.center_x(vi);
                let base_y = g.plot.y + row_of(g.y2(d.price));
                let y = if d.bullish {
                    (base_y + 1).min(g.plot.y + g.price_h - 1)
                } else {
                    base_y.saturating_sub(1).max(g.plot.y)
                };
                let (tag_s, col) = match (d.bullish, d.kind) {
                    (true, DivKind::Rsi) => ("▲R", self.theme.up),
                    (true, DivKind::Cvd) => ("▲C", self.theme.up),
                    (false, DivKind::Rsi) => ("▼R", self.theme.down),
                    (false, DivKind::Cvd) => ("▼C", self.theme.down),
                };
                put_str_clamped(
                    buf,
                    x,
                    y,
                    g.right(),
                    tag_s,
                    Style::new().fg(col).add_modifier(Modifier::BOLD),
                );
            }
        }

        if let Some(strat) = self.backtest {
            let report = run_backtest(hist, strat, self.indicators);
            for sig in report.signals {
                if sig.idx < g.start || sig.idx >= end {
                    continue;
                }
                let vi = sig.idx - g.start;
                let x = g.center_x(vi);
                let c = hist[sig.idx];
                let (y, sym, col) = if sig.long {
                    let ly = (g.plot.y + row_of(g.y2(c.low)) + 1).min(g.plot.y + g.price_h - 1);
                    (ly, "▲", self.theme.up)
                } else {
                    let hy = (g.plot.y + row_of(g.y2(c.high)))
                        .saturating_sub(1)
                        .max(g.plot.y);
                    (hy, "▼", self.theme.down)
                };
                put(
                    buf,
                    x,
                    y,
                    sym,
                    Style::new().fg(col).add_modifier(Modifier::BOLD),
                );
            }
        }
    }

    /// Ichimoku bulutu: Senkou A/B arasında yumuşak yeşil (A > B) ya da kırmızı (A < B) dolgu.
    /// Mumların arkasına çizilir; Tenkan/Kijun çizgileri mumların üstünde kalır (bkz. `draw_overlays`).
    fn draw_ichimoku(&self, buf: &mut Buffer) {
        if !self.ichimoku {
            return;
        }
        let g = self.geom;
        let end = (g.start + g.n).min(self.candles.len());
        let pts = ichimoku(&self.candles[..end]);
        let vis = &pts[g.start..end];
        let bottom = g.plot.y + g.price_h - 1;

        for (i, p) in vis.iter().enumerate() {
            let (Some(a), Some(b)) = (p.span_a, p.span_b) else {
                continue;
            };
            if !a.is_finite() || !b.is_finite() {
                continue;
            }
            let (top, bot) = (a.max(b), a.min(b));
            if bot > g.hi || top < g.lo {
                continue;
            }
            let y_top = (g.plot.y + row_of(g.y2(top.min(g.hi)))).max(g.plot.y);
            let y_bot = (g.plot.y + row_of(g.y2(bot.max(g.lo)))).min(bottom);
            if y_top > y_bot {
                continue;
            }
            let (x0, x1) = g.body_cols(i);
            let fill = Style::new().fg(if a >= b {
                self.theme.up_vol
            } else {
                self.theme.down_vol
            });
            for y in y_top..=y_bot {
                for x in x0..=x1 {
                    if blank(buf, x, y) {
                        put(buf, x, y, "░", fill);
                    }
                }
            }
        }
    }

    /// Asya / Londra / New York oturumları: açılış mumunda noktalı dikey çizgi ve etiket;
    /// görünür her oturum örneğinin yüksek/düşük seviyesinde oturum genişliğinde noktalı çizgi.
    ///
    /// Yüksek/düşük etiketleri mumlardan sonra çizilmelidir (fitiller onları siler); bu nedenle
    /// çizgiler burada çizilir, etiketler döndürülüp [`Self::draw_session_labels`] ile yazılır.
    fn draw_sessions(&self, buf: &mut Buffer) -> Vec<(u16, u16, String, ratatui::style::Color)> {
        // Oturum içindeki ardışık mumlardan oluşan örnek: (gün, yüksek, düşük, x0, x1)
        type Run = (i64, f64, f64, u16, u16);
        if !self.sessions || self.tf_ms > SESSION_MAX_TF_MS {
            return Vec::new();
        }
        let g = self.geom;
        let slice = self.candles.get(g.start..g.start + g.n).unwrap_or(&[]);
        let bottom = g.plot.y + g.price_h - 1;
        let mut runs: [Option<Run>; 3] = [None, None, None];
        let mut finished: Vec<(usize, Run)> = Vec::new();
        let mut last_label_x: i64 = i64::MIN / 2;

        for (i, c) in slice.iter().enumerate() {
            let day = c.open_time.div_euclid(DAY_MS);
            let tod = c.open_time.rem_euclid(DAY_MS);
            let cx = g.center_x(i);
            for (s, &(open, len, label, _)) in SESSIONS.iter().enumerate() {
                // Oturum açılış anı bu mumun içinde kalıyor mu
                if (0..self.tf_ms).contains(&(open - tod)) {
                    let dotted = Style::new().fg(self.theme.sessions[s]);
                    for y in g.plot.y + 1..=bottom {
                        if blank(buf, cx, y) {
                            put(buf, cx, y, "┊", dotted);
                        }
                    }
                    let lw = label.chars().count() as i64 + 1;
                    if cx as i64 - last_label_x >= lw {
                        put_str_clamped(
                            buf,
                            cx,
                            g.plot.y,
                            g.right(),
                            label,
                            Style::new()
                                .fg(self.theme.sessions[s])
                                .add_modifier(Modifier::BOLD),
                        );
                        last_label_x = cx as i64;
                    }
                }

                let rel = tod - open;
                if (0..len).contains(&rel) {
                    let fresh = (day, c.high, c.low, cx, cx);
                    runs[s] = match runs[s].take() {
                        // Aynı günün oturumu sürüyor
                        Some((d, hi, lo, x0, _)) if d == day => {
                            Some((day, hi.max(c.high), lo.min(c.low), x0, cx))
                        }
                        // Aradaki mumlar eksikse eski örnek kapanmış sayılır
                        Some(old) => {
                            finished.push((s, old));
                            Some(fresh)
                        }
                        None => Some(fresh),
                    };
                } else if let Some(old) = runs[s].take() {
                    finished.push((s, old));
                }
            }
        }
        for (s, old) in runs.into_iter().enumerate() {
            if let Some(old) = old {
                finished.push((s, old));
            }
        }

        let mut labels = Vec::new();
        for (s, (_, hi, lo, x0, x1)) in finished {
            let st = Style::new().fg(self.theme.sessions[s]);
            for (price, kind) in [(hi, 'H'), (lo, 'L')] {
                if !(price > g.lo && price < g.hi) {
                    continue;
                }
                let y = g.plot.y + row_of(g.y2(price));
                for x in x0..=x1 {
                    if blank(buf, x, y) {
                        put(buf, x, y, "┄", st);
                    }
                }
                // Etiket oturumun bittiği yerin hemen sağında; oturum sürüyorsa (sağda yer yok)
                // satırın sonuna yaslanır, o da olmuyorsa oturumun başının soluna yazılır.
                let lbl = format!(" {}{kind} ", SESSIONS[s].3);
                let lw = lbl.chars().count() as u16;
                let lx = if x1 + 1 + lw <= g.right() {
                    Some(x1 + 1)
                } else {
                    g.right()
                        .checked_sub(lw)
                        .filter(|&rx| rx > x0)
                        .or_else(|| x0.checked_sub(lw).filter(|&lx| lx >= g.plot.x))
                };
                if let Some(lx) = lx {
                    labels.push((lx, y, lbl, self.theme.sessions[s]));
                }
            }
        }
        labels
    }

    /// Oturum yüksek/düşük etiketleri (mumlardan sonra)
    fn draw_session_labels(
        &self,
        buf: &mut Buffer,
        labels: &[(u16, u16, String, ratatui::style::Color)],
    ) {
        for (x, y, lbl, color) in labels {
            put_str_clamped(buf, *x, *y, self.geom.right(), lbl, self.theme.tag(*color));
        }
    }

    /// Piyasa yapısı (BOS / `CHoCH`) ve mum formasyonu etiketleri. Üst üste binen etiketler atlanır.
    fn draw_structure(&self, buf: &mut Buffer) {
        if !self.structure {
            return;
        }
        let g = self.geom;
        let end = (g.start + g.n).min(self.candles.len());
        let hist = &self.candles[..end];
        let bottom = g.plot.y + g.price_h - 1;
        // (mum indeksi, altnota mı, metin, renk): `alt` = etiket mumun altında (boğa) ya da üstünde (ayı)
        let mut marks: Vec<(usize, bool, &str, ratatui::style::Color)> = Vec::new();
        for e in market_structure(hist) {
            let bullish = e.kind.bullish();
            let col = if bullish {
                self.theme.up
            } else {
                self.theme.down
            };
            marks.push((e.idx, bullish, e.kind.tag(), col));
        }
        for p in candle_patterns(hist) {
            let (below, col) = match p.kind.bullish() {
                Some(true) => (true, self.theme.up),
                Some(false) => (false, self.theme.down),
                None => (false, self.theme.muted),
            };
            marks.push((p.idx, below, p.kind.tag(), col));
        }
        marks.sort_by_key(|m| m.0);

        let (mut last_below, mut last_above): (i64, i64) = (i64::MIN / 2, i64::MIN / 2);
        for (idx, below, text, col) in marks {
            if idx < g.start {
                continue;
            }
            let x = g.center_x(idx - g.start);
            let c = hist[idx];
            let y = if below {
                (g.plot.y + row_of(g.y2(c.low)) + 1).min(bottom)
            } else {
                (g.plot.y + row_of(g.y2(c.high)))
                    .saturating_sub(1)
                    .max(g.plot.y)
            };
            let w = text.chars().count() as i64;
            let last = if below {
                &mut last_below
            } else {
                &mut last_above
            };
            if x as i64 - *last < w {
                continue;
            }
            *last = x as i64;
            put_str_clamped(
                buf,
                x,
                y,
                g.right(),
                text,
                Style::new().fg(col).add_modifier(Modifier::BOLD),
            );
        }
    }

    /// Tahmini likidasyon bantları: yüksek hacimli swing noktasına göre 10x/25x/50x/100x
    /// kaldıraçlı pozisyonların olası likidasyon fiyatı. Kısa likidasyonları alım yakıtı
    /// olduğundan yeşil, uzun likidasyonlar satım yakıtı olduğundan kırmızı.
    fn draw_liq(&self, buf: &mut Buffer) {
        if !self.liq {
            return;
        }
        let g = self.geom;
        let end = (g.start + g.n).min(self.candles.len());
        let hist = &self.candles[..end];
        let Some(last) = self
            .last
            .map(|(p, _)| p)
            .or_else(|| hist.last().map(|c| c.close))
        else {
            return;
        };
        let mut last_row: Option<u16> = None;
        for cl in liquidation_clusters(hist, last) {
            if !(cl.price > g.lo && cl.price < g.hi) {
                continue;
            }
            let y = g.plot.y + row_of(g.y2(cl.price));
            if Some(y) == last_row {
                continue;
            }
            last_row = Some(y);
            let col = if cl.is_short_liq {
                self.theme.up
            } else {
                self.theme.down
            };
            let st = Style::new().fg(col);
            for x in g.plot.x..g.right() {
                if blank(buf, x, y) {
                    put(buf, x, y, "┈", st);
                }
            }
            put_tag_in_free_spot(
                buf,
                g,
                y,
                &format!(" LİK {}x ", cl.leverage),
                self.theme.tag(col),
            );
            axis_label(
                buf,
                g,
                y,
                &fmt_price(cl.price, self.decimals),
                st.add_modifier(Modifier::BOLD),
            );
        }
    }

    fn draw_volume(&self, buf: &mut Buffer) {
        let g = self.geom;
        if g.vol_h == 0 {
            return;
        }
        let top = g.vol_top();
        let grid = Style::new().fg(self.theme.grid);
        for x in g.plot.x..g.right() {
            put(buf, x, top - 1, "─", grid);
        }
        let slice = self.candles.get(g.start..g.start + g.n).unwrap_or(&[]);
        let vmax = slice
            .iter()
            .map(|c| c.volume)
            .filter(|v| v.is_finite())
            .fold(0.0, f64::max);
        if vmax <= 0.0 {
            return;
        }
        for (i, c) in slice.iter().enumerate() {
            if !is_pos(c.volume) {
                continue;
            }
            let (bx0, bx1) = g.body_cols(i);
            let h = ((c.volume / vmax) * g.vol_h as f64)
                .round()
                .clamp(1.0, g.vol_h as f64) as u16;
            let color = if c.close >= c.open {
                self.theme.up_vol
            } else {
                self.theme.down_vol
            };
            let style = Style::new().fg(color);
            for k in 0..h {
                let y = top + g.vol_h - 1 - k;
                for x in bx0..=bx1 {
                    put(buf, x, y, "█", style);
                }
            }
        }
    }

    fn draw_sub_pane(&self, buf: &mut Buffer) {
        let g = self.geom;
        if g.sub_h == 0 || self.sub_pane == SubPane::None {
            return;
        }
        let top = g.sub_top();
        let grid = Style::new().fg(self.theme.grid);
        let muted = Style::new().fg(self.theme.muted);
        for x in g.plot.x..g.right() {
            put(buf, x, top - 1, "─", grid);
        }
        let end = (g.start + g.n).min(self.candles.len());
        let closes: Vec<f64> = self.candles[..end].iter().map(|c| c.close).collect();

        match self.sub_pane {
            SubPane::None => {}
            SubPane::Rsi => {
                let lbl = format!(" RSI({}) ", self.indicators.rsi_period);
                put_str_clamped(buf, g.plot.x + 1, top - 1, g.right(), &lbl, muted);
                let vals = rsi(&closes, self.indicators.rsi_period);
                let vis = &vals[g.start..end];
                let min_v = vis.iter().flatten().copied().fold(30.0f64, f64::min);
                let max_v = vis.iter().flatten().copied().fold(70.0f64, f64::max);
                // Başlangıç değerleri sonlu olduğu için `min_v`/`max_v` sonlu kalır (NaN olamaz)
                let lo = (min_v - 5.0).clamp(0.0, 20.0);
                let hi = (max_v + 5.0).clamp(80.0, 100.0);
                let span = (hi - lo).max(1.0);
                let max_hr = g.sub_h as i64 * 2 - 1;
                let map =
                    |v: f64| (((hi - v).clamp(0.0, span) / span) * max_hr as f64).round() as i64;

                for (lvl, txt) in [(70.0, "70"), (30.0, "30")] {
                    let y = top + row_of(map(lvl));
                    for x in g.plot.x..g.right() {
                        put(buf, x, y, "┄", grid);
                    }
                    axis_label(buf, g, y, txt, muted);
                }

                let last_rsi = vis.iter().rev().flatten().copied().next();
                let color = match last_rsi {
                    Some(v) if v >= 70.0 => self.theme.down,
                    Some(v) if v <= 30.0 => self.theme.up,
                    _ => self.theme.accent,
                };
                draw_curve(buf, g, vis, top, g.sub_h, map, Style::new().fg(color));
                if let Some(v) = last_rsi {
                    let y = top + row_of(map(v));
                    tag(
                        buf,
                        g.right(),
                        y,
                        AXIS_W,
                        &format!("{v:.1}"),
                        self.theme.tag(color),
                    );
                }
            }
            SubPane::Macd => {
                let lbl = format!(
                    " MACD({},{},{}) ",
                    self.indicators.macd_fast,
                    self.indicators.macd_slow,
                    self.indicators.macd_signal
                );
                put_str_clamped(buf, g.plot.x + 1, top - 1, g.right(), &lbl, muted);
                let pts = macd(
                    &closes,
                    self.indicators.macd_fast,
                    self.indicators.macd_slow,
                    self.indicators.macd_signal,
                );
                let vis = &pts[g.start..end];
                let mut bound = 0.0f64;
                for p in vis.iter().flatten() {
                    bound = bound
                        .max(p.macd.abs())
                        .max(p.signal.abs())
                        .max(p.hist.abs());
                }
                if !is_pos(bound) {
                    return;
                }
                bound *= 1.1;
                let max_hr = g.sub_h as i64 * 2 - 1;
                let map = |v: f64| {
                    (((bound - v) / (2.0 * bound)).clamp(0.0, 1.0) * max_hr as f64).round() as i64
                };
                let zero_hr = map(0.0);
                let zero_y = top + row_of(zero_hr);
                for x in g.plot.x..g.right() {
                    put(buf, x, zero_y, "┄", grid);
                }

                let mut flags = vec![0u8; g.sub_h as usize];
                for (i, pt) in vis.iter().enumerate() {
                    let Some(pt) = pt else { continue };
                    let hhr = map(pt.hist);
                    let (a, b) = (zero_hr.min(hhr), zero_hr.max(hhr));
                    flags.fill(0);
                    for hr in a..=b {
                        flags[(hr / 2) as usize] |= if hr % 2 == 0 { 1 } else { 2 };
                    }
                    let style = Style::new().fg(if pt.hist >= 0.0 {
                        self.theme.up_vol
                    } else {
                        self.theme.down_vol
                    });
                    let (bx0, bx1) = g.body_cols(i);
                    for (r, fl) in flags.iter().enumerate() {
                        let sym = match fl {
                            3 => "█",
                            1 => "▀",
                            2 => "▄",
                            _ => continue,
                        };
                        for x in bx0..=bx1 {
                            put(buf, x, top + r as u16, sym, style);
                        }
                    }
                }

                let m_line: Vec<Option<f64>> = vis.iter().map(|p| p.map(|x| x.macd)).collect();
                let s_line: Vec<Option<f64>> = vis.iter().map(|p| p.map(|x| x.signal)).collect();
                draw_curve(
                    buf,
                    g,
                    &s_line,
                    top,
                    g.sub_h,
                    map,
                    Style::new().fg(self.theme.ma[1]),
                );
                draw_curve(
                    buf,
                    g,
                    &m_line,
                    top,
                    g.sub_h,
                    map,
                    Style::new().fg(self.theme.accent),
                );

                if let Some(last) = vis.iter().rev().flatten().next() {
                    let col = if last.hist >= 0.0 {
                        self.theme.up
                    } else {
                        self.theme.down
                    };
                    let y = top + row_of(map(last.macd));
                    let lbl = if last.macd.abs() >= 1.0 {
                        format!("{:.1}", last.macd)
                    } else {
                        format!("{:.4}", last.macd)
                    };
                    tag(buf, g.right(), y, AXIS_W, &lbl, self.theme.tag(col));
                }
            }
            SubPane::Cvd => {
                put_str_clamped(buf, g.plot.x + 1, top - 1, g.right(), " CVD ", muted);
                let vis_candles = &self.candles[g.start..end];
                let pts = cvd(vis_candles);
                if pts.is_empty() {
                    return;
                }
                let lo = pts.iter().map(|p| p.cum).fold(f64::MAX, f64::min);
                let hi = pts.iter().map(|p| p.cum).fold(f64::MIN, f64::max);
                let span = (hi - lo).max(1e-9);
                let lo = lo - span * 0.1;
                let hi = hi + span * 0.1;
                let max_hr = g.sub_h as i64 * 2 - 1;
                let map = |v: f64| {
                    (((hi - v) / (hi - lo)).clamp(0.0, 1.0) * max_hr as f64).round() as i64
                };

                if lo < 0.0 && hi > 0.0 {
                    let zy = top + row_of(map(0.0));
                    for x in g.plot.x..g.right() {
                        put(buf, x, zy, "┄", grid);
                    }
                }

                let last_cum = pts.last().map_or(0.0, |p| p.cum);
                let col = if last_cum >= 0.0 {
                    self.theme.up
                } else {
                    self.theme.down
                };
                let vals: Vec<Option<f64>> = pts.iter().map(|p| Some(p.cum)).collect();
                draw_curve(buf, g, &vals, top, g.sub_h, map, Style::new().fg(col));
                let y = top + row_of(map(last_cum));
                let sign = if last_cum >= 0.0 { "+" } else { "-" };
                tag(
                    buf,
                    g.right(),
                    y,
                    AXIS_W,
                    &format!("{sign}{}", fmt_vol(last_cum.abs())),
                    self.theme.tag(col),
                );
            }
            SubPane::StochRsi => {
                let lbl = format!(" StochRSI({}) ", self.indicators.rsi_period);
                put_str_clamped(buf, g.plot.x + 1, top - 1, g.right(), &lbl, muted);
                let pts = stoch_rsi(&closes, self.indicators.rsi_period, 14, 3, 3);
                let vis = &pts[g.start..end];
                let max_hr = g.sub_h as i64 * 2 - 1;
                let map = |v: f64| {
                    (((100.0 - v.clamp(0.0, 100.0)) / 100.0) * max_hr as f64).round() as i64
                };
                for lvl in [80.0, 20.0] {
                    let y = top + row_of(map(lvl));
                    for x in g.plot.x..g.right() {
                        put(buf, x, y, "┄", grid);
                    }
                    axis_label(buf, g, y, &format!("{lvl:.0}"), muted);
                }
                let k_line: Vec<Option<f64>> = vis.iter().map(|p| p.map(|x| x.k)).collect();
                let d_line: Vec<Option<f64>> = vis.iter().map(|p| p.map(|x| x.d)).collect();
                draw_curve(
                    buf,
                    g,
                    &d_line,
                    top,
                    g.sub_h,
                    map,
                    Style::new().fg(self.theme.ma[1]),
                );
                draw_curve(
                    buf,
                    g,
                    &k_line,
                    top,
                    g.sub_h,
                    map,
                    Style::new().fg(self.theme.accent),
                );
                if let Some(last) = vis.iter().rev().flatten().next() {
                    let col = if last.k >= 80.0 {
                        self.theme.down
                    } else if last.k <= 20.0 {
                        self.theme.up
                    } else {
                        self.theme.accent
                    };
                    let y = top + row_of(map(last.k));
                    tag(
                        buf,
                        g.right(),
                        y,
                        AXIS_W,
                        &format!("{:.0}", last.k),
                        self.theme.tag(col),
                    );
                }
            }
            SubPane::Oi => {
                put_str_clamped(buf, g.plot.x + 1, top - 1, g.right(), " OI ", muted);
                if self.oi_hist.is_empty() {
                    let y = top + row_of(g.sub_h as i64 - 1);
                    put_str_clamped(
                        buf,
                        g.plot.x + 1,
                        y,
                        g.right(),
                        "OI geçmişi çekiliyor…",
                        muted,
                    );
                    return;
                }
                let pts = self.oi_hist;
                let first_v = pts[0].oi;
                let last_v = pts[pts.len() - 1].oi;
                let lo = pts.iter().map(|p| p.oi).fold(f64::MAX, f64::min);
                let hi = pts.iter().map(|p| p.oi).fold(f64::MIN, f64::max);
                let span = (hi - lo).max(1e-9);
                let max_hr = g.sub_h as i64 * 2 - 1;
                let hr_of =
                    |v: f64| (((hi - v) / span).clamp(0.0, 1.0) * max_hr as f64).round() as i64;
                // Seri kendi zaman eksenine sahiptir: her sütun seriden bir noktayı örnekler
                let (cols, n) = (g.plot.width as usize, pts.len());
                let col_pt = |col: usize| col * (n - 1) / (cols - 1).max(1);
                let rising = last_v >= first_v;
                let line = Style::new().fg(if rising {
                    self.theme.up
                } else {
                    self.theme.down
                });
                let fill = Style::new().fg(if rising {
                    self.theme.up_vol
                } else {
                    self.theme.down_vol
                });

                let mut prev: Option<i64> = None;
                for col in 0..cols {
                    let hr = hr_of(pts[col_pt(col)].oi);
                    let x = g.plot.x + col as u16;
                    // Dikey bağlantı dahil çizgi: her satırda üst/alt yarıyı ayrı işaretle
                    let (a, b) = match prev {
                        Some(p) if (p - hr).abs() > 1 => (hr.min(p), hr.max(p)),
                        _ => (hr, hr),
                    };
                    let mut flags = vec![0u8; g.sub_h as usize];
                    for h in a..=b {
                        flags[(h / 2) as usize] |= if h % 2 == 0 { 1 } else { 2 };
                    }
                    for (r, f) in flags.iter().enumerate() {
                        let sym = match f {
                            3 => "█",
                            1 => "▀",
                            2 => "▄",
                            _ => continue,
                        };
                        put(buf, x, top + r as u16, sym, line);
                    }
                    // Çizginin altında alan dolgusu
                    for y in top + row_of(b) + 1..top + g.sub_h {
                        put(buf, x, y, "░", fill);
                    }
                    prev = Some(hr);
                }

                let chg = if first_v > 0.0 {
                    (last_v / first_v - 1.0) * 100.0
                } else {
                    0.0
                };
                let sign = if chg >= 0.0 { "+" } else { "-" };
                let lbl = format!("{}{:.2}%", sign, chg.abs());
                let col = if rising {
                    self.theme.up
                } else {
                    self.theme.down
                };
                let y = top + row_of(hr_of(last_v));
                tag(buf, g.right(), y, AXIS_W, &lbl, self.theme.tag(col));
                // Serinin kapsadığı zaman aralığı (k mum ekseniyle hizalı değildir)
                let span_lbl = format!(
                    " {} → {} ",
                    fmt_clock(pts[0].ts),
                    fmt_clock(pts[pts.len() - 1].ts)
                );
                put_str_clamped(buf, g.plot.x + 5, top - 1, g.right(), &span_lbl, muted);
            }
        }
    }

    fn draw_drawings(&self, buf: &mut Buffer) {
        let g = self.geom;

        // Yatay destek/direnç çizgileri (D)
        let sr_st = Style::new().fg(self.theme.bb);
        for h in self.hlines {
            if !(h.price > g.lo && h.price < g.hi) {
                continue;
            }
            let y = g.plot.y + row_of(g.y2(h.price));
            for x in g.plot.x..g.right() {
                if blank(buf, x, y) {
                    put(buf, x, y, "─", sr_st);
                }
            }
            put_tag_in_free_spot(buf, g, y, " S/R ", self.theme.tag(self.theme.bb));
            axis_label(
                buf,
                g,
                y,
                &fmt_price(h.price, self.decimals),
                sr_st.add_modifier(Modifier::BOLD),
            );
        }

        // Trend çizgileri (T)
        let vis = self.candles.get(g.start..g.start + g.n).unwrap_or(&[]);
        if let (Some(first), Some(last)) = (vis.first(), vis.last()) {
            let t0 = first.open_time;
            let tf_ms = self.tf_ms.max(1);
            let x_for_time = |ts: i64| -> f64 {
                let idx = (ts - t0) as f64 / tf_ms as f64;
                g.x_of(0) as f64 + idx * g.pitch as f64 + ((g.pitch - 1) as f64) * 0.5
            };
            let max_hr = g.max_hr();
            let tl_st = Style::new()
                .fg(self.theme.accent)
                .add_modifier(Modifier::BOLD);

            for tl in self.trendlines {
                let (xa, xb) = (x_for_time(tl.t1), x_for_time(tl.t2));
                let (ya, yb) = (g.y2(tl.p1) as f64, g.y2(tl.p2) as f64);
                let dx = xb - xa;
                if dx.abs() < 0.5 {
                    continue;
                }
                let x_lo = xa.min(xb).max(g.plot.x as f64).ceil() as u16;
                let x_hi = xa.max(xb).min((g.right() - 1) as f64).floor() as u16;
                if x_lo > x_hi {
                    continue;
                }
                for x in x_lo..=x_hi {
                    let frac = (x as f64 - xa) / dx;
                    let hr = (ya + (yb - ya) * frac).round() as i64;
                    if hr < 0 || hr > max_hr {
                        continue;
                    }
                    let sym = if hr % 2 == 0 { "▀" } else { "▄" };
                    put(buf, x, g.plot.y + row_of(hr), sym, tl_st);
                }
                for &(tx, ty) in &[(xa, ya), (xb, yb)] {
                    let rx = tx.round() as i64;
                    let hr = ty.round() as i64;
                    if rx >= g.plot.x as i64 && rx < g.right() as i64 && hr >= 0 && hr <= max_hr {
                        put(buf, rx as u16, g.plot.y + row_of(hr), "●", tl_st);
                    }
                }
            }

            // 1. noktası yerleştirilmiş bekleyen trend çizgisi
            if let Some(pt) = self.pending_trend
                && pt.t1 >= t0
                && pt.t1 <= last.open_time
                && pt.p1 >= g.lo
                && pt.p1 <= g.hi
            {
                let rx = (x_for_time(pt.t1).round() as u16).clamp(g.plot.x, g.right() - 1);
                let ry = g.plot.y + row_of(g.y2(pt.p1));
                put(buf, rx, ry, "●", tl_st);
                put_str_clamped(buf, (rx + 1).min(g.right()), ry, g.right(), " T1", tl_st);
            }
        }
    }

    fn draw_levels(&self, buf: &mut Buffer) {
        let g = self.geom;

        let alert_style = Style::new().fg(self.theme.accent);
        for a in self.alerts {
            if a.triggered || a.kind != AlertKind::Price || !(a.price > g.lo && a.price < g.hi) {
                continue;
            }
            let y = g.plot.y + row_of(g.y2(a.price));
            for x in g.plot.x..g.right() {
                if blank(buf, x, y) {
                    put(buf, x, y, "┈", alert_style);
                }
            }
            let lbl = format!("⚑ {}", fmt_price(a.price, self.decimals));
            tag(
                buf,
                g.right(),
                y,
                AXIS_W,
                &lbl,
                self.theme.tag(self.theme.accent),
            );
        }

        if let Some(pos) = self.position {
            let lines = [
                (Some(pos.entry), "GİR", self.theme.accent),
                (pos.tp, "TP", self.theme.up),
                (pos.sl, "SL", self.theme.down),
                (Some(pos.liq_price()), "LİK", self.theme.down),
            ];
            for (price_opt, badge, color) in lines {
                let Some(p) = price_opt.filter(|p| *p > g.lo && *p < g.hi) else {
                    continue;
                };
                let y = g.plot.y + row_of(g.y2(p));
                let st = Style::new().fg(color);
                for x in g.plot.x..g.right() {
                    if blank(buf, x, y) {
                        put(buf, x, y, "╌", st);
                    }
                }
                put_tag_in_free_spot(buf, g, y, &format!(" {badge} "), self.theme.tag(color));
                axis_label(
                    buf,
                    g,
                    y,
                    &fmt_price(p, self.decimals),
                    st.add_modifier(Modifier::BOLD),
                );
            }
        }

        // Açık Paper Trading pozisyonları: `P` öneki hesaplayıcı çizgilerinden ayırır
        for pos in self.paper_positions {
            let lines = [
                (Some(pos.entry), "PGİR", self.theme.bb),
                (pos.tp, "PTP", self.theme.up),
                (pos.sl, "PSL", self.theme.down),
                (Some(pos.liq_price()), "PLİK", self.theme.down),
            ];
            for (price_opt, badge, color) in lines {
                let Some(p) = price_opt.filter(|p| *p > g.lo && *p < g.hi) else {
                    continue;
                };
                let y = g.plot.y + row_of(g.y2(p));
                let st = Style::new().fg(color);
                for x in g.plot.x..g.right() {
                    if blank(buf, x, y) {
                        put(buf, x, y, "┈", st);
                    }
                }
                // Paper rozetleri otomatik üretilir: aynı satırdaki başka bir etiketin üzerine yazmaz
                put_tag_in_free_spot(buf, g, y, &format!(" {badge} "), self.theme.tag(color));
                axis_label(
                    buf,
                    g,
                    y,
                    &fmt_price(p, self.decimals),
                    st.add_modifier(Modifier::BOLD),
                );
            }
        }
    }

    fn draw_axis(&self, buf: &mut Buffer) {
        let g = self.geom;
        let muted = Style::new().fg(self.theme.muted);
        let tag_row = self.last.map(|(p, _)| g.plot.y + row_of(g.y2(p)));

        let mut last_row: Option<u16> = None;
        for p in grid_prices(g.lo, g.hi, g.price_h) {
            let y = g.plot.y + row_of(g.y2(p));
            if Some(y) == last_row || Some(y) == tag_row {
                continue;
            }
            last_row = Some(y);
            axis_label(buf, g, y, &fmt_price(p, self.decimals), muted);
        }

        let dim = Style::new().fg(self.theme.dim);
        for (p, name) in [(self.hi24, "Y"), (self.lo24, "D")] {
            let Some(p) = p.filter(|p| *p > g.lo && *p < g.hi) else {
                continue;
            };
            let y = g.plot.y + row_of(g.y2(p));
            if Some(y) == tag_row {
                continue;
            }
            for x in g.plot.x..g.right() {
                if blank(buf, x, y) {
                    put(buf, x, y, "╌", dim);
                }
            }
            axis_label(
                buf,
                g,
                y,
                &format!("{name} {}", fmt_price(p, self.decimals)),
                dim,
            );
        }

        if g.vol_h > 0 {
            let slice = self.candles.get(g.start..g.start + g.n).unwrap_or(&[]);
            let vmax = slice.iter().map(|c| c.volume).fold(0.0, f64::max);
            if vmax > 0.0 {
                axis_label(buf, g, g.vol_top(), &fmt_vol(vmax), muted);
            }
        }

        if g.log_scale {
            axis_label(
                buf,
                g,
                g.time_y(),
                "LOG",
                Style::new()
                    .fg(self.theme.accent)
                    .add_modifier(Modifier::BOLD),
            );
        }
    }

    fn draw_last(&self, buf: &mut Buffer, price: f64, up: bool) {
        let g = self.geom;
        let color = if up { self.theme.up } else { self.theme.down };
        let y = g.plot.y + row_of(g.y2(price));
        let line = Style::new().fg(color);
        for x in g.plot.x..g.right() {
            if blank(buf, x, y) {
                put(buf, x, y, "┄", line);
            }
        }
        tag(
            buf,
            g.right(),
            y,
            AXIS_W,
            &fmt_price(price, self.decimals),
            self.theme.tag(color),
        );
    }

    fn draw_ruler(&self, buf: &mut Buffer, r: Ruler) {
        let g = self.geom;
        let i0 = r
            .anchor_idx
            .saturating_sub(g.start)
            .min(g.n.saturating_sub(1));
        let i1 = r
            .current_idx
            .saturating_sub(g.start)
            .min(g.n.saturating_sub(1));
        let x0 = g.center_x(i0);
        let x1 = g.center_x(i1);
        let y0 = g.plot.y + row_of(g.y2(r.anchor_price));
        let y1 = g.plot.y + row_of(g.y2(r.current_price));

        let diff = r.current_price - r.anchor_price;
        let pct = if r.anchor_price > 0.0 {
            diff / r.anchor_price * 100.0
        } else {
            0.0
        };
        let bars = r.current_idx.abs_diff(r.anchor_idx);
        let col = if diff >= 0.0 {
            self.theme.up
        } else {
            self.theme.down
        };
        let st = Style::new().fg(col);

        let (lx, rx) = (x0.min(x1), x0.max(x1));
        let (ty, by) = (y0.min(y1), y0.max(y1));
        for x in lx..=rx {
            put(buf, x, y0, "─", st);
            put(buf, x, y1, "─", st);
        }
        for y in ty..=by {
            put(buf, x0, y, "│", st);
            put(buf, x1, y, "│", st);
        }
        put(buf, x0, y0, "●", st.add_modifier(Modifier::BOLD));
        put(buf, x1, y1, "●", st.add_modifier(Modifier::BOLD));

        let sign = if diff >= 0.0 { "+" } else { "-" };
        let dur = fmt_duration(bars as i64 * self.tf_ms);
        let pill = format!(
            " {sign}{} ({}) · {bars} mum · {dur} ",
            fmt_price(diff.abs(), self.decimals),
            fmt_pct(pct)
        );
        let pw = pill.chars().count() as u16;
        if pw <= g.plot.width {
            let px = u16::midpoint(lx, rx)
                .saturating_sub(pw / 2)
                .clamp(g.plot.x, g.right().saturating_sub(pw));
            let py = if ty > g.plot.y {
                ty - 1
            } else {
                (by + 1).min(g.plot.y + g.price_h - 1)
            };
            put_str_clamped(buf, px, py, g.right(), &pill, self.theme.tag(col));
        }
    }

    fn draw_crosshair(&self, buf: &mut Buffer, mx: u16, my: u16) {
        let g = self.geom;
        let Some(i) = g.candle_at(mx) else { return };
        let cx = g.center_x(i);
        let s = Style::new().fg(self.theme.crosshair);
        for y in g.plot.y..g.plot.y + g.plot.height {
            put(buf, cx, y, "┆", s);
        }
        if my >= g.plot.y && my < g.plot.y + g.price_h {
            for x in g.plot.x..g.right() {
                put(buf, x, my, "┈", s);
            }
            put(buf, cx, my, "┼", s);
            let price = g.price_at((my - g.plot.y) as i64 * 2);
            tag(
                buf,
                g.right(),
                my,
                AXIS_W,
                &fmt_price(price, self.decimals),
                self.theme.tag(self.theme.tag_bg),
            );
        }
        let Some(c) = self.candles.get(g.start + i) else {
            return;
        };
        let label = format!(" {} ", fmt_time_tag(c.open_time, self.tf_ms));
        let w = label.chars().count() as u16;
        let lx = cx
            .saturating_sub(w / 2)
            .clamp(g.plot.x, g.right().saturating_sub(w));
        tag(
            buf,
            lx,
            g.time_y(),
            w,
            &label,
            self.theme.tag(self.theme.tag_bg),
        );
    }

    fn draw_time_axis(&self, buf: &mut Buffer) {
        let g = self.geom;
        let ty = g.time_y();
        let muted = Style::new().fg(self.theme.muted);
        for (i, label) in self.ticks() {
            let w = label.chars().count() as u16;
            let x = (g.center_x(i) + 1)
                .saturating_sub(w / 2 + 1)
                .clamp(g.plot.x, g.right().saturating_sub(w));
            put_str_clamped(buf, x, ty, g.right(), &label, muted);
        }
    }
}

impl Widget for CandleChart<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let g = self.geom;
        if g.n == 0 || area.is_empty() || g.price_h < 3 {
            return;
        }
        self.draw_grid(buf);
        let poc = self.draw_vpvr(buf);
        let session_labels = self.draw_sessions(buf);
        self.draw_ichimoku(buf);
        self.draw_fib(buf);
        self.draw_series(buf);
        self.draw_volume(buf);
        self.draw_overlays(buf);
        self.draw_structure(buf);
        self.draw_liq(buf);
        self.draw_sub_pane(buf);
        self.draw_time_axis(buf);
        self.draw_axis(buf);
        if let Some(p) = poc {
            self.draw_poc(buf, p);
        }
        self.draw_drawings(buf);
        self.draw_levels(buf);
        self.draw_session_labels(buf, &session_labels);
        if let Some((price, up)) = self.last {
            self.draw_last(buf, price, up);
        }
        if let Some(r) = self.ruler {
            self.draw_ruler(buf, r);
        }
        if let Some((mx, my)) = self.hover {
            self.draw_crosshair(buf, mx, my);
        }
    }
}
