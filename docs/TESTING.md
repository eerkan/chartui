# Testing

> This file is part of the documentation set indexed in [docs/README.md](README.md). When you
> change anything it describes, update it in the same change; the checklist is in
> [AGENTS.md, "Keeping the documentation current"](../AGENTS.md#keeping-the-documentation-current).

```sh
cargo test                                              # everything, also the screen tests
cargo test --all-features --no-fail-fast                # the same, without stopping at the first failure
cargo test --test input                                 # one integration test file
cargo test --test input plus_zooms_in                   # one test by name
cargo test --test binance live_ -- --ignored            # against the real Binance API (needs a network)
```

A plain `cargo test` needs no network: all data is sample data.

## Layers

| Layer | Where | Notes |
| --- | --- | --- |
| Doc tests | examples inside `///` comments in `src/` | Small, self-contained examples of public functions. |
| Unit tests with private access | `#[cfg(test)]` modules in `src/` | Only for code that cannot be reached through the public API: `src/num.rs`, the load planner in `src/runtime.rs`, `SignedError` and the REST candle row parser in `src/binance.rs`, the lock scope and event-loop helpers of `src/main.rs`. |
| Integration tests | `tests/<module>.rs` | The default place for a new test. They use only the public API of the library. |
| Screen tests | `tests/render.rs`, `tests/render_tr.rs` | Draw real frames into a test buffer. They need the `dev` feature. |
| Live smoke test | `scripts/smoke.py` | Drives the real binary in a pseudo terminal against the live exchange. |
| Documentation checks | `tests/docs.rs` | Keeps the documentation in step with the code. |

The package has a dev-dependency on itself with the `dev` feature, so a plain `cargo test` also
runs the screen tests; the feature never reaches a real build.

## Integration test files

| File | Covers |
| --- | --- |
| `tests/app.rs` | The state: series, feeds, alerts, positions, scanner, timeframes, ranges. |
| `tests/bricks.rs` | Renko, Line Break, Kagi, Point & Figure, range bar and volume bar units against hand-computed values, the anchor, stability under appended candles, the automatic unit size and the volume target. |
| `tests/binance.rs` | The REST client: URL building, signing against the official test vectors, parsing, error text. Holds the ignored live tests. |
| `tests/chart.rs` | The chart engine, geometry, the time axis, the drawing of the price-based charts and the range note. |
| `tests/cli.rs` | Command-line parsing, the help, errors in both languages. |
| `tests/config.rs` | The settings file: defaults, round trip, broken files; the copy of a file from the folder of the project's former name and the variables of that name. |
| `tests/docs.rs` | The documentation: commands, variables, paths and links must match the code. |
| `tests/export.rs` | CSV, HTML and PNG export. The PNG tests decode the image with an inflater, a CRC and the standard length and distance tables of their own, and check that every character the source can write has a glyph. |
| `tests/i18n.rs` | Integrity of the translation table, the run-time formatter, English-only outside the table. |
| `tests/indicators.rs` | Every indicator against hand-computed values. |
| `tests/input.rs` | Keys and mouse through `on_key` / `on_mouse`: zoom direction, bindings, modals, commands. |
| `tests/lang_switch.rs` | `:lang` and `--lang`. |
| `tests/merge.rs` | Merging candles when zooming out past one column. |
| `tests/notify.rs` | Remote notification targets and messages. |
| `tests/paper.rs` | Paper trading: orders, triggers, fees, the journal file. |
| `tests/price_charts.rs` | The application with a price-based chart: the shown units, the window in units, zooming without merging, keeping the place when the chart type or the unit size changes, the unit size commands and their settings, the remembered anchor when older candles are loaded or the anchor is trimmed. |
| `tests/render.rs` | Every screen state in English at every terminal size. |
| `tests/render_tr.rs` | The same screens in Turkish. |
| `tests/sample.rs` | The seeded sample data. |
| `tests/strategy.rs` | The backtest engine. |
| `tests/replay.rs` | The bar replay: the cut of the series, the start from the window or from a count, stepping, playing, older candles that arrive, the alerts that wait. |
| `tests/sessions.rs` | The session clocks: the daylight saving changes of New York and London on their Sundays, the opening and closing times of the built-in sessions and of the settings, sessions over midnight. |
| `tests/stream.rs` | WebSocket message parsing, including the placeholder trades of the exchange. |
| `tests/theme.rs` | Theme ids and palettes. |

Shared helpers live in `tests/common/`: `tests/common/mod.rs` (a temporary directory that removes
itself and a sample candle, included with `mod common;`) and `tests/common/render_states.rs`
(the screen states built from sample data, included with `#[path]` by both screen tests).

## The screen tests

`tests/common/render_states.rs` builds every screen the app has from seeded sample data: the
main view, each window, empty and error states, every layout, each price-based chart, a bar replay: 46 states
in total, each drawn at
168 terminal sizes. Both screen tests draw all of them:

- **No panic, no overflow** at every terminal size, from 0×0 up to 240×66. Every theme is drawn
  as well, on a few representative states.
- **Every click target stays inside the screen.**
- **Rows fill the frame** and contain no wide or control characters.
- **Each state shows the texts it is known for**, read from the translation table so that a
  missing entry fails instead of hiding.
- **No text of the other language** is left on a screen.

`tests/docs.rs` checks that the numbers written here stay true.

These tests are the base of the no-panic guarantee: the indexing and arithmetic lints are off on
purpose (they would flag about a thousand places), so a new drawing path must be added to the
state list to be covered.

## Rules for writing a test

1. **Public API first.** A test that can be written against `chartui::…` belongs in
   `tests/<module>.rs`. Leave a unit test in `src/` only when it needs a private item, and say
   why in a comment at the module.
2. **A regression test is shown failing first.** Before you fix a bug, write the test, run it and
   see it fail for the right reason; then fix and see it pass. A test that passed from the start
   proves nothing.
3. **Bindings are tested through the key path.** A test that calls `App::zoom` directly cannot
   see a swapped key. Send the key with `on_key` / `on_key_with_geom` and assert the *direction*
   of the effect (zoom in, not out).
4. **The language is process-wide.** Never call `set_lang` in a shared test file; see
   [I18N](I18N.md#testing).
5. **No network, no user files.** Use sample data and `TempDir`. Tests that need the real API are
   marked `#[ignore]` and named `live_…`.
6. **Cover the empty case.** When a drawing path gains an optional element, add a state where it
   is absent and assert that the rest still draws.

## The live smoke test

```sh
cargo build --release
python3 -I scripts/smoke.py                       # target/release/chartui, else the debug build
python3 -I scripts/smoke.py "$HOME/.cargo/bin/chartui"   # a specific binary, e.g. the installed one
```

The smoke test runs the real binary in a pseudo terminal (200×52), sends keys and mouse events,
rebuilds every frame and checks what it expects to see. It needs the network and takes about two
and a half minutes; it exits with code 0 when every check passes, 1 when a check fails and 2 on
its own time limit.

It always runs the app with `CHARTUI_NO_CONFIG=1`, with notifications off and without the
account and notification variables, so it never touches the user's settings or sends anything.
Exports go to a temporary directory.

Sections, in order: start-up and live data, mouse, keyboard, the bar replay, every window, zoom
and the date range, scales, the ghost-needle watch, exports, the sub-panes, window size, chart types,
language, exit and terminal clean-up.

Reading a failure:

| Symptom | Meaning |
| --- | --- |
| The chart measures 0 columns, the crosshair does not appear, or the status row shows `REST` or an unusually large `WS … ms` | The series was still loading when it was measured: the exchange or the network was slow. Look at the frame in the failure line and run again before suspecting the code. |
| Overlay badges are missing, `Ctrl+S` writes no file, depth or funding windows stay empty | No candle data arrived in that run. Same cause: check the network first. |
| A window's title or a toast text is not found | A text changed. Check the search string in the script against a real frame before anything else. |
| The ghost-needle check reports rows | Real: a price of zero reached the chart. |
| `[chart types]` finds no `[Renko …]`, `[Kagi …]`, `[P&F …]`, `[Range …]` or `[Volume …]` badge, or no unit count | The series was still loading, so no unit had formed; the checks accept the "No brick formed yet" (or "No column", "No bar") message instead. Look at the legend line in the failure output. |

A new smoke check is trusted only after it has been seen failing on a build without the fix.

## Visual review

A test buffer cannot tell whether a screen looks right. For every change that draws something:

```sh
cargo build --features dev --example snapshot
./target/debug/examples/snapshot 160x44 /tmp/screen.html --lang tr   # any window flag, both languages
scripts/html2png.sh /tmp/screen.html /tmp/screen.png                 # needs Google Chrome
```

Look at the image at a large and at a small size, in English and in Turkish.

## Documentation checks

`tests/docs.rs` fails when the documentation and the code drift apart:

| Check | Fails when |
| --- | --- |
| Command examples | A command written in the documentation is unknown, or an example with an argument is rejected. |
| Environment variables | The source reads a variable that no document mentions, or a document mentions a variable that does not exist. |
| Command-line options | An option of `--help` has no row in [Configuration](CONFIGURATION.md#options), or that table lists an option that does not exist. |
| Paths | A path written in a document does not exist. |
| Module map | A file under `src/` is missing from [Architecture](ARCHITECTURE.md#module-map). |
| Test files | A file under `tests/` is missing from the table above. |
| Links | A relative link or anchor in a Markdown file points nowhere. |
| Version | The newest entry of [CHANGELOG.md](../CHANGELOG.md) is not the version in `Cargo.toml`. |
| Screen-test numbers | The state and size counts written above no longer match the harness. |

The English-only rule of the project is checked by `tests/i18n.rs`, over the same files.
