//! Insert › Page Number › Top of Page / Bottom of Page list Plain Number 1-3, Bold Numbers 1-3,
//! the document's own entries of that gallery, then Save Selection as Page Number; an entry click
//! puts it in the header (or footer).
use super::insert::page_number_items;
use super::*;
use egui_kittest::kittest::{By, Queryable};
use wordcraft_doc::{BuildingBlock, Document, StoryRef};
use wordcraft_engine::Session;

type H = egui_kittest::Harness<'static, WordApp>;

fn app() -> WordApp {
    let mut doc = Document::from_text("Alpha");
    for (name, gallery, text) in [("Mine top", "pgNumT", "Top number"), ("Mine bottom", "pgNumB", "Bottom number")] {
        let src = Document::from_text(text);
        doc.glossary.push(BuildingBlock {
            name: name.into(),
            gallery: gallery.into(),
            category: "General".into(),
            blocks: src.body.iter().cloned().collect(),
            ..Default::default()
        });
    }
    WordApp::new(Session::new(doc), crate::Services::default())
}

fn harness(items: fn(&mut Ui, &mut WordApp)) -> H {
    let mut h = egui_kittest::Harness::builder().with_size(vec2(400.0, 600.0)).build_ui_state(move |ui, app: &mut WordApp| items(ui, app), app());
    h.run_steps(2);
    h
}

fn top(ui: &mut Ui, app: &mut WordApp) {
    page_number_items(ui, app, "top", "pgNumT");
}

fn bottom(ui: &mut Ui, app: &mut WordApp) {
    page_number_items(ui, app, "bottom", "pgNumB");
}

fn has(h: &H, label: &str) -> bool {
    h.query_all(By::new().predicate(move |n| n.label().is_some_and(|x| x.trim() == label))).next().is_some()
}

fn y_of(h: &H, label: &str) -> f32 {
    h.get_by(|n| n.label().is_some_and(|x| x.trim() == label)).rect().center().y
}

#[test]
fn top_of_page_lists_the_numbers_then_its_own_entries_then_save() {
    let h = harness(top);
    let order = ["Plain Number 1", "Plain Number 2", "Plain Number 3", "Bold Numbers 1", "Bold Numbers 2", "Bold Numbers 3", "Mine top"];
    let ys: Vec<f32> = order.iter().map(|l| y_of(&h, l)).collect();
    assert!(ys.windows(2).all(|w| w[0] < w[1]), "{order:?} in order: {ys:?}");
    assert!(y_of(&h, "Save Selection as Page Number (Top)") > y_of(&h, "Mine top"));
    assert!(!has(&h, "Mine bottom"), "a Bottom of Page entry is not offered at the top");
}

#[test]
fn a_bottom_of_page_entry_click_fills_the_footer() {
    let mut h = harness(bottom);
    assert!(has(&h, "Save Selection as Page Number (Bottom)"));
    h.get_by(|n| n.label().is_some_and(|x| x.trim() == "Mine bottom")).click();
    h.run_steps(2);
    let s = &h.state().session;
    let footer = s.doc.parts.keys().map(|id| s.doc.plain_text(StoryRef::Part(*id))).find(|t| t == "Bottom number");
    assert!(footer.is_some(), "the entry is in a footer");
    assert_eq!(s.doc.plain_text(StoryRef::Body), "Alpha", "the body is untouched");
}
