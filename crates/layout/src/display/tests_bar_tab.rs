//! Bar tab rules against the laid-out lines, whatever the fonts: each covers its line's box, and a
//! right-to-left paragraph measures the bar from the column's right edge, as its tab stops are.

use super::*;
use crate::{LayoutCache, LayoutOptions};
use wordcraft_doc::props::{LineSpacing, TabAlign, TabLeader, TabStop};
use wordcraft_doc::{CharProps, Paragraph, para_block};

fn page(bidi: bool) -> (Vec<Draw>, Vec<(f32, f32)>, Rect) {
    crate::test_fonts();
    let mut p = Paragraph::with_text(&"word ".repeat(40), CharProps { size: Some(12.0), ..Default::default() });
    p.props.space_before = Some(0.0);
    p.props.space_after = Some(0.0);
    p.props.line_spacing = Some(LineSpacing::Multiple(1.0));
    p.props.bidi = Some(bidi);
    p.props.tabs = Some(vec![TabStop { pos: 144.0, align: TabAlign::Bar, leader: TabLeader::None }]);
    let mut d = Document::new();
    d.body = vec![para_block(p)];
    let l = crate::layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
    let pg = &l.pages[0];
    let mut boxes = Vec::new();
    for it in &pg.items {
        if let crate::Placed::Lines { para, l0, l1, y, .. } = it
            && let Some(first) = para.lines.get(*l0)
        {
            for line in para.lines.get(*l0..*l1).unwrap_or_default() {
                let top = y + line.top - first.top;
                boxes.push((top, top + line.height));
            }
        }
    }
    (page_display(&d, pg, &DisplayOptions::default()), boxes, pg.body)
}

fn rules(items: &[Draw]) -> Vec<(f32, f32, f32)> {
    items
        .iter()
        .filter_map(|it| match it {
            Draw::Line { x0, y0, x1, y1, .. } if (x0 - x1).abs() < 0.01 && (y1 - y0).abs() > 1.0 => Some((*x0, y0.min(*y1), y0.max(*y1))),
            _ => None,
        })
        .collect()
}

#[test]
fn each_rule_covers_its_line() {
    let (items, boxes, body) = page(false);
    let r = rules(&items);
    assert!(boxes.len() > 1 && r.len() == boxes.len(), "a rule per line: {r:?} {boxes:?}");
    for ((x, t, b), (lt, lb)) in r.iter().zip(&boxes) {
        assert!((x - (body.x + 144.0)).abs() < 0.01, "from the column's left edge: {x}");
        assert!((t - lt).abs() < 0.01 && (b - lb).abs() < 0.01, "the line's box: {t}..{b} vs {lt}..{lb}");
    }
}

#[test]
fn a_right_to_left_paragraph_measures_the_bar_from_the_right_edge() {
    let (items, _, body) = page(true);
    let r = rules(&items);
    assert!(!r.is_empty());
    assert!(r.iter().all(|(x, ..)| (x - (body.x + body.w - 144.0)).abs() < 0.01), "{r:?} in {body:?}");
}
