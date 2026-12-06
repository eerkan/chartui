//! Screen layout: header (OI, L/S, Basis), single/multi/MTF chart, side panel (order book +
//! tape + wall + liquidation + ticker strip), shortcut bar, and interactive windows
//! (search, scanner, portfolio, alert, R:R position, command palette, help).

mod alert;
mod backtest;
mod correlation;
mod daterange;
mod depth;
mod exchanges;
mod footer;
mod funding;
mod header;
mod heatmap;
mod help;
mod ind_settings;
mod layout;
mod pane;
mod panel;
mod paper;
mod portfolio;
mod position;
mod radar;
mod scanner;
mod search;

use alert::render_alert_modal;
use backtest::render_backtest_modal;
use correlation::render_correlation_modal;
use daterange::render_date_range_modal;
use depth::render_depth_modal;
use exchanges::render_exchanges_modal;
use footer::render_command_bar;
use footer::render_footer;
use funding::render_funding_modal;
use header::render_header;
use header::render_too_small;
use heatmap::render_heatmap_modal;
use help::render_help;
use ind_settings::render_ind_settings_modal;
use layout::paint;
use layout::panel_is_on;
use layout::pct;
use pane::render_chart;
use pane::render_pane;
use panel::render_panel;
use paper::render_paper_modal;
use portfolio::render_portfolio_modal;
use position::render_position_modal;
use radar::render_radar_modal;
use scanner::render_scanner_modal;
use search::render_search_modal;

use ratatui::Frame;

use ratatui::layout::{Constraint, Layout, Margin, Position, Rect};

use ratatui::style::{Color, Style};

use ratatui::text::Span;

use crate::app::{App, LayoutMode, MTF_TIMEFRAMES, Modal};

use crate::chart::ChartGeom;

use crate::theme::Theme;

/// Target width of the side panel (columns)
pub const PANEL_W: u16 = 40;

const PANEL_AUTO_W: u16 = 118;

const PANEL_MIN_W: u16 = 96;

const MIN_W: u16 = 56;

const MIN_H: u16 = 16;

const GAP: u16 = 2;

// ---- Clickable areas ------------------------------------------------------------

/// Toggle button in the top bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Toggle {
    /// Volume pane
    Volume,
    /// Moving averages
    Ma,
    /// Auxiliary indicator pane
    SubPane,
    /// Multi-chart layout
    Layout,
    /// Theme
    Theme,
    /// Side panel
    Panel,
}

/// Clickable UI element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    /// Symbol tab (index)
    Symbol(usize),
    /// Timeframe chip (index)
    Timeframe(usize),
    /// Toggle button
    Toggle(Toggle),
    /// Symbol search button
    Search,
    /// Scanner button
    Scanner,
    /// Alert button
    Alert,
    /// Position button
    Position,
    /// Help button
    Help,
    /// Quit button
    Quit,
}

/// Positions of the clickable areas in the last draw.
#[derive(Clone, Debug, Default)]
pub struct HitAreas {
    items: Vec<(Hit, Rect)>,
    /// Area covered by the chart
    pub chart: Rect,
    /// Chart geometry of the last draw; `None` if the area is too small
    pub geom: Option<ChartGeom>,
}

// ----------------------------------------------------------------------------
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
    /// All clickable areas with their rectangles.
    pub fn hits(&self) -> &[(Hit, Rect)] {
        &self.items
    }
    /// Clickable item at the given point; `None` if none.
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

// ---- Row building helpers ----------------------------------------------------------

struct Seg {
    prio: u8,
    spans: Vec<Span<'static>>,
    hit: Option<Hit>,
}

// ---- Main layout ----------------------------------------------------------------------

/// Draws the entire screen and returns the clickable areas.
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
        Modal::Backtest {
            strategy,
            matrix,
            sweep,
        } => {
            render_backtest_modal(f, app, th, area, *strategy, *matrix, *sweep);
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
        Modal::DateRange { fields, tab, error } => {
            render_date_range_modal(f, app, th, area, fields, *tab, error.as_deref());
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
            // Four timeframes of the same symbol: 4h, 1h, 15m, 1m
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
