//! `picture.crop` takes negative sides (an outcrop: a margin around the picture, as in Word, where
//! dragging a crop handle away from the picture adds one), down to -1.0 a side.
use super::*;

fn png(w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(w, h, image::Rgba([200, 30, 30, 255]));
    let mut b = Vec::new();
    image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut b), image::ImageFormat::Png).unwrap();
    b
}

fn picture() -> Session {
    let mut s = Session::new(wordcraft_doc::Document::new());
    let data = super::super::insert::base64_encode(&png(20, 10));
    s.run("insert.picture", &json!({"data": data})).unwrap();
    s.run("picture.size", &json!({"width": 200.0, "height": 100.0, "lockAspect": false})).unwrap();
    s
}

fn image(s: &Session) -> ([f32; 4], f32, f32) {
    match super::select::selected(s) {
        Some((_, InlineObject::Image { crop, w, h, .. })) => (crop, w, h),
        other => panic!("expected image, got {other:?}"),
    }
}

#[test]
fn picture_crop_takes_a_negative_side_as_a_margin() {
    let mut s = picture();
    s.run("picture.crop", &json!({"right": -0.25, "width": 250.0, "height": 100.0})).unwrap();
    assert_eq!(image(&s), ([0.0, 0.0, -0.25, 0.0], 250.0, 100.0));
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(image(&s), ([0.0; 4], 200.0, 100.0));
}

#[test]
fn picture_crop_caps_a_margin_at_the_source_length() {
    let mut s = picture();
    s.run("picture.crop", &json!({"left": -7.0, "top": -1.0, "bottom": 1.0e9})).unwrap();
    assert_eq!(image(&s).0, [-1.0, -1.0, 0.0, 0.95]);
    // The two sides of an axis still keep 5% of the source between them.
    s.run("picture.crop", &json!({"left": 0.9, "right": 0.9})).unwrap();
    let c = image(&s).0;
    assert!((c[0] - 0.9).abs() < 1e-6 && (c[2] - 0.05).abs() < 1e-5, "{c:?}");
}
