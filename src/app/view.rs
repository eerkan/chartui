//! View state: window, zooming, panning, modals and workspace desks.

use super::App;
use super::daterange::{RangePlan, plan_range};
use super::enums::ChartMode;
use super::enums::LayoutMode;
use super::enums::Severity;
use super::enums::Side;
use super::enums::SubPane;
use super::market::Candle;
use super::market::KLINE_CAP;
use super::now_ms;
use super::scanner::ScannerTab;
use super::timeframe::TF_1M;
use super::timeframe::TF_1S;
use super::timeframe::TIMEFRAMES;
use super::timeframe::Timeframe;
use super::timeframe::tf_by_label;

use serde::{Deserialize, Serialize};

use crate::num::{is_pos, is_range};
use crate::t;

use crate::strategy::StrategyId;

use crate::theme::ThemeId;

/// Custom workspace preset the user can save to the F1–F4 slots
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkspacePreset {
    /// Desk number (1..=4 → F1..F4)
    pub slot: u8,
    /// Name given by the user
    pub name: String,
    /// Timeframe label (`"1h"`)
    pub timeframe: String,
    /// Layout
    pub layout: LayoutMode,
    /// Chart mode
    pub chart_mode: ChartMode,
    /// Sub-pane
    pub sub_pane: SubPane,
    /// Theme
    pub theme: ThemeId,
    /// Moving averages on
    pub show_ma: bool,
    /// EMAs on
    pub show_ema: bool,
    /// Bollinger Bands on
    pub show_bb: bool,
    /// VWAP on
    pub show_vwap: bool,
    /// Volume profile (VPVR) on
    pub show_vpvr: bool,
    /// Fibonacci retracement on
    pub show_fib: bool,
    /// Supertrend on
    pub show_supertrend: bool,
    /// Divergence markers on
    pub show_div: bool,
    /// Ichimoku cloud on
    pub show_ichimoku: bool,
    /// Market structure on
    pub show_structure: bool,
    /// Session bands on
    pub show_sessions: bool,
    /// Liquidation clusters on
    pub show_liq: bool,
    /// Volume on; absent in desks saved by older versions, treated as on
    #[serde(default = "default_true")]
    pub show_volume: bool,
    /// Logarithmic price axis; off in older records
    #[serde(default)]
    pub log_scale: bool,
    /// Price axis shows percent; off in older records
    #[serde(default)]
    pub percent_scale: bool,
    /// Order book price grouping; `0` in older records
    #[serde(default)]
    pub book_group: u8,
    /// Side panel: `Some` user choice, `None` automatic based on width
    pub panel: Option<bool>,
}

/// `true` for `#[serde(default)]`: volume is on by default.
const fn default_true() -> bool {
    true
}

/// Lower bound of candle width (columns): one-column candles, the widest view.
pub const MIN_PITCH: usize = 1;

/// Upper bound of candle width (columns): the narrowest view.
pub const MAX_PITCH: usize = 14;

/// Candle width (columns) used when the user has not zoomed.
pub const AUTO_PITCH: usize = 3;

/// How many candles of `pitch` columns fit in a plot area of `plot_w` columns (at least 1).
///
/// # Examples
///
/// ```
/// use chartui::app::candles_that_fit;
/// assert_eq!(candles_that_fit(170, 3), 56);
/// assert_eq!(candles_that_fit(20, 14), 1);
/// ```
#[must_use]
pub const fn candles_that_fit(plot_w: u16, pitch: usize) -> usize {
    let fit = plot_w as usize / if pitch == 0 { 1 } else { pitch };
    if fit == 0 { 1 } else { fit }
}

/// Multiplier of one zoom step on the price axis.
pub const PRICE_ZOOM_STEP: f64 = 1.25;

/// How far the price scale can zoom in: the visible range may shrink to this fraction of the
/// auto-fit range.
const PRICE_ZOOM_MAX: f64 = 256.0;

/// Shared anchor of consecutive zoom steps: the time kept under the cursor across steps.
///
/// Merged candle times are coarse (the single minute under a 5-minute candle is known); had the
/// anchor been re-read at every step, zooming in and back out would drift the window from where it
/// started. The anchor reads the time of the candle under the cursor at the first step and later
/// steps reuse it; it is re-read when the candle under the cursor changes (panning, new candle).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ZoomAnchor {
    /// Anchor time: the candle at this moment stays under the cursor
    pub time: i64,
    /// Anchor column (distance from the right edge); `None` = right edge at the live end, middle of the window in history
    pub column: Option<u16>,
}

/// Start state of drag panning.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Drag {
    /// Column where the drag started
    pub start_x: u16,
    /// `offset` at the moment the drag started
    pub start_offset: usize,
}

/// Price/time ruler: measurement between a fixed end and a moving end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ruler {
    /// Candle index of the fixed end
    pub anchor_idx: usize,
    /// Price of the fixed end
    pub anchor_price: f64,
    /// Candle index of the moving end
    pub current_idx: usize,
    /// Price of the moving end
    pub current_price: f64,
    /// The ruler is currently being dragged
    pub dragging: bool,
}

