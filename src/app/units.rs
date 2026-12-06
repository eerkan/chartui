//! Unit sizes and anchors of the price-based charts.
//!
//! A price-based chart ([`PriceChart`]) cuts the raw candles of a series into units. Two things
//! decide what it looks like: the *size* of a unit and the *anchor*, the first candle the units
//! are built from. Both are remembered here, so that a chart stays the same while the series
//! changes under it, and the user sets the size with the commands `:renko`, `:kagi`, `:rbars`,
//! `:pf` and `:vbar`.
//!
//! The size is automatic (the average true range of the series, ten times the average volume of
//! a candle for volume bars) unless the user fixed it for a pair and timeframe or asked for a
//! multiple of it for a chart. The anchor is remembered per pair and timeframe: the units do not
//! move when older candles are loaded before it, and a series whose anchor is remembered keeps
//! its candles longer. When the anchor candle is trimmed from the series the anchor moves to the
//! first candle on a time boundary; when the user reaches the first unit and older candles are
//! loaded before the anchor, it moves back to the earliest candle it can start at.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::enums::{LayoutMode, NameError, PriceChart};
use super::timeframe::{MTF_TIMEFRAMES, TIMEFRAMES};
use super::{App, fmt_price, fmt_vol, unit_size, volume_target};
use crate::indicators::bricks::anchor;
use crate::num::is_pos_finite;
use crate::t;

/// Series whose anchor is remembered, at most: the oldest entry makes room for a new one.
pub const MAX_ANCHORS: usize = 64;

/// Smallest and largest multiple of the automatic size a user can ask for.
const MULTIPLE_RANGE: (f64, f64) = (0.05, 50.0);

/// What sets the size of one unit of a price-based chart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UnitSize {
    /// A distance in prices: a Renko brick, a Kagi reversal, a Point & Figure box or the range
    /// of a range bar
    Price(f64),
    /// A volume: the target of a volume bar
    Volume(f64),
}

impl UnitSize {
    /// The size as a number.
    #[must_use]
    pub const fn get(self) -> f64 {
        match self {
            Self::Price(v) | Self::Volume(v) => v,
        }
    }
    /// The size as the interface writes it: a price with `decimals` places, or a volume.
    #[must_use]
    pub fn text(self, decimals: usize) -> String {
        match self {
            Self::Price(v) => fmt_price(v, decimals),
            Self::Volume(v) => fmt_vol(v),
        }
    }
}

/// A unit size as the user writes it: `250`, `2x` or `auto`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UnitSetting {
    /// A fixed size, for one pair and timeframe
    Fixed(f64),
    /// A multiple of the automatic size, for one chart
    Multiple(f64),
    /// The automatic size
    Auto,
}

impl UnitSetting {
    /// Reads a unit size. `Ok(None)` for an empty text.
    ///
    /// # Errors
    ///
    /// For a text that is none of the three.
    ///
    /// # Examples
    ///
    /// ```
    /// use chartui::app::UnitSetting;
    /// assert_eq!(UnitSetting::parse("250").unwrap(), Some(UnitSetting::Fixed(250.0)));
    /// assert_eq!(UnitSetting::parse("1.5x").unwrap(), Some(UnitSetting::Multiple(1.5)));
    /// assert_eq!(UnitSetting::parse("auto").unwrap(), Some(UnitSetting::Auto));
    /// assert_eq!(UnitSetting::parse("").unwrap(), None);
    /// assert!(UnitSetting::parse("wide").is_err());
    /// ```
    pub fn parse(text: &str) -> Result<Option<Self>, NameError> {
        let text = text.trim().to_ascii_lowercase().replace(',', ".");
        if text.is_empty() {
            return Ok(None);
        }
        if text == "auto" {
            return Ok(Some(Self::Auto));
        }
        let number = |s: &str| s.trim().parse::<f64>().ok().filter(|v| is_pos_finite(*v));
        if let Some(rest) = text.strip_suffix('x')
            && let Some(v) = number(rest)
            && (MULTIPLE_RANGE.0..=MULTIPLE_RANGE.1).contains(&v)
        {
            return Ok(Some(Self::Multiple(v)));
        }
        if let Some(v) = number(&text) {
            return Ok(Some(Self::Fixed(v)));
        }
        Err(NameError)
    }
}

