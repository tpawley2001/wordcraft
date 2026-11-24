//! Legacy form fields' settings ([MS-DOC] §2.9.78 FFData, §2.9.79 FFDataBits): the `U+0001` in
//! a `FORMTEXT`, `FORMCHECKBOX` or `FORMDROPDOWN` field's code (or, from some writers, its begin
//! character) carries sprmCFData and sprmCPicLocation, the position of a `NilPICFAndBinData`
//! (§2.9.158) in the Data stream whose binary data is the `FFData`. It becomes the field's
//! `w:ffData` XML (ECMA-376 Part 1 §17.16.17), as the DOCX reader keeps it.

use crate::sprm;

/// `sprmCFData`: the character's data is in the Data stream, not a picture.
const C_F_DATA: u16 = 0x0806;
/// `sprmCPicLocation`: with sprmCFData, the position of a `NilPICFAndBinData`.
const C_PIC_LOCATION: u16 = 0x6A03;
/// `NilPICFAndBinData.cbHeader` (MUST be 0x44).
const HEADER: usize = 0x44;
/// The longest `w:ffData` kept: the DOCX reader's cap on a form field's XML
/// (`MAX_FORM` in `wordcraft-docx`'s story reader), mirrored here.
const MAX_FORM: usize = 64 * 1024;

/// Field types ([MS-DOC] §2.9.88 flt) of the legacy form fields.
const FLT_FORMTEXT: u8 = 0x46;
const FLT_FORMCHECKBOX: u8 = 0x47;
const FLT_FORMDROPDOWN: u8 = 0x53;

/// Whether a field of type `flt` (or, without one, code `instr`) is a legacy form field.
pub(crate) fn is_form(flt: Option<u8>, instr: &str) -> bool {
    match flt {
        Some(t) => matches!(t, FLT_FORMTEXT | FLT_FORMCHECKBOX | FLT_FORMDROPDOWN),
        None => {
            instr.split_whitespace().next().is_some_and(|k| ["FORMTEXT", "FORMCHECKBOX", "FORMDROPDOWN"].iter().any(|n| k.eq_ignore_ascii_case(n)))
        }
    }
}

/// The Data stream position a character's CHPX points at when it carries sprmCFData = 1 and a
/// non-negative sprmCPicLocation.
pub(crate) fn data_at(chpx: &[u8]) -> Option<usize> {
    let mut f_data = false;
    let mut at = None;
    for prl in sprm::iter(chpx) {
        match (prl.op, prl.operand) {
            (C_F_DATA, [b, ..]) => f_data = *b == 1,
            (C_PIC_LOCATION, [b0, b1, b2, b3, ..]) => at = Some(i32::from_le_bytes([*b0, *b1, *b2, *b3])),
            _ => {}
        }
    }
    if !f_data {
        return None;
    }
    at.and_then(|a| usize::try_from(a).ok())
}

/// The `w:ffData` XML of the `FFData` in the `NilPICFAndBinData` at `at` in `data`; `None` when
/// any part of it is missing or malformed, or the XML would pass the cap.
pub(crate) fn ff_data_xml(data: &[u8], at: usize) -> Option<String> {
    let head = data.get(at..)?;
    let lcb = usize::try_from(i32::from_le_bytes(head.get(0..4)?.try_into().ok()?)).ok()?;
    let cb_header = usize::from(u16::from_le_bytes(head.get(4..6)?.try_into().ok()?));
    if lcb < HEADER || cb_header != HEADER {
        return None;
    }
    let bin = head.get(cb_header..lcb)?;
    let ff = FfData::parse(bin)?;
    Some(ff.xml()).filter(|x| x.len() <= MAX_FORM)
}

/// A decoded `FFData`.
struct FfData {
    bits: u16,
    cch: u16,
    hps: u16,
    name: String,
    text_def: String,
    w_def: u16,
    format: String,
    help: String,
    stat: String,
    entry: String,
    exit: String,
    entries: Vec<String>,
}

