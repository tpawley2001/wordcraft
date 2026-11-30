//! Word ignores a comment (`\chatn{\*\annotation ...}`) anchored in a header, a footnote or a shape's
//! text box: the anchored text stays, the comment is gone (measured in Microsoft 365 Word, RTF opened
//! and saved again).

use super::*;
use wordcraft_doc::{Document, PartKind, StoryRef};

fn open(body: &str) -> Document {
    import(format!(r"{{\rtf1\ansi\deff0{{\fonttbl{{\f0 Times New Roman;}}}}{body}}}").as_bytes()).unwrap()
}

/// Comment `n` anchored on `text`, with the comment's own text `Note<n>`.
fn ann(n: u32, text: &str) -> String {
    format!(r"{{\*\atrfstart {n}}}{text}{{\*\atrfend {n}}}{{\*\atnid A}}{{\*\atnauthor Ann}}\chatn{{\*\annotation{{\*\atnref {n}}}\pard\plain Note{n}}}")
}

fn shape(inner: &str) -> String {
    format!(r"{{\shp{{\*\shpinst\shpleft0\shptop0\shpright4000\shpbottom1200\shpwr3{{\sp{{\sn shapeType}}{{\sv 202}}}}{{\shptxt\pard {inner}\par}}}}}}")
}

fn story_text(d: &Document, s: StoryRef) -> String {
    d.para_paths(s).into_iter().filter_map(|p| d.para(s, &p)).map(|p| p.plain_text()).collect::<Vec<_>>().join("|")
}

fn text_box_texts(d: &Document) -> Vec<String> {
    d.parts.iter().filter(|(_, p)| matches!(p.kind, PartKind::TextBox)).map(|(id, _)| story_text(d, StoryRef::Part(*id))).collect()
}

#[test]
fn a_comment_in_a_shape_text_box_is_dropped_text_kept() {
    let d = open(&format!(r"\pard {}\par\pard {}\par", ann(0, "BodyText"), shape(&ann(1, "BoxText"))));
    assert_eq!(d.comments.len(), 1, "only the body comment is kept");
    let boxes = text_box_texts(&d);
    assert!(boxes.iter().any(|t| t.contains("BoxText")), "the box keeps its text: {boxes:?}");
    assert!(boxes.iter().all(|t| !t.contains("Note1")), "the comment's text doesn't leak into the box: {boxes:?}");
    let body = story_text(&d, StoryRef::Body);
    assert!(body.contains("BodyText") && !body.contains("Note1"), "{body}");
}

#[test]
fn comments_in_header_and_footnote_stay_dropped() {
    let hdr = open(&format!(r"{{\header\pard {}\par}}\pard {}\par", ann(1, "HeadText"), ann(0, "BodyText")));
    assert_eq!(hdr.comments.len(), 1, "header");
    let fnote = open(&format!(r"\pard {}\par\pard Ref{{\super\chftn}}{{\footnote\pard{{\super\chftn}} {}}}\par", ann(0, "BodyText"), ann(1, "NoteText")));
    assert_eq!(fnote.comments.len(), 1, "footnote");
}

#[test]
fn a_body_comment_after_the_shape_is_kept() {
    let d = open(&format!(r"\pard {}\par\pard {} {}\par", ann(0, "BodyText"), shape("BoxText"), ann(1, "After")));
    assert_eq!(d.comments.len(), 2);
}
