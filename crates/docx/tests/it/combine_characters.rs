//! Combine Characters (Home › Paragraph › Asian Layout) is an EQ field in Word
//! (`eq \o(\s\up6(above),\s\do2(below))`, ECMA-376 Part 1 §17.16.5.20), its runs set at the small
//! size: saved and reopened, the field code and the run size stay.

use wordcraft_doc::eq::Combine;
use wordcraft_doc::props::CharProps;
use wordcraft_doc::{Document, InlineObject, Paragraph, para_block};

#[test]
fn a_combine_field_keeps_its_code_and_size() {
    let c = Combine::split("株式会社").unwrap();
    let mut p = Paragraph::with_text("ab", CharProps::default());
    let field =
        InlineObject::Field { instr: c.instr(), result: c.text(), locked: false, dirty: false, code: false, form: String::new(), code_paras: None };
    p.insert_object(1, field, &CharProps { size: Some(5.5), ..Default::default() }).unwrap();
    let mut d = Document::new();
    d.body = vec![para_block(p)];
    let bytes = wordcraft_docx::write(&d).unwrap();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes.clone())).unwrap();
    let mut xml = String::new();
    std::io::Read::read_to_string(&mut z.by_name("word/document.xml").unwrap(), &mut xml).unwrap();
    // The field code's run is at 5.5 pt (11 half-points).
    let code = xml.find("<w:instrText").expect("a field code");
    let run = xml.get(..code).and_then(|s| s.rfind("<w:r>")).expect("its run");
    assert!(xml.get(run..code).is_some_and(|r| r.contains(r#"<w:sz w:val="11"/>"#)), "{xml}");
    assert!(!xml.contains("eastAsianLayout"), "no run property for it: {xml}");
    let back = wordcraft_docx::read(&bytes).unwrap();
    let para = back.body.iter().find_map(|b| b.as_para()).unwrap();
    let off = para.text.find(wordcraft_doc::para::OBJ).expect("the field");
    let Some(InlineObject::Field { instr, .. }) = para.object_at(off) else { panic!("no field: {:?}", para.objects) };
    assert_eq!(Combine::parse(instr), Some(c));
    assert_eq!(para.props_of_char(off).size, Some(5.5));
}
