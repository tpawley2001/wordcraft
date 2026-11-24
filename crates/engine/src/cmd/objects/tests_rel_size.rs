//! A drawing sized relative to the page (`Float::rel_h`, DOCX `wp14:sizeRelV`) follows a page size
//! change; sizing it by hand makes that side absolute again, so it saves without its relative size.
use super::*;

fn height(s: &Session) -> (f32, Option<wordcraft_doc::para::RelSize>) {
    let (_, o) = selected(s).unwrap();
    let (_, h, f) = o.frame().unwrap();
    (h, f.rel_h)
}

#[test]
fn a_full_page_shape_follows_the_page_size_until_resized() {
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.run("layout.size", &json!({"name": "Letter"})).unwrap();
    s.run("insert.shape", &json!({"kind": "rectangle", "width": 100, "height": 50})).unwrap();
    with_obj(&mut s, |o| {
        if let Some(f) = o.float_mut() {
            f.wrap = Wrap::BehindText;
            f.rel_h = Some(wordcraft_doc::para::RelSize { from: wordcraft_doc::para::SizeFrom::Page, pct: 1.0 });
        }
    })
    .unwrap();
    s.doc.resolve_relative_sizes();
    let (letter, _) = height(&s);
    s.run("layout.size", &json!({"name": "A4"})).unwrap();
    let (a4, rel) = height(&s);
    assert!(a4 > letter && (a4 - 841.89).abs() < 0.05, "{letter} -> {a4}");
    assert!(rel.is_some());

    s.run("picture.size", &json!({"height": 200})).unwrap();
    assert_eq!(height(&s).1, None, "a height set by hand is absolute");
    let bytes = wordcraft_docx::write(&s.doc).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("word/document.xml").unwrap(), &mut xml).unwrap();
    assert!(xml.contains("<wp:anchor") && !xml.contains("wp14:sizeRelV"), "{xml}");
}
