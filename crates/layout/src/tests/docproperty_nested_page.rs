//! A `DOCPROPERTY` field in a page header whose property name holds a nested `PAGE` field
//! (`{ DOCPROPERTY "STR{ PAGE }" }`, storytold/wordcraft#7639) shows, on each page, the property
//! named with that page's number, as Word does. Measured with Microsoft 365 Word's PDFs of
//! synthetic documents (custom string properties STR1..STR6 = "Value 1".."Value 6", every stored
//! result stale): pages 1-4 show Value 1..Value 4; with page numbering starting at 3 they show
//! Value 3..Value 6; a page whose name has no property shows Word's unknown-property error; a locked field shows its stored result on every page.

use crate::*;
use wordcraft_doc::CustomProp;
use wordcraft_doc::para::{CodeParas, InlineObject, NestedCode, code_hash};
use wordcraft_doc::props::CharProps;
use wordcraft_doc::{PartKind, para_block};

const UNKNOWN: &str = "Error! Unknown document property name.";

/// `DOCPROPERTY "STR1" \* MERGEFORMAT` as read from a DOCX: the `1` is the stored text of a
/// nested ` PAGE ` field, and the outer result is stale.
fn nested_page_field() -> InlineObject {
    let instr = "DOCPROPERTY \"STR1\" \\* MERGEFORMAT".to_string();
    let at = instr.find("STR").unwrap() + 3;
    InlineObject::Field {
        code_paras: Some(Box::new(CodeParas {
            code: code_hash(&instr),
            nested: vec![NestedCode { at, instr: " PAGE ".into() }],
            nested_len: vec![1],
            ..CodeParas::default()
        })),
        instr,
        result: "Stale one".into(),
        locked: false,
        dirty: false,
        code: false,
        form: String::new(),
    }
}

/// A document of `pages` pages (one paragraph each, page breaks before), custom properties
/// STR1..STR6, page numbering from `start`, and a default header holding the nested field.
fn doc(pages: usize, start: Option<u32>) -> Document {
    let text: Vec<String> = (1..=pages).map(|i| format!("Body page {i}")).collect();
    let mut d = Document::from_text(&text.join("\n"));
    for i in 1..pages {
        d.para_mut(StoryRef::Body, &Path::top(i)).unwrap().props.page_break_before = Some(true);
    }
    d.custom_props = (1..=6)
        .map(|i| CustomProp { name: format!("STR{i}"), kind: "lpwstr".into(), value: format!("Value {i}"), ..CustomProp::default() })
        .collect();
    let mut p = Paragraph::new();
    p.insert_object(0, nested_page_field(), &CharProps::default()).unwrap();
    let id = d.add_part(PartKind::Header, vec![para_block(p)]);
    d.last_section.headers.default = Some(id);
    d.last_section.page_num_start = start;
    d
}

/// The header text drawn on each page.
fn header_texts(d: &Document) -> Vec<String> {
    crate::test_fonts();
    let mut c = LayoutCache::new();
    let out = layout(d, &mut c, &LayoutOptions::default());
    out.pages
        .iter()
        .map(|page| {
            page.header
                .iter()
                .flat_map(|it| if let Placed::Lines { para, .. } = it { para.shown.iter().map(|s| s.1.clone()).collect() } else { vec![] })
                .collect::<String>()
        })
        .collect()
}

#[test]
fn each_page_shows_the_property_its_page_number_names() {
    assert_eq!(header_texts(&doc(4, None)), ["Value 1", "Value 2", "Value 3", "Value 4"]);
}

#[test]
fn the_name_uses_the_page_number_as_numbered() {
    assert_eq!(header_texts(&doc(4, Some(3))), ["Value 3", "Value 4", "Value 5", "Value 6"]);
}

#[test]
fn a_page_whose_name_has_no_property_shows_words_error() {
    let texts = header_texts(&doc(8, None));
    assert_eq!(texts[..6], ["Value 1", "Value 2", "Value 3", "Value 4", "Value 5", "Value 6"]);
    assert_eq!(texts[6..], [UNKNOWN, UNKNOWN]);
}

#[test]
fn a_locked_field_keeps_its_stored_result_on_every_page() {
    let mut d = doc(2, None);
    let id = d.last_section.headers.default.unwrap();
    let path = d.para_paths(StoryRef::Part(id)).remove(0);
    for o in &mut d.para_mut(StoryRef::Part(id), &path).unwrap().objects {
        if let InlineObject::Field { locked, .. } = o {
            *locked = true;
        }
    }
    assert_eq!(header_texts(&d), ["Stale one", "Stale one"]);
}
