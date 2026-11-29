//! Arcs (OfficeArt type 19, `msosptArc`): an open path from the start to the end angle, never a
//! filled box. Records hand-built from [MS-ODRAW]; expected points computed from the geometry.

use wordcraft_doc::fill::Fill;
use wordcraft_doc::para::{InlineObject, ShapeKind};
use wordcraft_doc::props::Rgb;

use super::drawing::{art_content, fopt, fsp, sp, spa, spa_flags};
use super::{StructSpec, plc, read, structured_spec};

fn near(a: [f32; 2], b: [f32; 2]) -> bool {
    (a[0] - b[0]).abs() <= 0.05 && (a[1] - b[1]).abs() <= 0.05
}

/// The shapes of one paragraph holding one or two shape records, each floating in a 1" square.
fn shapes(records: Vec<Vec<u8>>) -> Vec<InlineObject> {
    let n = records.len();
    let flags = spa_flags(0, 0, 3, false);
    let spas: Vec<u8> = (0..n).flat_map(|i| spa(1026 + i as u32, [0, 0, 1440, 1440], flags)).collect();
    let cps: Vec<u32> = (1..=n as u32).chain([n as u32 + 2]).collect();
    let art = art_content(&[], &records);
    let text = if n == 1 { "A\u{8}B\r" } else { "A\u{8}\u{8}B\r" };
    let ccp = text.chars().count() as u32;
    let spec = StructSpec { text, extra_pairs: vec![(40, plc(&cps, &spas)), (50, art)], ..structured_spec(text, ccp) };
    let doc = read(&super::struct_doc(&spec)).expect("opens");
    doc.body.first().and_then(|b| b.as_para()).expect("para").objects.clone()
}

#[test]
fn an_arc_is_an_open_unfilled_path_not_a_white_box() {
    let objects = shapes(vec![sp(&[fsp(19, 1026, 0xA00)]), sp(&[fsp(1, 1027, 0xA00)])]);
    let [arc, rect] = &objects[..] else { panic!("{objects:?}") };
    let InlineObject::Shape { kind, w, h, fill, stroke, freeform, .. } = arc else { panic!("{arc:?}") };
    assert_eq!((*kind, fill.clone(), *stroke), (ShapeKind::Freeform, None, Some(Rgb::BLACK)));
    let f = freeform.as_ref().expect("arc path");
    let [path] = &f.paths[..] else { panic!("{:?}", f.paths) };
    assert!(!path.closed);
    assert!(near(path.pts[0], [0.0, 0.0]), "{:?}", path.pts[0]);
    assert!(near(*path.pts.last().expect("points"), [*w, *h]), "{:?}", path.pts.last());
    let InlineObject::Shape { kind, fill, .. } = rect else { panic!("{rect:?}") };
    assert_eq!((*kind, fill.clone()), (ShapeKind::Rectangle, Some(Fill::solid(Rgb::WHITE))));
}

#[test]
fn arc_angles_and_line_come_from_its_properties() {
    let end = (-31.3f64 * 65_536.0) as i32;
    let props = fopt(&[(0x0147, (-90i32 * 65_536) as u32), (0x0148, end as u32), (0x01BF, 1 << 20), (0x01FF, 1 << 19)], &[]);
    let objects = shapes(vec![sp(&[fsp(19, 1026, 0xA00), props])]);
    let [InlineObject::Shape { kind, w, h, fill, stroke, freeform, .. }] = &objects[..] else { panic!("{objects:?}") };
    assert_eq!((*kind, fill.clone(), *stroke), (ShapeKind::Freeform, None, None));
    let path = freeform.as_ref().and_then(|f| f.paths.first()).expect("arc path");
    let t = (-31.3f32).to_radians();
    assert!(near(*path.pts.last().expect("points"), [*w * t.cos(), *h * (1.0 + t.sin())]), "{:?}", path.pts.last());
}
