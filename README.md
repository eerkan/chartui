# chartui

![chartui: a terminal user interface for trading](assets/logo.webp)

[![Rust](https://img.shields.io/badge/Rust-2024-DEA584?logo=rust&logoColor=white)](Cargo.toml)
[![Platform](https://img.shields.io/badge/platform-macOS%20%7C%20Linux-lightgrey)](https://github.com/eerkan/chartui)
[![Homebrew](https://img.shields.io/badge/Homebrew-eerkan%2Fchartui-FBB040?logo=homebrew&logoColor=white)](docs/DEVELOPMENT.md#homebrew-formula)
[![Languages](https://img.shields.io/badge/languages-English%20%7C%20Turkish-blue)](docs/I18N.md)

[🚀 Quick start](#-quick-start) · [✨ Features](#-features) · [📋 Shortcuts](#-shortcuts) · [🔑 Environment variables](#-environment-variables) · [🚧 Known limitations](#-known-limitations) · [📚 Documentation](#-documentation) · [🧰 Development](#-development)

[Documentation](docs/README.md) · [Contributing](CONTRIBUTING.md) · [Changelog](CHANGELOG.md) · [Security](SECURITY.md)

A live **Binance USDT-M Futures** quant analysis, backtesting and trade simulation suite for the
terminal. No API key is needed; whoever wants to can connect a real account **read-only**.

- 📈 **Charts** — candles, Heikin-Ashi, line, Renko, Line Break, Kagi, Point & Figure, range and
  volume bars; nine timeframes from `1w` to `1s`, endless history, a natural zoom, date ranges and
  a bar replay.
- 🧭 **Market intelligence** — live symbol search, market scanner and heatmap; funding, open
  interest, top trader and taker ratios, liquidation prints; funding arbitrage across Binance, Bybit
  and OKX.
- 🧪 **Testing a strategy** — a backtester with five strategies, a comparison matrix with Sharpe and
  a parameter sweep; `$10,000` paper trading with a trade journal; a position and R:R calculator.
- 🔔 **Alerts** — price, RSI, a sudden move, a volume spike, an EMA cross, a Supertrend flip;
  terminal bell, macOS notification, Telegram, Discord or Slack.
- 🎨 **Your setup** — six themes, four workspaces, several layouts, an English or Turkish interface
  and a command palette.

> [!WARNING]
> Not investment advice.

![chartui: the chart of BTC/USDT, the order book and the recent trades](assets/chart-main.webp)

The screen as the app opens it: BTC/USDT on `1m`, the nine timeframes in the top row, the order
book and the recent trades on the right. The pictures on this page are frames of the app, taken
from live data; a click on a small one opens it in full size.

## 🚀 Quick start

```sh
brew install eerkan/chartui/chartui               # with Homebrew, on macOS and Linux
chartui                                           # opens with the saved settings
chartui SOLUSDT --tf 1d --sub cvd                 # daily chart + CVD
chartui BTC --split mtf --theme tokyo             # the same coin as a 4h/1h/15m/1m MTF 2x2 view
chartui ETH -t 4h --log                           # -t = --tf; the --tf=4h form works too
chartui SOL --percent                             # price axis in percent of the window start
chartui --lang tr                                 # Turkish interface (English is the default)
cargo run --release                               # from a clone of the repository
docker run -it --rm ghcr.io/eerkan/chartui        # the published image, nothing to build
docker build -t chartui .                         # the same clone, as a container image
docker run -it --rm chartui                       # opens the image built here
```

Some streams do not arrive in every region; the app fills what is missing from REST. What to check
when a chart stays empty is in [docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md).

The image holds nothing but the application. The settings, the paper journal and the exports stay
inside the container unless a folder of the host is mounted over them, and the clock is UTC
without `TZ`; the commands are in [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md#docker-image). A
workflow publishes the image to GitHub Packages on every push to `main` that changes what goes
into it.

## ✨ Features

### 📈 Charts

![BTC/USDT on the 4h, 1h, 15m and 1m timeframes at once](assets/timeframes-mtf.webp)

BTC/USDT on four timeframes at once: the MTF layout, opened with `F3` (`w` changes the layout).

| `1` · `1w` | `2` · `1d` |
| --- | --- |
| ![BTC/USDT with weekly candles](assets/timeframe-1w.webp) | ![BTC/USDT with daily candles](assets/timeframe-1d.webp) |
| `3` · `4h` | `4` · `1h` |
| ![BTC/USDT with four-hour candles](assets/timeframe-4h.webp) | ![BTC/USDT with one-hour candles](assets/timeframe-1h.webp) |

The keys `1` to `9` choose the timeframe; the four here are the weekly, the daily, the four-hour
and the one-hour chart of BTC/USDT.

- **Advanced Chart:** **Ichimoku** cloud shifted 26 periods ahead + Tenkan/Kijun (`C`; at the
  live end the chart keeps room on the right for the cloud that lies ahead, never more than a
  quarter of the plot), automatic **market structure** —
  BOS/CHoCH and candle patterns (`Y`), **Asia / London / New York session** lines with the
  session high/low levels (`Z`, 4h and below), each on its own clock with its daylight saving, and
  further sessions defined in the settings file, **estimated liquidation clusters** by price
  (`n` — 10x / 25x / 50x / 100x).
- **Chart & Drawings:** Candles / **Heikin-Ashi** / **Line-Area** / **Renko** / **Line Break** /
  **Kagi** / **Point & Figure** / **Range bars** / **Volume bars** (`c`), **logarithmic** scale (`L`),
  **measuring ruler** (`m` or `Shift+drag`), **Volume Profile (VPVR + POC)** (`V`), **automatic
  Fibonacci** (`F`), persistent **Support/Resistance (`D`)** and **Trend Line (`T`)**.
- **Logarithmic and Percent Axis:** `L` turns on the logarithmic scale, `%` makes the price axis
  show percentages; both can be on at once (the axis corner then reads `LOG %`). On the percent
  axis the open of the first visible candle counts as 0%: the grid and the crosshair labels show
  the change from the window start (`+0.17%`), while the last price, alert and position labels stay
  in price. The number of decimals adapts to the range (1–4). The measuring ruler (`m`) already
  prints the percentage next to the price difference. The choice is saved to the settings and to
  the workspace presets (it starts with `--log`, `--percent`; the commands are `:log` and
  `:percent`).
- **Indicators:** `SMA` (`a`), `EMA` (`e`), `Bollinger` (`b`), session `VWAP` (`u`), `Supertrend`
  (`U`), volume (`v`) and the **RSI / MACD / CVD / StochRSI / OI** sub-pane (`i`).
- **9 Timeframes (`1`–`9`) & Endless History Scrolling:** `1w`, `1d`, `4h`, `1h`, `30m`, `15m`,
  `5m`, `1m`, `1s`; older candles load automatically as you scroll left (up to `3,000` candles).
  The weekly candle countdown counts days too (`2d 02:00`); day-and-longer steps on the time axis
  align to the week start (Monday).
- **Natural Zoom & Price Scale:** Zooming changes the number of columns a candle occupies (`1`–`14`)
  step by step; the window always fills the chart, with no blank column and no dead step. The
  mouse wheel keeps the candle under the cursor in place; `+` / `-` anchor on the last candle at
  the live edge and on the centre of the window in history, and the window never scrolls past the
  last candle. Beyond one-column candles, consecutive candles merge into hour-aligned units while
  zooming out (per column on 1m: `2, 3, 5, 8, 12, 20, 30, 60` candles; the legend shows `[×N]`):
  a 1m chart spans up to two days without changing the timeframe; zooming stops once the whole
  series fits on screen. Consecutive steps share the same anchor, and zooming in again returns to
  the window rather than the anchor. Fast wheel bursts such as a trackpad flick keep at least
  `70 ms` between two steps, so a single sweep never slams the zoom to an end. The wheel on the
  price axis (or `Shift+wheel` on the chart) zooms from the price under the cursor; the scale is
  panned by dragging the axis or with `PgUp` / `PgDn`, widened with `Shift+↑` / `↓` and fitted to
  the visible candles with `z` (`[SCALE ×N]` badge). It resets on a symbol or timeframe change and
  with `L`, and applies to the active pane only.
- **Go to Date Range (`d`, `:date`):** start and end are written in local time (`2024-03-10`,
  `10.03.2024 14:30`, `2024-03-10 09:00:15`; an empty end means now); inside the window `d` / `w`
  / `m` / `y` fill in the last day, the last week, the last month and the start of the year. The
  window tells in advance how many candles it will use to show the range; when the current
  timeframe cannot fit the range or would yield fewer than three candles, it switches to the
  finest timeframe that fits. History is fetched page by page from REST (up to
  `3,000` candles), the whole range is fitted on screen and shown with the `[RANGE]` badge. Live
  streaming and refreshing stop for that series; `Space` (or `End` / `G`) returns to live data,
  `r` fetches live data again.
- **Bar Replay (`:replay`):** the chart is cut at a candle of the past, and every indicator, the
  sub-pane and a price-based chart are read as they were at that moment. Without an argument the
  cut is at the candle at the left edge of the window; a number counts back from the newest
  candle. `←` / `→` step one candle, `Space` plays and pauses (`{` / `}` set the speed), `Esc`
  or `G` returns to live data. Paper trading and tracked positions are closed during a replay
  (they trade at the live price); the alerts that read candles wait, price alerts keep watching.

![Indicators on the 4h chart of BTC/USDT](assets/chart-indicators.webp)

Indicators on `4h`: Bollinger bands, EMA, VWAP and the MACD sub-pane (`b`, `e`, `u`, `i`).

![Ichimoku cloud and market structure on the 4h chart of BTC/USDT](assets/chart-ichimoku.webp)

The Ichimoku cloud, with room on the right for the part that lies ahead, and the market structure
(`C`, `Y`).

![Volume profile, Fibonacci levels and drawings on the 4h chart of BTC/USDT](assets/chart-drawings.webp)

Volume profile with the point of control, Fibonacci levels, a support line, a trend line and the
measuring ruler (`V`, `F`, `D`, `T`, `m`).

| Renko bricks (`c`) | Bar replay (`:replay`) |
| --- | --- |
| ![BTC/USDT as Renko bricks](assets/chart-renko.webp) | ![A bar replay of BTC/USDT in November](assets/chart-replay.webp) |

### 🧭 Market intelligence

![The market heatmap](assets/heatmap.webp)

The heatmap (`H`): the twenty most traded contracts, coloured by their change over 24 hours.

| Market Scanner (`S`) | Multi-exchange and funding arbitrage (`X`) |
| --- | --- |
| ![The market scanner with the biggest gainers](assets/scanner.webp) | ![Binance, Bybit and OKX side by side](assets/exchanges.webp) |

| Order Book Depth (`E`) | Funding History and Market Breadth (`N`) |
| --- | --- |
| ![The depth of the order book](assets/depth.webp) | ![The funding history and the market breadth](assets/funding.webp) |

- **Institutional Flow & Derivatives Intelligence:** **Top Trader Long/Short** and the **Taker
  Buy/Sell ratio** in the chart header; **StochRSI** and **OI history** in the sub-pane (`i`);
  **Order Book Depth Chart** (`E` — 500 levels, 10 bp band imbalance, `◆` wall markers); **Funding
  History & Market Breadth** (`N` — the last 30 periods, annual cost of the long side); an
  **Anomaly Radar** based on price speed (`R`).
- **Live symbol search (`/`) · Market Scanner (`S`) · Heatmap (`H`):** live search over 522+ USDT-M
  perpetual contracts, add/remove (`x`), **Gainers / Losers / Volume / Funding** scans and a
  colour-density **Heatmap** of the 20 highest-volume coins.
- **Futures & Order Book:** **Open Interest (OI)**, **Global Long/Short Ratio**, **Spot–Futures
  Basis**, the funding countdown; in the side panel **price grouping** (`,` / `.`, `×1..×500`),
  the **buy/sell pressure bar**, **wall highlighting (`◆`)**, whale trades (`■`) and `@forceOrder`
  liquidation tracking; with `n` on, every print is marked on the chart at its price: a red `▼`
  for a long position, a green `▲` for a short one, the amount next to a large one.
- **Multi-Exchange & Funding Arbitrage (`X`):** live perpetual futures prices of Binance, **Bybit**
  and **OKX**, the difference in basis points (`bp`), 8-hour funding, annualised `APR %` and the
  best arbitrage pair.

### 🧪 Trading

![The backtester on the 1h chart of BTC/USDT](assets/backtest.webp)

The backtester (`B`): a strategy over the candles on screen, with its equity curve and its last
trades.

| Five strategies side by side (`m`) | A tracked position (`P`) |
| --- | --- |
| ![The five strategies of the backtester in one table](assets/backtest-matrix.webp) | ![A long position on BTC/USDT with its entry, take-profit and stop-loss lines](assets/position.webp) |

- **Quant Analysis & Signal Engine:** **Supertrend + ATR(14)** (`U`), **RSI / CVD Divergence**
  marks (`M`), **Pearson correlation matrix** (`K`) and the **5-Strategy Instant Backtester** (`B` —
  EMA Cross, RSI Reversal, Bollinger Reversal, MACD Cross, Supertrend; net return, win rate,
  profit factor, max DD, **Sharpe**, the balance curve and, optionally, `▲`/`▼` signal arrows on
  the chart). `m` puts the five strategies side by side: the best net return is marked with `★`,
  `Enter` opens its details; `s` sweeps the classic parameter sets of the selected strategy. A
  backtest runs over the series as shown (the merged candles, or the bricks, lines, columns or
  bars of a price-based chart) without the candle still forming. `f` and `x` set the fee and the
  slippage per side, `d` the sides (`long + short`, `long only`, `short only`); they are saved.
- **Paper Trading & Trade Journal (`J`):** a `$10,000` virtual balance, market/limit long & short
  orders, automatic `TP`/`SL`/`LIQ` triggers on live prices, net PnL after entry and exit fees (a
  loss is capped at the margin), a journal of closed trades, win rate and the equity curve
  (`~/.config/chartui/paper.toml`). Open positions appear on the chart as `PENT`/`PTP`/`PSL`
  lines; `s` fills **3×ATR take-profit / 1.5×ATR stop-loss** with one key, `e` exports the journal
  as CSV (`~/Downloads`).
- **Position / R:R Calculator (`P`) & Portfolio Summary (`O`):** `ENT`/`TP`/`SL`/`LIQ` lines,
  live PnL / ROE %, the **R:R ratio**, the **suggested quantity (`a`)** for a risk (`$`) budget,
  an **automatic 1.5× ATR stop-loss suggestion (`s`)**, a summary of all positions (the list
  scrolls and shows `selected/total`; long pair names are shortened with `…`, the symbol column
  narrows on small terminals) and, when a key is set, the **live account** summary (wallet,
  unrealised PnL, open positions; `y` refreshes).

### 🎨 Alerts, commands and your setup

![The command palette](assets/command-palette.webp)

The command palette (`:`), with `:theme tokyo` typed in.

![The alerts window](assets/alerts.webp)

The alerts window (`A`): a price above, a volume spike, an EMA cross and the turn of a Renko
chart, each with its state.

- **Alerts (`A`):** price (`62000`), RSI (`rsi>70`, `rsi<30`), 1-minute sudden move (`1.5%`,
  also written `%1.5`), volume spike (`vol>3`), EMA cross (`emacross`), Supertrend flip
  (`stflip`) and the turn of a price-based chart (`turn`). Every alert takes `repeat` and a
  lifetime such as `2h` (`:alert 65000 repeat 2h`). RSI alerts remember the timeframe they were
  created on (`RSI(1m) > 70`) and are watched on it; a price alert created for a symbol whose
  price has not arrived yet takes its direction from the first price. When the list does not fit
  on screen the selection stays visible. When one triggers: terminal bell + macOS desktop
  notification and, when configured, a **Telegram / Discord / Slack** message.
- **Command Palette (`:`) & Export (`Ctrl+S`):** command names and values are English in every
  interface language: `:add`, `:rm` (`:remove`), `:tf` (`:timeframe`), `:theme`, `:layout`
  (`:split`), `:mode`, `:renko`, `:kagi`, `:rbars`, `:pf` (`:pnf`), `:vbar`, `:sub`, `:alert`,
  `:hline` (`:sr`), `:clear` (`:clear-drawings`), `:scan`
  (`:scanner`), `:heatmap`, `:corr` (`:correlation`), `:arb` (`:exchanges`), `:bt` (`:backtest`),
  `:paper` (`:journal`), `:ind` (`:settings`), `:ws` (`:workspace`; its `save` and `reset`
  forms take a slot), `:portfolio` (`:port`), `:depth`, `:funding`, `:radar`, `:ichi` (`:ichimoku`),
  `:structure`, `:sessions`, `:liq` (`:liquidation`), `:date` (`:range`), `:replay`, `:log` (`:logarithmic`),
  `:percent` (`:pct`), `:st` (`:supertrend`), `:div` (`:divergence`), `:lang` (`:language`),
  `:export csv`, `:export html`, `:export png`, `:version`, `:help`, `:q` (`:quit`, `:exit`).
  Values follow the
  same rule (`:mode candles`, `:sub off`). The complete reference is in [docs/COMMANDS.md](docs/COMMANDS.md).
- **Saved Workspaces (`F1`–`F4`) & Indicator Settings (`I`):** one key switches to the **Scalping
  (`F1`)**, **Swing (`F2`)**, **MTF 2×2 (`F3`)** or **Quant (`F4`)** workspace; `:ws save 2` saves
  the current view (timeframe, layout, indicators, volume, log scale, book grouping, theme) to
  that workspace, `:ws reset 2` brings the built-in workspace back; the in-app modal edits the
  SMA/EMA/BB/RSI/Supertrend periods live.
- **Multiple Layouts (`w`):** `1x1` (single), `1x2` (side by side), `2x2` (4 coins) and **`MTF`**
  (the selected coin's `4h / 1h / 15m / 1m` timeframes at once).
- **6 Themes (`t`) & Persistent Settings:** Binance Dark, Catppuccin, Tokyo Night, Bloomberg Amber,
  Monochrome, Light — all saved to `~/.config/chartui/config.toml`, together with the alerts, the
  tracked positions, the unit sizes and anchors, the backtest costs and any extra sessions; every
  key is described in [docs/CONFIGURATION.md](docs/CONFIGURATION.md).
- **Two Languages: English / Turkish:** `:lang tr` (or `:lang en`) switches the interface at once
  and saves the choice to the settings (`lang = "tr"`); at start-up the `--lang tr` option takes
  precedence over the settings file, and the `--help` text and the command-line errors are written
  in that language too. The default language is English. Date and duration formats follow the
  language: `13 Oct` and `2d 05:00` in English, `13.10` and `2g 05:00` in Turkish; clock labels
  (`14:30`) and numbers (`61,166.8`) are the same in both.

![The interface in Turkish](assets/interface-turkish.webp)

The same chart in Turkish (`:lang tr`); the command names stay English.

| Binance Dark | Catppuccin |
| --- | --- |
| ![The Binance Dark theme](assets/theme-binance.webp) | ![The Catppuccin theme](assets/theme-catppuccin.webp) |

| Tokyo Night | Bloomberg Amber |
| --- | --- |
| ![The Tokyo Night theme](assets/theme-tokyo.webp) | ![The Bloomberg Amber theme](assets/theme-amber.webp) |

| Monochrome | Light |
| --- | --- |
| ![The Monochrome theme](assets/theme-mono.webp) | ![The Light theme](assets/theme-light.webp) |

The six themes (`t`).

## 📋 Shortcuts

| Key | Action |
| --- | --- |
| `↑` / `↓` · `j` / `k` · `Tab` | Switch symbol |
| `/` · `x` · `S` · `H` | Search-add · remove · Market Scanner · Heatmap |
| `K` · `X` · `B` · `J` | Correlation matrix · multi-exchange arb · Backtester (`m`: table, `s`: sweep) · Paper Trading |
| `E` · `N` · `R` | Depth chart · funding history & market breadth · anomaly radar |
| `C` · `Y` · `Z` · `n` | Ichimoku · market structure (BOS/CHoCH) · sessions · liquidation clusters and prints |
| `Shift+←` / `Shift+→` · `h` / `l` · `1`–`9` | Timeframe: `1w 1d 4h 1h 30m 15m 5m 1m 1s` |
| `+` / `-` · `←` / `→` · `[` / `]` · `Space` | Zoom in / out · pan left-right (endless history) · follow live |
| `Wheel` · `Shift+↑` / `↓` · `PgUp` / `PgDn` · `z` | Time zoom (candle under the cursor fixed; the farthest candles merge) · price scale · pan · fit |
| `d` | Go to date range (inside the window `d` / `w` / `m` / `y`: last day, week, month, year start) |
| `:replay` | Bar replay: the chart cut at a candle of the past; in a replay `←` / `→` step, `Space` plays, `{` / `}` set the speed, `Esc` leaves it |
| `F1` – `F4` | Workspaces: Scalping / Swing / MTF 2×2 / Quant |
| `,` · `.` | Order book price grouping (`×1`, `×10`, `×50`, `×100`, `×500`) |
| `v` · `a` · `e` · `b` · `u` | Volume · SMA · EMA · Bollinger · VWAP |
| `U` · `M` · `I` | Supertrend + ATR · RSI/CVD Divergence · Indicator Settings |
| `i` · `V` · `F` | Sub-pane (RSI/MACD/CVD/StochRSI/OI) · VPVR+POC · Fibonacci |
| `D` · `T` · `Ctrl+D` | Support/resistance line · trend line · clear drawings |
| `c` · `L` · `%` · `m` | Chart type (Candles/HA/Line/Renko/LB/Kagi/P&F/Range/Volume) · log scale · percent axis · measuring ruler |
| `w` · `p` · `t` | Layout (1x1/1x2/2x2/MTF) · side panel · 6 themes |
| `A` · `P` · `O` | Alerts · Position/R:R (`1.5× ATR` SL) · Portfolio summary (`y`: refresh account) |
| `:` · `Ctrl+S` | Command palette (`:lang tr` switches the language) · export candles to CSV (`~/Downloads`); `:export html` and `:export png` save the screen |
| `f` · `r` · `?` · `q` | Mouse cursor · refresh · help · quit |

## 🔑 Environment variables

| Variable | Meaning |
| --- | --- |
| `CHARTUI_COLOR` | `truecolor` or `256` |
| `CHARTUI_CONFIG` / `CHARTUI_NO_CONFIG` | Custom settings path / turn settings off (`1`, `true`, `yes`) |
| `CHARTUI_PAPER` | Custom paper account file path (`~/.config/chartui/paper.toml`) |
| `CHARTUI_NO_NOTIFY` | When set (`1`, `true`, `yes`) the alert bell, macOS notifications and remote notifications are off |
| `CHARTUI_API_KEY` / `CHARTUI_API_SECRET` | Connects a live account **read-only** (see below) |
| `CHARTUI_WEBHOOK_URL` | Discord / Slack incoming webhook; the alert text is sent in the `content` and `text` fields |
| `CHARTUI_TELEGRAM_TOKEN` / `CHARTUI_TELEGRAM_CHAT` | Telegram bot and chat id (both are needed) |
| `CHARTUI_EXPORT_DIR` | CSV export directory (default `~/Downloads`) |
| `BINANCE_FAPI_BASE` / `BINANCE_SPOT_BASE` / `BINANCE_FAPI_WS` | Custom API/WS endpoints |

- **Notifications and network:** When no notification target is configured the app only connects to
  Binance; webhooks/Telegram come into play only when the related variables are set, and the alert
  text contains nothing beyond the symbol and the condition summary.
- **Former name:** The project was called tui-btc before: a variable of that name (such as
  `TUI_BTC_API_KEY`) is still read when the one of the new name is not set, and the settings are
  copied from `~/.config/tui-btc/` at the first start.
- **Settings files:** The settings and paper files are saved by writing a temporary file first and
  renaming it, so a half-written file never appears. A `config.toml` or `paper.toml` that cannot be
  read is moved to `<name>.broken-<timestamp>` in the same directory, the app opens with the
  defaults and says so with an error toast on screen. When the file is broken but could not be
  backed up (the directory is not writable), nothing is written to that file in this session.

### 🔒 Live account (read-only)

```sh
export CHARTUI_API_KEY=...        # a key with read permission only
export CHARTUI_API_SECRET=...
chartui                           # O → "Live account (read-only)"
```

- Only two signed **GET** endpoints are called: `/fapi/v3/positionRisk` and `/fapi/v3/balance`
  (`v2` on older servers). The app contains no code path that sends an order.
- Keys are read from the environment only; they are never written to the settings file and never
  shown on screen or in error messages (URL, signature). The portfolio window refreshes at most
  once every 15 s while it is open.
- On Binance, use a key with **"Read" permission and no trading permission**.

## 🚧 Known limitations

- **Liquidation clusters** are an estimate: the swing highs/lows of the recent past are marked
  with a volume weight and a maintenance margin of 0.5% is assumed; it is not real liquidation
  data. The **liquidation prints** are real: they come from the exchange's stream while the app
  runs, so there is none for the past, at most 40 per symbol are kept and those under 10,000 USDT
  are not drawn.
- The **anomaly radar** does not measure 24-hour volume change (rolling volume does not move
  within seconds); it relies on the price speed between two snapshots (≥ 0.5%/min). Before the
  first snapshot, the 24 most active coins are listed with a `–` speed column.
- **Sharpe** is per trade and scaled by `√n`; it is not annualised.
- The base of the **percent axis** is the open of the first visible candle: scrolling or zooming
  re-bases the percentages on the new window (not on the 24-hour change). In an extremely calm
  market, where the visible range is narrower than a hundred-thousandth of the base (0.001%),
  adjacent labels can round to the same value.
- The **price-based charts** (Renko, Line Break, Kagi, Point & Figure, range bars, volume bars)
  drop time: a column appears only when the price has moved enough, or the volume has piled up.
  The unit size is automatic by default: the ATR of the series, rounded to a round number (ten
  times the mean volume of a candle for volume bars). `:renko 250` fixes it for the pair and
  timeframe, `:kagi 2x` multiplies the automatic size for a chart, `auto` returns to it. The
  units are built forward from a first candle whose time is remembered per pair and timeframe,
  so neither new candles nor older candles that are loaded change a unit that exists; only when
  that candle falls out of the loaded history, or when you reach the first unit and older
  candles are loaded, is the chart built again from another first candle. The time between two
  columns is not the same, and indicators are computed over the units. The merged wide view ends
  when a price-based chart is chosen.
- The **merged wide view** (`[×N]`) exists on the 1m–4h timeframes only (the 1s series is short,
  day and week candles are wide enough already). Indicators, drawings and the time axis are
  computed over the merged candles: on a 1m chart with `[×5]`, MA7 looks at five-minute candles.
  Changing the timeframe ends the merge; the candle width stays.
- The **date range** view is a frozen window: even with the end set to "now", no new candle is
  added to the range and the live stream stops for that series; `Space` (or `r`) returns to live
  data. The `1s` timeframe is not used for history (the finest is `1m`). When the range changed the
  timeframe, the app stays on it; returning to live data does not change it back.
- **Live account** connection: the HMAC-SHA256 signature is verified against the official test
  vectors and against the real API only the invalid-key path was exercised (rejected, no leak).
  The position/balance response with a real key has not been tried in this development
  environment; the first time you connect, compare the values in the `O` window with the
  exchange's own screen.
- **Interface language** (`:lang`): the default is English and Turkish is a translation. Text
  stored in a series while data is loading (an error message) keeps the language it was written in
  until that series fetches again. Trading jargon such as `Win Rate`, `Profit Factor` and `Sharpe`
  stays English in both languages, and command names are never translated.

## 📚 Documentation

| Document | Content |
| --- | --- |
| [docs/README.md](docs/README.md) | Index of the documentation. |
| [docs/CONFIGURATION.md](docs/CONFIGURATION.md) | The settings file, every command-line option and environment variable, the read-only account. |
| [docs/COMMANDS.md](docs/COMMANDS.md) | The complete command palette. |
| [docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md) | What to check when something does not work. |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | The two crates, every source file, threads, event loop, data flow. |
| [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) | Building, the checks, developer tools, the Homebrew formula and the Docker image, code conventions. |
| [docs/TESTING.md](docs/TESTING.md) | The test layers, how to write a test, the live smoke test. |
| [docs/I18N.md](docs/I18N.md) | How the English/Turkish interface works and how to add a text. |

For contributing, security and the history of the project: [CONTRIBUTING.md](CONTRIBUTING.md),
[SECURITY.md](SECURITY.md), [CHANGELOG.md](CHANGELOG.md), [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md)
and [AGENTS.md](AGENTS.md), the rules for AI coding agents and the list that keeps this
documentation in step with the code.

## 🧰 Development

```sh
git clone https://github.com/eerkan/chartui.git      # the repository
cargo build --release                                # the binary
cargo fmt --all -- --check                           # format
cargo clippy --all-targets --all-features -- -D warnings
cargo test                                           # unit, integration, screen and doc tests
cargo install --path . --locked --force              # installs `chartui`
```

A Homebrew formula is in `Formula/chartui.rb`; how users install it and how to update it is in
[docs/DEVELOPMENT.md](docs/DEVELOPMENT.md#homebrew-formula). The `Dockerfile` at the root builds
the application as a container image; [how it is built, run and published](docs/DEVELOPMENT.md#docker-image)
is described on the same page.

The code is written in English, like everything else in the repository, in the Rust 2024 edition
with a strict lint set: no `unsafe`, no panics outside tests, every public item documented. The
interface texts go through one translation table. How to build, how to test and where things are
are described in [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md), [docs/TESTING.md](docs/TESTING.md)
and [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

### 🔬 Under the hood

The version appears in three places inside the app: the status row at the bottom (`Binance USDT-M
· vX.Y.Z`), the title of the help screen and the `:version` command. The value is taken from
`Cargo.toml` at compile time.

While events (keys, mouse) are pending the screen is redrawn at most ~30 times a second, ~11
times when idle. With the mouse cursor on, the screen keeps flowing during mouse movement.
