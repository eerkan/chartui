//! Integration tests exercising the behavior through the public API of the `indicators::bricks`
//! module (Renko, Line Break, Kagi, Point & Figure, range bars, volume bars) and the automatic
//! unit sizes.

use tui_btc::app::{Candle, PriceChart, unit_size, volume_target};
use tui_btc::indicators::bricks::{
    ANCHOR_MS, Built, LINE_BREAK_LINES, MAX_UNITS, anchor, build, build_from,
};

const MINUTE: i64 = 60_000;
const HOUR: i64 = 3_600_000;

/// Candle with the given prices, opened at time `t`; no volume.
fn at(t: i64, open: f64, high: f64, low: f64, close: f64) -> Candle {
    Candle {
        open_time: t,
        open,
        high,
        low,
        close,
        ..Candle::default()
    }
}

/// `(Open, close)` of every unit.
fn moves(units: &[Candle]) -> Vec<(f64, f64)> {
    units.iter().map(|c| (c.open, c.close)).collect()
}

/// A candle one minute after the previous one. Line Break and Kagi read only the close of a
/// candle and the open of the anchor, which is 100 here.
fn close_at(i: usize, close: f64) -> Candle {
    at(
        i as i64 * MINUTE,
        100.0,
        close.max(100.0),
        close.min(100.0),
        close,
    )
}

// ---- Renko ------------------------------------------------------------------------------

#[test]
fn renko_builds_bricks_and_remembers_the_candles_behind_them() {
    // Brick 10 from the grid line at 100: one brick beyond the last close continues the move,
    // two bricks beyond it reverse it
    let candles = [
        at(MINUTE, 100.0, 104.0, 99.0, 103.0),
        at(2 * MINUTE, 103.0, 112.0, 102.0, 111.0),
        at(3 * MINUTE, 111.0, 115.0, 108.0, 114.0),
        at(4 * MINUTE, 114.0, 135.0, 113.0, 134.0),
        at(5 * MINUTE, 134.0, 134.0, 101.0, 103.0),
        at(6 * MINUTE, 103.0, 104.0, 119.0, 118.0),
    ];
    let built = build(&candles, PriceChart::Renko, 10.0);
    assert_eq!(
        moves(&built.units),
        [
            (100.0, 110.0),
            (110.0, 120.0),
            (120.0, 130.0),
            (130.0, 120.0)
        ]
    );
    // Candles that form nothing belong to the unit they come before
    assert_eq!(built.spans, [(0, 1), (2, 3), (3, 3), (4, 4)]);
    // A unit is dated by the candle that completed it and has no wick
    assert_eq!(
        built.units.iter().map(|c| c.open_time).collect::<Vec<_>>(),
        [2 * MINUTE, 4 * MINUTE, 4 * MINUTE, 5 * MINUTE]
    );
    for c in &built.units {
        assert_eq!(c.high, c.open.max(c.close));
        assert_eq!(c.low, c.open.min(c.close));
    }
}

#[test]
fn renko_edges_are_round_prices_from_a_grid_over_zero() {
    // The open lies between two grid lines: the bricks still end on them
    let built = build(
        &[at(0, 105.0, 124.0, 104.0, 123.0)],
        PriceChart::Renko,
        10.0,
    );
    assert_eq!(moves(&built.units), [(100.0, 110.0), (110.0, 120.0)]);
    // A price exactly on an edge is enough for its brick, and exactly two bricks beyond the
    // last close are enough for a reversal
    let exact = build(
        &[
            at(0, 100.0, 110.0, 100.0, 110.0),
            at(MINUTE, 110.0, 125.0, 105.0, 120.0),
            at(2 * MINUTE, 120.0, 120.0, 100.0, 101.0),
        ],
        PriceChart::Renko,
        10.0,
    );
    assert_eq!(
        moves(&exact.units),
        [(100.0, 110.0), (110.0, 120.0), (120.0, 110.0)]
    );
    let short = build(
        &[
            at(0, 100.0, 110.0, 100.0, 110.0),
            at(MINUTE, 110.0, 125.0, 105.0, 120.0),
            at(2 * MINUTE, 120.0, 120.0, 101.0, 101.0),
        ],
        PriceChart::Renko,
        10.0,
    );
    assert_eq!(moves(&short.units), [(100.0, 110.0), (110.0, 120.0)]);
}

