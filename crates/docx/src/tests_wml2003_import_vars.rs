//! Synthetic fixtures authored here; no external document content.
use super::convert;
use crate::xml::{self, El};
fn parsed(body: &str) -> El {
    let input = format!(r#"<q:docPr xmlns:q="{}" xmlns:f="urn:foreign">{body}</q:docPr>"#, crate::flat::W2003_NS);
    let old = xml::parse_ns(input.as_bytes(), &[("w", crate::flat::W2003_NS)]).unwrap();
    let modern = El { name: "w:settings".into(), attrs: xml::body_ns(), kids: convert(Some(&old)) };
    xml::parse(modern.to_xml().as_bytes()).unwrap()
}
#[test]
fn variable_values_are_decoded_once_and_kept_in_order() {
    let r = parsed(r#"<q:docVars><q:docVar q:name="A&amp;&quot;" q:val="&lt;one&gt; &amp; café"/><q:docVar q:name="empty" q:val=""/></q:docVars>"#);
    let vs = r.child("w:docVars").expect("variables");
    let got: Vec<_> = vs.children("w:docVar").map(|v| (v.attr("w:name").unwrap(), v.attr("w:val").unwrap())).collect();
    assert_eq!(got, vec![(r#"A&""#, "<one> & café"), ("empty", "")]);
}
#[test]
fn unnamed_and_foreign_variables_do_not_leak() {
    let r = parsed(
        r#"<q:docVars><f:docVar q:name="foreign" q:val="no"/><q:docVar q:val="unnamed"/><q:docVar q:name="" q:val="empty name"/><q:docVar q:name="valid"/></q:docVars>"#,
    );
    let vs = r.child("w:docVars").expect("variables");
    let vars: Vec<_> = vs.els().collect();
    assert_eq!(vars.len(), 1);
    assert_eq!(vars[0].attr("w:name"), Some("valid"));
    assert_eq!(vars[0].attr("w:val"), Some(""));
}

#[test]
fn absent_doc_properties_add_nothing() {
    assert!(convert(None).is_empty());
    assert!(parsed("").els().next().is_none());
}

#[test]
fn variable_limits_match_the_existing_docx_reader() {
    let many = (0..4097).map(|i| format!(r#"<q:docVar q:name="v{i}" q:val="{i}"/>"#)).collect::<String>();
    let r = parsed(&format!("<q:docVars>{many}</q:docVars>"));
    let vars: Vec<_> = r.child("w:docVars").unwrap().children("w:docVar").collect();
    assert_eq!(vars.len(), 4096);
    assert_eq!(vars.last().unwrap().attr("w:name"), Some("v4095"));
    let long_name = "N".repeat(256);
    let long_value = "V".repeat(65_281);
    let r = parsed(&format!(
        r#"<q:docVars><q:docVar q:name="{long_name}"/><q:docVar q:name="too long" q:val="{long_value}"/><q:docVar q:name="kept" q:val="yes"/></q:docVars>"#
    ));
    let vars: Vec<_> = r.child("w:docVars").unwrap().children("w:docVar").collect();
    assert_eq!(vars.len(), 1);
    assert_eq!(vars[0].attr("w:name"), Some("kept"));
}
