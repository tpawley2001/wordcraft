//! DISPLAYBARCODE symbols as drawable geometry: Word's symbol box, bars and human-readable text, in points.
//!
//! The sizes are measured from Microsoft 365 Word's PDF export (see `docs/gaps.md`): EAN/JAN/UPC symbols
//! use 0.9506 pt modules with 9-module quiet zones in an 85.56 pt tall box; Code 39, Code 128 and ITF-14
//! use 1.0507 pt modules (a wide element is two narrow ones) with 10-module quiet zones in an 84 pt box;
//! QR Code uses 2.851 pt modules with a 4-module quiet zone, scaled by `\s`.

use crate::barcode::{BarcodeError, BarcodeKind, LinearOptions, encode_linear};
use crate::qr::{EcLevel, encode_qr};
use wordcraft_doc::graphic::{GraphicItem, TextAlign};
use wordcraft_doc::para::ShapeKind;
use wordcraft_doc::props::Rgb;

/// One dark rectangle, in points from the symbol box's top-left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Human-readable text drawn with the symbol (Arial), in points from the box's top-left corner
/// of the unturned symbol (see [`BarcodeSymbol::turns`]): `x` is the text's horizontal centre and
/// `y` the top of its line.
#[derive(Debug, Clone, PartialEq)]
pub struct BarText {
    pub x: f32,
    pub y: f32,
    pub size_pt: f32,
    pub text: String,
}

/// A symbol ready to draw: the white box, the dark rectangles and any text.
#[derive(Debug, Clone, PartialEq)]
pub struct BarcodeSymbol {
    /// The box as drawn (turned).
    pub width_pt: f32,
    pub height_pt: f32,
    /// The bars as drawn (turned).
    pub bars: Vec<BarRect>,
    /// The text, placed in the unturned symbol; it is drawn turned with it about the box's centre.
    pub texts: Vec<BarText>,
    /// Quarter turns clockwise (`\r 0..3`).
    pub turns: u8,
}

/// Word's error texts.
const ERR_PARAMS: &str = "Required parameters are missing or incorrect.";
const ERR_LENGTH: &str = "Data length is not supported by current type.";
/// unverified: most likely Word's wording.
const ERR_CHARS: &str = "Data contains characters not supported by current type.";
/// unverified: most likely Word's wording.
const ERR_CHECK: &str = "Check digit is not correct.";
/// Types Word draws that WordCraft can't yet: said plainly rather than drawn wrongly.
const ERR_UNSUPPORTED: &str = "This barcode type is not supported yet.";

/// EAN/JAN/UPC: module, quiet zone (modules), box height, bar top, bar heights and text size (pt).
const GS1_MODULE: f32 = 0.9506;
const GS1_QUIET: usize = 9;
const GS1_BOX_H: f32 = 85.56;
const GS1_BAR_TOP: f32 = 2.76;
const GS1_BAR_H: f32 = 70.44;
const GS1_GUARD_H: f32 = 75.12;
const GS1_TEXT: f32 = 9.48;

/// Code 39, Code 128 and (unverified: most likely) ITF-14.
const LIN_MODULE: f32 = 1.0507;
const LIN_QUIET: usize = 10;
const LIN_BOX_H: f32 = 84.0;
const LIN_BAR_TOP: f32 = 4.2;
const LIN_BAR_H: f32 = 58.8;
const LIN_TEXT: f32 = 16.8;

/// QR Code module at `\s 100` and its quiet zone.
const QR_MODULE: f32 = 2.851;
const QR_QUIET: usize = 4;

/// Line height of the human-readable text, in text sizes.
const TEXT_LINE: f32 = 1.15;

/// The field code's parts.
struct Code {
    data: String,
    kind: BarcodeKind,
    /// `\h`, twips.
    height: Option<f32>,
    /// `\s`, percent.
    scale: Option<f32>,
    turns: u8,
    level: EcLevel,
    text: bool,
    opts: LinearOptions,
}

/// Split a field code into words: quoted strings (with `\"` for a quote, `\\` for a backslash) and bare words.
fn words(code: &str) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let mut it = code.chars().peekable();
    while let Some(&c) = it.peek() {
        if c.is_whitespace() {
            it.next();
        } else if c == '"' {
            it.next();
            let mut s = String::new();
            while let Some(c) = it.next() {
                match c {
                    '"' => break,
                    // A backslash keeps the next character (`\"` is a quote).
                    '\\' if it.peek().is_some() => s.extend(it.next()),
                    _ => s.push(c),
                }
            }
            out.push((s, true));
        } else {
            let mut s = String::new();
            while let Some(&c) = it.peek() {
                if c.is_whitespace() || (c == '"' && !s.is_empty()) {
                    break;
                }
                s.push(c);
                it.next();
            }
            out.push((s, false));
        }
    }
    out
}

