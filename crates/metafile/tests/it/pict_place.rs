//! A PICT placed on a target: items under one clip region share one clip, and a pattern fill
//! comes out as a fill the renderers can paint.

use kurbo::{Rect, Shape};

use wordcraft_metafile::{PlacedItem, parse_pict};

fn be(v: &[i16]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_be_bytes()).collect()
}

/// A bare version 2 picture of `frame` (top, left, bottom, right) holding `ops`.
fn v2(frame: [i16; 4], ops: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let mut b = vec![0, 0];
    b.extend(be(&frame));
    b.extend([0x00, 0x11, 0x02, 0xFF, 0x0C, 0x00]);
    b.extend(be(&[-1, 0]));
    b.extend([0; 20]);
    for (op, data) in ops {
        b.extend(op.to_be_bytes());
        b.extend(data);
        if b.len() % 2 == 1 {
            b.push(0);
        }
    }
    b.extend([0x00, 0xFF]);
    b
}

#[test]
fn items_under_a_clip_region_are_drawn_inside_one_clip() {
    // clipRgn to the left half, then two paintRects across the whole picture.
    let clip = [be(&[10]), be(&[0, 0, 100, 50])].concat();
    let bytes = v2([0, 0, 100, 100], &[(0x01, clip), (0x31, be(&[0, 0, 100, 100])), (0x31, be(&[10, 10, 90, 90]))]);
    let pic = parse_pict(&bytes).unwrap();
    let target = Rect::new(0.0, 0.0, 200.0, 200.0);
    let placed = pic.place(target, [0.0; 4]);
    let kinds: Vec<&str> = placed
        .iter()
        .map(|p| match p {
            PlacedItem::PushClip { .. } => "push",
            PlacedItem::PopClip => "pop",
            PlacedItem::Path { .. } => "path",
            _ => "other",
        })
        .collect();
    assert_eq!(kinds, ["push", "path", "path", "pop"]);
    let PlacedItem::PushClip { path } = &placed[0] else { panic!("expected a clip") };
    let clip = path.bounding_box();
    let PlacedItem::Path { path, .. } = &placed[1] else { panic!("expected a path") };
    let shape = path.bounding_box();
    assert!(clip.width() < shape.width(), "the clip is narrower than what it clips: {clip:?} {shape:?}");
    assert!(target.contains(clip.origin()) && clip.x1 <= target.x1 && clip.y1 <= target.y1, "the clip is placed with the picture: {clip:?}");
}

#[test]
fn a_pattern_fill_is_placed_as_a_fill_between_its_colours() {
    let gray = vec![0xAA, 0x55, 0xAA, 0x55, 0xAA, 0x55, 0xAA, 0x55];
    let pic = parse_pict(&v2([0, 0, 10, 10], &[(0x0A, gray), (0x34, be(&[0, 0, 10, 10]))])).unwrap();
    let placed = pic.place(Rect::new(0.0, 0.0, 10.0, 10.0), [0.0; 4]);
    let [PlacedItem::Path { fill: Some(c), .. }] = placed.as_slice() else { panic!("expected one filled path") };
    assert!(c[..3].iter().all(|v| *v > 0 && *v < 255), "between black and white: {c:?}");
}
