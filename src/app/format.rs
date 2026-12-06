//! Price, volume, date and duration formatting helpers. Numbers are written in the same
//! format in every language (`61,166.8`); date formats and duration units follow the UI language.

use crate::i18n::Lang;

/// Is the UI in English?
fn english() -> bool {
    crate::i18n::lang() == Lang::En
}

/// Short date format (`dd.mm`; `05 Dec` in English).
#[must_use]
pub fn date_pattern() -> &'static str {
    if english() { "%d %b" } else { "%d.%m" }
}

/// Date and time format (`dd.mm hh:mm`; `05 Dec 14:30` in English).
#[must_use]
pub fn date_time_pattern() -> &'static str {
    if english() {
        "%d %b %H:%M"
    } else {
        "%d.%m %H:%M"
    }
}

/// Full date format (`dd.mm.yyyy`; ISO `2026-12-05` in English).
#[must_use]
pub fn full_date_pattern() -> &'static str {
    if english() { "%Y-%m-%d" } else { "%d.%m.%Y" }
}

// ---- Formatting ------------------------------------------------------------

/// Formats a price with thousands separators and `decimals` decimal digits (`"61,166.8"`).
///
/// # Examples
///
/// ```
/// use chartui::app::fmt_price;
/// assert_eq!(fmt_price(61166.834, 1), "61,166.8");
/// assert_eq!(fmt_price(-1234.5, 0), "-1,234");
/// ```
#[must_use]
pub fn fmt_price(v: f64, decimals: usize) -> String {
    let s = format!("{v:.decimals$}");
    let (int_part, frac) = match s.split_once('.') {
        Some((a, b)) => (a, b),
        None => (s.as_str(), ""),
    };
    let neg = int_part.starts_with('-');
    let digits = if neg { &int_part[1..] } else { int_part };
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    let mut out = String::new();
    if neg {
        out.push('-');
    }
    out.push_str(&grouped);
    if !frac.is_empty() {
        out.push('.');
        out.push_str(frac);
    }
    out
}

/// Writes a volume in short form (`"1.23K"`, `"4.56M"`, `"7.89B"`).
///
/// # Examples
///
/// ```
/// use chartui::app::fmt_vol;
/// assert_eq!(fmt_vol(1_234.0), "1.23K");
/// assert_eq!(fmt_vol(999.0), "999.00");
/// ```
#[must_use]
pub fn fmt_vol(v: f64) -> String {
    let a = v.abs();
    if a >= 1e9 {
        format!("{:.2}B", v / 1e9)
    } else if a >= 1e6 {
        format!("{:.2}M", v / 1e6)
    } else if a >= 1e3 {
        format!("{:.2}K", v / 1e3)
    } else {
        format!("{v:.2}")
    }
}

/// Writes a quantity with decimals suited to its magnitude.
#[must_use]
pub fn fmt_qty(q: f64) -> String {
    let a = q.abs();
    if a >= 1e6 {
        fmt_vol(q)
    } else if a >= 1e4 {
        fmt_price(q, 0)
    } else if a >= 100.0 {
        fmt_price(q, 1)
    } else if a >= 1.0 {
        fmt_price(q, 3)
    } else {
        format!("{q:.4}")
    }
}

/// Writes a percentage with sign (`"+1.25%"`, `"-0.40%"`).
///
/// # Examples
///
/// ```
/// use chartui::app::fmt_pct;
/// assert_eq!(fmt_pct(1.25), "+1.25%");
/// assert_eq!(fmt_pct(-0.4), "-0.40%");
/// ```
#[must_use]
pub fn fmt_pct(p: f64) -> String {
    format!("{}{:.2}%", if p >= 0.0 { "+" } else { "-" }, p.abs())
}

/// Writes a percentage with sign and the given number of decimal digits (`"+0.073%"`, `"-12.5%"`).
/// A small negative value that rounds to zero prints `+0.00`, not `-0.00`.
///
/// # Examples
///
/// ```
/// use chartui::app::fmt_pct_dec;
/// assert_eq!(fmt_pct_dec(1.25, 1), "+1.2%");
/// assert_eq!(fmt_pct_dec(-0.0731, 3), "-0.073%");
/// assert_eq!(fmt_pct_dec(-0.001, 2), "+0.00%");
/// ```
#[must_use]
pub fn fmt_pct_dec(p: f64, decimals: usize) -> String {
    let magnitude = format!("{:.decimals$}", p.abs());
    let rounds_to_zero = magnitude.chars().all(|c| c == '0' || c == '.');
    let sign = if p >= 0.0 || rounds_to_zero { "+" } else { "-" };
    format!("{sign}{magnitude}%")
}

/// Up or down triangle (`"▲"` / `"▼"`).
pub const fn arrow(up: bool) -> &'static str {
    if up { "▲" } else { "▼" }
}

/// Converts milliseconds to a human-readable duration (`"45sn"`, `"3dk"`, `"2s 5dk"`, `"1g 3s"`).
/// Unit abbreviations follow the language: `45s`, `3m`, `2h 5m`, `1d 3h` in English.
///
/// # Examples
///
/// ```
/// use chartui::app::fmt_duration;
/// assert_eq!(fmt_duration(45_000), "45s");
/// assert_eq!(fmt_duration(9_000_000), "2h 30m");
/// ```
pub fn fmt_duration(ms: i64) -> String {
    let sec = (ms.abs() / 1000).max(0);
    // (second, minute, hour, day) abbreviations
    let (u_sec, u_min, u_hour, u_day) = if english() {
        ("s", "m", "h", "d")
    } else {
        ("sn", "dk", "s", "g")
    };
    if sec < 60 {
        format!("{sec}{u_sec}")
    } else if sec < 3600 {
        format!("{}{u_min}", sec / 60)
    } else if sec < 86_400 {
        let h = sec / 3600;
        let m = (sec % 3600) / 60;
        if m == 0 {
            format!("{h}{u_hour}")
        } else {
            format!("{h}{u_hour} {m}{u_min}")
        }
    } else {
        let d = sec / 86_400;
        let h = (sec % 86_400) / 3600;
        if h == 0 {
            format!("{d}{u_day}")
        } else {
            format!("{d}{u_day} {h}{u_hour}")
        }
    }
}
