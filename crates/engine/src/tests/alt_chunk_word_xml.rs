//! An alternative format chunk (`w:altChunk`) whose part is a Word XML document (Word 2003 XML or
//! Flat OPC) opens in place between the host paragraphs, whatever its content type (#7247).

use super::*;

const W2006: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

#[cfg(not(target_arch = "wasm32"))]
fn host(chunk: &[u8], ext: &str, content_type: &str) -> String {
    let body = r#"<w:p><w:r><w:t>Before</w:t></w:r></w:p><w:altChunk r:id="rIdC"/><w:p><w:r><w:t>After</w:t></w:r></w:p>"#;
    let docx = docx_with_chunk(body, ext, content_type, chunk);
    crate::io::open_bytes("host.docx", &docx).unwrap().plain_text(StoryRef::Body)
}

fn wordml2003() -> String {
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><?mso-application progid="Word.Document"?><w:wordDocument xmlns:w="http://schemas.microsoft.com/office/word/2003/wordml"><w:body><w:p><w:r><w:t>Embedded XML control</w:t></w:r></w:p></w:body></w:wordDocument>"#.to_string()
}

fn flat_opc() -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><?mso-application progid="Word.Document"?><pkg:package xmlns:pkg="http://schemas.microsoft.com/office/2006/xmlPackage"><pkg:part pkg:name="/_rels/.rels" pkg:contentType="application/vnd.openxmlformats-package.relationships+xml"><pkg:xmlData><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships></pkg:xmlData></pkg:part><pkg:part pkg:name="/word/document.xml" pkg:contentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"><pkg:xmlData><w:document xmlns:w="{W2006}"><w:body><w:p><w:r><w:t>Embedded XML control</w:t></w:r></w:p></w:body></w:document></pkg:xmlData></pkg:part></pkg:package>"#
    )
}

/// The fixtures are Word XML documents the opener reads on their own.
#[test]
fn the_fixtures_open_as_word_xml_files() {
    for (name, xml) in [("w2003.xml", wordml2003()), ("flat.xml", flat_opc())] {
        let d = crate::io::open_bytes(name, xml.as_bytes()).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(d.plain_text(StoryRef::Body), "Embedded XML control", "{name}");
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_word_2003_xml_chunk_opens_between_the_host_paragraphs() {
    assert_eq!(host(wordml2003().as_bytes(), "xml", "application/xml"), "Before\nEmbedded XML control\nAfter");
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_flat_opc_chunk_opens_between_the_host_paragraphs() {
    assert_eq!(host(flat_opc().as_bytes(), "xml", "application/xml"), "Before\nEmbedded XML control\nAfter");
}

/// Told by what it holds: a `text/xml` content type or an unusual extension doesn't matter.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_word_xml_chunk_is_known_by_its_root_not_its_name() {
    assert_eq!(host(flat_opc().as_bytes(), "dat", "text/xml"), "Before\nEmbedded XML control\nAfter");
    assert_eq!(host(wordml2003().as_bytes(), "bin", "application/octet-stream"), "Before\nEmbedded XML control\nAfter");
}

/// Other XML is still left out; the host keeps its own paragraphs.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn other_xml_chunks_are_still_left_out() {
    let other = br#"<?xml version="1.0"?><catalog><item>Not a document</item></catalog>"#;
    assert_eq!(host(other, "xml", "application/xml"), "Before\nAfter");
}

/// Saving keeps the chunk's text as ordinary body text (the chunk is part of the document once open).
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn the_chunk_text_survives_a_save() {
    let body = r#"<w:p><w:r><w:t>Before</w:t></w:r></w:p><w:altChunk r:id="rIdC"/><w:p><w:r><w:t>After</w:t></w:r></w:p>"#;
    let docx = docx_with_chunk(body, "xml", "application/xml", flat_opc().as_bytes());
    let doc = crate::io::open_bytes("host.docx", &docx).unwrap();
    let saved = wordcraft_docx::write(&doc).unwrap();
    let back = crate::io::open_bytes("saved.docx", &saved).unwrap();
    assert_eq!(back.plain_text(StoryRef::Body), "Before\nEmbedded XML control\nAfter");
}
