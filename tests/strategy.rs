//! Integration tests exercising the behavior through the public API of the `strategy` module.

use chartui::app::Candle;
use chartui::indicators::IndicatorConfig;
use chartui::strategy::*;

fn wave_candles(n: usize) -> Vec<Candle> {
    (0..n)
        .map(|i| {
            let p = 100.0 + (i as f64 * 0.18).sin() * 15.0 + i as f64 * 0.08;
            Candle {
                open_time: i as i64 * 60_000,
                open: p - 0.5,
                high: p + 1.5,
                low: p - 1.5,
                close: p,
                volume: 10.0,
                buy_volume: 6.0,
                ..Default::default()
            }
        })
        .collect()
}

#[test]
fn every_strategy_produces_valid_report() {
    let cs = wave_candles(240);
    let cfg = IndicatorConfig::default();
    for s in ALL_STRATEGIES {
        let r = run_backtest(&cs, s, cfg, &BacktestSettings::default());
        assert_eq!(r.equity.len(), cs.len());
        assert!(r.win_rate_pct >= 0.0 && r.win_rate_pct <= 100.0);
        assert!(r.max_drawdown_pct >= 0.0);
        assert!(!r.signals.is_empty(), "{s:?} must produce signals");
    }
}

#[test]
fn equity_never_goes_negative_when_a_short_is_squeezed() {
    // Rally -> sharp drop (short signal) -> the price jumps to three times the entry
    let mut cs = wave_candles(60);
    let start = cs.last().map_or(100.0, |c| c.close);
    for i in 0..20 {
        let p = start - 2.0 * (i as f64 + 1.0);
        cs.push(Candle {
            open_time: (60 + i) * 60_000,
            open: p + 1.0,
            high: p + 1.5,
            low: p - 1.5,
            close: p,
            volume: 10.0,
            buy_volume: 5.0,
            ..Default::default()
        });
    }
    for i in 0..90 {
        cs.push(Candle {
            open_time: (80 + i) * 60_000,
            open: 400.0,
            high: 401.0,
            low: 399.0,
            close: 400.0,
            volume: 10.0,
            buy_volume: 6.0,
            ..Default::default()
        });
    }

    let r = run_backtest(
        &cs,
        StrategyId::EmaCross,
        IndicatorConfig::default(),
        &BacktestSettings::default(),
    );

    assert!(
        r.trades.iter().any(|t| !t.long),
        "the scenario must produce a short trade: {:?}",
        r.trades
    );
    // The position burns down entirely (-100%) but the equity never goes negative
    assert!(
        r.trades.iter().all(|t| t.pnl_pct >= -100.0),
        "{:?}",
        r.trades
    );
    assert!(r.equity.iter().all(|e| *e >= 0.0), "negative equity");
    assert!(r.net_return_pct >= -100.0);
}

#[test]
fn slippage_costs_every_trade_twice_its_percentage() {
    let cs = wave_candles(240);
    let cfg = IndicatorConfig::default();
    let plain = run_backtest(&cs, StrategyId::EmaCross, cfg, &BacktestSettings::default());
    let slipping = run_backtest(
        &cs,
        StrategyId::EmaCross,
        cfg,
        &BacktestSettings {
            slippage_pct: 0.01,
            ..BacktestSettings::default()
        },
    );
    assert_eq!(plain.trades.len(), slipping.trades.len());
    assert_ne!(plain.trades.len(), 0, "the wave produces trades");
    // 0.01% on each of the two sides: 0.02 percentage points less per trade
    for (a, b) in plain.trades.iter().zip(&slipping.trades) {
        assert!(
            (a.pnl_pct - b.pnl_pct - 0.02).abs() < 1e-9,
            "{} vs {}",
            a.pnl_pct,
            b.pnl_pct
        );
    }
    assert!(slipping.net_return_pct < plain.net_return_pct);
    // The costs do not change the signals
    assert_eq!(plain.signals.len(), slipping.signals.len());
}

#[test]
fn the_side_setting_leaves_one_direction_out() {
    let cs = wave_candles(240);
    let cfg = IndicatorConfig::default();
    let with = |direction| {
        run_backtest(
            &cs,
            StrategyId::EmaCross,
            cfg,
            &BacktestSettings {
                direction,
                ..BacktestSettings::default()
            },
        )
    };
    let both = with(Direction::Both);
    assert!(
        both.trades.iter().any(|t| t.long) && both.trades.iter().any(|t| !t.long),
        "the wave produces trades in both directions: {:?}",
        both.trades
    );
    for (direction, long) in [(Direction::Long, true), (Direction::Short, false)] {
        let one = with(direction);
        assert!(one.trades.iter().all(|t| t.long == long), "{direction:?}");
        assert!(one.signals.iter().all(|s| s.long == long), "{direction:?}");
        assert!(
            one.trades.len() < both.trades.len(),
            "{direction:?} trades less often"
        );
        // The signals are a subset of the ones of the two-sided run
        for s in &one.signals {
            assert!(
                both.signals
                    .iter()
                    .any(|b| b.idx == s.idx && b.long == s.long)
            );
        }
    }
    // The cycle of the `d` key and the sides it lets through
    assert_eq!(Direction::Both.next(), Direction::Long);
    assert_eq!(Direction::Long.next(), Direction::Short);
    assert_eq!(Direction::Short.next(), Direction::Both);
    assert!(Direction::Long.allows(true) && !Direction::Long.allows(false));
    assert!(Direction::Short.allows(false) && !Direction::Short.allows(true));
    assert!(Direction::Both.allows(true) && Direction::Both.allows(false));
}

