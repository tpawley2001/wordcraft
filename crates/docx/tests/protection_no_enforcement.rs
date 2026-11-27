//! `w:documentProtection` (ECMA-376 Part 1 §17.15.1.29) without `w:enforcement` is enforced, as
//! Word does (the standard reads a missing attribute as off); an explicit off value stays off.

use std::io::Write;

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const HASH: &str = r#"w:cryptProviderType="rsaAES" w:cryptAlgorithmClass="hash" w:cryptAlgorithmType="typeAny" w:cryptAlgorithmSid="14" w:cryptSpinCount="100000" w:hash="AAAAAAAAAAAAAAAAAAAAAAAAAAA=" w:salt="BBBBBBBBBBBBBBBBBBBBBB==""#;

/// A one-paragraph package whose settings hold `<w:documentProtection {attrs}/>`.
fn package(attrs: &str) -> Vec<u8> {
    let files = [
        (
            "[Content_Types].xml",
            r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/></Types>"#.to_string(),
        ),
        (
            "_rels/.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#.to_string(),
        ),
        (
            "word/document.xml",
            format!(r#"<w:document xmlns:w="{W}"><w:body><w:p><w:r><w:t>Protected.</w:t></w:r></w:p><w:sectPr><w:pgSz w:w="12240" w:h="15840"/></w:sectPr></w:body></w:document>"#),
        ),
        (
            "word/_rels/document.xml.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdS" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/></Relationships>"#.to_string(),
        ),
        ("word/settings.xml", format!(r#"<w:settings xmlns:w="{W}"><w:documentProtection {attrs}/><w:defaultTabStop w:val="720"/></w:settings>"#)),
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

#[test]
fn protection_without_enforcement_is_enforced_as_in_word() {
    // (attributes, protection after open, hash kept)
    let cases = [
        (format!(r#"w:edit="readOnly" {HASH}"#), Some("readOnly"), true),
        (r#"w:edit="forms""#.to_string(), Some("forms"), false),
        (r#"w:edit="readOnly" w:enforcement="0""#.to_string(), None, false),
        (r#"w:edit="readOnly" w:enforcement="false""#.to_string(), None, false),
        (r#"w:edit="readOnly" w:enforcement="1""#.to_string(), Some("readOnly"), false),
    ];
    for (attrs, want, hash) in cases {
        let doc = wordcraft_docx::read(&package(&attrs)).unwrap();
        let reopened = wordcraft_docx::read(&wordcraft_docx::write(&doc).unwrap()).unwrap();
        for (when, d) in [("open", &doc), ("save and reopen", &reopened)] {
            assert_eq!(d.settings.protection.as_deref(), want, "{when}: {attrs}");
            if hash {
                assert!(
                    d.settings.protect_hash.iter().any(|(k, v)| k == "w:hash" && v == "AAAAAAAAAAAAAAAAAAAAAAAAAAA="),
                    "{when}: password hash lost: {attrs} -> {:?}",
                    d.settings.protect_hash
                );
            }
        }
    }
}
