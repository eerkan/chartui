//! Position / R:R Calculator window (`P`).

use super::layout::modal_frame;
use super::layout::s;

use ratatui::Frame;

use ratatui::layout::Rect;

use ratatui::style::{Modifier, Style};

use ratatui::text::Line;

use ratatui::widgets::Paragraph;

use crate::app::{App, Position as TradePos, Side, fmt_price, fmt_qty, fmt_vol};
use crate::t;

use crate::theme::Theme;

// ---- Position / R:R & Risk Calculator (P) -----------------------------------------------

pub(super) fn render_position_modal(
    f: &mut Frame,
    app: &App,
    th: &Theme,
    area: Rect,
    side: Side,
    fields: &[String; 6],
    active: usize,
) {
    let w = 62.min(area.width.saturating_sub(4));
    let h = 17.min(area.height.saturating_sub(2));
    let pair = &app.info().pair;
    let dec = app.decimals();
    let title = t!("Position / R:R Calculator · {}", pair);
    let Some(inner) = modal_frame(f, area, th, &title, w, h) else {
        return;
    };
    if inner.height < 8 {
        return;
    }

    let labels = [
        t!("Entry price"),
        t!("Size (base)"),
        t!("Leverage (x)"),
        t!("Take Profit (TP)"),
        t!("Stop Loss (SL)"),
        t!("Risk Budget ($)"),
    ];
    let mut lines = Vec::new();
    let side_col = if side == Side::Long { th.up } else { th.down };
    lines.push(Line::from(vec![
        s(format!("{:<18}", t!("Side (Space):")), th.text(th.dim)),
        s(format!(" {} ", side.label()), th.tag(side_col)),
    ]));
    for (i, lbl) in labels.iter().enumerate() {
        let is_act = i == active;
        let bg = if is_act { th.sel_bg } else { th.bg };
        lines.push(Line::from(vec![
            s(
                if is_act { "▸ " } else { "  " },
                Style::new().fg(th.accent).bg(bg),
            ),
            s(
                format!("{lbl:<16}"),
                Style::new()
                    .fg(if is_act { th.accent } else { th.dim })
                    .bg(bg),
            ),
            s(
                fields[i].clone(),
                Style::new().fg(th.fg).bg(bg).add_modifier(Modifier::BOLD),
            ),
            s(
                if is_act { "_" } else { "" },
                Style::new().fg(th.accent).bg(bg),
            ),
        ]));
    }

    lines.push(Line::from(s(
        "─".repeat(inner.width as usize),
        th.text(th.rule),
    )));
    let parse = |idx: usize| fields[idx].trim().replace(',', "").parse::<f64>().ok();
    if let (Some(entry), Some(qty), Some(lev)) = (parse(0), parse(1), parse(2))
        && entry > 0.0
        && qty > 0.0
        && lev >= 1.0
    {
        let preview = TradePos {
            symbol: pair.clone(),
            side,
            entry,
            qty,
            leverage: lev,
            tp: parse(3).filter(|v| *v > 0.0),
            sl: parse(4).filter(|v| *v > 0.0),
        };
        let mut row1 = vec![
            s(t!("LIQ "), th.text(th.muted)),
            s(fmt_price(preview.liq_price(), dec), th.strong(th.down)),
        ];
        if let Some(rr) = preview.rr_ratio() {
            row1.push(s(format!("   R:R 1:{rr:.2}"), th.strong(th.accent)));
        }
        if let Some(tp_p) = preview.tp_pnl() {
            row1.push(s(
                format!("   TP +${}", fmt_vol(tp_p.abs())),
                th.text(th.up),
            ));
        }
        if let Some(sl_p) = preview.sl_pnl() {
            row1.push(s(
                format!("   SL -${}", fmt_vol(sl_p.abs())),
                th.text(th.down),
            ));
        }
        lines.push(Line::from(row1));
    }
    if let (Some(entry), Some(sl), Some(risk)) = (parse(0), parse(4), parse(5))
        && let Some(rec) = TradePos::recommended_qty(entry, sl, risk)
    {
        lines.push(Line::from(vec![
            s(t!("Suggested size: "), th.text(th.muted)),
            s(
                format!("{} {} ", fmt_qty(rec), app.info().label),
                th.strong(th.accent),
            ),
            s(t!("(a: apply)"), th.text(th.dim)),
        ]));
    }
    if let Some(a) = app.current_atr() {
        lines.push(Line::from(vec![
            s("ATR(14): ", th.text(th.muted)),
            s(
                t!("{}  ·  for a 1.5× ATR SL ", fmt_price(a, dec)),
                th.text(th.dim),
            ),
            s("s", th.strong(th.accent)),
        ]));
    }
    lines.push(Line::from(s(
        t!("Tab/↑↓: field · Enter: save · d: delete · Esc: cancel"),
        th.text(th.muted),
    )));
    f.render_widget(Paragraph::new(lines), inner);
}
