//! Category tick mark interval (`c:tickMarkSkip`, ECMA-376 Part 1 §21.2.2.209) on the category
//! gridlines, and a reversed x axis (`c:orientation val="maxMin"`) on a scatter chart.

use super::*;
use wordcraft_doc::THEME_COLORS;

const NS: &str =
    r#"xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main""#;
const GRIDLINE: Rgb = Rgb(0x12, 0x34, 0x56);
const DOTS: Rgb = Rgb(0x00, 0x80, 0x00);

fn items(plot: &str) -> Vec<GraphicItem> {
    let x = format!(r#"<c:chartSpace {NS}><c:chart><c:autoTitleDeleted val="1"/><c:plotArea>{plot}</c:plotArea></c:chart></c:chartSpace>"#);
    let space = crate::xml::parse(x.as_bytes()).unwrap();
    chart_items(&space, &THEME_COLORS, 400.0, 300.0)
}

/// Six categories with category gridlines in their own colour; `extra` goes in the category axis.
fn gridlines(extra: &str) -> usize {
    let pts: String = (0..6).map(|k| format!(r#"<c:pt idx="{k}"><c:v>{}</c:v></c:pt>"#, k + 1)).collect();
    let plot = format!(
        r#"<c:barChart><c:barDir val="col"/><c:grouping val="clustered"/><c:ser><c:idx val="0"/><c:val><c:numLit><c:ptCount val="6"/>{pts}</c:numLit></c:val></c:ser><c:axId val="1"/><c:axId val="2"/></c:barChart><c:catAx><c:axId val="1"/>{extra}<c:majorGridlines><c:spPr><a:ln><a:solidFill><a:srgbClr val="123456"/></a:solidFill></a:ln></c:spPr></c:majorGridlines><c:crossAx val="2"/></c:catAx><c:valAx><c:axId val="2"/><c:crossAx val="1"/></c:valAx>"#
    );
    items(&plot).iter().filter(|it| matches!(it, GraphicItem::Path { stroke: Some(c), .. } if *c == GRIDLINE)).count()
}

#[test]
fn tick_mark_skip_spaces_the_category_gridlines() {
    let every = gridlines("");
    let third = gridlines(r#"<c:tickMarkSkip val="3"/>"#);
    assert!(third > 0 && third < every, "{third} of {every}");
    // Out of range: every boundary, as without it.
    assert_eq!(gridlines(r#"<c:tickMarkSkip val="0"/>"#), every);
}

/// x of the scatter's marker for each x value, in point order.
fn markers(x_axis: &str) -> Vec<f32> {
    let plot = format!(
        r#"<c:scatterChart><c:ser><c:idx val="0"/><c:spPr><a:solidFill><a:srgbClr val="008000"/></a:solidFill><a:ln><a:noFill/></a:ln></c:spPr><c:xVal><c:numLit><c:ptCount val="3"/><c:pt idx="0"><c:v>1</c:v></c:pt><c:pt idx="1"><c:v>5</c:v></c:pt><c:pt idx="2"><c:v>9</c:v></c:pt></c:numLit></c:xVal><c:yVal><c:numLit><c:ptCount val="3"/><c:pt idx="0"><c:v>1</c:v></c:pt><c:pt idx="1"><c:v>2</c:v></c:pt><c:pt idx="2"><c:v>3</c:v></c:pt></c:numLit></c:yVal></c:ser><c:axId val="1"/><c:axId val="2"/></c:scatterChart><c:valAx><c:axId val="1"/>{x_axis}<c:axPos val="b"/></c:valAx><c:valAx><c:axId val="2"/><c:axPos val="l"/></c:valAx>"#
    );
    items(&plot)
        .iter()
        .filter_map(|it| match it {
            GraphicItem::Shape { rect, fill: Some(c), .. } if *c == DOTS => Some(rect[0] + rect[2] / 2.0),
            _ => None,
        })
        .collect()
}

#[test]
fn reversed_scatter_x_axis_puts_larger_x_on_the_left() {
    let fwd = markers("");
    assert!(fwd.len() == 3 && fwd.windows(2).all(|w| w[0] < w[1]), "{fwd:?}");
    let rev = markers(r#"<c:scaling><c:orientation val="maxMin"/></c:scaling>"#);
    assert!(rev.len() == 3 && rev.windows(2).all(|w| w[0] > w[1]), "{rev:?}");
}
