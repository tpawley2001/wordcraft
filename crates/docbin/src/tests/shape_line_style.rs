//! Word 97-2003 drawing shapes keep their outline dash (lineDashing) and arrowheads
//! (lineStart/EndArrowhead, widths and lengths) from the shape's FOPT ([MS-ODRAW] §2.3.8).
//! OfficeArt records are hand-built in code; no file produced by Word is used.

use wordcraft_doc::connector::{ArrowKind, ArrowSize, ArrowStyle, ShapeExtra};
use wordcraft_doc::line_dash::LineDash;
use wordcraft_doc::para::InlineObject;

use super::drawing::{art_content, fopt, fsp, sp, spa, spa_flags};
use super::{StructSpec, plc, read, struct_doc, structured_spec};

/// The `extra` of the one floating shape of type `spt` with simple FOPT properties `props`.
fn extra(spt: u16, props: &[(u16, u32)]) -> ShapeExtra {
    let shape = if props.is_empty() { sp(&[fsp(spt, 1026, 0xA00)]) } else { sp(&[fsp(spt, 1026, 0xA00), fopt(props, &[])]) };
    let art = art_content(&[], &[shape]);
    let spas = plc(&[1, 3], &spa(1026, [0, 0, 1440, 720], spa_flags(0, 0, 3, false)));
    let text = "A\u{8}B\r";
    let ccp = text.chars().count() as u32;
    let spec = StructSpec { text, extra_pairs: vec![(40, spas), (50, art)], ..structured_spec(text, ccp) };
    let doc = read(&struct_doc(&spec)).expect("opens");
    let objs = &doc.body.first().and_then(|b| b.as_para()).expect("para").objects;
    match objs.first() {
        Some(InlineObject::Shape { extra, .. }) => extra.clone(),
        other => panic!("spt {spt}: {other:?}"),
    }
}

fn style(kind: ArrowKind, width: ArrowSize, length: ArrowSize) -> ArrowStyle {
    ArrowStyle { kind, width, length }
}

#[test]
fn a_dashed_line_with_an_end_arrow() {
    let e = extra(20, &[(0x01CE, 6), (0x01D1, 1)]);
    assert_eq!(e.dash, LineDash::Dash);
    assert!(!e.arrow_start);
    assert!(e.arrow_end);
    assert_eq!(e.end_style, style(ArrowKind::Triangle, ArrowSize::Medium, ArrowSize::Medium));
    assert_eq!(e.start_style, ArrowStyle::default());
}

#[test]
fn arrowhead_kinds_widths_and_lengths() {
    let e = extra(20, &[(0x01D0, 5), (0x01D2, 2), (0x01D3, 0), (0x01D1, 2), (0x01D4, 0), (0x01D5, 2)]);
    assert!(e.arrow_start && e.arrow_end);
    assert_eq!(e.start_style, style(ArrowKind::Arrow, ArrowSize::Large, ArrowSize::Small));
    assert_eq!(e.end_style, style(ArrowKind::Stealth, ArrowSize::Small, ArrowSize::Large));
    assert_eq!(e.dash, LineDash::Solid);
}

#[test]
fn outline_dash_styles() {
    for (v, want) in [
        (0, LineDash::Solid),
        (1, LineDash::SystemDash),
        (2, LineDash::SystemDot),
        (3, LineDash::SystemDashDot),
        (4, LineDash::SystemDashDotDot),
        (5, LineDash::Dot),
        (6, LineDash::Dash),
        (7, LineDash::LongDash),
        (8, LineDash::DashDot),
        (9, LineDash::LongDashDot),
        (10, LineDash::LongDashDotDot),
        (99, LineDash::Solid),
    ] {
        let e = extra(1, &[(0x01CE, v)]);
        assert_eq!(e.dash, want, "lineDashing {v}");
        assert!(!e.arrow_start && !e.arrow_end, "lineDashing {v}");
    }
}

#[test]
fn a_plain_shape_has_no_extra() {
    assert!(extra(1, &[]).is_empty());
}
