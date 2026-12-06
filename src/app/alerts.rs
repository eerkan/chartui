//! Alerts: kinds, rules, and trigger checks.
//!
//! An alert watches one symbol. Most kinds are read on the *closed* candles of a timeframe of
//! their own, the one of the chart when the alert was created: the RSI, a volume spike, an EMA
//! cross, a Supertrend flip, and the turn of a price-based chart (its newest brick, column or
//! bar taking the other direction). The price alert follows every tick, and the move alert the
//! forming 1-minute candle.
//!
//! An alert fires once and then waits to be deleted. With the `repeat` option it keeps firing:
//! a level alert (price, RSI) once more each time the price leaves its level and returns, an
//! event alert on every candle or unit newer than the last one it reported. A lifetime such as
//! `2h` drops the alert.

use super::enums::{ChartMode, PriceChart, Severity};
use super::format::{fmt_pct, fmt_price};
use super::market::Candle;
use super::timeframe::{TF_1M, TIMEFRAMES};
use super::{App, now_ms};
use crate::indicators::bricks::{build_from, newest_forming};
use crate::indicators::{ema, supertrend};
use crate::num::{is_pos, is_pos_finite};
use crate::t;

use serde::{Deserialize, Serialize};

/// Closed candles behind the newest one that a volume spike is measured against.
const SPIKE_LOOKBACK: usize = 20;

/// Longest lifetime an alert can be given (a year).
const MAX_LIFETIME_MS: i64 = 366 * 86_400_000;

/// The kind of alert condition.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AlertKind {
    /// When the price rises above/falls below the target
    #[default]
    Price,
    /// When RSI rises above the threshold
    RsiAbove,
    /// When RSI falls below the threshold
    RsiBelow,
    /// When the 1-minute move exceeds the percentage
    MovePct,
    /// When the volume of the newest closed candle is a multiple of the average before it
    VolSpike,
    /// When the fast EMA crosses the slow one on the newest closed candle
    EmaCross,
    /// When the Supertrend changes direction on the newest closed candle
    StFlip,
    /// When the newest brick, column or bar of a price-based chart takes the other direction
    Turn,
}

impl AlertKind {
    /// Whether the kind has a number of its own (a price, a threshold, a percentage).
    #[must_use]
    pub const fn has_value(self) -> bool {
        matches!(
            self,
            Self::Price | Self::RsiAbove | Self::RsiBelow | Self::MovePct | Self::VolSpike
        )
    }
    /// Kinds read on a timeframe of their own, the one of the chart when the alert was made.
    const fn on_timeframe(self) -> bool {
        matches!(
            self,
            Self::RsiAbove
                | Self::RsiBelow
                | Self::VolSpike
                | Self::EmaCross
                | Self::StFlip
                | Self::Turn
        )
    }
    /// Event kinds whose event lies in the candles that exist when the alert is made: it does
    /// not count.
    const fn skips_the_past(self) -> bool {
        matches!(
            self,
            Self::VolSpike | Self::EmaCross | Self::StFlip | Self::Turn
        )
    }
}

/// An alert on a price or indicator/move condition
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Alert {
    /// Pair the alert belongs to (`"BTCUSDT"`)
    pub symbol: String,
    /// Condition kind
    #[serde(default)]
    pub kind: AlertKind,
    /// Price alert: target price; RSI alert: threshold (70/30); `MovePct`: percentage (e.g. 1.5)
    pub price: f64,
    /// Direction for a price alert: `true` above the target, `false` below
    #[serde(default)]
    pub above: bool,
    /// The alert has triggered; passive until re-armed
    #[serde(default)]
    pub triggered: bool,
    /// Timeframe on which an RSI alert is evaluated (`TIMEFRAMES` index). Missing in old
    /// records: then the chart timeframe is used on the selected symbol, 1m on the others.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tf: Option<usize>,
    /// Price alert created before the price was known; the direction is set on the first price
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub needs_direction: bool,
    /// Fire again on every new occurrence instead of once
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub repeat: bool,
    /// Unix time (ms) after which the alert is dropped; `None` = never
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires: Option<i64>,
    /// Open time of the candle or unit of the last occurrence reported
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_event: Option<i64>,
    /// The price-based chart of a `Turn` alert
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chart: Option<ChartMode>,
}

