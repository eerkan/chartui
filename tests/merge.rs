//! Integration tests exercising the behavior through the public API of the `app::merge` module:
//! merging candles once time zooming goes past single-column candles, keeping the window, and
//! being able to label the time axis of the merged candles.

use tui_btc::app::*;

mod common;

use common::candle;

const MINUTE: i64 = 60_000;
const DAY: i64 = 86_400_000;
const PLOT_W: u16 = 100;

/// The selected 1m series with `n` minutes. The open time and all prices are read from the index;
/// candles are aligned to minute boundaries (like Binance), so a 5-minute merge takes exactly
/// 5 candles per unit.
fn app_with_minutes(n: usize) -> App {
    let mut app = App::new();
    app.set_timeframe(TF_1M);
    app.series_mut(app.symbol, TF_1M).candles = (0..n)
        .map(|i| Candle {
            open_time: i as i64 * MINUTE,
            open: 100.0 + i as f64,
            high: 110.0 + i as f64,
            low: 90.0 + i as f64,
            close: 105.0 + i as f64,
            volume: 1.0,
            buy_volume: 0.25,
            quote_volume: 2.0,
            trades: 3,
        })
        .collect();
    app
}

/// Just like the drawing does: the geometry of the selected series over the shown candles and
/// window position.
fn shown_geom(app: &App) -> (Shown<'_>, Option<tui_btc::chart::ChartGeom>) {
    let shown = app.shown();
    let mut view = app.view.clone();
    view.offset = shown.offset();
    let g = tui_btc::chart::geom(
        ratatui::layout::Rect::new(0, 0, PLOT_W + tui_btc::chart::AXIS_W, 30),
        shown.candles().len(),
        &view,
    );
    (shown, g)
}

/// The time of the shown candle `q` columns away from the right edge.
fn time_at(app: &App, q: u16) -> Option<i64> {
    let (shown, g) = shown_geom(app);
    let g = g?;
    let i = g.candle_at(g.right() - 1 - q)?;
    shown.candles().get(g.start + i).map(|c| c.open_time)
}

/// Starts the series at the widest candle (single column, merging off).
fn start_at_single_column(app: &mut App) {
    app.view.pitch = MIN_PITCH;
    app.view.agg = 1;
    app.view.zoom_anchor = None;
    app.set_offset(0);
    app.sync_visible(PLOT_W);
}

#[test]
fn merge_steps_are_hour_friendly_multiples() {
    assert_eq!(merge_steps(60_000), &[2, 3, 5, 8, 12, 20, 30, 60]);
    assert_eq!(merge_steps(300_000), &[2, 3, 4, 6, 12, 24]);
    assert_eq!(merge_steps(900_000), &[2, 4, 8, 16, 32]);
    assert_eq!(merge_steps(1_800_000), &[2, 4, 8, 16, 24]);
    assert_eq!(merge_steps(3_600_000), &[2, 3, 4, 6, 8, 12, 24]);
    assert_eq!(merge_steps(14_400_000), &[2, 3, 6]);
    // The 1s series is short; day and week candles already span a wide range
    let none: &[usize] = &[];
    assert_eq!(merge_steps(1_000), none);
    assert_eq!(merge_steps(86_400_000), none);
    assert_eq!(merge_steps(604_800_000), none);
}

