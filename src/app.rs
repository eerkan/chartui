//! Uygulama durumu: piyasa verileri, dinamik sembol listesi, tarayıcı, çizimler, alarmlar ve pozisyonlar.

use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::binance::Trade;
pub use crate::indicators::{EMA_PERIODS, IndicatorConfig, MA_PERIODS, sma};
use crate::num::{is_pos, is_pos_finite};
use crate::paper::PaperAccount;
use crate::strategy::StrategyId;
use crate::theme::ThemeId;

/// Unix zamanı (milisaniye). Sistem saati Epoch'tan önceyse `0`.
#[must_use]
pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// Tek bir mum (OHLCV); zaman Unix milisaniyedir.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Candle {
    /// Mumun açılış zamanı (Unix ms)
    pub open_time: i64,
    /// Açılış fiyatı
    pub open: f64,
    /// En yüksek fiyat
    pub high: f64,
    /// En düşük fiyat
    pub low: f64,
    /// Kapanış fiyatı
    pub close: f64,
    /// Baz varlık cinsinden toplam hacim
    pub volume: f64,
    /// Agresif alıcı (taker buy) hacmi — CVD ve VPVR alış/satış dağılımı için
    pub buy_volume: f64,
    /// USDT cinsinden hacim
    pub quote_volume: f64,
    /// Mum içindeki işlem sayısı
    pub trades: u64,
}

/// İzlenen sembol: çift adı, kısa etiket ve fiyat ondalık basamak sayısı.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymbolInfo {
    /// Binance çift adı (`"BTCUSDT"`)
    pub pair: String,
    /// Kısa etiket (`"BTC"`)
    pub label: String,
    /// Fiyat gösteriminde kullanılan ondalık basamak sayısı
    pub decimals: usize,
}

impl SymbolInfo {
    /// Yeni sembol tanımı oluşturur.
    ///
    /// # Examples
    ///
    /// ```
    /// let s = tui_btc::app::SymbolInfo::new("BTCUSDT", "BTC", 1);
    /// assert_eq!((s.pair.as_str(), s.decimals), ("BTCUSDT", 1));
    /// ```
    #[must_use]
    pub fn new(pair: impl Into<String>, label: impl Into<String>, decimals: usize) -> Self {
        Self {
            pair: pair.into(),
            label: label.into(),
            decimals,
        }
    }

    /// Kullanıcı girdisinden (`"sol"`, `"SOLUSDT"`, `"btc/usdt"`) sembol tanımı üretir.
    pub fn from_input(raw: &str) -> Option<Self> {
        let clean: String = raw
            .trim()
            .to_uppercase()
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .collect();
        if clean.is_empty() || clean.len() > 20 {
            return None;
        }
        let pair = if clean.ends_with("USDT") && clean.len() > 4 {
            clean
        } else {
            format!("{clean}USDT")
        };
        let label = pair.strip_suffix("USDT").unwrap_or(&pair).to_string();
        if label.is_empty() {
            return None;
        }
        let decimals = fallback_catalog()
            .iter()
            .find(|s| s.pair == pair)
            .map_or(2, |s| s.decimals);
        Some(Self {
            pair,
            label,
            decimals,
        })
    }
}

/// İlk açılışta izlenen varsayılan semboller (BTC, DOGE, ZEC).
#[must_use]
pub fn default_symbols() -> Vec<SymbolInfo> {
    vec![
        SymbolInfo::new("BTCUSDT", "BTC", 1),
        SymbolInfo::new("DOGEUSDT", "DOGE", 5),
        SymbolInfo::new("ZECUSDT", "ZEC", 2),
    ]
}

/// Binance'tan katalog çekilemezse kullanılan yerleşik sembol listesi (alfabetik).
pub fn fallback_catalog() -> Vec<SymbolInfo> {
    [
        ("BTCUSDT", "BTC", 1),
        ("ETHUSDT", "ETH", 2),
        ("SOLUSDT", "SOL", 2),
        ("BNBUSDT", "BNB", 2),
        ("XRPUSDT", "XRP", 4),
        ("DOGEUSDT", "DOGE", 5),
        ("ZECUSDT", "ZEC", 2),
        ("ADAUSDT", "ADA", 4),
        ("AVAXUSDT", "AVAX", 3),
        ("LINKUSDT", "LINK", 3),
        ("SUIUSDT", "SUI", 4),
        ("LTCUSDT", "LTC", 2),
        ("BCHUSDT", "BCH", 2),
        ("DOTUSDT", "DOT", 3),
        ("ARBUSDT", "ARB", 4),
        ("OPUSDT", "OP", 4),
        ("NEARUSDT", "NEAR", 3),
        ("APTUSDT", "APT", 3),
        ("TRXUSDT", "TRX", 5),
        ("TONUSDT", "TON", 4),
    ]
    .into_iter()
    .map(|(p, l, d)| SymbolInfo::new(p, l, d))
    .collect()
}

/// Grafik periyodu: etiket, Binance aralık adı ve milisaniye cinsinden uzunluk.
#[derive(Debug, Clone, Copy)]
pub struct Timeframe {
    /// Ekranda gösterilen kısa etiket (`"1h"`)
    pub label: &'static str,
    /// Binance kline aralığı; `None` yalnız 1s periyodunda (akıştan üretilir)
    pub interval: Option<&'static str>,
    /// Bir mumun uzunluğu (milisaniye)
    pub ms: i64,
}

/// Desteklenen 9 periyot, uzundan kısağa: `1w`, `1d`, `4h`, `1h`, `30m`, `15m`, `5m`, `1m`, `1s`.
pub const TIMEFRAMES: [Timeframe; 9] = [
    Timeframe {
        label: "1w",
        interval: Some("1w"),
        ms: 604_800_000,
    },
    Timeframe {
        label: "1d",
        interval: Some("1d"),
        ms: 86_400_000,
    },
    Timeframe {
        label: "4h",
        interval: Some("4h"),
        ms: 14_400_000,
    },
    Timeframe {
        label: "1h",
        interval: Some("1h"),
        ms: 3_600_000,
    },
    Timeframe {
        label: "30m",
        interval: Some("30m"),
        ms: 1_800_000,
    },
    Timeframe {
        label: "15m",
        interval: Some("15m"),
        ms: 900_000,
    },
    Timeframe {
        label: "5m",
        interval: Some("5m"),
        ms: 300_000,
    },
    Timeframe {
        label: "1m",
        interval: Some("1m"),
        ms: 60_000,
    },
    Timeframe {
        label: "1s",
        interval: None,
        ms: 1_000,
    },
];

/// 1m periyodunun `TIMEFRAMES` içindeki indeksi
pub const TF_1M: usize = 7;
/// 1s periyodunun `TIMEFRAMES` içindeki indeksi
pub const TF_1S: usize = 8;
/// MTF 2×2 görünümünde aynı sembol için gösterilen 4 periyot: `4h`, `1h`, `15m`, `1m`
pub const MTF_TIMEFRAMES: [usize; 4] = [2, 3, 5, 7];

/// Binance aralık adından (`"1h"`) periyot indeksini bulur.
#[must_use]
pub fn tf_by_interval(interval: &str) -> Option<usize> {
    TIMEFRAMES.iter().position(|t| t.interval == Some(interval))
}

/// Etiketten periyot indeksini bulur; boşluklar kırpılır, büyük/küçük harf yok sayılır.
///
/// # Examples
///
/// ```
/// use tui_btc::app::tf_by_label;
/// assert_eq!(tf_by_label(" 1H "), Some(3));
/// assert_eq!(tf_by_label("2h"), None);
/// ```
pub fn tf_by_label(label: &str) -> Option<usize> {
    TIMEFRAMES
        .iter()
        .position(|t| t.label.eq_ignore_ascii_case(label.trim()))
}

/// Komut satırı ya da yapılandırma metni olası değerlerden biri olarak tanınmadı.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NameError;

impl fmt::Display for NameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("bilinmeyen değer")
    }
}

impl std::error::Error for NameError {}

/// Grafik çizim modu.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChartMode {
    /// Klasik mum
    #[default]
    Candles,
    /// Heikin-Ashi mumları
    HeikinAshi,
    /// Kapanış fiyatı çizgisi
    Line,
}

/// Olası adlardan değer çözer; eşdeğeri [`parse`](Self::parse).
impl FromStr for ChartMode {
    type Err = NameError;

    fn from_str(s: &str) -> Result<Self, NameError> {
        match s.trim().to_lowercase().as_str() {
            "candles" | "mum" => Ok(Self::Candles),
            "ha" | "heikinashi" | "heikin-ashi" => Ok(Self::HeikinAshi),
            "line" | "cizgi" | "çizgi" => Ok(Self::Line),
            _ => Err(NameError),
        }
    }
}

impl ChartMode {
    /// Döngüdeki bir sonraki mod: Mum → HA → Çizgi → Mum.
    #[must_use]
    pub fn next(self) -> Self {
        match self {
            Self::Candles => Self::HeikinAshi,
            Self::HeikinAshi => Self::Line,
            Self::Line => Self::Candles,
        }
    }

    /// Türkçe kısa etiket.
    pub fn label(self) -> &'static str {
        match self {
            Self::Candles => "Mum",
            Self::HeikinAshi => "HA",
            Self::Line => "Çizgi",
        }
    }

    /// Metinden mod çözer; tanınmazsa `None`.
    ///
    /// # Examples
    ///
    /// ```
    /// use tui_btc::app::ChartMode;
    /// assert_eq!(ChartMode::parse("heikin-ashi"), Some(ChartMode::HeikinAshi));
    /// assert_eq!(ChartMode::parse("?"), None);
    /// ```
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        s.parse().ok()
    }
}

/// Fiyat grafiğinin altındaki yardımcı gösterge paneli.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SubPane {
    /// Yardımcı panel kapalı
    #[default]
    None,
    /// Göreceli Güç Endeksi (RSI)
    Rsi,
    /// MACD
    Macd,
    /// Kümülatif Hacim Deltası (CVD)
    Cvd,
    /// Stokastik RSI
    StochRsi,
    /// Açık pozisyon (OI) geçmişi
    Oi,
}

/// Olası adlardan değer çözer; eşdeğeri [`parse`](Self::parse).
impl FromStr for SubPane {
    type Err = NameError;

    fn from_str(s: &str) -> Result<Self, NameError> {
        match s.trim().to_lowercase().as_str() {
            "none" | "off" | "kapali" | "kapalı" => Ok(Self::None),
            "rsi" => Ok(Self::Rsi),
            "macd" => Ok(Self::Macd),
            "cvd" => Ok(Self::Cvd),
            "stoch" | "stochrsi" | "srsi" => Ok(Self::StochRsi),
            "oi" => Ok(Self::Oi),
            _ => Err(NameError),
        }
    }
}

impl SubPane {
    /// Döngüdeki bir sonraki panel: Kapalı → RSI → MACD → CVD → `StochRSI` → `OI`.
    #[must_use]
    pub fn next(self) -> Self {
        match self {
            Self::None => Self::Rsi,
            Self::Rsi => Self::Macd,
            Self::Macd => Self::Cvd,
            Self::Cvd => Self::StochRsi,
            Self::StochRsi => Self::Oi,
            Self::Oi => Self::None,
        }
    }

    /// Türkçe kısa etiket.
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "Kapalı",
            Self::Rsi => "RSI",
            Self::Macd => "MACD",
            Self::Cvd => "CVD",
            Self::StochRsi => "StochRSI",
            Self::Oi => "OI",
        }
    }

    /// Metinden panel çözer; tanınmazsa `None`.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        s.parse().ok()
    }
}

/// Çoklu grafik yerleşimi.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LayoutMode {
    /// Tek grafik
    #[default]
    Single,
    /// İki grafik yan yana
    Split2,
    /// 2x2 dört grafik
    Grid4,
    /// Aynı sembol için 4 periyot (`4h`, `1h`, `15m`, `1m`)
    Mtf4,
}

/// Olası adlardan değer çözer; eşdeğeri [`parse`](Self::parse).
impl FromStr for LayoutMode {
    type Err = NameError;

    fn from_str(s: &str) -> Result<Self, NameError> {
        match s.trim().to_lowercase().as_str() {
            "1" | "single" | "1x1" | "tek" => Ok(Self::Single),
            "2" | "split" | "split2" | "2x1" => Ok(Self::Split2),
            "4" | "grid" | "grid4" | "2x2" => Ok(Self::Grid4),
            "mtf" | "mtf4" => Ok(Self::Mtf4),
            _ => Err(NameError),
        }
    }
}

impl LayoutMode {
    /// Döngüdeki bir sonraki yerleşim: 1x1 → 2'li → 2x2 → MTF.
    #[must_use]
    pub fn next(self) -> Self {
        match self {
            Self::Single => Self::Split2,
            Self::Split2 => Self::Grid4,
            Self::Grid4 => Self::Mtf4,
            Self::Mtf4 => Self::Single,
        }
    }

