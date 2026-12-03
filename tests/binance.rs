//! `binance` modülünün genel API'si üzerinden davranışını sınayan entegrasyon testleri.

use tui_btc::app::{Candle, Level, Series, now_ms};
use tui_btc::binance::*;

fn candle(t: i64, px: f64) -> Candle {
    Candle {
        open_time: t,
        open: px,
        high: px,
        low: px,
        close: px,
        ..Default::default()
    }
}

fn trade(id: u64, ts: i64, px: f64) -> Trade {
    Trade {
        id,
        price: px,
        qty: 1.0,
        quote_qty: px,
        ts,
        sell: false,
    }
}

/// Baytları on altılık metne çevirir (test beklentilerini okunur kılar)
fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

#[test]
fn sha256_and_hmac_match_official_vectors() {
    // FIPS 180-4 örnekleri
    let h = hex(&sha256(b"abc"));
    assert_eq!(
        h,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        hex(&sha256(b"")),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    // 1.000.000 adet 'a' (iki bloğu aşan girdi)
    let long = vec![b'a'; 1_000_000];
    assert_eq!(
        hex(&sha256(&long)),
        "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
    );

    // RFC 4231 test durumu 1
    let mac = hmac_sha256(&[0x0b; 20], b"Hi There");
    assert_eq!(
        hex(&mac),
        "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
    );
    // RFC 4231 test durumu 2 (kısa anahtar + anahtar uzunluğundan büyük mesaj)
    let mac = hmac_sha256(b"Jefe", b"what do ya want for nothing?");
    assert_eq!(
        hex(&mac),
        "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
    );
    // Anahtar 64 bayttan uzunsa önce SHA-256 ile kısaltılır
    let long_key = [0xaa; 131];
    let mac = hmac_sha256(
        &long_key,
        b"Test Using Larger Than Block-Size Key - Hash Key First",
    );
    assert_eq!(
        hex(&mac),
        "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
    );
}

/// Gerçek Binance API'sine karşı ayrıştırıcıları çalıştırır (ağ gerekir):
/// `cargo test --test binance live_ -- --ignored`
#[test]
#[ignore = "ağ bağlantısı gerekir"]
fn live_public_endpoints_parse() {
    let c = Client::new().expect("istemci");
    let (long, short) = c
        .top_trader_ratio("BTCUSDT")
        .expect("topLongShortPositionRatio");
    assert!(
        (0.0..=1.0).contains(&long) && (0.0..=1.0).contains(&short),
        "{long} {short}"
    );
    let (buy, sell, ratio) = c.taker_flow("BTCUSDT").expect("takerlongshortRatio");
    assert!(
        buy > 0.0 && sell > 0.0 && ratio > 0.0,
        "{buy} {sell} {ratio}"
    );
    let oi = c.oi_history("BTCUSDT", "5m", 30).expect("openInterestHist");
    assert_eq!(oi.len(), 30);
    assert!(oi.iter().all(|p| p.oi > 0.0 && p.ts > 1_600_000_000_000));
    assert!(
        oi.windows(2).all(|w| w[0].ts < w[1].ts),
        "artan zaman sıralı olmalı"
    );
    let funding = c.funding_history("BTCUSDT", 30).expect("fundingRate");
    assert_eq!(funding.len(), 30);
    assert!(
        funding.iter().all(|p| p.rate.abs() < 0.05),
        "oran yüzde birkaçı geçmemeli"
    );
    let (bids, asks) = c.depth("BTCUSDT", 500).expect("depth");
    assert_eq!(bids.len(), 500);
    assert_eq!(asks.len(), 500);
    // Binance alışları en iyiden aşağıya, satışları en iyiden yukarıya verir
    assert!(
        bids.windows(2).all(|w| w[0].price >= w[1].price),
        "alış azalan sıralı olmalı"
    );
    assert!(
        asks.windows(2).all(|w| w[0].price <= w[1].price),
        "satış artan sıralı"
    );
    assert!(bids[0].price < asks[0].price, "spread pozitif olmalı");
}

/// Geçersiz anahtarla imzalı istek: sunucu reddeder ve hata metni URL/imza/anahtar taşımaz.
#[test]
#[ignore = "ağ bağlantısı gerekir"]
fn live_signed_request_rejects_bad_key_without_leaking() {
    let c = Client::new().expect("istemci");
    let err = c
        .account_snapshot("gecersiz-anahtar", "gecersiz-sir")
        .expect_err("geçersiz anahtar reddedilmeli");
    let text = err.to_string();
    assert!(
        ["HTTP 400", "HTTP 401", "HTTP 403"]
            .iter()
            .any(|s| text.contains(*s)),
        "{text}"
    );
    for leak in ["gecersiz", "signature", "/fapi/", "X-MBX", "timestamp"] {
        assert!(!text.contains(leak), "hata metni sızdırıyor: {text}");
    }
}

#[test]
fn rolls_new_candle_on_boundary() {
    let mut c = vec![candle(60_000, 100.0)];
    assert!(!update_last_candle(&mut c, 110.0, 119_999, 60_000));
    assert_eq!(c.len(), 1);
    assert_eq!(c[0].close, 110.0);
    assert_eq!(c[0].high, 110.0);

    assert!(update_last_candle(&mut c, 105.0, 120_500, 60_000));
    assert_eq!(c.len(), 2);
    assert_eq!(c[1].open, 110.0);
    assert_eq!(c[1].close, 105.0);
    assert_eq!(c[1].open_time, 120_000);
}

#[test]
fn trades_fill_gaps_and_dedupe() {
    let mut s = Series::default();
    apply_trades(
        &mut s,
        &[trade(1, 1000, 50.0), trade(2, 3500, 51.0)],
        3500,
        100,
    );
    assert_eq!(s.candles.len(), 3); // 1. sn, 2. sn (boş), 3. sn
    assert_eq!(s.candles[0].close, 50.0);
    assert_eq!(s.candles[1].close, 50.0);
    assert_eq!(s.candles[2].close, 51.0);
    assert_eq!(s.last_id, Some(2));

    // Aynı işlem tekrar gelirse yok sayılmalı
    apply_trades(&mut s, &[trade(2, 3600, 99.0)], 3600, 100);
    assert_eq!(s.last_id, Some(2));
    assert_eq!(s.candles.last().unwrap().close, 51.0);
}

#[test]
fn trades_respect_cap_and_keep_newest() {
    let mut s = Series::default();
    let trades: Vec<Trade> = (0..50i64)
        .map(|i| trade(i as u64 + 1, i * 3000, 10.0 + i as f64))
        .collect();
    apply_trades(&mut s, &trades, 147_500, 10);
    assert_eq!(s.candles.len(), 10);
    assert_eq!(
        s.candles.last().unwrap().close,
        59.0,
        "en yeni işlem seride kalmalı"
    );
    // Kalan pencere kesintisiz: son 10 saniye
    assert_eq!(s.candles[0].open_time, 138_000);
    assert!(
        s.candles
            .windows(2)
            .all(|w| w[1].open_time - w[0].open_time == 1000)
    );
}

#[test]
fn trades_restart_after_huge_gap() {
    let mut s = Series::default();
    // Kısa boşluk: aradaki saniyeler düz mumla doluyor
    apply_trades(
        &mut s,
        &[trade(1, 1000, 5.0), trade(2, 4000, 9.0)],
        4500,
        300,
    );
    assert_eq!(s.candles.len(), 4);
    assert_eq!((s.candles[2].open_time, s.candles[2].close), (3000, 5.0));

    // Seriden daha uzun boşluk: eski mumlar atılır, geçerli saniyeden devam edilir
    let mut s = Series::default();
    apply_trades(
        &mut s,
        &[trade(1, 1000, 5.0), trade(2, 3_604_000, 9.0)],
        3_604_500,
        300,
    );
    assert_eq!(s.candles.len(), 1);
    assert_eq!(
        (s.candles[0].open_time, s.candles[0].close),
        (3_604_000, 9.0)
    );
    assert_eq!(s.last_id, Some(2));
}

#[test]
fn trades_pad_until_now() {
    let mut s = Series::default();
    apply_trades(&mut s, &[trade(1, 5000, 7.0)], 12_400, 100);
    assert_eq!(s.candles.len(), 8); // 5..12. saniyeler
    assert!(
        s.candles
            .iter()
            .skip(1)
            .all(|c| (c.open - 7.0).abs() < 1e-9 && c.volume.abs() < 1e-12)
    );
}

#[test]
fn errors_become_short_reasons() {
    use std::io::{Error, ErrorKind};
    let refused = anyhow::Error::new(Error::new(
        ErrorKind::ConnectionRefused,
        "Connection refused (os error 61)",
    ))
    .context("istek gönderilemedi");
    assert_eq!(
        short_error(&refused),
        "istek gönderilemedi: bağlantı reddedildi"
    );

    let timeout = anyhow::Error::new(Error::new(ErrorKind::TimedOut, "operation timed out"))
        .context("istek gönderilemedi");
    assert_eq!(short_error(&timeout), "istek gönderilemedi: zaman aşımı");

    // Tek düzeyli hata: neden doğrudan yazılır
    let plain = anyhow::anyhow!("yanıt çözümlenemedi");
    assert_eq!(short_error(&plain), "yanıt çözümlenemedi");

    for (text, want) in [
        (
            "error sending request for url (https://fapi.binance.com/x): client error (Connect): dns error",
            "alan adı çözümlenemedi",
        ),
        (
            "HTTP status client error (429 Too Many Requests) for url (x)",
            "istek sınırı aşıldı (HTTP 429)",
        ),
        (
            "HTTP error: 451 Forbidden",
            "erişim engellendi (HTTP 451); bölge kısıtı olabilir",
        ),
        (
            "HTTP status server error (503 Service Unavailable)",
            "borsa tarafında hata (HTTP 503)",
        ),
        (
            "HTTP status client error (400 Bad Request)",
            "borsa isteği reddetti (HTTP 400)",
        ),
        (
            "TLS error: invalid peer certificate",
            "sertifika/TLS hatası",
        ),
        ("IO error: Connection reset by peer", "bağlantı kesildi"),
    ] {
        assert_eq!(describe(text), want, "{text}");
    }
    // Tanınmayan uzun metin kırpılır
    let long = "x".repeat(80);
    let d = describe(&long);
    assert_eq!(d.chars().count(), 56);
    assert!(d.ends_with('…'));
    // "http" geçmeyen metinde sayılar durum kodu sanılmaz
    assert_eq!(
        describe("istek 503 ms sürdü (1234)"),
        "istek 503 ms sürdü (1234)"
    );
}

#[test]
fn raw_trade_uses_its_own_id_field() {
    let t = r#"{"e":"trade","E":1,"T":1795466199500,"s":"BTCUSDT","t":987654,"p":"61166.8","q":"0.050","x":"MARKET","m":false}"#;
    let t: Trade = parse_trade(&serde_json::from_str(t).unwrap()).unwrap();
    assert_eq!((t.id, t.ts, t.sell), (987_654, 1_795_466_199_500, false));
    assert!((t.quote_qty - 61166.8 * 0.05).abs() < 1e-9);
}

#[test]
fn kline_fills_an_empty_series() {
    // Geçmiş yüklenmeden önce gelen canlı mum kaybolmamalı
    let mut s = Series::default();
    apply_kline(&mut s, candle(5000, 10.0), 100);
    assert_eq!(s.candles, vec![candle(5000, 10.0)]);
    apply_kline(&mut s, candle(6000, 11.0), 100);
    apply_kline(&mut s, candle(5000, 99.0), 100); // gecikmiş
    assert_eq!(s.candles.len(), 2);
    assert_eq!(s.candles[0].close, 10.0);
    assert_eq!(s.candles[1].close, 11.0);
}

#[test]
fn kline_updates_appends_and_ignores_stale() {
    let mut s = Series::default();
    s.candles.push(candle(1000, 10.0));
    apply_kline(
        &mut s,
        Candle {
            open_time: 1000,
            open: 9.0,
            high: 12.0,
            low: 8.0,
            close: 11.0,
            volume: 3.0,
            ..Default::default()
        },
        100,
    );
    assert_eq!(
        (s.candles.len(), s.candles[0].close, s.candles[0].volume),
        (1, 11.0, 3.0)
    );

    apply_kline(&mut s, candle(500, 99.0), 100); // gecikmiş mesaj
    assert_eq!(s.candles.len(), 1);

    apply_kline(&mut s, candle(2000, 11.5), 2);
    apply_kline(&mut s, candle(3000, 11.8), 2);
    assert_eq!(s.candles.len(), 2);
    assert_eq!(s.candles[0].open_time, 2000);
}

#[test]
fn parses_stream_records() {
    let t = r#"{"e":"aggTrade","E":1,"s":"BTCUSDT","a":12,"p":"61166.8","q":"0.050","T":1795466100123,"m":true}"#;
    let t: Trade = parse_trade(&serde_json::from_str(t).unwrap()).unwrap();
    assert_eq!(
        (t.id, t.price, t.qty, t.ts, t.sell),
        (12, 61166.8, 0.05, 1_795_466_100_123, true)
    );

    let k = r#"{"t":1795466100000,"T":1795466159999,"o":"61166.80","c":"61149.90","h":"61166.80","l":"61140.10","v":"20.543","q":"1256321.23060","n":755}"#;
    let c = parse_kline_obj(&serde_json::from_str(k).unwrap()).unwrap();
    assert_eq!(
        (c.open_time, c.open, c.close, c.low, c.trades),
        (1_795_466_100_000, 61166.8, 61149.9, 61140.1, 755)
    );

    let lv = parse_levels(&serde_json::json!([
        ["61153.40", "0.154"],
        ["61153.30", "0.001"]
    ]))
    .unwrap();
    assert_eq!(
        lv,
        vec![
            Level {
                price: 61153.40,
                qty: 0.154
            },
            Level {
                price: 61153.30,
                qty: 0.001
            }
        ]
    );

    assert!(now_ms() > 1_700_000_000_000);
}

#[test]
fn tick_size_and_force_order_parse() {
    assert_eq!(decimals_from_tick("0.10"), 1);
    assert_eq!(decimals_from_tick("0.000010"), 5);
    assert_eq!(decimals_from_tick("0.0100"), 2);
    assert_eq!(decimals_from_tick("1"), 0);

    let fo = r#"{"e":"forceOrder","E":1795466200000,"o":{"s":"BTCUSDT","S":"SELL","p":"61000.5","ap":"60995.0","q":"1.25","T":1795466200100}}"#;
    let liq = parse_force_order(&serde_json::from_str(fo).unwrap()).unwrap();
    assert_eq!(liq.symbol, "BTCUSDT");
    assert!(liq.sell);
    assert!((liq.price - 60995.0).abs() < 1e-6);
    assert!((liq.quote_qty - 60995.0 * 1.25).abs() < 1e-6);
}
