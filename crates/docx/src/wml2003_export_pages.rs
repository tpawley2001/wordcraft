//! Word 2003 XML (`w:docPr`) export of the facing-pages and booklet print settings.
//!
//! Office 2003 XML Reference Schemas, `docPr` children: `mirrorMargins`, `gutterAtTop`,
//! `printTwoOnOne`, `evenAndOddHeaders`, `bookFoldRevPrinting`, `bookFoldPrinting` and
//! `bookFoldPrintingSheets`, in schema order. Each stated flag is written on its own, even where
//! Word ignores it for the page mode, so a save keeps what the document says. Prepared for the
//! integration task, which places these among the other `w:docPr` children.
use crate::xml::{El, Node};
use wordcraft_doc::Document;

fn flag(name: &str) -> Node {
    Node::El(El { name: name.into(), attrs: Vec::new(), kids: Vec::new() })
}

pub(crate) fn export(doc: &Document) -> Vec<Node> {
    let s = &doc.settings;
    let mut out = Vec::new();
    let flags = [
        (s.mirror_margins, "w:mirrorMargins"),
        (s.gutter_at_top, "w:gutterAtTop"),
        (s.two_per_sheet, "w:printTwoOnOne"),
        (s.even_odd_headers, "w:evenAndOddHeaders"),
        (s.book_fold_reverse, "w:bookFoldRevPrinting"),
        (s.book_fold, "w:bookFoldPrinting"),
    ];
    out.extend(flags.iter().filter(|(on, _)| *on).map(|(_, name)| flag(name)));
    // 0 means every page in one booklet, which is the default and is not written.
    if s.book_fold_sheets > 0 {
        let sheets = s.book_fold_sheets.min(wordcraft_doc::MAX_BOOKLET_SHEETS);
        out.push(Node::El(El { name: "w:bookFoldPrintingSheets".into(), attrs: vec![("w:val".into(), sheets.to_string())], kids: Vec::new() }));
    }
    out
}

#[cfg(test)]
#[path = "tests_wml2003_export_pages.rs"]
mod tests;
