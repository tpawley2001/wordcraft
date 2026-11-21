//! Barcode symbols for Word's DISPLAYBARCODE and MERGEBARCODE fields.
//!
//! The linear encoders follow the public symbology standards: GS1 General Specifications (EAN-13,
//! EAN-8, UPC-A, UPC-E, ITF-14), ISO/IEC 16390 (Interleaved 2 of 5), ISO/IEC 16388 (Code 39) and
//! ISO/IEC 15417 (Code 128). Wide elements are 3 modules (Word's ratio is not published).

/// A DISPLAYBARCODE field's barcode type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarcodeKind {
    UpcA,
    UpcE,
    Ean13,
    Ean8,
    Itf14,
    Nw7,
    Code39,
    Code128,
    JpPost,
    Qr,
}

impl BarcodeKind {
    /// Case-insensitive field type; JAN13 is EAN13, JAN8 is EAN8, CASE is ITF14.
    pub fn parse(s: &str) -> Option<BarcodeKind> {
        let kind = match s.to_ascii_uppercase().as_str() {
            "UPCA" => BarcodeKind::UpcA,
            "UPCE" => BarcodeKind::UpcE,
            "EAN13" | "JAN13" => BarcodeKind::Ean13,
            "EAN8" | "JAN8" => BarcodeKind::Ean8,
            "ITF14" | "CASE" => BarcodeKind::Itf14,
            "NW7" => BarcodeKind::Nw7,
            "CODE39" => BarcodeKind::Code39,
            "CODE128" => BarcodeKind::Code128,
            "JPPOST" => BarcodeKind::JpPost,
            "QR" => BarcodeKind::Qr,
            _ => return None,
        };
        Some(kind)
    }
}

/// The `\x` and `\d` switches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LinearOptions {
    /// `\x`: replace a wrong check digit instead of refusing the data.
    pub fix_check_digit: bool,
    /// `\d`: add start/stop characters (Code 39).
    pub start_stop: bool,
}

/// A linear symbol: one entry per module, true for a bar.
#[derive(Debug, Clone, PartialEq)]
pub struct Linear {
    /// One entry per module, left to right; true is a bar. No quiet zones.
    pub modules: Vec<bool>,
    /// The human-readable text under the symbol.
    pub text: String,
}

/// Why data can't be drawn as the chosen type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarcodeError {
    BadType,
    BadCharacter,
    BadLength,
    BadCheckDigit,
}

/// Encode `data` as a linear symbol of `kind`.
pub fn encode_linear(data: &str, kind: BarcodeKind, opts: &LinearOptions) -> Result<Linear, BarcodeError> {
    match kind {
        BarcodeKind::Ean13 => {
            let d = gs1_digits(data, 13, opts)?;
            Ok(Linear { modules: ean13_modules(&d), text: digit_text(&d) })
        }
        BarcodeKind::UpcA => {
            let d = gs1_digits(data, 12, opts)?;
            let mut full = vec![0u8];
            full.extend_from_slice(&d);
            Ok(Linear { modules: ean13_modules(&full), text: digit_text(&d) })
        }
        BarcodeKind::Ean8 => {
            let d = gs1_digits(data, 8, opts)?;
            Ok(Linear { modules: ean8_modules(&d), text: digit_text(&d) })
        }
        BarcodeKind::UpcE => upc_e(data, opts),
        BarcodeKind::Itf14 => {
            let d = gs1_digits(data, 14, opts)?;
            Ok(Linear { modules: itf_modules(&d), text: digit_text(&d) })
        }
        BarcodeKind::Code39 => code39(data, opts),
        BarcodeKind::Code128 => code128(data),
        BarcodeKind::Nw7 | BarcodeKind::JpPost | BarcodeKind::Qr => Err(BarcodeError::BadType),
    }
}

/// Parse a digit-only string into digit values; empty or non-digit data is a bad character.
fn parse_digits(data: &str) -> Result<Vec<u8>, BarcodeError> {
    if data.is_empty() {
        return Err(BarcodeError::BadCharacter);
    }
    data.bytes().map(|b| if b.is_ascii_digit() { Ok(b - b'0') } else { Err(BarcodeError::BadCharacter) }).collect()
}

/// GS1 check digit of `data` (all digits before the check).
fn gs1_check(data: &[u8]) -> u8 {
    let sum: u32 = data.iter().rev().enumerate().map(|(i, &d)| u32::from(d) * if i % 2 == 0 { 3 } else { 1 }).sum();
    ((10 - sum % 10) % 10) as u8
}

