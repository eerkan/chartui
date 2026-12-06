//! Drawing building blocks: line and segment composition, boxes, opening and background
//! helpers.

use super::GAP;
use super::Hit;
use super::PANEL_AUTO_W;
use super::PANEL_MIN_W;
use super::Seg;
use chrono::{Local, TimeZone};

use ratatui::Frame;

use ratatui::layout::{Alignment, Margin, Position, Rect};

use ratatui::style::Style;

use ratatui::text::{Line, Span};

use ratatui::widgets::block::BorderType;

use ratatui::widgets::{Block, Clear, Paragraph};

use crate::app::{App, LayoutMode};

use crate::theme::Theme;

const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

// ----------------------------------------------------------------------------
impl Seg {
    pub(super) const fn new(prio: u8, spans: Vec<Span<'static>>, hit: Option<Hit>) -> Self {
        Self { prio, spans, hit }
    }
    pub(super) fn w(&self) -> u16 {
        spans_w(&self.spans)
    }
}

pub(super) fn s(text: impl Into<String>, style: Style) -> Span<'static> {
    Span::styled(text.into(), style)
}

pub(super) fn spans_w(spans: &[Span]) -> u16 {
    spans.iter().map(|s| s.width() as u16).sum()
}

pub(super) fn compose_gap(
    segs: &[Seg],
    width: u16,
    gap_w: u16,
) -> (Vec<Span<'static>>, Vec<(Hit, u16, u16)>) {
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

pub(super) fn compose(segs: &[Seg], width: u16) -> (Vec<Span<'static>>, Vec<(Hit, u16, u16)>) {
    compose_gap(segs, width, GAP)
}

pub(super) const fn line_rect(area: Rect, n: u16) -> Rect {
    Rect::new(area.x, area.y + n, area.width, 1)
}

/// Percent `p` of width `w`; the multiplication is done in `u32` so wide terminals do not
/// overflow.
pub(super) fn pct(w: u16, p: u16) -> u16 {
    (u32::from(w) * u32::from(p) / 100) as u16
}

/// Text of character width `w`; if longer, the last character is replaced with `…`.
/// This keeps long contract names (`1000000BABYDOGEUSDT`) from shifting table columns.
pub(super) fn fit(text: &str, w: usize) -> String {
    if text.chars().count() <= w {
        format!("{text:<w$}")
    } else {
        text.chars()
            .take(w.saturating_sub(1))
            .chain(std::iter::once('…'))
            .collect()
    }
}

pub(super) fn hsplit(area: Rect, right_w: u16) -> (Rect, Rect) {
    let right_w = right_w.min(area.width);
    (
        Rect::new(area.x, area.y, area.width - right_w, area.height),
        Rect::new(area.x + area.width - right_w, area.y, right_w, area.height),
    )
}

pub(super) fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let (w, h) = (w.min(area.width), h.min(area.height));
    Rect::new(
        area.x + (area.width - w) / 2,
        area.y + (area.height - h) / 2,
        w,
        h,
    )
}

/// A part of a line that is shown whole or not at all: a label with its value.
pub(super) type Part = Vec<Span<'static>>;

/// A part of the right side of a row: how it is written, and a shorter form for a narrow row.
pub(super) type Choice = (Part, Option<Part>);

/// The width of the parts together.
pub(super) fn parts_w(parts: &[Part]) -> u16 {
    parts.iter().map(|part| spans_w(part)).sum()
}

/// The first parts that fit into `max` columns: the first one that does not fit ends the line.
pub(super) fn leading_parts(parts: &[Part], max: u16) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    let mut used = 0u16;
    for part in parts {
        let w = spans_w(part);
        if used.saturating_add(w) > max {
            break;
        }
        spans.extend(part.iter().cloned());
        used += w;
    }
    spans
}

