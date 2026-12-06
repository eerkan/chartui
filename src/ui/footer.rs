//! Bottom bar: shortcut hints, status line, and the command palette bar.

use super::GAP;
use super::Hit;
use super::HitAreas;
use super::Seg;
use super::Toggle;
use super::header::status_spans;
use super::layout::compose;
use super::layout::draw_line;
use super::layout::draw_line_right;
use super::layout::hsplit;
use super::layout::line_rect;
use super::layout::paint;
use super::layout::panel_is_on;
use super::layout::s;
use super::layout::spans_w;

use ratatui::Frame;

use ratatui::layout::Rect;

use ratatui::style::{Modifier, Style};

use ratatui::text::Span;

use ratatui::widgets::Clear;

use crate::VERSION;
use crate::t;

use crate::app::{App, LayoutMode, Severity, SubPane, now_ms};

use crate::theme::Theme;

// ---- Shortcut bar ----------------------------------------------------------------------

pub(super) fn render_footer(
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
        t!("off")
    } else {
        app.view.sub_pane.label()
    };
    let segs = vec![
        Seg::new(10, vec![key("/"), lbl(t!("find"))], Some(Hit::Search)),
        Seg::new(9, vec![key("S"), lbl(t!("scan"))], Some(Hit::Scanner)),
        Seg::new(8, vec![key("↑↓"), lbl(t!("symbol"))], None),
        Seg::new(8, vec![key("←→"), lbl(t!("pan"))], None),
        Seg::new(4, vec![key("1-9"), lbl(t!("tf"))], None),
        toggle(6, Toggle::Volume, "v", t!("vol"), app.view.show_volume),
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
        toggle(6, Toggle::Panel, "p", t!("panel"), panel_on),
        Seg::new(
            5,
            vec![key("t"), lbl(t!("theme"))],
            Some(Hit::Toggle(Toggle::Theme)),
        ),
        Seg::new(5, vec![key("A"), lbl(t!("alert"))], Some(Hit::Alert)),
        Seg::new(4, vec![key("P"), lbl(t!("pos"))], Some(Hit::Position)),
        Seg::new(4, vec![key(":"), lbl(t!("cmd"))], None),
        Seg::new(8, vec![key("?"), lbl(t!("help"))], Some(Hit::Help)),
        Seg::new(9, vec![key("q"), lbl(t!("quit"))], Some(Hit::Quit)),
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
    // The version stays visible on this line at every size; on a very narrow terminal the
    // theme name is truncated from the end of the row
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
            t!(" · ⚑ {} alert{:p}", active_alerts)
        } else {
            String::new()
        };
        vec![s(
            t!(
                "{} · {} · {} candle{:p}{}",
                app.info().pair,
                app.tf().label,
                app.total(),
                extra
            ),
            th.text(th.faint),
        )]
    };
    let right_w = (spans_w(&right) + GAP).min(r2.width.saturating_sub(left_w + GAP));
    let (l, r) = hsplit(r2, right_w);
    draw_line(f, left, l);
    draw_line_right(f, right, r);
}

// ---- Command Palette (:) --------------------------------------------------------------------

pub(super) fn render_command_bar(f: &mut Frame, th: &Theme, footer_area: Rect, input: &str) {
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