/// The digits with their check digit, `len` long in all, from data of `len - 1` or `len` digits.
fn gs1_digits(data: &str, len: usize, opts: &LinearOptions) -> Result<Vec<u8>, BarcodeError> {
    let mut d = parse_digits(data)?;
    complete_check(&mut d, len, opts)?;
    Ok(d)
}

/// Add or verify (or with `\x` fix) the check digit of `d` so it is `len` digits long.
fn complete_check(d: &mut Vec<u8>, len: usize, opts: &LinearOptions) -> Result<(), BarcodeError> {
    if d.len() + 1 == len {
        let c = gs1_check(d);
        d.push(c);
    } else if d.len() == len {
        let body = d.get(..len - 1).ok_or(BarcodeError::BadLength)?;
        let c = gs1_check(body);
        if let Some(last) = d.last_mut()
            && *last != c
        {
            if opts.fix_check_digit {
                *last = c;
            } else {
                return Err(BarcodeError::BadCheckDigit);
            }
        }
    } else {
        return Err(BarcodeError::BadLength);
    }
    Ok(())
}

fn digit_text(d: &[u8]) -> String {
    d.iter().map(|&x| char::from(b'0' + x)).collect()
}

/// EAN/UPC set A ("L") patterns, 7 modules each; set C ("R") is the complement and set B ("G")
/// the mirror of set C.
const EAN_L: [u8; 10] = [0b0001101, 0b0011001, 0b0010011, 0b0111101, 0b0100011, 0b0110001, 0b0101111, 0b0111011, 0b0110111, 0b0001011];

#[derive(Clone, Copy)]
enum EanSet {
    L,
    G,
    R,
}

fn push_bits(out: &mut Vec<bool>, bits: u8, n: u32) {
    for i in (0..n).rev() {
        out.push((bits >> i) & 1 == 1);
    }
}

fn push_pattern(out: &mut Vec<bool>, s: &str) {
    out.extend(s.bytes().map(|b| b == b'1'));
}

fn push_ean_digit(out: &mut Vec<bool>, digit: u8, set: EanSet) {
    let l = EAN_L.get(usize::from(digit)).copied().unwrap_or(0);
    let r = !l & 0x7f;
    let bits = match set {
        EanSet::L => l,
        EanSet::R => r,
        EanSet::G => r.reverse_bits() >> 1,
    };
    push_bits(out, bits, 7);
}

/// The L/G pattern of EAN-13's left half by its leading digit; a set bit means set G.
const EAN13_PARITY: [u8; 10] = [0b000000, 0b001011, 0b001101, 0b001110, 0b010011, 0b011001, 0b011100, 0b010101, 0b010110, 0b011010];

fn ean13_modules(d: &[u8]) -> Vec<bool> {
    let mut out = Vec::with_capacity(95);
    let parity = d.first().and_then(|&f| EAN13_PARITY.get(usize::from(f))).copied().unwrap_or(0);
    push_pattern(&mut out, "101");
    for (i, &digit) in d.iter().skip(1).take(6).enumerate() {
        let g = (parity >> (5 - i)) & 1 == 1;
        push_ean_digit(&mut out, digit, if g { EanSet::G } else { EanSet::L });
    }
    push_pattern(&mut out, "01010");
    for &digit in d.iter().skip(7).take(6) {
        push_ean_digit(&mut out, digit, EanSet::R);
    }
    push_pattern(&mut out, "101");
    out
}

fn ean8_modules(d: &[u8]) -> Vec<bool> {
    let mut out = Vec::with_capacity(67);
    push_pattern(&mut out, "101");
    for &digit in d.iter().take(4) {
        push_ean_digit(&mut out, digit, EanSet::L);
    }
    push_pattern(&mut out, "01010");
    for &digit in d.iter().skip(4).take(4) {
        push_ean_digit(&mut out, digit, EanSet::R);
    }
    push_pattern(&mut out, "101");
    out
}

/// UPC-E parity for number system 0 by check digit; a set bit means set G (even).
const UPCE_PARITY: [u8; 10] = [0b111000, 0b110100, 0b110010, 0b110001, 0b101100, 0b100110, 0b100011, 0b101010, 0b101001, 0b100101];