    /// Türkçe kısa etiket.
    pub fn label(self) -> &'static str {
        match self {
            Self::Single => "1x1",
            Self::Split2 => "2'li",
            Self::Grid4 => "2x2",
            Self::Mtf4 => "MTF",
        }
    }

    /// Metinden yerleşim çözer; tanınmazsa `None`.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::str::FromStr;
    /// use tui_btc::app::LayoutMode;
    /// assert_eq!(LayoutMode::from_str(" 2X2 "), Ok(LayoutMode::Grid4));
    /// assert!(LayoutMode::from_str("?").is_err());
    /// assert_eq!(LayoutMode::parse("mtf"), Some(LayoutMode::Mtf4));
    /// ```
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        s.parse().ok()
    }
}

/// Pozisyon yönü.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    /// Long (alış)
    #[default]
    Long,
    /// Short (satış)
    Short,
}

impl Side {
    /// Ters yön.
    #[must_use]
    pub fn toggle(self) -> Self {
        match self {
            Self::Long => Self::Short,
            Self::Short => Self::Long,
        }
    }

    /// İngilizce kısa etiket.
    pub fn label(self) -> &'static str {
        match self {
            Self::Long => "LONG",
            Self::Short => "SHORT",
        }
    }
}

/// Alarm koşulunun türü.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AlertKind {
    /// Fiyat hedefin üstüne/altına inince
    #[default]
    Price,
    /// RSI eşiğin üstüne çıkınca
    RsiAbove,
    /// RSI eşiğin altına inince
    RsiBelow,
    /// 1 dakikalık hareket yüzdeyi aşınca
    MovePct,
}

/// Fiyat veya gösterge/hareket koşul alarmı
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Alert {
    /// Alarmın ait olduğu çift (`"BTCUSDT"`)
    pub symbol: String,
    /// Koşul türü
    #[serde(default)]
    pub kind: AlertKind,
    /// Fiyat alarmında hedef fiyat; RSI alarmında eşik (70/30); `MovePct`'te yüzde (örn. 1.5)
    pub price: f64,
    /// Fiyat alarmında yön: `true` hedefin üstü, `false` altı
    #[serde(default)]
    pub above: bool,
    /// Alarm tetiklendi; yeniden kurulana kadar pasif
    #[serde(default)]
    pub triggered: bool,
}

impl Alert {
    /// Kullanıcı metninden alarm türü ve hedefini ayrıştırır:
    /// `"62000"`, `"rsi>70"`, `"rsi<30"`, `"%1.5"` / `"1.5%"`.
    #[must_use]
    pub fn parse_spec(raw: &str) -> Option<(AlertKind, f64)> {
        let s = raw.trim().replace([',', ' '], "");
        let low = s.to_lowercase();
        if let Some(rest) = low
            .strip_prefix("rsi>=")
            .or_else(|| low.strip_prefix("rsi>"))
        {
            let v: f64 = rest.parse().ok()?;
            return (v > 0.0 && v <= 100.0).then_some((AlertKind::RsiAbove, v));
        }
        if let Some(rest) = low
            .strip_prefix("rsi<=")
            .or_else(|| low.strip_prefix("rsi<"))
        {
            let v: f64 = rest.parse().ok()?;
            return (0.0..100.0)
                .contains(&v)
                .then_some((AlertKind::RsiBelow, v));
        }
        if let Some(rest) = low.strip_prefix('%').or_else(|| low.strip_suffix('%')) {
            let v: f64 = rest.parse().ok()?;
            return (v > 0.0 && v <= 100.0).then_some((AlertKind::MovePct, v));
        }
        let v: f64 = low.parse().ok()?;
        (v > 0.0 && v.is_finite()).then_some((AlertKind::Price, v))
    }

    /// Alarmın insan okur açıklaması (`"61,200.5 ▲ üstüne"`, `"RSI > 70"`).
    #[must_use]
    pub fn describe(&self, decimals: usize) -> String {
        match self.kind {
            AlertKind::Price => {
                let dir = if self.above {
                    "▲ üstüne"
                } else {
                    "▼ altına"
                };
                format!("{} {dir}", fmt_price(self.price, decimals))
            }
            AlertKind::RsiAbove => format!("RSI > {:.0}", self.price),
            AlertKind::RsiBelow => format!("RSI < {:.0}", self.price),
            AlertKind::MovePct => format!("1dk ±{:.2}%", self.price),
        }
    }
}

/// Tetiklenen alarmın ekranda ve bildirimde gösterilen özeti.
#[derive(Clone, Debug, PartialEq)]
pub struct AlertNotice {
    /// Çift adı
    pub symbol: String,
    /// Kısa etiket
    pub label: String,
    /// Koşulun nasıl gerçekleştiği (`"61,200.5 (üstüne çıktı)"`)
    pub summary: String,
}

/// Yerel pozisyon / kağıt `PnL` kaydı
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Position {
    /// Çift adı
    pub symbol: String,
    /// Yön
    pub side: Side,
    /// Giriş fiyatı
    pub entry: f64,
    /// Baz varlık cinsinden miktar
    pub qty: f64,
    /// Kaldıraç (1 = kaldıraçsız)
    pub leverage: f64,
    /// Take-profit fiyatı
    pub tp: Option<f64>,
    /// Stop-loss fiyatı
    pub sl: Option<f64>,
}

impl Position {
    /// Kullanılan teminat (USDT): giriş × miktar / kaldıraç.
    #[must_use]
    pub fn margin(&self) -> f64 {
        (self.entry * self.qty) / self.leverage.max(1.0)
    }

    /// `mark` fiyatında gerçekleşmemiş `PnL` (USDT).
    pub fn pnl(&self, mark: f64) -> f64 {
        let diff = match self.side {
            Side::Long => mark - self.entry,
            Side::Short => self.entry - mark,
        };
        diff * self.qty
    }

    /// `mark` fiyatında getiri yüzdesi (`PnL` / teminat).
    #[must_use]
    pub fn roe_pct(&self, mark: f64) -> f64 {
        let m = self.margin();
        if m <= 0.0 {
            0.0
        } else {
            self.pnl(mark) / m * 100.0
        }
    }

    /// Yaklaşık likidasyon fiyatı (bakım marjı %5 varsayımıyla).
    pub fn liq_price(&self) -> f64 {
        let lev = self.leverage.max(1.0);
        let factor = 0.95 / lev;
        match self.side {
            Side::Long => (self.entry * (1.0 - factor)).max(0.0),
            Side::Short => self.entry * (1.0 + factor),
        }
    }

    /// Risk / Ödül oranı (`Ödül / Risk`)
    #[must_use]
    pub fn rr_ratio(&self) -> Option<f64> {
        let (tp, sl) = (self.tp?, self.sl?);
        let reward = match self.side {
            Side::Long => tp - self.entry,
            Side::Short => self.entry - tp,
        };
        let risk = match self.side {
            Side::Long => self.entry - sl,
            Side::Short => sl - self.entry,
        };
        (reward > 0.0 && risk > 0.0).then_some(reward / risk)
    }

    /// Take-profit gerçekleşirse oluşacak `PnL`.
    #[must_use]
    pub fn tp_pnl(&self) -> Option<f64> {
        self.tp.map(|t| self.pnl(t))
    }

    /// Stop-loss devreye girerse oluşacak `PnL`.
    pub fn sl_pnl(&self) -> Option<f64> {
        self.sl.map(|s| self.pnl(s))
    }

    /// Belirli bir dolar riski ve SL mesafesi için önerilen baz varlık miktarı
    pub fn recommended_qty(entry: f64, sl: f64, risk_usd: f64) -> Option<f64> {
        let dist = (entry - sl).abs();
        (dist > 0.0 && risk_usd > 0.0).then_some(risk_usd / dist)
    }
}

/// Grafik üzerinde kullanıcı yatay destek/direnç çizgisi
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HLine {
    /// Çizginin ait olduğu çift
    pub symbol: String,
    /// Fiyat seviyesi
    pub price: f64,
}

/// Grafik üzerinde zaman-fiyat çıpalı trend çizgisi
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrendLine {
    /// Çizginin ait olduğu çift
    pub symbol: String,
    /// `TIMEFRAMES` içindeki periyot indeksi
    pub tf: usize,
    /// İlk noktanın zamanı (Unix ms)
    pub t1: i64,
    /// İlk noktanın fiyatı
    pub p1: f64,
    /// İkinci noktanın zamanı (Unix ms)
    pub t2: i64,
    /// İkinci noktanın fiyatı
    pub p2: f64,
}

/// 2. noktası beklenen trend çizgisi başlangıcı
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PendingTrend {
    /// Tıklanan ilk noktanın zamanı (Unix ms)
    pub t1: i64,
    /// İlk noktanın fiyatı
    pub p1: f64,
}

/// Binance zorla kaplama (forceOrder) akışından tek bir kayıt.
#[derive(Clone, Debug, PartialEq)]
pub struct Liquidation {
    /// Çift adı
    pub symbol: String,
    /// Likidasyon fiyatı
    pub price: f64,
    /// Kapatılan baz varlık miktarı
    pub qty: f64,
    /// Kapanışın USDT değeri
    pub quote_qty: f64,
    /// Olay zamanı (Unix ms)
    pub ts: i64,
    /// `true`: long pozisyon kapatıldı (satış)
    pub sell: bool,
}

/// Diğer borsalardan (Bybit, OKX) alınan karşılaştırma verileri
#[derive(Clone, Debug, Default)]
pub struct ExchangeQuotes {
    /// Bybit son fiyatı
    pub bybit_price: Option<f64>,
    /// Bybit fonlama oranı
    pub bybit_funding: Option<f64>,
    /// OKX son fiyatı
    pub okx_price: Option<f64>,
    /// OKX fonlama oranı
    pub okx_funding: Option<f64>,
    /// Son başarılı güncelleme (Unix ms); `0` = veri yok
    pub updated: i64,
}

/// Geçmiş fonlama oranı kaydı
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FundingPoint {
    /// Dönem başlangıcı (Unix ms)
    pub ts: i64,
    /// Dönem fonlama oranı (ondalık; `0.0001` = %0,01)
    pub rate: f64,
}

/// Tarihsel Açık Pozisyon (OI) noktası
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OiPoint {
    /// Örnek zamanı (Unix ms)
    pub ts: i64,
    /// Açık pozisyon (baz varlık)
    pub oi: f64,
    /// Açık pozisyonun USDT değeri
    pub oi_val: f64,
}

/// Anomali / ani hareket kaydı: ardışık iki tarayıcı anlık görüntüsü arasındaki fiyat hareketi
#[derive(Clone, Debug, PartialEq)]
pub struct RadarEvent {
    /// Çift adı
    pub pair: String,
    /// Kısa etiket
    pub label: String,
    /// Olay anındaki fiyat
    pub price: f64,
    /// Anlık görüntüler arası fiyat değişimi (%)
    pub move_pct: f64,
    /// Anlık görüntüler arası süre (saniye)
    pub interval_s: u64,
    /// Dakika başına normalize edilmiş hareket hızı (%/dk)
    pub speed_per_min: f64,
    /// 24 saatlik değişim (%)
    pub chg_24h: f64,
    /// 24 saatlik hacim (USDT)
    pub qvol: f64,
    /// Fiyat ondalık basamak sayısı
    pub decimals: usize,
    /// Olay zamanı (Unix ms)
    pub ts: i64,
    /// `true`: iki canlı anlık görüntüden türetildi; `false`: 24 saatlik hareketle dolduruldu
    pub live: bool,
}

/// Derinlik grafiği için ayrı çekilen geniş emir defteri. `bids` ve `asks` artan fiyat sıralıdır
/// (en iyi alış `bids`'ın sonunda, en iyi satış `asks`'ın başında).
#[derive(Clone, Debug, Default)]
pub struct DepthSnapshot {
    /// Alış seviyeleri, artan fiyat sıralı (en iyi alış sonda)
    pub bids: Vec<Level>,
    /// Satış seviyeleri, artan fiyat sıralı (en iyi satış başta)
    pub asks: Vec<Level>,
    /// Çekilme zamanı (Unix ms)
    pub updated: i64,
}

/// Salt-okunur (Read-Only) gerçek Binance Futures hesabındaki tek bir açık pozisyon
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LivePosition {
    /// Çift adı
    pub symbol: String,
    /// Yön
    pub side: Side,
    /// Ortalama giriş fiyatı
    pub entry: f64,
    /// Pozisyon miktarı (baz varlık)
    pub qty: f64,
    /// Kaldıraç
    pub leverage: f64,
    /// İşaretli (mark) fiyat
    pub mark: f64,
    /// Gerçekleşmemiş `PnL` (USDT)
    pub pnl: f64,
}

/// Salt-okunur (Read-Only) gerçek Binance Futures hesap özeti (isteğe bağlı API anahtarıyla)
#[derive(Clone, Debug, Default)]
pub struct LiveAccount {
    /// Cüzdan bakiyesi (USDT)
    pub wallet_balance: f64,
    /// Toplam gerçekleşmemiş `PnL` (USDT)
    pub unrealized_pnl: f64,
    /// Açık pozisyonlar
    pub positions: Vec<LivePosition>,
    /// Son başarılı çekme (Unix ms)
    pub updated: i64,
    /// Son istek hatası; değer varsa veri bayat sayılır
    pub error: Option<String>,
}

