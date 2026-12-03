//! Renk paletleri ve tema seçici.
//!
//! Altı hazır tema (Binance Koyu, Catppuccin, Tokyo Night, Amber, Monokrom, Açık); her birinin
//! truecolor ve 256 renk karşılığı vardır. Renk derinliği `TUI_BTC_COLOR` (`truecolor` / `256`)
//! ile zorlanabilir.

use std::str::FromStr;

use ratatui::style::{Color, Modifier, Style};
use serde::{Deserialize, Serialize};

use crate::app::NameError;

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::Rgb(r, g, b)
}

const fn ix(i: u8) -> Color {
    Color::Indexed(i)
}

/// Tema kimliği; yapılandırma dosyasında küçük harf adla saklanır.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeId {
    /// Binance Koyu (varsayılan)
    #[default]
    Binance,
    /// Catppuccin
    Catppuccin,
    /// Tokyo Night
    TokyoNight,
    /// Bloomberg Amber
    Amber,
    /// Monokrom
    Monochrome,
    /// Açık
    Light,
}

/// Temalar, dolaşım sırasıyla.
pub const ALL_THEMES: [ThemeId; 6] = [
    ThemeId::Binance,
    ThemeId::Catppuccin,
    ThemeId::TokyoNight,
    ThemeId::Amber,
    ThemeId::Monochrome,
    ThemeId::Light,
];

/// Olası adlardan değer çözer; eşdeğeri [`parse`](Self::parse).
impl FromStr for ThemeId {
    type Err = NameError;

    fn from_str(s: &str) -> Result<Self, NameError> {
        match s.trim().to_lowercase().as_str() {
            "binance" | "dark" | "koyu" => Ok(Self::Binance),
            "catppuccin" | "mocha" => Ok(Self::Catppuccin),
            "tokyo" | "tokyonight" | "tokyo-night" => Ok(Self::TokyoNight),
            "amber" | "bloomberg" | "retro" => Ok(Self::Amber),
            "mono" | "monochrome" | "monokrom" => Ok(Self::Monochrome),
            "light" | "acik" | "açık" => Ok(Self::Light),
            _ => Err(NameError),
        }
    }
}

impl ThemeId {
    /// Türkçe görünen ad.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Binance => "Binance Koyu",
            Self::Catppuccin => "Catppuccin",
            Self::TokyoNight => "Tokyo Night",
            Self::Amber => "Bloomberg Amber",
            Self::Monochrome => "Monokrom",
            Self::Light => "Açık",
        }
    }

    /// Yapılandırmadaki ve komut satırındaki kısa ad.
    pub fn slug(self) -> &'static str {
        match self {
            Self::Binance => "binance",
            Self::Catppuccin => "catppuccin",
            Self::TokyoNight => "tokyo",
            Self::Amber => "amber",
            Self::Monochrome => "mono",
            Self::Light => "light",
        }
    }

    /// Kısa ad ya da diğer adından tema çözer; tanınmazsa `None`.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        s.parse().ok()
    }

    /// Döngüdeki bir sonraki tema.
    #[must_use]
    pub fn next(self) -> Self {
        let i = ALL_THEMES.iter().position(|t| *t == self).unwrap_or(0);
        ALL_THEMES[(i + 1) % ALL_THEMES.len()]
    }
}

/// Tek bir temanın renk paleti.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    /// Hangi tema
    pub id: ThemeId,
    /// Truecolor palet mi
    pub truecolor: bool,
    /// Sayfa zemini (koyu temalarda terminalin kendi zemini: `Color::Reset`, açık temada açık renk)
    pub bg: Color,
    /// Ekran görüntüsü dışa aktarımı için varsayılan arka plan (hex)
    pub canvas_hex: &'static str,
    /// Ana metin
    pub fg: Color,
    /// İkincil metin (etiketler)
    pub dim: Color,
    /// Sönük metin (eksenler)
    pub muted: Color,
    /// Çok sönük metin
    pub faint: Color,
    /// Grafik ızgarası
    pub grid: Color,
    /// Bölücü çizgiler
    pub rule: Color,
    /// Yükseliş (mum, ok, metin)
    pub up: Color,
    /// Düşüş
    pub down: Color,
    /// Hacim ve derinlik çubukları (yumuşak ton)
    pub up_vol: Color,
    /// Düşüş hacim çubuğu
    pub down_vol: Color,
    /// Vurgu rengi (marka, seçim, duvar)
    pub accent: Color,
    /// MA / EMA çizgi renkleri
    pub ma: [Color; 3],
    /// Bollinger bandı çizgi rengi
    pub bb: Color,
    /// VWAP çizgi rengi
    pub vwap: Color,
    /// Ichimoku [Tenkan, Kijun] çizgi renkleri (bulut yumuşak yeşil/kırmızı tonlarla dolgulanır)
    pub ichi: [Color; 2],
    /// Oturum çizgi renkleri: [Asya, Londra, New York]
    pub sessions: [Color; 3],
    /// Çapraz imleç ve cetvel
    pub crosshair: Color,
    /// Alt kısayol çubuğunun zemini
    pub bar_bg: Color,
    /// Tuş rozetlerinin zemini
    pub key_bg: Color,
    /// Seçili sekmenin zemini
    pub sel_bg: Color,
    /// Nötr etiket zemini (çapraz imleç)
    pub tag_bg: Color,
    /// Parlak zemin üzerindeki metin
    pub tag_fg: Color,
}

