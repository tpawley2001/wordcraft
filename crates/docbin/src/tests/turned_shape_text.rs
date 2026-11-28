//! Word 97-2003 autoshapes holding text: Wrap text in shape off (Text property `wrapText`
//! 0x0085, value 2 = none) and text that stays upright when the shape is turned (`rotation`
//! 0x0004, 16.16 fixed degrees). Word draws the text of a turned .doc shape horizontally, across
//! the shape's turned bounds, and keeps each line of a no-wrap shape whole. OfficeArt records are
//! hand-built; no file produced by Word is used.

use wordcraft_doc::{PartKind, TextBody};

use super::drawing::{art_content, fopt, fsp, rec, sp, spa, spa_flags};
use super::{StructSpec, plc, read, struct_doc, structured_spec};

/// Overwrite little-endian u32s in the WordDocument stream of a compound file.
fn patch_word(file: &[u8], at: &[(usize, u32)]) -> Vec<u8> {
    use std::io::Read;
    let mut comp = cfb::CompoundFile::open(std::io::Cursor::new(file.to_vec())).unwrap();
    let mut streams = Vec::new();
    for name in ["WordDocument", "0Table", "Data"] {
        if let Ok(mut s) = comp.open_stream(format!("/{name}")) {
            let mut v = Vec::new();
            s.read_to_end(&mut v).unwrap();
            if name == "WordDocument" {
                for (o, x) in at {
                    v[*o..*o + 4].copy_from_slice(&x.to_le_bytes());
                }
            }
            streams.push((name, v));
        }
    }
    let refs: Vec<(&str, &[u8])> = streams.iter().map(|(n, v)| (*n, v.as_slice())).collect();
    super::cfb_file(&refs)
}

/// A document with one autoshape of type `spt` (spid 1027, story "Inside") whose property table
/// holds `props` (ids ascending, all below 0x01BF) before its fill flags. Returns the story's
/// `TextBody`.
fn shape_text_body(spt: u16, props: &[(u16, u32)]) -> TextBody {
    let mut props = props.to_vec();
    props.push((0x01BF, 1 << 20));
    let shape = sp(&[fsp(spt, 1027, 0xA00), fopt(&props, &[]), rec(0, 0, 0xF00D, &0x0001_0000u32.to_le_bytes())]);
    let art = art_content(&[], &[shape]);
    let spas = plc(&[1, 3], &spa(1027, [0, 0, 2880, 720], spa_flags(0, 0, 3, false)));
    // FTXBXS: cTxbx, cReusable, fReusable, reserved, lid (the shape's spid), txidUndo.
    let ftxbxs =
        [1i32.to_le_bytes().as_slice(), &0i32.to_le_bytes(), &0i16.to_le_bytes(), &0i32.to_le_bytes(), &1027u32.to_le_bytes(), &0i32.to_le_bytes()]
            .concat();
    let txbx = plc(&[0, 7], &ftxbxs);
    let text = "A\u{8}B\r";
    let ccp = text.chars().count() as u32;
    // The text box story is written in the endnote slot and the FIB patched to call it the text
    // box subdocument (ccpEdn = 0, ccpTxbx = 7).
    let spec =
        StructSpec { text, endnote_stories: vec!["Inside\r"], extra_pairs: vec![(40, spas), (50, art), (56, txbx)], ..structured_spec(text, ccp) };
    let file = patch_word(&struct_doc(&spec), &[(0x60, 0), (0x64, 7)]);
    let doc = read(&file).expect("opens");
    let p0 = doc.body.first().and_then(|b| b.as_para()).expect("para");
    let story = p0
        .objects
        .iter()
        .find_map(|o| match o {
            wordcraft_doc::para::InlineObject::Shape { story: Some(id), .. } => Some(*id),
            _ => None,
        })
        .expect("a shape with a story");
    let part = doc.parts.get(&story).expect("story part");
    assert_eq!(part.kind, PartKind::TextBox);
    part.body
}

/// msosptFlowChartOffpageConnector, the shape type of the corpus flowchart.
const OFFPAGE: u16 = 78;
/// msosptTextBox.
const TEXT_BOX: u16 = 202;

fn deg(d: i32) -> u32 {
    (d << 16) as u32
}

#[test]
fn wrap_text_none_turns_wrapping_in_the_shape_off() {
    // (wrapText value or none, no_wrap)
    let rows: [(Option<u32>, bool); 6] = [(None, false), (Some(0), false), (Some(1), false), (Some(2), true), (Some(3), false), (Some(4), false)];
    for spt in [OFFPAGE, TEXT_BOX] {
        for (wrap, want) in rows {
            let props: Vec<(u16, u32)> = wrap.map(|w| (0x0085, w)).into_iter().collect();
            assert_eq!(shape_text_body(spt, &props).no_wrap, want, "spt {spt} wrapText {wrap:?}");
        }
    }
}

#[test]
fn text_in_a_turned_shape_stays_upright() {
    // (rotation property or none, upright)
    let rows: [(Option<u32>, bool); 6] =
        [(None, false), (Some(0), false), (Some(deg(90)), true), (Some(deg(-90)), true), (Some(deg(180)), true), (Some(deg(30)), true)];
    for spt in [OFFPAGE, TEXT_BOX] {
        for (rot, want) in rows {
            let props: Vec<(u16, u32)> = rot.map(|r| (0x0004, r)).into_iter().collect();
            assert_eq!(shape_text_body(spt, &props).upright, want, "spt {spt} rotation {rot:?}");
        }
    }
}

#[test]
fn the_corpus_flowchart_label_keeps_both() {
    // The shapes of the flowchart that showed the fault: turned 90 degrees, no wrapping,
    // text centred between top and bottom (anchorText 1).
    let body = shape_text_body(OFFPAGE, &[(0x0004, deg(90)), (0x0085, 2), (0x0087, 1)]);
    assert!(body.upright && body.no_wrap, "{body:?}");
    assert_eq!(body.anchor, wordcraft_doc::props::VAlign::Center);
}
