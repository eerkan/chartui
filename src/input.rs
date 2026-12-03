//! Klavye ve fare girdisi: ana görünüm, çizimler, tarayıcı, portföy, alarmlar, R:R pozisyon ve komut paleti.

use crossterm::event::{
    KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::Position;

use crate::VERSION;
use crate::app::{
    Alert, App, ChartMode, Drag, IndicatorConfig, LayoutMode, Modal, PendingTrend,
    Position as TradePos, Ruler, ScannerTab, Severity, Side, SubPane, SymbolInfo, TrendLine,
    book_group_mult, fmt_price, now_ms, tf_by_label,
};
use crate::chart::{ChartGeom, pitch_for};
use crate::paper::PaperOrder;
use crate::strategy::{StrategyId, compare_all_strategies};
use crate::theme::ThemeId;
use crate::ui::{Hit, HitAreas, Toggle};

/// Girdinin kullanıcı arabirimi dışında yaptığı etki
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// Yan etki yok
    None,
    /// Uygulamadan çık
    Quit,
    /// Fare desteğini aç/kapat
    Mouse(bool),
    /// Görünür mumları CSV olarak dışa aktar
    ExportCsv,
    /// Ekranı HTML olarak dışa aktar
    ExportHtml,
    /// Kağıt hesap defterini CSV olarak dışa aktar
    ExportPaperCsv,
}

