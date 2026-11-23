//! Home › Paragraph › Asian Layout › Combine Characters: up to six characters set small in two
//! lines inside one character's space, stored as Word does, as an EQ field
//! (`eq \o(\s\up6(above),\s\do2(below))`, ECMA-376 Part 1 §17.16.5.20).

use super::run;
use crate::Session;
use serde_json::json;
use wordcraft_doc::eq::Combine;
use wordcraft_doc::para::OBJ;
use wordcraft_doc::{Document, InlineObject, Pos};

/// "alpha beta gamma" with `from..to` selected.
fn selected(text: &str, from: usize, to: usize) -> Session {
    let mut s = Session::new(Document::from_text(text));
    run(&mut s, "select.range", json!({"anchor": Pos::body(0, from), "focus": Pos::body(0, to)}));
    s
}

fn para_text(s: &Session) -> String {
    s.doc.para_at(&Pos::body(0, 0)).unwrap().text.clone()
}

/// The field object at `off` and its props' size and font.
fn field_at(s: &Session, off: usize) -> (String, Option<f32>, Option<String>) {
    let p = s.doc.para_at(&Pos::body(0, 0)).unwrap();
    let Some(InlineObject::Field { instr, .. }) = p.object_at(off) else { panic!("no field at {off}: {:?}", p.text) };
    let props = p.props_at(off + OBJ.len_utf8());
    (instr.clone(), props.size, props.font.clone())
}

fn resolved_size(s: &Session, off: usize) -> f32 {
    let p = s.doc.para_at(&Pos::body(0, 0)).unwrap();
    s.doc.styles.resolve_char(None, p.props_of_char(off)).size
}

#[test]
fn combine_replaces_the_selection_with_words_eq_field_at_half_size() {
    let mut s = selected("alpha beta gamma", 6, 10);
    let base = resolved_size(&s, 7);
    run(&mut s, "format.combineCharacters", json!({}));
    assert_eq!(para_text(&s), format!("alpha {OBJ} gamma"));
    let (instr, size, _) = field_at(&s, 6);
    assert_eq!(instr, "eq \\o(\\s\\up6(be),\\s\\do2(ta))");
    // Half the text's size, rounded down to the half point.
    assert_eq!(size, Some(base.floor() / 2.0), "base {base}");
    let c = Combine::parse(&instr).expect("parses back");
    assert_eq!((c.above.as_str(), c.below.as_str(), c.text()), ("be", "ta", "beta".to_string()));
    assert!(wordcraft_doc::eq::Enclosure::parse(&instr).is_none(), "not an enclosure");
}

#[test]
fn an_odd_count_puts_the_extra_character_on_top_and_one_character_has_an_empty_bottom() {
    let c = Combine::split("abcde").unwrap();
    assert_eq!((c.above.as_str(), c.below.as_str()), ("abc", "de"));
    let one = Combine::split("株").unwrap();
    assert_eq!(one.instr(), "eq \\o(\\s\\up6(株),\\s\\do2())");
    let six = Combine::split("株式会社日本").unwrap();
    assert_eq!((six.above.as_str(), six.below.as_str()), ("株式会", "社日本"));
    assert!(Combine::split("").is_none());
    assert!(Combine::split("abcdefg").is_none(), "seven is too many");
}

#[test]
fn words_spelling_of_the_field_parses_and_other_eq_fields_do_not() {
    let c = Combine::parse(" EQ \\o (\\s\\up 6(ab),\\s\\do 2(cd))").expect("Word's spacing");
    assert_eq!(c.text(), "abcd");
    assert!(Combine::parse("eq \\o\\ac(○,字)").is_none(), "an enclosure");
    assert!(Combine::parse("eq \\o\\ad(\\s\\up 9(かん),漢)").is_none(), "a phonetic guide");
    assert!(Combine::parse("eq \\f(1,2)").is_none());
    assert!(Combine::parse("PAGE").is_none());
}

#[test]
fn size_font_and_text_params() {
    let mut s = selected("alpha beta gamma", 6, 10);
    run(&mut s, "format.combineCharacters", json!({"text": "株式会社", "size": 7.5, "font": "MS Mincho"}));
    let (instr, size, font) = field_at(&s, 6);
    assert_eq!(instr, "eq \\o(\\s\\up6(株式),\\s\\do2(会社))");
    assert_eq!((size, font.as_deref()), (Some(7.5), Some("MS Mincho")));
    let mut s = selected("alpha beta gamma", 6, 10);
    assert!(s.run("format.combineCharacters", &json!({"text": "abcdefg"})).is_err());
    assert_eq!(para_text(&s), "alpha beta gamma", "unchanged");
}

#[test]
fn more_than_six_selected_or_nothing_selected_is_refused() {
    let mut s = selected("alpha beta gamma", 0, 10);
    assert!(s.run("format.combineCharacters", &json!({})).is_err());
    assert_eq!(para_text(&s), "alpha beta gamma");
    let mut s = selected("alpha beta gamma", 3, 3);
    assert!(s.run("format.combineCharacters", &json!({})).is_err());
    assert!(s.run("format.combineCharacters", &json!({"remove": true})).is_err());
    assert_eq!(para_text(&s), "alpha beta gamma");
}

#[test]
fn the_field_is_edited_in_place_reported_and_removed() {
    let mut s = selected("alpha beta gamma", 6, 10);
    run(&mut s, "format.combineCharacters", json!({}));
    let (_, size, _) = field_at(&s, 6);
    // The caret just after the field.
    let after = 6 + OBJ.len_utf8();
    run(&mut s, "select.range", json!({"anchor": Pos::body(0, after), "focus": Pos::body(0, after)}));
    let st = run(&mut s, "format.asianLayout", json!({}));
    assert_eq!(st["combine"]["text"], "beta");
    run(&mut s, "format.combineCharacters", json!({"text": "abc"}));
    assert_eq!(para_text(&s), format!("alpha {OBJ} gamma"), "still one field");
    let (instr, size2, _) = field_at(&s, 6);
    assert_eq!(instr, "eq \\o(\\s\\up6(ab),\\s\\do2(c))");
    assert_eq!(size2, size, "its size kept");
    run(&mut s, "format.combineCharacters", json!({"remove": true}));
    assert_eq!(para_text(&s), "alpha abc gamma");
    let p = s.doc.para_at(&Pos::body(0, 0)).unwrap();
    assert_eq!(p.props_of_char(7).size, p.props_of_char(4).size, "the size of the text before it");
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(para_text(&s), format!("alpha {OBJ} gamma"), "remove is one undo step");
    let st = run(&mut s, "format.asianLayout", json!({}));
    assert!(st.get("combine").is_some());
}
