//! Update Field works out the fields nested in an IF or COMPARE condition before comparing, as
//! Word does (Word for Microsoft 365, updating a document whose fields are all marked dirty):
//! a formula, PAGE, NUMPAGES and DOCVARIABLE give their fresh results, not their stored ones.
//! Output without an update keeps comparing the stored text of a nested formula, DOCVARIABLE or
//! DOCPROPERTY, but a nested PAGE, NUMPAGES or SECTIONPAGES gives its value on the IF's page, as a
//! PAGE field shows its page (Word for Microsoft 365, a document with no field marked dirty).
//! After an update, output compares the nested results the update gave.

use wordcraft_doc::para::{CodeParas, NestedCode, code_hash};
use wordcraft_doc::{CharProps, Document, InlineObject, StoryRef};

use crate::Session;
use crate::cmd::references::{output_fields, update_fields};

/// An IF or COMPARE field `instr` whose code holds the nested field `nested` at the first
/// occurrence of `stored` (its stored text).
fn field(instr: &str, stored: &str, nested: &str, result: &str, locked: bool) -> InlineObject {
    let at = instr.find(stored).unwrap();
    let code = CodeParas {
        code: code_hash(instr),
        nested: vec![NestedCode { at, instr: nested.into() }],
        nested_len: vec![stored.len()],
        ..Default::default()
    };
    InlineObject::Field {
        instr: instr.into(),
        result: result.into(),
        locked,
        dirty: true,
        code: false,
        form: String::new(),
        code_paras: Some(Box::new(code)),
    }
}

/// A one-page document whose first body paragraph holds `f`.
fn doc_with(f: InlineObject) -> Document {
    let mut doc = Document::new();
    let path = doc.para_paths(StoryRef::Body).remove(0);
    doc.para_mut(StoryRef::Body, &path).unwrap().insert_object(0, f, &CharProps::default()).unwrap();
    doc
}

fn result_of(doc: &Document) -> String {
    let path = doc.para_paths(StoryRef::Body).remove(0);
    match doc.para(StoryRef::Body, &path).unwrap().objects.first() {
        Some(InlineObject::Field { result, .. }) => result.clone(),
        other => panic!("no field: {other:?}"),
    }
}

/// The field's result after Update Fields over the whole document.
fn updated(f: InlineObject) -> String {
    let mut s = Session::new(doc_with(f));
    update_fields(&mut s).unwrap();
    result_of(&s.doc)
}

#[test]
fn nested_formula_is_computed_before_the_condition() {
    let f = field(r#"IF 3 = 2 "FORMULA_TRUE" "FORMULA_FALSE""#, "3", " = 1 + 1 ", "FORMULA_FALSE", false);
    assert_eq!(updated(f), "FORMULA_TRUE");
}

#[test]
fn nested_page_is_the_page_the_field_is_on() {
    let f = field(r#"IF 2 = 1 "PAGE_ONE" "PAGE_OTHER""#, "2", " PAGE ", "PAGE_OTHER", false);
    assert_eq!(updated(f), "PAGE_ONE");
}

#[test]
fn nested_numpages_is_the_page_count() {
    let f = field(r#"IF 5 = 1 "ONE_PAGE" "MORE_PAGES""#, "5", " NUMPAGES ", "MORE_PAGES", false);
    assert_eq!(updated(f), "ONE_PAGE");
}

#[test]
fn nested_missing_docvariable_does_not_compare_its_stale_text() {
    let f = field(r#"IF x = "x" "VAR_X" "VAR_OTHER""#, "x", " DOCVARIABLE Missing ", "VAR_X", false);
    assert_eq!(updated(f), "VAR_OTHER");
}

/// What output (PDF export, printing) shows for the first body field of `doc`.
fn output_of(doc: &Document) -> String {
    result_of(&output_fields(doc).unwrap_or_else(|| doc.clone()))
}

#[test]
fn output_without_an_update_uses_the_live_page() {
    // The IF is the body's only (so its last) field: the page still decides.
    let doc = doc_with(field(r#"IF 2 = 1 "PAGE_ONE" "PAGE_OTHER""#, "2", " PAGE ", "PAGE_OTHER", false));
    assert_eq!(output_of(&doc), "PAGE_ONE");
    let doc = doc_with(field(r#"IF 9 = 1 "ONE" "MORE""#, "9", " NUMPAGES ", "MORE", false));
    assert_eq!(output_of(&doc), "ONE");
    // The document itself keeps its stored result.
    assert_eq!(result_of(&doc), "MORE");
}

#[test]
fn output_without_an_update_keeps_a_nested_formula_stored_text() {
    let mut doc = doc_with(field(r#"IF 3 = 2 "F_TRUE" "F_FALSE""#, "3", " = 1 + 1 ", "F_FALSE", false));
    // A PAGE field after it makes output refresh the body's IF fields.
    let path = doc.para_paths(StoryRef::Body).remove(0);
    let page = InlineObject::Field { instr: "PAGE".into(), result: "1".into(), locked: false, dirty: false, code: false, form: String::new(), code_paras: None };
    let para = doc.para_mut(StoryRef::Body, &path).unwrap();
    let end = para.len();
    para.insert_object(end, page, &CharProps::default()).unwrap();
    assert_eq!(output_of(&doc), "F_FALSE");
    // After an update output compares the formula's new result, not its old stored text.
    let mut s = Session::new(doc);
    update_fields(&mut s).unwrap();
    assert_eq!(result_of(&s.doc), "F_TRUE");
    assert_eq!(output_of(&s.doc), "F_TRUE");
}

#[test]
fn a_locked_if_over_the_page_keeps_its_result_in_output() {
    let doc = doc_with(field(r#"IF 2 = 1 "PAGE_ONE" "PAGE_OTHER""#, "2", " PAGE ", "PAGE_OTHER", true));
    assert_eq!(output_of(&doc), "PAGE_OTHER");
}

#[test]
fn compare_uses_the_nested_formula_result() {
    let f = field("COMPARE 3 = 2", "3", " = 1 + 1 ", "0", false);
    assert_eq!(updated(f), "1");
}

#[test]
fn locked_if_keeps_its_result() {
    let f = field(r#"IF 3 = 2 "FORMULA_TRUE" "FORMULA_FALSE""#, "3", " = 1 + 1 ", "FORMULA_FALSE", true);
    assert_eq!(updated(f), "FORMULA_FALSE");
}
