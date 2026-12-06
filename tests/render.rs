//! Verifies that the interface draws without panic or overflow across many combinations of
//! terminal size, state, theme and window, describing each state correctly. (requires the `dev`
//! feature)

#![cfg(feature = "dev")]

#[path = "common/render_states.rs"]
mod render_states;

use render_states::*;

use chartui::app::{
    AlertKind, LayoutMode, Modal, Position as TradePos, ScannerRow, ScannerTab, Side, SymbolInfo,
    fmt_pct, fmt_pct_dec, fmt_price, fmt_vol, now_ms,
};
use chartui::theme::{ALL_THEMES, Theme};
use chartui::ui::{Hit, Toggle};
use ratatui::buffer::Buffer;

#[test]
fn never_panics_and_keeps_click_targets_on_screen() {
    let th = Theme::indexed();
    for w in WIDTHS {
        for h in HEIGHTS {
            for state in STATES {
                let (_, hits) = render(&build(state), &th, w, h);
                for (hit, rect) in hits.hits() {
                    assert!(
                        rect.x + rect.width <= w && rect.y + rect.height <= h,
                        "{w}x{h} {state:?}: {hit:?} off screen at {rect:?}"
                    );
                }
            }
        }
    }
    for id in ALL_THEMES {
        let th = Theme::for_id(id, true);
        for state in [
            State::CvdDrawings,
            State::Mtf4,
            State::Scanner,
            State::Portfolio,
        ] {
            let _ = render(&build(state), &th, 180, 46);
        }
    }
}

#[test]
fn v4_features_render_cleanly() {
    let th = Theme::truecolor();
    let (buf, hits) = render(&build(State::CvdDrawings), &th, 200, 52);
    for expected in [
        "POC", "CVD", "S/R", "61.8%", "VPVR", "FIB", "Basis", "OI ", "L/S ", "1d", "30m",
    ] {
        assert!(contains(&buf, expected), "missing: {expected}");
    }
    assert!(hits.hits().iter().any(|(h, _)| matches!(h, Hit::Scanner)));

    // MTF 2x2: four timeframes of the same symbol
    let (mtf, _) = render(&build(State::Mtf4), &th, 200, 52);
    for expected in ["BTC/USDT 4h", "BTC/USDT 1h", "BTC/USDT 15m", "BTC/USDT 1m"] {
        assert!(contains(&mtf, expected), "MTF missing: {expected}");
    }

    // Scanner, Portfolio, R:R Position and Command Palette
    let (scan, _) = render(&build(State::Scanner), &th, 160, 44);
    assert!(
        contains(&scan, "Market Scanner")
            && contains(&scan, "Gainers")
            && contains(&scan, "SOLUSDT")
    );

    let (port, _) = render(&build(State::Portfolio), &th, 160, 44);
    assert!(contains(&port, "Local Portfolio Summary") && contains(&port, "Total PnL"));

    let (pos, _) = render(&build(State::PositionModal), &th, 160, 44);
    assert!(contains(&pos, "R:R 1:2.00") && contains(&pos, "Suggested size"));

    let (cmd, _) = render(&build(State::Command), &th, 160, 44);
    assert!(contains(&cmd, "theme tokyo"));
}

#[test]
fn v5_features_render_cleanly() {
    let th = Theme::truecolor();
    let (q, _) = render(&build(State::QuantV5), &th, 200, 52);
    for expected in ["ST", "DIV", "BT:Supertrend", "ATR ", "ORDER BOOK [×50]"] {
        assert!(contains(&q, expected), "QuantV5 missing: {expected}");
    }

    let (bt, _) = render(&build(State::Backtest), &th, 160, 44);
    assert!(
        contains(&bt, "Quick Backtest")
            && contains(&bt, "Supertrend")
            && contains(&bt, "Net Return")
    );

    let (hm, _) = render(&build(State::Heatmap), &th, 160, 44);
    assert!(contains(&hm, "Market Heatmap") && contains(&hm, "BTC") && contains(&hm, "SOL"));

    let (co, _) = render(&build(State::Correlation), &th, 160, 44);
    assert!(contains(&co, "Correlation Matrix") && contains(&co, "1.00"));

    let (ex, _) = render(&build(State::Exchanges), &th, 160, 44);
    assert!(
        contains(&ex, "Multi-Exchange")
            && contains(&ex, "Bybit")
            && contains(&ex, "OKX")
            && contains(&ex, "Arbitrage")
    );

    let (pp, _) = render(&build(State::Paper), &th, 160, 44);
    assert!(
        contains(&pp, "Paper Trading")
            && contains(&pp, "Balance")
            && contains(&pp, "Open Positions")
    );

    let (ind, _) = render(&build(State::IndSettings), &th, 160, 44);
    assert!(contains(&ind, "Indicator Period Settings") && contains(&ind, "Supertrend"));
}

#[test]
fn click_targets_line_up_with_their_labels() {
    let (buf, hits) = render(&build(State::Full), &Theme::indexed(), 180, 44);
    let (x, y) = find(&buf, "DOGE").expect("DOGE label");
    assert_eq!(hits.hit_at(x, y), Some(Hit::Symbol(1)));

    for (label, want) in [
        (" 1d", Hit::Timeframe(1)),
        (" 5m", Hit::Timeframe(6)),
        (" 1s", Hit::Timeframe(8)),
        ("vol", Hit::Toggle(Toggle::Volume)),
        ("scan", Hit::Scanner),
    ] {
        let (x, y) = find(&buf, label).unwrap_or_else(|| panic!("{label} label"));
        assert_eq!(hits.hit_at(x, y), Some(want), "{label}");
    }
}

