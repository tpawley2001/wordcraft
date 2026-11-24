//! Arabic Justify Low, Justify Medium and Justify High (`w:jc` `lowKashida`, `mediumKashida`,
//! `highKashida`) from `para.align`: the paragraph is justified with that kashida level; plain
//! Justify and every other alignment clear the level.

use crate::Session;
use serde_json::json;
use wordcraft_doc::Document;
use wordcraft_doc::props::{Align, Kashida, ParaProps};

fn session() -> Session {
    let mut s = Session::new(Document::new());
    s.run("document.setText", &json!({"text": "نص عربي طويل"})).unwrap();
    s
}

fn props(s: &Session) -> ParaProps {
    s.doc.para_at(&s.sel.focus).map(|p| p.props.clone()).unwrap_or_default()
}

#[test]
fn para_align_sets_each_kashida_level() {
    for (value, want) in [("justifyLow", Kashida::Low), ("justifyMedium", Kashida::Medium), ("justifyHigh", Kashida::High)] {
        let mut s = session();
        s.run("para.align", &json!({"value": value})).unwrap();
        let p = props(&s);
        assert_eq!(p.align, Some(Align::Justify), "{value}");
        assert_eq!(p.kashida, Some(want), "{value}");
    }
}

#[test]
fn other_alignments_clear_the_kashida_level() {
    for value in ["justify", "both", "left", "center", "right", "distribute"] {
        let mut s = session();
        s.run("para.align", &json!({"value": "justifyHigh"})).unwrap();
        s.run("para.align", &json!({"value": value})).unwrap();
        assert_eq!(props(&s).kashida, None, "{value}");
    }
    let mut s = session();
    s.run("para.align", &json!({"value": "justifyMedium"})).unwrap();
    s.run("para.alignCenter", &json!({})).unwrap();
    assert_eq!(props(&s).kashida, None, "Center button");
}

#[test]
fn changing_the_level_keeps_the_paragraph_justified() {
    let mut s = session();
    s.run("para.align", &json!({"value": "justifyLow"})).unwrap();
    s.run("para.align", &json!({"value": "justifyHigh"})).unwrap();
    let p = props(&s);
    assert_eq!((p.align, p.kashida), (Some(Align::Justify), Some(Kashida::High)));
}

#[test]
fn unknown_kashida_value_is_refused() {
    let mut s = session();
    assert!(s.run("para.align", &json!({"value": "justifyExtreme"})).is_err());
    assert_eq!(props(&s).kashida, None);
}
