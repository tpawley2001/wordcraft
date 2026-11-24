//! A list whose definition says to restart after a section break (`w15:restartNumberingAfterBreak`,
//! [MS-DOCX] 2.5.2.1; the model's `AbstractNum::restart_after_break`, serde `restartAfterBreak`)
//! counts from its start again in every new body section (#7382). Expected labels from Microsoft
//! 365 Word's PDFs of two items, a section break and two more items of one list:
//! next page and continuous breaks with the setting: 1. 2. / 1. 2.; without it: 1. 2. / 3. 4.
use crate::*;
use std::sync::Arc;
use wordcraft_doc::numbering::Numbering;
use wordcraft_doc::props::NumRef;
use wordcraft_doc::section::SectionStart;
use wordcraft_doc::{PartKind, para_block};

fn numbered(text: &str, num: u32) -> Paragraph {
    let mut p = Paragraph::with_text(text, CharProps::default());
    p.props.numbering = Some(NumRef { num, level: 0 });
    p
}

/// `numbering` with every abstract list's restart-after-break setting set to `on`, through the
/// model's serialized form (field `restartAfterBreak`).
fn with_restart(numbering: &Numbering, on: bool) -> Numbering {
    let mut v = serde_json::to_value(numbering).unwrap();
    for a in v["abstracts"].as_array_mut().unwrap() {
        a["restartAfterBreak"] = serde_json::Value::Bool(on);
    }
    serde_json::from_value(v).unwrap()
}

/// a, b | section break (`start` for the second section) | c, d, all in one decimal list.
fn doc(restart: bool, start: SectionStart) -> Document {
    crate::test_fonts();
    let mut d = Document::new();
    let num = Arc::make_mut(&mut d.numbering).add_list(wordcraft_doc::ListKind::Numbered);
    d.numbering = Arc::new(with_restart(&d.numbering, restart));
    let mut mark = Paragraph::with_text("", CharProps::default());
    mark.section = Some(Box::new(d.last_section.clone()));
    d.last_section.start = start;
    d.body = vec![
        para_block(numbered("a", num)),
        para_block(numbered("b", num)),
        para_block(mark),
        para_block(numbered("c", num)),
        para_block(numbered("d", num)),
    ];
    d
}

/// Every body list label, page by page, top to bottom.
fn labels(d: &Document) -> Vec<String> {
    let mut c = LayoutCache::new();
    let l = layout(d, &mut c, &LayoutOptions::default());
    let mut out = Vec::new();
    for page in &l.pages {
        let mut v: Vec<(f32, String)> = page
            .items
            .iter()
            .filter_map(|it| match it {
                Placed::Lines { para, y, l0: 0, .. } => para.label.as_ref().map(|l| (*y, l.text.trim().to_owned())),
                _ => None,
            })
            .collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        out.extend(v.into_iter().map(|(_, t)| t));
    }
    out
}

#[test]
fn the_setting_survives_the_models_serialized_form() {
    let mut n = Numbering::default();
    n.add_list(wordcraft_doc::ListKind::Numbered);
    let on = with_restart(&n, true);
    let v = serde_json::to_value(&on).unwrap();
    assert_eq!(v["abstracts"][0]["restartAfterBreak"], serde_json::Value::Bool(true), "{v}");
    let off = serde_json::to_value(with_restart(&n, false)).unwrap();
    assert!(off["abstracts"][0].get("restartAfterBreak").is_none(), "off is not serialized: {off}");
}

#[test]
fn a_restarting_list_counts_from_one_after_a_next_page_break() {
    assert_eq!(labels(&doc(true, SectionStart::NextPage)), ["1.", "2.", "1.", "2."]);
}

#[test]
fn a_restarting_list_counts_from_one_after_a_continuous_break() {
    assert_eq!(labels(&doc(true, SectionStart::Continuous)), ["1.", "2.", "1.", "2."]);
}

#[test]
fn a_list_without_the_setting_continues_across_the_break() {
    assert_eq!(labels(&doc(false, SectionStart::NextPage)), ["1.", "2.", "3.", "4."]);
    assert_eq!(labels(&doc(false, SectionStart::Continuous)), ["1.", "2.", "3.", "4."]);
}

#[test]
fn headers_keep_their_own_count() {
    // The restart is for the body: a header list on every page keeps counting in its own story
    // as before (see list_numbers_per_story.rs); only the body labels restart.
    let mut d = doc(true, SectionStart::NextPage);
    let num = d.numbering.nums[0].id;
    let h = d.add_part(PartKind::Header, vec![para_block(numbered("H", num))]);
    d.last_section.headers.default = Some(h);
    assert_eq!(labels(&d), ["1.", "2.", "1.", "2."]);
}
