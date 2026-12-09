//! Keeps the documentation in step with the code. Every command written in a Markdown file must
//! exist, and every command example with an argument must run without an error; every
//! environment variable the source reads must be documented and every documented one must
//! exist; the documented command-line options must be those of the help; every path, link and
//! anchor must resolve; every source and test file must be in its map; and the newest changelog
//! entry must be the package version.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use chartui::app::{App, Severity};
use chartui::cli;
use chartui::i18n::{Lang, set_lang};
use chartui::input::execute_command;
use chartui::t;

/// Files at the root that the documents name without a directory.
const ROOT_FILES: &[&str] = &[
    "Cargo.toml",
    "Cargo.lock",
    "README.md",
    "AGENTS.md",
    "CONTRIBUTING.md",
    "SECURITY.md",
    "CHANGELOG.md",
    "CODE_OF_CONDUCT.md",
    ".gitignore",
    "Dockerfile",
    ".dockerignore",
];

/// Directories of the repository that a path in a document may start with.
const REPOSITORY_DIRS: &[&str] = &[
    "src/",
    "tests/",
    "examples/",
    "scripts/",
    "docs/",
    ".github/",
];

fn project_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, out);
        } else {
            out.push(path);
        }
    }
}

/// The path relative to the project root, with forward slashes.
fn relative(path: &Path) -> String {
    path.strip_prefix(project_root())
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn read(name: &str) -> String {
    std::fs::read_to_string(project_root().join(name))
        .unwrap_or_else(|e| panic!("read {name}: {e}"))
}

/// Every Markdown file of the repository, as `(path, text)`: the documents at the root and
/// everything under `docs/` and `.github/`.
fn markdown_files() -> Vec<(String, String)> {
    let mut files = Vec::new();
    for dir in ["docs", ".github"] {
        walk(&project_root().join(dir), &mut files);
    }
    for entry in std::fs::read_dir(project_root())
        .expect("project directory")
        .flatten()
    {
        files.push(entry.path());
    }
    files.sort();
    files
        .into_iter()
        .filter(|path| path.extension().is_some_and(|e| e == "md"))
        .map(|path| {
            let name = relative(&path);
            (name.clone(), read(&name))
        })
        .collect()
}

/// The text of every inline code span (between single backticks) outside fenced blocks.
fn code_spans(text: &str) -> Vec<&str> {
    let mut spans = Vec::new();
    let mut fenced = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        let mut rest = line;
        while let Some(open) = rest.find('`') {
            let after = &rest[open + 1..];
            let Some(close) = after.find('`') else {
                break;
            };
            spans.push(&after[..close]);
            rest = &after[close + 1..];
        }
    }
    spans
}

/// A code span that is a command, without its leading colon (`:theme tokyo` → `theme tokyo`).
fn documented_command(span: &str) -> Option<&str> {
    let rest = span.strip_prefix(':')?;
    rest.starts_with(|c: char| c.is_ascii_alphabetic())
        .then_some(rest)
}

/// Runs a documented command on a fresh application and returns the toast it produced. The
/// examples may name the symbol `ETH`, which is added first so that removing it works.
fn run_command(command: &str) -> Option<(Severity, String)> {
    let mut app = App::new();
    let _ = execute_command(&mut app, "add ETH");
    let _ = execute_command(&mut app, command);
    let toast = app.active_toast().map(|t| (t.severity, t.msg.clone()));
    // A language command changes the process-wide language; the other checks expect English
    let word = command.split_whitespace().next().unwrap_or("");
    if word.eq_ignore_ascii_case("lang") || word.eq_ignore_ascii_case("language") {
        set_lang(Lang::En);
    }
    toast
}

// ---- Commands ----------------------------------------------------------------------------

#[test]
fn every_command_written_in_the_documentation_exists() {
    let mut unknown = Vec::new();
    for (name, text) in markdown_files() {
        for span in code_spans(&text) {
            let Some(command) = documented_command(span) else {
                continue;
            };
            let word = command
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_lowercase();
            if let Some((Severity::Error, msg)) = run_command(command)
                && msg == t!("Unknown command: :{}", word)
            {
                unknown.push(format!("{name}: `{span}` is not a command"));
            }
        }
    }
    assert!(
        unknown.is_empty(),
        "commands that do not exist:\n{}",
        unknown.join("\n")
    );
}

#[test]
fn every_command_example_in_the_documentation_runs() {
    let mut rejected = Vec::new();
    for (name, text) in markdown_files() {
        for span in code_spans(&text) {
            let Some(command) = documented_command(span) else {
                continue;
            };
            // A bare name only has to exist; an example with an argument has to be accepted
            if !command.contains(' ') {
                continue;
            }
            if let Some((Severity::Error, msg)) = run_command(command) {
                rejected.push(format!("{name}: `{span}` answers {msg:?}"));
            }
        }
    }
    assert!(
        rejected.is_empty(),
        "command examples the application rejects:\n{}",
        rejected.join("\n")
    );
}

