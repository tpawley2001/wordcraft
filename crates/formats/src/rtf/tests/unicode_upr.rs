//! RTF 1.9.1 "Unicode RTF": `{\upr{ANSI}{\*\ud{Unicode}}}` stores the same content twice; a reader
//! that knows `\ud` reads only the Unicode group (from storytold/wordcraft#4798).

use super::*;
use wordcraft_doc::Document;

fn open(head: &str, body: &str) -> Document {
    import(format!(r"{{\rtf1\ansi\deff0{{\fonttbl{{\f0 Times New Roman;}}}}{head}\pard {body}\par}}").as_bytes()).unwrap()
}

fn text(d: &Document) -> String {
    d.body.iter().filter_map(|b| b.as_para()).map(|p| p.text.clone()).collect::<Vec<_>>().join("\n")
}

#[test]
fn upr_text_reads_the_unicode_group() {
    assert_eq!(text(&open("", r"A {\upr{G}{\*\ud{\u915?}}} B")), "A \u{393} B");
    assert_eq!(text(&open("", r"{\upr{??}{\*\ud{\u20013?\u25991?}}}")), "\u{4e2d}\u{6587}");
}

#[test]
fn upr_unicode_group_keeps_its_formatting() {
    let d = open("", r"x{\upr{\b G}{\*\ud{\b\u915?}}}");
    assert_eq!(text(&d), "x\u{393}");
    let p = d.body.iter().find_map(|b| b.as_para()).unwrap();
    // "x" is one byte: the run that covers byte 1 holds the gamma.
    let mut at = 0;
    let gamma = p.runs.iter().find(|r| {
        at += r.len;
        at > 1
    });
    assert_eq!(gamma.map(|r| r.props.bold), Some(Some(true)), "{:?}", p.runs);
}

#[test]
fn upr_uc_scope_stays_in_the_group() {
    assert_eq!(text(&open("", r"{\upr{Gx}{\*\ud\uc0{\u915 x}}}y\u916?")), "\u{393}xy\u{394}");
}

#[test]
fn upr_info_title_and_author_read_the_unicode_group() {
    let d = open(
        r"{\info{\upr{\title ??}{\*\ud{\title \u20013?\u25991?}}}{\upr{\author Axel D?fler}{\*\ud\uc0{\author Axel D\u246 fler}}}}",
        "x",
    );
    assert_eq!(d.core.title, "\u{4e2d}\u{6587}");
    assert_eq!(d.core.creator, "Axel D\u{f6}fler");
}

#[test]
fn upr_without_a_complete_unicode_group_keeps_the_ansi_text() {
    assert_eq!(text(&open("", r"A {\upr{G}} B")), "A G B");
    // The file ends inside the Unicode group: nothing panics, the ANSI copy survives.
    let d = import(br"{\rtf1\ansi\pard A {\upr{G}{\*\ud{\u915?").unwrap();
    assert!(text(&d).contains('A'), "{}", text(&d));
}

#[test]
fn upr_stylesheet_names_read_the_unicode_group() {
    let d = open(r"{\upr{\stylesheet{\s1 ??;}}{\*\ud{\stylesheet{\s1 \u35211?\u20986?;}}}}", r"\s1 x");
    let p = d.body.iter().find_map(|b| b.as_para()).unwrap();
    let id = p.props.style.clone().expect("paragraph keeps style 1");
    assert_eq!(d.styles.get(&id).map(|s| s.name.as_str()), Some("\u{898b}\u{51fa}"));
}
