//! Integration tests exercising the behavior through the public API of the `paper` module.

use chartui::app::Side;
use chartui::paper::*;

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

mod common;

use std::fs;

use chartui::app::Position;
use common::TempDir;

fn position(entry: f64, qty: f64, leverage: f64) -> Position {
    Position {
        symbol: "BTCUSDT".into(),
        side: Side::Long,
        entry,
        qty,
        leverage,
        tp: None,
        sl: None,
    }
}

#[test]
fn paper_toml_roundtrip_and_missing_fields() {
    let dir = TempDir::new("paper-journal");
    let mut acc = PaperAccount::default();
    acc.open_market(position(60_000.0, 0.1, 10.0))
        .expect("open");
    acc.close_position(0, 61_000.0, REASON_MANUAL);
    let file = dir.path.join("paper.toml");
    acc.save_to(&file).expect("save");
    assert_eq!(PaperAccount::load_from(&file), Some(acc.clone()));

    // Missing schema: absent fields are filled from the default account (the balance does not
    // drop to 0)
    let partial = PaperAccount::parse("balance = 2500.0\n").expect("missing fields are filled in");
    assert_eq!(partial.balance, 2500.0);
    assert_eq!(partial.initial_balance, acc.initial_balance);
    assert!(
        partial.journal.is_empty(),
        "the journal stays empty with a partial schema"
    );

    // A broken journal is backed up like a settings file too
    let broken = dir.path.join("broken.toml");
    fs::write(&broken, "balance = [broken\n").expect("write");
    let loaded = PaperAccount::load(&broken);
    assert_eq!(loaded.value, PaperAccount::default());
    assert!(loaded.writable && loaded.warning.is_some());
    assert!(!broken.exists());
}

#[test]
fn journal_pnl_is_net_of_entry_and_exit_fees() {
    let mut acc = PaperAccount::default();
    // The balance change per round trip is measured: starting before the trade
    let before = acc.balance;
    acc.open_market(position(100.0, 2.0, 10.0)).expect("open");

    let entry = acc.close_position(0, 110.0, REASON_MANUAL).expect("record");

    // Gross +20; fees are 0.08 entry + 0.088 exit
    let expected = 20.0 - (100.0 + 110.0) * 2.0 * 0.0004;
    assert!((entry.pnl - expected).abs() < 1e-9, "{}", entry.pnl);
    // The journal entry equals the change in the balance and the total realized PnL
    assert!((acc.balance - (before + expected)).abs() < 1e-9);
    assert!((acc.realized_pnl() - expected).abs() < 1e-9);
    assert!((entry.roe_pct - expected / 20.0 * 100.0).abs() < 1e-9);
}

#[test]
fn liquidation_loss_is_capped_at_margin() {
    let mut acc = PaperAccount::default();
    // 20x long: margin 10; the price falls far past the liquidation level (95.25)
    let before = acc.balance;
    acc.open_market(position(100.0, 2.0, 20.0)).expect("open");

    let events = acc.on_price("BTCUSDT", 50.0);

    assert!(acc.positions.is_empty(), "LIQ: the position is closed");
    assert_eq!(events.len(), 1);
    assert!(events[0].contains("LIQ"), "{}", events[0]);
    let trade = &acc.journal[0];
    // The gross loss would be -100; with isolated margin at most the margin (10) plus the fees
    // (0.12) are lost
    assert!((trade.pnl + 10.12).abs() < 1e-9, "{}", trade.pnl);
    assert!((acc.balance - (before + trade.pnl)).abs() < 1e-9);
}

#[test]
fn limit_order_that_cannot_be_funded_is_reported_not_dropped() {
    let mut acc = PaperAccount::default();
    // Almost the whole balance is in an open position: about 60 remains
    acc.open_market(position(100.0, 990.0, 10.0)).expect("open");
    acc.place_limit(PaperOrder {
        symbol: "ETHUSDT".into(),
        side: Side::Long,
        limit_price: 50.0,
        qty: 10.0,
        leverage: 5.0,
        tp: None,
        sl: None,
        created_at: 1,
    })
    .expect("order");

    let events = acc.on_price("ETHUSDT", 49.0);

    // The order cannot fill and leaves the queue, but it is reported with its reason
    assert!(acc.orders.is_empty(), "the order leaves the queue");
    assert_eq!(acc.positions.len(), 1);
    assert_eq!(events.len(), 1);
    assert!(
        events[0].contains("LIMIT CANCELLED") && events[0].contains("Insufficient"),
        "{}",
        events[0]
    );
}