#[test]
fn rows_fill_the_frame_without_wide_characters() {
    for state in STATES {
        let (buf, _) = render(&build(state), &Theme::truecolor(), 160, 44);
        for (y, l) in lines(&buf).into_iter().enumerate() {
            assert_eq!(
                l.chars().count(),
                160,
                "{state:?} row {y} must span the full width"
            );
            for c in l.chars() {
                assert!(
                    !c.is_control() && !is_wide(c),
                    "{state:?} row {y}: character {c:?} breaks the alignment"
                );
            }
        }
    }
}

#[test]
fn v6_features_render_cleanly() {
    let th = Theme::truecolor();

    // New chart layers and legend badges
    let (ov, _) = render(&build(State::OverlaysV6), &th, 200, 52);
    for expected in ["ICH", "STR", "SES", "LIQ", "NYH", "NYL"] {
        assert!(contains(&ov, expected), "OverlaysV6 missing: {expected}");
    }
    assert!(
        contains(&ov, "BOS") || contains(&ov, "CHoCH"),
        "market structure label"
    );
    assert!(contains(&ov, "LIQ "), "estimated liquidation band");

    // Paper position lines on the chart (the sample position is near the price)
    let (full, _) = render(&build(State::Full), &th, 200, 52);
    for expected in ["PENT", "PTP", "PSL"] {
        assert!(contains(&full, expected), "Paper line missing: {expected}");
    }

    // Backtest comparison matrix: the best net return is starred
    let (mx, _) = render(&build(State::MatrixV6), &th, 160, 44);
    for expected in ["5-Strategy Comparison", "★", "Sharpe", "MaxDD"] {
        assert!(contains(&mx, expected), "Matrix missing: {expected}");
    }
    let (detail, _) = render(&build(State::Backtest), &th, 160, 44);
    assert!(contains(&detail, "Sharpe") && !contains(&detail, "★"));
    // The costs and the sides of the backtests, in both views
    for buf in [&mx, &detail] {
        for expected in [
            "Fee 0.04%/side",
            "Slippage 0.00%",
            "long + short",
            "f: fee",
            "x: slippage",
            "d: sides",
            "s: sweep",
        ] {
            assert!(contains(buf, expected), "missing: {expected}");
        }
    }
    assert!(
        contains(
            &detail,
            "Recent trades (fee 0.04% and slippage 0.00% per side):"
        ),
        "the trade list names its costs"
    );

    // The parameter sweep of the selected strategy, over the bricks of a Renko chart
    let (sw, _) = render(&build(State::Sweep), &th, 160, 44);
    for expected in [
        "Parameter Sweep",
        "bricks)",
        "5/20",
        "9/21",
        "50/200",
        "current settings",
        "s: details",
    ] {
        assert!(contains(&sw, expected), "Sweep missing: {expected}");
    }
    assert!(!contains(&sw, "5-Strategy Comparison"));

    // Depth chart
    let (dp, _) = render(&build(State::Depth), &th, 160, 44);
    for expected in [
        "Order Book Depth",
        "BID",
        "ASK",
        "10 bp band",
        "imbalance",
        "◆",
    ] {
        assert!(contains(&dp, expected), "Depth missing: {expected}");
    }

    // Funding history and market breadth
    let (fd, _) = render(&build(State::Funding), &th, 160, 44);
    for expected in [
        "Funding History & Market Breadth",
        "Up",
        "Down",
        "Avg funding",
        "total",
    ] {
        assert!(
            contains(&fd, expected),
            "Funding window missing: {expected}"
        );
    }

    // Anomaly radar
    let (rd, _) = render(&build(State::Radar), &th, 160, 44);
    for expected in ["Anomaly Radar", "Symbol", "Move", "Speed", "24h movers"] {
        assert!(contains(&rd, expected), "Radar missing: {expected}");
    }

    // New sub-panes: the time-range label of the OI series
    let (oi, _) = render(&build(State::OiPane), &th, 200, 52);
    assert!(contains(&oi, "→"), "OI time-range label");
    let (_, _) = render(&build(State::StochPane), &th, 200, 52);

    // Portfolio: read-only live account section below the local positions
    let (port, _) = render(&build(State::Portfolio), &th, 160, 44);
    for expected in [
        "Local Portfolio Summary",
        "Total PnL",
        "Live Account (read-only)",
        "Wallet",
    ] {
        assert!(contains(&port, expected), "Portfolio missing: {expected}");
    }
}

#[test]
fn v6_modals_render_on_indexed_palette_too() {
    let th = Theme::indexed();
    for state in [
        State::OverlaysV6,
        State::MatrixV6,
        State::Depth,
        State::Funding,
        State::Radar,
        State::OiPane,
    ] {
        let _ = render(&build(state), &th, 180, 46);
    }
}

#[test]
fn version_is_visible_in_help_and_status_row() {
    let th = Theme::truecolor();
    let ver = format!("v{}", chartui::VERSION);

    // In the help screen title, at every size
    let (buf, _) = render(&build(State::Help), &th, 120, 40);
    assert!(contains(&buf, &ver), "no version in the help title: {ver}");

    // On the status row, on wide and narrow terminals
    for (w, h) in [(200, 52), (120, 40), (80, 24)] {
        let (buf, hits) = render(&build(State::Full), &th, w, h);
        assert!(
            contains(&buf, &ver),
            "{w}x{h}: no version in the status row"
        );
        for (hit, rect) in hits.hits() {
            assert!(
                rect.x + rect.width <= w && rect.y + rect.height <= h,
                "{hit:?} {rect:?}"
            );
        }
    }
}

