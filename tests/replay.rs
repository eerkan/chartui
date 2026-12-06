//! Integration tests exercising the behavior through the public API of the `app` module: the
//! bar replay.

use chartui::app::{AlertKind, AlertOptions, App, TF_1M, Ticker, now_ms};

mod common;

use common::candle;

/// A minute series of `n` candles that ends at `end`, all rising by one.
fn app_with(n: usize, end: i64) -> App {
    let mut app = App::new();
    app.series_mut(0, TF_1M).candles = (0..n)
        .map(|k| candle(end - (n - k) as i64 * 60_000, 100.0 + k as f64))
        .collect();
    app.series_mut(0, TF_1M).loaded = true;
    app.view.visible = 40;
    app
}

#[test]
fn a_replay_shows_the_candles_up_to_its_candle() {
    let mut app = app_with(600, 1_795_466_200_000);
    app.view.offset = 30;
    // A hundred candles to live
    app.start_replay(Some(100));
    let at = app.series(0, TF_1M).map(|s| s.candles[499].open_time);
    assert_eq!(app.view.replay.map(|r| r.at), at);
    assert_eq!(app.shown().candles().len(), 500);
    assert_eq!(app.view.offset, 0, "the replay hangs at its own right edge");
    assert_eq!(app.replay_ahead(), 100);
    // The series itself keeps every candle
    assert_eq!(app.total(), 600);

    // One candle on, one back
    app.replay_step(true);
    assert_eq!(app.shown().candles().len(), 501);
    app.replay_step(false);
    assert_eq!(app.shown().candles().len(), 500);

    // Back to the first candle, and no further
    for _ in 0..700 {
        app.replay_step(false);
    }
    assert_eq!(app.shown().candles().len(), 1);
    assert!(app.view.replay.is_some());

    // On to the newest candle: the replay is over
    for _ in 0..700 {
        app.replay_step(true);
    }
    assert!(app.view.replay.is_none());
    assert_eq!(app.shown().candles().len(), 600);

    // Nothing to show: nothing starts
    let mut empty = App::new();
    empty.start_replay(Some(10));
    assert!(empty.view.replay.is_none());
    assert_eq!(
        empty.active_toast().map(|t| t.msg.clone()),
        Some("No candles to replay".to_string())
    );
}

#[test]
fn a_replay_starts_at_the_left_edge_of_the_window() {
    let mut app = app_with(600, 1_795_466_200_000);
    app.view.offset = 0;
    app.start_replay(None);
    // Forty candles fit the window: the oldest of them is the first the replay shows
    assert_eq!(app.shown().candles().len(), 561);
    app.view.offset = 30;
    app.view.price_view = Some((1.0, 2.0));
    app.start_replay(None);
    assert_eq!(app.shown().candles().len(), 531);
    assert_eq!(
        app.view.price_view, None,
        "the price fits the replayed candles"
    );
    // A count reaches back from the newest candle, whichever window was open
    app.start_replay(Some(5));
    assert_eq!(app.shown().candles().len(), 595);
    assert_eq!(app.replay_ahead(), 5);
    // A count past the first candle starts there
    app.start_replay(Some(10_000));
    assert_eq!(app.shown().candles().len(), 1);
    // Zero is nothing to replay
    app.start_replay(Some(0));
    assert!(app.view.replay.is_none());
}

#[test]
fn a_replay_keeps_its_candle_when_older_candles_arrive() {
    let mut app = app_with(600, 1_795_466_200_000);
    app.start_replay(Some(100));
    let at = app.view.replay.map(|r| r.at);
    // Fifty candles older than the series are put in front of it
    let first = app.series(0, TF_1M).map_or(0, |s| s.candles[0].open_time);
    let mut candles: Vec<_> = (1..=50).map(|k| candle(first - k * 60_000, 90.0)).collect();
    candles.reverse();
    candles.extend(app.cur().candles.iter().copied());
    app.series_mut(0, TF_1M).candles = candles;
    assert_eq!(app.view.replay.map(|r| r.at), at);
    assert_eq!(app.shown().candles().len(), 550);
    assert_eq!(app.replay_ahead(), 100);
}

