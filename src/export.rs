//! Veri ve grafik dışa aktarma: CSV (OHLCV + taker buy + CVD) ve bağımsız HTML ekran görüntüsü.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use chrono::{Local, TimeZone};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::layout::Position;
use ratatui::style::{Color, Modifier};

use crate::app::App;
use crate::indicators::cvd;
use crate::paper::JournalEntry;
use crate::theme::Theme;
use crate::ui;

const CW: u16 = 9;
const CH: u16 = 18;
const FONT: u16 = 15;

/// Dışa aktarma dizini: `TUI_BTC_EXPORT_DIR` > `~/Downloads` > sistem geçici dizini.
fn export_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("TUI_BTC_EXPORT_DIR").filter(|d| !d.is_empty()) {
        return PathBuf::from(dir);
    }
    if let Some(home) = std::env::var_os("HOME") {
        let dl = PathBuf::from(home).join("Downloads");
        if dl.is_dir() {
            return dl;
        }
    }
    std::env::temp_dir()
}

fn default_filename(app: &App, ext: &str) -> PathBuf {
    let stamp = Local::now().format("%Y%m%d-%H%M%S");
    let name = format!(
        "tui-btc-{}-{}-{stamp}.{ext}",
        app.info().pair,
        app.tf().label
    );
    export_dir().join(name)
}

/// Seçili serinin mumlarını (OHLCV, taker buy, delta, CVD) CSV olarak dışa aktarma dizinine
/// yazar ve dosyanın yolunu döndürür.
///
/// # Errors
///
/// Seride mum yoksa ya da dosya yazılamazsa hata döner.
pub fn export_csv(app: &App) -> Result<PathBuf> {
    let path = default_filename(app, "csv");
    export_csv_to(app, &path)?;
    Ok(path)
}

/// [`export_csv`] ile aynı içeriği verilen `path`'e yazar.
///
/// # Errors
///
/// Seride mum yoksa ya da dosya yazılamazsa hata döner.
pub fn export_csv_to(app: &App, path: &Path) -> Result<()> {
    let candles = &app.cur().candles;
    if candles.is_empty() {
        return Err(anyhow!("dışa aktarılacak mum verisi yok"));
    }
    let cvd_pts = cvd(candles);
    let mut out = String::from(
        "open_time_ms,time_local,open,high,low,close,volume,buy_volume,quote_volume,delta,cvd\n",
    );
    for (c, cv) in candles.iter().zip(cvd_pts.iter()) {
        let ts = Local
            .timestamp_millis_opt(c.open_time)
            .single()
            .map(|d| d.format("%Y-%m-%d %H:%M:%S").to_string())
            .unwrap_or_default();
        let _ = writeln!(
            out,
            "{},{ts},{},{},{},{},{},{},{},{:.6},{:.6}",
            c.open_time,
            c.open,
            c.high,
            c.low,
            c.close,
            c.volume,
            c.buy_volume,
            c.quote_volume,
            cv.delta,
            cv.cum
        );
    }
    fs::write(path, out).with_context(|| format!("yazılamadı: {}", path.display()))
}

/// Mevcut ekranı bağımsız HTML görüntüsü olarak dışa aktarma dizinine kaydeder ve dosyanın
/// yolunu döndürür.
///
/// # Errors
///
/// Ekran çizilemezse ya da dosya yazılamazsa hata döner.
pub fn export_html(app: &App, theme: &Theme, size: (u16, u16)) -> Result<PathBuf> {
    let path = default_filename(app, "html");
    export_html_to(app, theme, size, &path)?;
    Ok(path)
}

/// [`export_html`] ile aynı içeriği verilen `path`'e yazar.
///
/// # Errors
///
/// Ekran çizilemezse ya da dosya yazılamazsa hata döner.
pub fn export_html_to(app: &App, theme: &Theme, size: (u16, u16), path: &Path) -> Result<()> {
    let w = size.0.max(80);
    let h = size.1.max(24);
    let mut terminal = Terminal::new(TestBackend::new(w, h)).context("test backend")?;
    terminal.draw(|frame| {
        let _ = ui::draw(frame, app, theme);
    })?;
    let html = buffer_to_html(terminal.backend().buffer(), theme);
    fs::write(path, html).with_context(|| format!("yazılamadı: {}", path.display()))
}