impl Theme {
    /// Tema ve renk derinliğine göre paleti döndürür.
    #[must_use]
    pub fn for_id(id: ThemeId, truecolor: bool) -> Self {
        match (id, truecolor) {
            (ThemeId::Binance, true) => Self::binance_tc(),
            (ThemeId::Binance, false) => Self::binance_256(),
            (ThemeId::Catppuccin, true) => Self::catppuccin_tc(),
            (ThemeId::Catppuccin, false) => Self::catppuccin_256(),
            (ThemeId::TokyoNight, true) => Self::tokyo_tc(),
            (ThemeId::TokyoNight, false) => Self::tokyo_256(),
            (ThemeId::Amber, true) => Self::amber_tc(),
            (ThemeId::Amber, false) => Self::amber_256(),
            (ThemeId::Monochrome, true) => Self::mono_tc(),
            (ThemeId::Monochrome, false) => Self::mono_256(),
            (ThemeId::Light, true) => Self::light_tc(),
            (ThemeId::Light, false) => Self::light_256(),
        }
    }

    /// 256 renkli varsayılan (Binance) paleti.
    #[must_use]
    pub fn indexed() -> Self {
        Self::binance_256()
    }

    /// Truecolor varsayılan (Binance) paleti.
    pub fn truecolor() -> Self {
        Self::binance_tc()
    }

    /// Terminalin renk derinliğini algılar (`TUI_BTC_COLOR` önceliklidir).
    pub fn detect_truecolor() -> bool {
        match std::env::var("TUI_BTC_COLOR").ok().as_deref() {
            Some("truecolor" | "24bit" | "rgb") => true,
            Some("256" | "indexed") => false,
            _ => supports_truecolor(),
        }
    }

    /// Terminalin renk desteğine göre varsayılan (Binance) paleti seçer.
    #[must_use]
    pub fn detect() -> Self {
        Self::for_id(ThemeId::Binance, Self::detect_truecolor())
    }

    /// Verilen renkte normal metin stili.
    pub fn text(self, c: Color) -> Style {
        Style::new().fg(c)
    }

    /// Verilen renkte kalın metin stili.
    pub fn strong(self, c: Color) -> Style {
        Style::new().fg(c).add_modifier(Modifier::BOLD)
    }

    /// Parlak zeminli eksen etiketi stili
    #[must_use]
    pub fn tag(self, bg: Color) -> Style {
        Style::new()
            .fg(self.tag_fg)
            .bg(bg)
            .add_modifier(Modifier::BOLD)
    }

    // ---- Palet tanımları -------------------------------------------------------------

    fn binance_tc() -> Self {
        Self {
            id: ThemeId::Binance,
            truecolor: true,
            bg: Color::Reset,
            canvas_hex: "#0B0E11",
            fg: rgb(234, 236, 239),
            dim: rgb(183, 189, 198),
            muted: rgb(132, 142, 156),
            faint: rgb(71, 77, 87),
            grid: rgb(48, 54, 62),
            rule: rgb(71, 77, 87),
            up: rgb(14, 203, 129),
            down: rgb(246, 70, 93),
            up_vol: rgb(14, 112, 76),
            down_vol: rgb(122, 42, 56),
            accent: rgb(240, 185, 11),
            ma: [rgb(240, 185, 11), rgb(157, 108, 255), rgb(70, 168, 255)],
            bb: rgb(90, 175, 225),
            vwap: rgb(255, 152, 67),
            ichi: [rgb(34, 211, 238), rgb(255, 112, 193)],
            sessions: [rgb(177, 156, 255), rgb(94, 214, 170), rgb(222, 178, 80)],
            crosshair: rgb(200, 205, 213),
            bar_bg: rgb(30, 35, 41),
            key_bg: rgb(71, 77, 87),
            sel_bg: rgb(43, 49, 57),
            tag_bg: rgb(112, 122, 138),
            tag_fg: Color::Black,
        }
    }

