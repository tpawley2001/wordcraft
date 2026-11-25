//! `convert x.docx x.pdf` (Save As to PDF) and `convert x.docx x.pdf --pdfa 2b` (Export PDF)
//! print a footer FILENAME field as the input's file name, not its stale stored result.
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use wordcraft_doc::{Block, CharProps, Document, InlineObject, Paragraph, PartKind};

/// `<tmp>/<sub>/form.docx`, whose default footer holds `FILENAME` stored as `result`.
fn input(sub: &str, result: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("wc-cli-filename-{}", std::process::id())).join(sub);
    std::fs::create_dir_all(&d).unwrap();
    let mut doc = Document::from_text("Body text");
    let mut p = Paragraph::new();
    let f = InlineObject::Field {
        instr: "FILENAME".into(),
        result: result.into(),
        locked: false,
        dirty: false,
        code: false,
        form: String::new(),
        code_paras: None,
    };
    p.insert_object(0, f, &CharProps::default()).unwrap();
    let id = doc.add_part(PartKind::Footer, vec![Arc::new(Block::Para(p))]);
    doc.last_section.footers.default = Some(id);
    let path = d.join("form.docx");
    wordcraft_engine::io::save_path(&path, &doc).unwrap();
    path
}

/// The PDF `convert` writes from `input` (with `extra` options), with its dates and /ID blanked.
fn convert(input: &Path, extra: &[&str]) -> Vec<u8> {
    let out = input.with_extension("pdf");
    let run = Command::new(env!("CARGO_BIN_EXE_wordcraft-cli")).arg("convert").arg(input).arg(&out).args(extra).output().unwrap();
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    let mut bytes = std::fs::read(&out).unwrap();
    for (open, close) in [
        (&b"/CreationDate ("[..], b')'),
        (b"/ModDate (", b')'),
        (b"Date>", b'<'),
        (b"/ID [", b']'),
        // The writer puts no space before these, and repeats the /ID in the XMP packet.
        (b"/CreationDate(", b')'),
        (b"/ModDate(", b')'),
        (b"/ID[", b']'),
        (b"ID>", b'<'),
        // XMP history (`stEvt:when`, an XMP Date): the save time again.
        (b"when>", b'<'),
    ] {
        let mut at = 0;
        while let Some(i) = bytes[at..].windows(open.len()).position(|w| w == open) {
            let start = at + i + open.len();
            let Some(len) = bytes[start..].iter().position(|b| *b == close) else { break };
            bytes[start..start + len].fill(b'0');
            at = start + len;
        }
    }
    bytes
}

#[test]
fn convert_to_pdf_and_pdfa_print_the_input_file_name() {
    let stale = input("stale", "J:\\Old Share\\Questionnaire\\P3 Questions by Topic.wpd");
    let fresh = input("fresh", "form.docx");
    for extra in [&[][..], &["--pdfa", "2b"]] {
        assert!(convert(&stale, extra) == convert(&fresh, extra), "convert {extra:?} prints the stale stored FILENAME result");
    }
    let _ = std::fs::remove_dir_all(stale.parent().and_then(Path::parent).unwrap());
}
