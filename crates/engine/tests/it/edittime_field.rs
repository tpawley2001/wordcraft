//! EDITTIME shows the document's total editing time in whole minutes (ECMA-376 Part 1 §17.16.5.16):
//! the extended property `TotalTime` (`docProps/app.xml`, Part 1 §22.2.2.27) or RTF's `\edmins`.
//! Opening and saving keep that time; a negative value is not a valid one (Office allows none).
//! Update Field shows it with the usual number switches; with no time stored it shows 0.

use std::io::Write;

use serde_json::json;
use wordcraft_doc::para::InlineObject;
use wordcraft_engine::{Session, io};

fn zip(entries: &[(&str, &str)]) -> Vec<u8> {
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, body) in entries {
        zw.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(body.as_bytes()).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

/// A field run with its code and cached result.
fn field(instr: &str, cached: &str) -> String {
    format!(
        concat!(
            r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
            r#"<w:r><w:instrText xml:space="preserve"> {} </w:instrText></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
            r#"<w:r><w:t xml:space="preserve">{}</w:t></w:r>"#,
            r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
        ),
        instr.replace('"', "&quot;"),
        cached
    )
}

/// A .docx whose body is `body` and whose `docProps/app.xml` has `<TotalTime>` = `total` (no
/// TotalTime element when `None`).
fn docx(body: &str, total: Option<&str>) -> Vec<u8> {
    let rels = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties" Target="docProps/app.xml"/></Relationships>"#;
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><w:body>{body}</w:body></w:document>"#
    );
    let time = total.map(|t| format!("<TotalTime>{t}</TotalTime>")).unwrap_or_default();
    let app = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties" xmlns:vt="http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes"><Template>Normal.dotm</Template>{time}<Pages>1</Pages><Words>1</Words><Application>Microsoft Office Word</Application><Company>Firma</Company></Properties>"#
    );
    zip(&[("_rels/.rels", rels), ("word/document.xml", &doc), ("docProps/app.xml", &app)])
}

/// The displayed results of the body's fields, in order.
fn results(s: &Session) -> Vec<String> {
    s.doc
        .body
        .iter()
        .filter_map(|b| b.as_para())
        .flat_map(|p| p.objects.iter())
        .filter_map(|o| match o {
            InlineObject::Field { result, .. } => Some(result.clone()),
            _ => None,
        })
        .collect()
}

fn update(s: &mut Session) -> Vec<String> {
    s.run("references.updateFields", &json!({})).unwrap();
    results(s)
}

/// The text of one part of a saved .docx.
fn part(docx: &[u8], name: &str) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(docx)).unwrap();
    let mut f = z.by_name(name).unwrap();
    let mut out = String::new();
    std::io::Read::read_to_string(&mut f, &mut out).unwrap();
    out
}

#[test]
fn edittime_shows_the_stored_minutes_with_its_number_switches() {
    let body = format!(
        "<w:p>{}{}{}{}</w:p>",
        field("EDITTIME", "0"),
        field(r"EDITTIME \* roman", "0"),
        field(r"EDITTIME \* CardText", "0"),
        field(r#"EDITTIME \# "0.00""#, "0"),
    );
    let mut s = Session::new(io::open_bytes("t.docx", &docx(&body, Some("42"))).expect("opens"));
    assert_eq!(results(&s), ["0", "0", "0", "0"], "opening keeps the stored results (EDITTIME is not refreshed on open)");
    assert_eq!(update(&mut s), ["42", "xlii", "forty-two", "42.00"]);
}

#[test]
fn edittime_is_zero_with_no_time_and_with_an_invalid_one() {
    for total in [None, Some("-5"), Some(""), Some("abc")] {
        let body = format!("<w:p>{}</w:p>", field("EDITTIME", "stale"));
        let mut s = Session::new(io::open_bytes("t.docx", &docx(&body, total)).expect("opens"));
        assert_eq!(update(&mut s), ["0"], "{total:?}");
    }
}

#[test]
fn a_docx_save_keeps_the_total_editing_time() {
    let doc = io::open_bytes("t.docx", &docx("<w:p><w:r><w:t>x</w:t></w:r></w:p>", Some("42"))).expect("opens");
    let app = part(&io::save_bytes("out.docx", &doc).expect("saves"), "docProps/app.xml");
    assert!(app.contains("<TotalTime>42</TotalTime>"), "{app}");
    // Schema order (CT_Properties): Template, Manager, Company, Pages ... TotalTime ... Application.
    let (t, c) = (app.find("<TotalTime>").unwrap(), app.find("<Company>").unwrap());
    assert!(c < t, "TotalTime comes after Company: {app}");
    if let Some(a) = app.find("<Application>") {
        assert!(t < a, "TotalTime comes before Application: {app}");
    }
    // Saved again from the saved file: still there, once.
    let again = io::open_bytes("out.docx", &io::save_bytes("out.docx", &doc).unwrap()).unwrap();
    let app2 = part(&io::save_bytes("out2.docx", &again).unwrap(), "docProps/app.xml");
    assert_eq!(app2.matches("<TotalTime>42</TotalTime>").count(), 1, "{app2}");
}

#[test]
fn a_negative_total_time_is_not_kept() {
    let doc = io::open_bytes("t.docx", &docx("<w:p><w:r><w:t>x</w:t></w:r></w:p>", Some("-5"))).expect("opens");
    let app = part(&io::save_bytes("out.docx", &doc).expect("saves"), "docProps/app.xml");
    assert!(!app.contains("TotalTime"), "{app}");
}

#[test]
fn rtf_edmins_is_read_and_written() {
    for info in [r"{\info{\title T}{\edmins17}}", r"{\info{\title T}\edmins17}"] {
        let rtf = format!(r"{{\rtf1\ansi\deff0{{\fonttbl{{\f0 Times New Roman;}}}}{info}{{\field{{\*\fldinst EDITTIME}}{{\fldrslt 0}}}}\par}}");
        let mut s = Session::new(io::open_bytes("t.rtf", rtf.as_bytes()).expect("opens"));
        assert_eq!(update(&mut s), ["17"], "{info}");
    }
    // A .docx's time goes out as `{\edmins42}` in the RTF info group.
    let doc = io::open_bytes("t.docx", &docx("<w:p><w:r><w:t>x</w:t></w:r></w:p>", Some("42"))).expect("opens");
    let out = String::from_utf8(io::save_bytes("out.rtf", &doc).expect("saves")).unwrap();
    let info = out.find(r"{\info").unwrap_or_else(|| panic!("no info group: {out}"));
    let edmins = out.find(r"{\edmins42}").unwrap_or_else(|| panic!("no edmins: {out}"));
    assert!(info < edmins, "{out}");
    // And it comes back in.
    let mut back = Session::new(io::open_bytes("out.rtf", out.as_bytes()).unwrap());
    back.run("insert.field", &json!({"instr": "EDITTIME", "result": "0"})).unwrap();
    assert_eq!(update(&mut back), ["42"]);
}
