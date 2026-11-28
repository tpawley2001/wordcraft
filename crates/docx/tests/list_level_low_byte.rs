//! A paragraph's list level (`w:numPr/w:ilvl`, ECMA-376 Part 1 §17.9.3) outside 0-8 is read the
//! way Word reads it: only the integer's low byte counts; 0-8 is that level, 9-12 leaves the
//! paragraph unnumbered and 13-255 is the ninth level (8). Measured in Microsoft 365 Word.

use std::io::Write;

const W_NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;

/// A package with one nine-level list (numId 1) and one paragraph per `ilvl` (None = no w:ilvl).
fn package(ilvls: &[Option<&str>]) -> Vec<u8> {
    let levels: String = (0..9)
        .map(|i| format!(r#"<w:lvl w:ilvl="{i}"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%{}."/><w:pPr><w:ind w:left="{}" w:hanging="360"/></w:pPr></w:lvl>"#, i + 1, 720 * (i + 1)))
        .collect();
    let body: String = ilvls
        .iter()
        .map(|il| {
            let lvl = il.map(|v| format!(r#"<w:ilvl w:val="{v}"/>"#)).unwrap_or_default();
            format!(r#"<w:p><w:pPr><w:numPr>{lvl}<w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>item</w:t></w:r></w:p>"#)
        })
        .collect();
    let files = [
        (
            "[Content_Types].xml",
            r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/></Types>"#.to_string(),
        ),
        (
            "_rels/.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#.to_string(),
        ),
        (
            "word/_rels/document.xml.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rN" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="numbering.xml"/></Relationships>"#.to_string(),
        ),
        (
            "word/document.xml",
            format!(r#"<w:document {W_NS}><w:body>{body}<w:sectPr><w:pgSz w:w="12240" w:h="15840"/></w:sectPr></w:body></w:document>"#),
        ),
        (
            "word/numbering.xml",
            format!(r#"<w:numbering {W_NS}><w:abstractNum w:abstractNumId="0">{levels}</w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#),
        ),
    ];
    let mut bytes = Vec::new();
    {
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(&mut bytes));
        for (name, data) in files {
            z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(data.as_bytes()).unwrap();
        }
        z.finish().unwrap();
    }
    bytes
}

/// The list level of each body paragraph (None = not numbered).
fn levels(ilvls: &[Option<&str>]) -> Vec<Option<u8>> {
    let doc = wordcraft_docx::read(&package(ilvls)).unwrap();
    doc.body.iter().map(|b| b.as_para().expect("a paragraph").props.numbering.filter(|n| n.num != 0).map(|n| n.level)).collect()
}

fn check(cases: &[(&str, Option<u8>)]) {
    let ilvls: Vec<Option<&str>> = cases.iter().map(|(v, _)| Some(*v)).collect();
    let want: Vec<Option<u8>> = cases.iter().map(|(_, l)| *l).collect();
    assert_eq!(levels(&ilvls), want, "w:ilvl values {:?}", cases.iter().map(|(v, _)| *v).collect::<Vec<_>>());
}

#[test]
fn levels_0_to_8_and_an_absent_level_are_unchanged() {
    check(&[("0", Some(0)), ("1", Some(1)), ("4", Some(4)), ("8", Some(8))]);
    assert_eq!(levels(&[None]), vec![Some(0)]);
}

#[test]
fn a_low_byte_of_9_to_12_leaves_the_paragraph_unnumbered() {
    check(&[("9", None), ("10", None), ("11", None), ("12", None), ("265", None)]);
}

#[test]
fn a_low_byte_of_13_to_255_is_the_ninth_level() {
    check(&[("13", Some(8)), ("16", Some(8)), ("63", Some(8)), ("120", Some(8)), ("127", Some(8)), ("200", Some(8)), ("255", Some(8))]);
}

#[test]
fn larger_values_wrap_to_their_low_byte() {
    check(&[
        ("256", Some(0)),
        ("257", Some(1)),
        ("264", Some(8)),
        ("65535", Some(8)),
        ("65536", Some(0)),
        ("2147483647", Some(8)),
        ("2147483648", Some(0)),
        ("4294967295", Some(8)),
        ("4294967296", Some(0)),
        ("99999999999", Some(8)),
    ]);
}

#[test]
fn negative_values_use_their_twos_complement_low_byte() {
    check(&[("-1", Some(8)), ("-2", Some(8)), ("-128", Some(8)), ("-129", Some(8)), ("-2147483648", Some(0)), ("-2147483649", Some(8))]);
}

#[test]
fn a_saved_unnumbered_or_wrapped_level_reads_back_the_same() {
    let doc = wordcraft_docx::read(&package(&[Some("10"), Some("257"), Some("-1")])).unwrap();
    let again = wordcraft_docx::read(&wordcraft_docx::write(&doc).unwrap()).unwrap();
    let lv = |d: &wordcraft_doc::Document| -> Vec<Option<u8>> {
        d.body.iter().filter_map(|b| b.as_para()).map(|p| p.props.numbering.filter(|n| n.num != 0).map(|n| n.level)).collect()
    };
    assert_eq!(lv(&doc), vec![None, Some(1), Some(8)]);
    assert_eq!(lv(&again), lv(&doc));
}
