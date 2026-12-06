//! Common harness for the screen tests: draws the UI in states built from sample data. Both the
//! English (`tests/render.rs`) and Turkish (`tests/render_tr.rs`) sweeps use the same states.
//! Requires the `dev` feature.

use std::sync::OnceLock;

use chartui::app::{
    AlertKind, App, ChartMode, LayoutMode, Liquidation, Modal, Position as TradePos, PriceChart,
    Ruler, ScannerTab, Side, SubPane, SymbolInfo, TF_1M, TF_1S, TIMEFRAMES, TrendLine, candle_at,
    fmt_plan, now_ms, plan_range, resolve_range,
};
use chartui::sample::sample_app_at;
use chartui::strategy::StrategyId;
use chartui::t;
use chartui::theme::Theme;
use chartui::ui::{self, HitAreas};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;

pub const NOW: i64 = 1_795_466_200_000;

pub fn base() -> App {
    static BASE: OnceLock<App> = OnceLock::new();
    BASE.get_or_init(|| sample_app_at(NOW)).clone()
}

pub fn render(app: &App, th: &Theme, w: u16, h: u16) -> (Buffer, HitAreas) {
    let mut terminal = Terminal::new(TestBackend::new(w, h)).expect("test backend");
    let mut hits = HitAreas::default();
    terminal
        .draw(|frame| hits = ui::draw(frame, app, th))
        .expect("draw");
    (terminal.backend().buffer().clone(), hits)
}

pub fn lines(buf: &Buffer) -> Vec<String> {
    (0..buf.area.height)
        .map(|y| {
            (0..buf.area.width)
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
        })
        .collect()
}

pub fn contains(buf: &Buffer, needle: &str) -> bool {
    lines(buf).iter().any(|l| l.contains(needle))
}

/// Texts of the date range dialog as the application writes them in the current language: the
/// long key hints, the preview of the sample range with its switch note, and every error message
/// a range can produce.
pub fn date_range_dialog_texts() -> (Vec<String>, Vec<String>) {
    let now = now_ms();
    let mut shown = vec![
        t!("d: last day · w: last week · m: last month · y: year start").to_string(),
        t!("Enter: go · Tab: field · Ctrl+U: clear · Esc: close").to_string(),
        t!("   Times are local · empty end = now")
            .trim()
            .to_string(),
    ];
    let (start, end) = resolve_range("2024-03-10", "2024-03-15 00:00", now).expect("sample range");
    let plan = plan_range(start, end, base().timeframe).expect("plan");
    assert!(plan.switched, "the sample range switches the timeframe");
    shown.push(fmt_plan(start, end, plan));
    shown.push(
        t!("   (switching to {} timeframe)", TIMEFRAMES[plan.tf].label)
            .trim()
            .to_string(),
    );

    let mut errors = Vec::new();
    for (start, end) in [
        ("", ""),
        ("soon", ""),
        ("2024-03-10", "soon"),
        ("2999-01-01", ""),
        ("2024-03-10", "2024-03-09"),
    ] {
        if let Err(msg) = resolve_range(start, end, now) {
            errors.push(msg);
        }
    }
    if let Err(msg) = App::new().go_to_range(10, 10) {
        errors.push(msg);
    }
    assert_eq!(errors.len(), 6, "one message per invalid input: {errors:?}");
    (shown, errors)
}

pub fn find(buf: &Buffer, label: &str) -> Option<(u16, u16)> {
    lines(buf).iter().enumerate().find_map(|(y, l)| {
        l.find(label)
            .map(|b| (l[..b].chars().count() as u16, y as u16))
    })
}

#[derive(Clone, Copy, Debug)]
pub enum State {
    Full,
    Help,
    Search,
    Scanner,
    Portfolio,
    Command,
    AlertModal,
    PositionModal,
    Crosshair,
    Ruler,
    Empty,
    Error,
    SingleCandle,
    IndicatorsV4,
    CvdDrawings,
    LineLog,
    Split2,
    Grid4,
    Mtf4,
    Seconds,
    QuantV5,
    Backtest,
    Heatmap,
    Correlation,
    Exchanges,
    Paper,
    IndSettings,
    OverlaysV6,
    MatrixV6,
    Depth,
    Funding,
    Radar,
    OiPane,
    StochPane,
    DateRange,
    RangeView,
    PercentAxis,
    Renko,
    LineBreak,
    Kagi,
    PointFigure,
    RangeBars,
    VolumeBars,
    NoUnits,
    Replay,
    Sweep,
}

