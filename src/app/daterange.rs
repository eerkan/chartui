//! Date range: parsing a date/time written in local time, planning a range onto a timeframe and
//! formatting. The range is the historical window a series shows instead of live data (see
//! [`super::Series::range`]).

use crate::app::full_date_pattern;
use crate::t;
use chrono::{Datelike, Local, LocalResult, NaiveDate, NaiveDateTime, NaiveTime, TimeZone};

use super::market::KLINE_CAP;
use super::timeframe::{TF_1S, TIMEFRAMES};

const SECOND_MS: i64 = 1_000;
const MINUTE_MS: i64 = 60_000;
const HOUR_MS: i64 = 3_600_000;
const DAY_MS: i64 = 86_400_000;

/// A range is expected to yield at least this many candles in the current timeframe; with fewer, a
/// finer timeframe is used.
const MIN_RANGE_CANDLES: usize = 3;

/// A parsed date. `ms` is the start of the local day; `date_only` says that only a date was typed,
/// so the end field can be taken to the end of the day and the start field to its beginning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParsedDate {
    /// Timestamp (Unix ms, from local time)
    pub ms: i64,
    /// Only a date was entered (no time)
    pub date_only: bool,
}

/// Converts a local date-time into a timestamp. When the same local time occurs twice during a DST
/// change, the first one is taken; a time that does not exist on the night the clock moves forward
/// stays `None`.
fn local_ms(naive: &NaiveDateTime) -> Option<i64> {
    match Local.from_local_datetime(naive) {
        LocalResult::Single(dt) => Some(dt.timestamp_millis()),
        // The same local time occurs twice during a DST change; the first one is taken
        LocalResult::Ambiguous(first, _) => Some(first.timestamp_millis()),
        LocalResult::None => None,
    }
}

fn parse_time(text: &str) -> Option<(u32, u32, u32)> {
    let nums: Vec<&str> = text.split(':').collect();
    let h = nums.first()?.parse::<u32>().ok()?;
    let m = nums.get(1).map_or(Ok(0), |v| v.parse::<u32>());
    let sec = nums.get(2).map_or(Ok(0), |v| v.parse::<u32>());
    match nums.len() {
        1 => Some((h, 0, 0)),
        2 => Some((h, m.ok()?, 0)),
        3 => Some((h, m.ok()?, sec.ok()?)),
        _ => None,
    }
}

/// Parses a date with an optional time: `2024-03-10`, `10.03.2024`, `2024-03-10 14:30`,
/// `10.03.2024 09:00:15` (`.` and `/` separators are accepted too). A four-digit number is the
/// year; when the year comes last, the day-month-year form is accepted. The time is local.
///
/// # Examples
///
/// ```
/// use tui_btc::app::parse_datetime;
/// let d = parse_datetime("2024-03-10").expect("date");
/// assert!(d.date_only);
/// assert!(parse_datetime("10.03.2024 14:30").is_some());
/// assert!(parse_datetime("2024-13-01").is_none());
/// assert!(parse_datetime("yesterday").is_none());
/// ```
///
/// `-`, `.` and `/` are accepted as separators; the year has four digits and can come first or last.
#[must_use]
pub fn parse_datetime(text: &str) -> Option<ParsedDate> {
    let mut parts = text.split_whitespace();
    let date = parts.next()?;
    let time = parts.next();
    if parts.next().is_some() {
        return None;
    }
    let normalized = date.replace(['.', '/'], "-");
    let nums: Vec<&str> = normalized.split('-').collect();
    if nums.len() != 3 {
        return None;
    }
    let (a, b, c) = (
        nums[0].parse::<i32>().ok()?,
        nums[1].parse::<i32>().ok()?,
        nums[2].parse::<i32>().ok()?,
    );
    let (y, m, d) = if a >= 1000 {
        (a, b, c)
    } else if c >= 1000 {
        (c, b, a)
    } else {
        return None;
    };
    let date = NaiveDate::from_ymd_opt(
        y,
        u32::try_from(m).ok().filter(|v| (1..=12).contains(v))?,
        u32::try_from(d).ok().filter(|v| (1..=31).contains(v))?,
    )?;
    let (hms, date_only) = match time {
        Some(t) => (parse_time(t)?, false),
        None => ((0, 0, 0), true),
    };
    let ms = local_ms(&date.and_time(NaiveTime::from_hms_opt(hms.0, hms.1, hms.2)?))?;
    Some(ParsedDate { ms, date_only })
}

