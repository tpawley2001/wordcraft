//! `w:bordersDoNotSurroundHeader` / `w:bordersDoNotSurroundFooter` (ECMA-376 Part 1
//! §17.15.1.16-17) are read into the document settings and written back on save.

use std::io::Write;

fn docx(settings: &str) -> Vec<u8> {
    const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    const R: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
    let root = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="{R}"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#
    );
    let rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="{R}"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/></Relationships>"#
    );
    let doc = format!(r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="{W}"><w:body><w:p/></w:body></w:document>"#);
    let set = format!(r#"<?xml version="1.0" encoding="UTF-8"?><w:settings xmlns:w="{W}">{settings}</w:settings>"#);
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in [("_rels/.rels", &root), ("word/_rels/document.xml.rels", &rels), ("word/document.xml", &doc), ("word/settings.xml", &set)] {
        zw.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(bytes.as_bytes()).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

fn surround(d: &wordcraft_doc::Document) -> (bool, bool) {
    (d.settings.borders_do_not_surround_header, d.settings.borders_do_not_surround_footer)
}

#[test]
fn do_not_surround_settings_survive_open_save_open() {
    // With a setting the model doesn't own (the merged settings part) and without (generated).
    for kept in ["", r#"<w:proofState w:spelling="clean"/>"#] {
        for (header, footer) in [(true, true), (true, false), (false, true), (false, false)] {
            let mut xml = String::from(kept);
            if header {
                xml.push_str("<w:bordersDoNotSurroundHeader/>");
            }
            if footer {
                xml.push_str("<w:bordersDoNotSurroundFooter/>");
            }
            xml.push_str(r#"<w:defaultTabStop w:val="720"/>"#);
            let d = wordcraft_docx::read(&docx(&xml)).unwrap();
            assert_eq!(surround(&d), (header, footer), "read {xml}");
            let back = wordcraft_docx::read(&wordcraft_docx::write(&d).unwrap()).unwrap();
            assert_eq!(surround(&back), (header, footer), "round trip {xml}");
        }
    }
}
