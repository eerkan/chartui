//! Multi-language interface: English and Turkish.
//!
//! Text is written in English in the source and translated to the active language by the
//! [`crate::t!`] macro; the Turkish strings live in one table. The language is a single
//! process-wide setting ([`lang`], [`set_lang`]): it changes with the `:lang tr` command, the
//! `--lang tr` command-line option or the config file (`lang = "tr"`), and the next frame is drawn
//! in that language. The default language is English; a text without a table entry is shown as
//! written.
//!
//! Formatted texts use positional placeholders (`t!("added {}", p)`); a translation must carry the
//! same number of placeholders, which is checked by tests. Text written to the user's files (paper
//! journal reasons, for example) is not translated, only its on-screen label is.
//!
//! ```
//! use tui_btc::i18n::{Lang, tr_in};
//! assert_eq!(tr_in(Lang::En, "Candle"), "Candle");
//! assert_eq!(tr_in(Lang::Tr, "Candle"), "Mum");
//! assert_eq!(tr_in(Lang::Tr, "not in the table"), "not in the table");
//! ```

use std::fmt;
use std::iter::Peekable;
use std::str::Chars;
use std::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Serialize};

mod catalog;
pub use catalog::ENTRIES;
use catalog::turkish;

/// Interface language.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    /// English (default)
    #[default]
    En,
    /// Turkish
    Tr,
}

impl Lang {
    /// Its name in the config file and on the command line (`"en"`, `"tr"`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Tr => "tr",
        }
    }

    /// The language's own name, as a language menu shows it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::Tr => "Türkçe",
        }
    }

    /// Resolves a language from text (`en`, `english`; `tr`, `turkish`); `None` if unknown.
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_lowercase().as_str() {
            "en" | "english" => Some(Self::En),
            "tr" | "turkish" => Some(Self::Tr),
            _ => None,
        }
    }
}

impl fmt::Display for Lang {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

static LANG: AtomicU8 = AtomicU8::new(0);

/// The active language; English until it is changed.
#[must_use]
pub fn lang() -> Lang {
    match LANG.load(Ordering::Relaxed) {
        1 => Lang::Tr,
        _ => Lang::En,
    }
}

/// Changes the language. Every later [`crate::t!`] call translates into the new language.
pub fn set_lang(lang: Lang) {
    LANG.store(u8::from(lang == Lang::Tr), Ordering::Relaxed);
}

/// Translates a text into the active language; does at runtime what the [`crate::t!`] macro does,
/// for a text that is only known at runtime (a short label read from a file, such as a paper
/// journal reason).
#[must_use]
pub fn tr(text: &str) -> &str {
    tr_in(lang(), text)
}

/// Translates a text into the given language, for places where the language cannot be read from
/// the global setting yet (the command line, before the options are applied). A text without a
/// table entry is returned as is.
#[must_use]
pub fn tr_in(lang: Lang, text: &str) -> &str {
    match lang {
        Lang::En => text,
        Lang::Tr => turkish(text).unwrap_or(text),
    }
}

/// Formats a translated text: `{}` placeholders are filled with the arguments in order.
///
/// Rust's `format!` only accepts a literal template, so a text that comes from the translation
/// table is formatted by this function. Supported formats: `{}`, `{:width}`, `{:<}`, `{:^}`,
/// `{:>}`, `{:0width}`, `{:+}` and `{:.precision}` (they can be combined). A plain width
/// right-aligns numbers and left-aligns text, like `format!` does. An unknown placeholder or one
/// without an argument is written as is: the function never panics.
///
/// `{:p}` takes no argument and writes the English plural suffix after a count: nothing in
/// Turkish (no suffix follows the number), `s` in English unless the previous placeholder printed
/// `1` (`t!("{} candle{:p}", 1)` → `"1 candle"`, `480` → `"480 candles"`).
///
/// ```
/// use tui_btc::i18n::format;
/// let price = 61166.834_f64;
/// assert_eq!(format("{} · {:.1}", &[&"BTC", &price]), "BTC · 61166.8");
/// assert_eq!(format("{:+.2}", &[&1.5_f64]), "+1.50");
/// assert_eq!(format("|{:3}|", &[&7_u16]), "|  7|");
/// assert_eq!(format("{{}} and {}", &[&1]), "{} and 1");
/// assert_eq!(format("missing {}", &[]), "missing {}");
/// ```
#[must_use]
pub fn format(template: &str, args: &[&dyn fmt::Display]) -> String {
    let mut out = String::with_capacity(template.len() + 32);
    let mut next = 0usize;
    let mut prev_was_one = false;
    let mut rest = template;
    loop {
        let Some(start) = rest.find('{') else {
            push_escaped(&mut out, rest);
            break;
        };
        push_escaped(&mut out, &rest[..start]);
        rest = &rest[start..];
        if let Some(after) = rest.strip_prefix("{{") {
            out.push('{');
            rest = after;
            continue;
        }
        // Unclosed placeholder: the remaining text is written as is
        let Some(end) = rest.find('}') else {
            push_escaped(&mut out, rest);
            break;
        };
        let rendered = if &rest[1..end] == ":p" {
            Some(
                if lang() == Lang::En && !prev_was_one {
                    "s"
                } else {
                    ""
                }
                .to_string(),
            )
        } else {
            placeholder(&rest[1..end], args, &mut next)
        };
        match rendered {
            Some(text) => {
                prev_was_one = text == "1";
                out.push_str(&text);
            }
            None => push_escaped(&mut out, &rest[..=end]),
        }
        rest = &rest[end + 1..];
    }
    out
}

/// Writes the text, turning `{{` and `}}` escapes into single braces.
fn push_escaped(out: &mut String, text: &str) {
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if matches!(c, '{' | '}') && chars.peek() == Some(&c) {
            chars.next();
        }
        out.push(c);
    }
}

