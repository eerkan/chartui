//! Integration tests exercising the behavior through the public API of the `app` module.

use tui_btc::app::*;

mod common;

use common::candle;

#[test]
fn alert_spec_parses_price_rsi_and_move() {
    assert_eq!(
        Alert::parse_spec("62,500.5"),
        Some((AlertKind::Price, 62_500.5))
    );
    assert_eq!(
        Alert::parse_spec("rsi>70"),
        Some((AlertKind::RsiAbove, 70.0))
    );
    assert_eq!(
        Alert::parse_spec("RSI < 25"),
        Some((AlertKind::RsiBelow, 25.0))
    );
    assert_eq!(Alert::parse_spec("%1.5"), Some((AlertKind::MovePct, 1.5)));
    assert_eq!(Alert::parse_spec("2%"), Some((AlertKind::MovePct, 2.0)));
    assert_eq!(
        Alert::parse_spec("vol>=3.5"),
        Some((AlertKind::VolSpike, 3.5))
    );
    assert_eq!(
        Alert::parse_spec("vol>0"),
        None,
        "a multiple of zero is no spike"
    );
    assert_eq!(Alert::parse_spec("turn"), Some((AlertKind::Turn, 0.0)));
    assert_eq!(
        Alert::parse_spec("emacross"),
        Some((AlertKind::EmaCross, 0.0))
    );
    assert_eq!(Alert::parse_spec("stflip"), Some((AlertKind::StFlip, 0.0)));
    assert_eq!(Alert::parse_spec("invalid"), None);
}

#[test]
fn alert_text_reads_the_condition_and_its_options() {
    let (kind, level, options) = Alert::parse("65000 2h repeat").unwrap();
    assert_eq!((kind, level), (AlertKind::Price, 65_000.0));
    assert!(options.repeat);
    assert_eq!(options.lifetime_ms, Some(7_200_000));
    // The options come in any order and count once at most
    let options = Alert::parse("RSI < 25 ONCE 30m").unwrap().2;
    assert!(!options.repeat);
    assert_eq!(options.lifetime_ms, Some(1_800_000));
    assert_eq!(Alert::parse("vol>3 1d").unwrap().0, AlertKind::VolSpike);
    assert_eq!(
        Alert::parse("turn 1w").unwrap().2.lifetime_ms,
        Some(604_800_000)
    );
    for bad in [
        "65000 soon", // not a lifetime
        "65000 0h",   // over at once
        "65000 2y",   // not a unit
        "65000 367d", // longer than a year
        "65000 repeat extra",
        "repeat", // no condition
        "",
    ] {
        assert!(Alert::parse(bad).is_none(), "{bad:?}");
    }
}

#[test]
fn invalid_numbers_are_rejected_only_where_the_kind_needs_one() {
    let mut app = App::new();
    let options = AlertOptions::default();
    assert!(!app.add_alert_with("BTCUSDT", AlertKind::VolSpike, 0.0, options));
    assert!(!app.add_alert_with("BTCUSDT", AlertKind::Price, f64::NAN, options));
    assert_eq!(app.alerts.len(), 0);
    assert!(app.add_alert_with("BTCUSDT", AlertKind::Turn, 0.0, options));
    assert!(app.add_alert_with("BTCUSDT", AlertKind::EmaCross, 0.0, options));
    assert!(app.add_alert_with("BTCUSDT", AlertKind::StFlip, 0.0, options));
    assert_eq!(app.alerts.len(), 3);
}

#[test]
fn depth_snapshot_is_stored_ascending() {
    // Binance returns bids best-first downward; the chart expects ascending order
    let lvl = |p: f64| Level { price: p, qty: 1.0 };
    let mut app = App::new();
    app.depth_requested = true;
    app.set_depth_chart(
        vec![lvl(103.0), lvl(101.0), lvl(102.0)],
        vec![lvl(104.0), lvl(106.0), lvl(105.0)],
    );
    assert!(!app.depth_requested);
    let prices = |v: &[Level]| v.iter().map(|l| l.price).collect::<Vec<_>>();
    assert_eq!(prices(&app.depth_chart.bids), vec![101.0, 102.0, 103.0]);
    assert_eq!(prices(&app.depth_chart.asks), vec![104.0, 105.0, 106.0]);
}

#[test]
fn condition_alerts_trigger_on_rsi_and_move() {
    let mut app = App::new();
    app.tickers[0] = Ticker {
        price: 100.0,
        open: 100.0,
        updated: 1,
        ..Default::default()
    };
    app.series_mut(0, TF_1M).candles = (0..25)
        .map(|i| candle(i * 60_000, 100.0 + i as f64))
        .collect();
    app.add_alert_kind("BTCUSDT", AlertKind::RsiAbove, 70.0);
    app.add_alert_kind("BTCUSDT", AlertKind::MovePct, 1.0);
    // Last candle open=124 -> price 126 (1.6% move + RSI=100)
    app.apply_ticker(
        0,
        Ticker {
            price: 126.0,
            ..Default::default()
        },
    );
    assert_eq!(app.pending_alerts.len(), 2);
    assert!(app.alerts.iter().all(|a| a.triggered));
}

#[test]
fn position_rr_and_sizing() {
    let p = Position {
        symbol: "BTCUSDT".into(),
        side: Side::Long,
        entry: 60_000.0,
        qty: 0.5,
        leverage: 10.0,
        tp: Some(66_000.0),
        sl: Some(58_000.0),
    };
    assert!((p.rr_ratio().unwrap() - 3.0).abs() < 1e-9);
    assert!((p.tp_pnl().unwrap() - 3_000.0).abs() < 1e-6);
    assert!((p.sl_pnl().unwrap() - (-1_000.0)).abs() < 1e-6);
    // $500 risk, $2000 SL distance -> 0.25 BTC
    assert!((Position::recommended_qty(60_000.0, 58_000.0, 500.0).unwrap() - 0.25).abs() < 1e-9);
}

#[test]
fn hlines_toggle_and_clear() {
    let mut app = App::new();
    assert!(app.toggle_hline("BTCUSDT", 61_000.0, 10.0));
    assert_eq!(app.hlines.len(), 1);
    assert!(!app.toggle_hline("BTCUSDT", 61_005.0, 10.0));
    assert!(app.hlines.is_empty(), "{:?}", app.hlines);
}

#[test]
fn basis_pct_computes_futures_vs_spot() {
    let m = MarketMeta {
        spot_price: Some(60_000.0),
        ..MarketMeta::default()
    };
    assert!((m.basis_pct(60_060.0).unwrap() - 0.1).abs() < 1e-9);
}

