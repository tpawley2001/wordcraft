//! A cell's diagonal borders in RTF (RTF 1.9.1, cell borders): `\cldglu` runs from the upper-left
//! corner to the lower-right (DOCX `w:tl2br`), `\cldgll` from the lower-left to the upper-right
//! (`w:tr2bl`), each followed by the usual border words. They open into the cell's borders and
//! survive a save as RTF and as DOCX. The fixture is hand-written from the spec.

use wordcraft_doc::props::{Border, BorderStyle, Rgb};

const RTF: &[u8] = br"{\rtf1\ansi{\colortbl;\red0\green0\blue0;\red192\green0\blue0;}\trowd\cldglu\brdrs\brdrw10\cellx2000\cldgll\brdrs\brdrw20\brdrcf2\cellx4000\pard\intbl a\cell b\cell\row\pard after\par}";

/// The first table's cells' diagonals, down (`tl2br`) and up (`tr2bl`).
fn diagonals(d: &wordcraft_doc::Document) -> Vec<(Option<Border>, Option<Border>)> {
    let t = d.body.iter().find_map(|b| b.as_table()).expect("a table");
    t.rows[0].cells.iter().map(|c| (c.props.diagonals.tl2br, c.props.diagonals.tr2bl)).collect()
}

fn expected() -> Vec<(Option<Border>, Option<Border>)> {
    let down = Border { style: BorderStyle::Single, width: 0.5, color: None, space: 0.0 };
    let up = Border { style: BorderStyle::Single, width: 1.0, color: Some(Rgb(192, 0, 0)), space: 0.0 };
    vec![(Some(down), None), (None, Some(up))]
}

#[test]
fn rtf_cell_diagonals_open_and_survive_a_save_as_rtf_and_docx() {
    let d = wordcraft_formats::rtf::import(RTF).unwrap();
    assert_eq!(diagonals(&d), expected());

    let rtf = wordcraft_formats::rtf::export(&d);
    assert_eq!(rtf.matches(r"\cldglu\brdrs\brdrw10").count(), 1, "{rtf}");
    assert_eq!(rtf.matches(r"\cldgll\brdrs\brdrw20\brdrcf").count(), 1, "{rtf}");
    let back = wordcraft_formats::rtf::import(rtf.as_bytes()).unwrap();
    assert_eq!(diagonals(&back), expected());

    let docx = wordcraft_docx::write(&d).unwrap();
    let back = wordcraft_docx::read(&docx).unwrap();
    assert_eq!(diagonals(&back), expected());
    // And from DOCX back to RTF: nothing drifts.
    let again = wordcraft_formats::rtf::import(wordcraft_formats::rtf::export(&back).as_bytes()).unwrap();
    assert_eq!(diagonals(&again), expected());
}
