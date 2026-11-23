//! Contextual spacing (`w:contextualSpacing`, ISO/IEC 29500-1 §17.3.1.9) on both sides of a
//! continuous section break in the middle of a page (from #5455), measured by the PR's author
//! against Word's PDFs.
use super::{lay, para_boxes, picture, vertical_rules};
use crate::*;
use wordcraft_doc::Pos;
use wordcraft_doc::props::ParaProps;
/// Contextual spacing reaches across a continuous section break: the first paragraph of a section
/// starting mid-page drops its space before under a paragraph of its style, as in Word (docxide-pdf
/// `continuous-context-frame0-same1-ctx1`; it kept its 12 pt), and keeps it under another style or
/// without contextual spacing. An empty mark closing the section takes no room but is still the
/// paragraph above (as the framed empty marks of `continuous-context-frame1-same{0,1}-ctx1` are).
#[test]
fn contextual_spacing_applies_across_a_continuous_section_break() {
    use wordcraft_doc::props::LineSpacing;
    use wordcraft_doc::section::{SectionProps, SectionStart};
    let gap = |contextual: bool, different_style: bool, empty_mark: bool| {
        let mut d = Document::new();
        for id in ["SpacingA", "SpacingB"] {
            Arc::make_mut(&mut d.styles).upsert(wordcraft_doc::Style { id: id.into(), name: id.into(), ..Default::default() });
        }
        let chr = wordcraft_doc::CharProps { font: Some("Source Sans 3".into()), size: Some(12.0), ..Default::default() };
        let props = ParaProps {
            style: Some("SpacingA".into()),
            space_before: Some(0.0),
            space_after: Some(0.0),
            line_spacing: Some(LineSpacing::Exactly(24.0)),
            ..Default::default()
        };
        let mut a = wordcraft_doc::Paragraph::with_text("Alpha probe", chr.clone());
        a.props = props.clone();
        let mut b = wordcraft_doc::Paragraph::with_text("Beta probe", chr.clone());
        b.props = ParaProps { space_before: Some(12.0), contextual_spacing: Some(contextual), ..props.clone() };
        // The paragraph closing the section has `b`'s style unless `different_style`.
        let closing_style = Some(if different_style { "SpacingB" } else { "SpacingA" }.to_string());
        d.body = if empty_mark {
            let mut mark = wordcraft_doc::Paragraph::with_text("", chr);
            mark.props = ParaProps { style: closing_style, ..props };
            mark.section = Some(Box::new(SectionProps::default()));
            vec![wordcraft_doc::para_block(a), wordcraft_doc::para_block(mark), wordcraft_doc::para_block(b)]
        } else {
            a.props.style = closing_style;
            a.section = Some(Box::new(SectionProps::default()));
            vec![wordcraft_doc::para_block(a), wordcraft_doc::para_block(b)]
        };
        d.last_section.start = SectionStart::Continuous;
        let l = lay(&d);
        let baselines: Vec<_> = l.pages[0]
            .items
            .iter()
            .filter_map(|i| if let Placed::Lines { para, y, .. } = i { para.lines.first().map(|line| y + line.baseline) } else { None })
            .collect();
        // The empty mark's own (blank) line, if any, sits between the two.
        let (Some(first), Some(last)) = (baselines.first(), baselines.last()) else { panic!("no lines") };
        last - first - 24.0
    };
    for empty_mark in [false, true] {
        for (contextual, different, expected) in [(true, false, 0.0), (true, true, 12.0), (false, false, 12.0)] {
            let g = gap(contextual, different, empty_mark);
            assert!(
                (g - expected).abs() < 0.01,
                "empty mark={empty_mark}, contextual={contextual}, different style={different}: gap={g}, expected {expected}"
            );
        }
    }
}

