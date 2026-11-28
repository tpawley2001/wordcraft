//! Fonts every Windows or Office install has (Calibri, Cambria, Arial, Times New Roman, ...) are never
//! drawn in the alternate name the document's font table gives them (`w:altName`, §17.8.3.1): Word
//! always has them. Measured in Word: a .doc whose font table says Calibri (alternate Times New
//! Roman) is drawn in Calibri. Fonts Word can be missing keep taking their alternate.

use super::lookup_family;
use crate::FontSubstitutes;
use wordcraft_doc::Document;

fn with_alt(font: &str, alt: &str) -> Document {
    let mut d = Document::new();
    d.settings.font_alt_names = vec![(font.into(), alt.into())];
    d
}

#[test]
fn office_fonts_ignore_their_font_table_alternate() {
    crate::test_fonts();
    for (font, alt) in [
        ("Calibri", "Source Serif 4"),
        ("Cambria", "Source Sans 3"),
        ("Times New Roman", "Source Sans 3"),
        ("Arial", "Source Serif 4"),
        ("Courier New", "Source Serif 4"),
        ("Palatino Linotype", "Source Sans 3"),
        ("calibri", "Source Serif 4"),
    ] {
        let d = with_alt(font, alt);
        assert_eq!(lookup_family(&d, &FontSubstitutes::default(), font), font, "{font} with alternate {alt}");
    }
}

#[test]
fn other_missing_fonts_still_take_their_alternate() {
    crate::test_fonts();
    for font in ["Zzyzx Sans", "Helvetica"] {
        let d = with_alt(font, "Source Serif 4");
        assert_eq!(lookup_family(&d, &FontSubstitutes::default(), font), "Source Serif 4", "{font}");
    }
}

#[test]
fn a_calibri_paragraph_lays_out_the_same_with_or_without_an_alternate() {
    use crate::{LayoutCache, LayoutOptions, Placed, layout};
    use std::sync::Arc;
    use wordcraft_doc::props::LineSpacing;
    use wordcraft_doc::{Path, StoryRef};
    crate::test_fonts();
    let text = "Lanterns swing over the harbour while the night watch counts the boats coming in, \
                one after another, until the tide turns and the quay is quiet again.";
    let lines_of = |alt: Option<&str>| {
        let mut d = Document::from_text(text);
        Arc::make_mut(&mut d.styles).default_chr.size = Some(11.0);
        if let Some(alt) = alt {
            d.settings.font_alt_names = vec![("Calibri".into(), alt.into())];
        }
        let p = d.para_mut(StoryRef::Body, &Path::top(0)).unwrap();
        p.props.line_spacing = Some(LineSpacing::Multiple(1.0));
        p.runs[0].props.font = Some("Calibri".into());
        let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
        let Some(Placed::Lines { para, .. }) = l.pages[0].items.iter().find(|i| matches!(i, Placed::Lines { .. })) else { panic!("no text") };
        let face = para.styles[para.clusters.first().expect("a cluster").style as usize].face;
        let lines: Vec<_> = para.lines.iter().map(|l| (l.height, l.start, l.stop, l.xs.clone())).collect();
        (face, lines)
    };
    let plain = lines_of(None);
    assert!(plain.1.len() > 1, "the paragraph wraps");
    assert_eq!(lines_of(Some("Source Serif 4")), plain);
}
