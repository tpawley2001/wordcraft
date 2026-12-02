//! Page borders measured from the page edge or from the text (`w:pgBorders/@w:offsetFrom`,
//! ECMA-376 §17.6.10), from storytold/wordcraft#3085 (#3073).

use crate::tests::lay;
use crate::*;
use wordcraft_doc::props::{Border, Borders};

/// The outer and inner edges, (left, top, right, bottom), of the page border lines on each page:
/// each side's line is the rule along it, its band centred on the rule.
fn border_edges(l: &DocLayout) -> Vec<([f32; 4], [f32; 4])> {
    l.pages
        .iter()
        .map(|p| {
            let rules: Vec<(f32, f32, f32, f32, f32)> = p
                .items
                .iter()
                .take(p.borders)
                .filter_map(|i| if let Placed::Rule { x0, y0, x1, y1, border } = i { Some((*x0, *y0, *x1, *y1, border.width / 2.0)) } else { None })
                .collect();
            let vertical = |r: &&(f32, f32, f32, f32, f32)| r.0 == r.2;
            let left = rules.iter().filter(vertical).min_by(|a, b| a.0.total_cmp(&b.0));
            let right = rules.iter().filter(vertical).max_by(|a, b| a.0.total_cmp(&b.0));
            let top = rules.iter().filter(|r| !vertical(r)).min_by(|a, b| a.1.total_cmp(&b.1));
            let bottom = rules.iter().filter(|r| !vertical(r)).max_by(|a, b| a.1.total_cmp(&b.1));
            let at = |r: Option<&(f32, f32, f32, f32, f32)>, x: bool, out: f32| r.map_or(f32::NAN, |r| if x { r.0 } else { r.1 } + out * r.4);
            (
                [at(left, true, -1.0), at(top, false, -1.0), at(right, true, 1.0), at(bottom, false, 1.0)],
                [at(left, true, 1.0), at(top, false, 1.0), at(right, true, -1.0), at(bottom, false, -1.0)],
            )
        })
        .collect()
}

/// Page borders measure their space in from the page edge, or out from the text margins
/// (`w:offsetFrom="text"`); with mirrored margins only text-measured borders move on even pages.
/// Each border is measured at the edge its space is measured from: the outer edge from the page,
/// the inner edge from the text.
#[test]
fn page_border_offset_measures_from_page_or_text() {
    // (left, top, right, bottom) of the border lines on each page.
    let frames = |from_text: bool, mirror: bool| -> Vec<(f32, f32, f32, f32)> {
        let mut d = Document::from_text(&"line\n".repeat(80));
        d.settings.mirror_margins = mirror;
        let s = &mut d.last_section;
        (s.margin_left, s.margin_right, s.margin_top, s.margin_bottom) = (90.0, 54.0, 72.0, 72.0);
        s.page_borders = Some(Borders::box_(Border { space: 24.0, ..Border::single(1.0) }));
        s.page_borders_from_text = from_text;
        border_edges(&lay(&d))
            .into_iter()
            .map(|(outer, inner)| {
                let e = if from_text { inner } else { outer };
                (e[0], e[1], e[2], e[3])
            })
            .collect()
    };
    let (w, h) = (612.0, 792.0);
    let page = frames(false, false);
    assert!(page.len() >= 2, "{} pages", page.len());
    assert_eq!(page[0], (24.0, 24.0, w - 24.0, h - 24.0));
    let text = frames(true, false);
    assert_eq!(text[0], (90.0 - 24.0, 72.0 - 24.0, w - 54.0 + 24.0, h - 72.0 + 24.0));
    // Mirrored: the even page's text starts at the narrower (54pt) margin.
    assert_eq!(frames(false, true)[1], page[1]);
    assert_eq!(frames(true, true)[1], (54.0 - 24.0, 72.0 - 24.0, w - 90.0 + 24.0, h - 72.0 + 24.0));
    // A margin narrower than the spacing: each page clamps its own edge to the page, so the
    // even page's left border is at the page edge, not pushed off it by the move.
    let narrow = |mirror: bool| {
        let mut d = Document::from_text(&"line\n".repeat(80));
        d.settings.mirror_margins = mirror;
        let s = &mut d.last_section;
        (s.margin_left, s.margin_right) = (90.0, 10.0);
        s.page_borders = Some(Borders::box_(Border { space: 24.0, ..Border::single(1.0) }));
        s.page_borders_from_text = true;
        // (outer, inner) edge of the left border on the second page.
        border_edges(&lay(&d)).get(1).map_or((f32::NAN, f32::NAN), |(o, i)| (o[0], i[0]))
    };
    assert_eq!(narrow(true).0, 0.0);
    assert_eq!(narrow(false).1, 90.0 - 24.0);
}

