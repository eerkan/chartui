//! Volume and sub-indicator (RSI/MACD/CVD/StochRSI/OI) panes.

use super::AXIS_W;
use super::CandleChart;
use super::axis::fmt_clock;
use super::canvas::axis_label;
use super::canvas::draw_curve;
use super::canvas::max_volume;
use super::canvas::put;
use super::canvas::put_str_clamped;
use super::canvas::row_of;
use super::canvas::tag;

use ratatui::buffer::Buffer;

use ratatui::style::Style;

use crate::app::{SubPane, fmt_vol};
use crate::t;

use crate::indicators::{cvd, macd, rsi, stoch_rsi};

use crate::num::is_pos;

// ----------------------------------------------------------------------------
impl CandleChart<'_> {
    pub(super) fn draw_volume(&self, buf: &mut Buffer) {
        let g = self.geom;
        if g.vol_h == 0 {
            return;
        }
        let top = g.vol_top();
        let grid = Style::new().fg(self.theme.grid);
        for x in g.plot.x..g.right() {
            put(buf, x, top - 1, "─", grid);
        }
        let slice = self.candles.get(g.start..g.start + g.n).unwrap_or(&[]);
        let vmax = max_volume(slice);
        if vmax <= 0.0 {
            return;
        }
        for (i, c) in slice.iter().enumerate() {
            if !is_pos(c.volume) {
                continue;
            }
            let (bx0, bx1) = g.body_cols(i);
            let h = ((c.volume / vmax) * g.vol_h as f64)
                .round()
                .clamp(1.0, g.vol_h as f64) as u16;
            let color = if c.close >= c.open {
                self.theme.up_vol
            } else {
                self.theme.down_vol
            };
            let style = Style::new().fg(color);
            for k in 0..h {
                let y = top + g.vol_h - 1 - k;
                for x in bx0..=bx1 {
                    put(buf, x, y, "█", style);
                }
            }
        }
    }
    pub(super) fn draw_sub_pane(&self, buf: &mut Buffer) {
        let g = self.geom;
        if g.sub_h == 0 || self.sub_pane == SubPane::None {
            return;
        }
        let top = g.sub_top();
        let grid = Style::new().fg(self.theme.grid);
        let muted = Style::new().fg(self.theme.muted);
        for x in g.plot.x..g.right() {
            put(buf, x, top - 1, "─", grid);
        }
        let end = (g.start + g.n).min(self.candles.len());
        let closes: Vec<f64> = self.candles[..end].iter().map(|c| c.close).collect();

        match self.sub_pane {
            SubPane::None => {}
            SubPane::Rsi => {
                let lbl = format!(" RSI({}) ", self.indicators.rsi_period);
                put_str_clamped(buf, g.plot.x + 1, top - 1, g.right(), &lbl, muted);
                let vals = rsi(&closes, self.indicators.rsi_period);
                let vis = &vals[g.start..end];
                let min_v = vis.iter().flatten().copied().fold(30.0f64, f64::min);
                let max_v = vis.iter().flatten().copied().fold(70.0f64, f64::max);
                // Initial values are finite, so `min_v`/`max_v` stay finite (cannot be NaN)
                let lo = (min_v - 5.0).clamp(0.0, 20.0);
                let hi = (max_v + 5.0).clamp(80.0, 100.0);
                let span = (hi - lo).max(1.0);
                let max_hr = g.sub_h as i64 * 2 - 1;
                let map =
                    |v: f64| (((hi - v).clamp(0.0, span) / span) * max_hr as f64).round() as i64;

                for (lvl, txt) in [(70.0, "70"), (30.0, "30")] {
                    let y = top + row_of(map(lvl));
                    for x in g.plot.x..g.right() {
                        put(buf, x, y, "┄", grid);
                    }
                    axis_label(buf, g, y, txt, muted);
                }

                let last_rsi = vis.iter().rev().flatten().copied().next();
                let color = match last_rsi {
                    Some(v) if v >= 70.0 => self.theme.down,
                    Some(v) if v <= 30.0 => self.theme.up,
                    _ => self.theme.accent,
                };
                draw_curve(buf, g, vis, top, g.sub_h, map, Style::new().fg(color));
                if let Some(v) = last_rsi {
                    let y = top + row_of(map(v));
                    tag(
                        buf,
                        g.right(),
                        y,
                        AXIS_W,
                        &format!("{v:.1}"),
                        self.theme.tag(color),
                    );
                }
            }
            SubPane::Macd => {
                let lbl = format!(
                    " MACD({},{},{}) ",
                    self.indicators.macd_fast,
                    self.indicators.macd_slow,
                    self.indicators.macd_signal
                );
                put_str_clamped(buf, g.plot.x + 1, top - 1, g.right(), &lbl, muted);
                let pts = macd(
                    &closes,
                    self.indicators.macd_fast,
                    self.indicators.macd_slow,
                    self.indicators.macd_signal,
                );
                let vis = &pts[g.start..end];
                let mut bound = 0.0f64;
                for p in vis.iter().flatten() {
                    bound = bound
                        .max(p.macd.abs())
                        .max(p.signal.abs())
                        .max(p.hist.abs());
                }
                if !is_pos(bound) {
                    return;
                }
                bound *= 1.1;
                let max_hr = g.sub_h as i64 * 2 - 1;
                let map = |v: f64| {
                    (((bound - v) / (2.0 * bound)).clamp(0.0, 1.0) * max_hr as f64).round() as i64
                };
                let zero_hr = map(0.0);
                let zero_y = top + row_of(zero_hr);
                for x in g.plot.x..g.right() {
                    put(buf, x, zero_y, "┄", grid);
                }

                let mut flags = vec![0u8; g.sub_h as usize];
                for (i, pt) in vis.iter().enumerate() {
                    let Some(pt) = pt else { continue };
                    let hhr = map(pt.hist);
                    let (a, b) = (zero_hr.min(hhr), zero_hr.max(hhr));
                    flags.fill(0);
                    for hr in a..=b {
                        flags[(hr / 2) as usize] |= if hr % 2 == 0 { 1 } else { 2 };
                    }
                    let style = Style::new().fg(if pt.hist >= 0.0 {
                        self.theme.up_vol
                    } else {
                        self.theme.down_vol
                    });
                    let (bx0, bx1) = g.body_cols(i);
                    for (r, fl) in flags.iter().enumerate() {
                        let sym = match fl {
                            3 => "█",
                            1 => "▀",
                            2 => "▄",
                            _ => continue,
                        };
                        for x in bx0..=bx1 {
                            put(buf, x, top + r as u16, sym, style);
                        }
                    }
                }

                let m_line: Vec<Option<f64>> = vis.iter().map(|p| p.map(|x| x.macd)).collect();
                let s_line: Vec<Option<f64>> = vis.iter().map(|p| p.map(|x| x.signal)).collect();
                draw_curve(
                    buf,
                    g,
                    &s_line,
                    top,
                    g.sub_h,
                    map,
                    Style::new().fg(self.theme.ma[1]),
                );
                draw_curve(
                    buf,
                    g,
                    &m_line,
                    top,
                    g.sub_h,
                    map,
                    Style::new().fg(self.theme.accent),
                );

                if let Some(last) = vis.iter().rev().flatten().next() {
                    let col = if last.hist >= 0.0 {
                        self.theme.up
                    } else {
                        self.theme.down
                    };
                    let y = top + row_of(map(last.macd));
                    let lbl = if last.macd.abs() >= 1.0 {
                        format!("{:.1}", last.macd)
                    } else {
                        format!("{:.4}", last.macd)
                    };
                    tag(buf, g.right(), y, AXIS_W, &lbl, self.theme.tag(col));
                }
            }
            SubPane::Cvd => {
                put_str_clamped(buf, g.plot.x + 1, top - 1, g.right(), " CVD ", muted);
                let vis_candles = &self.candles[g.start..end];
                let pts = cvd(vis_candles);
                if pts.is_empty() {
                    return;
                }
                let lo = pts.iter().map(|p| p.cum).fold(f64::MAX, f64::min);
                let hi = pts.iter().map(|p| p.cum).fold(f64::MIN, f64::max);
                let span = (hi - lo).max(1e-9);
                let lo = lo - span * 0.1;
                let hi = hi + span * 0.1;
                let max_hr = g.sub_h as i64 * 2 - 1;
                let map = |v: f64| {
                    (((hi - v) / (hi - lo)).clamp(0.0, 1.0) * max_hr as f64).round() as i64
                };

                if lo < 0.0 && hi > 0.0 {
                    let zy = top + row_of(map(0.0));
                    for x in g.plot.x..g.right() {
                        put(buf, x, zy, "┄", grid);
                    }
                }

                let last_cum = pts.last().map_or(0.0, |p| p.cum);
                let col = if last_cum >= 0.0 {
                    self.theme.up
                } else {
                    self.theme.down
                };
                let vals: Vec<Option<f64>> = pts.iter().map(|p| Some(p.cum)).collect();
                draw_curve(buf, g, &vals, top, g.sub_h, map, Style::new().fg(col));
                let y = top + row_of(map(last_cum));
                let sign = if last_cum >= 0.0 { "+" } else { "-" };
                tag(
                    buf,
                    g.right(),
                    y,
                    AXIS_W,
                    &format!("{sign}{}", fmt_vol(last_cum.abs())),
                    self.theme.tag(col),
                );
            }
            SubPane::StochRsi => {
                let lbl = format!(" StochRSI({}) ", self.indicators.rsi_period);
                put_str_clamped(buf, g.plot.x + 1, top - 1, g.right(), &lbl, muted);
                let pts = stoch_rsi(&closes, self.indicators.rsi_period, 14, 3, 3);
                let vis = &pts[g.start..end];
                let max_hr = g.sub_h as i64 * 2 - 1;
                let map = |v: f64| {
                    (((100.0 - v.clamp(0.0, 100.0)) / 100.0) * max_hr as f64).round() as i64
                };
                for lvl in [80.0, 20.0] {
                    let y = top + row_of(map(lvl));
                    for x in g.plot.x..g.right() {
                        put(buf, x, y, "┄", grid);
                    }
                    axis_label(buf, g, y, &format!("{lvl:.0}"), muted);
                }
                let k_line: Vec<Option<f64>> = vis.iter().map(|p| p.map(|x| x.k)).collect();
                let d_line: Vec<Option<f64>> = vis.iter().map(|p| p.map(|x| x.d)).collect();
                draw_curve(
                    buf,
                    g,
                    &d_line,
                    top,
                    g.sub_h,
                    map,
                    Style::new().fg(self.theme.ma[1]),
                );
                draw_curve(
                    buf,
                    g,
                    &k_line,
                    top,
                    g.sub_h,
                    map,
                    Style::new().fg(self.theme.accent),
                );
                if let Some(last) = vis.iter().rev().flatten().next() {
                    let col = if last.k >= 80.0 {
                        self.theme.down
                    } else if last.k <= 20.0 {
                        self.theme.up
                    } else {
                        self.theme.accent
                    };
                    let y = top + row_of(map(last.k));
                    tag(
                        buf,
                        g.right(),
                        y,
                        AXIS_W,
                        &format!("{:.0}", last.k),
                        self.theme.tag(col),
                    );
                }
            }
            SubPane::Oi => {
                put_str_clamped(buf, g.plot.x + 1, top - 1, g.right(), " OI ", muted);
                if self.oi_hist.is_empty() {
                    let y = top + row_of(g.sub_h as i64 - 1);
                    put_str_clamped(
                        buf,
                        g.plot.x + 1,
                        y,
                        g.right(),
                        t!("Loading OI history…"),
                        muted,
                    );
                    return;
                }
                let pts = self.oi_hist;
                let first_v = pts[0].oi;
                let last_v = pts[pts.len() - 1].oi;
                let lo = pts.iter().map(|p| p.oi).fold(f64::MAX, f64::min);
                let hi = pts.iter().map(|p| p.oi).fold(f64::MIN, f64::max);
                let span = (hi - lo).max(1e-9);
                let max_hr = g.sub_h as i64 * 2 - 1;
                let hr_of =
                    |v: f64| (((hi - v) / span).clamp(0.0, 1.0) * max_hr as f64).round() as i64;
                // The series has its own time axis: each column samples one point from the series
                let (cols, n) = (g.plot.width as usize, pts.len());
                let col_pt = |col: usize| col * (n - 1) / (cols - 1).max(1);
                let rising = last_v >= first_v;
                let line = Style::new().fg(if rising {
                    self.theme.up
                } else {
                    self.theme.down
                });
                let fill = Style::new().fg(if rising {
                    self.theme.up_vol
                } else {
                    self.theme.down_vol
                });

                let mut prev: Option<i64> = None;
                for col in 0..cols {
                    let hr = hr_of(pts[col_pt(col)].oi);
                    let x = g.plot.x + col as u16;
                    // Line includes the vertical connection: mark the top/bottom half separately per row
                    let (a, b) = match prev {
                        Some(p) if (p - hr).abs() > 1 => (hr.min(p), hr.max(p)),
                        _ => (hr, hr),
                    };
                    let mut flags = vec![0u8; g.sub_h as usize];
                    for h in a..=b {
                        flags[(h / 2) as usize] |= if h % 2 == 0 { 1 } else { 2 };
                    }
                    for (r, f) in flags.iter().enumerate() {
                        let sym = match f {
                            3 => "█",
                            1 => "▀",
                            2 => "▄",
                            _ => continue,
                        };
                        put(buf, x, top + r as u16, sym, line);
                    }
                    // Area fill below the line
                    for y in top + row_of(b) + 1..top + g.sub_h {
                        put(buf, x, y, "░", fill);
                    }
                    prev = Some(hr);
                }

                let chg = if first_v > 0.0 {
                    (last_v / first_v - 1.0) * 100.0
                } else {
                    0.0
                };
                let sign = if chg >= 0.0 { "+" } else { "-" };
                let lbl = format!("{}{:.2}%", sign, chg.abs());
                let col = if rising {
                    self.theme.up
                } else {
                    self.theme.down
                };
                let y = top + row_of(hr_of(last_v));
                tag(buf, g.right(), y, AXIS_W, &lbl, self.theme.tag(col));
                // Time span covered by the series (not aligned with the candle axis)
                let span_lbl = format!(
                    " {} → {} ",
                    fmt_clock(pts[0].ts),
                    fmt_clock(pts[pts.len() - 1].ts)
                );
                put_str_clamped(buf, g.plot.x + 5, top - 1, g.right(), &span_lbl, muted);
            }
        }
    }
}
