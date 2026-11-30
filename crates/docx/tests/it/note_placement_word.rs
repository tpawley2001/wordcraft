//! Footnote and endnote placement and number format as Word applies them to a DOCX (measured in
//! Microsoft 365 Word, compatibility mode 15): footnote placement comes from the section's
//! `w:footnotePr/w:pos` only (a document-level one in settings.xml is ignored), endnote placement
//! from the document-level `w:endnotePr/w:pos` only (a section-level one is ignored), and a
//! `bullet` number format (ECMA-376 Part 1 §17.11.17/§17.11.18) is treated as absent, so the kind's
//! default applies (footnotes 1, 2, 3; endnotes i, ii, iii).

use wordcraft_doc::Document;
use wordcraft_doc::section::{NoteOptions, NotePos, NumFormat};

const W: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;

const TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/><Override PartName="/word/footnotes.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml"/><Override PartName="/word/endnotes.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.endnotes+xml"/></Types>"#;

const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;

const DOC_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes" Target="footnotes.xml"/><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/endnotes" Target="endnotes.xml"/></Relationships>"#;

const PAGE: &str = r#"<w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/>"#;
const FN_SEP: &str = r#"<w:footnote w:id="-1"/><w:footnote w:id="0"/>"#;
const EN_SEP: &str = r#"<w:endnote w:id="-1"/><w:endnote w:id="0"/>"#;
const FN_REF: &str = r#"<w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:footnoteReference w:id="1"/></w:r>"#;
const EN_REF: &str = r#"<w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:endnoteReference w:id="1"/></w:r>"#;

fn notes(kind: &str, note_ref: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:{kind}s {W}><w:{kind} w:type="separator" w:id="-1"><w:p><w:r><w:separator/></w:r></w:p></w:{kind}><w:{kind} w:type="continuationSeparator" w:id="0"><w:p><w:r><w:continuationSeparator/></w:r></w:p></w:{kind}><w:{kind} w:id="1"><w:p><w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:{note_ref}/></w:r><w:r><w:t xml:space="preserve"> note</w:t></w:r></w:p></w:{kind}></w:{kind}s>"#
    )
}

/// A package: `settings` goes inside `w:settings` after the compatibility mode, `body` before the
/// last `w:sectPr`, `last_sect` inside it before the page size.
fn package(settings: &str, body: &str, last_sect: &str) -> Vec<u8> {
    let settings = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings {W}><w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="15"/></w:compat>{settings}</w:settings>"#
    );
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {W}><w:body>{body}<w:sectPr>{last_sect}{PAGE}</w:sectPr></w:body></w:document>"#
    );
    let foot = notes("footnote", "footnoteRef");
    let end = notes("endnote", "endnoteRef");
    super::fixtures::zip(&[
        ("[Content_Types].xml", TYPES.as_bytes()),
        ("_rels/.rels", ROOT_RELS.as_bytes()),
        ("word/_rels/document.xml.rels", DOC_RELS.as_bytes()),
        ("word/document.xml", doc.as_bytes()),
        ("word/settings.xml", settings.as_bytes()),
        ("word/footnotes.xml", foot.as_bytes()),
        ("word/endnotes.xml", end.as_bytes()),
    ])
}

fn open(bytes: &[u8]) -> Document {
    wordcraft_docx::read(bytes).unwrap()
}

/// The options in effect in each section, in order.
fn options(d: &Document, endnote: bool) -> Vec<NoteOptions> {
    d.sections().iter().map(|(_, s)| d.note_options(s, endnote)).collect()
}

