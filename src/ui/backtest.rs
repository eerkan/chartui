//! Quick Backtest modal (`B`): metrics, equity curve and strategy comparison.

use super::header::SPARK_BLOCKS;
use super::layout::modal_frame;
use super::layout::s;

use ratatui::Frame;

use ratatui::layout::Rect;
use ratatui::style::Style;

use ratatui::text::Line;

use ratatui::widgets::Paragraph;

use crate::app::{App, PriceChart, fmt_pct, fmt_price};
use crate::t;

use crate::strategy::{ALL_STRATEGIES, BacktestReport, StrategyId};

use crate::theme::Theme;

/// Builds a single-row block curve from a value series (for the backtest & paper equity curve)
pub(super) fn spark_curve(vals: &[f64], width: usize) -> String {
    if vals.is_empty() || width == 0 {
        return String::new();
    }
    let step = (vals.len() as f64 / width as f64).max(1.0);
    let sampled: Vec<f64> = (0..width.min(vals.len()))
        .map(|k| vals[((k as f64) * step).min((vals.len() - 1) as f64) as usize])
        .collect();
    let lo = sampled.iter().copied().fold(f64::MAX, f64::min);
    let hi = sampled.iter().copied().fold(f64::MIN, f64::max);
    sampled
        .iter()
        .map(|v| {
            let t = if hi > lo { (v - lo) / (hi - lo) } else { 0.5 };
            SPARK_BLOCKS[(t * (SPARK_BLOCKS.len() - 1) as f64).round() as usize]
        })
        .collect()
}

// ---- Quick Strategy Backtest (B) ----------------------------------------------------------

/// Backtest metrics: [net return, win rate, profit factor, max drawdown, Sharpe, trades]
fn bt_metrics(rep: &BacktestReport) -> [String; 6] {
    [
        fmt_pct(rep.net_return_pct),
        format!("{:.1}%", rep.win_rate_pct),
        format!("{:.2}", rep.profit_factor),
        format!("-{:.2}%", rep.max_drawdown_pct),
        if rep.sharpe.is_finite() {
            format!("{:+.2}", rep.sharpe)
        } else {
            "–".to_string()
        },
        rep.trades.len().to_string(),
    ]
}

/// The line of costs and sides: `Fee 0.04%/side · Slippage 0.00% · Long + short`.
fn bt_settings(app: &App, th: &Theme) -> Line<'static> {
    let muted = th.text(th.muted);
    let value = th.strong(th.fg);
    Line::from(vec![
        s(t!("Fee "), muted),
        s(format!("{:.2}%", app.backtest.fee_pct), value),
        s(t!("/side · "), muted),
        s(t!("Slippage "), muted),
        s(format!("{:.2}%", app.backtest.slippage_pct), value),
        s(" · ", muted),
        s(app.backtest.direction.label().to_string(), value),
    ])
}

/// `f: fee · x: slippage · d: sides`: the keys of the costs line.
fn bt_setting_keys(th: &Theme) -> Line<'static> {
    Line::from(s(
        t!("f: fee · x: slippage · d: sides · s: sweep · m: compare"),
        th.text(th.muted),
    ))
}

/// The column headings of the comparison table (`first` = the strategies) and of the sweep
/// (the parameters).
fn bt_table_head(first: &str, th: &Theme) -> Line<'static> {
    Line::from(s(
        format!(
            "{:<21}{:>9}{:>8}{:>7}{:>9}{:>9}{:>7}",
            first,
            "Net",
            "Win%",
            "PF",
            "MaxDD",
            "Sharpe",
            t!("Trades")
        ),
        th.text(th.muted),
    ))
}

/// One row of the comparison table: the name, then the six metrics.
fn bt_table_row(name: &str, name_style: Style, rep: &BacktestReport, th: &Theme) -> Line<'static> {
    let m = bt_metrics(rep);
    let net_col = if rep.net_return_pct >= 0.0 {
        th.up
    } else {
        th.down
    };
    Line::from(vec![
        s(format!("{name:<21}"), name_style),
        s(format!("{:>9}", m[0]), th.strong(net_col)),
        s(
            format!("{:>8}{:>7}{:>9}", m[1], m[2], m[3]),
            th.text(th.dim),
        ),
        s(format!("{:>9}{:>7}", m[4], m[5]), th.text(th.fg)),
    ])
}

