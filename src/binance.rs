//! Binance USDT-M Futures REST istemcisi ve mum/işlem yardımcıları.

use std::collections::HashMap;
use std::fmt;

use anyhow::{Context, Result, anyhow};
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::app::{
    Candle, FundingPoint, Level, Liquidation, LiveAccount, LivePosition, OiPoint, ScannerRow,
    Series, Side, SymbolInfo, Ticker,
};

/// Binance USDT-M futures REST istemcisi. API anahtarı ve secret barındırabildiğinden `Debug` çıktısı
/// alanları göstermez.
#[derive(Clone)]
pub struct Client {
    http: reqwest::blocking::Client,
}

// Anahtar/secret hiçbir günlüğe sızmasın: `Debug` çıktısı alanları göstermez.
impl fmt::Debug for Client {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Client").finish_non_exhaustive()
    }
}

/// Akıştan ya da REST'ten gelen tek bir işlem.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trade {
    /// İşlem kimliği
    pub id: u64,
    /// İşlem fiyatı
    pub price: f64,
    /// Baz varlık miktarı
    pub qty: f64,
    /// USDT tutarı
    pub quote_qty: f64,
    /// İşlem zamanı (Unix ms)
    pub ts: i64,
    /// Agresör taraf satıcı mı (alıcı emri açıklayan taraf)
    pub sell: bool,
}

/// Hata metnini kullanıcıya gösterilecek kısa bir nedene çevirir. Ham ağ hataları
/// ("error sending request for url (...): client error (Connect): tcp connect error:
/// Connection refused (os error 61)") ekrana sığmaz; asıl bilgi en sondadır.
#[must_use]
pub fn describe(text: &str) -> String {
    let low = text.to_lowercase();

    // HTTP durum kodu: "HTTP status client error (429 Too Many Requests)" ya da "HTTP error: 403 Forbidden".
    // Yalnızca metinde "http" geçiyorsa aranır; yoksa herhangi bir sayı kod sanılır.
    let digits: Vec<char> = low.chars().collect();
    if low.contains("http") {
        for i in 0..digits.len() {
            if digits[i].is_ascii_digit() && (i == 0 || !digits[i - 1].is_ascii_digit()) {
                let code: String = digits[i..(i + 3).min(digits.len())].iter().collect();
                if code.len() == 3 && !digits.get(i + 3).is_some_and(char::is_ascii_digit) {
                    let code: u16 = code.parse().unwrap_or(0);
                    return match code {
                        418 | 429 => format!("istek sınırı aşıldı (HTTP {code})"),
                        403 | 451 | 471 => {
                            format!("erişim engellendi (HTTP {code}); bölge kısıtı olabilir")
                        }
                        400..=499 => format!("borsa isteği reddetti (HTTP {code})"),
                        500..=599 => format!("borsa tarafında hata (HTTP {code})"),
                        _ => break,
                    };
                }
            }
        }
    }

    let reason = if low.contains("connection refused") || low.contains("unable to connect") {
        "bağlantı reddedildi"
    } else if low.contains("timed out") || low.contains("timeout") {
        "zaman aşımı"
    } else if low.contains("dns")
        || low.contains("lookup")
        || low.contains("resolve")
        || low.contains("name or service")
    {
        "alan adı çözümlenemedi"
    } else if low.contains("certificate") || low.contains("tls") || low.contains("ssl") {
        "sertifika/TLS hatası"
    } else if low.contains("connection reset")
        || low.contains("broken pipe")
        || low.contains("connection closed")
    {
        "bağlantı kesildi"
    } else if low.contains("network is unreachable") || low.contains("no route to host") {
        "ağa erişilemedi"
    } else {
        return truncate(text, 56);
    };
    reason.to_string()
}

fn truncate(text: &str, max: usize) -> String {
    let mut out: String = text.chars().take(max + 1).collect();
    if out.chars().count() > max {
        out = out.chars().take(max - 1).collect();
        out.push('…');
    }
    out
}

/// Hata zincirini "en dış bağlam: en iç neden" biçiminde kısaca yazar
#[must_use]
pub fn short_error(err: &anyhow::Error) -> String {
    let parts: Vec<String> = err.chain().map(std::string::ToString::to_string).collect();
    let head = parts.first().cloned().unwrap_or_default();
    let tail = parts.last().cloned().unwrap_or_default();
    if head == tail {
        describe(&head)
    } else {
        format!("{head}: {}", describe(&tail))
    }
}

fn base_url() -> String {
    std::env::var("BINANCE_FAPI_BASE").unwrap_or_else(|_| "https://fapi.binance.com".to_string())
}

fn spot_base_url() -> String {
    std::env::var("BINANCE_SPOT_BASE").unwrap_or_else(|_| "https://api.binance.com".to_string())
}

/// Salt-okunur hesap anahtarları (ikisi de doluysa). Yalnızca ortam değişkeninden okunur.
#[must_use]
pub fn api_keys() -> Option<(String, String)> {
    let key = std::env::var("TUI_BTC_API_KEY")
        .ok()
        .filter(|k| !k.trim().is_empty())?;
    let secret = std::env::var("TUI_BTC_API_SECRET")
        .ok()
        .filter(|s| !s.trim().is_empty())?;
    Some((key.trim().to_string(), secret.trim().to_string()))
}

// ---- HMAC-SHA256 (imzalı salt-okunur istekler için, bağımlılıksız uygulama) -------------------