#[test]
fn dynamic_symbols_add_remove_and_preserve_series() {
    let mut app = App::new();
    app.series_mut(1, TF_1M).candles.push(candle(60_000, 0.1));
    let idx = app.add_or_select_symbol(SymbolInfo::from_input("sol").unwrap());
    assert_eq!(idx, 3);
    assert_eq!(app.remove_symbol(0), Some("BTCUSDT".to_string()));
    assert_eq!(app.symbols[0].pair, "DOGEUSDT");
    assert_eq!(app.series(0, TF_1M).unwrap().candles.len(), 1);
}

#[test]
fn rsi_alert_keeps_the_timeframe_it_was_created_on() {
    let mut app = App::new();
    app.series_mut(0, TF_1M).candles = (0..25)
        .map(|i| candle(i * 60_000, 100.0 + i as f64))
        .collect();
    app.add_alert_kind("BTCUSDT", AlertKind::RsiAbove, 70.0);
    // The chart switches to another timeframe (no data there); the alert stays on the 1m
    // timeframe it was created on
    app.timeframe = 1;
    app.apply_ticker(
        0,
        Ticker {
            price: 126.0,
            updated: 1,
            ..Default::default()
        },
    );
    assert!(app.alerts[0].triggered, "1m RSI is above 70");
    assert!(app.alerts[0].describe(2).contains("RSI(1m)"));
}

#[test]
fn price_alert_created_without_a_quote_picks_direction_from_the_first_price() {
    let mut app = App::new();
    // While no price is known yet, the alert is created with a target below the market
    assert!(app.add_alert_kind("BTCUSDT", AlertKind::Price, 50_000.0));
    app.apply_ticker(
        0,
        Ticker {
            price: 61_000.0,
            updated: 1,
            ..Default::default()
        },
    );
    // The direction is picked from the first price; the alert does not trigger right away
    assert!(
        !app.alerts[0].triggered,
        "must not trigger on the first price"
    );
    assert!(
        !app.alerts[0].above,
        "below the target price: a 'fell below' alert"
    );
    app.apply_ticker(
        0,
        Ticker {
            price: 49_500.0,
            updated: 2,
            ..Default::default()
        },
    );
    assert!(
        app.alerts[0].triggered,
        "triggers once it drops below the target"
    );
}

#[test]
fn repeating_price_alert_fires_again_after_leaving_its_level() {
    let mut app = App::new();
    app.tickers[0] = Ticker {
        price: 100.0,
        updated: 1,
        ..Default::default()
    };
    let tick = |app: &mut App, px: f64, at: i64| {
        app.apply_ticker(
            0,
            Ticker {
                price: px,
                updated: at,
                ..Default::default()
            },
        );
    };
    let options = AlertOptions {
        repeat: true,
        lifetime_ms: None,
    };
    assert!(app.add_alert_with("BTCUSDT", AlertKind::Price, 110.0, options));
    assert!(
        app.alerts_for("BTCUSDT")[0]
            .1
            .describe(1)
            .ends_with("(repeat)"),
        "the list shows that the alert repeats"
    );
    tick(&mut app, 111.0, 2);
    assert!(app.alerts[0].triggered);
    assert_eq!(app.pending_alerts.len(), 1);
    // Still above the level: no second message for the same visit
    tick(&mut app, 112.0, 3);
    assert_eq!(app.pending_alerts.len(), 1);
    // Back below the level: armed again, waiting for the next rise
    tick(&mut app, 109.0, 4);
    assert!(!app.alerts[0].triggered);
    assert!(app.alerts[0].above);
    assert_eq!(app.pending_alerts.len(), 1);
    tick(&mut app, 111.0, 5);
    assert!(app.alerts[0].triggered);
    assert_eq!(app.pending_alerts.len(), 2);

    // Without the option the alert stays triggered
    app.alerts.clear();
    app.pending_alerts.clear();
    assert!(app.add_alert_with("BTCUSDT", AlertKind::Price, 110.0, AlertOptions::default()));
    tick(&mut app, 111.0, 6);
    tick(&mut app, 109.0, 7);
    tick(&mut app, 111.0, 8);
    assert_eq!(app.pending_alerts.len(), 1);
    assert!(app.alerts[0].triggered);
}

#[test]
fn repeating_rsi_alert_rearms_when_the_indicator_leaves_its_level() {
    let mut app = App::new();
    app.tickers[0] = Ticker {
        price: 100.0,
        updated: 1,
        ..Default::default()
    };
    let rising: Vec<_> = (0..25)
        .map(|i| candle(i * 60_000, 100.0 + i as f64))
        .collect();
    let falling: Vec<_> = (0..25)
        .map(|i| candle(i * 60_000, 200.0 - i as f64))
        .collect();
    let tick = |app: &mut App, at: i64| {
        app.apply_ticker(
            0,
            Ticker {
                price: 150.0,
                updated: at,
                ..Default::default()
            },
        );
    };
    let options = AlertOptions {
        repeat: true,
        lifetime_ms: None,
    };
    app.series_mut(0, TF_1M).candles = rising.clone();
    assert!(app.add_alert_with("BTCUSDT", AlertKind::RsiAbove, 70.0, options));
    tick(&mut app, 2);
    assert!(
        app.alerts[0].triggered,
        "the RSI is above 70 when the alert is made"
    );
    // The RSI falls below the level and comes back: the alert reports it again
    app.series_mut(0, TF_1M).candles = falling;
    tick(&mut app, 3);
    assert!(!app.alerts[0].triggered, "rearmed below the level");
    assert_eq!(app.pending_alerts.len(), 1);
    app.series_mut(0, TF_1M).candles = rising;
    tick(&mut app, 4);
    assert!(app.alerts[0].triggered);
    assert_eq!(app.pending_alerts.len(), 2);
}

/// Candles one minute apart that close at the given prices; each opens where the one before
/// closed, with the volume `vol`.
fn candles_of(closes: &[f64], vol: f64) -> Vec<Candle> {
    closes
        .iter()
        .enumerate()
        .map(|(i, &c)| {
            let open = if i == 0 { c } else { closes[i - 1] };
            Candle {
                open_time: i as i64 * 60_000,
                open,
                high: open.max(c),
                low: open.min(c),
                close: c,
                volume: vol,
                ..Default::default()
            }
        })
        .collect()
}

/// A price path that swings down and up four times: indicators change direction in every leg.
fn zigzag() -> Vec<f64> {
    let mut closes = vec![100.0; 20];
    for phase in 0..4 {
        let (from, to) = if phase % 2 == 0 {
            (100.0, 90.0)
        } else {
            (90.0, 120.0)
        };
        closes.extend((1..=15).map(|i| from + (to - from) * f64::from(i) / 15.0));
    }
    closes
}

