//! A floating table aligned to the bottom and measured from the margin (what the DOCX reader gives
//! a `w:tblpYSpec="bottom"` table with no `w:vertAnchor`, [MS-OI29500] 2.1.162 c) ends on the bottom
//! margin, in a footer as in the body (storytold/wordcraft#5669, #8275). Measured in Word (A4,
//! 841.9 pt tall): a footer table of five exact rows, 85.15 pt in all, runs from 735.5 to 820.65 pt
//! with a 21.25 pt bottom margin whatever the footer distance, and from 684.75 to 769.9 pt with a
//! 72 pt bottom margin.
use super::*;
use wordcraft_doc::para::{Anchor, FloatAlign};
use wordcraft_doc::props::{HeightRule, TableFloat};
use wordcraft_doc::{PartKind, Rgb};

/// The measured table: 5 shaded rows of 284, 397, 454, 284 and 284 twips, 55.35 pt from the page's
/// left edge, aligned to the bottom of the margin.
fn table() -> Table {
    let mut t = Table::new(5, 1, 200.0);
    t.props.float = Some(TableFloat {
        h_rel: Anchor::Page,
        v_rel: Anchor::Margin,
        x: 55.35,
        v_align: Some(FloatAlign::End),
        dist: [0.0, 14.2, 0.0, 0.0],
        overlap: true,
        ..Default::default()
    });
    for (row, tw) in t.rows.iter_mut().zip([284.0_f32, 397.0, 454.0, 284.0, 284.0]) {
        row.props.height = Some(tw / 20.0);
        row.props.height_rule = HeightRule::Exact;
        for cell in &mut row.cells {
            cell.props.shading = Some(Rgb(0xD9, 0xD9, 0xD9));
        }
    }
    t
}

fn a4(bottom_tw: f32, footer_tw: f32) -> Document {
    let mut d = Document::from_text("Body");
    d.last_section.page_w = 595.3;
    d.last_section.page_h = 841.9;
    d.last_section.margin_bottom = bottom_tw / 20.0;
    d.last_section.footer = footer_tw / 20.0;
    d
}

/// The top and bottom of the shaded cells on page 1, in the footer or the body.
fn extent(d: &Document, footer: bool) -> (f32, f32) {
    let l = lay(d);
    let page = &l.pages[0];
    let items = if footer { &page.footer } else { &page.items };
    let fills: Vec<_> = items.iter().filter_map(|i| if let Placed::Fill { rect, .. } = i { Some(*rect) } else { None }).collect();
    assert!(!fills.is_empty(), "the table's shaded cells are placed");
    (fills.iter().map(|r| r.y).fold(f32::MAX, f32::min), fills.iter().map(|r| r.y + r.h).fold(f32::MIN, f32::max))
}

fn footer_table(bottom_tw: f32, footer_tw: f32) -> (f32, f32) {
    let mut d = a4(bottom_tw, footer_tw);
    let id = d.add_part(PartKind::Footer, vec![wordcraft_doc::Block::Table(table()).into(), wordcraft_doc::para_block(Default::default())]);
    d.last_section.footers.default = Some(id);
    extent(&d, true)
}

#[test]
fn a_bottom_aligned_footer_table_ends_on_the_bottom_margin() {
    for (bottom, footer, top, end) in [(425.0, 147.0, 735.5, 820.65), (425.0, 720.0, 735.5, 820.65), (1440.0, 147.0, 684.75, 769.9)] {
        let (t, b) = footer_table(bottom, footer);
        assert!((t - top).abs() < 0.5 && (b - end).abs() < 0.5, "bottom {bottom} tw, footer {footer} tw: {t}..{b}, Word {top}..{end}");
    }
}

/// #5669: the same table in the body ends on the bottom margin too.
#[test]
fn a_bottom_aligned_body_table_ends_on_the_bottom_margin() {
    let mut d = a4(425.0, 147.0);
    d.insert_block(StoryRef::Body, &Path::top(0), wordcraft_doc::Block::Table(table())).unwrap();
    let (t, b) = extent(&d, false);
    assert!((b - 820.65).abs() < 0.5, "the table ends on the bottom margin (820.65): {t}..{b}");
}