#[test]
fn alert_selection_scrolls_into_view() {
    let mut app = base();
    for k in 0..12 {
        app.add_alert_kind("BTCUSDT", AlertKind::Price, 61_000.0 + f64::from(k) * 10.0);
    }
    let expected = app.alerts_for("BTCUSDT")[9].1.describe(app.decimals());
    app.modal = Modal::Alert {
        input: String::new(),
        selected: 9,
    };

    let (buf, _) = render(&app, &Theme::truecolor(), 160, 44);

    // The list does not fit the window; the selected alert must stay among the visible rows
    let marker = lines(&buf)
        .into_iter()
        .find(|l| l.contains("▸"))
        .expect("selection marker");
    assert!(marker.contains(&expected), "{marker}");
}

#[test]
fn alert_window_explains_the_conditions_and_their_options() {
    let mut app = base();
    for (kind, target) in [
        (AlertKind::Turn, 0.0),
        (AlertKind::EmaCross, 0.0),
        (AlertKind::VolSpike, 3.0),
    ] {
        assert!(app.add_alert_with(
            "BTCUSDT",
            kind,
            target,
            chartui::app::AlertOptions {
                repeat: true,
                lifetime_ms: None,
            }
        ));
    }
    app.modal = Modal::Alert {
        input: "rsi>70 ".into(),
        selected: 0,
    };

    let (buf, _) = render(&app, &Theme::truecolor(), 160, 44);
    for expected in [
        "Examples: 62000",
        "vol>3",
        "Then: repeat",
        "rsi>70 ",
        "Renko turned (repeat)",
        "EMA(1m) cross (repeat)",
        "Vol(1m) > 3 (repeat)",
        "Enter: add",
    ] {
        assert!(contains(&buf, expected), "missing: {expected}");
    }
    // At the smallest terminal the typed condition and the hints are still there
    let (buf, _) = render(&app, &Theme::truecolor(), 56, 16);
    assert!(
        contains(&buf, "rsi>70 "),
        "the typed condition stays visible"
    );
    assert!(contains(&buf, "Then: repeat"), "the hint about the options");
    assert!(
        contains(&buf, "EMA(1m) cross"),
        "the newest alerts stay listed"
    );
}

#[test]
fn portfolio_keeps_selection_visible_and_totals_every_position() {
    let mut app = base();
    for k in 0..8 {
        app.set_position(TradePos {
            symbol: format!("COIN{k}USDT"),
            side: Side::Long,
            entry: 100.0 + f64::from(k),
            qty: 1.0,
            leverage: 2.0,
            tp: None,
            sl: None,
        });
    }
    app.modal = Modal::Portfolio { cursor: 7 };

    let (buf, _) = render(&app, &Theme::truecolor(), 160, 44);
    let rows = lines(&buf);

    let marker = rows
        .iter()
        .find(|l| l.contains("▸"))
        .expect("selection marker");
    assert!(marker.contains("COIN7USDT"), "{marker}");
    assert!(rows.iter().any(|l| l.contains("8/8")), "position indicator");
    // The total row sums all eight positions, not just the five visible: total margin is 414
    let total = rows
        .iter()
        .find(|l| l.contains("Total Margin"))
        .expect("total row");
    assert!(total.contains("414"), "{total}");
}

#[test]
fn long_pair_names_do_not_shift_table_columns() {
    let long = "1000000BABYDOGEUSDT";

    // Search list: a 12-column contract name is shortened, the later columns stay in place
    let mut app = base();
    app.set_catalog(vec![SymbolInfo::new(long, "BABYDOGE", 8)]);
    app.modal = Modal::Search {
        query: "BABY".into(),
        cursor: 0,
    };
    let (buf, _) = render(&app, &Theme::truecolor(), 160, 44);
    let row = lines(&buf)
        .into_iter()
        .find(|l| l.contains("1000000BABY…"))
        .expect("truncated name");
    assert!(!row.contains("BABYDOGEUSDT"), "{row}");

    // The scanner table follows the same rule
    let mut app = base();
    app.scanner.push(ScannerRow {
        pair: long.into(),
        label: "BABYDOGE".into(),
        price: 0.123,
        chg_pct: 4.2,
        qvol: 1.0e9,
        funding: Some(0.0001),
        decimals: 8,
    });
    app.modal = Modal::Scanner {
        tab: ScannerTab::Gainers,
        cursor: 0,
    };
    let (buf, _) = render(&app, &Theme::truecolor(), 200, 52);
    assert!(contains(&buf, "1000000BABY…"));

    // Portfolio: a 12-column symbol name, then the side column one space away
    let mut app = base();
    app.set_position(TradePos {
        symbol: long.into(),
        side: Side::Long,
        entry: 1.0,
        qty: 1.0,
        leverage: 2.0,
        tp: None,
        sl: None,
    });
    app.modal = Modal::Portfolio { cursor: 0 };
    let (buf, _) = render(&app, &Theme::truecolor(), 160, 44);
    let marker = lines(&buf)
        .into_iter()
        .find(|l| l.contains("▸"))
        .expect("selection marker");
    assert!(marker.contains("1000000BABY… L 2x"), "{marker}");
}

