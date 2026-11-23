//! Find and Replace by font effects, paragraph alignment, outline level and language (Word's
//! Find Font, Find Paragraph and Find Language).

use serde_json::{Value, json};
use wordcraft_doc::props::{Align, CharProps, VertAlign};
use wordcraft_doc::{Path, Pos, StoryRef};

use super::{run, s};
use crate::{CmdError, Selection, Session};

fn fmt(s: &mut Session, para: usize, a: usize, b: usize, f: &dyn Fn(&mut CharProps)) {
    s.doc.format_range(&Pos::body(para, a), &Pos::body(para, b), f).expect("format");
}

/// "alpha beta gamma delta" with "beta" struck through and "gamma" superscript; "epsilon"
/// centred at outline Level 1; "zeta" in French.
fn doc() -> Session {
    let mut s = s();
    run(&mut s, "text.insert", json!({"text": "alpha beta gamma delta"}));
    run(&mut s, "text.newParagraph", json!({}));
    run(&mut s, "text.insert", json!({"text": "epsilon"}));
    run(&mut s, "text.newParagraph", json!({}));
    run(&mut s, "text.insert", json!({"text": "zeta"}));
    fmt(&mut s, 0, 6, 10, &|x| x.strike = Some(true));
    fmt(&mut s, 0, 11, 16, &|x| x.vert_align = Some(VertAlign::Superscript));
    fmt(&mut s, 2, 0, 4, &|x| x.lang = Some("fr-FR".into()));
    let p = s.doc.para_mut(StoryRef::Body, &Path::top(1)).expect("para");
    p.props.align = Some(Align::Center);
    p.props.outline_level = Some(0);
    p.touch();
    s.sel = Selection::caret(Pos::body(0, 0));
    s
}

fn find(s: &mut Session, v: Value) -> Vec<(usize, u64, u64)> {
    let r = run(s, "edit.advancedFind", v);
    r["matches"]
        .as_array()
        .expect("matches")
        .iter()
        .map(|m| {
            let para = m["start"]["path"][0].as_u64().unwrap_or(0) as usize;
            (para, m["start"]["off"].as_u64().unwrap_or(0), m["end"]["off"].as_u64().unwrap_or(0))
        })
        .collect()
}

fn char_at(s: &Session, para: usize, off: usize) -> wordcraft_doc::resolve::ResolvedChar {
    let p = s.doc.para(StoryRef::Body, &Path::top(para)).expect("para");
    let c = p.run_ranges().find(|(r, _)| r.start <= off && off < r.end).map(|(_, c)| c.clone()).unwrap_or_default();
    s.doc.styles.resolve_char(p.props.style.as_deref(), &c)
}

#[test]
fn strikethrough_true_and_false_are_both_conditions() {
    let mut s = doc();
    assert_eq!(find(&mut s, json!({"text": "beta", "format": {"strikethrough": true}})), vec![(0, 6, 10)]);
    let not = find(&mut s, json!({"text": "", "format": {"strikethrough": false}}));
    assert!(!not.is_empty());
    assert!(not.iter().all(|(p, a, b)| *p != 0 || *b <= 6 || *a >= 10), "{not:?}");
}

#[test]
fn superscript_and_subscript_together_are_refused() {
    let mut s = doc();
    let r = s.run("edit.advancedFind", &json!({"text": "", "format": {"superscript": true, "subscript": true}}));
    assert!(matches!(r, Err(CmdError::Params(_))), "{r:?}");
    for bad in [json!({"alignment": "sideways"}), json!({"outlineLevel": 10}), json!({"language": "  "})] {
        assert!(matches!(s.run("edit.advancedFind", &json!({"text": "", "format": bad})), Err(CmdError::Params(_))), "{bad}");
    }
}

#[test]
fn alignment_matches_the_paragraph() {
    let mut s = doc();
    assert_eq!(find(&mut s, json!({"text": "", "format": {"alignment": "center"}})), vec![(1, 0, 7)]);
    let left = find(&mut s, json!({"text": "", "format": {"alignment": "left"}}));
    assert!(!left.is_empty());
    assert!(left.iter().all(|(p, _, _)| *p != 1), "{left:?}");
}

#[test]
fn outline_level_zero_is_body_text() {
    let mut s = doc();
    assert_eq!(find(&mut s, json!({"text": "epsilon", "format": {"outlineLevel": 1}})).len(), 1);
    assert_eq!(find(&mut s, json!({"text": "alpha", "format": {"outlineLevel": 0}})).len(), 1);
    assert!(find(&mut s, json!({"text": "epsilon", "format": {"outlineLevel": 0}})).is_empty());
}

#[test]
fn language_matches_case_insensitively() {
    let mut s = doc();
    assert_eq!(find(&mut s, json!({"text": "zeta", "format": {"language": "FR-fr"}})).len(), 1);
    assert!(find(&mut s, json!({"text": "alpha", "format": {"language": "fr-FR"}})).is_empty());
}

#[test]
fn replace_all_gives_effects_and_paragraph_format() {
    let mut s = doc();
    let before = s.doc.clone();
    let r = run(
        &mut s,
        "edit.replaceAll",
        json!({"text": "beta", "with": "beta", "replaceFormat": {"strikethrough": false, "smallCaps": true, "alignment": "right"}}),
    );
    assert_eq!(r["replaced"], 1);
    let c = char_at(&s, 0, 7);
    assert!(!c.strike && c.small_caps);
    let align = |s: &Session| s.doc.para(StoryRef::Body, &Path::top(0)).map(|p| s.doc.styles.resolve_para(&p.props).align);
    assert_eq!(align(&s), Some(Align::Right));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(s.doc.plain_text(StoryRef::Body), before.plain_text(StoryRef::Body));
    let c = char_at(&s, 0, 7);
    assert!(c.strike && !c.small_caps);
    assert_eq!(align(&s), Some(Align::Left));
}

#[test]
fn replace_superscript_false_only_clears_superscript() {
    let mut s = doc();
    fmt(&mut s, 0, 17, 22, &|x| x.vert_align = Some(VertAlign::Subscript));
    run(&mut s, "edit.replaceAll", json!({"text": "gamma", "with": "gamma", "replaceFormat": {"superscript": false}}));
    assert_eq!(char_at(&s, 0, 12).vert_align, VertAlign::Baseline);
    run(&mut s, "edit.replaceAll", json!({"text": "delta", "with": "delta", "replaceFormat": {"superscript": false}}));
    assert_eq!(char_at(&s, 0, 18).vert_align, VertAlign::Subscript);
}
