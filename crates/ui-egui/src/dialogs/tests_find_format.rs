//! Find and Replace › Format: the line under Find what names font effects, paragraph
//! alignment and outline level, and the language, in Word's order.

use super::*;
use wordcraft_engine::{FindFormat, Session};

fn line(app: &WordApp, v: serde_json::Value) -> String {
    let f: FindFormat = serde_json::from_value(v).unwrap_or_else(|e| panic!("{e}"));
    super::find::format_line(app, &f)
}

#[test]
fn format_line_names_effects_paragraph_and_language() {
    let app = WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    for (f, want) in [
        (json!({"bold": false, "strikethrough": true, "superscript": true}), "Format: Font: Not Bold, Strikethrough, Superscript"),
        (json!({"smallCaps": false, "hidden": true}), "Format: Font: Not Small caps, Hidden"),
        (json!({"alignment": "center"}), "Format: Centered"),
        (json!({"alignment": "justify", "outlineLevel": 1}), "Format: Justified, Level 1"),
        (json!({"outlineLevel": 0}), "Format: Body Text"),
        (json!({"language": "fr-FR"}), "Format: Language: French (France)"),
        (json!({"italic": true, "alignment": "right", "style": "Heading 1"}), "Format: Font: Italic, Right, Style: Heading 1"),
    ] {
        assert_eq!(line(&app, f.clone()), want, "{f}");
    }
}
