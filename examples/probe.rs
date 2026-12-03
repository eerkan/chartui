//! Tanı aracı: birleşik akışa bağlanır ve gelen mesajları olay türüne göre sayar.
//!
//! Borsanın bazı canlı akışları bölgeye ya da zamana göre gelmeyebiliyor; bu araç hangilerinin
//! çalıştığını gösterir (eksik kalanlar uygulamada REST ile tamamlanır):
//!
//! ```text
//! cargo run --example probe                 # uygulamanın kullandığı tüm akışlar, 10 sn
//! cargo run --example probe -- 30           # aynıısı 30 sn
//! cargo run --example probe -- btcusdt@trade btcusdt@kline_1m   # yalnız bu akışlar
//! ```

use std::collections::BTreeMap;
use std::io::Write;
use std::time::{Duration, Instant};
use tungstenite::Message;
use tungstenite::stream::MaybeTlsStream;

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    // İlk argüman bir sayıysa süre (saniye)
    let secs: u64 = args.first().and_then(|a| a.parse().ok()).unwrap_or(10);
    if args.first().is_some_and(|a| a.parse::<u64>().is_ok()) {
        args.remove(0);
    }
    // Akış adları verilirse yalnızca onlar istenir
    let url = if args.len() == 1 && args[0].starts_with("wss://") {
        args[0].clone()
    } else if args.is_empty() {
        let app = tui_btc::app::App::new();
        tui_btc::stream::combined_url(&app.pairs())
    } else {
        format!(
            "{}/stream?streams={}",
            tui_btc::stream::ws_base(),
            args.join("/")
        )
    };
    eprintln!(
        "URL uzunluğu: {}  akış sayısı: {}",
        url.len(),
        url.matches('@').count()
    );
    let (mut ws, resp) = tungstenite::connect(url.as_str()).expect("bağlan");
    eprintln!("HTTP {}", resp.status());
    match ws.get_mut() {
        MaybeTlsStream::Rustls(s) => {
            let _ = s.sock.set_read_timeout(Some(Duration::from_millis(300)));
        }
        MaybeTlsStream::Plain(s) => {
            let _ = s.set_read_timeout(Some(Duration::from_millis(300)));
        }
        _ => {}
    }
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut feeds: BTreeMap<String, usize> = BTreeMap::new();
    let mut first: BTreeMap<String, String> = BTreeMap::new();
    let mut app = tui_btc::app::App::new();
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(secs) {
        match ws.read() {
            Ok(Message::Text(t)) => {
                let v: serde_json::Value = serde_json::from_str(t.as_str()).unwrap_or_default();
                // Olay türü (`data.e` ya da kökteki `e`) akıştan daha güvenilir anahtardır
                let data = v.get("data").unwrap_or(&v);
                let short = data
                    .get("e")
                    .and_then(|s| s.as_str())
                    .unwrap_or("?")
                    .to_string();
                *counts.entry(short.clone()).or_default() += 1;
                let feed = format!(
                    "{:?}",
                    tui_btc::stream::handle_message(&mut app, t.as_str())
                );
                *feeds.entry(format!("{short} → {feed}")).or_default() += 1;
                first
                    .entry(short)
                    .or_insert_with(|| t.as_str().chars().take(260).collect());
            }
            Ok(other) => {
                *counts.entry(format!("KARE: {other:?}")).or_default() += 1;
            }
            Err(e) => {
                let _ = ws.flush();
                let _ = e.to_string();
            }
        }
    }
    let _ = std::io::stderr().flush();
    println!("== akış başına mesaj sayısı ==");
    for (k, v) in &counts {
        println!("{v:6}  {k}");
    }
    println!("== sınıflandırma ==");
    for (k, v) in &feeds {
        println!("{v:6}  {k}");
    }
    println!("== ilk mesaj örnekleri ==");
    for (k, v) in &first {
        println!("[{k}]\n  {v}");
    }
    println!("== durum ==");
    println!(
        "ticker hazır: {:?}  şerit: {}  kit hazır: {}  offset: {}",
        app.tickers
            .iter()
            .map(tui_btc::app::Ticker::ready)
            .collect::<Vec<_>>(),
        app.tape[0].len(),
        app.books[0].ready(),
        app.clock_offset
    );
}
