//! Mark Citation › Next Citation: the next citation-like text after the selection, as Word
//! looks for it (Microsoft KB Q105894).

use super::*;
use crate::Session;

fn next(s: &mut Session) -> Value {
    s.run("references.nextCitation", &json!({})).unwrap()
}

/// Each run selects the next match; the selection is exactly the matched text.
#[test]
fn finds_each_term_in_document_order() {
    let text = "Intro text.\nIn re Smith held it.\nSee Doe v. Roe there.\nId. at 4.\nJones, supra, at 2.\nCf. Ibid at 7.\nBrown, infra.\n100th Cong. 2d Sess. report.\nDecided (Ala. 1990) and 2 U.S.C. § 5.";
    let mut s = Session::new(Document::from_text(text));
    s.run("caret.docStart", &json!({})).unwrap();
    let want = ["In re", "v.", "Id.", ", supra", "Ibid", ", infra", "Cong.", "Sess.", "1990)", "§"];
    for w in want {
        let v = next(&mut s);
        assert_eq!(v, json!({"found": true, "text": w}), "expected {w:?}");
        assert_eq!(s.selected_text(), w);
    }
    let sel = s.selected_text();
    assert_eq!(next(&mut s), json!({"found": false}));
    assert_eq!(s.selected_text(), sel, "selection kept when nothing more is found");
}

/// Years: only 18xx or 19xx right before `)`; 20xx, three digits and years without `)` are skipped.
#[test]
fn year_pattern_is_18xx_or_19xx_before_a_parenthesis() {
    let mut s = Session::new(Document::from_text("(2020) (199) 1975 then (Ala. 1875) end"));
    s.run("caret.docStart", &json!({})).unwrap();
    assert_eq!(next(&mut s), json!({"found": true, "text": "1875)"}));
    assert_eq!(next(&mut s), json!({"found": false}));
}

/// The search starts at the end of the selection, so a selected match is not found again.
#[test]
fn search_starts_after_the_selection() {
    let mut s = Session::new(Document::from_text("Doe v. Roe and Able v. Baker."));
    s.run("select.text", &json!({"text": "Doe v. Roe"})).unwrap();
    assert_eq!(next(&mut s), json!({"found": true, "text": "v."}));
    // That was Able v. Baker's: nothing after it.
    assert_eq!(next(&mut s), json!({"found": false}));
}

/// A short form defined by a long-citation mark is found where it is not yet marked; an
/// occurrence with its `TA \s` mark right after it is skipped.
#[test]
fn unmarked_short_forms_are_found() {
    let mut s = Session::new(Document::from_text("Clean Air Act, Pub. L. 88-206 applies.\nCAA governs.\nThe CAA again."));
    s.run("select.text", &json!({"text": "Clean Air Act, Pub. L. 88-206"})).unwrap();
    s.run("references.markCitation", &json!({"short": "CAA", "category": 2})).unwrap();
    // Mark the second paragraph's "CAA" as Mark All would: `TA \s "CAA"` right after it.
    let p = s.doc.para_mut(StoryRef::Body, &Path::top(1)).unwrap();
    let (field, props) = super::authorities::ta_field("TA \\s \"CAA\"".into());
    p.insert_object(3, field, &props).unwrap();
    p.touch();
    s.run("caret.docStart", &json!({})).unwrap();
    assert_eq!(next(&mut s), json!({"found": true, "text": "CAA"}));
    assert_eq!(s.sel.focus.path, Path::top(2), "the third paragraph's, not the marked one");
    assert_eq!(next(&mut s), json!({"found": false}));
}

/// Field codes are not searched: a TA mark's own text (`v.` inside its `\l`) is never a match.
#[test]
fn field_codes_are_not_searched() {
    let mut s = Session::new(Document::from_text("Doe v. Roe held it."));
    s.run("select.text", &json!({"text": "Doe v. Roe"})).unwrap();
    s.run("references.markCitation", &json!({"category": 1})).unwrap();
    s.run("caret.docStart", &json!({})).unwrap();
    assert_eq!(next(&mut s), json!({"found": true, "text": "v."}));
    assert_eq!(next(&mut s), json!({"found": false}));
}
