//! Links in turned table cells whose row is tall enough to hold the text on one line (#7816):
//! each is one tall, narrow link area over its own cell, the text's box turned onto the page.

use crate::{PdfOptions, export};
use std::sync::Arc;
use wordcraft_doc::props::{HeightRule, TextDirection};
use wordcraft_doc::{Block, CharProps, Document, Paragraph, Table, para_block};

fn linked(text: &str, target: &str) -> Paragraph {
    Paragraph::with_text(text, CharProps { link: Some(target.into()), ..Default::default() })
}

/// The `/Rect`s of the Link annotations whose URI is `url`.
fn rects_for(raw: &str, url: &str) -> Vec<[f32; 4]> {
    let needle = format!("/URI({url})");
    let mut out = Vec::new();
    for (at, _) in raw.match_indices(&needle) {
        let head = &raw[..at];
        let Some(r) = head.rfind("/Rect[") else { continue };
        let nums: Vec<f32> = head[r + 6..].split(']').next().unwrap_or("").split_whitespace().filter_map(|n| n.parse().ok()).collect();
        if let [a, b, c, d] = nums[..] {
            out.push([a, b, c, d]);
        }
    }
    out
}

#[test]
fn turned_link_in_a_tall_row_is_one_tall_area_in_its_cell() {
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
    d.body = vec![Arc::new(Block::Table(t)), para_block(Paragraph::with_text("Below", CharProps::default()))];
    let bytes = export(&d, &PdfOptions { compress: false, ..Default::default() }).unwrap();
    let raw = String::from_utf8_lossy(&bytes).replace("/Rect [", "/Rect[").replace("/URI (", "/URI(");
    let horiz = rects_for(&raw, "https://example.com/horiz");
    assert_eq!(horiz.len(), 1, "horizontal cell link");
    let [ha, hb, hc, hd] = horiz[0];
    assert!((hc - ha).abs() > (hd - hb).abs(), "a horizontal link's area stays wide");
    let x0 = ha.min(hc);
    for (url, cell) in [("https://example.com/btlr", 1.0f32), ("https://example.com/tbrl", 2.0f32)] {
        let r = rects_for(&raw, url);
        assert_eq!(r.len(), 1, "{url}: one line, one link area");
        let [a, b, c, d] = r[0];
        let (w, h) = ((c - a).abs(), (d - b).abs());
        assert!(h > 2.0 * w, "{url}: tall and narrow, got {w} x {h}");
        let (lo, hi) = (x0 - 6.0 + 100.0 * cell, x0 + 100.0 * (cell + 1.0));
        assert!(a.min(c) >= lo && a.max(c) <= hi, "{url}: x {}..{} outside its cell {lo}..{hi}", a.min(c), a.max(c));
    }
}
