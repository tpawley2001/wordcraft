//! Word gives a table nothing from Normal Table, whatever the file says, and goes by the style's
//! name; Table Grid is based on Normal Table (from storytold/wordcraft#6030, measured in Word for
//! Windows).

use wordcraft_doc::props::{Align, Border, Borders, CharProps, ParaProps, Rgb};
use wordcraft_doc::styles::{Style, StyleKind, StyleSheet, TableStyleParts, TableStyleProps};

#[test]
fn normal_table_gives_a_table_nothing() {
    let mut s = StyleSheet::builtin();
    let parts = || TableStyleParts {
        borders: Some(Borders::all(Border::single(2.0))),
        fill: Some(Rgb(0xFF, 0, 0)),
        cell_margins: Some([0.0, 10.0, 0.0, 10.0]),
        header_fill: Some(Rgb(0xFF, 0, 0)),
        ..Default::default()
    };
    let table = |id: &str, name: &str, based_on: Option<&str>, table: Option<TableStyleParts>| Style {
        id: id.into(),
        name: name.into(),
        kind: StyleKind::Table,
        based_on: based_on.map(Into::into),
        para: ParaProps { align: table.as_ref().map(|_| Align::Center), ..Default::default() },
        chr: CharProps { size: table.as_ref().map(|_| 24.0), ..Default::default() },
        table,
        ..Default::default()
    };
    // Nor from Normal Table's own base: measured with Normal Table based on a style that sets a
    // centred paragraph, larger text and cell margins, which a table naming that style gets.
    s.upsert(Style {
        id: "Base".into(),
        name: "Base".into(),
        kind: StyleKind::Table,
        para: ParaProps { space_after: Some(7.0), ..Default::default() },
        chr: CharProps { bold: Some(true), ..Default::default() },
        table: Some(TableStyleParts { band_fill: Some(Rgb(0, 0, 0xFF)), first_col_fill: Some(Rgb(0, 0xFF, 0)), ..Default::default() }),
        ..Default::default()
    });
    let base = s.table_style("Base").unwrap();
    assert_eq!((base.para.space_after, base.chr.bold, base.parts.band_fill), (Some(7.0), Some(true), Some(Rgb(0, 0, 0xFF))));
    s.upsert(table("TableNormal", "Normal Table", Some("Base"), Some(parts())));
    s.upsert(table("Child", "Child", Some("TableNormal"), None));
    s.upsert(table("Own", "Own", Some("TableNormal"), Some(parts())));
    s.upsert(table("Grandchild", "Grandchild", Some("Own"), None));
    s.upsert(table("Alone", "Alone", None, None));
    for id in ["TableNormal", "Child"] {
        assert_eq!(s.table_style(id).unwrap(), TableStyleProps::default(), "{id}");
        assert!(s.table_style_has_normal_table(id), "{id}");
    }
    for id in ["Own", "Grandchild"] {
        let st = s.table_style(id).unwrap();
        assert_eq!((st.parts, st.para.align, st.chr.size), (parts(), Some(Align::Center), Some(24.0)), "{id}");
        assert_eq!((st.para.space_after, st.chr.bold), (None, None), "{id}: nothing from Normal Table's base");
        assert!(s.table_style_has_normal_table(id), "{id}");
    }
    assert!(!s.table_style_has_normal_table("Alone"));
    assert!(!s.table_style_has_normal_table("Gone"));
    let named = |name: &str| table("X", name, None, None).is_normal_table();
    assert!(named("Normal Table") && named("normal table") && named("Table Normal"));
    assert!(!named("TableNormal") && !named("Foo"), "one word, or another name");
    let not_a_table = Style { name: "Normal Table".into(), kind: StyleKind::Paragraph, ..Default::default() };
    assert!(!not_a_table.is_normal_table());
    // Table Grid has Normal Table as its base as in Word's files, or Word gives a saved table
    // no cell margins.
    assert!(StyleSheet::builtin().table_style_has_normal_table("TableGrid"));
}