/// SHA-256 yuvarlama sabitleri (FIPS 180-4): ilk 64 asal sayının küp kökünün kesirli kısmının
/// ilk 32 biti. Standart tablolardaki gösterim korunur; okunabilirlik için ayırıcı eklenmez.
#[allow(clippy::unreadable_literal)]
const K256: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// SHA-256 özeti (FIPS 180-4). İmzalı salt-okunur istekler için, harici bağımlılık olmadan.
///
/// # Examples
///
/// ```
/// let d = tui_btc::binance::sha256(b"abc");
/// assert!(d.starts_with(&[0xba, 0x78, 0x16, 0xbf]));
/// assert!(d.ends_with(&[0xff, 0x61, 0xf2, 0x00, 0x15, 0xad]));
/// ```
// Başlangıç vektörü standart tablolardaki gösterimiyle yazılır; ayırıcı eklenmez
#[allow(clippy::unreadable_literal)]
#[must_use]
pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for block in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, word) in block.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K256[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// HMAC-SHA256 (RFC 2104)
#[must_use]
pub fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        k[..32].copy_from_slice(&sha256(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= k[i];
        opad[i] ^= k[i];
    }
    let mut inner = ipad.to_vec();
    inner.extend_from_slice(msg);
    let inner_hash = sha256(&inner);
    let mut outer = opad.to_vec();
    outer.extend_from_slice(&inner_hash);
    sha256(&outer)
}

// Yineleyici zinciri okunaklı ve çıktı zaten yeni bir `String`; verimlilik farkı önemsiz
#[allow(clippy::format_collect)]
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// JSON değerini sayıya çevirir; borsa sayıları çoğunlukla metin olarak gönderir.
#[must_use]
pub fn num(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// `key` alanını döndürür; `null` olanları yok sayar
pub fn field<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    v.get(key).filter(|x| !x.is_null())
}

/// İşlem kaydı. WS `aggTrade` kimliği `a`, ham `trade` kimliği `t` altında gelir;
/// REST aggTrades `a` kullanır.
#[must_use]
pub fn parse_trade(t: &Value) -> Option<Trade> {
    let price = num(field(t, "p")?)?;
    let qty = num(field(t, "q")?)?;
    Some(Trade {
        id: field(t, "a").or_else(|| field(t, "t"))?.as_u64()?,
        price,
        qty,
        quote_qty: price * qty,
        ts: field(t, "T")?.as_i64()?,
        sell: field(t, "m")?.as_bool().unwrap_or(false),
    })
}

/// `[["fiyat","miktar"], ...]` biçimindeki emir defteri seviyeleri
#[must_use]
pub fn parse_levels(v: &Value) -> Option<Vec<Level>> {
    let arr = v.as_array()?;
    Some(
        arr.iter()
            .filter_map(|row| {
                let r = row.as_array()?;
                Some(Level {
                    price: num(r.first()?)?,
                    qty: num(r.get(1)?)?,
                })
            })
            .collect(),
    )
}

/// WS kline olayındaki `k` nesnesi
#[must_use]
pub fn parse_kline_obj(k: &Value) -> Option<Candle> {
    Some(Candle {
        open_time: field(k, "t")?.as_i64()?,
        open: num(field(k, "o")?)?,
        high: num(field(k, "h")?)?,
        low: num(field(k, "l")?)?,
        close: num(field(k, "c")?)?,
        volume: num(field(k, "v")?)?,
        buy_volume: field(k, "V").and_then(num).unwrap_or(0.0),
        quote_volume: field(k, "q").and_then(num).unwrap_or(0.0),
        trades: field(k, "n").and_then(Value::as_u64).unwrap_or(0),
    })
}

/// WS zorunlu likidasyon (`forceOrder`) olayı: `{ "e": "forceOrder", "o": { "s", "S", "p", "ap", "q", "T" } }`
#[must_use]
pub fn parse_force_order(v: &Value) -> Option<Liquidation> {
    let o = v.get("o").filter(|x| x.is_object()).unwrap_or(v);
    let symbol = field(o, "s")?.as_str()?.to_string();
    let price = field(o, "ap")
        .and_then(num)
        .filter(|p| *p > 0.0)
        .or_else(|| num(field(o, "p")?))?;
    let qty = num(field(o, "q")?)?;
    let sell = field(o, "S")?.as_str()? == "SELL";
    let ts = field(o, "T")
        .or_else(|| field(v, "E"))
        .and_then(Value::as_i64)
        .unwrap_or_else(crate::app::now_ms);
    Some(Liquidation {
        symbol,
        price,
        qty,
        quote_qty: price * qty,
        ts,
        sell,
    })
}

/// `"0.00010"` gibi bir `tickSize` metninden anlamlı ondalık basamak sayısını çıkarır.
#[must_use]
pub fn decimals_from_tick(tick: &str) -> usize {
    let Some((_, frac)) = tick.trim().split_once('.') else {
        return 0;
    };
    frac.trim_end_matches('0').len().min(8)
}

/// REST klines satırı: `[açılışZ, A, Y, D, K, hacim, kapanışZ, USDT hacim, işlem, takerAlışHacmi]`
fn parse_kline_row(k: &[Value]) -> Option<Candle> {
    Some(Candle {
        open_time: k.first()?.as_i64()?,
        open: num(k.get(1)?)?,
        high: num(k.get(2)?)?,
        low: num(k.get(3)?)?,
        close: num(k.get(4)?)?,
        volume: num(k.get(5)?)?,
        buy_volume: k.get(9).and_then(num).unwrap_or(0.0),
        quote_volume: k.get(7).and_then(num).unwrap_or(0.0),
        trades: k.get(8).and_then(Value::as_u64).unwrap_or(0),
    })
}

/// İmzalı istek hatası. URL ve imza asla içerilmez: yerine göre durum kodu ya da kısa açıklama.
#[derive(Debug)]
enum SignedError {
    Send,
    Status(u16),
    Decode,
}

impl std::fmt::Display for SignedError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Send => f.write_str("istek gönderilemedi"),
            Self::Status(code) => write!(f, "HTTP {code}"),
            Self::Decode => f.write_str("yanıt çözümlenemedi"),
        }
    }
}

