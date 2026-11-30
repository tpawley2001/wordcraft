//! TOC field switches as Microsoft 365 Word applies them (ECMA-376 §17.16.5.68; Word departs from
//! the standard here): `\p` uses only its first character as the separator before the page number,
//! a `\f` that comes after `\l` lists TC entries of every level while `\l` after `\f` limits them,
//! and `\l` without `\f` still lists TC entries. Measured in Word 16.0 (en-US), 2026-11-29: a body
//! with one TOC field Word rebuilt on open, then TC fields `TC "Alpha" \l 1`, `TC "Beta" \l 2`,
//! `TC "Gamma" \l 3`, `TC "Delta" \f C \l 1`.

use serde_json::json;
use wordcraft_doc::Document;

use crate::Session;

/// A body of the TOC field `toc` then four paragraphs with the measured TC fields, the table
/// rebuilt; returns the TOC entry paragraphs as (style, text).
fn built(toc: &str) -> Vec<(String, String)> {
    let mut s = Session::new(Document::from_text("Top"));
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("text.insert", &json!({"text": "\n"})).unwrap();
    s.run("insert.field", &json!({"instr": toc, "result": "OLD"})).unwrap();
    for (text, tc) in [
        ("Body one", r#"TC "Alpha" \l 1"#),
        ("Body two", r#"TC "Beta" \l 2"#),
        ("Body three", r#"TC "Gamma" \l 3"#),
        ("Body four", r#"TC "Delta" \f C \l 1"#),
    ] {
        s.run("text.insert", &json!({"text": format!("\n{text}")})).unwrap();
        s.run("insert.field", &json!({"instr": tc})).unwrap();
    }
    s.run("caret.docStart", &json!({})).unwrap();
    s.run("references.updateToc", &json!({})).unwrap();
    s.doc
        .body
        .iter()
        .filter_map(|b| b.as_para())
        .filter_map(|p| {
            let st = p.props.style.clone()?;
            (st.starts_with("TOC") && st != "TOCHeading").then(|| (st, p.plain_text().trim_end().to_string()))
        })
        .collect()
}

/// (style, entry text) pairs without the page number part: the text up to the separator.
fn names(entries: &[(String, String)]) -> Vec<(String, String)> {
    entries.iter().map(|(st, t)| (st.clone(), t.split(['\t', '-', 'x']).next().unwrap_or("").to_string())).collect()
}

fn want(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

const ALL: &[(&str, &str)] = &[("TOC1", "Alpha"), ("TOC2", "Beta"), ("TOC3", "Gamma"), ("TOC1", "Delta")];
const LEVEL1: &[(&str, &str)] = &[("TOC1", "Alpha"), ("TOC1", "Delta")];

#[test]
fn f_lists_every_tc_entry() {
    assert_eq!(names(&built(r"TOC \f")), want(ALL));
}

#[test]
fn f_after_l_lists_every_level() {
    assert_eq!(names(&built(r#"TOC \l "1-1" \f"#)), want(ALL), "\\f after \\l");
    assert_eq!(names(&built(r#"TOC \l "1-1" \f C"#)), want(ALL), "\\f C after \\l");
}

#[test]
fn l_after_f_limits_the_levels() {
    assert_eq!(names(&built(r#"TOC \f \l "1-1""#)), want(LEVEL1), "\\l after \\f");
    assert_eq!(names(&built(r#"TOC \f C \l "1-1""#)), want(LEVEL1), "\\l after \\f C");
}

#[test]
fn l_without_f_lists_tc_entries() {
    assert_eq!(names(&built(r#"TOC \l "1-2""#)), want(&[("TOC1", "Alpha"), ("TOC2", "Beta"), ("TOC1", "Delta")]));
}

/// The entry is `name`, the one separator character, then the page number (digits only).
fn assert_separated(entries: &[(String, String)], sep: char) {
    assert_eq!(entries.len(), 4, "{entries:?}");
    for ((_, text), name) in entries.iter().zip(["Alpha", "Beta", "Gamma", "Delta"]) {
        let rest = text.strip_prefix(name).unwrap_or_else(|| panic!("{text:?} starts with {name}"));
        let mut chars = rest.chars();
        assert_eq!(chars.next(), Some(sep), "{text:?}: one separator character");
        let page: String = chars.collect();
        assert!(!page.is_empty() && page.chars().all(|c| c.is_ascii_digit()), "{text:?}: page number right after the separator");
    }
}

#[test]
fn p_uses_only_its_first_character() {
    assert_separated(&built(r#"TOC \f \p "--""#), '-');
    assert_separated(&built(r#"TOC \f \p "xy""#), 'x');
}

#[test]
fn page_only_update_keeps_the_one_character_separator() {
    let mut s = Session::new(Document::from_text("Top"));
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("text.insert", &json!({"text": "\n"})).unwrap();
    s.run("insert.field", &json!({"instr": r#"TOC \f \p "--""#, "result": "OLD"})).unwrap();
    s.run("text.insert", &json!({"text": "\nBody one"})).unwrap();
    s.run("insert.field", &json!({"instr": r#"TC "Alpha" \l 1"#})).unwrap();
    s.run("caret.docStart", &json!({})).unwrap();
    s.run("references.updateToc", &json!({})).unwrap();
    s.run("references.updateToc", &json!({"pageNumbersOnly": true})).unwrap();
    let texts: Vec<String> = s.doc.body.iter().filter_map(|b| b.as_para()).filter(|p| p.props.style.as_deref() == Some("TOC1")).map(|p| p.plain_text().trim_end().to_string()).collect();
    assert_eq!(texts.len(), 1, "{texts:?}");
    let rest = texts[0].strip_prefix("Alpha-").unwrap_or_else(|| panic!("{:?}", texts[0]));
    assert!(!rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()), "{:?}", texts[0]);
}