#[test]
fn renko_draws_a_wide_candle_in_the_direction_of_its_close_first() {
    let up_first = build(&[at(0, 100.0, 130.0, 95.0, 125.0)], PriceChart::Renko, 10.0);
    assert_eq!(
        moves(&up_first.units),
        [
            (100.0, 110.0),
            (110.0, 120.0),
            (120.0, 130.0),
            (130.0, 120.0),
            (120.0, 110.0)
        ]
    );
    // A bearish one starts downwards, from the grid line under its open
    let down_first = build(&[at(0, 125.0, 130.0, 95.0, 100.0)], PriceChart::Renko, 10.0);
    assert_eq!(
        moves(&down_first.units),
        [
            (120.0, 110.0),
            (110.0, 100.0),
            (100.0, 110.0),
            (110.0, 120.0)
        ]
    );
}

#[test]
fn a_candles_volume_goes_to_the_first_unit_it_forms() {
    let mut candles = [
        at(0, 100.0, 104.0, 99.0, 103.0),
        at(MINUTE, 103.0, 107.0, 101.0, 105.0),
        at(2 * MINUTE, 105.0, 135.0, 104.0, 134.0),
    ];
    for c in &mut candles {
        c.volume = 1.0;
        c.buy_volume = 0.5;
        c.quote_volume = 10.0;
        c.trades = 2;
    }
    let built = build(&candles, PriceChart::Renko, 10.0);
    // The wide third candle runs to its high and, being bullish, is drawn upwards first; its low
    // then lies two bricks beyond the last close and reverses one brick
    assert_eq!(
        moves(&built.units),
        [
            (100.0, 110.0),
            (110.0, 120.0),
            (120.0, 130.0),
            (130.0, 120.0)
        ]
    );
    // The first brick carries the volume of all three candles, the others of none
    let volumes: Vec<(f64, f64, f64, u64)> = built
        .units
        .iter()
        .map(|c| (c.volume, c.buy_volume, c.quote_volume, c.trades))
        .collect();
    assert_eq!(
        volumes,
        [
            (3.0, 1.5, 30.0, 6),
            (0.0, 0.0, 0.0, 0),
            (0.0, 0.0, 0.0, 0),
            (0.0, 0.0, 0.0, 0)
        ]
    );
    assert_eq!(built.spans, [(0, 2), (2, 2), (2, 2), (2, 2)]);
}

// ---- Line Break --------------------------------------------------------------------------

#[test]
fn line_break_adds_a_column_at_a_new_extreme_or_a_reversal() {
    // Three Line Break from an open of 100: a reversal must pass the far end of the last three
    // columns
    let closes = [105.0, 103.0, 107.0, 104.0, 95.0, 93.0, 99.0, 110.0];
    let candles: Vec<Candle> = closes
        .iter()
        .enumerate()
        .map(|(i, c)| close_at(i, *c))
        .collect();
    let built = build(&candles, PriceChart::LineBreak, 1.0);
    assert_eq!(
        moves(&built.units),
        [
            (100.0, 105.0),
            (105.0, 107.0),
            (107.0, 95.0),
            (95.0, 93.0),
            (93.0, 110.0)
        ]
    );
    // Candles that form no column belong to the one they come before
    assert_eq!(built.spans, [(0, 0), (1, 2), (3, 4), (5, 5), (6, 7)]);
    // The size plays no part in a Line Break chart
    assert_eq!(build(&candles, PriceChart::LineBreak, 50.0), built);
    assert_eq!(LINE_BREAK_LINES, 3);
}

