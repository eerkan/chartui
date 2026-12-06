//! Shortcuts that open windows and the open/close announcements.

use crate::app::{App, Modal, ScannerTab, Severity, Side, now_ms};

use crate::chart::ChartGeom;

pub(super) fn open_alert_modal(app: &mut App, geom: Option<ChartGeom>) {
    let prefill = match (geom, app.view.hover) {
        (Some(g), Some((_, my))) if my >= g.plot.y && my < g.plot.y + g.price_h => {
            let p = g.price_at((my - g.plot.y) as i64 * 2);
            format!("{:.*}", app.decimals(), p)
        }
        _ if app.ticker().ready() => format!("{:.*}", app.decimals(), app.ticker().price),
        _ => String::new(),
    };
    app.modal = Modal::Alert {
        input: prefill,
        selected: 0,
    };
}

pub(super) fn open_position_modal(app: &mut App) {
    let pair = app.info().pair.clone();
    let dec = app.decimals();
    if let Some(pos) = app.position_for(&pair).cloned() {
        app.modal = Modal::Position {
            side: pos.side,
            fields: [
                format!("{:.*}", dec, pos.entry),
                format!("{}", pos.qty),
                format!("{}", pos.leverage),
                pos.tp.map(|v| format!("{v:.dec$}")).unwrap_or_default(),
                pos.sl.map(|v| format!("{v:.dec$}")).unwrap_or_default(),
                String::new(),
            ],
            active: 0,
        };
    } else {
        let entry = if app.ticker().ready() {
            format!("{:.*}", dec, app.ticker().price)
        } else {
            String::new()
        };
        app.modal = Modal::Position {
            side: Side::Long,
            fields: [
                entry,
                "1".to_string(),
                "10".to_string(),
                String::new(),
                String::new(),
                "100".to_string(),
            ],
            active: 1,
        };
    }
}

pub(super) fn open_scanner(app: &mut App) {
    if app.scanner.is_empty() || now_ms() - app.scanner_updated > 25_000 {
        app.scanner_requested = true;
    }
    app.modal = Modal::Scanner {
        tab: ScannerTab::Gainers,
        cursor: 0,
    };
}

pub(super) fn open_heatmap(app: &mut App) {
    if app.scanner.is_empty() || now_ms() - app.scanner_updated > 25_000 {
        app.scanner_requested = true;
    }
    app.modal = Modal::Heatmap { cursor: 0 };
}

pub(super) fn open_exchanges(app: &mut App) {
    app.exchanges_requested = true;
    app.modal = Modal::Exchanges;
}

pub(super) fn open_depth(app: &mut App) {
    app.depth_requested = true;
    app.modal = Modal::DepthChart;
}

pub(super) fn open_funding(app: &mut App) {
    // Market breadth comes from the scanner snapshot, funding history from the selected symbol
    if app.scanner.is_empty() || now_ms() - app.scanner_updated > 60_000 {
        app.scanner_requested = true;
    }
    app.extra_meta_requested = true;
    app.modal = Modal::FundingHist;
}

pub(super) fn open_radar(app: &mut App) {
    // Radar compares consecutive snapshots: one is fetched right away on open
    app.scanner_requested = true;
    app.modal = Modal::Radar { cursor: 0 };
}

pub(super) fn open_portfolio(app: &mut App) {
    // If a key is defined, the live account is read read-only
    if crate::binance::api_keys().is_some() {
        app.account_requested = true;
    }
    app.modal = Modal::Portfolio { cursor: 0 };
}

/// Opens the date range window. The fields are prefilled with the time range of the currently
/// visible candles (last 7 days if there is no data); the user edits both ends and presses
/// Enter.
pub(super) fn open_date_range(app: &mut App) {
    const DAY_MS: i64 = 86_400_000;
    let now = now_ms();
    let series = app.cur();
    let last = series.candles.len();
    let first_idx = last.saturating_sub(app.view.offset.saturating_add(app.view.visible.max(1)));
    let last_idx = last.saturating_sub(app.view.offset + 1);
    let (start, end) = if first_idx < last_idx && app.timeframe != crate::app::TF_1S {
        (
            series.candles[first_idx].open_time,
            series.candles[last_idx].open_time,
        )
    } else {
        (now - 7 * DAY_MS, now)
    };
    app.modal = Modal::DateRange {
        fields: [
            crate::app::fmt_datetime(start),
            crate::app::fmt_datetime(end),
        ],
        tab: 0,
        error: None,
    };
}

/// Shared helper for saving a view toggle and showing a short toast
pub(super) fn announce_toggle(app: &mut App, on: bool, opened: &str, closed: &str) {
    app.config_dirty = true;
    app.toast(Severity::Info, if on { opened } else { closed });
}

pub(super) fn open_paper(app: &mut App) {
    app.modal = Modal::Paper {
        tab: 0,
        side: Side::Long,
        fields: [
            String::new(),
            "0.1".to_string(),
            "10".to_string(),
            String::new(),
            String::new(),
        ],
        active: 1,
        cursor: 0,
    };
}

pub(super) fn open_ind_settings(app: &mut App) {
    let c = app.indicators;
    app.modal = Modal::IndSettings {
        fields: [
            c.ma[0].to_string(),
            c.ma[1].to_string(),
            c.ma[2].to_string(),
            c.ema[0].to_string(),
            c.ema[1].to_string(),
            c.ema[2].to_string(),
            c.bb_period.to_string(),
            format!("{:.1}", c.bb_mult),
            c.rsi_period.to_string(),
            c.supertrend_period.to_string(),
            format!("{:.1}", c.supertrend_mult),
        ],
        active: 0,
    };
}
