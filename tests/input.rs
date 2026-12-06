//! Integration tests exercising the behavior of the `input` module through its public API.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use tui_btc::app::{
    AlertKind, App, ChartMode, LayoutMode, MAX_PITCH, MIN_PITCH, Modal, PRICE_ZOOM_STEP, Severity,
    Side, SubPane, TF_1M, WHEEL_STEP_MS, fmt_datetime, now_ms, year_start_ms,
};
use tui_btc::input::*;
use tui_btc::strategy::{Direction, StrategyId};
use tui_btc::theme::ThemeId;

mod common;

use common::candle;

fn press(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)
}

#[test]
fn command_palette_executes_commands() {
    let mut app = App::new();
    assert_eq!(execute_command(&mut app, "add ETH"), Effect::None);
    assert_eq!(app.info().pair, "ETHUSDT");
    assert_eq!(execute_command(&mut app, "tf 1d"), Effect::None);
    assert_eq!(app.timeframe, 1);
    assert_eq!(execute_command(&mut app, "theme tokyo"), Effect::None);
    assert_eq!(app.view.theme, ThemeId::TokyoNight);
    assert_eq!(execute_command(&mut app, "split mtf"), Effect::None);
    assert_eq!(app.view.layout, LayoutMode::Mtf4);
    assert_eq!(execute_command(&mut app, "sub cvd"), Effect::None);
    assert_eq!(app.view.sub_pane, SubPane::Cvd);
    assert_eq!(execute_command(&mut app, "alert rsi>70"), Effect::None);
    assert_eq!(app.alerts[0].kind, AlertKind::RsiAbove);
    assert_eq!(execute_command(&mut app, "export csv"), Effect::ExportCsv);
    assert_eq!(execute_command(&mut app, "export html"), Effect::ExportHtml);
    assert_eq!(execute_command(&mut app, "export png"), Effect::ExportPng);
    assert_eq!(execute_command(&mut app, "export PNG"), Effect::ExportPng);
    assert_eq!(execute_command(&mut app, "q"), Effect::Quit);
}

#[test]
fn english_command_names_do_what_the_turkish_spellings_do() {
    let mut app = App::new();

    // `:date` opens the date range dialog
    for name in ["date", "range"] {
        app.modal = Modal::None;
        assert_eq!(execute_command(&mut app, name), Effect::None, "{name}");
        assert!(matches!(app.modal, Modal::DateRange { .. }), "{name}");
    }
    app.modal = Modal::None;

    // Toggle commands: the English name turns the switch on
    execute_command(&mut app, "percent");
    assert!(app.view.percent_scale);
    execute_command(&mut app, "log");
    assert!(app.view.log_scale);
    execute_command(&mut app, "structure");
    assert!(app.view.show_structure);
    execute_command(&mut app, "liquidation");
    assert!(app.view.show_liq);
    execute_command(&mut app, "sessions");
    assert!(app.view.show_sessions);

    // Value commands: both the name and the value are English
    execute_command(&mut app, "layout mtf");
    assert_eq!(app.view.layout, LayoutMode::Mtf4);
    execute_command(&mut app, "split 1");
    assert_eq!(app.view.layout, LayoutMode::Single);
    execute_command(&mut app, "timeframe 1h");
    assert_eq!(app.timeframe, 3);
    execute_command(&mut app, "timeframe 1d");
    assert_eq!(app.timeframe, 1);
    execute_command(&mut app, "mode candles");
    assert_eq!(app.view.chart_mode, ChartMode::Candles);
    execute_command(&mut app, "mode line");
    assert_eq!(app.view.chart_mode, ChartMode::Line);
    app.view.sub_pane = SubPane::Rsi;
    execute_command(&mut app, "sub off");
    assert_eq!(app.view.sub_pane, SubPane::None);

    // English names that open a window: each command opens its own dialog
    for (name, window) in [
        ("scanner", "Scanner"),
        ("heatmap", "Heatmap"),
        ("correlation", "Correlation"),
        ("arbitrage", "Exchanges"),
        ("backtest", "Backtest"),
        ("journal", "Paper"),
        ("settings", "IndSettings"),
        ("portfolio", "Portfolio"),
        ("depth", "DepthChart"),
        ("funding", "FundingHist"),
        ("radar", "Radar"),
        ("help", "Help"),
    ] {
        app.modal = Modal::None;
        assert_eq!(execute_command(&mut app, name), Effect::None, "{name}");
        let opened = format!("{:?}", app.modal);
        assert!(
            opened.starts_with(window),
            "{name}: expected {window}, got {opened}"
        );
    }

    // `:remove` drops the selected symbol from the watchlist
    app.modal = Modal::None;
    let before = app.symbols.len();
    execute_command(&mut app, "remove");
    assert_eq!(app.symbols.len(), before - 1);
    assert_eq!(execute_command(&mut app, "exit"), Effect::Quit);
    assert_eq!(execute_command(&mut app, "quit"), Effect::Quit);
}

#[test]
fn turkish_command_spellings_are_rejected() {
    let mut app = App::new();

    // Turkish command names are gone: each answers `Unknown command` and changes nothing
    for name in [
        "tarih", "tema", "periyot", "mod", "derinlik", "fonlama", "oturum", "lik", "git", "cikis",
        "yardim",
    ] {
        app.modal = Modal::None;
        assert_eq!(execute_command(&mut app, name), Effect::None, "{name}");
        assert_eq!(
            app.active_toast().map(|t| t.msg.clone()),
            Some(format!("Unknown command: :{name}")),
            "{name}"
        );
    }
    assert!(matches!(app.modal, Modal::None));

    // A Turkish spelling cannot undo what an English command did
    execute_command(&mut app, "percent");
    execute_command(&mut app, "log");
    execute_command(&mut app, "structure");
    execute_command(&mut app, "yuzde");
    execute_command(&mut app, "logaritmik");
    execute_command(&mut app, "yapi");
    assert!(app.view.percent_scale && app.view.log_scale && app.view.show_structure);

    // Turkish names of value commands are rejected too: the previous setting survives
    execute_command(&mut app, "timeframe 1h");
    execute_command(&mut app, "periyot 1d");
    assert_eq!(app.timeframe, 3);
    execute_command(&mut app, "mode candles");
    execute_command(&mut app, "mod line");
    assert_eq!(app.view.chart_mode, ChartMode::Candles);

    // The command word `ws` is known, but the Turkish sub-command fails with the usage message
    assert!(app.custom_workspaces[1].is_none());
    let layout_before = app.view.layout;
    assert_eq!(execute_command(&mut app, "ws kaydet 2"), Effect::None);
    assert_eq!(
        app.active_toast().map(|t| t.msg.as_str()),
        Some("Usage: :ws 1..4 (load) · :ws save 1..4 (save) · :ws reset 1..4 (delete)")
    );
    assert!(app.custom_workspaces[1].is_none());
    assert_eq!(app.view.layout, layout_before);
}

#[test]
fn date_range_presets_use_english_keys_only() {
    // `d`/`w`/`m`/`y` (day, week, month, year) select the presets; the former Turkish keys do
    // nothing
    let mut app = App::new();
    execute_command(&mut app, "date");
    assert!(matches!(app.modal, Modal::DateRange { .. }));
    let start = |app: &App| match &app.modal {
        Modal::DateRange { fields, .. } => fields[0].clone(),
        other => panic!("expected the date range window: {other:?}"),
    };
    // The fields hold `YYYY-MM-DD HH:MM`, so the word order is the time order
    on_key(&mut app, press('d'), 0);
    let day = start(&app);
    on_key(&mut app, press('w'), 0);
    let week = start(&app);
    on_key(&mut app, press('m'), 0);
    let month = start(&app);
    assert!(
        day > week && week > month,
        "day > week > month must go back in time: {day} {week} {month}"
    );
    // The year start is January 1, 00:00 local time; the fields hold it verbatim
    let now = now_ms();
    on_key(&mut app, press('y'), 0);
    assert_eq!(start(&app), fmt_datetime(year_start_ms(now)));
    // The former Turkish keys `g`/`h`/`a` are not presets any more: the fields stay as they are
    let before = start(&app);
    for key in ['g', 'h', 'a'] {
        on_key(&mut app, press(key), 0);
        assert_eq!(start(&app), before, "`{key}` must not change the range");
    }
}

