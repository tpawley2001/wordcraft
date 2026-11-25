//! Optional document text properties from [MS-OLEPS] §2.21 and §2.25.1.
//! Broken metadata must not prevent opening the document or allocate from unchecked sizes.

use std::io::{Read, Seek};

use wordcraft_doc::{CoreProps, CustomProp};

const MAX_STREAM: u64 = 2 << 20;
const MAX_STRING: usize = 64 << 10;
const SUMMARY_FMTID: &[u8] = &[0xe0, 0x85, 0x9f, 0xf2, 0xf9, 0x4f, 0x68, 0x10, 0xab, 0x91, 0x08, 0x00, 0x2b, 0x27, 0xb3, 0xd9];

pub(crate) fn read<F: Read + Seek>(comp: &mut cfb::CompoundFile<F>) -> Option<CoreProps> {
    let stream = comp.open_stream("/\u{5}SummaryInformation").ok()?;
    if stream.len() > MAX_STREAM {
        return None;
    }
    let mut bytes = Vec::new();
    stream.take(MAX_STREAM + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > MAX_STREAM {
        return None;
    }
    parse(&bytes)
}

/// FMTID of the user-defined property set (`FMTID_UserDefinedProperties`, [MS-OLEPS] §1.3.2).
const USER_FMTID: &[u8] = &[0x05, 0xd5, 0xcd, 0xd5, 0x9c, 0x2e, 0x1b, 0x10, 0x93, 0x97, 0x08, 0x00, 0x2b, 0x2c, 0xf9, 0xae];
const MAX_PROPERTIES: usize = 4096;
const MAX_NAME: usize = 255;

/// The custom document properties (File › Properties › Custom) in the user-defined set of the
/// `\x05DocumentSummaryInformation` stream ([MS-DOC] §2.1.7, [MS-OSHARED] §2.3.3.2.2), in the
/// order of the set's property table. A broken set yields none.
pub(crate) fn read_custom<F: Read + Seek>(comp: &mut cfb::CompoundFile<F>) -> Vec<CustomProp> {
    let Ok(stream) = comp.open_stream("/\u{5}DocumentSummaryInformation") else { return Vec::new() };
    if stream.len() > MAX_STREAM {
        return Vec::new();
    }
    let mut bytes = Vec::new();
    if stream.take(MAX_STREAM + 1).read_to_end(&mut bytes).is_err() || bytes.len() as u64 > MAX_STREAM {
        return Vec::new();
    }
    parse_custom(&bytes).unwrap_or_default()
}

fn parse_custom(bytes: &[u8]) -> Option<Vec<CustomProp>> {
    if bytes.get(..2)? != [0xfe, 0xff] || u16::from_le_bytes(bytes.get(2..4)?.try_into().ok()?) > 1 {
        return None;
    }
    let sets = (u32_at(bytes, 24)? as usize).min(2);
    let offset = (0..sets).find_map(|i| {
        let at = 28 + i * 20;
        (bytes.get(at..at + 16)? == USER_FMTID).then(|| u32_at(bytes, at + 16)).flatten()
    })? as usize;
    let size = u32_at(bytes, offset)? as usize;
    let set = bytes.get(offset..offset.checked_add(size)?)?;
    let count = u32_at(set, 4)? as usize;
    if count > MAX_PROPERTIES {
        return None;
    }
    let table_end = 8 + count * 8;
    let entries: Vec<(u32, usize)> =
        set.get(8..table_end)?.as_chunks::<8>().0.iter().filter_map(|e| Some((u32_at(e, 0)?, u32_at(e, 4)? as usize))).collect();
    // A value runs to the next property's offset (or the end of the set), so a forged length
    // cannot read another property's bytes.
    let value = |start: usize| -> Option<&[u8]> {
        if start < table_end {
            return None;
        }
        let end = entries.iter().map(|e| e.1).filter(|n| *n > start).min().unwrap_or(set.len()).min(set.len());
        set.get(start..end)
    };
    let of = |id: u32| entries.iter().find(|e| e.0 == id).and_then(|e| value(e.1));
    let codepage = of(1)
        .and_then(|cp| if u32_at(cp, 0)? & 0xffff == 2 { Some(u16::from_le_bytes(cp.get(4..6)?.try_into().ok()?)) } else { None })
        .unwrap_or(1252);
    let names = dictionary(of(0)?, codepage)?;
    let mut out: Vec<CustomProp> = Vec::new();
    for &(id, start) in &entries {
        if id < 2 {
            continue;
        }
        let Some(name) = names.iter().find(|n| n.0 == id).map(|n| n.1.as_str()) else { continue };
        if name.is_empty() || name.starts_with("_PID_") || out.iter().any(|p| p.name == name) {
            continue;
        }
        let Some((kind, v)) = value(start).and_then(|v| typed_value(v, codepage)) else { continue };
        out.push(CustomProp { name: name.to_owned(), kind: kind.to_owned(), value: v, ..Default::default() });
    }
    Some(out)
}

/// The dictionary (property 0, [MS-OLEPS] §2.17): property ids and their names.
fn dictionary(bytes: &[u8], codepage: u16) -> Option<Vec<(u32, String)>> {
    let count = u32_at(bytes, 0)? as usize;
    if count > MAX_PROPERTIES {
        return None;
    }
    let mut at = 4usize;
    let mut out = Vec::new();
    for _ in 0..count {
        let id = u32_at(bytes, at)?;
        let len = u32_at(bytes, at + 4)? as usize; // characters, with the terminating null
        if len > MAX_NAME + 1 {
            return None;
        }
        at += 8;
        let name = if codepage == 1200 {
            let raw = bytes.get(at..at + len * 2)?;
            at += len * 2;
            at = at.next_multiple_of(4);
            let units = raw.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).take_while(|u| *u != 0);
            char::decode_utf16(units).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)).collect()
        } else {
            let raw = bytes.get(at..at + len)?;
            at += len;
            let raw = raw.split(|b| *b == 0).next().unwrap_or_default();
            if codepage == 65001 {
                String::from_utf8_lossy(raw).into_owned()
            } else if wordcraft_doc::encoding::SINGLE_BYTE_CODE_PAGES.contains(&codepage) {
                raw.iter().map(|b| wordcraft_doc::encoding::windows_byte(codepage, *b)).collect()
            } else {
                return None;
            }
        };
        out.push((id, name));
    }
    Some(out)
}

