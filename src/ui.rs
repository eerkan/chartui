//! Ekran düzeni: başlık (OI, L/S, Basis), tek/çoklu/MTF grafik, yan panel (emir defteri +
//! baskı + duvar + likidasyon + şerit), kısayol çubuğu ve etkileşimli pencereler
//! (arama, tarayıcı, portföy, alarm, R:R pozisyon, komut paleti, yardım).

use chrono::{Local, TimeZone};
use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Margin, Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::block::BorderType;
use ratatui::widgets::{Block, Clear, Paragraph, Wrap};

use crate::VERSION;
use crate::app::{
    App, ChartMode, LayoutMode, Level, MTF_TIMEFRAMES, Modal, OiPoint, Position as TradePos,
    SCANNER_TABS, ScannerTab, Severity, Side, SubPane, TF_1M, TIMEFRAMES, arrow, book_group_mult,
    fmt_countdown, fmt_pct, fmt_price, fmt_qty, fmt_vol, now_ms, sma_at,
};
use crate::chart::{self, CandleChart, ChartGeom};
use crate::indicators::{correlation, rsi, stoch_rsi};
use crate::num::is_pos;
use crate::strategy::{
    ALL_STRATEGIES, BacktestReport, StrategyId, compare_all_strategies, run_backtest,
};
use crate::theme::Theme;

/// Yan panelin hedef genişliği (sütun)
pub const PANEL_W: u16 = 40;
const PANEL_AUTO_W: u16 = 118;
const PANEL_MIN_W: u16 = 96;
const MIN_W: u16 = 56;
const MIN_H: u16 = 16;
const GAP: u16 = 2;
const SPARK_COLS: usize = 8;
const SPARK_BLOCKS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
const WHALE_USDT: f64 = 10_000.0;
const HOUR_MS: i64 = 3_600_000;

// ---- Tıklanabilir alanlar --------------------------------------------------------

/// Üst çubuktaki aç/kapa düğmesi.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Toggle {
    /// Hacim paneli
    Volume,
    /// Hareketli ortalamalar
    Ma,
    /// Yardımcı gösterge paneli
    SubPane,
    /// Çoklu grafik yerleşimi
    Layout,
    /// Tema
    Theme,
    /// Yan panel
    Panel,
}

/// Tıklanabilir arayüz öğesi.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    /// Sembol sekmesi (indeks)
    Symbol(usize),
    /// Periyot çipi (indeks)
    Timeframe(usize),
    /// Aç/kapa düğmesi
    Toggle(Toggle),
    /// Sembol arama düğmesi
    Search,
    /// Tarayıcı düğmesi
    Scanner,
    /// Alarm düğmesi
    Alert,
    /// Pozisyon düğmesi
    Position,
    /// Yardım düğmesi
    Help,
    /// Çıkış düğmesi
    Quit,
}

/// Son çizimde tıklanabilir alanların konumları.
#[derive(Clone, Debug, Default)]
pub struct HitAreas {
    items: Vec<(Hit, Rect)>,
    /// Grafiğin kapladığı alan
    pub chart: Rect,
    /// Son çizimin grafik geometrisi; alan çok küçükse `None`
    pub geom: Option<ChartGeom>,
}

impl HitAreas {
    pub(crate) fn add(&mut self, hit: Hit, x: u16, y: u16, w: u16) {
        if w > 0 {
            self.items.push((hit, Rect::new(x, y, w, 1)));
        }
    }

    pub(crate) fn add_rect(&mut self, hit: Hit, rect: Rect) {
        if !rect.is_empty() {
            self.items.push((hit, rect));
        }
    }

    /// Tüm tıklanabilir alanlar ve dikdörtgenleri.
    pub fn hits(&self) -> &[(Hit, Rect)] {
        &self.items
    }

    /// Verilen noktadaki tıklanabilir öğe; yoksa `None`.
    pub fn hit_at(&self, x: u16, y: u16) -> Option<Hit> {
        self.items
            .iter()
            .find(|(_, r)| r.height == 1 && r.contains(Position::new(x, y)))
            .or_else(|| {
                self.items
                    .iter()
                    .find(|(_, r)| r.contains(Position::new(x, y)))
            })
            .map(|(h, _)| *h)
    }
}

// ---- Satır kurma yardımcıları ------------------------------------------------------

struct Seg {
    prio: u8,
    spans: Vec<Span<'static>>,
    hit: Option<Hit>,
}

impl Seg {
    fn new(prio: u8, spans: Vec<Span<'static>>, hit: Option<Hit>) -> Self {
        Self { prio, spans, hit }
    }

    fn w(&self) -> u16 {
        spans_w(&self.spans)
    }
}

fn s(text: impl Into<String>, style: Style) -> Span<'static> {
    Span::styled(text.into(), style)
}

fn spans_w(spans: &[Span]) -> u16 {
    spans.iter().map(|s| s.width() as u16).sum()
}

fn compose_gap(segs: &[Seg], width: u16, gap_w: u16) -> (Vec<Span<'static>>, Vec<(Hit, u16, u16)>) {
    let mut order: Vec<usize> = (0..segs.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(segs[i].prio));

    let mut used = 0u16;
    let mut keep = vec![false; segs.len()];
    for i in order {
        let gap = if used > 0 { gap_w } else { 0 };
        if let Some(total) = used
            .checked_add(gap)
            .and_then(|u| u.checked_add(segs[i].w()))
            && total <= width
        {
            used = total;
            keep[i] = true;
        }
    }

    let mut spans = Vec::new();
    let mut hits = Vec::new();
    let mut x = 0u16;
    for (i, seg) in segs.iter().enumerate() {
        if !keep[i] {
            continue;
        }
        if x > 0 && gap_w > 0 {
            spans.push(Span::raw(" ".repeat(gap_w as usize)));
            x += gap_w;
        }
        if let Some(h) = seg.hit {
            hits.push((h, x, seg.w()));
        }
        spans.extend(seg.spans.iter().cloned());
        x += seg.w();
    }
    (spans, hits)
}

fn compose(segs: &[Seg], width: u16) -> (Vec<Span<'static>>, Vec<(Hit, u16, u16)>) {
    compose_gap(segs, width, GAP)
}

fn line_rect(area: Rect, n: u16) -> Rect {
    Rect::new(area.x, area.y + n, area.width, 1)
}

/// `w` genişliğinin yüzde `p`'si; çarpma `u32`'de yapılır ki geniş terminallerde taşmasın.
fn pct(w: u16, p: u16) -> u16 {
    (u32::from(w) * u32::from(p) / 100) as u16
}

fn hsplit(area: Rect, right_w: u16) -> (Rect, Rect) {
    let right_w = right_w.min(area.width);
    (
        Rect::new(area.x, area.y, area.width - right_w, area.height),
        Rect::new(area.x + area.width - right_w, area.y, right_w, area.height),
    )
}

fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let (w, h) = (w.min(area.width), h.min(area.height));
    Rect::new(
        area.x + (area.width - w) / 2,
        area.y + (area.height - h) / 2,
        w,
        h,
    )
}

fn draw_line(f: &mut Frame, spans: Vec<Span<'static>>, area: Rect) {
    if area.is_empty() {
        return;
    }
    f.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn draw_line_right(f: &mut Frame, spans: Vec<Span<'static>>, area: Rect) {
    if area.is_empty() {
        return;
    }
    f.render_widget(
        Paragraph::new(Line::from(spans)).alignment(Alignment::Right),
        area,
    );
}

fn paint(f: &mut Frame, rect: Rect, style: Style) {
    if rect.is_empty() {
        return;
    }
    let buf = f.buffer_mut();
    for pos in rect.positions() {
        if let Some(c) = buf.cell_mut(pos) {
            c.set_style(style);
        }
    }
}

fn pad(text: &str, w: u16) -> String {
    let len = text.chars().count();
    if len as u16 >= w {
        text.chars().take(w as usize).collect()
    } else {
        format!("{}{text}", " ".repeat(w as usize - len))
    }
}

fn spinner(now: i64) -> &'static str {
    SPINNER[(now.div_euclid(100) % SPINNER.len() as i64) as usize]
}

fn fmt_hms(ms: i64) -> String {
    Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|d| d.format("%H:%M:%S").to_string())
        .unwrap_or_default()
}

fn panel_is_on(app: &App, term_w: u16) -> bool {
    let auto_w = match app.view.layout {
        LayoutMode::Grid4 | LayoutMode::Mtf4 => 180,
        _ => PANEL_AUTO_W,
    };
    term_w >= PANEL_MIN_W && app.view.panel.unwrap_or(term_w >= auto_w)
}

// ---- Ana düzen -----------------------------------------------------------------------

/// Ekranın tamamını çizer ve tıklanabilir alanları döner.
pub fn draw(f: &mut Frame, app: &App, th: &Theme) -> HitAreas {
    let area = f.area();
    if th.bg != Color::Reset {
        paint(f, area, Style::new().bg(th.bg).fg(th.fg));
    }
    let mut hits = HitAreas::default();
    if area.width < MIN_W || area.height < MIN_H {
        render_too_small(f, area, th);
        return hits;
    }

    let footer_h = if area.height < 24 { 1 } else { 2 };
    let outer = if area.width >= 72 {
        area.inner(Margin::new(1, 0))
    } else {
        area
    };
    let outer = if area.height >= 30 {
        Rect::new(outer.x, outer.y + 1, outer.width, outer.height - 1)
    } else {
        outer
    };
    let rows = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(4),
        Constraint::Length(footer_h),
    ])
    .split(outer);

    render_header(f, app, th, rows[0], &mut hits);
    render_body(f, app, th, rows[1], &mut hits, area.width);
    render_footer(f, app, th, rows[2], &mut hits, area.width);

    match &app.modal {
        Modal::None => {}
        Modal::Help => render_help(f, area, th),
        Modal::Search { query, cursor } => render_search_modal(f, app, th, area, query, *cursor),
        Modal::Alert { input, selected } => render_alert_modal(f, app, th, area, input, *selected),
        Modal::Position {
            side,
            fields,
            active,
        } => render_position_modal(f, app, th, area, *side, fields, *active),
        Modal::Scanner { tab, cursor } => render_scanner_modal(f, app, th, area, *tab, *cursor),
        Modal::Portfolio { cursor } => render_portfolio_modal(f, app, th, area, *cursor),
        Modal::Command { input } => render_command_bar(f, th, rows[2], input),
        Modal::Backtest { strategy, matrix } => {
            render_backtest_modal(f, app, th, area, *strategy, *matrix);
        }
        Modal::Heatmap { cursor } => render_heatmap_modal(f, app, th, area, *cursor),
        Modal::Correlation => render_correlation_modal(f, app, th, area),
        Modal::Exchanges => render_exchanges_modal(f, app, th, area),
        Modal::DepthChart => render_depth_modal(f, app, th, area),
        Modal::FundingHist => render_funding_modal(f, app, th, area),
        Modal::Radar { cursor } => render_radar_modal(f, app, th, area, *cursor),
        Modal::Paper {
            tab,
            side,
            fields,
            active,
            cursor,
        } => render_paper_modal(f, app, th, area, *tab, *side, fields, *active, *cursor),
        Modal::IndSettings { fields, active } => {
            render_ind_settings_modal(f, th, area, fields, *active);
        }
    }
    hits
}

fn render_body(f: &mut Frame, app: &App, th: &Theme, area: Rect, hits: &mut HitAreas, term_w: u16) {
    let panel_on = panel_is_on(app, term_w);
    if panel_on {
        let panel_w = PANEL_W.min(pct(area.width, 30)).max(30);
        let cols = Layout::horizontal([
            Constraint::Min(40),
            Constraint::Length(1),
            Constraint::Length(panel_w),
        ])
        .split(area);
        {
            let buf = f.buffer_mut();
            for y in cols[1].y..cols[1].bottom() {
                buf.set_string(cols[1].x, y, "│", th.text(th.rule));
            }
        }
        render_charts_area(f, app, th, cols[0], hits);
        render_panel(f, app, th, cols[2]);
    } else {
        render_charts_area(f, app, th, area, hits);
    }
}

fn render_charts_area(f: &mut Frame, app: &App, th: &Theme, area: Rect, hits: &mut HitAreas) {
    let effective = match app.view.layout {
        LayoutMode::Mtf4 if area.width >= 80 && area.height >= 24 => LayoutMode::Mtf4,
        LayoutMode::Grid4 if area.width >= 80 && area.height >= 24 && app.symbols.len() >= 2 => {
            if app.symbols.len() >= 3 {
                LayoutMode::Grid4
            } else {
                LayoutMode::Split2
            }
        }
        LayoutMode::Split2 if area.width >= 76 && app.symbols.len() >= 2 => LayoutMode::Split2,
        _ => LayoutMode::Single,
    };

    match effective {
        LayoutMode::Single => render_chart(f, app, th, area, hits),
        LayoutMode::Split2 => {
            let syms = app.visible_symbols(2);
            let cols = Layout::horizontal([
                Constraint::Percentage(50),
                Constraint::Length(1),
                Constraint::Percentage(50),
            ])
            .split(area);
            {
                let buf = f.buffer_mut();
                for y in cols[1].y..cols[1].bottom() {
                    buf.set_string(cols[1].x, y, "│", th.text(th.rule));
                }
            }
            render_pane(
                f,
                app,
                th,
                syms[0],
                app.timeframe,
                cols[0],
                true,
                Hit::Symbol(syms[0]),
                hits,
            );
            if let Some(&s1) = syms.get(1) {
                render_pane(
                    f,
                    app,
                    th,
                    s1,
                    app.timeframe,
                    cols[2],
                    false,
                    Hit::Symbol(s1),
                    hits,
                );
            }
        }
        LayoutMode::Grid4 => {
            let syms = app.visible_symbols(4);
            let cells: Vec<(usize, usize, bool, Hit)> = syms
                .into_iter()
                .map(|sym| (sym, app.timeframe, sym == app.symbol, Hit::Symbol(sym)))
                .collect();
            render_2x2(f, app, th, area, &cells, hits);
        }
        LayoutMode::Mtf4 => {
            // Aynı sembolün 4 zaman dilimi: 4h, 1h, 15m, 1m
            let cells: Vec<(usize, usize, bool, Hit)> = MTF_TIMEFRAMES
                .iter()
                .map(|&tf| (app.symbol, tf, tf == app.timeframe, Hit::Timeframe(tf)))
                .collect();
            render_2x2(f, app, th, area, &cells, hits);
        }
    }
}

fn render_2x2(
    f: &mut Frame,
    app: &App,
    th: &Theme,
    area: Rect,
    cells: &[(usize, usize, bool, Hit)],
    hits: &mut HitAreas,
) {
    let rows = Layout::vertical([
        Constraint::Percentage(50),
        Constraint::Length(1),
        Constraint::Percentage(50),
    ])
    .split(area);
    f.buffer_mut().set_string(
        rows[1].x,
        rows[1].y,
        "─".repeat(rows[1].width as usize),
        th.text(th.rule),
    );
    for (r_idx, row_rect) in [rows[0], rows[2]].into_iter().enumerate() {
        let cols = Layout::horizontal([
            Constraint::Percentage(50),
            Constraint::Length(1),
            Constraint::Percentage(50),
        ])
        .split(row_rect);
        {
            let buf = f.buffer_mut();
            for y in cols[1].y..cols[1].bottom() {
                buf.set_string(cols[1].x, y, "│", th.text(th.rule));
            }
        }
        for (c_idx, rect) in [cols[0], cols[2]].into_iter().enumerate() {
            if let Some(&(sym, tf, active, click_hit)) = cells.get(r_idx * 2 + c_idx) {
                render_pane(f, app, th, sym, tf, rect, active, click_hit, hits);
            }
        }
    }
    if let Some(c) = f
        .buffer_mut()
        .cell_mut(Position::new(area.x + area.width / 2, rows[1].y))
    {
        c.set_symbol("┼");
        c.set_style(th.text(th.rule));
    }
}

