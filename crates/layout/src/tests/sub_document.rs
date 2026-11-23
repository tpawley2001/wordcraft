//! A master document's subdocument anchor, collapsed: one line in the flow showing its target,
//! which the caret never goes into.
use crate::*;
use wordcraft_doc::{SubDocument, para_block};

fn doc(with_anchor: bool) -> Document {
    let mut d = Document::new();
    d.body = vec![para_block(Paragraph::with_text("Before", Default::default()))];
    if with_anchor {
        d.body.push(Arc::new(Block::SubDocument(SubDocument { target: "Chapter1.docx".into(), external: true })));
    }
    d.body.push(para_block(Paragraph::with_text("After", Default::default())));
    d
}

fn lay(doc: &Document) -> DocLayout {
    layout(doc, &mut LayoutCache::new(), &LayoutOptions::default())
}

/// The top of the first line of the body paragraph with `text`.
fn top_of(d: &Document, l: &DocLayout, text: &str) -> Option<f32> {
    l.pages.first()?.items.iter().find_map(|it| match it {
        Placed::Lines { story: StoryRef::Body, path, y, l0: 0, .. } if d.para(StoryRef::Body, path).is_some_and(|p| p.text == text) => Some(*y),
        _ => None,
    })
}

#[test]
fn anchor_takes_a_line_drawn_as_its_target() {
    let (plain, master) = (doc(false), doc(true));
    let (lp, lm) = (lay(&plain), lay(&master));
    let anchor = lm.pages[0].items.iter().find_map(|it| match it {
        Placed::Lines { story: StoryRef::Body, path, para, y, .. } if path.0 == [1] => Some((para.clone(), *y)),
        _ => None,
    });
    let (para, y) = anchor.expect("the anchor is laid out");
    assert!(para.anchor && para.text_len == "Chapter1.docx".len() && !para.glyphs.is_empty());
    assert!(y > top_of(&master, &lm, "Before").unwrap());
    assert!(top_of(&master, &lm, "After").unwrap() > top_of(&plain, &lp, "After").unwrap(), "the anchor's line pushes the next paragraph down");
}

#[test]
fn clicks_on_the_anchor_land_outside_it() {
    let d = doc(true);
    let l = lay(&d);
    let (x, y) = l.pages[0]
        .items
        .iter()
        .find_map(|it| match it {
            Placed::Lines { path, para, x, y, .. } if path.0 == [1] => Some((*x + 5.0, *y + para.lines[0].height / 2.0)),
            _ => None,
        })
        .unwrap();
    let pos = l.hit(0, x, y, StoryRef::Body).unwrap();
    assert_ne!(pos.path.0, [1]);
    assert!(hit::page_lines(&l.pages[0], StoryRef::Body).iter().all(|ln| ln.path.0 != [1]));
}
