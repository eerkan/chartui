//! Mouse: navigation, clicking, wheel, dragging and the ruler.

use super::Effect;
use super::dialogs::open_alert_modal;
use super::dialogs::open_position_modal;
use super::dialogs::open_scanner;
use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

use ratatui::layout::Position;

use crate::app::{App, Drag, Modal, Ruler, Severity};
use crate::t;

use crate::chart::ChartGeom;

use crate::ui::{Hit, HitAreas, Toggle};

pub(super) fn hovered_price_and_time(app: &App, geom: Option<ChartGeom>) -> Option<(i64, f64)> {
    let g = geom?;
    // The geometry works on the (aggregated) candles shown in the drawing
    let shown = app.shown();
    let candles = shown.candles();
    if candles.is_empty() {
        return None;
    }
    match app.view.hover {
        Some((mx, my)) if g.plot.contains(Position::new(mx, my)) => {
            let ci = g.candle_at(mx)?;
            let c = candles.get(g.start + ci)?;
            let price = if my < g.plot.y + g.price_h {
                g.price_at((my - g.plot.y) as i64 * 2)
            } else {
                c.close
            };
            Some((c.open_time, price))
        }
        _ => candles.last().map(|c| (c.open_time, c.close)),
    }
}

pub(super) fn toggle_ruler(app: &mut App, geom: Option<ChartGeom>) {
    if app.view.ruler.is_some() {
        app.view.ruler = None;
        return;
    }
    let Some(g) = geom else { return };
    let shown = app.shown();
    let candles = shown.candles();
    if candles.is_empty() {
        return;
    }
    let (idx, price) = match app.view.hover {
        Some((mx, my)) if g.plot.contains(Position::new(mx, my)) => {
            // `g` is the geometry of the last frame; between that frame and this key press the
            // symbol or timeframe may have changed and the array shrunk. The index is clamped
            // into the current array.
            let i = g
                .candle_at(mx)
                .map_or(g.start + g.n.saturating_sub(1), |ci| g.start + ci);
            let i = i.min(candles.len() - 1);
            let p = if my < g.plot.y + g.price_h {
                g.price_at((my - g.plot.y) as i64 * 2)
            } else {
                candles[i].close
            };
            (i, p)
        }
        _ => {
            let i = candles.len() - 1;
            (i, candles[i].close)
        }
    };
    // Ruler endpoints are stored in the raw series: zooming rebuilds the shown array
    let Some(idx) = shown.raw_of(idx) else {
        return;
    };
    app.view.ruler = Some(Ruler {
        anchor_idx: idx,
        anchor_price: price,
        current_idx: idx,
        current_price: price,
        dragging: false,
    });
    app.toast(
        Severity::Info,
        t!("Ruler on — move the mouse, m/Esc to close"),
    );
}

// ---- Mouse -------------------------------------------------------------------------------

