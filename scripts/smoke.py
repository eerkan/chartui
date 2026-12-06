#!/usr/bin/env python3
"""chartui smoke test: runs the real binary in a pseudo terminal (pty), sends key and mouse
events and checks the expected results by rebuilding every frame.

    scripts/smoke.py              # target/release/chartui, else target/debug/chartui
    scripts/smoke.py <binary>     # a specific binary

Uses live exchange data (needs the network). Tests terminal input, mouse capture, window
resizing, switching the interface language (`:lang tr`, `:lang en`) and a clean exit; the
interface itself is covered by `cargo test --features dev` on sample data. Standard library
only (macOS/Linux).
"""

import codecs
import fcntl
import os
import pty
import re
import select
import shutil
import signal
import subprocess
import struct
import sys
import termios
import time
import zlib
import tempfile

ROWS, COLS = 52, 200
FRAME_END = "\x1b[?25l"  # ratatui hides the cursor at the end of every frame
CSI = re.compile(r"\x1b\[([0-9;?<>=]*)([ -/]*)([@-~])")
# The smoke test is a black box: when account keys or notification targets are configured the
# child process must not see them (no signed request, no webhook is sent).
PRIVATE_ENV = (
    "CHARTUI_API_KEY",
    "CHARTUI_API_SECRET",
    "CHARTUI_WEBHOOK_URL",
    "CHARTUI_TELEGRAM_TOKEN",
    "CHARTUI_TELEGRAM_CHAT",
    # The names of before the project was renamed: the binary reads them too
    "TUI_BTC_API_KEY",
    "TUI_BTC_API_SECRET",
    "TUI_BTC_WEBHOOK_URL",
    "TUI_BTC_TELEGRAM_TOKEN",
    "TUI_BTC_TELEGRAM_CHAT",
    "TUI_BTC_COLOR",
    "TUI_BTC_CONFIG",
    "TUI_BTC_EXPORT_DIR",
    "TUI_BTC_NO_CONFIG",
    "TUI_BTC_NO_NOTIFY",
    "TUI_BTC_PAPER",
)
TURKISH_LETTERS = "çğıöşüÇĞİÖŞÜ"


class Screen:
    """Rebuilds the text frame of the terminal (cursor position + written characters)."""

    def __init__(self, rows, cols):
        self.resize(rows, cols)

    def resize(self, rows, cols):
        self.rows, self.cols = rows, cols
        self.grid = [[" "] * cols for _ in range(rows)]
        self.x = self.y = 0

    def feed(self, text):
        i, n = 0, len(text)
        while i < n:
            ch = text[i]
            if ch == "\x1b":
                m = CSI.match(text, i)
                if m:
                    params, _, final = m.groups()
                    if final in "Hf":  # cursor position (1-based)
                        parts = params.split(";")
                        self.y = max(0, int(parts[0] or 1) - 1)
                        self.x = max(0, int(parts[1]) - 1) if len(parts) > 1 and parts[1] else 0
                    i = m.end()
                    continue
                i += 2  # a two-character escape sequence: ignore
                continue
            if ch == "\n":
                self.y += 1
                self.x = 0
            elif ch == "\r":
                self.x = 0
            elif ord(ch) >= 0x20:
                if 0 <= self.y < self.rows and 0 <= self.x < self.cols:
                    self.grid[self.y][self.x] = ch
                self.x += 1
            i += 1

    def lines(self):
        return ["".join(row) for row in self.grid]


class App:
    def __init__(self, binary, rows, cols, env=None):
        self.results = []
        self.frames = []
        pid, fd = pty.fork()
        if pid == 0:  # child
            os.environ["TERM"] = "xterm-256color"
            os.environ["COLORTERM"] = "truecolor"
            # The names of the project and the ones of before it was renamed: a binary of
            # either name must not read the user's settings or send a notification
            for name in PRIVATE_ENV:
                os.environ.pop(name, None)
            os.environ["CHARTUI_NO_CONFIG"] = os.environ["TUI_BTC_NO_CONFIG"] = "1"
            os.environ["CHARTUI_NO_NOTIFY"] = os.environ["TUI_BTC_NO_NOTIFY"] = "1"
            os.environ.update(env or {})
            try:
                os.execv(binary, [binary])
            finally:
                os._exit(127)
        self.pid, self.fd = pid, fd
        self.raw = bytearray()
        self.pending = ""
        self.decode = codecs.getincrementaldecoder("utf-8")("replace")
        self.screen = Screen(rows, cols)
        self.resize(rows, cols)
        time.sleep(0.2)

    def resize(self, rows, cols):
        """Resizes the window (rows, cols). The screen model is reset too: the application redraws
        the whole frame in the new size."""
        fcntl.ioctl(self.fd, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))
        self.screen.resize(rows, cols)
        self.pending = ""

    def _read(self, timeout):
        ready, _, _ = select.select([self.fd], [], [], timeout)
        if not ready:
            return False
        try:
            data = os.read(self.fd, 65536)
        except OSError:
            return False
        if not data:
            return False
        self.raw += data
        self.pending += self.decode.decode(data)
        # Apply the completed frames to the screen
        pieces = self.pending.split(FRAME_END)
        for piece in pieces[:-1]:
            self.screen.feed(piece)
            self.frames.append(self.screen.lines())
        self.pending = pieces[-1]
        return True

    def pump(self, seconds):
        end = time.time() + seconds
        while time.time() < end:
            self._read(min(0.1, end - time.time()))

    def wait_for(self, predicate, timeout, what):
        """Waits until `predicate(frame rows)` holds."""
        end = time.time() + timeout
        seen = max(0, len(self.frames) - 1)
        while time.time() < end:
            while seen < len(self.frames):
                lines = self.frames[seen]
                seen += 1
                if predicate(lines):
                    return lines
            self._read(0.2)
        return None

    def send(self, text):
        os.write(self.fd, text.encode("utf-8"))

    def frame(self):
        return self.frames[-1] if self.frames else []

    def text(self):
        return "\n".join(self.frame())

    def find(self, label):
        """Position `(col, row)` of the label in the frame (0-based)"""
        for y, line in enumerate(self.frame()):
            x = line.find(label)
            if x >= 0:
                return x, y
        return None

    def click(self, label):
        pos = self.find(label)
        if pos is None:
            return False
        x, y = pos
        self.motion(x + 1, y)
        time.sleep(0.15)
        self.send(f"\x1b[<0;{x + 2};{y + 1}M")
        time.sleep(0.1)
        self.send(f"\x1b[<0;{x + 2};{y + 1}m")
        return True

    def motion(self, x, y):
        self.send(f"\x1b[<35;{x + 1};{y + 1}M")

    def scroll(self, x, y, up=True, times=1):
        # The terminal is read between the events so that the application does not block while it
        # writes a frame: when it does, several events are handled in one batch and the zoom rate
        # limit (v0.10.0) applies only one of them.
        for _ in range(times):
            self.send(f"\x1b[<{64 if up else 65};{x + 1};{y + 1}M")
            self.pump(0.15)

    def drag(self, x0, x1, y):
        self.send(f"\x1b[<0;{x0 + 1};{y + 1}M")
        time.sleep(0.15)
        step = 6 if x1 > x0 else -6
        for x in range(x0, x1, step):
            self.send(f"\x1b[<32;{x + 1};{y + 1}M")
            time.sleep(0.06)
        self.send(f"\x1b[<0;{x1 + 1};{y + 1}m")

    def reap(self, timeout):
        """Waits for the process to exit (without blocking). Returns the exit code or None."""
        end = time.time() + timeout
        while True:
            try:
                pid, status = os.waitpid(self.pid, os.WNOHANG)
            except ChildProcessError:
                return 0
            if pid:
                return os.waitstatus_to_exitcode(status)
            if time.time() >= end:
                return None
            self._read(0.05)

    def kill(self):
        """Kills the process; reports when it is stuck in the kernel, never blocks."""
        try:
            os.kill(self.pid, 9)
        except (ProcessLookupError, OSError):
            return
        if self.reap(3) is None:
            print(f"  ! pid {self.pid} did not exit within 3 seconds of SIGKILL (kernel 'exiting' state)")
            LEAKED.append(self.pid)

    # ---- checks -----------------------------------------------------------------
    def check(self, name, ok, detail=""):
        self.results.append((name, bool(ok)))
        mark = "✓" if ok else "✗"
        print(f"  {mark} {name}" + (f"   ({detail})" if detail and not ok else ""), flush=True)
        return bool(ok)

    def expect(self, name, needle, timeout=5):
        lines = self.wait_for(lambda ls: any(needle in l for l in ls), timeout, name)
        if lines is None:
            tail = " | ".join(l.strip() for l in self.frame()[:6] if l.strip())[:200]
            return self.check(name, False, f"{needle!r} not seen; frame: {tail}")
        return self.check(name, True)


