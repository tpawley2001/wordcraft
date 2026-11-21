//! Insert Table of Authorities with the dialog's options, as in Word: Keep original formatting
//! off writes `\f`, and the chosen tab leader is the entries' leader, kept by Update Table.

use super::*;
use crate::Session;

fn brief() -> Session {
    let mut s = Session::new(Document::from_text("Doe v. Roe, 123 So. 3d 456 (Ala. 2020) holds.\nTail."));
    s.run("select.text", &json!({"text": "Doe v. Roe, 123 So. 3d 456 (Ala. 2020)"})).unwrap();
    s.run("references.markCitation", &json!({"category": 1})).unwrap();
    s.run("caret.docStart", &json!({})).unwrap();
    s
}

fn toa_instrs(s: &Session) -> Vec<String> {
    s.doc
        .para_paths(StoryRef::Body)
        .iter()
        .filter_map(|p| s.doc.para(StoryRef::Body, p))
        .flat_map(|p| p.objects.iter())
        .filter_map(|o| match o {
            InlineObject::Field { instr, .. } if instr.starts_with("TOA") => Some(instr.clone()),
            _ => None,
        })
        .collect()
}

/// The leader of the right tab stop of the paragraph holding `text`.
fn leader_of(s: &Session, text: &str) -> Option<TabLeader> {
    s.doc
        .para_paths(StoryRef::Body)
        .iter()
        .filter_map(|p| s.doc.para(StoryRef::Body, p))
        .find(|p| p.plain_text().starts_with(text))
        .and_then(|p| p.props.tabs.as_ref()?.last().map(|t| t.leader))
}

#[test]
fn keep_original_formatting_off_writes_f_switch() {
    let cases = [
        (json!({}), "TOA \\h \\c \"1\" \\p"),
        (json!({"keepFormatting": true}), "TOA \\h \\c \"1\" \\p"),
        (json!({"keepFormatting": false}), "TOA \\h \\c \"1\" \\p \\f"),
        (json!({"category": 1, "passim": false, "keepFormatting": false}), "TOA \\h \\c \"1\" \\f"),
    ];
    for (params, want) in cases {
        let mut s = brief();
        s.run("references.tableOfAuthorities", &params).unwrap();
        assert_eq!(toa_instrs(&s), [want.to_string()], "{params}");
    }
}

#[test]
fn tab_leader_is_the_entries_leader_and_survives_update() {
    let cases = [
        (json!({}), TabLeader::Dot),
        (json!({"tabLeader": "dot"}), TabLeader::Dot),
        (json!({"tabLeader": "none"}), TabLeader::None),
        (json!({"tabLeader": "hyphen"}), TabLeader::Hyphen),
        (json!({"tabLeader": "underscore"}), TabLeader::Underscore),
    ];
    let entry = "Doe v. Roe, 123 So. 3d 456 (Ala. 2020)\t";
    for (params, want) in cases {
        let mut s = brief();
        s.run("references.tableOfAuthorities", &params).unwrap();
        let t = s.doc.plain_text(StoryRef::Body);
        assert!(t.starts_with("Cases\nDoe v. Roe, 123 So. 3d 456 (Ala. 2020)\t"), "{params}: {t}");
        assert_eq!(leader_of(&s, entry), Some(want), "{params}");
        s.run("references.updateAuthorities", &json!({})).unwrap();
        assert_eq!(leader_of(&s, entry), Some(want), "{params} after Update Table");
        let t2 = s.doc.plain_text(StoryRef::Body);
        assert_eq!(t2.matches(entry).count(), 1, "one entry, no leftover placeholder: {t2}");
    }
}
