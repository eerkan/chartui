//! Integration tests for the `cli` module through its public API.

use tui_btc::app::{App, ChartMode, LayoutMode, SubPane};
use tui_btc::cli::*;
use tui_btc::i18n::Lang;

#[test]
fn percent_flag_enables_the_percent_axis_without_log() {
    let opts = parse_args(["--percent"]).unwrap();
    assert_eq!(opts.percent_scale, Some(true));

    let mut app = App::new();
    opts.apply_to(&mut app);
    assert!(app.view.percent_scale);
    assert!(
        !app.view.log_scale,
        "the percent axis does not turn on the log scale"
    );
    assert!(help_text(Lang::En).contains("--percent"));
}

#[test]
fn turkish_option_and_value_spellings_are_rejected() {
    // Command names and values are English only
    assert!(
        parse_args(["--yuzde"])
            .unwrap_err()
            .starts_with("unknown option: --yuzde"),
    );
    assert!(parse_args(["--mode", "mum"]).is_err());
    assert!(parse_args(["--mode", "cizgi"]).is_err());
    assert!(parse_args(["--sub", "kapali"]).is_err());
    assert!(parse_args(["--theme", "acik"]).is_err());
    assert!(parse_args(["--lang", "turkce"]).is_err());
    assert_eq!(ChartMode::parse("mum"), None);
    assert_eq!(SubPane::parse("kapali"), None);
    assert_eq!(tui_btc::theme::ThemeId::parse("koyu"), None);
}

#[test]
fn parses_v4_flags() {
    let opts = parse_args(["SOL", "--tf", "1d", "--split", "mtf", "--sub", "cvd"]).unwrap();
    assert_eq!(opts.timeframe, Some(1));
    assert_eq!(opts.layout, Some(LayoutMode::Mtf4));
    assert_eq!(opts.sub_pane, Some(SubPane::Cvd));
    let opts = parse_args(["--mode", "candles", "--sub", "off"]).unwrap();
    assert_eq!(opts.chart_mode, Some(ChartMode::Candles));
    assert_eq!(opts.sub_pane, Some(SubPane::None));
}

#[test]
fn equals_form_and_short_tf_flag_match_the_long_form() {
    let spaced = parse_args([
        "SOL", "-t", "1d", "--theme", "tokyo", "--split", "mtf", "--mode", "ha", "--sub", "cvd",
    ])
    .unwrap();
    let inline = parse_args([
        "SOL",
        "--tf=1d",
        "--theme=tokyo",
        "--split=mtf",
        "--mode=ha",
        "--sub=cvd",
    ])
    .unwrap();
    assert_eq!(spaced, inline);
    assert_eq!(spaced.timeframe, Some(1));
}

#[test]
fn cli_errors_name_the_option_and_the_bad_value() {
    assert_eq!(
        parse_args(["--tf"]),
        Err("--tf requires timeframe (1w..1s)".into())
    );
    assert_eq!(
        parse_args(["-t"]),
        Err("-t requires timeframe (1w..1s)".into())
    );
    assert!(
        parse_args(["--tf=1x"])
            .unwrap_err()
            .contains("invalid timeframe: 1x")
    );
    assert!(
        parse_args(["--tema", "x"])
            .unwrap_err()
            .starts_with("unknown option: --tema"),
    );
    assert!(parse_args(["--sub"]).unwrap_err().contains("--sub"));
    // The language of the --lang option decides the language of the message
    assert!(
        parse_args(["--lang", "tr", "--tf=1x"])
            .unwrap_err()
            .contains("geçersiz periyot: 1x"),
    );
    assert!(
        parse_args(["--lang=en", "--lang", "xx"])
            .unwrap_err()
            .contains("invalid language: xx")
    );
    assert!(parse_args(["--lang"]).unwrap_err().contains("--lang"));
}

