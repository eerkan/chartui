//! Price-based charts: Renko, Line Break, Kagi, Point & Figure, range bars and volume bars.
//!
//! These charts drop time: a column appears only when the price has moved enough, no matter how
//! many candles that took. A builder turns the raw candles of a series into *units* (bricks,
//! columns or moves) and, for every unit, the `(first, last)` raw candles it covers. The rest
//! of the application treats the units like the merged candles of a zoomed-out chart
//! (`App::shown`): a unit is a `Candle` without a wick (`high` and `low` are the two ends of the
//! move) whose `open_time` is the time of the raw candle that completed it, carrying the volume
//! of the candles behind it.
//!
//! Construction starts at an *anchor* candle and moves forward, so appending candles at the live
//! end never changes a unit that already exists: the chart does not repaint while the series
//! only grows. The anchor is the first candle that opens on a four-hour boundary (the first
//! candle of a series that has none): it stays put while the series slides forward with the
//! live end.
//!
//! Renko and Point & Figure are built from the highs and lows of the candles, Line Break and Kagi
//! from their closes, range bars from the path a candle is assumed to take and volume bars from
//! the volume of the candles.

use crate::app::{Candle, PriceChart};
use crate::num::{is_pos, is_pos_finite};

/// Duration that fixes the first unit: the first candle opening on a multiple of it is the anchor.
pub const ANCHOR_MS: i64 = 4 * 3_600_000;

/// Number of columns a Line Break reversal looks back at.
pub const LINE_BREAK_LINES: usize = 3;

/// Number of boxes the price has to move against a Point & Figure column for the next one.
pub const PF_REVERSAL: i64 = 3;

/// Upper bound on the units built from one series. A size far too small for the series stops here
/// instead of freezing the terminal.
pub const MAX_UNITS: usize = 20_000;

/// Relative tolerance when a price lies exactly on a brick edge.
const EDGE: f64 = 1e-9;

/// The units of a price-based chart and, for each, the `(first, last)` raw candles it covers.
#[derive(Debug, Default, PartialEq)]
pub struct Built {
    /// One entry per column of the chart, oldest first
    pub units: Vec<Candle>,
    /// Raw candles behind each unit, in the same order as `units`
    pub spans: Vec<(usize, usize)>,
}

/// Whether the newest unit of `built` is a bar that is still forming. Renko bricks, Line Break
/// lines, Kagi lines and Point & Figure columns are complete as soon as they exist; the last
/// range bar or volume bar is complete only once it reaches `size`, its range or its volume
/// target.
///
/// # Examples
///
/// ```
/// use chartui::app::{Candle, PriceChart};
/// use chartui::indicators::bricks::{Built, newest_forming};
///
/// let mut built = Built::default();
/// built.units.push(Candle { high: 103.0, low: 100.0, ..Candle::default() });
/// assert!(newest_forming(&built, PriceChart::RangeBars, 5.0));
/// built.units[0].low = 98.0;
/// assert!(!newest_forming(&built, PriceChart::RangeBars, 5.0));
/// assert!(!newest_forming(&built, PriceChart::Renko, 5.0));
/// ```
#[must_use]
pub fn newest_forming(built: &Built, chart: PriceChart, size: f64) -> bool {
    built.units.last().is_some_and(|u| match chart {
        PriceChart::RangeBars => u.high - u.low < size * (1.0 - EDGE),
        PriceChart::VolumeBars => u.volume < size * (1.0 - EDGE),
        _ => false,
    })
}

/// Index of the candle the units are built from: the first that opens on a multiple of
/// [`ANCHOR_MS`], or `0` for a series without one (or an empty series).
///
/// # Examples
///
/// ```
/// use chartui::app::Candle;
/// use chartui::indicators::bricks::anchor;
///
/// let hour = 3_600_000;
/// let at = |open_time| Candle {
///     open_time,
///     ..Candle::default()
/// };
/// assert_eq!(anchor(&[at(5 * hour), at(8 * hour), at(9 * hour)]), 1);
/// assert_eq!(anchor(&[at(5 * hour)]), 0);
/// assert_eq!(anchor(&[]), 0);
/// ```
#[must_use]
pub fn anchor(candles: &[Candle]) -> usize {
    candles
        .iter()
        .position(|c| c.open_time.rem_euclid(ANCHOR_MS) == 0)
        .unwrap_or(0)
}

