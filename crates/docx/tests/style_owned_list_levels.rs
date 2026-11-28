//! A list level belongs to one paragraph style (ECMA-376 §17.9.23 `w:pStyle` in `w:lvl`, §17.3.1.19
//! `w:numPr` in a style). Word labels and counts a paragraph that gets its list from a style only when
//! that style owns the level (the style the level names, else the first style in styles.xml carrying
//! the list at that level) or is based on the owner; direct numbering always counts. Other paragraphs
//! keep the level's indents but show no number. Expected labels are what Word drew for the same
//! structures. Fixtures are hand-written.

use std::io::Write;

use wordcraft_doc::Document;
use wordcraft_doc::numbering::{Counters, ListOwners};

const W: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;

fn docx(styles: &str, numbering: &str, body: &str) -> Vec<u8> {
    let ct = r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/></Types>"#;
    let root = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let rels = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="numbering.xml"/></Relationships>"#;
    let doc = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {W}><w:body>{body}</w:body></w:document>"#);
    let styles = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles {W}><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>{styles}</w:styles>"#
    );
    let numbering = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:numbering {W}>{numbering}</w:numbering>"#);
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, xml) in [
        ("[Content_Types].xml", ct.to_string()),
        ("_rels/.rels", root.to_string()),
        ("word/_rels/document.xml.rels", rels.to_string()),
        ("word/document.xml", doc),
        ("word/styles.xml", styles),
        ("word/numbering.xml", numbering),
    ] {
        zw.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(xml.as_bytes()).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

/// A paragraph style; `num` = (numId, ilvl) in its own numPr.
fn style(id: &str, based_on: Option<&str>, num: Option<(u32, Option<u8>)>) -> String {
    let based = based_on.map(|b| format!(r#"<w:basedOn w:val="{b}"/>"#)).unwrap_or_default();
    let np = num
        .map(|(n, l)| {
            let ilvl = l.map(|l| format!(r#"<w:ilvl w:val="{l}"/>"#)).unwrap_or_default();
            format!(r#"<w:pPr><w:numPr>{ilvl}<w:numId w:val="{n}"/></w:numPr></w:pPr>"#)
        })
        .unwrap_or_default();
    format!(r#"<w:style w:type="paragraph" w:styleId="{id}"><w:name w:val="{id}"/>{based}{np}</w:style>"#)
}

/// An abstract list: per level (0..levels) its label prefix and the style it names.
fn abstract_num(id: u32, prefix: &str, levels: &[Option<&str>]) -> String {
    let lvls: String = levels
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let ps = s.map(|s| format!(r#"<w:pStyle w:val="{s}"/>"#)).unwrap_or_default();
            let left = 720 * (i + 1);
            format!(
                r#"<w:lvl w:ilvl="{i}"><w:start w:val="1"/><w:numFmt w:val="decimal"/>{ps}<w:lvlText w:val="{prefix}{i}-%{n}"/><w:pPr><w:ind w:left="{left}" w:hanging="720"/></w:pPr></w:lvl>"#,
                n = i + 1
            )
        })
        .collect();
    format!(r#"<w:abstractNum w:abstractNumId="{id}">{lvls}</w:abstractNum>"#)
}

fn num(id: u32, abs: u32) -> String {
    format!(r#"<w:num w:numId="{id}"><w:abstractNumId w:val="{abs}"/></w:num>"#)
}

/// A body paragraph with style `s` and optional direct numPr (numId, ilvl).
fn para(s: &str, direct: Option<(u32, Option<u8>)>, text: &str) -> String {
    let np = direct
        .map(|(n, l)| {
            let ilvl = l.map(|l| format!(r#"<w:ilvl w:val="{l}"/>"#)).unwrap_or_default();
            format!(r#"<w:numPr>{ilvl}<w:numId w:val="{n}"/></w:numPr>"#)
        })
        .unwrap_or_default();
    format!(r#"<w:p><w:pPr><w:pStyle w:val="{s}"/>{np}</w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#)
}

/// Each body paragraph's label as Word would draw it (None = no number).
fn labels(d: &Document) -> Vec<Option<String>> {
    let owners = ListOwners::new(&d.styles, &d.numbering);
    let mut c = Counters::default();
    d.body
        .iter()
        .filter_map(|b| b.as_para())
        .map(|p| owners.counted_numbering(&d.styles, &p.props).and_then(|n| c.next_label(&d.numbering, n.num, n.level)).map(|l| l.0))
        .collect()
}

fn s(v: &str) -> Option<String> {
    Some(v.to_string())
}

/// Read, check the labels, save, read again and check them again (style numPr kept on save).
fn check(bytes: &[u8], want: &[Option<String>]) -> Document {
    let d = wordcraft_docx::read(bytes).unwrap();
    assert_eq!(labels(&d), want);
    let back = wordcraft_docx::read(&wordcraft_docx::write(&d).unwrap()).unwrap();
    assert_eq!(labels(&back), want, "after a save");
    d
}

#[test]
fn a_level_named_by_a_style_numbers_only_that_style_and_its_children() {
    let styles = [
        style("LinkA", None, Some((100, None))),
        style("OtherNoIlvl", None, Some((100, None))),
        style("OtherIlvl0", None, Some((100, Some(0)))),
        style("OtherIlvl1", None, Some((100, Some(1)))),
        style("DerivedA", Some("LinkA"), None),
        style("OtherInst", None, Some((101, None))),
        style("LinkL2", None, Some((100, Some(0)))),
        style("LinkL3", None, Some((100, None))),
        style("Plain", None, None),
    ]
    .concat();
    let numbering = format!("{}{}{}", abstract_num(0, "A", &[Some("LinkA"), None, Some("LinkL2"), Some("LinkL3")]), num(100, 0), num(101, 0));
    let body = [
        para("OtherNoIlvl", None, "before any LinkA"),
        para("LinkA", None, "a"),
        para("OtherNoIlvl", None, "same list, no ilvl"),
        para("LinkA", None, "b"),
        para("OtherIlvl0", None, "same list, ilvl 0"),
        para("OtherIlvl1", None, "level 1 names no style"),
        para("DerivedA", None, "based on LinkA"),
        para("OtherInst", None, "second num on the same abstract list"),
        para("LinkL2", None, "level 2 names it, its numPr says ilvl 0"),
        para("LinkL3", None, "level 3 names it, no ilvl"),
        para("Plain", Some((100, Some(0))), "direct"),
        para("OtherNoIlvl", Some((100, Some(0))), "direct on a non-owner"),
        para("OtherNoIlvl", Some((100, None)), "direct, no ilvl"),
        para("LinkA", None, "c"),
    ]
    .concat();
    let want = [None, s("A0-1"), None, s("A0-2"), None, s("A1-1"), s("A0-3"), None, None, None, s("A0-4"), s("A0-5"), s("A0-6"), s("A0-7")];
    check(&docx(&styles, &numbering, &body), &want);
}

#[test]
fn without_a_named_style_the_first_style_in_the_sheet_owns_the_level() {
    let styles = [
        // C: FirstC comes first in the sheet.
        style("FirstC", None, Some((102, None))),
        style("SecondC", None, Some((102, None))),
        // D: the second style in the sheet is used first in the body.
        style("DZebra", None, Some((110, None))),
        style("DAlpha", None, Some((110, None))),
        // G: the owner is used by no paragraph.
        style("GAlphaUnused", None, Some((113, None))),
        style("GZebra", None, Some((113, None))),
        // H: a style based on the owner, repeating its numPr, counts too.
        style("HBase", None, Some((114, None))),
        style("HDerived", Some("HBase"), Some((114, None))),
        // J: level 0 names JLinked; level 1 names none, so its first style in the sheet owns it.
        style("JLinked", None, Some((116, None))),
        style("OtherIlvl1", None, Some((116, Some(1)))),
        style("OtherIlvl1B", None, Some((116, Some(1)))),
    ]
    .concat();
    let numbering = [
        abstract_num(2, "C", &[None, None]),
        abstract_num(10, "D", &[None]),
        abstract_num(13, "G", &[None]),
        abstract_num(14, "H", &[None]),
        abstract_num(16, "J", &[Some("JLinked"), None]),
        num(102, 2),
        num(110, 10),
        num(113, 13),
        num(114, 14),
        num(116, 16),
    ]
    .concat();
    let body = [
        para("FirstC", None, "c1"),
        para("SecondC", None, "c2"),
        para("FirstC", None, "c3"),
        para("DAlpha", None, "d1"),
        para("DZebra", None, "d2"),
        para("DAlpha", None, "d3"),
        para("DZebra", None, "d4"),
        para("GZebra", None, "g1"),
        para("GZebra", None, "g2"),
        para("HBase", None, "h1"),
        para("HDerived", None, "h2"),
        para("HBase", None, "h3"),
        para("HDerived", None, "h4"),
        para("JLinked", None, "j1"),
        para("OtherIlvl1B", None, "j2"),
        para("OtherIlvl1", None, "j3"),
        para("OtherIlvl1B", None, "j4"),
        para("OtherIlvl1", None, "j5"),
    ]
    .concat();
    let want = [
        s("C0-1"),
        None,
        s("C0-2"),
        None,
        s("D0-1"),
        None,
        s("D0-2"),
        None,
        None,
        s("H0-1"),
        s("H0-2"),
        s("H0-3"),
        s("H0-4"),
        s("J0-1"),
        None,
        s("J1-1"),
        None,
        s("J1-2"),
    ];
    check(&docx(&styles, &numbering, &body), &want);
}

/// A paragraph that shows no number still takes the level's indents (Word wraps it at the level's
/// left indent), so the resolved paragraph keeps its list reference.
#[test]
fn a_non_owner_paragraph_keeps_the_level_s_indents() {
    let styles = [style("IOwner", None, Some((115, None))), style("IOther", None, Some((115, None)))].concat();
    let numbering = [abstract_num(15, "I", &[None]), num(115, 15)].concat();
    let body = [para("IOwner", None, "i1"), para("IOther", None, "i2"), para("IOwner", None, "i3")].concat();
    let d = check(&docx(&styles, &numbering, &body), &[s("I0-1"), None, s("I0-2")]);
    let other = d.body.iter().filter_map(|b| b.as_para()).nth(1).unwrap();
    let n = d.styles.resolve_para(&other.props).numbering;
    assert_eq!(n.map(|n| (n.num, n.level)), Some((115, 0)));
}