#[test]
fn line_break_waits_for_a_close_that_leaves_the_anchor_open() {
    let flat: Vec<Candle> = (0..5).map(|i| close_at(i, 100.0)).collect();
    assert_eq!(
        moves(&build(&flat, PriceChart::LineBreak, 1.0).units),
        [] as [(f64, f64); 0]
    );
    let mut moving = flat;
    moving.push(close_at(5, 99.0));
    assert_eq!(
        moves(&build(&moving, PriceChart::LineBreak, 1.0).units),
        [(100.0, 99.0)]
    );
}

// ---- Kagi --------------------------------------------------------------------------------

#[test]
fn kagi_turns_at_a_reversal_of_the_given_distance() {
    // Reversal 5 from an open of 100; the move ends where the price last changed it, and the
    // candles until the turn belong to it
    let closes = [103.0, 108.0, 112.0, 109.0, 106.0, 100.0, 103.0, 106.0];
    let candles: Vec<Candle> = closes
        .iter()
        .enumerate()
        .map(|(i, c)| close_at(i, *c))
        .collect();
    let built = build(&candles, PriceChart::Kagi, 5.0);
    assert_eq!(
        moves(&built.units),
        [(100.0, 112.0), (112.0, 100.0), (100.0, 106.0)]
    );
    assert_eq!(built.spans, [(0, 3), (4, 6), (7, 7)]);
    assert_eq!(
        built.units.iter().map(|c| c.open_time).collect::<Vec<_>>(),
        [2 * MINUTE, 5 * MINUTE, 7 * MINUTE]
    );
}

#[test]
fn kagi_needs_a_move_of_the_reversal_distance_to_start() {
    let candles: Vec<Candle> = [101.0, 104.0, 105.0]
        .iter()
        .enumerate()
        .map(|(i, c)| close_at(i, *c))
        .collect();
    // Exactly the distance away starts the line
    assert_eq!(
        moves(&build(&candles, PriceChart::Kagi, 5.0).units),
        [(100.0, 105.0)]
    );
    let shorter: Vec<Candle> = [101.0, 104.0]
        .iter()
        .enumerate()
        .map(|(i, c)| close_at(i, *c))
        .collect();
    assert_eq!(
        moves(&build(&shorter, PriceChart::Kagi, 5.0).units),
        [] as [(f64, f64); 0]
    );
}

// ---- Anchor, stability, limits -----------------------------------------------------------

#[test]
fn units_are_built_forward_from_the_first_four_hour_candle() {
    let wide_old = at(HOUR, 100.0, 180.0, 20.0, 100.0);
    let calm = at(4 * HOUR, 100.0, 101.0, 99.0, 100.0);
    let up = at(5 * HOUR, 100.0, 115.0, 99.0, 114.0);
    assert_eq!(anchor(&[wide_old, calm, up]), 1);
    assert_eq!(ANCHOR_MS, 4 * HOUR);
    // The candle before the anchor forms nothing, wherever its prices went
    let built = build(&[wide_old, calm, up], PriceChart::Renko, 10.0);
    assert_eq!(moves(&built.units), [(100.0, 110.0)]);
    assert_eq!(built.spans, [(1, 2)]);
    // A series without such a candle starts at its first one
    assert_eq!(anchor(&[wide_old]), 0);
    assert_eq!(anchor(&[]), 0);
}

#[test]
fn appending_candles_never_changes_a_unit_that_was_formed() {
    let mut price = 100.0;
    let mut candles: Vec<Candle> = Vec::new();
    for i in 0..400 {
        // A deterministic random walk with a drift that turns every 40 candles
        let drift = if (i / 40) % 2 == 0 { 0.6 } else { -0.6 };
        let noise = ((i * 7919 + 13) % 17) as f64 - 8.0;
        price = (price + drift + noise * 0.2).max(20.0);
        candles.push(at(0, price, price + 1.5, price - 1.5, price));
    }
    for chart in [PriceChart::Renko, PriceChart::LineBreak, PriceChart::Kagi] {
        let mut previous = build(&candles[..1], chart, 5.0);
        for k in 2..=candles.len() {
            let next = build(&candles[..k], chart, 5.0);
            // Renko and Line Break only ever append; the last Kagi move is still in progress and
            // may extend
            let settled = if chart == PriceChart::Kagi {
                previous.units.len().saturating_sub(1)
            } else {
                previous.units.len()
            };
            assert_eq!(
                &next.units[..settled],
                &previous.units[..settled],
                "{chart:?} with {k} candles"
            );
            assert_eq!(next.spans[..settled], previous.spans[..settled]);
            previous = next;
        }
        assert!(!previous.units.is_empty(), "{chart:?}");
    }
}

