//! `Copts.fDontAdjustLineHeightInTable` in the DOP of a Word 97-2003 file ([MS-DOC] §2.7.13 Copts: bit 3 of the
//! 32-bit flags word at DOP offset 512, the word that also holds fFtnLayoutLikeWW8 (bit 1) and
//! fDontUseHTMLParagraphAutoSpacing (bit 2)) is the negative of `w:adjustLineHeightInTable`: a .doc
//! snaps lines in table cells to the document grid unless the bit is set. The setting serializes as
//! `adjustLineHeightInTable`.

use super::{FibSpec, Piece, cfb_file, fib_bytes, plcpcd, read};

/// FibRgFcLcb97 index of `fcDop`/`lcbDop` ([MS-DOC] §2.5.6).
const DOP_PAIR: usize = 31;
/// Where the test DOP starts in the Table stream (past the Clx).
const DOP_AT: u32 = 0x100;
/// Size of a Dop2000 and of a Dop2003 ([MS-DOC] §2.7).
const DOP2000: usize = 544;
const DOP2003: usize = 616;
/// Where the Copts flags word sits in a Dop2000 or later.
const COPTS_FLAGS: usize = 512;
/// `fDontAdjustLineHeightInTable`.
const DONT_ADJUST: u32 = 1 << 3;

/// Whether a one-paragraph document whose Table stream holds `dop` opens with
/// `adjustLineHeightInTable` set.
fn adjusts(dop: &[u8]) -> bool {
    let text = "Hello\r";
    let mut word = vec![0u8; super::TEXT_FC as usize];
    word.extend(text.bytes());
    let plc = plcpcd(&[Piece { compressed: true, text: text.into() }], super::TEXT_FC);
    let mut clx = vec![0x02u8];
    clx.extend_from_slice(&(plc.len() as u32).to_le_bytes());
    clx.extend_from_slice(&plc);
    let mut table = vec![0u8; super::CLX_AT as usize];
    table.extend_from_slice(&clx);
    table.resize(DOP_AT as usize, 0);
    table.extend_from_slice(dop);
    let pairs = vec![(33, super::CLX_AT, clx.len() as u32), (DOP_PAIR, DOP_AT, dop.len() as u32)];
    let fib = fib_bytes(&FibSpec { ccp_text: text.chars().count() as u32, pairs, ..Default::default() });
    word[..fib.len()].copy_from_slice(&fib);
    let doc = read(&cfb_file(&[("WordDocument", &word), ("0Table", &table)])).expect("opens");
    serde_json::to_value(&doc.settings).expect("settings serialize")["adjustLineHeightInTable"]
        .as_bool()
        .unwrap_or(false)
}

/// A DOP of `len` bytes whose Copts flags word is `flags`.
fn dop(len: usize, flags: u32) -> Vec<u8> {
    let mut d = vec![0u8; len];
    if len >= COPTS_FLAGS + 4 {
        d[COPTS_FLAGS..COPTS_FLAGS + 4].copy_from_slice(&flags.to_le_bytes());
    }
    d
}

#[test]
fn a_doc_adjusts_cell_lines_unless_bit_3_is_set() {
    assert!(adjusts(&dop(DOP2000, 0)));
    assert!(adjusts(&dop(DOP2003, 0)));
    assert!(!adjusts(&dop(DOP2000, DONT_ADJUST)));
    assert!(!adjusts(&dop(DOP2003, DONT_ADJUST)));
}

#[test]
fn neighbouring_bits_leave_it_on() {
    assert!(adjusts(&dop(DOP2003, (1 << 1) | (1 << 2) | (1 << 4) | (1 << 17) | (1 << 21))));
    assert!(!adjusts(&dop(DOP2003, (1 << 1) | (1 << 2) | DONT_ADJUST)));
}

#[test]
fn a_word97_dop_does_not_adjust() {
    // A Dop97 has no Copts flags word: Word treats every option newer than Word 97 as on, this one
    // included (measured: Word's .docx save of a Word 97 file has no adjustLineHeightInTable).
    assert!(!adjusts(&dop(500, 0)));
}
