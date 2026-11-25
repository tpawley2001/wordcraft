//! The File Information Block ([MS-DOC] §2.5): `FibBase` plus the variable sections
//! (`FibRgW97`, `FibRgLw97`, the `RgFcLcb` blob, `FibRgCswNew`) at the start of the
//! WordDocument stream.

use crate::DocbinError;

/// `wIdent` of every Word 97-2003 file (Word 6/95 wrote 0xA5DC).
const W_IDENT: u16 = 0xA5EC;
/// `wIdent` of Word 6.0 and Word 95 files, read by [`crate::word6`].
const W_IDENT_6: u16 = 0xA5DC;
/// The `nFib` values of Word 6.0 (101) through Word 95 (104, 105).
const NFIB_6: std::ops::RangeInclusive<u16> = 101..=105;
/// `fEncrypted` in the Word 6/95 FIB flags.
const F_ENCRYPTED_6: u16 = 0x0100;
/// Offsets within the FIB, in bytes (see the spec's Fib layout).
const OFF_FLAGS: usize = 0x0A;
const OFF_CSW: usize = 0x20;
const OFF_CSLW: usize = 0x3E;
const OFF_RGLW: usize = 0x40;
const OFF_CB_RG_FCLCB: usize = 0x98;
/// `csw` (count of 16-bit values in `FibRgW97`) — fixed by the spec.
const CSW: u16 = 0x000E;
/// `cslw` (count of 32-bit values in `FibRgLw97`) — fixed by the spec.
const CSLW: u16 = 0x0016;
/// `cbRgFcLcb` for each known `nFib` ([MS-DOC] Fib.cbRgFcLcb table).
const CB_RG_FCLCB: &[(u16, u16)] = &[(0x00C1, 0x005D), (0x00D9, 0x006C), (0x0101, 0x0088), (0x010C, 0x00A4), (0x0112, 0x00B7)];

/// Indices of `fc`/`lcb` pairs inside `FibRgFcLcb97` (each pair is 8 bytes: fc then lcb).
pub(crate) mod pair {
    pub(crate) const STSHF: usize = 1;
    pub(crate) const PLCF_FND_REF: usize = 2;
    pub(crate) const PLCF_FND_TXT: usize = 3;
    /// `fcPlcfandRef` / `fcPlcfandTxt`: comment references and comment texts.
    pub(crate) const PLCF_AND_REF: usize = 4;
    pub(crate) const PLCF_AND_TXT: usize = 5;
    pub(crate) const PLCF_SED: usize = 6;
    pub(crate) const PLCF_HDD: usize = 11;
    pub(crate) const PLCF_BTE_CHPX: usize = 12;
    pub(crate) const PLCF_BTE_PAPX: usize = 13;
    pub(crate) const STTBF_FFN: usize = 15;
    /// `fcPlcfFldMom` .. `fcPlcfFldHdrTxbx`: the field tables (Plcfld) of the main text, headers,
    /// footnotes, comments, endnotes, text boxes and header text boxes; CPs are story-relative.
    pub(crate) const PLCF_FLD_MOM: usize = 16;
    pub(crate) const PLCF_FLD_HDR: usize = 17;
    pub(crate) const PLCF_FLD_FTN: usize = 18;
    /// Comment stories are not walked yet, so their field table is not read.
    #[allow(dead_code)]
    pub(crate) const PLCF_FLD_ATN: usize = 19;
    pub(crate) const STTBF_BKMK: usize = 21;
    pub(crate) const PLCF_BKF: usize = 22;
    pub(crate) const PLCF_BKL: usize = 23;
    /// `fcDop`: the Document Properties.
    pub(crate) const DOP: usize = 31;
    pub(crate) const CLX: usize = 33;
    /// `fcGrpXstAtnOwners`: comment author names. `fcSttbfAtnBkmk`: the annotation bookmarks'
    /// tags, parallel to `fcPlcfAtnBkf` / `fcPlcfAtnBkl` (their starts and ends).
    pub(crate) const GRP_XST_ATN_OWNERS: usize = 36;
    pub(crate) const STTBF_ATN_BKMK: usize = 37;
    /// `fcPlcSpaMom` / `fcPlcSpaHdr`: floating shape anchors of the main document / headers.
    pub(crate) const PLC_SPA_MOM: usize = 40;
    pub(crate) const PLC_SPA_HDR: usize = 41;
    pub(crate) const PLCF_ATN_BKF: usize = 42;
    pub(crate) const PLCF_ATN_BKL: usize = 43;
    pub(crate) const PLCF_END_REF: usize = 46;
    pub(crate) const PLCF_END_TXT: usize = 47;
    pub(crate) const PLCF_FLD_EDN: usize = 48;
    /// `fcDggInfo`: the OfficeArt drawing content (BLIP store, shapes).
    pub(crate) const DGG_INFO: usize = 50;
    /// `fcSttbfRMark`: the author names of tracked changes.
    pub(crate) const STTBF_RMARK: usize = 51;
    /// `fcPlcftxbxTxt` / `fcPlcfHdrtxbxTxt`: text box stories of the main document / headers.
    pub(crate) const PLCF_TXBX_TXT: usize = 56;
    pub(crate) const PLCF_FLD_TXBX: usize = 57;
    pub(crate) const PLCF_HDR_TXBX_TXT: usize = 58;
    pub(crate) const PLCF_FLD_HDR_TXBX: usize = 59;
    /// `fcPlfLst`: the list definitions (LSTF array, with the LVLs appended after the blob).
    pub(crate) const PLF_LST: usize = 73;
    /// `fcPlfLfo`: the list format overrides (LFO array with LFOData appended).
    pub(crate) const PLF_LFO: usize = 74;
}

