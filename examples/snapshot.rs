//! Geliştirici aracı: bir kareyi HTML olarak dışa aktarır (görsel inceleme için).

use std::time::Duration;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use tui_btc::app::{
    App, ChartMode, LayoutMode, Modal, Position as TradePos, Ruler, ScannerTab, Side, SubPane,
    TrendLine,
};
use tui_btc::export::buffer_to_html;
use tui_btc::strategy::StrategyId;
use tui_btc::theme::{Theme, ThemeId};
use tui_btc::ui;

struct Opts {
    size: (u16, u16),
    out: String,
    live: Option<u64>,
    symbol: Option<usize>,
    tf: Option<usize>,
    theme: ThemeId,
    layout: LayoutMode,
    mode: ChartMode,
    sub_pane: SubPane,
    bb: bool,
    ema: bool,
    vwap: bool,
    vpvr: bool,
    fib: bool,
    supertrend: bool,
    div: bool,
    ichi: bool,
    structure: bool,
    sessions: bool,
    liq: bool,
    depth: bool,
    funding: bool,
    radar: bool,
    matrix: bool,
    bt_overlay: bool,
    book_group: u8,
    drawings: bool,
    log_scale: bool,
    crosshair: bool,
    ruler: bool,
    search: bool,
    scanner: bool,
    portfolio: bool,
    backtest: bool,
    heatmap: bool,
    corr: bool,
    exchanges: bool,
    paper: bool,
    ind: bool,
    cmd: bool,
    alert: bool,
    position: bool,
    help: bool,
    indexed: bool,
    text: bool,
    zoom: Option<usize>,
    empty: bool,
    error: bool,
}

const USAGE: &str = "kullanım: snapshot <W>x<H> <çıkış.html> [--live S] [--symbol N] [--tf N] \
[--theme AD] [--split 1|2|4|mtf] [--mode mum|ha|cizgi] [--sub rsi|macd|cvd] [--bb] [--ema] [--vwap] \
[--vpvr] [--fib] [--supertrend] [--div] [--ichi] [--structure] [--sessions] [--liq] [--bt-overlay] \
[--matrix] [--book-group N] [--drawings] [--log] [--crosshair] [--ruler] [--search] [--scanner] \
[--portfolio] [--backtest] [--heatmap] [--corr] [--exchanges] [--depth] [--funding] [--radar] \
[--paper] [--ind] [--cmd] [--alert] [--position] [--help] [--256] [--text]";

fn number(arg: Option<String>, flag: &str) -> Result<usize, String> {
    arg.and_then(|v| v.parse().ok())
        .ok_or_else(|| format!("{flag} için sayı gerekli"))
}

fn parse() -> Result<Opts, String> {
    let mut args = std::env::args().skip(1);
    let size = args.next().ok_or(USAGE.to_string())?;
    let (w, h) = size
        .split_once('x')
        .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
        .ok_or_else(|| USAGE.to_string())?;
    let out = args.next().ok_or(USAGE.to_string())?;
    let mut opts = Opts {
        size: (w, h),
        out,
        live: None,
        symbol: None,
        tf: None,
        theme: ThemeId::Binance,
        layout: LayoutMode::Single,
        mode: ChartMode::Candles,
        sub_pane: SubPane::None,
        bb: false,
        ema: false,
        vwap: false,
        vpvr: false,
        fib: false,
        supertrend: false,
        div: false,
        ichi: false,
        structure: false,
        sessions: false,
        liq: false,
        depth: false,
        funding: false,
        radar: false,
        matrix: false,
        bt_overlay: false,
        book_group: 0,
        drawings: false,
        log_scale: false,
        crosshair: false,
        ruler: false,
        search: false,
        scanner: false,
        portfolio: false,
        backtest: false,
        heatmap: false,
        corr: false,
        exchanges: false,
        paper: false,
        ind: false,
        cmd: false,
        alert: false,
        position: false,
        help: false,
        indexed: false,
        text: false,
        zoom: None,
        empty: false,
        error: false,
    };
    let mut rest = args;
    while let Some(a) = rest.next() {
        let mut next = || rest.next();
        match a.as_str() {
            "--live" => opts.live = Some(number(next(), "--live")? as u64),
            "--symbol" => opts.symbol = Some(number(next(), "--symbol")?),
            "--tf" => opts.tf = Some(number(next(), "--tf")?),
            "--theme" => {
                let v = next().ok_or("--theme için ad gerekli")?;
                opts.theme = ThemeId::parse(&v).ok_or_else(|| format!("bilinmeyen tema: {v}"))?;
            }
            "--split" => {
                let v = next().ok_or("--split için 1/2/4/mtf gerekli")?;
                opts.layout =
                    LayoutMode::parse(&v).ok_or_else(|| format!("geçersiz düzen: {v}"))?;
            }
            "--mode" => {
                let v = next().ok_or("--mode için mum/ha/cizgi gerekli")?;
                opts.mode = ChartMode::parse(&v).ok_or_else(|| format!("geçersiz mod: {v}"))?;
            }
            "--sub" => {
                let v = next().ok_or("--sub için rsi/macd/cvd/stoch/oi gerekli")?;
                opts.sub_pane =
                    SubPane::parse(&v).ok_or_else(|| format!("geçersiz alt bölme: {v}"))?;
            }
            "--bb" => opts.bb = true,
            "--ema" => opts.ema = true,
            "--vwap" => opts.vwap = true,
            "--vpvr" => opts.vpvr = true,
            "--fib" => opts.fib = true,
            "--supertrend" => opts.supertrend = true,
            "--div" => opts.div = true,
            "--ichi" => opts.ichi = true,
            "--structure" => opts.structure = true,
            "--sessions" => opts.sessions = true,
            "--liq" => opts.liq = true,
            "--matrix" => opts.matrix = true,
            "--bt-overlay" => opts.bt_overlay = true,
            "--book-group" => opts.book_group = number(next(), "--book-group")?.min(4) as u8,
            "--drawings" => opts.drawings = true,
            "--log" => opts.log_scale = true,
            "--crosshair" => opts.crosshair = true,
            "--ruler" => opts.ruler = true,
            "--search" => opts.search = true,
            "--scanner" => opts.scanner = true,
            "--portfolio" => opts.portfolio = true,
            "--backtest" => opts.backtest = true,
            "--heatmap" => opts.heatmap = true,
            "--corr" => opts.corr = true,
            "--exchanges" => opts.exchanges = true,
            "--depth" => opts.depth = true,
            "--funding" => opts.funding = true,
            "--radar" => opts.radar = true,
            "--paper" => opts.paper = true,
            "--ind" => opts.ind = true,
            "--cmd" => opts.cmd = true,
            "--alert" => opts.alert = true,
            "--position" => opts.position = true,
            "--zoom" => opts.zoom = Some(number(next(), "--zoom")?),
            "--text" => opts.text = true,
            "--empty" => opts.empty = true,
            "--error" => opts.error = true,
            "--help" => opts.help = true,
            "--256" => opts.indexed = true,
            other => return Err(format!("bilinmeyen seçenek: {other}\n{USAGE}")),
        }
    }
    Ok(opts)
}