/// Builds the units of `chart` from the raw `candles`, starting at their [`anchor`]. `size` is
/// the brick size (Renko), the reversal distance (Kagi), the box size (Point & Figure), the range
/// (range bars) or the volume target (volume bars); Line Break ignores it and compares with the
/// last [`LINE_BREAK_LINES`] columns.
///
/// # Examples
///
/// ```
/// use chartui::app::{Candle, PriceChart};
/// use chartui::indicators::bricks::build;
///
/// // Range bars of 5: the newest bar is still forming
/// let closes = [100.0, 103.0, 107.0, 104.0, 99.0];
/// let candles: Vec<Candle> = closes.iter().enumerate().map(|(i, &p)| Candle {
///     open_time: i as i64 * 60_000,
///     open: p,
///     high: p,
///     low: p,
///     close: p,
///     ..Candle::default()
/// }).collect();
/// let built = build(&candles, PriceChart::RangeBars, 5.0);
/// let ohlc: Vec<(f64, f64, f64, f64)> = built
///     .units
///     .iter()
///     .map(|c| (c.open, c.high, c.low, c.close))
///     .collect();
/// assert_eq!(ohlc, [(100.0, 105.0, 100.0, 105.0), (105.0, 107.0, 102.0, 102.0), (102.0, 102.0, 99.0, 99.0)]);
/// ```
#[must_use]
pub fn build(candles: &[Candle], chart: PriceChart, size: f64) -> Built {
    build_from(candles, chart, size, anchor(candles))
}

/// Builds the units of `chart` from the raw `candles` that start at index `start` (see
/// [`build`]). Nothing is built from an empty series, an invalid size, a `start` outside the
/// series or an anchor without a positive open, and a candle without positive prices forms
/// nothing.
#[must_use]
pub fn build_from(candles: &[Candle], chart: PriceChart, size: f64, start: usize) -> Built {
    if candles.is_empty() || !is_pos_finite(size) {
        return Built::default();
    }
    match chart {
        PriceChart::Renko => renko(candles, size, start),
        PriceChart::LineBreak => line_break(candles, start),
        PriceChart::Kagi => kagi(candles, size, start),
        PriceChart::PointFigure => point_figure(candles, size, start),
        PriceChart::RangeBars => range_bars(candles, size, start),
        PriceChart::VolumeBars => volume_bars(candles, size, start),
    }
}

/// The volume of a candle when it is a positive number; `0` otherwise.
fn usable_volume(v: f64) -> f64 {
    if v.is_finite() && v > 0.0 { v } else { 0.0 }
}

/// Collects the units and the raw candles they cover.
#[derive(Default)]
struct Units {
    built: Built,
    /// First raw candle that no unit covers yet
    pending: usize,
    /// Volumes of the raw candles since the last unit
    volume: f64,
    buy_volume: f64,
    quote_volume: f64,
    trades: u64,
}

impl Units {
    fn new(pending: usize) -> Self {
        Self {
            pending,
            ..Self::default()
        }
    }
    /// Notes that raw candle `c` lies behind the next unit. A volume that is not a positive
    /// number counts as none, so that the sums stay valid.
    fn see(&mut self, c: &Candle) {
        self.volume += usable_volume(c.volume);
        self.buy_volume += c.buy_volume;
        self.quote_volume += c.quote_volume;
        self.trades += c.trades;
    }
    /// Adds the unit that runs from `open` to `close`. It covers the raw candles up to `end`
    /// since the previous unit and carries their volumes; `time` is its open time.
    fn push(&mut self, end: usize, open: f64, close: f64, time: i64) {
        self.add(end, open, open.max(close), open.min(close), close, time);
    }
    /// Adds the unit `open .. close` with the wick `low .. high`; it covers the raw candles up
    /// to `end` since the previous unit and carries their volumes; `time` is its open time.
    fn add(&mut self, end: usize, open: f64, high: f64, low: f64, close: f64, time: i64) {
        self.built.spans.push((self.pending.min(end), end));
        self.built.units.push(Candle {
            open_time: time,
            open,
            close,
            high,
            low,
            volume: self.volume,
            buy_volume: self.buy_volume,
            quote_volume: self.quote_volume,
            trades: self.trades,
        });
        self.pending = end + 1;
        self.volume = 0.0;
        self.buy_volume = 0.0;
        self.quote_volume = 0.0;
        self.trades = 0;
    }
    fn full(&self) -> bool {
        self.built.units.len() >= MAX_UNITS
    }
}

