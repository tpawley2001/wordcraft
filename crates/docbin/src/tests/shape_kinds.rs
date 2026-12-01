//! Word 97-2003 drawing shapes: each OfficeArt preset type ([MS-ODRAW] §2.4.24 MSOSPT, the FSP
//! record's instance) is drawn as the same shape kind a DOCX VML shape of that type gets.
//! OfficeArt records are hand-built in code; no file produced by Word is used.

use wordcraft_doc::fill::Fill;
use wordcraft_doc::para::{InlineObject, ShapeKind};
use wordcraft_doc::props::Rgb;

use super::drawing::{art_content, fsp, sp, spa, spa_flags};
use super::{StructSpec, plc, read, struct_doc, structured_spec};

/// The objects read from a .doc whose one paragraph anchors one floating shape of each type in
/// `spts` (in front of the text, no fill or line properties of its own).
fn shapes(spts: &[u16]) -> Vec<InlineObject> {
    let spids: Vec<u32> = (0..spts.len() as u32).map(|i| 1026 + i).collect();
    let art = art_content(&[], &spts.iter().zip(&spids).map(|(&t, &id)| sp(&[fsp(t, id, 0xA00)])).collect::<Vec<_>>());
    let flags = spa_flags(0, 0, 3, false);
    let n = spts.len() as u32;
    let cps: Vec<u32> = (1..=n).chain([n + 2]).collect();
    let spas: Vec<u8> = spids.iter().flat_map(|&id| spa(id, [0, 0, 1440, 720], flags)).collect();
    let text: &'static str = Box::leak(format!("A{}B\r", "\u{8}".repeat(spts.len())).into_boxed_str());
    let ccp = text.chars().count() as u32;
    let spec = StructSpec { text, extra_pairs: vec![(40, plc(&cps, &spas)), (50, art)], ..structured_spec(text, ccp) };
    let doc = read(&struct_doc(&spec)).expect("opens");
    doc.body.first().and_then(|b| b.as_para()).expect("para").objects.clone()
}

fn kind_and_fill(o: &InlineObject) -> (ShapeKind, Option<Fill>) {
    match o {
        InlineObject::Shape { kind, fill, .. } => (*kind, fill.clone()),
        other => panic!("{other:?}"),
    }
}

#[test]
fn each_shape_type_reads_as_the_vml_shape_kind() {
    use ShapeKind::*;
    let white = Some(Fill::solid(Rgb::WHITE));
    let cases: &[(u16, ShapeKind, bool)] = &[
        (1, Rectangle, true),
        (8, Rectangle, true),
        (13, Arrow, true),
        (69, ArrowLeftRight, true),
        (70, ArrowUpDown, true),
        (93, Arrow, true),
        (94, Arrow, true),
        (21, RoundedRectangle, true),
        (23, Ellipse, true),
        (33, ElbowConnector, false),
        (34, ElbowConnector, false),
        (35, ElbowConnector, false),
        (36, ElbowConnector, false),
        (37, CurvedConnector, false),
        (38, CurvedConnector, false),
        (39, CurvedConnector, false),
        (40, CurvedConnector, false),
        (58, Star8, true),
        (59, Star16, true),
        (60, Star32, true),
        (92, Star24, true),
        (187, Star4, true),
        (62, RoundedRectangle, true),
        (63, Ellipse, true),
        (106, Ellipse, true),
        (110, Diamond, true),
        (116, RoundedRectangle, true),
        (176, RoundedRectangle, true),
        (120, Ellipse, true),
        (130, Ellipse, true),
        (127, Triangle, true),
        (128, Triangle, true),
        (201, Rectangle, true),
    ];
    for &(spt, kind, filled) in cases {
        let objs = shapes(&[spt]);
        assert_eq!(objs.len(), 1, "spt {spt}: {objs:?}");
        let want = (kind, if filled { white.clone() } else { None });
        assert_eq!(objs.first().map(kind_and_fill), Some(want), "spt {spt}");
    }
}

#[test]
fn several_types_in_one_paragraph_keep_their_order() {
    let got: Vec<_> = shapes(&[38, 110, 1]).iter().map(|o| kind_and_fill(o).0).collect();
    assert_eq!(got, [ShapeKind::CurvedConnector, ShapeKind::Diamond, ShapeKind::Rectangle]);
}

#[test]
fn a_freeform_is_still_left_out() {
    // spt 0: a freeform whose path is not read is better left out than drawn as a box.
    let got: Vec<_> = shapes(&[0, 1]).iter().map(|o| kind_and_fill(o).0).collect();
    assert_eq!(got, [ShapeKind::Rectangle]);
}

#[test]
fn circular_arrows_are_filled_freeforms_not_boxes() {
    let objs = shapes(&[100, 99, 1]);
    assert_eq!(objs.len(), 3, "{objs:?}");
    for o in &objs[..2] {
        let InlineObject::Shape { kind, fill, freeform, w, h, .. } = o else { panic!("{o:?}") };
        assert_eq!(*kind, ShapeKind::Freeform);
        assert_eq!(*fill, Some(Fill::solid(Rgb::WHITE)));
        let f = freeform.as_deref().expect("path");
        assert_eq!(f.paths.len(), 1);
        assert!(f.paths[0].closed);
        // The head reaches past the box's right side; the box keeps its size.
        assert!(f.paths[0].pts.iter().any(|p| p[0] > *w) && f.paths[0].pts.iter().all(|p| p[1] < *h));
    }
    assert_eq!(kind_and_fill(&objs[2]).0, ShapeKind::Rectangle);
}

#[test]
fn right_arrow_callout_and_curved_right_arrow_are_drawn_as_their_outline() {
    for spt in [78u16, 102] {
        let objs = shapes(&[spt]);
        let Some(InlineObject::Shape { kind, w, h, fill, freeform, .. }) = objs.first() else { panic!("spt {spt}: {objs:?}") };
        assert_eq!(*kind, ShapeKind::Freeform, "spt {spt}");
        assert!(fill.is_some(), "spt {spt} keeps its fill");
        let ff = freeform.as_ref().expect("an outline");
        assert_eq!(ff.paths.len(), 1, "spt {spt}");
        let path = ff.paths.first().expect("one path");
        assert!(path.closed, "spt {spt}");
        let (xs, ys): (Vec<f32>, Vec<f32>) = path.pts.iter().map(|p| (p[0], p[1])).unzip();
        let span = |v: &[f32]| (v.iter().copied().fold(f32::INFINITY, f32::min), v.iter().copied().fold(f32::NEG_INFINITY, f32::max));
        let ((x0, x1), (y0, y1)) = (span(&xs), span(&ys));
        // Fills the box (the curved arrow's lowest barb is just above its bottom).
        let inside = x0 > -0.1 && y0 > -0.1 && x1 < w + 0.1 && y1 < h + 0.1;
        let fills = x0 < 0.1 && y0 < 0.1 && x1 > w * 0.95 && y1 > h * 0.95;
        assert!(inside && fills, "spt {spt}: {x0},{y0} {x1},{y1} in {w}x{h}");
    }
}
