# Contributing

Thank you for helping. This page is short on purpose: the details live in the `docs/` folder
and in [AGENTS.md](AGENTS.md), whose rules apply to every contribution, by people and by AI
agents alike.

## Ways to contribute

- **Report a defect** with the [bug report template](.github/ISSUE_TEMPLATE/bug_report.md).
- **Propose a feature** with the [feature request template](.github/ISSUE_TEMPLATE/feature_request.md).
- **Send a pull request** for a fix or an addition. Open an issue first for a larger change, so
  the approach can be agreed on before code is written.
- **Improve the documentation.** A wrong or outdated sentence is a defect too.

Security problems are not reported in public: see [SECURITY.md](SECURITY.md).

## Before you write code

Read [README.md](README.md) for what the app does and [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md)
for how it is built and checked. Two things to know from the start:

- **The project is English**, in code, comments and documentation. Text shown to the user is
  written in English and translated to Turkish through one table; see [docs/I18N.md](docs/I18N.md).
- **No panics.** `unwrap`, `expect` and `panic!` are denied outside tests and examples, and the
  lints are errors.

## Your change

1. **Make a branch** for the change and keep it to one topic.
2. **Write the test first** when you fix a defect: a test that fails before the fix and passes
   after it. New tests go to `tests/<module>.rs` and use the public API. The rules are in
   [docs/TESTING.md](docs/TESTING.md#rules-for-writing-a-test).
3. **Run the checks** and make them pass:

   ```sh
   cargo fmt --all -- --check
   cargo clippy --all-targets --all-features -- -D warnings
   cargo test --all-features --no-fail-fast
   cargo doc --no-deps --all-features
   ```

   GitHub Actions runs them on macOS and Ubuntu when you push; they have to pass there too.

4. **Look at what you drew.** A change that draws something is checked as images in both
   languages, at a large and a small size, with the `snapshot` example; see
   [docs/TESTING.md](docs/TESTING.md#visual-review).
5. **Update the documentation** in the same change. The list of which document belongs to
   which kind of change is in
   [AGENTS.md, "Keeping the documentation current"](AGENTS.md#keeping-the-documentation-current).
   `tests/docs.rs` fails when a documented command, variable, path or link no longer matches
   the code.
6. **Write the pull request** in English: what changes and why, how it was verified, and what
   was not verified. Fill in the [pull request template](.github/PULL_REQUEST_TEMPLATE.md).

## Conventions

- **Commits** are small and have a sentence as their message, in English.
- **Version and changelog** are maintained by the maintainer; do not bump `Cargo.toml` in a pull
  request. Mention in the description what a user would notice, so that it can go into
  [CHANGELOG.md](CHANGELOG.md).
- **Dependencies** are added only when something cannot reasonably be done without them; say
  why in the pull request.
- **AI-generated code is welcome** and must follow the same rules. Say in the pull request that
  AI was used and which parts it wrote.
- **Be respectful** to everyone; [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) applies.

## Questions

If something in the code or the documentation is unclear, open an issue that starts with
"Question:" in its title. An unclear document is a defect in the documentation.
