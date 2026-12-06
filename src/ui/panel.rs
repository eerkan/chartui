//! Side panel: order book, buy/sell pressure, and the recent trades tape.

use super::layout::fmt_hms;
use super::layout::pad;
use super::layout::paint;
use super::layout::pct;
use super::layout::s;

use ratatui::Frame;

use ratatui::layout::{Alignment, Rect};

use ratatui::style::{Modifier, Style};

use ratatui::text::{Line, Span};

use ratatui::widgets::Paragraph;

use crate::app::{App, Level, arrow, book_group_mult, fmt_price, fmt_qty, fmt_vol};
use crate::t;

use crate::theme::Theme;

const WHALE_USDT: f64 = 10_000.0;

// ---- Side panel ---------------------------------------------------------------------------

struct Cols {
    x: u16,
    c1: u16,
    c2: u16,
    c3: u16,
}

// ----------------------------------------------------------------------------
impl Cols {
    pub(super) fn new(x: u16, w: u16) -> Self {
        Self {
            x,
            c1: x + pct(w, 32),
            c2: x + pct(w, 66),
            c3: x + w,
        }
    }
    pub(super) fn row(
        &self,
        a: &str,
        b: &str,
        c: &str,
        sa: Style,
        sb: Style,
        sc: Style,
    ) -> Vec<Span<'static>> {
        vec![
            s(pad(a, self.c1 - self.x), sa),
            s(pad(b, self.c2 - self.c1), sb),
            s(pad(c, self.c3 - self.c2), sc),
        ]
    }
}

fn cumulative(levels: &[&Level]) -> Vec<f64> {
    let mut sum = 0.0;
    levels
        .iter()
        .map(|l| {
            sum += l.qty;
            sum
        })
        .collect()
}

fn bar_rect(right: u16, y: u16, frac: f64, max_w: u16) -> Rect {
    let len = (frac.clamp(0.0, 1.0) * max_w as f64).round() as u16;
    Rect::new(right - len, y, len, 1)
}

