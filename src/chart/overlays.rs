//! Layers drawn on the price pane: volume profile, POC, Fibonacci, indicator layers, and
//! Ichimoku.

use super::CandleChart;
use super::canvas::blank;
use super::canvas::draw_curve;
use super::canvas::put;
use super::canvas::put_str_clamped;
use super::canvas::row_of;

use ratatui::buffer::Buffer;

use ratatui::style::{Modifier, Style};

use crate::indicators::{
    DivKind, bollinger, divergences, ema, fibonacci_levels, ichimoku, ichimoku_forward, sma,
    supertrend, volume_profile, vwap,
};

use crate::num::is_pos;

use crate::strategy::run_backtest;

// ----------------------------------------------------------------------------
impl CandleChart<'_> {
    /// Visible-range volume profile (VPVR) — right-aligned behind the candles; returns the POC
    /// price.
    pub(super) fn draw_vpvr(&self, buf: &mut Buffer) -> Option<f64> {
        if !self.vpvr {
            return None;
        }
        let g = self.geom;
        let slice = self.candles.get(g.start..g.start + g.n).unwrap_or(&[]);
        let vp = volume_profile(slice, g.lo, g.hi, g.price_h as usize)?;
        let max_w = (g.plot.width / 5).clamp(4, 24);
        let buy_st = Style::new().fg(self.theme.up_vol);
        let sell_st = Style::new().fg(self.theme.down_vol);

        for bin in &vp.bins {
            let tot = bin.total();
            if !is_pos(tot) {
                continue;
            }
            let y = g.plot.y + row_of(g.y2(bin.price));
            if y >= g.plot.y + g.price_h {
                continue;
            }
            let total_w = ((tot / vp.max_vol) * max_w as f64)
                .round()
                .clamp(1.0, max_w as f64) as u16;
            let buy_w = ((bin.buy_vol / tot) * total_w as f64).round() as u16;
            let start_x = g.right().saturating_sub(total_w);
            for k in 0..total_w {
                let x = start_x + k;
                let st = if k < buy_w { buy_st } else { sell_st };
                put(buf, x, y, "▒", st);
            }
        }
        Some(vp.poc_price)
    }
    pub(super) fn draw_poc(&self, buf: &mut Buffer, poc_price: f64) {
        let g = self.geom;
        let poc_y = g.plot.y + row_of(g.y2(poc_price));
        let poc_st = Style::new().fg(self.theme.accent);
        for x in g.plot.x..g.right() {
            if blank(buf, x, poc_y) {
                put(buf, x, poc_y, "┈", poc_st);
            }
        }
        let bx = g.right().saturating_sub(6).max(g.plot.x);
        put_str_clamped(
            buf,
            bx,
            poc_y,
            g.right(),
            " POC ",
            self.theme.tag(self.theme.accent),
        );
    }
    /// Automatic Fibonacci retracement levels
    pub(super) fn draw_fib(&self, buf: &mut Buffer) {
        if !self.fib {
            return;
        }
        let g = self.geom;
        let slice = self.candles.get(g.start..g.start + g.n).unwrap_or(&[]);
        let Some(fib) = fibonacci_levels(slice) else {
            return;
        };
        for (ratio, price) in fib.levels {
            if !(price > g.lo && price < g.hi) {
                continue;
            }
            let y = g.plot.y + row_of(g.y2(price));
            let golden = (ratio - 0.618).abs() < 0.01 || (ratio - 0.5).abs() < 0.01;
            let st = Style::new().fg(if golden {
                self.theme.accent
            } else {
                self.theme.muted
            });
            for x in g.plot.x..g.right() {
                if blank(buf, x, y) {
                    put(buf, x, y, "╌", st);
                }
            }
        }
    }
    /// Fibonacci labels. The chart always fills the plot area, so candles exist at the left
    /// edge too; labels are drawn over the candles, after the series.
    pub(super) fn draw_fib_labels(&self, buf: &mut Buffer) {
        if !self.fib {
            return;
        }
        let g = self.geom;
        let slice = self.candles.get(g.start..g.start + g.n).unwrap_or(&[]);
        let Some(fib) = fibonacci_levels(slice) else {
            return;
        };
        for (ratio, price) in fib.levels {
            if !(price > g.lo && price < g.hi) {
                continue;
            }
            let y = g.plot.y + row_of(g.y2(price));
            let golden = (ratio - 0.618).abs() < 0.01 || (ratio - 0.5).abs() < 0.01;
            let st = Style::new().fg(if golden {
                self.theme.accent
            } else {
                self.theme.muted
            });
            let lbl = format!(" {:.1}% ", ratio * 100.0);
            put_str_clamped(
                buf,
                g.plot.x + 1,
                y,
                g.right(),
                &lbl,
                st.add_modifier(Modifier::BOLD),
            );
        }
    }
    pub(super) fn draw_overlays(&self, buf: &mut Buffer) {
        let g = self.geom;
        let end = (g.start + g.n).min(self.candles.len());
        let hist = &self.candles[..end];
        let closes: Vec<f64> = hist.iter().map(|c| c.close).collect();
        let in_range = |v: Option<f64>| v.filter(|p| *p >= g.lo && *p <= g.hi);

        // Ichimoku Tenkan (9) / Kijun (26): above the candles, below the user moving averages
        if self.ichimoku {
            let vis = &ichimoku(hist)[g.start..end];
            let tenkan: Vec<Option<f64>> = vis.iter().map(|p| in_range(p.tenkan)).collect();
            let kijun: Vec<Option<f64>> = vis.iter().map(|p| in_range(p.kijun)).collect();
            draw_curve(
                buf,
                g,
                &tenkan,
                g.plot.y,
                g.price_h,
                |v| g.y2(v),
                Style::new().fg(self.theme.ichi[0]),
            );
            draw_curve(
                buf,
                g,
                &kijun,
                g.plot.y,
                g.price_h,
                |v| g.y2(v),
                Style::new().fg(self.theme.ichi[1]),
            );
        }

        if self.bb {
            let bands = bollinger(&closes, self.indicators.bb_period, self.indicators.bb_mult);
            let vis = &bands[g.start..end];
            let hi: Vec<Option<f64>> = vis.iter().map(|b| in_range(b.map(|x| x.0))).collect();
            let mid: Vec<Option<f64>> = vis.iter().map(|b| in_range(b.map(|x| x.1))).collect();
            let lo: Vec<Option<f64>> = vis.iter().map(|b| in_range(b.map(|x| x.2))).collect();
            draw_curve(
                buf,
                g,
                &hi,
                g.plot.y,
                g.price_h,
                |v| g.y2(v),
                Style::new().fg(self.theme.bb),
            );
            draw_curve(
                buf,
                g,
                &lo,
                g.plot.y,
                g.price_h,
                |v| g.y2(v),
                Style::new().fg(self.theme.bb),
            );
            draw_curve(
                buf,
                g,
                &mid,
                g.plot.y,
                g.price_h,
                |v| g.y2(v),
                Style::new().fg(self.theme.muted),
            );
        }

        if self.vwap {
            let v = vwap(hist);
            let vis: Vec<Option<f64>> = v[g.start..end].iter().copied().map(in_range).collect();
            draw_curve(
                buf,
                g,
                &vis,
                g.plot.y,
                g.price_h,
                |p| g.y2(p),
                Style::new().fg(self.theme.vwap),
            );
        }

        if self.ema {
            for (k, &period) in self.indicators.ema.iter().enumerate().rev() {
                let e = ema(&closes, period);
                let vis: Vec<Option<f64>> = e[g.start..end].iter().copied().map(in_range).collect();
                draw_curve(
                    buf,
                    g,
                    &vis,
                    g.plot.y,
                    g.price_h,
                    |p| g.y2(p),
                    Style::new().fg(self.theme.ma[k]),
                );
            }
        }

        if self.ma {
            for (k, &period) in self.indicators.ma.iter().enumerate().rev() {
                let m = sma(&closes, period);
                let vis: Vec<Option<f64>> = m[g.start..end].iter().copied().map(in_range).collect();
                draw_curve(
                    buf,
                    g,
                    &vis,
                    g.plot.y,
                    g.price_h,
                    |p| g.y2(p),
                    Style::new().fg(self.theme.ma[k]),
                );
            }
        }

        if self.supertrend {
            let st = supertrend(
                hist,
                self.indicators.supertrend_period,
                self.indicators.supertrend_mult,
            );
            let vis = &st[g.start..end];
            let bull: Vec<Option<f64>> = vis
                .iter()
                .map(|p| {
                    p.filter(|x| x.bullish)
                        .and_then(|x| in_range(Some(x.value)))
                })
                .collect();
            let bear: Vec<Option<f64>> = vis
                .iter()
                .map(|p| {
                    p.filter(|x| !x.bullish)
                        .and_then(|x| in_range(Some(x.value)))
                })
                .collect();
            draw_curve(
                buf,
                g,
                &bull,
                g.plot.y,
                g.price_h,
                |p| g.y2(p),
                Style::new().fg(self.theme.up),
            );
            draw_curve(
                buf,
                g,
                &bear,
                g.plot.y,
                g.price_h,
                |p| g.y2(p),
                Style::new().fg(self.theme.down),
            );
        }

        if self.show_div {
            for d in divergences(hist, self.indicators.rsi_period) {
                if d.idx < g.start || d.idx >= end {
                    continue;
                }
                let vi = d.idx - g.start;
                let x = g.center_x(vi);
                let base_y = g.plot.y + row_of(g.y2(d.price));
                let y = if d.bullish {
                    (base_y + 1).min(g.plot.y + g.price_h - 1)
                } else {
                    base_y.saturating_sub(1).max(g.plot.y)
                };
                let (tag_s, col) = match (d.bullish, d.kind) {
                    (true, DivKind::Rsi) => ("▲R", self.theme.up),
                    (true, DivKind::Cvd) => ("▲C", self.theme.up),
                    (false, DivKind::Rsi) => ("▼R", self.theme.down),
                    (false, DivKind::Cvd) => ("▼C", self.theme.down),
                };
                put_str_clamped(
                    buf,
                    x,
                    y,
                    g.right(),
                    tag_s,
                    Style::new().fg(col).add_modifier(Modifier::BOLD),
                );
            }
        }

        if let Some(strat) = self.backtest {
            let readable = self.closed.min(hist.len());
            let report = run_backtest(
                &hist[..readable],
                strat,
                self.indicators,
                &self.backtest_settings,
            );
            for sig in report.signals {
                if sig.idx < g.start || sig.idx >= end {
                    continue;
                }
                let vi = sig.idx - g.start;
                let x = g.center_x(vi);
                let c = hist[sig.idx];
                let (y, sym, col) = if sig.long {
                    let ly = (g.plot.y + row_of(g.y2(c.low)) + 1).min(g.plot.y + g.price_h - 1);
                    (ly, "▲", self.theme.up)
                } else {
                    let hy = (g.plot.y + row_of(g.y2(c.high)))
                        .saturating_sub(1)
                        .max(g.plot.y);
                    (hy, "▼", self.theme.down)
                };
                put(
                    buf,
                    x,
                    y,
                    sym,
                    Style::new().fg(col).add_modifier(Modifier::BOLD),
                );
            }
        }
    }
    /// Ichimoku cloud: soft green (A > B) or red (A < B) fill between Senkou A/B.
    /// Drawn behind the candles; the Tenkan/Kijun lines stay above the candles (see
    /// `draw_overlays`).
    pub(super) fn draw_ichimoku(&self, buf: &mut Buffer) {
        if !self.ichimoku {
            return;
        }
        let g = self.geom;
        let end = (g.start + g.n).min(self.candles.len());
        let pts = ichimoku(&self.candles[..end]);
        let vis = &pts[g.start..end];
        let bottom = g.plot.y + g.price_h - 1;
        // One column of the cloud between the spans `a` and `b`
        let mut cloud = |x0: u16, x1: u16, a: f64, b: f64| {
            if !a.is_finite() || !b.is_finite() {
                return;
            }
            let (top, bot) = (a.max(b), a.min(b));
            if bot > g.hi || top < g.lo || x1 >= g.right() {
                return;
            }
            let y_top = (g.plot.y + row_of(g.y2(top.min(g.hi)))).max(g.plot.y);
            let y_bot = (g.plot.y + row_of(g.y2(bot.max(g.lo)))).min(bottom);
            if y_top > y_bot {
                return;
            }
            let fill = Style::new().fg(if a >= b {
                self.theme.up_vol
            } else {
                self.theme.down_vol
            });
            for y in y_top..=y_bot {
                for x in x0..=x1 {
                    if blank(buf, x, y) {
                        put(buf, x, y, "\u{2591}", fill);
                    }
                }
            }
        };
        for (i, p) in vis.iter().enumerate() {
            if let (Some(a), Some(b)) = (p.span_a, p.span_b) {
                let (x0, x1) = g.body_cols(i);
                cloud(x0, x1, a, b);
            }
        }

        // The cloud ahead, in the columns kept free right of the last candle: one column per
        // period after it
        let ahead = usize::from(g.future) / g.pitch.max(1);
        for (k, spans) in ichimoku_forward(&self.candles[..end], ahead)
            .into_iter()
            .enumerate()
        {
            if let (Some(a), Some(b)) = spans {
                let (x0, x1) = g.body_cols(g.n + k);
                cloud(x0, x1, a, b);
            }
        }
    }
}