#[test]
fn an_invalid_size_or_an_empty_series_builds_nothing() {
    let candles = [at(0, 100.0, 130.0, 95.0, 125.0)];
    for chart in [PriceChart::Renko, PriceChart::LineBreak, PriceChart::Kagi] {
        assert_eq!(build(&[], chart, 10.0), Built::default());
    }
    for size in [0.0, -5.0, f64::NAN, f64::INFINITY] {
        assert_eq!(build(&candles, PriceChart::Renko, size), Built::default());
        assert_eq!(build(&candles, PriceChart::Kagi, size), Built::default());
    }
    // Candles without positive prices form nothing, as an anchor or later
    for mut bad in [
        Candle::default(),
        Candle {
            open: f64::NAN,
            high: f64::NAN,
            low: f64::NAN,
            close: f64::NAN,
            ..Candle::default()
        },
    ] {
        // As the anchor it forms nothing
        let good = at(MINUTE, 100.0, 130.0, 95.0, 125.0);
        for chart in [PriceChart::Renko, PriceChart::Kagi, PriceChart::LineBreak] {
            assert_eq!(build(&[bad, good], chart, 10.0), Built::default());
        }
        // Later in the series it is skipped (the last Kagi move still reaches to the end)
        bad.open_time = 2 * MINUTE;
        for chart in [PriceChart::Renko, PriceChart::Kagi, PriceChart::LineBreak] {
            assert_eq!(
                moves(&build(&[good, bad], chart, 10.0).units),
                moves(&build(std::slice::from_ref(&good), chart, 10.0).units)
            );
        }
    }
}

#[test]
fn the_number_of_units_is_bounded() {
    // A size far too small for the series stops at the bound instead of running away
    let candles: Vec<Candle> = (0..50)
        .map(|i| at(0, 100.0 + i as f64, 130.0 + i as f64, 95.0, 125.0))
        .collect();
    let built = build(&candles, PriceChart::Renko, 1e-6);
    assert_eq!(built.units.len(), MAX_UNITS);
    assert_eq!(built.spans.len(), MAX_UNITS);
    // Line Break and Kagi never make more than one unit per candle
    assert!(build(&candles, PriceChart::LineBreak, 1e-6).units.len() <= 50);
    assert!(build(&candles, PriceChart::Kagi, 1e-6).units.len() <= 50);
}

// ---- Automatic size ----------------------------------------------------------------------

/// `n` candles around 100 with the constant range `r`, one minute apart, the first one `offset`
/// minutes after the hour.
fn ranging(n: usize, r: f64) -> Vec<Candle> {
    (0..n)
        .map(|i| {
            at(
                i as i64 * MINUTE,
                100.0,
                100.0 + r / 2.0,
                100.0 - r / 2.0,
                100.0,
            )
        })
        .collect()
}

#[test]
fn the_unit_size_is_the_atr_rounded_to_a_round_number() {
    assert_eq!(unit_size(&ranging(250, 3.0), 14, MINUTE), 2.5);
    assert_eq!(unit_size(&ranging(250, 31.0), 14, MINUTE), 25.0);
    assert_eq!(unit_size(&ranging(250, 7.0), 14, MINUTE), 5.0);
    // Without enough candles for the ATR period: a twentieth of the range
    assert_eq!(unit_size(&ranging(150, 3.0), 200, MINUTE), 0.2);
}

/// One-minute candles for 300 minutes; the range grows tenfold after minute 150.
fn volatile_series() -> Vec<Candle> {
    (0..300)
        .map(|i| {
            let r = if i < 150 { 3.0 } else { 30.0 };
            at(
                i as i64 * MINUTE,
                100.0,
                100.0 + r / 2.0,
                100.0 - r / 2.0,
                100.0,
            )
        })
        .collect()
}

