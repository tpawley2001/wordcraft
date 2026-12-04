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

/// A newsletter-like page (#2382): a one-column heading, then a continuous section of three
/// unequal columns (99.2, 207 and 201.6 pt, as Word's Left preset with a third column) whose text
/// fills the first page to the bottom margin, then goes on on the second page, and a continuous
/// two-column section after it. A paragraph running from the 207 pt column into the 201.6 pt one
/// goes on there from where the column before stopped: its lines there are the ones it had, as
/// they fit the narrower column too. Laying the whole paragraph out at 201.6 pt instead and
/// cutting the line the overflow falls in opened the third column with a short line, so the
/// column's last paragraph lost its last line, widow control took two lines to the next page, and
/// the document grew a page.
#[test]
fn a_paragraph_running_into_a_narrower_column_goes_on_from_where_it_stopped() {
    use wordcraft_doc::section::{Columns, SectionProps, SectionStart};
    // In the default font a line holds 16 `xx` at 207 pt but 15 at 201.6 pt, and three
    // `abcdefghij` at either width (one at 99.2 pt).
    let words = |w: &str, n: usize| vec![w; n].join(" ");
    let doc = |m: usize| {
        let (r, p) = (2, 4);
        let paras = [
            "Newsletter".to_string(),
            // The first column: one word a line, `m` lines.
            words("abcdefghij", m),
            // Fills the second column with `m` lines of `xx` and runs `r` lines into the third.
            format!("{} {}", words("xx", 16 * m), words("abcdefghij", 3 * r)),
            words("abcdefghij", 3 * (m - r - p)),
            // The third column's last paragraph, ending at the bottom margin.
            words("abcdefghij", 3 * p),
            words("abcdefghij", 12),
            words("abcdefghij", 9),
            words("abcdefghij", 8),
            words("abcdefghij", 6),
        ];
        let mut d = Document::from_text(&paras.join("\n"));
        // No space between paragraphs: the columns are whole lines.
        for i in 0..paras.len() {
            let props = &mut d.para_mut(StoryRef::Body, &Path::top(i)).unwrap().props;
            (props.space_before, props.space_after) = (Some(0.0), Some(0.0));
        }
        let geometry = |s: &mut SectionProps| {
            (s.page_w, s.page_h) = (612.0, 792.0);
            (s.margin_left, s.margin_right, s.margin_top, s.margin_bottom) = (40.3, 31.5, 40.3, 40.5);
        };
        let mut a = SectionProps::default();
        geometry(&mut a);
        let mut b = SectionProps { start: SectionStart::Continuous, ..Default::default() };
        geometry(&mut b);
        b.columns = Columns { count: 3, space: 13.5, separator: false, widths: vec![(99.2, 13.5), (207.0, 18.9), (201.6, 0.0)] };
        let mut c = SectionProps { start: SectionStart::Continuous, ..Default::default() };
        geometry(&mut c);
        c.columns = Columns { count: 2, space: 47.5, separator: false, widths: vec![(245.5, 47.5), (247.2, 0.0)] };
        d.para_mut(StoryRef::Body, &Path::top(0)).unwrap().section = Some(Box::new(a));
        d.para_mut(StoryRef::Body, &Path::top(6)).unwrap().section = Some(Box::new(b));
        d.last_section = c;
        d
    };
    // Where the three columns start, and the line height (every line of the section is alike).
    let pieces = |l: &DocLayout, block: u32| -> Vec<(usize, f32, f32, f32, usize, usize)> {
        l.pages
            .iter()
            .enumerate()
            .flat_map(|(pi, pg)| pg.items.iter().map(move |it| (pi, it)))
            .filter_map(|(pi, it)| match it {
                Placed::Lines { story: StoryRef::Body, path, para, l0, l1, x, y, .. } if path.0 == [block] => {
                    Some((pi, *x, *y, para.lines.first()?.height, *l0, *l1))
                }
                _ => None,
            })
            .collect()
    };
    let probe = lay(&doc(20));
    let &(_, _, top, h, _, _) = pieces(&probe, 1).first().expect("the first column's paragraph");
    let bottom = 792.0 - 40.5;
    let m = ((bottom - top) / h + 0.001).floor() as usize;
    assert!(m > 8, "room for the fixture's paragraphs: {m} lines from {top}, {h} apart");

    let l = lay(&doc(m));
    let body_x = l.pages[0].body.x;
    let col3 = body_x + 99.2 + 13.5 + 207.0 + 18.9;
    let col2 = body_x + 99.2 + 13.5;
    let first = pieces(&l, 1);
    assert!(first.len() == 1 && (first[0].1 - body_x).abs() < 0.5, "the first column holds its paragraph whole: {first:?}");
    let running = pieces(&l, 2);
    assert!(
        running.iter().any(|e| e.0 == 0 && (e.1 - col2).abs() < 0.5) && running.iter().any(|e| e.0 == 0 && (e.1 - col3).abs() < 0.5),
        "a paragraph runs from the second column into the third: {running:?}"
    );
    // The third column's last paragraph ends on the bottom line, `m` lines down the column,
    // whole on the first page.
    let last = pieces(&l, 4);
    let [(0, x, y, _, l0, l1)] = last[..] else { panic!("the third column's last paragraph is one piece on page 1: {last:?}") };
    assert!((x - col3).abs() < 0.5, "in the third column: {last:?}");
    let last_line = y + (l1 - l0 - 1) as f32 * h;
    let expected = top + (m - 1) as f32 * h;
    assert!((last_line - expected).abs() < 0.05, "the third column's last line is at {last_line}, not on its bottom line {expected}");
    assert_eq!(l.pages.len(), 2, "the section's rest and the two-column section fit the second page");
}

