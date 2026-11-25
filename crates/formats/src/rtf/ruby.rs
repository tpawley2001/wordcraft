//! Phonetic guides (ruby) in RTF. Word keeps one as an `EQ` field (Word's field reference: EQ's
//! overstrike `\o` with an alignment `\al \ac \ad \ar`, and `\s\up N` raising the reading N
//! points) with three `\*` switches only ruby uses: `\* jcN` (alignment), `\* hpsN` (reading size,
//! half-points) and `\* "Font:NAME"` (reading font):
//! `EQ \* jc2 \* "Font:MS Mincho" \* hps10 \o\ad(\s\up 9(reading),base)`.
//! Word opens such a field as a ruby only when it has `\* jc` (measured); every other EQ field
//! stays a field.

use wordcraft_doc::para::RubyAlign;

use wordcraft_doc::InlineObject;

use crate::model;

/// A phonetic guide's attributes as RTF states them: alignment, reading size, raise and the base
/// text size (points), and the reading's font.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct RubyLook {
    pub align: RubyAlign,
    pub size: f32,
    pub raise: f32,
    pub base_size: f32,
    pub font: Option<String>,
}

/// The longest reading or base text read, in characters (as the DOCX reader).
const MAX_TEXT: usize = 4096;

/// A ruby read from an EQ field's code: base text, reading and its look (the base size is the
/// caller's: the size of the instruction's run).
pub(super) struct EqRuby {
    pub base: String,
    pub ruby: String,
    pub look: RubyLook,
}

/// Alignment for `\* jcN`: 0 center, 1 distributeLetter, 2 distributeSpace, 3 left, 4 right,
/// 5 rightVertical; out of range, center.
fn align_of(jc: u32) -> RubyAlign {
    match jc {
        1 => RubyAlign::DistributeLetter,
        2 => RubyAlign::DistributeSpace,
        3 => RubyAlign::Left,
        4 => RubyAlign::Right,
        5 => RubyAlign::RightVertical,
        _ => RubyAlign::Center,
    }
}

fn jc_of(a: RubyAlign) -> u8 {
    match a {
        RubyAlign::Center => 0,
        RubyAlign::DistributeLetter => 1,
        RubyAlign::DistributeSpace => 2,
        RubyAlign::Left => 3,
        RubyAlign::Right => 4,
        RubyAlign::RightVertical => 5,
    }
}

/// The letter after `\o\a` for an alignment.
fn o_letter(a: RubyAlign) -> char {
    match a {
        RubyAlign::Center => 'c',
        RubyAlign::DistributeLetter | RubyAlign::DistributeSpace => 'd',
        RubyAlign::Left => 'l',
        RubyAlign::Right | RubyAlign::RightVertical => 'r',
    }
}

/// The leading unsigned number of `s` and the rest.
fn number(s: &str) -> Option<(u32, &str)> {
    let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    let n = s.get(..end)?.parse::<u32>().ok()?;
    Some((n, s.get(end..)?))
}

/// `s` (just after an opening `(`) split at its matching `)`: the text inside and what follows.
fn up_to_close(s: &str) -> Option<(&str, &str)> {
    let mut depth = 0usize;
    for (i, c) in s.char_indices() {
        match c {
            '(' => depth += 1,
            ')' if depth == 0 => return Some((s.get(..i)?, s.get(i + 1..)?)),
            ')' => depth -= 1,
            _ => {}
        }
    }
    None
}

fn capped(s: &str) -> String {
    s.chars().take(MAX_TEXT).collect()
}

