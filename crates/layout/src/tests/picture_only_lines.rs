//! Lines holding only inline pictures: under at-least spacing (off the document grid) the
//! paragraph mark's descent is not added below them; a list label goes on the line after an
//! opening page break and sets that line's height; under multiple spacing above single, a page keeps such a line while the pictures themselves
//! fit above the bottom margin. Synthetic documents with the test fonts.
use super::*;

/// At-least spacing off the document grid: a line of only pictures without a list label is as
/// tall as the largest of their extent, the font's height and the spacing, the paragraph mark's
/// descent not added below them; beside text (or a label) the text's descent is. Word for
/// Mac 16.114.4, Georgia 11 pt at least 12 pt: an 80 pt picture alone in its paragraph moves the
/// next line down 80 pt, not 80 pt plus the font's 2.4 pt descent (`cargo xtask word-compare`,
/// probe `picture-atleast-12`).
#[test]
fn a_line_of_only_pictures_takes_no_descent_at_least_spaced() {
    use wordcraft_doc::props::LineSpacing;
    let line_of = |lead: &str, least: f32| {
        let mut d = Document::from_text(lead);
        if let Some(wordcraft_doc::Block::Para(p)) = d.body.get_mut(0).map(std::sync::Arc::make_mut) {
            p.props.line_spacing = Some(LineSpacing::AtLeast(least));
            let at = p.len();
            p.insert_object(at, picture(60.0, 30.0, Default::default()), &Default::default()).unwrap();
        }
        let l = lay(&d);
        let Some(Placed::Lines { para, .. }) = l.pages[0].items.iter().find(|i| matches!(i, Placed::Lines { .. })) else { panic!() };
        (para.lines[0].height, para.lines[0].baseline - para.lines[0].top, para.styles[0].descent)
    };
    for lead in ["", "    "] {
        let (h, base, _) = line_of(lead, 12.0);
        assert!((h - 30.0).abs() < 0.01 && (base - 30.0).abs() < 0.01, "{lead:?}: line {h}, baseline {base}");
        // Spacing taller than the picture: the line takes it, the picture on its bottom.
        let (h, base, _) = line_of(lead, 50.0);
        assert!((h - 50.0).abs() < 0.01 && (base - 50.0).abs() < 0.01, "{lead:?} at least 50: line {h}, baseline {base}");
    }
    let (h, base, desc) = line_of("Text ", 12.0);
    assert!((h - (30.0 + desc)).abs() < 0.01 && (base - 30.0).abs() < 0.01, "with text: line {h}, baseline {base}");
    // Lowered 25 pt, the picture reaches 5 above the baseline and 25 below: 30 pt in all, the
    // font's height (ascent plus its own descent) only a floor.
    let mut d = Document::from_text("");
    if let Some(wordcraft_doc::Block::Para(p)) = d.body.get_mut(0).map(std::sync::Arc::make_mut) {
        p.props.line_spacing = Some(LineSpacing::AtLeast(12.0));
        let props = wordcraft_doc::CharProps { position: Some(-25.0), ..Default::default() };
        p.insert_object(0, picture(60.0, 30.0, Default::default()), &props).unwrap();
    }
    let l = lay(&d);
    let Some(Placed::Lines { para, .. }) = l.pages[0].items.iter().find(|i| matches!(i, Placed::Lines { .. })) else { panic!() };
    assert!((para.lines[0].height - 30.0).abs() < 0.01, "lowered 25 pt: line {}", para.lines[0].height);
}

