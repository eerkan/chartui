## What changes and why

<!-- One or two sentences a user understands. For a defect: what went wrong and since which version. -->

## How it was verified

<!-- The commands you ran and their results. For anything that draws: which frames you looked at, in which languages and sizes. -->

- [ ] `cargo fmt --all -- --check` is clean
- [ ] `cargo clippy --all-targets --all-features -- -D warnings` is clean
- [ ] `cargo test --all-features --no-fail-fast` passes
- [ ] `cargo doc --no-deps --all-features` shows no warning
- [ ] The CI checks of the pull request pass on macOS and Ubuntu

## The rules of the repository

- [ ] The change is in English, like everything in the repository. Text shown to the user goes
      through `t!("…")` and has its pair in `src/i18n/catalog.rs`.
- [ ] No `unwrap`, `expect` or `panic!` outside tests and examples; the app still draws at every
      terminal size.
- [ ] A fix comes with a regression test that failed before the fix, under `tests/`.
- [ ] Nothing can send an order; keys stay in the environment and out of every output.
- [ ] The documentation was updated as listed in
      [AGENTS.md, "Keeping the documentation current"](../AGENTS.md#keeping-the-documentation-current).

## Notes for the maintainer

<!-- What was not verified, decisions you took, anything a user would notice for the changelog. -->

## AI assistance

<!-- State whether AI tools were used and which parts of the change they wrote. -->
