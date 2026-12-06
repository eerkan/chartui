//! Alerts window (`A`).

use super::layout::draw_line;
use super::layout::modal_frame;
use super::layout::s;

use ratatui::Frame;

use ratatui::layout::{Constraint, Layout, Rect};

use ratatui::style::{Modifier, Style};

use ratatui::text::Line;

use ratatui::widgets::Paragraph;

use crate::app::{App, fmt_price};
use crate::t;

use crate::theme::Theme;

// ---- Price / Condition Alert Window (A) --------------------------------------------------

pub(super) fn render_alert_modal(
    f: &mut Frame,
    app: &App,
    th: &Theme,
    area: Rect,
    input: &str,
    selected: usize,
) {
    let w = 64.min(area.width.saturating_sub(4));
    let h = 16.min(area.height.saturating_sub(2));
    let pair = &app.info().pair;
    let dec = app.decimals();
    let title = t!("Alerts · {}", pair);
    let Some(inner) = modal_frame(f, area, th, &title, w, h) else {
        return;
    };
    if inner.height < 7 {
        return;
    }
    // Last price, the input, two hint lines, the rule, the alerts (what is left), the key hints
    let rows = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .split(inner);
    let (input_row, rule, list_row, footer) = (rows[1], rows[4], rows[5], rows[6]);

    let cur = if app.ticker().ready() {
        fmt_price(app.ticker().price, dec)
    } else {
        "…".to_string()
    };
    draw_line(
        f,
        vec![
            s(t!("Last price: "), th.text(th.muted)),
            s(cur, th.strong(th.fg)),
        ],
        rows[0],
    );
    draw_line(
        f,
        vec![
            s(t!("New alert:   "), th.text(th.accent)),
            s(input.to_string(), th.strong(th.fg)),
            s("_", th.strong(th.accent)),
        ],
        input_row,
    );
    draw_line(
        f,
        vec![s(
            t!("Examples: 62000 · rsi>70 · 1.5% · vol>3 · emacross · turn"),
            th.text(th.faint),
        )],
        rows[2],
    );
    draw_line(
        f,
        vec![s(
            t!("Then: repeat · a lifetime such as 30m, 2h, 3d"),
            th.text(th.faint),
        )],
        rows[3],
    );
    f.buffer_mut().set_string(
        rule.x,
        rule.y,
        "\u{2500}".repeat(rule.width as usize),
        th.text(th.rule),
    );

    let list = app.alerts_for(pair);
    if list.is_empty() {
        draw_line(
            f,
            vec![s(t!("No alerts for this symbol yet."), th.text(th.muted))],
            list_row,
        );
    } else {
        let sel = selected.min(list.len().saturating_sub(1));
        // The selection stays visible; otherwise an off-screen alert could be deleted with `d`
        let list_h = list_row.height as usize;
        let scroll = sel.saturating_sub(list_h.saturating_sub(1));
        let lines: Vec<Line> = list
            .iter()
            .enumerate()
            .skip(scroll)
            .take(list_h)
            .map(|(k, (_, a))| {
                let is_sel = k == sel;
                let bg = if is_sel { th.sel_bg } else { th.bg };
                let st = if a.triggered {
                    t!("triggered")
                } else {
                    t!("active")
                };
                Line::from(vec![
                    s(
                        if is_sel { "▸ " } else { "  " },
                        Style::new().fg(th.accent).bg(bg),
                    ),
                    s(
                        format!("⚑ {:<24} ", a.describe(dec)),
                        Style::new().fg(th.fg).bg(bg).add_modifier(Modifier::BOLD),
                    ),
                    s(
                        st,
                        Style::new()
                            .fg(if a.triggered { th.muted } else { th.accent })
                            .bg(bg),
                    ),
                ])
            })
            .collect();
        f.render_widget(Paragraph::new(lines), list_row);
    }

    draw_line(
        f,
        vec![s(
            t!("Enter: add · d: delete · Esc: close"),
            th.text(th.muted),
        )],
        footer,
    );
}