/// Character-position ranges of the subdocuments, from `FibRgLw97`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct SubDocs {
    pub(crate) text: u32,
    pub(crate) ftn: u32,
    pub(crate) hdd: u32,
    pub(crate) atn: u32,
    pub(crate) edn: u32,
    pub(crate) txbx: u32,
    pub(crate) hdr_txbx: u32,
}

impl SubDocs {
    /// Total CPs across all subdocuments, checked against a cap.
    pub(crate) fn total(&self) -> Result<u64, DocbinError> {
        let t = u64::from(self.text)
            + u64::from(self.ftn)
            + u64::from(self.hdd)
            + u64::from(self.atn)
            + u64::from(self.edn)
            + u64::from(self.txbx)
            + u64::from(self.hdr_txbx);
        // Word's own documents stay far below this; a larger total means a corrupt FIB
        // (the ccp fields are signed and "MUST be 0, 1, or greater").
        if t > 100_000_000 {
            return Err(DocbinError::Limit(format!("document claims {t} characters")));
        }
        Ok(t)
    }
}

/// What the unencrypted head of a password-protected file says (see [`peek_encryption`]).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Protection {
    pub(crate) flags: u16,
    /// `FibBase.lKey`: the XOR verifier, or the size of the RC4 header in the Table stream.
    pub(crate) lkey: u32,
    pub(crate) which_tbl_stm: bool,
}

/// Is the WordDocument stream that of an encrypted Word 97-2003 file? Only the first 68 bytes are
/// stored in the clear; this reads nothing else. `None` for anything else, including streams that
/// are too short or have a foreign magic (the full parse reports those).
pub(crate) fn peek_encryption(word: &[u8]) -> Option<Protection> {
    if word.len() < crate::crypt::FIB_PLAIN || word.get(0..2)? != W_IDENT.to_le_bytes() {
        return None;
    }
    let flags = u16::from_le_bytes([*word.get(OFF_FLAGS)?, *word.get(OFF_FLAGS + 1)?]);
    if flags & crate::crypt::F_ENCRYPTED == 0 {
        return None;
    }
    let lkey = u32::from_le_bytes([*word.get(0x0E)?, *word.get(0x0F)?, *word.get(0x10)?, *word.get(0x11)?]);
    Some(Protection { flags, lkey, which_tbl_stm: flags & 0x0200 != 0 })
}

/// The parsed FIB.
#[derive(Clone, Debug)]
pub(crate) struct Fib {
    /// Selects 1Table (true) or 0Table (false).
    pub(crate) which_tbl_stm: bool,
    pub(crate) ccp: SubDocs,
    /// The `RgFcLcb` pairs flattened as fc₀, lcb₀, fc₁, lcb₁, …
    pub(crate) pairs: Vec<u32>,
    /// Set for a Word 6.0/95 file, whose FIB has its own layout (and no Table stream).
    pub(crate) word6: Option<Word6Fib>,
    /// The version that wrote the file: `FibRgCswNew.nFibNew` when `cswNew` is not 0, else
    /// `FibBase.nFib` ([MS-DOC] 2.5.1, 2.5.12). Word 97 writes 0x00C1, Word 2000 0x00D9,
    /// Word 2002 0x0101, Word 2003 0x010C, Word 2007 0x0112.
    pub(crate) version: u16,
}

