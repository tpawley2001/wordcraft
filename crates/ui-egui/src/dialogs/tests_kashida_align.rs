//! Paragraph dialog › Alignment: Justify Low, Justify Medium and Justify High (Arabic kashida
//! justification), listed for Arabic-script editing and right-to-left paragraphs, as in Word.

use super::*;
use wordcraft_doc::props::{Align, Kashida, ParaProps};
use wordcraft_engine::Session;

fn arabic_app() -> WordApp {
    let mut app = WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    let _ = app.run("document.setText", json!({"text": "نص عربي طويل"}));
    app
}

fn own_props(app: &WordApp) -> ParaProps {
    app.session.doc.para_at(&app.session.sel.focus).map(|p| p.props.clone()).unwrap_or_default()
}

fn dialog_align(app: &mut WordApp) -> String {
    let Some(Dialog::Paragraph { align, .. }) = Dialog::open("paragraph", app) else { panic!("no paragraph dialog") };
    align
}

fn values(rtl: bool, lang: Option<&str>, current: &str) -> Vec<&'static str> {
    super::paragraph::alignment_choices(rtl, lang, current).into_iter().map(|(v, _)| v).collect()
}

#[test]
fn dialog_shows_the_paragraphs_kashida_level() {
    for value in ["justifyLow", "justifyMedium", "justifyHigh", "justify"] {
        let mut app = arabic_app();
        let _ = app.run("para.align", json!({"value": value}));
        assert_eq!(dialog_align(&mut app), value);
    }
}

#[test]
fn ok_with_a_kashida_entry_sets_the_level() {
    for (choice, want) in
        [("justifyLow", Some(Kashida::Low)), ("justifyMedium", Some(Kashida::Medium)), ("justifyHigh", Some(Kashida::High)), ("justify", None)]
    {
        let mut app = arabic_app();
        let _ = app.run("para.align", json!({"value": "justifyHigh"}));
        let Some(mut d) = Dialog::open("paragraph", &mut app) else { panic!("no paragraph dialog") };
        if let Dialog::Paragraph { align, .. } = &mut d {
            *align = choice.to_string();
        }
        apply_paragraph(&mut app, &d);
        let p = own_props(&app);
        assert_eq!(p.align, Some(Align::Justify), "{choice}");
        assert_eq!(p.kashida, want, "{choice}");
    }
}

#[test]
fn ok_unchanged_keeps_the_kashida_level() {
    let mut app = arabic_app();
    let _ = app.run("para.align", json!({"value": "justifyMedium"}));
    let Some(d) = Dialog::open("paragraph", &mut app) else { panic!("no paragraph dialog") };
    apply_paragraph(&mut app, &d);
    assert_eq!(own_props(&app).kashida, Some(Kashida::Medium));
}

#[test]
fn kashida_entries_are_listed_for_arabic_script_or_right_to_left_only() {
    let plain = vec!["left", "center", "right", "justify"];
    let arabic = vec!["left", "center", "right", "justify", "justifyLow", "justifyMedium", "justifyHigh"];
    assert_eq!(values(false, Some("en-US"), "left"), plain);
    assert_eq!(values(false, None, "justify"), plain);
    assert_eq!(values(false, Some("fr-FR"), "center"), plain);
    for lang in ["ar-SA", "ar-EG", "fa-IR", "ur-PK"] {
        assert_eq!(values(false, Some(lang), "left"), arabic, "{lang}");
    }
    // A right-to-left paragraph, or one that already has a level, lists them whatever the language.
    assert_eq!(values(true, Some("en-US"), "left"), arabic);
    assert_eq!(values(false, Some("en-US"), "justifyHigh"), arabic);
}

#[test]
fn kashida_entries_use_words_labels() {
    let labels: Vec<&str> = super::paragraph::alignment_choices(false, Some("ar-SA"), "left").into_iter().map(|(_, l)| l).collect();
    assert_eq!(&labels[4..], ["Justify Low", "Justify Medium", "Justify High"]);
}