/// Handles the mouse event; `hits` are the clickable areas from the last draw.
pub fn on_mouse(app: &mut App, m: &MouseEvent, hits: &HitAreas) -> Effect {
    if !matches!(app.modal, Modal::None) {
        if matches!(m.kind, MouseEventKind::Down(_)) {
            app.modal = Modal::None;
        }
        return Effect::None;
    }
    let (x, y) = (m.column, m.row);
    let under = hits.geom.filter(|g| g.plot.contains(Position::new(x, y)));
    let in_chart = under.is_some();

    match m.kind {
        MouseEventKind::Moved => {
            app.view.hover = in_chart.then_some((x, y));
            if let (Some(mut r), Some(g)) = (app.view.ruler, under)
                && !r.dragging
                && y < g.plot.y + g.price_h
                && let Some(ci) = g.candle_at(x)
                && let Some(idx) = app.shown().raw_of(g.start + ci)
            {
                r.current_idx = idx;
                r.current_price = g.price_at((y - g.plot.y) as i64 * 2);
                app.view.ruler = Some(r);
            }
        }

        MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
            // Up = zoom in. The wheel on the chart and time axis zooms time and keeps the candle
            // under the cursor in place; on the price axis (or with Shift+wheel on the chart) it
            // zooms the price and keeps the price under the cursor in place.
            let Some(g) = hits.geom else {
                return Effect::None;
            };
            let on_time_axis = y == g.time_y() && x >= g.plot.x && x < g.right();
            let on_price_axis = x >= g.right() && y >= g.plot.y && y < g.plot.y + g.price_h;
            let price_zoom =
                on_price_axis || (under.is_some() && m.modifiers.contains(KeyModifiers::SHIFT));
            if !(price_zoom || under.is_some() || on_time_axis) {
                return Effect::None;
            }
            // Trackpads and momentum wheels send dozens of events in one gesture; applying all
            // of them makes the zoom stick to one end in a single sweep. A minimum interval is
            // kept between steps; events in between count as the same gesture.
            if !app.wheel_zoom_ready() {
                return Effect::None;
            }
            let steps = i32::from(m.kind == MouseEventKind::ScrollDown) * 2 - 1;
            if price_zoom {
                app.zoom_price(
                    steps,
                    Some(g.price_at((y - g.plot.y) as i64 * 2)),
                    g.start,
                    g.n,
                );
            } else {
                app.sync_visible(g.plot.width);
                app.zoom_at(steps, Some(g.right() - 1 - x), g.plot.width);
            }
        }

        MouseEventKind::Down(MouseButton::Left) => {
            if let Some(hit) = hits.hit_at(x, y) {
                match hit {
                    Hit::Symbol(i) => app.set_symbol(i),
                    Hit::Timeframe(i) => app.set_timeframe(i),
                    Hit::Toggle(Toggle::Volume) => {
                        app.view.show_volume = !app.view.show_volume;
                        app.config_dirty = true;
                    }
                    Hit::Toggle(Toggle::Ma) => {
                        app.view.show_ma = !app.view.show_ma;
                        app.config_dirty = true;
                    }
                    Hit::Toggle(Toggle::SubPane) => {
                        app.view.sub_pane = app.view.sub_pane.next();
                        app.config_dirty = true;
                    }
                    Hit::Toggle(Toggle::Layout) => {
                        app.view.layout = app.view.layout.next();
                        app.config_dirty = true;
                    }
                    Hit::Toggle(Toggle::Theme) => {
                        app.view.theme = app.view.theme.next();
                        app.config_dirty = true;
                        app.toast(Severity::Info, t!("Theme: {}", app.view.theme.name()));
                    }
                    Hit::Toggle(Toggle::Panel) => {
                        let on = app.view.panel.unwrap_or(true);
                        app.view.panel = Some(!on);
                        app.config_dirty = true;
                    }
                    Hit::Search => {
                        app.modal = Modal::Search {
                            query: String::new(),
                            cursor: 0,
                        }
                    }
                    Hit::Scanner => open_scanner(app),
                    Hit::Alert => open_alert_modal(app, hits.geom),
                    Hit::Position => {
                        if app.view.replay.is_some() {
                            app.toast(
                                Severity::Error,
                                t!("Paper trading and positions are off during a replay"),
                            );
                        } else {
                            open_position_modal(app);
                        }
                    }
                    Hit::Help => app.modal = Modal::Help,
                    Hit::Quit => return Effect::Quit,
                }
                return Effect::None;
            }

            // Dragging the price axis pans the scale vertically (content follows the cursor)
            if let Some(g) = hits.geom
                && x >= g.right()
                && y >= g.plot.y
                && y < g.plot.y + g.price_h
            {
                app.view.price_drag = Some(y);
                return Effect::None;
            }

            if m.modifiers.contains(KeyModifiers::SHIFT) {
                if let Some(g) = under
                    && y < g.plot.y + g.price_h
                    && let Some(ci) = g.candle_at(x)
                    && let Some(idx) = app.shown().raw_of(g.start + ci)
                {
                    let p = g.price_at((y - g.plot.y) as i64 * 2);
                    app.view.ruler = Some(Ruler {
                        anchor_idx: idx,
                        anchor_price: p,
                        current_idx: idx,
                        current_price: p,
                        dragging: true,
                    });
                    return Effect::None;
                }
            } else if app.view.ruler.is_some() {
                app.view.ruler = None;
            }

            app.view.drag = in_chart.then_some(Drag {
                start_x: x,
                start_offset: app.view.offset,
            });
            app.view.hover = in_chart.then_some((x, y));
        }

        MouseEventKind::Up(MouseButton::Left) => {
            app.view.drag = None;
            app.view.price_drag = None;
            if let Some(r) = &mut app.view.ruler {
                r.dragging = false;
            }
        }

        MouseEventKind::Drag(MouseButton::Left) => {
            if let (Some(last_y), Some(g)) = (app.view.price_drag, hits.geom) {
                // Dragging up moves the content up: the visible range pans down
                let rows = (y as i64 - last_y as i64) as f64 / f64::from(g.price_h.max(1));
                app.pan_price(rows, g.start, g.n);
                app.view.price_drag = Some(y);
                return Effect::None;
            }
            if let (Some(mut r), Some(g)) = (app.view.ruler, under)
                && r.dragging
                && y < g.plot.y + g.price_h
            {
                if let Some(ci) = g.candle_at(x)
                    && let Some(idx) = app.shown().raw_of(g.start + ci)
                {
                    r.current_idx = idx;
                    r.current_price = g.price_at((y - g.plot.y) as i64 * 2);
                    app.view.ruler = Some(r);
                }
                app.view.hover = Some((x, y));
                return Effect::None;
            }
            if let (Some(d), Some(g)) = (app.view.drag, hits.geom) {
                // Panning is in shown candles; with aggregation on a candle is `agg` raw candles
                let moved = ((d.start_x as i64 - x as i64) as f64 / g.pitch as f64).round() as i64;
                app.set_offset(d.start_offset as i64 - moved * app.agg() as i64);
                app.view.drag = Some(d);
            }
            app.view.hover = in_chart.then_some((x, y));
        }

        _ => {}
    }
    Effect::None
}
