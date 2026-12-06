//! Safe reading and writing of user files (`~/.config/tui-btc/*.toml`): atomic saving, backing up
//! broken files, and environment variable helpers.

use crate::t;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

/// Returns the path from the environment variable or the default in the user's configuration
/// directory: if `env_key` holds a non-empty value, that path; otherwise
/// `~/.config/tui-btc/<file_name>`. `None` if `HOME` is missing.
#[must_use]
pub fn user_path(env_key: &str, file_name: &str) -> Option<PathBuf> {
    if let Some(p) = std::env::var_os(env_key)
        && !p.to_string_lossy().trim().is_empty()
    {
        return Some(PathBuf::from(p));
    }
    let home = std::env::var_os("HOME")?;
    Some(
        PathBuf::from(home)
            .join(".config")
            .join("tui-btc")
            .join(file_name),
    )
}

/// `true` if the `key` environment variable is positive (`1`, `true`, `yes`; case-insensitive).
#[must_use]
pub fn env_flag(key: &str) -> bool {
    std::env::var(key)
        .is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
}

/// Writes the content to a temporary file first, flushes it to disk, then moves it over the target.
///
/// # Errors
///
/// If the file or its parent directory cannot be written. The target ends up with either the
/// entirely old or the entirely new content; no half-written file is created.
pub fn write_atomically(path: &Path, body: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut tmp_name = file_name_or(path, t!("file"));
    tmp_name.push(".tmp");
    let tmp = path.with_file_name(tmp_name);
    let written = (|| -> io::Result<()> {
        let mut file = File::create(&tmp)?;
        file.write_all(body.as_bytes())?;
        file.sync_all()
    })();
    if let Err(e) = written {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    fs::rename(&tmp, path)?;
    // Flush the rename to disk as well; ignored on systems that do not sync directories
    if let Some(parent) = path.parent()
        && let Ok(dir) = File::open(parent)
    {
        let _ = dir.sync_all();
    }
    Ok(())
}

/// Moves an unreadable file to `<name>.broken-<timestamp>` in the same directory; returns the new
/// path.
///
/// # Errors
///
/// If the file cannot be moved (e.g. the directory is not writable). In that case the caller must
/// not overwrite the target.
pub fn quarantine(path: &Path) -> io::Result<PathBuf> {
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let name = file_name_or(path, t!("file"));
    let backup = path.with_file_name(format!("{}.broken-{stamp}", name.to_string_lossy()));
    fs::rename(path, &backup)?;
    Ok(backup)
}

/// Result of loading from a file via [`load_or_default`].
#[derive(Clone, Debug, PartialEq)]
pub struct Loaded<T> {
    /// The loaded value; the default if the file is missing, empty, or broken
    pub value: T,
    /// Warning shown to the user if the file turned out to be broken
    pub warning: Option<String>,
    /// If `false`, the broken file could not be backed up; to avoid overwriting it, nothing
    /// should be saved this session
    pub writable: bool,
}

/// Reads the file. Returns the default value if the file is missing or empty. If the file exists
/// but cannot be read with `parse`, the broken file is backed up (see [`quarantine`]) and the
/// default is used; this way a later save does not silently clobber the user's data.
pub fn load_or_default<T>(path: &Path, parse: impl FnOnce(&str) -> Option<T>) -> Loaded<T>
where
    T: Default,
{
    let mut loaded = Loaded {
        value: T::default(),
        warning: None,
        writable: true,
    };
    let Ok(text) = fs::read_to_string(path) else {
        // A missing file is fine; a file that exists but cannot be read counts as broken
        return if path.exists() {
            keep_broken(path, loaded)
        } else {
            loaded
        };
    };
    if text.trim().is_empty() {
        return loaded;
    }
    if let Some(v) = parse(&text) {
        loaded.value = v;
    } else {
        loaded = keep_broken(path, loaded);
    }
    loaded
}

/// Backs up the broken file and prepares the warning.
fn keep_broken<T>(path: &Path, mut loaded: Loaded<T>) -> Loaded<T> {
    let name = file_name_or(path, t!("file"));
    let name = name.to_string_lossy();
    if let Ok(backup) = quarantine(path) {
        let backup = file_name_or(&backup, t!("file"));
        loaded.warning = Some(t!(
            "Could not read {}: broken file kept as {}, continuing with defaults",
            name,
            backup.to_string_lossy()
        ));
    } else {
        loaded.warning = Some(t!(
            "Could not read {} and could not back it up; it will not be overwritten this session",
            name
        ));
        loaded.writable = false;
    }
    loaded
}

/// The file's name; `fallback` if it has none.
fn file_name_or(path: &Path, fallback: &str) -> OsString {
    path.file_name()
        .map_or_else(|| OsString::from(fallback), std::ffi::OsStr::to_os_string)
}
