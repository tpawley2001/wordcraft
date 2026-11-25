//! A character style's shading and highlight written as its text background (ODF 1.3 §20.175
//! `fo:background-color`), and drawing shapes anchored in a text box's paragraph (§10.3, §10.4.3)
//! read with their text (#7492, #7668).

use crate::odt::tests::{NS_T, package, styles_of};
use crate::odt::{export, import};
use wordcraft_doc::para::{InlineObject, ShapeKind};
use wordcraft_doc::props::Highlight;
use wordcraft_doc::{Document, PartKind, Rgb};

const NS_D: &str =
    r#"xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0""#;

/// A document whose first paragraph uses the character style "Pink" (pink background).
fn pink_doc() -> Document {
    let styles = format!(
        r##"<office:document-styles {NS_T}><office:styles><style:style style:name="Pink" style:family="text"><style:text-properties fo:background-color="#ffc0cb"/></style:style></office:styles></office:document-styles>"##
    );
    let content = format!(
        r#"<office:document-content {NS_T}><office:body><office:text><text:p>a <text:span text:style-name="Pink">styled</text:span> b</text:p></office:text></office:body></office:document-content>"#
    );
    import(&package(&content, Some(&styles))).unwrap()
}

fn pink_id(d: &Document) -> String {
    d.styles.find("Pink").expect("the Pink character style").id.clone()
}

/// The `style:style` element named `name` in styles.xml.
fn style_xml(styles: &str, name: &str) -> String {
    let key = format!("style:name=\"{name}\"");
    let at = styles.find(&key).unwrap_or_else(|| panic!("no style {name} in {styles}"));
    let start = styles[..at].rfind("<style:style").unwrap();
    let end = styles[at..].find("</style:style>").map_or(styles.len(), |e| at + e);
    styles[start..end].to_string()
}

#[test]
fn a_character_styles_shading_is_written_as_its_background() {
    let mut d = pink_doc();
    let id = pink_id(&d);
    assert_eq!(d.styles.get(&id).unwrap().chr.shading.and_then(|s| s.rgb()), Some(Rgb(0xff, 0xc0, 0xcb)), "read as the style's shading");
    // Changed in the document (as a style from a DOCX is): written from the model, not as read.
    std::sync::Arc::make_mut(&mut d.styles).get_mut(&id).unwrap().chr.shading = Some(Rgb(0x00, 0x80, 0x40).into());
    let out = export(&d).unwrap();
    let s = style_xml(&styles_of(&out), &id);
    assert!(s.contains("fo:background-color=\"#008040\""), "{s}");
    let back = import(&out).unwrap();
    assert_eq!(back.styles.get(&pink_id(&back)).unwrap().chr.shading.and_then(|s| s.rgb()), Some(Rgb(0x00, 0x80, 0x40)));
}

#[test]
fn a_character_styles_highlight_is_written_as_its_background() {
    let mut d = pink_doc();
    let id = pink_id(&d);
    let st = std::sync::Arc::make_mut(&mut d.styles).get_mut(&id).unwrap();
    st.chr.shading = None;
    st.chr.highlight = Some(Highlight::Yellow);
    let s = style_xml(&styles_of(&export(&d).unwrap()), &id);
    assert!(s.contains("fo:background-color=\"#ffff00\""), "{s}");
}

#[test]
fn a_character_style_without_shading_has_no_background() {
    let mut d = pink_doc();
    let id = pink_id(&d);
    std::sync::Arc::make_mut(&mut d.styles).get_mut(&id).unwrap().chr.shading = None;
    let s = style_xml(&styles_of(&export(&d).unwrap()), &id);
    assert!(!s.contains("fo:background-color"), "{s}");
}

fn open(inner: &str) -> Document {
    let content = format!(
        r#"<office:document-content {NS_T} {NS_D}><office:body><office:text><text:p>Body paragraph.<draw:frame text:anchor-type="paragraph" svg:width="9cm" svg:height="5cm"><draw:text-box><text:p>Text in the text box{inner}</text:p></draw:text-box></draw:frame></text:p></office:text></office:body></office:document-content>"#
    );
    import(&package(&content, None)).unwrap()
}

