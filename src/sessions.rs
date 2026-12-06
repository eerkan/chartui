//! Trading sessions: the three built-in ones (Asia, London, New York) and those of the
//! settings. Times are local to the clock of the session; New York and London follow their
//! daylight saving, computed from the rules in force: in the United States from the second
//! Sunday of March to the first Sunday of November, in the United Kingdom from the last Sunday
//! of March to the last Sunday of October.

use chrono::{Datelike, TimeZone};
use serde::{Deserialize, Serialize};

use crate::t;

/// A day in milliseconds
pub const DAY_MS: i64 = 86_400_000;

const HOUR_MS: i64 = 3_600_000;
const MINUTE_MS: i64 = 60_000;

/// Whose clock a session keeps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Zone {
    /// The clock of the machine the app runs on
    #[default]
    Local,
    /// UTC
    Utc,
    /// New York: UTC-5, UTC-4 in daylight saving time
    NewYork,
    /// London: UTC, UTC+1 in British Summer Time
    London,
}

impl Zone {
    /// The zone a settings file names (`local`, `utc`, `newyork`, `london`), in any letter case.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "local" => Some(Self::Local),
            "utc" => Some(Self::Utc),
            "newyork" => Some(Self::NewYork),
            "london" => Some(Self::London),
            _ => None,
        }
    }
    /// Offset of this clock from UTC at `utc` (Unix ms).
    #[must_use]
    pub fn offset_ms(self, utc: i64) -> i64 {
        match self {
            Self::Utc => 0,
            Self::NewYork => new_york_offset(utc),
            Self::London => london_offset(utc),
            Self::Local => chrono::Local
                .timestamp_millis_opt(utc)
                .single()
                .map_or(0, |at| i64::from(at.offset().local_minus_utc()) * 1000),
        }
    }
}

/// UTC time of the `n`-th Sunday of a month (counted from 1) at `hour` UTC. The end of time
/// for a date that does not exist.
fn nth_sunday_utc(year: i32, month: u32, n: usize, hour: i64) -> i64 {
    let Some(first) = chrono::NaiveDate::from_ymd_opt(year, month, 1) else {
        return i64::MAX / 2;
    };
    let to_sunday = i64::from(7 - first.weekday().num_days_from_sunday()) % 7;
    let day = 1 + to_sunday + 7 * n.saturating_sub(1) as i64;
    day_at_utc(year, month, day) + hour
}

/// UTC time of the last Sunday of a month at `hour` UTC.
fn last_sunday_utc(year: i32, month: u32, hour: i64) -> i64 {
    // The first of the month after this one, less one day
    let (next_year, next_month) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    let Some(first_after) = chrono::NaiveDate::from_ymd_opt(next_year, next_month, 1) else {
        return i64::MAX / 2;
    };
    let last = first_after - chrono::Duration::days(1);
    day_at_utc(
        year,
        month,
        i64::from(last.day() - last.weekday().num_days_from_sunday()),
    ) + hour
}

/// Midnight UTC of a day of a month; the end of time for a date that does not exist.
fn day_at_utc(year: i32, month: u32, day: i64) -> i64 {
    u32::try_from(day)
        .ok()
        .and_then(|d| chrono::NaiveDate::from_ymd_opt(year, month, d))
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .map_or(i64::MAX / 2, |d| d.and_utc().timestamp_millis())
}

/// Eastern Time's offset from UTC: -5 hours, -4 in daylight saving time (from the second Sunday
/// of March at 02:00 local to the first Sunday of November at 02:00 local).
fn new_york_offset(utc: i64) -> i64 {
    let year = chrono::DateTime::from_timestamp_millis(utc).map_or(1970, |at| at.year());
    // 02:00 Eastern is 07:00 UTC before the change and 06:00 UTC after it
    let from = nth_sunday_utc(year, 3, 2, 7 * HOUR_MS);
    let until = nth_sunday_utc(year, 11, 1, 6 * HOUR_MS);
    if utc >= from && utc < until {
        -4 * HOUR_MS
    } else {
        -5 * HOUR_MS
    }
}

/// London's offset from UTC: none, +1 hour in British Summer Time (from the last Sunday of
/// March at 01:00 UTC to the last Sunday of October at 01:00 UTC).
fn london_offset(utc: i64) -> i64 {
    let year = chrono::DateTime::from_timestamp_millis(utc).map_or(1970, |at| at.year());
    let from = last_sunday_utc(year, 3, HOUR_MS);
    let until = last_sunday_utc(year, 10, HOUR_MS);
    i64::from(utc >= from && utc < until) * HOUR_MS
}

/// A trading session: from `start` to `end`, counted from the midnight of its clock. A session
/// may run over midnight; it belongs to the day it opened.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    /// Short name written where the session opens (`LDN`): 1 to 8 ASCII letters or digits
    pub name: String,
    /// Minutes after local midnight
    pub start_min: u32,
    /// Minutes after local midnight (1440 is the next midnight)
    pub end_min: u32,
    /// Whose clock
    pub zone: Zone,
}

