//! Market Heatmap window (`H`).

use super::layout::draw_line;
use super::layout::modal_frame;
use super::layout::paint;
use super::layout::s;
use super::layout::spinner;

use ratatui::Frame;

use ratatui::layout::Rect;

use ratatui::style::{Modifier, Style};

use crate::app::{App, fmt_pct, fmt_vol, now_ms};
use crate::t;

use crate::theme::Theme;

// ---- Live Market Heatmap (H) -------------------------------------------------------

pub(super) fn render_heatmap_modal(
    f: &mut Frame,
    app: &App,
    th: &Theme,
    area: Rect,
    cursor: usize,
) {
    let w = 88.min(area.width.saturating_sub(4));
    let h = 23.min(area.height.saturating_sub(2));
    let Some(inner) = modal_frame(f, area, th, t!("Market Heatmap (Top 20 by Volume)"), w, h)
    else {
        return;
    };
    if inner.height < 6 || inner.width < 28 {
        return;
    }

    let mut top: Vec<_> = app.scanner.iter().collect();
    top.sort_by(|a, b| b.qvol.total_cmp(&a.qvol));
    top.truncate(20);

    if top.is_empty() {
        draw_line(
            f,
            vec![s(
                t!("{} Fetching heatmap data…", spinner(now_ms())),
                th.text(th.accent),
            )],
            inner,
        );
        return;
    }

    let cols = if inner.width >= 72 { 5 } else { 4 };
    let rows_n = top.len().div_ceil(cols).max(1);
    let sel = cursor.min(top.len().saturating_sub(1));
    let grid_h = inner.height.saturating_sub(2);
    let tile_h = (grid_h / rows_n as u16).max(3);
    let tile_w = (inner.width / cols as u16).max(10);

    for (idx, row) in top.iter().enumerate() {
        let r = idx / cols;
        let c = idx % cols;
        let tx = inner.x + c as u16 * tile_w;
        let ty = inner.y + r as u16 * tile_h;
        if ty + 3 > inner.y + grid_h {
            break;
        }
        let rect = Rect::new(
            tx,
            ty,
            tile_w.saturating_sub(1),
            tile_h.saturating_sub(1).max(2),
        );
        let is_sel = idx == sel;
        let tile_bg = if row.chg_pct >= 4.0 {
            th.up
        } else if row.chg_pct > 0.2 {
            th.up_vol
        } else if row.chg_pct <= -4.0 {
            th.down
        } else if row.chg_pct < -0.2 {
            th.down_vol
        } else {
            th.bar_bg
        };
        let fg_col = if row.chg_pct.abs() >= 4.0 {
            th.tag_fg
        } else {
            th.fg
        };
        paint(f, rect, Style::new().bg(tile_bg).fg(fg_col));
        let prefix = if is_sel { "▸ " } else { " " };
        let l1 = format!("{prefix}{}", row.label);
        let l2 = format!(" {}", fmt_pct(row.chg_pct));
        let title_style = if is_sel {
            th.tag(th.accent)
        } else {
            Style::new()
                .fg(fg_col)
                .bg(tile_bg)
                .add_modifier(Modifier::BOLD)
        };
        draw_line(
            f,
            vec![s(l1, title_style)],
            Rect::new(rect.x, rect.y, rect.width, 1),
        );
        draw_line(
            f,
            vec![s(
                l2,
                Style::new()
                    .fg(fg_col)
                    .bg(tile_bg)
                    .add_modifier(Modifier::BOLD),
            )],
            Rect::new(rect.x, rect.y + 1, rect.width, 1),
        );
        if rect.height >= 3 {
            draw_line(
                f,
                vec![s(
                    format!(" ${}", fmt_vol(row.qvol)),
                    Style::new().fg(fg_col).bg(tile_bg),
                )],
                Rect::new(rect.x, rect.y + 2, rect.width, 1),
            );
        }
    }

    draw_line(
        f,
        vec![s(
            t!("Arrows: select · Enter: open chart · r: refresh · Esc: close"),
            th.text(th.muted),
        )],
        Rect::new(inner.x, inner.bottom().saturating_sub(1), inner.width, 1),
    );
}
