//! Developer tool: exports one frame as HTML (for visual inspection).

use std::time::Duration;

use chartui::app::{
    AlertKind, AlertOptions, App, ChartMode, LayoutMode, Liquidation, Modal, Position as TradePos,
    PriceChart, Ruler, ScannerTab, Side, SubPane, TrendLine,
};
use chartui::export::buffer_to_html;
use chartui::strategy::StrategyId;
use chartui::theme::{Theme, ThemeId};
use chartui::ui;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;

struct Opts {
    size: (u16, u16),
    out: String,
    live: Option<u64>,
    symbol: Option<usize>,
    tf: Option<usize>,
    theme: ThemeId,
    layout: LayoutMode,
    mode: ChartMode,
    /// Chart and setting of a unit size (`--unit-size renko=250`)
    unit_size: Option<(PriceChart, String)>,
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
    /// A session of the settings: `--session FRA=09:00-17:30:utc`
    session: Option<chartui::sessions::SessionSetting>,
    liq: bool,
    depth: bool,
    funding: bool,
    radar: bool,
    matrix: bool,
    sweep: bool,
    bt_overlay: bool,
    book_group: u8,
    drawings: bool,
    log_scale: bool,
    percent: bool,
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
    pitch: Option<usize>,
    /// Number of candles merged into one column (the time zoom's merge step)
    agg: Option<usize>,
    /// UI language (`--lang en|tr`); English is the default
    lang: Option<chartui::i18n::Lang>,
    price_zoom: Option<i32>,
    price_pan: Option<f64>,
    range: bool,
    daterange: bool,
    /// A bar replay, this many candles before the newest one
    replay: Option<usize>,
    empty: bool,
    error: bool,
}

const USAGE: &str = "usage: snapshot <W>x<H> <out.html> [--live S] [--symbol N] [--tf N] \
[--theme NAME] [--split 1|2|4|mtf] [--mode candles|ha|line|renko|lb|kagi|pf|range|volume] [--unit-size renko=250] \
[--sub off|rsi|macd|cvd|stoch|oi] [--bb] [--ema] [--vwap] \
[--vpvr] [--fib] [--supertrend] [--div] [--ichi] [--structure] [--sessions] [--session NAME=HH:MM-HH:MM:zone] \
[--liq] [--bt-overlay] \
[--matrix] [--sweep] [--book-group N] [--pitch N] [--agg N] [--lang en|tr] [--price-zoom N] [--price-pan F] [--range] [--daterange] [--replay N] [--drawings] [--log] [--percent] [--crosshair] [--ruler] [--search] [--scanner] \
[--portfolio] [--backtest] [--heatmap] [--corr] [--exchanges] [--depth] [--funding] [--radar] \
[--paper] [--ind] [--cmd] [--alert] [--position] [--help] [--256] [--text]";

