//! Picture bullets (Bullets › Define New Bullet › Picture; DOCX `w:lvlPicBulletId`): the picture
//! is drawn in place of the bullet character, as tall as Word draws it for the bullet's font size
//! (about 0.85 × the size, measured in Microsoft 365's PDFs), as wide as the picture's shape gives,
//! whatever the picture's own size.

use super::*;
use crate::display::{Draw, page_display};
use wordcraft_doc::numbering::PictureBullet;
use wordcraft_doc::props::NumRef;
use wordcraft_doc::{ListKind, para_block};

fn png(w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(w, h, image::Rgba([255, 0, 0, 255]));
    let mut buf = Vec::new();
    image::DynamicImage::from(img).write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png).unwrap();
    buf
}

/// One bulleted paragraph in 12 pt text whose bullet font is `size` points and whose level shows
/// `picture` (bytes; none: the character bullet), with an own size of `own` points.
fn doc(size: f32, picture: Option<Vec<u8>>, own: f32) -> Document {
    let mut d = Document::new();
    Arc::make_mut(&mut d.styles).default_chr.font = Some(WRAP_TEST_FONT.into());
    Arc::make_mut(&mut d.styles).default_chr.size = Some(12.0);
    let num = Arc::make_mut(&mut d.numbering).add_list(ListKind::Bullet);
    let numbering = Arc::make_mut(&mut d.numbering);
    let aid = numbering.nums.iter().find(|n| n.id == num).unwrap().abstract_id;
    let lvl = numbering.abstracts.iter_mut().find(|a| a.id == aid).and_then(|a| a.levels.first_mut()).unwrap();
    lvl.chr.font = Some(WRAP_TEST_FONT.into());
    lvl.chr.size = Some(size);
    if let Some(bytes) = picture {
        d.media.insert("bullet.png".into(), bytes.into());
        lvl.picture = Some(PictureBullet { media: "bullet.png".into(), w: own, h: own });
    }
    let mut p = Paragraph::with_text("Item", CharProps::default());
    p.props.numbering = Some(NumRef { num, level: 0 });
    d.body = vec![para_block(p)];
    d
}

/// The label (its box's width and ascent), the line's ascent, and the text's start from the label.
fn label(l: &DocLayout) -> (f32, f32, f32) {
    let para = l.pages[0].items.iter().find_map(|i| if let Placed::Lines { para, .. } = i { Some(para) } else { None }).unwrap();
    let lab = para.label.as_ref().expect("a list label");
    let pic = lab.picture.as_ref().expect("the label shows its picture");
    assert!((pic.w - lab.width).abs() < 0.01, "the label advances by the picture's width");
    (pic.w, pic.h, para.lines[0].baseline - para.lines[0].top)
}

fn near(got: f32, want: f32, what: &str) {
    assert!((got - want).abs() <= 0.3, "{what}: {got}, want {want}");
}

#[test]
fn a_picture_bullet_is_as_tall_as_word_draws_it_for_the_bullet_font() {
    // 18 pt bullet font, an 11.25 pt square picture: Word draws it 15.3 pt square.
    let (w, h, _) = label(&lay(&doc(18.0, Some(png(15, 15)), 11.25)));
    near(h, 15.3, "18 pt bullet height");
    near(w, 15.3, "18 pt bullet width");
    // 12 pt bullet font, a 1 in picture of 28 × 27 pixels: 10.2 pt tall, as wide as its shape.
    let (w, h, _) = label(&lay(&doc(12.0, Some(png(28, 27)), 72.0)));
    near(h, 10.2, "12 pt bullet height");
    near(w, 10.58, "12 pt bullet width");
}

#[test]
fn a_picture_taller_than_the_text_raises_the_line() {
    let plain = lay(&doc(12.0, None, 0.0));
    let para = plain.pages[0].items.iter().find_map(|i| if let Placed::Lines { para, .. } = i { Some(para) } else { None }).unwrap();
    let text_ascent = para.lines[0].baseline - para.lines[0].top;
    let (_, h, ascent) = label(&lay(&doc(40.0, Some(png(4, 4)), 0.0)));
    assert!(h > text_ascent, "the picture is taller than the text");
    assert!(ascent >= h - 0.01, "the line makes room for the picture: ascent {ascent}, picture {h}");
}

#[test]
fn the_picture_is_drawn_on_the_baseline_where_the_bullet_goes() {
    let d = doc(18.0, Some(png(15, 15)), 11.25);
    let l = lay(&d);
    let draws = page_display(&d, &l.pages[0], &Default::default());
    let pic = draws.iter().find_map(|x| if let Draw::Image { rect, media, .. } = x { (media == "bullet.png").then_some(*rect) } else { None });
    let pic = pic.expect("the picture is drawn");
    assert!(!draws.iter().any(|x| matches!(x, Draw::Glyphs { list_label: true, .. })), "no bullet character with the picture");
    // The text "Item" starts after it, on the same baseline as the picture's bottom.
    let text = draws
        .iter()
        .find_map(|x| if let Draw::Glyphs { glyphs, list_label: false, .. } = x { glyphs.first().copied() } else { None })
        .expect("the item's text");
    assert!(text.1 > pic.x + pic.w, "the text follows the picture");
    assert!((pic.y + pic.h - text.2).abs() < 0.01, "the picture sits on the baseline");
}

#[test]
fn a_picture_that_cannot_be_read_keeps_the_bullet_character() {
    let d = doc(18.0, Some(b"not a picture".to_vec()), 11.25);
    let l = lay(&d);
    let para = l.pages[0].items.iter().find_map(|i| if let Placed::Lines { para, .. } = i { Some(para) } else { None }).unwrap();
    let lab = para.label.as_ref().expect("a list label");
    assert!(lab.picture.is_none() && !lab.glyphs.is_empty(), "the character bullet shows");
}
