//! `input` modülünün genel API'si üzerinden davranışını sınayan entegrasyon testleri.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use tui_btc::app::{AlertKind, App, LayoutMode, Modal, Severity, Side, SubPane, TF_1M};
use tui_btc::input::*;
use tui_btc::theme::ThemeId;

fn press(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)
}

#[test]
fn command_palette_executes_commands() {
    let mut app = App::new();
    assert_eq!(execute_command(&mut app, "add ETH"), Effect::None);
    assert_eq!(app.info().pair, "ETHUSDT");
    assert_eq!(execute_command(&mut app, "tf 1d"), Effect::None);
    assert_eq!(app.timeframe, 1);
    assert_eq!(execute_command(&mut app, "theme tokyo"), Effect::None);
    assert_eq!(app.view.theme, ThemeId::TokyoNight);
    assert_eq!(execute_command(&mut app, "split mtf"), Effect::None);
    assert_eq!(app.view.layout, LayoutMode::Mtf4);
    assert_eq!(execute_command(&mut app, "sub cvd"), Effect::None);
    assert_eq!(app.view.sub_pane, SubPane::Cvd);
    assert_eq!(execute_command(&mut app, "alert rsi>70"), Effect::None);
    assert_eq!(app.alerts[0].kind, AlertKind::RsiAbove);
    assert_eq!(execute_command(&mut app, "export csv"), Effect::ExportCsv);
    assert_eq!(execute_command(&mut app, "export html"), Effect::ExportHtml);
    assert_eq!(execute_command(&mut app, "q"), Effect::Quit);
}

#[test]
fn v4_shortcuts_toggle_vpvr_fib_scanner_portfolio_and_drawings() {
    let mut app = App::new();
    app.series_mut(0, TF_1M).candles = (0..40)
        .map(|i| tui_btc::app::Candle {
            open_time: i * 60_000,
            open: 100.0,
            high: 105.0,
            low: 95.0,
            close: 102.0,
            ..Default::default()
        })
        .collect();
    let geom = tui_btc::chart::geom(ratatui::layout::Rect::new(0, 0, 120, 30), 40, &app.view);

    on_key_with_geom(&mut app, press('V'), 100, geom);
    assert!(app.view.show_vpvr);
    on_key_with_geom(&mut app, press('F'), 100, geom);
    assert!(app.view.show_fib);
    on_key_with_geom(&mut app, press('D'), 100, geom);
    assert_eq!(app.hlines.len(), 1);
    on_key_with_geom(&mut app, press('T'), 100, geom);
    assert!(app.pending_trend.is_some());
    on_key_with_geom(&mut app, press('T'), 100, geom);
    assert_eq!(app.trendlines.len(), 1);

    on_key(&mut app, press('S'), 100);
    assert!(matches!(app.modal, Modal::Scanner { .. }));
    assert!(app.scanner_requested);
    on_key(
        &mut app,
        KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
        100,
    );
    on_key(&mut app, press('O'), 100);
    assert!(matches!(app.modal, Modal::Portfolio { .. }));
}

#[test]
fn v5_shortcuts_and_workspaces_work() {
    let mut app = App::new();
    let esc = KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE);

    on_key(&mut app, press('U'), 100);
    assert!(app.view.show_supertrend);
    on_key(&mut app, press('M'), 100);
    assert!(app.view.show_div);
    on_key(&mut app, press('.'), 100);
    assert_eq!(app.view.book_group, 1);
    on_key(&mut app, press(','), 100);
    assert_eq!(app.view.book_group, 0);

    on_key(
        &mut app,
        KeyEvent::new(KeyCode::F(4), KeyModifiers::NONE),
        100,
    );
    assert!(
        app.view.show_bb
            && app.view.show_supertrend
            && app.view.show_div
            && app.view.sub_pane == SubPane::Macd
    );

    for (ch, check) in [
        ('B', matches_backtest as fn(&Modal) -> bool),
        ('H', matches_heatmap),
        ('K', matches_corr),
        ('X', matches_exchanges),
        ('J', matches_paper),
        ('I', matches_ind),
    ] {
        on_key(&mut app, press(ch), 100);
        assert!(check(&app.modal), "tuş {ch} modalı açmadı");
        on_key(&mut app, esc, 100);
        assert!(matches!(app.modal, Modal::None));
    }

    assert_eq!(execute_command(&mut app, "ws 3"), Effect::None);
    assert_eq!(app.view.layout, LayoutMode::Mtf4);
}

fn down() -> KeyEvent {
    KeyEvent::new(KeyCode::Down, KeyModifiers::NONE)
}

fn up() -> KeyEvent {
    KeyEvent::new(KeyCode::Up, KeyModifiers::NONE)
}