#[allow(clippy::too_many_arguments)]
fn render_pane(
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
    draw_line(f, hdr, rows[0]);

    let chart_area = rows[1];
    if active {
        hits.chart = chart_area;
    } else {
        hits.add_rect(click_hit, area);
    }

    let series = app.series(sym, tf);
    let candles: &[crate::app::Candle] = series.map_or(&[], |s| s.candles.as_slice());
    let loaded = series.is_some_and(|s| s.loaded) || candles.len() >= 3;
    let mut view = app.view.clone();
    if chart_area.height < 22 {
        view.sub_pane = SubPane::None;
    }
    let geom = chart::geom(chart_area, candles.len(), &view);
    if let (Some(g), true) = (geom, loaded) {
        let (lo, hi) = chart::price_range(candles, g.start, g.n);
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
        let last = tk
            .ready()
            .then_some((tk.price, tk.tick >= 0))
            .filter(|(p, _)| *p > lo && *p < hi);
        let hi24 = tk.ready().then_some(tk.high).filter(|h| *h > 0.0);
        let lo24 = tk.ready().then_some(tk.low).filter(|l| *l > 0.0);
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
        // OI geçmişi yalnızca seçili sembol için çekilir
        let empty_oi: [OiPoint; 0] = [];
        let oi_hist: &[OiPoint] = match (active, view.sub_pane, app.meta.get(sym)) {
            (true, SubPane::Oi, Some(m)) if !m.oi_hist.is_empty() => &m.oi_hist,
            _ => &empty_oi,
        };
        f.render_widget(
            CandleChart {
                candles,
                geom: g,
                hover,
                theme: th,
                decimals: info.decimals,
                tf_ms: tf_info.ms,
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
                ruler: if active { app.view.ruler } else { None },
            },
            chart_area,
        );
    } else {
        let msg = format!(
            "{} {} · {} yükleniyor…",
            spinner(now_ms()),
            info.label,
            tf_info.label
        );
        let rect = centered(
            chart_area,
            (msg.chars().count() as u16 + 2).min(chart_area.width),
            1,
        );
        draw_line(f, vec![s(msg, th.text(th.muted))], rect);
    }
}