/// The fields of a Word 6.0/95 FIB the reader uses (offsets in the WordDocument stream).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Word6Fib {
    /// `fComplex`: the text is described by the piece table in the Clx.
    pub(crate) complex: bool,
    /// `chse`: 256 for a file written on the Macintosh, 0 for Windows ANSI.
    pub(crate) chse: u16,
    /// `fcMin`: where the text starts (non-complex files).
    pub(crate) fc_min: u32,
    pub(crate) ccp: SubDocs,
    /// (fc, lcb) of the formatting bin tables, font table and Clx in WordDocument.
    pub(crate) bte_chpx: (u32, u32),
    pub(crate) bte_papx: (u32, u32),
    pub(crate) sttbf_ffn: (u32, u32),
    /// (fc, lcb) of the section table (`PlcfSed`).
    pub(crate) plcf_sed: (u32, u32),
    pub(crate) clx: (u32, u32),
}

impl Fib {
    /// The (fc, lcb) pair at `FibRgFcLcb97` index `i` (later blobs follow contiguously).
    pub(crate) fn pair(&self, i: usize) -> Option<(u32, u32)> {
        let fc = *self.pairs.get(i * 2)?;
        let lcb = *self.pairs.get(i * 2 + 1)?;
        Some((fc, lcb))
    }

    /// Parse the FIB from the head of the WordDocument stream.
    pub(crate) fn parse(word: &[u8]) -> Result<Fib, DocbinError> {
        let u16le = |at: usize| -> u16 { u16::from_le_bytes([word.get(at).copied().unwrap_or(0), word.get(at + 1).copied().unwrap_or(0)]) };
        let u32le = |at: usize| -> u32 {
            u32::from_le_bytes([
                word.get(at).copied().unwrap_or(0),
                word.get(at + 1).copied().unwrap_or(0),
                word.get(at + 2).copied().unwrap_or(0),
                word.get(at + 3).copied().unwrap_or(0),
            ])
        };
        let w_ident = u16le(0);
        if w_ident == W_IDENT_6 {
            return Self::parse_word6(word);
        }
        if word.len() < OFF_RGLW + 88 {
            return Err(DocbinError::NotWord(format!("WordDocument stream is {} bytes", word.len())));
        }
        if w_ident != W_IDENT {
            return Err(DocbinError::NotWord(format!("magic 0x{w_ident:04X}, expected 0x{W_IDENT:04X}")));
        }
        let flags = u16le(OFF_FLAGS);
        let nfib = u16le(2);
        if u16le(OFF_CSW) != CSW {
            return Err(DocbinError::NotWord(format!("csw is 0x{:04X}", u16le(OFF_CSW))));
        }
        if u16le(OFF_CSLW) != CSLW {
            return Err(DocbinError::NotWord(format!("cslw is 0x{:04X}", u16le(OFF_CSLW))));
        }
        // rglw u32 indices per FibRgLw97: cbMac, r1, r2, ccpText, ccpFtn, ccpHdd, r3, ccpAtn,
        // ccpEdn, ccpTxbx, ccpHdrTxbx, …
        let lw = |i: usize| -> u32 { u32le(OFF_RGLW + i * 4) };
        // The ccp fields are signed in the spec; negative values are corrupt input, clamped.
        let ccp = |i: usize| -> u32 { (lw(i) as i32).max(0) as u32 };
        let sub = SubDocs { text: ccp(3), ftn: ccp(4), hdd: ccp(5), atn: ccp(7), edn: ccp(8), txbx: ccp(9), hdr_txbx: ccp(10) };
        sub.total()?;

        let cb_rg_fclcb = u16le(OFF_CB_RG_FCLCB) as usize;
        if cb_rg_fclcb == 0 {
            return Err(DocbinError::NotWord("empty RgFcLcb".into()));
        }
        if let Some(&(_, expected)) = CB_RG_FCLCB.iter().find(|(n, _)| *n == nfib)
            && cb_rg_fclcb < expected as usize
        {
            // Word itself always writes the full blob for its version; anything smaller is
            // corrupt, but a *larger* blob (newer writer) is fine — we just read what's there.
            return Err(DocbinError::NotWord(format!("cbRgFcLcb is 0x{cb_rg_fclcb:04X} for nFib 0x{nfib:04X}")));
        }
        let blob_off = OFF_CB_RG_FCLCB + 2;
        let blob_len = cb_rg_fclcb.saturating_mul(8);
        if word.len() < blob_off + blob_len {
            return Err(DocbinError::NotWord("truncated RgFcLcb".into()));
        }
        let mut pairs = Vec::with_capacity(cb_rg_fclcb * 2);
        for i in 0..cb_rg_fclcb * 2 {
            pairs.push(u32le(blob_off + i * 4));
        }

        let version = version(word, blob_off + blob_len, nfib);
        Ok(Fib { which_tbl_stm: flags & 0x0200 != 0, ccp: sub, pairs, word6: None, version })
    }

