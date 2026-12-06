//! Persistent configuration file (`~/.config/tui-btc/config.toml`).

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::app::{
    Alert, Anchors, App, ChartMode, HLine, IndicatorConfig, LayoutMode, Position, SubPane,
    SymbolInfo, TIMEFRAMES, TrendLine, UnitSizes, WorkspacePreset, default_symbols, tf_by_label,
};
use crate::i18n::Lang;
use crate::sessions::{SessionSetting, settings_of};
use crate::strategy::BacktestSettings;
use crate::theme::ThemeId;

/// The whole `config.toml` file; missing fields are read with their default values.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Watched symbols
    pub symbols: Vec<SymbolInfo>,
    /// Symbol selected at startup
    pub active_symbol: String,
    /// Timeframe label (`"1h"`)
    pub timeframe: String,
    /// Theme
    pub theme: ThemeId,
    /// Layout
    pub layout: LayoutMode,
    /// Chart mode
    pub chart_mode: ChartMode,
    /// Logarithmic price axis
    pub log_scale: bool,
    /// The price axis shows percentages
    pub percent_scale: bool,
    /// Interface language
    pub lang: Lang,
    /// Volume pane is on
    pub show_volume: bool,
    /// Moving averages are on
    pub show_ma: bool,
    /// EMAs are on
    pub show_ema: bool,
    /// Bollinger bands are on
    pub show_bb: bool,
    /// VWAP is on
    pub show_vwap: bool,
    /// Volume profile is on
    pub show_vpvr: bool,
    /// Fibonacci is on
    pub show_fib: bool,
    /// Supertrend is on
    pub show_supertrend: bool,
    /// Divergence marks are on
    pub show_div: bool,
    /// Ichimoku is on
    pub show_ichimoku: bool,
    /// Market structure is on
    pub show_structure: bool,
    /// Session lines are on
    pub show_sessions: bool,
    /// Liquidation clusters are on
    pub show_liq: bool,
    /// Order book grouping level
    pub book_group: u8,
    /// Sub-pane
    pub sub_pane: SubPane,
    /// Side panel: `Some` user choice, `None` automatic
    pub panel: Option<bool>,
    /// Indicator parameters
    pub indicators: IndicatorConfig,
    /// Custom workspaces saved by the user (at most four; `slot` 1..=4 → F1..F4).
    /// Kept as a list of tables because TOML cannot serialize an array element valued `None`.
    pub custom_workspaces: Vec<WorkspacePreset>,
    /// Horizontal lines
    pub hlines: Vec<HLine>,
    /// Trend lines
    pub trendlines: Vec<TrendLine>,
    /// Alerts
    pub alerts: Vec<Alert>,
    /// Tracked positions
    pub positions: Vec<Position>,
    /// Unit sizes of the price-based charts chosen by the user
    #[serde(skip_serializing_if = "UnitSizes::is_empty")]
    pub unit_sizes: UnitSizes,
    /// Where the units of each series start, per pair and timeframe
    #[serde(skip_serializing_if = "Anchors::is_empty")]
    pub anchors: Anchors,
    /// Costs and sides of the backtests
    #[serde(skip_serializing_if = "is_default")]
    pub backtest: BacktestSettings,
    /// Sessions of the settings
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sessions: Vec<SessionSetting>,
}

/// Whether the backtest settings are the ones the app starts with.
fn is_default(settings: &BacktestSettings) -> bool {
    *settings == BacktestSettings::default()
}

impl Default for Config {
    fn default() -> Self {
        Self {
            symbols: default_symbols(),
            active_symbol: "BTCUSDT".to_string(),
            timeframe: "1m".to_string(),
            theme: ThemeId::Binance,
            layout: LayoutMode::Single,
            chart_mode: ChartMode::Candles,
            log_scale: false,
            percent_scale: false,
            lang: Lang::default(),
            show_volume: true,
            show_ma: true,
            show_ema: false,
            show_bb: false,
            show_vwap: false,
            show_vpvr: false,
            show_fib: false,
            show_supertrend: false,
            show_div: false,
            show_ichimoku: false,
            show_structure: false,
            show_sessions: false,
            show_liq: false,
            book_group: 0,
            sub_pane: SubPane::None,
            panel: None,
            indicators: IndicatorConfig::default(),
            custom_workspaces: Vec::new(),
            hlines: Vec::new(),
            trendlines: Vec::new(),
            alerts: Vec::new(),
            positions: Vec::new(),
            unit_sizes: UnitSizes::default(),
            anchors: Anchors::default(),
            backtest: BacktestSettings::default(),
            sessions: Vec::new(),
        }
    }
}

impl Config {
    /// Path of the settings file: `TUI_BTC_CONFIG` if set, otherwise `~/.config/tui-btc/config.toml`;
    /// `None` if `HOME` is unset.
    pub fn default_path() -> Option<PathBuf> {
        crate::persist::user_path("TUI_BTC_CONFIG", "config.toml")
    }

    /// Whether persistent settings are disabled with `TUI_BTC_NO_CONFIG=1`.
    pub fn disabled_by_env() -> bool {
        crate::persist::env_flag("TUI_BTC_NO_CONFIG")
    }

