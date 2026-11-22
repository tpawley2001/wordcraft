//! Layout › Arrange › Bring Forward / Send Backward and their menus: they change the stacking
//! order of floating objects (`Float::z`, `wp:anchor/@relativeHeight`) and leave wrapping alone;
//! Bring in Front of Text / Send Behind Text change only the wrapping, as in Word (#3775).
use super::*;

/// Three overlapping floating rectangles 10, 20 and 30 pt wide, inserted in that order, so the
/// 30 pt one is in front. Nothing is selected at the end.
fn three() -> Session {
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.run("document.setText", &json!({"text": "one\ntwo\nthree"})).unwrap();
    s.sel = Selection::caret(s.doc.start_of(StoryRef::Body));
    for (i, w) in [10, 20, 30].into_iter().enumerate() {
        s.run("insert.shape", &json!({"kind": "rectangle", "width": w, "height": 40})).unwrap();
        s.run("arrange.wrap", &json!({"wrap": "square"})).unwrap();
        s.run("arrange.bounds", &json!({"page": 0, "x": 100 + 5 * i, "y": 150})).unwrap();
        s.run("select.collapse", &json!({"end": true})).unwrap();
    }
    s
}

/// The widths of the floating objects, front-most first (the Selection Pane's order).
fn order(s: &mut Session) -> Vec<i64> {
    let list = s.run("arrange.selectionPane", &json!({})).unwrap();
    list.as_array().unwrap().iter().map(|o| o["size"][0].as_f64().unwrap().round() as i64).collect()
}

/// Select the object `w` points wide.
fn pick(s: &mut Session, w: i64) {
    let i = order(s).iter().position(|x| *x == w).unwrap();
    s.run("arrange.selectObject", &json!({"index": i})).unwrap();
}

fn floats(s: &Session) -> Vec<Float> {
    all_objects(s).into_iter().filter_map(|(_, o)| o.frame().map(|(_, _, f)| f.clone())).collect()
}

#[test]
fn later_objects_start_in_front() {
    let mut s = three();
    assert_eq!(order(&mut s), [30, 20, 10]);
}

#[test]
fn bring_forward_moves_one_level_and_stops_at_the_top() {
    let mut s = three();
    pick(&mut s, 10);
    s.run("arrange.bringForward", &json!({})).unwrap();
    assert_eq!(order(&mut s), [30, 10, 20]);
    s.run("arrange.bringForward", &json!({})).unwrap();
    assert_eq!(order(&mut s), [10, 30, 20]);
    // Already in front: no change, and not an error.
    s.run("arrange.bringForward", &json!({})).unwrap();
    assert_eq!(order(&mut s), [10, 30, 20]);
}

#[test]
fn send_backward_moves_one_level_and_stops_at_the_bottom() {
    let mut s = three();
    pick(&mut s, 30);
    s.run("arrange.sendBackward", &json!({})).unwrap();
    assert_eq!(order(&mut s), [20, 30, 10]);
    s.run("arrange.sendBackward", &json!({})).unwrap();
    assert_eq!(order(&mut s), [20, 10, 30]);
    s.run("arrange.sendBackward", &json!({})).unwrap();
    assert_eq!(order(&mut s), [20, 10, 30]);
}

#[test]
fn bring_to_front_and_send_to_back() {
    let mut s = three();
    pick(&mut s, 10);
    s.run("arrange.bringToFront", &json!({})).unwrap();
    assert_eq!(order(&mut s), [10, 30, 20]);
    pick(&mut s, 30);
    s.run("arrange.sendToBack", &json!({})).unwrap();
    assert_eq!(order(&mut s), [10, 20, 30]);
}

/// The order commands leave every object's wrapping, position and size alone, and give the
/// floating objects distinct non-zero orders, so the saved `relativeHeight`s keep the stack.
#[test]
fn order_commands_keep_wrapping_and_number_the_stack() {
    let mut s = three();
    let before = floats(&s);
    pick(&mut s, 20);
    s.run("arrange.bringToFront", &json!({})).unwrap();
    let after = floats(&s);
    assert_eq!(after.len(), 3);
    for (a, b) in before.iter().zip(&after) {
        assert_eq!(b.wrap, Wrap::Square);
        assert_eq!((a.x, a.y, a.wrap, a.wrap_text), (b.x, b.y, b.wrap, b.wrap_text));
    }
    let mut z: Vec<u32> = after.iter().map(|f| f.z).collect();
    assert!(z.iter().all(|z| *z > 0), "{z:?}");
    z.sort_unstable();
    z.dedup();
    assert_eq!(z.len(), 3, "distinct orders: {:?}", after.iter().map(|f| f.z).collect::<Vec<_>>());
}

/// In Front of Text / Behind Text change the wrapping only; the order stays.
#[test]
fn text_items_change_only_the_wrapping() {
    let mut s = three();
    pick(&mut s, 10);
    s.run("arrange.bringInFrontOfText", &json!({})).unwrap();
    let (_, o) = selected(&s).unwrap();
    assert_eq!(o.frame().unwrap().2.wrap, Wrap::InFrontOfText);
    pick(&mut s, 30);
    s.run("arrange.sendBehindText", &json!({})).unwrap();
    let (_, o) = selected(&s).unwrap();
    assert_eq!(o.frame().unwrap().2.wrap, Wrap::BehindText);
    // Neither changed the stacking order: 30 is still in front, 10 at the back.
    assert_eq!(order(&mut s), [30, 20, 10]);
}

#[test]
fn each_order_command_is_one_undo_step() {
    for id in ["arrange.bringForward", "arrange.bringToFront", "arrange.sendBackward", "arrange.sendToBack"] {
        let mut s = three();
        pick(&mut s, 20);
        let before = order(&mut s);
        s.run(id, &json!({})).unwrap();
        assert_ne!(order(&mut s), before, "{id}");
        s.run("edit.undo", &json!({})).unwrap();
        assert_eq!(order(&mut s), before, "{id}");
    }
}

#[test]
fn inline_objects_have_no_order_items() {
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.run("document.setText", &json!({"text": "one"})).unwrap();
    s.sel = Selection::caret(s.doc.start_of(StoryRef::Body));
    s.run("insert.shape", &json!({"kind": "rectangle", "width": 10, "height": 10})).unwrap();
    s.run("arrange.wrap", &json!({"wrap": "inline"})).unwrap();
    for id in ["arrange.bringForward", "arrange.bringToFront", "arrange.sendBackward", "arrange.sendToBack"] {
        assert!(s.why_disabled(id).is_some(), "{id}");
    }
}

/// The catalog lists the six items under Layout › Arrange.
#[test]
fn catalog_lists_the_six_items() {
    for (id, label) in [
        ("arrange.bringForward", "Bring Forward"),
        ("arrange.bringToFront", "Bring to Front"),
        ("arrange.bringInFrontOfText", "Bring in Front of Text"),
        ("arrange.sendBackward", "Send Backward"),
        ("arrange.sendToBack", "Send to Back"),
        ("arrange.sendBehindText", "Send Behind Text"),
    ] {
        assert!(crate::catalog::CATALOG.contains(&format!("Layout|Arrange|{label}|{id}")), "{id}");
    }
}
