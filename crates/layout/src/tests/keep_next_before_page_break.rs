//! Keep with next (ECMA-376 §17.3.1.15) onto a paragraph that begins with a page break: the next
//! paragraph's first line (before its break) is already on the page, so Word leaves the kept
//! paragraph where it is (a Word 97-2003 report in Microsoft 365 Word: the picture in a kept
//! heading paragraph stays at the page bottom and the next heading starts the new page).

use crate::*;
use wordcraft_doc::para::PAGE_BREAK;
use wordcraft_doc::props::{LineSpacing, ParaProps};
use wordcraft_doc::{Pos, para_block};

fn lay(doc: &Document) -> DocLayout {
    let mut c = LayoutCache::new();
    layout(doc, &mut c, &LayoutOptions::default())
}

fn plain() -> ParaProps {
    ParaProps {
        space_before: Some(0.0),
        space_after: Some(0.0),
        line_spacing: Some(LineSpacing::Multiple(1.0)),
        widow_control: Some(false),
        ..Default::default()
    }
}

fn para(text: &str, p: &ParaProps) -> Arc<Block> {
    let mut x = Paragraph::with_text(text, Default::default());
    x.props = p.clone();
    para_block(x)
}

fn page_of(l: &DocLayout, block: usize) -> usize {
    l.caret(&Pos::body(block, 0)).unwrap().page
}

/// One-line plain paragraphs that fit on the first page.
fn lines_per_page() -> usize {
    let mut d = Document::new();
    d.body = (0..400).map(|i| para(&format!("F{i}"), &plain())).collect();
    let l = lay(&d);
    (0..400).take_while(|i| page_of(&l, *i) == 0).count()
}

const KEPT_LINES: usize = 6;

/// Fillers leaving room for exactly the kept paragraph (6 lines), then the kept paragraph, then
/// `next` (kept too), then a plain paragraph. Returns the document and the kept paragraph's index.
fn doc(next: &str, mode: u32) -> (Document, usize) {
    let fillers = lines_per_page() - KEPT_LINES;
    let mut d = Document::new();
    d.settings.compat_mode = mode;
    d.body = (0..fillers).map(|i| para(&format!("F{i}"), &plain())).collect();
    let kept = ParaProps { keep_next: Some(true), ..plain() };
    let text = (0..KEPT_LINES).map(|i| format!("K{i}")).collect::<Vec<_>>().join("\n");
    d.body.push(para(&text, &kept));
    d.body.push(para(next, &kept));
    d.body.push(para("after", &plain()));
    (d, fillers)
}

#[test]
fn kept_paragraph_stays_when_next_starts_with_page_break() {
    for mode in [11, 15] {
        let (d, k) = doc(&format!("{PAGE_BREAK}A5. Heading"), mode);
        let l = lay(&d);
        assert_eq!(page_of(&l, k), 0, "mode {mode}: the kept paragraph stays on page 1");
        assert_eq!(page_of(&l, k - 1), 0, "mode {mode}: the last filler stays on page 1");
        let a5 = l.caret(&Pos::body(k + 1, 1)).unwrap().page;
        assert_eq!(a5, 1, "mode {mode}: the text after the page break starts page 2");
    }
}

#[test]
fn kept_paragraph_still_moves_for_a_plain_next_paragraph() {
    let (d, k) = doc("A5. Heading", 15);
    let l = lay(&d);
    assert_eq!(page_of(&l, k), 1, "a kept paragraph whose next paragraph doesn't fit moves with it");
}
