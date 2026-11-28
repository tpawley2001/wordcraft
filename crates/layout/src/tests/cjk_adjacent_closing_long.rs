//! A long paragraph of full-width closing marks with no ideograph to measure them against: the
//! adjacent-mark halving works out each style's full width once, so this lays out in one pass.

use crate::*;

#[test]
fn long_run_of_commas_without_ideographs_lays_out() {
    let text = "，".repeat(20_000);
    let d = Document::from_text(&text);
    let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
    let lines: usize =
        l.pages.iter().flat_map(|p| p.items.iter()).map(|it| if let Placed::Lines { para, .. } = it { para.lines.len() } else { 0 }).sum();
    assert!(lines > 1, "20,000 commas fill more than one line");
}
