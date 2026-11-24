//! A shape's or text box's text area (#7241): where its text sits between its top and bottom
//! (ODF 1.3 `draw:textarea-vertical-align`) and its inner margins (§20.210 `fo:padding-*`, Word's
//! 0.1" and 0.05" when the shape has none of its own); and the most consecutive hyphenated lines
//! a paragraph's own style states (§20.200 `fo:hyphenation-ladder-count`, #7475).

use crate::odt::tests::{NS_T, content_of, package};
use crate::odt::{export, import, import_flat};
use wordcraft_doc::para::{InlineObject, OBJ, ShapeKind};
use wordcraft_doc::props::VAlign;
use wordcraft_doc::{Document, Paragraph, PartKind, para_block};

const NS_D: &str =
    r#"xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0""#;

/// A document holding one shape of `kind` with the text "Fixture oval", aligned `anchor`, with
/// inner margins `inset` (EMU; `None`: Word's defaults).
fn shape_doc(kind: ShapeKind, anchor: VAlign, inset: Option<[u32; 4]>) -> Document {
    let mut d = Document::new();
    let mut inner = Paragraph::new();
    inner.text = "Fixture oval".into();
    inner.runs = vec![wordcraft_doc::para::Run { len: inner.text.len(), props: Default::default() }];
    let id = d.try_add_part(PartKind::TextBox, vec![para_block(inner)].into()).unwrap();
    let part = d.parts.get_mut(&id).unwrap();
    part.body.anchor = anchor;
    part.body.inset = inset;
    let mut p = Paragraph::new();
    p.text.push(OBJ);
    p.objects.push(InlineObject::Shape {
        kind,
        w: 180.0,
        h: 108.0,
        fill: Some(wordcraft_doc::fill::Fill::solid(wordcraft_doc::props::Rgb(0x44, 0x72, 0xc4))),
        stroke: None,
        stroke_width: 0.0,
        // Floating beside the text, as a shape drawn in Word is.
        float: wordcraft_doc::para::Float { wrap: wordcraft_doc::para::Wrap::Square, ..Default::default() },
        story: Some(id),
        freeform: None,
        effects: Default::default(),
        extra: Default::default(),
    });
    p.runs = vec![wordcraft_doc::para::Run { len: p.text.len(), props: Default::default() }];
    d.body = vec![para_block(p)];
    d
}

/// Each shape or text box's (alignment, inner margins) in `d`'s body.
fn areas(d: &Document) -> Vec<(VAlign, Option<[u32; 4]>)> {
    let mut out = Vec::new();
    for b in d.body.iter() {
        let Some(p) = b.as_para() else { continue };
        for o in &p.objects {
            if let InlineObject::Shape { story: Some(id), .. } = o {
                let part = d.parts.get(id).expect("the shape's story");
                out.push((part.body.anchor, part.body.inset));
            }
        }
    }
    out
}

/// The `style:graphic-properties` element(s) of `content`.
fn graphic_props(content: &str) -> Vec<String> {
    content.split("<style:graphic-properties").skip(1).map(|s| s.split('>').next().unwrap_or("").to_string()).collect()
}

