//! Terminal uygulaması: CLI, kalıcı ayarlar, olay döngüsü, dışa aktarma ve alarm bildirimleri.

// Kitaplıkla aynı kural: olay döngüsü ve kurulum kodunda panik yok, hatalar `Result` ile.
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::todo,
        clippy::unimplemented,
        clippy::unreachable
    )
)]

use std::io::{self, Write};
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use crossterm::event::{self, Event, KeyEvent, KeyEventKind, MouseEvent};
use crossterm::execute;
use ratatui::DefaultTerminal;

use tui_btc::app::{AlertNotice, App, Severity};
use tui_btc::chart::ChartGeom;
use tui_btc::cli::{self, HELP_TEXT};
use tui_btc::config::Config;
use tui_btc::export;
use tui_btc::input::{self, Effect};
use tui_btc::notify;
use tui_btc::paper::PaperAccount;
use tui_btc::runtime::{self, State};
use tui_btc::theme::Theme;
use tui_btc::ui::{self, HitAreas};

const IDLE_POLL: Duration = Duration::from_millis(90);
const MIN_FRAME: Duration = Duration::from_millis(33);
const MOUSE_MOTION_ON: &[u8] = b"\x1b[?1003h";
const MOUSE_MOTION_OFF: &[u8] = b"\x1b[?1003l";

fn main() -> Result<()> {
    let opts = match cli::parse_args(std::env::args().skip(1)) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("Hata: {e}");
            std::process::exit(2);
        }
    };
    if opts.show_help {
        print!("{HELP_TEXT}");
        return Ok(());
    }
    if opts.show_version {
        println!("tui-btc {}", tui_btc::VERSION);
        return Ok(());
    }

    let (config_path, paper_path) = if opts.no_config || Config::disabled_by_env() {
        (None, None)
    } else {
        (Config::default_path(), PaperAccount::default_path())
    };

    let mut app = App::new();
    if let Some(ref p) = config_path
        && let Some(cfg) = Config::load_from(p)
    {
        cfg.apply_to(&mut app);
    }
    if let Some(ref p) = paper_path
        && let Some(acc) = PaperAccount::load_from(p)
    {
        app.paper = acc;
    }
    opts.apply_to(&mut app);
    app.config_dirty = false;
    app.paper_dirty = false;

    let truecolor = Theme::detect_truecolor();
    let mut terminal = ratatui::try_init().context(
        "Terminal başlatılamadı: tui-btc doğrudan bir terminal penceresinde çalıştırılmalı (çıktı yönlendirilmemeli).",
    )?;
    chain_panic_hook();

    let state = runtime::spawn_with_app(app);
    set_mouse_capture(state.lock().view.mouse);
    let result = run(
        &mut terminal,
        &state,
        truecolor,
        config_path.as_ref(),
        paper_path.as_ref(),
    );

    {
        let mut guard = state.lock();
        if let Some(ref p) = config_path
            && guard.config_dirty
        {
            let _ = Config::from_app(&guard).save_to(p);
            guard.config_dirty = false;
        }
        if let Some(ref p) = paper_path
            && guard.paper_dirty
        {
            let _ = guard.paper.save_to(p);
            guard.paper_dirty = false;
        }
    }
    state.quit();
    set_mouse_capture(false);
    ratatui::restore();
    result
}

fn chain_panic_hook() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        set_mouse_capture(false);
        prev(info);
    }));
}

fn set_mouse_capture(on: bool) {
    let mut out = io::stdout();
    let _ = if on {
        execute!(out, event::EnableMouseCapture).and_then(|()| out.write_all(MOUSE_MOTION_ON))
    } else {
        out.write_all(MOUSE_MOTION_OFF)
            .and_then(|()| execute!(out, event::DisableMouseCapture))
    };
    let _ = out.flush();
}