def decode_png(data):
    """Width, height and the decoded bytes of a PNG file; empty bytes when zlib rejects it."""
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        return 0, 0, b""
    at, size, stream = 8, (0, 0), b""
    while at + 12 <= len(data):
        (length,) = struct.unpack(">I", data[at:at + 4])
        kind, body = data[at + 4:at + 8], data[at + 8:at + 8 + length]
        if kind == b"IHDR":
            size = struct.unpack(">II", body[:8])
        elif kind == b"IDAT":
            stream += body
        at += 12 + length
    try:
        return size[0], size[1], zlib.decompress(stream)
    except zlib.error:
        return size[0], size[1], b""


def chart_point(app):
    """A safe point inside the chart: below the info strip, left of the price axis"""
    return (app.screen.cols // 3, 26)


def candle_body_width(app):
    """Widest filled block side by side in the chart = column width of a candle body (zoom level).

    The depth bars of the side panel, the header and the footer are not counted. From three
    columns on there is a gap between touching bodies, so the blocks do not merge.
    """
    cols = app.screen.cols * 3 // 5
    best = 0
    for row in app.frame()[3:-3]:
        run = 0
        for ch in row[:cols]:
            run = run + 1 if ch == "█" else 0
            best = max(best, run)
    return best


def chart_right_edge(app):
    """The column just right of the chart area (price axis included): the left edge (`│`) of the
    side panel when it is open, else the right end of the screen. Axis labels end left of it."""
    title = app.find("ORDER BOOK")
    frame = app.frame()
    if title and title[1] + 1 < len(frame):
        border = frame[title[1] + 1].rfind("│", 0, title[0])
        if border > 0:
            return border
    return app.screen.cols


def axis_labels(app):
    """The `hh:mm` labels of the time axis row (the row right above the footer shortcut bar) and
    the row itself. The price axis on the right and the side panel are not counted."""
    frame = app.frame()
    y = len(frame) - 3
    row = frame[y][: chart_right_edge(app)] if 0 <= y < len(frame) else ""
    return re.findall(r"\d\d:\d\d", row), row


def axis_step_minutes(labels):
    """Typical spacing of the hour labels on the time axis (minutes; the most frequent difference,
    else `None`): the measure of the zoom level. Counting columns is of no use here because the
    candle body is drawn without a gap at two columns; the label spacing grows at every level
    (1, 2, 4 hours on 15m). The crosshair's time label may cover a label on the axis; the most
    frequent difference is not affected by that."""
    gaps = [int(b[:2]) * 60 + int(b[3:]) - int(a[:2]) * 60 - int(a[3:]) for a, b in zip(labels, labels[1:])]
    gaps = [g % 1440 or 1440 for g in gaps]
    return max(set(gaps), key=gaps.count) if gaps else None


LEAKED = []


class _Timeout(Exception):
    pass


def _on_alarm(signum, frame):
    raise _Timeout("global time limit")


def main():
    # The tool never blocks forever (the ghost needle watch takes 75 seconds; a typical run is 2 minutes)
    signal.signal(signal.SIGALRM, _on_alarm)
    signal.alarm(300)
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    binary = sys.argv[1] if len(sys.argv) > 1 else next(
        (p for p in (f"{root}/target/release/chartui", f"{root}/target/debug/chartui") if os.path.exists(p)),
        None,
    )
    if not binary:
        sys.exit("binary not found: run `cargo build --release` first")
    # Export files go to a temporary directory, not to the user's Downloads folder
    export_dir = tempfile.mkdtemp(prefix="chartui-smoke-")
    print(f"smoke test: {binary}  ({COLS}x{ROWS} pseudo terminal)")

    # The version inside the application must equal the `--version` output
    plain_env = {k: v for k, v in os.environ.items() if k not in PRIVATE_ENV}
    pkg_version = subprocess.run([binary, "--version"], capture_output=True, text=True, env=plain_env).stdout.split()[-1]
    app = App(
        binary,
        ROWS,
        COLS,
        env={"CHARTUI_EXPORT_DIR": export_dir, "TUI_BTC_EXPORT_DIR": export_dir},
    )
    try:
        print("\n[startup]")
        lines = app.wait_for(
            lambda ls: any((" WS " in l or " REST " in l) for l in ls) and any(" candle" in l for l in ls) and any("█" in l for l in ls),
            25,
            "connection",
        )
        if not app.check("live data loads and the chart is drawn", lines is not None,
                         " | ".join(l.strip() for l in app.frame()[:6] if l.strip())[:160]):
            raise SystemExit(1)
        app.check("the order book is filled", any("ORDER BOOK" in l for l in app.frame()))
        app.expect("the trade tape fills", "RECENT TRADES")
        app.wait_for(lambda ls: any(re.search(r"\d\d:\d\d:\d\d\s+[\d,]+\.\d\d?\s?[▲▼]", l) for l in ls), 12, "tape")
        app.check("the tape has a real trade row", bool(re.search(r"\d\d:\d\d:\d\d\s+[\d,]+\.\d", app.text())))

        print("\n[mouse]")
        x, y = chart_point(app)
        # In the first seconds the history loader is busy in the background and the layout still
        # moves (the info strip grows while the first data comes in), so one motion event can
        # land outside the plot: the pointer is moved again until the crosshair is seen
        cross = None
        end = time.time() + 10
        while cross is None and time.time() < end:
            app.motion(x, y)
            cross = app.wait_for(lambda ls: any("┼" in l for l in ls), 2, "crosshair")
        app.check("motion → crosshair", cross is not None,
                  " | ".join(l.strip() for l in app.frame()[:6] if l.strip())[:160])
        app.check("horizontal crosshair line", "┈" in app.text())

        # The screen must not freeze while the mouse keeps moving: the event loop used to drain the
        # queue without drawing a frame, so no frame was drawn until the mouse stopped.
        base = len(app.frames)
        until = time.time() + 1.2
        n = 0
        while time.time() < until:
            app.send(f"\x1b[<35;{x - 20 + (n * 2) % 40};{y}M")
            n += 1
            app.pump(0.012)
        during = len(app.frames) - base
        app.check("frames keep flowing during mouse motion", during >= 15, f"{during} frames in 1.2 s")
        # Wheel up zooms in: in four notches the body grows by exactly four columns; wheel down undoes it
        before = candle_body_width(app)
        app.scroll(x, y, up=True, times=4)
        time.sleep(1.0)
        app.pump(0.5)
        after = candle_body_width(app)
        app.check("wheel up widens the candles (zoom in)", after == before + 4, f"body {before} → {after} columns")
        app.scroll(x, y, up=False, times=4)
        time.sleep(0.5)
        app.pump(0.4)
        app.check("wheel down narrows the candles (zoom out)", candle_body_width(app) == before,
                  f"body {after} → {candle_body_width(app)} columns")

        app.drag(x - 30, x + 60, y)  # dragging right pulls in history
        app.expect("drag right → scrolls into history", "[HISTORY]")
        app.send("G")
        gone_hist = app.wait_for(lambda ls: not any("[HISTORY]" in l for l in ls), 5, "live end")
        app.check("End/G returns to the live end", gone_hist is not None)

        app.click(" DOGE ")
        app.expect("clicking the DOGE tab", "DOGEUSDT")
        app.click(" 5m ")
        app.expect("clicking the 5m tab", "DOGEUSDT · 5m")
        app.click(" 1s ")
        app.expect("clicking the 1s tab", "DOGEUSDT · 1s", timeout=15)
        app.click("vol")
        app.expect("the volume switch turns off", "vol ○")
        app.click("vol")
        app.expect("the volume switch turns on", "vol ●")
        app.check(
            f"version in the footer (v{pkg_version})",
            f"v{pkg_version}" in app.text(),
        )

        app.click("help")
        app.expect("the help hint opens the help screen", "Keys & Shortcuts")
        app.check("version on the help screen", f"chartui v{pkg_version}" in app.text())
        app.send("\x1b[<0;10;30M")
        time.sleep(0.2)
        app.send("\x1b[<0;10;30m")
        gone = app.wait_for(lambda ls: not any("Keys & Shortcuts" in l for l in ls), 5, "help closes")
        app.check("a click closes the help", gone is not None)

        print("\n[keyboard]")
        app.send("k")
        time.sleep(1.5)
        app.pump(0.5)
        app.check("k: previous symbol (BTC)", "BTCUSDT" in app.text())
        app.send("2")
        time.sleep(1.5)
        app.pump(0.5)
        app.check("a number key selects the timeframe (2 → 1d)", "BTCUSDT · 1d" in app.text())
        app.send("l")
        time.sleep(1.5)
        app.pump(0.5)
        app.check("l: next timeframe (4h)", "BTCUSDT · 4h" in app.text())
        # The legend line names the pair and the timeframe with the values of its candle once
        # the series is on the chart (the line also exists while the series is "loading data")
        def chart_drawn(label):
            return app.wait_for(lambda ls, label=label: any(label in l and " O " in l for l in ls), 15, label)

        # The plain arrows scroll and keep the timeframe; Shift with an arrow changes it. At the
        # live end there is nothing to scroll forward to: the left arrow goes into the history
        # first (the legend says so) and the right one comes back. The arrows pan candles, so
        # the 4h series is waited for
        def legend_head():
            return " | ".join(l.strip() for l in app.frame()[:8] if "USDT ·" in l)[:160]

        def settle():
            time.sleep(0.6)
            app.pump(0.4)

        chart_drawn("BTCUSDT · 4h")
        live = axis_labels(app)[1]
        app.send("\x1b[D")
        settle()
        first = axis_labels(app)[1]
        app.check(
            "the plain left arrow scrolls into the history and keeps the timeframe",
            "BTCUSDT · 4h" in app.text() and "[HISTORY]" in app.text(),
            legend_head(),
        )
        app.send("\x1b[D")
        settle()
        deeper = axis_labels(app)[1]
        # One step back returns to the row the first arrow left; the second goes to the live end
        app.send("\x1b[C")
        settle()
        app.check(
            "the plain right arrow scrolls back one step and keeps the timeframe",
            "BTCUSDT · 4h" in app.text()
            and "[HISTORY]" in app.text()
            and axis_labels(app)[1] == first,
            f"{deeper[:40]} then {axis_labels(app)[1][:40]}",
        )
        app.send("\x1b[C")
        settle()
        app.check(
            "the plain right arrow returns to the live end",
            "BTCUSDT · 4h" in app.text()
            and "[HISTORY]" not in app.text()
            and axis_labels(app)[1] == live,
            legend_head(),
        )
        # Shift with an arrow changes the timeframe; the new one is on the chart when its legend
        # names it with the values of its candle
        app.send("\x1b[1;2D")
        previous = chart_drawn("BTCUSDT · 1d")
        app.check("Shift+Left: the previous timeframe (1d)", previous is not None,
                  " | ".join(l.strip() for l in app.frame()[:8] if "USDT ·" in l)[:160])
        app.send("\x1b[1;2C")
        back = chart_drawn("BTCUSDT · 4h")
        app.check("Shift+Right: the next timeframe (4h)", back is not None,
                  " | ".join(l.strip() for l in app.frame()[:8] if "USDT ·" in l)[:160])
        app.send("j")
        time.sleep(1.5)
        app.pump(0.5)
        app.check("j: next symbol (DOGE)", "DOGEUSDT · 4h" in app.text())
        app.send("0")
        time.sleep(1.0)
        app.pump(0.5)
        app.check("an invalid digit is ignored", "DOGEUSDT · 4h" in app.text())
        for key in "+-[]vaebuiiicLVFptf ":
            app.send(key)
            time.sleep(0.22)
        app.pump(0.8)
        app.send("f")  # mouse on again
        time.sleep(0.2)
        app.send("p")  # side panel on again
        time.sleep(0.2)
        app.send("G")  # live end
        app.pump(0.8)
        app.check("the application is alive after all v4 shortcuts", "DOGEUSDT" in app.text())

        print("\n[bar replay]")
        # The note on the time axis counts the candles left to play
        def left():
            for line in app.frame():
                m = re.search(r"REPLAY · (\d+) candles? left", line)
                if m:
                    return int(m.group(1))
            return None

        app.send(":")
        app.send("replay 100\r")
        app.expect(":replay 100 cuts the chart a hundred candles back", "REPLAY · 100 candles left", timeout=8)
        app.check("the replay is badged in the legend", "[REPLAY]" in app.text())
        app.check("the candle countdown is not drawn in a replay", "close " not in app.text())
        app.send("\x1b[C")
        app.expect("the right arrow steps the replay on", "REPLAY · 99 candles left", timeout=5)
        app.send("\x1b[D")
        app.expect("the left arrow steps the replay back", "REPLAY · 100 candles left", timeout=5)
        app.send(" ")
        app.expect("Space plays the replay and shows its speed", "600 ms", timeout=5)
        moved = app.wait_for(lambda ls: left() is not None and left() < 100, 6, "playing")
        app.check("a playing replay advances by itself", moved is not None, f"{left()} left")
        app.send(" ")
        time.sleep(0.3)
        app.pump(0.3)
        paused = left()
        app.pump(1.5)
        app.check(
            "a second Space pauses the replay",
            paused is not None and left() == paused,
            f"{paused} then {left()}",
        )
        app.send("}")
        app.expect("} quickens the replay", "350 ms", timeout=5)
        # Esc leaves the replay, not the application; G ends it and goes to the live end
        app.send("\x1b")
        # (the command that follows proves that the application is still running)
        app.expect("Esc ends the replay and stays in the application", "Replay off: live data", timeout=5)
        # Paper trading works at the live price: it is closed during a replay
        app.send(":")
        app.send("replay 5\r")
        app.expect(":replay 5 cuts the chart five candles back", "REPLAY · 5 candles left", timeout=8)
        app.send("J")
        app.expect("J is refused during a replay", "Paper trading and positions are off during a replay", timeout=5)
        app.check("the paper window stays closed", "Paper Trading" not in app.text())
        app.send("G")
        gone = app.wait_for(lambda ls: not any("[REPLAY]" in l for l in ls), 5, "replay ends")
        app.check("G ends the replay at the live end", gone is not None and "close " in app.text())

        print("\n[v4 windows: search, scanner, portfolio, command, alert, position]")
        app.send("/")
        app.expect("the symbol search window opens", "Search / Add Symbol")
        app.send("SOL")
        app.expect("the search finds SOLUSDT", "SOLUSDT")
        app.send("\r")
        app.expect("SOLUSDT is added and selected", "SOLUSDT", timeout=10)
        app.send("S")
        app.expect("the market scanner opens", "Market Scanner")
        app.expect("the scanner fills with live data", "Gainers", timeout=10)
        app.send("\x1b")
        time.sleep(0.3)
        app.send("O")
        app.expect("the portfolio summary opens", "Local Portfolio Summary")
        app.expect("the live account is off when no key is configured", "read-only): off")
        app.send("\x1b")
        time.sleep(0.3)
        app.send(":")
        app.send("tf 15m\r")
        app.expect("the command palette changes the timeframe (:tf 15m)", "SOLUSDT · 15m", timeout=10)
        app.send("A")
        app.expect("the alert window opens", "Alerts · ")
        app.send("\x1b")
        app.wait_for(lambda ls: not any("Alerts · " in l for l in ls), 5, "alerts close")
        app.send("P")
        app.expect("the R:R position window opens", "R:R Calculator")
        app.send("\x1b")
        app.wait_for(lambda ls: not any("R:R Calculator" in l for l in ls), 5, "position closes")

        # Zoom is measured by the number of columns a candle takes: in the default drawing the
        # body is 2 columns and every notch adds exactly one column (the old zoom produced empty
        # columns and dead notches).
        print("\n[zoom and date range]")
        # The timeframe has just changed: nothing is measured before the new series is loaded (on
        # a slow network the chart is empty)
        ready = app.wait_for(lambda ls: candle_body_width(app) >= 2, 25, "chart ready")
        app.check("the chart is loaded before the zoom measurement", ready is not None,
                  " | ".join(l.strip() for l in app.frame()[:4] if l.strip())[:160])
        # The level is brought to a known point: first to the nearest (14 columns; this also turns
        # merging off), then 11 notches back (default 3 columns). "Widest = single column" is no
        # longer true: beyond single columns `-` merges the candles.
        for _ in range(40):
            app.send("+")
        for _ in range(11):
            app.send("-")
        app.pump(0.8)
        base_w = candle_body_width(app)
        app.check("the candle body is 2 columns in the default drawing", base_w == 2, f"body {base_w} columns")
        # The time axis shows hour labels at every zoom level (also when there is no range note)
        labels, row = axis_labels(app)
        app.check("the time axis shows hour labels", len(labels) >= 3, f"{len(labels)} labels on the axis: {row.strip()[:90]}")
        for _ in range(7):
            app.send("+")
        app.pump(0.8)
        wide = candle_body_width(app)
        app.check("+ widens the candle by exactly one column per notch", wide == base_w + 7, f"body {base_w} → {wide} columns")
        far, _ = axis_labels(app)
        app.check("every candle carries its time at the nearest level", len(far) >= 3, f"{len(far)} labels on the axis")
        for _ in range(7):
            app.send("-")
        app.pump(0.8)
        app.check("- takes the zoom back one notch at a time", candle_body_width(app) == base_w, f"body {candle_body_width(app)} columns")

        # Zooming out beyond single-column candles merges them ([×N] in the legend) and the time
        # axis stays labelled; zooming in brings the candles back one by one. The first step
        # beyond single columns is always a 2-by-2 merge.
        app.send("--")  # from the default 3 columns to a single column
        app.pump(0.8)
        single, _ = axis_labels(app)
        app.send("-")
        app.pump(0.8)
        merged, row = axis_labels(app)
        has_badge = any("[×2]" in l for l in app.frame())
        app.check("zooming out at the farthest level merges the candles ([×2])", has_badge and len(merged) >= 3,
                  f"[×2] {'present' if has_badge else 'missing'}, {len(merged)} labels on the axis: {row.strip()[:90]}")
        app.send("+")
        back = app.wait_for(lambda ls: not any("[×" in l for l in ls), 5, "merge off")
        app.check("zooming in shows the candles one by one", back is not None)
        for _ in range(2):
            app.send("+")
        app.pump(0.8)
        app.check("the merge check returns to the default level", candle_body_width(app) == base_w, f"body {candle_body_width(app)} columns")

        # The trackpad sends dozens of events in one swipe. If all of them were applied the zoom
        # would stick to one end (30 events = the lowest level); since time is left between the
        # notches, a flood of one-shot events applies a single notch only.
        x, y = chart_point(app)
        app.motion(x, 3)  # cursor outside the chart: the crosshair does not cover the time axis
        step = axis_step_minutes(axis_labels(app)[0])
        app.send("".join(f"\x1b[<65;{x + 1};{y + 1}M" for _ in range(30)))
        app.pump(0.8)
        flood = axis_step_minutes(axis_labels(app)[0])
        app.check("a wheel flood (30 events) applies a single notch", step is not None and flood == 2 * step,
                  f"label spacing {step} → {flood} minutes")
        app.send("".join(f"\x1b[<64;{x + 1};{y + 1}M" for _ in range(30)))
        app.pump(0.8)
        back = axis_step_minutes(axis_labels(app)[0])
        app.check("undoing the flood returns to the default level", back == step, f"label spacing {back} minutes (start {step})")

        app.send("\x1b[1;2A")  # Shift+↑: price scale
        app.expect("Shift+↑ enlarges the price scale", "[SCALE ×")
        app.send("\x1b[6~")  # PgDn: pans the scale
        app.pump(0.4)
        app.send("z")
        fit = app.wait_for(lambda ls: not any("[SCALE" in l for l in ls), 5, "fit")
        app.check("z: the price scale returns to the automatic range", fit is not None)

        app.send("d")
        app.expect("d: the date range window opens", "Date Range")
        app.send("\x15" + "99.99.9999\r")  # clear with Ctrl+U, an invalid date, Enter
        app.expect("the window stays open on an invalid date and shows the error", "Could not parse start")
        app.send("w")  # preset: last week
        app.expect("the preset plans a range", "7 days · 15m")
        app.send("\r")
        app.expect("the date range is loaded from history", "[RANGE]", timeout=20)
        app.expect("the range view reminds of the live return", "Space: live")
        app.send(" ")
        back = app.wait_for(lambda ls: not any("RANGE" in l for l in ls), 10, "live return")
        app.check("Space: back to live data", back is not None)
        app.send(":")
        app.send("date\r")
        app.expect("the :date command opens the window", "Date Range")
        app.send("\x1b")
        app.wait_for(lambda ls: not any("Date Range" in l for l in ls), 5, "window closes")

        # Price axis: % (percent) and L (log) are independent switches and can be on together.
        # L may have been pressed in an earlier section; the checks start from a known state.
        print("\n[scale]")
        for key, badge in (("%", "[%]"), ("L", "[LOG]")):
            if any(badge in l for l in app.frame()):
                app.send(key)
        reset = app.wait_for(lambda ls: not any("[%]" in l or "[LOG]" in l for l in ls), 5, "initial scales")
        app.check("the scales are brought to the standard state", reset is not None)

        app.send("%")
        app.expect("% turns on the percent axis", "[%]")
        app.check("the percent axis does not turn on the log scale", not any("[LOG]" in l for l in app.frame()))
        app.send("L")
        app.expect("L adds the log scale; both together", "LOG %")
        app.send("%")
        gone_pct = app.wait_for(lambda ls: not any("[%]" in l for l in ls), 5, "percent off")
        app.check("% turns the percent axis off on the second press", gone_pct is not None)
        app.expect("the log scale stays on", "[LOG]")
        app.send("L")
        gone_log = app.wait_for(lambda ls: not any("[LOG]" in l for l in ls), 5, "log off")
        app.check("L turns the log scale off", gone_log is not None)
        app.send(":")
        app.send("percent\r")
        app.expect("the :percent command turns on the percent axis", "[%]")
        app.send(":")
        app.send("log\r")
        app.expect("the :log command turns on the log scale", "LOG %")
        app.send("%")
        app.send("L")
        reset = app.wait_for(lambda ls: not any("[%]" in l or "[LOG]" in l for l in ls), 5, "scale reset")
        app.check("the scales return to the standard state", reset is not None)

        # Ghost needle: now and then the Binance trade stream sends placeholder events with a
        # price and a quantity of zero (1-5 times a minute on BTCUSDT). Taken for trades they
        # zeroed the low of the last candle and stretched the price axis down to zero, turning the
        # chart into a giant needle; it healed with the next REST refresh. In no frame of the
        # watch window may a zero label (`0`/`0.0` ending at the right edge of the chart area)
        # appear on the price axis. The activity is sporadic, so the window is long; the check
        # passes when no event is seen in a run and never raises a false alarm.
        print("\n[ghost needle]")
        app.click(" BTC ")
        app.expect("the check runs on the BTC chart", "BTCUSDT · 15m", timeout=10)
        app.wait_for(lambda ls: candle_body_width(app) >= 2, 25, "chart ready")
        edge = chart_right_edge(app)
        base = len(app.frames)
        app.pump(75)
        zero_label = re.compile(r"(?<![\d.,])0(?:[.,]0+)?$")
        bad = [row.rstrip()[:edge] for lines in app.frames[base:] for row in lines[6:-3]
               if zero_label.search(row[:edge].rstrip())]
        app.check("no ghost needle down to zero in 75 seconds", not bad,
                  f"{len(bad)} rows; example: {[b[-40:] for b in bad[:2]]}")
        app.click(" SOL ")
        app.expect("after the check the chart returns to SOLUSDT", "SOLUSDT · 15m")

        print("\n[v5 windows: backtest, heatmap, correlation, multi-exchange, paper, settings]")
        app.send("U")
        app.expect("Supertrend + ATR turns on", "ATR ")
        app.send("M")
        app.expect("Divergence markers turn on", "DIV")
        app.send(".")
        app.expect("the order book price grouping works", "ORDER BOOK [×10]")
        app.send(",")
        app.wait_for(lambda ls: not any("ORDER BOOK [×10]" in l for l in ls), 5, "book reset")

        for key, label, needle in [
            ("B", "the quick backtest opens", "Quick Backtest"),
            ("H", "the market heatmap opens", "Market Heatmap"),
            ("K", "the correlation matrix opens", "Correlation Matrix"),
            ("X", "the multi-exchange arbitrage window opens", "Multi-Exchange"),
            ("J", "the paper trading & journal window opens", "Paper Trading"),
            ("I", "the indicator period settings open", "Indicator Period Settings"),
        ]:
            app.send(key)
            app.expect(label, needle, timeout=8)
            app.send("\x1b")
            app.wait_for(lambda ls, n=needle: not any(n in l for l in ls), 5, f"{needle} closes")

        print("\n[export: the interface keeps responding]")
        app.send("\x13")  # Ctrl+S: candles CSV
        app.expect("Ctrl+S writes the CSV and confirms", "Saved:", timeout=8)
        app.send("?")
        app.expect("the interface responds after the CSV export", "Keys & Shortcuts")
        app.send("\x1b")
        app.wait_for(lambda ls: not any("Keys & Shortcuts" in l for l in ls), 5, "help closes")
        app.send(":")
        app.send("export png\r")
        app.expect(":export png writes the image and confirms", ".png", timeout=8)
        app.send("?")
        app.expect("the interface responds after the PNG export", "Keys & Shortcuts")
        app.send("\x1b")
        app.wait_for(lambda ls: not any("Keys & Shortcuts" in l for l in ls), 5, "help closes")
        app.send("J")
        app.expect("the paper window opens", "Paper Trading")
        app.send("e")  # the journal is empty: an error toast follows, but the application must not hang
        app.expect("Paper `e` on an empty journal gives an error", "no paper trades to export", timeout=8)
        app.send("\x1b")
        app.wait_for(lambda ls: not any("Paper Trading" in l for l in ls), 5, "paper closes")
        app.send("?")
        app.expect("the interface responds after the paper export", "Keys & Shortcuts")
        app.send("\x1b")
        app.wait_for(lambda ls: not any("Keys & Shortcuts" in l for l in ls), 5, "help closes")

        print("\n[v6: depth, funding, radar, overlays, strategy matrix, workspace presets]")
        for key, label, title, loaded in [
            ("E", "E: the order book depth chart opens", "Order Book Depth", "10 bp band"),
            ("N", "N: the funding history opens", "Funding History", " days) total"),
        ]:
            app.send(key)
            app.expect(label, title, timeout=8)
            app.expect(f"{title}: live data fills in", loaded, timeout=20)
            app.send("\x1b")
            app.wait_for(lambda ls, t=title: not any(t in l for l in ls), 5, f"{title} closes")
        app.send("R")
        app.expect("R: the anomaly radar opens", "Anomaly Radar", timeout=8)
        app.send("\x1b")
        app.wait_for(lambda ls: not any("Anomaly Radar" in l for l in ls), 5, "radar closes")
        app.send(":")
        app.send("funding\r")
        app.expect("the :funding command opens the same window", "Funding History", timeout=8)
        app.send("\x1b")
        app.wait_for(lambda ls: not any("Funding History" in l for l in ls), 5, "funding closes")

        # Chart overlays: the badge appears when on and disappears when off
        badges = [("C", "ICH "), ("Y", "STR "), ("Z", "SES "), ("n", "LIQ ")]
        for key, badge in badges:
            app.send(key)
            app.expect(f"{key}: the {badge.strip()} overlay turns on", badge, timeout=5)
        for key, _ in badges:
            app.send(key)
            time.sleep(0.2)
        app.pump(0.6)
        app.check("the badges disappear when the overlays are off", not any(b in app.text() for _, b in badges))

        # Sub panes cycle: RSI → MACD → CVD → StochRSI → OI → off
        def sub_to(pred):
            for _ in range(7):
                app.pump(0.3)
                if pred(app.text()):
                    return True
                app.send("i")
                time.sleep(0.5)
            app.pump(0.3)
            return pred(app.text())

        app.check("i: the StochRSI sub pane opens", sub_to(lambda t: "StochRSI(" in t))
        app.check("i: the OI (open interest) sub pane opens", sub_to(lambda t: "Loading OI history" in t or "OI +" in t or "OI -" in t))
        app.send("i")
        gone = app.wait_for(
            lambda ls: not any("StochRSI(" in l or "Loading OI history" in l or "OI +" in l or "OI -" in l for l in ls),
            5,
            "sub pane off",
        )
        app.check("i: the sub pane closes", gone is not None)

        app.send("B")
        app.expect("B: the quick backtest opens", "Quick Backtest", timeout=8)
        app.send("m")
        app.expect("m: the strategy comparison matrix", "5-Strategy Comparison", timeout=8)
        app.expect("the matrix has a Sharpe column", "Sharpe")
        app.send("\x1b[B")  # ↓ one down
        app.send("\r")  # Enter: the selected strategy's detail
        detail = app.wait_for(lambda ls: not any("Comparison" in l for l in ls) and any("Quick Backtest · " in l for l in ls), 8, "matrix → detail")
        app.check("Enter: goes to the selected strategy's detail", detail is not None)
        app.send("\x1b")
        app.wait_for(lambda ls: not any("Quick Backtest" in l for l in ls), 5, "backtest closes")

        for cmd, label, needle in [
            ("ws save 2", ":ws save saves the current view to a workspace", "Saved:"),
            ("ws 2", ":ws loads the saved workspace", "Workspace"),
            ("ws reset 2", ":ws reset deletes the custom preset", "custom preset deleted"),
        ]:
            app.send(":")
            app.send(cmd + "\r")
            app.expect(label, needle, timeout=5)

        app.send("k")
        app.pump(0.6)

        print("\n[window size]")
        app.resize(30, 100)  # (rows, cols)
        app.pump(1.5)
        app.check("drawing continues on a narrow terminal", "USDT" in app.text() and not any("Terminal too small" in l for l in app.frame()),
                  " | ".join(l.strip() for l in app.frame()[:6] if l.strip())[:160])
        app.check("the rows adapt to the new height", all(len(l) == 100 for l in app.frame()) and len(app.frame()) == 30,
                  f"{len(app.frame())} rows")
        app.resize(18, 50)
        app.pump(1.5)
        app.check("warning on a too small terminal", any("Terminal too small" in l for l in app.frame()))
        app.resize(ROWS, COLS)
        app.pump(1.5)
        app.check("restored when grown back", "ORDER BOOK" in app.text())
        app.check("the frame returns to the old size", len(app.frame()) == ROWS and all(len(l) == COLS for l in app.frame()),
                  f"{len(app.frame())} rows")

        # Chart types: `c` cycles Candles, Heikin-Ashi, the line, Renko, Line Break, Kagi, Point &
        # Figure, range bars and volume bars; `:mode` picks one directly. A price-based chart
        # draws one unit per column, names itself in the legend and shows its size (the ATR of
        # the series, rounded; a volume for volume bars). The unit size commands show a chart and
        # set the size of its unit.
        print("\n[chart types]")
        app.send(":")
        app.send("mode candles\r")
        badges = ("[HA]", "[Line]", "[Renko", "[LB]", "[Kagi", "[P&F", "[Range", "[Volume")
        plain = app.wait_for(lambda ls: not any(b in l for l in ls for b in badges), 5, "candles")
        app.check("the chart starts as candles", plain is not None,
                  " | ".join(l.strip() for l in app.frame()[:8] if "USDT ·" in l)[:160])
        sized = re.compile(r"\[(Renko|Kagi|P&F|Range|Volume) [\d,.]+\]")
        counted = re.compile(r"(\d+) units? · (\d+) candles?")

        def legend_line():
            return next((l for l in app.frame() if "USDT ·" in l), "")

        def units_and_candles():
            m = counted.search(legend_line())
            return (int(m.group(1)), int(m.group(2))) if m else (0, 0)

        def price_chart_drawn(noun, one_at_most=False):
            # Units in the legend; a series whose price has not moved enough says so instead of
            # showing the loading spinner. A candle can close several bricks, columns or bars, so
            # only Line Break and Kagi, which take one unit from a candle, are bounded by the
            # number of candles
            units_n, candles_n = units_and_candles()
            drawn = units_n >= 1 and (not one_at_most or units_n <= candles_n)
            return drawn or f"No {noun} formed yet" in app.text()

        for expected, label in (("[HA]", "Heikin-Ashi"), ("[Line]", "the line chart")):
            app.send("c")
            app.expect(f"c turns the chart into {label}", expected)
        app.send("c")
        app.expect("c announces the Renko chart", "Chart type: Renko")
        renko = app.wait_for(lambda ls: "Renko" in sized.search(legend_line()).group(0) if sized.search(legend_line()) else False, 8, "renko badge")
        app.check("the legend names Renko and its brick size", renko is not None, legend_line().strip()[:120])
        app.check("Renko draws bricks or says that none has formed", price_chart_drawn("brick"),
                  " | ".join(l.strip() for l in app.frame()[4:8] if l.strip())[:200])
        app.send("c")
        app.expect("c turns Renko into Line Break", "Chart type: LB")
        lb = app.wait_for(lambda ls: "[LB]" in legend_line(), 8, "line break badge")
        app.check("the legend names Line Break", lb is not None, legend_line().strip()[:120])
        app.check("Line Break draws columns or says that none has formed", price_chart_drawn("column", True),
                  " | ".join(l.strip() for l in app.frame()[4:8] if l.strip())[:200])
        app.send("c")
        app.expect("c turns Line Break into Kagi", "Chart type: Kagi")
        kagi = app.wait_for(lambda ls: "Kagi" in sized.search(legend_line()).group(0) if sized.search(legend_line()) else False, 8, "kagi badge")
        app.check("the legend names Kagi and its reversal size", kagi is not None, legend_line().strip()[:120])
        app.check("Kagi draws lines or says that none has formed", price_chart_drawn("line", True),
                  " | ".join(l.strip() for l in app.frame()[4:8] if l.strip())[:200])
        for expected, name, noun in (("P&F", "P&F", "column"), ("Range", "Range", "bar"), ("Volume", "Volume", "bar")):
            app.send("c")
            app.expect(f"c turns the chart into {name}", f"Chart type: {expected}")
            drawn = app.wait_for(lambda ls, noun=noun: price_chart_drawn(noun), 8, f"{name} drawn")
            app.check(f"{name} draws units or says that none has formed", drawn is not None,
                      " | ".join(l.strip() for l in app.frame()[4:8] if l.strip())[:200])
            badge = app.wait_for(lambda ls, name=name: f"[{name} " in legend_line(), 8, f"{name} badge")
            app.check(f"the legend names {name} and its size", badge is not None, legend_line().strip()[:120])
        app.send("c")
        back = app.wait_for(lambda ls: not any(b in l for l in ls for b in badges), 8, "back to candles")
        app.check("c returns from volume bars to candles", back is not None, legend_line().strip()[:120])
        app.send(":")
        app.send("mode renko\r")
        app.expect("the :mode command picks Renko directly", "Chart type: Renko")
        app.send(":")
        app.send("mode brick\r")
        app.expect("an unknown chart type names the accepted ones", "Modes: candles, ha, line, renko, lb, kagi, pf, range, volume")
        app.check("an unknown chart type leaves the chart as it was", "Renko" in sized.search(legend_line()).group(0) if sized.search(legend_line()) else False,
                  legend_line().strip()[:120])
        for value, name in (("kagi", "Kagi"), ("lb", "LB"), ("pf", "P&F"), ("range", "Range"), ("volume", "Volume")):
            app.send(":")
            app.send(f"mode {value}\r")
            badge = app.wait_for(lambda ls, name=name: (f"[{name} " in legend_line() or f"[{name}]" in legend_line()), 8, f"{name} badge")
            app.check(f":mode {value} opens {name}", badge is not None, legend_line().strip()[:120])

        # The unit size commands: a size is kept for the pair and timeframe and marked in the
        # legend with a star; a multiple of the automatic size with `(Nx)`; `auto` clears both.
        # BTCUSDT 1m is selected first: a pair whose price moves by bricks of 250
        app.send(":")
        app.send("add BTC\r")
        app.send(":")
        app.send("tf 1m\r")
        on_btc = chart_drawn("BTCUSDT · 1m")
        app.check("BTCUSDT 1m is on the chart for the unit size commands", on_btc is not None,
                  legend_line().strip()[:120])
        app.send(":")
        app.send("renko 250\r")
        fixed = app.wait_for(
            lambda ls: re.search(r"Renko brick size: 250(\.0+)? \(fixed for BTCUSDT 1m\)", "\n".join(ls)), 8, "fixed size message")
        app.check(":renko 250 fixes the brick size", fixed is not None,
                  " | ".join(l.strip() for l in app.frame()[-3:] if l.strip())[-160:])
        star = app.wait_for(lambda ls: re.search(r"\[Renko 250(\.0+)? \*\]", legend_line()), 8, "fixed brick badge")
        app.check("the legend marks a fixed brick size with a star", star is not None, legend_line().strip()[:120])
        app.send(":")
        app.send("renko 2x\r")
        app.expect(":renko 2x multiplies the automatic size", "(2x the automatic size)")
        multiple = app.wait_for(lambda ls: legend_line().rstrip().endswith("(2x)]") or "(2x)]" in legend_line(), 8, "multiple badge")
        app.check("the legend marks a multiple of the automatic size", multiple is not None and "*" not in legend_line(),
                  legend_line().strip()[:120])
        app.send(":")
        app.send("renko auto\r")
        app.expect(":renko auto returns to the automatic size", "Renko brick size:")
        auto = app.wait_for(lambda ls: "(automatic)" in app.text(), 5, "automatic message")
        app.check(":renko auto says that the size is automatic again", auto is not None)
        app.send(":")
        app.send("renko wide\r")
        app.expect("an argument that is no size names the usage", "Usage: :renko <size | N x | auto>")
        app.send(":")
        app.send("vbar 50000\r")
        app.expect(":vbar sets the volume target and shows volume bars", "Volume bar size: 50.00K (fixed for BTCUSDT 1m)")
        target = app.wait_for(lambda ls: "[Volume 50.00K *]" in legend_line(), 8, "volume target badge")
        app.check("the legend names the volume target", target is not None, legend_line().strip()[:120])
        app.send(":")
        app.send("kagi\r")
        app.expect(":kagi without an argument shows the Kagi chart and its size", "Kagi line size:")
        app.send(":")
        app.send("mode candles\r")
        plain = app.wait_for(lambda ls: not any(b in l for l in ls for b in badges), 8, "candles again")
        app.check(":mode candles returns to candles", plain is not None, legend_line().strip()[:120])

        # Language: the default is English; `:lang tr` turns the whole screen Turkish (title,
        # footer, help, messages) and `:lang en` switches back. The exit button is clicked by its
        # label, so the section ends in English.
        print("\n[language: Turkish and back]")
        turkish_letters = sorted({c for c in app.text() if c in TURKISH_LETTERS})
        app.check("the English screen has no Turkish letters", not turkish_letters, ", ".join(turkish_letters))
        app.send(":")
        app.send("lang tr\r")
        app.expect(":lang tr reports in Turkish", "Dil: Türkçe", timeout=5)
        tr = app.wait_for(lambda ls: any("EMİR DEFTERİ" in l for l in ls), 5, "Turkish title")
        app.check("the order book title turns Turkish", tr is not None and "ORDER BOOK" not in app.text())
        app.check("the footer is Turkish", app.find("yardım") is not None and app.find("çıkış") is not None,
                  " | ".join(l.strip() for l in app.frame()[-3:] if l.strip())[-160:])
        app.send("?")
        app.expect("the Turkish help screen opens", "Tuşlar ve Kısayollar", timeout=5)
        app.send("\x1b")
        gone = app.wait_for(lambda ls: not any("Tuşlar ve Kısayollar" in l for l in ls), 5, "help closes")
        app.check("the Turkish help screen closes", gone is not None)
        app.send(":")
        app.send("depth\r")
        app.expect("commands stay English in the Turkish interface (:depth)", "Emir Defteri Derinliği · ", timeout=8)
        app.send("\x1b")
        gone = app.wait_for(lambda ls: not any("Emir Defteri Derinliği" in l for l in ls), 5, "depth closes")
        app.check("the depth window closes", gone is not None)
        # Once the toast is gone the status row counts in Turkish: `BTCUSDT · 15m · N mum`
        status = app.wait_for(lambda ls: any(re.search(r"USDT · \S+ · [\d,]+ mum", l) for l in ls), 12, "Turkish status row")
        app.check("the status row is written in Turkish", status is not None,
                  " | ".join(l.rstrip() for l in app.frame()[-3:] if l.strip())[-160:])
        app.send(":")
        app.send("lang en\r")
        app.expect(":lang en returns to English", "Language: English", timeout=5)
        en = app.wait_for(lambda ls: any("ORDER BOOK" in l for l in ls), 5, "English title")
        app.check("back in English the title and footer return",
                  en is not None and app.find(" help") is not None and app.find(" quit") is not None)

        print("\n[exit]")
        app.click("quit")
        code = app.reap(6)
        app.check("the quit button closes the application (code 0)", code == 0, f"exit code: {code}")
    finally:
        signal.alarm(0)
        if app.reap(0.1) is None:
            app.kill()
        raw = bytes(app.raw)

    print("\n[terminal]")
    tail = raw[-600:]
    app.check("no panic", b"panicked" not in raw)
    app.check("mouse tracking was turned off", b"\x1b[?1003l" in tail and b"\x1b[?1000l" in tail)
    app.check("the alternate screen was left", b"\x1b[?1049l" in tail)
    app.check("the cursor is back", b"\x1b[?25h" in tail)

    exported = [n for n in os.listdir(export_dir) if n.endswith(".csv")]
    app.check("the CSV file was written to the export directory", len(exported) == 1, ", ".join(os.listdir(export_dir)) or "directory empty")
    images = [n for n in os.listdir(export_dir) if n.endswith(".png")]
    width, height, raw = (0, 0, b"")
    if len(images) == 1:
        with open(os.path.join(export_dir, images[0]), "rb") as handle:
            width, height, raw = decode_png(handle.read())
    # Never smaller than 80 by 24 cells, 16 by 32 pixels to a cell, three bytes and a filter to a pixel
    app.check(
        "the PNG file is a truecolour image of the screen that zlib decodes",
        len(images) == 1 and width >= 80 * 16 and height >= 24 * 32 and width % 16 == 0 and height % 32 == 0 and len(raw) == height * (1 + width * 3),
        f"{width}x{height}, {len(raw)} decoded bytes, files: " + (", ".join(os.listdir(export_dir)) or "none"),
    )
    shutil.rmtree(export_dir, ignore_errors=True)

    failed = [name for name, ok in app.results if not ok]
    passed = len(app.results) - len(failed)
    print(f"\n{passed}/{len(app.results)} checks passed" + (f"; failed: {failed}" if failed else ""))
    sys.exit(1 if failed or LEAKED else 0)


if __name__ == "__main__":
    try:
        main()
    except _Timeout as exc:
        print(f"\nSTOPPED: {exc}")
        sys.exit(2)