/// Where the EMA crosses lie on a price path: the candle index and whether the fast one went up.
fn ema_crosses(closes: &[f64], fast: usize, slow: usize) -> Vec<(usize, bool)> {
    let (f, s) = (
        tui_btc::indicators::ema(closes, fast),
        tui_btc::indicators::ema(closes, slow),
    );
    (1..closes.len())
        .filter_map(|i| match (f[i - 1]?, s[i - 1]?, f[i]?, s[i]?) {
            (f0, s0, f1, s1) if f0 <= s0 && f1 > s1 => Some((i, true)),
            (f0, s0, f1, s1) if f0 >= s0 && f1 < s1 => Some((i, false)),
            _ => None,
        })
        .collect()
}

/// An app with the price path up to the candle `upto` (the newest one still forming), and a
/// repeating alert of the given kind on the closed candles of the chart timeframe.
fn app_before_event(kind: AlertKind, upto: usize, vol: f64) -> App {
    let mut app = App::new();
    app.indicators.ema = [2, 5, 55];
    app.indicators.supertrend_period = 3;
    app.indicators.supertrend_mult = 1.0;
    app.tickers[0] = Ticker {
        price: 100.0,
        updated: 1,
        ..Default::default()
    };
    show_candles(&mut app, upto, vol);
    assert!(app.add_alert_with(
        "BTCUSDT",
        kind,
        0.0,
        AlertOptions {
            repeat: true,
            lifetime_ms: None,
        }
    ));
    app
}

fn show_candles(app: &mut App, upto: usize, vol: f64) {
    app.series_mut(0, TF_1M).candles = candles_of(&zigzag()[..upto], vol);
}

fn tick(app: &mut App, at: i64) {
    app.apply_ticker(
        0,
        Ticker {
            price: 100.0,
            updated: at,
            ..Default::default()
        },
    );
}

#[test]
fn ema_cross_alert_reports_only_the_crosses_after_it_was_made() {
    // Candle indexes of the crosses, each read on the closed candles
    let events = ema_crosses(&zigzag(), 2, 5);
    assert!(events.len() >= 3, "{events:?}");
    let (first, _) = events[0];
    // The first cross is the newest closed candle when the alert is made: it does not count
    let mut app = app_before_event(AlertKind::EmaCross, first + 2, 1.0);
    assert_eq!(app.alerts[0].last_event, Some(first as i64 * 60_000));
    assert_eq!(app.alerts[0].describe(1), "EMA(1m) cross (repeat)");
    tick(&mut app, 2);
    assert!(!app.alerts[0].triggered);
    assert_eq!(app.pending_alerts.len(), 0);
    // The candles up to the second cross, again with a forming one after it
    let (second, second_up) = events[1];
    show_candles(&mut app, second + 2, 1.0);
    tick(&mut app, 3);
    assert!(app.alerts[0].triggered);
    let way = |up: bool| if up { "up" } else { "down" };
    assert_eq!(
        app.pending_alerts[0].summary,
        format!("EMA(1m) crossed {}", way(second_up))
    );
    assert_eq!(app.alerts[0].last_event, Some(second as i64 * 60_000));
    // The same candles again: one message per cross
    tick(&mut app, 4);
    assert_eq!(app.pending_alerts.len(), 1);
    // The alert repeats: the third cross is reported too
    let (third, third_up) = events[2];
    show_candles(&mut app, third + 2, 1.0);
    tick(&mut app, 5);
    assert_eq!(app.pending_alerts.len(), 2);
    assert_eq!(
        app.pending_alerts[1].summary,
        format!("EMA(1m) crossed {}", way(third_up))
    );
}

#[test]
fn supertrend_alert_reports_the_flips_after_it_was_made() {
    let candles = candles_of(&zigzag(), 1.0);
    let st = tui_btc::indicators::supertrend(&candles, 3, 1.0);
    let flips: Vec<(usize, bool)> = (1..candles.len())
        .filter_map(|i| {
            let (before, now) = (st[i - 1]?, st[i]?);
            (before.bullish != now.bullish).then_some((i, now.bullish))
        })
        .collect();
    assert!(flips.len() >= 3, "{flips:?}");
    let (first, _) = flips[0];
    let mut app = app_before_event(AlertKind::StFlip, first + 2, 1.0);
    assert_eq!(app.alerts[0].describe(1), "Supertrend(1m) flip (repeat)");
    tick(&mut app, 2);
    assert!(!app.alerts[0].triggered);
    let (second, bullish) = flips[1];
    show_candles(&mut app, second + 2, 1.0);
    tick(&mut app, 3);
    assert!(app.alerts[0].triggered);
    assert_eq!(
        app.pending_alerts[0].summary,
        format!(
            "Supertrend(1m) turned {}",
            if bullish { "up" } else { "down" }
        )
    );
    // A lifetime ends the watch: the third flip is not reported
    app.alerts[0].expires = Some(1);
    let (third, _) = flips[2];
    show_candles(&mut app, third + 2, 1.0);
    tick(&mut app, 4);
    assert_eq!(app.alerts.len(), 0, "the expired alert is dropped");
    assert_eq!(app.pending_alerts.len(), 1);
}

#[test]
fn volume_spike_alert_measures_the_newest_closed_candle() {
    let mut app = App::new();
    app.tickers[0] = Ticker {
        price: 100.0,
        updated: 1,
        ..Default::default()
    };
    // 26 candles of volume 100; the one before the forming candle has 500
    app.series_mut(0, TF_1M).candles = candles_of(&vec![100.0; 26], 100.0);
    app.series_mut(0, TF_1M).candles[24].volume = 500.0;
    assert!(app.add_alert_with("BTCUSDT", AlertKind::VolSpike, 3.0, AlertOptions::default()));
    assert_eq!(app.alerts[0].describe(1), "Vol(1m) > 3");
    tick(&mut app, 2);
    assert!(
        !app.alerts[0].triggered,
        "the spike already in the data does not count"
    );
    // A quiet candle after it: nothing
    let mut closes = vec![100.0; 27];
    app.series_mut(0, TF_1M).candles = candles_of(&closes, 100.0);
    tick(&mut app, 3);
    assert!(!app.alerts[0].triggered);
    // The next candle closes with 3.5 times the average volume
    closes.push(100.0);
    app.series_mut(0, TF_1M).candles = candles_of(&closes, 100.0);
    app.series_mut(0, TF_1M).candles[26].volume = 350.0;
    tick(&mut app, 4);
    assert!(app.alerts[0].triggered);
    assert_eq!(app.pending_alerts[0].summary, "1m volume 3.5x");
}

