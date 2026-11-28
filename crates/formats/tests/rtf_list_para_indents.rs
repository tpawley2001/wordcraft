//! RTF import: a paragraph in a list takes its left and first-line indents only from its own `\li`
//! and `\fi` (a missing one is 0), not from the list level's, as Microsoft 365 Word lays them out
//! (synthetic probes, Nov 2026: list level `\fi-360\li360`; paragraphs with no indent words put the
//! label at the margin, `\fi-360` alone puts it 18 pt into the margin, `\li720` alone 36 pt in).

use wordcraft_doc::{Block, Document, Paragraph};
use wordcraft_formats::rtf::import;

const LISTS: &str = r"{\*\listtable{\list\listtemplateid1\listsimple{\listlevel\levelnfc4\levelnfcn4\leveljc0\levelfollow0\levelstartat1{\leveltext\'03(\'00);}{\levelnumbers\'02;}\fi-360\li360\jclisttab\tx360}\listid1}}{\*\listoverridetable{\listoverride\listid1\listoverridecount0\ls1}}";

fn doc(body: &str) -> Document {
    let rtf = format!("{{\\rtf1\\ansi\\deff0{{\\fonttbl{{\\f0\\froman Times New Roman;}}}}{LISTS}{body}}}");
    import(rtf.as_bytes()).expect("imports")
}

/// (left, first) indents in points of the paragraph whose text is `text`; NaN when unset.
fn indents(d: &Document, text: &str) -> (f32, f32) {
    let p: &Paragraph = d
        .body
        .iter()
        .filter_map(|b| if let Block::Para(p) = &**b { Some(p) } else { None })
        .find(|p| p.plain_text() == text)
        .unwrap_or_else(|| panic!("no paragraph {text:?}"));
    assert!(p.props.numbering.is_some(), "{text}: in the list");
    (p.props.indent_left.unwrap_or(f32::NAN), p.props.indent_first.unwrap_or(f32::NAN))
}

fn assert_ind(got: (f32, f32), want: (f32, f32), what: &str) {
    assert!((got.0 - want.0).abs() < 0.01 && (got.1 - want.1).abs() < 0.01, "{what}: indents {got:?}, Word {want:?}");
}

#[test]
fn a_list_paragraph_without_indent_words_has_none() {
    let d = doc(r"{\pard\ls1\ilvl0\fs20 A\par}");
    assert_ind(indents(&d, "A"), (0.0, 0.0), "probe r6");
}

#[test]
fn a_first_line_indent_alone_keeps_a_zero_left_indent() {
    let d = doc(r"{\pard\ls1\ilvl0\fi-360\fs20 B\par}");
    assert_ind(indents(&d, "B"), (0.0, -18.0), "probe r7");
}

#[test]
fn a_left_indent_alone_keeps_a_zero_first_line_indent() {
    let d = doc(r"{\pard\ls1\ilvl0\li720\fs20 C\par}{\pard\ls1\ilvl0\li1080\fs20 E\par}");
    assert_ind(indents(&d, "C"), (36.0, 0.0), "probe r8");
    assert_ind(indents(&d, "E"), (54.0, 0.0), "probe r5");
}

#[test]
fn both_indent_words_are_kept() {
    let d = doc(r"{\pard\ls1\ilvl0\fi-360\li1080\fs20 D\par}");
    assert_ind(indents(&d, "D"), (54.0, -18.0), "probe r4");
}