#[test]
fn the_unit_size_stays_put_while_candles_are_appended() {
    let candles = volatile_series();
    // The ATR is read at the newest closed candle that opens on a four-hour boundary. Until
    // minute 240 has closed that is the first candle of the series, whatever arrived since
    assert_eq!(unit_size(&candles[..160], 14, MINUTE), 2.5);
    assert_eq!(unit_size(&candles[..241], 14, MINUTE), 2.5);
    // Once it has closed, the size follows it and then stays put again
    assert_eq!(unit_size(&candles[..242], 14, MINUTE), 25.0);
    assert_eq!(unit_size(&candles, 14, MINUTE), 25.0);
    // Trimming candles from the front moves no boundary: the size is read from the same candle
    assert_eq!(unit_size(&candles[120..], 14, MINUTE), 25.0);
}

#[test]
fn the_unit_size_of_long_candles_is_read_every_six_candles() {
    // Four-hour candles: a boundary every six of them, so that the ATR is not re-read at every
    // candle. The range grows tenfold after candle 20.
    let four_hours = 4 * HOUR;
    let candles: Vec<Candle> = (0..30)
        .map(|i| {
            let r = if i < 20 { 3.0 } else { 30.0 };
            at(
                i as i64 * four_hours,
                100.0,
                100.0 + r / 2.0,
                100.0 - r / 2.0,
                100.0,
            )
        })
        .collect();
    assert_eq!(unit_size(&candles[..22], 2, four_hours), 2.5);
    assert_eq!(unit_size(&candles[..24], 2, four_hours), 2.5);
    // Candle 24 opens on a day boundary and has closed
    assert_eq!(unit_size(&candles[..26], 2, four_hours), 25.0);
    assert_eq!(unit_size(&candles, 2, four_hours), 25.0);
}

#[test]
fn the_unit_size_falls_back_to_every_hundredth_candle_without_a_boundary() {
    // A series that starts half past the hour and ends before the next four-hour boundary; the
    // range grows tenfold after candle 150
    let candles: Vec<Candle> = (0..210)
        .map(|i| {
            let r = if i < 150 { 3.0 } else { 30.0 };
            at(
                (30 + i) as i64 * MINUTE,
                100.0,
                100.0 + r / 2.0,
                100.0 - r / 2.0,
                100.0,
            )
        })
        .collect();
    // The hundredth closed candle is read while fewer than 200 have closed
    assert_eq!(unit_size(&candles[..201], 14, MINUTE), 2.5);
    // The two-hundredth one, as soon as it has closed
    assert_eq!(unit_size(&candles[..202], 14, MINUTE), 25.0);
    assert_eq!(unit_size(&candles, 14, MINUTE), 25.0);
}

#[test]
fn the_unit_size_falls_back_without_enough_candles_for_the_atr() {
    // A twentieth of the range, rounded
    assert_eq!(unit_size(&ranging(3, 40.0), 14, MINUTE), 2.0);
    assert_eq!(unit_size(&[], 14, MINUTE), 1.0);
    // Without a range: a hundredth of the last price
    let flat: Vec<Candle> = (0..20)
        .map(|i| at(i as i64 * MINUTE, 500.0, 500.0, 500.0, 500.0))
        .collect();
    assert_eq!(unit_size(&flat, 14, MINUTE), 5.0);
    assert_eq!(unit_size(&flat, 200, MINUTE), 5.0);
}

// ---- Point & Figure -----------------------------------------------------------------------

/// A candle whose open, high, low and close are all `p`.
fn flat(i: usize, p: f64) -> Candle {
    at(i as i64 * MINUTE, p, p, p, p)
}

