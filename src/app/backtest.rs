//! Backtests over the series as it is shown: the candles of the chart (merged when the time
//! zoom is out) or the units of a price-based chart.

use super::App;
use super::market::Candle;
use crate::strategy::{
    BacktestReport, StrategyId, SweepRow, compare_all_strategies, run_backtest, sweep,
};

impl App {
    /// Gives `run` the candles a backtest runs on: the series as shown on the chart, without
    /// the candle that is still forming. On a price-based chart these are the bricks, lines,
    /// columns or bars. The slice is borrowed from the app and lives only during the call.
    pub fn with_backtest_candles<T>(&self, run: impl FnOnce(&[Candle]) -> T) -> T {
        let shown = self.shown();
        let all = shown.candles();
        run(&all[..all.len() - usize::from(shown.forming())])
    }
    /// Number of candles a backtest runs on.
    #[must_use]
    pub fn backtest_len(&self) -> usize {
        self.with_backtest_candles(<[Candle]>::len)
    }
    /// Backtests a strategy over the shown series, with the costs and the sides of
    /// [`App::backtest`].
    #[must_use]
    pub fn backtest_strategy(&self, strategy: StrategyId) -> BacktestReport {
        self.with_backtest_candles(|c| run_backtest(c, strategy, self.indicators, &self.backtest))
    }
    /// Compares every strategy over the shown series, best net return first.
    #[must_use]
    pub fn compare_strategies(&self) -> Vec<BacktestReport> {
        self.with_backtest_candles(|c| compare_all_strategies(c, self.indicators, &self.backtest))
    }
    /// Runs a strategy over its classic parameter sets, the settings of the chart first.
    #[must_use]
    pub fn sweep_strategy(&self, strategy: StrategyId) -> Vec<SweepRow> {
        self.with_backtest_candles(|c| sweep(c, strategy, self.indicators, &self.backtest))
    }
}
