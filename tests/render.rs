//! Arabirimin çok çeşitli terminal boyut, durum, tema ve pencere kombinasyonlarında paniksiz,
//! taşmadan ve her durumu doğru açıklayarak çizildiğini doğrular. (`dev` özelliği gerekir)

#![cfg(feature = "dev")]

use std::sync::OnceLock;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use tui_btc::app::{
    AlertKind, App, ChartMode, LayoutMode, Liquidation, Modal, Position as TradePos, Ruler,
    ScannerTab, Side, SubPane, SymbolInfo, TF_1M, TF_1S, TrendLine, candle_at, now_ms,
};
use tui_btc::sample::sample_app_at;
use tui_btc::strategy::StrategyId;
use tui_btc::theme::{ALL_THEMES, Theme};
use tui_btc::ui::{self, Hit, HitAreas, Toggle};

const NOW: i64 = 1_795_466_200_000;

fn base() -> App {
    static BASE: OnceLock<App> = OnceLock::new();
    BASE.get_or_init(|| sample_app_at(NOW)).clone()
}

fn render(app: &App, th: &Theme, w: u16, h: u16) -> (Buffer, HitAreas) {
    let mut terminal = Terminal::new(TestBackend::new(w, h)).expect("test backend");
    let mut hits = HitAreas::default();
    terminal
        .draw(|frame| hits = ui::draw(frame, app, th))
        .expect("çizim");
    (terminal.backend().buffer().clone(), hits)
}

fn lines(buf: &Buffer) -> Vec<String> {
    (0..buf.area.height)
        .map(|y| {
            (0..buf.area.width)
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
        })
        .collect()
}

fn contains(buf: &Buffer, needle: &str) -> bool {
    lines(buf).iter().any(|l| l.contains(needle))
}

fn find(buf: &Buffer, label: &str) -> Option<(u16, u16)> {
    lines(buf).iter().enumerate().find_map(|(y, l)| {
        l.find(label)
            .map(|b| (l[..b].chars().count() as u16, y as u16))
    })
}

#[derive(Clone, Copy, Debug)]
enum State {
    Full,
    Help,
    Search,
    Scanner,
    Portfolio,
    Command,
    AlertModal,
    PositionModal,
    Crosshair,
    Ruler,
    Empty,
    Error,
    SingleCandle,
    IndicatorsV4,
    CvdDrawings,
    LineLog,
    Split2,
    Grid4,
    Mtf4,
    Seconds,
    QuantV5,
    Backtest,
    Heatmap,
    Correlation,
    Exchanges,
    Paper,
    IndSettings,
    OverlaysV6,
    MatrixV6,
    Depth,
    Funding,
    Radar,
    OiPane,
    StochPane,
}

const STATES: [State; 34] = [
    State::Full,
    State::Help,
    State::Search,
    State::Scanner,
    State::Portfolio,
    State::Command,
    State::AlertModal,
    State::PositionModal,
    State::Crosshair,
    State::Ruler,
    State::Empty,
    State::Error,
    State::SingleCandle,
    State::IndicatorsV4,
    State::CvdDrawings,
    State::LineLog,
    State::Split2,
    State::Grid4,
    State::Mtf4,
    State::Seconds,
    State::QuantV5,
    State::Backtest,
    State::Heatmap,
    State::Correlation,
    State::Exchanges,
    State::Paper,
    State::IndSettings,
    State::OverlaysV6,
    State::MatrixV6,
    State::Depth,
    State::Funding,
    State::Radar,
    State::OiPane,
    State::StochPane,
];

