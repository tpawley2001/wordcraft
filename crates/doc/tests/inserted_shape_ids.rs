//! Inserting a fragment (a building block / AutoText entry, or a paste) gives its shapes drawing
//! ids no other shape in the document uses, and the inserted connectors stay glued to the
//! inserted shapes (#8168).

use std::collections::HashMap;
use wordcraft_doc::connector::{ConnEnd, ShapeExtra};
use wordcraft_doc::edit::Fragment;
use wordcraft_doc::para::ShapeKind;
use wordcraft_doc::{Block, CharProps, Document, InlineObject, Paragraph, Path, Pos, StoryRef};

fn shape(id: u32, start: Option<u32>) -> InlineObject {
    let extra = ShapeExtra { id, start: start.map(|id| ConnEnd { id, site: 0 }), ..Default::default() };
    InlineObject::Shape {
        kind: ShapeKind::Rectangle,
        w: 72.0,
        h: 36.0,
        fill: None,
        stroke: None,
        stroke_width: 0.75,
        float: Default::default(),
        story: None,
        freeform: None,
        effects: Default::default(),
        extra,
    }
}

/// A paragraph holding a rectangle with drawing id `rect` and a connector glued to it with id `conn`.
fn fragment(rect: u32, conn: u32) -> Fragment {
    let mut p = Paragraph::with_text("ab", CharProps::default());
    p.insert_object(1, shape(conn, Some(rect)), &CharProps::default()).unwrap();
    p.insert_object(1, shape(rect, None), &CharProps::default()).unwrap();
    Fragment { blocks: vec![Block::Para(p)], ..Default::default() }
}

/// Every body shape's (id, glued-to id), in document order.
fn shapes(d: &Document) -> Vec<(u32, Option<u32>)> {
    let p = d.para(StoryRef::Body, &Path::top(0)).unwrap();
    p.objects
        .iter()
        .filter_map(|o| match o {
            InlineObject::Shape { extra, .. } => Some((extra.id, extra.start.map(|e| e.id))),
            _ => None,
        })
        .collect()
}

fn doc_with_shape(id: u32) -> Document {
    let mut d = Document::from_text("Body");
    let p = d.para_mut(StoryRef::Body, &Path::top(0)).unwrap();
    p.insert_object(0, shape(id, None), &CharProps::default()).unwrap();
    d
}

fn end(d: &Document) -> Pos {
    let len = d.para(StoryRef::Body, &Path::top(0)).unwrap().len();
    Pos { story: StoryRef::Body, path: Path::top(0), off: len }
}

fn assert_unique_and_glued(found: &[(u32, Option<u32>)]) {
    let mut seen = HashMap::new();
    for (i, (id, _)) in found.iter().enumerate() {
        assert_ne!(*id, 0, "shape {i} lost its drawing id: {found:?}");
        assert!(seen.insert(*id, i).is_none(), "drawing id {id} is used twice: {found:?}");
    }
}

#[test]
fn an_inserted_shape_whose_id_is_taken_gets_a_fresh_one_and_its_connector_follows() {
    let mut d = doc_with_shape(1);
    let at = end(&d);
    d.insert_fragment(&at, &fragment(1, 2)).unwrap();
    let found = shapes(&d);
    assert_eq!(found.len(), 3, "{found:?}");
    assert_unique_and_glued(&found);
    assert_eq!(found[0], (1, None), "the document's own shape keeps its id");
    let (rect, _) = found[1];
    assert_ne!(rect, 1);
    assert_eq!(found[2].1, Some(rect), "the inserted connector is glued to the inserted rectangle: {found:?}");
}

#[test]
fn inserting_the_same_entry_twice_keeps_every_id_unique() {
    let mut d = doc_with_shape(1);
    let frag = fragment(1, 2);
    let at = end(&d);
    d.insert_fragment(&at, &frag).unwrap();
    let at = end(&d);
    d.insert_fragment(&at, &frag).unwrap();
    let found = shapes(&d);
    assert_eq!(found.len(), 5, "{found:?}");
    assert_unique_and_glued(&found);
    assert_eq!(found[2].1, Some(found[1].0), "first copy's connector: {found:?}");
    assert_eq!(found[4].1, Some(found[3].0), "second copy's connector: {found:?}");
}

#[test]
fn ids_nobody_uses_yet_are_kept() {
    let mut d = doc_with_shape(1);
    let at = end(&d);
    d.insert_fragment(&at, &fragment(5, 6)).unwrap();
    assert_eq!(shapes(&d), vec![(1, None), (5, None), (6, Some(5))]);
}

#[test]
fn shapes_without_an_id_stay_without_one() {
    let mut d = doc_with_shape(0);
    let at = end(&d);
    d.insert_fragment(&at, &fragment(0, 0)).unwrap();
    assert!(shapes(&d).iter().all(|(id, _)| *id == 0), "{:?}", shapes(&d));
}