/// Kullanıcının F1–F4 slotlarına kaydedebileceği özel çalışma alanı şablonu
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkspacePreset {
    /// Masa numarası (1..=4 → F1..F4)
    pub slot: u8,
    /// Kullanıcının verdiği ad
    pub name: String,
    /// Periyot etiketi (`"1h"`)
    pub timeframe: String,
    /// Yerleşim
    pub layout: LayoutMode,
    /// Çizim modu
    pub chart_mode: ChartMode,
    /// Yardımcı panel
    pub sub_pane: SubPane,
    /// Tema
    pub theme: ThemeId,
    /// Hareketli ortalamalar açık
    pub show_ma: bool,
    /// EMA'lar açık
    pub show_ema: bool,
    /// Bollinger bantları açık
    pub show_bb: bool,
    /// VWAP açık
    pub show_vwap: bool,
    /// Hacim profili (VPVR) açık
    pub show_vpvr: bool,
    /// Fibonacci retracement açık
    pub show_fib: bool,
    /// Supertrend açık
    pub show_supertrend: bool,
    /// Uyumsuzluk (divergence) işaretleri açık
    pub show_div: bool,
    /// Ichimoku bulutu açık
    pub show_ichimoku: bool,
    /// Piyasa yapısı açık
    pub show_structure: bool,
    /// Oturum bantları açık
    pub show_sessions: bool,
    /// Likidasyon kümeleri açık
    pub show_liq: bool,
    /// Yan panel: `Some` kullanıcı seçimi, `None` genişliğe göre otomatik
    pub panel: Option<bool>,
}

/// Futures ek piyasa metrikleri (OI, Long/Short, Top Trader, Taker, Spot, Çoklu Borsa, Geçmiş)
#[derive(Clone, Debug, Default)]
pub struct MarketMeta {
    /// Güncel açık pozisyon (baz varlık)
    pub open_interest: Option<f64>,
    /// Değişim yüzdesinin tabanı (ilk okunan olumlu OI)
    pub oi_baseline: Option<f64>,
    /// Tüm trader long oranı (0..1)
    pub long_ratio: Option<f64>,
    /// Tüm trader short oranı (0..1)
    pub short_ratio: Option<f64>,
    /// Top trader long/short hesap oranı
    pub ls_ratio: Option<f64>,
    /// En büyük pozisyonlu traderların long oranı
    pub top_long_ratio: Option<f64>,
    /// En büyük pozisyonlu traderların short oranı
    pub top_short_ratio: Option<f64>,
    /// Taker alım hacmi
    pub taker_buy_vol: Option<f64>,
    /// Taker satım hacmi
    pub taker_sell_vol: Option<f64>,
    /// Taker alım/satım oranı
    pub taker_buy_sell: Option<f64>,
    /// Spot (BINANCE) son fiyatı
    pub spot_price: Option<f64>,
    /// Diğer borsalardan karşılaştırma verileri
    pub exchanges: ExchangeQuotes,
    /// Geçmiş fonlama oranları
    pub funding_hist: Vec<FundingPoint>,
    /// Açık pozisyon geçmişi
    pub oi_hist: Vec<OiPoint>,
    /// `oi_hist` hangi periyotla çekildi (`"5m"`, `"1h"`, …); periyot değişirse yeniden çekilir
    pub oi_hist_period: String,
    /// OI geçmişi son deneme (Unix ms)
    pub hist_updated: i64,
    /// Fonlama geçmişi son deneme (Unix ms)
    pub funding_hist_updated: i64,
    /// OI son güncelleme (Unix ms)
    pub oi_updated: i64,
    /// Long/short oranları son güncelleme (Unix ms)
    pub ls_updated: i64,
    /// Spot fiyatı son güncelleme (Unix ms)
    pub spot_updated: i64,
    /// Top-trader / taker verileri son güncelleme (Unix ms)
    pub extra_updated: i64,
}

impl MarketMeta {
    /// Açık pozisyondaki değişim yüzdesi; OI ya da taban yoksa `None`.
    #[must_use]
    pub fn oi_change_pct(&self) -> Option<f64> {
        let cur = self.open_interest?;
        let base = self.oi_baseline.filter(|b| *b > 0.0)?;
        Some((cur - base) / base * 100.0)
    }

    /// Futures - Spot makası (%)
    pub fn basis_pct(&self, futures_price: f64) -> Option<f64> {
        let spot = self.spot_price.filter(|s| *s > 0.0)?;
        (futures_price > 0.0).then_some((futures_price - spot) / spot * 100.0)
    }
}

/// Piyasa tarayıcı satırı (tüm 500+ sözleşme)
#[derive(Clone, Debug, PartialEq)]
pub struct ScannerRow {
    /// Çift adı
    pub pair: String,
    /// Kısa etiket
    pub label: String,
    /// Son fiyat
    pub price: f64,
    /// 24 saatlik değişim (%)
    pub chg_pct: f64,
    /// 24 saatlik hacim (USDT)
    pub qvol: f64,
    /// Güncel fonlama oranı
    pub funding: Option<f64>,
    /// Fiyat ondalık basamak sayısı
    pub decimals: usize,
}

/// Tarayıcı sıralama sekmesi.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScannerTab {
    /// Yükselenler
    #[default]
    Gainers,
    /// Düşenler
    Losers,
    /// Hacme göre
    Volume,
    /// Fonlamaya göre
    Funding,
}

/// Tarayıcı sekmeleri, dolaşım sırasıyla.
pub const SCANNER_TABS: [ScannerTab; 4] = [
    ScannerTab::Gainers,
    ScannerTab::Losers,
    ScannerTab::Volume,
    ScannerTab::Funding,
];

impl ScannerTab {
    /// Türkçe kısa etiket.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Gainers => "Yükselenler",
            Self::Losers => "Düşenler",
            Self::Volume => "Hacim",
            Self::Funding => "Fonlama",
        }
    }

    /// Döngüdeki bir sonraki sekme.
    #[must_use]
    pub fn next(self) -> Self {
        let i = SCANNER_TABS.iter().position(|t| *t == self).unwrap_or(0);
        SCANNER_TABS[(i + 1) % SCANNER_TABS.len()]
    }

    /// Döngüdeki bir önceki sekme.
    #[must_use]
    pub fn prev(self) -> Self {
        let i = SCANNER_TABS.iter().position(|t| *t == self).unwrap_or(0);
        SCANNER_TABS[(i + SCANNER_TABS.len() - 1) % SCANNER_TABS.len()]
    }
}

/// Sembolün 24 saatlik fiyat özeti.
#[derive(Debug, Clone, Default)]
pub struct Ticker {
    /// Son fiyat
    pub price: f64,
    /// 24 saatlik değişim
    pub chg: f64,
    /// 24 saatlik değişim (%)
    pub chg_pct: f64,
    /// 24 saatlik açılış
    pub open: f64,
    /// 24 saatlik en yüksek
    pub high: f64,
    /// 24 saatlik en düşük
    pub low: f64,
    /// 24 saatlik baz hacim
    pub base_vol: f64,
    /// 24 saatlik USDT hacmi
    pub qvol: f64,
    /// 24 saatlik işlem sayısı
    pub trades: u64,
    /// İşaretli (mark) fiyat
    pub mark: Option<f64>,
    /// Güncel fonlama oranı
    pub funding: Option<f64>,
    /// Sonraki fonlama zamanı (Unix ms)
    pub next_funding: Option<i64>,
    /// Son tik yönü: `1` yukarı, `-1` aşağı, `0` değişmedi
    pub tick: i8,
    /// Son güncelleme (Unix ms); `0` = veri yok
    pub updated: i64,
}

impl Ticker {
    /// Daha önce veri alındı mı.
    #[must_use]
    pub fn ready(&self) -> bool {
        self.updated != 0
    }

    /// 24 saatlik değişim negatif değil mi.
    pub fn is_up(&self) -> bool {
        self.chg_pct >= 0.0
    }
}

/// Emir defterinde tek bir fiyat seviyesi.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Level {
    /// Fiyat
    pub price: f64,
    /// Miktar (baz varlık)
    pub qty: f64,
}

/// İzlenen sembolün emir defteri.
#[derive(Clone, Debug, Default)]
pub struct OrderBook {
    /// Alış seviyeleri, en iyiden aşağıya (azalan)
    pub bids: Vec<Level>,
    /// Satış seviyeleri, en iyiden yukarıya (artan)
    pub asks: Vec<Level>,
    /// Son güncelleme (Unix ms); `0` = veri yok
    pub updated: i64,
}

impl OrderBook {
    /// Defterin tamamını değiştirir ve tarafları sıralar.
    pub fn set(&mut self, mut bids: Vec<Level>, mut asks: Vec<Level>, now: i64) {
        bids.sort_by(|a, b| b.price.total_cmp(&a.price));
        asks.sort_by(|a, b| a.price.total_cmp(&b.price));
        self.bids = bids;
        self.asks = asks;
        self.updated = now;
    }

    /// Yalnız en iyi alış/satış seviyelerini günceller; defter boşsa tek seviyelik defter oluşur.
    pub fn touch_best(&mut self, bid: Level, ask: Level, now: i64) {
        if self.bids.is_empty() {
            self.bids = vec![bid];
        } else {
            self.bids[0] = bid;
        }
        if self.asks.is_empty() {
            self.asks = vec![ask];
        } else {
            self.asks[0] = ask;
        }
        self.updated = now;
    }

    /// En iyi alış seviyesi.
    #[must_use]
    pub fn best_bid(&self) -> Option<Level> {
        self.bids.first().copied()
    }

    /// En iyi satış seviyesi.
    pub fn best_ask(&self) -> Option<Level> {
        self.asks.first().copied()
    }

    /// Veri alındı ve iki taraf da dolu mu.
    #[must_use]
    pub fn ready(&self) -> bool {
        self.updated != 0 && !self.bids.is_empty() && !self.asks.is_empty()
    }

    /// İlk `n` seviyenin alış ağırlığı, toplam alış ve toplam satış miktarı; toplam sıfırsa `None`.
    pub fn imbalance(&self, n: usize) -> Option<(f64, f64, f64)> {
        let b: f64 = self.bids.iter().take(n).map(|l| l.qty).sum();
        let a: f64 = self.asks.iter().take(n).map(|l| l.qty).sum();
        let tot = b + a;
        (tot > 0.0).then_some((b / tot, b, a))
    }

    /// Emir defteri fiyat gruplaması (tick aggregation): alışlar aşağı, satışlar yukarı yuvarlanır.
    pub fn aggregated(&self, decimals: usize, group_level: u8) -> (Vec<Level>, Vec<Level>) {
        let mult = book_group_mult(group_level);
        if mult <= 1 {
            return (self.bids.clone(), self.asks.clone());
        }
        let step = 10f64.powi(-(decimals as i32)) * mult as f64;
        let group_side = |src: &[Level], ceil: bool| -> Vec<Level> {
            let mut out: Vec<Level> = Vec::new();
            for l in src {
                let bucket = if ceil {
                    (l.price / step).ceil() * step
                } else {
                    (l.price / step).floor() * step
                };
                if let Some(last) = out.last_mut()
                    && (last.price - bucket).abs() < step * 0.1
                {
                    last.qty += l.qty;
                    continue;
                }
                out.push(Level {
                    price: bucket,
                    qty: l.qty,
                });
            }
            out
        };
        (group_side(&self.bids, false), group_side(&self.asks, true))
    }
}

/// Emir defteri fiyat gruplama çarpanları (tick'in katları); `book_group` bunların indeksidir.
pub const BOOK_GROUPS: [u32; 5] = [1, 10, 50, 100, 500];

/// Gruplama düzeyinin çarpanı; aralık dışı düzeyler son çarpana kırpılır.
#[must_use]
pub fn book_group_mult(level: u8) -> u32 {
    BOOK_GROUPS[(level as usize).min(BOOK_GROUPS.len() - 1)]
}

/// Bir sembolün tek bir periyottaki mum serisi ve yükleme durumu.
#[derive(Clone, Debug, Default)]
pub struct Series {
    /// Mumlar, eskiden yeniye
    pub candles: Vec<Candle>,
    /// İlk yükleme tamamlandı
    pub loaded: bool,
    /// Arka planda istek sürüyor
    pub loading: bool,
    /// Son isteğin başlangıcı (Unix ms); zaman aşımı denetimi için
    pub load_started: i64,
    /// Son deneme zamanı (başarılı ya da başarısız)
    pub last_attempt: i64,
    /// Son başarılı çekme (Unix ms)
    pub fetched_at: i64,
    /// Son hata mesajı
    pub error: Option<String>,
    /// Son bilinen işlem kimliği (1s mumlarının art arda bağlılığı için)
    pub last_id: Option<u64>,
    /// Kullanıcı en sola kaydırdığında daha eski mumları çekme isteği
    pub want_older: bool,
    /// Borsanın sakladığı en eski muma ulaşıldı; daha eskisi istenmez
    pub reached_start: bool,
}

