//! Watched symbols: dictionary catalog, add/remove and search ranking.

use super::App;
use super::SymbolInfo;
use super::market::MarketMeta;
use super::market::OrderBook;
use super::market::Ticker;
use std::collections::VecDeque;

// ----------------------------------------------------------------------------
impl SymbolInfo {
    /// Creates a new symbol definition.
    ///
    /// # Examples
    ///
    /// ```
    /// let s = tui_btc::app::SymbolInfo::new("BTCUSDT", "BTC", 1);
    /// assert_eq!((s.pair.as_str(), s.decimals), ("BTCUSDT", 1));
    /// ```
    #[must_use]
    pub fn new(pair: impl Into<String>, label: impl Into<String>, decimals: usize) -> Self {
        Self {
            pair: pair.into(),
            label: label.into(),
            decimals,
        }
    }
    /// Builds a symbol definition from user input (`"sol"`, `"SOLUSDT"`, `"btc/usdt"`).
    pub fn from_input(raw: &str) -> Option<Self> {
        let clean: String = raw
            .trim()
            .to_uppercase()
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .collect();
        if clean.is_empty() || clean.len() > 20 {
            return None;
        }
        let pair = if clean.ends_with("USDT") && clean.len() > 4 {
            clean
        } else {
            format!("{clean}USDT")
        };
        let label = pair.strip_suffix("USDT").unwrap_or(&pair).to_string();
        if label.is_empty() {
            return None;
        }
        let decimals = fallback_catalog()
            .iter()
            .find(|s| s.pair == pair)
            .map_or(2, |s| s.decimals);
        Some(Self {
            pair,
            label,
            decimals,
        })
    }
}

/// Default symbols watched on startup (BTC, DOGE, ZEC).
#[must_use]
pub fn default_symbols() -> Vec<SymbolInfo> {
    vec![
        SymbolInfo::new("BTCUSDT", "BTC", 1),
        SymbolInfo::new("DOGEUSDT", "DOGE", 5),
        SymbolInfo::new("ZECUSDT", "ZEC", 2),
    ]
}

/// Built-in symbol list used when the catalog cannot be fetched from Binance (alphabetical).
pub fn fallback_catalog() -> Vec<SymbolInfo> {
    [
        ("BTCUSDT", "BTC", 1),
        ("ETHUSDT", "ETH", 2),
        ("SOLUSDT", "SOL", 2),
        ("BNBUSDT", "BNB", 2),
        ("XRPUSDT", "XRP", 4),
        ("DOGEUSDT", "DOGE", 5),
        ("ZECUSDT", "ZEC", 2),
        ("ADAUSDT", "ADA", 4),
        ("AVAXUSDT", "AVAX", 3),
        ("LINKUSDT", "LINK", 3),
        ("SUIUSDT", "SUI", 4),
        ("LTCUSDT", "LTC", 2),
        ("BCHUSDT", "BCH", 2),
        ("DOTUSDT", "DOT", 3),
        ("ARBUSDT", "ARB", 4),
        ("OPUSDT", "OP", 4),
        ("NEARUSDT", "NEAR", 3),
        ("APTUSDT", "APT", 3),
        ("TRXUSDT", "TRX", 5),
        ("TONUSDT", "TON", 4),
    ]
    .into_iter()
    .map(|(p, l, d)| SymbolInfo::new(p, l, d))
    .collect()
}

// ----------------------------------------------------------------------------
impl App {
    // ---- Symbol management ------------------------------------------------------