/// The ruby an EQ field code `instr` holds, if it is Word's phonetic guide: `\* jcN`, `\* hpsN`,
/// `\o` with `\s\up N(reading)` and a base after the comma, nothing empty or unbalanced.
pub(super) fn parse(instr: &str) -> Option<EqRuby> {
    let s = instr.trim_start();
    let head = s.get(..2)?;
    if !head.eq_ignore_ascii_case("EQ") || !s.get(2..)?.starts_with(char::is_whitespace) {
        return None;
    }
    let s = s.get(2..)?;
    let o = s.find("\\o")?;
    let (switches, body) = (s.get(..o)?, s.get(o + 2..)?);
    let (mut jc, mut hps, mut font) = (None, None, None);
    for sw in switches.split("\\*").skip(1) {
        let sw = sw.trim();
        if let Some(n) = sw.strip_prefix("jc") {
            jc = Some(number(n)?.0);
        } else if let Some(n) = sw.strip_prefix("hps") {
            hps = Some(number(n)?.0);
        } else if let Some(f) = sw.strip_prefix("\"Font:") {
            font = f.split('"').next().map(str::trim).filter(|f| !f.is_empty()).map(str::to_string);
        }
    }
    if switches.split("\\*").next().is_some_and(|pre| !pre.trim().is_empty()) {
        return None;
    }
    let (jc, hps) = (jc?, hps?);
    // `\o`, an optional `\aX`, then the group.
    let mut body = body.trim_start();
    if let Some(rest) = body.strip_prefix("\\a") {
        let mut cs = rest.chars();
        cs.next()?;
        body = cs.as_str().trim_start();
    }
    let body = body.strip_prefix('(')?.trim_start();
    let body = body.strip_prefix("\\s")?.trim_start();
    let body = body.strip_prefix("\\up")?.trim_start();
    let (up, body) = number(body)?;
    let body = body.trim_start().strip_prefix('(')?;
    let (ruby, rest) = up_to_close(body)?;
    let rest = rest.trim_start().strip_prefix(',')?;
    let (base, tail) = up_to_close(rest)?;
    if !tail.trim().is_empty() || ruby.is_empty() || base.is_empty() {
        return None;
    }
    let look = RubyLook { align: align_of(jc), size: hps as f32 / 2.0, raise: up as f32, base_size: 0.0, font };
    Some(EqRuby { base: capped(base), ruby: capped(ruby), look })
}

/// The look of a guide whose format stated none: the Phonetic Guide's defaults for a base of
/// `base_size` points (unknown: [`model::RUBY_BASE_SIZE`]).
pub(super) fn default_look(base_size: Option<f32>) -> RubyLook {
    let base_size = base_size.unwrap_or(model::RUBY_BASE_SIZE);
    match model::ruby_object(String::new(), String::new(), base_size) {
        InlineObject::Ruby { align, size, raise, base_size, .. } => RubyLook { align, size, raise, base_size, font: None },
        _ => RubyLook { align: RubyAlign::Center, size: base_size / 2.0, raise: base_size, base_size, font: None },
    }
}

/// Word's EQ field code (unescaped) for a ruby of `base` and `ruby` with `look`.
pub(super) fn field_code(base: &str, ruby: &str, look: &RubyLook) -> String {
    let font =
        look.font.as_deref().map(|f| f.replace('"', "")).filter(|f| !f.trim().is_empty()).map_or_else(String::new, |f| format!("\\* \"Font:{f}\" "));
    let half = |v: f32| if v.is_finite() { (v * 2.0).round().clamp(0.0, 3168.0) as u32 } else { 0 };
    let up = if look.raise.is_finite() { look.raise.round().clamp(0.0, 1584.0) as u32 } else { 0 };
    format!("EQ \\* jc{} {font}\\* hps{} \\o\\a{}(\\s\\up {up}({ruby}),{base})", jc_of(look.align), half(look.size), o_letter(look.align))
}

#[cfg(test)]
mod tests {
    use super::super::import;

    /// The run after a phonetic guide keeps its own formatting (offsets in bytes: the guide is one
    /// object character).
    #[test]
    fn the_text_after_a_guide_keeps_its_run() {
        let rtf = r"{\rtf1\ansi\deff0{\fonttbl{\f0 Times New Roman;}}\pard\plain A {\field{\*\fldinst {\fs24 EQ \\* jc0 \\* hps10 \\o\\ac(\\s\\up 9(kan),KJ)}}{\fldrslt {\fs24 }}}{\b  B}\par}";
        let d = import(rtf.as_bytes()).unwrap();
        let p = d.body.iter().find_map(|b| b.as_para()).unwrap();
        let last = p.text.char_indices().last().map_or(0, |(i, _)| i);
        assert_eq!(p.props_of_char(last).bold, Some(true), "{:?}", p.text);
        assert_ne!(p.props_of_char(0).bold, Some(true));
        assert_eq!(p.objects.len(), 1);
    }
}