/// Renko bricks. The edges lie on a grid of whole multiples of `brick` from zero, so a brick
/// always spans round prices. A brick closes one brick beyond the last brick's close when the
/// move continues; a reversal needs two bricks beyond it and then draws the first brick of the
/// new direction. A candle wide enough for both directions draws them in the direction of its
/// own close first.
fn renko(candles: &[Candle], brick: f64, start: usize) -> Built {
    let Some(first) = candles.get(start) else {
        return Built::default();
    };
    if !is_pos(first.open) {
        return Built::default();
    }
    let mut units = Units::new(start);
    // Grid line of the last brick's close, counted from zero in bricks
    let mut level: i64 = (first.open / brick + EDGE).floor() as i64;
    // Direction of the last brick: `1` up, `-1` down, `0` none yet
    let mut dir: i64 = 0;
    for (i, c) in candles.iter().enumerate().skip(start) {
        if !(is_pos(c.high) && is_pos(c.low)) {
            continue;
        }
        units.see(c);
        let mut up_first = c.close >= c.open;
        for _ in 0..2 {
            let is_up = up_first;
            up_first = !up_first;
            // Bricks the candle reaches beyond the last close, in this direction
            let room = if is_up {
                (c.high / brick + EDGE).floor() as i64 - level
            } else {
                level - (c.low / brick - EDGE).ceil() as i64
            };
            let count = if dir == 0 || is_up == (dir > 0) {
                room
            } else {
                room - 1
            };
            for _ in 0..count.max(0) {
                level += if is_up { 1 } else { -1 };
                let (open, close) = if is_up {
                    (level - 1, level)
                } else {
                    (level + 1, level)
                };
                dir = if is_up { 1 } else { -1 };
                units.push(i, open as f64 * brick, close as f64 * brick, c.open_time);
                if units.full() {
                    return units.built;
                }
            }
        }
    }
    units.built
}

/// Line Break columns: a new column at every close beyond the previous one in its direction, and
/// at a close beyond the opposite end of the last [`LINE_BREAK_LINES`] columns when the price
/// reverses. A column always opens at the previous close.
fn line_break(candles: &[Candle], start: usize) -> Built {
    let Some(first) = candles.get(start) else {
        return Built::default();
    };
    if !is_pos(first.open) {
        return Built::default();
    }
    let mut units = Units::new(start);
    // (Open, close) of the columns so far
    let mut columns: Vec<(f64, f64)> = Vec::new();
    for (i, c) in candles.iter().enumerate().skip(start) {
        let close = c.close;
        if !is_pos(close) {
            continue;
        }
        units.see(c);
        let Some(&(prev_open, prev_close)) = columns.last() else {
            // The first column runs from the anchor's open to the first close that leaves it
            if close.partial_cmp(&first.open) != Some(std::cmp::Ordering::Equal) {
                columns.push((first.open, close));
                units.push(i, first.open, close, c.open_time);
            }
            continue;
        };
        let up = prev_close >= prev_open;
        let (mut low, mut high) = (prev_close, prev_close);
        for &(open, close_of) in columns.iter().rev().take(LINE_BREAK_LINES) {
            low = low.min(open).min(close_of);
            high = high.max(open).max(close_of);
        }
        let next = if up {
            close > prev_close || close < low
        } else {
            close < prev_close || close > high
        };
        if next {
            columns.push((prev_close, close));
            units.push(i, prev_close, close, c.open_time);
            if units.full() {
                break;
            }
        }
    }
    units.built
}

