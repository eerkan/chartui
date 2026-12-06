//! Market Scanner window (`S`).

use super::layout::draw_line;
use super::layout::fit;
use super::layout::modal_frame;
use super::layout::s;
use super::layout::spinner;

use ratatui::Frame;

use ratatui::layout::{Constraint, Layout, Rect};

use ratatui::style::{Modifier, Style};

use ratatui::text::Line;

use ratatui::widgets::Paragraph;

use crate::app::{App, SCANNER_TABS, ScannerTab, fmt_pct, fmt_price, fmt_vol, now_ms};
use crate::t;

use crate::theme::Theme;

// ---- Market Scanner (S) -----------------------------------------------------------------

pub(super) fn render_scanner_modal(
    f: &mut Frame,
    app: &App,
    th: &Theme,
    area: Rect,
    tab: ScannerTab,
    cursor: usize,
) {
    let w = 78.min(area.width.saturating_sub(4));
    let h = 22.min(area.height.saturating_sub(2));
    let title = t!("Market Scanner ({} contract{:p})", app.scanner.len());
    let Some(inner) = modal_frame(f, area, th, &title, w, h) else {
        return;
    };
    if inner.height < 5 || inner.width < 30 {
        return;
    }

    let rows = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .split(inner);

    let mut tabs = Vec::new();
    for (k, t) in SCANNER_TABS.iter().enumerate() {
        let st = if *t == tab {
            th.tag(th.accent)
        } else {
            th.text(th.dim)
        };
        tabs.push(s(format!(" {}: {} ", k + 1, t.label()), st));
        tabs.push(s("  ", th.text(th.muted)));
    }
    draw_line(f, tabs, rows[0]);
    f.buffer_mut().set_string(
        rows[1].x,
        rows[1].y,
        "─".repeat(rows[1].width as usize),
        th.text(th.rule),
    );
    draw_line(
        f,
        vec![s(
            format!(
                "   {:<12} {:>12} {:>10} {:>13} {:>10}",
                t!("Symbol"),
                t!("Price"),
                t!("24h %"),
                t!("Volume(USDT)"),
                t!("Funding")
            ),
            th.text(th.muted),
        )],
        rows[2],
    );

    let sorted = app.sorted_scanner(tab);
    if sorted.is_empty() {
        draw_line(
            f,
            vec![s(
                t!("{} Fetching market data…", spinner(now_ms())),
                th.text(th.accent),
            )],
            rows[3],
        );
    } else {
        let list_h = rows[3].height as usize;
        let sel = cursor.min(sorted.len().saturating_sub(1));
        let scroll = sel.saturating_sub(list_h.saturating_sub(1));
        let lines: Vec<Line> = sorted
            .iter()
            .skip(scroll)
            .take(list_h)
            .enumerate()
            .map(|(k, row)| {
                let idx = scroll + k;
                let is_sel = idx == sel;
                let bg = if is_sel { th.sel_bg } else { th.bg };
                let pcol = if row.chg_pct >= 0.0 { th.up } else { th.down };
                let fr_txt = row.funding.map_or_else(
                    || "–".to_string(),
                    |fr| {
                        format!(
                            "{}{:.3}%",
                            if fr >= 0.0 { "+" } else { "-" },
                            fr.abs() * 100.0
                        )
                    },
                );
                let fr_col = row
                    .funding
                    .map_or(th.muted, |fr| if fr >= 0.0 { th.up } else { th.down });
                let star = if app.symbol_index(&row.pair).is_some() {
                    "★"
                } else {
                    " "
                };
                Line::from(vec![
                    s(
                        if is_sel { "▸" } else { " " },
                        Style::new().fg(th.accent).bg(bg),
                    ),
                    s(format!("{star} "), Style::new().fg(th.accent).bg(bg)),
                    s(
                        format!("{} ", fit(&row.pair, 12)),
                        Style::new()
                            .fg(if is_sel { th.accent } else { th.fg })
                            .bg(bg)
                            .add_modifier(Modifier::BOLD),
                    ),
                    s(
                        format!("{:>12} ", fmt_price(row.price, row.decimals)),
                        Style::new().fg(th.fg).bg(bg),
                    ),
                    s(
                        format!("{:>10} ", fmt_pct(row.chg_pct)),
                        Style::new().fg(pcol).bg(bg).add_modifier(Modifier::BOLD),
                    ),
                    s(
                        format!("{:>13} ", fmt_vol(row.qvol)),
                        Style::new().fg(th.dim).bg(bg),
                    ),
                    s(format!("{fr_txt:>10}"), Style::new().fg(fr_col).bg(bg)),
                ])
            })
            .collect();
        f.render_widget(Paragraph::new(lines), rows[3]);
    }

    draw_line(
        f,
        vec![s(
            t!("↑↓: select · ←→/1-4: tab · Enter: open chart · r: refresh · Esc: close"),
            th.text(th.muted),
        )],
        rows[4],
    );
}