/// A typed property value as its OOXML variant kind and text, or `None` for kinds a custom
/// property can't hold (blobs, vectors…) and values with no text form.
fn typed_value(value: &[u8], codepage: u16) -> Option<(&'static str, String)> {
    let vt = u32_at(value, 0)? & 0xffff;
    let body = |n: usize| value.get(4..4 + n);
    match vt {
        30 | 31 => {
            // `text` reads the full type word; give it the bare variant type.
            let mut v = vt.to_le_bytes().to_vec();
            v.extend_from_slice(value.get(4..)?);
            Some(("lpwstr", text(&v, codepage)?))
        }
        3 => Some(("i4", i32::from_le_bytes(body(4)?.try_into().ok()?).to_string())),
        5 => {
            let f = f64::from_le_bytes(body(8)?.try_into().ok()?);
            f.is_finite().then(|| ("r8", f.to_string()))
        }
        11 => Some(("bool", (i16::from_le_bytes(body(2)?.try_into().ok()?) != 0).to_string())),
        64 => {
            let mut v = 64u32.to_le_bytes().to_vec();
            v.extend_from_slice(body(8)?);
            Some(("filetime", filetime_iso(&v)?))
        }
        _ => None,
    }
}

fn u32_at(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(offset..offset.checked_add(4)?)?.try_into().ok()?))
}