/// The UPC-A digits (number system and 10 data digits, no check) a UPC-E symbol stands for.
fn upc_e_expand(ns: u8, d: [u8; 6]) -> Vec<u8> {
    let [d1, d2, d3, d4, d5, d6] = d;
    let body: [u8; 10] = match d6 {
        0..=2 => [d1, d2, d6, 0, 0, 0, 0, d3, d4, d5],
        3 => [d1, d2, d3, 0, 0, 0, 0, 0, d4, d5],
        4 => [d1, d2, d3, d4, 0, 0, 0, 0, 0, d5],
        _ => [d1, d2, d3, d4, d5, 0, 0, 0, 0, d6],
    };
    let mut out = vec![ns];
    out.extend_from_slice(&body);
    out
}

fn upc_e(data: &str, opts: &LinearOptions) -> Result<Linear, BarcodeError> {
    let digits = parse_digits(data)?;
    let (ns, rest, given_check) = match digits.as_slice() {
        [a, b, c, d, e, f] => (0, [*a, *b, *c, *d, *e, *f], None),
        [ns, a, b, c, d, e, f] => (*ns, [*a, *b, *c, *d, *e, *f], None),
        [ns, a, b, c, d, e, f, chk] => (*ns, [*a, *b, *c, *d, *e, *f], Some(*chk)),
        _ => return Err(BarcodeError::BadLength),
    };
    if ns > 1 {
        return Err(BarcodeError::BadCharacter);
    }
    let check = gs1_check(&upc_e_expand(ns, rest));
    if let Some(given) = given_check
        && given != check
        && !opts.fix_check_digit
    {
        return Err(BarcodeError::BadCheckDigit);
    }
    let parity = UPCE_PARITY.get(usize::from(check)).copied().unwrap_or(0);
    let parity = if ns == 1 { !parity & 0x3f } else { parity };
    let mut modules = Vec::with_capacity(51);
    push_pattern(&mut modules, "101");
    for (i, &digit) in rest.iter().enumerate() {
        let g = (parity >> (5 - i)) & 1 == 1;
        push_ean_digit(&mut modules, digit, if g { EanSet::G } else { EanSet::L });
    }
    push_pattern(&mut modules, "010101");
    let mut text_digits = vec![ns];
    text_digits.extend_from_slice(&rest);
    text_digits.push(check);
    Ok(Linear { modules, text: digit_text(&text_digits) })
}

/// Wide module count for ITF and Code 39 elements.
const WIDE: usize = 3;

fn push_element(out: &mut Vec<bool>, bar: bool, wide: bool) {
    let n = if wide { WIDE } else { 1 };
    out.extend(std::iter::repeat_n(bar, n));
}

/// Interleaved 2 of 5 digit patterns, five elements, a set bit for a wide one (first element is
/// the high bit).
const ITF: [u8; 10] = [0b00110, 0b10001, 0b01001, 0b11000, 0b00101, 0b10100, 0b01100, 0b00011, 0b10010, 0b01010];

fn itf_modules(d: &[u8]) -> Vec<bool> {
    let mut out = Vec::new();
    push_pattern(&mut out, "1010");
    for pair in d.chunks(2) {
        let (a, b) = match pair {
            [a, b] => (*a, *b),
            _ => continue,
        };
        let pa = ITF.get(usize::from(a)).copied().unwrap_or(0);
        let pb = ITF.get(usize::from(b)).copied().unwrap_or(0);
        for i in (0..5).rev() {
            push_element(&mut out, true, (pa >> i) & 1 == 1);
            push_element(&mut out, false, (pb >> i) & 1 == 1);
        }
    }
    push_element(&mut out, true, true);
    push_element(&mut out, false, false);
    push_element(&mut out, true, false);
    out
}

/// Code 39 characters and their nine elements (bar, space, ... bar), a set bit for a wide one
/// (first element is the high bit).
const CODE39: [(char, u16); 44] = [
    ('0', 0b000110100),
    ('1', 0b100100001),
    ('2', 0b001100001),
    ('3', 0b101100000),
    ('4', 0b000110001),
    ('5', 0b100110000),
    ('6', 0b001110000),
    ('7', 0b000100101),
    ('8', 0b100100100),
    ('9', 0b001100100),
    ('A', 0b100001001),
    ('B', 0b001001001),
    ('C', 0b101001000),
    ('D', 0b000011001),
    ('E', 0b100011000),
    ('F', 0b001011000),
    ('G', 0b000001101),
    ('H', 0b100001100),
    ('I', 0b001001100),
    ('J', 0b000011100),
    ('K', 0b100000011),
    ('L', 0b001000011),
    ('M', 0b101000010),
    ('N', 0b000010011),
    ('O', 0b100010010),
    ('P', 0b001010010),
    ('Q', 0b000000111),
    ('R', 0b100000110),
    ('S', 0b001000110),
    ('T', 0b000010110),
    ('U', 0b110000001),
    ('V', 0b011000001),
    ('W', 0b111000000),
    ('X', 0b010010001),
    ('Y', 0b110010000),
    ('Z', 0b011010000),
    ('-', 0b010000101),
    ('.', 0b110000100),
    (' ', 0b011000100),
    ('$', 0b010101000),
    ('/', 0b010100010),
    ('+', 0b010001010),
    ('%', 0b000101010),
    ('*', 0b010010100),
];

