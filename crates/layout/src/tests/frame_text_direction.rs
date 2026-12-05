//! A paragraph's text direction (`w:pPr/w:textDirection`, ECMA-376 §17.3.1.41) turns its text
//! only in a text frame (`w:framePr`; MS-OI29500 2.1.63): `tbRl` lines run top to bottom and stack
//! from the frame's right edge, `btLr` lines run bottom to top and stack from its left edge. The
//! frame keeps its place and size; its height is the line length. Outside a frame the paragraph
//! stays horizontal.
//!
//! Measured in Word (Microsoft 365, its PDF export): a 142.55 x 162.05 pt frame at 90.8 pt from
//! the page's left holding 34 words of 11 pt text in `tbRl` shows seven lines, the first along the
//! frame's right inner edge, each 15.85 pt (one line) left of the one before, every one starting
//! at the frame's inner top. Calibri isn't among the test fonts, so the lines are checked against
//! the paragraph's own line pitch rather than Word's line breaks.

use super::*;
use wordcraft_doc::props::{ParagraphTextDirection, TextFrame};

const TEXT: &str = "tbRl  Lorem ipsum dolor sit amet, consectetuer adipiscing elit. Maecenas porttitor congue massa. Fusce \
                    posuere, magna sed pulvinar ultricies, purus lectus malesuada libero, sit amet commodo magna eros quis urna. 着物";

/// The frame of the fixture: 2851 x 3241 twips, 1816 twips from the page's left, 299 twips below
/// the paragraph's place in the text.
fn frame() -> TextFrame {
    TextFrame {
        w: Some(142.55),
        h: Some(162.05),
        x: 90.8,
        y: 14.95,
        h_space: 9.0,
        h_anchor: "page".into(),
        v_anchor: "text".into(),
        wrap: "around".into(),
        ..Default::default()
    }
}

/// Letter, 1-inch margins, 11 pt text with 10 pt after; a plain paragraph, then the framed one
/// (with single 0.75 pt borders) running `dir`, framed or not.
fn fixture(dir: ParagraphTextDirection, framed: bool) -> Document {
    let line = Border { style: BorderStyle::Single, width: 0.75, color: None, space: 1.0 };
    let mut d = Document::new();
    (d.last_section.page_w, d.last_section.page_h) = (612.0, 792.0);
    (d.last_section.margin_left, d.last_section.margin_right, d.last_section.margin_top, d.last_section.margin_bottom) = (72.0, 72.0, 72.0, 72.0);
    let chars = wordcraft_doc::props::CharProps { size: Some(11.0), ..Default::default() };
    let para = |text: &str| {
        let mut p = wordcraft_doc::Paragraph::with_text(text, chars.clone());
        p.props.space_after = Some(10.0);
        p.props.line_spacing = Some(wordcraft_doc::props::LineSpacing::Multiple(1.15));
        p
    };
    let mut p = para(TEXT);
    p.props.text_direction = Some(dir);
    if framed {
        p.props.frame = Some(frame());
        p.props.borders = Some(Borders { top: Some(line), left: Some(line), bottom: Some(line), right: Some(line), ..Default::default() });
    }
    d.body = vec![wordcraft_doc::para_block(para("Paragraph Text Flow Direction requires a FRAME:")), wordcraft_doc::para_block(p)];
    d
}

/// The framed paragraph's laid-out lines and where they are drawn from.
fn framed_lines(l: &DocLayout) -> (std::sync::Arc<ParaLayout>, TextDirection) {
    for it in &l.pages[0].items {
        if let Placed::Lines { para, path, turn, .. } = it
            && path.0 == [1]
        {
            return (para.clone(), *turn);
        }
    }
    panic!("the framed paragraph is laid out");
}

/// Each line's band across (page x from, to) and where its first character starts along it.
fn line_marks(l: &DocLayout, para: &ParaLayout) -> Vec<(f32, f32, f32)> {
    para.lines
        .iter()
        .map(|line| {
            let c = l.caret(&Pos::body(1, line.start)).unwrap();
            (c.x, c.x + c.width, c.top)
        })
        .collect()
}

