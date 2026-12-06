//! The last stage of time zooming: merging multiple candles into one column.
//!
//! Single-column candles put one candle per column at the widest view; on a 1m chart that is two
//! and a half hours on a wide terminal. To zoom out further, consecutive candles are merged into
//! one candle in hour-aligned units (e.g. 1m candles in groups of 5), and the chart engine draws
//! these merged candles. Since indicators, drawing, and the time axis are always computed over
//! the same series inside the engine, this file only performs the translation between the raw
//! series and the drawing.
//!
//! When merging is off (`agg == 1`), the shown array is the series itself and every index is the
//! same as in the raw series: the other stages of zooming work without this module.
//!
//! The price-based charts (Renko, Line Break, Kagi) use the same interface from the outside: the
//! shown array is the units built from the raw candles ([`crate::indicators::bricks`]), and the
//! window position counts units there instead of raw candles.

use crate::chart::nice_step;
use crate::indicators::atr;
use crate::indicators::bricks::{ANCHOR_MS, build_from, newest_forming};
use crate::num::is_pos_finite;
use crate::t;
use std::borrow::Cow;

use super::fmt_duration;
use super::market::Candle;
use super::timeframe::TIMEFRAMES;
use super::units::UnitSize;
use super::view::{MAX_PITCH, MIN_PITCH, Ruler, ZoomAnchor};
use super::{App, Severity, candles_that_fit, now_ms};

/// Distance between the closed candles the automatic unit size falls back to when the series
/// holds no candle on a time boundary (in candles).
const SIZE_EVERY: usize = 100;

/// Merge steps per timeframe (in zoom-out order): how many consecutive candles fit in one column.
///
/// The steps are chosen so that merged candle opens stay hour-aligned (2, 3, 5, 8 … minutes on
/// 1m) and the time axis can be labeled with round steps. There is no merging on the 1s, 1d and
/// 1w timeframes: the 1s series is short, and day and week candles already span a wide range.
#[must_use]
pub const fn merge_steps(tf_ms: i64) -> &'static [usize] {
    match tf_ms {
        14_400_000 => &[2, 3, 6],
        3_600_000 => &[2, 3, 4, 6, 8, 12, 24],
        1_800_000 => &[2, 4, 8, 16, 24],
        900_000 => &[2, 4, 8, 16, 32],
        300_000 => &[2, 3, 4, 6, 12, 24],
        60_000 => &[2, 3, 5, 8, 12, 20, 30, 60],
        _ => &[],
    }
}

/// Position, among the `(first, last)` raw candle spans, of the one containing raw candle `idx`.
fn span_of(spans: &[(usize, usize)], idx: usize) -> Option<usize> {
    let i = spans.partition_point(|&(_, last)| last < idx);
    (spans.get(i).is_some_and(|s| s.0 <= idx)).then_some(i)
}

/// Position of raw candle `idx` in the shown array. If the span list is empty (merging off),
/// the indexes are identical.
fn shown_index(spans: &[(usize, usize)], idx: usize) -> i64 {
    if spans.is_empty() {
        idx as i64
    } else {
        span_of(spans, idx).unwrap_or(0) as i64
    }
}

/// First and last raw candles of the shown candle `m`.
fn raw_bounds(spans: &[(usize, usize)], m: usize) -> (usize, usize) {
    if spans.is_empty() {
        (m, m)
    } else {
        spans.get(m).copied().unwrap_or((0, 0))
    }
}

/// Merges the raw series into units of `period_ms` length, aligned to the start of UTC; each unit
/// becomes one candle (first value = open, last = close, in-between values merged, volumes
/// summed). The merged candle's open time is the unit start; this keeps the time axis labels
/// aligned. Units holding no candles in gaps are not produced: the chart is index-based and never
/// opens an empty column.
fn merge(candles: &[Candle], period_ms: i64) -> (Vec<Candle>, Vec<(usize, usize)>) {
    let mut merged: Vec<Candle> = Vec::new();
    let mut spans: Vec<(usize, usize)> = Vec::new();
    for (i, c) in candles.iter().enumerate() {
        let unit = c.open_time.div_euclid(period_ms);
        if let (Some(last), Some((_, end))) = (merged.last_mut(), spans.last_mut())
            && candles[*end].open_time.div_euclid(period_ms) == unit
        {
            *end = i;
            last.high = last.high.max(c.high);
            last.low = last.low.min(c.low);
            last.close = c.close;
            last.volume += c.volume;
            last.buy_volume += c.buy_volume;
            last.quote_volume += c.quote_volume;
            last.trades += c.trades;
        } else {
            merged.push(Candle {
                open_time: unit * period_ms,
                ..*c
            });
            spans.push((i, i));
        }
    }
    (merged, spans)
}