fn render_too_small(f: &mut Frame, area: Rect, th: &Theme) {
    if area.is_empty() {
        return;
    }
    let msg = format!("Terminal çok küçük · en az {MIN_W}×{MIN_H}");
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

// ---- Başlık --------------------------------------------------------------------------

fn render_header(f: &mut Frame, app: &App, th: &Theme, area: Rect, hits: &mut HitAreas) {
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
            s("tui-btc", th.strong(th.fg)),
        ],
        None,
    ));
    segs.push(Seg::new(
        7,
        vec![
            s(format!("{}/USDT", info.label), th.strong(th.fg)),
            s("  Sürekli", muted),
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
                s("24s ", muted),
                s("Y ", dim),
                s(fmt_price(tk.high, dec), fg),
                s(" ", muted),
                s("─".repeat(dot), th.text(th.faint)),
                s("●", th.strong(pcol)),
                s("─".repeat(BAR - 1 - dot), th.text(th.faint)),
                s(" ", muted),
                s("D ", dim),
                s(fmt_price(tk.low, dec), fg),
            ],
            None,
        ));
    }

    if ready {
        segs.push(Seg::new(
            5,
            vec![
                s("Hacim ", muted),
                s(fmt_vol(tk.qvol), fg),
                s(" USDT", muted),
            ],
            None,
        ));
    }

    if let Some(fr) = tk.funding {
        let fcol = if fr >= 0.0 { th.up } else { th.down };
        let mut funding = vec![
            s("Fon ", muted),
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

    // 2. satır: sembol sekmeleri + ekle düğmesi (solda) ve 9 periyot (sağda)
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

fn status_spans(app: &App, th: &Theme, now: i64) -> Vec<Span<'static>> {
    let dim = th.text(th.dim);
    match conn_state(app, now) {
        Conn::Ws(ms) => vec![s("●", th.strong(th.up)), s(format!(" WS {ms} ms"), dim)],
        Conn::Rest => vec![s("●", th.strong(th.accent)), s(" REST", dim)],
        Conn::Offline => vec![s("●", th.strong(th.down)), s(" çevrimdışı", dim)],
        Conn::Connecting => vec![
            s(spinner(now), th.strong(th.accent)),
            s(" bağlanıyor", th.text(th.muted)),
        ],
    }
}

// ---- Grafik ----------------------------------------------------------------------------

fn render_chart(f: &mut Frame, app: &App, th: &Theme, area: Rect, hits: &mut HitAreas) {
    let series = app.cur();
    let candles = &series.candles;
    let tf = app.tf();
    let info = app.info();

    let legend_h = if area.height >= 34 {
        2
    } else {
        u16::from(area.height >= 20)
    };
    let rows = Layout::vertical([Constraint::Length(legend_h), Constraint::Min(4)]).split(area);
    let chart_area = rows[1];
    hits.chart = chart_area;

    let geom = chart::geom(chart_area, candles.len(), &app.view);
    if legend_h > 0 {
        render_legend(f, app, th, rows[0], geom);
    }

    let show = series.loaded || candles.len() >= 3;
    match (geom, show) {
        (Some(g), true) => {
            let (lo, hi) = chart::price_range(candles, g.start, g.n);
            let g = ChartGeom { lo, hi, ..g };
            hits.geom = Some(g);
            let hover = app
                .view
                .hover
                .filter(|&(x, y)| g.plot.contains(Position::new(x, y)));
            let tk = app.ticker();
            let last = tk
                .ready()
                .then_some((tk.price, tk.tick >= 0))
                .filter(|(p, _)| *p > lo && *p < hi);
            let hi24 = tk.ready().then_some(tk.high).filter(|h| *h > 0.0);
            let lo24 = tk.ready().then_some(tk.low).filter(|l| *l > 0.0);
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
                .filter(|t| t.symbol == info.pair && t.tf == app.timeframe)
                .cloned()
                .collect();
            let paper: Vec<_> = app
                .paper
                .positions
                .iter()
                .filter(|p| p.symbol == info.pair)
                .cloned()
                .collect();
            let empty_oi: [OiPoint; 0] = [];
            let oi_hist: &[OiPoint] = match app.meta() {
                m if app.view.sub_pane == SubPane::Oi && !m.oi_hist.is_empty() => &m.oi_hist,
                _ => &empty_oi,
            };
            f.render_widget(
                CandleChart {
                    candles,
                    geom: g,
                    hover,
                    theme: th,
                    decimals: info.decimals,
                    tf_ms: tf.ms,
                    mode: app.view.chart_mode,
                    indicators: app.indicators,
                    ma: app.view.show_ma,
                    ema: app.view.show_ema,
                    bb: app.view.show_bb,
                    vwap: app.view.show_vwap,
                    vpvr: app.view.show_vpvr,
                    fib: app.view.show_fib,
                    supertrend: app.view.show_supertrend,
                    show_div: app.view.show_div,
                    backtest: app.view.backtest_overlay,
                    ichimoku: app.view.show_ichimoku,
                    structure: app.view.show_structure,
                    sessions: app.view.show_sessions,
                    liq: app.view.show_liq,
                    sub_pane: app.view.sub_pane,
                    paper_positions: &paper,
                    oi_hist,
                    last,
                    hi24,
                    lo24,
                    alerts: &sym_alerts,
                    position: app.position_for(&info.pair),
                    hlines: &sym_hlines,
                    trendlines: &sym_tls,
                    pending_trend: app.pending_trend,
                    ruler: app.view.ruler,
                },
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
        vec![Line::from(s("Grafik için yer yetersiz", th.text(th.muted)))]
    } else if let Some(e) = &series.error {
        vec![
            Line::from(vec![
                s(name, th.strong(th.down)),
                s("  verisi alınamadı", th.text(th.down)),
            ]),
            Line::from(vec![
                s(e.replace('\n', " "), th.text(th.muted)),
                s("  ·  otomatik yeniden deneniyor", th.text(th.faint)),
            ]),
        ]
    } else {
        vec![Line::from(vec![
            s(format!("{}  ", spinner(now_ms())), th.strong(th.accent)),
            s(name, th.text(th.muted)),
            s("  verisi yükleniyor", th.text(th.muted)),
        ])]
    };
    let w = lines.iter().map(|l| l.width() as u16).max().unwrap_or(4);
    let rect = centered(area, w.clamp(4, area.width), lines.len() as u16);
    f.render_widget(Clear, rect);
    f.render_widget(Paragraph::new(lines).alignment(Alignment::Center), rect);
}

fn render_legend(f: &mut Frame, app: &App, th: &Theme, area: Rect, geom: Option<ChartGeom>) {
    let series = app.cur();
    let candles = &series.candles;
    if candles.is_empty() {
        return;
    }
    let tf = app.tf();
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

    let mut left = vec![
        s(app.info().pair.clone(), th.strong(th.fg)),
        s(" · ", muted),
        s(tf.label, th.strong(th.accent)),
    ];
    if app.view.chart_mode != ChartMode::Candles {
        left.push(s(
            format!(" [{}]", app.view.chart_mode.label()),
            th.text(th.accent),
        ));
    }
    if app.view.log_scale {
        left.push(s(" [LOG]", th.text(th.accent)));
    }
    if app.view.offset > 0 {
        left.push(s(" [GEÇMİŞ]", th.strong(th.accent)));
    }
    if hovered {
        left.push(s(
            format!(" · {}", chart::fmt_time_tag(c.open_time, tf.ms)),
            th.strong(th.crosshair),
        ));
    }
    left.extend([
        s("   O ", muted),
        s(fmt_price(c.open, dec), fg),
        s("  H ", muted),
        s(fmt_price(c.high, dec), fg),
        s("  L ", muted),
        s(fmt_price(c.low, dec), fg),
        s("  C ", muted),
        s(fmt_price(c.close, dec), th.strong(col)),
        s(format!("  {}", fmt_pct(change)), th.text(col)),
    ]);

    let mut right = Vec::new();
    if let (Some(pos), true) = (app.position_for(&app.info().pair), app.ticker().ready()) {
        let pnl = pos.pnl(app.ticker().price);
        let roe = pos.roe_pct(app.ticker().price);
        let pc = if pnl >= 0.0 { th.up } else { th.down };
        let sign = if pnl >= 0.0 { "+" } else { "-" };
        right.extend([
            s(
                format!("{} {:.0}x ", pos.side.label(), pos.leverage),
                th.strong(if pos.side == Side::Long {
                    th.up
                } else {
                    th.down
                }),
            ),
            s(
                format!("{sign}${} ({})   ", fmt_vol(pnl.abs()), fmt_pct(roe)),
                th.strong(pc),
            ),
        ]);
    }
    right.extend([
        s("kapanış ", muted),
        s(fmt_countdown(app.countdown_ms(), tf.ms), th.strong(th.fg)),
        s("   ", muted),
        s(format!("{} mum", candles.len()), muted),
    ]);
    let right_w = (spans_w(&right) + GAP).min(pct(area.width, 40));
    let (l, r) = hsplit(area, right_w);
    draw_line(f, left, l);
    draw_line_right(f, right, r);

    if area.height >= 2 {
        let mut row2 = Vec::new();
        if !hovered {
            row2.push(s(
                format!("{}   ", chart::fmt_time_tag(c.open_time, tf.ms)),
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
            row2.push(s("YAP ", th.text(th.fg)));
        }
        if app.view.show_sessions {
            row2.push(s("OTU ", th.text(th.sessions[2])));
        }
        if app.view.show_liq {
            row2.push(s("LİK ", th.text(th.down)));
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
        row2.push(s("Hacim ", muted));
        row2.push(s(format!("{} {}", fmt_vol(c.volume), app.info().label), fg));

        // Sağda konum/akış özeti: Top Trader L/S ve Taker alış/satış oranı.
        // Başlık satırı tipik genişliklerde dolu olduğundan bu ölçütler burada gösterilir.
        let meta = app.meta();
        let mut flow = Vec::new();
        if let (Some(lr), Some(sr)) = (meta.long_ratio, meta.short_ratio) {
            flow.push(s("L/S ", muted));
            flow.push(s(format!("{:.0}", lr * 100.0), th.text(th.up)));
            flow.push(s("/", muted));
            flow.push(s(format!("{:.0}%", sr * 100.0), th.text(th.down)));
            flow.push(s("   ", muted));
        }
        if let (Some(lr), Some(sr)) = (meta.top_long_ratio, meta.top_short_ratio) {
            flow.push(s("Top ", muted));
            flow.push(s(format!("{:.0}", lr * 100.0), th.text(th.up)));
            flow.push(s("/", muted));
            flow.push(s(format!("{:.0}%", sr * 100.0), th.text(th.down)));
            flow.push(s("   ", muted));
        }
        if let Some(r) = meta.taker_buy_sell {
            let c = if r >= 1.0 { th.up } else { th.down };
            flow.push(s("Taker ", muted));
            flow.push(s(format!("{r:.2}x"), th.text(c)));
        }
        let row = line_rect(area, 1);
        let flow_w = spans_w(&flow).min(pct(area.width, 40));
        let (l, r) = hsplit(row, flow_w);
        draw_line(f, row2, l);
        draw_line_right(f, flow, r);
    }
}

// ---- Yan panel ---------------------------------------------------------------------------

struct Cols {
    x: u16,
    c1: u16,
    c2: u16,
    c3: u16,
}

impl Cols {
    fn new(x: u16, w: u16) -> Self {
        Self {
            x,
            c1: x + pct(w, 32),
            c2: x + pct(w, 66),
            c3: x + w,
        }
    }

    fn row(
        &self,
        a: &str,
        b: &str,
        c: &str,
        sa: Style,
        sb: Style,
        sc: Style,
    ) -> Vec<Span<'static>> {
        vec![
            s(pad(a, self.c1 - self.x), sa),
            s(pad(b, self.c2 - self.c1), sb),
            s(pad(c, self.c3 - self.c2), sc),
        ]
    }
}

fn cumulative(levels: &[&Level]) -> Vec<f64> {
    let mut sum = 0.0;
    levels
        .iter()
        .map(|l| {
            sum += l.qty;
            sum
        })
        .collect()
}

fn bar_rect(right: u16, y: u16, frac: f64, max_w: u16) -> Rect {
    let len = (frac.clamp(0.0, 1.0) * max_w as f64).round() as u16;
    Rect::new(right - len, y, len, 1)
}

fn render_panel(f: &mut Frame, app: &App, th: &Theme, area: Rect) {
    let x = area.x + 1;
    let w = area.width.saturating_sub(2);
    if w < 26 || area.height < 12 {
        return;
    }
    let cols = Cols::new(x, w);
    let dec = app.decimals();
    let muted = th.text(th.muted);
    let dim = th.text(th.dim);
    let fg = th.text(th.fg);
    let title = |f: &mut Frame, y: u16, text: &str| {
        f.render_widget(
            Paragraph::new(s(text, muted)).alignment(Alignment::Center),
            Rect::new(x, y, w, 1),
        );
    };
    let line = |f: &mut Frame, y: u16, spans: Vec<Span<'static>>| {
        f.render_widget(Paragraph::new(Line::from(spans)), Rect::new(x, y, w, 1));
    };

    let book = app.book();
    let has_imb = book.ready() && area.height >= 16;
    let overhead = 7 + u16::from(has_imb);
    let avail = area.height.saturating_sub(overhead);
    let tape_rows = (avail / 4).clamp(4, 14).min(avail.saturating_sub(8));
    let levels = ((avail - tape_rows) / 2).clamp(3, 20);
    let mut y = area.y;

    let mult = book_group_mult(app.view.book_group);
    let ob_title = if mult > 1 {
        format!("EMİR DEFTERİ [×{mult}]")
    } else {
        "EMİR DEFTERİ".to_string()
    };
    title(f, y, &ob_title);
    y += 1;

    if has_imb && let Some((ratio, _, _)) = book.imbalance(levels as usize) {
        let pct_b = (ratio * 100.0).round() as u16;
        let pct_a = 100u16.saturating_sub(pct_b);
        let lbl_l = format!("A {pct_b:2}% ");
        let lbl_r = format!(" {pct_a:2}% S");
        let bar_w = w.saturating_sub((lbl_l.len() + lbl_r.len()) as u16).max(4);
        let b_cols = ((bar_w as f64) * ratio).round().clamp(0.0, bar_w as f64) as u16;
        let a_cols = bar_w.saturating_sub(b_cols);
        line(
            f,
            y,
            vec![
                s(lbl_l, th.strong(th.up)),
                s("█".repeat(b_cols as usize), th.text(th.up)),
                s("█".repeat(a_cols as usize), th.text(th.down)),
                s(lbl_r, th.strong(th.down)),
            ],
        );
        y += 1;
    }

    line(
        f,
        y,
        cols.row("Fiyat", "Miktar", "Toplam", muted, muted, muted),
    );
    y += 1;

    if book.ready() {
        let (agg_bids, agg_asks) = book.aggregated(dec, app.view.book_group);
        let asks: Vec<&Level> = agg_asks.iter().take(levels as usize).collect();
        let bids: Vec<&Level> = agg_bids.iter().take(levels as usize).collect();
        let ask_cum = cumulative(&asks);
        let bid_cum = cumulative(&bids);
        let max_cum = ask_cum
            .last()
            .copied()
            .unwrap_or(0.0)
            .max(bid_cum.last().copied().unwrap_or(0.0))
            .max(f64::EPSILON);

        let ask_avg = if asks.is_empty() {
            f64::MAX
        } else {
            ask_cum.last().copied().unwrap_or(0.0) / asks.len() as f64
        };
        let bid_avg = if bids.is_empty() {
            f64::MAX
        } else {
            bid_cum.last().copied().unwrap_or(0.0) / bids.len() as f64
        };

        for (k, l) in asks.iter().enumerate().rev() {
            let wall = l.qty >= ask_avg * 3.0;
            paint(
                f,
                bar_rect(cols.c3, y, ask_cum[k] / max_cum, w),
                Style::new().bg(th.down_vol),
            );
            let qty_txt = if wall {
                format!("◆ {}", fmt_qty(l.qty))
            } else {
                fmt_qty(l.qty)
            };
            line(
                f,
                y,
                cols.row(
                    &fmt_price(l.price, dec),
                    &qty_txt,
                    &fmt_qty(ask_cum[k]),
                    if wall {
                        th.strong(th.down)
                    } else {
                        th.text(th.down)
                    },
                    if wall { th.strong(th.accent) } else { fg },
                    dim,
                ),
            );
            y += 1;
        }

        if let (Some(bid), Some(ask)) = (book.best_bid(), book.best_ask()) {
            let spread = ask.price - bid.price;
            let bps = if ask.price > 0.0 {
                spread / ask.price * 10_000.0
            } else {
                0.0
            };
            line(
                f,
                y,
                vec![
                    s(fmt_price(bid.price, dec), th.strong(th.up)),
                    s(" / ", muted),
                    s(fmt_price(ask.price, dec), th.strong(th.down)),
                    s(
                        format!(" · {} ({bps:.2} bp)", fmt_price(spread, dec)),
                        muted,
                    ),
                ],
            );
        }
        y += 1;

        for (k, l) in bids.iter().enumerate() {
            let wall = l.qty >= bid_avg * 3.0;
            paint(
                f,
                bar_rect(cols.c3, y, bid_cum[k] / max_cum, w),
                Style::new().bg(th.up_vol),
            );
            let qty_txt = if wall {
                format!("◆ {}", fmt_qty(l.qty))
            } else {
                fmt_qty(l.qty)
            };
            line(
                f,
                y,
                cols.row(
                    &fmt_price(l.price, dec),
                    &qty_txt,
                    &fmt_qty(bid_cum[k]),
                    if wall {
                        th.strong(th.up)
                    } else {
                        th.text(th.up)
                    },
                    if wall { th.strong(th.accent) } else { fg },
                    dim,
                ),
            );
            y += 1;
        }
        y += 1;
    } else {
        line(f, y, vec![s("Emir defteri bekleniyor…", muted)]);
        y += levels * 2 + 3;
    }

    if y + 2 > area.bottom() {
        return;
    }
    title(f, y, "SON İŞLEMLER");
    y += 1;
    let tw = (cols.c1 - x) as usize;
    line(
        f,
        y,
        vec![
            s(format!("{:<w$}", "Zaman", w = tw), muted),
            s(pad("Fiyat", cols.c2 - cols.c1), muted),
            s(pad("Miktar", cols.c3 - cols.c2), muted),
        ],
    );
    y += 1;

    let mut used_rows = 0usize;
    for liq in app.liquidations().iter().take(2) {
        if y >= area.bottom() || used_rows >= tape_rows as usize {
            break;
        }
        let col = if liq.sell { th.down } else { th.up };
        let tag_txt = if liq.sell { "LİK L" } else { "LİK S" };
        line(
            f,
            y,
            vec![
                s(format!("{tag_txt:<tw$}"), th.strong(th.accent)),
                s(
                    pad(&fmt_price(liq.price, dec), cols.c2 - cols.c1),
                    th.strong(col),
                ),
                s(
                    pad(&format!("${}", fmt_vol(liq.quote_qty)), cols.c3 - cols.c2),
                    th.strong(th.accent),
                ),
            ],
        );
        y += 1;
        used_rows += 1;
    }

    let tape = app.tape();
    if tape.is_empty() && used_rows == 0 {
        line(f, y, vec![s("İşlemler bekleniyor…", muted)]);
        return;
    }
    let remain = (tape_rows as usize).saturating_sub(used_rows);
    for (k, t) in tape.iter().take(remain).enumerate() {
        if y >= area.bottom() {
            break;
        }
        let color = if t.sell { th.down } else { th.up };
        let whale = t.quote_qty >= WHALE_USDT;
        let mut price_style = th.text(color);
        if whale || k == 0 {
            price_style = price_style.add_modifier(Modifier::BOLD);
        }
        let price = format!("{} {}", fmt_price(t.price, dec), arrow(!t.sell));
        let qty = if whale {
            format!("{} ■", fmt_qty(t.qty))
        } else {
            fmt_qty(t.qty)
        };
        line(
            f,
            y,
            vec![
                s(format!("{:<w$}", fmt_hms(t.ts), w = tw), muted),
                s(pad(&price, cols.c2 - cols.c1), price_style),
                s(
                    pad(&qty, cols.c3 - cols.c2),
                    if whale { th.strong(th.accent) } else { fg },
                ),
            ],
        );
        y += 1;
    }
}

// ---- Kısayol çubuğu ----------------------------------------------------------------------

fn render_footer(
    f: &mut Frame,
    app: &App,
    th: &Theme,
    area: Rect,
    hits: &mut HitAreas,
    term_w: u16,
) {
    let now = now_ms();
    let bar = line_rect(area, 0);
    paint(f, bar, Style::new().bg(th.bar_bg));
    let on_bar = Style::new().bg(th.bar_bg);
    let key = |k: &str| {
        s(
            format!(" {k} "),
            Style::new()
                .fg(th.fg)
                .bg(th.key_bg)
                .add_modifier(Modifier::BOLD),
        )
    };
    let lbl = |t: &str| s(format!(" {t}"), on_bar.fg(th.dim));
    let panel_on = panel_is_on(app, term_w);
    let toggle = |prio: u8, t: Toggle, k: &str, name: &str, on: bool| {
        Seg::new(
            prio,
            vec![
                key(k),
                lbl(name),
                s(
                    if on { " ●" } else { " ○" },
                    on_bar.fg(if on { th.accent } else { th.muted }),
                ),
            ],
            Some(Hit::Toggle(t)),
        )
    };
    let sub_name = if app.view.sub_pane == SubPane::None {
        "alt"
    } else {
        app.view.sub_pane.label()
    };
    let segs = vec![
        Seg::new(10, vec![key("/"), lbl("ara")], Some(Hit::Search)),
        Seg::new(9, vec![key("S"), lbl("tara")], Some(Hit::Scanner)),
        Seg::new(8, vec![key("↑↓"), lbl("sembol")], None),
        Seg::new(8, vec![key("←→"), lbl("periyot")], None),
        toggle(6, Toggle::Volume, "v", "hacim", app.view.show_volume),
        toggle(6, Toggle::Ma, "a", "MA", app.view.show_ma),
        toggle(
            6,
            Toggle::SubPane,
            "i",
            sub_name,
            app.view.sub_pane != SubPane::None,
        ),
        toggle(
            7,
            Toggle::Layout,
            "w",
            app.view.layout.label(),
            app.view.layout != LayoutMode::Single,
        ),
        toggle(6, Toggle::Panel, "p", "panel", panel_on),
        Seg::new(
            5,
            vec![key("t"), lbl("tema")],
            Some(Hit::Toggle(Toggle::Theme)),
        ),
        Seg::new(5, vec![key("A"), lbl("alarm")], Some(Hit::Alert)),
        Seg::new(4, vec![key("P"), lbl("poz")], Some(Hit::Position)),
        Seg::new(4, vec![key(":"), lbl("komut")], None),
        Seg::new(8, vec![key("?"), lbl("yardım")], Some(Hit::Help)),
        Seg::new(9, vec![key("q"), lbl("çıkış")], Some(Hit::Quit)),
    ];
    let (spans, hit_list) = compose(&segs, bar.width.saturating_sub(1));
    draw_line(f, spans, bar);
    for (h, x, w) in hit_list {
        hits.add(h, bar.x + x, bar.y, w);
    }

    if area.height < 2 {
        return;
    }
    let r2 = line_rect(area, 1);
    let mut left = status_spans(app, th, now);
    // Sürüm bu satırda her boyutta görünür; çok dar terminalde satırın sonundan tema adı kırpılır
    left.push(s(
        format!("   Binance USDT-M · v{VERSION} · {}", th.id.name()),
        th.text(th.faint),
    ));
    let left_w = spans_w(&left);
    let right: Vec<Span> = if let Some(t) = app.active_toast() {
        let style = match t.severity {
            Severity::Error => th.text(th.down),
            Severity::Info => th.text(th.accent),
        };
        vec![s("● ", style), s(t.msg.clone(), style)]
    } else {
        let active_alerts = app.alerts.iter().filter(|a| !a.triggered).count();
        let extra = if active_alerts > 0 {
            format!(" · ⚑ {active_alerts} alarm")
        } else {
            String::new()
        };
        vec![s(
            format!(
                "{} · {} · {} mum{extra}",
                app.info().pair,
                app.tf().label,
                app.total()
            ),
            th.text(th.faint),
        )]
    };
    let right_w = (spans_w(&right) + GAP).min(r2.width.saturating_sub(left_w + GAP));
    let (l, r) = hsplit(r2, right_w);
    draw_line(f, left, l);
    draw_line_right(f, right, r);
}

// ---- Ortak pencere yardımcıları ----------------------------------------------------------

fn dim_background(f: &mut Frame, area: Rect, popup: Rect, th: &Theme) {
    let buf = f.buffer_mut();
    for pos in area.positions() {
        if !popup.contains(pos)
            && let Some(c) = buf.cell_mut(pos)
        {
            c.set_fg(th.faint);
            c.set_bg(th.bg);
        }
    }
}

fn modal_block<'a>(title: &'a str, th: &Theme) -> Block<'a> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(th.text(th.accent))
        .title(
            Line::from(s(format!(" {title} "), th.strong(th.accent))).alignment(Alignment::Center),
        )
        .style(Style::new().fg(th.fg).bg(th.bg))
}

// ---- Komut Paleti (:) --------------------------------------------------------------------

fn render_command_bar(f: &mut Frame, th: &Theme, footer_area: Rect, input: &str) {
    let bar = line_rect(footer_area, 0);
    f.render_widget(Clear, bar);
    paint(f, bar, Style::new().bg(th.sel_bg));
    let hint = ":add :rm :tf :theme :split :scan :portfolio :depth :funding :radar :ichi :ws :alert :export :clear :q";
    let (l, r) = hsplit(bar, (hint.len() as u16 + 2).min(bar.width / 2));
    draw_line(
        f,
        vec![
            s(
                " : ",
                Style::new()
                    .fg(th.accent)
                    .bg(th.sel_bg)
                    .add_modifier(Modifier::BOLD),
            ),
            s(
                input.to_string(),
                Style::new()
                    .fg(th.fg)
                    .bg(th.sel_bg)
                    .add_modifier(Modifier::BOLD),
            ),
            s("_", Style::new().fg(th.accent).bg(th.sel_bg)),
        ],
        l,
    );
    draw_line_right(f, vec![s(hint, Style::new().fg(th.muted).bg(th.sel_bg))], r);
}

// ---- Piyasa Tarayıcı (S) -----------------------------------------------------------------

fn render_scanner_modal(
    f: &mut Frame,
    app: &App,
    th: &Theme,
    area: Rect,
    tab: ScannerTab,
    cursor: usize,
) {
    let w = 78.min(area.width.saturating_sub(4));
    let h = 22.min(area.height.saturating_sub(2));
    let popup = centered(area, w, h);
    if popup.is_empty() {
        return;
    }
    dim_background(f, area, popup, th);
    f.render_widget(Clear, popup);

    let title = format!("Piyasa Tarayıcı ({} sözleşme)", app.scanner.len());
    let block = modal_block(&title, th);
    let inner = block.inner(popup).inner(Margin::new(2, 1));
    f.render_widget(block, popup);
    if inner.height < 5 || inner.width < 30 {
        return;
    }

    let rows = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .split(inner);

    let mut tabs = Vec::new();
    for (k, t) in SCANNER_TABS.iter().enumerate() {
        let st = if *t == tab {
            th.tag(th.accent)
        } else {
            th.text(th.dim)
        };
        tabs.push(s(format!(" {}: {} ", k + 1, t.label()), st));
        tabs.push(s("  ", th.text(th.muted)));
    }
    draw_line(f, tabs, rows[0]);
    f.buffer_mut().set_string(
        rows[1].x,
        rows[1].y,
        "─".repeat(rows[1].width as usize),
        th.text(th.rule),
    );
    draw_line(
        f,
        vec![s(
            format!(
                "   {:<12} {:>12} {:>10} {:>13} {:>10}",
                "Sembol", "Fiyat", "24s %", "Hacim(USDT)", "Fonlama"
            ),
            th.text(th.muted),
        )],
        rows[2],
    );

    let sorted = app.sorted_scanner(tab);
    if sorted.is_empty() {
        draw_line(
            f,
            vec![s(
                format!("{} Piyasa verileri çekiliyor…", spinner(now_ms())),
                th.text(th.accent),
            )],
            rows[3],
        );
    } else {
        let list_h = rows[3].height as usize;
        let sel = cursor.min(sorted.len().saturating_sub(1));
        let scroll = sel.saturating_sub(list_h.saturating_sub(1));
        let lines: Vec<Line> = sorted
            .iter()
            .skip(scroll)
            .take(list_h)
            .enumerate()
            .map(|(k, row)| {
                let idx = scroll + k;
                let is_sel = idx == sel;
                let bg = if is_sel { th.sel_bg } else { th.bg };
                let pcol = if row.chg_pct >= 0.0 { th.up } else { th.down };
                let fr_txt = row.funding.map_or_else(
                    || "–".to_string(),
                    |fr| {
                        format!(
                            "{}{:.3}%",
                            if fr >= 0.0 { "+" } else { "-" },
                            fr.abs() * 100.0
                        )
                    },
                );
                let fr_col = row
                    .funding
                    .map_or(th.muted, |fr| if fr >= 0.0 { th.up } else { th.down });
                let star = if app.symbol_index(&row.pair).is_some() {
                    "★"
                } else {
                    " "
                };
                Line::from(vec![
                    s(
                        if is_sel { "▸" } else { " " },
                        Style::new().fg(th.accent).bg(bg),
                    ),
                    s(format!("{star} "), Style::new().fg(th.accent).bg(bg)),
                    s(
                        format!("{:<12} ", row.pair),
                        Style::new()
                            .fg(if is_sel { th.accent } else { th.fg })
                            .bg(bg)
                            .add_modifier(Modifier::BOLD),
                    ),
                    s(
                        format!("{:>12} ", fmt_price(row.price, row.decimals)),
                        Style::new().fg(th.fg).bg(bg),
                    ),
                    s(
                        format!("{:>10} ", fmt_pct(row.chg_pct)),
                        Style::new().fg(pcol).bg(bg).add_modifier(Modifier::BOLD),
                    ),
                    s(
                        format!("{:>13} ", fmt_vol(row.qvol)),
                        Style::new().fg(th.dim).bg(bg),
                    ),
                    s(format!("{fr_txt:>10}"), Style::new().fg(fr_col).bg(bg)),
                ])
            })
            .collect();
        f.render_widget(Paragraph::new(lines), rows[3]);
    }

    draw_line(
        f,
        vec![s(
            "↑↓: seç · ←→/1-4: sekme · Enter: grafiği aç · r: yenile · Esc: kapat",
            th.text(th.muted),
        )],
        rows[4],
    );
}

// ---- Portföy Özeti (O) -------------------------------------------------------------------

fn render_portfolio_modal(f: &mut Frame, app: &App, th: &Theme, area: Rect, cursor: usize) {
    let w = 92.min(area.width.saturating_sub(4));
    let h = 28.min(area.height.saturating_sub(2));
    let popup = centered(area, w, h);
    if popup.is_empty() {
        return;
    }
    dim_background(f, area, popup, th);
    f.render_widget(Clear, popup);

    let block = modal_block("Yerel Portföy Özeti", th);
    let inner = block.inner(popup).inner(Margin::new(2, 1));
    f.render_widget(block, popup);
    if inner.height < 5 || inner.width < 30 {
        return;
    }
    let muted = th.text(th.muted);
    let keys = crate::binance::api_keys().is_some();
    let live_n = match (&app.live_account, keys) {
        (Some(a), _) if a.error.is_some() => 0,
        (Some(a), _) => (a.positions.len() as u16).min(5),
        (None, _) => 0,
    };
    // Sabit satırlar: toplam + çizgi + gerçek hesap satırı (+ başlık) + ipucu
    let fixed = 1 + 1 + 1 + u16::from(live_n > 0) + live_n + 1;
    let local_h = (inner.height.saturating_sub(2 + fixed)).clamp(1, 5);
    let mut row: u16 = 0;

    draw_line(
        f,
        vec![s(
            format!(
                "  {:<9} {:<6} {:>10} {:>10} {:>9} {:>11} {:>9}",
                "Sembol", "Yön", "Giriş", "Güncel", "Marjin", "PnL ($)", "ROE"
            ),
            th.text(th.muted),
        )],
        line_rect(inner, row),
    );
    row += 1;
    f.buffer_mut().set_string(
        inner.x,
        inner.y + row,
        "─".repeat(inner.width as usize),
        th.text(th.rule),
    );
    row += 1;

    let local_top = row;
    if app.positions.is_empty() {
        draw_line(
            f,
            vec![s(
                "Açık yerel pozisyon yok — eklemek için P tuşuna basın.",
                th.text(th.muted),
            )],
            line_rect(inner, row),
        );
    }
    let sel = cursor.min(app.positions.len().saturating_sub(1));
    let mut tot_margin = 0.0;
    let mut tot_pnl = 0.0;
    for (k, p) in app.positions.iter().enumerate().take(local_h as usize) {
        let is_sel = k == sel;
        let bg = if is_sel { th.sel_bg } else { th.bg };
        let sym_i = app.symbol_index(&p.symbol);
        let dec = sym_i.map_or(2, |i| app.symbols[i].decimals);
        let mark = sym_i
            .and_then(|i| app.tickers[i].ready().then_some(app.tickers[i].price))
            .unwrap_or(p.entry);
        let margin = p.margin();
        let pnl = p.pnl(mark);
        let roe = p.roe_pct(mark);
        tot_margin += margin;
        tot_pnl += pnl;
        let sc = if p.side == Side::Long { th.up } else { th.down };
        let pc = if pnl >= 0.0 { th.up } else { th.down };
        let sign = if pnl >= 0.0 { "+" } else { "-" };
        let side = format!(
            "{} {:.0}x",
            if p.side == Side::Long { "L" } else { "S" },
            p.leverage
        );
        draw_line(
            f,
            vec![
                s(
                    if is_sel { "▸ " } else { "  " },
                    Style::new().fg(th.accent).bg(bg),
                ),
                s(
                    format!("{:<9} ", p.symbol),
                    Style::new().fg(th.fg).bg(bg).add_modifier(Modifier::BOLD),
                ),
                s(format!("{side:<6} "), Style::new().fg(sc).bg(bg)),
                s(
                    format!("{:>10} ", fmt_price(p.entry, dec)),
                    Style::new().fg(th.dim).bg(bg),
                ),
                s(
                    format!("{:>10} ", fmt_price(mark, dec)),
                    Style::new().fg(th.fg).bg(bg),
                ),
                s(
                    format!("{:>9} ", format!("${}", fmt_vol(margin))),
                    Style::new().fg(th.dim).bg(bg),
                ),
                s(
                    format!("{:>11} ", format!("{sign}${}", fmt_vol(pnl.abs()))),
                    Style::new().fg(pc).bg(bg).add_modifier(Modifier::BOLD),
                ),
                s(format!("{:>9}", fmt_pct(roe)), Style::new().fg(pc).bg(bg)),
            ],
            line_rect(inner, local_top + k as u16),
        );
    }
    // Yerel listenin dışında kalan pozisyon varsa belirt
    if app.positions.len() > local_h as usize {
        draw_line(
            f,
            vec![s(
                format!("… {} pozisyon daha", app.positions.len() - local_h as usize),
                th.text(th.muted),
            )],
            line_rect(inner, local_top + local_h - 1),
        );
    }
    row = local_top + local_h;
    if row >= inner.height {
        return;
    }

    let tot_roe = if tot_margin > 0.0 {
        tot_pnl / tot_margin * 100.0
    } else {
        0.0
    };
    let pc = if tot_pnl >= 0.0 { th.up } else { th.down };
    let sign = if tot_pnl >= 0.0 { "+" } else { "-" };
    draw_line(
        f,
        vec![
            s("Toplam Marjin: ", th.text(th.muted)),
            s(format!("${}   ", fmt_vol(tot_margin)), th.strong(th.fg)),
            s("Toplam PnL: ", th.text(th.muted)),
            s(
                format!("{sign}${} ({})", fmt_vol(tot_pnl.abs()), fmt_pct(tot_roe)),
                th.strong(pc),
            ),
        ],
        line_rect(inner, row),
    );
    row += 1;
    if row >= inner.height {
        return;
    }
    f.buffer_mut().set_string(
        inner.x,
        inner.y + row,
        "─".repeat(inner.width as usize),
        th.text(th.rule),
    );
    row += 1;
    if row >= inner.height {
        return;
    }

    // Gerçek hesap (salt-okunur): yalnızca ortam değişkeninde anahtar varsa sorgulanır
    let live = match (&app.live_account, keys) {
        (Some(a), _) if a.error.is_some() => vec![
            s("Gerçek hesap okunamadı: ", th.text(th.down)),
            s(a.error.clone().unwrap_or_default(), th.text(th.muted)),
            s("  ·  y: yeniden dene", th.text(th.muted)),
        ],
        (Some(a), _) => {
            let upc = if a.unrealized_pnl >= 0.0 {
                th.up
            } else {
                th.down
            };
            let sign = if a.unrealized_pnl >= 0.0 { "+" } else { "-" };
            let pct = if a.wallet_balance > 0.0 {
                a.unrealized_pnl / a.wallet_balance * 100.0
            } else {
                0.0
            };
            vec![
                s("Gerçek Hesap (salt-okunur)  ", th.strong(th.accent)),
                s("Cüzdan ", muted),
                s(format!("${}", fmt_vol(a.wallet_balance)), th.strong(th.fg)),
                s("  PnL ", muted),
                s(
                    format!(
                        "{sign}${} ({})",
                        fmt_vol(a.unrealized_pnl.abs()),
                        fmt_pct(pct)
                    ),
                    th.strong(upc),
                ),
                s(format!("  {} pozisyon  ", a.positions.len()), muted),
                s(fmt_hms(a.updated), th.text(th.muted)),
            ]
        }
        (None, true) => vec![
            s(format!("{} ", spinner(now_ms())), th.strong(th.accent)),
            s("Gerçek hesap okunuyor…", th.text(th.muted)),
        ],
        (None, false) => vec![
            s("Gerçek hesap (salt-okunur): kapalı · ", muted),
            s("TUI_BTC_API_KEY + TUI_BTC_API_SECRET", th.text(th.dim)),
            s(" ile açılır", muted),
        ],
    };
    let live_rect = line_rect(inner, row);
    f.render_widget(
        Paragraph::new(Line::from(live)).wrap(Wrap { trim: false }),
        live_rect,
    );
    if live_n > 0 && row + 1 < inner.height {
        draw_line(
            f,
            vec![s(
                format!(
                    "  {:<9} {:<6} {:>10} {:>10} {:>9} {:>11}",
                    "Gerçek", "Yön", "Giriş", "İşaret", "Miktar", "PnL ($)"
                ),
                th.text(th.muted),
            )],
            line_rect(inner, row + 1),
        );
        if let Some(a) = &app.live_account {
            for (k, p) in a.positions.iter().enumerate().take(live_n as usize) {
                let dec = app
                    .symbol_index(&p.symbol)
                    .map_or(2, |i| app.symbols[i].decimals);
                let sc = if p.side == Side::Long { th.up } else { th.down };
                let pc = if p.pnl >= 0.0 { th.up } else { th.down };
                let sign = if p.pnl >= 0.0 { "+" } else { "-" };
                let side = format!(
                    "{} {:.0}x",
                    if p.side == Side::Long { "L" } else { "S" },
                    p.leverage
                );
                draw_line(
                    f,
                    vec![
                        s("  ", th.text(th.muted)),
                        s(format!("{:<9} ", p.symbol), th.strong(th.fg)),
                        s(format!("{side:<6} "), th.text(sc)),
                        s(format!("{:>10} ", fmt_price(p.entry, dec)), th.text(th.dim)),
                        s(format!("{:>10} ", fmt_price(p.mark, dec)), th.text(th.fg)),
                        s(format!("{:>9} ", fmt_qty(p.qty)), th.text(th.fg)),
                        s(
                            format!("{:>11}", format!("{sign}${}", fmt_vol(p.pnl.abs()))),
                            th.strong(pc),
                        ),
                    ],
                    line_rect(inner, row + 2 + k as u16),
                );
            }
        }
    }
    row += 1 + u16::from(live_n > 0) + live_n;
    if row >= inner.height {
        return;
    }
    // İpuçları tablodan bir satır boşlukla ayrılır (yer varsa)
    if row + 1 < inner.height {
        row += 1;
    }
    let hint = if keys {
        "↑↓: seç · Enter: sembole git · d: sil · y: hesabı yenile · Esc: kapat"
    } else {
        "↑↓: seç · Enter: sembole git · d: sil · Esc: kapat"
    };
    draw_line(f, vec![s(hint, th.text(th.muted))], line_rect(inner, row));
}

// ---- Sembol Arama Penceresi (/) ----------------------------------------------------------

fn render_search_modal(
    f: &mut Frame,
    app: &App,
    th: &Theme,
    area: Rect,
    query: &str,
    cursor: usize,
) {
    let w = 54.min(area.width.saturating_sub(4));
    let h = 18.min(area.height.saturating_sub(2));
    let popup = centered(area, w, h);
    if popup.is_empty() {
        return;
    }
    dim_background(f, area, popup, th);
    f.render_widget(Clear, popup);

    let block = modal_block("Sembol Ara / Ekle", th);
    let inner = block.inner(popup).inner(Margin::new(2, 1));
    f.render_widget(block, popup);
    if inner.height < 4 || inner.width < 12 {
        return;
    }

    let rows = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .split(inner);

    draw_line(
        f,
        vec![
            s("> ", th.strong(th.accent)),
            s(query.to_string(), th.strong(th.fg)),
            s("_", th.strong(th.accent)),
        ],
        rows[0],
    );
    f.buffer_mut().set_string(
        rows[1].x,
        rows[1].y,
        "─".repeat(rows[1].width as usize),
        th.text(th.rule),
    );

    let results = app.search_results(query);
    let list_h = rows[2].height as usize;
    let selected = cursor.min(results.len().saturating_sub(1));
    let scroll = selected.saturating_sub(list_h.saturating_sub(1));

    if results.is_empty() {
        draw_line(
            f,
            vec![s(
                "Eşleşen sözleşme yok (Enter ile özel ekle)",
                th.text(th.muted),
            )],
            rows[2],
        );
    } else {
        let lines: Vec<Line> = results
            .iter()
            .skip(scroll)
            .take(list_h)
            .enumerate()
            .map(|(k, sym)| {
                let idx = scroll + k;
                let is_sel = idx == selected;
                let in_list = app.symbol_index(&sym.pair).is_some();
                let bg = if is_sel { th.sel_bg } else { th.bg };
                let mark = if in_list { "★ " } else { "  " };
                let prefix = if is_sel { "▸ " } else { "  " };
                Line::from(vec![
                    s(prefix, Style::new().fg(th.accent).bg(bg)),
                    s(mark, Style::new().fg(th.accent).bg(bg)),
                    s(
                        format!("{:<12}", sym.pair),
                        Style::new()
                            .fg(if is_sel { th.accent } else { th.fg })
                            .bg(bg)
                            .add_modifier(if is_sel {
                                Modifier::BOLD
                            } else {
                                Modifier::empty()
                            }),
                    ),
                    s(
                        format!("{:<8}  {} ondalık", sym.label, sym.decimals),
                        Style::new().fg(th.muted).bg(bg),
                    ),
                ])
            })
            .collect();
        f.render_widget(Paragraph::new(lines), rows[2]);
    }

    draw_line(
        f,
        vec![s(
            format!(
                "{} sözleşme · Enter: ekle/seç · Esc: kapat",
                app.catalog.len()
            ),
            th.text(th.muted),
        )],
        rows[3],
    );
}

// ---- Fiyat / Koşul Alarmı Penceresi (A) --------------------------------------------------

fn render_alert_modal(
    f: &mut Frame,
    app: &App,
    th: &Theme,
    area: Rect,
    input: &str,
    selected: usize,
) {
    let w = 58.min(area.width.saturating_sub(4));
    let h = 16.min(area.height.saturating_sub(2));
    let popup = centered(area, w, h);
    if popup.is_empty() {
        return;
    }
    dim_background(f, area, popup, th);
    f.render_widget(Clear, popup);

    let pair = &app.info().pair;
    let dec = app.decimals();
    let title = format!("Alarmlar · {pair}");
    let block = modal_block(&title, th);
    let inner = block.inner(popup).inner(Margin::new(2, 1));
    f.render_widget(block, popup);
    if inner.height < 5 {
        return;
    }

    let rows = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .split(inner);

    let cur = if app.ticker().ready() {
        fmt_price(app.ticker().price, dec)
    } else {
        "…".to_string()
    };
    draw_line(
        f,
        vec![
            s("Güncel fiyat: ", th.text(th.muted)),
            s(cur, th.strong(th.fg)),
        ],
        rows[0],
    );
    draw_line(
        f,
        vec![
            s("Yeni alarm:   ", th.text(th.accent)),
            s(input.to_string(), th.strong(th.fg)),
            s("_", th.strong(th.accent)),
        ],
        rows[1],
    );
    draw_line(
        f,
        vec![s(
            "Örnek: 62000 · rsi>70 · rsi<30 · %1.5",
            th.text(th.faint),
        )],
        rows[2],
    );
    f.buffer_mut().set_string(
        rows[3].x,
        rows[3].y,
        "─".repeat(rows[3].width as usize),
        th.text(th.rule),
    );

    let list = app.alerts_for(pair);
    if list.is_empty() {
        draw_line(
            f,
            vec![s("Bu sembol için henüz alarm yok.", th.text(th.muted))],
            rows[4],
        );
    } else {
        let sel = selected.min(list.len().saturating_sub(1));
        let lines: Vec<Line> = list
            .iter()
            .enumerate()
            .take(rows[4].height as usize)
            .map(|(k, (_, a))| {
                let is_sel = k == sel;
                let bg = if is_sel { th.sel_bg } else { th.bg };
                let st = if a.triggered { "tetiklendi" } else { "aktif" };
                Line::from(vec![
                    s(
                        if is_sel { "▸ " } else { "  " },
                        Style::new().fg(th.accent).bg(bg),
                    ),
                    s(
                        format!("⚑ {:<24} ", a.describe(dec)),
                        Style::new().fg(th.fg).bg(bg).add_modifier(Modifier::BOLD),
                    ),
                    s(
                        st,
                        Style::new()
                            .fg(if a.triggered { th.muted } else { th.accent })
                            .bg(bg),
                    ),
                ])
            })
            .collect();
        f.render_widget(Paragraph::new(lines), rows[4]);
    }

    draw_line(
        f,
        vec![s(
            "Enter: ekle · d: seçiliyi sil · Esc: kapat",
            th.text(th.muted),
        )],
        rows[5],
    );
}

// ---- Pozisyon / R:R & Risk Hesaplayıcı (P) -----------------------------------------------

fn render_position_modal(
    f: &mut Frame,
    app: &App,
    th: &Theme,
    area: Rect,
    side: Side,
    fields: &[String; 6],
    active: usize,
) {
    let w = 62.min(area.width.saturating_sub(4));
    let h = 17.min(area.height.saturating_sub(2));
    let popup = centered(area, w, h);
    if popup.is_empty() {
        return;
    }
    dim_background(f, area, popup, th);
    f.render_widget(Clear, popup);

    let pair = &app.info().pair;
    let dec = app.decimals();
    let title = format!("Pozisyon / R:R Hesaplayıcı · {pair}");
    let block = modal_block(&title, th);
    let inner = block.inner(popup).inner(Margin::new(2, 1));
    f.render_widget(block, popup);
    if inner.height < 8 {
        return;
    }

    let labels = [
        "Giriş fiyatı",
        "Miktar (baz)",
        "Kaldıraç (x)",
        "Kar Al (TP)",
        "Zarar Kes (SL)",
        "Risk Bütçesi ($)",
    ];
    let mut lines = Vec::new();
    let side_col = if side == Side::Long { th.up } else { th.down };
    lines.push(Line::from(vec![
        s(format!("{:<18}", "Yön (Boşluk):"), th.text(th.dim)),
        s(format!(" {} ", side.label()), th.tag(side_col)),
    ]));
    for (i, lbl) in labels.iter().enumerate() {
        let is_act = i == active;
        let bg = if is_act { th.sel_bg } else { th.bg };
        lines.push(Line::from(vec![
            s(
                if is_act { "▸ " } else { "  " },
                Style::new().fg(th.accent).bg(bg),
            ),
            s(
                format!("{lbl:<16}"),
                Style::new()
                    .fg(if is_act { th.accent } else { th.dim })
                    .bg(bg),
            ),
            s(
                fields[i].clone(),
                Style::new().fg(th.fg).bg(bg).add_modifier(Modifier::BOLD),
            ),
            s(
                if is_act { "_" } else { "" },
                Style::new().fg(th.accent).bg(bg),
            ),
        ]));
    }

    lines.push(Line::from(s(
        "─".repeat(inner.width as usize),
        th.text(th.rule),
    )));
    let parse = |idx: usize| fields[idx].trim().replace(',', "").parse::<f64>().ok();
    if let (Some(entry), Some(qty), Some(lev)) = (parse(0), parse(1), parse(2))
        && entry > 0.0
        && qty > 0.0
        && lev >= 1.0
    {
        let preview = TradePos {
            symbol: pair.clone(),
            side,
            entry,
            qty,
            leverage: lev,
            tp: parse(3).filter(|v| *v > 0.0),
            sl: parse(4).filter(|v| *v > 0.0),
        };
        let mut row1 = vec![
            s("LİK ", th.text(th.muted)),
            s(fmt_price(preview.liq_price(), dec), th.strong(th.down)),
        ];
        if let Some(rr) = preview.rr_ratio() {
            row1.push(s(format!("   R:R 1:{rr:.2}"), th.strong(th.accent)));
        }
        if let Some(tp_p) = preview.tp_pnl() {
            row1.push(s(
                format!("   TP +${}", fmt_vol(tp_p.abs())),
                th.text(th.up),
            ));
        }
        if let Some(sl_p) = preview.sl_pnl() {
            row1.push(s(
                format!("   SL -${}", fmt_vol(sl_p.abs())),
                th.text(th.down),
            ));
        }
        lines.push(Line::from(row1));
    }
    if let (Some(entry), Some(sl), Some(risk)) = (parse(0), parse(4), parse(5))
        && let Some(rec) = TradePos::recommended_qty(entry, sl, risk)
    {
        lines.push(Line::from(vec![
            s("Önerilen miktar: ", th.text(th.muted)),
            s(
                format!("{} {} ", fmt_qty(rec), app.info().label),
                th.strong(th.accent),
            ),
            s("(a: uygula)", th.text(th.dim)),
        ]));
    }
    if let Some(a) = app.current_atr() {
        lines.push(Line::from(vec![
            s("ATR(14): ", th.text(th.muted)),
            s(
                format!("{}  ·  1.5× ATR SL için ", fmt_price(a, dec)),
                th.text(th.dim),
            ),
            s("s", th.strong(th.accent)),
        ]));
    }
    lines.push(Line::from(s(
        "Tab/↑↓: alan · Enter: kaydet · d: sil · Esc: iptal",
        th.text(th.muted),
    )));
    f.render_widget(Paragraph::new(lines), inner);
}

/// Değer dizisinden tek satırlık blok eğrisi üretir (backtest & paper equity curve için)
fn spark_curve(vals: &[f64], width: usize) -> String {
    if vals.is_empty() || width == 0 {
        return String::new();
    }
    let step = (vals.len() as f64 / width as f64).max(1.0);
    let sampled: Vec<f64> = (0..width.min(vals.len()))
        .map(|k| vals[((k as f64) * step).min((vals.len() - 1) as f64) as usize])
        .collect();
    let lo = sampled.iter().copied().fold(f64::MAX, f64::min);
    let hi = sampled.iter().copied().fold(f64::MIN, f64::max);
    sampled
        .iter()
        .map(|v| {
            let t = if hi > lo { (v - lo) / (hi - lo) } else { 0.5 };
            SPARK_BLOCKS[(t * (SPARK_BLOCKS.len() - 1) as f64).round() as usize]
        })
        .collect()
}

// ---- Anlık Strateji Backtesti (B) --------------------------------------------------------

/// Backtest ölçütleri: [net getiri, win rate, profit factor, max drawdown, Sharpe, işlem]
fn bt_metrics(rep: &BacktestReport) -> [String; 6] {
    [
        fmt_pct(rep.net_return_pct),
        format!("{:.1}%", rep.win_rate_pct),
        format!("{:.2}", rep.profit_factor),
        format!("-{:.2}%", rep.max_drawdown_pct),
        if rep.sharpe.is_finite() {
            format!("{:+.2}", rep.sharpe)
        } else {
            "–".to_string()
        },
        rep.trades.len().to_string(),
    ]
}

fn render_backtest_modal(
    f: &mut Frame,
    app: &App,
    th: &Theme,
    area: Rect,
    strategy: StrategyId,
    matrix: bool,
) {
    let w = 92.min(area.width.saturating_sub(4));
    // Karşılaştırme tablosu tek bakışlık: ayrıntı görünümündeki işlem listesi kadar yere gerek yok
    let h = if matrix { 15 } else { 21 }.min(area.height.saturating_sub(2));
    let popup = centered(area, w, h);
    if popup.is_empty() {
        return;
    }
    dim_background(f, area, popup, th);
    f.render_widget(Clear, popup);

    let title = if matrix {
        format!(
            "Anlık Backtest · 5 Strateji Karşılaştırması · {} ({})",
            app.info().pair,
            app.tf().label
        )
    } else {
        format!("Anlık Backtest · {} ({})", app.info().pair, app.tf().label)
    };
    let block = modal_block(&title, th);
    let inner = block.inner(popup).inner(Margin::new(2, 1));
    f.render_widget(block, popup);
    if inner.height < 8 || inner.width < 40 {
        return;
    }
    let fg = th.text(th.fg);
    let candles = &app.cur().candles;
    let mut lines = Vec::new();

    if candles.len() < 40 {
        lines.push(Line::from(s(
            "Backtest için en az 40 mum gerekli.",
            th.text(th.muted),
        )));
        f.render_widget(Paragraph::new(lines), inner);
        return;
    }

    // Strateji sekmeleri
    let mut tabs = Vec::new();
    for (k, st) in ALL_STRATEGIES.iter().enumerate() {
        let style = if !matrix && *st == strategy {
            th.tag(th.accent)
        } else {
            th.text(th.dim)
        };
        tabs.push(s(format!(" {}:{} ", k + 1, st.name()), style));
        tabs.push(s(" ", th.text(th.muted)));
    }
    lines.push(Line::from(tabs));
    lines.push(Line::from(s(
        "─".repeat(inner.width as usize),
        th.text(th.rule),
    )));

    if matrix {
        let reps = compare_all_strategies(candles, app.indicators);
        lines.push(Line::from(s(
            format!(
                "{:<21}{:>9}{:>8}{:>7}{:>9}{:>9}{:>7}",
                "Strateji", "Net", "Win%", "PF", "MaxDD", "Sharpe", "İşlem"
            ),
            th.text(th.muted),
        )));
        for (rank, rep) in reps.iter().enumerate() {
            let m = bt_metrics(rep);
            let is_cur = rep.strategy == strategy;
            let best = rank == 0;
            let name_style = match (is_cur, best) {
                (true, true) => th.strong(th.accent),
                (true, false) => th.tag(th.accent),
                (false, true) => th.strong(th.fg),
                (false, false) => th.text(th.fg),
            };
            let net_col = if rep.net_return_pct >= 0.0 {
                th.up
            } else {
                th.down
            };
            let name = format!(
                "{}{}{}",
                if is_cur { "▸ " } else { "  " },
                rep.strategy.name(),
                if best { " ★" } else { "" }
            );
            lines.push(Line::from(vec![
                s(format!("{name:<21}"), name_style),
                s(format!("{:>9}", m[0]), th.strong(net_col)),
                s(
                    format!("{:>8}{:>7}{:>9}", m[1], m[2], m[3]),
                    th.text(th.dim),
                ),
                s(format!("{:>9}{:>7}", m[4], m[5]), fg),
            ]));
        }
        lines.push(Line::from(s(
            "─".repeat(inner.width as usize),
            th.text(th.rule),
        )));
        lines.push(Line::from(s(
            "★ en iyi net getiri · komisyon %0.04/yön · Sharpe: işlem başına (√n, yıllık değil)",
            th.text(th.muted),
        )));
        let ov_txt = if app.view.backtest_overlay == Some(strategy) {
            "o: grafik oklarını gizle"
        } else {
            "o: sinyalleri grafikte göster"
        };
        lines.push(Line::from(s(
            format!("↑↓: seç · Enter/→: detay · {ov_txt} · Esc: kapat"),
            th.text(th.muted),
        )));
        f.render_widget(Paragraph::new(lines), inner);
        return;
    }

    let rep = run_backtest(candles, strategy, app.indicators);
    let rc = if rep.net_return_pct >= 0.0 {
        th.up
    } else {
        th.down
    };
    let wc = if rep.win_rate_pct >= 50.0 {
        th.up
    } else {
        th.down
    };
    let m = bt_metrics(&rep);
    let overlaid = app.view.backtest_overlay == Some(strategy);

    lines.push(Line::from(vec![
        s("Net Getiri: ", th.text(th.muted)),
        s(format!("{:<10}", m[0]), th.strong(rc)),
        s("Win Rate: ", th.text(th.muted)),
        s(format!("{:<8}", m[1]), th.strong(wc)),
        s("Profit Factor: ", th.text(th.muted)),
        s(format!("{:<6}", m[2]), th.strong(th.fg)),
        s("Sharpe: ", th.text(th.muted)),
        s(m[4].clone(), th.strong(th.fg)),
    ]));
    lines.push(Line::from(vec![
        s("Max DD:     ", th.text(th.muted)),
        s(format!("{:<10}", m[3]), th.strong(th.down)),
        s("İşlem:    ", th.text(th.muted)),
        s(format!("{:<8}", m[5]), th.strong(th.fg)),
        s("Ort. İşlem:    ", th.text(th.muted)),
        s(
            fmt_pct(rep.avg_trade_pct),
            th.text(if rep.avg_trade_pct >= 0.0 {
                th.up
            } else {
                th.down
            }),
        ),
    ]));

    let curve_w = inner.width.saturating_sub(14) as usize;
    lines.push(Line::from(vec![
        s("Bakiye eğr: ", th.text(th.muted)),
        s(spark_curve(&rep.equity, curve_w), th.text(rc)),
    ]));
    lines.push(Line::from(s(
        "─".repeat(inner.width as usize),
        th.text(th.rule),
    )));
    lines.push(Line::from(s(
        "Son işlemler (komisyon dahil %0.04/yön):",
        th.text(th.muted),
    )));

    let dec = app.decimals();
    let max_t = inner.height.saturating_sub(9) as usize;
    for t in rep.trades.iter().rev().take(max_t) {
        let tc = if t.pnl_pct >= 0.0 { th.up } else { th.down };
        let side = if t.long { "LONG " } else { "SHORT" };
        lines.push(Line::from(vec![
            s(
                format!(" {side}  "),
                th.strong(if t.long { th.up } else { th.down }),
            ),
            s(
                format!(
                    "{} → {}   ",
                    fmt_price(t.entry_px, dec),
                    fmt_price(t.exit_px, dec)
                ),
                th.text(th.fg),
            ),
            s(fmt_pct(t.pnl_pct), th.strong(tc)),
        ]));
    }
    let ov_txt = if overlaid {
        "o: grafik oklarını gizle"
    } else {
        "o: sinyalleri grafikte göster"
    };
    lines.push(Line::from(s(
        format!("←→ / 1-5: strateji · m: karşılaştır · {ov_txt} · Esc: kapat"),
        th.text(th.muted),
    )));
    f.render_widget(Paragraph::new(lines), inner);
}

// ---- Canlı Piyasa Isı Haritası (H) -------------------------------------------------------

fn render_heatmap_modal(f: &mut Frame, app: &App, th: &Theme, area: Rect, cursor: usize) {
    let w = 88.min(area.width.saturating_sub(4));
    let h = 23.min(area.height.saturating_sub(2));
    let popup = centered(area, w, h);
    if popup.is_empty() {
        return;
    }
    dim_background(f, area, popup, th);
    f.render_widget(Clear, popup);

    let block = modal_block("Piyasa Isı Haritası (En Yüksek Hacimli 20)", th);
    let inner = block.inner(popup).inner(Margin::new(2, 1));
    f.render_widget(block, popup);
    if inner.height < 6 || inner.width < 28 {
        return;
    }

    let mut top: Vec<_> = app.scanner.iter().collect();
    top.sort_by(|a, b| b.qvol.total_cmp(&a.qvol));
    top.truncate(20);

    if top.is_empty() {
        draw_line(
            f,
            vec![s(
                format!("{} Isı haritası verisi çekiliyor…", spinner(now_ms())),
                th.text(th.accent),
            )],
            inner,
        );
        return;
    }

    let cols = if inner.width >= 72 { 5 } else { 4 };
    let rows_n = top.len().div_ceil(cols).max(1);
    let sel = cursor.min(top.len().saturating_sub(1));
    let grid_h = inner.height.saturating_sub(2);
    let tile_h = (grid_h / rows_n as u16).max(3);
    let tile_w = (inner.width / cols as u16).max(10);

    for (idx, row) in top.iter().enumerate() {
        let r = idx / cols;
        let c = idx % cols;
        let tx = inner.x + c as u16 * tile_w;
        let ty = inner.y + r as u16 * tile_h;
        if ty + 3 > inner.y + grid_h {
            break;
        }
        let rect = Rect::new(
            tx,
            ty,
            tile_w.saturating_sub(1),
            tile_h.saturating_sub(1).max(2),
        );
        let is_sel = idx == sel;
        let tile_bg = if row.chg_pct >= 4.0 {
            th.up
        } else if row.chg_pct > 0.2 {
            th.up_vol
        } else if row.chg_pct <= -4.0 {
            th.down
        } else if row.chg_pct < -0.2 {
            th.down_vol
        } else {
            th.bar_bg
        };
        let fg_col = if row.chg_pct.abs() >= 4.0 {
            th.tag_fg
        } else {
            th.fg
        };
        paint(f, rect, Style::new().bg(tile_bg).fg(fg_col));
        let prefix = if is_sel { "▸ " } else { " " };
        let l1 = format!("{prefix}{}", row.label);
        let l2 = format!(" {}", fmt_pct(row.chg_pct));
        let title_style = if is_sel {
            th.tag(th.accent)
        } else {
            Style::new()
                .fg(fg_col)
                .bg(tile_bg)
                .add_modifier(Modifier::BOLD)
        };
        draw_line(
            f,
            vec![s(l1, title_style)],
            Rect::new(rect.x, rect.y, rect.width, 1),
        );
        draw_line(
            f,
            vec![s(
                l2,
                Style::new()
                    .fg(fg_col)
                    .bg(tile_bg)
                    .add_modifier(Modifier::BOLD),
            )],
            Rect::new(rect.x, rect.y + 1, rect.width, 1),
        );
        if rect.height >= 3 {
            draw_line(
                f,
                vec![s(
                    format!(" ${}", fmt_vol(row.qvol)),
                    Style::new().fg(fg_col).bg(tile_bg),
                )],
                Rect::new(rect.x, rect.y + 2, rect.width, 1),
            );
        }
    }

    draw_line(
        f,
        vec![s(
            "Oklar: seç · Enter: grafiği aç · r: yenile · Esc: kapat",
            th.text(th.muted),
        )],
        Rect::new(inner.x, inner.bottom().saturating_sub(1), inner.width, 1),
    );
}

// ---- Korelasyon Matrisi (K) --------------------------------------------------------------

fn render_correlation_modal(f: &mut Frame, app: &App, th: &Theme, area: Rect) {
    let n = app.symbols.len().min(8);
    let w = (14 + n as u16 * 8).clamp(44, area.width.saturating_sub(4));
    let h = (n as u16 + 7).min(area.height.saturating_sub(2));
    let popup = centered(area, w, h);
    if popup.is_empty() {
        return;
    }
    dim_background(f, area, popup, th);
    f.render_widget(Clear, popup);

    let block = modal_block("Korelasyon Matrisi (1m Getiriler)", th);
    let inner = block.inner(popup).inner(Margin::new(2, 1));
    f.render_widget(block, popup);
    if inner.height < 4 {
        return;
    }

    let closes: Vec<Vec<f64>> = (0..n)
        .map(|i| {
            app.series(i, TF_1M)
                .map(|s| {
                    s.candles
                        .iter()
                        .rev()
                        .take(120)
                        .rev()
                        .map(|c| c.close)
                        .collect()
                })
                .unwrap_or_default()
        })
        .collect();

    let mut lines = Vec::new();
    let mut hdr = vec![s(format!("{:<8}", ""), th.text(th.muted))];
    for i in 0..n {
        hdr.push(s(
            format!("{:>7} ", app.symbols[i].label),
            th.strong(th.accent),
        ));
    }
    lines.push(Line::from(hdr));

    for i in 0..n {
        let mut row = vec![s(format!("{:<8}", app.symbols[i].label), th.strong(th.fg))];
        for j in 0..n {
            if i == j {
                row.push(s(format!("{:>7} ", "1.00"), th.text(th.muted)));
            } else if let Some(r) = correlation(&closes[i], &closes[j]) {
                let col = if r >= 0.7 {
                    th.up
                } else if r >= 0.3 {
                    th.dim
                } else if r <= -0.3 {
                    th.down
                } else {
                    th.muted
                };
                row.push(s(format!("{r:>+7.2} "), th.strong(col)));
            } else {
                row.push(s(format!("{:>7} ", "…"), th.text(th.faint)));
            }
        }
        lines.push(Line::from(row));
    }
    lines.push(Line::from(s("", th.text(th.muted))));
    lines.push(Line::from(s("Esc: kapat", th.text(th.muted))));
    f.render_widget(Paragraph::new(lines), inner);
}

// ---- Çoklu Borsa Karşılaştırma & Fonlama Arbitrajı (X) -----------------------------------

fn render_exchanges_modal(f: &mut Frame, app: &App, th: &Theme, area: Rect) {
    let w = 74.min(area.width.saturating_sub(4));
    let h = 14.min(area.height.saturating_sub(2));
    let popup = centered(area, w, h);
    if popup.is_empty() {
        return;
    }
    dim_background(f, area, popup, th);
    f.render_widget(Clear, popup);

    let pair = &app.info().pair;
    let dec = app.decimals();
    let title = format!("Çoklu Borsa & Fonlama Arbitrajı · {pair}");
    let block = modal_block(&title, th);
    let inner = block.inner(popup).inner(Margin::new(2, 1));
    f.render_widget(block, popup);
    if inner.height < 6 {
        return;
    }

    let tk = app.ticker();
    let ex = &app.meta().exchanges;
    let bn_p = tk.ready().then_some(tk.price);
    let bn_f = tk.funding;

    let rows_data: [(&str, Option<f64>, Option<f64>); 3] = [
        ("Binance", bn_p, bn_f),
        ("Bybit", ex.bybit_price, ex.bybit_funding),
        ("OKX", ex.okx_price, ex.okx_funding),
    ];

    let mut lines = vec![
        Line::from(s(
            format!(
                " {:<10} {:>12} {:>12} {:>11} {:>11}",
                "Borsa", "Fiyat", "Fark (bp)", "Fon (8s)", "Yıllık APR"
            ),
            th.text(th.muted),
        )),
        Line::from(s("─".repeat(inner.width as usize), th.text(th.rule))),
    ];

    for (name, px, fr) in rows_data {
        let p_txt = px.map_or_else(|| "…".to_string(), |p| fmt_price(p, dec));
        let bp_txt = match (px, bn_p) {
            (Some(p), Some(b)) if b > 0.0 => format!("{:+.2} bp", (p - b) / b * 10_000.0),
            _ => "–".to_string(),
        };
        let fr_txt = fr.map_or_else(
            || "…".to_string(),
            |r| {
                format!(
                    "{}{:.4}%",
                    if r >= 0.0 { "+" } else { "-" },
                    r.abs() * 100.0
                )
            },
        );
        let apr_txt = fr.map_or_else(
            || "…".to_string(),
            |r| format!("{:+.1}%", r * 3.0 * 365.0 * 100.0),
        );
        let fc = fr.map_or(th.muted, |r| if r >= 0.0 { th.up } else { th.down });
        lines.push(Line::from(vec![
            s(format!(" {name:<10} "), th.strong(th.fg)),
            s(format!("{p_txt:>12} "), th.text(th.fg)),
            s(format!("{bp_txt:>12} "), th.text(th.dim)),
            s(format!("{fr_txt:>11} "), th.strong(fc)),
            s(format!("{apr_txt:>11}"), th.text(fc)),
        ]));
    }

    lines.push(Line::from(s(
        "─".repeat(inner.width as usize),
        th.text(th.rule),
    )));
    // En iyi fonlama arbitrajı çifti
    let funded: Vec<(&str, f64)> = rows_data
        .iter()
        .filter_map(|(n, _, f)| f.map(|v| (*n, v)))
        .collect();
    if funded.len() >= 2
        && let (Some(min), Some(max)) = (
            funded.iter().min_by(|a, b| a.1.total_cmp(&b.1)),
            funded.iter().max_by(|a, b| a.1.total_cmp(&b.1)),
        )
    {
        let spread_apr = (max.1 - min.1) * 3.0 * 365.0 * 100.0;
        lines.push(Line::from(vec![
            s("Arbitraj: ", th.text(th.muted)),
            s(
                format!(
                    "Long {} / Short {}  →  yıllık +{:.2}% APR",
                    min.0, max.0, spread_apr
                ),
                th.strong(th.accent),
            ),
        ]));
    } else {
        lines.push(Line::from(s(
            format!("{} Bybit / OKX verileri çekiliyor…", spinner(now_ms())),
            th.text(th.muted),
        )));
    }
    lines.push(Line::from(s("r: yenile · Esc: kapat", th.text(th.muted))));
    f.render_widget(Paragraph::new(lines), inner);
}

// ---- Emir Defteri Derinlik Grafiği (E) ----------------------------------------------------

/// Tek bir hücreye sembol yazar (taşmada hiçbir şey yapmaz)
fn cell(f: &mut Frame, x: u16, y: u16, sym: &str, style: Style) {
    if let Some(c) = f.buffer_mut().cell_mut(Position::new(x, y)) {
        c.set_symbol(sym);
        c.set_style(style);
    }
}

/// Kümülatif derinlik eğrisi. `levels` artan fiyat sıralı; `side` `false` ise alış (fiyat
/// düşükçe birikir), `true` ise satış (fiyat yükseldikçe birikir).
fn depth_columns(
    levels: &[Level],
    is_ask: bool,
    cols: usize,
    best: f64,
    edge: f64,
    total: f64,
) -> Vec<f64> {
    let mut prefix = Vec::with_capacity(levels.len() + 1);
    prefix.push(0.0);
    let mut cum = 0.0;
    for l in levels {
        cum += l.qty;
        prefix.push(cum);
    }
    let span = if is_ask { edge - best } else { best - edge };
    (0..cols)
        .map(|k| {
            // k = 0 merkez (en iyi fiyat), k = cols-1 dış kenar
            let t = if cols <= 1 {
                1.0
            } else {
                k as f64 / (cols - 1) as f64
            };
            if !is_pos(span) || !is_pos(total) {
                return 0.0;
            }
            let price = if is_ask {
                best + t * span
            } else {
                best - t * span
            };
            let cum = if is_ask {
                // fiyatın altındaki tüm seviyelerin toplamı
                prefix[levels.partition_point(|l| l.price <= price)]
            } else {
                // fiyatın üstündeki tüm seviyelerin toplamı
                total - prefix[levels.partition_point(|l| l.price < price)]
            };
            (cum / total).clamp(0.0, 1.0)
        })
        .collect()
}

fn render_depth_modal(f: &mut Frame, app: &App, th: &Theme, area: Rect) {
    // 10 baz puanluk bant
    const BAND: f64 = 0.001;
    let w = 96.min(area.width.saturating_sub(4));
    let h = 26.min(area.height.saturating_sub(2));
    let popup = centered(area, w, h);
    if popup.is_empty() {
        return;
    }
    dim_background(f, area, popup, th);
    f.render_widget(Clear, popup);

    let title = format!("Emir Defteri Derinliği · {}", app.info().pair);
    let block = modal_block(&title, th);
    let inner = block.inner(popup).inner(Margin::new(2, 1));
    f.render_widget(block, popup);
    if inner.height < 8 || inner.width < 40 {
        return;
    }
    let muted = th.text(th.muted);
    let d = &app.depth_chart;
    if d.bids.is_empty() || d.asks.is_empty() {
        draw_line(
            f,
            vec![s(
                format!("{} Derinlik verisi çekiliyor…", spinner(now_ms())),
                th.text(th.accent),
            )],
            inner,
        );
        return;
    }

    // Seviyeler artan sıralı (bkz. `DepthSnapshot`): en iyi alış sondaki, en iyi satış baştaki
    let (Some(best_bid), Some(best_ask)) = (
        d.bids.last().map(|l| l.price),
        d.asks.first().map(|l| l.price),
    ) else {
        return;
    };
    let (low_bid, high_ask) = (d.bids[0].price, d.asks[d.asks.len() - 1].price);
    let bid_total: f64 = d.bids.iter().map(|l| l.qty).sum();
    let ask_total: f64 = d.asks.iter().map(|l| l.qty).sum();
    let dec = app.decimals();
    let mid = inner.x + inner.width / 2;
    let left_cols = (mid - inner.x) as usize;
    let right_cols = (inner.right() - mid - 1) as usize;
    let plot_h = inner.height.saturating_sub(5);
    if plot_h < 3 {
        return;
    }
    let top = inner.y + 1;
    let bottom = top + plot_h;

    let bid_col = depth_columns(&d.bids, false, left_cols, best_bid, low_bid, bid_total);
    let ask_col = depth_columns(&d.asks, true, right_cols, best_ask, high_ask, ask_total);
    let bid_st = Style::new().fg(th.up_vol);
    let ask_st = Style::new().fg(th.down_vol);
    for (k, frac) in bid_col.iter().enumerate() {
        let h = (frac * plot_h as f64).round() as u16;
        for r in 0..h {
            cell(f, mid - 1 - k as u16, bottom - 1 - r, "█", bid_st);
        }
    }
    for (k, frac) in ask_col.iter().enumerate() {
        let h = (frac * plot_h as f64).round() as u16;
        for r in 0..h {
            cell(f, mid + 1 + k as u16, bottom - 1 - r, "█", ask_st);
        }
    }
    // En iyi alış/satış sütunları vurgulu, orta çizgi noktalı
    for r in 0..plot_h {
        cell(f, mid, top + r, "┆", th.text(th.faint));
        let h = (bid_col.first().copied().unwrap_or(0.0) * plot_h as f64).round() as u16;
        if r < h {
            cell(f, mid - 1, top + r, "█", Style::new().fg(th.up));
        }
        let h = (ask_col.first().copied().unwrap_or(0.0) * plot_h as f64).round() as u16;
        if r < h {
            cell(f, mid + 1, top + r, "█", Style::new().fg(th.down));
        }
    }

    // En büyük tek seviyeler (duvar): grafikte ◆ ile işaretlenir, fiyatları özet satırında verilir
    let wall_bid = d.bids.iter().max_by(|a, b| a.qty.total_cmp(&b.qty));
    let wall_ask = d.asks.iter().max_by(|a, b| a.qty.total_cmp(&b.qty));
    let wall_col =
        |w: &Level, cols: &[f64], is_ask: bool, best: f64, edge: f64| -> Option<(u16, f64)> {
            let span = if is_ask { edge - best } else { best - edge };
            if !is_pos(span) || cols.len() < 2 {
                return None;
            }
            let t = ((w.price - best).abs() / span).clamp(0.0, 1.0);
            let k = (t * (cols.len() - 1) as f64).round() as usize;
            let x = if is_ask {
                mid + 1 + k as u16
            } else {
                mid - 1 - k as u16
            };
            Some((x, (cols[k] * plot_h as f64).round()))
        };
    // İşaret sütunun bir satır üstünde (sütun `bottom-h .. bottom-1` satırlarını kaplar); oraya
    // sığmıyorsa grafiğin tepesinde
    let mark = |f: &mut Frame, x: u16, h: f64, col: ratatui::style::Color| {
        let y = (bottom as i64 - 1 - h as i64).max(top as i64) as u16;
        cell(f, x, y, "◆", Style::new().fg(col));
    };
    if let Some((x, h)) = wall_bid.and_then(|w| wall_col(w, &bid_col, false, best_bid, low_bid)) {
        mark(f, x, h, th.up);
    }
    if let Some((x, h)) = wall_ask.and_then(|w| wall_col(w, &ask_col, true, best_ask, high_ask)) {
        mark(f, x, h, th.down);
    }

    draw_line(
        f,
        vec![
            s("ALIŞ ", th.strong(th.up)),
            s(
                format!(
                    "{} {}  ·  ${}",
                    fmt_qty(bid_total),
                    app.info().label,
                    fmt_vol(bid_total * best_bid)
                ),
                th.text(th.fg),
            ),
        ],
        line_rect(inner, 0),
    );
    draw_line_right(
        f,
        vec![
            s(
                format!(
                    "${}  ·  {} {} ",
                    fmt_vol(ask_total * best_ask),
                    fmt_qty(ask_total),
                    app.info().label
                ),
                th.text(th.fg),
            ),
            s(" SATIŞ", th.strong(th.down)),
        ],
        line_rect(inner, 0),
    );

    // Fiyat ekseni: dış kenarlar ve merkez (en iyi alış / satış)
    let axis = line_rect(inner, 1 + plot_h);
    let bid_lbl = fmt_price(low_bid, dec);
    let ask_lbl = fmt_price(high_ask, dec);
    let mid_lbl = format!(
        "{} / {}",
        fmt_price(best_bid, dec),
        fmt_price(best_ask, dec)
    );
    // Üç şerit: dış alış fiyatı (solda), en iyi alış/satış (ortada), dış satış fiyatı (sağda)
    let mid_w = mid_lbl.chars().count() as u16;
    let (mid_x, mid_x2) = (mid.saturating_sub(mid_w / 2), mid + mid_w.div_ceil(2));
    if mid_x > axis.x {
        draw_line(
            f,
            vec![s(bid_lbl, muted)],
            Rect::new(axis.x, axis.y, mid_x - axis.x, 1),
        );
    }
    draw_line(
        f,
        vec![s(mid_lbl, th.text(th.accent))],
        Rect::new(mid_x, axis.y, mid_w, 1),
    );
    if inner.right() > mid_x2 {
        draw_line_right(
            f,
            vec![s(ask_lbl, muted)],
            Rect::new(mid_x2, axis.y, inner.right() - mid_x2, 1),
        );
    }

    // Banttaki likidite ve bant dengesizliği
    let band_bid: f64 = d
        .bids
        .iter()
        .filter(|l| l.price >= best_bid * (1.0 - BAND))
        .map(|l| l.qty)
        .sum();
    let band_ask: f64 = d
        .asks
        .iter()
        .filter(|l| l.price <= best_ask * (1.0 + BAND))
        .map(|l| l.qty)
        .sum();
    let skew = if band_bid + band_ask > 0.0 {
        (band_bid - band_ask) / (band_bid + band_ask) * 100.0
    } else {
        0.0
    };
    let sc = if skew >= 0.0 { th.up } else { th.down };
    draw_line(
        f,
        vec![
            s("10 bp bant: ", muted),
            s(format!("alış {} ", fmt_qty(band_bid)), th.text(th.up)),
            s("/ ", muted),
            s(format!("satış {} ", fmt_qty(band_ask)), th.text(th.down)),
            s("· dengesizlik ", muted),
            s(fmt_pct(skew), th.strong(sc)),
        ],
        line_rect(inner, 2 + plot_h),
    );
    // Duvarlar kendi satırında: tek satıra sığınca sağdan taşıp kesiliyordu
    let mut walls = vec![s("◆ duvar: ", muted)];
    let mut sep = false;
    for (w, is_ask) in [(wall_bid, false), (wall_ask, true)] {
        if let Some(w) = w {
            if sep {
                walls.push(s("   ", muted));
            }
            sep = true;
            let side = if is_ask { "satış" } else { "alış" };
            let col = if is_ask { th.down } else { th.up };
            walls.push(s(
                format!(
                    "{side} {} · {} BTC",
                    fmt_price(w.price, dec),
                    fmt_qty(w.qty)
                ),
                th.text(col),
            ));
        }
    }
    if walls.len() > 1 {
        draw_line(f, walls, line_rect(inner, 3 + plot_h));
    }
    draw_line(
        f,
        vec![s(
            "Her 5 sn yenilenir · r: şimdi yenile · E/Esc: kapat",
            th.text(th.muted),
        )],
        line_rect(inner, inner.height - 1),
    );
}

// ---- Fonlama Geçmişi & Piyasa Genişliği (N) ----------------------------------------------

fn render_funding_modal(f: &mut Frame, app: &App, th: &Theme, area: Rect) {
    let w = 92.min(area.width.saturating_sub(4));
    let h = 26.min(area.height.saturating_sub(2));
    let popup = centered(area, w, h);
    if popup.is_empty() {
        return;
    }
    dim_background(f, area, popup, th);
    f.render_widget(Clear, popup);

    let title = format!("Fonlama Geçmişi & Piyasa Genişliği · {}", app.info().pair);
    let block = modal_block(&title, th);
    let inner = block.inner(popup).inner(Margin::new(2, 1));
    f.render_widget(block, popup);
    if inner.height < 8 || inner.width < 40 {
        return;
    }
    let muted = th.text(th.muted);

    // Piyasa genişliği: tarayıcı anlık görüntüsünden yükselen/düşen sayısı ve ortalama fonlama
    let (up_n, down_n, avg_f) = app.market_breadth();
    if up_n + down_n == 0 {
        draw_line(
            f,
            vec![s(
                format!("{} Piyasa verisi çekiliyor…", spinner(now_ms())),
                th.text(th.accent),
            )],
            line_rect(inner, 0),
        );
    } else {
        let total = (up_n + down_n) as f64;
        // İki uçta yükselen/düşen sayıları için yer bırak
        let bar_w = inner.width.saturating_sub(14) as usize;
        let up_w = if up_n == 0 {
            0
        } else if down_n == 0 {
            bar_w
        } else {
            ((up_n as f64 / total) * bar_w as f64)
                .round()
                .clamp(1.0, (bar_w - 1).max(1) as f64) as usize
        };
        let mut bar = vec![
            s(format!("{up_n:>5} "), th.strong(th.up)),
            s("▲".repeat(up_w), th.text(th.up)),
        ];
        bar.push(s("▼".repeat(bar_w - up_w), th.text(th.down)));
        bar.push(s(format!(" {down_n:<5}"), th.strong(th.down)));
        draw_line(f, bar, line_rect(inner, 0));
        let fc = if avg_f >= 0.0 { th.up } else { th.down };
        draw_line(
            f,
            vec![
                s("Yükselen ", muted),
                s(
                    format!("{:.1}%", up_n as f64 / total * 100.0),
                    th.text(th.up),
                ),
                s(" · Düşen ", muted),
                s(
                    format!("{:.1}%", down_n as f64 / total * 100.0),
                    th.text(th.down),
                ),
                s(" · Ort. fonlama (8s) ", muted),
                s(
                    format!(
                        "{}{:.4}%",
                        if avg_f >= 0.0 { "+" } else { "-" },
                        avg_f.abs() * 100.0
                    ),
                    th.text(fc),
                ),
                s(format!(" · {} sözleşme", up_n + down_n), th.text(th.muted)),
            ],
            line_rect(inner, 1),
        );
    }
    f.buffer_mut().set_string(
        inner.x,
        inner.y + 2,
        "─".repeat(inner.width as usize),
        th.text(th.rule),
    );

    let hist = &app.meta().funding_hist;
    let body_top = 3u16;
    if hist.is_empty() {
        draw_line(
            f,
            vec![s(
                format!("{} Fonlama geçmişi çekiliyor…", spinner(now_ms())),
                th.text(th.accent),
            )],
            line_rect(inner, body_top),
        );
        draw_line(
            f,
            vec![s("r: yenile · N/Esc: kapat", th.text(th.muted))],
            line_rect(inner, inner.height - 1),
        );
        return;
    }

    let n = hist.len();
    let max_abs = hist
        .iter()
        .map(|p| p.rate.abs())
        .fold(0.0, f64::max)
        .max(1e-9);
    let chart_h = inner.height.saturating_sub(body_top + 6);
    if chart_h >= 3 {
        let half = chart_h / 2;
        let base = inner.y + body_top + half;
        let cols = inner.width.saturating_sub(2) as usize;
        for x in inner.x..inner.x + cols as u16 {
            cell(f, x, base, "┄", th.text(th.faint));
        }
        // Her dönem bir sütun; dönem sayısı sütun sayısından azsa bitişik sütunlar genişler
        for c in 0..cols {
            let k = c * n / cols.max(1);
            let p = hist[k.min(n - 1)];
            let h = ((p.rate.abs() / max_abs) * (half - 1) as f64).round() as u16;
            let x = inner.x + 1 + c as u16;
            // Bitişik dönemler birbirine karışmasın diye dolgu dönüşümlü
            let sym = if k.is_multiple_of(2) { "█" } else { "▓" };
            for r in 1..=h {
                let (y, st) = if p.rate >= 0.0 {
                    (base - r, th.up)
                } else {
                    (base + r, th.down)
                };
                cell(f, x, y, sym, Style::new().fg(st));
            }
        }
        draw_line(
            f,
            vec![s(fmt_day(hist[0].ts), muted)],
            line_rect(inner, body_top),
        );
        draw_line_right(
            f,
            vec![s(fmt_day(hist[n - 1].ts), muted)],
            line_rect(inner, body_top),
        );
    }

    let sum: f64 = hist.iter().map(|p| p.rate).sum();
    let sc = if sum >= 0.0 { th.up } else { th.down };
    let days = n as f64 * 8.0 / 24.0;
    let annual = if days > 0.0 {
        sum / days * 365.0 * 100.0
    } else {
        0.0
    };
    let y_line = body_top + chart_h;
    draw_line(
        f,
        vec![
            s(
                format!("Son {n} dönem (~{} gün) toplam ", days.round() as u32),
                muted,
            ),
            s(fmt_pct(sum * 100.0), th.strong(sc)),
            // Ölçek: grafiğin tepesindeki/dibindeki değerin büyüklüğü
            s(format!(" · tepe ±{:.4}%", max_abs * 100.0), muted),
            s(" · yıllık maliyet (uzun) ≈ ", muted),
            s(
                format!("{}{:.1}%", if sum >= 0.0 { "+" } else { "-" }, annual.abs()),
                th.text(if sum >= 0.0 { th.down } else { th.up }),
            ),
        ],
        line_rect(inner, y_line),
    );
    // En yeni 4 dönem, en yenisi üstte; pencereye sığmayan satırlar atlanır
    let rows_left = (inner.height.saturating_sub(1)).saturating_sub(y_line + 1);
    for (k, p) in hist.iter().rev().take(rows_left as usize).enumerate() {
        let c = if p.rate >= 0.0 { th.up } else { th.down };
        draw_line(
            f,
            vec![
                s(format!("  {}  ", fmt_day(p.ts)), muted),
                s(
                    format!(
                        "{}{:.4}%",
                        if p.rate >= 0.0 { "+" } else { "-" },
                        p.rate.abs() * 100.0
                    ),
                    th.text(c),
                ),
                s(
                    format!(
                        "   (yıllık ≈ {}{:.1}%)",
                        if p.rate >= 0.0 { "+" } else { "-" },
                        p.rate.abs() * 3.0 * 365.0 * 100.0
                    ),
                    th.text(th.muted),
                ),
            ],
            line_rect(inner, y_line + 1 + k as u16),
        );
    }
    draw_line(
        f,
        vec![s("r: yenile · N/Esc: kapat", th.text(th.muted))],
        line_rect(inner, inner.height - 1),
    );
}

/// `gg.aa ss:dd` biçiminde yerel zaman
fn fmt_day(ms: i64) -> String {
    Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|d| d.format("%d.%m %H:%M").to_string())
        .unwrap_or_default()
}

// ---- Anomali Radarı (R) -------------------------------------------------------------------

fn render_radar_modal(f: &mut Frame, app: &App, th: &Theme, area: Rect, cursor: usize) {
    let w = 84.min(area.width.saturating_sub(4));
    // Yükseklik satır sayısına göre: az coin varken dev bir boş kutu görünmesin
    let want = (app.radar.len().clamp(1, 14) as u16 + 8).max(10);
    let h = want.min(area.height.saturating_sub(2));
    let popup = centered(area, w, h);
    if popup.is_empty() {
        return;
    }
    dim_background(f, area, popup, th);
    f.render_widget(Clear, popup);

    let block = modal_block("Anomali Radarı · Ani Hareketler", th);
    let inner = block.inner(popup).inner(Margin::new(2, 1));
    f.render_widget(block, popup);
    if inner.height < 6 || inner.width < 40 {
        return;
    }
    let muted = th.text(th.muted);
    let fresh = now_ms() - app.scanner_updated < 60_000;
    let live = fresh && app.radar.iter().any(|e| e.live);

    let status = if app.radar.is_empty() {
        s(
            format!("{} Piyasa taranıyor…", spinner(now_ms())),
            th.strong(th.accent),
        )
    } else if live {
        let interval = app.radar[0].interval_s.max(1);
        s(
            format!(
                "Canlı: son {interval} sn içinde ≥ %{:.1}/dk hızla hareket eden {} coin",
                crate::app::App::RADAR_MIN_SPEED_PCT_PER_MIN,
                app.radar.len()
            ),
            th.strong(th.up),
        )
    } else {
        s(
            "24 saatlik en hareketli coinler — canlı hız için anlık görüntü bekleniyor".to_string(),
            th.text(th.muted),
        )
    };
    draw_line(f, vec![status], line_rect(inner, 0));
    draw_line(
        f,
        vec![s(
            format!(
                "  {:<9} {:>12} {:>9} {:>10} {:>8} {:>11}",
                "Sembol", "Fiyat", "Hareket", "Hız", "24s", "Hacim"
            ),
            muted,
        )],
        line_rect(inner, 1),
    );

    let sel = cursor.min(app.radar.len().saturating_sub(1));
    let rows: Vec<Line> = app
        .radar
        .iter()
        .enumerate()
        .take((inner.height as usize).saturating_sub(3))
        .map(|(k, e)| {
            let is_sel = k == sel;
            let bg = if is_sel { th.sel_bg } else { th.bg };
            let mc = if e.move_pct >= 0.0 { th.up } else { th.down };
            let speed = if e.live {
                format!(
                    "{}{:.2}",
                    if e.speed_per_min >= 0.0 { "+" } else { "-" },
                    e.speed_per_min.abs()
                )
            } else {
                "–".to_string()
            };
            Line::from(vec![
                s(
                    if is_sel { "▸ " } else { "  " },
                    Style::new().fg(th.accent).bg(bg),
                ),
                s(
                    format!("{:<9} ", e.label),
                    Style::new().fg(th.fg).bg(bg).add_modifier(Modifier::BOLD),
                ),
                s(
                    format!("{:>12} ", fmt_price(e.price, e.decimals)),
                    Style::new().fg(th.fg).bg(bg),
                ),
                s(
                    format!("{:>9} ", fmt_pct(e.move_pct)),
                    Style::new().fg(mc).bg(bg).add_modifier(Modifier::BOLD),
                ),
                s(format!("{speed:>10} "), Style::new().fg(mc).bg(bg)),
                s(
                    format!("{:>8} ", fmt_pct(e.chg_24h)),
                    Style::new()
                        .fg(if e.chg_24h >= 0.0 { th.up } else { th.down })
                        .bg(bg),
                ),
                s(
                    format!("{:>11}", fmt_vol(e.qvol)),
                    Style::new().fg(th.dim).bg(bg),
                ),
            ])
        })
        .collect();
    f.render_widget(Paragraph::new(rows), line_rect(inner, 2));
    draw_line(
        f,
        vec![s("↑↓: seç · Enter: grafik · r: yenile · Esc: kapat", muted)],
        line_rect(inner, inner.height - 1),
    );
}

// ---- Paper Trading & İşlem Günlüğü (J) ---------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn render_paper_modal(
    f: &mut Frame,
    app: &App,
    th: &Theme,
    area: Rect,
    tab: u8,
    side: Side,
    fields: &[String; 5],
    active: usize,
    cursor: usize,
) {
    let w = 90.min(area.width.saturating_sub(4));
    let h = 22.min(area.height.saturating_sub(2));
    let popup = centered(area, w, h);
    if popup.is_empty() {
        return;
    }
    dim_background(f, area, popup, th);
    f.render_widget(Clear, popup);

    let title = format!("Paper Trading & Günlük · {}", app.info().pair);
    let block = modal_block(&title, th);
    let inner = block.inner(popup).inner(Margin::new(2, 1));
    f.render_widget(block, popup);
    if inner.height < 8 || inner.width < 36 {
        return;
    }

    let p = &app.paper;
    let rpnl = p.realized_pnl();
    let rc = if rpnl >= 0.0 { th.up } else { th.down };
    let sign = if rpnl >= 0.0 { "+" } else { "-" };

    let mut lines = vec![
        Line::from(vec![
            s(
                " 1:Emir & Pozisyon ",
                if tab == 0 {
                    th.tag(th.accent)
                } else {
                    th.text(th.dim)
                },
            ),
            s("  ", th.text(th.muted)),
            s(
                " 2:Günlük & Eğri ",
                if tab == 1 {
                    th.tag(th.accent)
                } else {
                    th.text(th.dim)
                },
            ),
            s("   Bakiye: ", th.text(th.muted)),
            s(format!("${:.2}  ", p.balance), th.strong(th.fg)),
            s(
                format!("PnL {sign}${:.2}  WR {:.0}%", rpnl.abs(), p.win_rate()),
                th.strong(rc),
            ),
        ]),
        Line::from(s("─".repeat(inner.width as usize), th.text(th.rule))),
    ];

    if tab == 0 {
        let side_col = if side == Side::Long { th.up } else { th.down };
        lines.push(Line::from(vec![
            s("Yön (Boşluk): ", th.text(th.dim)),
            s(format!(" {} ", side.label()), th.tag(side_col)),
            s(
                "   (Limit boşsa Piyasa emriyle hemen açılır)",
                th.text(th.faint),
            ),
        ]));
        let lbls = [
            "Limit (boş=Piyasa)",
            "Miktar (baz)",
            "Kaldıraç (x)",
            "Kar Al (TP)",
            "Zarar Kes (SL)",
        ];
        for (i, l) in lbls.iter().enumerate() {
            let is_a = i == active;
            let bg = if is_a { th.sel_bg } else { th.bg };
            lines.push(Line::from(vec![
                s(
                    if is_a { "▸ " } else { "  " },
                    Style::new().fg(th.accent).bg(bg),
                ),
                s(
                    format!("{l:<20}"),
                    Style::new()
                        .fg(if is_a { th.accent } else { th.dim })
                        .bg(bg),
                ),
                s(
                    fields[i].clone(),
                    Style::new().fg(th.fg).bg(bg).add_modifier(Modifier::BOLD),
                ),
                s(
                    if is_a { "_" } else { "" },
                    Style::new().fg(th.accent).bg(bg),
                ),
            ]));
        }
        lines.push(Line::from(s(
            "─".repeat(inner.width as usize),
            th.text(th.rule),
        )));
        lines.push(Line::from(s(
            format!(
                "Açık Pozisyonlar ({}) · Bekleyen Limit Emirleri ({}):",
                p.positions.len(),
                p.orders.len()
            ),
            th.text(th.muted),
        )));
        let sel = cursor.min(p.positions.len().saturating_sub(1));
        for (k, pos) in p.positions.iter().enumerate().take(4) {
            let mark = app
                .symbol_index(&pos.symbol)
                .and_then(|i| app.tickers[i].ready().then_some(app.tickers[i].price))
                .unwrap_or(pos.entry);
            let pnl = pos.pnl(mark);
            let roe = pos.roe_pct(mark);
            let pc = if pnl >= 0.0 { th.up } else { th.down };
            let sg = if pnl >= 0.0 { "+" } else { "-" };
            lines.push(Line::from(vec![
                s(if k == sel { "▸ " } else { "  " }, th.strong(th.accent)),
                s(
                    format!(
                        "{:<9} {} {:.0}x  @ {:.2}  ",
                        pos.symbol,
                        pos.side.label(),
                        pos.leverage,
                        pos.entry
                    ),
                    th.text(th.fg),
                ),
                s(
                    format!("{sg}${:.2} ({})", pnl.abs(), fmt_pct(roe)),
                    th.strong(pc),
                ),
            ]));
        }
        lines.push(Line::from(s(
            "s: ATR hedefleri (SL 1.5× / TP 3×) · e: işlem günlüğünü CSV aktar",
            th.text(th.muted),
        )));
        lines.push(Line::from(s(
            "Enter: aç · c: kapat · Tab: alan · 1/2: sekme · R: sıfırla · Esc: kapat",
            th.text(th.muted),
        )));
    } else {
        let cw = inner.width.saturating_sub(14) as usize;
        lines.push(Line::from(vec![
            s("Equity eğri: ", th.text(th.muted)),
            s(spark_curve(&p.equity_history, cw), th.text(rc)),
        ]));
        lines.push(Line::from(s(
            "─".repeat(inner.width as usize),
            th.text(th.rule),
        )));
        if p.journal.is_empty() {
            lines.push(Line::from(s(
                "Henüz kapanmış paper işlem yok.",
                th.text(th.muted),
            )));
        } else {
            lines.push(Line::from(s(
                format!(
                    " {:<9} {:<6} {:>10} {:>10} {:<7} {:>10} {:>8}",
                    "Sembol", "Yön", "Giriş", "Çıkış", "Neden", "PnL", "ROE"
                ),
                th.text(th.muted),
            )));
            let max_r = inner.height.saturating_sub(7) as usize;
            for j in p.journal.iter().rev().take(max_r) {
                let jc = if j.pnl >= 0.0 { th.up } else { th.down };
                let sg = if j.pnl >= 0.0 { "+" } else { "-" };
                lines.push(Line::from(vec![
                    s(format!(" {:<9} ", j.symbol), th.strong(th.fg)),
                    s(
                        format!("{:<6} ", j.side.label()),
                        th.text(if j.side == Side::Long { th.up } else { th.down }),
                    ),
                    s(
                        format!("{:>10.2} {:>10.2} ", j.entry, j.exit),
                        th.text(th.dim),
                    ),
                    s(format!("{:<7} ", j.reason), th.text(th.accent)),
                    s(
                        format!("{:>10} ", format!("{sg}${:.2}", j.pnl.abs())),
                        th.strong(jc),
                    ),
                    s(format!("{:>8}", fmt_pct(j.roe_pct)), th.text(jc)),
                ]));
            }
        }
        lines.push(Line::from(s(
            "1/2: sekme · R: hesabı $10,000'a sıfırla · Esc: kapat",
            th.text(th.muted),
        )));
    }

    f.render_widget(Paragraph::new(lines), inner);
}

