//! Windows built around text/number forms: alert, position, paper trading, and indicator
//! settings.

use super::Effect;
use super::parse_number;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::app::{
    Alert, App, IndicatorConfig, Modal, Position as TradePos, RangePlan, Severity, Side, fmt_date,
    fmt_datetime, fmt_plan, now_ms, resolve_range, year_start_ms,
};
use crate::t;

use crate::paper::{PaperOrder, REASON_MANUAL};

/// Modifiers ignored when typing characters into form fields: characters pressed with
/// Ctrl/Alt/Super never enter the text (e.g. Ctrl+A does not type an "a").
const SHORTCUT_MODIFIERS: KeyModifiers = KeyModifiers::CONTROL
    .union(KeyModifiers::ALT)
    .union(KeyModifiers::SUPER);

/// Was the key pressed without a shortcut modifier (Ctrl/Alt)?
pub(super) const fn plain(mods: KeyModifiers) -> bool {
    !mods.intersects(SHORTCUT_MODIFIERS)
}

pub(super) fn handle_alert_key(app: &mut App, key: KeyEvent) {
    let (mut input, mut selected) = match &app.modal {
        Modal::Alert { input, selected } => (input.clone(), *selected),
        _ => return,
    };
    let pair = app.info().pair.clone();
    let list_len = app.alerts_for(&pair).len();
    match key.code {
        KeyCode::Esc => {
            app.modal = Modal::None;
            return;
        }
        KeyCode::Up => selected = selected.saturating_sub(1),
        KeyCode::Down if list_len > 0 => selected = (selected + 1).min(list_len - 1),
        // `d` deletes the selected alert while nothing is typed; in a condition it is a letter
        // (the lifetime `3d`)
        KeyCode::Char('d') if !plain(key.modifiers) => {}
        KeyCode::Char('d') if !input.is_empty() => input.push('d'),
        KeyCode::Char('d') | KeyCode::Delete => {
            let alerts: Vec<usize> = app
                .alerts_for(&pair)
                .into_iter()
                .map(|(idx, _)| idx)
                .collect();
            if let Some(&real_idx) = alerts.get(selected) {
                app.remove_alert(real_idx);
                selected = selected.saturating_sub(1);
                app.toast(Severity::Info, t!("Alert deleted"));
            }
        }
        KeyCode::Backspace => {
            input.pop();
        }
        KeyCode::Enter => {
            if let Some((kind, val, options)) = Alert::parse(&input)
                && app.add_alert_with(&pair, kind, val, options)
            {
                app.toast(Severity::Info, t!("Alert added: {} ({})", pair, input));
                app.modal = Modal::None;
                return;
            }
            app.toast(
                Severity::Error,
                t!("Invalid alert (e.g. 62000, rsi>70, 1.5%, vol>3, turn)"),
            );
        }
        KeyCode::Char(c)
            if (c.is_ascii_alphanumeric() || matches!(c, '.' | '>' | '<' | '=' | '%' | ' '))
                && input.len() < 30
                && plain(key.modifiers) =>
        {
            input.push(c);
        }
        _ => {}
    }
    app.modal = Modal::Alert { input, selected };
}

