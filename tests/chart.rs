//! `chart` modülünün genel API'si üzerinden davranışını sınayan entegrasyon testleri.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::Widget;
use tui_btc::app::{
    Candle, ChartMode, HLine, IndicatorConfig, OiPoint, Position as TradePos, SubPane, TrendLine,
    View,
};
use tui_btc::chart::*;
use tui_btc::strategy::StrategyId;
use tui_btc::theme::Theme;

fn candles(n: usize, tf_ms: i64) -> Vec<Candle> {
    (0..n)
        .map(|i| {
            let base = 100.0 + (i as f64 * 0.37).sin() * 8.0 + i as f64 * 0.05;
            let vol = (i % 17) as f64 * 3.0 + 1.0;
            Candle {
                open_time: 1_700_000_000_000 + i as i64 * tf_ms,
                open: base,
                high: base + 1.5,
                low: base - 1.2,
                close: base + 0.4,
                volume: vol,
                buy_volume: vol * if i % 2 == 0 { 0.7 } else { 0.3 },
                ..Default::default()
            }
        })
        .collect()
}

#[test]
fn renders_vpvr_fib_drawings_and_cvd() {
    let th = Theme::truecolor();
    let mut data = candles(200, 60_000);
    // Son 6 mum güçlü bir yükselişle önceki swing tepesini kırar: görünür pencerede BOS/CHoCH
    let swing_hi = data[160..190]
        .iter()
        .map(|c| c.high)
        .fold(f64::MIN, f64::max);
    for (k, c) in data.iter_mut().enumerate().skip(194) {
        let p = swing_hi + 1.0 + (k - 194) as f64 * 0.6;
        c.open = p - 0.3;
        c.high = p + 0.5;
        c.low = p - 0.6;
        c.close = p;
    }
    let mut view = View {
        visible: 40,
        sub_pane: SubPane::Cvd,
        show_vpvr: true,
        ..View::default()
    };
    view.show_fib = true;
    let area = Rect::new(0, 0, 120, 40);
    let mut buf = Buffer::empty(area);
    let g = geom(area, data.len(), &view).unwrap();
    let (lo, hi) = price_range(&data, g.start, g.n);
    let g = ChartGeom { lo, hi, ..g };
    let hline = HLine {
        symbol: "BTCUSDT".into(),
        price: lo.midpoint(hi),
    };
    let tl = TrendLine {
        symbol: "BTCUSDT".into(),
        tf: 7,
        t1: data[g.start + 5].open_time,
        p1: data[g.start + 5].low,
        t2: data[g.start + 30].open_time,
        p2: data[g.start + 30].high,
    };
    // Paper çizgileri görünür fiyat aralığının içinde kalsın
    let (span, mid) = (hi - lo, lo.midpoint(hi));
    let paper = TradePos {
        symbol: "BTCUSDT".into(),
        side: tui_btc::app::Side::Long,
        entry: mid - span * 0.12,
        qty: 1.0,
        leverage: 10.0,
        tp: Some(mid + span * 0.2),
        sl: Some(lo + span * 0.06),
    };
    CandleChart {
        candles: &data,
        geom: g,
        hover: Some((60, 15)),
        theme: &th,
        decimals: 1,
        tf_ms: 60_000,
        mode: ChartMode::Candles,
        indicators: IndicatorConfig::default(),
        ma: true,
        ema: false,
        bb: false,
        vwap: false,
        vpvr: true,
        fib: true,
        supertrend: true,
        show_div: true,
        backtest: Some(StrategyId::EmaCross),
        ichimoku: true,
        structure: true,
        sessions: true,
        liq: true,
        sub_pane: SubPane::Cvd,
        paper_positions: std::slice::from_ref(&paper),
        oi_hist: &[],
        last: Some((data.last().unwrap().close, true)),
        hi24: None,
        lo24: None,
        alerts: &[],
        position: None,
        hlines: std::slice::from_ref(&hline),
        trendlines: std::slice::from_ref(&tl),
        pending_trend: None,
        ruler: None,
    }
    .render(area, &mut buf);
    let text: String = buf
        .content()
        .iter()
        .map(ratatui::buffer::Cell::symbol)
        .collect();
    let shown = lines_of(&buf, area);
    assert!(text.contains("POC"), "{shown}");
    assert!(text.contains("CVD"), "{shown}");
    assert!(text.contains("S/R"), "{shown}");
    assert!(text.contains("61.8%"), "{shown}");
    // v0.6.0 katmanları: yapı etiketleri, paper çizgileri, tahmini likidasyon bandı
    assert!(
        text.contains("BOS") || text.contains("CHoCH"),
        "piyasa yapısı etiketi"
    );
    assert!(
        text.contains("PGİR") && text.contains("PTP") && text.contains("PSL"),
        "{shown}"
    );
    assert!(text.contains("LİK"), "{shown}");
}

