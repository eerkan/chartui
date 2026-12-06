//! Keyboard and mouse input: main view, zoom, drawings, scanner, portfolio, alerts, R:R
//! position, date range and command palette.

mod command;
mod dialogs;
mod forms;
mod mouse;
mod pickers;

pub use command::execute_command;
use command::handle_command_key;
use dialogs::announce_toggle;
use dialogs::open_alert_modal;
use dialogs::open_date_range;
use dialogs::open_depth;
use dialogs::open_exchanges;
use dialogs::open_funding;
use dialogs::open_heatmap;
use dialogs::open_ind_settings;
use dialogs::open_paper;
use dialogs::open_portfolio;
use dialogs::open_position_modal;
use dialogs::open_radar;
use dialogs::open_scanner;
use forms::handle_alert_key;
use forms::handle_date_range_key;
use forms::handle_ind_settings_key;
use forms::handle_paper_key;
use forms::handle_position_key;
use mouse::hovered_price_and_time;
pub use mouse::on_mouse;
use mouse::toggle_ruler;
use pickers::handle_backtest_key;
use pickers::handle_heatmap_key;
use pickers::handle_portfolio_key;
use pickers::handle_radar_key;
use pickers::handle_scanner_key;
use pickers::handle_search_key;

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::app::{
    App, Modal, PendingTrend, PriceChart, Severity, TrendLine, book_group_mult, fmt_price, now_ms,
};
use crate::t;

use crate::chart::ChartGeom;

use crate::strategy::StrategyId;

/// Reads the number in a form field: leading/trailing whitespace and thousands separators
/// (a comma as in `1,5`) are ignored.
fn parse_number(text: &str) -> Option<f64> {
    text.trim().replace(',', "").parse::<f64>().ok()
}

/// Effect the input produces outside the user interface
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// No side effect
    None,
    /// Quit the application
    Quit,
    /// Toggle mouse support
    Mouse(bool),
    /// Export the visible candles as CSV
    ExportCsv,
    /// Export the screen as HTML
    ExportHtml,
    /// Export the screen as a PNG image
    ExportPng,
    /// Export the paper trading ledger as CSV
    ExportPaperCsv,
}

/// Announces the chart type in a message; the unit of a price-based chart comes with its size.
pub(crate) fn announce_chart_type(app: &mut App) {
    let label = app.view.chart_mode.label();
    let sized_in_volume = self::chart_sized_in_volume(app);
    let text = match (sized_in_volume, app.unit_size()) {
        (true, Some(size)) => t!(
            "Chart type: {} · target {}",
            label,
            size.text(app.decimals())
        ),
        (_, Some(size)) => t!("Chart type: {} · size {}", label, size.text(app.decimals())),
        _ => t!("Chart type: {}", label),
    };
    app.toast(Severity::Info, text);
}

/// Whether the selected chart is sized in volume (volume bars).
fn chart_sized_in_volume(app: &App) -> bool {
    app.view
        .chart_mode
        .price_chart()
        .is_some_and(PriceChart::sized_in_volume)
}

/// Handles the key event; used when the chart geometry is unknown (keys that depend on the
/// drawing stay disabled).
pub fn on_key(app: &mut App, key: KeyEvent, plot_w: u16) -> Effect {
    on_key_with_geom(app, key, plot_w, None)
}