pub(super) fn handle_position_key(app: &mut App, key: KeyEvent) {
    let (mut side, mut fields, mut active) = match &app.modal {
        Modal::Position {
            side,
            fields,
            active,
        } => (*side, fields.clone(), *active),
        _ => return,
    };
    let pair = app.info().pair.clone();
    match key.code {
        KeyCode::Esc => {
            app.modal = Modal::None;
            return;
        }
        KeyCode::Char(' ') | KeyCode::Left | KeyCode::Right => side = side.toggle(),
        KeyCode::Tab | KeyCode::Down => active = (active + 1) % fields.len(),
        KeyCode::BackTab | KeyCode::Up => active = (active + fields.len() - 1) % fields.len(),
        KeyCode::Char('a') => {
            let parse = |idx: usize| parse_number(&fields[idx]);
            if let (Some(e), Some(sl), Some(risk)) = (parse(0), parse(4), parse(5))
                && let Some(rec) = TradePos::recommended_qty(e, sl, risk)
            {
                fields[1] = format!("{rec:.4}");
            }
        }
        KeyCode::Char('s') => {
            // Fill in an automatic SL placed 1.5× ATR away
            if let (Some(entry), Some(atr_v)) = (parse_number(&fields[0]), app.current_atr()) {
                let sl = match side {
                    Side::Long => (entry - atr_v * 1.5).max(0.0),
                    Side::Short => entry + atr_v * 1.5,
                };
                fields[4] = format!("{:.*}", app.decimals(), sl);
            }
        }
        KeyCode::Char('d') | KeyCode::Delete => {
            if app.remove_position(&pair) {
                app.toast(Severity::Info, t!("{} position deleted", pair));
            }
            app.modal = Modal::None;
            return;
        }
        KeyCode::Backspace => {
            fields[active].pop();
        }
        KeyCode::Enter => {
            let entry = parse_number(&fields[0]).filter(|v| *v > 0.0);
            let qty = parse_number(&fields[1]).filter(|v| *v > 0.0);
            let lev = parse_number(&fields[2])
                .filter(|v| *v >= 1.0)
                .unwrap_or(1.0);
            let tp = parse_number(&fields[3]).filter(|v| *v > 0.0);
            let sl = parse_number(&fields[4]).filter(|v| *v > 0.0);
            if let (Some(entry), Some(qty)) = (entry, qty) {
                app.set_position(TradePos {
                    symbol: pair.clone(),
                    side,
                    entry,
                    qty,
                    leverage: lev,
                    tp,
                    sl,
                });
                app.toast(
                    Severity::Info,
                    t!("Position saved: {} {} {:.0}x", pair, side.label(), lev),
                );
                app.modal = Modal::None;
                return;
            }
            app.toast(Severity::Error, t!("Enter a valid entry price and size"));
        }
        KeyCode::Char(c)
            if (c.is_ascii_digit() || c == '.')
                && fields[active].len() < 18
                && plain(key.modifiers) =>
        {
            fields[active].push(c);
        }
        _ => {}
    }
    app.modal = Modal::Position {
        side,
        fields,
        active,
    };
}

pub(super) fn handle_paper_key(app: &mut App, key: KeyEvent) -> Effect {
    let (mut tab, mut side, mut fields, mut active, mut cursor) = match &app.modal {
        Modal::Paper {
            tab,
            side,
            fields,
            active,
            cursor,
        } => (*tab, *side, fields.clone(), *active, *cursor),
        _ => return Effect::None,
    };
    let mut export = false;
    match key.code {
        KeyCode::Esc => {
            app.modal = Modal::None;
            return Effect::None;
        }
        KeyCode::Char('1') if tab == 1 => tab = 0,
        KeyCode::Char('2') if tab == 0 && fields[active].is_empty() => tab = 1,
        KeyCode::Left | KeyCode::Right => {
            if tab == 0 && active == 0 && fields[0].is_empty() {
                side = side.toggle();
            } else {
                tab = 1 - tab;
            }
        }
        KeyCode::Char('R') => {
            app.paper.reset();
            app.paper_dirty = true;
            app.toast(Severity::Info, t!("Paper account reset to $10,000"));
        }
        _ if tab == 0 => match key.code {
            KeyCode::Char(' ') => side = side.toggle(),
            KeyCode::Tab | KeyCode::Down => active = (active + 1) % fields.len(),
            KeyCode::BackTab | KeyCode::Up => active = (active + fields.len() - 1) % fields.len(),
            KeyCode::Char('c') => {
                if cursor < app.paper.positions.len() {
                    let sym = app.paper.positions[cursor].symbol.clone();
                    let mark = app
                        .symbol_index(&sym)
                        .and_then(|i| app.tickers[i].ready().then_some(app.tickers[i].price))
                        .unwrap_or(app.paper.positions[cursor].entry);
                    if let Some(j) = app.paper.close_position(cursor, mark, REASON_MANUAL) {
                        app.paper_dirty = true;
                        let sg = if j.pnl >= 0.0 { "+" } else { "-" };
                        app.toast(
                            Severity::Info,
                            t!(
                                "Paper position closed: {} {}${:.2}",
                                j.symbol,
                                sg,
                                j.pnl.abs()
                            ),
                        );
                        cursor = cursor.saturating_sub(1);
                    }
                }
            }
            KeyCode::Char('s') => fill_atr_targets(app, &mut fields, side),
            KeyCode::Char('e') => export = true,
            KeyCode::Backspace => {
                fields[active].pop();
            }
            KeyCode::Enter => {
                let limit_px = parse_number(&fields[0]).filter(|v| *v > 0.0);
                let qty = parse_number(&fields[1]).filter(|v| *v > 0.0);
                let lev = parse_number(&fields[2])
                    .filter(|v| *v >= 1.0)
                    .unwrap_or(10.0);
                let tp = parse_number(&fields[3]).filter(|v| *v > 0.0);
                let sl = parse_number(&fields[4]).filter(|v| *v > 0.0);
                let pair = app.info().pair.clone();
                if let Some(qty) = qty {
                    if let Some(lp) = limit_px {
                        match app.paper.place_limit(PaperOrder {
                            symbol: pair.clone(),
                            side,
                            limit_price: lp,
                            qty,
                            leverage: lev,
                            tp,
                            sl,
                            created_at: now_ms(),
                        }) {
                            Ok(()) => {
                                app.paper_dirty = true;
                                app.toast(
                                    Severity::Info,
                                    t!(
                                        "Paper limit order added: {} {} @ {}",
                                        pair,
                                        side.label(),
                                        lp
                                    ),
                                );
                            }
                            Err(e) => app.toast(Severity::Error, e),
                        }
                    } else if app.ticker().ready() {
                        let entry = app.ticker().price;
                        match app.paper.open_market(TradePos {
                            symbol: pair.clone(),
                            side,
                            entry,
                            qty,
                            leverage: lev,
                            tp,
                            sl,
                        }) {
                            Ok(()) => {
                                app.paper_dirty = true;
                                app.toast(
                                    Severity::Info,
                                    t!(
                                        "Paper position opened: {} {} {:.0}x",
                                        pair,
                                        side.label(),
                                        lev
                                    ),
                                );
                            }
                            Err(e) => app.toast(Severity::Error, e),
                        }
                    } else {
                        app.toast(Severity::Error, t!("Live price not ready yet"));
                    }
                } else {
                    app.toast(Severity::Error, t!("Enter a valid size"));
                }
            }
            KeyCode::Char(c)
                if (c.is_ascii_digit() || c == '.')
                    && fields[active].len() < 16
                    && plain(key.modifiers) =>
            {
                fields[active].push(c);
            }
            _ => {}
        },
        _ => {}
    }
    app.modal = Modal::Paper {
        tab,
        side,
        fields,
        active,
        cursor,
    };
    if export {
        Effect::ExportPaperCsv
    } else {
        Effect::None
    }
}

