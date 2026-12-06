//! Integration tests exercising the behavior through the public API of the `stream` module.

use chartui::app::{App, Level, Ticker};
use chartui::stream::*;

fn app() -> App {
    let mut app = App::new();
    app.tickers[0] = Ticker {
        price: 61_000.0,
        open: 60_000.0,
        high: 61_100.0,
        low: 59_900.0,
        updated: 1,
        ..Default::default()
    };
    app
}

#[test]
fn builds_combined_url() {
    let pairs = vec![
        "BTCUSDT".to_string(),
        "DOGEUSDT".to_string(),
        "ZECUSDT".to_string(),
    ];
    let url = combined_url(&pairs);
    assert!(url.starts_with("wss://fstream.binance.com/stream?streams="));
    assert!(url.contains("btcusdt@trade/"));
    assert!(url.contains("/dogeusdt@trade/"));
    assert!(!url.contains("aggTrade"));
    assert!(url.contains("btcusdt@kline_4h"));
    assert!(url.contains("btcusdt@forceOrder"));
    assert!(url.contains("zecusdt@depth20@100ms"));
    assert_eq!(stream_names("BTCUSDT").len(), 14);
    let names = stream_names("BTCUSDT");
    let mut sorted = names.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), names.len());
}

#[test]
fn applies_each_stream_kind() {
    let mut app = app();

    let trade = r#"{"stream":"btcusdt@trade","data":{"e":"trade","E":1795466200000,"T":1795466199500,"s":"BTCUSDT","t":987654,"p":"61166.8","q":"0.050","x":"MARKET","m":true}}"#;
    assert_eq!(handle_message(&mut app, trade), Feed::Trade);
    assert_eq!(app.tickers[0].price, 61166.8);
    assert_eq!(app.tickers[0].tick, 1);
    assert!(app.tape[0].front().unwrap().sell);

    let kline = r#"{"stream":"btcusdt@kline_1m","data":{"e":"kline","E":1,"s":"BTCUSDT","k":{"t":1795466100000,"T":1795466159999,"o":"61166.80","c":"61149.90","h":"61166.80","l":"61140.10","v":"20.543","V":"12.100","q":"1256321.23","n":755,"x":false,"i":"1m"}}}"#;
    assert_eq!(handle_message(&mut app, kline), Feed::Kline);
    assert_eq!(
        app.series(0, chartui::app::TF_1M).unwrap().candles[0].close,
        61149.9
    );
    assert_eq!(
        app.series(0, chartui::app::TF_1M).unwrap().candles[0].buy_volume,
        12.1
    );

    let ticker = r#"{"stream":"dogeusdt@ticker","data":{"e":"24hrTicker","E":1,"s":"DOGEUSDT","c":"0.0820","P":"-1.20","p":"-0.001","o":"0.0830","h":"0.0840","l":"0.0800","v":"1000","q":"82","n":5}}"#;
    assert_eq!(handle_message(&mut app, ticker), Feed::Ticker);
    assert_eq!(app.tickers[1].chg_pct, -1.2);

    let mark = r#"{"stream":"zecusdt@markPrice@3s","data":{"e":"markPriceUpdate","E":1,"s":"ZECUSDT","p":"1153.5","i":"1153.4","r":"0.0001","T":1795470000000}}"#;
    assert_eq!(handle_message(&mut app, mark), Feed::Mark);
    assert_eq!(app.tickers[2].funding, Some(0.0001));

    let liq = r#"{"stream":"btcusdt@forceOrder","data":{"e":"forceOrder","E":1795466200000,"o":{"s":"BTCUSDT","S":"SELL","p":"61000","ap":"60990","q":"2.0","T":1795466200000}}}"#;
    assert_eq!(handle_message(&mut app, liq), Feed::Liquidation);
    assert_eq!(app.liquidations[0].len(), 1);
    assert!(app.active_toast().is_some());

    let compact = r#"{"stream":"btcusdt@depth20@100ms","data":{"e":"depthUpdate","E":1,"T":1,"s":"BTCUSDT","b":[["61153.40","0.154"]],"a":[["61153.50","8.245"]]}}"#;
    assert_eq!(handle_message(&mut app, compact), Feed::Depth);
    assert_eq!(app.books[0].best_bid().unwrap().price, 61153.4);

    let book_ticker = r#"{"stream":"dogeusdt@bookTicker","data":{"e":"bookTicker","u":1,"E":1,"T":1,"s":"DOGEUSDT","b":"0.08191","B":"5.6","a":"0.08192","A":"3.1"}}"#;
    assert_eq!(handle_message(&mut app, book_ticker), Feed::BookTicker);
    assert_eq!(
        app.books[1].best_bid(),
        Some(Level {
            price: 0.08191,
            qty: 5.6
        })
    );

    assert_eq!(handle_message(&mut app, "not json"), Feed::Unknown);
}

#[test]
fn unknown_symbol_is_ignored() {
    let mut app = app();
    let msg =
        r#"{"data":{"e":"aggTrade","E":1,"s":"ETHUSDT","a":7,"p":"1","q":"1","T":1,"m":false}}"#;
    assert_eq!(handle_message(&mut app, msg), Feed::Trade);
    assert!(app.series.is_empty());
    assert!(app.tape.iter().all(std::collections::VecDeque::is_empty));
}

#[test]
fn placeholder_zero_trades_leave_the_chart_untouched() {
    // Message captured from the real stream on 2026-12-05: Binance occasionally sends a
    // placeholder "trade" event with a zero price and quantity and the order type NA. Counted as
    // a trade, it reset the last candle's low and close, drawing a giant spike down to zero.
    let raw = r#"{"stream":"btcusdt@trade","data":{"e":"trade","E":1796477651634,"T":1796477651634,"s":"BTCUSDT","t":8439228159,"p":"0","q":"0","X":"NA","m":true,"st":1}}"#;
    let mut app = app();
    let boundary = chartui::app::now_ms().div_euclid(60_000) * 60_000;
    app.series_mut(0, chartui::app::TF_1M).candles = vec![chartui::app::Candle {
        open_time: boundary,
        open: 61_000.0,
        high: 61_100.0,
        low: 60_900.0,
        close: 61_050.0,
        ..Default::default()
    }];
    app.series_mut(0, chartui::app::TF_1M).loaded = true;

    // The event type is known (the connection is live) but nothing is written anywhere
    assert_eq!(handle_message(&mut app, raw), Feed::Trade);
    let c = app.series(0, chartui::app::TF_1M).unwrap().candles[0];
    assert_eq!(
        (c.high, c.low, c.close),
        (61_100.0, 60_900.0, 61_050.0),
        "the candle is not touched"
    );
    assert_eq!(
        app.tickers[0].price, 61_000.0,
        "the price summary does not change"
    );
    assert_eq!(app.tickers[0].low, 59_900.0, "the 24h low is not reset");
    assert!(app.tape[0].is_empty(), "does not enter the trade tape");
    assert!(
        app.series(0, chartui::app::TF_1S).is_none(),
        "no 1s series is created"
    );
}
