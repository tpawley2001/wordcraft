//! Compress punctuation (`w:characterSpacingControl`, compatibility mode 11): the ideograph that
//! overruns a justified line comes on with the `。` after it (which may not start a line), every
//! full-width mark on the line gives up an even share of the overrun, and the `。` ends inside the
//! margin instead of hanging. Word's measured line (9 pt, column 46.68 em) with its curly quotes
//! as corner brackets, which are full-width in the test fonts' CJK face as the quotes were in
//! Word's (the test faces set curly quotes narrow, in the East Asian font or not).

use crate::*;
use wordcraft_doc::props::Align;
use wordcraft_doc::{CharSpacing, Path, StoryRef};

fn first_line(text: &str, width_em: f32, size: f32) -> (String, Vec<(char, f32)>, f32, f32, f32) {
    let adv = {
        let mut d = Document::from_text(&"春".repeat(4));
        d.last_section.page_w = 436.0;
        if let Ok(p) = d.para_mut(StoryRef::Body, &Path::top(0)) {
            p.runs.iter_mut().for_each(|r| r.props.size = Some(size));
        }
        let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
        let pl = l.pages[0].items.iter().find_map(|it| if let Placed::Lines { para, .. } = it { Some(para.clone()) } else { None }).unwrap();
        (pl.x_of(0, 3 * "春".len()).unwrap() - pl.x_of(0, 0).unwrap()) / 3.0
    };
    let mut d = Document::from_text(text);
    d.last_section.margin_left = 18.0;
    d.last_section.margin_right = 18.0;
    d.last_section.page_w = width_em * adv + 36.0;
    d.settings.char_spacing = CharSpacing::CompressPunctuation;
    d.settings.compat_mode = 11;
    if let Ok(p) = d.para_mut(StoryRef::Body, &Path::top(0)) {
        p.props.align = Some(Align::Justify);
        p.props.space_after = Some(0.0);
        for r in &mut p.runs {
            r.props.size = Some(size);
        }
    }
    let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
    let (pl, x) =
        l.pages[0].items.iter().find_map(|it| if let Placed::Lines { para, x, .. } = it { Some((para.clone(), *x)) } else { None }).unwrap();
    let line = &pl.lines[0];
    let shown = text[line.start..line.stop].trim_end_matches('\n').to_string();
    let xs = shown.char_indices().map(|(i, c)| (c, pl.x_of(0, line.start + i).unwrap() + x)).collect();
    let end = pl.x_of(0, line.start + shown.len()).unwrap() + x;
    (shown, xs, end, d.last_section.page_w - d.last_section.margin_right, adv)
}

#[test]
fn eight_marks_share_the_squeeze_that_pulls_in_a_character_and_its_full_stop() {
    let t = "注册号；如无注册号，请填写证书上的「证书编号」或「学校编号」等由发证院校（科研单位）编排的号码。其他";
    let (shown, xs, end, margin, adv) = first_line(t, 420.12 / 9.0, 9.0);
    assert_eq!(shown.chars().count(), 48, "{shown}");
    assert!(shown.ends_with("码。"), "{shown}");
    assert!(end <= margin + 0.05, "the full stop does not hang: {end} vs {margin}");
    // Every character is as wide as an ideograph but the eight marks, each squeezed alike.
    let mut narrowed = Vec::new();
    for k in 0..xs.len() {
        let next = xs.get(k + 1).map_or(end, |t| t.1);
        let w = next - xs[k].1;
        if w < adv - 0.05 {
            narrowed.push((xs[k].0, adv - w));
        }
    }
    let overrun = 48.0 * adv - 420.12 / 9.0 * adv;
    assert_eq!(narrowed.len(), 8, "{narrowed:?}");
    for (c, s) in &narrowed {
        assert!((s - overrun / 8.0).abs() < 0.05, "{c} narrowed by {s}, expected {}", overrun / 8.0);
    }
}
