//! Embedded OLE objects ([`OleObject`]) in a document: kept as Word keeps them in a .docx, a
//! `w:object` (ECMA-376 §17.3.3.19) whose `o:OLEObject` names the object's compound file in
//! `word/embeddings/oleObjectN.bin`, beside its picture. The parts go into
//! [`Document::passthrough`] with the manifest the DOCX writer reads, so a .docx save keeps the
//! object editable; [`load`] takes such an object back out (from any reader) for the RTF writer.

use std::sync::Arc;

use wordcraft_doc::Document;
use wordcraft_doc::graphic::{Embedded, EmbeddedRef};

use super::types::{Img, OleObject};

/// The `Document::passthrough` key of the manifest of kept parts (`P\tpart\tcontent type` lines)
/// the DOCX writer reads.
const EMBEDDED_PARTS: &str = "wordcraft:embedded.parts";
const OLE_OBJECT_CT: &str = "application/vnd.openxmlformats-officedocument.oleObject";
const REL_OLE_OBJECT: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/oleObject";
const REL_IMAGE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";
/// The signature a compound file starts with.
pub const COMPOUND_FILE: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
/// Most OLE objects one document keeps.
const MAX_OBJECTS: usize = 5_000;
/// Longest ProgID kept (COM's limit is 39 characters).
pub const MAX_PROG_ID: usize = 39;
/// Largest original size taken, in twips (ten times Word's largest page, 22 in).
pub const MAX_SIZE_TWIPS: u32 = 316_800;

/// `s` as a ProgID: the characters a ProgID may hold (letters, digits, `.`, `_`, `-`), at most
/// [`MAX_PROG_ID`]; `None` when nothing is left.
pub fn prog_id(s: &str) -> Option<String> {
    let p: String = s.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')).take(MAX_PROG_ID).collect();
    (!p.is_empty()).then_some(p)
}

fn image_content_type(ext: &str) -> &'static str {
    match ext.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        "emf" => "image/x-emf",
        "wmf" => "image/x-wmf",
        _ => "application/octet-stream",
    }
}

/// Keep `obj`, shown as picture `img` at `w` x `h` points, in `doc`: its compound file and
/// picture as parts, named in the manifest, and the `w:object` naming them. `None` when the
/// document already holds as many objects as it keeps.
pub fn store(doc: &mut Document, obj: &OleObject, img: &Img, (w, h): (f32, f32)) -> Option<Arc<Embedded>> {
    let n = (1..=MAX_OBJECTS).find(|n| !doc.passthrough.contains_key(&format!("word/embeddings/oleObject{n}.bin")))?;
    let ext = if img.ext.is_empty() || !img.ext.bytes().all(|b| b.is_ascii_alphanumeric()) { "bin" } else { img.ext.as_str() };
    let bin_part = format!("word/embeddings/oleObject{n}.bin");
    let image_part = format!("word/media/oleObject{n}.{ext}");
    let prog = prog_id(&obj.prog_id).unwrap_or_else(|| "Package".to_string());
    let twips = |pt: f32| (f64::from(pt) * 20.0).round().clamp(0.0, f64::from(MAX_SIZE_TWIPS)) as u32;
    let (dxa, dya) = obj.size.map_or((twips(w), twips(h)), |(a, b)| (a.min(MAX_SIZE_TWIPS), b.min(MAX_SIZE_TWIPS)));
    let shape = format!("_x0000_i{}", n.saturating_add(1024));
    let pt = |v: f32| {
        let v = if v.is_finite() { v } else { 0.0 };
        format!("{}", (f64::from(v) * 100.0).round() / 100.0)
    };
    let xml = format!(
        concat!(
            "<w:object xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" ",
            "xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" ",
            "xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" w:dxaOrig=\"{dxa}\" w:dyaOrig=\"{dya}\">",
            "<v:shape id=\"{shape}\" type=\"#_x0000_t75\" style=\"width:{w}pt;height:{h}pt\" o:ole=\"\">",
            "<v:imagedata r:id=\"rIdPic\" o:title=\"\"/></v:shape>",
            "<o:OLEObject Type=\"Embed\" ProgID=\"{prog}\" ShapeID=\"{shape}\" DrawAspect=\"Content\" ObjectID=\"_{id}\" r:id=\"rIdOle\"/>",
            "</w:object>"
        ),
        dxa = dxa,
        dya = dya,
        shape = shape,
        w = pt(w),
        h = pt(h),
        prog = prog,
        id = n.saturating_add(1_000_000_000),
    );
    let refs = vec![
        EmbeddedRef { id: "rIdPic".into(), kind: REL_IMAGE.into(), target: image_part.clone(), external: false },
        EmbeddedRef { id: "rIdOle".into(), kind: REL_OLE_OBJECT.into(), target: bin_part.clone(), external: false },
    ];
    let mut manifest = doc.passthrough.get(EMBEDDED_PARTS).map(|m| m.as_ref().clone()).unwrap_or_default();
    manifest.extend_from_slice(format!("P\t{bin_part}\t{OLE_OBJECT_CT}\nP\t{image_part}\t{}\n", image_content_type(ext)).as_bytes());
    doc.passthrough.insert(EMBEDDED_PARTS.into(), Arc::new(manifest));
    doc.passthrough.insert(bin_part, obj.bin.clone());
    doc.passthrough.insert(image_part, img.data.clone());
    Some(Arc::new(Embedded { xml, refs }))
}

/// The value of attribute `name` on the first element of `xml` that has it.
fn attr<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
    let pat = format!(" {name}=\"");
    let from = xml.find(&pat)? + pat.len();
    let len = xml.get(from..)?.find('"')?;
    xml.get(from..from + len)
}

/// The embedded OLE object `e` holds in `doc`: a `w:object` whose `o:OLEObject` is embedded
/// (`Type="Embed"`) and whose embedding part is a compound file. Linked objects, package
/// embeddings (`.xlsx`, `.docx` parts) and other graphics give `None`.
pub fn load(doc: &Document, e: &Embedded) -> Option<Arc<OleObject>> {
    if !e.xml.trim_start().starts_with("<w:object") {
        return None;
    }
    let ole_at = e.xml.find("<o:OLEObject")?;
    let ole = e.xml.get(ole_at..)?;
    let ole = ole.get(..ole.find('>')?)?;
    if attr(ole, "Type") != Some("Embed") {
        return None;
    }
    let rid = attr(ole, "r:id")?;
    let r = e.refs.iter().find(|r| r.id == rid && !r.external && r.kind.ends_with("/oleObject"))?;
    let bin = doc.passthrough.get(&r.target)?;
    if !bin.starts_with(&COMPOUND_FILE) {
        return None;
    }
    let prog_id = attr(ole, "ProgID").and_then(prog_id).unwrap_or_else(|| "Package".to_string());
    let twips = |name: &str| attr(&e.xml, name).and_then(|v| v.trim().parse::<u32>().ok()).filter(|v| *v > 0 && *v <= MAX_SIZE_TWIPS);
    let size = twips("w:dxaOrig").zip(twips("w:dyaOrig"));
    Some(Arc::new(OleObject { prog_id, bin: bin.clone(), size }))
}
