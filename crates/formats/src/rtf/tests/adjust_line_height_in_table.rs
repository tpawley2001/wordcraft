//! `\nolnhtadjtbl` (RTF 1.9.1 document formatting: don't add the document grid's line pitch to
//! lines in table cells) is the negative RTF form of DOCX `w:adjustLineHeightInTable`
//! (`Settings::adjust_line_height_in_table`): an RTF without it has the option on.

use super::*;
use wordcraft_doc::Document;

fn open(header: &str) -> Document {
    import(format!(r"{{\rtf1\ansi\deff0{{\fonttbl{{\f0 Times New Roman;}}}}{header}\sectd\pard a\par}}").as_bytes()).unwrap()
}

#[test]
fn nolnhtadjtbl_turns_it_off() {
    assert!(open("").settings.adjust_line_height_in_table);
    assert!(!open(r"\nolnhtadjtbl").settings.adjust_line_height_in_table);
    assert!(open(r"\nolnhtadjtbl0").settings.adjust_line_height_in_table);
}

#[test]
fn export_writes_nolnhtadjtbl_only_when_off() {
    let mut d = open("");
    assert!(!export(&d).contains(r"\nolnhtadjtbl"));
    d.settings.adjust_line_height_in_table = false;
    let rtf = export(&d);
    assert!(rtf.contains(r"\nolnhtadjtbl"));
    assert!(!import(rtf.as_bytes()).unwrap().settings.adjust_line_height_in_table, "round trip keeps it off");
}
