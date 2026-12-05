//! Accept or Reject All on the last paragraph of a story or cell: a whole-paragraph revision on
//! its mark that resolves to removal takes the paragraph with it (storytold/wordcraft#3750), and
//! a selection in it ends as a caret at the end of the paragraph before it (#8500).

use super::*;

fn empty_paras(s: &Session) -> usize {
    s.doc.body.iter().filter(|b| matches!(b.as_para(), Some(p) if p.is_empty())).count()
}

#[test]
fn compare_terminal_inserted_paragraph_resolves_fully() {
    // A paragraph inserted at the very end is removed whole when rejected, leaving no empty
    // paragraph behind.
    let mut s = Session::new(Document::from_text("A\nB"));
    s.run("review.compare", &json!({"text": "A\nB\nC"})).unwrap();
    assert_eq!(s.doc.body.len(), 3);
    s.run("review.rejectAll", &json!({})).unwrap();
    assert_eq!(s.doc.plain_text(StoryRef::Body), "A\nB");
    assert_eq!(s.doc.body.len(), 2);
    assert_eq!(empty_paras(&s), 0, "rejecting a terminal inserted paragraph left an empty paragraph behind");
}

#[test]
fn reject_all_keeps_an_empty_inserted_paragraph_between_tables() {
    // An empty paragraph between two tables is not the container's last block: removing it
    // would make the tables adjacent, and they would join into one on reopen. Reject All only
    // clears its mark.
    use wordcraft_doc::{Block, Paragraph, para_block};
    let mut doc = Document::from_text("");
    doc.revisions.push(wordcraft_doc::Revision::new(RevisionKind::Insert, "Alice", ""));
    let table = || std::sync::Arc::new(Block::Table(wordcraft_doc::table::Table::new(1, 1, 100.0)));
    let mut between = Paragraph::default();
    between.mark.ins = Some(0);
    doc.body = vec![table(), para_block(between), table(), para_block(Paragraph::with_text("end", Default::default()))];
    let mut s = Session::new(doc);
    s.run("review.rejectAll", &json!({})).unwrap();
    let kinds: Vec<bool> = s.doc.body.iter().map(|b| matches!(**b, Block::Table(_))).collect();
    assert_eq!(kinds, [true, false, true, false]);
    let kept = s.doc.para(StoryRef::Body, &wordcraft_doc::Path::top(1)).unwrap();
    assert!(kept.is_empty() && kept.mark.ins.is_none(), "{kept:?}");
}

#[test]
fn compare_keeps_the_only_paragraphs_mark() {
    let mut s = Session::new(Document::from_text(""));
    s.doc.revisions.push(wordcraft_doc::Revision::new(RevisionKind::Insert, s.author.clone(), ""));
    s.doc.para_mut(StoryRef::Body, &wordcraft_doc::Path::top(0)).unwrap().mark.ins = Some(0);
    s.run("review.rejectAll", &json!({})).unwrap();
    assert_eq!(s.doc.body.len(), 1);
    assert!(s.doc.body[0].as_para().unwrap().mark.ins.is_none());
}

/// Nightly's Compare never deletes the body's last paragraph mark (see
/// `compare_deletes_the_mark_of_a_paragraph_deleted_whole`), so the deleted-paragraph halves of
/// upstream's terminal tests are pinned here on a mark tracked as deleted directly: Accept All
/// removes the paragraph, Reject All keeps it.
fn deleted_last(text: &str) -> Session {
    let mut s = Session::new(Document::from_text(text));
    s.doc.revisions.push(wordcraft_doc::Revision::new(RevisionKind::Delete, s.author.clone(), ""));
    let last = wordcraft_doc::Path::top(s.doc.body.len() - 1);
    let p = s.doc.para_mut(StoryRef::Body, &last).unwrap();
    let len = p.len();
    p.format(0, len, &|c| c.del = Some(0)).unwrap();
    p.mark.del = Some(0);
    s
}