/// Open dialog; only one stays open at a time.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Modal {
    /// No dialog
    #[default]
    None,
    /// Help screen
    Help,
    /// Symbol search
    Search {
        /// Search text
        query: String,
        /// Index of the selected result
        cursor: usize,
    },
    /// New alert input
    Alert {
        /// Entered alert text
        input: String,
        /// Active field in the form
        selected: usize,
    },
    /// Tracked position form
    Position {
        /// Position side
        side: Side,
        /// `0` Entry, `1` Quantity, `2` Leverage, `3` TP, `4` SL, `5` Risk ($)
        fields: [String; 6],
        /// Index of the active field (`fields`)
        active: usize,
    },
    /// Market scanner
    Scanner {
        /// Active scanner tab
        tab: ScannerTab,
        /// Selected row
        cursor: usize,
    },
    /// Position summary
    Portfolio {
        /// Selected position
        cursor: usize,
    },
    /// Command line (`:`)
    Command {
        /// Entered command
        input: String,
    },
    /// Backtest
    Backtest {
        /// Selected strategy
        strategy: StrategyId,
        /// Strategy matrix view is open
        matrix: bool,
        /// Parameter sweep view is open
        sweep: bool,
    },
    /// Strategy heatmap
    Heatmap {
        /// Selected row
        cursor: usize,
    },
    /// Correlation table
    Correlation,
    /// Multi-exchange comparison
    Exchanges,
    /// Depth chart
    DepthChart,
    /// Funding history
    FundingHist,
    /// Anomaly radar
    Radar {
        /// Selected event
        cursor: usize,
    },
    /// Paper trading ledger
    Paper {
        /// 0 = Orders & Open Positions, 1 = Journal & Balance Curve
        tab: u8,
        /// Order side
        side: Side,
        /// `0` Limit (empty = market), `1` Quantity, `2` Leverage, `3` TP, `4` SL
        fields: [String; 5],
        /// Index of the active field (`fields`)
        active: usize,
        /// Selected record in the list
        cursor: usize,
    },
    /// Go to date range: start and end text fields
    DateRange {
        /// `0` start, `1` end (local time text)
        fields: [String; 2],
        /// Field being edited (`0` or `1`)
        tab: u8,
        /// Error raised when Enter is pressed, cleared when a field changes
        error: Option<String>,
    },
    /// Indicator settings
    IndSettings {
        /// 11 indicator settings: MA0,MA1,MA2, EMA0,EMA1,EMA2, BBp,BBm, `RSIp`, STp,STm
        fields: [String; 11],
        /// Index of the active field (`fields`)
        active: usize,
    },
}

/// User-adjustable view state; most of it is stored in the configuration file.
#[derive(Clone, Debug)]
pub struct View {
    /// Candle width (columns): zoom level, `MIN_PITCH..=MAX_PITCH`. Each step narrows/widens the
    /// candle by one full column; the chart always fills the plot area.
    pub pitch: usize,
    /// Number of raw candles merged into one column for single-column candles; `1` = merging off.
    /// Once candle width reaches 1, zooming out grows this number (see [`crate::app::merge_steps`]);
    /// in that case `pitch` is always 1. Not saved; reset when the timeframe changes.
    pub agg: usize,
    /// Number of raw candles that fit the last known plot width (for the pan step and going to the oldest candle)
    pub visible: usize,
    /// Distance from the right edge (in candles); `0` = live end
    pub offset: usize,
    /// Volume pane on
    pub show_volume: bool,
    /// Moving averages on
    pub show_ma: bool,
    /// EMAs on
    pub show_ema: bool,
    /// Bollinger Bands on
    pub show_bb: bool,
    /// VWAP on
    pub show_vwap: bool,
    /// Volume profile (VPVR) on
    pub show_vpvr: bool,
    /// Fibonacci retracement on
    pub show_fib: bool,
    /// Supertrend on
    pub show_supertrend: bool,
    /// Divergence markers on
    pub show_div: bool,
    /// Ichimoku cloud on
    pub show_ichimoku: bool,
    /// Market structure on
    pub show_structure: bool,
    /// Session bands on
    pub show_sessions: bool,
    /// Liquidation clusters on
    pub show_liq: bool,
    /// Backtest strategy marked on the chart; `None` = off
    pub backtest_overlay: Option<StrategyId>,
    /// Order book price grouping level (`BOOK_GROUPS` index)
    pub book_group: u8,
    /// Open indicator sub-pane
    pub sub_pane: SubPane,
    /// Chart mode
    pub chart_mode: ChartMode,
    /// Price axis is logarithmic
    pub log_scale: bool,
    /// Price axis shows percent: the open of the first candle in the visible window counts as 0%.
    /// Can be combined with log scale; only the unit of the axis labels changes, the drawing is the same
    pub percent_scale: bool,
    /// Multi-chart layout
    pub layout: LayoutMode,
    /// Color theme
    pub theme: ThemeId,
    /// Side panel: `Some` user choice, `None` automatic based on width
    pub panel: Option<bool>,
    /// Mouse support on
    pub mouse: bool,
    /// Last mouse position (terminal column, row)
    pub hover: Option<(u16, u16)>,
    /// Drag panning in progress
    pub drag: Option<Drag>,
    /// Ruler measurement in progress
    pub ruler: Option<Ruler>,
    /// Manual price scale: while `Some((low, high))` the plot area shows this range; `None` = auto-fit
    /// to the visible candles. Not saved; reset when the symbol or timeframe changes.
    pub price_view: Option<(f64, f64)>,
    /// Price axis being dragged: last cursor row
    pub price_drag: Option<u16>,
    /// The loaded history range will be zoomed on the first frame so that it fully fits
    pub fit_pending: bool,
    /// Time of the last wheel zoom step (Unix ms); rate-limits a flood of wheel events
    pub zoomed_at_ms: i64,
    /// Shared anchor of consecutive zoom steps; not saved
    pub zoom_anchor: Option<ZoomAnchor>,
    /// Bar replay; `None` while the chart is live
    pub replay: Option<Replay>,
}

