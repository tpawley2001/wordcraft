//! A `w:docDefaults` that leaves out `w:pPrDefault` gets Word's own paragraph defaults: 8 pt after
//! and 278/240 auto line spacing (ECMA-376 §17.7.5.1 leaves them to the application; measured in
//! Microsoft 365 Word, which also writes these values back on save). An empty `w:pPrDefault` means
//! no spacing at all.
use super::fixtures::docx;
use wordcraft_doc::Document;
use wordcraft_doc::props::LineSpacing;

const W: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;
const RPR: &str = r#"<w:rPrDefault><w:rPr><w:rFonts w:ascii="Times New Roman" w:hAnsi="Times New Roman"/><w:sz w:val="24"/></w:rPr></w:rPrDefault>"#;
const WORD_LINE: f32 = 278.0 / 240.0;

fn read(doc_defaults: &str) -> Document {
    let styles = format!(
        r#"<w:styles {W}>{doc_defaults}<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style></w:styles>"#
    );
    wordcraft_docx::read(&docx("<w:p><w:r><w:t>Line 1</w:t></w:r></w:p>", &[("rId1", "styles", "styles.xml")], &[("word/styles.xml", &styles)]))
        .unwrap()
}

fn spacing(d: &Document) -> (f32, Option<LineSpacing>) {
    let p = d.styles.effective_default_para();
    (p.space_after.unwrap_or(0.0), p.line_spacing)
}

fn is_word_line(l: Option<LineSpacing>) -> bool {
    matches!(l, Some(LineSpacing::Multiple(m)) if (m - WORD_LINE).abs() < 1e-4)
}

fn is_single(l: Option<LineSpacing>) -> bool {
    match l {
        None => true,
        Some(LineSpacing::Multiple(m)) => (m - 1.0).abs() < 1e-4,
        _ => false,
    }
}

#[test]
fn doc_defaults_without_ppr_default_get_words_8pt_after_and_278_lines() {
    let (after, line) = spacing(&read(&format!("<w:docDefaults>{RPR}</w:docDefaults>")));
    assert!((after - 8.0).abs() < 1e-4, "space after {after}, Word 8 pt");
    assert!(is_word_line(line), "line spacing {line:?}, Word 278/240 auto");
}

#[test]
fn an_empty_ppr_default_means_no_spacing() {
    for dd in [
        format!("<w:docDefaults>{RPR}<w:pPrDefault/></w:docDefaults>"),
        format!("<w:docDefaults>{RPR}<w:pPrDefault><w:pPr/></w:pPrDefault></w:docDefaults>"),
    ] {
        let (after, line) = spacing(&read(&dd));
        assert!(after.abs() < 1e-4, "{dd}: space after {after}, Word 0");
        assert!(is_single(line), "{dd}: line spacing {line:?}, Word single");
    }
}

#[test]
fn a_ppr_default_that_sets_something_else_adds_no_space_after() {
    let (after, line) =
        spacing(&read(&format!(r#"<w:docDefaults>{RPR}<w:pPrDefault><w:pPr><w:jc w:val="center"/></w:pPr></w:pPrDefault></w:docDefaults>"#)));
    assert!(after.abs() < 1e-4, "space after {after}, Word 0");
    assert!(is_single(line), "line spacing {line:?}, Word single");
}

#[test]
fn no_doc_defaults_keeps_words_builtin_defaults() {
    let (after, line) = spacing(&read(""));
    assert!((after - 8.0).abs() < 1e-4, "space after {after}, Word 8 pt");
    assert!(is_word_line(line), "line spacing {line:?}, Word 278/240 auto");
}

#[test]
fn the_filled_paragraph_defaults_survive_a_save_as_word_writes_them() {
    let d = read(&format!("<w:docDefaults>{RPR}</w:docDefaults>"));
    let bytes = wordcraft_docx::write(&d).unwrap();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes.clone())).unwrap();
    let mut styles = String::new();
    std::io::Read::read_to_string(&mut z.by_name("word/styles.xml").unwrap(), &mut styles).unwrap();
    let ppr = styles.split("<w:pPrDefault").nth(1).and_then(|s| s.split("</w:pPrDefault>").next()).unwrap_or("");
    assert!(ppr.contains(r#"w:after="160""#) && ppr.contains(r#"w:line="278""#), "written pPrDefault: {ppr:?}");
    let (after, line) = spacing(&wordcraft_docx::read(&bytes).unwrap());
    assert!((after - 8.0).abs() < 1e-4 && is_word_line(line), "after a round trip: {after} {line:?}");
}