#[test]
fn sessions_and_oi_pane_render_intraday() {
    const DAY_MS: i64 = 86_400_000;
    let th = Theme::truecolor();
    // Her mum 15 dakika; UTC gece yarısından başlayan tam bir gün (96 mum) → üç oturumun
    // da açılışı ve yüksek/düşük seviyeleri görünür
    let day0 = 1_700_000_000_000i64.div_euclid(DAY_MS) * DAY_MS + DAY_MS;
    let data: Vec<Candle> = (0..96)
        .map(|i| {
            let base = 100.0 + (i as f64 * 0.31).sin() * 3.0;
            Candle {
                open_time: day0 + i as i64 * 900_000,
                open: base,
                high: base + 1.0,
                low: base - 1.0,
                close: base + 0.2,
                volume: 5.0,
                ..Default::default()
            }
        })
        .collect();
    let view = View {
        visible: 96,
        sub_pane: SubPane::Oi,
        ..View::default()
    };
    let area = Rect::new(0, 0, 180, 30);
    let mut buf = Buffer::empty(area);
    let g = geom(area, data.len(), &view).unwrap();
    let (lo, hi) = price_range(&data, g.start, g.n);
    let g = ChartGeom { lo, hi, ..g };
    let oi: Vec<OiPoint> = (0..48)
        .map(|k| OiPoint {
            ts: day0 + k as i64 * 600_000,
            oi: 10_000.0 + (k as f64 * 0.4).sin() * 500.0,
            oi_val: 0.0,
        })
        .collect();
    CandleChart {
        candles: &data,
        geom: g,
        hover: None,
        theme: &th,
        decimals: 1,
        tf_ms: 900_000,
        mode: ChartMode::Candles,
        indicators: IndicatorConfig::default(),
        ma: false,
        ema: false,
        bb: false,
        vwap: false,
        vpvr: false,
        fib: false,
        supertrend: false,
        show_div: false,
        backtest: None,
        ichimoku: false,
        structure: false,
        sessions: true,
        liq: false,
        sub_pane: SubPane::Oi,
        paper_positions: &[],
        oi_hist: &oi,
        last: Some((data.last().unwrap().close, true)),
        hi24: None,
        lo24: None,
        alerts: &[],
        position: None,
        hlines: &[],
        trendlines: &[],
        pending_trend: None,
        ruler: None,
    }
    .render(area, &mut buf);
    let text: String = buf
        .content()
        .iter()
        .map(ratatui::buffer::Cell::symbol)
        .collect();
    for expected in ["ASYA", "LDN", "NY", "AYH", "AYL", "LDH", "NYL", "OI"] {
        assert!(text.contains(expected), "oturum/OI eksik: {expected}");
    }
    assert!(text.contains("→"), "OI zaman aralığı etiketi");
}

/// Hata mesajında çizimi satır satır göstermek için
fn lines_of(buf: &Buffer, area: Rect) -> String {
    (0..area.height)
        .map(|y| {
            (0..area.width)
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn log_scale_is_monotonic_and_invertible() {
    let view = View {
        visible: 20,
        log_scale: true,
        ..View::default()
    };
    let area = Rect::new(0, 0, 60, 20);
    let g = geom(area, 100, &view).unwrap();
    let g = ChartGeom {
        lo: 10.0,
        hi: 1000.0,
        ..g
    };
    // En alt yarım satır, genel API'de alt sınırın konumudur
    let bottom = g.y2(g.lo);
    let mid = g.y2(100.0);
    assert!((mid - bottom / 2).abs() <= 1);
    for hr in 0..=bottom {
        assert!((g.y2(g.price_at(hr)) - hr).abs() <= 1);
    }
}
