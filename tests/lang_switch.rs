//! Language switching: the `:lang` command and the `--lang` command-line option change the
//! interface language, save it to the config and report in the new language. The language is one
//! process-wide setting, so these tests live in their own file (own process), and the tests of
//! this file enter one at a time.

use std::sync::Mutex;

use tui_btc::app::{App, Severity};
use tui_btc::cli;
use tui_btc::config::Config;
use tui_btc::i18n::{Lang, lang, set_lang, tr, tr_in};
use tui_btc::input::Effect;
use tui_btc::input::execute_command;
use tui_btc::theme::ThemeId;

/// The tests of this file change the global language, so only one runs at a time.
static SWITCH: Mutex<()> = Mutex::new(());

fn toast(app: &App) -> String {
    app.active_toast().expect("toast").msg.clone()
}

#[test]
fn lang_command_switches_the_language_and_answers_in_the_new_one() {
    let _guard = SWITCH.lock();
    set_lang(Lang::En);
    let mut app = App::new();
    assert_eq!(lang(), Lang::En);

    assert_eq!(execute_command(&mut app, "lang tr"), Effect::None);
    assert_eq!(lang(), Lang::Tr);
    assert!(
        app.config_dirty,
        "the language choice is saved to the config"
    );
    assert!(toast(&app).ends_with(Lang::Tr.name()), "{}", toast(&app));
    // Screen texts come from the new language
    assert_ne!(tr("ORDER BOOK"), "ORDER BOOK");
    assert_eq!(ThemeId::Binance.name(), tr_in(Lang::Tr, "Binance Dark"));
    assert_eq!(Config::from_app(&app).lang, Lang::Tr);

    assert_eq!(execute_command(&mut app, "lang en"), Effect::None);
    assert_eq!(lang(), Lang::En);
    assert_eq!(toast(&app), format!("Language: {}", Lang::En.name()));
    assert_eq!(tr("ORDER BOOK"), "ORDER BOOK");
    assert_eq!(Config::from_app(&app).lang, Lang::En);
}

#[test]
fn lang_command_accepts_language_names_and_rejects_unknown_ones() {
    let _guard = SWITCH.lock();
    set_lang(Lang::En);
    let mut app = App::new();

    assert_eq!(execute_command(&mut app, "language turkish"), Effect::None);
    assert_eq!(lang(), Lang::Tr);
    assert_eq!(execute_command(&mut app, "lang EN"), Effect::None);
    assert_eq!(lang(), Lang::En);
    // English command names only: the former Turkish spellings are unknown commands
    assert_eq!(execute_command(&mut app, "dil tr"), Effect::None);
    assert_eq!(lang(), Lang::En);
    assert_eq!(toast(&app), "Unknown command: :dil");
    assert_eq!(
        execute_command(&mut app, "lang turkce"),
        Effect::None,
        "Turkish spellings of the language are rejected"
    );
    assert_eq!(lang(), Lang::En);

    // An unknown language: error toast, the language stays
    app.config_dirty = false;
    for arg in ["fr", "", "turkce"] {
        assert_eq!(
            execute_command(&mut app, &format!("lang {arg}")),
            Effect::None
        );
        assert_eq!(lang(), Lang::En);
        assert!(!app.config_dirty);
        let t = app.active_toast().expect("toast");
        assert_eq!(t.severity, Severity::Error);
        assert_eq!(t.msg, "Usage: :lang en | :lang tr");
    }
    set_lang(Lang::Tr);
    let mut app = App::new();
    assert_eq!(execute_command(&mut app, "lang fr"), Effect::None);
    assert_eq!(
        toast(&app),
        tr_in(Lang::Tr, "Usage: :lang en | :lang tr"),
        "the usage message follows the interface language"
    );
    assert_eq!(execute_command(&mut app, "dil tr"), Effect::None);
    assert_eq!(lang(), Lang::Tr);
    set_lang(Lang::En);
}

#[test]
fn command_line_language_wins_until_the_config_is_applied() {
    let _guard = SWITCH.lock();
    set_lang(Lang::En);
    let mut app = App::new();

    // `--lang tr` on the command line: the language changes when the options are applied
    let opts = cli::parse_args(["--lang", "tr"]).expect("valid options");
    opts.apply_to(&mut app);
    assert_eq!(lang(), Lang::Tr);

    // Even with `lang = "en"` in the config file the command line has the last word: `apply_to`
    // applies the config, then the command-line options are applied again
    let mut saved = Config::from_app(&App::new());
    saved.lang = Lang::En;
    saved.apply_to(&mut app);
    assert_eq!(lang(), Lang::En);
    opts.apply_to(&mut app);
    assert_eq!(lang(), Lang::Tr);

    // Without a language on the command line the config's language applies
    let plain = cli::parse_args([] as [String; 0]).expect("valid options");
    saved.lang = Lang::Tr;
    saved.apply_to(&mut app);
    plain.apply_to(&mut app);
    assert_eq!(lang(), Lang::Tr);
}

#[test]
fn a_stored_language_config_is_restored_on_startup() {
    let _guard = SWITCH.lock();
    set_lang(Lang::En);
    let text = "lang = \"tr\"\ntheme = \"tokyonight\"\n";
    let cfg = Config::parse(text).expect("parse");
    let mut app = App::new();
    cfg.apply_to(&mut app);
    assert_eq!(lang(), Lang::Tr);
    assert_eq!(app.view.theme, ThemeId::TokyoNight);

    // Files written before `lang` existed: the default is English
    Config::parse("theme = \"tokyonight\"\n")
        .expect("parse")
        .apply_to(&mut app);
    assert_eq!(lang(), Lang::En);
}
