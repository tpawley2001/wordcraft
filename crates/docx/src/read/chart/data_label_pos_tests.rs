//! Where data labels go (`c:dLblPos`, ECMA-376 Part 1 §21.2.2.48) and hostile label settings.

use super::*;
use wordcraft_doc::THEME_COLORS;

const NS: &str =
    r#"xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main""#;

/// A clustered column chart (axes deleted) of one series with the values 10 and 40.
fn column(dlbls: &str) -> Vec<GraphicItem> {
    let x = format!(
        r#"<c:chartSpace {NS}><c:chart><c:autoTitleDeleted val="1"/><c:plotArea><c:barChart><c:barDir val="col"/><c:grouping val="clustered"/><c:ser><c:idx val="0"/><c:order val="0"/><c:tx><c:v>S</c:v></c:tx>{dlbls}<c:val><c:numLit><c:ptCount val="2"/><c:pt idx="0"><c:v>10</c:v></c:pt><c:pt idx="1"><c:v>40</c:v></c:pt></c:numLit></c:val></c:ser><c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/><c:delete val="1"/><c:axPos val="b"/><c:crossAx val="2"/></c:catAx><c:valAx><c:axId val="2"/><c:delete val="1"/><c:axPos val="l"/><c:crossAx val="1"/></c:valAx></c:plotArea><c:plotVisOnly val="1"/></c:chart></c:chartSpace>"#
    );
    chart_items(&crate::xml::parse(x.as_bytes()).unwrap(), &THEME_COLORS, 400.0, 300.0)
}

/// The tall bar (value 40): its top and bottom edge.
fn tall_bar(items: &[GraphicItem]) -> (f32, f32) {
    items
        .iter()
        .filter_map(|it| match it {
            GraphicItem::Path { segs, fill: Some(_), .. } => {
                let ys: Vec<f32> = segs
                    .iter()
                    .filter_map(|s| match s {
                        PathSeg::Move(_, y) | PathSeg::Line(_, y) => Some(*y),
                        _ => None,
                    })
                    .collect();
                Some((ys.iter().copied().fold(f32::MAX, f32::min), ys.iter().copied().fold(f32::MIN, f32::max)))
            }
            _ => None,
        })
        .max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)))
        .unwrap()
}

/// The vertical centre and colour of the label "40".
fn label_40(items: &[GraphicItem]) -> (f32, Rgb) {
    items
        .iter()
        .find_map(|it| match it {
            GraphicItem::Text { rect, text, color, .. } if text == "40" => Some((rect[1] + rect[3] / 2.0, *color)),
            _ => None,
        })
        .unwrap()
}

#[test]
fn centred_and_inside_base_labels_sit_inside_the_column() {
    let (top, bottom) = tall_bar(&column(r#"<c:dLbls><c:showVal val="1"/></c:dLbls>"#));
    let (out_y, out_c) = label_40(&column(r#"<c:dLbls><c:showVal val="1"/></c:dLbls>"#));
    assert!(out_y < top, "a clustered column's label is above it by default");
    let (ctr_y, ctr_c) = label_40(&column(r#"<c:dLbls><c:dLblPos val="ctr"/><c:showVal val="1"/></c:dLbls>"#));
    assert!(ctr_y > top && ctr_y < bottom, "ctr is inside the column");
    assert!((ctr_y - (top + bottom) / 2.0).abs() < 1.0, "ctr is at the column's middle");
    assert_ne!(ctr_c, out_c, "an inside label is drawn in a colour that shows on the fill");
    let (base_y, _) = label_40(&column(r#"<c:dLbls><c:dLblPos val="inBase"/><c:showVal val="1"/></c:dLbls>"#));
    assert!(base_y > ctr_y && base_y < bottom, "inBase is inside, near the base");
    let (end_y, _) = label_40(&column(r#"<c:dLbls><c:dLblPos val="inEnd"/><c:showVal val="1"/></c:dLbls>"#));
    assert!(end_y > top && end_y < ctr_y, "inEnd is inside, near the end");
}

#[test]
fn a_position_columns_dont_allow_falls_back_to_the_default() {
    let (y, _) = label_40(&column(r#"<c:dLbls><c:dLblPos val="bestFit"/><c:showVal val="1"/></c:dLbls>"#));
    let (dflt, _) = label_40(&column(r#"<c:dLbls><c:showVal val="1"/></c:dLbls>"#));
    assert_eq!(y, dflt);
}

#[test]
fn hostile_label_settings_are_capped() {
    let sep = "\n".repeat(100) + &"x".repeat(10_000);
    let d = format!(
        r#"<c:dLbls><c:dLbl><c:idx val="99999999999"/><c:showSerName/></c:dLbl><c:dLbl><c:idx val="-1"/></c:dLbl><c:showSerName/><c:showVal/><c:separator>{sep}</c:separator></c:dLbls>"#
    );
    let items = column(&d);
    let texts = items.iter().filter(|it| matches!(it, GraphicItem::Text { .. })).count();
    assert!(texts <= 2 * 20, "at most 20 lines per label: {texts}");
    assert!(texts > 0);
}