#[test]
fn v4_shortcuts_toggle_vpvr_fib_scanner_portfolio_and_drawings() {
    let mut app = App::new();
    app.series_mut(0, TF_1M).candles = (0..40)
        .map(|i| tui_btc::app::Candle {
            open_time: i * 60_000,
            open: 100.0,
            high: 105.0,
            low: 95.0,
            close: 102.0,
            ..Default::default()
        })
        .collect();
    let geom = tui_btc::chart::geom(ratatui::layout::Rect::new(0, 0, 120, 30), 40, &app.view);

    on_key_with_geom(&mut app, press('V'), 100, geom);
    assert!(app.view.show_vpvr);
    on_key_with_geom(&mut app, press('F'), 100, geom);
    assert!(app.view.show_fib);
    on_key_with_geom(&mut app, press('D'), 100, geom);
    assert_eq!(app.hlines.len(), 1);
    on_key_with_geom(&mut app, press('T'), 100, geom);
    assert!(app.pending_trend.is_some());
    on_key_with_geom(&mut app, press('T'), 100, geom);
    assert_eq!(app.trendlines.len(), 1);

    on_key(&mut app, press('S'), 100);
    assert!(matches!(app.modal, Modal::Scanner { .. }));
    assert!(app.scanner_requested);
    on_key(
        &mut app,
        KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
        100,
    );
    on_key(&mut app, press('O'), 100);
    assert!(matches!(app.modal, Modal::Portfolio { .. }));
}

#[test]
fn v5_shortcuts_and_workspaces_work() {
    let mut app = App::new();
    let esc = KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE);

    on_key(&mut app, press('U'), 100);
    assert!(app.view.show_supertrend);
    on_key(&mut app, press('M'), 100);
    assert!(app.view.show_div);
    on_key(&mut app, press('.'), 100);
    assert_eq!(app.view.book_group, 1);
    on_key(&mut app, press(','), 100);
    assert_eq!(app.view.book_group, 0);

    on_key(
        &mut app,
        KeyEvent::new(KeyCode::F(4), KeyModifiers::NONE),
        100,
    );
    assert!(
        app.view.show_bb
            && app.view.show_supertrend
            && app.view.show_div
            && app.view.sub_pane == SubPane::Macd
    );

    for (ch, check) in [
        ('B', matches_backtest as fn(&Modal) -> bool),
        ('H', matches_heatmap),
        ('K', matches_corr),
        ('X', matches_exchanges),
        ('J', matches_paper),
        ('I', matches_ind),
    ] {
        on_key(&mut app, press(ch), 100);
        assert!(check(&app.modal), "key {ch} did not open a modal");
        on_key(&mut app, esc, 100);
        assert!(matches!(app.modal, Modal::None));
    }

    assert_eq!(execute_command(&mut app, "ws 3"), Effect::None);
    assert_eq!(app.view.layout, LayoutMode::Mtf4);
}

fn down() -> KeyEvent {
    KeyEvent::new(KeyCode::Down, KeyModifiers::NONE)
}

fn up() -> KeyEvent {
    KeyEvent::new(KeyCode::Up, KeyModifiers::NONE)
}

fn enter() -> KeyEvent {
    KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)
}

#[test]
fn v6_overlay_toggles_and_windows_work() {
    let mut app = App::new();
    let esc = KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE);

    on_key(&mut app, press('C'), 100);
    on_key(&mut app, press('Y'), 100);
    on_key(&mut app, press('n'), 100);
    assert!(app.view.show_ichimoku && app.view.show_structure && app.view.show_liq);
    assert!(app.config_dirty, "a view change is ready to be saved");

    // On timeframes above 4h the session lines are not drawn; the toggle flips on and says so
    app.set_timeframe(1); // 1d
    on_key(&mut app, press('Z'), 100);
    assert!(app.view.show_sessions);
    assert!(
        app.toast
            .as_ref()
            .is_some_and(|t| t.msg.contains("4h and lower")),
        "{:?}",
        app.toast
    );

    on_key(&mut app, press('E'), 100);
    assert!(matches!(app.modal, Modal::DepthChart) && app.depth_requested);
    on_key(&mut app, esc, 100);
    on_key(&mut app, press('N'), 100);
    assert!(
        matches!(app.modal, Modal::FundingHist)
            && app.extra_meta_requested
            && app.scanner_requested
    );
    on_key(&mut app, esc, 100);
    on_key(&mut app, press('R'), 100);
    assert!(matches!(app.modal, Modal::Radar { .. }) && app.scanner_requested);
    // Enter opens no symbol while the radar is empty
    on_key(&mut app, enter(), 100);
    assert!(matches!(app.modal, Modal::Radar { .. }));

    // The command palette flips the same keys
    assert_eq!(execute_command(&mut app, "ichi"), Effect::None);
    assert!(!app.view.show_ichimoku);
    assert_eq!(execute_command(&mut app, "depth"), Effect::None);
    assert!(matches!(app.modal, Modal::DepthChart));
}

#[test]
fn backtest_matrix_navigates_ranked_list() {
    let mut app = App::new();
    app.series_mut(0, TF_1M).candles = (0..160)
        .map(|i| {
            let p = 100.0 + (i as f64 * 0.31).sin() * 9.0;
            tui_btc::app::Candle {
                open_time: i * 60_000,
                open: p,
                high: p + 0.8,
                low: p - 0.8,
                close: p + 0.3,
                ..Default::default()
            }
        })
        .collect();

    on_key(&mut app, press('B'), 100);
    assert!(matches!(app.modal, Modal::Backtest { matrix: false, .. }));
    on_key(&mut app, press('m'), 100);
    let first = match app.modal {
        Modal::Backtest {
            strategy, matrix, ..
        } => {
            assert!(matrix);
            strategy
        }
        _ => unreachable!(),
    };
    on_key(&mut app, down(), 100);
    let moved = match app.modal {
        Modal::Backtest {
            strategy, matrix, ..
        } => {
            assert!(matrix);
            strategy
        }
        _ => unreachable!(),
    };
    assert_ne!(
        first, moved,
        "the down key advances one step in the ranked list"
    );
    on_key(&mut app, up(), 100);
    assert!(
        matches!(app.modal, Modal::Backtest { strategy, matrix: true, sweep: false } if strategy == first)
    );
    // Enter and m go back to the detail view; Esc closes
    on_key(&mut app, enter(), 100);
    assert!(matches!(app.modal, Modal::Backtest { matrix: false, .. }));
    on_key(&mut app, press('m'), 100);
    assert!(matches!(app.modal, Modal::Backtest { matrix: true, .. }));
    on_key(
        &mut app,
        KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
        100,
    );
    assert!(matches!(app.modal, Modal::None));
}

