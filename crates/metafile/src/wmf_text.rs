//! WMF text records ([MS-WMF] §2.3.4.2 CREATEFONTINDIRECT, §2.3.3.20 TEXTOUT, §2.3.3.5 EXTTEXTOUT).
//! Strings are 8-bit, in the code page of the selected font's character set; a symbol font's bytes
//! become the private-use codes U+F000 + byte, which the renderers map for symbol fonts.

use encoding_rs::Encoding;

use crate::bytes::Bytes;
use crate::canvas::{Canvas, Font, Obj};

/// Longest string read from one record, in bytes.
const MAX_TEXT: usize = 8192;
/// EXTTEXTOUT options: fill the rectangle with the background colour; clip to it.
const ETO_OPAQUE: u16 = 0x0002;
const ETO_CLIPPED: u16 = 0x0004;
const DEFAULT_CHARSET: u8 = 1;
const SYMBOL_CHARSET: u8 = 2;

/// The code page of a character set (Font §2.2.1.2, CharacterSet §2.1.1.5); Windows-1252 for ANSI
/// and any set without a table.
fn encoding(charset: u8) -> &'static Encoding {
    match charset {
        238 => encoding_rs::WINDOWS_1250,
        204 => encoding_rs::WINDOWS_1251,
        161 => encoding_rs::WINDOWS_1253,
        162 => encoding_rs::WINDOWS_1254,
        177 => encoding_rs::WINDOWS_1255,
        178 => encoding_rs::WINDOWS_1256,
        186 => encoding_rs::WINDOWS_1257,
        163 => encoding_rs::WINDOWS_1258,
        222 => encoding_rs::WINDOWS_874,
        128 => encoding_rs::SHIFT_JIS,
        129 => encoding_rs::EUC_KR,
        134 => encoding_rs::GBK,
        136 => encoding_rs::BIG5,
        _ => encoding_rs::WINDOWS_1252,
    }
}

/// Whether a font's bytes are symbol codes: SYMBOL_CHARSET, or DEFAULT_CHARSET with the face Symbol.
fn is_symbol(f: &Font) -> bool {
    f.charset == SYMBOL_CHARSET
        || (f.charset == DEFAULT_CHARSET && String::from_utf16_lossy(&f.face).trim_end_matches('\0').trim().eq_ignore_ascii_case("symbol"))
}

/// Decodes `bytes` as characters of `font`, with each character's byte count (two for a
/// double-byte character).
fn decode(bytes: &[u8], font: Option<&Font>) -> Vec<(char, usize)> {
    let charset = font.map_or(DEFAULT_CHARSET, |f| f.charset);
    if font.is_some_and(is_symbol) {
        return bytes.iter().map(|b| (char::from_u32(0xF000 + u32::from(*b)).unwrap_or(char::REPLACEMENT_CHARACTER), 1)).collect();
    }
    let enc = encoding(charset);
    let mut out = Vec::with_capacity(bytes.len());
    let mut dec = enc.new_decoder_without_bom_handling();
    let mut pending = 0usize;
    let mut buf = [0u16; 8];
    let n = bytes.len();
    for (i, b) in bytes.iter().enumerate() {
        pending += 1;
        // Bytes Windows-1252 leaves undefined (encoding_rs passes them through as C1 controls).
        if enc == encoding_rs::WINDOWS_1252 && matches!(b, 0x81 | 0x8D | 0x8F | 0x90 | 0x9D) {
            out.push((char::REPLACEMENT_CHARACTER, pending));
            pending = 0;
            continue;
        }
        let (_, _, written, _) = dec.decode_to_utf16(&[*b], &mut buf, i + 1 == n);
        let chars: Vec<char> = char::decode_utf16(buf.iter().take(written).copied()).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)).collect();
        if chars.is_empty() {
            continue;
        }
        // More characters than pending bytes cannot happen for these code pages; fewer means the
        // first character took the extra bytes.
        let extra = pending.saturating_sub(chars.len());
        for (k, c) in chars.into_iter().enumerate() {
            out.push((c, if k == 0 { 1 + extra } else { 1 }));
        }
        pending = 0;
    }
    out
}