/// Closed candles behind the automatic target of a volume bar.
const VOLUME_LOOKBACK: usize = 20;

/// The automatic unit size of a series is this many times the mean volume of a candle.
const VOLUME_FACTOR: f64 = 10.0;

/// Index of the closed candle the automatic unit size is read at: the newest one that opens on
/// a multiple of four hours (of six candles when the candles are longer than that allows), or
/// every hundredth closed candle in a series without one.
fn size_candle(candles: &[Candle], tf_ms: i64) -> Option<usize> {
    let closed = candles.len().saturating_sub(1);
    let every = ANCHOR_MS.max(6 * tf_ms.max(1));
    (closed > 0).then(|| {
        candles[..closed]
            .iter()
            .rposition(|c| c.open_time.rem_euclid(every) == 0)
            .unwrap_or_else(|| (closed.saturating_sub(1) / SIZE_EVERY) * SIZE_EVERY)
    })
}

/// Automatic target of a volume bar: ten times the mean volume of the last `VOLUME_LOOKBACK`
/// closed candles before the candle the unit size is read at (see [`unit_size`]), rounded to a
/// round number. Without a usable volume the target is `1`.
#[must_use]
pub fn volume_target(candles: &[Candle], tf_ms: i64) -> f64 {
    let Some(at) = size_candle(candles, tf_ms) else {
        return 1.0;
    };
    let slice = &candles[at.saturating_sub(VOLUME_LOOKBACK - 1)..=at];
    let (sum, n) = slice.iter().fold((0.0, 0usize), |(sum, n), c| {
        if c.volume.is_finite() && c.volume > 0.0 {
            (sum + c.volume, n + 1)
        } else {
            (sum, n)
        }
    });
    let mean = if n > 0 { sum / n as f64 } else { 0.0 };
    if is_pos_finite(mean) {
        nice_step(mean * VOLUME_FACTOR)
    } else {
        1.0
    }
}

/// Automatic size of one unit of a price-based chart: the ATR of the series rounded to a round
/// number. The ATR is not read at the newest candle but at the newest closed candle that opens
/// on a multiple of four hours (of six candles when the candles are longer than that allows):
/// such a candle appears only every few hours, so the size stays put while candles arrive or are
/// trimmed from the front, and the units do not change under the live data. A series without
/// such a candle reads the ATR at every hundredth closed candle; one too short for the ATR uses
/// a twentieth of its range, and without a range a hundredth of its last price.
#[must_use]
pub fn unit_size(candles: &[Candle], period: usize, tf_ms: i64) -> f64 {
    let period = period.max(1);
    let closed = candles.len().saturating_sub(1);
    let at = size_candle(candles, tf_ms).unwrap_or(0);
    let measured = if closed >= period {
        let at = at.max(period - 1).min(closed - 1);
        atr(&candles[..=at], period)
            .into_iter()
            .flatten()
            .next_back()
    } else {
        None
    };
    let size = measured.filter(|a| is_pos_finite(*a)).unwrap_or_else(|| {
        let (lo, hi) = candles
            .iter()
            .filter(|c| c.high.is_finite() && c.low.is_finite())
            .fold((f64::MAX, f64::MIN), |(lo, hi), c| {
                (lo.min(c.low), hi.max(c.high))
            });
        let last = candles.last().map_or(0.0, |c| c.close);
        if hi > lo {
            (hi - lo) / 20.0
        } else if last > 0.0 {
            last / 100.0
        } else {
            1.0
        }
    });
    if is_pos_finite(size) {
        nice_step(size)
    } else {
        1.0
    }
}

