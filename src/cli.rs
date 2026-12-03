//! Komut satırı argümanları (`tui-btc SOLUSDT --tf 1d --theme tokyo --split mtf`).

use crate::app::{App, ChartMode, LayoutMode, SubPane, SymbolInfo, tf_by_label};
use crate::theme::ThemeId;

/// Komut satırından ayrıştırılmış seçenekler.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CliOpts {
    /// Konumsal argümanlar: izlenecek semboller (`"SOL"`, `"btcusdt"`)
    pub symbols: Vec<String>,
    /// Başlangıç periyodu (`--tf`)
    pub timeframe: Option<usize>,
    /// Tema (`--theme`)
    pub theme: Option<ThemeId>,
    /// Yerleşim (`--split`)
    pub layout: Option<LayoutMode>,
    /// Çizim modu (`--mode`)
    pub chart_mode: Option<ChartMode>,
    /// Yardımcı panel (`--sub`)
    pub sub_pane: Option<SubPane>,
    /// Logaritmik eksen (`--log`)
    pub log_scale: Option<bool>,
    /// Ayar dosyasını okuma/kaydetme (`--no-config`)
    pub no_config: bool,
    /// Yardımı göster ve çık (`-h`)
    pub show_help: bool,
    /// Sürümü göster ve çık (`-V`)
    pub show_version: bool,
}

/// `--help` ile gösterilen kullanım metni.
pub const HELP_TEXT: &str = "\
tui-btc — Terminalde canlı Binance USDT-M futures grafikleri

KULLANIM:
    tui-btc [SEMBOL...] [SEÇENEKLER]

ÖRNEKLER:
    tui-btc
    tui-btc SOLUSDT --tf 1d --sub cvd
    tui-btc ETH SOL BTC --split mtf --theme tokyo

SEÇENEKLER:
    --tf <1w|1d|4h|1h|30m|15m|5m|1m|1s>  Başlangıç periyodu
    --theme <ad>                         Tema: binance, catppuccin, tokyo, amber, mono, light
    --split <1|2|4|mtf>                  Düzen: 1, 2 (yan yana), 4 (2x2), mtf (4 periyot)
    --mode <mum|ha|cizgi>                Grafik tipi: mum, heikin-ashi, çizgi
    --sub <kapali|rsi|macd|cvd>          Alt gösterge bölmesi
    --log                                Logaritmik fiyat ekseni
    --no-config                          Ayar dosyasını okuma ve kaydetme
    -h, --help                           Bu yardımı göster
    -V, --version                        Sürüm bilgisini göster
";

/// Komut satırı argümanlarını ayrıştırır.
///
/// # Errors
///
/// Söz dizimi geçersizse ya da bir değer ayrıştırılamazsa; hata, kullanıcıya gösterilecek kısa bir açıklamadır.
pub fn parse_args<I, S>(iter: I) -> Result<CliOpts, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut opts = CliOpts::default();
    let mut it = iter.into_iter().map(|s| s.as_ref().to_string());
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "-h" | "--help" => opts.show_help = true,
            "-V" | "--version" => opts.show_version = true,
            "--no-config" => opts.no_config = true,
            "--log" => opts.log_scale = Some(true),
            "--tf" | "-t" => {
                let v = it
                    .next()
                    .ok_or_else(|| "--tf için periyot gerekli (1w..1s)".to_string())?;
                opts.timeframe =
                    Some(tf_by_label(&v).ok_or_else(|| format!("geçersiz periyot: {v}"))?);
            }
            "--theme" => {
                let v = it
                    .next()
                    .ok_or_else(|| "--theme için ad gerekli".to_string())?;
                opts.theme =
                    Some(ThemeId::parse(&v).ok_or_else(|| format!("bilinmeyen tema: {v}"))?);
            }
            "--split" => {
                let v = it
                    .next()
                    .ok_or_else(|| "--split için 1, 2, 4 ya da mtf gerekli".to_string())?;
                opts.layout =
                    Some(LayoutMode::parse(&v).ok_or_else(|| format!("geçersiz düzen: {v}"))?);
            }
            "--mode" => {
                let v = it
                    .next()
                    .ok_or_else(|| "--mode için mum, ha ya da cizgi gerekli".to_string())?;
                opts.chart_mode =
                    Some(ChartMode::parse(&v).ok_or_else(|| format!("geçersiz grafik modu: {v}"))?);
            }
            "--sub" => {
                let v = it
                    .next()
                    .ok_or_else(|| "--sub için kapali, rsi, macd ya da cvd gerekli".to_string())?;
                opts.sub_pane =
                    Some(SubPane::parse(&v).ok_or_else(|| format!("geçersiz alt bölme: {v}"))?);
            }
            other if other.starts_with('-') => {
                return Err(format!(
                    "bilinmeyen seçenek: {other}\nYardım için: tui-btc --help"
                ));
            }
            sym => opts.symbols.push(sym.to_string()),
        }
    }
    Ok(opts)
}

impl CliOpts {
    /// Seçenekleri uygulama durumuna yazar; semboller listeye eklenir ve ilki seçilir.
    pub fn apply_to(&self, app: &mut App) {
        if !self.symbols.is_empty() {
            let mut first = None;
            for raw in &self.symbols {
                if let Some(info) = SymbolInfo::from_input(raw) {
                    let idx = app.add_or_select_symbol(info);
                    if first.is_none() {
                        first = Some(idx);
                    }
                }
            }
            if let Some(i) = first {
                app.set_symbol(i);
            }
        }
        if let Some(tf) = self.timeframe {
            app.set_timeframe(tf);
        }
        if let Some(th) = self.theme {
            app.view.theme = th;
        }
        if let Some(l) = self.layout {
            app.view.layout = l;
        }
        if let Some(m) = self.chart_mode {
            app.view.chart_mode = m;
        }
        if let Some(sp) = self.sub_pane {
            app.view.sub_pane = sp;
        }
        if let Some(log) = self.log_scale {
            app.view.log_scale = log;
        }
    }
}
