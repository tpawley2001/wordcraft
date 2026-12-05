use super::*;

/// #3300: Replace All, as in Word, replaces in the main text, headers, footers, footnotes,
/// endnotes and text boxes, wherever the caret is. Comments keep their words.
#[test]
fn replace_all_replaces_in_every_story() {
    use wordcraft_doc::{CharProps, Paragraph, PartKind, StoryRef, para_block};
    let story_text = |t: &Session, story: StoryRef| {
        let first = wordcraft_doc::Pos::new(story, wordcraft_doc::Path::top(0), 0);
        if story == StoryRef::Body { t.doc.plain_text(story) } else { t.doc.para_at(&first).map(|p| p.text.clone()).unwrap_or_default() }
    };
    let build = || {
        let mut t = s();
        run(&mut t, "document.setText", json!({"text": "Body: [NAME] and [NAME]."}));
        // A text box the body shows (one nothing shows is pruned with the next command).
        let boxed = run(&mut t, "insert.textBox", json!({"text": "Text box: [NAME]"}))["story"].as_u64().unwrap() as u32;
        run(&mut t, "caret.docStart", json!({}));
        let header = run(&mut t, "insert.header", json!({"text": "Header: [NAME]"}))["story"].as_u64().unwrap() as u32;
        let footer = run(&mut t, "insert.footer", json!({"text": "Footer: [NAME]"}))["story"].as_u64().unwrap() as u32;
        run(&mut t, "caret.docStart", json!({}));
        let footnote = run(&mut t, "references.footnote", json!({"text": "Footnote: [NAME]"}))["id"].as_u64().unwrap() as u32;
        run(&mut t, "caret.docStart", json!({}));
        let endnote = run(&mut t, "references.endnote", json!({"text": "Endnote: [NAME]"}))["id"].as_u64().unwrap() as u32;
        run(&mut t, "caret.docStart", json!({}));
        let comment = t.doc.add_part(PartKind::Comment, vec![para_block(Paragraph::with_text("Comment: [NAME]", CharProps::default()))]);
        let ids = [header, footer, footnote, endnote, boxed, comment];
        (t, ids)
    };
    let (mut t, ids) = build();
    let r = run(&mut t, "edit.replaceAll", json!({"text": "[NAME]", "with": "Jane"}));
    assert_eq!(r["replaced"], 7, "{r}");
    assert_eq!(story_text(&t, StoryRef::Body).replace(wordcraft_doc::para::OBJ, ""), "Body: Jane and Jane.");
    let texts: Vec<String> = ids.iter().map(|id| story_text(&t, StoryRef::Part(*id)).replace(wordcraft_doc::para::OBJ, "")).collect();
    assert_eq!(texts, ["Header: Jane", "Footer: Jane", " Footnote: Jane", " Endnote: Jane", "Text box: Jane", "Comment: [NAME]"]);
    // One undo step brings every story back.
    run(&mut t, "edit.undo", json!({}));
    assert_eq!(story_text(&t, StoryRef::Body).replace(wordcraft_doc::para::OBJ, ""), "Body: [NAME] and [NAME].");
    assert_eq!(story_text(&t, StoryRef::Part(ids[0])), "Header: [NAME]");
    assert_eq!(story_text(&t, StoryRef::Part(ids[2])).replace(wordcraft_doc::para::OBJ, ""), " Footnote: [NAME]");
    // From the caret in a footnote the body is replaced too.
    let (mut t, ids) = build();
    t.sel = crate::session::Selection::caret(wordcraft_doc::Pos::new(StoryRef::Part(ids[2]), wordcraft_doc::Path::top(0), 0));
    let r = run(&mut t, "edit.replaceAll", json!({"text": "[NAME]", "with": "Jane"}));
    assert_eq!(r["replaced"], 7, "{r}");
    assert_eq!(story_text(&t, StoryRef::Body).replace(wordcraft_doc::para::OBJ, ""), "Body: Jane and Jane.");
    // Under Track Changes the replacements are revisions in every story, and nothing breaks.
    let (mut t, ids) = build();
    run(&mut t, "review.trackChanges", json!({"enabled": true}));
    let r = run(&mut t, "edit.replaceAll", json!({"text": "[NAME]", "with": "Jane"}));
    assert_eq!(r["replaced"], 7, "{r}");
    assert!(story_text(&t, StoryRef::Part(ids[0])).contains("Jane"));
}