impl std::error::Error for SignedError {}

impl Client {
    ///
    /// # Errors
    ///
    /// HTTP istemcisi oluşturulamazsa (rustls yapılandırması ya da zaman aşımı ayarı geçersizse).
    pub fn new() -> Result<Self> {
        let http = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .user_agent(format!("tui-btc/{}", crate::VERSION))
            .build()
            .context("HTTP istemcisi oluşturulamadı")?;
        Ok(Self { http })
    }

    fn get_json<T: DeserializeOwned>(&self, path: &str, params: &[(&str, String)]) -> Result<T> {
        let url = format!("{}{path}", base_url());
        let resp = self
            .http
            .get(&url)
            .query(params)
            .send()
            .context("istek gönderilemedi")?;
        let resp = resp
            .error_for_status()
            .with_context(|| format!("HTTP hatası ({path})"))?;
        resp.json::<T>().context("yanıt çözümlenemedi")
    }

    ///
    /// # Errors
    ///
    /// İstek gönderilemezse (ağ hatası ya da zaman aşımı), Binance hata kodu döndürürse ya da yanıt beklenen biçimde çözümlenemezse.
    pub fn klines(&self, pair: &str, interval: &str, limit: usize) -> Result<Vec<Candle>> {
        let raw: Vec<Vec<Value>> = self.get_json(
            "/fapi/v1/klines",
            &[
                ("symbol", pair.to_string()),
                ("interval", interval.to_string()),
                ("limit", limit.to_string()),
            ],
        )?;
        raw.iter()
            .map(|k| parse_kline_row(k).ok_or_else(|| anyhow!("kline verisi hatalı")))
            .collect()
    }

    /// Belirli bir zamandan önceki eski mumları çeker (sınırsız geçmiş kaydırma için)
    ///
    /// # Errors
    ///
    /// İstek gönderilemezse (ağ hatası ya da zaman aşımı), Binance hata kodu döndürürse ya da yanıt beklenen biçimde çözümlenemezse.
    pub fn klines_before(
        &self,
        pair: &str,
        interval: &str,
        end_time_ms: i64,
        limit: usize,
    ) -> Result<Vec<Candle>> {
        let raw: Vec<Vec<Value>> = self.get_json(
            "/fapi/v1/klines",
            &[
                ("symbol", pair.to_string()),
                ("interval", interval.to_string()),
                ("endTime", end_time_ms.to_string()),
                ("limit", limit.to_string()),
            ],
        )?;
        raw.iter()
            .map(|k| parse_kline_row(k).ok_or_else(|| anyhow!("kline verisi hatalı")))
            .collect()
    }

    ///
    /// # Errors
    ///
    /// İstek gönderilemezse (ağ hatası ya da zaman aşımı), Binance hata kodu döndürürse ya da yanıt beklenen biçimde çözümlenemezse.
    pub fn ticker24h(&self, pair: &str) -> Result<Ticker> {
        let v: Value = self.get_json("/fapi/v1/ticker/24hr", &[("symbol", pair.to_string())])?;
        let f = |k: &str| field(&v, k).and_then(num);
        Ok(Ticker {
            price: f("lastPrice").ok_or_else(|| anyhow!("lastPrice yok"))?,
            chg: f("priceChange").unwrap_or(0.0),
            chg_pct: f("priceChangePercent").unwrap_or(0.0),
            open: f("openPrice").unwrap_or(0.0),
            high: f("highPrice").unwrap_or(0.0),
            low: f("lowPrice").unwrap_or(0.0),
            base_vol: f("volume").unwrap_or(0.0),
            qvol: f("quoteVolume").unwrap_or(0.0),
            trades: v.get("count").and_then(Value::as_u64).unwrap_or(0),
            ..Default::default()
        })
    }

    ///
    /// # Errors
    ///
    /// İstek gönderilemezse (ağ hatası ya da zaman aşımı), Binance hata kodu döndürürse ya da yanıt beklenen biçimde çözümlenemezse.
    pub fn depth(&self, pair: &str, limit: usize) -> Result<(Vec<Level>, Vec<Level>)> {
        let v: Value = self.get_json(
            "/fapi/v1/depth",
            &[("symbol", pair.to_string()), ("limit", limit.to_string())],
        )?;
        let bids = parse_levels(field(&v, "bids").ok_or_else(|| anyhow!("bids yok"))?)
            .ok_or_else(|| anyhow!("bids hatalı"))?;
        let asks = parse_levels(field(&v, "asks").ok_or_else(|| anyhow!("asks yok"))?)
            .ok_or_else(|| anyhow!("asks hatalı"))?;
        Ok((bids, asks))
    }

    /// En son işlemler (eski → yeni sıralı)
    ///
    /// # Errors
    ///
    /// İstek gönderilemezse (ağ hatası ya da zaman aşımı), Binance hata kodu döndürürse ya da yanıt beklenen biçimde çözümlenemezse.
    pub fn recent_trades(&self, pair: &str, limit: usize) -> Result<Vec<Trade>> {
        let raw: Vec<Value> = self.get_json(
            "/fapi/v1/aggTrades",
            &[("symbol", pair.to_string()), ("limit", limit.to_string())],
        )?;
        Ok(raw.iter().filter_map(parse_trade).collect())
    }

