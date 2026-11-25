//! A paragraph excluded from line numbering (DOCX `w:suppressLineNumbers`, ECMA-376 Part 1
//! §17.3.1.34; the model's `ParaProps::suppress_line_numbers`) stays excluded through ODT, where the
//! setting is `text:number-lines="false"` on the paragraph style's `style:paragraph-properties`
//! (ODF 1.3 §19.845; numbered when absent) (#7277). Not the document-level
//! `text:linenumbering-configuration/@text:number-lines`, which page_setup.rs covers.

use std::sync::Arc;

use crate::odt::tests::{NS_T, entry, package};
use crate::odt::{export, import};
use wordcraft_doc::props::ParaProps;
use wordcraft_doc::section::{LineNumberRestart, LineNumbering};
use wordcraft_doc::{Block, CharProps, Document, Paragraph, Style, para_block};

fn para(text: &str, props: ParaProps) -> Paragraph {
    let mut p = Paragraph::with_text(text, CharProps::default());
    p.props = props;
    p
}

/// A line-numbered document (every 3rd line) with `paras`.
fn doc(paras: Vec<Paragraph>) -> Document {
    let mut d = Document::new();
    d.last_section.line_numbers = Some(LineNumbering { count_by: 3, start: 1, distance: 18.0, restart: LineNumberRestart::Continuous });
    d.body = paras.into_iter().map(para_block).collect();
    d
}

/// Whether the paragraph whose text is `text` is excluded from line numbering, after styles.
fn excluded(d: &Document, text: &str) -> bool {
    let p = d
        .body
        .iter()
        .find_map(|b| match &**b {
            Block::Para(p) if p.plain_text() == text => Some(p),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no paragraph {text:?}"));
    d.styles.resolve_para(&p.props).suppress_line_numbers
}

/// Every `style:paragraph-properties` start tag in the package's content.xml and styles.xml.
fn para_props_tags(bytes: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    for part in ["content.xml", "styles.xml"] {
        let xml = entry(bytes, part);
        let mut rest = xml.as_str();
        while let Some(i) = rest.find("<style:paragraph-properties") {
            let end = i + rest[i..].find('>').unwrap();
            out.push(rest[i..=end].to_string());
            rest = &rest[end..];
        }
    }
    out
}

#[test]
fn an_excluded_paragraph_is_written_with_number_lines_false() {
    let d = doc(vec![para("Counted", ParaProps::default()), para("Excluded", ParaProps { suppress_line_numbers: Some(true), ..Default::default() })]);
    let bytes = export(&d).unwrap();
    let tags = para_props_tags(&bytes);
    assert!(tags.iter().any(|t| t.contains(r#"text:number-lines="false""#)), "{tags:#?}");
    let back = import(&bytes).unwrap();
    assert!(excluded(&back, "Excluded"));
    assert!(!excluded(&back, "Counted"));
}

#[test]
fn without_the_setting_no_paragraph_style_says_number_lines() {
    let d = doc(vec![para("Counted", ParaProps::default())]);
    let tags = para_props_tags(&export(&d).unwrap());
    assert!(tags.iter().all(|t| !t.contains("text:number-lines")), "{tags:#?}");
}

#[test]
fn an_excluding_named_style_and_a_paragraph_that_overrides_it_round_trip() {
    let mut d = doc(vec![
        para("Styled", ParaProps { style: Some("NoLineNumbers".into()), ..Default::default() }),
        para("Overridden", ParaProps { style: Some("NoLineNumbers".into()), suppress_line_numbers: Some(false), ..Default::default() }),
    ]);
    Arc::make_mut(&mut d.styles).upsert(Style {
        id: "NoLineNumbers".into(),
        name: "No Line Numbers".into(),
        para: ParaProps { suppress_line_numbers: Some(true), ..Default::default() },
        ..Default::default()
    });
    let back = import(&export(&d).unwrap()).unwrap();
    assert!(excluded(&back, "Styled"));
    assert!(!excluded(&back, "Overridden"));
}

/// An ODT with active line numbering and `p1`/`p2` paragraphs whose automatic and named styles
/// carry `number-lines` as given.
fn odt(auto_attr: &str, named_attr: &str) -> Vec<u8> {
    let styles = format!(
        r#"<office:document-styles {NS_T}><office:styles><style:style style:name="Plain" style:family="paragraph"><style:paragraph-properties {named_attr}/></style:style><text:linenumbering-configuration text:number-lines="true" text:increment="3" text:offset="0.25in" style:num-format="1" text:number-position="left"/></office:styles><office:automatic-styles><style:page-layout style:name="pm1"><style:page-layout-properties fo:page-width="8.5in" fo:page-height="11in"/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name="Standard" style:page-layout-name="pm1"/></office:master-styles></office:document-styles>"#
    );
    let content = format!(
        r#"<office:document-content {NS_T}><office:automatic-styles><style:style style:name="P1" style:family="paragraph" style:parent-style-name="Standard"><style:paragraph-properties {auto_attr}/></style:style></office:automatic-styles><office:body><office:text><text:p text:style-name="P1">Auto</text:p><text:p text:style-name="Plain">Named</text:p><text:p>Counted</text:p></office:text></office:body></office:document-content>"#
    );
    package(&content, Some(&styles))
}

#[test]
fn number_lines_false_on_an_automatic_or_named_style_is_read() {
    let d = import(&odt(r#"text:number-lines="false""#, r#"text:number-lines="false""#)).unwrap();
    assert!(d.last_section.line_numbers.is_some(), "line numbering stays on");
    assert!(excluded(&d, "Auto"));
    assert!(excluded(&d, "Named"));
    assert!(!excluded(&d, "Counted"));
}

#[test]
fn number_lines_true_or_absent_is_counted() {
    let d = import(&odt(r#"text:number-lines="true""#, "")).unwrap();
    assert!(!excluded(&d, "Auto"));
    assert!(!excluded(&d, "Named"));
}

#[test]
fn an_odt_exclusion_reaches_docx() {
    // The reverse conversion in #7277: ODT in, DOCX out keeps w:suppressLineNumbers on the
    // paragraph or its style. Checked here at the model level (the DOCX writer already writes it).
    let d = import(&odt(r#"text:number-lines="false""#, "")).unwrap();
    assert!(excluded(&d, "Auto"));
    let _ = export(&d).unwrap();
}
