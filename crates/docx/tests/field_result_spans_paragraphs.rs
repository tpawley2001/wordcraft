//! A complex field (ECMA-376 Part 1 §17.16.18 `w:fldChar`) whose result runs from its `separate`
//! in one paragraph to its `end` in a later one (a table of authorities, an index, a
//! bibliography) keeps that extent on save, as a table of contents does. It used to close right
//! after `separate` with the entries left outside it, so Word's Update Table added a second copy
//! of the table below the old one (storytold/wordcraft#8005).

use std::io::{Read, Write};

const W_NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;

fn r(x: &str) -> String {
    format!("<w:r>{x}</w:r>")
}
fn t(s: &str) -> String {
    r(&format!(r#"<w:t xml:space="preserve">{s}</w:t>"#))
}
fn fc(kind: &str) -> String {
    r(&format!(r#"<w:fldChar w:fldCharType="{kind}"/>"#))
}
fn instr(s: &str) -> String {
    r(&format!(r#"<w:instrText xml:space="preserve">{s}</w:instrText>"#))
}

/// `lead`: a paragraph before the field; then the field's code and its first result line in one
/// paragraph, the middle lines each a paragraph, and the last line with the field's `end`.
fn package(lead: &str, code: &str, lines: &[&str]) -> Vec<u8> {
    let mut body = format!("<w:p>{lead}</w:p>");
    body += &format!("<w:p>{}{}{}{}</w:p>", fc("begin"), instr(code), fc("separate"), t(lines[0]));
    for l in &lines[1..lines.len() - 1] {
        body += &format!("<w:p>{}</w:p>", t(l));
    }
    body += &format!("<w:p>{}{}</w:p><w:p>{}</w:p>", t(lines[lines.len() - 1]), fc("end"), t("After"));
    let files = [
        (
            "[Content_Types].xml",
            r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#.to_string(),
        ),
        (
            "_rels/.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#.to_string(),
        ),
        ("word/document.xml", format!(r#"<w:document {W_NS}><w:body>{body}<w:sectPr/></w:body></w:document>"#)),
    ];
    let mut out = Vec::new();
    {
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(&mut out));
        for (name, data) in files {
            z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(data.as_bytes()).unwrap();
        }
        z.finish().unwrap();
    }
    out
}

fn document_xml(docx: &[u8]) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(docx)).unwrap();
    let mut s = String::new();
    z.by_name("word/document.xml").unwrap().read_to_string(&mut s).unwrap();
    s
}

/// The body as a token list: `[begin]`, `[separate]`, `[end]`, `{code}` (instrText joined), text,
/// and `¶` after each paragraph.
fn tokens(xml: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut rest = xml;
    while let Some(i) = rest.find('<') {
        let tag_end = rest[i..].find('>').map(|e| i + e).unwrap();
        let tag = &rest[i + 1..tag_end];
        let name = if tag.starts_with('/') { tag.trim() } else { tag.split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or("") };
        let after = &rest[tag_end + 1..];
        let text_until = |a: &str| a[..a.find('<').unwrap_or(a.len())].to_string();
        match name {
            "w:fldChar" => {
                let k = tag.split("w:fldCharType=\"").nth(1).and_then(|v| v.split('"').next()).unwrap_or("");
                out.push(format!("[{k}]"));
            }
            "w:instrText" if !tag.ends_with('/') => {
                let code = text_until(after);
                match out.last_mut() {
                    Some(l) if l.starts_with('{') => {
                        l.pop();
                        l.push_str(&code);
                        l.push('}');
                    }
                    _ => out.push(format!("{{{code}}}")),
                }
            }
            "w:t" if !tag.ends_with('/') => {
                let s = text_until(after);
                if !s.is_empty() {
                    out.push(s);
                }
            }
            "w:tab" => out.push("\t".into()),
            "/w:p" => out.push("¶".into()),
            "w:p" if tag.ends_with('/') => out.push("¶".into()),
            _ => {}
        }
        rest = after;
    }
    out
}

/// The text of each paragraph (field codes and field-character markers left out).
fn paragraph_texts(tk: &[String]) -> Vec<String> {
    let mut out = vec![String::new()];
    for s in tk {
        if s == "¶" {
            out.push(String::new());
        } else if !s.starts_with('[') && !s.starts_with('{') {
            out.last_mut().unwrap().push_str(s);
        }
    }
    out
}

/// After a round trip: one field with the given keyword; its `[separate]` comes before `first`,
/// its `[end]` after `last` and before `After`, and each line is written once.
fn assert_spans(xml: &str, keyword: &str, lines: &[&str]) {
    let tk = tokens(xml);
    let code = tk
        .iter()
        .position(|s| s.starts_with('{') && s[1..].trim_start().to_ascii_uppercase().starts_with(keyword))
        .unwrap_or_else(|| panic!("no {keyword} field: {tk:?}"));
    assert_eq!(tk.get(code.wrapping_sub(1)).map(String::as_str), Some("[begin]"), "{tk:?}");
    let sep = code + 1 + tk[code + 1..].iter().position(|s| s == "[separate]").unwrap_or_else(|| panic!("no separate: {tk:?}"));
    // The matching end: count nested begins/ends after the separate.
    let mut depth = 0;
    let mut end = None;
    for (i, s) in tk.iter().enumerate().skip(sep + 1) {
        match s.as_str() {
            "[begin]" => depth += 1,
            "[end]" if depth == 0 => {
                end = Some(i);
                break;
            }
            "[end]" => depth -= 1,
            _ => {}
        }
    }
    let end = end.unwrap_or_else(|| panic!("no end: {tk:?}"));
    let joined = |a: usize, b: usize| tk[a..b].concat();
    let inside = joined(sep + 1, end);
    for l in lines {
        let flat: String = l.to_string();
        assert!(inside.contains(&flat), "{keyword}: result line {l:?} is inside the field's result: {tk:?}");
        // Whole paragraphs, not substrings: "A" must not count "Apple, 1".
        assert_eq!(paragraph_texts(&tk).iter().filter(|p| **p == flat).count(), 1, "{keyword}: {l:?} written once: {tk:?}");
    }
    let after = tk.iter().position(|s| s == "After").unwrap();
    assert!(end < after, "{keyword}: the field ends before the paragraph after it: {tk:?}");
    let paragraph_marks_inside = tk[sep + 1..end].iter().filter(|s| *s == "¶").count();
    assert_eq!(paragraph_marks_inside, lines.len() - 1, "{keyword}: the result keeps its paragraphs: {tk:?}");
}

fn round_trip(lead: &str, code: &str, lines: &[&str]) -> String {
    let doc = wordcraft_docx::read(&package(lead, code, lines)).unwrap();
    let once = wordcraft_docx::write(&doc).unwrap();
    // Twice: a second open and save keeps it too.
    let twice = wordcraft_docx::write(&wordcraft_docx::read(&once).unwrap()).unwrap();
    assert_eq!(tokens(&document_xml(&once)), tokens(&document_xml(&twice)), "stable on a second round trip");
    document_xml(&once)
}

#[test]
fn a_table_of_authorities_keeps_its_result_across_paragraphs() {
    let lead = format!("Brief{}{}{}", fc("begin"), instr(r#" TA \l "Smith v. Jones" \s "Smith" \c 1 "#), fc("end"));
    let lines = ["Cases", "Smith v. Jones, 123 F.3d 456", "Brown v. Board, 347 U.S. 483"];
    let xml = round_trip(&lead, r#" TOA \h \c "1" \p "#, &lines);
    assert_spans(&xml, "TOA", &lines);
}

#[test]
fn an_index_keeps_its_result_across_paragraphs() {
    let lead = format!("Apple{}{}{}", fc("begin"), instr(r#" XE "Apple" "#), fc("end"));
    let lines = ["A", "Apple, 1", "Avocado, 2", "B", "Banana, 1"];
    let xml = round_trip(&lead, r#" INDEX \c "1" "#, &lines);
    assert_spans(&xml, "INDEX", &lines);
}

#[test]
fn a_bibliography_keeps_its_result_across_paragraphs() {
    let lines = ["Jones, A. 1999. A Book.", "Smith, B. 2001. A Paper."];
    let xml = round_trip(&t("Text"), " BIBLIOGRAPHY ", &lines);
    assert_spans(&xml, "BIBLIOGRAPHY", &lines);
}

#[test]
fn a_table_of_figures_keeps_its_result_across_paragraphs() {
    // A table of figures is a TOC field with \c; already kept: guards against a regression.
    let lines = ["Figure 1 One, 1", "Figure 2 Two, 2"];
    let xml = round_trip(&t("Text"), r#" TOC \h \z \c "Figure" "#, &lines);
    assert_spans(&xml, "TOC", &lines);
}
