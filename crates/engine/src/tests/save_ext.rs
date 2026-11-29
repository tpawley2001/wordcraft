//! #5368: Save As adds the format's extension to a name with none, or with one WordCraft
//! doesn't save, as Word adds .docx; a name with a format's extension (any case) is kept.
//! Exports add their own format's extension. (From storytold/wordcraft#6902.)

use crate::io::{save_format, with_export_ext, with_save_ext};

#[test]
fn save_as_adds_the_extension_to_a_name_without_a_format() {
    assert_eq!(with_save_ext(r"C:\Docs\Report", "docx"), r"C:\Docs\Report.docx");
    assert_eq!(with_save_ext(r"C:\My.Docs\Report", "docx"), r"C:\My.Docs\Report.docx", "a Windows folder's dot doesn't count either");
    assert_eq!(with_save_ext("/home/me/Report v1.2", "docx"), "/home/me/Report v1.2.docx");
    assert_eq!(with_save_ext("/home/me/notes.final", "dotx"), "/home/me/notes.final.dotx");
    assert_eq!(with_save_ext("/home/me/Report.", "docx"), "/home/me/Report.docx");
    assert_eq!(with_save_ext("/home/my.docs/Report", "pdf"), "/home/my.docs/Report.pdf", "a dot in a folder name doesn't count");
    for kept in ["/a/Report.docx", "/a/Report.PDF", "/a/page.htm", "/a/notes.text", "/a/Report.odt", "/a/page.mhtml"] {
        assert_eq!(with_save_ext(kept, "docx"), kept);
    }
}

#[test]
fn every_name_save_as_gives_saves() {
    let doc = wordcraft_doc::Document::from_text("x");
    for name in ["Report", "Report v1.2", "Report."] {
        let path = with_save_ext(name, "docx");
        assert!(crate::io::save_bytes(&path, &doc).is_ok(), "{path}");
    }
    assert!(crate::io::save_bytes("Report v1.2", &doc).is_err(), "a name with no format still can't be saved as is");
}

#[test]
fn other_spellings_name_the_same_format() {
    assert_eq!(save_format("HTM"), Some("html"));
    assert_eq!(save_format("text"), Some("txt"));
    assert_eq!(save_format("docx"), Some("docx"));
    assert_eq!(save_format("MHTML"), Some("mht"), "this branch's SAVE_ALIASES count too");
    assert_eq!(save_format("2"), None);
}

#[test]
fn an_export_writes_its_own_format() {
    assert_eq!(with_export_ext("/a/Handout", "pdf"), "/a/Handout.pdf");
    assert_eq!(with_export_ext("/a/Handout.docx", "pdf"), "/a/Handout.docx.pdf");
    assert_eq!(with_export_ext("/a/Handout.PDF", "pdf"), "/a/Handout.PDF");
    assert_eq!(with_export_ext("/a/page.htm", "html"), "/a/page.htm");
    assert_eq!(with_export_ext("/a/shot.pdf", "png"), "/a/shot.pdf.png");
}
