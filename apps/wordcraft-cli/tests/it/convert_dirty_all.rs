//! Word (Microsoft 365, measured 2026-12-02) updates every field of a document that holds one
//! field marked as out of date (`w:dirty`), not just that one; without any such field it keeps
//! stored results, except that an IF over a nested PAGE or NUMPAGES shows the live page values.
use std::process::Command;

fn docx_package(document: &str) -> Vec<u8> {
    use std::io::Write;
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let types = r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in [("[Content_Types].xml", types), ("_rels/.rels", rels), ("word/document.xml", document)] {
        zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// A simple complex field: `begin_attrs` go on the begin `fldChar` (`w:dirty`, `w:fldLock`).
fn field(begin_attrs: &str, instr: &str, result: &str) -> String {
    format!(
        r#"<w:r><w:fldChar w:fldCharType="begin"{begin_attrs}/></w:r><w:r><w:instrText xml:space="preserve">{instr}</w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>{result}</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r>"#
    )
}

/// ` IF ` + the nested field `inner` (stored `stored`) + `rest`, showing `result`.
fn nested_if(inner: &str, stored: &str, rest: &str, result: &str) -> String {
    format!(
        r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> IF </w:instrText></w:r>{}<w:r><w:instrText xml:space="preserve">{rest}</w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>{result}</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
        field("", inner, stored)
    )
}

fn para(label: &str, body: &str) -> String {
    format!(r#"<w:p><w:r><w:t xml:space="preserve">{label} = </w:t></w:r>{body}</w:p>"#)
}

/// Paragraphs A-E (no field marked dirty), with their stored results.
fn clean_paras() -> Vec<String> {
    vec![
        para("A", &field("", " =1+1 ", "3")),
        para("B", &field("", " COMPARE 1 = 1 ", "0")),
        para("C", &nested_if(" = 1 + 1 ", "3", r#" = 2 "F_TRUE" "F_FALSE" "#, "F_FALSE")),
        para("D", &nested_if(" PAGE ", "7", r#" = 1 "PAGE_ONE" "PAGE_OTHER" "#, "PAGE_OTHER")),
        para("E", &nested_if(" NUMPAGES ", "9", r#" = 1 "ONE" "MORE" "#, "MORE")),
    ]
}

fn document(paras: &[String]) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{}</w:body></w:document>"#,
        paras.concat()
    )
}

/// Converts `paras` as a .docx to text (`extra` options after the paths) and returns its
/// non-empty lines.
fn convert(name: &str, paras: &[String], extra: &[&str]) -> Vec<String> {
    let dir = std::env::temp_dir().join(format!("wc-dirty-all-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let input = dir.join("in.docx");
    std::fs::write(&input, docx_package(&document(paras))).unwrap();
    let output = dir.join("out.txt");
    let run = Command::new(env!("CARGO_BIN_EXE_wordcraft-cli")).arg("convert").arg(&input).arg(&output).args(extra).output().unwrap();
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    let text = std::fs::read_to_string(&output).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    text.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect()
}

#[test]
fn one_dirty_field_updates_every_field_on_conversion() {
    let mut paras = vec![para("Z", &field(r#" w:dirty="true""#, " =2+2 ", "5"))];
    paras.extend(clean_paras());
    paras.push(para("L", &field(r#" w:fldLock="true""#, " =3+3 ", "7")));
    let lines = convert("d1", &paras, &[]);
    assert_eq!(lines, ["Z = 4", "A = 2", "B = 1", "C = F_TRUE", "D = PAGE_ONE", "E = ONE", "L = 7"]);
}

#[test]
fn without_a_dirty_field_stored_results_stay_but_if_over_page_is_live() {
    let lines = convert("d2", &clean_paras(), &[]);
    assert_eq!(lines, ["A = 3", "B = 0", "C = F_FALSE", "D = PAGE_ONE", "E = ONE"]);
}

#[test]
fn update_fields_computes_an_if_over_a_nested_formula_from_docx() {
    let lines = convert("d2u", &clean_paras(), &["--update-fields"]);
    assert_eq!(lines, ["A = 2", "B = 1", "C = F_TRUE", "D = PAGE_ONE", "E = ONE"]);
}
