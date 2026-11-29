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
