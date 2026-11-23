//! A shape's 3-D Format and 3-D Rotation (`a:scene3d`, `a:sp3d`, ECMA-376 Part 1 §20.1.4.1.26, §20.1.5.12)
//! survive open and save, written in schema order.

use crate::fixtures;

const PLAIN_SPPR: &str = r#"<a:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="635000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="156082"/></a:solidFill>"#;

fn body(three_d: &str) -> String {
    format!(
        r#"<w:p><w:r><w:t>x</w:t></w:r><w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="1270000" cy="635000"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:docPr id="1" name="Shape 1"/><wp:cNvGraphicFramePr/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvSpPr/><wps:spPr>{PLAIN_SPPR}{three_d}</wps:spPr><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#
    )
}

fn document_xml(bytes: &[u8]) -> String {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("word/document.xml").unwrap(), &mut xml).unwrap();
    xml
}

/// Open the shape with `three_d` in its spPr, save it; the saved bytes and document.xml.
fn round_trip(three_d: &str) -> (Vec<u8>, String) {
    let pkg = fixtures::docx(&body(three_d), &[], &[]);
    let d = wordcraft_docx::read(&pkg).expect("read");
    let bytes = wordcraft_docx::write(&d).expect("write");
    let xml = document_xml(&bytes);
    (bytes, xml)
}

/// The `a:scene3d` .. `a:sp3d` markup of the first shape in `xml`.
fn three_d_markup(xml: &str) -> String {
    let start = xml.find("<a:scene3d").unwrap_or_else(|| panic!("no a:scene3d: {xml}"));
    let end = if let Some(i) = xml[start..].find("</a:sp3d>") {
        start + i + "</a:sp3d>".len()
    } else {
        let i = xml[start..].find("<a:sp3d").unwrap_or_else(|| panic!("no a:sp3d: {xml}"));
        start + i + xml[start + i..].find("/>").unwrap() + 2
    };
    xml[start..end].to_string()
}

fn assert_idempotent(bytes: &[u8], xml: &str) {
    let again = wordcraft_docx::write(&wordcraft_docx::read(bytes).expect("reopen")).expect("resave");
    assert_eq!(three_d_markup(&document_xml(&again)), three_d_markup(xml));
}

const FULL: &str = r#"<a:scene3d><a:camera prst="isometricOffAxis1Right"/><a:lightRig rig="balanced" dir="t"><a:rot lat="0" lon="0" rev="1200000"/></a:lightRig></a:scene3d><a:sp3d extrusionH="254000" contourW="12700" prstMaterial="metal"><a:bevelT w="101600" h="38100" prst="angle"/><a:bevelB/><a:extrusionClr><a:srgbClr val="C00000"/></a:extrusionClr><a:contourClr><a:srgbClr val="FFC000"/></a:contourClr></a:sp3d>"#;

#[test]
fn full_3d_format_is_kept_in_schema_order() {
    let (bytes, xml) = round_trip(FULL);
    let at = |t: &str| xml.find(t).unwrap_or_else(|| panic!("{t} missing: {xml}"));
    let parts = [
        r#"<a:camera prst="isometricOffAxis1Right"/>"#,
        r#"<a:lightRig rig="balanced" dir="t"><a:rot lat="0" lon="0" rev="1200000"/></a:lightRig>"#,
        r#"<a:sp3d extrusionH="254000" contourW="12700" prstMaterial="metal">"#,
        r#"<a:bevelT w="101600" h="38100" prst="angle"/>"#,
        "<a:bevelB/>",
        r#"<a:extrusionClr><a:srgbClr val="C00000"/></a:extrusionClr>"#,
        r#"<a:contourClr><a:srgbClr val="FFC000"/></a:contourClr>"#,
    ];
    for w in parts.windows(2) {
        assert!(at(w[0]) < at(w[1]), "{} must come before {}: {xml}", w[0], w[1]);
    }
    assert!(at("<a:scene3d>") < at("<a:sp3d"), "{xml}");
    assert_eq!(xml.matches("<a:scene3d>").count(), 1, "{xml}");
    assert_idempotent(&bytes, &xml);
}

#[test]
fn camera_rotation_and_field_of_view_are_kept() {
    let three_d = r#"<a:scene3d><a:camera prst="perspectiveFront" fov="2700000"><a:rot lat="19800000" lon="1800000" rev="0"/></a:camera><a:lightRig rig="threePt" dir="t"/></a:scene3d><a:sp3d/>"#;
    let (bytes, xml) = round_trip(three_d);
    assert!(xml.contains(r#"<a:camera prst="perspectiveFront" fov="2700000"><a:rot lat="19800000" lon="1800000" rev="0"/></a:camera>"#), "{xml}");
    assert_idempotent(&bytes, &xml);
}

#[test]
fn depth_without_a_bevel_is_kept() {
    let three_d = r#"<a:scene3d><a:camera prst="orthographicFront"/><a:lightRig rig="threePt" dir="t"/></a:scene3d><a:sp3d extrusionH="76200"/>"#;
    let (bytes, xml) = round_trip(three_d);
    assert!(xml.contains(r#"<a:sp3d extrusionH="76200"/>"#), "{xml}");
    assert!(xml.contains("<a:scene3d>"), "{xml}");
    assert_idempotent(&bytes, &xml);
}

#[test]
fn unreadable_values_are_dropped_and_the_bevel_kept() {
    let three_d = r#"<a:scene3d><a:camera prst="orthographicFront"/><a:lightRig rig="threePt" dir="t"/></a:scene3d><a:sp3d extrusionH="abc" contourW="-5" prstMaterial="bogus"><a:bevelT prst="angle"/></a:sp3d>"#;
    let (bytes, xml) = round_trip(three_d);
    let sp3d = three_d_markup(&xml);
    assert!(sp3d.contains(r#"<a:sp3d><a:bevelT prst="angle"/></a:sp3d>"#), "{sp3d}");
    assert!(!sp3d.contains("extrusionH") && !sp3d.contains("contourW") && !sp3d.contains("prstMaterial"), "{sp3d}");
    assert_idempotent(&bytes, &xml);
}

#[test]
fn huge_depth_is_capped_at_1584_points() {
    let three_d =
        r#"<a:scene3d><a:camera prst="orthographicFront"/><a:lightRig rig="threePt" dir="t"/></a:scene3d><a:sp3d extrusionH="99999999999"/>"#;
    let (bytes, xml) = round_trip(three_d);
    assert!(xml.contains(r#"<a:sp3d extrusionH="20116800"/>"#), "{xml}");
    assert_idempotent(&bytes, &xml);
}