/// Options that follow an alert condition: `repeat` and a lifetime such as `30m`, `2h`, `3d`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AlertOptions {
    /// Fire again on every new occurrence instead of once
    pub repeat: bool,
    /// Lifetime of the alert in milliseconds; `None` = until it is deleted
    pub lifetime_ms: Option<i64>,
}

// ----------------------------------------------------------------------------
impl Alert {
    /// Timeframe tag in the alert description: `"(1m)"`; empty if the timeframe is missing or
    /// invalid.
    fn tf_tag(&self) -> String {
        self.tf
            .and_then(|i| TIMEFRAMES.get(i))
            .map_or_else(String::new, |tf| format!("({})", tf.label))
    }
    /// Parses the alert kind and target from user text:
    /// `"62000"`, `"rsi>70"`, `"rsi<30"`, `"%1.5"` / `"1.5%"`.
    #[must_use]
    pub fn parse_spec(raw: &str) -> Option<(AlertKind, f64)> {
        let s = raw.trim().replace([',', ' '], "");
        let low = s.to_lowercase();
        if let Some(rest) = low
            .strip_prefix("rsi>=")
            .or_else(|| low.strip_prefix("rsi>"))
        {
            let v: f64 = rest.parse().ok()?;
            return (v > 0.0 && v <= 100.0).then_some((AlertKind::RsiAbove, v));
        }
        if let Some(rest) = low
            .strip_prefix("rsi<=")
            .or_else(|| low.strip_prefix("rsi<"))
        {
            let v: f64 = rest.parse().ok()?;
            return (0.0..100.0)
                .contains(&v)
                .then_some((AlertKind::RsiBelow, v));
        }
        if let Some(rest) = low.strip_prefix('%').or_else(|| low.strip_suffix('%')) {
            let v: f64 = rest.parse().ok()?;
            return (v > 0.0 && v <= 100.0).then_some((AlertKind::MovePct, v));
        }
        if let Some(rest) = low
            .strip_prefix("vol>=")
            .or_else(|| low.strip_prefix("vol>"))
        {
            let v: f64 = rest.parse().ok()?;
            return (v > 0.0 && v.is_finite()).then_some((AlertKind::VolSpike, v));
        }
        match low.as_str() {
            "turn" => return Some((AlertKind::Turn, 0.0)),
            "emacross" | "xema" => return Some((AlertKind::EmaCross, 0.0)),
            "stflip" | "supertrend" => return Some((AlertKind::StFlip, 0.0)),
            _ => {}
        }
        let v: f64 = low.parse().ok()?;
        (v > 0.0 && v.is_finite()).then_some((AlertKind::Price, v))
    }
    /// Reads an alert with its options: the condition first, then any of `repeat`, `once` and
    /// a lifetime (`30m`, `2h`, `3d`). The condition may contain spaces (`RSI < 25`); the
    /// kinds without a number (`turn`, `emacross`, `stflip`) and the volume spike (`vol>3`)
    /// are read by [`Self::parse_spec`] too.
    ///
    /// # Examples
    ///
    /// ```
    /// use chartui::app::{Alert, AlertKind, AlertOptions};
    /// let (kind, level, options) = Alert::parse("65000 2h repeat").unwrap();
    /// assert_eq!(kind, AlertKind::Price);
    /// assert_eq!(level, 65000.0);
    /// assert!(options.repeat);
    /// assert_eq!(options.lifetime_ms, Some(7_200_000));
    /// assert_eq!(Alert::parse("RSI < 25 once").unwrap().0, AlertKind::RsiBelow);
    /// assert_eq!(Alert::parse("turn").unwrap().0, AlertKind::Turn);
    /// assert_eq!(Alert::parse("vol>3").unwrap().0, AlertKind::VolSpike);
    /// assert_eq!(Alert::parse("emacross").unwrap().0, AlertKind::EmaCross);
    /// assert!(Alert::parse("65000 soon").is_none());
    /// ```
    #[must_use]
    pub fn parse(text: &str) -> Option<(AlertKind, f64, AlertOptions)> {
        // The words up to the first option are the condition
        let mut words = text.split_whitespace().peekable();
        let mut spec = String::new();
        while let Some(word) = words.next_if(|w| !is_option(w)) {
            spec.push_str(word);
        }
        let (kind, value) = Self::parse_spec(&spec)?;
        let mut options = AlertOptions::default();
        for word in words {
            match word.to_ascii_lowercase().as_str() {
                "repeat" => options.repeat = true,
                "once" => options.repeat = false,
                _ => options.lifetime_ms = Some(lifetime_ms(word)?),
            }
        }
        Some((kind, value, options))
    }
    /// Human-readable description of the alert (`"61,200.5 ▲ above"`, `"RSI > 70"`).
    #[must_use]
    pub fn describe(&self, decimals: usize) -> String {
        let text = match self.kind {
            AlertKind::Price => {
                let dir = if self.needs_direction {
                    "?"
                } else if self.above {
                    t!("▲ above")
                } else {
                    t!("▼ below")
                };
                format!("{} {dir}", fmt_price(self.price, decimals))
            }
            AlertKind::RsiAbove => format!("RSI{} > {:.0}", self.tf_tag(), self.price),
            AlertKind::RsiBelow => format!("RSI{} < {:.0}", self.tf_tag(), self.price),
            AlertKind::MovePct => t!("1m ±{:.2}%", self.price),
            AlertKind::VolSpike => format!("Vol{} > {}", self.tf_tag(), fmt_multiple(self.price)),
            AlertKind::EmaCross => t!("EMA{} cross", self.tf_tag()),
            AlertKind::StFlip => t!("Supertrend{} flip", self.tf_tag()),
            AlertKind::Turn => t!("{} turned", self.chart_name()),
        };
        if self.repeat {
            format!("{text} ({})", t!("repeat"))
        } else {
            text
        }
    }
    /// The chart a `Turn` alert watches: the one saved with it, Renko in an old record.
    fn chart_name(&self) -> &'static str {
        self.chart
            .and_then(ChartMode::price_chart)
            .unwrap_or(PriceChart::Renko)
            .label()
    }
}

