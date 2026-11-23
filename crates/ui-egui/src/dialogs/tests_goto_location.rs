//! Find and Replace › Go To: the Page box takes Word's location codes (p2s3, s3p2, s3, l12) and
//! hands them to `edit.goto {"location"}`; plain numbers and +n / -n are read as before.

use super::*;
use serde_json::json;

#[test]
fn page_box_sends_location_codes() {
    let page = |t: &str| goto_number(GoToWhat::Page, t);
    assert_eq!(page("p2s3"), Some(json!({"location": "p2s3"})));
    assert_eq!(page(" S3P2 "), Some(json!({"location": "S3P2"})));
    assert_eq!(page("s3"), Some(json!({"location": "s3"})));
    assert_eq!(page("l12"), Some(json!({"location": "l12"})));
    assert_eq!(page("p 2 s 3"), Some(json!({"location": "p 2 s 3"})));
}

#[test]
fn page_box_numbers_are_unchanged() {
    let page = |t: &str| goto_number(GoToWhat::Page, t);
    assert_eq!(page("7"), Some(json!({"what": "page", "n": 7})));
    assert_eq!(page("+2"), Some(json!({"what": "page", "by": 2})));
    assert_eq!(page(""), Some(json!({"what": "page", "by": 1})));
    for junk in ["abc", "p", "x2", "1.5", "0"] {
        assert_eq!(page(junk), None, "{junk}");
    }
}

#[test]
fn only_the_page_box_takes_codes() {
    assert_eq!(goto_number(GoToWhat::Section, "s3"), None);
    assert_eq!(goto_number(GoToWhat::Line, "l12"), None);
}
