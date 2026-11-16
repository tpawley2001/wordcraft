//! A quarter turn's `wp:effectExtent`: Word measures it as nothing (ECMA-376 Part 1 §20.4.2.6), so
//! a zero extent there is Word's own and not a file keeping no room for the turn. A turned inline
//! picture keeps whether it is a bare turn (`Float::bare_turn`) through a save at any angle.
use std::sync::Arc;

use wordcraft_doc::para::Float;
use wordcraft_doc::{Document, InlineObject, Pos};

fn picture_doc(float: Float) -> Document {
    let mut doc = Document::new();
    doc.media.insert("synthetic.png".into(), Arc::new(b"synthetic".to_vec()));
    let pic = InlineObject::Image {
        media: "synthetic.png".into(),
        w: 72.0,
        h: 36.0,
        alt: String::new(),
        float,
        crop: [0.0; 4],
        fx: Default::default(),
        ole: None,
    };
    doc.insert_object(&Pos::default(), pic, &Default::default()).unwrap();
    doc
}

fn float_of(doc: &Document) -> Float {
    let p = doc.body.first().and_then(|b| b.as_para()).unwrap();
    p.objects[0].frame().unwrap().2.clone()
}

fn document_xml(bytes: &[u8]) -> String {
    use std::io::Read;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut s = String::new();
    zip.by_name("word/document.xml").unwrap().read_to_string(&mut s).unwrap();
    s
}

#[test]
fn quarter_turns_keep_bare_or_not_through_a_save() {
    for rot in [30.0, 90.0, 180.0, 270.0] {
        // Turned here: Word's measure (zero at a quarter turn), read back as an ordinary turn.
        let doc = picture_doc(Float { rot, ..Default::default() });
        let out = wordcraft_docx::write(&doc).unwrap();
        let back = float_of(&wordcraft_docx::read(&out).unwrap());
        assert!(!back.bare_turn, "{rot}°: {}", document_xml(&out));
        assert!(back.effect.iter().all(|e| e.abs() < 0.01), "{rot}°: {:?}", back.effect);
        // A bare turn (a file that kept no room for it): read back bare again.
        let doc = picture_doc(Float { rot, bare_turn: true, ..Default::default() });
        let out = wordcraft_docx::write(&doc).unwrap();
        let back = float_of(&wordcraft_docx::read(&out).unwrap());
        assert!(back.is_bare_turn(), "{rot}° bare: {}", document_xml(&out));
        // Saved again, still bare.
        let again = float_of(&wordcraft_docx::read(&wordcraft_docx::write(&wordcraft_docx::read(&out).unwrap()).unwrap()).unwrap());
        assert!(again.is_bare_turn(), "{rot}° bare, saved twice");
    }
}
