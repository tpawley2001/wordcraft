//! With Hyphenate words in CAPS off (`w:doNotHyphenateCaps`, ECMA-376 Part 1 §17.15.1.37), a word
//! drawn in capitals by All Caps (`w:caps`) or Small Caps (`w:smallCaps`) formatting takes no
//! automatic hyphen, like a word typed in capitals. Measured in Microsoft 365 Word's PDFs
//! (2026-11-28): an en-US Arial 12 pt paragraph with auto-hyphenation got 0 line-end hyphens in
//! All Caps or Small Caps with the option off, 4 in plain text, 4 in All Caps with it on.

use super::*;
use wordcraft_doc::props::CharProps;

const TEXT: &str = "internationalization accompany";

/// The automatic hyphen points (byte offsets in `TEXT`) of the paragraph laid out with
/// Hyphenate words in CAPS `caps`, after `fmt` is applied to the whole text.
fn points(caps: bool, fmt: &dyn Fn(&mut CharProps)) -> Vec<usize> {
    crate::test_fonts();
    let mut d = Document::from_text(TEXT);
    d.settings.auto_hyphenation = true;
    d.settings.hyphenate_caps = caps;
    d.format_range(&Pos::body(0, 0), &Pos::body(0, TEXT.len()), &|c: &mut CharProps| {
        c.lang = Some("en-US".to_string());
        fmt(c);
    })
    .unwrap();
    let l = lay(&d);
    let para = l.pages[0]
        .items
        .iter()
        .find_map(|it| match it {
            Placed::Lines { story: StoryRef::Body, para, .. } => Some(para.clone()),
            _ => None,
        })
        .expect("a body paragraph");
    para.hyph_after.iter().map(|k| para.clusters[*k as usize].end).collect()
}

fn plain(_: &mut CharProps) {}
fn all_caps(c: &mut CharProps) {
    c.caps = Some(true);
}
fn small_caps(c: &mut CharProps) {
    c.small_caps = Some(true);
}

#[test]
fn plain_words_have_points_with_hyphenate_caps_off() {
    // Guard: the dictionary is there and the option alone doesn't stop lower-case words.
    assert!(!points(false, &plain).is_empty());
}

#[test]
fn all_caps_formatted_words_take_no_hyphen_with_hyphenate_caps_off() {
    assert_eq!(points(false, &all_caps), Vec::<usize>::new());
}

#[test]
fn small_caps_formatted_words_take_no_hyphen_with_hyphenate_caps_off() {
    assert_eq!(points(false, &small_caps), Vec::<usize>::new());
}

#[test]
fn all_caps_formatted_words_hyphenate_like_plain_with_hyphenate_caps_on() {
    assert_eq!(points(true, &all_caps), points(true, &plain));
}
