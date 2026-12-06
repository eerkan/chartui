//! Integration tests exercising the behavior through the public API of the application with a
//! price-based chart (Renko, Line Break, Kagi, Point & Figure, range bars, volume bars): the
//! shown units, the window counted in units, zooming without merging, keeping the place when the
//! chart type or the unit size changes, the unit sizes chosen by the user, and the anchor.

use chartui::app::*;
use chartui::config::Config;
use chartui::indicators::bricks::{anchor, build, build_from};
use chartui::input::{Effect, execute_command};
use chartui::strategy::{StrategyId, run_backtest};

mod common;

const MINUTE: i64 = 60_000;
const HOUR: i64 = 3_600_000;
const PLOT_W: u16 = 100;

/// One candle of the sawtooth: the close rises 5 a candle for eight candles and falls back the
/// same way.
fn sawtooth(open_time: i64, i: usize) -> Candle {
    let step = i % 16;
    let close = 100.0
        + 5.0
            * if step < 8 {
                step as f64
            } else {
                (16 - step) as f64
            };
    let open = if step == 0 { 100.0 } else { close - 5.0 };
    Candle {
        open_time,
        open,
        high: open.max(close) + 1.0,
        low: open.min(close) - 1.0,
        close,
        volume: 1.0,
        ..Candle::default()
    }
}

/// The selected 1m series with a sawtooth, 600 candles long. `shift` moves every candle later
/// in time.
fn app_with_sawtooth(shift: i64) -> App {
    let mut app = App::new();
    app.set_timeframe(TF_1M);
    app.series_mut(app.symbol, TF_1M).candles = (0..600)
        .map(|i| sawtooth(shift + i as i64 * MINUTE, i))
        .collect();
    app
}

/// Open time of the first raw candle of the oldest unit.
fn first_unit_time(app: &App) -> Option<i64> {
    let (a, _) = app.shown().raw_span(0)?;
    app.cur().candles.get(a).map(|c| c.open_time)
}

/// Whether the unit at the right edge of the window holds the candle that opens at `time`: at
/// the live end that is the newest candle or the newest unit.
fn right_edge_holds(app: &App, time: i64) -> bool {
    let shown = app.shown();
    let raw = &app.cur().candles;
    if shown.offset() == 0 && raw.last().is_some_and(|c| c.open_time == time) {
        return true;
    }
    let unit = shown.candles().len().saturating_sub(1) - shown.offset();
    shown
        .raw_span(unit)
        .is_some_and(|(a, b)| raw[a].open_time <= time && time <= raw[b].open_time)
}

/// `count` candles in front of the selected series, ending right before its first candle.
fn prepend_older(app: &mut App, count: usize) {
    let (sym, tf) = (app.symbol, app.timeframe);
    let first = app.cur().candles.first().map_or(0, |c| c.open_time);
    let mut older: Vec<Candle> = (0..count)
        .map(|k| sawtooth(first - (count - k) as i64 * MINUTE, 10_000 + k))
        .collect();
    older.append(&mut app.series_mut(sym, tf).candles);
    app.series_mut(sym, tf).candles = older;
}

/// Open time of the raw candle at the right edge of the window: the newest candle at the live
/// end, even when the newest candles have not formed a unit yet.
fn right_edge_time(app: &App) -> Option<i64> {
    let shown = app.shown();
    if shown.offset() == 0 {
        return app.cur().candles.last().map(|c| c.open_time);
    }
    let unit = shown.candles().len().saturating_sub(1) - shown.offset();
    shown
        .raw_span(unit)
        .and_then(|(_, last)| app.cur().candles.get(last))
        .map(|c| c.open_time)
}

#[test]
fn a_price_based_chart_shows_units_and_never_merges() {
    let mut app = app_with_sawtooth(0);
    // A merge step left over from the wide view
    app.view.agg = 8;
    app.set_chart_mode(ChartMode::Renko);
    assert_eq!(app.view.agg, 1);
    // A merge step that turns up while the chart is price-based is ignored too
    app.view.agg = 8;
    assert_eq!(app.agg(), 1);
    let size = app.price_unit_size().expect("a Renko brick has a size");
    let raw = app.cur().candles.clone();
    let built = build(&raw, PriceChart::Renko, size);
    assert!(!built.units.is_empty(), "brick {size}");
    let shown = app.shown();
    assert_eq!(shown.candles(), built.units.as_slice());
    assert_eq!(shown.agg(), 1);
    for (i, _) in built.units.iter().enumerate() {
        assert_eq!(shown.raw_span(i), Some(built.spans[i]));
        // A raw candle lies in the unit that covers it
        let (first, last) = built.spans[i];
        for raw in first..=last {
            assert_eq!(shown.of_raw(raw), Some(i));
        }
    }
}