fn build(state: State) -> App {
    let mut app = match state {
        State::Empty | State::Error => App::new(),
        _ => base(),
    };
    match state {
        State::Error => {
            app.series_mut(0, TF_1M).error =
                Some("istek gönderilemedi: bağlantı zaman aşımı".to_string());
        }
        State::SingleCandle => app.series_mut(0, TF_1M).candles = vec![candle_at(NOW, 61_166.8)],
        State::Help => app.modal = Modal::Help,
        State::Search => {
            app.modal = Modal::Search {
                query: "SO".into(),
                cursor: 0,
            }
        }
        State::Scanner => {
            app.modal = Modal::Scanner {
                tab: ScannerTab::Gainers,
                cursor: 0,
            }
        }
        State::Portfolio => {
            app.set_position(TradePos {
                symbol: "BTCUSDT".into(),
                side: Side::Long,
                entry: 60_000.0,
                qty: 0.5,
                leverage: 10.0,
                tp: None,
                sl: None,
            });
            app.modal = Modal::Portfolio { cursor: 0 };
        }
        State::Command => {
            app.modal = Modal::Command {
                input: "theme tokyo".into(),
            }
        }
        State::AlertModal => {
            app.add_alert_kind("BTCUSDT", AlertKind::RsiAbove, 70.0);
            app.modal = Modal::Alert {
                input: "%1.5".into(),
                selected: 0,
            };
        }
        State::PositionModal => {
            app.modal = Modal::Position {
                side: Side::Long,
                fields: [
                    "61000.0".into(),
                    "0.5".into(),
                    "10".into(),
                    "63000.0".into(),
                    "60000.0".into(),
                    "250".into(),
                ],
                active: 0,
            };
        }
        State::IndicatorsV4 => {
            app.view.show_ema = true;
            app.view.show_bb = true;
            app.view.show_vwap = true;
            app.view.sub_pane = SubPane::Rsi;
            app.view.chart_mode = ChartMode::HeikinAshi;
            let cur_px = app.tickers[0].price;
            app.add_alert("BTCUSDT", cur_px + 25.0);
            app.set_position(TradePos {
                symbol: "BTCUSDT".into(),
                side: Side::Long,
                entry: cur_px - 20.0,
                qty: 0.5,
                leverage: 10.0,
                tp: Some(cur_px + 45.0),
                sl: Some(cur_px - 45.0),
            });
            app.push_liquidation(
                0,
                &Liquidation {
                    symbol: "BTCUSDT".into(),
                    price: 61_120.0,
                    qty: 1.5,
                    quote_qty: 91_680.0,
                    ts: NOW,
                    sell: true,
                },
            );
        }
        State::CvdDrawings => {
            app.view.show_vpvr = true;
            app.view.show_fib = true;
            app.view.sub_pane = SubPane::Cvd;
            let cur_px = app.tickers[0].price;
            app.toggle_hline("BTCUSDT", cur_px + 30.0, 0.0);
            let cs = &app.series(0, TF_1M).unwrap().candles;
            let (c0, c1) = (cs[cs.len() - 35], cs[cs.len() - 5]);
            app.add_trendline(TrendLine {
                symbol: "BTCUSDT".into(),
                tf: TF_1M,
                t1: c0.open_time,
                p1: c0.low,
                t2: c1.open_time,
                p2: c1.high,
            });
        }
        State::LineLog => {
            app.view.chart_mode = ChartMode::Line;
            app.view.log_scale = true;
        }
        State::Split2 => app.view.layout = LayoutMode::Split2,
        State::Grid4 => {
            app.add_or_select_symbol(SymbolInfo::new("SOLUSDT", "SOL", 2));
            app.set_symbol(0);
            app.view.layout = LayoutMode::Grid4;
        }
        State::Mtf4 => app.view.layout = LayoutMode::Mtf4,
        State::Seconds => {
            app.set_symbol(1);
            app.set_timeframe(TF_1S);
        }
        State::QuantV5 => {
            app.view.show_supertrend = true;
            app.view.show_div = true;
            app.view.backtest_overlay = Some(StrategyId::Supertrend);
            app.view.book_group = 2;
            app.view.sub_pane = SubPane::Rsi;
        }
        State::Backtest => {
            app.modal = Modal::Backtest {
                strategy: StrategyId::Supertrend,
                matrix: false,
            }
        }
        // 5m: görünür pencere New York oturumunun açılışını (13:30 UTC) kapsar
        State::OverlaysV6 => {
            app.set_timeframe(6);
            app.view.show_ichimoku = true;
            app.view.show_structure = true;
            app.view.show_sessions = true;
            app.view.show_liq = true;
        }
        State::MatrixV6 => {
            app.modal = Modal::Backtest {
                strategy: StrategyId::Supertrend,
                matrix: true,
            }
        }
        State::Depth => app.modal = Modal::DepthChart,
        State::Funding => app.modal = Modal::FundingHist,
        State::Radar => app.modal = Modal::Radar { cursor: 3 },
        State::OiPane => app.view.sub_pane = SubPane::Oi,
        State::StochPane => app.view.sub_pane = SubPane::StochRsi,
        State::Heatmap => app.modal = Modal::Heatmap { cursor: 2 },
        State::Correlation => app.modal = Modal::Correlation,
        State::Exchanges => app.modal = Modal::Exchanges,
        State::Paper => {
            app.modal = Modal::Paper {
                tab: 0,
                side: Side::Long,
                fields: [
                    String::new(),
                    "0.1".into(),
                    "10".into(),
                    "63000".into(),
                    "60000".into(),
                ],
                active: 1,
                cursor: 0,
            };
        }
        State::IndSettings => {
            app.modal = Modal::IndSettings {
                fields: [
                    "7".into(),
                    "25".into(),
                    "99".into(),
                    "9".into(),
                    "21".into(),
                    "50".into(),
                    "20".into(),
                    "2.0".into(),
                    "14".into(),
                    "10".into(),
                    "3.0".into(),
                ],
                active: 0,
            };
        }
        State::Full | State::Crosshair | State::Ruler | State::Empty => {}
    }
    app.last_data = now_ms();
    if matches!(state, State::Crosshair | State::Ruler) {
        let (_, hits) = render(&app, &Theme::indexed(), 160, 44);
        let g = hits.geom.expect("grafik");
        if matches!(state, State::Crosshair) {
            app.view.hover = Some((
                g.plot.x + g.plot.width * 3 / 5,
                g.plot.y + g.plot.height / 2,
            ));
        } else {
            let c0 = app.cur().candles[g.start + 5];
            let c1 = app.cur().candles[g.start + g.n.saturating_sub(5)];
            app.view.ruler = Some(Ruler {
                anchor_idx: g.start + 5,
                anchor_price: c0.close,
                current_idx: g.start + g.n.saturating_sub(5),
                current_price: c1.close,
                dragging: false,
            });
        }
    }
    app
}