#[test]
fn workspace_save_load_and_reset() {
    let mut app = App::new();
    // Built-in F3: the MTF 2x2 workspace
    assert_eq!(execute_command(&mut app, "ws 3"), Effect::None);
    assert_eq!(app.view.layout, LayoutMode::Mtf4);

    // Save the current view (MTF + Ichimoku) to workspace 3
    app.view.show_ichimoku = true;
    assert_eq!(execute_command(&mut app, "ws save 3"), Effect::None);
    assert!(app.custom_workspaces[2].is_some());
    assert!(app.config_dirty);

    app.view.show_ichimoku = false;
    app.view.layout = LayoutMode::Single;
    assert_eq!(execute_command(&mut app, "ws 3"), Effect::None);
    assert_eq!(app.view.layout, LayoutMode::Mtf4);
    assert!(app.view.show_ichimoku, "the custom preset loads");

    // The F3 key uses the custom preset too
    app.view.show_ichimoku = false;
    on_key(
        &mut app,
        KeyEvent::new(KeyCode::F(3), KeyModifiers::NONE),
        100,
    );
    assert!(app.view.show_ichimoku);

    // Deleting it brings the built-in workspace back (the built-in F3 does not touch Ichimoku)
    assert_eq!(execute_command(&mut app, "ws reset 3"), Effect::None);
    assert!(app.custom_workspaces[2].is_none());
    assert_eq!(execute_command(&mut app, "ws 3"), Effect::None);
    assert_eq!(app.view.layout, LayoutMode::Mtf4);

    // Invalid usage: an out-of-range or missing number does not load anything
    app.view.layout = LayoutMode::Single;
    assert_eq!(execute_command(&mut app, "ws 9"), Effect::None);
    assert_eq!(execute_command(&mut app, "ws save"), Effect::None);
    assert_eq!(app.view.layout, LayoutMode::Single);
    assert!(
        app.toast
            .as_ref()
            .is_some_and(|t| t.severity == Severity::Error)
    );
}

#[test]
fn paper_atr_targets_and_journal_export() {
    let mut app = App::new();
    // A rising series with the constant range 3: ATR is 3 under every smoothing
    app.series_mut(0, TF_1M).candles = (0..40)
        .map(|i| tui_btc::app::Candle {
            open_time: i * 60_000,
            open: 100.0 + i as f64,
            high: 102.0 + i as f64,
            low: 99.0 + i as f64,
            close: 101.0 + i as f64,
            ..Default::default()
        })
        .collect();
    app.tickers[0].updated = 1; // the price is ready
    app.tickers[0].price = 140.0;

    on_key(&mut app, press('J'), 100);
    on_key(&mut app, press('s'), 100);
    let Modal::Paper { fields, side, .. } = &app.modal else {
        unreachable!()
    };
    assert_eq!(*side, Side::Long);
    // Long: TP = entry + 3×ATR, SL = entry − 1.5×ATR
    assert_eq!(fields[3], "149.0");
    assert_eq!(fields[4], "135.5");

    // Short: the targets are flipped to the other direction
    on_key(&mut app, press(' '), 100);
    on_key(&mut app, press('s'), 100);
    let Modal::Paper { fields, .. } = &app.modal else {
        unreachable!()
    };
    assert_eq!(fields[3], "131.0");
    assert_eq!(fields[4], "144.5");

    // e: export the trade journal as CSV (the window stays open)
    assert_eq!(on_key(&mut app, press('e'), 100), Effect::ExportPaperCsv);
    assert!(matches!(app.modal, Modal::Paper { .. }));
}

#[test]
fn atr_targets_need_data() {
    let mut app = App::new();
    on_key(&mut app, press('J'), 100);
    on_key(&mut app, press('s'), 100);
    let Modal::Paper { fields, .. } = &app.modal else {
        unreachable!()
    };
    assert!(
        fields[3].is_empty() && fields[4].is_empty(),
        "targets stay empty without data"
    );
    assert!(
        app.toast
            .as_ref()
            .is_some_and(|t| t.severity == Severity::Error)
    );
}

fn matches_backtest(m: &Modal) -> bool {
    matches!(m, Modal::Backtest { .. })
}
fn matches_heatmap(m: &Modal) -> bool {
    matches!(m, Modal::Heatmap { .. })
}
fn matches_corr(m: &Modal) -> bool {
    matches!(m, Modal::Correlation)
}
fn matches_exchanges(m: &Modal) -> bool {
    matches!(m, Modal::Exchanges)
}
fn matches_paper(m: &Modal) -> bool {
    matches!(m, Modal::Paper { .. })
}
fn matches_ind(m: &Modal) -> bool {
    matches!(m, Modal::IndSettings { .. })
}

#[test]
fn version_command_reports_package_version() {
    let mut app = App::new();
    assert_eq!(execute_command(&mut app, "version"), Effect::None);
    let expected = format!("tui-btc v{}", tui_btc::VERSION);
    assert_eq!(
        app.active_toast().map(|t| t.msg.clone()).as_deref(),
        Some(expected.as_str())
    );
    // Letter case does not matter: every English spelling reports the same version
    for alias in ["VERSION", "Version"] {
        execute_command(&mut app, alias);
        assert_eq!(
            app.active_toast().map(|t| t.msg.clone()).as_deref(),
            Some(expected.as_str()),
            ":{alias}"
        );
    }
    // The old Turkish name is rejected like any unknown command
    execute_command(&mut app, "surum");
    assert_eq!(
        app.active_toast().map(|t| t.msg.clone()).as_deref(),
        Some("Unknown command: :surum"),
        "the Turkish spelling must not report the version"
    );
}

#[test]
fn ruler_with_stale_geometry_stays_inside_the_candle_series() {
    // The geometry is computed from 3000 candles; in between, the symbol or the timeframe changes
    // and the series shrinks to 5 candles: `m` must not panic past the end with the stale index.
    let candle = |i: i64| tui_btc::app::Candle {
        open_time: i * 60_000,
        open: 100.0,
        high: 105.0,
        low: 95.0,
        close: 100.0 + i as f64,
        ..Default::default()
    };
    let mut app = App::new();
    app.series_mut(0, TF_1M).candles = (0..3000).map(candle).collect();
    let geom = tui_btc::chart::geom(ratatui::layout::Rect::new(0, 0, 120, 30), 3000, &app.view)
        .expect("geometry");
    let geom = Some(geom);
    // Inside the volume section: the anchor price is read from the candle's close
    app.view.hover = Some((80, 27));
    app.series_mut(0, TF_1M).candles = (0..5).map(candle).collect();

    on_key_with_geom(&mut app, press('m'), 100, geom);

    let ruler = app.view.ruler.expect("the ruler opens");
    assert!(
        ruler.anchor_idx < 5,
        "the anchor stays inside the series: {}",
        ruler.anchor_idx
    );
    assert_eq!(ruler.anchor_price, 104.0);
}

#[test]
fn saved_workspace_restores_every_view_toggle() {
    // Volume, log scale and book grouping were missing from the workspace save: after a reload
    // the current value survived instead of the saved one.
    let mut app = App::new();
    app.view.show_volume = false;
    app.view.log_scale = true;
    app.view.percent_scale = true;
    app.view.book_group = 2;
    app.view.show_ema = true;
    execute_command(&mut app, "ws save 3");

    app.view.show_volume = true;
    app.view.log_scale = false;
    app.view.percent_scale = false;
    app.view.book_group = 0;
    app.view.show_ema = false;
    execute_command(&mut app, "ws 3");

    assert!(!app.view.show_volume && app.view.log_scale);
    assert!(app.view.percent_scale);
    assert_eq!(app.view.book_group, 2);
    assert!(app.view.show_ema);
}

#[test]
fn percent_axis_toggles_independently_of_log_scale() {
    // The toggles are exercised through the key path: a test that calls the app function directly
    // cannot see a reversed binding.
    let mut app = app_with_swings();
    let geom = geom_of(&app);
    assert!(!app.view.percent_scale && !app.view.log_scale);

    on_key_with_geom(&mut app, press('%'), 100, geom);
    assert!(app.view.percent_scale, "% turns the percent axis on");
    assert!(!app.view.log_scale, "leaves the log scale alone");
    assert!(app.config_dirty, "marks the persistent setting dirty");

    on_key_with_geom(&mut app, press('L'), 100, geom);
    assert!(app.view.log_scale, "L turns the log scale on");
    assert!(
        app.view.percent_scale,
        "the percent axis stays on: the two work together"
    );

    assert_eq!(execute_command(&mut app, "percent"), Effect::None);
    assert!(
        !app.view.percent_scale && app.view.log_scale,
        ":percent closes only the percent axis"
    );
    assert_eq!(execute_command(&mut app, "PERCENT"), Effect::None);
    assert!(app.view.percent_scale, "the command is case-insensitive");
    assert_eq!(execute_command(&mut app, "log"), Effect::None);
    assert!(
        !app.view.log_scale && app.view.percent_scale,
        ":log closes only the log scale"
    );

    on_key_with_geom(&mut app, press('%'), 100, geom);
    assert!(
        !app.view.percent_scale,
        "% closes it again on the second press"
    );
    assert!(
        app.toast
            .as_ref()
            .is_some_and(|t| t.msg.contains("Price axis")),
        "the switch-off is announced"
    );
}