pub const STATES: [State; 46] = [
    State::Full,
    State::Help,
    State::Search,
    State::Scanner,
    State::Portfolio,
    State::Command,
    State::AlertModal,
    State::PositionModal,
    State::Crosshair,
    State::Ruler,
    State::Empty,
    State::Error,
    State::SingleCandle,
    State::IndicatorsV4,
    State::CvdDrawings,
    State::LineLog,
    State::Split2,
    State::Grid4,
    State::Mtf4,
    State::Seconds,
    State::QuantV5,
    State::Backtest,
    State::Heatmap,
    State::Correlation,
    State::Exchanges,
    State::Paper,
    State::IndSettings,
    State::OverlaysV6,
    State::MatrixV6,
    State::Sweep,
    State::Depth,
    State::Funding,
    State::Radar,
    State::OiPane,
    State::StochPane,
    State::DateRange,
    State::RangeView,
    State::PercentAxis,
    State::Renko,
    State::LineBreak,
    State::Kagi,
    State::PointFigure,
    State::RangeBars,
    State::VolumeBars,
    State::NoUnits,
    State::Replay,
];

pub const WIDTHS: [u16; 14] = [0, 1, 55, 56, 72, 95, 96, 117, 118, 140, 160, 180, 200, 240];
pub const HEIGHTS: [u16; 12] = [0, 1, 15, 16, 20, 24, 29, 30, 34, 44, 52, 66];

