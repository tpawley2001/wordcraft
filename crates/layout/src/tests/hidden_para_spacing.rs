//! A paragraph whose text and mark are all hidden (`w:vanish`, hidden text not shown) takes no
//! room, and Word spaces the paragraphs before and after it exactly as if they touched: the
//! hidden paragraph's own space before / after counts for nothing, and the paragraph after it
//! merges its space before with the paragraph *before* the hidden one (plain spacing, the HTML
//! automatic-spacing collapse, contextual spacing). Measured in Microsoft 365 Word's PDFs of RTF
//! probes (a hidden paragraph between `\sa240` and `\sb240`, between `\saauto1` and `\sbauto1`,
//! and one with its own `\sb120\sa360`: every gap equals the gap without it) and a DOCX file with
//! a hidden "z-Top of Form" paragraph between 14 pt automatic spacing (one 14 pt gap).

use crate::*;
use wordcraft_doc::{Path, StoryRef};

/// One paragraph's spacing: before, after (points), both automatic, contextual spacing.
#[derive(Clone, Copy)]
struct Sp {
    before: f32,
    after: f32,
    auto: bool,
    ctx: bool,
}

const fn plain(before: f32, after: f32) -> Sp {
    Sp { before, after, auto: false, ctx: false }
}

const fn auto(before: f32, after: f32) -> Sp {
    Sp { before, after, auto: true, ctx: false }
}

const fn ctx(before: f32, after: f32) -> Sp {
    Sp { before, after, auto: false, ctx: true }
}

/// Paragraphs `P0..` with the given spacing; those whose index is in `hidden` have all their
/// text and their mark hidden.
fn doc(paras: &[Sp], hidden: &[usize], sum: bool) -> Document {
    let text = (0..paras.len()).map(|i| format!("P{i}")).collect::<Vec<_>>().join("\n");
    let mut d = Document::from_text(&text);
    d.settings.sum_paragraph_spacing = sum;
    for (i, s) in paras.iter().enumerate() {
        let p = d.para_mut(StoryRef::Body, &Path::top(i)).unwrap();
        p.props.space_before = Some(s.before);
        p.props.space_after = Some(s.after);
        p.props.space_before_auto = s.auto.then_some(true);
        p.props.space_after_auto = s.auto.then_some(true);
        p.props.contextual_spacing = s.ctx.then_some(true);
        if hidden.contains(&i) {
            for r in &mut p.runs {
                r.props.hidden = Some(true);
            }
            p.mark.hidden = Some(true);
        }
    }
    d
}

/// The top of the first line of body paragraph `index` on page 1.
fn top(d: &Document, index: u32) -> f32 {
    crate::test_fonts();
    let l = layout(d, &mut LayoutCache::new(), &LayoutOptions::default());
    l.pages[0]
        .items
        .iter()
        .find_map(|it| match it {
            Placed::Lines { path, y, l0: 0, .. } if path.0 == [index] => Some(*y),
            _ => None,
        })
        .unwrap_or_else(|| panic!("paragraph {index} not on page 1"))
}

/// `before` / `hidden` / `after` must place `after` exactly where `before` / `after` does.
fn check(before: Sp, hidden: Sp, after: Sp, what: &str) {
    for sum in [false, true] {
        let with = top(&doc(&[before, hidden, after], &[1], sum), 2);
        let without = top(&doc(&[before, after], &[], sum), 1);
        assert!(
            (with - without).abs() < 0.01,
            "{what} (sum_paragraph_spacing {sum}): the paragraph after a hidden one starts at {with}, Word puts it at {without} as if the hidden one were not there"
        );
    }
}

#[test]
fn plain_spacing_looks_past_a_hidden_paragraph() {
    check(plain(0.0, 12.0), plain(0.0, 0.0), plain(12.0, 0.0), "after 12 / hidden / before 12");
}

#[test]
fn a_hidden_paragraphs_own_spacing_counts_for_nothing() {
    check(plain(0.0, 12.0), plain(6.0, 18.0), plain(12.0, 0.0), "after 12 / hidden with 6 before, 18 after / before 12");
    check(plain(0.0, 0.0), plain(20.0, 30.0), plain(0.0, 0.0), "no spacing / hidden with 20 before, 30 after / no spacing");
}

#[test]
fn automatic_spacing_collapses_across_a_hidden_paragraph() {
    // The HTML-saved document: 14 pt automatic after / hidden "z-Top of Form" / 14 pt automatic
    // before. Word leaves one 14 pt gap; laid out with the hidden paragraph as the one above,
    // the 14 pt before was added on top of the 14 pt after.
    check(auto(0.0, 0.0), plain(0.0, 0.0), auto(0.0, 0.0), "auto after / hidden / auto before");
    check(auto(5.0, 5.0), plain(0.0, 0.0), auto(5.0, 5.0), "auto 5 / hidden / auto 5");
}

#[test]
fn contextual_spacing_looks_past_a_hidden_paragraph() {
    check(ctx(12.0, 12.0), ctx(12.0, 12.0), ctx(12.0, 12.0), "contextual / hidden contextual / contextual");
    check(ctx(12.0, 12.0), plain(0.0, 0.0), ctx(12.0, 12.0), "contextual / hidden plain / contextual");
}

#[test]
fn the_hidden_paragraph_still_takes_no_room() {
    let d = doc(&[plain(0.0, 0.0), plain(0.0, 0.0), plain(0.0, 0.0)], &[1], false);
    let without = doc(&[plain(0.0, 0.0), plain(0.0, 0.0)], &[], false);
    assert!((top(&d, 2) - top(&without, 1)).abs() < 0.01);
}
