//! WMF text records ([MS-WMF] §2.3.4.2 CREATEFONTINDIRECT, §2.3.5.24 SETTEXTALIGN, §2.3.5.26
//! SETTEXTCOLOR, §2.3.3.20 TEXTOUT, §2.3.3.5 EXTTEXTOUT): an Equation Editor preview, as Word
//! stores it in a .doc, draws `F = qvB sin θ`.

use crate::{Item, Text, VAlign, parse};

fn h16(v: i32) -> Vec<u8> {
    (v as i16).to_le_bytes().to_vec()
}

/// One WMF record: size in words, function, parameters (padded to a word).
fn wrec(func: u16, params: &[u8]) -> Vec<u8> {
    let mut p = params.to_vec();
    if p.len() % 2 == 1 {
        p.push(0);
    }
    let words = ((6 + p.len()) / 2) as u32;
    let mut v = words.to_le_bytes().to_vec();
    v.extend(func.to_le_bytes());
    v.extend(p);
    v
}

/// A plain (non-placeable) WMF: standard header, records, EOF.
fn wmf(records: &[Vec<u8>]) -> Vec<u8> {
    let body: Vec<u8> = records.concat();
    let eof = wrec(0, &[]);
    let total = (18 + body.len() + eof.len()) / 2;
    let mut f = Vec::new();
    f.extend(1u16.to_le_bytes());
    f.extend(9u16.to_le_bytes());
    f.extend(0x300u16.to_le_bytes());
    f.extend((total as u32).to_le_bytes());
    f.extend(16u16.to_le_bytes());
    f.extend(0u32.to_le_bytes());
    f.extend(0u16.to_le_bytes());
    f.extend(body);
    f.extend(eof);
    f
}

/// CREATEFONTINDIRECT: height, width 0, escapement 0, orientation 0, weight, italic, underline 0,
/// strikeout 0, charset, four precision/quality/pitch bytes, the face name NUL-terminated.
fn font(height: i32, weight: i32, italic: bool, charset: u8, face: &str) -> Vec<u8> {
    let mut p = [h16(height), h16(0), h16(0), h16(0), h16(weight)].concat();
    p.extend([u8::from(italic), 0, 0, charset, 0, 0, 0, 0]);
    p.extend(face.as_bytes());
    p.push(0);
    wrec(0x02FB, &p)
}

fn select(i: i32) -> Vec<u8> {
    wrec(0x012D, &h16(i))
}

fn delete(i: i32) -> Vec<u8> {
    wrec(0x01F0, &h16(i))
}

fn text_out(s: &[u8], x: i32, y: i32) -> Vec<u8> {
    let mut p = h16(s.len() as i32);
    p.extend(s);
    if s.len() % 2 == 1 {
        p.push(0);
    }
    p.extend(h16(y));
    p.extend(h16(x));
    wrec(0x0521, &p)
}

/// The window (66 x 14) and text state Equation Editor writes before its runs.
fn prologue() -> Vec<Vec<u8>> {
    vec![
        wrec(0x020B, &[h16(0), h16(0)].concat()),
        wrec(0x020C, &[h16(14), h16(66)].concat()),
        wrec(0x0104, &h16(13)),
        wrec(0x012E, &h16(24)),
        wrec(0x0102, &h16(1)),
        wrec(0x0209, &0u32.to_le_bytes()),
        wrec(0x0201, &0x00FF_FFFFu32.to_le_bytes()),
        wrec(0x001E, &[]),
        wrec(0x0626, &[h16(15), h16(10), h16(-1), h16(-1), h16(0), h16(0), h16(0)].concat()),
    ]
}

fn texts(bytes: &[u8]) -> Vec<Text> {
    parse(bytes).expect("parses").items.into_iter().filter_map(|i| if let Item::Text(t) = i { Some(t) } else { None }).collect()
}

