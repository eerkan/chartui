# tui-btc

Terminalde canlı **Binance USDT-M Futures** nicel analiz, backtest ve işlem simülasyon masası:
çoklu grafik, MTF 2×2, piyasa tarayıcı & ısı haritası, 5 stratejili anlık backtester (Sharpe'lı
karşılaştırma matrisi), çoklu borsa (Binance/Bybit/OKX) fonlama arbitrajı, `$10,000` Paper Trading
+ işlem günlüğü, kurumsal akış & türev zekâsı (Top Trader / Taker oranı, OI ve fonlama geçmişi,
derinlik grafiği, anomali radarı), Ichimoku, piyasa yapısı (BOS/CHoCH), oturumlar, likidasyon
kümeleri, teknik göstergeler (Supertrend, ATR, Divergence, VPVR, CVD, StochRSI, Fibonacci, RSI,
MACD, Bollinger, VWAP), çizim araçları, Telegram/Discord alarmları ve komut paleti. API anahtarı
gerekmez; isteyen gerçek hesabını **salt-okunur** bağlayabilir.

```sh
tui-btc                                         # kayıtlı ayarlarla açılır
tui-btc SOLUSDT --tf 1d --sub cvd               # günlük grafik + CVD
tui-btc BTC --split mtf --theme tokyo           # aynı coinin 4h/1h/15m/1m MTF 2x2 görünümü
cargo run --release                             # kaynaktan
```

## Özellikler

- **Kurumsal Akış & Türev Zekâsı:** Grafik başlığında **Top Trader Long/Short** ve **Taker
  Alış/Satış oranı**; alt bölmede **StochRSI** ve **OI geçmişi** (`i`); **Emir Defteri Derinlik
  Grafiği** (`E` — 500 seviye, 10 bp bant dengesizliği, `◆` duvar işaretleri); **Fonlama Geçmişi &
  Piyasa Genişliği** (`N` — son 30 dönem, uzun yön yıllık maliyeti); fiyat hızına dayanan
  **Anomali Radarı** (`R`).
- **İleri Grafik:** **Ichimoku** bulutu + Tenkan/Kijun (`C`), otomatik **piyasa yapısı** — BOS/CHoCH
  ve mum formasyonları (`Y`), **Asya / Londra / New York oturum** çizgileri ve oturum yüksek/düşük
  seviyeleri (`Z`, yalnızca 4h ve altı), fiyata göre **tahmini likidasyon kümeleri** (`n` — 10x /
  25x / 50x / 100x).
- **Dinamik sembol arama (`/`) · Piyasa Tarayıcı (`S`) · Isı Haritası (`H`):** 522+ USDT-M sürekli
  sözleşmede canlı arama, ekleme/çıkarma (`x`), **Yükselenler / Düşenler / Hacim / Fonlama** taraması
  ve en yüksek hacimli 20 coinin renk yoğunluklu **Isı Haritası**.
- **Nicel Analiz & Sinyal Motoru:** **Supertrend + ATR(14)** (`U`), **RSI / CVD Uyumsuzluk**
  işaretleri (`M`), **Pearson Korelasyon Matrisi** (`K`) ve **5 Stratejili Anlık Backtester** (`B` —
  EMA Kesişimi, RSI Dönüşü, Bollinger Dönüş, MACD Kesişimi, Supertrend; Net Getiri, Win Rate,
  Profit Factor, Max DD, **Sharpe**, bakiye eğrisi ve isteğe bağlı grafikte `▲`/`▼` sinyal okları).
  `m` ile beş strateji yan yana: en iyi net getiri `★` ile işaretlenir, `Enter` ayrıntıya iner.
- **Paper Trading & İşlem Günlüğü (`J`):** `$10,000` sanal bakiye, Piyasa/Limit Long & Short
  emirler, canlı fiyatlarla otomatik `TP`/`SL`/`LİK` tetikleme, kapanan işlemler günlüğü,
  win rate ve equity eğrisi (`~/.config/tui-btc/paper.toml`). Açık pozisyonlar grafikte
  `PGİR`/`PTP`/`PSL` çizgisiyle görünür; `s` tek tuşla **3×ATR kar al / 1.5×ATR zarar kes** doldurur,
  `e` günlüğü CSV olarak dışa aktarır (`~/Downloads`).
- **Çoklu Borsa & Fonlama Arbitrajı (`X`):** Binance, **Bybit** ve **OKX** canlı sürekli vadeli
  fiyatları, baz puan farkı (`bp`), 8 saatlik fonlama, yıllıklandırılmış `APR %` ve en iyi
  arbitraj çifti önerisi.
