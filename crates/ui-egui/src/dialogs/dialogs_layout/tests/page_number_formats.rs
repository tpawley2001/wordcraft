//! Format Page Numbers: Word's Number format list, in Word's order, with `- 1 -, - 2 -, - 3 -, …`;
//! a section's own format that isn't in the list is shown and kept; an unknown format name is an
//! error that changes nothing.

use serde_json::json;
use wordcraft_doc::section::NumFormat;

use super::{app, form};
use crate::dialogs::dialogs_layout::LayoutDialog;
use crate::dialogs::dialogs_layout::page::page_number_formats;

fn names(list: &[(String, String)]) -> Vec<&str> {
    list.iter().map(|(v, _)| v.as_str()).collect()
}

#[test]
fn the_list_has_words_six_formats_in_words_order() {
    let list = page_number_formats("decimal");
    assert_eq!(
        list,
        [
            ("decimal", "1, 2, 3, …"),
            ("numberInDash", "- 1 -, - 2 -, - 3 -, …"),
            ("lowerLetter", "a, b, c, …"),
            ("upperLetter", "A, B, C, …"),
            ("lowerRoman", "i, ii, iii, …"),
            ("upperRoman", "I, II, III, …"),
        ]
        .map(|(v, l)| (v.to_string(), l.to_string()))
    );
    assert_eq!(page_number_formats("numberInDash").len(), 6, "a listed format adds no entry");
}

#[test]
fn a_format_outside_the_list_is_shown_with_its_own_sample() {
    let list = page_number_formats("decimalZero");
    assert_eq!(list.len(), 7);
    assert_eq!(names(&list)[..6], ["decimal", "numberInDash", "lowerLetter", "upperLetter", "lowerRoman", "upperRoman"]);
    assert_eq!(list[6], ("decimalZero".to_string(), "01, 02, 03, …".to_string()));
}

#[test]
fn ok_with_number_in_dash_sets_it_and_reopening_shows_it() {
    let mut a = app();
    a.run("ui.dialog", json!({"name": "pageNumbers"})).unwrap();
    let LayoutDialog::PageNumbers(mut f) = form(&mut a) else { panic!("page numbers") };
    f.format = "numberInDash".into();
    a.run("layout.pageNumberFormat", f.params()).unwrap();
    assert_eq!(a.session.doc.last_section.page_num_format, NumFormat::NumberInDash);
    a.run("ui.dialog", json!({"name": "pageNumbers"})).unwrap();
    let LayoutDialog::PageNumbers(f) = form(&mut a) else { panic!("page numbers") };
    assert_eq!(f.format, "numberInDash");
}

#[test]
fn ok_keeps_a_sections_own_format() {
    let mut a = app();
    a.run("layout.pageNumberFormat", json!({"format": "decimalZero", "start": 3})).unwrap();
    a.run("ui.dialog", json!({"name": "pageNumbers"})).unwrap();
    let LayoutDialog::PageNumbers(f) = form(&mut a) else { panic!("page numbers") };
    assert_eq!(f.format, "decimalZero");
    a.run("layout.pageNumberFormat", f.params()).unwrap();
    let s = &a.session.doc.last_section;
    assert_eq!((s.page_num_format, s.page_num_start), (NumFormat::DecimalZero, Some(3)));
}

#[test]
fn an_unknown_format_name_is_an_error_and_changes_nothing() {
    let mut a = app();
    a.run("layout.pageNumberFormat", json!({"format": "upperRoman", "start": 4})).unwrap();
    assert!(a.run("layout.pageNumberFormat", json!({"format": "bogus", "start": 9})).is_err());
    let s = &a.session.doc.last_section;
    assert_eq!((s.page_num_format, s.page_num_start), (NumFormat::UpperRoman, Some(4)));
}
