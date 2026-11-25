//! #7350. Custom document properties (File › Properties › Custom) of a .doc live in the
//! user-defined property set of the `\x05DocumentSummaryInformation` stream ([MS-DOC] §2.1.7,
//! property set layout from [MS-OLEPS]): a dictionary (property 0) names each property id, and
//! each value is typed. They are kept on open as `Document::custom_props` (text, number, yes/no,
//! date), so a DOCX saved from the file has them in `docProps/custom.xml`, as Word converts it.

use super::{Piece, body_texts, text_doc};
use std::io::{Cursor, Write};

const FMTID_DOC_SUMMARY: [u8; 16] = [0x02, 0xD5, 0xCD, 0xD5, 0x9C, 0x2E, 0x1B, 0x10, 0x93, 0x97, 0x08, 0x00, 0x2B, 0x2C, 0xF9, 0xAE];
const FMTID_USER: [u8; 16] = [0x05, 0xD5, 0xCD, 0xD5, 0x9C, 0x2E, 0x1B, 0x10, 0x93, 0x97, 0x08, 0x00, 0x2B, 0x2C, 0xF9, 0xAE];

const VT_I2: u32 = 2;
const VT_I4: u32 = 3;
const VT_R8: u32 = 5;
const VT_BOOL: u32 = 11;
const VT_LPSTR: u32 = 30;
const VT_LPWSTR: u32 = 31;
const VT_FILETIME: u32 = 64;
const VT_BLOB: u32 = 65;

fn pad4(v: &mut Vec<u8>) {
    while !v.len().is_multiple_of(4) {
        v.push(0);
    }
}

fn typed(vt: u32, bytes: &[u8]) -> Vec<u8> {
    let mut v = vt.to_le_bytes().to_vec();
    v.extend_from_slice(bytes);
    pad4(&mut v);
    v
}

fn lpstr(s: &[u8]) -> Vec<u8> {
    let mut b = ((s.len() + 1) as u32).to_le_bytes().to_vec();
    b.extend_from_slice(s);
    b.push(0);
    typed(VT_LPSTR, &b)
}

fn lpwstr(s: &str) -> Vec<u8> {
    let units: Vec<u16> = s.encode_utf16().chain([0]).collect();
    let mut b = (units.len() as u32).to_le_bytes().to_vec();
    b.extend(units.iter().flat_map(|u| u.to_le_bytes()));
    typed(VT_LPWSTR, &b)
}

/// The dictionary (property 0, no type word): count, then id + name length (characters with
/// the null) + name; UTF-16 names (code page 1200) are padded to 4 bytes each.
fn dictionary(codepage: u16, names: &[(u32, &str)]) -> Vec<u8> {
    let mut v = (names.len() as u32).to_le_bytes().to_vec();
    for (id, name) in names {
        v.extend_from_slice(&id.to_le_bytes());
        if codepage == 1200 {
            let units: Vec<u16> = name.encode_utf16().chain([0]).collect();
            v.extend_from_slice(&(units.len() as u32).to_le_bytes());
            v.extend(units.iter().flat_map(|u| u.to_le_bytes()));
            pad4(&mut v);
        } else {
            let bytes: Vec<u8> = name.chars().map(|c| c as u8).chain([0]).collect();
            v.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            v.extend_from_slice(&bytes);
        }
    }
    pad4(&mut v);
    v
}

/// One property set: size, count, (id, offset) table, values.
fn set(props: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut v = vec![0; 8 + 8 * props.len()];
    v[4..8].copy_from_slice(&(props.len() as u32).to_le_bytes());
    for (i, (id, value)) in props.iter().enumerate() {
        let at = v.len() as u32;
        v[8 + i * 8..12 + i * 8].copy_from_slice(&id.to_le_bytes());
        v[12 + i * 8..16 + i * 8].copy_from_slice(&at.to_le_bytes());
        v.extend_from_slice(value);
    }
    let size = v.len() as u32;
    v[..4].copy_from_slice(&size.to_le_bytes());
    v
}

/// A DocumentSummaryInformation stream: the document summary set first (code page only), then
/// the user-defined set.
fn stream(user: &[u8]) -> Vec<u8> {
    let first = set(&[(1, typed(VT_I2, &1252u16.to_le_bytes()))]);
    let mut v = vec![0u8; 28];
    v[..2].copy_from_slice(&[0xFE, 0xFF]);
    v[24..28].copy_from_slice(&2u32.to_le_bytes());
    let first_at = 28 + 2 * 20;
    let user_at = first_at + first.len();
    v.extend_from_slice(&FMTID_DOC_SUMMARY);
    v.extend_from_slice(&(first_at as u32).to_le_bytes());
    v.extend_from_slice(&FMTID_USER);
    v.extend_from_slice(&(user_at as u32).to_le_bytes());
    v.extend_from_slice(&first);
    v.extend_from_slice(user);
    v
}

