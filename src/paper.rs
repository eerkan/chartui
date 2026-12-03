//! Gerçekçi Paper Trading simülatörü ve İşlem Günlüğü (`~/.config/tui-btc/paper.toml`).
//!
//! Sanal bakiye ($10,000), piyasa ve limit Long/Short emirleri, canlı fiyatta otomatik
//! TP / SL / Likidasyon tetiklenmesi, kapalı işlem günlüğü ve bakiye eğrisi (equity curve).

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::app::{Position, Side, now_ms};
use crate::num::is_pos;

const DEFAULT_BALANCE: f64 = 10_000.0;
const TAKER_FEE: f64 = 0.0004;

/// Bekleyen limit emir.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PaperOrder {
    /// Çift adı
    pub symbol: String,
    /// Yön
    pub side: Side,
    /// Limit fiyatı
    pub limit_price: f64,
    /// Miktar (baz varlık)
    pub qty: f64,
    /// Kaldıraç
    pub leverage: f64,
    /// Take-profit fiyatı
    pub tp: Option<f64>,
    /// Stop-loss fiyatı
    pub sl: Option<f64>,
    /// Emrin açıldığı an (Unix ms)
    pub created_at: i64,
}

/// Kapanmış işlemin kaydı.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JournalEntry {
    /// Çift adı
    pub symbol: String,
    /// Yön
    pub side: Side,
    /// Giriş fiyatı
    pub entry: f64,
    /// Çıkış fiyatı
    pub exit: f64,
    /// Miktar (baz varlık)
    pub qty: f64,
    /// Kaldıraç
    pub leverage: f64,
    /// Net `PnL` (USDT, komisyon sonrası)
    pub pnl: f64,
    /// Getiri yüzdesi
    pub roe_pct: f64,
    /// Kapanış nedeni
    pub reason: String,
    /// Kapanış anı (Unix ms)
    pub closed_at: i64,
}

/// Kağıt (simülasyon) hesabı: bakiye, açık pozisyonlar, bekleyen emirler ve günlük.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PaperAccount {
    /// Güncel bakiye (USDT)
    pub balance: f64,
    /// Başlangıç bakiyesi
    pub initial_balance: f64,
    /// Açık pozisyonlar
    pub positions: Vec<Position>,
    /// Bekleyen limit emirler
    pub orders: Vec<PaperOrder>,
    /// Kapanmış işlemler
    pub journal: Vec<JournalEntry>,
    /// Bakiye eğrisi örnekleri
    pub equity_history: Vec<f64>,
}

impl Default for PaperAccount {
    fn default() -> Self {
        Self {
            balance: DEFAULT_BALANCE,
            initial_balance: DEFAULT_BALANCE,
            positions: Vec::new(),
            orders: Vec::new(),
            journal: Vec::new(),
            equity_history: vec![DEFAULT_BALANCE],
        }
    }
}

impl PaperAccount {
    /// Defter dosyasının yolu: `TUI_BTC_PAPER` ayarlıysa o, yoksa `~/.config/tui-btc/paper.toml`;
    /// `HOME` yoksa `None`.
    pub fn default_path() -> Option<PathBuf> {
        if let Ok(p) = std::env::var("TUI_BTC_PAPER")
            && !p.trim().is_empty()
        {
            return Some(PathBuf::from(p));
        }
        let home = std::env::var_os("HOME")?;
        Some(
            PathBuf::from(home)
                .join(".config")
                .join("tui-btc")
                .join("paper.toml"),
        )
    }

    /// Defteri okur; okunamaz ya da ayrıştırılamazsa `None`.
    pub fn load_from(path: &Path) -> Option<Self> {
        let txt = fs::read_to_string(path).ok()?;
        toml::from_str(&txt).ok()
    }

