//! An RTF picture wider than the text column keeps its own size when the file is opened, as
//! Word lays it out (a 436 pt `\picwgoal` picture on a 432 pt column stays 436 pt wide; it was
//! shrunk to the column on open).
use wordcraft_doc::para::InlineObject;

fn png_hex() -> String {
    let pixels = image::RgbaImage::from_pixel(1, 1, image::Rgba([40, 80, 160, 255]));
    let mut png = Vec::new();
    pixels.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    png.iter().map(|b| format!("{b:02x}")).collect()
}

fn widths(goal_w: u32) -> Vec<f32> {
    let rtf = format!(
        "{{\\rtf1\\ansi\\deff0{{\\fonttbl{{\\f0\\froman Times New Roman;}}}}\\paperw12240\\paperh15840\\margl1800\\margr1800 \\pard {{\\pict\\pngblip\\picw1\\pich1\\picwgoal{goal_w}\\pichgoal4099 {}}}\\par}}",
        png_hex()
    );
    let d = crate::io::open_bytes("wide.rtf", rtf.as_bytes()).unwrap();
    let column = crate::io::text_width(&d);
    let mut out = Vec::new();
    d.objects_in_reading_order(&mut |o| {
        if let InlineObject::Image { w, .. } = o {
            out.push(*w - column);
        }
    });
    out
}

#[test]
fn an_opened_rtf_picture_wider_than_the_column_keeps_its_width() {
    let over = widths(8720);
    assert_eq!(over.len(), 1, "{over:?}");
    assert!(over[0] > 3.0, "the picture reaches past the column: {over:?}");
}

/// A QuickDraw picture (`\macpict`) takes its goal size and is saved again as one: its bytes
/// are kept, not dropped for want of a decoder.
#[test]
fn a_macpict_is_kept_on_save() {
    let pict = ["000d", "0000", "0000", "00ab", "0174", "1101", "ff"].concat();
    let rtf = format!("{{\\rtf1\\ansi \\pard {{\\pict\\macpict\\picw372\\pich171\\picwgoal7440\\pichgoal3420 {pict}}}\\par}}");
    let d = crate::io::open_bytes("mac.rtf", rtf.as_bytes()).unwrap();
    let saved = wordcraft_formats::rtf::export(&d);
    assert!(saved.contains("\\macpict") && saved.contains(&pict), "{saved}");
}
