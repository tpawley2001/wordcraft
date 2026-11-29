//! Hyperlinks on a picture's or group's members survive the conversion to and from the flow
//! model as well as a DOCX save (storytold/craft-libs#3063). Original synthetic packages; the
//! 2×2 picture is generated in code.
use std::io::Write;
use std::sync::Arc;
use wordcraft_doc::{CharProps, Document, InlineObject};
use wordcraft_formats::model as flow;

fn png() -> Vec<u8> {
    let mut out = Vec::new();
    image::RgbaImage::from_pixel(2, 2, image::Rgba([20, 90, 200, 255]))
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .unwrap();
    out
}

fn package(body: &str) -> Vec<u8> {
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><w:body>{body}<w:sectPr/></w:body></w:document>"#
    );
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let doc_rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdPic" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/square.png"/><Relationship Id="rIdWeb" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.com/picture" TargetMode="External"/><Relationship Id="rIdRun" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.com/run" TargetMode="External"/></Relationships>"#;
    let types = r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
    let png = png();
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in [
        ("[Content_Types].xml", types.as_bytes()),
        ("_rels/.rels", rels.as_bytes()),
        ("word/document.xml", xml.as_bytes()),
        ("word/_rels/document.xml.rels", doc_rels.as_bytes()),
        ("word/media/square.png", png.as_slice()),
    ] {
        zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// The link on each picture of the first paragraph, in order.
fn picture_links(doc: &Document) -> Vec<Option<String>> {
    let p = doc.body[0].as_para().unwrap();
    p.object_offsets()
        .into_iter()
        .filter(|off| matches!(p.object_at(*off), Some(InlineObject::Image { .. })))
        .map(|off| p.props_of_char(off).link.clone())
        .collect()
}

#[test]
fn deepest_linked_vml_tree_survives_flow_and_docx() {
    fn check(doc: &Document) {
        let paragraph = doc.body[0].as_para().unwrap();
        assert_eq!(paragraph.objects.len(), 1);
        assert_eq!(paragraph.props_of_char(0).link.as_deref(), Some("https://example.com/root"));
        let mut object = &paragraph.objects[0];
        for level in 0..=8 {
            let InlineObject::Group { children, .. } = object else { panic!("group at level {level}") };
            assert_eq!(children.len(), 1);
            let expected = if level == 8 { "#last-picture".to_string() } else { format!("https://example.com/level{}", level + 1) };
            assert_eq!(children[0].link.as_deref(), Some(expected.as_str()));
            object = &children[0].obj;
        }
        let InlineObject::Image { media, w, h, .. } = object else { panic!("deepest picture") };
        assert_eq!(doc.media.get(media).unwrap().as_slice(), png().as_slice());
        assert!((*w - 6.0).abs() < 0.001 && (*h - 5.0).abs() < 0.001);
    }
    let mut members = r##"<v:shape style="width:6pt;height:5pt" href="#last-picture"><v:imagedata r:id="rIdPic"/></v:shape>"##.to_string();
    for level in (1..=8).rev() {
        members = format!(r#"<v:group style="width:12pt;height:8pt" coordsize="12,8" href="https://example.com/level{level}">{members}</v:group>"#,);
    }
    let body = format!(
        r#"<w:p><w:r><w:pict xmlns:v="urn:schemas-microsoft-com:vml"><v:group style="width:12pt;height:8pt" coordsize="12,8" href="https://example.com/root">{members}</v:group></w:pict></w:r></w:p>"#,
    );
    let imported = wordcraft_docx::read(&package(&body)).unwrap();
    check(&imported);
    let flow = flow::from_doc_with(&imported, flow::FlowOpts { boxes: true, paras: true, ..Default::default() });
    let rebuilt = flow::to_doc(&flow);
    check(&rebuilt);
    let reopened = wordcraft_docx::read(&wordcraft_docx::write(&rebuilt).unwrap()).unwrap();
    check(&reopened);
}

/// Original Flow callers used the mark for a textless paragraph's single drawing.
#[test]
fn a_single_flow_picture_keeps_its_paragraph_mark_link() {
    const MARK: &str = "https://example.com/paragraph";
    const OWN: &str = "https://example.com/object";
    let bytes = Arc::new(png());
    for (links, text, expected) in [
        (vec![None], false, vec![Some(MARK)]),
        (vec![Some(OWN)], false, vec![Some(OWN)]),
        (vec![Some("")], false, vec![None]),
        (vec![None, None], false, vec![None, None]),
        (vec![Some(OWN), None], false, vec![Some(OWN), None]),
        (vec![None, Some(OWN)], false, vec![None, Some(OWN)]),
        (vec![None], true, vec![None]),
    ] {
        let inlines = links
            .into_iter()
            .map(|link| {
                let mut picture = flow::make_img(bytes.clone(), Some(12.0), Some(6.0), "original picture").unwrap();
                picture.link = link.map(str::to_string);
                flow::Inline::Image(picture)
            })
            .collect();
        let mut paragraph =
            flow::Para { inlines, mark: Some(Box::new(CharProps { link: Some(MARK.into()), ..Default::default() })), ..Default::default() };
        if text {
            paragraph.push_text("beside the picture", &Default::default());
        }
        let flow = flow::Flow { blocks: vec![flow::FBlock::Para(paragraph)], ..Default::default() };
        let model = flow::to_doc(&flow);
        let reopened = wordcraft_docx::read(&wordcraft_docx::write(&model).unwrap()).unwrap();
        let expected: Vec<_> = expected.into_iter().map(|target| target.map(str::to_string)).collect();
        for current in [&model, &reopened] {
            assert_eq!(
                picture_links(current),
                expected,
                "only the legacy single drawing inherits the mark; explicit targets and neighbors keep their own scope"
            );
            let paragraph = current.body[0].as_para().unwrap();
            assert_eq!(paragraph.objects.len(), expected.len());
            for object in &paragraph.objects {
                let InlineObject::Image { media, w, h, .. } = object else { panic!("the picture remains a picture") };
                assert_eq!(current.media.get(media).unwrap().as_slice(), bytes.as_slice());
                assert!((*w - 12.0).abs() < 0.001 && (*h - 6.0).abs() < 0.001, "the original picture size is retained");
            }
        }
    }
}

/// The legacy paragraph target has the same byte limit as an object's own target.
#[test]
fn a_single_flow_picture_bounds_its_inherited_mark_target() {
    const OWN: &str = "https://example.com/object";
    let prefix = "https://example.com/";
    let remaining = flow::MAX_LINK - prefix.len();
    let ascii = format!("{prefix}{}", "a".repeat(remaining));
    let utf8 = format!("{prefix}{}{}", "é".repeat(remaining / 2), "a".repeat(remaining % 2));
    let ascii_over = format!("{ascii}a");
    let utf8_over = format!("{utf8}a");
    let bytes = Arc::new(png());
    for (mark, links, expected) in [
        (ascii.as_str(), vec![None], vec![Some(ascii.as_str())]),
        (ascii_over.as_str(), vec![None], vec![None]),
        (utf8.as_str(), vec![None], vec![Some(utf8.as_str())]),
        (utf8_over.as_str(), vec![None], vec![None]),
        (ascii_over.as_str(), vec![Some(OWN)], vec![Some(OWN)]),
        (ascii_over.as_str(), vec![Some("")], vec![None]),
        (ascii_over.as_str(), vec![Some(" \t ")], vec![None]),
        (ascii_over.as_str(), vec![Some(ascii_over.as_str())], vec![None]),
        (OWN, vec![Some(utf8_over.as_str())], vec![None]),
        (ascii_over.as_str(), vec![None, None], vec![None, None]),
        (ascii_over.as_str(), vec![Some(OWN), None], vec![Some(OWN), None]),
        (ascii_over.as_str(), vec![None, Some(OWN)], vec![None, Some(OWN)]),
    ] {
        let inlines = links
            .into_iter()
            .map(|link| {
                let mut picture = flow::make_img(bytes.clone(), Some(12.0), Some(6.0), "original picture").unwrap();
                picture.link = link.map(str::to_string);
                flow::Inline::Image(picture)
            })
            .collect();
        let paragraph =
            flow::Para { inlines, mark: Some(Box::new(CharProps { link: Some(mark.into()), ..Default::default() })), ..Default::default() };
        let flow = flow::Flow { blocks: vec![flow::FBlock::Para(paragraph)], ..Default::default() };
        let expected: Vec<_> = expected.into_iter().map(|target| target.map(str::to_string)).collect();
        let check = |current: &Document| {
            assert_eq!(picture_links(current), expected, "each drawing keeps only its own or eligible inherited target");
            let paragraph = current.body[0].as_para().unwrap();
            assert_eq!(paragraph.objects.len(), expected.len());
            for object in &paragraph.objects {
                let InlineObject::Image { media, w, h, .. } = object else { panic!("the picture remains a picture") };
                assert_eq!(current.media.get(media).unwrap().as_slice(), bytes.as_slice());
                assert!((*w - 12.0).abs() < 0.001 && (*h - 6.0).abs() < 0.001, "the original picture size is retained");
            }
        };
        let model = flow::to_doc(&flow);
        check(&model);
        let reopened = wordcraft_docx::read(&wordcraft_docx::write(&model).unwrap()).unwrap();
        check(&reopened);
    }
}
