//! Read-only live account summary.

use super::enums::Side;

/// A single open position on the read-only live Binance Futures account
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LivePosition {
    /// Pair name
    pub symbol: String,
    /// Direction
    pub side: Side,
    /// Average entry price
    pub entry: f64,
    /// Position quantity (base asset)
    pub qty: f64,
    /// Leverage
    pub leverage: f64,
    /// Mark price
    pub mark: f64,
    /// Unrealized `PnL` (USDT)
    pub pnl: f64,
}

/// Read-only live Binance Futures account summary (with an optional API key)
#[derive(Clone, Debug, Default)]
pub struct LiveAccount {
    /// Wallet balance (USDT)
    pub wallet_balance: f64,
    /// Total unrealized `PnL` (USDT)
    pub unrealized_pnl: f64,
    /// Open positions
    pub positions: Vec<LivePosition>,
    /// Last successful fetch (Unix ms)
    pub updated: i64,
    /// Last request error; if set, the data is considered stale
    pub error: Option<String>,
}
