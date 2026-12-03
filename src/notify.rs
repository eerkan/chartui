//! Uzak alarm bildirimleri: Discord / Slack webhook'u ve Telegram botu.
//!
//! Hiçbir şey varsayılan olarak gönderilmez. Yalnızca ilgili ortam değişkenleri tanımlıysa
//! tetiklenen alarm metni arka planda gönderilir:
//!
//! | Değişken(ler) | Hedef |
//! | --- | --- |
//! | `TUI_BTC_WEBHOOK_URL` | Discord (`content`) ya da Slack (`text`) gelen webhook'u |
//! | `TUI_BTC_TELEGRAM_TOKEN` + `TUI_BTC_TELEGRAM_CHAT` | Telegram bot mesajı |
//!
//! Alarm metni sembol adı ve koşul özeti içerir; hesap ya da anahtar bilgisi içermez.

use std::time::Duration;

use serde_json::{Value, json};

/// Gönderilecek tek bir uzak bildirim
#[derive(Debug, Clone, PartialEq)]
pub struct RemoteTarget {
    /// Hedef adres (Telegram Bot API ya da kullanıcı webhook'u)
    pub url: String,
    /// Gönderilecek JSON gövdesi
    pub body: Value,
}

fn setting(get: &impl Fn(&str) -> Option<String>, key: &str) -> Option<String> {
    get(key)
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

/// Ortam değişkenlerine göre gönderilecek hedefleri kurar. `get`, ortam değişkenini okur
/// (testlerde sahte bir okuyucu verilir). Yalnızca `http(s)://` adresleri kabul edilir.
#[must_use]
pub fn remote_targets(text: &str, get: impl Fn(&str) -> Option<String>) -> Vec<RemoteTarget> {
    let mut out = Vec::new();
    if let Some(url) = setting(&get, "TUI_BTC_WEBHOOK_URL")
        .filter(|u| u.starts_with("https://") || u.starts_with("http://"))
    {
        // Discord `content`, Slack `text` alanını okur; diğer taraf bilinmeyen alanı yok sayar
        out.push(RemoteTarget {
            url,
            body: json!({ "content": text, "text": text }),
        });
    }
    if let (Some(token), Some(chat)) = (
        setting(&get, "TUI_BTC_TELEGRAM_TOKEN"),
        setting(&get, "TUI_BTC_TELEGRAM_CHAT"),
    ) {
        out.push(RemoteTarget {
            url: format!("https://api.telegram.org/bot{token}/sendMessage"),
            body: json!({ "chat_id": chat, "text": text }),
        });
    }
    out
}

/// Hedefleri arka planda tek tek gönderir. Boş liste hiçbir iş parçacığı başlatmaz.
pub fn send_remote(targets: Vec<RemoteTarget>) {
    if targets.is_empty() {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("tui-btc-webhook".to_string())
        .spawn(move || {
            let Ok(client) = reqwest::blocking::Client::builder()
                .timeout(Duration::from_secs(8))
                .build()
            else {
                return;
            };
            for t in targets {
                // Bildirim "en iyi çaba"dır: başarısızlık sessizce yok sayılır, sıradaki hedef denenir
                let _ = client.post(&t.url).json(&t.body).send();
            }
        });
    if spawned.is_err() {
        eprintln!("bildirim iş parçacığı başlatılamadı");
    }
}
