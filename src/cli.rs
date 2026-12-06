//! Command-line arguments (`chartui SOLUSDT --tf 1d --theme tokyo --split mtf`).

use std::fmt::Write as _;

use crate::app::{App, ChartMode, LayoutMode, SubPane, SymbolInfo, tf_by_label};
use crate::i18n::{Lang, format as fmt, tr_in};
use crate::theme::ThemeId;

/// Options parsed from the command line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CliOpts {
    /// Positional arguments: the symbols to watch (`"SOL"`, `"btcusdt"`)
    pub symbols: Vec<String>,
    /// Starting timeframe (`--tf`)
    pub timeframe: Option<usize>,
    /// Theme (`--theme`)
    pub theme: Option<ThemeId>,
    /// Layout (`--split`)
    pub layout: Option<LayoutMode>,
    /// Chart type (`--mode`)
    pub chart_mode: Option<ChartMode>,
    /// Sub-indicator pane (`--sub`)
    pub sub_pane: Option<SubPane>,
    /// Logarithmic axis (`--log`)
    pub log_scale: Option<bool>,
    /// Percent price axis (`--percent`)
    pub percent_scale: Option<bool>,
    /// Interface language (`--lang`); overrides the `lang` setting of the config
    pub lang: Option<Lang>,
    /// Do not read or save the config file (`--no-config`)
    pub no_config: bool,
    /// Show the help and exit (`-h`)
    pub show_help: bool,
    /// Show the version and exit (`-V`)
    pub show_version: bool,
}

/// Command examples shown in the `--help` text; the same in every language.
const HELP_EXAMPLES: &[&str] = &[
    "chartui",
    "chartui SOLUSDT --tf 1d --sub cvd",
    "chartui ETH SOL BTC --split mtf --theme tokyo",
];

/// One option of the `--help` text: the flag with its argument, and its description.
fn help_options() -> Vec<(String, &'static str)> {
    vec![
        (
            "-t, --tf <timeframe>".to_string(),
            "Starting timeframe (1w, 1d, 4h, 1h, 30m, 15m, 5m, 1m, 1s)",
        ),
        (
            "--theme <name>".to_string(),
            "Theme: binance, catppuccin, tokyo, amber, mono, light",
        ),
        (
            "--split <1|2|4|mtf>".to_string(),
            "Layout: 1, 2 (side by side), 4 (2x2), mtf (4 timeframes)",
        ),
        // The accepted values come from the enums, so the help cannot fall behind them
        (
            format!("--mode <{}>", ChartMode::values("|")),
            "Chart type: ha = Heikin-Ashi, lb = Line Break",
        ),
        (
            format!("--sub <{}>", SubPane::values("|")),
            "Sub-indicator pane",
        ),
        (
            "--lang <en|tr>".to_string(),
            "Interface language: en (English), tr (Turkish)",
        ),
        ("--log".to_string(), "Logarithmic price axis"),
        (
            "--percent".to_string(),
            "Percent price axis (first visible candle opens at 0%)",
        ),
        (
            "--no-config".to_string(),
            "Do not read or save the config file",
        ),
        ("-h, --help".to_string(), "Show this help"),
        ("-V, --version".to_string(), "Show version"),
    ]
}

/// The `--help` text in the given language.
#[must_use]
pub fn help_text(lang: Lang) -> String {
    let mut out = format!(
        "{}\n\n{}\n    {}\n\n{}\n",
        tr_in(
            lang,
            "chartui — Live Binance USDT-M futures charts in the terminal"
        ),
        tr_in(lang, "USAGE:"),
        tr_in(lang, "chartui [SYMBOL...] [OPTIONS]"),
        tr_in(lang, "EXAMPLES:"),
    );
    for example in HELP_EXAMPLES {
        out.push_str("    ");
        out.push_str(example);
        out.push('\n');
    }
    out.push('\n');
    out.push_str(tr_in(lang, "OPTIONS:"));
    out.push('\n');
    for (flag, text) in help_options() {
        // A flag too long for its column takes a line of its own; its description follows under
        // the others
        if flag.chars().count() >= 38 {
            let _ = writeln!(out, "    {flag}");
            let _ = writeln!(
                out,
                "                                          {}",
                tr_in(lang, text)
            );
        } else {
            let _ = writeln!(out, "    {flag:<38}{}", tr_in(lang, text));
        }
    }
    out
}

/// The value of the `--lang` option on the command line; error messages are written in that
/// language, so that a user who mistypes an option still understands the message. The default
/// language when the option is absent.
#[must_use]
pub fn arg_lang(args: &[String]) -> Lang {
    args.iter()
        .enumerate()
        .find_map(|(i, a)| {
            if let Some(v) = a.strip_prefix("--lang=") {
                Some(v)
            } else if a == "--lang" {
                args.get(i + 1).map(String::as_str)
            } else {
                None
            }
        })
        .and_then(Lang::parse)
        .unwrap_or_default()
}

