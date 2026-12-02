//! "Automatically adjust right indent when document grid is defined" (`w:adjustRightInd`,
//! ECMA-376 Part 1 §17.3.1.1, on unless turned off) on a `linesAndChars` document grid
//! (§17.6.5) with a character space: how many ideographs Word fits on a line.
//!
//! Measured in Microsoft 365 Word (PDF output, 2026-12-01): Letter page, right margin 72 pt,
//! one paragraph per row of 10.5 pt ideographs (one em each), no space after, line pitch 18 pt.
//! The count is the number of characters on the paragraph's first line. With the flag off, or
//! with no character space, or on a `snapToChars` / `lines` grid, Word fits what the characters'
//! own advances plus the character space allow.

#[allow(unused_imports)]
use crate::*;
use wordcraft_doc::props::LineSpacing;
use wordcraft_doc::section::{DocGrid, DocGridType};
use wordcraft_doc::{CharProps, Paragraph, para_block};

const SIZE: f32 = 10.5;

/// One paragraph of 120 ideographs at 10.5 pt on a Letter page with left margin `left` pt and
/// right margin 72 pt, right indent `ind_tw` twips, the flag `adjust` (None = not set = on), on
/// a grid of `kind` with `char_space`. Returns the number of characters on its first line.
fn first_line_chars(kind: DocGridType, char_space: i32, left: f32, ind_tw: i32, adjust: Option<bool>) -> usize {
    crate::test_fonts();
    let text: String = std::iter::repeat_n('\u{6C38}', 120).collect();
    // The pinned test fonts have no ideographs: JetBrains Mono draws its missing-glyph box,
    // 0.6 em wide, and 0.4 em of character spacing makes each ideograph one em, as MS Mincho's.
    let mono = Some("JetBrains Mono".to_string());
    let chr = CharProps { size: Some(SIZE), font: mono.clone(), font_ea: mono, spacing: Some(0.4 * SIZE), ..Default::default() };
    let mut p = Paragraph::with_text(&text, chr);
    p.props.space_before = Some(0.0);
    p.props.space_after = Some(0.0);
    p.props.line_spacing = Some(LineSpacing::Multiple(1.0));
    if ind_tw != 0 {
        p.props.indent_right = Some(ind_tw as f32 / 20.0);
    }
    p.props.adjust_right_indent = adjust;
    let mut d = Document::new();
    d.body = vec![para_block(p)];
    // The measured files have no styles part, so the grid's default size is Word's built-in 10 pt.
    std::sync::Arc::make_mut(&mut d.styles).default_chr.size = Some(10.0);
    let s = &mut d.last_section;
    s.page_w = 612.0;
    s.margin_left = left;
    s.margin_right = 72.0;
    s.gutter = 0.0;
    s.doc_grid = Some(DocGrid { kind, line_pitch: 18.0, char_space });
    let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
    let para =
        l.pages[0].items.iter().find_map(|it| if let Placed::Lines { para, .. } = it { Some(para.clone()) } else { None }).expect("a paragraph");
    let line = para.lines.first().expect("a line");
    line.c1 - line.c0
}

const INDS: [i32; 12] = [0, 75, 150, 225, 300, 375, 450, 525, 600, 675, 750, 825];

fn sweep(char_space: i32, left: f32, adjust: Option<bool>) -> Vec<usize> {
    INDS.iter().map(|&i| first_line_chars(DocGridType::LinesAndChars, char_space, left, i, adjust)).collect()
}

/// The ideograph's own advance must be one em, as in the measured font (MS Mincho); otherwise
/// the counts below can't be compared with Word's.
fn one_em_font() -> bool {
    let plain = first_line_chars(DocGridType::Lines, 0, 72.0, 0, None);
    // 44 = floor(468 / 10.5). If this fails, give the fixture an East Asian font the tests load
    // (crate::test_fonts) whose ideographs are one em wide; never change the counts below.
    plain == (468.0 / SIZE).floor() as usize
}

#[test]
fn char_space_sweep_with_the_flag_on() {
    assert!(one_em_font(), "the test font's ideograph is not one em wide");
    let got: Vec<usize> =
        [2048, 4096, 6144, 8192, 10240, 12288, 16384].iter().map(|&cs| first_line_chars(DocGridType::LinesAndChars, cs, 72.0, 0, None)).collect();
    assert_eq!(got, vec![42, 40, 38, 36, 35, 34, 32], "Word, adjustRightInd on, W 468 pt");
}

#[test]
fn char_space_sweep_with_the_flag_off_is_unchanged() {
    assert!(one_em_font(), "the test font's ideograph is not one em wide");
    let got: Vec<usize> = [2048, 4096, 6144, 8192, 10240, 12288, 16384]
        .iter()
        .map(|&cs| first_line_chars(DocGridType::LinesAndChars, cs, 72.0, 0, Some(false)))
        .collect();
    assert_eq!(got, vec![42, 40, 39, 37, 36, 34, 32], "Word, adjustRightInd off, W 468 pt");
}

#[test]
fn right_indent_sweep_char_space_8192() {
    assert!(one_em_font(), "the test font's ideograph is not one em wide");
    assert_eq!(sweep(8192, 72.0, None), vec![36, 36, 36, 36, 35, 35, 35, 34, 34, 34, 33, 33], "on (not set)");
    assert_eq!(sweep(8192, 72.0, Some(true)), vec![36, 36, 36, 36, 35, 35, 35, 34, 34, 34, 33, 33], "on (set)");
    assert_eq!(sweep(8192, 72.0, Some(false)), vec![37, 37, 36, 36, 36, 35, 35, 35, 35, 34, 34, 34], "off");
}

#[test]
fn right_indent_sweep_wider_left_margin() {
    assert!(one_em_font(), "the test font's ideograph is not one em wide");
    assert_eq!(sweep(8192, 75.0, None), vec![36, 36, 36, 36, 35, 35, 35, 34, 34, 34, 33, 33], "left margin 1500 tw, W 465 pt");
}

#[test]
fn right_indent_sweep_char_space_4096() {
    assert!(one_em_font(), "the test font's ideograph is not one em wide");
    assert_eq!(sweep(4096, 72.0, None), vec![40, 40, 40, 39, 39, 39, 38, 38, 38, 37, 37, 37]);
}

#[test]
fn other_grids_ignore_the_flag() {
    assert!(one_em_font(), "the test font's ideograph is not one em wide");
    for (kind, cs) in [(DocGridType::LinesAndChars, 0), (DocGridType::SnapToChars, 8192), (DocGridType::Lines, 0)] {
        for ind in [0, 150, 300] {
            let on = first_line_chars(kind, cs, 72.0, ind, None);
            let off = first_line_chars(kind, cs, 72.0, ind, Some(false));
            assert_eq!(on, off, "{kind:?} charSpace {cs}, right indent {ind} tw");
        }
    }
}
