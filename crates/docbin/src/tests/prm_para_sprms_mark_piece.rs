//! The real-file shape of [`super::prm_para_sprms`]: the paragraph's text sits in a piece with
//! no Prm and its mark alone in a second piece whose Prm1 restyles it ([MS-DOC] §2.4.6.1 step 5).
//! Only the Prm of the mark's piece counts for the paragraph.

use super::{RichExtra, RichSpec, grpprl, read, rich_doc_with};

const PISTD: u16 = 0x4600;
const CFBOLD: u16 = 0x0835;
const CHPS: u16 = 0x4A43;

fn open(prm: u16, mark_prm: u16, prc: Vec<u8>) -> (wordcraft_doc::Document, wordcraft_doc::Paragraph) {
    let spec = RichSpec {
        text: "Title\r",
        styles: vec![
            (1, 0x0FFF, "Normal", Vec::new(), Vec::new()),
            (1, 0, "heading 1", Vec::new(), grpprl(&[(CFBOLD, &[1]), (CHPS, &28u16.to_le_bytes())])),
        ],
        fonts: vec!["Times New Roman"],
        chpx_runs: vec![(0, Vec::new())],
        papx_entries: vec![(0, 0, Vec::new())],
    };
    let extra = RichExtra { prcs: vec![prc], prm, mark_piece_prm: Some(mark_prm), style_sti: vec![0, 1], ..Default::default() };
    let doc = read(&rich_doc_with(&spec, &extra)).expect("opens");
    let p = doc.body.first().and_then(|b| b.as_para().cloned()).expect("a paragraph");
    (doc, p)
}

#[test]
fn the_mark_pieces_style_reaches_the_text_before_it() {
    let (doc, p) = open(0, 1, grpprl(&[(PISTD, &1u16.to_le_bytes())]));
    assert_eq!(p.text, "Title");
    assert_eq!(p.props.style.as_deref(), Some("Heading1"));
    let run = p.runs.first().expect("a run");
    let resolved = doc.styles.resolve_char(p.props.style.as_deref(), &run.props);
    assert_eq!((resolved.bold, resolved.size), (true, 14.0));
}

#[test]
fn the_mark_pieces_character_sprms_stay_on_the_mark() {
    let prc = grpprl(&[(PISTD, &1u16.to_le_bytes()), (CFBOLD, &[0x81]), (CHPS, &28u16.to_le_bytes())]);
    let (_, p) = open(0, 1, prc);
    assert_eq!(p.props.style.as_deref(), Some("Heading1"));
    assert_eq!(p.text, "Title");
    assert_eq!(p.mark.size, Some(14.0));
    assert_eq!(p.runs.first().map(|r| r.props.size), Some(None));
}

#[test]
fn a_style_in_the_text_pieces_prm_does_not_restyle() {
    let (_, p) = open(1, 0, grpprl(&[(PISTD, &1u16.to_le_bytes())]));
    assert_eq!(p.props.style.as_deref(), Some("Normal"));
}