fn code39_pattern(c: char) -> Option<u16> {
    CODE39.iter().find(|(k, _)| *k == c).map(|(_, p)| *p)
}

fn code39(data: &str, opts: &LinearOptions) -> Result<Linear, BarcodeError> {
    if data.is_empty() {
        return Err(BarcodeError::BadCharacter);
    }
    let mut patterns = Vec::with_capacity(data.len() + 2);
    for c in data.chars() {
        let c = c.to_ascii_uppercase();
        // `*` is the start/stop character, not data.
        let p = if c == '*' { None } else { code39_pattern(c) };
        patterns.push(p.ok_or(BarcodeError::BadCharacter)?);
    }
    if opts.start_stop
        && let Some(star) = code39_pattern('*')
    {
        patterns.insert(0, star);
        patterns.push(star);
    }
    let mut modules = Vec::new();
    for (n, p) in patterns.iter().enumerate() {
        if n > 0 {
            push_element(&mut modules, false, false);
        }
        for i in (0..9).rev() {
            push_element(&mut modules, i % 2 == 0, (p >> i) & 1 == 1);
        }
    }
    Ok(Linear { modules, text: data.to_string() })
}

/// Code 128 symbol values 0-105 as six element widths (bar, space, bar, space, bar, space).
const CODE128: [&str; 106] = [
    "212222", "222122", "222221", "121223", "121322", "131222", "122213", "122312", "132212", "221213", "221312", "231212", "112232", "122132",
    "122231", "113222", "123122", "123221", "223211", "221132", "221231", "213212", "223112", "312131", "311222", "321122", "321221", "312212",
    "322112", "322211", "212123", "212321", "232121", "111323", "131123", "131321", "112313", "132113", "132311", "211313", "231113", "231311",
    "112133", "112331", "132131", "113123", "113321", "133121", "313121", "211331", "231131", "213113", "213311", "213131", "311123", "311321",
    "331121", "312113", "312311", "332111", "314111", "221411", "431111", "111224", "111422", "121124", "121421", "141122", "141221", "112214",
    "112412", "122114", "122411", "142112", "142211", "241211", "221114", "413111", "241112", "134111", "111242", "121142", "121241", "114212",
    "124112", "124211", "411212", "421112", "421211", "212141", "214121", "412121", "111143", "111341", "131141", "114113", "114311", "411113",
    "411311", "113141", "114131", "311141", "411131", "211412", "211214", "211232",
];

/// The stop pattern, seven elements ending in a bar.
const CODE128_STOP: &str = "2331112";

/// Start Code B's symbol value.
const CODE128_START_B: usize = 104;

fn push_widths(out: &mut Vec<bool>, widths: &str) {
    for (i, w) in widths.bytes().enumerate() {
        let n = usize::from(w.saturating_sub(b'0'));
        out.extend(std::iter::repeat_n(i % 2 == 0, n));
    }
}

fn code128(data: &str) -> Result<Linear, BarcodeError> {
    if data.is_empty() {
        return Err(BarcodeError::BadCharacter);
    }
    let mut values = vec![CODE128_START_B];
    for b in data.chars() {
        let code = u32::from(b);
        if !(32..=126).contains(&code) {
            return Err(BarcodeError::BadCharacter);
        }
        values.push((code - 32) as usize);
    }
    let sum: usize = values.iter().enumerate().map(|(i, &v)| v * i.max(1)).sum();
    values.push(sum % 103);
    let mut modules = Vec::new();
    for v in values {
        push_widths(&mut modules, CODE128.get(v).copied().ok_or(BarcodeError::BadCharacter)?);
    }
    push_widths(&mut modules, CODE128_STOP);
    Ok(Linear { modules, text: data.to_string() })
}
