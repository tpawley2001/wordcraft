//! Paragraph spacing in lines (`w:beforeLines`/`w:afterLines`, ECMA-376 §17.3.1.33): read from
//! DOCX and laid out in the section's line pitch, and cancelled by commands that set the space
//! in points, as Word does. Fixtures are hand-written.

use serde_json::json;
use std::sync::Arc;
use wordcraft_doc::StoryRef;
use wordcraft_layout::{LayoutCache, LayoutOptions, Placed};

use crate::Session;

fn s() -> Session {
    Session::new(wordcraft_doc::Document::new())
}

fn run(s: &mut Session, id: &str, v: serde_json::Value) -> serde_json::Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
}

/// A Flat OPC package: three paragraphs, the middle one with `spacing` (the attributes of its
/// `w:spacing`), the others exactly 12 pt with no space, in a section with a 15.6 pt line grid;
/// with a styles part (setting no spacing) when `styles`.
fn flat_opc(spacing: &str, styles: bool) -> String {
    let plain = r#"<w:pPr><w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="exact"/></w:pPr>"#;
    let para = |ppr: &str, t: &str| format!("<w:p>{ppr}<w:r><w:t>{t}</w:t></w:r></w:p>");
    let body = [
        para(plain, "Above"),
        para(&format!(r#"<w:pPr><w:spacing {spacing} w:line="240" w:lineRule="exact"/></w:pPr>"#), "Heading"),
        para(plain, "Below"),
    ]
    .concat();
    let sect = r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1800" w:bottom="1440" w:left="1800" w:header="851" w:footer="992" w:gutter="0"/><w:docGrid w:type="lines" w:linePitch="312"/></w:sectPr>"#;
    let (rel, part) = if styles {
        (
            r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>"#,
            r#"<pkg:part pkg:name="/word/styles.xml" pkg:contentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"><pkg:xmlData><w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:docDefaults><w:rPrDefault><w:rPr><w:sz w:val="21"/></w:rPr></w:rPrDefault><w:pPrDefault/></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style></w:styles></pkg:xmlData></pkg:part>"#,
        )
    } else {
        ("", "")
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<?mso-application progid="Word.Document"?>
<pkg:package xmlns:pkg="http://schemas.microsoft.com/office/2006/xmlPackage">
  <pkg:part pkg:name="/_rels/.rels" pkg:contentType="application/vnd.openxmlformats-package.relationships+xml">
    <pkg:xmlData><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships></pkg:xmlData>
  </pkg:part>
  <pkg:part pkg:name="/word/_rels/document.xml.rels" pkg:contentType="application/vnd.openxmlformats-package.relationships+xml">
    <pkg:xmlData><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{rel}</Relationships></pkg:xmlData>
  </pkg:part>
  <pkg:part pkg:name="/word/document.xml" pkg:contentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml">
    <pkg:xmlData><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}{sect}</w:body></w:document></pkg:xmlData>
  </pkg:part>
  {part}
</pkg:package>"#
    )
}

/// The tops of the three paragraphs' first lines on page 1 of `spacing`'s document.
fn tops(spacing: &str, styles: bool) -> [f32; 3] {
    let d = wordcraft_docx::read_xml(flat_opc(spacing, styles).as_bytes()).expect("flat OPC reads");
    let l = wordcraft_layout::layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
    let y = |block: usize| {
        l.pages[0]
            .items
            .iter()
            .find_map(|it| match it {
                Placed::Lines { path, y, l0: 0, .. } if *path == wordcraft_doc::Path::top(block) => Some(*y),
                _ => None,
            })
            .unwrap_or_else(|| panic!("paragraph {block} not on page 1"))
    };
    [y(0), y(1), y(2)]
}

/// Measured in Word: a heading with `w:beforeLines="50" w:afterLines="50"` under a
/// `type="lines" linePitch="312"` grid has half a grid line (7.8 pt) before and after it, with or
/// without a styles part, and the lines win over stored points (`w:before="181"`, 9.05 pt).
#[test]
fn spacing_in_lines_from_docx_is_half_the_grid_pitch() {
    for styles in [false, true] {
        // The same gaps given in points (156 twips = 7.8 pt).
        let want = tops(r#"w:before="156" w:after="156""#, styles);
        let none = tops(r#"w:before="0" w:after="0""#, styles);
        assert!(want[1] - want[0] > none[1] - none[0] + 7.0, "the reference has a gap before (styles: {styles})");
        for spacing in [r#"w:beforeLines="50" w:afterLines="50""#, r#"w:before="181" w:beforeLines="50" w:afterLines="50""#] {
            let got = tops(spacing, styles);
            for i in 1..3 {
                let (g, w) = (got[i] - got[i - 1], want[i] - want[i - 1]);
                assert!((g - w).abs() < 0.01, "{spacing} (styles: {styles}): gap {i} is {g}, not {w}");
            }
        }
    }
}

/// Spacing in lines (`w:beforeLines`, from WPS Office and East Asian Word files) wins over the
/// points, so setting the space in points cancels it (`Some(0.0)`, which also beats lines
/// inherited from the style), as Word does; spacing in lines left alone is kept.
#[test]
fn spacing_commands_cancel_spacing_in_lines() {
    let mut s = s();
    run(&mut s, "text.insert", json!({"text": "From WPS"}));
    let rp = |s: &Session| s.doc.styles.resolve_para(&s.doc.para_at(&s.sel.focus).unwrap().props);
    let path = s.sel.focus.path.clone();
    let props = &mut s.doc.para_mut(StoryRef::Body, &path).unwrap().props;
    (props.space_before_lines, props.space_after_lines) = (Some(1.0), Some(0.5));
    assert_eq!((rp(&s).space_before, rp(&s).space_after), (12.0, 6.0));
    run(&mut s, "para.spacing", json!({"before": 3}));
    let props = &s.doc.para_at(&s.sel.focus).unwrap().props;
    assert_eq!((props.space_before_lines, props.space_after_lines), (Some(0.0), Some(0.5)), "only the space set is cancelled");
    assert_eq!((rp(&s).space_before, rp(&s).space_after), (3.0, 6.0));
    run(&mut s, "para.removeSpaceAfter", json!({}));
    assert_eq!(rp(&s).space_after, 0.0);
    // Lines from the document defaults are cancelled too.
    Arc::make_mut(&mut s.doc.styles).default_para.space_before_lines = Some(2.0);
    let path = s.sel.focus.path.clone();
    s.doc.para_mut(StoryRef::Body, &path).unwrap().props.space_before_lines = None;
    assert_eq!(rp(&s).space_before, 24.0);
    run(&mut s, "para.addSpaceBefore", json!({}));
    assert_eq!(rp(&s).space_before, 0.0, "Ctrl+0 takes away the inherited space");

    // Each selected paragraph is checked, not just the one at the caret.
    let mut t = Session::new(wordcraft_doc::Document::new());
    run(&mut t, "text.insert", json!({"text": "Plain"}));
    run(&mut t, "text.newParagraph", json!({}));
    run(&mut t, "text.insert", json!({"text": "From WPS"}));
    let path = t.sel.focus.path.clone();
    t.doc.para_mut(StoryRef::Body, &path).unwrap().props.space_before_lines = Some(1.0);
    run(&mut t, "select.all", json!({}));
    run(&mut t, "para.spacing", json!({"before": 3}));
    let props: Vec<_> = t.doc.body.iter().filter_map(|b| b.as_para()).map(|p| p.props.clone()).collect();
    assert_eq!(props.iter().map(|p| p.space_before_lines).collect::<Vec<_>>(), [None, Some(0.0)], "only the paragraph with lines gets 0");
    assert!(props.iter().all(|p| t.doc.styles.resolve_para(p).space_before == 3.0));
}

/// The Paragraph dialog's OK (`para.set`) cancels spacing in lines on the side whose space it
/// sets in points, inherited too; a side it doesn't set, or sets in lines along with the points,
/// keeps its lines.
#[test]
fn paragraph_dialog_spacing_cancels_spacing_in_lines() {
    let mut s = s();
    run(&mut s, "text.insert", json!({"text": "From WPS"}));
    let rp = |s: &Session| s.doc.styles.resolve_para(&s.doc.para_at(&s.sel.focus).unwrap().props);
    Arc::make_mut(&mut s.doc.styles).default_para.space_before_lines = Some(2.0);
    let path = s.sel.focus.path.clone();
    s.doc.para_mut(StoryRef::Body, &path).unwrap().props.space_after_lines = Some(0.5);
    assert_eq!((rp(&s).space_before, rp(&s).space_after), (24.0, 6.0));
    run(&mut s, "para.set", json!({"props": {"keepNext": true}}));
    assert_eq!((rp(&s).space_before, rp(&s).space_after), (24.0, 6.0), "other fields leave the lines alone");
    run(&mut s, "para.set", json!({"props": {"spaceBefore": 9}}));
    assert_eq!((rp(&s).space_before, rp(&s).space_after), (9.0, 6.0), "Before in points wins over the inherited lines; After keeps its own");
    run(&mut s, "para.set", json!({"props": {"spaceAfter": 4, "spaceAfterLines": 1.5}}));
    assert_eq!(rp(&s).space_after, 18.0, "lines given with the points stay");
}

/// Modify Style with Before/After in points: the style's spacing in lines, its own or inherited,
/// no longer wins over them (a WPS Normal with `w:beforeLines="100"` set to 6 pt before is 6 pt
/// on the page); lines given along with the points stay.
#[test]
fn modify_style_spacing_in_points_cancels_the_styles_lines() {
    let mut s = s();
    run(&mut s, "text.insert", json!({"text": "From WPS"}));
    let rp = |s: &Session| s.doc.styles.resolve_para(&s.doc.para_at(&s.sel.focus).unwrap().props);
    Arc::make_mut(&mut s.doc.styles).default_para.space_before_lines = Some(1.0);
    let normal = Arc::make_mut(&mut s.doc.styles).get_mut("Normal").expect("Normal");
    normal.para.space_after_lines = Some(0.5);
    assert_eq!((rp(&s).space_before, rp(&s).space_after), (12.0, 6.0));
    run(&mut s, "styles.modify", json!({"style": "Normal", "para": {"spaceBefore": 6}}));
    assert_eq!((rp(&s).space_before, rp(&s).space_after), (6.0, 6.0), "Before in points wins; After keeps its lines");
    run(&mut s, "styles.modify", json!({"style": "Normal", "para": {"spaceAfter": 4, "spaceAfterLines": 1.5}}));
    assert_eq!(rp(&s).space_after, 18.0, "lines given with the points stay");
    run(&mut s, "styles.modify", json!({"style": "Normal", "para": {"spaceAfter": 3}}));
    assert_eq!(rp(&s).space_after, 3.0);
}

/// Setting the space before in points in a table cell cancels spacing in lines from the table's
/// style too, which layout applies to the cell's paragraphs.
#[test]
fn spacing_in_points_in_a_cell_cancels_the_table_styles_lines() {
    use wordcraft_doc::{Style, StyleKind};
    let mut s = s();
    let mut tb = Style { id: "Spaced".into(), name: "Spaced".into(), kind: StyleKind::Table, ..Default::default() };
    tb.para.space_before_lines = Some(1.0);
    Arc::make_mut(&mut s.doc.styles).upsert(tb);
    run(&mut s, "insert.table", json!({"rows": 1, "cols": 1}));
    let at = s.doc.body.iter().position(|b| b.as_table().is_some()).expect("a table") as u32;
    let table = wordcraft_doc::Path(vec![at]);
    s.doc.table_mut(StoryRef::Body, &table).unwrap().props.style = Some("Spaced".into());
    run(&mut s, "caret.set", json!({"pos": {"story": "body", "path": [at, 0, 0, 0], "off": 0}}));
    let tp = s.doc.styles.table_style("Spaced").unwrap().para;
    let rp = |s: &Session| s.doc.styles.resolve_para_in(&s.doc.para_at(&s.sel.focus).unwrap().props, Some(&tp));
    assert_eq!(rp(&s).space_before, 12.0, "the table style's line");
    run(&mut s, "para.spacing", json!({"before": 3}));
    assert_eq!(rp(&s).space_before, 3.0, "the points win over the table style's lines");
    assert_eq!(s.doc.para_at(&s.sel.focus).unwrap().props.space_before_lines, Some(0.0));
}
