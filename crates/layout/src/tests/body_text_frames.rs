//! Text frames (`w:framePr`): body paragraphs go where their frame puts them, and consecutive
//! paragraphs with the same frame share one frame, in the body, headers, footers and cells.
//! (Ported from storytold/wordcraft#2523.)

use super::*;

/// Consecutive paragraphs with the same frame in a cell (or header) share the frame, one under
/// the other, instead of being drawn over each other.
#[test]
fn text_frames_in_a_cell_share_one_frame() {
    use wordcraft_doc::props::TextFrame;
    let mut d = Document::from_text("Above");
    let mut t = Table::new(1, 1, 300.0);
    let fr =
        TextFrame { x_align: Some("right".into()), h_anchor: "text".into(), v_anchor: "text".into(), wrap: "around".into(), ..Default::default() };
    let framed = |s: &str| {
        let mut p = wordcraft_doc::Paragraph::with_text(s, Default::default());
        p.props.frame = Some(fr.clone());
        wordcraft_doc::para_block(p)
    };
    t.rows[0].cells[0].blocks = vec![framed("7"), framed("8")];
    d.insert_block(StoryRef::Body, &Path::top(1), wordcraft_doc::Block::Table(t)).unwrap();
    let l = lay(&d);
    let at = |i: u32| l.caret(&Pos { story: StoryRef::Body, path: Path(vec![1, 0, 0, i]), off: 0 }).unwrap();
    let (a, b) = (at(0), at(1));
    assert!(b.top > a.top + 5.0, "one under the other: {} vs {}", a.top, b.top);
    assert!((a.x - b.x).abs() < 1.0);
}

/// #4986: two header paragraphs with the same frame (18 pt wide, at the margin, exactly 24 pt
/// lines) share it, one line apart, as in Word, instead of being drawn at one spot.
#[test]
fn text_frames_in_a_header_share_one_frame() {
    use wordcraft_doc::props::{LineSpacing, TextFrame};
    let mut d = Document::from_text("");
    let fr = TextFrame { w: Some(18.0), h_anchor: "margin".into(), v_anchor: "margin".into(), wrap: "none".into(), ..Default::default() };
    let framed = |s: &str| {
        let mut p = wordcraft_doc::Paragraph::with_text(s, Default::default());
        p.props.frame = Some(fr.clone());
        p.props.line_spacing = Some(LineSpacing::Exactly(24.0));
        p.props.space_before = Some(0.0);
        p.props.space_after = Some(0.0);
        wordcraft_doc::para_block(p)
    };
    let id = d.add_part(wordcraft_doc::PartKind::Header, vec![framed("1"), framed("2")]);
    d.last_section.headers.default = Some(id);
    let l = lay(&d);
    let at = |i: usize| l.caret_on(&Pos { story: StoryRef::Part(id), path: Path::top(i), off: 0 }, 0).unwrap();
    let (a, b) = (at(0), at(1));
    assert!((b.top - a.top - 24.0).abs() < 0.5, "one 24 pt line apart: {} vs {}", a.top, b.top);
    assert!((a.x - b.x).abs() < 1.0);
}

/// Text frames in the body (a court form built from them, #2406) go where their frame puts them
/// on the page; paragraphs with the same frame stack in it, and the text outside it flows as if
/// the frame weren't there. WordCraft laid every framed paragraph out in line, one under the
/// other down the left margin.
#[test]
fn body_text_frames_go_where_the_frame_puts_them() {
    use wordcraft_doc::props::TextFrame;
    let frame = TextFrame {
        w: Some(150.0),
        x: 300.0,
        y: 400.0,
        h_anchor: "page".into(),
        v_anchor: "page".into(),
        wrap: "around".into(),
        ..Default::default()
    };
    let framed = |text: &str| {
        let mut p = wordcraft_doc::Paragraph::with_text(text, Default::default());
        p.props.frame = Some(frame.clone());
        wordcraft_doc::para_block(p)
    };
    let mut d = Document::new();
    d.body =
        vec![framed("Attorney 1"), framed("Attorney 2"), wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text("Body", Default::default()))];
    let l = lay(&d);
    let at = |b: usize| l.caret(&Pos::body(b, 0)).unwrap();
    let (one, two, body) = (at(0), at(1), at(2));
    assert!((one.x - 300.0).abs() < 1.0 && (one.top - 400.0).abs() < 1.0, "the frame's place on the page: ({}, {})", one.x, one.top);
    assert!((two.x - one.x).abs() < 0.5 && two.top > one.top + 5.0, "the second paragraph under the first: ({}, {})", two.x, two.top);
    assert!(two.top < one.top + 40.0, "in the same frame: {} vs {}", two.top, one.top);
    assert!((body.top - 72.0).abs() < 1.0 && (body.x - 72.0).abs() < 1.0, "the frames take no room: ({}, {})", body.x, body.top);
}

