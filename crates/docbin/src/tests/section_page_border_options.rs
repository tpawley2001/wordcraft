//! Page border options, sprmSPgbProp (0x522F, [MS-DOC] §2.9.255 SPgbPropOperand): bits 0-2
//! pgbApplyTo (0 all pages, 1 first page, 2 all but first), bits 3-4 pgbPageDepth (1 = behind the
//! text), bits 5-7 pgbOffsetFrom (0 from the text, 1 from the page edge). Read into
//! `SectionProps::page_borders_display`, `page_borders_z_order` and `page_borders_from_text` as DOCX
//! `w:pgBorders` `w:display`, `w:zOrder` and `w:offsetFrom` are (ECMA-376 Part 1 §17.6.10).

use wordcraft_doc::SectionProps;

use super::{grpprl, one_section, read, struct_doc};

const S_BRC_TOP80: u16 = 0x702B;
const S_PGB_PROP: u16 = 0x522F;

fn section(prls: &[(u16, Vec<u8>)]) -> SectionProps {
    let prls: Vec<(u16, &[u8])> = prls.iter().map(|(op, v)| (*op, v.as_slice())).collect();
    let spec = one_section("Text\r", grpprl(&prls), vec![(0, 0, Vec::new())]);
    read(&struct_doc(&spec)).expect("opens").last_section
}

/// A single 1.5 pt top page border (dptLineWidth 12, brcType 1, ico 6, dptSpace 24).
fn top() -> (u16, Vec<u8>) {
    (S_BRC_TOP80, vec![0x0C, 0x01, 0x06, 0x18])
}

fn opts(s: &SectionProps) -> (bool, Option<&str>, Option<&str>) {
    (s.page_borders_from_text, s.page_borders_display.as_deref(), s.page_borders_z_order.as_deref())
}

#[test]
fn spgbprop_values_map_to_the_page_border_options() {
    let cases: [(Option<u16>, (bool, Option<&str>, Option<&str>)); 9] = [
        (None, (true, None, None)),
        (Some(0), (true, None, None)),
        (Some(32), (false, None, None)),
        (Some(1), (true, Some("firstPage"), None)),
        (Some(2), (true, Some("notFirstPage"), None)),
        (Some(3), (true, None, None)),
        (Some(8), (true, None, Some("back"))),
        (Some(42), (false, Some("notFirstPage"), Some("back"))),
        (Some(41), (false, Some("firstPage"), Some("back"))),
    ];
    for (v, want) in cases {
        let mut prls = vec![top()];
        if let Some(v) = v {
            prls.push((S_PGB_PROP, v.to_le_bytes().to_vec()));
        }
        let s = section(&prls);
        assert!(s.page_borders.is_some(), "{v:?}: page borders read");
        assert_eq!(opts(&s), want, "{v:?}");
    }
}

#[test]
fn spgbprop_before_the_borders_counts_and_the_last_one_wins() {
    let s = section(&[(S_PGB_PROP, 1u16.to_le_bytes().to_vec()), top(), (S_PGB_PROP, 34u16.to_le_bytes().to_vec())]);
    assert_eq!(opts(&s), (false, Some("notFirstPage"), None));
}

#[test]
fn spgbprop_without_page_borders_keeps_the_defaults() {
    let s = section(&[(S_PGB_PROP, 41u16.to_le_bytes().to_vec())]);
    assert!(s.page_borders.is_none());
    assert_eq!(opts(&s), (false, None, None));
}
