//! `w:doNotVertAlignInTxbx` (ECMA-376 Part 1 §17.15.3, CT_Compat; text-box text ignores its
//! vertical alignment) is read into `Settings::do_not_vert_align_in_txbx` and written back once, in
//! CT_Compat's order, also inside an original `w:compat` kept on save.

use wordcraft_doc::Document;

fn settings_xml(d: &Document) -> String {
    let bytes = wordcraft_docx::write(d).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("word/settings.xml").unwrap(), &mut xml).unwrap();
    xml
}

fn rt(d: &Document) -> Document {
    wordcraft_docx::read(&wordcraft_docx::write(d).unwrap()).unwrap()
}

/// A saved document in mode 11 whose `w:compat` holds `compat` (inserted as its first children).
fn with_compat(compat: &str) -> Document {
    let mut d = Document::new();
    d.settings.compat_mode = 11;
    let bytes = wordcraft_docx::write(&d).unwrap();
    let mut zin = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for i in 0..zin.len() {
        let mut f = zin.by_index(i).unwrap();
        let name = f.name().to_string();
        let mut data = Vec::new();
        std::io::Read::read_to_end(&mut f, &mut data).unwrap();
        if name == "word/settings.xml" {
            let xml = String::from_utf8(data).unwrap();
            let xml = if xml.contains("<w:compat>") {
                xml.replacen("<w:compat>", &format!("<w:compat>{compat}"), 1)
            } else {
                xml.replacen("</w:settings>", &format!("<w:compat>{compat}</w:compat></w:settings>"), 1)
            };
            data = xml.into_bytes();
        }
        out.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut out, &data).unwrap();
    }
    wordcraft_docx::read(&out.finish().unwrap().into_inner()).unwrap()
}

#[test]
fn read_on_off_and_absent() {
    assert!(!with_compat("").settings.do_not_vert_align_in_txbx);
    assert!(with_compat("<w:doNotVertAlignInTxbx/>").settings.do_not_vert_align_in_txbx);
    assert!(!with_compat(r#"<w:doNotVertAlignInTxbx w:val="0"/>"#).settings.do_not_vert_align_in_txbx);
}

#[test]
fn model_flag_round_trips_once_in_order() {
    let mut d = Document::new();
    assert!(!settings_xml(&d).contains("doNotVertAlignInTxbx"));
    d.settings.do_not_vert_align_in_txbx = true;
    d.settings.split_pg_break_and_para_mark = true;
    d.settings.compat_mode = 11;
    let back = rt(&d);
    assert!(back.settings.do_not_vert_align_in_txbx);
    let xml = settings_xml(&back);
    assert_eq!(xml.matches("<w:doNotVertAlignInTxbx").count(), 1);
    let at = |e: &str| xml.find(e).unwrap_or_else(|| panic!("{e} missing in {xml}"));
    assert!(at("<w:splitPgBreakAndParaMark") < at("<w:doNotVertAlignInTxbx"));
    assert!(at("<w:doNotVertAlignInTxbx") < at("<w:compatSetting"));
}

#[test]
fn kept_compat_gets_it_in_place() {
    // Children the model doesn't own keep the original `w:compat`.
    let mut d = with_compat("<w:doNotBreakConstrainedForcedTable/><w:doNotVertAlignInTxbx/><w:cachedColBalance/>");
    assert!(d.settings.do_not_vert_align_in_txbx);
    let xml = settings_xml(&d);
    assert_eq!(xml.matches("<w:doNotVertAlignInTxbx").count(), 1, "{xml}");
    let at = |e: &str| xml.find(e).unwrap_or_else(|| panic!("{e} missing in {xml}"));
    assert!(at("<w:doNotBreakConstrainedForcedTable") < at("<w:doNotVertAlignInTxbx"));
    assert!(at("<w:doNotVertAlignInTxbx") < at("<w:cachedColBalance"));
    d.settings.do_not_vert_align_in_txbx = false;
    let xml = settings_xml(&d);
    assert!(!xml.contains("doNotVertAlignInTxbx"), "turned off: {xml}");
    assert!(xml.contains("<w:cachedColBalance"), "{xml}");
    // Turned on in a kept `w:compat` that lacked it: inserted before the later child.
    let mut d = with_compat("<w:doNotBreakConstrainedForcedTable/><w:cachedColBalance/>");
    d.settings.do_not_vert_align_in_txbx = true;
    let xml = settings_xml(&d);
    let at = |e: &str| xml.find(e).unwrap_or_else(|| panic!("{e} missing in {xml}"));
    assert!(at("<w:doNotBreakConstrainedForcedTable") < at("<w:doNotVertAlignInTxbx"));
    assert!(at("<w:doNotVertAlignInTxbx") < at("<w:cachedColBalance"));
}