/// The value of an option: after the `=` in the `--tf=1d` form, else the next argument.
fn value(
    inline: Option<String>,
    it: &mut impl Iterator<Item = String>,
    flag: &str,
    what: &str,
    lang: Lang,
) -> Result<String, String> {
    inline
        .or_else(|| it.next())
        .ok_or_else(|| fmt(tr_in(lang, "{} requires {}"), &[&flag, &what]))
}

/// Parses the command-line arguments. Options with a value can be written as `--tf 1d` or
/// `--tf=1d`. Error messages are written in the language of the `--lang` option, or in the
/// default language (English) when it is absent.
///
/// # Errors
///
/// When the syntax is invalid or a value cannot be parsed; the error is a short explanation shown
/// to the user.
pub fn parse_args<I, S>(iter: I) -> Result<CliOpts, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut opts = CliOpts::default();
    let args: Vec<String> = iter.into_iter().map(|s| s.as_ref().to_string()).collect();
    let lang = arg_lang(&args);
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        // `--tf=1d`: option and value in one argument
        let (flag, inline) = match arg.split_once('=') {
            Some((f, v)) => (f.to_string(), Some(v.to_string())),
            None => (arg, None),
        };
        match flag.as_str() {
            "-h" | "--help" => opts.show_help = true,
            "-V" | "--version" => opts.show_version = true,
            "--no-config" => opts.no_config = true,
            "--log" => opts.log_scale = Some(true),
            "--percent" => opts.percent_scale = Some(true),
            "--lang" => {
                let v = value(inline, &mut it, &flag, tr_in(lang, "en or tr"), lang)?;
                opts.lang = Some(
                    Lang::parse(&v)
                        .ok_or_else(|| fmt(tr_in(lang, "invalid language: {}"), &[&v]))?,
                );
            }
            "--tf" | "-t" => {
                let v = value(
                    inline,
                    &mut it,
                    &flag,
                    tr_in(lang, "timeframe (1w..1s)"),
                    lang,
                )?;
                opts.timeframe = Some(
                    tf_by_label(&v)
                        .ok_or_else(|| fmt(tr_in(lang, "invalid timeframe: {}"), &[&v]))?,
                );
            }
            "--theme" => {
                let v = value(inline, &mut it, &flag, tr_in(lang, "name"), lang)?;
                opts.theme = Some(
                    ThemeId::parse(&v)
                        .ok_or_else(|| fmt(tr_in(lang, "unknown theme: {}"), &[&v]))?,
                );
            }
            "--split" => {
                let v = value(inline, &mut it, &flag, tr_in(lang, "1, 2, 4 or mtf"), lang)?;
                opts.layout = Some(
                    LayoutMode::parse(&v)
                        .ok_or_else(|| fmt(tr_in(lang, "invalid layout: {}"), &[&v]))?,
                );
            }
            "--mode" => {
                let v = value(inline, &mut it, &flag, &ChartMode::values(", "), lang)?;
                opts.chart_mode = Some(
                    ChartMode::parse(&v)
                        .ok_or_else(|| fmt(tr_in(lang, "invalid chart mode: {}"), &[&v]))?,
                );
            }
            "--sub" => {
                let v = value(inline, &mut it, &flag, &SubPane::values(", "), lang)?;
                opts.sub_pane = Some(
                    SubPane::parse(&v)
                        .ok_or_else(|| fmt(tr_in(lang, "invalid sub-pane: {}"), &[&v]))?,
                );
            }
            other if other.starts_with('-') => {
                return Err(fmt(
                    tr_in(lang, "unknown option: {}\nFor help: chartui --help"),
                    &[&other.to_string()],
                ));
            }
            sym => opts.symbols.push(sym.to_string()),
        }
    }
    Ok(opts)
}

impl CliOpts {
    /// Writes the options into the application state; the symbols are added to the list and the
    /// first one is selected. When a language is given, the global language changes to it: every
    /// later message is written in that language.
    pub fn apply_to(&self, app: &mut App) {
        if let Some(lang) = self.lang {
            crate::i18n::set_lang(lang);
        }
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
            app.set_chart_mode(m);
        }
        if let Some(sp) = self.sub_pane {
            app.view.sub_pane = sp;
        }
        if let Some(log) = self.log_scale {
            app.view.log_scale = log;
        }
        if let Some(pct) = self.percent_scale {
            app.view.percent_scale = pct;
        }
    }
}
