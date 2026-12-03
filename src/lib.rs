//! tui-btc: terminalde canlı Binance USDT-M futures grafikleri, göstergeler, emir defteri ve alarmlar.
//!
//! - [`app`]: durum modeli ve ekrandan bağımsız mantık
//! - [`indicators`]: teknik göstergeler (SMA, EMA, Bollinger, VWAP, RSI, MACD, Heikin-Ashi)
//! - [`binance`]: REST istemcisi ve mum/işlem yardımcıları
//! - [`stream`]: WebSocket canlı akışı
//! - [`runtime`]: arka plan iş parçacıkları
//! - [`config`] / [`cli`]: kalıcı ayarlar ve komut satırı seçenekleri
//! - [`chart`] / [`ui`]: çizim
//! - [`input`]: klavye ve fare

// Test dışı kodda panik kaynakları yasaktır: arayüz her terminal boyutunda ve her veri
// durumunda çökmeden çalışmalı, hata yolları `Option`/`Result` ile ifade edilmelidir.
// Testlerde ve örneklerde (`tests/`, `examples/` ayrı crate'tir) unwrap/expect serbesttir.
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::todo,
        clippy::unimplemented,
        clippy::unreachable
    )
)]

/// Paket sürümü (`Cargo.toml`). `--version`, yardım ekranı, alt çubuk ve `:version` komutu
/// buradan okur; sürüm yalnızca `Cargo.toml` içinde değiştirilir.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub mod app;
pub mod binance;
pub mod chart;
pub mod cli;
pub mod config;
pub mod export;
pub mod indicators;
pub mod input;
pub mod notify;
mod num;
pub mod paper;
pub mod runtime;
pub mod strategy;
pub mod stream;
pub mod theme;
pub mod ui;

#[cfg(any(test, feature = "dev"))]
pub mod sample;