fn parse(bytes: &[u8]) -> Option<CoreProps> {
    if bytes.get(..2)? != [0xfe, 0xff] || bytes.get(28..44)? != SUMMARY_FMTID || u32_at(bytes, 24)? < 1 {
        return None;
    }
    if u16::from_le_bytes(bytes.get(2..4)?.try_into().ok()?) > 1 {
        return None;
    }
    let offset = u32_at(bytes, 44)? as usize;
    if offset < 48 || !offset.is_multiple_of(4) {
        return None;
    }
    let size = u32_at(bytes, offset)? as usize;
    let set = bytes.get(offset..offset.checked_add(size)?)?;
    let count = u32_at(set, 4)? as usize;
    if count > 4096 {
        return None;
    }
    let table_end = 8 + count * 8;
    let table = set.get(8..table_end)?;
    // Offsets are relative to the property set. Bound each value by the next property so a
    // forged string length cannot read another property's bytes as part of the title.
    let property = |id: u32| -> Option<&[u8]> {
        let entry = table.as_chunks::<8>().0.iter().find(|entry| u32_at(entry.as_slice(), 0) == Some(id))?.as_slice();
        let start = u32_at(entry, 4)? as usize;
        if start < table_end || !start.is_multiple_of(4) {
            return None;
        }
        let end = table
            .as_chunks::<8>()
            .0
            .iter()
            .filter_map(|e| u32_at(e, 4))
            .map(|n| n as usize)
            .filter(|n| *n > start)
            .min()
            .unwrap_or(set.len())
            .min(set.len());
        set.get(start..end)
    };
    let codepage = property(1)
        .and_then(|cp| {
            let vt = u32_at(cp, 0)?;
            if vt == 2 || vt == 3 { Some(u16::from_le_bytes(cp.get(4..6)?.try_into().ok()?)) } else { None }
        })
        .unwrap_or(1252);
    let get = |id| property(id).and_then(|value| text(value, codepage)).unwrap_or_default();
    let get_filetime = |id| property(id).and_then(filetime_iso).unwrap_or_default();
    Some(CoreProps {
        title: get(2),
        subject: get(3),
        creator: get(4),
        keywords: get(5),
        description: get(6),
        last_modified_by: get(8),
        revision: get(9).parse().unwrap_or_default(),
        created: get_filetime(12),
        modified: get_filetime(13),
        ..Default::default()
    })
}

