//! An empty paragraph that only holds a section break takes no list number and doesn't advance the
//! list; an ordinary empty paragraph, or a section-break paragraph with any text, still counts
//! (measured in Word, one list with level text "N%1.").
use super::*;
use wordcraft_doc::props::NumRef;
use wordcraft_doc::section::SectionStart;
use wordcraft_doc::styles::Style;
use wordcraft_doc::{ListKind, SectionProps, para_block};

/// (text, style "Head" or "Normal", ends a continuous section, direct numbering)
type P<'a> = (&'a str, &'a str, bool, bool);

fn doc(paras: &[P]) -> Document {
    crate::test_fonts();
    let mut d = Document::new();
    Arc::make_mut(&mut d.styles).default_chr.font = Some(WRAP_TEST_FONT.into());
    let num = Arc::make_mut(&mut d.numbering).add_list(ListKind::Numbered);
    let mut st = Style { id: "Head".into(), name: "Head".into(), based_on: Some("Normal".into()), ..Default::default() };
    st.para.numbering = Some(NumRef { num, level: 0 });
    Arc::make_mut(&mut d.styles).styles.push(st);
    d.body = paras
        .iter()
        .map(|&(text, style, sect, direct)| {
            let mut p = if text.is_empty() { Paragraph::default() } else { Paragraph::with_text(text, CharProps::default()) };
            p.props.style = Some(style.into());
            if direct {
                p.props.style = Some("Normal".into());
                p.props.numbering = Some(NumRef { num, level: 0 });
            }
            if sect {
                p.section = Some(Box::new(SectionProps { start: SectionStart::Continuous, ..Default::default() }));
            }
            para_block(p)
        })
        .collect();
    d
}

/// The list labels drawn, in order (paragraphs without one are skipped).
fn labels(d: &Document) -> Vec<String> {
    let l = layout(d, &mut LayoutCache::new(), &LayoutOptions::default());
    l.pages
        .iter()
        .flat_map(|pg| pg.items.iter())
        .filter_map(|i| if let Placed::Lines { para, l0: 0, .. } = i { para.label.as_ref().map(|lb| lb.text.clone()) } else { None })
        .collect()
}

fn n(k: usize) -> Vec<String> {
    (1..=k).map(|i| format!("{i}.")).collect()
}

#[test]
fn a_section_break_only_paragraph_is_not_numbered_but_a_blank_one_is() {
    // Word: N1 Alpha, N2 Beta, N3 (blank), N4 Gamma.
    let d = doc(&[
        ("Intro", "Normal", false, false),
        ("", "Head", true, false),
        ("Alpha", "Head", false, false),
        ("Beta", "Head", false, false),
        ("", "Head", false, false),
        ("Gamma", "Head", false, false),
    ]);
    assert_eq!(labels(&d), n(4));
}

#[test]
fn the_list_continues_across_the_section_break_paragraph() {
    // Word: N1 Alpha, N2 Beta, N3 Gamma.
    let d = doc(&[("Alpha", "Head", false, false), ("", "Head", true, false), ("Beta", "Head", false, false), ("Gamma", "Head", false, false)]);
    assert_eq!(labels(&d), n(3));
}

#[test]
fn direct_numbering_on_the_section_break_paragraph_does_not_count_either() {
    // Word: N1, N2, N3.
    let d = doc(&[("Alpha", "Normal", false, true), ("", "Normal", true, true), ("Beta", "Normal", false, true), ("Gamma", "Normal", false, true)]);
    assert_eq!(labels(&d), n(3));
}

#[test]
fn a_section_break_paragraph_with_text_is_numbered() {
    // Word: N1 Alpha, N2 SectText, N3 Beta; and with a lone space: N1, N2, N3, N4.
    let d = doc(&[("Alpha", "Head", false, false), ("SectText", "Head", true, false), ("Beta", "Head", false, false)]);
    assert_eq!(labels(&d), n(3));
    let d = doc(&[("Alpha", "Head", false, false), (" ", "Head", true, false), ("Beta", "Head", false, false), ("Gamma", "Head", false, false)]);
    assert_eq!(labels(&d), n(4));
}