#[test]
fn turn_alert_follows_the_price_chart_it_was_made_on() {
    // Ten candles rising 100 at a time make ten up bricks of 100
    let rising: Vec<f64> = (1..=10).map(|i| f64::from(i) * 100.0).collect();
    let mut app = App::new();
    app.tickers[0] = Ticker {
        price: 1_000.0,
        updated: 1,
        ..Default::default()
    };
    app.series_mut(0, TF_1M).candles = candles_of(&rising, 1.0);
    // A candle chart: the alert watches Renko
    assert!(app.add_alert_with("BTCUSDT", AlertKind::Turn, 0.0, AlertOptions::default()));
    assert_eq!(app.alerts[0].chart, Some(ChartMode::Renko));
    assert_eq!(app.alerts[0].describe(1), "Renko turned");
    assert!(app.set_unit_size(PriceChart::Renko, "100").is_ok());
    assert_eq!(app.view.chart_mode, ChartMode::Renko);
    // The newest brick is already up when the alert is made; the unit it is dated by is skipped
    let last = app.alerts[0].last_event;
    tick(&mut app, 2);
    assert!(!app.alerts[0].triggered);
    // A fall of four bricks
    let mut closes = rising.clone();
    closes.extend([900.0, 800.0, 700.0, 600.0]);
    app.series_mut(0, TF_1M).candles = candles_of(&closes, 1.0);
    tick(&mut app, 3);
    assert!(app.alerts[0].triggered);
    assert_ne!(app.alerts[0].last_event, last);
    assert_eq!(app.pending_alerts[0].summary, "Renko turned down");

    // On a Kagi chart the alert watches Kagi
    app.alerts.clear();
    app.pending_alerts.clear();
    app.set_chart_mode(ChartMode::Kagi);
    assert!(app.add_alert_with("BTCUSDT", AlertKind::Turn, 0.0, AlertOptions::default()));
    assert_eq!(app.alerts[0].chart, Some(ChartMode::Kagi));
    assert!(app.alerts[0].describe(1).starts_with("Kagi"));
}

#[test]
fn an_alert_with_a_lifetime_is_dropped_when_it_is_over() {
    let mut app = App::new();
    app.tickers[0] = Ticker {
        price: 100.0,
        updated: 1,
        ..Default::default()
    };
    let before = now_ms();
    assert!(app.add_alert_with(
        "BTCUSDT",
        AlertKind::Turn,
        0.0,
        AlertOptions {
            repeat: false,
            lifetime_ms: Some(3_600_000),
        }
    ));
    let expires = app.alerts[0].expires.unwrap();
    assert!(expires >= before + 3_600_000 && expires <= now_ms() + 3_600_000);
    app.alerts[0].expires = Some(1);
    tick(&mut app, 2);
    assert_eq!(app.alerts.len(), 0);
}

#[test]
fn alert_records_of_older_versions_still_load() {
    let a: Alert = toml::from_str(
        r#"
symbol = "BTCUSDT"
kind = "rsiabove"
price = 70.0
"#,
    )
    .unwrap();
    assert_eq!(a.kind, AlertKind::RsiAbove);
    assert!(!a.repeat && a.expires.is_none() && a.last_event.is_none() && a.chart.is_none());
    let a: Alert = toml::from_str(
        r#"
symbol = "BTCUSDT"
price = 65000.0
"#,
    )
    .unwrap();
    assert_eq!(
        a.kind,
        AlertKind::Price,
        "the kind is missing in the oldest records"
    );
    assert!(!a.triggered && !a.needs_direction);
}

#[test]
fn weekly_countdown_aligns_to_monday_utc() {
    const DAY: i64 = 86_400_000;
    const WEEK: i64 = 7 * DAY;
    // The Unix epoch falls on a Thursday (the first Monday is January 5, 1970); the weekly candle
    // opens on Monday 00:00 UTC
    assert_eq!(candle_countdown(0, WEEK), 4 * DAY);
    assert_eq!(
        candle_countdown(4 * DAY, WEEK),
        WEEK,
        "Monday 00:00: new candle"
    );
    assert_eq!(candle_countdown(5 * DAY, WEEK), 6 * DAY);
    // The other timeframes stay aligned to UTC midnight
    assert_eq!(candle_countdown(3 * DAY + 90_000, DAY), DAY - 90_000);
    assert_eq!(candle_countdown(299_000, 300_000), 1_000);
    assert_eq!(candle_countdown(5, 0), 0);
    // The weekly span is written in days; it used to saturate at 99:59:59
    assert_eq!(fmt_countdown(2 * DAY + 7_200_000, WEEK), "2d 02:00");
    assert_eq!(fmt_countdown(3_600_000, DAY), "1:00:00");
    assert_eq!(fmt_countdown(299_000, 300_000), "04:59");
}

#[test]
fn moving_average_ignores_indices_beyond_the_series() {
    let cs = vec![candle(0, 10.0), candle(1, 20.0)];
    assert_eq!(sma_at(&cs, 2, 1), Some(15.0));
    assert_eq!(sma_at(&cs, 2, 2), None, "end of the series");
    assert_eq!(sma_at(&cs, 2, usize::MAX), None, "index out of range");
    assert_eq!(sma_at(&cs, 3, 1), None, "not enough history");
}

// ---- Zooming: candle width ladder and cursor anchor ---------------------------------------------

/// The selected series with `n` candles; each candle's time and price are read from its index
fn app_with_candles(n: usize) -> App {
    let mut app = App::new();
    app.series_mut(app.symbol, app.timeframe).candles = (0..n)
        .map(|i| candle(i as i64 * 60_000, 100.0 + i as f64))
        .collect();
    app
}

/// Series index of the candle in column `q` (distance from the right edge) within a plot area of
/// `plot_w` columns
fn candle_at_from_right(app: &App, plot_w: u16, q: u16) -> Option<usize> {
    let g = tui_btc::chart::geom(
        ratatui::layout::Rect::new(0, 0, plot_w + tui_btc::chart::AXIS_W, 30),
        app.total(),
        &app.view,
    )?;
    g.candle_at(g.right() - 1 - q).map(|i| g.start + i)
}