fn para(text: &str, note: &str) -> String {
    format!(r#"<w:p><w:r><w:t>{text}</w:t></w:r>{note}</w:p>"#)
}

/// A paragraph ending section 1 (next page), with `sect` inside its `w:sectPr`.
fn section_break(sect: &str) -> String {
    format!(r#"<w:p><w:pPr><w:sectPr>{sect}<w:type w:val="nextPage"/>{PAGE}</w:sectPr></w:pPr></w:p>"#)
}

/// Probe a: settings endnotePr pos = sectEnd, no section-level pos: Word puts the endnote at the
/// end of section 1.
#[test]
fn document_level_endnote_section_end_is_used() {
    let settings = format!(r#"<w:footnotePr>{FN_SEP}</w:footnotePr><w:endnotePr><w:pos w:val="sectEnd"/>{EN_SEP}</w:endnotePr>"#);
    let body = format!("{}{}{}", para("SECTIONONE", EN_REF), section_break(""), para("SECTIONTWO", ""));
    let d = open(&package(&settings, &body, ""));
    let o = options(&d, true);
    assert_eq!(o.len(), 2);
    assert!(o.iter().all(|o| o.pos == NotePos::SectEnd), "{o:?}");
}

/// Probe d: sectEnd only in both sections' endnotePr: Word ignores it and puts the endnote at the
/// end of the document.
#[test]
fn section_level_endnote_position_is_ignored() {
    let settings = format!(r#"<w:footnotePr>{FN_SEP}</w:footnotePr><w:endnotePr>{EN_SEP}</w:endnotePr>"#);
    let sect = r#"<w:endnotePr><w:pos w:val="sectEnd"/></w:endnotePr>"#;
    let body = format!("{}{}{}", para("SECTIONONE", EN_REF), section_break(sect), para("SECTIONTWO", ""));
    let d = open(&package(&settings, &body, sect));
    let o = options(&d, true);
    assert_eq!(o.len(), 2);
    assert!(o.iter().all(|o| o.pos == NotePos::DocEnd), "{o:?}");
}

/// Probe b: settings footnotePr pos = beneathText only: Word puts the footnote at the page bottom.
#[test]
fn document_level_footnote_position_is_ignored() {
    let settings = format!(r#"<w:footnotePr><w:pos w:val="beneathText"/>{FN_SEP}</w:footnotePr><w:endnotePr>{EN_SEP}</w:endnotePr>"#);
    let d = open(&package(&settings, &para("BODYTEXT", FN_REF), ""));
    assert_eq!(options(&d, false)[0].pos, NotePos::PageBottom);
}

/// Probe c: the section's footnotePr pos = beneathText: Word puts the footnote beneath the text.
#[test]
fn section_level_footnote_position_is_used() {
    let settings = format!(r#"<w:footnotePr>{FN_SEP}</w:footnotePr><w:endnotePr>{EN_SEP}</w:endnotePr>"#);
    let sect = r#"<w:footnotePr><w:pos w:val="beneathText"/></w:footnotePr>"#;
    let d = open(&package(&settings, &para("BODYTEXT", FN_REF), sect));
    assert_eq!(options(&d, false)[0].pos, NotePos::BeneathText);
}

/// Probe e: a section's footnote numFmt = bullet: Word numbers the footnote 1.
#[test]
fn section_level_bullet_format_falls_back_to_decimal() {
    let settings = format!(r#"<w:footnotePr>{FN_SEP}</w:footnotePr><w:endnotePr>{EN_SEP}</w:endnotePr>"#);
    let sect = r#"<w:footnotePr><w:numFmt w:val="bullet"/></w:footnotePr>"#;
    let d = open(&package(&settings, &para("BODYTEXT", FN_REF), sect));
    assert_eq!(options(&d, false)[0].num_fmt, NumFormat::Decimal);
}

/// Probe f: document-level numFmt = bullet for both kinds: Word numbers the footnote 1 and the
/// endnote i (each kind's default).
#[test]
fn document_level_bullet_format_falls_back_to_each_kinds_default() {
    let settings =
        format!(r#"<w:footnotePr><w:numFmt w:val="bullet"/>{FN_SEP}</w:footnotePr><w:endnotePr><w:numFmt w:val="bullet"/>{EN_SEP}</w:endnotePr>"#);
    let d = open(&package(&settings, &para("BODYTEXT", &format!("{FN_REF}{EN_REF}")), ""));
    assert_eq!(options(&d, false)[0].num_fmt, NumFormat::Decimal);
    assert_eq!(options(&d, true)[0].num_fmt, NumFormat::LowerRoman);
}

/// A non-bullet document-level footnote format still applies (unchanged behaviour).
#[test]
fn document_level_non_bullet_format_still_applies() {
    let settings = format!(r#"<w:footnotePr><w:numFmt w:val="upperRoman"/>{FN_SEP}</w:footnotePr><w:endnotePr>{EN_SEP}</w:endnotePr>"#);
    let d = open(&package(&settings, &para("BODYTEXT", FN_REF), ""));
    assert_eq!(options(&d, false)[0].num_fmt, NumFormat::UpperRoman);
}

/// Saving probe b and opening it again must not turn the ignored placement on.
#[test]
fn ignored_footnote_position_stays_ignored_after_a_save() {
    let settings = format!(r#"<w:footnotePr><w:pos w:val="beneathText"/>{FN_SEP}</w:footnotePr><w:endnotePr>{EN_SEP}</w:endnotePr>"#);
    let d = open(&package(&settings, &para("BODYTEXT", FN_REF), ""));
    let back = open(&wordcraft_docx::write(&d).unwrap());
    assert_eq!(options(&back, false)[0].pos, NotePos::PageBottom);
}
