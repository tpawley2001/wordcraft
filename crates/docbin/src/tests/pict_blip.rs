//! A picture stored as an OfficeArt PICT BLIP ([MS-ODRAW] 2.2.23 OfficeArtBlipPICT, record type
//! 0xF01C): the OfficeArtMetafileHeader, then a QuickDraw picture with no 512-byte file header, as
//! Word for the Macintosh writes it into Word 97-2003 files. Word draws the picture; it is decoded
//! to the PICT bytes, which the metafile reader draws like a WMF or EMF (no grey placeholder).

use wordcraft_metafile::{Item, Seg};

use crate::officeart::{self, Blip, Decode, Rec};

const BLIP_PICT: u16 = 0xF01C;

fn be(v: &[i16]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_be_bytes()).collect()
}

/// QuickDraw Rect: top, left, bottom, right.
fn rect(top: i16, left: i16, bottom: i16, right: i16) -> Vec<u8> {
    be(&[top, left, bottom, right])
}

/// Version 2 PICT with the extended v2 header at 72 dpi, frame 200 x 100, a red PaintRect at
/// left 20, top 10, right 120, bottom 60. Every opcode is a word; data is word-aligned.
fn pict_v2() -> Vec<u8> {
    let mut v = vec![0, 0];
    v.extend(rect(0, 0, 100, 200));
    v.extend([0x00, 0x11, 0x02, 0xFF]); // VersionOp, Version 2
    v.extend([0x0C, 0x00]); // HeaderOp
    v.extend(be(&[-2, 0])); // extended v2 header, reserved
    v.extend(0x0048_0000u32.to_be_bytes()); // hRes 72.0
    v.extend(0x0048_0000u32.to_be_bytes()); // vRes 72.0
    v.extend(rect(0, 0, 100, 200)); // srcRect
    v.extend([0, 0, 0, 0]);
    v.extend([0x00, 0x1E]); // DefHilite
    v.extend([0x00, 0x01, 0x00, 0x0A]); // Clip: region of 10 bytes
    v.extend(rect(0, 0, 100, 200));
    v.extend([0x00, 0x1A, 0xFF, 0xFF, 0x00, 0x00, 0x00, 0x00]); // RGBFgCol red
    v.extend([0x00, 0x31]); // paintRect
    v.extend(rect(10, 20, 60, 120));
    v.extend([0x00, 0xFF]); // OpEndPic
    v
}

/// Version 1 PICT (byte opcodes): frame 200 x 100, a PaintRect in the default (black) foreground.
fn pict_v1() -> Vec<u8> {
    let mut v = vec![0, 0];
    v.extend(rect(0, 0, 100, 200));
    v.extend([0x11, 0x01]); // picVersion 1
    v.extend([0x01, 0x00, 0x0A]); // clipRgn
    v.extend(rect(0, 0, 100, 200));
    v.push(0x31); // paintRect
    v.extend(rect(10, 20, 60, 120));
    v.push(0xFF);
    v
}

/// The body of a PICT BLIP: 16-byte UID (even instance 0x542), OfficeArtMetafileHeader
/// (cbSize, rcBounds and ptSize left 0, cbSave, compression 0 = deflate / 0xFE = none, filter 0xFE),
/// then the stream.
fn blip_body(pict: &[u8], compressed: bool) -> Vec<u8> {
    let stream = if compressed { miniz_oxide::deflate::compress_to_vec_zlib(pict, 6) } else { pict.to_vec() };
    let mut hdr = vec![0u8; 34];
    hdr[0..4].copy_from_slice(&(pict.len() as u32).to_le_bytes());
    hdr[28..32].copy_from_slice(&(stream.len() as u32).to_le_bytes());
    hdr[32] = if compressed { 0 } else { 0xFE };
    hdr[33] = 0xFE;
    [[0u8; 16].as_slice(), &hdr, &stream].concat()
}

fn decode(body: &[u8]) -> Option<Blip> {
    let rec = Rec { inst: 0x542, typ: BLIP_PICT, body };
    let mut work = Decode::new(64 << 20);
    officeart::blip(&rec, 16 << 20, &mut work)
}

/// Bounding box `[x0, y0, x1, y1]` of a path's points.
fn bounds(segs: &[Seg]) -> [f32; 4] {
    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    let mut add = |x: f32, y: f32| {
        b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
    };
    for s in segs {
        match *s {
            Seg::Move(x, y) | Seg::Line(x, y) => add(x, y),
            Seg::Cubic(a, b2, c, d, x, y) => {
                add(a, b2);
                add(c, d);
                add(x, y);
            }
            Seg::Close => {}
        }
    }
    b
}

fn filled_rects(bytes: &[u8]) -> Vec<([f32; 4], [u8; 4])> {
    let pic = wordcraft_metafile::parse(bytes).expect("a PICT parses like a metafile");
    assert_eq!((pic.width, pic.height), (200.0, 100.0), "picture frame in points");
    pic.items
        .iter()
        .filter_map(|i| match i {
            Item::Path { segs, fill: Some(c), .. } => Some((bounds(segs), *c)),
            _ => None,
        })
        .collect()
}

fn assert_paint_rect(bytes: &[u8], colour: [u8; 4]) {
    assert!(wordcraft_metafile::is_metafile(bytes), "a PICT is a drawable metafile");
    assert_eq!(wordcraft_metafile::size(bytes).expect("PICT size"), (200.0, 100.0));
    let rects = filled_rects(bytes);
    assert_eq!(rects.len(), 1, "one PaintRect: {rects:?}");
    let ([x0, y0, x1, y1], c) = rects[0];
    for (got, want) in [(x0, 20.0), (y0, 10.0), (x1, 120.0), (y1, 60.0)] {
        assert!((got - want).abs() < 0.01, "PaintRect bounds {:?}", rects[0].0);
    }
    assert_eq!(c, colour);
}

#[test]
fn an_uncompressed_pict_blip_draws_its_paint_rect() {
    let b = decode(&blip_body(&pict_v2(), false)).expect("PICT BLIP decodes");
    assert_eq!(b.ext, "pict");
    assert!(!b.placeholder, "a PICT the reader draws is not a placeholder");
    assert_eq!(b.bytes, pict_v2());
    assert_paint_rect(&b.bytes, [255, 0, 0, 255]);
}

#[test]
fn a_compressed_pict_blip_draws_its_paint_rect() {
    let b = decode(&blip_body(&pict_v2(), true)).expect("PICT BLIP decodes");
    assert!(!b.placeholder);
    assert_paint_rect(&b.bytes, [255, 0, 0, 255]);
}

#[test]
fn a_version_1_pict_blip_paints_in_black() {
    let b = decode(&blip_body(&pict_v1(), false)).expect("PICT BLIP decodes");
    assert!(!b.placeholder);
    assert_paint_rect(&b.bytes, [0, 0, 0, 255]);
}

#[test]
fn a_truncated_pict_does_not_panic() {
    let full = pict_v2();
    for cut in [12, 20, 40, full.len() - 6, full.len() - 2] {
        let _ = wordcraft_metafile::parse(&full[..cut]);
        let _ = wordcraft_metafile::size(&full[..cut]);
        let _ = decode(&blip_body(&full[..cut], true));
    }
}