// ---- Uygulama İçi Gösterge Ayarları (I) --------------------------------------------------

fn render_ind_settings_modal(
    f: &mut Frame,
    th: &Theme,
    area: Rect,
    fields: &[String; 11],
    active: usize,
) {
    let w = 52.min(area.width.saturating_sub(4));
    let h = 17.min(area.height.saturating_sub(2));
    let popup = centered(area, w, h);
    if popup.is_empty() {
        return;
    }
    dim_background(f, area, popup, th);
    f.render_widget(Clear, popup);

    let block = modal_block("Gösterge Periyot Ayarları", th);
    let inner = block.inner(popup).inner(Margin::new(2, 1));
    f.render_widget(block, popup);
    if inner.height < 6 {
        return;
    }

    let labels = [
        "SMA 1",
        "SMA 2",
        "SMA 3",
        "EMA 1",
        "EMA 2",
        "EMA 3",
        "Bollinger Periyot",
        "Bollinger Çarpan",
        "RSI Periyot",
        "Supertrend Periyot",
        "Supertrend Çarpan",
    ];
    let mut lines = Vec::new();
    for (i, lbl) in labels.iter().enumerate() {
        let is_a = i == active;
        let bg = if is_a { th.sel_bg } else { th.bg };
        lines.push(Line::from(vec![
            s(
                if is_a { "▸ " } else { "  " },
                Style::new().fg(th.accent).bg(bg),
            ),
            s(
                format!("{lbl:<20}"),
                Style::new()
                    .fg(if is_a { th.accent } else { th.dim })
                    .bg(bg),
            ),
            s(
                fields[i].clone(),
                Style::new().fg(th.fg).bg(bg).add_modifier(Modifier::BOLD),
            ),
            s(
                if is_a { "_" } else { "" },
                Style::new().fg(th.accent).bg(bg),
            ),
        ]));
    }
    lines.push(Line::from(s(
        "Enter: uygula · d: varsayılan · Esc: iptal",
        th.text(th.muted),
    )));
    f.render_widget(Paragraph::new(lines), inner);
}

