//! Header strip: symbol chips, price/24h summary, indicator badges, and connection status.

use super::GAP;
use super::Hit;
use super::HitAreas;
use super::MIN_H;
use super::MIN_W;
use super::Seg;
use super::layout::centered;
use super::layout::compose;
use super::layout::compose_gap;
use super::layout::draw_line;
use super::layout::draw_line_right;
use super::layout::hsplit;
use super::layout::line_rect;
use super::layout::pct;
use super::layout::s;
use super::layout::spans_w;
use super::layout::spinner;
use chrono::Local;

use ratatui::Frame;

use ratatui::layout::{Alignment, Rect};

use ratatui::style::{Modifier, Style};

use ratatui::text::Span;

use ratatui::widgets::{Clear, Paragraph};

use crate::app::{
    App, TF_1M, TIMEFRAMES, arrow, fmt_countdown, fmt_pct, fmt_price, fmt_vol, now_ms,
};
use crate::t;

use crate::theme::Theme;

const SPARK_COLS: usize = 8;

pub(super) const SPARK_BLOCKS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];

const HOUR_MS: i64 = 3_600_000;

pub(super) fn render_too_small(f: &mut Frame, area: Rect, th: &Theme) {
    if area.is_empty() {
        return;
    }
    let msg = t!("Terminal too small · at least {}×{}", MIN_W, MIN_H);
    let rect = centered(
        area,
        (msg.chars().count() as u16 + 4).clamp(1, area.width),
        3,
    );
    f.render_widget(Clear, rect);
    f.render_widget(
        Paragraph::new(msg)
            .style(th.text(th.fg))
            .alignment(Alignment::Center),
        rect,
    );
}

// ---- Header --------------------------------------------------------------------------