/// A multiple as the interface writes it: `3` for a whole number, else its decimals.
fn fmt_multiple(v: f64) -> String {
    if v.fract() == 0.0 {
        format!("{v:.0}")
    } else {
        format!("{v}")
    }
}

/// Whether a word is one of the options rather than part of the condition.
fn is_option(word: &str) -> bool {
    matches!(word.to_ascii_lowercase().as_str(), "repeat" | "once") || lifetime_ms(word).is_some()
}

/// A lifetime written as a number and a unit (`s`, `m`, `h`, `d`, `w`), in milliseconds.
fn lifetime_ms(word: &str) -> Option<i64> {
    let (digits, unit) = word.split_at(word.len().saturating_sub(1));
    let n: i64 = digits.parse().ok()?;
    let ms = n.checked_mul(match unit.to_ascii_lowercase().as_str() {
        "s" => 1_000,
        "m" => 60_000,
        "h" => 3_600_000,
        "d" => 86_400_000,
        "w" => 7 * 86_400_000,
        _ => return None,
    })?;
    (ms > 0 && ms <= MAX_LIFETIME_MS).then_some(ms)
}

/// Indexes of the candles newer than `after` (an open time; `None` = every candle), newest
/// first and stopping at the first older one.
fn newest_after(candles: &[Candle], after: Option<i64>) -> impl Iterator<Item = usize> {
    (1..candles.len())
        .rev()
        .take_while(move |&i| after.is_none_or(|last| candles[i].open_time > last))
}

