//! Integration tests exercising the behavior through the public API of the `indicators` module.

use tui_btc::app::Candle;
use tui_btc::indicators::*;

fn c(t: i64, o: f64, h: f64, l: f64, cl: f64, v: f64) -> Candle {
    Candle {
        open_time: t,
        open: o,
        high: h,
        low: l,
        close: cl,
        volume: v,
        ..Default::default()
    }
}

#[test]
fn ema_seeds_with_sma_and_tracks_step() {
    let vals = [10.0, 10.0, 10.0, 20.0, 20.0];
    let e = ema(&vals, 3);
    assert_eq!(e[0], None);
    assert!((e[2].unwrap() - 10.0).abs() < 1e-9);
    assert!((e[3].unwrap() - 15.0).abs() < 1e-9);
    assert!((e[4].unwrap() - 17.5).abs() < 1e-9);
}

#[test]
fn bollinger_bands_symmetric_around_mean() {
    let vals = [10.0, 12.0, 14.0, 12.0, 10.0];
    let bb = bollinger(&vals, 5, 2.0);
    let (hi, mid, lo) = bb[4].unwrap();
    assert!((mid - 11.6).abs() < 1e-9);
    assert!(((hi - mid) - (mid - lo)).abs() < 1e-9);
}

#[test]
fn vwap_resets_at_utc_midnight() {
    const DAY_MS: i64 = 86_400_000;
    let cs = vec![
        c(DAY_MS - 60_000, 100.0, 103.0, 97.0, 100.0, 2.0),
        c(DAY_MS + 60_000, 200.0, 206.0, 194.0, 200.0, 1.0),
        c(DAY_MS + 120_000, 230.0, 230.0, 230.0, 230.0, 3.0),
    ];
    let v = vwap(&cs);
    assert!((v[0].unwrap() - 100.0).abs() < 1e-9);
    assert!((v[2].unwrap() - 222.5).abs() < 1e-9);
}

#[test]
fn rsi_handles_monotonic_trends_and_bounds() {
    let up: Vec<f64> = (0..30).map(|i| 100.0 + i as f64).collect();
    assert!((rsi(&up, 14)[14].unwrap() - 100.0).abs() < 1e-9);
    let down: Vec<f64> = (0..30).map(|i| 200.0 - i as f64).collect();
    assert!((rsi(&down, 14)[29].unwrap() - 0.0).abs() < 1e-9);
}

#[test]
fn macd_starts_at_slow_plus_signal_minus_two() {
    let vals: Vec<f64> = (0..60)
        .map(|i| 100.0 + (i as f64 * 0.2).sin() * 5.0)
        .collect();
    let m = macd(&vals, 12, 26, 9);
    assert!(m[32].is_none());
    let p = m[33].unwrap();
    assert!(((p.macd - p.signal) - p.hist).abs() < 1e-9);
}

#[test]
fn cvd_accumulates_taker_buy_minus_sell() {
    let cs = vec![
        Candle {
            volume: 10.0,
            buy_volume: 8.0,
            ..Default::default()
        }, // delta = +6
        Candle {
            volume: 10.0,
            buy_volume: 3.0,
            ..Default::default()
        }, // delta = -4
    ];
    let pts = cvd(&cs);
    assert!((pts[0].delta - 6.0).abs() < 1e-9);
    assert!((pts[0].cum - 6.0).abs() < 1e-9);
    assert!((pts[1].delta - (-4.0)).abs() < 1e-9);
    assert!((pts[1].cum - 2.0).abs() < 1e-9);
}

#[test]
fn volume_profile_finds_poc() {
    let cs = vec![
        c(0, 100.0, 102.0, 100.0, 101.0, 10.0),
        c(60_000, 104.0, 106.0, 104.0, 105.0, 90.0),
        c(120_000, 108.0, 110.0, 108.0, 109.0, 15.0),
    ];
    let vp = volume_profile(&cs, 100.0, 110.0, 10).unwrap();
    assert!((vp.poc_price - 105.0).abs() <= 1.5, "POC={}", vp.poc_price);
    assert!(vp.max_vol > 0.0);
}

#[test]
fn fibonacci_computes_retracements() {
    let cs = vec![
        c(0, 100.0, 105.0, 100.0, 104.0, 1.0),
        c(60_000, 150.0, 200.0, 140.0, 190.0, 1.0),
    ];
    let fib = fibonacci_levels(&cs).unwrap();
    assert!(fib.uptrend);
    assert!((fib.levels[2].1 - 150.0).abs() < 1e-9, "0.5 = 150");
    assert!((fib.levels[3].1 - 138.2).abs() < 1e-9, "0.618 = 138.2");
}

#[test]
fn heikin_ashi_preserves_bounds_and_smooths_open() {
    let cs = vec![
        c(0, 100.0, 110.0, 90.0, 104.0, 5.0),
        c(60_000, 104.0, 120.0, 100.0, 116.0, 6.0),
    ];
    let ha = heikin_ashi(&cs);
    assert!((ha[0].open - 102.0).abs() < 1e-9);
    assert!((ha[1].open - 101.5).abs() < 1e-9);
}