/// CREATEFONTINDIRECT: height, width, escapement, orientation, weight (i16 at 6..16), italic,
/// underline, strikeout, charset, out-precision, clip-precision, quality, pitch-and-family (bytes at
/// 16..24), then the face name (up to 32 bytes, NUL-terminated, maybe cut by the record end). A
/// record too short for the fixed fields still takes a handle slot.
pub(crate) fn create_font(cv: &mut Canvas, r: Bytes) {
    let Some(mut font) = read_font(r) else {
        cv.add_object(None, Obj::Other);
        return;
    };
    let raw: Vec<u8> = r.tail(24).map_or(&[][..], |t| t.0).iter().take(32).take_while(|b| **b != 0).copied().collect();
    // A symbol font's face name is not in a symbol code page.
    let enc = if font.charset == SYMBOL_CHARSET { encoding_rs::WINDOWS_1252 } else { encoding(font.charset) };
    let (name, _) = enc.decode_without_bom_handling(&raw);
    for (slot, u) in font.face.iter_mut().zip(name.encode_utf16()) {
        *slot = u;
    }
    cv.add_object(None, Obj::Font(font));
}

fn read_font(r: Bytes) -> Option<Font> {
    Some(Font {
        height: i32::from(r.i16(6)?),
        escapement: i32::from(r.i16(10)?),
        weight: i32::from(r.i16(14)?),
        italic: *r.0.get(16)? != 0,
        face: [0; 32],
        charset: *r.0.get(19)?,
    })
}

/// The string bytes at `off`: `len` capped at [`MAX_TEXT`] and cut to what the record holds.
fn string_at<'a>(r: Bytes<'a>, off: usize, len: usize) -> &'a [u8] {
    r.tail(off).map_or(&[][..], |t| t.0.get(..len.min(MAX_TEXT)).unwrap_or(t.0))
}

/// A byte length padded to a word.
fn padded(n: usize) -> usize {
    n + (n & 1)
}

/// TEXTOUT: string length, the string padded to a word, then y and x.
pub(crate) fn text_out(cv: &mut Canvas, r: Bytes) -> Option<()> {
    let len = usize::from(r.u16(6)?);
    if len > MAX_TEXT {
        return None;
    }
    let s = r.slice(8, len)?;
    let at = 8 + padded(len);
    let (y, x) = (r.i16(at)?, r.i16(at + 2)?);
    let text: String = decode(s, cv.font().as_ref()).into_iter().map(|(c, _)| c).collect();
    let text = text.trim_end_matches('\0').to_string();
    cv.text((f64::from(x), f64::from(y)), text, &[]);
    Some(())
}

