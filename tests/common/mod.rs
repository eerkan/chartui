//! Helpers shared across the tests. Each test file includes it with `mod common;`; this file
//! contains no tests of its own.

// Each test file uses only the helpers it needs; the others count as unused in this file
#![allow(dead_code)]

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use tui_btc::app::Candle;

static NEXT_ID: AtomicUsize = AtomicUsize::new(0);

/// Temporary directory with a name unique to this example's counter; deleted with its contents
/// when dropped.
pub struct TempDir {
    /// Path of the directory
    pub path: PathBuf,
}

impl TempDir {
    /// Creates a uniquely named temporary directory starting with `tag`.
    pub fn new(tag: &str) -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("tui-btc-test-{tag}-{}-{id}", std::process::id()));
        let _ = fs::create_dir_all(&path);
        Self { path }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Sample candle: opens and closes at time `t`, all prices equal to `px`.
pub fn candle(t: i64, px: f64) -> Candle {
    Candle {
        open_time: t,
        open: px,
        high: px,
        low: px,
        close: px,
        ..Default::default()
    }
}
