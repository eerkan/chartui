//! Chart engine: candle / Heikin-Ashi / line-area, log scale, percent axis, SMA/EMA/Bollinger/VWAP,
//! VPVR (Volume Profile + POC), Fibonacci, Ichimoku cloud, market structure (BOS/CHoCH) and candle
//! patterns, session lines, estimated liquidation bands, support/resistance & trend lines,
//! volume, RSI/MACD/CVD/StochRSI/OI sub-panes, alert & position lines, measurement ruler,
//! crosshair.

mod annotations;
mod axis;
mod canvas;
mod drawings;
mod overlays;
mod panes;

pub use axis::{fmt_time_tag, price_ticks, time_ticks};
use canvas::axis_label;
use canvas::blank;
use canvas::body_rows;
use canvas::draw_curve;
use canvas::max_volume;
use canvas::put;
use canvas::row_of;

use ratatui::buffer::Buffer;

use ratatui::layout::Rect;

use ratatui::style::{Modifier, Style};

use ratatui::widgets::Widget;

use std::collections::VecDeque;

use crate::app::{
    Alert, Candle, ChartMode, HLine, IndicatorConfig, Liquidation, OiPoint, PendingTrend,
    Position as TradePos, Ruler, SubPane, TrendLine, View, candles_that_fit, fmt_pct_dec,
    fmt_price, fmt_vol, window,
};

use crate::indicators::KUMO_SHIFT;
use crate::indicators::heikin_ashi;

use crate::num::{is_pos_finite, is_range};

use crate::sessions::Session;
use crate::strategy::{BacktestSettings, StrategyId};

use crate::theme::Theme;

/// Width of the price axis on the right (columns)
pub const AXIS_W: u16 = 11;

/// Columns kept free at the right edge of the plot: room for the Ichimoku cloud that lies ahead
/// of the candles while the window is at the live end. 26 candles' worth, but never more than a
/// quarter of the plot. Scrolled back by one candle the room is gone and the candles fill the
/// plot again: a room that shrank step by step could not keep the candle under the cursor in
/// place when zooming.
#[must_use]
pub fn future_cols(plot_w: u16, pitch: usize, view: &View) -> u16 {
    if !view.show_ichimoku || view.offset > 0 {
        return 0;
    }
    (KUMO_SHIFT * pitch.max(1)).min(usize::from(plot_w) / 4) as u16
}

/// Chart geometry computed for a single render; mouse handling and drawing use the same values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChartGeom {
    /// The full area allotted to the chart
    pub area: Rect,
    /// Plot area (excluding the axes)
    pub plot: Rect,
    /// Height of the price section (rows)
    pub price_h: u16,
    /// Height of the volume section; `0` = off
    pub vol_h: u16,
    /// Height of the sub-pane; `0` = off
    pub sub_h: u16,
    /// Column width of one candle
    pub pitch: usize,
    /// Series index of the first visible candle
    pub start: usize,
    /// Number of visible candles
    pub n: usize,
    /// Bottom of the visible price range
    pub lo: f64,
    /// Top of the visible price range
    pub hi: f64,
    /// The price axis is logarithmic
    pub log_scale: bool,
    /// Columns kept free at the right edge of the plot for what lies ahead (see
    /// [`future_cols`]); no candle is drawn there. With the live edge pinned, the newest candle
    /// stays at the left side of this room
    pub future: u16,
}

/// Computes geometry for the area and view; `None` if the area is too small for a minimal chart.
pub fn geom(area: Rect, total: usize, view: &View) -> Option<ChartGeom> {
    let plot_w = area.width.checked_sub(AXIS_W).filter(|w| *w >= 8)?;
    let plot_h = area.height.checked_sub(1).filter(|h| *h >= 8)?;
    // The window always fills the plot area: the zoom level is the candle width
    let pitch = view.pitch.max(1);
    let future = future_cols(plot_w, pitch, view);
    let (start, n) = window(total, candles_that_fit(plot_w - future, pitch), view.offset);

    let sub_h = if view.sub_pane != SubPane::None && plot_h >= 18 {
        (plot_h / 5).clamp(4, 7)
    } else {
        0
    };
    let sub_total = sub_h + u16::from(sub_h > 0);
    let vol_h = if view.show_volume && plot_h >= 14 + sub_total {
        if sub_h > 0 {
            (plot_h / 6).clamp(2, 6)
        } else {
            (plot_h / 5).clamp(2, 8)
        }
    } else {
        0
    };
    let vol_total = vol_h + u16::from(vol_h > 0);
    let price_h = plot_h
        .checked_sub(vol_total + sub_total)
        .filter(|h| *h >= 5)?;
    (n > 0).then(|| ChartGeom {
        area,
        plot: Rect::new(area.x, area.y, plot_w, plot_h),
        price_h,
        vol_h,
        sub_h,
        pitch,
        start,
        n,
        lo: 0.0,
        hi: 1.0,
        log_scale: view.log_scale,
        future,
    })
}