fn open_with(stream_bytes: &[u8]) -> wordcraft_doc::Document {
    let file = text_doc(&[Piece { compressed: false, text: "Body stays readable\r".into() }], &[], 0);
    let mut cfb = cfb::CompoundFile::open(Cursor::new(file)).unwrap();
    cfb.create_stream("/\u{5}DocumentSummaryInformation").unwrap().write_all(stream_bytes).unwrap();
    let doc = crate::read(&cfb.into_inner().into_inner()).expect("opens");
    assert_eq!(body_texts(&doc), ["Body stays readable"]);
    doc
}

fn props(doc: &wordcraft_doc::Document) -> Vec<(String, String, String)> {
    doc.custom_props.iter().map(|p| (p.name.clone(), p.kind.clone(), p.value.clone())).collect()
}

fn own(v: &[(&str, &str, &str)]) -> Vec<(String, String, String)> {
    v.iter().map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string())).collect()
}

/// Text, whole and fractional numbers, yes/no and a date, as Word stores them; Word's hidden
/// `_PID_` bookkeeping, a blob and an id the dictionary doesn't name are not custom properties.
#[test]
fn typed_custom_properties_are_kept() {
    // 2026-11-22T08:30:00Z in 100 ns ticks since 1601 (python: (d - 1601-01-01).total_seconds() * 10^7).
    let due: u64 = 134_398_098_000_000_000;
    let user = set(&[
        (0, dictionary(1252, &[(2, "Client"), (3, "Count"), (4, "Ratio"), (5, "Approved"), (6, "Archived"), (7, "Due"), (8, "_PID_HLINKS")])),
        (1, typed(VT_I2, &1252u16.to_le_bytes())),
        (2, lpstr(b"Ac\xE9me")),
        (3, typed(VT_I4, &(-42i32).to_le_bytes())),
        (4, typed(VT_R8, &3.25f64.to_le_bytes())),
        (5, typed(VT_BOOL, &0xFFFFu16.to_le_bytes())),
        (6, typed(VT_BOOL, &0u16.to_le_bytes())),
        (7, typed(VT_FILETIME, &due.to_le_bytes())),
        (8, typed(VT_BLOB, &[4, 0, 0, 0, 1, 2, 3, 4])),
        (9, lpstr(b"no name")),
    ]);
    let doc = open_with(&stream(&user));
    assert_eq!(
        props(&doc),
        own(&[
            ("Client", "lpwstr", "Acéme"),
            ("Count", "i4", "-42"),
            ("Ratio", "r8", "3.25"),
            ("Approved", "bool", "true"),
            ("Archived", "bool", "false"),
            ("Due", "filetime", "2026-11-22T08:30:00Z"),
        ])
    );
}

/// Code page 1200: UTF-16 names padded to 4 bytes, and a VT_LPWSTR value.
#[test]
fn unicode_names_and_values_are_kept() {
    let user = set(&[
        (0, dictionary(1200, &[(2, "Prüfer"), (3, "Größe")])),
        (1, typed(VT_I2, &1200u16.to_le_bytes())),
        (2, lpwstr("Zoë")),
        (3, typed(VT_I4, &7i32.to_le_bytes())),
    ]);
    let doc = open_with(&stream(&user));
    assert_eq!(props(&doc), own(&[("Prüfer", "lpwstr", "Zoë"), ("Größe", "i4", "7")]));
}

/// A forged dictionary count, an offset past the end or a truncated stream never panics or
/// allocates from the stored sizes, and the document still opens.
#[test]
fn broken_user_property_sets_open_without_properties() {
    let mut forged = (u32::MAX).to_le_bytes().to_vec();
    forged.extend_from_slice(&2u32.to_le_bytes());
    forged.extend_from_slice(&u32::MAX.to_le_bytes());
    let huge = set(&[(0, forged), (2, lpstr(b"x"))]);
    assert!(open_with(&stream(&huge)).custom_props.is_empty(), "forged dictionary");

    let mut past = set(&[(0, dictionary(1252, &[(2, "A")])), (2, lpstr(b"x"))]);
    past[20..24].copy_from_slice(&0x0FFF_FFF0u32.to_le_bytes()); // property 2's offset
    let doc = open_with(&stream(&past));
    assert!(doc.custom_props.iter().all(|p| p.name != "A"), "value past the end");

    let full = stream(&set(&[(0, dictionary(1252, &[(2, "A")])), (2, lpstr(b"value"))]));
    for cut in [0, 2, 27, 40, 60, full.len() - 3] {
        let _ = open_with(&full[..cut]);
    }
}
