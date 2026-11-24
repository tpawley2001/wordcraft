//! `Copts.fDontVertAlignInTxbx` in the DOP of a Word 97-2003 file ([MS-DOC] §2.7.13 Copts: bit 30 of the
//! 32-bit flags word at DOP offset 512, the word that also holds fGrowAutoFit (bit 17) and
//! fSplitPgBreakAndParaMark (bit 27)) is read into the document settings (serialized as
//! `doNotVertAlignInTxbx`), the .doc form of `w:doNotVertAlignInTxbx`.

use super::{FibSpec, Piece, cfb_file, fib_bytes, plcpcd, read};

/// FibRgFcLcb97 index of `fcDop`/`lcbDop` ([MS-DOC] §2.5.6).
const DOP_PAIR: usize = 31;
/// Where the test DOP starts in the Table stream (past the Clx).
const DOP_AT: u32 = 0x100;
/// Size of a Dop2000, a Dop2003 and a Dop2007 ([MS-DOC] §2.7).
const DOP2000: usize = 544;
const DOP2003: usize = 616;
const DOP2007: usize = 674;
/// Where the Copts flags word sits in a Dop2000 or later.
const COPTS_FLAGS: usize = 512;
/// `fDontVertAlignInTxbx`.
const DONT_VALIGN: u32 = 1 << 30;

/// Whether a one-paragraph document whose Table stream holds `dop` opens with
/// `doNotVertAlignInTxbx` set.
fn flag(dop: &[u8]) -> bool {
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
    serde_json::to_value(&doc.settings).expect("settings serialize")["doNotVertAlignInTxbx"]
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
fn the_flag_is_read_from_bit_30() {
    assert!(flag(&dop(DOP2000, DONT_VALIGN)));
    assert!(flag(&dop(DOP2003, DONT_VALIGN)));
    assert!(flag(&dop(DOP2007, DONT_VALIGN)));
}

#[test]
fn neighbouring_bits_are_not_the_flag() {
    // A Word 2007 DOP stores every bit, so only bit 30 sets the flag there.
    assert!(!flag(&dop(DOP2007, 0)));
    assert!(!flag(&dop(DOP2007, (1 << 28) | (1 << 29) | (1 << 31) | (1 << 27))));
    assert!(flag(&dop(DOP2007, DONT_VALIGN | (1 << 28) | (1 << 17))));
}

/// The option was added after Word 2003, so a file saved by Word 97 to 2003 lays out with it on
/// (the rule P1040 measured in Word: options newer than the saving version are on).
#[test]
fn files_from_word_97_to_2003_have_the_flag_on() {
    assert!(flag(&dop(500, 0)));
    assert!(flag(&dop(DOP2000, 0)));
    assert!(flag(&dop(DOP2003, 0)));
}
