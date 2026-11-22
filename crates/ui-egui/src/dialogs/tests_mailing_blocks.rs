//! Mailings › Address Block and Greeting Line open Word's Insert Address Block and Insert
//! Greeting Line dialogs; OK inserts the field the choices make, Cancel nothing.

use super::*;
use egui_kittest::kittest::{By, Queryable};
use wordcraft_doc::StoryRef;
use wordcraft_doc::para::InlineObject;
use wordcraft_engine::Session;

fn harness() -> egui_kittest::Harness<'static, WordApp> {
    let mut app = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Hello")), crate::Services::default());
    app.run("caret.docEnd", json!({})).unwrap();
    app.run("mailings.recipients", json!({"csv": "Title,First Name,Last Name,Country\nMr,Joshua,Randall,France"})).unwrap();
    app.dialog = None;
    app.ui.tab = "Mailings".into();
    let mut h = egui_kittest::Harness::builder()
        .with_size(egui::vec2(1800.0, 1000.0))
        .with_context_setup(|ctx| ctx.set_fonts(crate::theme::font_definitions(false, false)))
        .build_ui_state(
            |ui, app: &mut WordApp| {
                let ctx = ui.ctx().clone();
                app.logic(&ctx);
                app.ui(ui);
            },
            app,
        );
    h.run_steps(3);
    h
}

/// The body's field codes, in order.
fn codes(app: &WordApp) -> Vec<String> {
    let (doc, body) = (&app.session.doc, StoryRef::Body);
    doc.para_paths(body)
        .into_iter()
        .filter_map(|p| doc.para(body, &p).cloned())
        .flat_map(|p| p.objects)
        .filter_map(|o| if let InlineObject::Field { instr, .. } = o { Some(instr) } else { None })
        .collect()
}

/// Clicks the ribbon's big button whose name starts with `word` (its label is on two lines).
fn click_ribbon(h: &mut egui_kittest::Harness<'static, WordApp>, word: &str, rest: &str) {
    let (w, r) = (word.to_string(), rest.to_string());
    let node = h
        .query_all(By::new().predicate(move |n| n.label().is_some_and(|l| l.starts_with(w.as_str()) && l.contains(r.as_str()))))
        .next()
        .unwrap_or_else(|| panic!("no {word} {rest} button"));
    node.click();
    h.run_steps(3);
}

fn open_dialog(h: &mut egui_kittest::Harness<'static, WordApp>, name: &str) {
    h.state_mut().run("ui.dialog", json!({"name": name})).unwrap();
    h.run_steps(3);
}

#[test]
fn address_block_button_opens_the_dialog() {
    let mut h = harness();
    click_ribbon(&mut h, "Address", "Block");
    assert!(matches!(h.state().dialog, Some(Dialog::AddressBlock { .. })), "{:?}", h.state().dialog.as_ref().map(Dialog::name));
    assert!(codes(h.state()).is_empty(), "opening the dialog inserts nothing");
    assert!(h.query_all_by_label_contains("Joshua Randall").next().is_some(), "the preview shows the recipient");
}

#[test]
fn greeting_line_button_opens_the_dialog() {
    let mut h = harness();
    click_ribbon(&mut h, "Greeting", "Line");
    assert!(matches!(h.state().dialog, Some(Dialog::GreetingLine { .. })), "{:?}", h.state().dialog.as_ref().map(Dialog::name));
    assert!(codes(h.state()).is_empty(), "opening the dialog inserts nothing");
}

/// Opens the drop-down named `name` and picks `item` in it.
fn pick(h: &mut egui_kittest::Harness<'static, WordApp>, name: &str, item: &str) {
    h.get_by_label(name).click();
    h.run_steps(3);
    let node = h.query_all_by_label(item).last().unwrap_or_else(|| panic!("no {item} in {name}"));
    node.click();
    h.run_steps(3);
}

#[test]
fn greeting_ok_inserts_the_chosen_format() {
    let mut h = harness();
    open_dialog(&mut h, "greetingLine");
    h.get_by_label("Cancel").click();
    h.run_steps(3);
    assert!(h.state().dialog.is_none() && codes(h.state()).is_empty(), "Cancel inserts nothing");

    open_dialog(&mut h, "greetingLine");
    pick(&mut h, "Greeting line format: salutation", "To");
    pick(&mut h, "Greeting line format: name", "Joshua");
    pick(&mut h, "Greeting line format: punctuation", ":");
    assert!(h.query_all_by_label("To Joshua:").next().is_some(), "the preview follows the choices");
    h.get_by_label("OK").click();
    h.run_steps(3);
    assert!(h.state().dialog.is_none());
    let codes = codes(h.state());
    assert_eq!(codes.len(), 1, "{codes:?}");
    assert!(codes[0].starts_with("GREETINGLINE") && codes[0].contains("<<_BEFORE_ To >><<_FIRST0_>><<_AFTER_ :>>"), "{codes:?}");
}

#[test]
fn address_block_ok_writes_country_options() {
    let mut h = harness();
    open_dialog(&mut h, "addressBlock");
    h.get_by_label("Never include the country/region").click();
    h.run_steps(3);
    h.get_by_label("OK").click();
    h.run_steps(3);
    let codes = codes(h.state());
    assert_eq!(codes.len(), 1, "{codes:?}");
    assert!(codes[0].starts_with("ADDRESSBLOCK") && codes[0].contains("\\c 0"), "{codes:?}");
    assert!(!codes[0].contains("_COUNTRY_"), "{codes:?}");
}