#[test]
fn the_setting_keys_step_through_the_usual_costs() {
    let mut s = BacktestSettings {
        fee_pct: 0.04,
        slippage_pct: 0.0,
        direction: Direction::Both,
    };
    s.next_fee();
    assert_eq!(s.fee_pct, 0.05);
    s.next_fee();
    assert_eq!(s.fee_pct, 0.07);
    // A value of its own (from the settings file): the next usual one above it
    s.fee_pct = 0.03;
    s.next_fee();
    assert_eq!(s.fee_pct, 0.04);
    // After the largest one the list starts again
    s.fee_pct = 0.2;
    s.next_fee();
    assert_eq!(s.fee_pct, 0.02);
    s.next_slippage();
    assert_eq!(s.slippage_pct, 0.01);
    s.slippage_pct = 0.1;
    s.next_slippage();
    assert_eq!(s.slippage_pct, 0.0);
    assert!(
        (s.side_cost() - 0.0002).abs() < 1e-12,
        "fee and slippage, as a fraction"
    );
}

#[test]
fn costs_read_from_a_file_are_kept_to_what_a_cost_can_be() {
    let odd = BacktestSettings {
        fee_pct: 50.0,
        slippage_pct: -1.0,
        direction: Direction::Short,
    }
    .sanitized();
    assert_eq!((odd.fee_pct, odd.slippage_pct), (5.0, 0.0));
    assert_eq!(odd.direction, Direction::Short);
    let broken = BacktestSettings {
        fee_pct: f64::NAN,
        slippage_pct: f64::INFINITY,
        direction: Direction::Both,
    }
    .sanitized();
    assert_eq!((broken.fee_pct, broken.slippage_pct), (0.04, 0.0));
}

#[test]
fn a_parameter_sweep_runs_the_classic_sets_with_the_current_ones_first() {
    let cs = wave_candles(240);
    let settings = BacktestSettings::default();
    let cfg = IndicatorConfig::default();
    let rows = sweep(&cs, StrategyId::EmaCross, cfg, &settings);
    // The default pair 9/21 is one of the classic sets: nothing is added in front of them
    let labels: Vec<&str> = rows.iter().map(|r| r.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "5/20", "8/21", "9/21", "10/50", "12/26", "20/50", "26/99", "50/200"
        ]
    );
    assert_eq!(rows.iter().filter(|r| r.current).count(), 1);
    assert!(rows[2].current, "9/21 is the pair of the default settings");
    for row in &rows {
        assert_eq!(row.report.equity.len(), cs.len());
        assert_eq!(row.report.strategy, StrategyId::EmaCross);
    }
    // The default run is the row of the default parameters
    let own = run_backtest(&cs, StrategyId::EmaCross, cfg, &settings);
    assert_eq!(rows[2].report.net_return_pct, own.net_return_pct);

    // Settings of one's own come first, marked as current
    let custom = IndicatorConfig {
        ema: [7, 33, 55],
        ..cfg
    };
    let rows = sweep(&cs, StrategyId::EmaCross, custom, &settings);
    assert_eq!(rows[0].label, "7/33");
    assert!(rows[0].current);
    assert_eq!(rows.len(), 9);

    // The other strategies are described by their own parameters
    assert_eq!(parameter_label(StrategyId::RsiReversal, &cfg), "14");
    assert_eq!(
        parameter_label(StrategyId::BollingerRevert, &cfg),
        "20 x 2.0"
    );
    assert_eq!(parameter_label(StrategyId::MacdCross, &cfg), "12/26/9");
    assert_eq!(parameter_label(StrategyId::Supertrend, &cfg), "10 x 3.0");
    for (strategy, first, last) in [
        (StrategyId::RsiReversal, "7", "25"),
        (StrategyId::BollingerRevert, "10 x 2.0", "26 x 2.5"),
        (StrategyId::MacdCross, "5/35/5", "19/39/9"),
        (StrategyId::Supertrend, "7 x 2.0", "20 x 3.0"),
    ] {
        let rows = sweep(&cs, strategy, cfg, &settings);
        assert_eq!(rows[0].label, first, "{strategy:?}");
        assert_eq!(rows.last().unwrap().label, last, "{strategy:?}");
        assert_eq!(rows.iter().filter(|r| r.current).count(), 1, "{strategy:?}");
    }
}

#[test]
fn a_comparison_ranks_the_strategies_by_net_return() {
    let cs = wave_candles(240);
    let reps = compare_all_strategies(
        &cs,
        IndicatorConfig::default(),
        &BacktestSettings::default(),
    );
    assert_eq!(reps.len(), ALL_STRATEGIES.len());
    assert!(
        reps.windows(2)
            .all(|w| w[0].net_return_pct >= w[1].net_return_pct),
        "best first"
    );
}
