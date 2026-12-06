//! Named choices: chart mode, sub-pane, layout, side, toast severity, and `FromStr` conversions.

use crate::t;
use std::fmt;

use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// Command-line or configuration text was not recognized as one of the possible values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NameError;

// ----------------------------------------------------------------------------
impl fmt::Display for NameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(t!("unknown value"))
    }
}

// ----------------------------------------------------------------------------
impl std::error::Error for NameError {}

/// Chart rendering mode. Candles, Heikin-Ashi and the line follow time, one column per candle;
/// the others are price-based (see [`PriceChart`]): a column appears only when the price has
/// moved enough.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChartMode {
    /// Classic candles
    #[default]
    Candles,
    /// Heikin-Ashi candles
    HeikinAshi,
    /// Closing price line
    Line,
    /// Renko bricks
    Renko,
    /// Line Break columns
    LineBreak,
    /// Kagi lines
    Kagi,
    /// Point & Figure columns
    PointFigure,
    /// Range bars
    RangeBars,
    /// Volume bars
    VolumeBars,
}

/// A chart built from price movement instead of time: one column is one brick, one Line Break
/// column, one Kagi move, one Point & Figure column or one bar, however many raw candles it took
/// to form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PriceChart {
    /// Renko: a brick for every move of the brick size; a reversal needs twice that
    Renko,
    /// Line Break: a new column at a new high or low, a reversal beyond the last three columns
    LineBreak,
    /// Kagi: a line that turns when the price moves the reversal distance against it
    Kagi,
    /// Point & Figure: a column of rising boxes or falling boxes; three boxes against the
    /// column start the next one
    PointFigure,
    /// Range bars: a bar closes when its high and low are the range apart
    RangeBars,
    /// Volume bars: a bar closes when the volume behind it reaches the target
    VolumeBars,
}

// ----------------------------------------------------------------------------
impl FromStr for ChartMode {
    type Err = NameError;
    fn from_str(s: &str) -> Result<Self, NameError> {
        match s.trim().to_lowercase().as_str() {
            "candles" => Ok(Self::Candles),
            "ha" | "heikinashi" | "heikin-ashi" => Ok(Self::HeikinAshi),
            "line" => Ok(Self::Line),
            "renko" => Ok(Self::Renko),
            "lb" | "linebreak" | "line-break" | "tlb" => Ok(Self::LineBreak),
            "kagi" => Ok(Self::Kagi),
            "pf" | "pnf" | "p&f" | "pointfigure" | "point-figure" => Ok(Self::PointFigure),
            "range" | "rangebars" | "range-bars" => Ok(Self::RangeBars),
            "volume" | "vbar" | "volumebars" | "volume-bars" => Ok(Self::VolumeBars),
            _ => Err(NameError),
        }
    }
}

// ----------------------------------------------------------------------------
impl ChartMode {
    /// Every chart type, in the order of the `c` cycle.
    pub const ALL: [Self; 9] = [
        Self::Candles,
        Self::HeikinAshi,
        Self::Line,
        Self::Renko,
        Self::LineBreak,
        Self::Kagi,
        Self::PointFigure,
        Self::RangeBars,
        Self::VolumeBars,
    ];
    /// The value of the command line, the settings file and `:mode`.
    #[must_use]
    pub const fn value(self) -> &'static str {
        match self {
            Self::Candles => "candles",
            Self::HeikinAshi => "ha",
            Self::Line => "line",
            Self::Renko => "renko",
            Self::LineBreak => "lb",
            Self::Kagi => "kagi",
            Self::PointFigure => "pf",
            Self::RangeBars => "range",
            Self::VolumeBars => "volume",
        }
    }
    /// Every value separated by `sep`: the usage texts, which list exactly what is accepted.
    #[must_use]
    pub fn values(sep: &str) -> String {
        Self::ALL
            .iter()
            .map(|mode| mode.value())
            .collect::<Vec<_>>()
            .join(sep)
    }
    /// Next mode in the cycle: Candles → HA → Line → Renko → Line Break → Kagi → Point & Figure
    /// → Range bars → Volume bars → Candles.
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Candles => Self::HeikinAshi,
            Self::HeikinAshi => Self::Line,
            Self::Line => Self::Renko,
            Self::Renko => Self::LineBreak,
            Self::LineBreak => Self::Kagi,
            Self::Kagi => Self::PointFigure,
            Self::PointFigure => Self::RangeBars,
            Self::RangeBars => Self::VolumeBars,
            Self::VolumeBars => Self::Candles,
        }
    }
    /// Short label in the current language.
    pub fn label(self) -> &'static str {
        match self {
            Self::Candles => t!("Candle"),
            Self::HeikinAshi => "HA",
            Self::Line => t!("Line"),
            _ => self.price_chart().map_or("HA", PriceChart::label),
        }
    }
    /// The price-based chart this mode draws; `None` for the time-based charts.
    #[must_use]
    pub const fn price_chart(self) -> Option<PriceChart> {
        match self {
            Self::Renko => Some(PriceChart::Renko),
            Self::LineBreak => Some(PriceChart::LineBreak),
            Self::Kagi => Some(PriceChart::Kagi),
            Self::PointFigure => Some(PriceChart::PointFigure),
            Self::RangeBars => Some(PriceChart::RangeBars),
            Self::VolumeBars => Some(PriceChart::VolumeBars),
            _ => None,
        }
    }
    /// Parses the mode from text; `None` if unrecognized.
    ///
    /// # Examples
    ///
    /// ```
    /// use tui_btc::app::ChartMode;
    /// assert_eq!(ChartMode::parse("heikin-ashi"), Some(ChartMode::HeikinAshi));
    /// assert_eq!(ChartMode::parse("LB"), Some(ChartMode::LineBreak));
    /// assert_eq!(ChartMode::parse("?"), None);
    /// ```
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        s.parse().ok()
    }
}

