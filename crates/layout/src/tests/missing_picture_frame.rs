//! A picture whose image part was missing from its file (`Document::missing_media`) keeps its
//! place and size, as Word keeps it (Word-measured): the text after it sits where it would with
//! the picture there, and an empty frame of its size is drawn.
use super::*;

fn png(w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(w, h, image::Rgba([0, 0, 255, 255]));
    let mut buf = Vec::new();
    image::DynamicImage::from(img).write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png).unwrap();
    buf
}

/// `Before` / a 288 x 144 pt picture in its own paragraph / `After`; the picture's bytes are
/// there when `present`, else its part is missing.
fn doc(present: bool) -> Document {
    let mut d = Document::from_text("Before\n\nAfter");
    if present {
        d.media.insert("pic".into(), Arc::new(png(4, 2)));
    } else {
        d.missing_media.insert("pic".into());
    }
    let pic = InlineObject::Image {
        media: "pic".into(),
        w: 288.0,
        h: 144.0,
        alt: String::new(),
        float: Default::default(),
        crop: [0.0; 4],
        fx: Default::default(),
        ole: None,
    };
    d.insert_object(&Pos::body(1, 0), pic, &Default::default()).unwrap();
    d
}

/// The top of a body paragraph's first placed line on the first page (the `n`th one).
fn para_top(l: &DocLayout, n: usize) -> Option<f32> {
    l.pages[0]
        .items
        .iter()
        .filter_map(|i| match i {
            Placed::Lines { story: StoryRef::Body, para, l0, y, .. } => para.lines.get(*l0).map(|line| y + line.top),
            _ => None,
        })
        .nth(n)
}

#[test]
fn text_after_a_missing_picture_stays_where_the_picture_leaves_it() {
    crate::test_fonts();
    let (with, without) = (doc(true), doc(false));
    let (lw, lo) = (lay(&with), lay(&without));
    let (Some(after_with), Some(after_missing)) = (para_top(&lw, 2), para_top(&lo, 2)) else { panic!("three paragraphs") };
    let before = para_top(&lo, 0).unwrap();
    assert!(after_missing - before > 144.0, "the picture's line is kept: {before} .. {after_missing}");
    assert!((after_with - after_missing).abs() < 0.01, "`After` is where it is with the picture: {after_with} vs {after_missing}");
    // Drawn at its size (as the renderer's empty frame), not dropped.
    let drawn: Vec<_> = display::page_display(&without, &lo.pages[0], &Default::default())
        .into_iter()
        .filter_map(|it| if let display::Draw::Image { rect, .. } = it { Some(rect) } else { None })
        .collect();
    assert!(drawn.iter().any(|r| (r.w - 288.0).abs() < 0.01 && (r.h - 144.0).abs() < 0.01), "{drawn:?}");
}
