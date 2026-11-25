//! Pictures keep their title (`svg:title`, before `svg:desc`), their mirroring (`style:mirror` on
//! the frame's graphic properties) and their brightness, contrast and transparency
//! (`draw:luminance`, `draw:contrast`, `draw:image-opacity`) on open and save (#7218, #7219, #7220).
//! Today the reader runs the title's text into the description ("LogoOur logo"): the title goes to
//! `float.alt.title` only.

use crate::odt::tests::{NS_T, content_of, zip_of};
use crate::odt::{export, import};
use wordcraft_doc::Document;
use wordcraft_doc::para::InlineObject;
use wordcraft_doc::picfx::PicFx;

const NS_D: &str = r#"xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink""#;

/// Each picture's (description, title, (flip_h, flip_v), fx).
fn looks(d: &Document) -> Vec<(String, String, (bool, bool), PicFx)> {
    d.body
        .iter()
        .filter_map(|b| b.as_para())
        .flat_map(|p| p.objects.iter())
        .filter_map(|o| match o {
            InlineObject::Image { alt, float, fx, .. } => Some((alt.clone(), float.alt.title.clone(), (float.flip_h, float.flip_v), *fx)),
            _ => None,
        })
        .collect()
}

/// One in-line picture per graphic style `fr<i>` with `props` on its graphic properties, and
/// `inner` (title/desc) inside its frame.
fn open(pics: &[(&str, &str)]) -> Document {
    let png = [b"\x89PNG\r\n\x1a\n".as_slice(), &[7u8; 64]].concat();
    let mut styles = String::new();
    let mut paras = String::new();
    for (i, (props, inner)) in pics.iter().enumerate() {
        styles.push_str(&format!(r#"<style:style style:name="fr{i}" style:family="graphic"><style:graphic-properties {props}/></style:style>"#));
        paras.push_str(&format!(
            r#"<text:p><draw:frame draw:style-name="fr{i}" text:anchor-type="as-char" svg:width="1in" svg:height="1in"><draw:image xlink:href="Pictures/a.png"/>{inner}</draw:frame></text:p>"#
        ));
    }
    let content = format!(
        r#"<office:document-content {NS_T} {NS_D}><office:automatic-styles>{styles}</office:automatic-styles><office:body><office:text>{paras}</office:text></office:body></office:document-content>"#
    );
    import(&zip_of(&[("content.xml", content.as_bytes()), ("Pictures/a.png", &png)])).unwrap()
}

fn s(v: &str) -> String {
    v.to_string()
}

#[test]
fn picture_title_opens_and_saves_before_its_description() {
    let d = open(&[("", "<svg:title>Logo</svg:title><svg:desc>Our logo</svg:desc>")]);
    assert_eq!(looks(&d), [(s("Our logo"), s("Logo"), (false, false), PicFx::default())]);
    let c = content_of(&export(&d).unwrap());
    let t = c.find("<svg:title>Logo</svg:title>").unwrap_or_else(|| panic!("no svg:title: {c}"));
    let desc = c.find("<svg:desc>Our logo</svg:desc>").unwrap_or_else(|| panic!("no svg:desc: {c}"));
    assert!(t < desc, "title must come before desc: {c}");
    assert_eq!(looks(&import(&export(&d).unwrap()).unwrap()), looks(&d));
}

#[test]
fn picture_mirroring_opens_and_saves() {
    let d =
        open(&[(r#"style:mirror="horizontal""#, ""), (r#"style:mirror="vertical""#, ""), (r#"style:mirror="horizontal vertical""#, ""), ("", "")]);
    let flips: Vec<(bool, bool)> = looks(&d).iter().map(|l| l.2).collect();
    assert_eq!(flips, [(true, false), (false, true), (true, true), (false, false)]);
    let c = content_of(&export(&d).unwrap());
    for m in [r#"style:mirror="horizontal""#, r#"style:mirror="vertical""#, r#"style:mirror="horizontal vertical""#] {
        assert!(c.contains(m), "missing {m}: {c}");
    }
    assert_eq!(c.matches("style:mirror=").count(), 3, "a plain picture is not mirrored: {c}");
    assert_eq!(looks(&import(&export(&d).unwrap()).unwrap()), looks(&d));
}

#[test]
fn picture_brightness_contrast_and_transparency_open_and_save() {
    let d = open(&[(r#"draw:luminance="20%" draw:contrast="-40%""#, ""), (r#"draw:image-opacity="60%""#, ""), ("", "")]);
    let fx: Vec<PicFx> = looks(&d).iter().map(|l| l.3).collect();
    assert_eq!(fx, [PicFx::new(20_000, -40_000, 0), PicFx::new(0, 0, 40_000), PicFx::default()]);
    let c = content_of(&export(&d).unwrap());
    for a in [r#"draw:luminance="20%""#, r#"draw:contrast="-40%""#, r#"draw:image-opacity="60%""#] {
        assert!(c.contains(a), "missing {a}: {c}");
    }
    assert_eq!(c.matches("draw:luminance=").count(), 1, "{c}");
    assert_eq!(c.matches("draw:image-opacity=").count(), 1, "{c}");
    assert_eq!(looks(&import(&export(&d).unwrap()).unwrap()), looks(&d));
}

#[test]
fn out_of_range_and_garbage_corrections_clamp_or_are_ignored() {
    let d = open(&[
        (r#"draw:luminance="-500%" draw:contrast="abc" draw:image-opacity="1e999%""#, ""),
        (r#"style:mirror="sideways" draw:image-opacity="-20%""#, ""),
    ]);
    let l = looks(&d);
    assert_eq!(l[0].3.bright, -100_000);
    assert_eq!(l[0].3.contrast, 0);
    assert!((0..=100_000).contains(&l[0].3.transparency));
    assert_eq!(l[1].2, (false, false));
    assert_eq!(l[1].3.transparency, 100_000, "opacity below 0 % = fully transparent");
    let c = content_of(&export(&d).unwrap());
    assert!(c.contains(r#"draw:luminance="-100%""#), "{c}");
}