#[test]
fn portfolio_keeps_roe_column_on_narrow_terminals() {
    let mut app = base();
    for k in 0..8 {
        app.set_position(TradePos {
            symbol: format!("COIN{k}USDT"),
            side: Side::Long,
            entry: 100.0 + f64::from(k),
            qty: 1.0,
            leverage: 2.0,
            tp: None,
            sl: None,
        });
    }
    app.modal = Modal::Portfolio { cursor: 0 };

    let (buf, _) = render(&app, &Theme::truecolor(), 80, 24);
    let rows = lines(&buf);
    let marker = rows
        .iter()
        .find(|l| l.contains("▸"))
        .expect("selection marker");

    // On a narrow terminal the symbol column shortens; the rightmost ROE column stays on screen
    assert!(marker.contains("COIN0U… L 2x"), "{marker}");
    assert!(marker.contains("+0.00%"), "{marker}");
    assert!(
        rows.iter().any(|l| l.contains("ROE")),
        "ROE header: {rows:?}"
    );
}

#[test]
fn date_range_dialog_previews_the_plan() {
    let app = build(State::DateRange);
    let (buf, _) = render(&app, &Theme::truecolor(), 120, 40);
    let text = lines(&buf).join("\n");
    assert!(text.contains("Date Range"), "{text}");
    assert!(text.contains("Start") && text.contains("End"), "{text}");
    // 5 days do not fit on 1m: the window announces the switched timeframe and candle count
    assert!(text.contains("5 days · 5m · 1,441 candles"), "{text}");
    assert!(text.contains("switching to 5m timeframe"), "{text}");
    assert!(
        text.contains("Space") || text.contains("Enter: go"),
        "{text}"
    );
}

#[test]
fn date_range_dialog_keeps_its_key_hint_on_narrow_terminals() {
    // On a narrow window the hints shorten but the closing key never leaves the screen
    // (smallest terminal is 56x16)
    for (w, h) in [(56u16, 16u16), (60, 18)] {
        let app = build(State::DateRange);
        let (buf, _) = render(&app, &Theme::truecolor(), w, h);
        assert!(
            contains(&buf, "Enter · Tab · Ctrl+U · Esc"),
            "{w}x{h}: {}",
            lines(&buf).join("\n")
        );
    }
    // A dialog a little narrower than its long hints shows them shortened but in full; the wide
    // dialog with every line complete is checked by `date_range_dialog_shows_its_longest_lines_in_full`
    let (buf, _) = render(&build(State::DateRange), &Theme::truecolor(), 64, 20);
    for text in [
        "d day · w week · m month · y year start",
        "Enter: go · Tab: field · Ctrl+U: clear · Esc: close",
        "Times are local · empty end = now",
    ] {
        assert!(contains(&buf, text), "64x20: {text}");
    }
}

#[test]
fn date_range_dialog_shows_its_longest_lines_in_full() {
    // On a terminal wide enough for the whole dialog nothing is clipped: the key hints, the
    // preview with its note and every error message a range can produce
    let (shown, errors) = date_range_dialog_texts();
    for (w, h) in [(74u16, 20u16), (120, 40)] {
        let (buf, _) = render(&build(State::DateRange), &Theme::truecolor(), w, h);
        for text in &shown {
            assert!(contains(&buf, text), "{w}x{h}: clipped: {text}");
        }
        for msg in &errors {
            let mut app = build(State::DateRange);
            let Modal::DateRange { fields, tab, .. } = app.modal else {
                panic!("date range dialog");
            };
            app.modal = Modal::DateRange {
                fields,
                tab,
                error: Some(msg.clone()),
            };
            let (buf, _) = render(&app, &Theme::truecolor(), w, h);
            assert!(contains(&buf, msg), "{w}x{h}: clipped: {msg}");
        }
    }
}

#[test]
fn percent_axis_labels_the_price_axis_and_badges_the_legend() {
    let app = build(State::PercentAxis);
    let (buf, hits) = render(&app, &Theme::truecolor(), 160, 44);
    let text = lines(&buf).join("\n");
    assert!(text.contains("[%]") && text.contains("[LOG]"), "{text}");
    assert!(
        text.contains("LOG %"),
        "the axis corner names the scale type"
    );
    // The grid labels on the price axis are percentages of the window start
    let g = hits.geom.expect("geometry");
    let labels: Vec<String> = (g.plot.y..g.plot.y + g.price_h)
        .map(|y| {
            (g.right()..g.area.right())
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
                .trim()
                .to_string()
        })
        .filter(|l| l.ends_with('%'))
        .collect();
    assert!(labels.len() >= 3, "percent labels: {labels:?}");
    for l in &labels {
        assert!(
            (l.starts_with('+') || l.starts_with('-')) && l.contains('.'),
            "expected a signed percentage: {l:?}"
        );
    }
    // The labels decrease from top to bottom (on the price axis, top = higher)
    let values: Vec<f64> = labels
        .iter()
        .map(|l| {
            l.trim_end_matches('%')
                .replace('+', "")
                .parse::<f64>()
                .expect("percent")
        })
        .collect();
    assert!(
        values.windows(2).all(|w| w[0] > w[1]),
        "descending order: {values:?}"
    );

    // With the percent axis off, the axis shows the price
    let plain = build(State::Crosshair);
    let (buf, hits) = render(&plain, &Theme::truecolor(), 160, 44);
    let g = hits.geom.expect("geometry");
    let axis: String = (g.plot.y..=g.time_y())
        .map(|y| {
            (g.right()..g.area.right())
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
        })
        .collect();
    assert!(!axis.contains('%'), "price axis: {axis}");
    assert!(!lines(&buf).join("\n").contains("[%]"));
}

