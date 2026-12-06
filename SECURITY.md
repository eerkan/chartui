# Security policy

chartui shows market data and never trades. The only secret it can ever see is an optional
**read-only** Binance API key, and keeping that key inside the process is what this page is
about.

## Supported versions

Only the newest version of `chartui` is supported with security fixes. The current version is
the first entry of [CHANGELOG.md](CHANGELOG.md). Fix your installation after an update with
`cargo install --path . --locked --force`.

## What the app promises

These are design rules of the code, not intentions. `AGENTS.md` forbids changing them.

- **No order can be sent.** The code contains signed GET requests for positions and balances
  only (`/fapi/v3/positionRisk`, `/fapi/v3/balance`, with `v2` as a fallback). There is no code
  path that signs or sends anything else.
- **Keys come from the environment only** (`CHARTUI_API_KEY`, `CHARTUI_API_SECRET`; the names
  of before the project was renamed, `TUI_BTC_API_KEY` and `TUI_BTC_API_SECRET`, are accepted
  too). They are never written to the settings file, the paper journal, an export or a log.
- **Keys never appear in output.** Error types carry a status code, not a URL or a signature.
  A test (`live_signed_request_rejects_bad_key_without_leaking` in `tests/binance.rs`) sends a
  deliberately wrong key to the real API and asserts that the error text contains neither the
  key nor the secret.
- **The app sends nothing anywhere by default.** Remote alert messages leave the machine only
  when a webhook or Telegram target is configured with environment variables, and they contain
  the symbol and the alert condition only.
- **User files are written atomically.** A broken settings file is moved aside, never
  overwritten silently.
- **No `unsafe`, no panics.** Panic sources are denied by the compiler outside tests.

Use a Binance key with **"Read" permission and no trading permission**; a key that cannot trade
cannot be abused to trade, whatever happens on this side.

## Reporting a vulnerability

Please do not open a public issue for a security problem.

Report it privately to the maintainer: on GitHub through **Security → Report a vulnerability**
(private vulnerability reporting), or by any private channel you already have. Include:

- what is affected (version from `chartui --version`, operating system, terminal),
- the steps to reproduce it, or a proof of concept,
- what an attacker would gain.

You will get an answer as soon as the report is read. If a fix is needed it ships in the next
version and is listed in [CHANGELOG.md](CHANGELOG.md); details that would help an attack are
held back until then.

Good-faith research is welcome, as long as it stays on your own machine and your own keys.

## In scope

- Any path that could send an order, or sign a request other than the two read-only endpoints.
- Leakage of the API key or secret: files, logs, error text, exports, notifications, crash
  output, process arguments.
- Writing outside the app's own files, or overwriting a settings file without the user's
  intent.
- A crash or a freeze caused by data from the exchange, a settings file or a terminal size.
- Vulnerabilities in a dependency that affect this app.

## Out of scope

- Trading losses, wrong trading decisions or the accuracy of indicators and signals.
- The security of Binance, Bybit or OKX themselves, or of the terminal emulator.
- A key that has trading permission being used with the app: do not do that.
- Rate limiting or blocking by the exchange when the app or a modified build sends too many
  requests.