/// Unequal columns (#2382): a hostile section of the most (45) tiny columns of alternating widths,
/// over many pages (thousands of column changes), lays its one paragraph out again a bounded
/// number of times, not once per column.
#[test]
fn width_relays_are_bounded_over_thousands_of_unequal_columns() {
    let text: String = (0..15000).map(|i| format!("w{i} ")).collect();
    let mut d = Document::from_text(text.trim_end());
    let widths: Vec<(f32, f32)> = (0..45).map(|i| (if i % 2 == 0 { 18.0 } else { 20.0 }, 0.1)).collect();
    d.last_section.columns = wordcraft_doc::section::Columns { count: 45, space: 0.1, separator: false, widths };
    WIDTH_RELAYS.with(|c| c.set(0));
    let l = lay(&d);
    let columns = l.pages.len() * 45;
    assert!(columns > 1000, "the paragraph runs through thousands of columns: {} pages", l.pages.len());
    let relays = WIDTH_RELAYS.with(|c| c.get());
    assert!(relays <= 64, "at most 64 width relays for the paragraph: {relays}");
}

/// Unequal columns (#2382): a word wider than the narrow column it overflows into still goes on
/// at the column's top (broken there, as in any column), not far down the page below the area
/// that keeps the lines narrow.
#[test]
fn a_word_wider_than_the_narrower_column_stays_at_its_top() {
    let long = "x".repeat(60);
    let text: String = (0..400).map(|i| if i % 7 == 3 { format!("{long} ") } else { format!("word{} ", i % 37) }).collect();
    let mut d = Document::from_text(text.trim_end());
    d.last_section.columns =
        wordcraft_doc::section::Columns { count: 3, space: 18.0, separator: false, widths: vec![(100.0, 18.0), (250.0, 18.0), (100.0, 0.0)] };
    let l = lay(&d);
    let page_h = d.last_section.page_h;
    for (pi, pg) in l.pages.iter().enumerate() {
        for it in &pg.items {
            let Placed::Lines { story: StoryRef::Body, para, l0, l1, y, .. } = it else { continue };
            let first = para.lines.get(*l0).map_or(0.0, |ln| ln.top);
            for ln in (*l0..*l1).filter_map(|li| para.lines.get(li)) {
                let top = y + ln.top - first;
                assert!(top.is_finite() && top < page_h, "page {pi}: a line at {top}, off the page");
            }
        }
    }
}