#[test]
fn merged_candles_always_get_hour_aligned_time_labels() {
    // (timeframe, step) -> step of the time axis labels (minutes). Steps that match a standard
    // timeframe (5m, 4h, 1d, ...) use that timeframe's table; the others are picked from round
    // durations.
    let expected: &[((i64, usize), i64)] = &[
        ((60_000, 2), 30),
        ((60_000, 3), 60),
        ((60_000, 5), 60),
        ((60_000, 8), 120),
        ((60_000, 12), 180),
        ((60_000, 20), 240),
        ((60_000, 30), 480),
        ((60_000, 60), 720),
        ((300_000, 2), 120),
        ((300_000, 3), 240),
        ((300_000, 4), 240),
        ((300_000, 6), 480),
        ((300_000, 12), 720),
        ((300_000, 24), 1440),
        ((900_000, 2), 480),
        ((900_000, 4), 720),
        ((900_000, 8), 1440),
        ((900_000, 16), 4320),
        ((900_000, 32), 7200),
        ((1_800_000, 2), 720),
        ((1_800_000, 4), 1440),
        ((1_800_000, 8), 4320),
        ((1_800_000, 16), 7200),
        ((1_800_000, 24), 10_080),
        ((3_600_000, 2), 1440),
        ((3_600_000, 3), 2880),
        ((3_600_000, 4), 4320),
        ((3_600_000, 6), 4320),
        ((3_600_000, 8), 7200),
        ((3_600_000, 12), 10_080),
        ((3_600_000, 24), 20_160),
        ((14_400_000, 2), 7200),
        ((14_400_000, 3), 10_080),
        ((14_400_000, 6), 20_160),
    ];
    // The table covers every defined (timeframe, step) pair: adding a new step breaks this
    let all: Vec<(i64, usize)> = TIMEFRAMES
        .iter()
        .flat_map(|tf| merge_steps(tf.ms).iter().map(move |a| (tf.ms, *a)))
        .collect();
    assert_eq!(all.len(), expected.len());
    for ((tf_ms, agg), want) in expected {
        let period = tf_ms * *agg as i64;
        assert!(all.contains(&(*tf_ms, *agg)));
        let candles: Vec<Candle> = (0..400).map(|i| candle(i * period, 1.0)).collect();
        let ticks = tui_btc::chart::time_ticks(&candles, 0, candles.len(), period, 1);
        assert!(ticks.len() >= 8, "{tf_ms} ×{agg}: {ticks:?}");
        let times: Vec<i64> = ticks.iter().map(|(i, _)| candles[*i].open_time).collect();
        // The labels are evenly spaced and the step is the expected round duration
        let step = times[1] - times[0];
        assert_eq!(step, want * MINUTE, "timeframe {tf_ms} ×{agg}: {ticks:?}");
        assert!(
            times.windows(2).all(|w| w[1] - w[0] == step),
            "even spacing: {times:?}"
        );
    }
}

#[test]
fn shown_is_the_series_itself_while_merging_is_off() {
    let mut app = app_with_minutes(300);
    app.set_offset(40);
    let shown = app.shown();
    assert_eq!(shown.agg(), 1);
    assert!(
        std::ptr::eq(shown.candles().as_ptr(), app.cur().candles.as_ptr()),
        "no copy: the slice is borrowed"
    );
    assert_eq!(shown.candles().len(), 300);
    assert_eq!(shown.offset(), 40);
    assert_eq!(shown.of_raw(7), Some(7));
    assert_eq!(shown.raw_of(299), Some(299));
    assert_eq!(shown.of_raw(300), None);
    assert_eq!(shown.raw_of(300), None);
}

#[test]
fn shown_merges_consecutive_candles_into_aligned_units() {
    let mut app = App::new();
    app.set_timeframe(TF_1M);
    app.series_mut(app.symbol, TF_1M).candles = (0..8)
        .map(|i| Candle {
            open_time: i as i64 * MINUTE,
            open: 10.0 + i as f64,
            high: 20.0 + i as f64,
            low: 5.0 + i as f64,
            close: 15.0 + i as f64,
            volume: i as f64,
            buy_volume: 1.0,
            quote_volume: 2.0 * i as f64,
            trades: i as u64,
        })
        .collect();
    app.view.agg = 5;
    let shown = app.shown();
    assert_eq!(shown.agg(), 5);
    assert_eq!(
        shown.candles().len(),
        2,
        "two units of five: 5 candles and the remaining 3"
    );
    let [a, b] = [shown.candles()[0], shown.candles()[1]];
    // The first candle's open, the last candle's close, the extremes merged, the volumes summed
    assert_eq!(a.open_time, 0);
    assert_eq!((a.open, a.close), (10.0, 15.0 + 4.0));
    assert_eq!((a.high, a.low), (20.0 + 4.0, 5.0));
    assert_eq!(a.volume, 0.0 + 1.0 + 2.0 + 3.0 + 4.0);
    assert_eq!(a.buy_volume, 5.0);
    assert_eq!(a.quote_volume, 20.0);
    assert_eq!(a.trades, 10);
    // The last unit ends at the end of the series (a half unit at the live edge)
    assert_eq!(b.open_time, 5 * MINUTE);
    assert_eq!((b.open, b.close), (15.0, 15.0 + 7.0));
    assert_eq!(b.volume, 5.0 + 6.0 + 7.0);

    // Translation between the raw and the shown indices
    assert_eq!(shown.of_raw(0), Some(0));
    assert_eq!(shown.of_raw(4), Some(0));
    assert_eq!(shown.of_raw(5), Some(1));
    assert_eq!(shown.of_raw(7), Some(1));
    assert_eq!(shown.of_raw(8), None);
    assert_eq!(shown.raw_of(0), Some(0));
    assert_eq!(shown.raw_of(1), Some(5));
    assert_eq!(shown.raw_of(2), None);
}