const WIDTHS: [u16; 14] = [0, 1, 55, 56, 72, 95, 96, 117, 118, 140, 160, 180, 200, 240];
const HEIGHTS: [u16; 12] = [0, 1, 15, 16, 20, 24, 29, 30, 34, 44, 52, 66];

#[test]
fn never_panics_and_keeps_click_targets_on_screen() {
    let th = Theme::indexed();
    for w in WIDTHS {
        for h in HEIGHTS {
            for state in STATES {
                let (_, hits) = render(&build(state), &th, w, h);
                for (hit, rect) in hits.hits() {
                    assert!(
                        rect.x + rect.width <= w && rect.y + rect.height <= h,
                        "{w}x{h} {state:?}: {hit:?} ekran dışında {rect:?}"
                    );
                }
            }
        }
    }
    for id in ALL_THEMES {
        let th = Theme::for_id(id, true);
        for state in [
            State::CvdDrawings,
            State::Mtf4,
            State::Scanner,
            State::Portfolio,
        ] {
            let _ = render(&build(state), &th, 180, 46);
        }
    }
}

#[test]
fn v4_features_render_cleanly() {
    let th = Theme::truecolor();
    let (buf, hits) = render(&build(State::CvdDrawings), &th, 200, 52);
    for expected in [
        "POC", "CVD", "S/R", "61.8%", "VPVR", "FIB", "Basis", "OI ", "L/S ", "1d", "30m",
    ] {
        assert!(contains(&buf, expected), "eksik: {expected}");
    }
    assert!(hits.hits().iter().any(|(h, _)| matches!(h, Hit::Scanner)));

    // MTF 2x2: aynı coinin 4 farklı periyodu
    let (mtf, _) = render(&build(State::Mtf4), &th, 200, 52);
    for expected in ["BTC/USDT 4h", "BTC/USDT 1h", "BTC/USDT 15m", "BTC/USDT 1m"] {
        assert!(contains(&mtf, expected), "MTF eksik: {expected}");
    }

    // Tarayıcı, Portföy, R:R Pozisyon ve Komut Paleti
    let (scan, _) = render(&build(State::Scanner), &th, 160, 44);
    assert!(
        contains(&scan, "Piyasa Tarayıcı")
            && contains(&scan, "Yükselenler")
            && contains(&scan, "SOLUSDT")
    );

    let (port, _) = render(&build(State::Portfolio), &th, 160, 44);
    assert!(contains(&port, "Yerel Portföy Özeti") && contains(&port, "Toplam PnL"));

    let (pos, _) = render(&build(State::PositionModal), &th, 160, 44);
    assert!(contains(&pos, "R:R 1:2.00") && contains(&pos, "Önerilen miktar"));

    let (cmd, _) = render(&build(State::Command), &th, 160, 44);
    assert!(contains(&cmd, "theme tokyo"));
}

