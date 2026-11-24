//! Find and Replace › More: Sounds like (English) and Find all word forms (English).

use crate::Session;
use serde_json::{Value, json};
use wordcraft_doc::{Document, StoryRef};

fn session(text: &str) -> Session {
    let mut s = Session::new(Document::new());
    s.run("document.setText", &json!({"text": text})).unwrap();
    s
}

fn count(s: &mut Session, query: &str, option: &str) -> u64 {
    let mut params = json!({"text": query, "matchCase": false, "wholeWord": false, "wildcards": false, "regex": false});
    params[option] = Value::Bool(true);
    s.run("edit.find", &params).unwrap()["count"].as_u64().unwrap()
}

fn replace_all(s: &mut Session, query: &str, with: &str) -> String {
    let params = json!({"text": query, "with": with, "allWordForms": true, "matchCase": false, "wildcards": false, "regex": false});
    s.run("edit.replaceAll", &params).unwrap();
    s.doc.plain_text(StoryRef::Body)
}

#[test]
fn sounds_like_finds_words_with_the_same_sound() {
    for (text, query, expected) in
        [("Smith met Smyth and Schmidt", "Smith", 3), ("their house is there, they said", "their", 2), ("Robert and Rupert, not Rubin", "robert", 2)]
    {
        let mut s = session(text);
        assert_eq!(count(&mut s, query, "soundsLike"), expected, "{text} / {query}");
    }
}

#[test]
fn soundex_codes() {
    for (word, code) in
        [("Ashcraft", b"A261"), ("Pfister", b"P236"), ("Tymczak", b"T522"), ("Honeyman", b"H555"), ("Robert", b"R163"), ("Rupert", b"R163")]
    {
        assert_eq!(crate::cmd::find_forms::soundex(word), Some(*code), "{word}");
    }
    assert_eq!(crate::cmd::find_forms::soundex("123"), None);
}

#[test]
fn all_word_forms_finds_every_form() {
    let text = "She sits. He sat. They are sitting. A seat.";
    for query in ["sit", "sat"] {
        let mut s = session(text);
        assert_eq!(count(&mut s, query, "allWordForms"), 3, "{query}");
    }
    let mut s = session("Two mice and one Mouse");
    assert_eq!(count(&mut s, "mouse", "allWordForms"), 2);
    let mut s = session("He stopped, stops and is stopping");
    assert_eq!(count(&mut s, "stop", "allWordForms"), 3);
}

#[test]
fn all_word_forms_replace_keeps_the_form() {
    let mut s = session("She sits. He sat. They are sitting. A seat.");
    assert_eq!(replace_all(&mut s, "sit", "stand").trim_end(), "She stands. He stood. They are standing. A seat.");
    let mut s = session("Sits");
    assert_eq!(replace_all(&mut s, "sit", "stand").trim_end(), "Stands");
}