/// A framed empty mark of another style closing a continuous section is still the paragraph
/// above: the same-style paragraph after it keeps its contextual space before (docxide-pdf
/// `continuous-context-frame1-same0-ctx1`, 12 pt kept in Word). Guards the framed path too: a mark
/// that skips the flow as a frame must still become the paragraph above (#2523 with #5455).
#[test]
fn a_framed_closing_mark_of_another_style_keeps_the_space_before_below_it() {
    use wordcraft_doc::props::{LineSpacing, TextFrame};
    use wordcraft_doc::section::{SectionProps, SectionStart};
    // From the first paragraph's baseline to the last's, less one 24 pt line.
    let gap = |contextual: bool| {
        let mut d = Document::new();
        for id in ["SpacingA", "SpacingB"] {
            Arc::make_mut(&mut d.styles).upsert(wordcraft_doc::Style { id: id.into(), name: id.into(), ..Default::default() });
        }
        let chr = wordcraft_doc::CharProps { font: Some("Source Sans 3".into()), size: Some(12.0), ..Default::default() };
        let props = ParaProps {
            style: Some("SpacingA".into()),
            space_before: Some(0.0),
            space_after: Some(0.0),
            line_spacing: Some(LineSpacing::Exactly(24.0)),
            ..Default::default()
        };
        let mut above = wordcraft_doc::Paragraph::with_text("Above marker", chr.clone());
        above.props = props.clone();
        let mut mark = wordcraft_doc::Paragraph::with_text("", chr.clone());
        mark.props = ParaProps {
            style: Some("SpacingB".into()),
            frame: Some(TextFrame {
                w: Some(150.0),
                x: 85.05,
                h_anchor: "text".into(),
                v_anchor: "text".into(),
                wrap: "auto".into(),
                ..Default::default()
            }),
            ..props.clone()
        };
        mark.section = Some(Box::new(SectionProps::default()));
        let mut below = wordcraft_doc::Paragraph::with_text("Below marker", chr);
        below.props = ParaProps { space_before: Some(12.0), contextual_spacing: Some(contextual), ..props };
        d.body = vec![wordcraft_doc::para_block(above), wordcraft_doc::para_block(mark), wordcraft_doc::para_block(below)];
        d.last_section.start = SectionStart::Continuous;
        let l = lay(&d);
        let baseline = |block: u32| {
            l.pages[0].items.iter().find_map(|i| match i {
                Placed::Lines { story: StoryRef::Body, path, para, y, .. } if path.0 == [block] => para.lines.first().map(|line| y + line.baseline),
                _ => None,
            })
        };
        let (Some(first), Some(last)) = (baseline(0), baseline(2)) else { panic!("no lines") };
        last - first - 24.0
    };
    let (with, without) = (gap(true), gap(false));
    assert!((with - without).abs() < 0.01, "contextual spacing dropped the space before: {with} with it, {without} without");
    assert!(without >= 12.0 - 0.01, "the 12 pt space before is kept: gap {without}");
}

/// A float anchored to the first paragraph of a continuous section follows the paragraph up when
/// the space after above it comes off (contextual spacing across the break), whether or not text
/// wraps around it: it sat that space below its paragraph when nothing wrapped.
#[test]
fn a_paragraph_float_follows_its_paragraph_up_a_continuous_section_break() {
    use wordcraft_doc::para::{Anchor, Float, Wrap};
    use wordcraft_doc::props::LineSpacing;
    use wordcraft_doc::section::{SectionProps, SectionStart};
    for wrap in [Wrap::InFrontOfText, Wrap::BehindText, Wrap::Square] {
        let mut d = Document::new();
        Arc::make_mut(&mut d.styles).upsert(wordcraft_doc::Style { id: "SpacingA".into(), name: "SpacingA".into(), ..Default::default() });
        let chr = wordcraft_doc::CharProps { font: Some("Source Sans 3".into()), size: Some(12.0), ..Default::default() };
        let props = ParaProps {
            style: Some("SpacingA".into()),
            space_before: Some(0.0),
            space_after: Some(10.0),
            contextual_spacing: Some(true),
            line_spacing: Some(LineSpacing::Exactly(24.0)),
            ..Default::default()
        };
        let mut above = wordcraft_doc::Paragraph::with_text("Above", chr.clone());
        above.props = props.clone();
        above.section = Some(Box::new(SectionProps::default()));
        let mut below = wordcraft_doc::Paragraph::with_text("Below", chr);
        below.props = ParaProps { space_before: Some(12.0), ..props };
        d.body = vec![wordcraft_doc::para_block(above), wordcraft_doc::para_block(below)];
        d.last_section.start = SectionStart::Continuous;
        let float = Float { wrap, h_rel: Anchor::Column, v_rel: Anchor::Paragraph, ..Default::default() };
        d.insert_object(&Pos::body(1, 0), picture(20.0, 20.0, float), &Default::default()).unwrap();
        let l = lay(&d);
        let items = &l.pages[0].items;
        let text = items.iter().find_map(|i| match i {
            Placed::Lines { path, y, .. } if path.0 == [1] => Some(*y),
            _ => None,
        });
        let shape = items.iter().find_map(|i| match i {
            Placed::Shape { rect, .. } => Some(rect.y),
            _ => None,
        });
        let (Some(text), Some(shape)) = (text, shape) else { panic!("{wrap:?}: no paragraph or shape") };
        // Both spaces dropped: the paragraph, and its float, start right under the one above.
        assert!((text - 96.0).abs() < 0.01, "{wrap:?}: paragraph at {text}");
        assert!((shape - text).abs() < 0.01, "{wrap:?}: shape at {shape}, paragraph at {text}");
    }
}

