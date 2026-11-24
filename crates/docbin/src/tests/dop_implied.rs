//! A Word 97-2003 file gets every compatibility option newer than the Word version that saved it
//! (told by the DOP size, [MS-DOC] §2.7) turned on, whatever its `Copts` flags word says; the
//! options that version already had are read from their bits. Measured in Microsoft 365 Word by
//! saving Word 97, 2000, 2002, 2003 and 2007 files as .docx and reading `w:compat`.

use super::{FibSpec, Piece, cfb_file, fib_bytes, plcpcd, read};
use serde_json::Value;

const DOP_PAIR: usize = 31;
const DOP_AT: u32 = 0x100;
const COPTS_FLAGS: usize = 512;
const DOP97: usize = 500;
const DOP2000: usize = 544;
const DOP2002: usize = 594;
const DOP2003: usize = 616;
const DOP2007: usize = 674;

/// The serialized settings of a one-paragraph document whose Table stream holds `dop`.
fn settings(dop: &[u8]) -> Value {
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
    serde_json::to_value(&doc.settings).expect("settings serialize")
}

fn dop(len: usize, flags: u32) -> Vec<u8> {
    let mut d = vec![0u8; len];
    if len >= COPTS_FLAGS + 4 {
        d[COPTS_FLAGS..COPTS_FLAGS + 4].copy_from_slice(&flags.to_le_bytes());
    }
    d
}

fn on(s: &Value, key: &str) -> bool {
    s[key].as_bool().unwrap_or(false)
}

const KEYS: [&str; 5] =
    ["footnoteLayoutLikeWW8", "growAutofit", "allowSpaceOfSameStyleInTable", "doNotSuppressIndentation", "splitPgBreakAndParaMark"];

/// (DOP size, stored flags word, expected value of each of `KEYS`).
const CASES: &[(usize, u32, [bool; 5])] = &[
    // Word 97: no flags word, every option on.
    (DOP97, 0, [true, true, true, true, true]),
    // Word 2000: bits 10-31 implied; bit 1 (footnotes like Word 97) read from the file.
    (DOP2000, 0, [false, true, true, true, true]),
    (DOP2000, 1 << 1, [true, true, true, true, true]),
    // Word 2002: bits 16-31 (minus 25) implied.
    (DOP2002, 0, [false, true, true, true, true]),
    // Word 2003: bits 18-31 (minus 25) implied; growAutofit (17) is read from its bit.
    (DOP2003, 0, [false, false, true, true, true]),
    (DOP2003, 1 << 17, [false, true, true, true, true]),
    // Word 2007: stored bits only.
    (DOP2007, 0, [false, false, false, false, false]),
    (DOP2007, (1 << 21) | (1 << 22) | (1 << 27), [false, false, true, true, true]),
    (DOP2007, 1 << 17, [false, true, false, false, false]),
];

#[test]
fn newer_options_are_on_and_older_ones_follow_their_bits() {
    for &(len, flags, want) in CASES {
        let s = settings(&dop(len, flags));
        for (key, want) in KEYS.iter().zip(want) {
            assert_eq!(on(&s, key), want, "DOP {len} bytes, flags {flags:#x}: {key}");
        }
    }
}

#[test]
fn a_word2003_file_reads_the_indent_rule_bit_only_through_the_implied_set() {
    // fWW11IndentRules (bit 22) is a Word 2007 option: on for a Dop2003 even with the bit clear,
    // off for a Dop2007 with the bit clear.
    assert!(on(&settings(&dop(DOP2003, 0)), "doNotSuppressIndentation"));
    assert!(!on(&settings(&dop(DOP2007, 0)), "doNotSuppressIndentation"));
    assert!(on(&settings(&dop(DOP2007, 1 << 22)), "doNotSuppressIndentation"));
}