/// Grafikte tutulan en fazla mum sayısı (1s dahil, 1s dışı geri test için çekilenler hariç).
pub const SERIES_CAP: usize = 720;
/// Geri test için seride tutulabilecek en fazla mum sayısı.
pub const KLINE_CAP: usize = 3_000;
/// Bantta tutulan en fazla işlem sayısı.
pub const TAPE_CAP: usize = 240;
/// Sembol başına tutulan en fazla zorla kaplama kaydı.
pub const LIQ_CAP: usize = 40;
/// Görünür mum sayısının alt sınırı.
pub const MIN_VISIBLE: usize = 8;
/// Görünür mum sayısının üst sınırı.
pub const MAX_VISIBLE: usize = 600;

/// Grafik genişliğine göre önerilen görünür mum sayısı (her mum 3 sütun, 24..=120 aralığında).
#[must_use]
pub fn auto_visible(plot_w: u16) -> usize {
    (plot_w as usize / 3).clamp(24, 120)
}

impl Series {
    /// Muma ekler; `cap` aşılırsa en eskisini atar.
    pub fn push(&mut self, c: Candle, cap: usize) {
        self.candles.push(c);
        if self.candles.len() > cap {
            self.candles.remove(0);
        }
    }

    /// Son mumdan `now` anına kadar eksik 1s mumlarını son kapanışla doldurur.
    pub fn fill_to(&mut self, now: i64, cap: usize) {
        let now_sec = now.div_euclid(1000) * 1000;
        let Some(last) = self.candles.last().copied() else {
            return;
        };
        let steps = (now_sec - last.open_time).div_euclid(1000);
        if steps <= 0 {
            return;
        }
        if steps as usize >= cap {
            self.candles.clear();
            self.push(candle_at(now_sec, last.close), cap);
            return;
        }
        for k in 1..=steps {
            self.push(candle_at(last.open_time + k * 1000, last.close), cap);
        }
    }
}

/// Verilen saniyede açılıp kapanışı `px` olan, hacimsiz tek bir mum üretir.
#[must_use]
pub fn candle_at(sec: i64, px: f64) -> Candle {
    Candle {
        open_time: sec,
        open: px,
        high: px,
        low: px,
        close: px,
        ..Default::default()
    }
}

static EMPTY_SERIES: Series = Series {
    candles: Vec::new(),
    loaded: false,
    loading: false,
    load_started: 0,
    last_attempt: 0,
    fetched_at: 0,
    error: None,
    last_id: None,
    want_older: false,
    reached_start: false,
};

/// Sürükleyerek kaydırmanın başlangıç durumu.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Drag {
    /// Sürüklemenin başladığı sütun
    pub start_x: u16,
    /// Sürüklemenin başladığı andaki `offset`
    pub start_offset: usize,
}

/// Fiyat/zaman cetveli: sabit uç ile hareket eden uç arasındaki ölçüm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ruler {
    /// Sabit uç mum indeksi
    pub anchor_idx: usize,
    /// Sabit uç fiyat
    pub anchor_price: f64,
    /// Hareket eden uç mum indeksi
    pub current_idx: usize,
    /// Hareket eden uç fiyat
    pub current_price: f64,
    /// Cetvel şu an sürükleniyor
    pub dragging: bool,
}

/// Açık iletişim kutusu; aynı anda yalnız biri açık kalır.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Modal {
    /// İletişim kutusu yok
    #[default]
    None,
    /// Yardım ekranı
    Help,
    /// Sembol arama
    Search {
        /// Aranan metin
        query: String,
        /// Seçili sonuç indeksi
        cursor: usize,
    },
    /// Yeni alarm girişi
    Alert {
        /// Girilen alarm metni
        input: String,
        /// Formdaki aktif alan
        selected: usize,
    },
    /// Takip pozisyonu formu
    Position {
        /// Pozisyon yönü
        side: Side,
        /// [0]=Giriş, [1]=Miktar, [2]=Kaldıraç, [3]=TP, [4]=SL, [5]=Risk($)
        fields: [String; 6],
        /// Aktif alan indeksi (`fields`)
        active: usize,
    },
    /// Piyasa tarayıcısı
    Scanner {
        /// Aktif tarayıcı sekmesi
        tab: ScannerTab,
        /// Seçili satır
        cursor: usize,
    },
    /// Pozisyon özeti
    Portfolio {
        /// Seçili pozisyon
        cursor: usize,
    },
    /// Komut satırı (`:`)
    Command {
        /// Girilen komut
        input: String,
    },
    /// Geri test
    Backtest {
        /// Seçili strateji
        strategy: StrategyId,
        /// Strateji matrisi görünümü açık
        matrix: bool,
    },
    /// Strateji ısı haritası
    Heatmap {
        /// Seçili satır
        cursor: usize,
    },
    /// Korelasyon tablosu
    Correlation,
    /// Çoklu borsa karşılaştırması
    Exchanges,
    /// Derinlik grafiği
    DepthChart,
    /// Fonlama geçmişi
    FundingHist,
    /// Anomali radarı
    Radar {
        /// Seçili olay
        cursor: usize,
    },
    /// Kağıt işlem defteri
    Paper {
        /// 0 = Emir & Açık Pozisyonlar, 1 = İşlem Günlüğü & Bakiye Eğrisi
        tab: u8,
        /// Emir yönü
        side: Side,
        /// [0]=Limit (boş=piyasa), [1]=Miktar, [2]=Kaldıraç, [3]=TP, [4]=SL
        fields: [String; 5],
        /// Aktif alan indeksi (`fields`)
        active: usize,
        /// Listede seçili kayıt
        cursor: usize,
    },
    /// Gösterge ayarları
    IndSettings {
        /// 11 gösterge ayarı: MA0,MA1,MA2, EMA0,EMA1,EMA2, BBp,BBm, `RSIp`, STp,STm
        fields: [String; 11],
        /// Aktif alan indeksi (`fields`)
        active: usize,
    },
}

/// Kullanıcı ayarlı görünüm durumu; büyük kısmı yapılandırma dosyasında saklanır.
#[derive(Clone, Debug)]
pub struct View {
    /// Grafikte gösterilen mum sayısı (`MIN_VISIBLE..=MAX_VISIBLE`)
    pub visible: usize,
    /// Kullanıcı elle yakınlaştırdı; otomatik genişlik uydurma kapalı
    pub zoomed: bool,
    /// Sağ kenardan uzaklaşma (mum sayısı); `0` = canlı uç
    pub offset: usize,
    /// Hacim paneli açık
    pub show_volume: bool,
    /// Hareketli ortalamalar açık
    pub show_ma: bool,
    /// EMA'lar açık
    pub show_ema: bool,
    /// Bollinger bantları açık
    pub show_bb: bool,
    /// VWAP açık
    pub show_vwap: bool,
    /// Hacim profili (VPVR) açık
    pub show_vpvr: bool,
    /// Fibonacci retracement açık
    pub show_fib: bool,
    /// Supertrend açık
    pub show_supertrend: bool,
    /// Uyumsuzluk işaretleri açık
    pub show_div: bool,
    /// Ichimoku bulutu açık
    pub show_ichimoku: bool,
    /// Piyasa yapısı açık
    pub show_structure: bool,
    /// Oturum bantları açık
    pub show_sessions: bool,
    /// Likidasyon kümeleri açık
    pub show_liq: bool,
    /// Grafikte işaretlenen geri test stratejisi; `None` = kapalı
    pub backtest_overlay: Option<StrategyId>,
    /// Emir defteri fiyat gruplama düzeyi (`BOOK_GROUPS` indeksi)
    pub book_group: u8,
    /// Açık yardımcı gösterge paneli
    pub sub_pane: SubPane,
    /// Çizim modu
    pub chart_mode: ChartMode,
    /// Fiyat ekseni logaritmik
    pub log_scale: bool,
    /// Çoklu grafik yerleşimi
    pub layout: LayoutMode,
    /// Renk teması
    pub theme: ThemeId,
    /// Yan panel: `Some` kullanıcı seçimi, `None` genişliğe göre otomatik
    pub panel: Option<bool>,
    /// Fare desteği açık
    pub mouse: bool,
    /// Son fare konumu (terminal sütun, satır)
    pub hover: Option<(u16, u16)>,
    /// Sürükleyerek kaydırma sürüyor
    pub drag: Option<Drag>,
    /// Cetvel ölçümü sürüyor
    pub ruler: Option<Ruler>,
}

impl Default for View {
    fn default() -> Self {
        Self {
            visible: 40,
            zoomed: false,
            offset: 0,
            show_volume: true,
            show_ma: true,
            show_ema: false,
            show_bb: false,
            show_vwap: false,
            show_vpvr: false,
            show_fib: false,
            show_supertrend: false,
            show_div: false,
            show_ichimoku: false,
            show_structure: false,
            show_sessions: false,
            show_liq: false,
            backtest_overlay: None,
            book_group: 0,
            sub_pane: SubPane::None,
            chart_mode: ChartMode::Candles,
            log_scale: false,
            layout: LayoutMode::Single,
            theme: ThemeId::Binance,
            panel: None,
            mouse: true,
            hover: None,
            drag: None,
            ruler: None,
        }
    }
}

/// Bildirimin önemi.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    /// Bilgi
    Info,
    /// Hata
    Error,
}

/// Ekranın altında kısa süre görünen bildirim.
#[derive(Clone, Debug)]
pub struct Toast {
    /// Bildirim metni
    pub msg: String,
    /// Bilgi ya da hata
    pub severity: Severity,
    /// Kaybolma zamanı (Unix ms)
    pub until: i64,
}

const TOAST_TTL_MS: i64 = 8_000;
const BIG_LIQ_USDT: f64 = 50_000.0;

/// Uygulamanın tamamının durumu; ekrandan bağımsızdır ve `State` aracılığıyla paylaşılan kilide alınır.
#[derive(Clone, Debug)]
pub struct App {
    /// İzlenen semboller (sekmeler); `tickers`/`books`/… dizinlerinde aynı indeksi kullanır
    pub symbols: Vec<SymbolInfo>,
    /// Aranabilir tam sembol kataloğu (borsadan ya da yerleşik yedek)
    pub catalog: Vec<SymbolInfo>,
    /// Seçili sembolün `symbols` içindeki indeksi
    pub symbol: usize,
    /// Seçili periyodun `TIMEFRAMES` içindeki indeksi
    pub timeframe: usize,
    /// Sembol/periyot değişince artan sayaç; arka plan işi eski isteği bırakır
    pub generation: u64,
    /// Sembol listesi değişince artan sayaç; WebSocket aboneliklerini yeniler
    pub sub_gen: u64,
    /// Kalıcı ayarlarda kaydedilmemiş değişiklik var
    pub config_dirty: bool,
    /// Gösterge parametreleri
    pub indicators: IndicatorConfig,
    /// Mum serileri; anahtar (çift, periyot indeksi)
    pub series: HashMap<(String, usize), Series>,
    /// Sembol başına 24 saatlik fiyat özeti
    pub tickers: Vec<Ticker>,
    /// Sembol başına emir defteri
    pub books: Vec<OrderBook>,
    /// Sembol başına en son işlemler (yeniden eskiye)
    pub tape: Vec<VecDeque<Trade>>,
    /// Sembol başına ek piyasa metrikleri
    pub meta: Vec<MarketMeta>,
    /// Sembol başına son zorla kaplamalar (yeniden eskiye)
    pub liquidations: Vec<VecDeque<Liquidation>>,
    /// Son tarayıcı anlık görüntüsü (tüm sözleşmeler)
    pub scanner: Vec<ScannerRow>,
    /// Tarayıcının son güncellendiği an (Unix ms); `0` = hiç çekilmedi
    pub scanner_updated: i64,
    /// Arka planda tarayıcı çekme isteği beklemede
    pub scanner_requested: bool,
    /// Çoklu borsa karşılaştırması isteği beklemede
    pub exchanges_requested: bool,
    /// Ek metrikler (top trader, taker, geçmişler) isteği beklemede
    pub extra_meta_requested: bool,
    /// Salt-okunur hesap çekme isteği beklemede
    pub account_requested: bool,
    /// Derinlik grafiği için geniş emir defteri isteği beklemede
    pub depth_requested: bool,
    /// Derinlik grafiğinin son anlık görüntüsü
    pub depth_chart: DepthSnapshot,
    /// Anomali radarı olayları
    pub radar: Vec<RadarEvent>,
    /// Salt-okunur gerçek hesap özeti; `None` = hiç çekilmedi ya da anahtar yok
    pub live_account: Option<LiveAccount>,
    /// Kullanıcının F1–F4 slotlarına kaydettiği çalışma alanları
    pub custom_workspaces: [Option<WorkspacePreset>; 4],
    /// Yatay destek/direnç çizgileri
    pub hlines: Vec<HLine>,
    /// Trend çizgileri
    pub trendlines: Vec<TrendLine>,
    /// İkinci noktası beklenen trend çizgisi
    pub pending_trend: Option<PendingTrend>,
    /// Alarmlar
    pub alerts: Vec<Alert>,
    /// Tetiklenen ama henüz bildirilmemiş alarmlar (ekran ve webhook için)
    pub pending_alerts: Vec<AlertNotice>,
    /// Kullanıcının elle girdiği takip pozisyonları (gerçek emir değil)
    pub positions: Vec<Position>,
    /// Kağıt (simülasyon) hesabı
    pub paper: PaperAccount,
    /// Kağıt hesap defterinde kaydedilmemiş değişiklik var
    pub paper_dirty: bool,
    /// Görünüm durumu
    pub view: View,
    /// Açık iletişim kutusu
    pub modal: Modal,
    /// Ekranda gösterilen son bildirim
    pub toast: Option<Toast>,
    /// Son başarılı veri alma anı (Unix ms); `0` = henüz veri yok
    pub last_data: i64,
    /// Son veri hatası ve zamanı
    pub last_error: Option<(String, i64)>,
    /// Binance sunucu saatiyle yerel saat arasındaki fark (ms)
    pub clock_offset: i64,
    /// WebSocket bağlantısı açık ve akış canlı
    pub ws_online: bool,
    /// Son REST isteğinin gidiş-dönüş süresi
    pub latency_ms: Option<u64>,
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

impl App {
    /// Varsayılan sembollerle (BTC, DOGE, ZEC) boş uygulama durumu oluşturur.
    #[must_use]
    pub fn new() -> Self {
        Self::with_symbols(default_symbols())
    }

