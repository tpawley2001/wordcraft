//! Microsoft 365 Word takes an automatic hyphenation point only when some room is left on the
//! line after the hyphen: measured in Word's PDFs, the smallest spare over the measured breaks was
//! about 0.04 em of the font size (most need more). A point that fits with almost nothing left
//! over is not taken; Word uses an earlier point or wraps the word.

use super::*;

const WORD: &str = "aaaaaaaaaa completely aaaa";

/// The paragraph laid out in a column `extra_em` (in em of `size`) wider than "aaaaaaaaaa complete-",
/// returning where each line starts (byte offsets into `WORD`).
fn line_starts(size: f32, extra_em: f32) -> Vec<usize> {
    crate::test_fonts();
    // The width of "aaaaaaaaaa complete-" on its own, from the layout itself (no hyphenation).
    let mut probe = Document::from_text("aaaaaaaaaa complete-");
    Arc::make_mut(&mut probe.styles).default_chr.size = Some(size);
    let lp = lay(&probe);
    let full: f32 = lp.pages[0]
        .items
        .iter()
        .filter_map(|it| match it {
            Placed::Lines { story: StoryRef::Body, para, .. } => {
                Some(para.clusters.iter().filter(|c| matches!(c.kind, para::ClKind::Text | para::ClKind::Space)).map(|c| c.adv).sum::<f32>())
            }
            _ => None,
        })
        .sum();
    assert!(full > size, "probe width {full}");

    let mut d = Document::from_text(WORD);
    d.settings.auto_hyphenation = true;
    let st = Arc::make_mut(&mut d.styles);
    st.default_chr.lang = Some("en-US".into());
    st.default_chr.size = Some(size);
    let column = full + extra_em * size;
    d.last_section.margin_right = d.last_section.page_w - d.last_section.margin_left - column;
    let l = lay(&d);
    l.pages[0]
        .items
        .iter()
        .filter_map(|it| match it {
            Placed::Lines { story: StoryRef::Body, para, l0, l1, .. } => {
                Some(para.lines[*l0..*l1].iter().map(|ln| para.clusters.get(ln.c0).map_or(usize::MAX, |c| c.start)).collect::<Vec<_>>())
            }
            _ => None,
        })
        .flatten()
        .collect()
}

fn ly() -> usize {
    WORD.find("completely").map_or(usize::MAX, |i| i + "complete".len())
}

#[test]
fn a_point_with_room_to_spare_is_taken() {
    let starts = line_starts(12.0, 0.08);
    assert_eq!(starts.get(1), Some(&ly()), "complete- should end the first line: {starts:?}");
}

#[test]
fn a_point_with_no_room_to_spare_is_not_taken() {
    let starts = line_starts(12.0, 0.01);
    assert!(starts.len() >= 2, "{starts:?}");
    assert_ne!(starts.get(1), Some(&ly()), "complete- fits with only 0.01 em left: Word doesn't take it: {starts:?}");
}

#[test]
fn the_rule_scales_with_font_size() {
    let taken = line_starts(24.0, 0.08);
    assert_eq!(taken.get(1), Some(&ly()), "{taken:?}");
    let refused = line_starts(24.0, 0.01);
    assert_ne!(refused.get(1), Some(&ly()), "{refused:?}");
}
