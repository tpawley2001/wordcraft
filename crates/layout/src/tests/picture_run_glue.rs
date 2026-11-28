//! Word never breaks a line between touching inline pictures (no space between them), whatever comes
//! after the run: text, a space or the end of the paragraph. Only a run wider than the whole line is
//! broken, at the last picture that still fits. Measured in Word 16 (Microsoft 365) on 2026-11-28 with
//! 100 x 40 pt pictures after 288 pt of text in a 468 pt column. Synthetic shapes only.
use super::picture_glue::lines;

#[test]
fn touching_pictures_at_the_paragraph_end_move_down_together() {
    // A 150 pt picture, a space, then two touching 30 pt pictures ending the paragraph, in a 200 pt
    // column: the first 30 pt picture would fit on line 1, but Word moves both down together.
    let got = lines(" ", &[(0, 150.0, 20.0), (1, 30.0, 20.0), (1, 30.0, 20.0)], Some(200.0));
    assert_eq!(got, ["O_", "OO"], "{got:?}");
}

#[test]
fn touching_pictures_before_a_space_move_down_together() {
    // The same run followed by a space and a word.
    let got = lines("  Word", &[(0, 150.0, 20.0), (1, 30.0, 20.0), (1, 30.0, 20.0)], Some(200.0));
    assert_eq!(got, ["O_", "OO_TTTT"], "{got:?}");
}

#[test]
fn a_run_wider_than_the_line_breaks_at_the_last_picture_that_fits() {
    // Four touching 60 pt pictures (240 pt) after a 150 pt picture and a space: the run goes to a new
    // line, and as it is wider than the 200 pt line it breaks after the third picture (180 pt).
    let got = lines(" ", &[(0, 150.0, 20.0), (1, 60.0, 20.0), (1, 60.0, 20.0), (1, 60.0, 20.0), (1, 60.0, 20.0)], Some(200.0));
    assert_eq!(got, ["O_", "OOO", "O"], "{got:?}");
}

#[test]
fn a_space_between_pictures_still_lets_them_split() {
    let got = lines("  ", &[(0, 150.0, 20.0), (1, 30.0, 20.0), (2, 30.0, 20.0)], Some(200.0));
    assert_eq!(got, ["O_O_", "O"], "{got:?}");
}
