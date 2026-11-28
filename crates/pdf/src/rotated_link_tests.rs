//! Hyperlinks in table cells with turned text (`w:textDirection` btLr / tbRl) export as PDF Link
//! annotations, as Word's do (#7816). Before, only links in the body and in horizontal cells did.

use crate::{PdfOptions, export};
use std::sync::Arc;
use wordcraft_doc::para::InlineObject;
use wordcraft_doc::props::{HeightRule, TextDirection};
use wordcraft_doc::{Block, CharProps, Document, Paragraph, Table, para_block};

fn linked(text: &str, target: &str) -> Paragraph {
    Paragraph::with_text(text, CharProps { link: Some(target.into()), ..Default::default() })
}

/// A body link, then a 1x3 table (100 pt cells, a row at least 150 pt tall so each turned link
/// is one line): horizontal, Up (btLr) and Down (tbRl), each holding one link.
fn sample() -> Document {
    let mut t = Table::new(1, 3, 300.0);
    t.rows[0].props.height = Some(150.0);
    t.rows[0].props.height_rule = HeightRule::AtLeast;
    let cells = [
        (TextDirection::Horizontal, "Across", "https://example.com/horiz"),
        (TextDirection::Up, "Bottom to top", "https://example.com/btlr"),
        (TextDirection::Down, "Top to bottom", "https://example.com/tbrl"),
    ];
    for (i, (dir, text, url)) in cells.into_iter().enumerate() {
        t.rows[0].cells[i].blocks = vec![para_block(linked(text, url))];
        t.rows[0].cells[i].props.text_direction = dir;
    }
    let mut d = Document::new();
    d.body = vec![
        para_block(linked("Body link", "https://example.com/body")),
        Arc::new(Block::Table(t)),
        para_block(Paragraph::with_text("Below", CharProps::default())),
    ];
    d
}

fn raw_pdf(d: &Document) -> String {
    let bytes = export(d, &PdfOptions { compress: false, ..Default::default() }).unwrap();
    String::from_utf8_lossy(&bytes).replace("/Rect [", "/Rect[").replace("/URI (", "/URI(")
}

/// The `/Rect` of every Link annotation whose URI is `url` (the nearest `/Rect[` before the URI).
fn rects_for(raw: &str, url: &str) -> Vec<[f32; 4]> {
    let needle = format!("/URI({url})");
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = raw[from..].find(&needle) {
        let at = from + i;
        let head = &raw[..at];
        if let Some(r) = head.rfind("/Rect[") {
            let nums: Vec<f32> = head[r + 6..].split(']').next().unwrap_or("").split_whitespace().filter_map(|n| n.parse().ok()).collect();
            if nums.len() == 4 {
                out.push([nums[0], nums[1], nums[2], nums[3]]);
            }
        }
        from = at + needle.len();
    }
    out
}

#[test]
fn turned_cell_links_are_clickable() {
    let raw = raw_pdf(&sample());
    for url in ["https://example.com/body", "https://example.com/horiz", "https://example.com/btlr", "https://example.com/tbrl"] {
        assert_eq!(rects_for(&raw, url).len(), 1, "one Link annotation for {url}");
    }
}

#[test]
fn turned_cell_link_rect_is_tall_and_in_its_cell() {
    let raw = raw_pdf(&sample());
    let horiz = rects_for(&raw, "https://example.com/horiz");
    assert_eq!(horiz.len(), 1, "horizontal cell link");
    // The horizontal link starts at cell 0's text start: cell 0's left edge plus its cell margin.
    let x0 = horiz[0][0].min(horiz[0][2]);
    for (url, cell) in [("https://example.com/btlr", 1.0f32), ("https://example.com/tbrl", 2.0f32)] {
        let r = rects_for(&raw, url);
        assert_eq!(r.len(), 1, "{url}");
        let [a, b, c, d] = r[0];
        let (w, h) = ((c - a).abs(), (d - b).abs());
        assert!(h > 2.0 * w, "{url}: a turned link's area is tall and narrow, got {w} x {h}");
        assert!(w <= 24.0, "{url}: about one line wide, got {w}");
        // Cell `cell` spans [x0 - margin + 100*cell, x0 - margin + 100*(cell+1)]; allow the 5.4 pt margin.
        let (lo, hi) = (x0 - 6.0 + 100.0 * cell, x0 + 100.0 * (cell + 1.0));
        assert!(a.min(c) >= lo && a.max(c) <= hi, "{url}: x {}..{} outside its cell {lo}..{hi}", a.min(c), a.max(c));
    }
}

#[test]
fn internal_link_in_turned_cell_is_clickable() {
    let mut target = Paragraph::with_text("Top of the document", CharProps::default());
    target.insert_object(0, InlineObject::BookmarkStart { name: "top".into() }, &CharProps::default()).unwrap();
    let n = target.len();
    target.insert_object(n, InlineObject::BookmarkEnd { name: "top".into() }, &CharProps::default()).unwrap();
    let mut t = Table::new(1, 2, 300.0);
    t.rows[0].cells[0].blocks = vec![para_block(linked("Back to top", "#top"))];
    t.rows[0].props.height = Some(150.0);
    t.rows[0].props.height_rule = HeightRule::AtLeast;
    t.rows[0].cells[0].props.text_direction = TextDirection::Up;
    let mut d = Document::new();
    d.body = vec![para_block(target), Arc::new(Block::Table(t)), para_block(Paragraph::with_text("Below", CharProps::default()))];
    let bytes = export(&d, &PdfOptions { compress: false, ..Default::default() }).unwrap();
    let raw = String::from_utf8_lossy(&bytes);
    assert_eq!(raw.matches("/Contents(#top)").count(), 1, "the turned cell's internal link is an annotation");
}
