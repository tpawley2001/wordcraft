//! A package with no numbering part whose paragraphs still name a list (`w:numPr` with a non-zero
//! `w:numId`) is numbered with Word's own default list: decimal `%1.` .. `%9.`, each level indented
//! 0.5" more with a 0.5" hanging indent (measured in Microsoft 365 Word, which writes that list back
//! on save).
use super::fixtures::docx;
use wordcraft_doc::Document;
use wordcraft_doc::section::NumFormat;

fn item(text: &str, num: u32, lvl: u8) -> String {
    format!(r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="{lvl}"/><w:numId w:val="{num}"/></w:numPr></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#)
}

fn read(body: &str) -> Document {
    wordcraft_docx::read(&docx(body, &[], &[])).unwrap()
}

fn assert_word_default_list(d: &Document, num: u32) {
    for lvl in 0..9u8 {
        assert!(d.numbering.shows_label(num, lvl), "numId {num} level {lvl} gets a label");
        let l = d.numbering.level(num, lvl).unwrap();
        let n = f32::from(lvl) + 1.0;
        assert_eq!(l.format, NumFormat::Decimal, "numId {num} level {lvl}");
        assert_eq!(l.text, format!("%{}.", lvl + 1), "numId {num} level {lvl}");
        assert_eq!(l.start, 1, "numId {num} level {lvl}");
        assert!((l.indent - 36.0 * n).abs() < 0.01, "numId {num} level {lvl}: indent {}, Word {}", l.indent, 36.0 * n);
        assert!((l.hanging - 36.0).abs() < 0.01, "numId {num} level {lvl}: hanging {}, Word 36", l.hanging);
    }
}

#[test]
fn list_paragraphs_without_a_numbering_part_get_words_default_list() {
    let d = read(&[item("A one", 1, 0), item("A two", 1, 0), item("B sub", 1, 1), item("C three", 1, 0)].concat());
    assert_word_default_list(&d, 1);
}

#[test]
fn any_list_id_without_a_numbering_part_is_numbered() {
    let d = read(&[item("A one", 3, 0), item("A two", 3, 0), item("Other", 7, 0)].concat());
    assert_word_default_list(&d, 3);
    assert_word_default_list(&d, 7);
}

#[test]
fn list_id_zero_stays_unnumbered() {
    let d = read(&item("Plain", 0, 0));
    assert!(!d.numbering.shows_label(0, 0));
}

#[test]
fn the_made_up_list_is_saved_as_a_numbering_part() {
    let d = read(&[item("A one", 1, 0), item("A two", 1, 1)].concat());
    let bytes = wordcraft_docx::write(&d).unwrap();
    let z = zip::ZipArchive::new(std::io::Cursor::new(bytes.clone())).unwrap();
    assert!(z.file_names().any(|n| n == "word/numbering.xml"), "a numbering part is written");
    assert_word_default_list(&wordcraft_docx::read(&bytes).unwrap(), 1);
}

// A numbering part that does not define the list a paragraph names is treated the same way
// (measured in Microsoft 365 Word: identical label positions to the no-part case).
const W: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;
const ROMAN_LIST: &str = r#"<w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="upperRoman"/><w:lvlText w:val="%1)"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="1080" w:hanging="360"/></w:pPr></w:lvl></w:abstractNum>"#;

fn read_with_numbering(body: &str, numbering: &str) -> Document {
    let part = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:numbering {W}>{numbering}</w:numbering>"#);
    wordcraft_docx::read(&docx(body, &[("rId1", "numbering", "numbering.xml")], &[("word/numbering.xml", &part)])).unwrap()
}

fn four_items(num: u32) -> String {
    [item("A one", num, 0), item("A two", num, 0), item("B sub", num, 1), item("C three", num, 0)].concat()
}

#[test]
fn a_list_id_missing_from_the_numbering_part_gets_words_default_list() {
    let roman = format!(r#"{ROMAN_LIST}<w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>"#);
    let d = read_with_numbering(&[four_items(5), item("Roman", 1, 0)].concat(), &roman);
    assert_word_default_list(&d, 5);
    let l = d.numbering.level(1, 0).unwrap();
    assert_eq!(l.format, NumFormat::UpperRoman, "the defined list keeps its own format");
    assert_eq!(l.text, "%1)");
}

#[test]
fn a_list_whose_abstract_list_is_missing_gets_words_default_list() {
    let broken = format!(r#"{ROMAN_LIST}<w:num w:numId="1"><w:abstractNumId w:val="7"/></w:num>"#);
    let d = read_with_numbering(&four_items(1), &broken);
    assert_word_default_list(&d, 1);
}

#[test]
fn an_empty_numbering_part_gives_words_default_list() {
    let d = read_with_numbering(&four_items(1), "");
    assert_word_default_list(&d, 1);
}

#[test]
fn a_level_missing_from_a_defined_list_stays_unnumbered() {
    // Word: the list's level 0 is numbered I), II); ilvl 1 and 4 (not defined) show no label.
    let roman = format!(r#"{ROMAN_LIST}<w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>"#);
    let d = read_with_numbering(&[item("A one", 1, 0), item("B sub", 1, 1), item("C deep", 1, 4), item("D two", 1, 0)].concat(), &roman);
    assert!(d.numbering.shows_label(1, 0));
    assert!(d.numbering.level(1, 1).is_none_or(|l| l.text.is_empty()), "an undefined level of a defined list has no label");
    assert!(d.numbering.level(1, 4).is_none_or(|l| l.text.is_empty()), "an undefined level of a defined list has no label");
}
