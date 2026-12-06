//! Tracked position (R:R) and drawings: horizontal line and trend line.

use super::App;
use super::enums::Side;

use serde::{Deserialize, Serialize};

/// Local position / paper `PnL` record
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Position {
    /// Pair name
    pub symbol: String,
    /// Direction
    pub side: Side,
    /// Entry price
    pub entry: f64,
    /// Quantity in base asset
    pub qty: f64,
    /// Leverage (1 = no leverage)
    pub leverage: f64,
    /// Take-profit price
    pub tp: Option<f64>,
    /// Stop-loss price
    pub sl: Option<f64>,
}

// ----------------------------------------------------------------------------
impl Position {
    /// Margin used (USDT): entry × quantity / leverage.
    #[must_use]
    pub fn margin(&self) -> f64 {
        (self.entry * self.qty) / self.leverage.max(1.0)
    }
    /// Unrealized `PnL` at the `mark` price (USDT).
    pub fn pnl(&self, mark: f64) -> f64 {
        let diff = match self.side {
            Side::Long => mark - self.entry,
            Side::Short => self.entry - mark,
        };
        diff * self.qty
    }
    /// Return percentage at the `mark` price (`PnL` / margin).
    #[must_use]
    pub fn roe_pct(&self, mark: f64) -> f64 {
        let m = self.margin();
        if m <= 0.0 {
            0.0
        } else {
            self.pnl(mark) / m * 100.0
        }
    }
    /// Approximate liquidation price (assuming a 5% maintenance margin).
    pub fn liq_price(&self) -> f64 {
        let lev = self.leverage.max(1.0);
        let factor = 0.95 / lev;
        match self.side {
            Side::Long => (self.entry * (1.0 - factor)).max(0.0),
            Side::Short => self.entry * (1.0 + factor),
        }
    }
    /// Risk / reward ratio (`reward / risk`)
    #[must_use]
    pub fn rr_ratio(&self) -> Option<f64> {
        let (tp, sl) = (self.tp?, self.sl?);
        let reward = match self.side {
            Side::Long => tp - self.entry,
            Side::Short => self.entry - tp,
        };
        let risk = match self.side {
            Side::Long => self.entry - sl,
            Side::Short => sl - self.entry,
        };
        (reward > 0.0 && risk > 0.0).then_some(reward / risk)
    }
    /// The `PnL` if the take-profit is hit.
    #[must_use]
    pub fn tp_pnl(&self) -> Option<f64> {
        self.tp.map(|t| self.pnl(t))
    }
    /// The `PnL` if the stop-loss is hit.
    pub fn sl_pnl(&self) -> Option<f64> {
        self.sl.map(|s| self.pnl(s))
    }
    /// Recommended base asset quantity for a given dollar risk and SL distance
    pub fn recommended_qty(entry: f64, sl: f64, risk_usd: f64) -> Option<f64> {
        let dist = (entry - sl).abs();
        (dist > 0.0 && risk_usd > 0.0).then_some(risk_usd / dist)
    }
}

/// User horizontal support/resistance line on the chart
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HLine {
    /// Pair the line belongs to
    pub symbol: String,
    /// Price level
    pub price: f64,
}

/// Trend line on the chart anchored at time-price points
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrendLine {
    /// Pair the line belongs to
    pub symbol: String,
    /// Timeframe index into `TIMEFRAMES`
    pub tf: usize,
    /// Time of the first point (Unix ms)
    pub t1: i64,
    /// Price of the first point
    pub p1: f64,
    /// Time of the second point (Unix ms)
    pub t2: i64,
    /// Price of the second point
    pub p2: f64,
}

/// Start of a trend line whose second point is pending
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PendingTrend {
    /// Time of the first clicked point (Unix ms)
    pub t1: i64,
    /// Price of the first point
    pub p1: f64,
}

// ----------------------------------------------------------------------------
impl App {
    // ---- Drawings --------------------------------------------------------------

    /// Removes a horizontal line near the cursor price, else adds a new support/resistance line.
    pub fn toggle_hline(&mut self, pair: &str, price: f64, tol: f64) -> bool {
        if let Some(pos) = self
            .hlines
            .iter()
            .position(|h| h.symbol.eq_ignore_ascii_case(pair) && (h.price - price).abs() <= tol)
        {
            self.hlines.remove(pos);
            self.config_dirty = true;
            return false;
        }
        self.hlines.push(HLine {
            symbol: pair.to_uppercase(),
            price,
        });
        self.config_dirty = true;
        true
    }
    /// Adds a finished trend line and marks the settings dirty.
    pub fn add_trendline(&mut self, tl: TrendLine) {
        self.trendlines.push(tl);
        self.config_dirty = true;
    }
    /// Removes the horizontal and trend lines of a pair; returns how many were removed.
    pub fn clear_drawings_for(&mut self, pair: &str) -> usize {
        let b1 = self.hlines.len();
        let b2 = self.trendlines.len();
        self.hlines.retain(|h| !h.symbol.eq_ignore_ascii_case(pair));
        self.trendlines
            .retain(|t| !t.symbol.eq_ignore_ascii_case(pair));
        self.pending_trend = None;
        let removed = (b1 - self.hlines.len()) + (b2 - self.trendlines.len());
        if removed > 0 {
            self.config_dirty = true;
        }
        removed
    }
    /// The tracked position for a pair.
    #[must_use]
    pub fn position_for(&self, pair: &str) -> Option<&Position> {
        self.positions
            .iter()
            .find(|p| p.symbol.eq_ignore_ascii_case(pair))
    }
    /// Adds a position, or overwrites the existing one for the same pair.
    pub fn set_position(&mut self, pos: Position) {
        if let Some(existing) = self
            .positions
            .iter_mut()
            .find(|p| p.symbol.eq_ignore_ascii_case(&pos.symbol))
        {
            *existing = pos;
        } else {
            self.positions.push(pos);
        }
        self.config_dirty = true;
    }
    /// Removes the position for a pair; `false` if there is none.
    pub fn remove_position(&mut self, pair: &str) -> bool {
        let before = self.positions.len();
        self.positions
            .retain(|p| !p.symbol.eq_ignore_ascii_case(pair));
        if self.positions.len() == before {
            false
        } else {
            self.config_dirty = true;
            true
        }
    }
}