/// #9064: Replace All skips stories nothing shows any more (a removed header, a footnote whose
/// reference was deleted without tracking) and does not count them.
#[test]
fn replace_all_skips_removed_header_and_deleted_footnote_stories() {
    use wordcraft_doc::StoryRef;
    let mut t = s();
    run(&mut t, "document.setText", json!({"text": "Body."}));
    let header = run(&mut t, "insert.header", json!({"text": "Header [NAME]"}))["story"].as_u64().unwrap() as u32;
    run(&mut t, "insert.removeHeader", json!({}));
    run(&mut t, "caret.docStart", json!({}));
    let footnote = run(&mut t, "references.footnote", json!({"text": "Footnote [NAME]"}))["id"].as_u64().unwrap() as u32;
    // Delete the footnote reference from the body without Track Changes, leaving the part behind.
    t.doc.delete_range(&Pos::body(0, 0), &Pos::body(0, 1)).unwrap();
    t.sel = crate::session::Selection::caret(Pos::body(0, 0));

    let r = run(&mut t, "edit.replaceAll", json!({"text": "[NAME]", "with": "Jane"}));
    assert_eq!(r["replaced"], 0, "{r}");
    assert_eq!(t.status, "All done. We made 0 replacements.");
    for id in [header, footnote] {
        let first = Pos::new(StoryRef::Part(id), wordcraft_doc::Path::top(0), 0);
        assert!(t.doc.para_at(&first).unwrap().text.contains("[NAME]"));
    }

    // A match in a shown story still replaces, without touching or counting the hidden ones.
    run(&mut t, "document.setText", json!({"text": "Body [NAME]."}));
    let r = run(&mut t, "edit.replaceAll", json!({"text": "[NAME]", "with": "Jane"}));
    assert_eq!(r["replaced"], 1, "{r}");
    assert_eq!(t.doc.plain_text(StoryRef::Body), "Body Jane.");
    for id in [header, footnote] {
        let first = Pos::new(StoryRef::Part(id), wordcraft_doc::Path::top(0), 0);
        assert!(t.doc.para_at(&first).unwrap().text.contains("[NAME]"));
    }
}

/// #9063: With Track Changes on, Replace All must not leave the caret in another story (e.g. a
/// header or footnote) when the caret's original story had no match.
#[test]
fn replace_all_with_track_changes_keeps_caret_when_original_story_has_no_match() {
    use wordcraft_doc::StoryRef;
    let mut t = s();
    run(&mut t, "document.setText", json!({"text": "Main text only."}));
    // A header a section shows (a part no section uses is skipped here, see the test above).
    let header_id = run(&mut t, "insert.header", json!({"text": "Header: [NAME]"}))["story"].as_u64().unwrap() as u32;
    run(&mut t, "insert.closeHeader", json!({}));
    run(&mut t, "caret.docStart", json!({}));
    let before = t.sel.clone();
    assert_eq!(before.focus.story, StoryRef::Body);

    run(&mut t, "review.trackChanges", json!({"enabled": true}));
    let r = run(&mut t, "edit.replaceAll", json!({"text": "[NAME]", "with": "Jane"}));
    assert_eq!(r["replaced"], 1, "{r}");
    assert_eq!(t.sel, before);
    assert!(!t.in_header_footer());
    assert!(
        t.doc.para_at(&wordcraft_doc::Pos::new(StoryRef::Part(header_id), wordcraft_doc::Path::top(0), 0)).is_some_and(|p| p.text.contains("Jane"))
    );
}
