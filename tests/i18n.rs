//! Integrity and reach of the translation table. The source files are scanned with a small Rust
//! lexer: every text used with `t!`/`tr`/`tr_in` must be in the table, every table entry must be
//! used somewhere, `t!` calls must pass as many arguments as there are placeholders, and the whole
//! project is English except for the table and a short list of documented exceptions. The runtime
//! formatter must also give the same result as `format!` and never panic on a broken template.

use std::collections::BTreeSet;
use std::fmt::Display;
use std::ops::Range;
use std::path::{Path, PathBuf};

use chartui::app::{
    ChartMode, LayoutMode, ScannerTab, SubPane, fmt_countdown, fmt_date, fmt_duration, fmt_plan,
    fmt_span,
};
use chartui::config::Config;
use chartui::i18n::{ENTRIES, Lang, format as fmt, lang, tr, tr_in};
use chartui::indicators::CandlePatternKind;
use chartui::paper::{REASON_LIQ, REASON_MANUAL, reason_label};
use chartui::strategy::StrategyId;
use chartui::t;
use chartui::theme::ThemeId;

fn project_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

// ---- Mini Rust lexer ----------------------------------------------------------------------

#[derive(Debug, PartialEq)]
enum Tok {
    /// The value of a string literal (escapes resolved)
    Str(String),
    Id(String),
    P(char),
}

/// Skips comments; separates string and char literals, raw strings and lifetimes. Numbers are
/// given as single `P` tokens: only strings and delimiters matter here.
fn lex(src: &str) -> Vec<Tok> {
    let b: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        let prev_ident = i > 0 && (b[i - 1].is_alphanumeric() || b[i - 1] == '_');
        match c {
            ' ' | '\t' | '\r' | '\n' => i += 1,
            '/' if b.get(i + 1) == Some(&'/') => {
                while i < b.len() && b[i] != '\n' {
                    i += 1;
                }
            }
            '/' if b.get(i + 1) == Some(&'*') => {
                let mut depth = 1;
                i += 2;
                while i < b.len() && depth > 0 {
                    if b[i] == '/' && b.get(i + 1) == Some(&'*') {
                        depth += 1;
                        i += 2;
                    } else if b[i] == '*' && b.get(i + 1) == Some(&'/') {
                        depth -= 1;
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
            }
            'r' if !prev_ident && matches!(b.get(i + 1), Some('"' | '#')) => {
                let mut hashes = 0;
                i += 1;
                while b.get(i) == Some(&'#') {
                    hashes += 1;
                    i += 1;
                }
                let start = i + 1;
                let closes =
                    |j: usize| b[j] == '"' && (0..hashes).all(|k| b.get(j + 1 + k) == Some(&'#'));
                let mut j = start;
                while j < b.len() && !closes(j) {
                    j += 1;
                }
                out.push(Tok::Str(b[start..j].iter().collect()));
                i = j + 1 + hashes;
            }
            'b' if !prev_ident && b.get(i + 1) == Some(&'"') => {
                let (s, next) = read_str(&b, i + 2);
                out.push(Tok::Str(s));
                i = next;
            }
            '"' => {
                let (s, next) = read_str(&b, i + 1);
                out.push(Tok::Str(s));
                i = next;
            }
            '\'' => {
                // A lifetime (`'a`) is just a quote; a char literal is skipped
                if b.get(i + 1) == Some(&'\\') {
                    let mut j = i + 2;
                    while j < b.len() && b[j] != '\'' {
                        j += 1;
                    }
                    i = j + 1;
                } else if b.get(i + 2) == Some(&'\'') {
                    i += 3;
                } else {
                    i += 1;
                }
            }
            c if c.is_alphabetic() || c == '_' => {
                let start = i;
                i += 1;
                while i < b.len() && (b[i].is_alphanumeric() || b[i] == '_') {
                    i += 1;
                }
                out.push(Tok::Id(b[start..i].iter().collect()));
            }
            _ => {
                out.push(Tok::P(c));
                i += 1;
            }
        }
    }
    out
}

/// Reads from `start` up to the closing quote; resolves `\"`, `\\`, `\n` and `\t` and skips a
/// line continuation (`\` at the end of a line).
fn read_str(b: &[char], start: usize) -> (String, usize) {
    let mut s = String::new();
    let mut i = start;
    while i < b.len() && b[i] != '"' {
        if b[i] == '\\' {
            match b.get(i + 1) {
                Some('"') => s.push('"'),
                Some('n') => s.push('\n'),
                Some('t') => s.push('\t'),
                Some('\n') => {
                    i += 2;
                    while i < b.len() && matches!(b[i], ' ' | '\t' | '\r' | '\n') {
                        i += 1;
                    }
                    continue;
                }
                _ => s.push('\\'),
            }
            i += 2;
        } else {
            s.push(b[i]);
            i += 1;
        }
    }
    (s, i + 1)
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Every file under `dir`, whatever its extension: the documentation folders.
fn walk_all(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk_all(&path, out);
        } else {
            out.push(path);
        }
    }
}

