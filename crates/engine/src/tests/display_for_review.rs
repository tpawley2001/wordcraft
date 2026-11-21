//! Review › Display for Review: Simple Markup, All Markup, No Markup and Original lay out the
//! text Word shows in each; Accept/Reject All Changes Shown act only on the kinds Show Markup shows.
use super::*;

/// "original" with "orig" deleted (offsets 0..4) and " NEW" inserted at the end (8..12), tracked.
fn tracked() -> Session {
    let mut s = s();
    run(&mut s, "text.insert", json!({"text": "original"}));
    run(&mut s, "review.trackChanges", json!({"value": true}));
    run(&mut s, "select.text", json!({"text": "orig"}));
    run(&mut s, "text.delete", json!({}));
    run(&mut s, "caret.docEnd", json!({}));
    run(&mut s, "text.insert", json!({"text": " NEW"}));
    s
}

/// The widths the deletion and the insertion take on the line.
fn widths(s: &mut Session) -> (f32, f32) {
    let l = s.layout();
    let x = |off| l.caret(&Pos::body(0, off)).map(|c| c.x).unwrap_or(f32::NAN);
    (x(4) - x(0), x(12) - x(8))
}

#[test]
fn each_display_for_review_mode_lays_out_its_text() {
    let mut s = tracked();
    // (mode, deletion takes space, insertion takes space, showMarkup)
    for (mode, del, ins, shown) in [
        ("all", true, true, true),
        ("simple", false, true, true),
        ("noMarkup", false, true, false),
        ("original", true, false, false),
        ("all", true, true, true),
    ] {
        let r = run(&mut s, "review.markup", json!({"value": mode}));
        assert_eq!(r["markup"], mode, "{r}");
        assert_eq!(r["showMarkup"], shown, "{mode}: {r}");
        let (d, i) = widths(&mut s);
        assert_eq!(d > 5.0, del, "{mode}: deletion width {d}");
        assert!(del || d.abs() < 0.01, "{mode}: a hidden deletion takes no space ({d})");
        assert_eq!(i > 5.0, ins, "{mode}: insertion width {i}");
        assert!(ins || i.abs() < 0.01, "{mode}: a hidden insertion takes no space ({i})");
    }
}

#[test]
fn display_modes_leave_the_document_alone() {
    let mut s = tracked();
    let before = run(&mut s, "review.changes", json!({}));
    let dirty = s.dirty;
    for mode in ["simple", "original", "noMarkup", "all"] {
        run(&mut s, "review.markup", json!({"value": mode}));
    }
    assert_eq!(run(&mut s, "review.changes", json!({})), before);
    assert_eq!(s.dirty, dirty);
}

#[test]
fn unknown_markup_mode_is_refused() {
    let mut s = tracked();
    assert!(s.run("review.markup", &json!({"value": "final"})).is_err());
}

/// "plain words" with "plain" made bold and " NEW" inserted, both tracked.
fn two_kinds() -> Session {
    let mut s = s();
    run(&mut s, "text.insert", json!({"text": "plain words"}));
    run(&mut s, "review.trackChanges", json!({"value": true}));
    run(&mut s, "select.text", json!({"text": "plain"}));
    run(&mut s, "format.bold", json!({}));
    run(&mut s, "caret.docEnd", json!({}));
    run(&mut s, "text.insert", json!({"text": " NEW"}));
    s
}

fn change_count(s: &mut Session) -> usize {
    run(s, "review.changes", json!({})).as_array().map_or(0, Vec::len)
}

#[test]
fn accept_all_changes_shown_leaves_hidden_kinds() {
    let mut s = two_kinds();
    assert_eq!(change_count(&mut s), 2, "a formatting change and an insertion");
    run(&mut s, "review.trackingOptions", json!({"formatting": false}));
    run(&mut s, "review.acceptAll", json!({"shown": true}));
    assert_eq!(change_count(&mut s), 1, "the hidden formatting change stays");
    assert!(text(&s).ends_with("words NEW"));
    run(&mut s, "review.trackingOptions", json!({"formatting": true, "insertionsDeletions": false}));
    run(&mut s, "review.rejectAll", json!({"shown": true}));
    assert_eq!(change_count(&mut s), 0, "the shown formatting change is rejected");
    assert!(text(&s).ends_with("words NEW"), "the accepted insertion stays");
}

#[test]
fn reject_all_changes_shown_with_insertions_hidden_keeps_them() {
    let mut s = two_kinds();
    run(&mut s, "review.trackingOptions", json!({"insertionsDeletions": false}));
    run(&mut s, "review.rejectAll", json!({"shown": true}));
    assert_eq!(change_count(&mut s), 1, "the hidden insertion stays tracked");
    assert!(text(&s).ends_with("words NEW"));
    // Without "shown", every change is resolved, as before.
    run(&mut s, "review.rejectAll", json!({}));
    assert_eq!(change_count(&mut s), 0);
    assert_eq!(text(&s), "plain words");
}
