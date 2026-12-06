//! Paper Trading and Journal window (`J`).

use super::backtest::spark_curve;
use super::layout::fit;
use super::layout::modal_frame;
use super::layout::s;

use ratatui::Frame;

use ratatui::layout::Rect;

use ratatui::style::{Modifier, Style};

use ratatui::text::Line;

use ratatui::widgets::Paragraph;

use crate::app::{App, Side, fmt_pct};
use crate::t;

use crate::theme::Theme;

// ---- Paper Trading & Journal (J) ---------------------------------------------------

#[allow(clippy::too_many_arguments)]
pub(super) fn render_paper_modal(
    f: &mut Frame,
    app: &App,
    th: &Theme,
    area: Rect,
    tab: u8,
    side: Side,
    fields: &[String; 5],
    active: usize,
    cursor: usize,
) {
    let w = 90.min(area.width.saturating_sub(4));
    let h = 22.min(area.height.saturating_sub(2));
    let title = t!("Paper Trading & Journal · {}", app.info().pair);
    let Some(inner) = modal_frame(f, area, th, &title, w, h) else {
        return;
    };
    if inner.height < 8 || inner.width < 36 {
        return;
    }

    let p = &app.paper;
    let rpnl = p.realized_pnl();
    let rc = if rpnl >= 0.0 { th.up } else { th.down };
    let sign = if rpnl >= 0.0 { "+" } else { "-" };

    let mut lines = vec![
        Line::from(vec![
            s(
                t!(" 1:Orders & Pos "),
                if tab == 0 {
                    th.tag(th.accent)
                } else {
                    th.text(th.dim)
                },
            ),
            s("  ", th.text(th.muted)),
            s(
                t!(" 2:Journal "),
                if tab == 1 {
                    th.tag(th.accent)
                } else {
                    th.text(th.dim)
                },
            ),
            s(t!("   Balance: "), th.text(th.muted)),
            s(format!("${:.2}  ", p.balance), th.strong(th.fg)),
            s(
                format!("PnL {sign}${:.2}  WR {:.0}%", rpnl.abs(), p.win_rate()),
                th.strong(rc),
            ),
        ]),
        Line::from(s("─".repeat(inner.width as usize), th.text(th.rule))),
    ];

    if tab == 0 {
        let side_col = if side == Side::Long { th.up } else { th.down };
        lines.push(Line::from(vec![
            s(t!("Side (Space): "), th.text(th.dim)),
            s(format!(" {} ", side.label()), th.tag(side_col)),
            s(
                t!("   (empty Limit opens a Market order at once)"),
                th.text(th.faint),
            ),
        ]));
        let lbls = [
            t!("Limit (empty=Market)"),
            t!("Size (base)"),
            t!("Leverage (x)"),
            t!("Take Profit (TP)"),
            t!("Stop Loss (SL)"),
        ];
        for (i, l) in lbls.iter().enumerate() {
            let is_a = i == active;
            let bg = if is_a { th.sel_bg } else { th.bg };
            lines.push(Line::from(vec![
                s(
                    if is_a { "▸ " } else { "  " },
                    Style::new().fg(th.accent).bg(bg),
                ),
                s(
                    format!("{l:<20}"),
                    Style::new()
                        .fg(if is_a { th.accent } else { th.dim })
                        .bg(bg),
                ),
                s(
                    fields[i].clone(),
                    Style::new().fg(th.fg).bg(bg).add_modifier(Modifier::BOLD),
                ),
                s(
                    if is_a { "_" } else { "" },
                    Style::new().fg(th.accent).bg(bg),
                ),
            ]));
        }
        lines.push(Line::from(s(
            "─".repeat(inner.width as usize),
            th.text(th.rule),
        )));
        lines.push(Line::from(s(
            t!(
                "Open Positions ({}) · Pending Limit Orders ({}):",
                p.positions.len(),
                p.orders.len()
            ),
            th.text(th.muted),
        )));
        let sel = cursor.min(p.positions.len().saturating_sub(1));
        for (k, pos) in p.positions.iter().enumerate().take(4) {
            let mark = app
                .symbol_index(&pos.symbol)
                .and_then(|i| app.tickers[i].ready().then_some(app.tickers[i].price))
                .unwrap_or(pos.entry);
            let pnl = pos.pnl(mark);
            let roe = pos.roe_pct(mark);
            let pc = if pnl >= 0.0 { th.up } else { th.down };
            let sg = if pnl >= 0.0 { "+" } else { "-" };
            lines.push(Line::from(vec![
                s(if k == sel { "▸ " } else { "  " }, th.strong(th.accent)),
                s(
                    format!(
                        "{} {} {:.0}x  @ {:.2}  ",
                        fit(&pos.symbol, 9),
                        pos.side.label(),
                        pos.leverage,
                        pos.entry
                    ),
                    th.text(th.fg),
                ),
                s(
                    format!("{sg}${:.2} ({})", pnl.abs(), fmt_pct(roe)),
                    th.strong(pc),
                ),
            ]));
        }
        lines.push(Line::from(s(
            t!("s: ATR targets (SL 1.5× / TP 3×) · e: export journal to CSV"),
            th.text(th.muted),
        )));
        lines.push(Line::from(s(
            t!("Enter: open · c: close · Tab: field · 1/2: tab · R: reset · Esc: close"),
            th.text(th.muted),
        )));
    } else {
        let cw = inner.width.saturating_sub(14) as usize;
        lines.push(Line::from(vec![
            s(t!("Equity curve: "), th.text(th.muted)),
            s(spark_curve(&p.equity_history, cw), th.text(rc)),
        ]));
        lines.push(Line::from(s(
            "─".repeat(inner.width as usize),
            th.text(th.rule),
        )));
        if p.journal.is_empty() {
            lines.push(Line::from(s(
                t!("No closed paper trades yet."),
                th.text(th.muted),
            )));
        } else {
            lines.push(Line::from(s(
                format!(
                    " {:<9} {:<6} {:>10} {:>10} {:<7} {:>10} {:>8}",
                    t!("Symbol"),
                    t!("Side"),
                    t!("Entry"),
                    t!("Exit"),
                    t!("Reason"),
                    "PnL",
                    "ROE"
                ),
                th.text(th.muted),
            )));
            let max_r = inner.height.saturating_sub(7) as usize;
            for j in p.journal.iter().rev().take(max_r) {
                let jc = if j.pnl >= 0.0 { th.up } else { th.down };
                let sg = if j.pnl >= 0.0 { "+" } else { "-" };
                lines.push(Line::from(vec![
                    s(format!(" {} ", fit(&j.symbol, 9)), th.strong(th.fg)),
                    s(
                        format!("{:<6} ", j.side.label()),
                        th.text(if j.side == Side::Long { th.up } else { th.down }),
                    ),
                    s(
                        format!("{:>10.2} {:>10.2} ", j.entry, j.exit),
                        th.text(th.dim),
                    ),
                    s(
                        format!("{:<7} ", crate::paper::reason_label(&j.reason)),
                        th.text(th.accent),
                    ),
                    s(
                        format!("{:>10} ", format!("{sg}${:.2}", j.pnl.abs())),
                        th.strong(jc),
                    ),
                    s(format!("{:>8}", fmt_pct(j.roe_pct)), th.text(jc)),
                ]));
            }
        }
        lines.push(Line::from(s(
            t!("1/2: tab · R: reset account to $10,000 · Esc: close"),
            th.text(th.muted),
        )));
    }

    f.render_widget(Paragraph::new(lines), inner);
}