/// Only paragraphs one after another with equal frames share one: a paragraph with another frame
/// goes to that frame's place, and an unframed paragraph between two equal frames ends the run,
/// so the second is a frame of its own at the frame's place, not stacked under the first.
#[test]
fn different_or_interrupted_body_text_frames_are_frames_of_their_own() {
    use wordcraft_doc::props::TextFrame;
    let at = |x: f32, y: f32| TextFrame {
        w: Some(150.0),
        x,
        y,
        h_anchor: "page".into(),
        v_anchor: "page".into(),
        wrap: "around".into(),
        ..Default::default()
    };
    let framed = |text: &str, frame: &TextFrame| {
        let mut p = wordcraft_doc::Paragraph::with_text(text, Default::default());
        p.props.frame = Some(frame.clone());
        wordcraft_doc::para_block(p)
    };
    let plain = |text: &str| wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text(text, Default::default()));
    let (one, two) = (at(300.0, 400.0), at(100.0, 500.0));
    let mut d = Document::new();
    d.body = vec![framed("First", &one), framed("Other", &two), plain("Between"), framed("Again", &one), plain("Body")];
    let l = lay(&d);
    let caret = |b: usize| l.caret(&Pos::body(b, 0)).unwrap();
    let (first, other, again) = (caret(0), caret(1), caret(3));
    assert!((first.x - 300.0).abs() < 1.0 && (first.top - 400.0).abs() < 1.0, "({}, {})", first.x, first.top);
    assert!((other.x - 100.0).abs() < 1.0 && (other.top - 500.0).abs() < 1.0, "another frame, at its place: ({}, {})", other.x, other.top);
    assert!((again.x - 300.0).abs() < 1.0 && (again.top - 400.0).abs() < 1.0, "a frame of its own, not under First: ({}, {})", again.x, again.top);
}

/// Automatic equation numbers count once through a run of framed paragraphs, which is laid out
/// once to measure the frame and again to place it: (1) and (2) in the frame, (3) after it.
#[test]
fn numbered_equations_in_a_body_text_frame_count_once() {
    use wordcraft_doc::props::TextFrame;
    let frame = TextFrame { w: Some(200.0), x: 300.0, y: 400.0, h_anchor: "page".into(), v_anchor: "page".into(), ..Default::default() };
    let eq_para = |s: &str, framed: bool| {
        let mut p = wordcraft_doc::Paragraph::new();
        let math = wordcraft_doc::math::Math { nodes: wordcraft_doc::math::parse_linear(s), ..Default::default() };
        p.insert_object(0, InlineObject::Equation { linear: s.into(), display: true, math }, &Default::default()).unwrap();
        if framed {
            p.props.frame = Some(frame.clone());
        }
        wordcraft_doc::para_block(p)
    };
    let mut d = Document::new();
    d.body = vec![eq_para("a=b#", true), eq_para("c=d#", true), eq_para("e=f#", false)];
    assert_eq!(equation_numbers(&lay(&d)), ["(1)", "(2)", "(3)"]);
}

