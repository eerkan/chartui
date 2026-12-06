//! Screen sweep of the Turkish interface: every state of the sample data is drawn in Turkish at
//! every size without a panic and with click targets on screen, Turkish labels, dates and plural
//! forms are right, and no English interface text is left on a Turkish screen. (`dev` feature
//! required)
//!
//! The language is process-wide, so these tests live in their own file (own process); no test
//! here switches back to English, which would break the other tests of this process.
//!
//! Expected texts are read from the translation table wherever possible instead of being written
//! as Turkish literals, so a missing table entry fails the test instead of hiding in it.

#![cfg(feature = "dev")]

#[path = "common/render_states.rs"]
mod render_states;

use std::collections::HashSet;

use chartui::app::{
    App, ChartMode, LayoutMode, ScannerTab, SubPane, fmt_countdown, fmt_date, fmt_duration,
    fmt_plan, fmt_span,
};
use chartui::config::Config;
use chartui::i18n::{self, ENTRIES, Lang, lang, set_lang, tr_in};
use chartui::indicators::CandlePatternKind;
use chartui::paper::{REASON_LIQ, REASON_MANUAL, reason_label};
use chartui::strategy::StrategyId;
use chartui::t;
use chartui::theme::{Theme, ThemeId};

use render_states::*;

const DAY: i64 = 86_400_000;
const HOUR: i64 = 3_600_000;

/// This process is Turkish. Called at the start of every test; a second call is harmless.
fn turkish() {
    set_lang(Lang::Tr);
}

/// The Turkish translation of a text of the table. The key must have an entry that differs from
/// it, otherwise a check against it would pass vacuously with the English text.
fn tr(key: &str) -> String {
    let text = tr_in(Lang::Tr, key);
    assert_ne!(text, key, "the table has no translation for {key:?}");
    text.to_string()
}

/// A text that is the same in both languages.
fn same(key: &str) -> String {
    assert_eq!(tr_in(Lang::Tr, key), key, "{key:?} is not language-neutral");
    key.to_string()
}

fn turkish_letters(text: &str) -> usize {
    text.chars()
        .filter(|c| c.is_alphabetic() && !c.is_ascii())
        .count()
}

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 4)
        .map(str::to_lowercase)
        .collect()
}

/// Words of the English interface texts that never occur in a Turkish translation; a Turkish
/// screen must not show them.
fn english_only_words() -> Vec<String> {
    // Command names (the same in every language), technical terms the table does not repeat and
    // trading jargon the Turkish interface uses in English too
    const SHARED: &[&str] = &[
        "win",
        "rate",
        "profit",
        "factor",
        "theme",
        "scan",
        "portfolio",
        "depth",
        "funding",
        "radar",
        "alert",
        "export",
        "clear",
        "add",
        "split",
        "binance",
        "catppuccin",
        "tokyo",
        "amber",
        "mono",
        "light",
        "sharpe",
        "supertrend",
        "bollinger",
        "stoch",
        "ichimoku",
        "telegram",
        "discord",
        "slack",
        "csv",
        "html",
    ];
    let turkish: String = ENTRIES
        .iter()
        .map(|(_, value)| value.to_lowercase())
        .collect::<Vec<_>>()
        .join(" ");
    let turkish_words: HashSet<String> = words(&turkish).into_iter().collect();
    let mut out: Vec<String> = ENTRIES
        .iter()
        .flat_map(|(key, _)| words(key))
        .filter(|w| !turkish_words.contains(w) && !SHARED.contains(&w.as_str()))
        .collect();
    out.sort();
    out.dedup();
    out
}