/// Bar replay: the chart ends at the candle that opened at `at`, as it did at that moment, and
/// moves on candle by candle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Replay {
    /// Open time of the newest candle shown
    pub at: i64,
    /// The candles advance by themselves
    pub playing: bool,
    /// Time between two candles while playing
    pub every_ms: i64,
    /// When the next candle is due while playing (Unix ms)
    pub due: i64,
}

/// Minimum span (milliseconds) between two steps of wheel zoom on time or price. Mice that send one
/// event per detent are slower than this span, so no detent is lost; trackpads and momentum wheels
/// spew dozens of events in a single motion, so unlimited zooming would instantly stick to one end.
pub const WHEEL_STEP_MS: i64 = 70;

impl View {
    /// Price range to draw: returns the manual scale if one is set, otherwise the `auto` values.
    #[must_use]
    pub fn price_window(&self, auto: (f64, f64)) -> (f64, f64) {
        match self.price_view {
            Some((lo, hi)) if is_range(lo, hi) => (lo, hi),
            _ => auto,
        }
    }
}

/// Scales the price range around the `anchor` price by `factor` (`factor > 1` = zoom out).
/// On a logarithmic scale the scaling is logarithmic too; linear when the range or anchor is not positive.
#[must_use]
pub fn scale_price_range(
    range: (f64, f64),
    anchor: f64,
    factor: f64,
    log_scale: bool,
) -> (f64, f64) {
    let (lo, hi) = range;
    if log_scale && is_pos(lo) && is_pos(hi) && is_pos(anchor) {
        let (llo, lhi, la) = (lo.ln(), hi.ln(), anchor.ln());
        (
            (la - (la - llo) * factor).exp(),
            (la + (lhi - la) * factor).exp(),
        )
    } else {
        (
            anchor - (anchor - lo) * factor,
            anchor + (hi - anchor) * factor,
        )
    }
}

/// Height of the range; on a logarithmic scale the logarithmic height.
#[must_use]
fn price_height(lo: f64, hi: f64, log_scale: bool) -> f64 {
    if log_scale && is_pos(lo) && is_pos(hi) {
        (hi / lo).ln()
    } else {
        hi - lo
    }
}

// ----------------------------------------------------------------------------
impl Default for View {
    fn default() -> Self {
        Self {
            pitch: AUTO_PITCH,
            agg: 1,
            visible: 40,
            offset: 0,
            show_volume: true,
            show_ma: true,
            show_ema: false,
            show_bb: false,
            show_vwap: false,
            show_vpvr: false,
            show_fib: false,
            show_supertrend: false,
            show_div: false,
            show_ichimoku: false,
            show_structure: false,
            show_sessions: false,
            show_liq: false,
            backtest_overlay: None,
            book_group: 0,
            sub_pane: SubPane::None,
            chart_mode: ChartMode::Candles,
            log_scale: false,
            percent_scale: false,
            layout: LayoutMode::Single,
            theme: ThemeId::Binance,
            panel: None,
            mouse: true,
            hover: None,
            drag: None,
            ruler: None,
            price_view: None,
            price_drag: None,
            fit_pending: false,
            zoomed_at_ms: 0,
            zoom_anchor: None,
            replay: None,
        }
    }
}

// ----------------------------------------------------------------------------
impl App {
    // ---- Selection -----------------------------------------------------------------