/// A `VT_FILETIME` property value as an ISO-8601 UTC string (`YYYY-MM-DDTHH:MM:SSZ`), or `None`
/// if it is not a FILETIME, is zero, or predates the 1601 FILETIME epoch.
fn filetime_iso(value: &[u8]) -> Option<String> {
    let kind = u32_at(value, 0)?;
    if kind != 64 {
        return None;
    }
    let ft_low = u32_at(value, 4)? as u64;
    let ft_high = u32_at(value, 8)? as u64;
    let ft = (ft_high << 32) | ft_low;
    if ft == 0 {
        return None;
    }
    const EPOCH_DIFFERENCE: u64 = 116_444_736_000_000_000;
    let unix_100ns = ft.checked_sub(EPOCH_DIFFERENCE)?;
    let unix_secs = i64::try_from(unix_100ns / 10_000_000).ok()?;
    let (days, sod) = (unix_secs.div_euclid(86_400), unix_secs.rem_euclid(86_400));
    let (h, mi, s) = (sod / 3600, sod / 60 % 60, sod % 60);
    let (y, m, d) = civil(days);
    // `{y:04}` rather than `%Y`, which writes a `+` before years past 9999.
    Some(format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z"))
}

/// Days since 1970-01-01 → proleptic Gregorian (year, month, day).
///
/// A FILETIME can land past `NaiveDate`'s ±262143-year range, where the old hand-rolled converter
/// still produced a date; dropping to `None` there would change the output. The Gregorian calendar
/// repeats every 400 years (146_097 days), so chrono converts the day within one cycle and whole
/// cycles go back into the year (an `i128` so the extremes can't overflow), keeping chrono as the
/// only calendar logic and reproducing the old result exactly. 1970-01-01 is `num_days_from_ce` 719_163.
fn civil(days: i64) -> (i64, u32, u32) {
    use chrono::Datelike;
    let (cycles, rest) = (days.div_euclid(146_097), days.rem_euclid(146_097));
    // `rest + 719_163` is 719_163..865_259, always a valid CE day.
    match i32::try_from(rest + 719_163).ok().and_then(chrono::NaiveDate::from_num_days_from_ce_opt) {
        Some(d) => {
            let y = i128::from(d.year()) + i128::from(cycles) * 400;
            (i64::try_from(y).unwrap_or(if y < 0 { i64::MIN } else { i64::MAX }), d.month(), d.day())
        }
        None => (1970, 1, 1), // unreachable
    }
}

fn text(value: &[u8], codepage: u16) -> Option<String> {
    let kind = u32_at(value, 0)?;
    let count = u32_at(value, 4)? as usize;
    let size = match kind {
        30 => count,                 // CodePageString length is in bytes, even for code page 1200.
        31 => count.checked_mul(2)?, // UnicodeString length is in UTF-16 units.
        _ => return None,
    };
    if size > MAX_STRING {
        return None;
    }
    let bytes = value.get(8..8usize.checked_add(size)?)?;
    if kind == 31 || codepage == 1200 {
        if !bytes.len().is_multiple_of(2) {
            return None;
        }
        let units = bytes.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes([b[0], b[1]])).take_while(|u| *u != 0);
        Some(char::decode_utf16(units).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)).collect())
    } else {
        let bytes = bytes.split(|b| *b == 0).next().unwrap_or_default();
        if codepage == 65001 {
            Some(String::from_utf8_lossy(bytes).into_owned())
        } else if wordcraft_doc::encoding::SINGLE_BYTE_CODE_PAGES.contains(&codepage) {
            Some(bytes.iter().map(|b| wordcraft_doc::encoding::windows_byte(codepage, *b)).collect())
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::filetime_iso;

    /// A `FILETIME` property (VT_FILETIME = 64) as `YYYY-MM-DDTHH:MM:SSZ`. The values are pinned
    /// to what the old hand-rolled `civil` produced.
    fn value(ft: u64) -> Vec<u8> {
        let mut v = 64u32.to_le_bytes().to_vec();
        v.extend_from_slice(&((ft & 0xffff_ffff) as u32).to_le_bytes());
        v.extend_from_slice(&((ft >> 32) as u32).to_le_bytes());
        v
    }

    #[test]
    fn filetime_to_iso() {
        // 2020-01-01T00:00:00Z and the same day at 13:45:09.
        assert_eq!(filetime_iso(&value(132_223_104_000_000_000)).as_deref(), Some("2020-01-01T00:00:00Z"));
        assert_eq!(filetime_iso(&value(132_223_599_090_000_000)).as_deref(), Some("2020-01-01T13:45:09Z"));
        // Year 10000 keeps the plain zero-padded year (no leading `+` that chrono's `%Y` would add).
        assert_eq!(filetime_iso(&value(2_650_467_744_000_000_000)).as_deref(), Some("10000-01-01T00:00:00Z"));
        // The largest FILETIME (u64::MAX) lands in year 60056: past year 9999 (so the plain year
        // matters) and the old `civil` converted it without ever dropping to the epoch. chrono's
        // own range (year 262143) isn't reachable here — a u64 FILETIME caps at unix seconds
        // ~1.83e12 — but the 400-year cycle keeps the result exact regardless.
        assert_eq!(filetime_iso(&value(u64::MAX)).as_deref(), Some("60056-05-28T05:36:10Z"));
        // Zero, a non-FILETIME kind and times before the 1601 epoch are rejected, not a panic.
        assert_eq!(filetime_iso(&value(0)), None);
        assert_eq!(filetime_iso(&[2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]), None);
        assert_eq!(filetime_iso(&value(1)), None);
    }
}