    /// Verilen kimlikten sonraki işlemler
    ///
    /// # Errors
    ///
    /// İstek gönderilemezse (ağ hatası ya da zaman aşımı), Binance hata kodu döndürürse ya da yanıt beklenen biçimde çözümlenemezse.
    pub fn agg_trades_from(&self, pair: &str, from_id: u64) -> Result<Vec<Trade>> {
        let raw: Vec<Value> = self.get_json(
            "/fapi/v1/aggTrades",
            &[
                ("symbol", pair.to_string()),
                ("fromId", from_id.to_string()),
                ("limit", "1000".to_string()),
            ],
        )?;
        Ok(raw.iter().filter_map(parse_trade).collect())
    }

    /// Verilen zamandan bugüne kadarki işlemleri (en fazla ~11 sayfa) çeker.
    ///
    /// # Errors
    ///
    /// İstek gönderilemezse (ağ hatası ya da zaman aşımı), Binance hata kodu döndürürse ya da yanıt beklenen biçimde çözümlenemezse.
    pub fn agg_trades_since(&self, pair: &str, start_ms: i64) -> Result<Vec<Trade>> {
        let raw: Vec<Value> = self.get_json(
            "/fapi/v1/aggTrades",
            &[
                ("symbol", pair.to_string()),
                ("startTime", start_ms.to_string()),
                ("limit", "1000".to_string()),
            ],
        )?;
        let mut out: Vec<Trade> = raw.iter().filter_map(parse_trade).collect();
        for _ in 0..10 {
            let Some(last) = out.last() else { break };
            let raw: Vec<Value> = self.get_json(
                "/fapi/v1/aggTrades",
                &[
                    ("symbol", pair.to_string()),
                    ("fromId", (last.id + 1).to_string()),
                    ("limit", "1000".to_string()),
                ],
            )?;
            let n = raw.len();
            out.extend(raw.iter().filter_map(parse_trade));
            if n < 1000 {
                break;
            }
        }
        Ok(out)
    }

    /// Mark fiyatı, son fonlama oranı ve sonraki fonlama zamanı
    ///
    /// # Errors
    ///
    /// İstek gönderilemezse (ağ hatası ya da zaman aşımı), Binance hata kodu döndürürse ya da yanıt beklenen biçimde çözümlenemezse.
    pub fn premium_index(&self, pair: &str) -> Result<(Option<f64>, Option<f64>, Option<i64>)> {
        let v: Value = self.get_json("/fapi/v1/premiumIndex", &[("symbol", pair.to_string())])?;
        Ok((
            field(&v, "markPrice").and_then(num),
            field(&v, "lastFundingRate").and_then(num),
            v.get("nextFundingTime").and_then(Value::as_i64),
        ))
    }

    ///
    /// # Errors
    ///
    /// İstek gönderilemezse (ağ hatası ya da zaman aşımı), Binance hata kodu döndürürse ya da yanıt beklenen biçimde çözümlenemezse.
    pub fn server_time(&self) -> Result<i64> {
        let v: Value = self.get_json("/fapi/v1/time", &[])?;
        Ok(v.get("serverTime").and_then(Value::as_i64).unwrap_or(0))
    }

    /// Açık pozisyon (baz varlık cinsinden)
    ///
    /// # Errors
    ///
    /// İstek gönderilemezse (ağ hatası ya da zaman aşımı), Binance hata kodu döndürürse ya da yanıt beklenen biçimde çözümlenemezse.
    pub fn open_interest(&self, pair: &str) -> Result<f64> {
        let v: Value = self.get_json("/fapi/v1/openInterest", &[("symbol", pair.to_string())])?;
        field(&v, "openInterest")
            .and_then(num)
            .ok_or_else(|| anyhow!("openInterest yok"))
    }

    /// Global hesap Long/Short oranı: `(long_ratio, short_ratio, ls_ratio)`
    ///
    /// # Errors
    ///
    /// İstek gönderilemezse (ağ hatası ya da zaman aşımı), Binance hata kodu döndürürse ya da yanıt beklenen biçimde çözümlenemezse.
    pub fn long_short_ratio(&self, pair: &str) -> Result<(f64, f64, f64)> {
        let arr: Vec<Value> = self.get_json(
            "/futures/data/globalLongShortAccountRatio",
            &[
                ("symbol", pair.to_string()),
                ("period", "5m".to_string()),
                ("limit", "1".to_string()),
            ],
        )?;
        let row = arr.last().ok_or_else(|| anyhow!("L/S verisi boş"))?;
        let long_r = field(row, "longAccount")
            .and_then(num)
            .ok_or_else(|| anyhow!("longAccount yok"))?;
        let short_r = field(row, "shortAccount")
            .and_then(num)
            .ok_or_else(|| anyhow!("shortAccount yok"))?;
        let ratio = field(row, "longShortRatio")
            .and_then(num)
            .unwrap_or_else(|| if short_r > 0.0 { long_r / short_r } else { 1.0 });
        Ok((long_r, short_r, ratio))
    }