/// The newest EMA cross on the closed candles after `after`: the open time of the candle it
/// happened on and whether the fast EMA crossed above the slow one.
fn ema_cross(
    candles: &[Candle],
    fast: usize,
    slow: usize,
    after: Option<i64>,
) -> Option<(i64, bool)> {
    if candles.len() < 2 {
        return None;
    }
    let closes: Vec<f64> = candles.iter().map(|c| c.close).collect();
    let (f, s) = (ema(&closes, fast.max(1)), ema(&closes, slow.max(1)));
    newest_after(candles, after).find_map(|i| {
        let (f0, s0, f1, s1) = (f[i - 1]?, s[i - 1]?, f[i]?, s[i]?);
        let up = if f0 <= s0 && f1 > s1 {
            true
        } else if f0 >= s0 && f1 < s1 {
            false
        } else {
            return None;
        };
        Some((candles[i].open_time, up))
    })
}

/// The newest Supertrend flip on the closed candles after `after`: the open time of the candle
/// it happened on and whether it turned up.
fn supertrend_flip(
    candles: &[Candle],
    period: usize,
    mult: f64,
    after: Option<i64>,
) -> Option<(i64, bool)> {
    if candles.len() < 2 {
        return None;
    }
    let st = supertrend(candles, period, mult);
    newest_after(candles, after).find_map(|i| {
        let (before, now) = (st[i - 1]?, st[i]?);
        (before.bullish != now.bullish).then_some((candles[i].open_time, now.bullish))
    })
}

/// The newest closed candle after `after` whose volume is at least `multiple` times the mean of
/// the [`SPIKE_LOOKBACK`] candles before it: its open time and the multiple.
fn volume_spike(candles: &[Candle], multiple: f64, after: Option<i64>) -> Option<(i64, f64)> {
    newest_after(candles, after)
        .filter(|&i| i > SPIKE_LOOKBACK)
        .find_map(|i| {
            let mean: f64 = candles[i - SPIKE_LOOKBACK..i]
                .iter()
                .map(|c| c.volume)
                .filter(|v| v.is_finite() && *v > 0.0)
                .fold(0.0, |sum, v| sum + v)
                / SPIKE_LOOKBACK as f64;
            let ratio = candles[i].volume / mean;
            (mean > 0.0 && ratio.is_finite() && ratio >= multiple)
                .then_some((candles[i].open_time, ratio))
        })
}

/// The newest turn among the complete units after `after`: the open time of the unit that took
/// the other direction, and whether it rose. The newest unit is left out while `forming` is
/// set: a range bar or a volume bar in progress has no direction yet.
fn chart_turn(units: &[Candle], forming: bool, after: Option<i64>) -> Option<(i64, bool)> {
    let complete = units.len().checked_sub(usize::from(forming))?;
    newest_after(&units[..complete], after).find_map(|i| {
        let (before, now) = (&units[i - 1], &units[i]);
        let rose = |c: &Candle| c.close >= c.open;
        (rose(now) != rose(before)).then_some((now.open_time, rose(now)))
    })
}

/// Summary of a triggered alert as shown on screen and in the toast.
#[derive(Clone, Debug, PartialEq)]
pub struct AlertNotice {
    /// Pair name
    pub symbol: String,
    /// Short label
    pub label: String,
    /// How the condition was met (`"61,200.5 (rose above)"`)
    pub summary: String,
}

// ----------------------------------------------------------------------------
impl App {
    // ---- Alerts and Positions ------------------------------------------------

