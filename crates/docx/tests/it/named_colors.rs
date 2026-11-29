//! Colour names in WordprocessingML colour attributes. ECMA-376 Part 1 §17.18.38 `ST_HexColor`
//! allows only `auto` or six hex digits, but Word also reads a CSS colour name (any letter case:
//! `red`, `Navy`, `DARKRED`, `papayawhip`) in `w:color/@w:val`, `w:shd/@w:fill`, `w:shd/@w:color`
//! and `w:background/@w:color`, and saves it back as the hex value. Expected values are what
//! Microsoft 365 Word wrote when it re-saved hand-written files using these names; a
//! three-digit `F00` is not a colour to Word (it reads as automatic).

use std::io::{Read, Write};

use wordcraft_doc::props::Shade;
use wordcraft_doc::{Block, Document, Paragraph, Rgb, TextColor};

fn docx(before_body: &str, body: &str) -> Vec<u8> {
    let root = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">{before_body}<w:body>{body}</w:body></w:document>"#
    );
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in [("_rels/.rels", root.as_bytes()), ("word/document.xml", doc.as_bytes())] {
        zw.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(bytes).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

fn read(before_body: &str, body: &str) -> Document {
    wordcraft_docx::read(&docx(before_body, body)).unwrap()
}

fn paras(d: &Document) -> Vec<&Paragraph> {
    d.body.iter().filter_map(|b| if let Block::Para(p) = &**b { Some(p) } else { None }).collect()
}

fn colored_run(val: &str) -> String {
    format!(r#"<w:p><w:r><w:rPr><w:color w:val="{val}"/></w:rPr><w:t>x</w:t></w:r></w:p>"#)
}

fn hex(s: &str) -> Rgb {
    Rgb::parse(s).unwrap()
}

/// (attribute value, the colour Word saved it as).
const WORD_NAMES: &[(&str, &str)] = &[
    // The names highlight colours use.
    ("black", "000000"),
    ("blue", "0000FF"),
    ("cyan", "00FFFF"),
    ("green", "008000"),
    ("magenta", "FF00FF"),
    ("red", "FF0000"),
    ("yellow", "FFFF00"),
    ("white", "FFFFFF"),
    ("darkBlue", "00008B"),
    ("darkCyan", "008B8B"),
    ("darkGreen", "006400"),
    ("darkMagenta", "8B008B"),
    ("darkRed", "8B0000"),
    ("darkGray", "A9A9A9"),
    // Other CSS names.
    ("orange", "FFA500"),
    ("purple", "800080"),
    ("navy", "000080"),
    ("teal", "008080"),
    ("maroon", "800000"),
    ("silver", "C0C0C0"),
    ("gray", "808080"),
    ("lime", "00FF00"),
    ("olive", "808000"),
    ("aqua", "00FFFF"),
    ("fuchsia", "FF00FF"),
    ("pink", "FFC0CB"),
    ("brown", "A52A2A"),
    ("gold", "FFD700"),
    ("lightgrey", "D3D3D3"),
    ("dimgray", "696969"),
    ("slategray", "708090"),
    ("lightslategray", "778899"),
    ("darkslategray", "2F4F4F"),
    ("gainsboro", "DCDCDC"),
    ("aliceblue", "F0F8FF"),
    ("papayawhip", "FFEFD5"),
    ("lightgoldenrodyellow", "FAFAD2"),
    ("mediumvioletred", "C71585"),
    ("cornflowerblue", "6495ED"),
    // Letter case does not matter.
    ("Red", "FF0000"),
    ("RED", "FF0000"),
    ("darkred", "8B0000"),
    ("DarkRed", "8B0000"),
    ("DARKRED", "8B0000"),
    ("Blue", "0000FF"),
];

#[test]
fn run_color_names_read_as_word_reads_them() {
    let body: String = WORD_NAMES.iter().map(|(v, _)| colored_run(v)).collect();
    let d = read("", &body);
    let ps = paras(&d);
    assert_eq!(ps.len(), WORD_NAMES.len());
    let mut wrong = Vec::new();
    for (p, (name, want)) in ps.iter().zip(WORD_NAMES) {
        let got = p.props_of_char(0).color;
        if got != Some(TextColor::Rgb(hex(want))) {
            wrong.push(format!("{name}: {got:?}, want {want}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn three_digit_hex_and_unknown_names_are_not_colours() {
    for val in ["F00", "notacolour", "rebeccapurplex"] {
        let d = read("", &colored_run(val));
        let got = paras(&d)[0].props_of_char(0).color;
        assert!(matches!(got, None | Some(TextColor::Auto)), "{val}: {got:?}");
    }
}

#[test]
fn shading_fill_names_read_as_word_reads_them() {
    let body = concat!(
        r#"<w:p><w:pPr><w:shd w:val="clear" w:color="auto" w:fill="Aqua"/></w:pPr><w:r><w:t>p</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:rPr><w:shd w:val="clear" w:color="auto" w:fill="red"/></w:rPr><w:t>r</w:t></w:r></w:p>"#,
    );
    let d = read("", body);
    let ps = paras(&d);
    assert_eq!(ps[0].props.shading, Some(hex("00FFFF")), "paragraph w:fill=\"Aqua\"");
    assert_eq!(ps[1].props_of_char(0).shading, Some(Shade::Color(hex("FF0000"))), "run w:fill=\"red\"");
}

#[test]
fn page_background_name_reads_as_word_reads_it() {
    let d = read(r#"<w:background w:color="Navy"/>"#, r#"<w:p><w:r><w:t>x</w:t></w:r></w:p>"#);
    assert_eq!(d.settings.page_color, Some(hex("000080")));
    let d = read(r#"<w:background w:color="red"/>"#, r#"<w:p><w:r><w:t>x</w:t></w:r></w:p>"#);
    assert_eq!(d.settings.page_color, Some(hex("FF0000")));
}

#[test]
fn a_named_colour_is_saved_as_hex() {
    let d = read("", &colored_run("orange"));
    let bytes = wordcraft_docx::write(&d).unwrap();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    z.by_name("word/document.xml").unwrap().read_to_string(&mut xml).unwrap();
    assert!(xml.contains(r#"<w:color w:val="FFA500"/>"#), "{xml}");
}