/// Writes the timestamp in local time as `YYYY-MM-DD HH:MM`.
///
/// # Examples
///
/// ```
/// use tui_btc::app::fmt_datetime;
/// let text = fmt_datetime(0);
/// assert_eq!(text.len(), 16, "{text}");
/// assert_eq!(&text[4..5], "-");
/// assert_eq!(&text[10..11], " ");
/// assert_eq!(&text[13..14], ":");
/// ```
#[must_use]
pub fn fmt_datetime(ms: i64) -> String {
    Local.timestamp_millis_opt(ms).single().map_or_else(
        || "?".to_string(),
        |d| d.format("%Y-%m-%d %H:%M").to_string(),
    )
}

/// Writes the timestamp in local time: `2026-12-05` in English, `dd.mm.yyyy` in Turkish.
#[must_use]
pub fn fmt_date(ms: i64) -> String {
    Local.timestamp_millis_opt(ms).single().map_or_else(
        || "?".to_string(),
        |d| d.format(full_date_pattern()).to_string(),
    )
}

/// Writes a duration with at most two units (`"7 days 3 hours"`, `"45 minutes"`); English singular
/// and plural are told apart (`1 day`, `2 days`).
///
/// # Examples
///
/// ```
/// use tui_btc::app::fmt_span;
/// assert_eq!(fmt_span(86_400_000), "1 day");
/// assert_eq!(fmt_span(90_000), "1 minute 30 seconds");
/// ```
#[must_use]
pub fn fmt_span(ms: i64) -> String {
    let ms = ms.max(0);
    let days = ms / DAY_MS;
    if days >= 60 {
        let months = days / 30;
        return if days % 30 == 0 {
            t!("{} month{:p}", months)
        } else {
            t!("{} month{:p} {} day{:p}", months, days % 30)
        };
    }
    if days >= 1 {
        let hours = (ms % DAY_MS) / HOUR_MS;
        return if hours == 0 {
            t!("{} day{:p}", days)
        } else {
            t!("{} day{:p} {} hour{:p}", days, hours)
        };
    }
    let hours = ms / HOUR_MS;
    if hours >= 1 {
        let minutes = (ms % HOUR_MS) / MINUTE_MS;
        return if minutes == 0 {
            t!("{} hour{:p}", hours)
        } else {
            t!("{} hour{:p} {} minute{:p}", hours, minutes)
        };
    }
    let minutes = ms / MINUTE_MS;
    if minutes >= 1 {
        let seconds = (ms % MINUTE_MS) / SECOND_MS;
        return if seconds == 0 {
            t!("{} minute{:p}", minutes)
        } else {
            t!("{} minute{:p} {} second{:p}", minutes, seconds)
        };
    }
    t!("{} second{:p}", ms / SECOND_MS)
}

/// Start of the year containing the moment `now` (January 1, 00:00 in local time).
///
/// # Examples
///
/// ```
/// use tui_btc::app::year_start_ms;
/// // 2024-06-15T12:00:00Z, after the year start and within one year
/// let jan = year_start_ms(1_718_753_600_000);
/// assert!(jan < 1_718_753_600_000 && jan > 1_718_753_600_000 - 366 * 86_400_000);
/// ```
#[must_use]
pub fn year_start_ms(now: i64) -> i64 {
    let Some(dt) = Local.timestamp_millis_opt(now).single() else {
        return now;
    };
    let Some(jan) = NaiveDate::from_ymd_opt(dt.year(), 1, 1) else {
        return now;
    };
    // When midnight does not exist in local time (a day the clock jumps forward), noon is taken
    local_ms(&jan.and_hms_opt(0, 0, 0).unwrap_or_else(|| {
        jan.and_hms_opt(12, 0, 0)
            .unwrap_or_else(|| jan.and_time(NaiveTime::MIN))
    }))
    .unwrap_or(now)
}