/// Writes `1.5× ATR` stop-loss and `3× ATR` take-profit targets into the paper order form.
/// Uses the limit price as the entry, or the current market price if it is empty.
fn fill_atr_targets(app: &mut App, fields: &mut [String; 5], side: Side) {
    let parse = |s: &str| {
        s.trim()
            .replace(',', "")
            .parse::<f64>()
            .ok()
            .filter(|v| *v > 0.0)
    };
    let Some(entry) =
        parse(&fields[0]).or_else(|| app.ticker().ready().then_some(app.ticker().price))
    else {
        app.toast(
            Severity::Error,
            t!("ATR targets need a valid price or live data"),
        );
        return;
    };
    let Some(atr) = app.current_atr().filter(|a| a.is_finite() && *a > 0.0) else {
        app.toast(
            Severity::Error,
            t!("Could not compute ATR (not enough candles)"),
        );
        return;
    };
    let dec = app.decimals();
    let (tp, sl) = match side {
        Side::Long => (entry + 3.0 * atr, (entry - 1.5 * atr).max(0.0)),
        Side::Short => ((entry - 3.0 * atr).max(0.0), entry + 1.5 * atr),
    };
    fields[3] = format!("{tp:.dec$}");
    fields[4] = format!("{sl:.dec$}");
    app.toast(
        Severity::Info,
        t!("ATR targets: TP {} · SL {}", fields[3], fields[4]),
    );
}