    fn binance_256() -> Self {
        Self {
            id: ThemeId::Binance,
            truecolor: false,
            bg: Color::Reset,
            canvas_hex: "#0B0E11",
            fg: ix(255),
            dim: ix(249),
            muted: ix(244),
            faint: ix(238),
            grid: ix(237),
            rule: ix(239),
            up: ix(41),
            down: ix(203),
            up_vol: ix(22),
            down_vol: ix(52),
            accent: ix(214),
            ma: [ix(214), ix(141), ix(75)],
            bb: ix(110),
            vwap: ix(208),
            ichi: [ix(51), ix(206)],
            sessions: [ix(141), ix(79), ix(222)],
            crosshair: ix(250),
            bar_bg: ix(235),
            key_bg: ix(238),
            sel_bg: ix(236),
            tag_bg: ix(240),
            tag_fg: Color::Black,
        }
    }

    fn catppuccin_tc() -> Self {
        Self {
            id: ThemeId::Catppuccin,
            truecolor: true,
            bg: Color::Reset,
            canvas_hex: "#1E1E2E",
            fg: rgb(205, 214, 244),
            dim: rgb(166, 173, 200),
            muted: rgb(127, 132, 156),
            faint: rgb(88, 91, 112),
            grid: rgb(56, 59, 80),
            rule: rgb(88, 91, 112),
            up: rgb(166, 227, 161),
            down: rgb(243, 139, 168),
            up_vol: rgb(52, 92, 68),
            down_vol: rgb(105, 50, 68),
            accent: rgb(249, 226, 175),
            ma: [rgb(249, 226, 175), rgb(203, 166, 247), rgb(137, 180, 250)],
            bb: rgb(148, 226, 213),
            vwap: rgb(250, 179, 135),
            ichi: [rgb(116, 199, 236), rgb(245, 194, 231)],
            sessions: [rgb(177, 156, 255), rgb(94, 214, 170), rgb(222, 178, 80)],
            crosshair: rgb(186, 194, 222),
            bar_bg: rgb(49, 50, 68),
            key_bg: rgb(88, 91, 112),
            sel_bg: rgb(69, 71, 90),
            tag_bg: rgb(147, 153, 178),
            tag_fg: Color::Black,
        }
    }

    fn catppuccin_256() -> Self {
        Self {
            id: ThemeId::Catppuccin,
            truecolor: false,
            bg: Color::Reset,
            canvas_hex: "#1E1E2E",
            fg: ix(189),
            dim: ix(146),
            muted: ix(103),
            faint: ix(60),
            grid: ix(237),
            rule: ix(60),
            up: ix(151),
            down: ix(211),
            up_vol: ix(23),
            down_vol: ix(53),
            accent: ix(223),
            ma: [ix(223), ix(183), ix(111)],
            bb: ix(116),
            vwap: ix(216),
            ichi: [ix(44), ix(218)],
            sessions: [ix(141), ix(79), ix(222)],
            crosshair: ix(189),
            bar_bg: ix(236),
            key_bg: ix(60),
            sel_bg: ix(238),
            tag_bg: ix(146),
            tag_fg: Color::Black,
        }
    }

    fn tokyo_tc() -> Self {
        Self {
            id: ThemeId::TokyoNight,
            truecolor: true,
            bg: Color::Reset,
            canvas_hex: "#1A1B26",
            fg: rgb(192, 202, 245),
            dim: rgb(169, 177, 214),
            muted: rgb(120, 124, 153),
            faint: rgb(65, 72, 104),
            grid: rgb(46, 51, 74),
            rule: rgb(65, 72, 104),
            up: rgb(115, 218, 202),
            down: rgb(247, 118, 142),
            up_vol: rgb(35, 92, 88),
            down_vol: rgb(110, 44, 60),
            accent: rgb(122, 162, 247),
            ma: [rgb(224, 175, 104), rgb(187, 154, 247), rgb(125, 207, 255)],
            bb: rgb(125, 207, 255),
            vwap: rgb(255, 158, 100),
            ichi: [rgb(192, 202, 245), rgb(255, 122, 200)],
            sessions: [rgb(177, 156, 255), rgb(94, 214, 170), rgb(222, 178, 80)],
            crosshair: rgb(192, 202, 245),
            bar_bg: rgb(36, 40, 59),
            key_bg: rgb(65, 72, 104),
            sel_bg: rgb(47, 53, 79),
            tag_bg: rgb(122, 162, 247),
            tag_fg: Color::Black,
        }
    }

