//! Price-action annotations: sessions, market structure, and liquidation clusters.

use super::CandleChart;
use super::axis::HOUR_MS;
use super::canvas::axis_label;
use super::canvas::blank;
use super::canvas::put;
use super::canvas::put_str_clamped;
use super::canvas::put_tag_in_free_spot;
use super::canvas::row_of;

use ratatui::buffer::Buffer;

use ratatui::style::{Modifier, Style};

use crate::app::{BIG_LIQ_USDT, SMALL_LIQ_USDT, fmt_price, fmt_vol};
use crate::num::is_pos;
use crate::sessions::Session;
use crate::t;

use crate::indicators::{candle_patterns, liquidation_clusters, market_structure};

/// Session lines are only meaningful on timeframes of 4 hours and below
const SESSION_MAX_TF_MS: i64 = 4 * HOUR_MS;

// ----------------------------------------------------------------------------
impl CandleChart<'_> {
    /// Asia / London / New York sessions: a dotted vertical line and label on the opening candle;
    /// a dotted line spanning the session width at the high/low of each visible session instance.
    ///
    /// The high/low labels must be drawn after the candles (the wicks would erase them);
    /// therefore the lines are drawn here and the labels are returned and written via
    /// [`Self::draw_session_labels`].
    pub(super) fn draw_sessions(
        &self,
        buf: &mut Buffer,
    ) -> Vec<(u16, u16, String, ratatui::style::Color)> {
        // A run of consecutive candles within one session instance: (open time, high, low, x0, x1)
        type Run = (i64, f64, f64, u16, u16);
        if !self.sessions || self.tf_ms > SESSION_MAX_TF_MS {
            return Vec::new();
        }
        let g = self.geom;
        let slice = self.candles.get(g.start..g.start + g.n).unwrap_or(&[]);
        let bottom = g.plot.y + g.price_h - 1;
        let built_in = Session::built_ins();
        let all: Vec<&Session> = built_in.iter().chain(self.custom_sessions).collect();
        // The built-in sessions have their own colours; the others share the accent colour
        let colour = |at: usize| {
            self.theme
                .sessions
                .get(at)
                .copied()
                .unwrap_or(self.theme.accent)
        };
        let mut runs: Vec<Option<Run>> = vec![None; all.len()];
        let mut finished: Vec<(usize, Run)> = Vec::new();
        let mut last_label_x: i64 = i64::MIN / 2;

        for (i, c) in slice.iter().enumerate() {
            let cx = g.center_x(i);
            for (s, session) in all.iter().enumerate() {
                // The session instance of this candle's day, on the clock of the session
                let (open, close) = session.instance(c.open_time);
                // Does the session open inside this candle
                if (0..self.tf_ms).contains(&(open - c.open_time)) {
                    let dotted = Style::new().fg(colour(s));
                    for y in g.plot.y + 1..=bottom {
                        if blank(buf, cx, y) {
                            put(buf, cx, y, "┊", dotted);
                        }
                    }
                    let label = session.name.as_str();
                    let lw = label.chars().count() as i64 + 1;
                    if cx as i64 - last_label_x >= lw {
                        put_str_clamped(
                            buf,
                            cx,
                            g.plot.y,
                            g.right(),
                            label,
                            Style::new().fg(colour(s)).add_modifier(Modifier::BOLD),
                        );
                        last_label_x = cx as i64;
                    }
                }

                // The candle lies in the session, or it holds the instant the session opens
                let inside = c.open_time < close && open - self.tf_ms < c.open_time;
                if inside {
                    let fresh = (open, c.high, c.low, cx, cx);
                    runs[s] = match runs[s].take() {
                        // The same instance of the session is still running
                        Some((o, hi, lo, x0, _)) if o == open => {
                            Some((open, hi.max(c.high), lo.min(c.low), x0, cx))
                        }
                        // If candles in between are missing, the old run counts as closed
                        Some(old) => {
                            finished.push((s, old));
                            Some(fresh)
                        }
                        None => Some(fresh),
                    };
                } else if let Some(old) = runs[s].take() {
                    finished.push((s, old));
                }
            }
        }
        for (s, old) in runs.into_iter().enumerate() {
            if let Some(old) = old {
                finished.push((s, old));
            }
        }

        let mut labels: Vec<(u16, u16, String, ratatui::style::Color)> = Vec::new();
        for (s, (_, hi, lo, x0, x1)) in finished {
            let st = Style::new().fg(colour(s));
            for (price, kind) in [(hi, 'H'), (lo, 'L')] {
                if !(price > g.lo && price < g.hi) {
                    continue;
                }
                let y = g.plot.y + row_of(g.y2(price));
                for x in x0..=x1 {
                    if blank(buf, x, y) {
                        put(buf, x, y, "┄", st);
                    }
                }
                // The label sits just right of where the session ends. When that place is not
                // there (the session is still running) or another label holds it, it goes over
                // the end of its own line; and when the line is shorter than the label, to the
                // left of where the session starts. A label is never written over another one.
                let lbl = format!(" {} ", all[s].level_tag(kind));
                let lw = lbl.chars().count() as u16;
                let over_line = (x1 + 1).checked_sub(lw).filter(|&lx| lx >= x0);
                let before = x0.checked_sub(lw).filter(|&lx| lx >= g.plot.x);
                let taken = |lx: u16| {
                    labels.iter().any(|(ox, oy, other, _)| {
                        *oy == y && lx < ox + other.chars().count() as u16 && *ox < lx + lw
                    })
                };
                let lx = [Some(x1 + 1), over_line, before]
                    .into_iter()
                    .flatten()
                    .find(|&lx| lx + lw <= g.right() && !taken(lx));
                if let Some(lx) = lx {
                    labels.push((lx, y, lbl, colour(s)));
                }
            }
        }
        labels
    }
    /// Session high/low labels (after the candles)
    pub(super) fn draw_session_labels(
        &self,
        buf: &mut Buffer,
        labels: &[(u16, u16, String, ratatui::style::Color)],
    ) {
        for (x, y, lbl, color) in labels {
            put_str_clamped(buf, *x, *y, self.geom.right(), lbl, self.theme.tag(*color));
        }
    }
    /// Market structure (BOS / `CHoCH`) and candle pattern labels. Overlapping labels are skipped.
    pub(super) fn draw_structure(&self, buf: &mut Buffer) {
        if !self.structure {
            return;
        }
        let g = self.geom;
        let end = (g.start + g.n).min(self.candles.len());
        let hist = &self.candles[..end];
        let bottom = g.plot.y + g.price_h - 1;
        // (candle index, below?, text, color): `below` = the label under the candle (bullish) or
        // above it (bearish)
        let mut marks: Vec<(usize, bool, &str, ratatui::style::Color)> = Vec::new();
        for e in market_structure(hist) {
            let bullish = e.kind.bullish();
            let col = if bullish {
                self.theme.up
            } else {
                self.theme.down
            };
            marks.push((e.idx, bullish, e.kind.tag(), col));
        }
        for p in candle_patterns(hist) {
            let (below, col) = match p.kind.bullish() {
                Some(true) => (true, self.theme.up),
                Some(false) => (false, self.theme.down),
                None => (false, self.theme.muted),
            };
            marks.push((p.idx, below, p.kind.tag(), col));
        }
        marks.sort_by_key(|m| m.0);

        let (mut last_below, mut last_above): (i64, i64) = (i64::MIN / 2, i64::MIN / 2);
        for (idx, below, text, col) in marks {
            if idx < g.start {
                continue;
            }
            let x = g.center_x(idx - g.start);
            let c = hist[idx];
            let y = if below {
                (g.plot.y + row_of(g.y2(c.low)) + 1).min(bottom)
            } else {
                (g.plot.y + row_of(g.y2(c.high)))
                    .saturating_sub(1)
                    .max(g.plot.y)
            };
            let w = text.chars().count() as i64;
            let last = if below {
                &mut last_below
            } else {
                &mut last_above
            };
            // A label that would not fit right of its candle's column is written to the left
            // of it, so that it is never cut at the edge of the plot
            let x = if i64::from(x) + w > i64::from(g.right()) {
                x.saturating_sub(u16::try_from(w + 1).unwrap_or(u16::MAX))
            } else {
                x
            };
            if x as i64 - *last < w {
                continue;
            }
            *last = x as i64;
            put_str_clamped(
                buf,
                x,
                y,
                g.right(),
                text,
                Style::new().fg(col).add_modifier(Modifier::BOLD),
            );
        }
    }
    /// Forced liquidations reported by the exchange: one marker per print at its price, in the
    /// column of its candle: a red `▼` under the liquidation of long positions (a sell), a
    /// green `▲` over the liquidation of shorts (a buy). A large print carries its amount.
    pub(super) fn draw_liq_prints(&self, buf: &mut Buffer) {
        if !self.liq || self.liquidations.is_empty() {
            return;
        }
        let g = self.geom;
        let end = (g.start + g.n).min(self.candles.len());
        let window = &self.candles[g.start..end];
        // The list holds the newest first; the oldest are drawn first, so that a newer print
        // wins the cell
        let mut prints: Vec<&crate::app::Liquidation> = self
            .liquidations
            .iter()
            .filter(|l| is_pos(l.price) && l.quote_qty >= SMALL_LIQ_USDT)
            .collect();
        prints.sort_by_key(|l| l.ts);
        for liq in prints {
            // The print lies in the candle that opened at or before it; one before the first
            // candle of the window is not shown
            let at = window.partition_point(|c| c.open_time <= liq.ts);
            if at == 0 || !(liq.price > g.lo && liq.price < g.hi) {
                continue;
            }
            let (x, big) = (g.center_x(at - 1), liq.quote_qty >= BIG_LIQ_USDT);
            let (y, mark, col) = if liq.sell {
                (
                    (g.plot.y + row_of(g.y2(liq.price)) + 1).min(g.plot.y + g.price_h - 1),
                    "\u{25bc}",
                    self.theme.down,
                )
            } else {
                (
                    (g.plot.y + row_of(g.y2(liq.price)))
                        .saturating_sub(1)
                        .max(g.plot.y),
                    "\u{25b2}",
                    self.theme.up,
                )
            };
            let mut style = Style::new().fg(col);
            if big {
                style = style.add_modifier(Modifier::BOLD);
            }
            put(buf, x, y, mark, style);
            if big {
                put_str_clamped(buf, x + 1, y, g.right(), &fmt_vol(liq.quote_qty), style);
            }
        }
    }
    /// Estimated liquidation bands: for 10x/25x/50x/100x leveraged positions, the probable
    /// liquidation price based on the high-volume swing point. Short liquidations are green
    /// because they are buy fuel; long liquidations are red because they are sell fuel.
    pub(super) fn draw_liq(&self, buf: &mut Buffer) {
        if !self.liq {
            return;
        }
        let g = self.geom;
        let end = (g.start + g.n).min(self.candles.len());
        let hist = &self.candles[..end];
        let Some(last) = self
            .last
            .map(|(p, _)| p)
            .or_else(|| hist.last().map(|c| c.close))
        else {
            return;
        };
        let mut last_row: Option<u16> = None;
        for cl in liquidation_clusters(hist, last) {
            if !(cl.price > g.lo && cl.price < g.hi) {
                continue;
            }
            let y = g.plot.y + row_of(g.y2(cl.price));
            if Some(y) == last_row {
                continue;
            }
            last_row = Some(y);
            let col = if cl.is_short_liq {
                self.theme.up
            } else {
                self.theme.down
            };
            let st = Style::new().fg(col);
            for x in g.plot.x..g.right() {
                if blank(buf, x, y) {
                    put(buf, x, y, "┈", st);
                }
            }
            put_tag_in_free_spot(
                buf,
                g,
                y,
                &t!(" LIQ {}x ", cl.leverage),
                self.theme.tag(col),
            );
            axis_label(
                buf,
                g,
                y,
                &fmt_price(cl.price, self.decimals),
                st.add_modifier(Modifier::BOLD),
            );
        }
    }
}