// ---- Yardım ekranı (?) -------------------------------------------------------------------

const HELP_LEFT: &[(&str, &str)] = &[
    ("Gezinme, Tarama & Masalar", ""),
    ("↑ ↓  Tab", "Sembol değiştir"),
    ("/  x  S", "Ara-ekle · Çıkar · Piyasa Tarayıcı"),
    ("H  K  X", "Isı Haritası · Korelasyon · Borsa Arb"),
    ("R  N  E", "Radar · Fonlama/Genişlik · Derinlik"),
    ("← →  1-9", "Periyot: 1w 1d 4h 1h 30m 15m 5m 1m 1s"),
    ("+ -  [ ]", "Yakınlaştır / Sola-sağa kaydır"),
    ("Home End", "En eski / en yeni mum · Boşluk: takip"),
    ("F1 - F4", "Masalar: Scalp / Swing / MTF / Quant"),
    (":ws save", "Geçerli görünümü masaya kaydet"),
    (",  .", "Defter fiyat gruplama (×1..×500)"),
    ("Fare", "Sürükle · Tekerlek · Shift+Sürükle"),
    (":  Ctrl+S", "Komut paleti · CSV dışa aktar"),
    ("f  r  ? q", "Fare imleci · Yenile · Yardım · Çıkış"),
];

