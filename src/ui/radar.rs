//! Anomaly Radar window (`R`).

use super::layout::draw_line;
use super::layout::line_rect;
use super::layout::modal_frame;
use super::layout::s;
use super::layout::spinner;

use ratatui::Frame;

use ratatui::layout::Rect;

use ratatui::style::{Modifier, Style};

use ratatui::text::Line;

use ratatui::widgets::Paragraph;

use crate::app::{App, fmt_pct, fmt_price, fmt_vol, now_ms};
use crate::t;

use crate::theme::Theme;

// ---- Anomaly Radar (R) -------------------------------------------------------------------

pub(super) fn render_radar_modal(f: &mut Frame, app: &App, th: &Theme, area: Rect, cursor: usize) {
    let w = 84.min(area.width.saturating_sub(4));
    // Height follows the row count: avoid a huge empty box when few coins are listed
    let want = (app.radar.len().clamp(1, 14) as u16 + 8).max(10);
    let h = want.min(area.height.saturating_sub(2));
    let Some(inner) = modal_frame(f, area, th, t!("Anomaly Radar · Sudden Moves"), w, h) else {
        return;
    };
    if inner.height < 6 || inner.width < 40 {
        return;
    }
    let muted = th.text(th.muted);
    let fresh = now_ms() - app.scanner_updated < 60_000;
    let live = fresh && app.radar.iter().any(|e| e.live);

    let status = if app.radar.is_empty() {
        s(
            t!("{} Scanning market…", spinner(now_ms())),
            th.strong(th.accent),
        )
    } else if live {
        let interval = app.radar[0].interval_s.max(1);
        s(
            t!(
                "Live: {} coin{:p} moving ≥ {:.1}%/min within the last {}s",
                app.radar.len(),
                crate::app::App::RADAR_MIN_SPEED_PCT_PER_MIN,
                interval
            ),
            th.strong(th.up),
        )
    } else {
        s(
            t!("Top 24h movers — waiting for a snapshot for live speed").to_string(),
            th.text(th.muted),
        )
    };
    draw_line(f, vec![status], line_rect(inner, 0));
    draw_line(
        f,
        vec![s(
            format!(
                "  {:<9} {:>12} {:>9} {:>10} {:>8} {:>11}",
                t!("Symbol"),
                t!("Price"),
                t!("Move"),
                t!("Speed"),
                t!("24h"),
                t!("Volume")
            ),
            muted,
        )],
        line_rect(inner, 1),
    );

    let sel = cursor.min(app.radar.len().saturating_sub(1));
    let rows: Vec<Line> = app
        .radar
        .iter()
        .enumerate()
        .take((inner.height as usize).saturating_sub(3))
        .map(|(k, e)| {
            let is_sel = k == sel;
            let bg = if is_sel { th.sel_bg } else { th.bg };
            let mc = if e.move_pct >= 0.0 { th.up } else { th.down };
            let speed = if e.live {
                format!(
                    "{}{:.2}",
                    if e.speed_per_min >= 0.0 { "+" } else { "-" },
                    e.speed_per_min.abs()
                )
            } else {
                "–".to_string()
            };
            Line::from(vec![
                s(
                    if is_sel { "▸ " } else { "  " },
                    Style::new().fg(th.accent).bg(bg),
                ),
                s(
                    format!("{:<9} ", e.label),
                    Style::new().fg(th.fg).bg(bg).add_modifier(Modifier::BOLD),
                ),
                s(
                    format!("{:>12} ", fmt_price(e.price, e.decimals)),
                    Style::new().fg(th.fg).bg(bg),
                ),
                s(
                    format!("{:>9} ", fmt_pct(e.move_pct)),
                    Style::new().fg(mc).bg(bg).add_modifier(Modifier::BOLD),
                ),
                s(format!("{speed:>10} "), Style::new().fg(mc).bg(bg)),
                s(
                    format!("{:>8} ", fmt_pct(e.chg_24h)),
                    Style::new()
                        .fg(if e.chg_24h >= 0.0 { th.up } else { th.down })
                        .bg(bg),
                ),
                s(
                    format!("{:>11}", fmt_vol(e.qvol)),
                    Style::new().fg(th.dim).bg(bg),
                ),
            ])
        })
        .collect();
    f.render_widget(Paragraph::new(rows), line_rect(inner, 2));
    draw_line(
        f,
        vec![s(
            t!("↑↓: select · Enter: chart · r: refresh · Esc: close"),
            muted,
        )],
        line_rect(inner, inner.height - 1),
    );
}