/// A newsletter-like page (#2382) whose three-column section runs a little onto the second page,
/// where it is balanced before a continuous two-column section: section B's last paragraph fills
/// the 201.6 pt column to the bottom of the first page, and its last two lines go on in the 99.2
/// pt column of the second page. Balanced, they take one line of the three columns: the 99.2 pt
/// column holds a part, the 207 pt one the rest, from where the 99.2 pt column stopped. Laying the
/// whole paragraph out at 207 pt and cutting the line the rest starts in left a short tail line
/// there, so the balanced columns took two lines, the two-column section after them started a
/// line lower and the document grew a third page.
#[test]
fn a_balanced_overflow_through_narrow_and_wide_columns_stays_inside_them() {
    use wordcraft_doc::section::{Columns, SectionProps, SectionStart};
    // In the default font a line holds 16 `xx` at 207 pt but 15 at 201.6 pt, and three
    // `abcdefghij` at either width (one at 99.2 pt).
    let words = |w: &str, n: usize| vec![w; n].join(" ");
    // `m` lines a column on the first page, `rows` lines in each column of section C.
    let doc = |m: usize, rows: usize| {
        let r = 2;
        // Section B's last paragraph: 9 lines of 15 `xx` on the first page, 2 on the second.
        let last = words("xx", 15 * 11);
        let mut paras = vec![
            "Newsletter".to_string(),
            // The first column: two paragraphs, one word a line.
            words("abcdefghij", m / 2),
            words("abcdefghij", m - m / 2),
            // The second column: a paragraph of 4 lines, then one filling it and running `r`
            // lines into the third.
            words("abcdefghij", 3 * 4),
            format!("{} {}", words("xx", 16 * (m - 4)), words("abcdefghij", 3 * r)),
            // The third column: a paragraph, then the last one, ending at the bottom margin.
            words("abcdefghij", 3 * (m - r - 9)),
            last,
        ];
        let b_end = paras.len() - 1;
        paras.extend((0..2 * rows).map(|_| "c".to_string()));
        let mut d = Document::from_text(&paras.join("\n"));
        // Word 2010's layout: from Word 2013's (mode 15) strict widow/orphan control while
        // balancing keeps the two-line tail together (#6821), which this test is not about.
        d.settings.compat_mode = 14;
        // No space between paragraphs: the columns are whole lines.
        for i in 0..paras.len() {
            let props = &mut d.para_mut(StoryRef::Body, &Path::top(i)).unwrap().props;
            (props.space_before, props.space_after) = (Some(0.0), Some(0.0));
        }
        let geometry = |s: &mut SectionProps| {
            (s.page_w, s.page_h) = (612.0, 792.0);
            (s.margin_left, s.margin_right, s.margin_top, s.margin_bottom) = (40.3, 31.5, 40.3, 40.5);
        };
        let mut a = SectionProps::default();
        geometry(&mut a);
        let mut b = SectionProps { start: SectionStart::Continuous, ..Default::default() };
        geometry(&mut b);
        b.columns = Columns { count: 3, space: 13.5, separator: false, widths: vec![(99.2, 13.5), (207.0, 18.9), (201.6, 0.0)] };
        let mut c = SectionProps { start: SectionStart::Continuous, ..Default::default() };
        geometry(&mut c);
        c.columns = Columns { count: 2, space: 47.5, separator: false, widths: vec![(245.5, 47.5), (247.2, 0.0)] };
        d.para_mut(StoryRef::Body, &Path::top(0)).unwrap().section = Some(Box::new(a));
        d.para_mut(StoryRef::Body, &Path::top(b_end)).unwrap().section = Some(Box::new(b));
        d.last_section = c;
        (d, b_end)
    };
    let pieces = |l: &DocLayout, block: usize| -> Vec<(usize, f32, f32, f32, usize, usize)> {
        l.pages
            .iter()
            .enumerate()
            .flat_map(|(pi, pg)| pg.items.iter().map(move |it| (pi, it)))
            .filter_map(|(pi, it)| match it {
                Placed::Lines { story: StoryRef::Body, path, para, l0, l1, x, y, .. } if path.0 == [block as u32] => {
                    Some((pi, *x, *y, para.lines.first()?.height, *l0, *l1))
                }
                _ => None,
            })
            .collect()
    };
    let probe = lay(&doc(20, 1).0);
    let &(_, _, top, h, _, _) = pieces(&probe, 1).first().expect("the first column's first paragraph");
    let bottom = 792.0 - 40.5;
    let m = ((bottom - top) / h + 0.001).floor() as usize;
    assert!(m > 12, "room for the fixture's paragraphs: {m} lines from {top}, {h} apart");
    // Section C starts two lines below the second page's top and fills both its columns there.
    let rows = ((bottom - 40.3 - 2.0 * h) / h + 0.001).floor() as usize;
    let (d, b_end) = doc(m, rows);
    let l = lay(&d);
    let body_x = l.pages[0].body.x;
    let (col2, col3) = (body_x + 99.2 + 13.5, body_x + 99.2 + 13.5 + 207.0 + 18.9);
    let running = pieces(&l, 4);
    assert!(
        running.iter().any(|e| e.0 == 0 && (e.1 - col2).abs() < 0.5) && running.iter().any(|e| e.0 == 0 && (e.1 - col3).abs() < 0.5),
        "a paragraph runs from the second column into the third: {running:?}"
    );
    // The last paragraph: 9 lines in the third column of the first page, the three left on the
    // second page balanced over the narrow and the wide column, two and one as Word splits a
    // three-line tail in Word 2010's layout (#6830), each line inside its column.
    let last = pieces(&l, b_end);
    assert!(last.iter().any(|e| e.0 == 0 && (e.1 - col3).abs() < 0.5 && e.5 - e.4 == 9), "9 lines on the first page: {last:?}");
    let rest: Vec<_> = last.iter().filter(|e| e.0 == 1).collect();
    assert!(rest.iter().all(|e| (e.2 - 40.3).abs() < 0.05), "the rest starts each column at the top: {last:?}");
    assert_eq!(rest.iter().map(|e| e.5 - e.4).collect::<Vec<_>>(), [2, 1], "the rest is balanced over two columns: {last:?}");
    let cols: Vec<(f32, f32)> = d.last_section.column_boxes().iter().map(|(x, w)| (body_x + x, *w)).collect();
    assert!(!cols.is_empty());
    for it in &l.pages[1].items {
        let Placed::Lines { story: StoryRef::Body, path, para, l0, l1, x, .. } = it else { continue };
        if path.0 != [b_end as u32] {
            continue;
        }
        let edges = [(body_x, 99.2), (col2, 207.0), (col3, 201.6)];
        let (cx, cw) = edges.into_iter().find(|(cx, _)| (x - cx).abs() < 0.5).expect("a piece starts at a column's left edge");
        for line in (*l0..*l1).filter_map(|li| para.lines.get(li)) {
            let right = x + ink_end(para, line);
            assert!(right <= cx + cw + 0.5, "a line of the rest ends at {right}, past its column ({cx}, {cw})");
        }
    }
    let c_top = pieces(&l, b_end + 1);
    assert!(
        c_top.first().is_some_and(|e| e.0 == 1 && (e.2 - (40.3 + 2.0 * h)).abs() < 0.05),
        "section C starts two lines down the second page: {c_top:?}"
    );
    assert_eq!(l.pages.len(), 2, "section B's rest and section C fit the second page");
}