/// Paragraphs of style `SpacingA` (exactly 24 pt lines), each `(space before, space after,
/// contextual spacing, section it closes, lines)`, then laid out: each one's first piece's (page,
/// x, top, bottom).
fn spaced_section_boxes(paras: &[(f32, f32, bool, Option<wordcraft_doc::section::SectionProps>, usize)]) -> (DocLayout, Vec<(usize, f32, f32, f32)>) {
    use wordcraft_doc::props::LineSpacing;
    let mut d = Document::new();
    Arc::make_mut(&mut d.styles).upsert(wordcraft_doc::Style { id: "SpacingA".into(), name: "SpacingA".into(), ..Default::default() });
    let chr = wordcraft_doc::CharProps { font: Some("Source Sans 3".into()), size: Some(12.0), ..Default::default() };
    d.body = paras
        .iter()
        .enumerate()
        .map(|(i, (before, after, contextual, section, lines))| {
            let text = vec![format!("Probe {i}"); *lines].join("\n");
            let mut p = wordcraft_doc::Paragraph::with_text(&text, chr.clone());
            p.props = ParaProps {
                style: Some("SpacingA".into()),
                space_before: Some(*before),
                space_after: Some(*after),
                contextual_spacing: Some(*contextual),
                line_spacing: Some(LineSpacing::Exactly(24.0)),
                // (Columns split where they are full, not where widow control puts the split.)
                widow_control: Some(false),
                ..Default::default()
            };
            p.section = section.clone().map(Box::new);
            wordcraft_doc::para_block(p)
        })
        .collect();
    d.last_section.start = wordcraft_doc::section::SectionStart::Continuous;
    let l = lay(&d);
    let boxes = para_boxes(&l);
    (l, boxes)
}

/// The paragraph closing a section before a continuous one drops its own space after above a
/// same-style paragraph when it asks for contextual spacing (docxide-pdf
/// `continuous-context-after-same1-ctx1`), and the new section's columns and the line between
/// them start that much higher; under a section whose last column is shorter than another, the
/// next section's text stays below the tallest one, whatever the spacing.
#[test]
fn contextual_space_after_comes_off_at_a_continuous_section_top() {
    use wordcraft_doc::section::SectionProps;
    let mut two = SectionProps { start: wordcraft_doc::section::SectionStart::Continuous, ..Default::default() };
    two.columns.count = 2;
    two.columns.separator = true;
    // Its own space after drops: the next line right below.
    let (_, boxes) = spaced_section_boxes(&[(0.0, 12.0, true, Some(SectionProps::default()), 1), (0.0, 0.0, false, None, 1)]);
    assert!((boxes[1].2 - boxes[0].3).abs() < 0.01, "no gap: {boxes:?}");

    // The next section in two columns with a line between: the line starts with its text.
    let (l, boxes) = spaced_section_boxes(&[
        (0.0, 12.0, true, Some(SectionProps::default()), 1),
        (0.0, 0.0, false, None, 1),
        (0.0, 0.0, false, None, 1),
        (0.0, 0.0, false, Some(two.clone()), 1),
        (0.0, 0.0, false, None, 1),
    ]);
    assert!((boxes[1].2 - boxes[0].3).abs() < 0.01, "no gap above the columns: {boxes:?}");
    let rules = vertical_rules(&l, 0);
    let [(_, top, _)] = rules[..] else { panic!("one line between the columns: {rules:?}") };
    assert!((top - boxes[1].2).abs() < 0.01, "the line from the columns' text, {top}: {boxes:?}");

    // A four-line paragraph balanced in two columns under a closing paragraph whose contextual
    // space after came off: two lines in each, the columns as high as the top they start at says.
    let (l, boxes) = spaced_section_boxes(&[
        (0.0, 24.0, true, Some(SectionProps::default()), 1),
        (0.0, 0.0, false, Some(two.clone()), 4),
        (0.0, 0.0, false, None, 1),
    ]);
    let pieces: Vec<(f32, f32, usize)> = l.pages[0]
        .items
        .iter()
        .filter_map(|i| match i {
            Placed::Lines { path, x, y, l0, l1, .. } if path.0[..] == [1] => Some((*x, *y, l1 - l0)),
            _ => None,
        })
        .collect();
    let [(x0, y0, 2), (x1, y1, 2)] = pieces[..] else { panic!("two lines in each column: {pieces:?}") };
    assert!(x1 > x0 + 100.0 && (y0 - boxes[0].3).abs() < 0.01 && (y1 - y0).abs() < 0.01, "both from the new top: {pieces:?} {boxes:?}");

    // Three lines balanced in two columns, the last (shorter) one closing with contextual space
    // after, as long as or shorter than the gap to the tallest column's bottom: the next same-style
    // paragraph doesn't go up into the first column's last line.
    for after in [10.0, 24.0] {
        let (_, boxes) = spaced_section_boxes(&[
            (0.0, 0.0, false, None, 1),
            (0.0, 0.0, false, None, 1),
            (0.0, after, true, Some(two.clone()), 1),
            (0.0, 0.0, true, None, 1),
        ]);
        let tallest = boxes[..3].iter().map(|b| b.3).fold(0.0f32, f32::max);
        assert!(boxes[2].3 + 0.01 < tallest, "after {after}: the last column is the shorter one: {boxes:?}");
        assert!(boxes[3].2 + 0.01 >= tallest, "after {after}: below the tallest column: {boxes:?}");
    }
}