- **9 Periyot (`1`–`9`) & Sınırsız Geçmiş Kaydırma:** `1w`, `1d`, `4h`, `1h`, `30m`, `15m`, `5m`,
  `1m`, `1s`; sola kaydırdıkça otomatik eski mum yükleme (`3,000` muma kadar).
- **Kayıtlı Çalışma Alanları (`F1`–`F4`) & Gösterge Ayarları (`I`):** Tek tuşla **Scalping (`F1`)**,
  **Swing (`F2`)**, **MTF 2×2 (`F3`)**, **Quant (`F4`)** masalarına geçiş; `:ws save 2` geçerli
  görünümü (periyot, düzen, göstergeler, tema) o masaya kaydeder, `:ws reset 2` yerleşik masayı
  geri getirir; uygulama içi modal ile SMA/EMA/BB/RSI/Supertrend periyotlarını canlı düzenleme.
- **Çoklu Düzen (`w`):** `1x1` (tek), `2'li` (yan yana), `2x2` (4 coin) ve **`MTF`** (seçili
  coinin `4h / 1h / 15m / 1m` periyotları aynı anda).
- **Grafik & Çizim:** Mum / **Heikin-Ashi** / **Çizgi-Alan** (`c`), **Logaritmik** ölçek (`L`),
  **Ölçüm Cetveli** (`m` veya `Shift+Sürükle`), **Hacim Profili (VPVR + POC)** (`V`),
  **Otomatik Fibonacci** (`F`), kalıcı **Destek/Direnç (`D`)** ve **Trend Çizgisi (`T`)**.
- **Göstergeler:** `SMA` (`a`), `EMA` (`e`), `Bollinger` (`b`), oturum `VWAP` (`u`), `Supertrend` (`U`),
  hacim (`v`) ve alt bölmede **RSI / MACD / CVD / StochRSI / OI** (`i`).
- **Futures & Emir Defteri:** **Açık Pozisyon (OI)**, **Global Long/Short Oranı**, **Spot–Futures Basis**,
  fonlama geri sayımı; yan panelde **Fiyat Gruplama (`,` / `.`, `×1..×500`)**, **Alış/Satış Baskı Çubuğu**,
  **Duvar vurgusu (`◆`)**, balina işlemleri (`■`) ve `@forceOrder` likidasyon takibi.
- **Alarmlar (`A`):** Fiyat (`62000`), RSI (`rsi>70`, `rsi<30`) ve 1 dk ani hareket (`%1.5`)
  alarmları; tetiklendiğinde terminal zili + macOS masaüstü bildirimi ve tanımlıysa
  **Telegram / Discord / Slack** mesajı.
- **Pozisyon / R:R Hesaplayıcı (`P`) & Portföy Özeti (`O`):** `GİR`/`TP`/`SL`/`LİK` çizgileri,
  canlı PnL / ROE %, **R:R oranı**, Risk (`$`) bütçesinden **önerilen miktar (`a`)**,
  **1.5× ATR otomatik SL önerisi (`s`)**, tüm pozisyonların toplam özeti ve anahtar tanımlıysa
  **gerçek hesap** özeti (cüzdan, gerçekleşmemiş PnL, açık pozisyonlar; `y` yeniler).
- **Komut Paleti (`:`) & Dışa Aktarma (`Ctrl+S`):** `:add`, `:rm`, `:tf`, `:theme`, `:split`,
  `:alert`, `:hline`, `:clear`, `:scan`, `:heatmap`, `:corr`, `:arb`, `:bt`, `:paper`, `:ind`,
  `:ws 1..4`, `:ws save 1..4`, `:ws reset 1..4`, `:portfolio`, `:depth`, `:funding`, `:radar`,
  `:ichi`, `:yapi`, `:oturum`, `:lik`, `:st`, `:div`, `:export csv`, `:export html`, `:q`.
- **6 Tema (`t`) & Kalıcı Ayarlar:** Binance Koyu, Catppuccin, Tokyo Night, Bloomberg Amber,
  Monokrom, Açık — tümü `~/.config/tui-btc/config.toml` dosyasına kaydedilir.

## Kısayollar