/// Divides a row between a left line and a right line. The right line is a list of parts in
/// order of importance and is shown whole or not at all: nothing is cut in the middle. It takes
/// the space the left line (of natural width `left_w`) does not need; when there is none for
/// its first part, that part alone is still shown when it fits in 40 per cent of the row, in
/// its shorter form when it has one. Returns the area of the left line, the spans of the right
/// line and its area.
pub(super) fn split_row(
    area: Rect,
    left_w: u16,
    right: &[Choice],
) -> (Rect, Vec<Span<'static>>, Rect) {
    let gap = if right.is_empty() || left_w == 0 {
        0
    } else {
        GAP
    };
    let spare = area.width.saturating_sub(left_w + gap);
    let fits = |part: &Part, max: u16| spans_w(part) <= max;
    let first_fits = |max: u16| {
        right.first().is_some_and(|(full, short)| {
            fits(full, max) || short.as_ref().is_some_and(|p| fits(p, max))
        })
    };
    let (cap, spare_only) = if first_fits(spare) {
        (spare, false)
    } else {
        (pct(area.width, 40), true)
    };
    let mut kept = Vec::new();
    let mut used = 0u16;
    for (full, short) in right {
        // Without room to spare the right line shows its most important part, nothing more
        if spare_only && !kept.is_empty() {
            break;
        }
        let rest = cap.saturating_sub(used);
        if fits(full, rest) {
            kept.extend(full.iter().cloned());
            used += spans_w(full);
        } else if let Some(part) = short
            && fits(part, rest)
        {
            kept.extend(part.iter().cloned());
            used += spans_w(part);
        } else {
            break;
        }
    }
    // Blank spans at the end only separated the right line from a part that was left out
    while kept.last().is_some_and(|sp| sp.content.trim().is_empty()) {
        if let Some(w) = kept.last().map(|sp| sp.width() as u16) {
            used = used.saturating_sub(w);
        }
        kept.pop();
    }
    let right_w = if kept.is_empty() { 0 } else { used + gap };
    let (l, r) = hsplit(area, right_w);
    (l, kept, r)
}

pub(super) fn draw_line(f: &mut Frame, spans: Vec<Span<'static>>, area: Rect) {
    if area.is_empty() {
        return;
    }
    f.render_widget(Paragraph::new(Line::from(spans)), area);
}

pub(super) fn draw_line_right(f: &mut Frame, spans: Vec<Span<'static>>, area: Rect) {
    if area.is_empty() {
        return;
    }
    f.render_widget(
        Paragraph::new(Line::from(spans)).alignment(Alignment::Right),
        area,
    );
}

pub(super) fn paint(f: &mut Frame, rect: Rect, style: Style) {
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

pub(super) fn pad(text: &str, w: u16) -> String {
    let len = text.chars().count();
    if len as u16 >= w {
        text.chars().take(w as usize).collect()
    } else {
        format!("{}{text}", " ".repeat(w as usize - len))
    }
}

pub(super) const fn spinner(now: i64) -> &'static str {
    SPINNER[(now.div_euclid(100) % SPINNER.len() as i64) as usize]
}

pub(super) fn fmt_hms(ms: i64) -> String {
    Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|d| d.format("%H:%M:%S").to_string())
        .unwrap_or_default()
}

pub(super) fn panel_is_on(app: &App, term_w: u16) -> bool {
    let auto_w = match app.view.layout {
        LayoutMode::Grid4 | LayoutMode::Mtf4 => 180,
        _ => PANEL_AUTO_W,
    };
    term_w >= PANEL_MIN_W && app.view.panel.unwrap_or(term_w >= auto_w)
}

// ---- Common window helpers ----------------------------------------------------------

pub(super) fn dim_background(f: &mut Frame, area: Rect, popup: Rect, th: &Theme) {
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

/// Window skeleton: draws a titled box of size `w × h` centered in `area` with the
/// background dimmed; returns the inner area. If there is no room, returns `None` without
/// drawing anything.
pub(super) fn modal_frame(
    f: &mut Frame,
    area: Rect,
    th: &Theme,
    title: &str,
    w: u16,
    h: u16,
) -> Option<Rect> {
    let popup = centered(area, w, h);
    if popup.is_empty() {
        return None;
    }
    dim_background(f, area, popup, th);
    f.render_widget(Clear, popup);
    let block = modal_block(title, th);
    let inner = block.inner(popup).inner(Margin::new(2, 1));
    f.render_widget(block, popup);
    Some(inner)
}

pub(super) fn modal_block<'a>(title: &'a str, th: &Theme) -> Block<'a> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(th.text(th.accent))
        .title(
            Line::from(s(format!(" {title} "), th.strong(th.accent))).alignment(Alignment::Center),
        )
        .style(Style::new().fg(th.fg).bg(th.bg))
}

// ---- Order Book Depth Chart (E) ----------------------------------------------------

/// Writes a symbol into a single cell (does nothing on overflow)
pub(super) fn cell(f: &mut Frame, x: u16, y: u16, sym: &str, style: Style) {
    if let Some(c) = f.buffer_mut().cell_mut(Position::new(x, y)) {
        c.set_symbol(sym);
        c.set_style(style);
    }
}
