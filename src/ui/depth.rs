//! Order Book Depth Chart window (`E`).

use super::layout::cell;
use super::layout::draw_line;
use super::layout::draw_line_right;
use super::layout::line_rect;
use super::layout::modal_frame;
use super::layout::s;
use super::layout::spinner;

use ratatui::Frame;

use ratatui::layout::Rect;

use ratatui::style::Style;

use crate::app::{App, Level, fmt_pct, fmt_price, fmt_qty, fmt_vol, now_ms};
use crate::t;

use crate::num::is_pos;

use crate::theme::Theme;

/// Cumulative depth curve. `levels` is sorted by increasing price; `side` `false` is bids
/// (accumulate as the price decreases), `true` is asks (accumulate as the price increases).
fn depth_columns(
    levels: &[Level],
    is_ask: bool,
    cols: usize,
    best: f64,
    edge: f64,
    total: f64,
) -> Vec<f64> {
    let mut prefix = Vec::with_capacity(levels.len() + 1);
    prefix.push(0.0);
    let mut cum = 0.0;
    for l in levels {
        cum += l.qty;
        prefix.push(cum);
    }
    let span = if is_ask { edge - best } else { best - edge };
    (0..cols)
        .map(|k| {
            // k = 0 center (best price), k = cols-1 outer edge
            let t = if cols <= 1 {
                1.0
            } else {
                k as f64 / (cols - 1) as f64
            };
            if !is_pos(span) || !is_pos(total) {
                return 0.0;
            }
            let price = if is_ask {
                best + t * span
            } else {
                best - t * span
            };
            let cum = if is_ask {
                // sum of all levels below the price
                prefix[levels.partition_point(|l| l.price <= price)]
            } else {
                // sum of all levels above the price
                total - prefix[levels.partition_point(|l| l.price < price)]
            };
            (cum / total).clamp(0.0, 1.0)
        })
        .collect()
}