/// The candles a pane shows in its drawing, plus the window position.
///
/// With merging off, this is the series itself and every index is the same as in the raw series.
/// On a price-based chart it holds the units and their raw candles.
#[derive(Debug)]
pub struct Shown<'a> {
    candles: Cow<'a, [Candle]>,
    /// (First, last) raw candles of each merged candle; empty when merging is off
    spans: Vec<(usize, usize)>,
    /// Distance from the right edge (in shown candles); `0` = live edge
    offset: usize,
    /// Number of raw candles merged into one column; `1` = merging off
    agg: usize,
    /// The newest candle is still forming at the live edge
    forming: bool,
}

/// Whether the candle that opens at `open_time` is still forming: its period of `span_ms` is not
/// over yet.
fn still_open(open_time: i64, span_ms: i64) -> bool {
    open_time.saturating_add(span_ms.max(0)) > now_ms()
}

impl Shown<'_> {
    /// The candles shown in the drawing.
    #[must_use]
    pub fn candles(&self) -> &[Candle] {
        &self.candles
    }
    /// Number of raw candles merged into one column; `1` = merging off.
    #[must_use]
    pub const fn agg(&self) -> usize {
        self.agg
    }
    /// Distance from the right edge (in shown candles); `0` = live edge.
    #[must_use]
    pub const fn offset(&self) -> usize {
        self.offset
    }
    /// Whether the newest candle is still forming: its period is not over, or the last range
    /// bar or volume bar has not reached its size. A backtest leaves it out.
    #[must_use]
    pub const fn forming(&self) -> bool {
        self.forming
    }
    /// Position of raw candle `idx` in the shown array.
    pub fn of_raw(&self, idx: usize) -> Option<usize> {
        if self.spans.is_empty() {
            return (idx < self.candles.len()).then_some(idx);
        }
        span_of(&self.spans, idx)
    }
    /// First raw candle of the shown candle `idx`.
    pub fn raw_of(&self, idx: usize) -> Option<usize> {
        self.raw_span(idx).map(|s| s.0)
    }
    /// `(First, last)` raw candles of the shown candle `idx`.
    pub fn raw_span(&self, idx: usize) -> Option<(usize, usize)> {
        if self.spans.is_empty() {
            return (idx < self.candles.len()).then_some((idx, idx));
        }
        self.spans.get(idx).copied()
    }
}

// ----------------------------------------------------------------------------
impl App {
    /// Valid merge step for timeframe `tf`: `1` if the user's choice is not defined for that
    /// timeframe (panes on other timeframes in a multi-pane layout), and always `1` on a
    /// price-based chart, which shows one unit per column.
    pub(crate) fn agg_for(&self, tf: usize) -> usize {
        if self.view.chart_mode.price_chart().is_some() {
            return 1;
        }
        let agg = self.view.agg;
        if merge_steps(TIMEFRAMES[tf].ms).contains(&agg) {
            agg
        } else {
            1
        }
    }

    /// Valid merge step for the selected series (`1` = off).
    #[must_use]
    pub fn agg(&self) -> usize {
        self.agg_for(self.timeframe)
    }