fn number(arg: Option<String>, flag: &str) -> Result<usize, String> {
    arg.and_then(|v| v.parse().ok())
        .ok_or_else(|| format!("{flag} requires a number"))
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
        unit_size: None,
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
        session: None,
        liq: false,
        depth: false,
        funding: false,
        radar: false,
        matrix: false,
        sweep: false,
        bt_overlay: false,
        book_group: 0,
        drawings: false,
        log_scale: false,
        percent: false,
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
        pitch: None,
        agg: None,
        lang: None,
        price_zoom: None,
        price_pan: None,
        range: false,
        daterange: false,
        replay: None,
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
                let v = next().ok_or("--theme requires a name")?;
                opts.theme = ThemeId::parse(&v).ok_or_else(|| format!("unknown theme: {v}"))?;
            }
            "--split" => {
                let v = next().ok_or("--split requires 1/2/4/mtf")?;
                opts.layout =
                    LayoutMode::parse(&v).ok_or_else(|| format!("invalid layout: {v}"))?;
            }
            "--mode" => {
                let v = next()
                    .ok_or("--mode requires candles/ha/line/renko/lb/kagi/pf/range/volume")?;
                opts.mode = ChartMode::parse(&v).ok_or_else(|| format!("invalid mode: {v}"))?;
            }
            "--unit-size" => {
                // `renko=250`, `kagi=2x`, `vbar=50000`; Line Break has no unit size
                let v = next().ok_or("--unit-size requires chart=size, for example renko=250")?;
                let (chart, arg) = v
                    .split_once('=')
                    .ok_or_else(|| format!("--unit-size requires chart=size: {v}"))?;
                let price = ChartMode::parse(chart)
                    .and_then(ChartMode::price_chart)
                    .filter(|price| *price != PriceChart::LineBreak)
                    .ok_or_else(|| format!("--unit-size names no chart with a size: {chart}"))?;
                opts.unit_size = Some((price, arg.to_string()));
            }
            "--sub" => {
                let v = next().ok_or("--sub requires rsi/macd/cvd/stoch/oi")?;
                opts.sub_pane =
                    SubPane::parse(&v).ok_or_else(|| format!("invalid sub-pane: {v}"))?;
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
            "--session" => {
                // `--session FRA=09:00-17:30:utc`: a session of the settings; its clock is
                // optional and the machine's when it is left out
                const NEEDS: &str = "--session needs NAME=HH:MM-HH:MM[:zone]";
                let v = next().ok_or(NEEDS)?;
                let (name, span) = v.split_once('=').ok_or(NEEDS)?;
                let (start, end) = span.split_once('-').ok_or(NEEDS)?;
                let digits = |c: char| c.is_ascii_digit();
                let (end, zone) = match end.rsplit_once(':') {
                    Some((clock, zone)) if !zone.is_empty() && !zone.starts_with(digits) => {
                        (clock, Some(zone))
                    }
                    _ => (end, None),
                };
                opts.session = Some(chartui::sessions::SessionSetting {
                    name: name.into(),
                    start: start.into(),
                    end: end.into(),
                    zone: zone.map_or(chartui::sessions::Zone::Local, |z| {
                        chartui::sessions::Zone::parse(z).unwrap_or(chartui::sessions::Zone::Local)
                    }),
                });
            }
            "--liq" => opts.liq = true,
            "--matrix" => opts.matrix = true,
            "--sweep" => opts.sweep = true,
            "--bt-overlay" => opts.bt_overlay = true,
            "--book-group" => opts.book_group = number(next(), "--book-group")?.min(4) as u8,
            "--drawings" => opts.drawings = true,
            "--log" => opts.log_scale = true,
            "--percent" => opts.percent = true,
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
            "--pitch" => opts.pitch = Some(number(next(), "--pitch")?),
            "--agg" => opts.agg = Some(number(next(), "--agg")?),
            "--lang" => {
                let v = next().ok_or("--lang needs a language (en or tr)")?;
                opts.lang = Some(
                    chartui::i18n::Lang::parse(&v)
                        .ok_or_else(|| format!("--lang: invalid language {v}"))?,
                );
            }
            "--price-zoom" => {
                let v = next().ok_or("--price-zoom needs a number")?;
                opts.price_zoom = Some(
                    v.parse()
                        .map_err(|_| format!("--price-zoom: invalid number {v}"))?,
                );
            }
            "--price-pan" => {
                let v = next().ok_or("--price-pan needs a number")?;
                opts.price_pan = Some(
                    v.parse()
                        .map_err(|_| format!("--price-pan: invalid number {v}"))?,
                );
            }
            "--range" => opts.range = true,
            "--daterange" => opts.daterange = true,
            "--replay" => opts.replay = Some(number(next(), "--replay")?),
            "--text" => opts.text = true,
            "--empty" => opts.empty = true,
            "--error" => opts.error = true,
            "--help" => opts.help = true,
            "--256" => opts.indexed = true,
            other => return Err(format!("unknown option: {other}\n{USAGE}")),
        }
    }
    Ok(opts)
}

fn build_app(opts: &Opts) -> App {
    let mut app = match opts.live {
        Some(secs) => {
            let state = chartui::runtime::spawn();
            {
                let mut app = state.lock();
                if let Some(s) = opts.symbol {
                    app.set_symbol(s);
                }
                if let Some(t) = opts.tf {
                    app.set_timeframe(t);
                }
                // The data of a window of the market is fetched while the window is open, so it is
                // opened before the wait
                if market_window(opts) {
                    open_window(&mut app, opts);
                }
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
                    Some("request could not be sent: timed out".to_string());
                app.last_error = Some((
                    "request could not be sent".to_string(),
                    chartui::app::now_ms(),
                ));
            }
            return app;
        }
        None => chartui::sample::sample_app(),
    };
    if let Some(s) = opts.symbol {
        app.set_symbol(s);
    }
    if let Some(t) = opts.tf {
        app.set_timeframe(t);
    }
    app.view.theme = opts.theme;
    app.view.layout = opts.layout;
    app.set_chart_mode(opts.mode);
    if let Some((chart, arg)) = &opts.unit_size
        && let Err(text) = app.set_unit_size(*chart, arg)
    {
        eprintln!("{text}");
    }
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
    // The session of the settings is drawn next to the built-in ones
    if let Some(session) = opts
        .session
        .as_ref()
        .and_then(chartui::sessions::SessionSetting::session)
    {
        app.sessions.push(session);
        app.view.show_sessions = true;
    }
    app.view.show_liq = opts.liq;
    if opts.liq {
        // A few forced liquidations in the newest candles: two of long positions under the
        // price, one of a short position over it
        let at = [
            (3, 120_000.0, true),
            (9, 20_000.0, false),
            (16, 250_000.0, true),
        ];
        let prints: Vec<(i64, f64, f64, bool)> = at
            .iter()
            .filter_map(|(back, amount, sell)| {
                let c = app.cur().candles.len().checked_sub(*back)?;
                let c = app.cur().candles.get(c)?;
                let price = if *sell { c.low - 6.0 } else { c.high + 6.0 };
                Some((c.open_time + 20_000, price, *amount, *sell))
            })
            .collect();
        let sym = app.symbol;
        let pair = app.info().pair.clone();
        for (ts, price, amount, sell) in prints {
            app.liquidations[sym].push_front(Liquidation {
                symbol: pair.clone(),
                price,
                qty: 1.0,
                quote_qty: amount,
                ts,
                sell,
            });
        }
    }
    app.view.backtest_overlay = opts.bt_overlay.then_some(StrategyId::Supertrend);
    app.view.book_group = opts.book_group;
    app.view.log_scale = opts.log_scale;
    app.view.percent_scale = opts.percent;

    // In a live frame a window of the market was opened before the wait
    if opts.live.is_none() || !market_window(opts) {
        open_window(&mut app, opts);
    }
    app
}

