use super::properties::{new_property_value, text_result};
use super::*;

#[test]
fn a_toc_title_is_capped() {
    let mut s = Session::new(wordcraft_doc::Document::new());
    let before = s.doc.body.len();
    let long = "x".repeat(super::toc::MAX_TOC_TITLE + 1);
    let r = s.run("references.toc", &json!({"title": long}));
    assert!(matches!(r, Err(crate::CmdError::Params(_))), "{r:?}");
    assert_eq!(s.doc.body.len(), before, "a rejected title changes nothing");
    let at_cap = "x".repeat(super::toc::MAX_TOC_TITLE);
    s.run("references.toc", &json!({"title": at_cap})).unwrap();
}

fn fields(s: &Session) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for path in s.doc.para_paths(StoryRef::Body) {
        for o in &s.doc.para(StoryRef::Body, &path).unwrap().objects {
            if let InlineObject::Field { instr, result, .. } = o {
                out.push((instr.clone(), result.clone()));
            }
        }
    }
    out
}

/// #775: body STYLEREF fields show the nearest paragraph of the style before them.
#[test]
fn body_styleref_finds_the_heading_before_it() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("Intro\nChapter One\ntext here\nChapter Two\nend"));
    for t in ["Chapter One", "Chapter Two"] {
        s.run("select.text", &json!({"text": t})).unwrap();
        s.run("styles.apply", &json!({"style": "Heading 1"})).unwrap();
    }
    s.run("select.text", &json!({"text": "text here"})).unwrap();
    s.run("caret.end", &json!({})).unwrap();
    s.run("insert.field", &json!({"instr": r#"STYLEREF "Heading 1" \* MERGEFORMAT"#})).unwrap();
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("insert.field", &json!({"instr": "STYLEREF 1 \\p"})).unwrap();
    s.run("caret.docStart", &json!({})).unwrap();
    s.run("insert.field", &json!({"instr": "STYLEREF \"Heading 1\" \\p"})).unwrap();
    s.run("insert.field", &json!({"instr": "STYLEREF \"No Such Style\""})).unwrap();
    let results: Vec<String> = fields(&s).into_iter().map(|f| f.1).collect();
    assert_eq!(results, ["below", wordcraft_layout::styleref::not_defined("No Such Style").as_str(), "Chapter One", "above"]);
}

/// Body STYLEREF fields take `\* Upper`, but an error message keeps its capitalization, as in Word.
#[test]
fn body_styleref_error_keeps_its_capitalization() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("Chapter One\ntext here"));
    s.run("select.text", &json!({"text": "Chapter One"})).unwrap();
    s.run("styles.apply", &json!({"style": "Heading 1"})).unwrap();
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("insert.field", &json!({"instr": r#"STYLEREF "No Such Style" \* Upper"#})).unwrap();
    s.run("insert.field", &json!({"instr": r#"STYLEREF "Heading 1" \* Upper"#})).unwrap();
    s.run("references.updateFields", &json!({})).unwrap();
    let results: Vec<String> = fields(&s).into_iter().map(|f| f.1).collect();
    assert_eq!(results, [wordcraft_layout::styleref::not_defined("No Such Style").as_str(), "CHAPTER ONE"]);
}

/// #775: a template's running header `STYLEREF "heading 1"` (a complex field, opened from
/// DOCX) shows each page's chapter, and keeps its code through a save.
#[test]
fn docx_styleref_header_shows_each_page_s_chapter() {
    let ns = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
    let heading = |t: &str, brk: bool| {
        let b = if brk { "<w:pageBreakBefore/>" } else { "" };
        format!(r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/>{b}</w:pPr><w:r><w:t>{t}</w:t></w:r></w:p><w:p><w:r><w:t>Body of {t}.</w:t></w:r></w:p>"#)
    };
    let body = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><w:document {ns}><w:body>{}{}{}<w:sectPr><w:headerReference w:type="default" r:id="rIdH"/></w:sectPr></w:body></w:document>"#,
        heading("Rivers", false),
        heading("Mountains", true),
        heading("Deserts", true)
    );
    let header = format!(
        r#"<w:hdr {ns}><w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> STYLEREF  "heading 1" \* MERGEFORMAT </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>Cached</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p></w:hdr>"#
    );
    let styles = format!(
        r#"<w:styles {ns}><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style><w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/></w:style></w:styles>"#
    );
    let root = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdH" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/><Relationship Id="rIdS" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#;
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, text) in [
        ("_rels/.rels", root),
        ("word/document.xml", body.as_str()),
        ("word/_rels/document.xml.rels", rels),
        ("word/header1.xml", header.as_str()),
        ("word/styles.xml", styles.as_str()),
    ] {
        zw.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut zw, text.as_bytes()).unwrap();
    }
    let bytes = zw.finish().unwrap().into_inner();
    let headers = |s: &mut Session| -> Vec<String> {
        s.layout()
            .pages
            .iter()
            .map(|p| {
                p.header
                    .iter()
                    .filter_map(|it| {
                        if let wordcraft_layout::Placed::Lines { para, .. } = it {
                            Some(para.shown.iter().map(|x| x.1.clone()).collect::<String>())
                        } else {
                            None
                        }
                    })
                    .collect::<String>()
            })
            .collect()
    };
    let mut s = Session::new(crate::io::open_bytes("chapters.docx", &bytes).unwrap());
    assert_eq!(headers(&mut s), ["Rivers", "Mountains", "Deserts"]);
    let saved = crate::io::save_bytes("chapters.docx", &s.doc).unwrap();
    let mut again = Session::new(crate::io::open_bytes("chapters.docx", &saved).unwrap());
    assert_eq!(headers(&mut again), ["Rivers", "Mountains", "Deserts"]);
    let hid = again.doc.last_section.headers.default.unwrap();
    let instr = again.doc.para_paths(StoryRef::Part(hid)).iter().find_map(|p| {
        again.doc.para(StoryRef::Part(hid), p).unwrap().objects.iter().find_map(|o| match o {
            InlineObject::Field { instr, .. } => Some(instr.clone()),
            _ => None,
        })
    });
    assert!(instr.is_some_and(|i| i.contains(r#"STYLEREF  "heading 1""#)));
}

/// #4535: a heading edited under Track Changes gets the entry it reads with the change accepted,
/// not its deleted text as well ("Defined terms and interpretationDefined terms").
#[test]
fn toc_entries_leave_out_tracked_deletions() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("Intro\nDefined terms\nBody"));
    s.run("select.text", &json!({"text": "Defined terms"})).unwrap();
    s.run("styles.apply", &json!({"style": "Heading 1"})).unwrap();
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("references.toc", &json!({})).unwrap();
    s.run("review.trackChanges", &json!({"value": true})).unwrap();
    // The heading comes before the TOC, so it is the first match.
    s.run("select.text", &json!({"text": "Defined terms"})).unwrap();
    s.run("text.insert", &json!({"text": "Defined terms and interpretation"})).unwrap();
    s.run("references.updateToc", &json!({})).unwrap();
    let entries: Vec<String> =
        s.doc.body.iter().filter_map(|b| b.as_para()).filter(|p| p.props.style.as_deref() == Some("TOC1")).map(|p| p.plain_text()).collect();
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert!(entries[0].starts_with("Defined terms and interpretation\t") && !entries[0].contains("interpretationDefined"), "{entries:?}");
}

/// #4535: a numbered heading deleted as a whole (text and paragraph mark) under Track Changes gets
/// no entry and takes no number, so the next heading's entry is numbered as it is once accepted.
#[test]
fn toc_skips_a_heading_deleted_as_a_whole() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("Intro\nGone\nNext\nBody"));
    for t in ["Gone", "Next"] {
        s.run("select.text", &json!({"text": t})).unwrap();
        s.run("styles.apply", &json!({"style": "Heading 1"})).unwrap();
    }
    let num = std::sync::Arc::make_mut(&mut s.doc.numbering).add_list(wordcraft_doc::ListKind::Numbered);
    for b in s.doc.body.iter_mut() {
        if let wordcraft_doc::Block::Para(p) = std::sync::Arc::make_mut(b)
            && p.props.style.as_deref() == Some("Heading1")
        {
            p.props.numbering = Some(wordcraft_doc::props::NumRef { num, level: 0 });
        }
    }
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("references.toc", &json!({})).unwrap();
    s.run("review.trackChanges", &json!({"value": true})).unwrap();
    s.run("select.range", &json!({"anchor": {"block": 1, "off": 0}, "focus": {"block": 2, "off": 0}})).unwrap();
    s.run("text.delete", &json!({})).unwrap();
    let gone = s.doc.body[1].as_para().unwrap();
    assert!(gone.mark.del.is_some() && gone.final_text().is_empty(), "the heading is tracked-deleted as a whole");
    s.run("references.updateToc", &json!({})).unwrap();
    let entries: Vec<String> =
        s.doc.body.iter().filter_map(|b| b.as_para()).filter(|p| p.props.style.as_deref() == Some("TOC1")).map(|p| p.plain_text()).collect();
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert!(entries[0].starts_with("1.\tNext\t"), "{entries:?}");
}

/// #4535: a TC field in tracked-deleted text adds no entry (`\f`), whether its heading is deleted
/// as a whole or only the field's run is.
#[test]
fn toc_skips_tc_fields_in_tracked_deletions() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("Intro\nGone\nKept\nBody"));
    s.run("select.text", &json!({"text": "Gone"})).unwrap();
    s.run("styles.apply", &json!({"style": "Heading 1"})).unwrap();
    for (t, entry) in [("Gone", "Alpha mark"), ("Kept", "Beta mark")] {
        s.run("select.text", &json!({"text": t})).unwrap();
        s.run("caret.end", &json!({})).unwrap();
        s.run("insert.field", &json!({"instr": format!("TC \"{entry}\" \\l 1")})).unwrap();
    }
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("references.toc", &json!({"tcFields": true})).unwrap();
    let entries = |s: &Session| -> Vec<String> {
        s.doc.body.iter().filter_map(|b| b.as_para()).filter(|p| p.props.style.as_deref() == Some("TOC1")).map(|p| p.plain_text()).collect()
    };
    let before = entries(&s);
    assert!(before.iter().any(|e| e.contains("Alpha mark")) && before.iter().any(|e| e.contains("Beta mark")), "{before:?}");
    s.run("review.trackChanges", &json!({"value": true})).unwrap();
    // The heading with its TC field and paragraph mark, then only the field in "Kept".
    s.run("select.range", &json!({"anchor": {"block": 1, "off": 0}, "focus": {"block": 2, "off": 0}})).unwrap();
    s.run("text.delete", &json!({})).unwrap();
    // The TOC bookmarked the paragraph, so the TC field is not its first object.
    let field = s.doc.body[2].as_para().unwrap().objects_with_offsets().find(|(_, o)| matches!(o, InlineObject::Field { .. })).unwrap().0;
    let end = field + wordcraft_doc::para::OBJ.len_utf8();
    s.run("select.range", &json!({"anchor": {"block": 2, "off": field}, "focus": {"block": 2, "off": end}})).unwrap();
    s.run("text.delete", &json!({})).unwrap();
    assert!(s.doc.body[2].as_para().unwrap().deleted_ranges().iter().any(|r| r.contains(&field)), "the field's run is tracked-deleted");
    s.run("references.updateToc", &json!({})).unwrap();
    let after = entries(&s);
    assert!(!after.iter().any(|e| e.contains("Alpha mark") || e.contains("Beta mark")), "{after:?}");
}

/// #402: Custom Table of Contents settings become TOC switches, and updating honours them:
/// levels (`\o`), a style with a level (`\t`), no hyperlinks, page numbers after a space
/// (`\p`), or none at all (`\n`).
#[test]
fn toc_switches_shape_the_entries() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("Intro\nPart\nDeep\nNote"));
    for (text, style) in [("Intro", "Heading 1"), ("Part", "Heading 2"), ("Deep", "Heading 3"), ("Note", "Quote")] {
        s.run("select.text", &json!({"text": text})).unwrap();
        s.run("styles.apply", &json!({"style": style})).unwrap();
    }
    s.run("caret.docStart", &json!({})).unwrap();
    s.run("references.toc", &json!({"levels": 2, "hyperlinks": false, "rightAlign": false, "styleLevels": {"Quote": 2}})).unwrap();
    assert_eq!(fields(&s)[0].0, "TOC \\o \"1-2\" \\z \\u \\p \" \" \\t \"Quote,2\"");
    let entries: Vec<(String, String)> = s
        .doc
        .body
        .iter()
        .filter_map(|b| b.as_para())
        .filter(|p| p.props.style.as_deref().is_some_and(|st| st.starts_with("TOC") && st != "TOCHeading"))
        .map(|p| (p.props.style.clone().unwrap(), p.plain_text()))
        .collect();
    assert_eq!(entries, [("TOC1", "Intro 1"), ("TOC2", "Part 1"), ("TOC2", "Note 1")].map(|(a, b)| (a.to_string(), b.to_string())));
    assert!(s.doc.bookmarks().is_empty(), "no hyperlinks, no _Toc bookmarks");
    // Settings again replace the table in place; hyperlinks bookmark the headings.
    s.run("references.toc", &json!({"levels": 3, "pageNumbers": false})).unwrap();
    assert_eq!(s.doc.plain_text(StoryRef::Body).matches("Contents").count(), 1);
    let toc: Vec<String> =
        s.doc.body.iter().filter_map(|b| b.as_para()).filter(|p| p.props.style.as_deref() == Some("TOC3")).map(|p| p.plain_text()).collect();
    assert_eq!(toc, ["Deep"]);
    let first = s.doc.body.iter().filter_map(|b| b.as_para()).find(|p| p.props.style.as_deref() == Some("TOC1")).unwrap();
    let link = first.runs[0].props.link.clone().unwrap();
    assert!(s.doc.bookmarks().iter().any(|(n, _)| format!("#{n}") == link), "{link}");
}

/// #402: Caption numbering — a custom label above the paragraph, letters, and chapter
/// numbers that restart after each Heading 1 (`STYLEREF 1 \s`, `SEQ … \s 1`).
#[test]
fn caption_numbering_with_chapters() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("One\nPic\nPic two\nTwo\nPic three"));
    for t in ["One", "Two"] {
        s.run("select.text", &json!({"text": t})).unwrap();
        s.run("styles.apply", &json!({"style": "Heading 1"})).unwrap();
    }
    let opts = json!({"label": "Photo Plate", "format": "upperLetter", "chapter": 1, "separator": "."});
    for t in ["Pic three", "Pic two", "Pic"] {
        s.run("select.text", &json!({"text": t})).unwrap();
        let mut v = opts.clone();
        v["position"] = json!("above");
        v["text"] = json!(t);
        s.run("references.caption", &v).unwrap();
    }
    let caps: Vec<String> =
        s.doc.body.iter().filter_map(|b| b.as_para()).filter(|p| p.props.style.as_deref() == Some("Caption")).map(|p| p.plain_text()).collect();
    assert_eq!(caps, ["Photo Plate 1.A: Pic", "Photo Plate 1.B: Pic two", "Photo Plate 2.A: Pic three"]);
    assert!(fields(&s).contains(&("SEQ Photo_Plate \\* ALPHABETIC \\s 1".to_string(), "A".to_string())), "{:?}", fields(&s));
    // The caption sits above its paragraph; excluding the label leaves the number.
    let i = s.doc.body.iter().position(|b| b.as_para().is_some_and(|p| p.plain_text() == "Pic")).unwrap();
    assert_eq!(s.doc.body[i - 1].as_para().unwrap().plain_text(), "Photo Plate 1.A: Pic");
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("references.caption", &json!({"label": "Table", "excludeLabel": true, "format": "ROMAN"})).unwrap();
    assert_eq!(s.doc.body.last().unwrap().as_para().unwrap().plain_text(), "I");
}

#[test]
fn update_fields_ref_and_pageref() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("Bookmark target text here.\nSecond paragraph."));
    s.run("select.text", &json!({"text": "Bookmark target text"})).unwrap();
    s.run("insert.bookmark", &json!({"name": "TargetMark"})).unwrap();
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("insert.field", &json!({"instr": "REF \"TargetMark\" \\h", "result": "old"})).unwrap();
    s.run("insert.field", &json!({"instr": "REF TargetMark\\h", "result": "old"})).unwrap();
    s.run("insert.field", &json!({"instr": "PAGEREF \"TargetMark\" \\* Roman", "result": "0"})).unwrap();
    s.run("insert.field", &json!({"instr": "PAGEREF TargetMark \\p", "result": "above"})).unwrap();
    s.run("insert.field", &json!({"instr": "REF TargetMark \\p", "result": "above"})).unwrap();

    update_fields(&mut s).unwrap();

    let res: Vec<(String, String)> = fields(&s);
    assert_eq!(res[0], ("REF \"TargetMark\" \\h".into(), "Bookmark target text".into()));
    assert_eq!(res[1], ("REF TargetMark\\h".into(), "Bookmark target text".into()));
    assert_eq!(res[2], ("PAGEREF \"TargetMark\" \\* Roman".into(), "I".into()));
    assert_eq!(res[3], ("PAGEREF TargetMark \\p".into(), "above".into()));
    assert_eq!(res[4], ("REF TargetMark \\p".into(), "above".into()));
}

