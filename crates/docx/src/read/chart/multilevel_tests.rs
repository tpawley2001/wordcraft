//! Multi-level category labels (`c:multiLvlStrRef`/`c:multiLvlStrCache`, ECMA-376 Part 1 §21.2.2.114-115,
//! `c:lvl` §21.2.2.99; `c:noMultiLvlLbl`) and deleted legend entries (`c:legendEntry` with `c:delete`,
//! §21.2.2.94) in charts from Word. Coordinates: y grows downwards.

use super::*;
use wordcraft_doc::THEME_COLORS;

const NS: &str =
    r#"xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main""#;

/// Categories Q1 Q2 Q1 Q2 grouped under 2025 (idx 0) and 2026 (idx 2).
const MULTI: &str = r#"<c:cat><c:multiLvlStrRef><c:f>Sheet1!$A$2:$B$5</c:f><c:multiLvlStrCache><c:ptCount val="4"/><c:lvl><c:pt idx="0"><c:v>Q1</c:v></c:pt><c:pt idx="1"><c:v>Q2</c:v></c:pt><c:pt idx="2"><c:v>Q1</c:v></c:pt><c:pt idx="3"><c:v>Q2</c:v></c:pt></c:lvl><c:lvl><c:pt idx="0"><c:v>2025</c:v></c:pt><c:pt idx="2"><c:v>2026</c:v></c:pt></c:lvl></c:multiLvlStrCache></c:multiLvlStrRef></c:cat>"#;