pub(super) fn render_depth_modal(f: &mut Frame, app: &App, th: &Theme, area: Rect) {
    // 10 basis point band
    const BAND: f64 = 0.001;
    let w = 96.min(area.width.saturating_sub(4));
    let h = 26.min(area.height.saturating_sub(2));
    let title = t!("Order Book Depth · {}", app.info().pair);
    let Some(inner) = modal_frame(f, area, th, &title, w, h) else {
        return;
    };
    if inner.height < 8 || inner.width < 40 {
        return;
    }
    let muted = th.text(th.muted);
    let d = &app.depth_chart;
    if d.bids.is_empty() || d.asks.is_empty() {
        draw_line(
            f,
            vec![s(
                t!("{} Fetching depth…", spinner(now_ms())),
                th.text(th.accent),
            )],
            inner,
        );
        return;
    }

    // Levels are sorted ascending (see `DepthSnapshot`): best bid is last, best ask is first
    let (Some(best_bid), Some(best_ask)) = (
        d.bids.last().map(|l| l.price),
        d.asks.first().map(|l| l.price),
    ) else {
        return;
    };
    let (low_bid, high_ask) = (d.bids[0].price, d.asks[d.asks.len() - 1].price);
    let bid_total: f64 = d.bids.iter().map(|l| l.qty).sum();
    let ask_total: f64 = d.asks.iter().map(|l| l.qty).sum();
    let dec = app.decimals();
    let mid = inner.x + inner.width / 2;
    let left_cols = (mid - inner.x) as usize;
    let right_cols = (inner.right() - mid - 1) as usize;
    let plot_h = inner.height.saturating_sub(5);
    if plot_h < 3 {
        return;
    }
    let top = inner.y + 1;
    let bottom = top + plot_h;

    let bid_col = depth_columns(&d.bids, false, left_cols, best_bid, low_bid, bid_total);
    let ask_col = depth_columns(&d.asks, true, right_cols, best_ask, high_ask, ask_total);
    let bid_st = Style::new().fg(th.up_vol);
    let ask_st = Style::new().fg(th.down_vol);
    for (k, frac) in bid_col.iter().enumerate() {
        let h = (frac * plot_h as f64).round() as u16;
        for r in 0..h {
            cell(f, mid - 1 - k as u16, bottom - 1 - r, "█", bid_st);
        }
    }
    for (k, frac) in ask_col.iter().enumerate() {
        let h = (frac * plot_h as f64).round() as u16;
        for r in 0..h {
            cell(f, mid + 1 + k as u16, bottom - 1 - r, "█", ask_st);
        }
    }
    // Best bid/ask columns are highlighted, middle line dotted
    for r in 0..plot_h {
        cell(f, mid, top + r, "┆", th.text(th.faint));
        let h = (bid_col.first().copied().unwrap_or(0.0) * plot_h as f64).round() as u16;
        if r < h {
            cell(f, mid - 1, top + r, "█", Style::new().fg(th.up));
        }
        let h = (ask_col.first().copied().unwrap_or(0.0) * plot_h as f64).round() as u16;
        if r < h {
            cell(f, mid + 1, top + r, "█", Style::new().fg(th.down));
        }
    }

    // Largest single levels (walls): marked with ◆ on the chart; their prices are given in the
    // summary row
    let wall_bid = d.bids.iter().max_by(|a, b| a.qty.total_cmp(&b.qty));
    let wall_ask = d.asks.iter().max_by(|a, b| a.qty.total_cmp(&b.qty));
    let wall_col =
        |w: &Level, cols: &[f64], is_ask: bool, best: f64, edge: f64| -> Option<(u16, f64)> {
            let span = if is_ask { edge - best } else { best - edge };
            if !is_pos(span) || cols.len() < 2 {
                return None;
            }
            let t = ((w.price - best).abs() / span).clamp(0.0, 1.0);
            let k = (t * (cols.len() - 1) as f64).round() as usize;
            let x = if is_ask {
                mid + 1 + k as u16
            } else {
                mid - 1 - k as u16
            };
            Some((x, (cols[k] * plot_h as f64).round()))
        };
    // The mark sits one row above the column (the column covers rows `bottom-h .. bottom-1`);
    // if it does not fit there, at the top of the chart
    let mark = |f: &mut Frame, x: u16, h: f64, col: ratatui::style::Color| {
        let y = (bottom as i64 - 1 - h as i64).max(top as i64) as u16;
        cell(f, x, y, "◆", Style::new().fg(col));
    };
    if let Some((x, h)) = wall_bid.and_then(|w| wall_col(w, &bid_col, false, best_bid, low_bid)) {
        mark(f, x, h, th.up);
    }
    if let Some((x, h)) = wall_ask.and_then(|w| wall_col(w, &ask_col, true, best_ask, high_ask)) {
        mark(f, x, h, th.down);
    }

    draw_line(
        f,
        vec![
            s(t!("BID  "), th.strong(th.up)),
            s(
                format!(
                    "{} {}  ·  ${}",
                    fmt_qty(bid_total),
                    app.info().label,
                    fmt_vol(bid_total * best_bid)
                ),
                th.text(th.fg),
            ),
        ],
        line_rect(inner, 0),
    );
    draw_line_right(
        f,
        vec![
            s(
                format!(
                    "${}  ·  {} {} ",
                    fmt_vol(ask_total * best_ask),
                    fmt_qty(ask_total),
                    app.info().label
                ),
                th.text(th.fg),
            ),
            s(t!("  ASK "), th.strong(th.down)),
        ],
        line_rect(inner, 0),
    );

    // Price axis: outer edges and center (best bid / ask)
    let axis = line_rect(inner, 1 + plot_h);
    let bid_lbl = fmt_price(low_bid, dec);
    let ask_lbl = fmt_price(high_ask, dec);
    let mid_lbl = format!(
        "{} / {}",
        fmt_price(best_bid, dec),
        fmt_price(best_ask, dec)
    );
    // Three strips: outer bid price (left), best bid/ask (center), outer ask price (right)
    let mid_w = mid_lbl.chars().count() as u16;
    let (mid_x, mid_x2) = (mid.saturating_sub(mid_w / 2), mid + mid_w.div_ceil(2));
    if mid_x > axis.x {
        draw_line(
            f,
            vec![s(bid_lbl, muted)],
            Rect::new(axis.x, axis.y, mid_x - axis.x, 1),
        );
    }
    draw_line(
        f,
        vec![s(mid_lbl, th.text(th.accent))],
        Rect::new(mid_x, axis.y, mid_w, 1),
    );
    if inner.right() > mid_x2 {
        draw_line_right(
            f,
            vec![s(ask_lbl, muted)],
            Rect::new(mid_x2, axis.y, inner.right() - mid_x2, 1),
        );
    }

    // Liquidity in the band and band imbalance
    let band_bid: f64 = d
        .bids
        .iter()
        .filter(|l| l.price >= best_bid * (1.0 - BAND))
        .map(|l| l.qty)
        .sum();
    let band_ask: f64 = d
        .asks
        .iter()
        .filter(|l| l.price <= best_ask * (1.0 + BAND))
        .map(|l| l.qty)
        .sum();
    let skew = if band_bid + band_ask > 0.0 {
        (band_bid - band_ask) / (band_bid + band_ask) * 100.0
    } else {
        0.0
    };
    let sc = if skew >= 0.0 { th.up } else { th.down };
    draw_line(
        f,
        vec![
            s(t!("10 bp band: "), muted),
            s(t!("bid {} ", fmt_qty(band_bid)), th.text(th.up)),
            s("/ ", muted),
            s(t!("ask {} ", fmt_qty(band_ask)), th.text(th.down)),
            s(t!("· imbalance "), muted),
            s(fmt_pct(skew), th.strong(sc)),
        ],
        line_rect(inner, 2 + plot_h),
    );
    // Walls get their own row: when squeezed into a single line they overflowed the right edge
    let mut walls = vec![s(t!("◆ wall: "), muted)];
    let mut sep = false;
    for (w, is_ask) in [(wall_bid, false), (wall_ask, true)] {
        if let Some(w) = w {
            if sep {
                walls.push(s("   ", muted));
            }
            sep = true;
            let side = if is_ask { t!("ask") } else { t!("bid") };
            let col = if is_ask { th.down } else { th.up };
            walls.push(s(
                format!(
                    "{side} {} · {} BTC",
                    fmt_price(w.price, dec),
                    fmt_qty(w.qty)
                ),
                th.text(col),
            ));
        }
    }
    if walls.len() > 1 {
        draw_line(f, walls, line_rect(inner, 3 + plot_h));
    }
    draw_line(
        f,
        vec![s(
            t!("Refreshes every 5s · r: refresh now · E/Esc: close"),
            th.text(th.muted),
        )],
        line_rect(inner, inner.height - 1),
    );
}