// ----------------------------------------------------------------------------
impl ChartGeom {
    /// First column to the right of the plot area (where the last candle ends).
    #[must_use]
    pub const fn right(&self) -> u16 {
        self.plot.x + self.plot.width
    }
    /// Column right of the last candle's column: the plot's right edge without the future.
    #[must_use]
    pub const fn edge(&self) -> u16 {
        self.right() - self.future
    }
    /// Left column of the candle at index `i`.
    pub fn x_of(&self, i: usize) -> u16 {
        // An index outside the window saturates at the last candle's column (instead of
        // overflowing)
        self.edge() - (self.n.saturating_sub(i) * self.pitch) as u16
    }
    /// Center column of the candle at index `i`.
    pub fn center_x(&self, i: usize) -> u16 {
        self.x_of(i) + ((self.pitch - 1) / 2) as u16
    }
    /// (First, last) columns of the candle body at index `i`.
    #[must_use]
    pub fn body_cols(&self, i: usize) -> (u16, u16) {
        let x0 = self.x_of(i);
        let w = if self.pitch >= 3 {
            self.pitch - 1
        } else {
            self.pitch
        } as u16;
        (x0, x0 + w - 1)
    }
    /// Index of the candle at column `x`; `None` when it is in a gap.
    pub fn candle_at(&self, x: u16) -> Option<usize> {
        let right = self.edge();
        let first = right.checked_sub((self.n * self.pitch) as u16)?;
        if x < first || x >= right {
            return None;
        }
        Some(self.n - 1 - (right - 1 - x) as usize / self.pitch)
    }
    /// First row of the volume section.
    #[must_use]
    pub fn vol_top(&self) -> u16 {
        self.plot.y + self.price_h + u16::from(self.vol_h > 0)
    }
    /// First row of the sub-pane.
    pub fn sub_top(&self) -> u16 {
        let after_vol = self.plot.y + self.price_h + self.vol_h + u16::from(self.vol_h > 0);
        after_vol + u16::from(self.sub_h > 0)
    }
    /// Time axis row.
    pub const fn time_y(&self) -> u16 {
        self.area.y + self.area.height - 1
    }
    const fn max_hr(&self) -> i64 {
        self.price_h as i64 * 2 - 1
    }
    fn use_log(&self) -> bool {
        self.log_scale && self.lo > 0.0 && self.hi > self.lo
    }
    /// Vertical position of a price in half-row units (0 = top).
    #[must_use]
    pub fn y2(&self, price: f64) -> i64 {
        let t = if self.use_log() {
            let lhi = self.hi.ln();
            let llo = self.lo.ln();
            ((lhi - price.max(1e-12).ln()) / (lhi - llo)).clamp(0.0, 1.0)
        } else if self.hi > self.lo {
            ((self.hi - price) / (self.hi - self.lo)).clamp(0.0, 1.0)
        } else {
            // Single-price range (only with hand-built geometry): middle row
            0.5
        };
        (t * self.max_hr() as f64).round() as i64
    }
    /// Price of a vertical position given in half-row units.
    pub fn price_at(&self, hr: i64) -> f64 {
        let max_hr = self.max_hr();
        let frac = hr.clamp(0, max_hr) as f64 / max_hr as f64;
        if self.use_log() {
            let lhi = self.hi.ln();
            let llo = self.lo.ln();
            (lhi - frac * (lhi - llo)).exp()
        } else {
            self.hi - frac * (self.hi - self.lo)
        }
    }
}

