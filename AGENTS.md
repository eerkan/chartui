# AGENTS.md

Instructions for AI coding agents working in this repository. People contribute under the same
rules; [CONTRIBUTING.md](CONTRIBUTING.md) is the short version for them, and the section
[Keeping the documentation current](#keeping-the-documentation-current) is the checklist for
everyone.

## What this is

chartui is a terminal application in Rust (ratatui) for live Binance USDT-M futures charts:
indicators, order book, alerts, a backtester and paper trading. One package, two crates: a
library (`src/lib.rs`) and the binary (`src/main.rs`). The interface speaks English (the default)
and Turkish. Read [README.md](README.md) for the features and [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)
before you change code.

## Working with the maintainer

- The maintainer writes in Turkish and expects answers in Turkish. **Everything that goes into
  the repository is English**: code, comments, doc comments, tests, documentation, scripts.
- Act on sensible defaults instead of asking back. List the decisions you took in your final
  report, together with what was verified and what was not.
- Never commit, push or tag unless the maintainer asks for it (their word for it is "comittle").

## Environment

- macOS (Apple Silicon) or Linux. When `cargo` is not found, add Cargo's bin directory to `PATH`
  first: `export PATH="$HOME/.cargo/bin:$PATH"`.
- Python 3 for the smoke test; Google Chrome only for screenshots. Live data needs a network.

## Commands

```sh
cargo build --release
cargo fmt --all -- --check                                # format; `cargo fmt --all` fixes it
cargo clippy --all-targets --all-features -- -D warnings  # every lint warning is an error
cargo test --all-features --no-fail-fast                  # unit, integration, screen and doc tests
cargo doc --no-deps --all-features                        # no warning expected
cargo install --path . --locked --force                   # the maintainer runs the installed binary
cargo test --test binance live_ -- --ignored              # against the real API; run only when asked
cargo build --features dev --example snapshot
./target/debug/examples/snapshot 160x44 /tmp/screen.html --lang tr --daterange
scripts/html2png.sh /tmp/screen.html /tmp/screen.png      # screenshot to look at
python3 -I scripts/smoke.py "$HOME/.cargo/bin/chartui"    # live smoke test, about 2.5 minutes
```

GitHub Actions (`.github/workflows/ci.yml`) runs the four checks on macOS and Ubuntu for every
push and pull request, and a build with the tests on the oldest toolchain `Cargo.toml` declares.
`tests/docs.rs` fails when the workflow and the checks drift apart. A second workflow,
`.github/workflows/image.yml`, publishes the container image when what goes into it changes.

## Hard rules

Each of these was learned from a real defect. They are not open to judgement.

1. **No panic, ever.** `unwrap`, `expect`, `panic!` and friends are denied outside tests and
   examples. The app must draw at every terminal size down to 0×0 and in every data state,
   including empty. `unsafe` is forbidden.
2. **English everywhere.** A text shown to the user is written in English inside `t!("…")` and
   gets its `(English, Turkish)` pair in `src/i18n/catalog.rs`. Turkish letters are allowed
   nowhere else, documentation included. Command names, arguments and values are never
   translated. See [docs/I18N.md](docs/I18N.md).
3. **No wide or emoji characters** in anything the app writes; they break the column alignment.
4. **A regression test is shown failing first.** Write the test, see it fail for the right
   reason, then fix. A new check in `scripts/smoke.py` is trusted only after it has been seen
   failing on a build without the fix.
5. **Tests use the public API and live in `tests/<module>.rs`.** A unit test stays in `src/`
   only when it needs a private item. A key or mouse binding is tested through `on_key` /
   `on_mouse`, asserting the direction of its effect.
6. **Never run the app against the maintainer's real settings.** Use `CHARTUI_NO_CONFIG=1` or a
   temporary copy with `CHARTUI_CONFIG`; never read, repair or print the maintainer's settings
   (`~/.config/chartui/config.toml`, or `~/.config/tui-btc/config.toml` from before the
   project was renamed) beyond what a task needs.
7. **Account access is read-only.** Keys come from the environment only, are never written to a
   file and never appear in logs or error text. Only signed GET endpoints for positions and
   balances may exist; never add an order endpoint. Keep the leak test
   `live_signed_request_rejects_bad_key_without_leaking` in `tests/binance.rs`.
8. **Never hold the state mutex while handling an `Effect`**, and never put an event-draining
   `while event::poll(..)` loop in front of the drawing. Both caused a freeze once.
9. **Drawing never changes state** and takes `&App`. A new window is a new file under `src/ui/`.
10. **A UI change is looked at.** Export frames with the `snapshot` example in both languages, at
    a large and a small size, convert them and inspect the images; then run the smoke test on a
    release build.

## Where things are

| To change | Go to |
| --- | --- |
| State, zoom, ranges, alerts | `src/app/` |
| Chart drawing | `src/chart/`, `src/ui/` |
| Renko, Line Break, Kagi, Point & Figure, range and volume bar units | `src/indicators/bricks.rs`; shown through `src/app/merge.rs`; sizes and anchors in `src/app/units.rs` |
| Keys, mouse, commands | `src/input/` (`src/input/command.rs` holds the command palette) |
| Live data | `src/stream.rs`, `src/binance.rs`, `src/runtime.rs` |
| Settings, command line | `src/config.rs`, `src/cli.rs` |
| Interface texts | `t!` at the use site, translations in `src/i18n/catalog.rs` |
| Screen states of the tests | `tests/common/render_states.rs` |

The complete map, with every file, is in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md#module-map).

## Traps that cost time before

- The interface language is one process-wide setting. Never call `set_lang` in a shared test
  file: English screens are asserted in `tests/render.rs`, Turkish in `tests/render_tr.rs`,
  switching in `tests/lang_switch.rs`.
- `format!` takes only literal templates: write `format!("{}", t!("text {}", x))`. `t!` cannot be
  used in a `const` or a `const fn`.
- Zoom sign: `App::zoom` and `zoom_at` take positive steps for zooming **out**; the key bindings
  negate. The first build had them inverted and only the smoke test saw it.
- A missing optional element can blank a whole drawing path: when you add one, cover its absent
  case with a screen state and a screenshot.
- A smoke run that measures the chart can fail while the series is still loading (status `REST`
  or a large `WS … ms` in the frame). Check the search string against a real frame first, then
  the network, before suspecting the code. See [docs/TESTING.md](docs/TESTING.md#the-live-smoke-test).
- The exchange's trade stream sends placeholder trades with a zero price; they must never reach
  a candle.

## Keeping the documentation current

The documentation is part of the change that made it necessary. Update these files in the same
change:

| You changed | Update |
| --- | --- |
| A command, its name, an argument or a value | [docs/COMMANDS.md](docs/COMMANDS.md) and the command list in the README |
| A key binding or a mouse gesture | The shortcuts table in the README and the in-app help in `src/ui/help.rs` |
| The command line | The options table in [docs/CONFIGURATION.md](docs/CONFIGURATION.md#options) and the README quick start |
| An environment variable, a settings key or its default | [docs/CONFIGURATION.md](docs/CONFIGURATION.md); the README table for variables |
| A user-visible text | The translation table; [docs/I18N.md](docs/I18N.md) when the model itself changed |
| A feature, a limit, a known issue | The README; [docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md) when users can hit it |
| A source file (added, removed, renamed, moved) | The module map in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md#module-map); the catalog's group comment when it holds `t!` texts |
| A test file | The table in [docs/TESTING.md](docs/TESTING.md#integration-test-files) |
| A script or an example | [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md#developer-tools) |
| The Homebrew formula, or a release it should install | [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md#homebrew-formula); `url`, `version` and `sha256` change together |
| The `Dockerfile`, `.dockerignore` or `.github/workflows/image.yml` | [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md#docker-image); the README quick start |
| A screen that the README shows | `scripts/screens.sh` draws the pictures of `assets/` again; look at them before they are committed |
| Threads, the event loop, the data flow, a constant | [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) |
| A document | The index in [docs/README.md](docs/README.md) |
| The version | `Cargo.toml` and [CHANGELOG.md](CHANGELOG.md) together |

Two tests enforce what can be enforced; run them with `cargo test`:

- `tests/docs.rs`: every command written in a document runs; every environment variable the
  source reads is documented and every documented one exists; every option of `--help` has a row
  in the configuration page; every path, link and anchor in the Markdown files resolves; every
  source and test file is in its map; the newest changelog entry is the current version.
- `tests/i18n.rs`: no Turkish letters outside the translation table and its documented allowlist.

Write documentation that survives change: describe behaviour and where it lives, not numbers
that will be different next week (test counts, durations, version numbers).

## Definition of done

- [ ] `cargo fmt --all -- --check`, clippy, `cargo test --all-features --no-fail-fast` and
      `cargo doc --no-deps --all-features` are clean.
- [ ] New behaviour has a test; a fix has a regression test that was seen failing.
- [ ] A UI change was inspected as images in both languages, and the smoke test passed on a
      release build.
- [ ] The documentation checklist above is done.
- [ ] When the change is a new version for the user: `version` in `Cargo.toml` and the
      [CHANGELOG.md](CHANGELOG.md) entry are added, and `cargo install --path . --locked --force`
      was run.
- [ ] Nothing was committed.
