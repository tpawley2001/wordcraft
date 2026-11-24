//! Positional tabs saved as aligned tab stops (#7293) and display-equation justification (#7233)
//! surviving ODT save and open.

use crate::odt::{export, import};
use wordcraft_doc::math::{Math, MathJc};
use wordcraft_doc::para::{InlineObject, OBJ, PTabAlign, PTabBase};
use wordcraft_doc::props::{TabAlign, TabLeader};
use wordcraft_doc::{Document, Paragraph, para_block};

fn eq_para(jc: MathJc) -> std::sync::Arc<wordcraft_doc::Block> {
    let mut p = Paragraph::new();
    p.text = OBJ.to_string();
    p.objects.push(InlineObject::Equation { linear: "a/b".into(), display: true, math: Math { jc, ..Default::default() } });
    p.runs = vec![wordcraft_doc::para::Run { len: p.text.len(), props: Default::default() }];
    para_block(p)
}

fn jcs(d: &Document) -> Vec<MathJc> {
    d.body
        .iter()
        .filter_map(|b| b.as_para())
        .flat_map(|p| p.objects.iter())
        .filter_map(|o| if let InlineObject::Equation { math, .. } = o { Some(math.jc) } else { None })
        .collect()
}

#[test]
fn display_equations_keep_left_center_and_right_justification() {
    let mut d = Document::new();
    d.body = vec![eq_para(MathJc::Left), eq_para(MathJc::Center), eq_para(MathJc::Right), eq_para(MathJc::CenterGroup)];
    let back = import(&export(&d).unwrap()).unwrap();
    let got = jcs(&back);
    assert_eq!(got.len(), 4, "{got:?}");
    assert_eq!(got[0], MathJc::Left);
    assert!(matches!(got[1], MathJc::Center | MathJc::CenterGroup), "{got:?}");
    assert_eq!(got[2], MathJc::Right);
    assert!(matches!(got[3], MathJc::Center | MathJc::CenterGroup), "{got:?}");
}

#[test]
fn a_right_positional_tab_with_dots_becomes_a_right_tab_stop_with_dots() {
    let mut p = Paragraph::new();
    p.text = format!("Left{OBJ}Right");
    p.objects.push(InlineObject::PositionalTab { align: PTabAlign::Right, relative_to: PTabBase::Margin, leader: TabLeader::Dot });
    p.runs = vec![wordcraft_doc::para::Run { len: p.text.len(), props: Default::default() }];
    let mut d = Document::new();
    d.body = vec![para_block(p)];
    let back = import(&export(&d).unwrap()).unwrap();
    let para = back.body.iter().find_map(|b| b.as_para()).expect("a paragraph");
    assert_eq!(para.text, "Left\tRight", "the positional tab is a tab character");
    let tabs = para.props.tabs.clone().unwrap_or_default();
    let right: Vec<_> = tabs.iter().filter(|t| t.align == TabAlign::Right).collect();
    assert_eq!(right.len(), 1, "{tabs:?}");
    assert_eq!(right[0].leader, TabLeader::Dot);
    assert!(right[0].pos > 72.0, "at the right margin, not near the start: {tabs:?}");
}
