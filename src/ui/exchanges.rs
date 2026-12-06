//! Multi-Exchange / Funding Arbitrage window (`X`).

use super::layout::modal_frame;
use super::layout::s;
use super::layout::spinner;

use ratatui::Frame;

use ratatui::layout::Rect;

use ratatui::text::Line;

use ratatui::widgets::Paragraph;

use crate::app::{App, fmt_price, now_ms};
use crate::t;

use crate::theme::Theme;

// ---- Multi-Exchange Comparison & Funding Arbitrage (X) -----------------------------------

pub(super) fn render_exchanges_modal(f: &mut Frame, app: &App, th: &Theme, area: Rect) {
    let w = 74.min(area.width.saturating_sub(4));
    let h = 14.min(area.height.saturating_sub(2));
    let pair = &app.info().pair;
    let dec = app.decimals();
    let title = t!("Multi-Exchange & Funding Arbitrage · {}", pair);
    let Some(inner) = modal_frame(f, area, th, &title, w, h) else {
        return;
    };
    if inner.height < 6 {
        return;
    }

    let tk = app.ticker();
    let ex = &app.meta().exchanges;
    let bn_p = tk.ready().then_some(tk.price);
    let bn_f = tk.funding;

    let rows_data: [(&str, Option<f64>, Option<f64>); 3] = [
        ("Binance", bn_p, bn_f),
        ("Bybit", ex.bybit_price, ex.bybit_funding),
        ("OKX", ex.okx_price, ex.okx_funding),
    ];

    let mut lines = vec![
        Line::from(s(
            format!(
                " {:<10} {:>12} {:>12} {:>11} {:>11}",
                t!("Exchange"),
                t!("Price"),
                t!("Diff (bp)"),
                t!("Fund (8s)"),
                t!("Annual APR")
            ),
            th.text(th.muted),
        )),
        Line::from(s("─".repeat(inner.width as usize), th.text(th.rule))),
    ];

    for (name, px, fr) in rows_data {
        let p_txt = px.map_or_else(|| "…".to_string(), |p| fmt_price(p, dec));
        let bp_txt = match (px, bn_p) {
            (Some(p), Some(b)) if b > 0.0 => format!("{:+.2} bp", (p - b) / b * 10_000.0),
            _ => "–".to_string(),
        };
        let fr_txt = fr.map_or_else(
            || "…".to_string(),
            |r| {
                format!(
                    "{}{:.4}%",
                    if r >= 0.0 { "+" } else { "-" },
                    r.abs() * 100.0
                )
            },
        );
        let apr_txt = fr.map_or_else(
            || "…".to_string(),
            |r| format!("{:+.1}%", r * 3.0 * 365.0 * 100.0),
        );
        let fc = fr.map_or(th.muted, |r| if r >= 0.0 { th.up } else { th.down });
        lines.push(Line::from(vec![
            s(format!(" {name:<10} "), th.strong(th.fg)),
            s(format!("{p_txt:>12} "), th.text(th.fg)),
            s(format!("{bp_txt:>12} "), th.text(th.dim)),
            s(format!("{fr_txt:>11} "), th.strong(fc)),
            s(format!("{apr_txt:>11}"), th.text(fc)),
        ]));
    }

    lines.push(Line::from(s(
        "─".repeat(inner.width as usize),
        th.text(th.rule),
    )));
    // Best funding arbitrage pair
    let funded: Vec<(&str, f64)> = rows_data
        .iter()
        .filter_map(|(n, _, f)| f.map(|v| (*n, v)))
        .collect();
    if funded.len() >= 2
        && let (Some(min), Some(max)) = (
            funded.iter().min_by(|a, b| a.1.total_cmp(&b.1)),
            funded.iter().max_by(|a, b| a.1.total_cmp(&b.1)),
        )
    {
        let spread_apr = (max.1 - min.1) * 3.0 * 365.0 * 100.0;
        lines.push(Line::from(vec![
            s(t!("Arbitrage: "), th.text(th.muted)),
            s(
                t!(
                    "Long {} / Short {}  →  annual +{:.2}% APR",
                    min.0,
                    max.0,
                    spread_apr
                ),
                th.strong(th.accent),
            ),
        ]));
    } else {
        lines.push(Line::from(s(
            t!("{} Fetching Bybit / OKX data…", spinner(now_ms())),
            th.text(th.muted),
        )));
    }
    lines.push(Line::from(s(
        t!("r: refresh · Esc: close"),
        th.text(th.muted),
    )));
    f.render_widget(Paragraph::new(lines), inner);
}
