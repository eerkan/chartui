//! Integration tests exercising the behavior through the public API of the `sample` module.
#![cfg(feature = "dev")]

use tui_btc::app::TIMEFRAMES;
use tui_btc::sample::*;

#[test]
fn sample_is_deterministic_and_complete() {
    let now = 1_795_466_200_000;
    let a = sample_app_at(now);
    let b = sample_app_at(now);
    for si in 0..a.symbols.len() {
        for ti in 0..TIMEFRAMES.len() {
            let (x, y) = (a.series(si, ti).unwrap(), b.series(si, ti).unwrap());
            assert_eq!(x.candles.len(), y.candles.len());
            assert!(x.loaded);
            assert!(x.candles[0].buy_volume > 0.0);
        }
        assert!(a.meta[si].spot_price.is_some());
    }
    assert_ne!(a.scanner, []);
}
