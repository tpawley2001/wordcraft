//! Insert › Table › Quick Tables (`table.quick {"kind"}`): Word's nine built-in tables. Each insert
//! is one undo step, the nine differ, `calendar` is Calendar 1, and an unknown kind is refused.

use serde_json::json;
use wordcraft_doc::table::Table;
use wordcraft_doc::{Block, Document, Path, Pos, StoryRef};
use wordcraft_engine::{Selection, Session};

const KINDS: [&str; 9] = ["calendar1", "calendar2", "calendar3", "calendar4", "doubleTable", "matrix", "tabular", "withSubheads1", "withSubheads2"];

fn session() -> Session {
    let mut s = Session::new(Document::from_text("before"));
    s.view.proofing = false;
    s.sel = Selection::caret(Pos { story: StoryRef::Body, path: Path::top(0), off: 6 });
    s
}

fn tables(s: &Session) -> Vec<Table> {
    s.doc
        .body
        .iter()
        .filter_map(|b| match &**b {
            Block::Table(t) => Some(t.clone()),
            _ => None,
        })
        .collect()
}

/// The table's text, row by row and cell by cell, with each cell's span.
fn shape(t: &Table) -> Vec<Vec<(String, usize)>> {
    t.rows
        .iter()
        .map(|r| {
            r.cells
                .iter()
                .map(|c| {
                    let text = c.blocks.iter().filter_map(|b| b.as_para().map(|p| p.plain_text())).collect::<Vec<_>>().join("\n");
                    (text, c.span())
                })
                .collect()
        })
        .collect()
}

fn insert(kind: &str) -> (Session, Table) {
    let mut s = session();
    s.run("table.quick", &json!({ "kind": kind })).unwrap_or_else(|e| panic!("{kind}: {e}"));
    let ts = tables(&s);
    assert_eq!(ts.len(), 1, "{kind} inserts one table");
    let t = ts.into_iter().next().unwrap();
    (s, t)
}

#[test]
fn every_built_in_inserts_one_table_in_one_undo_step() {
    for kind in KINDS {
        let (mut s, _) = insert(kind);
        s.run("edit.undo", &json!({})).unwrap();
        assert!(tables(&s).is_empty(), "one undo removes the whole {kind} table");
    }
}

#[test]
fn the_nine_built_ins_differ() {
    let shapes: Vec<_> = KINDS.iter().map(|k| shape(&insert(k).1)).collect();
    for (i, a) in shapes.iter().enumerate() {
        for (j, b) in shapes.iter().enumerate().skip(i + 1) {
            assert_ne!(a, b, "{} and {} are different tables", KINDS[i], KINDS[j]);
        }
    }
}

#[test]
fn calendar_is_calendar_1() {
    assert_eq!(shape(&insert("calendar").1), shape(&insert("calendar1").1));
}

#[test]
fn calendars_have_a_seven_day_week() {
    for kind in ["calendar1", "calendar2", "calendar3", "calendar4"] {
        let t = insert(kind).1;
        let widest = t.rows.iter().map(|r| r.cells.iter().map(|c| c.span()).sum::<usize>()).max().unwrap_or(0);
        assert_eq!(widest, 7, "{kind} has seven day columns");
        let days: Vec<String> = shape(&t).into_iter().flatten().map(|(x, _)| x).collect();
        assert!(days.iter().any(|d| d == "28"), "{kind} numbers its days");
    }
}

#[test]
fn subhead_tables_have_a_full_width_subhead_row() {
    for kind in ["withSubheads1", "withSubheads2"] {
        let t = insert(kind).1;
        let cols = t.rows.iter().map(|r| r.cells.iter().map(|c| c.span()).sum::<usize>()).max().unwrap_or(0);
        assert!(cols > 1, "{kind} has columns");
        let subheads = t.rows.iter().filter(|r| r.cells.len() == 1 && r.cells[0].span() == cols).count();
        assert!(subheads >= 2, "{kind} has at least two subhead rows spanning every column");
    }
}

#[test]
fn an_unknown_kind_is_refused_and_changes_nothing() {
    let mut s = session();
    let before = format!("{:?}", s.doc.body);
    assert!(s.run("table.quick", &json!({"kind": "noSuchTable"})).is_err());
    assert_eq!(format!("{:?}", s.doc.body), before);
}
