# Configuration

> This file is part of the documentation set indexed in [docs/README.md](README.md). When you
> change anything it describes, update it in the same change; the checklist is in
> [AGENTS.md, "Keeping the documentation current"](../AGENTS.md#keeping-the-documentation-current).

chartui is configured in four places, in this order of precedence for one session: environment
variables that point elsewhere (file locations, colours, notifications), the command line, the
settings file and the built-in defaults.

## Files

| File | Content | Default location |
| --- | --- | --- |
| `config.toml` | Settings, watch list, drawings, alerts, tracked positions, saved workspaces | `~/.config/chartui/config.toml` |
| `paper.toml` | Paper trading account: balance, open positions and orders, journal | `~/.config/chartui/paper.toml` |

Both files are written by the application; you normally never edit them by hand.

- **Saving:** the file is written to a temporary file first and then renamed, so a half-written
  file never appears. A file is saved only when something changed during the session.
- **Broken file:** a `config.toml` or `paper.toml` that cannot be parsed is moved to
  `<name>.broken-<timestamp>` in the same directory, the app starts with the defaults and shows
  an error toast. When the broken file could not be moved (the directory is not writable),
  nothing is written to it in that session.
- **Missing fields** are read with their default values, so an old file keeps working.
- **Turning persistence off:** `CHARTUI_NO_CONFIG=1` or `--no-config` stops the app from reading
  or saving both files.
- **From the former name of the project:** it was called tui-btc before. While
  `~/.config/chartui/` has no `config.toml` (or `paper.toml`) and `~/.config/tui-btc/` has one,
  the file is copied there the first time the app looks for it; the old file stays where it is.
  When both places have the file, the one in `~/.config/chartui/` is used.

## Settings file

Top-level keys of `config.toml` with their defaults:

| Key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `symbols` | array of tables | BTC, DOGE, ZEC | The watch list. Each table has `pair`, `label` and `decimals`. |
| `active_symbol` | string | `"BTCUSDT"` | Symbol selected at start-up. |
| `timeframe` | string | `"1m"` | Timeframe at start-up. |
| `theme` | string | `"binance"` | One of the six themes. |
| `layout` | string | `"single"` | `single`, `split2`, `grid4` or `mtf4`. |
| `chart_mode` | string | `"candles"` | `candles`, `heikinashi`, `line`, `renko`, `linebreak`, `kagi`, `pointfigure`, `rangebars` or `volumebars`. |
| `log_scale` | bool | `false` | Logarithmic price axis. |
| `percent_scale` | bool | `false` | Price axis in percent of the first visible candle. |
| `lang` | string | `"en"` | Interface language: `"en"` or `"tr"`. |
| `show_volume` | bool | `true` | Volume pane. |
| `show_ma` | bool | `true` | Moving averages. |
| `show_ema` | bool | `false` | EMAs. |
| `show_bb` | bool | `false` | Bollinger Bands. |
| `show_vwap` | bool | `false` | Session VWAP. |
| `show_vpvr` | bool | `false` | Volume profile. |
| `show_fib` | bool | `false` | Automatic Fibonacci levels. |
| `show_supertrend` | bool | `false` | Supertrend + ATR. |
| `show_div` | bool | `false` | Divergence marks. |
| `show_ichimoku` | bool | `false` | Ichimoku cloud. |
| `show_structure` | bool | `false` | Market structure marks. |
| `show_sessions` | bool | `false` | Session lines. |
| `show_liq` | bool | `false` | Estimated liquidation bands. |
| `book_group` | integer | `0` | Order book grouping level, `0`–`4` for ×1, ×10, ×50, ×100, ×500. |
| `sub_pane` | string | `"none"` | `none`, `rsi`, `macd`, `cvd`, `stochrsi` or `oi`. |
| `panel` | bool | automatic | Side panel on or off. |
| `[unit_sizes.fixed]` | table | empty | Fixed unit size per pair, timeframe and chart, written by `:renko 250` and the other unit size commands: `"BTCUSDT:1h:renko" = 250.0`. |
| `[unit_sizes.multiples]` | table | empty | Multiple of the automatic unit size per chart, written by `:kagi 2x`: `kagi = 2.0`. |
| `[anchors]` | table | empty | Where the units of a price-based chart start, per pair and timeframe: `"BTCUSDT:1h" = 1795466400000`. At most 64 series; the application writes them. |
| `[backtest]` | table | not written | Costs and sides of the backtests: `fee_pct` (0.04) and `slippage_pct` (0.0) in percent per side, `direction` (`both`, `long` or `short`). Written by the `f`, `x` and `d` keys of the backtest window; left out while it holds the defaults. |
| `indicators` | table | see below | Indicator periods. |
| `custom_workspaces` | array of tables | empty | Views saved from the command palette; each table has a `slot` (1–4), a `name` and the view's settings. |
| `hlines` | array of tables | empty | Horizontal lines: `symbol`, `price`. |
| `trendlines` | array of tables | empty | Trend lines: `symbol`, `tf`, `t1`, `p1`, `t2`, `p2` (times in Unix milliseconds). |
| `alerts` | array of tables | empty | Alerts: `symbol`, `kind`, `price`, `repeat`, `expires` (when a lifetime was given) and the state of the alert. |
| `positions` | array of tables | empty | Tracked positions: `symbol`, `side`, `entry`, `qty`, `leverage`, `tp`, `sl`. |
| `[[sessions]]` | array of tables | empty | Sessions besides Asia, London and New York, drawn by `Z`: `name`, `start`, `end` and `zone`; see below. |

The enumeration values are written in lower case in the file (`"split2"`, `"tokyonight"`). On the
command line and in the command palette shorter spellings are accepted (`mtf`, `tokyo`).

The `[indicators]` table holds the periods the Indicator Period Settings window (`I`) edits:

| Key | Default | Indicator |
| --- | --- | --- |
| `ma` | `[7, 25, 99]` | Moving averages |
| `ema` | `[9, 21, 55]` | EMAs |
| `bb_period`, `bb_mult` | `20`, `2.0` | Bollinger Bands |
| `rsi_period` | `14` | RSI |
| `macd_fast`, `macd_slow`, `macd_signal` | `12`, `26`, `9` | MACD |
| `supertrend_period`, `supertrend_mult` | `10`, `3.0` | Supertrend |
| `atr_period` | `14` | ATR |

### Sessions

Asia (00:00-08:00 UTC), London (08:00-16:30) and New York (09:30-17:00) are always there when the
session lines are on (`Z` or `:sessions`, on timeframes up to 4h). London and New York keep their
own clocks, daylight saving included: New York opens at 14:30 UTC in winter and at 13:30 UTC in
summer, London at 08:00 and at 07:00. A session of the settings is written as a table, and is drawn
in the accent colour:

```toml
[[sessions]]
name = "IST"
start = "09:00"
end = "18:00"                 # the clock of this machine: the default zone

[[sessions]]
name = "CME"
start = "09:30"
end = "16:00"
zone = "newyork"              # local, utc, newyork or london
```

- `name` is 1 to 8 capital letters or digits; the high and low of the session are tagged with its
  first two (`CMEH`, `CMEL`).
- `start` and `end` are clock times (`"09:00"`); a session may run over midnight (`22:00` to
  `06:00`) and belongs to the day it opened.
- A table that is not valid (a name with other characters, `09:60`, a session without length) is
  left out, and the others are still drawn.
- The time axis of the chart is in local time.

The interface language is described in [I18N](I18N.md).

## Command line

```text
chartui [SYMBOL...] [OPTIONS]
```

Positional arguments are the symbols to watch (`chartui SOL BTC`). They are added to the watch
list and the first one is selected.

### Options

| Option | Values | Effect |
| --- | --- | --- |
| `-t`, `--tf` | a timeframe: `--tf 1d` | Starting timeframe. `--tf=1d` works too. |
| `--theme` | a theme id: `--theme tokyo` | Theme. |
| `--split` | `1`, `2`, `4` or `mtf`: `--split mtf` | Layout. |
| `--mode` | `candles`, `ha`, `line`, `renko`, `lb`, `kagi`, `pf`, `range` or `volume`: `--mode ha` | Chart type. |
| `--sub` | `off`, `rsi`, `macd`, `cvd`, `stoch` or `oi`: `--sub cvd` | Sub-indicator pane. |
| `--lang` | `en` or `tr`: `--lang tr` | Interface language for this session. |
| `--log` | none | Logarithmic price axis on. |
| `--percent` | none | Percent price axis on. |
| `--no-config` | none | Do not read or save the settings and the paper journal. |
| `-h`, `--help` | none | Print the help and exit. The help is written in the language of `--lang`. |
| `-V`, `--version` | none | Print the version and exit. |

Options win over the settings file for the session in which they are given. A setting that is
only given on the command line is written to the file when something else triggers a save during
that session; on a plain start-and-quit the file is left as it is.

An unknown option or an unknown value stops the app before the terminal is touched: the error is
printed in the language of `--lang` and the exit code is 2.

## Environment variables

| Variable | Meaning |
| --- | --- |
| `CHARTUI_CONFIG` | Path of the settings file instead of `~/.config/chartui/config.toml`. |
| `CHARTUI_NO_CONFIG` | `1`, `true` or `yes`: do not read or save the settings and the paper journal (same as `--no-config`). |
| `CHARTUI_PAPER` | Path of the paper journal instead of `~/.config/chartui/paper.toml`. |
| `CHARTUI_COLOR` | Forces the colour depth: `truecolor` (also `24bit`, `rgb`) or `256` (also `indexed`). Without it the depth is detected from the terminal. |
| `CHARTUI_EXPORT_DIR` | Directory for the CSV exports instead of `~/Downloads`. |
| `CHARTUI_NO_NOTIFY` | `1`, `true` or `yes`: no terminal bell, no desktop notification, no remote message when an alert triggers. |
| `CHARTUI_API_KEY`, `CHARTUI_API_SECRET` | Connects a live Binance account **read-only**; see below. |
| `CHARTUI_WEBHOOK_URL` | Discord or Slack incoming webhook; the alert text is sent in the `content` and `text` fields. |
| `CHARTUI_TELEGRAM_TOKEN`, `CHARTUI_TELEGRAM_CHAT` | Telegram bot token and chat id; both are needed. |
| `BINANCE_FAPI_BASE`, `BINANCE_SPOT_BASE`, `BINANCE_FAPI_WS` | Custom REST and WebSocket endpoints (for tests or a proxy). |

The project was called tui-btc before, and a variable of that name is still read when the one of
the new name is not set: `TUI_BTC_CONFIG`, `TUI_BTC_NO_CONFIG`, `TUI_BTC_PAPER`, `TUI_BTC_COLOR`,
`TUI_BTC_EXPORT_DIR`, `TUI_BTC_NO_NOTIFY`, `TUI_BTC_API_KEY`, `TUI_BTC_API_SECRET`,
`TUI_BTC_WEBHOOK_URL`, `TUI_BTC_TELEGRAM_TOKEN` and `TUI_BTC_TELEGRAM_CHAT`.

Nothing is sent anywhere unless a notification target is configured: without these variables the
app only talks to Binance, Bybit and OKX for market data. The alert text contains the symbol and
the condition only.

### Live account (read-only)

```sh
export CHARTUI_API_KEY=...        # a key with read permission only
export CHARTUI_API_SECRET=...
chartui                           # O → "Live account (read-only)"
```

- Only two signed **GET** endpoints are ever called (`positionRisk` and `balance`); the app has
  no code path that sends an order.
- The keys are read from the environment only. They are never written to a file and never shown
  on screen or in an error message.
- On Binance, use a key with **"Read" permission and no trading permission**.
- The portfolio window refreshes the account at most once every 15 seconds while it is open.

The security policy is in [SECURITY.md](../SECURITY.md).

## Where the behaviour lives

The keys and their defaults are the `Config` struct in `src/config.rs`; the options are `src/cli.rs`.
`tests/docs.rs` checks that every variable the source reads is documented here or in the README,
and that every option of the `--help` output has a row above.
