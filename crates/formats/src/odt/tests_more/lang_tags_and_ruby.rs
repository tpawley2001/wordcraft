//! Language tags the separate language, script and country attributes can't state (ODF 1.3
//! §20.343 `style:rfc-language-tag` and its `-asian`/`-complex` forms, e.g. `de-DE-1901`), and
//! each ruby's alignment (§20.349 `style:ruby-align`) and reading size (the `text:ruby-text`
//! style's font size) kept on open and save (#7490, #7495).

use crate::odt::tests::{NS_T, content_of, export_model, package};
use crate::odt::{export, import};
use wordcraft_doc::para::{InlineObject, RubyAlign};
use wordcraft_doc::props::CharProps;
use wordcraft_doc::{Document, Paragraph, para_block};

fn spans(props: &[&str]) -> Document {
    let styles: String = props
        .iter()
        .enumerate()
        .map(|(i, p)| format!(r#"<style:style style:name="T{i}" style:family="text"><style:text-properties {p}/></style:style>"#))
        .collect();
    let body: String = (0..props.len()).map(|i| format!(r#"<text:span text:style-name="T{i}">s{i}</text:span>|"#)).collect();
    let content = format!(
        r#"<office:document-content {NS_T}><office:automatic-styles>{styles}</office:automatic-styles><office:body><office:text><text:p>{body}</text:p></office:text></office:body></office:document-content>"#
    );
    import(&package(&content, None)).unwrap()
}

/// The formatting of each `sN` span.
fn runs(d: &Document) -> Vec<CharProps> {
    let p = d.body[0].as_para().unwrap();
    p.run_ranges()
        .filter(|(r, _)| p.text.get(r.clone()).is_some_and(|t| t.trim_start_matches('|').starts_with('s')))
        .map(|(_, props)| props.clone())
        .collect()
}

#[test]
fn an_rfc_language_tag_is_the_runs_language() {
    let d = spans(&[
        r#"fo:language="de" fo:country="DE" style:rfc-language-tag="de-DE-1901""#,
        r#"style:rfc-language-tag="de-DE-1901""#,
        r#"fo:language="fr" fo:country="FR""#,
        r#"fo:language="de" fo:country="DE" style:rfc-language-tag="de DE&lt;1901""#,
        r#"style:language-asian="ja" style:country-asian="JP" style:rfc-language-tag-asian="ja-Latn-JP-hepburn""#,
        r#"style:language-complex="he" style:country-complex="IL" style:rfc-language-tag-complex="he-IL-x-test""#,
    ]);
    let r = runs(&d);
    assert_eq!(r.len(), 6, "{r:?}");
    assert_eq!(r[0].lang.as_deref(), Some("de-DE-1901"));
    assert_eq!(r[1].lang.as_deref(), Some("de-DE-1901"));
    assert_eq!(r[2].lang.as_deref(), Some("fr-FR"));
    assert_eq!(r[3].lang.as_deref(), Some("de-DE"), "a malformed tag is ignored");
    assert_eq!(r[4].lang_ea.as_deref(), Some("ja-Latn-JP-hepburn"));
    assert_eq!(r[5].lang_bidi.as_deref(), Some("he-IL-x-test"));
}

#[test]
fn a_language_variant_is_written_as_an_rfc_language_tag_and_read_back() {
    let d = spans(&[
        r#"style:rfc-language-tag="de-DE-1901""#,
        r#"style:language-asian="ja" style:country-asian="JP" style:rfc-language-tag-asian="ja-Latn-JP-hepburn""#,
        r#"style:language-complex="he" style:country-complex="IL" style:rfc-language-tag-complex="he-IL-x-test""#,
    ]);
    let saved = export_model(&d).unwrap();
    let c = content_of(&saved);
    assert!(c.contains(r#"fo:language="de" fo:country="DE" style:rfc-language-tag="de-DE-1901""#), "{c}");
    assert!(c.contains(r#"style:rfc-language-tag-asian="ja-Latn-JP-hepburn""#), "{c}");
    assert!(c.contains(r#"style:rfc-language-tag-complex="he-IL-x-test""#), "{c}");
    let r = runs(&import(&saved).unwrap());
    assert_eq!(r[0].lang.as_deref(), Some("de-DE-1901"));
    assert_eq!(r[1].lang_ea.as_deref(), Some("ja-Latn-JP-hepburn"));
    assert_eq!(r[2].lang_bidi.as_deref(), Some("he-IL-x-test"));
}

#[test]
fn tags_the_separate_attributes_state_get_no_rfc_language_tag() {
    let d = spans(&[
        r#"fo:language="fr" fo:country="FR""#,
        r#"fo:language="sr" fo:script="Latn" fo:country="RS""#,
        r#"style:language-asian="zh" style:script-asian="Hant" style:country-asian="TW""#,
    ]);
    let saved = export_model(&d).unwrap();
    let c = content_of(&saved);
    assert!(!c.contains("rfc-language-tag"), "{c}");
    let r = runs(&import(&saved).unwrap());
    assert_eq!(r[0].lang.as_deref(), Some("fr-FR"));
    assert_eq!(r[1].lang.as_deref(), Some("sr-Latn-RS"));
    assert_eq!(r[2].lang_ea.as_deref(), Some("zh-Hant-TW"));
}

/// Each ruby of the first paragraph: (base, align, size).
fn rubies(d: &Document) -> Vec<(String, RubyAlign, f32, f32)> {
    let p = d.body.iter().find_map(|b| b.as_para()).unwrap();
    p.objects
        .iter()
        .filter_map(|o| match o {
            InlineObject::Ruby { base, align, size, base_size, .. } => Some((base.clone(), *align, *size, *base_size)),
            _ => None,
        })
        .collect()
}

fn open_rubies(rubies: &[(&str, Option<&str>)]) -> Document {
    let mut styles = String::new();
    let mut body = String::new();
    for (i, (align, size)) in rubies.iter().enumerate() {
        styles.push_str(&format!(
            r#"<style:style style:name="Ru{i}" style:family="ruby"><style:ruby-properties style:ruby-position="above" style:ruby-align="{align}"/></style:style>"#
        ));
        let rt = match size {
            Some(s) => {
                styles.push_str(&format!(
                    r#"<style:style style:name="RT{i}" style:family="text"><style:text-properties fo:font-size="{s}"/></style:style>"#
                ));
                format!(r#"<text:ruby-text text:style-name="RT{i}">かんじ</text:ruby-text>"#)
            }
            None => "<text:ruby-text>かんじ</text:ruby-text>".to_string(),
        };
        body.push_str(&format!(r#"<text:ruby text:style-name="Ru{i}"><text:ruby-base>字{i}</text:ruby-base>{rt}</text:ruby> "#));
    }
    let content = format!(
        r#"<office:document-content {NS_T}><office:automatic-styles>{styles}</office:automatic-styles><office:body><office:text><text:p>{body}</text:p></office:text></office:body></office:document-content>"#
    );
    import(&package(&content, None)).unwrap()
}

/// The size a new guide over `base_size` text gets by default.
fn default_size(base_size: f32) -> f32 {
    match crate::model::ruby_object("a".into(), "b".into(), base_size) {
        InlineObject::Ruby { size, .. } => size,
        _ => f32::NAN,
    }
}

#[test]
fn a_rubys_alignment_and_reading_size_are_read() {
    let d = open_rubies(&[
        ("right", Some("8pt")),
        ("left", Some("18pt")),
        ("distribute-letter", None),
        ("distribute-space", None),
        ("center", None),
        ("bogus", None),
    ]);
    let r = rubies(&d);
    assert_eq!(r.len(), 6, "{r:?}");
    let aligns: Vec<RubyAlign> = r.iter().map(|x| x.1).collect();
    use RubyAlign::*;
    assert_eq!(aligns, vec![Right, Left, DistributeLetter, DistributeSpace, Center, Center]);
    assert_eq!(r[0].2, 8.0);
    assert_eq!(r[1].2, 18.0);
    for x in &r[2..] {
        assert_eq!(x.2, default_size(x.3), "no reading size stated: the default for the base size {x:?}");
    }
}

#[test]
fn a_rubys_alignment_and_reading_size_are_written_and_read_back() {
    let d = open_rubies(&[("right", Some("8pt")), ("left", Some("18pt")), ("distribute-space", None), ("center", None)]);
    let saved = export_model(&d).unwrap();
    let c = content_of(&saved);
    for v in ["right", "left", "distribute-space", "center"] {
        assert!(c.contains(&format!(r#"<style:ruby-properties style:ruby-position="above" style:ruby-align="{v}"/>"#)), "{v}: {c}");
    }
    assert!(c.contains(r#"fo:font-size="8pt""#) && c.contains(r#"fo:font-size="18pt""#), "{c}");
    // A guide in the default size keeps an unstyled reading.
    assert!(c.contains("<text:ruby-base>字3</text:ruby-base><text:ruby-text>かんじ</text:ruby-text>"), "{c}");
    let r = rubies(&import(&saved).unwrap());
    let got: Vec<(RubyAlign, f32)> = r.iter().map(|x| (x.1, x.2)).collect();
    use RubyAlign::*;
    assert_eq!(got[..2], [(Right, 8.0), (Left, 18.0)]);
    assert_eq!((got[2].0, got[3].0), (DistributeSpace, Center));
    // Saved again as read, nothing changes either.
    let again = rubies(&import(&export(&import(&saved).unwrap()).unwrap()).unwrap());
    assert_eq!(again.iter().map(|x| (x.1, x.2)).collect::<Vec<_>>(), got);
}

/// A guide from a Word file (right-aligned beside vertical text, 8 pt over 20 pt text) saved as ODT.
#[test]
fn a_guide_from_the_model_keeps_its_alignment_and_size() {
    let props = CharProps { size: Some(20.0), ..Default::default() };
    let mut p = Paragraph::with_text("x", props.clone());
    for (i, align) in [RubyAlign::RightVertical, RubyAlign::DistributeLetter].into_iter().enumerate() {
        let mut obj = crate::model::ruby_object(format!("漢{i}"), "かん".into(), 20.0);
        if let InlineObject::Ruby { align: a, size, raise, base_size, .. } = &mut obj {
            *a = align;
            *size = 8.0;
            *raise = wordcraft_doc::para::ruby_raise(0.0, *base_size, 8.0);
        }
        let n = p.len();
        p.insert_object(n, obj, &props).unwrap();
    }
    let mut d = Document::new();
    d.body = vec![para_block(p)];
    let saved = export_model(&d).unwrap();
    let c = content_of(&saved);
    assert!(c.contains(r#"style:ruby-align="right""#) && c.contains(r#"style:ruby-align="distribute-letter""#), "{c}");
    assert!(!c.contains("right-vertical"), "{c}");
    assert!(c.contains(r#"fo:font-size="8pt""#), "{c}");
    let r = rubies(&import(&saved).unwrap());
    assert_eq!(r.iter().map(|x| (x.1, x.2)).collect::<Vec<_>>(), vec![(RubyAlign::Right, 8.0), (RubyAlign::DistributeLetter, 8.0)]);
}
