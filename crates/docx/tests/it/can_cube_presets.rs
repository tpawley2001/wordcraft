//! #8230: Basic Shapes › Can and Cube and the flowchart Magnetic Disk (`a:prstGeom` `can`,
//! `cube`, `flowChartMagneticDisk`, ECMA-376 Part 1 §20.1.10.56) were read as rectangles and so
//! saved back as `rect`: opening and saving a document turned a cylinder into a box. Each keeps
//! its own shape and its adjust value now.
use std::io::Read;

use wordcraft_doc::{Document, InlineObject};

fn shape(name: &str, geom: &str) -> String {
    format!(
        r#"<w:r><w:drawing><wp:anchor distT="0" distB="0" distL="114300" distR="114300" simplePos="0" relativeHeight="1" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:posOffset>0</wp:posOffset></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>0</wp:posOffset></wp:positionV><wp:extent cx="1270000" cy="1905000"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:wrapNone/><wp:docPr id="1" name="{name}"/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="1905000"/></a:xfrm>{geom}<a:solidFill><a:srgbClr val="4080C0"/></a:solidFill></wps:spPr><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r>"#
    )
}

/// The kinds of the shapes in the first paragraph, by their JSON names.
fn kinds(d: &Document) -> Vec<String> {
    let p = d.body.iter().find_map(|b| b.as_para()).expect("a paragraph");
    p.objects
        .iter()
        .filter_map(|o| match o {
            InlineObject::Shape { kind, .. } => Some(serde_json::to_value(kind).unwrap().as_str().unwrap_or_default().to_string()),
            _ => None,
        })
        .collect()
}

fn document_xml(bytes: &[u8]) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    z.by_name("word/document.xml").unwrap().read_to_string(&mut xml).unwrap();
    xml
}

#[test]
fn can_cube_and_magnetic_disk_keep_their_preset_through_saving() {
    let body = [
        shape("Can", r#"<a:prstGeom prst="can"><a:avLst><a:gd name="adj" fmla="val 50000"/></a:avLst></a:prstGeom>"#),
        shape("Cube", r#"<a:prstGeom prst="cube"><a:avLst/></a:prstGeom>"#),
        shape("Disk", r#"<a:prstGeom prst="flowChartMagneticDisk"><a:avLst/></a:prstGeom>"#),
    ]
    .concat();
    let d = wordcraft_docx::read(&crate::fixtures::docx(&format!("<w:p>{body}</w:p>"), &[], &[])).unwrap();
    assert_eq!(kinds(&d), ["can", "cube", "flowchartMagneticDisk"], "each preset is read as its own shape");

    let bytes = wordcraft_docx::write(&d).unwrap();
    let xml = document_xml(&bytes);
    assert!(
        xml.contains(r#"<a:prstGeom prst="can"><a:avLst><a:gd name="adj" fmla="val 50000"/></a:avLst></a:prstGeom>"#),
        "the can is saved as a can with its adjust value: {xml}"
    );
    assert!(xml.contains(r#"<a:prstGeom prst="cube"><a:avLst/></a:prstGeom>"#), "the cube's default adjust is not written: {xml}");
    assert!(xml.contains(r#"<a:prstGeom prst="flowChartMagneticDisk"><a:avLst/></a:prstGeom>"#), "{xml}");
    assert!(!xml.contains(r#"prst="rect""#), "no shape turned into a rectangle: {xml}");
    assert_eq!(kinds(&wordcraft_docx::read(&bytes).unwrap()), kinds(&d), "and they open again the same");
}