/// Update Field keeps Above/below (`\\p`) as "above" or "below" for REF and NOTEREF, and NOTEREF
/// shows the note's number as it is now (ECMA-376 §17.16.5.40, §17.16.5.51).
#[test]
fn update_fields_above_below_and_noteref() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("Lead\nAlpha\nbm text"));
    let caret = |s: &mut Session, block: usize, off: usize| {
        s.run("caret.set", &json!({"pos": {"block": block, "off": off}})).unwrap();
    };
    caret(&mut s, 1, 5);
    s.run("references.footnote", &json!({"text": "Note one"})).unwrap();
    s.run("select.range", &json!({"anchor": {"block": 2, "off": 0}, "focus": {"block": 2, "off": 7}})).unwrap();
    s.run("insert.bookmark", &json!({"name": "bm"})).unwrap();
    caret(&mut s, 0, 4);
    s.run("insert.crossReference", &json!({"to": "bookmark", "target": "bm", "show": "aboveBelow"})).unwrap();
    s.run("insert.crossReference", &json!({"to": "footnote", "target": "1", "show": "aboveBelow"})).unwrap();
    s.run("insert.crossReference", &json!({"to": "footnote", "target": "1", "show": "number"})).unwrap();
    // A new footnote before the first renumbers it.
    caret(&mut s, 0, 0);
    s.run("references.footnote", &json!({"text": "Earlier"})).unwrap();
    caret(&mut s, 0, 0);
    update_fields(&mut s).unwrap();
    let res: Vec<String> = fields(&s).into_iter().map(|(_, r)| r).collect();
    assert_eq!(res, ["below", "below", "2"]);
}

/// #3620: textual REF updates must not enumerate all bookmarks for every field.
#[test]
fn update_fields_ref_many_bookmarks_is_not_quadratic() {
    let n = 8_000;
    let mut doc = wordcraft_doc::Document::new();
    doc.body.clear();
    for i in 0..n {
        let name = format!("Target{i}");
        let mut p = Paragraph::new();
        p.insert_text(0, &format!("Original target {i}"), &CharProps::default()).unwrap();
        p.insert_object(0, InlineObject::BookmarkStart { name: name.clone() }, &CharProps::default()).unwrap();
        p.insert_object(p.len(), InlineObject::BookmarkEnd { name }, &CharProps::default()).unwrap();
        doc.body.push(Block::Para(p).into());
    }
    for i in 0..n {
        let mut p = Paragraph::default();
        p.insert_object(
            0,
            InlineObject::Field {
                instr: format!("REF Target{i}"),
                result: "stale".into(),
                locked: false,
                dirty: true,
                code: false,
                form: String::new(),
                code_paras: None,
            },
            &CharProps::default(),
        )
        .unwrap();
        doc.body.push(Block::Para(p).into());
    }
    let mut s = Session::new(doc);
    let start = std::time::Instant::now();
    update_fields(&mut s).unwrap();
    let elapsed = start.elapsed();
    let got = fields(&s);
    assert_eq!(got.len(), n);
    for (i, (_, text)) in got.iter().enumerate() {
        assert_eq!(text, &format!("Original target {i}"));
    }
    // Ample headroom for ordinary CI, while guarding the repeated whole-body scan.
    assert!(elapsed.as_secs_f32() < 20.0, "8,000 textual REF updates took {elapsed:?}");
}

/// #3620: many short targets in one paragraph must not copy or scan that paragraph per REF.
#[test]
fn update_fields_ref_dense_targets_is_not_quadratic() {
    let document = |n: usize| {
        let mut targets = Paragraph::new();
        let mut refs = Paragraph::new();
        for i in 0..n {
            let name = format!("Target{i:05}");
            targets.text.push(wordcraft_doc::para::OBJ);
            targets.text.push_str(&format!("  α{i:05}Ω  "));
            targets.text.push(wordcraft_doc::para::OBJ);
            targets.objects.push(InlineObject::BookmarkStart { name: name.clone() });
            targets.objects.push(InlineObject::BookmarkEnd { name: name.clone() });
            refs.text.push(wordcraft_doc::para::OBJ);
            refs.objects.push(InlineObject::Field {
                instr: format!("REF {name}"),
                result: "stale".into(),
                locked: false,
                dirty: true,
                code: false,
                form: String::new(),
                code_paras: None,
            });
        }
        for p in [&mut targets, &mut refs] {
            p.runs = vec![wordcraft_doc::para::Run { len: p.len(), props: CharProps::default() }];
        }
        let mut d = wordcraft_doc::Document::new();
        d.body = vec![Block::Para(targets).into(), Block::Para(refs).into()];
        Session::new(d)
    };
    let cpu = || std::fs::read_to_string("/proc/thread-self/schedstat").ok()?.split_whitespace().next()?.parse::<u64>().ok();
    let measure = |n| {
        let mut s = document(n);
        // Page lookup is shared with PAGEREF and is outside the changed range-reading work.
        s.layout();
        let before = cpu();
        update_fields(&mut s).unwrap();
        let after = cpu();
        let got = fields(&s);
        assert_eq!(got.len(), n);
        for (i, (_, text)) in got.iter().enumerate() {
            assert_eq!(text, &format!("α{i:05}Ω"));
        }
        match (before, after) {
            (Some(a), Some(b)) if b > a => Some((b - a) as f64 * 1e-9),
            _ => None,
        }
    };
    let (small, big) = (measure(2_000), measure(16_000));
    let (Some(a), Some(b)) = (small, big) else {
        eprintln!("Dense REF targets: CPU counter unavailable; semantic checks passed, timing assertion skipped");
        return;
    };
    eprintln!("Dense REF targets: small={a:.9}s big={b:.9}s ratio={:.2}", b / a);
    assert!(b < a * 24.0 + 0.005, "8x dense targets must not take quadratic lookup work: {a:.9}s -> {b:.9}s");
}

/// The index stores positions, not text: later paragraphs still see earlier result writes.
#[test]
fn update_fields_ref_first_bookmark_and_live_results() {
    let field = |instr: &str, result: &str| InlineObject::Field {
        instr: instr.into(),
        result: result.into(),
        locked: false,
        dirty: true,
        code: false,
        form: String::new(),
        code_paras: None,
    };
    let para = |objects: Vec<InlineObject>| {
        let mut p = Paragraph::default();
        for o in objects {
            p.insert_object(p.len(), o, &CharProps::default()).unwrap();
        }
        Block::Para(p).into()
    };
    let mut doc = wordcraft_doc::Document::new();
    doc.core.title = "Fresh title".into();
    doc.body = vec![
        para(vec![field("REF Target", "stale")]),
        para(vec![
            InlineObject::BookmarkStart { name: "Target".into() },
            field("TITLE", "Old title"),
            InlineObject::BookmarkEnd { name: "Target".into() },
        ]),
        para(vec![field(r"REF Target \* Upper", "stale"), field("REF Missing", "keep missing"), field(r"REF Target \p", "above")]),
        para(vec![
            InlineObject::BookmarkStart { name: "Target".into() },
            field("AUTHOR", "Duplicate"),
            InlineObject::BookmarkEnd { name: "Target".into() },
        ]),
    ];
    let mut s = Session::new(doc);
    let before = s.doc.clone();
    let selection = s.sel.clone();
    s.run("references.updateFields", &json!({})).unwrap();
    // A REF to a bookmark that is gone shows Word's error text, not its old result.
    assert_eq!(
        fields(&s).into_iter().map(|(_, r)| r).take(5).collect::<Vec<_>>(),
        ["Old title", "Fresh title", "FRESH TITLE", REFERENCE_NOT_FOUND, "above"]
    );
    assert_eq!(s.sel, selection);
    let updated = s.doc.clone();
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(s.doc, before);
    s.run("edit.redo", &json!({})).unwrap();
    assert_eq!(s.doc, updated);
    // A later call must find bookmarks and field results afresh, without retained cache state.
    s.doc.core.title = "Changed again".into();
    s.run("references.updateFields", &json!({})).unwrap();
    assert_eq!(fields(&s)[0].1, "Fresh title");
    assert_eq!(fields(&s)[2].1, "CHANGED AGAIN");
}