/// A tall list label makes its line tall enough for it, also on the line after an opening page
/// break, where the label goes.
#[test]
fn a_tall_label_after_an_opening_page_break_sets_its_lines_height() {
    let line_with_label = |opening_break: bool| {
        let text = if opening_break { "Before\n\u{000C}x" } else { "Before\nx" };
        let mut d = Document::from_text(text);
        let id = Arc::make_mut(&mut d.numbering).add_list(wordcraft_doc::ListKind::Numbered);
        Arc::make_mut(&mut d.numbering).abstracts[0].levels[0].chr.size = Some(40.0);
        d.para_mut(StoryRef::Body, &Path::top(1)).unwrap().props.numbering = Some(wordcraft_doc::props::NumRef { num: id, level: 0 });
        let l = lay(&d);
        let para = l
            .pages
            .iter()
            .flat_map(|pg| pg.items.iter())
            .filter_map(|it| if let Placed::Lines { para, .. } = it { Some(para) } else { None })
            .find(|para| para.label.is_some())
            .unwrap();
        para.lines[para.label_line()].height
    };
    let (plain, after_break) = (line_with_label(false), line_with_label(true));
    assert!((plain - after_break).abs() < 0.01, "label line {after_break} after a break, {plain} without");
    // The break's own line, which draws no label, isn't made taller by it.
    let mut d = Document::from_text("Before\n\u{000C}x");
    let id = Arc::make_mut(&mut d.numbering).add_list(wordcraft_doc::ListKind::Numbered);
    Arc::make_mut(&mut d.numbering).abstracts[0].levels[0].chr.size = Some(40.0);
    d.para_mut(StoryRef::Body, &Path::top(1)).unwrap().props.numbering = Some(wordcraft_doc::props::NumRef { num: id, level: 0 });
    let l = lay(&d);
    let para = l
        .pages
        .iter()
        .flat_map(|pg| pg.items.iter())
        .filter_map(|it| if let Placed::Lines { para, .. } = it { Some(para) } else { None })
        .find(|para| para.label.is_some())
        .unwrap();
    assert!(para.lines[0].height < plain - 10.0, "the break's line {} takes the label's height {plain}", para.lines[0].height);
}

#[test]
fn a_page_keeps_a_multiple_spaced_picture_line_while_the_picture_fits() {
    // A paragraph holding only a picture, at 1.15 spacing, as the page's last line: Word keeps it
    // on the page while the picture itself ends above the bottom margin; the font's descent and
    // the spacing's leading below it may run into the margin (measured in Word, compatibility
    // modes 11 and 15, Calibri 11 pt, A4: after one text line, a 698 pt picture stays on page
    // one of a 714.35 pt body and a 699 pt one moves on). Only the picture's own extent counts.
    // Word stops 0.4 pt (mode 11) to 0.7 pt (mode 15) short of the margin, a remainder not
    // modelled here: the picture ending 1 pt above the margin stays in both.
    crate::test_fonts();
    use wordcraft_doc::props::LineSpacing;
    let make = |h: f32| {
        let mut d = Document::from_text("A line of text\n");
        for b in &mut d.body {
            if let wordcraft_doc::Block::Para(p) = Arc::make_mut(b) {
                p.props.line_spacing = Some(LineSpacing::Multiple(1.15));
                p.props.space_after = Some(0.0);
                p.props.space_before = Some(0.0);
            }
        }
        d.insert_object(&Pos::body(1, 0), super::rect_shape(200.0, h, Default::default()), &Default::default()).unwrap();
        lay(&d)
    };
    let bottom = {
        let s = &Document::from_text("").last_section;
        s.page_h - s.margin_bottom
    };
    // Where the picture's line starts: below the text line, whatever the test font's height.
    let control = make(10.0);
    assert_eq!(control.pages.len(), 1);
    let pic_top = control.pages[0]
        .items
        .iter()
        .filter_map(|it| match it {
            Placed::Lines { story: StoryRef::Body, y, para, l0, .. } if para.lines.get(*l0).is_some() => Some(*y),
            _ => None,
        })
        .fold(f32::MIN, f32::max);
    let room = bottom - pic_top;
    assert!(room > 500.0, "{room}");
    let fits = make(room - 1.0);
    assert_eq!(fits.pages.len(), 1, "a picture ending 1 pt above the margin stays on the page ({room})");
    let too_tall = make(room + 0.5);
    assert_eq!(too_tall.pages.len(), 2, "a picture reaching past the margin moves on ({room})");
}
