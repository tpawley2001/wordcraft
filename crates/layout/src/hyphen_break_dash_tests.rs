//! Where Word squeezes like RTF (`Settings::squeezes_like_rtf`: documents opened from RTF, and
//! compatibility mode 14 or older with `w:characterSpacingControl` other than `doNotCompress`),
//! Word never ends a line after a hyphen-minus (U+002D) or an em dash (U+2014) inside a word,
//! whatever is on either side of it (digits, punctuation, another hyphen, a quotation mark); the
//! whole word moves to the next line. An en dash (U+2013) inside a word is the same in RTF and in
//! modes 11 and 12, but mode 14 breaks after it. In mode 15, and without compression, Word breaks
//! after all of them, and also after a hyphen-minus followed by an opening double quotation mark
//! (U+201C).
//!
//! Measured in Microsoft 365 Word on synthetic files (Courier New 12 pt, left-aligned, the East
//! Asian font set in the document defaults as Word's own files have it): each row's text through
//! the dash ends exactly at the last character that fits, followed by a long tail.

use super::*;
use wordcraft_doc::{CharProps, CharSpacing, Run};

const PAGE_W: f32 = 612.0;
const LEFT: f32 = 144.0;
const RIGHT: f32 = 84.25;
/// Courier New 12 pt characters that fit between those margins.
const FIT: usize = 53;

/// Words that end a probe line: the text before the `|` ends the line if Word breaks there.
const ROWS: &[&str] = &[
    "20-|yearolderxx",
    "2-|yearolderxx",
    "1979-|1980198019",
    "20-|202020202020",
    "A-|123456789012",
    "ab-|123456789012",
    "(20-|yearolderxx",
    "20%-|cdefghijklm",
    "ab.-|cdefghijklm",
    "20-|(cdefghijklm",
    "ab--|cdefghijklm",
    "20\u{2013}|yearolderxx",
    "ab\u{2013}|cdefghijklm",
    "12\u{2013}|345678901234",
    "ab\u{2014}|cdefghijklm",
    "ab-|\u{201C}cdefghijkl",
];

#[derive(Clone, Copy, Debug)]
struct Mode {
    compat_mode: u32,
    char_spacing: CharSpacing,
    rtf: bool,
}

const fn mode(compat_mode: u32, char_spacing: CharSpacing, rtf: bool) -> Mode {
    Mode { compat_mode, char_spacing, rtf }
}

/// Word keeps every row's word whole in these (mode 14: except the en dash rows).
const KEEP_WHOLE: &[Mode] = &[
    mode(11, CharSpacing::DoNotCompress, true),
    mode(11, CharSpacing::CompressPunctuation, false),
    mode(12, CharSpacing::CompressPunctuation, false),
    mode(14, CharSpacing::CompressPunctuation, false),
    mode(14, CharSpacing::CompressPunctuationAndJapaneseKana, false),
];

/// Word breaks after every row's dash in these.
const BREAK_AFTER: &[Mode] =
    &[mode(15, CharSpacing::CompressPunctuation, false), mode(15, CharSpacing::DoNotCompress, false), mode(11, CharSpacing::DoNotCompress, false)];

/// Does Word break after this row's dash in mode `m`, of the `KEEP_WHOLE` modes?
fn breaks_in_squeeze_mode(row: &str, m: Mode) -> bool {
    !m.rtf && m.compat_mode >= 14 && row.contains('\u{2013}')
}

fn props(font: &str, size: f32) -> CharProps {
    CharProps { font: Some(font.into()), size: Some(size), ..Default::default() }
}

/// Lays `text` out as one left-aligned paragraph in Courier New 12 pt; returns the text of each
/// line on the first page (trailing spaces left out).
fn lines(text: &str, m: Mode) -> Vec<String> {
    let p = props("Courier New", 12.0);
    let mut para = wordcraft_doc::Paragraph::with_text(text, p.clone());
    para.runs = vec![Run { len: text.len(), props: p }];
    para.props.space_after = Some(0.0);
    let mut d = Document::new();
    d.last_section.page_w = PAGE_W;
    d.last_section.margin_left = LEFT;
    d.last_section.margin_right = RIGHT;
    d.settings.rtf_justification = m.rtf;
    d.settings.compat_mode = m.compat_mode;
    d.settings.char_spacing = m.char_spacing;
    d.body = vec![wordcraft_doc::para_block(para)];
    let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
    let para = l.pages[0].items.iter().find_map(|it| if let Placed::Lines { para, .. } = it { Some(para.clone()) } else { None }).unwrap();
    para.lines.iter().map(|line| text[line.start..line.stop].trim_end().to_string()).collect()
}

/// For a row "head|tail": (filler, filler + " " + head, the whole paragraph text). The filler is
/// words of `f`s so that the text through `head` is exactly `FIT` characters.
fn probe(row: &str) -> (String, String, String) {
    let (head, tail) = row.split_once('|').unwrap();
    let mut rest = FIT - head.chars().count() - 1;
    let mut words = Vec::new();
    while rest > 0 {
        let w = if rest == 10 { 8 } else { rest.min(9) };
        words.push("f".repeat(w));
        rest -= w.min(rest);
        rest = rest.saturating_sub(1);
    }
    let filler = words.join(" ");
    let first = format!("{filler} {head}");
    let text = format!("{first}{tail} cd cd cd cd cd end");
    (filler, first, text)
}

#[test]
fn probe_lines_are_53_characters_through_the_dash() {
    for row in ROWS {
        let (filler, first, _) = probe(row);
        assert_eq!(first.chars().count(), FIT, "{row}: {first}");
        assert!(!filler.ends_with(' ') && !filler.is_empty(), "{row}: {filler:?}");
    }
}

#[test]
fn squeezing_documents_keep_words_with_a_dash_inside_whole() {
    crate::test_fonts();
    let mut wrong = Vec::new();
    for m in KEEP_WHOLE {
        for row in ROWS {
            let (filler, first, text) = probe(row);
            let got = lines(&text, *m);
            let want = if breaks_in_squeeze_mode(row, *m) { &first } else { &filler };
            if &got[0] != want {
                wrong.push(format!("{m:?} {row}: first line {:?}, want {want:?}", got[0]));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn other_documents_break_after_the_dash() {
    crate::test_fonts();
    let mut wrong = Vec::new();
    for m in BREAK_AFTER {
        for row in ROWS {
            let (_, first, text) = probe(row);
            let got = lines(&text, *m);
            if got[0] != first {
                wrong.push(format!("{m:?} {row}: first line {:?}", got[0]));
            }
        }
    }
    assert!(wrong.is_empty(), "these lines should end after the dash:\n{}", wrong.join("\n"));
}

#[test]
fn a_word_longer_than_the_line_still_breaks() {
    crate::test_fonts();
    let text = format!("{}-{} end", "x".repeat(30), "y".repeat(40));
    for m in KEEP_WHOLE {
        let got = lines(&text, *m);
        assert!(got.len() >= 2, "{m:?}: {got:?}");
        assert!(got[0].chars().count() <= FIT, "{m:?}: {got:?}");
        let joined: String = got.concat().chars().filter(|c| !c.is_whitespace()).collect();
        let want: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        assert_eq!(joined, want, "{m:?}: no character lost");
    }
}