#[test]
fn point_figure_reverses_after_three_boxes_against_the_column() {
    // Boxes of 10, counted from zero. The first column of X starts in the box of the anchor's
    // open (95 lies in box 9) and grows to box 11; 109 and 91 are too close to its top, 85 lies
    // in box 8, three boxes below it: the column of O then runs from box 10 down to box 8 and on
    // to box 7; 100 reaches box 10, three boxes above box 7: a column of X from box 8 to box 10
    let candles = [95.0, 104.0, 112.0, 109.0, 91.0, 85.0, 77.0, 100.0]
        .iter()
        .enumerate()
        .map(|(i, &p)| flat(i, p))
        .collect::<Vec<_>>();
    let built = build(&candles, PriceChart::PointFigure, 10.0);
    // A column runs from its bottom edge to its top edge
    assert_eq!(
        moves(&built.units),
        [(90.0, 120.0), (110.0, 70.0), (80.0, 110.0)]
    );
    // A column is dated by the candle that grew it for the last time
    assert_eq!(
        built.units.iter().map(|c| c.open_time).collect::<Vec<_>>(),
        [2 * MINUTE, 6 * MINUTE, 7 * MINUTE]
    );
    assert_eq!(built.spans, [(0, 2), (3, 6), (7, 7)]);
    for c in &built.units {
        assert_eq!(c.high, c.open.max(c.close));
        assert_eq!(c.low, c.open.min(c.close));
    }
    // Only the newest column is still growing: nothing before it changes
    let again = build(&candles[..7], PriceChart::PointFigure, 10.0);
    assert_eq!(moves(&again.units), [(90.0, 120.0), (110.0, 70.0)]);
}

#[test]
fn point_figure_grows_the_last_column_and_reads_a_wide_candle_towards_its_close() {
    let rising = [
        flat(0, 95.0),
        flat(1, 104.0),
        flat(2, 113.0),
        flat(3, 122.0),
    ];
    let built = build(&rising, PriceChart::PointFigure, 10.0);
    assert_eq!(moves(&built.units), [(90.0, 130.0)]);

    // One candle that reaches box 12 and box 8: read towards its close first, so a rising
    // candle draws a column of X that the fall then reverses, and a falling one the other way
    let candle = |close| at(0, 95.0, 125.0, 85.0, close);
    let up_first = build(&[candle(120.0)], PriceChart::PointFigure, 10.0);
    assert_eq!(moves(&up_first.units), [(90.0, 130.0), (120.0, 80.0)]);
    let down_first = build(&[candle(90.0)], PriceChart::PointFigure, 10.0);
    assert_eq!(moves(&down_first.units), [(100.0, 80.0), (90.0, 130.0)]);
}

#[test]
fn point_figure_waits_until_the_price_leaves_the_anchor_box() {
    let built = build(
        &[flat(0, 95.0), flat(1, 99.0), flat(2, 91.0), flat(3, 98.0)],
        PriceChart::PointFigure,
        10.0,
    );
    assert!(built.units.is_empty(), "{:?}", built.units);
}

// ---- Range bars ----------------------------------------------------------------------------

#[test]
fn range_bars_close_when_their_high_and_low_are_the_range_apart() {
    // Range 5. The first bar opens at 100 and closes when the price reaches 105; the next one
    // opens there, rises to 107 and closes when the price falls to 102; the newest one is still
    // forming from 102
    let candles = [100.0, 103.0, 107.0, 104.0, 99.0]
        .iter()
        .enumerate()
        .map(|(i, &p)| flat(i, p))
        .collect::<Vec<_>>();
    let built = build(&candles, PriceChart::RangeBars, 5.0);
    let ohlc: Vec<(f64, f64, f64, f64)> = built
        .units
        .iter()
        .map(|c| (c.open, c.high, c.low, c.close))
        .collect();
    assert_eq!(
        ohlc,
        [
            (100.0, 105.0, 100.0, 105.0),
            (105.0, 107.0, 102.0, 102.0),
            (102.0, 102.0, 99.0, 99.0)
        ]
    );
    assert_eq!(built.spans, [(0, 2), (3, 4), (4, 4)]);
    assert_eq!(
        built.units.iter().map(|c| c.open_time).collect::<Vec<_>>(),
        [2 * MINUTE, 4 * MINUTE, 4 * MINUTE]
    );
}