fn near(got: [f32; 4], want: [f32; 4]) -> bool {
    got.iter().zip(want).all(|(g, w)| (g - w).abs() <= 0.05)
}

/// Measured in Word (Microsoft 365, its PDF) on a 396.9 x 595.35 pt page, margins top 28.35 and
/// 42.55 elsewhere, a 1.5 pt single border with spaces 1 (top, bottom) and 4 (left, right): from
/// the text the inner edges sit the space outside the margins; from the page the outer edges sit
/// the space in from the page edge.
#[test]
fn a_text_measured_border_sits_its_space_outside_the_margins() {
    let edges = |from_text: bool| {
        let mut d = Document::from_text("line");
        let s = &mut d.last_section;
        (s.page_w, s.page_h) = (396.9, 595.35);
        (s.margin_top, s.margin_left, s.margin_right, s.margin_bottom) = (28.35, 42.55, 42.55, 42.55);
        let side = |space: f32| Some(Border { space, ..Border::single(1.5) });
        s.page_borders = Some(Borders { top: side(1.0), left: side(4.0), bottom: side(1.0), right: side(4.0), ..Default::default() });
        s.page_borders_from_text = from_text;
        border_edges(&lay(&d)).first().copied().unwrap_or(([f32::NAN; 4], [f32::NAN; 4]))
    };
    let (outer, inner) = edges(true);
    assert!(near(inner, [38.55, 27.35, 358.35, 553.8]), "inner {inner:?}");
    assert!(near(outer, [37.05, 25.85, 359.85, 555.3]), "outer {outer:?}");
    let (outer, _) = edges(false);
    assert!(near(outer, [4.0, 1.0, 392.9, 594.35]), "outer from the page {outer:?}");
}

/// Mirrored margins (left 72, right 36, no gutter): an even page's text runs from the 36 pt
/// outside margin, and the borders measured from it follow.
#[test]
fn text_measured_borders_follow_mirrored_margins_on_even_pages() {
    let mut d = Document::from_text(&"line\n".repeat(80));
    d.settings.mirror_margins = true;
    let s = &mut d.last_section;
    (s.margin_left, s.margin_right, s.gutter) = (72.0, 36.0, 0.0);
    s.page_borders = Some(Borders::box_(Border { space: 10.0, ..Border::single(1.0) }));
    s.page_borders_from_text = true;
    let w = s.page_w;
    let pages = border_edges(&lay(&d));
    let (_, odd) = pages.first().copied().unwrap_or(([f32::NAN; 4], [f32::NAN; 4]));
    let (_, even) = pages.get(1).copied().unwrap_or(([f32::NAN; 4], [f32::NAN; 4]));
    assert!((odd[0] - (72.0 - 10.0)).abs() <= 0.05 && (odd[2] - (w - 36.0 + 10.0)).abs() <= 0.05, "odd {odd:?}");
    assert!((even[0] - (36.0 - 10.0)).abs() <= 0.05 && (even[2] - (w - 72.0 + 10.0)).abs() <= 0.05, "even {even:?}");
}
