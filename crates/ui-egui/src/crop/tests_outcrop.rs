//! Outcrop: dragging a crop handle away from the picture past its edge adds a margin (a negative
//! crop on that side) at the same scale, as in Word ("To outcrop, or add a margin around a picture,
//! drag the cropping handles away from the center of the picture", Microsoft support, "Crop a
//! picture in Office"). Dragging inside a picture smaller than its frame slides it within the frame.

use super::*;

const H: fn(i8, i8) -> Handle = |x, y| Handle { x, y };

fn near(r: Cropped, crop: [f32; 4], w: f32, h: f32, dx: f32, dy: f32) -> bool {
    let n = |x: f32, y: f32| (x - y).abs() < 1e-3;
    r.crop.iter().zip(crop).all(|(x, y)| n(*x, y)) && n(r.w, w) && n(r.h, h) && n(r.dx, dx) && n(r.dy, dy)
}

#[test]
fn a_side_dragged_outward_past_the_edge_adds_a_margin() {
    // Right handle 50 pt out of a 200 pt wide uncropped picture: a quarter of the source as margin.
    let r = cropped(200.0, 100.0, [0.0; 4], H(1, 0), 50.0, 0.0);
    assert!(near(r, [0.0, 0.0, -0.25, 0.0], 250.0, 100.0, 0.0, 0.0), "{r:?}");
    // Left handle 40 pt out: the frame's left edge follows the pointer.
    let r = cropped(200.0, 100.0, [0.0; 4], H(-1, 0), -40.0, 0.0);
    assert!(near(r, [-0.2, 0.0, 0.0, 0.0], 240.0, 100.0, -40.0, 0.0), "{r:?}");
    // A corner: two margins.
    let r = cropped(200.0, 100.0, [0.0; 4], H(1, 1), 20.0, 10.0);
    assert!(near(r, [0.0, 0.0, -0.1, -0.1], 220.0, 110.0, 0.0, 0.0), "{r:?}");
}

#[test]
fn outward_drags_restore_the_crop_first_then_outcrop() {
    // 160 of a 200 pt source shown (right cut 0.2): 100 pt out restores 40 and adds 60 of margin.
    let r = cropped(160.0, 100.0, [0.0, 0.0, 0.2, 0.0], H(1, 0), 100.0, 0.0);
    assert!(near(r, [0.0, 0.0, -0.3, 0.0], 260.0, 100.0, 0.0, 0.0), "{r:?}");
    // And back in: the margin goes, then the crop comes back.
    let b = cropped(r.w, r.h, r.crop, H(1, 0), -100.0, 0.0);
    assert!(near(b, [0.0, 0.0, 0.2, 0.0], 160.0, 100.0, 0.0, 0.0), "{b:?}");
}

#[test]
fn a_margin_is_at_most_the_source_length_and_the_size_at_most_4000_pt() {
    // Far out: the side stops at -1.0 (the margin is as long as the source).
    let r = cropped(200.0, 100.0, [0.0; 4], H(1, 0), 1000.0, 0.0);
    assert!(near(r, [0.0, 0.0, -1.0, 0.0], 400.0, 100.0, 0.0, 0.0), "{r:?}");
    // A 3000 pt picture stops at 4000 pt first (-1/3).
    let r = cropped(3000.0, 100.0, [0.0; 4], H(1, 0), 5000.0, 0.0);
    assert!(near(r, [0.0, 0.0, -1.0 / 3.0, 0.0], 4000.0, 100.0, 0.0, 0.0), "{r:?}");
    // Both sides of an axis already padded: still finite, still within the caps.
    let r = cropped(300.0, 100.0, [-1.0, 0.0, -1.0, 0.0], H(-1, 0), -1.0e9, 0.0);
    assert!(r.crop[0] >= -1.0 - 1e-6 && r.w <= 4000.01 && [r.w, r.h, r.dx, r.dy].iter().chain(&r.crop).all(|x| x.is_finite()), "{r:?}");
}

#[test]
fn flipped_pictures_outcrop_the_side_under_the_handle() {
    // Flipped left to right, the screen's right handle is the source's left side.
    let r = cropped_on_screen((200.0, 100.0), [0.0; 4], (true, false), H(1, 0), (50.0, 0.0));
    assert!(near(r, [-0.25, 0.0, 0.0, 0.0], 250.0, 100.0, 0.0, 0.0), "{r:?}");
}

#[test]
fn a_padded_picture_slides_within_its_frame_never_past_it() {
    // A 100 pt source in a 120 pt frame (10 pt margin each side).
    let p = panned_on_screen((120.0, 50.0), [-0.1, 0.0, -0.1, 0.0], (false, false), (50.0, 0.0));
    assert!(near(p, [-0.2, 0.0, 0.0, 0.0], 120.0, 50.0, 0.0, 0.0), "{p:?}");
    let p = panned_on_screen((120.0, 50.0), [-0.1, 0.0, -0.1, 0.0], (false, false), (-50.0, 0.0));
    assert!(near(p, [0.0, 0.0, -0.2, 0.0], 120.0, 50.0, 0.0, 0.0), "{p:?}");
    // A small move stays inside.
    let p = panned_on_screen((120.0, 50.0), [-0.1, 0.0, -0.1, 0.0], (false, false), (5.0, 0.0));
    assert!(near(p, [-0.15, 0.0, -0.05, 0.0], 120.0, 50.0, 0.0, 0.0), "{p:?}");
    // One side padded, one cropped, any drag: no panic, finite, the frame keeps its size.
    // A zero drag never moves anything.
    let c = [-0.5, -1.0, 0.3, 0.9];
    let p = panned_on_screen((120.0, 50.0), c, (true, true), (0.0, 0.0));
    assert!(near(p, c, 120.0, 50.0, 0.0, 0.0), "{p:?}");
    for d in [-1.0e9, -3.0, 0.0, 3.0, 1.0e9, f32::NAN] {
        let p = panned_on_screen((120.0, 50.0), [-0.5, -1.0, 0.3, 0.9], (true, true), (d, d));
        assert!(p.crop.iter().all(|x| x.is_finite() && *x >= -1.0 - 1e-6 && *x <= 0.95 + 1e-6) && p.w == 120.0 && p.h == 50.0, "{d} {p:?}");
    }
}
