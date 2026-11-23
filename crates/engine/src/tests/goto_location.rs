//! Go To's location codes (Word's Go To box and GOTOBUTTON destinations): `p2s3` / `s3p2` is the
//! first page whose displayed number is 2 in section 3, `s3` the start of section 3, `l12` line
//! 12, a plain number or `p<N>` the N-th page, `+N` / `-N` pages on from the caret.
//
// Note for the implementer (remove when done): this file was written before the feature. If a
// helper name or type here doesn't match the engine, fix only that; never change what an
// assertion checks.

use serde_json::json;

use super::{run, s};
use crate::Session;

/// Two sections. Section 1: pages "S1P1", "S1P2" (numbered 1, 2). Section 2 starts on a new page
/// and restarts numbering at 1: pages "S2P1", "S2P2", "S2P3" (physical pages 3-5, numbered 1-3).
fn two_sections() -> Session {
    let mut s = s();
    run(&mut s, "text.insert", json!({"text": "S1P1"}));
    run(&mut s, "insert.pageBreak", json!({}));
    run(&mut s, "text.insert", json!({"text": "S1P2"}));
    run(&mut s, "layout.break", json!({"kind": "nextPage"}));
    run(&mut s, "layout.pageNumberFormat", json!({"start": 1}));
    run(&mut s, "text.insert", json!({"text": "S2P1"}));
    run(&mut s, "insert.pageBreak", json!({}));
    run(&mut s, "text.insert", json!({"text": "S2P2"}));
    run(&mut s, "insert.pageBreak", json!({}));
    run(&mut s, "text.insert", json!({"text": "S2P3"}));
    let l = s.layout();
    let ids: Vec<(usize, u32)> = l.pages.iter().map(|p| (p.section, p.number)).collect();
    assert_eq!(ids, vec![(0, 1), (0, 2), (1, 1), (1, 2), (1, 3)], "fixture: two sections, the second numbered from 1");
    s
}

/// The 1-based physical page the caret is on.
fn page(s: &mut Session) -> usize {
    s.layout().caret_on(&s.sel.focus, s.page_hint).expect("caret placed").page + 1
}

fn to_start(s: &mut Session) {
    run(s, "edit.goto", json!({"page": 1}));
    assert_eq!(page(s), 1);
}

#[test]
fn location_codes_reach_section_pages() {
    // (location, physical page the caret lands on)
    let cases = [
        ("p2s2", 4),
        ("s2p2", 4),
        ("P2S2", 4),
        (" p 3 s 2 ", 5),
        ("p1s2", 3),
        ("p2s1", 2),
        ("s2", 3),
        ("s1", 1),
        ("p2", 2),
        ("2", 2),
        ("4", 4),
        ("+2", 3),
    ];
    let mut s = two_sections();
    for (loc, want) in cases {
        to_start(&mut s);
        run(&mut s, "edit.goto", json!({"location": loc}));
        assert_eq!(page(&mut s), want, "Go To `{loc}`");
    }
    // `-1` from page 4.
    run(&mut s, "edit.goto", json!({"location": "p2s2"}));
    run(&mut s, "edit.goto", json!({"location": "-1"}));
    assert_eq!(page(&mut s), 3, "Go To `-1` from page 4");
}

#[test]
fn location_section_start_is_its_first_paragraph() {
    let mut s = two_sections();
    run(&mut s, "edit.goto", json!({"location": "s2"}));
    let (a, b) = s.sel.ordered();
    assert_eq!(a, b, "a caret, not a selection");
    assert_eq!(a.off, 0);
    let para = s.doc.para_at(&a).expect("caret in a paragraph");
    assert!(para.plain_text().starts_with("S2P1"), "section 2 starts at S2P1, got {:?}", para.plain_text());
}

#[test]
fn location_line_matches_go_to_line() {
    let mut s = two_sections();
    to_start(&mut s);
    run(&mut s, "edit.goto", json!({"what": "line", "n": 3}));
    let by_what = s.sel.clone();
    to_start(&mut s);
    run(&mut s, "edit.goto", json!({"location": "l3"}));
    assert_eq!(s.sel, by_what, "`l3` is Go To › Line 3");
    to_start(&mut s);
    run(&mut s, "edit.goto", json!({"location": "L3"}));
    assert_eq!(s.sel, by_what, "letters are case-insensitive");
}

#[test]
fn location_errors_leave_the_caret() {
    let mut s = two_sections();
    to_start(&mut s);
    let before = s.sel.clone();
    // (location, text the error must contain)
    let cases = [
        ("p3s1", "section 1 has no page 3"),
        ("s3", "section 3 doesn't exist"),
        ("p9s2", "section 2 has no page 9"),
        ("p0s1", "isn't a location"),
        ("s0", "section 0 doesn't exist"),
        ("x", "isn't a location"),
        ("p2s", "isn't a location"),
        ("s2s1", "isn't a location"),
        ("p2s2p1", "isn't a location"),
        ("99999999999999999999", "isn't a location"),
    ];
    for (loc, msg) in cases {
        let e = s.run("edit.goto", &json!({"location": loc})).expect_err(loc).to_string();
        assert!(e.contains(msg), "Go To `{loc}`: {e}");
        assert_eq!(s.sel, before, "Go To `{loc}` failed, so the caret stays");
    }
    // Past the last page a plain number clamps to the last page, as it does today.
    run(&mut s, "edit.goto", json!({"location": "9"}));
    assert_eq!(page(&mut s), 5);
    // An empty location opens the Go To dialog, like `edit.goto {}`.
    run(&mut s, "edit.goto", json!({"location": "  "}));
    assert_eq!(s.ui_requests.last(), Some(&json!({"open": "goto"})));
}

#[test]
fn location_text_is_bounded() {
    let mut s = two_sections();
    let long = format!("p{}s2", "1".repeat(300));
    assert!(s.run("edit.goto", &json!({"location": long})).is_err());
}

#[test]
fn gotobutton_follows_location_codes() {
    // (GOTOBUTTON destination, physical page Do Field Click lands on)
    let cases = [("p2s2", 4), ("s2", 3), ("s2p3", 5), ("p2", 2)];
    for (dest, want) in cases {
        let mut s = two_sections();
        to_start(&mut s);
        run(&mut s, "insert.field", json!({"instr": format!("GOTOBUTTON {dest} Go")}));
        // The caret is just after the field; step back onto it.
        s.sel = crate::Selection::caret(wordcraft_doc::Pos { off: 0, ..s.sel.focus.clone() });
        run(&mut s, "fields.click", json!({}));
        assert_eq!(page(&mut s), want, "GOTOBUTTON {dest}");
    }
}