    /// Selected timeframe.
    #[must_use]
    pub const fn tf(&self) -> &'static Timeframe {
        &TIMEFRAMES[self.timeframe]
    }
    /// Number of price decimals of the selected symbol.
    pub fn decimals(&self) -> usize {
        self.info().decimals
    }
    /// Selected symbol/timeframe key (same format as `series`).
    pub fn key(&self) -> (String, usize) {
        (self.info().pair.clone(), self.timeframe)
    }
    /// Number of candles in the selected series.
    #[must_use]
    pub fn total(&self) -> usize {
        self.cur().candles.len()
    }
    /// Changes the selected symbol; resets pan and chart state. Nothing changes on an invalid or identical index.
    pub fn set_symbol(&mut self, i: usize) {
        if i < self.symbols.len() && i != self.symbol {
            self.symbol = i;
            self.generation += 1;
            self.view.offset = 0;
            self.view.drag = None;
            self.view.ruler = None;
            self.view.price_view = None;
            self.view.price_drag = None;
            self.view.replay = None;
            self.view.fit_pending = false;
            self.pending_trend = None;
            self.config_dirty = true;
            self.pin_anchors();
        }
    }
    /// Changes the selected timeframe; resets pan and chart state. The merged zoomed-out view
    /// depends on the timeframe (merging by 5 on 1m loses its meaning on 4h): when the timeframe
    /// changes candles are shown one by one, candle width is kept.
    pub fn set_timeframe(&mut self, i: usize) {
        if i < TIMEFRAMES.len() && i != self.timeframe {
            self.timeframe = i;
            self.generation += 1;
            self.view.offset = 0;
            self.view.agg = 1;
            self.view.replay = None;
            self.view.drag = None;
            self.view.ruler = None;
            self.view.price_view = None;
            self.view.price_drag = None;
            self.view.fit_pending = false;
            self.pending_trend = None;
            self.config_dirty = true;
            self.pin_anchors();
        }
    }
    /// Cycles `delta` steps through the symbol list (wraps around at the ends).
    pub fn cycle_symbol(&mut self, delta: i32) {
        let n = self.symbols.len() as i32;
        if n > 0 {
            self.set_symbol((self.symbol as i32 + delta).rem_euclid(n) as usize);
        }
    }
    /// Cycles `delta` steps through the timeframe list (wraps around at the ends).
    pub fn cycle_timeframe(&mut self, delta: i32) {
        let n = TIMEFRAMES.len() as i32;
        self.set_timeframe((self.timeframe as i32 + delta).rem_euclid(n) as usize);
    }
    /// Symbol indices to show in the multi-chart layout; starts at the selected symbol.
    #[must_use]
    pub fn visible_symbols(&self, max_panes: usize) -> Vec<usize> {
        let count = max_panes.min(self.symbols.len()).max(1);
        (0..count)
            .map(|d| (self.symbol + d) % self.symbols.len())
            .collect()
    }
    /// Whether the side panel is shown at the given terminal width.
    #[must_use]
    pub fn panel_visible(&self, width: u16) -> bool {
        let auto = match self.view.layout {
            LayoutMode::Grid4 | LayoutMode::Mtf4 => width >= 180,
            _ => width >= 118,
        };
        self.view.panel.unwrap_or(auto)
    }
    /// Changes the chart type. A price-based chart (Renko, Line Break, Kagi) shows one unit per
    /// column, so the merged wide view ends with the change. The window keeps its place: the time
    /// at the right edge stays at the right edge, in units on the way in and in candles on the
    /// way out.
    pub fn set_chart_mode(&mut self, mode: ChartMode) {
        let from = self.view.chart_mode;
        if from == mode {
            return;
        }
        let right = self.right_edge();
        self.view.chart_mode = mode;
        self.view.offset = match mode.price_chart() {
            // Into units: the one holding that candle
            Some(_) => self.offset_for_raw(right),
            // Out of units: the last raw candle of the unit at the right edge stays there
            None if from.price_chart().is_some() => {
                self.total().saturating_sub(1).saturating_sub(right)
            }
            None => self.view.offset,
        };
        self.view.agg = 1;
        self.view.zoom_anchor = None;
        self.config_dirty = true;
        // From now on the units of the series start at the same candle
        self.pin_anchors();
    }
    /// The raw candle at the right edge of the window: at the live end the newest candle, even
    /// when the newest candles have not formed a unit yet.
    fn right_edge(&self) -> usize {
        let total = self.raw_total();
        if self.view.chart_mode.price_chart().is_some() && self.view.offset > 0 {
            let shown = self.shown();
            let unit = shown
                .candles()
                .len()
                .saturating_sub(1)
                .saturating_sub(self.view.offset);
            shown
                .raw_span(unit)
                .map_or(total.saturating_sub(1), |s| s.1)
        } else {
            total.saturating_sub(1).saturating_sub(self.view.offset)
        }
    }
    /// The offset in units that puts the unit holding raw candle `right` at the right edge of a
    /// price-based chart. Candles newer than every unit are the live end; candles older than
    /// every unit leave the oldest units in view.
    fn offset_for_raw(&self, right: usize) -> usize {
        let shown = self.shown();
        let units = shown.candles().len();
        match (shown.of_raw(right), shown.raw_span(units.saturating_sub(1))) {
            (Some(u), _) => units.saturating_sub(1).saturating_sub(u),
            (None, Some((_, end))) if right >= end => 0,
            (None, _) => units.saturating_sub(1),
        }
    }
    /// Open time of the raw candle at the right edge of the window.
    pub(crate) fn right_edge_time(&self) -> Option<i64> {
        Some(self.cur().candles.get(self.right_edge())?.open_time)
    }
    /// Keeps the window over the same time after the units under it were rebuilt: the raw
    /// candle with open time `time` returns to the right edge. Does nothing outside a
    /// price-based chart.
    pub(crate) fn place_time(&mut self, time: i64) {
        if self.view.chart_mode.price_chart().is_none() {
            return;
        }
        let idx = self
            .replay_cut(&self.cur().candles)
            .partition_point(|c| c.open_time < time);
        self.view.offset = self.offset_for_raw(idx);
        self.view.zoom_anchor = None;
    }
    /// Number of columns of the selected series that the window moves over: the units of a
    /// price-based chart (its offset counts them), the raw candles otherwise.
    fn column_total(&self) -> usize {
        if self.view.chart_mode.price_chart().is_some() {
            self.shown().candles().len()
        } else {
            self.raw_total()
        }
    }
    /// Refreshes the number of candles that fit the chart width; called every frame. When a
    /// history range was just loaded, zooms it to fit the screen at the first opportunity.
    pub fn sync_visible(&mut self, plot_w: u16) {
        if self.view.fit_pending
            && plot_w > 0
            && self.total() > 0
            && self.in_range()
            && self.cur().loaded
        {
            self.view.pitch = (plot_w as usize / self.total()).clamp(MIN_PITCH, MAX_PITCH);
            self.view.fit_pending = false;
        }
        // `visible` counts raw candles: while merging is on, each shown candle is `agg` raw candles
        self.view.visible = candles_that_fit(plot_w, self.view.pitch).saturating_mul(self.agg());
        // A series that came on screen in another way than through a key has its anchor too
        self.pin_anchors();
    }
    /// Can a wheel zoom step be applied now? At least [`WHEEL_STEP_MS`] is kept between two steps;
    /// events arriving in between count as part of the same wheel motion and are ignored. The first
    /// event is always applied.
    pub fn wheel_zoom_ready(&mut self) -> bool {
        let now = now_ms();
        if now.saturating_sub(self.view.zoomed_at_ms) < WHEEL_STEP_MS {
            return false;
        }
        self.view.zoomed_at_ms = now;
        true
    }
    /// Zooms `steps` steps (positive = zoom out: candles shrink, more of them are visible).
    ///
    /// Uses [`Self::zoom_at`] so the candle under the cursor stays in place; here the anchor is the
    /// last candle at the live end, or the middle of the window when panned into history.
    pub fn zoom(&mut self, steps: i32, plot_w: u16) {
        self.zoom_at(steps, None, plot_w);
    }
    /// Zooms `steps` steps (positive = zoom out); the candle in column `from_right` stays in place on screen.
    ///
    /// Candle width changes by one column per step from 14 down to 1; after that each step merges
    /// more candles into one column (2, 3, 5, 8 … candles on 1m). Zooming out stops when the whole
    /// series fits the screen. Steps are taken one at a time; consecutive ones share the same anchor
    /// (see [`ZoomAnchor`]), so zooming in and back out returns the window to where it was.
    ///
    /// `from_right` is the column's distance from the right edge of the plot area (`0` = last
    /// column); with `None` the anchor is the right edge at the live end (`offset == 0`), otherwise
    /// the middle of the window. Zooming in thus grows around the cursor and zooming out opens the
    /// window to both sides. The window cannot move past the live end: there the last candle stays
    /// at the right edge.
    pub fn zoom_at(&mut self, steps: i32, from_right: Option<u16>, plot_w: u16) {
        if steps == 0 {
            return;
        }
        for _ in 0..steps.unsigned_abs() {
            self.zoom_step(steps > 0, from_right, plot_w);
        }
    }
    /// Auto-fit range for the visible window; `None` when there is no valid data. The range is
    /// computed over the (merged) candles shown in the drawing.
    #[must_use]
    fn auto_price_range(&self, start: usize, n: usize) -> Option<(f64, f64)> {
        let auto = crate::chart::price_range(self.shown().candles(), start, n);
        is_range(auto.0, auto.1).then_some(auto)
    }
    /// Zooms the price axis `steps` steps (positive = zoom out). `anchor` is the price under the
    /// cursor; with `None` the middle of the visible range stays fixed. When the zoomed-out range
    /// again covers all the candles, the scale returns to auto.
    pub fn zoom_price(&mut self, steps: i32, anchor: Option<f64>, start: usize, n: usize) {
        let Some(auto) = self.auto_price_range(start, n) else {
            return;
        };
        let current = self.view.price_window(auto);
        let log_scale = self.view.log_scale;
        let anchor = anchor.filter(|p| p.is_finite()).unwrap_or_else(|| {
            if log_scale && is_pos(current.0) && is_pos(current.1) {
                f64::midpoint(current.0.ln(), current.1.ln()).exp()
            } else {
                f64::midpoint(current.0, current.1)
            }
        });
        let scaled = scale_price_range(current, anchor, PRICE_ZOOM_STEP.powi(steps), log_scale);
        if steps > 0 && scaled.0 <= auto.0 && scaled.1 >= auto.1 {
            self.view.price_view = None;
            return;
        }
        let (too_small, invalid) = (
            price_height(scaled.0, scaled.1, log_scale) * PRICE_ZOOM_MAX
                < price_height(auto.0, auto.1, log_scale),
            !is_range(scaled.0, scaled.1),
        );
        if too_small || invalid {
            return;
        }
        self.view.price_view = Some(scaled);
    }
    /// Pans the price axis by `fraction` of the visible range (positive = up: higher prices become
    /// visible). On the automatic scale this pan turns on the manual scale.
    pub fn pan_price(&mut self, fraction: f64, start: usize, n: usize) {
        let Some(auto) = self.auto_price_range(start, n) else {
            return;
        };
        if !fraction.is_finite() || fraction == 0.0 {
            return;
        }
        let (lo, hi) = self.view.price_window(auto);
        let shifted = if self.view.log_scale && is_pos(lo) && is_pos(hi) {
            let f = (fraction * (hi / lo).ln()).exp();
            (lo * f, hi * f)
        } else {
            let d = fraction * (hi - lo);
            (lo + d, hi + d)
        };
        if is_range(shifted.0, shifted.1) {
            self.view.price_view = Some(shifted);
        }
    }
    /// Re-fits the price axis to the visible candles.
    pub const fn fit_price(&mut self) {
        self.view.price_view = None;
    }
    /// Magnification factor of the manual price scale (auto height / visible height); `None` on auto.
    #[must_use]
    pub fn price_scale(&self, start: usize, n: usize) -> Option<f64> {
        self.view.price_view?;
        let auto = self.auto_price_range(start, n)?;
        let (lo, hi) = self.view.price_window(auto);
        let log_scale = self.view.log_scale;
        let view_h = price_height(lo, hi, log_scale);
        (view_h > 0.0).then(|| price_height(auto.0, auto.1, log_scale) / view_h)
    }
    /// Pans the chart by `delta` columns (positive = toward the live end, negative = into the
    /// past). A column is a raw candle, or a unit on a price-based chart.
    pub fn pan(&mut self, delta: i64) {
        self.set_offset(self.view.offset as i64 - delta);
    }
    /// Sets the distance from the right edge, counted in raw candles or in units on a price-based
    /// chart; out-of-range values are clamped, dragging ends.
    pub fn set_offset(&mut self, offset: i64) {
        let max = self.column_total().saturating_sub(1) as i64;
        self.view.offset = offset.clamp(0, max) as usize;
        self.view.drag = None;
        self.request_older_if_near_edge();
    }
    /// Returns to the newest candle; reloads live data when the selected series shows a history range.
    pub fn to_live(&mut self) {
        self.view.offset = 0;
        if self.leave_range() {
            self.toast(Severity::Info, t!("Back to live data"));
        }
    }
    /// Is the selected series currently showing a history range?
    #[must_use]
    pub fn in_range(&self) -> bool {
        self.cur().range.is_some()
    }
    /// Sets up the history range for the selected symbol. A suitable timeframe is chosen (switched
    /// if needed) and the series looks empty until the candles are fetched in the background. The
    /// range itself is closed to the live stream; use [`Self::to_live`] to return to live data.
    ///
    /// # Errors
    ///
    /// Description shown to the user when the range is empty or fits no timeframe.
    pub fn go_to_range(&mut self, start_ms: i64, end_ms: i64) -> Result<RangePlan, String> {
        let plan = plan_range(start_ms, end_ms, self.timeframe).ok_or_else(|| {
            t!("Invalid range: end must be after start and span at most 57 years").to_string()
        })?;
        if plan.switched {
            self.set_timeframe(plan.tf);
        }
        let (pair, tf) = self.key();
        let s = self.series_mut_by_pair(&pair, tf);
        s.range = Some((start_ms, end_ms));
        s.loaded = false;
        s.loading = false;
        s.error = None;
        s.want_older = false;
        s.reached_start = false;
        s.fetched_at = 0;
        s.last_attempt = 0;
        self.view.offset = 0;
        self.view.price_view = None;
        self.view.fit_pending = true;
        // The whole range is fitted to fill the screen; merging is outside this calculation
        self.view.agg = 1;
        self.view.replay = None;
        self.generation += 1;
        Ok(plan)
    }
    /// Closes the history range and marks the series to be reloaded from live data; does nothing
    /// when the series is not in a range. `true` when a range was closed.
    pub(crate) fn leave_range(&mut self) -> bool {
        self.view.fit_pending = false;
        let key = self.key();
        let Some(s) = self.series.get_mut(&key) else {
            return false;
        };
        if s.range.take().is_none() {
            return false;
        }
        s.loaded = false;
        s.loading = false;
        s.error = None;
        s.want_older = false;
        s.reached_start = false;
        s.fetched_at = 0;
        s.last_attempt = 0;
        self.generation += 1;
        true
    }
    /// Refetches the selected series; returns to live data when in a history range.
    pub fn reload(&mut self) {
        self.leave_range();
        self.generation += 1;
        let key = self.key();
        if let Some(s) = self.series.get_mut(&key) {
            s.fetched_at = 0;
            s.loading = false;
        }
    }
    /// Goes to the oldest column currently available: the oldest candle, or the oldest unit on
    /// a price-based chart.
    pub fn to_oldest(&mut self) {
        self.view.offset = self.column_total().saturating_sub(self.view.visible);
        // With older candles than the anchor loaded, the units reach further back from now on
        if self.extend_anchor() {
            self.view.offset = self.column_total().saturating_sub(self.view.visible);
        }
        self.request_older_if_near_edge();
    }
    /// Requests older candles to be fetched in the background when the user is near the left end
    /// of history. On a price-based chart the units first reach further back over the candles
    /// loaded before the anchor, if there are any.
    pub fn request_older_if_near_edge(&mut self) {
        if self.timeframe == TF_1S {
            return;
        }
        let key = self.key();
        let vis = self.view.visible;
        let off = self.view.offset;
        // On a price-based chart the offset counts units: the window is near the end when its
        // first unit is the first one built or starts within a few candles of the loaded history
        let near = if self.view.chart_mode.price_chart().is_some() {
            let shown = self.shown();
            let first = shown
                .candles()
                .len()
                .saturating_sub(off)
                .saturating_sub(vis);
            first == 0 || shown.raw_of(first).is_some_and(|raw| raw <= 20)
        } else {
            off + vis + 20 >= self.raw_total()
        };
        // Older candles than the anchor are already loaded: the units are built from further
        // back instead of fetching more
        if near && self.extend_anchor() {
            return;
        }
        if let Some(s) = self.series.get_mut(&key)
            && s.loaded
            && !s.loading
            && !s.reached_start
            && s.candles.len() < KLINE_CAP
            && near
        {
            s.want_older = true;
        }
    }
    /// Saves the active screen layout to the user slot (`1..=4`).
    pub fn save_workspace(&mut self, slot: u8) -> String {
        let slot = slot.clamp(1, 4);
        let idx = slot as usize - 1;
        let name = t!(
            "F{}: Custom ({} · {})",
            slot,
            self.tf().label,
            self.view.layout.label()
        );
        let preset = WorkspacePreset {
            slot,
            name: name.clone(),
            timeframe: self.tf().label.to_string(),
            layout: self.view.layout,
            chart_mode: self.view.chart_mode,
            sub_pane: self.view.sub_pane,
            theme: self.view.theme,
            show_ma: self.view.show_ma,
            show_ema: self.view.show_ema,
            show_bb: self.view.show_bb,
            show_vwap: self.view.show_vwap,
            show_vpvr: self.view.show_vpvr,
            show_fib: self.view.show_fib,
            show_supertrend: self.view.show_supertrend,
            show_div: self.view.show_div,
            show_ichimoku: self.view.show_ichimoku,
            show_structure: self.view.show_structure,
            show_sessions: self.view.show_sessions,
            show_liq: self.view.show_liq,
            show_volume: self.view.show_volume,
            log_scale: self.view.log_scale,
            percent_scale: self.view.percent_scale,
            book_group: self.view.book_group,
            panel: self.view.panel,
        };
        self.custom_workspaces[idx] = Some(preset);
        self.config_dirty = true;
        name
    }
    /// Saved workspaces (`F1`–`F4`); loads the custom one if the user saved one.
    pub fn apply_workspace(&mut self, slot: u8) -> String {
        let idx = slot.clamp(1, 4) as usize - 1;
        if let Some(p) = self.custom_workspaces[idx].clone() {
            if let Some(tf) = tf_by_label(&p.timeframe) {
                self.set_timeframe(tf);
            }
            self.view.layout = p.layout;
            self.set_chart_mode(p.chart_mode);
            self.view.sub_pane = p.sub_pane;
            self.view.theme = p.theme;
            self.view.show_ma = p.show_ma;
            self.view.show_ema = p.show_ema;
            self.view.show_bb = p.show_bb;
            self.view.show_vwap = p.show_vwap;
            self.view.show_vpvr = p.show_vpvr;
            self.view.show_fib = p.show_fib;
            self.view.show_supertrend = p.show_supertrend;
            self.view.show_div = p.show_div;
            self.view.show_ichimoku = p.show_ichimoku;
            self.view.show_structure = p.show_structure;
            self.view.show_sessions = p.show_sessions;
            self.view.show_liq = p.show_liq;
            self.view.show_volume = p.show_volume;
            self.view.log_scale = p.log_scale;
            self.view.percent_scale = p.percent_scale;
            self.view.book_group = p.book_group;
            self.view.panel = p.panel;
            self.config_dirty = true;
            return p.name;
        }
        match slot {
            1 => {
                // F1: Scalping
                self.set_timeframe(TF_1M);
                self.view.layout = LayoutMode::Single;
                self.set_chart_mode(ChartMode::Candles);
                self.view.show_vpvr = true;
                self.view.show_vwap = true;
                self.view.show_fib = false;
                self.view.show_supertrend = false;
                self.view.sub_pane = SubPane::Cvd;
                self.view.panel = Some(true);
                self.config_dirty = true;
                "F1: Scalping (1m · VPVR · VWAP · CVD)".to_string()
            }
            2 => {
                // F2: Swing
                self.set_timeframe(2); // 4h
                self.view.layout = LayoutMode::Single;
                self.set_chart_mode(ChartMode::Candles);
                self.view.show_ma = true;
                self.view.show_ema = true;
                self.view.show_supertrend = true;
                self.view.show_fib = true;
                self.view.show_vpvr = false;
                self.view.sub_pane = SubPane::Rsi;
                self.view.panel = Some(false);
                self.config_dirty = true;
                "F2: Swing (4h · Supertrend · Fib · RSI)".to_string()
            }
            3 => {
                // F3: MTF 2x2 Desk
                self.view.layout = LayoutMode::Mtf4;
                self.view.show_ma = true;
                self.view.show_volume = true;
                self.view.sub_pane = SubPane::None;
                self.config_dirty = true;
                t!("F3: MTF 2x2 Desk (4h / 1h / 15m / 1m)").to_string()
            }
            _ => {
                // F4: Quant / Signal
                self.set_timeframe(5); // 15m
                self.view.layout = LayoutMode::Single;
                self.view.show_bb = true;
                self.view.show_supertrend = true;
                self.view.show_div = true;
                self.view.sub_pane = SubPane::Macd;
                self.view.panel = Some(true);
                self.config_dirty = true;
                "F4: Quant (15m · BB · Supertrend · Divergence · MACD)".to_string()
            }
        }
    }
    /// Current ATR value of the selected series (for the 1.5× ATR SL suggestion and the info strip).
    /// In the merged zoomed-out view it is computed over merged candles, like on the chart. On a
    /// price-based chart, over the raw candles: the units carry no time. A replay ends the
    /// candles at its own.
    #[must_use]
    pub fn current_atr(&self) -> Option<f64> {
        let shown = self.shown();
        let candles = if self.view.chart_mode.price_chart().is_some() {
            self.replay_cut(&self.cur().candles)
        } else {
            shown.candles()
        };
        crate::indicators::atr(candles, self.indicators.atr_period)
            .last()
            .and_then(|v| *v)
    }
    /// Toggles the logarithmic price axis. A manual scale set up while linear does not carry over
    /// to a logarithmic screen, so the scale returns to auto.
    pub fn toggle_log_scale(&mut self) {
        self.view.log_scale = !self.view.log_scale;
        self.view.price_view = None;
        self.config_dirty = true;
        self.toast(
            Severity::Info,
            if self.view.log_scale {
                t!("Logarithmic scale on")
            } else {
                t!("Linear scale on")
            },
        );
    }
    /// Toggles the percent price axis. Independent of the log scale: here only the unit of the
    /// axis labels changes, the drawing and the manual scale stay in place.
    pub fn toggle_percent_scale(&mut self) {
        self.view.percent_scale = !self.view.percent_scale;
        self.config_dirty = true;
        self.toast(
            Severity::Info,
            if self.view.percent_scale {
                t!("Percent axis on: first visible candle opens at 0%")
            } else {
                t!("Price axis restored")
            },
        );
    }
    /// At the live end, goes back half a window; otherwise returns to the live end.
    pub fn toggle_follow(&mut self) {
        // In range view, Space always returns to live data
        if self.in_range() {
            self.to_live();
        } else if self.view.offset == 0 {
            let back = (self.view.visible / 2).max(1) as i64;
            self.set_offset(back);
        } else {
            self.to_live();
        }
    }
}

/// Computes the chart window: `(start index, candle count)`.
///
/// `offset` is the distance from the right edge; the window is at most `visible` candles wide.
///
/// # Examples
///
/// ```
/// use chartui::app::window;
/// assert_eq!(window(100, 40, 0), (60, 40));
/// assert_eq!(window(100, 40, 80), (0, 20));
/// assert_eq!(window(0, 40, 0), (0, 0));
/// ```
#[must_use]
pub fn window(total: usize, visible: usize, offset: usize) -> (usize, usize) {
    if total == 0 {
        return (0, 0);
    }
    let offset = offset.min(total - 1);
    let end = total - offset;
    let start = end.saturating_sub(visible.max(1));
    (start, end - start)
}

/// Simple moving average of length `period` at candle `idx`; `None` when there is not enough history.
pub fn sma_at(candles: &[Candle], period: usize, idx: usize) -> Option<f64> {
    let period = period.max(1);
    // `idx` may come from the previous frame's geometry; no computation if the slice shrank meanwhile
    if idx >= candles.len() || idx + 1 < period {
        return None;
    }
    let slice = &candles[idx + 1 - period..=idx];
    Some(slice.iter().map(|c| c.close).sum::<f64>() / period as f64)
}