/// Converts the start/end texts in the dialog into a time range. An empty end means "now";
/// when only a date is typed, the start gets the beginning of that day and the end the end of
/// the day (now when that lies in the future).
///
/// # Errors
///
/// Description shown to the user when the text cannot be parsed or the range is invalid.
pub fn resolve_range(start_text: &str, end_text: &str, now: i64) -> Result<(i64, i64), String> {
    let hint = t!("Format: 2024-03-10 or 2024-03-10 14:30");
    let start_text = start_text.trim();
    if start_text.is_empty() {
        return Err(t!("Start date cannot be empty").to_string());
    }
    let start = parse_datetime(start_text)
        .ok_or_else(|| t!("Could not parse start · {}", hint))?
        .ms;
    let end_text = end_text.trim();
    let end = if end_text.is_empty() {
        now
    } else {
        let d = parse_datetime(end_text).ok_or_else(|| t!("Could not parse end · {}", hint))?;
        if d.date_only {
            (d.ms + DAY_MS - 1).min(now)
        } else {
            d.ms.min(now)
        }
    };
    if start >= now {
        return Err(t!("Start cannot be in the future").to_string());
    }
    if end <= start {
        return Err(t!("End must be after start").to_string());
    }
    Ok((start, end))
}

/// Writes an integer with a thousands separator (`10080` → `"10,080"`; `"10.080"` in Turkish, the
/// interface language decides).
fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let sep = if crate::i18n::lang() == crate::i18n::Lang::Tr {
        '.'
    } else {
        ','
    };
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (k, ch) in digits.chars().enumerate() {
        if k > 0 && (digits.len() - k).is_multiple_of(3) {
            out.push(sep);
        }
        out.push(ch);
    }
    out
}

/// Writes the plan for a range on one line (`"5 days · 1h · 121 candles"`, `"10,080 candles"`).
///
/// # Examples
///
/// ```
/// use tui_btc::app::{fmt_plan, plan_range};
/// const H: i64 = 3_600_000;
/// let plan = plan_range(0, 7 * 24 * H, 3).expect("plan");
/// assert_eq!(fmt_plan(0, 7 * 24 * H, plan), "7 days · 1h · 169 candles");
/// ```
#[must_use]
pub fn fmt_plan(start_ms: i64, end_ms: i64, plan: RangePlan) -> String {
    t!(
        "{} · {} · {} candle{:p}",
        fmt_span(end_ms.saturating_sub(start_ms)),
        TIMEFRAMES[plan.tf].label,
        grouped(plan.candles)
    )
}

/// The timeframe and candle count a range is shown with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RangePlan {
    /// Timeframe of the view (`TIMEFRAMES` index)
    pub tf: usize,
    /// Approximate number of candles in the range
    pub candles: usize,
    /// Another timeframe was chosen because the current one did not fit
    pub switched: bool,
}

/// Picks the timeframe for showing a range: when the candle count exceeds the series' fit limit or
/// is nearly empty, the finest timeframe that fits the range is taken; otherwise the current
/// timeframe is kept. The 1s timeframe cannot be used for history. `None` when the range is empty
/// or fits no timeframe.
#[must_use]
pub fn plan_range(start_ms: i64, end_ms: i64, current_tf: usize) -> Option<RangePlan> {
    let span = end_ms.checked_sub(start_ms).filter(|s| *s > 0)?;
    let candles_in = |tf: usize| {
        let period = TIMEFRAMES[tf].ms;
        (span / period.max(1)) as usize + 1
    };
    let fits = |tf: usize| tf != TF_1S && candles_in(tf) <= KLINE_CAP;
    if current_tf < TIMEFRAMES.len()
        && fits(current_tf)
        && candles_in(current_tf) >= MIN_RANGE_CANDLES
    {
        return Some(RangePlan {
            tf: current_tf,
            candles: candles_in(current_tf),
            switched: false,
        });
    }
    (0..TIMEFRAMES.len())
        .filter(|&tf| fits(tf))
        .min_by_key(|&tf| TIMEFRAMES[tf].ms)
        .map(|tf| RangePlan {
            tf,
            candles: candles_in(tf),
            switched: tf != current_tf,
        })
}