    fn tokyo_256() -> Self {
        Self {
            id: ThemeId::TokyoNight,
            truecolor: false,
            bg: Color::Reset,
            canvas_hex: "#1A1B26",
            fg: ix(189),
            dim: ix(146),
            muted: ix(103),
            faint: ix(60),
            grid: ix(236),
            rule: ix(60),
            up: ix(116),
            down: ix(210),
            up_vol: ix(23),
            down_vol: ix(52),
            accent: ix(111),
            ma: [ix(179), ix(141), ix(117)],
            bb: ix(117),
            vwap: ix(209),
            ichi: [ix(250), ix(206)],
            sessions: [ix(141), ix(79), ix(222)],
            crosshair: ix(189),
            bar_bg: ix(235),
            key_bg: ix(60),
            sel_bg: ix(237),
            tag_bg: ix(111),
            tag_fg: Color::Black,
        }
    }

    fn amber_tc() -> Self {
        Self {
            id: ThemeId::Amber,
            truecolor: true,
            bg: Color::Reset,
            canvas_hex: "#0D0904",
            fg: rgb(255, 210, 128),
            dim: rgb(214, 160, 74),
            muted: rgb(156, 112, 46),
            faint: rgb(92, 64, 24),
            grid: rgb(62, 43, 18),
            rule: rgb(110, 76, 30),
            up: rgb(138, 226, 92),
            down: rgb(255, 92, 66),
            up_vol: rgb(52, 92, 34),
            down_vol: rgb(112, 36, 26),
            accent: rgb(255, 168, 0),
            ma: [rgb(255, 176, 0), rgb(255, 224, 130), rgb(116, 198, 255)],
            bb: rgb(214, 152, 64),
            vwap: rgb(255, 118, 40),
            ichi: [rgb(56, 189, 248), rgb(232, 121, 249)],
            sessions: [rgb(255, 224, 130), rgb(116, 198, 255), rgb(214, 152, 64)],
            crosshair: rgb(255, 220, 150),
            bar_bg: rgb(32, 22, 10),
            key_bg: rgb(88, 60, 22),
            sel_bg: rgb(54, 36, 14),
            tag_bg: rgb(204, 138, 30),
            tag_fg: Color::Black,
        }
    }

    fn amber_256() -> Self {
        Self {
            id: ThemeId::Amber,
            truecolor: false,
            bg: Color::Reset,
            canvas_hex: "#0D0904",
            fg: ix(222),
            dim: ix(179),
            muted: ix(136),
            faint: ix(94),
            grid: ix(58),
            rule: ix(94),
            up: ix(114),
            down: ix(203),
            up_vol: ix(22),
            down_vol: ix(52),
            accent: ix(214),
            ma: [ix(214), ix(228), ix(75)],
            bb: ix(178),
            vwap: ix(208),
            ichi: [ix(117), ix(209)],
            sessions: [ix(228), ix(117), ix(178)],
            crosshair: ix(223),
            bar_bg: ix(234),
            key_bg: ix(94),
            sel_bg: ix(58),
            tag_bg: ix(172),
            tag_fg: Color::Black,
        }
    }

    fn mono_tc() -> Self {
        Self {
            id: ThemeId::Monochrome,
            truecolor: true,
            bg: Color::Reset,
            canvas_hex: "#0A0A0A",
            fg: rgb(245, 245, 245),
            dim: rgb(196, 196, 196),
            muted: rgb(138, 138, 138),
            faint: rgb(74, 74, 74),
            grid: rgb(46, 46, 46),
            rule: rgb(86, 86, 86),
            up: rgb(236, 236, 236),
            down: rgb(134, 134, 134),
            up_vol: rgb(72, 72, 72),
            down_vol: rgb(44, 44, 44),
            accent: rgb(255, 255, 255),
            ma: [rgb(220, 220, 220), rgb(168, 168, 168), rgb(118, 118, 118)],
            bb: rgb(148, 148, 148),
            vwap: rgb(208, 208, 208),
            ichi: [rgb(255, 255, 255), rgb(150, 150, 150)],
            sessions: [rgb(210, 210, 210), rgb(170, 170, 170), rgb(130, 130, 130)],
            crosshair: rgb(230, 230, 230),
            bar_bg: rgb(28, 28, 28),
            key_bg: rgb(68, 68, 68),
            sel_bg: rgb(46, 46, 46),
            tag_bg: rgb(210, 210, 210),
            tag_fg: Color::Black,
        }
    }