#[test]
fn zoom_is_a_full_ladder_without_dead_zones() {
    let mut app = app_with_candles(2000);
    // At the widest view the chart area is completely full; each step widens a candle by one column
    while app.view.pitch > MIN_PITCH {
        app.zoom(1, 120);
    }
    let mut pitches = vec![app.view.pitch];
    for _ in 0..MAX_PITCH * 2 {
        app.zoom(-1, 120);
        if *pitches.last().expect("list is non-empty") != app.view.pitch {
            pitches.push(app.view.pitch);
        }
    }
    let expected: Vec<usize> = (MIN_PITCH..=MAX_PITCH).collect();
    assert_eq!(pitches, expected, "every step is one full column");
    // Nothing changes past the boundary
    let at_max = app.view.pitch;
    app.zoom(-1, 120);
    assert_eq!(app.view.pitch, at_max);
    assert_eq!(app.view.visible, candles_that_fit(120, at_max));

    // The window always fills the plot area: no blank columns remain while candles are plentiful
    for pitch in MIN_PITCH..=MAX_PITCH {
        app.view.pitch = pitch;
        app.view.offset = 0;
        let area = ratatui::layout::Rect::new(0, 0, 131, 30);
        let g = tui_btc::chart::geom(area, app.total(), &app.view).expect("geometry");
        assert_eq!(g.pitch, pitch);
        assert_eq!(g.n, candles_that_fit(120, pitch));
        assert_eq!(
            g.start + g.n,
            app.total(),
            "the last candle is at the right edge"
        );
        // The window fills up to the left edge; at most the width gain per step stays blank
        let blank = g.x_of(0) - g.plot.x;
        assert!(
            blank < pitch as u16,
            "pitch {pitch}: {blank} blank columns on the left"
        );
    }
}

#[test]
fn zoom_keeps_the_candle_under_the_cursor_in_place() {
    let mut app = app_with_candles(300);
    let plot_w = 120u16;
    app.sync_visible(plot_w);
    // For every starting width and a cursor position above one of the drawn candles:
    // the candle under the cursor stays put both when zooming in and when zooming out
    for start_pitch in MIN_PITCH..=MAX_PITCH {
        app.view.pitch = start_pitch;
        app.set_offset(40);
        app.sync_visible(plot_w);
        // When the width is not a multiple of the candle width a few columns stay blank on the
        // left; the cursor is tested only on the columns drawn at both widths
        let drawn_now = (candles_that_fit(plot_w, start_pitch) * start_pitch) as u16;
        let drawn_after = (candles_that_fit(plot_w, start_pitch + 1) * (start_pitch + 1)) as u16;
        let limit = drawn_now.min(drawn_after);
        for q in [0u16, 1, 7, 31, 60, limit - 1, limit / 2, limit - 2] {
            if q >= limit {
                continue;
            }
            app.view.pitch = start_pitch;
            app.set_offset(40);
            app.sync_visible(plot_w);
            let before = candle_at_from_right(&app, plot_w, q).expect("a candle under the cursor");
            app.zoom_at(-1, Some(q), plot_w);
            assert_eq!(
                candle_at_from_right(&app, plot_w, q),
                Some(before),
                "pitch {start_pitch}, column {q}: zoom in"
            );
            app.zoom_at(1, Some(q), plot_w);
            assert_eq!(
                candle_at_from_right(&app, plot_w, q),
                Some(before),
                "pitch {start_pitch}, column {q}: back"
            );
        }
    }
}

#[test]
fn with_room_for_the_cloud_ahead_the_live_edge_stays_put() {
    let mut app = app_with_candles(300);
    app.view.show_ichimoku = true;
    let plot_w = 120u16;
    app.sync_visible(plot_w);
    let area = ratatui::layout::Rect::new(0, 0, plot_w + tui_btc::chart::AXIS_W, 30);
    let geometry =
        |app: &App| tui_btc::chart::geom(area, app.total(), &app.view).expect("geometry");
    for pitch in MIN_PITCH..=MAX_PITCH {
        app.view.pitch = pitch;
        app.set_offset(0);
        let room = geometry(&app).future;
        assert!(room > 0, "room for the cloud at pitch {pitch}");
        assert!(
            usize::from(room) <= usize::from(geometry(&app).plot.width) / 4,
            "never more than a quarter of the plot"
        );
        // A zoom step with the cloud on never scrolls past the end. Over the room, the newest
        // candle is the anchor and stays at the edge of the room; over a candle, the window may
        // move back into history and then the candle under the cursor stays where it is
        for q in [0, room - 1, room, room + 5, plot_w / 2, plot_w - 2] {
            app.view.pitch = pitch;
            app.set_offset(0);
            let before = candle_at_from_right(&app, plot_w, q);
            app.zoom_at(-1, Some(q), plot_w);
            let g = geometry(&app);
            assert!(
                g.start + g.n <= app.total(),
                "pitch {pitch}, column {q}: never past the end"
            );
            if app.view.offset == 0 {
                assert_eq!(
                    g.start + g.n,
                    app.total(),
                    "pitch {pitch}, column {q}: still live"
                );
                assert!(
                    g.body_cols(g.n - 1).1 < g.edge(),
                    "the last candle keeps its room"
                );
                assert_eq!(g.candle_at(g.edge() - 1), Some(g.n - 1));
                assert!(
                    g.candle_at(g.right() - 1).is_none(),
                    "no candle in the room"
                );
            } else {
                assert_eq!(g.future, 0, "the room is closed once the window moved");
                assert_eq!(
                    candle_at_from_right(&app, plot_w, q),
                    before,
                    "pitch {pitch}, column {q}: the candle under the cursor stays"
                );
            }
        }
    }

    // Scrolled back the room is gone and zooming keeps the candle under the cursor in place
    for start_pitch in MIN_PITCH..=MAX_PITCH {
        app.view.pitch = start_pitch;
        app.set_offset(40);
        assert_eq!(geometry(&app).future, 0);
        for q in [0u16, 7, 31, 60] {
            app.view.pitch = start_pitch;
            app.set_offset(40);
            let before = candle_at_from_right(&app, plot_w, q).expect("a candle under the cursor");
            app.zoom_at(-1, Some(q), plot_w);
            assert_eq!(
                candle_at_from_right(&app, plot_w, q),
                Some(before),
                "pitch {start_pitch}, column {q}: zoom in"
            );
            app.zoom_at(1, Some(q), plot_w);
            assert_eq!(
                candle_at_from_right(&app, plot_w, q),
                Some(before),
                "pitch {start_pitch}, column {q}: back"
            );
        }
    }

    // Stepping back from the live end closes the room: the plot is full of candles again
    app.view.pitch = 3;
    app.set_offset(0);
    let (start, n) = (geometry(&app).start, geometry(&app).n);
    app.pan(-1);
    let g = geometry(&app);
    assert_eq!(g.future, 0);
    assert_eq!(g.n, candles_that_fit(plot_w, 3));
    assert_eq!(g.start + g.n, app.total() - 1);
    assert!(g.start < start && g.n > n, "{n} candles from {start}");
}