#[test]
fn backtest_window_sweeps_parameters_and_changes_costs() {
    let mut app = App::new();
    on_key(&mut app, press('B'), 100);
    assert_eq!(app.backtest.fee_pct, 0.04);
    on_key(&mut app, press('s'), 100);
    assert!(
        matches!(
            app.modal,
            Modal::Backtest {
                sweep: true,
                matrix: false,
                ..
            }
        ),
        "s opens the parameter sweep"
    );
    // The arrows still change the strategy inside the sweep
    on_key(&mut app, press('l'), 100);
    assert!(matches!(
        app.modal,
        Modal::Backtest {
            strategy: StrategyId::RsiReversal,
            sweep: true,
            ..
        }
    ));
    on_key(&mut app, press('3'), 100);
    assert!(matches!(
        app.modal,
        Modal::Backtest {
            strategy: StrategyId::BollingerRevert,
            sweep: true,
            ..
        }
    ));
    // Enter and s go back to the details
    on_key(
        &mut app,
        KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
        100,
    );
    assert!(matches!(
        app.modal,
        Modal::Backtest {
            sweep: false,
            matrix: false,
            ..
        }
    ));
    // The comparison and the sweep replace each other
    on_key(&mut app, press('s'), 100);
    on_key(&mut app, press('m'), 100);
    assert!(matches!(
        app.modal,
        Modal::Backtest {
            matrix: true,
            sweep: false,
            ..
        }
    ));
    on_key(&mut app, press('s'), 100);
    assert!(matches!(
        app.modal,
        Modal::Backtest {
            matrix: false,
            sweep: true,
            ..
        }
    ));
    // The costs and the sides, in every view
    on_key(&mut app, press('f'), 100);
    assert_eq!(app.backtest.fee_pct, 0.05);
    on_key(&mut app, press('x'), 100);
    assert_eq!(app.backtest.slippage_pct, 0.01);
    on_key(&mut app, press('d'), 100);
    assert_eq!(app.backtest.direction, Direction::Long);
    assert!(app.config_dirty, "the settings are saved");
    on_key(&mut app, press('m'), 100);
    on_key(&mut app, press('d'), 100);
    assert_eq!(app.backtest.direction, Direction::Short);
    // The keys of the costs do not change the strategy or leave the window
    assert!(matches!(
        app.modal,
        Modal::Backtest {
            strategy: StrategyId::BollingerRevert,
            ..
        }
    ));
}

#[test]
fn alert_command_reads_a_condition_and_its_options() {
    let mut app = App::new();
    assert_eq!(
        execute_command(&mut app, "alert vol>3 repeat 2h"),
        Effect::None
    );
    assert_eq!(app.alerts[0].kind, AlertKind::VolSpike);
    assert!(app.alerts[0].repeat);
    assert!(app.alerts[0].expires.unwrap() > now_ms());
    // The condition may contain spaces; the options come after it
    assert_eq!(
        execute_command(&mut app, "alert RSI < 25 30m"),
        Effect::None
    );
    assert_eq!(app.alerts[1].kind, AlertKind::RsiBelow);
    assert!(!app.alerts[1].repeat);
    assert!(app.alerts[1].expires.unwrap() <= now_ms() + 1_800_000);
    for (text, kind) in [
        ("alert turn", AlertKind::Turn),
        ("alert emacross", AlertKind::EmaCross),
        ("alert stflip", AlertKind::StFlip),
    ] {
        assert_eq!(execute_command(&mut app, text), Effect::None);
        assert_eq!(app.alerts.last().unwrap().kind, kind, "{text}");
    }
    // A word that is no option: nothing is added and the usage is shown
    assert_eq!(execute_command(&mut app, "alert turn soon"), Effect::None);
    assert_eq!(app.alerts.len(), 5);
    assert_eq!(
        app.active_toast().map(|t| t.msg.as_str()),
        Some("Usage: :alert 65000 | rsi>70 | 1.5% | vol>3 | emacross | turn [repeat] [2h]")
    );
}

#[test]
fn alert_form_types_the_condition_with_its_options() {
    let mut app = App::new();
    let enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
    on_key(&mut app, press('A'), 100);
    // `d` inside a condition is a letter (here the lifetime of a day)
    for c in "65000 3d repeat".chars() {
        on_key(&mut app, press(c), 100);
    }
    let Modal::Alert { input, .. } = &app.modal else {
        unreachable!()
    };
    assert_eq!(input, "65000 3d repeat");
    on_key(&mut app, enter, 100);
    assert_eq!(app.modal, Modal::None);
    assert_eq!(app.alerts[0].kind, AlertKind::Price);
    assert!(app.alerts[0].repeat);
    assert!(
        app.alerts[0].expires.unwrap() > now_ms() + 86_400_000 - 60_000,
        "a lifetime of a day"
    );

    // A condition the form does not know: the window stays open and nothing is added
    on_key(&mut app, press('A'), 100);
    for c in "soon".chars() {
        on_key(&mut app, press(c), 100);
    }
    on_key(&mut app, enter, 100);
    assert!(matches!(app.modal, Modal::Alert { .. }));
    assert_eq!(app.alerts.len(), 1);
    assert_eq!(
        app.active_toast().map(|t| t.severity),
        Some(Severity::Error)
    );
    // `d` on an empty line deletes the selected alert
    let backspace = KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE);
    for _ in "soon".chars() {
        on_key(&mut app, backspace, 100);
    }
    on_key(&mut app, press('d'), 100);
    assert_eq!(app.alerts.len(), 0);
    assert!(
        matches!(app.modal, Modal::Alert { .. }),
        "the window stays open"
    );
}

#[test]
fn ctrl_and_alt_chords_do_not_type_into_form_fields() {
    let mut app = App::new();
    on_key(&mut app, press('A'), 100);
    for mods in [
        KeyModifiers::CONTROL,
        KeyModifiers::ALT,
        KeyModifiers::SUPER,
    ] {
        on_key(&mut app, KeyEvent::new(KeyCode::Char('a'), mods), 100);
    }
    let Modal::Alert { input, .. } = &app.modal else {
        unreachable!()
    };
    assert!(
        input.is_empty(),
        "a chorded key does not leak into the text: {input:?}"
    );
    // A plain key, Shift included, still types
    on_key(
        &mut app,
        KeyEvent::new(KeyCode::Char('7'), KeyModifiers::SHIFT),
        100,
    );
    let Modal::Alert { input, .. } = &app.modal else {
        unreachable!()
    };
    assert_eq!(input, "7");
}

// ---- Zooming: keyboard and mouse -----------------------------------------------------------

/// 100 candles swinging in a 90..110 price range
fn app_with_swings() -> App {
    let mut app = App::new();
    app.series_mut(0, TF_1M).candles = (0..100)
        .map(|i| tui_btc::app::Candle {
            open_time: i * 60_000,
            open: 100.0,
            high: 105.0 + (i as f64 * 0.5).sin() * 5.0,
            low: 95.0 + (i as f64 * 0.5).sin() * 5.0,
            close: 100.0 + (i as f64 * 0.5).cos(),
            ..Default::default()
        })
        .collect();
    app
}