#[test]
fn top_to_bottom_frame_text_stacks_lines_from_the_right() {
    crate::test_fonts();
    let d = fixture(ParagraphTextDirection::TbRl, true);
    let l = lay(&d);
    let (para, turn) = framed_lines(&l);
    assert_eq!(turn, TextDirection::Down, "the frame's lines are turned clockwise");
    assert!(para.lines.len() >= 5, "the 34 words wrap at the frame's 162 pt height: {} lines", para.lines.len());
    let marks = line_marks(&l, &para);
    let fr = frame();
    let right = fr.x + 142.55;
    let pitch = para.lines[1].top - para.lines[0].top;
    // The first line lies along the frame's right edge (inside its top border band), the others
    // one line pitch to the left of the one before.
    let (_, first_right, first_top) = marks[0];
    assert!(first_right <= right + 0.5 && first_right > right - pitch, "the first line at the right edge: {first_right} vs {right}");
    for w in marks.windows(2) {
        assert!(((w[0].0 - w[1].0) - pitch).abs() < 0.5, "a line's pitch apart: {:?}", w);
    }
    // Every line starts at the frame's top, and the text stays inside the frame across and down.
    let anchor = l.caret(&Pos::body(0, 0)).unwrap();
    for &(left, _, top) in &marks {
        assert!((top - first_top).abs() < 0.5, "lines start together: {top} vs {first_top}");
        assert!(left >= fr.x - 0.5, "inside the frame: {left}");
    }
    assert!(first_top > anchor.top + 10.0, "below the anchor paragraph's line: {first_top}");
    let end = l.caret(&Pos::body(1, d.para(StoryRef::Body, &Path::top(1)).unwrap().len())).unwrap();
    assert!(end.top <= first_top + 162.05 + 0.5, "the text runs no farther than the frame's height: {} vs {first_top}", end.top);
    // The anchor paragraph stays horizontal at the top margin.
    assert!((anchor.top - 72.0).abs() < 1.0 && (anchor.x - 72.0).abs() < 1.0, "{anchor:?}");
}

#[test]
fn bottom_to_top_frame_text_stacks_lines_from_the_left() {
    crate::test_fonts();
    let l = lay(&fixture(ParagraphTextDirection::BtLr, true));
    let (para, turn) = framed_lines(&l);
    assert_eq!(turn, TextDirection::Up, "the frame's lines are turned counter-clockwise");
    let marks = line_marks(&l, &para);
    let up = lay(&fixture(ParagraphTextDirection::TbRl, true));
    let (down_para, _) = framed_lines(&up);
    let down = line_marks(&up, &down_para);
    let fr = frame();
    let pitch = para.lines[1].top - para.lines[0].top;
    let (first_left, _, first_bottom) = marks[0];
    assert!(first_left >= fr.x - 0.5 && first_left < fr.x + pitch, "the first line at the left edge: {first_left} vs {}", fr.x);
    for w in marks.windows(2) {
        assert!(((w[1].0 - w[0].0) - pitch).abs() < 0.5, "stacking rightwards a line apart: {:?}", w);
        assert!((w[1].2 - w[0].2).abs() < 0.5, "starting together");
    }
    // The lines start at the frame's bottom: one frame height below where `tbRl` lines start.
    assert!((first_bottom - down[0].2 - 162.05).abs() < 1.0, "from the frame's bottom: {first_bottom} vs {}", down[0].2);
}

/// Outside a text frame Word ignores a paragraph's text direction.
#[test]
fn text_direction_outside_a_frame_stays_horizontal() {
    crate::test_fonts();
    let turned = lay(&fixture(ParagraphTextDirection::TbRl, false));
    let mut plain = fixture(ParagraphTextDirection::TbRl, false);
    if let Some(wordcraft_doc::Block::Para(p)) = plain.body.get_mut(1).map(std::sync::Arc::make_mut) {
        p.props.text_direction = None;
    }
    let plain = lay(&plain);
    let (a, turn) = framed_lines(&turned);
    let (b, _) = framed_lines(&plain);
    assert_eq!(turn, TextDirection::Horizontal);
    assert_eq!(line_marks(&turned, &a), line_marks(&plain, &b), "laid out as without the direction");
}

/// The screen and the PDF (both drawn from the display list) draw the frame's lines turned, the
/// way a turned table cell's are, with the East Asian characters standing upright.
#[test]
fn turned_frame_text_is_drawn_turned() {
    crate::test_fonts();
    let d = fixture(ParagraphTextDirection::TbRl, true);
    let l = lay(&d);
    let draws = display::page_display(&d, &l.pages[0], &Default::default());
    let turned: Vec<_> =
        draws.iter().filter_map(|x| if let display::Draw::Turned { turn, items, .. } = x { Some((*turn, items)) } else { None }).collect();
    assert!(!turned.is_empty() && turned.iter().all(|(t, _)| *t == TextDirection::Down), "drawn turned");
    let upright = turned
        .iter()
        .flat_map(|(_, items)| items.iter())
        .filter(|x| matches!(x, display::Draw::Rotated { items, .. } if items.iter().any(|i| matches!(i, display::Draw::Glyphs { text, .. } if text.contains('着') || text.contains('物')))))
        .count();
    assert!(upright >= 1, "the East Asian characters stand upright");
}

/// A click on a turned line of the frame puts the caret in that line.
#[test]
fn a_click_on_a_turned_frame_line_finds_it() {
    crate::test_fonts();
    let l = lay(&fixture(ParagraphTextDirection::TbRl, true));
    let (para, _) = framed_lines(&l);
    let off = para.lines[1].start + 2;
    let c = l.caret(&Pos::body(1, off)).unwrap();
    let hit = l.hit(c.page, c.x + c.width / 2.0, c.top + 0.2, StoryRef::Body).unwrap();
    assert_eq!((hit.path, hit.off), (Path::top(1), off));
}