fn build_app(opts: &Opts) -> App {
    let mut app = match opts.live {
        Some(secs) => {
            let state = tui_btc::runtime::spawn();
            if let Some(s) = opts.symbol {
                state.lock().set_symbol(s);
            }
            if let Some(t) = opts.tf {
                state.lock().set_timeframe(t);
            }
            std::thread::sleep(Duration::from_secs(secs));
            let app = state.lock().clone();
            state.quit();
            app
        }
        None if opts.empty || opts.error => {
            let mut app = App::new();
            if opts.error {
                app.series_mut(app.symbol, app.timeframe).error =
                    Some("istek gönderilemedi: bağlantı zaman aşımı".to_string());
                app.last_error = Some(("istek gönderilemedi".to_string(), tui_btc::app::now_ms()));
            }
            return app;
        }
        None => tui_btc::sample::sample_app(),
    };
    if let Some(s) = opts.symbol {
        app.set_symbol(s);
    }
    if let Some(t) = opts.tf {
        app.set_timeframe(t);
    }
    app.view.theme = opts.theme;
    app.view.layout = opts.layout;
    app.view.chart_mode = opts.mode;
    app.view.sub_pane = opts.sub_pane;
    app.view.show_bb = opts.bb;
    app.view.show_ema = opts.ema;
    app.view.show_vwap = opts.vwap;
    app.view.show_vpvr = opts.vpvr;
    app.view.show_fib = opts.fib;
    app.view.show_supertrend = opts.supertrend;
    app.view.show_div = opts.div;
    app.view.show_ichimoku = opts.ichi;
    app.view.show_structure = opts.structure;
    app.view.show_sessions = opts.sessions;
    app.view.show_liq = opts.liq;
    app.view.backtest_overlay = opts.bt_overlay.then_some(StrategyId::Supertrend);
    app.view.book_group = opts.book_group;
    app.view.log_scale = opts.log_scale;

    if opts.alert {
        let pair = app.info().pair.clone();
        let p = app.ticker().price;
        app.add_alert(&pair, p * 1.003);
        app.modal = Modal::Alert {
            input: "rsi>70".to_string(),
            selected: 0,
        };
    } else if opts.position {
        let pair = app.info().pair.clone();
        let p = app.ticker().price;
        app.set_position(TradePos {
            symbol: pair,
            side: Side::Long,
            entry: p * 0.996,
            qty: 0.5,
            leverage: 10.0,
            tp: Some(p * 1.004),
            sl: Some(p * 0.992),
        });
    } else if opts.scanner {
        app.modal = Modal::Scanner {
            tab: ScannerTab::Gainers,
            cursor: 0,
        };
    } else if opts.portfolio {
        let p0 = app.tickers[0].price;
        let p1 = app.tickers[1].price;
        app.set_position(TradePos {
            symbol: "BTCUSDT".into(),
            side: Side::Long,
            entry: p0 * 0.98,
            qty: 0.5,
            leverage: 10.0,
            tp: None,
            sl: None,
        });
        app.set_position(TradePos {
            symbol: "DOGEUSDT".into(),
            side: Side::Short,
            entry: p1 * 1.02,
            qty: 50_000.0,
            leverage: 5.0,
            tp: None,
            sl: None,
        });
        app.modal = Modal::Portfolio { cursor: 0 };
    } else if opts.backtest || opts.matrix {
        app.modal = Modal::Backtest {
            strategy: StrategyId::Supertrend,
            matrix: opts.matrix,
        };
    } else if opts.heatmap {
        app.modal = Modal::Heatmap { cursor: 2 };
    } else if opts.corr {
        app.modal = Modal::Correlation;
    } else if opts.exchanges {
        app.modal = Modal::Exchanges;
    } else if opts.depth {
        app.modal = Modal::DepthChart;
    } else if opts.funding {
        app.modal = Modal::FundingHist;
    } else if opts.radar {
        app.modal = Modal::Radar { cursor: 3 };
    } else if opts.paper {
        app.modal = Modal::Paper {
            tab: 0,
            side: Side::Long,
            fields: [
                String::new(),
                "0.1".into(),
                "10".into(),
                "63000".into(),
                "60000".into(),
            ],
            active: 1,
            cursor: 0,
        };
    } else if opts.ind {
        let c = app.indicators;
        app.modal = Modal::IndSettings {
            fields: [
                c.ma[0].to_string(),
                c.ma[1].to_string(),
                c.ma[2].to_string(),
                c.ema[0].to_string(),
                c.ema[1].to_string(),
                c.ema[2].to_string(),
                c.bb_period.to_string(),
                format!("{:.1}", c.bb_mult),
                c.rsi_period.to_string(),
                c.supertrend_period.to_string(),
                format!("{:.1}", c.supertrend_mult),
            ],
            active: 0,
        };
    } else if opts.cmd {
        app.modal = Modal::Command {
            input: "theme tokyo".to_string(),
        };
    } else if opts.search {
        app.modal = Modal::Search {
            query: "SO".to_string(),
            cursor: 0,
        };
    } else if opts.help {
        app.modal = Modal::Help;
    }
    app
}