// ---- Environment variables and options ----------------------------------------------------

/// The `CHARTUI_…`, `TUI_BTC_…` (the name of before the project was renamed) and `BINANCE_…`
/// names in a text.
fn environment_variables(text: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let mut token = String::new();
    for c in text.chars().chain(std::iter::once(' ')) {
        if c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_' {
            token.push(c);
            continue;
        }
        if (token.starts_with("CHARTUI_") && token.len() > 8)
            || (token.starts_with("TUI_BTC_") && token.len() > 8)
            || (token.starts_with("BINANCE_") && token.len() > 8)
        {
            names.insert(std::mem::take(&mut token));
        } else {
            token.clear();
        }
    }
    names
}

#[test]
fn every_environment_variable_is_documented_and_every_documented_one_exists() {
    let mut sources = Vec::new();
    walk(&project_root().join("src"), &mut sources);
    let mut read_in_source = BTreeSet::new();
    for path in sources {
        read_in_source.extend(environment_variables(&read(&relative(&path))));
    }
    let mut documented = BTreeSet::new();
    for (_, text) in markdown_files() {
        documented.extend(environment_variables(&text));
    }
    let unread: Vec<_> = documented.difference(&read_in_source).collect();
    let undocumented: Vec<_> = read_in_source.difference(&documented).collect();
    assert!(
        unread.is_empty() && undocumented.is_empty(),
        "documented but never read: {unread:?}; read but never documented: {undocumented:?}"
    );
    assert!(read_in_source.len() >= 10, "{read_in_source:?}");
}

/// The long options (`--name`) of a text, as names without the dashes.
fn long_options(text: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let mut rest = text;
    while let Some(at) = rest.find("--") {
        let after = &rest[at + 2..];
        let len = after
            .chars()
            .take_while(|c| c.is_ascii_lowercase() || *c == '-')
            .count();
        // `---` of a table is not an option: a name starts with a letter
        if after.starts_with(|c: char| c.is_ascii_lowercase()) {
            names.insert(after[..len].to_string());
        }
        rest = &after[len..];
    }
    names
}

/// The text between the first line that starts with `heading` and the next heading.
fn section(text: &str, heading: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines
        .iter()
        .position(|line| line.starts_with(heading))
        .unwrap_or_else(|| panic!("no heading {heading:?}"));
    let end = lines[start + 1..]
        .iter()
        .position(|line| line.starts_with('#'))
        .map_or(lines.len(), |at| start + 1 + at);
    lines[start..end].join("\n")
}

#[test]
fn the_documented_options_are_the_options_of_the_help() {
    let of_the_help = long_options(&cli::help_text(Lang::En));
    let documented = long_options(&section(&read("docs/CONFIGURATION.md"), "### Options"));
    assert_eq!(
        documented, of_the_help,
        "the options table of docs/CONFIGURATION.md"
    );
    assert!(of_the_help.len() >= 10, "{of_the_help:?}");
}

// ---- Paths, files and links ---------------------------------------------------------------

/// A code span that names a file or directory of the repository, when it is one.
fn repository_path(span: &str) -> Option<String> {
    if ROOT_FILES.contains(&span) {
        return Some(span.to_string());
    }
    REPOSITORY_DIRS.iter().find(|dir| span.starts_with(**dir))?;
    let plain = span
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '-' | '.' | '@'));
    // A pattern such as `tests/<module>.rs` names no file
    (plain && !span.contains("..")).then(|| span.trim_end_matches('/').to_string())
}

#[test]
fn every_path_written_in_the_documentation_exists() {
    let mut missing = Vec::new();
    for (name, text) in markdown_files() {
        for span in code_spans(&text) {
            if let Some(path) = repository_path(span)
                && !project_root().join(&path).exists()
            {
                missing.push(format!("{name}: `{path}` does not exist"));
            }
        }
    }
    assert!(
        missing.is_empty(),
        "paths that lead nowhere:\n{}",
        missing.join("\n")
    );
}

/// Resolves `..` and `.` in a relative path.
fn normalize(path: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            other => parts.push(other),
        }
    }
    Some(parts.join("/"))
}

/// The target of every Markdown link outside fenced blocks.
fn link_targets(text: &str) -> Vec<&str> {
    let mut targets = Vec::new();
    let mut fenced = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        let mut rest = line;
        while let Some(at) = rest.find("](") {
            let after = &rest[at + 2..];
            let Some(close) = after.find(')') else {
                break;
            };
            targets.push(after[..close].trim());
            rest = &after[close + 1..];
        }
    }
    targets
}

