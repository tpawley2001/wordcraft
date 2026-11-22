//! Several members of a drawing canvas picked together: Shift/Ctrl+click (`select.member` with
//! `add`), a set (`indices`) or a rectangle (`select.membersInRect`), and the commands that then
//! act on all of them.

use super::*;
use wordcraft_doc::fill::Fill;
use wordcraft_doc::props::Rgb;

/// A canvas holding three 20 × 20 rectangles at (10, 10), (60, 10) and (10, 60), selected.
fn three() -> Session {
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.run("insert.canvas", &json!({"width": 200, "height": 150})).unwrap();
    for _ in 0..3 {
        s.run("insert.shape", &json!({"kind": "rectangle", "width": 20, "height": 20})).unwrap();
    }
    for (i, (x, y)) in [(10, 10), (60, 10), (10, 60)].into_iter().enumerate() {
        s.run("canvas.member", &json!({"index": i, "x": x, "y": y})).unwrap();
    }
    s
}

fn picked(s: &Session) -> Vec<usize> {
    selected_members(s).into_iter().map(|(i, _)| i).collect()
}

fn canvases(s: &Session) -> Vec<InlineObject> {
    s.doc.body.iter().filter_map(|b| b.as_para()).flat_map(|p| p.objects.iter()).filter(|o| o.is_canvas()).cloned().collect()
}

fn offsets(o: &InlineObject) -> Vec<(f32, f32)> {
    let InlineObject::Group { children, .. } = o else { panic!("{o:?}") };
    children.iter().map(|c| (c.x, c.y)).collect()
}

fn fill_of(o: &InlineObject, i: usize) -> Option<Fill> {
    let InlineObject::Group { children, .. } = o else { panic!("{o:?}") };
    match &children[i].obj {
        InlineObject::Shape { fill, .. } => fill.clone(),
        o => panic!("{o:?}"),
    }
}

#[test]
fn add_toggles_members() {
    let mut s = three();
    s.run("select.member", &json!({"index": 0})).unwrap();
    let r = s.run("select.member", &json!({"index": 2, "add": true})).unwrap();
    assert_eq!(r["indices"], json!([0, 2]));
    assert_eq!(picked(&s), [0, 2]);
    s.run("select.member", &json!({"index": 0, "add": true})).unwrap();
    assert_eq!(picked(&s), [2]);
    assert_eq!(selected_member(&s).map(|(_, i, _)| i), Some(2), "the one left is the primary");
}

#[test]
fn last_removed_leaves_canvas() {
    let mut s = three();
    s.run("select.member", &json!({"index": 1})).unwrap();
    s.run("select.member", &json!({"index": 1, "add": true})).unwrap();
    assert!(selected_member(&s).is_none());
    assert!(selected_canvas(&s).is_some(), "the canvas is still selected");
}

#[test]
fn indices_set_and_errors() {
    let mut s = three();
    s.run("select.member", &json!({"indices": [2, 0, 2]})).unwrap();
    assert_eq!(picked(&s), [2, 0]);
    assert!(matches!(s.run("select.member", &json!({"indices": [0, 9]})), Err(CmdError::Params(_))));
    assert_eq!(picked(&s), [2, 0], "a bad set changes nothing");
}

#[test]
fn rect_picks_wholly_inside() {
    let mut s = three();
    let pick = |s: &mut Session, r: [f32; 4]| {
        s.run("select.membersInRect", &json!({"x0": r[0], "y0": r[1], "x1": r[2], "y1": r[3]})).unwrap();
        picked(s)
    };
    assert_eq!(pick(&mut s, [0.0, 0.0, 85.0, 35.0]), [0, 1]);
    assert_eq!(pick(&mut s, [85.0, 35.0, 0.0, 0.0]), [0, 1], "any corner order");
    assert_eq!(pick(&mut s, [0.0, 0.0, 25.0, 25.0]), Vec::<usize>::new(), "partly inside isn't picked");
    assert_eq!(pick(&mut s, [0.0, 0.0, 35.0, 35.0]), [0]);
    let r = s.run("select.membersInRect", &json!({"x0": 100, "y0": 100, "x1": 120, "y1": 120})).unwrap();
    assert_eq!(r["indices"], json!([]));
    assert!(selected_member(&s).is_none());
    assert!(selected_canvas(&s).is_some());
}