fn render(app: &App, theme: &Theme, size: (u16, u16)) -> (Buffer, tui_btc::ui::HitAreas) {
    let mut terminal = Terminal::new(TestBackend::new(size.0, size.1)).expect("test backend");
    let mut hits = ui::HitAreas::default();
    terminal
        .draw(|frame| hits = ui::draw(frame, app, theme))
        .expect("çizim");
    (terminal.backend().buffer().clone(), hits)
}

fn main() {
    let opts = match parse() {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    let theme = Theme::for_id(opts.theme, !opts.indexed);
    let mut app = build_app(&opts);

    if let Some(n) = opts.zoom {
        app.view.visible = n;
        app.view.zoomed = true;
    }

    {
        let (_, hits) = render(&app, &theme, opts.size);
        if let Some(g) = hits.geom {
            app.sync_auto_zoom(g.plot.width);
            if opts.crosshair {
                app.view.hover = Some((
                    g.plot.x + g.plot.width * 3 / 5,
                    g.plot.y + g.plot.height / 2,
                ));
            }
            if opts.drawings && app.cur().candles.len() > 20 {
                let c0 = app.cur().candles[g.start + g.n / 5];
                let c1 = app.cur().candles[g.start + g.n * 4 / 5];
                let pair = app.info().pair.clone();
                let mid = f64::midpoint(g.lo, g.hi);
                app.toggle_hline(&pair, mid, 0.0);
                app.add_trendline(TrendLine {
                    symbol: pair,
                    tf: app.timeframe,
                    t1: c0.open_time,
                    p1: c0.low,
                    t2: c1.open_time,
                    p2: c1.high,
                });
            }
            if opts.ruler && app.cur().candles.len() > 20 {
                let c0 = app.cur().candles[g.start + g.n / 4];
                let c1 = app.cur().candles[g.start + g.n * 3 / 4];
                app.view.ruler = Some(Ruler {
                    anchor_idx: g.start + g.n / 4,
                    anchor_price: c0.close,
                    current_idx: g.start + g.n * 3 / 4,
                    current_price: c1.close,
                    dragging: false,
                });
            }
        }
    }

    let (buffer, hits) = render(&app, &theme, opts.size);
    if opts.text {
        for y in 0..buffer.area.height {
            let row: String = (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<Vec<_>>()
                .join("");
            println!("{row}");
        }
    }
    if let Err(e) = std::fs::write(&opts.out, buffer_to_html(&buffer, &theme)) {
        eprintln!("yazılamadı {}: {e}", opts.out);
        std::process::exit(1);
    }
    eprintln!(
        "{} · {} · {} mum · tema: {} · {}x{} · grafik: {} · {}",
        app.info().pair,
        app.tf().label,
        app.total(),
        theme.id.name(),
        opts.size.0,
        opts.size.1,
        hits.geom.is_some(),
        opts.out
    );
}
