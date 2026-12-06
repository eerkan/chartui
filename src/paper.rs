//! Realistic paper trading simulator and journal (`~/.config/chartui/paper.toml`).
//!
//! Virtual balance ($10,000), market and limit Long/Short orders, automatic TP / SL /
//! liquidation triggering at the live price, a closed-trade journal and an equity curve.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::app::{Position, Side, now_ms};
use crate::num::is_pos;
use crate::t;

const DEFAULT_BALANCE: f64 = 10_000.0;
const TAKER_FEE: f64 = 0.0004;

/// A pending limit order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PaperOrder {
    /// Pair name
    pub symbol: String,
    /// Direction
    pub side: Side,
    /// Limit price
    pub limit_price: f64,
    /// Quantity (base asset)
    pub qty: f64,
    /// Leverage
    pub leverage: f64,
    /// Take-profit price
    pub tp: Option<f64>,
    /// Stop-loss price
    pub sl: Option<f64>,
    /// Time the order was placed (Unix ms)
    pub created_at: i64,
}

/// Record of a closed trade.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JournalEntry {
    /// Pair name
    pub symbol: String,
    /// Direction
    pub side: Side,
    /// Entry price
    pub entry: f64,
    /// Exit price
    pub exit: f64,
    /// Quantity (base asset)
    pub qty: f64,
    /// Leverage
    pub leverage: f64,
    /// Net `PnL` (USDT, after fees)
    pub pnl: f64,
    /// Return percentage
    pub roe_pct: f64,
    /// Close reason
    pub reason: String,
    /// Close time (Unix ms)
    pub closed_at: i64,
}

/// Paper (simulated) account: balance, open positions, pending orders, and journal.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PaperAccount {
    /// Current balance (USDT)
    pub balance: f64,
    /// Initial balance
    pub initial_balance: f64,
    /// Open positions
    pub positions: Vec<Position>,
    /// Pending limit orders
    pub orders: Vec<PaperOrder>,
    /// Closed trades
    pub journal: Vec<JournalEntry>,
    /// Equity curve samples
    pub equity_history: Vec<f64>,
}

impl Default for PaperAccount {
    fn default() -> Self {
        Self {
            balance: DEFAULT_BALANCE,
            initial_balance: DEFAULT_BALANCE,
            positions: Vec::new(),
            orders: Vec::new(),
            journal: Vec::new(),
            equity_history: vec![DEFAULT_BALANCE],
        }
    }
}

/// Close reason: liquidation. The value written to the journal does not depend on the language;
/// [`reason_label`] translates it on screen.
pub const REASON_LIQ: &str = "LIQ";
/// Close reason: the user closed the position by hand.
pub const REASON_MANUAL: &str = "MANUAL";

/// The on-screen form of a journal's close reason (`"LIQ"`, `"TP"`, `"SL"`). The Turkish labels
/// `LİK` and `Manuel` written by earlier versions are understood too, so journals saved then read
/// as before.
#[must_use]
pub fn reason_label(reason: &str) -> String {
    match reason {
        // The neutral values are uppercase (`MANUAL`); the display labels are not. The Turkish
        // labels were written by the versions before the journal became language-neutral.
        REASON_LIQ | "LİK" => crate::i18n::tr("LIQ"),
        REASON_MANUAL | "Manuel" => crate::i18n::tr("Manual"),
        other => crate::i18n::tr(other),
    }
    .to_string()
}

impl PaperAccount {
    /// Path of the journal file: `CHARTUI_PAPER` if set, otherwise `~/.config/chartui/paper.toml`;
    /// `None` if `HOME` is unset.
    pub fn default_path() -> Option<PathBuf> {
        crate::persist::user_path("CHARTUI_PAPER", "paper.toml")
    }

    /// Parses the TOML text; missing fields take their default values, `None` on failure.
    pub fn parse(text: &str) -> Option<Self> {
        toml::from_str(text).ok()
    }

    /// Reads the journal; `None` if it cannot be read or parsed. See [`PaperAccount::load`] for
    /// safe loading that keeps a corrupt file from being overwritten by the next save.
    pub fn load_from(path: &Path) -> Option<Self> {
        Self::parse(&fs::read_to_string(path).ok()?)
    }

    /// Loads the journal safely: if the file is missing or empty, a default account is returned;
    /// a corrupt file is backed up and a warning to show the user is prepared.
    pub fn load(path: &Path) -> crate::persist::Loaded<Self> {
        crate::persist::load_or_default(path, Self::parse)
    }