fn parse(code: &str) -> Option<Code> {
    let w = words(code);
    let mut it = w.into_iter();
    let (data, _) = it.next()?;
    let (kind, _) = it.next()?;
    let kind = BarcodeKind::parse(&kind)?;
    let mut c = Code { data, kind, height: None, scale: None, turns: 0, level: EcLevel::Q, text: false, opts: LinearOptions::default() };
    let mut rest = it.peekable();
    while let Some((word, quoted)) = rest.next() {
        let Some(sw) = word.strip_prefix('\\').filter(|_| !quoted) else { continue };
        let name = sw.chars().next().map(|ch| ch.to_ascii_lowercase());
        // A switch's argument may be attached (`\h720`) or the next word.
        let attached = sw.get(1..).unwrap_or("");
        let arg = |rest: &mut std::iter::Peekable<std::vec::IntoIter<(String, bool)>>| -> Option<String> {
            if !attached.is_empty() {
                return Some(attached.to_string());
            }
            match rest.peek() {
                Some((a, q)) if *q || !a.starts_with('\\') => rest.next().map(|(a, _)| a),
                _ => None,
            }
        };
        let num = |s: Option<String>| s.and_then(|s| s.trim().parse::<f32>().ok()).filter(|v| v.is_finite());
        match name {
            Some('h') => c.height = num(arg(&mut rest)).filter(|v| *v > 0.0),
            Some('s') => c.scale = num(arg(&mut rest)).filter(|v| *v > 0.0),
            Some('r') => c.turns = num(arg(&mut rest)).filter(|v| (0.0..=3.0).contains(v)).map_or(0, |v| v as u8),
            Some('q') => {
                c.level = match arg(&mut rest).as_deref().map(str::trim) {
                    Some("0") => EcLevel::L,
                    Some("1") => EcLevel::M,
                    Some("3") => EcLevel::H,
                    Some(s) => EcLevel::parse(s).unwrap_or(EcLevel::Q),
                    None => EcLevel::Q,
                }
            }
            // Colours (`\f`, `\b`) and the postal switches take an argument we don't use.
            Some('f' | 'b' | 'p') => {
                let _ = arg(&mut rest);
            }
            Some('t') => c.text = true,
            Some('x') => c.opts.fix_check_digit = true,
            Some('d') => c.opts.start_stop = true,
            _ => {}
        }
    }
    Some(c)
}

/// The data lengths (digits) each EAN/UPC type takes, with or without its check digit.
fn gs1_lengths(kind: BarcodeKind) -> Option<&'static [usize]> {
    match kind {
        BarcodeKind::Ean13 => Some(&[12, 13]),
        BarcodeKind::Ean8 => Some(&[7, 8]),
        BarcodeKind::UpcA => Some(&[11, 12]),
        BarcodeKind::UpcE => Some(&[6, 7, 8]),
        BarcodeKind::Itf14 => Some(&[13, 14]),
        _ => None,
    }
}

/// Runs of one colour: (first module, length, dark).
fn runs(modules: &[bool]) -> Vec<(usize, usize, bool)> {
    let mut out: Vec<(usize, usize, bool)> = Vec::new();
    for (i, &m) in modules.iter().enumerate() {
        match out.last_mut() {
            Some(last) if last.2 == m => last.1 += 1,
            _ => out.push((i, 1, m)),
        }
    }
    out
}

/// The guard patterns' module ranges, which Word draws taller.
fn guards(kind: BarcodeKind) -> &'static [(usize, usize)] {
    match kind {
        BarcodeKind::Ean13 | BarcodeKind::UpcA => &[(0, 3), (45, 50), (92, 95)],
        BarcodeKind::Ean8 => &[(0, 3), (31, 36), (64, 67)],
        BarcodeKind::UpcE => &[(0, 3), (45, 51)],
        _ => &[],
    }
}

