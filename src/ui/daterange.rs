//! Date range modal (`d`): go to candles within a specific date range.

use super::layout::draw_line;
use super::layout::modal_frame;
use super::layout::s;

use ratatui::Frame;

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Wrap};

/// Size of the dialog on a terminal that has room for it: wide enough for its longest line, an
/// error message of a range, in every language.
const WIDTH: u16 = 70;
const HEIGHT: u16 = 12;

/// The first of `variants` (longest first) that fits into `width` columns; an empty text when
/// none does.
fn fitting<'a>(width: u16, variants: &[&'a str]) -> &'a str {
    variants
        .iter()
        .find(|text| Line::raw(**text).width() <= usize::from(width))
        .copied()
        .unwrap_or("")
}

use crate::app::{App, RangePlan, TIMEFRAMES, fmt_plan, now_ms, plan_range, resolve_range};
use crate::t;

use crate::theme::Theme;

/// The range and its plan as shown by the fields; `None` while the texts do not yet form a valid range.
fn preview(app: &App, fields: &[String; 2]) -> Option<(i64, i64, RangePlan)> {
    let (start, end) = resolve_range(&fields[0], &fields[1], now_ms()).ok()?;
    let plan = plan_range(start, end, app.timeframe)?;
    Some((start, end, plan))
}

pub(super) fn render_date_range_modal(
    f: &mut Frame,
    app: &App,
    th: &Theme,
    area: Rect,
    fields: &[String; 2],
    tab: u8,
    error: Option<&str>,
) {
    let w = WIDTH.min(area.width.saturating_sub(4));
    let h = HEIGHT.min(area.height.saturating_sub(2));
    let title = t!("Date Range · {}", app.info().pair);
    let Some(inner) = modal_frame(f, area, th, &title, w, h) else {
        return;
    };
    if inner.height < 7 {
        return;
    }

    let rows = Layout::vertical([
        // Timeframe and clock note, the two fields, the preview (or error) with its note, the
        // presets, a spacer, the key hint
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .split(inner);

    // Hints take the longest of their variants that fits; Esc always stays visible in the key hint
    let w = inner.width;
    let tf = app.tf().label;
    let after_tf = w.saturating_sub((t!("Timeframe: ").len() + tf.len()) as u16);
    let clock_hint = fitting(
        after_tf,
        &[
            t!("   Times are local · empty end = now"),
            t!("   Local time · empty end = now"),
        ],
    );
    draw_line(
        f,
        vec![
            s(t!("Timeframe: "), th.text(th.muted)),
            s(tf.to_string(), th.strong(th.fg)),
            s(clock_hint, th.text(th.faint)),
        ],
        rows[0],
    );

    // Two text fields: the active one is highlighted and carries the cursor
    for (k, label) in [t!("Start"), t!("End")].into_iter().enumerate() {
        let active = usize::from(tab == 1) == k;
        let (label_st, text_st) = if active {
            (th.strong(th.accent), th.strong(th.fg))
        } else {
            (th.text(th.muted), th.text(th.fg))
        };
        let mut spans = vec![
            s(format!("{label:<11}"), label_st),
            s(fields[k].clone(), text_st),
        ];
        if active {
            spans.push(s("_", th.strong(th.accent)));
        }
        draw_line(f, spans, rows[1 + k]);
    }

    match (error, preview(app, fields)) {
        // An error raised on Enter is shown in red; a long one flows onto the note row below
        (Some(msg), _) => {
            let area = Rect {
                height: rows[3].height + rows[4].height,
                ..rows[3]
            };
            f.render_widget(
                Paragraph::new(Line::from(s(msg.to_string(), th.strong(th.down))))
                    .wrap(Wrap { trim: false }),
                area,
            );
        }
        // The user is told in advance how many candles will show, and on which timeframe when
        // the range needs another one
        (None, Some((a, b, plan))) => {
            draw_line(f, vec![s(fmt_plan(a, b, plan), th.strong(th.fg))], rows[3]);
            if plan.switched {
                let note = t!("   (switching to {} timeframe)", TIMEFRAMES[plan.tf].label);
                draw_line(f, vec![s(note, th.strong(th.accent))], rows[4]);
            }
        }
        (None, None) => draw_line(
            f,
            vec![s(
                t!("Format: 2024-03-10 · 2024-03-10 14:30"),
                th.text(th.faint),
            )],
            rows[3],
        ),
    }

    let presets = fitting(
        w,
        &[
            t!("d: last day · w: last week · m: last month · y: year start"),
            t!("d day · w week · m month · y year start"),
        ],
    );
    draw_line(f, vec![s(presets, th.text(th.faint))], rows[5]);
    let keys = fitting(
        w,
        &[
            t!("Enter: go · Tab: field · Ctrl+U: clear · Esc: close"),
            "Enter · Tab · Ctrl+U · Esc",
        ],
    );
    draw_line(f, vec![s(keys, th.text(th.faint))], rows[7]);
}
