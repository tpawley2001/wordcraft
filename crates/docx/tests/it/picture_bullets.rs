//! Picture bullets: `w:numPicBullet` (ECMA-376 Part 1 §17.9.20) and a level's `w:lvlPicBulletId`
//! (§17.9.11). The picture lives in numbering.xml's own relationships. It must survive open and save.
use std::io::Read;

use super::fixtures::zip;

/// A 2×2 red PNG.
const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 2, 8, 2, 0, 0, 0, 253, 212, 154, 115, 0, 0, 0, 19, 73, 68, 65,
    84, 120, 156, 99, 248, 207, 192, 240, 159, 1, 140, 255, 51, 48, 0, 0, 31, 238, 3, 253, 53, 27, 0, 51, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96,
    130,
];

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office""#;
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";

const VML_BULLET: &str = r##"<w:pict><v:shape id="_x0000_i1025" type="#_x0000_t75" style="width:11.25pt;height:11.25pt" o:bullet="t"><v:imagedata r:id="rIdPic" o:title=""/></v:shape></w:pict>"##;
const DML_BULLET: &str = r#"<w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="142875" cy="142875"/><wp:docPr id="1" name="Picture 1"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="1" name="b.png"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="rIdPic"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="142875" cy="142875"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing>"#;

/// A document with one bulleted paragraph whose level 0 uses picture bullet `pic_id`;
/// `bullet` is the numPicBullet content (None = no numPicBullet at all), `with_image` adds the part.
fn file(bullet: Option<&str>, pic_id: u32, with_image: bool) -> Vec<u8> {
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {NS}><w:body><w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>Item</w:t></w:r></w:p></w:body></w:document>"#
    );
    let pb = bullet.map(|b| format!(r#"<w:numPicBullet w:numPicBulletId="0">{b}</w:numPicBullet>"#)).unwrap_or_default();
    let numbering = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:numbering {NS}>{pb}<w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="&#xF0B7;"/><w:lvlPicBulletId w:val="{pic_id}"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr><w:rPr><w:rFonts w:ascii="Symbol" w:hAnsi="Symbol" w:hint="default"/></w:rPr></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#
    );
    let doc_rels = format!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{R}numbering" Target="numbering.xml"/></Relationships>"#
    );
    let num_rels = format!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdPic" Type="{R}image" Target="media/image1.png"/></Relationships>"#
    );
    let root = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{R}officeDocument" Target="word/document.xml"/></Relationships>"#
    );
    let mut entries: Vec<(&str, &[u8])> = vec![
        ("_rels/.rels", root.as_bytes()),
        ("word/document.xml", doc.as_bytes()),
        ("word/_rels/document.xml.rels", doc_rels.as_bytes()),
        ("word/numbering.xml", numbering.as_bytes()),
        ("word/_rels/numbering.xml.rels", num_rels.as_bytes()),
    ];
    if with_image {
        entries.push(("word/media/image1.png", PNG));
    }
    zip(&entries)
}

fn parts(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    (0..z.len())
        .map(|i| {
            let mut f = z.by_index(i).unwrap();
            let mut b = Vec::new();
            f.read_to_end(&mut b).unwrap();
            (f.name().to_string(), b)
        })
        .collect()
}

fn part(bytes: &[u8], name: &str) -> Option<String> {
    parts(bytes).into_iter().find(|(n, _)| n == name).map(|(_, b)| String::from_utf8_lossy(&b).into_owned())
}

fn attr<'a>(xml: &'a str, after: &str, name: &str) -> Option<&'a str> {
    let at = xml.find(after)?;
    let rest = &xml[at..];
    let k = rest.find(&format!("{name}=\""))? + name.len() + 2;
    rest[k..].split('"').next()
}

/// Save the opened file and check the picture bullet is still there and still points at the PNG.
fn assert_kept(saved: &[u8]) {
    let num = part(saved, "word/numbering.xml").expect("numbering.xml saved");
    let pb = num.find("<w:numPicBullet ").expect("numPicBullet written");
    let first_abs = num.find("<w:abstractNum ").expect("abstractNum written");
    assert!(pb < first_abs, "numPicBullet must come before the first abstractNum: {num}");
    let pb_id = attr(&num, "<w:numPicBullet ", "w:numPicBulletId").unwrap();
    let lvl_id = attr(&num, "<w:lvlPicBulletId ", "w:val").expect("lvlPicBulletId written");
    assert_eq!(pb_id, lvl_id, "the level must point at the written picture bullet");
    let lvl_text = num.find("<w:lvlText ").unwrap();
    let lvl_pic = num.find("<w:lvlPicBulletId ").unwrap();
    assert!(lvl_text < lvl_pic, "lvlPicBulletId follows lvlText (§17.9.6 sequence)");
    let rid = attr(&num, "<w:numPicBullet ", "r:id").or_else(|| attr(&num, "<w:numPicBullet ", "r:embed")).expect("picture r:id");
    let rels = part(saved, "word/_rels/numbering.xml.rels").expect("numbering.xml.rels saved");
    let target = attr(&rels, &format!("Id=\"{rid}\""), "Target").expect("relationship for the picture");
    let path = if let Some(t) = target.strip_prefix('/') { t.to_string() } else { format!("word/{target}") };
    let img = parts(saved).into_iter().find(|(n, _)| *n == path).map(|(_, b)| b).expect("image part saved");
    assert_eq!(img, PNG, "the same picture bytes");
}

#[test]
fn a_vml_picture_bullet_is_kept_on_save() {
    let d = wordcraft_docx::read(&file(Some(VML_BULLET), 0, true)).unwrap();
    assert_kept(&wordcraft_docx::write(&d).unwrap());
}

#[test]
fn a_drawingml_picture_bullet_is_kept_on_save() {
    let d = wordcraft_docx::read(&file(Some(DML_BULLET), 0, true)).unwrap();
    assert_kept(&wordcraft_docx::write(&d).unwrap());
}

#[test]
fn a_picture_bullet_survives_two_round_trips() {
    let d = wordcraft_docx::read(&file(Some(VML_BULLET), 0, true)).unwrap();
    let once = wordcraft_docx::write(&d).unwrap();
    let twice = wordcraft_docx::write(&wordcraft_docx::read(&once).unwrap()).unwrap();
    assert_kept(&twice);
    let n = part(&twice, "word/numbering.xml").unwrap();
    assert_eq!(n.matches("<w:numPicBullet ").count(), 1, "no duplicate picture bullets: {n}");
}

#[test]
fn a_dangling_picture_bullet_id_keeps_the_character_bullet() {
    for bytes in [file(None, 7, true), file(Some(VML_BULLET), 0, false), file(Some(VML_BULLET), 3, true)] {
        let d = wordcraft_docx::read(&bytes).unwrap();
        let lvl = d.numbering.level(1, 0).expect("level 0 of list 1");
        assert_eq!(lvl.text, "\u{F0B7}", "the lvlText bullet stays as the fallback");
        let saved = wordcraft_docx::write(&d).unwrap();
        let num = part(&saved, "word/numbering.xml").unwrap();
        assert!(!num.contains("<w:lvlPicBulletId "), "never write an lvlPicBulletId without its picture: {num}");
    }
}
