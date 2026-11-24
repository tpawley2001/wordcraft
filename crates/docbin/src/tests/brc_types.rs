//! Every Word 97-2003 border line type ([MS-DOC] §2.9.22 BrcType, which names the ECMA-376 Part 1
//! §17.18.2 `ST_Border` value of each) opens as that line, so a save to .docx writes it back.

use crate::fmt::{brc, brc80};
use BorderStyle as S;
use wordcraft_doc::props::BorderStyle;

/// brcType -> the model style and its `w:val`.
const TYPES: &[(u8, BorderStyle, &str)] = &[
    (0x01, S::Single, "single"),
    (0x02, S::Thick, "thick"),
    (0x03, S::Double, "double"),
    (0x05, S::Single, "single"),
    (0x06, S::Dotted, "dotted"),
    (0x07, S::Dashed, "dashed"),
    (0x08, S::DotDash, "dotDash"),
    (0x09, S::DotDotDash, "dotDotDash"),
    (0x0A, S::Triple, "triple"),
    (0x0B, S::ThinThickSmallGap, "thinThickSmallGap"),
    (0x0C, S::ThickThinSmallGap, "thickThinSmallGap"),
    (0x0D, S::ThinThickThinSmallGap, "thinThickThinSmallGap"),
    (0x0E, S::ThinThickMediumGap, "thinThickMediumGap"),
    (0x0F, S::ThickThinMediumGap, "thickThinMediumGap"),
    (0x10, S::ThinThickThinMediumGap, "thinThickThinMediumGap"),
    (0x11, S::ThinThickLargeGap, "thinThickLargeGap"),
    (0x12, S::ThickThinLargeGap, "thickThinLargeGap"),
    (0x13, S::ThinThickThinLargeGap, "thinThickThinLargeGap"),
    (0x14, S::Wave, "wave"),
    (0x15, S::DoubleWave, "doubleWave"),
    (0x16, S::Dashed, "dashed"),
    (0x17, S::DashDotStroked, "dashDotStroked"),
    (0x18, S::ThreeDEmboss, "threeDEmboss"),
    (0x19, S::ThreeDEngrave, "threeDEngrave"),
    (0x1A, S::Outset, "outset"),
    (0x1B, S::Inset, "inset"),
];

/// A Brc80: dptLineWidth 24 (3 pt), the type, Ico 1 (black), dptSpace 1.
fn brc80_of(ty: u8) -> [u8; 4] {
    [24, ty, 1, 1]
}

/// A BrcOperand: cb 8, then a Brc: automatic colour, dptLineWidth 24, the type, dptSpace 1.
fn brc_of(ty: u8) -> [u8; 9] {
    [8, 0, 0, 0, 0, 24, ty, 1, 0]
}

#[test]
fn every_brc80_line_type_reads_as_its_own_style() {
    for &(ty, style, val) in TYPES {
        let b = brc80(&brc80_of(ty)).expect("a border");
        assert_eq!((ty, b.style), (ty, style), "brcType {ty:#04x}");
        assert_eq!(b.style.ooxml(), val, "brcType {ty:#04x}");
        assert_eq!(b.width, 3.0, "brcType {ty:#04x}: the width is dptLineWidth / 8 for every type");
        assert_eq!(b.space, 1.0);
    }
}

#[test]
fn every_brc_line_type_reads_as_its_own_style() {
    for &(ty, style, val) in TYPES {
        let b = brc(&brc_of(ty)).expect("a border");
        assert_eq!((ty, b.style), (ty, style), "brcType {ty:#04x}");
        assert_eq!(b.style.ooxml(), val, "brcType {ty:#04x}");
        assert_eq!(b.width, 3.0, "brcType {ty:#04x}");
    }
}

#[test]
fn no_border_and_unlisted_types_are_unchanged() {
    assert_eq!(brc80(&brc80_of(0x00)).map(|b| b.style), Some(S::None));
    assert_eq!(brc80(&brc80_of(0x04)).map(|b| b.style), Some(S::Single));
    assert_eq!(brc80(&brc80_of(0x1C)).map(|b| b.style), Some(S::Single));
    assert_eq!(brc80(&[0xFF; 4]).map(|b| b.style), Some(S::None), "all bits set: no border");
}