/// A section break ends a run of paragraphs with the same frame: the paragraph after it, in the
/// next section (on a new page), is a frame of its own at the frame's place, not stacked under the
/// one before.
#[test]
fn a_section_break_ends_a_text_frame_run() {
    let frame = wordcraft_doc::props::TextFrame {
        w: Some(150.0),
        x: 300.0,
        y: 400.0,
        h_anchor: "page".into(),
        v_anchor: "page".into(),
        wrap: "around".into(),
        ..Default::default()
    };
    let framed = |text: &str, ends_section: bool| {
        let mut p = wordcraft_doc::Paragraph::with_text(text, Default::default());
        p.props.frame = Some(frame.clone());
        if ends_section {
            p.section = Some(Box::default());
        }
        wordcraft_doc::para_block(p)
    };
    let mut d = Document::new();
    d.body = vec![framed("First section", true), framed("Second section", false)];
    let l = lay(&d);
    let (one, two) = (l.caret(&Pos::body(0, 0)).unwrap(), l.caret(&Pos::body(1, 0)).unwrap());
    assert_eq!((one.page, two.page), (0, 1), "the next section starts a page");
    assert!((two.x - 300.0).abs() < 1.0 && (two.top - 400.0).abs() < 1.0, "a frame of its own at the frame's place: ({}, {})", two.x, two.top);
}

/// A footnote referenced in a body text frame sits at the bottom of the frame's page, as it does
/// from a paragraph in the flow.
#[test]
fn footnotes_referenced_in_a_body_text_frame_are_placed() {
    let frame = wordcraft_doc::props::TextFrame {
        w: Some(150.0),
        x: 300.0,
        y: 400.0,
        h_anchor: "page".into(),
        v_anchor: "page".into(),
        wrap: "around".into(),
        ..Default::default()
    };
    let mut p = wordcraft_doc::Paragraph::with_text("Framed reference", Default::default());
    p.props.frame = Some(frame);
    let mut d = Document::new();
    d.body = vec![wordcraft_doc::para_block(p), wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text("Body", Default::default()))];
    let id = footnote(&mut d, &Pos::body(0, "Framed reference".len()), "Frame note payload.");
    let l = lay(&d);
    let c = l.caret(&d.start_of(StoryRef::Part(id))).expect("the frame's footnote is placed");
    assert_eq!(c.page, 0);
    assert!(c.top > 600.0, "at the page bottom: {c:?}");
}

/// A body text frame in Read Mode stays in the reflowed text (its page offsets are for the paper);
/// a framed paragraph with a page break before goes on the next page, in a frame of its own.
#[test]
fn body_text_frames_keep_page_breaks_and_stay_in_the_text_when_reflowed() {
    let frame = wordcraft_doc::props::TextFrame {
        w: Some(150.0),
        x: 300.0,
        y: 400.0,
        h_anchor: "page".into(),
        v_anchor: "page".into(),
        wrap: "around".into(),
        ..Default::default()
    };
    let framed = |text: &str, break_before: bool| {
        let mut p = wordcraft_doc::Paragraph::with_text(text, Default::default());
        p.props.frame = Some(frame.clone());
        p.props.page_break_before = break_before.then_some(true);
        wordcraft_doc::para_block(p)
    };
    let body = || wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text("Body", Default::default()));

    let mut d = Document::new();
    d.body = vec![framed("Attorney 1", false), body()];
    let opts = LayoutOptions { view: ViewMode::Read, web_width: 230.0, read_height: 390.0, ..Default::default() };
    let read = layout(&d, &mut LayoutCache::new(), &opts);
    let c = read.caret(&Pos::body(0, 0)).unwrap();
    assert!(c.x < 230.0 && c.top < 390.0, "on the narrow page, in the text: ({}, {})", c.x, c.top);

    // After body text, and on a page that holds only a frame (its lines leave the flow at the top).
    for first in [vec![body()], vec![]] {
        let n = first.len();
        d.body = first.into_iter().chain([framed("Attorney 1", false), framed("Attorney 2", true), body()]).collect();
        let l = lay(&d);
        let (one, two) = (l.caret(&Pos::body(n, 0)).unwrap(), l.caret(&Pos::body(n + 1, 0)).unwrap());
        assert_eq!((one.page, two.page), (0, 1), "the page break before starts a new page (after {n} body paragraphs)");
        assert!((two.top - 400.0).abs() < 1.0, "at the top of its own frame there: {}", two.top);
    }

    // The PR's assertions that a hard page break or column break inside a framed paragraph keeps
    // it in the flow are left out: they contradict `layout::tests::frame_page_break`
    // (tests/frame_page_break.rs), measured in Word, which this branch keeps.
}

