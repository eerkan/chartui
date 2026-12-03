//! Anlık strateji backtest motoru: 5 hazır strateji, gerçekçi komisyon (%0.04) ve performans metrikleri.

use crate::app::Candle;
use crate::indicators::{IndicatorConfig, bollinger, ema, macd, rsi, supertrend};

/// İşlem başı tek yön taker komisyonu (%0.04)
const FEE_RATE: f64 = 0.0004;

/// Geri testlenecek hazır strateji.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StrategyId {
    /// EMA kesişimi
    #[default]
    EmaCross,
    /// RSI dönüşü
    RsiReversal,
    /// Bollinger'a dönüş
    BollingerRevert,
    /// MACD kesişimi
    MacdCross,
    /// Supertrend yön değişimi
    Supertrend,
}

/// Stratejiler, dolaşım sırasıyla.
pub const ALL_STRATEGIES: [StrategyId; 5] = [
    StrategyId::EmaCross,
    StrategyId::RsiReversal,
    StrategyId::BollingerRevert,
    StrategyId::MacdCross,
    StrategyId::Supertrend,
];

impl StrategyId {
    /// Türkçe görünen ad.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::EmaCross => "EMA Kesişimi",
            Self::RsiReversal => "RSI Dönüşü",
            Self::BollingerRevert => "Bollinger Dönüş",
            Self::MacdCross => "MACD Kesişimi",
            Self::Supertrend => "Supertrend",
        }
    }

    /// Döngüdeki bir sonraki strateji.
    #[must_use]
    pub fn next(self) -> Self {
        let i = ALL_STRATEGIES.iter().position(|s| *s == self).unwrap_or(0);
        ALL_STRATEGIES[(i + 1) % ALL_STRATEGIES.len()]
    }

    /// Döngüdeki bir önceki strateji.
    #[must_use]
    pub fn prev(self) -> Self {
        let i = ALL_STRATEGIES.iter().position(|s| *s == self).unwrap_or(0);
        ALL_STRATEGIES[(i + ALL_STRATEGIES.len() - 1) % ALL_STRATEGIES.len()]
    }
}

/// Stratejinin yön değiştirdiği mum.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Signal {
    /// Mum indeksi
    pub idx: usize,
    /// `true`: long yönüne geçiş
    pub long: bool,
    /// Mumun kapanışı
    pub price: f64,
}

/// Kapanmış geri test işlemi.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClosedTrade {
    /// Giriş mumu
    pub entry_idx: usize,
    /// Çıkış mumu
    pub exit_idx: usize,
    /// `true`: long işlem
    pub long: bool,
    /// Giriş fiyatı
    pub entry_px: f64,
    /// Çıkış fiyatı
    pub exit_px: f64,
    /// Komisyon sonrası getiri (%)
    pub pnl_pct: f64,
}

/// Tek bir stratejinin geri test sonucu; bakiye eğrisi 100'den başlar.
#[derive(Clone, Debug)]
pub struct BacktestReport {
    /// Hangi strateji
    pub strategy: StrategyId,
    /// Yön değişimleri
    pub signals: Vec<Signal>,
    /// Kapanmış işlemler
    pub trades: Vec<ClosedTrade>,
    /// Mum başına bakiye (açık pozisyon dahil)
    pub equity: Vec<f64>,
    /// Toplam getiri (%)
    pub net_return_pct: f64,
    /// Kârlı işlem yüzdesi
    pub win_rate_pct: f64,
    /// Toplam kâr / toplam zarar; zarar yok ama kâr varsa `99.0`
    pub profit_factor: f64,
    /// En büyük tepe-dip düşüşü (%)
    pub max_drawdown_pct: f64,
    /// İşlem başına ortalama getiri (%)
    pub avg_trade_pct: f64,
    /// İşlem getirilerinden hesaplanan Sharpe oranı
    pub sharpe: f64,
}