/// Paper Trading kapanmış işlem günlüğünü CSV olarak dışa aktarır.
///
/// # Errors
///
/// Günlükte kayıt yoksa ya da dosya yazılamazsa.
pub fn export_paper_journal_csv(journal: &[JournalEntry]) -> Result<PathBuf> {
    let stamp = Local::now().format("%Y%m%d-%H%M%S");
    let path = export_dir().join(format!("tui-btc-paper-journal-{stamp}.csv"));
    export_paper_journal_to(journal, &path)?;
    Ok(path)
}

///
/// # Errors
///
/// Günlükte kayıt yoksa ya da dosya yazılamazsa.
pub fn export_paper_journal_to(journal: &[JournalEntry], path: &Path) -> Result<()> {
    if journal.is_empty() {
        return Err(anyhow!("dışa aktarılacak paper işlem kaydı yok"));
    }
    let mut out = String::from(
        "closed_at_ms,time_local,symbol,side,entry,exit,qty,leverage,pnl_usdt,roe_pct,reason\n",
    );
    for j in journal {
        let ts = Local
            .timestamp_millis_opt(j.closed_at)
            .single()
            .map(|d| d.format("%Y-%m-%d %H:%M:%S").to_string())
            .unwrap_or_default();
        let _ = writeln!(
            out,
            "{},{ts},{},{},{},{},{},{},{:.4},{:.2},{}",
            j.closed_at,
            j.symbol,
            j.side.label(),
            j.entry,
            j.exit,
            j.qty,
            j.leverage,
            j.pnl,
            j.roe_pct,
            j.reason
        );
    }
    fs::write(path, out).with_context(|| format!("yazılamadı: {}", path.display()))
}

fn hex(c: Color) -> Option<String> {
    let (r, g, b) = match c {
        Color::Reset => return None,
        Color::Black => (0, 0, 0),
        Color::Red => (255, 85, 85),
        Color::Green => (80, 250, 123),
        Color::Yellow => (241, 250, 140),
        Color::Blue => (189, 147, 249),
        Color::Magenta => (255, 121, 198),
        Color::Cyan => (85, 219, 191),
        Color::Gray => (180, 180, 180),
        Color::DarkGray => (90, 90, 90),
        Color::LightRed => (255, 135, 135),
        Color::LightGreen => (135, 240, 135),
        Color::LightBlue => (159, 206, 255),
        Color::LightYellow => (255, 241, 165),
        Color::LightMagenta => (255, 166, 255),
        Color::LightCyan => (197, 246, 246),
        Color::White => (255, 255, 255),
        Color::Rgb(r, g, b) => (r, g, b),
        Color::Indexed(i) => {
            let lv = |k: u16| [0, 95, 135, 175, 215, 255][k as usize];
            let i = u16::from(i);
            let (r, g, b) = match i {
                232..=255 => {
                    let v = (8 + 10 * (i - 232)) as u8;
                    (v, v, v)
                }
                16..=231 => {
                    let k = i - 16;
                    (lv(k / 36), lv(k / 6 % 6), lv(k % 6))
                }
                _ => (0, 0, 0),
            };
            return Some(format!("#{r:02x}{g:02x}{b:02x}"));
        }
    };
    Some(format!("#{r:02x}{g:02x}{b:02x}"))
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Full,
    TopHalf,
    BottomHalf,
    Lower(usize),
    LeftHalf,
    RightHalf,
    Line,
    Dash,
    Dots,
    TopStub,
    BottomStub,
}

fn shape(sym: &str) -> Option<Shape> {
    Some(match sym {
        "█" => Shape::Full,
        "▀" => Shape::TopHalf,
        "▄" => Shape::BottomHalf,
        "▁" => Shape::Lower(1),
        "▂" => Shape::Lower(2),
        "▃" => Shape::Lower(3),
        "▅" => Shape::Lower(5),
        "▆" => Shape::Lower(6),
        "▇" => Shape::Lower(7),
        "▌" => Shape::LeftHalf,
        "▐" => Shape::RightHalf,
        "─" | "│" | "┼" => Shape::Line,
        "┄" | "┈" | "┊" | "┆" => Shape::Dash,
        "╌" => Shape::Dots,
        "╷" => Shape::TopStub,
        "╵" => Shape::BottomStub,
        _ => return None,
    })
}

