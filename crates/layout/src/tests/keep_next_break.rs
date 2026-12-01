//! Keep with next (ECMA-376 Part 1 §17.3.1.15) can do nothing for a paragraph holding a page or
//! column break: the paragraph after it starts after the break wherever it goes. A Google Docs
//! export puts its page breaks in Heading 1 paragraphs (kept with the next); Word shows no empty
//! page where moving such a paragraph would leave one (storytold/wordcraft#6919).

use super::*;

/// #6919: keep with next can't hold a paragraph that holds a page (or column) break with the next
/// one, which starts after the break wherever the paragraph goes. A Google Docs export puts its
/// page breaks in Heading 1 paragraphs (kept with the next): moving one at the foot of a page to
/// the next page left that page empty and the heading on the page after. With and without keep
/// with next, such a paragraph lands on the same pages, at every place on the page, and so does
/// a kept paragraph before it, which needs only the break's line beside it, not what follows.
/// (A break line that doesn't fit at the foot of the page goes over either way, as in Word.)
#[test]
fn keep_with_next_never_moves_a_paragraph_holding_a_break() {
    crate::test_fonts();
    // Pages of the last paragraph before the break paragraph (a kept one with `chain`), the
    // break paragraph's first and last lines, and the next paragraph.
    let pages = |fillers: usize, brk: &str, keep: bool, chain: bool| {
        let mut d = Document::new();
        let para = |text: &str, keep_next: bool| {
            let mut x = wordcraft_doc::Paragraph::with_text(text, Default::default());
            x.props = ParaProps {
                space_before: Some(0.0),
                space_after: Some(0.0),
                line_spacing: Some(wordcraft_doc::props::LineSpacing::Multiple(1.0)),
                keep_next: keep_next.then_some(true),
                ..Default::default()
            };
            wordcraft_doc::para_block(x)
        };
        d.body = (0..fillers).map(|i| para(&format!("F{i}"), chain && i + 1 == fillers)).collect();
        d.body.push(para(brk, keep));
        d.body.push(para("Heading", false));
        let l = lay(&d);
        let page = |block: usize, off: usize| l.caret(&Pos::body(block, off)).unwrap().page;
        [page(fillers - 1, 0), page(fillers, 0), page(fillers, brk.len()), page(fillers + 1, 0)]
    };
    for brk in ["\u{C}", "\u{E}"] {
        for chain in [false, true] {
            for n in 20..80 {
                assert_eq!(pages(n, brk, true, chain), pages(n, brk, false, chain), "{n} fillers, break {brk:?}, chain {chain}");
            }
        }
    }
}

/// #6937 review: a kept heading before a kept paragraph that holds a break and is kept together
/// counts that paragraph's bottom border, as the paragraph does when it moves whole: the heading
/// goes over with it rather than staying alone at the foot of the page, at every place on the
/// page, for a page and a column break.
#[test]
fn a_kept_heading_counts_the_border_of_a_kept_paragraph_holding_a_break() {
    use wordcraft_doc::props::LineSpacing;
    crate::test_fonts();
    // Pages of the heading and of the break paragraph's first line.
    let pages = |fillers: usize, brk: char| {
        let mut d = Document::new();
        let para = |text: &str, props: ParaProps| {
            let mut x = wordcraft_doc::Paragraph::with_text(text, Default::default());
            x.props = ParaProps { space_before: Some(0.0), space_after: Some(0.0), line_spacing: Some(LineSpacing::Exactly(12.0)), ..props };
            wordcraft_doc::para_block(x)
        };
        d.body = (0..fillers).map(|i| para(&format!("F{i}"), ParaProps::default())).collect();
        d.body.push(para("Heading", ParaProps { keep_next: Some(true), ..Default::default() }));
        let bottom = Some(Border { space: 10.0, ..Border::single(4.0) });
        let kept = ParaProps {
            keep_next: Some(true),
            keep_lines: Some(true),
            borders: Some(Borders { bottom, ..Borders::default() }),
            ..Default::default()
        };
        d.body.push(para(&format!("B{brk}tail"), kept));
        d.body.push(para("After", ParaProps::default()));
        let l = lay(&d);
        (l.caret(&Pos::body(fillers, 0)).unwrap().page, l.caret(&Pos::body(fillers + 1, 0)).unwrap().page)
    };
    for brk in ['\u{C}', '\u{E}'] {
        for n in 40..70 {
            let (heading, b) = pages(n, brk);
            assert_eq!(heading, b, "{n} fillers, break {brk:?}: the heading stays with B");
        }
    }
}

/// A kept heading before a paragraph kept together that ends in a page or column break (nothing
/// after it but the paragraph mark) needs room for the whole paragraph, its bottom border too
/// unless a page break's mark ends it: that paragraph moves whole, and the heading goes with it
/// rather than staying alone at the foot of the page, at every place on the page.
#[test]
fn a_kept_heading_goes_with_a_kept_together_paragraph_ending_in_a_break() {
    use wordcraft_doc::props::LineSpacing;
    crate::test_fonts();
    // Pages of the heading and of the kept paragraph's first line.
    let pages = |fillers: usize, text: &str| {
        let mut d = Document::new();
        let para = |text: &str, props: ParaProps| {
            let mut x = wordcraft_doc::Paragraph::with_text(text, Default::default());
            x.props = ParaProps { space_before: Some(0.0), space_after: Some(0.0), line_spacing: Some(LineSpacing::Exactly(12.0)), ..props };
            wordcraft_doc::para_block(x)
        };
        d.body = (0..fillers).map(|i| para(&format!("F{i}"), ParaProps::default())).collect();
        d.body.push(para("Heading", ParaProps { keep_next: Some(true), ..Default::default() }));
        let bottom = Some(Border { space: 10.0, ..Border::single(4.0) });
        let kept = ParaProps {
            keep_next: Some(true),
            keep_lines: Some(true),
            borders: Some(Borders { bottom, ..Borders::default() }),
            ..Default::default()
        };
        d.body.push(para(text, kept));
        d.body.push(para("After", ParaProps::default()));
        let l = lay(&d);
        (l.caret(&Pos::body(fillers, 0)).unwrap().page, l.caret(&Pos::body(fillers + 1, 0)).unwrap().page)
    };
    for text in ["B\u{C}", "B\u{E}", "B\nC\u{E}"] {
        for n in 40..70 {
            let (heading, b) = pages(n, text);
            assert_eq!(heading, b, "{n} fillers, {text:?}: the heading stays with B");
        }
    }
}
