//! tui-btc: live Binance USDT-M futures charts, indicators, order book and alerts in the terminal.
//!
//! - [`app`]: state model and screen-independent logic
//! - [`indicators`]: technical indicators (SMA, EMA, Bollinger, VWAP, RSI, MACD, Heikin-Ashi)
//! - [`binance`]: REST client and candle/trade helpers
//! - [`stream`]: WebSocket live stream
//! - [`runtime`]: background threads
//! - [`config`] / [`cli`]: persistent settings and command-line options
//! - [`persist`]: safe reading and writing of user files
//! - [`chart`] / [`ui`]: drawing
//! - [`input`]: keyboard and mouse
//! - [`sessions`]: trading sessions and the clocks they follow
//! - [`i18n`]: Turkish/English UI language

// Panic sources are forbidden outside tests: the UI must run without crashing at every
// terminal size and in every data state; error paths must be expressed with `Option`/`Result`.
// In tests and examples (`tests/`, `examples/` is a separate crate) unwrap/expect is allowed.
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::todo,
        clippy::unimplemented,
        clippy::unreachable
    )
)]

/// Crate version (`Cargo.toml`). `--version`, the help screen, the bottom bar and the `:version`
/// command read it from here; the version is changed only in `Cargo.toml`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub mod app;
pub mod binance;
pub mod chart;
pub mod cli;
pub mod config;
pub mod export;
pub mod i18n;
pub mod indicators;
pub mod input;
pub mod notify;
mod num;
pub mod paper;
pub mod persist;
pub mod runtime;
pub mod sessions;
pub mod strategy;
pub mod stream;
pub mod theme;
pub mod ui;

#[cfg(any(test, feature = "dev"))]
pub mod sample;