#[test]
fn shown_keeps_partial_edge_units_and_skips_empty_units() {
    // Minutes: 3, 4 (the series starts in the middle of a unit), 10, 11, 12 (a 5-minute gap), 26
    let mut app = App::new();
    app.set_timeframe(TF_1M);
    let minutes = [3, 4, 10, 11, 12, 26];
    app.series_mut(app.symbol, TF_1M).candles = minutes
        .iter()
        .map(|&m| candle(m as i64 * MINUTE, m as f64))
        .collect();
    app.view.agg = 5;
    let shown = app.shown();
    assert_eq!(
        shown.candles().len(),
        3,
        "no column is opened for an empty unit"
    );
    let opens: Vec<i64> = shown.candles().iter().map(|c| c.open_time).collect();
    assert_eq!(opens, vec![0, 10 * MINUTE, 25 * MINUTE]);
    // The middle unit merges candles 10, 11, 12 (the close belongs to the last candle)
    assert_eq!(
        (shown.candles()[1].open, shown.candles()[1].close),
        (10.0, 12.0)
    );
    assert_eq!(shown.of_raw(2), Some(1));
    assert_eq!(shown.of_raw(5), Some(2));
    assert_eq!(shown.raw_of(2), Some(5));
}

#[test]
fn window_offset_is_counted_in_shown_candles() {
    // 12 minutes, in fives: units [0,5), [5,10), [10,12)
    let mut app = app_with_minutes(12);
    app.view.agg = 5;
    for (raw_offset, shown_offset) in [(0, 0), (1, 0), (2, 1), (6, 1), (7, 2), (11, 2)] {
        app.set_offset(raw_offset);
        assert_eq!(
            app.shown().offset(),
            shown_offset,
            "raw offset {raw_offset}"
        );
    }
    // The window is set up with the number of shown candles: with the last unit (10, 11) left
    // out, two units are visible
    app.set_offset(2);
    let (shown, g) = shown_geom(&app);
    let g = g.expect("geometry");
    assert_eq!((g.start, g.n), (0, 2));
    assert_eq!(shown.candles()[g.start + g.n - 1].open_time, 5 * MINUTE);
}

#[test]
fn merge_step_is_only_applied_where_the_timeframe_defines_it() {
    let mut app = app_with_minutes(600);
    app.view.agg = 5;
    assert_eq!(app.agg(), 5, "1m has a step of 5");
    let other = |ms: i64| {
        TIMEFRAMES
            .iter()
            .position(|t| t.ms == ms)
            .expect("timeframe")
    };
    let (five_min, fifteen_min, four_hour) = (other(300_000), other(900_000), other(14_400_000));
    for tf in [five_min, fifteen_min, four_hour] {
        app.series_mut(app.symbol, tf).candles = (0..300).map(|i| candle(i, 1.0)).collect();
    }
    assert_eq!(
        app.shown_for(app.symbol, five_min).agg(),
        1,
        "5 is undefined for 5m"
    );
    assert_eq!(
        app.shown_for(app.symbol, fifteen_min).agg(),
        1,
        "5 is undefined for 15m"
    );
    assert_eq!(
        app.shown_for(app.symbol, four_hour).agg(),
        1,
        "5 is undefined for 4h"
    );
    assert_eq!(app.shown_for(app.symbol, TF_1M).agg(), 5);

    // Changing the timeframe resets merging, the candle width stays
    app.view.pitch = 4;
    app.set_timeframe(four_hour);
    assert_eq!((app.view.agg, app.view.pitch), (1, 4));
    // A step defined on 4h does not carry over to another timeframe in the multi-pane layout
    app.view.agg = 2;
    assert_eq!(app.shown_for(app.symbol, four_hour).agg(), 2);
    assert_eq!(
        app.shown_for(app.symbol, TF_1M).agg(),
        2,
        "2 is defined for 1m"
    );

    // It also starts clean when navigating to a date range
    let t0 = 1_700_000_000_000;
    app.go_to_range(t0, t0 + 7 * DAY).expect("valid range");
    assert_eq!(app.view.agg, 1);
}

