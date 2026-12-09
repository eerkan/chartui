# Documentation

> This file is the index of the documentation set. When you add, rename or remove a document,
> update the table below in the same change; `tests/docs.rs` checks that every file in `docs/`
> is listed here.

chartui is a live Binance USDT-M futures terminal: charts, indicators, order book, alerts, a
backtester and paper trading. The interface speaks two languages, **English** (the default) and
**Turkish**; the code, the comments and every document are written in English.

## Start here

| Document | For whom | Content |
| --- | --- | --- |
| [README](../README.md) | Everyone | What the app does, how to start it, the shortcuts, known limitations. |
| [Configuration](CONFIGURATION.md) | Users | The settings file, the command line, environment variables, the read-only account. |
| [Commands](COMMANDS.md) | Users | The complete command palette. |
| [Troubleshooting](TROUBLESHOOTING.md) | Users | What to check when something does not work. |

## For contributors

| Document | Content |
| --- | --- |
| [Development](DEVELOPMENT.md) | Building, the checks, developer tools, the Homebrew formula, the Docker image, the workflow for a change, code conventions. |
| [Architecture](ARCHITECTURE.md) | The two crates, the module map (every source file), threads, event loop, data flow, constants, invariants. |
| [Testing](TESTING.md) | The test layers, the rules for writing a test, the live smoke test, the visual review. |
| [Interface language](I18N.md) | The translation model and how to add or change a text. |

At the root of the repository: [AGENTS.md](../AGENTS.md) (instructions for AI coding agents, and
the documentation checklist), [CONTRIBUTING.md](../CONTRIBUTING.md), [SECURITY.md](../SECURITY.md),
[CHANGELOG.md](../CHANGELOG.md) and [CODE_OF_CONDUCT.md](../CODE_OF_CONDUCT.md).

## Keeping the documentation current

Documentation that nobody updates is worse than none. This set is kept in step with the code by
three things:

1. **The checklist.** [AGENTS.md, "Keeping the documentation current"](../AGENTS.md#keeping-the-documentation-current)
   lists, per kind of change, the files that have to change with it. It applies to people and to
   agents alike; follow it before you finish any change.
2. **The checks in `tests/docs.rs`.** They fail when the documentation and the code drift apart:
   a documented command that does not run, an environment variable that is not documented, a
   path or a link that points nowhere, a source file missing from the module map, a version that
   differs from `CHANGELOG.md`. They run with every `cargo test`.
3. **The English-only rule.** `tests/i18n.rs` fails on Turkish letters outside the translation
   table, documentation included.

Each page carries a note at its top saying the same. When you change what a page describes,
update the page in the same change; do not leave it for later.
