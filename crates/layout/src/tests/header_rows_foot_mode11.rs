//! Repeated header rows at the foot of a page by compatibility mode: they never split from each
//! other, and only in Word 2007-2010 layout (modes 12 to 14) may they stay there without the row
//! after them. A Word 97-2003 document (mode 11) moves them on with the table, as Word 2013
//! layout does (measured on .doc files against Word's own PDFs).
//!
//! These documents describe Word 97-2003 binary files, so mode 11 sets `word97_binary`: RTF and
//! mode-11 DOCX files break their header rows like ordinary rows (`header_rows_word2003`).

use super::*;
use wordcraft_doc::props::LineSpacing;

/// Filler lines exactly 12 pt high leaving about `room` points at the foot of page 1, then a
/// table with two one-line header rows (14 pt each) and three body rows of five lines each.
fn doc(mode: u32, room: f32) -> Document {
    let fill = 50;
    let mut d = Document::from_text(&format!("{}filler", "filler\n".repeat(fill - 1)));
    d.settings.compat_mode = mode;
    d.settings.word97_binary = true;
    // 54 lines of 12 pt fill the page: 50 leave 48 pt.
    let push = (48.0 - room).max(0.0);
    for i in 0..fill {
        let p = d.para_mut(StoryRef::Body, &Path::top(i)).unwrap();
        p.props.line_spacing = Some(LineSpacing::Exactly(12.0));
        // (Not on the first line: space before is dropped at the top of a page.)
        p.props.space_before = Some(if i == 1 { push } else { 0.0 });
        p.props.space_after = Some(0.0);
    }
    let mut t = Table::new(5, 1, 468.0);
    for (i, row) in t.rows.iter_mut().enumerate() {
        row.props.header = i < 2;
        let text = if i < 2 { "Heading".to_string() } else { "body row words go on ".repeat(30) };
        let mut p = wordcraft_doc::Paragraph::with_text(&text, Default::default());
        p.props.line_spacing = Some(LineSpacing::Exactly(14.0));
        p.props.space_before = Some(0.0);
        p.props.space_after = Some(0.0);
        row.cells[0].blocks = vec![wordcraft_doc::para_block(p)];
    }
    d.insert_block(StoryRef::Body, &Path::top(fill), wordcraft_doc::Block::Table(t)).unwrap();
    d
}

/// The table rows placed on page `pi`.
fn rows_on(l: &DocLayout, pi: usize) -> Vec<usize> {
    let mut rows: Vec<usize> = l
        .pages
        .get(pi)
        .map_or(Vec::new(), |p| p.items.iter().filter_map(|it| if let Placed::Cell { row, .. } = it { Some(*row) } else { None }).collect());
    rows.sort_unstable();
    rows.dedup();
    rows
}

/// Mode 11 (a Word 97-2003 document): with room for both header rows but not the start of the
/// first body row, or for the first header row only, the header rows go to page 2 with the
/// first body row; page 1 holds no row.
#[test]
fn word_97_2003_header_rows_go_over_with_the_first_body_row() {
    for room in [40.0, 20.0] {
        let l = lay(&doc(wordcraft_doc::WORD2003_COMPAT_MODE, room));
        assert!(rows_on(&l, 0).is_empty(), "{room} pt left: page 1 holds rows {:?}", rows_on(&l, 0));
        let next = rows_on(&l, 1);
        assert!([0, 1, 2].iter().all(|r| next.contains(r)), "{room} pt left: page 2 holds rows {next:?}");
    }
}

/// Word 2013 layout (mode 15) does the same.
#[test]
fn word_2013_header_rows_go_over_with_the_first_body_row() {
    let l = lay(&doc(wordcraft_doc::COMPAT_MODE_CURRENT, 40.0));
    assert!(rows_on(&l, 0).is_empty(), "page 1 holds rows {:?}", rows_on(&l, 0));
    assert!(rows_on(&l, 1).contains(&0));
}

/// Mode 12: the header rows may stay at the foot of page 1, but both or neither, at every room
/// left; with room for both but not the first body row, they stay (as in mode 14).
#[test]
fn word_2007_2010_header_rows_stay_together() {
    for mode in [12, 14] {
        for room in 0..48 {
            let l = lay(&doc(mode, room as f32));
            let here = rows_on(&l, 0);
            assert!(here.contains(&0) == here.contains(&1), "mode {mode}, {room} pt left: page 1 holds rows {here:?}");
        }
        let here = rows_on(&lay(&doc(mode, 40.0)), 0);
        assert_eq!(here, [0, 1], "mode {mode}: page 1 holds rows {here:?}");
    }
}
