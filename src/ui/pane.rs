//! Single chart pane: chart, status line and indicator legend.

use super::Hit;
use super::HitAreas;
use super::layout::Choice;
use super::layout::Part;
use super::layout::centered;
use super::layout::draw_line;
use super::layout::draw_line_right;
use super::layout::leading_parts;
use super::layout::line_rect;
use super::layout::paint;
use super::layout::parts_w;
use super::layout::s;
use super::layout::spans_w;
use super::layout::spinner;
use super::layout::split_row;

use ratatui::Frame;

use ratatui::layout::{Alignment, Constraint, Layout, Position, Rect};

use ratatui::style::{Color, Modifier, Style};

use ratatui::text::Line;

use ratatui::widgets::{Clear, Paragraph};

use std::fmt::Write as _;

use crate::app::{
    App, Candle, ChartMode, OiPoint, Side, SubPane, TIMEFRAMES, View, fmt_countdown, fmt_date,
    fmt_pct, fmt_pct_dec, fmt_price, fmt_vol, now_ms, sma_at,
};
use crate::t;

use crate::chart::{self, CandleChart, ChartGeom};

use crate::indicators::{rsi, stoch_rsi};

use crate::theme::Theme;

#[allow(clippy::too_many_arguments)]
pub(super) fn render_pane(
    f: &mut Frame,
    app: &App,
    th: &Theme,
    sym: usize,
    tf: usize,
    area: Rect,
    active: bool,
    click_hit: Hit,
    hits: &mut HitAreas,
) {
    if area.width < 20 || area.height < 10 {
        return;
    }
    let rows = Layout::vertical([Constraint::Length(1), Constraint::Min(8)]).split(area);
    let info = app.info_at(sym);
    let tk = &app.tickers[sym];
    let tf_info = &TIMEFRAMES[tf];
    let pcol = if tk.is_up() { th.up } else { th.down };
    let hdr_bg = if active { th.sel_bg } else { th.bg };
    if hdr_bg != Color::Reset {
        paint(f, rows[0], Style::new().bg(hdr_bg));
    }
    let shown = app.shown_for(sym, tf);
    let mut hdr = vec![
        s(
            if active { " ▸ " } else { "   " },
            Style::new()
                .fg(th.accent)
                .bg(hdr_bg)
                .add_modifier(Modifier::BOLD),
        ),
        s(
            format!("{}/USDT ", info.label),
            Style::new()
                .fg(if active { th.accent } else { th.fg })
                .bg(hdr_bg)
                .add_modifier(Modifier::BOLD),
        ),
        s(
            format!("{} ", tf_info.label),
            Style::new()
                .fg(if active { th.accent } else { th.muted })
                .bg(hdr_bg)
                .add_modifier(Modifier::BOLD),
        ),
    ];
    if shown.agg() > 1 {
        hdr.push(s(
            format!("×{} ", shown.agg()),
            Style::new()
                .fg(if active { th.accent } else { th.muted })
                .bg(hdr_bg)
                .add_modifier(Modifier::BOLD),
        ));
    }
    if tk.ready() {
        hdr.push(s(
            fmt_price(tk.price, info.decimals),
            Style::new()
                .fg(pcol)
                .bg(hdr_bg)
                .add_modifier(Modifier::BOLD),
        ));
        hdr.push(s(
            format!(" {}", fmt_pct(tk.chg_pct)),
            Style::new().fg(pcol).bg(hdr_bg),
        ));
    }
    if app.series(sym, tf).is_some_and(|s| s.range.is_some()) {
        hdr.push(s(
            t!(" RANGE"),
            Style::new()
                .fg(th.accent)
                .bg(hdr_bg)
                .add_modifier(Modifier::BOLD),
        ));
    }
    if app.view.replay.is_some() {
        hdr.push(s(
            t!(" REPLAY"),
            Style::new()
                .fg(th.accent)
                .bg(hdr_bg)
                .add_modifier(Modifier::BOLD),
        ));
    }
    draw_line(f, hdr, rows[0]);

    let chart_area = rows[1];
    if active {
        hits.chart = chart_area;
    } else {
        hits.add_rect(click_hit, area);
    }

    let series = app.series(sym, tf);
    let candles = shown.candles();
    let loaded = series.is_some_and(|s| s.loaded) || candles.len() >= 3;
    let mut view = app.view.clone();
    if chart_area.height < 22 {
        view.sub_pane = SubPane::None;
    }
    // The manual price scale belongs to a single series; it is not applied to other symbols
    if !active {
        view.price_view = None;
    }
    view.offset = shown.offset();
    let geom = chart::geom(chart_area, candles.len(), &view);
    let empty = if loaded {
        no_units(app, series.map_or(0, |s| s.candles.len()))
    } else {
        None
    };
    if let (Some(g), true) = (geom, loaded) {
        let (lo, hi) = view.price_window(chart::price_range(candles, g.start, g.n));
        let g = ChartGeom { lo, hi, ..g };
        if active {
            hits.geom = Some(g);
        }
        let hover = if active {
            app.view
                .hover
                .filter(|&(x, y)| g.plot.contains(Position::new(x, y)))
        } else {
            None
        };
        draw_chart(
            f,
            app,
            th,
            sym,
            tf,
            &view,
            candles,
            shown.forming(),
            g,
            hover,
            active,
            chart_area,
        );
    } else {
        let msg = empty.unwrap_or_else(|| {
            t!(
                "{} {} · loading {}…",
                spinner(now_ms()),
                info.label,
                tf_info.label
            )
            .to_string()
        });
        let rect = centered(
            chart_area,
            (msg.chars().count() as u16 + 2).min(chart_area.width),
            1,
        );
        draw_line(f, vec![s(msg, th.text(th.muted))], rect);
    }
}

