//! Command palette (`:`).

use super::Effect;
use super::dialogs::announce_toggle;
use super::dialogs::open_date_range;
use super::dialogs::open_depth;
use super::dialogs::open_exchanges;
use super::dialogs::open_funding;
use super::dialogs::open_heatmap;
use super::dialogs::open_ind_settings;
use super::dialogs::open_paper;
use super::dialogs::open_portfolio;
use super::dialogs::open_radar;
use super::dialogs::open_scanner;
use super::forms::plain;
use super::parse_number;
use crossterm::event::{KeyCode, KeyEvent};

use crate::VERSION;
use crate::t;

use crate::app::{
    Alert, App, ChartMode, LayoutMode, Modal, Severity, SubPane, SymbolInfo, fmt_price,
    tf_by_label, unit_size_command,
};
use crate::i18n::Lang;

use crate::strategy::StrategyId;

use crate::theme::ThemeId;

pub(super) fn handle_command_key(app: &mut App, key: KeyEvent) -> Effect {
    let mut input = match &app.modal {
        Modal::Command { input } => input.clone(),
        _ => return Effect::None,
    };
    match key.code {
        KeyCode::Esc => {
            app.modal = Modal::None;
            return Effect::None;
        }
        KeyCode::Backspace => {
            if input.is_empty() {
                app.modal = Modal::None;
                return Effect::None;
            }
            input.pop();
        }
        KeyCode::Enter => {
            app.modal = Modal::None;
            return execute_command(app, &input);
        }
        KeyCode::Char(c) if !c.is_control() && input.len() < 64 && plain(key.modifiers) => {
            input.push(c);
        }
        _ => {}
    }
    app.modal = Modal::Command { input };
    Effect::None
}