    /// Index of the pair name in `symbols` (case-insensitive).
    #[must_use]
    pub fn symbol_index(&self, pair: &str) -> Option<usize> {
        self.symbols
            .iter()
            .position(|s| s.pair.eq_ignore_ascii_case(pair))
    }
    /// Definition of the selected symbol.
    pub fn info(&self) -> &SymbolInfo {
        &self.symbols[self.symbol]
    }
    /// Definition of the symbol at index `i`.
    pub fn info_at(&self, i: usize) -> &SymbolInfo {
        &self.symbols[i]
    }
    /// Watched pair names, in list order.
    pub fn pairs(&self) -> Vec<String> {
        self.symbols.iter().map(|s| s.pair.clone()).collect()
    }
    /// Sets the searchable catalog and updates the labels/decimals of current symbols with the
    /// exchange's values. An empty list is ignored.
    pub fn set_catalog(&mut self, mut catalog: Vec<SymbolInfo>) {
        if catalog.is_empty() {
            return;
        }
        catalog.sort_by(|a, b| a.pair.cmp(&b.pair));
        for sym in &mut self.symbols {
            if let Some(found) = catalog.iter().find(|c| c.pair == sym.pair) {
                sym.decimals = found.decimals;
                sym.label = found.label.clone();
            }
        }
        self.catalog = catalog;
    }
    /// Adds the symbol if not in the list, otherwise selects it; returns the selected index.
    pub fn add_or_select_symbol(&mut self, mut info: SymbolInfo) -> usize {
        if let Some(i) = self.symbol_index(&info.pair) {
            self.set_symbol(i);
            return i;
        }
        if let Some(cat) = self
            .catalog
            .iter()
            .find(|c| c.pair.eq_ignore_ascii_case(&info.pair))
        {
            info = cat.clone();
        }
        let idx = self.symbols.len();
        self.symbols.push(info);
        self.tickers.push(Ticker::default());
        self.books.push(OrderBook::default());
        self.tape.push(VecDeque::new());
        self.meta.push(MarketMeta::default());
        self.liquidations.push(VecDeque::new());
        self.symbol = idx;
        self.generation += 1;
        self.sub_gen += 1;
        self.view.offset = 0;
        self.view.drag = None;
        self.view.ruler = None;
        self.pending_trend = None;
        self.config_dirty = true;
        idx
    }
    /// Removes the symbol at index `idx` from the list and returns the removed pair name. The
    /// last remaining symbol cannot be removed; returns `None` on an invalid index.
    pub fn remove_symbol(&mut self, idx: usize) -> Option<String> {
        if self.symbols.len() <= 1 || idx >= self.symbols.len() {
            return None;
        }
        let removed = self.symbols.remove(idx);
        self.tickers.remove(idx);
        self.books.remove(idx);
        self.tape.remove(idx);
        self.meta.remove(idx);
        self.liquidations.remove(idx);
        if self.symbol >= self.symbols.len() {
            self.symbol = self.symbols.len() - 1;
        } else if idx < self.symbol {
            self.symbol -= 1;
        }
        self.generation += 1;
        self.sub_gen += 1;
        self.view.offset = 0;
        self.view.drag = None;
        self.view.ruler = None;
        self.pending_trend = None;
        self.config_dirty = true;
        Some(removed.pair)
    }
    /// Searches the catalog; matches are ranked as exact, prefix and containment. With an empty
    /// query, symbols not in the list are returned.
    #[must_use]
    pub fn search_results(&self, query: &str) -> Vec<&SymbolInfo> {
        let q = query.trim().to_uppercase();
        let mut matches: Vec<(&SymbolInfo, u8)> = self
            .catalog
            .iter()
            .filter_map(|s| {
                if q.is_empty() {
                    let in_list = u8::from(self.symbol_index(&s.pair).is_none());
                    return Some((s, in_list));
                }
                if s.label == q || s.pair == q {
                    Some((s, 0))
                } else if s.label.starts_with(&q) || s.pair.starts_with(&q) {
                    Some((s, 1))
                } else if s.pair.contains(&q) || s.label.contains(&q) {
                    Some((s, 2))
                } else {
                    None
                }
            })
            .collect();
        matches.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.pair.cmp(&b.0.pair)));
        matches.into_iter().map(|(s, _)| s).collect()
    }
}
