//! "Invert if negative" (`c:invertIfNegative`, ECMA-376 Part 1 §21.2.2.86) with Word 2010's invert colour
//! (`c14:invertSolidFillFmt`, [MS-ODRAWXML] 2.7.1.1): negative bars of a red series with values
//! 10, -5, 20, -8 are drawn white, or in the invert colour, while positive bars keep the series fill.

use super::*;
use wordcraft_doc::THEME_COLORS;

const NS: &str =
    r#"xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main""#;
const RED: Rgb = Rgb(0xFF, 0, 0);
const WHITE: Rgb = Rgb(0xFF, 0xFF, 0xFF);
const GREEN: Rgb = Rgb(0, 0x80, 0);

fn ext(hex: &str) -> String {
    format!(
        r#"<c:extLst><c:ext uri="{{6F2FDCE9-48DA-4B69-8628-5D25D57E5C99}}" xmlns:c14="http://schemas.microsoft.com/office/drawing/2007/8/2/chart"><c14:invertSolidFillFmt><c14:spPr xmlns:c14="http://schemas.microsoft.com/office/drawing/2007/8/2/chart"><a:solidFill><a:srgbClr val="{hex}"/></a:solidFill></c14:spPr></c14:invertSolidFillFmt></c:ext></c:extLst>"#
    )
}

/// One red series; `inv` goes after c:spPr (where CT_BarSer puts c:invertIfNegative), `dpt` after it, `tail`
/// at the end of the series (c:extLst).
fn draw(inv: &str, dpt: &str, tail: &str) -> Vec<GraphicItem> {
    let vals = [10.0, -5.0, 20.0, -8.0];
    let cats: String = (0..4).map(|k| format!(r#"<c:pt idx="{k}"><c:v>k{k}</c:v></c:pt>"#)).collect();
    let pts: String = vals.iter().enumerate().map(|(k, v)| format!(r#"<c:pt idx="{k}"><c:v>{v}</c:v></c:pt>"#)).collect();
    let x = format!(
        r#"<c:chartSpace {NS}><c:chart><c:autoTitleDeleted val="1"/><c:plotArea><c:barChart><c:barDir val="col"/><c:grouping val="clustered"/><c:ser><c:idx val="0"/><c:order val="0"/><c:spPr><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill><a:ln><a:noFill/></a:ln></c:spPr>{inv}{dpt}<c:cat><c:strRef><c:strCache><c:ptCount val="4"/>{cats}</c:strCache></c:strRef></c:cat><c:val><c:numRef><c:numCache><c:ptCount val="4"/>{pts}</c:numCache></c:numRef></c:val>{tail}</c:ser><c:gapWidth val="150"/><c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/><c:axPos val="b"/><c:crossAx val="2"/></c:catAx><c:valAx><c:axId val="2"/><c:axPos val="l"/><c:crossAx val="1"/></c:valAx></c:plotArea></c:chart></c:chartSpace>"#
    );
    let space = crate::xml::parse(x.as_bytes()).unwrap();
    chart_items(&space, &THEME_COLORS, 400.0, 300.0)
}

fn bbox(segs: &[PathSeg]) -> [f32; 4] {
    let p: Vec<(f32, f32)> = segs
        .iter()
        .filter_map(|s| match s {
            PathSeg::Move(x, y) | PathSeg::Line(x, y) => Some((*x, *y)),
            _ => None,
        })
        .collect();
    [
        p.iter().map(|q| q.0).fold(f32::INFINITY, f32::min),
        p.iter().map(|q| q.1).fold(f32::INFINITY, f32::min),
        p.iter().map(|q| q.0).fold(f32::NEG_INFINITY, f32::max),
        p.iter().map(|q| q.1).fold(f32::NEG_INFINITY, f32::max),
    ]
}

/// The four bars' boxes, from the plain chart (every bar red).
fn bar_boxes() -> Vec<[f32; 4]> {
    let items = draw("", "", "");
    let b: Vec<[f32; 4]> = items
        .iter()
        .filter_map(|it| match it {
            GraphicItem::Path { segs, fill: Some(c), .. } if *c == RED => Some(bbox(segs)),
            _ => None,
        })
        .collect();
    assert_eq!(b.len(), 4, "four red bars in the plain chart: {b:?}");
    b
}

/// The fill drawn at each bar's box (the last fill with that exact box: later items paint over earlier ones).
fn bar_fills(items: &[GraphicItem]) -> Vec<Rgb> {
    let near = |a: [f32; 4], b: [f32; 4]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.05);
    bar_boxes()
        .into_iter()
        .map(|want| {
            items
                .iter()
                .rev()
                .find_map(|it| match it {
                    GraphicItem::Path { segs, fill: Some(c), .. } if near(bbox(segs), want) => Some(*c),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("no fill at {want:?}"))
        })
        .collect()
}

const INV: &str = r#"<c:invertIfNegative val="1"/>"#;
const NO_INV: &str = r#"<c:invertIfNegative val="0"/>"#;

#[test]
fn without_invert_every_bar_keeps_the_series_fill() {
    assert_eq!(bar_fills(&draw("", "", "")), vec![RED; 4]);
    assert_eq!(bar_fills(&draw(NO_INV, "", "")), vec![RED; 4]);
}

#[test]
fn invert_without_a_colour_draws_negative_bars_white() {
    assert_eq!(bar_fills(&draw(INV, "", "")), vec![RED, WHITE, RED, WHITE]);
    assert_eq!(bar_fills(&draw("<c:invertIfNegative/>", "", "")), vec![RED, WHITE, RED, WHITE], "no val = true");
}

#[test]
fn invert_with_word_2010_colour_uses_it() {
    assert_eq!(bar_fills(&draw(INV, "", &ext("008000"))), vec![RED, GREEN, RED, GREEN]);
}

#[test]
fn the_invert_colour_alone_does_nothing() {
    assert_eq!(bar_fills(&draw(NO_INV, "", &ext("008000"))), vec![RED; 4]);
    assert_eq!(bar_fills(&draw("", "", &ext("008000"))), vec![RED; 4]);
}

#[test]
fn a_data_point_can_turn_inversion_off_for_itself() {
    let dpt = r#"<c:dPt><c:idx val="3"/><c:invertIfNegative val="0"/><c:bubble3D val="0"/></c:dPt>"#;
    assert_eq!(bar_fills(&draw(INV, dpt, "")), vec![RED, WHITE, RED, RED]);
}

#[test]
fn bar_boxes_do_not_move() {
    // Inverting changes colours only: the white bars sit exactly where the red ones were.
    let inv = draw(INV, "", "");
    assert_eq!(bar_fills(&inv).len(), 4);
}