#[test]
fn turkish_renders_every_state_at_every_size() {
    turkish();
    let th = Theme::indexed();
    for w in WIDTHS {
        for h in HEIGHTS {
            for state in STATES {
                let (_, hits) = render(&build(state), &th, w, h);
                for (hit, rect) in hits.hits() {
                    assert!(
                        rect.x + rect.width <= w && rect.y + rect.height <= h,
                        "{w}x{h} {state:?}: {hit:?} outside the screen at {rect:?}"
                    );
                }
            }
        }
    }
    for id in chartui::theme::ALL_THEMES {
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
fn turkish_rows_fill_the_frame_without_wide_characters() {
    turkish();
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
fn turkish_screens_show_turkish() {
    turkish();
    for state in STATES {
        let (buf, _) = render(&build(state), &Theme::truecolor(), 160, 44);
        let letters: usize = lines(&buf).iter().map(|l| turkish_letters(l)).sum();
        assert!(
            letters >= 3,
            "{state:?}: only {letters} Turkish letters on the screen"
        );
    }
}

#[test]
fn no_english_interface_text_on_turkish_screens() {
    turkish();
    let leaks = english_only_words();
    assert!(
        leaks.len() > 50,
        "the leak list must not be empty: {leaks:?}"
    );
    for state in STATES {
        for (w, h) in [(120u16, 40u16), (160, 44), (200, 52)] {
            let (buf, _) = render(&build(state), &Theme::truecolor(), w, h);
            for (y, l) in lines(&buf).into_iter().enumerate() {
                let row_words = words(&l);
                let found: Vec<&String> = row_words
                    .iter()
                    .filter(|word| leaks.binary_search(word).is_ok())
                    .collect();
                assert!(
                    found.is_empty(),
                    "{state:?} {w}x{h} row {y}: English text left {found:?}: {l}"
                );
            }
        }
    }
}

#[test]
fn turkish_labels_come_from_the_table() {
    turkish();
    assert_eq!(ChartMode::Candles.label(), tr("Candle"));
    assert_eq!(ChartMode::Line.label(), tr("Line"));
    assert_eq!(SubPane::None.label(), tr("Off"));
    assert_eq!(LayoutMode::Split2.label(), tr("1x2"));
    assert_eq!(LayoutMode::Mtf4.label(), same("MTF"));
    assert_eq!(ScannerTab::Gainers.label(), tr("Gainers"));
    assert_eq!(ScannerTab::Losers.label(), tr("Losers"));
    assert_eq!(ThemeId::Binance.name(), tr("Binance Dark"));
    assert_eq!(ThemeId::Light.name(), tr("Light"));
    assert_eq!(ThemeId::Monochrome.name(), tr("Monochrome"));
    assert_eq!(StrategyId::EmaCross.name(), tr("EMA Cross"));
    assert_eq!(StrategyId::MacdCross.name(), tr("MACD Cross"));
    assert_eq!(CandlePatternKind::Hammer.tag(), tr("HAM↑"));
    assert_eq!(CandlePatternKind::ShootingStar.tag(), tr("SS↓"));
    assert_eq!(CandlePatternKind::Doji.tag(), same("DOJI"));
    // The texts above are really translated: Turkish differs from the English key
    assert_ne!(tr("Candle"), "Candle");
    assert_ne!(tr("Off"), "Off");
    assert_ne!(tr("Binance Dark"), "Binance Dark");
    assert_ne!(tr("EMA Cross"), "EMA Cross");
    assert_ne!(tr("HAM↑"), "HAM↑");
    // Journal reasons: language-neutral values plus the labels older versions wrote in Turkish
    assert_eq!(reason_label(REASON_LIQ), tr("LIQ"));
    assert_eq!(reason_label(REASON_MANUAL), tr("Manual"));
    assert_eq!(reason_label("TP"), "TP");
    // A legacy Turkish label is recognised and shown as the table's label for its reason
    assert_eq!(reason_label(&tr("LIQ")), tr("LIQ"));
    assert_eq!(reason_label(&tr("Manual")), tr("Manual"));
}

#[test]
fn turkish_screens_show_turkish_titles() {
    turkish();
    let th = Theme::truecolor();
    let (full, hits) = render(&build(State::Full), &th, 180, 44);
    for key in ["ORDER BOOK", "RECENT TRADES", "Vol ", "help", "quit"] {
        assert!(contains(&full, &tr(key)), "missing: {key}");
    }
    // The click target sits under the translated label: the volume button
    let label = tr("vol");
    let (x, y) = find(&full, &label).unwrap_or_else(|| panic!("label {label}"));
    assert!(
        hits.hit_at(x, y).is_some(),
        "the {label} label must be clickable"
    );
    // Titles are formatted: their text before the placeholder must be on screen
    let head = |key: &str, cut: &str| tr(key).split(cut).next().unwrap_or("").to_string();
    let (scan, _) = render(&build(State::Scanner), &th, 160, 44);
    assert!(contains(
        &scan,
        &head("Market Scanner ({} contract{:p})", " (")
    ));
    assert!(contains(&scan, &tr("Gainers")));
    let (port, _) = render(&build(State::Portfolio), &th, 160, 44);
    assert!(contains(&port, &tr("Local Portfolio Summary")) && contains(&port, &tr("Margin")));
    let (help, _) = render(&build(State::Help), &th, 140, 40);
    assert!(contains(
        &help,
        &head("Keys & Shortcuts · chartui v{}", " · ")
    ));
    let (bt, _) = render(&build(State::Backtest), &th, 160, 44);
    assert!(contains(&bt, &head("Quick Backtest · {} ({})", " · ")));
    assert!(contains(&bt, &tr("Net Return: ")));
    // The costs and the sides, and the parameter sweep over the bricks of a Renko chart
    let (sw, _) = render(&build(State::Sweep), &th, 160, 44);
    let keys = tr("f: fee · x: slippage · d: sides · s: sweep · m: compare");
    for text in [&tr("Fee "), &tr("Slippage "), &tr("long + short"), &keys] {
        assert!(contains(&bt, text), "the backtest window is missing {text}");
        assert!(contains(&sw, text), "the sweep is missing {text}");
    }
    for text in [
        head("Quick Backtest · Parameter Sweep · {} ({})", " · "),
        tr("▸ current settings · ★ best net return · in the order of the parameters"),
        tr("brick"),
    ] {
        assert!(contains(&sw, &text), "the sweep is missing {text}");
    }
    assert!(
        !lines(&sw)
            .iter()
            .any(|l| l.contains("current settings") || l.contains("Fee ")),
        "no English text is left on the Turkish screen"
    );
    // The bar replay: badge, note and keys in Turkish
    let (rp, _) = render(&build(State::Replay), &th, 160, 44);
    let note = i18n::format(
        &tr("REPLAY · {} candle{:p} left  ·  → ← step · Space play · {} {} speed · Esc exit"),
        &[&60_usize, &"{", &"}"],
    );
    for text in [tr(" [REPLAY]"), note] {
        assert!(contains(&rp, &text), "the replay is missing {text}");
    }
    assert!(
        !lines(&rp)
            .iter()
            .any(|l| l.contains("candles left") || l.contains("step")),
        "no English text is left on the Turkish screen"
    );
    let (q, _) = render(&build(State::QuantV5), &th, 200, 52);
    assert!(contains(&q, &format!("{} [×50]", tr("ORDER BOOK"))));
}

#[test]
fn turkish_date_range_dialog_shows_its_longest_lines_in_full() {
    turkish();
    let (shown, errors) = date_range_dialog_texts();
    for (w, h) in [(74u16, 20u16), (120, 40)] {
        let (buf, _) = render(&build(State::DateRange), &Theme::truecolor(), w, h);
        for text in &shown {
            assert!(contains(&buf, text), "{w}x{h}: clipped: {text}");
        }
        for msg in &errors {
            let mut app = build(State::DateRange);
            let chartui::app::Modal::DateRange { fields, tab, .. } = app.modal else {
                panic!("date range dialog");
            };
            app.modal = chartui::app::Modal::DateRange {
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
fn turkish_dates_and_durations_follow_the_language() {
    turkish();
    assert_eq!(fmt_duration(45_000), "45sn");
    assert_eq!(fmt_duration(180_000), "3dk");
    assert_eq!(fmt_duration(9_000_000), "2s 30dk");
    assert_eq!(fmt_duration(97_200_000), "1g 3s");
    assert_eq!(fmt_countdown(2 * DAY + 7_200_000, 7 * DAY), "2g 02:00");
    // `05.12.2026`: day and month with a dot, no dash
    let date = fmt_date(1_795_466_200_000);
    assert_eq!(date.len(), 10, "{date}");
    assert_eq!(&date[2..3], ".");
    assert_eq!(&date[5..6], ".");
    assert!(!date.contains('-'), "{date}");
    // Every span phrase is in the table: no English unit is left in the Turkish text
    for (ms, english) in [
        (DAY, "1 day"),
        (2 * DAY, "2 days"),
        (90 * DAY, "3 months"),
        (65 * DAY, "2 months 5 days"),
        (DAY + 3 * HOUR, "1 day 3 hours"),
        (90 * 60_000, "1 hour 30 minutes"),
        (45 * 60_000, "45 minutes"),
        (3_600_000, "1 hour"),
        (1_000, "1 second"),
    ] {
        assert_ne!(fmt_span(ms), english, "{ms} ms");
    }
    let plan = chartui::app::plan_range(0, 5 * DAY, 8).expect("plan");
    // In a plan the thousands separator is a dot in Turkish (it is a comma in English)
    assert!(
        fmt_plan(0, 5 * DAY, plan).contains("1.441"),
        "{}",
        fmt_plan(0, 5 * DAY, plan)
    );
}

#[test]
fn turkish_messages_are_formatted_without_plural_suffix() {
    turkish();
    // `{:p}` writes nothing in Turkish, whatever the number
    assert_eq!(
        t!("{} candle{:p}", 1),
        format!("1 {}", tr("Candle").to_lowercase())
    );
    assert_eq!(
        t!("{} candle{:p}", 480),
        format!("480 {}", tr("Candle").to_lowercase())
    );
    let cleared = t!("{}: {} drawing{:p} cleared", "BTCUSDT", 3);
    assert!(cleared.starts_with("BTCUSDT: 3 "), "{cleared}");
    assert!(!cleared.contains("3s "), "{cleared}");
    // The translation reorders the arguments with explicit indices
    assert_eq!(
        t!(
            "Live: {} coin{:p} moving ≥ {:.1}%/min within the last {}s",
            7,
            1.5_f64,
            30
        ),
        "Canlı: son 30 sn içinde ≥ %1.5/dk hızla hareket eden 7 coin"
    );
}

#[test]
fn config_keeps_the_turkish_language() {
    turkish();
    let cfg = Config::from_app(&App::new());
    assert_eq!(cfg.lang, Lang::Tr);
    let text = toml::to_string(&cfg).expect("toml");
    assert!(text.contains("lang = \"tr\""), "{text}");
    let back = Config::parse(&text).expect("parse");
    assert_eq!(back.lang, Lang::Tr);
    let mut app = App::new();
    back.apply_to(&mut app);
    assert_eq!(lang(), Lang::Tr);
    // A config file written before `lang` existed: the default is English
    let legacy = text.replace("lang = \"tr\"\n", "");
    assert_eq!(Config::parse(&legacy).expect("parse").lang, Lang::En);
}

#[test]
fn turkish_price_based_charts_name_their_units() {
    use chartui::app::{ChartMode, fmt_price, fmt_vol};
    // The legend badge keeps the chart's name in both languages; the units and the raw candles
    // behind them are counted in Turkish
    for (state, mode, badge, unit) in [
        (State::Renko, ChartMode::Renko, " [Renko ", "brick"),
        (State::LineBreak, ChartMode::LineBreak, " [LB]", "column"),
        (State::Kagi, ChartMode::Kagi, " [Kagi ", "line"),
        (
            State::PointFigure,
            ChartMode::PointFigure,
            " [P&F ",
            "column",
        ),
        (
            State::RangeBars,
            ChartMode::RangeBars,
            &format!(" [{} ", tr("Range")),
            "bar",
        ),
        (
            State::VolumeBars,
            ChartMode::VolumeBars,
            &format!(" [{} ", tr("Volume")),
            "bar",
        ),
    ] {
        let app = build(state);
        let (buf, _) = render(&app, &Theme::truecolor(), 160, 44);
        assert!(contains(&buf, badge), "{state:?}");
        // The right side of the legend row is shown whole or left out: the count needs a row
        // wide enough for it
        let counted = format!(
            "{} birim · {} mum",
            app.shown().candles().len(),
            app.cur().candles.len()
        );
        let (wide, _) = render(&app, &Theme::truecolor(), 200, 44);
        assert!(contains(&wide, &counted), "{state:?}: {counted:?}");

        // No unit yet: the chart says in Turkish what it is waiting for
        let mut flat = build(State::NoUnits);
        flat.set_chart_mode(mode);
        let noun = tr(unit);
        let mut expected = chartui::i18n::format(&tr("No {} formed yet"), &[&noun]);
        if let Some(size) = flat.unit_size() {
            // A size in prices, or the volume target of a volume bar
            let (what, value) = match size {
                chartui::app::UnitSize::Price(v) => (tr("size {}"), fmt_price(v, 1)),
                chartui::app::UnitSize::Volume(v) => (tr("target {}"), fmt_vol(v)),
            };
            expected.push_str(" · ");
            expected.push_str(&chartui::i18n::format(&what, &[&value]));
        }
        for (w, h) in [(160u16, 44u16), (72, 20)] {
            let (buf, _) = render(&flat, &Theme::truecolor(), w, h);
            assert!(contains(&buf, &expected), "{mode:?} {w}x{h}: {expected:?}");
            assert!(!contains(&buf, "formed yet"), "{mode:?} {w}x{h}");
        }
    }
    // The message of the chart type key carries the size in Turkish too
    let mut app = base();
    let key = |c: char| {
        crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Char(c),
            crossterm::event::KeyModifiers::NONE,
        )
    };
    // Candles, Heikin-Ashi and the line come before Renko in the cycle
    for c in ['c', 'c', 'c'] {
        chartui::input::on_key(&mut app, key(c), 0);
    }
    assert_eq!(app.view.chart_mode, ChartMode::Renko);
    let size = fmt_price(app.price_unit_size().unwrap_or_default(), 1);
    let expected = chartui::i18n::format(
        tr("Chart type: {} \u{b7} size {}").as_str(),
        &[&same("Renko"), &size],
    );
    assert_eq!(app.active_toast().map(|t| t.msg.clone()), Some(expected));
}

#[test]
fn alert_window_is_turkish() {
    turkish();
    let mut app = base();
    for (kind, target) in [
        (chartui::app::AlertKind::Turn, 0.0),
        (chartui::app::AlertKind::EmaCross, 0.0),
        (chartui::app::AlertKind::VolSpike, 3.0),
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
    app.modal = chartui::app::Modal::Alert {
        input: String::new(),
        selected: 0,
    };
    let (buf, _) = render(&app, &Theme::truecolor(), 160, 44);
    let expected = [
        tr("Then: repeat \u{b7} a lifetime such as 30m, 2h, 3d"),
        tr("Enter: add \u{b7} d: delete \u{b7} Esc: close"),
        format!(
            "{} ({})",
            chartui::i18n::format(&tr("{} turned"), &[&same("Renko")]),
            tr("repeat")
        ),
        format!(
            "{} ({})",
            chartui::i18n::format(&tr("EMA{} cross"), &[&same("(1m)")]),
            tr("repeat")
        ),
    ];
    for text in &expected {
        assert!(contains(&buf, text), "missing: {text}");
    }
    assert!(
        !lines(&buf)
            .iter()
            .any(|l| l.contains("then:") || l.contains("turned (")),
        "no English hint is left on the Turkish screen"
    );
}