#[test]
fn v5_features_render_cleanly() {
    let th = Theme::truecolor();
    let (q, _) = render(&build(State::QuantV5), &th, 200, 52);
    for expected in ["ST", "DIV", "BT:Supertrend", "ATR ", "EMİR DEFTERİ [×50]"] {
        assert!(contains(&q, expected), "QuantV5 eksik: {expected}");
    }

    let (bt, _) = render(&build(State::Backtest), &th, 160, 44);
    assert!(
        contains(&bt, "Anlık Backtest")
            && contains(&bt, "Supertrend")
            && contains(&bt, "Net Getiri")
    );

    let (hm, _) = render(&build(State::Heatmap), &th, 160, 44);
    assert!(contains(&hm, "Piyasa Isı Haritası") && contains(&hm, "BTC") && contains(&hm, "SOL"));

    let (co, _) = render(&build(State::Correlation), &th, 160, 44);
    assert!(contains(&co, "Korelasyon Matrisi") && contains(&co, "1.00"));

    let (ex, _) = render(&build(State::Exchanges), &th, 160, 44);
    assert!(
        contains(&ex, "Çoklu Borsa")
            && contains(&ex, "Bybit")
            && contains(&ex, "OKX")
            && contains(&ex, "Arbitraj")
    );

    let (pp, _) = render(&build(State::Paper), &th, 160, 44);
    assert!(
        contains(&pp, "Paper Trading")
            && contains(&pp, "Bakiye")
            && contains(&pp, "Açık Pozisyonlar")
    );

    let (ind, _) = render(&build(State::IndSettings), &th, 160, 44);
    assert!(contains(&ind, "Gösterge Periyot Ayarları") && contains(&ind, "Supertrend"));
}

#[test]
fn click_targets_line_up_with_their_labels() {
    let (buf, hits) = render(&build(State::Full), &Theme::indexed(), 180, 44);
    let (x, y) = find(&buf, "DOGE").expect("DOGE etiketi");
    assert_eq!(hits.hit_at(x, y), Some(Hit::Symbol(1)));

    for (label, want) in [
        (" 1d", Hit::Timeframe(1)),
        (" 5m", Hit::Timeframe(6)),
        (" 1s", Hit::Timeframe(8)),
        ("hacim", Hit::Toggle(Toggle::Volume)),
        ("tara", Hit::Scanner),
    ] {
        let (x, y) = find(&buf, label).unwrap_or_else(|| panic!("{label} etiketi"));
        assert_eq!(hits.hit_at(x, y), Some(want), "{label}");
    }
}

#[test]
fn rows_fill_the_frame_without_wide_characters() {
    for state in STATES {
        let (buf, _) = render(&build(state), &Theme::truecolor(), 160, 44);
        for (y, l) in lines(&buf).into_iter().enumerate() {
            assert_eq!(
                l.chars().count(),
                160,
                "{state:?} satır {y} tam genişlikte olmalı"
            );
            for c in l.chars() {
                assert!(
                    !c.is_control() && !is_wide(c),
                    "{state:?} satır {y}: hizayı bozan karakter {c:?}"
                );
            }
        }
    }
}

fn is_wide(c: char) -> bool {
    matches!(
        c as u32,
        0x1100..=0x115F | 0x2E80..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0xFE30..=0xFE6F
            | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6 | 0x1F000..=0x1FFFF
    )
}

