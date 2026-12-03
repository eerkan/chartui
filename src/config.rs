//! Kalıcı yapılandırma dosyası (`~/.config/tui-btc/config.toml`).

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::app::{
    Alert, App, ChartMode, HLine, IndicatorConfig, LayoutMode, Position, SubPane, SymbolInfo,
    TIMEFRAMES, TrendLine, WorkspacePreset, default_symbols, tf_by_label,
};
use crate::theme::ThemeId;

/// `config.toml` dosyasının tamamı; eksik alanlar varsayılan değerleriyle okunur.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// İzlenen semboller
    pub symbols: Vec<SymbolInfo>,
    /// Açılışta seçili sembol
    pub active_symbol: String,
    /// Periyot etiketi (`"1h"`)
    pub timeframe: String,
    /// Tema
    pub theme: ThemeId,
    /// Yerleşim
    pub layout: LayoutMode,
    /// Çizim modu
    pub chart_mode: ChartMode,
    /// Logaritmik fiyat ekseni
    pub log_scale: bool,
    /// Hacim paneli açık
    pub show_volume: bool,
    /// Hareketli ortalamalar açık
    pub show_ma: bool,
    /// EMA'lar açık
    pub show_ema: bool,
    /// Bollinger bantları açık
    pub show_bb: bool,
    /// VWAP açık
    pub show_vwap: bool,
    /// Hacim profili açık
    pub show_vpvr: bool,
    /// Fibonacci açık
    pub show_fib: bool,
    /// Supertrend açık
    pub show_supertrend: bool,
    /// Uyumsuzluk işaretleri açık
    pub show_div: bool,
    /// Ichimoku açık
    pub show_ichimoku: bool,
    /// Piyasa yapısı açık
    pub show_structure: bool,
    /// Oturum çizgileri açık
    pub show_sessions: bool,
    /// Likidasyon kümeleri açık
    pub show_liq: bool,
    /// Emir defteri gruplama düzeyi
    pub book_group: u8,
    /// Yardımcı panel
    pub sub_pane: SubPane,
    /// Yan panel: `Some` kullanıcı seçimi, `None` otomatik
    pub panel: Option<bool>,
    /// Gösterge parametreleri
    pub indicators: IndicatorConfig,
    /// Kullanıcının kaydettiği özel masalar (en çok dört; `slot` 1..=4 → F1..F4).
    /// TOML `None` değerli dizi elemanını serileştiremediği için tablo listesi olarak tutulur.
    pub custom_workspaces: Vec<WorkspacePreset>,
    /// Yatay çizgiler
    pub hlines: Vec<HLine>,
    /// Trend çizgileri
    pub trendlines: Vec<TrendLine>,
    /// Alarmlar
    pub alerts: Vec<Alert>,
    /// Takip pozisyonları
    pub positions: Vec<Position>,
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
        }
    }
}

impl Config {
    /// Ayar dosyasının yolu: `TUI_BTC_CONFIG` ayarlıysa o, yoksa `~/.config/tui-btc/config.toml`;
    /// `HOME` yoksa `None`.
    pub fn default_path() -> Option<PathBuf> {
        if let Ok(p) = std::env::var("TUI_BTC_CONFIG")
            && !p.trim().is_empty()
        {
            return Some(PathBuf::from(p));
        }
        let home = std::env::var_os("HOME")?;
        Some(
            PathBuf::from(home)
                .join(".config")
                .join("tui-btc")
                .join("config.toml"),
        )
    }

    /// `TUI_BTC_NO_CONFIG=1` ile kalıcı ayarlar kapatılmış mı.
    pub fn disabled_by_env() -> bool {
        matches!(
            std::env::var("TUI_BTC_NO_CONFIG").ok().as_deref(),
            Some("1" | "true" | "yes")
        )
    }

    /// Dosyayı okur ve ayrıştırır; başarısız olursa `None`. Gösterge parametreleri güvenli aralığa çekilir.
    pub fn load_from(path: &Path) -> Option<Self> {
        let text = fs::read_to_string(path).ok()?;
        let mut cfg: Self = toml::from_str(&text).ok()?;
        if cfg.symbols.is_empty() {
            cfg.symbols = default_symbols();
        }
        cfg.indicators = cfg.indicators.sanitized();
        Some(cfg)
    }

    /// Yapılandırmayı TOML olarak dosyaya yazar.
    ///
    /// # Errors
    ///
    /// Üst dizin oluşturulamazsa ya da dosya yazılamazsa. İçerik önce geçici bir dosyaya yazılır, sonra ad değiştirilir.
    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let body = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        let tmp = path.with_extension("toml.tmp");
        fs::write(&tmp, body)?;
        fs::rename(&tmp, path)?;
        Ok(())
    }

    /// Uygulama durumundan kaydedilecek yapılandırmayı üretir.
    pub fn from_app(app: &App) -> Self {
        Self {
            symbols: app.symbols.clone(),
            active_symbol: app.info().pair.clone(),
            timeframe: TIMEFRAMES[app.timeframe].label.to_string(),
            theme: app.view.theme,
            layout: app.view.layout,
            chart_mode: app.view.chart_mode,
            log_scale: app.view.log_scale,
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
        }
    }

    /// Kayıtlı ayarları uygulama durumuna yazar; geçersiz sembol ve periyot yok sayılır.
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
        app.config_dirty = false;
    }
}