/// Computes the padded (low, high) price range of a candle slice; `(0.0, 1.0)` with no valid data.
#[must_use]
pub fn price_range(candles: &[Candle], start: usize, n: usize) -> (f64, f64) {
    let slice = candles.get(start..start + n).unwrap_or(&[]);
    let (mut lo, mut hi) = (f64::MAX, f64::MIN);
    for c in slice {
        if !c.low.is_finite() || !c.high.is_finite() {
            continue;
        }
        lo = lo.min(c.low);
        hi = hi.max(c.high);
    }
    if hi.is_nan() || lo.is_nan() || hi < lo {
        return (0.0, 1.0);
    }
    let span = (hi - lo).max(hi.abs() * 2e-4).max(1e-9);
    let pad_lo = (lo - span * 0.08).max(if lo > 0.0 { lo * 0.5 } else { lo - span * 0.08 });
    (pad_lo, hi + span * 0.12)
}

/// Rounds a raw step to a round step (a multiple of 1, 2, 2.5, 5, 10).
#[must_use]
pub fn nice_step(raw: f64) -> f64 {
    if !is_pos_finite(raw) {
        return 1.0;
    }
    let exp = 10f64.powf(raw.log10().floor());
    let f = raw / exp;
    [1.0, 2.0, 2.5, 5.0, 10.0]
        .into_iter()
        .min_by(|a, b| {
            let da = (f / a).ln().abs();
            let db = (f / b).ln().abs();
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        })
        .unwrap_or(1.0)
        * exp
}

/// Price grid lines; empty if the range is invalid.
#[must_use]
pub fn grid_prices(lo: f64, hi: f64, price_h: u16) -> Vec<f64> {
    if !is_range(lo, hi) {
        return Vec::new();
    }
    let step = nice_step((hi - lo) / (price_h as f64 / 4.0).max(1.0));
    let first = (lo / step).ceil();
    let count = ((hi - lo) / step).ceil() as i64 + 2;
    (0..count)
        .map(|k| (first + k as f64) * step)
        .take_while(|p| *p <= hi + step * 1e-9)
        .filter(|p| *p >= lo - step * 1e-9)
        .collect()
}

/// Drawing input of a single chart pane.
#[derive(Debug)]
pub struct CandleChart<'a> {
    /// All candles of the series; the window is selected via `geom.start..`
    pub candles: &'a [Candle],
    /// Geometry
    pub geom: ChartGeom,
    /// Mouse position (terminal column, row)
    pub hover: Option<(u16, u16)>,
    /// Color palette
    pub theme: &'a Theme,
    /// Number of price decimals
    pub decimals: usize,
    /// Timeframe length (ms)
    pub tf_ms: i64,
    /// Chart mode
    pub mode: ChartMode,
    /// Indicator parameters
    pub indicators: IndicatorConfig,
    /// Whether to draw moving averages
    pub ma: bool,
    /// Whether to draw EMAs
    pub ema: bool,
    /// Whether to draw Bollinger bands
    pub bb: bool,
    /// Whether to draw VWAP
    pub vwap: bool,
    /// Whether to draw the volume profile
    pub vpvr: bool,
    /// Whether to draw Fibonacci levels
    pub fib: bool,
    /// Whether to draw Supertrend
    pub supertrend: bool,
    /// Whether to draw divergence markers
    pub show_div: bool,
    /// Backtest strategy to mark on the chart
    pub backtest: Option<StrategyId>,
    /// Costs and sides of the backtest
    pub backtest_settings: BacktestSettings,
    /// Candles the backtest reads: all but the one that is still forming
    pub closed: usize,
    /// Whether to draw the Ichimoku cloud
    pub ichimoku: bool,
    /// Whether to draw market structure
    pub structure: bool,
    /// Whether to draw session lines
    pub sessions: bool,
    /// Whether to draw liquidation clusters and the forced liquidations reported by the exchange
    pub liq: bool,
    /// Forced liquidations reported by the exchange for the symbol
    pub liquidations: &'a VecDeque<Liquidation>,
    /// Sessions of the settings, drawn next to the built-in ones
    pub custom_sessions: &'a [Session],
    /// Open sub-pane
    pub sub_pane: SubPane,
    /// Open paper trading positions of the selected symbol (`PENT`/`PTP`/`PSL`/`PLIQ` lines)
    pub paper_positions: &'a [TradePos],
    /// Historical open interest series for the OI sub-pane (has its own time axis)
    pub oi_hist: &'a [OiPoint],
    /// Last price and direction of the last candle (`true` = up)
    pub last: Option<(f64, bool)>,
    /// 24-hour high
    pub hi24: Option<f64>,
    /// 24-hour low
    pub lo24: Option<f64>,
    /// Alerts of the pair
    pub alerts: &'a [Alert],
    /// Tracked position of the pair
    pub position: Option<&'a TradePos>,
    /// Horizontal lines
    pub hlines: &'a [HLine],
    /// Trend lines
    pub trendlines: &'a [TrendLine],
    /// Trend line left unfinished
    pub pending_trend: Option<PendingTrend>,
    /// Open ruler measurement
    pub ruler: Option<Ruler>,
    /// Note written to the left of the time axis (dates of the history range and a hint about
    /// returning to live data)
    pub window_note: Option<&'a str>,
    /// Reference price of the percent axis: the change is written as 0% relative to this price
    /// (usually the open of the first candle in the visible window). `None` = the axis shows
    /// prices. Only the unit of the grid and crosshair labels changes; the last price, alert and
    /// position labels keep prices
    pub percent_base: Option<f64>,
}

