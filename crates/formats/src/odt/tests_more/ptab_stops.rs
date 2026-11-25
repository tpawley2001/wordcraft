//! Positional tabs in headers and indented paragraphs saved as tab stops where they land (#7293).

use crate::odt::{export, import};
use wordcraft_doc::para::{InlineObject, OBJ, PTabAlign, PTabBase};
use wordcraft_doc::props::{TabAlign, TabLeader, TabStop};
use wordcraft_doc::{Document, Paragraph, Part, PartKind, para_block};

fn ptab_para(align: PTabAlign, relative_to: PTabBase) -> Paragraph {
    let mut p = Paragraph::new();
    p.text = format!("A{OBJ}B");
    p.objects.push(InlineObject::PositionalTab { align, relative_to, leader: TabLeader::None });
    p.runs = vec![wordcraft_doc::para::Run { len: p.text.len(), props: Default::default() }];
    p
}

fn stops(p: Option<&Paragraph>, align: TabAlign) -> Vec<TabStop> {
    p.and_then(|p| p.props.tabs.clone()).unwrap_or_default().into_iter().filter(|t| t.align == align).collect()
}

#[test]
fn a_centre_positional_tab_in_a_header_becomes_a_centre_stop_mid_column() {
    let mut d = Document::new();
    d.parts.insert(
        1,
        Part { kind: PartKind::Header, blocks: vec![para_block(ptab_para(PTabAlign::Center, PTabBase::Margin))], body: Default::default() },
    );
    d.last_section.headers.default = Some(1);
    let width = d.last_section.text_width();
    let back = import(&export(&d).unwrap()).unwrap();
    let header = back.last_section.headers.default.and_then(|id| back.parts.get(&id)).expect("a header");
    let p = header.blocks.iter().find_map(|b| b.as_para());
    assert_eq!(p.map(|p| p.text.as_str()), Some("A\tB"));
    let c = stops(p, TabAlign::Center);
    assert_eq!(c.len(), 1, "{c:?}");
    assert!((c[0].pos - width / 2.0).abs() < 1.0, "mid column: {c:?}");
}

#[test]
fn an_indent_relative_right_tab_lands_inside_the_right_indent_and_an_existing_stop_is_not_doubled() {
    let mut p = ptab_para(PTabAlign::Right, PTabBase::Indent);
    p.props.indent_right = Some(36.0);
    let mut d = Document::new();
    let width = d.last_section.text_width();
    let mut q = ptab_para(PTabAlign::Right, PTabBase::Margin);
    q.props.tabs = Some(vec![TabStop { pos: width, align: TabAlign::Right, leader: TabLeader::None }]);
    d.body = vec![para_block(p), para_block(q)];
    let back = import(&export(&d).unwrap()).unwrap();
    let paras: Vec<_> = back.body.iter().filter_map(|b| b.as_para()).collect();
    let indented = stops(paras.first().copied(), TabAlign::Right);
    assert_eq!(indented.len(), 1, "{indented:?}");
    assert!(indented[0].pos < width - 30.0, "inside the right indent: {indented:?}");
    assert_eq!(stops(paras.get(1).copied(), TabAlign::Right).len(), 1, "one stop at the margin");
}
