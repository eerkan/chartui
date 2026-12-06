//! Correlation matrix window (`K`).

use super::layout::modal_frame;
use super::layout::s;

use ratatui::Frame;

use ratatui::layout::Rect;

use ratatui::text::Line;

use ratatui::widgets::Paragraph;

use crate::app::{App, TF_1M};
use crate::t;

use crate::indicators::correlation;

use crate::theme::Theme;

// ---- Korelasyon Matrisi (K) --------------------------------------------------------------

pub(super) fn render_correlation_modal(f: &mut Frame, app: &App, th: &Theme, area: Rect) {
    let n = app.symbols.len().min(8);
    let w = (14 + n as u16 * 8).clamp(44, area.width.saturating_sub(4));
    let h = (n as u16 + 7).min(area.height.saturating_sub(2));
    let Some(inner) = modal_frame(f, area, th, t!("Correlation Matrix (1m Returns)"), w, h) else {
        return;
    };
    if inner.height < 4 {
        return;
    }

    let closes: Vec<Vec<f64>> = (0..n)
        .map(|i| {
            app.series(i, TF_1M)
                .map(|s| {
                    s.candles
                        .iter()
                        .rev()
                        .take(120)
                        .rev()
                        .map(|c| c.close)
                        .collect()
                })
                .unwrap_or_default()
        })
        .collect();

    let mut lines = Vec::new();
    let mut hdr = vec![s(format!("{:<8}", ""), th.text(th.muted))];
    for i in 0..n {
        hdr.push(s(
            format!("{:>7} ", app.symbols[i].label),
            th.strong(th.accent),
        ));
    }
    lines.push(Line::from(hdr));

    for i in 0..n {
        let mut row = vec![s(format!("{:<8}", app.symbols[i].label), th.strong(th.fg))];
        for j in 0..n {
            if i == j {
                row.push(s(format!("{:>7} ", "1.00"), th.text(th.muted)));
            } else if let Some(r) = correlation(&closes[i], &closes[j]) {
                let col = if r >= 0.7 {
                    th.up
                } else if r >= 0.3 {
                    th.dim
                } else if r <= -0.3 {
                    th.down
                } else {
                    th.muted
                };
                row.push(s(format!("{r:>+7.2} "), th.strong(col)));
            } else {
                row.push(s(format!("{:>7} ", "…"), th.text(th.faint)));
            }
        }
        lines.push(Line::from(row));
    }
    lines.push(Line::from(s("", th.text(th.muted))));
    lines.push(Line::from(s(t!("Esc: close"), th.text(th.muted))));
    f.render_widget(Paragraph::new(lines), inner);
}
