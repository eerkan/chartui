//! `paper` modülünün genel API'si üzerinden davranışını sınayan entegrasyon testleri.

use tui_btc::app::Side;
use tui_btc::paper::*;

#[test]
fn paper_limit_fills_and_auto_triggers_tp() {
    let mut acc = PaperAccount::default();
    acc.place_limit(PaperOrder {
        symbol: "BTCUSDT".into(),
        side: Side::Long,
        limit_price: 60_000.0,
        qty: 0.5,
        leverage: 10.0,
        tp: Some(62_000.0),
        sl: Some(59_000.0),
        created_at: 1,
    })
    .unwrap();

    assert_eq!(acc.on_price("BTCUSDT", 60_500.0), Vec::<String>::new());
    let ev1 = acc.on_price("BTCUSDT", 59_950.0);
    assert_eq!(ev1.len(), 1);
    assert_eq!(acc.positions.len(), 1);
    assert_eq!(acc.orders, []);

    let ev2 = acc.on_price("BTCUSDT", 62_100.0);
    assert_eq!(ev2.len(), 1);
    assert!(ev2[0].contains("TP"));
    assert_eq!(acc.positions, []);
    assert_eq!(acc.journal.len(), 1);
    assert!(acc.balance > acc.initial_balance);
    assert_eq!(acc.win_rate(), 100.0);
}