/// A body text frame placed against the text area (`vAnchor="margin"`), like the city and year
/// at the foot of a title page.
fn body_frame(y_align: &str) -> wordcraft_doc::props::TextFrame {
    wordcraft_doc::props::TextFrame {
        w: Some(468.0),
        x_align: Some("center".into()),
        y_align: Some(y_align.into()),
        h_anchor: "margin".into(),
        v_anchor: "margin".into(),
        wrap: "notBeside".into(),
        ..Default::default()
    }
}

/// Paragraphs `texts` (those in `framed` in `frame`) as a document's body.
fn framed_doc(texts: &[&str], framed: &[usize], frame: &wordcraft_doc::props::TextFrame) -> Document {
    let mut d = Document::new();
    d.body = texts
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let mut p = wordcraft_doc::Paragraph::with_text(t, Default::default());
            p.props.space_before = Some(0.0);
            p.props.space_after = Some(0.0);
            if framed.contains(&i) {
                p.props.frame = Some(frame.clone());
            }
            wordcraft_doc::para_block(p)
        })
        .collect();
    d
}

/// Text frames in the body (`w:framePr`) are placed apart, like floating objects: the city and
/// year at the foot of a title page (`vAnchor="margin" yAlign="bottom"`) sit at the bottom of the
/// text area, one under the other — consecutive paragraphs with the same frame share it — and
/// take no room in the flow. WordCraft laid them out as ordinary paragraphs where they stood.
#[test]
fn body_text_frames_at_the_foot_of_the_page_share_one_frame() {
    let d = framed_doc(&["Title", "City", "2026", "After"], &[1, 2], &body_frame("bottom"));
    let l = lay(&d);
    let at = |i: usize| l.caret(&Pos { story: StoryRef::Body, path: Path::top(i), off: 0 }).unwrap();
    let (title, city, year, after) = (at(0), at(1), at(2), at(3));
    assert_eq!(l.pages.len(), 1);
    assert!(after.top - title.top < 30.0, "the frame takes no room: the text after it goes on below the title: {} vs {}", after.top, title.top);
    let s = d.sections().first().map(|(_, s)| (*s).clone()).unwrap();
    let foot = s.page_h - s.margin_bottom;
    assert!(year.top > city.top + 5.0, "one under the other: {} vs {}", city.top, year.top);
    assert!(
        year.top + year.height <= foot + 0.5 && year.top + year.height > foot - 20.0,
        "at the foot of the text area: {} vs {foot}",
        year.top + year.height
    );
}

