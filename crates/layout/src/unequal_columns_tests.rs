//! Unequal columns (#2382): a paragraph overflowing from one column into another of a different
//! width is broken again for each column it lands in.

use super::*;

/// Lay out a synthetic document with a fresh cache and default layout options.
fn lay(doc: &Document) -> DocLayout {
    let mut c = LayoutCache::new();
    layout(doc, &mut c, &LayoutOptions::default())
}

/// Where a line's text ends (its last non-space cluster's right edge; trailing spaces may hang
/// past the margin), relative to the column.
fn ink_end(pl: &ParaLayout, ln: &para::Line) -> f32 {
    (ln.c0..ln.c1)
        .filter_map(|k| {
            let c = pl.clusters.get(k)?;
            (c.kind != para::ClKind::Space).then_some(ln.xs.get(k - ln.c0)? + c.adv)
        })
        .fold(0.0, f32::max)
}

/// Unequal columns (#2382): one long paragraph running through three columns of 100, 250 and
/// 100 pt is broken again for each column it overflows into, narrow to wide and wide to narrow:
/// every line's ink stays inside its own column.
#[test]
fn a_paragraph_through_three_unequal_columns_keeps_each_columns_width() {
    let text: String = (0..560).map(|i| format!("word{} ", i % 37)).collect();
    let mut d = Document::from_text(text.trim_end());
    d.last_section.columns =
        wordcraft_doc::section::Columns { count: 3, space: 18.0, separator: false, widths: vec![(100.0, 18.0), (250.0, 18.0), (100.0, 0.0)] };
    WIDTH_RELAYS.with(|c| c.set(0));
    let l = lay(&d);
    let relays = WIDTH_RELAYS.with(|c| c.get());
    let body_x = l.pages[0].body.x;
    let cols: Vec<(f32, f32)> = d.last_section.column_boxes().iter().map(|(x, w)| (body_x + x, *w)).collect();
    assert_eq!(cols.len(), 3, "three columns: {cols:?}");
    let mut seen = [0usize; 3];
    for it in &l.pages[0].items {
        let Placed::Lines { story: StoryRef::Body, path, para, l0, l1, x, .. } = it else { continue };
        if path.0 != [0] {
            continue;
        }
        let ci = cols.iter().position(|(cx, _)| (x - cx).abs() < 0.5).expect("a piece starts at a column's left edge");
        let (cx, cw) = cols[ci];
        for line in (*l0..*l1).filter_map(|li| para.lines.get(li)) {
            seen[ci] += 1;
            let right = x + ink_end(para, line);
            assert!(right <= cx + cw + 0.5, "column {ci} ({cx}, {cw}): a line ends at {right}, past its right edge");
            assert!(x + line.xs.first().copied().unwrap_or(0.0) >= cx - 0.5, "column {ci}: a line starts left of it");
        }
    }
    assert!(seen.iter().all(|n| *n > 0), "the paragraph runs through all three columns: {seen:?}");
    assert!(relays >= 2, "laid out again for the wide column and again for the narrow one: {relays}");
    // The wide column's lines use its width, not the narrow first column's.
    let widest = l.pages[0]
        .items
        .iter()
        .filter_map(|it| match it {
            Placed::Lines { story: StoryRef::Body, para, l0, l1, x, .. } if (x - cols[1].0).abs() < 0.5 => {
                (*l0..*l1).filter_map(|li| para.lines.get(li)).map(|ln| ink_end(para, ln)).reduce(f32::max)
            }
            _ => None,
        })
        .fold(0.0, f32::max);
    assert!(widest > 200.0, "the wide column's lines are broken for 250 pt: {widest}");
}
