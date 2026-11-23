//! A whole `.doc` whose list level starts at 0 ([MS-DOC] §2.9.151 LVLF `iStartAt`, §2.9.133
//! LFOLVL): the paragraphs on it number 0, 1, 2… as Word shows them, not from 1.

use crate::read;
use crate::tests::{StructSpec, grpprl, lvl, plf_lst, struct_doc};

const LSID: i32 = 0x4000;

/// A `PlfLfo` with one LFO bound to [`LSID`], optionally with an LFOLVL that overrides
/// level 0's start (fStartAt) with `start`.
fn plf_lfo(start_override: Option<u32>) -> Vec<u8> {
    let mut v = 1u32.to_le_bytes().to_vec(); // lfoMac
    v.extend_from_slice(&LSID.to_le_bytes());
    v.extend_from_slice(&[0u8; 8]); // unused1/2
    v.push(u8::from(start_override.is_some())); // clfolvl
    v.extend_from_slice(&[0u8; 3]); // ibstFltAutoNum, grfhic, unused3
    v.extend_from_slice(&0u32.to_le_bytes()); // LFOData.cp
    if let Some(start) = start_override {
        v.extend_from_slice(&start.to_le_bytes()); // LFOLVL.iStartAt
        v.push(0x10); // iLvl 0, fStartAt
        v.extend_from_slice(&[0u8; 3]); // grfhic, unused
    }
    v
}

/// Opens a document whose paragraphs sit on list 1 at the given levels, level 0 starting at
/// `start`, and returns the opened document with each paragraph's label in order.
fn labels(start: u32, start_override: Option<u32>, para_levels: &[u8]) -> (wordcraft_doc::Document, Vec<(u8, String)>) {
    // Level 0 "%1.", the other levels "%n." each starting at 1; all decimal.
    let levels: Vec<Vec<u8>> = (0..9u16).map(|i| lvl(if i == 0 { start } else { 1 }, 0x00, &[i, 0x002E], true)).collect();
    let text: &'static str = Box::leak("item\r".repeat(para_levels.len()).into_boxed_str());
    let papx_entries = para_levels
        .iter()
        .enumerate()
        .map(|(i, &l)| ((i * 5) as u32, 0, [grpprl(&[(0x260A, &[l])]), grpprl(&[(0x460B, &[0x01, 0x00])])].concat()))
        .collect();
    let spec = StructSpec {
        text,
        header_stories: vec![],
        sections: vec![(text.chars().count() as u32, Vec::new())],
        chpx_runs: vec![(0, Vec::new())],
        papx_entries,
        plf_lst: plf_lst(LSID, false, &levels),
        plf_lfo: plf_lfo(start_override),
        note_stories: vec![],
        endnote_stories: vec![],
        extra_pairs: Vec::new(),
        data_stream: Vec::new(),
    };
    let doc = read(&struct_doc(&spec)).expect("opens");
    let mut counters = wordcraft_doc::numbering::Counters::default();
    let shown = doc
        .body
        .iter()
        .filter_map(|b| b.as_para().and_then(|p| p.props.numbering))
        .filter_map(|n| counters.next_label(&doc.numbering, n.num, n.level).map(|(s, _)| (n.level, s)))
        .collect();
    (doc, shown)
}

fn level0(shown: &[(u8, String)]) -> Vec<&str> {
    shown.iter().filter(|(l, _)| *l == 0).map(|(_, s)| s.as_str()).collect()
}

#[test]
fn a_level_starting_at_zero_numbers_from_zero() {
    let (doc, shown) = labels(0, None, &[0, 0, 0]);
    assert_eq!(doc.numbering.level(1, 0).map(|l| l.start), Some(0));
    assert_eq!(level0(&shown), ["0.", "1.", "2."]);
}

#[test]
fn other_starts_number_from_their_start() {
    assert_eq!(level0(&labels(1, None, &[0, 0, 0]).1), ["1.", "2.", "3."]);
    assert_eq!(level0(&labels(5, None, &[0, 0]).1), ["5.", "6."]);
}

#[test]
fn an_lfo_start_override_of_zero_numbers_from_zero() {
    assert_eq!(level0(&labels(1, Some(0), &[0, 0]).1), ["0.", "1."]);
}

#[test]
fn a_sub_level_item_between_keeps_the_zero_based_count() {
    let (_, shown) = labels(0, None, &[0, 1, 0]);
    assert_eq!(shown.len(), 3);
    assert_eq!(level0(&shown), ["0.", "1."]);
}
