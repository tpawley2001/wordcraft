//! File › Options › Advanced › Prompt to update style: clicking the paragraph's own style in the
//! Styles pane, with the paragraph reformatted, asks whether to update the style or reapply it.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::json;
use wordcraft_doc::{Document, Pos, StoryRef};

use crate::WordApp;
use crate::dialogs::Dialog;

/// "Hello" in Heading 1 with a direct 36 pt left indent; Prompt to update style set to `on`. Only
/// the Styles pane and the dialogs are drawn, so each style name labels one node.
fn harness(on: bool) -> Harness<'static, WordApp> {
    let mut app = WordApp::new(wordcraft_engine::Session::new(Document::from_text("Hello")), crate::Services::default());
    let p = app.session.doc.para_mut(StoryRef::Body, &Pos::body(0, 0).path).unwrap();
    p.props.style = Some("Heading1".into());
    p.props.indent_left = Some(36.0);
    app.run("file.options", json!({"promptUpdateStyle": on})).unwrap();
    app.session.sel = wordcraft_engine::Selection::caret(Pos::body(0, 2));
    // The pane writes in the interface fonts, which take effect the frame after they are set.
    let mut fonts = false;
    let mut h = Harness::builder().with_size(egui::vec2(900.0, 1200.0)).build_ui_state(
        move |ui, app: &mut WordApp| {
            if !fonts {
                crate::theme::install_fonts(ui.ctx());
                fonts = true;
                return;
            }
            super::styles(app, ui);
            let ctx = ui.ctx().clone();
            crate::dialogs::show(app, &ctx);
        },
        app,
    );
    h.run_steps(4);
    h
}

fn indent(app: &WordApp) -> Option<f32> {
    app.session.doc.para_at(&Pos::body(0, 0)).and_then(|p| p.props.indent_left)
}

fn heading_indent(app: &WordApp) -> Option<f32> {
    app.session.doc.styles.para_style_props("Heading1").0.indent_left
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn ok_updates_the_style_to_match() {
    let mut h = harness(true);
    h.get_by_label("Heading 1").click();
    h.run_steps(4);
    assert!(matches!(h.state().dialog, Some(Dialog::UpdateStylePrompt { .. })), "the prompt opens");
    h.get_by_label("OK").click();
    h.run_steps(4);
    assert!(h.state().dialog.is_none(), "OK closes it");
    assert_eq!(heading_indent(h.state()), Some(36.0), "Heading 1 takes the paragraph's indent");
    assert_eq!(h.state().session.doc.para_at(&Pos::body(0, 0)).unwrap().props.style.as_deref(), Some("Heading1"));
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn reapply_and_automatically_update() {
    let mut h = harness(true);
    h.get_by_label("Heading 1").click();
    h.run_steps(4);
    h.get_by_label("Reapply the formatting of the style to the selection?").click();
    h.run_steps(2);
    h.get_by_label("Automatically update the style from now on").click();
    h.run_steps(2);
    h.get_by_label("OK").click();
    h.run_steps(4);
    assert_eq!(indent(h.state()), None, "the direct indent is gone");
    assert_ne!(heading_indent(h.state()), Some(36.0), "the style is unchanged");
    assert!(h.state().session.doc.styles.get("Heading1").unwrap().auto_redefine, "Automatically update is on");
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn cancel_changes_nothing() {
    let mut h = harness(true);
    let before = serde_json::to_value(&*h.state().session.doc.styles).unwrap();
    h.get_by_label("Heading 1").click();
    h.run_steps(4);
    h.get_by_label("Cancel").click();
    h.run_steps(4);
    assert!(h.state().dialog.is_none());
    assert_eq!(indent(h.state()), Some(36.0));
    assert_eq!(serde_json::to_value(&*h.state().session.doc.styles).unwrap(), before);
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn option_off_reapplies_without_asking() {
    let mut h = harness(false);
    h.get_by_label("Heading 1").click();
    h.run_steps(4);
    assert!(h.state().dialog.is_none(), "no prompt");
    assert_eq!(indent(h.state()), None, "the style is reapplied");
}