/// A little-endian reader over a byte slice that never reads past its end.
struct Cursor<'a> {
    rest: &'a [u8],
}

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, tail) = self.rest.split_at_checked(n)?;
        self.rest = tail;
        Some(head)
    }

    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?))
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    /// `cch` UTF-16LE units, lone surrogates replaced.
    fn chars(&mut self, cch: u16) -> Option<String> {
        let bytes = self.take(usize::from(cch).checked_mul(2)?)?;
        let units: Vec<u16> = bytes.chunks_exact(2).filter_map(|b| b.try_into().ok().map(u16::from_le_bytes)).collect();
        Some(String::from_utf16_lossy(&units))
    }

    /// An `Xstz` (§2.9.354): length, characters, a 0 terminator.
    fn xstz(&mut self) -> Option<String> {
        let cch = self.u16()?;
        let s = self.chars(cch)?;
        self.u16()?;
        Some(s)
    }
}

impl FfData {
    fn parse(bin: &[u8]) -> Option<Self> {
        let mut c = Cursor { rest: bin };
        if c.u32()? != 0xFFFF_FFFF {
            return None;
        }
        let bits = c.u16()?;
        let cch = c.u16()?;
        let hps = c.u16()?;
        let name = c.xstz()?;
        let kind = bits & 3;
        let text_def = if kind == 0 { c.xstz()? } else { String::new() };
        let w_def = if kind == 1 || kind == 2 { c.u16()? } else { 0 };
        let format = c.xstz()?;
        let help = c.xstz()?;
        let stat = c.xstz()?;
        let entry = c.xstz()?;
        let exit = c.xstz()?;
        let mut entries = Vec::new();
        if kind == 2 {
            // An extended STTB of plain strings (§2.2.4).
            if c.u16()? != 0xFFFF {
                return None;
            }
            let count = c.u16()?;
            let extra = usize::from(c.u16()?);
            for _ in 0..count {
                let len = c.u16()?;
                let s = c.chars(len)?;
                c.take(extra)?;
                if entries.len() < wordcraft_doc::legacy_form::MAX_ENTRIES {
                    entries.push(s);
                }
            }
        }
        Some(Self { bits, cch, hps, name, text_def, w_def, format, help, stat, entry, exit, entries })
    }

    fn bit(&self, n: u16) -> bool {
        self.bits & (1 << n) != 0
    }

