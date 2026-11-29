//! The stylesheet entry that becomes the Normal style gives that style its character formatting,
//! as Word keeps it (Microsoft 365 Word: the default footnote separator is one line of the Normal
//! entry's font size), while text in Normal still shows only what its own words say (Word draws
//! `\pard\plain\s0 Body.` in the RTF defaults, Times New Roman 12 pt, whatever the entry says).

use super::*;
use wordcraft_doc::Document;

const HEAD: &str = r"{\rtf1\ansi\deff0{\fonttbl{\f0\froman Times New Roman;}{\f1\fswiss Arial;}}";

fn open(sheet: &str, body: &str) -> Document {
    import(format!("{HEAD}{sheet}{body}}}").as_bytes()).unwrap()
}

const SHEET: &str = r"{\stylesheet{\s0\f1\fs20\b Normal;}{\s1\f1\fs28\i\sb240 Heading X;}}";

/// (font, size, bold) of the first run of each body paragraph, as it resolves.
fn looks(d: &Document) -> Vec<(String, f32, bool)> {
    d.body
        .iter()
        .filter_map(|b| match &**b {
            wordcraft_doc::Block::Para(p) => {
                let run = p.runs.first().map(|r| r.props.clone()).unwrap_or_default();
                let c = d.styles.resolve_char(p.props.style.as_deref(), &run);
                Some((c.font.clone(), c.size, c.bold))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn normal_entry_size_font_and_bold_reach_the_normal_style() {
    let d = open(SHEET, r"\pard\plain\s0 Body.\par\pard\plain\s1 Head.\par");
    let normal = d.styles.get("Normal").expect("Normal style");
    assert_eq!(normal.chr.size, Some(10.0), "Normal's \\fs20");
    assert_eq!(normal.chr.font.as_deref(), Some("Arial"), "Normal's \\f1");
    assert_eq!(normal.chr.bold, Some(true), "Normal's \\b");
}

#[test]
fn text_in_normal_still_shows_as_its_own_words_say() {
    for body in [r"\pard\plain\s0 Body.\par\pard\plain\s1 Head.\par", r"\pard\s0 Body.\par\pard\s1 Head.\par"] {
        let d = open(SHEET, body);
        for (font, size, bold) in looks(&d) {
            assert_eq!((font.as_str(), size, bold), ("Times New Roman", 12.0, false), "{body}: Word draws TNR 12 regular");
        }
    }
    // The Normal entry with no \s0.
    let d = open(r"{\stylesheet{\f1\fs20\b Normal;}}", r"\pard\plain Body.\par");
    assert_eq!(looks(&d), vec![("Times New Roman".to_string(), 12.0, false)]);
    assert_eq!(d.styles.get("Normal").and_then(|s| s.chr.size), Some(10.0));
}

#[test]
fn normal_without_size_keeps_the_defaults() {
    let d = open(r"{\stylesheet{\s0 Normal;}}", r"\pard\plain Body.\par");
    assert_eq!(d.styles.get("Normal").and_then(|s| s.chr.size), None);
    assert_eq!(looks(&d), vec![("Times New Roman".to_string(), 12.0, false)]);
}
