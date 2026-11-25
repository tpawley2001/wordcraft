//! A section's vertical text direction and East Asian document grid through ODT (#7274, #7275):
//! `style:writing-mode` (ODF 1.3 §20.404) and the `style:layout-grid-*` attributes (§20.311-§20.320)
//! of `style:page-layout-properties`. Expected values measured in Microsoft 365 Word (ODT opened and
//! saved as DOCX): `tb-rl` -> `w:textDirection tbRl`; mode `line`, base height 21pt, ruby height 0 ->
//! `w:docGrid lines 420`; base height 18pt + ruby height 6pt -> pitch 480 (the pitch is their sum;
//! `style:layout-grid-lines` is not used); mode `both` with base width 12pt over a 12pt default font ->
//! `linesAndChars 420` with no character spacing.

use crate::odt::tests::{NS_T, package};
use crate::odt::{export, import};
use wordcraft_doc::Document;
use wordcraft_doc::props::TextDirection;
use wordcraft_doc::section::DocGridType;

/// An ODT whose page layout carries `extra` attributes, with a 12pt default paragraph font.
fn open(extra: &str) -> Document {
    let styles = format!(
        r##"<office:document-styles {NS_T}><office:styles><style:default-style style:family="paragraph"><style:text-properties fo:font-size="12pt"/></style:default-style></office:styles><office:automatic-styles><style:page-layout style:name="pm1"><style:page-layout-properties fo:page-width="595.3pt" fo:page-height="841.9pt" fo:margin-top="72pt" fo:margin-bottom="72pt" fo:margin-left="72pt" fo:margin-right="72pt" {extra}/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name="Standard" style:page-layout-name="pm1"/></office:master-styles></office:document-styles>"##
    );
    let content = format!(
        r#"<office:document-content {NS_T}><office:body><office:text><text:p>日本語の文章です。</text:p></office:text></office:body></office:document-content>"#
    );
    import(&package(&content, Some(&styles))).unwrap()
}

/// (grid kind, line pitch in points, char space) of the last section, `None` without a grid.
fn grid(d: &Document) -> Option<(DocGridType, f32, i32)> {
    d.last_section.doc_grid.as_ref().filter(|g| g.kind != DocGridType::Default).map(|g| (g.kind, g.line_pitch, g.char_space))
}

/// The `style:page-layout-properties` start tag of the saved styles.xml.
fn saved_layout(d: &Document) -> String {
    let saved = export(d).unwrap();
    let s = crate::odt::tests::entry(&saved, "styles.xml");
    let at = s.find("<style:page-layout-properties").expect("page layout");
    let end = s[at..].find('>').unwrap() + at;
    s[at..=end].to_string()
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let key = format!(" {name}=\"");
    let at = tag.find(&key)? + key.len();
    tag[at..].split('"').next()
}

fn pt(v: &str) -> f32 {
    v.strip_suffix("pt").and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("not a pt length: {v}"))
}

