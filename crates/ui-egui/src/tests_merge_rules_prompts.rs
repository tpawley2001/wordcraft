//! Mailings › Rules dialogs and the FILLIN prompt box: what the Insert Word Field forms send, and
//! which field a new FILLIN's prompt box answers.

use serde_json::json;
use wordcraft_doc::StoryRef;
use wordcraft_engine::Session;

use crate::WordApp;
use crate::dialogs::{Dialog, answer_field_prompt, field_prompt};

fn app() -> WordApp {
    WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default())
}

/// A FILLIN inserted before an older one asks only for itself; the older one keeps its answer.
#[test]
fn a_new_fillin_before_another_answers_only_itself() {
    let mut a = app();
    a.run("mailings.rules", json!({"rule": "FILLIN", "prompt": "Later?", "default": "L"})).unwrap();
    answer_field_prompt(&mut a, Some("Kept"));
    a.run("caret.docStart", json!({})).unwrap();
    a.run("mailings.rules", json!({"rule": "FILLIN", "prompt": "Sooner?", "default": "S"})).unwrap();
    assert_eq!(field_prompt(&a), Some(("Sooner?".to_string(), "S".to_string())));
    answer_field_prompt(&mut a, Some("New"));
    assert_eq!(a.session.doc.plain_text(StoryRef::Body), "NewKept");
}

/// Ask's dialog needs a bookmark name before OK; an invalid one is refused with the engine's reason.
#[test]
fn ask_dialog_needs_a_valid_bookmark() {
    let mut a = app();
    a.run("mailings.rules", json!({"rule": "ASK"})).unwrap();
    let Some(Dialog::WordField(mut f)) = a.dialog.take() else { panic!("no Ask dialog") };
    f.prompt = "Who?".into();
    assert!(f.params().is_none(), "OK waits for a bookmark name");
    f.bookmark = "two words".into();
    let refused = a.run("mailings.rules", f.params().unwrap());
    assert!(refused.is_err_and(|e| e.contains("bookmark")));
    // Next Record If carries its comparison.
    a.run("mailings.rules", json!({"rule": "NEXTIF"})).unwrap();
    let Some(Dialog::WordField(mut f)) = a.dialog.take() else { panic!("no Next Record If dialog") };
    (f.field, f.op) = ("City".into(), "isNotBlank".into());
    a.run("mailings.rules", f.params().unwrap()).unwrap();
    let codes: Vec<String> = a
        .session
        .doc
        .para_paths(StoryRef::Body)
        .into_iter()
        .filter_map(|p| a.session.doc.para(StoryRef::Body, &p).cloned())
        .flat_map(|p| p.objects)
        .filter_map(|o| if let wordcraft_doc::para::InlineObject::Field { instr, .. } = o { Some(instr) } else { None })
        .collect();
    assert_eq!(codes, [r#"NEXTIF { MERGEFIELD City } <> """#]);
}