/// Draws a single chart pane with the symbol's alerts, lines and paper positions. Interactive
/// items (ruler, half-finished drawing, backtest arrows, OI history) are drawn only on the
/// `active` pane; the same setup serves both the multi-pane view (`render_pane`) and the single
/// chart (`render_chart`).
// Chart inputs are independent; wrapping them in a struct would make the call longer.
#[allow(clippy::too_many_arguments)]
fn draw_chart(
    f: &mut Frame,
    app: &App,
    th: &Theme,
    sym: usize,
    tf: usize,
    view: &View,
    candles: &[Candle],
    forming: bool,
    g: ChartGeom,
    hover: Option<(u16, u16)>,
    active: bool,
    area: Rect,
) {
    let info = app.info_at(sym);
    let tk = &app.tickers[sym];
    let range = app.series(sym, tf).and_then(|s| s.range);
    // In a history range or a replay the live price and the last-24h extremes are unrelated to
    // the window; not drawn
    let replay = view.replay.is_some();
    let live = tk.ready() && range.is_none() && !replay;
    // Range info and the keys of a replay live on the time axis: the legend row is not drawn at
    // all on small screens
    // The braces of the speed keys are written as arguments: as text they would not resolve
    let window_note = if replay {
        Some(t!(
            "REPLAY · {} candle{:p} left  ·  → ← step · Space play · {} {} speed · Esc exit",
            app.replay_ahead(),
            "{",
            "}"
        ))
    } else {
        range.map(|(a, b)| t!("RANGE {} → {}  ·  Space: live", fmt_date(a), fmt_date(b)))
    };
    let last = live
        .then_some((tk.price, tk.tick >= 0))
        .filter(|(p, _)| *p > g.lo && *p < g.hi);
    let hi24 = live.then_some(tk.high).filter(|h| *h > 0.0);
    let lo24 = live.then_some(tk.low).filter(|l| *l > 0.0);
    let sym_alerts: Vec<_> = app
        .alerts
        .iter()
        .filter(|a| a.symbol == info.pair)
        .cloned()
        .collect();
    let sym_hlines: Vec<_> = app
        .hlines
        .iter()
        .filter(|h| h.symbol == info.pair)
        .cloned()
        .collect();
    let sym_tls: Vec<_> = app
        .trendlines
        .iter()
        .filter(|t| t.symbol == info.pair && t.tf == tf)
        .cloned()
        .collect();
    let paper: Vec<_> = app
        .paper
        .positions
        .iter()
        .filter(|p| p.symbol == info.pair)
        .cloned()
        .collect();
    // OI history is fetched only for the selected symbol
    let empty_oi: [OiPoint; 0] = [];
    let oi_hist: &[OiPoint] = match (active, view.sub_pane, app.meta.get(sym)) {
        (true, SubPane::Oi, Some(m)) if !m.oi_hist.is_empty() => &m.oi_hist,
        _ => &empty_oi,
    };
    // With aggregation on, each candle is `agg` raw candles: durations and time labels are measured
    // in that timeframe. In the multi-pane layout the selected timeframe's step may not be valid
    // on another timeframe.
    let agg = app.agg_for(tf);
    let percent_base = view
        .percent_scale
        .then(|| candles.get(g.start).map(|c| c.open))
        .flatten()
        .filter(|p| p.is_finite() && *p > 0.0);
    f.render_widget(
        CandleChart {
            candles,
            geom: g,
            hover,
            theme: th,
            decimals: info.decimals,
            tf_ms: TIMEFRAMES[tf].ms * agg as i64,
            mode: view.chart_mode,
            indicators: app.indicators,
            ma: view.show_ma,
            ema: view.show_ema,
            bb: view.show_bb,
            vwap: view.show_vwap,
            vpvr: view.show_vpvr,
            fib: view.show_fib,
            supertrend: view.show_supertrend,
            show_div: view.show_div,
            backtest: if active { view.backtest_overlay } else { None },
            liquidations: &app.liquidations[sym],
            custom_sessions: &app.sessions,
            backtest_settings: app.backtest,
            closed: candles.len() - usize::from(forming),
            ichimoku: view.show_ichimoku,
            structure: view.show_structure,
            sessions: view.show_sessions,
            liq: view.show_liq,
            sub_pane: view.sub_pane,
            paper_positions: &paper,
            oi_hist,
            last,
            hi24,
            lo24,
            alerts: &sym_alerts,
            position: app.position_for(&info.pair),
            hlines: &sym_hlines,
            trendlines: &sym_tls,
            pending_trend: if active { app.pending_trend } else { None },
            ruler: if active {
                app.ruler_in_shown(sym, tf)
            } else {
                None
            },
            window_note: window_note.as_deref(),
            percent_base,
        },
        area,
    );
}