    /// The alerts for a pair, with their list indexes.
    pub fn alerts_for(&self, pair: &str) -> Vec<(usize, &Alert)> {
        self.alerts
            .iter()
            .enumerate()
            .filter(|(_, a)| a.symbol.eq_ignore_ascii_case(pair))
            .collect()
    }
    /// Adds a price alert for a pair; `false` if the target is invalid.
    pub fn add_alert(&mut self, pair: &str, target: f64) -> bool {
        self.add_alert_kind(pair, AlertKind::Price, target)
    }
    /// Adds an alert of the given kind for a pair; `false` if the target is invalid.
    pub fn add_alert_kind(&mut self, pair: &str, kind: AlertKind, target: f64) -> bool {
        self.add_alert_with(pair, kind, target, AlertOptions::default())
    }
    /// Adds an alert of the given kind and options for a pair; `false` if the kind needs a
    /// number and the target is invalid.
    pub fn add_alert_with(
        &mut self,
        pair: &str,
        kind: AlertKind,
        target: f64,
        options: AlertOptions,
    ) -> bool {
        if kind.has_value() && !is_pos_finite(target) {
            return false;
        }
        let index = self.symbol_index(pair);
        let cur_px = index.and_then(|i| self.tickers[i].ready().then_some(self.tickers[i].price));
        // A `Turn` alert watches the price-based chart on screen, or Renko on any other chart
        let chart = (kind == AlertKind::Turn).then(|| {
            ChartMode::price_chart(self.view.chart_mode)
                .unwrap_or(PriceChart::Renko)
                .mode()
        });
        // An event that lies in the candles loaded now does not count: the alert reports the
        // next one
        let last_event = if kind.skips_the_past() {
            index.and_then(|sym| self.newest_event_time(sym, self.timeframe, kind, chart))
        } else {
            None
        };
        self.alerts.push(Alert {
            symbol: pair.to_uppercase(),
            kind,
            price: target,
            above: cur_px.is_some_and(|px| target >= px),
            triggered: false,
            // Read on the chart timeframe it was created with; switching tabs or timeframes
            // does not change its meaning.
            tf: kind.on_timeframe().then_some(self.timeframe),
            // If the price is not known yet, no direction is assumed: it is set on the first
            // price, otherwise an alert placed below the market would misfire on the first tick.
            needs_direction: kind == AlertKind::Price && cur_px.is_none(),
            repeat: options.repeat,
            expires: options.lifetime_ms.map(|ms| now_ms() + ms),
            last_event,
            chart,
        });
        self.config_dirty = true;
        true
    }
    /// Open time of the candle or unit that the newest event of a kind would be dated by.
    fn newest_event_time(
        &self,
        sym: usize,
        tf: usize,
        kind: AlertKind,
        chart: Option<ChartMode>,
    ) -> Option<i64> {
        let all = self
            .series(sym, tf)
            .map_or(&[][..], |s| s.candles.as_slice());
        if kind == AlertKind::Turn {
            let chart = chart?.price_chart()?;
            let price = self
                .unit_size_for(sym, tf, chart)
                .map_or(1.0, super::UnitSize::get);
            let units = build_from(all, chart, price, self.anchor_start(sym, tf));
            return units.units.last().map(|u| u.open_time);
        }
        all.len()
            .checked_sub(2)
            .and_then(|at| all.get(at))
            .map(|c| c.open_time)
    }
    /// Removes the alert at index `idx`; `false` if out of range.
    pub fn remove_alert(&mut self, idx: usize) -> bool {
        if idx < self.alerts.len() {
            self.alerts.remove(idx);
            self.config_dirty = true;
            true
        } else {
            false
        }
    }
    /// Checks the alerts of a symbol against the newest price. Alerts whose lifetime is over
    /// are dropped. Called on every tick for every symbol.
    pub(super) fn check_alerts(&mut self, sym: usize, price: f64) {
        if !is_pos(price) || sym >= self.symbols.len() {
            return;
        }
        let now = now_ms();
        let before = self.alerts.len();
        self.alerts
            .retain(|a| a.expires.is_none_or(|until| until > now));
        if self.alerts.len() != before {
            self.config_dirty = true;
        }
        let pair = self.symbols[sym].pair.clone();
        let label = self.symbols[sym].label.clone();
        let mut notices = Vec::new();
        for (at, outcome) in self.evaluate_alerts(sym, price) {
            let summary = match outcome {
                // A price alert that was made before any price was known takes its direction now
                Outcome::Directed(above) => {
                    self.alerts[at].above = above;
                    self.alerts[at].needs_direction = false;
                    self.config_dirty = true;
                    None
                }
                // A repeating level alert is away from its level again
                Outcome::Rearmed(above) => {
                    self.alerts[at].triggered = false;
                    self.alerts[at].above = above;
                    self.config_dirty = true;
                    None
                }
                Outcome::Fired { summary, event } => {
                    self.alerts[at].triggered = true;
                    if let Some(event) = event {
                        self.alerts[at].last_event = Some(event);
                    }
                    Some(summary)
                }
            };
            if let Some(summary) = summary {
                notices.push(AlertNotice {
                    symbol: pair.clone(),
                    label: label.clone(),
                    summary,
                });
            }
        }
        if !notices.is_empty() {
            self.config_dirty = true;
            for n in notices {
                self.toast(Severity::Info, t!("ALERT {}/USDT {}", n.label, n.summary));
                self.pending_alerts.push(n);
            }
        }
    }
    /// Reads every waiting alert of a symbol on this tick. An indicator is computed once per
    /// timeframe, the first time an alert asks for it.
    fn evaluate_alerts(&self, sym: usize, price: f64) -> Vec<(usize, Outcome)> {
        // Old records (no timeframe) are read on the chart timeframe of the selected symbol
        // and on 1m elsewhere
        let legacy_tf = if sym == self.symbol {
            self.timeframe
        } else {
            TF_1M
        };
        let (mut rsi, mut crosses, mut flips, mut ratios, mut turns) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut out = Vec::new();
        for (at, a) in self.alerts.iter().enumerate() {
            if a.triggered && !a.repeat || !a.symbol.eq_ignore_ascii_case(&self.symbols[sym].pair) {
                continue;
            }
            // A replay shows candles of the past: an alert that reads them waits for the live ones
            if self.view.replay.is_some() && a.kind != AlertKind::Price {
                continue;
            }
            let tf = a.tf.unwrap_or(legacy_tf);
            let outcome = match a.kind {
                AlertKind::Price if a.needs_direction => Outcome::Directed(a.price >= price),
                AlertKind::Price => {
                    let hit = (a.above && price >= a.price) || (!a.above && price <= a.price);
                    // An alert that has fired waits (also with `repeat`) until the price leaves
                    // its level again
                    if a.triggered {
                        if hit {
                            continue;
                        }
                        Outcome::Rearmed(a.price > price)
                    } else if hit {
                        let dir = if a.above {
                            t!("rose above")
                        } else {
                            t!("fell below")
                        };
                        Outcome::Fired {
                            summary: format!(
                                "{} ({dir})",
                                fmt_price(a.price, self.symbols[sym].decimals)
                            ),
                            event: None,
                        }
                    } else {
                        continue;
                    }
                }
                AlertKind::RsiAbove | AlertKind::RsiBelow => {
                    let value = memo(&mut rsi, tf, || self.latest_rsi(sym, tf));
                    let above = a.kind == AlertKind::RsiAbove;
                    let hit =
                        value.is_some_and(|r| if above { r >= a.price } else { r <= a.price });
                    if a.triggered {
                        if hit {
                            continue;
                        }
                        Outcome::Rearmed(a.above)
                    } else if hit {
                        Outcome::Fired {
                            summary: format!(
                                "RSI{} {} {:.0}",
                                a.tf_tag(),
                                value.map_or("", |_| if above { ">=" } else { "<=" }),
                                a.price
                            ),
                            event: None,
                        }
                    } else {
                        continue;
                    }
                }
                AlertKind::MovePct => match newer(a, self.move_from_open(sym, price, a.price)) {
                    Some((t, m)) => Outcome::Fired {
                        summary: t!("1m move {}", fmt_pct(m)),
                        event: Some(t),
                    },
                    None => continue,
                },
                AlertKind::VolSpike => {
                    let candles = self.closed_candles(sym, tf);
                    let ratio = memo(&mut ratios, tf, || {
                        volume_spike(candles, a.price, a.last_event)
                    });
                    match ratio {
                        Some((t, r)) => Outcome::Fired {
                            summary: t!("{} volume {}x", TIMEFRAMES[tf].label, fmt_multiple(r)),
                            event: Some(t),
                        },
                        None => continue,
                    }
                }
                AlertKind::EmaCross => {
                    let candles = self.closed_candles(sym, tf);
                    let cross = memo(&mut crosses, tf, || {
                        ema_cross(
                            candles,
                            self.indicators.ema.first().copied().unwrap_or(9),
                            self.indicators.ema.get(1).copied().unwrap_or(21),
                            a.last_event,
                        )
                    });
                    match cross {
                        Some((t, up)) => Outcome::Fired {
                            summary: t!("EMA{} crossed {}", a.tf_tag(), way(up)),
                            event: Some(t),
                        },
                        None => continue,
                    }
                }
                AlertKind::StFlip => {
                    let candles = self.closed_candles(sym, tf);
                    let flip = memo(&mut flips, tf, || {
                        supertrend_flip(
                            candles,
                            self.indicators.supertrend_period,
                            self.indicators.supertrend_mult,
                            a.last_event,
                        )
                    });
                    match flip {
                        Some((t, up)) => Outcome::Fired {
                            summary: t!("Supertrend{} turned {}", a.tf_tag(), way(up)),
                            event: Some(t),
                        },
                        None => continue,
                    }
                }
                AlertKind::Turn => {
                    let chart = a
                        .chart
                        .and_then(ChartMode::price_chart)
                        .unwrap_or(PriceChart::Renko);
                    let turned = memo(&mut turns, (tf, chart), || {
                        let price = self
                            .unit_size_for(sym, tf, chart)
                            .map_or(1.0, super::UnitSize::get);
                        let all = self
                            .series(sym, tf)
                            .map_or(&[][..], |s| s.candles.as_slice());
                        let built = build_from(all, chart, price, self.anchor_start(sym, tf));
                        let forming = newest_forming(&built, chart, price);
                        chart_turn(&built.units, forming, a.last_event)
                    });
                    match turned {
                        Some((t, up)) => Outcome::Fired {
                            summary: t!("{} turned {}", chart.label(), way(up)),
                            event: Some(t),
                        },
                        None => continue,
                    }
                }
            };
            out.push((at, outcome));
        }
        out
    }
    /// The move of the price from the open of the forming 1-minute candle, in percent, when
    /// it is at least `pct`; with the candle's open time.
    fn move_from_open(&self, sym: usize, price: f64, pct: f64) -> Option<(i64, f64)> {
        let c = self.series(sym, TF_1M)?.candles.last()?;
        let moved = (price - c.open) / c.open * 100.0;
        (c.open > 0.0 && moved.abs() >= pct).then_some((c.open_time, moved))
    }
    /// The candles of a series without its newest one, which is still forming under live data.
    fn closed_candles(&self, sym: usize, tf: usize) -> &[Candle] {
        let all = self
            .series(sym, tf)
            .map_or(&[][..], |s| s.candles.as_slice());
        &all[..all.len().saturating_sub(1)]
    }
    /// Latest RSI value for symbol `sym` on timeframe `tf`; `None` if there is no data or result.
    fn latest_rsi(&self, sym: usize, tf: usize) -> Option<f64> {
        let s = self.series(sym, tf)?;
        let closes: Vec<f64> = s.candles.iter().map(|c| c.close).collect();
        crate::indicators::rsi(&closes, self.indicators.rsi_period)
            .last()
            .and_then(|v| *v)
    }
}

