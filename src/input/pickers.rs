//! List-browsing modals: search, scanner, portfolio, backtest, radar and heatmap.

use super::forms::plain;
use crossterm::event::{KeyCode, KeyEvent};

use crate::app::{App, Modal, ScannerTab, Severity, SymbolInfo};
use crate::t;

use crate::strategy::StrategyId;

// ---- Modal key handlers ------------------------------------------------------------------

pub(super) fn handle_search_key(app: &mut App, key: KeyEvent) {
    let (mut query, mut cursor) = match &app.modal {
        Modal::Search { query, cursor } => (query.clone(), *cursor),
        _ => return,
    };
    let count = app.search_results(&query).len();
    match key.code {
        KeyCode::Esc => {
            app.modal = Modal::None;
            return;
        }
        KeyCode::Up => cursor = cursor.saturating_sub(1),
        KeyCode::Down if count > 0 => cursor = (cursor + 1).min(count - 1),
        KeyCode::Backspace => {
            query.pop();
            cursor = 0;
        }
        KeyCode::Enter => {
            let chosen = app
                .search_results(&query)
                .get(cursor)
                .map(|s| (*s).clone())
                .or_else(|| SymbolInfo::from_input(&query));
            if let Some(sym) = chosen {
                let pair = sym.pair.clone();
                app.add_or_select_symbol(sym);
                app.toast(Severity::Info, t!("{} selected", pair));
            }
            app.modal = Modal::None;
            return;
        }
        KeyCode::Char(c)
            if c.is_ascii_alphanumeric() && query.len() < 16 && plain(key.modifiers) =>
        {
            query.push(c.to_ascii_uppercase());
            cursor = 0;
        }
        _ => {}
    }
    app.modal = Modal::Search { query, cursor };
}

pub(super) fn handle_scanner_key(app: &mut App, key: KeyEvent) {
    let (mut tab, mut cursor) = match &app.modal {
        Modal::Scanner { tab, cursor } => (*tab, *cursor),
        _ => return,
    };
    let count = app.scanner.len();
    match key.code {
        KeyCode::Esc => {
            app.modal = Modal::None;
            return;
        }
        KeyCode::Left | KeyCode::Char('h') => {
            tab = tab.prev();
            cursor = 0;
        }
        KeyCode::Right | KeyCode::Char('l') | KeyCode::Tab => {
            tab = tab.next();
            cursor = 0;
        }
        KeyCode::Char('1') => {
            tab = ScannerTab::Gainers;
            cursor = 0;
        }
        KeyCode::Char('2') => {
            tab = ScannerTab::Losers;
            cursor = 0;
        }
        KeyCode::Char('3') => {
            tab = ScannerTab::Volume;
            cursor = 0;
        }
        KeyCode::Char('4') => {
            tab = ScannerTab::Funding;
            cursor = 0;
        }
        KeyCode::Up | KeyCode::Char('k') => cursor = cursor.saturating_sub(1),
        KeyCode::Down | KeyCode::Char('j') if count > 0 => cursor = (cursor + 1).min(count - 1),
        KeyCode::Char('r') => {
            app.scanner_requested = true;
            app.toast(Severity::Info, t!("Refreshing scanner…"));
        }
        KeyCode::Enter => {
            let chosen = app
                .sorted_scanner(tab)
                .get(cursor)
                .map(|r| SymbolInfo::new(&r.pair, &r.label, r.decimals));
            if let Some(sym) = chosen {
                let pair = sym.pair.clone();
                app.add_or_select_symbol(sym);
                app.toast(Severity::Info, t!("{} opened", pair));
            }
            app.modal = Modal::None;
            return;
        }
        _ => {}
    }
    app.modal = Modal::Scanner { tab, cursor };
}