/// Formats one placeholder (`{}`, `{:>5}`, `{0:.2}`); `None` if it is unknown or has no argument.
fn placeholder(inner: &str, args: &[&dyn fmt::Display], next: &mut usize) -> Option<String> {
    let (name, spec) = inner.split_once(':').unwrap_or((inner, ""));
    let idx = if name.is_empty() {
        let i = *next;
        *next += 1;
        i
    } else {
        let i: usize = name.parse().ok()?;
        *next = (*next).max(i + 1);
        i
    };
    Some(Spec::parse(spec)?.render(*args.get(idx)?))
}

/// Largest width, so that even a malformed template never reserves an excessive amount.
const MAX_WIDTH: usize = 512;

/// A placeholder's format: `[align][+][0]width[.precision]`.
#[derive(Clone, Copy)]
struct Spec {
    align: Option<char>,
    sign: bool,
    zero: bool,
    width: usize,
    precision: Option<usize>,
}

impl Spec {
    fn parse(s: &str) -> Option<Self> {
        let mut chars = s.chars().peekable();
        let align = match chars.peek().copied() {
            Some(a @ ('<' | '^' | '>')) => {
                chars.next();
                Some(a)
            }
            // A custom fill character (`{:*^5}`) is not supported
            Some(_) if matches!(chars.clone().nth(1), Some('<' | '^' | '>')) => return None,
            _ => None,
        };
        let sign = chars.peek() == Some(&'+');
        if sign {
            chars.next();
        }
        // `0` is zero padding when a width follows it; `{:0}` on its own means a width of zero
        let zero =
            chars.peek() == Some(&'0') && chars.clone().nth(1).is_some_and(|c| c.is_ascii_digit());
        if zero {
            chars.next();
        }
        let width = take_digits(&mut chars).unwrap_or(0);
        let precision = if chars.peek() == Some(&'.') {
            chars.next();
            take_digits(&mut chars)
        } else {
            None
        };
        // A leftover character (`?`, `x`, …) is not supported
        if chars.next().is_some() || width > MAX_WIDTH {
            return None;
        }
        Some(Self {
            align,
            sign,
            zero,
            width,
            precision,
        })
    }

    fn render(self, arg: &dyn fmt::Display) -> String {
        let w = self.width;
        // Zero padding means nothing without alignment or a non-zero width
        let zero = self.zero && self.align.is_none() && w > 0;
        let spec = (self.align, self.sign, zero);
        // Width and precision are passed as named arguments; the remaining options (`+`, `0`,
        // alignment) are written into the pattern itself, because `format!` wants them literal.
        macro_rules! emit {
            ($prec:literal $(, $precision:expr)?) => {
                match spec {
                    (None, false, false) => {
                        format!(concat!("{:w$", $prec, "}"), arg, w = w $(, p = $precision)?)
                    }
                    (Some('<'), false, false) => {
                        format!(concat!("{:<w$", $prec, "}"), arg, w = w $(, p = $precision)?)
                    }
                    (Some('^'), false, false) => {
                        format!(concat!("{:^w$", $prec, "}"), arg, w = w $(, p = $precision)?)
                    }
                    (Some('>'), false, false) => {
                        format!(concat!("{:>w$", $prec, "}"), arg, w = w $(, p = $precision)?)
                    }
                    (None, true, false) => {
                        format!(concat!("{:+w$", $prec, "}"), arg, w = w $(, p = $precision)?)
                    }
                    (Some('<'), true, false) => {
                        format!(concat!("{:+<w$", $prec, "}"), arg, w = w $(, p = $precision)?)
                    }
                    (Some('^'), true, false) => {
                        format!(concat!("{:+^w$", $prec, "}"), arg, w = w $(, p = $precision)?)
                    }
                    (Some('>'), true, false) => {
                        format!(concat!("{:+>w$", $prec, "}"), arg, w = w $(, p = $precision)?)
                    }
                    (None, false, true) => {
                        format!(concat!("{:0w$", $prec, "}"), arg, w = w $(, p = $precision)?)
                    }
                    (None, true, true) => {
                        format!(concat!("{:+0w$", $prec, "}"), arg, w = w $(, p = $precision)?)
                    }
                    _ => String::new(),
                }
            };
        }
        match self.precision {
            Some(p) => emit!(".p$", p),
            None => emit!(""),
        }
    }
}

/// Reads the leading decimal number; `None` when there is none.
fn take_digits(chars: &mut Peekable<Chars<'_>>) -> Option<usize> {
    let mut n: usize = 0;
    let mut any = false;
    while let Some(c) = chars.next_if(char::is_ascii_digit) {
        any = true;
        n = n
            .checked_mul(10)?
            .checked_add(usize::try_from(c.to_digit(10)?).ok()?)?;
    }
    any.then_some(n)
}

/// Translates a text into the active language; when it has placeholders, formats it with the
/// arguments (see [`format()`]).
///
/// ```
/// use tui_btc::t;
/// let pair = "ETH";
/// assert_eq!(t!("added {}", pair), "added ETH");
/// assert_eq!(t!("{:.1}", 2.26), "2.3");
/// assert_eq!(t!("Candle"), "Candle");
/// ```
#[macro_export]
macro_rules! t {
    ($text:literal $(,)?) => {
        $crate::i18n::tr($text)
    };
    ($text:literal, $($arg:expr),* $(,)?) => {
        $crate::i18n::format(
            $crate::i18n::tr($text),
            &[$(&$arg as &dyn ::std::fmt::Display),*],
        )
    };
}