fn sources() -> Vec<PathBuf> {
    let mut out = Vec::new();
    walk(&project_root().join("src"), &mut out);
    out.sort();
    out
}

fn rel(path: &Path) -> String {
    path.strip_prefix(project_root())
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Token ranges covered by items marked `#[cfg(test)]`: the strings there are expected values
/// of unit tests, they never reach the screen.
fn test_ranges(toks: &[Tok]) -> Vec<Range<usize>> {
    let marker = [
        Tok::P('#'),
        Tok::P('['),
        Tok::Id("cfg".into()),
        Tok::P('('),
        Tok::Id("test".into()),
        Tok::P(')'),
        Tok::P(']'),
    ];
    let mut ranges = Vec::new();
    let mut i = 0;
    while i + marker.len() <= toks.len() {
        if toks[i..i + marker.len()] == marker {
            let mut j = i + marker.len();
            let (mut depth, mut seen_body) = (0i32, false);
            while j < toks.len() {
                match &toks[j] {
                    Tok::P('(' | '[' | '{') => {
                        depth += 1;
                        seen_body = true;
                    }
                    Tok::P(')' | ']' | '}') => {
                        depth -= 1;
                        if depth == 0 && seen_body {
                            break;
                        }
                    }
                    Tok::P(';') if depth == 0 => break,
                    _ => {}
                }
                j += 1;
            }
            ranges.push(i..j.min(toks.len().saturating_sub(1)) + 1);
            i = j + 1;
        } else {
            i += 1;
        }
    }
    ranges
}

#[derive(Debug, PartialEq)]
enum Kind {
    /// `t!("…", a)`: the text is formatted, the argument count is checked
    Format,
    /// `tr("…")` or `tr_in(lang, "…")`: the text is taken as it is
    Plain,
}

/// A translation call in the source.
#[derive(Debug)]
struct Use<'a> {
    kind: Kind,
    key: &'a str,
    /// Number of arguments of a `t!` call
    args: usize,
}

fn opens(kind: &Kind, toks: &[Tok], i: usize) -> bool {
    match kind {
        Kind::Format => {
            toks[i] == Tok::Id("t".into())
                && toks.get(i + 1) == Some(&Tok::P('!'))
                && toks.get(i + 2) == Some(&Tok::P('('))
        }
        Kind::Plain => {
            matches!(toks[i], Tok::Id(ref n) if n == "tr" || n == "tr_in")
                && toks.get(i + 1) == Some(&Tok::P('('))
        }
    }
}