fn values(n: usize, base: usize) -> String {
    let pts: String = (0..n).map(|i| format!(r#"<c:pt idx="{i}"><c:v>{}</c:v></c:pt>"#, base + i)).collect();
    format!(r#"<c:val><c:numRef><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val="{n}"/>{pts}</c:numCache></c:numRef></c:val>"#)
}

fn ser(i: usize, name: &str, cat: &str, n: usize) -> String {
    format!(
        r#"<c:ser><c:idx val="{i}"/><c:order val="{i}"/><c:tx><c:strRef><c:strCache><c:ptCount val="1"/><c:pt idx="0"><c:v>{name}</c:v></c:pt></c:strCache></c:strRef></c:tx>{cat}{}</c:ser>"#,
        values(n, 5 + i)
    )
}

fn draw(plot: &str, cat_ax_extra: &str, legend: &str) -> Vec<GraphicItem> {
    let x = format!(
        r#"<c:chartSpace {NS}><c:chart><c:autoTitleDeleted val="1"/><c:plotArea>{plot}<c:catAx><c:axId val="1"/><c:delete val="0"/><c:axPos val="b"/><c:crossAx val="2"/>{cat_ax_extra}</c:catAx><c:valAx><c:axId val="2"/><c:delete val="0"/><c:axPos val="l"/><c:crossAx val="1"/></c:valAx></c:plotArea>{legend}</c:chart></c:chartSpace>"#
    );
    chart_items(&crate::xml::parse(x.as_bytes()).unwrap(), &THEME_COLORS, 400.0, 300.0)
}

fn bars(dir: &str, cat_ax_extra: &str) -> Vec<GraphicItem> {
    let plot = format!(
        r#"<c:barChart><c:barDir val="{dir}"/><c:grouping val="clustered"/><c:varyColors val="0"/>{}<c:axId val="1"/><c:axId val="2"/></c:barChart>"#,
        ser(0, "Sales", MULTI, 4)
    );
    draw(&plot, cat_ax_extra, "")
}

/// Centres (x, y) of every text item reading `text`, in drawing order.
fn centres(items: &[GraphicItem], text: &str) -> Vec<(f32, f32)> {
    items
        .iter()
        .filter_map(|it| match it {
            GraphicItem::Text { text: t, rect, .. } if t == text => Some((rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0)),
            _ => None,
        })
        .collect()
}

fn texts(items: &[GraphicItem]) -> Vec<String> {
    items
        .iter()
        .filter_map(|it| match it {
            GraphicItem::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn outer_level_labels_are_centred_under_their_groups() {
    let items = bars("col", "");
    let mut q1 = centres(&items, "Q1");
    let mut q2 = centres(&items, "Q2");
    assert_eq!((q1.len(), q2.len()), (2, 2), "{:?}", texts(&items));
    q1.sort_by(|a, b| a.0.total_cmp(&b.0));
    q2.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (year, k) in [("2025", 0), ("2026", 1)] {
        let c = centres(&items, year);
        assert_eq!(c.len(), 1, "{year}: {:?}", texts(&items));
        let mid = (q1[k].0 + q2[k].0) / 2.0;
        assert!((c[0].0 - mid).abs() <= 3.0, "{year} at x {} not centred on {mid}", c[0].0);
        assert!(c[0].1 > q1[k].1 && c[0].1 > q2[k].1, "{year} must be below its quarters");
    }
}

#[test]
fn no_multi_level_labels_draws_only_the_inner_level() {
    let items = bars("col", r#"<c:noMultiLvlLbl val="1"/>"#);
    assert_eq!((centres(&items, "Q1").len(), centres(&items, "Q2").len()), (2, 2), "{:?}", texts(&items));
    assert!(centres(&items, "2025").is_empty() && centres(&items, "2026").is_empty(), "{:?}", texts(&items));
}

#[test]
fn bar_charts_put_the_outer_level_left_of_the_inner_one() {
    let items = bars("bar", "");
    let mut q = centres(&items, "Q1");
    q.extend(centres(&items, "Q2"));
    assert_eq!(q.len(), 4, "{:?}", texts(&items));
    let inner_left = q.iter().map(|c| c.0).fold(f32::MAX, f32::min);
    for year in ["2025", "2026"] {
        let c = centres(&items, year);
        assert_eq!(c.len(), 1, "{year}: {:?}", texts(&items));
        assert!(c[0].0 < inner_left, "{year} at x {} must be left of the quarters ({inner_left})", c[0].0);
    }
    // Each year sits level with the middle of its two quarters.
    let (y25, y26) = (centres(&items, "2025")[0].1, centres(&items, "2026")[0].1);
    let mut ys: Vec<f32> = q.iter().map(|c| c.1).collect();
    ys.sort_by(f32::total_cmp);
    let groups = [(ys[0] + ys[1]) / 2.0, (ys[2] + ys[3]) / 2.0];
    let mut years = [y25, y26];
    years.sort_by(f32::total_cmp);
    assert!((years[0] - groups[0]).abs() <= 3.0 && (years[1] - groups[1]).abs() <= 3.0, "{years:?} vs {groups:?}");
}

const SIMPLE_CATS: &str = r#"<c:cat><c:strRef><c:strCache><c:ptCount val="3"/><c:pt idx="0"><c:v>Q1</c:v></c:pt><c:pt idx="1"><c:v>Q2</c:v></c:pt><c:pt idx="2"><c:v>Q3</c:v></c:pt></c:strCache></c:strRef></c:cat>"#;

fn three_series(legend: &str) -> Vec<GraphicItem> {
    let sers: String = ["Alpha", "Beta", "Gamma"].iter().enumerate().map(|(i, n)| ser(i, n, SIMPLE_CATS, 3)).collect();
    let plot = format!(
        r#"<c:barChart><c:barDir val="col"/><c:grouping val="clustered"/><c:varyColors val="0"/>{sers}<c:axId val="1"/><c:axId val="2"/></c:barChart>"#
    );
    draw(&plot, "", legend)
}

fn entry(idx: usize) -> String {
    format!(r#"<c:legendEntry><c:idx val="{idx}"/><c:delete val="1"/></c:legendEntry>"#)
}

#[test]
fn a_deleted_series_entry_leaves_the_legend() {
    let items = three_series(&format!(r#"<c:legend><c:legendPos val="r"/>{}<c:overlay val="0"/></c:legend>"#, entry(1)));
    assert_eq!(centres(&items, "Alpha").len(), 1, "{:?}", texts(&items));
    assert_eq!(centres(&items, "Gamma").len(), 1, "{:?}", texts(&items));
    assert!(centres(&items, "Beta").is_empty(), "{:?}", texts(&items));
}

#[test]
fn deleting_every_entry_leaves_no_legend_text() {
    let all: String = (0..3).map(entry).collect();
    let items = three_series(&format!(r#"<c:legend><c:legendPos val="r"/>{all}<c:overlay val="0"/></c:legend>"#));
    for n in ["Alpha", "Beta", "Gamma"] {
        assert!(centres(&items, n).is_empty(), "{n}: {:?}", texts(&items));
    }
}

#[test]
fn a_deleted_pie_entry_drops_that_category_from_the_legend() {
    let plot = format!(r#"<c:pieChart><c:varyColors val="1"/>{}<c:firstSliceAng val="0"/></c:pieChart>"#, ser(0, "Share", SIMPLE_CATS, 3));
    let x = format!(
        r#"<c:chartSpace {NS}><c:chart><c:autoTitleDeleted val="1"/><c:plotArea>{plot}</c:plotArea><c:legend><c:legendPos val="r"/>{}<c:overlay val="0"/></c:legend></c:chart></c:chartSpace>"#,
        entry(0)
    );
    let items = chart_items(&crate::xml::parse(x.as_bytes()).unwrap(), &THEME_COLORS, 400.0, 300.0);
    assert!(centres(&items, "Q1").is_empty(), "{:?}", texts(&items));
    assert_eq!((centres(&items, "Q2").len(), centres(&items, "Q3").len()), (1, 1), "{:?}", texts(&items));
}
