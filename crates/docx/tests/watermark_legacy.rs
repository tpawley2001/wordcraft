//! The full text shape type must not change how older watermark files are read.

use std::io::{Cursor, Read, Write};

use wordcraft_doc::{Document, Watermark};

#[test]
fn bare_subpaths_and_full_text_shape_read_as_the_same_watermark() {
    for diagonal in [false, true] {
        for semitransparent in [false, true] {
            let mut doc = Document::new();
            doc.settings.watermark = Some(Watermark {
                text: "Review & revise".into(),
                font: "A;Named:Font".into(),
                diagonal,
                semitransparent,
                size: Some([320.0, 90.0]),
                ..Watermark::default()
            });
            let bytes = wordcraft_docx::write(&doc).unwrap();
            let current = wordcraft_docx::read(&bytes).unwrap();
            assert_eq!(current.settings.watermark, doc.settings.watermark);

            let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
            let mut legacy = zip::ZipWriter::new(Cursor::new(Vec::new()));
            let mut replaced = false;
            for i in 0..archive.len() {
                let mut entry = archive.by_index(i).unwrap();
                let name = entry.name().to_owned();
                let mut contents = Vec::new();
                entry.read_to_end(&mut contents).unwrap();
                if name == "word/header1.xml" {
                    let xml = String::from_utf8(contents).unwrap();
                    let start = xml.find("<v:shapetype ").unwrap();
                    let end = xml.find("</v:shapetype>").unwrap() + "</v:shapetype>".len();
                    let old = concat!(
                        r#"<v:shapetype id="_x0000_t136" coordsize="21600,21600" o:spt="136" path="m0,0l21600,0m0,21600l21600,21600e">"#,
                        r#"<v:path textpathok="t"/><v:textpath on="t" fitshape="t"/></v:shapetype>"#,
                    );
                    contents = format!("{}{old}{}", &xml[..start], &xml[end..]).into_bytes();
                    replaced = true;
                }
                legacy.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
                legacy.write_all(&contents).unwrap();
            }
            assert!(replaced);
            let legacy = legacy.finish().unwrap().into_inner();
            let reopened = wordcraft_docx::read(&legacy).unwrap();
            assert_eq!(reopened.settings.watermark, current.settings.watermark);
        }
    }
}
