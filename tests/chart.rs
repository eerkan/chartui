//! Integration tests exercising the behavior through the public API of the `chart` module.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::Widget;
use std::collections::VecDeque;
use tui_btc::app::{
    Candle, ChartMode, HLine, IndicatorConfig, Liquidation, OiPoint, Position as TradePos, SubPane,
    TrendLine, View, fmt_price, fmt_vol,
};
use tui_btc::chart::*;
use tui_btc::strategy::{BacktestSettings, StrategyId};
use tui_btc::theme::Theme;

fn candles(n: usize, tf_ms: i64) -> Vec<Candle> {
    (0..n)
        .map(|i| {
            let base = 100.0 + (i as f64 * 0.37).sin() * 8.0 + i as f64 * 0.05;
            let vol = (i % 17) as f64 * 3.0 + 1.0;
            Candle {
                open_time: 1_700_000_000_000 + i as i64 * tf_ms,
                open: base,
                high: base + 1.5,
                low: base - 1.2,
                close: base + 0.4,
                volume: vol,
                buy_volume: vol * if i % 2 == 0 { 0.7 } else { 0.3 },
                ..Default::default()
            }
        })
        .collect()
}

#[test]
fn renders_vpvr_fib_drawings_and_cvd() {
    let th = Theme::truecolor();
    let mut data = candles(200, 60_000);
    // The last 6 candles break the previous swing high with a strong rally: BOS/CHoCH in the
    // visible window
    let swing_hi = data[160..190]
        .iter()
        .map(|c| c.high)
        .fold(f64::MIN, f64::max);
    for (k, c) in data.iter_mut().enumerate().skip(194) {
        let p = swing_hi + 1.0 + (k - 194) as f64 * 0.6;
        c.open = p - 0.3;
        c.high = p + 0.5;
        c.low = p - 0.6;
        c.close = p;
    }
    let mut view = View {
        pitch: 2,
        sub_pane: SubPane::Cvd,
        show_vpvr: true,
        ..View::default()
    };
    view.show_fib = true;
    let area = Rect::new(0, 0, 120, 40);
    let mut buf = Buffer::empty(area);
    let g = geom(area, data.len(), &view).unwrap();
    let (lo, hi) = price_range(&data, g.start, g.n);
    let g = ChartGeom { lo, hi, ..g };
    let hline = HLine {
        symbol: "BTCUSDT".into(),
        price: lo.midpoint(hi),
    };
    let tl = TrendLine {
        symbol: "BTCUSDT".into(),
        tf: 7,
        t1: data[g.start + 5].open_time,
        p1: data[g.start + 5].low,
        t2: data[g.start + 30].open_time,
        p2: data[g.start + 30].high,
    };
    // Keep the paper lines inside the visible price range
    let (span, mid) = (hi - lo, lo.midpoint(hi));
    let paper = TradePos {
        symbol: "BTCUSDT".into(),
        side: tui_btc::app::Side::Long,
        entry: mid - span * 0.12,
        qty: 1.0,
        leverage: 10.0,
        tp: Some(mid + span * 0.2),
        sl: Some(lo + span * 0.06),
    };
    CandleChart {
        candles: &data,
        geom: g,
        hover: Some((60, 15)),
        theme: &th,
        decimals: 1,
        tf_ms: 60_000,
        mode: ChartMode::Candles,
        indicators: IndicatorConfig::default(),
        ma: true,
        ema: false,
        bb: false,
        vwap: false,
        vpvr: true,
        fib: true,
        supertrend: true,
        show_div: true,
        backtest: Some(StrategyId::EmaCross),
        backtest_settings: BacktestSettings::default(),
        // Every candle is closed in these tests
        closed: usize::MAX,
        ichimoku: true,
        structure: true,
        sessions: true,
        liq: true,
        liquidations: &NO_LIQUIDATIONS,
        custom_sessions: &[],
        sub_pane: SubPane::Cvd,
        paper_positions: std::slice::from_ref(&paper),
        oi_hist: &[],
        last: Some((data.last().unwrap().close, true)),
        hi24: None,
        lo24: None,
        alerts: &[],
        position: None,
        hlines: std::slice::from_ref(&hline),
        trendlines: std::slice::from_ref(&tl),
        pending_trend: None,
        ruler: None,
        window_note: None,
        percent_base: None,
    }
    .render(area, &mut buf);
    let text: String = buf
        .content()
        .iter()
        .map(ratatui::buffer::Cell::symbol)
        .collect();
    let shown = lines_of(&buf, area);
    assert!(text.contains("POC"), "{shown}");
    assert!(text.contains("CVD"), "{shown}");
    assert!(text.contains("S/R"), "{shown}");
    assert!(text.contains("61.8%"), "{shown}");
    // v0.6.0 layers: structure labels, paper lines, estimated liquidation band
    assert!(
        text.contains("BOS") || text.contains("CHoCH"),
        "market structure label"
    );
    assert!(
        text.contains("PENT") && text.contains("PTP") && text.contains("PSL"),
        "{shown}"
    );
    assert!(text.contains("LIQ"), "{shown}");
}

