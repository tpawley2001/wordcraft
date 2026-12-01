//! A typographic apostrophe (`\u{2019}`, as AutoCorrect types it) is part of the word at the caret like
//! a straight one, for character formats, double-click and the thesaurus (#6517).

use serde_json::json;
use wordcraft_doc::{CharProps, Paragraph, Pos, StoryRef};

use super::{run, s};

#[test]
fn word_at_takes_a_typographic_apostrophe_like_a_straight_one() {
    // Byte offsets: `\u{2019}` is three bytes. Word: `don\u{2019}t ` (#6517).
    let p = Paragraph::with_text("don\u{2019}t stop", CharProps::default());
    assert_eq!(p.word_at(1), (0, 8));
    assert_eq!(p.word_at(2), (0, 8));
    let p = Paragraph::with_text("the dogs\u{2019} bone", CharProps::default());
    assert_eq!(p.word_at(5), (4, 12));
    let p = Paragraph::with_text("\u{2019}tis here", CharProps::default());
    assert_eq!(p.word_at(3), (0, 7));
    assert_eq!(p.word_at(4), (0, 7));
    let p = Paragraph::with_text("well-known", CharProps::default());
    assert_eq!(p.word_at(1), (0, 4));
}

#[test]
fn bold_at_a_caret_takes_a_word_with_a_typographic_apostrophe() {
    // Word bolds `don\u{2019}t` and `dogs\u{2019}` whole: `\u{2019}` is part of the word like `'` (#6517).
    let bold_word = |text: &str, caret: usize| {
        let mut s = s();
        run(&mut s, "text.insert", json!({"text": text}));
        run(&mut s, "caret.set", json!({"pos": {"story": "body", "path": [0], "off": caret}}));
        run(&mut s, "format.bold", json!({}));
        let p = s.doc.para_at(&Pos::body(0, 0)).unwrap().clone();
        p.text.char_indices().filter(|&(i, _)| p.props_of_char(i).bold == Some(true)).map(|(_, c)| c).collect::<String>()
    };
    assert_eq!(bold_word("don\u{2019}t stop", 1), "don\u{2019}t");
    assert_eq!(bold_word("the dogs\u{2019} bone", 5), "dogs\u{2019}");
    assert_eq!(bold_word("\u{2019}tis here", 3), "\u{2019}tis");
}

#[test]
fn select_word_takes_a_typographic_apostrophe() {
    let mut s = s();
    run(&mut s, "text.insert", json!({"text": "don\u{2019}t stop"}));
    run(&mut s, "caret.set", json!({"pos": {"story": "body", "path": [0], "off": 1}}));
    run(&mut s, "select.word", json!({}));
    let (a, b) = s.sel.ordered();
    assert_eq!((a.off, b.off), (0, 8), "`don\u{2019}t ` with its trailing space, as Word selects it (#6517)");
}

#[test]
fn thesaurus_at_a_caret_looks_up_a_quoted_word_without_its_quotes() {
    // The word unit now takes `\u{2019}`, so `\u{2018}good\u{2019}` gives `good\u{2019}`; the lookup drops enclosing quotes.
    let mut s = s();
    run(&mut s, "text.insert", json!({"text": "a \u{2018}good\u{2019} day"}));
    run(&mut s, "caret.set", json!({"pos": {"story": "body", "path": [0], "off": 6}}));
    let r = run(&mut s, "review.thesaurus", json!({}));
    assert_eq!(r["word"], json!("good"));
    assert!(r["synonyms"].as_array().is_some_and(|a| !a.is_empty()), "{r}");
}

#[test]
fn a_synonym_replaces_the_word_and_keeps_its_quotes() {
    // The range a chosen synonym replaces (the context menu's): the word without its quotes or the
    // space after it, while an apostrophe inside a word stays part of it (#6517).
    let word = |text: &str, caret: usize| {
        let mut s = s();
        run(&mut s, "text.insert", json!({"text": text, "raw": true}));
        run(&mut s, "caret.set", json!({"pos": {"story": "body", "path": [0], "off": caret}}));
        let (a, b) = crate::cmd::review::thesaurus_word(&s).unwrap();
        s.set_selection(crate::Selection { anchor: a, focus: b });
        run(&mut s, "text.insert", json!({"text": "fine", "raw": true}));
        s.doc.plain_text(StoryRef::Body)
    };
    assert_eq!(word("a \u{2018}good\u{2019} day", 6), "a \u{2018}fine\u{2019} day");
    assert_eq!(word("a 'good' day", 4), "a 'fine' day");
    assert_eq!(word("a good day", 3), "a fine day");
    assert_eq!(word("don\u{2019}t go", 1), "fine go");
}