#[test]
fn atr_supertrend_and_correlation_work() {
    let cs: Vec<Candle> = (0..40)
        .map(|i| {
            let p = 100.0 + i as f64 * 1.5;
            c(i * 60_000, p - 0.5, p + 2.0, p - 2.0, p, 10.0)
        })
        .collect();
    let a = atr(&cs, 14);
    assert!(a[12].is_none());
    assert!(a[13].unwrap() > 3.5);
    let st = supertrend(&cs, 10, 3.0);
    assert!(st.last().unwrap().unwrap().bullish);

    let mut x = vec![100.0];
    let mut y = vec![50.0];
    let mut z = vec![50.0];
    for i in 1..25 {
        let r = 0.01 * (i as f64 * 0.7).sin() + 0.004 * if i % 3 == 0 { 1.0 } else { -0.5 };
        x.push(x.last().unwrap() * (1.0 + r));
        y.push(y.last().unwrap() * (1.0 + r * 1.2));
        z.push(z.last().unwrap() * (1.0 - r * 1.1));
    }
    assert!(correlation(&x, &y).unwrap() > 0.99);
    assert!(correlation(&x, &z).unwrap() < -0.99);
}

#[test]
fn v6_ichimoku_stochrsi_structure_patterns_and_liq() {
    let mut cs = Vec::new();
    for i in 0..80 {
        let p = 100.0 + (i as f64 * 0.25).sin() * 8.0 + i as f64 * 0.3;
        cs.push(c(
            i * 60_000,
            p - 0.6,
            p + 1.8,
            p - 1.8,
            p + 0.5,
            10.0 + (i % 7) as f64 * 3.0,
        ));
    }
    let ichi = ichimoku(&cs);
    assert_eq!(ichi.len(), cs.len());
    assert!(ichi.last().unwrap().tenkan.is_some());
    assert!(ichi.last().unwrap().span_a.is_some());
    assert!(ichi.last().unwrap().span_b.is_some());

    let closes: Vec<f64> = cs.iter().map(|c| c.close).collect();
    let sr = stoch_rsi(&closes, 14, 14, 3, 3);
    let last_sr = sr.last().unwrap().expect("stoch_rsi ready");
    assert!((0.0..=100.0).contains(&last_sr.k) && (0.0..=100.0).contains(&last_sr.d));

    let ms = market_structure(&cs);
    assert!(!ms.is_empty(), "must produce BOS/CHoCH");

    // Hammer candle test
    let mut pat_cs = vec![c(0, 102.0, 103.0, 99.0, 100.0, 5.0)];
    pat_cs.push(c(60_000, 100.0, 101.2, 95.0, 101.0, 8.0));
    let pats = candle_patterns(&pat_cs);
    assert!(pats.iter().any(|p| p.kind == CandlePatternKind::Hammer));

    let liqs = liquidation_clusters(&cs, cs.last().unwrap().close);
    assert!(!liqs.is_empty(), "must produce liquidation bands");
    assert!(liqs.iter().all(|l| l.strength > 0.0 && l.strength <= 1.0));
}

#[test]
fn liquidation_clusters_estimate_from_swing_points() {
    // A clear V: drops from 110 to 90.5 and returns to 100; the highest volume is at the bottom
    // (long entry zone)
    let v_shape: Vec<Candle> = (0..40)
        .map(|i| {
            let base = if i < 20 {
                110.0 - i as f64
            } else {
                91.0 + (i - 20) as f64 * 0.45
            };
            c(
                i * 60_000,
                base,
                base + 0.5,
                base - 0.5,
                base,
                if (18..=22).contains(&i) { 50.0 } else { 1.0 },
            )
        })
        .collect();
    let last = v_shape.last().unwrap().close;
    let liqs = liquidation_clusters(&v_shape, last);

    // For longs opened at the bottom (90.5), liquidation prices with a 0.5% maintenance margin
    for (lev, dist) in [(10u16, 0.095), (25, 0.035), (50, 0.015), (100, 0.005)] {
        let hit = liqs
            .iter()
            .find(|l| !l.is_short_liq && l.leverage == lev)
            .unwrap_or_else(|| panic!("no {lev}x long liquidation"));
        assert!(
            (hit.price - 90.5 * (1.0 - dist)).abs() < 1e-9,
            "{lev}x: {}",
            hit.price
        );
        assert!(hit.price < last, "{lev}x must stay below the price");
    }
    // Since the highest volume is at the bottom the long side is at full strength; no swing high
    // means no short bands
    assert!((liqs.iter().find(|l| !l.is_short_liq).unwrap().strength - 1.0).abs() < 1e-9);
    assert!(
        liqs.iter().all(|l| !l.is_short_liq),
        "no swing high in the rising part"
    );
    assert_eq!(liqs.len(), 4);

    // Inverted V (ceiling): short entries at the top, liquidations above the price.
    // Since close = 200 - x the bottom 90.5 -> top 109.5; the last price is 200 - 99.55 = 100.45
    let inverted: Vec<Candle> = v_shape
        .iter()
        .map(|c| {
            let close = 200.0 - c.close;
            Candle {
                open_time: c.open_time,
                open: close,
                high: close + 0.5,
                low: close - 0.5,
                close,
                volume: c.volume,
                ..Default::default()
            }
        })
        .collect();
    let last = inverted.last().unwrap().close;
    let liqs = liquidation_clusters(&inverted, last);
    assert_eq!(liqs.len(), 4);
    assert!(liqs.iter().all(|l| l.is_short_liq && l.price > last));
    let l10 = liqs.iter().find(|l| l.leverage == 10).unwrap();
    assert!((l10.price - 109.5 * 1.095).abs() < 1e-9);

    // Without data or price no bands are produced
    assert!(liquidation_clusters(&v_shape[..5], last).is_empty());
    assert!(liquidation_clusters(&v_shape, 0.0).is_empty());
}
