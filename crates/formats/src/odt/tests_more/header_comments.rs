//! Comments (ODF 1.3 §14.1 `office:annotation`) anchored in a header or footer (§16.10): Word
//! drops them on open and keeps the text they cover (Word-measured), as it already does for a
//! comment in a text box or a note.

use crate::odt::tests::{NS_T, package};
use crate::odt::{export, import};
use wordcraft_doc::para::InlineObject;
use wordcraft_doc::{Document, StoryRef};

const NS_C: &str = r#"xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:meta="urn:oasis:names:tc:opendocument:xmlns:meta:1.0" xmlns:loext="urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0""#;

fn ann(name: &str, text: &str) -> String {
    format!(
        r#"<office:annotation office:name="{name}"><dc:creator>Ann</dc:creator><dc:date>2026-01-01T00:00:00</dc:date><text:p>{text}</text:p></office:annotation>"#
    )
}

fn end(name: &str) -> String {
    format!(r#"<office:annotation-end office:name="{name}"/>"#)
}

/// A document whose master page holds `parts` (header/footer elements) and whose body is `body`.
fn doc(parts: &str, body: &str) -> Document {
    let styles = format!(
        r#"<office:document-styles {NS_T} {NS_C}><office:automatic-styles><style:page-layout style:name="pm1"><style:page-layout-properties fo:page-width="21.59cm" fo:page-height="27.94cm"/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name="Standard" style:page-layout-name="pm1">{parts}</style:master-page></office:master-styles></office:document-styles>"#
    );
    let content =
        format!(r#"<office:document-content {NS_T} {NS_C}><office:body><office:text>{body}</office:text></office:body></office:document-content>"#);
    import(&package(&content, Some(&styles))).expect("opens")
}

fn part_text(d: &Document, id: Option<u32>) -> String {
    d.plain_text(StoryRef::Part(id.expect("part")))
}

/// Comment marks left in any header or footer paragraph.
fn part_marks(d: &Document) -> usize {
    d.parts
        .values()
        .flat_map(|p| p.blocks.iter().filter_map(|b| b.as_para()))
        .flat_map(|p| p.objects.iter())
        .filter(|o| matches!(o, InlineObject::CommentStart { .. } | InlineObject::CommentEnd { .. }))
        .count()
}

#[test]
fn a_comment_in_a_header_is_dropped_and_its_text_kept() {
    // Word: 'Head MARKED end.' in the header, no comment (its saved .docx has no comments part).
    let d = doc(
        &format!("<style:header><text:p>Head {}MARKED{} end.</text:p></style:header>", ann("c1", "NOTE TEXT"), end("c1")),
        "<text:p>Body para.</text:p>",
    );
    assert!(d.comments.is_empty(), "{:?}", d.comments.keys().collect::<Vec<_>>());
    assert_eq!(part_text(&d, d.last_section.headers.default).trim(), "Head MARKED end.");
    assert_eq!(part_marks(&d), 0);
    assert_eq!(d.plain_text(StoryRef::Body).trim(), "Body para.");
}

#[test]
fn comments_in_footers_and_left_and_first_headers_are_dropped() {
    let parts = format!(
        concat!(
            "<style:header><text:p>H</text:p></style:header>",
            "<style:header-left><text:p>Left {a}L{e} page</text:p></style:header-left>",
            "<loext:header-first><text:p>First {b}F{f} page</text:p></loext:header-first>",
            "<style:footer><text:p>Foot {c}X{g} er</text:p></style:footer>",
        ),
        a = ann("a", "one"),
        e = end("a"),
        b = ann("b", "two"),
        f = end("b"),
        c = ann("c", "three"),
        g = end("c"),
    );
    let d = doc(&parts, "<text:p>Body</text:p>");
    let s = &d.last_section;
    assert!(d.comments.is_empty(), "{:?}", d.comments.keys().collect::<Vec<_>>());
    assert_eq!(part_text(&d, s.headers.even).trim(), "Left L page");
    assert_eq!(part_text(&d, s.headers.first).trim(), "First F page");
    assert_eq!(part_text(&d, s.footers.default).trim(), "Foot X er");
    assert_eq!(part_marks(&d), 0);
}

#[test]
fn a_comment_without_a_range_in_a_header_leaves_no_trace() {
    // A point comment (no annotation-end), and an annotation-end whose start is in the body.
    let d = doc(
        &format!("<style:header><text:p>Head{} text{}</text:p></style:header>", ann("p", "point"), end("b1")),
        &format!("<text:p>Body {}span</text:p>", ann("b1", "body note")),
    );
    assert_eq!(part_text(&d, d.last_section.headers.default).trim(), "Head text");
    assert_eq!(part_marks(&d), 0);
    // The body's own comment is still a comment.
    assert_eq!(d.comments.len(), 1);
}

#[test]
fn body_comments_beside_a_header_comment_are_kept() {
    // Guard: only the header's comment goes.
    let d = doc(
        &format!("<style:header><text:p>Head {}MARKED{} end.</text:p></style:header>", ann("h", "in header"), end("h")),
        &format!("<text:p>Before {}words{} after.</text:p>", ann("c1", "in body"), end("c1")),
    );
    assert_eq!(d.comments.len(), 1);
    let c = d.comments.values().next().unwrap();
    assert_eq!(d.plain_text(StoryRef::Part(c.part)).trim(), "in body");
    assert_eq!(d.plain_text(StoryRef::Body).trim(), "Before words after.");
}

#[test]
fn a_saved_header_has_no_annotation() {
    let d = doc(
        &format!("<style:header><text:p>Head {}MARKED{} end.</text:p></style:header>", ann("c1", "NOTE TEXT"), end("c1")),
        "<text:p>Body</text:p>",
    );
    let back = import(&export(&d).expect("saves")).expect("reopens");
    assert!(back.comments.is_empty());
    assert_eq!(part_text(&back, back.last_section.headers.default).trim(), "Head MARKED end.");
}