/// `up` or `down`, in the language of the interface.
fn way(up: bool) -> &'static str {
    if up { t!("up") } else { t!("down") }
}

/// The event, unless the alert has reported it (or a newer one) already.
fn newer<T>(alert: &Alert, event: Option<(i64, T)>) -> Option<(i64, T)> {
    event.filter(|(t, _)| alert.last_event.is_none_or(|last| *t > last))
}

/// What became of an alert on a tick.
enum Outcome {
    /// The condition was met: how, and the candle or unit the event is dated by
    Fired {
        /// Text of the toast and the notification
        summary: String,
        /// Open time of the candle or unit of the event; `None` for a level
        event: Option<i64>,
    },
    /// A repeating level alert is away from its level again; for a price alert, the direction
    /// it watches from now on
    Rearmed(bool),
    /// A price alert made before any price was known takes its direction from this price
    Directed(bool),
}

/// The value cached for `key`, computed the first time it is asked for.
fn memo<K: Copy + PartialEq, V>(cache: &mut Vec<(K, V)>, key: K, compute: impl FnOnce() -> V) -> V
where
    V: Copy,
{
    if let Some((_, v)) = cache.iter().find(|(k, _)| *k == key) {
        return *v;
    }
    let v = compute();
    cache.push((key, v));
    v
}
