# Commands

> This file is part of the documentation set indexed in [docs/README.md](README.md). When you
> change anything it describes, update it in the same change; the checklist is in
> [AGENTS.md, "Keeping the documentation current"](../AGENTS.md#keeping-the-documentation-current).

The complete reference of the command palette. The keyboard shortcuts of the main view are in
the [README](../README.md#-shortcuts).

## How the palette works

- `:` opens the command bar at the bottom of the screen; what you type is shown there.
- `Enter` runs the command, `Esc` closes the bar, `Backspace` on an empty bar closes it too.
- A command is a name followed by an optional argument: `:theme tokyo`.
- Names are case-insensitive (`:THEME tokyo` works). Most commands have a short alias.
- A command that needs an argument and gets none, or gets a value it does not know, answers
  with a red toast that lists the accepted values.

**Names, arguments and values are English in every interface language.** `:lang` switches the
language of the interface; it never translates the commands.

## Reference

"Toggle" commands turn something on or off and confirm the new state with a toast.

### Windows

| Command | Opens |
| --- | --- |
| `:scan`, `:scanner` | Market Scanner |
| `:heatmap` | Market Heatmap |
| `:corr`, `:correlation` | Correlation matrix |
| `:arb`, `:arbitrage`, `:exchanges` | Multi-Exchange / Funding Arbitrage |
| `:bt`, `:backtest` | Quick Backtest |
| `:paper`, `:journal` | Paper Trading and Journal |
| `:ind`, `:indicators`, `:settings` | Indicator Period Settings |
| `:portfolio`, `:port` | Portfolio Summary |
| `:depth` | Order Book Depth chart |
| `:date`, `:range` | Date Range window |
| `:funding` | Funding History and Market Breadth |
| `:radar` | Anomaly Radar |
| `:help` | Help screen |

### Symbol, timeframe, layout

| Command | Argument | Effect |
| --- | --- | --- |
| `:add` | a symbol, e.g. `:add ETH` | Adds the symbol to the watch list and selects it. |
| `:rm`, `:remove` | none, or a symbol: `:rm ETH` | Removes the given symbol; without an argument the selected one. |
| `:tf`, `:timeframe` | one of `1w`, `1d`, `4h`, `1h`, `30m`, `15m`, `5m`, `1m`, `1s`: `:tf 1d` | Switches the timeframe. |
| `:theme` | a theme id: `:theme tokyo` | Changes the theme. Ids: `binance`, `catppuccin`, `tokyo`, `amber`, `mono`, `light`. |
| `:layout`, `:split` | `:layout mtf` | Changes the layout: `1`, `2`, `4` or `mtf`. |
| `:mode` | chart type: `:mode ha` | `candles`, `ha` (Heikin-Ashi), `line`, `renko`, `lb` (Line Break), `kagi`, `pf` (Point & Figure), `range` (range bars) or `volume` (volume bars). A message names the new type and the size of its unit. |
| `:renko`, `:kagi`, `:rbars`, `:pf`, `:vbar` | none, a size, a multiple or `auto`: `:renko 250` | Shows that chart. A size (`:renko 250`, `:vbar 50000`) is kept for the selected pair and timeframe; a multiple of the automatic size (`:kagi 2x`) holds for the chart on every pair; `auto` returns to the automatic size. Without an argument the message says what the size is. `:pnf` and `:rb` work too. Line Break has no size. The legend marks a fixed size with `*` and a multiple with `(2x)`. |
| `:sub` | sub-pane: `:sub rsi` | `off`, `rsi`, `macd`, `cvd`, `stoch` or `oi` (open interest). |

### Overlays and scales

| Command | Effect |
| --- | --- |
| `:ichi`, `:ichimoku` | Toggle the Ichimoku cloud. |
| `:structure` | Toggle market structure marks (BOS/CHoCH and candle patterns). |
| `:sessions`, `:session` | Toggle the session lines: Asia, London and New York, and the sessions of the settings file. |
| `:liq`, `:liquidation` | Toggle the estimated liquidation bands and the forced liquidation prints. |
| `:st`, `:supertrend` | Toggle Supertrend + ATR. |
| `:div`, `:divergence` | Toggle the RSI/CVD divergence marks. |
| `:log`, `:logarithmic` | Toggle the logarithmic price axis. |
| `:percent`, `:pct` | Toggle the percent price axis. |

### Drawings, alerts, workspaces

| Command | Argument | Effect |
| --- | --- | --- |
| `:hline`, `:sr` | a price: `:hline 61000` | Adds a horizontal support/resistance line at that price (removes it when it exists). |
| `:clear`, `:clear-drawings` | none | Removes every drawing of the selected symbol. |
| `:alert` | a condition, then options: `:alert 65000`, `:alert rsi>70`, `:alert 1.5%`, `:alert vol>3 repeat`, `:alert turn 2h` | Adds an alert for the selected symbol: price, RSI threshold, 1-minute move, volume spike, EMA cross, Supertrend flip or the turn of a price-based chart. |
| `:ws`, `:workspace` | a slot from 1 to 4 | `:ws 2` loads workspace 2, `:ws save 2` saves the current view as workspace 2, `:ws reset 2` deletes the saved view and restores the built-in workspace. |

### Language, export, application

| Command | Argument | Effect |
| --- | --- | --- |
| `:lang`, `:language` | `en` or `tr`: `:lang tr` | Switches the interface language at once and saves the choice to the settings. The confirmation appears in the new language. |
| `:export` | `csv` (the default), `html` or `png`: `:export html`, `:export png` | Writes the visible candles as CSV, the current screen as a self-contained HTML file, or the current screen as a PNG image (16 by 32 pixels to a cell). |
| `:version` | none | Shows the version in a toast. |
| `:q`, `:quit`, `:exit` | none | Quits the application. |

### Bar replay

| Command | Argument | Effect |
| --- | --- | --- |
| `:replay` | none, a number of candles, or `off`: `:replay off` | Cuts the chart at a candle of the past and shows every indicator as it was at that moment. Without an argument the cut is at the candle at the left edge of the window; a number counts back from the newest candle (`:replay` followed by `100` starts a hundred candles back). `off` returns to live data. |

## Alerts in detail

The `:alert` argument decides the kind of alert. The same text is typed into the Alerts window
(`A`).

| Condition | Alert |
| --- | --- |
| a price, `65000` | Price alert; it triggers when the price crosses the level. The side it watches is taken from the current price, or from the first price that arrives. |
| `rsi>70`, `rsi<30` (also `>=`, `<=`) | RSI alert, watched on the timeframe that was active when it was created. |
| `1.5%` (also written `%1.5`) | A price move of at least 1.5% within a minute. |
| `vol>3` (also `>=`) | The newest closed candle of the chart timeframe has at least three times the average volume of the twenty candles before it. |
| `emacross` | The fast EMA crosses the slow one (the first two periods of the indicator settings) on a closed candle of the chart timeframe. |
| `stflip` | Supertrend changes direction on a closed candle of the chart timeframe, with the period and the multiplier of the indicator settings. |
| `turn` | The newest brick, line, column or bar of a price-based chart takes the other direction: the chart on screen when the alert is made, Renko on a candle chart. |

An event alert (`vol>`, `emacross`, `stflip`, `turn`) made after its event has already happened
on the chart waits for the next one. It is read on the closed candles or on the completed units,
so the same candle never reports twice.

Options follow the condition, in any order:

| Option | Meaning |
| --- | --- |
| `repeat` | The alert keeps firing: a level alert (price, RSI) again each time the price leaves its level and returns, an event alert on every candle or unit newer than the last one it reported. Without it the alert fires once and stays in the list as *triggered*. |
| a lifetime: `30m`, `2h`, `3d`, `1w` (also `s`) | The alert is dropped when the time is over; at most a year. |

Alerts are listed and removed in the Alerts window (`A`): `Enter` adds the condition typed on
the line, `d` deletes the selected alert while the line is empty (`Delete` always does). When one
triggers you get the terminal bell, a desktop notification on macOS and, when configured, a
remote message; see [Configuration](CONFIGURATION.md#environment-variables).

## Bar replay in detail

A replay holds the open time of a candle. The chart, the sub-pane, the indicators and a
price-based chart (Renko, Line Break, Kagi, Point & Figure, range bars, volume bars) read the
candles up to that one, in every pane of a multi-chart layout. The legend carries the `[REPLAY]`
badge, and the time axis names the candles left to play and the keys. In a replay:

- `←` and `→` step one candle back or on; a step on from the newest candle ends the replay.
- `Space` plays, a second press pauses. `{` and `}` make it slower and quicker, from `1500` down
  to `150` ms to a candle. While playing, the legend shows the speed in the place of the candle
  countdown.
- `Esc` ends the replay and stays in the application; `End` or `G` ends it and goes to the live
  end. `Shift+←` / `Shift+→` still change the timeframe; a new timeframe, symbol or date range
  ends the replay.
- `J` (paper trading) and `P` (tracked position) answer with a message instead of opening: they
  trade at the live price, which the replayed chart does not show.

The alerts that read candles (RSI, volume, EMA cross, Supertrend flip, the turn of a price-based
chart) wait until the replay is over; the candles of the past neither fire nor re-arm them. Price
alerts keep watching the live price.

## Workspaces in detail

Four workspace slots are bound to `F1`–`F4`; each has a built-in workspace (Scalping, Swing,
MTF 2×2, Quant) and can hold a view saved from the command palette. A saved view holds the timeframe, the
layout, the indicator switches, volume, the log scale, the percent axis, the book grouping and
the theme. `:ws 2` loads the saved view when there is one and the built-in workspace otherwise.

## Where the behaviour lives

The command names and their arguments are defined in `src/input/command.rs`. When a command is
added, removed or renamed there, update this page and the README in the same change:
`tests/docs.rs` runs every command example written in the documentation and fails on an unknown
command or an argument that is not accepted.