    /// The series of symbol `sym` on timeframe `tf` as shown in the drawing. The window position
    /// is measured in shown candles; geometry is computed from this array and `offset`.
    #[must_use]
    pub fn shown_for(&self, sym: usize, tf: usize) -> Shown<'_> {
        self.shown_with(sym, tf, self.agg_for(tf))
    }

    fn shown_with(&self, sym: usize, tf: usize, agg: usize) -> Shown<'_> {
        let empty: &[Candle] = &[];
        let candles = self.series(sym, tf).map_or(empty, |s| s.candles.as_slice());
        // A replay ends the series at its candle
        let candles = self.replay_cut(candles);
        if let Some(chart) = self.view.chart_mode.price_chart() {
            // Line Break takes no size; any positive one does for it
            let size = self
                .unit_size_for(sym, tf, chart)
                .map_or(1.0, UnitSize::get);
            let built = build_from(candles, chart, size, self.anchor_start(sym, tf));
            let offset = self.view.offset.min(built.units.len().saturating_sub(1));
            return Shown {
                forming: newest_forming(&built, chart, size),
                candles: Cow::Owned(built.units),
                spans: built.spans,
                offset,
                agg: 1,
            };
        }
        let span_ms = i64::try_from(agg).unwrap_or(i64::MAX) * TIMEFRAMES[tf].ms;
        let forming = candles
            .last()
            .is_some_and(|c| still_open(c.open_time, span_ms));
        if agg <= 1 || candles.is_empty() {
            let offset = self.view.offset.min(candles.len().saturating_sub(1));
            return Shown {
                candles: Cow::Borrowed(candles),
                spans: Vec::new(),
                offset,
                agg: 1,
                forming,
            };
        }
        let (merged, spans) = merge(candles, agg as i64 * TIMEFRAMES[tf].ms);
        let right_raw = candles.len() - 1 - self.view.offset.min(candles.len() - 1);
        let offset = merged
            .len()
            .saturating_sub(1)
            .saturating_sub(shown_index(&spans, right_raw).max(0) as usize);
        Shown {
            candles: Cow::Owned(merged),
            spans,
            offset,
            agg,
            forming,
        }
    }

    /// The selected series as shown in the drawing.
    #[must_use]
    pub fn shown(&self) -> Shown<'_> {
        self.shown_for(self.symbol, self.timeframe)
    }

    /// Converts the two ruler ends into indexes of the shown (merged) candles. If either end is
    /// outside the series, the ruler is not drawn; the indexes stay in the raw series, because
    /// zooming rebuilds the shown array.
    pub(crate) fn ruler_in_shown(&self, sym: usize, tf: usize) -> Option<Ruler> {
        let r = self.view.ruler?;
        let shown = self.shown_for(sym, tf);
        Some(Ruler {
            anchor_idx: shown.of_raw(r.anchor_idx)?,
            current_idx: shown.of_raw(r.current_idx)?,
            ..r
        })
    }

    /// Takes a single step in the time zoom (`out` = zoom out). The candle width first shrinks
    /// from 14 to 1, then multiple candles are merged into one column; zooming in follows this in
    /// reverse. If the whole series already fits on screen, there is no zoom-out by merging.
    ///
    /// The time under the cursor stays in place: `from_right` is the column's distance from the
    /// right edge of the plot area (`0` = last column); with `None`, the anchor is the right edge
    /// at the live end (`offset == 0`), otherwise the middle of the window. Consecutive steps
    /// reuse the previous step's exact time in the same column ([`ZoomAnchor`]); if the candle
    /// under the cursor no longer contains that time, the anchor is read again. The window cannot
    /// move past the live end: there the last candle stays at the right edge.
    pub(super) fn zoom_step(&mut self, out: bool, from_right: Option<u16>, plot_w: u16) {
        let total = self.raw_total();
        if plot_w == 0 || total == 0 {
            return;
        }
        let tf_ms = self.tf().ms;
        // A price-based chart has one unit per column and does not merge
        let price = self.view.chart_mode.price_chart();
        let steps: &[usize] = if price.is_some() {
            &[]
        } else {
            merge_steps(tf_ms)
        };
        let (pitch, agg) = (self.view.pitch, self.agg());
        let (new_pitch, new_agg) = if !out {
            if agg > 1 {
                (
                    MIN_PITCH,
                    steps.iter().rev().find(|s| **s < agg).copied().unwrap_or(1),
                )
            } else if pitch < MAX_PITCH {
                (pitch + 1, 1)
            } else {
                return;
            }
        } else if pitch > MIN_PITCH {
            (pitch - 1, 1)
        } else if let Some(next) = steps.iter().find(|s| **s > agg) {
            (MIN_PITCH, *next)
        } else {
            return;
        };

        let sym = self.symbol;
        let tf = self.timeframe;
        let old = self.shown_with(sym, tf, agg);
        // Nothing to keep in place on a price-based chart that has formed no two units yet
        if price.is_some() && old.candles.len() < 2 {
            return;
        }
        let new = self.shown_with(sym, tf, new_agg);
        // Cannot zoom out further if the whole series already fits at the new merge step
        if out && new_agg != agg && new.candles.len() <= candles_that_fit(plot_w, new_pitch) {
            return;
        }

        // The window's right edge as a raw candle; on a price-based chart the offset counts units
        let right_raw = if price.is_some() {
            let last = old
                .candles
                .len()
                .saturating_sub(1)
                .saturating_sub(self.view.offset);
            raw_bounds(&old.spans, last).1
        } else {
            total - 1 - self.view.offset.min(total - 1)
        };
        let old_len = old.candles.len() as i64;
        let new_len = new.candles.len() as i64;
        let right_m = shown_index(&old.spans, right_raw);
        let q = i64::from(from_right.unwrap_or(if self.view.offset == 0 { 0 } else { plot_w / 2 }));
        // The columns kept free at the right edge (the Ichimoku cloud ahead) hold no candle:
        // for the window that is drawn now the cursor counts from the last candle's column
        let free = i64::from(crate::chart::future_cols(plot_w, pitch, &self.view));
        let over = (q - free).max(0);
        // The cursor column counts at its middle (`q + 0.5`) and marks the drawn candle `j`
        // candles from the right edge, which must sit over the same point at the new width.
        let drawn = candles_that_fit(plot_w, pitch) as i64 - 1;
        let j_old = ((2 * over + 1) / (2 * pitch as i64))
            .min(drawn)
            .min(right_m);
        // The anchor is the time of the unit under the cursor. At the live end, if the window's
        // last unit contains the newest candle, the anchor is that newest candle so the latest
        // candles do not fall off screen when zooming in. If the previous step started in the same
        // column and its time still falls within this unit, the exact time is preserved.
        let unit = (right_m - j_old) as usize;
        // Its time range: one timeframe for a (merged) candle, the raw candles behind it for a
        // unit of a price-based chart
        let (from, until) = if price.is_some() {
            let (first, last) = raw_bounds(&old.spans, unit);
            (
                self.cur().candles[first].open_time,
                self.cur().candles[last].open_time + tf_ms,
            )
        } else {
            let from = old.candles.get(unit).map_or(0, |c| c.open_time);
            (from, from + agg as i64 * tf_ms)
        };
        let stored = self
            .view
            .zoom_anchor
            .filter(|a| a.column == from_right && a.time >= from && a.time < until);
        let anchor_time = stored.map_or(
            if price.is_none() && self.view.offset == 0 && unit as i64 + 1 == old_len {
                self.cur().candles[total - 1].open_time
            } else {
                self.cur().candles[raw_bounds(&old.spans, unit).0].open_time
            },
            |a| a.time,
        );
        let anchor_raw = self
            .cur()
            .candles
            .partition_point(|c| c.open_time < anchor_time)
            .min(total - 1);
        let anchor_m = shown_index(&new.spans, anchor_raw);
        let j_new = ((2 * q + 1) / (2 * new_pitch as i64))
            .min(candles_that_fit(plot_w, new_pitch) as i64 - 1);
        // New right edge: `j_new` candles right of the anchor candle; never past the last one
        let new_right_m = (anchor_m + j_new).min(new_len - 1);
        let new_right_raw = raw_bounds(&new.spans, new_right_m.max(0) as usize).1;

        let merged_changed = new_agg != agg;
        self.view.zoom_anchor = Some(ZoomAnchor {
            time: anchor_time,
            column: from_right,
        });
        self.view.pitch = new_pitch;
        self.view.agg = new_agg;
        self.view.visible = candles_that_fit(plot_w, new_pitch).saturating_mul(new_agg);
        if price.is_some() {
            // The offset counts units on a price-based chart
            self.set_offset(new_len - 1 - new_right_m.max(0));
        } else {
            self.set_offset(total as i64 - 1 - new_right_raw as i64);
        }
        if merged_changed {
            self.toast(
                Severity::Info,
                if new_agg > 1 {
                    t!(
                        "Wide view: {} candles per column ({})",
                        new_agg,
                        fmt_duration(new_agg as i64 * tf_ms)
                    )
                } else {
                    t!("Candles shown one by one").to_string()
                },
            );
        }
    }
}
