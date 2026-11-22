//! Settings children kept byte for byte that refer to relationships (`r:id`), e.g. a mail-merge
//! main document's `w:mailMerge` (ECMA-376 Part 1 §17.14.20) with its data source (§17.14.9),
//! header source (§17.14.16) and ODSO recipient data (§17.14.28): kept on save with their
//! relationships and parts. Fixtures are hand-written.

use std::io::{Read, Write};

const RELNS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";
const RECIPIENT_CT: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.mailMergeRecipientData+xml";

fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        zw.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(bytes).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

/// One settings relationship: (id, type suffix, target, external).
type Rel<'a> = (&'a str, &'a str, &'a str, bool);

fn rels_xml(rels: &[Rel]) -> String {
    let mut r =
        String::from(r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#);
    for (id, ty, target, ext) in rels {
        let mode = if *ext { r#" TargetMode="External""# } else { "" };
        r.push_str(&format!(r#"<Relationship Id="{id}" Type="{RELNS}{ty}" Target="{target}"{mode}/>"#));
    }
    r + "</Relationships>"
}

/// A package with one paragraph, `settings` as the children of `w:settings`, `rels` as the
/// settings part's relationships and `extra` parts.
fn docx(settings: &str, rels: &[Rel], extra: &[(&str, &[u8])]) -> Vec<u8> {
    let ct = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/><Override PartName="/word/recipientData.xml" ContentType="{RECIPIENT_CT}"/></Types>"#
    );
    let root = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let doc = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>Dear customer</w:t></w:r></w:p></w:body></w:document>"#;
    let doc_rels = rels_xml(&[("rIdS", "settings", "settings.xml", false)]);
    let set = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">{settings}</w:settings>"#
    );
    let set_rels = rels_xml(rels);
    let mut entries: Vec<(&str, &[u8])> = vec![
        ("[Content_Types].xml", ct.as_bytes()),
        ("_rels/.rels", root.as_bytes()),
        ("word/document.xml", doc.as_bytes()),
        ("word/_rels/document.xml.rels", doc_rels.as_bytes()),
        ("word/settings.xml", set.as_bytes()),
        ("word/_rels/settings.xml.rels", set_rels.as_bytes()),
    ];
    entries.extend_from_slice(extra);
    zip(&entries)
}

fn names(pkg: &[u8]) -> Vec<String> {
    let z = zip::ZipArchive::new(std::io::Cursor::new(pkg)).unwrap();
    z.file_names().map(str::to_string).collect()
}

fn part(pkg: &[u8], name: &str) -> Option<Vec<u8>> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(pkg)).unwrap();
    let mut f = z.by_name(name).ok()?;
    let mut b = Vec::new();
    f.read_to_end(&mut b).unwrap();
    Some(b)
}

fn text(pkg: &[u8], name: &str) -> String {
    part(pkg, name).map(|b| String::from_utf8(b).unwrap()).unwrap_or_default()
}

fn save(pkg: &[u8]) -> Vec<u8> {
    wordcraft_docx::write(&wordcraft_docx::read(pkg).unwrap()).unwrap()
}

/// The settings part's name in a saved package (from document.xml.rels), e.g. `word/settings.xml`.
fn settings_name(pkg: &[u8]) -> String {
    let rels = text(pkg, "word/_rels/document.xml.rels");
    let at = rels.find(&format!("{RELNS}settings\"")).expect("settings relationship");
    let el_start = rels[..at].rfind('<').unwrap();
    let el = &rels[el_start..el_start + rels[el_start..].find('>').unwrap()];
    let target = el.split(" Target=\"").nth(1).unwrap().split('"').next().unwrap();
    format!("word/{}", target.trim_start_matches('/').trim_start_matches("word/"))
}

fn settings(pkg: &[u8]) -> String {
    text(pkg, &settings_name(pkg))
}

fn settings_rels(pkg: &[u8]) -> String {
    let name = settings_name(pkg);
    let (dir, file) = name.rsplit_once('/').unwrap();
    text(pkg, &format!("{dir}/_rels/{file}.rels"))
}

/// The `r:id` on the first `<{el}` in `xml`.
fn rid(xml: &str, el: &str) -> Option<String> {
    let s = xml.split(&format!("<{el} ")).nth(1)?;
    let s = &s[..s.find('>')?];
    Some(s.split("r:id=\"").nth(1)?.split('"').next()?.to_string())
}

/// (Type, Target, TargetMode) of relationship `id`.
fn rel(rels: &str, id: &str) -> Option<(String, String, String)> {
    let at = rels.find(&format!("Id=\"{id}\""))?;
    let el_start = rels[..at].rfind('<')?;
    let el = &rels[el_start..el_start + rels[el_start..].find('>')?];
    let attr = |n: &str| el.split(&format!(" {n}=\"")).nth(1).and_then(|v| v.split('"').next()).unwrap_or("").to_string();
    Some((attr("Type"), attr("Target"), attr("TargetMode")))
}

