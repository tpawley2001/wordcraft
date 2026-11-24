//! Arabic kashida justification (`w:jc` `lowKashida`, `mediumKashida`, `highKashida`): lines
//! are broken against a width cut by the level's share and justified by lengthening the joins
//! between letters, the spaces keeping their width. Plain justification and Latin text are
//! unchanged. Word's counts (12 pt Arial, 468 pt line, these 42 words): line 1 holds 20 words
//! justified, 19 at low, 18 at medium, 16 at high.

use std::sync::Arc;

use wordcraft_doc::props::{Align, Kashida};
use wordcraft_doc::{CharProps, Document, Paragraph, para_block};

use crate::para::{ClKind, ParaLayout};
use crate::{LayoutCache, LayoutOptions, Placed, layout};

const WORDS: &str = "كتب الطالب رسالة طويلة إلى صديقه في المدينة يخبره فيها عن أحوال الدراسة والجامعة والأصدقاء الجدد الذين التقى بهم هذا العام";

fn arabic() -> String {
    format!("{WORDS} {WORDS}")
}

/// The paragraph laid out at 12 pt on a 468 pt line (Letter, 1-inch margins), right to left.
fn lay_out(text: &str, kashida: Option<Kashida>, rtl: bool) -> Arc<ParaLayout> {
    crate::test_fonts();
    let chr = CharProps {
        font: Some("Arial".into()),
        font_cs: Some("Arial".into()),
        size: Some(12.0),
        size_cs: Some(12.0),
        rtl: Some(rtl),
        ..Default::default()
    };
    let mut p = Paragraph::with_text(text, chr);
    p.props.bidi = Some(rtl);
    p.props.align = Some(Align::Justify);
    p.props.kashida = kashida;
    p.props.space_before = Some(0.0);
    p.props.space_after = Some(0.0);
    let mut d = Document::new();
    d.body = vec![para_block(p)];
    let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
    l.pages.iter().flat_map(|p| &p.items).find_map(|it| if let Placed::Lines { para, .. } = it { Some(para.clone()) } else { None }).unwrap()
}

fn words_on(pl: &ParaLayout, line: usize) -> usize {
    let l = &pl.lines[line];
    let spaces = (l.c0..l.c1).filter(|k| pl.clusters[*k].kind == ClKind::Space).count();
    let trailing = (l.c0..l.c1).rev().take_while(|k| pl.clusters[*k].kind == ClKind::Space).count();
    spaces - trailing + 1
}

/// Gaps between words on a line: each space cluster's box width.
fn gaps(pl: &ParaLayout, line: usize) -> Vec<f32> {
    let l = &pl.lines[line];
    (l.c0..l.c1 - 1).filter(|k| pl.clusters[*k].kind == ClKind::Space).map(|k| l.cl_right(k).unwrap() - l.cl_left(k).unwrap()).collect()
}

fn geometry(pl: &ParaLayout) -> Vec<(usize, usize, Vec<f32>)> {
    pl.lines.iter().map(|l| (l.c0, l.c1, l.xs.clone())).collect()
}

const LEVELS: [Option<Kashida>; 4] = [None, Some(Kashida::Low), Some(Kashida::Medium), Some(Kashida::High)];

#[test]
fn fewer_words_per_line_as_the_level_rises() {
    let text = arabic();
    let counts: Vec<usize> = LEVELS.iter().map(|k| words_on(&lay_out(&text, *k, true), 0)).collect();
    assert!(counts.windows(2).all(|w| w[0] >= w[1]), "both, low, medium, high: {counts:?}");
    assert!(counts[3] < counts[0], "high holds fewer words than both: {counts:?}");
}

