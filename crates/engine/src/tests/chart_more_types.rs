//! Insert › Chart and Chart Design › Change Chart Type: the 100% stacked column and bar, stacked and
//! 100% stacked line and area, and radar chart types of Word's Insert Chart dialog. Each saves as the
//! chart markup Word writes (ECMA-376 Part 1 §21.2.2: `c:grouping`, `c:overlap`, `c:radarChart`,
//! `c:radarStyle`) and reopens as the same editable chart. Types are named by their command ids so
//! the tests compile against any shape of the enum.

use super::*;
use wordcraft_doc::chart::{ChartSpec, ChartType};
use wordcraft_doc::para::InlineObject;

/// (id, label, snippets the chart part must contain, snippets it must not contain)
const TYPES: [(&str, &str, &[&str], &[&str]); 9] = [
    ("columnPercent", "100% Stacked Column", &[r#"<c:barDir val="col"/>"#, r#"<c:grouping val="percentStacked"/>"#, r#"<c:overlap val="100"/>"#], &[]),
    ("barPercent", "100% Stacked Bar", &[r#"<c:barDir val="bar"/>"#, r#"<c:grouping val="percentStacked"/>"#, r#"<c:overlap val="100"/>"#], &[]),
    ("lineStacked", "Stacked Line", &["<c:lineChart>", r#"<c:grouping val="stacked"/>"#], &[]),
    ("linePercent", "100% Stacked Line", &["<c:lineChart>", r#"<c:grouping val="percentStacked"/>"#], &[]),
    ("areaStacked", "Stacked Area", &["<c:areaChart>", r#"<c:grouping val="stacked"/>"#], &[]),
    ("areaPercent", "100% Stacked Area", &["<c:areaChart>", r#"<c:grouping val="percentStacked"/>"#], &[]),
    ("radar", "Radar", &["<c:radarChart>", r#"<c:radarStyle val="marker"/>"#, r#"<c:symbol val="none"/>"#], &[]),
    ("radarMarkers", "Radar with Markers", &["<c:radarChart>", r#"<c:radarStyle val="marker"/>"#], &[r#"<c:symbol val="none"/>"#]),
    ("radarFilled", "Filled Radar", &["<c:radarChart>", r#"<c:radarStyle val="filled"/>"#], &[]),
];

fn first_chart(doc: &wordcraft_doc::Document) -> Option<ChartSpec> {
    let p = doc.para_at(&Pos::body(0, 0))?;
    p.object_offsets().into_iter().find_map(|off| match p.object_at(off) {
        Some(InlineObject::Graphic { graphic, .. }) => graphic.chart.as_deref().cloned(),
        _ => None,
    })
}

fn chart(kind: &str) -> Session {
    let mut s = s();
    let data = json!({"categories": ["Speed", "Range", "Cost"], "series": [
        {"name": "Model A", "values": [4, 3, 5]},
        {"name": "Model B", "values": [2, 5, 3]},
    ]});
    run(&mut s, "insert.chart", json!({"type": kind, "data": data, "title": "Compare", "legend": "right"}));
    s
}

#[test]
fn every_new_type_has_its_id_and_word_label() {
    for (id, label, _, _) in TYPES {
        let t = ChartType::from_id(id).unwrap_or_else(|| panic!("{id} is not a chart type"));
        assert_eq!((t.id(), t.label()), (id, label));
        assert!(ChartType::ALL.contains(&t), "{id} missing from ALL");
        assert_eq!(ChartType::from_id(&id.to_ascii_uppercase()), Some(t));
    }
}

#[test]
fn insert_chart_writes_words_markup_for_each_type() {
    for (id, _, has, lacks) in TYPES {
        let s = chart(id);
        let c = first_chart(&s.doc).unwrap_or_else(|| panic!("{id}: no chart inserted"));
        assert_eq!(c.kind.id(), id);
        let xml = wordcraft_docx::chart_xml(&c);
        for want in has {
            assert!(xml.contains(want), "{id}: no {want} in {xml}");
        }
        for not in lacks {
            assert!(!xml.contains(not), "{id}: unexpected {not} in {xml}");
        }
    }
}

#[test]
fn stacked_columns_and_bars_overlap_fully() {
    for id in ["columnStacked", "barStacked"] {
        let c = first_chart(&chart(id).doc).unwrap();
        let xml = wordcraft_docx::chart_xml(&c);
        assert!(xml.contains(r#"<c:overlap val="100"/>"#), "{id}: {xml}");
    }
}

#[test]
fn hundred_percent_value_axes_are_labelled_in_percent() {
    for id in ["columnPercent", "barPercent", "linePercent", "areaPercent"] {
        let c = first_chart(&chart(id).doc).unwrap();
        let xml = wordcraft_docx::chart_xml(&c);
        let val_ax = &xml[xml.find("<c:valAx>").unwrap_or_else(|| panic!("{id}: no value axis"))..];
        assert!(val_ax.contains(r#"formatCode="0%""#), "{id}: {val_ax}");
    }
}

#[test]
fn each_type_saves_and_reopens_as_the_same_editable_chart() {
    for (id, _, _, _) in TYPES {
        let s = chart(id);
        let spec = first_chart(&s.doc).unwrap();
        let back = wordcraft_docx::read(&wordcraft_docx::write(&s.doc).unwrap()).unwrap();
        assert_eq!(first_chart(&back), Some(spec), "{id} did not reopen editable");
    }
}

#[test]
fn change_chart_type_to_filled_radar_and_back_keeps_the_data() {
    let mut s = chart("column");
    let before = first_chart(&s.doc).unwrap();
    run(&mut s, "chart.type", json!({"type": "radarFilled"}));
    let radar = first_chart(&s.doc).unwrap();
    assert_eq!(radar.kind.id(), "radarFilled");
    assert_eq!((radar.categories.clone(), radar.series.clone()), (before.categories.clone(), before.series.clone()));
    run(&mut s, "chart.type", json!({"type": "column"}));
    let back = first_chart(&s.doc).unwrap();
    assert_eq!((back.kind, back.categories, back.series), (before.kind, before.categories, before.series));
}

#[test]
fn radar_charts_take_no_trendlines_error_bars_or_data_table() {
    for id in ["radar", "radarMarkers", "radarFilled"] {
        let t = ChartType::from_id(id).unwrap();
        assert!(!t.takes_trendline() && !t.takes_error_bars() && !t.takes_data_table(), "{id}");
    }
    for id in ["columnPercent", "barPercent", "lineStacked", "linePercent", "areaStacked", "areaPercent"] {
        let t = ChartType::from_id(id).unwrap();
        assert!(t.takes_data_table() && t.takes_error_bars() && !t.takes_trendline(), "{id}");
    }
    assert!(ChartType::from_id("barPercent").unwrap().is_across());
}

#[test]
fn each_type_draws() {
    let theme = [wordcraft_doc::props::Rgb(0x44, 0x72, 0xC4), wordcraft_doc::props::Rgb(0xED, 0x7D, 0x31)];
    for (id, _, _, _) in TYPES {
        let c = first_chart(&chart(id).doc).unwrap();
        assert!(!wordcraft_docx::chart_items(&c, &theme, 360.0, 216.0).is_empty(), "{id} draws nothing");
    }
}
