//! Integration tests exercising the behavior through the public API of the `config` module.

use chartui::app::now_ms;
use chartui::app::{
    AlertKind, AlertOptions, App, ChartMode, LayoutMode, Position, Side, SubPane, SymbolInfo,
    TrendLine,
};
use chartui::config::*;
use chartui::persist::{former_env, user_file};
use chartui::sessions::Zone;
use chartui::strategy::{BacktestSettings, Direction};
use chartui::theme::ThemeId;
use std::fs;

#[test]
fn roundtrip_preserves_v4_fields() {
    let mut app = App::new();
    app.add_or_select_symbol(SymbolInfo::new("SOLUSDT", "SOL", 2));
    app.set_timeframe(1); // 1d
    app.view.theme = ThemeId::TokyoNight;
    app.view.layout = LayoutMode::Mtf4;
    app.view.show_vpvr = true;
    app.view.show_fib = true;
    app.view.percent_scale = true;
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
    app.backtest = BacktestSettings {
        fee_pct: 0.05,
        slippage_pct: 0.02,
        direction: Direction::Long,
    };
    app.add_alert_with(
        "SOLUSDT",
        AlertKind::Turn,
        0.0,
        AlertOptions {
            repeat: true,
            lifetime_ms: Some(86_400_000),
        },
    );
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
    let dir = std::env::temp_dir().join(format!("chartui-cfg-v4-{}", std::process::id()));
    let file = dir.join("config.toml");
    cfg.save_to(&file).expect("save");
    let loaded = Config::load_from(&file).expect("load");
    let _ = fs::remove_dir_all(&dir);

    assert_eq!(loaded, cfg);
    let mut restored = App::new();
    loaded.apply_to(&mut restored);
    assert_eq!(restored.view.layout, LayoutMode::Mtf4);
    assert_eq!(restored.view.sub_pane, SubPane::Cvd);
    assert!(
        restored.view.percent_scale,
        "the percent axis is saved and restored"
    );
    assert_eq!(restored.indicators.rsi_period, 21);
    assert_eq!(
        restored.backtest, app.backtest,
        "the backtest costs and sides"
    );
    assert_eq!(restored.hlines.len(), 1);
    assert_eq!(restored.trendlines.len(), 1);
    assert_eq!(restored.alerts[0].kind, AlertKind::RsiAbove);
    // A repeating alert with a lifetime, and the chart it watches
    let turn = &restored.alerts[1];
    assert_eq!(turn.kind, AlertKind::Turn);
    assert!(turn.repeat);
    assert_eq!(turn.chart, Some(ChartMode::Renko));
    assert_eq!(turn.tf, Some(1));
    assert!(
        turn.expires.unwrap() > now_ms(),
        "the lifetime that is left is saved"
    );
    // Custom workspace record: in slot 2, the others empty
    assert_eq!(cfg.custom_workspaces.len(), 1);
    assert_eq!(cfg.custom_workspaces[0].slot, 2);
    assert!(restored.custom_workspaces[1].is_some());
    assert!(restored.custom_workspaces[0].is_none());
}

mod common;

use chartui::persist::Loaded;
use common::TempDir;

#[test]
fn corrupt_file_is_kept_as_backup_instead_of_being_overwritten() {
    let dir = TempDir::new("broken-config");
    let file = dir.path.join("config.toml");
    fs::write(&file, "theme = [broken\n").expect("write");

    let loaded = Config::load(&file);

    assert_eq!(loaded.value, Config::default());
    assert!(loaded.writable);
    let warning = loaded.warning.expect("warning");
    assert!(
        warning.contains("config.toml") && warning.contains("kept as"),
        "{warning}"
    );
    // The original content was not lost; the old name is free again, so saving can proceed safely
    assert!(!file.exists());
    let backups: Vec<_> = fs::read_dir(&dir.path)
        .expect("directory")
        .map(|e| e.expect("entry").path())
        .collect();
    assert_eq!(backups.len(), 1);
    let backup = backups[0]
        .file_name()
        .expect("name")
        .to_string_lossy()
        .into_owned();
    assert!(backup.starts_with("config.toml.broken-"), "{backup}");
    assert_eq!(
        fs::read_to_string(&backups[0]).expect("read"),
        "theme = [broken\n"
    );
    Config::default().save_to(&file).expect("save");
    assert!(Config::load_from(&file).is_some());
}

