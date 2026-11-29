//! SVG pictures ([MS-ODRAWXML] 2.26.1.1 `asvg:svgBlip`): Word keeps a PNG in the main `a:blip`
//! and points at the SVG part from the blip's extension list. Open and save keeps the SVG part,
//! its relationship, its content type and the extension, so Word still shows the vector picture.
use std::io::Read;

use super::fixtures::zip;

const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0, 144, 119, 83, 222, 0, 0, 0, 12, 73, 68, 65,
    84, 120, 156, 99, 248, 207, 192, 0, 0, 3, 1, 1, 0, 201, 254, 146, 239, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];
const SVG: &str =
    r##"<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96" viewBox="0 0 96 96"><circle cx="48" cy="48" r="40" fill="#4472C4"/></svg>"##;

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture""#;
const IMG: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";
const CT: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Default Extension="svg" ContentType="image/svg+xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/header1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"/></Types>"#;
const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;

/// A picture's `a:graphic`, PNG `png_rid`, with an svgBlip extension to `svg_rid`.
fn graphic(png_rid: &str, svg_rid: &str) -> String {
    format!(
        r#"<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="1" name="Graphic 1"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="{png_rid}"><a:extLst><a:ext uri="{{96DAC541-7B7A-43D3-8B79-37D633B846F1}}"><asvg:svgBlip xmlns:asvg="http://schemas.microsoft.com/office/drawing/2016/SVG/main" r:embed="{svg_rid}"/></a:ext></a:extLst></a:blip><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="914400" cy="914400"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic>"#
    )
}

fn inline(png_rid: &str, svg_rid: &str) -> String {
    format!(
        r#"<w:p><w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="914400" cy="914400"/><wp:docPr id="1" name="Graphic 1"/>{}</wp:inline></w:drawing></w:r></w:p>"#,
        graphic(png_rid, svg_rid)
    )
}

fn anchor(png_rid: &str, svg_rid: &str) -> String {
    format!(
        r#"<w:p><w:r><w:drawing><wp:anchor distT="0" distB="0" distL="114300" distR="114300" simplePos="0" relativeHeight="1" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:posOffset>0</wp:posOffset></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>0</wp:posOffset></wp:positionV><wp:extent cx="914400" cy="914400"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:wrapSquare wrapText="bothSides"/><wp:docPr id="2" name="Graphic 2"/>{}</wp:anchor></w:drawing></w:r></w:p>"#,
        graphic(png_rid, svg_rid)
    )
}

