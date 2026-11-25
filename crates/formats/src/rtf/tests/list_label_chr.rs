//! A list level's own label formatting in the RTF list table (RTF 1.9.1 "List table": character
//! formatting words directly in a `\listlevel` group apply to that level's number text only):
//! bold (`\b`, `\b0`), italic (`\i`, `\i0`) and the label font (`\fN`), read and written, next to the
//! size, colour and underline already kept (upstream issue #7413).

use super::*;
use wordcraft_doc::numbering::Counters;

const FONTS: &str = "{\\fonttbl{\\f0\\froman Times New Roman;}{\\f1\\fswiss Arial;}{\\f2\\fmodern Courier New;}}";

/// A one-item numbered list whose level 0 carries `words` after its level text.
fn list_rtf(words: &str) -> String {
    format!(
        "{{\\rtf1\\ansi\\deff0{FONTS}\
{{\\*\\listtable{{\\list\\listtemplateid1{{\\listlevel\\levelnfc0\\levelstartat1\\levelfollow0{{\\leveltext\\'02\\'00.;}}{{\\levelnumbers\\'01;}}{words}\\fi-360\\li720}}\\listid5}}}}\
{{\\*\\listoverridetable{{\\listoverride\\listid5\\listoverridecount0\\ls1}}}}\n\
\\pard\\plain\\ls1\\ilvl0\\f0\\fs24 Item\\par}}"
    )
}

/// The first list paragraph's level formatting (its label's character properties) and the item text's
/// first run formatting.
fn level_chr(doc: &Document) -> wordcraft_doc::props::CharProps {
    let n = doc_paras(doc).into_iter().find_map(|p| p.props.numbering.filter(|n| n.num != 0)).expect("a list paragraph");
    let (_, level) = Counters::default().next_label(&doc.numbering, n.num, n.level).expect("a label");
    level.chr.clone()
}

/// The `\listlevel` group of the first level in `rtf`, up to its `\fi`.
fn first_listlevel(rtf: &str) -> &str {
    let at = rtf.find("\\listlevel").expect("a list table");
    let rest = &rtf[at..];
    &rest[..rest.find("\\fi").unwrap_or(rest.len())]
}

#[test]
fn bold_italic_and_font_in_a_listlevel_are_the_labels() {
    let doc = import(list_rtf("\\b\\i\\f1\\fs32").as_bytes()).unwrap();
    let chr = level_chr(&doc);
    assert_eq!(chr.bold, Some(true));
    assert_eq!(chr.italic, Some(true));
    assert_eq!(chr.font.as_deref(), Some("Arial"));
    assert_eq!(chr.size, Some(16.0));
    // The item text keeps its own formatting.
    let para = doc_paras(&doc).into_iter().find(|p| p.props.numbering.is_some()).unwrap();
    assert_eq!(para.plain_text(), "Item");
    assert!(para.run_ranges().all(|(_, c)| c.bold != Some(true) && c.italic != Some(true)), "item text must not turn bold or italic");
}

#[test]
fn b0_and_i0_in_a_listlevel_switch_them_off() {
    let chr = level_chr(&import(list_rtf("\\b0\\i0").as_bytes()).unwrap());
    assert_eq!(chr.bold, Some(false));
    assert_eq!(chr.italic, Some(false));
}

#[test]
fn a_plain_listlevel_says_nothing_about_bold_italic_or_font() {
    let chr = level_chr(&import(list_rtf("").as_bytes()).unwrap());
    assert_eq!(chr.bold, None);
    assert_eq!(chr.italic, None);
    assert_eq!(chr.font, None);
}

/// A document with a one-item numbered list whose every level's label is set by `f`.
fn doc_with_label(f: impl Fn(&mut wordcraft_doc::props::CharProps)) -> Document {
    let mut doc = import(list_rtf("").as_bytes()).unwrap();
    for a in &mut std::sync::Arc::make_mut(&mut doc.numbering).abstracts {
        for l in &mut a.levels {
            f(&mut l.chr);
        }
    }
    doc
}

#[test]
fn export_writes_the_labels_bold_italic_and_font_and_they_round_trip() {
    let doc = doc_with_label(|c| {
        c.bold = Some(true);
        c.italic = Some(true);
        c.font = Some("Courier New".into());
        c.size = Some(9.0);
    });
    let rtf = export(&doc);
    let level = first_listlevel(&rtf);
    assert!(level.contains("\\b") && !level.contains("\\b0"), "{level}");
    assert!(level.contains("\\i") && !level.contains("\\i0"), "{level}");
    assert!(level.contains("\\fs18"), "{level}");
    // The label's \fN names Courier New in the exported font table.
    let n: String = level
        .match_indices("\\f")
        .filter_map(|(i, _)| {
            let digits: String = level[i + 2..].chars().take_while(char::is_ascii_digit).collect();
            (!digits.is_empty()).then_some(digits)
        })
        .next()
        .expect("a \\fN word in the list level");
    assert!(rtf.contains(&format!("{{\\f{n}")) && rtf[rtf.find(&format!("{{\\f{n}")).unwrap()..].split(';').next().unwrap().contains("Courier New"), "\\f{n} is not Courier New: {rtf}");

    let back = level_chr(&import(rtf.as_bytes()).unwrap());
    assert_eq!(back.bold, Some(true));
    assert_eq!(back.italic, Some(true));
    assert_eq!(back.font.as_deref(), Some("Courier New"));
    assert_eq!(back.size, Some(9.0));
}

#[test]
fn export_writes_no_bold_italic_or_font_for_a_plain_label() {
    let rtf = export(&doc_with_label(|c| {
        c.bold = None;
        c.italic = None;
        c.font = None;
    }));
    let level = first_listlevel(&rtf);
    assert!(!level.contains("\\b\\") && !level.contains("\\b ") && !level.contains("\\b0"), "{level}");
    assert!(!level.contains("\\i\\") && !level.contains("\\i ") && !level.contains("\\i0"), "{level}");
    let has_font = level.match_indices("\\f").any(|(i, _)| level[i + 2..].starts_with(|c: char| c.is_ascii_digit()));
    assert!(!has_font, "{level}");
}