    /// Parses TOML text; `None` on failure. An empty symbol list falls back to the default and
    /// indicator parameters are clamped to safe ranges.
    pub fn parse(text: &str) -> Option<Self> {
        let mut cfg: Self = toml::from_str(text).ok()?;
        if cfg.symbols.is_empty() {
            cfg.symbols = default_symbols();
        }
        cfg.indicators = cfg.indicators.sanitized();
        Some(cfg)
    }

    /// Reads and parses the file; `None` if it cannot be read or is corrupt. For safe loading
    /// that keeps a corrupt file from being overwritten by the next save, see [`Config::load`].
    pub fn load_from(path: &Path) -> Option<Self> {
        Self::parse(&fs::read_to_string(path).ok()?)
    }

    /// Loads the file safely: returns the default settings if the file is missing or empty; the
    /// corrupt file is backed up and a warning to show the user is prepared.
    pub fn load(path: &Path) -> crate::persist::Loaded<Self> {
        crate::persist::load_or_default(path, Self::parse)
    }

    /// Writes the configuration to the file as TOML.
    ///
    /// # Errors
    ///
    /// If the parent directory cannot be created or the file cannot be written. The content is
    /// first written to a temporary file, which is then renamed.
    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        let body = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        crate::persist::write_atomically(path, &body)
    }

    /// Builds the configuration to save from the application state.
    pub fn from_app(app: &App) -> Self {
        Self {
            symbols: app.symbols.clone(),
            active_symbol: app.info().pair.clone(),
            timeframe: TIMEFRAMES[app.timeframe].label.to_string(),
            theme: app.view.theme,
            layout: app.view.layout,
            chart_mode: app.view.chart_mode,
            log_scale: app.view.log_scale,
            percent_scale: app.view.percent_scale,
            lang: crate::i18n::lang(),
            show_volume: app.view.show_volume,
            show_ma: app.view.show_ma,
            show_ema: app.view.show_ema,
            show_bb: app.view.show_bb,
            show_vwap: app.view.show_vwap,
            show_vpvr: app.view.show_vpvr,
            show_fib: app.view.show_fib,
            show_supertrend: app.view.show_supertrend,
            show_div: app.view.show_div,
            show_ichimoku: app.view.show_ichimoku,
            show_structure: app.view.show_structure,
            show_sessions: app.view.show_sessions,
            show_liq: app.view.show_liq,
            book_group: app.view.book_group,
            sub_pane: app.view.sub_pane,
            panel: app.view.panel,
            indicators: app.indicators,
            custom_workspaces: app.custom_workspaces.iter().flatten().cloned().collect(),
            hlines: app.hlines.clone(),
            trendlines: app.trendlines.clone(),
            alerts: app.alerts.clone(),
            positions: app.positions.clone(),
            unit_sizes: app.unit_sizes.clone(),
            anchors: app.anchors.clone(),
            backtest: app.backtest,
            sessions: settings_of(&app.sessions),
        }
    }

    /// Writes the saved settings into the application state; invalid symbols and timeframes are
    /// ignored.
    pub fn apply_to(&self, app: &mut App) {
        if !self.symbols.is_empty() {
            let mut next = App::with_symbols(self.symbols.clone());
            next.catalog.clone_from(&app.catalog);
            *app = next;
        }
        if let Some(i) = app.symbol_index(&self.active_symbol) {
            app.symbol = i;
        }
        if let Some(tf) = tf_by_label(&self.timeframe) {
            app.timeframe = tf;
        }
        app.indicators = self.indicators.sanitized();
        app.view.theme = self.theme;
        app.view.layout = self.layout;
        app.view.chart_mode = self.chart_mode;
        app.view.log_scale = self.log_scale;
        app.view.percent_scale = self.percent_scale;
        crate::i18n::set_lang(self.lang);
        app.view.show_volume = self.show_volume;
        app.view.show_ma = self.show_ma;
        app.view.show_ema = self.show_ema;
        app.view.show_bb = self.show_bb;
        app.view.show_vwap = self.show_vwap;
        app.view.show_vpvr = self.show_vpvr;
        app.view.show_fib = self.show_fib;
        app.view.show_supertrend = self.show_supertrend;
        app.view.show_div = self.show_div;
        app.view.show_ichimoku = self.show_ichimoku;
        app.view.show_structure = self.show_structure;
        app.view.show_sessions = self.show_sessions;
        app.view.show_liq = self.show_liq;
        app.view.book_group = self.book_group.min(4);
        app.view.sub_pane = self.sub_pane;
        app.view.panel = self.panel;
        let mut slots = [None, None, None, None];
        for preset in &self.custom_workspaces {
            if (1..=4).contains(&preset.slot) {
                slots[preset.slot as usize - 1] = Some(preset.clone());
            }
        }
        app.custom_workspaces = slots;
        app.hlines.clone_from(&self.hlines);
        app.trendlines.clone_from(&self.trendlines);
        app.alerts.clone_from(&self.alerts);
        app.positions.clone_from(&self.positions);
        app.unit_sizes.clone_from(&self.unit_sizes);
        app.anchors.clone_from(&self.anchors);
        app.backtest = self.backtest.sanitized();
        // A session the settings describe badly is left out
        app.sessions = self
            .sessions
            .iter()
            .filter_map(SessionSetting::session)
            .collect();
        app.config_dirty = false;
    }
}