// ----------------------------------------------------------------------------
impl CandleChart<'_> {
    /// (Reference, decimal digit count) of the percent axis; `None` when the axis shows prices.
    ///
    /// Labels are written with one extra decimal digit (1–4), enough to tell apart adjacent grid
    /// steps and to stay readable: `+0.073%` in a narrow window, `+2.5%` in a wide one.
    fn percent_axis(&self) -> Option<(f64, usize)> {
        let base = self.percent_base.filter(|b| is_pos_finite(*b))?;
        let g = self.geom;
        let price_step = nice_step((g.hi - g.lo) / (g.price_h as f64 / 4.0).max(1.0));
        let raw = (-(price_step / base * 100.0).log10()).ceil() + 1.0;
        Some((base, raw.clamp(1.0, 4.0) as usize))
    }
    /// Price axis label: the change relative to the reference on a percent axis, otherwise the
    /// price.
    fn axis_text(&self, price: f64) -> String {
        match self.percent_axis() {
            Some((base, decimals)) => fmt_pct_dec((price / base - 1.0) * 100.0, decimals),
            None => fmt_price(price, self.decimals),
        }
    }
    /// Scale type written in the corner of the axis; `None` on the standard scale. The tag tells
    /// the real unit of the labels: like the labels it falls back to prices when the reference is
    /// invalid.
    fn scale_tag(&self) -> Option<&'static str> {
        match (self.geom.log_scale, self.percent_axis().is_some()) {
            (true, true) => Some("LOG %"),
            (true, false) => Some("LOG"),
            (false, true) => Some("%"),
            (false, false) => None,
        }
    }
    fn ticks(&self) -> Vec<(usize, String)> {
        match self.mode.price_chart() {
            // The columns of a price-based chart are not evenly spaced in time
            Some(_) => price_ticks(
                self.candles,
                self.geom.start,
                self.geom.n,
                self.tf_ms,
                self.geom.pitch,
            ),
            None => time_ticks(
                self.candles,
                self.geom.start,
                self.geom.n,
                self.tf_ms,
                self.geom.pitch,
            ),
        }
    }
    fn draw_grid(&self, buf: &mut Buffer) {
        let g = self.geom;
        let grid = Style::new().fg(self.theme.grid);
        let mut last_row: Option<u16> = None;
        for p in grid_prices(g.lo, g.hi, g.price_h) {
            let y = g.plot.y + row_of(g.y2(p));
            if Some(y) == last_row {
                continue;
            }
            last_row = Some(y);
            for x in g.plot.x..g.right() {
                if blank(buf, x, y) {
                    put(buf, x, y, "┄", grid);
                }
            }
        }
        for (i, _) in self.ticks() {
            let x = g.center_x(i);
            for y in g.plot.y..g.plot.y + g.price_h {
                if blank(buf, x, y) {
                    put(buf, x, y, "┊", grid);
                }
            }
        }
    }
    fn draw_series(&self, buf: &mut Buffer) {
        match self.mode {
            // Bricks, Line Break columns, range bars and volume bars are candles; a brick and a
            // column have no wick
            ChartMode::Candles
            | ChartMode::Renko
            | ChartMode::LineBreak
            | ChartMode::RangeBars
            | ChartMode::VolumeBars => self.draw_candles(buf, self.candles),
            ChartMode::HeikinAshi => {
                let end = (self.geom.start + self.geom.n).min(self.candles.len());
                let ha = heikin_ashi(&self.candles[..end]);
                self.draw_candles(buf, &ha);
            }
            ChartMode::Kagi => self.draw_kagi(buf),
            ChartMode::PointFigure => self.draw_point_figure(buf),
            ChartMode::Line => self.draw_line_area(buf),
        }
    }
    /// Point & Figure chart: one column per unit with a letter on every row between its two
    /// edges, `X` for a rising column and `O` for a falling one.
    fn draw_point_figure(&self, buf: &mut Buffer) {
        let g = self.geom;
        for i in 0..g.n {
            let Some(c) = self.candles.get(g.start + i) else {
                break;
            };
            let rising = c.close >= c.open;
            let (letter, color) = if rising {
                ("X", self.theme.up)
            } else {
                ("O", self.theme.down)
            };
            let style = Style::new().fg(color);
            let (x0, x1) = g.body_cols(i);
            let top = row_of(g.y2(c.close.max(c.open).min(g.hi)));
            let bottom = row_of(g.y2(c.close.min(c.open).max(g.lo))).max(top);
            for y in top..=bottom {
                for x in x0..=x1 {
                    put(buf, x, g.plot.y + y, letter, style);
                }
            }
        }
    }
    /// Kagi chart: one vertical line per move, joined to the previous move by a horizontal step
    /// at the turning point; a move takes the colour of its direction.
    fn draw_kagi(&self, buf: &mut Buffer) {
        let g = self.geom;
        for i in 0..g.n {
            let Some(c) = self.candles.get(g.start + i) else {
                break;
            };
            let style = Style::new().fg(if c.close >= c.open {
                self.theme.up
            } else {
                self.theme.down
            });
            let cx = g.center_x(i);
            // The step lies at this move's open, from the previous move's column; when that move
            // is outside the window it comes from the left edge. The first move has none.
            let from = if g.start + i == 0 {
                cx
            } else if i == 0 {
                g.plot.x
            } else {
                g.center_x(i - 1) + 1
            };
            let y = g.plot.y + row_of(g.y2(c.open));
            for x in from..cx {
                put(buf, x, y, "─", style);
            }
            let (wt, wb) = (g.y2(c.high), g.y2(c.low));
            for hr in wt..=wb {
                let sym = match (hr == wt && hr % 2 == 1, hr == wb && hr % 2 == 0) {
                    (true, false) => "╵",
                    (false, true) => "╷",
                    _ => "│",
                };
                put(buf, cx, g.plot.y + row_of(hr), sym, style);
            }
        }
    }
    fn draw_candles(&self, buf: &mut Buffer, src: &[Candle]) {
        let g = self.geom;
        let up = Style::new().fg(self.theme.up);
        let down = Style::new().fg(self.theme.down);
        let mut flags = vec![0u8; g.price_h as usize];
        for i in 0..g.n {
            let Some(c) = src.get(g.start + i) else { break };
            let style = if c.close >= c.open { up } else { down };
            let cx = g.center_x(i);
            let (bx0, bx1) = g.body_cols(i);

            let wt = g.y2(c.high);
            let wb = g.y2(c.low);
            for hr in wt..=wb {
                let sym = match (hr == wt && hr % 2 == 1, hr == wb && hr % 2 == 0) {
                    (true, false) => "╵",
                    (false, true) => "╷",
                    _ => "│",
                };
                put(buf, cx, g.plot.y + row_of(hr), sym, style);
            }

            let (top, bot) = body_rows(g, c);
            flags.fill(0);
            for hr in top..=bot {
                flags[(hr / 2) as usize] |= if hr % 2 == 0 { 1 } else { 2 };
            }
            for (row, f) in flags.iter().enumerate() {
                let sym = match f {
                    3 => "█",
                    1 => "▀",
                    2 => "▄",
                    _ => continue,
                };
                let y = g.plot.y + row as u16;
                for x in bx0..=bx1 {
                    put(buf, x, y, sym, style);
                }
            }
        }
    }
    fn draw_line_area(&self, buf: &mut Buffer) {
        let g = self.geom;
        let slice = self.candles.get(g.start..g.start + g.n).unwrap_or(&[]);
        let Some((first, rest)) = slice.split_first() else {
            return;
        };
        let last_close = rest.last().map_or(first.close, |c| c.close);
        let rising = last_close >= first.close;
        let line_col = if rising {
            self.theme.up
        } else {
            self.theme.down
        };
        let fill_col = if rising {
            self.theme.up_vol
        } else {
            self.theme.down_vol
        };

        let fill_style = Style::new().fg(fill_col);
        let bottom_y = g.plot.y + g.price_h;
        for (i, c) in slice.iter().enumerate() {
            let row = g.plot.y + row_of(g.y2(c.close));
            let (x0, x1) = g.body_cols(i);
            for y in (row + 1)..bottom_y {
                for x in x0..=x1 {
                    put(buf, x, y, "░", fill_style);
                }
            }
        }
        let vals: Vec<Option<f64>> = slice.iter().map(|c| Some(c.close)).collect();
        draw_curve(
            buf,
            g,
            &vals,
            g.plot.y,
            g.price_h,
            |v| g.y2(v),
            Style::new().fg(line_col),
        );
    }
    fn draw_axis(&self, buf: &mut Buffer) {
        let g = self.geom;
        let muted = Style::new().fg(self.theme.muted);
        let tag_row = self.last.map(|(p, _)| g.plot.y + row_of(g.y2(p)));

        let mut last_row: Option<u16> = None;
        for p in grid_prices(g.lo, g.hi, g.price_h) {
            let y = g.plot.y + row_of(g.y2(p));
            if Some(y) == last_row || Some(y) == tag_row {
                continue;
            }
            last_row = Some(y);
            axis_label(buf, g, y, &self.axis_text(p), muted);
        }

        let dim = Style::new().fg(self.theme.dim);
        for (p, name) in [(self.hi24, "Y"), (self.lo24, "D")] {
            let Some(p) = p.filter(|p| *p > g.lo && *p < g.hi) else {
                continue;
            };
            let y = g.plot.y + row_of(g.y2(p));
            if Some(y) == tag_row {
                continue;
            }
            for x in g.plot.x..g.right() {
                if blank(buf, x, y) {
                    put(buf, x, y, "╌", dim);
                }
            }
            axis_label(
                buf,
                g,
                y,
                &format!("{name} {}", fmt_price(p, self.decimals)),
                dim,
            );
        }

        if g.vol_h > 0 {
            let slice = self.candles.get(g.start..g.start + g.n).unwrap_or(&[]);
            let vmax = max_volume(slice);
            if vmax > 0.0 {
                axis_label(buf, g, g.vol_top(), &fmt_vol(vmax), muted);
            }
        }

        // If the scale is not standard, show its type in the corner of the axis
        if let Some(tag) = self.scale_tag() {
            axis_label(
                buf,
                g,
                g.time_y(),
                tag,
                Style::new()
                    .fg(self.theme.accent)
                    .add_modifier(Modifier::BOLD),
            );
        }
    }
}

