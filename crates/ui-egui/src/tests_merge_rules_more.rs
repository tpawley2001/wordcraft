//! Mailings › Rules: Word's nine rules, the Insert Word Field dialogs for Ask, Fill-in, Set and
//! Next Record If, and the prompt box FILLIN and ASK show on Update Field.

use serde_json::json;
use wordcraft_doc::StoryRef;
use wordcraft_engine::Session;

use crate::WordApp;
use crate::dialogs::{answer_field_prompt, field_prompt};

fn app() -> WordApp {
    WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default())
}

fn codes(a: &WordApp) -> Vec<String> {
    let (doc, body) = (&a.session.doc, StoryRef::Body);
    doc.para_paths(body)
        .into_iter()
        .filter_map(|p| doc.para(body, &p).cloned())
        .flat_map(|p| p.objects)
        .filter_map(|o| if let wordcraft_doc::para::InlineObject::Field { instr, .. } = o { Some(instr) } else { None })
        .collect()
}

fn body(a: &WordApp) -> String {
    a.session.doc.plain_text(StoryRef::Body)
}

/// Ask, Fill-in, Set Bookmark and Next Record If ask for their input; Merge Sequence # inserts at once.
#[test]
fn new_rules_open_their_dialogs() {
    let mut a = app();
    a.run("mailings.recipients", json!({"csv": "First Name,City\nAda,London"})).unwrap();
    for (rule, id) in [("ASK", "ruleAsk"), ("FILLIN", "ruleFillin"), ("SET", "ruleSet"), ("NEXTIF", "ruleNextIf")] {
        assert_eq!(a.run("mailings.rules", json!({"rule": rule})).unwrap(), json!({"pending": id}), "{rule}");
        assert!(a.dialog.take().is_some(), "{rule}: a dialog is open");
    }
    assert!(codes(&a).is_empty(), "nothing inserted while the dialogs were open");
    assert!(a.run("mailings.rules", json!({"rule": "MERGESEQ"})).unwrap().get("pending").is_none());
    assert_eq!(codes(&a), ["MERGESEQ"]);
}

/// Inserting a FILLIN through Rules shows its prompt at once, as Word does; OK puts the answer in.
#[test]
fn a_new_fillin_asks_at_once() {
    let mut a = app();
    let r = a.run("mailings.rules", json!({"rule": "FILLIN", "prompt": "Your name?", "default": "Ada"})).unwrap();
    assert_eq!(r, json!({"pending": "fieldPrompt"}));
    assert_eq!(codes(&a), [r#"FILLIN "Your name?" \d "Ada""#]);
    assert_eq!(field_prompt(&a), Some(("Your name?".to_string(), "Ada".to_string())));
    answer_field_prompt(&mut a, Some("Grace"));
    assert_eq!(field_prompt(&a), None);
    assert_eq!(body(&a), "Grace");
}

/// F9 over two prompting fields shows two boxes in order, each with its default; Cancel keeps
/// that field's result, and nothing changes until the last box is answered.
#[test]
fn update_field_prompts_each_fillin_and_ask_in_order() {
    let mut a = app();
    a.run("mailings.rules", json!({"rule": "FILLIN", "prompt": "First?", "default": "One"})).unwrap();
    answer_field_prompt(&mut a, Some("A1"));
    a.run("mailings.rules", json!({"rule": "FILLIN", "prompt": "Second?", "default": "Two"})).unwrap();
    answer_field_prompt(&mut a, Some("B1"));
    assert_eq!(body(&a), "A1B1");
    a.run("select.all", json!({})).unwrap();
    assert_eq!(a.run("references.updateFields", json!({})).unwrap(), json!({"pending": "fieldPrompt"}));
    assert_eq!(field_prompt(&a), Some(("First?".to_string(), "One".to_string())));
    answer_field_prompt(&mut a, Some("A2"));
    assert_eq!(body(&a), "A1B1", "nothing changes before the last answer");
    assert_eq!(field_prompt(&a), Some(("Second?".to_string(), "Two".to_string())));
    answer_field_prompt(&mut a, None);
    assert_eq!(field_prompt(&a), None);
    assert_eq!(body(&a), "A2B1");
    // One undo step takes the update back.
    a.run("edit.undo", json!({})).unwrap();
    assert_eq!(body(&a), "A1B1");
}

/// F9 with no FILLIN or ASK in reach updates at once, with no prompt.
#[test]
fn update_field_without_prompting_fields_runs_at_once() {
    let mut a = app();
    a.run("mailings.rules", json!({"rule": "SET", "bookmark": "Rate", "value": "5%"})).unwrap();
    a.run("select.all", json!({})).unwrap();
    assert!(a.run("references.updateFields", json!({})).unwrap().get("pending").is_none());
    assert_eq!(field_prompt(&a), None);
}