/// Finds the translation calls of a token list: `t!("…", a, b)`, `crate::t!(…)`, `chartui::t!(…)`,
/// `tr("…")` and `tr_in(lang, "…")`.
fn translation_uses<'a>(toks: &'a [Tok], skip: &[Range<usize>]) -> Vec<Use<'a>> {
    let mut uses = Vec::new();
    for i in 0..toks.len() {
        let kind = [Kind::Format, Kind::Plain]
            .into_iter()
            .find(|k| opens(k, toks, i));
        let Some(kind) = kind else { continue };
        if skip.iter().any(|r| r.contains(&i)) {
            continue;
        }
        let open = i + usize::from(kind == Kind::Format) + 1;
        let (mut depth, mut key, mut args, mut segment) = (0i32, None, 0usize, false);
        let mut j = open + 1;
        while j < toks.len() {
            match &toks[j] {
                Tok::P('(' | '[' | '{') => depth += 1,
                Tok::P(')' | ']' | '}') => {
                    depth -= 1;
                    if depth < 0 {
                        break;
                    }
                }
                Tok::P(',') if depth == 0 => {
                    if key.is_some() {
                        args += usize::from(segment);
                    }
                    segment = false;
                }
                Tok::Str(s) if depth == 0 && key.is_none() => key = Some(s.as_str()),
                _ => segment |= depth == 0 && key.is_some(),
            }
            j += 1;
        }
        if let Some(key) = key {
            args += usize::from(segment && kind == Kind::Format);
            uses.push(Use { kind, key, args });
        }
    }
    uses
}

fn has_turkish_letter(text: &str) -> bool {
    text.chars().any(|c| c.is_alphabetic() && !c.is_ascii())
}

/// The number of arguments a template needs (for explicit positions, one more than the highest
/// index; `{:p}` takes no argument).
fn needed_args(template: &str) -> usize {
    let chars: Vec<char> = template.chars().collect();
    let (mut i, mut next, mut need) = (0usize, 0usize, 0usize);
    while i < chars.len() {
        if chars[i] == '{' {
            if chars.get(i + 1) == Some(&'{') {
                i += 2;
                continue;
            }
            let end = chars[i..]
                .iter()
                .position(|&c| c == '}')
                .map_or(chars.len(), |p| i + p);
            let inner: String = chars[i + 1..end].iter().collect();
            if inner == ":p" {
                i = end + 1;
                continue;
            }
            let name = inner.split(':').next().unwrap_or("");
            if let Ok(n) = name.parse::<usize>() {
                next = n + 1;
            } else if name.is_empty() {
                next += 1;
            }
            need = need.max(next);
            i = end + 1;
        } else {
            i += 1;
        }
    }
    need
}

/// `Lang` cannot be a TOML value on its own; in the config it is a field.
#[derive(serde::Deserialize, serde::Serialize)]
struct Holder {
    lang: Lang,
}

fn catalog_keys() -> BTreeSet<&'static str> {
    ENTRIES.iter().map(|(k, _)| *k).collect()
}

/// Texts that are the same in every language and therefore have no table entry.
const NEUTRAL: &[&str] = &["PAPER {}: {} {}${:.2} ({:+.1}%)", "panel"];

/// The only lines outside the translation table that may contain Turkish letters: the Turkish
/// name of the Turkish language, the labels earlier versions wrote into paper journals, and the
/// Turkish texts the tests look for on a Turkish screen.
const ALLOWED_TURKISH: &[(&str, &str)] = &[
    ("src/i18n/mod.rs", "\"Türkçe\""),
    ("src/paper.rs", "\"LİK\""),
    ("src/paper.rs", "\"Manuel\""),
    ("src/paper.rs", "`LİK`"),
    ("tests/render_tr.rs", "Canlı: son"),
    ("tests/cli.rs", "geçersiz periyot"),
    ("scripts/smoke.py", "TURKISH_LETTERS = \""),
    ("scripts/smoke.py", "\"Dil: Türkçe\""),
    ("scripts/smoke.py", "\"EMİR DEFTERİ\""),
    ("scripts/smoke.py", "the footer is Turkish"),
    ("scripts/smoke.py", "the Turkish help screen opens"),
    ("scripts/smoke.py", "\"Tuşlar ve Kısayollar\" in l"),
    ("scripts/smoke.py", "commands stay English"),
    ("scripts/smoke.py", "\"Emir Defteri Derinliği\" in l"),
];

