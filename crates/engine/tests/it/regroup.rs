//! Layout › Arrange › Group › Regroup: with one object that an Ungroup took out of a group
//! selected, Regroup groups that group's members again (Microsoft support, "Group or ungroup
//! shapes, pictures, or other objects": select any one of the objects that were previously in a
//! group, then Group › Regroup).

use serde_json::{Value, json};
use wordcraft_doc::StoryRef;
use wordcraft_engine::{Selection, Session};

/// The selection pane's entries, front-most first.
fn pane(s: &mut Session) -> Vec<Value> {
    s.run("arrange.selectionPane", &json!({})).unwrap().as_array().unwrap().clone()
}

/// The pane index of the object named `name`.
fn index_of(s: &mut Session, name: &str) -> u64 {
    pane(s).iter().find(|e| e["name"] == name).unwrap_or_else(|| panic!("no {name}")).get("index").and_then(Value::as_u64).unwrap()
}

/// Select only the object named `name` (a plain click on it).
fn select_only(s: &mut Session, name: &str) {
    s.sel = Selection::caret(s.doc.start_of(StoryRef::Body));
    let i = index_of(s, name);
    s.run("arrange.selectObject", &json!({"index": i})).unwrap();
}

/// A document with floating rectangles named A, B, C… at distinct places.
fn shapes(names: &[&str]) -> Session {
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.run("document.setText", &json!({"text": "one\ntwo\nthree\nfour"})).unwrap();
    s.sel = Selection::caret(s.doc.start_of(StoryRef::Body));
    for (k, name) in names.iter().enumerate() {
        s.run("insert.shape", &json!({"kind": "rectangle", "width": 60, "height": 40})).unwrap();
        s.run("arrange.bounds", &json!({"page": 0, "x": 100 + 90 * k, "y": 150 + 30 * k})).unwrap();
        // The new shape is the front-most one.
        s.run("arrange.rename", &json!({"index": 0, "name": name})).unwrap();
        s.run("select.collapse", &json!({"end": true})).unwrap();
    }
    assert_eq!(pane(&mut s).len(), names.len());
    s
}

/// Select the named objects (a click, then Shift+clicks) and group them.
fn group(s: &mut Session, names: &[&str]) {
    select_only(s, names[0]);
    for n in &names[1..] {
        let i = index_of(s, n);
        let pos = pane(s)[i as usize]["pos"].clone();
        s.run("select.addObject", &json!({"pos": pos})).unwrap();
    }
    s.run("arrange.group", &json!({})).unwrap();
}

fn groups(s: &mut Session) -> usize {
    pane(s).iter().filter(|e| e["kind"] == "group").count()
}

#[test]
fn regroup_puts_back_the_group_from_any_one_member() {
    for pick in ["A", "B"] {
        let mut s = shapes(&["A", "B"]);
        select_only(&mut s, "A");
        assert!(s.run("arrange.regroup", &json!({})).is_err(), "nothing was ungrouped yet");
        group(&mut s, &["A", "B"]);
        assert_eq!((pane(&mut s).len(), groups(&mut s)), (1, 1));
        s.run("arrange.ungroup", &json!({})).unwrap();
        assert_eq!((pane(&mut s).len(), groups(&mut s)), (2, 0));
        // Typing elsewhere doesn't make Regroup forget.
        s.sel = Selection::caret(s.doc.start_of(StoryRef::Body));
        s.run("text.insert", &json!({"text": "more "})).unwrap();
        select_only(&mut s, pick);
        s.run("arrange.regroup", &json!({})).unwrap();
        assert_eq!((pane(&mut s).len(), groups(&mut s)), (1, 1), "regrouped from {pick}");
        // One undo step.
        s.run("edit.undo", &json!({})).unwrap();
        assert_eq!((pane(&mut s).len(), groups(&mut s)), (2, 0));
    }
}

#[test]
fn regroup_is_off_for_an_object_that_was_not_in_the_group() {
    let mut s = shapes(&["A", "B", "C"]);
    group(&mut s, &["A", "B"]);
    s.run("arrange.ungroup", &json!({})).unwrap();
    select_only(&mut s, "C");
    assert!(s.run("arrange.regroup", &json!({})).is_err());
    assert_eq!((pane(&mut s).len(), groups(&mut s)), (3, 0), "nothing changed");
}

#[test]
fn regroup_takes_the_members_that_are_left() {
    let mut s = shapes(&["A", "B", "C"]);
    group(&mut s, &["A", "B", "C"]);
    s.run("arrange.ungroup", &json!({})).unwrap();
    select_only(&mut s, "C");
    s.run("text.delete", &json!({})).unwrap();
    assert_eq!(pane(&mut s).len(), 2, "C deleted");
    select_only(&mut s, "A");
    s.run("arrange.regroup", &json!({})).unwrap();
    assert_eq!((pane(&mut s).len(), groups(&mut s)), (1, 1));

    // With only one member left there is nothing to regroup.
    let mut s = shapes(&["A", "B"]);
    group(&mut s, &["A", "B"]);
    s.run("arrange.ungroup", &json!({})).unwrap();
    select_only(&mut s, "B");
    s.run("text.delete", &json!({})).unwrap();
    select_only(&mut s, "A");
    assert!(s.run("arrange.regroup", &json!({})).is_err());
}
