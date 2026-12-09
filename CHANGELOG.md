# Changelog

All notable changes to chartui are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); the project does not yet promise
stability, so a new minor version can change behaviour. Entries that break what an earlier
version did are marked **Breaking**.

## [0.15.0] - 2026-12-06

### Added

- A Homebrew formula, `Formula/chartui.rb`, that installs the release on macOS and Linux:
  `brew install eerkan/chartui/chartui` takes it from the tap `eerkan/chartui`, as a prebuilt
  bottle on Apple Silicon and Linux. The project is published at https://github.com/eerkan/chartui.
- Screenshots of the app in the README, on BTC/USDT: the timeframes, the charts, the windows and
  the six themes. `scripts/screens.sh` draws them again from live data.
- A `Dockerfile` that builds the app as a container image, one static binary on an empty image:
  `docker build -t chartui .`, then `docker run -it --rm chartui`. A workflow publishes the image
  to GitHub Packages on every push to `main`: `docker run -it --rm ghcr.io/eerkan/chartui`. It
  copies the image to Docker Hub as well once the account is named in the settings of the
  repository.

### Changed

- **Breaking:** the project is called **chartui**; it was called tui-btc before. The command is
  `chartui`, the settings and the paper journal live in `~/.config/chartui/`, and the environment
  variables start with `CHARTUI_`.
- What was set up under the old name keeps working. On the first start `config.toml` and
  `paper.toml` are copied from `~/.config/tui-btc/` when `~/.config/chartui/` has no such file,
  and a variable of the old name (such as `TUI_BTC_API_KEY`) is still read when the one of the
  new name is not set.
- The exported files and the background threads are named after the new name.

## [0.14.0] - 2026-12-06

### Added

- **Bar replay.** `:replay` cuts the chart at a candle of the past; every indicator, the
  sub-pane and a price-based chart are read as they were at that moment. Without an argument
  the cut is at the candle at the left edge of the window; a number of candles counts back
  from the newest one, and `off` ends the replay. In a replay the plain arrow keys step one
  candle, `Space` plays and pauses, `{` and `}` make it slower and quicker, and `Esc` or `G`
  returns to live data. Paper trading and tracked positions are closed during a replay (they
  trade at the live price); the alerts that read candles wait, price alerts keep watching.
- **PNG screenshot.** `:export png` writes the current screen as a PNG image with 16 by 32
  pixels to a cell, drawn with a font of the application itself.
- **Point & Figure, range bars and volume bars** join Renko, Line Break and Kagi: `c` cycles
  through the nine chart types and `:mode` picks one (`pf`, `range`, `volume`).
- **A unit size of your own.** `:renko`, `:kagi`, `:rbars`, `:pf` and `:vbar` take a size (kept
  for the pair and the timeframe), a multiple of the automatic size (kept for the chart) or
  `auto`; the legend marks a fixed size with `*` and a multiple with `(2x)`. Both are saved to
  the settings.
- **More alerts.** A volume spike (`vol>`), an EMA cross (`emacross`), a Supertrend flip
  (`stflip`) and the turn of a price-based chart (`turn`); every alert takes `repeat` and a
  lifetime such as `2h`.
- **Liquidation prints.** The forced liquidations of the exchange are marked on the chart at
  their price, under `n` (`:liq`).
- **Backtests with costs and sides.** `f` and `x` set the fee and the slippage per side, `d`
  the sides (long and short, long only, short only), `s` sweeps the parameter sets of a
  strategy and `m` compares the five strategies side by side. The costs and the sides are
  saved.
- **Ichimoku ahead.** The cloud is shifted 26 periods forward; at the live end the chart keeps
  room for it.
- **Sessions on their own clocks.** Asia, London and New York are drawn with the daylight
  saving changes of New York and London, and further sessions come from the settings file.
  `Z` and `:sessions` toggle the lines.
- A continuous integration workflow: the four checks on macOS and Ubuntu, and a build with the
  tests on the oldest supported toolchain.

### Changed

- **Breaking:** the plain `←` and `→` keys pan the chart. The timeframe changes with
  `Shift+←` and `Shift+→`, and with `h`, `l` and `1`–`9` as before.
- The units of a price-based chart are built forward from a first candle that is remembered
  per pair and timeframe, so candles arriving at the front or being trimmed, and a restart,
  do not move the chart.
- A backtest runs over the series as shown, without the candle still forming.
- Event alerts are read on the closed candles and report every event once.

### Fixed

- The right side of the legend was cut off when a tracked position filled the row; it is shown
  whole or not at all.
- The marks of the market structure were clipped at the right edge of the plot; they are now
  drawn to the left of their candle.
- The help of `--sub` and the usage of `:sub` did not list every sub-pane.

## [0.13.0] - 2026-12-06

### Added

- **Price-based charts: Renko, Line Break and Kagi.** `c` cycles through Candles, Heikin-Ashi,
  Line, Renko, Line Break and Kagi; `:mode renko`, `:mode lb` and `:mode kagi` pick one directly,
  so does `--mode`, and the setting `chart_mode` keeps the choice (`"renko"`, `"linebreak"`,
  `"kagi"`). Renko and Line Break are drawn as solid columns, Kagi as lines joined by steps.
- The brick size and the Kagi reversal distance follow the series: they are its ATR, rounded to
  a round number, and stay put while candles arrive. The legend shows the size; a chart whose
  price has not moved enough yet says so instead of "loading data".
