//! Indicator Period Settings window (`I`).

use super::layout::modal_frame;
use super::layout::s;

use ratatui::Frame;

use ratatui::layout::Rect;

use ratatui::style::{Modifier, Style};

use ratatui::text::Line;

use ratatui::widgets::Paragraph;

use crate::t;
use crate::theme::Theme;

// ---- In-App Indicator Settings (I) --------------------------------------------------

pub(super) fn render_ind_settings_modal(
    f: &mut Frame,
    th: &Theme,
    area: Rect,
    fields: &[String; 11],
    active: usize,
) {
    let w = 52.min(area.width.saturating_sub(4));
    let h = 17.min(area.height.saturating_sub(2));
    let Some(inner) = modal_frame(f, area, th, t!("Indicator Period Settings"), w, h) else {
        return;
    };
    if inner.height < 6 {
        return;
    }

    let labels = [
        "SMA 1",
        "SMA 2",
        "SMA 3",
        "EMA 1",
        "EMA 2",
        "EMA 3",
        t!("Bollinger Period"),
        t!("Bollinger Mult"),
        t!("RSI Period"),
        t!("Supertrend Period"),
        t!("Supertrend Mult"),
    ];
    let mut lines = Vec::new();
    for (i, lbl) in labels.iter().enumerate() {
        let is_a = i == active;
        let bg = if is_a { th.sel_bg } else { th.bg };
        lines.push(Line::from(vec![
            s(
                if is_a { "▸ " } else { "  " },
                Style::new().fg(th.accent).bg(bg),
            ),
            s(
                format!("{lbl:<20}"),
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
        t!("Enter: apply · d: defaults · Esc: cancel"),
        th.text(th.muted),
    )));
    f.render_widget(Paragraph::new(lines), inner);
}
