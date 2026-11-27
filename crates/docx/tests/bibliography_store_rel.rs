//! A document's bibliography sources (a `b:Sources` custom XML data store, ECMA-376 Part 1 §22.6
//! and §15.2.4) are saved with the store related from the main document part
//! (`word/_rels/document.xml.rels`), where Word looks for it and writes it, not from the package
//! root (#6838). Files whose store was related from the package root are moved over on save.

use std::io::{Read, Write};

const W_NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
const CUSTOM_XML: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/customXml";
const SOURCES: &str = r#"<b:Sources SelectedStyle="\APASixthEditionOfficeOnline.xsl" StyleName="APA" xmlns:b="http://schemas.openxmlformats.org/officeDocument/2006/bibliography" xmlns="http://schemas.openxmlformats.org/officeDocument/2006/bibliography"><b:Source><b:Tag>Smi20</b:Tag><b:SourceType>Book</b:SourceType><b:Title>A Test Book</b:Title><b:Year>2020</b:Year></b:Source></b:Sources>"#;

/// A one-paragraph package with the bibliography store at `customXml/item1.xml`, related from the
/// main part (`from_main`) or from the package root.
fn package(from_main: bool) -> Vec<u8> {
    let store_rel_main =
        if from_main { format!(r#"<Relationship Id="rIdBib" Type="{CUSTOM_XML}" Target="../customXml/item1.xml"/>"#) } else { String::new() };
    let store_rel_root =
        if from_main { String::new() } else { format!(r#"<Relationship Id="rIdBib" Type="{CUSTOM_XML}" Target="customXml/item1.xml"/>"#) };
    let files = [
        (
            "[Content_Types].xml",
            r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#.to_string(),
        ),
        (
            "_rels/.rels",
            format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>{store_rel_root}</Relationships>"#),
        ),
        (
            "word/document.xml",
            format!(r#"<w:document {W_NS}><w:body><w:p><w:r><w:t>Cited text.</w:t></w:r></w:p><w:sectPr><w:pgSz w:w="12240" w:h="15840"/></w:sectPr></w:body></w:document>"#),
        ),
        ("word/_rels/document.xml.rels", format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{store_rel_main}</Relationships>"#)),
        ("customXml/item1.xml", SOURCES.to_string()),
    ];
    let mut bytes = Vec::new();
    {
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(&mut bytes));
        for (name, data) in files {
            z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(data.as_bytes()).unwrap();
        }
        z.finish().unwrap();
    }
    bytes
}

/// A part of a saved package, as text, if it exists.
fn part(docx: &[u8], name: &str) -> Option<String> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(docx)).unwrap();
    let mut s = String::new();
    z.by_name(name).ok()?.read_to_string(&mut s).unwrap();
    Some(s)
}

/// Targets of the customXml relationships (not customXmlProps) in a relationships part.
fn custom_xml_targets(rels: &str) -> Vec<String> {
    rels.split("<Relationship ")
        .skip(1)
        .filter(|r| r.contains(&format!(r#"Type="{CUSTOM_XML}""#)))
        .filter_map(|r| {
            let at = r.find("Target=\"")? + 8;
            Some(r[at..at + r[at..].find('"')?].to_string())
        })
        .collect()
}

/// A target relative to `word/` as a package part name.
fn from_word(target: &str) -> String {
    match target.strip_prefix('/') {
        Some(abs) => abs.to_string(),
        None => match target.strip_prefix("../") {
            Some(up) => up.to_string(),
            None => format!("word/{target}"),
        },
    }
}

fn check_saved(docx: &[u8], what: &str) {
    let root = part(docx, "_rels/.rels").unwrap();
    assert!(custom_xml_targets(&root).is_empty(), "{what}: the package root still relates a custom XML store: {root}");
    let rels = part(docx, "word/_rels/document.xml.rels").unwrap();
    let stores: Vec<String> = custom_xml_targets(&rels)
        .iter()
        .map(|t| from_word(t))
        .filter(|p| part(docx, p).is_some_and(|x| x.contains("<b:Tag>Smi20</b:Tag>")))
        .collect();
    assert_eq!(stores.len(), 1, "{what}: want exactly one bibliography store related from the main part: {rels}");
}

#[test]
fn bibliography_store_is_related_from_the_main_part() {
    for from_main in [true, false] {
        let what = if from_main { "store related from the main part" } else { "store related from the package root" };
        let once = wordcraft_docx::write(&wordcraft_docx::read(&package(from_main)).unwrap()).unwrap();
        check_saved(&once, &format!("{what}, first save"));
        let twice = wordcraft_docx::write(&wordcraft_docx::read(&once).unwrap()).unwrap();
        check_saved(&twice, &format!("{what}, second save"));
    }
}