#[test]
fn vertical_page_text_opens_and_saves() {
    let d = open(r#"style:writing-mode="tb-rl""#);
    assert_eq!(d.last_section.text_direction, TextDirection::Down);
    let tag = saved_layout(&d);
    assert_eq!(attr(&tag, "style:writing-mode"), Some("tb-rl"), "{tag}");
    assert_eq!(import(&export(&d).unwrap()).unwrap().last_section.text_direction, TextDirection::Down);
    // Horizontal pages write no writing mode, or lr-tb.
    let h = open(r#"style:writing-mode="lr-tb""#);
    assert_eq!(h.last_section.text_direction, TextDirection::Horizontal);
    let tag = saved_layout(&h);
    assert!(matches!(attr(&tag, "style:writing-mode"), None | Some("lr-tb")), "{tag}");
}

#[test]
fn line_grids_open_with_the_pitch_word_reads() {
    // (page layout attributes, expected kind, pitch in points)
    let cases = [
        (
            r#"style:layout-grid-mode="line" style:layout-grid-base-height="21pt" style:layout-grid-ruby-height="0pt" style:layout-grid-lines="33""#,
            DocGridType::Lines,
            21.0,
        ),
        (
            r#"style:layout-grid-mode="line" style:layout-grid-base-height="18pt" style:layout-grid-ruby-height="6pt" style:layout-grid-lines="20""#,
            DocGridType::Lines,
            24.0,
        ),
        (
            r#"style:layout-grid-mode="both" style:layout-grid-base-height="21pt" style:layout-grid-ruby-height="0pt" style:layout-grid-lines="33" style:layout-grid-base-width="12pt" style:layout-grid-standard-mode="true""#,
            DocGridType::LinesAndChars,
            21.0,
        ),
    ];
    for (extra, kind, pitch) in cases {
        let d = open(extra);
        let (k, p, cs) = grid(&d).unwrap_or_else(|| panic!("no grid from {extra}"));
        assert_eq!(k, kind, "{extra}");
        assert!((p - pitch).abs() < 0.01, "{extra}: pitch {p}");
        assert_eq!(cs, 0, "{extra}: base width = the 12pt default font -> no extra character spacing");
    }
    // A wider character cell: 13pt over 12pt = 1pt = 4096 units.
    let d = open(
        r#"style:layout-grid-mode="both" style:layout-grid-base-height="21pt" style:layout-grid-ruby-height="0pt" style:layout-grid-base-width="13pt""#,
    );
    assert_eq!(grid(&d).map(|g| g.2), Some(4096));
    // No grid, or mode none: none.
    assert_eq!(grid(&open("")), None);
    assert_eq!(grid(&open(r#"style:layout-grid-mode="none" style:layout-grid-base-height="21pt""#)), None);
}

#[test]
fn grids_save_and_reopen() {
    for extra in [
        r#"style:layout-grid-mode="line" style:layout-grid-base-height="21pt" style:layout-grid-ruby-height="0pt""#,
        r#"style:layout-grid-mode="both" style:layout-grid-base-height="21pt" style:layout-grid-ruby-height="0pt" style:layout-grid-base-width="13pt""#,
    ] {
        let d = open(extra);
        let tag = saved_layout(&d);
        let (kind, pitch, cs) = grid(&d).unwrap();
        let mode = if kind == DocGridType::Lines { "line" } else { "both" };
        assert_eq!(attr(&tag, "style:layout-grid-mode"), Some(mode), "{tag}");
        let base = pt(attr(&tag, "style:layout-grid-base-height").expect("base height"));
        let ruby = attr(&tag, "style:layout-grid-ruby-height").map(pt).unwrap_or(0.0);
        assert!((base + ruby - pitch).abs() < 0.01, "{tag}");
        // Lines per page: the text area height over the pitch, rounded down (697.9pt / 21pt = 33).
        assert_eq!(attr(&tag, "style:layout-grid-lines"), Some("33"), "{tag}");
        if kind == DocGridType::LinesAndChars {
            assert!((pt(attr(&tag, "style:layout-grid-base-width").expect("base width")) - 13.0).abs() < 0.01, "{tag}");
        }
        // Not drawn or printed, as in Word.
        assert_eq!(attr(&tag, "style:layout-grid-display"), Some("false"), "{tag}");
        assert_eq!(attr(&tag, "style:layout-grid-print"), Some("false"), "{tag}");
        let back = import(&export(&d).unwrap()).unwrap();
        let (k2, p2, cs2) = grid(&back).expect("grid after reopening");
        assert_eq!((k2, cs2), (kind, cs), "{extra}");
        assert!((p2 - pitch).abs() < 0.01, "{extra}");
    }
    // No grid: no grid attributes.
    let tag = saved_layout(&open(""));
    assert!(!tag.contains("layout-grid-mode=\"line\"") && !tag.contains("layout-grid-mode=\"both\""), "{tag}");
}

#[test]
fn hostile_grid_values_stay_in_range() {
    for extra in [
        r#"style:layout-grid-mode="line" style:layout-grid-base-height="1e30pt""#,
        r#"style:layout-grid-mode="line" style:layout-grid-base-height="-5pt""#,
        r#"style:layout-grid-mode="both" style:layout-grid-base-height="21pt" style:layout-grid-base-width="1e30pt""#,
        r#"style:layout-grid-mode="both" style:layout-grid-base-height="NaNpt" style:layout-grid-ruby-height="1e30pt""#,
    ] {
        let d = open(extra);
        if let Some((_, p, cs)) = grid(&d) {
            assert!(p.is_finite() && (1.0..=1584.0).contains(&p), "{extra}: pitch {p}");
            assert!(cs.unsigned_abs() <= 4096 * 1584, "{extra}: char space {cs}");
        }
        let _ = export(&d).unwrap();
    }
}
