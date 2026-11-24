//! Custom document properties in a Word 2003 XML Document (`o:CustomDocumentProperties`, Office
//! 2003 XML Reference Schemas). Each child is one property: its local name is the property name
//! with the characters an XML name can't hold written as `_xHHHH_`, its `dt:dt` attribute the type
//! (`string`, `float`, `boolean`, `dateTime.tz`) and its text the value. The model keeps the
//! ECMA-376 variant type (`docProps/custom.xml`), so types are mapped both ways here.

use wordcraft_doc::CustomProp;

use crate::xml::{El, Node};

/// The data types namespace (`dt:`) of the `dt:dt` attribute.
pub(crate) const DT_NS: &str = "uuid:C2F41010-65B3-11d1-A29F-00AA00C14882";
/// Most properties read from one file.
const MAX_PROPS: usize = 4096;
/// Longest value read, in bytes; a longer one is skipped.
const MAX_VALUE: usize = 64 << 10;

/// The properties in an `o:CustomDocumentProperties` element, with ECMA-376 types.
pub(crate) fn read(el: &El) -> Vec<CustomProp> {
    el.els()
        .filter_map(|p| {
            let name = decode_name(p.local());
            let text = p.text();
            if name.is_empty() || text.len() > MAX_VALUE {
                return None;
            }
            let (kind, value) = typed(p.attr("dt:dt").unwrap_or(""), text);
            Some(CustomProp { name, kind: kind.into(), value, ..Default::default() })
        })
        .take(MAX_PROPS)
        .collect()
}

/// A 2003 type and text as an ECMA-376 variant type and value. A value its type can't hold, or an
/// unknown type, is kept as text.
fn typed(dt: &str, text: String) -> (&'static str, String) {
    let t = text.trim();
    match dt {
        "float" | "int" | "i4" | "number" => {
            if let Ok(i) = t.parse::<i32>() {
                ("i4", i.to_string())
            } else if t.parse::<f64>().is_ok_and(f64::is_finite) {
                ("r8", t.to_string())
            } else {
                ("lpwstr", text)
            }
        }
        "boolean" => match t.to_ascii_lowercase().as_str() {
            "1" | "true" => ("bool", "true".into()),
            "0" | "false" => ("bool", "false".into()),
            _ => ("lpwstr", text),
        },
        "dateTime.tz" | "dateTime" | "date" if !t.is_empty() => ("filetime", t.to_string()),
        _ => ("lpwstr", text),
    }
}

/// `o:CustomDocumentProperties` for `props`, or `None` when there is nothing to write. Vectors and
/// blobs (`raw`), which the 2003 format has no type for, are left out.
pub(crate) fn write(props: &[CustomProp]) -> Option<El> {
    let kids: Vec<Node> = props
        .iter()
        .filter(|p| !p.name.is_empty())
        .filter_map(|p| {
            let (dt, value) = match p.kind.as_str() {
                "raw" => return None,
                "i1" | "i2" | "i4" | "i8" | "int" | "ui1" | "ui2" | "ui4" | "ui8" | "uint" | "r4" | "r8" | "decimal" => ("float", p.value.clone()),
                "bool" => ("boolean", if matches!(p.value.trim(), "true" | "1") { "1" } else { "0" }.to_string()),
                "filetime" | "date" => ("dateTime.tz", p.value.clone()),
                _ => ("string", p.value.clone()),
            };
            Some(Node::El(El {
                name: format!("o:{}", encode_name(&p.name)),
                attrs: vec![("dt:dt".into(), dt.into())],
                kids: vec![Node::Text(value)],
            }))
        })
        .collect();
    (!kids.is_empty()).then(|| El { name: "o:CustomDocumentProperties".into(), attrs: vec![("xmlns:dt".into(), DT_NS.into())], kids })
}

/// Whether `c` may stand in an XML name as written (at its start, if `first`). ASCII outside
/// letters, digits, `_`, `-` and `.`, and non-ASCII that isn't a letter or digit, are escaped.
fn name_char(c: char, first: bool) -> bool {
    if c.is_ascii() {
        c.is_ascii_alphabetic() || c == '_' || (!first && (c.is_ascii_digit() || c == '-' || c == '.'))
    } else if first {
        c.is_alphabetic()
    } else {
        c.is_alphanumeric()
    }
}

/// The `_xHHHH_` escape at the start of `s`, as a UTF-16 code unit.
fn escape_at(s: &str) -> Option<u16> {
    let rest = s.strip_prefix("_x")?;
    let digits = rest.get(..4)?;
    if rest.get(4..5)? != "_" || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u16::from_str_radix(digits, 16).ok()
}

/// A property name as an XML local name.
fn encode_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for (i, c) in name.char_indices() {
        // A `_` that would read back as the start of an escape is escaped itself.
        let literal = name_char(c, i == 0) && !(c == '_' && name.get(i..).and_then(escape_at).is_some());
        if literal {
            out.push(c);
        } else {
            let mut units = [0u16; 2];
            for u in c.encode_utf16(&mut units) {
                out.push_str(&format!("_x{u:04X}_"));
            }
        }
    }
    out
}

/// A local name with its `_xHHHH_` escapes decoded (surrogate pairs too).
fn decode_name(local: &str) -> String {
    let mut units: Vec<u16> = Vec::with_capacity(local.len());
    let mut rest = local;
    while let Some(c) = rest.chars().next() {
        if let Some(u) = escape_at(rest) {
            units.push(u);
            rest = rest.get(7..).unwrap_or("");
        } else {
            let mut buf = [0u16; 2];
            units.extend_from_slice(c.encode_utf16(&mut buf));
            rest = rest.get(c.len_utf8()..).unwrap_or("");
        }
    }
    String::from_utf16_lossy(&units)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Names with spaces, punctuation, a leading digit, an escape-like run and a character outside
    /// the BMP come back unchanged.
    #[test]
    fn names_round_trip_through_their_escapes() {
        for name in ["Pages left", "1st draft", "a_x0020_b", "Kosten (€)", "smile 😀", "Größe", "x:y/z"] {
            let enc = encode_name(name);
            assert!(enc.chars().all(|c| c.is_alphanumeric() || "_-.".contains(c)), "{enc}");
            assert_eq!(decode_name(&enc), name, "{enc}");
        }
        assert_eq!(decode_name("Pages_x0020_left"), "Pages left");
        assert_eq!(decode_name("bad_x12_"), "bad_x12_");
        // A multi-byte character inside the would-be escape is kept, not split.
        assert_eq!(decode_name("a_x123é_"), "a_x123é_");
        assert_eq!(encode_name("_x123é"), "_x123é");
    }
}
