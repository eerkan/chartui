//! Portfolio Summary window (`O`): local tracking positions and a read-only live account.

use super::layout::draw_line;
use super::layout::fit;
use super::layout::fmt_hms;
use super::layout::line_rect;
use super::layout::modal_frame;
use super::layout::s;
use super::layout::spinner;

use ratatui::Frame;

use ratatui::layout::Rect;

use ratatui::style::{Modifier, Style};

use ratatui::text::Line;

use ratatui::widgets::{Paragraph, Wrap};

use std::fmt::Write as _;

use crate::app::{App, Side, fmt_pct, fmt_price, fmt_qty, fmt_vol, now_ms};
use crate::t;

use crate::theme::Theme;

// ---- Portfolio Summary (O) -------------------------------------------------------------------

pub(super) fn render_portfolio_modal(
    f: &mut Frame,
    app: &App,
    th: &Theme,
    area: Rect,
    cursor: usize,
) {
    let w = 92.min(area.width.saturating_sub(4));
    let h = 28.min(area.height.saturating_sub(2));
    let Some(inner) = modal_frame(f, area, th, t!("Local Portfolio Summary"), w, h) else {
        return;
    };
    if inner.height < 5 || inner.width < 30 {
        return;
    }
    let muted = th.text(th.muted);
    let keys = crate::binance::api_keys().is_some();
    // On a narrow terminal the symbol column shrinks so the rightmost ROE column stays on
    // screen (row = 2 markers + symbol + 1 space + 60 columns for the rest)
    let sym_w = usize::from(inner.width.saturating_sub(63).clamp(7, 12));
    let live_n = match (&app.live_account, keys) {
        (Some(a), _) if a.error.is_some() => 0,
        (Some(a), _) => (a.positions.len() as u16).min(5),
        (None, _) => 0,
    };
    // Fixed rows: total + line + live account row (+ header) + hint
    let fixed = 1 + 1 + 1 + u16::from(live_n > 0) + live_n + 1;
    let local_h = (inner.height.saturating_sub(2 + fixed)).clamp(1, 5);
    let mut row: u16 = 0;

    draw_line(
        f,
        vec![s(
            format!(
                "  {:<sym_w$} {:<6} {:>10} {:>10} {:>9} {:>11} {:>9}",
                t!("Symbol"),
                t!("Side"),
                t!("Entry"),
                t!("Mark"),
                t!("Margin"),
                "PnL ($)",
                "ROE"
            ),
            th.text(th.muted),
        )],
        line_rect(inner, row),
    );
    row += 1;
    f.buffer_mut().set_string(
        inner.x,
        inner.y + row,
        "─".repeat(inner.width as usize),
        th.text(th.rule),
    );
    row += 1;

    let local_top = row;
    if app.positions.is_empty() {
        draw_line(
            f,
            vec![s(
                t!("No open local positions — press P to add one."),
                th.text(th.muted),
            )],
            line_rect(inner, row),
        );
    }
    let sel = cursor.min(app.positions.len().saturating_sub(1));
    // The list scrolls: the selection always stays visible; a hidden position cannot be
    // deleted with `d`
    let scroll = sel.saturating_sub(local_h as usize - 1);
    let mut tot_margin = 0.0;
    let mut tot_pnl = 0.0;
    for (k, p) in app.positions.iter().enumerate() {
        let sym_i = app.symbol_index(&p.symbol);
        let dec = sym_i.map_or(2, |i| app.symbols[i].decimals);
        let mark = sym_i
            .and_then(|i| app.tickers[i].ready().then_some(app.tickers[i].price))
            .unwrap_or(p.entry);
        let margin = p.margin();
        let pnl = p.pnl(mark);
        // The total row also covers positions not visible on screen
        tot_margin += margin;
        tot_pnl += pnl;
        let Some(row_k) = k.checked_sub(scroll).filter(|r| *r < local_h as usize) else {
            continue;
        };
        let is_sel = k == sel;
        let bg = if is_sel { th.sel_bg } else { th.bg };
        let roe = p.roe_pct(mark);
        let sc = if p.side == Side::Long { th.up } else { th.down };
        let pc = if pnl >= 0.0 { th.up } else { th.down };
        let sign = if pnl >= 0.0 { "+" } else { "-" };
        let side = format!(
            "{} {:.0}x",
            if p.side == Side::Long { "L" } else { "S" },
            p.leverage
        );
        draw_line(
            f,
            vec![
                s(
                    if is_sel { "▸ " } else { "  " },
                    Style::new().fg(th.accent).bg(bg),
                ),
                s(
                    format!("{:<sym_w$} ", fit(&p.symbol, sym_w)),
                    Style::new().fg(th.fg).bg(bg).add_modifier(Modifier::BOLD),
                ),
                s(format!("{side:<6} "), Style::new().fg(sc).bg(bg)),
                s(
                    format!("{:>10} ", fmt_price(p.entry, dec)),
                    Style::new().fg(th.dim).bg(bg),
                ),
                s(
                    format!("{:>10} ", fmt_price(mark, dec)),
                    Style::new().fg(th.fg).bg(bg),
                ),
                s(
                    format!("{:>9} ", format!("${}", fmt_vol(margin))),
                    Style::new().fg(th.dim).bg(bg),
                ),
                s(
                    format!("{:>11} ", format!("{sign}${}", fmt_vol(pnl.abs()))),
                    Style::new().fg(pc).bg(bg).add_modifier(Modifier::BOLD),
                ),
                s(format!("{:>9}", fmt_pct(roe)), Style::new().fg(pc).bg(bg)),
            ],
            line_rect(inner, local_top + row_k as u16),
        );
    }
    row = local_top + local_h;
    if row >= inner.height {
        return;
    }

    let tot_roe = if tot_margin > 0.0 {
        tot_pnl / tot_margin * 100.0
    } else {
        0.0
    };
    let pc = if tot_pnl >= 0.0 { th.up } else { th.down };
    let sign = if tot_pnl >= 0.0 { "+" } else { "-" };
    draw_line(
        f,
        vec![
            s(t!("Total Margin: "), th.text(th.muted)),
            s(format!("${}   ", fmt_vol(tot_margin)), th.strong(th.fg)),
            s(t!("Total PnL: "), th.text(th.muted)),
            s(
                format!("{sign}${} ({})", fmt_vol(tot_pnl.abs()), fmt_pct(tot_roe)),
                th.strong(pc),
            ),
        ],
        line_rect(inner, row),
    );
    row += 1;
    if row >= inner.height {
        return;
    }
    f.buffer_mut().set_string(
        inner.x,
        inner.y + row,
        "─".repeat(inner.width as usize),
        th.text(th.rule),
    );
    row += 1;
    if row >= inner.height {
        return;
    }

    // Live account (read-only): queried only when a key is set in the environment variable
    let live = match (&app.live_account, keys) {
        (Some(a), _) if a.error.is_some() => vec![
            s(t!("Live account unreadable: "), th.text(th.down)),
            s(a.error.clone().unwrap_or_default(), th.text(th.muted)),
            s(t!("  ·  y: retry"), th.text(th.muted)),
        ],
        (Some(a), _) => {
            let upc = if a.unrealized_pnl >= 0.0 {
                th.up
            } else {
                th.down
            };
            let sign = if a.unrealized_pnl >= 0.0 { "+" } else { "-" };
            let pct = if a.wallet_balance > 0.0 {
                a.unrealized_pnl / a.wallet_balance * 100.0
            } else {
                0.0
            };
            vec![
                s(t!("Live Account (read-only)  "), th.strong(th.accent)),
                s(t!("Wallet "), muted),
                s(format!("${}", fmt_vol(a.wallet_balance)), th.strong(th.fg)),
                s("  PnL ", muted),
                s(
                    format!(
                        "{sign}${} ({})",
                        fmt_vol(a.unrealized_pnl.abs()),
                        fmt_pct(pct)
                    ),
                    th.strong(upc),
                ),
                s(t!("  {} position{:p}  ", a.positions.len()), muted),
                s(fmt_hms(a.updated), th.text(th.muted)),
            ]
        }
        (None, true) => vec![
            s(format!("{} ", spinner(now_ms())), th.strong(th.accent)),
            s(t!("Reading live account…"), th.text(th.muted)),
        ],
        (None, false) => vec![
            s(t!("Live account (read-only): off · "), muted),
            s("CHARTUI_API_KEY + CHARTUI_API_SECRET", th.text(th.dim)),
            s(t!(" to enable"), muted),
        ],
    };
    let live_rect = line_rect(inner, row);
    f.render_widget(
        Paragraph::new(Line::from(live)).wrap(Wrap { trim: false }),
        live_rect,
    );
    if live_n > 0 && row + 1 < inner.height {
        draw_line(
            f,
            vec![s(
                format!(
                    "  {:<sym_w$} {:<6} {:>10} {:>10} {:>9} {:>11}",
                    t!("Live"),
                    t!("Side"),
                    t!("Entry"),
                    t!("Sign"),
                    t!("Size"),
                    "PnL ($)"
                ),
                th.text(th.muted),
            )],
            line_rect(inner, row + 1),
        );
        if let Some(a) = &app.live_account {
            for (k, p) in a.positions.iter().enumerate().take(live_n as usize) {
                let dec = app
                    .symbol_index(&p.symbol)
                    .map_or(2, |i| app.symbols[i].decimals);
                let sc = if p.side == Side::Long { th.up } else { th.down };
                let pc = if p.pnl >= 0.0 { th.up } else { th.down };
                let sign = if p.pnl >= 0.0 { "+" } else { "-" };
                let side = format!(
                    "{} {:.0}x",
                    if p.side == Side::Long { "L" } else { "S" },
                    p.leverage
                );
                draw_line(
                    f,
                    vec![
                        s("  ", th.text(th.muted)),
                        s(
                            format!("{:<sym_w$} ", fit(&p.symbol, sym_w)),
                            th.strong(th.fg),
                        ),
                        s(format!("{side:<6} "), th.text(sc)),
                        s(format!("{:>10} ", fmt_price(p.entry, dec)), th.text(th.dim)),
                        s(format!("{:>10} ", fmt_price(p.mark, dec)), th.text(th.fg)),
                        s(format!("{:>9} ", fmt_qty(p.qty)), th.text(th.fg)),
                        s(
                            format!("{:>11}", format!("{sign}${}", fmt_vol(p.pnl.abs()))),
                            th.strong(pc),
                        ),
                    ],
                    line_rect(inner, row + 2 + k as u16),
                );
            }
        }
    }
    row += 1 + u16::from(live_n > 0) + live_n;
    if row >= inner.height {
        return;
    }
    // Hints are separated from the table by one blank row (when space allows)
    if row + 1 < inner.height {
        row += 1;
    }
    let mut hint = if keys {
        t!("↑↓: select · Enter: go to symbol · d: delete · y: refresh account · Esc: close")
    } else {
        t!("↑↓: select · Enter: go to symbol · d: delete · Esc: close")
    }
    .to_string();
    // The position indicator is shown when the list can scroll
    if app.positions.len() > local_h as usize {
        let _ = write!(hint, " · {}/{}", sel + 1, app.positions.len());
    }
    draw_line(f, vec![s(hint, th.text(th.muted))], line_rect(inner, row));
}