#[test]
fn a_playing_replay_advances_by_itself() {
    let mut app = app_with(600, 1_795_466_200_000);
    app.start_replay(Some(100));
    let start = now_ms();
    app.replay_play(start);
    assert!(app.view.replay.is_some_and(|r| r.playing));
    app.replay_tick(start + 10);
    assert_eq!(app.shown().candles().len(), 500, "no candle is due yet");
    let every = app.view.replay.map_or(0, |r| r.every_ms);
    assert!(
        every >= 100,
        "the frame rate of the event loop can keep up: {every} ms"
    );
    app.replay_tick(start + every);
    assert_eq!(app.shown().candles().len(), 501);
    // A long silence after a pause moves nothing
    app.replay_play(start + every + 1);
    assert!(!app.view.replay.is_some_and(|r| r.playing));
    app.replay_tick(start + 100 * every);
    assert_eq!(app.shown().candles().len(), 501);

    // Faster, and slower again
    app.replay_speed(true);
    let quick = app.view.replay.map_or(0, |r| r.every_ms);
    assert!(quick < every);
    app.replay_speed(false);
    assert_eq!(app.view.replay.map_or(0, |r| r.every_ms), every);

    // Playing on to the newest candle ends the replay
    app.replay_play(start);
    for k in 0..200 {
        app.replay_tick(start + k * every);
    }
    assert!(app.view.replay.is_none());
    assert_eq!(app.shown().candles().len(), 600);
}

#[test]
fn a_new_timeframe_or_symbol_ends_the_replay() {
    let mut app = app_with(600, 1_795_466_200_000);
    app.start_replay(Some(100));
    app.set_timeframe(2);
    assert!(app.view.replay.is_none());
    app.set_timeframe(TF_1M);
    app.start_replay(Some(100));
    app.set_symbol(1);
    assert!(app.view.replay.is_none());
}

#[test]
fn alerts_that_read_candles_wait_while_a_replay_is_on() {
    // Forty rising candles, then forty falling ones
    let mut app = App::new();
    app.tickers[0] = Ticker {
        price: 160.0,
        open: 100.0,
        updated: 1,
        ..Default::default()
    };
    let mut candles: Vec<_> = (0..40)
        .map(|i| candle(i * 60_000, 100.0 + i as f64))
        .collect();
    candles.extend((0..40).map(|i| candle((40 + i) * 60_000, 140.0 - i as f64)));
    app.series_mut(0, TF_1M).candles = candles;
    let options = AlertOptions {
        repeat: true,
        lifetime_ms: None,
    };
    assert!(app.add_alert_with("BTCUSDT", AlertKind::RsiBelow, 30.0, options));
    // Live, the RSI is at the bottom of the fall
    let tick = |app: &mut App, at: i64| {
        app.apply_ticker(
            0,
            Ticker {
                price: 101.0,
                updated: at,
                ..Default::default()
            },
        );
    };
    tick(&mut app, 2);
    assert!(app.alerts[0].triggered, "the live RSI is below 30");

    // The replay ends five falling candles after the rise, where the RSI of the last fourteen is
    // high: the alert neither re-arms nor fires
    app.start_replay(Some(35));
    tick(&mut app, 3);
    assert!(
        app.alerts[0].triggered,
        "the candles of the past do not re-arm the alert"
    );
    assert_eq!(app.pending_alerts.len(), 1);

    // A price alert still watches the live price
    assert!(app.add_alert_with("BTCUSDT", AlertKind::Price, 102.0, options));
    app.apply_ticker(
        0,
        Ticker {
            price: 105.0,
            updated: 4,
            ..Default::default()
        },
    );
    assert_eq!(
        app.pending_alerts.len(),
        2,
        "the live price is still watched"
    );
}
