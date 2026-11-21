//! Mailings › Rules: FILLIN, ASK and SET, Word's comparisons for IF, SKIPIF and NEXTIF, and
//! `references.updateFields`' `listPrompts` and `keepPrompts`.
use super::*;

/// The field codes in the body, in order.
fn codes(s: &Session) -> Vec<String> {
    let (doc, body) = (&s.doc, StoryRef::Body);
    doc.para_paths(body)
        .into_iter()
        .filter_map(|p| doc.para(body, &p).cloned())
        .flat_map(|p| p.objects)
        .filter_map(|o| if let InlineObject::Field { instr, .. } = o { Some(instr) } else { None })
        .collect()
}

fn inserted(params: Value) -> String {
    let mut s = Session::new(Document::new());
    s.run("mailings.rules", &params).unwrap();
    codes(&s).pop().expect("a field was inserted")
}

#[test]
fn rules_insert_word_field_codes() {
    let cases = [
        (json!({"rule": "FILLIN", "prompt": "Your name?", "default": "Ada", "once": true}), r#"FILLIN "Your name?" \d "Ada" \o"#),
        (json!({"rule": "FILLIN", "prompt": "Your name?"}), r#"FILLIN "Your name?""#),
        (json!({"rule": "FILLIN", "prompt": "Your name?", "default": ""}), r#"FILLIN "Your name?""#),
        (json!({"rule": "ASK", "bookmark": "Name", "prompt": "Who?", "default": "Ada"}), r#"ASK Name "Who?" \d "Ada""#),
        (json!({"rule": "ASK", "bookmark": "Name", "prompt": "Who?", "once": true}), r#"ASK Name "Who?" \o"#),
        (json!({"rule": "SET", "bookmark": "Rate", "value": "5%"}), r#"SET Rate "5%""#),
        (json!({"rule": "NEXTIF", "field": "City", "op": "<>", "value": "London"}), r#"NEXTIF { MERGEFIELD City } <> "London""#),
        (json!({"rule": "SKIPIF", "field": "City", "op": "isBlank", "value": "ignored"}), r#"SKIPIF { MERGEFIELD City } = """#),
        (json!({"rule": "SKIPIF", "field": "City", "op": "isNotBlank"}), r#"SKIPIF { MERGEFIELD City } <> """#),
        (
            json!({"rule": "IF", "field": "Age", "op": ">=", "value": "18", "then": "Adult", "else": "Minor"}),
            r#"IF { MERGEFIELD Age } >= "18" "Adult" "Minor""#,
        ),
        (json!({"rule": "IF", "field": "Age", "op": "<", "value": "18", "then": "Minor", "else": ""}), r#"IF { MERGEFIELD Age } < "18" "Minor" """#),
        (json!({"rule": "NEXTIF", "field": "Age", "op": "<=", "value": "3"}), r#"NEXTIF { MERGEFIELD Age } <= "3""#),
        (json!({"rule": "SKIPIF", "field": "Age", "op": ">", "value": "3"}), r#"SKIPIF { MERGEFIELD Age } > "3""#),
        // Without `op`: equal to, as before.
        (json!({"rule": "NEXTIF", "field": "City", "value": "Paris"}), r#"NEXTIF { MERGEFIELD City } = "Paris""#),
        (json!({"rule": "MERGESEQ"}), "MERGESEQ"),
    ];
    for (params, want) in cases {
        assert_eq!(inserted(params.clone()), want, "{params}");
    }
}

#[test]
fn rule_texts_are_quoted_as_fields_quote_them() {
    let got = inserted(json!({"rule": "FILLIN", "prompt": "Say \"hi\"", "default": "C:\\dir"}));
    assert_eq!(got, format!("FILLIN {} \\d {}", quoted("Say \"hi\""), quoted("C:\\dir")));
}

#[test]
fn ask_and_set_need_a_valid_bookmark_name() {
    for params in [
        json!({"rule": "ASK", "prompt": "Who?"}),
        json!({"rule": "ASK", "bookmark": "", "prompt": "Who?"}),
        json!({"rule": "ASK", "bookmark": "two words", "prompt": "Who?"}),
        json!({"rule": "SET", "bookmark": "1st", "value": "x"}),
        json!({"rule": "SET", "bookmark": "a-b", "value": "x"}),
        json!({"rule": "SET", "bookmark": "a".repeat(41), "value": "x"}),
    ] {
        let mut s = Session::new(Document::new());
        let r = s.run("mailings.rules", &params);
        assert!(matches!(r, Err(CmdError::Params(_))), "{params}: {r:?}");
        assert!(codes(&s).is_empty(), "{params}: nothing inserted");
    }
    // Letters, digits and underscores, starting with a letter, up to 40 characters.
    let name = format!("N_{}", "x".repeat(38));
    assert_eq!(inserted(json!({"rule": "SET", "bookmark": name, "value": "v"})), format!("SET {name} \"v\""));
}

#[test]
fn unknown_comparison_is_refused() {
    let mut s = Session::new(Document::new());
    let r = s.run("mailings.rules", &json!({"rule": "IF", "field": "Age", "op": "==", "value": "1"}));
    assert!(matches!(r, Err(CmdError::Params(_))), "{r:?}");
    assert!(codes(&s).is_empty());
}

#[test]
fn list_prompts_changes_nothing() {
    let mut s = Session::new(Document::new());
    s.run("mailings.rules", &json!({"rule": "FILLIN", "prompt": "Q1", "default": "D1"})).unwrap();
    s.run("mailings.rules", &json!({"rule": "ASK", "bookmark": "Who", "prompt": "Q2", "default": "D2"})).unwrap();
    s.run("select.all", &json!({})).unwrap();
    s.run("references.updateFields", &json!({"answers": ["first"]})).unwrap();
    let text = s.doc.plain_text(StoryRef::Body);
    let dirty = s.dirty;
    let r = s.run("references.updateFields", &json!({"listPrompts": true})).unwrap();
    assert_eq!(
        r["prompts"],
        json!([{"field": "FILLIN", "prompt": "Q1", "default": "D1"}, {"field": "ASK", "prompt": "Q2", "default": "D2", "bookmark": "Who"}])
    );
    assert_eq!(s.doc.plain_text(StoryRef::Body), text, "results unchanged");
    assert_eq!(s.dirty, dirty);
    assert!(text.contains("first"));
}

#[test]
fn keep_prompts_keeps_fillin_results() {
    let mut s = Session::new(Document::new());
    s.run("mailings.rules", &json!({"rule": "FILLIN", "prompt": "Q", "default": "Default"})).unwrap();
    s.run("select.all", &json!({})).unwrap();
    s.run("references.updateFields", &json!({"answers": ["Typed"]})).unwrap();
    assert!(s.doc.plain_text(StoryRef::Body).contains("Typed"));
    s.run("references.updateFields", &json!({"all": true, "keepPrompts": true})).unwrap();
    let text = s.doc.plain_text(StoryRef::Body);
    assert!(text.contains("Typed") && !text.contains("Default"), "{text:?}");
}
