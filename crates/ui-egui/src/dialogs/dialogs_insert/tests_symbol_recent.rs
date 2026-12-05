//! Symbol dialog: a recently used symbol picked in an ASCII from: mode stays selected.

use super::symbol::SymbolFrom;
use super::*;

fn app() -> WordApp {
    WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("one\ntwo")), Default::default())
}

#[test]
fn picking_a_recent_symbol_in_ascii_mode_keeps_it_selected() {
    let a = app();
    let mut f = SymbolForm::new(&a, 0);
    f.set_from(SymbolFrom::AsciiDecimal);
    // Ā has no Windows-1252 byte: the mode switches to Unicode (hex) and Ā stays selected.
    // (Ā is in every Latin text font, so the test needs no symbol font installed.)
    f.pick_recent("Arial", 'Ā');
    assert_eq!(f.selected, Some('Ā'));
    assert_eq!(f.from, SymbolFrom::UnicodeHex);
    // Same font, ASCII mode again: Ā still switches the mode back to Unicode (hex).
    f.set_from(SymbolFrom::AsciiDecimal);
    f.pick_recent("Arial", 'Ā');
    assert_eq!((f.selected, f.from), (Some('Ā'), SymbolFrom::UnicodeHex));
    // ½ has an ASCII code: the mode stays.
    f.set_from(SymbolFrom::AsciiDecimal);
    f.pick_recent("", '½');
    assert_eq!(f.from, SymbolFrom::AsciiDecimal);
    assert_eq!(f.selected, Some('½'));
    assert_eq!(f.code, "189");
}

/// #9004: inserting a recent symbol twice inserts the same symbol (and its font) both times even
/// after `remember_symbol` moves it to the front of the row. (This dialog's recent cells are
/// picked by value, so the form keeps the pick; the test guards that.)
#[test]
fn enter_twice_on_recent_symbol_tile_inserts_same_symbol_and_font() {
    let mut a = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), Default::default());
    // Put © with Source Sans 3 at index 1 behind © with DejaVu Sans at index 0 so both character
    // identity and font identity are tested when the second tile moves to the front.
    remember_symbol(&mut a, "©", "Source Sans 3");
    remember_symbol(&mut a, "©", "DejaVu Sans");
    let mut f = SymbolForm::new(&a, 0);
    let second = a.ui.recent_symbols.get(1).cloned().expect("two recent symbols");
    assert_eq!((second.ch.as_str(), second.font.as_str()), ("©", "Source Sans 3"));
    f.pick_recent(&second.font, '©');
    for press in 1..=2 {
        let p = f.params().expect("a symbol is picked");
        a.run("insert.symbol", p).unwrap();
        remember_symbol(&mut a, "©", &f.font.clone());
        let text = a.session.doc.plain_text(wordcraft_doc::StoryRef::Body);
        assert_eq!(text.chars().count(), press, "insert #{press} inserts one symbol: {text:?}");
    }
    let text = a.session.doc.plain_text(wordcraft_doc::StoryRef::Body);
    assert!(text.starts_with("©©"), "both inserts insert ©: {text:?}");
    let para = a.session.doc.body.first().and_then(|b| b.as_para()).unwrap();
    assert_eq!(para.props_of_char(0).font.as_deref(), Some("Source Sans 3"), "first insert uses Source Sans 3");
    assert_eq!(para.props_of_char("©".len()).font.as_deref(), Some("Source Sans 3"), "second insert keeps Source Sans 3");
}
