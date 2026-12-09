# Troubleshooting

> This file is part of the documentation set indexed in [docs/README.md](README.md). When you
> change anything it describes, update it in the same change; the checklist is in
> [AGENTS.md, "Keeping the documentation current"](../AGENTS.md#keeping-the-documentation-current).

What to check, from the most common case down. The design limits that are not defects are
listed under "Known limitations" in the [README](../README.md#-known-limitations).

## The screen shows "Terminal too small"

The app needs at least **56 columns × 16 rows**. Make the window larger; the full interface is
drawn again by itself.

## The chart stays empty or shows "loading data"

The status in the header tells you where the data comes from:

| Status | Meaning |
| --- | --- |
| `● WS <n> ms` | The live stream is connected; `<n>` is its latency. A normal value is a few hundred milliseconds. |
| `● REST` | The stream is not connected at the moment; data arrives through periodic REST requests. |

Things to try:

- Wait a few seconds and press `r`, which fetches the data again.
- Check the connection with `cargo run --example probe`: it counts the messages of each live
  stream for ten seconds.
- On a slow or rate-limited network the first candles can take tens of seconds. Nothing is lost
  while you wait; the chart fills in when they arrive.

Some streams do not arrive in every region. The app fills what is missing from REST, so a
missing stream in `probe` alone is not an error.

## A price-based chart shows "No brick formed yet"

The price-based charts (Renko, Line Break, Kagi, Point & Figure, range bars, volume bars) draw
a column only when the price has moved enough: a brick of the brick size, a reversal of the Kagi
distance, three boxes against a Point & Figure column; volume bars need the volume of their
target. On a quiet series, or on a high timeframe with few candles, none has formed yet. The
message names the size the chart waits for. That size follows the ATR of the series by itself,
so it fits the symbol and the timeframe; a smaller one forms more units (`:renko 0.5x`, `:kagi
10`). Switch to a lower timeframe or back to candles with `c` or `:mode candles`.

The chart was built again while you were looking at it: the first candle of a price-based chart
is remembered for the pair and timeframe, and the units do not change while it is in the loaded
history. When it falls out of it (the series keeps a limited number of candles), or when you
reach the first unit and older candles are loaded, the units are built again from another first
candle and can look different. `:renko auto` or changing the unit size does not move the anchor.

## The colours are wrong

The terminal may not report its colour depth correctly. Force it:

```sh
CHARTUI_COLOR=truecolor chartui    # 24-bit colour
CHARTUI_COLOR=256 chartui          # 256 colours
```

## The app starts in a language I did not expect

The language is chosen once at start-up, in this order: `--lang` on the command line, then the
`lang` key of the settings file, then English. `:lang en` or `:lang tr` switches at once and
saves the choice. See [I18N](I18N.md).

## A command answers "Unknown command"

Command names, arguments and values are **English in every interface language**, also when the
interface is Turkish. The full list is in [Commands](COMMANDS.md). Version 0.12.0 removed the
former Turkish command names; `:lang tr` switches the language of the interface.

## The settings or the live account are missing after the project was renamed

The project was called tui-btc before. On the first start of chartui, `config.toml` and
`paper.toml` are copied from `~/.config/tui-btc/` into `~/.config/chartui/` when the new folder
has no such file, and a variable of the old name (such as `TUI_BTC_API_KEY`) is read when the one
of the new name is not set. When both folders have the file, the one in `~/.config/chartui/` is
used: copy the old one over it by hand if that is the one you want.

## A setting is not saved

- `CHARTUI_NO_CONFIG` is set, or the app was started with `--no-config`: nothing is read or
  saved.
- `CHARTUI_CONFIG` points to another file. Check which file is in use.
- A value given on the command line holds for one session and is written only when something
  else triggers a save.

## The app says the settings file is broken

A file that could not be parsed was moved to `<name>.broken-<timestamp>` in the same directory,
and the app continued with the defaults. The original content is in that file; fix it, rename it
back and start again.

## No notification when an alert triggers

- The terminal bell is the default. A desktop notification exists on macOS only.
- `CHARTUI_NO_NOTIFY` turns every notification off.
- A Telegram, Discord or Slack message needs the matching environment variables; see
  [Configuration](CONFIGURATION.md#environment-variables).
- An event alert (`vol>`, `emacross`, `stflip`, `turn`) made after its event has already happened
  on the chart waits for the next candle, brick or bar.
- A `repeat` alert that has fired waits until the price or the indicator has left its level
  again; an alert without `repeat` fires once and stays in the list as *triggered*.
- An alert with a lifetime (`2h`) is dropped when the time is over; the Alerts window (`A`)
  shows what is left.

## The backtest numbers are not what I expected

- A backtest runs over the series as shown on the chart: the candles merged by the time zoom,
  or the bricks, lines, columns or bars of a price-based chart. The window's title says how many
  it counted; the candle that is still forming is left out.
- Every trade pays the fee and the slippage on both of its sides (0.04% and none by default).
  `f`, `x` and `d` in the backtest window change them, and the result follows at once.
- With `d` set to `long only` or `short only` a signal of the other side closes the position
  and opens nothing; such a signal draws no arrow.

## The Ichimoku cloud ahead is gone

- The room for the cloud that lies ahead exists only at the live end. Scrolled back by one
  candle, the candles fill the plot again; press `End` (`G`) or `Space` to return.
- The room is 26 candles' worth, but never more than a quarter of the plot: on a wide candle
  only a few periods ahead are visible.

## No liquidation prints on the chart

- Press `n` (or `:liq`): the prints and the estimated bands share the toggle.
- A print comes from the exchange's stream while the app is running. Nothing is marked for the
  time before the app was started, and only the newest 40 per symbol are kept.
- Prints under 10,000 USDT are left out.

## A session line is not where I expected

- London and New York keep their own clocks, so they move in UTC twice a year: New York opens at
  14:30 UTC in winter and at 13:30 UTC in summer. Versions before 0.14.0 drew them at fixed UTC
  times (London 08:00-16:00, New York 13:30-21:30).
- The time axis is in local time, so a session that opens at 09:30 in New York stands at 12:30 on
  a machine set to winter time in Central Europe (15:30 there).
- Session lines are drawn on timeframes up to 4h only (`Z` or `:sessions` turns them on).
- A session of the settings file is left out when its name has other characters than capital
  letters and digits, when a time is not a clock time or when start and end are the same; see
  [Configuration](CONFIGURATION.md#sessions).

## The replay ends by itself, or paper trading does not open in a replay

A replay ends when the timeframe or the symbol changes, when a date range is opened, when the
newest candle is played, and when the series was loaded again and no longer holds the candle of
the replay; a message says so in each case. `J` (paper trading) and `P` (tracked position) are
closed during a replay because they trade at the live price: end the replay with `Esc` first.
Alerts that read candles do not fire during a replay; price alerts do.

## An exported file is not in Downloads

Every export goes to `~/Downloads`, or to `CHARTUI_EXPORT_DIR` when it is set. If no CSV file
is written, the chart had no candles at that moment; `:export html` and `:export png` draw the
screen anew, never smaller than 80 by 24 cells, and always write a file.

## The PNG image does not look like my terminal

- The image does not contain the font of your terminal: a PNG file holds pixels, and the
  application has no access to them. The screen is drawn again with a vector font of its own,
  16 by 32 pixels to a cell. Colours, layout and every character are those of the screen.
- A character the font does not know is drawn as an empty frame; heavy box-drawing lines are
  drawn like light ones.
- Bold text is drawn with thicker strokes, underlined and dim text as the styles say. Blinking
  text is drawn like plain text.

## The timeframe changed after I used the date range

When the current timeframe cannot show the range (too many candles, or fewer than three), the
app picks the finest timeframe that fits and stays on it after you return to live data. This is
intended; press `1`–`9` or use `:tf` to go back.

## The live account shows "off"

The account is read-only and optional. It needs `CHARTUI_API_KEY` and `CHARTUI_API_SECRET` in
the environment of the app, with a key that has **Read** permission only. In the Portfolio window
(`O`), `y` refreshes it.

## A message is shown in the other language

A text that was stored while data was loading (an error kept with a series) stays in the
language it was written in until that series fetches again. Press `r`.

## In a container the settings are gone, the clock shows UTC or an export is missing

A container started with `--rm` is deleted when the application exits, with the settings, the
paper journal and the exported files written inside it. Mount a folder over the settings
(`-v ~/.config/chartui:/root/.config/chartui`), pass `CHARTUI_EXPORT_DIR` with a mounted folder
behind it, and `TZ` for the clock. The commands are in
[docs/DEVELOPMENT.md](DEVELOPMENT.md#docker-image).
