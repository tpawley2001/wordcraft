//! A line of inline pictures is as tall as its tallest picture, and a picture wider than the line
//! keeps its own height on the line it goes to. Measured in Word 16 (Microsoft 365) on 2026-11-29:
//! Courier New 12 pt, a 468 pt column, single spacing, no paragraph spacing; paragraph 1 holds the
//! pictures (touching), paragraph 2 the word `AFTER`, whose top moves by:
//! - a 40 x 39 and a 400 x 18 pt picture on one line: 21.0 lower than after a 544 x 18 pt picture
//!   alone (39 - 18: the short picture adds nothing to the tall one's line);
//! - a 40 x 39 pt picture then a 480 or a 544 x 18 pt one (wider than the column, so on a line of
//!   its own): the same for both, 39.0 lower than after the 544 pt picture alone.
//!
//! Only differences between paragraphs are compared, so the font's own box cancels out. Synthetic
//! pictures only; no external documents.
use super::*;

const COLUMN: f32 = 468.0;

fn image(w: f32, h: f32) -> InlineObject {
    InlineObject::Image {
        media: "picture".into(),
        w,
        h,
        alt: String::new(),
        float: Default::default(),
        crop: [0.0; 4],
        ole: None,
        fx: Default::default(),
    }
}

/// The top of the paragraph after one holding `pics` (touching, in order).
fn after_top(pics: &[(f32, f32)]) -> f32 {
    crate::test_fonts();
    let courier = CharProps { font: Some("Courier New".into()), size: Some(12.0), ..Default::default() };
    let mut d = Document::from_text("\nAFTER");
    d.last_section.page_w = d.last_section.margin_left + d.last_section.margin_right + COLUMN;
    for (i, b) in d.body.iter_mut().enumerate() {
        let wordcraft_doc::Block::Para(p) = std::sync::Arc::make_mut(b) else { panic!("a paragraph") };
        p.props.space_before = Some(0.0);
        p.props.space_after = Some(0.0);
        p.props.line_spacing = Some(wordcraft_doc::props::LineSpacing::Multiple(1.0));
        p.mark = courier.clone();
        let text = p.text.clone();
        p.runs.clear();
        p.text.clear();
        p.insert_text(0, &text, &courier).unwrap();
        if i == 0 {
            for &(w, h) in pics.iter().rev() {
                p.insert_object(0, image(w, h), &courier).unwrap();
            }
        }
    }
    let l = lay(&d);
    let tops: Vec<f32> = l.pages[0].items.iter().filter_map(|i| if let Placed::Lines { y, .. } = i { Some(*y) } else { None }).collect();
    let [_, after] = tops[..] else { panic!("two paragraphs: {tops:?}") };
    after
}

const TOL: f32 = 0.1;

#[test]
fn a_short_picture_beside_a_tall_one_adds_no_height() {
    let wide = after_top(&[(544.0, 18.0)]);
    let both = after_top(&[(40.0, 39.0), (400.0, 18.0)]);
    assert!((both - wide - 21.0).abs() <= TOL, "{both} - {wide}");
}

#[test]
fn a_picture_wider_than_the_line_keeps_its_height_on_its_own_line() {
    let wide = after_top(&[(544.0, 18.0)]);
    let past_page = after_top(&[(40.0, 39.0), (544.0, 18.0)]);
    let past_column = after_top(&[(40.0, 39.0), (480.0, 18.0)]);
    assert!((past_column - past_page).abs() <= TOL, "{past_column} against {past_page}");
    assert!((past_page - wide - 39.0).abs() <= TOL, "{past_page} - {wide}");
}
