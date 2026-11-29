//! RTF import text that used to be lost: body text after a `\header` word inside a footnote or
//! comment (storytold/wordcraft#6314), digits and text after an over-long control word parameter
//! (#3942), and text after a `\u` whose fallback is a `\bin` group (#4806).

use super::*;
use wordcraft_doc::{Block, PartKind};

fn rtf_notes(d: &Document) -> (Vec<String>, Vec<String>) {
    let story = |bl: &wordcraft_doc::Blocks| {
        bl.iter().filter_map(|b| if let Block::Para(p) = &**b { Some(p.plain_text().trim().to_string()) } else { None }).collect::<Vec<_>>().join("|")
    };
    let notes = d
        .parts
        .values()
        .filter(|p| matches!(p.kind, PartKind::Footnote | PartKind::Endnote))
        .map(|p| format!("{:?}:{}", p.kind, story(&p.blocks)))
        .collect();
    let comments = d.comments.values().filter_map(|c| d.parts.get(&c.part)).map(|p| story(&p.blocks)).collect();
    (notes, comments)
}

#[test]
fn rtf_header_inside_a_note_or_comment_is_ignored() {
    // A header or footer belongs to a section, not to a note or comment: inside one it is skipped,
    // as a note inside a header is. The body keeps its text and the note or comment's reference,
    // whether the header word shares the note's group or sits in a group of its own. (`\ftnbj`
    // keeps `{\footnote}` a footnote: without a footnote position Word reads it as an endnote.)
    let cases: [(&[u8], &str, &str); 4] = [
        (br"{\rtf1\ftnbj Body{\footnote\header X}More}", "Footnote:", ""),
        (br"{\rtf1\ftnbj Body{\footnote \pard Note{\footerl X}\par}More}", "Footnote:Note", ""),
        (br"{\rtf1\ftnbj Body{\*\annotation\header X}More}", "", ""),
        (br"{\rtf1\ftnbj Body{\*\annotation \pard Remark{\headerf X}\par}More}", "", "Remark"),
    ];
    for (rtf, note, comment) in cases {
        let src = String::from_utf8_lossy(rtf);
        let d = import(rtf).unwrap();
        let body: Vec<_> = d.body.iter().filter_map(|b| b.as_para()).collect();
        assert_eq!(body.len(), 1, "{src}");
        assert_eq!(body[0].plain_text().trim(), "BodyMore", "{src}");
        let refs = body[0].objects.iter().filter(|o| matches!(o, InlineObject::NoteRef { .. } | InlineObject::CommentStart { .. })).count();
        assert_eq!(refs, 1, "{src}");
        let (notes, comments) = rtf_notes(&d);
        assert_eq!(notes, if note.is_empty() { vec![] } else { vec![note.to_string()] }, "{src}");
        assert_eq!(comments, if note.is_empty() { vec![comment.to_string()] } else { vec![] }, "{src}");
        assert!(!d.parts.values().any(|p| matches!(p.kind, PartKind::Header | PartKind::Footer)), "{src}");
        assert_eq!((d.last_section.headers, d.last_section.footers), Default::default(), "{src}");
    }
}

#[test]
fn long_numeric_parameters_dont_leak_digits_into_text() {
    // A parameter of 11+ digits used to split into a 10-digit value and
    // leftover digits imported as literal text (e.g. `99` from \li999999999999).
    for (rtf, expect) in [
        (r"{\rtf1\ansi\li999999999999 x}", "x"),
        (r"{\rtf1\ansi\sb9999999999999999 y}", "y"),
        (r"{\rtf1\ansi\li-999999999999 z}", "z"),
        (r"{\rtf1\ansi\li2147483647 w}", "w"),
        (r"{\rtf1\ansi\li9999999999 v}", "v"),
    ] {
        let f = parse(rtf.as_bytes()).unwrap();
        let all = texts(&f).join("|");
        assert!(all.contains(expect), "{all}");
        assert!(!all.contains('9'), "{all}");
    }
}

