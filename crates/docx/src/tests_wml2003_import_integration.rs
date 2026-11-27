//! Synthetic documents authored here; no corpus or Office output.
use crate::{
    read_xml,
    xml::{self, El},
};
use wordcraft_doc::{SavedView, ZoomFit};
fn fixture(settings: Option<&str>) -> Vec<u8> {
    let props = settings.map(|s| format!("<q:docPr>{s}</q:docPr>")).unwrap_or_default();
    format!(
        r#"<q:wordDocument xmlns:q="{}" xmlns:f="urn:foreign">{props}<q:body><q:p><q:r><q:t>kept text</q:t></q:r></q:p></q:body></q:wordDocument>"#,
        crate::flat::W2003_NS
    )
    .into_bytes()
}
fn converted(input: &[u8]) -> El {
    xml::parse_ns(input, &[("w", crate::flat::W2003_NS)]).unwrap();
    crate::wordml2003::convert(input).unwrap().xml("word/settings.xml").unwrap().unwrap()
}
fn vars(r: &El) -> Vec<(String, String)> {
    r.child("w:docVars")
        .unwrap()
        .children("w:docVar")
        .map(|v| (v.attr("w:name").unwrap().to_string(), v.attr("w:val").unwrap().to_string()))
        .collect()
}
const ALL: &str = r#"
<q:view q:val="web"/><q:zoom q:val="best-fit" q:percent="175"/>
<q:printPostScriptOverText q:val="off"/><q:printFormsData/>
<q:embedTrueTypeFonts q:val="off"/><q:doNotEmbedSystemFonts q:val="off"/><q:saveSubsetFonts/>
<q:mirrorMargins/><q:gutterAtTop/><q:evenAndOddHeaders/>
<q:autoHyphenation/><q:consecutiveHyphenLimit q:val="3"/><q:hyphenationZone q:val="250"/><q:doNotHyphenateCaps/>
<q:bookFoldRevPrinting/><q:bookFoldPrintingSheets q:val="4"/>
<q:drawingGridHorizontalSpacing q:val="180"/><q:drawingGridVerticalSpacing q:val="240"/>
<q:displayHorizontalDrawingGridEvery q:val="2"/><q:displayVerticalDrawingGridEvery q:val="3"/>
<q:useMarginsForDrawingGridOrigin q:val="off"/><q:drawingGridHorizontalOrigin q:val="360"/><q:drawingGridVerticalOrigin q:val="480"/>
<q:doNotShadeFormData/><q:printTwoOnOne/>
<q:docVars><q:docVar q:name="Tax" q:val="A&amp;B"/><q:docVar q:name="empty" q:val=""/></q:docVars>
"#;
#[test]
fn converted_xml_and_public_read_cover_all_seven_groups() {
    let input = fixture(Some(ALL));
    let r = converted(&input);
    for n in [
        "w:view",
        "w:zoom",
        "w:autoHyphenation",
        "w:docVars",
        "w:mirrorMargins",
        "w:printFormsData",
        "w:drawingGridHorizontalSpacing",
        "w:embedSystemFonts",
    ] {
        assert_eq!(r.children(n).count(), 1, "{n}");
    }
    assert_eq!(r.child("w:zoom").unwrap().attr("w:val"), Some("bestFit"));
    assert_eq!(vars(&r), vec![("Tax".into(), "A&B".into()), ("empty".into(), "".into())]);
    let d = read_xml(&input).unwrap();
    let s = &d.settings;
    assert_eq!(s.view, Some(SavedView::Web));
    let z = s.zoom.as_ref().unwrap();
    assert_eq!(z.percent, 175);
    assert_eq!(z.fit, Some(ZoomFit::PageWidth));
    assert!(s.auto_hyphenation);
    assert!(!s.hyphenate_caps);
    assert_eq!(s.hyphenation_zone, 12.5);
    assert_eq!(s.consecutive_hyphen_limit, 3);
    assert!(s.mirror_margins && s.even_odd_headers && s.book_fold && s.book_fold_reverse && s.two_per_sheet);
    assert_eq!(s.book_fold_sheets, 4);
    assert!(s.print_forms_data && s.do_not_shade_form_data);
    assert!(!s.print_postscript_over_text);
    assert_eq!((s.grid_h, s.grid_v, s.grid_origin_x, s.grid_origin_y), (9.0, 12.0, 18.0, 24.0));
    assert_eq!((s.grid_every_h, s.grid_every_v), (2, 3));
    assert!(!s.grid_use_margins);
    assert!(!s.embed_true_type_fonts);
    assert!(s.save_subset_fonts && s.embed_system_fonts);
}
#[test]
fn docx_save_keeps_imported_settings_and_body() {
    let input = fixture(Some(ALL));
    let d = read_xml(&input).unwrap();
    let bytes = crate::write(&d).unwrap();
    let pkg = crate::package::Package::open(&bytes).unwrap();
    let saved = pkg.xml("word/settings.xml").unwrap().unwrap();
    assert_eq!(vars(&saved), vec![("Tax".into(), "A&B".into()), ("empty".into(), "".into())]);
    assert_eq!(saved.child("w:hyphenationZone").unwrap().attr("w:val"), Some("250"));
    let back = crate::read(&bytes).unwrap();
    assert_eq!(back.settings.view, Some(SavedView::Web));
    assert_eq!(back.settings.grid_h, 9.0);
    assert_eq!(back.settings.doc_vars[0].value, "A&B");
    assert_eq!(back.body[0].as_para().unwrap().plain_text(), "kept text");
}
#[test]
fn old_settings_and_missing_docpr_keep_their_defaults() {
    let empty = fixture(None);
    let r = converted(&empty);
    assert!(r.child("w:view").is_none());
    assert!(r.child("w:docVars").is_none());
    let d = read_xml(&empty).unwrap();
    assert_eq!(d.settings.compat_mode, 11);
    assert_eq!(d.settings.default_tab, 36.0);
    let input = fixture(Some(
        r#"<q:defaultTabStop q:val="480"/><q:compat><q:wrapTrailSpaces/></q:compat><q:view q:val="outline"/><f:zoom q:percent="222"/><q:unknown><q:printFormsData/></q:unknown>"#,
    ));
    let r = converted(&input);
    assert_eq!(r.child("w:defaultTabStop").unwrap().attr("w:val"), Some("480"));
    assert!(r.child("w:compat").unwrap().child("w:wrapTrailSpaces").is_some());
    assert!(r.child("w:zoom").is_none());
    assert!(r.child("w:printFormsData").is_none());
    let d = read_xml(&input).unwrap();
    assert_eq!(d.settings.view, Some(SavedView::Outline));
    assert_eq!(d.settings.default_tab, 24.0);
    assert!(d.settings.wrap_trail_spaces);
}

