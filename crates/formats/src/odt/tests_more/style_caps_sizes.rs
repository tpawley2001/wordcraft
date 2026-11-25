//! Named (common) paragraph styles keep their drop cap (ODF 1.3 §17.9 `style:drop-cap` in a
//! `style:style` of `office:styles`, #7499), and `style:font-size-rel` (§20.286: a length added
//! to the inherited font size) gives its size in named paragraph and character styles and in
//! automatic styles (#7484).

use crate::odt::tests::{NS_T, package};
use crate::odt::{export, import};
use wordcraft_doc::Document;

const CAP: &str = r#"<style:style style:name="Cap" style:display-name="Cap" style:family="paragraph"><style:paragraph-properties><style:drop-cap style:lines="3" style:length="1" style:distance="10pt"/></style:paragraph-properties></style:style>"#;

fn open(styles: &str, auto: &str, body: &str) -> Document {
    let styles = format!(r#"<office:document-styles {NS_T}><office:styles>{styles}</office:styles></office:document-styles>"#);
    let content = format!(
        r#"<office:document-content {NS_T}><office:automatic-styles>{auto}</office:automatic-styles><office:body><office:text>{body}</office:text></office:body></office:document-content>"#
    );
    import(&package(&content, Some(&styles))).unwrap()
}

fn round(v: f32) -> f32 {
    (v * 100.0).round() / 100.0
}

#[test]
fn a_named_style_drop_cap_opens() {
    let d = open(CAP, "", r#"<text:p text:style-name="Cap">Once upon a time there was a long paragraph.</text:p><text:p>Plain.</text:p>"#);
    let p = d.body[0].as_para().unwrap();
    let r = d.styles.resolve_para(&p.props);
    assert_eq!((r.drop_cap, round(r.drop_cap_distance)), (3, 10.0), "{:?}", p.props);
    let plain = d.styles.resolve_para(&d.body[1].as_para().unwrap().props);
    assert!(plain.drop_cap <= 1, "{plain:?}");
}

#[test]
fn a_named_style_drop_cap_matches_the_automatic_one() {
    // The same declaration in an automatic style already worked: both open alike.
    let auto = CAP.replace(r#"style:name="Cap" style:display-name="Cap""#, r#"style:name="P1""#);
    let a = open("", &auto, r#"<text:p text:style-name="P1">Once upon a time there was a long paragraph.</text:p>"#);
    let n = open(CAP, "", r#"<text:p text:style-name="Cap">Once upon a time there was a long paragraph.</text:p>"#);
    let ra = a.styles.resolve_para(&a.body[0].as_para().unwrap().props);
    let rn = n.styles.resolve_para(&n.body[0].as_para().unwrap().props);
    assert_eq!((ra.drop_cap, round(ra.drop_cap_distance)), (rn.drop_cap, round(rn.drop_cap_distance)));
}

#[test]
fn a_named_style_drop_cap_survives_odt_save() {
    let d = open(CAP, "", r#"<text:p text:style-name="Cap">Once upon a time there was a long paragraph.</text:p>"#);
    let again = import(&export(&d).unwrap()).unwrap();
    let r = again.styles.resolve_para(&again.body[0].as_para().unwrap().props);
    assert_eq!((r.drop_cap, round(r.drop_cap_distance)), (3, 10.0));
}

/// Each paragraph's first run's resolved size, points.
fn sizes(d: &Document) -> Vec<f32> {
    d.body
        .iter()
        .filter_map(|b| b.as_para())
        .map(|p| {
            let run = p.runs.first().expect("a run");
            round(d.styles.resolve_char(p.props.style.as_deref(), &run.props).size)
        })
        .collect()
}

const BASE: &str = r#"<style:style style:name="Base" style:family="paragraph"><style:text-properties fo:font-size="12pt"/></style:style>"#;

#[test]
fn relative_sizes_in_named_paragraph_styles() {
    let styles = format!(
        r#"{BASE}<style:style style:name="Bigger" style:family="paragraph" style:parent-style-name="Base"><style:text-properties style:font-size-rel="6pt"/></style:style><style:style style:name="Smaller" style:family="paragraph" style:parent-style-name="Base"><style:text-properties style:font-size-rel="-3pt"/></style:style><style:style style:name="Abs" style:family="paragraph" style:parent-style-name="Base"><style:text-properties fo:font-size="18pt"/></style:style>"#
    );
    let d = open(
        &styles,
        "",
        r#"<text:p text:style-name="Bigger">a</text:p><text:p text:style-name="Smaller">b</text:p><text:p text:style-name="Abs">c</text:p><text:p text:style-name="Base">d</text:p>"#,
    );
    assert_eq!(sizes(&d), [18.0, 9.0, 18.0, 12.0]);
}

#[test]
fn relative_sizes_in_named_character_styles() {
    let styles = format!(
        r#"{BASE}<style:style style:name="Base_20_Char" style:display-name="Base Char" style:family="text"><style:text-properties fo:font-size="12pt"/></style:style><style:style style:name="Big_20_Char" style:display-name="Big Char" style:family="text" style:parent-style-name="Base_20_Char"><style:text-properties style:font-size-rel="6pt"/></style:style><style:style style:name="Small_20_Char" style:display-name="Small Char" style:family="text" style:parent-style-name="Base_20_Char"><style:text-properties style:font-size-rel="-3pt"/></style:style>"#
    );
    let d = open(
        &styles,
        "",
        r#"<text:p text:style-name="Base"><text:span text:style-name="Big_20_Char">big</text:span></text:p><text:p text:style-name="Base"><text:span text:style-name="Small_20_Char">small</text:span></text:p>"#,
    );
    assert_eq!(sizes(&d), [18.0, 9.0]);
}

#[test]
fn relative_size_in_an_automatic_style_and_hostile_values() {
    let auto = r#"<style:style style:name="P1" style:family="paragraph" style:parent-style-name="Base"><style:text-properties style:font-size-rel="2pt"/></style:style><style:style style:name="P2" style:family="paragraph" style:parent-style-name="Base"><style:text-properties style:font-size-rel="-100pt"/></style:style><style:style style:name="P3" style:family="paragraph" style:parent-style-name="Base"><style:text-properties style:font-size-rel="1e30pt"/></style:style><style:style style:name="P4" style:family="paragraph" style:parent-style-name="Base"><style:text-properties style:font-size-rel="abc"/></style:style>"#;
    let d = open(
        BASE,
        auto,
        r#"<text:p text:style-name="P1">a</text:p><text:p text:style-name="P2">b</text:p><text:p text:style-name="P3">c</text:p><text:p text:style-name="P4">d</text:p>"#,
    );
    // 12 + 2; a result below 1 pt is 1 pt; above 1638 pt is 1638 pt; unparsable is ignored.
    assert_eq!(sizes(&d), [14.0, 1.0, 1638.0, 12.0]);
}