    /// Writes the journal to a file as TOML.
    ///
    /// # Errors
    ///
    /// If the parent directory cannot be created or the file cannot be written. The content is
    /// first written to a temporary file, which is then renamed.
    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        let body = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        crate::persist::write_atomically(path, &body)
    }

    /// Opens a virtual position with a market order (margin + fee are deducted).
    ///
    /// # Errors
    ///
    /// If the virtual balance cannot cover the margin + fee; the message text is shown directly
    /// to the user.
    pub fn open_market(&mut self, pos: Position) -> Result<(), String> {
        let margin = pos.margin();
        let fee = pos.entry * pos.qty * TAKER_FEE;
        if margin + fee > self.balance {
            return Err(t!(
                "Insufficient paper balance (needed: ${:.2})",
                margin + fee
            ));
        }
        self.balance -= margin + fee;
        self.positions.push(pos);
        Ok(())
    }

    /// Adds a pending limit order (fills automatically when the price touches the target).
    ///
    /// # Errors
    ///
    /// If the limit price or quantity is not positive, or the leverage is less than 1.
    pub fn place_limit(&mut self, order: PaperOrder) -> Result<(), String> {
        if !(is_pos(order.limit_price) && is_pos(order.qty) && order.leverage >= 1.0) {
            return Err(t!("Invalid order parameters").to_string());
        }
        self.orders.push(order);
        Ok(())
    }

    /// Closes an open position at the given price and reason; records it in the journal.
    pub fn close_position(
        &mut self,
        idx: usize,
        exit_price: f64,
        reason: &str,
    ) -> Option<JournalEntry> {
        if idx >= self.positions.len() {
            return None;
        }
        let pos = self.positions.remove(idx);
        let margin = pos.margin();
        // Net `PnL`: entry and exit fees are deducted together so the journal amount equals the
        // balance change. The loss cannot exceed the margin (isolated margin): the liquidation
        // loss is at most the margin.
        let entry_fee = pos.entry * pos.qty * TAKER_FEE;
        let fees = entry_fee + exit_price * pos.qty * TAKER_FEE;
        let pnl = pos.pnl(exit_price).max(-margin) - fees;
        let roe_pct = if margin > 0.0 {
            pnl / margin * 100.0
        } else {
            0.0
        };
        // The entry fee was deducted at open; on close it is added back together with the margin
        self.balance = (self.balance + margin + entry_fee + pnl).max(0.0);
        let entry = JournalEntry {
            symbol: pos.symbol,
            side: pos.side,
            entry: pos.entry,
            exit: exit_price,
            qty: pos.qty,
            leverage: pos.leverage,
            pnl,
            roe_pct,
            reason: reason.to_string(),
            closed_at: now_ms(),
        };
        self.journal.push(entry.clone());
        self.equity_history.push(self.balance);
        if self.equity_history.len() > 200 {
            self.equity_history.remove(0);
        }
        Some(entry)
    }

    /// Processes pending limit orders and the TP/SL/LIQ levels of open positions when a new live
    /// price arrives. Returns: event messages to show the user.
    pub fn on_price(&mut self, pair: &str, price: f64) -> Vec<String> {
        let mut events = Vec::new();
        if !is_pos(price) {
            return events;
        }

        // 1) Filling of limit orders
        let mut i = 0;
        while i < self.orders.len() {
            let o = &self.orders[i];
            let filled = o.symbol.eq_ignore_ascii_case(pair)
                && match o.side {
                    Side::Long => price <= o.limit_price,
                    Side::Short => price >= o.limit_price,
                };
            if filled {
                let ord = self.orders.remove(i);
                let pos = Position {
                    symbol: ord.symbol.clone(),
                    side: ord.side,
                    entry: ord.limit_price,
                    qty: ord.qty,
                    leverage: ord.leverage,
                    tp: ord.tp,
                    sl: ord.sl,
                };
                let filled = self.open_market(pos);
                // If the balance is insufficient the order cannot fill; report it as cancelled
                // instead of dropping it silently
                let head = t!(
                    "PAPER LIMIT {}: {} {} @ {:.2}",
                    if filled.is_ok() {
                        t!("FILLED")
                    } else {
                        t!("CANCELLED")
                    },
                    ord.symbol,
                    ord.side.label(),
                    ord.limit_price
                );
                events.push(match filled {
                    Ok(()) => head,
                    Err(e) => format!("{head} — {e}"),
                });
            } else {
                i += 1;
            }
        }

        // 2) TP / SL / liquidation check on open positions
        let mut idx = 0;
        while idx < self.positions.len() {
            let p = &self.positions[idx];
            if !p.symbol.eq_ignore_ascii_case(pair) {
                idx += 1;
                continue;
            }
            let liq = p.liq_price();
            let reason = match p.side {
                Side::Long => {
                    if price <= liq {
                        Some(REASON_LIQ)
                    } else if p.sl.is_some_and(|s| price <= s) {
                        Some("SL")
                    } else if p.tp.is_some_and(|t| price >= t) {
                        Some("TP")
                    } else {
                        None
                    }
                }
                Side::Short => {
                    if price >= liq {
                        Some(REASON_LIQ)
                    } else if p.sl.is_some_and(|s| price >= s) {
                        Some("SL")
                    } else if p.tp.is_some_and(|t| price <= t) {
                        Some("TP")
                    } else {
                        None
                    }
                }
            };
            if let Some(r) = reason {
                if let Some(j) = self.close_position(idx, price, r) {
                    let sign = if j.pnl >= 0.0 { "+" } else { "-" };
                    events.push(t!(
                        "PAPER {}: {} {}${:.2} ({:+.1}%)",
                        reason_label(r),
                        j.symbol,
                        sign,
                        j.pnl.abs(),
                        j.roe_pct
                    ));
                }
            } else {
                idx += 1;
            }
        }
        events
    }

    /// Percentage of trades that closed in profit; `0.0` if there are no trades.
    pub fn win_rate(&self) -> f64 {
        if self.journal.is_empty() {
            return 0.0;
        }
        let wins = self.journal.iter().filter(|j| j.pnl > 0.0).count();
        wins as f64 / self.journal.len() as f64 * 100.0
    }

    /// Total realized `PnL` (USDT).
    pub fn realized_pnl(&self) -> f64 {
        self.journal.iter().map(|j| j.pnl).sum()
    }

    /// Resets the account to the initial balance and clears all records.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}