    /// En büyük trader hesaplarının Long/Short pozisyon oranı: `(long, short)`
    ///
    /// # Errors
    ///
    /// İstek gönderilemezse, Binance hata kodu döndürürse, yanıt boşsa ya da beklenen biçimde çözümlenemezse.
    pub fn top_trader_ratio(&self, pair: &str) -> Result<(f64, f64)> {
        let arr: Vec<Value> = self.get_json(
            "/futures/data/topLongShortPositionRatio",
            &[
                ("symbol", pair.to_string()),
                ("period", "5m".to_string()),
                ("limit", "1".to_string()),
            ],
        )?;
        let row = arr.last().ok_or_else(|| anyhow!("Top Trader verisi boş"))?;
        let long_r = field(row, "longAccount")
            .and_then(num)
            .ok_or_else(|| anyhow!("longAccount yok"))?;
        let short_r = field(row, "shortAccount")
            .and_then(num)
            .unwrap_or((1.0 - long_r).max(0.0));
        Ok((long_r, short_r))
    }

    /// Pasif tarafı maruz kalan (taker) alış/satış hacmi: `(buyVol, sellVol, buySellRatio)`
    ///
    /// # Errors
    ///
    /// İstek gönderilemezse, Binance hata kodu döndürürse, yanıt boşsa ya da beklenen biçimde çözümlenemezse.
    pub fn taker_flow(&self, pair: &str) -> Result<(f64, f64, f64)> {
        let arr: Vec<Value> = self.get_json(
            "/futures/data/takerlongshortRatio",
            &[
                ("symbol", pair.to_string()),
                ("period", "5m".to_string()),
                ("limit", "1".to_string()),
            ],
        )?;
        let row = arr.last().ok_or_else(|| anyhow!("Taker verisi boş"))?;
        let buy_vol = field(row, "buyVol")
            .and_then(num)
            .ok_or_else(|| anyhow!("buyVol yok"))?;
        let sell_vol = field(row, "sellVol")
            .and_then(num)
            .ok_or_else(|| anyhow!("sellVol yok"))?;
        let ratio = field(row, "buySellRatio")
            .and_then(num)
            .unwrap_or(if sell_vol > 0.0 {
                buy_vol / sell_vol
            } else {
                1.0
            });
        Ok((buy_vol, sell_vol, ratio))
    }

    /// Tarihsel Açık Pozisyon (OI) serisi. `period`: 5m 15m 30m 1h 2h 4h 6h 12h 1d
    ///
    /// # Errors
    ///
    /// İstek gönderilemezse, Binance hata kodu döndürürse, yanıt boşsa ya da beklenen biçimde çözümlenemezse.
    pub fn oi_history(&self, pair: &str, period: &str, limit: usize) -> Result<Vec<OiPoint>> {
        let arr: Vec<Value> = self.get_json(
            "/futures/data/openInterestHist",
            &[
                ("symbol", pair.to_string()),
                ("period", period.to_string()),
                ("limit", limit.to_string()),
            ],
        )?;
        let mut out: Vec<OiPoint> = arr
            .iter()
            .filter_map(|row| {
                Some(OiPoint {
                    ts: field(row, "timestamp").and_then(Value::as_i64)?,
                    oi: num(field(row, "sumOpenInterest")?)?,
                    oi_val: field(row, "sumOpenInterestValue")
                        .and_then(num)
                        .unwrap_or(0.0),
                })
            })
            .collect();
        out.sort_by_key(|p| p.ts);
        Ok(out)
    }

    /// Son fonlama oranları (eski → yeni)
    ///
    /// # Errors
    ///
    /// İstek gönderilemezse, Binance hata kodu döndürürse, yanıt boşsa ya da beklenen biçimde çözümlenemezse.
    pub fn funding_history(&self, pair: &str, limit: usize) -> Result<Vec<FundingPoint>> {
        let arr: Vec<Value> = self.get_json(
            "/fapi/v1/fundingRate",
            &[("symbol", pair.to_string()), ("limit", limit.to_string())],
        )?;
        let mut out: Vec<FundingPoint> = arr
            .iter()
            .filter_map(|row| {
                Some(FundingPoint {
                    ts: field(row, "fundingTime").and_then(Value::as_i64)?,
                    rate: num(field(row, "fundingRate")?)?,
                })
            })
            .collect();
        out.sort_by_key(|p| p.ts);
        Ok(out)
    }

    /// İmzalı salt-okunur GET isteği (yalnızca hesap sorgusu için kullanılır).
    /// Hata, URL'yi (ve dolayısıyla imzayı) asla taşımaz: yalnızca durum kodu ya da kısa açıklama.
    fn signed_get<T: DeserializeOwned>(
        &self,
        key: &str,
        secret: &str,
        path: &str,
        ts: i64,
    ) -> std::result::Result<T, SignedError> {
        let query = format!("timestamp={ts}&recvWindow=5000");
        let sig = hex(&hmac_sha256(secret.as_bytes(), query.as_bytes()));
        let url = format!("{}{path}?{query}&signature={sig}", base_url());
        let resp = self
            .http
            .get(&url)
            .header("X-MBX-APIKEY", key)
            .send()
            .map_err(|_| SignedError::Send)?;
        let resp = resp
            .error_for_status()
            .map_err(|e| SignedError::Status(e.status().map_or(0, |s| s.as_u16())))?;
        resp.json::<T>().map_err(|_| SignedError::Decode)
    }

