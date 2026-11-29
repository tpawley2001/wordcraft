//! A `w:pStyle` or `w:rStyle` naming a style the file doesn't define is ignored (ECMA-376
//! §17.7.4.17): the paragraph takes the default paragraph style, the run no character style, as
//! Word reads it (measured in Word 16.0.20625), even though WordCraft offers its built-in Heading 1,
//! Strong, ... in the gallery. Fixtures are hand-written.
//!
//! The rule touches only ids the reader's built-in styles would otherwise resolve; an id nothing
//! defines is kept by name (`it::undefined_style`).

use std::io::Write;

use wordcraft_doc::Document;
use wordcraft_doc::para::{InlineObject, Paragraph};
use wordcraft_doc::props::VertAlign;

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn zip(entries: &[(&str, String)]) -> Vec<u8> {
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        zw.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(bytes.as_bytes()).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

/// A package with `body`, the styles part holding `styles` (none when `None`) and a footnotes part
/// holding `footnotes` (none when `None`).
fn docx(body: &str, styles: Option<&str>, footnotes: Option<&str>) -> Vec<u8> {
    let root = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let mut rels = String::new();
    let mut entries = vec![("_rels/.rels", root.to_string())];
    if let Some(s) = styles {
        rels.push_str(&format!(r#"<Relationship Id="rS" Type="{REL}/styles" Target="styles.xml"/>"#));
        entries.push((
            "word/styles.xml",
            format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="{W}"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial"/><w:sz w:val="22"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults>{s}</w:styles>"#
            ),
        ));
    }
    if let Some(f) = footnotes {
        rels.push_str(&format!(r#"<Relationship Id="rF" Type="{REL}/footnotes" Target="footnotes.xml"/>"#));
        entries.push((
            "word/footnotes.xml",
            format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:footnotes xmlns:w="{W}">{f}</w:footnotes>"#),
        ));
    }
    entries.push((
        "word/_rels/document.xml.rels",
        format!(r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{rels}</Relationships>"#),
    ));
    entries.push((
        "word/document.xml",
        format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{W}"><w:body>{body}</w:body></w:document>"#),
    ));
    zip(&entries)
}

const NORMAL: &str = r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>"#;

fn para(style: &str, text: &str) -> String {
    format!(r#"<w:p><w:pPr><w:pStyle w:val="{style}"/></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#)
}

fn body() -> String {
    let mut b: String = ["Heading1", "Title", "Heading2", "NoSuchStyle"].iter().map(|s| para(s, s)).collect();
    b.push_str(r#"<w:p><w:r><w:rPr><w:rStyle w:val="Strong"/></w:rPr><w:t>Strong</w:t></w:r></w:p>"#);
    b
}

fn find<'a>(d: &'a Document, text: &str) -> &'a Paragraph {
    d.body.iter().filter_map(|b| b.as_para()).find(|p| p.text == text).unwrap_or_else(|| panic!("no paragraph {text:?}"))
}

/// Every paragraph of [`body`] reads as plain body text.
fn assert_all_plain(d: &Document) {
    for text in ["Heading1", "Title", "Heading2", "NoSuchStyle", "Strong"] {
        let p = find(d, text);
        // A built-in id is dropped; an id WordCraft doesn't know either is kept for the round
        // trip (`it::undefined_style`) and resolves as the default style all the same.
        let expected = (text == "NoSuchStyle").then_some(text);
        assert_eq!(p.props.style.as_deref(), expected, "{text}: paragraph style");
        let run = &p.runs[0].props;
        assert_eq!(run.style, None, "{text}: no character style");
        let rc = d.styles.resolve_char(p.props.style.as_deref(), run);
        let body = d.styles.resolve_char(None, &Default::default());
        assert_eq!(rc.size, body.size, "{text}: body size");
        assert!(!rc.bold, "{text}: not bold");
        let rp = d.styles.resolve_para(&p.props);
        assert_eq!(rp.space_before, d.styles.resolve_para(&Default::default()).space_before, "{text}: body spacing");
    }
}

#[test]
fn undefined_styles_read_as_plain_text() {
    let d = wordcraft_docx::read(&docx(&body(), Some(NORMAL), None)).unwrap();
    assert_all_plain(&d);
}

#[test]
fn without_a_styles_part_every_reference_is_ignored() {
    let d = wordcraft_docx::read(&docx(&body(), None, None)).unwrap();
    assert_all_plain(&d);
}

#[test]
fn a_style_the_file_defines_is_kept() {
    let styles = format!(
        r#"{NORMAL}<w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/><w:basedOn w:val="Normal"/><w:rPr><w:i/><w:sz w:val="40"/></w:rPr></w:style>"#
    );
    let b = format!("{}{}", para("Heading1", "one"), para("Heading2", "two"));
    let d = wordcraft_docx::read(&docx(&b, Some(&styles), None)).unwrap();
    let two = find(&d, "two");
    assert_eq!(two.props.style.as_deref(), Some("Heading2"));
    let rc = d.styles.resolve_char(two.props.style.as_deref(), &two.runs[0].props);
    assert!(rc.italic);
    assert_eq!(rc.size, 20.0);
    let one = find(&d, "one");
    assert_eq!(one.props.style, None);
    let rc = d.styles.resolve_char(None, &one.runs[0].props);
    assert!(!rc.italic && rc.size < 20.0, "the undefined Heading 1 is plain");
}

/// The body's reference mark and the note's own mark, as Word draws them (vertical alignment).
fn note_marks(styles: &str) -> Vec<(Option<String>, VertAlign)> {
    let d = wordcraft_docx::read(&note_docx(styles)).unwrap();
    let saved = wordcraft_docx::read(&wordcraft_docx::write(&d).unwrap()).unwrap();
    let marks = marks_of(&d);
    assert_eq!(marks_of(&saved), marks, "the same after a save");
    marks
}

fn note_docx(styles: &str) -> Vec<u8> {
    let mark = r#"<w:rPr><w:rStyle w:val="FootnoteReference"/></w:rPr>"#;
    let b = format!(r#"<w:p><w:r><w:t>Text</w:t></w:r><w:r>{mark}<w:footnoteReference w:id="1"/></w:r></w:p>"#);
    let f =
        format!(r#"<w:footnote w:id="1"><w:p><w:r>{mark}<w:footnoteRef/></w:r><w:r><w:t xml:space="preserve"> Note.</w:t></w:r></w:p></w:footnote>"#);
    docx(&b, Some(styles), Some(&f))
}

fn marks_of(d: &Document) -> Vec<(Option<String>, VertAlign)> {
    let paras = d.body.iter().chain(d.parts.values().flat_map(|part| part.blocks.iter())).filter_map(|b| b.as_para());
    let marks: Vec<_> = paras
        .flat_map(|p| p.objects_with_offsets().filter(|(_, o)| matches!(o, InlineObject::NoteRef { .. })).map(move |(at, _)| (p, p.props_at(at + 1))))
        .map(|(p, r)| (r.style.clone(), d.styles.resolve_char(p.props.style.as_deref(), r).vert_align))
        .collect();
    assert_eq!(marks.len(), 2, "a mark in the body and one in the note");
    marks
}

#[test]
fn an_undefined_note_reference_style_leaves_the_marks_on_the_baseline() {
    // The id isn't a gallery style, so it is kept by name for the round trip, but nothing
    // defines it: the marks are drawn full size on the baseline, as in Word.
    for (style, align) in note_marks(NORMAL) {
        assert_eq!(style.as_deref(), Some("FootnoteReference"));
        assert_eq!(align, VertAlign::Baseline);
    }
    let defined = format!(
        r#"{NORMAL}<w:style w:type="character" w:styleId="FootnoteReference"><w:name w:val="footnote reference"/><w:rPr><w:vertAlign w:val="superscript"/></w:rPr></w:style>"#
    );
    for (style, align) in note_marks(&defined) {
        assert_eq!(style.as_deref(), Some("FootnoteReference"));
        assert_eq!(align, VertAlign::Superscript);
    }
}

#[test]
fn styles_found_by_name_or_renamed_default_are_kept() {
    let styles = r#"<w:style w:type="paragraph" w:default="1" w:styleId="Standard"><w:name w:val="Normal"/><w:rPr><w:sz w:val="30"/></w:rPr></w:style><w:style w:type="paragraph"><w:name w:val="EmptyCellLayoutStyle"/><w:rPr><w:b/></w:rPr></w:style>"#;
    let b = format!("{}{}", para("EmptyCellLayoutStyle", "empty"), para("Standard", "standard"));
    let d = wordcraft_docx::read(&docx(&b, Some(styles), None)).unwrap();
    let empty = find(&d, "empty");
    assert_eq!(empty.props.style.as_deref(), Some("EmptyCellLayoutStyle"));
    assert!(d.styles.resolve_char(empty.props.style.as_deref(), &empty.runs[0].props).bold);
    let standard = find(&d, "standard");
    assert!(standard.props.style.as_deref().is_none_or(|s| s == "Normal"), "{:?}", standard.props.style);
    assert_eq!(d.styles.resolve_char(standard.props.style.as_deref(), &standard.runs[0].props).size, 15.0);
}

#[test]
fn round_trip_keeps_the_paragraph_plain_and_the_gallery_full() {
    let d = wordcraft_docx::read(&docx(&body(), Some(NORMAL), None)).unwrap();
    assert!(d.styles.get("Heading1").is_some(), "Heading 1 can still be applied");
    let back = wordcraft_docx::read(&wordcraft_docx::write(&d).unwrap()).unwrap();
    let p = find(&back, "Heading1");
    assert!(p.props.style.as_deref().is_none_or(|s| s == "Normal"), "{:?}", p.props.style);
    let rc = back.styles.resolve_char(p.props.style.as_deref(), &p.runs[0].props);
    assert!(!rc.bold && rc.size < 12.0, "still plain: {} pt", rc.size);
    assert!(back.styles.get("Heading1").is_some(), "Heading 1 is still in the style sheet");
}