fn geom_of(app: &App) -> Option<tui_btc::chart::ChartGeom> {
    let g = tui_btc::chart::geom(
        ratatui::layout::Rect::new(0, 0, 120, 30),
        app.total(),
        &app.view,
    )?;
    let (lo, hi) = tui_btc::chart::price_range(&app.cur().candles, g.start, g.n);
    Some(tui_btc::chart::ChartGeom { lo, hi, ..g })
}

fn hits_of(app: &App) -> tui_btc::ui::HitAreas {
    let mut hits = tui_btc::ui::HitAreas::default();
    hits.geom = geom_of(app);
    hits
}

fn mouse(
    kind: crossterm::event::MouseEventKind,
    x: u16,
    y: u16,
    modifiers: KeyModifiers,
) -> crossterm::event::MouseEvent {
    crossterm::event::MouseEvent {
        kind,
        column: x,
        row: y,
        modifiers,
    }
}

#[test]
fn keyboard_controls_the_price_scale() {
    let mut app = app_with_swings();
    let geom = geom_of(&app);
    let shift_up = KeyEvent::new(KeyCode::Up, KeyModifiers::SHIFT);
    on_key_with_geom(&mut app, shift_up, 100, geom);
    assert!(app.view.price_view.is_some(), "Shift+Up zooms the price in");
    on_key_with_geom(&mut app, press('z'), 100, geom);
    assert!(app.view.price_view.is_none(), "z fits it again");

    // PgDn pans the visible range down (opening the manual scale), PgUp pans back up
    on_key_with_geom(
        &mut app,
        KeyEvent::new(KeyCode::PageDown, KeyModifiers::NONE),
        100,
        geom,
    );
    let down = app.view.price_view.expect("PgDn opens the manual scale");
    on_key_with_geom(
        &mut app,
        KeyEvent::new(KeyCode::PageUp, KeyModifiers::NONE),
        100,
        geom,
    );
    let up = app.view.price_view.expect("the manual scale");
    assert!(
        up.0 > down.0 && up.1 > down.1,
        "PgUp pans up: {down:?} → {up:?}"
    );
    assert!(
        ((up.1 - up.0) - (down.1 - down.0)).abs() < 1e-9,
        "the height stays the same"
    );

    // Plain Up still switches the symbol
    let before = app.symbol;
    on_key_with_geom(
        &mut app,
        KeyEvent::new(KeyCode::Up, KeyModifiers::NONE),
        100,
        geom,
    );
    assert_ne!(app.symbol, before);
}

/// Lifts the wheel rate limit: the next event counts as its own motion.
fn wheel_ready(app: &mut App) {
    app.view.zoomed_at_ms = now_ms() - WHEEL_STEP_MS;
}

#[test]
fn wheel_burst_applies_a_single_zoom_step() {
    let mut app = app_with_swings();
    let hits = hits_of(&app);
    let g = hits.geom.expect("geometry");
    let (px, py) = (g.plot.x + g.plot.width / 2, g.plot.y + g.price_h / 2);
    let scroll_up = crossterm::event::MouseEventKind::ScrollUp;

    // The first event is applied
    let start = app.view.pitch;
    on_mouse(
        &mut app,
        &mouse(scroll_up, px, py, KeyModifiers::NONE),
        &hits,
    );
    assert_eq!(app.view.pitch, start + 1);
    // The 30 events right after (a single trackpad fling) count as one motion: no step is
    // skipped and the zoom does not stick past the end
    for _ in 0..30 {
        on_mouse(
            &mut app,
            &mouse(scroll_up, px, py, KeyModifiers::NONE),
            &hits,
        );
    }
    assert_eq!(app.view.pitch, start + 1, "the burst is a single step");
    // The limit is measured in time: once it elapses, the next event is applied
    wheel_ready(&mut app);
    on_mouse(
        &mut app,
        &mouse(scroll_up, px, py, KeyModifiers::NONE),
        &hits,
    );
    assert_eq!(app.view.pitch, start + 2);

    // Price zooming (on the axis, or via Shift+wheel) is subject to the same limit
    for _ in 0..30 {
        on_mouse(
            &mut app,
            &mouse(scroll_up, g.right() + 2, py, KeyModifiers::NONE),
            &hits,
        );
    }
    assert!(
        app.view.price_view.is_none(),
        "axis events right after a wheel on the chart are ignored"
    );
    wheel_ready(&mut app);
    on_mouse(
        &mut app,
        &mouse(scroll_up, g.right() + 2, py, KeyModifiers::NONE),
        &hits,
    );
    for shift in [KeyModifiers::NONE, KeyModifiers::SHIFT] {
        for _ in 0..30 {
            on_mouse(&mut app, &mouse(scroll_up, g.right() + 2, py, shift), &hits);
        }
    }
    let scale = app.price_scale(g.start, g.n).expect("the manual scale");
    assert!(
        (scale - PRICE_ZOOM_STEP).abs() < 1e-9,
        "the price zoom is a single step: {scale}"
    );
}

// ---- Zooming out past single-column candles: merging the candles ---------------------------

const MINUTE: i64 = 60_000;

/// A selected 1m series spanning `n` minutes; the candles are aligned to minute boundaries
/// (the prices are irrelevant).
fn app_with_minutes(n: usize) -> App {
    let mut app = App::new();
    app.set_timeframe(TF_1M);
    app.series_mut(app.symbol, TF_1M).candles =
        (0..n).map(|i| candle(i as i64 * MINUTE, 1.0)).collect();
    app
}

/// Hit areas and geometry from a real draw (131×30 terminal cells: the side panel is open).
fn drawn_hits(app: &App) -> tui_btc::ui::HitAreas {
    let mut terminal =
        ratatui::Terminal::new(ratatui::backend::TestBackend::new(131, 30)).expect("test backend");
    let mut hits = tui_btc::ui::HitAreas::default();
    terminal
        .draw(|frame| hits = tui_btc::ui::draw(frame, app, &tui_btc::theme::Theme::truecolor()))
        .expect("draw");
    hits
}

/// The time of the shown (merged) candle at column `x`; the geometry must come from `draw`.
fn shown_time(app: &App, g: tui_btc::chart::ChartGeom, x: u16) -> Option<i64> {
    let shown = app.shown();
    let i = g.candle_at(x)?;
    shown.candles().get(g.start + i).map(|c| c.open_time)
}

#[test]
fn minus_and_plus_keys_merge_candles_beyond_single_column_zoom() {
    // A 1m series of 4200 candles and a 100-column plot: zooming out past single-column candles
    // reaches a 30-per-column merge; every step is announced to the user
    let mut app = app_with_minutes(4200);
    for _ in 0..40 {
        on_key(&mut app, press('-'), 100);
    }
    assert_eq!((app.view.pitch, app.view.agg), (1, 30));
    assert_eq!(app.view.offset, 0, "the live edge is not dropped");
    assert_eq!(app.view.visible, 3000, "number of visible raw candles");
    assert_eq!(
        app.active_toast().map(|t| t.msg.as_str()),
        Some("Wide view: 30 candles per column (30m)")
    );
    // 30 → 20 → 12 → 8 → 5 → 3 → 2 → 1: seven steps later the candles are shown one by one
    for _ in 0..7 {
        on_key(&mut app, press('+'), 100);
    }
    assert_eq!((app.view.pitch, app.view.agg), (1, 1));
    assert_eq!(
        app.active_toast().map(|t| t.msg.as_str()),
        Some("Candles shown one by one")
    );
    on_key(&mut app, press('+'), 100);
    assert_eq!((app.view.pitch, app.view.agg), (2, 1));
}

