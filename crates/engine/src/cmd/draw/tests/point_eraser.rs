//! Draw › Eraser › Point Eraser: a swipe erases only the part of a stroke under the eraser.

use serde_json::json;

use super::{ink, session};
use crate::Session;

/// Each stroke's (min x, max x, min y, max y) on page 0, in drawing order.
fn extents(s: &mut Session) -> Vec<(f32, f32, f32, f32)> {
    let layout = s.layout();
    crate::cmd::draw::ink_on(s, &layout, 0)
        .iter()
        .map(|k| {
            let pts: Vec<[f32; 2]> = k.paths().into_iter().flatten().collect();
            let f = |i: usize, max: bool| {
                pts.iter().map(|p| p[i]).fold(if max { f32::MIN } else { f32::MAX }, |a, b| if max { a.max(b) } else { a.min(b) })
            };
            (f(0, false), f(0, true), f(1, false), f(1, true))
        })
        .collect()
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= 0.05
}

fn drawn() -> Session {
    let mut s = session();
    s.run("draw.stroke", &json!({"page": 0, "points": [[100, 100], [200, 100]], "width": 2, "color": "C00000"})).unwrap();
    s
}

#[test]
fn the_point_eraser_cuts_a_stroke_in_two_where_it_crosses() {
    let mut s = drawn();
    s.run("draw.erase", &json!({"page": 0, "x": 150, "y": 101, "kind": "point"})).unwrap();
    let mut e = extents(&mut s);
    e.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(e.len(), 2, "{e:?}");
    assert!(near(e[0].0, 100.0) && near(e[0].1, 147.5), "left piece ends where the 5 pt eraser starts: {e:?}");
    assert!(near(e[1].0, 152.5) && near(e[1].1, 200.0), "right piece starts where it ends: {e:?}");
    assert!(e.iter().all(|x| near(x.2, 100.0) && near(x.3, 100.0)), "drawn where the stroke was: {e:?}");
    for o in ink(&s) {
        let wordcraft_doc::para::InlineObject::Shape { stroke, stroke_width, .. } = o else { panic!("{o:?}") };
        assert_eq!((stroke, stroke_width), (Some(wordcraft_doc::Rgb(0xC0, 0, 0)), 2.0), "pieces keep the pen");
    }
    s.run("edit.undo", &json!({})).unwrap();
    let e = extents(&mut s);
    assert!(e.len() == 1 && near(e[0].0, 100.0) && near(e[0].1, 200.0), "one undo step: {e:?}");
}

#[test]
fn erasing_an_end_shortens_the_stroke() {
    let mut s = drawn();
    s.run("draw.erase", &json!({"page": 0, "x": 100, "y": 100, "kind": "point"})).unwrap();
    let e = extents(&mut s);
    assert!(e.len() == 1 && near(e[0].0, 102.5) && near(e[0].1, 200.0), "{e:?}");
}

#[test]
fn the_point_eraser_misses_empty_space_and_refuses_unknown_kinds() {
    let mut s = drawn();
    assert!(s.run("draw.erase", &json!({"page": 0, "x": 150, "y": 130, "kind": "point"})).is_err(), "nothing there");
    assert_eq!(ink(&s).len(), 1);
    assert!(s.run("draw.eraser", &json!({"kind": "crayon"})).is_err());
}

#[test]
fn picking_the_point_eraser_makes_it_the_eraser_drags_use() {
    let mut s = drawn();
    let r = s.run("draw.eraser", &json!({"kind": "point"})).unwrap();
    assert_eq!(r["eraser"], "point");
    assert_eq!(s.view.draw.mode, crate::cmd::draw::DrawMode::Eraser);
    s.run("draw.erase", &json!({"page": 0, "x": 150, "y": 100})).unwrap();
    assert_eq!(extents(&mut s).len(), 2, "the current kind is used when none is given");
    let r = s.run("draw.eraser", &json!({"kind": "stroke"})).unwrap();
    assert_eq!(r["eraser"], "stroke");
    s.run("draw.erase", &json!({"page": 0, "x": 120, "y": 100})).unwrap();
    assert_eq!(extents(&mut s).len(), 1, "the stroke eraser takes a whole piece");
}
