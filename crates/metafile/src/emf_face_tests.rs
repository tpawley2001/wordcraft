//! EMF font records ([MS-EMF] EMR_EXTCREATEFONTINDIRECTW): the LogFont face name ends at its first
//! NUL; real files often carry non-zero garbage after it, which must not become part of the name.

use crate::{Item, Text, parse};

/// One EMF record: type, size in bytes (payload padded to 4), payload.
fn erec(typ: u32, payload: &[u8]) -> Vec<u8> {
    let mut p = payload.to_vec();
    while !p.len().is_multiple_of(4) {
        p.push(0);
    }
    let mut v = typ.to_le_bytes().to_vec();
    v.extend(((8 + p.len()) as u32).to_le_bytes());
    v.extend(p);
    v
}

/// An EMF file with an 88-byte header, the records and an EOF record.
fn emf(records: &[Vec<u8>]) -> Vec<u8> {
    let body: Vec<u8> = records.concat();
    let eof = erec(14, &[0; 12]);
    let total = 88 + body.len() + eof.len();
    let mut h = vec![0u8; 88];
    h[0..4].copy_from_slice(&1u32.to_le_bytes());
    h[4..8].copy_from_slice(&88u32.to_le_bytes());
    for (i, v) in [0i32, 0, 999, 499, 0, 0, 25000, 12500].iter().enumerate() {
        h[8 + i * 4..12 + i * 4].copy_from_slice(&v.to_le_bytes());
    }
    h[40..44].copy_from_slice(&0x464D_4520u32.to_le_bytes());
    h[44..48].copy_from_slice(&0x0001_0000u32.to_le_bytes());
    h[48..52].copy_from_slice(&(total as u32).to_le_bytes());
    h[52..56].copy_from_slice(&((records.len() + 1) as u32).to_le_bytes());
    h[56..58].copy_from_slice(&1u16.to_le_bytes());
    h[72..76].copy_from_slice(&1000i32.to_le_bytes());
    h[76..80].copy_from_slice(&500i32.to_le_bytes());
    h[80..84].copy_from_slice(&250i32.to_le_bytes());
    h[84..88].copy_from_slice(&125i32.to_le_bytes());
    let mut out = h;
    out.extend(body);
    out.extend(eof);
    out
}

/// EMR_EXTCREATEFONTINDIRECTW (82) in handle slot 1: a 92-byte LogFont, height -20, weight 400,
/// DEFAULT_CHARSET, with exactly these 32 face-name units.
fn create_font(face: [u16; 32]) -> Vec<u8> {
    let mut p = 1u32.to_le_bytes().to_vec();
    p.extend((-20i32).to_le_bytes()); // height
    p.extend([0u8; 12]); // width, escapement, orientation
    p.extend(400i32.to_le_bytes()); // weight
    p.extend([0, 0, 0, 1, 0, 0, 0, 0]); // italic .. pitch; charset (byte 35 of the record) = DEFAULT_CHARSET
    for u in face {
        p.extend(u.to_le_bytes());
    }
    erec(82, &p)
}

/// EMR_SELECTOBJECT (37) of handle 1.
fn select() -> Vec<u8> {
    erec(37, &1u32.to_le_bytes())
}

/// EMR_EXTTEXTOUTW (84) of `s` at (10, 30), no dx array.
fn text_out(s: &str) -> Vec<u8> {
    let units: Vec<u16> = s.encode_utf16().collect();
    let mut p = vec![0u8; 16]; // rclBounds
    p.extend(1u32.to_le_bytes()); // graphics mode GM_COMPATIBLE
    p.extend(1f32.to_le_bytes());
    p.extend(1f32.to_le_bytes());
    p.extend(10i32.to_le_bytes());
    p.extend(30i32.to_le_bytes());
    p.extend((units.len() as u32).to_le_bytes());
    p.extend(76u32.to_le_bytes()); // string offset from the record start
    p.extend(0u32.to_le_bytes()); // options
    p.extend([0u8; 16]); // rcl
    p.extend(0u32.to_le_bytes()); // no dx
    for u in units {
        p.extend(u.to_le_bytes());
    }
    erec(84, &p)
}

fn face(name: &str, tail: &[u16]) -> [u16; 32] {
    let mut f = [0u16; 32];
    let mut i = 0;
    for u in name.encode_utf16() {
        f[i] = u;
        i += 1;
    }
    i += 1; // the terminating NUL
    for u in tail {
        if i < 32 {
            f[i] = *u;
            i += 1;
        }
    }
    f
}

fn texts(bytes: &[u8]) -> Vec<Text> {
    parse(bytes).expect("parses").items.into_iter().filter_map(|i| if let Item::Text(t) = i { Some(t) } else { None }).collect()
}

fn family_of(face_units: [u16; 32], s: &str) -> String {
    let t = texts(&emf(&[create_font(face_units), select(), text_out(s)]));
    assert_eq!(t.len(), 1, "one text run");
    t[0].font.family.clone()
}

#[test]
fn garbage_after_the_nul_is_not_part_of_a_symbol_face_name() {
    let f = face("Wingdings", &[0xCA10, 0x0013, 0xCA70, 0x0013, 0xC9B4, 0x0013]);
    assert_eq!(family_of(f, "\u{F0A7}"), "Wingdings");
}

#[test]
fn garbage_after_the_nul_is_not_part_of_a_text_face_name() {
    let f = face("Tahoma", &[0x0041, 0x0042, 0x0043]);
    assert_eq!(family_of(f, "Hi"), "Tahoma");
}

#[test]
fn a_clean_face_name_is_unchanged() {
    assert_eq!(family_of(face("Arial", &[]), "x"), "Arial");
}

#[test]
fn an_empty_face_name_falls_back_to_the_default_face() {
    assert_eq!(family_of([0u16; 32], "x"), "Arial");
}