#[test]
fn wheel_zooms_out_through_merged_candles() {
    let mut app = app_with_minutes(4200);
    for _ in 0..2 {
        on_key(&mut app, press('-'), 100);
    }
    assert_eq!((app.view.pitch, app.view.agg), (1, 1));
    // A window panned into the past: candles on both sides, the anchor does not snag on the ends
    app.set_offset(600);
    let hits = drawn_hits(&app);
    let g = hits.geom.expect("geometry");
    assert_eq!(g.pitch, 1);
    let plot_w = g.plot.width;
    assert_eq!(
        g.n,
        usize::from(plot_w),
        "single-column candles fill the area"
    );
    let (px, py) = (g.plot.x + g.plot.width / 2, g.plot.y + g.price_h / 2);
    let t0 = shown_time(&app, g, px).expect("a candle under the cursor");

    // Wheel down (zoom out): the candles merge and the unit under the cursor contains the
    // original candle
    let scroll_down = crossterm::event::MouseEventKind::ScrollDown;
    let scroll_up = crossterm::event::MouseEventKind::ScrollUp;
    wheel_ready(&mut app);
    on_mouse(
        &mut app,
        &mouse(scroll_down, px, py, KeyModifiers::NONE),
        &hits,
    );
    assert_eq!((app.view.pitch, app.view.agg), (1, 2));
    let g2 = drawn_hits(&app).geom.expect("geometry");
    assert_eq!(g2.n, usize::from(plot_w), "the window fills the plot area");
    let t = shown_time(&app, g2, px).expect("a unit under the cursor");
    assert!(
        t <= t0 && t0 < t + 2 * MINUTE,
        "{t0} lies outside the unit ({t})"
    );

    // Wheel up (zoom in): the anchor is kept, so the same candle comes back under the cursor
    wheel_ready(&mut app);
    on_mouse(
        &mut app,
        &mouse(scroll_up, px, py, KeyModifiers::NONE),
        &hits,
    );
    assert_eq!(app.view.agg, 1);
    let g3 = drawn_hits(&app).geom.expect("geometry");
    assert_eq!(shown_time(&app, g3, px), Some(t0));

    // On merged candles the corners of the ruler and the trend line are stored in the raw
    // series but point at the shown candles
    wheel_ready(&mut app);
    on_mouse(
        &mut app,
        &mouse(scroll_down, px, py, KeyModifiers::NONE),
        &hits,
    );
    let g4 = drawn_hits(&app).geom.expect("geometry");
    assert_eq!(app.view.agg, 2);
    let hits_now = drawn_hits(&app);
    on_mouse(
        &mut app,
        &mouse(
            crossterm::event::MouseEventKind::Moved,
            px,
            py,
            KeyModifiers::NONE,
        ),
        &hits_now,
    );
    on_key_with_geom(&mut app, press('m'), 100, Some(g4));
    let ruler = app.view.ruler.expect("the ruler opened");
    let shown = app.shown();
    assert_eq!(
        shown.of_raw(ruler.anchor_idx),
        g4.candle_at(px).map(|i| g4.start + i),
        "the ruler's corner sits on the merged candle under the cursor"
    );
    drop(shown);
    on_key_with_geom(&mut app, key(KeyCode::Esc), 100, Some(g4));
    assert!(app.view.ruler.is_none());

    let x2 = px + plot_w / 4;
    let hits_now = drawn_hits(&app);
    on_mouse(
        &mut app,
        &mouse(
            crossterm::event::MouseEventKind::Moved,
            x2,
            py,
            KeyModifiers::NONE,
        ),
        &hits_now,
    );
    on_key_with_geom(&mut app, press('T'), 100, Some(g4));
    on_mouse(
        &mut app,
        &mouse(
            crossterm::event::MouseEventKind::Moved,
            px,
            py,
            KeyModifiers::NONE,
        ),
        &hits_now,
    );
    on_key_with_geom(&mut app, press('T'), 100, Some(g4));
    let line = &app.trendlines[0];
    assert_eq!(Some(line.t1), shown_time(&app, g4, x2));
    assert_eq!(Some(line.t2), shown_time(&app, g4, px));
}

#[test]
fn plus_zooms_in_and_minus_zooms_out() {
    // The keys point the customary way: `+` widens the candles (zooms in), `-` shrinks them.
    // The app function zooms out for a positive step, so the bindings can easily be reversed.
    let mut app = app_with_swings();
    let geom = geom_of(&app);
    let start = app.view.pitch;
    on_key_with_geom(&mut app, press('+'), 100, geom);
    assert_eq!(app.view.pitch, start + 1, "+ zooms in");
    on_key_with_geom(&mut app, press('='), 100, geom);
    assert_eq!(app.view.pitch, start + 2, "= zooms in too");
    on_key_with_geom(&mut app, press('-'), 100, geom);
    on_key_with_geom(&mut app, press('_'), 100, geom);
    assert_eq!(app.view.pitch, start, "- and _ zoom out");

    // The steps saturate at both ends
    for c in ['-'; 40] {
        on_key_with_geom(&mut app, press(c), 100, geom);
    }
    assert_eq!(app.view.pitch, MIN_PITCH);
    for c in ['+'; 40] {
        on_key_with_geom(&mut app, press(c), 100, geom);
    }
    assert_eq!(app.view.pitch, MAX_PITCH);
}

#[test]
fn wheel_zooms_time_on_the_plot_and_price_on_the_axis() {
    let mut app = app_with_swings();
    let hits = hits_of(&app);
    let g = hits.geom.expect("geometry");
    let (px, py) = (g.plot.x + g.plot.width / 2, g.plot.y + g.price_h / 2);
    let scroll_up = crossterm::event::MouseEventKind::ScrollUp;

    // Wheel on the plot: zooms time (the candles widen) and leaves the price scale alone.
    // The events arrive back to back, so the wheel rate limit is lifted before each one
    let pitch = app.view.pitch;
    wheel_ready(&mut app);
    on_mouse(
        &mut app,
        &mouse(scroll_up, px, py, KeyModifiers::NONE),
        &hits,
    );
    assert_eq!(app.view.pitch, pitch + 1);
    assert!(app.view.price_view.is_none());

    // Wheel on the price axis: zooms the price, the candle width does not change
    wheel_ready(&mut app);
    on_mouse(
        &mut app,
        &mouse(scroll_up, g.right() + 2, py, KeyModifiers::NONE),
        &hits,
    );
    assert!(app.view.price_view.is_some());
    let axis = app.view.price_view.expect("zoom on the axis");
    assert_eq!(app.view.pitch, pitch + 1);
    // Wheel up = zoom in: the visible range is narrower than the automatic one
    let auto = tui_btc::chart::price_range(&app.cur().candles, g.start, g.n);
    assert!(
        axis.1 - axis.0 < auto.1 - auto.0,
        "wheel up zooms the price in: {axis:?} / {auto:?}"
    );

    // Shift+wheel on the plot also zooms the price
    app.fit_price();
    wheel_ready(&mut app);
    on_mouse(
        &mut app,
        &mouse(scroll_up, px, py, KeyModifiers::SHIFT),
        &hits,
    );
    assert_eq!(app.view.price_view, Some(axis));

    // Dragging the price axis shifts the scale: dragging up moves the range down with the content
    app.fit_price();
    on_mouse(
        &mut app,
        &mouse(
            crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
            g.right() + 2,
            py,
            KeyModifiers::NONE,
        ),
        &hits,
    );
    on_mouse(
        &mut app,
        &mouse(
            crossterm::event::MouseEventKind::Drag(crossterm::event::MouseButton::Left),
            g.right() + 2,
            py - 3,
            KeyModifiers::NONE,
        ),
        &hits,
    );
    let dragged = app
        .view
        .price_view
        .expect("dragging opens the manual scale");
    assert!(app.view.price_drag.is_some());
    on_mouse(
        &mut app,
        &mouse(
            crossterm::event::MouseEventKind::Up(crossterm::event::MouseButton::Left),
            g.right() + 2,
            py - 3,
            KeyModifiers::NONE,
        ),
        &hits,
    );
    assert!(app.view.price_drag.is_none());
    assert!(
        dragged.1 < axis.1,
        "dragging up moves the range down: {dragged:?} / {axis:?}"
    );

    // Wheel on the time axis zooms time
    app.fit_price();
    let pitch = app.view.pitch;
    wheel_ready(&mut app);
    on_mouse(
        &mut app,
        &mouse(scroll_up, px, g.time_y(), KeyModifiers::NONE),
        &hits,
    );
    assert_eq!(app.view.pitch, pitch + 1);
    assert!(app.view.price_view.is_none());
}

