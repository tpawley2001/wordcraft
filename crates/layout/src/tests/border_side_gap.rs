//! A paragraph's left and right borders lie 1.5 pt further from the text than their distance:
//! Microsoft 365 Word draws each side line with its inner edge `distance + 1.5 pt` from the text
//! edge, whatever the line's width or distance, in RTF and in DOCX compatibility modes 14 and 15
//! (synthetic probes, Nov 2026: widths 0.5, 2.25 and 4.5 pt, distances 0, 4 and 10 pt).

use super::lay;
use crate::{Document, Placed};
use wordcraft_doc::props::{Border, Borders};
use wordcraft_doc::{Path, StoryRef};

/// Word's gap between a side border's inner edge and the text edge, beyond the border's distance.
const WORD_EXTRA: f32 = 1.5;

/// (left line centre, right line centre, text left edge, text right edge) for one bordered paragraph.
fn sides(width: f32, space: f32) -> (f32, f32, f32, f32) {
    crate::test_fonts();
    let side = Some(Border { space, ..Border::single(width) });
    let mut d = Document::from_text("Alpha line text.");
    let p = d.para_mut(StoryRef::Body, &Path::top(0)).unwrap();
    p.props.borders = Some(Borders { left: side, right: side, ..Borders::default() });
    let l = lay(&d);
    let items = &l.pages[0].items;
    let (text, end) =
        items.iter().find_map(|i| if let Placed::Lines { x, para, .. } = i { para.lines.first().map(|l| (*x, *x + l.right)) } else { None }).unwrap();
    let mut xs: Vec<f32> = items.iter().filter_map(|i| if let Placed::Rule { x0, x1, .. } = i { (x0 == x1).then_some(*x0) } else { None }).collect();
    xs.sort_by(f32::total_cmp);
    assert_eq!(xs.len(), 2, "two side lines: {xs:?}");
    (xs[0], xs[1], text, end)
}

#[test]
fn side_borders_sit_their_distance_plus_one_and_a_half_points_from_the_text() {
    for width in [0.5, 2.25, 4.5] {
        for space in [0.0, 4.0, 10.0] {
            let (left, right, text, end) = sides(width, space);
            let left_inner = left + width / 2.0;
            let right_inner = right - width / 2.0;
            assert!(
                (text - left_inner - (space + WORD_EXTRA)).abs() < 0.05,
                "width {width} distance {space}: left gap {}, Word {}",
                text - left_inner,
                space + WORD_EXTRA
            );
            assert!(
                (right_inner - end - (space + WORD_EXTRA)).abs() < 0.05,
                "width {width} distance {space}: right gap {}, Word {}",
                right_inner - end,
                space + WORD_EXTRA
            );
        }
    }
}