    fn xml(&self) -> String {
        let mut x = String::from("<w:ffData>");
        if !self.name.is_empty() {
            val(&mut x, "w:name", &self.name);
        }
        x.push_str(if self.bit(9) { r#"<w:enabled w:val="0"/>"# } else { "<w:enabled/>" });
        if self.bit(14) {
            x.push_str("<w:calcOnExit/>");
        }
        if !self.entry.is_empty() {
            val(&mut x, "w:entryMacro", &self.entry);
        }
        if !self.exit.is_empty() {
            val(&mut x, "w:exitMacro", &self.exit);
        }
        for (tag, text, own) in [("w:helpText", &self.help, self.bit(7)), ("w:statusText", &self.stat, self.bit(8))] {
            if !text.is_empty() {
                let ty = if own { "text" } else { "autoText" };
                x.push_str(&format!(r#"<{tag} w:type="{ty}" w:val=""#));
                escape(&mut x, text);
                x.push_str(r#""/>"#);
            }
        }
        let res = (self.bits >> 2) & 0x1F;
        match self.bits & 3 {
            0 => {
                x.push_str("<w:textInput>");
                let ty = match (self.bits >> 11) & 7 {
                    1 => Some("number"),
                    2 => Some("date"),
                    3 => Some("currentDate"),
                    4 => Some("currentTime"),
                    5 => Some("calculated"),
                    _ => None,
                };
                if let Some(ty) = ty {
                    x.push_str(&format!(r#"<w:type w:val="{ty}"/>"#));
                }
                if !self.text_def.is_empty() {
                    val(&mut x, "w:default", &self.text_def);
                }
                if self.cch > 0 {
                    x.push_str(&format!(r#"<w:maxLength w:val="{}"/>"#, self.cch));
                }
                if !self.format.is_empty() {
                    val(&mut x, "w:format", &self.format);
                }
                x.push_str("</w:textInput>");
            }
            1 => {
                x.push_str("<w:checkBox>");
                if self.bit(10) {
                    x.push_str("<w:sizeAuto/>");
                } else {
                    x.push_str(&format!(r#"<w:size w:val="{}"/>"#, self.hps));
                }
                x.push_str(&format!(r#"<w:default w:val="{}"/>"#, u8::from(self.w_def != 0)));
                match res {
                    1 => x.push_str("<w:checked/>"),
                    0 => x.push_str(r#"<w:checked w:val="0"/>"#),
                    _ => {}
                }
                x.push_str("</w:checkBox>");
            }
            2 => {
                x.push_str("<w:ddList>");
                if res != 25 && usize::from(res) < self.entries.len() {
                    x.push_str(&format!(r#"<w:result w:val="{res}"/>"#));
                }
                x.push_str(&format!(r#"<w:default w:val="{}"/>"#, self.w_def));
                for e in &self.entries {
                    val(&mut x, "w:listEntry", e);
                }
                x.push_str("</w:ddList>");
            }
            _ => {}
        }
        x.push_str("</w:ffData>");
        x
    }
}

/// `<tag w:val="v"/>`, `v` escaped.
fn val(x: &mut String, tag: &str, v: &str) {
    x.push('<');
    x.push_str(tag);
    x.push_str(r#" w:val=""#);
    escape(x, v);
    x.push_str(r#""/>"#);
}

/// `s` escaped for an XML attribute; characters XML 1.0 does not allow are dropped.
fn escape(x: &mut String, s: &str) {
    for c in s.chars() {
        match c {
            '&' => x.push_str("&amp;"),
            '<' => x.push_str("&lt;"),
            '>' => x.push_str("&gt;"),
            '"' => x.push_str("&quot;"),
            '\'' => x.push_str("&apos;"),
            '\t' | '\n' | '\r' => x.push(c),
            c if (c as u32) < 0x20 || c == '\u{FFFE}' || c == '\u{FFFF}' => {}
            c => x.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controls_are_dropped_and_quotes_escaped() {
        let mut x = String::new();
        escape(&mut x, "a\u{1}\"b'\u{FFFF}");
        assert_eq!(x, "a&quot;b&apos;");
    }

    #[test]
    fn a_negative_location_or_no_data_flag_points_nowhere() {
        let loc = |v: i32| [&C_PIC_LOCATION.to_le_bytes()[..], &v.to_le_bytes()].concat();
        let data = [&C_F_DATA.to_le_bytes()[..], &[1]].concat();
        assert_eq!(data_at(&[data.clone(), loc(-4)].concat()), None);
        assert_eq!(data_at(&loc(8)), None);
        assert_eq!(data_at(&[data, loc(8)].concat()), Some(8));
    }

    #[test]
    fn every_cut_of_an_ff_data_is_refused_without_panicking() {
        let mut bin = 0xFFFF_FFFFu32.to_le_bytes().to_vec();
        bin.extend_from_slice(&2u16.to_le_bytes()); // drop-down
        bin.extend_from_slice(&[0; 4]);
        bin.extend_from_slice(&[1, 0, b'N', 0, 0, 0]); // name
        bin.extend_from_slice(&[0, 0]); // wDef
        for _ in 0..5 {
            bin.extend_from_slice(&[0, 0, 0, 0]);
        }
        bin.extend_from_slice(&[0xFF, 0xFF, 1, 0, 0, 0, 1, 0, b'A', 0]);
        assert!(FfData::parse(&bin).is_some());
        for n in 0..bin.len() {
            assert!(FfData::parse(&bin[..n]).is_none(), "cut at {n}");
        }
    }
}