// ---- Date range window ---------------------------------------------------------------------

const DAY_MS: i64 = 86_400_000;

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

#[test]
fn date_range_dialog_navigates_to_a_window_and_returns_live() {
    let mut app = app_with_swings();
    on_key(&mut app, press('d'), 100);
    let Modal::DateRange { fields, tab, error } = &app.modal else {
        panic!("d opens the date range window")
    };
    assert_eq!(*tab, 0);
    assert!(error.is_none());
    // The fields are prefilled with the currently shown window: a valid range
    let (a, b) = tui_btc::app::resolve_range(&fields[0], &fields[1], tui_btc::app::now_ms())
        .expect("the default range is valid");
    assert!(a < b);

    // Preset `w`: the last 7 days. Enter applies the range and closes the window
    on_key(&mut app, press('w'), 100);
    on_key(&mut app, key(KeyCode::Enter), 100);
    assert_eq!(app.modal, Modal::None);
    assert!(app.in_range());
    let (a, b) = app.cur().range.expect("the range is applied");
    assert_eq!(b - a, 7 * DAY_MS);
    assert!(app.view.fit_pending);

    // Space returns to live data
    on_key(&mut app, key(KeyCode::Char(' ')), 100);
    assert!(!app.in_range());

    // It also opens from the command palette
    assert_eq!(execute_command(&mut app, "date"), Effect::None);
    assert!(matches!(app.modal, Modal::DateRange { .. }));
}

#[test]
fn date_range_dialog_stays_open_on_invalid_input() {
    let mut app = App::new();
    on_key(&mut app, press('d'), 100);
    // Letters are not typed into the date field
    on_key(&mut app, press('x'), 100);
    let Modal::DateRange { fields, .. } = &app.modal else {
        panic!("the window stays open")
    };
    assert!(!fields[0].contains('x'));

    // The field is cleared and an invalid date typed: Enter shows the error, the window stays open
    let ctrl_u = KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL);
    on_key(&mut app, ctrl_u, 100);
    for c in "99-99".chars() {
        on_key(&mut app, press(c), 100);
    }
    on_key(&mut app, key(KeyCode::Enter), 100);
    let Modal::DateRange { error, tab, .. } = &app.modal else {
        panic!("invalid input keeps the window open")
    };
    assert_eq!(*tab, 0);
    assert!(
        error
            .as_deref()
            .is_some_and(|e| e.contains("Could not parse start")),
        "{error:?}"
    );
    assert!(!app.in_range());

    // Editing clears the error
    on_key(&mut app, ctrl_u, 100);
    let Modal::DateRange { error, .. } = &app.modal else {
        panic!("the window stays open")
    };
    assert!(error.is_none());

    // A range starting in the future is rejected
    for c in "2999-01-01".chars() {
        on_key(&mut app, press(c), 100);
    }
    on_key(&mut app, key(KeyCode::Enter), 100);
    let Modal::DateRange { error, .. } = &app.modal else {
        panic!("the window stays open")
    };
    assert!(
        error.as_deref().is_some_and(|e| e.contains("future")),
        "{error:?}"
    );

    // Tab moves to the second field; Esc closes the window without applying a range
    on_key(&mut app, key(KeyCode::Tab), 100);
    let Modal::DateRange { tab, .. } = &app.modal else {
        panic!("the window stays open")
    };
    assert_eq!(*tab, 1);
    on_key(&mut app, key(KeyCode::Esc), 100);
    assert_eq!(app.modal, Modal::None);
    assert!(!app.in_range());
}

#[test]
fn the_chart_type_key_cycles_through_every_type() {
    let mut app = App::new();
    let order = [
        (ChartMode::HeikinAshi, "Chart type: HA"),
        (ChartMode::Line, "Chart type: Line"),
        (ChartMode::Renko, "Chart type: Renko"),
        (ChartMode::LineBreak, "Chart type: LB"),
        (ChartMode::Kagi, "Chart type: Kagi"),
        (ChartMode::PointFigure, "Chart type: P&F"),
        (ChartMode::RangeBars, "Chart type: Range"),
        (ChartMode::VolumeBars, "Chart type: Volume"),
        (ChartMode::Candles, "Chart type: Candle"),
    ];
    for (mode, toast) in order {
        app.config_dirty = false;
        assert_eq!(on_key(&mut app, press('c'), 0), Effect::None);
        assert_eq!(app.view.chart_mode, mode);
        let msg = app
            .active_toast()
            .map(|t| t.msg.clone())
            .unwrap_or_default();
        assert!(msg.starts_with(toast), "{msg}");
        assert!(
            app.config_dirty,
            "the chart type is saved with the settings"
        );
    }
    assert_eq!(ChartMode::Candles.next(), ChartMode::HeikinAshi);

    // The unit of a price-based chart carries its size in the message: a volume target for
    // volume bars; Line Break has no size
    let mut sized = App::new();
    sized.set_timeframe(TF_1M);
    sized.series_mut(sized.symbol, TF_1M).candles =
        (0..300).map(|i| candle(i * 60_000, 100.0)).collect();
    // Candles → HA → Line → Renko → Line Break → Kagi → Point & Figure → Range → Volume
    for (label, fragment) in [
        ("Chart type: HA", ""),
        ("Chart type: Line", ""),
        ("Chart type: Renko", "· size"),
        ("Chart type: LB", ""),
        ("Chart type: Kagi", "· size"),
        ("Chart type: P&F", "· size"),
        ("Chart type: Range", "· size"),
        ("Chart type: Volume", "· target"),
    ] {
        on_key(&mut sized, press('c'), 0);
        let msg = sized
            .active_toast()
            .map(|t| t.msg.clone())
            .unwrap_or_default();
        assert!(msg.starts_with(label), "{msg}");
        assert_eq!(msg.contains("· size"), fragment == "· size", "{msg}");
        assert_eq!(msg.contains("· target"), fragment == "· target", "{msg}");
    }
    // Every type is a time-based or a price-based chart
    for mode in ChartMode::ALL {
        assert_eq!(
            mode.price_chart().is_some(),
            !matches!(
                mode,
                ChartMode::Candles | ChartMode::HeikinAshi | ChartMode::Line
            ),
            "{mode:?}"
        );
    }
    // The key reaches every type before it returns to the first
    let mut seen = vec![ChartMode::Candles];
    let mut mode = ChartMode::Candles;
    for _ in 0..ChartMode::ALL.len() - 1 {
        mode = mode.next();
        seen.push(mode);
    }
    assert_eq!(seen, ChartMode::ALL);
    assert_eq!(mode.next(), ChartMode::Candles);
}

