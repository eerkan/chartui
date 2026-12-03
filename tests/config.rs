//! `config` modülünün genel API'si üzerinden davranışını sınayan entegrasyon testleri.

use std::fs;
use tui_btc::app::{AlertKind, App, LayoutMode, Position, Side, SubPane, SymbolInfo, TrendLine};
use tui_btc::config::*;
use tui_btc::theme::ThemeId;

#[test]
fn roundtrip_preserves_v4_fields() {
    let mut app = App::new();
    app.add_or_select_symbol(SymbolInfo::new("SOLUSDT", "SOL", 2));
    app.set_timeframe(1); // 1d
    app.view.theme = ThemeId::TokyoNight;
    app.view.layout = LayoutMode::Mtf4;
    app.view.show_vpvr = true;
    app.view.show_fib = true;
    app.view.sub_pane = SubPane::Cvd;
    app.indicators.rsi_period = 21;
    app.save_workspace(2);
    app.toggle_hline("SOLUSDT", 155.5, 0.1);
    app.add_trendline(TrendLine {
        symbol: "SOLUSDT".into(),
        tf: 1,
        t1: 1000,
        p1: 140.0,
        t2: 2000,
        p2: 160.0,
    });
    app.add_alert_kind("SOLUSDT", AlertKind::RsiAbove, 75.0);
    app.set_position(Position {
        symbol: "SOLUSDT".into(),
        side: Side::Long,
        entry: 150.0,
        qty: 10.0,
        leverage: 5.0,
        tp: Some(180.0),
        sl: Some(140.0),
    });

    let cfg = Config::from_app(&app);
    let dir = std::env::temp_dir().join(format!("tui-btc-cfg-v4-{}", std::process::id()));
    let file = dir.join("config.toml");
    cfg.save_to(&file).expect("save");
    let loaded = Config::load_from(&file).expect("load");
    let _ = fs::remove_dir_all(&dir);

    assert_eq!(loaded, cfg);
    let mut restored = App::new();
    loaded.apply_to(&mut restored);
    assert_eq!(restored.view.layout, LayoutMode::Mtf4);
    assert_eq!(restored.view.sub_pane, SubPane::Cvd);
    assert_eq!(restored.indicators.rsi_period, 21);
    assert_eq!(restored.hlines.len(), 1);
    assert_eq!(restored.trendlines.len(), 1);
    assert_eq!(restored.alerts[0].kind, AlertKind::RsiAbove);
    // Özel masa kaydı: 2 numaralı slotta, diğerleri boş
    assert_eq!(cfg.custom_workspaces.len(), 1);
    assert_eq!(cfg.custom_workspaces[0].slot, 2);
    assert!(restored.custom_workspaces[1].is_some());
    assert!(restored.custom_workspaces[0].is_none());
}
