//! Mirror indents in RTF: Word's control word is `\indmirror` (Microsoft 365 Word opens an RTF
//! with `\indmirror` as `w:mirrorIndents`, and ignores `\mirrorindents`). Read both (earlier builds
//! of this reader wrote `\mirrorindents`), write `\indmirror`.

use super::*;
use wordcraft_doc::Document;

fn open(body: &str) -> Document {
    import(format!(r"{{\rtf1\ansi\deff0{{\fonttbl{{\f0 Times New Roman;}}}}{body}}}").as_bytes()).unwrap()
}

fn mirror(d: &Document) -> Vec<Option<bool>> {
    d.body.iter().filter_map(|b| b.as_para()).map(|p| p.props.mirror_indents).collect()
}

#[test]
fn indmirror_is_read() {
    let d = open(r"\pard\indmirror\li2880\ri720 a\par b\par\pard c\par");
    assert_eq!(mirror(&d), vec![Some(true), Some(true), None], "\\indmirror lasts until \\pard");
}

#[test]
fn the_old_word_is_still_read() {
    let d = open(r"\pard\mirrorindents\li2880 a\par\pard b\par");
    assert_eq!(mirror(&d), vec![Some(true), None]);
}

#[test]
fn save_writes_indmirror_only() {
    let out = export(&open(r"\pard\indmirror\li2880\ri720 a\par\pard b\par"));
    assert!(out.contains(r"\indmirror"), "{out}");
    assert!(!out.contains(r"\mirrorindents"), "Word doesn't know \\mirrorindents:\n{out}");
    assert_eq!(mirror(&import(out.as_bytes()).unwrap()), vec![Some(true), None], "{out}");
}

#[test]
fn a_plain_paragraph_writes_no_mirror_word() {
    let out = export(&open(r"\pard plain\par"));
    assert!(!out.contains(r"\indmirror") && !out.contains(r"\mirrorindents"), "{out}");
}