// ---- Tests --------------------------------------------------------------------------------

#[test]
fn default_language_is_english_and_turkish_is_one_lookup_away() {
    assert_eq!(lang(), Lang::En);
    assert_eq!(Lang::default(), Lang::En);
    assert_eq!(tr("ORDER BOOK"), "ORDER BOOK");
    // The translation differs from its key: a Turkish screen is not an English one
    assert_ne!(tr_in(Lang::Tr, "ORDER BOOK"), "ORDER BOOK");
    assert_eq!(
        tr_in(Lang::Tr, "a text that is not in the table"),
        "a text that is not in the table"
    );
    assert_eq!(
        t!("{}: {} drawing{:p} cleared", "BTCUSDT", 2),
        "BTCUSDT: 2 drawings cleared"
    );
}

#[test]
fn catalog_keys_are_unique_and_translations_differ() {
    assert_eq!(
        catalog_keys().len(),
        ENTRIES.len(),
        "the table has a duplicate key"
    );
    assert!(ENTRIES.len() > 400);
    for (en_text, tr_text) in ENTRIES {
        assert!(
            !en_text.trim().is_empty() && !tr_text.trim().is_empty(),
            "({en_text:?}, {tr_text:?})"
        );
        // A translation equal to its key would be an entry without content
        assert_ne!(en_text, tr_text, "{en_text:?}");
        // The key is English
        assert!(!has_turkish_letter(en_text), "{en_text:?}");
    }
}

#[test]
fn translations_keep_the_placeholders_of_the_original() {
    for (en_text, tr_text) in ENTRIES {
        let need = needed_args(en_text);
        assert_eq!(need, needed_args(tr_text), "{en_text:?} -> {tr_text:?}");
        // Both templates resolve with the supported formats: an unknown placeholder would stay
        // behind in braces
        for text in [*en_text, *tr_text] {
            let args: Vec<&dyn Display> = (0..need).map(|_| &1_i32 as &dyn Display).collect();
            let out = fmt(text, &args);
            assert!(
                !out.contains(['{', '}']),
                "{text:?} does not resolve: {out:?}"
            );
        }
    }
}

#[test]
fn every_translated_text_in_the_source_has_a_catalog_entry() {
    let mut keys = catalog_keys();
    keys.extend(NEUTRAL.iter().copied());
    let (mut missing, mut used) = (Vec::new(), BTreeSet::new());
    for path in sources() {
        let name = rel(&path);
        if name.starts_with("src/i18n/") {
            continue;
        }
        let toks = lex(&std::fs::read_to_string(&path).expect("readable"));
        let skip = test_ranges(&toks);
        for uses in translation_uses(&toks, &skip) {
            used.insert(uses.key.to_string());
            if !keys.contains(uses.key) {
                missing.push(format!("{}: {:?}", name, uses.key));
            }
        }
        // The help text of the command line is translated through a constant table of lines
        if name == "src/cli.rs" {
            for tok in &toks {
                if let Tok::Str(text) = tok
                    && keys.contains(text.as_str())
                {
                    used.insert(text.clone());
                }
            }
        }
    }
    assert!(
        missing.is_empty(),
        "texts missing from the table:\n{}",
        missing.join("\n")
    );
    // And the other way round: no translation without a use (no dead entry)
    let dead: Vec<String> = keys
        .iter()
        .filter(|k| !used.contains(**k) && !NEUTRAL.contains(&**k))
        .copied()
        .map(str::to_string)
        .collect();
    assert!(dead.is_empty(), "translations no source uses: {dead:?}");
}

