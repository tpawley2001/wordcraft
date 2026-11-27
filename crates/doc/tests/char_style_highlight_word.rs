//! Text highlighting and style levels as Microsoft 365 Word draws them (measured in its PDF output):
//! a character style's highlight is ignored, in both directions; document defaults, table styles,
//! paragraph styles and direct formatting all give highlight. Synthetic styles only.

use wordcraft_doc::props::{CharProps, Highlight, Rgb};
use wordcraft_doc::styles::{Style, StyleKind, StyleSheet};

fn hl(h: Highlight) -> CharProps {
    CharProps { highlight: Some(h), ..CharProps::default() }
}

fn sheet(defaults: Option<Highlight>) -> StyleSheet {
    let mut s = StyleSheet::builtin();
    s.default_chr.highlight = defaults;
    let ch = |id: &str, h: Highlight| Style { id: id.into(), name: id.into(), kind: StyleKind::Character, chr: hl(h), ..Style::default() };
    s.styles.push(ch("CY", Highlight::Yellow));
    s.styles.push(ch("CN", Highlight::None));
    s.styles.push(Style {
        id: "PG".into(),
        name: "PG".into(),
        kind: StyleKind::Paragraph,
        based_on: Some("Normal".into()),
        chr: hl(Highlight::BrightGreen),
        ..Style::default()
    });
    s
}

fn run(style: Option<&str>, direct: Option<Highlight>) -> CharProps {
    CharProps { style: style.map(Into::into), highlight: direct, ..CharProps::default() }
}

const YELLOW: Option<Rgb> = Some(Rgb(255, 255, 0));
const GREEN: Option<Rgb> = Some(Rgb(0, 255, 0));
const CYAN: Option<Rgb> = Some(Rgb(0, 255, 255));

#[test]
fn a_character_style_gives_no_highlight() {
    let s = sheet(None);
    // (case, paragraph style, run style, direct highlight, Word's highlight)
    let rows: [(&str, Option<&str>, Option<&str>, Option<Highlight>, Option<Rgb>); 5] = [
        ("A1 char style yellow", None, Some("CY"), None, None),
        ("A2 para style green", Some("PG"), None, None, GREEN),
        ("A3 para green, char style none", Some("PG"), Some("CN"), None, GREEN),
        ("A4 para green, char style yellow", Some("PG"), Some("CY"), None, GREEN),
        ("A5 char style yellow, direct cyan", None, Some("CY"), Some(Highlight::Turquoise), CYAN),
    ];
    for (case, para, rs, direct, want) in rows {
        let got = s.resolve_char_in(para, None, &run(rs, direct)).highlight;
        assert_eq!(got, want, "{case}");
    }
}

#[test]
fn document_default_and_table_style_highlight_still_apply() {
    let s = sheet(Some(Highlight::Yellow));
    assert_eq!(s.resolve_char_in(None, None, &run(None, None)).highlight, YELLOW, "B1 docDefaults yellow");
    let s = sheet(None);
    assert_eq!(s.resolve_char_in(None, Some(&hl(Highlight::Turquoise)), &run(None, None)).highlight, CYAN, "C1 table conditional cyan");
    assert_eq!(s.resolve_char_in(None, Some(&hl(Highlight::Yellow)), &run(None, None)).highlight, YELLOW, "C2 table style yellow");
    // A character style can't take away the table style's highlight either (follows from A3, measured at the paragraph level).
    assert_eq!(s.resolve_char_in(None, Some(&hl(Highlight::Yellow)), &run(Some("CN"), None)).highlight, YELLOW, "table yellow, char style none");
}

#[test]
fn the_style_keeps_its_highlight_for_saving() {
    let s = sheet(None);
    let _ = s.resolve_char_in(None, None, &run(Some("CY"), None));
    assert_eq!(s.get("CY").and_then(|st| st.chr.highlight), Some(Highlight::Yellow));
}
