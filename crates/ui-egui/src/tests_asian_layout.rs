//! Home › Paragraph › Asian Layout: the menu opens the Fit Text dialog on the selected text, and
//! its OK sets fit text there.

use crate::WordApp;
use egui_kittest::kittest::Queryable;
use serde_json::json;
use wordcraft_doc::Pos;

fn harness(a: WordApp) -> egui_kittest::Harness<'static, WordApp> {
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1600.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(3);
    h
}

#[test]
fn fit_text_from_the_asian_layout_menu_fits_the_selection() {
    let mut a = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("alpha beta gamma")), Default::default());
    a.run("select.range", json!({"anchor": Pos::body(0, 6), "focus": Pos::body(0, 10)})).unwrap();
    let mut h = harness(a);
    h.get_by_label("Asian Layout").click();
    h.run_steps(2);
    h.get_by_label("Fit Text…").click();
    h.run_steps(2);
    assert!(matches!(h.state().dialog, Some(crate::dialogs::Dialog::FitText { has: false, .. })), "the dialog opened");
    h.get_by_label("OK").click();
    h.run_steps(2);
    assert!(h.state().dialog.is_none(), "OK closes the dialog");
    let para = h.state().session.doc.para_at(&Pos::body(0, 0)).unwrap();
    assert!(para.props_of_char(7).fit_text.is_some_and(|f| f.width > 0.0), "the selection has fit text");
    assert!(para.props_of_char(2).fit_text.is_none(), "text outside it doesn't");
}