/// A frame at the foot of the page after text that already runs down there would cover it: it
/// moves to the next page with its paragraphs, as a floating table does, and the empty paragraph
/// after it that carries the section break (it can't go in the frame) starts no blank page.
#[test]
fn body_text_frame_after_a_full_page_moves_to_the_next() {
    let lines: Vec<String> = (0..80).map(|i| format!("Line {i}")).collect();
    let plain: Vec<&str> = lines.iter().map(String::as_str).collect();
    // as many lines as fill the first page
    let full = {
        let l = lay(&framed_doc(&plain, &[], &body_frame("bottom")));
        (0..plain.len()).take_while(|&i| l.caret(&Pos { story: StoryRef::Body, path: Path::top(i), off: 0 }).is_some_and(|c| c.page == 0)).count()
    };
    let mut texts: Vec<&str> = plain[..full].to_vec();
    texts.extend(["City", "2026", "", "Next section"]);
    let mut d = framed_doc(&texts, &[full, full + 1], &body_frame("bottom"));
    // the empty paragraph ends the first section, the next one starts on a new page
    let sect = d.last_section.clone();
    if let Some(wordcraft_doc::Block::Para(p)) = d.body.get_mut(full + 2).map(Arc::make_mut) {
        p.section = Some(Box::new(sect));
    }
    let l = lay(&d);
    let at = |i: usize| l.caret(&Pos { story: StoryRef::Body, path: Path::top(i), off: 0 }).unwrap();
    let city = at(full);
    for i in 0..full {
        let c = at(i);
        assert!(c.page != city.page || c.top + c.height <= city.top + 0.5, "line {i} under the frame: {} vs {}", c.top + c.height, city.top);
    }
    assert_eq!(city.page, 1, "the frame moved off the full page");
    assert_eq!(at(full + 3).page, 2, "no blank page between the frame and the next section");
}

/// #2406 review: a frame at the foot of the page is out of the flow, so it doesn't push the page's
/// footnotes into the bottom margin and onto the next page: they stay on the page.
#[test]
fn a_text_frame_at_the_foot_of_the_page_leaves_the_footnotes_on_the_page() {
    let mut d = framed_doc(&["Title", "City", "2026", "After"], &[1, 2], &body_frame("bottom"));
    let id = d.add_part(
        wordcraft_doc::PartKind::Footnote,
        vec![wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text("A note.", Default::default()))],
    );
    let note = InlineObject::NoteRef { kind: wordcraft_doc::para::NoteKind::Footnote, id, custom: String::new() };
    d.insert_object(&Pos::body(0, 5), note, &Default::default()).unwrap();
    let l = lay(&d);
    let s = d.sections().first().map(|(_, s)| (*s).clone()).unwrap();
    let foot = s.page_h - s.margin_bottom;
    let notes: Vec<(usize, f32)> = l
        .pages
        .iter()
        .enumerate()
        .flat_map(|(n, p)| {
            p.items
                .iter()
                .filter(move |i| matches!(i, Placed::Lines { story: StoryRef::Part(p), .. } if *p == id))
                .map(move |i| (n, crate::notes::v_span(i).1))
        })
        .collect();
    assert_eq!(l.pages.len(), 1, "{notes:?}");
    assert!(!notes.is_empty() && notes.iter().all(|&(n, bottom)| n == 0 && bottom <= foot + 0.5), "the note on the page, above {foot}: {notes:?}");
}

/// #2406 review: a frame anchored to its paragraph that moves to the next page (it doesn't fit
/// under the text of a full page) shows that page in its PAGE field, not the page it left.
#[test]
fn a_text_frame_moved_to_the_next_page_shows_that_pages_number() {
    let frame = wordcraft_doc::props::TextFrame {
        w: Some(200.0),
        h_anchor: "margin".into(),
        v_anchor: "text".into(),
        wrap: "around".into(),
        ..Default::default()
    };
    let lines: Vec<String> = (0..80).map(|i| format!("Line {i}")).collect();
    let plain: Vec<&str> = lines.iter().map(String::as_str).collect();
    let full = {
        let l = lay(&framed_doc(&plain, &[], &frame));
        (0..plain.len()).take_while(|&i| l.caret(&Pos::body(i, 0)).is_some_and(|c| c.page == 0)).count()
    };
    let mut texts: Vec<&str> = plain[..full].to_vec();
    texts.extend(["Page ", "After"]);
    let mut d = framed_doc(&texts, &[full], &frame);
    let p = d.para_mut(StoryRef::Body, &Path::top(full)).unwrap();
    let end = p.len();
    p.insert_object(
        end,
        InlineObject::Field {
            instr: "PAGE".into(),
            result: String::new(),
            locked: false,
            dirty: false,
            code: false,
            form: String::new(),
            code_paras: None,
        },
        &Default::default(),
    )
    .unwrap();
    let l = lay(&d);
    let shown: Vec<(usize, String)> = l
        .pages
        .iter()
        .enumerate()
        .flat_map(|(n, page)| {
            page.items.iter().filter_map(move |it| match it {
                Placed::Lines { story: StoryRef::Body, path, para, .. } if *path == Path::top(full) => {
                    Some((n, para.shown.iter().map(|x| x.1.clone()).collect::<String>()))
                }
                _ => None,
            })
        })
        .collect();
    assert_eq!(shown, [(1, "2".to_string())], "the frame on page 2, numbered 2");
}

