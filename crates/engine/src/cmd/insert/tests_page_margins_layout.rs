//! Insert › Page Number › Page Margins after a DOCX round trip and on laid-out pages: the box keeps
//! its anchors and PAGE field, sits centred in the right margin area and on the page, and shows
//! each page's own number.
use serde_json::json;
use wordcraft_doc::para::{Anchor, FloatAlign, ShapeKind, Wrap};
use wordcraft_doc::{Block, Document, InlineObject, StoryRef};
use wordcraft_layout::Placed;
use wordcraft_layout::display::{Draw, page_display};

use crate::Session;

/// The first text box in `story`'s paragraphs: (shape, box story id).
fn margin_box(doc: &Document, story: StoryRef) -> (InlineObject, u32) {
    doc.story(story)
        .expect("header")
        .iter()
        .filter_map(|b| if let Block::Para(p) = &**b { Some(p.objects.clone()) } else { None })
        .flatten()
        .find_map(|o| match &o {
            InlineObject::Shape { kind: ShapeKind::TextBox, story: Some(id), .. } => Some((o.clone(), *id)),
            _ => None,
        })
        .expect("a text box in the header")
}

fn header_of(s: &Session) -> StoryRef {
    let id = s.doc.sections().first().and_then(|(_, sp)| sp.headers.default).expect("a default header");
    StoryRef::Part(id)
}

#[test]
fn the_margin_box_survives_a_docx_round_trip() {
    let mut s = Session::new(Document::from_text("Body text"));
    s.run("insert.pageNumber", &json!({"position": "margins", "align": "left"})).unwrap();
    let doc = wordcraft_docx::read(&wordcraft_docx::write(&s.doc).unwrap()).unwrap();
    let (shape, id) = margin_box(&doc, header_of(&Session::new(doc.clone())));
    let InlineObject::Shape { float, fill, stroke, .. } = shape else { panic!("a shape") };
    assert_eq!(float.wrap, Wrap::InFrontOfText);
    assert_eq!((float.h_rel, float.h_align), (Anchor::LeftMargin, Some(FloatAlign::Center)));
    assert_eq!((float.v_rel, float.v_align), (Anchor::Page, Some(FloatAlign::Center)));
    assert!(fill.is_none() && stroke.is_none(), "still no fill or outline");
    let fields: Vec<String> = doc
        .story(StoryRef::Part(id))
        .unwrap()
        .iter()
        .filter_map(|b| if let Block::Para(p) = &**b { Some(p.objects.clone()) } else { None })
        .flatten()
        .filter_map(|o| if let InlineObject::Field { instr, .. } = o { Some(instr.trim().to_string()) } else { None })
        .collect();
    assert_eq!(fields, ["PAGE"]);
}

#[test]
fn the_margin_box_is_centred_in_the_right_margin_on_every_page() {
    let text = vec!["Body text without numbers"; 140].join("\n");
    let mut s = Session::new(Document::from_text(&text));
    s.run("insert.pageNumber", &json!({"position": "margins", "align": "right"})).unwrap();
    let (_, box_id) = margin_box(&s.doc, header_of(&s));
    let layout = s.export_layout();
    assert!(layout.pages.len() >= 3, "several pages");
    for page in &layout.pages {
        let rect = page
            .header
            .iter()
            .find_map(|it| match it {
                Placed::Object { rect, text_box: Some(id), .. } if *id == box_id => Some(*rect),
                _ => None,
            })
            .unwrap_or_else(|| panic!("page {}: the margin box is laid out", page.number));
        let right_area = (page.w + page.body.x + page.body.w) / 2.0;
        assert!((rect.x + rect.w / 2.0 - right_area).abs() < 0.5, "page {}: centred in the right margin area", page.number);
        assert!((rect.y + rect.h / 2.0 - page.h / 2.0).abs() < 0.5, "page {}: centred on the page", page.number);
        let inside: String = page_display(&s.doc, page, &Default::default())
            .iter()
            .filter_map(|d| match d {
                Draw::Glyphs { text, glyphs, .. }
                    if glyphs.iter().all(|(_, x, y)| (rect.x..rect.x + rect.w).contains(x) && (rect.y..rect.y + rect.h).contains(y)) =>
                {
                    Some(text.clone())
                }
                _ => None,
            })
            .collect();
        assert_eq!(inside.trim(), page.number.to_string(), "the box shows its page's number");
    }
}
