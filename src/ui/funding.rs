//! Funding History and Market Breadth window (`N`).

use super::layout::cell;
use super::layout::draw_line;
use super::layout::draw_line_right;
use super::layout::line_rect;
use super::layout::modal_frame;
use super::layout::s;
use super::layout::spinner;
use chrono::{Local, TimeZone};

use ratatui::Frame;

use ratatui::layout::Rect;

use ratatui::style::Style;

use crate::app::{App, fmt_pct, now_ms};
use crate::t;

use crate::theme::Theme;

// ---- Funding History & Market Breadth (N) ----------------------------------------------

pub(super) fn render_funding_modal(f: &mut Frame, app: &App, th: &Theme, area: Rect) {
    let w = 92.min(area.width.saturating_sub(4));
    let h = 26.min(area.height.saturating_sub(2));
    let title = t!("Funding History & Market Breadth · {}", app.info().pair);
    let Some(inner) = modal_frame(f, area, th, &title, w, h) else {
        return;
    };
    if inner.height < 8 || inner.width < 40 {
        return;
    }
    let muted = th.text(th.muted);

    // Market breadth: advancing/declining counts and average funding from the scanner snapshot
    let (up_n, down_n, avg_f) = app.market_breadth();
    if up_n + down_n == 0 {
        draw_line(
            f,
            vec![s(
                t!("{} Fetching market data…", spinner(now_ms())),
                th.text(th.accent),
            )],
            line_rect(inner, 0),
        );
    } else {
        let total = (up_n + down_n) as f64;
        // Leave room at both ends for the advancing/declining counts
        let bar_w = inner.width.saturating_sub(14) as usize;
        let up_w = if up_n == 0 {
            0
        } else if down_n == 0 {
            bar_w
        } else {
            ((up_n as f64 / total) * bar_w as f64)
                .round()
                .clamp(1.0, (bar_w - 1).max(1) as f64) as usize
        };
        let mut bar = vec![
            s(format!("{up_n:>5} "), th.strong(th.up)),
            s("▲".repeat(up_w), th.text(th.up)),
        ];
        bar.push(s("▼".repeat(bar_w - up_w), th.text(th.down)));
        bar.push(s(format!(" {down_n:<5}"), th.strong(th.down)));
        draw_line(f, bar, line_rect(inner, 0));
        let fc = if avg_f >= 0.0 { th.up } else { th.down };
        draw_line(
            f,
            vec![
                s(t!("Up "), muted),
                s(
                    format!("{:.1}%", up_n as f64 / total * 100.0),
                    th.text(th.up),
                ),
                s(t!(" · Down "), muted),
                s(
                    format!("{:.1}%", down_n as f64 / total * 100.0),
                    th.text(th.down),
                ),
                s(t!(" · Avg funding (8s) "), muted),
                s(
                    format!(
                        "{}{:.4}%",
                        if avg_f >= 0.0 { "+" } else { "-" },
                        avg_f.abs() * 100.0
                    ),
                    th.text(fc),
                ),
                s(t!(" · {} contract{:p}", up_n + down_n), th.text(th.muted)),
            ],
            line_rect(inner, 1),
        );
    }
    f.buffer_mut().set_string(
        inner.x,
        inner.y + 2,
        "─".repeat(inner.width as usize),
        th.text(th.rule),
    );

    let hist = &app.meta().funding_hist;
    let body_top = 3u16;
    if hist.is_empty() {
        draw_line(
            f,
            vec![s(
                t!("{} Fetching funding history…", spinner(now_ms())),
                th.text(th.accent),
            )],
            line_rect(inner, body_top),
        );
        draw_line(
            f,
            vec![s(t!("r: refresh · N/Esc: close"), th.text(th.muted))],
            line_rect(inner, inner.height - 1),
        );
        return;
    }

    let n = hist.len();
    let max_abs = hist
        .iter()
        .map(|p| p.rate.abs())
        .fold(0.0, f64::max)
        .max(1e-9);
    let chart_h = inner.height.saturating_sub(body_top + 6);
    if chart_h >= 3 {
        let half = chart_h / 2;
        let base = inner.y + body_top + half;
        let cols = inner.width.saturating_sub(2) as usize;
        for x in inner.x..inner.x + cols as u16 {
            cell(f, x, base, "┄", th.text(th.faint));
        }
        // Each period gets one column; when there are fewer periods than columns, adjacent
        // columns widen
        for c in 0..cols {
            let k = c * n / cols.max(1);
            let p = hist[k.min(n - 1)];
            let h = ((p.rate.abs() / max_abs) * (half - 1) as f64).round() as u16;
            let x = inner.x + 1 + c as u16;
            // The fill alternates so adjacent periods do not blend together
            let sym = if k.is_multiple_of(2) { "█" } else { "▓" };
            for r in 1..=h {
                let (y, st) = if p.rate >= 0.0 {
                    (base - r, th.up)
                } else {
                    (base + r, th.down)
                };
                cell(f, x, y, sym, Style::new().fg(st));
            }
        }
        draw_line(
            f,
            vec![s(fmt_day(hist[0].ts), muted)],
            line_rect(inner, body_top),
        );
        draw_line_right(
            f,
            vec![s(fmt_day(hist[n - 1].ts), muted)],
            line_rect(inner, body_top),
        );
    }

    let sum: f64 = hist.iter().map(|p| p.rate).sum();
    let sc = if sum >= 0.0 { th.up } else { th.down };
    let days = n as f64 * 8.0 / 24.0;
    let annual = if days > 0.0 {
        sum / days * 365.0 * 100.0
    } else {
        0.0
    };
    let y_line = body_top + chart_h;
    draw_line(
        f,
        vec![
            s(
                t!(
                    "Last {} period{:p} (~{} days) total ",
                    n,
                    days.round() as u32
                ),
                muted,
            ),
            s(fmt_pct(sum * 100.0), th.strong(sc)),
            // Scale: magnitude of the value at the top/bottom of the chart
            s(t!(" · peak ±{:.4}%", max_abs * 100.0), muted),
            s(t!(" · annual cost (long) ≈ "), muted),
            s(
                format!("{}{:.1}%", if sum >= 0.0 { "+" } else { "-" }, annual.abs()),
                th.text(if sum >= 0.0 { th.down } else { th.up }),
            ),
        ],
        line_rect(inner, y_line),
    );
    // The 4 newest periods, newest at the top; rows that do not fit the window are skipped
    let rows_left = (inner.height.saturating_sub(1)).saturating_sub(y_line + 1);
    for (k, p) in hist.iter().rev().take(rows_left as usize).enumerate() {
        let c = if p.rate >= 0.0 { th.up } else { th.down };
        draw_line(
            f,
            vec![
                s(format!("  {}  ", fmt_day(p.ts)), muted),
                s(
                    format!(
                        "{}{:.4}%",
                        if p.rate >= 0.0 { "+" } else { "-" },
                        p.rate.abs() * 100.0
                    ),
                    th.text(c),
                ),
                s(
                    t!(
                        "   (annual ≈ {}{:.1}%)",
                        if p.rate >= 0.0 { "+" } else { "-" },
                        p.rate.abs() * 3.0 * 365.0 * 100.0
                    ),
                    th.text(th.muted),
                ),
            ],
            line_rect(inner, y_line + 1 + k as u16),
        );
    }
    draw_line(
        f,
        vec![s(t!("r: refresh · N/Esc: close"), th.text(th.muted))],
        line_rect(inner, inner.height - 1),
    );
}

/// Local time in `dd.mm hh:mm` format
fn fmt_day(ms: i64) -> String {
    Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|d| d.format(crate::app::date_time_pattern()).to_string())
        .unwrap_or_default()
}