#[test]
fn a_replay_badges_the_chart_and_names_its_keys() {
    let app = build(State::Replay);
    assert!(app.view.replay.is_some_and(|r| r.playing));
    // The series keeps every candle; the window moves over the ones up to the replay
    let total = app.total();
    assert_eq!(app.raw_total(), total - 60);
    for (w, h) in [(160u16, 44u16), (100, 30), (80, 24)] {
        let (buf, _) = render(&app, &Theme::truecolor(), w, h);
        let text = lines(&buf).join("\n");
        // The note on the time axis: what is left to play and the keys
        assert!(text.contains("REPLAY · 60 candles left"), "{w}x{h}: {text}");
        assert!(text.contains("Space play"), "{w}x{h}: {text}");
        // The countdown of the live candle is gone
        assert!(!text.contains("close "), "{w}x{h}: {text}");
    }
    let (buf, _) = render(&app, &Theme::truecolor(), 160, 44);
    let text = lines(&buf).join("\n");
    assert!(text.contains("[REPLAY]"), "{text}");
    assert!(text.contains("{ } speed · Esc exit"), "{text}");
    // A playing replay shows its speed in the place of the countdown
    assert!(text.contains("▸ 600 ms"), "{text}");
    // The legend counts the candles up to the replay
    assert!(text.contains(&format!("{} candles", total - 60)), "{text}");
    assert!(!text.contains("HISTORY"), "{text}");

    // Paused, the speed is not shown and the badge stays; the countdown of the live candle
    // does not come back
    let mut paused = app.clone();
    paused.replay_play(now_ms());
    assert!(paused.view.replay.is_some_and(|r| !r.playing));
    for (w, h) in [(160u16, 44u16), (100, 30)] {
        let (buf, _) = render(&paused, &Theme::truecolor(), w, h);
        let text = lines(&buf).join("\n");
        assert!(text.contains("[REPLAY]"), "{w}x{h}: {text}");
        assert!(!text.contains("▸ 600 ms"), "{w}x{h}: {text}");
        assert!(!text.contains("close "), "{w}x{h}: {text}");
    }

    // In the four-chart layout every pane carries the badge
    let mut grid = build(State::Replay);
    grid.view.layout = LayoutMode::Grid4;
    let (buf, _) = render(&grid, &Theme::truecolor(), 200, 52);
    let shown = lines(&buf).iter().filter(|l| l.contains(" REPLAY")).count();
    assert_eq!(shown, 4, "{}", lines(&buf).join("\n"));

    // The help screen names the replay
    let (help, _) = render(&build(State::Help), &Theme::truecolor(), 160, 44);
    assert!(contains(&help, ":replay"));
}

#[test]
fn range_view_badges_the_window_and_offers_live_return() {
    for (w, h) in [(160u16, 44u16), (100, 30), (80, 24)] {
        let app = build(State::RangeView);
        let (buf, _) = render(&app, &Theme::truecolor(), w, h);
        let text = lines(&buf).join("\n");
        assert!(text.contains("RANGE 2024-03-10"), "{w}x{h}: {text}");
        assert!(text.contains("Space: live"), "{w}x{h}: {text}");
        // The clock label is not drawn right next to the note (at least two blank columns)
        assert!(text.contains("Space: live  "), "{w}x{h}: {text}");
        assert!(!text.contains("HISTORY"), "{w}x{h}: {text}");
    }
}

/// Number of `dd Mon` style date labels in the row.
fn date_labels(row: &str) -> usize {
    let chars: Vec<char> = row.chars().collect();
    (0..chars.len().saturating_sub(5))
        .filter(|&o| {
            chars[o].is_ascii_digit()
                && chars[o + 1].is_ascii_digit()
                && chars[o + 2] == ' '
                && chars[o + 3].is_alphabetic()
                && chars[o + 4].is_alphabetic()
                && chars[o + 5].is_alphabetic()
        })
        .count()
}

/// Clock labels in `hh:mm` form on the row (left to right).
fn clock_labels(row: &str) -> Vec<String> {
    let chars: Vec<char> = row.chars().collect();
    (0..chars.len().saturating_sub(4))
        .filter(|&o| {
            chars[o].is_ascii_digit()
                && chars[o + 1].is_ascii_digit()
                && chars[o + 2] == ':'
                && chars[o + 3].is_ascii_digit()
                && chars[o + 4].is_ascii_digit()
        })
        .map(|o| chars[o..o + 5].iter().collect())
        .collect()
}

#[test]
fn time_axis_is_labelled_at_every_terminal_size_and_zoom_level() {
    // The time axis shows clock labels even without a range note: while computing the space the
    // note takes, the noteless case skipped every label and the axis stayed empty at every size.
    for (w, h) in [
        (56u16, 16u16),
        (80, 24),
        (120, 35),
        (160, 44),
        (200, 52),
        (240, 60),
    ] {
        for pitch in [1usize, 3, 7, 14] {
            let mut app = base();
            app.view.pitch = pitch;
            let (buf, hits) = render(&app, &Theme::truecolor(), w, h);
            let g = hits.geom.unwrap_or_else(|| panic!("{w}x{h}: no geometry"));
            let row = &lines(&buf)[g.time_y() as usize];
            let n = clock_labels(row).len();
            assert!(
                n >= 1,
                "{w}x{h} candle width {pitch}: time axis is empty: {row:?}"
            );
        }
    }
}

