//! Below compatibility mode 15, paragraphs joined at a hidden paragraph mark (Word's style
//! separator) keep their own box and shading: the shared first line takes the first paragraph's,
//! the lines after it the second paragraph's (Microsoft 365 Word 16.0.20625, files in
//! compatibility mode 12, Letter, 1 in margins: "Heading." with a hidden mark, then body text
//! wrapping to three lines, then an unbordered paragraph). Mode 15 boxes and shades all three.
use crate::*;
use wordcraft_doc::para_block;
use wordcraft_doc::props::{Border, Borders, LineSpacing};

const BODY: &str = " Body text that runs on after the heading on the same line and is long enough to wrap \
onto a second and a third line so that we can see where the bottom border of the heading paragraph goes.";

fn chr() -> CharProps {
    CharProps { font: Some("Arial".into()), size: Some(12.0), ..Default::default() }
}

#[derive(Clone, Copy, PartialEq)]
enum Look {
    Plain,
    Boxed,
    Shaded,
}

fn para(text: &str, look: Look) -> Paragraph {
    let mut p = Paragraph::with_text(text, chr());
    p.props.space_before = Some(0.0);
    p.props.space_after = Some(0.0);
    p.props.line_spacing = Some(LineSpacing::Multiple(1.0));
    match look {
        Look::Plain => {}
        Look::Boxed => {
            let b = Some(Border::single(0.5));
            p.props.borders = Some(Borders { top: b, left: b, bottom: b, right: b, ..Default::default() });
        }
        Look::Shaded => p.props.shading = Some(Rgb(0xD9, 0xD9, 0xD9)),
    }
    p.mark = chr();
    p
}

fn lay(mode: u32, first: Look, second: Look) -> DocLayout {
    let mut d = Document::new();
    d.settings.compat_mode = mode;
    let mut head = para("Heading.", first);
    head.mark.hidden = Some(true);
    d.body = vec![para_block(head), para_block(para(BODY, second)), para_block(para("Next paragraph.", Look::Plain))];
    crate::test_fonts();
    layout(&d, &mut LayoutCache::new(), &LayoutOptions::default())
}

/// The top and bottom of each body line on page 1, top to bottom (the shared line once, though
/// each paragraph on it draws its own part).
fn lines(l: &DocLayout) -> Vec<(f32, f32)> {
    let mut out: Vec<(f32, f32)> = l.pages[0]
        .items
        .iter()
        .filter_map(|it| match it {
            Placed::Lines { story: StoryRef::Body, para, l0, l1, y, .. } => {
                let t0 = para.lines.get(*l0)?.top;
                Some(para.lines.get(*l0..*l1)?.iter().map(move |ln| (y + ln.top - t0, y + ln.top - t0 + ln.height)).collect::<Vec<_>>())
            }
            _ => None,
        })
        .flatten()
        .collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.dedup_by(|a, b| (a.0 - b.0).abs() < 0.01);
    out
}

/// Horizontal rules (y) and vertical rules (top, bottom) on page 1.
fn rules(l: &DocLayout) -> (Vec<f32>, Vec<(f32, f32)>) {
    let (mut h, mut v) = (Vec::new(), Vec::new());
    for it in &l.pages[0].items {
        if let Placed::Rule { x0, y0, x1, y1, .. } = it {
            if (y0 - y1).abs() < 0.01 {
                h.push(*y0);
            } else if (x0 - x1).abs() < 0.01 {
                v.push((y0.min(*y1), y0.max(*y1)));
            }
        }
    }
    (h, v)
}

/// The vertical extent of each shading fill on page 1.
fn fills(l: &DocLayout) -> Vec<(f32, f32)> {
    l.pages[0].items.iter().filter_map(|it| if let Placed::Fill { rect, .. } = it { Some((rect.y, rect.y + rect.h)) } else { None }).collect()
}

/// Whether band `(a, b)` covers the middle of line `ln`.
fn covers((a, b): (f32, f32), ln: (f32, f32)) -> bool {
    let mid = (ln.0 + ln.1) / 2.0;
    a < mid && mid < b
}

#[test]
fn mode14_first_paragraphs_box_goes_around_the_shared_line_only() {
    let l = lay(14, Look::Boxed, Look::Plain);
    let ls = lines(&l);
    assert!(ls.len() >= 4, "three joined lines and the next paragraph: {ls:?}");
    let (h, v) = rules(&l);
    assert_eq!(h.len(), 1, "a top rule only, no rule below: {h:?}");
    assert!(h[0] < ls[0].0, "the top rule is above line 1: {h:?} vs {:?}", ls[0]);
    assert_eq!(v.len(), 2, "a left and a right line: {v:?}");
    for s in &v {
        assert!(covers(*s, ls[0]), "a side line beside line 1: {s:?}");
        assert!(!covers(*s, ls[1]) && !covers(*s, ls[2]), "no side line beside lines 2-3: {s:?} {ls:?}");
    }
    // Mode 15 boxes all three lines.
    let m15 = lay(15, Look::Boxed, Look::Plain);
    let (h15, v15) = rules(&m15);
    let ls15 = lines(&m15);
    assert_eq!(h15.len(), 2, "mode 15: top and bottom rules: {h15:?}");
    assert!(v15.iter().all(|s| covers(*s, ls15[0]) && covers(*s, ls15[2])), "mode 15: side lines along all three lines: {v15:?}");
}

#[test]
fn mode14_first_paragraphs_shading_covers_the_shared_line_only() {
    let l = lay(14, Look::Shaded, Look::Plain);
    let ls = lines(&l);
    let f = fills(&l);
    assert!(f.iter().any(|s| covers(*s, ls[0])), "line 1 shaded: {f:?}");
    assert!(!f.iter().any(|s| covers(*s, ls[1]) || covers(*s, ls[2])), "lines 2-3 not shaded: {f:?} {ls:?}");
    let m15 = lay(15, Look::Shaded, Look::Plain);
    let ls15 = lines(&m15);
    assert!(fills(&m15).iter().any(|s| covers(*s, ls15[2])), "mode 15 shades line 3 too");
}

#[test]
fn mode14_second_paragraphs_shading_covers_its_own_lines() {
    let l = lay(14, Look::Plain, Look::Shaded);
    let ls = lines(&l);
    let f = fills(&l);
    assert!(!f.iter().any(|s| covers(*s, ls[0])), "line 1 not shaded: {f:?}");
    assert!(f.iter().any(|s| covers(*s, ls[1])) && f.iter().any(|s| covers(*s, ls[2])), "lines 2-3 shaded: {f:?} {ls:?}");
    assert!(!f.iter().any(|s| covers(*s, ls[3])), "the next paragraph not shaded: {f:?}");
    assert!(fills(&lay(15, Look::Plain, Look::Shaded)).is_empty(), "mode 15 shades nothing");
}
