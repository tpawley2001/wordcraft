//! A table of authorities or an index read from a .docx, its result running over paragraphs from
//! the field's `separate` to its `end` (as Word writes them): an update replaces that result
//! instead of adding a second copy below it (storytold/wordcraft#8005).

use crate::Session;
use serde_json::json;

fn r(x: &str) -> String {
    format!("<w:r>{x}</w:r>")
}
fn t(s: &str) -> String {
    r(&format!(r#"<w:t xml:space="preserve">{s}</w:t>"#))
}
fn fc(kind: &str) -> String {
    r(&format!(r#"<w:fldChar w:fldCharType="{kind}"/>"#))
}
fn field(code: &str) -> String {
    format!("{}{}{}", fc("begin"), r(&format!(r#"<w:instrText xml:space="preserve">{code}</w:instrText>"#)), fc("end"))
}

/// `lead` (a paragraph's runs), then a field `code` whose result is `lines`, one per paragraph.
fn open(lead: &str, code: &str, lines: &[&str]) -> Session {
    let mut body = format!(
        "<w:p>{lead}</w:p><w:p>{}{}{}",
        fc("begin"),
        r(&format!(r#"<w:instrText xml:space="preserve">{code}</w:instrText>"#)),
        fc("separate")
    );
    for (k, l) in lines.iter().enumerate() {
        if k > 0 {
            body += "<w:p>";
        }
        body += &t(l);
        if k + 1 == lines.len() {
            body += &fc("end");
        }
        body += "</w:p>";
    }
    body += &format!("<w:p>{}</w:p>", t("After"));
    let doc = format!(
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}<w:sectPr/></w:body></w:document>"#
    );
    let root = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, text) in [("_rels/.rels", root), ("word/document.xml", doc.as_str())] {
        zw.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut zw, text.as_bytes()).unwrap();
    }
    Session::new(wordcraft_docx::read(&zw.finish().unwrap().into_inner()).unwrap())
}

/// How many body paragraphs contain `needle`.
fn paras_with(s: &Session, needle: &str) -> usize {
    s.doc.body.iter().filter_map(|b| b.as_para()).filter(|p| p.plain_text().contains(needle)).count()
}

#[test]
fn updating_an_imported_index_replaces_its_old_entries() {
    let lead = format!("Fruit{}{}", field(r#" XE "Apple" "#), field(r#" XE "Banana" "#));
    for cmd in ["references.updateIndex", "references.updateFields"] {
        let mut s = open(&lead, r#" INDEX \c "1" "#, &["Apple, 1", "Banana, 1", "Cherry, 9"]);
        if cmd == "references.updateFields" {
            s.run("select.all", &json!({})).unwrap();
        }
        s.run(cmd, &json!({})).unwrap();
        assert_eq!(paras_with(&s, "Apple"), 1, "{cmd}: one Apple entry: {:?}", s.doc.plain_text(wordcraft_doc::StoryRef::Body));
        assert_eq!(paras_with(&s, "Banana"), 1, "{cmd}: one Banana entry");
        assert_eq!(paras_with(&s, "Cherry"), 0, "{cmd}: the stale entry is gone");
        assert_eq!(paras_with(&s, "After"), 1, "{cmd}: the text after the index stays");
    }
}

#[test]
fn updating_an_imported_table_of_authorities_replaces_its_old_entries() {
    let lead = format!("Brief{}", field(r#" TA \l "Smith v. Jones" \s "Smith" \c 1 "#));
    for cmd in ["references.updateAuthorities", "references.updateFields"] {
        let mut s = open(&lead, r#" TOA \h \c "1" \p "#, &["Cases", "Smith v. Jones, 1", "Old v. Gone, 3"]);
        if cmd == "references.updateFields" {
            s.run("select.all", &json!({})).unwrap();
        }
        s.run(cmd, &json!({})).unwrap();
        assert_eq!(paras_with(&s, "Smith v. Jones"), 1, "{cmd}: one Smith entry: {:?}", s.doc.plain_text(wordcraft_doc::StoryRef::Body));
        assert_eq!(paras_with(&s, "Old v. Gone"), 0, "{cmd}: the stale entry is gone");
        assert_eq!(paras_with(&s, "After"), 1, "{cmd}: the text after the table stays");
    }
}
