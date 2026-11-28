//! Before Word 2013 layout (compatibility mode below 15) a floating object placed by an offset
//! from its column (`wp:positionH relativeFrom="column"` + `wp:posOffset`, ECMA-376 §20.4.2.10)
//! is measured from where its anchor paragraph's first line of text starts when a float on the
//! left pushes that line in (the float's right edge plus its distance from text), not from the
//! column's left edge. In mode 15 it is measured from the column edge.
//!
//! Measured from PDFs Microsoft 365 Word exported for synthetic probes (2026-11-28): Letter,
//! 1in margins (column left = 72pt page x). Paragraph 1 "First." anchors A, 100 x 100pt, square
//! wrap, column x 0, paragraph y 0, 9pt from text; paragraph 2 (filler) anchors B, 60 x 40pt,
//! column x 150, paragraph y 0. Paragraph 2's first line is beside A, so its text starts at 181.
//! Values are B's left edge, page x.
use super::{rect_shape, shapes};
use crate::*;
use wordcraft_doc::para::{Anchor, Float, Wrap};
use wordcraft_doc::para_block;
use wordcraft_doc::props::{LineSpacing, ParaProps};

const TOL: f32 = 0.5;

fn para(text: &str) -> Paragraph {
    let mut p = Paragraph::with_text(text, CharProps { font: Some("Arial".into()), size: Some(12.0), ..Default::default() });
    p.props = ParaProps { space_before: Some(0.0), space_after: Some(0.0), line_spacing: Some(LineSpacing::Multiple(1.0)), ..Default::default() };
    p
}

fn float(wrap: Wrap, h_rel: Anchor, x: f32, y: f32, dist: f32) -> Float {
    Float { wrap, h_rel, v_rel: Anchor::Paragraph, x, y, dist, ..Default::default() }
}

/// The probe: A (`a`) anchored in "First.", B (`b`) anchored in the filler paragraph, which
/// gets a left indent of `indent` points.
fn doc(mode: u32, a: Float, b: Float, indent: f32) -> Document {
    crate::test_fonts();
    let mut d = Document::new();
    let s = &mut d.last_section;
    (s.page_w, s.page_h) = (612.0, 792.0);
    (s.margin_top, s.margin_right, s.margin_bottom, s.margin_left) = (72.0, 72.0, 72.0, 72.0);
    d.settings.compat_mode = mode;
    let mut p1 = para("First.");
    p1.insert_object(0, rect_shape(100.0, 100.0, a), &Default::default()).unwrap();
    let filler = ["Lorem ipsum dolor sit amet consectetur adipiscing elit sed do eiusmod tempor."; 6].join(" ");
    let mut p2 = para(&filler);
    if indent > 0.0 {
        p2.props.indent_left = Some(indent);
    }
    p2.insert_object(0, rect_shape(60.0, 40.0, b), &Default::default()).unwrap();
    d.body = vec![para_block(p1), para_block(p2)];
    d
}

/// B's left edge on page 1 (page x).
fn b_left(d: &Document) -> f32 {
    let l = layout(d, &mut LayoutCache::new(), &LayoutOptions::default());
    let b = shapes(&l.pages[0].items).into_iter().find(|r| (r.w - 60.0).abs() < 0.01).expect("B is drawn on page 1");
    b.x
}

fn a_left() -> Float {
    float(Wrap::Square, Anchor::Column, 0.0, 0.0, 9.0)
}

fn b_col(x: f32) -> Float {
    float(Wrap::Square, Anchor::Column, x, 0.0, 9.0)
}

fn check(name: &str, d: Document, want: f32) {
    let got = b_left(&d);
    assert!((got - want).abs() <= TOL, "{name}: B left at {got:.2}pt, Word {want:.2}pt (±{TOL})");
}

#[test]
fn before_mode_15_a_column_offset_counts_from_the_text_beside_a_left_float() {
    check("c mode 11", doc(11, a_left(), b_col(150.0), 0.0), 331.0);
    check("c mode 14", doc(14, a_left(), b_col(150.0), 0.0), 331.0);
}

#[test]
fn mode_15_counts_from_the_column() {
    check("c mode 15", doc(15, a_left(), b_col(150.0), 0.0), 222.0);
}

#[test]
fn margin_offsets_right_floats_and_top_and_bottom_floats_shift_nothing() {
    check("g margin", doc(14, a_left(), float(Wrap::Square, Anchor::Margin, 150.0, 0.0, 9.0), 0.0), 222.0);
    check("r A on the right", doc(14, float(Wrap::Square, Anchor::Column, 300.0, 0.0, 9.0), b_col(150.0), 0.0), 222.0);
    check("t A top and bottom", doc(14, float(Wrap::TopAndBottom, Anchor::Column, 0.0, 0.0, 9.0), b_col(150.0), 0.0), 222.0);
}

#[test]
fn the_shift_is_the_left_float_edge_and_its_distance_not_the_indent() {
    check("d A distance 0", doc(14, float(Wrap::Square, Anchor::Column, 0.0, 0.0, 0.0), b_col(150.0), 0.0), 322.0);
    check("i paragraph indent 36", doc(14, a_left(), b_col(150.0), 36.0), 331.0);
    check("n B at -20", doc(14, a_left(), b_col(-20.0), 0.0), 161.0);
}

#[test]
fn neither_b_own_offset_down_nor_its_wrap_matters() {
    check("yy B 150 down", doc(14, a_left(), float(Wrap::Square, Anchor::Column, 150.0, 150.0, 9.0), 0.0), 331.0);
    check("w B in front of text", doc(14, a_left(), float(Wrap::InFrontOfText, Anchor::Column, 150.0, 0.0, 9.0), 0.0), 331.0);
    check("b B top and bottom", doc(14, a_left(), float(Wrap::TopAndBottom, Anchor::Column, 150.0, 0.0, 9.0), 0.0), 331.0);
}