#[test]
fn the_window_counts_units_on_a_price_based_chart() {
    let mut app = app_with_sawtooth(0);
    app.set_chart_mode(ChartMode::Renko);
    app.sync_visible(PLOT_W);
    let visible = app.view.visible;
    assert_eq!(visible, 33);
    let units = app.shown().candles().len();
    assert!(units > visible * 2, "{units} units");
    // Panning moves by units: five units are five columns, not five candles. Positive goes
    // toward the live end, negative into the past
    app.set_offset(10);
    app.pan(5);
    assert_eq!(app.view.offset, 5);
    assert_eq!(app.shown().offset(), 5);
    app.pan(-2);
    assert_eq!(app.view.offset, 7);
    app.set_offset(-9);
    assert_eq!(app.view.offset, 0);
    app.set_offset(1_000_000);
    assert_eq!(app.view.offset, units - 1);
    app.to_live();
    assert_eq!(app.view.offset, 0);
    app.toggle_follow();
    assert_eq!(app.view.offset, visible / 2);
    // The oldest column is the first unit: nothing is left of the window
    app.to_oldest();
    assert_eq!(app.view.offset, units.saturating_sub(visible));
    let mut view = app.view.clone();
    view.offset = app.shown().offset();
    let g = chartui::chart::geom(
        ratatui::layout::Rect::new(0, 0, PLOT_W + chartui::chart::AXIS_W, 30),
        units,
        &view,
    )
    .expect("geometry");
    assert_eq!((g.start, g.n), (0, visible));
}

#[test]
fn zooming_out_stops_at_single_columns_on_a_price_based_chart() {
    let mut app = app_with_sawtooth(0);
    app.set_chart_mode(ChartMode::LineBreak);
    app.view.pitch = MIN_PITCH;
    for _ in 0..5 {
        app.zoom(1, PLOT_W);
    }
    // No merged view on a chart that already shows one unit per column
    assert_eq!(app.view.pitch, MIN_PITCH);
    assert_eq!(app.view.agg, 1);
    assert_eq!(app.agg(), 1);
    app.zoom(-1, PLOT_W);
    assert_eq!(app.view.pitch, MIN_PITCH + 1);
    assert_eq!(app.view.agg, 1);
}

#[test]
fn zooming_keeps_the_unit_under_the_cursor_in_place() {
    let mut app = app_with_sawtooth(0);
    app.set_chart_mode(ChartMode::Kagi);
    app.set_offset(40);
    app.sync_visible(PLOT_W);
    // The raw candles of the unit `q` columns from the right edge of the plot, read like the
    // drawing does
    let under = |app: &App, q: u16| {
        let shown = app.shown();
        let mut view = app.view.clone();
        view.offset = shown.offset();
        let g = chartui::chart::geom(
            ratatui::layout::Rect::new(0, 0, PLOT_W + chartui::chart::AXIS_W, 30),
            shown.candles().len(),
            &view,
        )?;
        let i = g.candle_at(g.right() - 1 - q)?;
        shown.raw_span(g.start + i)
    };
    let edge = under(&app, 0);
    let cursor = under(&app, 10);
    assert_ne!(edge, cursor);
    for _ in 0..4 {
        app.zoom_at(-1, Some(10), PLOT_W);
        assert_eq!(under(&app, 10), cursor);
    }
    assert_eq!(app.view.pitch, AUTO_PITCH + 4);
    for _ in 0..4 {
        app.zoom_at(1, Some(10), PLOT_W);
        assert_eq!(under(&app, 10), cursor);
    }
    // Back at the starting width, the window is where it was
    assert_eq!(app.view.pitch, AUTO_PITCH);
    assert_eq!(under(&app, 0), edge);
    // At the live end, zooming around the right edge keeps the newest unit there
    app.to_live();
    let newest = under(&app, 0);
    for _ in 0..2 {
        app.zoom_at(-1, Some(0), PLOT_W);
        assert_eq!(under(&app, 0), newest);
    }
    assert_eq!(app.view.offset, 0);
}

#[test]
fn older_candles_are_requested_when_the_window_reaches_the_first_unit() {
    for shift in [0, HOUR] {
        let mut app = app_with_sawtooth(shift);
        app.set_chart_mode(ChartMode::Renko);
        app.sync_visible(PLOT_W);
        app.series_mut(app.symbol, TF_1M).loaded = true;
        let units = app.shown().candles().len();
        let want_older = |app: &App| app.series(app.symbol, TF_1M).unwrap().want_older;
        // In the middle of the chart there is no reason to fetch
        app.set_offset(units as i64 / 2);
        assert!(!want_older(&app), "shift {shift}");
        // The first unit is in view: the start of the loaded history is reached, whether or
        // not the anchor is the first candle
        app.set_offset(units as i64 - 1);
        assert!(want_older(&app), "shift {shift}");
    }
}