/// Command palette executor (`:theme tokyo`, `:tf 1d`, `:add ETH`, `:export csv`, `:version`, …).
///
/// Command names and values are English whatever the interface language is; `:lang` switches the
/// language of the interface.
pub fn execute_command(app: &mut App, raw: &str) -> Effect {
    let parts: Vec<&str> = raw.split_whitespace().collect();
    let Some(&cmd) = parts.first() else {
        return Effect::None;
    };
    let arg = parts.get(1).copied().unwrap_or("");
    match cmd.to_lowercase().as_str() {
        "q" | "quit" | "exit" => return Effect::Quit,
        "help" => app.modal = Modal::Help,
        "scan" | "scanner" => open_scanner(app),
        "heatmap" => open_heatmap(app),
        "corr" | "correlation" => app.modal = Modal::Correlation,
        "arb" | "arbitrage" | "exchanges" => open_exchanges(app),
        "bt" | "backtest" => {
            let s = app.view.backtest_overlay.unwrap_or(StrategyId::EmaCross);
            app.modal = Modal::Backtest {
                strategy: s,
                matrix: false,
                sweep: false,
            };
        }
        "paper" | "journal" => {
            if app.view.replay.is_some() {
                app.toast(
                    Severity::Error,
                    t!("Paper trading and positions are off during a replay"),
                );
            } else {
                open_paper(app);
            }
        }
        "ind" | "indicators" | "settings" => open_ind_settings(app),
        "ws" | "workspace" => {
            let usage =
                t!("Usage: :ws 1..4 (load) · :ws save 1..4 (save) · :ws reset 1..4 (delete)");
            // All remaining tokens of the command: `:ws save 2` has three words
            let toks: Vec<&str> = parts[1..].to_vec();
            // The token at `idx`, when it is a workspace number in 1..=4
            let slot = |idx: usize| {
                toks.get(idx)
                    .and_then(|t| t.parse::<u8>().ok())
                    .filter(|n| (1..=4).contains(n))
            };
            match toks.as_slice() {
                // :ws 2 → load workspace 2 (the custom preset when there is one, else the built-in)
                [_] => match slot(0) {
                    Some(n) => {
                        let name = app.apply_workspace(n);
                        app.toast(Severity::Info, t!("Workspace {}", name));
                    }
                    None => app.toast(Severity::Error, usage),
                },
                // :ws save 2 → save the current view as workspace 2
                ["save", _] => match slot(1) {
                    Some(n) => {
                        let name = app.save_workspace(n);
                        app.toast(Severity::Info, t!("Saved: {}", name));
                    }
                    None => app.toast(Severity::Error, usage),
                },
                // :ws reset 2 → delete the custom preset; F2 loads the built-in workspace again
                ["reset", _] => match slot(1) {
                    Some(n) => {
                        app.custom_workspaces[(n - 1) as usize] = None;
                        app.config_dirty = true;
                        app.toast(
                            Severity::Info,
                            t!("F{}: custom preset deleted, built-in workspace restored", n),
                        );
                    }
                    None => app.toast(Severity::Error, usage),
                },
                _ => app.toast(Severity::Error, usage),
            }
        }
        "portfolio" | "port" => open_portfolio(app),
        "depth" => open_depth(app),
        "date" | "range" => open_date_range(app),
        "funding" => open_funding(app),
        "radar" => open_radar(app),
        "log" | "logarithmic" => app.toggle_log_scale(),
        "percent" | "pct" => app.toggle_percent_scale(),
        "ichi" | "ichimoku" => {
            app.view.show_ichimoku = !app.view.show_ichimoku;
            announce_toggle(
                app,
                app.view.show_ichimoku,
                t!("Ichimoku cloud on"),
                t!("Ichimoku off"),
            );
        }
        "structure" => {
            app.view.show_structure = !app.view.show_structure;
            announce_toggle(
                app,
                app.view.show_structure,
                t!("Market structure marks on"),
                t!("Market structure marks off"),
            );
        }
        "sessions" | "session" => {
            app.view.show_sessions = !app.view.show_sessions;
            announce_toggle(
                app,
                app.view.show_sessions,
                t!("Session lines on"),
                t!("Session lines off"),
            );
        }
        "liq" | "liquidation" => {
            app.view.show_liq = !app.view.show_liq;
            announce_toggle(
                app,
                app.view.show_liq,
                t!("Liquidation bands on"),
                t!("Liquidation bands off"),
            );
        }
        "st" | "supertrend" => {
            app.view.show_supertrend = !app.view.show_supertrend;
            announce_toggle(
                app,
                app.view.show_supertrend,
                t!("Supertrend + ATR on"),
                t!("Supertrend off"),
            );
        }
        "div" | "divergence" => {
            app.view.show_div = !app.view.show_div;
            announce_toggle(
                app,
                app.view.show_div,
                t!("RSI/CVD divergence marks on"),
                t!("Divergence marks off"),
            );
        }
        "add" => {
            if let Some(sym) = SymbolInfo::from_input(arg) {
                let p = sym.pair.clone();
                app.add_or_select_symbol(sym);
                app.toast(Severity::Info, t!("{} added", p));
            } else {
                app.toast(Severity::Error, t!("Usage: :add ETH"));
            }
        }
        "rm" | "remove" => {
            let idx = if arg.is_empty() {
                Some(app.symbol)
            } else {
                SymbolInfo::from_input(arg).and_then(|s| app.symbol_index(&s.pair))
            };
            if let Some(removed) = idx.and_then(|i| app.remove_symbol(i)) {
                app.toast(Severity::Info, t!("{} removed", removed));
            } else {
                app.toast(Severity::Error, t!("Could not remove symbol"));
            }
        }
        "tf" | "timeframe" => {
            if let Some(i) = tf_by_label(arg) {
                app.set_timeframe(i);
            } else {
                app.toast(
                    Severity::Error,
                    t!("Valid timeframes: 1w 1d 4h 1h 30m 15m 5m 1m 1s"),
                );
            }
        }
        "theme" => {
            if let Some(id) = ThemeId::parse(arg) {
                app.view.theme = id;
                app.config_dirty = true;
                app.toast(Severity::Info, t!("Theme: {}", id.name()));
            } else {
                app.toast(
                    Severity::Error,
                    t!("Themes: binance, catppuccin, tokyo, amber, mono, light"),
                );
            }
        }
        "layout" | "split" => {
            if let Some(l) = LayoutMode::parse(arg) {
                app.view.layout = l;
                app.config_dirty = true;
                app.toast(Severity::Info, t!("Layout: {}", l.label()));
            } else {
                app.toast(Severity::Error, t!("Layouts: 1, 2, 4, mtf"));
            }
        }
        "mode" => {
            if let Some(m) = ChartMode::parse(arg) {
                app.set_chart_mode(m);
                super::announce_chart_type(app);
            } else {
                app.toast(Severity::Error, t!("Modes: {}", ChartMode::values(", ")));
            }
        }
        "sub" => {
            if let Some(sp) = SubPane::parse(arg) {
                app.view.sub_pane = sp;
                app.config_dirty = true;
            } else {
                app.toast(Severity::Error, t!("Sub-panes: {}", SubPane::values(", ")));
            }
        }
        // `:alert 65000 2h repeat`: a condition, then options
        "alert" => {
            let text = parts[1..].join(" ");
            let pair = app.info().pair.clone();
            let added = Alert::parse(&text)
                .is_some_and(|(kind, val, options)| app.add_alert_with(&pair, kind, val, options));
            if added {
                app.toast(Severity::Info, t!("Alert added: {} ({})", pair, text));
            } else {
                app.toast(
                    Severity::Error,
                    t!("Usage: :alert 65000 | rsi>70 | 1.5% | vol>3 | emacross | turn [repeat] [2h]"),
                );
            }
        }
        "hline" | "sr" => {
            if let Some(p) = parse_number(arg) {
                let pair = app.info().pair.clone();
                app.toggle_hline(&pair, p, 0.0);
                app.toast(
                    Severity::Info,
                    t!("S/R line: {}", fmt_price(p, app.decimals())),
                );
            } else {
                app.toast(Severity::Error, t!("Usage: :hline 61000"));
            }
        }
        "clear" | "clear-drawings" => {
            let pair = app.info().pair.clone();
            let n = app.clear_drawings_for(&pair);
            app.toast(Severity::Info, t!("{}: {} drawing{:p} cleared", pair, n));
        }
        "export" => {
            if arg.eq_ignore_ascii_case("html") {
                return Effect::ExportHtml;
            }
            if arg.eq_ignore_ascii_case("png") {
                return Effect::ExportPng;
            }
            return Effect::ExportCsv;
        }
        // `:replay` cuts the chart at the candle at the left edge of the window, `:replay 100` a
        // hundred candles before the newest one; `:replay off` is back to live data
        "replay" => match arg {
            "" => app.start_replay(None),
            "off" => {
                if app.end_replay() {
                    app.toast(Severity::Info, t!("Replay off: live data"));
                }
            }
            other => match other.parse::<usize>() {
                Ok(n) => app.start_replay(Some(n)),
                Err(_) => app.toast(Severity::Error, t!("Usage: :replay [candles] | off")),
            },
        },
        "version" => {
            app.toast(Severity::Info, format!("chartui v{VERSION}"));
        }
        // Interface language; saved to the config. The toast appears in the new language.
        "lang" | "language" => match Lang::parse(arg) {
            Some(lang) => {
                crate::i18n::set_lang(lang);
                app.config_dirty = true;
                app.toast(Severity::Info, t!("Language: {}", lang.name()));
            }
            None => app.toast(Severity::Error, t!("Usage: :lang en | :lang tr")),
        },
        // `:renko 250`, `:kagi 2x`, `:rbars auto`, `:pf 5`, `:vbar 50000`: the unit size of a
        // price-based chart
        other => match unit_size_command(other) {
            Some(chart) => match app.set_unit_size(chart, arg) {
                Err(usage) => app.toast(Severity::Error, usage),
                Ok(()) => {
                    let _ = app
                        .unit_size_report()
                        .map(|text| app.toast(Severity::Info, text));
                }
            },
            None => app.toast(Severity::Error, t!("Unknown command: :{}", other)),
        },
    }
    Effect::None
}
