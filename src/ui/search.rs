//! Symbol Search / Add window (`/`).

use super::layout::draw_line;
use super::layout::fit;
use super::layout::modal_frame;
use super::layout::s;

use ratatui::Frame;

use ratatui::layout::{Constraint, Layout, Rect};

use ratatui::style::{Modifier, Style};

use ratatui::text::Line;

use ratatui::widgets::Paragraph;

use crate::app::App;
use crate::t;

use crate::theme::Theme;

// ---- Symbol Search Window (/) ----------------------------------------------------------

pub(super) fn render_search_modal(
    f: &mut Frame,
    app: &App,
    th: &Theme,
    area: Rect,
    query: &str,
    cursor: usize,
) {
    let w = 54.min(area.width.saturating_sub(4));
    let h = 18.min(area.height.saturating_sub(2));
    let Some(inner) = modal_frame(f, area, th, t!("Search / Add Symbol"), w, h) else {
        return;
    };
    if inner.height < 4 || inner.width < 12 {
        return;
    }

    let rows = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .split(inner);

    draw_line(
        f,
        vec![
            s("> ", th.strong(th.accent)),
            s(query.to_string(), th.strong(th.fg)),
            s("_", th.strong(th.accent)),
        ],
        rows[0],
    );
    f.buffer_mut().set_string(
        rows[1].x,
        rows[1].y,
        "─".repeat(rows[1].width as usize),
        th.text(th.rule),
    );

    let results = app.search_results(query);
    let list_h = rows[2].height as usize;
    let selected = cursor.min(results.len().saturating_sub(1));
    let scroll = selected.saturating_sub(list_h.saturating_sub(1));

    if results.is_empty() {
        draw_line(
            f,
            vec![s(
                t!("No matching contract (Enter adds a custom one)"),
                th.text(th.muted),
            )],
            rows[2],
        );
    } else {
        let lines: Vec<Line> = results
            .iter()
            .skip(scroll)
            .take(list_h)
            .enumerate()
            .map(|(k, sym)| {
                let idx = scroll + k;
                let is_sel = idx == selected;
                let in_list = app.symbol_index(&sym.pair).is_some();
                let bg = if is_sel { th.sel_bg } else { th.bg };
                let mark = if in_list { "★ " } else { "  " };
                let prefix = if is_sel { "▸ " } else { "  " };
                Line::from(vec![
                    s(prefix, Style::new().fg(th.accent).bg(bg)),
                    s(mark, Style::new().fg(th.accent).bg(bg)),
                    // The separator is visible: keep the full 12-character name from touching
                    // the tag
                    s(
                        format!("{} ", fit(&sym.pair, 12)),
                        Style::new()
                            .fg(if is_sel { th.accent } else { th.fg })
                            .bg(bg)
                            .add_modifier(if is_sel {
                                Modifier::BOLD
                            } else {
                                Modifier::empty()
                            }),
                    ),
                    s(
                        t!("{:<8}  {} decimals", sym.label, sym.decimals),
                        Style::new().fg(th.muted).bg(bg),
                    ),
                ])
            })
            .collect();
        f.render_widget(Paragraph::new(lines), rows[2]);
    }

    draw_line(
        f,
        vec![s(
            t!(
                "{} contract{:p} · Enter: add/select · Esc: close",
                app.catalog.len()
            ),
            th.text(th.muted),
        )],
        rows[3],
    );
}
