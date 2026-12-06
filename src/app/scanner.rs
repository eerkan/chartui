//! Market Scanner and Anomaly Radar data.

use super::App;
use super::market::RadarEvent;
use crate::t;
use std::collections::HashMap;

/// Market scanner row (all 500+ contracts)
#[derive(Clone, Debug, PartialEq)]
pub struct ScannerRow {
    /// Pair name
    pub pair: String,
    /// Short label
    pub label: String,
    /// Last price
    pub price: f64,
    /// 24h change (%)
    pub chg_pct: f64,
    /// 24h volume (USDT)
    pub qvol: f64,
    /// Current funding rate
    pub funding: Option<f64>,
    /// Number of price decimal places
    pub decimals: usize,
}

/// Scanner sorting tab.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScannerTab {
    /// Gainers
    #[default]
    Gainers,
    /// Losers
    Losers,
    /// By volume
    Volume,
    /// By funding
    Funding,
}

/// Scanner tabs, in traversal order.
pub const SCANNER_TABS: [ScannerTab; 4] = [
    ScannerTab::Gainers,
    ScannerTab::Losers,
    ScannerTab::Volume,
    ScannerTab::Funding,
];

// ----------------------------------------------------------------------------
impl ScannerTab {
    /// Short label in the current language.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Gainers => t!("Gainers"),
            Self::Losers => t!("Losers"),
            Self::Volume => t!("Volume"),
            Self::Funding => t!("Funding"),
        }
    }
    /// Next tab in the cycle.
    #[must_use]
    pub fn next(self) -> Self {
        let i = SCANNER_TABS.iter().position(|t| *t == self).unwrap_or(0);
        SCANNER_TABS[(i + 1) % SCANNER_TABS.len()]
    }
    /// Previous tab in the cycle.
    #[must_use]
    pub fn prev(self) -> Self {
        let i = SCANNER_TABS.iter().position(|t| *t == self).unwrap_or(0);
        SCANNER_TABS[(i + SCANNER_TABS.len() - 1) % SCANNER_TABS.len()]
    }
}

// ----------------------------------------------------------------------------
impl App {
    /// Speed threshold per minute (%/min) required for the Anomaly Radar to treat a move as
    /// "sudden". The raw move threshold alone falls short over long intervals, so the speed is
    /// also checked.
    pub const RADAR_MIN_SPEED_PCT_PER_MIN: f64 = 0.5;
    /// Updates the scanner data and recomputes the Anomaly Radar (`radar`).
    ///
    /// The radar is derived from the price move between two consecutive snapshots. It does not
    /// rely on volume deltas: 24h rolled volume can only shift by thousandths over a few seconds;
    /// instead the move is normalized as speed per minute. If there is no previous snapshot to
    /// compare against (first load), or the interval is too long / shorter than half a second,
    /// the radar is filled with the 24h top movers and the events are marked `live = false`.
    pub fn apply_scanner_snapshot(&mut self, rows: Vec<ScannerRow>, now: i64) {
        const MIN_INTERVAL_MS: i64 = 500;
        const MAX_INTERVAL_MS: i64 = 180_000;
        // A raw move of at least 0.15% filters out noise; over long intervals the speed
        // threshold kicks in
        const MIN_MOVE_PCT: f64 = 0.15;

        let interval = if self.scanner_updated > 0 {
            now - self.scanner_updated
        } else {
            0
        };
        let comparable =
            !self.scanner.is_empty() && (MIN_INTERVAL_MS..=MAX_INTERVAL_MS).contains(&interval);
        let mut events = Vec::new();

        if comparable {
            let prev: HashMap<&str, f64> = self
                .scanner
                .iter()
                .map(|r| (r.pair.as_str(), r.price))
                .collect();
            let minutes = interval as f64 / 60_000.0;
            for r in &rows {
                if r.qvol < 5_000_000.0 || r.price <= 0.0 {
                    continue;
                }
                let Some(&old_px) = prev.get(r.pair.as_str()) else {
                    continue;
                };
                if old_px <= 0.0 {
                    continue;
                }
                let mv = (r.price - old_px) / old_px * 100.0;
                let speed = mv / minutes;
                if mv.abs() >= MIN_MOVE_PCT && speed.abs() >= Self::RADAR_MIN_SPEED_PCT_PER_MIN {
                    events.push(RadarEvent {
                        pair: r.pair.clone(),
                        label: r.label.clone(),
                        price: r.price,
                        move_pct: mv,
                        interval_s: (interval / 1000).max(1) as u64,
                        speed_per_min: speed,
                        chg_24h: r.chg_pct,
                        qvol: r.qvol,
                        decimals: r.decimals,
                        ts: now,
                        live: true,
                    });
                }
            }
        }

        if events.is_empty() {
            // Comparison is not possible or the market is quiet: 24h moves are shown
            let mut movers: Vec<&ScannerRow> =
                rows.iter().filter(|r| r.qvol >= 20_000_000.0).collect();
            movers.sort_by(|a, b| b.chg_pct.abs().total_cmp(&a.chg_pct.abs()));
            events = movers
                .into_iter()
                .take(20)
                .map(|r| RadarEvent {
                    pair: r.pair.clone(),
                    label: r.label.clone(),
                    price: r.price,
                    move_pct: r.chg_pct,
                    interval_s: 0,
                    speed_per_min: 0.0,
                    chg_24h: r.chg_pct,
                    qvol: r.qvol,
                    decimals: r.decimals,
                    ts: now,
                    live: false,
                })
                .collect();
        } else {
            events.sort_by(|a, b| b.move_pct.abs().total_cmp(&a.move_pct.abs()));
            events.truncate(25);
        }
        self.radar = events;
        self.scanner = rows;
        self.scanner_updated = now;
        self.scanner_requested = false;
    }
    /// Market breadth: (gainers, losers, average 8h funding rate)
    #[must_use]
    pub fn market_breadth(&self) -> (usize, usize, f64) {
        let mut up = 0usize;
        let mut down = 0usize;
        let mut f_sum = 0.0f64;
        let mut f_cnt = 0usize;
        for r in &self.scanner {
            if r.chg_pct > 0.0 {
                up += 1;
            } else if r.chg_pct < 0.0 {
                down += 1;
            }
            if let Some(f) = r.funding {
                f_sum += f;
                f_cnt += 1;
            }
        }
        let avg_f = if f_cnt > 0 { f_sum / f_cnt as f64 } else { 0.0 };
        (up, down, avg_f)
    }
    /// Returns the scanner rows sorted for the selected tab.
    #[must_use]
    pub fn sorted_scanner(&self, tab: ScannerTab) -> Vec<&ScannerRow> {
        let mut rows: Vec<&ScannerRow> = self.scanner.iter().collect();
        match tab {
            ScannerTab::Gainers => rows.sort_by(|a, b| b.chg_pct.total_cmp(&a.chg_pct)),
            ScannerTab::Losers => rows.sort_by(|a, b| a.chg_pct.total_cmp(&b.chg_pct)),
            ScannerTab::Volume => rows.sort_by(|a, b| b.qvol.total_cmp(&a.qvol)),
            ScannerTab::Funding => rows.sort_by(|a, b| {
                let fa = a.funding.map_or(-1.0, f64::abs);
                let fb = b.funding.map_or(-1.0, f64::abs);
                fb.total_cmp(&fa)
            }),
        }
        rows
    }
}
