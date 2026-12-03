//! `cli` modülünün genel API'si üzerinden davranışını sınayan entegrasyon testleri.

use tui_btc::app::{LayoutMode, SubPane};
use tui_btc::cli::*;

#[test]
fn parses_v4_flags() {
    let opts = parse_args(["SOL", "--tf", "1d", "--split", "mtf", "--sub", "cvd"]).unwrap();
    assert_eq!(opts.timeframe, Some(1));
    assert_eq!(opts.layout, Some(LayoutMode::Mtf4));
    assert_eq!(opts.sub_pane, Some(SubPane::Cvd));
}
