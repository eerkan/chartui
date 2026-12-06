//! Remote alert notifications: Discord / Slack webhook and Telegram bot.
//!
//! Nothing is sent by default. Only if the relevant environment variables are set is the
//! triggered alert text sent in the background:
//!
//! | Variable(s) | Target |
//! | --- | --- |
//! | `CHARTUI_WEBHOOK_URL` | Discord (`content`) or Slack (`text`) incoming webhook |
//! | `CHARTUI_TELEGRAM_TOKEN` + `CHARTUI_TELEGRAM_CHAT` | Telegram bot message |
//!
//! The alert text contains the symbol name and a condition summary; it contains no account
//! or key information.

use std::time::Duration;

use serde_json::{Value, json};

/// A single remote notification to send
#[derive(Debug, Clone, PartialEq)]
pub struct RemoteTarget {
    /// Target URL (Telegram Bot API or user webhook)
    pub url: String,
    /// JSON body to send
    pub body: Value,
}

fn setting(get: &impl Fn(&str) -> Option<String>, key: &str) -> Option<String> {
    get(key)
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

/// Builds the targets to send based on environment variables. `get` reads an environment
/// variable (tests provide a fake reader). Only `http(s)://` URLs are accepted.
#[must_use]
pub fn remote_targets(text: &str, get: impl Fn(&str) -> Option<String>) -> Vec<RemoteTarget> {
    let mut out = Vec::new();
    if let Some(url) = setting(&get, "CHARTUI_WEBHOOK_URL")
        .filter(|u| u.starts_with("https://") || u.starts_with("http://"))
    {
        // Discord reads the `content` field, Slack the `text` field; the other side ignores it
        out.push(RemoteTarget {
            url,
            body: json!({ "content": text, "text": text }),
        });
    }
    if let (Some(token), Some(chat)) = (
        setting(&get, "CHARTUI_TELEGRAM_TOKEN"),
        setting(&get, "CHARTUI_TELEGRAM_CHAT"),
    ) {
        out.push(RemoteTarget {
            url: format!("https://api.telegram.org/bot{token}/sendMessage"),
            body: json!({ "chat_id": chat, "text": text }),
        });
    }
    out
}

/// Sends the targets one by one in the background. An empty list starts no thread.
pub fn send_remote(targets: Vec<RemoteTarget>) {
    if targets.is_empty() {
        return;
    }
    // If the thread cannot be spawned, give up silently: standard error would break the
    // alternate screen
    let _ = std::thread::Builder::new()
        .name("chartui-webhook".to_string())
        .spawn(move || {
            let Ok(client) = reqwest::blocking::Client::builder()
                .timeout(Duration::from_secs(8))
                .build()
            else {
                return;
            };
            for t in targets {
                // Notification is best-effort: failures are silently ignored, next target is tried
                let _ = client.post(&t.url).json(&t.body).send();
            }
        });
}
