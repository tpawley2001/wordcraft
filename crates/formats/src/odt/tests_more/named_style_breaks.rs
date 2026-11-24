//! Keep lines together and page breaks stated by named (common) paragraph styles in styles.xml
//! (ODF 1.3 §20.243 `fo:keep-together`, §20.191 `fo:break-before`, §20.192 `fo:break-after`),
//! directly or through a paragraph's automatic style, take effect as they do from automatic
//! styles (#7478).

use crate::odt::tests::{NS_T, package};
use crate::odt::{export, import};

fn named(name: &str, para: &str) -> String {
    format!(
        r#"<style:style style:name="{name}" style:family="paragraph" style:parent-style-name="Standard"><style:paragraph-properties {para}/></style:style>"#
    )
}

fn doc(named_styles: &str, auto: &str, body: &str) -> wordcraft_doc::Document {
    let styles = format!(
        r#"<office:document-styles {NS_T}><office:styles><style:style style:name="Standard" style:family="paragraph"/>{named_styles}</office:styles></office:document-styles>"#
    );
    let content = format!(
        r#"<office:document-content {NS_T}><office:automatic-styles>{auto}</office:automatic-styles><office:body><office:text>{body}</office:text></office:body></office:document-content>"#
    );
    import(&package(&content, Some(&styles))).unwrap()
}

/// Each body paragraph's (keep lines, page break before), resolved through the style sheet.
fn resolved(d: &wordcraft_doc::Document) -> Vec<(bool, bool)> {
    d.body
        .iter()
        .filter_map(|b| b.as_para())
        .map(|p| {
            let r = d.styles.resolve_para(&p.props);
            (r.keep_lines, r.page_break_before)
        })
        .collect()
}

fn round_trip(d: &wordcraft_doc::Document) -> wordcraft_doc::Document {
    import(&export(d).unwrap()).unwrap()
}

#[test]
fn keep_together_from_a_named_style_keeps_lines() {
    let auto = concat!(
        r#"<style:style style:name="P1" style:family="paragraph" style:parent-style-name="Kept"/>"#,
        r#"<style:style style:name="P2" style:family="paragraph" style:parent-style-name="Kept"><style:paragraph-properties fo:keep-together="auto"/></style:style>"#
    );
    let d = doc(
        &named("Kept", r#"fo:keep-together="always""#),
        auto,
        r#"<text:p text:style-name="Kept">Named.</text:p><text:p text:style-name="P1">Through an automatic style.</text:p><text:p text:style-name="P2">Own statement.</text:p><text:p>Plain.</text:p>"#,
    );
    let want = [(true, false), (true, false), (false, false), (false, false)];
    assert_eq!(resolved(&d), want);
    assert_eq!(resolved(&round_trip(&d)), want);
}

#[test]
fn a_page_break_before_from_a_named_style_starts_a_page() {
    let d = doc(
        &named("Brk", r#"fo:break-before="page""#),
        "",
        r#"<text:p>One.</text:p><text:p text:style-name="Brk">Two.</text:p><text:p>Three.</text:p>"#,
    );
    let want = [(false, false), (false, true), (false, false)];
    assert_eq!(resolved(&d), want);
    assert_eq!(resolved(&round_trip(&d)), want);
}

#[test]
fn a_page_break_after_from_a_named_style_starts_the_next_paragraph_on_a_page() {
    let d = doc(
        &named("After", r#"fo:break-after="page""#),
        "",
        r#"<text:p text:style-name="After">One.</text:p><text:p>Two.</text:p><text:p>Three.</text:p>"#,
    );
    let want = [(false, false), (false, true), (false, false)];
    assert_eq!(resolved(&d), want);
    assert_eq!(resolved(&round_trip(&d)), want);
}

#[test]
fn a_page_break_after_inherited_through_an_automatic_style_counts() {
    let d = doc(
        &named("After", r#"fo:break-after="page""#),
        r#"<style:style style:name="P3" style:family="paragraph" style:parent-style-name="After"/>"#,
        r#"<text:p text:style-name="P3">One.</text:p><text:p>Two.</text:p><text:p>Three.</text:p>"#,
    );
    assert_eq!(resolved(&d), [(false, false), (false, true), (false, false)]);
}

#[test]
fn a_page_break_after_the_last_paragraph_adds_nothing() {
    let d = doc(&named("After", r#"fo:break-after="page""#), "", r#"<text:p>One.</text:p><text:p text:style-name="After">Two.</text:p>"#);
    assert_eq!(resolved(&d), [(false, false), (false, false)]);
}
