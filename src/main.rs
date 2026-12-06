//! Terminal application: CLI, persistent settings, event loop, export, and alert notifications.

// Same rule as the library: no panics in the event loop or setup code; errors go through `Result`.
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
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use crossterm::event::{self, Event, KeyEvent, KeyEventKind, MouseEvent, MouseEventKind};
use crossterm::execute;
use ratatui::DefaultTerminal;

use chartui::app::{AlertNotice, App, Severity, now_ms};
use chartui::chart::ChartGeom;
use chartui::cli::{self, arg_lang};
use chartui::config::Config;
use chartui::export;
use chartui::i18n;
use chartui::i18n::tr_in;
use chartui::input::{self, Effect};
use chartui::notify;
use chartui::paper::PaperAccount;
use chartui::persist;
use chartui::runtime::{self, State};
use chartui::t;
use chartui::theme::Theme;
use chartui::ui::{self, HitAreas};

const IDLE_POLL: Duration = Duration::from_millis(90);
const MIN_FRAME: Duration = Duration::from_millis(33);
const MOUSE_MOTION_ON: &[u8] = b"\x1b[?1003h";
const MOUSE_MOTION_OFF: &[u8] = b"\x1b[?1003l";

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opts = match cli::parse_args(args.iter().map(String::as_str)) {
        Ok(o) => o,
        Err(e) => {
            // The message is written in the language of the `--lang` CLI option; so is the title
            eprintln!(
                "{}",
                i18n::format(tr_in(arg_lang(&args), "Error: {}"), &[&e])
            );
            std::process::exit(2);
        }
    };
    // Help text and setup messages use the selected language; the config language cannot
    // override it
    if let Some(lang) = opts.lang {
        i18n::set_lang(lang);
    }
    if opts.show_help {
        print!("{}", cli::help_text(i18n::lang()));
        return Ok(());
    }
    if opts.show_version {
        println!("chartui {}", chartui::VERSION);
        return Ok(());
    }

    let (config_path, paper_path) = if opts.no_config || Config::disabled_by_env() {
        (None, None)
    } else {
        (Config::default_path(), PaperAccount::default_path())
    };

    let mut app = App::new();
    // If a corrupt file cannot be backed up, it is not overwritten: nothing is saved to it
    // this session
    let mut config_save = config_path.clone();
    let mut paper_save = paper_path.clone();
    let mut notes = Vec::new();
    if let Some(ref p) = config_path {
        let loaded = Config::load(p);
        loaded.value.apply_to(&mut app);
        if let Some(note) = loaded.warning {
            notes.push(note);
        }
        if !loaded.writable {
            config_save = None;
        }
        // Config language applied; the command-line option still takes precedence
        if let Some(lang) = opts.lang {
            i18n::set_lang(lang);
        }
    }
    if let Some(ref p) = paper_path {
        let loaded = PaperAccount::load(p);
        app.paper = loaded.value;
        if let Some(note) = loaded.warning {
            notes.push(note);
        }
        if !loaded.writable {
            paper_save = None;
        }
    }
    opts.apply_to(&mut app);
    app.config_dirty = false;
    app.paper_dirty = false;
    if !notes.is_empty() {
        app.toast(Severity::Error, notes.join(" · "));
    }

    let truecolor = Theme::detect_truecolor();
    let mut terminal = ratatui::try_init().context(
        t!("Could not start terminal: chartui must run directly in a terminal window (output must not be redirected)."),
    )?;
    chain_panic_hook();

    let state = runtime::spawn_with_app(app);
    set_mouse_capture(state.lock().view.mouse);
    let result = run(
        &mut terminal,
        &state,
        truecolor,
        config_save.as_ref(),
        paper_save.as_ref(),
    );

    {
        let mut guard = state.lock();
        if let Some(ref p) = config_save
            && guard.config_dirty
        {
            let _ = Config::from_app(&guard).save_to(p);
            guard.config_dirty = false;
        }
        if let Some(ref p) = paper_save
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
    if persist::env_flag("CHARTUI_NO_NOTIFY") {
        return;
    }
    let mut out = io::stdout();
    let _ = out.write_all(b"\x07");
    let _ = out.flush();

    #[cfg(target_os = "macos")]
    {
        let body = format!("{}/USDT {}", n.label, n.summary);
        let safe = body.replace('\\', "").replace('"', "'");
        let script = format!(
            "display notification \"{safe}\" with title \"{}\"",
            t!("chartui Alert")
        );
        let _ = std::thread::Builder::new()
            .name("chartui-notify".to_string())
            .spawn(move || {
                let _ = std::process::Command::new("osascript")
                    .arg("-e")
                    .arg(script)
                    .status();
            });
    }

    // Also send it to the phone: Discord/Slack webhook or Telegram (if configured)
    let body = t!("chartui Alert · {} {}", n.label, n.summary);
    notify::send_remote(notify::remote_targets(&body, |k| persist::var(k).ok()));
}

/// What a screen export writes.
#[derive(Clone, Copy)]
enum Export {
    /// The candles as CSV
    Csv,
    /// The screen as HTML
    Html,
    /// The screen as a PNG image
    Png,
}