#[test]
fn missing_or_empty_file_loads_defaults_silently() {
    let dir = TempDir::new("empty-config");
    let fresh = Config::load(&dir.path.join("missing.toml"));
    assert_eq!(
        fresh,
        Loaded {
            value: Config::default(),
            warning: None,
            writable: true,
        }
    );
    let file = dir.path.join("config.toml");
    fs::write(&file, "   \n").expect("write");
    assert_eq!(Config::load(&file), fresh);
    // An empty file does not count as broken: no backup is created
    assert_eq!(fs::read_dir(&dir.path).expect("directory").count(), 1);
}

#[cfg(unix)]
#[test]
fn file_that_cannot_be_backed_up_is_never_overwritten() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new("read-only-config");
    let file = dir.path.join("config.toml");
    fs::write(&file, "theme = [broken\n").expect("write");
    fs::set_permissions(&dir.path, fs::Permissions::from_mode(0o555)).expect("permissions");

    let loaded = Config::load(&file);

    assert!(
        !loaded.writable,
        "not backed up: the file must not be written"
    );
    assert!(
        loaded
            .warning
            .clone()
            .is_some_and(|w| w.contains("not be overwritten")),
        "{:?}",
        loaded.warning
    );
    // The file is in place and uncorrupted
    assert_eq!(
        fs::read_to_string(&file).expect("read"),
        "theme = [broken\n"
    );
    fs::set_permissions(&dir.path, fs::Permissions::from_mode(0o755)).expect("permissions");
}

#[test]
fn workspace_records_saved_by_older_versions_still_load() {
    let mut app = App::new();
    app.view.show_volume = false;
    app.view.log_scale = true;
    app.view.book_group = 3;
    app.save_workspace(1);

    // A file written by the old version: the workspace record lacks the volume, log scale,
    // percent axis and grouping fields
    let full = toml::to_string_pretty(&Config::from_app(&app)).expect("serialize");
    let old: String = full
        .lines()
        .filter(|l| {
            let t = l.trim_start();
            !(t.starts_with("show_volume =")
                || t.starts_with("log_scale =")
                || t.starts_with("percent_scale =")
                || t.starts_with("book_group ="))
        })
        .collect::<Vec<_>>()
        .join("\n");

    let old_cfg = Config::parse(&old).expect("old record loads");
    let preset = old_cfg.custom_workspaces[0].clone();
    assert!(preset.show_volume, "an old record counts as volume on");
    assert!(!preset.log_scale);
    assert!(
        !preset.percent_scale,
        "an old record counts as percent axis off"
    );
    assert_eq!(preset.book_group, 0);
    assert!(!old_cfg.percent_scale);
}