pub fn build(state: State) -> App {
    let mut app = match state {
        State::Empty | State::Error => App::new(),
        _ => base(),
    };
    match state {
        State::Error => {
            // The error text forms as data arrives; independent of the sample language
            app.series_mut(0, TF_1M).error = Some("HTTP 503".to_string());
        }
        State::SingleCandle => app.series_mut(0, TF_1M).candles = vec![candle_at(NOW, 61_166.8)],
        State::Help => app.modal = Modal::Help,
        State::Search => {
            app.modal = Modal::Search {
                query: "SO".into(),
                cursor: 0,
            }
        }
        State::Scanner => {
            app.modal = Modal::Scanner {
                tab: ScannerTab::Gainers,
                cursor: 0,
            }
        }
        State::Portfolio => {
            app.set_position(TradePos {
                symbol: "BTCUSDT".into(),
                side: Side::Long,
                entry: 60_000.0,
                qty: 0.5,
                leverage: 10.0,
                tp: None,
                sl: None,
            });
            app.modal = Modal::Portfolio { cursor: 0 };
        }
        State::Command => {
            app.modal = Modal::Command {
                input: "theme tokyo".into(),
            }
        }
        State::AlertModal => {
            app.add_alert_kind("BTCUSDT", AlertKind::RsiAbove, 70.0);
            app.modal = Modal::Alert {
                input: "1.5%".into(),
                selected: 0,
            };
        }
        State::PositionModal => {
            app.modal = Modal::Position {
                side: Side::Long,
                fields: [
                    "61000.0".into(),
                    "0.5".into(),
                    "10".into(),
                    "63000.0".into(),
                    "60000.0".into(),
                    "250".into(),
                ],
                active: 0,
            };
        }
        State::IndicatorsV4 => {
            app.view.show_ema = true;
            app.view.show_bb = true;
            app.view.show_vwap = true;
            app.view.sub_pane = SubPane::Rsi;
            app.view.chart_mode = ChartMode::HeikinAshi;
            let cur_px = app.tickers[0].price;
            app.add_alert("BTCUSDT", cur_px + 25.0);
            app.set_position(TradePos {
                symbol: "BTCUSDT".into(),
                side: Side::Long,
                entry: cur_px - 20.0,
                qty: 0.5,
                leverage: 10.0,
                tp: Some(cur_px + 45.0),
                sl: Some(cur_px - 45.0),
            });
            app.push_liquidation(
                0,
                &Liquidation {
                    symbol: "BTCUSDT".into(),
                    price: 61_120.0,
                    qty: 1.5,
                    quote_qty: 91_680.0,
                    ts: NOW,
                    sell: true,
                },
            );
        }
        State::CvdDrawings => {
            app.view.show_vpvr = true;
            app.view.show_fib = true;
            app.view.sub_pane = SubPane::Cvd;
            let cur_px = app.tickers[0].price;
            app.toggle_hline("BTCUSDT", cur_px + 30.0, 0.0);
            let cs = &app.series(0, TF_1M).unwrap().candles;
            let (c0, c1) = (cs[cs.len() - 35], cs[cs.len() - 5]);
            app.add_trendline(TrendLine {
                symbol: "BTCUSDT".into(),
                tf: TF_1M,
                t1: c0.open_time,
                p1: c0.low,
                t2: c1.open_time,
                p2: c1.high,
            });
        }
        State::LineLog => {
            app.view.chart_mode = ChartMode::Line;
            app.view.log_scale = true;
        }
        State::Split2 => app.view.layout = LayoutMode::Split2,
        State::Grid4 => {
            app.add_or_select_symbol(SymbolInfo::new("SOLUSDT", "SOL", 2));
            app.set_symbol(0);
            app.view.layout = LayoutMode::Grid4;
        }
        State::Mtf4 => app.view.layout = LayoutMode::Mtf4,
        State::Seconds => {
            app.set_symbol(1);
            app.set_timeframe(TF_1S);
        }
        // 2024-03-10 12:00 UTC: midday, falls on the same calendar day in every time zone
        State::DateRange => {
            app.modal = Modal::DateRange {
                fields: ["2024-03-10".into(), "2024-03-15 00:00".into()],
                tab: 0,
                error: None,
            };
        }
        State::RangeView => {
            let s = app.series_mut(0, TF_1M);
            s.range = Some((1_710_072_000_000, 1_710_504_000_000));
            s.loaded = true;
        }
        // The percent axis is on together with log; the cursor is in the middle of the price area
        State::PercentAxis => {
            app.view.percent_scale = true;
            app.view.log_scale = true;
            app.view.hover = Some((60, 18));
        }
        // Price-based charts over the sample series
        State::Renko => app.set_chart_mode(ChartMode::Renko),
        State::LineBreak => app.set_chart_mode(ChartMode::LineBreak),
        State::Kagi => app.set_chart_mode(ChartMode::Kagi),
        State::PointFigure => app.set_chart_mode(ChartMode::PointFigure),
        State::RangeBars => app.set_chart_mode(ChartMode::RangeBars),
        State::VolumeBars => app.set_chart_mode(ChartMode::VolumeBars),
        // A flat series: the price has not moved enough for a single brick
        State::NoUnits => {
            app.series_mut(0, TF_1M).candles = (0..240)
                .map(|i| candle_at(NOW - (240 - i) as i64 * 60_000, 61_166.8))
                .collect();
            app.set_chart_mode(ChartMode::Renko);
        }
        State::QuantV5 => {
            app.view.show_supertrend = true;
            app.view.show_div = true;
            app.view.backtest_overlay = Some(StrategyId::Supertrend);
            app.view.book_group = 2;
            app.view.sub_pane = SubPane::Rsi;
        }
        State::Backtest => {
            app.modal = Modal::Backtest {
                strategy: StrategyId::Supertrend,
                matrix: false,
                sweep: false,
            }
        }
        // 5m: the visible window covers the opening of the New York session (13:30 UTC)
        State::OverlaysV6 => {
            app.set_timeframe(6);
            app.view.show_ichimoku = true;
            app.view.show_structure = true;
            app.view.show_sessions = true;
            app.view.show_liq = true;
        }
        // A parameter sweep over the bricks of a Renko chart
        State::Sweep => {
            app.set_chart_mode(ChartMode::Renko);
            assert!(app.set_unit_size(PriceChart::Renko, "20").is_ok());
            app.modal = Modal::Backtest {
                strategy: StrategyId::EmaCross,
                matrix: false,
                sweep: true,
            }
        }
        State::MatrixV6 => {
            app.modal = Modal::Backtest {
                strategy: StrategyId::Supertrend,
                matrix: true,
                sweep: false,
            }
        }
        State::Depth => app.modal = Modal::DepthChart,
        State::Funding => app.modal = Modal::FundingHist,
        State::Radar => app.modal = Modal::Radar { cursor: 3 },
        State::OiPane => app.view.sub_pane = SubPane::Oi,
        State::StochPane => app.view.sub_pane = SubPane::StochRsi,
        State::Heatmap => app.modal = Modal::Heatmap { cursor: 2 },
        State::Correlation => app.modal = Modal::Correlation,
        State::Exchanges => app.modal = Modal::Exchanges,
        State::Paper => {
            app.modal = Modal::Paper {
                tab: 0,
                side: Side::Long,
                fields: [
                    String::new(),
                    "0.1".into(),
                    "10".into(),
                    "63000".into(),
                    "60000".into(),
                ],
                active: 1,
                cursor: 0,
            };
        }
        State::IndSettings => {
            app.modal = Modal::IndSettings {
                fields: [
                    "7".into(),
                    "25".into(),
                    "99".into(),
                    "9".into(),
                    "21".into(),
                    "50".into(),
                    "20".into(),
                    "2.0".into(),
                    "14".into(),
                    "10".into(),
                    "3.0".into(),
                ],
                active: 0,
            };
        }
        // Sixty candles before the newest one, playing
        State::Replay => {
            app.start_replay(Some(60));
            app.replay_play(now_ms());
        }
        State::Full | State::Crosshair | State::Ruler | State::Empty => {}
    }
    app.last_data = now_ms();
    if matches!(state, State::Crosshair | State::Ruler) {
        let (_, hits) = render(&app, &Theme::indexed(), 160, 44);
        let g = hits.geom.expect("chart");
        if matches!(state, State::Crosshair) {
            app.view.hover = Some((
                g.plot.x + g.plot.width * 3 / 5,
                g.plot.y + g.plot.height / 2,
            ));
        } else {
            let c0 = app.cur().candles[g.start + 5];
            let c1 = app.cur().candles[g.start + g.n.saturating_sub(5)];
            app.view.ruler = Some(Ruler {
                anchor_idx: g.start + 5,
                anchor_price: c0.close,
                current_idx: g.start + g.n.saturating_sub(5),
                current_price: c1.close,
                dragging: false,
            });
        }
    }
    app
}

pub fn is_wide(c: char) -> bool {
    matches!(
        c as u32,
        0x1100..=0x115F | 0x2E80..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0xFE30..=0xFE6F
            | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6 | 0x1F000..=0x1FFFF
    )
}
