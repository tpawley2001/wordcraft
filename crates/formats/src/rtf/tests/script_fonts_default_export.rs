//! A run whose size, font, bold and italic come from `\afs`, `\af`, `\ab` and `\ai` with no direction
//! word (see `script_fonts_default.rs`) keeps them through an RTF save and reopen.

use super::*;

#[test]
fn a_words_with_no_direction_word_survive_export() {
    let src = r"{\rtf1\ansi\deff0{\fonttbl{\f0 Times New Roman;}{\f2 Arial;}}\f0\fs24 \pard{\af2\afs40\ab\ai Aa}\par}";
    let d = import(src.as_bytes()).unwrap();
    let back = import(export(&d).as_bytes()).unwrap();
    let props = |d: &wordcraft_doc::Document| {
        let p = d.body[0].as_para().unwrap();
        let r = p.runs.iter().find(|r| r.len > 0).unwrap();
        (r.props.font.clone(), r.props.size, r.props.bold, r.props.italic)
    };
    let before = props(&d);
    assert_eq!(before.1, Some(20.0));
    assert_eq!(before, props(&back));
}
