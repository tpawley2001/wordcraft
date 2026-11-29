//! Percentage shading patterns in Word 97-2003 files ([MS-DOC] §2.9.121 Ipat, §2.9.248 Shd,
//! §2.9.249 Shd80): Word draws `ipatPct5`..`ipatPct90` and the 2.5%-step `ipatPctNew*` values as
//! the flat colour the pattern averages to, the pattern (foreground) colour laid over the
//! background colour at that coverage (automatic foreground = black, automatic background =
//! white), the same as DOCX `w:shd w:val="pctN"`. Clear, solid, nil and the stripe/cross
//! patterns keep today's reading.

use wordcraft_doc::Rgb;

use crate::table::{shd80_rgb, shd_rgb};

/// A `Shd80` (2 bytes): icoFore bits 0-4, icoBack bits 5-9, ipat bits 10-15.
fn shd80(fore: u16, back: u16, ipat: u16) -> [u8; 2] {
    (fore | (back << 5) | (ipat << 10)).to_le_bytes()
}

const AUTO: [u8; 4] = [0, 0, 0, 0xFF];

/// A `Shd` (10 bytes): cvFore, cvBack (COLORREF r, g, b, fAuto), ipat.
fn shd(fore: [u8; 4], back: [u8; 4], ipat: u16) -> Vec<u8> {
    let mut v = Vec::new();
    v.extend_from_slice(&fore);
    v.extend_from_slice(&back);
    v.extend_from_slice(&ipat.to_le_bytes());
    v
}

#[test]
fn shd80_percent_patterns_are_their_average_colour() {
    // (icoFore, icoBack, ipat) -> colour. Ico 0 auto, 1 black, 3 cyan, 6 red, 7 yellow, 8 white.
    let cases: &[((u16, u16, u16), Option<Rgb>)] = &[
        ((0, 0, 3), Some(Rgb(0xE5, 0xE5, 0xE5))),  // 10%, auto on auto
        ((0, 0, 5), Some(Rgb(0xBF, 0xBF, 0xBF))),  // 25%
        ((1, 8, 12), Some(Rgb(0x33, 0x33, 0x33))), // 80% black on white
        ((6, 8, 8), Some(Rgb(0xFF, 0x7F, 0x7F))),  // 50% red on white
        ((6, 7, 4), Some(Rgb(0xFF, 0xCC, 0x00))),  // 20% red on yellow
        // Unchanged: clear shows the background, solid the foreground, stripes the background.
        ((0, 0, 0), None),
        ((0, 7, 0), Some(Rgb(0xFF, 0xFF, 0x00))),
        ((1, 0, 1), Some(Rgb(0, 0, 0))),
        ((0, 3, 0x0E), Some(Rgb(0, 0xFF, 0xFF))),
    ];
    for &((f, b, i), want) in cases {
        assert_eq!(shd80_rgb(&shd80(f, b, i)), want, "Shd80 fore {f} back {b} ipat {i:#x}");
    }
}

#[test]
fn shd_percent_patterns_are_their_average_colour() {
    let blue = [0, 0, 0xFF, 0];
    let white = [0xFF, 0xFF, 0xFF, 0];
    let cases: &[(Vec<u8>, Option<Rgb>)] = &[
        (shd(AUTO, AUTO, 0x0005), Some(Rgb(0xBF, 0xBF, 0xBF))), // 25%
        (shd(AUTO, AUTO, 0x0003), Some(Rgb(0xE5, 0xE5, 0xE5))), // 10%
        (shd(blue, white, 0x0025), Some(Rgb(0xDF, 0xDF, 0xFF))), // 12.5% blue on white
        (shd(AUTO, AUTO, 0x0023), Some(Rgb(0xF9, 0xF9, 0xF9))), // 2.5%
        (shd(AUTO, AUTO, 0x002B), Some(Rgb(0xA6, 0xA6, 0xA6))), // 35%
        (shd(AUTO, AUTO, 0x003D), Some(Rgb(0x06, 0x06, 0x06))), // 97.5%
        // Unchanged: nil, clear on automatic, clear with a colour, solid, a stripe.
        (shd(AUTO, AUTO, 0xFFFF), None),
        (shd(AUTO, AUTO, 0x0000), None),
        (shd(AUTO, blue, 0x0000), Some(Rgb(0, 0, 0xFF))),
        (shd(blue, white, 0x0001), Some(Rgb(0, 0, 0xFF))),
        (shd(AUTO, blue, 0x0011), Some(Rgb(0, 0, 0xFF))),
    ];
    for (bytes, want) in cases {
        assert_eq!(shd_rgb(bytes), *want, "Shd {bytes:02X?}");
    }
}