    /// Salt-okunur hesap özeti: cüzdan bakiyesi, gerçekleşmemiş `PnL` ve açık vadeli pozisyonlar.
    /// Yalnızca imzalı GET uç noktalarını çağırır; hiçbir zaman emir göndermez. Anahtarlar yalnızca
    /// `TUI_BTC_API_KEY` / `TUI_BTC_API_SECRET` ortam değişkenlerinden okunur ve saklanmaz.
    ///
    /// # Errors
    ///
    /// İstek gönderilemezse ya da sunucu reddederse (`HTTP 401`: anahtar geçersiz ya da IP kısıtlı, `HTTP 403`: yetki yok, `HTTP 429`: oran sınırı). Hata metni URL ya da imza içermez.
    pub fn account_snapshot(&self, key: &str, secret: &str) -> Result<LiveAccount> {
        let ts = self.server_time().unwrap_or_else(|_| crate::app::now_ms());
        // En yeni sürümden başlanır; uç nokta yoksa (404) eski sürüme düşülür. Diğer hatalar (anahtar,
        // oran sınırı, ağ) aynen yükselir: geçici bir hatada istek sayısı ikiye katlanmaz.
        let positions: Vec<Value> =
            match self.signed_get::<Vec<Value>>(key, secret, "/fapi/v3/positionRisk", ts) {
                Err(SignedError::Status(404)) => {
                    self.signed_get(key, secret, "/fapi/v2/positionRisk", ts)?
                }
                other => other?,
            };
        let balances: Vec<Value> =
            match self.signed_get::<Vec<Value>>(key, secret, "/fapi/v3/balance", ts) {
                Err(SignedError::Status(404)) => {
                    self.signed_get(key, secret, "/fapi/v2/balance", ts)?
                }
                other => other?,
            };
        let mut wallet = 0.0;
        let mut unrl = 0.0;
        for b in &balances {
            if field(b, "asset").and_then(Value::as_str) == Some("USDT") {
                wallet += field(b, "balance").and_then(num).unwrap_or(0.0);
                unrl += field(b, "crossUnPnl").and_then(num).unwrap_or(0.0);
            }
        }
        let mut out = Vec::new();
        let mut unrealized = 0.0;
        for p in &positions {
            let amt = field(p, "positionAmt").and_then(num).unwrap_or(0.0);
            if amt.abs() <= 1e-12 {
                continue;
            }
            let pnl = field(p, "unRealizedProfit").and_then(num).unwrap_or(0.0);
            unrealized += pnl;
            out.push(LivePosition {
                symbol: field(p, "symbol")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                side: if amt > 0.0 { Side::Long } else { Side::Short },
                entry: field(p, "entryPrice").and_then(num).unwrap_or(0.0),
                qty: amt.abs(),
                leverage: field(p, "leverage").and_then(num).unwrap_or(1.0),
                mark: field(p, "markPrice").and_then(num).unwrap_or(0.0),
                pnl,
            });
        }
        // Gerçekleşmemiş PnL pozisyonların toplamından alınır; izole pozisyonlarda cüzdan
        // satırındaki `crossUnPnl` onları kapsamaz. Bakiye satırı yoksa toplam korunur.
        let unrealized_pnl = if out.is_empty() { unrl } else { unrealized };
        Ok(LiveAccount {
            wallet_balance: wallet,
            unrealized_pnl,
            positions: out,
            updated: crate::app::now_ms(),
            error: None,
        })
    }

    /// İşlem gören tüm USDT-M sürekli sözleşmelerin kataloğu
    ///
    /// # Errors
    ///
    /// İstek gönderilemezse (ağ hatası ya da zaman aşımı), Binance hata kodu döndürürse ya da yanıt beklenen biçimde çözümlenemezse.
    pub fn exchange_info(&self) -> Result<Vec<SymbolInfo>> {
        let v: Value = self.get_json("/fapi/v1/exchangeInfo", &[])?;
        let syms = v
            .get("symbols")
            .and_then(Value::as_array)
            .ok_or_else(|| anyhow!("symbols yok"))?;
        let mut out = Vec::new();
        for s in syms {
            let status = field(s, "status").and_then(Value::as_str).unwrap_or("");
            let quote = field(s, "quoteAsset").and_then(Value::as_str).unwrap_or("");
            let kind = field(s, "contractType")
                .and_then(Value::as_str)
                .unwrap_or("");
            if status != "TRADING" || quote != "USDT" || kind != "PERPETUAL" {
                continue;
            }
            let Some(pair) = field(s, "symbol").and_then(Value::as_str) else {
                continue;
            };
            let label = field(s, "baseAsset")
                .and_then(Value::as_str)
                .unwrap_or_else(|| pair.strip_suffix("USDT").unwrap_or(pair));
            let tick_dec = s
                .get("filters")
                .and_then(Value::as_array)
                .and_then(|fs| {
                    fs.iter().find(|f| {
                        field(f, "filterType").and_then(Value::as_str) == Some("PRICE_FILTER")
                    })
                })
                .and_then(|f| field(f, "tickSize").and_then(Value::as_str))
                .map(decimals_from_tick);
            let decimals = tick_dec
                .or_else(|| {
                    s.get("pricePrecision")
                        .and_then(Value::as_u64)
                        .map(|d| d as usize)
                })
                .unwrap_or(2);
            out.push(SymbolInfo::new(pair, label, decimals));
        }
        Ok(out)
    }

    /// Spot piyasa fiyatı (Futures - Spot makası / Basis hesabı için)
    ///
    /// # Errors
    ///
    /// İstek gönderilemezse (ağ hatası ya da zaman aşımı), Binance hata kodu döndürürse ya da yanıt beklenen biçimde çözümlenemezse.
    pub fn spot_price(&self, pair: &str) -> Result<f64> {
        let url = format!("{}/api/v3/ticker/price", spot_base_url());
        let resp = self
            .http
            .get(&url)
            .query(&[("symbol", pair)])
            .send()
            .context("spot fiyat alınamadı")?
            .error_for_status()
            .context("spot HTTP hatası")?;
        let v: Value = resp.json().context("spot yanıtı çözümlenemedi")?;
        field(&v, "price")
            .and_then(num)
            .ok_or_else(|| anyhow!("spot price yok"))
    }