fn dispatch_alert(n: &AlertNotice) {
    if matches!(
        std::env::var("TUI_BTC_NO_NOTIFY").ok().as_deref(),
        Some("1" | "true")
    ) {
        return;
    }
    let mut out = io::stdout();
    let _ = out.write_all(b"\x07");
    let _ = out.flush();

    #[cfg(target_os = "macos")]
    {
        let body = format!("{}/USDT {}", n.label, n.summary);
        let safe = body.replace('\\', "").replace('"', "'");
        let script = format!("display notification \"{safe}\" with title \"tui-btc Alarm\"");
        let _ = std::thread::Builder::new()
            .name("tui-btc-notify".to_string())
            .spawn(move || {
                let _ = Command::new("osascript").arg("-e").arg(script).status();
            });
    }

    // Telefono da düşsün: Discord/Slack webhook ya da Telegram (tanımlıysa)
    let body = format!("tui-btc Alarm · {} {}", n.label, n.summary);
    notify::send_remote(notify::remote_targets(&body, |k| std::env::var(k).ok()));
}

fn handle_export(state: &State, html: bool, truecolor: bool, term_size: (u16, u16)) {
    let snapshot = state.lock().clone();
    let res = if html {
        let th = Theme::for_id(snapshot.view.theme, truecolor);
        export::export_html(&snapshot, &th, term_size)
    } else {
        export::export_csv(&snapshot)
    };
    match res {
        Ok(p) => state
            .lock()
            .toast(Severity::Info, format!("Kaydedildi: {}", p.display())),
        Err(e) => state
            .lock()
            .toast(Severity::Error, format!("Dışa aktarılamadı: {e}")),
    }
}

/// Paper işlem günlüğünü CSV olarak yazar. Yalnızca günlük kopyalanır; tüm uygulama durumu değil.
fn handle_paper_export(state: &State) {
    let journal = state.lock().paper.journal.clone();
    match export::export_paper_journal_csv(&journal) {
        Ok(p) => state
            .lock()
            .toast(Severity::Info, format!("Kaydedildi: {}", p.display())),
        Err(e) => state
            .lock()
            .toast(Severity::Error, format!("Dışa aktarılamadı: {e}")),
    }
}

/// Tuş olayını uygular ve oluşan etkiyi döndürür. Kilit bu işlevden çıkarken bırakılır: etkinin
/// işlenmesi (`handle_export` gibi işleyiciler yeniden kilit alır) asla kilit tutulurken yapılmaz.
///
/// Eskiden `match on_key(&mut state.lock(), …) { Effect::ExportCsv => … }` yazımı geçici kilidi
/// kollar boyunca canlı tutuyor ve `Ctrl+S` arayüzü kalıcı olarak kilitliyordu.
fn apply_key(state: &State, key: KeyEvent, plot_w: u16, geom: Option<ChartGeom>) -> Effect {
    let mut app = state.lock();
    input::on_key_with_geom(&mut app, key, plot_w, geom)
}

/// Fare olayını uygular; [`apply_key`] ile aynı nedenle kilit işlevden çıkarken bırakılır.
fn apply_mouse(state: &State, m: MouseEvent, hits: &HitAreas) -> Effect {
    let mut app = state.lock();
    input::on_mouse(&mut app, &m, hits)
}

