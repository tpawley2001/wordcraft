//! Styles of one kind flagged `w:default` (ECMA-376 §17.7.4.17): a localized default beside the
//! English one keeps both flags through a save, so Word, which takes the last, keeps the same
//! default. Hand-written fixtures (from the spec), no files produced by Word.

use std::collections::BTreeMap;
use std::io::{Read, Write};

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn zip(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        zw.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(bytes).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

fn unzip(bytes: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = BTreeMap::new();
    for i in 0..z.len() {
        let mut f = z.by_index(i).unwrap();
        let mut b = Vec::new();
        f.read_to_end(&mut b).unwrap();
        out.insert(f.name().to_string(), b);
    }
    out
}

fn text(files: &BTreeMap<String, Vec<u8>>, name: &str) -> String {
    String::from_utf8(files.get(name).unwrap_or_else(|| panic!("no {name} in {:?}", files.keys())).clone()).unwrap()
}

fn rels(list: &[(&str, &str, &str)]) -> Vec<u8> {
    let mut s =
        String::from(r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#);
    for (id, ty, target) in list {
        s.push_str(&format!(r#"<Relationship Id="{id}" Type="{ty}" Target="{target}"/>"#));
    }
    s.push_str("</Relationships>");
    s.into_bytes()
}

/// A package: `body`, document relationships, root relationships after the main document's,
/// and extra parts.
fn package(body: &str, doc_rels: &[(&str, &str, &str)], root_rels: &[(&str, &str, &str)], extra: &[(&str, &str)]) -> Vec<u8> {
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{W}" xmlns:r="{R_NS}"><w:body>{body}</w:body></w:document>"#
    );
    let mut root = vec![("rIdMain", "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument", "word/document.xml")];
    root.extend_from_slice(root_rels);
    let mut entries: Vec<(&str, Vec<u8>)> =
        vec![("_rels/.rels", rels(&root)), ("word/document.xml", doc.into_bytes()), ("word/_rels/document.xml.rels", rels(doc_rels))];
    for (p, c) in extra {
        entries.push((p, c.as_bytes().to_vec()));
    }
    zip(&entries)
}

fn save(doc: &wordcraft_doc::Document) -> BTreeMap<String, Vec<u8>> {
    unzip(&wordcraft_docx::write(doc).expect("write"))
}

/// A file that flags both a localized and an English style of one kind as the default keeps the
/// flag on both, so Word picks the same one (the last) after a save.
#[test]
fn an_english_default_style_keeps_its_flag_beside_a_localized_one() {
    let styles = r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style><w:style w:type="character" w:default="1" w:styleId="Domylnaczcionkaakapitu"><w:name w:val="Default Paragraph Font"/></w:style><w:style w:type="character" w:default="1" w:styleId="DefaultParagraphFont"><w:name w:val="Default Paragraph Font"/></w:style><w:style w:type="table" w:styleId="TableNormal"><w:name w:val="Normal Table"/></w:style></w:styles>"#;
    let bytes =
        package("<w:p><w:r><w:t>x</w:t></w:r></w:p>", &[("rId1", &format!("{REL}/styles"), "styles.xml")], &[], &[("word/styles.xml", styles)]);
    let s = text(&save(&wordcraft_docx::read(&bytes).unwrap()), "word/styles.xml");
    let flagged = |id: &str| s.contains(&format!(r#"w:styleId="{id}" w:default="1""#));
    assert!(flagged("Domylnaczcionkaakapitu") && flagged("DefaultParagraphFont") && flagged("Normal"), "{s}");
    // The table style the file didn't flag stays the derived default, as before.
    assert!(flagged("TableNormal"), "{s}");
    assert_eq!(s.matches(r#"w:default="1""#).count(), 4, "{s}");
}

/// The paragraph styles a `styles.xml` flags `w:default`, in file order: Word takes the last.
fn flagged_paragraph_styles(s: &str) -> Vec<&str> {
    s.split("<w:style ")
        .skip(1)
        .filter(|st| {
            let open = &st[..st.find('>').unwrap_or(st.len())];
            open.contains(r#"w:type="paragraph""#) && open.contains(r#"w:default="1""#)
        })
        .filter_map(|st| st.split(r#"w:styleId=""#).nth(1)?.split('"').next())
        .collect()
}

/// A localized Normal and an English `Normal` both flagged as the default paragraph style: after
/// a save `Normal`, the later one, is still the last flagged, so Word keeps it as the default.
#[test]
fn a_localized_and_an_english_normal_keep_the_same_default_through_a_save() {
    let styles = r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:style w:type="paragraph" w:default="1" w:styleId="Normalny"><w:name w:val="Normal"/><w:rPr><w:sz w:val="48"/></w:rPr></w:style><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:rPr><w:sz w:val="24"/></w:rPr></w:style></w:styles>"#;
    let bytes =
        package("<w:p><w:r><w:t>x</w:t></w:r></w:p>", &[("rId1", &format!("{REL}/styles"), "styles.xml")], &[], &[("word/styles.xml", styles)]);
    let s = text(&save(&wordcraft_docx::read(&bytes).unwrap()), "word/styles.xml");
    assert_eq!(flagged_paragraph_styles(&s), ["Normalny", "Normal"], "{s}");
}

/// A file whose only default paragraph style is the English `Normal` keeps it flagged, alone.
#[test]
fn an_english_normal_alone_stays_the_only_default_through_a_save() {
    let styles = r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style><w:style w:type="paragraph" w:styleId="Normalny"><w:name w:val="Normalny"/><w:basedOn w:val="Normal"/></w:style></w:styles>"#;
    let bytes =
        package("<w:p><w:r><w:t>x</w:t></w:r></w:p>", &[("rId1", &format!("{REL}/styles"), "styles.xml")], &[], &[("word/styles.xml", styles)]);
    let s = text(&save(&wordcraft_docx::read(&bytes).unwrap()), "word/styles.xml");
    assert_eq!(flagged_paragraph_styles(&s), ["Normal"], "{s}");
}