#[test]
fn converted_settings_follow_modern_schema_order() {
    let input = fixture(Some(ALL));
    let r = converted(&input);
    let expected = [
        "w:view",
        "w:zoom",
        "w:printPostScriptOverText",
        "w:printFormsData",
        "w:embedTrueTypeFonts",
        "w:embedSystemFonts",
        "w:saveSubsetFonts",
        "w:mirrorMargins",
        "w:gutterAtTop",
        "w:autoHyphenation",
        "w:consecutiveHyphenLimit",
        "w:hyphenationZone",
        "w:doNotHyphenateCaps",
        "w:evenAndOddHeaders",
        "w:bookFoldRevPrinting",
        "w:bookFoldPrintingSheets",
        "w:drawingGridHorizontalSpacing",
        "w:drawingGridVerticalSpacing",
        "w:displayHorizontalDrawingGridEvery",
        "w:displayVerticalDrawingGridEvery",
        "w:doNotUseMarginsForDrawingGridOrigin",
        "w:drawingGridHorizontalOrigin",
        "w:drawingGridVerticalOrigin",
        "w:doNotShadeFormData",
        "w:printTwoOnOne",
        "w:compat",
        "w:docVars",
    ];
    let actual: Vec<_> = r.els().map(|e| e.name.as_str()).collect();
    assert_eq!(actual, expected);
}
