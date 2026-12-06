//! Integration tests exercising the behavior through the public API of the `binance` module.

use chartui::app::{Candle, Level, Series, now_ms};
use chartui::binance::*;

mod common;

use common::candle;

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

/// Converts bytes to hexadecimal text (keeps the test expectations readable)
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
    // FIPS 180-4 examples
    let h = hex(&sha256(b"abc"));
    assert_eq!(
        h,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        hex(&sha256(b"")),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    // 1,000,000 'a' characters (input longer than two blocks)
    let long = vec![b'a'; 1_000_000];
    assert_eq!(
        hex(&sha256(&long)),
        "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
    );

    // RFC 4231 test case 1
    let mac = hmac_sha256(&[0x0b; 20], b"Hi There");
    assert_eq!(
        hex(&mac),
        "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
    );
    // RFC 4231 test case 2 (short key + message longer than the key)
    let mac = hmac_sha256(b"Jefe", b"what do ya want for nothing?");
    assert_eq!(
        hex(&mac),
        "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
    );
    // If the key is longer than 64 bytes it is shortened with SHA-256 first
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

/// Runs the parsers against the real Binance API (needs a network):
/// `cargo test --test binance live_ -- --ignored`
#[test]
#[ignore = "needs a network connection"]
fn live_public_endpoints_parse() {
    let c = Client::new().expect("client");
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
        "time must be ascending"
    );
    let funding = c.funding_history("BTCUSDT", 30).expect("fundingRate");
    assert_eq!(funding.len(), 30);
    assert!(
        funding.iter().all(|p| p.rate.abs() < 0.05),
        "the ratio should not exceed a few percent"
    );
    let (bids, asks) = c.depth("BTCUSDT", 500).expect("depth");
    assert_eq!(bids.len(), 500);
    assert_eq!(asks.len(), 500);
    // Binance returns bids best-first downward and asks best-first upward
    assert!(
        bids.windows(2).all(|w| w[0].price >= w[1].price),
        "bids must be in descending order"
    );
    assert!(
        asks.windows(2).all(|w| w[0].price <= w[1].price),
        "asks in ascending order"
    );
    assert!(bids[0].price < asks[0].price, "the spread must be positive");
}