#[test]
fn delete_removes_all_picked_one_undo() {
    let mut s = three();
    s.run("select.member", &json!({"indices": [0, 2]})).unwrap();
    s.run("text.delete", &json!({})).unwrap();
    assert_eq!(offsets(&canvases(&s)[0]), [(60.0, 10.0)]);
    assert!(selected_member(&s).is_none());
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(offsets(&canvases(&s)[0]).len(), 3);
}

#[test]
fn nudge_moves_all_picked() {
    let mut s = three();
    let before = offsets(&canvases(&s)[0]);
    s.run("select.member", &json!({"indices": [0, 1]})).unwrap();
    s.run("arrange.nudge", &json!({"dx": 6, "dy": 0})).unwrap();
    let after = offsets(&canvases(&s)[0]);
    assert!(after[0].0 > before[0].0 && after[1].0 > before[1].0);
    assert_eq!(after[0].0 - before[0].0, after[1].0 - before[1].0, "the same step for both");
    assert_eq!(after[2], before[2]);
    // Dragging the primary one moves the other along with it.
    let frame = s.layout().object(&selected_canvas(&s).unwrap().0, 0).unwrap().rect;
    s.run("arrange.bounds", &json!({"page": 0, "x": frame.x + after[0].0 + 10.0, "y": frame.y + after[0].1 + 5.0})).unwrap();
    let moved = offsets(&canvases(&s)[0]);
    assert_eq!(moved[1].0 - moved[0].0, after[1].0 - after[0].0, "they keep their distance");
    assert!(moved[1].1 > after[1].1);
    assert_eq!(moved[2], before[2]);
}

#[test]
fn fill_applies_to_all_picked() {
    let mut s = three();
    let before = fill_of(&canvases(&s)[0], 1);
    s.run("select.member", &json!({"indices": [0, 2]})).unwrap();
    s.run("shape.fill", &json!({"color": "FF0000"})).unwrap();
    let red = Rgb::parse("FF0000").map(Fill::solid);
    let c = &canvases(&s)[0];
    assert_eq!((fill_of(c, 0), fill_of(c, 2)), (red.clone(), red));
    assert_eq!(fill_of(c, 1), before);
    s.run("edit.undo", &json!({})).unwrap();
    let c = &canvases(&s)[0];
    assert_eq!((fill_of(c, 0), fill_of(c, 2)), (before.clone(), before));
}

#[test]
fn copy_several_makes_a_canvas() {
    let mut s = three();
    s.run("select.member", &json!({"indices": [1, 2]})).unwrap();
    s.run("edit.copy", &json!({})).unwrap();
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("edit.paste", &json!({})).unwrap();
    let all = canvases(&s);
    assert_eq!(all.len(), 2, "a second canvas");
    assert_eq!(offsets(&all[0]).len(), 3, "the first keeps its members");
    assert_eq!(offsets(&all[1]), [(50.0, 0.0), (0.0, 50.0)]);
    assert_eq!(all[1].frame().map(|(w, h, _)| (w, h)), Some((70.0, 70.0)));
}

#[test]
fn single_pick_unchanged() {
    let mut s = three();
    s.run("select.member", &json!({"index": 1})).unwrap();
    s.run("edit.copy", &json!({})).unwrap();
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("edit.paste", &json!({})).unwrap();
    assert_eq!(canvases(&s).len(), 1, "one member pastes as a shape of its own");
    let para = s.doc.body.first().and_then(|b| b.as_para()).unwrap();
    assert!(matches!(para.objects.last(), Some(InlineObject::Shape { .. })), "{:?}", para.objects);
}
