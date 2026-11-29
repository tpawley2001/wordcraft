//! A floating object's anchor (a top-and-bottom text box) right before or between touching inline
//! pictures takes no part in their run: it neither moves down with them nor parts them. Measured
//! in Word 16 (Microsoft 365) on 2026-11-29 on a 468 pt column with a top-and-bottom box anchored
//! at the paragraph start, a 40 x 39 pt and a 544 x 18 pt picture: the anchor stays on the
//! paragraph's first line with the first picture, and the second (wider than the line) goes to
//! the next line, exactly as without the box. Synthetic shapes only.
use super::picture_glue::{laid_out, lines_of};
use super::*;
use wordcraft_doc::para::{Anchor, Float, Wrap};

const COLUMN: f32 = 468.0;

fn anchor() -> InlineObject {
    picture(453.0, 30.0, Float { wrap: Wrap::TopAndBottom, h_rel: Anchor::Column, v_rel: Anchor::Paragraph, x: 31.6, y: 7.2, ..Default::default() })
}

fn inline(w: f32, h: f32) -> InlineObject {
    picture(w, h, Default::default())
}

#[test]
fn an_anchor_before_a_run_wider_than_the_line_stays_with_its_first_picture() {
    let got = lines_of("", &[(0, anchor()), (0, inline(40.0, 39.0)), (0, inline(544.0, 18.0))], Some(COLUMN));
    assert_eq!(got, ["OO", "O"], "{got:?}");
}

#[test]
fn the_anchor_adds_no_line_before_a_run_wider_than_the_line() {
    // The paragraph is as tall with the box's anchor as without it (r1 against q-style A B).
    let with = laid_out("", &[(0, anchor()), (0, inline(40.0, 39.0)), (0, inline(544.0, 18.0))], Some(COLUMN));
    let without = laid_out("", &[(0, inline(40.0, 39.0)), (0, inline(544.0, 18.0))], Some(COLUMN));
    assert_eq!(with.lines.len(), without.lines.len());
    let height = |p: &para::ParaLayout| p.lines.iter().map(|l| l.height).sum::<f32>();
    assert!((height(&with) - height(&without)).abs() < 0.5, "{} vs {}", height(&with), height(&without));
}

#[test]
fn an_anchor_before_a_run_that_fits_shares_its_line() {
    let got = lines_of("", &[(0, anchor()), (0, inline(40.0, 39.0)), (0, inline(400.0, 18.0))], Some(COLUMN));
    assert_eq!(got, ["OOO"], "{got:?}");
}

#[test]
fn an_anchor_between_touching_pictures_does_not_part_them() {
    // A 150 pt picture and a space, then A, the anchor and B touching: A would fit on line 1 but
    // the run moves down whole, the anchor with it.
    let objects = [(0, inline(150.0, 20.0)), (1, inline(30.0, 20.0)), (1, anchor()), (1, inline(30.0, 20.0))];
    let got = lines_of(" ", &objects, Some(200.0));
    assert_eq!(got, ["O_", "OOO"], "{got:?}");
}

#[test]
fn an_anchor_between_touching_pictures_that_fit_keeps_one_line() {
    let got = lines_of("", &[(0, inline(40.0, 39.0)), (0, anchor()), (0, inline(400.0, 18.0))], Some(COLUMN));
    assert_eq!(got, ["OOO"], "{got:?}");
}

#[test]
fn the_first_picture_adds_only_its_own_line_after_the_anchor() {
    // Word: the paragraph after `box A B` starts 39.0 pt (A's height) lower than after `box B`, not
    // a further text line lower. The test shapes' outline pads each line alike, so the difference
    // is the height of A's line alone.
    let height = |objects: &[(usize, InlineObject)]| laid_out("", objects, Some(COLUMN)).lines.iter().map(|l| l.height).sum::<f32>();
    let r1 = height(&[(0, anchor()), (0, inline(40.0, 39.0)), (0, inline(544.0, 18.0))]);
    let r3 = height(&[(0, anchor()), (0, inline(544.0, 18.0))]);
    let a = height(&[(0, inline(40.0, 39.0))]);
    assert!((r1 - r3 - a).abs() <= 0.5, "{r1} - {r3} against {a}");
}