#[test]
fn every_chart_type_round_trips_through_the_settings_file() {
    let dir = std::env::temp_dir().join(format!("chartui-cfg-chart-{}", std::process::id()));
    let file = dir.join("config.toml");
    for (mode, spelled) in [
        (ChartMode::Candles, "candles"),
        (ChartMode::HeikinAshi, "heikinashi"),
        (ChartMode::Line, "line"),
        (ChartMode::Renko, "renko"),
        (ChartMode::LineBreak, "linebreak"),
        (ChartMode::Kagi, "kagi"),
    ] {
        let mut app = App::new();
        app.set_chart_mode(mode);
        let cfg = Config::from_app(&app);
        assert_eq!(cfg.chart_mode, mode);
        cfg.save_to(&file).expect("save");
        let text = fs::read_to_string(&file).expect("read");
        assert!(
            text.contains(&format!("chart_mode = \"{spelled}\"")),
            "{spelled}: {text}"
        );
        let loaded = Config::load_from(&file).expect("load");
        let mut restored = App::new();
        loaded.apply_to(&mut restored);
        assert_eq!(restored.view.chart_mode, mode);
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn backtest_settings_load_and_impossible_costs_are_bounded() {
    // A file without the section has the usual costs
    assert_eq!(
        Config::parse("").unwrap().backtest,
        BacktestSettings::default()
    );
    let cfg =
        Config::parse("[backtest]\nfee_pct = 0.1\nslippage_pct = 9.0\ndirection = \"short\"\n")
            .unwrap();
    assert_eq!(cfg.backtest.direction, Direction::Short);
    let mut app = App::new();
    cfg.apply_to(&mut app);
    assert_eq!(
        (app.backtest.fee_pct, app.backtest.slippage_pct),
        (0.1, 5.0)
    );
    assert_eq!(app.backtest.direction, Direction::Short);

    // The usual costs are not written into the file; other ones are
    let plain = toml::to_string_pretty(&Config::from_app(&App::new())).unwrap();
    assert!(!plain.contains("[backtest]"), "{plain}");
    let mut app = App::new();
    app.backtest.next_slippage();
    let changed = toml::to_string_pretty(&Config::from_app(&app)).unwrap();
    assert!(
        changed.contains("[backtest]") && changed.contains("slippage_pct = 0.01"),
        "{changed}"
    );
}

#[test]
fn sessions_of_the_settings_are_saved_and_bad_ones_are_left_out() {
    let cfg = Config::parse(
        r#"
[[sessions]]
name = "FRA"
start = "09:00"
end = "17:30"

[[sessions]]
name = "NY2"
start = "08:00"
end = "09:00"
zone = "newyork"

[[sessions]]
name = "too long or not capital"
start = "09:00"
end = "17:00"
"#,
    )
    .unwrap();
    assert_eq!(cfg.sessions.len(), 3);
    let mut app = App::new();
    cfg.apply_to(&mut app);
    let zones: Vec<_> = app
        .sessions
        .iter()
        .map(|s| (s.name.as_str(), s.zone))
        .collect();
    assert_eq!(zones, [("FRA", Zone::Local), ("NY2", Zone::NewYork)]);
    // Saved again without the session that could not be read
    let saved = Config::from_app(&app);
    assert_eq!(saved.sessions.len(), 2);
    assert_eq!(saved.sessions[0].start, "09:00");
    assert_eq!(saved.sessions[1].zone, Zone::NewYork);
}

#[test]
fn a_user_file_is_copied_once_from_the_folder_of_the_former_name() {
    let home = std::env::temp_dir().join(format!("chartui-cfg-home-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    let new_dir = home.join(".config").join("chartui");
    let old_dir = home.join(".config").join("tui-btc");

    // A fresh home: the file has its place, and nothing is created before it is written
    let fresh = user_file(&home, "config.toml");
    assert_eq!(fresh, new_dir.join("config.toml"));
    assert!(!fresh.exists() && !new_dir.exists());

    // A file written under the former name of the project is copied there; the old one stays
    fs::create_dir_all(&old_dir).unwrap();
    fs::write(old_dir.join("config.toml"), "lang = \"tr\"\n").unwrap();
    assert_eq!(user_file(&home, "config.toml"), fresh);
    assert_eq!(fs::read_to_string(&fresh).unwrap(), "lang = \"tr\"\n");
    assert!(old_dir.join("config.toml").exists());
    assert!(
        !new_dir.join("config.copying").exists(),
        "no temporary file is left"
    );

    // From then on the new file is the one that counts
    fs::write(old_dir.join("config.toml"), "lang = \"en\"\n").unwrap();
    assert_eq!(
        fs::read_to_string(user_file(&home, "config.toml")).unwrap(),
        "lang = \"tr\"\n"
    );

    // A file the old folder does not have is only given its place
    let paper = user_file(&home, "paper.toml");
    assert_eq!(paper, new_dir.join("paper.toml"));
    assert!(!paper.exists());

    // A new file is used even when the old folder has one
    fs::write(&paper, "balance = 1.0\n").unwrap();
    fs::write(old_dir.join("paper.toml"), "balance = 2.0\n").unwrap();
    assert_eq!(
        fs::read_to_string(user_file(&home, "paper.toml")).unwrap(),
        "balance = 1.0\n"
    );

    // When the copy cannot be made (the new folder cannot be created), the old file is used
    fs::remove_dir_all(&new_dir).unwrap();
    fs::write(&new_dir, "not a folder").unwrap();
    assert_eq!(user_file(&home, "config.toml"), old_dir.join("config.toml"));

    fs::remove_dir_all(&home).unwrap();
}

#[test]
fn a_variable_of_the_former_name_stands_in_for_its_new_one() {
    assert_eq!(former_env("CHARTUI_API_KEY"), Some("TUI_BTC_API_KEY"));
    assert_eq!(former_env("CHARTUI_NO_CONFIG"), Some("TUI_BTC_NO_CONFIG"));
    assert_eq!(
        former_env("CHARTUI_TELEGRAM_CHAT"),
        Some("TUI_BTC_TELEGRAM_CHAT")
    );
    // A variable that is not the project's own has no former name
    assert_eq!(former_env("BINANCE_SPOT_BASE"), None);
    assert_eq!(former_env("HOME"), None);
    assert_eq!(former_env("TUI_BTC_API_KEY"), None);
}
