//! `w:adjustLineHeightInTable` (ECMA-376 Part 1 §17.15.3.1) is written in CT_Compat's order: after
//! `w:footnoteLayoutLikeWW8` and before `w:useWord97LineBreakRules`, `w:growAutofit` and
//! `w:allowSpaceOfSameStyleInTable`, both in a new `w:compat` and in a kept original one.

use wordcraft_doc::Document;

fn settings_xml(d: &Document) -> String {
    let bytes = wordcraft_docx::write(d).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("word/settings.xml").unwrap(), &mut xml).unwrap();
    xml
}

/// A saved document whose `w:compat` holds `compat` (inserted as its first children).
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

/// Where each of `names` first appears in `xml`; all must be present.
fn positions(xml: &str, names: &[&str]) -> Vec<usize> {
    names.iter().map(|n| xml.find(&format!("<w:{n}")).unwrap_or_else(|| panic!("{n} missing: {xml}"))).collect()
}

const ORDER: [&str; 5] =
    ["footnoteLayoutLikeWW8", "adjustLineHeightInTable", "useWord97LineBreakRules", "growAutofit", "allowSpaceOfSameStyleInTable"];

fn in_order(xml: &str) -> bool {
    positions(xml, &ORDER).windows(2).all(|w| w[0] < w[1])
}

#[test]
fn a_new_compat_block_puts_it_in_schema_order() {
    let mut d = Document::new();
    let s = &mut d.settings;
    (s.footnote_layout_like_ww8, s.adjust_line_height_in_table, s.use_word97_line_break_rules) = (true, true, true);
    (s.grow_autofit, s.allow_space_of_same_style_in_table) = (true, true);
    let xml = settings_xml(&d);
    assert!(in_order(&xml), "{xml}");
}

#[test]
fn a_kept_compat_block_survives_open_and_save_in_schema_order() {
    let all = "<w:footnoteLayoutLikeWW8/><w:adjustLineHeightInTable/><w:useWord97LineBreakRules/><w:growAutofit/><w:allowSpaceOfSameStyleInTable/>";
    let d = with_compat(all);
    assert!(d.settings.adjust_line_height_in_table);
    let xml = settings_xml(&d);
    assert!(in_order(&xml), "{xml}");
    assert_eq!(xml.matches("<w:adjustLineHeightInTable").count(), 1, "{xml}");
    // Turned on after opening a file without it: inserted between its neighbours.
    let mut d = with_compat("<w:footnoteLayoutLikeWW8/><w:useWord97LineBreakRules/><w:growAutofit/><w:allowSpaceOfSameStyleInTable/>");
    assert!(!d.settings.adjust_line_height_in_table);
    d.settings.adjust_line_height_in_table = true;
    let xml = settings_xml(&d);
    assert!(in_order(&xml), "{xml}");
    assert!(wordcraft_docx::read(&wordcraft_docx::write(&d).unwrap()).unwrap().settings.adjust_line_height_in_table);
}
