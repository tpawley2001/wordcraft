//! A list level belongs to one paragraph style: a paragraph that gets the same list level from
//! another style shows no number and doesn't advance the list, but keeps the level's indents, so
//! its wrapped lines start where the owner's text does (measured in Word).
use super::*;
use wordcraft_doc::props::NumRef;
use wordcraft_doc::styles::Style;
use wordcraft_doc::{ListKind, para_block};

fn styled(text: &str, style: &str) -> Paragraph {
    let mut p = Paragraph::with_text(text, CharProps::default());
    p.props.style = Some(style.into());
    p
}

/// Styles `Owner` (first in the sheet) and `Other` both carry level 0 of one list.
fn doc() -> Document {
    crate::test_fonts();
    let mut d = Document::new();
    Arc::make_mut(&mut d.styles).default_chr.font = Some(WRAP_TEST_FONT.into());
    let num = Arc::make_mut(&mut d.numbering).add_list(ListKind::Numbered);
    for id in ["Owner", "Other"] {
        let mut st = Style { id: id.into(), name: id.into(), based_on: Some("Normal".into()), ..Default::default() };
        st.para.numbering = Some(NumRef { num, level: 0 });
        Arc::make_mut(&mut d.styles).styles.push(st);
    }
    let long = "a paragraph of the same list in another style, long enough to wrap onto a second line ".repeat(3);
    d.body = vec![para_block(styled("one", "Owner")), para_block(styled(&long, "Other")), para_block(styled("three", "Owner"))];
    d
}

/// Each body paragraph's label (`None`: no number) and the x of its first and second lines.
fn paras(l: &DocLayout) -> Vec<(Option<String>, f32, Option<f32>)> {
    l.pages[0]
        .items
        .iter()
        .filter_map(|i| if let Placed::Lines { para, l0: 0, .. } = i { Some(para) } else { None })
        .enumerate()
        .map(|(b, para)| {
            let x = |at: usize| l.caret(&Pos::body(b, at)).map(|c| c.x).unwrap_or(f32::NAN);
            (para.label.as_ref().map(|lb| lb.text.clone()), x(0), para.lines.get(1).map(|ln| x(ln.start)))
        })
        .collect()
}

#[test]
fn a_style_that_does_not_own_the_level_shows_no_number_but_keeps_its_indent() {
    let d = doc();
    let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
    let p = paras(&l);
    let labels: Vec<_> = p.iter().map(|(lb, ..)| lb.clone()).collect();
    assert_eq!(labels, [Some("1.".to_string()), None, Some("2.".to_string())], "the other style neither shows nor counts a number");
    let (owner_text, other_first, other_second) = (p[0].1, p[1].1, p[1].2.expect("the other paragraph wraps"));
    assert!((other_second - owner_text).abs() < 0.5, "wrapped line at the level indent: {other_second} vs {owner_text}");
    assert!(other_first < owner_text, "the first line hangs as the level's does: {other_first} vs {owner_text}");
}
