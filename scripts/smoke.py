#!/usr/bin/env python3
"""tui-btc duman testi: gerçek ikiliyi sahte terminalde (pty) çalıştırır, tuş ve fare olayları
gönderir ve her kareyi yeniden kurarak beklenen sonuçları denetler.

    scripts/smoke.py              # target/release/tui-btc, yoksa target/debug/tui-btc
    scripts/smoke.py <ikili>      # belirli bir ikili

Canlı borsa verisini kullanır (ağ gerektirir). Terminal girişini, fare yakalamayı, pencere
boyutu değişimini ve temiz çıkışı sınar; arayüzün kendisi `cargo test --features dev` ile
örnek veri üzerinden kapsamlı sınanır. Yalnızca standart kütüphane kullanır (macOS/Linux).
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
import tempfile

ROWS, COLS = 52, 200
FRAME_END = "\x1b[?25l"  # ratatui her karenin sonunda imleci gizler
CSI = re.compile(r"\x1b\[([0-9;?<>=]*)([ -/]*)([@-~])")
# Duman testi kapalı kutudur: hesap anahtarı ya da bildirim hedefi tanımlıysa çocuk süreç
# bunları görmemeli (imzalı istek ve webhook gönderilmez).
PRIVATE_ENV = (
    "TUI_BTC_API_KEY",
    "TUI_BTC_API_SECRET",
    "TUI_BTC_WEBHOOK_URL",
    "TUI_BTC_TELEGRAM_TOKEN",
    "TUI_BTC_TELEGRAM_CHAT",
)


class Screen:
    """Terminalin metin karesini yeniden kurar (imleç konumu + yazılan karakterler)."""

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
                    if final in "Hf":  # imleç konumu (1 tabanlı)
                        parts = params.split(";")
                        self.y = max(0, int(parts[0] or 1) - 1)
                        self.x = max(0, int(parts[1]) - 1) if len(parts) > 1 and parts[1] else 0
                    i = m.end()
                    continue
                i += 2  # iki karakterlik kaçış dizisi: yok say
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
        if pid == 0:  # çocuk
            os.environ["TERM"] = "xterm-256color"
            os.environ["COLORTERM"] = "truecolor"
            os.environ["TUI_BTC_NO_CONFIG"] = "1"
            os.environ["TUI_BTC_NO_NOTIFY"] = "1"
            for name in PRIVATE_ENV:
                os.environ.pop(name, None)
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
        """Pencereyi yeniden boyutlandırır (satır, sütun). Ekran modeli de sıfırlanır: uygulama
        yeni boyutta tüm kareyi yeniden çizer."""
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
        # Tamamlanan kareleri ekrana uygula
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
        """`predicate(kare satırları)` sağlanana kadar bekler."""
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
        """Etiketin karedeki `(sütun, satır)` konumu (0 tabanlı)"""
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
        for _ in range(times):
            self.send(f"\x1b[<{64 if up else 65};{x + 1};{y + 1}M")
            time.sleep(0.15)

    def drag(self, x0, x1, y):
        self.send(f"\x1b[<0;{x0 + 1};{y + 1}M")
        time.sleep(0.15)
        step = 6 if x1 > x0 else -6
        for x in range(x0, x1, step):
            self.send(f"\x1b[<32;{x + 1};{y + 1}M")
            time.sleep(0.06)
        self.send(f"\x1b[<0;{x1 + 1};{y + 1}m")

    def reap(self, timeout):
        """Sürecin sonlanmasını bekler (engellenmeden). Dönüş: çıkış kodu ya da None."""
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
        """Süreci öldürür; kernel düzeyinde takılıysa bunu bildirir, asla bloklamaz."""
        try:
            os.kill(self.pid, 9)
        except (ProcessLookupError, OSError):
            return
        if self.reap(3) is None:
            print(f"  ! pid {self.pid} SIGKILL sonrası 3 saniyede sonlanmadı (çekirdek 'çıkıyor' durumu)")
            LEAKED.append(self.pid)

    # ---- denetimler -------------------------------------------------------------
    def check(self, name, ok, detail=""):
        self.results.append((name, bool(ok)))
        mark = "✓" if ok else "✗"
        print(f"  {mark} {name}" + (f"   ({detail})" if detail and not ok else ""), flush=True)
        return bool(ok)

    def expect(self, name, needle, timeout=5):
        lines = self.wait_for(lambda ls: any(needle in l for l in ls), timeout, name)
        if lines is None:
            tail = " | ".join(l.strip() for l in self.frame()[:6] if l.strip())[:200]
            return self.check(name, False, f"{needle!r} görülmedi; kare: {tail}")
        return self.check(name, True)


def chart_point(app):
    """Grafiğin içine düşen güvenli bir nokta: bilgi şeridinin altı, fiyat ekseninin solu"""
    return (app.screen.cols // 3, 26)


LEAKED = []


class _Timeout(Exception):
    pass


def _on_alarm(signum, frame):
    raise _Timeout("genel zaman aşımı")


def main():
    # Araç asla sonsuza dek bloklamaz
    signal.signal(signal.SIGALRM, _on_alarm)
    signal.alarm(200)
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    binary = sys.argv[1] if len(sys.argv) > 1 else next(
        (p for p in (f"{root}/target/release/tui-btc", f"{root}/target/debug/tui-btc") if os.path.exists(p)),
        None,
    )
    if not binary:
        sys.exit("ikili bulunamadı: önce `cargo build --release`")
    # Dışa aktarma dosyaları kullanıcının Downloads klasörüne değil geçici dizine yazılır
    export_dir = tempfile.mkdtemp(prefix="tui-btc-smoke-")
    print(f"duman testi: {binary}  ({COLS}x{ROWS} sahte terminal)")

    # Uygulama içi sürüm, `--version` çıktısıyla aynı olmalı
    pkg_version = subprocess.run([binary, "--version"], capture_output=True, text=True).stdout.split()[-1]
    app = App(binary, ROWS, COLS, env={"TUI_BTC_EXPORT_DIR": export_dir})
    try:
        print("\n[başlangıç]")
        lines = app.wait_for(
            lambda ls: any((" WS " in l or " REST " in l) for l in ls) and any(" mum" in l for l in ls) and any("█" in l for l in ls),
            25,
            "bağlantı",
        )
        if not app.check("canlı veri yüklenir ve grafik çizilir", lines is not None,
                         " | ".join(l.strip() for l in app.frame()[:6] if l.strip())[:160]):
            raise SystemExit(1)
        app.check("emir defteri dolu", any("EMİR DEFTERİ" in l for l in app.frame()))
        app.expect("işlem şeridi dolar", "SON İŞLEMLER")
        app.wait_for(lambda ls: any(re.search(r"\d\d:\d\d:\d\d\s+[\d,]+\.\d\d?\s?[▲▼]", l) for l in ls), 12, "şerit")
        app.check("şeritte gerçek işlem satırı var", bool(re.search(r"\d\d:\d\d:\d\d\s+[\d,]+\.\d", app.text())))

        print("\n[fare]")
        x, y = chart_point(app)
        app.motion(x, y)
        # İlk saniyelerde geçmiş yükleyici arka planda yoğun çalışır; yavaş ağda ilk tepki gecikebilir
        app.expect("hareket → çapraz imleç", "┼", timeout=10)
        app.check("yatay çapraz çizgi", "┈" in app.text())
        before = app.text().count("█")
        app.scroll(x, y, up=True, times=4)
        time.sleep(1.0)
        app.pump(0.5)
        after = app.text().count("█")
        app.check("tekerlek yakınlaştırır (mumlar genişler)", after != before, f"█ sayısı {before} → {after}")

        app.drag(x - 30, x + 60, y)  # sağa sürükleme geçmişi içeri çeker
        app.expect("sağa sürükleme → geçmişe kayar", "[GEÇMİŞ]")
        app.send("G")
        gone_hist = app.wait_for(lambda ls: not any("[GEÇMİŞ]" in l for l in ls), 5, "canlı uç")
        app.check("End/G tuşu canlı uca döner", gone_hist is not None)

        app.click(" DOGE ")
        app.expect("DOGE sekmesine tıklama", "DOGEUSDT")
        app.click(" 5m ")
        app.expect("5m sekmesine tıklama", "DOGEUSDT · 5m")
        app.click(" 1s ")
        app.expect("1s sekmesine tıklama", "DOGEUSDT · 1s", timeout=15)
        app.click("hacim")
        app.expect("hacim anahtarı kapanır", "hacim ○")
        app.click("hacim")
        app.expect("hacim anahtarı açılır", "hacim ●")
        app.check(
            f"alt çubukta sürüm (v{pkg_version})",
            f"v{pkg_version}" in app.text(),
        )

        app.click("yardım")
        app.expect("yardım ipucu ekranı açar", "Tuşlar")
        app.check("yardım ekranında sürüm", f"tui-btc v{pkg_version}" in app.text())
        app.send("\x1b[<0;10;30M")
        time.sleep(0.2)
        app.send("\x1b[<0;10;30m")
        gone = app.wait_for(lambda ls: not any("Tuşlar" in l for l in ls), 5, "yardım kapanışı")
        app.check("tıklama yardımı kapatır", gone is not None)

        print("\n[klavye]")
        app.send("k")
        time.sleep(1.5)
        app.pump(0.5)
        app.check("k: önceki sembol (BTC)", "BTCUSDT" in app.text())
        app.send("2")
        time.sleep(1.5)
        app.pump(0.5)
        app.check("rakam tuşu periyot seçer (2 → 1d)", "BTCUSDT · 1d" in app.text())
        app.send("l")
        time.sleep(1.5)
        app.pump(0.5)
        app.check("ok tuşu periyot değiştirir (4h)", "BTCUSDT · 4h" in app.text())
        app.send("j")
        time.sleep(1.5)
        app.pump(0.5)
        app.check("j: sonraki sembol (DOGE)", "DOGEUSDT · 4h" in app.text())
        app.send("0")
        time.sleep(1.0)
        app.pump(0.5)
        app.check("geçersiz rakam yok sayılır", "DOGEUSDT · 4h" in app.text())
        for key in "+-[]vaebuiiicLVFptf ":
            app.send(key)
            time.sleep(0.22)
        app.pump(0.8)
        app.send("f")  # fare tekrar açık
        time.sleep(0.2)
        app.send("p")  # panel tekrar açık
        time.sleep(0.2)
        app.send("G")  # canlı uç
        app.pump(0.8)
        app.check("tüm v4 kısayollarından sonra uygulama ayakta", "DOGEUSDT" in app.text())

        print("\n[v4 pencereler: arama, tarayıcı, portföy, komut, alarm, pozisyon]")
        app.send("/")
        app.expect("sembol arama penceresi açılır", "Sembol Ara / Ekle")
        app.send("SOL")
        app.expect("arama SOLUSDT bulur", "SOLUSDT")
        app.send("\r")
        app.expect("SOLUSDT eklenip seçilir", "SOLUSDT", timeout=10)
        app.send("S")
        app.expect("piyasa tarayıcı açılır", "Piyasa Tarayıcı")
        app.expect("tarayıcı canlı veriyi doldurur", "Yükselenler", timeout=10)
        app.send("\x1b")
        time.sleep(0.3)
        app.send("O")
        app.expect("portföy özeti açılır", "Yerel Portföy Özeti")
        app.expect("anahtar tanımsızken gerçek hesap kapalıdır", "salt-okunur): kapalı")
        app.send("\x1b")
        time.sleep(0.3)
        app.send(":")
        app.send("tf 15m\r")
        app.expect("komut paleti periyot değiştirir (:tf 15m)", "SOLUSDT · 15m", timeout=10)
        app.send("A")
        app.expect("alarm penceresi açılır", "Alarmlar · ")
        app.send("\x1b")
        app.wait_for(lambda ls: not any("Alarmlar · " in l for l in ls), 5, "alarm kapanışı")
        app.send("P")
        app.expect("R:R pozisyon penceresi açılır", "R:R Hesaplayıcı")
        app.send("\x1b")
        app.wait_for(lambda ls: not any("R:R Hesaplayıcı" in l for l in ls), 5, "pozisyon kapanışı")

        print("\n[v5 pencereler: backtest, ısı haritası, korelasyon, çoklu borsa, paper, ayarlar]")
        app.send("U")
        app.expect("Supertrend + ATR açılır", "ATR ")
        app.send("M")
        app.expect("Divergence işaretleri açılır", "DIV")
        app.send(".")
        app.expect("Emir defteri fiyat gruplaması çalışır", "EMİR DEFTERİ [×10]")
        app.send(",")
        app.wait_for(lambda ls: not any("EMİR DEFTERİ [×10]" in l for l in ls), 5, "defter sıfırlama")

        for key, label, needle in [
            ("B", "Anlık Backtest açılır", "Anlık Backtest"),
            ("H", "Piyasa Isı Haritası açılır", "Piyasa Isı Haritası"),
            ("K", "Korelasyon Matrisi açılır", "Korelasyon Matrisi"),
            ("X", "Çoklu Borsa Arbitraj açılır", "Çoklu Borsa"),
            ("J", "Paper Trading & Günlük açılır", "Paper Trading"),
            ("I", "Gösterge Periyot Ayarları açılır", "Gösterge Periyot Ayarları"),
        ]:
            app.send(key)
            app.expect(label, needle, timeout=8)
            app.send("\x1b")
            app.wait_for(lambda ls, n=needle: not any(n in l for l in ls), 5, f"{needle} kapanışı")

        print("\n[dışa aktarma: arayüz kilitlenmeden devam eder]")
        app.send("\x13")  # Ctrl+S: mumlar CSV
        app.expect("Ctrl+S CSV yazar ve onay verir", "Kaydedildi", timeout=8)
        app.send("?")
        app.expect("CSV dışa aktarma sonrası arayüz yanıt verir", "Tuşlar")
        app.send("\x1b")
        app.wait_for(lambda ls: not any("Tuşlar" in l for l in ls), 5, "yardım kapanışı")
        app.send("J")
        app.expect("Paper penceresi açılır", "Paper Trading")
        app.send("e")  # günlük boş: hata bildirimi gelir, ama uygulama takılmamalı
        app.expect("Paper `e` boş günlükte hata verir", "paper işlem kaydı yok", timeout=8)
        app.send("\x1b")
        app.wait_for(lambda ls: not any("Paper Trading" in l for l in ls), 5, "paper kapanışı")
        app.send("?")
        app.expect("Paper dışa aktarma sonrası arayüz yanıt verir", "Tuşlar")
        app.send("\x1b")
        app.wait_for(lambda ls: not any("Tuşlar" in l for l in ls), 5, "yardım kapanışı")

        print("\n[v6: derinlik, fonlama, radar, katmanlar, strateji matrisi, masa kaydı]")
        for key, label, title, loaded in [
            ("E", "E: emir defteri derinlik grafiği açılır", "Emir Defteri Derinliği", "10 bp bant"),
            ("N", "N: fonlama geçmişi açılır", "Fonlama Geçmişi", "dönem (~"),
        ]:
            app.send(key)
            app.expect(label, title, timeout=8)
            app.expect(f"{title}: canlı veri dolar", loaded, timeout=20)
            app.send("\x1b")
            app.wait_for(lambda ls, t=title: not any(t in l for l in ls), 5, f"{title} kapanışı")
        app.send("R")
        app.expect("R: anomali radarı açılır", "Anomali Radarı", timeout=8)
        app.send("\x1b")
        app.wait_for(lambda ls: not any("Anomali Radarı" in l for l in ls), 5, "radar kapanışı")
        app.send(":")
        app.send("fonlama\r")
        app.expect(":fonlama komutu aynı pencereyi açar", "Fonlama Geçmişi", timeout=8)
        app.send("\x1b")
        app.wait_for(lambda ls: not any("Fonlama Geçmişi" in l for l in ls), 5, "fonlama kapanışı")

        # Grafik katmanları: rozet açılınca belirir, kapatılınca kaybolur
        badges = [("C", "ICH "), ("Y", "YAP "), ("Z", "OTU "), ("n", "LİK ")]
        for key, badge in badges:
            app.send(key)
            app.expect(f"{key}: {badge.strip()} katmanı açılır", badge, timeout=5)
        for key, _ in badges:
            app.send(key)
            time.sleep(0.2)
        app.pump(0.6)
        app.check("katmanlar kapatılınca rozetler kaybolur", not any(b in app.text() for _, b in badges))

        # Alt bölmeler döngüsel: RSI → MACD → CVD → StochRSI → OI → kapalı
        def sub_to(pred):
            for _ in range(7):
                app.pump(0.3)
                if pred(app.text()):
                    return True
                app.send("i")
                time.sleep(0.5)
            app.pump(0.3)
            return pred(app.text())

        app.check("i: StochRSI alt bölmesi açılır", sub_to(lambda t: "StochRSI(" in t))
        app.check("i: OI (açık pozisyon) alt bölmesi açılır", sub_to(lambda t: "OI geçmişi çekiliyor" in t or "OI +" in t or "OI -" in t))
        app.send("i")
        gone = app.wait_for(
            lambda ls: not any("StochRSI(" in l or "OI geçmişi çekiliyor" in l or "OI +" in l or "OI -" in l for l in ls),
            5,
            "alt bölme kapanışı",
        )
        app.check("i: alt bölme kapanır", gone is not None)

        app.send("B")
        app.expect("B: anlık backtest açılır", "Anlık Backtest", timeout=8)
        app.send("m")
        app.expect("m: strateji karşılaştırma matrisi", "5 Strateji Karşılaştırması", timeout=8)
        app.expect("matriste Sharpe sütunu var", "Sharpe")
        app.send("\x1b[B")  # ↓ bir aşağı
        app.send("\r")  # Enter: seçili stratejinin ayrıntısı
        detail = app.wait_for(lambda ls: not any("Karşılaştırması" in l for l in ls) and any("Anlık Backtest · " in l for l in ls), 8, "matris → ayrıntı")
        app.check("Enter: seçili stratejinin ayrıntısına geçer", detail is not None)
        app.send("\x1b")
        app.wait_for(lambda ls: not any("Anlık Backtest" in l for l in ls), 5, "backtest kapanışı")

        for cmd, label, needle in [
            ("ws save 2", ":ws save geçerli görünümü masaya kaydeder", "Kaydedildi:"),
            ("ws 2", ":ws kayıtlı masayı yükler", "Çalışma alanı"),
            ("ws reset 2", ":ws reset özel kaydı siler", "özel kayıt silindi"),
        ]:
            app.send(":")
            app.send(cmd + "\r")
            app.expect(label, needle, timeout=5)

        app.send("k")
        app.pump(0.6)

        print("\n[pencere boyutu]")
        app.resize(30, 100)  # (satır, sütun)
        app.pump(1.5)
        app.check("dar terminalde çizim sürer", "USDT" in app.text() and not any("Terminal çok küçük" in l for l in app.frame()),
                  " | ".join(l.strip() for l in app.frame()[:6] if l.strip())[:160])
        app.check("satırlar yeni yüksekliğe uyar", all(len(l) == 100 for l in app.frame()) and len(app.frame()) == 30,
                  f"{len(app.frame())} satır")
        app.resize(18, 50)
        app.pump(1.5)
        app.check("çok küçük terminalde uyarı", any("Terminal çok küçük" in l for l in app.frame()))
        app.resize(ROWS, COLS)
        app.pump(1.5)
        app.check("geri büyülünce düzelir", "EMİR DEFTERİ" in app.text())
        app.check("kare eski boyuta döner", len(app.frame()) == ROWS and all(len(l) == COLS for l in app.frame()),
                  f"{len(app.frame())} satır")

        print("\n[çıkış]")
        app.click("çıkış")
        code = app.reap(6)
        app.check("çıkış düğmesi uygulamayı kapatır (kod 0)", code == 0, f"çıkış kodu: {code}")
    finally:
        signal.alarm(0)
        if app.reap(0.1) is None:
            app.kill()
        raw = bytes(app.raw)

    print("\n[terminal]")
    tail = raw[-600:]
    app.check("panik yok", b"panicked" not in raw)
    app.check("fare izleme kapatıldı", b"\x1b[?1003l" in tail and b"\x1b[?1000l" in tail)
    app.check("alternatif ekrandan çıkıldı", b"\x1b[?1049l" in tail)
    app.check("imleç geri geldi", b"\x1b[?25h" in tail)

    exported = [n for n in os.listdir(export_dir) if n.endswith(".csv")]
    app.check("CSV dosyası dışa aktarma dizinine yazıldı", len(exported) == 1, ", ".join(os.listdir(export_dir)) or "dizin boş")
    shutil.rmtree(export_dir, ignore_errors=True)

    failed = [name for name, ok in app.results if not ok]
    print(f"\n{len(app.results) - len(failed)}/{len(app.results)} denetim geçti" + (f"; başarısız: {failed}" if failed else ""))
    sys.exit(1 if failed or LEAKED else 0)


if __name__ == "__main__":
    try:
        main()
    except _Timeout as exc:
        print(f"\nDURDU: {exc}")
        sys.exit(2)
