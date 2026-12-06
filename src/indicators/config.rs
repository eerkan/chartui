//! Indicator parameters and clamping them into safe ranges.

use super::ma::BB_MULT;
use super::ma::BB_PERIOD;
use super::ma::EMA_PERIODS;
use super::ma::MA_PERIODS;
use super::osc::ATR_PERIOD;
use super::osc::MACD_FAST;
use super::osc::MACD_SIGNAL;
use super::osc::MACD_SLOW;
use super::osc::RSI_PERIOD;
use super::trend::SUPERTREND_MULT;
use super::trend::SUPERTREND_PERIOD;
use serde::{Deserialize, Serialize};

/// Indicator parameters customizable through `config.toml`
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct IndicatorConfig {
    /// Moving average periods
    pub ma: [usize; 3],
    /// EMA periods
    pub ema: [usize; 3],
    /// Bollinger period
    pub bb_period: usize,
    /// Bollinger multiplier
    pub bb_mult: f64,
    /// RSI period
    pub rsi_period: usize,
    /// MACD fast period
    pub macd_fast: usize,
    /// MACD slow period
    pub macd_slow: usize,
    /// MACD signal period
    pub macd_signal: usize,
    /// Supertrend period
    pub supertrend_period: usize,
    /// Supertrend multiplier
    pub supertrend_mult: f64,
    /// ATR period
    pub atr_period: usize,
}

// ----------------------------------------------------------------------------
impl Default for IndicatorConfig {
    fn default() -> Self {
        Self {
            ma: MA_PERIODS,
            ema: EMA_PERIODS,
            bb_period: BB_PERIOD,
            bb_mult: BB_MULT,
            rsi_period: RSI_PERIOD,
            macd_fast: MACD_FAST,
            macd_slow: MACD_SLOW,
            macd_signal: MACD_SIGNAL,
            supertrend_period: SUPERTREND_PERIOD,
            supertrend_mult: SUPERTREND_MULT,
            atr_period: ATR_PERIOD,
        }
    }
}

// ----------------------------------------------------------------------------
impl IndicatorConfig {
    /// Clamps parameters into safe ranges (e.g. periods at least 2, MACD slow greater than
    /// fast).
    #[must_use]
    pub fn sanitized(mut self) -> Self {
        for p in &mut self.ma {
            *p = (*p).clamp(2, 400);
        }
        for p in &mut self.ema {
            *p = (*p).clamp(2, 400);
        }
        self.bb_period = self.bb_period.clamp(2, 200);
        self.bb_mult = self.bb_mult.clamp(0.5, 5.0);
        self.rsi_period = self.rsi_period.clamp(2, 100);
        self.macd_fast = self.macd_fast.clamp(2, 100);
        self.macd_slow = self.macd_slow.clamp(self.macd_fast + 1, 200);
        self.macd_signal = self.macd_signal.clamp(2, 100);
        self.supertrend_period = self.supertrend_period.clamp(2, 100);
        self.supertrend_mult = self.supertrend_mult.clamp(0.5, 10.0);
        self.atr_period = self.atr_period.clamp(2, 100);
        self
    }
}