#[test]
fn translation_calls_pass_as_many_arguments_as_the_placeholders() {
    let keys = catalog_keys();
    let mut wrong = Vec::new();
    for path in sources() {
        let toks = lex(&std::fs::read_to_string(&path).expect("readable"));
        let skip = test_ranges(&toks);
        for uses in translation_uses(&toks, &skip) {
            if uses.kind == Kind::Format && keys.contains(uses.key) {
                let need = needed_args(uses.key);
                if uses.args != need {
                    wrong.push(format!(
                        "{}: {:?} called with {} arguments, the template needs {}",
                        rel(&path),
                        uses.key,
                        uses.args,
                        need
                    ));
                }
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "wrong number of arguments:\n{}",
        wrong.join("\n")
    );
}

#[test]
fn the_project_is_english_everywhere_except_the_translation_table() {
    let mut files = Vec::new();
    for dir in ["src", "tests", "examples", "scripts"] {
        walk(&project_root().join(dir), &mut files);
        for entry in std::fs::read_dir(project_root().join(dir))
            .expect("directory")
            .flatten()
        {
            // The smoke test and the screenshot helper are scripts, not Rust sources
            if entry
                .path()
                .extension()
                .is_some_and(|e| e == "py" || e == "sh")
            {
                files.push(entry.path());
            }
        }
    }
    // The documentation: Markdown files at the root, everything under `docs/` and `.github/`,
    // and the ignore file
    for dir in ["docs", ".github"] {
        walk_all(&project_root().join(dir), &mut files);
    }
    for entry in std::fs::read_dir(project_root())
        .expect("directory")
        .flatten()
    {
        if entry.path().extension().is_some_and(|e| e == "md") {
            files.push(entry.path());
        }
    }
    for name in ["Cargo.toml", ".gitignore"] {
        files.push(project_root().join(name));
    }
    files.sort();
    let mut left = Vec::new();
    for path in files {
        let name = rel(&path);
        // The table itself and this file, which lists the exceptions above
        if name == "src/i18n/catalog.rs" || name == "tests/i18n.rs" {
            continue;
        }
        for (n, line) in std::fs::read_to_string(&path)
            .expect("readable")
            .lines()
            .enumerate()
        {
            if !has_turkish_letter(line) {
                continue;
            }
            let allowed = ALLOWED_TURKISH
                .iter()
                .any(|(file, needle)| *file == name && line.contains(needle));
            if !allowed {
                left.push(format!("{name}:{}: {line}", n + 1));
            }
        }
    }
    assert!(
        left.is_empty(),
        "Turkish text outside the translation table:\n{}",
        left.join("\n")
    );
}

#[test]
fn explicit_positions_let_the_translation_reorder_the_arguments() {
    let key = "Live: {} coin{:p} moving ≥ {:.1}%/min within the last {}s";
    // This process is English; the Turkish form is in tests/render_tr.rs
    assert_eq!(
        fmt(key, &[&7, &1.5_f64, &30]),
        "Live: 7 coins moving ≥ 1.5%/min within the last 30s"
    );
    let translated = fmt(tr_in(Lang::Tr, key), &[&7, &1.5_f64, &30]);
    assert!(translated.contains("7 coin"), "{translated}");
    assert!(translated.contains("%1.5/dk"), "{translated}");
    assert!(translated.contains("30 sn"), "{translated}");
    assert!(!translated.contains(['{', '}']), "{translated}");
    assert_eq!(needed_args("{2} x{:p} {1:.1} {0}"), 3);
    // Five positional placeholders; `{:p}` is not counted
    assert_eq!(needed_args("{}{} ({}) · {} bar{:p} · {} "), 5);
    assert_eq!(needed_args("{{}} no placeholder"), 0);
}

#[test]
fn the_formatter_matches_std_for_supported_specs() {
    let f = 1234.5678_f64;
    let cases: [(&str, Vec<&dyn Display>, String); 14] = [
        ("{}", vec![&f], format!("{f}")),
        ("{:.2}", vec![&f], format!("{f:.2}")),
        ("{:.0}", vec![&f], format!("{f:.0}")),
        ("{:12}", vec![&f], format!("{f:12}")),
        ("{:<12}", vec![&f], format!("{f:<12}")),
        ("{:>12}", vec![&f], format!("{f:>12}")),
        ("{:^12}", vec![&f], format!("{f:^12}")),
        ("{:05}", vec![&7_u16], format!("{:05}", 7_u16)),
        ("{:+}", vec![&7_u16], format!("{:+}", 7_u16)),
        ("{:+.1}", vec![&1.5_f64], format!("{:+.1}", 1.5_f64)),
        ("{:<8}|", vec![&"ab"], format!("{:<8}|", "ab")),
        ("a{}b{}c", vec![&1_u8, &"x"], format!("a{}b{}c", 1_u8, "x")),
        ("{{}}", vec![], "{}".to_string()),
        ("{0}-{0}", vec![&9_u8], format!("{0}-{0}", 9_u8)),
    ];
    for (template, args, expected) in cases {
        assert_eq!(fmt(template, &args), expected, "{template}");
    }
}

#[test]
fn the_formatter_never_panics_on_broken_templates() {
    for template in [
        "missing {}",
        "{",
        "}{",
        "{}{",
        "{{{",
        "{:x}",
        "{:999999999}",
        "{:*^5}",
        "{:p}",
        "{:.}",
        "a {0}",
    ] {
        let _ = fmt(template, &[&1_i32]);
    }
    // With a missing argument the placeholder stays as it is; so does an unknown format
    assert_eq!(fmt("missing {}", &[]), "missing {}");
    assert_eq!(fmt("{:x}", &[&255_i32]), "{:x}");
    assert_eq!(fmt("{:999999999}", &[&1_i32]), "{:999999999}");
    // Unclosed placeholder: the remaining text as it is
    assert_eq!(fmt("a {", &[]), "a {");
}

#[test]
fn language_names_round_trip_through_toml() {
    for (lang, name) in [(Lang::En, "en"), (Lang::Tr, "tr")] {
        assert_eq!(lang.as_str(), name);
        assert_eq!(Lang::parse(name), Some(lang));
        assert_eq!(
            Lang::parse(&format!("  {}  ", name.to_uppercase())),
            Some(lang)
        );
        // The form in the config file: `lang = "tr"`
        let holder = toml::from_str::<Holder>(&format!("lang = \"{name}\"")).expect("toml");
        assert_eq!(holder.lang, lang);
        assert_eq!(
            toml::to_string(&holder).expect("toml"),
            format!("lang = \"{name}\"\n")
        );
    }
    assert_eq!(Lang::parse("turkish"), Some(Lang::Tr));
    assert_eq!(Lang::parse("english"), Some(Lang::En));
    assert_eq!(Lang::parse("English"), Some(Lang::En));
    // Command names and values are English only
    assert_eq!(Lang::parse("turkce"), None);
    assert_eq!(Lang::parse(""), None);
    assert_eq!(Lang::parse("fr"), None);
    // Each language is named in its own words, as a language menu shows it
    assert_eq!(Lang::En.name(), "English");
    assert_ne!(Lang::Tr.name(), Lang::En.name());
    assert!(tr_in(Lang::Tr, "Language: {}").contains("{}"));
}

#[test]
fn english_labels_dates_and_durations() {
    assert_eq!(lang(), Lang::En);
    assert_eq!(ChartMode::Candles.label(), "Candle");
    assert_eq!(ChartMode::Line.label(), "Line");
    assert_eq!(SubPane::None.label(), "Off");
    assert_eq!(LayoutMode::Split2.label(), "1x2");
    assert_eq!(LayoutMode::Mtf4.label(), "MTF");
    assert_eq!(ScannerTab::Gainers.label(), "Gainers");
    assert_eq!(ScannerTab::Losers.label(), "Losers");
    assert_eq!(ThemeId::Binance.name(), "Binance Dark");
    assert_eq!(ThemeId::Light.name(), "Light");
    assert_eq!(ThemeId::Monochrome.name(), "Monochrome");
    assert_eq!(StrategyId::EmaCross.name(), "EMA Cross");
    assert_eq!(StrategyId::MacdCross.name(), "MACD Cross");
    assert_eq!(CandlePatternKind::Hammer.tag(), "HAM↑");
    assert_eq!(CandlePatternKind::ShootingStar.tag(), "SS↓");
    assert_eq!(CandlePatternKind::Doji.tag(), "DOJI");
    // Journal reasons: the language-neutral values and the labels older versions wrote
    assert_eq!(reason_label(REASON_LIQ), "LIQ");
    assert_eq!(reason_label(REASON_MANUAL), "Manual");
    assert_eq!(reason_label(tr_in(Lang::Tr, "LIQ")), "LIQ");
    assert_eq!(reason_label(tr_in(Lang::Tr, "Manual")), "Manual");
    assert_eq!(reason_label("TP"), "TP");
}

#[test]
fn english_dates_follow_the_language() {
    let day = 86_400_000_i64;
    let hour = 3_600_000_i64;
    assert_eq!(fmt_duration(45_000), "45s");
    assert_eq!(fmt_duration(180_000), "3m");
    assert_eq!(fmt_duration(9 * hour / 4), "2h 15m");
    assert_eq!(fmt_duration(9_000_000), "2h 30m");
    assert_eq!(fmt_duration(97_200_000), "1d 3h");
    assert_eq!(fmt_span(day), "1 day");
    assert_eq!(fmt_span(2 * day), "2 days");
    assert_eq!(fmt_span(90_000), "1 minute 30 seconds");
    assert_eq!(fmt_span(27 * hour), "1 day 3 hours");
    assert_eq!(fmt_span(3_600_000), "1 hour");
    assert_eq!(fmt_span(1_000), "1 second");
    assert_eq!(fmt_countdown(2 * day + 7_200_000, 7 * day), "2d 02:00");
    // An ISO date such as `2026-12-05`: separators at positions 4 and 7, no dot
    let date = fmt_date(1_795_466_200_000);
    assert_eq!(date.len(), 10, "{date}");
    assert_eq!(&date[4..5], "-");
    assert_eq!(&date[7..8], "-");
    assert!(!date.contains('.'), "{date}");
    // In a plan the thousands separator is a comma in English: `1.441` would read as a decimal
    // (five days do not fit in 1m, the plan drops to 5m)
    let plan = chartui::app::plan_range(0, 5 * day, 8).expect("plan");
    assert_eq!(fmt_plan(0, 5 * day, plan), "5 days · 5m · 1,441 candles");
}

#[test]
fn english_messages_are_formatted_and_pluralised() {
    assert_eq!(
        t!("Wide view: {} candles per column ({})", 5, "5m"),
        "Wide view: 5 candles per column (5m)"
    );
    // `{:p` writes `s` unless the previous number is exactly 1
    assert_eq!(t!("{} candle{:p}", 1), "1 candle");
    assert_eq!(t!("{} candle{:p}", 480), "480 candles");
    assert_eq!(
        t!("{}: {} drawing{:p} cleared", "BTCUSDT", 1),
        "BTCUSDT: 1 drawing cleared"
    );
    assert_eq!(
        t!("{}: {} drawing{:p} cleared", "BTCUSDT", 3),
        "BTCUSDT: 3 drawings cleared"
    );
    assert_eq!(
        t!(
            "Live: {} coin{:p} moving ≥ {:.1}%/min within the last {}s",
            7,
            1.5_f64,
            30
        ),
        "Live: 7 coins moving ≥ 1.5%/min within the last 30s"
    );
}

#[test]
fn config_defaults_to_english_and_keeps_the_chosen_language() {
    assert_eq!(Config::default().lang, Lang::En);
    assert_eq!(Config::from_app(&chartui::app::App::new()).lang, Lang::En);
    let cfg = Config::parse("lang = \"tr\"\n").expect("parse");
    assert_eq!(cfg.lang, Lang::Tr);
    let text = toml::to_string(&cfg).expect("toml");
    assert!(text.contains("lang = \"tr\""), "{text}");
    // A config file written before `lang` existed: the default
    assert_eq!(
        Config::parse("theme = \"tokyonight\"\n")
            .expect("parse")
            .lang,
        Lang::En
    );
}
