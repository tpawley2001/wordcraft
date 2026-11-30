//! RTF section vertical alignment: Word reads `\vertal` as bottom alignment, and `\vertalb` alone as
//! no alignment (the text stays at the top); `\vertal\vertalb` is bottom (Word-measured). Bottom is
//! written as `\vertal\vertalb`.

use wordcraft_doc::Document;
use wordcraft_doc::section::PageVAlign;
use wordcraft_formats::rtf::{export, import};

fn doc(section_words: &str) -> Document {
    let rtf = format!("{{\\rtf1\\ansi\\deff0{{\\fonttbl{{\\f0 Courier New;}}}}\\sectd{section_words}\\pard\\plain\\f0 a\\par}}");
    import(rtf.as_bytes()).expect("imports")
}

#[test]
fn vertal_is_bottom_and_vertalb_alone_is_not() {
    for (words, want) in [
        ("\\vertal", PageVAlign::Bottom),
        ("\\vertal\\vertalb", PageVAlign::Bottom),
        ("\\vertalb", PageVAlign::Top),
        ("\\vertalt", PageVAlign::Top),
        ("\\vertalc", PageVAlign::Center),
        ("\\vertalj", PageVAlign::Justify),
    ] {
        assert_eq!(doc(words).last_section.valign, want, "{words}");
    }
}

#[test]
fn bottom_is_written_so_word_reads_it() {
    let out = export(&doc("\\vertal"));
    assert!(out.contains("\\vertal\\vertalb"), "{out}");
    assert_eq!(import(out.as_bytes()).expect("re-imports").last_section.valign, PageVAlign::Bottom);
}

#[test]
fn other_alignments_round_trip() {
    for (words, want) in [("\\vertalc", PageVAlign::Center), ("\\vertalj", PageVAlign::Justify)] {
        let out = export(&doc(words));
        assert!(out.contains(words), "{words}: {out}");
        assert!(!out.contains("\\vertal\\"), "{words}: no bottom word in {out}");
        assert_eq!(import(out.as_bytes()).expect("re-imports").last_section.valign, want, "{words}");
    }
}