pub(super) fn handle_ind_settings_key(app: &mut App, key: KeyEvent) {
    let (mut fields, mut active) = match &app.modal {
        Modal::IndSettings { fields, active } => (fields.clone(), *active),
        _ => return,
    };
    match key.code {
        KeyCode::Esc => {
            app.modal = Modal::None;
            return;
        }
        KeyCode::Tab | KeyCode::Down => active = (active + 1) % fields.len(),
        KeyCode::BackTab | KeyCode::Up => active = (active + fields.len() - 1) % fields.len(),
        KeyCode::Char('d') => {
            app.indicators = IndicatorConfig::default();
            app.config_dirty = true;
            app.toast(Severity::Info, t!("Indicator periods reset to defaults"));
            app.modal = Modal::None;
            return;
        }
        KeyCode::Backspace => {
            fields[active].pop();
        }
        KeyCode::Enter => {
            let mut cfg = app.indicators;
            let u = |i: usize, def: usize| fields[i].trim().parse().unwrap_or(def);
            let f = |i: usize, def: f64| fields[i].trim().parse().unwrap_or(def);
            cfg.ma = [u(0, cfg.ma[0]), u(1, cfg.ma[1]), u(2, cfg.ma[2])];
            cfg.ema = [u(3, cfg.ema[0]), u(4, cfg.ema[1]), u(5, cfg.ema[2])];
            cfg.bb_period = u(6, cfg.bb_period);
            cfg.bb_mult = f(7, cfg.bb_mult);
            cfg.rsi_period = u(8, cfg.rsi_period);
            cfg.supertrend_period = u(9, cfg.supertrend_period);
            cfg.supertrend_mult = f(10, cfg.supertrend_mult);
            app.indicators = cfg.sanitized();
            app.config_dirty = true;
            app.toast(Severity::Info, t!("Indicator settings saved"));
            app.modal = Modal::None;
            return;
        }
        KeyCode::Char(c)
            if (c.is_ascii_digit() || c == '.')
                && fields[active].len() < 8
                && plain(key.modifiers) =>
        {
            fields[active].push(c);
        }
        _ => {}
    }
    app.modal = Modal::IndSettings { fields, active };
}

/// Date range window: two text fields (start, end), preset shortcuts, and live preview.
pub(super) fn handle_date_range_key(app: &mut App, key: KeyEvent) {
    let Modal::DateRange { fields, tab, error } = &app.modal else {
        return;
    };
    let (mut fields, mut tab, mut error) = (fields.clone(), *tab, error.clone());
    let field = usize::from(tab == 1);
    // Editing a field clears an error raised by Enter
    let mut edited = false;
    match key.code {
        KeyCode::Esc => {
            app.modal = Modal::None;
            return;
        }
        KeyCode::Tab | KeyCode::BackTab | KeyCode::Up | KeyCode::Down => tab ^= 1,
        KeyCode::Backspace => {
            fields[field].pop();
            edited = true;
        }
        KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            fields[field].clear();
            edited = true;
        }
        // Presets `d`/`w`/`m`/`y` (day, week, month, year): no conflict, letters are never typed
        // into the date fields
        KeyCode::Char(c @ ('d' | 'w' | 'm' | 'y')) if plain(key.modifiers) => {
            const DAY_MS: i64 = 86_400_000;
            let now = now_ms();
            let start = match c {
                'd' => now - DAY_MS,
                'w' => now - 7 * DAY_MS,
                'm' => now - 30 * DAY_MS,
                _ => year_start_ms(now),
            };
            fields = [fmt_datetime(start), fmt_datetime(now)];
            edited = true;
        }
        KeyCode::Enter => {
            match resolve_range(&fields[0], &fields[1], now_ms())
                .and_then(|(a, b)| app.go_to_range(a, b).map(|plan| (a, b, plan)))
            {
                Ok((a, b, plan)) => {
                    announce_range(app, a, b, plan);
                    app.modal = Modal::None;
                    return;
                }
                Err(msg) => error = Some(msg),
            }
        }
        KeyCode::Char(c)
            if plain(key.modifiers)
                && fields[field].chars().count() < 16
                && (c.is_ascii_digit() || matches!(c, '-' | '.' | ':' | '/' | ' ')) =>
        {
            fields[field].push(c);
            edited = true;
        }
        _ => {}
    }
    if edited {
        error = None;
    }
    app.modal = Modal::DateRange { fields, tab, error };
}

/// Announces the jump to a range; explicitly mentions it when the timeframe changes.
fn announce_range(app: &mut App, start_ms: i64, end_ms: i64, plan: RangePlan) {
    let span = format!("{} → {}", fmt_date(start_ms), fmt_date(end_ms));
    if plan.switched {
        app.toast(
            Severity::Info,
            t!(
                "{}: loading {} candle{:p} · Space: live",
                span,
                fmt_plan(start_ms, end_ms, plan)
            ),
        );
    } else {
        app.toast(
            Severity::Info,
            t!(
                "{} · loading {} · Space: live",
                span,
                fmt_plan(start_ms, end_ms, plan)
            ),
        );
    }
}