#[test]
fn a_wide_candle_closes_as_many_range_bars_as_it_spans() {
    // A rising candle is read from its open down to its low, up to its high and back to its
    // close: three bars close, one for every 5 of the rise from 99, and a fourth is forming
    let built = build(
        &[at(0, 100.0, 116.0, 99.0, 115.0)],
        PriceChart::RangeBars,
        5.0,
    );
    let ohlc: Vec<(f64, f64, f64, f64)> = built
        .units
        .iter()
        .map(|c| (c.open, c.high, c.low, c.close))
        .collect();
    assert_eq!(
        ohlc,
        [
            (100.0, 104.0, 99.0, 104.0),
            (104.0, 109.0, 104.0, 109.0),
            (109.0, 114.0, 109.0, 114.0),
            (114.0, 116.0, 114.0, 115.0)
        ]
    );
}

#[test]
fn a_range_bar_opens_where_the_previous_one_closed() {
    // A falling candle is read from its open up to its high first: the first bar runs from 100
    // to 101 and closes at 96, five below its high, when the price reaches 94; the next bar
    // opens at 96 and is still forming
    let built = build(
        &[
            at(0, 100.0, 100.0, 100.0, 100.0),
            at(MINUTE, 100.0, 101.0, 94.0, 96.0),
        ],
        PriceChart::RangeBars,
        5.0,
    );
    let ohlc: Vec<(f64, f64, f64, f64)> = built
        .units
        .iter()
        .map(|c| (c.open, c.high, c.low, c.close))
        .collect();
    assert_eq!(ohlc, [(100.0, 101.0, 96.0, 96.0), (96.0, 96.0, 94.0, 96.0)]);
}

// ---- Volume bars ---------------------------------------------------------------------------

#[test]
fn volume_bars_close_when_their_volume_reaches_the_target() {
    // Target 10: the first bar takes three candles (4 + 5 + 3), the next one the single candle
    // with 11, the third two candles (2 + 9); the last one is still forming
    let series = [
        (100.0, 4.0),
        (103.0, 5.0),
        (107.0, 3.0),
        (99.0, 11.0),
        (104.0, 2.0),
        (106.0, 9.0),
        (105.0, 1.0),
    ];
    let candles = series
        .iter()
        .enumerate()
        .map(|(i, &(p, v))| Candle {
            volume: v,
            ..flat(i, p)
        })
        .collect::<Vec<_>>();
    let built = build(&candles, PriceChart::VolumeBars, 10.0);
    let view: Vec<(f64, f64, f64)> = built
        .units
        .iter()
        .map(|c| (c.open, c.close, c.volume))
        .collect();
    assert_eq!(
        view,
        [
            (100.0, 107.0, 12.0),
            (99.0, 99.0, 11.0),
            (104.0, 106.0, 11.0),
            (105.0, 105.0, 1.0)
        ]
    );
    assert_eq!(built.spans, [(0, 2), (3, 3), (4, 5), (6, 6)]);
    // The bars keep their wicks
    assert_eq!((built.units[0].high, built.units[0].low), (107.0, 100.0));
}

#[test]
fn volume_bars_ignore_a_volume_that_is_not_usable() {
    let candles = [
        flat(0, 100.0),
        Candle {
            volume: f64::NAN,
            ..flat(1, 101.0)
        },
        Candle {
            volume: -5.0,
            ..flat(2, 102.0)
        },
        Candle {
            volume: 8.0,
            ..flat(3, 103.0)
        },
    ];
    let built = build(&candles, PriceChart::VolumeBars, 8.0);
    assert_eq!(moves(&built.units), [(100.0, 103.0)]);
    assert_eq!(built.spans, [(0, 3)]);
    assert_eq!(built.units[0].volume, 8.0, "only the usable volume counts");
}