#[test]
fn bin_counts_of_any_length_consume_the_data() {
    // A zero-padded binary count (12 digits) used to parse the first 10
    // digits as 0, so the tail digits and the payload were imported as text.
    let f = parse(br"{\rtf1\ansi\bin000000000001 X\par Y}").unwrap();
    let all = texts(&f).join("|");
    assert!(all.contains("Y"), "{all}");
    assert!(!all.contains('0') && !all.contains('1') && !all.contains('X'), "{all}");
}

#[test]
fn bin_count_padded_past_fifteen_digits() {
    // With 16 digits the first 15 can all be zeros; parsing only the first
    // 15 turned the count into 0 and the payload byte leaked as text.
    let f = parse(br"{\rtf1\ansi\bin0000000000000001 X\par Y}").unwrap();
    let all = texts(&f).join("|");
    assert!(all.contains("Y"), "{all}");
    assert!(!all.contains('X'), "the payload byte leaked as text: {all}");
}

#[test]
fn a_hundred_thousand_digit_parameter_imports_no_text() {
    // Hostile input: the digit run is consumed in one bounded pass with no allocation per digit,
    // and none of it surfaces as text.
    let mut rtf = br"{\rtf1\ansi\li".to_vec();
    rtf.resize(rtf.len() + 100_000, b'9');
    rtf.extend_from_slice(b" x}");
    let f = parse(&rtf).unwrap();
    assert_eq!(texts(&f).iter().map(|t| t.split_once(':').map_or(t.as_str(), |(_, s)| s)).collect::<String>(), "x");
}

#[test]
fn binary_unicode_fallback_keeps_following_text() {
    for rtf in [
        br"{\rtf1 Before \u915\bin3 abcTail.\par}".as_slice(),
        br"{\rtf1 Before \u915\bin3 }{\Tail.\par}",
        br"{\rtf1\uc2 Before \u915\bin3 abc?Tail.\par}",
        br"{\rtf1 Before \u915\bin0 Tail.\par}",
    ] {
        assert_eq!(texts(&parse(rtf).unwrap()), ["Normal:Before ΓTail."], "{rtf:?}");
    }
}

#[test]
fn binary_unicode_fallback_keeps_destination_suffixes() {
    let rtf = br#"{\rtf1{\info{\title A\u233\bin1 ?Z}}{\*\bkmkstart mark\u915\bin1 ?Z}{\field{\*\fldinst{HYPERLINK "https://example.test/caf\u233\bin1 ?Z"}}{\fldrslt{Link}}}\par}"#;
    let d = import(rtf).unwrap();
    assert_eq!(d.core.title, "AéZ");
    assert_eq!(d.bookmarks().iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["markΓZ"]);
    let f = parse(rtf).unwrap();
    let FBlock::Para(p) = &f.blocks[0] else { panic!() };
    assert!(p.inlines.iter().any(|i| matches!(i, Inline::Text(_, fmt) if fmt.link.as_deref() == Some("https://example.test/caféZ"))));
}

#[test]
fn binary_unicode_fallback_preserves_other_binary_processing() {
    for rtf in [
        br"{\rtf1\uc2 Before \u915\bin3 abc\bin2 deTail.\par}".as_slice(),
        br"{\rtf1 Before \bin3 }{\\u915?Tail.\par}",
        br"{\rtf1\uc0 Before \u915\bin3 abcTail.\par}",
        br"{\rtf1 Before {\u915\bin3 abc}Tail.\par}",
    ] {
        assert_eq!(texts(&parse(rtf).unwrap()), ["Normal:Before ΓTail."], "{rtf:?}");
    }
    assert_eq!(texts(&parse(br"{\rtf1 Before \u915\bin999 abc").unwrap()), ["Normal:Before Γ"]);
    let f = parse(br"{\rtf1{\fonttbl{\f0\fnil Caf\u233\bin1 ? Sans;}}\f0 Text.\par}").unwrap();
    let FBlock::Para(p) = &f.blocks[0] else { panic!() };
    assert!(p.inlines.iter().any(|i| matches!(i, Inline::Text(_, fmt) if fmt.font.as_deref() == Some("Café Sans"))));
}
