//! An exactly spaced line puts its baseline 0.8 of its height down, as Word does (from
//! storytold/wordcraft#5808; Word-measured by its author, re-measured in Microsoft 365 Word).

use super::*;

#[test]
fn an_exact_line_puts_its_baseline_four_fifths_down() {
    use wordcraft_doc::props::LineSpacing;
    // Word for Mac puts an exactly spaced line's baseline 0.8 of the line's height below its
    // top, whatever the font and its size (Georgia, Arial, Times New Roman and Verdana at 10 to
    // 22pt, exact 6 to 40pt); not the line's height less the font's descent.
    let offset = |size: f32, exact: f32, picture_h: Option<f32>| {
        let mut d = Document::from_text("Hxg words");
        if let Some(wordcraft_doc::Block::Para(p)) = d.body.get_mut(0).map(std::sync::Arc::make_mut) {
            p.props.line_spacing = Some(LineSpacing::Exactly(exact));
            for r in &mut p.runs {
                r.props.size = Some(size);
            }
            if let Some(h) = picture_h {
                p.insert_object(0, picture(60.0, h, Default::default()), &Default::default()).unwrap();
            }
        }
        let l = lay(&d);
        let Some(Placed::Lines { para, .. }) = l.pages[0].items.iter().find(|i| matches!(i, Placed::Lines { .. })) else { panic!() };
        para.lines[0].baseline - para.lines[0].top
    };
    for size in [11.0, 22.0] {
        for exact in [8.0, 13.0, 20.0, 40.0] {
            let got = offset(size, exact, None);
            assert!((got - 0.8 * exact).abs() < 0.01, "{size}pt text, exactly {exact}pt: baseline {got} below the top");
        }
    }
    // A picture taller than the line beside the text doesn't move the baseline (Word for Mac: a
    // 50pt picture and text in a 30pt exact line, baseline 24pt down).
    let got = offset(11.0, 30.0, Some(50.0));
    assert!((got - 24.0).abs() < 0.01, "{got}");
    // A line of only a picture keeps it standing on the font's descent above the line's bottom.
    let mut d = Document::from_text("");
    if let Some(wordcraft_doc::Block::Para(p)) = d.body.get_mut(0).map(std::sync::Arc::make_mut) {
        p.props.line_spacing = Some(LineSpacing::Exactly(30.0));
        p.insert_object(0, picture(60.0, 10.0, Default::default()), &Default::default()).unwrap();
    }
    let l = lay(&d);
    let Some(Placed::Lines { para, .. }) = l.pages[0].items.iter().find(|i| matches!(i, Placed::Lines { .. })) else { panic!() };
    let desc = para.styles[0].descent;
    let got = para.lines[0].baseline - para.lines[0].top;
    assert!(desc > 1.0 && (got - (30.0 - desc)).abs() < 0.01, "a picture alone: baseline {got}, descent {desc}");
    // An empty paragraph's line (its mark alone) is a text line: 0.8 down.
    let mut d = Document::from_text("");
    if let Some(wordcraft_doc::Block::Para(p)) = d.body.get_mut(0).map(std::sync::Arc::make_mut) {
        p.props.line_spacing = Some(LineSpacing::Exactly(30.0));
    }
    let l = lay(&d);
    let Some(Placed::Lines { para, .. }) = l.pages[0].items.iter().find(|i| matches!(i, Placed::Lines { .. })) else { panic!() };
    let got = para.lines[0].baseline - para.lines[0].top;
    assert!((got - 24.0).abs() < 0.01, "an empty paragraph: baseline {got}");
}