/// Whether the window of the options reads data that only a background thread fetches: it has to
/// be open while a live frame waits for its data.
fn market_window(opts: &Opts) -> bool {
    opts.scanner || opts.heatmap || opts.exchanges || opts.depth || opts.funding || opts.radar
}

/// Opens the window of the options over the chart.
fn open_window(app: &mut App, opts: &Opts) {
    if opts.alert {
        let pair = app.info().pair.clone();
        let p = app.ticker().price;
        app.add_alert(&pair, p * 1.003);
        // The newer kinds: a volume spike and a chart turn that repeat, an EMA cross
        for (kind, target, repeat) in [
            (AlertKind::VolSpike, 3.0, true),
            (AlertKind::EmaCross, 0.0, false),
            (AlertKind::Turn, 0.0, true),
        ] {
            app.add_alert_with(
                &pair,
                kind,
                target,
                AlertOptions {
                    repeat,
                    lifetime_ms: None,
                },
            );
        }
        app.modal = Modal::Alert {
            input: "rsi>70 2h".to_string(),
            selected: 1,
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
    } else if opts.backtest || opts.matrix || opts.sweep {
        app.modal = Modal::Backtest {
            strategy: StrategyId::Supertrend,
            matrix: opts.matrix,
            sweep: opts.sweep,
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
}

fn render(app: &App, theme: &Theme, size: (u16, u16)) -> (Buffer, chartui::ui::HitAreas) {
    let mut terminal = Terminal::new(TestBackend::new(size.0, size.1)).expect("test backend");
    let mut hits = ui::HitAreas::default();
    terminal
        .draw(|frame| hits = ui::draw(frame, app, theme))
        .expect("draw");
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
    // The language is selected before the messages formed while the sample data is built
    if let Some(lang) = opts.lang {
        chartui::i18n::set_lang(lang);
    }
    let theme = Theme::for_id(opts.theme, !opts.indexed);
    let mut app = build_app(&opts);

    if let Some(p) = opts.pitch {
        app.view.pitch = p.clamp(chartui::app::MIN_PITCH, chartui::app::MAX_PITCH);
    }
    if let Some(a) = opts.agg {
        // Merging works only on single-column candles
        app.view.agg = a.max(1);
        app.view.pitch = chartui::app::MIN_PITCH;
    }
    if opts.range {
        // History range view: 2024-03-10 → 2024-03-15 (the candles are sample data)
        let s = app.series_mut(app.symbol, app.timeframe);
        s.range = Some((1_710_072_000_000, 1_710_504_000_000));
        s.loaded = true;
    }
    if opts.daterange {
        app.modal = Modal::DateRange {
            fields: ["2024-03-10".into(), "2024-03-15 00:00".into()],
            tab: 0,
            error: None,
        };
    }

    // A bar replay plays; it is started once the window is known
    let replay = opts.replay;

    {
        let (_, hits) = render(&app, &theme, opts.size);
        if let Some(g) = hits.geom {
            app.sync_visible(g.plot.width);
            if let Some(steps) = opts.price_zoom {
                app.zoom_price(-steps, None, g.start, g.n);
            }
            if let Some(fraction) = opts.price_pan {
                app.pan_price(fraction, g.start, g.n);
            }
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
    if let Some(back) = replay {
        app.start_replay(Some(back));
        app.replay_play(chartui::app::now_ms());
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
        eprintln!("could not write {}: {e}", opts.out);
        std::process::exit(1);
    }
    eprintln!(
        "{} · {} · {} candles · theme: {} · {}x{} · chart: {} · {}",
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
