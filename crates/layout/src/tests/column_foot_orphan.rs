//! Widow/orphan control at the foot of a column with no floating object involved: a paragraph whose
//! first line alone would fit at the foot moves on whole to the next column, as in Word. Guards the
//! narrow exception for a first line kept above its own top-and-bottom object
//! (`top_bottom_anchor_split`) from reaching ordinary orphans.

use super::*;
use wordcraft_doc::para_block;
use wordcraft_doc::section::Columns;

const PARAS: usize = 200;

fn chr() -> CharProps {
    CharProps { font: Some("Times New Roman".into()), size: Some(10.0), ..Default::default() }
}

fn para(text: &str, widow_control: bool) -> Paragraph {
    let mut p = Paragraph::with_text(text, chr());
    p.props.space_before = Some(0.0);
    p.props.space_after = Some(0.0);
    p.props.widow_control = Some(widow_control);
    p.mark = chr();
    p
}

fn doc() -> Document {
    let mut d = Document::new();
    d.settings.compat_mode = 11;
    d.body = (0..PARAS).map(|i| para(&format!("Line {i} of text"), false)).map(para_block).collect();
    d.last_section = SectionProps { columns: Columns { count: 2, space: 14.4, ..Columns::default() }, ..SectionProps::default() };
    d
}

/// (page, x, top) of line `line` of body paragraph `block`.
fn line_at(l: &DocLayout, block: usize, line: usize) -> Option<(usize, f32, f32)> {
    l.pages.iter().enumerate().find_map(|(pi, pg)| {
        pg.items.iter().find_map(|it| match it {
            Placed::Lines { story: StoryRef::Body, path, l0, l1, y, x, .. } if path.0 == [block as u32] && *l0 <= line && line < *l1 => {
                Some((pi, *x, *y))
            }
            _ => None,
        })
    })
}

#[test]
fn a_lone_first_line_at_a_plain_column_foot_still_moves_to_the_next_column() {
    crate::test_fonts();
    let l = lay(&doc());
    let col1_x = line_at(&l, 0, 0).map(|(_, x, _)| x).expect("first line laid out");
    let in_col1 = |l: &DocLayout, i: usize| line_at(l, i, 0).is_some_and(|(p, x, _)| p == 0 && (x - col1_x).abs() < 1.0);
    let last = (0..PARAS).take_while(|&i| in_col1(&l, i)).last().expect("column 1 holds lines");

    // The last paragraph of column 1 becomes a long one: only its first line fits there.
    let long = |widow_control| {
        let mut d = doc();
        d.body[last] = para_block(para(&"several words of running text ".repeat(12), widow_control));
        lay(&d)
    };
    let off = long(false);
    assert!(in_col1(&off, last), "without widow control the first line stays at the foot of column 1");
    let on = long(true);
    let (p, x, _) = line_at(&on, last, 0).expect("the paragraph is laid out");
    assert!(p == 0 && x > col1_x + 100.0, "with widow control the lone first line moves to column 2 (page {p}, x {x})");
    assert!(!in_col1(&on, last) && in_col1(&on, last - 1), "column 1 ends one paragraph earlier");
}
