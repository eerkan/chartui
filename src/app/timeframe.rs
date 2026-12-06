//! Timeframes: the 9 supported intervals, label/string conversions, and the candle close countdown.

/// Chart timeframe: label, Binance interval name, and length in milliseconds.
#[derive(Debug, Clone, Copy)]
pub struct Timeframe {
    /// Short label shown on screen (`"1h"`)
    pub label: &'static str,
    /// Binance kline interval; `None` only on the 1s timeframe (generated from the stream)
    pub interval: Option<&'static str>,
    /// Length of one candle (milliseconds)
    pub ms: i64,
}

/// The 9 supported timeframes, longest to shortest:
/// `1w`, `1d`, `4h`, `1h`, `30m`, `15m`, `5m`, `1m`, `1s`.
pub const TIMEFRAMES: [Timeframe; 9] = [
    Timeframe {
        label: "1w",
        interval: Some("1w"),
        ms: 604_800_000,
    },
    Timeframe {
        label: "1d",
        interval: Some("1d"),
        ms: 86_400_000,
    },
    Timeframe {
        label: "4h",
        interval: Some("4h"),
        ms: 14_400_000,
    },
    Timeframe {
        label: "1h",
        interval: Some("1h"),
        ms: 3_600_000,
    },
    Timeframe {
        label: "30m",
        interval: Some("30m"),
        ms: 1_800_000,
    },
    Timeframe {
        label: "15m",
        interval: Some("15m"),
        ms: 900_000,
    },
    Timeframe {
        label: "5m",
        interval: Some("5m"),
        ms: 300_000,
    },
    Timeframe {
        label: "1m",
        interval: Some("1m"),
        ms: 60_000,
    },
    Timeframe {
        label: "1s",
        interval: None,
        ms: 1_000,
    },
];

/// Index of the 1m timeframe in `TIMEFRAMES`
pub const TF_1M: usize = 7;

/// Index of the 1s timeframe in `TIMEFRAMES`
pub const TF_1S: usize = 8;

/// The 4 timeframes shown for the same symbol in the MTF 2×2 view: `4h`, `1h`, `15m`, `1m`
pub const MTF_TIMEFRAMES: [usize; 4] = [2, 3, 5, 7];

/// Finds the timeframe index from a Binance interval name (`"1h"`).
#[must_use]
pub fn tf_by_interval(interval: &str) -> Option<usize> {
    TIMEFRAMES.iter().position(|t| t.interval == Some(interval))
}

/// Finds the timeframe index from a label; whitespace is trimmed, case is ignored.
///
/// # Examples
///
/// ```
/// use chartui::app::tf_by_label;
/// assert_eq!(tf_by_label(" 1H "), Some(3));
/// assert_eq!(tf_by_label("2h"), None);
/// ```
pub fn tf_by_label(label: &str) -> Option<usize> {
    TIMEFRAMES
        .iter()
        .position(|t| t.label.eq_ignore_ascii_case(label.trim()))
}

/// Reference for weekly alignment: the first Monday 00:00 UTC (January 5, 1970). The Unix epoch
/// falls on a Thursday; Binance opens weekly candles on Monday.
pub const FIRST_MONDAY_MS: i64 = 345_600_000;

/// Time remaining (ms) from instant `now` until the close of the `period_ms` candle.
///
/// Candles are aligned to UTC midnight; weekly candles count from Monday 00:00 UTC (same as
/// Binance, see [`FIRST_MONDAY_MS`]).
#[must_use]
pub const fn candle_countdown(now: i64, period_ms: i64) -> i64 {
    const DAY_MS: i64 = 86_400_000;
    if period_ms <= 0 {
        return 0;
    }
    let week = 7 * DAY_MS;
    if period_ms == week {
        return week - (now - FIRST_MONDAY_MS).rem_euclid(week);
    }
    period_ms - now.rem_euclid(period_ms)
}

/// Formats the time until the candle close (`"04:59"`, `"1:02:03"`, `"2d 05:13"` on a weekly
/// candle).
///
/// # Examples
///
/// ```
/// use chartui::app::fmt_countdown;
/// assert_eq!(fmt_countdown(299_000, 300_000), "04:59");
/// assert_eq!(fmt_countdown(2 * 86_400_000 + 7_200_000, 7 * 86_400_000), "2d 02:00");
/// ```
#[must_use]
pub fn fmt_countdown(ms: i64, period_ms: i64) -> String {
    if period_ms <= 1_000 {
        return format!("{:.1}s", ms.clamp(0, period_ms) as f64 / 1000.0);
    }
    let ms = ms.max(0);
    // Weekly candle: days + hour:minute; the hour:minute:second format saturates at 100 hours
    let days = ms / 86_400_000;
    if days > 0 {
        let rem = ms % 86_400_000 / 1000;
        // Day abbreviation follows the language: `2g 02:00` / `2d 02:00`
        let day = if crate::i18n::lang() == crate::i18n::Lang::En {
            "d"
        } else {
            "g"
        };
        return format!("{days}{day} {:02}:{:02}", rem / 3600, rem % 3600 / 60);
    }
    let s = (ms / 1000).clamp(0, 359_999);
    let (h, rem) = (s / 3600, s % 3600);
    let (m, sec) = (rem / 60, rem % 60);
    if h > 0 {
        format!("{h}:{m:02}:{sec:02}")
    } else {
        format!("{m:02}:{sec:02}")
    }
}