/// Verilen mum serisi üstünde seçili stratejiyi geriye dönük çalıştırır.
#[must_use]
pub fn run_backtest(
    candles: &[Candle],
    strategy: StrategyId,
    cfg: IndicatorConfig,
) -> BacktestReport {
    let n = candles.len();
    let closes: Vec<f64> = candles.iter().map(|c| c.close).collect();
    // Her mum için hedef yön: Some(true)=Long, Some(false)=Short, None=sinyal yok
    let mut desired: Vec<Option<bool>> = vec![None; n];

    match strategy {
        StrategyId::EmaCross => {
            let fast = ema(&closes, cfg.ema[0]);
            let slow = ema(&closes, cfg.ema[1]);
            for i in 1..n {
                if let (Some(f0), Some(s0), Some(f1), Some(s1)) =
                    (fast[i - 1], slow[i - 1], fast[i], slow[i])
                {
                    if f0 <= s0 && f1 > s1 {
                        desired[i] = Some(true);
                    } else if f0 >= s0 && f1 < s1 {
                        desired[i] = Some(false);
                    }
                }
            }
        }
        StrategyId::RsiReversal => {
            let r = rsi(&closes, cfg.rsi_period);
            for i in 1..n {
                if let (Some(r0), Some(r1)) = (r[i - 1], r[i]) {
                    if r0 <= 30.0 && r1 > 30.0 {
                        desired[i] = Some(true);
                    } else if r0 >= 70.0 && r1 < 70.0 {
                        desired[i] = Some(false);
                    }
                }
            }
        }
        StrategyId::BollingerRevert => {
            let bb = bollinger(&closes, cfg.bb_period, cfg.bb_mult);
            for i in 1..n {
                if let Some((hi, _, lo)) = bb[i] {
                    if candles[i].close <= lo {
                        desired[i] = Some(true);
                    } else if candles[i].close >= hi {
                        desired[i] = Some(false);
                    }
                }
            }
        }
        StrategyId::MacdCross => {
            let m = macd(&closes, cfg.macd_fast, cfg.macd_slow, cfg.macd_signal);
            for i in 1..n {
                if let (Some(p0), Some(p1)) = (m[i - 1], m[i]) {
                    if p0.hist <= 0.0 && p1.hist > 0.0 {
                        desired[i] = Some(true);
                    } else if p0.hist >= 0.0 && p1.hist < 0.0 {
                        desired[i] = Some(false);
                    }
                }
            }
        }
        StrategyId::Supertrend => {
            let st = supertrend(candles, cfg.supertrend_period, cfg.supertrend_mult);
            for i in 1..n {
                if let (Some(s0), Some(s1)) = (st[i - 1], st[i]) {
                    if !s0.bullish && s1.bullish {
                        desired[i] = Some(true);
                    } else if s0.bullish && !s1.bullish {
                        desired[i] = Some(false);
                    }
                }
            }
        }
    }

    let mut signals = Vec::new();
    let mut trades = Vec::new();
    let mut equity = Vec::with_capacity(n);
    let mut eq = 100.0f64;
    let mut peak = eq;
    let mut max_dd = 0.0f64;
    let mut open: Option<(usize, bool, f64)> = None;

    for i in 0..n {
        let px = candles[i].close;
        if let Some(dir) = desired[i] {
            if let Some((eidx, el, epx)) = open {
                if el != dir {
                    let raw = if el {
                        (px - epx) / epx
                    } else {
                        (epx - px) / epx
                    };
                    let net = raw - FEE_RATE * 2.0;
                    eq *= 1.0 + net;
                    trades.push(ClosedTrade {
                        entry_idx: eidx,
                        exit_idx: i,
                        long: el,
                        entry_px: epx,
                        exit_px: px,
                        pnl_pct: net * 100.0,
                    });
                    open = Some((i, dir, px));
                    signals.push(Signal {
                        idx: i,
                        long: dir,
                        price: px,
                    });
                }
            } else {
                open = Some((i, dir, px));
                signals.push(Signal {
                    idx: i,
                    long: dir,
                    price: px,
                });
            }
        }
        let cur_eq = if let Some((_, el, epx)) = open {
            let raw = if el {
                (px - epx) / epx
            } else {
                (epx - px) / epx
            };
            eq * (1.0 + raw - FEE_RATE)
        } else {
            eq
        };
        peak = peak.max(cur_eq);
        if peak > 0.0 {
            max_dd = max_dd.max((peak - cur_eq) / peak * 100.0);
        }
        equity.push(cur_eq);
    }

    // Son mumda açık pozisyon varsa kapatıp istatistiğe ekle
    if let (Some((eidx, el, epx)), Some(last)) = (open, candles.last())
        && last.close > 0.0
        && eidx + 1 < n
    {
        let raw = if el {
            (last.close - epx) / epx
        } else {
            (epx - last.close) / epx
        };
        let net = raw - FEE_RATE * 2.0;
        eq *= 1.0 + net;
        trades.push(ClosedTrade {
            entry_idx: eidx,
            exit_idx: n - 1,
            long: el,
            entry_px: epx,
            exit_px: last.close,
            pnl_pct: net * 100.0,
        });
    }

    let wins = trades.iter().filter(|t| t.pnl_pct > 0.0).count();
    let gross_win: f64 = trades
        .iter()
        .filter(|t| t.pnl_pct > 0.0)
        .map(|t| t.pnl_pct)
        .sum();
    let gross_loss: f64 = trades
        .iter()
        .filter(|t| t.pnl_pct < 0.0)
        .map(|t| -t.pnl_pct)
        .sum();
    let win_rate_pct = if trades.is_empty() {
        0.0
    } else {
        wins as f64 / trades.len() as f64 * 100.0
    };
    let profit_factor = if gross_loss <= 1e-9 {
        if gross_win > 0.0 { 99.0 } else { 0.0 }
    } else {
        gross_win / gross_loss
    };
    let avg_trade_pct = if trades.is_empty() {
        0.0
    } else {
        trades.iter().map(|t| t.pnl_pct).sum::<f64>() / trades.len() as f64
    };
    let sharpe = if trades.len() >= 2 {
        let var = trades
            .iter()
            .map(|t| (t.pnl_pct - avg_trade_pct).powi(2))
            .sum::<f64>()
            / (trades.len() - 1) as f64;
        let sd = var.sqrt();
        if sd > 1e-9 {
            (avg_trade_pct / sd) * (trades.len() as f64).sqrt()
        } else {
            0.0
        }
    } else {
        0.0
    };

    BacktestReport {
        strategy,
        signals,
        trades,
        equity,
        net_return_pct: eq - 100.0,
        win_rate_pct,
        profit_factor,
        max_drawdown_pct: max_dd,
        avg_trade_pct,
        sharpe,
    }
}

/// 5 stratejiyi aynı mum serisinde çalıştırıp net getiriye göre sıralı karşılaştırma listesi döner.
#[must_use]
pub fn compare_all_strategies(candles: &[Candle], cfg: IndicatorConfig) -> Vec<BacktestReport> {
    let mut reps: Vec<_> = ALL_STRATEGIES
        .iter()
        .map(|&s| run_backtest(candles, s, cfg))
        .collect();
    reps.sort_by(|a, b| b.net_return_pct.total_cmp(&a.net_return_pct));
    reps
}