/// Human-readable digit groups of an EAN/UPC symbol: (first digit, digit count, centre in modules
/// from the symbol's left edge, quiet zone excluded; negative is in the left quiet zone).
fn gs1_groups(kind: BarcodeKind) -> &'static [(usize, usize, f32)] {
    match kind {
        BarcodeKind::Ean13 => &[(0, 1, -4.5), (1, 6, 24.0), (7, 6, 71.0)],
        BarcodeKind::Ean8 => &[(0, 4, 17.0), (4, 4, 50.0)],
        BarcodeKind::UpcA => &[(0, 1, -4.5), (1, 5, 27.5), (6, 5, 67.5), (11, 1, 99.5)],
        BarcodeKind::UpcE => &[(0, 1, -4.5), (1, 6, 24.0), (7, 1, 55.5)],
        _ => &[],
    }
}

/// Lay out the symbol for a DISPLAYBARCODE field code (the text after the field name, e.g. `"490123456789" JAN13 \t`).
/// `Err` is the text Word shows instead of the symbol.
pub fn barcode_symbol(code: &str) -> Result<BarcodeSymbol, &'static str> {
    let c = parse(code).ok_or(ERR_PARAMS)?;
    let mut s = match c.kind {
        BarcodeKind::Qr => qr_symbol(&c)?,
        BarcodeKind::Nw7 | BarcodeKind::JpPost => return Err(ERR_UNSUPPORTED),
        _ => linear_symbol(&c)?,
    };
    if let Some(twips) = c.height {
        let target = (twips / 20.0).clamp(1.0, 1584.0);
        let k = if s.height_pt > 0.0 { target / s.height_pt } else { 1.0 };
        scale(&mut s, k);
    }
    turn(&mut s, c.turns);
    Ok(s)
}

fn linear_symbol(c: &Code) -> Result<BarcodeSymbol, &'static str> {
    if let Some(lens) = gs1_lengths(c.kind)
        && !lens.contains(&c.data.chars().count())
    {
        return Err(ERR_LENGTH);
    }
    let lin = encode_linear(&c.data, c.kind, &c.opts).map_err(|e| match e {
        BarcodeError::BadType => ERR_PARAMS,
        BarcodeError::BadCharacter => ERR_CHARS,
        BarcodeError::BadLength => ERR_LENGTH,
        BarcodeError::BadCheckDigit => ERR_CHECK,
    })?;
    let gs1 = matches!(c.kind, BarcodeKind::Ean13 | BarcodeKind::Ean8 | BarcodeKind::UpcA | BarcodeKind::UpcE);
    let (m, quiet, box_h, top, bar_h, text_pt) = if gs1 {
        (GS1_MODULE, GS1_QUIET, GS1_BOX_H, GS1_BAR_TOP, GS1_BAR_H, GS1_TEXT)
    } else {
        (LIN_MODULE, LIN_QUIET, LIN_BOX_H, LIN_BAR_TOP, LIN_BAR_H, LIN_TEXT)
    };
    // The encoders make a wide element 3 modules; Word draws Code 39 and ITF wide elements 2
    // narrow ones wide. Each run is one element there (bars and spaces alternate).
    let wide2 = matches!(c.kind, BarcodeKind::Code39 | BarcodeKind::Itf14);
    let guard = guards(c.kind);
    let mut bars = Vec::new();
    let mut at = 0usize;
    for (start, len, dark) in runs(&lin.modules) {
        let len = if wide2 && len >= 3 { 2 } else { len };
        if dark {
            let tall = guard.iter().any(|&(a, b)| (a..b).contains(&start));
            bars.push(BarRect { x: (quiet + at) as f32 * m, y: top, w: len as f32 * m, h: if tall { GS1_GUARD_H } else { bar_h } });
        }
        at += len;
    }
    let width = (at + 2 * quiet) as f32 * m;
    let mut texts = Vec::new();
    if c.text {
        let y = top + bar_h;
        let groups = gs1_groups(c.kind);
        if groups.is_empty() {
            texts.push(BarText { x: (quiet as f32 + at as f32 / 2.0) * m, y, size_pt: text_pt, text: lin.text.clone() });
        }
        let chars: Vec<char> = lin.text.chars().collect();
        for &(first, n, centre) in groups {
            let Some(group) = chars.get(first..first + n) else { continue };
            texts.push(BarText { x: (quiet as f32 + centre) * m, y, size_pt: text_pt, text: group.iter().collect() });
        }
    }
    Ok(BarcodeSymbol { width_pt: width, height_pt: box_h, bars, texts, turns: 0 })
}

