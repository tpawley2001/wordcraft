//! Word 2003 XML saved view and zoom export; activated by the integration task.
use crate::xml::{El, Node};
use wordcraft_doc::{Document, SavedView, ZoomFit};

pub(crate) fn export(doc: &Document) -> Vec<Node> {
    let view = match doc.settings.view {
        None => "print",
        Some(SavedView::Web) => "web",
        Some(SavedView::Outline) => "outline",
        Some(SavedView::Draft) => "normal",
    };
    let percent = doc.settings.zoom.map_or(100, |zoom| zoom.percent.clamp(10, 500));
    let mut zoom_attrs = vec![("w:percent".into(), percent.to_string())];
    if let Some(fit) = doc.settings.zoom.and_then(|zoom| zoom.fit) {
        // Office 2003 XML uses hyphenated fit names, unlike OOXML.
        let value = match fit {
            ZoomFit::OnePage => "full-page",
            ZoomFit::PageWidth => "best-fit",
            ZoomFit::TextWidth => "text-fit",
        };
        zoom_attrs.push(("w:val".into(), value.into()));
    }
    vec![
        Node::El(El { name: "w:view".into(), attrs: vec![("w:val".into(), view.into())], kids: Vec::new() }),
        Node::El(El { name: "w:zoom".into(), attrs: zoom_attrs, kids: Vec::new() }),
    ]
}

#[cfg(test)]
#[path = "tests_wml2003_export_view.rs"]
mod tests;