#[test]
fn time_axis_is_labelled_in_every_pane_of_multi_pane_layouts() {
    for layout in [LayoutMode::Split2, LayoutMode::Grid4, LayoutMode::Mtf4] {
        for pitch in [1usize, 3, 14] {
            let mut app = base();
            app.view.layout = layout;
            app.view.pitch = pitch;
            let (buf, hits) = render(&app, &Theme::truecolor(), 200, 52);
            let rows = lines(&buf);
            let g = hits
                .geom
                .unwrap_or_else(|| panic!("{}: no geometry", layout.label()));
            assert!(
                !clock_labels(&rows[g.time_y() as usize]).is_empty(),
                "{} candle width {pitch}: the active pane's time axis is empty",
                layout.label()
            );
            // The last body row is the time axis of the bottom-row panes; in the 2x2 layout the
            // top row's axis sits right above the horizontal separator
            let bottom = clock_labels(&rows[49]).len();
            assert!(
                bottom >= 2,
                "{} candle width {pitch}: {bottom} labels in the bottom panes: {:?}",
                layout.label(),
                rows[49]
            );
            if layout != LayoutMode::Split2 {
                let sep = rows
                    .iter()
                    .position(|l| l.contains("─┼─"))
                    .unwrap_or_default();
                assert!(
                    clock_labels(&rows[sep - 1]).len() >= 2,
                    "{} candle width {pitch}: the top panes' time axis is empty: {:?}",
                    layout.label(),
                    rows[sep - 1]
                );
            }
        }
    }
}

#[test]
fn merged_zoom_out_labels_the_time_axis_and_badges_the_legend() {
    // The sample 1m series is 480 candles. Merging by 2 gives 240 units, which does not fit in
    // 200 columns (plot area 146); merging by 5 leaves 96 units and the whole series is visible.
    let mut app = base();
    app.view.pitch = 1;
    app.view.agg = 2;
    let (buf, hits) = render(&app, &Theme::truecolor(), 200, 52);
    let text = lines(&buf).join("\n");
    assert!(text.contains("[×2]"), "the legend names the merge: {text}");
    // The candle count in the legend is that of the raw series (not the merged 241), like the
    // status bar below
    let rows = lines(&buf);
    let legend = rows
        .iter()
        .find(|l| l.contains("close "))
        .expect("legend row");
    assert!(
        legend.contains("480 candles") && !legend.contains("241 candles"),
        "{legend}"
    );
    let g = hits.geom.expect("geometry");
    let plot_w = g.plot.width;
    assert_eq!(
        (g.pitch, g.n),
        (1, usize::from(plot_w)),
        "the area fills with merged candles"
    );
    assert!(g.start > 0, "the whole series is not visible");
    // With 2-minute candles the labels fall on the half hour
    let row = &lines(&buf)[g.time_y() as usize];
    let labels = clock_labels(row);
    assert!(labels.len() >= 3, "{labels:?}");
    assert!(
        labels
            .iter()
            .all(|l| l.ends_with(":00") || l.ends_with(":30")),
        "{labels:?}"
    );

    app.view.agg = 5;
    let (buf, hits) = render(&app, &Theme::truecolor(), 200, 52);
    let text = lines(&buf).join("\n");
    assert!(text.contains("[×5]"), "{text}");
    let g = hits.geom.expect("geometry");
    // 480 candles make 96 units; 97 with the half units at both ends of the series
    assert_eq!(
        app.shown().candles().len(),
        97,
        "the sample data does not start on the hour"
    );
    assert_eq!((g.start, g.n), (0, 97), "the whole series is visible");
    // With 5-minute candles the labels fall on the hour
    let labels = clock_labels(&lines(&buf)[g.time_y() as usize]);
    assert!(labels.len() >= 3, "{labels:?}");
    assert!(labels.iter().all(|l| l.ends_with(":00")), "{labels:?}");

    // In the multi-pane layout the step applies to each pane's period: 4h ×2 = 8-hour candles get
    // an axis labelled with dates (top row), 1m ×2 = 2-minute candles one labelled with half hours
    app.view.agg = 2;
    app.view.layout = LayoutMode::Mtf4;
    let (buf, hits) = render(&app, &Theme::truecolor(), 240, 60);
    let rows = lines(&buf);
    let g = hits.geom.expect("geometry");
    let sep = rows
        .iter()
        .position(|l| l.contains("─┼─"))
        .unwrap_or_default();
    assert!(date_labels(&rows[sep - 1]) >= 2, "{:?}", rows[sep - 1]);
    assert!(clock_labels(&rows[57]).len() >= 2, "{:?}", rows[57]);
    assert_eq!(g.pitch, 1);
}

// ---- Price-based charts ------------------------------------------------------------------

/// What the price area of a drawn chart holds: filled bodies (bricks, columns) and Kagi steps.
fn price_area_glyphs(
    buf: &ratatui::buffer::Buffer,
    g: chartui::chart::ChartGeom,
) -> (usize, usize, usize) {
    let (mut bodies, mut steps, mut verticals) = (0, 0, 0);
    for y in g.plot.y..g.plot.y + g.price_h {
        for x in g.plot.x..g.right() {
            match buf[(x, y)].symbol() {
                "\u{2588}" | "\u{2580}" | "\u{2584}" => bodies += 1,
                "\u{2500}" => steps += 1,
                "\u{2502}" => verticals += 1,
                _ => {}
            }
        }
    }
    (bodies, steps, verticals)
}