fn handle_export(state: &State, kind: Export, truecolor: bool, term_size: (u16, u16)) {
    let snapshot = state.lock().clone();
    let res = match kind {
        Export::Csv => export::export_csv(&snapshot),
        Export::Html => {
            let th = Theme::for_id(snapshot.view.theme, truecolor);
            export::export_html(&snapshot, &th, term_size)
        }
        Export::Png => {
            let th = Theme::for_id(snapshot.view.theme, truecolor);
            export::export_png(&snapshot, &th, term_size)
        }
    };
    match res {
        Ok(p) => state
            .lock()
            .toast(Severity::Info, t!("Saved: {}", p.display())),
        Err(e) => state
            .lock()
            .toast(Severity::Error, t!("Export failed: {}", e)),
    }
}

/// Writes the paper trading journal to CSV. Only the journal is copied, not the whole app state.
fn handle_paper_export(state: &State) {
    let journal = state.lock().paper.journal.clone();
    match export::export_paper_journal_csv(&journal) {
        Ok(p) => state
            .lock()
            .toast(Severity::Info, t!("Saved: {}", p.display())),
        Err(e) => state
            .lock()
            .toast(Severity::Error, t!("Export failed: {}", e)),
    }
}

/// Applies the key event and returns the resulting effect. The lock is released when this function
/// returns: handling the effect (handlers such as `handle_export` re-lock) is never done while
/// holding the lock.
///
/// The old spelling `match on_key(&mut state.lock(), …) { Effect::ExportCsv => … }` kept the
/// temporary lock alive across arms and left the UI permanently locked on `Ctrl+S`.
fn apply_key(state: &State, key: KeyEvent, plot_w: u16, geom: Option<ChartGeom>) -> Effect {
    let mut app = state.lock();
    input::on_key_with_geom(&mut app, key, plot_w, geom)
}

/// Applies the mouse event; for the same reason as [`apply_key`], the lock is released when the
/// function returns.
fn apply_mouse(state: &State, m: MouseEvent, hits: &HitAreas) -> Effect {
    let mut app = state.lock();
    input::on_mouse(&mut app, &m, hits)
}

/// Applies the key event and handles its effect; returns `true` if exit was requested.
fn process_key(
    state: &Arc<State>,
    key: KeyEvent,
    plot_w: u16,
    geom: Option<ChartGeom>,
    truecolor: bool,
    term_size: &mut (u16, u16),
) -> bool {
    // Effects are handled without the lock held (see `apply_key`)
    match apply_key(state, key, plot_w, geom) {
        Effect::None => false,
        Effect::Quit => true,
        Effect::Mouse(on) => {
            set_mouse_capture(on);
            false
        }
        Effect::ExportCsv => {
            handle_export(state, Export::Csv, truecolor, *term_size);
            false
        }
        Effect::ExportHtml => {
            handle_export(state, Export::Html, truecolor, *term_size);
            false
        }
        Effect::ExportPng => {
            handle_export(state, Export::Png, truecolor, *term_size);
            false
        }
        Effect::ExportPaperCsv => {
            handle_paper_export(state);
            false
        }
    }
}

/// Is this a mouse motion event (including drag)?
const fn is_motion(kind: MouseEventKind) -> bool {
    matches!(kind, MouseEventKind::Moved | MouseEventKind::Drag(_))
}

