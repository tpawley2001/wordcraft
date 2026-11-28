//! A document without separator stories of its own lays its note separators out as one Normal
//! line with no space before or after. On save the default separator paragraph is written into
//! footnotes.xml / endnotes.xml (ECMA-376 Part 1 §17.11.1, §17.11.2); it must turn off the space
//! before and after it would otherwise inherit from the Normal style (§17.3.1.33, §17.7.2), or
//! the reopened file loses that room on every page with a note and holds less text per page.
use std::io::{Cursor, Read, Write};

use wordcraft_doc::{Blocks, Document, Paragraph};

const W_NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;
const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;

fn zip(entries: &[(&str, &str)]) -> Vec<u8> {
    let mut zw = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, text) in entries {
        zw.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(text.as_bytes()).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

/// A package with one footnote and one endnote whose Normal style has `normal_spacing` as its
/// `w:spacing` attributes. `sep_ppr` is the separator paragraph's `w:pPr` content, or `None` for
/// no separator stories at all.
fn package(normal_spacing: &str, sep_ppr: Option<&str>) -> Vec<u8> {
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {W_NS}><w:body><w:p><w:r><w:t>Text</w:t></w:r><w:r><w:footnoteReference w:id="1"/></w:r><w:r><w:endnoteReference w:id="1"/></w:r></w:p></w:body></w:document>"#
    );
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes" Target="footnotes.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/endnotes" Target="endnotes.xml"/><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/><Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#;
    let styles = format!(
        r#"<w:styles {W_NS}><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:pPr><w:spacing {normal_spacing}/></w:pPr><w:rPr><w:sz w:val="20"/></w:rPr></w:style></w:styles>"#
    );
    let (settings, notes) = match sep_ppr {
        Some(ppr) => {
            let settings = format!(
                r#"<w:settings {W_NS}><w:footnotePr><w:footnote w:id="-1"/><w:footnote w:id="0"/></w:footnotePr><w:endnotePr><w:endnote w:id="-1"/><w:endnote w:id="0"/></w:endnotePr></w:settings>"#
            );
            let ppr = ppr.to_string();
            (settings, Some(ppr))
        }
        None => (format!(r#"<w:settings {W_NS}/>"#), None),
    };
    let part = |root: &str, tag: &str| {
        let seps = match &notes {
            Some(ppr) => format!(
                r#"<w:{tag} w:type="separator" w:id="-1"><w:p><w:pPr>{ppr}</w:pPr><w:r><w:separator/></w:r></w:p></w:{tag}><w:{tag} w:type="continuationSeparator" w:id="0"><w:p><w:pPr>{ppr}</w:pPr><w:r><w:continuationSeparator/></w:r></w:p></w:{tag}>"#
            ),
            None => String::new(),
        };
        format!(r#"<w:{root} {W_NS}>{seps}<w:{tag} w:id="1"><w:p><w:r><w:t xml:space="preserve"> The note.</w:t></w:r></w:p></w:{tag}></w:{root}>"#)
    };
    let foot = part("footnotes", "footnote");
    let end = part("endnotes", "endnote");
    zip(&[
        ("_rels/.rels", ROOT_RELS),
        ("word/document.xml", &doc),
        ("word/_rels/document.xml.rels", rels),
        ("word/styles.xml", &styles),
        ("word/footnotes.xml", &foot),
        ("word/endnotes.xml", &end),
        ("word/settings.xml", &settings),
    ])
}

fn part(bytes: &[u8], name: &str) -> String {
    let mut z = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut s = String::new();
    z.by_name(name).unwrap().read_to_string(&mut s).unwrap();
    s
}

/// The `w:spacing` element of the first paragraph of the `kind` story in a notes part.
fn sep_spacing(xml: &str, tag: &str, kind: &str) -> String {
    let open = format!(r#"<w:{tag} w:type="{kind}""#);
    let start = xml.find(&open).unwrap_or_else(|| panic!("no {kind} story in {xml}"));
    let end = start + xml[start..].find(&format!("</w:{tag}>")).unwrap();
    let story = &xml[start..end];
    let s = story.find("<w:spacing").unwrap_or_else(|| panic!("no w:spacing on the {kind} paragraph: {story}"));
    let e = s + story[s..].find('>').unwrap();
    story[s..=e].to_string()
}

fn first(b: &Option<Blocks>) -> Paragraph {
    b.as_ref().expect("a separator story").first().and_then(|b| b.as_para()).unwrap().clone()
}

fn seps(d: &Document) -> [(&'static str, Paragraph); 4] {
    [
        ("footnote separator", first(&d.footnote_separators.separator)),
        ("footnote continuation separator", first(&d.footnote_separators.continuation_separator)),
        ("endnote separator", first(&d.endnote_separators.separator)),
        ("endnote continuation separator", first(&d.endnote_separators.continuation_separator)),
    ]
}

const SPACED: &str = r#"w:before="120" w:after="120""#;
const AUTO: &str = r#"w:beforeAutospacing="1" w:afterAutospacing="1""#;

const PARTS: [(&str, &str); 2] = [("word/footnotes.xml", "footnote"), ("word/endnotes.xml", "endnote")];
const KINDS: [&str; 2] = ["separator", "continuationSeparator"];

#[test]
fn default_separators_are_saved_with_no_space_before() {
    let d = wordcraft_docx::read(&package(SPACED, None)).unwrap();
    assert!(d.footnote_separators.separator.is_none(), "precondition: no separator story of its own");
    let out = wordcraft_docx::write(&d).unwrap();
    for (name, tag) in PARTS {
        let xml = part(&out, name);
        for kind in KINDS {
            let sp = sep_spacing(&xml, tag, kind);
            assert!(sp.contains(r#"w:before="0""#), "{name} {kind}: {sp}");
            assert!(sp.contains(r#"w:after="0""#), "{name} {kind}: {sp}");
        }
    }
}

#[test]
fn default_separators_reopen_with_no_space_before() {
    let d = wordcraft_docx::read(&package(SPACED, None)).unwrap();
    let again = wordcraft_docx::read(&wordcraft_docx::write(&d).unwrap()).unwrap();
    for (what, p) in seps(&again) {
        assert_eq!(p.props.space_before, Some(0.0), "{what}");
        assert_eq!(p.props.space_after, Some(0.0), "{what}");
    }
}

#[test]
fn default_separators_turn_off_inherited_autospacing() {
    let d = wordcraft_docx::read(&package(AUTO, None)).unwrap();
    let out = wordcraft_docx::write(&d).unwrap();
    for (name, tag) in PARTS {
        let xml = part(&out, name);
        for kind in KINDS {
            let sp = sep_spacing(&xml, tag, kind);
            for bad in [r#"w:beforeAutospacing="1""#, r#"w:beforeAutospacing="true""#, r#"w:afterAutospacing="1""#, r#"w:afterAutospacing="true""#] {
                assert!(!sp.contains(bad), "{name} {kind}: {sp}");
            }
            assert!(sp.contains(r#"w:before="0""#), "{name} {kind}: {sp}");
            for attr in ["w:beforeAutospacing", "w:afterAutospacing"] {
                let off = [format!(r#"{attr}="0""#), format!(r#"{attr}="false""#)];
                assert!(off.iter().any(|o| sp.contains(o.as_str())), "{name} {kind}: {attr} off expected: {sp}");
            }
        }
    }
    let again = wordcraft_docx::read(&out).unwrap();
    for (what, p) in seps(&again) {
        assert_ne!(p.props.space_before_auto, Some(true), "{what}");
        assert_ne!(p.props.space_after_auto, Some(true), "{what}");
    }
}

#[test]
fn own_separator_spacing_is_kept() {
    let d = wordcraft_docx::read(&package(SPACED, Some(r#"<w:spacing w:before="240" w:after="0"/>"#))).unwrap();
    assert!(d.footnote_separators.separator.is_some(), "precondition: the file's own separator story");
    let out = wordcraft_docx::write(&d).unwrap();
    for (name, tag) in PARTS {
        let xml = part(&out, name);
        for kind in KINDS {
            let sp = sep_spacing(&xml, tag, kind);
            assert!(sp.contains(r#"w:before="240""#), "{name} {kind}: {sp}");
        }
    }
}