#[test]
fn price_based_charts_badge_the_legend_and_draw_their_units() {
    for (state, mode, badge) in [
        (State::Renko, chartui::app::ChartMode::Renko, " [Renko "),
        (
            State::LineBreak,
            chartui::app::ChartMode::LineBreak,
            " [LB]",
        ),
        (State::Kagi, chartui::app::ChartMode::Kagi, " [Kagi "),
        (
            State::PointFigure,
            chartui::app::ChartMode::PointFigure,
            " [P&F ",
        ),
        (
            State::RangeBars,
            chartui::app::ChartMode::RangeBars,
            " [Range ",
        ),
        (
            State::VolumeBars,
            chartui::app::ChartMode::VolumeBars,
            " [Volume ",
        ),
    ] {
        let app = build(state);
        assert_eq!(app.view.chart_mode, mode);
        let units = app.shown().candles().len();
        assert!(
            units >= 3,
            "{state:?}: {units} units from the sample series"
        );
        let (buf, hits) = render(&app, &Theme::truecolor(), 160, 44);
        let mut rows = lines(&buf);
        // The legend names the chart with the size of one unit: a price, a volume for volume
        // bars; Line Break has no size
        let legend: Vec<&String> = rows.iter().filter(|l| l.contains(badge)).collect();
        assert_eq!(legend.len(), 1, "{state:?}: {badge:?} in {rows:?}");
        let mut sized = badge.to_string();
        if let Some(size) = app.unit_size() {
            // One decimal place as the sample symbol has, or the volume notation
            let text = match size {
                chartui::app::UnitSize::Price(v) => chartui::app::fmt_price(v, 1),
                chartui::app::UnitSize::Volume(v) => chartui::app::fmt_vol(v),
            };
            sized.push_str(&text);
        }
        assert!(
            legend[0].contains(&sized),
            "{state:?}: {sized:?} not in {}",
            legend[0]
        );
        // The units and the raw candles behind them are counted. The right side of the row is
        // shown whole or left out, so it takes a row wide enough for it: at 160 columns the
        // badges and the prices of the left side come first and the count is left out.
        let (wide, _) = render(&app, &Theme::truecolor(), 200, 44);
        rows = lines(&wide);
        let plural = |n: usize| if n == 1 { "" } else { "s" };
        let counted = format!(
            "{units} unit{} · {} candle{}",
            plural(units),
            app.cur().candles.len(),
            plural(app.cur().candles.len())
        );
        assert!(
            rows.iter().any(|l| l.contains(&counted)),
            "{state:?}: {counted:?} in {rows:?}"
        );
        // What the chart draws
        let g = hits
            .geom
            .unwrap_or_else(|| panic!("{state:?}: no geometry"));
        let (bodies, steps, verticals) = price_area_glyphs(&buf, g);
        let letters = letters_in_plot(&buf, g);
        match mode {
            chartui::app::ChartMode::Kagi => {
                assert!(steps > 0 && verticals > 0, "{state:?}: Kagi lines");
                assert_eq!(bodies, 0, "{state:?}: a Kagi chart has no bodies");
            }
            // A Point & Figure column is a stack of X or O letters
            chartui::app::ChartMode::PointFigure => {
                assert!(
                    letters.0 > 0 && letters.1 > 0,
                    "{state:?}: columns of X and O: {letters:?}"
                );
                assert_eq!(bodies, 0, "{state:?}: no bodies on a Point & Figure chart");
                assert_eq!(steps + verticals, 0, "{state:?}: no Kagi lines");
            }
            _ => {
                assert!(bodies > 0, "{state:?}: bricks, columns or bars");
                assert_eq!(steps, 0, "{state:?}: no Kagi steps");
                assert_eq!(letters, (0, 0), "{state:?}: no letters");
            }
        }
    }
}

/// Letters of a Point & Figure chart in the price area: `(X, O)`.
fn letters_in_plot(buf: &Buffer, g: chartui::chart::ChartGeom) -> (usize, usize) {
    let (mut x, mut o) = (0, 0);
    for y in g.plot.y..g.plot.y + g.price_h {
        for px in g.plot.x..g.right() {
            match buf[(px, y)].symbol() {
                "X" => x += 1,
                "O" => o += 1,
                _ => {}
            }
        }
    }
    (x, o)
}

