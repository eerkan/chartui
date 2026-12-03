//! `app` modülünün genel API'si üzerinden davranışını sınayan entegrasyon testleri.

use tui_btc::app::*;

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

#[test]
fn alert_spec_parses_price_rsi_and_move() {
    assert_eq!(
        Alert::parse_spec("62,500.5"),
        Some((AlertKind::Price, 62_500.5))
    );
    assert_eq!(
        Alert::parse_spec("rsi>70"),
        Some((AlertKind::RsiAbove, 70.0))
    );
    assert_eq!(
        Alert::parse_spec("RSI < 25"),
        Some((AlertKind::RsiBelow, 25.0))
    );
    assert_eq!(Alert::parse_spec("%1.5"), Some((AlertKind::MovePct, 1.5)));
    assert_eq!(Alert::parse_spec("2%"), Some((AlertKind::MovePct, 2.0)));
    assert_eq!(Alert::parse_spec("gecersiz"), None);
}

#[test]
fn depth_snapshot_is_stored_ascending() {
    // Binance alışları en iyiden aşağıya verir; grafik artan sıra bekler
    let lvl = |p: f64| Level { price: p, qty: 1.0 };
    let mut app = App::new();
    app.depth_requested = true;
    app.set_depth_chart(
        vec![lvl(103.0), lvl(101.0), lvl(102.0)],
        vec![lvl(104.0), lvl(106.0), lvl(105.0)],
    );
    assert!(!app.depth_requested);
    let prices = |v: &[Level]| v.iter().map(|l| l.price).collect::<Vec<_>>();
    assert_eq!(prices(&app.depth_chart.bids), vec![101.0, 102.0, 103.0]);
    assert_eq!(prices(&app.depth_chart.asks), vec![104.0, 105.0, 106.0]);
}

#[test]
fn condition_alerts_trigger_on_rsi_and_move() {
    let mut app = App::new();
    app.tickers[0] = Ticker {
        price: 100.0,
        open: 100.0,
        updated: 1,
        ..Default::default()
    };
    app.series_mut(0, TF_1M).candles = (0..25)
        .map(|i| candle(i * 60_000, 100.0 + i as f64))
        .collect();
    app.add_alert_kind("BTCUSDT", AlertKind::RsiAbove, 70.0);
    app.add_alert_kind("BTCUSDT", AlertKind::MovePct, 1.0);
    // Son mum open=124 -> fiyat 126 (%1.6 hareket + RSI=100)
    app.apply_ticker(
        0,
        Ticker {
            price: 126.0,
            ..Default::default()
        },
    );
    assert_eq!(app.pending_alerts.len(), 2);
    assert!(app.alerts.iter().all(|a| a.triggered));
}

#[test]
fn position_rr_and_sizing() {
    let p = Position {
        symbol: "BTCUSDT".into(),
        side: Side::Long,
        entry: 60_000.0,
        qty: 0.5,
        leverage: 10.0,
        tp: Some(66_000.0),
        sl: Some(58_000.0),
    };
    assert!((p.rr_ratio().unwrap() - 3.0).abs() < 1e-9);
    assert!((p.tp_pnl().unwrap() - 3_000.0).abs() < 1e-6);
    assert!((p.sl_pnl().unwrap() - (-1_000.0)).abs() < 1e-6);
    // 500$ risk, 2000$ SL mesafesi -> 0.25 BTC
    assert!((Position::recommended_qty(60_000.0, 58_000.0, 500.0).unwrap() - 0.25).abs() < 1e-9);
}

#[test]
fn hlines_toggle_and_clear() {
    let mut app = App::new();
    assert!(app.toggle_hline("BTCUSDT", 61_000.0, 10.0));
    assert_eq!(app.hlines.len(), 1);
    assert!(!app.toggle_hline("BTCUSDT", 61_005.0, 10.0));
    assert!(app.hlines.is_empty(), "{:?}", app.hlines);
}

#[test]
fn basis_pct_computes_futures_vs_spot() {
    let m = MarketMeta {
        spot_price: Some(60_000.0),
        ..MarketMeta::default()
    };
    assert!((m.basis_pct(60_060.0).unwrap() - 0.1).abs() < 1e-9);
}

#[test]
fn dynamic_symbols_add_remove_and_preserve_series() {
    let mut app = App::new();
    app.series_mut(1, TF_1M).candles.push(candle(60_000, 0.1));
    let idx = app.add_or_select_symbol(SymbolInfo::from_input("sol").unwrap());
    assert_eq!(idx, 3);
    assert_eq!(app.remove_symbol(0), Some("BTCUSDT".to_string()));
    assert_eq!(app.symbols[0].pair, "DOGEUSDT");
    assert_eq!(app.series(0, TF_1M).unwrap().candles.len(), 1);
}
