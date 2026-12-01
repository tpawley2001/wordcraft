//! Text boxes' text direction, alignment and linked boxes (Shape Format › Text).

#[allow(unused_imports)]
use crate::*;
use wordcraft_doc::props::{TextVert, VAlign};
use wordcraft_doc::{PartKind, Pos, TextBody, para_block};

pub(super) fn lay(doc: &Document) -> DocLayout {
    let mut c = LayoutCache::new();
    layout(doc, &mut c, &LayoutOptions::default())
}

/// A text box `w` × `h` showing `text`, inline at the end of body paragraph `para`; its story id.
pub(super) fn text_box(d: &mut Document, para: usize, text: &str, w: f32, h: f32, body: TextBody) -> u32 {
    text_box_with(d, para, text, w, h, body, Default::default())
}

/// [`text_box`] placed as `float` says.
pub(super) fn text_box_with(d: &mut Document, para: usize, text: &str, w: f32, h: f32, body: TextBody, float: wordcraft_doc::para::Float) -> u32 {
    let id = d.add_part(PartKind::TextBox, vec![para_block(Paragraph::with_text(text, Default::default()))]);
    if let Some(p) = d.parts.get_mut(&id) {
        p.body = body;
    }
    let shape = InlineObject::Shape {
        kind: wordcraft_doc::para::ShapeKind::TextBox,
        w,
        h,
        fill: None,
        stroke: None,
        stroke_width: 0.0,
        float,
        story: Some(id),
        effects: Default::default(),
        freeform: None,
        extra: Default::default(),
    };
    let off = d.para(StoryRef::Body, &Path::top(para)).map_or(0, |p| p.len());
    d.insert_object(&Pos::body(para, off), shape, &Default::default()).unwrap();
    id
}

/// The lines of story `id` on the first page: (x, y, turn, l0, l1).
pub(super) fn lines(l: &DocLayout, id: u32) -> Vec<(f32, f32, TextDirection, usize, usize)> {
    l.pages[0]
        .items
        .iter()
        .filter_map(|it| match it {
            Placed::Lines { story: StoryRef::Part(s), x, y, turn, l0, l1, .. } if *s == id => Some((*x, *y, *turn, *l0, *l1)),
            _ => None,
        })
        .collect()
}

pub(super) fn frame_of(l: &DocLayout, id: u32) -> Rect {
    l.find_object(0, |o| o.text_box == Some(id)).unwrap().rect
}

#[test]
fn align_text_and_text_direction_place_the_text_in_the_box() {
    crate::test_fonts();
    let at = |body: TextBody| {
        let mut d = Document::from_text("x");
        let id = text_box(&mut d, 0, "Hi", 144.0, 144.0, body);
        let l = lay(&d);
        (lines(&l, id)[0], frame_of(&l, id))
    };
    let ((_, top, turn, ..), r) = at(TextBody::default());
    assert_eq!(turn, TextDirection::Horizontal);
    assert!((top - (r.y + BOX_INSET_Y)).abs() < 1.0, "top-aligned text starts under the top inset: {top} in {r:?}");
    let ((_, mid, ..), _) = at(TextBody { anchor: VAlign::Center, ..Default::default() });
    let ((_, bottom, ..), _) = at(TextBody { anchor: VAlign::Bottom, ..Default::default() });
    assert!(mid > top + 40.0 && bottom > mid + 40.0, "{top} {mid} {bottom}");
    assert!(bottom < r.bottom() - BOX_INSET_Y, "the line stays inside the box");
    // Rotated 90°: lines run down from the top right corner; 270°: up from the bottom left.
    let ((x, y, turn, ..), r) = at(TextBody { vert: TextVert::Vert, ..Default::default() });
    assert_eq!(turn, TextDirection::Down);
    assert!((x - (r.right() - BOX_INSET_X)).abs() < 1.0 && (y - (r.y + BOX_INSET_Y)).abs() < 1.0, "{x},{y} in {r:?}");
    let ((x, y, turn, ..), r) = at(TextBody { vert: TextVert::Vert270, anchor: VAlign::Bottom, ..Default::default() });
    assert_eq!(turn, TextDirection::Up);
    assert!(x > r.x + 100.0 && (y - (r.bottom() - BOX_INSET_Y)).abs() < 1.0, "bottom-aligned turned text sits at the far side: {x},{y} in {r:?}");
    // Stacked: one letter to a line, upright.
    let mut d = Document::from_text("x");
    let id = text_box(&mut d, 0, "Hi", 144.0, 144.0, TextBody { vert: TextVert::Stacked, ..Default::default() });
    let l = lay(&d);
    let (.., l0, l1) = lines(&l, id)[0];
    assert_eq!(l1 - l0, 2, "two letters, two lines");
}

#[test]
fn rotated_group_text_turns() {
    for grouped in [false, true] {
        let mut d = Document::from_text("x");
        let id = text_box(&mut d, 0, "Heading", 70.0, 15.0, TextBody::default());
        let p = d.para_mut(StoryRef::Body, &Path::top(0)).unwrap();
        let mut shape = p.objects[0].clone();
        shape.float_mut().unwrap().set_spin(Spin::new(-90.0, false, false));
        p.objects[0] = if grouped {
            InlineObject::Group {
                w: 100.0,
                h: 100.0,
                float: Default::default(),
                ch_w: 100.0,
                ch_h: 100.0,
                picture_fill: false,
                children: vec![wordcraft_doc::para::GroupChild { link: None, x: 15.0, y: 40.0, obj: shape }],
                canvas: None,
            }
        } else {
            shape
        };
        let l = lay(&d);
        assert_eq!(lines(&l, id)[0].2, TextDirection::Up, "grouped={grouped}");
    }
}

#[test]
fn upright_box_text_stays() {
    let mut d = Document::from_text("x");
    let id = text_box(&mut d, 0, "Heading", 70.0, 15.0, TextBody { upright: true, ..Default::default() });
    let p = d.para_mut(StoryRef::Body, &Path::top(0)).unwrap();
    p.objects[0].float_mut().unwrap().set_spin(Spin::new(90.0, false, false));
    assert_eq!(lines(&lay(&d), id)[0].2, TextDirection::Horizontal);
}