fn hovered_price_and_time(app: &App, geom: Option<ChartGeom>) -> Option<(i64, f64)> {
    let g = geom?;
    let candles = &app.cur().candles;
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

fn open_alert_modal(app: &mut App, geom: Option<ChartGeom>) {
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

fn open_position_modal(app: &mut App) {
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

fn open_scanner(app: &mut App) {
    if app.scanner.is_empty() || now_ms() - app.scanner_updated > 25_000 {
        app.scanner_requested = true;
    }
    app.modal = Modal::Scanner {
        tab: ScannerTab::Gainers,
        cursor: 0,
    };
}

fn open_heatmap(app: &mut App) {
    if app.scanner.is_empty() || now_ms() - app.scanner_updated > 25_000 {
        app.scanner_requested = true;
    }
    app.modal = Modal::Heatmap { cursor: 0 };
}

fn open_exchanges(app: &mut App) {
    app.exchanges_requested = true;
    app.modal = Modal::Exchanges;
}

fn open_depth(app: &mut App) {
    app.depth_requested = true;
    app.modal = Modal::DepthChart;
}

fn open_funding(app: &mut App) {
    // Piyasa genişliği tarayıcı anlık görüntüsünden, fonlama geçmişi seçili sembolden gelir
    if app.scanner.is_empty() || now_ms() - app.scanner_updated > 60_000 {
        app.scanner_requested = true;
    }
    app.extra_meta_requested = true;
    app.modal = Modal::FundingHist;
}

fn open_radar(app: &mut App) {
    // Radar ardışık anlık görüntüleri karşılaştırır: açılışta hemen bir tane çekilir
    app.scanner_requested = true;
    app.modal = Modal::Radar { cursor: 0 };
}

fn open_portfolio(app: &mut App) {
    // Anahtar tanımlıysa gerçek hesap salt-okunur olarak okunur
    if crate::binance::api_keys().is_some() {
        app.account_requested = true;
    }
    app.modal = Modal::Portfolio { cursor: 0 };
}

/// Görünüm anahtarı değişiminin kaydedilmesini ve kısa bildirimi ortaklaştırır
fn announce_toggle(app: &mut App, on: bool, opened: &str, closed: &str) {
    app.config_dirty = true;
    app.toast(Severity::Info, if on { opened } else { closed });
}

fn open_paper(app: &mut App) {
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

fn open_ind_settings(app: &mut App) {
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

fn toggle_ruler(app: &mut App, geom: Option<ChartGeom>) {
    if app.view.ruler.is_some() {
        app.view.ruler = None;
        return;
    }
    let Some(g) = geom else { return };
    let candles = &app.cur().candles;
    if candles.is_empty() {
        return;
    }
    let (idx, price) = match app.view.hover {
        Some((mx, my)) if g.plot.contains(Position::new(mx, my)) => {
            let i = g.candle_at(mx).map_or(g.start + g.n - 1, |ci| g.start + ci);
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
    app.view.ruler = Some(Ruler {
        anchor_idx: idx,
        anchor_price: price,
        current_idx: idx,
        current_price: price,
        dragging: false,
    });
    app.toast(
        Severity::Info,
        "Cetvel açıldı — fareyi gezdirin, kapatmak için m/Esc",
    );
}

/// Tuş olayını işler; grafik geometrisi bilinmiyorsa kullanılır (çizime bağımlı tuşlar devre dışı kalır).
pub fn on_key(app: &mut App, key: KeyEvent, plot_w: u16) -> Effect {
    on_key_with_geom(app, key, plot_w, None)
}

/// Tuş olayını işler ve arayüzün dışında yapılacak işi döner. `geom` son çizimin grafik geometrisidir.
pub fn on_key_with_geom(
    app: &mut App,
    key: KeyEvent,
    plot_w: u16,
    geom: Option<ChartGeom>,
) -> Effect {
    if plot_w > 0 {
        app.sync_auto_zoom(plot_w);
    }
    if key.kind != KeyEventKind::Press {
        return Effect::None;
    }
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    if ctrl && key.code == KeyCode::Char('c') {
        return Effect::Quit;
    }

    match &app.modal {
        Modal::Help => {
            app.modal = Modal::None;
            return Effect::None;
        }
        Modal::Search { .. } => {
            handle_search_key(app, key);
            return Effect::None;
        }
        Modal::Alert { .. } => {
            handle_alert_key(app, key);
            return Effect::None;
        }
        Modal::Position { .. } => {
            handle_position_key(app, key);
            return Effect::None;
        }
        Modal::Scanner { .. } => {
            handle_scanner_key(app, key);
            return Effect::None;
        }
        Modal::Portfolio { .. } => {
            handle_portfolio_key(app, key);
            return Effect::None;
        }
        Modal::Command { .. } => {
            return handle_command_key(app, key);
        }
        Modal::Backtest { .. } => {
            handle_backtest_key(app, key);
            return Effect::None;
        }
        Modal::Heatmap { .. } => {
            handle_heatmap_key(app, key);
            return Effect::None;
        }
        Modal::Correlation => {
            if matches!(key.code, KeyCode::Esc | KeyCode::Char('q' | 'K')) {
                app.modal = Modal::None;
            }
            return Effect::None;
        }
        Modal::Exchanges => {
            match key.code {
                KeyCode::Esc | KeyCode::Char('q' | 'X') => app.modal = Modal::None,
                KeyCode::Char('r') => {
                    app.exchanges_requested = true;
                    app.toast(Severity::Info, "Bybit / OKX verileri yenileniyor…");
                }
                _ => {}
            }
            return Effect::None;
        }
        Modal::DepthChart => {
            match key.code {
                KeyCode::Esc | KeyCode::Char('q' | 'E') => app.modal = Modal::None,
                KeyCode::Char('r') => app.depth_requested = true,
                _ => {}
            }
            return Effect::None;
        }
        Modal::FundingHist => {
            match key.code {
                KeyCode::Esc | KeyCode::Char('q' | 'N') => app.modal = Modal::None,
                KeyCode::Char('r') => {
                    app.extra_meta_requested = true;
                    app.scanner_requested = true;
                    app.toast(
                        Severity::Info,
                        "Fonlama geçmişi ve piyasa genişliği yenileniyor…",
                    );
                }
                _ => {}
            }
            return Effect::None;
        }
        Modal::Radar { .. } => {
            handle_radar_key(app, key);
            return Effect::None;
        }
        Modal::Paper { .. } => {
            return handle_paper_key(app, key);
        }
        Modal::IndSettings { .. } => {
            handle_ind_settings_key(app, key);
            return Effect::None;
        }
        Modal::None => {}
    }

    if ctrl {
        match key.code {
            KeyCode::Char('s') => return Effect::ExportCsv,
            KeyCode::Char('d') => {
                let pair = app.info().pair.clone();
                let n = app.clear_drawings_for(&pair);
                app.toast(Severity::Info, format!("{pair}: {n} çizim temizlendi"));
                return Effect::None;
            }
            _ => {}
        }
    }

    let shift = key.modifiers.contains(KeyModifiers::SHIFT);
    let pan_step = |app: &App| (app.view.visible as i64 / 10).max(1);
    match key.code {
        KeyCode::Esc => {
            if app.pending_trend.take().is_some() {
                app.toast(Severity::Info, "Trend çizgisi iptal edildi");
                return Effect::None;
            }
            if app.view.ruler.take().is_some() {
                return Effect::None;
            }
            return Effect::Quit;
        }
        KeyCode::Char('q') => return Effect::Quit,
        KeyCode::Char('?') => app.modal = Modal::Help,
        KeyCode::Char('/') => {
            app.modal = Modal::Search {
                query: String::new(),
                cursor: 0,
            }
        }
        KeyCode::Char(':') => {
            app.modal = Modal::Command {
                input: String::new(),
            }
        }
        KeyCode::Char('S') => open_scanner(app),
        KeyCode::Char('H') => open_heatmap(app),
        KeyCode::Char('K') => app.modal = Modal::Correlation,
        KeyCode::Char('X') => open_exchanges(app),
        KeyCode::Char('B') => {
            let s = app.view.backtest_overlay.unwrap_or(StrategyId::EmaCross);
            app.modal = Modal::Backtest {
                strategy: s,
                matrix: false,
            };
        }
        KeyCode::Char('J') => open_paper(app),
        KeyCode::Char('I') => open_ind_settings(app),
        KeyCode::Char('E') => open_depth(app),
        KeyCode::Char('N') => open_funding(app),
        KeyCode::Char('R') => open_radar(app),
        KeyCode::Char('O') => open_portfolio(app),
        KeyCode::Char('C') => {
            app.view.show_ichimoku = !app.view.show_ichimoku;
            announce_toggle(
                app,
                app.view.show_ichimoku,
                "Ichimoku bulutu açıldı",
                "Ichimoku kapatıldı",
            );
        }
        KeyCode::Char('Y') => {
            app.view.show_structure = !app.view.show_structure;
            announce_toggle(
                app,
                app.view.show_structure,
                "Piyasa yapısı (BOS/CHoCH) ve mum formasyonları açıldı",
                "Piyasa yapısı işaretleri kapatıldı",
            );
        }
        KeyCode::Char('Z') => {
            app.view.show_sessions = !app.view.show_sessions;
            if app.view.show_sessions && app.timeframe < 2 {
                // 0=1w 1=1d 2=4h: oturum çizgileri yalnızca 4 saat ve altında çizilir
                app.toast(
                    Severity::Info,
                    "Oturum çizgileri 4h ve altı periyotlarda görünür; geçerli periyotta çizilmez",
                );
            } else {
                announce_toggle(
                    app,
                    app.view.show_sessions,
                    "Asya / Londra / New York oturumları açıldı",
                    "Oturum çizgileri kapatıldı",
                );
            }
            app.config_dirty = true;
        }
        KeyCode::Char('n') => {
            app.view.show_liq = !app.view.show_liq;
            announce_toggle(
                app,
                app.view.show_liq,
                "Tahmini likidasyon bantları açıldı",
                "Likidasyon bantları kapatıldı",
            );
        }
        KeyCode::Char('U') => {
            app.view.show_supertrend = !app.view.show_supertrend;
            app.config_dirty = true;
            app.toast(
                Severity::Info,
                if app.view.show_supertrend {
                    "Supertrend + ATR açıldı"
                } else {
                    "Supertrend kapatıldı"
                },
            );
        }
        KeyCode::Char('M') => {
            app.view.show_div = !app.view.show_div;
            app.config_dirty = true;
            app.toast(
                Severity::Info,
                if app.view.show_div {
                    "RSI/CVD Uyumsuzluk işaretleri açıldı"
                } else {
                    "Uyumsuzluk işaretleri kapatıldı"
                },
            );
        }
        KeyCode::Char(',') => {
            app.view.book_group = app.view.book_group.saturating_sub(1);
            app.config_dirty = true;
            app.toast(
                Severity::Info,
                format!(
                    "Emir defteri adımı: ×{}",
                    book_group_mult(app.view.book_group)
                ),
            );
        }
        KeyCode::Char('.') => {
            app.view.book_group = (app.view.book_group + 1).min(4);
            app.config_dirty = true;
            app.toast(
                Severity::Info,
                format!(
                    "Emir defteri adımı: ×{}",
                    book_group_mult(app.view.book_group)
                ),
            );
        }
        KeyCode::F(n @ 1..=4) => {
            let name = app.apply_workspace(n);
            app.toast(Severity::Info, format!("Çalışma alanı {name}"));
        }
        KeyCode::Char('x') => {
            if let Some(removed) = app.remove_symbol(app.symbol) {
                app.toast(
                    Severity::Info,
                    format!("{removed} izleme listesinden çıkarıldı"),
                );
            } else {
                app.toast(Severity::Info, "Listede en az bir sembol kalmalı");
            }
        }
        KeyCode::Up | KeyCode::Char('k') => app.cycle_symbol(-1),
        KeyCode::Down | KeyCode::Char('j') | KeyCode::Tab | KeyCode::BackTab => app.cycle_symbol(1),
        KeyCode::Left if shift => app.pan(-pan_step(app)),
        KeyCode::Right if shift => app.pan(pan_step(app)),
        KeyCode::Left | KeyCode::Char('h') => app.cycle_timeframe(-1),
        KeyCode::Right | KeyCode::Char('l') => app.cycle_timeframe(1),
        KeyCode::Char(c @ '1'..='9') => app.set_timeframe(c as usize - '1' as usize),
        KeyCode::Char('+' | '=') => app.zoom(1),
        KeyCode::Char('-' | '_') => app.zoom(-1),
        KeyCode::Char('[') => app.pan(-pan_step(app)),
        KeyCode::Char(']') => app.pan(pan_step(app)),
        KeyCode::Home | KeyCode::Char('g') => app.to_oldest(),
        KeyCode::End | KeyCode::Char('G') => app.to_live(),
        KeyCode::Char(' ') => app.toggle_follow(),
        KeyCode::Char('v') => {
            app.view.show_volume = !app.view.show_volume;
            app.config_dirty = true;
        }
        KeyCode::Char('V') => {
            app.view.show_vpvr = !app.view.show_vpvr;
            app.config_dirty = true;
            app.toast(
                Severity::Info,
                if app.view.show_vpvr {
                    "Hacim Profili (VPVR + POC) açıldı"
                } else {
                    "VPVR kapatıldı"
                },
            );
        }
        KeyCode::Char('F') => {
            app.view.show_fib = !app.view.show_fib;
            app.config_dirty = true;
            app.toast(
                Severity::Info,
                if app.view.show_fib {
                    "Otomatik Fibonacci açıldı"
                } else {
                    "Fibonacci kapatıldı"
                },
            );
        }
        KeyCode::Char('D') => {
            if let Some((_, price)) = hovered_price_and_time(app, geom) {
                let tol = geom.map_or(price * 0.002, |g| (g.hi - g.lo) / (g.price_h.max(1) as f64));
                let pair = app.info().pair.clone();
                let dec = app.decimals();
                let added = app.toggle_hline(&pair, price, tol);
                app.toast(
                    Severity::Info,
                    if added {
                        format!("Destek/Direnç eklendi: {}", fmt_price(price, dec))
                    } else {
                        "Yakındaki destek/direnç çizgisi kaldırıldı".to_string()
                    },
                );
            }
        }
        KeyCode::Char('T') => {
            if let Some((ts, price)) = hovered_price_and_time(app, geom) {
                match app.pending_trend.take() {
                    None => {
                        app.pending_trend = Some(PendingTrend { t1: ts, p1: price });
                        app.toast(
                            Severity::Info,
                            "Trend çizgisi: 2. noktaya gidip tekrar T basın (Esc iptal)",
                        );
                    }
                    Some(pt) => {
                        let pair = app.info().pair.clone();
                        app.add_trendline(TrendLine {
                            symbol: pair,
                            tf: app.timeframe,
                            t1: pt.t1,
                            p1: pt.p1,
                            t2: ts,
                            p2: price,
                        });
                        app.toast(Severity::Info, "Trend çizgisi eklendi (silmek için Ctrl+D)");
                    }
                }
            }
        }
        KeyCode::Char('a') => {
            app.view.show_ma = !app.view.show_ma;
            app.config_dirty = true;
        }
        KeyCode::Char('e') => {
            app.view.show_ema = !app.view.show_ema;
            app.config_dirty = true;
            app.toast(
                Severity::Info,
                if app.view.show_ema {
                    "EMA açıldı"
                } else {
                    "EMA kapatıldı"
                },
            );
        }
        KeyCode::Char('b') => {
            app.view.show_bb = !app.view.show_bb;
            app.config_dirty = true;
            app.toast(
                Severity::Info,
                if app.view.show_bb {
                    "Bollinger Bantları açıldı"
                } else {
                    "Bollinger kapatıldı"
                },
            );
        }
        KeyCode::Char('u') => {
            app.view.show_vwap = !app.view.show_vwap;
            app.config_dirty = true;
            app.toast(
                Severity::Info,
                if app.view.show_vwap {
                    "VWAP açıldı"
                } else {
                    "VWAP kapatıldı"
                },
            );
        }
        KeyCode::Char('i') => {
            app.view.sub_pane = app.view.sub_pane.next();
            app.config_dirty = true;
            app.toast(
                Severity::Info,
                format!("Alt bölme: {}", app.view.sub_pane.label()),
            );
        }
        KeyCode::Char('c') => {
            app.view.chart_mode = app.view.chart_mode.next();
            app.config_dirty = true;
            app.toast(
                Severity::Info,
                format!("Grafik tipi: {}", app.view.chart_mode.label()),
            );
        }
        KeyCode::Char('L') => {
            app.view.log_scale = !app.view.log_scale;
            app.config_dirty = true;
            app.toast(
                Severity::Info,
                if app.view.log_scale {
                    "Logaritmik ölçek açık"
                } else {
                    "Doğrusal ölçek açık"
                },
            );
        }
        KeyCode::Char('w') => {
            app.view.layout = app.view.layout.next();
            app.config_dirty = true;
            app.toast(
                Severity::Info,
                format!("Düzen: {}", app.view.layout.label()),
            );
        }
        KeyCode::Char('t') => {
            app.view.theme = app.view.theme.next();
            app.config_dirty = true;
            app.toast(Severity::Info, format!("Tema: {}", app.view.theme.name()));
        }
        KeyCode::Char('m') => toggle_ruler(app, geom),
        KeyCode::Char('A') => open_alert_modal(app, geom),
        KeyCode::Char('P') => open_position_modal(app),
        KeyCode::Char('p') => {
            let on = app.view.panel.unwrap_or(true);
            app.view.panel = Some(!on);
            app.config_dirty = true;
        }
        KeyCode::Char('f') => {
            app.view.mouse = !app.view.mouse;
            if !app.view.mouse {
                app.view.hover = None;
                app.view.drag = None;
            }
            return Effect::Mouse(app.view.mouse);
        }
        KeyCode::Char('r') => {
            app.generation += 1;
            let key = app.key();
            if let Some(s) = app.series.get_mut(&key) {
                s.fetched_at = 0;
                s.loading = false;
            }
        }
        _ => return Effect::None,
    }
    Effect::None
}

// ---- Pencere klavye işleyicileri ---------------------------------------------------------

fn handle_search_key(app: &mut App, key: KeyEvent) {
    let (mut query, mut cursor) = match &app.modal {
        Modal::Search { query, cursor } => (query.clone(), *cursor),
        _ => return,
    };
    let count = app.search_results(&query).len();
    match key.code {
        KeyCode::Esc => {
            app.modal = Modal::None;
            return;
        }
        KeyCode::Up => cursor = cursor.saturating_sub(1),
        KeyCode::Down if count > 0 => cursor = (cursor + 1).min(count - 1),
        KeyCode::Backspace => {
            query.pop();
            cursor = 0;
        }
        KeyCode::Enter => {
            let chosen = app
                .search_results(&query)
                .get(cursor)
                .map(|s| (*s).clone())
                .or_else(|| SymbolInfo::from_input(&query));
            if let Some(sym) = chosen {
                let pair = sym.pair.clone();
                app.add_or_select_symbol(sym);
                app.toast(Severity::Info, format!("{pair} seçildi"));
            }
            app.modal = Modal::None;
            return;
        }
        KeyCode::Char(c) if c.is_ascii_alphanumeric() && query.len() < 16 => {
            query.push(c.to_ascii_uppercase());
            cursor = 0;
        }
        _ => {}
    }
    app.modal = Modal::Search { query, cursor };
}

fn handle_scanner_key(app: &mut App, key: KeyEvent) {
    let (mut tab, mut cursor) = match &app.modal {
        Modal::Scanner { tab, cursor } => (*tab, *cursor),
        _ => return,
    };
    let count = app.scanner.len();
    match key.code {
        KeyCode::Esc => {
            app.modal = Modal::None;
            return;
        }
        KeyCode::Left | KeyCode::Char('h') => {
            tab = tab.prev();
            cursor = 0;
        }
        KeyCode::Right | KeyCode::Char('l') | KeyCode::Tab => {
            tab = tab.next();
            cursor = 0;
        }
        KeyCode::Char('1') => {
            tab = ScannerTab::Gainers;
            cursor = 0;
        }
        KeyCode::Char('2') => {
            tab = ScannerTab::Losers;
            cursor = 0;
        }
        KeyCode::Char('3') => {
            tab = ScannerTab::Volume;
            cursor = 0;
        }
        KeyCode::Char('4') => {
            tab = ScannerTab::Funding;
            cursor = 0;
        }
        KeyCode::Up | KeyCode::Char('k') => cursor = cursor.saturating_sub(1),
        KeyCode::Down | KeyCode::Char('j') if count > 0 => cursor = (cursor + 1).min(count - 1),
        KeyCode::Char('r') => {
            app.scanner_requested = true;
            app.toast(Severity::Info, "Tarayıcı yenileniyor…");
        }
        KeyCode::Enter => {
            let chosen = app
                .sorted_scanner(tab)
                .get(cursor)
                .map(|r| SymbolInfo::new(&r.pair, &r.label, r.decimals));
            if let Some(sym) = chosen {
                let pair = sym.pair.clone();
                app.add_or_select_symbol(sym);
                app.toast(Severity::Info, format!("{pair} açıldı"));
            }
            app.modal = Modal::None;
            return;
        }
        _ => {}
    }
    app.modal = Modal::Scanner { tab, cursor };
}

fn handle_portfolio_key(app: &mut App, key: KeyEvent) {
    let mut cursor = match &app.modal {
        Modal::Portfolio { cursor } => *cursor,
        _ => return,
    };
    let count = app.positions.len();
    match key.code {
        KeyCode::Esc => {
            app.modal = Modal::None;
            return;
        }
        KeyCode::Up | KeyCode::Char('k') => cursor = cursor.saturating_sub(1),
        KeyCode::Down | KeyCode::Char('j') if count > 0 => cursor = (cursor + 1).min(count - 1),
        KeyCode::Char('d') | KeyCode::Delete if cursor < count => {
            let pair = app.positions[cursor].symbol.clone();
            app.remove_position(&pair);
            cursor = cursor.saturating_sub(1);
            app.toast(Severity::Info, format!("{pair} pozisyonu silindi"));
        }
        KeyCode::Enter if cursor < count => {
            let pair = app.positions[cursor].symbol.clone();
            if let Some(sym) = SymbolInfo::from_input(&pair) {
                app.add_or_select_symbol(sym);
            }
            app.modal = Modal::None;
            return;
        }
        KeyCode::Char('y') => {
            if crate::binance::api_keys().is_some() {
                app.account_requested = true;
                app.toast(Severity::Info, "Gerçek hesap yenileniyor…");
            } else {
                app.toast(
                    Severity::Error,
                    "Gerçek hesap için TUI_BTC_API_KEY ve TUI_BTC_API_SECRET tanımlı olmalı",
                );
            }
        }
        _ => {}
    }
    app.modal = Modal::Portfolio { cursor };
}

fn handle_alert_key(app: &mut App, key: KeyEvent) {
    let (mut input, mut selected) = match &app.modal {
        Modal::Alert { input, selected } => (input.clone(), *selected),
        _ => return,
    };
    let pair = app.info().pair.clone();
    let list_len = app.alerts_for(&pair).len();
    match key.code {
        KeyCode::Esc => {
            app.modal = Modal::None;
            return;
        }
        KeyCode::Up => selected = selected.saturating_sub(1),
        KeyCode::Down if list_len > 0 => selected = (selected + 1).min(list_len - 1),
        KeyCode::Char('d') | KeyCode::Delete => {
            let alerts: Vec<usize> = app
                .alerts_for(&pair)
                .into_iter()
                .map(|(idx, _)| idx)
                .collect();
            if let Some(&real_idx) = alerts.get(selected) {
                app.remove_alert(real_idx);
                selected = selected.saturating_sub(1);
                app.toast(Severity::Info, "Alarm silindi");
            }
        }
        KeyCode::Backspace => {
            input.pop();
        }
        KeyCode::Enter => {
            if let Some((kind, val)) = Alert::parse_spec(&input)
                && app.add_alert_kind(&pair, kind, val)
            {
                app.toast(Severity::Info, format!("Alarm eklendi: {pair} ({input})"));
                app.modal = Modal::None;
                return;
            }
            app.toast(Severity::Error, "Geçersiz biçim (ör. 62000, rsi>70, %1.5)");
        }
        KeyCode::Char(c)
            if (c.is_ascii_alphanumeric() || matches!(c, '.' | '>' | '<' | '=' | '%'))
                && input.len() < 18 =>
        {
            input.push(c);
        }
        _ => {}
    }
    app.modal = Modal::Alert { input, selected };
}

fn handle_position_key(app: &mut App, key: KeyEvent) {
    let (mut side, mut fields, mut active) = match &app.modal {
        Modal::Position {
            side,
            fields,
            active,
        } => (*side, fields.clone(), *active),
        _ => return,
    };
    let pair = app.info().pair.clone();
    match key.code {
        KeyCode::Esc => {
            app.modal = Modal::None;
            return;
        }
        KeyCode::Char(' ') | KeyCode::Left | KeyCode::Right => side = side.toggle(),
        KeyCode::Tab | KeyCode::Down => active = (active + 1) % fields.len(),
        KeyCode::BackTab | KeyCode::Up => active = (active + fields.len() - 1) % fields.len(),
        KeyCode::Char('a') => {
            let parse = |idx: usize| fields[idx].trim().replace(',', "").parse::<f64>().ok();
            if let (Some(e), Some(sl), Some(risk)) = (parse(0), parse(4), parse(5))
                && let Some(rec) = TradePos::recommended_qty(e, sl, risk)
            {
                fields[1] = format!("{rec:.4}");
            }
        }
        KeyCode::Char('s') => {
            // 1.5× ATR mesafesiyle otomatik SL doldur
            if let (Some(entry), Some(atr_v)) = (
                fields[0].trim().replace(',', "").parse::<f64>().ok(),
                app.current_atr(),
            ) {
                let sl = match side {
                    Side::Long => (entry - atr_v * 1.5).max(0.0),
                    Side::Short => entry + atr_v * 1.5,
                };
                fields[4] = format!("{:.*}", app.decimals(), sl);
            }
        }
        KeyCode::Char('d') | KeyCode::Delete => {
            if app.remove_position(&pair) {
                app.toast(Severity::Info, format!("{pair} pozisyonu silindi"));
            }
            app.modal = Modal::None;
            return;
        }
        KeyCode::Backspace => {
            fields[active].pop();
        }
        KeyCode::Enter => {
            let parse = |s: &str| s.trim().replace(',', "").parse::<f64>().ok();
            let entry = parse(&fields[0]).filter(|v| *v > 0.0);
            let qty = parse(&fields[1]).filter(|v| *v > 0.0);
            let lev = parse(&fields[2]).filter(|v| *v >= 1.0).unwrap_or(1.0);
            let tp = parse(&fields[3]).filter(|v| *v > 0.0);
            let sl = parse(&fields[4]).filter(|v| *v > 0.0);
            if let (Some(entry), Some(qty)) = (entry, qty) {
                app.set_position(TradePos {
                    symbol: pair.clone(),
                    side,
                    entry,
                    qty,
                    leverage: lev,
                    tp,
                    sl,
                });
                app.toast(
                    Severity::Info,
                    format!("Pozisyon kaydedildi: {pair} {} {:.0}x", side.label(), lev),
                );
                app.modal = Modal::None;
                return;
            }
            app.toast(Severity::Error, "Geçerli giriş fiyatı ve miktar girin");
        }
        KeyCode::Char(c) if (c.is_ascii_digit() || c == '.') && fields[active].len() < 18 => {
            fields[active].push(c);
        }
        _ => {}
    }
    app.modal = Modal::Position {
        side,
        fields,
        active,
    };
}

fn handle_backtest_key(app: &mut App, key: KeyEvent) {
    let Modal::Backtest {
        strategy: mut strat,
        mut matrix,
    } = app.modal
    else {
        return;
    };
    if key.code == KeyCode::Char('m') {
        matrix = !matrix;
    }

    if matrix {
        // Karşılaştırma tablosu net getirye göre sıralıdır; imleç bu sırayı izler
        let ranked: Vec<StrategyId> = compare_all_strategies(&app.cur().candles, app.indicators)
            .into_iter()
            .map(|r| r.strategy)
            .collect();
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => {
                app.modal = Modal::None;
                return;
            }
            KeyCode::Up | KeyCode::Char('k' | 'h') | KeyCode::Left => {
                strat = ranked_neighbor(&ranked, strat, -1);
            }
            KeyCode::Down | KeyCode::Char('j' | 'l') | KeyCode::Right => {
                strat = ranked_neighbor(&ranked, strat, 1);
            }
            // Tablo boşsa (mum yetersizse) karşılaştırma anlamsızdır: ayrıntıya dön
            KeyCode::Enter | KeyCode::Tab if ranked.is_empty() => matrix = false,
            KeyCode::Enter | KeyCode::Tab => matrix = false,
            KeyCode::Char('o') => toggle_backtest_overlay(app, strat),
            _ => {}
        }
        app.modal = Modal::Backtest {
            strategy: strat,
            matrix,
        };
        return;
    }

    match key.code {
        KeyCode::Esc | KeyCode::Char('q') => {
            app.modal = Modal::None;
            return;
        }
        KeyCode::Left | KeyCode::Char('h') => strat = strat.prev(),
        KeyCode::Right | KeyCode::Char('l') | KeyCode::Tab => strat = strat.next(),
        KeyCode::Char('1') => strat = StrategyId::EmaCross,
        KeyCode::Char('2') => strat = StrategyId::RsiReversal,
        KeyCode::Char('3') => strat = StrategyId::BollingerRevert,
        KeyCode::Char('4') => strat = StrategyId::MacdCross,
        KeyCode::Char('5') => strat = StrategyId::Supertrend,
        KeyCode::Char('o') => toggle_backtest_overlay(app, strat),
        _ => {}
    }
    app.modal = Modal::Backtest {
        strategy: strat,
        matrix: false,
    };
}

/// Sıralı strateji listesinde `delta` adım kaydırır (boş listede geçerliyi korur)
fn ranked_neighbor(ranked: &[StrategyId], cur: StrategyId, delta: i32) -> StrategyId {
    if ranked.is_empty() {
        return cur;
    }
    let i = ranked.iter().position(|s| *s == cur).unwrap_or(0) as i32;
    ranked[(i + delta).rem_euclid(ranked.len() as i32) as usize]
}

fn toggle_backtest_overlay(app: &mut App, strat: StrategyId) {
    app.view.backtest_overlay = if app.view.backtest_overlay == Some(strat) {
        None
    } else {
        Some(strat)
    };
    app.toast(
        Severity::Info,
        match app.view.backtest_overlay {
            Some(s) => format!("Grafikte {} sinyalleri açık", s.name()),
            None => "Grafik backtest sinyalleri kapatıldı".to_string(),
        },
    );
}

fn handle_radar_key(app: &mut App, key: KeyEvent) {
    let Modal::Radar { mut cursor } = app.modal else {
        return;
    };
    let count = app.radar.len();
    match key.code {
        KeyCode::Esc | KeyCode::Char('q') => {
            app.modal = Modal::None;
            return;
        }
        KeyCode::Up | KeyCode::Char('k') => cursor = cursor.saturating_sub(1),
        KeyCode::Down | KeyCode::Char('j') if count > 0 => cursor = (cursor + 1).min(count - 1),
        KeyCode::Char('r') => {
            app.scanner_requested = true;
            app.toast(Severity::Info, "Radar yenileniyor…");
        }
        KeyCode::Enter if count > 0 => {
            let e = &app.radar[cursor.min(count - 1)];
            let info = SymbolInfo::new(&e.pair, &e.label, e.decimals);
            app.add_or_select_symbol(info);
            app.modal = Modal::None;
            return;
        }
        _ => {}
    }
    app.modal = Modal::Radar { cursor };
}

fn handle_heatmap_key(app: &mut App, key: KeyEvent) {
    let Modal::Heatmap { mut cursor } = app.modal else {
        return;
    };
    let mut top: Vec<_> = app.scanner.iter().collect();
    top.sort_by(|a, b| b.qvol.total_cmp(&a.qvol));
    top.truncate(20);
    let count = top.len();

    match key.code {
        KeyCode::Esc | KeyCode::Char('q') => {
            app.modal = Modal::None;
            return;
        }
        KeyCode::Left | KeyCode::Char('h') => cursor = cursor.saturating_sub(1),
        KeyCode::Right | KeyCode::Char('l') if count > 0 => cursor = (cursor + 1).min(count - 1),
        KeyCode::Up | KeyCode::Char('k') => cursor = cursor.saturating_sub(5),
        KeyCode::Down | KeyCode::Char('j') if count > 0 => cursor = (cursor + 5).min(count - 1),
        KeyCode::Char('r') => {
            app.scanner_requested = true;
            app.toast(Severity::Info, "Isı haritası yenileniyor…");
        }
        KeyCode::Enter => {
            if let Some(row) = top
                .get(cursor)
                .map(|r| SymbolInfo::new(&r.pair, &r.label, r.decimals))
            {
                let p = row.pair.clone();
                app.add_or_select_symbol(row);
                app.toast(Severity::Info, format!("{p} açıldı"));
            }
            app.modal = Modal::None;
            return;
        }
        _ => {}
    }
    app.modal = Modal::Heatmap { cursor };
}

fn handle_paper_key(app: &mut App, key: KeyEvent) -> Effect {
    let (mut tab, mut side, mut fields, mut active, mut cursor) = match &app.modal {
        Modal::Paper {
            tab,
            side,
            fields,
            active,
            cursor,
        } => (*tab, *side, fields.clone(), *active, *cursor),
        _ => return Effect::None,
    };
    let mut export = false;
    match key.code {
        KeyCode::Esc => {
            app.modal = Modal::None;
            return Effect::None;
        }
        KeyCode::Char('1') if tab == 1 => tab = 0,
        KeyCode::Char('2') if tab == 0 && fields[active].is_empty() => tab = 1,
        KeyCode::Left | KeyCode::Right => {
            if tab == 0 && active == 0 && fields[0].is_empty() {
                side = side.toggle();
            } else {
                tab = 1 - tab;
            }
        }
        KeyCode::Char('R') => {
            app.paper.reset();
            app.paper_dirty = true;
            app.toast(Severity::Info, "Paper hesap $10,000 olarak sıfırlandı");
        }
        _ if tab == 0 => match key.code {
            KeyCode::Char(' ') => side = side.toggle(),
            KeyCode::Tab | KeyCode::Down => active = (active + 1) % fields.len(),
            KeyCode::BackTab | KeyCode::Up => active = (active + fields.len() - 1) % fields.len(),
            KeyCode::Char('c') => {
                if cursor < app.paper.positions.len() {
                    let sym = app.paper.positions[cursor].symbol.clone();
                    let mark = app
                        .symbol_index(&sym)
                        .and_then(|i| app.tickers[i].ready().then_some(app.tickers[i].price))
                        .unwrap_or(app.paper.positions[cursor].entry);
                    if let Some(j) = app.paper.close_position(cursor, mark, "Manuel") {
                        app.paper_dirty = true;
                        let sg = if j.pnl >= 0.0 { "+" } else { "-" };
                        app.toast(
                            Severity::Info,
                            format!("Paper kapatıldı: {} {sg}${:.2}", j.symbol, j.pnl.abs()),
                        );
                        cursor = cursor.saturating_sub(1);
                    }
                }
            }
            KeyCode::Char('s') => fill_atr_targets(app, &mut fields, side),
            KeyCode::Char('e') => export = true,
            KeyCode::Backspace => {
                fields[active].pop();
            }
            KeyCode::Enter => {
                let parse = |s: &str| s.trim().replace(',', "").parse::<f64>().ok();
                let limit_px = parse(&fields[0]).filter(|v| *v > 0.0);
                let qty = parse(&fields[1]).filter(|v| *v > 0.0);
                let lev = parse(&fields[2]).filter(|v| *v >= 1.0).unwrap_or(10.0);
                let tp = parse(&fields[3]).filter(|v| *v > 0.0);
                let sl = parse(&fields[4]).filter(|v| *v > 0.0);
                let pair = app.info().pair.clone();
                if let Some(qty) = qty {
                    if let Some(lp) = limit_px {
                        match app.paper.place_limit(PaperOrder {
                            symbol: pair.clone(),
                            side,
                            limit_price: lp,
                            qty,
                            leverage: lev,
                            tp,
                            sl,
                            created_at: now_ms(),
                        }) {
                            Ok(()) => {
                                app.paper_dirty = true;
                                app.toast(
                                    Severity::Info,
                                    format!(
                                        "Paper Limit emir eklendi: {pair} {} @ {lp}",
                                        side.label()
                                    ),
                                );
                            }
                            Err(e) => app.toast(Severity::Error, e),
                        }
                    } else if app.ticker().ready() {
                        let entry = app.ticker().price;
                        match app.paper.open_market(TradePos {
                            symbol: pair.clone(),
                            side,
                            entry,
                            qty,
                            leverage: lev,
                            tp,
                            sl,
                        }) {
                            Ok(()) => {
                                app.paper_dirty = true;
                                app.toast(
                                    Severity::Info,
                                    format!(
                                        "Paper pozisyon açıldı: {pair} {} {:.0}x",
                                        side.label(),
                                        lev
                                    ),
                                );
                            }
                            Err(e) => app.toast(Severity::Error, e),
                        }
                    } else {
                        app.toast(Severity::Error, "Canlı fiyat henüz hazır değil");
                    }
                } else {
                    app.toast(Severity::Error, "Geçerli miktar girin");
                }
            }
            KeyCode::Char(c) if (c.is_ascii_digit() || c == '.') && fields[active].len() < 16 => {
                fields[active].push(c);
            }
            _ => {}
        },
        _ => {}
    }
    app.modal = Modal::Paper {
        tab,
        side,
        fields,
        active,
        cursor,
    };
    if export {
        Effect::ExportPaperCsv
    } else {
        Effect::None
    }
}

/// Paper emir formuna `1.5× ATR` zarar kes ve `3× ATR` kar al hedeflerini yazar.
/// Giriş olarak limit fiyatı, boşsa güncel piyasa fiyatı esas alınır.
fn fill_atr_targets(app: &mut App, fields: &mut [String; 5], side: Side) {
    let parse = |s: &str| {
        s.trim()
            .replace(',', "")
            .parse::<f64>()
            .ok()
            .filter(|v| *v > 0.0)
    };
    let Some(entry) =
        parse(&fields[0]).or_else(|| app.ticker().ready().then_some(app.ticker().price))
    else {
        app.toast(
            Severity::Error,
            "ATR hedefleri için geçerli fiyat ya da canlı veri gerekli",
        );
        return;
    };
    let Some(atr) = app.current_atr().filter(|a| a.is_finite() && *a > 0.0) else {
        app.toast(Severity::Error, "ATR hesaplanamadı (yeterli mum yok)");
        return;
    };
    let dec = app.decimals();
    let (tp, sl) = match side {
        Side::Long => (entry + 3.0 * atr, (entry - 1.5 * atr).max(0.0)),
        Side::Short => ((entry - 3.0 * atr).max(0.0), entry + 1.5 * atr),
    };
    fields[3] = format!("{tp:.dec$}");
    fields[4] = format!("{sl:.dec$}");
    app.toast(
        Severity::Info,
        format!("ATR hedefleri: TP {} · SL {}", fields[3], fields[4]),
    );
}

fn handle_ind_settings_key(app: &mut App, key: KeyEvent) {
    let (mut fields, mut active) = match &app.modal {
        Modal::IndSettings { fields, active } => (fields.clone(), *active),
        _ => return,
    };
    match key.code {
        KeyCode::Esc => {
            app.modal = Modal::None;
            return;
        }
        KeyCode::Tab | KeyCode::Down => active = (active + 1) % fields.len(),
        KeyCode::BackTab | KeyCode::Up => active = (active + fields.len() - 1) % fields.len(),
        KeyCode::Char('d') => {
            app.indicators = IndicatorConfig::default();
            app.config_dirty = true;
            app.toast(
                Severity::Info,
                "Gösterge periyotları varsayılana döndürüldü",
            );
            app.modal = Modal::None;
            return;
        }
        KeyCode::Backspace => {
            fields[active].pop();
        }
        KeyCode::Enter => {
            let mut cfg = app.indicators;
            let u = |i: usize, def: usize| fields[i].trim().parse().unwrap_or(def);
            let f = |i: usize, def: f64| fields[i].trim().parse().unwrap_or(def);
            cfg.ma = [u(0, cfg.ma[0]), u(1, cfg.ma[1]), u(2, cfg.ma[2])];
            cfg.ema = [u(3, cfg.ema[0]), u(4, cfg.ema[1]), u(5, cfg.ema[2])];
            cfg.bb_period = u(6, cfg.bb_period);
            cfg.bb_mult = f(7, cfg.bb_mult);
            cfg.rsi_period = u(8, cfg.rsi_period);
            cfg.supertrend_period = u(9, cfg.supertrend_period);
            cfg.supertrend_mult = f(10, cfg.supertrend_mult);
            app.indicators = cfg.sanitized();
            app.config_dirty = true;
            app.toast(Severity::Info, "Gösterge ayarları kaydedildi");
            app.modal = Modal::None;
            return;
        }
        KeyCode::Char(c) if (c.is_ascii_digit() || c == '.') && fields[active].len() < 8 => {
            fields[active].push(c);
        }
        _ => {}
    }
    app.modal = Modal::IndSettings { fields, active };
}

fn handle_command_key(app: &mut App, key: KeyEvent) -> Effect {
    let mut input = match &app.modal {
        Modal::Command { input } => input.clone(),
        _ => return Effect::None,
    };
    match key.code {
        KeyCode::Esc => {
            app.modal = Modal::None;
            return Effect::None;
        }
        KeyCode::Backspace => {
            if input.is_empty() {
                app.modal = Modal::None;
                return Effect::None;
            }
            input.pop();
        }
        KeyCode::Enter => {
            app.modal = Modal::None;
            return execute_command(app, &input);
        }
        KeyCode::Char(c) if !c.is_control() && input.len() < 64 => {
            input.push(c);
        }
        _ => {}
    }
    app.modal = Modal::Command { input };
    Effect::None
}

/// Komut paleti yürütücüsü (`:theme tokyo`, `:tf 1d`, `:add ETH`, `:export csv`, `:version`, ...)
pub fn execute_command(app: &mut App, raw: &str) -> Effect {
    let parts: Vec<&str> = raw.split_whitespace().collect();
    let Some(&cmd) = parts.first() else {
        return Effect::None;
    };
    let arg = parts.get(1).copied().unwrap_or("");
    match cmd.to_lowercase().as_str() {
        "q" | "quit" | "exit" => return Effect::Quit,
        "help" | "yardim" | "yardım" => app.modal = Modal::Help,
        "scan" | "tara" => open_scanner(app),
        "heatmap" | "isi" => open_heatmap(app),
        "corr" | "korelasyon" => app.modal = Modal::Correlation,
        "arb" | "exchanges" | "borsa" => open_exchanges(app),
        "bt" | "backtest" => {
            let s = app.view.backtest_overlay.unwrap_or(StrategyId::EmaCross);
            app.modal = Modal::Backtest {
                strategy: s,
                matrix: false,
            };
        }
        "paper" | "journal" | "gunluk" => open_paper(app),
        "ind" | "ayar" => open_ind_settings(app),
        "ws" | "workspace" | "masa" => {
            const USAGE: &str =
                "Kullanım: :ws 1..4 (yükle) · :ws save 1..4 (kaydet) · :ws reset 1..4 (sil)";
            // Komutun tüm kalan belirteçleri: `:ws save 2` üç kelimeden oluşur
            let toks: Vec<&str> = parts[1..].to_vec();
            // `idx` konumundaki belirteç 1..=4 aralığında bir masa numarasıysa
            let slot = |idx: usize| {
                toks.get(idx)
                    .and_then(|t| t.parse::<u8>().ok())
                    .filter(|n| (1..=4).contains(n))
            };
            match toks.as_slice() {
                // :ws 2 → 2 numaralı masayı yükle (özel kayıt varsa onu, yoksa yerleşiği)
                [_] => match slot(0) {
                    Some(n) => {
                        let name = app.apply_workspace(n);
                        app.toast(Severity::Info, format!("Çalışma alanı {name}"));
                    }
                    None => app.toast(Severity::Error, USAGE),
                },
                // :ws save 2 → geçerli görünümü 2 numaralı masaya kaydet
                ["save" | "kaydet", _] => match slot(1) {
                    Some(n) => {
                        let name = app.save_workspace(n);
                        app.toast(Severity::Info, format!("Kaydedildi: {name}"));
                    }
                    None => app.toast(Severity::Error, USAGE),
                },
                // :ws reset 2 → özel kaydı sil; F2 yeniden yerleşik masayı yükler
                ["reset" | "sil", _] => match slot(1) {
                    Some(n) => {
                        app.custom_workspaces[(n - 1) as usize] = None;
                        app.config_dirty = true;
                        app.toast(
                            Severity::Info,
                            format!("F{n}: özel kayıt silindi, yerleşik masa geri geldi"),
                        );
                    }
                    None => app.toast(Severity::Error, USAGE),
                },
                _ => app.toast(Severity::Error, USAGE),
            }
        }
        "portfolio" | "port" | "portfoy" => open_portfolio(app),
        "depth" | "derinlik" => open_depth(app),
        "funding" | "fonlama" | "genislik" => open_funding(app),
        "radar" | "anomali" => open_radar(app),
        "ichi" | "ichimoku" => {
            app.view.show_ichimoku = !app.view.show_ichimoku;
            announce_toggle(
                app,
                app.view.show_ichimoku,
                "Ichimoku bulutu açıldı",
                "Ichimoku kapatıldı",
            );
        }
        "yapi" | "yapı" | "structure" => {
            app.view.show_structure = !app.view.show_structure;
            announce_toggle(
                app,
                app.view.show_structure,
                "Piyasa yapısı işaretleri açıldı",
                "Piyasa yapısı işaretleri kapatıldı",
            );
        }
        "oturum" | "sessions" => {
            app.view.show_sessions = !app.view.show_sessions;
            announce_toggle(
                app,
                app.view.show_sessions,
                "Oturum çizgileri açıldı",
                "Oturum çizgileri kapatıldı",
            );
        }
        "lik" | "likidasyon" => {
            app.view.show_liq = !app.view.show_liq;
            announce_toggle(
                app,
                app.view.show_liq,
                "Likidasyon bantları açıldı",
                "Likidasyon bantları kapatıldı",
            );
        }
        "st" | "supertrend" => {
            app.view.show_supertrend = !app.view.show_supertrend;
            announce_toggle(
                app,
                app.view.show_supertrend,
                "Supertrend + ATR açıldı",
                "Supertrend kapatıldı",
            );
        }
        "div" | "divergence" => {
            app.view.show_div = !app.view.show_div;
            announce_toggle(
                app,
                app.view.show_div,
                "RSI/CVD uyumsuzluk işaretleri açıldı",
                "Uyumsuzluk işaretleri kapatıldı",
            );
        }
        "add" | "ekle" => {
            if let Some(sym) = SymbolInfo::from_input(arg) {
                let p = sym.pair.clone();
                app.add_or_select_symbol(sym);
                app.toast(Severity::Info, format!("{p} eklendi"));
            } else {
                app.toast(Severity::Error, "Kullanım: :add ETH");
            }
        }
        "rm" | "sil" => {
            let idx = if arg.is_empty() {
                Some(app.symbol)
            } else {
                SymbolInfo::from_input(arg).and_then(|s| app.symbol_index(&s.pair))
            };
            if let Some(removed) = idx.and_then(|i| app.remove_symbol(i)) {
                app.toast(Severity::Info, format!("{removed} çıkarıldı"));
            } else {
                app.toast(Severity::Error, "Sembol çıkarılamadı");
            }
        }
        "tf" => {
            if let Some(i) = tf_by_label(arg) {
                app.set_timeframe(i);
            } else {
                app.toast(
                    Severity::Error,
                    "Geçerli periyotlar: 1w 1d 4h 1h 30m 15m 5m 1m 1s",
                );
            }
        }
        "theme" | "tema" => {
            if let Some(id) = ThemeId::parse(arg) {
                app.view.theme = id;
                app.config_dirty = true;
                app.toast(Severity::Info, format!("Tema: {}", id.name()));
            } else {
                app.toast(
                    Severity::Error,
                    "Temalar: binance, catppuccin, tokyo, amber, mono, light",
                );
            }
        }
        "split" | "layout" => {
            if let Some(l) = LayoutMode::parse(arg) {
                app.view.layout = l;
                app.config_dirty = true;
                app.toast(Severity::Info, format!("Düzen: {}", l.label()));
            } else {
                app.toast(Severity::Error, "Düzenler: 1, 2, 4, mtf");
            }
        }
        "mode" | "mod" => {
            if let Some(m) = ChartMode::parse(arg) {
                app.view.chart_mode = m;
                app.config_dirty = true;
            } else {
                app.toast(Severity::Error, "Modlar: mum, ha, cizgi");
            }
        }
        "sub" => {
            if let Some(sp) = SubPane::parse(arg) {
                app.view.sub_pane = sp;
                app.config_dirty = true;
            } else {
                app.toast(Severity::Error, "Alt bölmeler: kapali, rsi, macd, cvd");
            }
        }
        "alert" | "alarm" => {
            let spec = parts[1..].join("");
            if let Some((kind, val)) = Alert::parse_spec(&spec) {
                let pair = app.info().pair.clone();
                app.add_alert_kind(&pair, kind, val);
                app.toast(Severity::Info, format!("Alarm eklendi: {pair} ({spec})"));
            } else {
                app.toast(
                    Severity::Error,
                    "Kullanım: :alert 65000 | :alert rsi>70 | :alert %1.5",
                );
            }
        }
        "hline" | "sr" => {
            if let Ok(p) = arg.replace(',', "").parse::<f64>() {
                let pair = app.info().pair.clone();
                app.toggle_hline(&pair, p, 0.0);
                app.toast(
                    Severity::Info,
                    format!("S/R çizgisi: {}", fmt_price(p, app.decimals())),
                );
            } else {
                app.toast(Severity::Error, "Kullanım: :hline 61000");
            }
        }
        "clear" | "clear-drawings" => {
            let pair = app.info().pair.clone();
            let n = app.clear_drawings_for(&pair);
            app.toast(Severity::Info, format!("{pair}: {n} çizim temizlendi"));
        }
        "export" | "disa" => {
            if arg.eq_ignore_ascii_case("html") {
                return Effect::ExportHtml;
            }
            return Effect::ExportCsv;
        }
        "version" | "surum" | "sürüm" => {
            app.toast(Severity::Info, format!("tui-btc v{VERSION}"));
        }
        other => app.toast(Severity::Error, format!("Bilinmeyen komut: :{other}")),
    }
    Effect::None
}

// ---- Fare --------------------------------------------------------------------------------

/// Fare olayını işler; `hits` son çizimden gelen tıklanabilir alanlardır.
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
            {
                r.current_idx = g.start + ci;
                r.current_price = g.price_at((y - g.plot.y) as i64 * 2);
                app.view.ruler = Some(r);
            }
        }

        MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
            let steps = if m.kind == MouseEventKind::ScrollUp {
                1
            } else {
                -1
            };
            if hits.geom.is_none() {
                return Effect::None;
            }
            let plot_w = hits.geom.map_or(0, |g| g.plot.width);
            app.sync_auto_zoom(plot_w);
            app.zoom(steps);
            if let (Some(g), true) = (under, app.view.offset > 0) {
                let from_edge = (g.right() - 1 - x) as usize;
                let new_pitch = pitch_for(app.view.visible, g.plot.width);
                let shift = (from_edge / g.pitch) as i64 - (from_edge / new_pitch) as i64;
                app.set_offset(app.view.offset as i64 + shift);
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
                        app.toast(Severity::Info, format!("Tema: {}", app.view.theme.name()));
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
                    Hit::Position => open_position_modal(app),
                    Hit::Help => app.modal = Modal::Help,
                    Hit::Quit => return Effect::Quit,
                }
                return Effect::None;
            }

            if m.modifiers.contains(KeyModifiers::SHIFT) {
                if let Some(g) = under
                    && y < g.plot.y + g.price_h
                    && let Some(ci) = g.candle_at(x)
                {
                    let p = g.price_at((y - g.plot.y) as i64 * 2);
                    app.view.ruler = Some(Ruler {
                        anchor_idx: g.start + ci,
                        anchor_price: p,
                        current_idx: g.start + ci,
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
            if let Some(r) = &mut app.view.ruler {
                r.dragging = false;
            }
        }

        MouseEventKind::Drag(MouseButton::Left) => {
            if let (Some(mut r), Some(g)) = (app.view.ruler, under)
                && r.dragging
                && y < g.plot.y + g.price_h
            {
                if let Some(ci) = g.candle_at(x) {
                    r.current_idx = g.start + ci;
                    r.current_price = g.price_at((y - g.plot.y) as i64 * 2);
                    app.view.ruler = Some(r);
                }
                app.view.hover = Some((x, y));
                return Effect::None;
            }
            if let (Some(d), Some(g)) = (app.view.drag, hits.geom) {
                let moved = ((d.start_x as i64 - x as i64) as f64 / g.pitch as f64).round() as i64;
                app.set_offset(d.start_offset as i64 - moved);
                app.view.drag = Some(d);
            }
            app.view.hover = in_chart.then_some((x, y));
        }

        _ => {}
    }
    Effect::None
}