fn run(
    terminal: &mut DefaultTerminal,
    state: &Arc<State>,
    truecolor: bool,
    config_path: Option<&PathBuf>,
    paper_path: Option<&PathBuf>,
) -> Result<()> {
    let mut hits = HitAreas::default();
    let mut last_size = (160u16, 44u16);
    loop {
        let frame_start = Instant::now();
        let plot_w = hits.geom.map_or(0, |g| g.plot.width);
        if plot_w > 0 {
            state.lock().sync_auto_zoom(plot_w);
        }

        while event::poll(IDLE_POLL)? {
            match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => {
                    // Etkiler kilitsiz işlenir (bkz. `apply_key`)
                    let effect = apply_key(state, key, plot_w, hits.geom);
                    match effect {
                        Effect::None => {}
                        Effect::Quit => return Ok(()),
                        Effect::Mouse(on) => set_mouse_capture(on),
                        Effect::ExportCsv => handle_export(state, false, truecolor, last_size),
                        Effect::ExportHtml => handle_export(state, true, truecolor, last_size),
                        Effect::ExportPaperCsv => handle_paper_export(state),
                    }
                }
                Event::Mouse(m) if apply_mouse(state, m, &hits) == Effect::Quit => {
                    return Ok(());
                }
                _ => {}
            }
        }
        if state.is_quit() {
            return Ok(());
        }

        let (notices, save_cfg, save_paper) = {
            let mut app = state.lock();
            let notices: Vec<AlertNotice> = std::mem::take(&mut app.pending_alerts);
            let save_cfg = if app.config_dirty && config_path.is_some() {
                app.config_dirty = false;
                Some(Config::from_app(&app))
            } else {
                None
            };
            let save_paper = if app.paper_dirty && paper_path.is_some() {
                app.paper_dirty = false;
                Some(app.paper.clone())
            } else {
                None
            };
            (notices, save_cfg, save_paper)
        };
        for n in notices {
            dispatch_alert(&n);
        }
        if let (Some(cfg), Some(path)) = (save_cfg, config_path) {
            let _ = cfg.save_to(path);
        }
        if let (Some(acc), Some(path)) = (save_paper, paper_path) {
            let _ = acc.save_to(path);
        }

        let mut next = HitAreas::default();
        {
            let app = state.lock();
            let theme = Theme::for_id(app.view.theme, truecolor);
            terminal.draw(|frame| {
                last_size = (frame.area().width, frame.area().height);
                next = ui::draw(frame, &app, &theme);
            })?;
        }
        hits = next;

        if let Some(rest) = MIN_FRAME.checked_sub(frame_start.elapsed()) {
            std::thread::sleep(rest);
        }
    }
}

// İkili crate'in özel işlevleri (`apply_key`, `dispatch_alert`): `tests/` altındaki entegrasyon
// testleri ikiliye erişemez, bu yüzden kilit kapsamı testleri burada kalır.
#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};
    use std::sync::mpsc;
    use std::time::Duration;

    fn ctrl(c: char) -> KeyEvent {
        KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)
    }

    #[test]
    fn input_effects_are_returned_with_the_lock_released() {
        let state = State::detached(App::new());
        // Ctrl+S → CSV dışa aktarma; etki döndüğünde kilit serbest bırakılmış olmalı
        assert_eq!(apply_key(&state, ctrl('s'), 0, None), Effect::ExportCsv);
        assert!(
            state.app.try_lock().is_ok(),
            "etki dönerken kilit tutulmamalı"
        );

        let click = MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 1,
            row: 1,
            modifiers: KeyModifiers::NONE,
        };
        assert_eq!(
            apply_mouse(&state, click, &HitAreas::default()),
            Effect::None
        );
        assert!(
            state.app.try_lock().is_ok(),
            "fare etkisi dönerken kilit tutulmamalı"
        );
    }

    #[test]
    fn export_handler_can_relock_after_a_key_effect() {
        // Gerçek akışın aynısı: etki işlenirken işleyici aynı iş parçacığında yeniden kilit alır.
        // Kilit hâlâ tutuluyor olsaydı çağrı hiç dönmezdi; bu yüzden zaman aşımıyla beklenir.
        let state = Arc::new(State::detached(App::new()));
        assert_eq!(apply_key(&state, ctrl('s'), 0, None), Effect::ExportCsv);

        let (tx, rx) = mpsc::channel();
        let worker = Arc::clone(&state);
        std::thread::spawn(move || {
            // Mum verisi yok: dosya yazılmaz, yalnızca hata bildirimi konur
            handle_export(&worker, false, false, (80, 24));
            tx.send(()).expect("kanal açık kalmalı");
        });
        rx.recv_timeout(Duration::from_secs(5))
            .expect("dışa aktarma işleyicisi kilide takıldı (kilitlenme)");

        let app = state.lock();
        let toast = app.active_toast().expect("hata bildirimi konmalı");
        assert_eq!(toast.severity, Severity::Error);
        assert_eq!(
            toast.msg,
            "Dışa aktarılamadı: dışa aktarılacak mum verisi yok"
        );
    }
}
