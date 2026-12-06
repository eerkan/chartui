# Architecture

> This file is part of the documentation set indexed in [docs/README.md](README.md). When you
> change anything it describes, update it in the same change; the checklist is in
> [AGENTS.md, "Keeping the documentation current"](../AGENTS.md#keeping-the-documentation-current).

chartui is one Rust package with two crates in it:

- the **library** (`src/lib.rs`, crate `chartui`): state, data, drawing and input. Everything here
  is independent of the terminal and of the clock, so it can be tested with sample data.
- the **binary** (`src/main.rs`): command line, terminal set-up, the event loop, exports and
  alert notifications. It is the only place that owns a real terminal.

The binary depends on the library; nothing in the library depends on the binary.

## The big picture

```text
                 Binance                       user files
   REST  ───────▶ binance.rs ◀──────┐         (~/.config/chartui/)
   WS    ───────▶ stream.rs         │              ▲          │
                    │               │          persist.rs   export.rs
                    │          runtime.rs            ▲          ▲
                    │      (threads, load plans)     │          │
                    ▼               │                │          │
              ┌─────────────────────┴────────────────┴──────────┴───┐
              │                     App  (state)                      │
              └───────┬───────────────────────────────┬───────────────┘
                      │ input::on_key / on_mouse      │ ui::draw
                      ▼                               ▼
                 Effect (export, quit, mouse)     HitAreas (click targets, chart geometry)
                      │                               │
                      └──────────── main.rs event loop ┘──── notify.rs
```

Three ideas shape the design:

1. **`App` is pure state.** The application state (`src/app/`) holds market data, the view, the
   modals and the user's drawings. It performs no network or file I/O and reads the clock only
   through `now_ms()`. Data comes in through plain methods, which is what the tests use.
2. **Drawing never changes state and never panics.** `ui::draw` takes `&App`, writes one frame
   and returns the areas that can be clicked. Any terminal size, any data state (including
   empty) must draw without a panic.
3. **Side effects leave the input layer as values.** Input returns an `Effect`; the event loop
   performs the effect only after the state lock has been released.

## Module map

Every source file is listed here. `tests/docs.rs` fails when a file is added or removed without
updating this map.

### Top level

| File | Responsibility |
| --- | --- |
| `src/lib.rs` | Crate root: public modules, `VERSION`, the attributes that forbid panics outside tests. |
| `src/main.rs` | Binary: command line, terminal set-up, settings, event loop, exports, alert notifications. |
| `src/binance.rs` | REST client (public and signed), klines, exchange catalog, tickers, read-only account endpoints, candle and trade helpers. |
| `src/stream.rs` | WebSocket stream: connect, reconnect, parse messages, feed them to the state (`handle_value`). |
| `src/runtime.rs` | Background threads and the load plan: which series needs which data and when (`State`, `spawn`, `history_loop`, `poll_loop`). |
| `src/config.rs` | `Config`: the settings file, its defaults, reading and applying it. |
| `src/cli.rs` | Command-line options (`CliOpts`, `parse_args`, `help_text`). |
| `src/persist.rs` | Safe reading and writing of user files: atomic saves, quarantine of broken files, environment variable helpers. |
| `src/export.rs` | CSV of the candles, HTML snapshot of a frame, PNG image of a frame, CSV of the paper journal. |
| `src/export/png.rs` | The PNG image of a drawn screen: every cell is drawn with the vector font, and the encoder needs no library (truecolour pixels, one deflate block of fixed Huffman codes, the CRC and Adler-32 checksums of the formats). |
| `src/export/font.rs` | The vector font of the PNG: letters, digits, punctuation, the Turkish letters, box drawing, block elements, braille and the symbols of the screen, drawn as strokes and shapes in a cell 8 by 16 units and rasterized with four samples to the edge of a pixel. |
| `src/notify.rs` | Remote alert notifications (Discord/Slack webhook, Telegram). |
| `src/paper.rs` | Paper trading simulator and its journal file. |
| `src/strategy.rs` | The on-the-fly backtest engine: 5 strategies, a fee and a slippage per side, the sides a strategy may take, the classic parameter sets of the sweep, performance metrics. |
| `src/sessions.rs` | Trading sessions: the three built-in ones and those of the settings (`SessionSetting`), the clocks (`Zone`: the machine's, UTC, New York and London with their daylight saving rules) and the UTC span of the session instance around a time (`Session::instance`). |
| `src/theme.rs` | Colour palettes for the six themes and colour depth detection. |
| `src/num.rs` | Private floating-point validation helpers. |
| `src/sample.rs` | Seeded sample market data; built only with the `dev` feature, for tests and the screenshot tool. |

### `src/app/`: state

| File | Responsibility |
| --- | --- |
| `src/app/mod.rs` | `App`: symbols, series, drawings, alerts, positions, toasts, paper account; `App::new()` is the empty state the tests start from. |
| `src/app/view.rs` | `View`: window, zoom, pan, modals (`Modal`), workspaces, price scale. |
| `src/app/replay.rs` | Bar replay: the series cut at the candle of the replay (every reader goes through `App::shown`), stepping, playing at a speed; the `:replay` command. |
| `src/app/market.rs` | Market data types: candles, series, order book, summaries, derived metrics; capacity constants. |
| `src/app/feed.rs` | Feeding live data into the state: price ticks, order book, candles, derived metrics. |
| `src/app/merge.rs` | The series a chart shows: merging candles into one column at the far end of zooming out, and the units of the price-based charts with their automatic size. |
| `src/app/units.rs` | Unit sizes of the price-based charts (automatic, fixed for a pair and timeframe, a multiple for a chart) and the remembered anchor of each series; the `:renko`, `:kagi`, `:rbars`, `:pf` and `:vbar` commands. |
| `src/app/daterange.rs` | Date range: parsing, planning a range onto a timeframe, formatting. |
| `src/app/timeframe.rs` | The nine timeframes and the candle countdown. |
| `src/app/format.rs` | Price, volume, date and duration formatting; date formats follow the interface language. |
| `src/app/enums.rs` | Named choices and their string forms: chart mode and the price-based charts, sub-pane, layout, side, severity. |
| `src/app/alerts.rs` | Alert kinds, the `:alert` syntax with the `repeat` and lifetime options, and trigger checks; event alerts are read on the closed candles or the completed units newer than the last one reported. |
| `src/app/backtest.rs` | Backtests over the series as shown: the merged candles or the units of a price-based chart, without the candle still forming; the costs and the sides come from `App::backtest`. |
| `src/app/position.rs` | Tracked position (R:R) and drawings: horizontal and trend lines. |
| `src/app/scanner.rs` | Market Scanner and Anomaly Radar data. |
| `src/app/symbol.rs` | Watched symbols: catalog, add/remove, search ranking. |
| `src/app/account.rs` | Read-only live account summary. |

### `src/chart/`: chart engine

| File | Responsibility |
| --- | --- |
| `src/chart/mod.rs` | Chart engine: candles, Heikin-Ashi, line, Renko bricks, Line Break columns, Kagi lines, scales, geometry (`ChartGeom`). |
| `src/chart/axis.rs` | Time axis: label selection by time for candles and by column for the price-based charts, clock formats. |
| `src/chart/canvas.rs` | Buffer building blocks: cell writing, clipping, block glyphs. |
| `src/chart/drawings.rs` | Drawings and markers: lines, levels, last price, ruler, crosshair, axes. |
| `src/chart/overlays.rs` | Layers on the price pane: volume profile, POC, Fibonacci, Ichimoku. |
| `src/chart/annotations.rs` | Sessions (the built-in ones and `App::sessions`), their high and low tags that never write over one another, market structure, liquidation clusters and the forced liquidation prints. |
| `src/chart/panes.rs` | Volume pane and sub-indicator panes (RSI, MACD, CVD, StochRSI, OI). |

### `src/indicators/`: pure functions

| File | Responsibility |
| --- | --- |
| `src/indicators/mod.rs` | Module root. |
| `src/indicators/ma.rs` | Moving averages, Bollinger Bands, Heikin-Ashi. |
| `src/indicators/bricks.rs` | Price-based charts: Renko, Line Break, Kagi, Point & Figure, range bar and volume bar units built forward from the raw candles. |
| `src/indicators/osc.rs` | RSI, MACD, ATR, StochRSI. |
| `src/indicators/trend.rs` | Supertrend, Ichimoku, and the cloud ahead of the newest candle (`ichimoku_forward`). |
| `src/indicators/volume.rs` | VWAP, CVD, volume profile. |
| `src/indicators/levels.rs` | Fibonacci retracements, liquidation clusters. |
| `src/indicators/events.rs` | Divergences, market structure (BOS/CHoCH), candle patterns. |
| `src/indicators/stats.rs` | Pearson correlation. |
| `src/indicators/config.rs` | Indicator parameters and their clamping into safe ranges. |

### `src/input/`: keyboard and mouse

| File | Responsibility |
| --- | --- |
| `src/input/mod.rs` | Dispatch: `on_key`, `on_key_with_geom`, the `Effect` enum, modal routing. |
| `src/input/mouse.rs` | `on_mouse`: clicks, wheel, dragging, ruler. |
| `src/input/command.rs` | Command palette (`:`): `execute_command`. |
| `src/input/dialogs.rs` | Keys that open windows, and the announcements of toggles. |
| `src/input/forms.rs` | Windows built around text and number forms (alert, position, paper, indicator settings). |
| `src/input/pickers.rs` | List-browsing windows (search, scanner, portfolio, backtest, radar, heatmap). |

### `src/ui/`: drawing

| File | Responsibility |
| --- | --- |
| `src/ui/mod.rs` | `draw`: screen layout and `HitAreas`; the "terminal too small" message (minimum 56×16). |
| `src/ui/layout.rs` | Drawing building blocks: lines, boxes, modals, dimming. |
| `src/ui/header.rs` | Header strip: symbol chips, price and 24-hour summary, connection status. |
| `src/ui/pane.rs` | One chart pane: chart, status line, legend. |
| `src/ui/panel.rs` | Side panel: order book, buy/sell pressure, trade tape. |
| `src/ui/footer.rs` | Bottom bar: shortcut hints, status line, command bar. |
| `src/ui/help.rs` | Help screen (`?`). |
| `src/ui/daterange.rs` | Date Range window (`d`). |
| `src/ui/search.rs` | Symbol Search / Add window (`/`). |
| `src/ui/scanner.rs` | Market Scanner window (`S`). |
| `src/ui/heatmap.rs` | Market Heatmap window (`H`). |
| `src/ui/correlation.rs` | Correlation matrix window (`K`). |
| `src/ui/backtest.rs` | Quick Backtest window (`B`). |
| `src/ui/paper.rs` | Paper Trading and Journal window (`J`). |
| `src/ui/portfolio.rs` | Portfolio Summary window (`O`). |
| `src/ui/position.rs` | Position / R:R Calculator window (`P`). |
| `src/ui/alert.rs` | Alerts window (`A`). |
| `src/ui/depth.rs` | Order Book Depth window (`E`). |
| `src/ui/funding.rs` | Funding History window (`N`). |
| `src/ui/radar.rs` | Anomaly Radar window (`R`). |
| `src/ui/exchanges.rs` | Multi-Exchange / Funding Arbitrage window (`X`). |
| `src/ui/ind_settings.rs` | Indicator Period Settings window (`I`). |

### `src/i18n/`: interface language

| File | Responsibility |
| --- | --- |
| `src/i18n/mod.rs` | `Lang`, the process-wide language, `tr`, `tr_in`, the `t!` macro and the run-time formatter. |
| `src/i18n/catalog.rs` | The translation table: `(English text, Turkish text)` pairs. |

See [I18N](I18N.md) for the model and its rules.

## Runtime model

### Threads

| Thread | Started by | Work |
| --- | --- | --- |
| main thread | `main.rs` | Terminal, event loop, drawing. |
| `chartui-ws` | `runtime::spawn` | `stream::ws_loop`: keeps the WebSocket up, parses messages, applies them to the state. |
| `chartui-history` | `runtime::spawn` | `history_loop`: REST history, the symbol catalog and the other timeframes of the MTF layout. |
| `chartui-poll` | `runtime::spawn` | `poll_loop`: periodic REST refreshes, the scanner, spot basis, 1-second trades. |
| `chartui-notify` | `main.rs` | One macOS desktop notification per triggered alert (`osascript`). |
| `chartui-webhook` | `notify.rs` | Remote notification per triggered alert, when a target is configured. |

All threads share one `Arc<State>`, which holds the `App` behind a mutex and the shared REST
client. The lock is held only for short spans: applying a message, handling a key, drawing a
frame. Network requests and file writes happen outside it.

### Event loop

`run` in `src/main.rs` is the only loop of the binary:

1. Wait until the next frame is due. After input, that is at most ~30 frames per second
   (`MIN_FRAME`, 33 ms); when idle, the loop wakes every 90 ms (`IDLE_POLL`) for live data.
2. Read every pending event into one batch and collapse consecutive mouse-motion events into the
   last one (`coalesce_motion`), so a moving mouse cannot starve the drawing.
3. Handle the batch: keys through `input::on_key_with_geom`, mouse through `input::on_mouse`.
   Both take the lock, change the state and return an `Effect` **with the lock released**.
4. Under one short lock, take the alert notices and the "settings changed" flags; then, without
   the lock, send the notifications and save `config.toml` / `paper.toml`.
5. Move a playing bar replay on when its next candle is due (`App::replay_tick`), draw one
   frame with `ui::draw` and keep the returned `HitAreas` for the next input.

### Data flow

- **Live:** `stream.rs` parses each WebSocket message and calls `handle_value(&mut app, value)`,
  which ends in the feeding methods of `src/app/feed.rs`. Not every stream arrives in every
  region; what is missing is filled in by REST.
- **History and refreshes:** `runtime.rs` decides which series needs data (`needs_load` and the
  load plan), calls `binance.rs`, and writes the result into the state. The first load brings
  `HISTORY_LEN` (600) candles; history that is paged in for backtests, the date range and
  endless scrolling goes up to `KLINE_CAP` (3,000). `poll_loop` wakes about once a second for
  the periodic refreshes.
- **Frozen range:** a series with a `range` shows a historical window. The live stream and the
  periodic refreshes skip it until the user returns to live data.
- **Bar replay:** `View::replay` holds the open time of a candle. `App::shown` cuts every
  series at that candle before anything reads it, so the chart, the indicators, the sub-pane and
  a price-based chart all show the same moment; the live price line and the candle countdown are
  not drawn. `src/app/replay.rs` steps and plays; the event loop calls `App::replay_tick` before
  each frame.
- **Price-based charts** (Renko, Line Break, Kagi, Point & Figure, range bars, volume bars):
  `App::shown` is the only place that knows about them. On these charts it returns the units
  built by `src/indicators/bricks.rs` from the raw candles instead of the candles themselves,
  each with the range of raw candles behind it; zooming, panning, the ruler, the indicators and
  the drawing work on that series unchanged. The window position counts units there, and
  nothing is merged: one column is one unit. Three things come together in `src/app/units.rs`:
  - *Size.* `unit_size` is the ATR of the series, read at the newest candle that opens on a
    four-hour boundary and rounded, so that it stays put while candles arrive or are trimmed
    from the front; `volume_target` is ten times the mean volume of a candle, read the same
    way. A fixed size for one pair and timeframe or a multiple for one chart replaces it
    (`UnitSizes`, saved in the settings).
  - *Anchor.* The units are built forward from a first candle. Its open time is remembered per
    pair and timeframe (`Anchors`) the first time a series is shown on a price-based chart, so
    that the units do not move while the series changes under them. When the anchor candle is
    trimmed from the series, the anchor moves to the first candle on a time boundary; a series
    with a remembered anchor keeps up to `KLINE_CAP` candles instead of `SERIES_CAP`. When the
    user reaches the first unit and older candles than the anchor are loaded, the anchor moves
    back to the earliest candle it can start at and the window keeps its time.
  - *Rebuild.* The units are rebuilt on every frame from the anchor forward; appending candles
    at the live end never changes a unit that exists.
- **Draw:** `ui::draw(frame, &app, &theme)` reads the state, draws and returns `HitAreas`: the
  clickable rectangles (`Hit`) and the chart geometry (`ChartGeom`) that key handling needs for
  zooming at the cursor.
- **Input:** `on_key_with_geom(app, key, plot_w, geom)` and `on_mouse(app, event, hits)` are the
  two entry points. They route by the open `Modal`, change the state and return an `Effect`:
  `None`, `Quit`, `Mouse(bool)`, `ExportCsv`, `ExportHtml`, `ExportPng` or `ExportPaperCsv`.

### Persistence

`Config::from_app` and `Config::apply_to` convert between the state and the settings file;
`PaperAccount` does the same for the paper journal. Files are written through `src/persist.rs`:
a temporary file first, then a rename. A file that cannot be parsed is moved to
`<name>.broken-<timestamp>` and the app starts with the defaults. See
[Configuration](CONFIGURATION.md).

The project was called tui-btc before, and what was set up under that name keeps working. The
user files live in `~/.config/chartui/`; a file of the former folder (`~/.config/tui-btc/`) is
copied into the new one the first time it is asked for (`persist::user_file`). Every environment
variable of the project is read through `persist::var` or `persist::var_os`, which fall back to
the variable of the former name (`TUI_BTC_...`) when the one of the new name (`CHARTUI_...`) is
not set; `notify::remote_targets` takes its reader as a parameter, so the tests need no
environment.

### Interface language

Text is written in English in the source and looked up at run time in the translation table; the
lookup follows one process-wide language. The model, the syntax and the rules are in
[I18N](I18N.md).

## Constants worth knowing

| Constant | Value | Meaning |
| --- | --- | --- |
| `MIN_W` / `MIN_H` | 56 / 16 | Smallest terminal the screens are drawn for; below it only a message is shown. |
| `HISTORY_LEN` | 600 | Candles of the first load of a series. |
| `KLINE_CAP` | 3,000 | Most candles a series holds when history is paged in (backtests, date range, scrolling). |
| `SERIES_CAP` | 720 | Candles a series keeps during normal live operation; a series whose anchor is remembered keeps up to `KLINE_CAP`. |
| `MIN_PITCH` / `MAX_PITCH` / `AUTO_PITCH` | 1 / 14 / 3 | Candle width ladder in columns and its default. |
| `WHEEL_STEP_MS` | 70 | Minimum time between two wheel zoom steps. |
| `ANCHOR_MS` | 4 hours | The units of a price-based chart are built forward from the first candle that opens on a multiple of this, until the anchor of the series is remembered; it is also the boundary the automatic unit size is read at. |
| `MAX_UNITS` | 20,000 | Most units (bricks, columns, Kagi moves, bars) built from one series; a size far too small stops here. |
| `PF_REVERSAL` | 3 boxes | The move against a Point & Figure column that starts the next one. |
| `MAX_ANCHORS` | 64 | Series whose anchor is remembered; the first entry makes room for a new one. |
| `SPIKE_LOOKBACK` | 20 candles | The closed candles behind a candle that a volume spike alert measures its volume against. |
| `MAX_LIFETIME_MS` | 366 days | The longest lifetime an alert can be given. |
| `SESSION_MAX_TF_MS` | 4 hours | The longest timeframe on which the session lines are drawn; behind that a candle outlasts a session. |
| `KUMO_SHIFT` | 26 periods | How far ahead of its candle the Ichimoku cloud lies; with the cloud on, the live end keeps room for it on the right (`future_cols`: 26 candles' worth, at most a quarter of the plot, gone once the window is scrolled back). |
| `SMALL_LIQ_USDT` / `BIG_LIQ_USDT` | 10,000 / 50,000 | Forced liquidations under the first are not marked on the chart; from the second on the marker carries its amount and the app shows a toast. |
| `IDLE_POLL` / `MIN_FRAME` | 90 ms / 33 ms | Event loop timings (see above). |
| Replay speeds | 1500 to 150 ms | Time between two candles while a bar replay plays (`SPEEDS` in `src/app/replay.rs`; it starts at 600 ms). The idle wake-up of the event loop is shorter than the quickest one, so a playing replay never waits for an event. |

## Invariants

- **No panic outside tests.** `unwrap`, `expect`, `panic!` and friends are denied by the lint set
  outside tests and examples; errors are `Option`/`Result`. The guarantee rests on the screen
  tests, which draw every state at every terminal size.
- **No `unsafe`.** `unsafe_code = "forbid"` in `Cargo.toml`.
- **No wide or emoji characters in anything the app writes** to the screen or to a file; they
  would break the column alignment of a terminal UI.
- **Never hold the state mutex while handling an `Effect`.** Exports and notifications need the
  state themselves; holding the lock caused a deadlock once.
- **No event-draining loop in front of the drawing.** Events are collected once per frame; a
  `while event::poll(..)` drain froze the screen under a moving mouse.
- **Account access is read-only.** Keys come from the environment only, and only signed GET
  endpoints for positions and balances exist. See [SECURITY.md](../SECURITY.md).
