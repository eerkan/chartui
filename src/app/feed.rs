//! Live data feed: implementation of price ticks, order book, candles, and derived metrics.

use super::App;
use super::BIG_LIQ_USDT;
use super::enums::Severity;
use super::format::fmt_price;
use super::format::fmt_vol;
use super::market::Candle;
use super::market::DepthSnapshot;
use super::market::FundingPoint;
use super::market::KLINE_CAP;
use super::market::LIQ_CAP;
use super::market::Level;
use super::market::Liquidation;
use super::market::OiPoint;
use super::market::SERIES_CAP;
use super::market::TAPE_CAP;
use super::market::Ticker;
use super::now_ms;
use super::timeframe::TF_1S;
use super::timeframe::TIMEFRAMES;

use crate::binance::Trade;
use crate::num::{is_pos, is_pos_finite};
use crate::t;

// ----------------------------------------------------------------------------
impl App {
    /// Updates the symbol's 24h summary; preserves mark/funding fields, handles alerts and the
    /// paper account. Summaries with an invalid price are ignored: the previous value stays
    /// in place.
    pub fn apply_ticker(&mut self, i: usize, mut t: Ticker) {
        if i >= self.symbols.len() || !is_pos(t.price) {
            return;
        }
        let price = t.price;
        let pair = self.symbols[i].pair.clone();
        let old = &mut self.tickers[i];
        if old.ready() {
            t.tick = if t.price > old.price {
                1
            } else if t.price < old.price {
                -1
            } else {
                old.tick
            };
        }
        t.mark = old.mark;
        t.funding = old.funding;
        t.next_funding = old.next_funding;
        t.updated = now_ms();
        *old = t;
        self.data_ok();
        self.check_alerts(i, price);
        self.process_paper(&pair, price);
    }
    fn process_paper(&mut self, pair: &str, price: f64) {
        let evs = self.paper.on_price(pair, price);
        if !evs.is_empty() {
            self.paper_dirty = true;
            for msg in evs {
                self.toast(Severity::Info, msg);
            }
        }
    }
    /// Writes multi-exchange comparison data (Bybit, OKX); a side carrying `None` stays unchanged.
    pub fn set_exchanges(
        &mut self,
        i: usize,
        bybit: Option<(f64, Option<f64>)>,
        okx: Option<(f64, Option<f64>)>,
    ) {
        if let Some(m) = self.meta.get_mut(i) {
            if let Some((p, f)) = bybit {
                m.exchanges.bybit_price = Some(p);
                m.exchanges.bybit_funding = f;
            }
            if let Some((p, f)) = okx {
                m.exchanges.okx_price = Some(p);
                m.exchanges.okx_funding = f;
            }
            m.exchanges.updated = now_ms();
        }
    }
    /// Writes the mark price, funding rate, and next funding time.
    pub fn set_mark(
        &mut self,
        i: usize,
        mark: Option<f64>,
        funding: Option<f64>,
        next: Option<i64>,
    ) {
        if let Some(t) = self.tickers.get_mut(i) {
            t.mark = mark;
            t.funding = funding;
            t.next_funding = next;
        }
    }
    /// Writes the open interest; if there is no baseline yet, the first positive value becomes it.
    pub fn set_open_interest(&mut self, i: usize, oi: f64) {
        if let Some(m) = self.meta.get_mut(i) {
            if m.oi_baseline.is_none() && oi > 0.0 {
                m.oi_baseline = Some(oi);
            }
            m.open_interest = Some(oi);
            m.oi_updated = now_ms();
        }
    }
    /// Writes the long/short ratios.
    pub fn set_long_short(&mut self, i: usize, long_ratio: f64, short_ratio: f64, ls_ratio: f64) {
        if let Some(m) = self.meta.get_mut(i) {
            m.long_ratio = Some(long_ratio);
            m.short_ratio = Some(short_ratio);
            m.ls_ratio = Some(ls_ratio);
            m.ls_updated = now_ms();
        }
    }
    /// Writes the spot price.
    pub fn set_spot_price(&mut self, i: usize, spot: f64) {
        if let Some(m) = self.meta.get_mut(i) {
            m.spot_price = Some(spot);
            m.spot_updated = now_ms();
        }
    }
    /// OI history period corresponding to the active timeframe (Binance `openInterestHist` values)
    #[must_use]
    pub const fn oi_hist_period(&self) -> &'static str {
        match self.timeframe {
            0 | 1 => "1d",
            2 => "4h",
            3 => "1h",
            4 => "30m",
            5 => "15m",
            _ => "5m",
        }
    }
    /// Writes top-trader, taker, and history data; a part carrying `None` stays unchanged, empty
    /// history is ignored.
    pub fn set_extra_meta(
        &mut self,
        i: usize,
        top_ls: Option<(f64, f64)>,
        taker_bs: Option<(f64, f64, f64)>,
        oi_hist: Option<(&str, Vec<OiPoint>)>,
        funding_hist: Option<Vec<FundingPoint>>,
    ) {
        if let Some(m) = self.meta.get_mut(i) {
            if let Some((l, s)) = top_ls {
                m.top_long_ratio = Some(l);
                m.top_short_ratio = Some(s);
                m.extra_updated = now_ms();
            }
            if let Some((buy, sell, ratio)) = taker_bs {
                m.taker_buy_vol = Some(buy);
                m.taker_sell_vol = Some(sell);
                m.taker_buy_sell = Some(ratio);
                m.extra_updated = now_ms();
            }
            if let Some((period, hist)) = oi_hist {
                if !hist.is_empty() {
                    m.oi_hist = hist;
                    m.oi_hist_period = period.to_string();
                }
                m.hist_updated = now_ms();
            }
            if let Some(fh) = funding_hist {
                if !fh.is_empty() {
                    m.funding_hist = fh;
                }
                m.funding_hist_updated = now_ms();
            }
        }
    }
    /// Marks the last attempt time for the OI history (backoff interval on failure)
    pub fn mark_hist_attempt(&mut self, i: usize) {
        if let Some(m) = self.meta.get_mut(i) {
            m.hist_updated = now_ms();
            m.funding_hist_updated = now_ms();
        }
    }
    /// Depth chart snapshot. Levels are stored sorted by increasing price (Binance gives bids
    /// best-first; they are reversed here).
    pub fn set_depth_chart(&mut self, mut bids: Vec<Level>, mut asks: Vec<Level>) {
        bids.sort_by(|a, b| a.price.total_cmp(&b.price));
        asks.sort_by(|a, b| a.price.total_cmp(&b.price));
        self.depth_chart = DepthSnapshot {
            bids,
            asks,
            updated: now_ms(),
        };
        self.depth_requested = false;
    }
    /// Updates the symbol's best bid/ask levels from the stream.
    pub fn touch_book(&mut self, i: usize, bid: Level, ask: Level) {
        if let Some(b) = self.books.get_mut(i) {
            b.touch_best(bid, ask, now_ms());
        }
    }
    /// Replaces and sorts the symbol's entire order book.
    pub fn set_book(&mut self, i: usize, bids: Vec<Level>, asks: Vec<Level>) {
        if let Some(b) = self.books.get_mut(i) {
            b.set(bids, asks, now_ms());
        }
    }
    /// Applies an incoming candle to the matching series (appends a new one or updates the last).
    pub fn apply_kline(&mut self, sym: usize, tf: usize, c: Candle) {
        if sym >= self.symbols.len() || tf >= TIMEFRAMES.len() {
            return;
        }
        if self.series(sym, tf).is_some_and(|s| s.range.is_some()) {
            // A series showing a historical range is not mixed with live candles
            return;
        }
        // A series whose anchor is remembered keeps more candles, so that the anchor stays
        let pinned = self.anchors.get(&self.series_key(sym, tf));
        let keep = match pinned {
            Some(t)
                if sym == self.symbol
                    && tf == self.timeframe
                    && self.view.offset > 0
                    && self.view.chart_mode.price_chart().is_some()
                    && self
                        .series(sym, tf)
                        .is_some_and(|s| s.candles.first().is_some_and(|f| f.open_time >= t)) =>
            {
                self.right_edge_time()
            }
            _ => None,
        };
        let cap = if pinned.is_some() {
            KLINE_CAP
        } else {
            SERIES_CAP
        };
        let s = self.series_mut(sym, tf);
        crate::binance::apply_kline(s, c, cap);
        // The anchor candle fell off the series: the units start further ahead from now on
        if pinned.is_some_and(|t| s.candles.first().is_none_or(|f| f.open_time > t)) {
            self.anchor_trimmed(sym, tf, keep);
        }
    }
    /// Unconditionally adds a liquidation record to the list; shows a toast for large ones.
    pub fn push_liquidation(&mut self, i: usize, liq: &Liquidation) {
        if i >= self.symbols.len() {
            return;
        }
        let q = &mut self.liquidations[i];
        q.push_front(liq.clone());
        while q.len() > LIQ_CAP {
            q.pop_back();
        }
        if liq.quote_qty >= BIG_LIQ_USDT {
            let side = if liq.sell { "LONG" } else { "SHORT" };
            let label = self.symbols[i].label.clone();
            let dec = self.symbols[i].decimals;
            self.toast(
                Severity::Info,
                t!(
                    "LIQUIDATION {} {} {} @ {}",
                    label,
                    side,
                    fmt_vol(liq.quote_qty),
                    fmt_price(liq.price, dec)
                ),
            );
        }
    }
    /// Processes a single trade: tape, price summary, 1s candles, alerts, and the paper account.
    /// A record with an invalid price or quantity is written nowhere (defense beyond the parser).
    pub fn push_trade(&mut self, i: usize, t: Trade) {
        if i >= self.symbols.len() || !is_pos_finite(t.price) || !is_pos_finite(t.qty) {
            return;
        }
        let now = now_ms();
        {
            let tape = &mut self.tape[i];
            if tape.front().is_some_and(|f| t.id <= f.id) {
                return;
            }
            tape.push_front(t);
            if tape.len() > TAPE_CAP {
                tape.pop_back();
            }
        }
        let tk = &mut self.tickers[i];
        if tk.ready() {
            tk.tick = if t.price > tk.price {
                1
            } else if t.price < tk.price {
                -1
            } else {
                0
            };
            tk.price = t.price;
            if tk.open > 0.0 {
                tk.chg = t.price - tk.open;
                tk.chg_pct = tk.chg / tk.open * 100.0;
            }
            if t.price > tk.high {
                tk.high = t.price;
            }
            if t.price < tk.low || tk.low <= 0.0 {
                tk.low = t.price;
            }
            tk.base_vol += t.qty;
            tk.qvol += t.quote_qty;
            tk.trades += 1;
            tk.updated = now;
        }
        crate::binance::apply_trades(
            self.series_mut(i, TF_1S),
            std::slice::from_ref(&t),
            now,
            SERIES_CAP,
        );
        self.feed_price(i, t.price);
        self.check_alerts(i, t.price);
        let pair = self.symbols[i].pair.clone();
        self.process_paper(&pair, t.price);
    }
    /// Adds trades fetched over REST that are missing from the tape.
    pub fn merge_tape(&mut self, i: usize, trades: &[Trade]) {
        if i >= self.symbols.len() {
            return;
        }
        let tape = &mut self.tape[i];
        let newest = tape.front().map_or(0, |f| f.id);
        for t in trades.iter().rev() {
            if t.id > newest {
                tape.push_front(*t);
            }
        }
        while tape.len() > TAPE_CAP {
            tape.pop_back();
        }
    }
    /// Should the last price from the REST ticker be written into the candles? The REST response
    /// can lag seconds behind the last streamed trade (measured: 1-7 s); writing the price into
    /// the candles while fresh trades stream pulls the last candle and the close backward.
    /// Therefore candles are fed from REST only when there is no stream or the symbol has been
    /// tradeless for `stale_ms`.
    #[must_use]
    pub fn rest_feed_needed(&self, i: usize, stale_ms: i64) -> bool {
        if !self.ws_online {
            return true;
        }
        self.tape.get(i).is_none_or(|tape| {
            tape.front()
                .is_none_or(|t| self.server_now().saturating_sub(t.ts) > stale_ms)
        })
    }
    /// Live-updates the last candle of the symbol's loaded series with the trade price (except 1s).
    pub fn feed_price(&mut self, sym: usize, price: f64) {
        let Some(pair) = self.symbols.get(sym).map(|s| s.pair.clone()) else {
            return;
        };
        let now = now_ms();
        for ((p, tf), series) in &mut self.series {
            if p != &pair || *tf == TF_1S || !series.loaded || series.range.is_some() {
                continue;
            }
            crate::binance::update_last_candle(&mut series.candles, price, now, TIMEFRAMES[*tf].ms);
        }
    }
}