/// The anchor GitHub gives a heading: lower case, spaces become dashes, everything that is not a
/// letter, a digit or a dash is dropped. The emoji variation selector is kept, because GitHub
/// keeps it: a heading that starts with an emoji which has one gets an anchor that starts with
/// that selector, so an emoji without one is the better choice.
fn anchor(heading: &str) -> String {
    heading
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-' || *c == '\u{FE0F}')
        .collect::<String>()
        .replace(' ', "-")
}

/// The text of a link fragment, with its percent escapes turned back into characters.
fn decoded(fragment: &str) -> String {
    if !fragment.contains('%') {
        return fragment.to_string();
    }
    let raw = fragment.as_bytes();
    let (mut bytes, mut at) = (Vec::new(), 0);
    while at < raw.len() {
        let escape = if raw[at] == b'%' {
            raw.get(at + 1..at + 3).and_then(|digits| {
                std::str::from_utf8(digits)
                    .ok()
                    .and_then(|digits| u8::from_str_radix(digits, 16).ok())
            })
        } else {
            None
        };
        if let Some(byte) = escape {
            bytes.push(byte);
            at += 3;
        } else {
            bytes.push(raw[at]);
            at += 1;
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The anchors of every heading of a Markdown text.
fn anchors(text: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut fenced = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced || !line.starts_with('#') {
            continue;
        }
        let heading = line.trim_start_matches('#').trim();
        if !heading.is_empty() {
            found.insert(anchor(heading));
        }
    }
    found
}

#[test]
fn every_relative_link_and_anchor_resolves() {
    let files = markdown_files();
    let mut broken = Vec::new();
    for (name, text) in &files {
        for target in link_targets(text) {
            if ["http://", "https://", "mailto:"]
                .iter()
                .any(|scheme| target.starts_with(scheme))
            {
                continue;
            }
            let (path, fragment) = target.split_once('#').unwrap_or((target, ""));
            let resolved = if path.is_empty() {
                Some(name.clone())
            } else {
                let dir = name.rsplit_once('/').map_or("", |(dir, _)| dir);
                normalize(&format!("{dir}/{path}"))
            };
            let Some(resolved) = resolved else {
                broken.push(format!("{name}: {target} climbs out of the repository"));
                continue;
            };
            if !project_root().join(&resolved).exists() {
                broken.push(format!("{name}: {target} leads nowhere"));
                continue;
            }
            if !fragment.is_empty() {
                let Some((_, target_text)) = files.iter().find(|(other, _)| *other == resolved)
                else {
                    broken.push(format!(
                        "{name}: {target} has an anchor but is not Markdown"
                    ));
                    continue;
                };
                if !anchors(target_text).contains(&decoded(fragment)) {
                    broken.push(format!("{name}: {target} has no such anchor"));
                }
            }
        }
    }
    assert!(
        broken.is_empty(),
        "links that lead nowhere:\n{}",
        broken.join("\n")
    );
}

#[test]
fn the_documentation_index_lists_every_page() {
    let index = read("docs/README.md");
    let mut pages = Vec::new();
    walk(&project_root().join("docs"), &mut pages);
    let unlisted: Vec<String> = pages
        .iter()
        .filter(|path| path.extension().is_some_and(|e| e == "md"))
        .map(|path| {
            path.file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
        })
        .filter(|file| file != "README.md" && !index.contains(&format!("]({file})")))
        .collect();
    assert!(
        unlisted.is_empty(),
        "pages missing from docs/README.md: {unlisted:?}"
    );
}

#[test]
fn the_module_map_lists_every_source_file() {
    let architecture = read("docs/ARCHITECTURE.md");
    let mut sources = Vec::new();
    walk(&project_root().join("src"), &mut sources);
    let unlisted: Vec<String> = sources
        .iter()
        .filter(|path| path.extension().is_some_and(|e| e == "rs"))
        .map(|path| relative(path))
        .filter(|name| !architecture.contains(&format!("`{name}`")))
        .collect();
    assert!(
        unlisted.is_empty(),
        "source files missing from the module map: {unlisted:?}"
    );
}

#[test]
fn the_test_table_lists_every_test_file() {
    let testing = read("docs/TESTING.md");
    let mut tests = Vec::new();
    walk(&project_root().join("tests"), &mut tests);
    let unlisted: Vec<String> = tests
        .iter()
        .filter(|path| path.extension().is_some_and(|e| e == "rs"))
        .map(|path| relative(path))
        .filter(|name| !testing.contains(&format!("`{name}`")))
        .collect();
    assert!(
        unlisted.is_empty(),
        "test files missing from the table: {unlisted:?}"
    );
}

#[test]
fn every_example_and_script_is_described() {
    let development = read("docs/DEVELOPMENT.md");
    let mut tools = Vec::new();
    for dir in ["examples", "scripts"] {
        walk(&project_root().join(dir), &mut tools);
    }
    let unlisted: Vec<String> = tools
        .iter()
        .filter(|path| {
            path.extension()
                .is_some_and(|e| e == "rs" || e == "py" || e == "sh")
        })
        .map(|path| relative(path))
        .filter(|name| !development.contains(&format!("`{name}`")))
        .collect();
    assert!(
        unlisted.is_empty(),
        "tools missing from docs/DEVELOPMENT.md: {unlisted:?}"
    );
}

#[test]
fn the_screen_test_numbers_written_in_the_docs_are_true() {
    let harness = read("tests/common/render_states.rs");
    let states = array_len(&harness, "pub const STATES: [State; ");
    let widths = array_len(&harness, "pub const WIDTHS: [u16; ");
    let heights = array_len(&harness, "pub const HEIGHTS: [u16; ");
    let sizes = widths * heights;
    let testing = read("docs/TESTING.md");
    assert!(
        testing.contains(&format!("{states} states")),
        "{states} states"
    );
    assert!(
        testing.contains(&format!("{sizes} terminal sizes")),
        "{widths} x {heights} sizes"
    );
}

/// The length in a constant array declaration such as `pub const WIDTHS: [u16; 14]`.
fn array_len(text: &str, prefix: &str) -> usize {
    let at = text.find(prefix).unwrap_or_else(|| panic!("no {prefix:?}"));
    let digits: String = text[at + prefix.len()..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits
        .parse()
        .unwrap_or_else(|_| panic!("no length after {prefix:?}"))
}

#[test]
fn the_tests_named_in_the_documentation_exist() {
    static CODE: OnceLock<String> = OnceLock::new();
    let code = CODE.get_or_init(|| {
        let mut files = Vec::new();
        for dir in ["src", "tests"] {
            walk(&project_root().join(dir), &mut files);
        }
        files
            .iter()
            .filter(|path| path.extension().is_some_and(|e| e == "rs"))
            .map(|path| read(&relative(path)))
            .collect::<Vec<_>>()
            .join("\n")
    });
    let mut missing = Vec::new();
    for (name, text) in markdown_files() {
        for span in code_spans(&text) {
            let is_test_name = span.len() >= 24
                && span.matches('_').count() >= 4
                && span
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
            if is_test_name && !code.contains(&format!("fn {span}")) {
                missing.push(format!("{name}: `{span}` is not a function of the code"));
            }
        }
    }
    assert!(
        missing.is_empty(),
        "names that are nowhere in the code:\n{}",
        missing.join("\n")
    );
}

// ---- Version ------------------------------------------------------------------------------

#[test]
fn the_changelog_starts_with_the_package_version() {
    let changelog = read("CHANGELOG.md");
    let newest = changelog
        .lines()
        .find(|line| line.starts_with("## ["))
        .expect("a version heading in CHANGELOG.md");
    let version = newest
        .trim_start_matches("## [")
        .split(']')
        .next()
        .unwrap_or("");
    assert_eq!(version, chartui::VERSION, "newest changelog entry");
}

// ---- Continuous integration ---------------------------------------------------------------

/// The checks every change has to pass, as [AGENTS.md] lists them.
const CHECKS: [&str; 4] = [
    "cargo fmt --all -- --check",
    "cargo clippy --all-targets --all-features -- -D warnings",
    "cargo test --all-features --no-fail-fast",
    "cargo doc --no-deps --all-features",
];

#[test]
fn continuous_integration_runs_the_four_checks_on_both_systems() {
    let workflow = read(".github/workflows/ci.yml");
    for check in CHECKS {
        assert!(
            workflow.contains(&format!("- run: {check}")),
            "the workflow does not run `{check}`"
        );
    }
    // Both systems are in the matrix of the job that runs the checks
    assert!(
        workflow.contains("os: [macos-latest, ubuntu-latest]"),
        "the checks do not run on macOS and Ubuntu"
    );
    // The oldest toolchain the package declares is built, not only the newest
    let manifest = read("Cargo.toml");
    let rust_version = manifest
        .lines()
        .find(|l| l.starts_with("rust-version"))
        .unwrap_or_default();
    let declared = rust_version
        .split('"')
        .nth(1)
        .unwrap_or_default()
        .to_string();
    assert!(!declared.is_empty(), "rust-version in Cargo.toml");
    assert!(
        workflow.contains(&format!("rust-toolchain@{declared}")),
        "no job on the declared toolchain {declared}"
    );
}