fn css(canvas: &str) -> String {
    let (w, h, mid) = (CW / 2, CH / 2, CH / 2 - 1);
    format!(
        "html,body{{margin:0;background:{canvas}}}\
.c{{position:absolute;width:{CW}px;height:{CH}px;text-align:center;font:{FONT}px/{CH}px Menlo,Monaco,monospace}}\
.i{{position:absolute}}\
.f{{inset:0}}.tt{{left:0;right:0;top:0;height:{h}px}}.bb{{left:0;right:0;bottom:0;height:{h}px}}\
.ll{{left:0;top:0;bottom:0;width:{w}px}}.rr{{right:0;top:0;bottom:0;width:{w}px}}\
.hh{{left:0;right:0;top:{mid}px;height:1px}}.vv{{top:0;bottom:0;left:{w}px;width:1px}}\
.hhd{{left:0;right:0;top:{mid}px;height:0;border-top:1px dashed}}\
.vvd{{top:0;bottom:0;left:{w}px;width:0;border-left:1px dashed}}\
.hho{{left:0;right:0;top:{mid}px;height:0;border-top:1px dotted}}\
.vt{{top:0;height:{h}px;left:{w}px;width:1px}}.vb{{bottom:0;height:{h}px;left:{w}px;width:1px}}"
    )
}

/// Çizilmiş ekran tamponunu, tema renkleriyle biçimlendirilmiş bağımsız bir HTML belgesine çevirir.
#[must_use]
pub fn buffer_to_html(buf: &Buffer, theme: &Theme) -> String {
    let area = buf.area;
    let mut out = format!(
        "<!doctype html><meta charset=\"utf-8\">\
<!-- tui-btc snapshot: {}x{} hücre, {CW}x{CH} px -->\
<style>{}</style><div id=\"t\" style=\"position:relative;overflow:hidden;width:{}px;height:{}px\">",
        area.width,
        area.height,
        css(theme.canvas_hex),
        area.width * CW,
        area.height * CH
    );

    for y in 0..area.height {
        for x in 0..area.width {
            let Some(cell) = buf.cell(Position::new(x, y)) else {
                continue;
            };
            let sym = cell.symbol();
            let (fg, bg) = (hex(cell.fg), hex(cell.bg));
            if sym.is_empty() || (sym == " " && bg.is_none()) {
                continue;
            }
            let (left, top) = (x * CW, y * CH);
            let bg_css = bg.map(|b| format!("background:{b};")).unwrap_or_default();
            let color = fg.unwrap_or_else(|| hex(theme.fg).unwrap_or_default());

            let inner = match shape(sym) {
                None => {
                    let weight = if cell.modifier.contains(Modifier::BOLD) {
                        "font-weight:700;"
                    } else {
                        ""
                    };
                    format!(
                        "<div class=\"c\" style=\"left:{left}px;top:{top}px;{bg_css}{weight}color:{color}\">{}</div>",
                        escape(sym)
                    )
                }
                Some(sh) => {
                    let class = match sh {
                        Shape::Full => "f",
                        Shape::TopHalf => "tt",
                        Shape::BottomHalf => "bb",
                        Shape::LeftHalf => "ll",
                        Shape::RightHalf => "rr",
                        Shape::Line if sym == "│" || sym == "┼" => "vv",
                        Shape::Line => "hh",
                        Shape::Dash if sym == "┊" || sym == "┆" => "vvd",
                        Shape::Dash => "hhd",
                        Shape::Dots => "hho",
                        Shape::TopStub => "vt",
                        Shape::BottomStub => "vb",
                        Shape::Lower(_) => "",
                    };
                    let mut parts = Vec::new();
                    if let Shape::Lower(eighths) = sh {
                        let px = (CH as f64 * eighths as f64 / 8.0).round() as u16;
                        parts.push(format!("<div class=\"i\" style=\"left:0;right:0;bottom:0;height:{px}px;background:{color}\"></div>"));
                    } else {
                        parts.push(format!("<div class=\"i {class}\" style=\"background:{color};border-color:{color}\"></div>"));
                    }
                    if sym == "┼" {
                        parts.push(format!(
                            "<div class=\"i hh\" style=\"background:{color}\"></div>"
                        ));
                    }
                    format!(
                        "<div class=\"c\" style=\"left:{left}px;top:{top}px;{bg_css}\">{}</div>",
                        parts.join("")
                    )
                }
            };
            out.push_str(&inner);
        }
    }
    out.push_str("</div>");
    out
}