| Tuş | İşlev |
| --- | --- |
| `↑` / `↓` · `j` / `k` · `Tab` | Sembol değiştir |
| `/` · `x` · `S` · `H` | Ara-ekle · çıkar · Piyasa Tarayıcı · Isı Haritası |
| `K` · `X` · `B` · `J` | Korelasyon Matrisi · Çoklu Borsa Arb · Backtester (`m`: tablo) · Paper Trading |
| `E` · `N` · `R` | Derinlik grafiği · Fonlama geçmişi & piyasa genişliği · Anomali radarı |
| `C` · `Y` · `Z` · `n` | Ichimoku · Piyasa yapısı (BOS/CHoCH) · Oturumlar · Likidasyon kümeleri |
| `←` / `→` · `h` / `l` · `1`–`9` | Periyot: `1w 1d 4h 1h 30m 15m 5m 1m 1s` |
| `+` / `-` · `[` / `]` · `Boşluk` | Yakınlaştır · sola-sağa kaydır (sınırsız geçmiş) · canlı takip |
| `F1` – `F4` | Çalışma alanları: Scalping / Swing / MTF 2×2 / Quant |
| `,` · `.` | Emir defteri fiyat gruplaması (`×1`, `×10`, `×50`, `×100`, `×500`) |
| `v` · `a` · `e` · `b` · `u` | Hacim · SMA · EMA · Bollinger · VWAP |
| `U` · `M` · `I` | Supertrend + ATR · RSI/CVD Divergence · Gösterge Ayarları |
| `i` · `V` · `F` | Alt bölme (RSI/MACD/CVD/StochRSI/OI) · VPVR+POC · Fibonacci |
| `D` · `T` · `Ctrl+D` | Destek/Direnç çizgisi · Trend çizgisi · Çizimleri temizle |
| `c` · `L` · `m` | Grafik tipi (Mum/HA/Çizgi) · Log ölçek · Ölçüm cetveli |
| `w` · `p` · `t` | Düzen (1x1/2'li/2x2/MTF) · Yan panel · 6 Tema |
| `A` · `P` · `O` | Alarmlar · Pozisyon/R:R (`1.5× ATR` SL) · Portföy özeti (`y`: hesabı yenile) |
| `:` · `Ctrl+S` | Komut paleti · Mumları CSV dışa aktar (`~/Downloads`) |
| `f` · `r` · `?` · `q` | Fare imleci · Yenile · Yardım · Çıkış |

Sürüm uygulama içinde üç yerde görünür: alt durum satırında (`Binance USDT-M · v0.6.2`), yardım
ekranının başlığında ve `:version` komutuyla. Değer `Cargo.toml`'dan derleme zamanında alınır.

## Ortam değişkenleri

| Değişken | Anlamı |
| --- | --- |
| `TUI_BTC_COLOR` | `truecolor` ya da `256` |
| `TUI_BTC_CONFIG` / `TUI_BTC_NO_CONFIG` | Özel ayar yolu / ayarları kapat (`1`) |
| `TUI_BTC_PAPER` | Özel paper hesap dosyası yolu (`~/.config/tui-btc/paper.toml`) |
| `TUI_BTC_NO_NOTIFY` | `1` ise alarm zili, macOS bildirimi ve uzak bildirimler kapanır |
| `TUI_BTC_API_KEY` / `TUI_BTC_API_SECRET` | Gerçek hesabı **salt-okunur** bağlar (bkz. aşağıda) |
| `TUI_BTC_WEBHOOK_URL` | Discord / Slack gelen webhook'u; alarm metni `content` ve `text` alanında gönderilir |
| `TUI_BTC_TELEGRAM_TOKEN` / `TUI_BTC_TELEGRAM_CHAT` | Telegram botu ve sohbet kimliği (ikisi birden gerekli) |
| `TUI_BTC_EXPORT_DIR` | CSV dışa aktarma dizini (varsayılan `~/Downloads`) |
| `BINANCE_FAPI_BASE` / `BINANCE_SPOT_BASE` / `BINANCE_FAPI_WS` | Özel API/WS uç noktaları |

Hiçbir bildirim hedefi tanımlı değilken uygulama yalnızca Binance'e bağlanır; webhook/Telegram
yalnızca ilgili değişkenler tanıldığında devreye girer ve alarm metni sembol ile koşul özetinden
başka şey içermez.

### Gerçek hesap (salt-okunur)

```sh
export TUI_BTC_API_KEY=...        # yalnızca okuma izinli anahtar
export TUI_BTC_API_SECRET=...
tui-btc                           # O → "Gerçek Hesap (salt-okunur)"
```

- Yalnızca iki imzalı **GET** uç noktası çağrılır: `/fapi/v3/positionRisk` ve `/fapi/v3/balance`
  (eski sunucularda `v2`). Uygulama emir gönderen hiçbir kod yolu içermez.
- Anahtarlar yalnızca ortam değişkeninden okunur; ayar dosyasına yazılmaz, ekrana ya da hata
  iletilerine (URL, imza) yansımaz. Portföy penceresi açıkken en fazla 15 sn'de bir yenilenir.
- Binance'te **"Okuma" izni olan, işlem izni olmayan** bir anahtar kullanın.

## Bilinen sınırlar

- **Ichimoku** bulutu 26 bar ileriye taşınmaz (gelecek için yatayda yer ayrılmaz); Tenkan/Kijun
  ve geçmiş bulut çizilir.
- **Oturum saatleri** sabit UTC'dir (Asya 00:00–08:00, Londra 08:00–16:00, New York 13:30–21:30);
  yaz saati uygulanmaz. Zaman ekseni yerel saattir.
- **Likidasyon kümeleri** bir kestirimdir: yakın geçmişin swing tepe/dipleri hacim ağırlığıyla
  işaretlenir ve bakım marjı %0.5 kabul edilir; gerçek likidasyon verisi değildir.
- **Anomali radarı** 24 saatlik hacim değişimini ölçemez (yuvarlanan hacim saniyeler içinde
  hareket etmez); iki anlık görüntü arasındaki fiyat hızına (≥ %0.5/dk) dayanır. İlk anlık
  görüntüden önce 24 saatlik en hareketli coinler `–` hız sütunuyla listelenir.
- **Sharpe** işlem başına ve `√n` ölçeklidir; yıllıklandırılmamıştır.
- **Gerçek hesap** bağlantısı: HMAC-SHA256 imzası resmî test vektörleriyle doğrulanmış ve gerçek
  API'ye karşı yalnızca geçersiz anahtar yolu (reddedilir, sızıntı yok) sınanmıştır. Gerçek anahtarla
  pozisyon/bakiye yanıtı bu geliştirme ortamında denenmemiştir; ilk bağlandığında `O` penceresindeki
  değerleri borsanın kendi ekranıyla karşılaştırın.

## Geliştirme

```sh
cargo fmt --all -- --check                                # biçim (rustfmt varsayılanları)
cargo clippy --all-targets --all-features -- -D warnings  # lintler: 0 uyarı beklenir
cargo test                                                # birim + entegrasyon + doc testleri (örnek veri)
cargo test --test binance live_ -- --ignored             # gerçek Binance API'sine karşı (ağ gerekir)
cargo build --features dev --example snapshot && \
  ./target/debug/examples/snapshot 160x44 /tmp/s.html --ichi --structure --funding
scripts/html2png.sh /tmp/s.html /tmp/s.png                # ekran görüntüsü
scripts/smoke.py                                          # kurulu ikiliyi sahte terminalde dener (ağ gerekir)
```

Testler Rust'ın yerleşik düzenine göre iki katmandır. `tests/` altında her modül için yalnızca
genel API'yi kullanan entegrasyon testleri durur (`app`, `binance`, `chart`, `cli`, `config`,
`export`, `indicators`, `input`, `notify`, `paper`, `sample`, `strategy`, `stream`, `theme`) ve
ekran testi (`render.rs`). `src/` içinde yalnızca özel (private) dahili parçalara erişen birim
testleri kalır: `runtime` yük planlayıcısı, `binance` içindeki `SignedError` ve REST mum satırı
ayrıştırıcısı, özel `num` modülü ve ikilideki kilit kapsamı testleri. Yeni bir test yazarken genel
API ile sınayabiliyorsan `tests/` altına ekle.

Kod, Rust 2024 edition'ıyla yazılır ve standartları `Cargo.toml`'deki `[lints]` bölümü zorlar:
`unsafe` yasak (`forbid`), `clippy::all` + `clippy::pedantic` açık (istisnalar gerekçeleriyle aynı
yerde), her genel öğe belgelenmiş (`missing_docs`) ve `Debug` üretir. Test dışı kodda `unwrap`,
`expect`, `panic!` yasaktır; hata yolları `Option`/`Result` ile ifade edilir. Düz `cargo test` ekran
testlerini de çalıştırır: 34 ekran durumu 168 terminal boyutunda panik vermeden ve tıklama hedefleri
ekran içinde kalarak çizilir. Sıfır panik güvencesi bu testlere dayanır; dizin erişimi ve aritmetik
taşma lintleri (`indexing_slicing`, `arithmetic_side_effects`) yaklaşık 870 noktaya dokuğu için
açık değildir.

Yatırım tavsiyesi değildir.