fn rels(list: &[(&str, &str)]) -> String {
    let mut s =
        String::from(r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#);
    for (id, target) in list {
        s.push_str(&format!(r#"<Relationship Id="{id}" Type="{IMG}" Target="{target}"/>"#));
    }
    s.push_str("</Relationships>");
    s
}

/// A package whose body holds an inline SVG picture (PNG rId4, SVG `svg_rid`; rId5 is the SVG).
fn body_package(svg_rid: &str) -> Vec<u8> {
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {NS}><w:body>{}<w:sectPr/></w:body></w:document>"#,
        inline("rId4", svg_rid)
    );
    let r = rels(&[("rId4", "media/image1.png"), ("rId5", "media/image2.svg")]);
    zip(&[
        ("[Content_Types].xml", CT.as_bytes()),
        ("_rels/.rels", ROOT_RELS.as_bytes()),
        ("word/document.xml", doc.as_bytes()),
        ("word/_rels/document.xml.rels", r.as_bytes()),
        ("word/media/image1.png", PNG),
        ("word/media/image2.svg", SVG.as_bytes()),
    ])
}

/// A package whose default header holds a floating SVG picture.
fn header_package() -> Vec<u8> {
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {NS}><w:body><w:p><w:r><w:t>Body</w:t></w:r></w:p><w:sectPr><w:headerReference w:type="default" r:id="rId9"/></w:sectPr></w:body></w:document>"#
    );
    let hdr = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:hdr {NS}>{}</w:hdr>"#, anchor("rId1", "rId2"));
    let doc_rels = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/></Relationships>"#;
    let hdr_rels = rels(&[("rId1", "media/image1.png"), ("rId2", "media/image2.svg")]);
    zip(&[
        ("[Content_Types].xml", CT.as_bytes()),
        ("_rels/.rels", ROOT_RELS.as_bytes()),
        ("word/document.xml", doc.as_bytes()),
        ("word/_rels/document.xml.rels", doc_rels.as_bytes()),
        ("word/header1.xml", hdr.as_bytes()),
        ("word/_rels/header1.xml.rels", hdr_rels.as_bytes()),
        ("word/media/image1.png", PNG),
        ("word/media/image2.svg", SVG.as_bytes()),
    ])
}

fn round_trip(bytes: &[u8]) -> Vec<u8> {
    let doc = wordcraft_docx::read(bytes).expect("reads");
    wordcraft_docx::write(&doc).expect("writes")
}

fn parts(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    (0..zip.len())
        .map(|i| {
            let mut f = zip.by_index(i).unwrap();
            let mut b = Vec::new();
            f.read_to_end(&mut b).unwrap();
            (f.name().to_string(), b)
        })
        .collect()
}

fn text(parts: &[(String, Vec<u8>)], name: &str) -> String {
    parts.iter().find(|(n, _)| n == name).map(|(_, b)| String::from_utf8_lossy(b).into_owned()).unwrap_or_else(|| panic!("no part {name}"))
}

fn svg_parts(parts: &[(String, Vec<u8>)]) -> Vec<&(String, Vec<u8>)> {
    parts.iter().filter(|(n, _)| n.to_ascii_lowercase().ends_with(".svg")).collect()
}

/// The `r:embed` of the first `svgBlip` in `xml` (any prefix).
fn svg_rid(xml: &str) -> Option<String> {
    let at = xml.find(":svgBlip")?;
    let el = &xml[at..at + xml[at..].find('>')?];
    let v = el.split("r:embed=\"").nth(1)?;
    Some(v.split('"').next()?.to_string())
}

/// The target of relationship `rid` in a rels part, and whether it is an image relationship.
fn target(rels: &str, rid: &str) -> Option<(String, bool)> {
    let rel = rels.split("<Relationship ").find(|r| r.contains(&format!("Id=\"{rid}\"")))?;
    let t = rel.split("Target=\"").nth(1)?.split('"').next()?.to_string();
    Some((t, rel.contains(&format!("Type=\"{IMG}\""))))
}

fn svg_content_type(ct: &str, part: &str) -> bool {
    let ext_ok = ct.split("<Default ").any(|d| d.to_ascii_lowercase().contains("extension=\"svg\"") && d.contains("ContentType=\"image/svg+xml\""));
    let over_ok = ct.split("<Override ").any(|o| o.contains(&format!("PartName=\"/{part}\"")) && o.contains("ContentType=\"image/svg+xml\""));
    ext_ok || over_ok
}

/// Checks a saved package keeps the SVG picture of story part `story` (rels `story_rels`).
fn assert_svg_kept(saved: &[u8], story: &str, story_rels: &str) {
    let p = parts(saved);
    let svgs = svg_parts(&p);
    assert_eq!(svgs.len(), 1, "one SVG part: {:?}", p.iter().map(|x| &x.0).collect::<Vec<_>>());
    let (svg_name, svg_bytes) = svgs[0];
    assert_eq!(svg_bytes.as_slice(), SVG.as_bytes(), "the SVG bytes are unchanged");
    let xml = text(&p, story);
    assert!(xml.contains("96DAC541-7B7A-43D3-8B79-37D633B846F1"), "the SVG extension's uri is written");
    let rid = svg_rid(&xml).expect("an svgBlip with r:embed");
    let rels = text(&p, story_rels);
    let (t, is_image) = target(&rels, &rid).expect("the svgBlip's relationship");
    assert!(is_image, "an image relationship");
    let dir = story.rsplit_once('/').map_or("", |(d, _)| d);
    let resolved = if let Some(abs) = t.strip_prefix('/') { abs.to_string() } else { format!("{dir}/{t}") };
    assert_eq!(resolved, svg_name.as_str(), "it targets the SVG part");
    assert!(svg_content_type(&text(&p, "[Content_Types].xml"), svg_name), "the SVG part is image/svg+xml");
    // The PNG stays the main picture.
    let main = xml.split("<a:blip ").nth(1).and_then(|s| s.split("r:embed=\"").nth(1)).and_then(|s| s.split('"').next()).expect("a:blip r:embed");
    let (png, _) = target(&rels, main).expect("the PNG's relationship");
    assert!(png.to_ascii_lowercase().ends_with(".png"), "the main blip is the PNG: {png}");
}

#[test]
fn an_svg_picture_keeps_its_svg_through_a_save() {
    assert_svg_kept(&round_trip(&body_package("rId5")), "word/document.xml", "word/_rels/document.xml.rels");
}

#[test]
fn an_svg_picture_saved_twice_keeps_one_svg_part() {
    assert_svg_kept(&round_trip(&round_trip(&body_package("rId5"))), "word/document.xml", "word/_rels/document.xml.rels");
}

#[test]
fn an_svg_blip_with_a_missing_relationship_is_dropped_and_the_png_kept() {
    let saved = round_trip(&body_package("rId77"));
    let p = parts(&saved);
    assert!(svg_parts(&p).is_empty(), "no SVG part");
    let xml = text(&p, "word/document.xml");
    assert!(!xml.contains("svgBlip"), "no svgBlip");
    assert!(xml.contains("<a:blip "), "the PNG picture is kept");
}

#[test]
fn a_floating_svg_picture_in_a_header_keeps_its_svg() {
    let saved = round_trip(&header_package());
    let p = parts(&saved);
    let hdr = p
        .iter()
        .map(|(n, _)| n.clone())
        .find(|n| n.starts_with("word/header") && n.ends_with(".xml") && text(&p, n).contains("<a:blip "))
        .expect("a header with the picture");
    let file = hdr.rsplit('/').next().unwrap();
    assert_svg_kept(&saved, &hdr, &format!("word/_rels/{file}.rels"));
}