/// A same-named part bookmark cannot displace the body's first target; missing ends keep
/// the existing paragraph-end fallback, including Unicode text and an empty target.
#[test]
fn update_fields_ref_parts_and_unclosed_bookmarks() {
    let mut doc = wordcraft_doc::Document::from_text("  αβ 中 tail  \n");
    let p = doc.para_mut(StoryRef::Body, &Path::top(0)).unwrap();
    p.insert_object(0, InlineObject::BookmarkStart { name: "Body Target".into() }, &CharProps::default()).unwrap();
    let p = doc.para_mut(StoryRef::Body, &Path::top(1)).unwrap();
    p.insert_object(0, InlineObject::BookmarkStart { name: "Empty".into() }, &CharProps::default()).unwrap();
    p.insert_object(p.len(), InlineObject::BookmarkEnd { name: "Empty".into() }, &CharProps::default()).unwrap();
    let mut header = Paragraph::new();
    header.insert_text(0, "Header witness", &CharProps::default()).unwrap();
    header.insert_object(0, InlineObject::BookmarkStart { name: "Body Target".into() }, &CharProps::default()).unwrap();
    for (instr, result, locked) in
        [(r#"REF "Body Target" \h"#, "stale", false), ("REF Empty", "stale", false), ("REF Missing", "keep", false), ("REF Empty", "locked", true)]
    {
        header
            .insert_object(
                header.len(),
                InlineObject::Field {
                    instr: instr.into(),
                    result: result.into(),
                    locked,
                    dirty: true,
                    code: false,
                    form: String::new(),
                    code_paras: None,
                },
                &CharProps::default(),
            )
            .unwrap();
    }
    let id = doc.add_part(PartKind::Header, vec![Block::Para(header).into()]);
    let mut s = Session::new(doc);
    s.sel = Selection::caret(Pos { story: StoryRef::Part(id), path: Path::top(0), off: 0 });
    let body = s.doc.body.clone();
    s.run("references.updateFields", &json!({})).unwrap();
    assert_eq!(s.doc.body, body);
    let p = s.doc.para(StoryRef::Part(id), &Path::top(0)).unwrap();
    let got: Vec<_> = p
        .objects
        .iter()
        .filter_map(|o| match o {
            InlineObject::Field { result, dirty, .. } => Some((result.as_str(), *dirty)),
            _ => None,
        })
        .collect();
    // The REF to a missing bookmark shows Word's error text and is no longer stale.
    assert_eq!(got, [("αβ 中 tail", false), ("", false), (REFERENCE_NOT_FOUND, false), ("locked", true)]);
}

/// A document with a body AUTHOR field and a header holding AUTHOR, NUMWORDS and a locked TITLE,
/// all stale; the author is "Ada".
fn doc_with_header_fields() -> (wordcraft_doc::Document, u32) {
    use wordcraft_doc::{CharProps, Paragraph, PartKind};
    let field = |instr: &str, locked: bool| InlineObject::Field {
        instr: instr.into(),
        result: "stale".into(),
        locked,
        dirty: false,
        code: false,
        form: String::new(),
        code_paras: None,
    };
    let mut doc = wordcraft_doc::Document::from_text("one two three");
    doc.core.creator = "Ada".into();
    let mut p = Paragraph::new();
    for (instr, locked) in [("AUTHOR", false), ("NUMWORDS", false), ("TITLE", true)] {
        let off = p.len();
        p.insert_object(off, field(instr, locked), &CharProps::default()).unwrap();
    }
    let body_path = doc.para_paths(StoryRef::Body).remove(0);
    doc.para_mut(StoryRef::Body, &body_path).unwrap().insert_object(0, field("AUTHOR", false), &CharProps::default()).unwrap();
    let hdr = doc.add_part(PartKind::Header, vec![std::sync::Arc::new(wordcraft_doc::Block::Para(p))]);
    (doc, hdr)
}

fn story_fields(s: &Session, story: StoryRef) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for path in s.doc.para_paths(story) {
        for o in &s.doc.para(story, &path).unwrap().objects {
            if let InlineObject::Field { instr, result, .. } = o {
                out.push((instr.clone(), result.clone()));
            }
        }
    }
    out
}

#[test]
fn update_fields_filename() {
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.path = Some(std::path::PathBuf::from("/docs/my_thesis.docx"));
    s.run("insert.field", &serde_json::json!({"instr": "FILENAME"})).unwrap();
    let fields = story_fields(&s, StoryRef::Body);
    assert_eq!(fields[0], ("FILENAME".into(), "my_thesis.docx".into()));

    s.run("insert.field", &serde_json::json!({"instr": r"FILENAME \p"})).unwrap();
    let fields = story_fields(&s, StoryRef::Body);
    assert_eq!(fields[1], (r"FILENAME \p".into(), "/docs/my_thesis.docx".into()));
}

#[test]
fn update_fields_filename_titled_unsaved() {
    let mut doc = wordcraft_doc::Document::new();
    doc.core.title = "Important Document".into();
    let mut s = Session::new(doc);
    s.run("insert.field", &serde_json::json!({"instr": "FILENAME"})).unwrap();
    let fields = story_fields(&s, StoryRef::Body);
    assert_eq!(fields[0], ("FILENAME".into(), "Document1".into()));

    let l = s.layout();
    let text: String = l.pages[0]
        .items
        .iter()
        .filter_map(|it| {
            if let wordcraft_layout::Placed::Lines { para, .. } = it {
                Some(para.shown.iter().map(|x| x.1.clone()).collect::<String>())
            } else {
                None
            }
        })
        .collect();
    assert!(text.contains("Document1"), "live layout renders Document1: {text}");
    assert!(!text.contains("Important Document"), "live layout must not render title: {text}");

    s.run("references.updateFields", &serde_json::json!({})).unwrap();
    let fields_after = story_fields(&s, StoryRef::Body);
    assert_eq!(fields_after[0], ("FILENAME".into(), "Document1".into()));
}

/// #1706 (Word check): Update Field with the caret in the body leaves a header's fields alone.
#[test]
fn update_fields_in_the_body_leaves_headers_alone() {
    let (doc, hdr) = doc_with_header_fields();
    let mut s = Session::new(doc);
    s.run("references.updateFields", &json!({})).unwrap();
    assert_eq!(story_fields(&s, StoryRef::Body)[0], ("AUTHOR".to_string(), "Ada".to_string()));
    assert!(story_fields(&s, StoryRef::Part(hdr)).iter().all(|(_, r)| r == "stale"), "{:?}", story_fields(&s, StoryRef::Part(hdr)));
}

/// #1706: with the caret in a header (or other part), Update Field refreshes that part's
/// fields, but not locked ones and not the body's.
#[test]
fn update_fields_in_a_header_updates_that_header() {
    let (doc, hdr) = doc_with_header_fields();
    let mut s = Session::new(doc);
    let path = s.doc.para_paths(StoryRef::Part(hdr)).remove(0);
    s.sel = crate::session::Selection::caret(Pos::new(StoryRef::Part(hdr), path, 0));
    s.run("references.updateFields", &json!({})).unwrap();
    let got = story_fields(&s, StoryRef::Part(hdr));
    assert_eq!(got.len(), 3, "{got:?}");
    assert_eq!(got[0].1, "Ada");
    assert_eq!(got[1].1, s.doc.word_count().to_string());
    assert_eq!(got[2].1, "stale", "a locked field stays as it was");
    assert!(story_fields(&s, StoryRef::Body).iter().all(|(_, r)| r == "stale"), "the body is not touched");
}

/// A session whose body reads "one two three" and whose header holds stale fields with
/// these codes, the caret in the header.
fn header_fields_session(doc: wordcraft_doc::Document, instrs: &[&str]) -> (Session, u32) {
    use wordcraft_doc::{CharProps, Paragraph, PartKind};
    let mut p = Paragraph::new();
    for instr in instrs {
        let off = p.len();
        let field = InlineObject::Field {
            instr: (*instr).into(),
            result: "stale".into(),
            locked: false,
            dirty: false,
            code: false,
            form: String::new(),
            code_paras: None,
        };
        p.insert_object(off, field, &CharProps::default()).unwrap();
    }
    let mut doc = doc;
    let hdr = doc.add_part(PartKind::Header, vec![std::sync::Arc::new(wordcraft_doc::Block::Para(p))]);
    let mut s = Session::new(doc);
    let path = s.doc.para_paths(StoryRef::Part(hdr)).remove(0);
    s.sel = crate::session::Selection::caret(Pos::new(StoryRef::Part(hdr), path, 0));
    (s, hdr)
}

/// SUBJECT, KEYWORDS, COMMENTS, LASTSAVEDBY and REVNUM show the document properties, and
/// NUMCHARS counts the body's characters without spaces; the counts take a `\*` format.
#[test]
fn document_information_fields_show_the_properties() {
    let mut doc = wordcraft_doc::Document::from_text("one two three");
    doc.core.subject = "Budget".into();
    doc.core.keywords = "plan; costs".into();
    doc.core.description = "Draft for review".into();
    doc.core.last_modified_by = "Grace".into();
    doc.core.revision = 7;
    let codes = ["SUBJECT", "KEYWORDS", "COMMENTS", "LASTSAVEDBY", "REVNUM", r"REVNUM \* ROMAN", "NUMCHARS", r"NUMWORDS \* roman"];
    let (mut s, hdr) = header_fields_session(doc, &codes);
    s.run("references.updateFields", &json!({})).unwrap();
    let got: Vec<String> = story_fields(&s, StoryRef::Part(hdr)).into_iter().map(|(_, r)| r).collect();
    assert_eq!(got, ["Budget", "plan; costs", "Draft for review", "Grace", "7", "VII", "11", "iii"]);
}

/// SET gives a name a value (and is drawn as nothing); REF shows it, a REF before the SET the value it
/// ends up with (an ODT's variables open as SET and REF).
#[test]
fn set_gives_a_value_that_ref_shows() {
    let doc = wordcraft_doc::Document::from_text("one");
    let codes = [
        r#"SET who "Ada Lovelace""#,
        "REF who",
        r"REF WHO \* Upper",
        "REF later",
        "SET later Bob",
        r#"SET who "Grace""#,
        "REF who",
        "SET",
        "REF nothing",
    ];
    let (mut s, hdr) = header_fields_session(doc, &codes);
    s.run("references.updateFields", &json!({})).unwrap();
    let got: Vec<String> = story_fields(&s, StoryRef::Part(hdr)).into_iter().map(|(_, r)| r).collect();
    assert_eq!([&got[1], &got[2], &got[3], &got[6]], ["Ada Lovelace", "ADA LOVELACE", "Bob", "Grace"]);
}

/// USERNAME and USERINITIALS show the user's name and initials from File › Options (an ODT's
/// `text:author-name` opens as USERNAME); a quoted text after the name is shown instead.
#[test]
fn user_name_fields_show_the_users_name() {
    let doc = wordcraft_doc::Document::from_text("one");
    let codes = ["USERNAME", "USERINITIALS", r"USERNAME \* Upper", r#"USERNAME "Someone Else""#];
    let (mut s, hdr) = header_fields_session(doc, &codes);
    s.author = "Ada Lovelace".into();
    s.initials = String::new();
    s.run("references.updateFields", &json!({})).unwrap();
    let got: Vec<String> = story_fields(&s, StoryRef::Part(hdr)).into_iter().map(|(_, r)| r).collect();
    assert_eq!(got, ["Ada Lovelace", "AL", "ADA LOVELACE", "Someone Else"]);
}

/// #3620: each count field must not walk the entire body again.
#[test]
fn many_document_count_fields_do_not_rescan_the_body() {
    let mut doc = wordcraft_doc::Document::from_text(&"one two three four five six seven eight nine ten\n".repeat(2_000));
    let mut blocks = Vec::new();
    for _ in 0..6_000 {
        let mut p = Paragraph::new();
        p.insert_object(
            0,
            InlineObject::Field {
                instr: "NUMWORDS".into(),
                result: "stale".into(),
                locked: false,
                dirty: true,
                code: false,
                form: String::new(),
                code_paras: None,
            },
            &wordcraft_doc::CharProps::default(),
        )
        .unwrap();
        blocks.push(para_block(p));
    }
    let header = doc.add_part(PartKind::Header, blocks);
    let mut s = Session::new(doc);
    s.sel = Selection::caret(Pos::new(StoryRef::Part(header), Path::top(0), 0));
    super::fields::BODY_RECOUNTS.with(|counts| counts.set((0, 0)));
    update_fields(&mut s).unwrap();
    assert_eq!(super::fields::BODY_RECOUNTS.with(|counts| counts.get()), (1, 0));
    let got = story_fields(&s, StoryRef::Part(header));
    assert_eq!(got.len(), 6_000);
    for (_, result) in got {
        assert_eq!(result, "20000");
    }
    super::fields::BODY_RECOUNTS.with(|counts| counts.set((0, 0)));
    update_fields(&mut s).unwrap();
    assert_eq!(super::fields::BODY_RECOUNTS.with(|counts| counts.get()), (1, 0), "a new update starts a fresh cache");
}

/// #3620: NUMCHARS has a separate, lazy cache. Count its body scans independently
/// of NUMWORDS, without making correctness depend on test-runner scheduling.
#[test]
fn many_document_character_count_fields_do_not_rescan_the_body() {
    let mut doc = wordcraft_doc::Document::from_text(&"one two three four five six seven eight nine ten\n".repeat(20_000));
    let mut blocks = Vec::new();
    for _ in 0..6_000 {
        let mut p = Paragraph::new();
        p.insert_object(
            0,
            InlineObject::Field {
                instr: "NUMCHARS".into(),
                result: "stale".into(),
                locked: false,
                dirty: true,
                code: false,
                form: String::new(),
                code_paras: None,
            },
            &wordcraft_doc::CharProps::default(),
        )
        .unwrap();
        blocks.push(para_block(p));
    }
    let header = doc.add_part(PartKind::Header, blocks);
    let mut s = Session::new(doc);
    s.sel = Selection::caret(Pos::new(StoryRef::Part(header), Path::top(0), 0));
    super::fields::BODY_RECOUNTS.with(|counts| counts.set((0, 0)));
    update_fields(&mut s).unwrap();
    assert_eq!(super::fields::BODY_RECOUNTS.with(|counts| counts.get()), (0, 1));
    let got = story_fields(&s, StoryRef::Part(header));
    assert_eq!(got.len(), 6_000);
    for (_, result) in got {
        assert_eq!(result, "780000");
    }
    super::fields::BODY_RECOUNTS.with(|counts| counts.set((0, 0)));
    update_fields(&mut s).unwrap();
    assert_eq!(super::fields::BODY_RECOUNTS.with(|counts| counts.get()), (0, 1), "a new update starts a fresh cache");
}

/// Results within one paragraph see the same counts; the next paragraph sees the previous
/// paragraph's new results. The counts are discarded before the next update or text edit.
#[test]
fn document_count_fields_follow_paragraph_updates() {
    let mut doc = wordcraft_doc::Document::from_text("one two\n\n\n");
    doc.core.title = "new multiword title".into();
    let add = |doc: &mut wordcraft_doc::Document, block, instr: &str, result: &str| {
        let p = doc.para_mut(StoryRef::Body, &Path::top(block)).unwrap();
        p.insert_object(
            p.len(),
            InlineObject::Field {
                instr: instr.into(),
                result: result.into(),
                locked: false,
                dirty: true,
                code: false,
                form: String::new(),
                code_paras: None,
            },
            &wordcraft_doc::CharProps::default(),
        )
        .unwrap();
    };
    add(&mut doc, 1, "NUMWORDS", "old old");
    add(&mut doc, 1, "NUMCHARS", "long result");
    add(&mut doc, 1, "TITLE", "x");
    add(&mut doc, 2, "NUMWORDS", "");
    add(&mut doc, 2, "NUMCHARS", "");
    let mut s = Session::new(doc);
    s.run("references.updateFields", &json!({})).unwrap();
    let got: Vec<_> = fields(&s).into_iter().map(|(_, r)| r).collect();
    assert_eq!(got, ["5", "23", "new multiword title", "5", "26"]);
    s.run("references.updateFields", &json!({})).unwrap();
    let got: Vec<_> = fields(&s).into_iter().map(|(_, r)| r).collect();
    assert_eq!(got, ["6", "29", "new multiword title", "6", "29"]);
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("text.insert", &json!({"text": " extra words"})).unwrap();
    s.run("references.updateFields", &json!({})).unwrap();
    let got: Vec<_> = fields(&s).into_iter().map(|(_, r)| r).collect();
    assert_eq!(got, ["8", "39", "new multiword title", "8", "39"]);
}

/// A quoted text after TITLE, SUBJECT, AUTHOR, KEYWORDS or COMMENTS replaces the property
/// (at most 255 characters); the field and later ones, DOCPROPERTY too, show the new value.
#[test]
fn summary_fields_with_a_new_value_replace_the_property() {
    let mut doc = wordcraft_doc::Document::from_text("one two three");
    doc.core.subject = "Old".into();
    let long = "x".repeat(300);
    let long_code = format!("COMMENTS \"{long}\"");
    let codes = [
        r#"SUBJECT "Quarterly report""#,
        "SUBJECT",
        r#"TITLE "Plan" \* MERGEFORMAT"#,
        r#"AUTHOR "Ada""#,
        r#"KEYWORDS "a, b""#,
        &long_code,
        "DOCPROPERTY Subject",
    ];
    let (mut s, hdr) = header_fields_session(doc, &codes);
    s.run("references.updateFields", &json!({})).unwrap();
    let got: Vec<String> = story_fields(&s, StoryRef::Part(hdr)).into_iter().map(|(_, r)| r).collect();
    assert_eq!(got[..5], ["Quarterly report", "Quarterly report", "Plan", "Ada", "a, b"]);
    assert_eq!(got[5].chars().count(), 255);
    assert_eq!(got[6], "Quarterly report", "DOCPROPERTY reads the subject the paragraph set");
    let c = &s.doc.core;
    assert_eq!((c.subject.as_str(), c.title.as_str(), c.creator.as_str(), c.keywords.as_str()), ("Quarterly report", "Plan", "Ada", "a, b"));
    assert_eq!(c.description, got[5]);
}

/// One word after the name sets the property without quotes; a switch alone sets nothing.
#[test]
fn summary_fields_take_one_word_without_quotes() {
    let mut doc = wordcraft_doc::Document::from_text("one two three");
    doc.core.subject = "Old".into();
    doc.core.creator = "Grace".into();
    doc.core.title = "Plan".into();
    let (mut s, hdr) = header_fields_session(doc, &["SUBJECT Draft", "AUTHOR Ada", r"TITLE \* Upper"]);
    s.run("references.updateFields", &json!({})).unwrap();
    let got: Vec<String> = story_fields(&s, StoryRef::Part(hdr)).into_iter().map(|(_, r)| r).collect();
    assert_eq!(got, ["Draft", "Ada", "PLAN"]);
    let c = &s.doc.core;
    assert_eq!((c.subject.as_str(), c.creator.as_str(), c.title.as_str()), ("Draft", "Ada", "Plan"));
}

/// `\* Upper`, `\* Lower`, `\* Caps` and `\* FirstCap` apply to the text Update Field computes,
/// and `\* CardText` and `\* OrdText` are lowercase unless one of them follows.
#[test]
fn update_fields_apply_the_capitalization_switches() {
    let mut doc = wordcraft_doc::Document::from_text("one two three");
    doc.core.subject = "budget".into();
    doc.core.creator = "Ada LOVELACE".into();
    doc.core.title = "weekly report on sales".into();
    doc.core.description = "weekly report on sales".into();
    doc.core.last_modified_by = "grace".into();
    doc.core.revision = 7;
    let codes = [
        r"SUBJECT \* Upper",
        r"AUTHOR \* Lower",
        r"TITLE \* Caps \* MERGEFORMAT",
        r"COMMENTS \*FirstCap",
        r"LASTSAVEDBY \* upper",
        r"NUMWORDS \* CardText",
        r"NUMWORDS \* CardText \* Caps",
        r"REVNUM \* OrdText",
        r"REVNUM \* OrdText \* FirstCap",
        r"DOCPROPERTY Subject \* Upper",
        r#"SUBJECT "new \* Upper""#,
    ];
    let (mut s, hdr) = header_fields_session(doc, &codes);
    s.run("references.updateFields", &json!({})).unwrap();
    let got: Vec<String> = story_fields(&s, StoryRef::Part(hdr)).into_iter().map(|(_, r)| r).collect();
    assert_eq!(
        got,
        [
            "BUDGET",
            "ada lovelace",
            "Weekly Report On Sales",
            "Weekly report on sales",
            "GRACE",
            "three",
            "Three",
            "seventh",
            "Seventh",
            "BUDGET",
            "new * Upper"
        ]
    );
}

/// The capitalization switches also apply to REF, PAGEREF, SEQ and FILENAME results in the body.
#[test]
fn body_fields_apply_the_capitalization_switches() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("Bookmark target text here.\nSecond paragraph."));
    s.run("select.text", &json!({"text": "Bookmark target text"})).unwrap();
    s.run("insert.bookmark", &json!({"name": "TargetMark"})).unwrap();
    s.run("caret.docEnd", &json!({})).unwrap();
    for instr in [r"REF TargetMark \* Upper", r"PAGEREF TargetMark \* CardText", r"SEQ Figure \* OrdText \* Caps", r"FILENAME \* Lower"] {
        s.run("insert.field", &json!({"instr": instr, "result": "old"})).unwrap();
    }
    update_fields(&mut s).unwrap();
    let got: Vec<String> = fields(&s).into_iter().map(|(_, r)| r).collect();
    let name = s.resolved_filenames().0.to_lowercase();
    assert_eq!(got, ["BOOKMARK TARGET TEXT".to_string(), "one".into(), "First".into(), name]);
}

/// A count the field's number format cannot write shows Word's error text.
#[test]
fn counts_past_the_number_format_show_the_error() {
    let mut doc = wordcraft_doc::Document::from_text("one two three");
    doc.core.revision = 1_000_000;
    let codes = [r"REVNUM \* ROMAN", r"REVNUM \* CardText", r"REVNUM \* alphabetic", r"NUMWORDS \* ROMAN"];
    let (mut s, hdr) = header_fields_session(doc, &codes);
    s.run("references.updateFields", &json!({})).unwrap();
    let got: Vec<String> = story_fields(&s, StoryRef::Part(hdr)).into_iter().map(|(_, r)| r).collect();
    let error = wordcraft_layout::fields::NUMBER_FORMAT_ERROR;
    assert_eq!(got, [error, error, error, "III"]);
}

/// #1706: `all: true` (printing) updates the whole document even with the caret in a header.
#[test]
fn update_fields_all_covers_every_story() {
    let (doc, hdr) = doc_with_header_fields();
    let mut s = Session::new(doc);
    let path = s.doc.para_paths(StoryRef::Part(hdr)).remove(0);
    s.sel = crate::session::Selection::caret(Pos::new(StoryRef::Part(hdr), path, 0));
    s.run("references.updateFields", &json!({"all": true})).unwrap();
    let got = story_fields(&s, StoryRef::Part(hdr));
    assert_eq!((got[0].1.as_str(), got[2].1.as_str()), ("Ada", "stale"), "{got:?}");
    assert_eq!(story_fields(&s, StoryRef::Body)[0].1, "Ada");
    // Junk values fall back to the caret's story.
    s.run("references.updateFields", &json!({"all": "yes"})).unwrap();
}