    /// Defteri TOML olarak dosyaya yazar.
    ///
    /// # Errors
    ///
    /// Üst dizin oluşturulamazsa ya da dosya yazılamazsa. İçerik önce geçici bir dosyaya yazılır, sonra ad değiştirilir.
    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let body = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        let tmp = path.with_extension("toml.tmp");
        fs::write(&tmp, body)?;
        fs::rename(&tmp, path)?;
        Ok(())
    }

    /// Piyasa emriyle sanal pozisyon açar (teminat + komisyon düşer).
    ///
    /// # Errors
    ///
    /// Sanal bakiye, teminat + komisyonu karşılamıyorsa; açıklama metni doğrudan kullanıcıya gösterilir.
    pub fn open_market(&mut self, pos: Position) -> Result<(), String> {
        let margin = pos.margin();
        let fee = pos.entry * pos.qty * TAKER_FEE;
        if margin + fee > self.balance {
            return Err(format!(
                "Yetersiz sanal bakiye (gereken: ${:.2})",
                margin + fee
            ));
        }
        self.balance -= margin + fee;
        self.positions.push(pos);
        Ok(())
    }

    /// Bekleyen limit emir ekler (fiyat hedefe değince otomatik dolar).
    ///
    /// # Errors
    ///
    /// Limit fiyatı ya da miktar pozitif değilse, kaldıraç 1'den küçükse.
    pub fn place_limit(&mut self, order: PaperOrder) -> Result<(), String> {
        if !(is_pos(order.limit_price) && is_pos(order.qty) && order.leverage >= 1.0) {
            return Err("Geçersiz emir parametreleri".to_string());
        }
        self.orders.push(order);
        Ok(())
    }

    /// Açık pozisyonu belirli fiyattan ve nedenle kapatır; günlüğe kaydeder.
    pub fn close_position(
        &mut self,
        idx: usize,
        exit_price: f64,
        reason: &str,
    ) -> Option<JournalEntry> {
        if idx >= self.positions.len() {
            return None;
        }
        let pos = self.positions.remove(idx);
        let margin = pos.margin();
        let fee = exit_price * pos.qty * TAKER_FEE;
        let pnl = pos.pnl(exit_price) - fee;
        let roe_pct = if margin > 0.0 {
            pnl / margin * 100.0
        } else {
            0.0
        };
        self.balance = (self.balance + margin + pnl).max(0.0);
        let entry = JournalEntry {
            symbol: pos.symbol,
            side: pos.side,
            entry: pos.entry,
            exit: exit_price,
            qty: pos.qty,
            leverage: pos.leverage,
            pnl,
            roe_pct,
            reason: reason.to_string(),
            closed_at: now_ms(),
        };
        self.journal.push(entry.clone());
        self.equity_history.push(self.balance);
        if self.equity_history.len() > 200 {
            self.equity_history.remove(0);
        }
        Some(entry)
    }

    /// Yeni canlı fiyat geldiğinde bekleyen limit emirleri ve açık pozisyon TP/SL/LİK seviyelerini işler.
    /// Dönüş: kullanıcıya gösterilecek olay mesajları.
    pub fn on_price(&mut self, pair: &str, price: f64) -> Vec<String> {
        let mut events = Vec::new();
        if !is_pos(price) {
            return events;
        }

        // 1) Limit emirlerin dolumu
        let mut i = 0;
        while i < self.orders.len() {
            let o = &self.orders[i];
            let filled = o.symbol.eq_ignore_ascii_case(pair)
                && match o.side {
                    Side::Long => price <= o.limit_price,
                    Side::Short => price >= o.limit_price,
                };
            if filled {
                let ord = self.orders.remove(i);
                let pos = Position {
                    symbol: ord.symbol.clone(),
                    side: ord.side,
                    entry: ord.limit_price,
                    qty: ord.qty,
                    leverage: ord.leverage,
                    tp: ord.tp,
                    sl: ord.sl,
                };
                if self.open_market(pos).is_ok() {
                    events.push(format!(
                        "PAPER LİMİT DOLDU: {} {} @ {:.2}",
                        ord.symbol,
                        ord.side.label(),
                        ord.limit_price
                    ));
                }
            } else {
                i += 1;
            }
        }

        // 2) Açık pozisyonların TP / SL / Likidasyon kontrolü
        let mut idx = 0;
        while idx < self.positions.len() {
            let p = &self.positions[idx];
            if !p.symbol.eq_ignore_ascii_case(pair) {
                idx += 1;
                continue;
            }
            let liq = p.liq_price();
            let reason = match p.side {
                Side::Long => {
                    if price <= liq {
                        Some("LİK")
                    } else if p.sl.is_some_and(|s| price <= s) {
                        Some("SL")
                    } else if p.tp.is_some_and(|t| price >= t) {
                        Some("TP")
                    } else {
                        None
                    }
                }
                Side::Short => {
                    if price >= liq {
                        Some("LİK")
                    } else if p.sl.is_some_and(|s| price >= s) {
                        Some("SL")
                    } else if p.tp.is_some_and(|t| price <= t) {
                        Some("TP")
                    } else {
                        None
                    }
                }
            };
            if let Some(r) = reason {
                if let Some(j) = self.close_position(idx, price, r) {
                    let sign = if j.pnl >= 0.0 { "+" } else { "-" };
                    events.push(format!(
                        "PAPER {r}: {} {sign}${:.2} ({:+.1}%)",
                        j.symbol,
                        j.pnl.abs(),
                        j.roe_pct
                    ));
                }
            } else {
                idx += 1;
            }
        }
        events
    }

    /// Kârlı kapanan işlemlerin yüzdesi; işlem yoksa `0.0`.
    pub fn win_rate(&self) -> f64 {
        if self.journal.is_empty() {
            return 0.0;
        }
        let wins = self.journal.iter().filter(|j| j.pnl > 0.0).count();
        wins as f64 / self.journal.len() as f64 * 100.0
    }

    /// Toplam gerçekleşmiş `PnL` (USDT).
    pub fn realized_pnl(&self) -> f64 {
        self.journal.iter().map(|j| j.pnl).sum()
    }

    /// Hesabı başlangıç bakiyesine sıfırlar ve kayıtları temizler.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}