/// A multiple as the interface writes it: `2` for a whole number, else the short decimal.
#[must_use]
fn fmt_multiple(m: f64) -> String {
    if is_pos_finite(m) && m.fract() == 0.0 {
        format!("{m:.0}")
    } else {
        format!("{m:.2}")
    }
}

/// Unit sizes chosen by the user. A fixed size belongs to one pair, timeframe and chart; a
/// multiple of the automatic size belongs to one chart.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UnitSizes {
    /// Fixed size per pair, timeframe and chart (`"BTCUSDT:1h:renko"`)
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub fixed: BTreeMap<String, f64>,
    /// Multiple of the automatic size per chart (`"kagi"` → `2.0`)
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub multiples: BTreeMap<String, f64>,
}

impl UnitSizes {
    /// Whether the user chose nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.fixed.is_empty() && self.multiples.is_empty()
    }
}

/// Where the units of a series start, per pair and timeframe (`"BTCUSDT:1h"`): the open time
/// of the candle they are built from.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Anchors(BTreeMap<String, i64>);

impl Anchors {
    /// The remembered anchor of a series.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<i64> {
        self.0.get(key).copied()
    }
    /// Remembers the anchor of a series; when the list is full, the first entry makes room.
    pub fn insert(&mut self, key: String, time: i64) {
        if self.0.len() >= MAX_ANCHORS
            && !self.0.contains_key(&key)
            && let Some(first) = self.0.keys().next().cloned()
        {
            self.0.remove(&first);
        }
        self.0.insert(key, time);
    }
    /// Forgets the anchor of a series.
    pub fn remove(&mut self, key: &str) {
        self.0.remove(key);
    }
    /// Whether no anchor is remembered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

// ----------------------------------------------------------------------------
impl App {
    /// `"{pair}:{timeframe}"`: the key of a series in the unit settings.
    pub(crate) fn series_key(&self, sym: usize, tf: usize) -> String {
        let pair = self.symbols.get(sym).map_or("", |s| s.pair.as_str());
        let label = TIMEFRAMES.get(tf).map_or("", |t| t.label);
        format!("{pair}:{label}")
    }

    /// The key of the fixed size of `chart` on the series of `sym` and `tf`.
    fn size_key(&self, sym: usize, tf: usize, chart: PriceChart) -> String {
        format!("{}:{}", self.series_key(sym, tf), chart.value())
    }

