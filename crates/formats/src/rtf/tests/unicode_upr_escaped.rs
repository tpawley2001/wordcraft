//! The `\upr` cases written as Word writes them, each character a signed decimal `\u` word
//! and a `?`: the Unicode group's text, title, author and style names are read, not the ANSI copies.

use super::*;
use wordcraft_doc::Document;

fn open(head: &str, body: &str) -> Document {
    import(format!(r"{{\rtf1\ansi\deff0{{\fonttbl{{\f0 Times New Roman;}}}}{head}\pard {body}\par}}").as_bytes()).unwrap()
}

/// Each character as Word writes it in a `\\ud` group: a signed 16-bit `\\u` and a `?` fallback.
fn esc(s: &str) -> String {
    s.chars().map(|c| format!("{}u{}?", '\\', c as u32 as u16 as i16)).collect()
}

fn text(d: &Document) -> String {
    d.body.iter().filter_map(|b| b.as_para()).map(|p| p.text.clone()).collect::<Vec<_>>().join("\n")
}

#[test]
fn upr_chinese_text_reads_the_unicode_group() {
    assert_eq!(text(&open("", &format!(r"{{\upr{{??}}{{\*\ud{{{}}}}}}}", esc("\u{4e2d}\u{6587}")))), "\u{4e2d}\u{6587}");
}

#[test]
fn upr_info_title_reads_the_unicode_group() {
    let d = open(
        &format!(r"{{\info{{\upr{{\title ??}}{{\*\ud{{\title {}}}}}}}{{\upr{{\author Axel D?fler}}{{\*\ud\uc0{{\author Axel D\u246 fler}}}}}}}}", esc("\u{4e2d}\u{6587}")),
        "x",
    );
    assert_eq!(d.core.title, "\u{4e2d}\u{6587}");
    assert_eq!(d.core.creator, "Axel D\u{f6}fler");
    assert_eq!(text(&d), "x", "nothing from the information group reaches the body");
}

#[test]
fn upr_stylesheet_name_reads_the_unicode_group() {
    let d = open(&format!(r"{{\upr{{\stylesheet{{\s1 ??;}}}}{{\*\ud{{\stylesheet{{\s1 {};}}}}}}}}", esc("\u{898b}\u{51fa}")), r"\s1 x");
    let p = d.body.iter().find_map(|b| b.as_para()).unwrap();
    let id = p.props.style.clone().expect("paragraph keeps style 1");
    assert_eq!(d.styles.get(&id).map(|s| s.name.as_str()), Some("\u{898b}\u{51fa}"));
}

#[test]
fn upr_pairs_nested_in_the_unicode_group_read_once() {
    // A pair inside the selected group picks its own Unicode copy; no text is doubled.
    assert_eq!(text(&open("", r"{\upr{A?}{\*\ud{A{\upr{?}{\*\ud{\u915?}}}}}}")), "A\u{393}");
}

#[test]
fn upr_in_an_ignored_destination_stays_ignored() {
    assert_eq!(text(&open("", r"A{\*\unknown{\upr{B}{\*\ud{C}}}}D")), "AD");
}
