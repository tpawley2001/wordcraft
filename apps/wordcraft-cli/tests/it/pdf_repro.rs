//! `convert x.docx x.pdf` (with and without `--pdfa 2b`) writes the same bytes every run for the same
//! document, apart from the creation/modification dates and the document IDs.
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use wordcraft_doc::{Block, CharProps, Document, InlineObject, Paragraph, PartKind};

/// `<tmp>/form.docx`: body text plus a default footer holding a FILENAME field.
fn input() -> PathBuf {
    let d = std::env::temp_dir().join(format!("wc-cli-pdf-repro-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let mut doc = Document::from_text("Body text with some words, numbers 12345 and punctuation.");
    let mut p = Paragraph::new();
    let f = InlineObject::Field {
        instr: "FILENAME".into(),
        result: "form.docx".into(),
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

/// Overwrites with `0` the value after each `open` up to `close`: only the PDF/XMP creation and
/// modification dates and the document IDs, which legitimately change between runs.
fn blank_dates_and_ids(mut bytes: Vec<u8>) -> Vec<u8> {
    for (open, close) in [
        (&b"/CreationDate ("[..], b')'),
        (b"/ModDate (", b')'),
        (b"/CreationDate(", b')'),
        (b"/ModDate(", b')'),
        (b"/ID [", b']'),
        (b"/ID[", b']'),
        // XMP: xmp:CreateDate, xmp:ModifyDate, xmp:MetadataDate, xmpMM:InstanceID, xmpMM:DocumentID, stEvt:instanceID.
        (b"Date>", b'<'),
        (b"ID>", b'<'),
        // XMP history: stEvt:when, the save time.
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

fn convert(input: &Path, out_name: &str, extra: &[&str]) -> Vec<u8> {
    let out = input.with_file_name(out_name);
    let run = Command::new(env!("CARGO_BIN_EXE_wordcraft-cli")).arg("convert").arg(input).arg(&out).args(extra).output().unwrap();
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    blank_dates_and_ids(std::fs::read(&out).unwrap())
}

#[test]
fn the_same_document_exports_the_same_pdf_bytes_every_run() {
    let src = input();
    for extra in [&[][..], &["--pdfa", "2b"]] {
        let first = convert(&src, "first.pdf", extra);
        for n in 0..12 {
            let again = convert(&src, &format!("run{n}.pdf"), extra);
            let at = first.iter().zip(&again).position(|(a, b)| a != b);
            assert!(
                first == again,
                "convert {extra:?} run {n} differs from the first run (lengths {} / {}, first differing byte {at:?})",
                first.len(),
                again.len()
            );
        }
    }
    let _ = std::fs::remove_dir_all(src.parent().unwrap());
}