#[test]
fn switching_the_chart_type_keeps_the_window_in_place() {
    let mut app = app_with_sawtooth(0);
    let total = app.total();
    // From the merged wide view, panned into history
    app.view.pitch = MIN_PITCH;
    for _ in 0..7 {
        app.zoom(1, PLOT_W);
    }
    assert!(app.agg() > 1, "the series is merged");
    app.set_offset(200);
    let right = total - 1 - 200;
    app.set_chart_mode(ChartMode::Renko);
    assert_eq!(app.view.agg, 1);
    let shown = app.shown();
    let unit = shown.of_raw(right).expect("the candle is behind a brick");
    assert_eq!(app.view.offset, shown.candles().len() - 1 - unit);
    let edge = shown.raw_span(unit).map(|s| s.1);
    drop(shown);
    // Between price-based charts, and back to candles: the candle at the right edge stays there
    for mode in [ChartMode::LineBreak, ChartMode::Kagi] {
        app.set_chart_mode(mode);
        let shown = app.shown();
        let last = shown.candles().len() - 1 - app.view.offset;
        assert_eq!(shown.of_raw(edge.unwrap()), Some(last), "{mode:?}");
    }
    // Out of units the window ends with the raw candle its last unit ends with
    app.set_chart_mode(ChartMode::Candles);
    let back = total - 1 - app.view.offset;
    assert!(Some(back) >= edge, "back {back}, edge {edge:?}");
    // The window still counts candles: half a window back is half a window of candles
    app.sync_visible(PLOT_W);
    app.to_live();
    app.toggle_follow();
    assert_eq!(app.view.offset, app.view.visible / 2);
}

#[test]
fn switching_to_candles_from_the_live_end_returns_to_the_live_end() {
    let mut app = app_with_sawtooth(0);
    app.set_chart_mode(ChartMode::Renko);
    app.set_chart_mode(ChartMode::Candles);
    assert_eq!(app.view.offset, 0);
    // From the oldest unit: the window ends with the candle the first column was formed at
    app.set_chart_mode(ChartMode::LineBreak);
    app.sync_visible(PLOT_W);
    app.to_oldest();
    assert!(app.view.offset > 0);
    let first = app.shown().raw_span(0).map(|s| s.1);
    app.set_chart_mode(ChartMode::Candles);
    assert!(Some(app.total() - 1 - app.view.offset) >= first);
    assert!(app.view.offset < app.total());
}

#[test]
fn a_price_based_chart_without_units_is_empty_and_stays_so() {
    // A flat series forms no brick
    let mut app = App::new();
    app.set_timeframe(TF_1M);
    app.series_mut(app.symbol, TF_1M).candles = (0..50)
        .map(|i| Candle {
            open_time: i as i64 * MINUTE,
            open: 100.0,
            high: 100.0,
            low: 100.0,
            close: 100.0,
            ..Candle::default()
        })
        .collect();
    for mode in [ChartMode::Renko, ChartMode::LineBreak, ChartMode::Kagi] {
        app.set_chart_mode(mode);
        assert!(app.shown().candles().is_empty(), "{mode:?}");
        app.set_offset(30);
        assert_eq!(app.view.offset, 0);
        app.sync_visible(PLOT_W);
        app.zoom(-1, PLOT_W);
        assert_eq!(app.view.pitch, AUTO_PITCH, "nothing to zoom on");
        app.set_chart_mode(ChartMode::Candles);
        assert_eq!(app.view.offset, 0);
    }
}

#[test]
fn the_size_of_a_unit_and_the_atr_are_read_from_the_raw_candles() {
    let mut app = app_with_sawtooth(0);
    let raw = app.cur().candles.clone();
    let expected_atr = chartui::indicators::atr(&raw, app.indicators.atr_period)
        .last()
        .copied()
        .flatten();
    for mode in [ChartMode::Candles, ChartMode::HeikinAshi, ChartMode::Line] {
        app.set_chart_mode(mode);
        assert_eq!(app.price_unit_size(), None, "{mode:?}");
    }
    app.set_chart_mode(ChartMode::LineBreak);
    assert_eq!(app.price_unit_size(), None);
    let expected = unit_size(&raw, app.indicators.atr_period, MINUTE);
    assert!(expected > 0.0);
    for mode in [ChartMode::Renko, ChartMode::Kagi] {
        app.set_chart_mode(mode);
        assert_eq!(app.price_unit_size(), Some(expected), "{mode:?}");
        // The units carry no time: the ATR of the info strip stays that of the candles
        assert_eq!(app.current_atr(), expected_atr);
    }
}

// ---- Point & Figure, range bars and volume bars -------------------------------------------

#[test]
fn point_figure_range_and_volume_charts_show_their_units() {
    let mut app = app_with_sawtooth(0);
    let raw = app.cur().candles.clone();
    for (mode, chart, volume) in [
        (ChartMode::PointFigure, PriceChart::PointFigure, false),
        (ChartMode::RangeBars, PriceChart::RangeBars, false),
        (ChartMode::VolumeBars, PriceChart::VolumeBars, true),
    ] {
        app.set_chart_mode(mode);
        assert_eq!(app.view.chart_mode.price_chart(), Some(chart));
        let size = app
            .unit_size()
            .unwrap_or_else(|| panic!("{mode:?} has a size"));
        assert_eq!(matches!(size, UnitSize::Volume(_)), volume, "{mode:?}");
        let expected = build_from(&raw, chart, size.get(), anchor(&raw));
        assert!(!expected.units.is_empty(), "{mode:?}: size {size:?}");
        assert_eq!(app.shown().candles(), expected.units.as_slice(), "{mode:?}");
        assert_eq!(app.shown().offset(), 0);
        assert_eq!(app.agg(), 1);
        // The legend badge names the chart and its unit size
        let badge = app.unit_badge();
        assert!(badge.starts_with(chart.label()), "{badge}");
        assert!(badge.contains(&size.text(app.decimals())), "{badge}");
        // Only a size in prices is a price unit size
        assert_eq!(app.price_unit_size().is_some(), !volume, "{mode:?}");
        // Every unit lies in the series and carries the candles behind it
        for (i, (first, last)) in expected.spans.iter().enumerate() {
            assert_eq!(app.shown().raw_span(i), Some((*first, *last)));
        }
    }
}