#[test]
fn plain_justification_is_unchanged() {
    // `both` takes no kashida place and keeps no room: the extra width goes into its spaces only.
    let both = lay_out(&arabic(), None, true);
    assert!(both.kashida_after.is_empty());
    assert!(both.lines.iter().all(|l| l.kashida.is_empty()));
    let natural = both.clusters.iter().find(|c| c.kind == ClKind::Space).unwrap().adv;
    assert!(gaps(&both, 0).iter().all(|g| *g > natural + 0.01), "{:?}", gaps(&both, 0));
    for l in &both.lines {
        for k in l.c0..l.c1 {
            if both.clusters[k].kind == ClKind::Text {
                let w = l.cl_right(k).unwrap() - l.cl_left(k).unwrap();
                assert!((w - both.clusters[k].adv).abs() < 0.01, "no letter is stretched");
            }
        }
    }
}

#[test]
fn high_stretches_joins_and_keeps_spaces_natural() {
    let text = arabic();
    let high = lay_out(&text, Some(Kashida::High), true);
    let both = lay_out(&text, None, true);
    let first = &high.lines[0];
    assert!(!first.kashida.is_empty(), "line 1 takes kashida");
    let natural = high.clusters.iter().find(|c| c.kind == ClKind::Space).unwrap().adv;
    let max_both = gaps(&both, 0).into_iter().fold(0.0f32, f32::max);
    for g in gaps(&high, 0) {
        assert!((g - natural).abs() <= 0.5 || g < max_both, "gap {g} (natural {natural}, both up to {max_both})");
    }
    // Each kashida widened its cluster past its glyphs.
    for &k in &first.kashida {
        assert!(first.cl_right(k).unwrap() - first.cl_left(k).unwrap() > high.clusters[k].adv + 0.01);
    }
    // The line still reaches both margins, as justified lines do.
    let (lo, hi) = (first.c0..first.c1)
        .filter_map(|k| Some((first.cl_left(k)?, first.cl_right(k)?)))
        .fold((f32::MAX, f32::MIN), |a, b| (a.0.min(b.0), a.1.max(b.1)));
    let (blo, bhi) = {
        let l = &both.lines[0];
        (l.c0..l.c1).filter_map(|k| Some((l.cl_left(k)?, l.cl_right(k)?))).fold((f32::MAX, f32::MIN), |a, b| (a.0.min(b.0), a.1.max(b.1)))
    };
    assert!((lo - blo).abs() < 0.5 && (hi - bhi).abs() < 0.5, "high spans {lo}..{hi}, both {blo}..{bhi}");
}

#[test]
fn the_last_line_is_not_stretched() {
    let text = arabic();
    for k in LEVELS {
        let pl = lay_out(&text, k, true);
        let last = pl.lines.len() - 1;
        assert!(pl.lines[last].kashida.is_empty(), "{k:?}");
        let natural = pl.clusters.iter().find(|c| c.kind == ClKind::Space).unwrap().adv;
        assert!(gaps(&pl, last).iter().all(|g| (g - natural).abs() < 0.01), "{k:?}: {:?}", gaps(&pl, last));
    }
    let short = lay_out("كتب الطالب رسالة", Some(Kashida::High), true);
    assert_eq!(short.lines.len(), 1);
    assert!(short.lines[0].kashida.is_empty());
}

#[test]
fn latin_text_lays_out_as_plain_justification() {
    let text = "The quick brown fox jumps over the lazy dog and runs far away into the deep green forest beyond the hills. ".repeat(3);
    let high = lay_out(&text, Some(Kashida::High), false);
    let both = lay_out(&text, None, false);
    assert!(high.kashida_after.is_empty());
    assert_eq!(geometry(&high), geometry(&both));
}

#[test]
fn kashida_are_not_in_the_text() {
    let text = arabic();
    let pl = lay_out(&text, Some(Kashida::High), true);
    assert!(pl.lines.iter().any(|l| !l.kashida.is_empty()));
    // The clusters cover the document's text and nothing else: no tatweel is added to it.
    let covered: usize = pl.clusters.iter().filter(|c| c.kind != ClKind::Marker).map(|c| c.end - c.start).sum();
    assert!(covered <= text.len());
    assert!(!text.contains('\u{640}'));
    assert_eq!(pl.text_len, text.len());
    assert!(pl.shown.iter().all(|(_, s, _)| !s.contains('\u{640}')));
}