    fn mono_256() -> Self {
        Self {
            id: ThemeId::Monochrome,
            truecolor: false,
            bg: Color::Reset,
            canvas_hex: "#0A0A0A",
            fg: ix(255),
            dim: ix(250),
            muted: ix(244),
            faint: ix(238),
            grid: ix(236),
            rule: ix(240),
            up: ix(254),
            down: ix(244),
            up_vol: ix(240),
            down_vol: ix(236),
            accent: ix(255),
            ma: [ix(252), ix(247), ix(242)],
            bb: ix(245),
            vwap: ix(251),
            ichi: [ix(255), ix(244)],
            sessions: [ix(250), ix(247), ix(243)],
            crosshair: ix(253),
            bar_bg: ix(234),
            key_bg: ix(239),
            sel_bg: ix(237),
            tag_bg: ix(250),
            tag_fg: Color::Black,
        }
    }

    fn light_tc() -> Self {
        Self {
            id: ThemeId::Light,
            truecolor: true,
            bg: rgb(247, 248, 250),
            canvas_hex: "#F7F8FA",
            fg: rgb(30, 35, 41),
            dim: rgb(71, 77, 87),
            muted: rgb(112, 122, 138),
            faint: rgb(183, 189, 198),
            grid: rgb(222, 226, 232),
            rule: rgb(198, 204, 214),
            up: rgb(10, 158, 98),
            down: rgb(208, 46, 68),
            up_vol: rgb(188, 232, 210),
            down_vol: rgb(245, 202, 209),
            accent: rgb(201, 148, 0),
            ma: [rgb(201, 148, 0), rgb(118, 72, 216), rgb(26, 118, 210)],
            bb: rgb(36, 132, 178),
            vwap: rgb(216, 102, 24),
            ichi: [rgb(0, 150, 150), rgb(200, 40, 120)],
            sessions: [rgb(110, 80, 200), rgb(0, 150, 110), rgb(170, 120, 0)],
            crosshair: rgb(71, 77, 87),
            bar_bg: rgb(232, 235, 240),
            key_bg: rgb(208, 213, 222),
            sel_bg: rgb(222, 227, 235),
            tag_bg: rgb(71, 77, 87),
            tag_fg: Color::White,
        }
    }

    fn light_256() -> Self {
        Self {
            id: ThemeId::Light,
            truecolor: false,
            bg: ix(255),
            canvas_hex: "#F7F8FA",
            fg: ix(235),
            dim: ix(239),
            muted: ix(244),
            faint: ix(250),
            grid: ix(253),
            rule: ix(250),
            up: ix(29),
            down: ix(160),
            up_vol: ix(151),
            down_vol: ix(217),
            accent: ix(172),
            ma: [ix(172), ix(98), ix(26)],
            bb: ix(31),
            vwap: ix(166),
            ichi: [ix(30), ix(168)],
            sessions: [ix(98), ix(30), ix(136)],
            crosshair: ix(239),
            bar_bg: ix(253),
            key_bg: ix(251),
            sel_bg: ix(252),
            tag_bg: ix(239),
            tag_fg: Color::White,
        }
    }
}

fn supports_truecolor() -> bool {
    let get = |k: &str| std::env::var(k).unwrap_or_default().to_lowercase();
    let colorterm = get("COLORTERM");
    if colorterm.contains("truecolor") || colorterm.contains("24bit") {
        return true;
    }
    if matches!(
        get("TERM_PROGRAM").as_str(),
        "iterm.app" | "wezterm" | "ghostty" | "vscode" | "warpterminal" | "hyper"
    ) {
        return true;
    }
    let term = get("TERM");
    [
        "kitty",
        "alacritty",
        "wezterm",
        "ghostty",
        "foot",
        "contour",
        "rio",
    ]
    .iter()
    .any(|t| term.contains(t))
}
