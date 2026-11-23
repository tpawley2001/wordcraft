//! Word-style VML text watermarks in a header (from storytold/wordcraft#2368): a `v:fill color`
//! gives the colour when the shape has no `fillcolor` (ECMA-376 Part 4, VML `fill`), any shape id
//! containing "watermark" counts as a watermark, and a whole-turn rotation is horizontal.

use wordcraft_doc::props::Rgb;

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office""#;

/// Reads a document whose default header holds `shape` and returns its watermark.
fn watermark(shape: &str) -> Option<wordcraft_doc::Watermark> {
    let header = format!(r#"<w:hdr {NS}><w:p><w:r><w:pict>{shape}</w:pict></w:r></w:p></w:hdr>"#);
    let body = r#"<w:p><w:r><w:t>Body</w:t></w:r></w:p><w:sectPr><w:headerReference w:type="default" r:id="rIdH"/></w:sectPr>"#;
    let d = wordcraft_docx::read(&super::fixtures::docx(body, &[("rIdH", "header", "header1.xml")], &[("word/header1.xml", &header)])).unwrap();
    d.settings.watermark.clone()
}

/// A shape with id `id`, extra attributes `attrs`, `style`, and child elements `fill` before its textpath.
fn shape(id: &str, attrs: &str, style: &str, fill: &str) -> String {
    format!(
        r##"<v:shape id="{id}" type="#_x0000_t136" style="position:absolute;width:300pt;height:60pt;{style}" {attrs}>{fill}<v:textpath string="DRAFT"/></v:shape>"##
    )
}

#[test]
fn v_fill_color_is_the_colour_when_the_shape_has_no_fillcolor() {
    let wm = watermark(&shape("WordWatermarkObject42", "", "rotation:360", r##"<v:fill color="#112233" opacity=".5"/>"##)).expect("watermark");
    assert_eq!((wm.text.as_str(), wm.color, wm.diagonal, wm.semitransparent), ("DRAFT", Rgb(0x11, 0x22, 0x33), false, true));
}

#[test]
fn fillcolor_wins_over_v_fill_color() {
    let wm = watermark(&shape("PowerPlusWaterMarkObject1", r##"fillcolor="#445566""##, "", r##"<v:fill color="#112233"/>"##)).expect("watermark");
    assert_eq!(wm.color, Rgb(0x44, 0x55, 0x66));
}

#[test]
fn any_id_containing_watermark_counts() {
    for id in ["WordWatermarkObject42", "Watermark1", "wordpicturewatermark3", "PowerPlusWaterMarkObject7"] {
        assert!(watermark(&shape(id, r#"fillcolor="silver""#, "", "")).is_some(), "{id}");
    }
    assert!(watermark(&shape("Logo1", r#"fillcolor="silver""#, "", "")).is_none(), "other header WordArt stays a shape");
}

#[test]
fn whole_turns_are_horizontal_and_other_turns_diagonal() {
    for (rot, diagonal) in [("0", false), ("360", false), ("-360", false), ("720", false), ("315", true), ("-45", true), ("45", true)] {
        let wm = watermark(&shape("PowerPlusWaterMarkObject1", r#"fillcolor="silver""#, &format!("rotation:{rot}"), "")).expect("watermark");
        assert_eq!(wm.diagonal, diagonal, "rotation:{rot}");
    }
}
