//! Page-border settings survive document snapshots and repeated DOCX saves.

use wordcraft_doc::props::{Border, Borders};
use wordcraft_doc::{Document, SectionProps};

#[test]
fn page_border_settings_survive_snapshots_and_repeated_saves() {
    for display in [None, Some("allPages"), Some("firstPage"), Some("notFirstPage")] {
        for z_order in [None, Some("front"), Some("back")] {
            for from_text in [false, true] {
                let mut border = Border::single(1.0);
                border.space = 24.0;
                let expected = SectionProps {
                    page_borders: Some(Borders::box_(border)),
                    page_borders_from_text: from_text,
                    page_borders_display: display.map(str::to_owned),
                    page_borders_z_order: z_order.map(str::to_owned),
                    ..Default::default()
                };
                let snapshot = serde_json::to_string(&expected).unwrap();
                let mut doc = Document::new();
                doc.last_section = serde_json::from_str(&snapshot).unwrap();
                for _ in 0..2 {
                    doc = wordcraft_docx::read(&wordcraft_docx::write(&doc).unwrap()).unwrap();
                    let actual = &doc.last_section;
                    assert_eq!(actual.page_borders_from_text, from_text);
                    assert_eq!(actual.page_borders_display, expected.page_borders_display);
                    assert_eq!(actual.page_borders_z_order, expected.page_borders_z_order);
                    assert_eq!(actual.page_borders, expected.page_borders);
                }
            }
        }
    }
}