pub(super) fn handle_portfolio_key(app: &mut App, key: KeyEvent) {
    let mut cursor = match &app.modal {
        Modal::Portfolio { cursor } => *cursor,
        _ => return,
    };
    let count = app.positions.len();
    match key.code {
        KeyCode::Esc => {
            app.modal = Modal::None;
            return;
        }
        KeyCode::Up | KeyCode::Char('k') => cursor = cursor.saturating_sub(1),
        KeyCode::Down | KeyCode::Char('j') if count > 0 => cursor = (cursor + 1).min(count - 1),
        KeyCode::Char('d') | KeyCode::Delete if cursor < count => {
            let pair = app.positions[cursor].symbol.clone();
            app.remove_position(&pair);
            cursor = cursor.saturating_sub(1);
            app.toast(Severity::Info, t!("{} position deleted", pair));
        }
        KeyCode::Enter if cursor < count => {
            let pair = app.positions[cursor].symbol.clone();
            if let Some(sym) = SymbolInfo::from_input(&pair) {
                app.add_or_select_symbol(sym);
            }
            app.modal = Modal::None;
            return;
        }
        KeyCode::Char('y') => {
            if crate::binance::api_keys().is_some() {
                app.account_requested = true;
                app.toast(Severity::Info, t!("Refreshing live account…"));
            } else {
                app.toast(
                    Severity::Error,
                    t!("Live account needs TUI_BTC_API_KEY and TUI_BTC_API_SECRET"),
                );
            }
        }
        _ => {}
    }
    app.modal = Modal::Portfolio { cursor };
}

pub(super) fn handle_backtest_key(app: &mut App, key: KeyEvent) {
    let Modal::Backtest {
        strategy: mut strat,
        mut matrix,
        mut sweep,
    } = app.modal
    else {
        return;
    };
    // `m` compares the strategies, `s` sweeps the parameters of the selected one
    if key.code == KeyCode::Char('m') {
        matrix = !matrix;
        sweep = false;
    }
    if key.code == KeyCode::Char('s') {
        sweep = !sweep;
        matrix = false;
    }
    // The costs and the sides apply to every view; they are saved with the settings
    match key.code {
        KeyCode::Char('f') => {
            app.backtest.next_fee();
            app.config_dirty = true;
        }
        KeyCode::Char('x') => {
            app.backtest.next_slippage();
            app.config_dirty = true;
        }
        KeyCode::Char('d') => {
            app.backtest.direction = app.backtest.direction.next();
            app.config_dirty = true;
        }
        _ => {}
    }

    if matrix {
        // The comparison table is sorted by net return; the cursor follows that order
        let ranked: Vec<StrategyId> = app
            .compare_strategies()
            .into_iter()
            .map(|r| r.strategy)
            .collect();
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => {
                app.modal = Modal::None;
                return;
            }
            KeyCode::Up | KeyCode::Char('k' | 'h') | KeyCode::Left => {
                strat = ranked_neighbor(&ranked, strat, -1);
            }
            KeyCode::Down | KeyCode::Char('j' | 'l') | KeyCode::Right => {
                strat = ranked_neighbor(&ranked, strat, 1);
            }
            // An empty table (not enough candles) makes comparison meaningless: back to details
            KeyCode::Enter | KeyCode::Tab if ranked.is_empty() => matrix = false,
            KeyCode::Enter | KeyCode::Tab => matrix = false,
            KeyCode::Char('o') => toggle_backtest_overlay(app, strat),
            _ => {}
        }
    } else if sweep {
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => {
                app.modal = Modal::None;
                return;
            }
            KeyCode::Left | KeyCode::Char('h') => strat = strat.prev(),
            KeyCode::Right | KeyCode::Char('l') => strat = strat.next(),
            KeyCode::Enter | KeyCode::Tab => sweep = false,
            KeyCode::Char('o') => toggle_backtest_overlay(app, strat),
            KeyCode::Char(c) => strat = strategy_digit(c).unwrap_or(strat),
            _ => {}
        }
    } else {
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => {
                app.modal = Modal::None;
                return;
            }
            KeyCode::Left | KeyCode::Char('h') => strat = strat.prev(),
            KeyCode::Right | KeyCode::Char('l') | KeyCode::Tab => strat = strat.next(),
            KeyCode::Char('o') => toggle_backtest_overlay(app, strat),
            KeyCode::Char(c) => strat = strategy_digit(c).unwrap_or(strat),
            _ => {}
        }
    }
    app.modal = Modal::Backtest {
        strategy: strat,
        matrix,
        sweep,
    };
}

