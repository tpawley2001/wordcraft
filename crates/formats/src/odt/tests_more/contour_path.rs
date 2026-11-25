//! #7244: a frame's wrap outline stored as a path (ODF 1.3 §10.4.11 `draw:contour-path`,
//! `svg:d` in its `svg:viewBox`) is read as the same wrap polygon as the equivalent
//! `draw:contour-polygon`, and saved back (as a polygon).

use crate::odt::import;
use crate::odt::tests::{NS_T, content_of, export_model, zip_of};
use wordcraft_doc::Document;
use wordcraft_doc::para::Wrap;

const NS_D: &str = r#"xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink""#;

fn png() -> Vec<u8> {
    let img = image::RgbaImage::from_fn(10, 10, |_, _| image::Rgba([0, 0, 0, 255]));
    let mut b = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut b), image::ImageFormat::Png).unwrap();
    b
}

/// A document with one Tight-wrapped picture whose frame holds `outline`.
fn open(outline: &str) -> Document {
    let content = format!(
        r#"<office:document-content {NS_T} {NS_D}><office:automatic-styles><style:style style:name="fr1" style:family="graphic"><style:graphic-properties style:wrap="parallel" style:wrap-contour="true" style:wrap-contour-mode="outside" style:horizontal-pos="left" style:horizontal-rel="paragraph"/></style:style></office:automatic-styles><office:body><office:text><text:p><draw:frame draw:style-name="fr1" text:anchor-type="paragraph" svg:width="120pt" svg:height="60pt"><draw:image xlink:href="Pictures/p.png"/>{outline}</draw:frame>Text around it.</text:p></office:text></office:body></office:document-content>"#
    );
    import(&zip_of(&[("content.xml", content.as_bytes()), ("Pictures/p.png", &png())])).unwrap()
}

fn float(d: &Document) -> wordcraft_doc::para::Float {
    d.body.iter().find_map(|b| b.as_para()).and_then(|p| p.objects.iter().find_map(|o| o.frame().map(|(_, _, f)| f.clone()))).unwrap()
}

fn polygon(d: &Document) -> Option<Vec<[i32; 2]>> {
    float(d).wrap_polygon.as_deref().map(|p| p.points.clone())
}

fn path(vb: &str, d: &str) -> String {
    format!(r#"<draw:contour-path svg:width="120pt" svg:height="60pt" svg:viewBox="{vb}" svg:d="{d}" draw:recreate-on-edit="false"/>"#)
}

fn poly(vb: &str, points: &str) -> String {
    format!(r#"<draw:contour-polygon svg:width="120pt" svg:height="60pt" svg:viewBox="{vb}" draw:points="{points}" draw:recreate-on-edit="false"/>"#)
}

#[test]
fn a_path_outline_is_the_same_polygon_as_its_polygon_form() {
    let want = polygon(&open(&poly("0 0 21600 21600", "0,0 0,21600 21600,21600")));
    assert_eq!(want, Some(vec![[0, 0], [0, 21600], [21600, 21600]]));
    for d in ["M 0 0 L 0 21600 L 21600 21600 Z", "m 0 0 l 0 21600 l 21600 0 z", "M0,0 L0,21600 21600,21600Z"] {
        let doc = open(&path("0 0 21600 21600", d));
        assert_eq!(float(&doc).wrap, Wrap::Tight, "{d}");
        assert_eq!(polygon(&doc), want, "{d}");
    }
}

#[test]
fn the_view_box_scales_the_path() {
    let want = polygon(&open(&poly("0 0 1000 1000", "500,0 1000,1000 0,1000")));
    assert_eq!(want, Some(vec![[10800, 0], [21600, 21600], [0, 21600]]));
    assert_eq!(polygon(&open(&path("0 0 1000 1000", "M 500 0 L 1000 1000 L 0 1000 Z"))), want);
    // A view box that doesn't start at 0,0.
    assert_eq!(polygon(&open(&path("100 100 1000 1000", "M 600 100 L 1100 1100 L 100 1100 Z"))), want);
}

#[test]
fn curves_become_points_along_them() {
    let p = polygon(&open(&path("0 0 21600 21600", "M 0 10800 C 0 0 21600 0 21600 10800 L 21600 21600 L 0 21600 Z"))).expect("a polygon");
    assert!(p.len() > 4, "the curve is followed in steps: {p:?}");
    assert_eq!(p.first(), Some(&[0, 10800]), "{p:?}");
    assert!(p.contains(&[21600, 21600]) && p.contains(&[0, 21600]), "{p:?}");
    assert!(p.iter().all(|[x, y]| (0..=21600).contains(x) && (0..=21600).contains(y)), "{p:?}");
    // The curve bulges up past the straight top corners' line (y = 10800) towards y = 2700.
    let top = p.iter().map(|[_, y]| *y).min().unwrap();
    assert!((2600..=2800).contains(&top), "{top} {p:?}");
}

#[test]
fn the_first_subpath_with_three_points_is_the_outline() {
    let d = "M 0 0 L 100 0 M 0 0 L 0 21600 L 21600 21600 Z M 5 5 L 6 6 L 5 6 Z";
    assert_eq!(polygon(&open(&path("0 0 21600 21600", d))), Some(vec![[0, 0], [0, 21600], [21600, 21600]]));
}

#[test]
fn unusable_paths_give_no_polygon_but_keep_the_contour_wrap() {
    for (vb, d) in [
        ("0 0 21600 21600", "M 0 0"),
        ("0 0 21600 21600", "M 0 0 L 10 10"),
        ("0 0 21600 21600", "not a path"),
        ("0 0 0 0", "M 0 0 L 0 21600 L 21600 21600 Z"),
        // Well outside its view box: another coordinate system, worked out from the object.
        ("0 0 100 100", "M 0 0 L 100 150 L 0 100 Z"),
    ] {
        let doc = open(&path(vb, d));
        assert_eq!(float(&doc).wrap, Wrap::Tight, "{vb} {d}");
        assert_eq!(polygon(&doc), None, "{vb} {d}");
    }
}

#[test]
fn a_path_outline_saves_as_a_polygon_and_reopens_the_same() {
    let doc = open(&path("0 0 21600 21600", "M 0 0 L 0 21600 L 21600 21600 Z"));
    let saved = export_model(&doc).unwrap();
    let c = content_of(&saved);
    assert!(c.contains(r#"draw:points="0,0 0,21600 21600,21600""#), "{c}");
    let back = float(&import(&saved).unwrap());
    assert_eq!(back.wrap_polygon, float(&doc).wrap_polygon);
}

#[test]
fn a_huge_path_stays_bounded() {
    let mut d = String::from("M 0 0");
    for i in 0..200_000u32 {
        d.push_str(&format!(" L {} {}", i % 21600, (i * 7) % 21600));
    }
    d.push_str(" Z");
    let started = std::time::Instant::now();
    let p = polygon(&open(&path("0 0 21600 21600", &d)));
    assert!(p.is_some_and(|p| p.len() <= wordcraft_doc::wrap::MAX_WRAP_POINTS));
    assert!(started.elapsed() < std::time::Duration::from_secs(20), "{:?}", started.elapsed());
}