    /// Verilen sembollerle uygulama durumu oluşturur; liste boşsa varsayılanlar kullanılır.
    pub fn with_symbols(symbols: Vec<SymbolInfo>) -> Self {
        let symbols = if symbols.is_empty() {
            default_symbols()
        } else {
            symbols
        };
        let n = symbols.len();
        Self {
            symbols,
            catalog: fallback_catalog(),
            symbol: 0,
            timeframe: TF_1M,
            generation: 1,
            sub_gen: 1,
            config_dirty: false,
            indicators: IndicatorConfig::default(),
            series: HashMap::new(),
            tickers: vec![Ticker::default(); n],
            books: vec![OrderBook::default(); n],
            tape: vec![VecDeque::new(); n],
            meta: vec![MarketMeta::default(); n],
            liquidations: vec![VecDeque::new(); n],
            scanner: Vec::new(),
            scanner_updated: 0,
            scanner_requested: false,
            exchanges_requested: false,
            extra_meta_requested: false,
            account_requested: false,
            depth_requested: false,
            depth_chart: DepthSnapshot::default(),
            radar: Vec::new(),
            live_account: None,
            custom_workspaces: [None, None, None, None],
            hlines: Vec::new(),
            trendlines: Vec::new(),
            pending_trend: None,
            alerts: Vec::new(),
            pending_alerts: Vec::new(),
            positions: Vec::new(),
            paper: PaperAccount::default(),
            paper_dirty: false,
            view: View::default(),
            modal: Modal::None,
            toast: None,
            last_data: 0,
            last_error: None,
            clock_offset: 0,
            ws_online: false,
            latency_ms: None,
        }
    }

    // ---- Sembol yönetimi -------------------------------------------------------

    /// Çift adının `symbols` içindeki indeksi (büyük/küçük harf duyarsız).
    #[must_use]
    pub fn symbol_index(&self, pair: &str) -> Option<usize> {
        self.symbols
            .iter()
            .position(|s| s.pair.eq_ignore_ascii_case(pair))
    }

    /// Seçili sembolün tanımı.
    pub fn info(&self) -> &SymbolInfo {
        &self.symbols[self.symbol]
    }

    /// `i` indeksli sembolün tanımı.
    pub fn info_at(&self, i: usize) -> &SymbolInfo {
        &self.symbols[i]
    }

    /// İzlenen çift adları, liste sırasıyla.
    pub fn pairs(&self) -> Vec<String> {
        self.symbols.iter().map(|s| s.pair.clone()).collect()
    }

    /// Aranabilir kataloğu kurar ve mevcut sembollerin etiket/ondalık bilgisini borsanın değerleriyle günceller. Boş liste yok sayılır.
    pub fn set_catalog(&mut self, mut catalog: Vec<SymbolInfo>) {
        if catalog.is_empty() {
            return;
        }
        catalog.sort_by(|a, b| a.pair.cmp(&b.pair));
        for sym in &mut self.symbols {
            if let Some(found) = catalog.iter().find(|c| c.pair == sym.pair) {
                sym.decimals = found.decimals;
                sym.label = found.label.clone();
            }
        }
        self.catalog = catalog;
    }

    /// Sembol listede yoksa ekler, varsa seçer; dönen değer seçili indekstir.
    pub fn add_or_select_symbol(&mut self, mut info: SymbolInfo) -> usize {
        if let Some(i) = self.symbol_index(&info.pair) {
            self.set_symbol(i);
            return i;
        }
        if let Some(cat) = self
            .catalog
            .iter()
            .find(|c| c.pair.eq_ignore_ascii_case(&info.pair))
        {
            info = cat.clone();
        }
        let idx = self.symbols.len();
        self.symbols.push(info);
        self.tickers.push(Ticker::default());
        self.books.push(OrderBook::default());
        self.tape.push(VecDeque::new());
        self.meta.push(MarketMeta::default());
        self.liquidations.push(VecDeque::new());
        self.symbol = idx;
        self.generation += 1;
        self.sub_gen += 1;
        self.view.offset = 0;
        self.view.drag = None;
        self.view.ruler = None;
        self.pending_trend = None;
        self.config_dirty = true;
        idx
    }

    /// `idx` indeksli sembolü listeden çıkarır ve kaldırılan çiftin adını döner. Son kalan sembol çıkarılamaz, geçersiz indekste `None`.
    pub fn remove_symbol(&mut self, idx: usize) -> Option<String> {
        if self.symbols.len() <= 1 || idx >= self.symbols.len() {
            return None;
        }
        let removed = self.symbols.remove(idx);
        self.tickers.remove(idx);
        self.books.remove(idx);
        self.tape.remove(idx);
        self.meta.remove(idx);
        self.liquidations.remove(idx);
        if self.symbol >= self.symbols.len() {
            self.symbol = self.symbols.len() - 1;
        } else if idx < self.symbol {
            self.symbol -= 1;
        }
        self.generation += 1;
        self.sub_gen += 1;
        self.view.offset = 0;
        self.view.drag = None;
        self.view.ruler = None;
        self.pending_trend = None;
        self.config_dirty = true;
        Some(removed.pair)
    }