const LIST: &str = "file:///C:/Data/list.xlsx";
const HEADER: &str = "file:///C:/Data/header.docx";

fn merge(inner: &str) -> String {
    format!(r#"<w:mailMerge><w:mainDocumentType w:val="formLetters"/><w:linkToQuery/><w:dataType w:val="native"/>{inner}</w:mailMerge>"#)
}

#[test]
fn data_source_is_kept_with_its_relationship() {
    let s = merge(r#"<w:dataSource r:id="rId1"/>"#);
    let out = save(&docx(&s, &[("rId1", "mailMergeSource", LIST, true)], &[]));
    let xml = settings(&out);
    assert!(xml.contains("<w:mailMerge>"), "{xml}");
    assert!(xml.contains(r#"<w:mainDocumentType w:val="formLetters"/>"#), "{xml}");
    assert!(xml.contains(r#"<w:dataType w:val="native"/>"#), "{xml}");
    let id = rid(&xml, "w:dataSource").expect("w:dataSource r:id");
    assert_eq!(rel(&settings_rels(&out), &id), Some((format!("{RELNS}mailMergeSource"), LIST.into(), "External".into())));
}

#[test]
fn header_source_gets_its_own_relationship() {
    let s = merge(r#"<w:dataSource r:id="rId1"/><w:headerSource r:id="rId2"/>"#);
    let out = save(&docx(&s, &[("rId1", "mailMergeSource", LIST, true), ("rId2", "mailMergeHeaderSource", HEADER, true)], &[]));
    let xml = settings(&out);
    let (d, h) = (rid(&xml, "w:dataSource").unwrap(), rid(&xml, "w:headerSource").unwrap());
    assert_ne!(d, h);
    let rels = settings_rels(&out);
    assert_eq!(rel(&rels, &d).map(|r| (r.0, r.1)), Some((format!("{RELNS}mailMergeSource"), LIST.into())));
    assert_eq!(rel(&rels, &h).map(|r| (r.0, r.1)), Some((format!("{RELNS}mailMergeHeaderSource"), HEADER.into())));
}

#[test]
fn recipient_data_part_is_carried() {
    let data: &[u8] = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:recipients xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:recipientData><w:active w:val="0"/><w:column w:val="0"/><w:uniqueTag>QUJD</w:uniqueTag></w:recipientData></w:recipients>"#;
    let s = merge(r#"<w:dataSource r:id="rId1"/><w:odso><w:src r:id="rId1"/><w:recipientData r:id="rId3"/></w:odso>"#);
    let out = save(&docx(
        &s,
        &[("rId1", "mailMergeSource", LIST, true), ("rId3", "recipientData", "recipientData.xml", false)],
        &[("word/recipientData.xml", data)],
    ));
    let xml = settings(&out);
    let id = rid(&xml, "w:recipientData").expect("w:recipientData r:id");
    let (ty, target, mode) = rel(&settings_rels(&out), &id).expect("recipientData relationship");
    assert_eq!(ty, format!("{RELNS}recipientData"));
    assert_ne!(mode, "External");
    let name = format!("word/{}", target.trim_start_matches('/').trim_start_matches("word/"));
    assert_eq!(part(&out, &name).as_deref(), Some(data), "parts: {:?}", names(&out));
    let ct = text(&out, "[Content_Types].xml");
    assert!(ct.contains(&format!(r#"PartName="/{name}""#)) || ct.contains(r#"Extension="xml""#), "{ct}");
    let src = rid(&xml, "w:src").expect("w:odso/w:src r:id");
    assert_eq!(rel(&settings_rels(&out), &src).map(|r| r.1), Some(LIST.into()));
}

#[test]
fn unresolved_relationship_still_drops_the_child() {
    let s = merge(r#"<w:dataSource r:id="rIdNone"/>"#);
    let out = save(&docx(&s, &[], &[]));
    assert!(!settings(&out).contains("w:mailMerge"));
    wordcraft_docx::read(&out).unwrap();
    assert!(text(&out, "word/document.xml").contains("Dear customer"));
}

#[test]
fn second_save_is_stable() {
    let s = merge(r#"<w:dataSource r:id="rId1"/><w:headerSource r:id="rId2"/>"#);
    let once = save(&docx(&s, &[("rId1", "mailMergeSource", LIST, true), ("rId2", "mailMergeHeaderSource", HEADER, true)], &[]));
    let twice = save(&once);
    let (x1, x2) = (settings(&once), settings(&twice));
    let mm = |x: &str| x.split("<w:mailMerge>").nth(1).map(|s| s.split("</w:mailMerge>").next().unwrap().replace(char::is_numeric, "#"));
    assert_eq!(mm(&x1), mm(&x2));
    let r2 = settings_rels(&twice);
    assert_eq!(rel(&r2, &rid(&x2, "w:dataSource").unwrap()).map(|r| r.1), Some(LIST.into()));
    assert_eq!(rel(&r2, &rid(&x2, "w:headerSource").unwrap()).map(|r| r.1), Some(HEADER.into()));
}