// ---- Chart ----------------------------------------------------------------------------

pub(super) fn render_chart(f: &mut Frame, app: &App, th: &Theme, area: Rect, hits: &mut HitAreas) {
    let series = app.cur();
    // Drawing is done over the series as aggregated by zooming
    let shown = app.shown();
    let candles = shown.candles();
    let _tf = app.tf();
    let _info = app.info();

    let legend_h = if area.height >= 34 {
        2
    } else {
        u16::from(area.height >= 20)
    };
    let rows = Layout::vertical([Constraint::Length(legend_h), Constraint::Min(4)]).split(area);
    let chart_area = rows[1];
    hits.chart = chart_area;

    let mut view = app.view.clone();
    view.offset = shown.offset();
    let geom = chart::geom(chart_area, candles.len(), &view);
    if legend_h > 0 {
        render_legend(f, app, th, rows[0], geom);
    }

    let show = series.loaded || candles.len() >= 3;
    match (geom, show) {
        (Some(g), true) => {
            let (lo, hi) = view.price_window(chart::price_range(candles, g.start, g.n));
            let g = ChartGeom { lo, hi, ..g };
            hits.geom = Some(g);
            let hover = app
                .view
                .hover
                .filter(|&(x, y)| g.plot.contains(Position::new(x, y)));
            draw_chart(
                f,
                app,
                th,
                app.symbol,
                app.timeframe,
                &view,
                candles,
                shown.forming(),
                g,
                hover,
                true,
                chart_area,
            );
        }
        _ => render_chart_status(
            f,
            app,
            th,
            chart_area,
            chart::geom(chart_area, 1, &app.view).is_none(),
        ),
    }
}

fn render_chart_status(f: &mut Frame, app: &App, th: &Theme, area: Rect, too_small: bool) {
    if area.is_empty() {
        return;
    }
    let series = app.cur();
    let name = format!("{} · {}", app.info().pair, app.tf().label);
    let lines: Vec<Line> = if too_small {
        vec![Line::from(s(
            t!("Not enough room for the chart"),
            th.text(th.muted),
        ))]
    } else if let Some(e) = &series.error {
        vec![
            Line::from(vec![
                s(name, th.strong(th.down)),
                s(t!("  data unavailable"), th.text(th.down)),
            ]),
            Line::from(vec![
                s(e.replace('\n', " "), th.text(th.muted)),
                s(t!("  ·  retrying automatically"), th.text(th.faint)),
            ]),
        ]
    } else if let Some(text) = no_units(app, series.candles.len()) {
        vec![Line::from(vec![
            s(name, th.text(th.muted)),
            s(format!("  {text}"), th.text(th.muted)),
        ])]
    } else {
        vec![Line::from(vec![
            s(format!("{}  ", spinner(now_ms())), th.strong(th.accent)),
            s(name, th.text(th.muted)),
            s(t!("  loading data"), th.text(th.muted)),
        ])]
    };
    let w = lines.iter().map(|l| l.width() as u16).max().unwrap_or(4);
    let rect = centered(area, w.clamp(4, area.width), lines.len() as u16);
    f.render_widget(Clear, rect);
    f.render_widget(Paragraph::new(lines).alignment(Alignment::Center), rect);
}