/// EXTTEXTOUT: y, x, string length, options, a rectangle (left, top, right, bottom) only with
/// ETO_OPAQUE or ETO_CLIPPED, the string padded to a word, then an optional dx per byte. An opaque
/// rectangle is filled with the background colour first; the canvas has no text clip, so a clip
/// rectangle is not applied.
pub(crate) fn ext_text_out(cv: &mut Canvas, r: Bytes) -> Option<()> {
    let (y, x) = (r.i16(6)?, r.i16(8)?);
    let len = usize::from(r.u16(10)?);
    let options = r.u16(12)?;
    let mut off = 14;
    if options & (ETO_OPAQUE | ETO_CLIPPED) != 0 {
        let rect = [r.i16(14)?, r.i16(16)?, r.i16(18)?, r.i16(20)?].map(f64::from);
        if options & ETO_OPAQUE != 0 {
            cv.fill_rect_with(rect, cv.bk_color());
        }
        off = 22;
    }
    let s = string_at(r, off, len);
    if s.is_empty() {
        return Some(());
    }
    let dx_at = off + padded(s.len());
    // The dx array only when the record holds one entry per byte.
    let raw_dx: Vec<f64> =
        (s.len() == len).then(|| (0..len).map(|i| r.i16(dx_at + i * 2).map(f64::from)).collect::<Option<Vec<f64>>>()).flatten().unwrap_or_default();
    let mut text = String::new();
    let mut dx = Vec::new();
    let mut i = 0usize;
    for (c, w) in decode(s, cv.font().as_ref()) {
        if !raw_dx.is_empty() {
            dx.push(raw_dx.get(i..i + w).map_or(0.0, |d| d.iter().sum()));
        }
        i += w;
        text.push(c);
    }
    let text = text.trim_end_matches('\0').to_string();
    dx.truncate(text.chars().count());
    cv.text((f64::from(x), f64::from(y)), text, &dx);
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn font(charset: u8) -> Font {
        Font { height: -12, escapement: 0, weight: 400, italic: false, face: [0; 32], charset }
    }

    #[test]
    fn a_double_byte_pair_is_one_character() {
        // Shift_JIS 0x82 0xA0 is HIRAGANA LETTER A; then an ASCII byte.
        let got = decode(&[0x82, 0xA0, b'x'], Some(&font(128)));
        assert_eq!(got, vec![('\u{3042}', 2), ('x', 1)]);
    }

    #[test]
    fn a_lead_byte_at_the_end_is_a_replacement() {
        let got = decode(&[b'a', 0x82], Some(&font(128)));
        assert_eq!(got.first(), Some(&('a', 1)));
        assert_eq!(got.len(), 2);
        assert_eq!(got.iter().map(|(_, w)| w).sum::<usize>(), 2);
    }

    #[test]
    fn cyrillic_charset_uses_its_code_page() {
        let got: String = decode(&[0xC0, 0xE1], Some(&font(204))).into_iter().map(|(c, _)| c).collect();
        assert_eq!(got, "Аб");
    }

    fn rec(func: u16, params: &[u8]) -> Vec<u8> {
        let mut v = (((6 + params.len()) / 2) as u32).to_le_bytes().to_vec();
        v.extend(func.to_le_bytes());
        v.extend(params);
        v
    }

    fn wmf(records: &[Vec<u8>]) -> Vec<u8> {
        let body: Vec<u8> = [records.concat(), rec(0, &[])].concat();
        let mut f: Vec<u8> = [1u16, 9, 0x300].iter().flat_map(|v| v.to_le_bytes()).collect();
        f.extend((((18 + body.len()) / 2) as u32).to_le_bytes());
        f.extend([0u8; 8]);
        f.extend(body);
        f
    }

    fn words(v: &[i16]) -> Vec<u8> {
        v.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    #[test]
    fn an_opaque_rectangle_is_filled_with_the_background_before_the_text() {
        let mut ext = words(&[10, 5, 2, ETO_OPAQUE as i16, 1, 2, 30, 12]);
        ext.extend(b"ab");
        let items = crate::parse(&wmf(&[rec(0x020C, &words(&[14, 66])), rec(0x0201, &0x0000_FF00u32.to_le_bytes()), rec(0x0A32, &ext)]))
            .map(|p| p.items)
            .unwrap_or_default();
        let fill = items.iter().position(|i| matches!(i, crate::Item::Path { fill: Some([0, 255, 0, 255]), .. }));
        let text = items.iter().position(|i| matches!(i, crate::Item::Text(t) if t.text == "ab"));
        assert!(fill.is_some() && text.is_some() && fill < text, "{items:?}");
    }

    #[test]
    fn double_byte_advances_add_up() {
        let mut font = words(&[-12, 0, 0, 0, 400]);
        font.extend([0, 0, 0, 128, 0, 0, 0, 0]);
        font.extend(b"MS\0\0");
        let mut ext = words(&[10, 0, 3, 0]);
        ext.extend([0x82, 0xA0, b'x', 0]);
        ext.extend(words(&[4, 5, 6]));
        let items = crate::parse(&wmf(&[rec(0x020C, &words(&[14, 66])), rec(0x02FB, &font), rec(0x012D, &words(&[0])), rec(0x0A32, &ext)]))
            .map(|p| p.items)
            .unwrap_or_default();
        let t = items.iter().find_map(|i| if let crate::Item::Text(t) = i { Some(t) } else { None });
        let t = t.map(|t| (t.text.clone(), t.dx.clone()));
        assert_eq!(t, Some(("\u{3042}x".to_string(), vec![9.0, 6.0])));
    }
}
