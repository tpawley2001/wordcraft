//! Insert › Page Number › Remove Page Numbers takes away the paragraphs the Page Number menu put
//! into the caret section's headers and footers, and nothing else, as Word does.
use serde_json::{Value, json};
use wordcraft_doc::{CharProps, Document, InlineObject, Paragraph, StoryRef, para_block};

use crate::Session;

fn run(s: &mut Session, id: &str, v: Value) -> Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn part_fields(s: &mut Session, id: u64) -> (String, Vec<String>) {
    let doc = run(s, "document.inspect", json!({}));
    let part = doc["parts"].as_array().unwrap().iter().find(|p| p["id"] == id).cloned().unwrap_or_else(|| panic!("part {id} listed"));
    let codes = part["fields"].as_array().map(|f| f.iter().map(|x| x["code"].as_str().unwrap_or_default().to_string()).collect()).unwrap_or_default();
    (part["text"].as_str().unwrap_or_default().to_string(), codes)
}

fn session() -> Session {
    Session::new(Document::from_text("Body text"))
}

#[test]
fn removes_each_menu_page_number_in_header_and_footer() {
    for (position, align, format) in [("bottom", "center", None), ("top", "right", None), ("bottom", "left", Some("x of y"))] {
        let mut s = session();
        let mut v = json!({"position": position, "align": align});
        if let Some(f) = format {
            v["format"] = json!(f);
        }
        let id = run(&mut s, "insert.pageNumber", v)["story"].as_u64().unwrap();
        let out = run(&mut s, "insert.removePageNumbers", json!({}));
        assert_eq!(out["removed"], 1, "{position} {align} {format:?}");
        let (text, codes) = part_fields(&mut s, id);
        assert_eq!((text.trim(), codes.len()), ("", 0), "{position} {align} {format:?}: no number left");
        let blocks = s.doc.story(StoryRef::Part(u32::try_from(id).unwrap())).unwrap();
        assert_eq!(blocks.len(), 1, "an emptied part keeps one empty paragraph");
    }
}

#[test]
fn removes_header_and_footer_numbers_together() {
    let mut s = session();
    let top = run(&mut s, "insert.pageNumber", json!({"position": "top", "align": "right"}))["story"].as_u64().unwrap();
    let bottom = run(&mut s, "insert.pageNumber", json!({"position": "bottom", "align": "center"}))["story"].as_u64().unwrap();
    assert_eq!(run(&mut s, "insert.removePageNumbers", json!({}))["removed"], 2);
    assert!(part_fields(&mut s, top).1.is_empty());
    assert!(part_fields(&mut s, bottom).1.is_empty());
}

#[test]
fn keeps_the_users_own_text_and_fields() {
    let mut s = session();
    let id = run(&mut s, "insert.pageNumber", json!({"position": "bottom", "align": "center"}))["story"].as_u64().unwrap();
    let story = StoryRef::Part(u32::try_from(id).unwrap());
    // The user's own footer line: text with a PAGE field inside it.
    let mut own = Paragraph::with_text("Confidential - page ", CharProps::default()).styled("Footer");
    let at = own.len();
    let page = InlineObject::Field {
        instr: "PAGE".into(),
        result: "1".into(),
        locked: false,
        dirty: false,
        code: false,
        form: String::new(),
        code_paras: None,
    };
    own.insert_object(at, page, &CharProps::default()).unwrap();
    s.doc.story_mut(story).unwrap().insert(0, para_block(own));
    assert_eq!(run(&mut s, "insert.removePageNumbers", json!({}))["removed"], 1);
    let (text, codes) = part_fields(&mut s, id);
    assert!(text.starts_with("Confidential - page "), "{text:?}");
    assert_eq!(codes, ["PAGE"], "the user's PAGE stays");
    assert_eq!(s.doc.story(story).unwrap().len(), 1, "only the menu's paragraph went");
}

#[test]
fn nothing_to_remove_changes_nothing() {
    let mut s = session();
    let before = s.doc.clone();
    assert_eq!(run(&mut s, "insert.removePageNumbers", json!({}))["removed"], 0);
    assert!(s.doc == before, "document unchanged");
}

#[test]
fn removal_is_one_undo_step() {
    let mut s = session();
    let id = run(&mut s, "insert.pageNumber", json!({"position": "top", "align": "right"}))["story"].as_u64().unwrap();
    let bottom = run(&mut s, "insert.pageNumber", json!({"position": "bottom", "align": "center"}))["story"].as_u64().unwrap();
    run(&mut s, "insert.removePageNumbers", json!({}));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(part_fields(&mut s, id).1, ["PAGE"]);
    assert_eq!(part_fields(&mut s, bottom).1, ["PAGE"]);
}
