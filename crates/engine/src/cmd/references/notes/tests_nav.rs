//! References › Footnotes › Next Footnote's menu: Previous Footnote, Next Endnote and Previous
//! Endnote move the caret to a reference mark like Next Footnote does, in document order, wrap
//! around at the ends and change nothing in the document.
use super::*;
use wordcraft_doc::{Document, Path};

/// "é" + four reference marks + " tail": endnote 1 at byte 2, footnote 7 at 5, footnote 9 at 8,
/// endnote 2 at 11; the paragraph ends at byte 19.
fn notes_doc() -> Session {
    let objects = vec![
        InlineObject::NoteRef { kind: NoteKind::Endnote, id: 1, custom: String::new() },
        InlineObject::NoteRef { kind: NoteKind::Footnote, id: 7, custom: String::new() },
        InlineObject::NoteRef { kind: NoteKind::Footnote, id: 9, custom: String::new() },
        InlineObject::NoteRef { kind: NoteKind::Endnote, id: 2, custom: String::new() },
    ];
    let mut doc = Document::from_text("é tail");
    let p = doc.para_mut(StoryRef::Body, &Path::top(0)).unwrap();
    p.text = format!("é{} tail", "\u{fffc}".repeat(objects.len()));
    p.runs.first_mut().unwrap().len = p.text.len();
    p.objects = objects;
    Session::new(doc)
}

fn walk(cmd: &str, from: usize, expect: &[usize]) {
    let mut s = notes_doc();
    let before = s.doc.clone();
    let rev = s.rev();
    s.sel = Selection::caret(Pos::body(0, from));
    for off in expect {
        s.run(cmd, &json!({})).unwrap();
        assert_eq!(s.sel, Selection::caret(Pos::body(0, *off)), "{cmd} from {from}");
    }
    assert_eq!(s.doc, before, "{cmd} changes nothing");
    assert_eq!(s.rev(), rev, "{cmd} is no edit");
}

#[test]
fn previous_footnote_goes_back_and_wraps_to_the_last() {
    // From the end: footnote 9, footnote 7, then round to footnote 9 again.
    walk("references.previousFootnote", 19, &[8, 5, 8]);
}

#[test]
fn next_endnote_skips_footnotes_and_wraps_to_the_first() {
    walk("references.nextEndnote", 0, &[2, 11, 2]);
}

#[test]
fn previous_endnote_goes_back_and_wraps_to_the_last() {
    walk("references.previousEndnote", 19, &[11, 2, 11]);
}

#[test]
fn next_footnote_is_unchanged() {
    walk("references.nextFootnote", 0, &[5, 8, 5]);
}

#[test]
fn a_caret_on_a_mark_moves_off_it() {
    // On footnote 9's mark: Previous goes to footnote 7, Next Endnote to endnote 2.
    walk("references.previousFootnote", 8, &[5]);
    walk("references.nextEndnote", 8, &[11]);
}

#[test]
fn no_notes_of_that_kind_leaves_the_caret() {
    for cmd in ["references.previousFootnote", "references.nextEndnote", "references.previousEndnote"] {
        let mut s = Session::new(Document::from_text("Only text."));
        s.sel = Selection::caret(Pos::body(0, 4));
        let sel = s.sel.clone();
        s.run(cmd, &json!({})).unwrap();
        assert_eq!(s.sel, sel, "{cmd}");
    }
}