/// Message of a price-based chart whose `raw` loaded candles have not formed a single unit
/// yet; `None` on the time-based charts and while the series is empty (data is still loading).
fn no_units(app: &App, raw: usize) -> Option<String> {
    let chart = app.view.chart_mode.price_chart()?;
    if raw == 0 {
        return None;
    }
    let mut text = t!("No {} formed yet", chart.unit()).to_string();
    if let Some(size) = app.unit_size() {
        // The size of a volume bar is a volume: its target
        let value = if chart.sized_in_volume() {
            t!("target {}", size.text(app.decimals()))
        } else {
            t!("size {}", size.text(app.decimals()))
        };
        let _ = write!(text, " · {value}");
    }
    Some(text)
}

fn render_legend(f: &mut Frame, app: &App, th: &Theme, area: Rect, geom: Option<ChartGeom>) {
    let series = app.cur();
    // The legend reads the same candles as the drawing: aggregated candles when aggregation is on
    let shown = app.shown();
    let candles = shown.candles();
    if candles.is_empty() {
        return;
    }
    let tf = app.tf();
    let agg = shown.agg();
    let period = tf.ms * agg as i64;
    let dec = app.info().decimals;
    let fg = th.text(th.fg);
    let muted = th.text(th.muted);

    let hover_idx = match (geom, app.view.hover) {
        (Some(g), Some((x, _))) if g.plot.contains(Position::new(x, g.plot.y)) => {
            g.candle_at(x).map(|i| g.start + i)
        }
        _ => None,
    };
    let idx = hover_idx.or_else(|| candles.len().checked_sub(1));
    let Some(c) = idx.map(|i| candles[i]) else {
        return;
    };
    let hovered = hover_idx.is_some();

    let up = c.close >= c.open;
    let col = if up { th.up } else { th.down };
    let change = if c.open > 0.0 {
        (c.close - c.open) / c.open * 100.0
    } else {
        0.0
    };

    // Both sides of the row are lists of parts, and a part is shown whole or not at all
    let mut left: Vec<Part> = vec![vec![
        s(app.info().pair.clone(), th.strong(th.fg)),
        s(" · ", muted),
        s(tf.label, th.strong(th.accent)),
    ]];
    if app.view.chart_mode != ChartMode::Candles {
        // A price-based chart is sized: the legend shows the size of one unit
        let badge = app.unit_badge();
        left.push(vec![s(format!(" [{badge}]"), th.text(th.accent))]);
    }
    if app.view.log_scale {
        left.push(vec![s(" [LOG]", th.text(th.accent))]);
    }
    if app.view.percent_scale {
        left.push(vec![s(" [%]", th.text(th.accent))]);
    }
    if agg > 1 {
        left.push(vec![s(format!(" [×{agg}]"), th.strong(th.accent))]);
    }
    if series.range.is_some() {
        left.push(vec![s(t!(" [RANGE]"), th.strong(th.accent))]);
    } else if app.view.replay.is_some() {
        left.push(vec![s(t!(" [REPLAY]"), th.strong(th.accent))]);
    } else if app.view.offset > 0 {
        left.push(vec![s(t!(" [HISTORY]"), th.strong(th.accent))]);
    }
    if let Some(g) = geom
        && let Some(scale) = app.price_scale(g.start, g.n)
    {
        let text = if scale >= 10.0 {
            t!(" [SCALE ×{:.0}]", scale)
        } else {
            t!(" [SCALE ×{:.1}]", scale)
        };
        left.push(vec![s(text, th.strong(th.accent))]);
    }
    if hovered {
        left.push(vec![s(
            format!(" · {}", chart::fmt_time_tag(c.open_time, period)),
            th.strong(th.crosshair),
        )]);
    }
    left.extend([
        vec![s("   O ", muted), s(fmt_price(c.open, dec), fg)],
        vec![s("  H ", muted), s(fmt_price(c.high, dec), fg)],
        vec![s("  L ", muted), s(fmt_price(c.low, dec), fg)],
        vec![
            s("  C ", muted),
            s(fmt_price(c.close, dec), th.strong(col)),
            s(format!("  {}", fmt_pct(change)), th.text(col)),
        ],
    ]);

    // On the right, in order of importance: the tracked position, the candle countdown, the
    // candle count. The position has a shorter form for narrow rows.
    let mut right: Vec<Choice> = Vec::new();
    if let (Some(pos), true) = (app.position_for(&app.info().pair), app.ticker().ready()) {
        let pnl = pos.pnl(app.ticker().price);
        let roe = pos.roe_pct(app.ticker().price);
        let pc = if pnl >= 0.0 { th.up } else { th.down };
        let sign = if pnl >= 0.0 { "+" } else { "-" };
        let side_col = if pos.side == Side::Long {
            th.up
        } else {
            th.down
        };
        right.push((
            vec![
                s(
                    format!("{} {:.0}x ", pos.side.label(), pos.leverage),
                    th.strong(side_col),
                ),
                s(
                    format!("{sign}${} ({})   ", fmt_vol(pnl.abs()), fmt_pct(roe)),
                    th.strong(pc),
                ),
            ],
            Some(vec![s(
                format!(
                    "{} {sign}${} ({})",
                    if pos.side == Side::Long { "L" } else { "S" },
                    fmt_vol(pnl.abs()),
                    fmt_pct_dec(roe, 1)
                ),
                th.strong(pc),
            )]),
        ));
    }
    // Raw candle count in the series: the same number as the status bar below even when aggregating.
    // A replay ends the candles at its own
    let raw = if app.view.replay.is_some() {
        app.raw_total()
    } else {
        series.candles.len()
    };
    let count = if app.view.chart_mode.price_chart().is_some() {
        t!("{} unit{:p} · {} candle{:p}", candles.len(), raw)
    } else {
        t!("{} candle{:p}", raw)
    };
    // The close countdown belongs to the live candle: a replay shows the speed while it plays
    // and nothing while it waits for a step
    if let Some(r) = app.view.replay.filter(|r| r.playing) {
        right.push((
            vec![s(format!(" ▸ {} ms ", r.every_ms), th.strong(th.accent))],
            None,
        ));
    } else if series.range.is_none() && app.view.replay.is_none() {
        right.push((
            vec![
                s(t!("close "), muted),
                s(fmt_countdown(app.countdown_ms(), tf.ms), th.strong(th.fg)),
            ],
            None,
        ));
    }
    right.push((vec![s("   ", muted), s(count, muted)], None));
    let (l, right, r) = split_row(area, parts_w(&left), &right);
    draw_line(f, leading_parts(&left, l.width), l);
    draw_line_right(f, right, r);

    if area.height >= 2 {
        let mut row2 = Vec::new();
        if !hovered {
            row2.push(s(
                format!("{}   ", chart::fmt_time_tag(c.open_time, period)),
                muted,
            ));
        }
        if app.view.show_ma {
            for (k, &p) in app.indicators.ma.iter().enumerate() {
                let mc = th.ma[k];
                let v = sma_at(candles, p, idx.unwrap_or(0))
                    .map_or_else(|| "–".to_string(), |v| fmt_price(v, dec));
                row2.push(s(format!("MA{p} "), th.text(mc)));
                row2.push(s(v, th.strong(mc)));
                row2.push(s("  ", muted));
            }
        }
        if app.view.show_ema {
            let ep = app.indicators.ema;
            row2.push(s(
                format!("EMA({}/{}/{}) ", ep[0], ep[1], ep[2]),
                th.text(th.accent),
            ));
        }
        if app.view.show_bb {
            row2.push(s(
                format!("BB({}) ", app.indicators.bb_period),
                th.text(th.bb),
            ));
        }
        if app.view.show_vwap {
            row2.push(s("VWAP ", th.text(th.vwap)));
        }
        if app.view.show_vpvr {
            row2.push(s("VPVR ", th.text(th.accent)));
        }
        if app.view.show_fib {
            row2.push(s("FIB ", th.text(th.dim)));
        }
        if app.view.show_supertrend {
            row2.push(s("ST ", th.text(th.up)));
        }
        if app.view.show_div {
            row2.push(s("DIV ", th.text(th.accent)));
        }
        if app.view.show_ichimoku {
            row2.push(s("ICH ", th.text(th.ichi[0])));
        }
        if app.view.show_structure {
            row2.push(s(t!("STR "), th.text(th.fg)));
        }
        if app.view.show_sessions {
            row2.push(s(t!("SES "), th.text(th.sessions[2])));
        }
        if app.view.show_liq {
            row2.push(s(t!("LIQ "), th.text(th.down)));
        }
        if let Some(bt) = app.view.backtest_overlay {
            row2.push(s(format!("BT:{} ", bt.name()), th.strong(th.accent)));
        }
        if let Some(a) = app.current_atr()
            && app.view.show_supertrend
        {
            row2.push(s(format!("ATR {} ", fmt_price(a, dec)), muted));
        }
        match app.view.sub_pane {
            SubPane::Rsi => {
                let closes: Vec<f64> = candles.iter().map(|x| x.close).collect();
                if let Some(v) = rsi(&closes, app.indicators.rsi_period)
                    .get(idx.unwrap_or(0))
                    .and_then(|x| *x)
                {
                    let rc = if v >= 70.0 {
                        th.down
                    } else if v <= 30.0 {
                        th.up
                    } else {
                        th.accent
                    };
                    row2.push(s(format!("RSI {v:.1}  "), th.strong(rc)));
                }
            }
            SubPane::StochRsi => {
                let closes: Vec<f64> = candles.iter().map(|x| x.close).collect();
                if let Some(v) = stoch_rsi(&closes, app.indicators.rsi_period, 14, 3, 3)
                    .get(idx.unwrap_or(0))
                    .and_then(|x| *x)
                {
                    let rc = if v.k >= 80.0 {
                        th.down
                    } else if v.k <= 20.0 {
                        th.up
                    } else {
                        th.accent
                    };
                    row2.push(s(format!("StochRSI {:.0}  ", v.k), th.strong(rc)));
                }
            }
            SubPane::Oi => {
                let chg = app
                    .meta()
                    .oi_hist
                    .first()
                    .zip(app.meta().oi_hist.last())
                    .and_then(|(a, b)| (a.oi > 0.0).then(|| (b.oi / a.oi - 1.0) * 100.0));
                let label = match chg {
                    Some(c) => format!(
                        "OI {}{}  ",
                        if c >= 0.0 { "+" } else { "-" },
                        fmt_pct(c.abs())
                    ),
                    None => "OI  ".to_string(),
                };
                row2.push(s(label, th.text(th.accent)));
            }
            SubPane::Macd => row2.push(s("MACD  ", th.text(th.accent))),
            SubPane::Cvd => row2.push(s("CVD  ", th.text(th.up))),
            SubPane::None => {}
        }
        row2.push(s(t!("Vol "), muted));
        row2.push(s(format!("{} {}", fmt_vol(c.volume), app.info().label), fg));

        // Position/flow summary on the right: Top Trader L/S and taker buy/sell ratio.
        // The title row is full at typical widths, so these metrics are shown here.
        let meta = app.meta();
        let mut flow: Vec<Choice> = Vec::new();
        if let (Some(lr), Some(sr)) = (meta.long_ratio, meta.short_ratio) {
            flow.push((
                vec![
                    s("L/S ", muted),
                    s(format!("{:.0}", lr * 100.0), th.text(th.up)),
                    s("/", muted),
                    s(format!("{:.0}%", sr * 100.0), th.text(th.down)),
                    s("   ", muted),
                ],
                None,
            ));
        }
        if let (Some(lr), Some(sr)) = (meta.top_long_ratio, meta.top_short_ratio) {
            flow.push((
                vec![
                    s("Top ", muted),
                    s(format!("{:.0}", lr * 100.0), th.text(th.up)),
                    s("/", muted),
                    s(format!("{:.0}%", sr * 100.0), th.text(th.down)),
                    s("   ", muted),
                ],
                None,
            ));
        }
        if let Some(r) = meta.taker_buy_sell {
            let c = if r >= 1.0 { th.up } else { th.down };
            flow.push((
                vec![s("Taker ", muted), s(format!("{r:.2}x"), th.text(c))],
                None,
            ));
        }
        let (l, flow, r) = split_row(line_rect(area, 1), spans_w(&row2), &flow);
        draw_line(f, row2, l);
        draw_line_right(f, flow, r);
    }
}
