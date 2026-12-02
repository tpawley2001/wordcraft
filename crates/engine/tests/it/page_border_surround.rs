//! Page borders measured from the text (`w:offsetFrom="text"`, ECMA-376 §17.6.10) go round the
//! header and footer unless `w:bordersDoNotSurroundHeader` / `w:bordersDoNotSurroundFooter`
//! (§17.15.1.16-17) leave them out; measured from the page they stay their space in from the edge.
//! The numbers are Word's (Microsoft 365, its PDF): Letter, 72 pt margins, header and footer 36 pt
//! from the edge with a line each, a 1 pt single border 4 pt from the text or page on every side.

use std::io::Write;
use wordcraft_layout::{LayoutCache, LayoutOptions, Placed, layout};

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PR: &str = "http://schemas.openxmlformats.org/package/2006/relationships";

fn docx(offset_from: &str, settings: &str) -> Vec<u8> {
    let rel = |id: &str, kind: &str, target: &str| format!(r#"<Relationship Id="{id}" Type="{R}/{kind}" Target="{target}"/>"#);
    let root = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="{PR}">{}</Relationships>"#,
        rel("rId1", "officeDocument", "word/document.xml")
    );
    let rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="{PR}">{}{}{}</Relationships>"#,
        rel("rId1", "settings", "settings.xml"),
        rel("rId2", "header", "header1.xml"),
        rel("rId3", "footer", "footer1.xml")
    );
    let sides: String =
        ["top", "left", "bottom", "right"].iter().map(|n| format!(r#"<w:{n} w:val="single" w:sz="8" w:space="4" w:color="000000"/>"#)).collect();
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="{W}" xmlns:r="{R}"><w:body><w:p><w:r><w:t>Body</w:t></w:r></w:p><w:sectPr><w:headerReference w:type="default" r:id="rId2"/><w:footerReference w:type="default" r:id="rId3"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/><w:pgBorders w:offsetFrom="{offset_from}">{sides}</w:pgBorders></w:sectPr></w:body></w:document>"#
    );
    let story = |tag: &str, text: &str| {
        format!(r#"<?xml version="1.0" encoding="UTF-8"?><w:{tag} xmlns:w="{W}"><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:{tag}>"#)
    };
    let set = format!(r#"<?xml version="1.0" encoding="UTF-8"?><w:settings xmlns:w="{W}">{settings}</w:settings>"#);
    let parts = [
        ("_rels/.rels", root),
        ("word/_rels/document.xml.rels", rels),
        ("word/document.xml", doc),
        ("word/settings.xml", set),
        ("word/header1.xml", story("hdr", "Header")),
        ("word/footer1.xml", story("ftr", "Footer")),
    ];
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in &parts {
        zw.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(bytes.as_bytes()).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

/// The first page's border lines: their (inner, outer) edges, (left, top, right, bottom).
fn edges(bytes: &[u8]) -> ([f32; 4], [f32; 4]) {
    let d = wordcraft_docx::read(bytes).unwrap();
    let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
    let p = &l.pages[0];
    assert!(p.header_story.is_some() && p.footer_story.is_some(), "the page shows its header and footer");
    let rules: Vec<(f32, f32, f32, f32, f32)> = p
        .items
        .iter()
        .take(p.borders)
        .filter_map(|i| if let Placed::Rule { x0, y0, x1, y1, border } = i { Some((*x0, *y0, *x1, *y1, border.width / 2.0)) } else { None })
        .collect();
    assert_eq!(rules.len(), 4, "{rules:?}");
    let v: Vec<_> = rules.iter().filter(|r| r.0 == r.2).collect();
    let h: Vec<_> = rules.iter().filter(|r| r.1 == r.3).collect();
    let left = v.iter().min_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
    let right = v.iter().max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
    let top = h.iter().min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
    let bottom = h.iter().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
    (
        [left.0 + left.4, top.1 + top.4, right.0 - right.4, bottom.1 - bottom.4],
        [left.0 - left.4, top.1 - top.4, right.0 + right.4, bottom.1 + bottom.4],
    )
}

fn near(got: [f32; 4], want: [f32; 4]) -> bool {
    got.iter().zip(want).all(|(g, w)| (g - w).abs() <= 0.05)
}

#[test]
fn text_borders_surround_the_header_and_footer() {
    let (inner, outer) = edges(&docx("text", ""));
    assert!(near(inner, [68.0, 32.0, 544.0, 760.0]), "inner {inner:?}");
    assert!(near(outer, [67.0, 31.0, 545.0, 761.0]), "outer {outer:?}");
}

#[test]
fn do_not_surround_keeps_text_borders_at_the_margins() {
    let (inner, outer) = edges(&docx("text", "<w:bordersDoNotSurroundHeader/><w:bordersDoNotSurroundFooter/>"));
    assert!(near(inner, [68.0, 68.0, 544.0, 724.0]), "inner {inner:?}");
    assert!(near(outer, [67.0, 67.0, 545.0, 725.0]), "outer {outer:?}");
}

#[test]
fn page_borders_sit_their_space_in_from_the_page_edge() {
    let (_, outer) = edges(&docx("page", ""));
    assert!(near(outer, [4.0, 4.0, 608.0, 788.0]), "outer {outer:?}");
}