// ----------------------------------------------------------------------------
impl PriceChart {
    /// The chart mode that draws this chart.
    #[must_use]
    pub const fn mode(self) -> ChartMode {
        match self {
            Self::Renko => ChartMode::Renko,
            Self::LineBreak => ChartMode::LineBreak,
            Self::Kagi => ChartMode::Kagi,
            Self::PointFigure => ChartMode::PointFigure,
            Self::RangeBars => ChartMode::RangeBars,
            Self::VolumeBars => ChartMode::VolumeBars,
        }
    }
    /// Short label in the current language.
    pub fn label(self) -> &'static str {
        match self {
            Self::Renko => "Renko",
            Self::LineBreak => "LB",
            Self::Kagi => "Kagi",
            Self::PointFigure => "P&F",
            Self::RangeBars => t!("Range"),
            Self::VolumeBars => t!("Volume"),
        }
    }
    /// What one unit of the chart is called.
    pub fn unit(self) -> &'static str {
        match self {
            Self::Renko => t!("brick"),
            Self::LineBreak | Self::PointFigure => t!("column"),
            Self::Kagi => t!("line"),
            Self::RangeBars | Self::VolumeBars => t!("bar"),
        }
    }
    /// Short name of the chart in the settings and in the commands that set its unit size.
    #[must_use]
    pub const fn value(self) -> &'static str {
        match self {
            Self::Renko => "renko",
            Self::LineBreak => "lb",
            Self::Kagi => "kagi",
            Self::PointFigure => "pf",
            Self::RangeBars => "range",
            Self::VolumeBars => "volume",
        }
    }
    /// Whether the size of one unit is a volume (volume bars); the other charts are sized in
    /// prices.
    #[must_use]
    pub const fn sized_in_volume(self) -> bool {
        matches!(self, Self::VolumeBars)
    }
}

/// Auxiliary indicator pane below the price chart.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SubPane {
    /// Auxiliary pane off
    #[default]
    None,
    /// Relative Strength Index (RSI)
    Rsi,
    /// MACD
    Macd,
    /// Cumulative Volume Delta (CVD)
    Cvd,
    /// Stochastic RSI
    StochRsi,
    /// Open interest (OI) history
    Oi,
}

// ----------------------------------------------------------------------------
impl FromStr for SubPane {
    type Err = NameError;
    fn from_str(s: &str) -> Result<Self, NameError> {
        match s.trim().to_lowercase().as_str() {
            "none" | "off" => Ok(Self::None),
            "rsi" => Ok(Self::Rsi),
            "macd" => Ok(Self::Macd),
            "cvd" => Ok(Self::Cvd),
            "stoch" | "stochrsi" | "srsi" => Ok(Self::StochRsi),
            "oi" => Ok(Self::Oi),
            _ => Err(NameError),
        }
    }
}