fn equation() -> Vec<u8> {
    let mut r = prologue();
    r.extend([
        font(-12, 400, true, 0, "Times"),
        select(0),
        text_out(b"F", 2, 10),
        font(-12, 400, false, 2, "Symbol"),
        select(1),
        delete(0),
        text_out(b"=", 12, 10),
        font(-12, 400, true, 0, "Times"),
        select(0),
        delete(1),
        text_out(b"qvB", 22, 10),
        font(-12, 400, false, 0, "Times"),
        select(1),
        delete(0),
        text_out(b"sin", 42, 10),
        font(-12, 400, true, 2, "Symbol"),
        select(0),
        delete(1),
        text_out(b"q", 57, 10),
        wrec(0x0626, &[h16(15), h16(10), h16(-1), h16(-1), h16(1), h16(0), h16(0)].concat()),
        wrec(0x0127, &h16(-1)),
    ]);
    wmf(&r)
}

#[test]
fn equation_editor_preview_draws_its_runs() {
    let p = parse(&equation()).expect("parses");
    assert_eq!((p.width, p.height), (66.0, 14.0));
    let t = texts(&equation());
    let got: Vec<(&str, &str, bool, f32)> = t.iter().map(|t| (t.text.as_str(), t.font.as_str(), t.italic, t.x)).collect();
    assert_eq!(
        got,
        vec![
            ("F", "Times", true, 2.0),
            ("\u{F03D}", "Symbol", false, 12.0),
            ("qvB", "Times", true, 22.0),
            ("sin", "Times", false, 42.0),
            ("\u{F071}", "Symbol", true, 57.0),
        ]
    );
    for r in &t {
        assert!((r.y - 10.0).abs() < 1e-4, "{r:?}");
        assert!((r.size - 12.0).abs() < 1e-4 && !r.cell, "a negative height is the em size: {r:?}");
        assert_eq!(r.valign, VAlign::Baseline);
        assert_eq!(r.color, [0, 0, 0, 255]);
        assert!(!r.bold);
        assert!(r.dx.is_empty());
    }
}

#[test]
fn ext_text_out_keeps_its_advances_and_skips_the_clip_rectangle() {
    let mut r = prologue();
    let mut p = [h16(10), h16(5), h16(2), h16(4)].concat(); // y, x, 2 bytes, ETO_CLIPPED
    p.extend([h16(0), h16(0), h16(66), h16(14)].concat()); // left, top, right, bottom
    p.extend(b"ab");
    p.extend([h16(6), h16(7)].concat());
    r.extend([font(-12, 700, false, 0, "Arial"), select(0), wrec(0x0A32, &p)]);
    let t = texts(&wmf(&r));
    assert_eq!(t.len(), 1);
    assert_eq!((t[0].text.as_str(), t[0].font.as_str(), t[0].bold), ("ab", "Arial", true));
    assert_eq!((t[0].x, t[0].y), (5.0, 10.0));
    assert_eq!(t[0].dx, vec![6.0, 7.0]);
}

#[test]
fn text_colour_and_cp1252_bytes() {
    let mut r = prologue();
    r.extend([font(-12, 400, false, 0, "Times"), select(0), wrec(0x0209, &0x0000_00FFu32.to_le_bytes()), text_out(&[b'c', 0xE9, 0x80], 1, 10)]);
    let t = texts(&wmf(&r));
    assert_eq!(t[0].text, "cé€");
    assert_eq!(t[0].color, [255, 0, 0, 255]);
}

#[test]
fn default_charset_symbol_face_keeps_symbol_codes() {
    let mut r = prologue();
    r.extend([font(-12, 400, false, 1, "Symbol"), select(0), text_out(b"p", 1, 10)]);
    assert_eq!(texts(&wmf(&r))[0].text, "\u{F070}");
}

#[test]
fn default_charset_symbol_face_ignores_bytes_after_nul() {
    let mut r = prologue();
    r.extend([font(-12, 400, false, 1, "Symbol\0zz"), select(0), text_out(b"p", 1, 10)]);
    let t = texts(&wmf(&r));
    assert_eq!(t[0].text, "\u{F070}");
    assert_eq!(t[0].font.family, "Symbol");
}

#[test]
fn hostile_lengths_do_not_panic() {
    let mut r = prologue();
    // A TEXTOUT claiming 30000 bytes in a short record; an EXTTEXTOUT cut after its options; a
    // font record with no face name.
    let mut bad = h16(30000);
    bad.extend(b"xy");
    r.extend([wrec(0x02FB, &h16(-12)), select(0), wrec(0x0521, &bad), wrec(0x0A32, &[h16(1), h16(1), h16(500), h16(6)].concat())]);
    let _ = parse(&wmf(&r));
}
