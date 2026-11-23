//! Acceptance (from storytold/wordcraft#5991): Design › Page Color › Fill Effects sets a gradient
//! or pattern page background with `design.pageFill`, one undo step. Port the PR's own
//! `format_background.rs` tests next to this file as well; these only pin the command's shape.

use serde_json::json;

use super::{run, s};

#[test]
fn gradient_fill_sets_the_first_stop_as_the_page_colour() {
    let mut s = s();
    run(&mut s, "design.pageFill", json!({"fill": "gradient", "start": "FF0000", "end": "0000FF", "angle": 45}));
    assert_eq!(s.doc.settings.page_color, Some(wordcraft_doc::Rgb(0xFF, 0, 0)), "an older reader shows the first stop");
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(s.doc.settings.page_color, None, "one undo step");
}

#[test]
fn pattern_and_solid_fills_are_commands() {
    let mut s = s();
    run(&mut s, "design.pageFill", json!({"fill": "pattern", "preset": "dkDnDiag", "fore": "AA0000", "back": "FFFFEE"}));
    run(&mut s, "design.pageFill", json!({"fill": "solid", "color": "123456"}));
    assert_eq!(s.doc.settings.page_color, Some(wordcraft_doc::Rgb(0x12, 0x34, 0x56)));
}
