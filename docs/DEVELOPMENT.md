# Development

> This file is part of the documentation set indexed in [docs/README.md](README.md). When you
> change anything it describes, update it in the same change; the checklist is in
> [AGENTS.md, "Keeping the documentation current"](../AGENTS.md#keeping-the-documentation-current).

How to build, check and run chartui, and which conventions the code follows. Testing has its own
page: [Testing](TESTING.md).

## Prerequisites

| Tool | Needed for |
| --- | --- |
| Rust toolchain, 1.88 or newer (`rust-version` in `Cargo.toml`), with `rustfmt` and `clippy` | Building, formatting, linting. Cargo's `bin` directory must be on `PATH`. |
| Python 3 (standard library only) | The live smoke test, `scripts/smoke.py`. |
| Google Chrome | Only for `scripts/html2png.sh`, the screenshots of the visual review. |
| A network | Live data, the smoke test, the ignored `live_…` tests. Everything else works offline. |

The app runs on macOS and Linux. The desktop notification uses `osascript` and exists on macOS
only; elsewhere an alert is the terminal bell.

## Build and run

```sh
cargo build --release
cargo run --release -- SOLUSDT --tf 1d          # any command-line options after --
cargo install --path . --locked --force         # installs the `chartui` binary into Cargo's bin directory
```

The release profile uses link-time optimisation, one codegen unit and stripped symbols.

## Checks

Run all four before you call anything done:

```sh
cargo fmt --all -- --check                                # format; `cargo fmt --all` fixes it
cargo clippy --all-targets --all-features -- -D warnings  # lints: every warning is an error
cargo test --all-features --no-fail-fast                  # unit, integration, screen and doc tests
cargo doc --no-deps --all-features                        # no broken-link warning expected
```

GitHub Actions runs them on macOS and Ubuntu for every push and pull request, on the newest
stable toolchain; the workflow is `.github/workflows/ci.yml`. A second job builds and tests on
the oldest toolchain the package declares (`rust-version` in `Cargo.toml`), so that the
prerequisite above stays true. `tests/docs.rs` fails when the workflow stops running one of the
four checks or names another toolchain than the manifest.

## Feature flag

| Feature | Effect |
| --- | --- |
| `dev` | Builds `src/sample.rs` (seeded sample data) and the `snapshot` example. |

Only tests and examples use it: the package dev-depends on itself with `features = ["dev"]`.
The feature never reaches an installed binary.

## Developer tools

| Tool | What it does |
| --- | --- |
| `examples/snapshot.rs` | Draws one frame and writes it as a self-contained HTML file. Every window, layout and overlay has a flag; the usage that a wrong option prints lists them. `--lang tr` draws the Turkish interface; `--session FRA=09:00-17:30:utc` adds a session of the settings; `--replay N` starts a bar replay `N` candles before the newest one. With `--live S` the frame shows the live data of the exchange instead of the sample data, after waiting `S` seconds; a window of the market is opened before the wait, so that its data arrives. |
| `examples/probe.rs` | Connects to the exchange's live streams for a few seconds and counts the messages per stream: shows which streams arrive in your region. |
| `scripts/html2png.sh` | Converts the HTML of `snapshot` to PNG with headless Chrome. |
| `scripts/screens.sh` | Draws the screenshots of the README from live data into `assets/`: all of them, or the ones named on the command line. |
| `scripts/smoke.py` | The live smoke test: drives the real binary in a pseudo terminal. |

```sh
cargo build --features dev --example snapshot
./target/debug/examples/snapshot 160x44 /tmp/screen.html --ichi --structure --funding
./target/debug/examples/snapshot 160x44 /tmp/screen-tr.html --lang tr --daterange
./target/debug/examples/snapshot 160x44 /tmp/screen-live.html --live 20 --tf 2 --ema
scripts/html2png.sh /tmp/screen.html /tmp/screen.png
scripts/screens.sh heatmap                                # one screenshot of the README again
cargo run --example probe -- 30
```

The README shows images from `assets/`. Keep images out of `docs/` and `.github/`, where the
language test reads every file as text, and reduce a large picture before it is committed, for
example with `cwebp -q 80 -m 6 -resize 1600 0 picture -o assets/name.webp`.

The screenshots of the README are drawn by `scripts/screens.sh` as lossless WebP files: at twice
the size of the terminal for a picture the README shows alone, once for one of a row of smaller
ones, and as a part of the frame for a window that is shown in close-up. The script holds the
name, the size and the options of every screenshot, so a new one is a line there and a picture in
the README. Run it again when the look of a screen changes, and look at every picture before
committing it. The data is live: the script draws a frame again by itself when the exchange sent
no candles, but a frame can also catch a moment of rest (`REST` in the status row, a window that
is still fetching) that is worth drawing again by hand.

An emoji at the start of a heading changes the anchor of that heading to `#-name`. An emoji that
carries a variation selector leaves that selector in the anchor as well, so the headings use emoji
without one; `tests/docs.rs` compares every link with the anchor GitHub really builds.

## Homebrew formula

`Formula/chartui.rb` installs chartui on macOS and Linux with [Homebrew](https://brew.sh). It
downloads the archive of one commit of the repository, checks its checksum and builds the binary
with `cargo`; the `rust` formula is a build dependency. Homebrew loads a formula only by its name
from a tap, never from a path or a URL, so the file is published in the tap `eerkan/chartui`, the
GitHub repository `eerkan/homebrew-chartui`. One command installs it: Homebrew taps the
repository, trusts that one formula and pours a prebuilt bottle on the platforms homebrew-core
bottles for, macOS with Apple Silicon and Linux; elsewhere it builds the formula.

```sh
brew install eerkan/chartui/chartui
```

The formula in this repository has no bottle block. When a copy without one reaches the default
branch of the tap, its workflow `Bottles` builds the bottles with `brew test-bot`, uploads them to
a release of the tap and commits the bottle block into the tap's copy of the formula. The workflow
runs by hand as well, from the Actions tab of the tap.

A tap that is not Homebrew's own is loaded only after it was trusted. The fully qualified command
above trusts that one formula, for as long as it is installed. After a `brew tap eerkan/chartui`
of their own, users need `brew trust eerkan/chartui` before the bare name `chartui` works.

After a release, `url`, `version` and `sha256` of the formula change together: the checksum is
that of the archive the URL points to (`shasum -a 256` of the downloaded file). Then the file is
copied into the tap as it is and pushed there:

```sh
brew tap eerkan/chartui
cp Formula/chartui.rb "$(brew --repository eerkan/chartui)/Formula/"
git -C "$(brew --repository eerkan/chartui)" commit -am "chartui <version>"
git -C "$(brew --repository eerkan/chartui)" push
```

To try a changed file before it is published, copy it over the one in the local tap and remove
that tap again afterwards:

```sh
brew tap eerkan/chartui
brew trust eerkan/chartui
cp Formula/chartui.rb "$(brew --repository eerkan/chartui)/Formula/"
brew install --build-from-source eerkan/chartui/chartui
brew test eerkan/chartui/chartui
brew audit --strict eerkan/chartui/chartui
brew uninstall chartui && brew untap eerkan/chartui && brew untrust eerkan/chartui
```

`brew style` checks the file as it is in the repository; `brew audit` and `brew test` read a
formula from a tap. The tap repository was created with `brew tap-new`; its `brew test-bot`
workflow runs on every push and checks the syntax and the style of the tap.

## Docker image

The `Dockerfile` at the root builds the application as a container image: one static binary on an
empty image. [Docker](https://docs.docker.com/get-docker/) is all that is needed on the machine,
neither a Rust toolchain nor Homebrew.

```sh
docker build -t chartui .
docker run -it --rm chartui
```

What follows the name of the image goes to the application (`docker run -it --rm chartui BTC
--tf 1d`). How the image comes about:

- The first stage builds in the Alpine image of Rust, whose target links statically, so the binary
  needs no library at run time. TLS is rustls with its root certificates built in and the fonts
  of the PNG export are part of the binary, so the image holds nothing that goes out of date
  except the application. The time zone rules are the only files copied next to it: `TZ` selects
  a zone and the clock is UTC without it.
- The second stage starts from `scratch`: no shell and no package manager, so `docker exec` has
  nothing to run there. `-it` hands over the terminal, the mouse and the window size; everything
  else is the application as it is anywhere else. The empty image has no user database, so the
  runtime sets no `HOME`; the image sets it to `/root`, through which the application finds its
  settings and the folder of its exports.
- `.dockerignore` keeps everything out of the build but what it needs: the manifest, the lock
  file, `src/` and `examples/`. The examples are needed because the manifest names the `snapshot`
  example and cargo looks for its file when it reads the manifest. Nothing of `target/` is sent,
  so the build context is about as large as the sources.
- The downloaded crates and the build output live in cache mounts of BuildKit, and each platform
  has a build output of its own: a build without changes finishes in seconds, and a changed source
  file compiles the package alone. The cache belongs to the builder and is shared by every build
  on the machine; `docker builder prune` removes it.
- `docker build --platform linux/amd64 .` builds for that architecture on a machine of another
  one. The build then runs emulated and takes longer; the image holds the same files.

A container started with `--rm` is deleted when the application exits, and with it everything
written inside. What should stay is mounted from the host:

```sh
mkdir -p ~/.config/chartui ~/Downloads/chartui
docker run -it --rm \
  -v ~/.config/chartui:/root/.config/chartui \
  -e CHARTUI_EXPORT_DIR=/data -v ~/Downloads/chartui:/data \
  -e TZ=Europe/Istanbul \
  chartui
```

- `-v ~/.config/chartui:/root/.config/chartui` keeps the settings and the paper journal in the
  folder the application uses on a Linux machine.
- `-e CHARTUI_EXPORT_DIR=/data -v ~/Downloads/chartui:/data` sends every export to
  `~/Downloads/chartui`. Without it an export is written to `/root/Downloads` inside the
  container and deleted with it.
- `-e TZ=Europe/Istanbul` sets the clock of the application; without it the container runs in
  UTC.
- Every other environment variable, those of [the README](../README.md#-environment-variables),
  is passed the same way. The two of the read-only account are secrets: keep them in a file
  outside the repository and hand it over with `--env-file <file>`, not on the command line,
  where they would stay in the history of the shell.

The application runs as `root` in the container, so on Linux the files it writes into a mounted
folder belong to `root`. To run it as your own user, give it that user and a `HOME` of its own;
the exports then go to `/home/chartui/Downloads` inside the container, so
`CHARTUI_EXPORT_DIR` is passed as above:

```sh
docker run -it --rm --user "$(id -u):$(id -g)" -e HOME=/home/chartui \
  -v ~/.config/chartui:/home/chartui/.config/chartui chartui
```

The code of the macOS notification is built for macOS only. An alert in a container rings the
bell of the terminal and sends its remote notifications; nothing appears on a desktop.

The image is published as `ghcr.io/eerkan/chartui` by `.github/workflows/image.yml`: on every
push to `main` that changes what goes into the image, and from the Actions tab by hand. Each
architecture is built on a runner of its own and pushed by its digest; the second job joins the
two under three tags, the version of `Cargo.toml`, `latest` and `sha-` with the first seven
characters of the commit. The summary of the run lists the tags and the platforms, so that the
log is not needed to see what came out. Nothing is built under emulation, and this part needs no
secret beyond the token of its own run. The package is public: anyone can pull it without an
account.

The last job copies the image to Docker Hub, under the same tags and without building anything
again. It is skipped until two settings of the repository exist under "Settings", "Secrets and
variables", "Actions": the variable `DOCKERHUB_USERNAME`, the name of the Docker Hub account,
which is the namespace of the image there, and the secret `DOCKERHUB_TOKEN`, an access token of
that account with read and write permission. A run started after that copies the image.

## Running the app by hand without touching your settings

While developing you start the binary often. Keep it away from the real settings:

```sh
CHARTUI_NO_CONFIG=1 ./target/release/chartui              # do not read or save anything
CHARTUI_CONFIG=/tmp/copy.toml ./target/release/chartui    # a copy of the settings file
./target/release/chartui --no-config
```

Without one of these, a key you press in a test run (a theme, the language, the timeframe) is
written into `~/.config/chartui/config.toml` at the next save.

## Workflow for a change

1. **Look at the code first.** Read the module you are going to change and its test file. The
   map of the code is in [Architecture](ARCHITECTURE.md).
2. **Write the test before the fix** when you fix a defect, and see it fail. For a new feature,
   write the test together with the code.
3. **Keep the user's language rule.** All text shown to the user is English in the source and
   goes through `t!`; Turkish lives only in the translation table. See [I18N](I18N.md).
4. **Run the four checks.**
5. **For anything that draws:** export frames with `snapshot` in both languages, at a large and
   a small size, convert them and look at them. Add the new state to
   `tests/common/render_states.rs`.
6. **For anything in the event loop, the input or the live data:** run the smoke test against a
   release build. A new smoke check has to be seen failing on the old build first.
7. **Update the documentation** in the same change; the list is in
   [AGENTS.md](../AGENTS.md#keeping-the-documentation-current). `tests/docs.rs` tells you what
   you forgot.
8. **Do not commit** unless the maintainer asked for it.

## Version bump

The version lives in one place: `version` in `Cargo.toml`. `Cargo.lock` follows at the next
cargo command, and `chartui::VERSION` picks the value up at compile time for `--version`, the
help screen, the bottom bar and the `:version` command.

1. Change `version` in `Cargo.toml`.
2. Add an entry at the top of [CHANGELOG.md](../CHANGELOG.md). `tests/docs.rs` fails when the
   newest entry is not the current version.
3. Run the checks, rebuild and install: `cargo install --path . --locked --force`.

## Code conventions

- **Rust 2024 edition.** Let chains and the newest std APIs are available.
- **English everywhere:** identifiers, comments, doc comments, tests, documentation, scripts.
  Turkish letters are allowed only in `src/i18n/catalog.rs` and a documented allowlist.
- **No panics.** `unsafe_code = "forbid"`; `unwrap`, `expect`, `panic!`, `todo!`,
  `unimplemented!` and `unreachable!` are denied outside tests and examples. Errors are
  `Option`/`Result`.
- **Lints.** `clippy::all` and `clippy::pedantic` are warnings, and `-D warnings` makes them
  errors. The justified exceptions are in the `[lints]` section of `Cargo.toml`; a new
  `#[allow]` gets a reason next to it.
- **Documentation is part of the API.** Every public item has a doc comment (`missing_docs`),
  every public type derives `Debug`. Wrap identifiers, paths and field names in backticks in doc
  comments: a bare `[0]` breaks `cargo doc`.
- **Pure functions return their result.** `#[must_use]` marks them. Drawing functions take `&App`.
- **Tests go to `tests/<module>.rs`** when they can use the public API; see
  [Testing](TESTING.md#rules-for-writing-a-test).
- **Text for the user** goes through `t!("…")` with an entry in the translation table; commands,
  their arguments and values are never translated.
- **No wide or emoji characters** in anything the app writes.
- **Split by topic.** A new window gets its own file under `src/ui/`; helpers shared inside a
  module are `pub(super)`. Add the file to the module map in
  [Architecture](ARCHITECTURE.md#module-map).
