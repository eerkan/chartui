//! Help screen (`?`): keys and shortcuts.

use super::layout::centered;
use super::layout::dim_background;
use super::layout::modal_block;
use super::layout::s;

use ratatui::Frame;

use ratatui::layout::{Constraint, Layout, Margin, Rect};

use ratatui::text::Line;

use ratatui::widgets::{Clear, Paragraph};

use crate::VERSION;
use crate::t;

use crate::theme::Theme;

// ---- Help screen (?) ---------------------------------------------------------------------

/// Left column: navigation, scanning and workspaces; `(keys, description)`. The first row is a section title.
fn help_left() -> Vec<(&'static str, &'static str)> {
    vec![
        (t!("Navigation, Scanning & Workspaces"), ""),
        ("↑ ↓  Tab", t!("Switch symbol")),
        ("/  x  S", t!("Search-add · Remove · Market Scanner")),
        ("H  K  X", t!("Heatmap · Correlation · Exchange Arb")),
        ("R  N  E", t!("Radar · Funding/Breadth · Depth")),
        ("Shift+← →", t!("Timeframe: 1w 1d 4h 1h 30m 15m 5m 1m 1s")),
        (
            t!("+ -  wheel"),
            t!("Zoom: cursor fixed · far candles merge"),
        ),
        ("Shift+↑ ↓", t!("Price scale · PgUp/PgDn pan · z: fit")),
        ("d", t!("Go to date range (pick a period)")),
        ("← →  [ ]", t!("Pan left-right")),
        (":replay", t!("Replay: arrows step · Space play · Esc")),
        ("Home End", t!("Oldest / newest candle · Space: follow")),
        ("F1 - F4", t!("Workspaces: Scalp / Swing / MTF / Quant")),
        (":ws save", t!("Save current view to workspace")),
        (",  .", t!("Book price grouping (×1..×500)")),
        (t!("Mouse"), t!("Drag · Wheel · Shift+wheel: price")),
        (":  Ctrl+S", t!("Command palette · CSV export")),
        (":lang", t!("Language: en · tr")),
        ("f  r  ? q", t!("Mouse cursor · Refresh · Help · Quit")),
    ]
}

/// Right column: indicators, backtest and trading; `(keys, description)`. The first row is a section title.
fn help_right() -> Vec<(&'static str, &'static str)> {
    vec![
        (t!("Indicators, Backtest & Trading"), ""),
        ("v  a  e", t!("Volume · SMA · EMA")),
        ("b  u  i", "Bollinger · VWAP · RSI/MACD/CVD/Stoch/OI"),
        ("U  M  I", t!("Supertrend · Divergence · Settings")),
        ("C  Y", t!("Ichimoku · Market Structure (BOS/CHoCH)")),
        ("Z  n", t!("Sessions (Asia/London/NY) · Liquidation")),
        ("V  F", t!("Volume Profile (VPVR+POC) · Fibonacci")),
        ("D  T", t!("S/R levels · Trend (Ctrl+D clears)")),
        ("c  L  %  m", t!("Chart type · Log · % axis · Ruler")),
        ("B", t!("Quick Backtest (5 strategies, sweep)")),
        ("w  p  t", t!("Layout (1/2/4/MTF) · Panel · 6 Themes")),
        ("A", t!("Alerts (price, rsi, volume, cross)")),
        ("P  O", t!("Position / R:R (1.5× ATR) · Portfolio")),
        ("J", t!("Paper Trading · s: ATR targets · e: CSV")),
    ]
}

pub(super) fn render_help(f: &mut Frame, area: Rect, th: &Theme) {
    let two_col = area.width >= 112;
    let w = if two_col { 116 } else { 62 }.min(area.width.saturating_sub(4));
    let (left, right) = (help_left(), help_right());
    let max_rows = if two_col {
        left.len().max(right.len())
    } else {
        left.len() + right.len()
    };
    let h = (max_rows as u16 + 4).min(area.height.saturating_sub(2));
    let popup = centered(area, w, h);
    if popup.is_empty() {
        return;
    }

    dim_background(f, area, popup, th);
    f.render_widget(Clear, popup);

    let title = t!("Keys & Shortcuts · chartui v{}", VERSION);
    let block = modal_block(&title, th);
    let inner = block.inner(popup).inner(Margin::new(2, 1));
    f.render_widget(block, popup);

    let fmt_list = |items: &[(&str, &str)], max_h: usize| -> Vec<Line<'static>> {
        items
            .iter()
            .take(max_h)
            .map(|(k, d)| {
                let section = d.is_empty() && !k.is_empty();
                let ks = if section {
                    th.strong(th.accent)
                } else {
                    th.strong(th.fg)
                };
                Line::from(vec![s(format!("{k:<11}"), ks), s(*d, th.text(th.dim))])
            })
            .collect()
    };

    if two_col {
        let cols = Layout::horizontal([
            Constraint::Percentage(50),
            Constraint::Length(2),
            Constraint::Percentage(50),
        ])
        .split(inner);
        f.render_widget(
            Paragraph::new(fmt_list(&left, inner.height as usize)),
            cols[0],
        );
        f.render_widget(
            Paragraph::new(fmt_list(&right, inner.height as usize)),
            cols[2],
        );
    } else {
        let combined: Vec<(&str, &str)> = left.iter().chain(right.iter()).copied().collect();
        f.render_widget(
            Paragraph::new(fmt_list(&combined, inner.height as usize)),
            inner,
        );
    }
}