/// CREATEDATE shows when the document was created (ECMA-376 §17.16.5.11), not today's date.
#[test]
fn createdate_keeps_the_creation_date_on_update() {
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.doc.core.created = "2019-05-05T12:00:00Z".into();
    s.run("insert.field", &json!({"instr": r#"CREATEDATE \@ "yyyy-MM""#, "result": "2019-05"})).unwrap();
    // A bare CREATEDATE here shows the date and the time; the picture shows the date alone.
    s.run("insert.field", &json!({"instr": r#"CREATEDATE \@ "M/d/yyyy""#})).unwrap();
    s.run("references.updateFields", &json!({})).unwrap();
    let results: Vec<String> = fields(&s).into_iter().map(|f| f.1).collect();
    // 12:00 UTC is 5 May from UTC-12 to UTC+11:59, the next day east of that.
    let unix = 1_557_057_600;
    let (_, _, day, _, _) = crate::cmd::local_civil(unix, crate::cmd::local_offset_secs(unix));
    assert_eq!(results, ["2019-05".to_string(), format!("5/{day}/2019")]);
    assert!(day == 5 || day == 6, "{day}");
    // W3CDTF may leave out the seconds; that is the same instant.
    for minutes in ["2019-05-05T12:00Z", "2019-05-05T14:00+02:00", "2019-05-05T07:00-05:00"] {
        // From another date first, so an unread stamp, which keeps the result, shows.
        s.doc.core.created = "2001-02-03".into();
        s.run("references.updateFields", &json!({})).unwrap();
        assert_eq!(fields(&s)[1].1, "2/3/2001");
        s.doc.core.created = minutes.into();
        s.run("references.updateFields", &json!({})).unwrap();
        let results: Vec<String> = fields(&s).into_iter().map(|f| f.1).collect();
        assert_eq!(results, ["2019-05".to_string(), format!("5/{day}/2019")], "{minutes}");
    }
    // A date without a time is that calendar day in every time zone.
    s.doc.core.created = "2019-06-07".into();
    s.run("references.updateFields", &json!({})).unwrap();
    let results: Vec<String> = fields(&s).into_iter().map(|f| f.1).collect();
    assert_eq!(results, ["2019-06", "6/7/2019"]);
}

/// A creation date that can't be read leaves the field's result as it was; a document that has
/// never been saved is created now (saving stamps that time as its creation date).
#[test]
fn createdate_without_a_readable_creation_date() {
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.doc.core.created = "sometime in May".into();
    s.run("insert.field", &json!({"instr": r#"CREATEDATE \@ "yyyy-MM""#, "result": "2019-05"})).unwrap();
    assert_eq!(fields(&s)[0].1, "2019-05");
    // A file opened without a creation date keeps the result too.
    s.doc.core.created.clear();
    s.path = Some(std::env::temp_dir().join("opened.docx"));
    s.run("references.updateFields", &json!({})).unwrap();
    assert_eq!(fields(&s)[0].1, "2019-05");
    s.path = None;
    s.run("references.updateFields", &json!({})).unwrap();
    assert_eq!(fields(&s)[0].1, crate::cmd::insert::format_date("yyyy-MM"));
}

/// Inserting CREATEDATE into an opened file that has no creation date (plain text, Markdown, or a
/// DOCX without `dcterms:created`) shows today's date rather than an empty result, while an
/// existing field with a cached result keeps it.
#[test]
fn createdate_inserted_into_opened_file_without_creation_date() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("Notes"));
    s.path = Some(std::env::temp_dir().join("notes.txt"));
    s.doc.core.created.clear();
    s.run("insert.field", &json!({"instr": r#"CREATEDATE \@ "yyyy-MM""#, "result": "2019-05"})).unwrap();
    s.run("insert.field", &json!({"instr": r#"CREATEDATE \@ "yyyy-MM""#})).unwrap();
    let expected = crate::cmd::insert::format_date("yyyy-MM");
    let results: Vec<String> = fields(&s).into_iter().map(|f| f.1).collect();
    assert_eq!(results, ["2019-05".to_string(), expected.clone()]);
    // An unreadable creation date behaves the same way: cached results stay, empty ones fill in.
    s.doc.core.created = "sometime in May".into();
    s.run("insert.field", &json!({"instr": r#"CREATEDATE \@ "yyyy-MM""#})).unwrap();
    let results: Vec<String> = fields(&s).into_iter().map(|f| f.1).collect();
    assert_eq!(results, ["2019-05".to_string(), expected.clone(), expected]);
}

/// #6771: an unlocked field marked `w:dirty` asks for an update, in a header as in the body; a
/// locked one keeps its result and doesn't. Updating every story clears the mark.
#[test]
fn dirty_fields_ask_for_an_update_until_it_runs() {
    let mark = |s: &mut Session, story: StoryRef, k: usize, lock: bool| {
        let path = s.doc.para_paths(story).remove(0);
        let Some(InlineObject::Field { dirty, locked, .. }) = s.doc.para_mut(story, &path).unwrap().objects.get_mut(k) else { panic!("a field") };
        (*dirty, *locked) = (true, lock);
    };
    let (doc, hdr) = doc_with_header_fields();
    let mut s = Session::new(doc);
    assert!(!has_dirty_fields(&s.doc), "nothing is marked");
    mark(&mut s, StoryRef::Part(hdr), 2, true);
    assert!(!has_dirty_fields(&s.doc), "a locked field keeps its result");
    mark(&mut s, StoryRef::Part(hdr), 0, false);
    assert!(has_dirty_fields(&s.doc), "in a header");
    s.run("references.updateFields", &json!({"all": true})).unwrap();
    assert_eq!(story_fields(&s, StoryRef::Part(hdr))[0].1, "Ada");
    assert!(!has_dirty_fields(&s.doc), "updated, so no longer stale");
    mark(&mut s, StoryRef::Body, 0, false);
    assert!(has_dirty_fields(&s.doc), "in the body");
}

/// #6771 review: Update Fields rebuilds a table of contents marked dirty and clears the mark, so
/// the document doesn't ask for an update again; a locked one keeps its entries and its mark.
#[test]
fn update_fields_clears_a_dirty_toc_and_keeps_a_locked_one() {
    for locked in [false, true] {
        let mut s = Session::new(wordcraft_doc::Document::from_text("Contents\nChapter One\nText"));
        s.doc.para_mut(StoryRef::Body, &Path::top(1)).unwrap().props.style = Some("Heading1".into());
        let toc = InlineObject::Field {
            instr: r#"TOC \o "1-3" \h \z \u"#.into(),
            result: String::new(),
            locked,
            dirty: true,
            code: false,
            form: String::new(),
            code_paras: None,
        };
        s.doc.para_mut(StoryRef::Body, &Path::top(0)).unwrap().insert_object(0, toc, &wordcraft_doc::CharProps::default()).unwrap();
        s.run("references.updateFields", &json!({"all": true})).unwrap();
        let headings = s.doc.plain_text(StoryRef::Body).matches("Chapter One").count();
        assert_eq!(headings, if locked { 1 } else { 2 }, "locked {locked}: the heading, and its entry unless locked");
        let marks: Vec<bool> = s
            .doc
            .body
            .iter()
            .filter_map(|b| b.as_para())
            .flat_map(|p| p.objects.iter())
            .filter_map(|o| match o {
                InlineObject::Field { instr, dirty, .. } if instr.starts_with("TOC") => Some(*dirty),
                _ => None,
            })
            .collect();
        assert_eq!(marks, [locked], "locked {locked}: the mark");
        assert!(!has_dirty_fields(&s.doc), "locked {locked}: nothing asks for an update");
    }
}

/// #6771 review: a locked table of contents further down doesn't stop Update Fields from
/// rebuilding the first one, the one it updates, when that one is unlocked and marked dirty.
#[test]
fn a_locked_toc_elsewhere_doesnt_stop_the_first_toc_s_update() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("Contents\nChapter One\nText\nMore"));
    s.doc.para_mut(StoryRef::Body, &Path::top(1)).unwrap().props.style = Some("Heading1".into());
    let toc = |locked: bool, dirty: bool| InlineObject::Field {
        instr: r#"TOC \o "1-3" \h \z \u"#.into(),
        result: String::new(),
        locked,
        dirty,
        code: false,
        form: String::new(),
        code_paras: None,
    };
    s.doc.para_mut(StoryRef::Body, &Path::top(0)).unwrap().insert_object(0, toc(false, true), &wordcraft_doc::CharProps::default()).unwrap();
    s.doc.para_mut(StoryRef::Body, &Path::top(3)).unwrap().insert_object(0, toc(true, false), &wordcraft_doc::CharProps::default()).unwrap();
    assert!(has_dirty_fields(&s.doc));
    s.run("references.updateFields", &json!({"all": true})).unwrap();
    assert_eq!(s.doc.plain_text(StoryRef::Body).matches("Chapter One").count(), 2, "the heading and the first TOC's entry");
    let tocs: Vec<(bool, bool)> = s
        .doc
        .body
        .iter()
        .filter_map(|b| b.as_para())
        .flat_map(|p| p.objects.iter())
        .filter_map(|o| match o {
            InlineObject::Field { instr, locked, dirty, .. } if instr.starts_with("TOC") => Some((*locked, *dirty)),
            _ => None,
        })
        .collect();
    assert_eq!(tocs, [(false, false), (true, false)], "the first rebuilt and its mark cleared; the locked one kept");
    assert!(!has_dirty_fields(&s.doc), "nothing asks for an update");
}

#[test]
fn toc_tabs_ignore_nonentries() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("Before\nContents\nOld\t9\nAfter"));
    let stop = |pos| TabStop { pos, align: TabAlign::Left, leader: TabLeader::None };
    for (i, pos) in [(0, 96.0), (1, 84.0), (2, 24.0)] {
        let p = s.doc.para_mut(StoryRef::Body, &Path::top(i)).unwrap();
        p.props.style = Some("TOC2".into());
        p.props.tabs = Some(vec![stop(pos)]);
    }
    s.doc
        .para_mut(StoryRef::Body, &Path::top(1))
        .unwrap()
        .insert_object(
            0,
            InlineObject::Field {
                instr: "TOC".into(),
                result: String::new(),
                locked: false,
                dirty: false,
                code: false,
                form: String::new(),
                code_paras: None,
            },
            &CharProps::default(),
        )
        .unwrap();
    assert_eq!(cached_toc_tabs(&s), vec![("TOC2".into(), vec![stop(24.0)])]);
}

/// #1230: a selected picture or shape in a table cell gets its caption in the cell, under
/// (or over) the paragraph that holds it, not after the whole table; the number counts on.
#[test]
fn caption_for_an_object_in_a_cell_stays_in_the_cell() {
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.run("insert.table", &json!({"rows": 1, "cols": 2})).unwrap();
    s.run("insert.shape", &json!({"kind": "ellipse", "width": 60, "height": 40})).unwrap();
    let (at, _) = crate::cmd::objects::selected(&s).expect("the shape is selected");
    let (table, r, c) = at.path.cell().expect("the shape is in a cell");
    s.run("references.caption", &json!({"label": "Figure", "text": "Kiln"})).unwrap();
    let cell = |s: &Session| s.doc.table(StoryRef::Body, &table).unwrap().rows[r].cells[c].blocks.clone();
    let texts: Vec<String> = cell(&s).iter().filter_map(|b| b.as_para()).map(|p| p.plain_text()).collect();
    assert_eq!(texts.len(), 2, "{texts:?}");
    assert_eq!(texts[1], "Figure 1: Kiln", "the caption is under the shape, in the cell");
    assert_eq!(s.doc.body.iter().filter(|b| b.as_para().is_some_and(|p| p.props.style.as_deref() == Some("Caption"))).count(), 0);
    // Above: over the shape's paragraph, and it is Figure 1 (the one below becomes 2).
    let end = Pos { off: at.off + wordcraft_doc::para::OBJ.len_utf8(), ..at.clone() };
    s.sel = Selection { anchor: at.clone(), focus: end };
    assert!(crate::cmd::objects::object_selection(&s).is_some());
    s.run("references.caption", &json!({"label": "Figure", "text": "Lid", "position": "above"})).unwrap();
    let texts: Vec<String> = cell(&s).iter().filter_map(|b| b.as_para()).map(|p| p.plain_text()).collect();
    assert_eq!(texts.len(), 3, "{texts:?}");
    assert_eq!((texts[0].as_str(), texts[2].as_str()), ("Figure 1: Lid", "Figure 2: Kiln"));
    // A picture outside a table: the caption goes right after its paragraph.
    let mut s = Session::new(wordcraft_doc::Document::from_text("Before\nAfter"));
    s.run("select.text", &json!({"text": "Before"})).unwrap();
    s.run("caret.end", &json!({})).unwrap();
    s.run("insert.shape", &json!({"kind": "ellipse", "width": 60, "height": 40})).unwrap();
    s.run("references.caption", &json!({})).unwrap();
    let texts: Vec<String> = s.doc.body.iter().filter_map(|b| b.as_para()).map(|p| p.plain_text()).collect();
    assert_eq!(texts.get(1).map(String::as_str), Some("Figure 1"), "{texts:?}");
}

/// A fresh scratch directory for the file-name tests below.
#[cfg(not(target_arch = "wasm32"))]
fn filename_scratch_dir(tag: &str) -> std::path::PathBuf {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("wordcraft-filename-field-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// #3796: after Save As to a new name, Update Field with the caret in a header shows the new
/// name for FILENAME and the new full path for FILENAME \p.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn filename_fields_in_a_header_follow_save_as() {
    let dir = filename_scratch_dir("save-as");
    let (mut s, hdr) = header_fields_session(wordcraft_doc::Document::from_text("body"), &["FILENAME", r"FILENAME \p"]);
    let first = dir.join("report_v1.docx");
    let second = dir.join("report_v2.docx");
    s.run("file.save", &json!({"path": first.to_string_lossy()})).unwrap();
    s.run("references.updateFields", &json!({})).unwrap();
    let got = story_fields(&s, StoryRef::Part(hdr));
    assert_eq!(got[0].1, "report_v1.docx");
    assert_eq!(got[1].1, first.to_string_lossy());

    s.run("file.saveAs", &json!({"path": second.to_string_lossy()})).unwrap();
    s.run("references.updateFields", &json!({})).unwrap();
    let got = story_fields(&s, StoryRef::Part(hdr));
    assert_eq!(got[0].1, "report_v2.docx");
    assert_eq!(got[1].1, second.to_string_lossy());
    let _ = std::fs::remove_dir_all(&dir);
}

/// #3796: a Word-style `FILENAME \* MERGEFORMAT` field whose cached text names the old file
/// shows the new name after Save As and Update Field.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn filename_mergeformat_field_replaces_its_cached_name_after_save_as() {
    let dir = filename_scratch_dir("mergeformat");
    let (mut s, hdr) = header_fields_session(wordcraft_doc::Document::from_text("body"), &[r"FILENAME \* MERGEFORMAT"]);
    let first = dir.join("report_v1.docx");
    s.run("file.save", &json!({"path": first.to_string_lossy()})).unwrap();
    // The cached text a file written earlier would carry.
    let path = s.doc.para_paths(StoryRef::Part(hdr)).remove(0);
    if let Some(InlineObject::Field { result, .. }) = s.doc.para_mut(StoryRef::Part(hdr), &path).unwrap().objects.first_mut() {
        *result = "report_v1.docx".into();
    }
    s.run("file.saveAs", &json!({"path": dir.join("report_v2.docx").to_string_lossy()})).unwrap();
    s.run("references.updateFields", &json!({})).unwrap();
    assert_eq!(story_fields(&s, StoryRef::Part(hdr))[0].1, "report_v2.docx");
    let _ = std::fs::remove_dir_all(&dir);
}

/// #3796: renaming the document (File > Info) changes what FILENAME shows on the next Update
/// Field; the extension stays.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn filename_field_in_a_header_follows_rename() {
    let dir = filename_scratch_dir("rename");
    let (mut s, hdr) = header_fields_session(wordcraft_doc::Document::from_text("body"), &["FILENAME"]);
    s.run("file.save", &json!({"path": dir.join("report_v1.docx").to_string_lossy()})).unwrap();
    s.run("file.rename", &json!({"name": "report_v3"})).unwrap();
    s.run("references.updateFields", &json!({})).unwrap();
    assert_eq!(story_fields(&s, StoryRef::Part(hdr))[0].1, "report_v3.docx");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A backslash in a quoted field argument makes the next character literal, so `\*` there is an
/// asterisk and not the `\* Upper` switch (Word shows `x * Upper` for `TITLE "x \* Upper"`).
#[test]
fn quoted_field_argument_backslash_escapes() {
    for (instr, shown) in [(r#"TITLE "x \* Upper""#, "x * Upper"), (r#"TITLE "x \\* Upper""#, r"x \* Upper"), (r#"TITLE "a \"b\" c""#, r#"a "b" c"#)]
    {
        let value = new_property_value(instr).unwrap();
        assert_eq!(value, shown, "{instr}");
        assert_eq!(text_result(instr, value), shown, "{instr}");
    }
    assert_eq!(text_result(r#"TITLE "ab" \* Upper"#, new_property_value(r#"TITLE "ab" \* Upper"#).unwrap()), "AB");
}

/// Output (PDF, print, page images) shows the body's unlocked SEQ, STYLEREF and REF fields with
/// their fresh results, as Word fills them in when it prints or exports even with "Update fields
/// before printing" off; NUMWORDS and a locked field keep their stored results there, and the
/// editor and the document keep every stored result.
#[test]
fn output_shows_fresh_seq_styleref_and_ref_results() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("Refs\nChapter One\nTarget words"));
    s.run("select.text", &json!({"text": "Chapter One"})).unwrap();
    s.run("styles.apply", &json!({"style": "Heading 1"})).unwrap();
    s.run("select.text", &json!({"text": "Target words"})).unwrap();
    s.run("insert.bookmark", &json!({"name": "Mark"})).unwrap();
    s.run("caret.docEnd", &json!({})).unwrap();
    for (instr, result) in [
        (r#"SEQ Figure \* ARABIC"#, "7"),
        (r#"STYLEREF "Heading 1""#, "stale style"),
        ("REF Mark \\h", "stale text"),
        ("NUMWORDS", "999"),
        (r#"SEQ Table \* ARABIC"#, "9"),
    ] {
        s.run("insert.field", &json!({"instr": instr, "result": result})).unwrap();
        s.run("text.insert", &json!({"text": " "})).unwrap();
    }
    // Stale stored results (inserting a field computes its result), the last field locked.
    let stored = ["7", "stale style", "stale text", "999", "9"];
    let last = s.doc.para_paths(StoryRef::Body).pop().unwrap();
    let para = s.doc.para_mut(StoryRef::Body, &last).unwrap();
    let mut stale = stored.iter();
    for o in &mut para.objects {
        if let InlineObject::Field { result, locked, .. } = o {
            *result = stale.next().unwrap().to_string();
            *locked = stale.len() == 0;
        }
    }
    para.touch();
    let shown = |l: &wordcraft_layout::DocLayout| -> Vec<String> {
        l.pages
            .iter()
            .flat_map(|pg| &pg.items)
            .flat_map(|it| match it {
                wordcraft_layout::Placed::Lines { para, .. } => para.shown.iter().map(|s| s.1.clone()).collect(),
                _ => vec![],
            })
            .collect()
    };
    assert_eq!(shown(&s.export_layout()), ["1", "Chapter One", "Target words", "999", "9"]);
    assert_eq!(shown(&s.layout()), stored, "the editor shows the stored results");
    assert_eq!(fields(&s).iter().map(|f| f.1.as_str()).collect::<Vec<_>>(), stored, "the document keeps them");
    let pdf = s.print_pdf(&json!({})).unwrap().0;
    assert!(pdf.len() > 1000);
    // Once the fields are current, output copies nothing.
    update_seq(&mut s).unwrap();
    update_fields(&mut s).unwrap();
    assert!(output_fields(&s.doc).is_none());
}

#[test]
fn output_numbers_text_box_captions_where_their_boxes_are_anchored() {
    // Measured in Word for Windows, every SEQ result stored as a stale 9: output numbers a text
    // box's SEQ field where the box is anchored (box B before C in its paragraph, box F after E),
    // and a REF to a bookmark in a box shows the box's text as stored.
    let ns = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:v="urn:schemas-microsoft-com:vml""#;
    let run = |t: &str| format!(r#"<w:r><w:t xml:space="preserve">{t}</w:t></w:r>"#);
    let field = |instr: &str, stored: &str| {
        format!(
            r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> {instr} </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r>{}<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
            run(stored)
        )
    };
    let seq = |label: &str| format!("{}{}", run(&format!("{label} Fig ")), field("SEQ Fig \\* ARABIC", "9"));
    let text_box = |inner: String| {
        format!(
            r##"<w:r><w:pict><v:shape type="#_x0000_t202" style="position:absolute;margin-left:300pt;width:150pt;height:30pt"><v:textbox><w:txbxContent><w:p>{inner}</w:p></w:txbxContent></v:textbox></v:shape></w:pict></w:r>"##
        )
    };
    let marked = format!(r#"<w:bookmarkStart w:id="1" w:name="boxmark"/>{}<w:bookmarkEnd w:id="1"/>"#, seq("B"));
    let paras = [
        seq("A"),
        format!("{}{}{}", run("anchor first: "), text_box(marked), seq("C")),
        seq("D"),
        format!("{}{}", seq("E"), text_box(seq("F"))),
        seq("G"),
        format!("{}{}", run("ref: "), field("REF boxmark \\h", "stored")),
    ];
    let body: String = paras.iter().map(|p| format!("<w:p>{p}</w:p>")).collect();
    let document = format!("<w:document {ns}><w:body>{body}<w:sectPr/></w:body></w:document>");
    let root = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, text) in [("_rels/.rels", root), ("word/document.xml", document.as_str())] {
        zw.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut zw, text.as_bytes()).unwrap();
    }
    let s = Session::new(crate::io::open_bytes("boxes.docx", &zw.finish().unwrap().into_inner()).unwrap());
    let out = crate::cmd::references::output_fields(&s.doc).expect("fresh numbers");
    // The SEQ and REF results in reading order, text boxes where they are anchored.
    let mut results = Vec::new();
    out.objects_in_reading_order(&mut |o| {
        if let InlineObject::Field { instr, result, .. } = o {
            results.push((instr.split_whitespace().next().unwrap_or("").to_string(), result.clone()));
        }
    });
    let seqs: Vec<&str> = results.iter().filter(|(n, _)| n == "SEQ").map(|(_, r)| r.as_str()).collect();
    assert_eq!(seqs, ["1", "2", "3", "4", "5", "6", "7"], "{results:?}");
    let refs: Vec<&str> = results.iter().filter(|(n, _)| n == "REF").map(|(_, r)| r.as_str()).collect();
    assert_eq!(refs, ["B Fig 9"], "{results:?}");
}

/// Printed or exported, a body REF to a bookmark in a header, footer, footnote, endnote or
/// comment shows the bookmarked text, as Word's output does (measured in Word for Windows, each
/// REF stored as "stale"), rather than Word's missing-bookmark error.
#[test]
fn output_shows_references_to_bookmarks_outside_the_body() {
    let ns = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
    let mark = |name: &str, id: u32| {
        format!(r#"<w:bookmarkStart w:id="{id}" w:name="{name}"/><w:r><w:t>Target {name}</w:t></w:r><w:bookmarkEnd w:id="{id}"/>"#)
    };
    let field = |name: &str| {
        format!(
            r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> REF {name} \h </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>stale</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#
        )
    };
    let names = ["HDR", "FTR", "FN", "EN", "CMT"];
    let refs: String = names.iter().map(|n| field(n)).collect();
    let document = format!(
        r#"<w:document {ns}><w:body>{refs}<w:p><w:r><w:t>Body </w:t></w:r><w:r><w:footnoteReference w:id="1"/></w:r><w:r><w:endnoteReference w:id="1"/></w:r><w:commentRangeStart w:id="0"/><w:r><w:t>commented</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r></w:p><w:sectPr><w:headerReference w:type="default" r:id="rIdH"/><w:footerReference w:type="default" r:id="rIdF"/></w:sectPr></w:body></w:document>"#
    );
    let header = format!(r#"<w:hdr {ns}><w:p>{}</w:p></w:hdr>"#, mark("HDR", 1));
    let footer = format!(r#"<w:ftr {ns}><w:p>{}</w:p></w:ftr>"#, mark("FTR", 2));
    let footnotes =
        format!(r#"<w:footnotes {ns}><w:footnote w:id="1"><w:p><w:r><w:footnoteRef/></w:r>{}</w:p></w:footnote></w:footnotes>"#, mark("FN", 3));
    let endnotes = format!(r#"<w:endnotes {ns}><w:endnote w:id="1"><w:p><w:r><w:endnoteRef/></w:r>{}</w:p></w:endnote></w:endnotes>"#, mark("EN", 4));
    let comments = format!(r#"<w:comments {ns}><w:comment w:id="0" w:author="probe"><w:p>{}</w:p></w:comment></w:comments>"#, mark("CMT", 5));
    let rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let rels = format!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdH" Type="{rel}/header" Target="header1.xml"/><Relationship Id="rIdF" Type="{rel}/footer" Target="footer1.xml"/><Relationship Id="rIdN" Type="{rel}/footnotes" Target="footnotes.xml"/><Relationship Id="rIdE" Type="{rel}/endnotes" Target="endnotes.xml"/><Relationship Id="rIdC" Type="{rel}/comments" Target="comments.xml"/></Relationships>"#
    );
    let root = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let files = [
        ("_rels/.rels", root.to_string()),
        ("word/_rels/document.xml.rels", rels),
        ("word/document.xml", document),
        ("word/header1.xml", header),
        ("word/footer1.xml", footer),
        ("word/footnotes.xml", footnotes),
        ("word/endnotes.xml", endnotes),
        ("word/comments.xml", comments),
    ];
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, text) in &files {
        zw.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut zw, text.as_bytes()).unwrap();
    }
    let s = Session::new(crate::io::open_bytes("stories.docx", &zw.finish().unwrap().into_inner()).unwrap());
    let out = crate::cmd::references::output_fields(&s.doc).expect("fresh references");
    let mut results = Vec::new();
    for path in out.para_paths(StoryRef::Body) {
        for o in &out.para(StoryRef::Body, &path).unwrap().objects {
            if let InlineObject::Field { result, .. } = o {
                results.push(result.clone());
            }
        }
    }
    let expected: Vec<String> = names.iter().map(|n| format!("Target {n}")).collect();
    assert_eq!(results, expected);
}

/// Printed or exported, a locked SEQ keeps its result but still counts, its `\r` too, and a SEQ
/// in a tracked deletion keeps its result and doesn't count (measured in Word for Windows,
/// exporting with markup shown and hidden: Del 1, 9, 2; Lock 1, 7, 3; R 7, 6).
#[test]
fn output_counts_locked_seq_fields_and_not_deleted_ones() {
    let mut s = Session::new(wordcraft_doc::Document::from_text(""));
    let fields_in = ["SEQ Del", "SEQ Del", "SEQ Del", "SEQ Lock", "SEQ Lock", "SEQ Lock", "SEQ R \\r 5", "SEQ R"];
    for instr in fields_in {
        s.run("insert.field", &json!({"instr": instr, "result": "9"})).unwrap();
        s.run("text.insert", &json!({"text": " "})).unwrap();
    }
    let top = wordcraft_doc::Path::top(0);
    let para = s.doc.para_mut(StoryRef::Body, &top).unwrap();
    for (k, o) in para.objects.iter_mut().enumerate() {
        if let InlineObject::Field { result, locked, .. } = o {
            *locked = matches!(k, 4 | 6);
            *result = if *locked { "7" } else { "9" }.into();
        }
    }
    para.touch();
    // The second Del field is a tracked deletion.
    let off = s.doc.para(StoryRef::Body, &top).unwrap().object_offsets()[1];
    let at = |off| Pos { story: StoryRef::Body, path: top.clone(), off };
    s.doc.format_range(&at(off), &at(off + '\u{FFFC}'.len_utf8()), &|c| c.del = Some(1)).unwrap();
    let out = output_fields(&s.doc).expect("the stale results change");
    let shown: Vec<String> = out
        .para(StoryRef::Body, &top)
        .unwrap()
        .objects
        .iter()
        .filter_map(|o| match o {
            InlineObject::Field { result, .. } => Some(result.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(shown, ["1", "9", "2", "1", "7", "3", "7", "6"]);
    assert!(fields(&s).iter().all(|f| f.1 == "9" || f.1 == "7"), "the document keeps its results");
}

/// Printed or exported, a REF inside the bookmark it names shows Word's self-reference error
/// (measured in Word), `\p` or not; the document keeps the stored result.
#[test]
fn output_shows_words_error_for_a_ref_inside_its_own_bookmark() {
    let mut doc = wordcraft_doc::Document::from_text("inside  tail");
    let top = wordcraft_doc::Path::top(0);
    let p = doc.para_mut(StoryRef::Body, &top).unwrap();
    let field = |instr: &str| InlineObject::Field {
        instr: instr.into(),
        result: "stale".into(),
        locked: false,
        dirty: false,
        code: false,
        form: String::new(),
        code_paras: None,
    };
    p.insert_object(7, field(r"REF Self \p"), &CharProps::default()).unwrap();
    p.insert_object(7, field("REF Self"), &CharProps::default()).unwrap();
    let end = p.len();
    p.insert_object(end, InlineObject::BookmarkEnd { name: "Self".into() }, &CharProps::default()).unwrap();
    p.insert_object(0, InlineObject::BookmarkStart { name: "Self".into() }, &CharProps::default()).unwrap();
    let out = output_fields(&doc).unwrap();
    let shown: Vec<String> = out
        .para(StoryRef::Body, &top)
        .unwrap()
        .objects
        .iter()
        .filter_map(|o| match o {
            InlineObject::Field { result, .. } => Some(result.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(shown, [BOOKMARK_SELF_REFERENCE, BOOKMARK_SELF_REFERENCE]);
    let kept = doc
        .para(StoryRef::Body, &top)
        .unwrap()
        .objects
        .iter()
        .filter(|o| matches!(o, InlineObject::Field { result, .. } if result == "stale"))
        .count();
    assert_eq!(kept, 2, "the document keeps its results");
}

/// Printed or exported, a REF to a bookmark the document doesn't have shows Word's error
/// (measured in Word for Windows: "Error! Reference source not found."), also one showing
/// "above" or "below" (`\p`); the editor and the document keep the stored result.
#[test]
fn output_shows_words_error_for_a_reference_to_a_missing_bookmark() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("See "));
    s.run("caret.docEnd", &json!({})).unwrap();
    for instr in ["REF NoSuchMark \\h", "REF NoSuchMark \\p"] {
        s.run("insert.field", &json!({"instr": instr, "result": "x"})).unwrap();
        s.run("text.insert", &json!({"text": " "})).unwrap();
    }
    let para = s.doc.para_mut(StoryRef::Body, &wordcraft_doc::Path::top(0)).unwrap();
    for o in &mut para.objects {
        if let InlineObject::Field { result, .. } = o {
            *result = "stale".into();
        }
    }
    para.touch();
    let shown = |l: &wordcraft_layout::DocLayout| -> Vec<String> {
        l.pages[0]
            .items
            .iter()
            .flat_map(|it| match it {
                wordcraft_layout::Placed::Lines { para, .. } => para.shown.iter().map(|s| s.1.clone()).collect(),
                _ => vec![],
            })
            .collect()
    };
    assert_eq!(shown(&s.export_layout()), [REFERENCE_NOT_FOUND, REFERENCE_NOT_FOUND]);
    assert_eq!(shown(&s.layout()), ["stale", "stale"], "the editor shows the stored result");
    assert_eq!(fields(&s).iter().map(|f| f.1.as_str()).collect::<Vec<_>>(), ["stale", "stale"], "the document keeps it");
}

/// Word prints a REF's missing-bookmark error in its interface language: output takes the text
/// the shell sets ([`crate::set_reference_error`]), and a REF to a bookmark the document has
/// still shows the bookmark's text.
#[test]
fn a_missing_references_error_is_in_the_interface_language() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("Target"));
    s.run("select.text", &json!({"text": "Target"})).unwrap();
    s.run("insert.bookmark", &json!({"name": "Here"})).unwrap();
    s.run("caret.docEnd", &json!({})).unwrap();
    for instr in ["REF NoSuchMark \\h", "REF Here \\h"] {
        s.run("text.insert", &json!({"text": " "})).unwrap();
        s.run("insert.field", &json!({"instr": instr, "result": "stale"})).unwrap();
    }
    let french = "Erreur ! Source du renvoi introuvable.";
    let out = output_fields_with(&s.doc, None, french, Default::default()).expect("both results change");
    let shown: Vec<String> = out
        .para(StoryRef::Body, &wordcraft_doc::Path::top(0))
        .unwrap()
        .objects
        .iter()
        .filter_map(|o| match o {
            InlineObject::Field { result, .. } => Some(result.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(shown, [french, "Target"]);
}

#[test]
fn full_context_ref_keeps_an_ancestor_when_the_label_does_not_show_it() {
    use std::sync::Arc;
    use wordcraft_doc::numbering::Level;
    use wordcraft_doc::props::NumRef;
    use wordcraft_doc::{Document, ListKind};

    for (template, own, full) in [("%1-%2.", "1-1", "1-1"), ("(%2).", "(1)", "1(1)")] {
        let mut doc = Document::from_text("Parent\nTarget\nRefs ");
        let numbering = Arc::make_mut(&mut doc.numbering);
        let num = numbering.add_list(ListKind::Numbered);
        numbering.nums[0].level_overrides = vec![(1, Level { text: template.into(), ..Default::default() })];
        for level in 0..=1u8 {
            doc.para_mut(StoryRef::Body, &Path::top(usize::from(level))).unwrap().props.numbering = Some(NumRef { num, level });
        }

        let mut s = Session::new(doc);
        s.run("select.text", &json!({"text": "Target"})).unwrap();
        s.run("insert.bookmark", &json!({"name": "Mark"})).unwrap();
        s.run("caret.docEnd", &json!({})).unwrap();
        for instr in [r"REF Mark \n", r"REF Mark \w"] {
            s.run("insert.field", &json!({"instr": instr})).unwrap();
            s.run("text.insert", &json!({"text": " "})).unwrap();
        }
        let refs = stale_last_paragraph(&mut s, "stale");
        update_fields(&mut s).unwrap();
        assert_eq!(results_in(&s.doc, &refs), [own, full], "{template}");
    }
}

/// A REF showing the number (`\r`, `\n`, `\w`) of a bookmarked paragraph that has none shows
/// 0 when printed or exported, as Word does, never the paragraph's text; a plain REF to the same
/// bookmark shows the text.
#[test]
fn output_shows_zero_for_number_references_to_an_unnumbered_paragraph() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("Target heading\nRefs "));
    s.run("select.text", &json!({"text": "Target heading"})).unwrap();
    s.run("insert.bookmark", &json!({"name": "Mark"})).unwrap();
    s.run("caret.docEnd", &json!({})).unwrap();
    let instrs = ["REF Mark \\r \\h", "REF Mark \\n", "REF Mark \\w \\h", "REF Mark \\h"];
    for instr in instrs {
        s.run("insert.field", &json!({"instr": instr, "result": "x"})).unwrap();
        s.run("text.insert", &json!({"text": " "})).unwrap();
    }
    let last = s.doc.para_paths(StoryRef::Body).pop().unwrap();
    let para = s.doc.para_mut(StoryRef::Body, &last).unwrap();
    for o in &mut para.objects {
        if let InlineObject::Field { result, .. } = o {
            *result = "2.1".into();
        }
    }
    para.touch();
    let out = output_fields(&s.doc).expect("the stale results change");
    let results: Vec<String> = out
        .para(StoryRef::Body, &last)
        .unwrap()
        .objects
        .iter()
        .filter_map(|o| match o {
            InlineObject::Field { result, .. } => Some(result.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(results, ["0", "0", "0", "Target heading"]);
}

/// The results of the fields in the paragraph at `path` of `d`.
fn results_in(d: &wordcraft_doc::Document, path: &wordcraft_doc::Path) -> Vec<String> {
    d.para(StoryRef::Body, path)
        .unwrap()
        .objects
        .iter()
        .filter_map(|o| match o {
            InlineObject::Field { result, .. } => Some(result.clone()),
            _ => None,
        })
        .collect()
}

/// Set every field result in the last body paragraph of `s` to `stale`; that paragraph's path.
fn stale_last_paragraph(s: &mut Session, stale: &str) -> wordcraft_doc::Path {
    let last = s.doc.para_paths(StoryRef::Body).pop().unwrap();
    let para = s.doc.para_mut(StoryRef::Body, &last).unwrap();
    for o in &mut para.objects {
        if let InlineObject::Field { result, .. } = o {
            *result = stale.into();
        }
    }
    para.touch();
    last
}

/// Word shows a REF to a bookmark that ends in a later paragraph as paragraphs of the result
/// (measured in Word for Windows: "one" and "Beta" on two lines for a bookmark from "one" to
/// "Beta"), which a field's one-paragraph result can't hold: output keeps the stored result
/// rather than show the first paragraph's part alone.
#[test]
fn output_keeps_a_reference_to_a_bookmark_over_paragraphs_as_stored() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("Alpha one\nBeta two\nShort mark\nRefs "));
    let at = |block: usize, off: usize| wordcraft_doc::Pos { story: StoryRef::Body, path: wordcraft_doc::Path::top(block), off };
    s.sel = crate::Selection { anchor: at(0, 6), focus: at(1, 4) };
    s.run("insert.bookmark", &json!({"name": "Span"})).unwrap();
    s.run("select.text", &json!({"text": "Short mark"})).unwrap();
    s.run("insert.bookmark", &json!({"name": "Short"})).unwrap();
    s.run("caret.docEnd", &json!({})).unwrap();
    for instr in ["REF Span \\h", "REF Short \\h"] {
        s.run("insert.field", &json!({"instr": instr, "result": "x"})).unwrap();
        s.run("text.insert", &json!({"text": " "})).unwrap();
    }
    let last = stale_last_paragraph(&mut s, "stored");
    let out = output_fields(&s.doc).expect("the short bookmark's REF changes");
    assert_eq!(results_in(&out, &last), ["stored", "Short mark"]);
}

/// A STYLEREF to a heading holding a SEQ field shows the heading with the SEQ field's new number,
/// in output and after F9: the numbers are filled in before the style references read them.
#[test]
fn a_style_reference_reads_the_headings_new_sequence_number() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("Chapter \nBody\nRefs "));
    s.run("select.text", &json!({"text": "Chapter "})).unwrap();
    s.run("styles.apply", &json!({"style": "Heading 1"})).unwrap();
    s.sel = crate::Selection::caret(wordcraft_doc::Pos { story: StoryRef::Body, path: wordcraft_doc::Path::top(0), off: 8 });
    s.run("insert.field", &json!({"instr": "SEQ Chapter \\* ARABIC", "result": "x"})).unwrap();
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("insert.field", &json!({"instr": "STYLEREF \"Heading 1\"", "result": "x"})).unwrap();
    // Stale stored results: the heading's number 9, the reference "stale".
    let heading = wordcraft_doc::Path::top(0);
    let para = s.doc.para_mut(StoryRef::Body, &heading).unwrap();
    for o in &mut para.objects {
        if let InlineObject::Field { result, .. } = o {
            *result = "9".into();
        }
    }
    para.touch();
    let last = stale_last_paragraph(&mut s, "stale");
    let out = output_fields(&s.doc).expect("the fields change");
    assert_eq!(results_in(&out, &heading), ["1"]);
    assert_eq!(results_in(&out, &last), ["Chapter 1"]);
    update_seq(&mut s).unwrap();
    assert_eq!(results_in(&s.doc, &last), ["Chapter 1"], "F9's renumbering too");
}

/// #6263: a body STYLEREF leaves out the tracked deletions that are hidden and keeps the ones
/// struck through, as plain text: after Update Fields, those the view hides; in a PDF, those its
/// layout leaves out (all of them without Print Markup). Measured in Word for Windows: `Alpha
/// Gamma` and `Word` with Deletions marked Hidden, `Alpha Beta Gamma` and `Strong Word` with them
/// struck through.
#[test]
fn style_references_leave_out_the_deletions_that_are_hidden() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("Alpha Beta Gamma\nKey Strong Word\nRefs "));
    s.run("select.text", &json!({"text": "Alpha Beta Gamma"})).unwrap();
    s.run("styles.apply", &json!({"style": "Heading 1"})).unwrap();
    s.run("select.text", &json!({"text": "Strong Word"})).unwrap();
    s.run("styles.apply", &json!({"style": "Strong"})).unwrap();
    s.run("review.trackChanges", &json!({"value": true})).unwrap();
    for t in ["Beta ", "Strong "] {
        s.run("select.text", &json!({"text": t})).unwrap();
        s.run("text.delete", &json!({})).unwrap();
    }
    s.run("review.trackChanges", &json!({"value": false})).unwrap();
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("insert.field", &json!({"instr": "STYLEREF \"Heading 1\""})).unwrap();
    s.run("text.insert", &json!({"text": " "})).unwrap();
    s.run("insert.field", &json!({"instr": "STYLEREF Strong"})).unwrap();
    let (hidden, struck) = (["Alpha Gamma", "Word"], ["Alpha Beta Gamma", "Strong Word"]);
    let last = stale_last_paragraph(&mut s, "stale");
    update_seq(&mut s).unwrap();
    assert_eq!(results_in(&s.doc, &last), struck, "deletions struck through");
    s.run("review.trackingOptions", &json!({"deleteMark": "hidden"})).unwrap();
    update_seq(&mut s).unwrap();
    assert_eq!(results_in(&s.doc, &last), hidden, "deletions marked Hidden");
    stale_last_paragraph(&mut s, "stale");
    let pdf = |markup| crate::strict::pdf_hides_deleted(&crate::io::ExportOptions { markup, ..Default::default() });
    for (markup, want) in [(false, hidden), (true, struck)] {
        let out = output_fields_in(&s.doc, None, pdf(markup)).expect("the stale results change");
        assert_eq!(results_in(&out, &last), want, "Print Markup {markup}");
    }
}

/// Review of #6263: a tracked cut in the body pasted into a text box makes the cut text the
/// source of a move without changing the body's blocks (only its revision gets a move name). With
/// Deletions marked Hidden the header's STYLEREF leaves the text out while it is a deletion, and
/// shows it again once it is moved text, which is struck through, not hidden.
#[test]
fn a_header_style_reference_follows_a_deletion_becoming_a_move() {
    use wordcraft_doc::{CharProps, Paragraph, PartKind};
    let mut doc = wordcraft_doc::Document::from_text("Keep this. Move these words.\nBody ");
    let field = InlineObject::Field {
        instr: "STYLEREF \"Heading 1\"".into(),
        result: String::new(),
        locked: false,
        dirty: false,
        code: false,
        form: String::new(),
        code_paras: None,
    };
    let mut p = Paragraph::new();
    p.insert_object(0, field, &CharProps::default()).unwrap();
    let id = doc.add_part(PartKind::Header, vec![wordcraft_doc::para_block(p)]);
    doc.last_section.headers.default = Some(id);
    let mut s = Session::new(doc);
    s.run("select.text", &json!({"text": "Keep this."})).unwrap();
    s.run("styles.apply", &json!({"style": "Heading 1"})).unwrap();
    s.run("caret.docEnd", &json!({})).unwrap();
    let story = s.run("insert.textBox", &json!({"text": "Box "})).unwrap()["story"].as_u64().unwrap() as u32;
    let in_box = s.sel.focus.clone();
    assert_eq!(in_box.story, StoryRef::Part(story));
    s.run("review.trackChanges", &json!({"value": true})).unwrap();
    s.run("review.trackingOptions", &json!({"deleteMark": "hidden"})).unwrap();
    let header = |s: &mut Session| -> String {
        let l = s.layout();
        let items = l.pages.first().map(|p| p.header.clone()).unwrap_or_default();
        items
            .iter()
            .filter_map(|it| {
                if let wordcraft_layout::Placed::Lines { para, .. } = it {
                    Some(para.shown.iter().map(|x| x.1.clone()).collect::<String>())
                } else {
                    None
                }
            })
            .collect()
    };
    assert_eq!(header(&mut s), "Keep this. Move these words.");
    s.run("caret.set", &json!({"pos": Pos::body(0, 0)})).unwrap();
    s.run("select.text", &json!({"text": "Move these words."})).unwrap();
    s.run("edit.cut", &json!({})).unwrap();
    assert_eq!(header(&mut s), "Keep this.", "a deletion, hidden");
    let body = s.doc.body.clone();
    s.run("caret.set", &json!({"pos": in_box})).unwrap();
    s.run("edit.paste", &json!({})).unwrap();
    assert_eq!(s.doc.plain_text(StoryRef::Part(story)), "Box Move these words.");
    assert!(body.iter().zip(s.doc.body.iter()).all(|(a, b)| std::sync::Arc::ptr_eq(a, b)), "the body's blocks are the same");
    assert_eq!(s.doc.revisions.iter().filter(|r| r.move_name.is_some()).count(), 2, "a move");
    assert_eq!(header(&mut s), "Keep this. Move these words.", "moved text, struck through");
}

/// Output looks the bookmarks up once for all of a document's REF fields: several fields to one
/// bookmark, fields to others, and one to a bookmark the document lacks each show what
/// `bookmark_text` (F9's lookup) gives, or Word's error.
#[test]
fn output_gives_every_reference_its_bookmarks_text() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("First target\nSecond target\nRefs "));
    for (text, name) in [("First target", "A"), ("Second target", "B")] {
        s.run("select.text", &json!({"text": text})).unwrap();
        s.run("insert.bookmark", &json!({"name": name})).unwrap();
    }
    s.run("caret.docEnd", &json!({})).unwrap();
    let targets = ["A", "B", "A", "Missing", "A"];
    for t in targets {
        s.run("insert.field", &json!({"instr": format!("REF {t} \\h"), "result": "x"})).unwrap();
        s.run("text.insert", &json!({"text": " "})).unwrap();
    }
    let last = s.doc.para_paths(StoryRef::Body).pop().unwrap();
    let para = s.doc.para_mut(StoryRef::Body, &last).unwrap();
    for o in &mut para.objects {
        if let InlineObject::Field { result, .. } = o {
            *result = "stale".into();
        }
    }
    para.touch();
    let out = output_fields(&s.doc).expect("the stale results change");
    let results: Vec<String> = out
        .para(StoryRef::Body, &last)
        .unwrap()
        .objects
        .iter()
        .filter_map(|o| match o {
            InlineObject::Field { result, .. } => Some(result.clone()),
            _ => None,
        })
        .collect();
    let expected: Vec<String> = targets.iter().map(|t| super::bookmark_text(&s.doc, t).unwrap_or_else(|| REFERENCE_NOT_FOUND.to_string())).collect();
    assert_eq!(results, expected);
    assert_eq!(results, ["First target", "Second target", "First target", REFERENCE_NOT_FOUND, "First target"]);
}

/// A second Word probe of LISTNUM: every field after one Heading 2 (so the default level is 3), with
/// start-at (`\s`), two fields in one paragraph, and the Legal and Outline formats sharing the counters.
#[test]
fn listnum_start_at_legal_and_outline_share_the_counters() {
    let probe: [(&str, &[&str], &[&str]); 19] = [
        ("L01", &["LISTNUM"], &["i)"]),
        ("L02", &["LISTNUM"], &["ii)"]),
        ("L03", &[r"LISTNUM \l 2"], &["b)"]),
        ("L04", &[r"LISTNUM \l 3"], &["i)"]),
        ("L05", &[r"LISTNUM \l 1"], &["2)"]),
        ("L06", &[r"LISTNUM \s 10"], &["x)"]),
        ("L07", &["LISTNUM"], &["xi)"]),
        ("L08", &["LISTNUM", "LISTNUM"], &["xii)", "xiii)"]),
        ("L09", &["LISTNUM LegalDefault"], &["2.1.14."]),
        ("L10", &[r"LISTNUM LegalDefault \l 2"], &["2.2."]),
        ("L11", &[r"LISTNUM LegalDefault \l 2"], &["2.3."]),
        ("L12", &["LISTNUM LegalDefault"], &["2.3.1."]),
        ("L13", &["LISTNUM OutlineDefault"], &["2."]),
        ("L14", &[r"LISTNUM OutlineDefault \l 2"], &["D."]),
        ("L15", &[r"LISTNUM OutlineDefault \l 3"], &["1."]),
        ("L16", &["LISTNUM NumberDefault"], &["ii)"]),
        ("L17", &[r"LISTNUM \l 2 \s 5"], &["e)"]),
        ("L18", &[r"LISTNUM \l 2"], &["f)"]),
        ("L19", &["LISTNUM"], &["i)"]),
    ];
    let mut text = vec!["Cases"];
    text.extend(probe.iter().map(|r| r.0));
    let mut s = Session::new(wordcraft_doc::Document::from_text(&text.join("\n")));
    s.run("select.text", &json!({"text": "Cases"})).unwrap();
    s.run("styles.apply", &json!({"style": "Heading 2"})).unwrap();
    for (t, codes, _) in probe {
        s.run("select.text", &json!({"text": t})).unwrap();
        s.run("caret.end", &json!({})).unwrap();
        for c in codes {
            s.run("insert.field", &json!({"instr": c})).unwrap();
            s.run("text.insert", &json!({"text": " "})).unwrap();
        }
    }
    s.run("caret.docStart", &json!({})).unwrap();
    s.run("references.updateFields", &json!({"all": true})).unwrap();
    let got: Vec<(String, String)> = fields(&s).into_iter().map(|(c, r)| (c.trim().to_string(), r)).collect();
    let want: Vec<(String, String)> = probe.iter().flat_map(|r| r.1.iter().zip(r.2.iter()).map(|(c, w)| (c.to_string(), w.to_string()))).collect();
    assert_eq!(got, want);
}

#[test]
fn document_date_fields_accept_offsets_and_fractions_and_keep_locked_results() {
    let mut s = Session::new(wordcraft_doc::Document::new());
    for instr in [r#"CREATEDATE \@ "yyyy-MM-dd HH:mm:ss""#, r#"PRINTDATE \@ "yyyy-MM-dd HH:mm:ss""#] {
        s.run("insert.field", &json!({"instr": instr, "result": "kept"})).unwrap();
    }
    s.doc.core.created = "2024-03-15T14:30:45.123+02:30".into();
    s.doc.core.last_printed = "2024-03-15T08:00:45.987-04:00".into();
    // Word keeps these times to the minute: the 45 seconds show as 00.
    let unix = 1_710_504_000;
    let expected = crate::cmd::insert::format_date_at("yyyy-MM-dd HH:mm:ss", unix, crate::cmd::local_offset_secs(unix));
    s.run("references.updateFields", &json!({})).unwrap();
    assert!(fields(&s).iter().all(|(_, result)| result == &expected));
    for path in s.doc.para_paths(StoryRef::Body) {
        for object in &mut s.doc.para_mut(StoryRef::Body, &path).unwrap().objects {
            if let InlineObject::Field { locked, result, .. } = object {
                *locked = true;
                *result = "locked".into();
            }
        }
    }
    s.run("references.updateFields", &json!({})).unwrap();
    assert!(fields(&s).iter().all(|(_, result)| result == "locked"));
}

/// A header's DOCPROPERTY field naming a property nobody defined shows Word's error text on
/// Update Field (not re-capitalized), while a built-in name this application cannot compute
/// keeps its stored result.
#[test]
fn header_docproperty_unknown_name_shows_the_error() {
    let doc = wordcraft_doc::Document::from_text("one two three");
    let (mut s, hdr) = header_fields_session(doc, &[r"DOCPROPERTY Nope \* Upper", "DOCPROPERTY Template"]);
    s.run("references.updateFields", &json!({})).unwrap();
    let got: Vec<String> = story_fields(&s, StoryRef::Part(hdr)).into_iter().map(|(_, r)| r).collect();
    assert_eq!(got, [UNKNOWN_DOC_PROPERTY, "stale"]);
}

/// A DOCPROPERTY date that isn't a date keeps its stored result (LastPrinted too, unless it is
/// empty), and a header's DOCPROPERTY count counts the body only.
#[test]
fn header_docproperty_counts_the_body_and_keeps_a_date_that_is_not_one() {
    let mut doc = wordcraft_doc::Document::from_text("one two three");
    doc.core.created = "not a date".into();
    doc.core.last_printed = "never".into();
    let codes = ["DOCPROPERTY CreateTime", "DOCPROPERTY LastPrinted", "DOCPROPERTY Words", r"DOCPROPERTY Paragraphs \* Roman"];
    let (mut s, hdr) = header_fields_session(doc, &codes);
    s.run("references.updateFields", &json!({})).unwrap();
    let got: Vec<String> = story_fields(&s, StoryRef::Part(hdr)).into_iter().map(|(_, r)| r).collect();
    assert_eq!(got, ["stale", "stale", "3", "I"]);
}

/// Only a DOCPROPERTY field naming one of the body's text counts makes Update Field count the
/// body again before its paragraph; `Pages` and other names do not.
#[test]
fn only_text_count_names_are_counted_again() {
    use super::properties::doc_property_names_text_count as counts_again;
    for instr in ["DOCPROPERTY Words", r#"DOCPROPERTY "Characters" \* MERGEFORMAT"#, "DOCPROPERTY characterswithspaces", " DOCPROPERTY  Paragraphs "]
    {
        assert!(counts_again(instr), "{instr}");
    }
    for instr in ["DOCPROPERTY Pages", "DOCPROPERTY Title", "NUMWORDS", "DOCPROPERTY", "DOCVARIABLE Words"] {
        assert!(!counts_again(instr), "{instr}");
    }
}

/// A summary property the file did not carry stops showing the error once it is set, by its
/// field or by File › Properties, even to an empty value.
#[test]
fn a_missing_summary_property_that_is_set_is_no_longer_missing() {
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.doc.core.in_file = wordcraft_doc::SummaryInFile::all(wordcraft_doc::InFile::Missing);
    for instr in ["DOCPROPERTY Title", "DOCPROPERTY Subject", r#"SUBJECT "Plan""#, "DOCPROPERTY Subject"] {
        s.run("insert.field", &serde_json::json!({"instr": instr, "result": "stale"})).unwrap();
    }
    s.run("references.updateFields", &serde_json::json!({})).unwrap();
    let got: Vec<String> = fields(&s).into_iter().map(|(_, r)| r).collect();
    // The SUBJECT field set the subject when it was inserted, so every Subject shows it.
    assert_eq!(got, [properties::UNKNOWN_DOC_PROPERTY, "Plan", "Plan", "Plan"]);
    s.run("file.properties", &serde_json::json!({"title": ""})).unwrap();
    s.run("references.updateFields", &serde_json::json!({})).unwrap();
    assert_eq!(fields(&s).first().map(|(_, r)| r.as_str()), Some(""));
    assert_eq!(s.doc.core.in_file.title, wordcraft_doc::InFile::Present);
}

/// The layout PDF export and printing use shows a header's FILENAME and USERNAME as the session
/// has them now, not the result stored in the file (Microsoft 365 Word's PDF export); the open
/// document keeps its stored results.
#[test]
fn output_header_footer_session_export_layout_shows_the_file_name() {
    use wordcraft_layout::display::{DisplayOptions, Draw, page_display};
    let (mut s, hdr) = header_fields_session(wordcraft_doc::Document::from_text("body"), &["FILENAME", "USERNAME"]);
    s.doc.last_section.headers.default = Some(hdr);
    s.path = Some(std::path::PathBuf::from("/home/user/docs/quarterly.docx"));
    s.author = "Ada Lovelace".into();
    let lay = s.export_layout();
    let page = lay.pages.first().expect("one page");
    let mut text = String::new();
    for d in page_display(&s.doc, page, &DisplayOptions::default()) {
        if let Draw::Glyphs { text: t, .. } = d {
            text.push_str(&t);
        }
    }
    assert!(text.contains("quarterly.docx"), "{text:?}");
    assert!(text.contains("Ada Lovelace"), "{text:?}");
    assert!(!text.contains("stale"), "{text:?}");
    assert!(story_fields(&s, StoryRef::Part(hdr)).iter().all(|(_, r)| r == "stale"), "the document keeps its results");
}

#[test]
fn quote_case_switch_follows_the_field_language() {
    let updated = |lang: &str| {
        let mut s = Session::new(wordcraft_doc::Document::new());
        s.run("review.language", &json!({"lang": lang, "default": true})).unwrap();
        s.run("insert.field", &json!({"instr": r#"QUOTE "istanbul" \* Upper"#, "result": "stale"})).unwrap();
        s.run("references.updateFields", &json!({})).unwrap();
        fields(&s).into_iter().map(|(_, result)| result).collect::<Vec<_>>()
    };
    assert_eq!(updated("tr-TR"), ["\u{130}STANBUL"], "Turkish capitalizes i as dotted I");
    assert_eq!(updated("en-US"), ["ISTANBUL"]);
}

#[test]
fn quote_update_preserves_unsupported_forms_and_locked_results() {
    let mut s = Session::new(wordcraft_doc::Document::new());
    let cases = [
        (r#"QUOTE "hello" \* Upper"#, "HELLO"),
        (r#"QUOTE "14 November 2026 21:07:09" \@ "dddd HH:mm:ss" \* Upper"#, "SATURDAY 21:07:09"),
        (r#"QUOTE "hello" \@ "d MMMM yyyy""#, "stale"),
        (r#"QUOTE "2026-02-30" \@ "yyyy""#, "stale"),
        (r#"QUOTE unquoted"#, "stale"),
        (r#"QUOTE { DATE }"#, "stale"),
        (r#"QUOTE "one" "two""#, "stale"),
        (r#"QUOTE "00:05" \@ "HH:mm" \# "0""#, "stale"),
        (r#"QUOTE "00:05" \@"#, "stale"),
    ];
    for (instr, _) in cases {
        s.run("insert.field", &json!({"instr": instr, "result": "stale"})).unwrap();
    }
    s.run("references.updateFields", &json!({})).unwrap();
    let results: Vec<String> = fields(&s).into_iter().map(|(_, result)| result).collect();
    assert_eq!(results, cases.map(|(_, expected)| expected));
    for path in s.doc.para_paths(StoryRef::Body) {
        for object in &mut s.doc.para_mut(StoryRef::Body, &path).unwrap().objects {
            if let InlineObject::Field { locked, result, .. } = object {
                *locked = true;
                *result = "locked".into();
            }
        }
    }
    s.run("references.updateFields", &json!({})).unwrap();
    assert!(fields(&s).iter().all(|(_, result)| result == "locked"));
}

#[test]
fn quote_date_picture_updates_in_a_header_story() {
    let (mut s, hdr) =
        header_fields_session(wordcraft_doc::Document::new(), &[r#"QUOTE "November 14, 2026 9:07 PM" \@ "HH:mm:ss""#, r#"QUOTE "hello" \* Upper"#]);
    s.run("references.updateFields", &json!({})).unwrap();
    let results: Vec<String> = story_fields(&s, StoryRef::Part(hdr)).into_iter().map(|(_, result)| result).collect();
    assert_eq!(results, ["21:07:00", "HELLO"]);
}

#[test]
fn empty_bookmark_refs_follow_set_order_and_format_the_value() {
    let mut p = wordcraft_doc::Paragraph::default();
    for name in ["who", "empty"] {
        for o in [InlineObject::BookmarkStart { name: name.into() }, InlineObject::BookmarkEnd { name: name.into() }] {
            p.insert_object(p.len(), o, &CharProps::default()).unwrap();
        }
    }
    for (instr, result) in [
        ("REF WHO", "OLD"),
        ("SET who first", "Stored first"),
        (r"REF who \* Upper", "OLD"),
        ("SET WHO second", "Stored second"),
        ("REF who", "OLD"),
        ("REF missing", "OLD"),
        ("REF empty", "OLD"),
    ] {
        p.insert_object(
            p.len(),
            InlineObject::Field {
                instr: instr.into(),
                result: result.into(),
                locked: false,
                dirty: false,
                code: false,
                form: String::new(),
                code_paras: None,
            },
            &CharProps::default(),
        )
        .unwrap();
    }
    let mut doc = wordcraft_doc::Document::new();
    doc.body = vec![wordcraft_doc::para_block(p)];
    let refs =
        |s: &Session| -> Vec<String> { fields(s).into_iter().filter(|(instr, _)| instr.starts_with("REF")).map(|(_, result)| result).collect() };
    let output = output_fields(&doc).unwrap();
    assert_eq!(refs(&Session::new(output)), ["Stored second", "STORED FIRST", "Stored second", fields::REFERENCE_NOT_FOUND, ""]);
    let mut s = Session::new(doc);
    s.run("references.updateFields", &json!({})).unwrap();
    assert_eq!(refs(&s), ["second", "FIRST", "second", fields::REFERENCE_NOT_FOUND, ""]);
}

/// #3129: a floating picture's caption goes in a text box right under it (over it with
/// Above), as wide as it and wrapped like it, not in a paragraph of the body. Captions in text
/// boxes count where they are anchored.
#[test]
fn caption_for_a_floating_picture_goes_in_a_text_box_under_it() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("Before\nAfter"));
    s.run("select.text", &json!({"text": "Before"})).unwrap();
    s.run("caret.end", &json!({})).unwrap();
    s.run("insert.shape", &json!({"kind": "ellipse", "width": 60, "height": 40})).unwrap();
    s.run("arrange.wrap", &json!({"wrap": "square"})).unwrap();
    let (at, _) = crate::cmd::objects::selected(&s).expect("the shape is selected");
    let end = Pos { off: at.off + OBJ.len_utf8(), ..at.clone() };
    let pic = s.layout().object(&at, 0).unwrap().rect;
    s.run("references.caption", &json!({"label": "Figure", "text": "Kiln"})).unwrap();
    assert_eq!(s.doc.body.len(), 2, "no caption paragraph in the body");
    let caption = |s: &Session| match s.doc.para_at(&end).and_then(|p| p.object_at(end.off)) {
        Some(InlineObject::Shape { kind: ShapeKind::TextBox, story: Some(id), fill: None, stroke: None, float, .. }) => (*id, float.wrap),
        o => panic!("no caption text box after the shape: {o:?}"),
    };
    let (id, wrap) = caption(&s);
    assert_eq!((s.doc.plain_text(StoryRef::Part(id)).as_str(), wrap), ("Figure 1: Kiln", Wrap::Square));
    assert_eq!(s.sel.focus.story, StoryRef::Part(id), "the caret is in the caption");
    let r = s.layout().object(&end, 0).unwrap().rect;
    assert!((r.x - pic.x).abs() < 0.5 && (r.w - pic.w).abs() < 0.5 && (r.y - pic.bottom()).abs() < 0.5, "{r:?} under {pic:?}");
    // The box is as tall as its line plus the caption paragraph's space after, which is part of
    // a box's text in Word (#6624).
    let story = StoryRef::Part(id);
    let line = s.layout().selection_rects(&s.doc, &s.doc.start_of(story), &s.doc.end_of(story), 0)[0].1;
    let after = s.doc.para_at(&s.doc.start_of(story)).map(|p| s.doc.styles.resolve_para(&p.props).space_after).unwrap();
    assert!((r.bottom() - (line.bottom() + after)).abs() < 0.5, "{r:?} fits {line:?} and {after} pt after");
    s.run("edit.undo", &json!({})).unwrap();
    assert!(s.doc.para_at(&end).and_then(|p| p.object_at(end.off)).is_none(), "one undo takes the caption away");
    s.run("edit.redo", &json!({})).unwrap();
    // A caption further on counts on; one above the picture counts first.
    s.sel = Selection::caret(Pos::body(1, 0));
    s.run("references.caption", &json!({"label": "Figure", "text": "Lid"})).unwrap();
    assert!(s.doc.plain_text(StoryRef::Body).contains("Figure 2: Lid"));
    s.sel = Selection { anchor: at.clone(), focus: end.clone() };
    s.run("references.caption", &json!({"label": "Figure", "text": "Top", "position": "above"})).unwrap();
    let (id, _) = caption(&s);
    assert_eq!(s.doc.plain_text(StoryRef::Part(id)), "Figure 1: Top");
    let r = s.layout().object(&end, 0).unwrap().rect;
    assert!((r.bottom() - pic.y).abs() < 0.5, "{r:?} over {pic:?}");
    assert!(s.doc.plain_text(StoryRef::Body).contains("Figure 3: Lid"));
    // In a text box, a floating shape's caption is a paragraph of the box: no box in a box.
    let mut s = Session::new(wordcraft_doc::Document::new());
    let id = s.run("insert.textBox", &json!({"width": 200, "height": 200})).unwrap()["story"].as_u64().unwrap() as u32;
    s.run("insert.shape", &json!({"kind": "ellipse", "width": 60, "height": 40})).unwrap();
    s.run("arrange.wrap", &json!({"wrap": "square"})).unwrap();
    s.run("references.caption", &json!({"label": "Figure", "text": "Kiln"})).unwrap();
    assert!(s.doc.plain_text(StoryRef::Part(id)).ends_with("Figure 1: Kiln"), "{:?}", s.doc.plain_text(StoryRef::Part(id)));
}

/// A floating shape that isn't laid out (hidden text) still gets its caption, as a paragraph.
#[test]
fn caption_for_a_floating_shape_left_out_of_the_layout_goes_next_to_it() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("Before"));
    s.run("select.text", &json!({"text": "Before"})).unwrap();
    s.run("caret.end", &json!({})).unwrap();
    s.run("insert.shape", &json!({"kind": "ellipse", "width": 60, "height": 40})).unwrap();
    s.run("arrange.wrap", &json!({"wrap": "square"})).unwrap();
    s.run("format.hidden", &json!({})).unwrap();
    s.run("references.caption", &json!({"label": "Figure", "text": "Kiln"})).unwrap();
    assert_eq!(s.doc.body.get(1).and_then(|b| b.as_para()).map(|p| p.plain_text()).as_deref(), Some("Figure 1: Kiln"));
}

/// #3129: a floating picture's caption takes its chapter number from the heading before its
/// anchor, as a caption in the text does.
#[test]
fn caption_for_a_floating_picture_shows_its_chapter_number() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("One\nKilns\nTwo\nLids"));
    for t in ["One", "Two"] {
        s.run("select.text", &json!({"text": t})).unwrap();
        s.run("styles.apply", &json!({"style": "Heading 1"})).unwrap();
    }
    s.run("select.text", &json!({"text": "Lids"})).unwrap();
    s.run("caret.end", &json!({})).unwrap();
    s.run("insert.shape", &json!({"kind": "ellipse", "width": 60, "height": 40})).unwrap();
    s.run("arrange.wrap", &json!({"wrap": "square"})).unwrap();
    s.run("references.caption", &json!({"label": "Figure", "text": "Lid", "chapter": 1})).unwrap();
    assert_eq!(s.doc.plain_text(s.sel.focus.story), "Figure 2-1: Lid");
}

/// #3620: linked TOCs used to enumerate every body bookmark for every heading.
#[test]
fn toc_hyperlinks_many_headings_do_not_rescan_bookmarks() {
    let n = 8000;
    let mut doc = wordcraft_doc::Document::new();
    doc.body = std::iter::once(para_block(Paragraph::new()))
        .chain((0..n).map(|i| para_block(Paragraph::with_text(&format!("Chapter {i}"), CharProps::default()).styled("Heading1"))))
        .collect();
    let mut s = Session::new(doc);
    let started = std::time::Instant::now();
    s.run("references.toc", &json!({"pageNumbers": false})).unwrap();
    let elapsed = started.elapsed();
    eprintln!("linked TOC with {n} headings: {elapsed:?}");
    // Leave headroom above the ~5-second fixed run; the old rescan took ~28 seconds.
    assert!(elapsed.as_secs_f32() < 20.0, "linked TOC took {elapsed:?}");
    let names: Vec<String> = s.doc.bookmarks().into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, (1..=n).map(|i| format!("_Toc{i:09}")).collect::<Vec<_>>());
    let links: Vec<String> = s
        .doc
        .body
        .iter()
        .filter_map(|b| b.as_para())
        .filter(|p| p.props.style.as_deref() == Some("TOC1"))
        .map(|p| p.runs.first().unwrap().props.link.clone().unwrap())
        .collect();
    assert_eq!(links, names.iter().map(|n| format!("#{n}")).collect::<Vec<_>>());
}

/// Existing bookmarks, including a reused mark after a page break, retain their identities.
#[test]
fn toc_hyperlinks_keep_existing_bookmarks_and_undo() {
    let mut doc = wordcraft_doc::Document::from_text("\n\u{000c}Reused\nFresh\nLast\nOther");
    for i in 1..=3 {
        doc.para_mut(StoryRef::Body, &Path::top(i)).unwrap().props.style = Some("Heading1".into());
    }
    for (i, start, name) in [(1, 1, "_Toc000000009"), (4, 0, "_Toc000000041"), (4, 0, "_TocNotNumeric"), (4, 0, "Visible")] {
        let end = doc.para(StoryRef::Body, &Path::top(i)).unwrap().len();
        doc.insert_object(&Pos::body(i, end), InlineObject::BookmarkEnd { name: name.into() }, &CharProps::default()).unwrap();
        doc.insert_object(&Pos::body(i, start), InlineObject::BookmarkStart { name: name.into() }, &CharProps::default()).unwrap();
    }
    let mut s = Session::new(doc);
    let original = s.doc.clone();
    let selection = s.sel.clone();
    s.run("references.toc", &json!({})).unwrap();
    let names = |s: &Session| s.doc.bookmarks().into_iter().map(|(name, _)| name).collect::<Vec<_>>();
    let expected = ["_Toc000000009", "_Toc000000042", "_Toc000000043", "Visible", "_TocNotNumeric", "_Toc000000041"];
    assert_eq!(names(&s), expected);
    let links: Vec<String> = s
        .doc
        .body
        .iter()
        .filter_map(|b| b.as_para())
        .filter(|p| p.props.style.as_deref() == Some("TOC1"))
        .map(|p| p.runs.first().unwrap().props.link.clone().unwrap())
        .collect();
    assert_eq!(links, ["#_Toc000000009", "#_Toc000000042", "#_Toc000000043"]);
    let regenerated = s.doc.clone();
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(s.doc, original);
    assert_eq!(s.sel, selection);
    s.run("edit.redo", &json!({})).unwrap();
    assert_eq!(s.doc, regenerated);
    s.run("references.updateToc", &json!({})).unwrap();
    assert_eq!(names(&s), expected, "refresh reuses every heading mark");
    // The single-heading Insert Link caller still allocates after all existing names.
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("text.newParagraph", &json!({})).unwrap();
    s.run("text.insert", &json!({"text": "New heading"})).unwrap();
    s.run("styles.apply", &json!({"style": "Heading 1"})).unwrap();
    let heading = s.sel.focus.path.last();
    s.run("caret.docStart", &json!({})).unwrap();
    s.run("insert.link", &json!({"heading": heading, "text": "Jump"})).unwrap();
    assert!(names(&s).contains(&"_Toc000000044".to_string()));
    let first = s.doc.body[0].as_para().unwrap();
    assert!(first.runs.iter().any(|r| r.props.link.as_deref() == Some("#_Toc000000044")));
}

/// F9 fills a body REF to a bookmark in a header, footer, footnote, endnote, comment or text box
/// with the bookmarked text, and a PAGEREF with the page Word gives (measured in Word for
/// Windows, every result stored as "stale"): a text box's anchor's page, a note's reference
/// mark's page (the endnote is referred to on page 2, the footnote on page 3), and 1 for a
/// header, footer or comment.
#[test]
fn update_fields_finds_bookmarks_outside_the_body() {
    let ns = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:v="urn:schemas-microsoft-com:vml""#;
    let mark = |name: &str, id: u32| {
        format!(r#"<w:bookmarkStart w:id="{id}" w:name="{name}"/><w:r><w:t>Target {name}</w:t></w:r><w:bookmarkEnd w:id="{id}"/>"#)
    };
    let field = |instr: &str| {
        format!(
            r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> {instr} </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>stale</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r>"#
        )
    };
    let names = ["HDR", "FTR", "FN", "EN", "CMT", "BOX", "BODY3"];
    let mut body: String =
        names.iter().map(|n| format!("<w:p>{}{}</w:p>", field(&format!("REF {n} \\h")), field(&format!("PAGEREF {n} \\h")))).collect();
    let page_break = r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#;
    let text_box = format!(
        r##"<w:r><w:pict><v:shape type="#_x0000_t202" style="position:absolute;margin-left:300pt;width:150pt;height:30pt"><v:textbox><w:txbxContent><w:p>{}</w:p></w:txbxContent></v:textbox></v:shape></w:pict></w:r>"##,
        mark("BOX", 6)
    );
    body.push_str(&format!(
        r#"{page_break}<w:p><w:r><w:t xml:space="preserve">Two </w:t></w:r><w:r><w:endnoteReference w:id="1"/></w:r></w:p>{page_break}"#
    ));
    body.push_str(&format!(
        r#"<w:p>{}{text_box}<w:r><w:footnoteReference w:id="1"/></w:r><w:commentRangeStart w:id="0"/><w:r><w:t>commented</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r></w:p>"#,
        mark("BODY3", 7)
    ));
    let document = format!(
        r#"<w:document {ns}><w:body>{body}<w:sectPr><w:headerReference w:type="default" r:id="rIdH"/><w:footerReference w:type="default" r:id="rIdF"/></w:sectPr></w:body></w:document>"#
    );
    let header = format!(r#"<w:hdr {ns}><w:p>{}</w:p></w:hdr>"#, mark("HDR", 1));
    let footer = format!(r#"<w:ftr {ns}><w:p>{}</w:p></w:ftr>"#, mark("FTR", 2));
    let footnotes =
        format!(r#"<w:footnotes {ns}><w:footnote w:id="1"><w:p><w:r><w:footnoteRef/></w:r>{}</w:p></w:footnote></w:footnotes>"#, mark("FN", 3));
    let endnotes = format!(r#"<w:endnotes {ns}><w:endnote w:id="1"><w:p><w:r><w:endnoteRef/></w:r>{}</w:p></w:endnote></w:endnotes>"#, mark("EN", 4));
    let comments = format!(r#"<w:comments {ns}><w:comment w:id="0" w:author="probe"><w:p>{}</w:p></w:comment></w:comments>"#, mark("CMT", 5));
    let rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let rels = format!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdH" Type="{rel}/header" Target="header1.xml"/><Relationship Id="rIdF" Type="{rel}/footer" Target="footer1.xml"/><Relationship Id="rIdN" Type="{rel}/footnotes" Target="footnotes.xml"/><Relationship Id="rIdE" Type="{rel}/endnotes" Target="endnotes.xml"/><Relationship Id="rIdC" Type="{rel}/comments" Target="comments.xml"/></Relationships>"#
    );
    let root = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let files = [
        ("_rels/.rels", root.to_string()),
        ("word/_rels/document.xml.rels", rels),
        ("word/document.xml", document),
        ("word/header1.xml", header),
        ("word/footer1.xml", footer),
        ("word/footnotes.xml", footnotes),
        ("word/endnotes.xml", endnotes),
        ("word/comments.xml", comments),
    ];
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, text) in &files {
        zw.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut zw, text.as_bytes()).unwrap();
    }
    let mut s = Session::new(crate::io::open_bytes("stories.docx", &zw.finish().unwrap().into_inner()).unwrap());
    assert_eq!(s.layout().pages.len(), 3);
    update_fields(&mut s).unwrap();
    let got: Vec<String> = fields(&s).into_iter().map(|(_, r)| r).collect();
    let pages = ["1", "1", "3", "2", "1", "3", "3"];
    let expected: Vec<String> = names.iter().zip(pages).flat_map(|(n, p)| [format!("Target {n}"), p.to_string()]).collect();
    assert_eq!(got, expected);
}

/// A bookmark ending in a later paragraph, in the body or a header, keeps its REF's result on F9:
/// Word shows its paragraphs as paragraphs of the result, which a field's one-paragraph result
/// can't hold, rather than the start paragraph's text alone. One ending in its own paragraph is
/// filled in.
#[test]
fn update_fields_keeps_references_to_bookmarks_spanning_paragraphs() {
    let mark = |name: &str, end: bool| {
        let name = name.to_string();
        if end { InlineObject::BookmarkEnd { name } } else { InlineObject::BookmarkStart { name } }
    };
    let para = |text: &str, before: Vec<InlineObject>, after: Vec<InlineObject>| {
        let mut p = wordcraft_doc::Paragraph::with_text(text, CharProps::default());
        // Each at the start, the last first, so they stand in order.
        for o in before.into_iter().rev() {
            p.insert_object(0, o, &CharProps::default()).unwrap();
        }
        for o in after {
            let at = p.len();
            p.insert_object(at, o, &CharProps::default()).unwrap();
        }
        wordcraft_doc::para_block(p)
    };
    let mut d = wordcraft_doc::Document::new();
    let header = d.add_part(
        wordcraft_doc::PartKind::Header,
        vec![para("one", vec![mark("Head", false)], vec![]), para("two", vec![], vec![mark("Head", true)])],
    );
    d.last_section.headers.default = Some(header);
    let field = |instr: &str| InlineObject::Field {
        instr: instr.into(),
        result: "stale".into(),
        locked: false,
        dirty: false,
        code: false,
        form: String::new(),
        code_paras: None,
    };
    d.body = vec![
        para("alpha", vec![mark("Span", false)], vec![]),
        para("beta", vec![], vec![mark("Span", true)]),
        para("gamma", vec![mark("Own", false)], vec![mark("Own", true)]),
        para("", vec![field("REF Span \\h"), field("REF Head \\h"), field("REF Own \\h"), field("REF Span \\h"), field("REF Own \\h")], vec![]),
    ];
    let mut s = Session::new(d);
    update_fields(&mut s).unwrap();
    let got: Vec<String> = fields(&s).into_iter().map(|(_, r)| r).collect();
    assert_eq!(got, ["stale", "stale", "gamma", "stale", "gamma"], "a second REF to each bookmark the same");
}

/// A TOC inserted before a heading leaves the caret at the heading's first character, past the
/// `_Toc` bookmark its entry links to: Delete then deletes that character, and the entry still
/// finds its heading (Delete at offset zero took the bookmark).
#[test]
fn the_caret_after_a_toc_sits_past_the_headings_bookmark() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("Kilns\nBody text."));
    s.run("para.style", &json!({"style": "Heading 1"})).unwrap();
    s.sel = Selection::caret(Pos { story: StoryRef::Body, path: Path::top(0), off: 0 });
    s.run("references.toc", &json!({"levels": 2})).unwrap();
    let heading = s.doc.para_at(&s.sel.focus).cloned().unwrap();
    assert_eq!(heading.plain_text(), "Kilns");
    let marks = |p: &Paragraph| p.objects.iter().filter(|o| matches!(o, InlineObject::BookmarkStart { .. })).count();
    assert_eq!(marks(&heading), 1, "the heading has its bookmark");
    s.run("text.delete", &json!({})).unwrap();
    let heading = s.doc.para_at(&s.sel.focus).cloned().unwrap();
    assert_eq!(heading.plain_text(), "ilns", "Delete took the first character");
    assert_eq!(marks(&heading), 1, "the bookmark stays");
}

/// Inserting a table of contents (Word itself warns when there's no heading yet, but still
/// creates an empty one) must leave the caret in a fresh paragraph just after it, like Word
/// does — not inside the table's own title, where typing the rest of the document (and later
/// updating the table) would splice stray text into unrelated paragraphs and blank the title.
#[test]
fn a_toc_inserted_before_any_headings_exist_leaves_the_caret_after_it() {
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.run("references.toc", &json!({"levels": 2})).unwrap();
    assert_eq!(s.sel.focus.path, Path::top(1), "the caret must land right after the table, not inside it");
    s.run("text.insert", &json!({"text": "\r"})).unwrap();
    s.run("para.style", &json!({"style": "Heading 1"})).unwrap();
    s.run("text.insert", &json!({"text": "Kilns\r"})).unwrap();
    s.run("para.style", &json!({"style": "Normal"})).unwrap();
    s.run("text.insert", &json!({"text": "Body text."})).unwrap();
    s.run("references.updateToc", &json!({})).unwrap();
    assert_eq!(
        s.doc.plain_text(StoryRef::Body).matches("Contents").count(),
        1,
        "the title stays where it was, it doesn't vanish and reappear elsewhere"
    );
    assert!(s.doc.plain_text(StoryRef::Body).contains("Body text."), "typed body content survives untouched");
    let heading = s.doc.body.iter().filter_map(|b| b.as_para()).find(|p| p.props.style.as_deref() == Some("Heading1"));
    assert_eq!(heading.map(|p| p.plain_text()), Some("Kilns".to_string()));
}

/// Inserting a table of contents in the middle of a document with the caret at the start of a
/// paragraph puts the table before that paragraph (#8768), with no blank paragraph after the
/// intro, the caret in the paragraph right after the table and the text around it unchanged.
#[test]
fn a_toc_inserted_in_the_middle_of_a_document_leaves_the_caret_after_it() {
    use super::toc::toc_range;
    let mut s = Session::new(wordcraft_doc::Document::from_text("Intro\nAfter TOC\nChapter One\nBody below."));
    s.run("select.text", &json!({"text": "Chapter One"})).unwrap();
    s.run("styles.apply", &json!({"style": "Heading 1"})).unwrap();
    s.sel = Selection::caret(Pos { story: StoryRef::Body, path: Path::top(1), off: 0 });
    s.run("references.toc", &json!({"levels": 2})).unwrap();
    let (start, end) = toc_range(&s).unwrap();
    assert_eq!(start, 1, "the TOC must immediately follow Intro without an extra blank paragraph");
    assert_eq!(s.doc.body[0].as_para().map(|p| p.plain_text()).as_deref(), Some("Intro"));
    assert_eq!(
        s.sel.focus,
        Pos { story: StoryRef::Body, path: Path::top(end + 1), off: 0 },
        "the caret must land in the paragraph right after the TOC"
    );
    let below: Vec<String> = s.doc.body[end + 1..].iter().filter_map(|b| b.as_para()).map(|p| p.plain_text()).collect();
    assert_eq!(below, ["After TOC", "Chapter One", "Body below."]);
}

/// A settings-based replacement of a table whose last entry is directly followed by a table
/// (nothing paragraph-shaped in between) must still land the caret in a real paragraph: the
/// block "after" the table isn't always a paragraph just because it exists.
#[test]
fn a_toc_replaced_right_before_a_table_still_lands_the_caret_in_a_paragraph() {
    use super::toc::toc_range;
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.run("references.toc", &json!({"levels": 2})).unwrap();
    s.run("insert.table", &json!({"rows": 1, "cols": 1})).unwrap();
    let (_, end) = toc_range(&s).unwrap();
    while s.doc.body.get(end + 1).is_some_and(|b| b.as_para().is_some_and(|p| p.is_empty())) {
        s.doc.remove_block(StoryRef::Body, &Path::top(end + 1)).unwrap();
    }
    assert!(matches!(&*s.doc.body[end + 1], Block::Table(_)), "test setup: a table must directly follow the table's entries");
    // Replacing the table's settings must still land the caret in a fresh paragraph right
    // after the table, not snap back into the table's own entries (a bogus position pointing
    // at the table gets silently corrected by `clamp_selection` to the nearest *preceding*
    // paragraph, so a weaker "is this some paragraph" check wouldn't catch the regression).
    s.run("references.toc", &json!({"levels": 3})).unwrap();
    let (_, new_end) = toc_range(&s).unwrap();
    assert_eq!(s.sel.focus.path, Path::top(new_end + 1), "the caret must land right after the table, not snap back into the table");
    assert!(matches!(&*s.doc.body[new_end + 1], Block::Para(_)));
}