const HELP_RIGHT: &[(&str, &str)] = &[
    ("Göstergeler, Backtest & İşlem", ""),
    ("v  a  e", "Hacim · SMA · EMA"),
    ("b  u  i", "Bollinger · VWAP · RSI/MACD/CVD/Stoch/OI"),
    ("U  M  I", "Supertrend · Divergence · Ayarlar"),
    ("C  Y", "Ichimoku · Piyasa Yapısı (BOS/CHoCH)"),
    ("Z  n", "Oturumlar (Asya/Londra/NY) · Likidasyon"),
    ("V  F", "Hacim Profili (VPVR+POC) · Fibonacci"),
    ("D  T", "Destek/Direnç · Trend (Ctrl+D temizle)"),
    ("c  L  m", "Mum/HA/Çizgi · Log ölçek · Cetvel"),
    ("B", "Anlık Backtest (5 strateji · m: tablo)"),
    ("w  p  t", "Düzen (1/2/4/MTF) · Panel · 6 Tema"),
    ("A", "Alarmlar (fiyat, rsi>70, %1.5)"),
    ("P  O", "Pozisyon / R:R (1.5× ATR) · Portföy"),
    ("J", "Paper Trading · s: ATR hedef · e: CSV"),
];

fn render_help(f: &mut Frame, area: Rect, th: &Theme) {
    let two_col = area.width >= 112;
    let w = if two_col { 116 } else { 62 }.min(area.width.saturating_sub(4));
    let max_rows = if two_col {
        HELP_LEFT.len().max(HELP_RIGHT.len())
    } else {
        HELP_LEFT.len() + HELP_RIGHT.len()
    };
    let h = (max_rows as u16 + 4).min(area.height.saturating_sub(2));
    let popup = centered(area, w, h);
    if popup.is_empty() {
        return;
    }

    dim_background(f, area, popup, th);
    f.render_widget(Clear, popup);

    let title = format!("Tuşlar ve Kısayollar · tui-btc v{VERSION}");
    let block = modal_block(&title, th);
    let inner = block.inner(popup).inner(Margin::new(2, 1));
    f.render_widget(block, popup);

    let fmt_list = |items: &[(&str, &str)], max_h: usize| -> Vec<Line<'static>> {
        items
            .iter()
            .take(max_h)
            .map(|(k, d)| {
                let section = d.is_empty() && !k.is_empty();
                let ks = if section {
                    th.strong(th.accent)
                } else {
                    th.strong(th.fg)
                };
                Line::from(vec![s(format!("{k:<11}"), ks), s(*d, th.text(th.dim))])
            })
            .collect()
    };

    if two_col {
        let cols = Layout::horizontal([
            Constraint::Percentage(50),
            Constraint::Length(2),
            Constraint::Percentage(50),
        ])
        .split(inner);
        f.render_widget(
            Paragraph::new(fmt_list(HELP_LEFT, inner.height as usize)),
            cols[0],
        );
        f.render_widget(
            Paragraph::new(fmt_list(HELP_RIGHT, inner.height as usize)),
            cols[2],
        );
    } else {
        let combined: Vec<(&str, &str)> =
            HELP_LEFT.iter().chain(HELP_RIGHT.iter()).copied().collect();
        f.render_widget(
            Paragraph::new(fmt_list(&combined, inner.height as usize)),
            inner,
        );
    }
}