#[test]
fn a_shapes_text_alignment_is_written() {
    for (anchor, attr) in [
        (VAlign::Top, r#"draw:textarea-vertical-align="top""#),
        (VAlign::Center, r#"draw:textarea-vertical-align="middle""#),
        (VAlign::Bottom, r#"draw:textarea-vertical-align="bottom""#),
    ] {
        for kind in [ShapeKind::Ellipse, ShapeKind::Rectangle, ShapeKind::TextBox] {
            let content = content_of(&export(&shape_doc(kind, anchor, None)).unwrap());
            let props = graphic_props(&content);
            assert!(props.iter().any(|g| g.contains(attr)), "{kind:?} {anchor:?}: {props:?}");
        }
    }
}

#[test]
fn a_shape_with_standard_insets_writes_them() {
    let content = content_of(&export(&shape_doc(ShapeKind::Ellipse, VAlign::Center, None)).unwrap());
    let props = graphic_props(&content);
    let want = [r#"fo:padding-left="7.2pt""#, r#"fo:padding-top="3.6pt""#, r#"fo:padding-right="7.2pt""#, r#"fo:padding-bottom="3.6pt""#];
    assert!(props.iter().any(|g| want.iter().all(|w| g.contains(w))), "{props:?}");
}

#[test]
fn alignment_and_insets_survive_a_round_trip() {
    // 12, 6, 9, 8 pt (left, top, right, bottom).
    let custom = [152_400, 76_200, 114_300, 101_600];
    let standard = [91_440, 45_720, 91_440, 45_720];
    let cases: [(ShapeKind, VAlign, Option<[u32; 4]>, (VAlign, Option<[u32; 4]>)); 5] = [
        (ShapeKind::Ellipse, VAlign::Center, None, (VAlign::Center, Some(standard))),
        (ShapeKind::Ellipse, VAlign::Bottom, Some(custom), (VAlign::Bottom, Some(custom))),
        (ShapeKind::Rectangle, VAlign::Top, None, (VAlign::Top, Some(standard))),
        (ShapeKind::TextBox, VAlign::Center, None, (VAlign::Center, Some(standard))),
        (ShapeKind::TextBox, VAlign::Bottom, Some(custom), (VAlign::Bottom, Some(custom))),
    ];
    for (kind, anchor, inset, want) in cases {
        let back = import(&export(&shape_doc(kind, anchor, inset)).unwrap()).unwrap();
        assert_eq!(areas(&back), [want], "{kind:?} {anchor:?} {inset:?}");
    }
}

#[test]
fn the_text_area_alignment_is_read() {
    for (value, want) in [
        ("top", VAlign::Top),
        ("middle", VAlign::Center),
        ("bottom", VAlign::Bottom),
        ("justify", VAlign::Top),
        ("banana", VAlign::Top),
        ("", VAlign::Top),
    ] {
        let attr = if value.is_empty() { String::new() } else { format!(r#"draw:textarea-vertical-align="{value}""#) };
        // A drawing shape, a text box frame, and a shape whose alignment comes from its parent style.
        let content = format!(
            r##"<office:document-content {NS_T} {NS_D}><office:automatic-styles><style:style style:name="base" style:family="graphic"><style:graphic-properties {attr}/></style:style><style:style style:name="g" style:family="graphic"><style:graphic-properties draw:fill-color="#4472c4" {attr}/></style:style><style:style style:name="child" style:family="graphic" style:parent-style-name="base"><style:graphic-properties draw:fill-color="#4472c4"/></style:style></office:automatic-styles><office:body><office:text><text:p><draw:ellipse draw:style-name="g" text:anchor-type="as-char" svg:width="2in" svg:height="1in"><text:p>oval</text:p></draw:ellipse><draw:frame draw:style-name="g" text:anchor-type="as-char" svg:width="2in" svg:height="1in"><draw:text-box><text:p>box</text:p></draw:text-box></draw:frame><draw:rect draw:style-name="child" text:anchor-type="as-char" svg:width="2in" svg:height="1in"><text:p>rect</text:p></draw:rect></text:p></office:text></office:body></office:document-content>"##
        );
        let d = import(&package(&content, None)).unwrap();
        let got: Vec<VAlign> = areas(&d).into_iter().map(|(a, _)| a).collect();
        assert_eq!(got, [want; 3], "{value:?}");
    }
}

const NS_FLAT: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0""#;

/// A flat ODT whose default paragraph style has `default`, named styles A and B (parent
/// Standard) have `a` and `b`, the automatic style P1 (parent A) has `p1`, and whose body
/// paragraphs use the styles in `uses` ("P1", "A", "B" or "" for none).
fn hyphen_limit(default: &str, a: &str, b: &str, p1: &str, uses: &[&str]) -> u32 {
    let pp = |s: &str| format!("<style:paragraph-properties {s}/>");
    let paras: String = uses
        .iter()
        .map(|u| {
            if u.is_empty() {
                "<text:p>Internationalization.</text:p>".to_string()
            } else {
                format!(r#"<text:p text:style-name="{u}">Internationalization.</text:p>"#)
            }
        })
        .collect();
    let xml = format!(
        r#"<?xml version="1.0"?><office:document {NS_FLAT} office:version="1.3" office:mimetype="application/vnd.oasis.opendocument.text"><office:styles><style:default-style style:family="paragraph">{}<style:text-properties fo:hyphenate="true" fo:language="en" fo:country="US"/></style:default-style><style:style style:name="Standard" style:family="paragraph"/><style:style style:name="A" style:family="paragraph" style:parent-style-name="Standard">{}</style:style><style:style style:name="B" style:family="paragraph" style:parent-style-name="Standard">{}</style:style></office:styles><office:automatic-styles><style:style style:name="P1" style:family="paragraph" style:parent-style-name="A">{}</style:style></office:automatic-styles><office:body><office:text>{paras}</office:text></office:body></office:document>"#,
        pp(default),
        pp(a),
        pp(b),
        pp(p1)
    );
    import_flat(xml.as_bytes()).unwrap().settings.consecutive_hyphen_limit
}

#[test]
fn a_paragraph_styles_hyphenation_limit_is_the_documents() {
    let l = |n: &str| format!(r#"fo:hyphenation-ladder-count="{n}""#);
    let cases: [(String, String, String, String, &[&str], u32); 8] = [
        // Named style A states 1; the paragraph's automatic style P1 is based on A.
        (String::new(), l("1"), String::new(), String::new(), &["P1"], 1),
        // The automatic style itself states 1.
        (String::new(), String::new(), String::new(), l("1"), &["P1"], 1),
        // A paragraph style's own limit beats the default style's.
        (l("2"), l("1"), String::new(), String::new(), &["A"], 1),
        // No limit stated on the automatic style beats the default style's 3.
        (l("3"), String::new(), String::new(), l("no-limit"), &["P1"], 0),
        // The limit most paragraphs have.
        (String::new(), l("2"), l("1"), String::new(), &["A", "B", "A"], 2),
        // A tie: the first paragraph's.
        (String::new(), l("2"), l("1"), String::new(), &["A", "B"], 2),
        // Nothing stated anywhere.
        (String::new(), String::new(), String::new(), String::new(), &["A", ""], 0),
        // Only the default style states one (as before).
        (l("2"), String::new(), String::new(), String::new(), &["A", ""], 2),
    ];
    for (default, a, b, p1, uses, want) in cases {
        assert_eq!(hyphen_limit(&default, &a, &b, &p1, uses), want, "default {default:?} A {a:?} B {b:?} P1 {p1:?} uses {uses:?}");
    }
}

#[test]
fn a_paragraph_styles_hyphenation_limit_is_read_from_a_package_too() {
    let content = format!(
        r#"<office:document-content {NS_T}><office:automatic-styles><style:style style:name="P1" style:family="paragraph" style:parent-style-name="Body"/></office:automatic-styles><office:body><office:text><text:p text:style-name="P1">Internationalization.</text:p></office:text></office:body></office:document-content>"#
    );
    let styles = format!(
        r#"<office:document-styles {NS_T}><office:styles><style:style style:name="Standard" style:family="paragraph"/><style:style style:name="Body" style:family="paragraph" style:parent-style-name="Standard"><style:paragraph-properties fo:hyphenation-ladder-count="1"/></style:style></office:styles></office:document-styles>"#
    );
    let d = import(&package(&content, Some(&styles))).unwrap();
    assert_eq!(d.settings.consecutive_hyphen_limit, 1);
}
