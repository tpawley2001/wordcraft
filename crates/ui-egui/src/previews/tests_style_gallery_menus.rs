//! Home › Styles gallery: a style tile's right-click menu and the drop-down's footer list Word's
//! items in Word's order (Add Gallery to Quick Access Toolbar is left out), and Remove from Style
//! Gallery / Clear Formatting / Select All n Instance(s) do what Word's items do.
use super::*;
use egui_kittest::kittest::{By, Queryable};
use wordcraft_doc::{Path, StoryRef};
use wordcraft_engine::Session;

type H = egui_kittest::Harness<'static, WordApp>;

fn app(text: &str) -> WordApp {
    WordApp::new(Session::new(Document::from_text(text)), crate::Services::default())
}

fn tile_menu(app: WordApp, id: &'static str) -> H {
    let mut h =
        egui_kittest::Harness::builder().with_size(vec2(400.0, 400.0)).build_ui_state(move |ui, app: &mut WordApp| style_tile_menu(ui, app, id), app);
    h.run_steps(2);
    h
}

fn footer(app: WordApp) -> H {
    let mut h =
        egui_kittest::Harness::builder().with_size(vec2(400.0, 400.0)).build_ui_state(|ui, app: &mut WordApp| style_gallery_footer(ui, app), app);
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

const TILE_ITEMS: [&str; 5] =
    ["Update Heading 1 to Match Selection", "Modify…", "Select All: Not Currently Used", "Rename…", "Remove from Style Gallery"];
const FOOTER_ITEMS: [&str; 3] = ["Create a Style", "Clear Formatting", "Apply Styles…"];

#[test]
fn tile_menu_lists_words_items_in_order() {
    let h = tile_menu(app("Text"), "Heading1");
    assert_eq!(in_order(&h, &TILE_ITEMS), TILE_ITEMS);
}

#[test]
fn select_all_instances_counts_the_styles_paragraphs_and_selects_them() {
    let mut a = app("one\ntwo\nthree");
    for path in [0, 2] {
        a.session.run("caret.set", &serde_json::json!({"pos": wordcraft_doc::Pos::body(path, 0)})).unwrap();
        a.session.run("para.style", &serde_json::json!({"style": "Heading1"})).unwrap();
    }
    let mut h = tile_menu(a, "Heading1");
    h.get_by_label("Select All 2 Instance(s)").click();
    h.run_steps(2);
    let s = &h.state().session;
    let pieces = s.column.as_ref().and_then(|c| c.pieces.as_ref()).map_or(0, Vec::len);
    assert!(pieces > 1, "both Heading 1 paragraphs are selected as pieces");
}

#[test]
fn remove_from_style_gallery_takes_the_style_out_of_the_gallery() {
    let mut a = app("Text");
    a.session.run("styles.addToGallery", &serde_json::json!({"style": "Heading1"})).unwrap();
    assert!(a.session.doc.styles.get("Heading1").unwrap().quick);
    let mut h = tile_menu(a, "Heading1");
    h.get_by_label("Remove from Style Gallery").click();
    h.run_steps(2);
    assert!(!h.state().session.doc.styles.get("Heading1").unwrap().quick);
}

#[test]
fn footer_lists_words_items_in_order() {
    let h = footer(app("Text"));
    assert_eq!(in_order(&h, &FOOTER_ITEMS), FOOTER_ITEMS);
}

#[test]
fn clear_formatting_makes_the_paragraph_normal_and_plain() {
    let mut a = app("Text");
    a.session.run("select.all", &serde_json::json!({})).unwrap();
    a.session.run("para.style", &serde_json::json!({"style": "Heading1"})).unwrap();
    a.session.run("format.bold", &serde_json::json!({})).unwrap();
    let mut h = footer(a);
    h.get_by_label("Clear Formatting").click();
    h.run_steps(2);
    let s = &h.state().session;
    let p = s.doc.para(StoryRef::Body, &Path::top(0)).unwrap();
    assert!(matches!(p.props.style.as_deref(), None | Some("Normal")), "{:?}", p.props.style);
    assert!(p.runs.iter().all(|r| r.props.bold.is_none()), "direct bold cleared");
}