#[test]
fn upright_text_in_a_quarter_turned_box_uses_the_turned_bounds() {
    // A Word 97-2003 flowchart label: the shape's frame is 40 pt wide and 160 pt tall, turned
    // 90 degrees (or -90), so on the page it is 160 wide and 40 tall. Word draws the label
    // horizontally on one line across those turned bounds; laid out in the unturned 40 pt width
    // it broke into a column of short pieces.
    for turn in [90.0, -90.0, 270.0] {
        let mut d = Document::from_text("x");
        let id = text_box(&mut d, 0, "Initial Team Briefing", 40.0, 160.0, TextBody { upright: true, anchor: VAlign::Center, ..Default::default() });
        let p = d.para_mut(StoryRef::Body, &Path::top(0)).unwrap();
        p.objects[0].float_mut().unwrap().set_spin(Spin::new(turn, false, false));
        let l = lay(&d);
        let ls = lines(&l, id);
        assert!(!ls.is_empty(), "turn {turn}: the label is drawn");
        assert!(ls.iter().all(|(.., dir, _, _)| *dir == TextDirection::Horizontal), "turn {turn}: {ls:?}");
        let shown: usize = ls.iter().map(|(.., l0, l1)| l1 - l0).sum();
        assert_eq!(shown, 1, "turn {turn}: one line across the turned bounds");
    }
    // Not upright: the text turns with the box, as before.
    let mut d = Document::from_text("x");
    let id = text_box(&mut d, 0, "Initial Team Briefing", 40.0, 160.0, TextBody::default());
    let p = d.para_mut(StoryRef::Body, &Path::top(0)).unwrap();
    p.objects[0].float_mut().unwrap().set_spin(Spin::new(90.0, false, false));
    assert_ne!(lines(&lay(&d), id)[0].2, TextDirection::Horizontal);
}

#[test]
fn linked_boxes_continue_the_text() {
    crate::test_fonts();
    let mut d = Document::from_text("one\ntwo");
    let text = "Words that run on well past the first little box. ".repeat(6);
    let a = text_box(&mut d, 0, &text, 144.0, 48.0, TextBody::default());
    let b = text_box(&mut d, 1, "", 144.0, 400.0, TextBody::default());
    let unlinked = lay(&d);
    let shown = |l: &DocLayout| lines(l, a).iter().map(|(.., l0, l1)| l1 - l0).sum::<usize>();
    let in_a = shown(&unlinked);
    d.parts.get_mut(&a).unwrap().body.next = Some(b);
    let l = lay(&d);
    // Both boxes show (and edit) the first box's story.
    let frames: Vec<Rect> = l.pages[0]
        .items
        .iter()
        .filter_map(|it| match it {
            Placed::Object { rect, text_box: Some(s), .. } if *s == a => Some(*rect),
            _ => None,
        })
        .collect();
    assert_eq!(frames.len(), 2);
    let rb = frames[1];
    let ls = lines(&l, a);
    // The first box shows what fits; the second picks up at the next line, at its top.
    let (first, rest): (Vec<(f32, f32, TextDirection, usize, usize)>, Vec<_>) = ls.iter().partition(|(_, y, ..)| *y < rb.y);
    assert_eq!(first.iter().map(|(.., l0, l1)| l1 - l0).sum::<usize>(), in_a);
    let (_, y, _, l0, _) = rest[0];
    assert_eq!(l0, in_a, "continues with the first line the first box couldn't show");
    assert!((y - (rb.y + BOX_INSET_Y)).abs() < 1.0);
    // Every line shows once.
    let total = ls.iter().map(|(.., l0, l1)| l1 - l0).sum::<usize>();
    let all = l.pages[0].items.iter().find_map(|it| match it {
        Placed::Lines { story: StoryRef::Part(s), para, .. } if *s == a => Some(para.lines.len()),
        _ => None,
    });
    assert_eq!(Some(total), all);
}

#[test]
fn hostile_link_chains_stay_bounded() {
    crate::test_fonts();
    // Boxes linking in a circle show their own text; a box linking to itself too.
    let mut d = Document::from_text("one\ntwo\nthree");
    let a = text_box(&mut d, 0, "A", 72.0, 36.0, TextBody::default());
    let b = text_box(&mut d, 1, "B", 72.0, 36.0, TextBody::default());
    let c = text_box(&mut d, 2, "C", 72.0, 36.0, TextBody::default());
    d.parts.get_mut(&a).unwrap().body.next = Some(b);
    d.parts.get_mut(&b).unwrap().body.next = Some(a);
    d.parts.get_mut(&c).unwrap().body.next = Some(c);
    assert!(d.text_box_chains().is_empty());
    let l = lay(&d);
    for id in [a, b, c] {
        assert_eq!(lines(&l, id).len(), 1, "box {id} shows its own text");
    }
}

#[test]
fn own_margins_and_resize_to_fit_keep_the_text_in_view() {
    crate::test_fonts();
    // #743: a cover page's two-line box with no margins (`lIns="0"`…) is just tall enough for
    // its text; with Word's default margins its second line would be cut.
    let two = |h: f32, body: TextBody| {
        let mut d = Document::from_text("x");
        let id = text_box(&mut d, 0, "One", 144.0, h, body);
        d.parts.get_mut(&id).unwrap().blocks =
            vec![para_block(Paragraph::with_text("One", Default::default())), para_block(Paragraph::with_text("Two", Default::default()))];
        let l = lay(&d);
        let shown: usize = lines(&l, id).iter().map(|(.., l0, l1)| l1 - l0).sum();
        (shown, lines(&l, id).first().map(|(x, y, ..)| (*x, *y)), frame_of(&l, id))
    };
    // How deep the two lines reach without margins, from a box with room to spare.
    let zero = TextBody { inset: Some([0; 4]), ..Default::default() };
    let mut d = Document::from_text("x");
    let id = text_box(&mut d, 0, "One", 144.0, 400.0, zero);
    d.parts.get_mut(&id).unwrap().blocks =
        vec![para_block(Paragraph::with_text("One", Default::default())), para_block(Paragraph::with_text("Two", Default::default()))];
    let l = lay(&d);
    let r = frame_of(&l, id);
    let need = l.pages[0]
        .items
        .iter()
        .filter_map(|it| match it {
            Placed::Lines { story: StoryRef::Part(s), para, l0, l1, y, .. } if *s == id => {
                let (first, last) = (para.lines.get(*l0)?, para.lines.get(l1.checked_sub(1)?)?);
                Some(y + last.top + last.height - first.top - r.y)
            }
            _ => None,
        })
        .fold(0.0f32, f32::max);
    assert!(need > 10.0, "{need}");
    let (shown, at, r) = two(need + 1.0, zero);
    assert_eq!(shown, 2, "both lines fit without margins");
    let (x, y) = at.unwrap();
    assert!((x - r.x).abs() < 0.5 && (y - r.y).abs() < 0.5, "text starts at the box's corner: {x},{y} in {r:?}");
    assert_eq!(two(need + 1.0, TextBody::default()).0, 1, "Word's default margins cut the second line");
    let (shown, ..) = two(need / 2.0, TextBody { auto_fit: true, ..Default::default() });
    assert_eq!(shown, 2, "a box that resizes to fit its text shows it all");
    // Hostile margins wider than the box still lay out.
    let (shown, ..) = two(20.0, TextBody { inset: Some([u32::MAX; 4]), ..Default::default() });
    assert!(shown >= 1);
}