    /// The Word 6.0/95 FIB: wIdent 0xA5DC, nFib 101..=105, with the text counts at 0x34 and the
    /// structure locations from 0xB8 on. A password-protected file is refused here.
    fn parse_word6(word: &[u8]) -> Result<Fib, DocbinError> {
        let u16le = |at: usize| -> u16 { u16::from_le_bytes([word.get(at).copied().unwrap_or(0), word.get(at + 1).copied().unwrap_or(0)]) };
        let u32le = |at: usize| -> u32 {
            u32::from_le_bytes([
                word.get(at).copied().unwrap_or(0),
                word.get(at + 1).copied().unwrap_or(0),
                word.get(at + 2).copied().unwrap_or(0),
                word.get(at + 3).copied().unwrap_or(0),
            ])
        };
        if word.len() < OFF6_END {
            return Err(DocbinError::NotWord(format!("Word 6.0/95 WordDocument stream is {} bytes", word.len())));
        }
        let nfib = u16le(2);
        if !NFIB_6.contains(&nfib) {
            return Err(DocbinError::NotWord(format!("Word 6.0/95 magic with nFib {nfib}")));
        }
        let flags = u16le(OFF_FLAGS);
        if flags & F_ENCRYPTED_6 != 0 {
            return Err(DocbinError::Encryption(
                "this Word 6.0/95 document is password-protected; WordCraft opens only unprotected Word 6.0/95 files".into(),
            ));
        }
        let ccp = |i: usize| -> u32 { (u32le(0x34 + i * 4) as i32).max(0) as u32 };
        // ccpText, ccpFtn, ccpHdd, ccpMcr, ccpAtn, ccpEdn, ccpTxbx, ccpHdrTxbx.
        let sub = SubDocs { text: ccp(0), ftn: ccp(1), hdd: ccp(2), atn: ccp(4), edn: ccp(5), txbx: ccp(6), hdr_txbx: ccp(7) };
        sub.total()?;
        let pair = |at: usize| (u32le(at), u32le(at + 4));
        let w6 = Word6Fib {
            complex: flags & 0x0004 != 0,
            chse: u16le(0x14),
            fc_min: u32le(0x18),
            ccp: sub,
            bte_chpx: pair(0xB8),
            bte_papx: pair(0xC0),
            sttbf_ffn: pair(0xD0),
            plcf_sed: pair(0x88),
            clx: pair(0x160),
        };
        Ok(Fib { which_tbl_stm: false, ccp: sub, pairs: Vec::new(), word6: Some(w6), version: nfib })
    }
}

/// The file's version: `nFibNew`, the first word of `FibRgCswNew`, when the `cswNew` at `csw_at`
/// (just after the `RgFcLcb` blob) is not 0, else `nfib`. A FIB too short to hold `cswNew` has
/// none; one too short for `nFibNew` reads it as 0.
fn version(word: &[u8], csw_at: usize, nfib: u16) -> u16 {
    let u16_at = |at: usize| -> Option<u16> { Some(u16::from_le_bytes([*word.get(at)?, *word.get(at.checked_add(1)?)?])) };
    match u16_at(csw_at) {
        None | Some(0) => nfib,
        Some(_) => csw_at.checked_add(2).and_then(u16_at).unwrap_or(0),
    }
}

/// Bytes of the Word 6.0/95 FIB the reader looks at (through `lcbClx` at 0x164).
const OFF6_END: usize = 0x168;

#[cfg(test)]
mod tests {
    use super::version;

    #[test]
    fn version_is_nfib_without_a_csw_new() {
        // The FIB ends at the blob: no cswNew at all.
        assert_eq!(version(&[0u8; 4], 4, 0x00C1), 0x00C1);
        // cswNew present but truncated to one byte.
        assert_eq!(version(&[0u8, 0, 0, 0, 2], 4, 0x00C1), 0x00C1);
        // cswNew = 0.
        assert_eq!(version(&[0u8, 0, 0, 0, 0, 0, 0x0C, 0x01], 4, 0x00C1), 0x00C1);
        assert_eq!(version(&[], usize::MAX, 0x00D9), 0x00D9);
    }

    #[test]
    fn version_is_nfib_new_with_a_csw_new() {
        assert_eq!(version(&[0u8, 0, 2, 0, 0x0C, 0x01, 0, 0], 2, 0x00C1), 0x010C);
        assert_eq!(version(&[0u8, 0, 2, 0, 0x01, 0x01, 0, 0], 2, 0x00C1), 0x0101);
        // nFibNew = 0 is read as 0, not nFib.
        assert_eq!(version(&[0u8, 0, 2, 0, 0, 0, 0, 0], 2, 0x00C1), 0);
        // cswNew without room for nFibNew.
        assert_eq!(version(&[0u8, 0, 2, 0, 0x0C], 2, 0x00C1), 0);
    }
}