/// A run of more than 64 paragraphs with one frame is cut into frames of 64 from its start: the
/// 65th paragraph starts a new frame at the frame's place, and the ones after it stack under it
/// instead of landing on one another.
#[test]
fn a_long_run_of_framed_paragraphs_is_cut_into_whole_frames() {
    let frame = wordcraft_doc::props::TextFrame {
        w: Some(150.0),
        x: 300.0,
        y: 100.0,
        h_anchor: "page".into(),
        v_anchor: "page".into(),
        wrap: "around".into(),
        ..Default::default()
    };
    let mut d = Document::new();
    d.body = (0..130)
        .map(|i| {
            let mut p = wordcraft_doc::Paragraph::with_text(&format!("Line {i}"), Default::default());
            p.props.frame = Some(frame.clone());
            wordcraft_doc::para_block(p)
        })
        .collect();
    let l = lay(&d);
    let top = |b: usize| l.caret(&Pos::body(b, 0)).unwrap().top;
    assert!((top(64) - top(0)).abs() < 0.5, "a new frame at the frame's place: {} vs {}", top(64), top(0));
    assert!((top(128) - top(0)).abs() < 0.5, "and another: {}", top(128));
    for b in (0..63).chain(64..127) {
        assert!(top(b + 1) > top(b) + 1.0, "paragraph {} under {b}: {} vs {}", b + 1, top(b + 1), top(b));
    }
}

/// Word for Windows leaves the gap between a body text frame and the margin empty when it is
/// 72pt or less, and puts text in it from 90pt (a 75pt frame 9pt from the text, on either side;
/// reported on #2523). WordCraft filled any gap of 20pt, as it does beside a floating object.
#[test]
fn text_stays_out_of_a_narrow_gap_beside_a_body_text_frame() {
    use wordcraft_doc::props::TextFrame;
    // Whether the text beside a frame `gap` points from the right (or left) margin uses the
    // room between them. The page is Letter with 1-inch margins: the text runs from 72 to 540.
    let beside = |gap: f32, right: bool| {
        let x = if right { 540.0 - gap - 75.0 } else { 72.0 + gap };
        let frame = TextFrame {
            w: Some(75.0),
            h: Some(100.0),
            h_exact: true,
            x,
            h_anchor: "page".into(),
            v_anchor: "text".into(),
            wrap: "around".into(),
            h_space: 9.0,
            ..Default::default()
        };
        let mut framed = wordcraft_doc::Paragraph::with_text("Frame", Default::default());
        framed.props.frame = Some(frame);
        let text = "aa ".repeat(400);
        let mut d = Document::new();
        d.body = vec![wordcraft_doc::para_block(framed), wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text(&text, Default::default()))];
        let l = lay(&d);
        let frame_top = l.caret(&Pos::body(0, 0)).unwrap().top;
        (0..text.len())
            .filter_map(|off| l.caret(&Pos::body(1, off)))
            .filter(|c| c.top < frame_top + 90.0)
            .any(|c| if right { c.x > x + 75.0 + 1.0 } else { c.x < x - 1.0 })
    };
    for right in [true, false] {
        for gap in [54.0, 72.0] {
            assert!(!beside(gap, right), "a {gap}pt gap ({}) stays empty", if right { "right" } else { "left" });
        }
        for gap in [90.0, 144.0] {
            assert!(beside(gap, right), "a {gap}pt gap ({}) takes text", if right { "right" } else { "left" });
        }
    }
}