    /// Katalogda arama yapar; eşmeler tam eş, ön ek ve içerme olmak üzere sıralanır. Boş sorguda listede olmayanlar gelir.
    #[must_use]
    pub fn search_results(&self, query: &str) -> Vec<&SymbolInfo> {
        let q = query.trim().to_uppercase();
        let mut matches: Vec<(&SymbolInfo, u8)> = self
            .catalog
            .iter()
            .filter_map(|s| {
                if q.is_empty() {
                    let in_list = u8::from(self.symbol_index(&s.pair).is_none());
                    return Some((s, in_list));
                }
                if s.label == q || s.pair == q {
                    Some((s, 0))
                } else if s.label.starts_with(&q) || s.pair.starts_with(&q) {
                    Some((s, 1))
                } else if s.pair.contains(&q) || s.label.contains(&q) {
                    Some((s, 2))
                } else {
                    None
                }
            })
            .collect();
        matches.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.pair.cmp(&b.0.pair)));
        matches.into_iter().map(|(s, _)| s).collect()
    }

    /// Anomali Radarının bir hareketi "ani" sayması için gereken dakika başına hız eşiği (%/dk).
    /// Ham hareket eşiği tek başına uzun aralıklarda yetersiz kaldığından hıza da bakılır.
    pub const RADAR_MIN_SPEED_PCT_PER_MIN: f64 = 0.5;

    /// Tarayıcı verisini günceller ve Anomali Radarını (`radar`) yeniden hesaplar.
    ///
    /// Radar, ardışık iki anlık görüntü arasındaki fiyat hareketinden türetilir. 24 saatlik
    /// haddelenmiş hacim birkaç saniyede ancak binde bir oynayabileceği için hacim farkına
    /// dayanmaz; bunun yerine hareketi dakika başına hız olarak normalize eder. Karşılaştırılacak
    /// önceki görüntü yoksa (ilk yükleme) ya da aralık çok uzun/yarım saniyeden kısa ise radar
    /// 24 saatlik en hareketli coinlerle doldurulur ve olaylar `live = false` olarak işaretlenir.
    pub fn apply_scanner_snapshot(&mut self, rows: Vec<ScannerRow>, now: i64) {
        const MIN_INTERVAL_MS: i64 = 500;
        const MAX_INTERVAL_MS: i64 = 180_000;
        // En az %0.15'lik ham hareket gürültüyü eler; uzun aralıklarda hız eşiği devreye girer
        const MIN_MOVE_PCT: f64 = 0.15;

        let interval = if self.scanner_updated > 0 {
            now - self.scanner_updated
        } else {
            0
        };
        let comparable =
            !self.scanner.is_empty() && (MIN_INTERVAL_MS..=MAX_INTERVAL_MS).contains(&interval);
        let mut events = Vec::new();

        if comparable {
            let prev: HashMap<&str, f64> = self
                .scanner
                .iter()
                .map(|r| (r.pair.as_str(), r.price))
                .collect();
            let minutes = interval as f64 / 60_000.0;
            for r in &rows {
                if r.qvol < 5_000_000.0 || r.price <= 0.0 {
                    continue;
                }
                let Some(&old_px) = prev.get(r.pair.as_str()) else {
                    continue;
                };
                if old_px <= 0.0 {
                    continue;
                }
                let mv = (r.price - old_px) / old_px * 100.0;
                let speed = mv / minutes;
                if mv.abs() >= MIN_MOVE_PCT && speed.abs() >= Self::RADAR_MIN_SPEED_PCT_PER_MIN {
                    events.push(RadarEvent {
                        pair: r.pair.clone(),
                        label: r.label.clone(),
                        price: r.price,
                        move_pct: mv,
                        interval_s: (interval / 1000).max(1) as u64,
                        speed_per_min: speed,
                        chg_24h: r.chg_pct,
                        qvol: r.qvol,
                        decimals: r.decimals,
                        ts: now,
                        live: true,
                    });
                }
            }
        }

        if events.is_empty() {
            // Karşılaştırma mümkün değil ya da piyasa sakin: 24 saatlik hareketler gösterilir
            let mut movers: Vec<&ScannerRow> =
                rows.iter().filter(|r| r.qvol >= 20_000_000.0).collect();
            movers.sort_by(|a, b| b.chg_pct.abs().total_cmp(&a.chg_pct.abs()));
            events = movers
                .into_iter()
                .take(20)
                .map(|r| RadarEvent {
                    pair: r.pair.clone(),
                    label: r.label.clone(),
                    price: r.price,
                    move_pct: r.chg_pct,
                    interval_s: 0,
                    speed_per_min: 0.0,
                    chg_24h: r.chg_pct,
                    qvol: r.qvol,
                    decimals: r.decimals,
                    ts: now,
                    live: false,
                })
                .collect();
        } else {
            events.sort_by(|a, b| b.move_pct.abs().total_cmp(&a.move_pct.abs()));
            events.truncate(25);
        }
        self.radar = events;
        self.scanner = rows;
        self.scanner_updated = now;
        self.scanner_requested = false;
    }

    /// Piyasa genişliği: (yükselen, düşen, ortalama 8s fonlama oranı)
    #[must_use]
    pub fn market_breadth(&self) -> (usize, usize, f64) {
        let mut up = 0usize;
        let mut down = 0usize;
        let mut f_sum = 0.0f64;
        let mut f_cnt = 0usize;
        for r in &self.scanner {
            if r.chg_pct > 0.0 {
                up += 1;
            } else if r.chg_pct < 0.0 {
                down += 1;
            }
            if let Some(f) = r.funding {
                f_sum += f;
                f_cnt += 1;
            }
        }
        let avg_f = if f_cnt > 0 { f_sum / f_cnt as f64 } else { 0.0 };
        (up, down, avg_f)
    }

    /// Tarayıcı satırlarını seçili sekmeye göre sıralı döndürür.
    #[must_use]
    pub fn sorted_scanner(&self, tab: ScannerTab) -> Vec<&ScannerRow> {
        let mut rows: Vec<&ScannerRow> = self.scanner.iter().collect();
        match tab {
            ScannerTab::Gainers => rows.sort_by(|a, b| b.chg_pct.total_cmp(&a.chg_pct)),
            ScannerTab::Losers => rows.sort_by(|a, b| a.chg_pct.total_cmp(&b.chg_pct)),
            ScannerTab::Volume => rows.sort_by(|a, b| b.qvol.total_cmp(&a.qvol)),
            ScannerTab::Funding => rows.sort_by(|a, b| {
                let fa = a.funding.map_or(-1.0, f64::abs);
                let fb = b.funding.map_or(-1.0, f64::abs);
                fb.total_cmp(&fa)
            }),
        }
        rows
    }

    // ---- Çizimler --------------------------------------------------------------

    /// İmleç fiyatına yakın bir yatay çizgi varsa siler, yoksa yeni destek/direnç çizgisi ekler.
    pub fn toggle_hline(&mut self, pair: &str, price: f64, tol: f64) -> bool {
        if let Some(pos) = self
            .hlines
            .iter()
            .position(|h| h.symbol.eq_ignore_ascii_case(pair) && (h.price - price).abs() <= tol)
        {
            self.hlines.remove(pos);
            self.config_dirty = true;
            return false;
        }
        self.hlines.push(HLine {
            symbol: pair.to_uppercase(),
            price,
        });
        self.config_dirty = true;
        true
    }

    /// Bitmiş bir trend çizgisi ekler ve ayarları kirli işaretler.
    pub fn add_trendline(&mut self, tl: TrendLine) {
        self.trendlines.push(tl);
        self.config_dirty = true;
    }

    /// Çifte ait yatay çizgileri ve trend çizgilerini siler; silinen sayıyı döner.
    pub fn clear_drawings_for(&mut self, pair: &str) -> usize {
        let b1 = self.hlines.len();
        let b2 = self.trendlines.len();
        self.hlines.retain(|h| !h.symbol.eq_ignore_ascii_case(pair));
        self.trendlines
            .retain(|t| !t.symbol.eq_ignore_ascii_case(pair));
        self.pending_trend = None;
        let removed = (b1 - self.hlines.len()) + (b2 - self.trendlines.len());
        if removed > 0 {
            self.config_dirty = true;
        }
        removed
    }

    // ---- Seçim -----------------------------------------------------------------

    /// Seçili periyot.
    #[must_use]
    pub fn tf(&self) -> &'static Timeframe {
        &TIMEFRAMES[self.timeframe]
    }

    /// Seçili sembolün fiyat ondalık basamak sayısı.
    pub fn decimals(&self) -> usize {
        self.info().decimals
    }

    /// Seçili sembol/periyot anahtarı (`series` ile aynı biçimde).
    pub fn key(&self) -> (String, usize) {
        (self.info().pair.clone(), self.timeframe)
    }

    /// `sym` indeksli sembolün `tf` periyot serisi; yüklenmemişse `None`.
    #[must_use]
    pub fn series(&self, sym: usize, tf: usize) -> Option<&Series> {
        let pair = &self.symbols.get(sym)?.pair;
        self.series.get(&(pair.clone(), tf))
    }

    /// Çift adıyla seri arar.
    pub fn series_by_pair(&self, pair: &str, tf: usize) -> Option<&Series> {
        self.series.get(&(pair.to_string(), tf))
    }

    /// `sym` indeksli sembolün `tf` serisi; yoksa boş olarak oluşturur.
    pub fn series_mut(&mut self, sym: usize, tf: usize) -> &mut Series {
        let pair = self.symbols[sym].pair.clone();
        self.series.entry((pair, tf)).or_default()
    }

    /// Çift adıyla seri; yoksa boş olarak oluşturur.
    pub fn series_mut_by_pair(&mut self, pair: &str, tf: usize) -> &mut Series {
        self.series.entry((pair.to_string(), tf)).or_default()
    }

    /// Seçili sembolün seçili periyot serisi; yoksa boş seriyi döner.
    pub fn cur(&self) -> &Series {
        self.series(self.symbol, self.timeframe)
            .unwrap_or(&EMPTY_SERIES)
    }

    /// Seçili sembolün fiyat özeti.
    pub fn ticker(&self) -> &Ticker {
        &self.tickers[self.symbol]
    }

    /// Seçili sembolün emir defteri.
    pub fn book(&self) -> &OrderBook {
        &self.books[self.symbol]
    }

    /// Seçili sembolün son işlemleri (yeniden eskiye).
    pub fn tape(&self) -> &VecDeque<Trade> {
        &self.tape[self.symbol]
    }

    /// Seçili sembolün ek piyasa metrikleri.
    pub fn meta(&self) -> &MarketMeta {
        &self.meta[self.symbol]
    }

    /// Seçili sembolün son zorla kaplamaları.
    pub fn liquidations(&self) -> &VecDeque<Liquidation> {
        &self.liquidations[self.symbol]
    }

    /// Seçili serideki mum sayısı.
    #[must_use]
    pub fn total(&self) -> usize {
        self.cur().candles.len()
    }

    /// Seçili sembolü değiştirir; kaydırma ve çizim durumunu sıfırlar. Geçersiz veya aynı indekste hiçbir şey değişmez.
    pub fn set_symbol(&mut self, i: usize) {
        if i < self.symbols.len() && i != self.symbol {
            self.symbol = i;
            self.generation += 1;
            self.view.offset = 0;
            self.view.drag = None;
            self.view.ruler = None;
            self.pending_trend = None;
            self.config_dirty = true;
        }
    }

    /// Seçili periyodu değiştirir; kaydırma ve çizim durumunu sıfırlar.
    pub fn set_timeframe(&mut self, i: usize) {
        if i < TIMEFRAMES.len() && i != self.timeframe {
            self.timeframe = i;
            self.generation += 1;
            self.view.offset = 0;
            self.view.drag = None;
            self.view.ruler = None;
            self.pending_trend = None;
            self.config_dirty = true;
        }
    }

    /// Sembol listesinde `delta` adım dolaşır (uçtan sarmalı).
    pub fn cycle_symbol(&mut self, delta: i32) {
        let n = self.symbols.len() as i32;
        if n > 0 {
            self.set_symbol((self.symbol as i32 + delta).rem_euclid(n) as usize);
        }
    }

    /// Periyot listesinde `delta` adım dolaşır (uçtan sarmalı).
    pub fn cycle_timeframe(&mut self, delta: i32) {
        let n = TIMEFRAMES.len() as i32;
        self.set_timeframe((self.timeframe as i32 + delta).rem_euclid(n) as usize);
    }

    /// Çoklu grafik yerleşiminde gösterilecek sembol indeksleri; seçili sembolden başlar.
    #[must_use]
    pub fn visible_symbols(&self, max_panes: usize) -> Vec<usize> {
        let count = max_panes.min(self.symbols.len()).max(1);
        (0..count)
            .map(|d| (self.symbol + d) % self.symbols.len())
            .collect()
    }

    // ---- Alarmlar ve Pozisyonlar ------------------------------------------------

    /// Çifte ait alarmlar, liste indeksleriyle.
    pub fn alerts_for(&self, pair: &str) -> Vec<(usize, &Alert)> {
        self.alerts
            .iter()
            .enumerate()
            .filter(|(_, a)| a.symbol.eq_ignore_ascii_case(pair))
            .collect()
    }

    /// Çifte fiyat alarmı ekler; hedef geçersizse `false`.
    pub fn add_alert(&mut self, pair: &str, target: f64) -> bool {
        self.add_alert_kind(pair, AlertKind::Price, target)
    }

    /// Çifte belirli türde alarm ekler; hedef geçersizse `false`.
    pub fn add_alert_kind(&mut self, pair: &str, kind: AlertKind, target: f64) -> bool {
        if !is_pos_finite(target) {
            return false;
        }
        let cur_px = self
            .symbol_index(pair)
            .and_then(|i| self.tickers[i].ready().then_some(self.tickers[i].price))
            .unwrap_or(0.0);
        let above = matches!(kind, AlertKind::Price) && target >= cur_px;
        self.alerts.push(Alert {
            symbol: pair.to_uppercase(),
            kind,
            price: target,
            above,
            triggered: false,
        });
        self.config_dirty = true;
        true
    }

    /// `idx` indeksli alarmı siler; aralık dışındaysa `false`.
    pub fn remove_alert(&mut self, idx: usize) -> bool {
        if idx < self.alerts.len() {
            self.alerts.remove(idx);
            self.config_dirty = true;
            true
        } else {
            false
        }
    }

    fn check_alerts(&mut self, sym: usize, price: f64) {
        if !is_pos(price) || sym >= self.symbols.len() {
            return;
        }
        let pair = self.symbols[sym].pair.clone();
        let label = self.symbols[sym].label.clone();
        let decimals = self.symbols[sym].decimals;

        // 1m mum değişimi ve RSI yalnızca o türde bekleyen alarm varsa hesaplanır
        let has_rsi = self.alerts.iter().any(|a| {
            !a.triggered
                && a.symbol.eq_ignore_ascii_case(&pair)
                && matches!(a.kind, AlertKind::RsiAbove | AlertKind::RsiBelow)
        });
        let has_move = self.alerts.iter().any(|a| {
            !a.triggered
                && a.symbol.eq_ignore_ascii_case(&pair)
                && matches!(a.kind, AlertKind::MovePct)
        });

        let latest_rsi = if has_rsi {
            let tf = if sym == self.symbol {
                self.timeframe
            } else {
                TF_1M
            };
            self.series(sym, tf).and_then(|s| {
                let closes: Vec<f64> = s.candles.iter().map(|c| c.close).collect();
                crate::indicators::rsi(&closes, self.indicators.rsi_period)
                    .last()
                    .and_then(|v| *v)
            })
        } else {
            None
        };

        let cur_1m_move = if has_move {
            self.series(sym, TF_1M)
                .and_then(|s| s.candles.last())
                .and_then(|c| (c.open > 0.0).then_some((price - c.open) / c.open * 100.0))
        } else {
            None
        };

        let mut fired = Vec::new();
        for a in &mut self.alerts {
            if a.triggered || !a.symbol.eq_ignore_ascii_case(&pair) {
                continue;
            }
            let summary = match a.kind {
                AlertKind::Price => {
                    let hit = (a.above && price >= a.price) || (!a.above && price <= a.price);
                    hit.then(|| {
                        let dir = if a.above {
                            "üstüne çıktı"
                        } else {
                            "altına indi"
                        };
                        format!("{} ({dir})", fmt_price(a.price, decimals))
                    })
                }
                AlertKind::RsiAbove => latest_rsi
                    .filter(|r| *r >= a.price)
                    .map(|r| format!("RSI {:.1} >= {:.0}", r, a.price)),
                AlertKind::RsiBelow => latest_rsi
                    .filter(|r| *r <= a.price)
                    .map(|r| format!("RSI {:.1} <= {:.0}", r, a.price)),
                AlertKind::MovePct => cur_1m_move
                    .filter(|m| m.abs() >= a.price)
                    .map(|m| format!("1dk hareket {}", fmt_pct(m))),
            };
            if let Some(summary) = summary {
                a.triggered = true;
                fired.push(AlertNotice {
                    symbol: pair.clone(),
                    label: label.clone(),
                    summary,
                });
            }
        }
        if !fired.is_empty() {
            self.config_dirty = true;
            for n in fired {
                self.toast(
                    Severity::Info,
                    format!("ALARM {}/USDT {}", n.label, n.summary),
                );
                self.pending_alerts.push(n);
            }
        }
    }

    /// Çifte ait takip pozisyonu.
    #[must_use]
    pub fn position_for(&self, pair: &str) -> Option<&Position> {
        self.positions
            .iter()
            .find(|p| p.symbol.eq_ignore_ascii_case(pair))
    }

    /// Pozisyonu ekler ya da aynı çiftteki mevcut olanın üstüne yazar.
    pub fn set_position(&mut self, pos: Position) {
        if let Some(existing) = self
            .positions
            .iter_mut()
            .find(|p| p.symbol.eq_ignore_ascii_case(&pos.symbol))
        {
            *existing = pos;
        } else {
            self.positions.push(pos);
        }
        self.config_dirty = true;
    }

    /// Çifte ait pozisyonu siler; yoksa `false`.
    pub fn remove_position(&mut self, pair: &str) -> bool {
        let before = self.positions.len();
        self.positions
            .retain(|p| !p.symbol.eq_ignore_ascii_case(pair));
        if self.positions.len() == before {
            false
        } else {
            self.config_dirty = true;
            true
        }
    }

    // ---- Görünüm ---------------------------------------------------------------

    /// Yardım ekranı açık mı.
    #[must_use]
    pub fn help(&self) -> bool {
        matches!(self.modal, Modal::Help)
    }

    /// Yardım ekranını açar/kapar (açık iletişim kutusunun yerini alır).
    pub fn set_help(&mut self, on: bool) {
        self.modal = if on { Modal::Help } else { Modal::None };
    }

    /// Verilen terminal genişliğinde yan panel gösterilsin mi.
    #[must_use]
    pub fn panel_visible(&self, width: u16) -> bool {
        let auto = match self.view.layout {
            LayoutMode::Grid4 | LayoutMode::Mtf4 => width >= 180,
            _ => width >= 118,
        };
        self.view.panel.unwrap_or(auto)
    }

    /// Görünür mum sayısını adım adım değiştirir (pozitif = uzaklaş).
    pub fn zoom(&mut self, steps: i32) {
        let factor = 0.8f64.powi(steps);
        let v = (self.view.visible as f64 * factor).round();
        self.view.visible = (v as usize).clamp(MIN_VISIBLE, MAX_VISIBLE);
        self.view.zoomed = true;
        self.clamp_offset();
    }

    /// Kullanıcı elle yakınlaştırmadıysa görünür mum sayısını grafik genişliğine uydurur.
    pub fn sync_auto_zoom(&mut self, plot_w: u16) {
        if !self.view.zoomed {
            self.view.visible = auto_visible(plot_w);
        }
    }

    /// Grafiği `delta` mum kaydırır (pozitif = geçmişe).
    pub fn pan(&mut self, delta: i64) {
        self.set_offset(self.view.offset as i64 - delta);
    }

    /// Sağ kenardan uzaklığı ayarlar; aralık dışı değerler kırpılır, sürükleme biter.
    pub fn set_offset(&mut self, offset: i64) {
        let max = self.total().saturating_sub(1) as i64;
        self.view.offset = offset.clamp(0, max) as usize;
        self.view.drag = None;
        self.request_older_if_near_edge();
    }

    /// En yeni muma döner.
    pub fn to_live(&mut self) {
        self.view.offset = 0;
    }

    /// Mevcut en eski muma gider.
    pub fn to_oldest(&mut self) {
        self.view.offset = self.total().saturating_sub(self.view.visible);
        self.request_older_if_near_edge();
    }

    /// Kullanıcı geçmişin en soluna yaklaştıysa daha eski mumların arka planda çekilmesini ister.
    pub fn request_older_if_near_edge(&mut self) {
        if self.timeframe == TF_1S {
            return;
        }
        let key = self.key();
        let vis = self.view.visible;
        let off = self.view.offset;
        if let Some(s) = self.series.get_mut(&key)
            && s.loaded
            && !s.loading
            && !s.reached_start
            && s.candles.len() < KLINE_CAP
            && off + vis + 20 >= s.candles.len()
        {
            s.want_older = true;
        }
    }

    /// Aktif ekran düzenini kullanıcı slotuna (`1..=4`) kaydeder.
    pub fn save_workspace(&mut self, slot: u8) -> String {
        let slot = slot.clamp(1, 4);
        let idx = slot as usize - 1;
        let name = format!(
            "F{slot}: Özel ({} · {})",
            self.tf().label,
            self.view.layout.label()
        );
        let preset = WorkspacePreset {
            slot,
            name: name.clone(),
            timeframe: self.tf().label.to_string(),
            layout: self.view.layout,
            chart_mode: self.view.chart_mode,
            sub_pane: self.view.sub_pane,
            theme: self.view.theme,
            show_ma: self.view.show_ma,
            show_ema: self.view.show_ema,
            show_bb: self.view.show_bb,
            show_vwap: self.view.show_vwap,
            show_vpvr: self.view.show_vpvr,
            show_fib: self.view.show_fib,
            show_supertrend: self.view.show_supertrend,
            show_div: self.view.show_div,
            show_ichimoku: self.view.show_ichimoku,
            show_structure: self.view.show_structure,
            show_sessions: self.view.show_sessions,
            show_liq: self.view.show_liq,
            panel: self.view.panel,
        };
        self.custom_workspaces[idx] = Some(preset);
        self.config_dirty = true;
        name
    }

    /// Kayıtlı çalışma alanları (`F1`–`F4`); kullanıcı özel kaydettiyse onu yükler.
    pub fn apply_workspace(&mut self, slot: u8) -> String {
        let idx = slot.clamp(1, 4) as usize - 1;
        if let Some(p) = self.custom_workspaces[idx].clone() {
            if let Some(tf) = tf_by_label(&p.timeframe) {
                self.set_timeframe(tf);
            }
            self.view.layout = p.layout;
            self.view.chart_mode = p.chart_mode;
            self.view.sub_pane = p.sub_pane;
            self.view.theme = p.theme;
            self.view.show_ma = p.show_ma;
            self.view.show_ema = p.show_ema;
            self.view.show_bb = p.show_bb;
            self.view.show_vwap = p.show_vwap;
            self.view.show_vpvr = p.show_vpvr;
            self.view.show_fib = p.show_fib;
            self.view.show_supertrend = p.show_supertrend;
            self.view.show_div = p.show_div;
            self.view.show_ichimoku = p.show_ichimoku;
            self.view.show_structure = p.show_structure;
            self.view.show_sessions = p.show_sessions;
            self.view.show_liq = p.show_liq;
            self.view.panel = p.panel;
            self.config_dirty = true;
            return p.name;
        }
        match slot {
            1 => {
                // F1: Scalping
                self.set_timeframe(TF_1M);
                self.view.layout = LayoutMode::Single;
                self.view.chart_mode = ChartMode::Candles;
                self.view.show_vpvr = true;
                self.view.show_vwap = true;
                self.view.show_fib = false;
                self.view.show_supertrend = false;
                self.view.sub_pane = SubPane::Cvd;
                self.view.panel = Some(true);
                self.config_dirty = true;
                "F1: Scalping (1m · VPVR · VWAP · CVD)".to_string()
            }
            2 => {
                // F2: Swing
                self.set_timeframe(2); // 4h
                self.view.layout = LayoutMode::Single;
                self.view.chart_mode = ChartMode::Candles;
                self.view.show_ma = true;
                self.view.show_ema = true;
                self.view.show_supertrend = true;
                self.view.show_fib = true;
                self.view.show_vpvr = false;
                self.view.sub_pane = SubPane::Rsi;
                self.view.panel = Some(false);
                self.config_dirty = true;
                "F2: Swing (4h · Supertrend · Fib · RSI)".to_string()
            }
            3 => {
                // F3: MTF 2x2 Masası
                self.view.layout = LayoutMode::Mtf4;
                self.view.show_ma = true;
                self.view.show_volume = true;
                self.view.sub_pane = SubPane::None;
                self.config_dirty = true;
                "F3: MTF 2x2 Masası (4h / 1h / 15m / 1m)".to_string()
            }
            _ => {
                // F4: Quant / Sinyal
                self.set_timeframe(5); // 15m
                self.view.layout = LayoutMode::Single;
                self.view.show_bb = true;
                self.view.show_supertrend = true;
                self.view.show_div = true;
                self.view.sub_pane = SubPane::Macd;
                self.view.panel = Some(true);
                self.config_dirty = true;
                "F4: Quant (15m · BB · Supertrend · Divergence · MACD)".to_string()
            }
        }
    }

    /// Seçili serinin güncel ATR değeri (1.5× ATR SL önerisi ve bilgi şeridi için)
    #[must_use]
    pub fn current_atr(&self) -> Option<f64> {
        let cs = &self.cur().candles;
        crate::indicators::atr(cs, self.indicators.atr_period)
            .last()
            .and_then(|v| *v)
    }

    /// Canlı uçta ise yarım pencere geriye gider, değilken canlı uca döner.
    pub fn toggle_follow(&mut self) {
        if self.view.offset == 0 {
            let back = (self.view.visible / 2).max(1) as i64;
            self.set_offset(back);
        } else {
            self.to_live();
        }
    }

    fn clamp_offset(&mut self) {
        let max = self.total().saturating_sub(1);
        self.view.offset = self.view.offset.min(max);
    }

    // ---- Saat ------------------------------------------------------------------

    /// Tahmini Binance sunucu zamanı (Unix ms).
    #[must_use]
    pub fn server_now(&self) -> i64 {
        now_ms() + self.clock_offset
    }

    /// Seçili periyodun mum kapanışına kalan süre (ms).
    pub fn countdown_ms(&self) -> i64 {
        let tf = self.tf().ms;
        tf - self.server_now().rem_euclid(tf)
    }

    /// Sunucudan gelen zamanla saat farkını günceller; ilk örnek doğrudan, sonrakiler ağırlıklı ortalama.
    pub fn note_server_time(&mut self, server_ms: i64) {
        let offset = server_ms - now_ms();
        self.clock_offset = if self.last_data == 0 {
            offset
        } else {
            (self.clock_offset as f64 * 0.8 + offset as f64 * 0.2).round() as i64
        };
    }

    // ---- Veri ------------------------------------------------------------------

    /// Veri aldığını işaretler: son veri zamanını günceller, hatayı temizler.
    pub fn data_ok(&mut self) {
        self.last_data = now_ms();
        self.last_error = None;
    }

    /// Veri hatasını kaydeder ve ekranda bildirim olarak gösterir.
    pub fn data_fail(&mut self, msg: impl Into<String>) {
        let msg = msg.into();
        self.last_error = Some((msg.clone(), now_ms()));
        self.toast(Severity::Error, msg);
    }

    /// Kısa süreli bildirim gösterir; aynı metin ekrandaysa yinelenmez.
    pub fn toast(&mut self, severity: Severity, msg: impl Into<String>) {
        let msg = msg.into();
        if let Some(t) = &self.toast
            && t.msg == msg
            && t.until > now_ms()
        {
            return;
        }
        self.toast = Some(Toast {
            msg,
            severity,
            until: now_ms() + TOAST_TTL_MS,
        });
    }

    /// Süresi dolmamış bildirim.
    #[must_use]
    pub fn active_toast(&self) -> Option<&Toast> {
        self.toast.as_ref().filter(|t| t.until > now_ms())
    }

    /// Sembolün 24 saatlik özetini günceller; mark/fonlama alanlarını korur, alarmları ve kağıt hesabı işler.
    pub fn apply_ticker(&mut self, i: usize, mut t: Ticker) {
        if i >= self.symbols.len() {
            return;
        }
        let price = t.price;
        let pair = self.symbols[i].pair.clone();
        let old = &mut self.tickers[i];
        if old.ready() {
            t.tick = if t.price > old.price {
                1
            } else if t.price < old.price {
                -1
            } else {
                old.tick
            };
        }
        t.mark = old.mark;
        t.funding = old.funding;
        t.next_funding = old.next_funding;
        t.updated = now_ms();
        *old = t;
        self.data_ok();
        self.check_alerts(i, price);
        self.process_paper(&pair, price);
    }

    fn process_paper(&mut self, pair: &str, price: f64) {
        let evs = self.paper.on_price(pair, price);
        if !evs.is_empty() {
            self.paper_dirty = true;
            for msg in evs {
                self.toast(Severity::Info, msg);
            }
        }
    }

    /// Çoklu borsa karşılaştırma verilerini (Bybit, OKX) yazar; `None` gelen taraf değişmez.
    pub fn set_exchanges(
        &mut self,
        i: usize,
        bybit: Option<(f64, Option<f64>)>,
        okx: Option<(f64, Option<f64>)>,
    ) {
        if let Some(m) = self.meta.get_mut(i) {
            if let Some((p, f)) = bybit {
                m.exchanges.bybit_price = Some(p);
                m.exchanges.bybit_funding = f;
            }
            if let Some((p, f)) = okx {
                m.exchanges.okx_price = Some(p);
                m.exchanges.okx_funding = f;
            }
            m.exchanges.updated = now_ms();
        }
    }

    /// İşaretli fiyat, fonlama oranı ve sonraki fonlama zamanını yazar.
    pub fn set_mark(
        &mut self,
        i: usize,
        mark: Option<f64>,
        funding: Option<f64>,
        next: Option<i64>,
    ) {
        if let Some(t) = self.tickers.get_mut(i) {
            t.mark = mark;
            t.funding = funding;
            t.next_funding = next;
        }
    }

    /// Açık pozisyonu yazar; taban henüz yoksa ilk olumlu değer taban olur.
    pub fn set_open_interest(&mut self, i: usize, oi: f64) {
        if let Some(m) = self.meta.get_mut(i) {
            if m.oi_baseline.is_none() && oi > 0.0 {
                m.oi_baseline = Some(oi);
            }
            m.open_interest = Some(oi);
            m.oi_updated = now_ms();
        }
    }

    /// Long/short oranlarını yazar.
    pub fn set_long_short(&mut self, i: usize, long_ratio: f64, short_ratio: f64, ls_ratio: f64) {
        if let Some(m) = self.meta.get_mut(i) {
            m.long_ratio = Some(long_ratio);
            m.short_ratio = Some(short_ratio);
            m.ls_ratio = Some(ls_ratio);
            m.ls_updated = now_ms();
        }
    }

    /// Spot fiyatını yazar.
    pub fn set_spot_price(&mut self, i: usize, spot: f64) {
        if let Some(m) = self.meta.get_mut(i) {
            m.spot_price = Some(spot);
            m.spot_updated = now_ms();
        }
    }

    /// Aktif periyoda karşılık gelen OI geçmişi periyodu (Binance `openInterestHist` değerleri)
    #[must_use]
    pub fn oi_hist_period(&self) -> &'static str {
        match self.timeframe {
            0 | 1 => "1d",
            2 => "4h",
            3 => "1h",
            4 => "30m",
            5 => "15m",
            _ => "5m",
        }
    }

    /// Top-trader, taker ve geçmiş verilerini yazar; `None` gelen parça değişmez, boş geçmiş yok sayılır.
    pub fn set_extra_meta(
        &mut self,
        i: usize,
        top_ls: Option<(f64, f64)>,
        taker_bs: Option<(f64, f64, f64)>,
        oi_hist: Option<(&str, Vec<OiPoint>)>,
        funding_hist: Option<Vec<FundingPoint>>,
    ) {
        if let Some(m) = self.meta.get_mut(i) {
            if let Some((l, s)) = top_ls {
                m.top_long_ratio = Some(l);
                m.top_short_ratio = Some(s);
                m.extra_updated = now_ms();
            }
            if let Some((buy, sell, ratio)) = taker_bs {
                m.taker_buy_vol = Some(buy);
                m.taker_sell_vol = Some(sell);
                m.taker_buy_sell = Some(ratio);
                m.extra_updated = now_ms();
            }
            if let Some((period, hist)) = oi_hist {
                if !hist.is_empty() {
                    m.oi_hist = hist;
                    m.oi_hist_period = period.to_string();
                }
                m.hist_updated = now_ms();
            }
            if let Some(fh) = funding_hist {
                if !fh.is_empty() {
                    m.funding_hist = fh;
                }
                m.funding_hist_updated = now_ms();
            }
        }
    }

    /// OI geçmişi için son deneme zamanını işaretler (başarısızlıkta geri çekilme aralığı)
    pub fn mark_hist_attempt(&mut self, i: usize) {
        if let Some(m) = self.meta.get_mut(i) {
            m.hist_updated = now_ms();
            m.funding_hist_updated = now_ms();
        }
    }

    /// Derinlik grafiği anlık görüntısı. Seviyeler artan fiyat sıralı saklanır (Binance alışları
    /// en iyiden aşağıya verir; burada ters çevrilir).
    pub fn set_depth_chart(&mut self, mut bids: Vec<Level>, mut asks: Vec<Level>) {
        bids.sort_by(|a, b| a.price.total_cmp(&b.price));
        asks.sort_by(|a, b| a.price.total_cmp(&b.price));
        self.depth_chart = DepthSnapshot {
            bids,
            asks,
            updated: now_ms(),
        };
        self.depth_requested = false;
    }

    /// Çekilen salt-okunur hesap özetini kaydeder.
    pub fn set_live_account(&mut self, account: LiveAccount) {
        self.account_requested = false;
        self.live_account = Some(account);
    }

    /// Hesap çekme hatasını kaydeder; daha önce veri yoksa hatalı boş bir kayıt oluşturur.
    pub fn fail_live_account(&mut self, reason: String) {
        self.account_requested = false;
        match &mut self.live_account {
            Some(a) => a.error = Some(reason),
            None => {
                self.live_account = Some(LiveAccount {
                    error: Some(reason),
                    ..Default::default()
                });
            }
        }
    }

    /// Sembolün en iyi alış/satış seviyelerini akıştan günceller.
    pub fn touch_book(&mut self, i: usize, bid: Level, ask: Level) {
        if let Some(b) = self.books.get_mut(i) {
            b.touch_best(bid, ask, now_ms());
        }
    }

    /// Sembolün emir defterinin tamamını değiştirir ve sıralar.
    pub fn set_book(&mut self, i: usize, bids: Vec<Level>, asks: Vec<Level>) {
        if let Some(b) = self.books.get_mut(i) {
            b.set(bids, asks, now_ms());
        }
    }

    /// Gelen mumu ilgili seriye uygular (yeni ekler ya da son mumu günceller).
    pub fn apply_kline(&mut self, sym: usize, tf: usize, c: Candle) {
        if sym >= self.symbols.len() || tf >= TIMEFRAMES.len() {
            return;
        }
        crate::binance::apply_kline(self.series_mut(sym, tf), c, SERIES_CAP);
    }

    /// Zorla kaplama kaydını listeye ekler; büyük olanlar için bildirim gösterir.
    pub fn push_liquidation(&mut self, i: usize, liq: &Liquidation) {
        if i >= self.symbols.len() {
            return;
        }
        let q = &mut self.liquidations[i];
        q.push_front(liq.clone());
        while q.len() > LIQ_CAP {
            q.pop_back();
        }
        if liq.quote_qty >= BIG_LIQ_USDT {
            let side = if liq.sell { "LONG" } else { "SHORT" };
            let label = self.symbols[i].label.clone();
            let dec = self.symbols[i].decimals;
            self.toast(
                Severity::Info,
                format!(
                    "LİKİDASYON {label} {side} {} @ {}",
                    fmt_vol(liq.quote_qty),
                    fmt_price(liq.price, dec)
                ),
            );
        }
    }

    /// Tek bir işlemi işler: bant, fiyat özeti, 1s mumları, alarmlar ve kağıt hesap.
    pub fn push_trade(&mut self, i: usize, t: Trade) {
        if i >= self.symbols.len() {
            return;
        }
        let now = now_ms();
        {
            let tape = &mut self.tape[i];
            if tape.front().is_some_and(|f| t.id <= f.id) {
                return;
            }
            tape.push_front(t);
            if tape.len() > TAPE_CAP {
                tape.pop_back();
            }
        }
        let tk = &mut self.tickers[i];
        if tk.ready() {
            tk.tick = if t.price > tk.price {
                1
            } else if t.price < tk.price {
                -1
            } else {
                0
            };
            tk.price = t.price;
            if tk.open > 0.0 {
                tk.chg = t.price - tk.open;
                tk.chg_pct = tk.chg / tk.open * 100.0;
            }
            if t.price > tk.high {
                tk.high = t.price;
            }
            if t.price < tk.low || tk.low <= 0.0 {
                tk.low = t.price;
            }
            tk.base_vol += t.qty;
            tk.qvol += t.quote_qty;
            tk.trades += 1;
            tk.updated = now;
        }
        crate::binance::apply_trades(
            self.series_mut(i, TF_1S),
            std::slice::from_ref(&t),
            now,
            SERIES_CAP,
        );
        self.feed_price(i, t.price);
        self.check_alerts(i, t.price);
        let pair = self.symbols[i].pair.clone();
        self.process_paper(&pair, t.price);
    }

    /// REST ile çekilen işlemlerden bandda olmayanları ekler.
    pub fn merge_tape(&mut self, i: usize, trades: &[Trade]) {
        if i >= self.symbols.len() {
            return;
        }
        let tape = &mut self.tape[i];
        let newest = tape.front().map_or(0, |f| f.id);
        for t in trades.iter().rev() {
            if t.id > newest {
                tape.push_front(*t);
            }
        }
        while tape.len() > TAPE_CAP {
            tape.pop_back();
        }
    }

    /// Sembolün yüklenmiş serilerinde son mumu işlem fiyatıyla canlı günceller (1s hariç).
    pub fn feed_price(&mut self, sym: usize, price: f64) {
        let Some(pair) = self.symbols.get(sym).map(|s| s.pair.clone()) else {
            return;
        };
        let now = now_ms();
        for ((p, tf), series) in &mut self.series {
            if p != &pair || *tf == TF_1S || !series.loaded {
                continue;
            }
            crate::binance::update_last_candle(&mut series.candles, price, now, TIMEFRAMES[*tf].ms);
        }
    }
}

