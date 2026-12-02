//! With formatting marks shown, the paragraph mark (¶) is drawn in its own resolved font colour
//! (automatic keeps the UI's mark colour); a tracked mark's reviser colour wins (from storytold/wordcraft#4265).

use super::*;
use crate::{LayoutCache, LayoutOptions};

fn mark_colors(doc: &Document) -> Vec<Option<Rgb>> {
    crate::test_fonts();
    let mut cache = LayoutCache::new();
    let layout = crate::layout(doc, &mut cache, &LayoutOptions::default());
    layout
        .pages
        .iter()
        .flat_map(|page| page_display(doc, page, &DisplayOptions { marks: true, ..Default::default() }))
        .filter_map(|draw| match draw {
            Draw::Mark { ch: '¶', color, .. } => Some(color),
            _ => None,
        })
        .collect()
}

#[test]
fn paragraph_marks_follow_their_own_font_colors() {
    let mut doc = Document::from_text("Red\nYellow\nUnformatted");
    let red = Rgb(255, 0, 0);
    let yellow = Rgb(255, 215, 0);
    for (i, color) in [red, yellow].into_iter().enumerate() {
        let p = doc.para_mut(StoryRef::Body, &Path::top(i)).unwrap();
        p.mark.color = Some(TextColor::Rgb(color));
    }
    // An automatic paragraph mark keeps the normal screen mark colour.
    assert_eq!(mark_colors(&doc), [Some(red), Some(yellow), None]);
}

#[test]
fn paragraph_mark_inherits_the_document_style_color() {
    let mut doc = Document::from_text("Inherited\nOverride");
    let blue = Rgb(10, 45, 200);
    let red = Rgb(235, 22, 38);
    std::sync::Arc::make_mut(&mut doc.styles).default_chr.color = Some(TextColor::Rgb(blue));
    doc.para_mut(StoryRef::Body, &Path::top(1)).unwrap().mark.color = Some(TextColor::Rgb(red));
    assert_eq!(mark_colors(&doc), [Some(blue), Some(red)]);
}

#[test]
fn tracked_paragraph_mark_color_overrides_its_font_color() {
    crate::test_fonts();
    let mut doc = Document::from_text("Changed");
    doc.revisions.push(wordcraft_doc::Revision {
        kind: wordcraft_doc::RevisionKind::Insert,
        author: "Ana".into(),
        date: String::new(),
        move_name: None,
        date_utc: None,
    });
    let p = doc.para_mut(StoryRef::Body, &Path::top(0)).unwrap();
    p.mark.ins = Some(0);
    p.mark.color = Some(TextColor::Rgb(Rgb(255, 0, 0)));
    let mut cache = LayoutCache::new();
    let layout = crate::layout(&doc, &mut cache, &LayoutOptions::default());
    let opts = DisplayOptions { marks: true, markup: true, ..Default::default() };
    let marks = page_display(&doc, &layout.pages[0], &opts);
    assert!(marks.iter().any(|draw| matches!(draw, Draw::Mark { ch: '¶', color: Some(c), .. } if *c == revision_color(0))));
}