fn qr_symbol(c: &Code) -> Result<BarcodeSymbol, &'static str> {
    let qr = encode_qr(&c.data, c.level).map_err(|e| match e {
        crate::qr::QrError::Empty => ERR_PARAMS,
        crate::qr::QrError::TooLong => ERR_LENGTH,
    })?;
    let m = QR_MODULE * c.scale.map_or(1.0, |p| (p / 100.0).clamp(0.1, 10.0));
    let side = (qr.size + 2 * QR_QUIET) as f32 * m;
    let mut bars = Vec::new();
    for y in 0..qr.size {
        let row: Vec<bool> = (0..qr.size).map(|x| qr.dark(x, y)).collect();
        for (start, len, dark) in runs(&row) {
            if dark {
                bars.push(BarRect { x: (QR_QUIET + start) as f32 * m, y: (QR_QUIET + y) as f32 * m, w: len as f32 * m, h: m });
            }
        }
    }
    Ok(BarcodeSymbol { width_pt: side, height_pt: side, bars, texts: Vec::new(), turns: 0 })
}

fn scale(s: &mut BarcodeSymbol, k: f32) {
    s.width_pt *= k;
    s.height_pt *= k;
    for b in &mut s.bars {
        (b.x, b.y, b.w, b.h) = (b.x * k, b.y * k, b.w * k, b.h * k);
    }
    for t in &mut s.texts {
        (t.x, t.y, t.size_pt) = (t.x * k, t.y * k, t.size_pt * k);
    }
}

/// Turn the box and bars `turns` quarter turns clockwise.
fn turn(s: &mut BarcodeSymbol, turns: u8) {
    let (w, h) = (s.width_pt, s.height_pt);
    for b in &mut s.bars {
        *b = match turns {
            1 => BarRect { x: h - b.y - b.h, y: b.x, w: b.h, h: b.w },
            2 => BarRect { x: w - b.x - b.w, y: h - b.y - b.h, w: b.w, h: b.h },
            3 => BarRect { x: b.y, y: w - b.x - b.w, w: b.h, h: b.w },
            _ => *b,
        };
    }
    if turns % 2 == 1 {
        (s.width_pt, s.height_pt) = (h, w);
    }
    s.turns = turns % 4;
}

impl BarcodeSymbol {
    /// The symbol as drawing items in points from its box's top-left corner: the white box, the
    /// black bars and the text in Arial, turned with the symbol.
    pub fn items(&self) -> Vec<GraphicItem> {
        let rect = |x: f32, y: f32, w: f32, h: f32, color: Rgb| GraphicItem::Shape {
            rect: [x, y, w, h],
            kind: ShapeKind::Rectangle,
            fill: Some(color),
            stroke: None,
            stroke_width: 0.0,
        };
        let mut out = Vec::with_capacity(self.bars.len() + self.texts.len() + 1);
        out.push(rect(0.0, 0.0, self.width_pt, self.height_pt, Rgb::WHITE));
        out.extend(self.bars.iter().map(|b| rect(b.x, b.y, b.w, b.h, Rgb::BLACK)));
        // The unturned box, centred where the turned one is.
        let (uw, uh) = if self.turns % 2 == 1 { (self.height_pt, self.width_pt) } else { (self.width_pt, self.height_pt) };
        let (cx, cy) = (self.width_pt / 2.0, self.height_pt / 2.0);
        for t in &self.texts {
            let lh = t.size_pt * TEXT_LINE;
            // The text line's centre, relative to the box centre, turned.
            let (dx, dy) = (t.x - uw / 2.0, t.y + lh / 2.0 - uh / 2.0);
            let (dx, dy) = match self.turns {
                1 => (-dy, dx),
                2 => (-dx, -dy),
                3 => (dy, -dx),
                _ => (dx, dy),
            };
            let lw = uw;
            out.push(GraphicItem::Text {
                rect: [cx + dx - lw / 2.0, cy + dy - lh / 2.0, lw, lh],
                text: t.text.clone(),
                size: t.size_pt,
                color: Rgb::BLACK,
                bold: false,
                align: TextAlign::Center,
                font: Some("Arial".into()),
                rotation: f32::from(self.turns) * 90.0,
            });
        }
        out
    }
}

/// The code after the field name of a DISPLAYBARCODE field instruction; `None` for any other field.
/// (A MERGEBARCODE field becomes a DISPLAYBARCODE one when the merge puts its data in.)
pub fn displaybarcode_code(instr: &str) -> Option<&str> {
    let t = instr.trim_start();
    let end = t.find(|c: char| c.is_whitespace() || c == '"').unwrap_or(t.len());
    let (name, rest) = t.split_at_checked(end)?;
    name.eq_ignore_ascii_case("DISPLAYBARCODE").then_some(rest)
}