#[test]
fn zooming_out_past_single_column_candles_merges_and_zooming_in_unmerges() {
    let mut app = app_with_minutes(4200);
    start_at_single_column(&mut app);
    assert_eq!(app.agg(), 1);

    // Each step packs more candles into a column: 4200 candles fit into 100 columns 30 at a time
    // (at 60, 70 units would remain; since all are already visible one cannot zoom out further)
    let mut levels = vec![(app.view.pitch, app.agg())];
    for _ in 0..40 {
        app.zoom(1, PLOT_W);
        levels.push((app.view.pitch, app.agg()));
    }
    levels.dedup();
    assert_eq!(
        levels,
        vec![
            (1, 1),
            (1, 2),
            (1, 3),
            (1, 5),
            (1, 8),
            (1, 12),
            (1, 20),
            (1, 30)
        ]
    );
    assert_eq!(app.view.offset, 0, "the live end is not left");
    assert_eq!(app.view.visible, 100 * 30);
    let shown = app.shown();
    assert_eq!(shown.candles().len(), 140);
    let last = shown.candles().last().expect("a candle exists");
    assert_eq!(last.open_time, 4170 * MINUTE);
    assert_eq!(last.close, 105.0 + 4199.0, "close of the newest candle");
    drop(shown);
    assert_eq!(
        app.active_toast().map(|t| t.msg.as_str()),
        Some("Wide view: 30 candles per column (30m)")
    );

    // The zoom ladder descends again: first merging is undone, then the candle widens
    let mut levels = vec![(app.view.pitch, app.agg())];
    for _ in 0..40 {
        app.zoom(-1, PLOT_W);
        levels.push((app.view.pitch, app.agg()));
    }
    levels.dedup();
    let mut want: Vec<(usize, usize)> = vec![
        (1, 30),
        (1, 20),
        (1, 12),
        (1, 8),
        (1, 5),
        (1, 3),
        (1, 2),
        (1, 1),
    ];
    want.extend((2..=MAX_PITCH).map(|p| (p, 1)));
    assert_eq!(levels, want);
    assert_eq!(app.view.offset, 0);
}

#[test]
fn merging_stops_once_the_whole_series_fits_on_screen() {
    // 240 candles in a 100-column area: 120 units of 2 fit, 80 units of 3 already show all of them
    let mut app = app_with_minutes(240);
    start_at_single_column(&mut app);
    app.zoom(1, PLOT_W);
    assert_eq!(app.agg(), 2);
    app.zoom(1, PLOT_W);
    assert_eq!(
        app.agg(),
        2,
        "cannot zoom out while the whole series is visible"
    );
    // When the terminal shrinks a new step opens (80 units do not fit in 60 columns), 48 units
    // of 5 fit
    app.sync_visible(60);
    app.zoom(1, 60);
    assert_eq!(app.agg(), 3);
    app.sync_visible(60);
    app.zoom(1, 60);
    assert_eq!(app.agg(), 3);

    // No merging at all on a series shorter than the screen
    let mut small = app_with_minutes(100);
    start_at_single_column(&mut small);
    small.zoom(1, PLOT_W);
    assert_eq!((small.view.pitch, small.view.agg), (1, 1));
}

#[test]
fn merging_keeps_the_time_under_the_cursor_through_a_round_trip() {
    let mut app = app_with_minutes(4200);
    // Window scrolled into the past: the right-edge candle is 1500 minutes behind. Zooming out
    // opens the window to both sides of the cursor; at the widest level there is room for 70
    // units (70 × 20 candles) to the right of the cursor.
    for q in [0u16, 1, 7, 13, 50, 70] {
        start_at_single_column(&mut app);
        app.set_offset(1500);
        app.sync_visible(PLOT_W);
        let t0 = time_at(&app, q).expect("a candle under the cursor");

        // Zoom out six steps (1 -> 20 per column): after each step the unit under the cursor
        // contains the starting candle
        for _ in 0..6 {
            app.zoom_at(1, Some(q), PLOT_W);
            let t = time_at(&app, q).expect("a unit under the cursor");
            assert!(
                t <= t0 && t0 < t + app.agg() as i64 * MINUTE,
                "column {q}: unit {t} does not contain the starting candle ({t0})"
            );
        }
        assert_eq!(app.agg(), 20);

        // Six steps back: the same candle is again under the cursor
        for _ in 0..6 {
            app.zoom_at(-1, Some(q), PLOT_W);
        }
        assert_eq!((app.view.pitch, app.agg()), (1, 1));
        assert_eq!(time_at(&app, q), Some(t0), "column {q}: round trip");
    }
}