#[test]
fn a_forming_bar_is_shown_once_the_price_has_moved_or_it_holds_volume() {
    // A flat series: nothing has happened inside the newest bar, so there is no unit yet
    let flat_series = [flat(0, 100.0), flat(1, 100.0), flat(2, 100.0)];
    assert_eq!(
        build(&flat_series, PriceChart::RangeBars, 5.0),
        Built::default()
    );
    assert_eq!(
        build(&flat_series, PriceChart::VolumeBars, 1.0),
        Built::default()
    );
    // The price moved inside the range bar in progress
    let moved = [flat(0, 100.0), flat(1, 103.0)];
    assert_eq!(
        moves(&build(&moved, PriceChart::RangeBars, 5.0).units),
        [(100.0, 103.0)]
    );
    // A candle with volume opens a volume bar
    let with_volume = [Candle {
        volume: 3.0,
        ..flat(0, 100.0)
    }];
    assert_eq!(
        moves(&build(&with_volume, PriceChart::VolumeBars, 10.0).units),
        [(100.0, 100.0)]
    );
}

// ---- The other builders accept a start -----------------------------------------------------

#[test]
fn every_builder_starts_at_the_given_candle() {
    let closes = [100.0, 104.0, 112.0, 108.0, 96.0, 101.0, 110.0, 90.0];
    // Every candle with a volume, for the volume bars
    let candles = closes
        .iter()
        .enumerate()
        .map(|(i, &p)| Candle {
            volume: 1.0,
            ..flat(i, p)
        })
        .collect::<Vec<_>>();
    for (chart, size) in [
        (PriceChart::Renko, 5.0),
        (PriceChart::LineBreak, 1.0),
        (PriceChart::Kagi, 5.0),
        (PriceChart::PointFigure, 5.0),
        (PriceChart::RangeBars, 5.0),
        (PriceChart::VolumeBars, 1.0),
    ] {
        // A candle without a positive open forms nothing, wherever the units start
        let mut broken = candles.clone();
        broken[2].open = 0.0;
        assert!(
            build_from(&broken, chart, size, 2).units.is_empty(),
            "{chart:?}"
        );
        // A start outside the series forms nothing
        assert_eq!(
            build_from(&candles, chart, size, candles.len() + 3),
            Built::default()
        );
        // A start inside the series forms the units from there; the first unit covers the candles up to it
        let built = build_from(&candles, chart, size, 2);
        assert!(!built.units.is_empty(), "{chart:?}");
        assert!(
            built.spans[0].0 <= 2 && built.spans[0].1 >= 2,
            "{chart:?}: {:?}",
            built.spans
        );
        for (unit, (first, last)) in built.units.iter().zip(&built.spans) {
            assert!(unit.open_time >= candles[*first].open_time, "{chart:?}");
            assert!(candles[*last].open_time <= unit.open_time, "{chart:?}");
        }
    }
}

// ---- The automatic volume target -----------------------------------------------------------

#[test]
fn the_volume_target_is_ten_times_the_mean_volume_at_the_size_candle() {
    // Hourly candles: the size is read at the newest closed candle on a four-hour boundary, here
    // the one at index 56, over the twenty candles before it
    let hourly = |i: usize, volume: f64| Candle {
        volume,
        ..at(i as i64 * HOUR, 100.0, 101.0, 99.0, 100.0)
    };
    let mut candles: Vec<Candle> = (0..60)
        .map(|i| hourly(i, if i < 40 { 7.0 } else { 30.0 }))
        .collect();
    // Candles 37..=56 hold three at 7 and seventeen at 30: a mean of 26.55, 265.5 times ten
    assert_eq!(volume_target(&candles, HOUR), 250.0);
    // The newest candles play no part
    for (i, c) in candles.iter_mut().enumerate().skip(57) {
        *c = hourly(i, 1_000_000.0);
    }
    assert_eq!(volume_target(&candles, HOUR), 250.0);

    // Without a boundary candle the size is read at every hundredth closed candle
    let minutes: Vec<Candle> = (0..150)
        .map(|i| Candle {
            volume: if i < 100 { 1.0 } else { 50.0 },
            ..flat(i, 100.0)
        })
        .collect();
    assert_eq!(volume_target(&minutes, MINUTE), 10.0);
    assert_eq!(volume_target(&[], MINUTE), 1.0);
    assert_eq!(volume_target(&[flat(0, 100.0)], MINUTE), 1.0);
}