    /// Bybit USDT perpetual fiyat ve fonlama oranı (public REST)
    ///
    /// # Errors
    ///
    /// İstek gönderilemezse, borsa hata kodu döndürürse ya da yanıt beklenen biçimde değilse. Çağıran taraf bu hataları yok sayar; eksik borsa tabloda `…` olarak görünür.
    pub fn bybit_quote(&self, pair: &str) -> Result<(f64, Option<f64>)> {
        let v: Value = self
            .http
            .get("https://api.bybit.com/v5/market/tickers")
            .query(&[("category", "linear"), ("symbol", pair)])
            .send()
            .context("Bybit isteği başarısız")?
            .error_for_status()
            .context("Bybit HTTP hatası")?
            .json()
            .context("Bybit JSON hatası")?;
        let item = v
            .get("result")
            .and_then(|r| r.get("list"))
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .ok_or_else(|| anyhow!("Bybit sembol bulunamadı"))?;
        let price = field(item, "lastPrice")
            .and_then(num)
            .ok_or_else(|| anyhow!("Bybit fiyat yok"))?;
        let funding = field(item, "fundingRate").and_then(num);
        Ok((price, funding))
    }

    /// OKX USDT-SWAP fiyat ve fonlama oranı (public REST)
    ///
    /// # Errors
    ///
    /// İstek gönderilemezse, borsa hata kodu döndürürse ya da yanıt beklenen biçimde değilse. Çağıran taraf bu hataları yok sayar; eksik borsa tabloda `…` olarak görünür.
    pub fn okx_quote(&self, pair: &str) -> Result<(f64, Option<f64>)> {
        let base = pair.strip_suffix("USDT").unwrap_or(pair);
        let inst = format!("{base}-USDT-SWAP");
        let v: Value = self
            .http
            .get("https://www.okx.com/api/v5/market/ticker")
            .query(&[("instId", inst.as_str())])
            .send()
            .context("OKX isteği başarısız")?
            .error_for_status()
            .context("OKX HTTP hatası")?
            .json()
            .context("OKX JSON hatası")?;
        let item = v
            .get("data")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .ok_or_else(|| anyhow!("OKX sembol bulunamadı"))?;
        let price = field(item, "last")
            .and_then(num)
            .ok_or_else(|| anyhow!("OKX fiyat yok"))?;
        let funding = self
            .http
            .get("https://www.okx.com/api/v5/public/funding-rate")
            .query(&[("instId", inst.as_str())])
            .send()
            .ok()
            .and_then(|r| r.json::<Value>().ok())
            .and_then(|fv| {
                fv.get("data")
                    .and_then(Value::as_array)
                    .and_then(|a| a.first())
                    .and_then(|x| field(x, "fundingRate"))
                    .and_then(num)
            });
        Ok((price, funding))
    }

    /// Piyasa tarayıcısı için tüm USDT-M sözleşmelerin 24s özetini ve fonlama oranlarını tek turda çeker
    ///
    /// # Errors
    ///
    /// İstek gönderilemezse (ağ hatası ya da zaman aşımı), Binance hata kodu döndürürse ya da yanıt beklenen biçimde çözümlenemezse.
    pub fn scanner_snapshot(&self, catalog: &[SymbolInfo]) -> Result<Vec<ScannerRow>> {
        let tickers: Vec<Value> = self.get_json("/fapi/v1/ticker/24hr", &[])?;
        let mut funding_map: HashMap<String, f64> = HashMap::new();
        if let Ok(prems) = self.get_json::<Vec<Value>>("/fapi/v1/premiumIndex", &[]) {
            for p in prems {
                if let (Some(sym), Some(fr)) = (
                    field(&p, "symbol").and_then(Value::as_str),
                    field(&p, "lastFundingRate").and_then(num),
                ) {
                    funding_map.insert(sym.to_string(), fr);
                }
            }
        }
        let cat_map: HashMap<&str, &SymbolInfo> =
            catalog.iter().map(|s| (s.pair.as_str(), s)).collect();
        let mut out = Vec::new();
        for v in tickers {
            let Some(pair) = field(&v, "symbol").and_then(Value::as_str) else {
                continue;
            };
            if !pair.ends_with("USDT") {
                continue;
            }
            if !cat_map.is_empty() && !cat_map.contains_key(pair) && catalog.len() > 50 {
                continue;
            }
            let Some(price) = field(&v, "lastPrice").and_then(num).filter(|p| *p > 0.0) else {
                continue;
            };
            let chg_pct = field(&v, "priceChangePercent").and_then(num).unwrap_or(0.0);
            let qvol = field(&v, "quoteVolume").and_then(num).unwrap_or(0.0);
            let (label, decimals) = cat_map.get(pair).map_or_else(
                || {
                    (
                        pair.strip_suffix("USDT").unwrap_or(pair).to_string(),
                        if price < 1.0 {
                            5
                        } else if price < 100.0 {
                            3
                        } else {
                            2
                        },
                    )
                },
                |s| (s.label.clone(), s.decimals),
            );
            out.push(ScannerRow {
                pair: pair.to_string(),
                label,
                price,
                chg_pct,
                qvol,
                funding: funding_map.get(pair).copied(),
                decimals,
            });
        }
        Ok(out)
    }
}

