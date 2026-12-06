//! Technical indicators, volume profile (VPVR), CVD, Fibonacci, Heikin-Ashi, and the price-based
//! charts (Renko, Line Break, Kagi).
//!
//! All of them are pure functions; there is no state or screen dependency.

pub mod bricks;
mod config;
mod events;
mod levels;
mod ma;
mod osc;
mod stats;
mod trend;
mod volume;

pub use bricks::Built;
pub use config::IndicatorConfig;
pub use events::{
    CandlePattern, CandlePatternKind, DivKind, Divergence, StructureEvent, StructureKind,
    candle_patterns, divergences, market_structure,
};
pub use levels::{FIB_RATIOS, FibLevels, LiqCluster, fibonacci_levels, liquidation_clusters};
pub use ma::{BB_MULT, BB_PERIOD, EMA_PERIODS, MA_PERIODS, bollinger, ema, heikin_ashi, sma};
pub use osc::{
    ATR_PERIOD, MACD_FAST, MACD_SIGNAL, MACD_SLOW, MacdPoint, RSI_PERIOD, StochRsiPoint, atr, macd,
    rsi, stoch_rsi,
};
pub use stats::correlation;
pub use trend::{
    IchimokuPoint, KUMO_SHIFT, SUPERTREND_MULT, SUPERTREND_PERIOD, SupertrendPoint, ichimoku,
    ichimoku_forward, supertrend,
};
pub use volume::{CvdPoint, VolumeProfile, VpBin, cvd, volume_profile, vwap};