/// Thins out the batch of events to be processed in a frame: of consecutive mouse motions only the
/// last one remains. Motion handling depends on the absolute position (the last position wins);
/// applying every intermediate position and drawing dozens of times per frame needlessly wears
/// out the terminal.
fn coalesce_motion(events: &mut Vec<Event>) {
    let mut write = 0;
    for read in 0..events.len() {
        let motion = matches!(&events[read], Event::Mouse(m) if is_motion(m.kind));
        // This is an intermediate position if the next event is also a motion
        let superseded = events
            .get(read + 1)
            .is_some_and(|next| matches!(next, Event::Mouse(m) if is_motion(m.kind)));
        if !motion || !superseded {
            events.swap(write, read);
            write += 1;
        }
    }
    events.truncate(write);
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
    // Draw the first frame without waiting
    let mut last_draw = Instant::now()
        .checked_sub(IDLE_POLL)
        .unwrap_or_else(Instant::now);
    let mut events_seen = false;
    loop {
        // Wait time: if events were processed, until the frame interval elapses (at most ~30 fps);
        // if idle, IDLE_POLL for live data. If an event arrives while waiting, wake up immediately.
        //
        // Previously `while event::poll(IDLE_POLL)` drained the queue here. Mouse motion produces
        // events more often than every 90 ms, so the loop never got around to drawing a frame and
        // the screen froze until the mouse stopped (0 frames during 3 s of continuous motion).
        let target = if events_seen { MIN_FRAME } else { IDLE_POLL };
        let mut pending = event::poll(target.saturating_sub(last_draw.elapsed()))?;

        // Collect pending events without waiting and process them once per frame
        let mut batch = Vec::new();
        while pending {
            batch.push(event::read()?);
            pending = event::poll(Duration::ZERO)?;
        }
        events_seen |= !batch.is_empty();
        coalesce_motion(&mut batch);

        let plot_w = hits.geom.map_or(0, |g| g.plot.width);
        for ev in batch {
            match ev {
                Event::Key(key) if key.kind == KeyEventKind::Press => {
                    if process_key(state, key, plot_w, hits.geom, truecolor, &mut last_size) {
                        return Ok(());
                    }
                }
                Event::Mouse(m) if apply_mouse(state, m, &hits) == Effect::Quit => return Ok(()),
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

        // If the frame is not due yet, go back to waiting for events; incoming events are handled
        // together in the next frame
        if last_draw.elapsed() < MIN_FRAME {
            continue;
        }
        if plot_w > 0 {
            state.lock().sync_visible(plot_w);
        }
        // A playing replay moves on when its next candle is due; the idle wait is shorter than
        // the quickest speed, so the loop wakes up in time
        state.lock().replay_tick(now_ms());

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
        last_draw = Instant::now();
        events_seen = false;
    }
}

// Private functions of the binary crate (`apply_key`, `coalesce_motion`, `dispatch_alert`):
// integration tests under `tests/` cannot access the binary, so the tests live here.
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
        // Ctrl+S → CSV export; the lock must be released when the effect is returned
        assert_eq!(apply_key(&state, ctrl('s'), 0, None), Effect::ExportCsv);
        assert!(
            state.app.try_lock().is_ok(),
            "the lock must not be held while the effect is returned"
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
            "the lock must not be held while the mouse effect is returned"
        );
    }

    #[test]
    fn export_handler_can_relock_after_a_key_effect() {
        // Same as the real flow: while the effect is handled, the handler re-locks on the same
        // thread. If the lock were still held, the call would never return; hence the wait with a
        // timeout.
        let state = Arc::new(State::detached(App::new()));
        assert_eq!(apply_key(&state, ctrl('s'), 0, None), Effect::ExportCsv);

        let (tx, rx) = mpsc::channel();
        let worker = Arc::clone(&state);
        std::thread::spawn(move || {
            // No candle data: no file is written, only an error toast is raised
            handle_export(&worker, Export::Csv, false, (80, 24));
            tx.send(()).expect("the channel must stay open");
        });
        rx.recv_timeout(Duration::from_secs(5))
            .expect("the export handler got stuck on the lock (deadlock)");

        let app = state.lock();
        let toast = app.active_toast().expect("an error toast must be shown");
        assert_eq!(toast.severity, Severity::Error);
        assert_eq!(toast.msg, "Export failed: no candle data to export");
    }

    fn motion(x: u16, kind: MouseEventKind) -> Event {
        Event::Mouse(MouseEvent {
            kind,
            column: x,
            row: 10,
            modifiers: KeyModifiers::NONE,
        })
    }

    fn key(c: char) -> Event {
        Event::Key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE))
    }

    #[test]
    fn consecutive_motion_events_keep_only_the_last_one() {
        let mut batch = vec![
            motion(1, MouseEventKind::Moved),
            motion(2, MouseEventKind::Moved),
            motion(3, MouseEventKind::Moved),
            motion(3, MouseEventKind::Down(MouseButton::Left)),
            motion(4, MouseEventKind::Drag(MouseButton::Left)),
            motion(5, MouseEventKind::Drag(MouseButton::Left)),
        ];
        coalesce_motion(&mut batch);
        let columns: Vec<(MouseEventKind, u16)> = batch
            .iter()
            .map(|e| match e {
                Event::Mouse(m) => (m.kind, m.column),
                other => panic!("a mouse event was expected: {other:?}"),
            })
            .collect();
        assert_eq!(
            columns,
            vec![
                (MouseEventKind::Moved, 3),
                (MouseEventKind::Down(MouseButton::Left), 3),
                (MouseEventKind::Drag(MouseButton::Left), 5),
            ]
        );
    }

    #[test]
    fn coalescing_preserves_keys_scrolls_and_order() {
        let mut batch = vec![
            key('a'),
            motion(1, MouseEventKind::Moved),
            motion(2, MouseEventKind::Moved),
            motion(2, MouseEventKind::ScrollUp),
            motion(2, MouseEventKind::ScrollUp),
            motion(3, MouseEventKind::Moved),
            key('b'),
        ];
        coalesce_motion(&mut batch);
        let kinds: Vec<String> = batch
            .iter()
            .map(|e| match e {
                Event::Key(k) => format!("key {:?}", k.code),
                Event::Mouse(m) => format!("{:?} @{}", m.kind, m.column),
                other => format!("{other:?}"),
            })
            .collect();
        assert_eq!(
            kinds,
            vec![
                "key Char('a')",
                "Moved @2",
                "ScrollUp @2",
                "ScrollUp @2",
                "Moved @3",
                "key Char('b')",
            ]
        );
    }

    #[test]
    fn a_lone_motion_event_is_never_dropped() {
        let mut batch = vec![motion(7, MouseEventKind::Moved)];
        coalesce_motion(&mut batch);
        assert_eq!(batch.len(), 1);
    }
}
