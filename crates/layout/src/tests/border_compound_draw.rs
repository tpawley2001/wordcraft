//! Compound, triple and 3-D paragraph borders are drawn as Word draws them: one solid line per line
//! of the border's stack, in its shade, and the paragraph after one starts below its whole band
//! (Word: a thin-thick large gap 3 pt bottom border is 1.5 pt, a 3 pt gap and 0.75 pt, 5.25 pt).

use super::lay;
use crate::display::{self, Draw};
use crate::{Document, Placed};
use wordcraft_doc::props::{Border, BorderStyle, Borders, LineSpacing, Rgb};
use wordcraft_doc::{CharProps, Paragraph, para_block};

fn para(text: &str, borders: Option<Borders>) -> Paragraph {
    let mut p = Paragraph::with_text(text, CharProps { font: Some("Times New Roman".into()), size: Some(10.0), ..Default::default() });
    p.props.space_before = Some(0.0);
    p.props.space_after = Some(0.0);
    p.props.line_spacing = Some(LineSpacing::Multiple(1.0));
    p.props.borders = borders;
    p
}

fn border(style: BorderStyle, width: f32) -> Border {
    Border { style, width, color: None, space: 0.0 }
}

fn doc(first: Option<Borders>) -> Document {
    crate::test_fonts();
    let mut d = Document::new();
    d.body = vec![para_block(para("First", first)), para_block(para("Second", None))];
    d
}

/// The lines drawn on page 0: `(x0, y0, x1, y1, width, colour)`.
fn lines(d: &Document) -> Vec<(f32, f32, f32, f32, f32, Rgb)> {
    let l = lay(d);
    display::page_display(d, &l.pages[0], &display::DisplayOptions::default())
        .iter()
        .filter_map(|it| match it {
            Draw::Line { x0, y0, x1, y1, width, color, stroke: display::Stroke::Solid, .. } => Some((*x0, *y0, *x1, *y1, *width, *color)),
            _ => None,
        })
        .collect()
}

/// The text tops of the body's paragraphs on page 0.
fn text_tops(d: &Document) -> Vec<f32> {
    lay(d).pages[0].items.iter().filter_map(|it| if let Placed::Lines { y, .. } = it { Some(*y) } else { None }).collect()
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

#[test]
fn thin_thick_large_gap_draws_two_lines_thick_above() {
    let b = Borders { bottom: Some(border(BorderStyle::ThinThickLargeGap, 3.0)), ..Default::default() };
    let mut h: Vec<_> = lines(&doc(Some(b))).into_iter().filter(|l| close(l.1, l.3) && (l.2 - l.0).abs() > 1.0).collect();
    assert_eq!(h.len(), 2, "two horizontal lines: {h:?}");
    h.sort_by(|a, b| a.1.total_cmp(&b.1));
    let (upper, lower) = (h[0], h[1]);
    assert!(close(upper.4, 1.5) && close(lower.4, 0.75), "1.5 pt above 0.75 pt: {h:?}");
    let gap = (lower.1 - lower.4 / 2.0) - (upper.1 + upper.4 / 2.0);
    assert!(close(gap, 3.0), "3 pt between them, edge to edge: {gap}");
    assert!(close(upper.0, lower.0) && close(upper.2, lower.2), "both span the paragraph: {h:?}");
}

#[test]
fn emboss_box_is_light_outside_top_left_and_dark_outside_bottom_right() {
    let b = Borders::box_(border(BorderStyle::ThreeDEmboss, 3.0));
    let d = doc(Some(b));
    let all = lines(&d);
    let top = text_tops(&d)[0];
    let (light, mid, dark) = (Rgb(192, 192, 192), Rgb(96, 96, 96), Rgb(0, 0, 0));
    let h: Vec<_> = all.iter().filter(|l| close(l.1, l.3) && (l.2 - l.0).abs() > 10.0).collect();
    let v: Vec<_> = all.iter().filter(|l| close(l.0, l.2) && (l.3 - l.1).abs() > 5.0).collect();
    let mid_x = h.iter().map(|l| (l.0 + l.2) / 2.0).sum::<f32>() / h.len().max(1) as f32;
    let sides = [
        h.iter().filter(|l| l.1 < top).map(|l| (l.1, l.5)).collect::<Vec<_>>(),
        h.iter().filter(|l| l.1 > top).map(|l| (l.1, l.5)).collect(),
        v.iter().filter(|l| l.0 < mid_x).map(|l| (l.0, l.5)).collect(),
        v.iter().filter(|l| l.0 > mid_x).map(|l| (l.0, l.5)).collect(),
    ];
    for (name, mut side) in ["top", "bottom", "left", "right"].into_iter().zip(sides) {
        side.sort_by(|a, b| a.0.total_cmp(&b.0));
        let colours: Vec<Rgb> = side.iter().map(|s| s.1).collect();
        assert_eq!(colours, vec![light, mid, dark], "{name}: light at the top/left, dark at the bottom/right: {side:?}");
    }
}

#[test]
fn emboss_box_corners_meet_line_by_line() {
    // The outer (light) top line runs out to the outer edge of the left line; the left line
    // runs up to the top line's outer edge: no gap at the corner.
    let d = doc(Some(Borders::box_(border(BorderStyle::ThreeDEmboss, 3.0))));
    let all = lines(&d);
    let light = Rgb(192, 192, 192);
    let top_light = all.iter().filter(|l| close(l.1, l.3) && l.5 == light).min_by(|a, b| a.1.total_cmp(&b.1)).copied();
    let left_light = all.iter().filter(|l| close(l.0, l.2) && l.5 == light).min_by(|a, b| a.0.total_cmp(&b.0)).copied();
    let (Some(t), Some(l)) = (top_light, left_light) else { panic!("light top and left lines: {all:?}") };
    assert!(close(t.0, l.0 - l.4 / 2.0), "the top line reaches the left line's outer edge: {t:?} {l:?}");
    assert!(close(l.1, t.1 - t.4 / 2.0), "the left line reaches the top line's outer edge: {t:?} {l:?}");
}

#[test]
fn the_next_paragraph_starts_below_the_whole_band() {
    let drop = |b: Border| {
        let plain = text_tops(&doc(None));
        let ruled = text_tops(&doc(Some(Borders { bottom: Some(b), ..Default::default() })));
        (ruled[1] - ruled[0]) - (plain[1] - plain[0])
    };
    let large = drop(border(BorderStyle::ThinThickLargeGap, 3.0));
    assert!(close(large, 5.25), "thin-thick large gap 3 pt: {large}");
    let triple = drop(border(BorderStyle::Triple, 1.0));
    assert!(close(triple, 5.0), "triple 1 pt: {triple}");
}