pub(super) fn render_panel(f: &mut Frame, app: &App, th: &Theme, area: Rect) {
    let x = area.x + 1;
    let w = area.width.saturating_sub(2);
    if w < 26 || area.height < 12 {
        return;
    }
    let cols = Cols::new(x, w);
    let dec = app.decimals();
    let muted = th.text(th.muted);
    let dim = th.text(th.dim);
    let fg = th.text(th.fg);
    let title = |f: &mut Frame, y: u16, text: &str| {
        f.render_widget(
            Paragraph::new(s(text, muted)).alignment(Alignment::Center),
            Rect::new(x, y, w, 1),
        );
    };
    let line = |f: &mut Frame, y: u16, spans: Vec<Span<'static>>| {
        f.render_widget(Paragraph::new(Line::from(spans)), Rect::new(x, y, w, 1));
    };

    let book = app.book();
    let has_imb = book.ready() && area.height >= 16;
    let overhead = 7 + u16::from(has_imb);
    let avail = area.height.saturating_sub(overhead);
    let tape_rows = (avail / 4).clamp(4, 14).min(avail.saturating_sub(8));
    let levels = ((avail - tape_rows) / 2).clamp(3, 20);
    let mut y = area.y;

    let mult = book_group_mult(app.view.book_group);
    let ob_title = if mult > 1 {
        t!("ORDER BOOK [×{}]", mult)
    } else {
        t!("ORDER BOOK").to_string()
    };
    title(f, y, &ob_title);
    y += 1;

    if has_imb && let Some((ratio, _, _)) = book.imbalance(levels as usize) {
        let pct_b = (ratio * 100.0).round() as u16;
        let pct_a = 100u16.saturating_sub(pct_b);
        let lbl_l = t!("B {:2}% ", pct_b);
        let lbl_r = t!(" {:2}% A", pct_a);
        let bar_w = w.saturating_sub((lbl_l.len() + lbl_r.len()) as u16).max(4);
        let b_cols = ((bar_w as f64) * ratio).round().clamp(0.0, bar_w as f64) as u16;
        let a_cols = bar_w.saturating_sub(b_cols);
        line(
            f,
            y,
            vec![
                s(lbl_l, th.strong(th.up)),
                s("█".repeat(b_cols as usize), th.text(th.up)),
                s("█".repeat(a_cols as usize), th.text(th.down)),
                s(lbl_r, th.strong(th.down)),
            ],
        );
        y += 1;
    }

    line(
        f,
        y,
        cols.row(t!("Price"), t!("Size"), t!("Total"), muted, muted, muted),
    );
    y += 1;

    if book.ready() {
        let (agg_bids, agg_asks) = book.aggregated(dec, app.view.book_group);
        let asks: Vec<&Level> = agg_asks.iter().take(levels as usize).collect();
        let bids: Vec<&Level> = agg_bids.iter().take(levels as usize).collect();
        let ask_cum = cumulative(&asks);
        let bid_cum = cumulative(&bids);
        let max_cum = ask_cum
            .last()
            .copied()
            .unwrap_or(0.0)
            .max(bid_cum.last().copied().unwrap_or(0.0))
            .max(f64::EPSILON);

        let ask_avg = if asks.is_empty() {
            f64::MAX
        } else {
            ask_cum.last().copied().unwrap_or(0.0) / asks.len() as f64
        };
        let bid_avg = if bids.is_empty() {
            f64::MAX
        } else {
            bid_cum.last().copied().unwrap_or(0.0) / bids.len() as f64
        };

        for (k, l) in asks.iter().enumerate().rev() {
            let wall = l.qty >= ask_avg * 3.0;
            paint(
                f,
                bar_rect(cols.c3, y, ask_cum[k] / max_cum, w),
                Style::new().bg(th.down_vol),
            );
            let qty_txt = if wall {
                format!("◆ {}", fmt_qty(l.qty))
            } else {
                fmt_qty(l.qty)
            };
            line(
                f,
                y,
                cols.row(
                    &fmt_price(l.price, dec),
                    &qty_txt,
                    &fmt_qty(ask_cum[k]),
                    if wall {
                        th.strong(th.down)
                    } else {
                        th.text(th.down)
                    },
                    if wall { th.strong(th.accent) } else { fg },
                    dim,
                ),
            );
            y += 1;
        }

        if let (Some(bid), Some(ask)) = (book.best_bid(), book.best_ask()) {
            let spread = ask.price - bid.price;
            let bps = if ask.price > 0.0 {
                spread / ask.price * 10_000.0
            } else {
                0.0
            };
            line(
                f,
                y,
                vec![
                    s(fmt_price(bid.price, dec), th.strong(th.up)),
                    s(" / ", muted),
                    s(fmt_price(ask.price, dec), th.strong(th.down)),
                    s(
                        format!(" · {} ({bps:.2} bp)", fmt_price(spread, dec)),
                        muted,
                    ),
                ],
            );
        }
        y += 1;

        for (k, l) in bids.iter().enumerate() {
            let wall = l.qty >= bid_avg * 3.0;
            paint(
                f,
                bar_rect(cols.c3, y, bid_cum[k] / max_cum, w),
                Style::new().bg(th.up_vol),
            );
            let qty_txt = if wall {
                format!("◆ {}", fmt_qty(l.qty))
            } else {
                fmt_qty(l.qty)
            };
            line(
                f,
                y,
                cols.row(
                    &fmt_price(l.price, dec),
                    &qty_txt,
                    &fmt_qty(bid_cum[k]),
                    if wall {
                        th.strong(th.up)
                    } else {
                        th.text(th.up)
                    },
                    if wall { th.strong(th.accent) } else { fg },
                    dim,
                ),
            );
            y += 1;
        }
        y += 1;
    } else {
        line(f, y, vec![s(t!("Waiting for order book…"), muted)]);
        y += levels * 2 + 3;
    }

    if y + 2 > area.bottom() {
        return;
    }
    title(f, y, t!("RECENT TRADES"));
    y += 1;
    let tw = (cols.c1 - x) as usize;
    line(
        f,
        y,
        vec![
            s(format!("{:<w$}", t!("Time"), w = tw), muted),
            s(pad(t!("Price"), cols.c2 - cols.c1), muted),
            s(pad(t!("Size"), cols.c3 - cols.c2), muted),
        ],
    );
    y += 1;

    let mut used_rows = 0usize;
    for liq in app.liquidations().iter().take(2) {
        if y >= area.bottom() || used_rows >= tape_rows as usize {
            break;
        }
        let col = if liq.sell { th.down } else { th.up };
        let tag_txt = if liq.sell { t!("LIQ L") } else { t!("LIQ S") };
        line(
            f,
            y,
            vec![
                s(format!("{tag_txt:<tw$}"), th.strong(th.accent)),
                s(
                    pad(&fmt_price(liq.price, dec), cols.c2 - cols.c1),
                    th.strong(col),
                ),
                s(
                    pad(&format!("${}", fmt_vol(liq.quote_qty)), cols.c3 - cols.c2),
                    th.strong(th.accent),
                ),
            ],
        );
        y += 1;
        used_rows += 1;
    }

    let tape = app.tape();
    if tape.is_empty() && used_rows == 0 {
        line(f, y, vec![s(t!("Waiting for trades…"), muted)]);
        return;
    }
    let remain = (tape_rows as usize).saturating_sub(used_rows);
    for (k, t) in tape.iter().take(remain).enumerate() {
        if y >= area.bottom() {
            break;
        }
        let color = if t.sell { th.down } else { th.up };
        let whale = t.quote_qty >= WHALE_USDT;
        let mut price_style = th.text(color);
        if whale || k == 0 {
            price_style = price_style.add_modifier(Modifier::BOLD);
        }
        let price = format!("{} {}", fmt_price(t.price, dec), arrow(!t.sell));
        let qty = if whale {
            format!("{} ■", fmt_qty(t.qty))
        } else {
            fmt_qty(t.qty)
        };
        line(
            f,
            y,
            vec![
                s(format!("{:<w$}", fmt_hms(t.ts), w = tw), muted),
                s(pad(&price, cols.c2 - cols.c1), price_style),
                s(
                    pad(&qty, cols.c3 - cols.c2),
                    if whale { th.strong(th.accent) } else { fg },
                ),
            ],
        );
        y += 1;
    }
}