#[test]
fn the_units_of_the_new_charts_are_drawn_as_letters_and_candles() {
    let mut app = app_with_sawtooth(0);
    app.set_chart_mode(ChartMode::PointFigure);
    // The volume bars of a series whose candles all have the same volume hold ten candles each
    app.set_chart_mode(ChartMode::VolumeBars);
    let units = app.shown().candles().to_vec();
    assert!(units.len() >= 50, "{} units", units.len());
    for unit in &units[..units.len() - 1] {
        assert!((9.5..=10.5).contains(&unit.volume), "{unit:?}");
        // A volume bar keeps the high and the low of its candles
        assert!(unit.high > unit.open.max(unit.close), "{unit:?}");
        assert!(unit.low < unit.open.min(unit.close), "{unit:?}");
    }
}

// ---- Unit sizes chosen by the user ---------------------------------------------------------

#[test]
fn a_fixed_unit_size_belongs_to_one_pair_timeframe_and_chart() {
    let mut app = app_with_sawtooth(0);
    app.set_chart_mode(ChartMode::Renko);
    let automatic = app.price_unit_size().expect("the automatic brick size");
    app.config_dirty = false;
    assert_eq!(execute_command(&mut app, "renko 7"), Effect::None);
    assert_eq!(app.price_unit_size(), Some(7.0));
    assert!(app.config_dirty, "the size is saved with the settings");
    // The units follow the size
    let raw = app.cur().candles.clone();
    assert_eq!(
        app.shown().candles(),
        build(&raw, PriceChart::Renko, 7.0).units.as_slice()
    );
    // The legend marks a fixed size with a star and names the size in prices
    let dec = app.decimals();
    assert_eq!(app.unit_badge(), format!("Renko {} *", fmt_price(7.0, dec)));
    assert_eq!(
        app.active_toast().map(|t| t.msg.clone()),
        Some(format!(
            "Renko brick size: {} (fixed for BTCUSDT 1m)",
            fmt_price(7.0, dec)
        ))
    );
    // Another chart of the same series and the same chart of another series keep their
    // automatic size
    app.set_chart_mode(ChartMode::Kagi);
    assert_ne!(app.price_unit_size(), Some(7.0));
    app.set_chart_mode(ChartMode::Renko);
    assert_eq!(app.price_unit_size(), Some(7.0));
    let other = app.add_or_select_symbol(SymbolInfo::new("SOLUSDT", "SOL", 2));
    app.series_mut(other, TF_1M).candles = raw.clone();
    assert_ne!(app.price_unit_size(), Some(7.0), "another pair");
    app.set_symbol(0);
    assert_eq!(app.price_unit_size(), Some(7.0));

    // An argument that is no size names the usage and changes nothing
    for bad in ["renko wide", "renko 0", "renko -5", "renko 0x"] {
        assert_eq!(execute_command(&mut app, bad), Effect::None);
        assert_eq!(
            app.active_toast().map(|t| t.msg.clone()),
            Some("Usage: :renko <size | N x | auto>".to_string()),
            "{bad}"
        );
        assert_eq!(app.price_unit_size(), Some(7.0), "{bad}");
    }

    // `auto` returns to the automatic size
    assert_eq!(execute_command(&mut app, "renko auto"), Effect::None);
    assert_eq!(app.price_unit_size(), Some(automatic));
    assert_eq!(
        app.unit_badge(),
        format!("Renko {}", fmt_price(automatic, dec))
    );

    // Without an argument the command shows the chart and says what its size is
    app.set_chart_mode(ChartMode::Candles);
    app.config_dirty = false;
    assert_eq!(execute_command(&mut app, "renko"), Effect::None);
    assert_eq!(app.view.chart_mode, ChartMode::Renko);
    assert_eq!(
        app.active_toast().map(|t| t.msg.clone()),
        Some(format!(
            "Renko brick size: {} (automatic)",
            fmt_price(automatic, dec)
        ))
    );
}