pub(super) fn render_header(f: &mut Frame, app: &App, th: &Theme, area: Rect, hits: &mut HitAreas) {
    let now = now_ms();
    let info = app.info();
    let tk = app.ticker();
    let meta = app.meta();

    let status = status_spans(app, th, now);
    let row0 = line_rect(area, 0);
    let clock = Local::now().format("%H:%M:%S").to_string();
    let right_w = spans_w(&status) + GAP + clock.chars().count() as u16;
    let (left, right) = hsplit(row0, right_w);
    let mut top_right = status;
    top_right.push(s(" ".repeat(GAP as usize), th.text(th.muted)));
    top_right.push(s(clock, th.text(th.muted)));
    draw_line_right(f, top_right, right);

    let ready = tk.ready();
    let up = tk.is_up();
    let pcol = if up { th.up } else { th.down };
    let (fg, dim, muted) = (th.text(th.fg), th.text(th.dim), th.text(th.muted));
    let dec = info.decimals;
    let mut segs = Vec::new();

    segs.push(Seg::new(
        2,
        vec![
            s("◆ ", th.strong(th.accent)),
            s("chartui", th.strong(th.fg)),
        ],
        None,
    ));
    segs.push(Seg::new(
        7,
        vec![
            s(format!("{}/USDT", info.label), th.strong(th.fg)),
            s(t!("  PERP"), muted),
        ],
        None,
    ));

    let mut price = vec![s(
        if ready {
            fmt_price(tk.price, dec)
        } else {
            "…".to_string()
        },
        Style::new()
            .fg(if ready { pcol } else { th.muted })
            .add_modifier(Modifier::BOLD),
    )];
    if ready {
        price.push(s(format!(" {} ", arrow(up)), th.text(pcol)));
        price.push(s(fmt_pct(tk.chg_pct), th.strong(pcol)));
        let sign = if tk.chg >= 0.0 { "+" } else { "-" };
        price.push(s(
            format!(" ({sign}{})", fmt_price(tk.chg.abs(), dec)),
            muted,
        ));
    }
    segs.push(Seg::new(10, price, None));

    if ready && tk.high > tk.low {
        const BAR: usize = 8;
        let pos = ((tk.price - tk.low) / (tk.high - tk.low)).clamp(0.0, 1.0);
        let dot = (pos * (BAR - 1) as f64).round() as usize;
        segs.push(Seg::new(
            8,
            vec![
                s(t!("24h "), muted),
                s(t!("H "), dim),
                s(fmt_price(tk.high, dec), fg),
                s(" ", muted),
                s("─".repeat(dot), th.text(th.faint)),
                s("●", th.strong(pcol)),
                s("─".repeat(BAR - 1 - dot), th.text(th.faint)),
                s(" ", muted),
                s(t!("L "), dim),
                s(fmt_price(tk.low, dec), fg),
            ],
            None,
        ));
    }

    if ready {
        segs.push(Seg::new(
            5,
            vec![
                s(t!("Vol "), muted),
                s(fmt_vol(tk.qvol), fg),
                s(" USDT", muted),
            ],
            None,
        ));
    }

    if let Some(fr) = tk.funding {
        let fcol = if fr >= 0.0 { th.up } else { th.down };
        let mut funding = vec![
            s(t!("Fund "), muted),
            s(
                format!(
                    "{}{:.4}%",
                    if fr >= 0.0 { "+" } else { "-" },
                    fr.abs() * 100.0
                ),
                th.text(fcol),
            ),
        ];
        if let Some(t) = tk.next_funding.filter(|t| *t > now) {
            funding.push(s(
                format!(" › {}", fmt_countdown(t - app.server_now(), HOUR_MS)),
                muted,
            ));
        }
        segs.push(Seg::new(4, funding, None));
    }

    if let Some(oi) = meta.open_interest {
        let mut oi_spans = vec![s("OI ", muted), s(fmt_vol(oi), fg)];
        if let Some(pct) = meta.oi_change_pct().filter(|p| p.abs() >= 0.01) {
            let c = if pct >= 0.0 { th.up } else { th.down };
            oi_spans.push(s(format!(" {}", fmt_pct(pct)), th.text(c)));
        }
        segs.push(Seg::new(3, oi_spans, None));
    }

    if let (Some(lr), Some(sr)) = (meta.long_ratio, meta.short_ratio) {
        segs.push(Seg::new(
            3,
            vec![
                s("L/S ", muted),
                s(format!("{:.0}", lr * 100.0), th.text(th.up)),
                s("/", muted),
                s(format!("{:.0}%", sr * 100.0), th.text(th.down)),
            ],
            None,
        ));
    }

    if let Some(basis) = ready.then(|| meta.basis_pct(tk.price)).flatten() {
        let bc = if basis >= 0.0 { th.up } else { th.down };
        segs.push(Seg::new(
            2,
            vec![s("Basis ", muted), s(fmt_pct(basis), th.text(bc))],
            None,
        ));
    }

    let (spans, _) = compose(&segs, left.width.saturating_sub(GAP));
    draw_line(f, spans, left);

    // Row 2: symbol chips + add button (left) and the 9 timeframes (right)
    let row1 = line_rect(area, 1);
    let tf_segs: Vec<Seg> = TIMEFRAMES
        .iter()
        .enumerate()
        .map(|(t, tf)| {
            let sel = t == app.timeframe;
            let style = if sel {
                th.tag(th.accent)
            } else {
                th.text(th.dim)
            };
            let prio = if sel {
                11
            } else if matches!(t, 1 | 2 | 3 | 5 | 6 | 7 | 8) {
                10
            } else {
                8
            };
            Seg::new(
                prio,
                vec![s(format!(" {} ", tf.label), style)],
                Some(Hit::Timeframe(t)),
            )
        })
        .collect();
    let tf_w = tf_segs.iter().map(Seg::w).sum::<u16>() + (tf_segs.len() as u16 - 1);
    let (chips_area, tf_area) = hsplit(row1, (tf_w + 2).min(pct(row1.width, 55)));

    let chips_w = chips_area.width.saturating_sub(1);
    let add_btn = Seg::new(
        9,
        vec![s(
            " + ",
            Style::new()
                .fg(th.accent)
                .bg(th.sel_bg)
                .add_modifier(Modifier::BOLD),
        )],
        Some(Hit::Search),
    );
    let mut chips: Option<Vec<Seg>> = None;
    for level in (0..=3).rev() {
        let mut segs: Vec<Seg> = (0..app.symbols.len())
            .map(|i| chip(app, th, i, level))
            .collect();
        segs.push(Seg::new(add_btn.prio, add_btn.spans.clone(), add_btn.hit));
        let w = segs.iter().map(Seg::w).sum::<u16>() + GAP * (segs.len() as u16 - 1);
        if w <= chips_w {
            chips = Some(segs);
            break;
        }
    }
    let segs = chips.unwrap_or_else(|| {
        let mut v: Vec<Seg> = (0..app.symbols.len())
            .map(|i| chip(app, th, i, 0))
            .collect();
        v.push(add_btn);
        v
    });
    let (spans, chip_hits) = compose(&segs, chips_w);
    draw_line(f, spans, chips_area);
    for (h, x, w) in chip_hits {
        hits.add(h, chips_area.x + x, chips_area.y, w);
    }

    let (spans, tf_hits) = compose_gap(&tf_segs, tf_area.width, 1);
    let used = spans_w(&spans);
    let tf_x = tf_area.x + tf_area.width - used;
    draw_line(f, spans, Rect::new(tf_x, tf_area.y, used, 1));
    for (h, x, w) in tf_hits {
        hits.add(h, tf_x + x, tf_area.y, w);
    }

    f.buffer_mut().set_string(
        area.x,
        area.y + 2,
        "─".repeat(area.width as usize),
        th.text(th.rule),
    );
}

