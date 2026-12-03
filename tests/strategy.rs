//! `strategy` modülünün genel API'si üzerinden davranışını sınayan entegrasyon testleri.

use tui_btc::app::Candle;
use tui_btc::indicators::IndicatorConfig;
use tui_btc::strategy::*;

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
        let r = run_backtest(&cs, s, cfg);
        assert_eq!(r.equity.len(), cs.len());
        assert!(r.win_rate_pct >= 0.0 && r.win_rate_pct <= 100.0);
        assert!(r.max_drawdown_pct >= 0.0);
        assert!(!r.signals.is_empty(), "{s:?} sinyal üretmeli");
    }
}
