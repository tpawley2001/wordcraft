//! Table Styles › Set as Default (this document only): `table.setDefaultStyle` stores the style id
//! in the document settings (`w:defaultTableStyle`, ECMA-376 Part 1 §17.15.1.24) and Insert Table
//! gives new tables that style; without one, Table Grid, as in Word.

use serde_json::{Value, json};
use wordcraft_doc::{Block, Document};

use crate::Session;

/// The style of the last table in the body.
fn last_table_style(s: &Session) -> Option<String> {
    s.doc.body.iter().rev().find_map(|b| if let Block::Table(t) = &**b { Some(t.props.style.clone()) } else { None }).flatten()
}

/// The stored default, read through the settings' serialized form (camelCase field).
fn stored(s: &Session) -> Value {
    serde_json::to_value(&s.doc.settings).unwrap().get("defaultTableStyle").cloned().unwrap_or(Value::Null)
}

fn with_custom_style() -> (Session, String) {
    let mut s = Session::new(Document::new());
    s.run("table.newStyle", &json!({"name": "My Style"})).unwrap();
    let id = s.doc.styles.find("My Style").map(|st| st.id.clone()).unwrap();
    (s, id)
}

#[test]
fn without_a_default_new_tables_get_table_grid() {
    let mut s = Session::new(Document::new());
    assert_eq!(stored(&s), Value::Null);
    s.run("insert.table", &json!({"rows": 2, "cols": 2})).unwrap();
    assert_eq!(last_table_style(&s).as_deref(), Some("TableGrid"));
}

#[test]
fn set_as_default_gives_new_tables_that_style() {
    let (mut s, id) = with_custom_style();
    s.run("table.setDefaultStyle", &json!({"style": "My Style"})).unwrap();
    assert_eq!(stored(&s), json!(id));
    assert_eq!(s.run("table.defaultStyle", &json!({})).unwrap(), json!({"style": id}));
    s.run("insert.table", &json!({"rows": 2, "cols": 3})).unwrap();
    assert_eq!(last_table_style(&s), Some(id.clone()));
    // The style id works too.
    s.run("table.setDefaultStyle", &json!({"style": "TableGrid"})).unwrap();
    assert_eq!(stored(&s), json!("TableGrid"));
}

#[test]
fn an_explicit_style_still_wins() {
    let (mut s, _) = with_custom_style();
    s.run("table.setDefaultStyle", &json!({"style": "My Style"})).unwrap();
    s.run("insert.table", &json!({"rows": 1, "cols": 1, "style": "TableGrid"})).unwrap();
    assert_eq!(last_table_style(&s).as_deref(), Some("TableGrid"));
}

#[test]
fn only_table_styles_can_be_the_default() {
    let mut s = Session::new(Document::new());
    assert!(s.run("table.setDefaultStyle", &json!({"style": "Normal"})).is_err());
    assert!(s.run("table.setDefaultStyle", &json!({"style": "No Such Style"})).is_err());
    assert_eq!(stored(&s), Value::Null);
}

#[test]
fn clearing_the_default_goes_back_to_table_grid() {
    let (mut s, _) = with_custom_style();
    s.run("table.setDefaultStyle", &json!({"style": "My Style"})).unwrap();
    s.run("table.setDefaultStyle", &json!({"style": null})).unwrap();
    assert_eq!(stored(&s), Value::Null);
    s.run("insert.table", &json!({"rows": 1, "cols": 1})).unwrap();
    assert_eq!(last_table_style(&s).as_deref(), Some("TableGrid"));
}

#[test]
fn setting_the_default_is_one_undo_step() {
    let (mut s, _) = with_custom_style();
    s.run("table.setDefaultStyle", &json!({"style": "My Style"})).unwrap();
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(stored(&s), Value::Null);
}

#[test]
fn deleting_the_default_style_clears_it() {
    let (mut s, _) = with_custom_style();
    s.run("table.setDefaultStyle", &json!({"style": "My Style"})).unwrap();
    s.run("table.deleteStyle", &json!({"style": "My Style"})).unwrap();
    assert_eq!(stored(&s), Value::Null);
    s.run("insert.table", &json!({"rows": 1, "cols": 1})).unwrap();
    assert_eq!(last_table_style(&s).as_deref(), Some("TableGrid"));
}