fn enter() -> KeyEvent {
    KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)
}

#[test]
fn v6_overlay_toggles_and_windows_work() {
    let mut app = App::new();
    let esc = KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE);

    on_key(&mut app, press('C'), 100);
    on_key(&mut app, press('Y'), 100);
    on_key(&mut app, press('n'), 100);
    assert!(app.view.show_ichimoku && app.view.show_structure && app.view.show_liq);
    assert!(app.config_dirty, "görünüm değişikliği kaydedilmeye hazır");

    // 4 saat üstü periyotlarda oturumlar çizilmez; anahtar açılır ve bu bildirilir
    app.set_timeframe(1); // 1d
    on_key(&mut app, press('Z'), 100);
    assert!(app.view.show_sessions);
    assert!(
        app.toast
            .as_ref()
            .is_some_and(|t| t.msg.contains("4h ve altı")),
        "{:?}",
        app.toast
    );

    on_key(&mut app, press('E'), 100);
    assert!(matches!(app.modal, Modal::DepthChart) && app.depth_requested);
    on_key(&mut app, esc, 100);
    on_key(&mut app, press('N'), 100);
    assert!(
        matches!(app.modal, Modal::FundingHist)
            && app.extra_meta_requested
            && app.scanner_requested
    );
    on_key(&mut app, esc, 100);
    on_key(&mut app, press('R'), 100);
    assert!(matches!(app.modal, Modal::Radar { .. }) && app.scanner_requested);
    // Radar boşken Enter hiçbir sembol açmaz
    on_key(&mut app, enter(), 100);
    assert!(matches!(app.modal, Modal::Radar { .. }));

    // Komut paleti aynı anahtarları değiştirir
    assert_eq!(execute_command(&mut app, "ichi"), Effect::None);
    assert!(!app.view.show_ichimoku);
    assert_eq!(execute_command(&mut app, "derinlik"), Effect::None);
    assert!(matches!(app.modal, Modal::DepthChart));
}

#[test]
fn backtest_matrix_navigates_ranked_list() {
    let mut app = App::new();
    app.series_mut(0, TF_1M).candles = (0..160)
        .map(|i| {
            let p = 100.0 + (i as f64 * 0.31).sin() * 9.0;
            tui_btc::app::Candle {
                open_time: i * 60_000,
                open: p,
                high: p + 0.8,
                low: p - 0.8,
                close: p + 0.3,
                ..Default::default()
            }
        })
        .collect();

    on_key(&mut app, press('B'), 100);
    assert!(matches!(app.modal, Modal::Backtest { matrix: false, .. }));
    on_key(&mut app, press('m'), 100);
    let first = match app.modal {
        Modal::Backtest { strategy, matrix } => {
            assert!(matrix);
            strategy
        }
        _ => unreachable!(),
    };
    on_key(&mut app, down(), 100);
    let moved = match app.modal {
        Modal::Backtest { strategy, matrix } => {
            assert!(matrix);
            strategy
        }
        _ => unreachable!(),
    };
    assert_ne!(first, moved, "aşağı tuşu sıralı listede bir adım ilerletir");
    on_key(&mut app, up(), 100);
    assert!(matches!(app.modal, Modal::Backtest { strategy, matrix: true } if strategy == first));
    // Enter ve m ayrıntı görünümüne döner; Esc kapatır
    on_key(&mut app, enter(), 100);
    assert!(matches!(app.modal, Modal::Backtest { matrix: false, .. }));
    on_key(&mut app, press('m'), 100);
    assert!(matches!(app.modal, Modal::Backtest { matrix: true, .. }));
    on_key(
        &mut app,
        KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
        100,
    );
    assert!(matches!(app.modal, Modal::None));
}