#[test]
fn zoom_at_the_live_edge_never_scrolls_past_the_last_candle() {
    let mut app = app_with_candles(300);
    let plot_w = 120u16;
    app.view.pitch = 3;
    app.sync_visible(plot_w);
    // Wheel over the last candle: the last candle stays at the right edge, the live edge is not
    // abandoned
    app.zoom_at(-1, Some(0), plot_w);
    assert_eq!(app.view.offset, 0);
    assert_eq!(app.view.pitch, 4);
    // In the middle: zooming in pulls the window in from the live edge (so the cursor's candle
    // stays in place)
    app.zoom_at(-1, Some(60), plot_w);
    assert_eq!(candle_at_from_right(&app, plot_w, 60), Some(299 - 15));
    // Zooming out opens the window to both sides; with no candles on the right it holds on to the
    // live edge
    app.zoom_at(1, Some(60), plot_w);
    assert_eq!(app.view.offset, 0);
    assert_eq!(app.view.pitch, 4);
    // In the past, zooming out over the right-edge candle keeps that candle in place
    app.set_offset(30);
    app.zoom_at(1, Some(0), plot_w);
    assert_eq!(app.view.offset, 30);
    assert_eq!(app.view.pitch, 3);
}

#[test]
fn keyboard_zoom_holds_the_last_candle_when_live_and_the_center_in_history() {
    let mut app = app_with_candles(300);
    let plot_w = 120u16;
    app.view.pitch = 3;
    app.sync_visible(plot_w);
    // `+` at the live edge: the last candle is at the right edge
    app.zoom(-1, plot_w);
    assert_eq!(app.view.offset, 0);
    assert_eq!(app.view.pitch, 4);

    // `+`/`-` in the past: the candle in the middle of the window stays in place
    app.set_offset(60);
    let center = plot_w / 2;
    let before = candle_at_from_right(&app, plot_w, center);
    app.zoom(-1, plot_w);
    assert_eq!(candle_at_from_right(&app, plot_w, center), before);
    app.zoom(1, plot_w);
    assert_eq!(candle_at_from_right(&app, plot_w, center), before);
    assert!(app.view.offset > 0, "the history view is kept");
}

#[test]
fn visible_count_follows_the_plot_width_and_navigation_uses_it() {
    let mut app = app_with_candles(500);
    app.view.pitch = 5;
    // When the terminal grows or shrinks the candle width stays fixed and the number of candles
    // that fit changes
    app.sync_visible(100);
    assert_eq!(app.view.visible, 20);
    app.sync_visible(200);
    assert_eq!(app.view.visible, 40);
    assert_eq!(app.view.pitch, 5);

    // Go-to-oldest and a half-window step back use this number
    app.to_oldest();
    let g = tui_btc::chart::geom(
        ratatui::layout::Rect::new(0, 0, 211, 30),
        app.total(),
        &app.view,
    )
    .expect("geometry");
    assert_eq!(g.start, 0);
    assert_eq!(g.n, 40);
    app.to_live();
    app.toggle_follow();
    assert_eq!(app.view.offset, 20);
    app.toggle_follow();
    assert_eq!(app.view.offset, 0);
}

// ---- Price scale --------------------------------------------------------------------------------

/// Window geometry of the selected series (price range auto-fit)
fn geom_with_range(app: &App, plot_w: u16) -> (tui_btc::chart::ChartGeom, (f64, f64)) {
    let area = ratatui::layout::Rect::new(0, 0, plot_w + tui_btc::chart::AXIS_W, 30);
    let g = tui_btc::chart::geom(area, app.total(), &app.view).expect("geometry");
    let auto = tui_btc::chart::price_range(&app.cur().candles, g.start, g.n);
    (
        tui_btc::chart::ChartGeom {
            lo: auto.0,
            hi: auto.1,
            ..g
        },
        auto,
    )
}

#[test]
fn price_zoom_holds_the_anchor_and_returns_to_auto_when_zoomed_out() {
    let mut app = app_with_candles(400);
    let (g, auto) = geom_with_range(&app, 120);
    assert_eq!(app.price_scale(g.start, g.n), None, "auto at the start");
    // Zooming out while auto changes nothing: all candles are already visible
    app.zoom_price(1, None, g.start, g.n);
    assert!(app.view.price_view.is_none());

    // Zooming in keeps the price in the upper quarter fixed; the anchor splits the range in the
    // same proportion
    let anchor = auto.0 + (auto.1 - auto.0) * 0.75;
    let rel = |r: (f64, f64)| (anchor - r.0) / (r.1 - r.0);
    app.zoom_price(-1, Some(anchor), g.start, g.n);
    let zoomed = app.view.price_window(auto);
    assert!((rel(zoomed) - rel(auto)).abs() < 1e-9);
    assert!(
        ((app.price_scale(g.start, g.n).expect("manual scale") - PRICE_ZOOM_STEP).abs()) < 1e-9
    );

    // Zooming out the same step re-encompasses the auto fit: the scale returns to auto
    app.zoom_price(1, Some(anchor), g.start, g.n);
    assert_eq!(app.view.price_window(auto), auto);
    assert!(app.view.price_view.is_none());
}

#[test]
fn price_pan_shifts_the_scale_and_navigation_resets_it() {
    let mut app = app_with_candles(400);
    let (g, auto) = geom_with_range(&app, 120);
    // Panning up: the height stays the same, the range shifts up by a quarter; the scale is set
    // manually
    app.pan_price(0.25, g.start, g.n);
    let (lo, hi) = app.view.price_window(auto);
    assert!(((hi - auto.1) - 0.25 * (auto.1 - auto.0)).abs() < 1e-9);
    assert!(((hi - lo) - (auto.1 - auto.0)).abs() < 1e-9);
    // A meaningless pan is ignored
    let before = app.view.price_window(auto);
    app.pan_price(f64::NAN, g.start, g.n);
    assert_eq!(app.view.price_window(auto), before);

    app.fit_price();
    assert!(app.view.price_view.is_none());

    // The manual scale resets when the symbol or the timeframe changes
    app.zoom_price(-1, None, g.start, g.n);
    assert!(app.view.price_view.is_some());
    app.set_timeframe(app.timeframe + 1);
    assert!(app.view.price_view.is_none());
    app.zoom_price(-1, None, g.start, g.n);
    assert!(app.view.price_view.is_some());
    app.set_symbol(app.symbol + 1);
    assert!(app.view.price_view.is_none());
}

