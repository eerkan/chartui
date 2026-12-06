//! Time axis: label selection and clock formats.

use chrono::{Local, TimeZone, Timelike};

use crate::app::Candle;

pub(super) const DAY_MS: i64 = 86_400_000;

pub(super) const HOUR_MS: i64 = 3_600_000;

/// Minimum columns left between two time labels.
const MIN_LABEL_COLS: i64 = 12;

/// Round durations (minutes): a union of the steps in the standard timeframe tables. Non-standard
/// timeframes (candles aggregated by zooming) pick their label step from this list.
const NICE_STEPS_MIN: [i64; 14] = [
    15, 30, 60, 120, 180, 240, 360, 480, 720, 1440, 2880, 4320, 7200, 10_080,
];

fn fmt_local(ms: i64, pattern: &str) -> Option<String> {
    Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|d| d.format(pattern).to_string())
}

/// Possible label-step multiples of the timeframe on standard timeframes (small to large).
const fn standard_mults(tf_ms: i64) -> Option<&'static [i64]> {
    Some(match tf_ms {
        1_000 => &[5, 10, 15, 30, 60, 120, 300, 600],
        60_000 => &[1, 2, 5, 10, 15, 30, 60, 120, 240, 480, 1440],
        300_000 => &[1, 3, 6, 12, 24, 48, 96, 288],
        900_000 => &[1, 2, 4, 8, 16, 32, 48, 96, 192],
        1_800_000 => &[1, 2, 4, 8, 16, 48, 96],
        3_600_000 => &[1, 2, 3, 4, 6, 12, 24, 72, 168],
        14_400_000 => &[1, 3, 6, 18, 42, 84],
        86_400_000 => &[1, 2, 5, 7, 14, 30],
        _ => return None,
    })
}

/// Time axis label step (ms): the smallest step that leaves at least [`MIN_LABEL_COLS`] columns
/// per label. On standard timeframes this is a customary multiple of the timeframe. On other
/// timeframes (candles aggregated by zooming: 8 minutes, 12 hours …) the smallest round duration
/// that is a multiple of the timeframe is chosen; otherwise labels fall to an exact multiple of
/// the timeframe.
fn label_step(tf_ms: i64, pitch: i64) -> i64 {
    if let Some(mults) = standard_mults(tf_ms) {
        let mult = mults
            .iter()
            .copied()
            .find(|m| m * pitch >= MIN_LABEL_COLS)
            .unwrap_or(mults[mults.len() - 1]);
        return mult * tf_ms;
    }
    // `MIN_LABEL_COLS / pitch` is rounded up: (a + b - 1) / b
    let per_label = (MIN_LABEL_COLS + pitch.max(1) - 1) / pitch.max(1);
    let min = per_label.saturating_mul(tf_ms);
    NICE_STEPS_MIN
        .iter()
        .map(|m| m * 60_000)
        .find(|s| *s >= min && s % tf_ms == 0)
        .unwrap_or(min)
}

/// Time axis labels: relative index within the window and text. The spacing is chosen from the
/// timeframe and candle width so that labels do not overlap.
#[must_use]
pub fn time_ticks(
    candles: &[Candle],
    start: usize,
    n: usize,
    tf_ms: i64,
    pitch: usize,
) -> Vec<(usize, String)> {
    let pitch = pitch.max(1) as i64;
    let step = label_step(tf_ms.max(1), pitch);

    let mut out = Vec::new();
    for i in 0..n {
        let Some(c) = candles.get(start + i) else {
            break;
        };
        // Labels align with time, not with the array index: as new candles arrive or the window
        // pans, labels do not jump to other candles. Sub-day steps align to UTC hours, day steps
        // align to Monday (the day weekly candles open).
        let aligned = if step >= DAY_MS {
            (c.open_time - crate::app::FIRST_MONDAY_MS).rem_euclid(step) == 0
        } else {
            c.open_time.rem_euclid(step) == 0
        };
        if !aligned {
            continue;
        }
        let Some(d) = Local.timestamp_millis_opt(c.open_time).single() else {
            continue;
        };
        let text = if step >= DAY_MS || (step >= 3_600_000 && d.hour() == 0 && d.minute() == 0) {
            d.format(crate::app::date_pattern()).to_string()
        } else if tf_ms < 60_000 {
            d.format("%H:%M:%S").to_string()
        } else {
            d.format("%H:%M").to_string()
        };
        out.push((i, text));
    }
    out
}

/// Time axis labels of a price-based chart (Renko, Line Break, Kagi): relative index within
/// the window and text. Its columns are not evenly spaced in time, so every `k`-th column of
/// the whole chart is labelled with the time of its own unit; `k` leaves at least
/// minimum of columns between two labels. The first labelled column of each day carries
/// the date instead of the time. The clock labels come first in the list: the axis never writes
/// a label over another one, so a plot too narrow for both keeps the times.
#[must_use]
pub fn price_ticks(
    candles: &[Candle],
    start: usize,
    n: usize,
    tf_ms: i64,
    pitch: usize,
) -> Vec<(usize, String)> {
    let pitch = pitch.max(1) as i64;
    // A label with seconds is wider: (a + b - 1) / b
    let need = if tf_ms < 60_000 { 10 } else { MIN_LABEL_COLS };
    let step = ((need + pitch - 1) / pitch).max(1) as usize;
    let at = |idx: usize| {
        candles
            .get(idx)
            .and_then(|c| Local.timestamp_millis_opt(c.open_time).single())
    };

    let (mut out, mut dated) = (Vec::new(), Vec::new());
    for i in 0..n {
        let idx = start + i;
        if !idx.is_multiple_of(step) {
            continue;
        }
        let Some(d) = at(idx) else {
            break;
        };
        let previous = (idx >= step).then(|| at(idx - step)).flatten();
        if previous.is_none_or(|p| p.date_naive() != d.date_naive()) {
            dated.push((i, d.format(crate::app::date_pattern()).to_string()));
        } else {
            let pattern = if tf_ms < 60_000 { "%H:%M:%S" } else { "%H:%M" };
            out.push((i, d.format(pattern).to_string()));
        }
    }
    out.extend(dated);
    out
}

/// Formats the time label per timeframe (1m and below hour:minute:second, 1d and above date).
#[must_use]
pub fn fmt_time_tag(ms: i64, tf_ms: i64) -> String {
    // Date formats follow the language: `dd.mm hh:mm` / `05 Dec 14:30`, `dd.mm.yy` / `2026-12-05`
    let pattern = if tf_ms <= 60_000 {
        "%H:%M:%S"
    } else if tf_ms >= DAY_MS {
        crate::app::full_date_pattern()
    } else {
        crate::app::date_time_pattern()
    };
    fmt_local(ms, pattern).unwrap_or_default()
}

/// Local clock label (`dd.mm hh:mm`); for data not tied to the candle axis, such as the OI series
pub(super) fn fmt_clock(ms: i64) -> String {
    fmt_local(ms, crate::app::date_time_pattern()).unwrap_or_default()
}
