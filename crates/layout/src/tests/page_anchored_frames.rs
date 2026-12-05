//! Body paragraphs in text frames anchored to the page (`w:framePr` with `w:hAnchor="page"` and
//! `w:vAnchor="page"`): placed at their page position, with the body text after them wrapping
//! around them, their notes placed, and a page break before after them keeping one page.
//! (Ported from storytold/wordcraft 17a13fd901, ba8bc15d89, 25f126f48b, bf7ce2509c, 425f6d990d.)

use super::*;

/// Page-anchored body text frames use page coordinates; other anchors remain in body flow.
#[test]
fn a_body_text_frame_respects_its_anchors() {
    crate::test_fonts();
    use wordcraft_doc::props::TextFrame;
    let mut d = Document::new();
    for i in 0..5 {
        d.insert_block(
            StoryRef::Body,
            &Path::top(i),
            (*wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text("Body line", Default::default()))).clone(),
        )
        .unwrap();
    }
    let mut framed = wordcraft_doc::Paragraph::with_text("Framed line", Default::default());
    framed.props.frame = Some(TextFrame {
        w: Some(150.0),
        x: 340.0,
        y: 180.0,
        h_anchor: "page".into(),
        v_anchor: "page".into(),
        wrap: "notBeside".into(),
        ..Default::default()
    });
    d.insert_block(StoryRef::Body, &Path::top(5), (*wordcraft_doc::para_block(framed)).clone()).unwrap();
    let note = footnote(&mut d, &Pos::body(5, "Framed line".len()), "Frame note payload.");
    let l = lay(&d);
    let at = l.caret(&Pos { story: StoryRef::Body, path: Path::top(5), off: 0 }).unwrap();
    assert!((at.x - 340.0).abs() < 0.5, "page-anchored frame x: {}", at.x);
    assert!((at.top - 180.0).abs() < 0.5, "page-anchored frame y: {}", at.top);
    assert!(l.caret(&d.start_of(StoryRef::Part(note))).is_some(), "the framed paragraph's footnote is placed");

    let mut flowing = wordcraft_doc::Paragraph::with_text("Margin-anchored line", Default::default());
    flowing.props.frame =
        Some(TextFrame { w: Some(150.0), h_anchor: "margin".into(), v_anchor: "page".into(), wrap: "notBeside".into(), ..Default::default() });
    d.insert_block(StoryRef::Body, &Path::top(6), (*wordcraft_doc::para_block(flowing)).clone()).unwrap();
    let l = lay(&d);
    let at = l.caret(&Pos { story: StoryRef::Body, path: Path::top(6), off: 0 }).unwrap();
    assert!((at.x - 72.0).abs() < 0.5, "margin-anchored frame x: {}", at.x);
    assert!(at.top > 180.0, "margin-anchored frame should remain in body flow: {}", at.top);
}

/// Body text after a page-anchored text frame wraps around the frame as its wrap mode says:
/// below it for `notBeside`, beside it for `around`.
#[test]
fn body_text_wraps_around_a_page_anchored_text_frame() {
    crate::test_fonts();
    use wordcraft_doc::props::TextFrame;
    let caret_after = |wrap: &str, h: f32| {
        let mut d = Document::new();
        let mut framed = wordcraft_doc::Paragraph::with_text("Framed line", Default::default());
        framed.props.frame = Some(TextFrame {
            w: Some(150.0),
            h: Some(h),
            h_exact: true,
            x: 72.0,
            y: 72.0,
            h_anchor: "page".into(),
            v_anchor: "page".into(),
            wrap: wrap.into(),
            ..Default::default()
        });
        d.insert_block(StoryRef::Body, &Path::top(0), (*wordcraft_doc::para_block(framed)).clone()).unwrap();
        d.insert_block(
            StoryRef::Body,
            &Path::top(1),
            (*wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text("Body line", Default::default()))).clone(),
        )
        .unwrap();
        let l = lay(&d);
        l.caret(&Pos { story: StoryRef::Body, path: Path::top(1), off: 0 }).unwrap()
    };
    let below = caret_after("notBeside", 100.0);
    assert!(below.top >= 172.0 - 0.5, "text after a notBeside frame starts below it: {}", below.top);
    let beside = caret_after("around", 100.0);
    assert!(beside.x >= 222.0 - 0.5, "text after an around frame starts beside it: {}", beside.x);
    assert!(beside.top < 172.0, "text after an around frame stays beside it: {}", beside.top);
    // A frame down to the page's bottom edge leaves no room on its page: the text goes on to the
    // next page.
    let next = caret_after("notBeside", 720.0);
    assert_eq!(next.page, 1, "text after a frame that fills the page starts on the next page: {next:?}");
    assert!(next.top < 172.0, "text on the next page starts at its top: {}", next.top);
}