#[test]
fn price_zoom_stops_before_the_range_collapses() {
    for log_scale in [false, true] {
        let mut app = app_with_candles(400);
        app.view.log_scale = log_scale;
        let (g, _) = geom_with_range(&app, 120);
        for _ in 0..80 {
            app.zoom_price(-1, None, g.start, g.n);
        }
        let scale = app.price_scale(g.start, g.n).expect("manual scale");
        // At most 1/256 of the auto height is reached; the range stays valid
        assert!(
            scale <= 256.0 && scale > 200.0,
            "log {log_scale}: scale {scale}"
        );
        let auto = tui_btc::chart::price_range(&app.cur().candles, g.start, g.n);
        let (lo, hi) = app.view.price_window(auto);
        assert!(lo < hi);
    }
}

#[test]
fn scale_price_range_is_logarithmic_on_log_axis() {
    let r = (100.0, 400.0);
    let lin = scale_price_range(r, 200.0, 0.5, false);
    assert!((lin.0 - 150.0).abs() < 1e-9 && (lin.1 - 300.0).abs() < 1e-9);
    // On the log axis with anchor 200 the range 100..400 is symmetric (2x): half is 141.4..282.8
    let log = scale_price_range(r, 200.0, 0.5, true);
    assert!((log.0 - 141.421_356).abs() < 1e-6, "{}", log.0);
    assert!((log.1 - 282.842_712).abs() < 1e-6, "{}", log.1);
    // A non-positive range or anchor falls back to linear
    let fallback = scale_price_range((-10.0, 400.0), 200.0, 0.5, true);
    assert_eq!(fallback, (95.0, 300.0));
}

// ---- Date range ---------------------------------------------------------------------------------

const MINUTE: i64 = 60_000;
const HOUR: i64 = 3_600_000;
const DAY: i64 = 86_400_000;
const T0: i64 = 1_700_000_000_000;

#[test]
fn datetime_text_parses_in_local_time() {
    let full = parse_datetime("2024-03-10 14:30").expect("date and time");
    assert!(!full.date_only);
    assert_eq!(
        parse_datetime("10.03.2024 14:30"),
        Some(full),
        "day.month.year"
    );
    assert_eq!(
        parse_datetime("2024/03/10 14:30"),
        Some(full),
        "slash separator"
    );
    let day = parse_datetime("2024-03-10").expect("date only");
    assert!(day.date_only);
    assert_eq!(
        day.ms,
        parse_datetime("2024-03-10 00:00").expect("midnight").ms
    );
    // The typed text parses back
    assert_eq!(
        parse_datetime(&fmt_datetime(full.ms)).map(|d| d.ms),
        Some(full.ms)
    );
    assert_eq!(fmt_datetime(full.ms), "2024-03-10 14:30");

    assert!(parse_datetime("2024-02-30").is_none(), "no such day");
    assert!(parse_datetime("2024-13-01").is_none(), "no such month");
    assert!(parse_datetime("2024-03-10 25:00").is_none(), "no such hour");
    assert!(parse_datetime("").is_none());
    assert!(parse_datetime("10-03-24").is_none(), "two-digit year");
    assert!(
        parse_datetime("2024-03-10 14:30 extra").is_none(),
        "an extra word"
    );
}

#[test]
fn span_text_uses_at_most_two_units() {
    assert_eq!(fmt_span(DAY), "1 day");
    assert_eq!(fmt_span(DAY + 3 * HOUR), "1 day 3 hours");
    assert_eq!(fmt_span(7 * DAY), "7 days");
    assert_eq!(fmt_span(65 * DAY), "2 months 5 days");
    assert_eq!(fmt_span(90 * MINUTE), "1 hour 30 minutes");
    assert_eq!(fmt_span(45 * MINUTE), "45 minutes");
    assert_eq!(fmt_span(0), "0 seconds");
}

#[test]
fn range_plan_keeps_the_timeframe_when_it_fits() {
    let plan = plan_range(T0, T0 + 7 * DAY, 3).expect("plan");
    assert_eq!((plan.tf, plan.switched, plan.candles), (3, false, 169));

    // 10 days do not fit in 1m (14,401 candles): the thinnest timeframe that fits the range
    // (5m, 2,881 candles) is chosen; 1h also fits but is coarser, so it is not chosen
    let plan = plan_range(T0, T0 + 10 * DAY, TF_1M).expect("plan");
    assert_eq!(TIMEFRAMES[plan.tf].label, "5m");
    assert!(plan.switched);
    assert_eq!(plan.candles, 2_881);

    // A nearly empty range (less than one candle in 1d) falls to the thinnest timeframe
    let plan = plan_range(T0, T0 + 3 * HOUR, 1).expect("plan");
    assert_eq!((plan.tf, plan.candles), (TF_1M, 181));
    assert!(plan.switched);

    // The 1s timeframe cannot be used for the past
    let plan = plan_range(T0, T0 + HOUR, TF_1S).expect("plan");
    assert_ne!(plan.tf, TF_1S);
    assert!(plan.switched);

    assert!(plan_range(T0, T0, TF_1M).is_none(), "empty range");
    assert!(plan_range(T0 + 1, T0, TF_1M).is_none(), "reversed range");
    assert!(
        plan_range(T0, T0 + 60 * 366 * DAY, TF_1M).is_none(),
        "60 years fit no timeframe"
    );
    // 50 years fit in the weekly candles
    assert_eq!(
        plan_range(T0, T0 + 50 * 365 * DAY, TF_1M).map(|p| TIMEFRAMES[p.tf].label),
        Some("1w")
    );
}

