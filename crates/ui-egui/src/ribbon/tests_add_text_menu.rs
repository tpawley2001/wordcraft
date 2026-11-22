//! References › Add Text lists Word's items in Word's order (Do Not Show in Table of Contents,
//! Level 1-3) and checks the caret paragraph's level; Level n applies Heading n. Insert › Object's
//! menu lists Object… and Text from File….
use super::insert::object_items;
use super::references::add_text_items;
use super::*;
use egui_kittest::kittest::{By, NodeT, Queryable};
use wordcraft_engine::Session;

type H = egui_kittest::Harness<'static, WordApp>;

fn app(text: &str) -> WordApp {
    WordApp::new(Session::new(wordcraft_doc::Document::from_text(text)), crate::Services::default())
}

fn harness(app: WordApp, items: fn(&mut Ui, &mut WordApp)) -> H {
    let mut h = egui_kittest::Harness::builder().with_size(vec2(400.0, 600.0)).build_ui_state(move |ui, app: &mut WordApp| items(ui, app), app);
    h.run_steps(2);
    h
}

fn clean(l: &str) -> String {
    l.trim_start_matches('✓').trim().to_string()
}

/// Labels of the toggled-on items.
fn checked(h: &H) -> Vec<String> {
    h.query_all(By::new().predicate(|n| n.toggled() == Some(egui::accesskit::Toggled::True)))
        .filter_map(|n| n.accesskit_node().label())
        .map(|l| clean(&l))
        .collect()
}

/// The labels, top to bottom; panics when one is missing.
fn in_order(h: &H, labels: &[&str]) -> Vec<String> {
    let mut found: Vec<(f32, String)> = labels
        .iter()
        .map(|l| {
            let node = h
                .query_all(By::new().predicate(move |n| n.label().is_some_and(|x| clean(&x) == *l)))
                .next()
                .unwrap_or_else(|| panic!("menu has no `{l}`"));
            (node.rect().center().y, (*l).to_string())
        })
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, l)| l).collect()
}

fn styled(style: &str) -> WordApp {
    let mut a = app("Text");
    a.run("styles.apply", serde_json::json!({"style": style})).unwrap();
    a
}

fn caret_style(app: &WordApp) -> Option<String> {
    app.session.doc.para_at(&app.session.sel.focus).and_then(|p| p.props.style.clone())
}

const ADD_TEXT: [&str; 4] = ["Do Not Show in Table of Contents", "Level 1", "Level 2", "Level 3"];

#[test]
fn add_text_lists_words_items_in_words_order() {
    let h = harness(app("Text"), add_text_items);
    assert_eq!(in_order(&h, &ADD_TEXT), ADD_TEXT);
}

#[test]
fn add_text_checks_do_not_show_on_body_text() {
    let h = harness(app("Text"), add_text_items);
    assert_eq!(checked(&h), ["Do Not Show in Table of Contents"]);
}

#[test]
fn add_text_checks_the_heading_level() {
    for (style, item) in [("Heading 1", "Level 1"), ("Heading 2", "Level 2"), ("Heading 3", "Level 3")] {
        let h = harness(styled(style), add_text_items);
        assert_eq!(checked(&h), [item], "{style}");
    }
}

#[test]
fn add_text_checks_nothing_on_heading_4() {
    let h = harness(styled("Heading 4"), add_text_items);
    assert!(checked(&h).is_empty(), "{:?}", checked(&h));
}

#[test]
fn add_text_level_1_click_applies_heading_1_and_moves_the_check() {
    let mut h = harness(app("Text"), add_text_items);
    h.get_by(|n| n.label().is_some_and(|x| clean(&x) == "Level 1")).click();
    h.run_steps(2);
    assert_eq!(caret_style(h.state()).as_deref(), Some("Heading1"));
    assert_eq!(checked(&h), ["Level 1"]);
}

#[test]
fn add_text_do_not_show_on_a_heading_keeps_its_style() {
    let mut h = harness(styled("Heading 2"), add_text_items);
    h.get_by(|n| n.label().is_some_and(|x| clean(&x) == "Do Not Show in Table of Contents")).click();
    h.run_steps(2);
    assert_eq!(caret_style(h.state()).as_deref(), Some("Heading2"));
    assert_eq!(checked(&h), ["Do Not Show in Table of Contents"]);
}

const OBJECT: [&str; 2] = ["Object…", "Text from File…"];

#[test]
fn object_menu_lists_object_then_text_from_file() {
    let h = harness(app("Text"), object_items);
    assert_eq!(in_order(&h, &OBJECT), OBJECT);
}