/// Grafik penceresini hesaplar: `(başlangıç indeksi, mum sayısı)`.
///
/// `offset` sağ kenardan uzaklaşmadır; pencere en fazla `visible` mum genişliğindedir.
///
/// # Examples
///
/// ```
/// use tui_btc::app::window;
/// assert_eq!(window(100, 40, 0), (60, 40));
/// assert_eq!(window(100, 40, 80), (0, 20));
/// assert_eq!(window(0, 40, 0), (0, 0));
/// ```
#[must_use]
pub fn window(total: usize, visible: usize, offset: usize) -> (usize, usize) {
    if total == 0 {
        return (0, 0);
    }
    let offset = offset.min(total - 1);
    let end = total - offset;
    let start = end.saturating_sub(visible.max(1));
    (start, end - start)
}

/// `idx` mumunda `period` uzunlukta basit hareketli ortalama; yeterli geçmiş yoksa `None`.
pub fn sma_at(candles: &[Candle], period: usize, idx: usize) -> Option<f64> {
    let period = period.max(1);
    if idx + 1 < period {
        return None;
    }
    let slice = &candles[idx + 1 - period..=idx];
    Some(slice.iter().map(|c| c.close).sum::<f64>() / period as f64)
}

// ---- Biçimlendirme ------------------------------------------------------------