#[test]
fn workspace_save_load_and_reset() {
    let mut app = App::new();
    // Yerleşik F3: MTF 2x2 masası
    assert_eq!(execute_command(&mut app, "ws 3"), Effect::None);
    assert_eq!(app.view.layout, LayoutMode::Mtf4);

    // Geçerli görünümü (MTF + Ichimoku) 3 numaralı masaya kaydet
    app.view.show_ichimoku = true;
    assert_eq!(execute_command(&mut app, "ws save 3"), Effect::None);
    assert!(app.custom_workspaces[2].is_some());
    assert!(app.config_dirty);

    app.view.show_ichimoku = false;
    app.view.layout = LayoutMode::Single;
    assert_eq!(execute_command(&mut app, "ws 3"), Effect::None);
    assert_eq!(app.view.layout, LayoutMode::Mtf4);
    assert!(app.view.show_ichimoku, "özel kayıt yüklenir");

    // F3 tuşu da özel kaydı kullanır
    app.view.show_ichimoku = false;
    on_key(
        &mut app,
        KeyEvent::new(KeyCode::F(3), KeyModifiers::NONE),
        100,
    );
    assert!(app.view.show_ichimoku);

    // Silinince yerleşik masa geri gelir (yerleşik F3 Ichimoku'ya dokunmaz)
    assert_eq!(execute_command(&mut app, "ws reset 3"), Effect::None);
    assert!(app.custom_workspaces[2].is_none());
    assert_eq!(execute_command(&mut app, "ws 3"), Effect::None);
    assert_eq!(app.view.layout, LayoutMode::Mtf4);

    // Geçersiz kullanım: aralık dışı ya da eksik numara yükleme yapmaz
    app.view.layout = LayoutMode::Single;
    assert_eq!(execute_command(&mut app, "ws 9"), Effect::None);
    assert_eq!(execute_command(&mut app, "ws save"), Effect::None);
    assert_eq!(app.view.layout, LayoutMode::Single);
    assert!(
        app.toast
            .as_ref()
            .is_some_and(|t| t.severity == Severity::Error)
    );
}

#[test]
fn paper_atr_targets_and_journal_export() {
    let mut app = App::new();
    // Menzili sabit 3 olan yükselen bir seri: ATR her yumuşatma altında 3'tür
    app.series_mut(0, TF_1M).candles = (0..40)
        .map(|i| tui_btc::app::Candle {
            open_time: i * 60_000,
            open: 100.0 + i as f64,
            high: 102.0 + i as f64,
            low: 99.0 + i as f64,
            close: 101.0 + i as f64,
            ..Default::default()
        })
        .collect();
    app.tickers[0].updated = 1; // fiyat hazır
    app.tickers[0].price = 140.0;

    on_key(&mut app, press('J'), 100);
    on_key(&mut app, press('s'), 100);
    let Modal::Paper { fields, side, .. } = &app.modal else {
        unreachable!()
    };
    assert_eq!(*side, Side::Long);
    // Long: TP = giriş + 3×ATR, SL = giriş − 1.5×ATR
    assert_eq!(fields[3], "149.0");
    assert_eq!(fields[4], "135.5");

    // Short: hedefler ters yöne çevrilir
    on_key(&mut app, press(' '), 100);
    on_key(&mut app, press('s'), 100);
    let Modal::Paper { fields, .. } = &app.modal else {
        unreachable!()
    };
    assert_eq!(fields[3], "131.0");
    assert_eq!(fields[4], "144.5");

    // e: işlem günlüğünü CSV olarak dışa aktar (pencere açık kalır)
    assert_eq!(on_key(&mut app, press('e'), 100), Effect::ExportPaperCsv);
    assert!(matches!(app.modal, Modal::Paper { .. }));
}

#[test]
fn atr_targets_need_data() {
    let mut app = App::new();
    on_key(&mut app, press('J'), 100);
    on_key(&mut app, press('s'), 100);
    let Modal::Paper { fields, .. } = &app.modal else {
        unreachable!()
    };
    assert!(
        fields[3].is_empty() && fields[4].is_empty(),
        "veri yokken hedef yazılmaz"
    );
    assert!(
        app.toast
            .as_ref()
            .is_some_and(|t| t.severity == Severity::Error)
    );
}

fn matches_backtest(m: &Modal) -> bool {
    matches!(m, Modal::Backtest { .. })
}
fn matches_heatmap(m: &Modal) -> bool {
    matches!(m, Modal::Heatmap { .. })
}
fn matches_corr(m: &Modal) -> bool {
    matches!(m, Modal::Correlation)
}
fn matches_exchanges(m: &Modal) -> bool {
    matches!(m, Modal::Exchanges)
}
fn matches_paper(m: &Modal) -> bool {
    matches!(m, Modal::Paper { .. })
}
fn matches_ind(m: &Modal) -> bool {
    matches!(m, Modal::IndSettings { .. })
}

#[test]
fn version_command_reports_package_version() {
    let mut app = App::new();
    assert_eq!(execute_command(&mut app, "version"), Effect::None);
    let expected = format!("tui-btc v{}", tui_btc::VERSION);
    assert_eq!(
        app.active_toast().map(|t| t.msg.clone()).as_deref(),
        Some(expected.as_str())
    );
    // Türkçe adlar ve büyük/küçük harf aynı sonucu verir
    for alias in ["surum", "sürüm", "VERSION"] {
        execute_command(&mut app, alias);
        assert_eq!(
            app.active_toast().map(|t| t.msg.clone()).as_deref(),
            Some(expected.as_str()),
            ":{alias}"
        );
    }
}