#[test]
fn range_navigation_holds_live_updates_and_live_returns() {
    let mut app = app_with_candles(300);
    app.set_timeframe(3);
    app.series_mut(app.symbol, app.timeframe).candles = (0..300)
        .map(|i| candle(i * 60_000, 100.0 + i as f64))
        .collect();
    let plan = app.go_to_range(T0, T0 + 7 * DAY).expect("plan");
    assert_eq!(
        plan.tf, app.timeframe,
        "7 days fit in 1h; the timeframe is kept"
    );
    assert!(app.in_range());
    assert!(app.view.fit_pending);
    assert_eq!(app.view.offset, 0);
    {
        let s = app.cur();
        assert_eq!(s.range, Some((T0, T0 + 7 * DAY)));
        assert!(!s.loaded, "bug: the range waits for the load");
    }

    // Even when the range series is loaded, live price and klines are not written to it
    app.series_mut(app.symbol, app.timeframe).loaded = true;
    let before = app.cur().candles.clone();
    app.feed_price(app.symbol, 123.0);
    app.apply_kline(app.symbol, app.timeframe, before[0]);
    assert_eq!(app.cur().candles.len(), before.len());
    assert_eq!(app.cur().candles.last(), before.last());

    // Reload (r) returns to live data: the range closes, the series is fetched again
    app.reload();
    assert!(!app.in_range());
    assert!(!app.view.fit_pending);
    assert_eq!(app.cur().range, None);
    assert!(!app.cur().loaded);

    // Positive control: on a rangeless loaded series the live price updates the last candle
    app.series_mut(app.symbol, app.timeframe).loaded = true;
    let last_close = app.cur().candles.last().map(|c| c.close);
    app.feed_price(app.symbol, 123.0);
    assert_ne!(app.cur().candles.last().map(|c| c.close), last_close);

    // An empty range also returns to live data
    app.go_to_range(T0, T0 + DAY).expect("plan");
    app.toggle_follow();
    assert!(!app.in_range());
    assert_eq!(app.view.offset, 0);

    // A range that requires a timeframe change: the selected timeframe changes, the range lives
    // in the new series
    let before_tf = app.timeframe;
    let plan = app.go_to_range(T0, T0 + 400 * DAY).expect("plan");
    assert!(plan.switched);
    assert_eq!(plan.tf, app.timeframe);
    assert_ne!(app.timeframe, before_tf);
    assert!(app.in_range());
    assert_eq!(app.cur().range, Some((T0, T0 + 400 * DAY)));
}

#[test]
fn loaded_range_is_zoomed_to_fit_on_the_next_frame() {
    let mut app = app_with_candles(300);
    app.go_to_range(T0, T0 + 12 * HOUR).expect("plan");
    // Zooming is withheld until the range is loaded
    app.view.pitch = 3;
    app.sync_visible(120);
    assert_eq!(app.view.pitch, 3);
    assert!(app.view.fit_pending);

    // The 13-candle range loaded: all of it fits on screen (9-column candles)
    app.series_mut(app.symbol, app.timeframe).candles = (0..13)
        .map(|i| candle(T0 + i * HOUR, 100.0 + i as f64))
        .collect();
    app.series_mut(app.symbol, app.timeframe).loaded = true;
    app.sync_visible(120);
    assert_eq!(app.view.pitch, 9);
    assert_eq!(app.view.visible, 13);
    assert!(!app.view.fit_pending);
    let g = tui_btc::chart::geom(
        ratatui::layout::Rect::new(0, 0, 131, 30),
        app.total(),
        &app.view,
    )
    .expect("geometry");
    assert_eq!((g.start, g.n), (0, 13));

    // A long range falls to the widest candles; if it still does not fit, it is shown from the end
    app.go_to_range(T0, T0 + 7 * DAY).expect("plan");
    app.series_mut(app.symbol, app.timeframe).candles = (0..169)
        .map(|i| candle(T0 + i * HOUR, 100.0 + i as f64))
        .collect();
    app.series_mut(app.symbol, app.timeframe).loaded = true;
    app.sync_visible(120);
    assert_eq!(app.view.pitch, MIN_PITCH);
    let g = tui_btc::chart::geom(
        ratatui::layout::Rect::new(0, 0, 131, 30),
        app.total(),
        &app.view,
    )
    .expect("geometry");
    assert_eq!((g.start, g.n), (49, 120));
}

#[test]
fn invalid_prices_never_reach_a_candle_or_the_ticker() {
    // Defense: prices that get past the parser (zero, negative, NaN) do not corrupt the candle and
    // the price summary
    let mut app = app_with_candles(20);
    app.series_mut(app.symbol, app.timeframe).loaded = true;
    app.tickers[0].price = 119.0;
    app.tickers[0].open = 100.0;
    app.tickers[0].high = 120.0;
    app.tickers[0].low = 99.0;
    // `updated > 0`: the price summary counts as ready and trade ticks update it
    app.tickers[0].updated = 1;
    let before = app.cur().candles.clone();

    for bad in [0.0, -5.0, f64::NAN, f64::INFINITY] {
        app.push_trade(
            0,
            tui_btc::binance::Trade {
                id: 999,
                price: bad,
                qty: 1.0,
                quote_qty: bad,
                ts: now_ms(),
                sell: false,
            },
        );
        app.feed_price(0, bad);
        assert_eq!(
            app.cur().candles,
            before,
            "price {bad}: the candle does not change"
        );
        assert_eq!(app.tickers[0].price, 119.0, "price {bad}");
        assert_eq!(app.tickers[0].low, 99.0, "price {bad}");
        assert!(
            app.tape[0].is_empty(),
            "price {bad}: does not enter the tape"
        );
    }

    // A valid tick applies like before: it opens a new candle and writes the price
    app.push_trade(
        0,
        tui_btc::binance::Trade {
            id: 1_000,
            price: 121.0,
            qty: 2.0,
            quote_qty: 242.0,
            ts: now_ms(),
            sell: false,
        },
    );
    assert_eq!(app.cur().candles.len(), before.len() + 1);
    assert_eq!(app.cur().candles.last().unwrap().close, 121.0);
    assert_eq!(app.tickers[0].price, 121.0);
    assert_eq!(app.tickers[0].high, 121.0);
    assert_eq!(app.tape[0].len(), 1);
}

#[test]
fn rest_prices_feed_candles_only_when_the_trade_stream_is_stale() {
    // The REST 24h summary can lag the last trade in the stream by seconds; writing its price into
    // candles while a fresh trade exists pulled the last candle backward (small ghost pins).
    let mut app = app_with_candles(20);
    app.series_mut(app.symbol, app.timeframe).loaded = true;

    // No stream: candles advance with the REST price
    app.ws_online = false;
    assert!(app.rest_feed_needed(0, 3_000));

    // Stream online and the last trade fresh: REST does not pull the candle back
    app.ws_online = true;
    app.push_trade(
        0,
        tui_btc::binance::Trade {
            id: 1,
            price: 150.0,
            qty: 1.0,
            quote_qty: 150.0,
            ts: now_ms(),
            sell: false,
        },
    );
    assert!(
        !app.rest_feed_needed(0, 3_000),
        "REST does not feed while there is a fresh trade"
    );

    // If trades have stopped (stream stuck or the symbol quiet), REST feeds again
    if let Some(front) = app.tape[0].front_mut() {
        front.ts -= 4_000;
    }
    assert!(
        app.rest_feed_needed(0, 3_000),
        "a 4-second-old trade is stale"
    );
    assert!(
        !app.rest_feed_needed(0, 5_000),
        "the threshold follows the parameter"
    );

    // Unknown symbol (the list may have changed): fed like the old behavior
    assert!(app.rest_feed_needed(99, 3_000));
}