#[test]
fn a_multiple_of_the_automatic_size_belongs_to_one_chart() {
    let mut app = app_with_sawtooth(0);
    app.set_chart_mode(ChartMode::Kagi);
    let automatic = app.price_unit_size().expect("the automatic reversal");
    assert_eq!(execute_command(&mut app, "kagi 2x"), Effect::None);
    assert_eq!(app.view.chart_mode, ChartMode::Kagi);
    assert_eq!(app.price_unit_size(), Some(automatic * 2.0));
    assert_eq!(
        app.unit_badge(),
        format!("Kagi {} (2x)", fmt_price(automatic * 2.0, app.decimals()))
    );
    assert_eq!(
        app.active_toast().map(|t| t.msg.clone()),
        Some(format!(
            "Kagi line size: {} (2x the automatic size)",
            fmt_price(automatic * 2.0, app.decimals())
        ))
    );
    // The multiple holds for every pair and timeframe of that chart, and for that chart only
    let other = app.add_or_select_symbol(SymbolInfo::new("SOLUSDT", "SOL", 2));
    let mut candles = app.cur().candles.clone();
    for c in &mut candles {
        c.open_time += 500 * HOUR;
    }
    app.series_mut(other, TF_1M).candles = candles;
    app.set_symbol(other);
    let automatic = unit_size(
        &app.cur().candles.clone(),
        app.indicators.atr_period,
        MINUTE,
    );
    assert_eq!(execute_command(&mut app, "kagi 3x"), Effect::None);
    assert_eq!(app.price_unit_size(), Some(automatic * 3.0));
    app.set_chart_mode(ChartMode::Renko);
    assert_ne!(app.price_unit_size(), Some(automatic * 3.0));

    // A decimal multiple, written with a comma too; one out of range is no multiple
    app.set_chart_mode(ChartMode::Kagi);
    assert_eq!(execute_command(&mut app, "kagi 1,5x"), Effect::None);
    assert_eq!(app.price_unit_size(), Some(automatic * 1.5));
    assert!(
        app.unit_badge().ends_with("(1.50x)"),
        "{}",
        app.unit_badge()
    );
    assert_eq!(execute_command(&mut app, "kagi 1000x"), Effect::None);
    assert!(
        (app.active_toast()
            .map(|t| t.msg.as_str())
            .unwrap_or_default())
        .starts_with("Usage:")
    );
    // A fixed size replaces the multiple, and the other way round
    assert_eq!(execute_command(&mut app, "kagi 25"), Effect::None);
    assert_eq!(app.price_unit_size(), Some(25.0));
    assert!(app.unit_badge().ends_with('*'));
    assert_eq!(execute_command(&mut app, "kagi 2x"), Effect::None);
    assert_eq!(app.price_unit_size(), Some(automatic * 2.0));
}

