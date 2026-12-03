//! `export` modülünün genel API'si üzerinden davranışını sınayan entegrasyon testleri.

use std::fs;
use tui_btc::app::{App, Candle, TF_1M};
use tui_btc::export::*;
use tui_btc::theme::Theme;

#[test]
fn exports_csv_and_html() {
    let mut app = App::new();
    app.series_mut(0, TF_1M).candles = vec![
        Candle {
            open_time: 1_700_000_000_000,
            open: 100.0,
            high: 105.0,
            low: 99.0,
            close: 104.0,
            volume: 10.0,
            buy_volume: 7.0,
            quote_volume: 1040.0,
            trades: 5,
        },
        Candle {
            open_time: 1_700_000_060_000,
            open: 104.0,
            high: 106.0,
            low: 101.0,
            close: 102.0,
            volume: 8.0,
            buy_volume: 2.0,
            quote_volume: 816.0,
            trades: 4,
        },
    ];
    app.series_mut(0, TF_1M).loaded = true;
    let dir = std::env::temp_dir().join(format!("tui-btc-exp-{}", std::process::id()));
    let _ = fs::create_dir_all(&dir);
    let csv_p = dir.join("out.csv");
    export_csv_to(&app, &csv_p).unwrap();
    let csv = fs::read_to_string(&csv_p).unwrap();
    assert!(csv.starts_with("open_time_ms,time_local,open,"));
    assert_eq!(csv.lines().count(), 3);

    let html_p = dir.join("out.html");
    export_html_to(&app, &Theme::truecolor(), (120, 32), &html_p).unwrap();
    let html = fs::read_to_string(&html_p).unwrap();
    assert!(html.contains("tui-btc snapshot:"));
    let _ = fs::remove_dir_all(&dir);
}
