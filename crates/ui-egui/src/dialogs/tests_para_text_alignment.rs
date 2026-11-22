//! Paragraph dialog › Asian Typography: Word's Text alignment box (ECMA-376 §17.3.1.39
//! `w:textAlignment`: Top, Centered, Baseline, Bottom, Auto), and `para.asianTypography`'s
//! `textAlignment`.

use super::paragraph::set_text_alignment;
use super::*;
use wordcraft_doc::props::TextAlignment;
use wordcraft_engine::Session;

fn app_with(text: &str) -> WordApp {
    let mut app = WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    let _ = app.run("document.setText", json!({"text": text}));
    app
}

fn open(app: &mut WordApp) -> Dialog {
    let Some(d) = Dialog::open("paragraph", app) else { panic!("no paragraph dialog") };
    d
}

/// Body paragraph `i`'s own text alignment.
fn own(app: &WordApp, i: usize) -> Option<TextAlignment> {
    let p = app.session.doc.para(wordcraft_doc::StoryRef::Body, &wordcraft_doc::Path::top(i)).expect("paragraph");
    p.props.text_alignment
}

fn set_own(app: &mut WordApp, i: usize, t: TextAlignment) {
    let Ok(p) = app.session.doc.para_mut(wordcraft_doc::StoryRef::Body, &wordcraft_doc::Path::top(i)) else { panic!("paragraph") };
    p.props.text_alignment = Some(t);
}

#[test]
fn a_plain_paragraph_shows_auto() {
    let mut app = app_with("Example");
    let f = para_fields(&open(&mut app));
    assert_eq!(f.get("textAlignment"), Some(&json!("auto")));
}

#[test]
fn the_box_shows_the_paragraphs_value() {
    let mut app = app_with("Example");
    set_own(&mut app, 0, TextAlignment::Top);
    let f = para_fields(&open(&mut app));
    assert_eq!(f.get("textAlignment"), Some(&json!("top")));
}

#[test]
fn picking_centered_writes_it_and_undo_takes_it_back() {
    let mut app = app_with("Example");
    let mut d = open(&mut app);
    set_text_alignment(&mut d, "center");
    assert_eq!(para_fields(&d).get("textAlignment"), Some(&json!("center")));
    apply_paragraph(&mut app, &d);
    assert_eq!(own(&app, 0), Some(TextAlignment::Center));
    let _ = app.run("edit.undo", json!({}));
    assert_eq!(own(&app, 0), None);
}

#[test]
fn an_untouched_box_writes_nothing() {
    let mut app = app_with("Example");
    let d = open(&mut app);
    apply_paragraph(&mut app, &d);
    assert_eq!(own(&app, 0), None);
}

#[test]
fn paragraphs_that_differ_keep_their_own_unless_a_value_is_picked() {
    let mut app = app_with("One\nTwo");
    set_own(&mut app, 0, TextAlignment::Top);
    set_own(&mut app, 1, TextAlignment::Bottom);
    let _ = app.run("select.all", json!({}));
    let d = open(&mut app);
    apply_paragraph(&mut app, &d);
    assert_eq!((own(&app, 0), own(&app, 1)), (Some(TextAlignment::Top), Some(TextAlignment::Bottom)));
    let mut d = open(&mut app);
    set_text_alignment(&mut d, "baseline");
    apply_paragraph(&mut app, &d);
    assert_eq!((own(&app, 0), own(&app, 1)), (Some(TextAlignment::Baseline), Some(TextAlignment::Baseline)));
}

#[test]
fn asian_typography_command_takes_and_returns_text_alignment() {
    let mut app = app_with("Example");
    let r = app.run("para.asianTypography", json!({"textAlignment": "bottom"}));
    assert_eq!(own(&app, 0), Some(TextAlignment::Bottom));
    let Ok(r) = r else { panic!("para.asianTypography failed: {r:?}") };
    assert_eq!(r.pointer("/asianTypography/textAlignment"), Some(&json!("bottom")));
}

#[test]
fn asian_typography_command_rejects_an_unknown_value() {
    let mut app = app_with("Example");
    let r = app.run("para.asianTypography", json!({"textAlignment": "sideways"}));
    assert!(r.is_err(), "{r:?}");
    assert_eq!(own(&app, 0), None);
}
