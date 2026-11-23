//! Optional hyphens shown on screen (File › Options › Display, or Show/Hide ¶) take the ¬'s
//! width there only: printing and PDF export lay the text out as if they weren't shown.

use serde_json::json;
use wordcraft_layout::Placed;
use wordcraft_layout::para::ClKind;

use crate::Session;

fn soft_hyphen_kind(l: &wordcraft_layout::DocLayout) -> Option<ClKind> {
    let para = l.pages.first()?.items.iter().find_map(|i| match i {
        Placed::Lines { para, .. } => Some(para),
        _ => None,
    })?;
    para.clusters.iter().find(|c| c.start == 3 && c.end == 5).map(|c| c.kind)
}

#[test]
fn shown_optional_hyphens_stay_off_print_and_pdf() {
    let mut s = Session::new(wordcraft_doc::Document::from_text("abc\u{ad}def"));
    assert_eq!(soft_hyphen_kind(&s.layout()), Some(ClKind::Marker), "not shown by default");
    s.run("file.options", &json!({"marks": {"optionalHyphens": true}})).expect("options");
    assert_eq!(soft_hyphen_kind(&s.layout()), Some(ClKind::Text), "shown on screen");
    let doc = s.doc.clone();
    assert_eq!(soft_hyphen_kind(&s.output_layout_of(&doc, false, false, false, false)), Some(ClKind::Marker), "never in output");
    s.run("file.options", &json!({"marks": {"optionalHyphens": false}})).expect("options");
    s.run("view.marks", &json!({"value": true})).expect("marks");
    assert_eq!(soft_hyphen_kind(&s.layout()), Some(ClKind::Text), "Show/Hide ¶ shows it");
}