/// The strategy a digit key `1` to `5` selects; `None` for any other character.
fn strategy_digit(c: char) -> Option<StrategyId> {
    match c {
        '1' => Some(StrategyId::EmaCross),
        '2' => Some(StrategyId::RsiReversal),
        '3' => Some(StrategyId::BollingerRevert),
        '4' => Some(StrategyId::MacdCross),
        '5' => Some(StrategyId::Supertrend),
        _ => None,
    }
}

/// Moves `delta` steps in the ranked strategy list (keeps the current one on an empty list)
fn ranked_neighbor(ranked: &[StrategyId], cur: StrategyId, delta: i32) -> StrategyId {
    if ranked.is_empty() {
        return cur;
    }
    let i = ranked.iter().position(|s| *s == cur).unwrap_or(0) as i32;
    ranked[(i + delta).rem_euclid(ranked.len() as i32) as usize]
}

fn toggle_backtest_overlay(app: &mut App, strat: StrategyId) {
    app.view.backtest_overlay = if app.view.backtest_overlay == Some(strat) {
        None
    } else {
        Some(strat)
    };
    app.toast(
        Severity::Info,
        match app.view.backtest_overlay {
            Some(s) => t!("{} signals shown on chart", s.name()),
            None => t!("Backtest signals hidden").to_string(),
        },
    );
}

pub(super) fn handle_radar_key(app: &mut App, key: KeyEvent) {
    let Modal::Radar { mut cursor } = app.modal else {
        return;
    };
    let count = app.radar.len();
    match key.code {
        KeyCode::Esc | KeyCode::Char('q') => {
            app.modal = Modal::None;
            return;
        }
        KeyCode::Up | KeyCode::Char('k') => cursor = cursor.saturating_sub(1),
        KeyCode::Down | KeyCode::Char('j') if count > 0 => cursor = (cursor + 1).min(count - 1),
        KeyCode::Char('r') => {
            app.scanner_requested = true;
            app.toast(Severity::Info, t!("Refreshing radar…"));
        }
        KeyCode::Enter if count > 0 => {
            let e = &app.radar[cursor.min(count - 1)];
            let info = SymbolInfo::new(&e.pair, &e.label, e.decimals);
            app.add_or_select_symbol(info);
            app.modal = Modal::None;
            return;
        }
        _ => {}
    }
    app.modal = Modal::Radar { cursor };
}

pub(super) fn handle_heatmap_key(app: &mut App, key: KeyEvent) {
    let Modal::Heatmap { mut cursor } = app.modal else {
        return;
    };
    let mut top: Vec<_> = app.scanner.iter().collect();
    top.sort_by(|a, b| b.qvol.total_cmp(&a.qvol));
    top.truncate(20);
    let count = top.len();

    match key.code {
        KeyCode::Esc | KeyCode::Char('q') => {
            app.modal = Modal::None;
            return;
        }
        KeyCode::Left | KeyCode::Char('h') => cursor = cursor.saturating_sub(1),
        KeyCode::Right | KeyCode::Char('l') if count > 0 => cursor = (cursor + 1).min(count - 1),
        KeyCode::Up | KeyCode::Char('k') => cursor = cursor.saturating_sub(5),
        KeyCode::Down | KeyCode::Char('j') if count > 0 => cursor = (cursor + 5).min(count - 1),
        KeyCode::Char('r') => {
            app.scanner_requested = true;
            app.toast(Severity::Info, t!("Refreshing heatmap…"));
        }
        KeyCode::Enter => {
            if let Some(row) = top
                .get(cursor)
                .map(|r| SymbolInfo::new(&r.pair, &r.label, r.decimals))
            {
                let p = row.pair.clone();
                app.add_or_select_symbol(row);
                app.toast(Severity::Info, t!("{} opened", p));
            }
            app.modal = Modal::None;
            return;
        }
        _ => {}
    }
    app.modal = Modal::Heatmap { cursor };
}
