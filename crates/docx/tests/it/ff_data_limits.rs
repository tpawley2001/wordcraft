//! Legacy form-field values longer than Word's limits are cut on open, as Word does
//! (Word-measured): name 20 characters, status text 138, help text 255, list entry 255,
//! text format 64, maximum length 1..=32767. All markup here is synthetic, written from
//! ECMA-376 §17.16.

use std::io::Write;

use wordcraft_docx::{read, write};

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;
const ROOT_RELS: &str = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;

fn package(body: &str) -> Vec<u8> {
    let doc = format!(r#"<w:document {NS}><w:body>{body}</w:body></w:document>"#);
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in [("_rels/.rels", ROOT_RELS.as_bytes()), ("word/document.xml", doc.as_bytes())] {
        zw.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(bytes).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

/// The saved `w:ffData` of a paragraph holding one form field with `inner` as its definition.
fn saved_ff_data(inner: &str, instr: &str) -> String {
    let body = format!(
        r#"<w:p><w:r><w:fldChar w:fldCharType="begin"><w:ffData>{inner}</w:ffData></w:fldChar></w:r><w:r><w:instrText xml:space="preserve"> {instr} </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>RES</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#
    );
    let saved = write(&read(&package(&body)).unwrap()).unwrap();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(saved)).unwrap();
    let mut s = String::new();
    std::io::Read::read_to_string(&mut z.by_name("word/document.xml").unwrap(), &mut s).unwrap();
    let a = s.find("<w:ffData>").expect("ffData saved");
    let b = s[a..].find("</w:ffData>").expect("ffData closed") + a;
    s[a..b].to_string()
}

/// The decoded `w:val` of the first element `tag` (e.g. `w:name`) in `xml`.
fn val(xml: &str, tag: &str) -> String {
    let open = format!("<{tag} ");
    let at = xml.find(&open).unwrap_or_else(|| panic!("{tag} missing in {xml}"));
    let el = &xml[at..at + xml[at..].find('>').unwrap()];
    let k = el.find("w:val=\"").unwrap_or_else(|| panic!("no w:val in {el}")) + 7;
    let v = &el[k..k + el[k..].find('"').unwrap()];
    v.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

/// `n` characters A, B, C … Z, A …
fn letters(n: usize) -> String {
    (0..n).map(|i| char::from(b'A' + (i % 26) as u8)).collect()
}

fn text_field(name: &str, extra: &str, text_input: &str) -> String {
    saved_ff_data(
        &format!(r#"<w:name w:val="{name}"/><w:enabled/><w:calcOnExit w:val="0"/>{extra}<w:textInput>{text_input}</w:textInput>"#),
        "FORMTEXT",
    )
}

#[test]
fn name_keeps_twenty_characters() {
    for (len, kept) in [(19, 19), (20, 20), (21, 20), (40, 20), (65, 20)] {
        let name = format!("N{}", "x".repeat(len - 1));
        let ff = text_field(&name, "", "");
        assert_eq!(val(&ff, "w:name"), name.chars().take(kept).collect::<String>(), "name of {len}");
    }
}

#[test]
fn name_counts_characters_not_bytes_or_escapes() {
    let ff = text_field(&"é".repeat(25), "", "");
    assert_eq!(val(&ff, "w:name"), "é".repeat(20));
    // `&amp;` is one character: "A&" + 19 x = 21 characters keeps "A&" + 18 x.
    let ff = text_field(&format!("A&amp;{}", "x".repeat(19)), "", "");
    assert_eq!(val(&ff, "w:name"), format!("A&{}", "x".repeat(18)));
}

#[test]
fn status_text_keeps_138_characters() {
    for (len, kept) in [(138, 138), (139, 138), (140, 138)] {
        let ff = text_field("T", &format!(r#"<w:statusText w:type="text" w:val="{}"/>"#, letters(len)), "");
        assert_eq!(val(&ff, "w:statusText"), letters(kept), "status text of {len}");
        assert!(ff.contains(r#"w:type="text""#), "{ff}");
    }
}

#[test]
fn help_text_keeps_255_characters() {
    for (len, kept) in [(255, 255), (256, 255), (300, 255)] {
        let ff = text_field("T", &format!(r#"<w:helpText w:type="text" w:val="{}"/>"#, letters(len)), "");
        assert_eq!(val(&ff, "w:helpText"), letters(kept), "help text of {len}");
    }
}

#[test]
fn text_format_keeps_64_characters() {
    for (len, kept) in [(64, 64), (65, 64)] {
        let ff = text_field("T", "", &format!(r#"<w:format w:val="{}"/>"#, letters(len)));
        assert_eq!(val(&ff, "w:format"), letters(kept), "format of {len}");
    }
}

#[test]
fn maximum_length_is_between_1_and_32767() {
    for (given, kept) in [("0", "1"), ("1", "1"), ("40", "40"), ("32767", "32767"), ("32768", "32767"), ("100000", "32767")] {
        let ff = text_field("T", "", &format!(r#"<w:maxLength w:val="{given}"/>"#));
        assert_eq!(val(&ff, "w:maxLength"), kept, "maxLength {given}");
    }
}

#[test]
fn list_entries_keep_255_characters_each() {
    let ff = saved_ff_data(
        &format!(
            r#"<w:name w:val="D"/><w:enabled/><w:ddList><w:listEntry w:val="{}"/><w:listEntry w:val="b"/><w:listEntry w:val="{}"/></w:ddList>"#,
            letters(256),
            letters(255)
        ),
        "FORMDROPDOWN",
    );
    let entries: Vec<String> = ff.split("<w:listEntry ").skip(1).map(|e| val(&format!("<w:listEntry {e}"), "w:listEntry")).collect();
    assert_eq!(entries, [letters(255), "b".to_string(), letters(255)]);
}