/// Handles the key event and returns the work to be done outside the UI. `geom` is the chart
/// geometry of the last draw.
pub fn on_key_with_geom(
    app: &mut App,
    key: KeyEvent,
    plot_w: u16,
    geom: Option<ChartGeom>,
) -> Effect {
    if plot_w > 0 {
        app.sync_visible(plot_w);
    }
    if key.kind != KeyEventKind::Press {
        return Effect::None;
    }
    // Any key ends the price axis drag
    app.view.price_drag = None;
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    if ctrl && key.code == KeyCode::Char('c') {
        return Effect::Quit;
    }

    match &app.modal {
        Modal::Help => {
            app.modal = Modal::None;
            return Effect::None;
        }
        Modal::Search { .. } => {
            handle_search_key(app, key);
            return Effect::None;
        }
        Modal::Alert { .. } => {
            handle_alert_key(app, key);
            return Effect::None;
        }
        Modal::Position { .. } => {
            handle_position_key(app, key);
            return Effect::None;
        }
        Modal::Scanner { .. } => {
            handle_scanner_key(app, key);
            return Effect::None;
        }
        Modal::Portfolio { .. } => {
            handle_portfolio_key(app, key);
            return Effect::None;
        }
        Modal::Command { .. } => {
            return handle_command_key(app, key);
        }
        Modal::Backtest { .. } => {
            handle_backtest_key(app, key);
            return Effect::None;
        }
        Modal::Heatmap { .. } => {
            handle_heatmap_key(app, key);
            return Effect::None;
        }
        Modal::Correlation => {
            if matches!(key.code, KeyCode::Esc | KeyCode::Char('q' | 'K')) {
                app.modal = Modal::None;
            }
            return Effect::None;
        }
        Modal::Exchanges => {
            match key.code {
                KeyCode::Esc | KeyCode::Char('q' | 'X') => app.modal = Modal::None,
                KeyCode::Char('r') => {
                    app.exchanges_requested = true;
                    app.toast(Severity::Info, t!("Refreshing Bybit / OKX data…"));
                }
                _ => {}
            }
            return Effect::None;
        }
        Modal::DepthChart => {
            match key.code {
                KeyCode::Esc | KeyCode::Char('q' | 'E') => app.modal = Modal::None,
                KeyCode::Char('r') => app.depth_requested = true,
                _ => {}
            }
            return Effect::None;
        }
        Modal::FundingHist => {
            match key.code {
                KeyCode::Esc | KeyCode::Char('q' | 'N') => app.modal = Modal::None,
                KeyCode::Char('r') => {
                    app.extra_meta_requested = true;
                    app.scanner_requested = true;
                    app.toast(
                        Severity::Info,
                        t!("Refreshing funding history and market breadth…"),
                    );
                }
                _ => {}
            }
            return Effect::None;
        }
        Modal::Radar { .. } => {
            handle_radar_key(app, key);
            return Effect::None;
        }
        Modal::Paper { .. } => {
            return handle_paper_key(app, key);
        }
        Modal::IndSettings { .. } => {
            handle_ind_settings_key(app, key);
            return Effect::None;
        }
        Modal::DateRange { .. } => {
            handle_date_range_key(app, key);
            return Effect::None;
        }
        Modal::None => {}
    }

    if ctrl {
        match key.code {
            KeyCode::Char('s') => return Effect::ExportCsv,
            KeyCode::Char('d') => {
                let pair = app.info().pair.clone();
                let n = app.clear_drawings_for(&pair);
                app.toast(Severity::Info, t!("{}: {} drawing{:p} cleared", pair, n));
                return Effect::None;
            }
            _ => {}
        }
    }

    let shift = key.modifiers.contains(KeyModifiers::SHIFT);
    let pan_step = |app: &App| (app.view.visible as i64 / 10).max(1);
    // In a replay the arrows step one candle, the space bar plays and Esc leaves the replay
    let replaying = app.view.replay.is_some();
    // Paper trading and tracked positions trade at the live price, which a replay does not show
    let trading = |app: &mut App, open: fn(&mut App)| {
        if app.view.replay.is_some() {
            app.toast(
                Severity::Error,
                t!("Paper trading and positions are off during a replay"),
            );
        } else {
            open(app);
        }
    };
    match key.code {
        KeyCode::Esc => {
            if app.pending_trend.take().is_some() {
                app.toast(Severity::Info, t!("Trend line cancelled"));
                return Effect::None;
            }
            if app.view.ruler.take().is_some() {
                return Effect::None;
            }
            if app.end_replay() {
                app.toast(Severity::Info, t!("Replay off: live data"));
                return Effect::None;
            }
            return Effect::Quit;
        }
        KeyCode::Char('q') => return Effect::Quit,
        KeyCode::Char('?') => app.modal = Modal::Help,
        KeyCode::Char('/') => {
            app.modal = Modal::Search {
                query: String::new(),
                cursor: 0,
            }
        }
        KeyCode::Char(':') => {
            app.modal = Modal::Command {
                input: String::new(),
            }
        }
        KeyCode::Char('S') => open_scanner(app),
        KeyCode::Char('H') => open_heatmap(app),
        KeyCode::Char('K') => app.modal = Modal::Correlation,
        KeyCode::Char('X') => open_exchanges(app),
        KeyCode::Char('B') => {
            let s = app.view.backtest_overlay.unwrap_or(StrategyId::EmaCross);
            app.modal = Modal::Backtest {
                strategy: s,
                matrix: false,
                sweep: false,
            };
        }
        KeyCode::Char('J') => trading(app, open_paper),
        KeyCode::Char('I') => open_ind_settings(app),
        KeyCode::Char('E') => open_depth(app),
        KeyCode::Char('N') => open_funding(app),
        KeyCode::Char('R') => open_radar(app),
        KeyCode::Char('O') => open_portfolio(app),
        KeyCode::Char('C') => {
            app.view.show_ichimoku = !app.view.show_ichimoku;
            announce_toggle(
                app,
                app.view.show_ichimoku,
                t!("Ichimoku cloud on"),
                t!("Ichimoku off"),
            );
        }
        KeyCode::Char('Y') => {
            app.view.show_structure = !app.view.show_structure;
            announce_toggle(
                app,
                app.view.show_structure,
                t!("Market structure (BOS/CHoCH) and candle patterns on"),
                t!("Market structure marks off"),
            );
        }
        KeyCode::Char('Z') => {
            app.view.show_sessions = !app.view.show_sessions;
            if app.view.show_sessions && app.timeframe < 2 {
                // 0=1w 1=1d 2=4h: session lines are drawn only on 4h and below
                app.toast(
                    Severity::Info,
                    t!("Session lines show on 4h and lower; not drawn on the current timeframe"),
                );
            } else {
                announce_toggle(
                    app,
                    app.view.show_sessions,
                    t!("Asia / London / New York sessions on"),
                    t!("Session lines off"),
                );
            }
            app.config_dirty = true;
        }
        KeyCode::Char('n') => {
            app.view.show_liq = !app.view.show_liq;
            announce_toggle(
                app,
                app.view.show_liq,
                t!("Estimated liquidation bands on"),
                t!("Liquidation bands off"),
            );
        }
        KeyCode::Char('U') => {
            app.view.show_supertrend = !app.view.show_supertrend;
            app.config_dirty = true;
            app.toast(
                Severity::Info,
                if app.view.show_supertrend {
                    t!("Supertrend + ATR on")
                } else {
                    t!("Supertrend off")
                },
            );
        }
        KeyCode::Char('M') => {
            app.view.show_div = !app.view.show_div;
            app.config_dirty = true;
            app.toast(
                Severity::Info,
                if app.view.show_div {
                    t!("RSI/CVD divergence marks on")
                } else {
                    t!("Divergence marks off")
                },
            );
        }
        KeyCode::Char(',') => {
            app.view.book_group = app.view.book_group.saturating_sub(1);
            app.config_dirty = true;
            app.toast(
                Severity::Info,
                t!("Order book step: ×{}", book_group_mult(app.view.book_group)),
            );
        }
        KeyCode::Char('.') => {
            app.view.book_group = (app.view.book_group + 1).min(4);
            app.config_dirty = true;
            app.toast(
                Severity::Info,
                t!("Order book step: ×{}", book_group_mult(app.view.book_group)),
            );
        }
        KeyCode::F(n @ 1..=4) => {
            let name = app.apply_workspace(n);
            app.toast(Severity::Info, t!("Workspace {}", name));
        }
        KeyCode::Char('x') => {
            if let Some(removed) = app.remove_symbol(app.symbol) {
                app.toast(Severity::Info, t!("{} removed from watchlist", removed));
            } else {
                app.toast(
                    Severity::Info,
                    t!("At least one symbol must stay in the list"),
                );
            }
        }
        // Shift+↑/↓: price scale (positive step zooms out; plain ↑/↓ changes symbol).
        // Shift+←/→: timeframe (plain arrows pan)
        KeyCode::Up if shift => zoom_price_key(app, geom, -1),
        KeyCode::Down if shift => zoom_price_key(app, geom, 1),
        KeyCode::Up | KeyCode::Char('k') => app.cycle_symbol(-1),
        KeyCode::Down | KeyCode::Char('j') | KeyCode::Tab | KeyCode::BackTab => app.cycle_symbol(1),
        KeyCode::Left if shift => app.cycle_timeframe(-1),
        KeyCode::Right if shift => app.cycle_timeframe(1),
        KeyCode::Char('}') if replaying => app.replay_speed(true),
        KeyCode::Char('{') if replaying => app.replay_speed(false),
        KeyCode::PageUp => pan_price_key(app, geom, 1.0 / 3.0),
        KeyCode::PageDown => pan_price_key(app, geom, -1.0 / 3.0),
        KeyCode::Char('z') => {
            app.fit_price();
            app.toast(Severity::Info, t!("Price scale: fitted to visible candles"));
        }
        KeyCode::Left => {
            if replaying {
                app.replay_step(false);
            } else {
                app.pan(-pan_step(app));
            }
        }
        KeyCode::Right => {
            if replaying {
                app.replay_step(true);
            } else {
                app.pan(pan_step(app));
            }
        }
        KeyCode::Char('h') => app.cycle_timeframe(-1),
        KeyCode::Char('l') => app.cycle_timeframe(1),
        KeyCode::Char(c @ '1'..='9') => app.set_timeframe(c as usize - '1' as usize),
        // `zoom` zooms out with a positive step; keys use the conventional direction: `+` zooms in
        KeyCode::Char('+' | '=') => app.zoom(-1, plot_w),
        KeyCode::Char('-' | '_') => app.zoom(1, plot_w),
        KeyCode::Char('[') => app.pan(-pan_step(app)),
        KeyCode::Char(']') => app.pan(pan_step(app)),
        KeyCode::Home | KeyCode::Char('g') => app.to_oldest(),
        KeyCode::End | KeyCode::Char('G') => {
            if app.end_replay() {
                app.toast(Severity::Info, t!("Replay off: live data"));
            }
            app.to_live();
        }
        KeyCode::Char(' ') => {
            if replaying {
                app.replay_play(now_ms());
            } else {
                app.toggle_follow();
            }
        }
        KeyCode::Char('v') => {
            app.view.show_volume = !app.view.show_volume;
            app.config_dirty = true;
        }
        KeyCode::Char('V') => {
            app.view.show_vpvr = !app.view.show_vpvr;
            app.config_dirty = true;
            app.toast(
                Severity::Info,
                if app.view.show_vpvr {
                    t!("Volume Profile (VPVR + POC) on")
                } else {
                    t!("VPVR off")
                },
            );
        }
        KeyCode::Char('F') => {
            app.view.show_fib = !app.view.show_fib;
            app.config_dirty = true;
            app.toast(
                Severity::Info,
                if app.view.show_fib {
                    t!("Auto Fibonacci on")
                } else {
                    t!("Fibonacci off")
                },
            );
        }
        KeyCode::Char('D') => {
            if let Some((_, price)) = hovered_price_and_time(app, geom) {
                let tol = geom.map_or(price * 0.002, |g| (g.hi - g.lo) / (g.price_h.max(1) as f64));
                let pair = app.info().pair.clone();
                let dec = app.decimals();
                let added = app.toggle_hline(&pair, price, tol);
                app.toast(
                    Severity::Info,
                    if added {
                        t!("Support/Resistance added: {}", fmt_price(price, dec))
                    } else {
                        t!("Nearby S/R line removed").to_string()
                    },
                );
            }
        }
        KeyCode::Char('T') => {
            if let Some((ts, price)) = hovered_price_and_time(app, geom) {
                match app.pending_trend.take() {
                    None => {
                        app.pending_trend = Some(PendingTrend { t1: ts, p1: price });
                        app.toast(
                            Severity::Info,
                            t!("Trend line: go to the 2nd point and press T again (Esc cancels)"),
                        );
                    }
                    Some(pt) => {
                        let pair = app.info().pair.clone();
                        app.add_trendline(TrendLine {
                            symbol: pair,
                            tf: app.timeframe,
                            t1: pt.t1,
                            p1: pt.p1,
                            t2: ts,
                            p2: price,
                        });
                        app.toast(Severity::Info, t!("Trend line added (Ctrl+D to delete)"));
                    }
                }
            }
        }
        KeyCode::Char('a') => {
            app.view.show_ma = !app.view.show_ma;
            app.config_dirty = true;
        }
        KeyCode::Char('e') => {
            app.view.show_ema = !app.view.show_ema;
            app.config_dirty = true;
            app.toast(
                Severity::Info,
                if app.view.show_ema {
                    t!("EMA on")
                } else {
                    t!("EMA off")
                },
            );
        }
        KeyCode::Char('b') => {
            app.view.show_bb = !app.view.show_bb;
            app.config_dirty = true;
            app.toast(
                Severity::Info,
                if app.view.show_bb {
                    t!("Bollinger Bands on")
                } else {
                    t!("Bollinger off")
                },
            );
        }
        KeyCode::Char('u') => {
            app.view.show_vwap = !app.view.show_vwap;
            app.config_dirty = true;
            app.toast(
                Severity::Info,
                if app.view.show_vwap {
                    t!("VWAP on")
                } else {
                    t!("VWAP off")
                },
            );
        }
        KeyCode::Char('i') => {
            app.view.sub_pane = app.view.sub_pane.next();
            app.config_dirty = true;
            app.toast(
                Severity::Info,
                t!("Sub-pane: {}", app.view.sub_pane.label()),
            );
        }
        KeyCode::Char('c') => {
            app.set_chart_mode(app.view.chart_mode.next());
            announce_chart_type(app);
        }
        KeyCode::Char('L') => app.toggle_log_scale(),
        KeyCode::Char('%') => app.toggle_percent_scale(),
        KeyCode::Char('w') => {
            app.view.layout = app.view.layout.next();
            app.config_dirty = true;
            app.toast(Severity::Info, t!("Layout: {}", app.view.layout.label()));
        }
        KeyCode::Char('t') => {
            app.view.theme = app.view.theme.next();
            app.config_dirty = true;
            app.toast(Severity::Info, t!("Theme: {}", app.view.theme.name()));
        }
        KeyCode::Char('m') => toggle_ruler(app, geom),
        KeyCode::Char('d') => open_date_range(app),
        KeyCode::Char('A') => open_alert_modal(app, geom),
        KeyCode::Char('P') => trading(app, open_position_modal),
        KeyCode::Char('p') => {
            let on = app.view.panel.unwrap_or(true);
            app.view.panel = Some(!on);
            app.config_dirty = true;
        }
        KeyCode::Char('f') => {
            app.view.mouse = !app.view.mouse;
            if !app.view.mouse {
                app.view.hover = None;
                app.view.drag = None;
                app.view.price_drag = None;
            }
            return Effect::Mouse(app.view.mouse);
        }
        KeyCode::Char('r') => app.reload(),
        _ => return Effect::None,
    }
    Effect::None
}

/// Price zoom from the keyboard. The anchor is the price under the cursor if the cursor is in
/// the price section, otherwise the middle of the visible range; the user is told if the scale
/// returned to auto.
fn zoom_price_key(app: &mut App, geom: Option<ChartGeom>, steps: i32) {
    let Some(g) = geom else {
        return;
    };
    let anchor = app
        .view
        .hover
        .filter(|&(_, hy)| hy >= g.plot.y && hy < g.plot.y + g.price_h)
        .map(|(_, hy)| g.price_at((hy - g.plot.y) as i64 * 2));
    let was_manual = app.view.price_view.is_some();
    app.zoom_price(steps, anchor, g.start, g.n);
    if was_manual && app.view.price_view.is_none() {
        app.toast(Severity::Info, t!("Price scale back to auto"));
    }
}

/// Price pan from the keyboard: `fraction` of the visible range (positive = up).
fn pan_price_key(app: &mut App, geom: Option<ChartGeom>, fraction: f64) {
    if let Some(g) = geom {
        app.pan_price(fraction, g.start, g.n);
    }
}
