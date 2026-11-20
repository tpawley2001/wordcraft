//! Copy Formatting and Paste Formatting run from the Navigation pane's search box, while the box
//! keeps Mod+C and Mod+V (Copy and Paste) for its own text (#4510).

type H = egui_kittest::Harness<'static, crate::WordApp>;

fn harness() -> H {
    let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("Bold plain")), crate::Services::default());
    app.run("select.text", serde_json::json!({"text": "Bold"})).unwrap();
    app.run("format.bold", serde_json::json!({})).unwrap();
    app.run("view.navigationPane", serde_json::json!({"value": true})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut crate::WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    );
    h.run_steps(4);
    h
}

fn press(h: &mut H, key: egui::Key, modifiers: egui::Modifiers) {
    h.input_mut().events.push(egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers });
    h.run_steps(2);
}

fn bold(h: &mut H) -> serde_json::Value {
    h.state_mut().run("format.state", serde_json::json!({})).unwrap()["bold"].clone()
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn copy_formatting_and_paste_formatting_reach_the_document_from_the_search_box() {
    let mut h = harness();
    h.state_mut().nav_search_focus = true;
    h.run_steps(2);
    assert!(h.ctx.text_edit_focused() && !h.state().canvas.focused, "the search box has the keyboard");
    let mod_shift = egui::Modifiers { shift: true, ..egui::Modifiers::COMMAND };
    press(&mut h, egui::Key::C, egui::Modifiers::COMMAND);
    assert!(h.state().session.copied_format.is_none(), "Mod+C stays with the field");
    press(&mut h, egui::Key::C, mod_shift);
    assert!(h.state().session.copied_format.is_some(), "Mod+Shift+C copied the selection's formatting");
    h.state_mut().run("select.text", serde_json::json!({"text": "plain"})).unwrap();
    h.state_mut().nav_search_focus = true;
    h.run_steps(2);
    assert!(h.ctx.text_edit_focused(), "the search box has the keyboard again");
    assert_eq!(bold(&mut h), serde_json::json!(false), "the target is plain before the paste");
    press(&mut h, egui::Key::V, egui::Modifiers::COMMAND);
    assert_eq!(bold(&mut h), serde_json::json!(false), "Mod+V stays with the field");
    press(&mut h, egui::Key::V, mod_shift);
    assert_eq!(bold(&mut h), serde_json::json!(true), "Mod+Shift+V pasted the formatting onto the target");
    assert_eq!(h.state().session.doc.plain_text(wordcraft_doc::StoryRef::Body).trim(), "Bold plain", "the text is unchanged");
    assert!(h.ctx.text_edit_focused(), "the search box keeps the keyboard");
}