#[test]
fn accept_all_removes_a_deleted_last_paragraph_and_reject_all_keeps_it() {
    let mut s = deleted_last("A\nB\nOLD");
    s.run("review.acceptAll", &json!({})).unwrap();
    assert_eq!(s.doc.plain_text(StoryRef::Body), "A\nB");
    assert_eq!(s.doc.body.len(), 2);
    assert_eq!(empty_paras(&s), 0, "accepting a terminal deleted paragraph left an empty paragraph behind");
    let mut s = deleted_last("A\nB\nOLD");
    s.run("review.rejectAll", &json!({})).unwrap();
    assert_eq!(s.doc.plain_text(StoryRef::Body), "A\nB\nOLD");
    assert_eq!(s.doc.body.len(), 3);
}

#[test]
fn resolving_a_selected_last_paragraph_puts_the_caret_before_it() {
    // A selection inside the last paragraph that Reject All (insertion) or Accept All (deletion)
    // removes ends as a caret at the end of the paragraph before it (#8500).
    let mut inserted = Session::new(Document::from_text("A\nKeep this"));
    inserted.run("review.compare", &json!({"text": "A\nKeep this\nNEW"})).unwrap();
    for (mut s, cmd) in [(inserted, "review.rejectAll"), (deleted_last("A\nKeep this\nOLD"), "review.acceptAll")] {
        s.sel = Selection { anchor: Pos::body(2, 0), focus: Pos::body(2, 3) };
        s.run(cmd, &json!({})).unwrap();
        assert_eq!(s.doc.plain_text(StoryRef::Body), "A\nKeep this", "{cmd}");
        assert_eq!(s.sel, Selection::caret(Pos::body(1, "Keep this".len())), "{cmd}");
        s.run("text.insert", &json!({"text": "Z"})).unwrap();
        assert_eq!(s.doc.plain_text(StoryRef::Body), "A\nKeep thisZ", "{cmd}");
    }
}

/// Upstream's version of the test above, with a deleted paragraph earlier in the document too:
/// the caret stays at the end of the kept paragraph after that one is removed (#8913). The
/// deleted-paragraph halves track the paragraphs directly, as `deleted_last` does.
#[test]
fn resolving_a_selected_terminal_paragraph_puts_the_caret_before_it() {
    let keep = "A\nKeep this";
    // Both endpoints of the removed paragraph go to the preceding paragraph's end (#8500),
    // even if removing another paragraph subsequently shifts that paragraph up (#8913).
    for (changed, last) in [("A\nKeep this\nNEW", 2), ("A\nEarlier\nKeep this\nNEW", 3)] {
        for (orig, revised, cmd) in [(keep, changed, "review.rejectAll"), (changed, keep, "review.acceptAll")] {
            let mut s = Session::new(Document::from_text(orig));
            if cmd == "review.acceptAll" {
                // This branch's Compare never deletes the body's last paragraph mark (see
                // `deleted_last`): the paragraphs Compare would delete are tracked directly.
                s.doc.revisions.push(wordcraft_doc::Revision::new(RevisionKind::Delete, s.author.clone(), ""));
                for i in (1..last).filter(|i| *i != last - 1).chain([last]) {
                    let p = s.doc.para_mut(StoryRef::Body, &wordcraft_doc::Path::top(i)).unwrap();
                    let len = p.len();
                    p.format(0, len, &|c| c.del = Some(0)).unwrap();
                    p.mark.del = Some(0);
                }
            } else {
                s.run("review.compare", &json!({"text": revised})).unwrap();
            }
            s.run("select.range", &json!({"anchor": Pos::body(last, 0), "focus": Pos::body(last, 3)})).unwrap();
            s.run(cmd, &json!({})).unwrap();
            assert_eq!(s.doc.plain_text(StoryRef::Body), keep, "{cmd}, last block {last}");
            assert_eq!(s.sel, Selection::caret(Pos::body(1, "Keep this".len())), "{cmd}, last block {last}");
            s.run("text.insert", &json!({"text": "Z"})).unwrap();
            assert_eq!(s.doc.plain_text(StoryRef::Body), "A\nKeep thisZ", "{cmd}, last block {last}");
        }
    }
}