    /// The series on screen in the current layout: the selected one and those of the other panes.
    fn series_on_screen(&self) -> Vec<(usize, usize)> {
        let mut out = vec![(self.symbol, self.timeframe)];
        match self.view.layout {
            LayoutMode::Single => {}
            LayoutMode::Split2 => out.extend(
                self.visible_symbols(2)
                    .into_iter()
                    .map(|sym| (sym, self.timeframe)),
            ),
            LayoutMode::Grid4 => out.extend(
                self.visible_symbols(4)
                    .into_iter()
                    .map(|sym| (sym, self.timeframe)),
            ),
            LayoutMode::Mtf4 => out.extend(MTF_TIMEFRAMES.iter().map(|&tf| (self.symbol, tf))),
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Remembers the anchor of every series on screen whose units have none yet. It is called
    /// when a price-based chart is entered and before every frame, so that the units of a series
    /// are built from the same candle for as long as that candle is in the series.
    pub fn pin_anchors(&mut self) {
        if self.view.chart_mode.price_chart().is_none() {
            return;
        }
        for (sym, tf) in self.series_on_screen() {
            let Some(s) = self.series(sym, tf) else {
                continue;
            };
            // A series that shows a history range is fixed with its candles
            if s.range.is_some() || s.candles.is_empty() {
                continue;
            }
            let key = self.series_key(sym, tf);
            if self.anchors.get(&key).is_some() {
                continue;
            }
            let time = s.candles[anchor(&s.candles)].open_time;
            self.anchors.insert(key, time);
            self.config_dirty = true;
        }
    }

    /// Index of the candle the units of the series are built from: the remembered anchor while
    /// its candle is in the series, otherwise the first candle on a time boundary.
    pub(crate) fn anchor_start(&self, sym: usize, tf: usize) -> usize {
        let Some(s) = self.series(sym, tf) else {
            return 0;
        };
        let first_boundary = || anchor(&s.candles);
        if s.range.is_some() {
            return first_boundary();
        }
        self.anchors
            .get(&self.series_key(sym, tf))
            .and_then(|t| s.candles.binary_search_by_key(&t, |c| c.open_time).ok())
            .unwrap_or_else(first_boundary)
    }

    /// Moves the anchor of the selected series back to the earliest candle it can start at,
    /// when older candles than the current anchor are loaded: the chart then reaches further
    /// back and the window keeps its time. `true` when the anchor moved.
    pub(crate) fn extend_anchor(&mut self) -> bool {
        if self.view.chart_mode.price_chart().is_none() {
            return false;
        }
        let (sym, tf) = (self.symbol, self.timeframe);
        let Some(s) = self.series(sym, tf).filter(|s| s.range.is_none()) else {
            return false;
        };
        let current = self.anchor_start(sym, tf);
        let earliest = anchor(&s.candles);
        if earliest >= current || s.candles.is_empty() {
            return false;
        }
        let right = self.right_edge_time();
        let time = s.candles[earliest].open_time;
        self.anchors.insert(self.series_key(sym, tf), time);
        self.config_dirty = true;
        if let Some(t) = right {
            self.place_time(t);
        }
        true
    }

    /// The remembered anchor of the series is no longer in the series: it moves to the first
    /// candle on a time boundary. `keep` is the open time of the candle that stays at the right
    /// edge of the window.
    pub(crate) fn anchor_trimmed(&mut self, sym: usize, tf: usize, keep: Option<i64>) {
        let key = self.series_key(sym, tf);
        let time = self.series(sym, tf).and_then(|s| {
            s.candles
                .first()
                .map(|_| s.candles[anchor(&s.candles)].open_time)
        });
        match time {
            Some(time) => self.anchors.insert(key, time),
            None => self.anchors.remove(&key),
        }
        self.config_dirty = true;
        if let Some(t) = keep {
            self.place_time(t);
        }
    }

    /// The size of one unit of `chart` on the series of `sym` and `tf`: the fixed size the user
    /// chose for it, else the automatic size times the multiple chosen for the chart. `None` for
    /// Line Break, which has no size.
    pub(crate) fn unit_size_for(
        &self,
        sym: usize,
        tf: usize,
        chart: PriceChart,
    ) -> Option<UnitSize> {
        if chart == PriceChart::LineBreak {
            return None;
        }
        let candles = self
            .series(sym, tf)
            .map_or(&[][..], |s| s.candles.as_slice());
        let tf_ms = TIMEFRAMES.get(tf).map_or(0, |t| t.ms);
        let auto = if chart.sized_in_volume() {
            volume_target(candles, tf_ms)
        } else {
            unit_size(candles, self.indicators.atr_period, tf_ms)
        };
        let key = self.size_key(sym, tf, chart);
        let multiple = self.unit_sizes.multiples.get(chart.value()).copied();
        let value = self
            .unit_sizes
            .fixed
            .get(&key)
            .copied()
            .filter(|v| is_pos_finite(*v))
            .or_else(|| multiple.filter(|m| is_pos_finite(*m)).map(|m| auto * m))
            .unwrap_or(auto);
        Some(if chart.sized_in_volume() {
            UnitSize::Volume(value)
        } else {
            UnitSize::Price(value)
        })
    }

    /// Size of one unit of the selected series on a price-based chart; `None` on a Line Break
    /// chart, which has no size, and on the time-based charts.
    #[must_use]
    pub fn unit_size(&self) -> Option<UnitSize> {
        self.unit_size_for(
            self.symbol,
            self.timeframe,
            self.view.chart_mode.price_chart()?,
        )
    }

    /// Size in prices of one unit of the selected series on a price-based chart; `None` for
    /// Line Break and volume bars and on the time-based charts.
    #[must_use]
    pub fn price_unit_size(&self) -> Option<f64> {
        match self.unit_size()? {
            UnitSize::Price(v) => Some(v),
            UnitSize::Volume(_) => None,
        }
    }

    /// The badge of the legend for the selected chart: its name and, for a price-based chart,
    /// the size of one unit: followed by ` *` for a fixed size and by ` (Nx)` for a multiple of
    /// the automatic size.
    #[must_use]
    pub fn unit_badge(&self) -> String {
        let mode = self.view.chart_mode;
        let Some(chart) = mode.price_chart() else {
            return mode.label().to_string();
        };
        let Some(size) = self.unit_size() else {
            return chart.label().to_string();
        };
        let marker = if self.unit_sizes.fixed.contains_key(&self.size_key(
            self.symbol,
            self.timeframe,
            chart,
        )) {
            " *".to_string()
        } else {
            self.unit_sizes
                .multiples
                .get(chart.value())
                .map_or_else(String::new, |m| format!(" ({}x)", fmt_multiple(*m)))
        };
        format!("{} {}{marker}", chart.label(), size.text(self.decimals()))
    }

    /// Describes the size of one unit of the selected price-based chart: its value and where
    /// the size comes from.
    #[must_use]
    pub fn unit_size_report(&self) -> Option<String> {
        let chart = self.view.chart_mode.price_chart()?;
        let size = self.unit_size()?;
        let key = self.size_key(self.symbol, self.timeframe, chart);
        let origin = if self.unit_sizes.fixed.contains_key(&key) {
            t!(
                "fixed for {} {}",
                self.info().pair,
                TIMEFRAMES[self.timeframe].label
            )
        } else {
            self.unit_sizes.multiples.get(chart.value()).map_or_else(
                || t!("automatic").to_string(),
                |m| t!("{}x the automatic size", fmt_multiple(*m)),
            )
        };
        Some(t!(
            "{} {} size: {} ({})",
            chart.label(),
            chart.unit(),
            size.text(self.decimals()),
            origin
        ))
    }

    /// Sets the size of one unit of the price-based chart `chart` for the selected pair and
    /// timeframe, and shows that chart. An empty `arg` only shows the chart; the window keeps
    /// its time.
    ///
    /// # Errors
    ///
    /// The usage of the command, when `arg` is neither a size nor a multiple nor `auto`.
    pub fn set_unit_size(&mut self, chart: PriceChart, arg: &str) -> Result<(), String> {
        let setting = UnitSetting::parse(arg)
            .map_err(|_| t!("Usage: :{} <size | N x | auto>", unit_command(chart)))?;
        // The time at the right edge, read while the units still have the old size
        let right = self.right_edge_time();
        let key = self.size_key(self.symbol, self.timeframe, chart);
        let name = chart.value().to_string();
        let was = (
            self.unit_sizes.fixed.get(&key).copied(),
            self.unit_sizes.multiples.get(&name).copied(),
        );
        if let Some(setting) = setting {
            match setting {
                UnitSetting::Auto => {
                    self.unit_sizes.fixed.remove(&key);
                    self.unit_sizes.multiples.remove(&name);
                }
                UnitSetting::Fixed(v) => {
                    self.unit_sizes.fixed.insert(key.clone(), v);
                    self.unit_sizes.multiples.remove(&name);
                }
                UnitSetting::Multiple(m) => {
                    self.unit_sizes.fixed.remove(&key);
                    self.unit_sizes.multiples.insert(name.clone(), m);
                }
            }
        }
        let changed = (
            self.unit_sizes.fixed.get(&key).copied(),
            self.unit_sizes.multiples.get(&name).copied(),
        ) != was;
        if changed {
            self.config_dirty = true;
        }
        let same_chart = self.view.chart_mode == chart.mode();
        self.set_chart_mode(chart.mode());
        if same_chart
            && changed
            && let Some(t) = right
        {
            self.place_time(t);
        }
        Ok(())
    }
}

/// The command that sets the unit size of a chart.
#[must_use]
pub(crate) fn unit_command(chart: PriceChart) -> &'static str {
    match chart {
        PriceChart::Renko => "renko",
        PriceChart::Kagi => "kagi",
        PriceChart::RangeBars => "rbars",
        PriceChart::PointFigure => "pf",
        // Not reached: Line Break has no size
        PriceChart::LineBreak | PriceChart::VolumeBars => "vbar",
    }
}

/// The chart a unit size command names: `:renko`, `:kagi`, `:rbars` (`:rb`), `:pf` (`:pnf`)
/// and `:vbar`. Line Break has no size; `None` for any other name.
#[must_use]
pub(crate) fn unit_size_command(name: &str) -> Option<PriceChart> {
    match name {
        "renko" => Some(PriceChart::Renko),
        "kagi" => Some(PriceChart::Kagi),
        "rbars" | "rb" => Some(PriceChart::RangeBars),
        "pf" | "pnf" => Some(PriceChart::PointFigure),
        "vbar" => Some(PriceChart::VolumeBars),
        _ => None,
    }
}
