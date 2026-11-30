//! Vertical alignment of a page shared by several sections (continuous breaks): Word decides it
//! from every section with text on the page. Any justified section justifies the page, sections
//! that all ask for the same alignment get it, and mixed alignments leave the text at the top
//! (Word-measured; [MS-OI29500] 2.1.561). Fixed page size and exact line heights, so no font
//! metrics are assumed. Invented text only.

use crate::notes::v_span;
use crate::*;
use wordcraft_doc::props::LineSpacing;
use wordcraft_doc::section::{PageVAlign, SectionProps, SectionStart};
use wordcraft_doc::{ParaProps, Paragraph};

use PageVAlign::{Bottom, Center, Justify, Top};

const TOP: f32 = 50.0;
const BOTTOM: f32 = 250.0;

/// A 400 x 300 pt page with 50 pt margins: 200 pt of body.
fn page(start: SectionStart, valign: PageVAlign) -> SectionProps {
    SectionProps {
        start,
        valign,
        page_w: 400.0,
        page_h: 300.0,
        margin_top: TOP,
        margin_bottom: 300.0 - BOTTOM,
        margin_left: 50.0,
        margin_right: 50.0,
        ..Default::default()
    }
}

fn line(text: &str) -> Paragraph {
    let mut p = Paragraph::with_text(text, Default::default());
    p.props = ParaProps { line_spacing: Some(LineSpacing::Exactly(20.0)), space_before: Some(0.0), space_after: Some(0.0), ..Default::default() };
    p
}

/// One section per entry, each two 20 pt lines; every section after the first starts as given.
fn build(sections: &[(PageVAlign, SectionStart)]) -> Document {
    let mut d = Document::new();
    d.body.clear();
    let mut props = Vec::new();
    for (i, &(valign, start)) in sections.iter().enumerate() {
        let start = if i == 0 { SectionStart::NextPage } else { start };
        props.push(page(start, valign));
    }
    let last = props.len().saturating_sub(1);
    for (i, sect) in props.into_iter().enumerate() {
        d.body.push(wordcraft_doc::para_block(line(&format!("Section {i}, first line"))));
        let mut closing = line(&format!("Section {i}, second line"));
        if i == last {
            d.last_section = sect;
        } else {
            closing.section = Some(Box::new(sect));
        }
        d.body.push(wordcraft_doc::para_block(closing));
    }
    d
}

/// The top of the first and the bottom of the last body line on each page.
fn spans(sections: &[(PageVAlign, SectionStart)]) -> Vec<(f32, f32)> {
    let l = layout(&build(sections), &mut LayoutCache::new(), &LayoutOptions::default());
    l.pages
        .iter()
        .map(|p| {
            p.items
                .iter()
                .filter(|it| matches!(it, Placed::Lines { story: StoryRef::Body, .. }))
                .map(v_span)
                .fold((f32::MAX, f32::MIN), |(t, b), (it, ib)| (t.min(it), b.max(ib)))
        })
        .collect()
}

fn check(page: (f32, f32), want: PageVAlign, what: &str) {
    let (top, bottom) = page;
    let near = |a: f32, b: f32| (a - b).abs() < 0.5;
    match want {
        Top => assert!(near(top, TOP) && bottom < BOTTOM - 1.0, "{what}: at the top, got {page:?}"),
        Bottom => assert!(near(bottom, BOTTOM) && top > TOP + 1.0, "{what}: at the bottom, got {page:?}"),
        Justify => assert!(near(top, TOP) && near(bottom, BOTTOM), "{what}: justified, got {page:?}"),
        Center => assert!(near(top - TOP, BOTTOM - bottom) && top > TOP + 1.0, "{what}: centred, got {page:?}"),
    }
}

fn shared(aligns: &[PageVAlign], want: PageVAlign) {
    let sections: Vec<_> = aligns.iter().map(|&a| (a, SectionStart::Continuous)).collect();
    let pages = spans(&sections);
    assert_eq!(pages.len(), 1, "{aligns:?}: one page");
    check(pages[0], want, &format!("{aligns:?}"));
}

#[test]
fn same_alignment_is_kept() {
    shared(&[Center, Center], Center);
    shared(&[Center, Center, Center], Center);
    shared(&[Bottom, Bottom], Bottom);
    shared(&[Justify, Justify], Justify);
}

#[test]
fn mixed_alignments_without_justify_put_the_text_at_the_top() {
    for aligns in [[Center, Top], [Top, Center], [Center, Bottom], [Bottom, Center]] {
        shared(&aligns, Top);
    }
}

#[test]
fn any_justified_section_justifies_the_page() {
    for aligns in [[Justify, Center], [Center, Justify], [Justify, Bottom], [Bottom, Justify], [Justify, Top]] {
        shared(&aligns, Justify);
    }
}

#[test]
fn only_the_sections_on_the_page_count() {
    let pages = spans(&[(Center, SectionStart::Continuous), (Center, SectionStart::Continuous), (Bottom, SectionStart::NextPage)]);
    assert_eq!(pages.len(), 2);
    check(pages[0], Center, "page 1");
    check(pages[1], Bottom, "page 2");
}

#[test]
fn one_section_keeps_its_alignment() {
    for a in [Top, Center, Bottom, Justify] {
        shared(&[a], a);
    }
}
