//! Word opens every RTF file in a legacy compatibility mode: 12 when the header has `\nouicompat`
//! (written by Word 2007 and later), otherwise 11 (measured in Microsoft 365 Word, which also turns
//! "Split apart page break and paragraph mark" on unless `\spltpgpar` turns it off).

use super::*;
use wordcraft_doc::Document;

fn open(header: &str) -> Document {
    import(format!(r"{{\rtf1\ansi\deff0{{\fonttbl{{\f0 Times New Roman;}}}}{header}\sectd\pard a\par}}").as_bytes()).unwrap()
}

#[test]
fn rtf_without_nouicompat_opens_in_mode_11() {
    let d = open(r"\viewkind4\uc1");
    assert_eq!(d.settings.compat_mode, 11);
    assert!(d.settings.split_pg_break_and_para_mark);
}

#[test]
fn rtf_with_nouicompat_opens_in_mode_12() {
    let d = open(r"\nouicompat\viewkind4\uc1");
    assert_eq!(d.settings.compat_mode, 12);
    assert!(d.settings.split_pg_break_and_para_mark);
}

#[test]
fn export_keeps_the_mode() {
    for mode in [11, 12] {
        let mut d = open("");
        d.settings.compat_mode = mode;
        let rtf = export(&d);
        assert_eq!(rtf.contains(r"\nouicompat"), mode >= 12, "mode {mode}");
        assert_eq!(import(rtf.as_bytes()).unwrap().settings.compat_mode, mode, "round trip of mode {mode}");
    }
}
