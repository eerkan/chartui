//! Turkish translation table: each line is (English source text, Turkish translation).
//!
//! The table is read by [`crate::i18n::tr`]; tests check its integrity: the keys are unique, both
//! languages carry the same number of placeholders and every text used with `t!` in the source is
//! in the table.
//!
//! Text is written in English in the source. When you add a text, add its Turkish translation
//! here. Placeholders are positional (`{}`); a translation that needs another order uses explicit
//! indices (`{1} … {0}`). `{:p}` writes the English plural `s` after a number and nothing in
//! Turkish.

/// Defines the translation table: the [`ENTRIES`] array and the Turkish lookup. If the same
/// English text is written twice, the second match arm is unreachable and the compiler warns.
macro_rules! catalog {
    ($(($en:literal, $tr:literal $(,)?)),* $(,)?) => {
        /// All translation pairs (English source text, Turkish translation).
        pub static ENTRIES: &[(&str, &str)] = &[ $(($en, $tr)),* ];
        pub(super) fn turkish(text: &str) -> Option<&'static str> {
            match text { $( $en => Some($tr), )* _ => None }
        }
    };
}

catalog! {
    // app/alerts.rs
    ("▲ above", "▲ üstüne"),
    ("▼ below", "▼ altına"),
    ("rose above", "üstüne çıktı"),
    ("fell below", "altına indi"),
    ("1m ±{:.2}%", "1dk ±{:.2}%"),
    ("1m move {}", "1dk hareket {}"),
    ("ALERT {}/USDT {}", "ALARM {}/USDT {}"),
    ("EMA{} cross", "EMA{} kesişim"),
    ("Supertrend{} flip", "Supertrend{} dönüş"),
    ("{} turned", "{} döndü"),
    ("repeat", "tekrar"),
    ("up", "yukarı"),
    ("down", "aşağı"),
    ("EMA{} crossed {}", "EMA{} {} kesti"),
    ("Supertrend{} turned {}", "Supertrend{} {} döndü"),
    ("{} turned {}", "{} {} döndü"),
    ("{} volume {}x", "{} hacim {}x"),

    // app/daterange.rs
    ("Could not parse start · {}", "Başlangıç anlaşılamadı · {}"),
    ("Could not parse end · {}", "Bitiş anlaşılamadı · {}"),
    ("Format: 2024-03-10 or 2024-03-10 14:30", "Biçim: 2024-03-10 veya 10.03.2024 14:30"),
    ("Start date cannot be empty", "Başlangıç tarihi boş olamaz"),
    ("Start cannot be in the future", "Başlangıç gelecekte olamaz"),
    ("End must be after start", "Bitiş, başlangıçtan sonra olmalı"),
    ("{} month{:p}", "{} ay"),
    ("{} month{:p} {} day{:p}", "{} ay {} gün"),
    ("{} day{:p}", "{} gün"),
    ("{} day{:p} {} hour{:p}", "{} gün {} saat"),
    ("{} hour{:p}", "{} saat"),
    ("{} hour{:p} {} minute{:p}", "{} saat {} dk"),
    ("{} minute{:p}", "{} dakika"),
    ("{} minute{:p} {} second{:p}", "{} dakika {} saniye"),
    ("{} second{:p}", "{} saniye"),

    // app/enums.rs
    ("unknown value", "bilinmeyen değer"),
    ("Candle", "Mum"),
    ("Line", "Çizgi"),
    ("brick", "tuğla"),
    ("{} {}{:p}", "{} {}"),
    ("candle", "mum"),
    ("column", "sütun"),
    ("line", "çizgi"),
    ("bar", "çubuk"),
    ("Range", "Aralık"),
    ("target {}", "hedef {}"),
    ("Off", "Kapalı"),
    ("1x2", "2'li"),

    // app/feed.rs
    ("LIQUIDATION {} {} {} @ {}", "LİKİDASYON {} {} {} @ {}"),

    // app/merge.rs
    ("Wide view: {} candles per column ({})", "Uzak görünüm: her sütun {} mum ({})"),
    ("Candles shown one by one", "Mumlar tek tek gösteriliyor"),

    // app/scanner.rs
    ("Gainers", "Yükselenler"),
    ("Losers", "Düşenler"),
    ("Volume", "Hacim"),
    ("Funding", "Fonlama"),

    // app/replay.rs
    ("No candles to replay", "Tekrar oynatılacak mum yok"),
    ("Replay: {} candle{:p} left", "Tekrar: {} mum{:p} kaldı"),
    ("Replay over: back to live data", "Tekrar bitti: canlı veriye dönüldü"),
    ("Replay ended: the series was loaded again", "Tekrar bitti: seri yeniden yüklendi"),
    ("Replay off: live data", "Tekrar kapalı: canlı veri"),
    ("Replay speed: {} ms to a candle", "Tekrar hızı: mum başına {} ms"),

    // app/view.rs
    ("F{}: Custom ({} · {})", "F{}: Özel ({} · {})"),
    ("Back to live data", "Canlı veriye dönüldü"),
    (
        "Invalid range: end must be after start and span at most 57 years",
        "Geçersiz aralık: bitiş başlangıçtan sonra olmalı, en çok 57 yıl",
    ),
    ("F3: MTF 2x2 Desk (4h / 1h / 15m / 1m)", "F3: MTF 2x2 Masası (4h / 1h / 15m / 1m)"),
    ("Logarithmic scale on", "Logaritmik ölçek açık"),
    ("Linear scale on", "Doğrusal ölçek açık"),
    (
        "Percent axis on: first visible candle opens at 0%",
        "Yüzde ekseni açık: ilk görünen mumun açılışı %0",
    ),
    ("Price axis restored", "Fiyat ekseni geri geldi"),

    // binance.rs
    ("rate limit exceeded (HTTP {})", "istek sınırı aşıldı (HTTP {})"),
    (
        "access denied (HTTP {}); possible region restriction",
        "erişim engellendi (HTTP {}); bölge kısıtı olabilir",
    ),
    ("exchange rejected the request (HTTP {})", "borsa isteği reddetti (HTTP {})"),
    ("exchange-side error (HTTP {})", "borsa tarafında hata (HTTP {})"),
    ("HTTP error ({})", "HTTP hatası ({})"),
    ("connection refused", "bağlantı reddedildi"),
    ("timed out", "zaman aşımı"),
    ("could not resolve hostname", "alan adı çözümlenemedi"),
    ("certificate/TLS error", "sertifika/TLS hatası"),
    ("connection lost", "bağlantı kesildi"),
    ("network unreachable", "ağa erişilemedi"),
    ("request could not be sent", "istek gönderilemedi"),
    ("could not decode response", "yanıt çözümlenemedi"),
    ("could not build HTTP client", "HTTP istemcisi oluşturulamadı"),
    ("invalid kline data", "kline verisi hatalı"),
    ("missing lastPrice", "lastPrice yok"),
    ("missing bids", "bids yok"),
    ("invalid bids", "bids hatalı"),
    ("missing asks", "asks yok"),
    ("invalid asks", "asks hatalı"),
    ("missing openInterest", "openInterest yok"),
    ("empty L/S data", "L/S verisi boş"),
    ("missing longAccount", "longAccount yok"),
    ("missing shortAccount", "shortAccount yok"),
    ("empty Top Trader data", "Top Trader verisi boş"),
    ("empty Taker data", "Taker verisi boş"),
    ("missing buyVol", "buyVol yok"),
    ("missing sellVol", "sellVol yok"),
    ("missing symbols", "symbols yok"),
    ("could not fetch spot price", "spot fiyat alınamadı"),
    ("spot HTTP error", "spot HTTP hatası"),
    ("could not decode spot response", "spot yanıtı çözümlenemedi"),
    ("missing spot price", "spot price yok"),
    ("Bybit request failed", "Bybit isteği başarısız"),
    ("Bybit HTTP error", "Bybit HTTP hatası"),
    ("Bybit JSON error", "Bybit JSON hatası"),
    ("Bybit symbol not found", "Bybit sembol bulunamadı"),
    ("missing Bybit price", "Bybit fiyat yok"),
    ("OKX request failed", "OKX isteği başarısız"),
    ("OKX HTTP error", "OKX HTTP hatası"),
    ("OKX JSON error", "OKX JSON hatası"),
    ("OKX symbol not found", "OKX sembol bulunamadı"),
    ("missing OKX price", "OKX fiyat yok"),

    // chart
    (" LIQ {}x ", " LİK {}x "),
    ("ENT", "GİR"),
    ("LIQ", "LİK"),
    ("PENT", "PGİR"),
    ("PLIQ", "PLİK"),
    ("Loading OI history…", "OI geçmişi çekiliyor…"),
    (" {}{} ({}) · {} bar{:p} · {} ", " {}{} ({}) · {} mum{:p} · {} "),

    // cli.rs
    ("{} requires {}", "{} için {} gerekli"),
    ("invalid timeframe: {}", "geçersiz periyot: {}"),
    ("unknown theme: {}", "bilinmeyen tema: {}"),
    ("invalid layout: {}", "geçersiz düzen: {}"),
    ("invalid chart mode: {}", "geçersiz grafik modu: {}"),
    ("invalid sub-pane: {}", "geçersiz alt bölme: {}"),
    (
        "unknown option: {}\nFor help: tui-btc --help",
        "bilinmeyen seçenek: {}\nYardım için: tui-btc --help",
    ),
    ("invalid language: {}", "geçersiz dil: {}"),
    ("timeframe (1w..1s)", "periyot (1w..1s)"),
    ("1, 2, 4 or mtf", "1, 2, 4 ya da mtf"),
    ("name", "ad"),
    ("en or tr", "en ya da tr"),
    ("tui-btc — Live Binance USDT-M futures charts in the terminal", "tui-btc — Terminalde canlı Binance USDT-M futures grafikleri"),
    ("USAGE:", "KULLANIM:"),
    ("tui-btc [SYMBOL...] [OPTIONS]", "tui-btc [SEMBOL...] [SEÇENEKLER]"),
    ("EXAMPLES:", "ÖRNEKLER:"),
    ("OPTIONS:", "SEÇENEKLER:"),
    ("Starting timeframe (1w, 1d, 4h, 1h, 30m, 15m, 5m, 1m, 1s)", "Başlangıç periyodu (1w, 1d, 4h, 1h, 30m, 15m, 5m, 1m, 1s)"),
    ("Theme: binance, catppuccin, tokyo, amber, mono, light", "Tema: binance, catppuccin, tokyo, amber, mono, light"),
    ("Layout: 1, 2 (side by side), 4 (2x2), mtf (4 timeframes)", "Düzen: 1, 2 (yan yana), 4 (2x2), mtf (4 periyot)"),
    (
        "Chart type: ha = Heikin-Ashi, lb = Line Break",
        "Grafik tipi: ha = Heikin-Ashi, lb = Line Break",
    ),
    ("Sub-indicator pane", "Alt gösterge bölmesi"),
    ("Interface language: en (English), tr (Turkish)", "Arayüz dili: en (İngilizce), tr (Türkçe)"),
    ("Logarithmic price axis", "Logaritmik fiyat ekseni"),
    ("Percent price axis (first visible candle opens at 0%)", "Yüzdeli fiyat ekseni (ilk görünen mumun açılışı %0)"),
    ("Do not read or save the config file", "Ayar dosyasını okuma ve kaydetme"),
    ("Show this help", "Bu yardımı göster"),
    ("Show version", "Sürüm bilgisini göster"),

    // export.rs
    ("could not write: {}", "yazılamadı: {}"),
    ("no candle data to export", "dışa aktarılacak mum verisi yok"),
    ("no paper trades to export", "dışa aktarılacak paper işlem kaydı yok"),

    // indicators/events.rs
    ("HAM↑", "ÇEK↑"),
    ("SS↓", "YIL↓"),

    // input/command.rs
    ("Usage: :replay [candles] | off", "Kullanım: :replay [mum] | off"),
    ("Workspace {}", "Çalışma alanı {}"),
    ("Saved: {}", "Kaydedildi: {}"),
    (
        "F{}: custom preset deleted, built-in workspace restored",
        "F{}: özel kayıt silindi, yerleşik masa geri geldi",
    ),
    ("{} removed", "{} çıkarıldı"),
    ("Theme: {}", "Tema: {}"),
    ("Layout: {}", "Düzen: {}"),
    ("Alert added: {} ({})", "Alarm eklendi: {} ({})"),
    ("S/R line: {}", "S/R çizgisi: {}"),
    ("{}: {} drawing{:p} cleared", "{}: {} çizim{:p} temizlendi"),
    ("Unknown command: :{}", "Bilinmeyen komut: :{}"),
    (
        "Usage: :ws 1..4 (load) · :ws save 1..4 (save) · :ws reset 1..4 (delete)",
        "Kullanım: :ws 1..4 (yükle) · :ws save 1..4 (kaydet) · :ws reset 1..4 (sil)",
    ),
    ("Ichimoku cloud on", "Ichimoku bulutu açıldı"),
    ("Ichimoku off", "Ichimoku kapatıldı"),
    ("Market structure marks on", "Piyasa yapısı işaretleri açıldı"),
    ("Market structure marks off", "Piyasa yapısı işaretleri kapatıldı"),
    ("Session lines on", "Oturum çizgileri açıldı"),
    ("Session lines off", "Oturum çizgileri kapatıldı"),
    ("Liquidation bands on", "Likidasyon bantları açıldı"),
    ("Liquidation bands off", "Likidasyon bantları kapatıldı"),
    ("Supertrend + ATR on", "Supertrend + ATR açıldı"),
    ("Supertrend off", "Supertrend kapatıldı"),
    ("RSI/CVD divergence marks on", "RSI/CVD uyumsuzluk işaretleri açıldı"),
    ("Divergence marks off", "Uyumsuzluk işaretleri kapatıldı"),
    ("Usage: :add ETH", "Kullanım: :add ETH"),
    ("Could not remove symbol", "Sembol çıkarılamadı"),
    (
        "Valid timeframes: 1w 1d 4h 1h 30m 15m 5m 1m 1s",
        "Geçerli periyotlar: 1w 1d 4h 1h 30m 15m 5m 1m 1s",
    ),
    (
        "Themes: binance, catppuccin, tokyo, amber, mono, light",
        "Temalar: binance, catppuccin, tokyo, amber, mono, light",
    ),
    ("Layouts: 1, 2, 4, mtf", "Düzenler: 1, 2, 4, mtf"),
    ("Modes: {}", "Modlar: {}"),
    ("Sub-panes: {}", "Alt bölmeler: {}"),
    (
        "Usage: :{} <size | N x | auto>",
        "Kullanım: :{} <boyut | N x | auto>",
    ),
    ("fixed for {} {}", "{} {} için sabit"),
    ("automatic", "otomatik"),
    ("{}x the automatic size", "otomatik boyutun {} kati"),
    ("{} {} size: {} ({})", "{} {} boyutu: {} ({})"),
    (
        "Usage: :alert 65000 | rsi>70 | 1.5% | vol>3 | emacross | turn [repeat] [2h]",
        "Kullanım: :alert 65000 | rsi>70 | %1.5 | vol>3 | emacross | turn [repeat] [2h]",
    ),
    ("Usage: :hline 61000", "Kullanım: :hline 61000"),
    ("Usage: :lang en | :lang tr", "Kullanım: :lang en | :lang tr"),
    ("Language: {}", "Dil: {}"),
    ("{} added", "{} eklendi"),
    ("Language: en · tr", "Dil: en · tr"),
    ("24h ", "24s "),
    ("H ", "Y "),
    ("L ", "D "),

    // input/forms.rs
    ("Position saved: {} {} {:.0}x", "Pozisyon kaydedildi: {} {} {:.0}x"),
    ("Paper position closed: {} {}${:.2}", "Paper kapatıldı: {} {}${:.2}"),
    ("Paper limit order added: {} {} @ {}", "Paper Limit emir eklendi: {} {} @ {}"),
    ("Paper position opened: {} {} {:.0}x", "Paper pozisyon açıldı: {} {} {:.0}x"),
    ("ATR targets: TP {} · SL {}", "ATR hedefleri: TP {} · SL {}"),
    ("{}: loading {} candle{:p} · Space: live", "{}: {} mum{:p} yükleniyor · Boşluk: canlı"),
    ("{} · loading {} · Space: live", "{} · {} yükleniyor · Boşluk: canlı"),
    ("Alert deleted", "Alarm silindi"),
    ("Invalid alert (e.g. 62000, rsi>70, 1.5%, vol>3, turn)", "Geçersiz alarm (ör. 62000, rsi>70, %1.5, vol>3, turn)"),
    ("Enter a valid entry price and size", "Geçerli giriş fiyatı ve miktar girin"),
    ("Paper account reset to $10,000", "Paper hesap $10,000 olarak sıfırlandı"),
    ("Live price not ready yet", "Canlı fiyat henüz hazır değil"),
    ("Enter a valid size", "Geçerli miktar girin"),
    (
        "ATR targets need a valid price or live data",
        "ATR hedefleri için geçerli fiyat ya da canlı veri gerekli",
    ),
    ("Could not compute ATR (not enough candles)", "ATR hesaplanamadı (yeterli mum yok)"),
    ("Indicator periods reset to defaults", "Gösterge periyotları varsayılana döndürüldü"),
    ("Indicator settings saved", "Gösterge ayarları kaydedildi"),

    // input/mod.rs
    ("Order book step: ×{}", "Emir defteri adımı: ×{}"),
    ("{} removed from watchlist", "{} izleme listesinden çıkarıldı"),
    ("Support/Resistance added: {}", "Destek/Direnç eklendi: {}"),
    ("Sub-pane: {}", "Alt bölme: {}"),
    ("Chart type: {}", "Grafik tipi: {}"),
    ("Chart type: {} · target {}", "Grafik türü: {} · hedef {}"),
    ("Chart type: {} · size {}", "Grafik tipi: {} · boyut {}"),
    ("No {} formed yet", "Henüz {} oluşmadı"),
    ("size {}", "boyut {}"),
    ("{} unit{:p} · {} candle{:p}", "{} birim{:p} · {} mum{:p}"),
    ("Refreshing Bybit / OKX data…", "Bybit / OKX verileri yenileniyor…"),
    (
        "Refreshing funding history and market breadth…",
        "Fonlama geçmişi ve piyasa genişliği yenileniyor…",
    ),
    ("Trend line cancelled", "Trend çizgisi iptal edildi"),
    (
        "Market structure (BOS/CHoCH) and candle patterns on",
        "Piyasa yapısı (BOS/CHoCH) ve mum formasyonları açıldı",
    ),
    (
        "Session lines show on 4h and lower; not drawn on the current timeframe",
        "Oturum çizgileri 4h ve altı periyotlarda görünür; geçerli periyotta çizilmez",
    ),
    ("Asia / London / New York sessions on", "Asya / Londra / New York oturumları açıldı"),
    ("Estimated liquidation bands on", "Tahmini likidasyon bantları açıldı"),
    ("At least one symbol must stay in the list", "Listede en az bir sembol kalmalı"),
    ("Price scale: fitted to visible candles", "Fiyat ölçeği: görünür mumlara sığdırıldı"),
    ("Volume Profile (VPVR + POC) on", "Hacim Profili (VPVR + POC) açıldı"),
    ("VPVR off", "VPVR kapatıldı"),
    ("Auto Fibonacci on", "Otomatik Fibonacci açıldı"),
    ("Fibonacci off", "Fibonacci kapatıldı"),
    ("Nearby S/R line removed", "Yakındaki destek/direnç çizgisi kaldırıldı"),
    (
        "Trend line: go to the 2nd point and press T again (Esc cancels)",
        "Trend çizgisi: 2. noktaya gidip tekrar T basın (Esc iptal)",
    ),
    ("Trend line added (Ctrl+D to delete)", "Trend çizgisi eklendi (silmek için Ctrl+D)"),
    ("EMA on", "EMA açıldı"),
    ("EMA off", "EMA kapatıldı"),
    ("Bollinger Bands on", "Bollinger Bantları açıldı"),
    ("Bollinger off", "Bollinger kapatıldı"),
    ("VWAP on", "VWAP açıldı"),
    ("VWAP off", "VWAP kapatıldı"),
    ("Price scale back to auto", "Fiyat ölçeği otomatiğe döndü"),

    // input/mod.rs, input/command.rs, input/mouse.rs
    (
        "Paper trading and positions are off during a replay",
        "Tekrar sırasında paper trading ve pozisyonlar kapalı",
    ),

    // input/mouse.rs
    (
        "Ruler on — move the mouse, m/Esc to close",
        "Cetvel açıldı — fareyi gezdirin, kapatmak için m/Esc",
    ),

    // input/pickers.rs
    ("{} selected", "{} seçildi"),
    ("{} opened", "{} açıldı"),
    ("{} signals shown on chart", "Grafikte {} sinyalleri açık"),
    ("Refreshing scanner…", "Tarayıcı yenileniyor…"),
    ("Refreshing live account…", "Gerçek hesap yenileniyor…"),
    (
        "Live account needs TUI_BTC_API_KEY and TUI_BTC_API_SECRET",
        "Gerçek hesap için TUI_BTC_API_KEY ve TUI_BTC_API_SECRET tanımlı olmalı",
    ),
    ("Backtest signals hidden", "Grafik backtest sinyalleri kapatıldı"),
    ("Refreshing radar…", "Radar yenileniyor…"),
    ("Refreshing heatmap…", "Isı haritası yenileniyor…"),

    // main.rs (binary)
    ("Error: {}", "Hata: {}"),
    ("tui-btc Alert · {} {}", "tui-btc Alarm · {} {}"),
    ("Export failed: {}", "Dışa aktarılamadı: {}"),
    (
        "Could not start terminal: tui-btc must run directly in a terminal window (output must not be redirected).",
        "Terminal başlatılamadı: tui-btc doğrudan bir terminal penceresinde çalıştırılmalı (çıktı yönlendirilmemeli).",
    ),
    ("tui-btc Alert", "tui-btc Alarm"),

    // paper.rs
    ("Insufficient paper balance (needed: ${:.2})", "Yetersiz sanal bakiye (gereken: ${:.2})"),
    ("PAPER LIMIT {}: {} {} @ {:.2}", "PAPER LİMİT {}: {} {} @ {:.2}"),
    // 'PAPER {}: {} {}${:.2} ({:+.1}%)': same in both languages, no entry needed
    ("FILLED", "DOLDU"),
    ("CANCELLED", "İPTAL"),
    ("Manual", "Manuel"),
    ("Invalid order parameters", "Geçersiz emir parametreleri"),

    // persist.rs
    (
        "Could not read {}: broken file kept as {}, continuing with defaults",
        "{} okunamadı: bozuk dosya {} adıyla korundu, varsayılan ayarlarla devam ediliyor",
    ),
    (
        "Could not read {} and could not back it up; it will not be overwritten this session",
        "{} okunamadı ve yedeklenemedi; bu oturumda üzerine yazılmayacak",
    ),
    ("file", "dosya"),

    // runtime.rs
    ("could not spawn thread ({}): {}", "iş parçacığı başlatılamadı ({}): {}"),
    ("Could not fetch data: {}", "Veri alınamadı: {}"),
    ("+{} older candle{:p} loaded", "+{} eski mum{:p} yüklendi"),
    ("Could not fetch ticker: {}", "Fiyat özeti alınamadı: {}"),
    ("Could not fetch order book: {}", "Emir defteri alınamadı: {}"),
    ("Could not fetch funding: {}", "Fonlama alınamadı: {}"),
    ("Could not fetch scanner data: {}", "Tarayıcı verisi alınamadı: {}"),
    ("Could not fetch depth: {}", "Derinlik verisi alınamadı: {}"),
    ("Could not read live account: {}", "Gerçek hesap okunamadı: {}"),
    ("Could not fetch trades: {}", "İşlemler alınamadı: {}"),
    (
        "Could not build HTTP client; live stream only",
        "HTTP istemcisi oluşturulamadı; yalnızca canlı akış kullanılacak",
    ),
    (
        "No candles in this date range; back to live data",
        "Bu tarih aralığında mum bulunamadı; canlı veriye dönülüyor",
    ),
    (
        "key rejected (permissions or IP restriction)",
        "anahtar reddedildi (yetki ya da IP kısıtı olabilir)",
    ),
    ("request parameters/signature rejected", "istek parametresi/imza kabul edilmedi"),
    ("rate limit exceeded — wait a while", "oran sınırı aşıldı — bir süre bekleyin"),

    // strategy.rs
    ("EMA Cross", "EMA Kesişimi"),
    ("RSI Reversal", "RSI Dönüşü"),
    ("Bollinger Revert", "Bollinger Dönüş"),
    ("MACD Cross", "MACD Kesişimi"),
    ("long + short", "uzun + kısa"),
    ("long only", "yalnız uzun"),
    ("short only", "yalnız kısa"),

    // stream.rs
    ("Could not connect to live stream: {}", "Canlı akışa bağlanamadı: {}"),

    // theme.rs
    ("Binance Dark", "Binance Koyu"),
    ("Monochrome", "Monokrom"),
    ("Light", "Açık"),

    // ui/alert.rs
    ("Alerts · {}", "Alarmlar · {}"),
    ("Last price: ", "Güncel fiyat: "),
    ("New alert:   ", "Yeni alarm:   "),
    (
        "Examples: 62000 · rsi>70 · 1.5% · vol>3 · emacross · turn",
        "Örnekler: 62000 · rsi>70 · %1.5 · vol>3 · emacross · turn",
    ),
    ("Then: repeat · a lifetime such as 30m, 2h, 3d", "Ardından: repeat · 30m, 2h, 3d gibi bir süre"),
    ("No alerts for this symbol yet.", "Bu sembol için henüz alarm yok."),
    ("triggered", "tetiklendi"),
    ("active", "aktif"),
    ("Enter: add · d: delete · Esc: close", "Enter: ekle · d: sil · Esc: kapat"),

    // ui/backtest.rs
    (
        "Quick Backtest · 5-Strategy Comparison · {} ({})",
        "Anlık Backtest · 5 Strateji Karşılaştırması · {} ({})",
    ),
    ("Quick Backtest · {} ({})", "Anlık Backtest · {} ({})"),
    (
        "Quick Backtest · Parameter Sweep · {} ({})",
        "Anlık Backtest · Parametre Taraması · {} ({})",
    ),
    (
        "↑↓: select · Enter/→: details · {} · Esc: close",
        "↑↓: seç · Enter/→: detay · {} · Esc: kapat",
    ),
    (
        "←→ / 1-5: strategy · {} · Esc: close",
        "←→ / 1-5: strateji · {} · Esc: kapat",
    ),
    ("Parameters", "Parametre"),
    (
        "Backtest needs at least 40 {}{:p}.",
        "Backtest için en az 40 {} gerekli.",
    ),
    ("Strategy", "Strateji"),
    ("Trades", "İşlem"),
    (
        "★ best net return · Sharpe: per trade (√n, not annual)",
        "★ en iyi net getiri · Sharpe: işlem başına (√n, yıllık değil)",
    ),
    (
        "▸ current settings · ★ best net return · in the order of the parameters",
        "▸ mevcut ayarlar · ★ en iyi net getiri · parametre sırasında",
    ),
    ("Fee ", "Komisyon "),
    ("/side · ", "/taraf · "),
    ("Slippage ", "Kayma "),
    (
        "f: fee · x: slippage · d: sides · s: sweep · m: compare",
        "f: komisyon · x: kayma · d: yön · s: tarama · m: karşılaştır",
    ),
    (
        "←→ / 1-5: strategy · s: details · {} · Esc: close",
        "←→ / 1-5: strateji · s: detay · {} · Esc: kapat",
    ),
    ("o: hide chart arrows", "o: grafik oklarını gizle"),
    ("o: show signals on chart", "o: sinyalleri grafikte göster"),
    ("Net Return: ", "Net Getiri: "),
    ("Trades:   ", "İşlem:    "),
    ("Avg Trade:     ", "Ort. İşlem:    "),
    ("Equity curv: ", "Bakiye eğr: "),
    (
        "Recent trades (fee {:.2}% and slippage {:.2}% per side):",
        "Son işlemler (yön başına komisyon %{:.2} ve kayma %{:.2}):",
    ),

    // ui/correlation.rs
    ("Correlation Matrix (1m Returns)", "Korelasyon Matrisi (1m Getiriler)"),
    ("Esc: close", "Esc: kapat"),

    // ui/daterange.rs
    ("Date Range · {}", "Tarih Aralığı · {}"),
    ("   (switching to {} timeframe)", "   (periyot {} yapılacak)"),
    ("   Times are local · empty end = now", "   Saatler yerel saatte · Bitiş boşsa şimdi"),
    ("   Local time · empty end = now", "   Yerel saat · Bitiş boşsa şimdi"),
    ("Timeframe: ", "Periyot: "),
    ("Start", "Başlangıç"),
    ("End", "Bitiş"),
    ("Format: 2024-03-10 · 2024-03-10 14:30", "Biçim: 2024-03-10 · 10.03.2024 14:30"),
    (
        "d: last day · w: last week · m: last month · y: year start",
        "d: son gün · w: son hafta · m: son ay · y: yıl başı",
    ),
    ("d day · w week · m month · y year start", "d gün · w hafta · m ay · y yıl başı"),
    (
        "Enter: go · Tab: field · Ctrl+U: clear · Esc: close",
        "Enter: git · Tab: alan · Ctrl+U: temizle · Esc: kapat",
    ),

    // ui/depth.rs
    ("Order Book Depth · {}", "Emir Defteri Derinliği · {}"),
    ("{} Fetching depth…", "{} Derinlik verisi çekiliyor…"),
    ("bid {} ", "alış {} "),
    ("ask {} ", "satış {} "),
    ("BID  ", "ALIŞ "),
    ("  ASK ", " SATIŞ"),
    ("10 bp band: ", "10 bp bant: "),
    ("· imbalance ", "· dengesizlik "),
    ("◆ wall: ", "◆ duvar: "),
    ("ask", "satış"),
    ("bid", "alış"),
    (
        "Refreshes every 5s · r: refresh now · E/Esc: close",
        "Her 5 sn yenilenir · r: şimdi yenile · E/Esc: kapat",
    ),

    // ui/exchanges.rs
    ("Multi-Exchange & Funding Arbitrage · {}", "Çoklu Borsa & Fonlama Arbitrajı · {}"),
    ("Long {} / Short {}  →  annual +{:.2}% APR", "Long {} / Short {}  →  yıllık +{:.2}% APR"),
    ("{} Fetching Bybit / OKX data…", "{} Bybit / OKX verileri çekiliyor…"),
    ("Exchange", "Borsa"),
    ("Price", "Fiyat"),
    ("Diff (bp)", "Fark (bp)"),
    ("Fund (8s)", "Fon (8s)"),
    ("Annual APR", "Yıllık APR"),
    ("Arbitrage: ", "Arbitraj: "),
    ("r: refresh · Esc: close", "r: yenile · Esc: kapat"),

    // ui/footer.rs
    ("help", "yardım"),
    ("quit", "çıkış"),
    (" · ⚑ {} alert{:p}", " · ⚑ {} alarm{:p}"),

    // ui/funding.rs
    ("Funding History & Market Breadth · {}", "Fonlama Geçmişi & Piyasa Genişliği · {}"),
    ("{} Fetching market data…", "{} Piyasa verisi çekiliyor…"),
    (" · {} contract{:p}", " · {} sözleşme{:p}"),
    ("{} Fetching funding history…", "{} Fonlama geçmişi çekiliyor…"),
    ("Last {} period{:p} (~{} days) total ", "Son {} dönem{:p} (~{} gün) toplam "),
    (" · peak ±{:.4}%", " · tepe ±{:.4}%"),
    ("   (annual ≈ {}{:.1}%)", "   (yıllık ≈ {}{:.1}%)"),
    ("Up ", "Yükselen "),
    (" · Down ", " · Düşen "),
    (" · Avg funding (8s) ", " · Ort. fonlama (8s) "),
    ("r: refresh · N/Esc: close", "r: yenile · N/Esc: kapat"),
    (" · annual cost (long) ≈ ", " · yıllık maliyet (uzun) ≈ "),

    // ui/header.rs
    ("Terminal too small · at least {}×{}", "Terminal çok küçük · en az {}×{}"),
    ("  PERP", "  Sürekli"),
    ("Vol ", "Hacim "),
    ("Fund ", "Fon "),
    (" offline", " çevrimdışı"),
    (" connecting", " bağlanıyor"),

    // ui/heatmap.rs
    ("{} Fetching heatmap data…", "{} Isı haritası verisi çekiliyor…"),
    ("Market Heatmap (Top 20 by Volume)", "Piyasa Isı Haritası (En Yüksek Hacimli 20)"),
    (
        "Arrows: select · Enter: open chart · r: refresh · Esc: close",
        "Oklar: seç · Enter: grafiği aç · r: yenile · Esc: kapat",
    ),

    // ui/help.rs
    ("Keys & Shortcuts · tui-btc v{}", "Tuşlar ve Kısayollar · tui-btc v{}"),
    ("Navigation, Scanning & Workspaces", "Gezinme, Tarama & Masalar"),
    ("Switch symbol", "Sembol değiştir"),
    ("Search-add · Remove · Market Scanner", "Ara-ekle · Çıkar · Piyasa Tarayıcı"),
    ("Heatmap · Correlation · Exchange Arb", "Isı Haritası · Korelasyon · Borsa Arb"),
    ("Radar · Funding/Breadth · Depth", "Radar · Fonlama/Genişlik · Derinlik"),
    ("Timeframe: 1w 1d 4h 1h 30m 15m 5m 1m 1s", "Periyot: 1w 1d 4h 1h 30m 15m 5m 1m 1s"),
    ("+ -  wheel", "+ -  teker"),
    ("Zoom: cursor fixed · far candles merge", "Zoom: imleç sabit · uzakta mumlar birleşir"),
    ("Price scale · PgUp/PgDn pan · z: fit", "Fiyat ölçeği · PgUp/PgDn kaydır · z: sığdır"),
    ("Go to date range (pick a period)", "Tarih aralığına git (dönem seç)"),
    ("Pan left-right", "Sola-sağa kaydır"),
    ("Oldest / newest candle · Space: follow", "En eski / en yeni mum · Boşluk: takip"),
    ("Workspaces: Scalp / Swing / MTF / Quant", "Masalar: Scalp / Swing / MTF / Quant"),
    ("Save current view to workspace", "Geçerli görünümü masaya kaydet"),
    ("Book price grouping (×1..×500)", "Defter fiyat gruplama (×1..×500)"),
    ("Mouse", "Fare"),
    ("Drag · Wheel · Shift+wheel: price", "Sürükle · Tekerlek · Shift+teker: fiyat"),
    ("Command palette · CSV export", "Komut paleti · CSV dışa aktar"),
    ("Mouse cursor · Refresh · Help · Quit", "Fare imleci · Yenile · Yardım · Çıkış"),
    ("Indicators, Backtest & Trading", "Göstergeler, Backtest & İşlem"),
    ("Volume · SMA · EMA", "Hacim · SMA · EMA"),
    ("Supertrend · Divergence · Settings", "Supertrend · Divergence · Ayarlar"),
    ("Ichimoku · Market Structure (BOS/CHoCH)", "Ichimoku · Piyasa Yapısı (BOS/CHoCH)"),
    ("Sessions (Asia/London/NY) · Liquidation", "Oturumlar (Asya/Londra/NY) · Likidasyon"),
    ("Volume Profile (VPVR+POC) · Fibonacci", "Hacim Profili (VPVR+POC) · Fibonacci"),
    ("S/R levels · Trend (Ctrl+D clears)", "Destek/Direnç · Trend (Ctrl+D temizle)"),
    ("Chart type · Log · % axis · Ruler", "Grafik türü · Log · % ekseni · Cetvel"),
    (
        "Quick Backtest (5 strategies, sweep)",
        "Anlık Backtest (5 strateji, tarama)",
    ),
    ("Layout (1/2/4/MTF) · Panel · 6 Themes", "Düzen (1/2/4/MTF) · Panel · 6 Tema"),
    ("Alerts (price, rsi, volume, cross)", "Alarmlar (fiyat, rsi, hacim, kesişim)"),
    ("Position / R:R (1.5× ATR) · Portfolio", "Pozisyon / R:R (1.5× ATR) · Portföy"),
    ("Paper Trading · s: ATR targets · e: CSV", "Paper Trading · s: ATR hedef · e: CSV"),

    (
        "Replay: arrows step · Space play · Esc",
        "Tekrar: oklar adım, Boşluk oynat, Esc",
    ),

    // ui/ind_settings.rs
    ("Indicator Period Settings", "Gösterge Periyot Ayarları"),
    ("Bollinger Period", "Bollinger Periyot"),
    ("Bollinger Mult", "Bollinger Çarpan"),
    ("RSI Period", "RSI Periyot"),
    ("Supertrend Period", "Supertrend Periyot"),
    ("Supertrend Mult", "Supertrend Çarpan"),
    ("Enter: apply · d: defaults · Esc: cancel", "Enter: uygula · d: varsayılan · Esc: iptal"),

    // ui/pane.rs
    ("{} {} · loading {}…", "{} {} · {} yükleniyor…"),
    ("RANGE {} → {}  ·  Space: live", "ARALIK {} → {}  ·  Boşluk: canlı"),
    (" [SCALE ×{:.0}]", " [ÖLÇEK ×{:.0}]"),
    (" [SCALE ×{:.1}]", " [ÖLÇEK ×{:.1}]"),
    (" RANGE", " ARALIK"),
    ("Not enough room for the chart", "Grafik için yer yetersiz"),
    ("  data unavailable", "  verisi alınamadı"),
    ("  ·  retrying automatically", "  ·  otomatik yeniden deneniyor"),
    ("  loading data", "  verisi yükleniyor"),
    (" [RANGE]", " [ARALIK]"),
    (" [HISTORY]", " [GEÇMİŞ]"),
    ("close ", "kapanış "),
    ("STR ", "YAP "),
    ("SES ", "OTU "),
    ("LIQ ", "LİK "),

    (" [REPLAY]", " [TEKRAR]"),
    (" REPLAY", " TEKRAR"),
    (
        "REPLAY · {} candle{:p} left  ·  → ← step · Space play · {} {} speed · Esc exit",
        "TEKRAR · {} mum{:p} kaldı  ·  → ← adım · Boşluk oynat · {} {} hız · Esc çık",
    ),

    // ui/panel.rs
    ("ORDER BOOK [×{}]", "EMİR DEFTERİ [×{}]"),
    ("ORDER BOOK", "EMİR DEFTERİ"),
    ("B {:2}% ", "A {:2}% "),
    (" {:2}% A", " {:2}% S"),
    ("Size", "Miktar"),
    ("Total", "Toplam"),
    ("Waiting for order book…", "Emir defteri bekleniyor…"),
    ("RECENT TRADES", "SON İŞLEMLER"),
    ("Time", "Zaman"),
    ("LIQ L", "LİK L"),
    ("LIQ S", "LİK S"),
    ("Waiting for trades…", "İşlemler bekleniyor…"),

    // ui/paper.rs
    ("Paper Trading & Journal · {}", "Paper Trading & Günlük · {}"),
    (
        "Open Positions ({}) · Pending Limit Orders ({}):",
        "Açık Pozisyonlar ({}) · Bekleyen Limit Emirleri ({}):",
    ),
    (" 1:Orders & Pos ", " 1:Emir & Pozisyon "),
    (" 2:Journal ", " 2:Günlük & Eğri "),
    ("   Balance: ", "   Bakiye: "),
    ("Side (Space): ", "Yön (Boşluk): "),
    (
        "   (empty Limit opens a Market order at once)",
        "   (Limit boşsa Piyasa emriyle hemen açılır)",
    ),
    ("Limit (empty=Market)", "Limit (boş=Piyasa)"),
    ("Size (base)", "Miktar (baz)"),
    ("Leverage (x)", "Kaldıraç (x)"),
    ("Take Profit (TP)", "Kar Al (TP)"),
    ("Stop Loss (SL)", "Zarar Kes (SL)"),
    (
        "s: ATR targets (SL 1.5× / TP 3×) · e: export journal to CSV",
        "s: ATR hedefleri (SL 1.5× / TP 3×) · e: işlem günlüğünü CSV aktar",
    ),
    (
        "Enter: open · c: close · Tab: field · 1/2: tab · R: reset · Esc: close",
        "Enter: aç · c: kapat · Tab: alan · 1/2: sekme · R: sıfırla · Esc: kapat",
    ),
    ("Equity curve: ", "Equity eğri: "),
    ("No closed paper trades yet.", "Henüz kapanmış paper işlem yok."),
    ("Reason", "Neden"),
    (
        "1/2: tab · R: reset account to $10,000 · Esc: close",
        "1/2: sekme · R: hesabı $10,000'a sıfırla · Esc: kapat",
    ),

    // ui/portfolio.rs
    ("Local Portfolio Summary", "Yerel Portföy Özeti"),
    ("Mark", "Güncel"),
    ("Margin", "Marjin"),
    (
        "No open local positions — press P to add one.",
        "Açık yerel pozisyon yok — eklemek için P tuşuna basın.",
    ),
    ("Total Margin: ", "Toplam Marjin: "),
    ("Total PnL: ", "Toplam PnL: "),
    ("Live account unreadable: ", "Gerçek hesap okunamadı: "),
    ("  ·  y: retry", "  ·  y: yeniden dene"),
    ("Live Account (read-only)  ", "Gerçek Hesap (salt-okunur)  "),
    ("Wallet ", "Cüzdan "),
    ("Reading live account…", "Gerçek hesap okunuyor…"),
    ("Live account (read-only): off · ", "Gerçek hesap (salt-okunur): kapalı · "),
    (" to enable", " ile açılır"),
    ("Live", "Gerçek"),
    ("Sign", "İşaret"),
    ("  {} position{:p}  ", "  {} pozisyon{:p}  "),
    (
        "↑↓: select · Enter: go to symbol · d: delete · y: refresh account · Esc: close",
        "↑↓: seç · Enter: sembole git · d: sil · y: hesabı yenile · Esc: kapat",
    ),
    (
        "↑↓: select · Enter: go to symbol · d: delete · Esc: close",
        "↑↓: seç · Enter: sembole git · d: sil · Esc: kapat",
    ),

    // ui/position.rs
    ("Position / R:R Calculator · {}", "Pozisyon / R:R Hesaplayıcı · {}"),
    ("{}  ·  for a 1.5× ATR SL ", "{}  ·  1.5× ATR SL için "),
    ("Entry price", "Giriş fiyatı"),
    ("Risk Budget ($)", "Risk Bütçesi ($)"),
    ("Side (Space):", "Yön (Boşluk):"),
    ("Suggested size: ", "Önerilen miktar: "),
    ("(a: apply)", "(a: uygula)"),
    (
        "Tab/↑↓: field · Enter: save · d: delete · Esc: cancel",
        "Tab/↑↓: alan · Enter: kaydet · d: sil · Esc: iptal",
    ),

    // ui/radar.rs
    ("{} Scanning market…", "{} Piyasa taranıyor…"),
    (
        "Live: {} coin{:p} moving ≥ {:.1}%/min within the last {}s",
        "Canlı: son {2} sn içinde ≥ %{1:.1}/dk hızla hareket eden {0} coin{:p}",
    ),
    ("Anomaly Radar · Sudden Moves", "Anomali Radarı · Ani Hareketler"),
    (
        "Top 24h movers — waiting for a snapshot for live speed",
        "24 saatlik en hareketli coinler — canlı hız için anlık görüntü bekleniyor",
    ),
    ("Move", "Hareket"),
    ("Speed", "Hız"),
    ("24h", "24s"),
    (
        "↑↓: select · Enter: chart · r: refresh · Esc: close",
        "↑↓: seç · Enter: grafik · r: yenile · Esc: kapat",
    ),

    // nouns used with a count (plural suffix {:p})
    ("{} · {} · {} candle{:p}{}", "{} · {} · {} mum{:p}{}"),
    ("{} candle{:p}", "{} mum{:p}"),
    ("{} · {} · {} candle{:p}", "{} · {} · {} mum{:p}"),

    // footer bar labels
    ("vol", "hacim"),
    ("off", "alt"),
    ("find", "ara"),
    ("scan", "tara"),
    ("symbol", "sembol"),
    ("tf", "periyot"),
    ("pan", "kaydır"),
    // 'panel': same in both languages, no entry needed
    ("theme", "tema"),
    ("alert", "alarm"),
    ("pos", "poz"),
    ("cmd", "komut"),

    // ui/scanner.rs
    ("Market Scanner ({} contract{:p})", "Piyasa Tarayıcı ({} sözleşme{:p})"),
    ("Volume(USDT)", "Hacim(USDT)"),
    ("24h %", "24s %"),
    (
        "↑↓: select · ←→/1-4: tab · Enter: open chart · r: refresh · Esc: close",
        "↑↓: seç · ←→/1-4: sekme · Enter: grafiği aç · r: yenile · Esc: kapat",
    ),

    // ui/search.rs
    ("{:<8}  {} decimals", "{:<8}  {} ondalık"),
    (
        "{} contract{:p} · Enter: add/select · Esc: close",
        "{} sözleşme{:p} · Enter: ekle/seç · Esc: kapat",
    ),
    ("Search / Add Symbol", "Sembol Ara / Ekle"),
    (
        "No matching contract (Enter adds a custom one)",
        "Eşleşen sözleşme yok (Enter ile özel ekle)",
    ),

    // shared labels (more than one file)
    ("Symbol", "Sembol"),
    ("Side", "Yön"),
    ("Entry", "Giriş"),
    ("Exit", "Çıkış"),

    // input/forms.rs, input/pickers.rs
    ("{} position deleted", "{} pozisyonu silindi"),

    // sessions.rs
    ("ASIA", "ASYA"),
}
