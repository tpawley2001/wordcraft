//! `w:suppressTopSpacing` (ECMA-376 Part 4 §14.8.3.43; Word's "Suppress extra line spacing at top of
//! page", the .doc `Copts60.fSuppressTopSpacing`, RTF `\sprstsp`) is read into
//! `Settings::suppress_top_spacing` and written back once, before its WordPerfect sibling
//! `w:suppressTopSpacingWP` as CT_Compat orders them.

use super::suppress_top_spacing_wp::{rt, settings_xml, with_compat};
use wordcraft_doc::Document;

const E: &str = "<w:suppressTopSpacing/>";

#[test]
fn read_on_off_and_absent() {
    assert!(!with_compat("").settings.suppress_top_spacing, "absent = off");
    assert!(with_compat("<w:suppressTopSpacing/>").settings.suppress_top_spacing, "bare = on");
    assert!(!with_compat(r#"<w:suppressTopSpacing w:val="0"/>"#).settings.suppress_top_spacing);
    let wp = with_compat("<w:suppressTopSpacingWP/>").settings;
    assert!(!wp.suppress_top_spacing && wp.ext_leading_2pt_only, "the WordPerfect option is a different one");
}

#[test]
fn model_flag_round_trips_once_before_the_wp_option() {
    let mut d = Document::new();
    assert!(!settings_xml(&d).contains("suppressTopSpacing"));
    d.settings.suppress_top_spacing = true;
    d.settings.ext_leading_2pt_only = true;
    d.settings.compat_mode = 11;
    let back = rt(&d);
    assert!(back.settings.suppress_top_spacing && back.settings.ext_leading_2pt_only);
    let xml = settings_xml(&back);
    assert_eq!(xml.matches(E).count(), 1, "{xml}");
    let at = |e: &str| xml.find(e).unwrap_or_else(|| panic!("{e} missing in {xml}"));
    assert!(at(E) < at("<w:suppressTopSpacingWP"));
}

#[test]
fn opened_flag_is_cleared_when_turned_off() {
    let mut d = with_compat("<w:suppressTopSpacing/>");
    assert!(rt(&d).settings.suppress_top_spacing);
    d.settings.suppress_top_spacing = false;
    assert!(!settings_xml(&d).contains("suppressTopSpacing"));
    assert!(!rt(&d).settings.suppress_top_spacing);
}
