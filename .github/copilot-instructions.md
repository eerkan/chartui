# Instructions for GitHub Copilot

chartui is a terminal application in Rust (ratatui) for live Binance USDT-M futures charts.
One package: a library (`src/lib.rs`) and a binary (`src/main.rs`).

The complete rules for AI agents are in [AGENTS.md](../AGENTS.md) at the root of the repository.
Read it before anything but a trivial change. The points that matter most:

- **Everything in the repository is English**: code, comments, tests, documentation. A text
  shown to the user is written in English inside `t!("…")` and needs its pair in
  `src/i18n/catalog.rs`; the interface is shown in English or Turkish. Commands are never
  translated.
- **No panics.** `unwrap`, `expect` and `panic!` are denied outside tests and examples; the app
  must draw at every terminal size and in every data state. `unsafe` is forbidden.
- **Tests go to `tests/<module>.rs`** and use the public API. A fix comes with a regression
  test that was seen failing first.
- **Account access is read-only.** Keys come from the environment only and never appear in
  files, logs or error text; there is no order endpoint and there must never be one.
- **Never run the app against the maintainer's settings**: use `CHARTUI_NO_CONFIG=1` or a
  temporary copy with `CHARTUI_CONFIG`.
- **Do not commit** unless asked.

Checks that must pass:

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features --no-fail-fast
cargo doc --no-deps --all-features
```

When a change alters behaviour, update the documentation listed under "Keeping the
documentation current" in [AGENTS.md](../AGENTS.md#keeping-the-documentation-current);
`tests/docs.rs` fails when the documentation and the code drift apart.
