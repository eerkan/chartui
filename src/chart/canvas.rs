//! Buffer building blocks: cell writing, clipping, blank-spot search and block-glyph curves.

use super::ChartGeom;

use ratatui::buffer::Buffer;

use ratatui::layout::Position;

use ratatui::style::Style;

use crate::app::Candle;

/// Largest finite volume in the window; `0` when there is no valid value.
#[must_use]
pub(super) fn max_volume(slice: &[Candle]) -> f64 {
    slice
        .iter()
        .map(|c| c.volume)
        .filter(|v| v.is_finite())
        .fold(0.0, f64::max)
}

pub(super) fn put(buf: &mut Buffer, x: u16, y: u16, sym: &str, style: Style) {
    if let Some(c) = buf.cell_mut(Position::new(x, y)) {
        c.set_symbol(sym);
        c.set_style(style);
    }
}

pub(super) fn put_str_clamped(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    max_x: u16,
    text: &str,
    style: Style,
) {
    for (offset, ch) in text.chars().enumerate() {
        let Some(cx) = u16::try_from(offset)
            .ok()
            .and_then(|off| x.checked_add(off))
        else {
            break;
        };
        if cx >= max_x {
            break;
        }
        if let Some(c) = buf.cell_mut(Position::new(cx, y)) {
            let mut s = [0u8; 4];
            c.set_symbol(ch.encode_utf8(&mut s));
            c.set_style(style);
        }
    }
}

pub(super) fn blank(buf: &Buffer, x: u16, y: u16) -> bool {
    buf.cell(Position::new(x, y))
        .is_some_and(|c| matches!(c.symbol(), " " | "┄" | "┊" | "░" | "▒"))
}

pub(super) fn row_of(hr: i64) -> u16 {
    (hr / 2).max(0) as u16
}

pub(super) fn tag(buf: &mut Buffer, x: u16, y: u16, w: u16, text: &str, style: Style) {
    for i in 0..w {
        if let Some(c) = buf.cell_mut(Position::new(x + i, y)) {
            c.reset();
            c.set_symbol(" ");
            c.set_style(style);
        }
    }
    let len = text.chars().count() as u16;
    let start = if len < w { x + w - 1 - len } else { x };
    put_str_clamped(buf, start, y, x + w, text, style);
}

pub(super) fn axis_label(buf: &mut Buffer, g: ChartGeom, y: u16, text: &str, style: Style) {
    let x = g
        .area
        .right()
        .saturating_sub(text.chars().count() as u16 + 1)
        .max(g.right());
    put_str_clamped(buf, x, y, g.area.right(), text, style);
}

/// Does the cell hold the text of another label? Candle, curve and fill glyphs (block, line,
/// shading) do not count as text: a label may be drawn over them. An existing label is not overwritten.
fn cell_has_text(buf: &Buffer, x: u16, y: u16) -> bool {
    buf.cell(Position::new(x, y)).is_some_and(|c| {
        c.symbol().chars().next().is_some_and(|ch| {
            ch.is_alphanumeric() || matches!(ch, '%' | '.' | ',' | ':' | '★' | '◆')
        })
    })
}

/// Writes a short label in the row: the left edge first; the right edge if another label sits
/// there. Writes nothing and returns `false` when both ends hold labels. Draws over candles freely.
pub(super) fn put_tag_in_free_spot(
    buf: &mut Buffer,
    g: ChartGeom,
    y: u16,
    text: &str,
    style: Style,
) -> bool {
    let w = text.chars().count() as u16;
    if w == 0 || g.plot.width <= w + 2 {
        return false;
    }
    let left = g.plot.x + 1;
    let right = g.right() - w - 1;
    let is_free = |x: u16| (x..x + w).all(|cx| !cell_has_text(buf, cx, y));
    let (left_free, right_free) = (is_free(left), right > left && is_free(right));
    if left_free {
        put_str_clamped(buf, left, y, g.right(), text, style);
        true
    } else if right_free {
        put_str_clamped(buf, right, y, g.right(), text, style);
        true
    } else {
        false
    }
}

pub(super) fn body_rows(g: ChartGeom, c: &Candle) -> (i64, i64) {
    let mut top = g.y2(c.open.max(c.close));
    let mut bot = g.y2(c.open.min(c.close));
    if top >= bot {
        if bot > 0 {
            top = bot - 1;
        } else {
            bot = top + 1;
        }
    }
    (top, bot)
}

pub(super) fn draw_curve(
    buf: &mut Buffer,
    g: ChartGeom,
    values: &[Option<f64>],
    top_y: u16,
    height_rows: u16,
    map_hr: impl Fn(f64) -> i64,
    style: Style,
) {
    let w = g.plot.width as usize;
    if w == 0 || height_rows == 0 {
        return;
    }
    let max_half_rows = height_rows as i64 * 2 - 1;
    let mut px = vec![0u8; w * height_rows as usize];

    let mut plot = |x: u16, hr: i64| {
        if x < g.plot.x || x >= g.right() {
            return;
        }
        let hr = hr.clamp(0, max_half_rows);
        let idx = (x - g.plot.x) as usize + (hr / 2) as usize * w;
        px[idx] |= 1 << (hr % 2);
        let sym = match px[idx] {
            3 => "█",
            1 => "▀",
            _ => "▄",
        };
        put(buf, x, top_y + row_of(hr), sym, style);
    };

    let mut prev: Option<(u16, i64)> = None;
    for (i, val) in values.iter().enumerate().take(g.n) {
        let Some(v) = val.filter(|v| v.is_finite()) else {
            prev = None;
            continue;
        };
        let (x, hr) = (g.center_x(i), map_hr(v));
        if let Some((px0, phr)) = prev {
            for sx in px0 + 1..x {
                let t = (sx - px0) as f64 / (x - px0) as f64;
                let shr = (phr as f64 + (hr as f64 - phr as f64) * t).round() as i64;
                plot(sx, shr);
            }
            for shr in hr.min(phr)..=hr.max(phr) {
                plot(x, shr);
            }
        } else {
            plot(x, hr);
        }
        prev = Some((x, hr));
    }
}
