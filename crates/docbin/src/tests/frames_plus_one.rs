//! Frame positions in `.doc` are "plus one" values ([MS-DOC] §2.9.351 XAS_plusOne, §2.9.357
//! YAS_plusOne; sprmPDxaAbs, sprmPDyaAbs §2.6.2): the position in twips is the stored value minus
//! one, and a stored 0 is a code: Left horizontally, Inline vertically (the vertical default).
//! The negative codes (-4, -8, ...) are alignments, as before.
//!
//! Existing fixtures in `frames.rs` / `table_float_tap.rs` that store a plain position move by +1
//! so their asserted positions stay (alignment codes never change); `frames.rs`' 1135 comes from a
//! real template and now reads as 56.7 pt (1134 twips = 2 cm).

use super::{RichSpec, grpprl, read, rich_doc};
use wordcraft_doc::Document;
use wordcraft_doc::props::TextFrame;

const P_PC: u16 = 0x261B;
const P_DXA_ABS: u16 = 0x8418;
const P_DYA_ABS: u16 = 0x8419;
const P_DXA_WIDTH: u16 = 0x841A;

fn doc(papx: Vec<u8>) -> Document {
    let spec = RichSpec {
        text: "Box\r",
        styles: vec![(1, 0x0FFF, "Normal", Vec::new(), Vec::new())],
        fonts: vec!["Times New Roman"],
        chpx_runs: vec![(0, Vec::new())],
        papx_entries: vec![(0, 0, papx)],
    };
    read(&rich_doc(&spec)).expect("opens")
}

fn frame(xas: Option<i16>, yas: Option<i16>) -> TextFrame {
    let x = xas.map(i16::to_le_bytes);
    let y = yas.map(i16::to_le_bytes);
    let w = 2880i16.to_le_bytes();
    let mut prls: Vec<(u16, &[u8])> = vec![(P_PC, &[0x60]), (P_DXA_WIDTH, &w)];
    if let Some(x) = &x {
        prls.push((P_DXA_ABS, x));
    }
    if let Some(y) = &y {
        prls.push((P_DYA_ABS, y));
    }
    let d = doc(grpprl(&prls));
    d.body.iter().filter_map(|b| b.as_para()).next().expect("paragraph").props.frame.clone().expect("a frame")
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.001
}

#[test]
fn vertical_zero_is_inline() {
    let f = frame(Some(1441), Some(0));
    assert_eq!(f.y_align.as_deref(), Some("inline"));
    assert!(close(f.y, 0.0), "y {}", f.y);
}

#[test]
fn a_frame_without_a_vertical_position_is_inline() {
    let f = frame(Some(1441), None);
    assert_eq!(f.y_align.as_deref(), Some("inline"));
}

#[test]
fn positions_are_the_stored_value_minus_one() {
    // (stored XAS, stored YAS) -> (x pt, y pt)
    let cases: [(i16, i16, f32, f32); 4] = [(1, 1, 0.0, 0.0), (1441, 1135, 72.0, 56.7), (2881, 21, 144.0, 1.0), (-1, -1, -0.1, -0.1)];
    for (xas, yas, x, y) in cases {
        let f = frame(Some(xas), Some(yas));
        assert_eq!((f.x_align.as_deref(), f.y_align.as_deref()), (None, None), "XAS {xas} YAS {yas}");
        assert!(close(f.x, x) && close(f.y, y), "XAS {xas} YAS {yas}: got ({}, {}), want ({x}, {y})", f.x, f.y);
    }
}

#[test]
fn horizontal_zero_is_left() {
    let f = frame(Some(0), Some(1));
    assert_eq!(f.x_align.as_deref(), Some("left"));
    assert!(close(f.x, 0.0));
    assert_eq!(f.y_align, None);
}

#[test]
fn alignment_codes_are_unchanged() {
    let f = frame(Some(-4), Some(-8));
    assert_eq!((f.x_align.as_deref(), f.y_align.as_deref()), (Some("center"), Some("center")));
    let f = frame(Some(-16), Some(-20));
    assert_eq!((f.x_align.as_deref(), f.y_align.as_deref()), (Some("outside"), Some("outside")));
}

#[test]
fn extreme_values_do_not_panic() {
    for v in [i16::MIN, i16::MAX, -31680, 31682] {
        let f = frame(Some(v), Some(v));
        assert!(f.x.is_finite() && f.y.is_finite());
    }
}
