//! Page border options `\pgbrdroptN` (RTF 1.9.1 section formatting): the same value as the .doc
//! sprmSPgbProp operand ([MS-DOC] §2.9.255): bits 0-2 which pages (0 all, 1 first, 2 all but first),
//! bits 3-4 depth (1 = behind the text), bits 5-7 measured from (0 text, 1 page edge). Read into
//! `SectionProps::page_borders_display`, `page_borders_z_order` and `page_borders_from_text` as DOCX
//! `w:pgBorders` `w:display`, `w:zOrder` and `w:offsetFrom` are (ECMA-376 Part 1 §17.6.10).

use super::*;
use wordcraft_doc::SectionProps;
use wordcraft_doc::props::{Border, BorderStyle, Borders};

/// (from_text, display, z_order) of the last section.
fn opts(s: &SectionProps) -> (bool, Option<&str>, Option<&str>) {
    (s.page_borders_from_text, s.page_borders_display.as_deref(), s.page_borders_z_order.as_deref())
}

fn read(words: &str) -> SectionProps {
    let rtf = format!(r"{{\rtf1\ansi\sectd{words}\pgbrdrt\brdrs\brdrw20\brsp480\pgbrdrb\brdrs\brdrw20\brsp480 a\par}}");
    import(rtf.as_bytes()).unwrap().last_section
}

#[test]
fn pgbrdropt_values_map_to_the_page_border_options() {
    let cases: [(&str, (bool, Option<&str>, Option<&str>)); 9] = [
        ("", (true, None, None)),
        (r"\pgbrdropt0", (true, None, None)),
        (r"\pgbrdropt32", (false, None, None)),
        (r"\pgbrdropt1", (true, Some("firstPage"), None)),
        (r"\pgbrdropt2", (true, Some("notFirstPage"), None)),
        (r"\pgbrdropt3", (true, None, None)),
        (r"\pgbrdropt8", (true, None, Some("back"))),
        (r"\pgbrdropt42", (false, Some("notFirstPage"), Some("back"))),
        (r"\pgbrdropt41", (false, Some("firstPage"), Some("back"))),
    ];
    for (words, want) in cases {
        let s = read(words);
        assert!(s.page_borders.is_some(), "{words}: page borders read");
        assert_eq!(opts(&s), want, "{words}");
    }
}

#[test]
fn pgbrdropt_after_the_side_words_counts_too() {
    let d = import(br"{\rtf1\ansi\sectd\pgbrdrt\brdrs\brdrw20\pgbrdropt33 a\par}").unwrap();
    assert_eq!(opts(&d.last_section), (false, Some("firstPage"), None));
}

#[test]
fn the_last_pgbrdropt_wins_and_out_of_range_values_are_ignored() {
    assert_eq!(opts(&read(r"\pgbrdropt1\pgbrdropt34")), (false, Some("notFirstPage"), None));
    assert_eq!(opts(&read(r"\pgbrdropt-5")), (true, None, None));
    assert_eq!(opts(&read(r"\pgbrdropt300")), (true, None, None));
}

#[test]
fn a_section_without_page_borders_keeps_the_defaults() {
    let d = import(br"{\rtf1\ansi\sectd\pgbrdropt41 a\par}").unwrap();
    assert!(d.last_section.page_borders.is_none());
    assert_eq!(opts(&d.last_section), (false, None, None));
}

#[test]
fn sectd_resets_pgbrdropt() {
    let d = import(br"{\rtf1\ansi\sectd\pgbrdropt41\pgbrdrt\brdrs\brdrw20 a\sect\sectd\pgbrdrt\brdrs\brdrw20 b\par}").unwrap();
    assert_eq!(opts(&d.last_section), (true, None, None));
}

fn bordered(from_text: bool, display: Option<&str>, z: Option<&str>) -> wordcraft_doc::Document {
    let mut d = wordcraft_doc::Document::from_text("one");
    let b = Border { style: BorderStyle::Single, width: 1.0, color: None, space: 24.0 };
    d.last_section.page_borders = Some(Borders { top: Some(b), bottom: Some(b), ..Default::default() });
    d.last_section.page_borders_from_text = from_text;
    d.last_section.page_borders_display = display.map(String::from);
    d.last_section.page_borders_z_order = z.map(String::from);
    d
}

#[test]
fn export_writes_pgbrdropt_before_the_sides() {
    let cases: [((bool, Option<&str>, Option<&str>), Option<&str>); 6] = [
        ((false, None, None), Some(r"\pgbrdropt32")),
        ((true, None, None), None),
        ((true, Some("firstPage"), None), Some(r"\pgbrdropt1")),
        ((false, Some("notFirstPage"), Some("back")), Some(r"\pgbrdropt42")),
        ((true, Some("bogus"), Some("front")), None),
        ((true, None, Some("back")), Some(r"\pgbrdropt8")),
    ];
    for ((ft, disp, z), want) in cases {
        let out = export(&bordered(ft, disp, z));
        let side = out.find(r"\pgbrdrt").expect("top side written");
        match want {
            Some(w) => {
                let at = out.find(&format!("{w}\\")).unwrap_or_else(|| panic!("{w} missing: {out}"));
                assert!(at < side, "{w} before the side words: {out}");
                assert_eq!(out.matches(r"\pgbrdropt").count(), 1, "{out}");
            }
            None => assert!(!out.contains(r"\pgbrdropt"), "{ft} {disp:?} {z:?}: {out}"),
        }
    }
}

#[test]
fn no_page_borders_no_pgbrdropt() {
    let mut d = wordcraft_doc::Document::from_text("one");
    d.last_section.page_borders_display = Some("firstPage".into());
    assert!(!export(&d).contains(r"\pgbrdropt"));
}

#[test]
fn page_border_options_round_trip() {
    for (ft, disp, z) in [(false, None, None), (true, Some("firstPage"), None), (false, Some("notFirstPage"), Some("back")), (true, None, Some("back"))] {
        let back = import(export(&bordered(ft, disp, z)).as_bytes()).unwrap();
        assert_eq!(opts(&back.last_section), (ft, disp, z), "{ft} {disp:?} {z:?}");
    }
}
