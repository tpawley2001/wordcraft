//! Insert › Table › Quick Tables lists Word's nine built-in tables in the gallery's order.
use super::*;
use egui_kittest::kittest::{NodeT, Queryable};
use wordcraft_engine::Session;

const BUILT_INS: [&str; 9] =
    ["Calendar 1", "Calendar 2", "Calendar 3", "Calendar 4", "Double Table", "Matrix", "Tabular List", "With Subheads 1", "With Subheads 2"];

#[test]
fn quick_tables_lists_the_nine_built_ins_in_order() {
    let app = crate::WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    let mut h = egui_kittest::Harness::builder()
        .with_size(egui::vec2(320.0, 600.0))
        .build_ui_state(|ui, app: &mut crate::WordApp| super::insert::quick_tables_items(ui, app), app);
    h.run_steps(2);
    // A menu item's label carries its (empty) shortcut text: the shortest label holding the name.
    let top = |h: &egui_kittest::Harness<'_, crate::WordApp>, n: &str| {
        h.query_all_by_label_contains(n)
            .min_by_key(|x| x.accesskit_node().label().map(|l| l.len()).unwrap_or(usize::MAX))
            .map(|x| x.rect().min.y)
            .unwrap_or_else(|| panic!("{n} is in the menu"))
    };
    let tops: Vec<f32> = BUILT_INS.iter().map(|n| top(&h, n)).collect();
    assert!(tops.windows(2).all(|w| w[0] < w[1]), "top to bottom in Word's order: {tops:?}");
}