/// Signed request with an invalid key: the server rejects it and the error text carries no
/// URL/signature/key.
#[test]
#[ignore = "needs a network connection"]
fn live_signed_request_rejects_bad_key_without_leaking() {
    let c = Client::new().expect("client");
    let err = c
        .account_snapshot("invalid-key", "invalid-secret")
        .expect_err("an invalid key must be rejected");
    let text = err.to_string();
    assert!(
        ["HTTP 400", "HTTP 401", "HTTP 403"]
            .iter()
            .any(|s| text.contains(*s)),
        "{text}"
    );
    for leak in ["invalid", "signature", "/fapi/", "X-MBX", "timestamp"] {
        assert!(!text.contains(leak), "the error text leaks: {text}");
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
    assert_eq!(s.candles.len(), 3); // 1st, 2nd (empty), 3rd second
    assert_eq!(s.candles[0].close, 50.0);
    assert_eq!(s.candles[1].close, 50.0);
    assert_eq!(s.candles[2].close, 51.0);
    assert_eq!(s.last_id, Some(2));

    // The same trade arriving again must be ignored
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
        "the newest trade must stay in the series"
    );
    // The kept window is contiguous: the last 10 seconds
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
    // Short gap: the seconds in between are filled with flat candles
    apply_trades(
        &mut s,
        &[trade(1, 1000, 5.0), trade(2, 4000, 9.0)],
        4500,
        300,
    );
    assert_eq!(s.candles.len(), 4);
    assert_eq!((s.candles[2].open_time, s.candles[2].close), (3000, 5.0));

    // A gap longer than the series: the old candles are dropped and the current second continues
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
    assert_eq!(s.candles.len(), 8); // seconds 5..12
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
    .context("request could not be sent");
    assert_eq!(
        short_error(&refused),
        "request could not be sent: connection refused"
    );

    let timeout = anyhow::Error::new(Error::new(ErrorKind::TimedOut, "operation timed out"))
        .context("request could not be sent");
    assert_eq!(
        short_error(&timeout),
        "request could not be sent: timed out"
    );

    // Single-level error: the cause is written directly
    let plain = anyhow::anyhow!("could not decode response");
    assert_eq!(short_error(&plain), "could not decode response");

    for (text, want) in [
        (
            "error sending request for url (https://fapi.binance.com/x): client error (Connect): dns error",
            "could not resolve hostname",
        ),
        (
            "HTTP status client error (429 Too Many Requests) for url (x)",
            "rate limit exceeded (HTTP 429)",
        ),
        (
            "HTTP error: 451 Forbidden",
            "access denied (HTTP 451); possible region restriction",
        ),
        (
            "HTTP status server error (503 Service Unavailable)",
            "exchange-side error (HTTP 503)",
        ),
        (
            "HTTP status client error (400 Bad Request)",
            "exchange rejected the request (HTTP 400)",
        ),
        (
            "TLS error: invalid peer certificate",
            "certificate/TLS error",
        ),
        ("IO error: Connection reset by peer", "connection lost"),
    ] {
        assert_eq!(describe(text), want, "{text}");
    }
    // An unrecognized long text is truncated
    let long = "x".repeat(80);
    let d = describe(&long);
    assert_eq!(d.chars().count(), 56);
    assert!(d.ends_with('…'));
    // In text without "http", numbers are not mistaken for a status code
    assert_eq!(
        describe("request took 503 ms (1234)"),
        "request took 503 ms (1234)"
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
    // A live candle arriving before the history is loaded must not be lost
    let mut s = Series::default();
    apply_kline(&mut s, candle(5000, 10.0), 100);
    assert_eq!(s.candles, vec![candle(5000, 10.0)]);
    apply_kline(&mut s, candle(6000, 11.0), 100);
    apply_kline(&mut s, candle(5000, 99.0), 100); // delayed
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

    apply_kline(&mut s, candle(500, 99.0), 100); // stale message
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

// ---- Date range fetching ------------------------------------------------------------------------

const H: i64 = 3_600_000;
const BASE: i64 = 1_700_000_000_000;

/// Fake kline endpoint: returns the newest 4 candles up to `end` and counts the requests
/// (candle `i` opens at `BASE + i·H`)
fn page_fetch(calls: &mut u32) -> impl FnMut(i64) -> anyhow::Result<Vec<Candle>> + '_ {
    move |end| {
        *calls += 1;
        let top = (end - BASE).div_euclid(H);
        Ok((top - 3..=top).map(|i| candle(BASE + i * H, 1.0)).collect())
    }
}

#[test]
fn collect_range_pages_backwards_until_the_start() {
    let mut calls = 0;
    let mut fetch = page_fetch(&mut calls);
    // Candles numbered 0..=9 are collected in three pages; those opened before the start are
    // dropped
    let out = collect_range(&mut fetch, BASE, BASE + 9 * H, H, 3_000).expect("range");
    let times: Vec<i64> = out.iter().map(|c| c.open_time).collect();
    let expected: Vec<i64> = (0..=9).map(|i| BASE + i * H).collect();
    assert_eq!(times, expected);
    drop(fetch);
    assert_eq!(calls, 3);
}

#[test]
fn collect_range_respects_cap_and_includes_straddling_first_candle() {
    // Cap of 6: the last 6 candles of the first two pages remain
    let mut calls = 0;
    let mut fetch = page_fetch(&mut calls);
    let out = collect_range(&mut fetch, BASE, BASE + 9 * H, H, 6).expect("range");
    assert_eq!(out.len(), 6);
    assert_eq!(
        out[0].open_time,
        BASE + 4 * H,
        "the oldest ones are dropped"
    );
    assert_eq!(out[5].open_time, BASE + 9 * H);
    drop(fetch);
    assert_eq!(calls, 2, "paging stops once the cap is full");

    // The candle still running at the start of the range (the 03:00 candle, start 03:00 + 1 ms)
    // is included
    let mut calls = 0;
    let mut fetch = page_fetch(&mut calls);
    let out = collect_range(&mut fetch, BASE + 3 * H + 1, BASE + 9 * H, H, 3_000).expect("range");
    assert_eq!(out[0].open_time, BASE + 3 * H);
    assert_eq!(out.len(), 7);
}

#[test]
fn collect_range_stops_when_the_endpoint_makes_no_progress() {
    // The endpoint ignores `endTime` and keeps returning the same page: no infinite loop
    let mut calls = 0;
    let mut fetch = |end: i64| {
        calls += 1;
        let _ = end;
        Ok((0..4).map(|i| candle(BASE + i * H, 1.0)).collect())
    };
    let out = collect_range(&mut fetch, BASE, BASE + 9 * H, H, 3_000).expect("range");
    assert_eq!(out.len(), 4);
    assert_eq!(calls, 1);
}

#[test]
fn collect_range_propagates_page_errors() {
    let mut calls = 0;
    let mut fetch = |_end: i64| {
        calls += 1;
        if calls == 1 {
            Ok((0..4).map(|i| candle(BASE + i * H, 1.0)).collect())
        } else {
            Err(anyhow::anyhow!("network error"))
        }
    };
    let err = collect_range(&mut fetch, BASE - 100 * H, BASE + 9 * H, H, 3_000)
        .expect_err("the second page fails");
    assert!(err.to_string().contains("network error"));
}

#[test]
#[ignore = "needs the real Binance API and a network"]
fn live_klines_range_returns_only_the_requested_window() {
    let client = Client::new().expect("client");
    // The first week of 2024, 1h candles
    let start = 1_704_067_200_000_i64; // 2024-01-01 00:00 UTC
    let out = client
        .klines_range("BTCUSDT", "1h", start, start + 7 * 24 * H - 1, H)
        .expect("range");
    assert!(out.len() >= 167, "{} candles", out.len());
    assert!(
        out.iter().all(|c| c.open_time >= start),
        "no candle opened before the start"
    );
}

#[test]
fn placeholder_zero_price_records_are_not_trades() {
    // Placeholder event occasionally seen in Binance's trade stream (2026-12-05, real stream)
    let raw = r#"{"e":"trade","E":1796477651634,"T":1796477651634,"s":"BTCUSDT","t":8439228159,"p":"0","q":"0","X":"NA","m":true,"st":1}"#;
    let raw: serde_json::Value = serde_json::from_str(raw).unwrap();
    assert!(
        parse_trade(&raw).is_none(),
        "zero price and quantity are not a trade"
    );

    for bad in [
        r#"{"t":1,"p":"0","q":"2","T":1,"m":false}"#,
        r#"{"t":1,"p":"61000","q":"0","T":1,"m":false}"#,
        r#"{"t":1,"p":"-5","q":"1","T":1,"m":false}"#,
        r#"{"a":1,"p":"NaN","q":"1","T":1,"m":false}"#,
    ] {
        let v: serde_json::Value = serde_json::from_str(bad).unwrap();
        assert!(parse_trade(&v).is_none(), "{bad}");
    }

    // A real trade parses in the same shape (raw `trade` and `aggTrade` id fields)
    let real = r#"{"e":"trade","E":1796477651634,"T":1796477651000,"s":"BTCUSDT","t":8439228160,"p":"41565.7","q":"0.034","X":"MARKET","m":false,"st":1}"#;
    let t: Trade = parse_trade(&serde_json::from_str(real).unwrap()).unwrap();
    assert_eq!(
        (t.id, t.price, t.qty, t.sell),
        (8_439_228_160, 41_565.7, 0.034, false)
    );
}

#[test]
fn invalid_prices_never_update_or_open_the_last_candle() {
    // Defense: an invalid price that gets past the parser (e.g. a REST summary returning zero)
    let mut c = vec![candle(60_000, 100.0)];
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(
            !update_last_candle(&mut c, bad, 90_000, 60_000),
            "price {bad}"
        );
        assert_eq!(
            (c[0].close, c[0].high, c[0].low),
            (100.0, 100.0, 100.0),
            "price {bad}"
        );
        assert!(
            !update_last_candle(&mut c, bad, 120_500, 60_000),
            "no candle opens with an invalid price: {bad}"
        );
        assert_eq!(c.len(), 1, "price {bad}");
    }
    assert!(!update_last_candle(&mut c, 103.0, 90_000, 60_000));
    assert_eq!((c[0].close, c[0].high), (103.0, 103.0));
}

#[test]
fn trades_with_invalid_values_are_skipped() {
    let mut s = Series::default();
    let bad = Trade {
        price: 0.0,
        qty: 0.0,
        quote_qty: 0.0,
        ..trade(2, 61_000, 100.0)
    };
    apply_trades(
        &mut s,
        &[trade(1, 60_500, 100.0), bad, trade(3, 61_500, 101.0)],
        62_000,
        100,
    );
    assert!(s.candles.iter().all(|c| c.low > 0.0 && c.close > 0.0));
    assert_eq!(s.candles.last().unwrap().close, 101.0);
    assert_eq!(s.last_id, Some(3));
}
