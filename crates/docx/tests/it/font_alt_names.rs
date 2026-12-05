//! The font table's alternate names (`w:font/w:altName`, ECMA-376 Part 1 §17.8.3.1) and modern family class
//! (`w:family w:val="modern"`, §17.8.3.9) are read into `Settings::font_alt_names` / `Settings::modern_fonts`,
//! which layout uses to draw a missing font as Word does, and survive a save and reopen.

use wordcraft_doc::Document;

const W: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;
const FONT_TABLE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/fontTable";

fn read_fonts(fonts: &str) -> Document {
    let xml = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:fonts {W}>{fonts}</w:fonts>"#);
    let rels = [("rId9", FONT_TABLE, "fontTable.xml")];
    wordcraft_docx::read(&super::fixtures::docx("<w:p/>", &rels, &[("word/fontTable.xml", xml.as_str())])).unwrap()
}

#[test]
fn alternate_names_are_read_whole() {
    let d = read_fonts(
        r#"<w:font w:name="Geneva"><w:altName w:val="Arial"/><w:family w:val="swiss"/></w:font>
           <w:font w:name="Brand Text"><w:altName w:val=" Times New Roman, Georgia "/></w:font>
           <w:font w:name="No Alt"><w:family w:val="roman"/></w:font>
           <w:font w:name="Empty Alt"><w:altName w:val="  "/></w:font>"#,
    );
    let alts: Vec<(&str, &str)> = d.settings.font_alt_names.iter().map(|(f, a)| (f.as_str(), a.as_str())).collect();
    // Word reads the whole value as one name, comma and all; blank values are no alternate.
    assert_eq!(alts, [("Geneva", "Arial"), ("Brand Text", "Times New Roman, Georgia")]);
}

#[test]
fn modern_fonts_leave_out_east_asian_charsets() {
    let d = read_fonts(
        r#"<w:font w:name="Brand Mono"><w:charset w:val="00"/><w:family w:val="modern"/></w:font>
           <w:font w:name="MS Gothic"><w:charset w:val="80"/><w:family w:val="modern"/></w:font>
           <w:font w:name="SimHei"><w:charset w:val="86"/><w:family w:val="modern"/></w:font>
           <w:font w:name="Batang"><w:charset w:val="81"/><w:family w:val="modern"/></w:font>
           <w:font w:name="MingLiU"><w:charset w:val="88"/><w:family w:val="modern"/></w:font>
           <w:font w:name="Old Mono;Courier New"><w:family w:val="modern"/></w:font>
           <w:font w:name="Brand Serif"><w:family w:val="roman"/></w:font>"#,
    );
    assert_eq!(d.settings.modern_fonts, ["Brand Mono", "Old Mono", "Courier New"]);
    assert_eq!(d.settings.roman_fonts, ["Brand Serif"]);
}

#[test]
fn alternates_and_modern_fonts_survive_save_and_reopen() {
    let mut d = Document::new();
    d.settings.font_alt_names = vec![("Geneva".into(), "Arial".into()), ("Brand <&> Text".into(), "Times New Roman".into())];
    d.settings.modern_fonts = vec!["Brand Mono".into()];
    let back = wordcraft_docx::read(&wordcraft_docx::write(&d).unwrap()).unwrap();
    assert_eq!(back.settings.font_alt_names, d.settings.font_alt_names);
    assert_eq!(back.settings.modern_fonts, d.settings.modern_fonts);
}

#[test]
fn a_roman_font_with_an_alternate_is_one_font_entry() {
    let mut d = Document::new();
    d.settings.roman_fonts = vec!["New York".into()];
    d.settings.font_alt_names = vec![("New York".into(), "Times New Roman".into())];
    let back = wordcraft_docx::read(&wordcraft_docx::write(&d).unwrap()).unwrap();
    assert_eq!(back.settings.roman_fonts, ["New York"]);
    assert_eq!(back.settings.font_alt_names, d.settings.font_alt_names);
}

#[test]
fn the_fonts_the_table_lists_are_read_and_survive_save_and_reopen() {
    // Layout draws a missing run font the table doesn't list in Cambria, so which fonts it lists
    // matters, and a package without a font table part lists none (`None`).
    let d = read_fonts(r#"<w:font w:name="Calibri"><w:family w:val="swiss"/></w:font><w:font w:name="Zzyzx Sans"/>"#);
    assert_eq!(d.settings.listed_fonts.as_deref(), Some(&["Calibri".to_string(), "Zzyzx Sans".to_string()][..]));
    let bare = wordcraft_docx::read(&super::fixtures::docx("<w:p/>", &[], &[])).unwrap();
    assert_eq!(bare.settings.listed_fonts, None);
    // A document read from a .doc or RTF font table keeps its listed fonts through a DOCX save.
    let mut d = Document::new();
    d.settings.listed_fonts = Some(vec!["Zzyzx Sans".into()]);
    let back = wordcraft_docx::read(&wordcraft_docx::write(&d).unwrap()).unwrap();
    assert_eq!(back.settings.listed_fonts, d.settings.listed_fonts);
}