fn chip(app: &App, th: &Theme, i: usize, level: u8) -> Seg {
    let info = app.info_at(i);
    let tk = &app.tickers[i];
    let sel = i == app.symbol;
    let prio = if sel { 11 } else { 10 };
    let base = if sel {
        Style::new().bg(th.sel_bg)
    } else {
        Style::new()
    };
    let mut label = base.fg(if sel { th.accent } else { th.dim });
    if sel {
        label = label.add_modifier(Modifier::BOLD);
    }
    let mut spans = vec![s(" ", base), s(info.label.clone(), label), s(" ", base)];

    if level >= 3 {
        let spark = sparkline(app, i);
        if !spark.is_empty() {
            let c = if tk.ready() && !tk.is_up() {
                th.down
            } else {
                th.up
            };
            spans.push(s(spark.iter().collect::<String>(), base.fg(c)));
            spans.push(s(" ", base));
        }
    }
    if level >= 1 {
        let price = if tk.ready() {
            fmt_price(tk.price, info.decimals)
        } else {
            "…".to_string()
        };
        spans.push(s(price, base.fg(th.fg)));
        spans.push(s(" ", base));
    }
    if level >= 2 && tk.ready() {
        let c = if tk.is_up() { th.up } else { th.down };
        spans.push(s(
            format!("{}{:.2}", arrow(tk.is_up()), tk.chg_pct.abs()),
            base.fg(c),
        ));
        spans.push(s(" ", base));
    }
    Seg::new(prio, spans, Some(Hit::Symbol(i)))
}

fn sparkline(app: &App, i: usize) -> Vec<char> {
    let n = SPARK_COLS * 4;
    let Some(series) = app.series(i, TF_1M) else {
        return Vec::new();
    };
    let closes: Vec<f64> = series
        .candles
        .iter()
        .rev()
        .take(n)
        .map(|c| c.close)
        .collect();
    if closes.len() < n {
        return Vec::new();
    }
    let groups: Vec<f64> = closes
        .chunks(4)
        .map(|ch| ch.iter().sum::<f64>() / ch.len() as f64)
        .rev()
        .collect();
    let lo = groups.iter().copied().fold(f64::MAX, f64::min);
    let hi = groups.iter().copied().fold(f64::MIN, f64::max);
    groups
        .iter()
        .map(|v| {
            let t = if hi > lo { (v - lo) / (hi - lo) } else { 0.5 };
            SPARK_BLOCKS[(t * (SPARK_BLOCKS.len() - 1) as f64).round() as usize]
        })
        .collect()
}

#[derive(Debug, PartialEq, Eq)]
enum Conn {
    Ws(u64),
    Rest,
    Offline,
    Connecting,
}

fn conn_state(app: &App, now: i64) -> Conn {
    let fresh = now - app.last_data < 5_000;
    if app.ws_online && fresh {
        Conn::Ws(app.latency_ms.unwrap_or(0))
    } else if fresh {
        Conn::Rest
    } else if app
        .last_error
        .as_ref()
        .is_some_and(|(_, t)| now - *t < 30_000)
    {
        Conn::Offline
    } else {
        Conn::Connecting
    }
}

pub(super) fn status_spans(app: &App, th: &Theme, now: i64) -> Vec<Span<'static>> {
    let dim = th.text(th.dim);
    match conn_state(app, now) {
        Conn::Ws(ms) => vec![s("●", th.strong(th.up)), s(format!(" WS {ms} ms"), dim)],
        Conn::Rest => vec![s("●", th.strong(th.accent)), s(" REST", dim)],
        Conn::Offline => vec![s("●", th.strong(th.down)), s(t!(" offline"), dim)],
        Conn::Connecting => vec![
            s(spinner(now), th.strong(th.accent)),
            s(t!(" connecting"), th.text(th.muted)),
        ],
    }
}
