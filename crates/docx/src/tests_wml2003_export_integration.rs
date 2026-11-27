//! Public-export acceptance, authored synthetic documents; no corpus or third-party fixture.
use crate::xml::El;
use wordcraft_doc::{CharSpacing, DocVar, Document, Paragraph, SavedView, Zoom, ZoomFit, para_block};

fn saved(d: &Document) -> El {
    let bytes = crate::write_wordml2003(d).unwrap();
    crate::xml::parse_ns(&bytes, &[("w", crate::flat::W2003_NS), ("wx", "http://schemas.microsoft.com/office/word/2003/auxHint")]).unwrap()
}
fn val<'a>(r: &'a El, name: &'a str) -> &'a str {
    assert_eq!(r.children(name).count(), 1, "one {name}");
    r.child(name).unwrap().attr("w:val").unwrap()
}
fn sample() -> Document {
    let mut d = Document::new();
    d.body = vec![para_block(Paragraph::with_text("Settings export body", Default::default()))];
    let s = &mut d.settings;
    s.default_tab = 42.5;
    s.char_spacing = CharSpacing::CompressPunctuation;
    s.view = Some(SavedView::Web);
    s.zoom = Some(Zoom { percent: 175, fit: Some(ZoomFit::PageWidth) });
    s.wrap_trail_spaces = true;
    s.do_not_expand_shift_return = true;
    s.sum_paragraph_spacing = true;
    s.auto_hyphenation = true;
    s.hyphenation_zone = 12.5;
    s.consecutive_hyphen_limit = 3;
    s.hyphenate_caps = false;
    s.mirror_margins = true;
    s.even_odd_headers = true;
    s.gutter_at_top = true;
    s.book_fold = true;
    s.book_fold_reverse = true;
    s.book_fold_sheets = 4;
    s.two_per_sheet = true;
    s.print_forms_data = true;
    s.print_postscript_over_text = true;
    s.do_not_shade_form_data = true;
    s.doc_vars = vec![DocVar { name: "Tax".into(), value: "A&B".into() }];
    d
}
#[test]
fn public_save_preserves_settings_from_every_export_group() {
    let r = saved(&sample());
    assert_eq!(r.name, "w:wordDocument");
    assert_eq!(r.children("w:docPr").count(), 1);
    let p = r.child("w:docPr").unwrap();
    for (n, v) in [
        ("w:view", "web"),
        ("w:defaultTabStop", "850"),
        ("w:characterSpacingControl", "CompressPunctuation"),
        ("w:hyphenationZone", "250"),
        ("w:consecutiveHyphenLimit", "3"),
        ("w:bookFoldPrintingSheets", "4"),
    ] {
        assert_eq!(val(p, n), v);
    }
    let z = p.child("w:zoom").unwrap();
    assert_eq!(z.attr("w:val"), Some("best-fit"));
    assert_eq!(z.attr("w:percent"), Some("175"));
    for n in [
        "w:mirrorMargins",
        "w:evenAndOddHeaders",
        "w:gutterAtTop",
        "w:autoHyphenation",
        "w:doNotHyphenateCaps",
        "w:printFormsData",
        "w:printPostScriptOverText",
        "w:doNotShadeFormData",
        "w:bookFoldPrinting",
        "w:bookFoldRevPrinting",
        "w:printTwoOnOne",
    ] {
        assert_eq!(p.children(n).count(), 1, "one {n}");
        assert!(matches!(p.child(n).unwrap().attr("w:val"), None | Some("on")));
    }
    let c = p.child("w:compat").expect("compat");
    for n in ["w:wrapTrailSpaces", "w:doNotExpandShiftReturn", "w:doNotUseHTMLParagraphAutoSpacing"] {
        assert_eq!(c.children(n).count(), 1);
    }
    let v = p.child("w:docVars").unwrap().child("w:docVar").unwrap();
    assert_eq!(v.attr("w:name"), Some("Tax"));
    assert_eq!(v.attr("w:val"), Some("A&B"));
    assert_eq!(r.find("w:t").unwrap().text(), "Settings export body");
}
#[test]
fn grouped_settings_follow_legacy_schema_order() {
    let r = saved(&sample());
    let p = r.child("w:docPr").unwrap();
    let expected = [
        "w:view",
        "w:zoom",
        "w:printPostScriptOverText",
        "w:printFormsData",
        "w:mirrorMargins",
        "w:gutterAtTop",
        "w:defaultTabStop",
        "w:autoHyphenation",
        "w:consecutiveHyphenLimit",
        "w:hyphenationZone",
        "w:doNotHyphenateCaps",
        "w:evenAndOddHeaders",
        "w:bookFoldRevPrinting",
        "w:bookFoldPrinting",
        "w:bookFoldPrintingSheets",
        "w:doNotShadeFormData",
        "w:characterSpacingControl",
        "w:printTwoOnOne",
        "w:compat",
        "w:docVars",
    ];
    let got: Vec<_> = p.els().map(|e| e.name.as_str()).filter(|n| expected.contains(n)).collect();
    assert_eq!(got, expected);
}
#[test]
fn default_save_keeps_print_view_and_single_hundred_percent_zoom() {
    let r = saved(&Document::new());
    let p = r.child("w:docPr").unwrap();
    assert_eq!(val(p, "w:view"), "print");
    assert_eq!(p.children("w:zoom").count(), 1);
    assert_eq!(p.child("w:zoom").unwrap().attr("w:percent"), Some("100"));
}
