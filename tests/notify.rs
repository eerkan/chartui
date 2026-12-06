//! Integration tests exercising the behavior through the public API of the `notify` module.

use chartui::notify::*;

fn none(_: &str) -> Option<String> {
    None
}

#[test]
fn nothing_is_sent_without_configuration() {
    assert_eq!(remote_targets("hello", none), []);
}

#[test]
fn webhook_and_telegram_targets_are_built() {
    let get = |k: &str| match k {
        "CHARTUI_WEBHOOK_URL" => Some("  https://discord.example.com/api/webhooks/1  ".to_string()),
        "CHARTUI_TELEGRAM_TOKEN" => Some("123:abc".to_string()),
        "CHARTUI_TELEGRAM_CHAT" => Some(" 42 ".to_string()),
        _ => None,
    };
    let t = remote_targets("BTCUSDT price 65000", get);
    assert_eq!(t.len(), 2);
    // Whitespace is trimmed; the text is forwarded in both known body fields
    assert_eq!(t[0].url, "https://discord.example.com/api/webhooks/1");
    assert_eq!(t[0].body["content"], "BTCUSDT price 65000");
    assert_eq!(t[0].body["text"], "BTCUSDT price 65000");
    assert_eq!(t[1].url, "https://api.telegram.org/bot123:abc/sendMessage");
    assert_eq!(t[1].body["chat_id"], "42");
    assert_eq!(t[1].body["text"], "BTCUSDT price 65000");
}

#[test]
fn incomplete_or_unsafe_settings_are_ignored() {
    // Both variables are required for Telegram
    let get = |k: &str| (k == "CHARTUI_TELEGRAM_TOKEN").then(|| "123:abc".to_string());
    assert_eq!(remote_targets("x", get), []);
    // An empty value does not count
    let get = |k: &str| (k == "CHARTUI_WEBHOOK_URL").then(|| "   ".to_string());
    assert_eq!(remote_targets("x", get), []);
    // Schemes other than http(s) are rejected
    let get = |k: &str| (k == "CHARTUI_WEBHOOK_URL").then(|| "file:///etc/passwd".to_string());
    assert_eq!(remote_targets("x", get), []);
}
