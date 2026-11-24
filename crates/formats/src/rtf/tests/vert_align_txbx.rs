//! `\notvatxbx` (don't vertically align text in text boxes) is read into
//! `Settings::do_not_vert_align_in_txbx` and written back when set.

use super::*;

fn doc_with(words: &str) -> String {
    format!(r"{{\rtf1\ansi\deff0{{\fonttbl{{\f0 Times New Roman;}}}}{words}\pard\plain\f0\fs24 Some text.\par}}")
}

#[test]
fn notvatxbx_sets_the_option_and_round_trips() {
    assert!(!import(doc_with("").as_bytes()).unwrap().settings.do_not_vert_align_in_txbx);
    assert!(!import(doc_with(r"\notvatxbx0").as_bytes()).unwrap().settings.do_not_vert_align_in_txbx);
    let d = import(doc_with(r"\notcvasp\notvatxbx\krnprsnet").as_bytes()).unwrap();
    assert!(d.settings.do_not_vert_align_in_txbx);
    let out = export(&d);
    assert!(out.contains(r"\notvatxbx"), "{out}");
    assert!(import(out.as_bytes()).unwrap().settings.do_not_vert_align_in_txbx);
    assert!(!export(&import(doc_with("").as_bytes()).unwrap()).contains(r"\notvatxbx"));
}