// ---- Seri güncelleme ------------------------------------------------------------

/// WS kline mesajını seriyeye uygular: geçerli mumu günceller, yeni periyot açıldıysa mum ekler.
/// Seridekinden eski mesajlar yok sayılır.
pub fn apply_kline(s: &mut Series, c: Candle, cap: usize) {
    match s.candles.last_mut() {
        Some(last) if last.open_time == c.open_time => *last = c,
        Some(last) if c.open_time > last.open_time => s.push(c, cap),
        // Dolu serideki gecikmiş meslar yok sayılır; boş seri ilk mumu alır
        Some(_) => {}
        None => s.push(c, cap),
    }
}

/// Mum serisini tek bir fiyat tikiyle ilerletir. Periyot dolduysa yeni mum açar ve `true` döner.
pub fn update_last_candle(
    candles: &mut Vec<Candle>,
    price: f64,
    now: i64,
    interval_ms: i64,
) -> bool {
    if interval_ms <= 0 {
        return false;
    }
    let boundary = now.div_euclid(interval_ms) * interval_ms;
    // Son mumun değerleri kopyalanır; böylece aşağıda seri yeniden ödünç alınabilir
    let Some((last_open, last_close)) = candles.last().map(|c| (c.open_time, c.close)) else {
        return false;
    };
    match boundary.cmp(&last_open) {
        // Periyot sürüyor: son mum yeni fiyatla güncellenir
        std::cmp::Ordering::Equal => {
            if let Some(c) = candles.last_mut() {
                c.close = price;
                c.high = c.high.max(price);
                c.low = c.low.min(price);
            }
            false
        }
        // Periyot doldu: yeni mum önceki kapanışla açılır
        std::cmp::Ordering::Greater => {
            candles.push(Candle {
                open_time: boundary,
                open: last_close,
                high: last_close.max(price),
                low: last_close.min(price),
                close: price,
                ..Default::default()
            });
            true
        }
        // Geçmiş tik: yok sayılır
        std::cmp::Ordering::Less => false,
    }
}

/// İşlem akışını 1 saniyelik mumlara dönüştürür. Aynı kimlikli işlemler tekilleştirilir,
/// işlemsiz saniyeler düz mumla doldurulur ve seri `now` saniyesine kadar tamamlanır.
pub fn apply_trades(s: &mut Series, trades: &[Trade], now: i64, cap: usize) {
    for t in trades {
        if s.last_id.is_some_and(|id| t.id <= id) {
            continue;
        }
        s.last_id = Some(s.last_id.map_or(t.id, |id| id.max(t.id)));
        let sec = t.ts.div_euclid(1000) * 1000;

        // Aradaki işlemsiz saniyeleri düz mumla doldur; boşluk seriden uzunsa yeniden başla
        if let Some(last) = s.candles.last().copied() {
            let steps = (sec - last.open_time).div_euclid(1000) - 1;
            if steps > 0 {
                if steps as usize >= cap {
                    s.candles.clear();
                } else {
                    for k in 1..=steps {
                        s.push(
                            crate::app::candle_at(last.open_time + k * 1000, last.close),
                            cap,
                        );
                    }
                }
            }
        }
        if let Some(last) = s.candles.last_mut()
            && last.open_time == sec
        {
            last.close = t.price;
            if t.price > last.high {
                last.high = t.price;
            }
            if t.price < last.low {
                last.low = t.price;
            }
            last.volume += t.qty;
            if !t.sell {
                last.buy_volume += t.qty;
            }
            last.quote_volume += t.quote_qty;
            last.trades += 1;
            continue;
        }
        if s.candles.last().is_none_or(|l| l.open_time < sec) {
            s.push(
                Candle {
                    open_time: sec,
                    open: t.price,
                    high: t.price,
                    low: t.price,
                    close: t.price,
                    volume: t.qty,
                    buy_volume: if t.sell { 0.0 } else { t.qty },
                    quote_volume: t.quote_qty,
                    trades: 1,
                },
                cap,
            );
        }
    }
    s.fill_to(now, cap);
    while s.candles.len() > cap {
        s.candles.remove(0);
    }
}

// Genel API'yi sınayan testler `tests/binance.rs` içinde; burada yalnız özel (`SignedError`,
// `parse_kline_row`) dahili parçaların birim testleri var.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rest_kline_row_parses() {
        // REST satırı (gerçek yanıttan)
        let row: Vec<Value> = serde_json::from_str(
            r#"[1795466100000,"61166.80","61166.80","61140.10","61149.90","20.543",1795466159999,"1256321.23060",755,"1.978","120955.80150","0"]"#,
        )
        .unwrap();
        let c = parse_kline_row(&row).unwrap();
        assert_eq!(
            (c.open, c.close, c.volume, c.quote_volume, c.trades),
            (61166.8, 61149.9, 20.543, 1_256_321.230_6, 755)
        );
    }

    #[test]
    fn signed_error_never_carries_url_or_secret() {
        // Hata türü yalnızca durum kodunu/kestirme açıklamayı tutabildiği için sızdırabilecek hiçbir
        // alanı yok; görünen metin de bunu yansıtır
        assert_eq!(SignedError::Status(401).to_string(), "HTTP 401");
        assert_eq!(SignedError::Send.to_string(), "istek gönderilemedi");
        assert_eq!(format!("{:?}", SignedError::Status(401)), "Status(401)");
    }
}
