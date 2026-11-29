//! A legacy (VML) shape filled with a picture keeps it through open and save (storytold/wordcraft#8097).
//! Measured in Microsoft 365 Word 16.0.20625: Word draws and keeps a `v:fill` picture of type `frame`
//! or `tile` on rectangles, ovals and text boxes, with or without an `o:title`.
use std::io::{Read, Write};

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;

/// A tiny opaque PNG (8x8, solid red), built by hand so the test needs no image crate.
fn red_png() -> Vec<u8> {
    fn crc(data: &[u8]) -> u32 {
        let mut c = 0xFFFF_FFFFu32;
        for &b in data {
            c ^= u32::from(b);
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
        !c
    }
    fn chunk(out: &mut Vec<u8>, kind: &[u8], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        out.extend_from_slice(&body);
        out.extend_from_slice(&crc(&body).to_be_bytes());
    }
    // Stored (uncompressed) deflate block inside a zlib stream.
    let row: Vec<u8> = std::iter::once(0u8).chain([200u8, 30, 30].repeat(8)).collect();
    let raw = row.repeat(8);
    let mut z = vec![0x78, 0x01, 0x01];
    z.extend_from_slice(&(raw.len() as u16).to_le_bytes());
    z.extend_from_slice(&(!(raw.len() as u16)).to_le_bytes());
    z.extend_from_slice(&raw);
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + u32::from(x)) % 65521;
        b = (b + a) % 65521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&8u32.to_be_bytes());
    ihdr.extend_from_slice(&8u32.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(&mut png, b"IHDR", &ihdr);
    chunk(&mut png, b"IDAT", &z);
    chunk(&mut png, b"IEND", &[]);
    png
}

fn package(shape: &str) -> Vec<u8> {
    let ct = r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
    let root = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let rels = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId7" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/image1.png"/></Relationships>"#;
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {NS}><w:body><w:p><w:r><w:t xml:space="preserve">Before </w:t></w:r><w:r><w:pict>{shape}</w:pict></w:r><w:r><w:t xml:space="preserve"> after</w:t></w:r></w:p></w:body></w:document>"#
    );
    let png = red_png();
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, body) in [
        ("[Content_Types].xml", ct.as_bytes()),
        ("_rels/.rels", root.as_bytes()),
        ("word/document.xml", doc.as_bytes()),
        ("word/_rels/document.xml.rels", rels.as_bytes()),
        ("word/media/image1.png", png.as_slice()),
    ] {
        zw.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(body).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

const SHAPES: [(&str, &str); 5] = [
    ("oval, frame, title", r#"<v:oval id="s1" style="width:144pt;height:72pt"><v:fill r:id="rId7" o:title="pic" type="frame"/></v:oval>"#),
    ("oval, tile, title", r#"<v:oval id="s2" style="width:144pt;height:72pt"><v:fill r:id="rId7" o:title="pic" type="tile"/></v:oval>"#),
    ("rect, frame, no title", r#"<v:rect id="s3" style="width:144pt;height:72pt"><v:fill r:id="rId7" type="frame"/></v:rect>"#),
    (
        "text box, frame, no title",
        r#"<v:rect id="s4" style="width:144pt;height:72pt"><v:fill r:id="rId7" type="frame"/><v:textbox><w:txbxContent><w:p><w:r><w:t>Inside</w:t></w:r></w:p></w:txbxContent></v:textbox></v:rect>"#,
    ),
    ("rect, tile, title", r#"<v:rect id="s5" style="width:144pt;height:72pt"><v:fill r:id="rId7" o:title="pic" type="tile"/></v:rect>"#),
];

fn part(bytes: &[u8], name: &str) -> Option<Vec<u8>> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut f = zip.by_name(name).ok()?;
    let mut out = Vec::new();
    f.read_to_end(&mut out).unwrap();
    Some(out)
}

fn names(bytes: &[u8]) -> Vec<String> {
    let zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    zip.file_names().map(str::to_string).collect()
}

/// The ids of the image relationships of the document part, with their targets.
fn image_rels(bytes: &[u8]) -> Vec<(String, String)> {
    let rels = String::from_utf8(part(bytes, "word/_rels/document.xml.rels").unwrap_or_default()).unwrap();
    rels.split("<Relationship ")
        .skip(1)
        .filter(|r| r.contains("relationships/image\""))
        .filter_map(|r| {
            let attr = |k: &str| r.split(&format!("{k}=\"")).nth(1).and_then(|v| v.split('"').next()).map(str::to_string);
            Some((attr("Id")?, attr("Target")?))
        })
        .collect()
}

#[test]
fn a_vml_picture_fill_survives_open_and_save() {
    let png = red_png();
    for (label, shape) in SHAPES {
        let doc = wordcraft_docx::read(&package(shape)).unwrap();
        let saved = wordcraft_docx::write(&doc).unwrap();
        let media: Vec<String> = names(&saved).into_iter().filter(|n| n.starts_with("word/media/")).collect();
        let kept = media.iter().find(|n| part(&saved, n).as_deref() == Some(png.as_slice()));
        let kept = kept.unwrap_or_else(|| panic!("{label}: the picture's media part is gone: {media:?}"));
        let target = kept.trim_start_matches("word/");
        let rels = image_rels(&saved);
        let (id, _) = rels
            .iter()
            .find(|(_, t)| t.trim_start_matches('/').trim_start_matches("word/") == target)
            .unwrap_or_else(|| panic!("{label}: no relationship to {target}: {rels:?}"));
        let xml = String::from_utf8(part(&saved, "word/document.xml").unwrap()).unwrap();
        let referenced = xml.contains(&format!(r#"r:embed="{id}""#)) || xml.contains(&format!(r#"r:id="{id}""#));
        assert!(referenced, "{label}: the shape no longer refers to its picture {id}: {xml}");
        assert!(
            !xml.contains(r#"<a:srgbClr val="FFFFFF"/></a:solidFill><a:ln"#) || xml.contains("<a:blipFill"),
            "{label}: saved with a plain white fill: {xml}"
        );
    }
}

#[test]
fn a_vml_picture_fill_is_still_there_after_a_second_round_trip() {
    let png = red_png();
    for (label, shape) in SHAPES {
        let once = wordcraft_docx::write(&wordcraft_docx::read(&package(shape)).unwrap()).unwrap();
        let twice = wordcraft_docx::write(&wordcraft_docx::read(&once).unwrap()).unwrap();
        let media: Vec<String> = names(&twice).into_iter().filter(|n| n.starts_with("word/media/")).collect();
        assert!(media.iter().any(|n| part(&twice, n).as_deref() == Some(png.as_slice())), "{label}: lost on the second save: {media:?}");
    }
}

#[test]
fn the_text_box_keeps_its_text_over_the_picture() {
    let (_, shape) = SHAPES[3];
    let saved = wordcraft_docx::write(&wordcraft_docx::read(&package(shape)).unwrap()).unwrap();
    let xml = String::from_utf8(part(&saved, "word/document.xml").unwrap()).unwrap();
    assert!(xml.contains(">Inside<"), "{xml}");
}