// ----------------------------------------------------------------------------
impl SubPane {
    /// Every pane, in the order of the cycle.
    pub const ALL: [Self; 6] = [
        Self::None,
        Self::Rsi,
        Self::Macd,
        Self::Cvd,
        Self::StochRsi,
        Self::Oi,
    ];
    /// The value of the command line, the settings file and `:sub`.
    #[must_use]
    pub const fn value(self) -> &'static str {
        match self {
            Self::None => "off",
            Self::Rsi => "rsi",
            Self::Macd => "macd",
            Self::Cvd => "cvd",
            Self::StochRsi => "stoch",
            Self::Oi => "oi",
        }
    }
    /// Every value separated by `sep`: the usage texts, which list exactly what is accepted.
    #[must_use]
    pub fn values(sep: &str) -> String {
        Self::ALL
            .iter()
            .map(|pane| pane.value())
            .collect::<Vec<_>>()
            .join(sep)
    }
    /// Next pane in the cycle: Off → RSI → MACD → CVD → `StochRSI` → `OI`.
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::None => Self::Rsi,
            Self::Rsi => Self::Macd,
            Self::Macd => Self::Cvd,
            Self::Cvd => Self::StochRsi,
            Self::StochRsi => Self::Oi,
            Self::Oi => Self::None,
        }
    }
    /// Short label in the current language.
    pub fn label(self) -> &'static str {
        match self {
            Self::None => t!("Off"),
            Self::Rsi => "RSI",
            Self::Macd => "MACD",
            Self::Cvd => "CVD",
            Self::StochRsi => "StochRSI",
            Self::Oi => "OI",
        }
    }
    /// Parses the pane from text; `None` if unrecognized.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        s.parse().ok()
    }
}

/// Multi-chart layout.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LayoutMode {
    /// Single chart
    #[default]
    Single,
    /// Two charts side by side
    Split2,
    /// Four charts in a 2x2 grid
    Grid4,
    /// Four timeframes for the same symbol (`4h`, `1h`, `15m`, `1m`)
    Mtf4,
}

// ----------------------------------------------------------------------------
impl FromStr for LayoutMode {
    type Err = NameError;
    fn from_str(s: &str) -> Result<Self, NameError> {
        match s.trim().to_lowercase().as_str() {
            "1" | "single" | "1x1" => Ok(Self::Single),
            "2" | "split" | "split2" | "2x1" => Ok(Self::Split2),
            "4" | "grid" | "grid4" | "2x2" => Ok(Self::Grid4),
            "mtf" | "mtf4" => Ok(Self::Mtf4),
            _ => Err(NameError),
        }
    }
}

// ----------------------------------------------------------------------------
impl LayoutMode {
    /// Next layout in the cycle: 1x1 → 2-up → 2x2 → MTF.
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Single => Self::Split2,
            Self::Split2 => Self::Grid4,
            Self::Grid4 => Self::Mtf4,
            Self::Mtf4 => Self::Single,
        }
    }
    /// Short label in the current language.
    pub fn label(self) -> &'static str {
        match self {
            Self::Single => "1x1",
            Self::Split2 => t!("1x2"),
            Self::Grid4 => "2x2",
            Self::Mtf4 => "MTF",
        }
    }
    /// Parses the layout from text; `None` if unrecognized.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::str::FromStr;
    /// use tui_btc::app::LayoutMode;
    /// assert_eq!(LayoutMode::from_str(" 2X2 "), Ok(LayoutMode::Grid4));
    /// assert!(LayoutMode::from_str("?").is_err());
    /// assert_eq!(LayoutMode::parse("mtf"), Some(LayoutMode::Mtf4));
    /// ```
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        s.parse().ok()
    }
}

/// Position side.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    /// Long (buy)
    #[default]
    Long,
    /// Short (sell)
    Short,
}

// ----------------------------------------------------------------------------
impl Side {
    /// Opposite side.
    #[must_use]
    pub const fn toggle(self) -> Self {
        match self {
            Self::Long => Self::Short,
            Self::Short => Self::Long,
        }
    }
    /// English short label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Long => "LONG",
            Self::Short => "SHORT",
        }
    }
}

/// Severity of a notification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    /// Info
    Info,
    /// Error
    Error,
}

/// Toast shown briefly at the bottom of the screen.
#[derive(Clone, Debug)]
pub struct Toast {
    /// Toast text
    pub msg: String,
    /// Info or error
    pub severity: Severity,
    /// Disappearance time (Unix ms)
    pub until: i64,
}

pub(super) const TOAST_TTL_MS: i64 = 8_000;
