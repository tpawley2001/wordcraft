//! Different odd and even headers: every page's body starts below the header that page shows
//! (Microsoft 365 Word, PDF of a two-page .docx with a four-line odd header and a three-line even
//! header: the first body line at 84.7 pt on page 1 and 73.3 pt on page 2, top margin 72 pt).
//!
//! Header lines here are exactly `PITCH` tall (exact line spacing, nothing before or after), so the
//! expected tops follow from the section's header distance. Synthetic documents built in code.

use crate::*;
use wordcraft_doc::props::{LineSpacing, ParaProps};
use wordcraft_doc::section::SectionProps;
use wordcraft_doc::{PartKind, Path, StoryRef, para_block};

const PITCH: f32 = 13.8;
const EPS: f32 = 0.05;

fn lay(doc: &Document) -> DocLayout {
    let mut c = LayoutCache::new();
    layout(doc, &mut c, &LayoutOptions::default())
}

fn line(text: &str) -> Arc<Block> {
    let mut p = Paragraph::with_text(text, CharProps::default());
    p.props = ParaProps { space_before: Some(0.0), space_after: Some(0.0), line_spacing: Some(LineSpacing::Exactly(PITCH)), ..Default::default() };
    para_block(p)
}

fn header(d: &mut Document, name: &str, lines: usize) -> Option<u32> {
    Some(d.add_part(PartKind::Header, (1..=lines).map(|i| line(&format!("{name}{i}"))).collect()))
}

/// `pages` one-paragraph pages; header line counts for the default, even and first headers
/// (0 = the section names no such header).
fn doc(pages: usize, even_odd: bool, (default, even, first): (usize, usize, usize)) -> (Document, SectionProps) {
    let text: Vec<String> = (0..pages).map(|i| format!("P{i}")).collect();
    let mut d = Document::from_text(&text.join("\n"));
    for i in 1..pages {
        d.para_mut(StoryRef::Body, &Path::top(i)).unwrap().props.page_break_before = Some(true);
    }
    let mut sect = SectionProps::default();
    if default > 0 {
        sect.headers.default = header(&mut d, "D", default);
    }
    if even > 0 {
        sect.headers.even = header(&mut d, "E", even);
    }
    if first > 0 {
        sect.headers.first = header(&mut d, "F", first);
        sect.title_page = true;
    }
    d.last_section = sect.clone();
    d.settings.even_odd_headers = even_odd;
    (d, sect)
}

/// Where the body starts below a header of `n` exact lines (never above the top margin).
fn below(sect: &SectionProps, n: usize) -> f32 {
    (sect.header + n as f32 * PITCH).max(sect.margin_top)
}

fn tops(l: &DocLayout) -> Vec<f32> {
    l.pages.iter().map(|p| p.body.y).collect()
}

fn check(l: &DocLayout, want: &[f32]) {
    let got = tops(l);
    assert_eq!(got.len(), want.len(), "pages: {got:?}");
    for (i, (g, w)) in got.iter().zip(want).enumerate() {
        assert!((g - w).abs() < EPS, "page {}: body top {g}, want {w} (all: {got:?})", i + 1);
    }
}

#[test]
fn an_even_page_with_a_shorter_even_header_starts_higher() {
    // Odd header 5 lines (bottom 105 pt), even header 1 line (inside the 72 pt margin).
    let (d, s) = doc(3, true, (5, 1, 0));
    check(&lay(&d), &[below(&s, 5), below(&s, 1), below(&s, 5)]);
}

#[test]
fn an_even_page_with_a_taller_even_header_starts_lower() {
    let (d, s) = doc(4, true, (1, 5, 0));
    check(&lay(&d), &[below(&s, 1), below(&s, 5), below(&s, 1), below(&s, 5)]);
}

#[test]
fn even_headers_off_every_page_uses_the_default_header() {
    // The even header is ignored (and not drawn) without Different Odd & Even Pages.
    let (d, s) = doc(3, false, (5, 1, 0));
    check(&lay(&d), &[below(&s, 5), below(&s, 5), below(&s, 5)]);
}

#[test]
fn first_even_and_odd_headers_each_set_their_own_page() {
    // Different first page too: page 1 first header (1 line), page 2 even (3 lines), page 3 odd (5).
    let (d, s) = doc(3, true, (5, 3, 1));
    check(&lay(&d), &[below(&s, 1), below(&s, 3), below(&s, 5)]);
}

#[test]
fn even_header_room_matches_its_drawn_lines() {
    // The body of an even page starts right below the last line of the even header it draws.
    let (d, s) = doc(2, true, (2, 6, 0));
    let l = lay(&d);
    let page = &l.pages[1];
    let mut bottom = 0.0f32;
    for it in &page.header {
        if let Placed::Lines { para, l0, l1, y, .. } = it {
            let first = para.lines.get(*l0).expect("first line");
            for ln in para.lines.get(*l0..*l1).expect("lines") {
                bottom = bottom.max(y + ln.top - first.top + ln.height);
            }
        }
    }
    assert!((bottom - (s.header + 6.0 * PITCH)).abs() < EPS, "even header bottom {bottom}");
    assert!((page.body.y - bottom.max(s.margin_top)).abs() < EPS, "even page body top {}", page.body.y);
}