#[test]
fn an_object_starting_in_the_bottom_margin_stays_out_of_the_box() {
    use wordcraft_doc::para::{Anchor, Float, Wrap};
    // #5059: only text may run into the margin. An object stays whole, so it would stick out.
    let shown = |y: f32| {
        let mut d = Document::from_text("x");
        let id = text_box(&mut d, 0, "One", 144.0, 72.0, TextBody::default());
        let float = Float { wrap: Wrap::InFrontOfText, v_rel: Anchor::Paragraph, y, ..Default::default() };
        let picture = InlineObject::Shape {
            kind: wordcraft_doc::para::ShapeKind::Rectangle,
            w: 20.0,
            h: 20.0,
            fill: None,
            stroke: None,
            stroke_width: 1.0,
            float,
            story: None,
            effects: Default::default(),
            freeform: None,
            extra: Default::default(),
        };
        d.insert_object(&Pos { story: StoryRef::Part(id), path: Path::top(0), off: 3 }, picture, &Default::default()).unwrap();
        let l = lay(&d);
        l.pages[0].items.iter().filter(|it| matches!(it, Placed::Shape { rect, .. } if rect.w == 20.0)).count()
    };
    let inner = 72.0 - 2.0 * BOX_INSET_Y;
    assert_eq!(shown(inner - 1.0), 1, "it starts inside the margins");
    assert_eq!(shown(inner + 2.0), 0, "it starts in the bottom margin");
}

#[test]
fn turned_cell_text_starting_in_the_bottom_margin_stays_out_of_the_box() {
    // Like an object it stays whole, so it would stick out of the box.
    let starts = |h: f32| {
        let mut d = Document::from_text("x");
        let id = text_box(&mut d, 0, "One", 144.0, h, TextBody::default());
        let mut t = wordcraft_doc::Table::new(1, 1, 120.0);
        t.rows[0].cells[0].blocks = vec![para_block(Paragraph::with_text("Turned", Default::default()))];
        t.rows[0].cells[0].props.text_direction = TextDirection::Down;
        d.parts.get_mut(&id).unwrap().blocks.push(std::sync::Arc::new(wordcraft_doc::Block::Table(t)));
        let l = lay(&d);
        let top = frame_of(&l, id).y + BOX_INSET_Y;
        l.pages[0].items.iter().find_map(Placed::turned_bounds).map(|r| r.y - top)
    };
    let y = starts(400.0).unwrap();
    let height = |inner: f32| inner + 2.0 * BOX_INSET_Y;
    assert!(starts(height(y + 1.0)).is_some(), "it starts inside the margins");
    assert!(starts(height(y - 2.0)).is_none(), "it starts in the bottom margin");
}

#[test]
fn shading_and_side_borders_follow_the_text_into_the_bottom_margin() {
    use wordcraft_doc::props::{Border, Borders, Rgb};
    // (the box's height, the text's end, the shading's and the left border's) relative to its top.
    let ends = |h: f32| {
        let mut d = Document::from_text("x");
        let id = text_box(&mut d, 0, "One", 144.0, h, TextBody::default());
        let mut p = Paragraph::with_text("Two", Default::default());
        p.props.shading = Some(Rgb(0xEE, 0xEE, 0xEE));
        p.props.borders = Some(Borders { left: Some(Border::single(1.0)), ..Borders::default() });
        d.parts.get_mut(&id).unwrap().blocks = vec![para_block(Paragraph::with_text("One", Default::default())), para_block(p)];
        let l = lay(&d);
        let top = frame_of(&l, id).y;
        let text = l.pages[0].items.iter().find_map(|it| match it {
            Placed::Lines { path, para, y, .. } if *path == Path::top(1) => para.lines.first().map(|f| y + f.text_depth()),
            _ => None,
        });
        let shade = l.pages[0].items.iter().find_map(|it| if let Placed::Fill { rect, .. } = it { Some(rect.bottom()) } else { None });
        let side = l.pages[0].items.iter().find_map(|it| if let Placed::Rule { y1, .. } = it { Some(*y1) } else { None });
        (text.map(|y| y - top), shade.map(|y| y - top), side.map(|y| y - top))
    };
    let end = ends(400.0).0.unwrap();
    let h = end + 0.25;
    let (text, shade, side) = ends(h);
    assert!(text.is_some(), "the line stays");
    for reach in [shade.unwrap(), side.unwrap()] {
        assert!(reach >= end - 0.01 && reach <= h + 0.5 + 0.01, "{reach} against {end} in {h}");
    }
}