- The time axis of these charts labels every nth column and carries the date on the first column
  of each day. Panning, the ruler, the indicators and the drawings work on the units.

## [0.12.0] - 2026-12-05

### Changed

- **Breaking:** the default interface language is **English**. Turkish is still one command
  away: `:lang tr`, `--lang tr` or `lang = "tr"` in the settings. Text is now written in English
  in the source and translated from a table.
- **Breaking:** Turkish command names and values are gone. Command names, arguments and values
  are English in every interface language; the former Turkish spellings are unknown commands and
  unknown options.
- **Breaking:** inside the Date Range window the presets are `d`, `w`, `m` and `y` only.
- The whole project is English: comments, documentation, README, tests and scripts.
- A settings file that cannot be parsed is kept as `<name>.broken-<timestamp>` (the suffix used
  to be a Turkish word).
- The background thread that loads history is named after the application.

### Fixed

- Date Range window: long hints and long error messages were cut off at the right edge, in
  English and in Turkish. The window is wider, hints take the longest form that fits, the
  "switching timeframe" note has its own row and a long error wraps to a second line.
- Turkish interface: the `:lang` line of the help screen and the "position deleted" toasts were
  shown in English.

### Added

- Tests that keep the two languages whole: every text has a translation, no translation is
  unused, both languages carry the same placeholders, every screen is drawn in both languages
  and no text of the other language is left on a screen.
- A documentation set under `docs/` (configuration, commands, troubleshooting, architecture,
  development, testing, interface language), `AGENTS.md` with the rules for AI coding agents,
  and the usual files of a GitHub project: contributing guide, security policy, code of
  conduct, pull request and issue templates.
- Tests that keep the documentation in step with the code: a documented command must run, a
  documented variable, path and link must exist, every source and test file must be in its map,
  and the newest entry of this file must be the version of the package.

## [0.11.0] - 2026-12-05

### Added

- Two interface languages. `:lang` switches at once, `--lang` chooses on the command line, the
  `lang` setting remembers the choice; the help text of the command line and its errors follow
  the language. Dates, durations and large numbers are written in the format of the language.
- English command names next to the existing ones.

## [0.10.0] - 2026-12-05

### Fixed

- The time axis showed no labels when the chart was not in a date range (since 0.8.0).

### Added

- Zooming out beyond one-column candles now merges candles into aligned units and shows the
  factor in the legend as `[×N]`; a 1m chart can span up to two days without a timeframe change.
- Consecutive zoom steps keep the same anchor candle.
- Wheel zoom keeps at least 70 ms between two steps, so one trackpad sweep moves one step.

## [0.9.1] - 2026-12-05

### Fixed

- A phantom wick to price zero on the last candle: the exchange's trade stream sends placeholder
  trades with a price of zero now and then, and they were taken for real trades. They are
  ignored now at every entry point.

## [0.9.0] - 2026-12-05

### Added

- Percent price axis (`%`, `--percent`, `:percent`), independent of the logarithmic scale; both
  together show `LOG %`. The `:log` command was added with it.

## [0.8.0] - 2026-12-05

### Added

- Go to Date Range (`d`, `:date`): a frozen historical window with live return through `Space`.
- Zooming changes the width of a candle in columns, with the candle under the cursor kept in
  place.
- Price scale: zoom and pan of the price axis (`[SCALE ×N]` badge, `z` to fit).

## [0.7.0] - 2026-12-05

### Changed

- The source was split into modules by topic; no behaviour changed.
- User files are written atomically, and a broken file is kept aside instead of being
  overwritten.
- Paper trading profit and loss is net of entry and exit fees, and a loss is capped at the
  margin.
- RSI alerts remember the timeframe they were created on.
- Long pair names are shortened where they would break a table.

### Fixed

- Seventeen defects found in a review of the whole code base, with regression tests for them.

## [0.6.3] - 2026-12-04

### Fixed

- The screen froze while the mouse was moving. Events are now collected once per frame and
  consecutive mouse movements are collapsed.

## [0.6.2] - 2026-12-04

### Added

- The version is shown in the app: bottom bar, help screen and `:version`.

## [0.6.1] - 2026-12-04

### Changed

- Rust 2024 edition and a strict lint set: no `unsafe`, no panics outside tests, every public
  item documented.

### Fixed

- An export could deadlock the app: the event loop handled the export while holding the state.

## [0.6.0] - 2026-12-04

### Added

- Top Trader long/short ratio and taker buy/sell ratio.
- StochRSI and open-interest sub-panes.
- Order book depth chart, funding history and anomaly radar.
- Ichimoku, market structure, session lines and liquidation clusters.
- Backtest of five strategies side by side, with Sharpe.
- Paper position lines on the chart and a journal export.
- Saved workspaces (`:ws`), Telegram, Discord and Slack alerts.
- Read-only live account in the Portfolio window.

## [0.5.0] - 2026-12-03

### Added

- The baseline: nine timeframes, endless scrolling of history, symbol search, market scanner
  and heatmap, four layouts, four workspaces, candles / Heikin-Ashi / line, logarithmic scale,
  measuring ruler, moving averages, Bollinger Bands, VWAP, Supertrend, divergence, volume
  profile, automatic Fibonacci, horizontal and trend lines, RSI / MACD / CVD sub-panes,
  correlation matrix, indicator settings, multi-exchange arbitrage, order book grouping, paper
  trading, alerts, position calculator, portfolio summary, command palette, CSV and HTML
  export, six themes and a settings file.

Versions before 0.5.0 are not documented.