/// Fiyatı binlik ayraçlı ve `decimals` ondalık basamakla biçimler (`"61,166.8"`).
///
/// # Examples
///
/// ```
/// use tui_btc::app::fmt_price;
/// assert_eq!(fmt_price(61166.834, 1), "61,166.8");
/// assert_eq!(fmt_price(-1234.5, 0), "-1,234");
/// ```
#[must_use]
pub fn fmt_price(v: f64, decimals: usize) -> String {
    let s = format!("{v:.decimals$}");
    let (int_part, frac) = match s.split_once('.') {
        Some((a, b)) => (a, b),
        None => (s.as_str(), ""),
    };
    let neg = int_part.starts_with('-');
    let digits = if neg { &int_part[1..] } else { int_part };
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    let mut out = String::new();
    if neg {
        out.push('-');
    }
    out.push_str(&grouped);
    if !frac.is_empty() {
        out.push('.');
        out.push_str(frac);
    }
    out
}

/// Hacmi kısa biçimde yazar (`"1.23K"`, `"4.56M"`, `"7.89B"`).
///
/// # Examples
///
/// ```
/// use tui_btc::app::fmt_vol;
/// assert_eq!(fmt_vol(1_234.0), "1.23K");
/// assert_eq!(fmt_vol(999.0), "999.00");
/// ```
#[must_use]
pub fn fmt_vol(v: f64) -> String {
    let a = v.abs();
    if a >= 1e9 {
        format!("{:.2}B", v / 1e9)
    } else if a >= 1e6 {
        format!("{:.2}M", v / 1e6)
    } else if a >= 1e3 {
        format!("{:.2}K", v / 1e3)
    } else {
        format!("{v:.2}")
    }
}

/// Miktarı büyüklüğüne göre uygun ondalıkla yazar.
#[must_use]
pub fn fmt_qty(q: f64) -> String {
    let a = q.abs();
    if a >= 1e6 {
        fmt_vol(q)
    } else if a >= 1e4 {
        fmt_price(q, 0)
    } else if a >= 100.0 {
        fmt_price(q, 1)
    } else if a >= 1.0 {
        fmt_price(q, 3)
    } else {
        format!("{q:.4}")
    }
}

/// Yüzdeyi işaretli yazar (`"+1.25%"`, `"-0.40%"`).
///
/// # Examples
///
/// ```
/// use tui_btc::app::fmt_pct;
/// assert_eq!(fmt_pct(1.25), "+1.25%");
/// assert_eq!(fmt_pct(-0.4), "-0.40%");
/// ```
#[must_use]
pub fn fmt_pct(p: f64) -> String {
    format!("{}{:.2}%", if p >= 0.0 { "+" } else { "-" }, p.abs())
}

/// Yukarı ya da aşağı üçgen (`"▲"` / `"▼"`).
pub fn arrow(up: bool) -> &'static str {
    if up { "▲" } else { "▼" }
}

/// Mum kapanışına kalan süreyi yazar (`"04:59"`, `"1:02:03"`).
///
/// # Examples
///
/// ```
/// use tui_btc::app::fmt_countdown;
/// assert_eq!(fmt_countdown(299_000, 300_000), "04:59");
/// ```
#[must_use]
pub fn fmt_countdown(ms: i64, period_ms: i64) -> String {
    if period_ms <= 1_000 {
        return format!("{:.1}s", ms.clamp(0, period_ms) as f64 / 1000.0);
    }
    let s = ms.div_euclid(1000).clamp(0, 359_999);
    let (h, rem) = (s / 3600, s % 3600);
    let (m, sec) = (rem / 60, rem % 60);
    if h > 0 {
        format!("{h}:{m:02}:{sec:02}")
    } else {
        format!("{m:02}:{sec:02}")
    }
}

/// Milisaniyeyi insan okur süreye çevirir (`"45sn"`, `"3dk"`, `"2s 5dk"`, `"1g 3s"`).
pub fn fmt_duration(ms: i64) -> String {
    let sec = (ms.abs() / 1000).max(0);
    if sec < 60 {
        format!("{sec}sn")
    } else if sec < 3600 {
        format!("{}dk", sec / 60)
    } else if sec < 86_400 {
        let h = sec / 3600;
        let m = (sec % 3600) / 60;
        if m == 0 {
            format!("{h}s")
        } else {
            format!("{h}s {m}dk")
        }
    } else {
        let d = sec / 86_400;
        let h = (sec % 86_400) / 3600;
        if h == 0 {
            format!("{d}g")
        } else {
            format!("{d}g {h}s")
        }
    }
}