#[test]
fn sessions_and_oi_pane_render_intraday() {
    const DAY_MS: i64 = 86_400_000;
    let th = Theme::truecolor();
    // Each candle is 15 minutes; a full day starting at UTC midnight (96 candles) -> the openings
    // and the high/low levels of all three sessions are visible
    let day0 = 1_700_000_000_000i64.div_euclid(DAY_MS) * DAY_MS + DAY_MS;
    let data: Vec<Candle> = (0..96)
        .map(|i| {
            let base = 100.0 + (i as f64 * 0.31).sin() * 3.0;
            Candle {
                open_time: day0 + i as i64 * 900_000,
                open: base,
                high: base + 1.0,
                low: base - 1.0,
                close: base + 0.2,
                volume: 5.0,
                ..Default::default()
            }
        })
        .collect();
    let view = View {
        pitch: 1,
        sub_pane: SubPane::Oi,
        ..View::default()
    };
    let area = Rect::new(0, 0, 180, 30);
    let mut buf = Buffer::empty(area);
    let g = geom(area, data.len(), &view).unwrap();
    let (lo, hi) = price_range(&data, g.start, g.n);
    let g = ChartGeom { lo, hi, ..g };
    let oi: Vec<OiPoint> = (0..48)
        .map(|k| OiPoint {
            ts: day0 + k as i64 * 600_000,
            oi: 10_000.0 + (k as f64 * 0.4).sin() * 500.0,
            oi_val: 0.0,
        })
        .collect();
    CandleChart {
        candles: &data,
        geom: g,
        hover: None,
        theme: &th,
        decimals: 1,
        tf_ms: 900_000,
        mode: ChartMode::Candles,
        indicators: IndicatorConfig::default(),
        ma: false,
        ema: false,
        bb: false,
        vwap: false,
        vpvr: false,
        fib: false,
        supertrend: false,
        show_div: false,
        backtest: None,
        backtest_settings: BacktestSettings::default(),
        // Every candle is closed in these tests
        closed: usize::MAX,
        ichimoku: false,
        structure: false,
        sessions: true,
        liq: false,
        liquidations: &NO_LIQUIDATIONS,
        custom_sessions: &[],
        sub_pane: SubPane::Oi,
        paper_positions: &[],
        oi_hist: &oi,
        last: Some((data.last().unwrap().close, true)),
        hi24: None,
        lo24: None,
        alerts: &[],
        position: None,
        hlines: &[],
        trendlines: &[],
        pending_trend: None,
        ruler: None,
        window_note: None,
        percent_base: None,
    }
    .render(area, &mut buf);
    let text: String = buf
        .content()
        .iter()
        .map(ratatui::buffer::Cell::symbol)
        .collect();
    for expected in ["ASIA", "LDN", "NY", "ASH", "ASL", "LDH", "NYL", "OI"] {
        assert!(
            text.contains(expected),
            "session/OI label missing: {expected}"
        );
    }
    assert!(text.contains("→"), "OI time range label");
}

