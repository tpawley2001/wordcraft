//! The suite's hidden extras (`crate::eggs`): typing "Go Pirates" or "Hillyard" on the page
//! shows a status line with pirate speak on, and never changes what was typed.

use serde_json::json;

use super::canvas_harness;

fn body(h: &egui_kittest::Harness<'static, crate::WordApp>) -> String {
    h.state().session.doc.plain_text(wordcraft_doc::StoryRef::Body)
}

fn status(h: &egui_kittest::Harness<'static, crate::WordApp>) -> String {
    h.state().status_msg.as_ref().map(|(m, _)| m.clone()).unwrap_or_default()
}

#[test]
fn typing_go_pirates_cheers_in_the_status_bar_and_keeps_the_text() {
    let mut h = canvas_harness();
    assert!(h.state().ui.pirate_speak);
    for c in " Go Pirates".chars() {
        h.event(egui::Event::Text(c.to_string()));
    }
    h.run_steps(2);
    assert_eq!(body(&h), "Hello Go Pirates", "the typed text is untouched");
    assert!(status(&h).contains("Go Pirates!"), "{:?}", status(&h));
}

#[test]
fn without_pirate_speak_typing_is_just_typing() {
    let mut h = canvas_harness();
    h.state_mut().ui.pirate_speak = false;
    h.event(egui::Event::Text(" Hillyard".into()));
    h.run_steps(2);
    assert_eq!(body(&h), "Hello Hillyard");
    assert!(!status(&h).contains("Great Northern"), "{:?}", status(&h));
}

#[test]
fn the_hillyard_log_opens_from_the_about_box() {
    use egui_kittest::kittest::Queryable;
    let mut h = canvas_harness();
    h.state_mut().run("ui.dialog", json!({"name": "about"})).unwrap();
    h.run_steps(3);
    assert!(h.query_by_label(crate::eggs::LOG_HEADING).is_none());
    for _ in 0..crate::eggs::LOG_CLICKS {
        h.get_by_label(crate::brand::APP_NAME).click();
        h.run_steps(2);
    }
    h.get_by_label(crate::eggs::LOG_HEADING);
}