#[test]
fn price_based_charts_are_labelled_at_every_terminal_size_and_zoom_level() {
    // The columns of a price-based chart are not evenly spaced in time: the labels follow the
    // columns and the clock format of the timeframe, at every size and candle width.
    for state in [
        State::Renko,
        State::LineBreak,
        State::Kagi,
        State::PointFigure,
        State::RangeBars,
        State::VolumeBars,
    ] {
        for (w, h) in [
            (56u16, 16u16),
            (80, 24),
            (120, 35),
            (160, 44),
            (200, 52),
            (240, 60),
        ] {
            for pitch in [1usize, 3, 7, 14] {
                let mut app = build(state);
                app.view.pitch = pitch;
                let (buf, hits) = render(&app, &Theme::truecolor(), w, h);
                let g = hits
                    .geom
                    .unwrap_or_else(|| panic!("{state:?} {w}x{h}: no geometry"));
                let row = &lines(&buf)[g.time_y() as usize];
                // A label is a date or a clock time. The columns are labelled every so many
                // columns, a dozen per label at least: a chart with few units at a narrow
                // candle width has a single labelled column, and it carries the date
                assert!(
                    row.contains(|c: char| c.is_ascii_digit()),
                    "{state:?} {w}x{h} candle width {pitch}: time axis is empty: {row:?}"
                );
                let units = app.shown().candles().len() as i64;
                let per_label = (12 + pitch as i64 - 1) / pitch as i64;
                if units > per_label {
                    assert!(
                        !clock_labels(row).is_empty(),
                        "{state:?} {w}x{h} candle width {pitch}: no clock label: {row:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_price_based_chart_without_a_single_unit_says_so() {
    use std::fmt::Write as _;

    // A flat series: the price has not moved enough. The chart names what it waits for and the
    // size it waits for, instead of the spinner of a series that is still loading.
    // `(chart, unit, what is waited for)`: a size in prices, a volume target or nothing
    for (mode, noun, waits_for) in [
        (chartui::app::ChartMode::Renko, "brick", "size"),
        (chartui::app::ChartMode::LineBreak, "column", ""),
        (chartui::app::ChartMode::Kagi, "line", "size"),
        (chartui::app::ChartMode::PointFigure, "column", "size"),
        (chartui::app::ChartMode::RangeBars, "bar", "size"),
        (chartui::app::ChartMode::VolumeBars, "bar", "target"),
    ] {
        let mut app = build(State::NoUnits);
        app.set_chart_mode(mode);
        assert_eq!(app.shown().candles().len(), 0, "{mode:?}");
        let mut expected = format!("No {noun} formed yet");
        if let Some(size) = app.unit_size() {
            let value = match size {
                chartui::app::UnitSize::Price(v) => chartui::app::fmt_price(v, 1),
                chartui::app::UnitSize::Volume(v) => chartui::app::fmt_vol(v),
            };
            assert_ne!(waits_for, "", "{mode:?} has no size");
            let _ = write!(expected, " · {waits_for} {value}");
        } else {
            assert_eq!(waits_for, "", "{mode:?}: no size, nothing waited for");
        }
        for (w, h) in [(160u16, 44u16), (72, 20), (56, 16)] {
            let (buf, _) = render(&app, &Theme::truecolor(), w, h);
            assert!(
                contains(&buf, &expected),
                "{mode:?} {w}x{h}: {expected:?} not on the screen"
            );
            assert!(!contains(&buf, "loading"), "{mode:?} {w}x{h}");
        }
    }
}

/// The legend row of the main chart: the one that shows a candle's open.
fn legend_row(buf: &Buffer) -> String {
    lines(buf)
        .into_iter()
        .find(|l| l.contains("   O "))
        .unwrap_or_default()
}

#[test]
fn the_legend_shows_its_values_whole_or_not_at_all() {
    let mut app = base();
    let price = app.ticker().price;
    let entry = price * 0.97;
    app.set_position(TradePos {
        symbol: app.info().pair.clone(),
        side: Side::Long,
        entry,
        qty: 0.5,
        leverage: 10.0,
        tp: None,
        sl: None,
    });
    let (pnl, roe) = app
        .position_for(&app.info().pair.clone())
        .map(|p| (p.pnl(price), p.roe_pct(price)))
        .unwrap_or_default();
    let Some(c) = app.shown().candles().last().copied() else {
        unreachable!("the sample has candles")
    };
    let change = (c.close - c.open) / c.open * 100.0;
    let dec = app.decimals();
    let (o, h, l, cl) = (
        fmt_price(c.open, dec),
        fmt_price(c.high, dec),
        fmt_price(c.low, dec),
        fmt_price(c.close, dec),
    );
    let th = Theme::truecolor();

    // From the minimum width to one that holds everything, with and without the side panel
    for w in [56u16, 64, 72, 80, 96, 110, 120, 128, 140, 160, 180, 200] {
        let (buf, _) = render(&app, &th, w, 44);
        let row = legend_row(&buf);
        assert!(!row.is_empty(), "{w}: no legend row");
        // The position is always there, in the long form or in the short one, and never cut
        let long = row.contains("LONG 10x ");
        let short = row.contains(" L +$");
        assert!(long || short, "{w}: the position is missing: {row:?}");
        if long {
            let text = format!("LONG 10x +${} ({})", fmt_vol(pnl), fmt_pct(roe));
            assert!(row.contains(&text), "{w}: {text:?} not in {row:?}");
        }
        if short {
            let text = format!(" L +${} ({})", fmt_vol(pnl), fmt_pct_dec(roe, 1));
            assert!(row.contains(&text), "{w}: {text:?} not in {row:?}");
        }
        // The candle countdown is whole
        if let Some(at) = row.find("close ") {
            let clock: String = row[at + 6..].chars().take(5).collect();
            let ok = clock.len() == 5
                && clock.as_bytes().get(2) == Some(&b':')
                && clock[..2].parse::<u8>().is_ok();
            assert!(ok, "{w}: countdown cut: {row:?}");
        }
        // The candle count is whole
        if row.contains("candle") {
            // The whole word: a count that was cut would end in the middle of it
            let n = app.cur().candles.len();
            assert!(row.contains(&format!(" {n} candles")), "{w}: {row:?}");
        }
        // The prices of the left side are whole. They are looked for left of the right side,
        // whose short form begins with a side letter too.
        let side_at = ["LONG 10x ", " L +$", " L -$", " S +$", " S -$", "close "]
            .iter()
            .filter_map(|m| row.find(m))
            .min()
            .unwrap_or(row.len());
        let left = &row[..side_at];
        for (label, value) in [("   O ", &o), ("  H ", &h), ("  L ", &l)] {
            if left.contains(label) {
                let text = format!("{label}{value}");
                assert!(left.contains(&text), "{w}: {text:?} cut in {row:?}");
            }
        }
        if left.contains("  C ") {
            let text = format!("  C {cl}  {}", fmt_pct(change));
            assert!(left.contains(&text), "{w}: {text:?} cut in {row:?}");
        }
    }

    // Wide enough for the whole right side
    let (buf, _) = render(&app, &th, 200, 44);
    let row = legend_row(&buf);
    let text = format!("LONG 10x +${} ({})   close ", fmt_vol(pnl), fmt_pct(roe));
    assert!(row.contains(&text), "{text:?} not in {row:?}");
    let n = app.cur().candles.len();
    assert!(row.contains(&format!(" {n} candles")), "{row:?}");
}