/// To show the drawing line by line in the error message
fn lines_of(buf: &Buffer, area: Rect) -> String {
    (0..area.height)
        .map(|y| {
            (0..area.width)
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn log_scale_is_monotonic_and_invertible() {
    let view = View {
        pitch: 2,
        log_scale: true,
        ..View::default()
    };
    let area = Rect::new(0, 0, 60, 20);
    let g = geom(area, 100, &view).unwrap();
    let g = ChartGeom {
        lo: 10.0,
        hi: 1000.0,
        ..g
    };
    // The bottom-most half row; in the public API it is the position of the lower bound
    let bottom = g.y2(g.lo);
    let mid = g.y2(100.0);
    assert!((mid - bottom / 2).abs() <= 1);
    for hr in 0..=bottom {
        assert!((g.y2(g.price_at(hr)) - hr).abs() <= 1);
    }
}

static NO_LIQUIDATIONS: VecDeque<Liquidation> = VecDeque::new();

#[test]
fn forced_liquidations_are_marked_at_their_price() {
    let data = candles(120, 60_000);
    let th = Theme::truecolor();
    let area = Rect::new(0, 0, 120, 32);
    let view = View {
        pitch: 1,
        ..View::default()
    };
    let g0 = geom(area, data.len(), &view).unwrap();
    let (lo, hi) = price_range(&data, g0.start, g0.n);
    let g = ChartGeom { lo, hi, ..g0 };
    assert!(g.n > 40, "{} candles in view", g.n);
    // A second into the candle
    let at = |k: usize| data[g.start + k].open_time + 1_000;
    let row = |p: f64| g.plot.y + u16::try_from((g.y2(p) / 2).max(0)).unwrap_or(u16::MAX);
    let sell_px = lo + (hi - lo) * 0.2;
    let buy_px = lo + (hi - lo) * 0.8;
    let print = |price, quote_qty, ts, sell| Liquidation {
        symbol: "BTCUSDT".into(),
        price,
        qty: 1.0,
        quote_qty,
        ts,
        sell,
    };
    let prints = VecDeque::from([
        print(sell_px, 120_000.0, at(10), true),
        print(buy_px, 20_000.0, at(20), false),
        print(sell_px, 500.0, at(30), true),
        print(sell_px, 80_000.0, data[0].open_time - 1, true),
    ]);
    let mut buf = Buffer::empty(area);
    CandleChart {
        liq: true,
        liquidations: &prints,
        ..plain_chart(&data, g, &th, None, None, None)
    }
    .render(area, &mut buf);

    // The liquidation of a long position: a red marker one row under its price, with its amount
    let (x, y) = (g.center_x(10), row(sell_px) + 1);
    assert_eq!(buf[(x, y)].symbol(), "\u{25bc}");
    assert_eq!(buf[(x, y)].fg, th.down);
    let label: String = (1..=8).map(|d| buf[(x + d, y)].symbol()).collect();
    assert!(label.starts_with(&fmt_vol(120_000.0)), "{label}");
    // The liquidation of a short position: a green marker one row over its price, without amount
    let (x, y) = (g.center_x(20), row(buy_px) - 1);
    assert_eq!(buf[(x, y)].symbol(), "\u{25b2}");
    assert_eq!(buf[(x, y)].fg, th.up);
    assert_ne!(
        buf[(x + 1, y)].symbol(),
        "2",
        "a smaller print carries no amount"
    );
    // A small print is not marked
    let small = (g.center_x(30), row(sell_px) + 1);
    assert_ne!(buf[small].symbol(), "\u{25bc}");

    // Off with the liquidation toggle the prints are not drawn
    let mut buf = Buffer::empty(area);
    CandleChart {
        liquidations: &prints,
        ..plain_chart(&data, g, &th, None, None, None)
    }
    .render(area, &mut buf);
    assert_ne!(buf[(g.center_x(10), row(sell_px) + 1)].symbol(), "\u{25bc}");
    assert_ne!(buf[(g.center_x(20), row(buy_px) - 1)].symbol(), "\u{25b2}");
}

/// A single-series chart with all layers off; used to isolate the axis labels.
fn plain_chart<'a>(
    data: &'a [Candle],
    g: ChartGeom,
    th: &'a Theme,
    hover: Option<(u16, u16)>,
    last: Option<(f64, bool)>,
    percent_base: Option<f64>,
) -> CandleChart<'a> {
    CandleChart {
        candles: data,
        geom: g,
        hover,
        theme: th,
        decimals: 1,
        tf_ms: 60_000,
        mode: ChartMode::Candles,
        indicators: IndicatorConfig::default(),
        ma: false,
        ema: false,
        bb: false,
        vwap: false,
        vpvr: false,
        fib: false,
        supertrend: false,
        show_div: false,
        backtest: None,
        backtest_settings: BacktestSettings::default(),
        // Every candle is closed in these tests
        closed: usize::MAX,
        ichimoku: false,
        structure: false,
        sessions: false,
        liq: false,
        liquidations: &NO_LIQUIDATIONS,
        custom_sessions: &[],
        sub_pane: SubPane::None,
        paper_positions: &[],
        oi_hist: &[],
        last,
        hi24: None,
        lo24: None,
        alerts: &[],
        position: None,
        hlines: &[],
        trendlines: &[],
        pending_trend: None,
        ruler: None,
        window_note: None,
        percent_base,
    }
}

/// The text of one row of the price axis on the right.
fn axis_row(buf: &Buffer, g: ChartGeom, y: u16) -> String {
    (g.right()..g.area.right())
        .map(|x| buf[(x, y)].symbol())
        .collect::<String>()
        .trim()
        .to_string()
}

/// Converts a `+0.17%`-style label into a (value, decimal places) pair.
fn parse_pct(label: &str) -> Option<(f64, usize)> {
    let (int, frac) = label.strip_suffix('%')?.split_once('.')?;
    let value = format!("{int}.{frac}").parse().ok()?;
    Some((value, frac.len()))
}

/// Percent axis test case: (log scale, cursor position, whether a last-price label exists)
type Case = (bool, Option<(u16, u16)>, bool);

#[test]
fn percent_axis_measures_change_from_the_first_visible_candle() {
    // The window shows candles 60..96. The open of the first visible candle is 100, and since the
    // sine makes one full swing this reference price stays in the middle of the range (the 0%
    // label is visible).
    let data: Vec<Candle> = (0..120)
        .map(|i| {
            let open = 100.0 + ((i as f64 - 60.0) * 0.35).sin() * 10.0;
            Candle {
                open_time: 1_700_000_000_000 + i * 60_000,
                open,
                high: open + 0.4,
                low: open - 0.4,
                close: open + 0.1,
                ..Default::default()
            }
        })
        .collect();
    let th = Theme::truecolor();
    let area = Rect::new(0, 0, 120, 40);
    let view = View {
        pitch: 3,
        offset: 24,
        show_volume: false,
        ..View::default()
    };
    let g0 = geom(area, data.len(), &view).expect("geometry");
    assert_eq!(g0.start, 60, "the window starts at candle 60");
    let (lo, hi) = price_range(&data, g0.start, g0.n);
    let g = ChartGeom { lo, hi, ..g0 };
    let base = data[g.start].open;
    assert_eq!(base, 100.0);
    // The grid steps by 2.5: 90, 92.5, ... 100, ...; percentages land on exact halves
    assert_eq!(grid_prices(lo, hi, g.price_h)[4], 100.0);

    // (log scale, cursor position, whether a last-price label exists)
    let cases: [Case; 4] = [
        (false, None, false),
        (true, None, false),
        (false, None, true),
        (false, Some((g.center_x(5), g.plot.y + 10)), false),
    ];
    for (log_scale, hover, with_last) in cases {
        let g = ChartGeom { log_scale, ..g };
        // Last price: the close of the window's last candle (inside the visible range)
        let last = with_last.then_some((data[95].close, true));
        let mut buf = Buffer::empty(area);
        plain_chart(&data, g, &th, hover, last, Some(base)).render(area, &mut buf);

        let labels: Vec<(u16, String)> = (g.plot.y..g.plot.y + g.price_h)
            .filter_map(|y| {
                let label = axis_row(&buf, g, y);
                label.ends_with('%').then_some((y, label))
            })
            .collect();
        assert!(
            labels.len() >= 3,
            "log {log_scale}: axis labels: {labels:?}"
        );
        assert_eq!(
            axis_row(&buf, g, g.time_y()),
            if log_scale { "LOG %" } else { "%" },
            "the scale type in the axis corner"
        );
        assert!(
            labels.iter().any(|(_, l)| l == "+0.0%"),
            "the base price (open of the first visible candle) is 0%: {labels:?}"
        );
        // One decimal place; values decrease from top to bottom
        let parsed: Vec<(u16, f64)> = labels
            .iter()
            .map(|(y, l)| {
                let (v, decimals) = parse_pct(l).expect("percent label");
                assert_eq!(
                    decimals, 1,
                    "a 2.5 step is told apart with one decimal: {l}"
                );
                (*y, v)
            })
            .collect();
        assert!(
            parsed.windows(2).all(|w| w[0].1 > w[1].1),
            "descending order: {parsed:?}"
        );

        if let Some((_, my)) = hover {
            // The crosshair's axis label is the percent of the price under the cursor
            let (v, decimals) =
                parse_pct(&axis_row(&buf, g, my)).expect("crosshair label in percent");
            let price = g.price_at(i64::from(my - g.plot.y) * 2);
            let implied = base * (1.0 + v / 100.0);
            let tolerance = base * 10f64.powf(-(decimals as f64)) / 200.0 + 1e-9;
            assert!(
                (implied - price).abs() <= tolerance,
                "crosshair: {implied} does not match {price}"
            );
        } else {
            // Each grid label is the change of the 2.5-step price relative to the window start
            for (_, v) in &parsed {
                let price = base * (1.0 + v / 100.0);
                assert!(
                    ((price / 2.5).round() * 2.5 - price).abs() <= 0.051,
                    "grid price: {price}"
                );
                assert!(
                    price > lo && price < hi,
                    "inside the visible range: {price}"
                );
            }
        }

        if let Some((price, up)) = last {
            // On the percent axis the last-price label is still a price
            let row = g.plot.y + (g.y2(price) / 2) as u16;
            assert_eq!(
                axis_row(&buf, g, row),
                fmt_price(price, 1),
                "the last price label stays a price (up={up})"
            );
        }
    }

    // Without a reference, or with an invalid one, the axis shows prices
    for bad in [None, Some(0.0), Some(f64::NAN)] {
        let mut buf = Buffer::empty(area);
        plain_chart(&data, g, &th, None, None, bad).render(area, &mut buf);
        let axis: Vec<String> = (g.plot.y..=g.time_y())
            .map(|y| axis_row(&buf, g, y))
            .collect();
        assert!(
            !axis.iter().any(|l| l.contains('%')),
            "base {bad:?}: {axis:?}"
        );
        assert!(axis.iter().any(|l| l == "100.0"), "price labels: {axis:?}");
    }
}

/// The text of the time axis row within the plot area (excluding the price axis on the right).
fn time_row(buf: &Buffer, g: ChartGeom) -> String {
    (g.plot.x..g.right())
        .map(|x| buf[(x, g.time_y())].symbol())
        .collect()
}

/// `hh:mm`-style clock labels in the text and their starting column positions.
fn clock_labels(row: &str) -> Vec<(usize, String)> {
    let chars: Vec<char> = row.chars().collect();
    (0..chars.len().saturating_sub(4))
        .filter_map(|o| {
            let digit = |c: char| c.is_ascii_digit();
            (digit(chars[o])
                && digit(chars[o + 1])
                && chars[o + 2] == ':'
                && digit(chars[o + 3])
                && digit(chars[o + 4]))
            .then(|| (o, chars[o..o + 5].iter().collect()))
        })
        .collect()
}

/// 1-minute candles with hour-aligned open times: labels are picked by time.
fn aligned_candles() -> Vec<Candle> {
    (0..600)
        .map(|i| Candle {
            open_time: 1_700_002_800_000 + i * 60_000,
            ..candles(1, 60_000)[0]
        })
        .collect()
}

#[test]
fn time_axis_is_labelled_in_every_window_without_a_note() {
    let th = Theme::truecolor();
    let data = aligned_candles();
    for (w, h) in [(80u16, 24u16), (120, 35), (160, 44), (200, 52), (240, 60)] {
        for pitch in [1usize, 2, 3, 7, 14] {
            for (volume, sub_pane) in [
                (true, SubPane::None),
                (false, SubPane::None),
                (true, SubPane::Rsi),
            ] {
                let area = Rect::new(0, 0, w, h);
                let view = View {
                    pitch,
                    show_volume: volume,
                    sub_pane,
                    ..View::default()
                };
                let Some(g0) = geom(area, data.len(), &view) else {
                    continue;
                };
                let (lo, hi) = price_range(&data, g0.start, g0.n);
                let g = ChartGeom { lo, hi, ..g0 };
                let mut buf = Buffer::empty(area);
                plain_chart(&data, g, &th, None, None, None).render(area, &mut buf);

                let row = time_row(&buf, g);
                let labels = clock_labels(&row);
                assert!(
                    labels.len() >= 2,
                    "{w}x{h} candle width {pitch} (volume {volume}, sub-pane {}): time axis empty: {row:?}",
                    sub_pane != SubPane::None
                );
                // Every label not clipped at the edge is centered over the candle whose time it
                // shows
                for (o, label) in &labels {
                    if *o < 2 || o + 7 > row.chars().count() {
                        continue;
                    }
                    let i = g.candle_at(g.plot.x + *o as u16 + 2);
                    // In the 1-minute timeframe the candle tag is `hh:mm:ss`; the axis writes `hh:mm`
                    let tag = i
                        .map(|i| fmt_time_tag(data[g.start + i].open_time, 60_000))
                        .map(|t| t.chars().take(5).collect::<String>());
                    assert_eq!(
                        tag.as_deref(),
                        Some(label.as_str()),
                        "{w}x{h} candle width {pitch}: {label} is not above the candle ({tag:?}); row {row:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn time_axis_keeps_labels_off_the_range_note() {
    let th = Theme::truecolor();
    let data = aligned_candles();
    let note = "RANGE 2024-03-10 → 2024-03-14  ·  Space: live";
    for (w, h) in [(80u16, 24u16), (160, 44), (200, 52)] {
        for pitch in [1usize, 3, 14] {
            let area = Rect::new(0, 0, w, h);
            let view = View {
                pitch,
                ..View::default()
            };
            let Some(g0) = geom(area, data.len(), &view) else {
                continue;
            };
            let (lo, hi) = price_range(&data, g0.start, g0.n);
            let g = ChartGeom { lo, hi, ..g0 };
            let mut buf = Buffer::empty(area);
            let mut chart = plain_chart(&data, g, &th, None, None, None);
            chart.window_note = Some(note);
            chart.render(area, &mut buf);

            let row = time_row(&buf, g);
            let note_end = note.chars().count();
            assert!(row.starts_with(note), "{w}x{h}: {row:?}");
            let labels = clock_labels(&row);
            for (o, label) in &labels {
                assert!(
                    *o >= note_end + 2,
                    "{w}x{h} candle width {pitch}: {label} touches the note: {row:?}"
                );
            }
            // If there is room for one label to the right of the note, at least one label is
            // still visible
            if row.chars().count() >= note_end + 2 + 12 {
                assert!(
                    !labels.is_empty(),
                    "{w}x{h} candle width {pitch}: no label right of the note: {row:?}"
                );
            }
        }
    }
}

#[test]
fn geometry_tolerates_stale_indices_and_flat_ranges() {
    let view = View {
        pitch: 3,
        ..View::default()
    };
    let g = geom(Rect::new(0, 0, 80, 24), 500, &view).expect("geometry");
    // Right of the window's last candle (stale frame geometry): saturates at the right edge,
    // does not overflow
    assert_eq!(g.x_of(g.n), g.right());
    assert_eq!(g.x_of(g.n + 7), g.right());
    assert_eq!(g.x_of(usize::MAX), g.right());

    // In a single-price range (only possible with manually built geometry) the middle row instead
    // of NaN
    let flat = ChartGeom {
        lo: 100.0,
        hi: 100.0,
        ..g
    };
    let mid = flat.y2(100.0);
    assert_eq!(
        mid as f64,
        (flat.price_h as f64 - 0.5).round(),
        "middle row"
    );
}

#[test]
fn daily_and_weekly_labels_are_anchored_to_dates_not_indices() {
    const DAY: i64 = 86_400_000;
    let at = |ms: i64| Candle {
        open_time: ms,
        open: 1.0,
        high: 1.0,
        low: 1.0,
        close: 1.0,
        ..Default::default()
    };
    // Daily candles. While the series is full, the oldest candle drops off on every new candle;
    // the same days are now shown with a smaller index each. Since the labels stay tied to the
    // date they do not move.
    let days: Vec<Candle> = (0..40).map(|k| at(k * DAY)).collect();
    let before = time_ticks(&days, 1, 30, DAY, 8);
    let after = time_ticks(&days[1..], 0, 30, DAY, 8);
    let dates = |ticks: &[(usize, String)]| -> Vec<i64> {
        ticks.iter().map(|(i, _)| (*i as i64 + 1) * DAY).collect()
    };
    let before_dates = dates(&before);
    let after_dates = dates(&after);
    assert!(!before_dates.is_empty(), "the daily axis must have labels");
    assert_eq!(
        before_dates, after_dates,
        "labels jumped when a candle fell off the series"
    );

    // Weekly candles open on Mondays; the labels again stay on Mondays
    let mondays: Vec<Candle> = (0..30).map(|k| at((4 + 7 * k) * DAY)).collect();
    let weeks = time_ticks(&mondays, 0, 30, 7 * DAY, 8);
    assert!(!weeks.is_empty(), "the weekly axis must have labels");
    for (i, _) in &weeks {
        assert_eq!(i % 2, 0, "a label every two weeks: {i}");
    }
}

// ---- Price-based charts ------------------------------------------------------------------

/// A chart of hand-built units, one minute apart, drawn in `mode` with candles of 5 columns:
/// `(text, buffer, geometry)`. Unit `i` runs from `moves[i].0` to `moves[i].1`.
fn price_chart(mode: ChartMode, moves: &[(f64, f64)]) -> (String, Buffer, ChartGeom) {
    let th = Theme::truecolor();
    let units: Vec<Candle> = moves
        .iter()
        .enumerate()
        .map(|(i, (open, close))| Candle {
            open_time: 1_700_000_000_000 + i as i64 * 60_000,
            open: *open,
            high: open.max(*close),
            low: open.min(*close),
            close: *close,
            ..Default::default()
        })
        .collect();
    let area = Rect::new(0, 0, 60, 20);
    let mut buf = Buffer::empty(area);
    let view = View {
        pitch: 5,
        show_volume: false,
        show_ma: false,
        ..View::default()
    };
    let g = geom(area, units.len(), &view).unwrap();
    let (lo, hi) = price_range(&units, g.start, g.n);
    let g = ChartGeom { lo, hi, ..g };
    CandleChart {
        candles: &units,
        geom: g,
        hover: None,
        theme: &th,
        decimals: 1,
        tf_ms: 60_000,
        mode,
        indicators: IndicatorConfig::default(),
        ma: false,
        ema: false,
        bb: false,
        vwap: false,
        vpvr: false,
        fib: false,
        supertrend: false,
        show_div: false,
        backtest: None,
        backtest_settings: BacktestSettings::default(),
        // Every candle is closed in these tests
        closed: usize::MAX,
        ichimoku: false,
        structure: false,
        sessions: false,
        liq: false,
        liquidations: &NO_LIQUIDATIONS,
        custom_sessions: &[],
        sub_pane: SubPane::None,
        paper_positions: &[],
        oi_hist: &[],
        last: None,
        hi24: None,
        lo24: None,
        alerts: &[],
        position: None,
        hlines: &[],
        trendlines: &[],
        pending_trend: None,
        ruler: None,
        window_note: None,
        percent_base: None,
    }
    .render(area, &mut buf);
    (lines_of(&buf, area), buf, g)
}

const MOVES: [(f64, f64); 8] = [
    (100.0, 110.0),
    (110.0, 120.0),
    (120.0, 130.0),
    (130.0, 120.0),
    (120.0, 110.0),
    (110.0, 100.0),
    (100.0, 110.0),
    (110.0, 120.0),
];

/// Row of a price inside the plot area.
fn row_of_price(g: ChartGeom, price: f64) -> u16 {
    g.plot.y + (g.y2(price) / 2).max(0) as u16
}

#[test]
fn renko_bricks_and_line_break_columns_are_solid_candles_without_a_wick() {
    let th = Theme::truecolor();
    for mode in [
        ChartMode::Candles,
        ChartMode::Renko,
        ChartMode::LineBreak,
        ChartMode::RangeBars,
        ChartMode::VolumeBars,
    ] {
        let (text, buf, g) = price_chart(mode, &MOVES);
        // A brick is a filled body in the colour of its direction
        for (i, (open, close)) in MOVES.iter().enumerate() {
            let expected = if close >= open { th.up } else { th.down };
            let (x, y) = (g.x_of(i) + 1, row_of_price(g, (open + close) / 2.0));
            assert_eq!(buf[(x, y)].fg, expected, "{mode:?} unit {i}");
            assert!(
                matches!(buf[(x, y)].symbol(), "\u{2588}" | "\u{2580}" | "\u{2584}"),
                "{mode:?} unit {i}"
            );
        }
        assert!(text.contains('\u{2588}'), "{mode:?}: bricks are drawn");
        // No Kagi steps: without a wick the column above the body is empty
        assert!(!text.contains('\u{2500}'), "{mode:?}");
    }
}

#[test]
fn kagi_draws_lines_joined_by_steps_at_the_turning_points() {
    let th = Theme::truecolor();
    let (text, buf, g) = price_chart(ChartMode::Kagi, &MOVES);
    assert!(
        !text.contains('\u{2588}') && !text.contains('\u{2580}') && !text.contains('\u{2584}'),
        "no bodies on a Kagi chart"
    );
    for (i, (open, close)) in MOVES.iter().enumerate() {
        let expected = if close >= open { th.up } else { th.down };
        // The move: a vertical line in the middle of its column
        let x = g.center_x(i);
        let y = row_of_price(g, (open + close) / 2.0);
        assert_eq!(buf[(x, y)].symbol(), "\u{2502}", "move {i}");
        assert_eq!(buf[(x, y)].fg, expected, "move {i}");
        // The step from the previous move lies at this move's open, in this move's colour
        let turn = row_of_price(g, *open);
        if i > 0 {
            for sx in g.center_x(i - 1) + 1..x {
                assert_eq!(buf[(sx, turn)].symbol(), "\u{2500}", "step before move {i}");
                assert_eq!(buf[(sx, turn)].fg, expected, "step before move {i}");
            }
        } else {
            // The first move of the chart starts on its own
            for sx in g.plot.x..x {
                assert_ne!(buf[(sx, turn)].symbol(), "\u{2500}");
            }
        }
    }
}

#[test]
fn point_figure_draws_a_letter_on_every_row_of_a_column() {
    let th = Theme::truecolor();
    let (text, buf, g) = price_chart(ChartMode::PointFigure, &MOVES);
    // No candle bodies and no lines: a column is a stack of letters
    for glyph in ["\u{2588}", "\u{2580}", "\u{2584}", "\u{2500}", "\u{2502}"] {
        assert!(
            !text.contains(glyph),
            "a Point & Figure chart has no {glyph}: {text}"
        );
    }
    for (i, (open, close)) in MOVES.iter().enumerate() {
        let (letter, expected) = if close >= open {
            ("X", th.up)
        } else {
            ("O", th.down)
        };
        // The rows between the two edges of the column, and the last row of the plot: the
        // time axis may write its labels there
        let top = row_of_price(g, close.max(*open));
        let bottom = (row_of_price(g, close.min(*open)).max(top)).min(g.plot.y + g.price_h - 2);
        let (x0, x1) = g.body_cols(i);
        for y in top..=bottom {
            for x in x0..=x1 {
                assert_eq!(
                    buf[(x, y)].symbol(),
                    letter,
                    "column {i} at ({x}, {y}):\n{text}"
                );
                assert_eq!(buf[(x, y)].fg, expected, "column {i} at ({x}, {y})");
            }
        }
    }
    assert!(text.contains('X') && text.contains('O'), "{text}");
    // A rising column is X, a falling one is O: three of each in the sample
    let xs = text.chars().filter(|&c| c == 'X').count();
    let os = text.chars().filter(|&c| c == 'O').count();
    assert!(xs > 0 && os > 0 && xs != os, "X {xs}, O {os}");
}

#[test]
fn range_and_volume_bars_are_candles_with_a_wick() {
    let th = Theme::truecolor();
    // A bar runs from 95 to 105 with a wick to 92 and 108
    let moves = [(95.0, 105.0), (105.0, 95.0)];
    for mode in [ChartMode::RangeBars, ChartMode::VolumeBars] {
        let (text, buf, g) = price_chart(mode, &moves);
        for (i, (open, close)) in moves.iter().enumerate() {
            let expected = if close >= open { th.up } else { th.down };
            let (x, y) = (g.x_of(i) + 1, row_of_price(g, (open + close) / 2.0));
            assert_eq!(buf[(x, y)].fg, expected, "{mode:?} bar {i}");
            assert!(
                matches!(buf[(x, y)].symbol(), "\u{2588}" | "\u{2580}" | "\u{2584}"),
                "{mode:?} bar {i}"
            );
        }
        assert!(text.contains('\u{2588}'), "{mode:?}: bars are drawn");
        assert!(
            !text.contains('X') && !text.contains('O'),
            "{mode:?}: {text}"
        );
    }
}

#[test]
fn price_ticks_label_every_nth_column_and_date_the_first_of_each_day() {
    use chrono::TimeZone;

    // Units every seven minutes from local noon for 29 hours: the day changes once. Noon is
    // used so that the test does not depend on the time zone of the machine.
    let day = chrono::Local
        .timestamp_millis_opt(1_700_000_000_000)
        .single()
        .unwrap()
        .date_naive();
    let noon = chrono::Local
        .from_local_datetime(&day.and_hms_opt(12, 0, 0).unwrap())
        .single()
        .unwrap();
    let start = noon.timestamp_millis();
    let unit = |i: usize| Candle {
        open_time: start + i as i64 * 7 * 60_000,
        ..Default::default()
    };
    let units: Vec<Candle> = (0..250).map(unit).collect();

    // At three columns per unit a label needs four columns. The clock labels come first, then
    // the two that carry a date: the first column of the chart and the first labelled one on the
    // next day (column 104, eight minutes past midnight)
    let ticks = price_ticks(&units, 0, units.len(), 60_000, 3);
    let mut columns: Vec<usize> = (4..250).step_by(4).filter(|c| *c != 104).collect();
    columns.extend([0, 104]);
    assert_eq!(ticks.iter().map(|(i, _)| *i).collect::<Vec<_>>(), columns);
    let texts: Vec<&str> = ticks.iter().map(|(_, t)| t.as_str()).collect();
    assert!(
        texts[..texts.len() - 2].iter().all(|t| t.contains(':')),
        "{texts:?}"
    );
    assert_eq!(texts[0], "12:28");
    assert_eq!(texts[1], "12:56");
    // Column 108 is the first clock label of the next day
    assert_eq!(texts[25], "00:36");
    let date_at = |minutes: i64| {
        chrono::Local
            .timestamp_millis_opt(start + minutes * 60_000)
            .single()
            .unwrap()
            .format(tui_btc::app::date_pattern())
            .to_string()
    };
    let last = texts.len() - 1;
    assert_eq!(texts[last - 1], date_at(0));
    assert_eq!(texts[last], date_at(104 * 7));

    // Labels are chosen by the column's position in the whole chart, so they do not jump to
    // other units while the window moves
    // Columns 2..12 of the chart: the fourth and the eighth carry a label
    let window = price_ticks(&units, 2, 10, 60_000, 3);
    assert_eq!(window.iter().map(|(i, _)| *i).collect::<Vec<_>>(), [2, 6]);

    // Sub-minute timeframes show seconds and keep more room per label
    let seconds = price_ticks(&units, 0, units.len(), 1_000, 3);
    assert_eq!(seconds[0].1, "12:28:00");
    // Day and week timeframes carry the date on every label
    let daily: Vec<Candle> = (0..40)
        .map(|i| Candle {
            open_time: start + i as i64 * 86_400_000,
            ..Default::default()
        })
        .collect();
    let ticks = price_ticks(&daily, 0, daily.len(), 86_400_000, 3);
    assert!(ticks.iter().all(|(_, t)| !t.contains(':')), "{ticks:?}");
    // Nothing to label without units, and no label closer than the plot allows
    assert_eq!(
        price_ticks(&[], 0, 0, 60_000, 3),
        Vec::<(usize, String)>::new()
    );
    assert_eq!(price_ticks(&units, 0, 3, 60_000, 3).len(), 1);
}

#[test]
fn a_structure_label_on_the_newest_candle_is_written_in_full_left_of_it() {
    // A swing high three candles in, then quiet candles below it, and the newest candle closes
    // above it: the break of structure falls on the last column of the plot
    let mut data: Vec<Candle> = (0..40)
        .map(|i| Candle {
            open_time: 1_700_000_000_000 + i * 60_000,
            open: 100.0,
            high: 100.5,
            low: 99.5,
            close: 100.1,
            ..Default::default()
        })
        .collect();
    data[3].high = 101.0;
    let newest = data.last_mut();
    if let Some(c) = newest {
        c.open = 100.1;
        c.high = 102.0;
        c.low = 99.8;
        c.close = 101.5;
    }
    let events = tui_btc::indicators::market_structure(&data);
    assert_eq!(events.len(), 1, "one break, on the newest candle");
    assert_eq!((events[0].idx, events[0].kind.tag()), (39, "BOS↑"));

    let th = Theme::truecolor();
    let area = Rect::new(0, 0, 80, 24);
    let g = geom(
        area,
        data.len(),
        &View {
            pitch: 1,
            ..View::default()
        },
    )
    .unwrap();
    assert_eq!(g.start + g.n, data.len(), "the live end is in view");
    let (lo, hi) = price_range(&data, g.start, g.n);
    let g = ChartGeom { lo, hi, ..g };
    let mut buf = Buffer::empty(area);
    CandleChart {
        structure: true,
        ..plain_chart(&data, g, &th, None, None, None)
    }
    .render(area, &mut buf);

    // The label is whole and ends before its candle's column
    let candle_x = g.center_x(g.n - 1);
    let mut found = false;
    for y in 0..area.height {
        for x in 0..area.width {
            let row: String = (x..area.width).map(|cx| buf[(cx, y)].symbol()).collect();
            if row.starts_with("BOS↑") {
                found = true;
                assert!(x + 4 <= candle_x, "label at {x}, candle at {candle_x}");
                assert!(x >= g.plot.x, "label at {x} leaves the plot");
            }
        }
    }
    assert!(found, "{}", lines_of(&buf, area));
}

#[test]
fn the_ichimoku_cloud_is_drawn_ahead_of_the_last_candle() {
    use tui_btc::indicators::KUMO_SHIFT;

    let data = candles(200, 60_000);
    let th = Theme::truecolor();
    let area = Rect::new(0, 0, 120, 32);
    let plain = View {
        pitch: 1,
        ..View::default()
    };
    let with_cloud = View {
        show_ichimoku: true,
        ..plain
    };

    // Without the cloud the last candle ends at the right edge of the plot
    let g = geom(area, data.len(), &plain).unwrap();
    assert_eq!(g.future, 0);
    assert_eq!(g.edge(), g.right());

    // With it, room for the periods ahead is kept free: one column per candle at this width
    let g = geom(area, data.len(), &with_cloud).unwrap();
    assert_eq!(usize::from(g.future), KUMO_SHIFT);
    assert_eq!(g.edge(), g.right() - g.future);
    assert_eq!(
        g.start + g.n,
        data.len(),
        "the last candle is still in view"
    );
    assert!(g.body_cols(g.n - 1).1 < g.edge(), "no candle in the future");
    // The mouse finds no candle in the free columns
    assert!(g.candle_at(g.right() - 1).is_none());
    assert_eq!(g.candle_at(g.edge() - 1), Some(g.n - 1));

    // Never more than a quarter of the plot: 26 candles at a wide pitch do not fit
    let wide = View {
        pitch: 14,
        ..with_cloud
    };
    let g = geom(area, data.len(), &wide).unwrap();
    assert!(usize::from(g.future) <= usize::from(g.plot.width) / 4);

    // Scrolled back by one candle the room is gone and the candles fill the plot again
    let back = View {
        offset: 1,
        ..with_cloud
    };
    let g = geom(area, data.len(), &back).unwrap();
    assert_eq!(g.future, 0);
    assert_eq!(g.edge(), g.right());
    assert_eq!(
        g.start + g.n,
        data.len() - 1,
        "the window ends one candle before the end"
    );

    // The cloud is drawn in the free columns
    let g = geom(area, data.len(), &with_cloud).unwrap();
    let (lo, hi) = price_range(&data, g.start, g.n);
    let g = ChartGeom { lo, hi, ..g };
    let mut buf = Buffer::empty(area);
    CandleChart {
        ichimoku: true,
        ..plain_chart(&data, g, &th, None, None, None)
    }
    .render(area, &mut buf);
    let ahead = (g.edge()..g.right())
        .flat_map(|x| (g.plot.y..g.plot.y + g.price_h).map(move |y| (x, y)))
        .filter(|&(x, y)| buf[(x, y)].symbol() == "\u{2591}")
        .count();
    assert!(
        ahead > 0,
        "cloud cells ahead: {}\n{}",
        ahead,
        lines_of(&buf, area)
    );
    assert!(
        (g.edge()..g.right()).all(|x| (g.plot.y..g.plot.y + g.price_h).all(|y| {
            let sym = buf[(x, y)].symbol();
            sym != "\u{2588}" && sym != "\u{2593}"
        })),
        "no candle body in the future"
    );
}

/// Column where a text begins on the first row that holds it (the session labels).
fn label_column(buf: &Buffer, area: Rect, text: &str) -> Option<u16> {
    (0..area.height).find_map(|y| {
        let row: String = (0..area.width).map(|x| buf[(x, y)].symbol()).collect();
        // Columns are counted in characters: the rows hold box-drawing signs of several bytes
        row.match_indices(text)
            .next()
            .map(|(at, _)| row[..at].chars().count() as u16)
    })
}

/// A day of 15-minute candles that opens at UTC midnight, `days` after the epoch day.
fn session_day(days: i64) -> Vec<Candle> {
    const DAY_MS: i64 = 86_400_000;
    let midnight = 1_700_000_000_000i64.div_euclid(DAY_MS) * DAY_MS + days * DAY_MS;
    (0..96)
        .map(|i| {
            let base = 100.0 + (i as f64 * 0.31).sin() * 3.0;
            Candle {
                open_time: midnight + i * 900_000,
                open: base,
                high: base + 1.0,
                low: base - 1.0,
                close: base + 0.2,
                volume: 5.0,
                ..Default::default()
            }
        })
        .collect()
}

#[test]
fn sessions_follow_the_seasons_and_the_settings() {
    use tui_btc::sessions::{Session, Zone};

    let th = Theme::truecolor();
    let area = Rect::new(0, 0, 180, 26);
    let view = View {
        pitch: 1,
        ..View::default()
    };
    // 2023-11-15 (standard time) and 2024-07-15 (daylight saving time)
    for (days, ny_open, ldn_open) in [(1, 58_usize, 32_usize), (244, 54, 28)] {
        let data = session_day(days);
        let g = geom(area, data.len(), &view).unwrap();
        let (lo, hi) = price_range(&data, g.start, g.n);
        let g = ChartGeom { lo, hi, ..g };
        let mut buf = Buffer::empty(area);
        CandleChart {
            tf_ms: 900_000,
            sessions: true,
            ..plain_chart(&data, g, &th, None, None, None)
        }
        .render(area, &mut buf);
        // 09:30 in New York is 14:30 UTC in winter and 13:30 UTC in summer; London's 08:00
        // is an hour earlier in UTC in summer
        assert_eq!(
            label_column(&buf, area, "NY"),
            Some(g.center_x(g.n - 96 + ny_open)),
            "New York opens at its own 09:30 on day {days}"
        );
        assert_eq!(
            label_column(&buf, area, "LDN"),
            Some(g.center_x(g.n - 96 + ldn_open)),
            "London opens at its own 08:00 on day {days}"
        );
        let shown: String = buf
            .content()
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect();
        for tag in ["NYH", "NYL", "LDH", "LDL"] {
            assert!(shown.contains(tag), "{tag} on day {days}");
        }
    }

    // A session of the settings is drawn like the others, on the clock it names
    let data = session_day(244);
    let g = geom(area, data.len(), &view).unwrap();
    let (lo, hi) = price_range(&data, g.start, g.n);
    let g = ChartGeom { lo, hi, ..g };
    let mine = [
        Session::new("FRA", 9 * 60, 17 * 60 + 30, Zone::Utc),
        Session::new("Z4", 22 * 60, 6 * 60, Zone::Utc),
    ];
    let mut buf = Buffer::empty(area);
    CandleChart {
        tf_ms: 900_000,
        sessions: true,
        custom_sessions: &mine,
        ..plain_chart(&data, g, &th, None, None, None)
    }
    .render(area, &mut buf);
    assert_eq!(
        label_column(&buf, area, "FRA"),
        Some(g.center_x(g.n - 96 + 36))
    );
    assert_eq!(
        label_column(&buf, area, "Z4"),
        Some(g.center_x(g.n - 96 + 88))
    );
    let shown: String = buf
        .content()
        .iter()
        .map(ratatui::buffer::Cell::symbol)
        .collect();
    for tag in ["FRH", "FRL", "Z4H", "Z4L"] {
        assert!(shown.contains(tag), "{tag}");
    }

    // Two sessions that end at the same minute and share a high keep both their tags: the
    // second one moves over the end of its own line instead of writing over the first
    let mut buf = Buffer::empty(area);
    CandleChart {
        tf_ms: 900_000,
        sessions: true,
        custom_sessions: &[Session::new("MIL", 9 * 60, 17 * 60, Zone::NewYork)],
        ..plain_chart(&data, g, &th, None, None, None)
    }
    .render(area, &mut buf);
    let shown: String = buf
        .content()
        .iter()
        .map(ratatui::buffer::Cell::symbol)
        .collect();
    for tag in [" NYH ", " MIH "] {
        assert!(shown.contains(tag), "{tag}");
    }
}
