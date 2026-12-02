//! Style references Word repairs on open (measured in Microsoft 365 Word): a `w:basedOn` loop is cut
//! at one link chosen by the order of styles.xml, and a run's `w:rStyle` that names a paragraph
//! style is ignored.
use super::fixtures::docx;
use wordcraft_doc::Document;

const W: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;

fn read(body: &str, styles: &str) -> Document {
    let part = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles {W}><w:docDefaults><w:rPrDefault><w:rPr><w:sz w:val="24"/></w:rPr></w:rPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>{styles}</w:styles>"#
    );
    wordcraft_docx::read(&docx(body, &[("rId1", "styles", "styles.xml")], &[("word/styles.xml", &part)])).unwrap()
}

fn style(id: &str, based: &str, ppr: &str, rpr: &str) -> String {
    format!(
        r#"<w:style w:type="paragraph" w:styleId="{id}"><w:name w:val="{id}"/><w:basedOn w:val="{based}"/><w:pPr>{ppr}</w:pPr><w:rPr>{rpr}</w:rPr></w:style>"#
    )
}

const IND: &str = r#"<w:ind w:left="720"/>"#;
const BIG: &str = r#"<w:sz w:val="40"/>"#;
const BEFORE: &str = r#"<w:spacing w:before="480"/>"#;

fn para(text: &str, style: &str) -> String {
    format!(r#"<w:p><w:pPr><w:pStyle w:val="{style}"/></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#)
}

/// (left indent, font size, space before) of style `id`, through the whole style sheet.
fn looks(d: &Document, id: &str) -> (f32, f32, f32) {
    let p = d.body.iter().filter_map(|b| b.as_para()).find(|p| p.props.style.as_deref() == Some(id)).expect("paragraph");
    let r = d.styles.resolve_para(&p.props);
    let c = d.styles.resolve_char(p.props.style.as_deref(), &p.runs[0].props);
    (r.indent_left, c.size, r.space_before)
}

fn based_on(d: &Document, id: &str) -> Option<String> {
    d.styles.get(id).unwrap().based_on.clone()
}

#[test]
fn a_two_style_loop_cuts_the_first_listed_styles_link() {
    let d = read(&[para("A", "A"), para("B", "B")].concat(), &[style("A", "B", IND, ""), style("B", "A", "", BIG)].concat());
    assert_eq!(based_on(&d, "A"), None, "A is listed first: its basedOn is cut");
    assert_eq!(based_on(&d, "B").as_deref(), Some("A"));
    assert_eq!(looks(&d, "A"), (36.0, 12.0, 0.0));
    assert_eq!(looks(&d, "B"), (36.0, 20.0, 0.0));
}

#[test]
fn a_two_style_loop_listed_the_other_way_round() {
    let d = read(&[para("A", "A"), para("B", "B")].concat(), &[style("B", "A", "", BIG), style("A", "B", IND, "")].concat());
    assert_eq!(based_on(&d, "B"), None, "B is listed first: its basedOn is cut");
    assert_eq!(based_on(&d, "A").as_deref(), Some("B"));
    assert_eq!(looks(&d, "A"), (36.0, 20.0, 0.0));
    assert_eq!(looks(&d, "B"), (0.0, 20.0, 0.0));
}

#[test]
fn a_three_style_loop_cuts_the_link_into_the_style_that_closes_it() {
    let styles = [style("A", "B", IND, ""), style("B", "C", "", BIG), style("C", "A", BEFORE, "")].concat();
    let d = read(&[para("A", "A"), para("B", "B"), para("C", "C")].concat(), &styles);
    assert_eq!(based_on(&d, "A").as_deref(), Some("B"));
    assert_eq!(based_on(&d, "B"), None, "the walk A -> B -> C meets A again: B's link to C is cut");
    assert_eq!(based_on(&d, "C").as_deref(), Some("A"));
    assert_eq!(looks(&d, "A"), (36.0, 20.0, 0.0));
    assert_eq!(looks(&d, "B"), (0.0, 20.0, 0.0));
    assert_eq!(looks(&d, "C"), (36.0, 20.0, 24.0));
}

#[test]
fn a_style_based_on_itself_keeps_its_own_formatting() {
    let d = read(&para("A", "A"), &style("A", "A", IND, BIG));
    assert_eq!(based_on(&d, "A"), None);
    assert_eq!(looks(&d, "A"), (36.0, 20.0, 0.0));
}

#[test]
fn a_chain_without_a_loop_is_unchanged() {
    let d = read(&para("C", "C"), &[style("A", "Normal", IND, ""), style("B", "A", "", BIG), style("C", "B", BEFORE, "")].concat());
    assert_eq!(based_on(&d, "C").as_deref(), Some("B"));
    assert_eq!(based_on(&d, "B").as_deref(), Some("A"));
    assert_eq!(looks(&d, "C"), (36.0, 20.0, 24.0));
}

fn run_size(rstyle_styles: &str) -> (f32, Document) {
    let body = r#"<w:p><w:r><w:rPr><w:rStyle w:val="Wide"/></w:rPr><w:t>Styled</w:t></w:r></w:p>"#;
    let d = read(body, rstyle_styles);
    let p = d.body.iter().filter_map(|b| b.as_para()).next().unwrap();
    (d.styles.resolve_char(p.props.style.as_deref(), &p.runs[0].props).size, d)
}

const WIDE: &str = r#"<w:style w:type="paragraph" w:styleId="Wide"><w:name w:val="Wide"/><w:pPr><w:ind w:left="1440"/></w:pPr><w:rPr><w:sz w:val="40"/></w:rPr></w:style>"#;

#[test]
fn a_run_style_naming_a_paragraph_style_is_ignored() {
    let (size, d) = run_size(WIDE);
    assert_eq!(size, 12.0, "Word ignores rStyle that names a paragraph style");
    let bytes = wordcraft_docx::write(&d).unwrap();
    let again = wordcraft_docx::read(&bytes).unwrap();
    let p = again.body.iter().filter_map(|b| b.as_para()).next().unwrap();
    assert_eq!(p.runs[0].props.style.as_deref(), Some("Wide"), "the run keeps its rStyle on save");
}

#[test]
fn a_run_style_naming_a_linked_paragraph_style_is_ignored() {
    let linked = r#"<w:style w:type="paragraph" w:styleId="Wide"><w:name w:val="Wide"/><w:link w:val="WideChar"/><w:pPr><w:ind w:left="1440"/></w:pPr><w:rPr><w:sz w:val="40"/></w:rPr></w:style><w:style w:type="character" w:styleId="WideChar"><w:name w:val="Wide Char"/><w:link w:val="Wide"/><w:rPr><w:sz w:val="40"/></w:rPr></w:style>"#;
    assert_eq!(run_size(linked).0, 12.0);
}

#[test]
fn a_run_style_naming_a_character_style_still_applies() {
    let ch = r#"<w:style w:type="character" w:styleId="Wide"><w:name w:val="Wide"/><w:rPr><w:sz w:val="40"/></w:rPr></w:style>"#;
    assert_eq!(run_size(ch).0, 20.0);
}