#[test]
fn the_mode_command_sets_every_chart_type() {
    let mut app = App::new();
    for (arg, mode, changes) in [
        ("renko", ChartMode::Renko, true),
        ("lb", ChartMode::LineBreak, true),
        ("line-break", ChartMode::LineBreak, false),
        ("linebreak", ChartMode::LineBreak, false),
        ("tlb", ChartMode::LineBreak, false),
        (" KAGI ", ChartMode::Kagi, true),
        ("pf", ChartMode::PointFigure, true),
        ("p&f", ChartMode::PointFigure, false),
        ("range", ChartMode::RangeBars, true),
        ("volume", ChartMode::VolumeBars, true),
        ("vbar", ChartMode::VolumeBars, false),
        ("candles", ChartMode::Candles, true),
    ] {
        app.config_dirty = false;
        assert_eq!(
            execute_command(&mut app, &format!("mode {arg}")),
            Effect::None
        );
        assert_eq!(app.view.chart_mode, mode, "{arg}");
        // A change is saved with the settings; setting the same type again saves nothing
        assert_eq!(app.config_dirty, changes, "{arg}");
        // The command announces the chart like the key does
        let msg = app
            .active_toast()
            .map(|t| t.msg.clone())
            .unwrap_or_default();
        assert!(
            msg.starts_with(&format!("Chart type: {}", mode.label())),
            "{arg}: {msg}"
        );
        assert_eq!(
            msg.contains("· size"),
            mode.price_chart().is_some_and(|c| {
                c != tui_btc::app::PriceChart::LineBreak && !c.sized_in_volume()
            }),
            "{arg}: {msg}"
        );
    }
    // An unknown value leaves the chart as it was and names the accepted ones
    execute_command(&mut app, "mode candles");
    app.config_dirty = false;
    assert_eq!(execute_command(&mut app, "mode brick"), Effect::None);
    assert_eq!(app.view.chart_mode, ChartMode::Candles);
    assert!(!app.config_dirty);
    assert_eq!(
        app.active_toast().map(|t| t.msg.as_str()),
        Some(format!("Modes: {}", ChartMode::values(", ")).as_str())
    );
    // Labels of the legend: names are the same in every language
    assert_eq!(ChartMode::Renko.label(), "Renko");
    assert_eq!(ChartMode::LineBreak.label(), "LB");
    assert_eq!(ChartMode::Kagi.label(), "Kagi");
    assert_eq!(ChartMode::PointFigure.label(), "P&F");
    assert_eq!(ChartMode::RangeBars.label(), "Range");
    assert_eq!(ChartMode::VolumeBars.label(), "Volume");
}

#[test]
fn the_usage_of_a_command_lists_every_accepted_value() {
    let mut app = App::new();
    assert_eq!(execute_command(&mut app, "sub ?"), Effect::None);
    let usage = app
        .active_toast()
        .map(|t| t.msg.clone())
        .unwrap_or_default();
    for pane in SubPane::ALL {
        assert!(usage.contains(pane.value()), "{}: {usage}", pane.value());
    }
    assert_eq!(execute_command(&mut app, "mode ?"), Effect::None);
    let usage = app
        .active_toast()
        .map(|t| t.msg.clone())
        .unwrap_or_default();
    for chart in ChartMode::ALL {
        assert!(usage.contains(chart.value()), "{}: {usage}", chart.value());
    }
}

#[test]
fn arrows_pan_and_shift_arrows_change_the_timeframe() {
    let mut app = App::new();
    // A minute series long enough to scroll
    let candles: Vec<_> = (0..600)
        .map(|k| common::candle(k * 60_000, 100.0 + k as f64))
        .collect();
    app.series_mut(0, TF_1M).candles = candles;
    app.series_mut(0, TF_1M).loaded = true;
    app.view.visible = 50;
    let plain = |code| KeyEvent::new(code, KeyModifiers::NONE);
    let shift = |code| KeyEvent::new(code, KeyModifiers::SHIFT);

    // The plain arrows scroll: the right one towards the newer candles, the left one back; the
    // timeframe stays
    app.view.offset = 40;
    assert_eq!(on_key(&mut app, plain(KeyCode::Right), 0), Effect::None);
    assert_eq!((app.view.offset, app.timeframe), (35, TF_1M));
    assert_eq!(on_key(&mut app, plain(KeyCode::Left), 0), Effect::None);
    assert_eq!((app.view.offset, app.timeframe), (40, TF_1M));

    // Shift with an arrow changes the timeframe
    assert_eq!(on_key(&mut app, shift(KeyCode::Right), 0), Effect::None);
    assert_eq!(app.timeframe, TF_1M + 1);
    assert_eq!(on_key(&mut app, shift(KeyCode::Left), 0), Effect::None);
    assert_eq!(app.timeframe, TF_1M);
}

#[test]
fn replay_command_and_keys() {
    let mut app = App::new();
    app.series_mut(0, TF_1M).candles = (0..600)
        .map(|k| candle(k * 60_000, 100.0 + k as f64))
        .collect();
    app.series_mut(0, TF_1M).loaded = true;
    app.view.visible = 40;
    let plain = |code| KeyEvent::new(code, KeyModifiers::NONE);
    let key = |c: char| KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE);
    let message = |app: &App| app.active_toast().map(|t| t.msg.clone());

    // `:replay 100`: a hundred candles left to play
    assert_eq!(execute_command(&mut app, "replay 100"), Effect::None);
    assert_eq!(app.shown().candles().len(), 500);
    assert_eq!(message(&app).as_deref(), Some("Replay: 100 candles left"));

    // The arrows step
    assert_eq!(on_key(&mut app, plain(KeyCode::Right), 0), Effect::None);
    assert_eq!(app.shown().candles().len(), 501);
    assert_eq!(on_key(&mut app, plain(KeyCode::Left), 0), Effect::None);
    assert_eq!(app.shown().candles().len(), 500);

    // The space bar plays; a second press pauses
    assert_eq!(on_key(&mut app, key(' '), 0), Effect::None);
    assert!(app.view.replay.is_some_and(|r| r.playing));
    assert_eq!(app.view.offset, 0, "Space does not leave the right edge");
    assert_eq!(on_key(&mut app, key(' '), 0), Effect::None);
    assert!(!app.view.replay.is_some_and(|r| r.playing));

    // The speed keys
    let every = app.view.replay.map_or(0, |r| r.every_ms);
    assert_eq!(on_key(&mut app, key('}'), 0), Effect::None);
    assert!(app.view.replay.is_some_and(|r| r.every_ms < every));
    assert_eq!(on_key(&mut app, key('{'), 0), Effect::None);
    assert_eq!(app.view.replay.map_or(0, |r| r.every_ms), every);

    // Shift with an arrow still changes the timeframe, which ends the replay
    assert_eq!(
        on_key(
            &mut app,
            KeyEvent::new(KeyCode::Right, KeyModifiers::SHIFT),
            0
        ),
        Effect::None
    );
    assert!(app.view.replay.is_none());
    app.set_timeframe(TF_1M);

    // Esc leaves the replay instead of the application
    execute_command(&mut app, "replay 100");
    assert_eq!(on_key(&mut app, plain(KeyCode::Esc), 0), Effect::None);
    assert!(app.view.replay.is_none());

    // `G` ends the replay at the newest candle
    execute_command(&mut app, "replay 100");
    assert_eq!(on_key(&mut app, key('G'), 0), Effect::None);
    assert!(app.view.replay.is_none());
    assert_eq!(app.view.offset, 0);

    // A word that is not a count is refused; `off` ends the replay
    execute_command(&mut app, "replay soon");
    assert!(app.view.replay.is_none());
    assert_eq!(
        message(&app).as_deref(),
        Some("Usage: :replay [candles] | off")
    );
    execute_command(&mut app, "replay 100");
    assert_eq!(execute_command(&mut app, "replay off"), Effect::None);
    assert!(app.view.replay.is_none());

    // Paper trading and tracked positions wait: they trade at the live price
    execute_command(&mut app, "replay 100");
    assert_eq!(on_key(&mut app, key('J'), 0), Effect::None);
    assert_eq!(app.modal, Modal::None);
    assert_eq!(
        message(&app).as_deref(),
        Some("Paper trading and positions are off during a replay")
    );
    assert_eq!(on_key(&mut app, key('P'), 0), Effect::None);
    assert_eq!(app.modal, Modal::None);

    // q still quits
    assert_eq!(on_key(&mut app, key('q'), 0), Effect::Quit);
}
