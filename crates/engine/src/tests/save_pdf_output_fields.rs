//! Save As to PDF (`file.save` with a `.pdf` path, what `wordcraft-cli convert x.doc x.pdf` runs)
//! and `file.exportPdf` show header and footer FILENAME fields with the document's file name and
//! path, as printing does and as Word's PDF export does (Microsoft 365 Word: a footer
//! `FILENAME \p` stored with a stale 110-character path printed the path the file was opened
//! from). The document keeps its stored results.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::json;
use wordcraft_doc::{Block, CharProps, Document, InlineObject, Paragraph, PartKind, StoryRef};

use crate::Session;

const NAME: &str = "quarterly-report.docx";

fn dir() -> PathBuf {
    let d = std::env::temp_dir().join(format!("wordcraft-save-pdf-fields-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A session on `<dir>/quarterly-report.docx` whose default footer holds `FILENAME` and
/// `FILENAME \p`, stored as `results`.
fn session(results: [&str; 2]) -> Session {
    let mut doc = Document::from_text("Body text");
    let mut p = Paragraph::new();
    for (instr, result) in ["FILENAME", "FILENAME \\p"].iter().zip(results) {
        let off = p.len();
        let f = InlineObject::Field { instr: (*instr).into(), result: result.into(), locked: false, dirty: false, code: false, form: String::new(), code_paras: None };
        p.insert_object(off, f, &CharProps::default()).unwrap();
        let off = p.len();
        p.insert_text(off, " ", &CharProps::default()).unwrap();
    }
    let id = doc.add_part(PartKind::Footer, vec![Arc::new(Block::Para(p))]);
    doc.last_section.footers.default = Some(id);
    let mut s = Session::new(doc);
    s.path = Some(dir().join(NAME));
    s
}

/// The PDF bytes `cmd` writes to `out`, with what changes from run to run (dates, /ID) blanked.
fn pdf(s: &mut Session, cmd: &str, out: &Path) -> Vec<u8> {
    s.run(cmd, &json!({"path": out.to_string_lossy()})).unwrap_or_else(|e| panic!("{cmd}: {e:?}"));
    let bytes = std::fs::read(out).expect("the PDF is written");
    let _ = std::fs::remove_file(out);
    normalise(bytes)
}

/// `bytes` with the text of every `/CreationDate (..)`, `/ModDate (..)`, `<xmp:*Date>..<` and
/// the `/ID [..]` array replaced by `0`s of the same length.
fn normalise(mut bytes: Vec<u8>) -> Vec<u8> {
    for (open, close) in [(&b"/CreationDate ("[..], b')'), (b"/ModDate (", b')'), (b"Date>", b'<'), (b"/ID [", b']'),
        // The writer puts no space before these, and repeats the /ID in the XMP packet.
        (b"/CreationDate(", b')'), (b"/ModDate(", b')'), (b"/ID[", b']'), (b"ID>", b'<')] {
        let mut at = 0;
        while let Some(i) = find(&bytes[at..], open) {
            let start = at + i + open.len();
            let Some(len) = bytes[start..].iter().position(|b| *b == close) else { break };
            bytes[start..start + len].fill(b'0');
            at = start + len;
        }
    }
    bytes
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

fn fresh() -> [String; 2] {
    [NAME.to_string(), dir().join(NAME).to_string_lossy().into_owned()]
}

#[test]
fn save_as_pdf_shows_the_file_name_in_the_footer() {
    let out = dir().join("a.pdf");
    let mut stale = session(["J:\\Old Share\\Questionnaire\\P3 Questions by Topic.wpd", "J:\\Old Share\\Questionnaire\\P3 Questions by Topic.wpd"]);
    let f = fresh();
    let mut stored_fresh = session([f[0].as_str(), f[1].as_str()]);
    for cmd in ["file.save", "file.exportPdf"] {
        let shown = pdf(&mut stale, cmd, &out);
        let expected = pdf(&mut stored_fresh, cmd, &out);
        assert!(shown == expected, "{cmd} prints the stale stored FILENAME results");
    }
    // The document keeps its stored results.
    let story = StoryRef::Part(stale.doc.last_section.footers.default.unwrap());
    let kept: Vec<String> = stale.doc.para_paths(story).iter().flat_map(|p| stale.doc.para(story, p).unwrap().objects.clone()).filter_map(|o| match o {
        InlineObject::Field { result, .. } => Some(result),
        _ => None,
    }).collect();
    assert!(kept.iter().all(|r| r.starts_with("J:\\Old Share")), "{kept:?}");
}

#[test]
fn save_as_pdf_and_export_pdf_print_the_same_footer() {
    let out = dir().join("b.pdf");
    let mut s = session(["stale", "stale"]);
    let exported = pdf(&mut s, "file.exportPdf", &out);
    let saved = pdf(&mut s, "file.save", &out);
    assert!(saved == exported, "file.save to .pdf and file.exportPdf differ");
    // Saving a PDF copy doesn't rename the document: FILENAME still names the .docx.
    let again = pdf(&mut s, "file.exportPdf", &out);
    assert!(again == exported, "after Save As PDF the footer names another file");
}
