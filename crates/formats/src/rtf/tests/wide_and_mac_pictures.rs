//! A picture wider than the text column keeps its own size (`\picwgoal`/`\pichgoal`), and a
//! QuickDraw picture (`\macpict`) takes its goal size, as Word lays them out (measured in Word's
//! PDF output: a 436 pt picture on a 432 pt column stays 436 pt wide; a `\macpict` with the same
//! goal takes the same 436 x 204.95 pt box). Synthetic pictures only.
//!
//! The two wide-picture tests already pass at `import`: the shrink to the column (436 -> 432 x
//! 203.07 pt) happens later when the file is opened (`wordcraft-cli inspect` on such an .rtf shows
//! it). Find that step and add a test at that level too (the opened document keeps 436 pt).

use super::*;
use wordcraft_doc::para::InlineObject;

fn png_hex() -> String {
    let pixels = image::RgbaImage::from_pixel(1, 1, image::Rgba([40, 80, 160, 255]));
    let mut png = Vec::new();
    pixels.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    png.iter().map(|b| format!("{b:02x}")).collect()
}

/// A minimal version 1 QuickDraw PICT: picture size, frame (top 0, left 0, bottom 171, right 372),
/// the version opcode and the end opcode.
fn macpict_hex() -> String {
    ["000d", "0000", "0000", "00ab", "0174", "1101", "ff"].concat()
}

/// Every inline picture's (width, height) in the imported document's body, in order.
fn picture_sizes(rtf: &str) -> Vec<(f32, f32)> {
    let d = import(rtf.as_bytes()).unwrap();
    let mut out = Vec::new();
    d.objects_in_reading_order(&mut |o| {
        if let InlineObject::Image { w, h, .. } = o {
            out.push((*w, *h));
        }
    });
    out
}

const HEAD: &str = "{\\rtf1\\ansi\\deff0{\\fonttbl{\\f0\\froman Times New Roman;}}\\paperw12240\\paperh15840\\margl1800\\margr1800\\margt1440\\margb1440";

fn close(a: (f32, f32), b: (f32, f32)) -> bool {
    (a.0 - b.0).abs() < 0.05 && (a.1 - b.1).abs() < 0.05
}

#[test]
fn a_picture_wider_than_the_column_keeps_its_own_size() {
    // 432 pt column; the picture's goal is 8720 x 4099 twips = 436 x 204.95 pt.
    let rtf = format!("{HEAD}\\pard Before.\\par\\pard {{\\pict\\pngblip\\picw1\\pich1\\picwgoal8720\\pichgoal4099 {}}}\\par}}", png_hex());
    let got = picture_sizes(&rtf);
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(close(got[0], (436.0, 204.95)), "{got:?}");
}

#[test]
fn a_picture_wider_than_the_column_in_an_embed_field_keeps_its_own_size() {
    let rtf = format!(
        "{HEAD}\\pard {{\\field{{\\*\\fldinst {{ EMBED Word.Picture.8  }}}}{{\\fldrslt {{\\outl\\fs20 {{\\pict\\pngblip\\picw1\\pich1\\picwgoal8720\\pichgoal4099 {}}}}}}}}}\\par}}",
        png_hex()
    );
    let got = picture_sizes(&rtf);
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(close(got[0], (436.0, 204.95)), "{got:?}");
}

#[test]
fn a_picture_that_fits_is_unchanged() {
    let rtf = format!("{HEAD}\\pard {{\\pict\\pngblip\\picw1\\pich1\\picwgoal8600\\pichgoal4000 {}}}\\par}}", png_hex());
    let got = picture_sizes(&rtf);
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(close(got[0], (430.0, 200.0)), "{got:?}");
}

#[test]
fn a_macpict_takes_its_goal_size() {
    let rtf = format!("{HEAD}\\pard {{\\pict\\macpict\\picw372\\pich171\\picwgoal8720\\pichgoal4099 {}}}\\par}}", macpict_hex());
    let got = picture_sizes(&rtf);
    assert_eq!(got.len(), 1, "a \\macpict picture is imported: {got:?}");
    assert!(close(got[0], (436.0, 204.95)), "{got:?}");
}

#[test]
fn a_macpict_with_scaling_takes_its_scaled_goal_size() {
    let rtf = format!("{HEAD}\\pard {{\\pict\\macpict\\picw372\\pich171\\picwgoal7440\\pichgoal3420\\picscalex50\\picscaley50 {}}}\\par}}", macpict_hex());
    let got = picture_sizes(&rtf);
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(close(got[0], (186.0, 85.5)), "{got:?}");
}