/// A page-anchored text frame is not content above the paragraph after it: a paragraph with a
/// page break before stays on the frame's page, and the frame's wrap area moves it below or
/// beside the frame.
#[test]
fn a_page_break_before_after_a_page_anchored_frame_keeps_one_page() {
    crate::test_fonts();
    use wordcraft_doc::props::TextFrame;
    let caret_after = |wrap: &str| {
        let mut d = Document::new();
        let mut framed = wordcraft_doc::Paragraph::with_text("Framed line", Default::default());
        framed.props.frame = Some(TextFrame {
            w: Some(150.0),
            h: Some(100.0),
            h_exact: true,
            x: 72.0,
            y: 72.0,
            h_anchor: "page".into(),
            v_anchor: "page".into(),
            wrap: wrap.into(),
            ..Default::default()
        });
        d.insert_block(StoryRef::Body, &Path::top(0), (*wordcraft_doc::para_block(framed)).clone()).unwrap();
        let mut body = wordcraft_doc::Paragraph::with_text("Body line", Default::default());
        body.props.page_break_before = Some(true);
        d.insert_block(StoryRef::Body, &Path::top(1), (*wordcraft_doc::para_block(body)).clone()).unwrap();
        let l = lay(&d);
        (l.caret(&Pos { story: StoryRef::Body, path: Path::top(1), off: 0 }).unwrap(), l.pages.len())
    };
    let (below, pages) = caret_after("notBeside");
    assert_eq!(below.page, 0, "a page break before after a frame stays on the frame's page");
    assert_eq!(pages, 1, "the frame's page is the only page: {pages}");
    assert!(below.top >= 172.0 - 0.5, "the text is below the frame: {}", below.top);
    let (beside, pages) = caret_after("around");
    assert_eq!(beside.page, 0, "a page break before after a frame stays on the frame's page");
    assert_eq!(pages, 1, "the frame's page is the only page: {pages}");
    assert!(beside.x >= 222.0 - 0.5, "the text is beside the frame: {}", beside.x);
}

/// A page-anchored text frame outside the column still blocks a paragraph whose negative indent
/// takes its text over the frame: the text goes on to the next page. A right-to-left paragraph's
/// leading indent is on the right.
#[test]
fn a_frame_beside_the_column_blocks_text_with_a_negative_indent() {
    crate::test_fonts();
    use wordcraft_doc::props::TextFrame;
    let page_of_body = |frame_x: f32, rtl: bool| {
        let mut d = Document::new();
        let mut framed = wordcraft_doc::Paragraph::with_text("Framed line", Default::default());
        framed.props.frame = Some(TextFrame {
            w: Some(50.0),
            h: Some(720.0),
            h_exact: true,
            x: frame_x,
            y: 72.0,
            h_anchor: "page".into(),
            v_anchor: "page".into(),
            wrap: "notBeside".into(),
            ..Default::default()
        });
        d.insert_block(StoryRef::Body, &Path::top(0), (*wordcraft_doc::para_block(framed)).clone()).unwrap();
        let mut body = wordcraft_doc::Paragraph::with_text("Body line", Default::default());
        body.props.indent_left = Some(-72.0);
        body.props.bidi = Some(rtl);
        d.insert_block(StoryRef::Body, &Path::top(1), (*wordcraft_doc::para_block(body)).clone()).unwrap();
        let l = lay(&d);
        l.caret(&Pos { story: StoryRef::Body, path: Path::top(1), off: 0 }).unwrap().page
    };
    assert_eq!(page_of_body(0.0, false), 1, "text reaching left over the frame starts on the next page");
    assert_eq!(page_of_body(562.0, true), 1, "right-to-left text reaching right over the frame starts on the next page");
}
