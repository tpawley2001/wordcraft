//! Output (PDF export, printing, page images) shows a header `DOCPROPERTY "STR{ PAGE }"` with the
//! property each page's number names (storytold/wordcraft#7639), as Microsoft 365 Word's PDF
//! export does: the output-field pass, which updates the field once with the nested PAGE's stored
//! text, does not stop layout from showing each page's own property.

use std::sync::Arc;

use wordcraft_doc::para::{CodeParas, NestedCode, code_hash};
use wordcraft_doc::{Block, CharProps, CustomProp, Document, InlineObject, Paragraph, PartKind, StoryRef};
use wordcraft_layout::{LayoutCache, LayoutOptions, Placed};

use crate::cmd::references::output_fields;

fn doc() -> Document {
    let mut d = Document::from_text("One\nTwo\nThree");
    for i in 1..3 {
        let path = d.para_paths(StoryRef::Body).remove(i);
        d.para_mut(StoryRef::Body, &path).unwrap().props.page_break_before = Some(true);
    }
    d.custom_props = (1..=3).map(|i| CustomProp { name: format!("STR{i}"), kind: "lpwstr".into(), value: format!("Value {i}"), ..CustomProp::default() }).collect();
    let instr = "DOCPROPERTY \"STR1\" \\* MERGEFORMAT".to_string();
    let at = instr.find("STR").unwrap() + 3;
    let f = InlineObject::Field {
        code_paras: Some(Box::new(CodeParas { code: code_hash(&instr), nested: vec![NestedCode { at, instr: " PAGE ".into() }], nested_len: vec![1], ..CodeParas::default() })),
        instr,
        result: "Stale one".into(),
        locked: false,
        dirty: false,
        code: false,
        form: String::new(),
    };
    let mut p = Paragraph::new();
    p.insert_object(0, f, &CharProps::default()).unwrap();
    let id = d.add_part(PartKind::Header, vec![Arc::new(Block::Para(p))]);
    d.last_section.headers.default = Some(id);
    d
}

#[test]
fn output_shows_each_pages_property_in_the_header() {
    let d = doc();
    let out = output_fields(&d).unwrap_or_else(|| d.clone());
    let lo = LayoutOptions { output_page_refs: true, ..Default::default() };
    let l = wordcraft_layout::layout(&out, &mut LayoutCache::new(), &lo);
    let headers: Vec<String> = l
        .pages
        .iter()
        .map(|page| {
            page.header
                .iter()
                .flat_map(|it| if let Placed::Lines { para, .. } = it { para.shown.iter().map(|s| s.1.clone()).collect() } else { vec![] })
                .collect()
        })
        .collect();
    assert_eq!(headers, ["Value 1", "Value 2", "Value 3"]);
}
