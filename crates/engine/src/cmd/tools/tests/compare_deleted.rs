//! Compare and Track Changes: a deleted text box's text is saved as deleted text, and a
//! paragraph deleted whole loses its mark (storytold/wordcraft#6087).

use super::*;

/// The saved `word/document.xml` of `doc`.
fn document_xml(doc: &Document) -> String {
    let bytes = wordcraft_docx::write(doc).unwrap();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    std::io::Read::read_to_string(&mut z.by_name("word/document.xml").unwrap(), &mut xml).unwrap();
    xml
}

/// The text of every `tag` element of `xml` (`w:t`, `w:delText`), and whether each sits inside a
/// run-level `w:del` (not the empty `w:del` of a deleted paragraph mark), in order.
fn leaf_texts(xml: &str, tag: &str) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut rest = xml;
    while let Some(i) = rest.find('<') {
        rest = &rest[i..];
        let end = rest.find('>').unwrap();
        let t = &rest[..=end];
        rest = &rest[end + 1..];
        let closing = t.starts_with("</");
        let body = if closing { &t[2..] } else { &t[1..] };
        let name = body.split(|c: char| c.is_whitespace() || c == '>' || c == '/').next().unwrap();
        let empty = t.ends_with("/>");
        if name == "w:del" && !empty {
            if closing {
                depth -= 1;
            } else {
                depth += 1;
            }
        } else if name == tag && !closing && !empty {
            let close = rest.find(&format!("</{tag}>")).unwrap();
            out.push((rest[..close].to_string(), depth > 0));
        }
    }
    out
}

/// Text written as `w:t` inside a run-level `w:del`: deleted text must be `w:delText` instead.
fn plain_text_in_deletions(xml: &str) -> String {
    leaf_texts(xml, "w:t").into_iter().filter(|(_, del)| *del).map(|(t, _)| t).collect()
}

/// A text box whose anchor Compare deletes is written deleted too: its text in `w:delText`, never
/// `w:t` inside the anchor's `w:del` (#5924: most deleted text of some results was unreadable as
/// deleted text). The revised document's new box is inserted text, `w:t`.
#[test]
fn compare_saves_a_deleted_text_box_as_deleted_text() {
    let mut s = Session::new(Document::from_text("Body one.\nKeep."));
    s.run("caret.set", &json!({"pos": Pos::body(0, "Body one.".len())})).unwrap();
    s.run("insert.textBox", &json!({"text": "Alpha boxword gamma."})).unwrap();
    s.run("review.compare", &json!({"text": "Totally new first.\nKeep."})).unwrap();
    let xml = document_xml(&s.doc);
    assert_eq!(plain_text_in_deletions(&xml), "", "{xml}");
    let deleted: String = leaf_texts(&xml, "w:delText").into_iter().map(|(t, _)| t).collect();
    assert!(deleted.contains("Alpha boxword gamma."), "the box's text is not deleted text: {deleted:?}");
    assert!(deleted.contains("Body "), "{deleted:?}");
    // The box's runs carry their own deletion, inside the box.
    let txbx = &xml[xml.find("<w:txbxContent>").unwrap()..xml.find("</w:txbxContent>").unwrap()];
    assert!(txbx.contains("<w:del ") && txbx.contains("gamma.</w:delText>"), "{txbx}");
    // The document itself is unchanged: the box's story isn't marked, only written so.
    let id = *s.doc.parts.keys().find(|id| s.doc.plain_text(StoryRef::Part(**id)) == "Alpha boxword gamma.").unwrap();
    let story = s.doc.parts[&id].blocks[0].as_para().unwrap();
    assert!(story.runs.iter().all(|r| r.props.del.is_none()));
}

