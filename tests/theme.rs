//! Integration tests exercising the behavior through the public API of the `theme` module.

use ratatui::style::Color;
use tui_btc::theme::*;

#[test]
fn palettes_differ_only_in_depth() {
    for id in ALL_THEMES {
        let t = Theme::for_id(id, true);
        let i = Theme::for_id(id, false);
        assert!(t.truecolor && !i.truecolor);
        assert_eq!(t.id, id);
        assert_eq!(i.id, id);
        assert_eq!(t.tag_fg, i.tag_fg);
        for c in [
            t.fg,
            t.dim,
            t.up,
            t.down,
            t.accent,
            t.ma[1],
            t.bb,
            t.vwap,
            t.bar_bg,
            t.ichi[0],
            t.sessions[0],
        ] {
            assert!(matches!(c, Color::Rgb(..)), "{id:?} truecolor");
        }
        for c in [
            i.fg,
            i.dim,
            i.up,
            i.down,
            i.accent,
            i.ma[1],
            i.bb,
            i.vwap,
            i.bar_bg,
            i.ichi[0],
            i.sessions[0],
        ] {
            assert!(matches!(c, Color::Indexed(..)), "{id:?} 256");
        }
    }
}

#[test]
fn theme_id_cycles_and_parses() {
    let mut cur = ThemeId::Binance;
    for _ in 0..ALL_THEMES.len() {
        assert_eq!(ThemeId::parse(cur.slug()), Some(cur));
        cur = cur.next();
    }
    assert_eq!(cur, ThemeId::Binance);
    assert_eq!(ThemeId::parse("unknown"), None);
}
