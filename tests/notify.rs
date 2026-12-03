//! `notify` modülünün genel API'si üzerinden davranışını sınayan entegrasyon testleri.

use tui_btc::notify::*;

fn none(_: &str) -> Option<String> {
    None
}

#[test]
fn nothing_is_sent_without_configuration() {
    assert_eq!(remote_targets("merhaba", none), []);
}

#[test]
fn webhook_and_telegram_targets_are_built() {
    let get = |k: &str| match k {
        "TUI_BTC_WEBHOOK_URL" => Some("  https://discord.example.com/api/webhooks/1  ".to_string()),
        "TUI_BTC_TELEGRAM_TOKEN" => Some("123:abc".to_string()),
        "TUI_BTC_TELEGRAM_CHAT" => Some(" 42 ".to_string()),
        _ => None,
    };
    let t = remote_targets("BTCUSDT fiyat 65000", get);
    assert_eq!(t.len(), 2);
    // Boşluklar kırpılır; metin her iki alan adında da iletilir
    assert_eq!(t[0].url, "https://discord.example.com/api/webhooks/1");
    assert_eq!(t[0].body["content"], "BTCUSDT fiyat 65000");
    assert_eq!(t[0].body["text"], "BTCUSDT fiyat 65000");
    assert_eq!(t[1].url, "https://api.telegram.org/bot123:abc/sendMessage");
    assert_eq!(t[1].body["chat_id"], "42");
    assert_eq!(t[1].body["text"], "BTCUSDT fiyat 65000");
}

#[test]
fn incomplete_or_unsafe_settings_are_ignored() {
    // Telegram için iki değişken de gerekli
    let get = |k: &str| (k == "TUI_BTC_TELEGRAM_TOKEN").then(|| "123:abc".to_string());
    assert_eq!(remote_targets("x", get), []);
    // Boş değer sayılmaz
    let get = |k: &str| (k == "TUI_BTC_WEBHOOK_URL").then(|| "   ".to_string());
    assert_eq!(remote_targets("x", get), []);
    // http(s) dışı şemalar reddedilir
    let get = |k: &str| (k == "TUI_BTC_WEBHOOK_URL").then(|| "file:///etc/passwd".to_string());
    assert_eq!(remote_targets("x", get), []);
}
