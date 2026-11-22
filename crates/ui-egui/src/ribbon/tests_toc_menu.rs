//! References › Table of Contents lists Word's items in Word's order: Automatic Table 1 and 2,
//! Manual Table, the document's own Table of Contents gallery entries (by name, ignoring case),
//! Custom…, Remove… and Save Selection to Table of Contents Gallery…, which needs a selection and
//! opens Create New Building Block on that gallery.
use super::references::toc_items;
use super::*;
use egui_kittest::kittest::{By, NodeT, Queryable};
use wordcraft_doc::{BuildingBlock, Document};
use wordcraft_engine::Session;

type H = egui_kittest::Harness<'static, WordApp>;

fn app() -> WordApp {
    let mut doc = Document::from_text("Heading\nBody");
    for name in ["house table", "Annual"] {
        doc.glossary.push(BuildingBlock { name: name.into(), gallery: "tblOfContents".into(), ..Default::default() });
    }
    doc.glossary.push(BuildingBlock { name: "Not a TOC".into(), gallery: "hdrs".into(), ..Default::default() });
    WordApp::new(Session::new(doc), crate::Services::default())
}

fn harness(app: WordApp) -> H {
    let mut h = egui_kittest::Harness::builder().with_size(vec2(500.0, 700.0)).build_ui_state(|ui, app: &mut WordApp| toc_items(ui, app), app);
    h.run_steps(2);
    h
}

/// The labels, top to bottom; panics when one is missing.
fn in_order(h: &H, labels: &[&str]) -> Vec<String> {
    let mut found: Vec<(f32, String)> = labels
        .iter()
        .map(|l| {
            let node = h
                .query_all(By::new().predicate(move |n| n.label().is_some_and(|x| x.trim() == *l)))
                .next()
                .unwrap_or_else(|| panic!("menu has no `{l}`"));
            (node.rect().center().y, (*l).to_string())
        })
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, l)| l).collect()
}

const SAVE: &str = "Save Selection to Table of Contents Gallery…";

const ITEMS: [&str; 8] = [
    "Automatic Table 1",
    "Automatic Table 2",
    "Manual Table",
    "Annual",
    "house table",
    "Custom Table of Contents…",
    "Remove Table of Contents",
    SAVE,
];

fn save_enabled(h: &H) -> bool {
    !h.get_by(|n| n.label().is_some_and(|x| x.trim() == SAVE)).accesskit_node().is_disabled()
}

#[test]
fn toc_menu_lists_words_items_in_words_order_and_saves_only_a_selection() {
    let h = harness(app());
    assert_eq!(in_order(&h, &ITEMS), ITEMS);
    assert!(
        h.query_all(By::new().predicate(|n| n.label().is_some_and(|x| x.trim() == "Not a TOC"))).next().is_none(),
        "other galleries' entries are not listed"
    );
    assert!(!save_enabled(&h), "a collapsed caret has nothing to save");
    let mut a = app();
    a.run("select.all", json!({})).unwrap();
    assert!(save_enabled(&harness(a)));
}

#[test]
fn save_selection_to_table_of_contents_gallery_opens_on_that_gallery() {
    let mut a = app();
    a.run("ui.dialog", json!({"name": "newBuildingBlock", "gallery": "tblOfContents"})).unwrap();
    let Some(crate::dialogs::Dialog::NewBuildingBlock { form }) = &a.dialog else { panic!("Create New Building Block opens") };
    assert_eq!(form.gallery, "tblOfContents");
}
