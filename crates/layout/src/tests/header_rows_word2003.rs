//! Repeated header rows in RTF files and Word 2003-layout DOCX files (compatibility mode 11, not
//! read from a Word 97-2003 binary file): Word lays them out like ordinary rows on the table's
//! first page. A page may break between two of them, they may stay alone at the foot of a page,
//! the table doesn't move on to keep them together, and they repeat only on pages after the one
//! holding the last of them (measured in Microsoft 365 Word on synthetic RTF and DOCX files).

use super::*;
use wordcraft_doc::props::LineSpacing;

/// `fill` one-line paragraphs exactly 12 pt high (54 fill a page), then a table of `rows` Can't
/// Split rows of `lines` lines of 12 pt each, the first `headers` of them repeated header rows.
fn doc(mode: u32, fill: usize, rows: usize, headers: usize, lines: usize) -> Document {
    let mut d = Document::from_text(&format!("{}filler", "filler\n".repeat(fill - 1)));
    d.settings.compat_mode = mode;
    let exact = |p: &mut wordcraft_doc::Paragraph| {
        p.props.line_spacing = Some(LineSpacing::Exactly(12.0));
        p.props.space_before = Some(0.0);
        p.props.space_after = Some(0.0);
    };
    for i in 0..fill {
        exact(d.para_mut(StoryRef::Body, &Path::top(i)).unwrap());
    }
    let mut t = Table::new(rows, 1, 468.0);
    for (i, row) in t.rows.iter_mut().enumerate() {
        row.props.header = i < headers;
        row.props.cant_split = true;
        row.cells[0].blocks = (0..lines)
            .map(|_| {
                let mut p = wordcraft_doc::Paragraph::with_text(&format!("Row {}", i + 1), Default::default());
                exact(&mut p);
                wordcraft_doc::para_block(p)
            })
            .collect();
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

/// A1: a table of header rows only, with room for some of them: page 1 takes as many as fit
/// and page 2 goes on from the next, repeating none.
#[test]
fn a_page_breaks_between_header_rows() {
    let l = lay(&doc(wordcraft_doc::WORD2003_COMPAT_MODE, 38, 12, 12, 2));
    let (one, two) = (rows_on(&l, 0), rows_on(&l, 1));
    assert!(one.first() == Some(&0) && one.len() > 1, "page 1 holds rows {one:?}");
    let last = one.last().copied().unwrap_or(0);
    assert_eq!(two.first(), Some(&(last + 1)), "page 2 holds rows {two:?} after {one:?}");
}

/// A1 in Word 2013 layout (mode 15): the header rows are one unit and the table moves on.
#[test]
fn word_2013_moves_a_table_of_header_rows_on() {
    let l = lay(&doc(wordcraft_doc::COMPAT_MODE_CURRENT, 38, 12, 12, 2));
    assert!(rows_on(&l, 0).is_empty(), "page 1 holds rows {:?}", rows_on(&l, 0));
    assert!(rows_on(&l, 1).contains(&0));
}

/// A4: two header rows with no room for the first body row under them stay alone at the foot
/// of page 1 and repeat on page 2 above it.
#[test]
fn header_rows_stay_alone_at_the_foot_and_repeat() {
    let l = lay(&doc(wordcraft_doc::WORD2003_COMPAT_MODE, 49, 12, 2, 2));
    assert_eq!(rows_on(&l, 0), [0, 1]);
    let two = rows_on(&l, 1);
    assert!([0, 1, 2].iter().all(|r| two.contains(r)), "page 2 holds rows {two:?}");
}

/// A4 read from a Word 97-2003 binary file: the header rows go over with the first body row.
#[test]
fn a_word_97_2003_binary_file_keeps_header_rows_with_the_table() {
    let mut d = doc(wordcraft_doc::WORD2003_COMPAT_MODE, 49, 12, 2, 2);
    d.settings.word97_binary = true;
    let l = lay(&d);
    assert!(rows_on(&l, 0).is_empty(), "page 1 holds rows {:?}", rows_on(&l, 0));
    assert!([0, 1, 2].iter().all(|r| rows_on(&l, 1).contains(r)));
}

/// A7: four one-line header rows with room for two: page 2 goes on from the third with no
/// repeat, since the header block continues there.
#[test]
fn a_page_continuing_the_header_rows_repeats_none() {
    // (Room for two rows and their borders, not three.)
    let l = lay(&doc(wordcraft_doc::WORD2003_COMPAT_MODE, 51, 12, 4, 1));
    assert_eq!(rows_on(&l, 0), [0, 1]);
    let two = rows_on(&l, 1);
    assert_eq!(two.first(), Some(&2), "page 2 holds rows {two:?}");
}

/// A8: once the last header row is placed, later pages repeat the whole header block.
#[test]
fn later_pages_repeat_the_whole_header_block() {
    let l = lay(&doc(wordcraft_doc::WORD2003_COMPAT_MODE, 49, 40, 4, 2));
    assert_eq!(rows_on(&l, 0), [0, 1]);
    let two = rows_on(&l, 1);
    assert!(two.first() == Some(&2) && two.len() > 4, "page 2 holds rows {two:?}");
    let three = rows_on(&l, 2);
    let after = two.last().copied().unwrap_or(0) + 1;
    assert!([0, 1, 2, 3, after].iter().all(|r| three.contains(r)), "page 3 holds rows {three:?} after {two:?}");
}