// ----------------------------------------------------------------------------
impl Widget for CandleChart<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let g = self.geom;
        if g.n == 0 || area.is_empty() || g.price_h < 3 {
            return;
        }
        self.draw_grid(buf);
        let poc = self.draw_vpvr(buf);
        let session_labels = self.draw_sessions(buf);
        self.draw_ichimoku(buf);
        self.draw_fib(buf);
        self.draw_series(buf);
        self.draw_volume(buf);
        self.draw_overlays(buf);
        self.draw_structure(buf);
        self.draw_liq(buf);
        self.draw_liq_prints(buf);
        self.draw_sub_pane(buf);
        self.draw_time_axis(buf);
        self.draw_axis(buf);
        if let Some(p) = poc {
            self.draw_poc(buf, p);
        }
        // Labels stay above the series and the layers, below the drawings' own labels
        self.draw_fib_labels(buf);
        self.draw_drawings(buf);
        self.draw_levels(buf);
        self.draw_session_labels(buf, &session_labels);
        if let Some((price, up)) = self.last {
            self.draw_last(buf, price, up);
        }
        if let Some(r) = self.ruler {
            self.draw_ruler(buf, r);
        }
        if let Some((mx, my)) = self.hover {
            self.draw_crosshair(buf, mx, my);
        }
    }
}