#[test]
fn a_line_stays_while_its_text_ends_inside_the_box() {
    use wordcraft_doc::props::LineSpacing;
    // #5059: two lines in a box `w` × `h`, how many show and where the second's text ends.
    let two = |spacing: f32, w: f32, body: TextBody| {
        let mut d = Document::from_text("x");
        let (bw, bh) = if body.vert == TextVert::Horz { (144.0, w) } else { (w, 144.0) };
        let id = text_box(&mut d, 0, "One", bw, bh, body);
        let para = |text: &str| {
            let mut p = Paragraph::with_text(text, Default::default());
            p.props.line_spacing = Some(LineSpacing::Multiple(spacing));
            para_block(p)
        };
        d.parts.get_mut(&id).unwrap().blocks = vec![para("One"), para("Two")];
        let l = lay(&d);
        let ends = l.pages[0].items.iter().filter_map(|it| match it {
            Placed::Lines { story: StoryRef::Part(s), para, l0, y, .. } if *s == id => {
                let (first, last) = (para.lines.get(*l0)?, para.lines.last()?);
                Some(y + last.top - first.top + last.baseline - last.top + last.text_desc)
            }
            _ => None,
        });
        let end = ends.fold(0.0f32, f32::max) - frame_of(&l, id).y;
        (lines(&l, id).iter().map(|(.., l0, l1)| l1 - l0).sum::<usize>(), end)
    };
    // Tight spacing shrinks the ascent, not the descent, so the text ends below the line box.
    for spacing in [0.5, 1.0, 1.5] {
        let (_, end) = two(spacing, 400.0, TextBody::default());
        assert_eq!(two(spacing, end + 0.25, TextBody::default()).0, 2, "{spacing}: the text ends in the bottom margin");
        assert_eq!(two(spacing, end - 1.0, TextBody::default()).0, 1, "{spacing}: the text would run past the box");
    }
    // Turned text ends at the side its lines stack towards: the left at 90°, the right at 270°.
    let (_, end) = two(1.0, 400.0, TextBody::default());
    let (near, far) = (4 * 12700, 20 * 12700);
    let inset = BOX_INSET_Y as u32 * 12700;
    let deep = 4.0 + end - BOX_INSET_Y;
    for (vert, l, r) in [(TextVert::Vert, far, near), (TextVert::Vert270, near, far)] {
        let body = TextBody { vert, inset: Some([l, inset, r, inset]), ..Default::default() };
        assert_eq!(two(1.0, deep + 0.25, body).0, 2, "{vert:?}: the text ends in the far margin");
        assert_eq!(two(1.0, deep - 1.0, body).0, 1, "{vert:?}: the text would run past the box");
    }
    // A linked box keeps the same lines: the next picks up after them and none shows twice.
    let (_, end) = two(1.5, 400.0, TextBody::default());
    let mut d = Document::from_text("one\ntwo");
    let a = text_box(&mut d, 0, "One", 144.0, end + 0.25, TextBody::default());
    let b = text_box(&mut d, 1, "", 144.0, 400.0, TextBody::default());
    let part = d.parts.get_mut(&a).unwrap();
    part.body.next = Some(b);
    part.blocks = ["One", "Two", "Three"]
        .map(|text| {
            let mut p = Paragraph::with_text(text, Default::default());
            p.props.line_spacing = Some(LineSpacing::Multiple(1.5));
            para_block(p)
        })
        .into();
    let l = lay(&d);
    let boxes = l.pages[0].items.iter().filter_map(|it| match it {
        Placed::Object { rect, text_box: Some(s), .. } if *s == a => Some(rect.y),
        _ => None,
    });
    let second = boxes.fold(0.0f32, f32::max);
    let shown = lines(&l, a);
    assert_eq!(shown.iter().map(|(.., l0, l1)| l1 - l0).sum::<usize>(), 3);
    assert_eq!(shown.iter().filter(|(_, y, ..)| *y < second).count(), 2, "the first box keeps its two lines");
    let paras: Vec<_> = l.pages[0]
        .items
        .iter()
        .filter_map(|it| match it {
            Placed::Lines { story: StoryRef::Part(s), path, .. } if *s == a => Some(path.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(paras, [Path::top(0), Path::top(1), Path::top(2)], "each line shows once, in order");
}

/// An auto-fit inline box shrinks to its three lines and keeps the explicit page break on page
/// one; a fixed 10 cm box keeps its saved height and pushes the break and following text to
/// later pages.
#[test]
fn inline_box_that_resizes_to_fit_takes_its_texts_height() {
    // #2791: an inline box with Resize shape to fit text, saved 10 cm tall around three short
    // lines, shrinks to them as in Word; the page break after it stays on the first page.
    let brk = wordcraft_doc::para::PAGE_BREAK;
    let doc = |auto_fit: bool| {
        let filler: Vec<String> = (1..=FILLER).map(|i| format!("Filler line {i}")).collect();
        let mut d = super::pagination_fixture_document(&format!("{}\n\n\n{brk}\nSecond page text.", filler.join("\n")));
        // Exact spacing is only for the filler/short text. The object paragraph must retain
        // automatic spacing so its inline box really contributes its physical height.
        d.para_mut(StoryRef::Body, &Path::top(FILLER)).unwrap().props.line_spacing = Some(wordcraft_doc::props::LineSpacing::Multiple(1.15));
        let probe = lay(&d);
        super::assert_pagination_fixture_font(&probe);
        let body_para = |layout: &DocLayout, index: usize| {
            layout
                .pages
                .iter()
                .enumerate()
                .find_map(|(page, p)| {
                    p.items.iter().find_map(|it| match it {
                        Placed::Lines { story: StoryRef::Body, path, para, y, .. } if path.0 == [index as u32] => {
                            Some((page, *y, para.height, para.rp.space_after))
                        }
                        _ => None,
                    })
                })
                .unwrap()
        };
        let (anchor_page, anchor_y, _, _) = body_para(&probe, FILLER);
        assert_eq!(anchor_page, 0, "all twenty-two original filler paragraphs must precede the box on page one");
        assert_eq!(d.body.len(), FILLER + 4, "all original blank, break and following paragraphs remain");
        assert_eq!(d.para(StoryRef::Body, &Path::top(FILLER + 1)).unwrap().text, "");
        assert_eq!(d.para(StoryRef::Body, &Path::top(FILLER + 2)).unwrap().text, brk.to_string());
        let available = probe.pages[0].body.bottom() - anchor_y;
        let (_, _, blank_h, blank_after) = body_para(&probe, FILLER + 1);
        let (_, _, break_h, break_after) = body_para(&probe, FILLER + 2);
        let id = text_box(&mut d, FILLER, "", 453.5, 283.46, TextBody { auto_fit, anchor: VAlign::Center, ..Default::default() });
        d.parts.get_mut(&id).unwrap().blocks = (1..=3)
            .map(|i| {
                let mut p = Paragraph::with_text(&format!("Text box line {i}"), Default::default());
                p.props.line_spacing = Some(wordcraft_doc::props::LineSpacing::Exactly(14.0));
                p.props.space_before = Some(0.0);
                p.props.space_after = Some(8.0);
                para_block(p)
            })
            .collect();
        let l = lay(&d);
        super::assert_pagination_fixture_font(&l);
        let (object_page, r) = l
            .pages
            .iter()
            .enumerate()
            .find_map(|(page, p)| {
                p.items.iter().find_map(|it| match it {
                    Placed::Object { rect, text_box: Some(s), .. } if *s == id => Some((page, *rect)),
                    _ => None,
                })
            })
            .unwrap();
        let (_, _, object_line_h, object_after) = body_para(&l, FILLER);
        let needed = object_line_h + object_after + blank_h + blank_after + break_h + break_after;
        assert!(available > 0.0, "the box anchor must have measured space available");
        if auto_fit {
            assert!(needed < available - 1.0, "auto-fit box plus blank and break need {needed}pt, only {available}pt available");
        } else {
            assert!(r.h > available + 1.0, "the fixed 10cm box itself must exceed the {available}pt remaining");
        }
        let shown: Vec<_> = l
            .pages
            .iter()
            .flat_map(|p| &p.items)
            .filter_map(|it| match it {
                Placed::Lines { story: StoryRef::Part(s), path, l0, l1, .. } if *s == id => Some((path.0.clone(), l1 - l0)),
                _ => None,
            })
            .collect();
        assert_eq!(shown.iter().map(|(_, count)| count).sum::<usize>(), 3, "all three original text-box paragraphs remain visible");
        assert_eq!(shown.iter().map(|(path, _)| path.clone()).collect::<Vec<_>>(), vec![vec![0], vec![1], vec![2]]);
        assert_eq!(object_page, usize::from(!auto_fit), "the real inline box moves only when its saved height cannot fit");
        assert_eq!(body_para(&l, FILLER + 2).0, usize::from(!auto_fit), "the explicit page break follows the box on its page");
        assert_eq!(body_para(&l, FILLER + 3).0, if auto_fit { 1 } else { 2 }, "the following text stays after the explicit break");
        (l.pages.len(), r, d, l)
    };
    let (pages, r, d, l) = doc(true);
    assert!(
        r.h > 3.0 * 12.0 && r.h < 80.0,
        "the box fits its three lines: {r:?}{}",
        super::pagination_fixture_diagnostics("inline_autofit/height", Some(&d), &l)
    );
    assert_eq!(
        pages,
        2,
        "the page break stays on the first page; filler={FILLER} box={r:?}{}",
        super::pagination_fixture_diagnostics("inline_autofit/pages", Some(&d), &l)
    );
    let (pages, saved, d, l) = doc(false);
    assert_eq!(
        pages,
        3,
        "a box keeping its 10 cm pushes the page break over; filler={FILLER} box={saved:?}{}",
        super::pagination_fixture_diagnostics("inline_fixed/pages", Some(&d), &l)
    );
    assert!(
        (saved.h - 283.46).abs() < 1.0,
        "without auto-fit the box keeps its saved height: {saved:?}{}",
        super::pagination_fixture_diagnostics("inline_fixed/height", Some(&d), &l)
    );
}

/// Filler paragraphs before the box in [`inline_box_that_resizes_to_fit_takes_its_texts_height`]:
/// enough that a 10 cm box no longer leaves room for the page break on the first page, while the
/// box fitted to its three lines does (a paragraph of only a page break that doesn't fit goes to
/// the next page, as in Word).
const FILLER: usize = 20;

/// Legacy WordArt with `fitpath` (`ShapeExtra::fit_box`): its letters are stretched across and
/// down so their ink fills the shape's box, as Word draws a Word 2007 WordArt shape. Without the
/// flag the same box keeps the letters' natural width.
#[test]
fn fit_box_wordart_ink_fills_its_box() {
    use crate::display::{Draw, page_display};
    let ink = |fit_box: bool| {
        let mut d = Document::from_text("x");
        let props = CharProps {
            font: Some("Source Sans 3".into()),
            size: Some(41.25 * 0.75),
            color: Some(wordcraft_doc::TextColor::Rgb(wordcraft_doc::Rgb::WHITE)),
            text_effects: Some(Box::new(wordcraft_doc::wordart::TextEffects {
                fill: Some(wordcraft_doc::wordart::TextFill::Solid { color: wordcraft_doc::Rgb::WHITE, transparency: 0.0 }),
                outline: Some(Default::default()),
                ..Default::default()
            })),
            ..CharProps::default()
        };
        let id = d.add_part(PartKind::TextBox, vec![para_block(Paragraph::with_text("Your Text Here", props))]);
        if let Some(p) = d.parts.get_mut(&id) {
            p.body = TextBody { anchor: VAlign::Center, inset: Some([0; 4]), ..Default::default() };
        }
        let shape = InlineObject::Shape {
            kind: wordcraft_doc::para::ShapeKind::TextBox,
            w: 242.25,
            h: 41.25,
            fill: None,
            stroke: None,
            stroke_width: 0.75,
            float: Default::default(),
            story: Some(id),
            effects: Default::default(),
            freeform: None,
            extra: wordcraft_doc::connector::ShapeExtra { warp: wordcraft_doc::wordart::TextWarp::new("textPlain"), fit_box, ..Default::default() },
        };
        d.insert_object(&Pos::body(0, 1), shape, &Default::default()).unwrap();
        let l = lay(&d);
        let frame = frame_of(&l, id);
        let ink = page_display(&d, &l.pages[0], &Default::default())
            .iter()
            .filter_map(|dr| match dr {
                Draw::Art { path, .. } => crate::wordart::path_box(path),
                _ => None,
            })
            .reduce(|a, b| a.union(b))
            .unwrap();
        (frame, ink)
    };
    let (r, b) = ink(true);
    let near = |a: f64, e: f32| (a - f64::from(e)).abs() <= 2.0;
    assert!(near(b.x0, r.x) && near(b.x1, r.right()) && near(b.y0, r.y) && near(b.y1, r.bottom()), "ink {b:?} fills box {r:?}");
    let (r, b) = ink(false);
    assert!(b.width() < f64::from(r.w) - 20.0, "without fit_box the letters keep their width: {b:?} in {r:?}");
}

/// A floating box that resizes to fit its text takes its text's height too, both where it is
/// drawn and the room the text beside it wraps around (an OpenDocument frame without a height).
#[test]
fn floating_box_that_resizes_to_fit_takes_its_texts_height() {
    use wordcraft_doc::para::{Float, Wrap};
    let rect = |auto_fit: bool, h: f32| {
        let mut d = Document::from_text("Beside the box the text runs on and on and on.");
        let id = text_box(&mut d, 0, "Inside", 144.0, h, TextBody { auto_fit, ..Default::default() });
        if let Some(Block::Para(p)) = d.body.get_mut(0).map(std::sync::Arc::make_mut)
            && let Some(InlineObject::Shape { float, .. }) = p.objects.first_mut()
        {
            *float = Float { wrap: Wrap::Square, ..Default::default() };
        }
        frame_of(&lay(&d), id)
    };
    let fixed = rect(false, 1.0);
    assert!(fixed.h < 2.0, "a box that keeps its height: {fixed:?}");
    let grown = rect(true, 1.0);
    // The default paragraph has 8 pt after it, which is part of the box's text.
    assert!(grown.h > 23.0 && grown.h < 38.0, "one line, the space after it and the margins: {grown:?}");
    let shrunk = rect(true, 300.0);
    assert!((shrunk.h - grown.h).abs() < 0.5, "{shrunk:?} {grown:?}");
}

/// The space after a box's last paragraph is part of its text (#6624): a box that resizes to fit
/// is that much taller, and text set at the middle or the bottom of a box that keeps its height
/// stands that much (half of it in the middle) higher. Measured in Word for Windows with 9 pt
/// Arial and margins of 3.6 pt: one line with 0, 10 and 30 pt after it fits a box 17.55, 27.55
/// and 47.55 pt tall, and at the bottom of a box 60 pt tall the line ends 46.4 pt down with 10 pt
/// after it, where WordCraft put it 56.5 pt down.
#[test]
fn the_space_after_its_last_paragraph_is_part_of_a_boxs_text() {
    // The box's frame and the top of its line, with `after` after its only paragraph.
    let laid = |after: f32, h: f32, body: TextBody| {
        let mut d = Document::from_text("Around");
        let id = text_box(&mut d, 0, "Inside", 144.0, h, body);
        if let Some(Block::Para(p)) = d.parts.get_mut(&id).and_then(|part| part.blocks.get_mut(0)).map(std::sync::Arc::make_mut) {
            p.props.space_after = Some(after);
            p.touch();
        }
        let l = lay(&d);
        let line = lines(&l, id).first().map_or(f32::NAN, |line| line.1);
        (frame_of(&l, id), line)
    };
    let near = |a: f32, b: f32| (a - b).abs() < 0.02;
    let fit = TextBody { auto_fit: true, ..Default::default() };
    let (plain, top) = laid(0.0, 1.0, fit);
    for after in [10.0, 30.0] {
        let (r, y) = laid(after, 1.0, fit);
        assert!(near(r.h, plain.h + after), "{after} pt after: the box is {} pt tall, {} without", r.h, plain.h);
        assert!(near(y - r.y, top - plain.y), "{after} pt after: the line starts {} pt down the box", y - r.y);
    }
    // In a box that keeps its height the text is placed with the space after it.
    for (anchor, share) in [(VAlign::Top, 0.0), (VAlign::Center, 0.5), (VAlign::Bottom, 1.0)] {
        let body = TextBody { anchor, ..Default::default() };
        let (r0, y0) = laid(0.0, 60.0, body);
        let (r, y) = laid(10.0, 60.0, body);
        assert!(near(r.h, 60.0) && near(r0.h, 60.0), "{anchor:?}: the box keeps its height: {} and {}", r.h, r0.h);
        assert!(
            near((y0 - r0.y) - (y - r.y), 10.0 * share),
            "{anchor:?}: the line starts {} pt down the box, {} without the space",
            y - r.y,
            y0 - r0.y
        );
    }
}

/// #4250: on a later page of its paragraph, a floating box that resizes to fit its text takes its
/// text's height too.
#[test]
fn a_floating_box_on_a_later_page_of_its_paragraph_fits_its_text() {
    let mut d = Document::from_text(&"The quick brown fox jumps over the lazy dog. ".repeat(400));
    let float = wordcraft_doc::para::Float { wrap: wordcraft_doc::para::Wrap::Square, ..Default::default() };
    let id = text_box_with(&mut d, 0, "Inside", 144.0, 1.0, TextBody { auto_fit: true, ..Default::default() }, float);
    let l = lay(&d);
    assert!(l.pages.len() >= 3, "pages {}", l.pages.len());
    let hit = l.find_object(0, |o| o.text_box == Some(id)).unwrap();
    assert!(hit.page > 0, "drawn on the page of its anchor");
    assert!(hit.rect.h > 23.0 && hit.rect.h < 38.0, "one line, the space after it and the margins: {:?}", hit.rect);
}

/// #3129: Word saves a floating caption's box 0.05 pt tall, with no margins, and fits it to its
/// line when it lays the document out, in Web Layout too.
#[test]
fn a_caption_box_saved_almost_flat_fits_its_line_in_print_and_web_layout() {
    use wordcraft_doc::para::{Float, Wrap};
    let height = |view: ViewMode| {
        let mut d = Document::from_text("Kilns");
        let float = Float { wrap: Wrap::Square, ..Default::default() };
        let id = text_box_with(&mut d, 0, "Figure 1", 120.0, 0.05, TextBody { auto_fit: true, inset: Some([0; 4]), ..Default::default() }, float);
        let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions { view, ..Default::default() });
        frame_of(&l, id).h
    };
    for view in [ViewMode::Print, ViewMode::Web] {
        let h = height(view);
        assert!(h > 8.0 && h < 30.0, "{view:?}: {h}");
    }
}

#[test]
fn a_turned_linked_box_turns_only_its_own_lines() {
    // Linked boxes show the first box's story; turning the second box turns the lines it shows,
    // not the ones the first box shows (on screen and drawn item by item, as PDF export draws).
    let mut d = Document::from_text("one\ntwo");
    let text = "Words that run on well past the first little box. ".repeat(6);
    let a = text_box(&mut d, 0, &text, 144.0, 48.0, TextBody::default());
    let float = wordcraft_doc::para::Float { wrap: wordcraft_doc::para::Wrap::Square, x: 20.0, y: 300.0, rot: 30.0, ..Default::default() };
    let b = text_box_with(&mut d, 1, "", 144.0, 400.0, TextBody::default(), float);
    d.parts.get_mut(&a).unwrap().body.next = Some(b);
    let l = lay(&d);
    // (Words drawn turned, words drawn upright.)
    let turned_texts = |draws: &[display::Draw]| -> (bool, bool) {
        let mut inside = String::new();
        let mut outside = String::new();
        for x in draws {
            match x {
                display::Draw::Rotated { items, .. } => items.iter().for_each(|g| {
                    if let display::Draw::Glyphs { text, .. } = g {
                        inside.push_str(text)
                    }
                }),
                display::Draw::Glyphs { text, .. } => outside.push_str(text),
                _ => {}
            }
        }
        (inside.contains("Words"), outside.contains("Words"))
    };
    let page = display::page_display(&d, &l.pages[0], &display::DisplayOptions::default());
    assert_eq!(turned_texts(&page), (true, true), "the first box's lines stay upright, the second's turn");
    let shown = display::ItemDisplay::new(&d, &l.pages[0]);
    let items: Vec<display::Draw> = l.pages[0].items.iter().flat_map(|it| shown.draws(it, &Default::default())).collect();
    assert_eq!(turned_texts(&items), (true, true));
}

#[test]
fn a_clipped_line_in_a_turned_box_is_drawn_once_turned_and_clipped() {
    // Lines in a cell cut off at its edge (an exact-height row) inside a turned text box: drawn
    // once, clipped, inside the box's turn (it was drawn upright and clipped, and again turned).
    let mut d = Document::from_text("one");
    let text = "Words in the box.";
    let float = wordcraft_doc::para::Float { wrap: wordcraft_doc::para::Wrap::Square, x: 20.0, y: 100.0, rot: 30.0, ..Default::default() };
    let b = text_box_with(&mut d, 0, text, 144.0, 200.0, TextBody::default(), float);
    let l = lay(&d);
    let mut page = l.pages[0].clone();
    let in_box: Vec<usize> = page
        .items
        .iter()
        .enumerate()
        .filter(|(_, it)| matches!(it, Placed::Lines { story: StoryRef::Part(s), .. } if *s == b))
        .map(|(i, _)| i)
        .collect();
    // Its lines taken as ones in a clipped cell (table 5, row 0, cell 0).
    let Some(Placed::Lines { path, .. }) = in_box.first().and_then(|&i| page.items.get_mut(i)) else { panic!("the box has no lines") };
    *path = wordcraft_doc::Path(vec![5, 0, 0, 0]);
    let rect = Rect::new(0.0, 0.0, 1000.0, 1000.0);
    page.items.push(Placed::Cell {
        rect,
        covered: false,
        table: wordcraft_doc::Path(vec![5]),
        row: 0,
        cell: 0,
        story: StoryRef::Part(b),
        clip: true,
    });
    let draws = display::page_display(&d, &page, &display::DisplayOptions::default());
    let upright_clips = draws.iter().filter(|x| matches!(x, display::Draw::Clip { .. })).count();
    let turned_clips: usize = draws
        .iter()
        .map(|x| match x {
            display::Draw::Rotated { items, .. } => items.iter().filter(|g| matches!(g, display::Draw::Clip { .. })).count(),
            _ => 0,
        })
        .sum();
    assert_eq!((upright_clips, turned_clips), (0, 1));
}


const SPIN_GROUP_SIZE: f32 = 100.0;

fn group_story(group: Spin, member: Spin, body: TextBody) -> (DocLayout, u32, Spin) {
    let mut d = Document::from_text("x");
    let id = text_box(&mut d, 0, "Heading", 70.0, 15.0, body);
    let p = d.para_mut(StoryRef::Body, &Path::top(0)).unwrap();
    let mut shape = p.objects[0].clone();
    shape.float_mut().unwrap().set_spin(member);
    let mut grouped = InlineObject::Group {
        w: SPIN_GROUP_SIZE,
        h: SPIN_GROUP_SIZE,
        float: Default::default(),
        ch_w: SPIN_GROUP_SIZE,
        ch_h: SPIN_GROUP_SIZE,
        picture_fill: false,
        children: vec![wordcraft_doc::para::GroupChild { link: None, x: 15.0, y: 40.0, obj: shape }],
        canvas: None,
    };
    let float = grouped.float_mut().unwrap();
    float.set_spin(group);
    float.wrap = Wrap::InFrontOfText;
    p.objects[0] = grouped;
    let l = lay(&d);
    let painted = l.pages[0]
        .items
        .iter()
        .find_map(|it| match it {
            Placed::Shape { spin, .. } => Some(*spin),
            _ => None,
        })
        .unwrap();
    (l, id, painted)
}

#[test]
fn group_only_turns_text() {
    for (angle, expected) in [(90.0, TextDirection::Down), (270.0, TextDirection::Up)] {
        let (l, id, painted) = group_story(Spin::new(angle, false, false), Spin::default(), TextBody::default());
        assert_eq!(painted.deg, angle);
        assert_eq!(lines(&l, id)[0].2, expected, "group angle {angle}");
    }
}

#[test]
fn group_member_turns_text() {
    for (group, member, angle, expected) in [
        (90.0, 180.0, 270.0, TextDirection::Up),
        (270.0, 180.0, 90.0, TextDirection::Down),
        (90.0, 270.0, 0.0, TextDirection::Horizontal),
        (270.0, 90.0, 0.0, TextDirection::Horizontal),
    ] {
        let (l, id, painted) = group_story(Spin::new(group, false, false), Spin::new(member, false, false), TextBody::default());
        assert_eq!(painted.deg, angle);
        assert_eq!(lines(&l, id)[0].2, expected, "group {group}, member {member}");
    }
}

#[test]
fn group_flip_keeps_text() {
    for (group, member, angle, expected) in [
        (Spin::new(0.0, true, false), Spin::default(), 0.0, TextDirection::Horizontal),
        (Spin::new(0.0, true, false), Spin::new(90.0, false, false), 270.0, TextDirection::Up),
        (Spin::new(0.0, false, true), Spin::new(90.0, false, false), 270.0, TextDirection::Up),
        (Spin::new(0.0, true, true), Spin::new(90.0, false, false), 90.0, TextDirection::Down),
        (Spin::default(), Spin::new(90.0, true, false), 90.0, TextDirection::Down),
    ] {
        let (l, id, painted) = group_story(group, member, TextBody::default());
        assert_eq!(painted.deg, angle);
        assert_eq!(lines(&l, id)[0].2, expected, "group {group:?}, member {member:?}");
    }
}

#[test]
fn group_upright_text_stays() {
    for (group, member) in [
        (Spin::new(90.0, false, false), Spin::default()),
        (Spin::new(270.0, false, false), Spin::new(180.0, false, false)),
        (Spin::new(0.0, true, false), Spin::new(90.0, false, false)),
    ] {
        let (l, id, _) = group_story(group, member, TextBody { upright: true, ..Default::default() });
        assert_eq!(lines(&l, id)[0].2, TextDirection::Horizontal, "group {group:?}, member {member:?}");
    }
}

#[test]
fn embedded_shape_quarter_turn() {
    use wordcraft_doc::para::{Anchor, Float, Wrap};
    let mut base_tip = None;
    for rotation in [0.0, 90.0, 270.0] {
        let mut d = Document::from_text("Body");
        let id = text_box(&mut d, 0, "Box", 180.0, 140.0, TextBody::default());
        *d.para_mut(StoryRef::Body, &Path::top(0)).unwrap().objects[0].float_mut().unwrap() =
            Float { wrap: Wrap::InFrontOfText, h_rel: Anchor::Page, v_rel: Anchor::Page, x: 100.0, y: 150.0, rot: rotation, ..Default::default() };
        let float = Float {
            wrap: Wrap::InFrontOfText,
            h_rel: Anchor::Column,
            v_rel: Anchor::Paragraph,
            x: 30.0,
            y: 20.0,
            rot: 30.0,
            flip_h: true,
            ..Default::default()
        };
        let mut shape = super::tests::rect_shape(40.0, 20.0, float);
        if let InlineObject::Shape { kind, .. } = &mut shape {
            *kind = wordcraft_doc::para::ShapeKind::Arrow;
        }
        let pos = Pos { story: StoryRef::Part(id), path: Path::top(0), off: 0 };
        d.insert_object(&pos, shape, &Default::default()).unwrap();
        let l = lay(&d);
        let (rect, spin) = l.pages[0]
            .items
            .iter()
            .find_map(|it| match it {
                Placed::Shape { rect, spin, .. } if spin.flip_h => Some((*rect, *spin)),
                _ => None,
            })
            .unwrap();
        let drawn = display::page_display(&d, &l.pages[0], &Default::default());
        let tip = drawn
            .iter()
            .find_map(|it| match it {
                display::Draw::Rotated { cx, cy, spin, items } => items.iter().find_map(|it| match it {
                    display::Draw::Shape { rect, kind: wordcraft_doc::para::ShapeKind::Arrow, .. } => {
                        Some(spin.apply(*cx, *cy, rect.right(), rect.y + rect.h / 2.0))
                    }
                    _ => None,
                }),
                _ => None,
            })
            .unwrap();
        println!("outer={rotation}, embedded rect={rect:?}, spin={spin:?}, drawn arrow tip={tip:?}");
        let outer = frame_of(&l, id);
        let (cx, cy) = (outer.x + outer.w / 2.0, outer.y + outer.h / 2.0);
        if let Some((bx, by)) = base_tip {
            let delta = Spin::new(rotation, false, false).apply(0.0, 0.0, bx, by);
            let expected = (cx + delta.0, cy + delta.1);
            assert!((tip.0 - expected.0).hypot(tip.1 - expected.1) < 0.01, "drawn tip {tip:?}, expected {expected:?}");
        } else {
            base_tip = Some((tip.0 - cx, tip.1 - cy));
        }
        assert_eq!((rect.w, rect.h), (40.0, 20.0), "keep the drawing's unrotated frame");
        assert_eq!(spin, Spin::new(rotation + 30.0, true, false));
        let hit = l.object(&pos, 0).unwrap();
        assert_eq!(hit.rect, rect);
        assert_eq!(hit.spin, spin);
        assert!(drawn.iter().any(|it| matches!(it, display::Draw::Rotated { spin: s, .. } if *s == spin)));
    }
}

/// An inline picture in a text box keeps its declared size when the box is narrower (Word lets
/// it run past the box's margins) — with the test fonts, as layout tests use.
#[test]
fn picture_in_box_keeps_its_size_with_test_fonts() {
    crate::test_fonts();
    super::box_picture_keeps_its_size();
}

/// The clip rects (outermost first) a `w` × `h` rectangle shape is drawn in, if it is drawn.
fn clips_around(draws: &[display::Draw], w: f32, h: f32) -> Option<Vec<Rect>> {
    for d in draws {
        match d {
            display::Draw::Shape { rect, kind: wordcraft_doc::para::ShapeKind::Rectangle, .. }
                if (rect.w - w).abs() < 0.1 && (rect.h - h).abs() < 0.1 =>
            {
                return Some(Vec::new());
            }
            display::Draw::Clip { rect, items } => {
                if let Some(mut found) = clips_around(items, w, h) {
                    found.insert(0, *rect);
                    return Some(found);
                }
            }
            display::Draw::Figure { draws: items, .. } | display::Draw::Turned { items, .. } | display::Draw::Rotated { items, .. } => {
                if let Some(found) = clips_around(items, w, h) {
                    return Some(found);
                }
            }
            _ => {}
        }
    }
    None
}

/// A text box cuts its text off at its edges, as Word does: a 400 pt picture kept at its size in
/// a 144 × 72 pt box is drawn inside a clip that is the box's frame, not across the page. A body
/// picture wider than the page is not clipped by any box.
#[test]
fn picture_in_box_is_clipped_to_the_box() {
    crate::test_fonts();
    let mut d = Document::from_text("Before");
    let id = text_box(&mut d, 0, "", 144.0, 72.0, TextBody::default());
    if let Some(part) = d.parts.get_mut(&id)
        && let Some(Block::Para(p)) = part.blocks.get_mut(0).map(Arc::make_mut)
    {
        p.insert_object(0, super::picture(400.0, 100.0, Default::default()), &Default::default()).unwrap();
    }
    let l = lay(&d);
    let frame = l.pages[0]
        .items
        .iter()
        .find_map(|it| match it {
            Placed::Object { rect, text_box: Some(t), .. } if *t == id => Some(*rect),
            _ => None,
        })
        .expect("the box");
    assert!((frame.w - 144.0).abs() < 0.1 && (frame.h - 72.0).abs() < 0.1, "{frame:?}");
    let draws = display::page_display(&d, &l.pages[0], &Default::default());
    let clips = clips_around(&draws, 400.0, 100.0).expect("the picture, at its size");
    assert_eq!(clips.last(), Some(&frame), "clipped to the box: {clips:?}");

    let mut body = Document::from_text("");
    if let Some(Block::Para(p)) = body.body.get_mut(0).map(Arc::make_mut) {
        p.insert_object(0, super::picture(1000.0, 100.0, Default::default()), &Default::default()).unwrap();
    }
    let l = lay(&body);
    let draws = display::page_display(&body, &l.pages[0], &Default::default());
    let clips = clips_around(&draws, 1000.0, 100.0).expect("the body picture, at its size");
    assert!(clips.iter().all(|c| c.w >= l.pages[0].w - 0.1), "no box clips a body picture: {clips:?}");
}

#[test]
fn dont_vertically_align_in_text_boxes_puts_the_text_at_the_top_before_mode_15() {
    crate::test_fonts();
    // The first line's offset from the box top for a box aligned `anchor`.
    let gap = |anchor: VAlign, flag: bool, mode: u32| {
        let mut d = Document::from_text("x");
        d.settings.do_not_vert_align_in_txbx = flag;
        d.settings.compat_mode = mode;
        let id = text_box(&mut d, 0, "Hi", 144.0, 144.0, TextBody { anchor, ..Default::default() });
        let l = lay(&d);
        lines(&l, id)[0].1 - frame_of(&l, id).y
    };
    for mode in [11, 14] {
        let top = gap(VAlign::Top, true, mode);
        for anchor in [VAlign::Center, VAlign::Bottom] {
            assert!((gap(anchor, true, mode) - top).abs() < 0.5, "mode {mode} {anchor:?}: at the top");
            assert!(gap(anchor, false, mode) > top + 20.0, "mode {mode} {anchor:?} without the flag: lower");
        }
    }
    let top = gap(VAlign::Top, true, 15);
    for anchor in [VAlign::Center, VAlign::Bottom] {
        assert!(gap(anchor, true, 15) > top + 20.0, "mode 15 ignores the flag: {anchor:?}");
    }
}

/// In a text box, from Word 2013's layout on, Word measures the indent of a table in a cell from
/// the cell's edge, not from the cell's text: the nested table's edge sits the indent (never
/// less than nothing) and half of each of the two lines, the cell's and its own, after the
/// cell's edge (#6615). Measured in Word for Windows: with a 6.6 pt indent and 0.5 pt lines
/// the nested table's line is 7.08 pt right of the cell's line whether the cell's margin is 0,
/// 5.4 or 10 pt, and in the body 12.25 pt (the cell's 5.4 pt margin, the indent and half its
/// own line).
#[test]
fn a_table_in_a_cell_of_a_text_box_starts_from_the_cells_edge() {
    crate::test_fonts();
    use std::sync::Arc;
    use wordcraft_doc::props::{Border, Borders};
    use wordcraft_doc::{Block, Table};
    // How far the nested table's first cell starts after the left edge of the cell it is in.
    let offset = |in_box: bool, indent: f32, margin: f32, line: f32, mode: u32| {
        let text = |s: &str| para_block(Paragraph::with_text(s, Default::default()));
        let mut inner = Table::new(1, 2, 200.0);
        inner.props.indent = Some(indent);
        inner.props.borders = Some(Borders::all(Border::single(0.5)));
        let mut outer = Table::new(1, 2, 400.0);
        outer.props.borders = Some(Borders::all(Border::single(line)));
        outer.props.cell_margins = Some([0.0, margin, 0.0, margin]);
        outer.rows[0].cells[1].blocks = vec![text("outer"), Arc::new(Block::Table(inner)), text("")];
        let mut d = Document::from_text("Body");
        d.settings.compat_mode = mode;
        let story = if in_box {
            let id = text_box(&mut d, 0, "", 440.0, 120.0, TextBody::default());
            d.parts.get_mut(&id).unwrap().blocks = vec![Arc::new(Block::Table(outer)), text("")];
            StoryRef::Part(id)
        } else {
            d.insert_block(StoryRef::Body, &Path::top(0), Block::Table(outer)).unwrap();
            StoryRef::Body
        };
        let l = lay(&d);
        let left = |depth: usize, index: usize| {
            l.pages[0]
                .items
                .iter()
                .find_map(|i| match i {
                    Placed::Cell { rect, table, cell, story: s, .. } if *s == story && table.0.len() == depth && *cell == index => Some(rect.x),
                    _ => None,
                })
                .unwrap()
        };
        left(4, 0) - left(1, 1)
    };
    let close = |got: f32, want: f32, what: &str| assert!((got - want).abs() < 0.01, "{what}: {got}, expected {want}");
    // In a text box: the indent and half of each line after the cell's edge, whatever the cell's margin.
    for margin in [0.0, 5.4, 10.0] {
        close(offset(true, 6.6, margin, 0.5, 15), 6.6 + 0.25 + 0.25, &format!("a {margin} pt margin"));
    }
    close(offset(true, 6.6, 5.4, 3.0, 15), 6.6 + 1.5 + 0.25, "a 3 pt line on the cell");
    close(offset(true, 6.6, 5.4, 0.0, 15), 6.6 + 0.25, "no line on the cell");
    close(offset(true, 0.0, 5.4, 0.5, 15), 0.5, "no indent");
    close(offset(true, -5.0, 5.4, 0.5, 15), 0.5, "a negative indent");
    // In the body the table keeps to the cell's text.
    close(offset(false, 6.6, 5.4, 0.5, 15), 5.4 + 6.6 + 0.25, "in the body");
    // Before Word 2013's layout a text box is like the body.
    close(offset(true, 6.6, 5.4, 0.5, 14), offset(false, 6.6, 5.4, 0.5, 14), "in compatibility mode 14");
}