/// The tabs of the five strategies; the selected one is highlighted in the detail view only.
fn bt_tabs(strategy: StrategyId, highlight: bool, th: &Theme) -> Line<'static> {
    let mut tabs = Vec::new();
    for (k, st) in ALL_STRATEGIES.iter().enumerate() {
        let style = if highlight && *st == strategy {
            th.tag(th.accent)
        } else {
            th.text(th.dim)
        };
        tabs.push(s(format!(" {}:{} ", k + 1, st.name()), style));
        tabs.push(s(" ", th.text(th.muted)));
    }
    Line::from(tabs)
}

pub(super) fn render_backtest_modal(
    f: &mut Frame,
    app: &App,
    th: &Theme,
    area: Rect,
    strategy: StrategyId,
    matrix: bool,
    sweep: bool,
) {
    let w = 92.min(area.width.saturating_sub(4));
    // The comparison table and the sweep are a single glance: they need less room than the
    // detail view's trade list
    let h = if matrix { 19 } else { 21 }.min(area.height.saturating_sub(2));
    // On a price-based chart the backtest runs over the units, and the title says so
    let count = app.backtest_len();
    let over = app.view.chart_mode.price_chart().map_or_else(
        || app.tf().label.to_string(),
        |chart| {
            format!(
                "{} · {}",
                app.tf().label,
                t!("{} {}{:p}", count, chart.unit())
            )
        },
    );
    let title = if matrix {
        t!(
            "Quick Backtest · 5-Strategy Comparison · {} ({})",
            app.info().pair,
            over
        )
    } else if sweep {
        t!(
            "Quick Backtest · Parameter Sweep · {} ({})",
            app.info().pair,
            over
        )
    } else {
        t!("Quick Backtest · {} ({})", app.info().pair, over)
    };
    let Some(inner) = modal_frame(f, area, th, &title, w, h) else {
        return;
    };
    if inner.height < 8 || inner.width < 40 {
        return;
    }
    let mut lines = Vec::new();

    if count < 40 {
        lines.push(bt_tabs(strategy, false, th));
        lines.push(Line::from(s(
            "─".repeat(inner.width as usize),
            th.text(th.rule),
        )));
        lines.push(Line::from(s(
            t!(
                "Backtest needs at least 40 {}{:p}.",
                app.view
                    .chart_mode
                    .price_chart()
                    .map_or(t!("candle"), PriceChart::unit)
            ),
            th.text(th.muted),
        )));
        f.render_widget(Paragraph::new(lines), inner);
        return;
    }

    lines.push(bt_tabs(strategy, !matrix, th));
    lines.push(Line::from(s(
        "─".repeat(inner.width as usize),
        th.text(th.rule),
    )));

    if matrix {
        lines.push(bt_table_head(t!("Strategy"), th));
        for (rank, rep) in app.compare_strategies().iter().enumerate() {
            let is_cur = rep.strategy == strategy;
            let best = rank == 0;
            let name_style = match (is_cur, best) {
                (true, true) => th.strong(th.accent),
                (true, false) => th.tag(th.accent),
                (false, true) => th.strong(th.fg),
                (false, false) => th.text(th.fg),
            };
            let name = format!(
                "{}{}{}",
                if is_cur { "▸ " } else { "  " },
                rep.strategy.name(),
                if best { " ★" } else { "" }
            );
            lines.push(bt_table_row(&name, name_style, rep, th));
        }
        lines.push(Line::from(s(
            "─".repeat(inner.width as usize),
            th.text(th.rule),
        )));
        lines.push(bt_settings(app, th));
        lines.push(Line::from(s(
            t!("★ best net return · Sharpe: per trade (√n, not annual)",),
            th.text(th.muted),
        )));
        lines.push(bt_setting_keys(th));
        let ov_txt = if app.view.backtest_overlay == Some(strategy) {
            t!("o: hide chart arrows")
        } else {
            t!("o: show signals on chart")
        };
        lines.push(Line::from(s(
            t!("↑↓: select · Enter/→: details · {} · Esc: close", ov_txt),
            th.text(th.muted),
        )));
        f.render_widget(Paragraph::new(lines), inner);
        return;
    }

    if sweep {
        let rows = app.sweep_strategy(strategy);
        let best = rows
            .iter()
            .map(|r| r.report.net_return_pct)
            .fold(f64::MIN, f64::max);
        lines.push(bt_table_head(t!("Parameters"), th));
        for row in &rows {
            let is_cur = row.current;
            let is_best = (row.report.net_return_pct - best).abs() < 1e-9;
            let name_style = match (is_cur, is_best) {
                (true, true) => th.strong(th.accent),
                (true, false) => th.tag(th.accent),
                (false, true) => th.strong(th.fg),
                (false, false) => th.text(th.fg),
            };
            let name = format!(
                "{}{}{}",
                if is_cur { "▸ " } else { "  " },
                row.label,
                if is_best { " ★" } else { "" }
            );
            lines.push(bt_table_row(&name, name_style, &row.report, th));
        }
        lines.push(Line::from(s(
            "─".repeat(inner.width as usize),
            th.text(th.rule),
        )));
        lines.push(bt_settings(app, th));
        lines.push(Line::from(s(
            t!("▸ current settings · ★ best net return · in the order of the parameters"),
            th.text(th.muted),
        )));
        lines.push(bt_setting_keys(th));
        let ov_txt = if app.view.backtest_overlay == Some(strategy) {
            t!("o: hide chart arrows")
        } else {
            t!("o: show signals on chart")
        };
        lines.push(Line::from(s(
            t!("←→ / 1-5: strategy · s: details · {} · Esc: close", ov_txt),
            th.text(th.muted),
        )));
        f.render_widget(Paragraph::new(lines), inner);
        return;
    }

    let rep = app.backtest_strategy(strategy);
    let rc = if rep.net_return_pct >= 0.0 {
        th.up
    } else {
        th.down
    };
    let wc = if rep.win_rate_pct >= 50.0 {
        th.up
    } else {
        th.down
    };
    let m = bt_metrics(&rep);
    let overlaid = app.view.backtest_overlay == Some(strategy);

    lines.push(Line::from(vec![
        s(t!("Net Return: "), th.text(th.muted)),
        s(format!("{:<10}", m[0]), th.strong(rc)),
        s("Win Rate: ", th.text(th.muted)),
        s(format!("{:<8}", m[1]), th.strong(wc)),
        s("Profit Factor: ", th.text(th.muted)),
        s(format!("{:<6}", m[2]), th.strong(th.fg)),
        s("Sharpe: ", th.text(th.muted)),
        s(m[4].clone(), th.strong(th.fg)),
    ]));
    lines.push(Line::from(vec![
        s("Max DD:     ", th.text(th.muted)),
        s(format!("{:<10}", m[3]), th.strong(th.down)),
        s(t!("Trades:   "), th.text(th.muted)),
        s(format!("{:<8}", m[5]), th.strong(th.fg)),
        s(t!("Avg Trade:     "), th.text(th.muted)),
        s(
            fmt_pct(rep.avg_trade_pct),
            th.text(if rep.avg_trade_pct >= 0.0 {
                th.up
            } else {
                th.down
            }),
        ),
    ]));

    let curve_w = inner.width.saturating_sub(14) as usize;
    lines.push(Line::from(vec![
        s(t!("Equity curv: "), th.text(th.muted)),
        s(spark_curve(&rep.equity, curve_w), th.text(rc)),
    ]));
    lines.push(bt_settings(app, th));
    lines.push(Line::from(s(
        "─".repeat(inner.width as usize),
        th.text(th.rule),
    )));
    lines.push(Line::from(s(
        t!(
            "Recent trades (fee {:.2}% and slippage {:.2}% per side):",
            app.backtest.fee_pct,
            app.backtest.slippage_pct
        ),
        th.text(th.muted),
    )));

    let dec = app.decimals();
    let max_t = inner.height.saturating_sub(11) as usize;
    for t in rep.trades.iter().rev().take(max_t) {
        let tc = if t.pnl_pct >= 0.0 { th.up } else { th.down };
        let side = if t.long { "LONG " } else { "SHORT" };
        lines.push(Line::from(vec![
            s(
                format!(" {side}  "),
                th.strong(if t.long { th.up } else { th.down }),
            ),
            s(
                format!(
                    "{} → {}   ",
                    fmt_price(t.entry_px, dec),
                    fmt_price(t.exit_px, dec)
                ),
                th.text(th.fg),
            ),
            s(fmt_pct(t.pnl_pct), th.strong(tc)),
        ]));
    }
    let ov_txt = if overlaid {
        t!("o: hide chart arrows")
    } else {
        t!("o: show signals on chart")
    };
    lines.push(bt_setting_keys(th));
    lines.push(Line::from(s(
        t!("←→ / 1-5: strategy · {} · Esc: close", ov_txt),
        th.text(th.muted),
    )));
    f.render_widget(Paragraph::new(lines), inner);
}