impl Session {
    /// The sessions that are always there: Asia 00:00-08:00 UTC, London 08:00-16:30 and
    /// New York 09:30-17:00 on their own clocks.
    #[must_use]
    pub fn built_ins() -> [Self; 3] {
        [
            Self::new(t!("ASIA"), 0, 8 * 60, Zone::Utc),
            Self::new("LDN", 8 * 60, 16 * 60 + 30, Zone::London),
            Self::new("NY", 9 * 60 + 30, 17 * 60, Zone::NewYork),
        ]
    }
    /// A session with its name as it will be shown.
    #[must_use]
    pub fn new(name: impl Into<String>, start_min: u32, end_min: u32, zone: Zone) -> Self {
        Self {
            name: name.into(),
            start_min,
            end_min,
            zone,
        }
    }
    /// `[open, close)` in UTC (Unix ms) of the session instance around `t`: the one that is on
    /// at `t`, or that opens later on the local day of `t`. For a session over midnight before
    /// it opens, it is the one of the day before.
    #[must_use]
    pub fn instance(&self, t: i64) -> (i64, i64) {
        let now_offset = self.zone.offset_ms(t);
        // Saturating throughout: a time at the end of the range is answered, not feared
        let local = t.saturating_add(now_offset);
        let midnight = local.div_euclid(DAY_MS).saturating_mul(DAY_MS);
        let (start, end) = (
            i64::from(self.start_min) * MINUTE_MS,
            i64::from(self.end_min) * MINUTE_MS,
        );
        let over_midnight = start > end;
        let (from, until) = match (over_midnight, local.rem_euclid(DAY_MS) < end) {
            // Before it closes: last evening's session
            (true, true) => (
                midnight.saturating_sub(DAY_MS).saturating_add(start),
                midnight.saturating_add(end),
            ),
            // It closes in the morning and opens again tonight
            (true, false) => (
                midnight.saturating_add(start),
                midnight.saturating_add(DAY_MS).saturating_add(end),
            ),
            (false, _) => (midnight.saturating_add(start), midnight.saturating_add(end)),
        };
        // Each edge is read on the clock that is in force there
        (
            from.saturating_sub(self.zone.offset_ms(from.saturating_sub(now_offset))),
            until.saturating_sub(self.zone.offset_ms(until.saturating_sub(now_offset))),
        )
    }
    /// Tag of one of the session's levels: its first two letters or digits and `H` or `L`.
    #[must_use]
    pub fn level_tag(&self, kind: char) -> String {
        let mut tag: String = self.name.chars().take(2).collect();
        tag.push(kind);
        tag
    }
}

/// A session of the settings (`[[sessions]]`): `name`, `start`, `end` (`"09:00"`) and the
/// `zone` of its clock (`local`, the default, `utc`, `newyork` or `london`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSetting {
    /// Short name shown where the session opens
    pub name: String,
    /// Opening time of the day
    pub start: String,
    /// Closing time of the day
    pub end: String,
    /// Whose clock
    #[serde(default)]
    pub zone: Zone,
}

impl SessionSetting {
    /// The session, when the settings are valid: a name of 1 to 8 ASCII capital letters or
    /// digits, times of the day written as `HH:MM` (up to `24:00`), and a session that is not
    /// empty.
    #[must_use]
    pub fn session(&self) -> Option<Session> {
        let name = self.name.trim();
        let valid_name = !name.is_empty()
            && name.len() <= 8
            && name
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit());
        let (start_min, end_min) = (clock_minutes(&self.start)?, clock_minutes(&self.end)?);
        (valid_name && start_min != end_min).then(|| Session {
            name: name.to_string(),
            start_min,
            end_min,
            zone: self.zone,
        })
    }
}

/// Minutes after midnight of a clock time written as `H:MM` or `HH:MM` (up to `24:00`).
fn clock_minutes(text: &str) -> Option<u32> {
    let (hours, minutes) = text.trim().split_once(':')?;
    if minutes.len() != 2 || !(1..=2).contains(&hours.len()) {
        return None;
    }
    let (hours, minutes): (u32, u32) = (hours.parse().ok()?, minutes.parse().ok()?);
    (minutes < 60 && hours * 60 + minutes <= 24 * 60).then_some(hours * 60 + minutes)
}

/// The settings that show `sessions`, written back as they are read.
#[must_use]
pub fn settings_of(sessions: &[Session]) -> Vec<SessionSetting> {
    sessions
        .iter()
        .map(|s| SessionSetting {
            name: s.name.clone(),
            start: clock_text(s.start_min),
            end: clock_text(s.end_min),
            zone: s.zone,
        })
        .collect()
}

/// A time of the day as `HH:MM`.
fn clock_text(minutes: u32) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}