/// A paragraph Compare deletes whole loses its mark too (a `w:del` in the mark's `w:rPr`), so
/// accepting removes the paragraph instead of leaving an empty one. The body's last mark stays.
#[test]
fn compare_deletes_the_mark_of_a_paragraph_deleted_whole() {
    let mut s = Session::new(Document::from_text("Keep one.\nGone para.\nKeep two."));
    s.run("review.compare", &json!({"text": "Keep one.\nKeep two."})).unwrap();
    let marks: Vec<bool> = s.doc.body.iter().map(|b| b.as_para().unwrap().mark.del.is_some()).collect();
    assert_eq!(marks, [false, true, false]);
    let xml = document_xml(&s.doc);
    assert!(xml.contains("<w:rPr><w:del "), "no deleted paragraph mark: {xml}");
    assert_eq!(plain_text_in_deletions(&xml), "", "{xml}");
    let deleted: String = leaf_texts(&xml, "w:delText").into_iter().map(|(t, _)| t).collect();
    assert_eq!(deleted, "Gone para.");
    // Read back, the mark is still deleted.
    let back = wordcraft_docx::read(&wordcraft_docx::write(&s.doc).unwrap()).unwrap();
    assert!(back.body[1].as_para().unwrap().mark.del.is_some());
    let mut accepted = Session::new(s.doc.clone());
    accepted.run("review.acceptAll", &json!({})).unwrap();
    assert_eq!(accepted.doc.body.len(), 2, "accepting left the deleted paragraph behind");
    assert_eq!(accepted.doc.plain_text(StoryRef::Body), "Keep one.\nKeep two.");
    s.run("review.rejectAll", &json!({})).unwrap();
    assert_eq!(s.doc.plain_text(StoryRef::Body), "Keep one.\nGone para.\nKeep two.");

    // The last paragraph deleted whole: its text is deleted, its mark (the body's last) is not.
    let mut s = Session::new(Document::from_text("Keep.\nGone at the end."));
    s.run("review.compare", &json!({"text": "Keep."})).unwrap();
    let last = s.doc.body.last().unwrap().as_para().unwrap();
    assert!(last.runs.iter().all(|r| r.props.del.is_some()));
    assert_eq!(last.mark.del, None);
}

/// A paragraph whose mark carries a section break is deleted whole by Compare: its text is
/// tracked as deleted, but its mark stays untracked, so accepting the deletion leaves the
/// (now empty) paragraph — and its section break — in place instead of removing the break.
#[test]
fn compare_deleted_whole_keeps_a_section_break_paragraphs_mark_untracked() {
    let mut doc = Document::from_text("First section text.\nSecond section text.\nTail.");
    if let Some(Block::Para(p)) = doc.body.get_mut(0).map(Arc::make_mut) {
        p.section = Some(Box::new(wordcraft_doc::SectionProps::default()));
    }
    assert_eq!(doc.sections().len(), 2);
    let mut s = Session::new(doc);
    s.run("review.compare", &json!({"text": "Second section text.\nTail."})).unwrap();
    let gone = s.doc.body[0].as_para().unwrap();
    assert!(gone.runs.iter().all(|r| r.props.del.is_some()), "the deleted text is tracked");
    assert_eq!(gone.mark.del, None, "a section break's mark must stay untracked");
    s.run("review.acceptAll", &json!({})).unwrap();
    assert_eq!(s.doc.sections().len(), 2, "accepting the deletion removed the section break");
    assert_eq!(s.doc.plain_text(StoryRef::Body), "\nSecond section text.\nTail.");
}

/// Text moved away keeps `w:t` (in `w:moveFrom`, §17.13.5.22), and so does the text box of an
/// anchor moved with it: only deletions are written as `w:delText`.
#[test]
fn moved_away_text_and_its_text_box_keep_plain_text() {
    let mut s = Session::new(Document::from_text("Moved words.\nMoved words."));
    s.run("caret.set", &json!({"pos": Pos::body(0, "Moved words.".len())})).unwrap();
    s.run("insert.textBox", &json!({"text": "Boxed movetext."})).unwrap();
    let rev = |kind| wordcraft_doc::Revision { kind, author: "Ana".into(), date: String::new(), move_name: Some("move1".into()), date_utc: None };
    s.doc.revisions.push(rev(RevisionKind::Delete));
    let from = (s.doc.revisions.len() - 1) as u32;
    s.doc.revisions.push(rev(RevisionKind::Insert));
    let to = (s.doc.revisions.len() - 1) as u32;
    for (i, del, ins) in [(0usize, Some(from), None), (1, None, Some(to))] {
        let Block::Para(p) = Arc::make_mut(&mut s.doc.body[i]) else { panic!("not a paragraph") };
        let len = p.len();
        p.format(0, len, &|c| (c.del, c.ins) = (del, ins)).unwrap();
    }
    let xml = document_xml(&s.doc);
    assert!(xml.contains("<w:moveFrom "), "{xml}");
    assert!(leaf_texts(&xml, "w:delText").is_empty(), "moved text written as deleted: {xml}");
    let plain: String = leaf_texts(&xml, "w:t").into_iter().map(|(t, _)| t).collect();
    assert!(plain.contains("Moved words.") && plain.contains("Boxed movetext."), "{plain:?}");
}