#[test]
fn zooming_out_near_the_newest_candles_holds_on_to_the_live_edge() {
    // If there are not enough candles on the right the window cannot go past the last candle: the
    // right edge holds on to the live edge and the content under the cursor shifts left (the same
    // rule as zooming on single-column candles)
    let mut app = app_with_minutes(4200);
    start_at_single_column(&mut app);
    app.set_offset(700);
    app.sync_visible(PLOT_W);
    for _ in 0..5 {
        app.zoom_at(1, Some(50), PLOT_W);
    }
    assert_eq!(
        app.agg(),
        12,
        "after 12s the right edge is still inside the series"
    );
    assert!(app.view.offset > 0);
    app.zoom_at(1, Some(50), PLOT_W);
    assert_eq!(app.agg(), 20);
    assert_eq!(
        app.view.offset, 0,
        "at 20 the window stops at the last candle"
    );
    assert_eq!(time_at(&app, 0), Some(4180 * MINUTE));
}

#[test]
fn merging_at_the_live_edge_keeps_the_last_candle_on_the_right() {
    let mut app = app_with_minutes(4200);
    for q in [0u16, 1, 2, 40] {
        start_at_single_column(&mut app);
        // Zooming out goes past the last candle and holds on to the right edge; the cursor's
        // column is irrelevant
        for _ in 0..7 {
            app.zoom_at(1, Some(q), PLOT_W);
        }
        assert_eq!(app.agg(), 30);
        assert_eq!(app.view.offset, 0, "column {q}: live end while zooming out");
        assert_eq!(
            time_at(&app, 0),
            Some(4170 * MINUTE),
            "the last unit is at the right edge"
        );
        let t = time_at(&app, q).expect("a unit under the cursor");

        // Zooming in over the last unit keeps the last candles on screen; over another unit the
        // cursor's time stays in place (the window pulls in from the live edge)
        for _ in 0..7 {
            app.zoom_at(-1, Some(q), PLOT_W);
        }
        assert_eq!((app.view.pitch, app.agg()), (1, 1));
        if q == 0 {
            assert_eq!(app.view.offset, 0);
            assert_eq!(time_at(&app, 0), Some(4199 * MINUTE));
        } else {
            assert_eq!(time_at(&app, q), Some(t), "column {q}: cursor time");
        }
    }
    // The keyboard (no cursor) at the live edge always keeps the last candle at the right edge
    let mut app = app_with_minutes(4200);
    start_at_single_column(&mut app);
    for _ in 0..20 {
        app.zoom(1, PLOT_W);
    }
    assert_eq!((app.view.pitch, app.agg()), (1, 30));
    assert_eq!(app.view.offset, 0);
    for _ in 0..20 {
        app.zoom(-1, PLOT_W);
    }
    assert_eq!(app.view.pitch, MAX_PITCH);
    assert_eq!(app.view.offset, 0);
}

#[test]
fn navigation_counts_raw_candles_while_merging() {
    let mut app = app_with_minutes(4200);
    start_at_single_column(&mut app);
    for _ in 0..7 {
        app.zoom(1, PLOT_W);
    }
    assert_eq!(app.agg(), 30);
    assert_eq!(app.view.visible, 3000);
    // Go to the oldest candle: the window shows the start of the series
    app.to_oldest();
    assert_eq!(app.view.offset, 4200 - 3000);
    assert_eq!(
        time_at(&app, 99),
        Some(0),
        "the series' first candle is at the left edge"
    );
    assert_eq!(time_at(&app, 0), Some(99 * 30 * MINUTE));
    // Panning is done in raw candles: 30 candles = one merged candle
    app.pan(30);
    assert_eq!(time_at(&app, 0), Some(100 * 30 * MINUTE));
    app.pan(-30);
    assert_eq!(time_at(&app, 0), Some(99 * 30 * MINUTE));
    // Half a window back from live: half of the number of visible raw candles
    app.to_live();
    app.toggle_follow();
    assert_eq!(app.view.offset, 1500);
    assert_eq!(time_at(&app, 0), Some(89 * 30 * MINUTE));
    app.toggle_follow();
    assert_eq!(app.view.offset, 0);
}

#[test]
fn stale_zoom_anchor_is_replaced_after_panning() {
    // Even if the cursor stays in the same column, the old anchor is invalid once the window has
    // panned
    let mut app = app_with_minutes(4200);
    start_at_single_column(&mut app);
    app.set_offset(700);
    app.zoom_at(1, Some(50), PLOT_W);
    let anchor = app.view.zoom_anchor.expect("the anchor is set");
    app.pan(200);
    app.sync_visible(PLOT_W);
    let t = time_at(&app, 50).expect("a candle");
    app.zoom_at(1, Some(50), PLOT_W);
    let after = app.view.zoom_anchor.expect("anchor");
    assert_ne!(after.time, anchor.time, "the anchor is read again");
    assert_eq!(after.time, t);
}