/// Every shape in the paragraphs of `blocks`, depth first: (depth, kind, w, h, its own text).
fn walk(d: &Document, blocks: &wordcraft_doc::Blocks, depth: usize, out: &mut Vec<(usize, ShapeKind, f32, f32, String)>) {
    for p in blocks.iter().filter_map(|b| b.as_para()) {
        for o in &p.objects {
            if let InlineObject::Shape { kind, w, h, story: Some(id), .. } = o {
                let part = d.parts.get(id).expect("the shape's story");
                assert_eq!(part.kind, PartKind::TextBox);
                let text = part
                    .blocks
                    .iter()
                    .filter_map(|b| b.as_para())
                    .map(|p| p.text.replace(wordcraft_doc::para::OBJ, ""))
                    .collect::<Vec<_>>()
                    .join("|");
                out.push((depth, *kind, *w, *h, text));
                if depth < 20 {
                    walk(d, &part.blocks, depth + 1, out);
                }
            }
        }
    }
}

fn shapes(d: &Document) -> Vec<(usize, ShapeKind, f32, f32, String)> {
    let mut out = Vec::new();
    walk(d, &d.body, 0, &mut out);
    out
}

const RECT: &str = r#"<draw:rect text:anchor-type="paragraph" svg:width="3cm" svg:height="1cm"><text:p>Text in a rectangle inside the text box</text:p></draw:rect>"#;

#[test]
fn a_shape_in_a_text_box_is_kept_with_its_text() {
    let s = shapes(&open(RECT));
    assert_eq!(s.len(), 2, "{s:?}");
    assert_eq!((s[0].0, s[0].1, s[0].4.as_str()), (0, ShapeKind::TextBox, "Text in the text box"));
    assert_eq!((s[1].0, s[1].1, s[1].4.as_str()), (1, ShapeKind::Rectangle, "Text in a rectangle inside the text box"));
    // 3 cm x 1 cm in points.
    assert!((s[1].2 - 85.04).abs() < 0.1 && (s[1].3 - 28.35).abs() < 0.1, "{:?}", s[1]);
}

#[test]
fn an_ellipse_in_a_text_box_is_kept() {
    let s = shapes(&open(r#"<draw:ellipse text:anchor-type="paragraph" svg:width="2cm" svg:height="2cm"><text:p>Round</text:p></draw:ellipse>"#));
    assert_eq!(
        s.iter().map(|x| (x.0, x.1, x.4.as_str())).collect::<Vec<_>>(),
        [(0, ShapeKind::TextBox, "Text in the text box"), (1, ShapeKind::Ellipse, "Round")]
    );
}

#[test]
fn a_shape_in_a_text_box_in_a_text_box_is_kept() {
    let inner = format!(
        r#"<draw:frame text:anchor-type="paragraph" svg:width="6cm" svg:height="3cm"><draw:text-box><text:p>Inner box{RECT}</text:p></draw:text-box></draw:frame>"#
    );
    let s = shapes(&open(&inner));
    assert_eq!(
        s.iter().map(|x| (x.0, x.1, x.4.as_str())).collect::<Vec<_>>(),
        [
            (0, ShapeKind::TextBox, "Text in the text box"),
            (1, ShapeKind::TextBox, "Inner box"),
            (2, ShapeKind::Rectangle, "Text in a rectangle inside the text box")
        ]
    );
}

#[test]
fn a_shape_in_a_text_box_round_trips() {
    let d = open(RECT);
    let back = import(&export(&d).unwrap()).unwrap();
    assert_eq!(shapes(&back), shapes(&d));
    assert_eq!(shapes(&back).len(), 2);
}

#[test]
fn deeply_nested_shapes_do_not_panic() {
    let open_tags = r#"<draw:rect text:anchor-type="paragraph" svg:width="1cm" svg:height="1cm"><text:p>x"#.repeat(100);
    let close_tags = "</text:p></draw:rect>".repeat(100);
    let t = std::time::Instant::now();
    let d = open(&format!("{open_tags}{close_tags}"));
    let s = shapes(&d);
    // The first level at least is kept; deeper levels may be left out at the reader's cap.
    assert!(s.len() >= 2 && s[1].1 == ShapeKind::Rectangle, "{s:?}");
    assert!(t.elapsed().as_secs() < 10);
}