/// Kagi lines. A line starts at the anchor's open once a close has moved the `reversal`
/// distance, extends while the closes keep moving its way, and turns at its extreme when a
/// close has moved the `reversal` distance against it. A move becomes a unit when its turn is
/// confirmed; the last unit is the move in progress, ending at its newest extreme.
fn kagi(candles: &[Candle], reversal: f64, start: usize) -> Built {
    let Some(first) = candles.get(start) else {
        return Built::default();
    };
    if !is_pos(first.open) {
        return Built::default();
    }
    let mut units = Units::new(start);
    // The move in progress: `(open, close)`; `None` until the price has moved the reversal distance
    let mut moving: Option<(f64, f64)> = None;
    // Candle that last moved the line in progress
    let mut changed = start;
    for (i, c) in candles.iter().enumerate().skip(start) {
        let close = c.close;
        if !is_pos(close) {
            continue;
        }
        if let Some((open, prev)) = moving {
            let up = prev >= open;
            if (up && close > prev) || (!up && close < prev) {
                moving = Some((open, close));
                changed = i;
            } else if (up && close <= prev - reversal) || (!up && close >= prev + reversal) {
                // The finished move covers the candles up to the one before the turn
                let time = candles[changed].open_time;
                units.push(i - 1, open, prev, time);
                moving = Some((prev, close));
                changed = i;
            }
        } else if close >= first.open + reversal || close <= first.open - reversal {
            moving = Some((first.open, close));
            changed = i;
        }
        units.see(c);
        if units.full() {
            return units.built;
        }
    }
    if let Some((open, close)) = moving {
        let time = candles[changed].open_time;
        units.push(candles.len() - 1, open, close, time);
    }
    units.built
}

/// Point & Figure columns. Boxes of `box_size` are counted from zero (box `k` spans
/// `k · s` to `k · s + s`): a column of `X` grows with every box the high enters, a column of
/// `O` with every box the low enters. Once a column has stopped growing, the price must move
/// [`PF_REVERSAL`] boxes against it for the next column, which starts one box inside the last
/// one. A candle that reaches both sides is read in the direction of its own close first. A
/// column is a unit from its bottom edge to its top edge; the last column is still growing.
fn point_figure(candles: &[Candle], box_size: f64, start: usize) -> Built {
    let Some(first) = candles.get(start) else {
        return Built::default();
    };
    if !is_pos(first.open) {
        return Built::default();
    }
    let mut units = Units::new(start);
    // The box a price lies in
    let level = |price: f64| (price / box_size + EDGE).floor() as i64;
    // The column in progress: rising, lowest box, highest box. It starts in the box of the
    // anchor's open.
    let base = level(first.open);
    let mut column: Option<(bool, i64, i64)> = None;
    // Candle that last grew the column in progress
    let mut changed = start;
    for (i, c) in candles.iter().enumerate().skip(start) {
        if !(is_pos(c.high) && is_pos(c.low)) {
            continue;
        }
        units.see(c);
        let (hi, lo) = (level(c.high), level(c.low));
        let mut rising = c.close >= c.open;
        for _ in 0..2 {
            let this_way = rising;
            rising = !rising;
            // The column that is closed by this move, as a unit, and the column that follows
            let (done, next) = match column {
                None => {
                    if this_way && hi > base {
                        column = Some((true, base, hi));
                        changed = i;
                    } else if !this_way && lo < base {
                        column = Some((false, lo, base));
                        changed = i;
                    }
                    continue;
                }
                // A column of X grows with the high and ends at a low three boxes below its top
                Some((true, bottom, top)) => {
                    if this_way {
                        if hi > top {
                            column = Some((true, bottom, hi));
                            changed = i;
                        }
                        continue;
                    }
                    if lo > top - PF_REVERSAL {
                        continue;
                    }
                    (
                        (bottom as f64 * box_size, (top + 1) as f64 * box_size),
                        (false, lo, top - 1),
                    )
                }
                // A column of O grows with the low and ends at a high three boxes above its bottom
                Some((false, bottom, top)) => {
                    if !this_way {
                        if lo < bottom {
                            column = Some((false, lo, top));
                            changed = i;
                        }
                        continue;
                    }
                    if hi < bottom + PF_REVERSAL {
                        continue;
                    }
                    (
                        ((top + 1) as f64 * box_size, bottom as f64 * box_size),
                        (true, bottom + 1, hi),
                    )
                }
            };
            let time = candles[changed].open_time;
            units.push(changed, done.0, done.1, time);
            if units.full() {
                return units.built;
            }
            column = Some(next);
            changed = i;
        }
    }
    if let Some((rising, bottom, top)) = column {
        let time = candles[changed].open_time;
        let (low_edge, high_edge) = (bottom as f64 * box_size, (top + 1) as f64 * box_size);
        if rising {
            units.push(changed, low_edge, high_edge, time);
        } else {
            units.push(changed, high_edge, low_edge, time);
        }
    }
    units.built
}

