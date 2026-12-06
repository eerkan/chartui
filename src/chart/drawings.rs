//! User drawings and markers: lines, levels, last price, ruler, crosshair, axes.

use super::AXIS_W;
use super::CandleChart;
use super::axis::fmt_time_tag;
use super::canvas::axis_label;
use super::canvas::blank;
use super::canvas::put;
use super::canvas::put_str_clamped;
use super::canvas::put_tag_in_free_spot;
use super::canvas::row_of;
use super::canvas::tag;

use ratatui::buffer::Buffer;

use ratatui::style::{Modifier, Style};

use crate::app::{AlertKind, Ruler, fmt_duration, fmt_pct, fmt_price};
use crate::t;

// ----------------------------------------------------------------------------
impl CandleChart<'_> {
    pub(super) fn draw_drawings(&self, buf: &mut Buffer) {
        let g = self.geom;

        // Horizontal support/resistance lines (D)
        let sr_st = Style::new().fg(self.theme.bb);
        for h in self.hlines {
            if !(h.price > g.lo && h.price < g.hi) {
                continue;
            }
            let y = g.plot.y + row_of(g.y2(h.price));
            for x in g.plot.x..g.right() {
                if blank(buf, x, y) {
                    put(buf, x, y, "─", sr_st);
                }
            }
            put_tag_in_free_spot(buf, g, y, " S/R ", self.theme.tag(self.theme.bb));
            axis_label(
                buf,
                g,
                y,
                &fmt_price(h.price, self.decimals),
                sr_st.add_modifier(Modifier::BOLD),
            );
        }

        // Trend lines (T)
        let vis = self.candles.get(g.start..g.start + g.n).unwrap_or(&[]);
        if let (Some(first), Some(last)) = (vis.first(), vis.last()) {
            let t0 = first.open_time;
            let tf_ms = self.tf_ms.max(1);
            let x_for_time = |ts: i64| -> f64 {
                let idx = (ts - t0) as f64 / tf_ms as f64;
                g.x_of(0) as f64 + idx * g.pitch as f64 + ((g.pitch - 1) as f64) * 0.5
            };
            let max_hr = g.max_hr();
            let tl_st = Style::new()
                .fg(self.theme.accent)
                .add_modifier(Modifier::BOLD);

            for tl in self.trendlines {
                let (xa, xb) = (x_for_time(tl.t1), x_for_time(tl.t2));
                let (ya, yb) = (g.y2(tl.p1) as f64, g.y2(tl.p2) as f64);
                let dx = xb - xa;
                if dx.abs() < 0.5 {
                    continue;
                }
                let x_lo = xa.min(xb).max(g.plot.x as f64).ceil() as u16;
                let x_hi = xa.max(xb).min((g.right() - 1) as f64).floor() as u16;
                if x_lo > x_hi {
                    continue;
                }
                for x in x_lo..=x_hi {
                    let frac = (x as f64 - xa) / dx;
                    let hr = (ya + (yb - ya) * frac).round() as i64;
                    if hr < 0 || hr > max_hr {
                        continue;
                    }
                    let sym = if hr % 2 == 0 { "▀" } else { "▄" };
                    put(buf, x, g.plot.y + row_of(hr), sym, tl_st);
                }
                for &(tx, ty) in &[(xa, ya), (xb, yb)] {
                    let rx = tx.round() as i64;
                    let hr = ty.round() as i64;
                    if rx >= g.plot.x as i64 && rx < g.right() as i64 && hr >= 0 && hr <= max_hr {
                        put(buf, rx as u16, g.plot.y + row_of(hr), "●", tl_st);
                    }
                }
            }

            // Pending trend line whose first point has been placed
            if let Some(pt) = self.pending_trend
                && pt.t1 >= t0
                && pt.t1 <= last.open_time
                && pt.p1 >= g.lo
                && pt.p1 <= g.hi
            {
                let rx = (x_for_time(pt.t1).round() as u16).clamp(g.plot.x, g.right() - 1);
                let ry = g.plot.y + row_of(g.y2(pt.p1));
                put(buf, rx, ry, "●", tl_st);
                put_str_clamped(buf, (rx + 1).min(g.right()), ry, g.right(), " T1", tl_st);
            }
        }
    }
    pub(super) fn draw_levels(&self, buf: &mut Buffer) {
        let g = self.geom;

        let alert_style = Style::new().fg(self.theme.accent);
        for a in self.alerts {
            if a.triggered || a.kind != AlertKind::Price || !(a.price > g.lo && a.price < g.hi) {
                continue;
            }
            let y = g.plot.y + row_of(g.y2(a.price));
            for x in g.plot.x..g.right() {
                if blank(buf, x, y) {
                    put(buf, x, y, "┈", alert_style);
                }
            }
            let lbl = format!("⚑ {}", fmt_price(a.price, self.decimals));
            tag(
                buf,
                g.right(),
                y,
                AXIS_W,
                &lbl,
                self.theme.tag(self.theme.accent),
            );
        }

        if let Some(pos) = self.position {
            let lines = [
                (Some(pos.entry), t!("ENT"), self.theme.accent),
                (pos.tp, "TP", self.theme.up),
                (pos.sl, "SL", self.theme.down),
                (Some(pos.liq_price()), t!("LIQ"), self.theme.down),
            ];
            for (price_opt, badge, color) in lines {
                let Some(p) = price_opt.filter(|p| *p > g.lo && *p < g.hi) else {
                    continue;
                };
                let y = g.plot.y + row_of(g.y2(p));
                let st = Style::new().fg(color);
                for x in g.plot.x..g.right() {
                    if blank(buf, x, y) {
                        put(buf, x, y, "╌", st);
                    }
                }
                put_tag_in_free_spot(buf, g, y, &format!(" {badge} "), self.theme.tag(color));
                axis_label(
                    buf,
                    g,
                    y,
                    &fmt_price(p, self.decimals),
                    st.add_modifier(Modifier::BOLD),
                );
            }
        }

        // Open paper trading positions: the `P` prefix separates them from calculator lines
        for pos in self.paper_positions {
            let lines = [
                (Some(pos.entry), t!("PENT"), self.theme.bb),
                (pos.tp, "PTP", self.theme.up),
                (pos.sl, "PSL", self.theme.down),
                (Some(pos.liq_price()), t!("PLIQ"), self.theme.down),
            ];
            for (price_opt, badge, color) in lines {
                let Some(p) = price_opt.filter(|p| *p > g.lo && *p < g.hi) else {
                    continue;
                };
                let y = g.plot.y + row_of(g.y2(p));
                let st = Style::new().fg(color);
                for x in g.plot.x..g.right() {
                    if blank(buf, x, y) {
                        put(buf, x, y, "┈", st);
                    }
                }
                // Paper badges are placed automatically: they do not overwrite another label
                // on the same row
                put_tag_in_free_spot(buf, g, y, &format!(" {badge} "), self.theme.tag(color));
                axis_label(
                    buf,
                    g,
                    y,
                    &fmt_price(p, self.decimals),
                    st.add_modifier(Modifier::BOLD),
                );
            }
        }
    }
    pub(super) fn draw_last(&self, buf: &mut Buffer, price: f64, up: bool) {
        let g = self.geom;
        let color = if up { self.theme.up } else { self.theme.down };
        let y = g.plot.y + row_of(g.y2(price));
        let line = Style::new().fg(color);
        for x in g.plot.x..g.right() {
            if blank(buf, x, y) {
                put(buf, x, y, "┄", line);
            }
        }
        tag(
            buf,
            g.right(),
            y,
            AXIS_W,
            &fmt_price(price, self.decimals),
            self.theme.tag(color),
        );
    }
    pub(super) fn draw_ruler(&self, buf: &mut Buffer, r: Ruler) {
        let g = self.geom;
        let i0 = r
            .anchor_idx
            .saturating_sub(g.start)
            .min(g.n.saturating_sub(1));
        let i1 = r
            .current_idx
            .saturating_sub(g.start)
            .min(g.n.saturating_sub(1));
        let x0 = g.center_x(i0);
        let x1 = g.center_x(i1);
        let y0 = g.plot.y + row_of(g.y2(r.anchor_price));
        let y1 = g.plot.y + row_of(g.y2(r.current_price));

        let diff = r.current_price - r.anchor_price;
        let pct = if r.anchor_price > 0.0 {
            diff / r.anchor_price * 100.0
        } else {
            0.0
        };
        let bars = r.current_idx.abs_diff(r.anchor_idx);
        let col = if diff >= 0.0 {
            self.theme.up
        } else {
            self.theme.down
        };
        let st = Style::new().fg(col);

        let (lx, rx) = (x0.min(x1), x0.max(x1));
        let (ty, by) = (y0.min(y1), y0.max(y1));
        for x in lx..=rx {
            put(buf, x, y0, "─", st);
            put(buf, x, y1, "─", st);
        }
        for y in ty..=by {
            put(buf, x0, y, "│", st);
            put(buf, x1, y, "│", st);
        }
        put(buf, x0, y0, "●", st.add_modifier(Modifier::BOLD));
        put(buf, x1, y1, "●", st.add_modifier(Modifier::BOLD));

        let sign = if diff >= 0.0 { "+" } else { "-" };
        let dur = fmt_duration(bars as i64 * self.tf_ms);
        let pill = t!(
            " {}{} ({}) · {} bar{:p} · {} ",
            sign,
            fmt_price(diff.abs(), self.decimals),
            fmt_pct(pct),
            bars,
            dur
        );
        let pw = pill.chars().count() as u16;
        if pw <= g.plot.width {
            let px = u16::midpoint(lx, rx)
                .saturating_sub(pw / 2)
                .clamp(g.plot.x, g.right().saturating_sub(pw));
            let py = if ty > g.plot.y {
                ty - 1
            } else {
                (by + 1).min(g.plot.y + g.price_h - 1)
            };
            put_str_clamped(buf, px, py, g.right(), &pill, self.theme.tag(col));
        }
    }
    pub(super) fn draw_crosshair(&self, buf: &mut Buffer, mx: u16, my: u16) {
        let g = self.geom;
        let Some(i) = g.candle_at(mx) else { return };
        let cx = g.center_x(i);
        let s = Style::new().fg(self.theme.crosshair);
        for y in g.plot.y..g.plot.y + g.plot.height {
            put(buf, cx, y, "┆", s);
        }
        if my >= g.plot.y && my < g.plot.y + g.price_h {
            for x in g.plot.x..g.right() {
                put(buf, x, my, "┈", s);
            }
            put(buf, cx, my, "┼", s);
            let price = g.price_at((my - g.plot.y) as i64 * 2);
            // The crosshair axis label uses the same unit as the grid (percent on the percent
            // axis)
            tag(
                buf,
                g.right(),
                my,
                AXIS_W,
                &self.axis_text(price),
                self.theme.tag(self.theme.tag_bg),
            );
        }
        let Some(c) = self.candles.get(g.start + i) else {
            return;
        };
        let label = format!(" {} ", fmt_time_tag(c.open_time, self.tf_ms));
        let w = label.chars().count() as u16;
        let lx = cx
            .saturating_sub(w / 2)
            .clamp(g.plot.x, g.right().saturating_sub(w));
        tag(
            buf,
            lx,
            g.time_y(),
            w,
            &label,
            self.theme.tag(self.theme.tag_bg),
        );
    }
    pub(super) fn draw_time_axis(&self, buf: &mut Buffer) {
        let g = self.geom;
        let ty = g.time_y();
        let muted = Style::new().fg(self.theme.muted);
        // The note occupies the left of the axis; labels are never drawn on top of or right
        // next to the note. Without a note there is no reserved space: the anchor is the left
        // edge of the plot, so no label sits to the left of it.
        let note_end = self.window_note.map_or(g.plot.x, |t| {
            g.plot
                .x
                .saturating_add(t.chars().count() as u16)
                .saturating_add(2)
        });
        for (i, label) in self.ticks() {
            let w = label.chars().count() as u16;
            let x = (g.center_x(i) + 1)
                .saturating_sub(w / 2 + 1)
                .clamp(g.plot.x, g.right().saturating_sub(w));
            if x < note_end {
                continue;
            }
            put_str_clamped(buf, x, ty, g.right(), &label, muted);
        }
        if let Some(note) = self.window_note {
            put_str_clamped(buf, g.plot.x, ty, g.right(), note, muted);
        }
    }
}