#[test]
fn the_unit_sizes_are_saved_with_the_settings() {
    let mut app = app_with_sawtooth(0);
    assert_eq!(execute_command(&mut app, "renko 7"), Effect::None);
    assert_eq!(execute_command(&mut app, "kagi 2x"), Effect::None);
    assert_eq!(execute_command(&mut app, "vbar 500"), Effect::None);
    let text = toml::to_string_pretty(&Config::from_app(&app)).expect("toml");
    assert!(text.contains(r#""BTCUSDT:1m:renko" = 7.0"#), "{text}");
    assert!(text.contains("kagi = 2.0"), "{text}");
    assert!(text.contains(r#""BTCUSDT:1m:volume" = 500.0"#), "{text}");

    // A file written before the unit sizes existed
    let legacy = Config::parse("").expect("parse");
    assert!(legacy.unit_sizes.is_empty());

    let mut back = App::new();
    Config::parse(&text).expect("parse").apply_to(&mut back);
    assert_eq!(back.unit_sizes, app.unit_sizes);
    for (mode, expected) in [(ChartMode::Renko, 7.0), (ChartMode::VolumeBars, 500.0)] {
        back.set_chart_mode(mode);
        assert_eq!(back.unit_size().map(UnitSize::get), Some(expected));
        assert_eq!(back.unit_badge(), {
            back.set_chart_mode(mode);
            app.set_chart_mode(mode);
            app.unit_badge()
        });
    }
    back.set_chart_mode(ChartMode::Kagi);
    assert!(back.unit_badge().contains("(2x)"), "{}", back.unit_badge());

    // Nothing chosen: nothing is written
    let plain = toml::to_string_pretty(&Config::from_app(&App::new())).expect("toml");
    assert!(!plain.contains("unit_sizes"), "{plain}");
}

#[test]
fn the_volume_bars_are_sized_by_a_volume() {
    let mut app = app_with_sawtooth(0);
    assert_eq!(execute_command(&mut app, "vbar 500"), Effect::None);
    assert_eq!(app.view.chart_mode, ChartMode::VolumeBars);
    assert_eq!(app.unit_size(), Some(UnitSize::Volume(500.0)));
    // Not a price: nothing has formed yet, and the chart says what it waits for
    assert_eq!(app.price_unit_size(), None);
    assert_eq!(app.unit_badge(), "Volume 500.00 *");
    assert_eq!(
        app.active_toast().map(|t| t.msg.clone()),
        Some("Volume bar size: 500.00 (fixed for BTCUSDT 1m)".to_string())
    );
    // The automatic target is ten times the mean volume of a candle, a round number
    assert_eq!(execute_command(&mut app, "vbar auto"), Effect::None);
    let Some(UnitSize::Volume(target)) = app.unit_size() else {
        unreachable!("volume bars are sized in volume");
    };
    assert!((5.0..=15.0).contains(&target), "{target}");
    assert_eq!(
        app.active_toast().map(|t| t.msg.clone()),
        Some(format!("Volume bar size: {} (automatic)", fmt_vol(target)))
    );
    assert_eq!(execute_command(&mut app, "vbar 3x"), Effect::None);
    assert_eq!(app.unit_size(), Some(UnitSize::Volume(target * 3.0)));
}

#[test]
fn every_price_based_chart_has_a_size_command() {
    let mut app = app_with_sawtooth(0);
    for (name, mode) in [
        ("renko", ChartMode::Renko),
        ("kagi", ChartMode::Kagi),
        ("rbars", ChartMode::RangeBars),
        ("rb", ChartMode::RangeBars),
        ("pf", ChartMode::PointFigure),
        ("pnf", ChartMode::PointFigure),
        ("vbar", ChartMode::VolumeBars),
    ] {
        app.set_chart_mode(ChartMode::Candles);
        assert_eq!(
            execute_command(&mut app, &format!("{name} 3x")),
            Effect::None,
            "{name}"
        );
        assert_eq!(app.view.chart_mode, mode, "{name}");
        let automatic = unit_size(&app.cur().candles, app.indicators.atr_period, MINUTE);
        let expected = if mode.price_chart().is_some_and(PriceChart::sized_in_volume) {
            volume_target(&app.cur().candles, MINUTE)
        } else {
            automatic
        };
        assert_eq!(
            app.unit_size().map(UnitSize::get),
            Some(expected * 3.0),
            "{name}"
        );
    }
    // A chart without a size has no command
    app.set_chart_mode(ChartMode::Candles);
    execute_command(&mut app, "lb 5");
    assert_eq!(app.view.chart_mode, ChartMode::Candles);
    assert!(
        (app.active_toast()
            .map(|t| t.msg.as_str())
            .unwrap_or_default())
        .starts_with("Unknown command")
    );
}

#[test]
fn a_new_unit_size_keeps_the_window_over_the_same_time() {
    let mut app = app_with_sawtooth(0);
    app.set_chart_mode(ChartMode::Renko);
    app.sync_visible(PLOT_W);
    // Panned into history: the unit at the right edge stays there, wider or narrower
    for (offset, size) in [(30, "renko 3"), (45, "renko 8"), (120, "renko 1.5x")] {
        app.set_offset(offset);
        let before = right_edge_time(&app).expect("a candle at the right edge");
        assert_eq!(execute_command(&mut app, size), Effect::None);
        assert!(
            right_edge_holds(&app, before),
            "{size}: {:?} does not hold {before}",
            right_edge_time(&app)
        );
    }
    // At the live end the newest candles stay at the right edge
    app.set_offset(0);
    let newest = app.cur().candles.last().map(|c| c.open_time);
    assert_eq!(execute_command(&mut app, "renko 5"), Effect::None);
    assert_eq!(right_edge_time(&app), newest);
    assert_eq!(app.view.offset, 0);
}

// ---- The anchor ---------------------------------------------------------------------------

#[test]
fn the_units_keep_their_anchor_when_older_candles_are_loaded() {
    // 10:00 to 20:00: the first candle on a four-hour boundary opens at 12:00
    let mut app = app_with_sawtooth(10 * HOUR);
    app.set_chart_mode(ChartMode::Renko);
    let raw = app.cur().candles.clone();
    assert_eq!(anchor(&raw), 120);
    let before = app.shown().candles().to_vec();
    let first = app.shown().raw_span(0).expect("a first unit");
    app.sync_visible(PLOT_W);
    app.set_offset(30);
    let right = right_edge_time(&app);
    assert!(app.config_dirty, "the anchor is saved with the settings");

    // 500 candles in front of the series, with an earlier boundary candle among them
    prepend_older(&mut app, 500);
    let raw = app.cur().candles.clone();
    assert_eq!(raw[140].open_time, 4 * HOUR);
    assert_ne!(anchor(&raw), 620, "the first boundary candle moved");
    // Nothing changed for the chart: the same units, the same window
    assert_eq!(app.shown().candles(), before.as_slice());
    assert_eq!(
        app.shown().raw_span(0),
        Some((first.0 + 500, first.1 + 500))
    );
    assert_eq!(right_edge_time(&app), right);

    // The user reaches the first unit: the units now reach further back, from the earliest
    // candle they can start at, and the window keeps the time it shows
    app.set_offset(i64::MAX);
    let at_edge = right_edge_time(&app);
    let oldest = app.view.offset;
    let size = app.price_unit_size().expect("size");
    let expected = build_from(&raw, PriceChart::Renko, size, 140);
    assert_eq!(app.shown().candles(), expected.units.as_slice());
    assert!(app.shown().candles().len() > before.len());
    assert_eq!(right_edge_time(&app), at_edge);
    // Older units are in reach on the left
    app.set_offset(i64::MAX);
    assert!(
        app.view.offset > oldest,
        "more units to the left of the first one"
    );
    // The oldest unit is in reach
    app.to_oldest();
    let shown = app.shown();
    assert_eq!(
        shown.candles().len().saturating_sub(shown.offset()),
        app.view.visible
    );
    assert_eq!(app.shown().raw_span(0), Some(expected.spans[0]));
}

#[test]
fn the_anchor_is_chosen_once_per_series() {
    // 10:00 to 20:00: the first candle on a four-hour boundary opens at 12:00
    let mut app = app_with_sawtooth(10 * HOUR);
    app.set_chart_mode(ChartMode::Renko);
    app.sync_visible(PLOT_W);
    let first = app.shown().raw_span(0).expect("a first unit");
    assert_eq!(app.cur().candles[first.0].open_time, 12 * HOUR);
    let feed = |app: &mut App, k: usize| {
        let c = sawtooth((10 * HOUR) + k as i64 * MINUTE, k);
        app.apply_kline(app.symbol, TF_1M, c);
    };
    // The anchor stays while the series grows with the live end: a series with an anchor keeps
    // candles up to the backtest limit, not the usual 720
    for k in 600..900 {
        feed(&mut app, k);
    }
    assert_eq!(app.cur().candles.len(), 900);
    assert_eq!(app.shown().raw_span(0), Some(first));
    // Another series of the same symbol, not on screen, keeps the usual number
    app.series_mut(app.symbol, 6).candles = app.cur().candles[..600].to_vec();
    for k in 900..1_200 {
        let c = sawtooth((10 * HOUR) + k as i64 * MINUTE, k);
        app.apply_kline(app.symbol, 6, c);
        app.apply_kline(app.symbol, TF_1M, c);
    }
    assert_eq!(
        app.series(app.symbol, 6).map(|s| s.candles.len()),
        Some(720)
    );
    assert_eq!(app.cur().candles.len(), 1_200);
    assert_eq!(app.shown().raw_span(0), Some(first));

    // Panned into history. When the anchor candle is trimmed the units start at the first
    // boundary candle left in the series, and the window keeps its time at that moment
    app.sync_visible(PLOT_W);
    app.set_offset(40);
    let mut trimmed_at = None;
    for k in 1_200..3_300 {
        // The candle at the right edge before the candle arrives
        let before = right_edge_time(&app);
        feed(&mut app, k);
        if app.cur().candles[0].open_time > 12 * HOUR {
            trimmed_at = Some(k);
            assert!(
                right_edge_holds(&app, before.expect("a candle at the right edge")),
                "the window keeps its time: {:?}",
                right_edge_time(&app)
            );
            break;
        }
    }
    let k = trimmed_at.expect("the anchor candle is trimmed");
    assert_eq!(app.cur().candles.len(), 3_000);
    let raw = app.cur().candles.clone();
    let size = app.price_unit_size().expect("size");
    let expected = build_from(&raw, PriceChart::Renko, size, anchor(&raw));
    assert_eq!(app.shown().candles(), expected.units.as_slice());
    // The next boundary candle, four hours later, is the new anchor
    assert_eq!(
        app.shown().raw_span(0).map(|(a, _)| raw[a].open_time),
        Some(16 * HOUR)
    );

    // The new anchor is kept too: the first unit still starts at the same candle
    app.set_offset(50);
    let anchor_time = first_unit_time(&app);
    for k in k + 1..k + 200 {
        feed(&mut app, k);
    }
    assert_eq!(first_unit_time(&app), anchor_time);
    assert_eq!(anchor_time, Some(16 * HOUR));
}

#[test]
fn the_anchor_is_saved_with_the_settings_and_survives_a_restart() {
    let mut app = app_with_sawtooth(10 * HOUR);
    app.set_chart_mode(ChartMode::Renko);
    let units = app.shown().candles().to_vec();
    let text = toml::to_string_pretty(&Config::from_app(&app)).expect("toml");
    assert!(
        text.contains(&format!(r#""BTCUSDT:1m" = {}"#, 12 * HOUR)),
        "{text}"
    );

    let mut back = App::new();
    Config::parse(&text).expect("parse").apply_to(&mut back);
    assert_eq!(back.view.chart_mode, ChartMode::Renko);
    // The same history is loaded again: the same units
    back.series_mut(back.symbol, TF_1M).candles = app.cur().candles.clone();
    assert_eq!(back.shown().candles(), units.as_slice());
    // After a longer time only newer candles are loaded and the anchor is not among them: the
    // units start at the first boundary candle of the loaded history
    let fresh = app_with_sawtooth(25 * HOUR);
    back.series_mut(back.symbol, TF_1M).candles = fresh.cur().candles.clone();
    let raw = back.cur().candles.clone();
    let size = back.price_unit_size().expect("size");
    let expected = build_from(&raw, PriceChart::Renko, size, anchor(&raw));
    assert_eq!(back.shown().candles(), expected.units.as_slice());
    assert_ne!(back.shown().candles(), units.as_slice());

    // A file written before the anchors existed
    let legacy = Config::parse(&text.replace("[anchors]", "# [anchors]")).expect("parse");
    assert!(legacy.anchors.is_empty());
    let plain = toml::to_string_pretty(&Config::from_app(&App::new())).expect("toml");
    assert!(!plain.contains("anchors"), "{plain}");
}

#[test]
fn a_history_range_ignores_the_remembered_anchor() {
    let mut app = app_with_sawtooth(10 * HOUR);
    app.set_chart_mode(ChartMode::Renko);
    // The series now shows another stretch of time
    let other = app_with_sawtooth(100 * HOUR);
    {
        let s = app.series_mut(app.symbol, TF_1M);
        s.candles = other.cur().candles.clone();
        s.range = Some((100 * HOUR, 110 * HOUR));
    }
    let raw = app.cur().candles.clone();
    let size = app.price_unit_size().expect("size");
    let expected = build_from(&raw, PriceChart::Renko, size, anchor(&raw));
    assert_eq!(app.shown().candles(), expected.units.as_slice());
}

#[test]
fn at_most_sixty_four_anchors_are_remembered() {
    let mut anchors = Anchors::default();
    for k in 0..=MAX_ANCHORS {
        anchors.insert(format!("PAIR{k}:1m"), k as i64);
    }
    assert_eq!(anchors.get("PAIR0:1m"), None, "the oldest entry made room");
    assert_eq!(anchors.get("PAIR1:1m"), Some(1));
    assert_eq!(
        anchors.get(&format!("PAIR{MAX_ANCHORS}:1m")),
        Some(MAX_ANCHORS as i64)
    );
    anchors.insert("PAIR1:1m".to_string(), 99);
    assert_eq!(
        anchors.get("PAIR1:1m"),
        Some(99),
        "an entry is updated in place"
    );
    anchors.remove("PAIR1:1m");
    assert_eq!(anchors.get("PAIR1:1m"), None);
}

#[test]
fn every_series_on_screen_gets_its_anchor() {
    let mut app = app_with_sawtooth(10 * HOUR);
    app.view.layout = LayoutMode::Mtf4;
    app.set_chart_mode(ChartMode::Kagi);
    app.sync_visible(PLOT_W);
    // Four timeframes of the same symbol
    let pair = app.info().pair.clone();
    for tf in MTF_TIMEFRAMES {
        let candles: Vec<Candle> = (0..300)
            .map(|i| sawtooth(10 * HOUR + i as i64 * TIMEFRAMES[tf].ms, i))
            .collect();
        let s = app.series_mut_by_pair(&pair, tf);
        s.candles = candles;
    }
    app.sync_visible(PLOT_W);
    let text = toml::to_string_pretty(&Config::from_app(&app)).expect("toml");
    for tf in MTF_TIMEFRAMES {
        assert!(
            text.contains(&format!(r#""{pair}:{}" = "#, TIMEFRAMES[tf].label)),
            "{text}"
        );
    }
}

#[test]
fn a_backtest_runs_over_the_units_of_a_price_based_chart() {
    let mut app = app_with_sawtooth(0);
    app.set_chart_mode(ChartMode::Renko);
    assert!(app.set_unit_size(PriceChart::Renko, "5").is_ok());
    let units = app.shown().candles().len();
    let raw = app.cur().candles.len();
    assert!(
        units > 40 && units != raw,
        "{units} bricks from {raw} candles"
    );
    // No Renko brick is ever still forming
    assert_eq!(app.backtest_len(), units);
    let report = app.backtest_strategy(StrategyId::Supertrend);
    assert_eq!(report.equity.len(), units);
    // The same numbers as a backtest over the units built on their own
    let own = app.with_backtest_candles(|c| {
        run_backtest(c, StrategyId::Supertrend, app.indicators, &app.backtest)
    });
    assert_eq!(report.net_return_pct, own.net_return_pct);
    assert_eq!(report.trades.len(), own.trades.len());
    // A backtest over the raw candles counts the candles instead
    let candles = app.cur().candles.clone();
    let over_raw = run_backtest(
        &candles,
        StrategyId::Supertrend,
        app.indicators,
        &app.backtest,
    );
    assert_eq!(over_raw.equity.len(), raw);
    assert_ne!(
        over_raw.trades.len(),
        report.trades.len(),
        "bricks trade at their own turns"
    );

    // The costs and the sides of the app are the ones used
    app.backtest.direction = chartui::strategy::Direction::Long;
    let long_only = app.backtest_strategy(StrategyId::Supertrend);
    assert!(long_only.trades.iter().all(|t| t.long));
    assert_eq!(app.sweep_strategy(StrategyId::Supertrend).len(), 7);
    assert_eq!(app.compare_strategies().len(), 5);
}

#[test]
fn a_backtest_leaves_out_what_is_still_forming() {
    // A range of 40: the sawtooth ends in a rising leg, inside a bar that is not complete
    let mut app = app_with_sawtooth(0);
    app.set_chart_mode(ChartMode::RangeBars);
    assert!(app.set_unit_size(PriceChart::RangeBars, "40").is_ok());
    let units = app.shown().candles().len();
    assert!(app.shown().forming(), "the last range bar is still forming");
    assert_eq!(app.backtest_len(), units - 1);

    // The newest candle opened a minute ago: it is still forming
    let mut app = app_with_sawtooth(now_ms() - 599 * MINUTE - 10_000);
    assert_eq!(app.backtest_len(), 599);
    // With two candles merged into a column, the newest column is open as well
    app.view.agg = 2;
    // Columns are cut at whole two minutes, so where the clock falls decides the count
    let columns = app.shown().candles().len();
    assert!(
        (300..=301).contains(&columns),
        "two candles a column: {columns}"
    );
    assert!(app.shown().forming());
    assert_eq!(app.backtest_len(), columns - 1);
    // History: every candle is closed
    assert_eq!(app_with_sawtooth(0).backtest_len(), 600);
}