#[test]
fn help_is_written_in_the_requested_language() {
    assert!(help_text(Lang::En).contains("-t, --tf"));
    assert!(help_text(Lang::En).contains("USAGE:"));
    assert!(help_text(Lang::Tr).contains("-t, --tf"));
    assert!(help_text(Lang::Tr).contains("KULLANIM:"));
    assert!(!help_text(Lang::Tr).contains("USAGE:"));
    let help = help_text(Lang::En);
    let lines: Vec<&str> = help.lines().collect();
    for (i, line) in lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.starts_with("    -"))
    {
        if line.trim().contains("  ") {
            // Option column: flag, padding, description
            assert!(line.len() > 43 && line.as_bytes()[41] == b' ', "{line:?}");
        } else {
            // A flag too long for its column has a line to itself
            assert!(line.ends_with('>'), "{line:?}");
            assert!(lines[i + 1].starts_with("                                          "));
        }
    }
}

#[test]
fn every_chart_type_is_accepted_on_the_command_line() {
    for (value, mode) in [
        ("candles", ChartMode::Candles),
        ("ha", ChartMode::HeikinAshi),
        ("line", ChartMode::Line),
        ("renko", ChartMode::Renko),
        ("lb", ChartMode::LineBreak),
        ("kagi", ChartMode::Kagi),
        ("pf", ChartMode::PointFigure),
        ("range", ChartMode::RangeBars),
        ("volume", ChartMode::VolumeBars),
    ] {
        let opts = parse_args(["--mode", value]).unwrap();
        assert_eq!(opts.chart_mode, Some(mode), "{value}");
        let mut app = App::new();
        opts.apply_to(&mut app);
        assert_eq!(app.view.chart_mode, mode);
        assert_eq!(ChartMode::parse(value), Some(mode));
    }
    let inline = parse_args(["--mode=renko"]).unwrap();
    assert_eq!(inline.chart_mode, Some(ChartMode::Renko));
    // A typo names the bad value
    let error = parse_args(["--mode", "brick"]).unwrap_err();
    assert!(error.contains("brick"), "{error}");
    assert_eq!(ChartMode::parse("brick"), None);
}

#[test]
fn a_flag_too_long_for_its_column_takes_a_line_of_its_own() {
    for lang in [Lang::En, Lang::Tr] {
        let help = help_text(lang);
        let flag = format!("    --mode <{}>", ChartMode::values("|"));
        assert!(
            help.contains(&format!("\n{flag}\n")),
            "the flag on its own line"
        );
        let mut parts = help.splitn(2, flag.as_str());
        let _ = parts.next();
        let after = parts.next().unwrap_or_default().trim_start_matches('\n');
        // The description follows on the next line, under the other descriptions
        let next = after.lines().next().unwrap_or_default();
        assert_eq!(next.get(..42), Some(" ".repeat(42).as_str()), "{next:?}");
        assert_ne!(
            next.get(42..43),
            Some(" "),
            "a description follows the padding"
        );
    }
}

#[test]
fn every_accepted_value_is_named_in_the_help_and_the_usages() {
    // The lists come from the enums: what is accepted is listed
    let help = help_text(Lang::En);
    let line_of = |flag: &str| -> String {
        help.lines()
            .find(|l| l.contains(flag))
            .unwrap_or_default()
            .to_string()
    };
    let sub = line_of("--sub <");
    let mode = line_of("--mode <");
    for pane in SubPane::ALL {
        let value = pane.value();
        assert_eq!(SubPane::parse(value), Some(pane));
        assert!(sub.contains(value), "{value}: {sub:?}");
        assert!(
            parse_args(["--sub"]).unwrap_err().contains(value),
            "{value}"
        );
    }
    for chart in ChartMode::ALL {
        let value = chart.value();
        assert_eq!(ChartMode::parse(value), Some(chart));
        assert!(mode.contains(value), "{value}: {mode:?}");
        assert!(
            parse_args(["--mode"]).unwrap_err().contains(value),
            "{value}"
        );
    }
}
