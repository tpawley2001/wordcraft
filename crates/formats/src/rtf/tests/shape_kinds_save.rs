//! Saving shapes to RTF keeps their kind, wrap and text-less shapes (#7427): `shapeType` is the
//! MSOSPT number ([MS-ODRAW] 2.4.24) of the kind, `\shpwr`/`\shpwrk` the wrap, and a shape with no
//! text writes no `\shptxt`, which would reopen it as a text box.

use super::*;
use wordcraft_doc::para::{InlineObject, ShapeKind, Wrap, WrapText};

const SOURCE: &str = r"{\rtf1\ansi\deff0{\fonttbl{\f0\fmodern Courier New;}}\f0\fs24 Before\par {\shp{\*\shpinst\shpleft0\shptop0\shpright4000\shpbottom2000\shpbxcolumn\shpbypara\shpwr2\shpwrk2\shpfblwtxt0\shpz0\shplid1025{\sp{\sn shapeType}{\sv 3}}{\shptxt \pard label\par}}}{\shp{\*\shpinst\shpleft0\shptop2400\shpright6400\shpbottom7440\shpbxcolumn\shpbypara\shpwr1\shpwrk0\shpfblwtxt0\shpz1\shplid1026{\sp{\sn shapeType}{\sv 1}}{\sp{\sn fillColor}{\sv 255}}}}AFTER\par}";

fn shapes(d: &wordcraft_doc::Document) -> Vec<(ShapeKind, f32, f32, Wrap, WrapText, bool)> {
    d.body
        .iter()
        .filter_map(|b| b.as_para())
        .flat_map(|p| p.objects.iter())
        .filter_map(|o| match o {
            InlineObject::Shape { kind, w, h, float, story, .. } => Some((*kind, *w, *h, float.wrap, float.wrap_text, story.is_none())),
            _ => None,
        })
        .collect()
}

#[test]
fn shapes_keep_kind_size_and_wrap_through_a_save() {
    let d = import(SOURCE.as_bytes()).expect("opens");
    let first = shapes(&d);
    assert_eq!(first.len(), 2, "{first:?}");
    assert_eq!((first[0].0, first[0].3, first[0].4, first[0].5), (ShapeKind::Ellipse, Wrap::Square, WrapText::Right, false));
    assert_eq!((first[1].0, first[1].3, first[1].5), (ShapeKind::Rectangle, Wrap::TopAndBottom, true));
    let rtf = export(&d);
    let again = shapes(&import(rtf.as_bytes()).expect("reopens"));
    assert_eq!(again, first, "{rtf}");
}

#[test]
fn an_ellipse_saves_as_shape_type_3() {
    let d = import(SOURCE.as_bytes()).expect("opens");
    let rtf = export(&d);
    assert!(rtf.contains(r"{\sn shapeType}{\sv 3}"), "{rtf}");
    assert_eq!(rtf.matches(r"\shptxt").count(), 1, "only the oval has text: {rtf}");
}