/// Range bars. A bar opens where the previous one closed and grows with the price until its
/// high and low are `range` apart; it then closes at the extreme the price has just reached and
/// the next bar opens there, so that a move wider than the range closes several bars. Within a
/// candle the price is assumed to take the path that ends at its own close: the low first for a
/// rising candle, the high first for a falling one. Every bar keeps its high and low; the last
/// one is shown while it is still forming, once the price has moved inside it.
fn range_bars(candles: &[Candle], range: f64, start: usize) -> Built {
    let Some(first) = candles.get(start) else {
        return Built::default();
    };
    if !is_pos(first.open) {
        return Built::default();
    }
    let mut units = Units::new(start);
    // The bar in progress and the price the path has reached
    let (mut open, mut high, mut low) = (first.open, first.open, first.open);
    let mut price = first.open;
    // Candle that last changed the bar in progress
    let mut changed = start;
    for (i, c) in candles.iter().enumerate().skip(start) {
        if !(is_pos(c.open) && is_pos(c.high) && is_pos(c.low) && is_pos(c.close)) {
            continue;
        }
        units.see(c);
        let rising = c.close >= c.open;
        let (first_extreme, last_extreme) = if rising {
            (c.low, c.high)
        } else {
            (c.high, c.low)
        };
        for px in [c.open, first_extreme, last_extreme, c.close] {
            // A leg of the path closes as many bars as it spans
            loop {
                let up = px >= price;
                let limit = if up { low + range } else { high - range };
                let tolerance = EDGE * range;
                let reached = if up {
                    px >= limit - tolerance
                } else {
                    px <= limit + tolerance
                };
                if !reached {
                    // The leg stays inside the bar and extends it
                    if up {
                        high = high.max(px);
                    } else {
                        low = low.min(px);
                    }
                    price = px;
                    break;
                }
                // The bar is complete at the limit; the rest of the leg goes into the next bar,
                // which opens there
                let (bar_high, bar_low) = if up { (limit, low) } else { (high, limit) };
                // The bar is dated by the candle that closed it
                units.add(i, open, bar_high, bar_low, limit, c.open_time);
                if units.full() {
                    return units.built;
                }
                (open, high, low, price) = (limit, limit, limit, limit);
            }
            changed = i;
        }
    }
    // The bar in progress is shown once the price has moved inside it
    if high > low {
        let time = candles[changed].open_time;
        units.add(changed, open, high, low, price, time);
    }
    units.built
}

/// Volume bars. A bar collects candles until their volume reaches `target`; the candle that
/// reaches it closes the bar, so that a bar carries at least the target and at most one candle
/// more. A single candle with the volume of a whole bar forms one by itself. The last bar is
/// shown while it is still forming, once it holds any volume.
fn volume_bars(candles: &[Candle], target: f64, start: usize) -> Built {
    let Some(first) = candles.get(start) else {
        return Built::default();
    };
    if !is_pos(first.open) {
        return Built::default();
    }
    let mut units = Units::new(start);
    // The bar in progress: `(open, high, low)`; `None` before its first candle
    let mut bar: Option<(f64, f64, f64)> = None;
    // The newest candle of the series that was read
    let mut last = start;
    for (i, c) in candles.iter().enumerate().skip(start) {
        if !(is_pos(c.open) && is_pos(c.close)) {
            continue;
        }
        last = i;
        // A candle without usable extremes still counts with its open and close
        let (high, low) = if is_pos(c.high) && is_pos(c.low) {
            (c.high, c.low)
        } else {
            (c.open, c.close)
        };
        let (open, high, low) = match bar {
            None => (c.open, high, low),
            Some((open, hi, lo)) => (open, hi.max(high), lo.min(low)),
        };
        units.see(c);
        // The volume collected since the previous bar is the volume of this one
        if units.volume >= target {
            units.add(i, open, high, low, c.close, c.open_time);
            if units.full() {
                return units.built;
            }
            bar = None;
        } else {
            bar = Some((open, high, low));
        }
    }
    // The volume collected since the previous bar is the volume of the bar in progress
    if let Some((open, high, low)) = bar
        && units.volume > 0.0
    {
        let time = candles[last].open_time;
        units.add(last, open, high, low, candles[last].close, time);
    }
    units.built
}