#[test]
fn v6_features_render_cleanly() {
    let th = Theme::truecolor();

    // Yeni grafik katmanları ve lejant rozetleri
    let (ov, _) = render(&build(State::OverlaysV6), &th, 200, 52);
    for expected in ["ICH", "YAP", "OTU", "LİK", "NYH", "NYL"] {
        assert!(contains(&ov, expected), "OverlaysV6 eksik: {expected}");
    }
    assert!(
        contains(&ov, "BOS") || contains(&ov, "CHoCH"),
        "piyasa yapısı etiketi"
    );
    assert!(contains(&ov, "LİK "), "tahmini likidasyon bandı");

    // Grafikteki Paper pozisyon çizgileri (örnek pozisyon fiyata yakındır)
    let (full, _) = render(&build(State::Full), &th, 200, 52);
    for expected in ["PGİR", "PTP", "PSL"] {
        assert!(contains(&full, expected), "Paper çizgisi eksik: {expected}");
    }

    // Backtest karşılaştırma matrisi: en iyi net getiri yıldızla işaretli
    let (mx, _) = render(&build(State::MatrixV6), &th, 160, 44);
    for expected in ["5 Strateji Karşılaştırması", "★", "Sharpe", "MaxDD"] {
        assert!(contains(&mx, expected), "Matris eksik: {expected}");
    }
    let (detail, _) = render(&build(State::Backtest), &th, 160, 44);
    assert!(contains(&detail, "Sharpe") && !contains(&detail, "★"));

    // Derinlik grafiği
    let (dp, _) = render(&build(State::Depth), &th, 160, 44);
    for expected in [
        "Emir Defteri Derinliği",
        "ALIŞ",
        "SATIŞ",
        "10 bp bant",
        "dengesizlik",
        "◆",
    ] {
        assert!(contains(&dp, expected), "Derinlik eksik: {expected}");
    }

    // Fonlama geçmişi ve piyasa genişliği
    let (fd, _) = render(&build(State::Funding), &th, 160, 44);
    for expected in [
        "Fonlama Geçmişi & Piyasa Genişliği",
        "Yükselen",
        "Düşen",
        "Ort. fonlama",
        "toplam",
    ] {
        assert!(
            contains(&fd, expected),
            "Fonlama penceresi eksik: {expected}"
        );
    }

    // Anomali radarı
    let (rd, _) = render(&build(State::Radar), &th, 160, 44);
    for expected in ["Anomali Radarı", "Sembol", "Hareket", "Hız", "24 saatlik"] {
        assert!(contains(&rd, expected), "Radar eksik: {expected}");
    }

    // Yeni alt bölmeler: OI serisinin zaman aralığı etiketi
    let (oi, _) = render(&build(State::OiPane), &th, 200, 52);
    assert!(contains(&oi, "→"), "OI zaman aralığı etiketi");
    let (_, _) = render(&build(State::StochPane), &th, 200, 52);

    // Portföy: yerel pozisyonların altında salt-okunur gerçek hesap bölümü
    let (port, _) = render(&build(State::Portfolio), &th, 160, 44);
    for expected in [
        "Yerel Portföy Özeti",
        "Toplam PnL",
        "Gerçek Hesap (salt-okunur)",
        "Cüzdan",
    ] {
        assert!(contains(&port, expected), "Portföy eksik: {expected}");
    }
}

#[test]
fn v6_modals_render_on_indexed_palette_too() {
    let th = Theme::indexed();
    for state in [
        State::OverlaysV6,
        State::MatrixV6,
        State::Depth,
        State::Funding,
        State::Radar,
        State::OiPane,
    ] {
        let _ = render(&build(state), &th, 180, 46);
    }
}

#[test]
fn version_is_visible_in_help_and_status_row() {
    let th = Theme::truecolor();
    let ver = format!("v{}", tui_btc::VERSION);

    // Yardım ekranının başlığında her boyutta
    let (buf, _) = render(&build(State::Help), &th, 120, 40);
    assert!(contains(&buf, &ver), "yardım başlığında sürüm yok: {ver}");

    // Durum satırında geniş ve dar terminalde
    for (w, h) in [(200, 52), (120, 40), (80, 24)] {
        let (buf, hits) = render(&build(State::Full), &th, w, h);
        assert!(contains(&buf, &ver), "{w}x{h}: durum satırında sürüm yok");
        for (hit, rect) in hits.hits() {
            assert!(
                rect.x + rect.width <= w && rect.y + rect.height <= h,
                "{hit:?} {rect:?}"
            );
        }
    }
}
