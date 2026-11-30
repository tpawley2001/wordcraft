//! The keep-with-next check counts a kept heading's space after on a page without notes from
//! Word 2013's layout (compatibility mode 15, measured in Word for Mac, storytold/wordcraft#5095),
//! not below it (a Word 97-2003 file with 12 pt after its paragraphs keeps on a page what counting
//! it would move; `keep_next_above_notes_rows` row 3). The same shape as that row: one-line
//! paragraphs filling the page, then the heading (keep with next and keep lines, 12 pt after) and
//! a 2-line paragraph, with room on the page for the three lines but not for the space after too.

use super::*;
use wordcraft_doc::props::LineSpacing;

fn plain() -> ParaProps {
    ParaProps {
        space_before: Some(0.0),
        space_after: Some(0.0),
        line_spacing: Some(LineSpacing::Multiple(1.0)),
        widow_control: Some(true),
        ..Default::default()
    }
}

fn para(text: &str, props: ParaProps) -> Arc<Block> {
    let mut p = wordcraft_doc::Paragraph::with_text(text, Default::default());
    p.props = props;
    wordcraft_doc::para_block(p)
}

const AFTER: f32 = 12.0;

/// `fillers` one-line paragraphs, the first `lead` pt below the top, then the heading and the
/// 2-line paragraph when `tail`.
fn doc(fillers: usize, lead: f32, tail: bool, mode: u32) -> Document {
    let mut d = Document::new();
    d.settings.compat_mode = mode;
    let mut body: Vec<Arc<Block>> = (0..fillers).map(|i| para(&format!("F{i}"), plain())).collect();
    if let Some(Block::Para(p)) = body.first_mut().map(Arc::make_mut) {
        p.props.space_before = Some(lead);
    }
    if tail {
        body.push(para("HEADING", ParaProps { keep_next: Some(true), keep_lines: Some(true), space_after: Some(AFTER), ..plain() }));
        body.push(para("N1\nN2", plain()));
    }
    d.body = body;
    d
}

fn page_of(l: &DocLayout, block: usize) -> usize {
    l.caret(&Pos::body(block, 0)).unwrap().page
}

/// The heading's and next paragraph's pages with `AFTER / 2` pt of room below the three lines.
fn pages(mode: u32) -> (usize, usize) {
    let on_first = |lead: f32| {
        let l = lay(&doc(400, lead, false, mode));
        let pitch = l.caret(&Pos::body(2, 0)).unwrap().top - l.caret(&Pos::body(1, 0)).unwrap().top;
        ((0..400).take_while(|i| page_of(&l, *i) == 0).count(), pitch)
    };
    let (cap, pitch) = on_first(0.0);
    let mut lead = 0.0;
    while on_first(lead + 0.25).0 == cap {
        lead += 0.25;
    }
    let fillers = cap - 4;
    let l = lay(&doc(fillers, lead + pitch - AFTER / 2.0, true, mode));
    (page_of(&l, fillers), page_of(&l, fillers + 1))
}

#[test]
fn kept_heading_counts_its_space_after_without_notes_only_from_compat_mode_15() {
    assert_eq!(pages(15), (1, 1), "mode 15: the heading goes over with the paragraph");
    assert_eq!(pages(14), (0, 1), "mode 14: the heading stays, the paragraph goes over");
}
