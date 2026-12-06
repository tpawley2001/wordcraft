use super::{Document, FaceRef, OBJ, ResolvedChar, SOFT_HYPHEN};

/// What a piece of text is shaped as: one face, case, script formatting and direction.
#[derive(Clone, Copy)]
pub(super) struct SegKey {
    pub(super) face: Option<FaceRef>,
    pub(super) small: bool,
    /// Formatted with the complex-script properties (Persian, Arabic, Hebrew…).
    pub(super) complex: bool,
    /// Odd bidi level: shaped right to left.
    pub(super) rtl: bool,
    /// A cluster drawn as one emoji in a colour emoji face (see [`wordcraft_fonts::emoji_sequence`]).
    pub(super) emoji: bool,
}

impl SegKey {
    pub(super) fn same(&self, o: &SegKey) -> bool {
        self.face.map(|f| f.id()) == o.face.map(|f| f.id())
            && self.small == o.small
            && self.complex == o.complex
            && self.rtl == o.rtl
            && self.emoji == o.emoji
    }
}

/// The capital All Caps and Small Caps draw for `c`, as Word draws them: a letter changes only
/// when its capital is one character (ά → Ά, ǆ → Ǆ, ı → I). A letter whose capital is several
/// characters (ß → SS, ﬁ → FI, ŉ → ʼN) is drawn unchanged, so Straße shows STRAßE; ΐ and ΰ
/// draw as Ϊ and Ϋ. One document character is always one drawn character, so the glyphs, the
/// caret, hit testing and the PDF text layer share this mapping.
pub(super) fn upper_char(c: char) -> char {
    let mut up = c.to_uppercase();
    match (up.next(), up.next()) {
        (Some(u), None) => u,
        _ => match c {
            '\u{390}' => '\u{3AA}',
            '\u{3B0}' => '\u{3AB}',
            _ => c,
        },
    }
}

/// French (France), `w:lang w:val="fr-FR"` (LCID 1036). A bare `fr` and the other French
/// locales (fr-CA, fr-BE, fr-CH, fr-LU) are not: Word keeps their accents in capitals.
fn is_french_france(lang: Option<&str>) -> bool {
    lang.is_some_and(|l| l.eq_ignore_ascii_case("fr-FR") || l.eq_ignore_ascii_case("fr_FR"))
}

/// The plain capital of a lowercase letter with an acute, grave or circumflex accent, or `None`.
/// Word was measured on é è ê à â á î í ô ó ù û ú; the other Latin letters with only those
/// accents (ý, ŷ, ỳ, ĉ, ś…) follow the same pattern, untested in Word. Other accents (diaeresis,
/// cedilla, tilde, ring, stroke) and letters with two marks (ǻ) are kept.
fn unaccented_capital(c: char) -> Option<char> {
    Some(match c {
        'à' | 'á' | 'â' => 'A',
        'è' | 'é' | 'ê' => 'E',
        'ì' | 'í' | 'î' => 'I',
        'ò' | 'ó' | 'ô' => 'O',
        'ù' | 'ú' | 'û' => 'U',
        'ý' | 'ŷ' | 'ỳ' => 'Y',
        'ć' | 'ĉ' => 'C',
        'ĝ' | 'ǵ' => 'G',
        'ĥ' => 'H',
        'ĵ' => 'J',
        'ĺ' => 'L',
        'ḿ' => 'M',
        'ń' | 'ǹ' => 'N',
        'ṕ' => 'P',
        'ŕ' => 'R',
        'ś' | 'ŝ' => 'S',
        'ŵ' | 'ẁ' | 'ẃ' => 'W',
        'ź' | 'ẑ' => 'Z',
        'ǽ' => 'Æ',
        'ǿ' => 'Ø',
        _ => return None,
    })
}

/// The capital All Caps and Small Caps draw for `c` in a run of language `lang` (`w:lang`):
/// [`upper_char`], except that in French (France) a lowercase letter with an acute, grave or
/// circumflex accent is drawn as the plain capital (é → E, à → A, î → I), as measured in Word
/// (16.0.20625): "Table des matières" in All Caps shows TABLE DES MATIERES. Capitals typed with
/// their accent keep it. Still one document character to one drawn character.
///
/// Measured in Microsoft 365 Word (2026-11-24): in Turkish and Azerbaijani i is drawn as İ; in
/// Greek (Greece) the tonos is dropped (ά → Α, ϊ → Ϊ) and final ς is drawn as Σ; and some letters
/// Unicode gives a capital are drawn unchanged in any language ([`kept_in_caps`]).
pub(super) fn upper_char_for(c: char, lang: Option<&str>) -> char {
    if kept_in_caps(c) {
        return c;
    }
    if is_french_france(lang)
        && let Some(u) = unaccented_capital(c)
    {
        return u;
    }
    if c == 'i' && is_turkic(lang) {
        return '\u{130}';
    }
    if lang_is(lang, "el-GR")
        && let Some(u) = greek_unaccented_capital(c)
    {
        return u;
    }
    upper_char(c)
}

/// `lang` is `tag`, ignoring ASCII case and with `_` read as `-`.
fn lang_is(lang: Option<&str>, tag: &str) -> bool {
    lang.is_some_and(|l| l.len() == tag.len() && l.bytes().zip(tag.bytes()).all(|(a, b)| (if a == b'_' { b'-' } else { a }).eq_ignore_ascii_case(&b)))
}

/// Turkish (`tr`, `tr-TR`) and Azerbaijani (`az-Latn-AZ`), where Word capitalises i as İ.
/// Kazakh and Tatar keep i → I, as measured.
fn is_turkic(lang: Option<&str>) -> bool {
    ["tr", "tr-TR", "az-Latn-AZ"].iter().any(|t| lang_is(lang, t))
}

/// The capital without its tonos that Word draws in Greek (Greece): ά → Α, ΐ → Ϊ, ς → Σ.
fn greek_unaccented_capital(c: char) -> Option<char> {
    Some(match c {
        '\u{3AC}' => '\u{391}',
        '\u{3AD}' => '\u{395}',
        '\u{3AE}' => '\u{397}',
        '\u{3AF}' => '\u{399}',
        '\u{3CC}' => '\u{39F}',
        '\u{3CD}' => '\u{3A5}',
        '\u{3CE}' => '\u{3A9}',
        '\u{390}' | '\u{3CA}' => '\u{3AA}',
        '\u{3B0}' | '\u{3CB}' => '\u{3AB}',
        '\u{3C2}' => '\u{3A3}',
        _ => return None,
    })
}

/// Letters Word draws unchanged under All Caps and Small Caps though Unicode gives them a
/// one-character capital. Measured: µ ſ ϵ, U+0345, ẛ, the IPA letters below, Georgian
/// Mkhedruli (no Mtavruli), Glagolitic ⰰ, Coptic ⲁ, Cherokee ꭰ, Deseret 𐐨 and Osage 𐓘. The
/// rest of those blocks, Latin Extended-D and everything above U+FFFF are kept as well, untested
/// beyond the measured letters.
fn kept_in_caps(c: char) -> bool {
    matches!(
        c,
        '\u{B5}'
            | '\u{17F}'
            | '\u{23F}'
            | '\u{240}'
            | '\u{250}'
            | '\u{251}'
            | '\u{252}'
            | '\u{25C}'
            | '\u{261}'
            | '\u{265}'
            | '\u{266}'
            | '\u{26A}'
            | '\u{26C}'
            | '\u{287}'
            | '\u{29D}'
            | '\u{29E}'
            | '\u{345}'
            | '\u{3F5}'
            | '\u{1D79}'
            | '\u{1D8E}'
            | '\u{1E9B}'
            | '\u{10D0}'..='\u{10FF}'
            | '\u{13F8}'..='\u{13FD}'
            | '\u{2C30}'..='\u{2C5F}'
            | '\u{2C80}'..='\u{2CFF}'
            | '\u{A720}'..='\u{A7FF}'
            | '\u{AB70}'..='\u{ABBF}'
            | '\u{10000}'..
    )
}

/// The character drawn for `c` in a run formatted `rc` ([`upper_char_for`] under All Caps or
/// Small Caps; Small Caps sets only the lowercase letters smaller). The glyphs and the PDF text
/// layer use it so the text read back is the text shown (#1473).
pub(crate) fn caps_char(rc: &ResolvedChar, c: char) -> char {
    if rc.caps || rc.small_caps { upper_char_for(c, rc.lang.as_deref()) } else { c }
}

/// The OpenType ligature features a `w14:ligatures` value sets, each on or off. Required
/// ligatures (`rlig`, Arabic lam-alef) are never turned off.
pub(crate) fn ligature_features(l: wordcraft_doc::props::Ligatures) -> [wordcraft_fonts::Feature; 4] {
    let f = |tag: &[u8; 4], on: bool| wordcraft_fonts::feature_value(tag, on as u32);
    [f(b"liga", l.standard), f(b"clig", l.contextual), f(b"hlig", l.historical), f(b"dlig", l.discretional)]
}

/// Shaping features for one run, kept inline: no heap allocation per run.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FeatureList {
    buf: [wordcraft_fonts::Feature; FeatureList::CAP],
    len: usize,
}

impl FeatureList {
    /// Kerning and the four ligature features, number form, number spacing, 20 stylistic sets
    /// and contextual alternates.
    const CAP: usize = 28;

    pub(crate) fn new() -> FeatureList {
        FeatureList { buf: [wordcraft_fonts::feature_value(b"kern", 0); FeatureList::CAP], len: 0 }
    }

    /// Adds `f`; a full list ignores it (the capacity holds every feature WordCraft sets).
    pub(crate) fn push(&mut self, f: wordcraft_fonts::Feature) {
        if let Some(slot) = self.buf.get_mut(self.len) {
            *slot = f;
            self.len += 1;
        }
    }

    pub(crate) fn extend(&mut self, fs: &[wordcraft_fonts::Feature]) {
        for f in fs {
            self.push(*f);
        }
    }

    pub(crate) fn as_slice(&self) -> &[wordcraft_fonts::Feature] {
        self.buf.get(..self.len).unwrap_or_default()
    }
}

/// The OpenType features a run's number forms (`w14:numForm`: `lnum`/`onum`), number spacing
/// (`w14:numSpacing`: `pnum`/`tnum`), stylistic sets (`w14:stylisticSets`: `ss01`..`ss20`) and
/// contextual alternates (`w14:cntxtAlts`: `calt`) ask for. Empty when none is set, so the
/// shaper's defaults stay. Khmer text keeps the shaper's `calt`, as it keeps its ligatures.
pub(crate) fn number_and_set_features(rc: &ResolvedChar, khmer: bool) -> FeatureList {
    use wordcraft_doc::props::{NumForm, NumSpacing, StyleSet};
    let f = wordcraft_fonts::feature_value;
    let mut out = FeatureList::new();
    match rc.num_form {
        Some(NumForm::Lining) => out.push(f(b"lnum", 1)),
        Some(NumForm::OldStyle) => out.push(f(b"onum", 1)),
        Some(NumForm::Default) | None => {}
    }
    match rc.num_spacing {
        Some(NumSpacing::Proportional) => out.push(f(b"pnum", 1)),
        Some(NumSpacing::Tabular) => out.push(f(b"tnum", 1)),
        Some(NumSpacing::Default) | None => {}
    }
    for s in rc.stylistic_sets.iter().flatten().filter(|s| (1..=StyleSet::MAX_ID).contains(&s.id)) {
        let tag = [b's', b's', b'0' + s.id / 10, b'0' + s.id % 10];
        out.push(f(&tag, u32::from(s.on)));
    }
    if let Some(on) = rc.contextual_alternates.filter(|_| !khmer) {
        out.push(f(b"calt", u32::from(on)));
    }
    out
}

/// A Khmer letter, sign or digit (U+1780–U+17FF, Khmer Symbols U+19E0–U+19FF).
pub(super) fn is_khmer(c: char) -> bool {
    matches!(u32::from(c), 0x1780..=0x17FF | 0x19E0..=0x19FF)
}

/// Combining marks and joiners (bidi classes NSM, BN: harakat, ZWNJ, ZWJ) belong to the
/// character before them: same font, same shaping run, so Arabic joining isn't broken. A mark
/// that font can't draw takes its character to a face that draws both (`segment_keys`, #7865).
pub(super) fn is_mark(c: char) -> bool {
    use unicode_bidi::BidiClass::{BN, NSM};
    // No ASCII character is a mark (its BN characters are controls).
    !c.is_ascii() && matches!(unicode_bidi::bidi_class(c), NSM | BN) && !c.is_control()
}

/// A Private Use Area code (BMP or planes 15–16). Its meaning is the font's own: another face's
/// glyph at the same code is an unrelated icon, so it is never drawn from a fallback face.
pub(super) fn is_private_use(c: char) -> bool {
    matches!(u32::from(c), 0xE000..=0xF8FF | 0xF0000..=0x10FFFF)
}

/// A digit Word's Numeral modes substitute: ASCII or Arabic-Indic (U+0660–U+0669).
pub(super) fn is_numeral_digit(c: char) -> bool {
    c.is_ascii_digit() || ('\u{660}'..='\u{669}').contains(&c)
}

/// Characters skipped when looking for the text around a number: digits, spaces and the
/// Arabic decimal/thousands separators (٫ ٬).
fn is_number_inside(c: char) -> bool {
    is_numeral_digit(c) || ('\u{6f0}'..='\u{6f9}').contains(&c) || c == ' ' || c == '\t' || c == '\u{66b}' || c == '\u{66c}'
}

/// Which digits of run `text` sit in right-to-left surroundings (Word › Numeral › Context), by
/// byte offset. European numbers take an even bidi level, so a digit's own level says little;
/// the nearest neighbour on either side that isn't part of the number (digits, spaces,
/// separators) decides. One pass each way, so long runs of digits and spaces stay linear.
/// Offsets past `levels` count as left to right.
pub(super) fn context_digit_dirs(text: &str, levels: &[u8], base: usize) -> Vec<bool> {
    let odd = |o: usize| levels.get(base.saturating_add(o)).is_some_and(|l| l % 2 == 1);
    let mut out = vec![false; text.len()];
    let mut left_rtl = false;
    for (o, c) in text.char_indices() {
        if !is_number_inside(c) {
            left_rtl = odd(o);
        } else if is_numeral_digit(c)
            && let Some(v) = out.get_mut(o)
        {
            *v = odd(o) || left_rtl;
        }
    }
    let mut right_rtl = false;
    for (o, c) in text.char_indices().rev() {
        if !is_number_inside(c) {
            right_rtl = odd(o);
        } else if right_rtl
            && is_numeral_digit(c)
            && let Some(v) = out.get_mut(o)
        {
            *v = true;
        }
    }
    out
}

/// Map a byte range of numeral-substituted display text back to the original text.
///
/// `map_starts[i]` is the display byte offset of the `i`th char and `orig_of[i]` its original
/// byte offset (`orig_of` ends with the original length as a sentinel). Substitution is
/// 1 char → 1 char, so both ends land on char boundaries; anything else falls back to the
/// end of the original text instead of panicking or slicing mid-character.
pub(crate) fn remap_range(map_starts: &[usize], orig_of: &[usize], orig_len: usize, ms: usize, me: usize) -> (usize, usize) {
    let n = map_starts.len();
    let i = map_starts.partition_point(|&b| b < ms).min(n);
    let j = map_starts.partition_point(|&b| b < me).min(n);
    let s = orig_of.get(i).copied().unwrap_or(orig_len);
    let e = orig_of.get(j).copied().unwrap_or(orig_len);
    (s.min(e), s.max(e))
}

/// Word draws a font that isn't installed in Cambria when the document's font table classes it
/// as roman, or doesn't list it at all (measured in Word).
pub(super) const MISSING_ROMAN_FONT: &str = "Cambria";

/// Word draws a run font that isn't installed in Calibri when the font table lists it, doesn't
/// class it as roman, and it has no alternate that can be drawn: measured in Word for Windows 16.0.20625 for a
/// font classed swiss, modern, auto, decorative or script. The generic sans substitutes start
/// with Carlito, Calibri's metric twin, then Arial, so without this rule Windows drew Arial.
pub(super) const MISSING_SANS_FONT: &str = "Calibri";

/// The family to look a run's font `font` up as. A font that isn't installed is drawn, as Word
/// draws it (measured in Word 2024, #2702):
/// Fonts in [`SHIPPED_OFFICE_FONTS`] keep their name for normal substitution. Other fonts:
/// 1. in the alternate the font table names for it (`w:altName`), when that one can be drawn:
///    installed, or a font one of whose own substitutes is installed. That comes before the
///    family class: a roman font with an installed alternate is drawn in the alternate. Not for a
///    font with Word's measured metrics of its own
///    ([`wordcraft_fonts::word::has_measured_missing_metrics`]): Word keeps Univers, alternate
///    Arial or not;
/// 2. in the core font its name starts with ([`core_font_named_by`]: `Arial MT` in Arial,
///    `TimesNewRoman` in Times New Roman), whatever its family class;
/// 3. in [`MISSING_ROMAN_FONT`] when the font table classes it as roman, or as modern with an
///    alternate that can't be drawn either;
/// 4. in [`MISSING_ROMAN_FONT`] when the document has a font table that doesn't list the font
///    (`Settings::listed_fonts`; measured in Word for Windows 16.0, #7064 row F);
/// 5. in [`MISSING_SANS_FONT`] when the font table lists it: a swiss font with or without an
///    alternate, and a modern one with none. The font's name doesn't change this: a missing
///    listed font named "Serif", "Mono" or "Code" is drawn in Calibri too (measured in Word for
///    Windows, Microsoft 365, 2026-12);
/// 6. under its own name when the document has no Word font table at all (ODT, HTML, Markdown,
///    plain text): [`wordcraft_fonts::word::resolve`] picks its metric twin or a serif, mono or
///    sans substitute by name.
///
/// Rules 2 to 5 skip a Thai font (drawn in a Thai face, #1549), a symbol font, and a font with
/// substitutes of its own (Times New Roman is roman in every font table, and where it isn't
/// installed Liberation Serif has its metrics; Word never meets it missing): those keep `font`,
/// which [`wordcraft_fonts::word::resolve`] substitutes. Rules 2, 4 and 5 also skip a fallback list
/// (`Liberation Sans;Arial`, #5843), which its own candidates draw, and a font with Word's measured
/// metrics of its own (Arial Black, Verdana, Univers), which is laid out with them.
///
/// A missing font whose name has a CJK ideograph or Hangul ([`face_named_by_script`]) is drawn in
/// Microsoft YaHei or Malgun Gothic after rule 2, whatever its family class, and in rule 1 takes
/// only an alternate that is installed or has Word's measured metrics; East Asian fonts too.
///
/// Before all that: the font the user picked to show a missing font in
/// ([`crate::FontSubstitutes::chosen`]), and a missing font the document's font table marks as a
/// symbol font, looked up as Symbol ([`symbol_class_as`]).
pub(crate) fn lookup_family<'f>(doc: &'f Document, subs: &'f crate::FontSubstitutes, font: &'f str) -> &'f str {
    lookup(doc, subs, font, true)
}

/// The family to look a run's East Asian (`w:eastAsia`) or complex-script (`w:cs`) font up as:
/// rules 1 and 3 of [`lookup_family`], not the core fonts of rule 2 nor the Cambria and Calibri of rules 4 and 5,
/// which have no CJK; a missing one keeps its name, and the script's own fallback draws it,
/// unless its name is Chinese or Korean ([`face_named_by_script`]).
pub(super) fn lookup_script_family<'f>(doc: &'f Document, subs: &'f crate::FontSubstitutes, font: &'f str) -> &'f str {
    lookup(doc, subs, font, false)
}

fn lookup<'f>(doc: &'f Document, subs: &'f crate::FontSubstitutes, font: &'f str, run_font: bool) -> &'f str {
    if let Some(chosen) = subs.chosen(font) {
        return chosen;
    }
    if let Some(symbol) = symbol_class_as(doc, font) {
        return symbol;
    }
    let base = wordcraft_fonts::word::charset_base_family(font.trim());
    if SHIPPED_OFFICE_FONTS.iter().any(|f| f.eq_ignore_ascii_case(base)) {
        return font;
    }
    let settings = &doc.settings;
    // A fallback list (`Liberation Serif;Times New Roman`) is in a class when one of its
    // candidates is.
    let listed = |list: &[String]| {
        !list.is_empty() && font.split(';').map(str::trim).filter(|f| !f.is_empty()).any(|f| list.iter().any(|r| r.eq_ignore_ascii_case(f)))
    };
    // A missing font Word's own metrics are known for is laid out with them under its own name:
    // Word's PDFs still measure Univers as Univers when its font table alternate is Arial. A
    // measured name Word itself draws in another face (Palatino) still takes its alternate.
    let alternate = settings
        .font_alt_names
        .iter()
        .find(|(f, _)| f.eq_ignore_ascii_case(font.trim()))
        .map(|(_, alt)| alt.as_str())
        .filter(|_| !wordcraft_fonts::word::has_measured_missing_metrics(font) || wordcraft_fonts::word::measured_as_substitute(font));
    let roman = listed(&settings.roman_fonts);
    let named_face = face_named_by_script(font);
    if alternate.is_none() && !roman && named_face.is_none() && (!run_font || font.trim().is_empty()) {
        return font;
    }
    let db = wordcraft_fonts::FontDb::global();
    let installed = |f: &str| {
        let base = wordcraft_fonts::word::charset_base_family(f);
        db.has_family(f) || db.has_family(base) || wordcraft_fonts::word::family_aliases(base).any(|a| db.has_family(a))
    };
    // A fallback list is there when one of its candidates is.
    let missing = if font.contains(';') { wordcraft_fonts::word::resolve(font, false, false).substituted } else { !installed(font) };
    if !missing {
        return font;
    }
    // Calibri has no list of its own because the generic sans list is its (Carlito first).
    // A font with Word's own measurements (Book Antiqua) is laid out with them wherever it's drawn.
    // For a font with a Chinese or Korean name Word passes over an alternate it can't draw
    // itself (`仿宋_GB2312` with altName Arial Unicode MS is drawn in Microsoft YaHei).
    let drawable = |f: &&str| {
        !f.is_empty()
            && (installed(f)
                || if named_face.is_some() {
                    wordcraft_fonts::word::has_measured_missing_metrics(f)
                } else {
                    wordcraft_fonts::word::has_installed_substitute(f)
                        || f.eq_ignore_ascii_case("Calibri")
                        || (wordcraft_fonts::word::measured_as_substitute(font) && wordcraft_fonts::word::has_measured_missing_metrics(f))
                })
    };
    // ECMA-376 calls the alternate a comma-separated list, but Word reads the whole value as one
    // name (MS-OE376 2.1.264), so a value with a comma names a font that isn't there.
    if let Some(alt) = alternate.map(str::trim).filter(drawable) {
        return alt;
    }
    let modern_alternate_missing = alternate.is_some() && listed(&settings.modern_fonts);
    // Thai, symbol and fonts with substitutes of their own keep their name: those substitutes
    // draw them, Cambria and Calibri wouldn't.
    let keeps_name = wordcraft_fonts::word::is_thai_family(font)
        || wordcraft_doc::symbol_fonts::is_symbol_font(font)
        || wordcraft_fonts::word::has_named_substitutes(font);
    // A font Word's own metrics are known for is laid out with them under its own name, not in
    // a core font or Calibri (Arial Black, Verdana, Univers).
    let measured = wordcraft_fonts::word::has_measured_missing_metrics(font);
    if keeps_name {
        font
    } else if let Some(core) = (run_font && !measured).then(|| core_font_named_by(font)).flatten() {
        core
    } else if let Some(face) = named_face {
        face
    } else if roman || modern_alternate_missing {
        MISSING_ROMAN_FONT
    } else if run_font && !measured && !font.contains(';') {
        match settings.listed_fonts.as_deref() {
            // No Word font table (ODT, HTML, Markdown): the font's own substitutes draw it.
            None => font,
            Some(table) if !table.iter().any(|f| f.eq_ignore_ascii_case(font.trim())) => MISSING_ROMAN_FONT,
            Some(_) => MISSING_SANS_FONT,
        }
    } else {
        font
    }
}

/// The face Word draws a missing font in by the script of its name (measured in Word for
/// Windows 16.0.20625, English install, whatever the font table's charset, family and pitch):
/// Microsoft YaHei for a name with a CJK ideograph (`仿宋_GB2312`, `方正书宋`; also a Japanese
/// name with kanji), Malgun Gothic for a Hangul name with none. A name in kana only, full-width
/// Latin or Latin letters (`FooBar_GB2312`) has none.
/// A font with substitutes or measured metrics of its own (宋体, 黑体, ＭＳ 明朝) keeps them, and
/// a fallback list (`;`) is left to its candidates.
pub(super) fn face_named_by_script(font: &str) -> Option<&'static str> {
    if font.contains(';') || wordcraft_fonts::word::has_named_substitutes(font) || wordcraft_fonts::word::has_measured_missing_metrics(font) {
        return None;
    }
    let ideograph = |c: char| matches!(c as u32, 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x2FFFF);
    let hangul = |c: char| matches!(c as u32, 0xAC00..=0xD7AF | 0x1100..=0x11FF | 0x3130..=0x318F);
    if font.chars().any(ideograph) {
        Some("Microsoft YaHei")
    } else if font.chars().any(hangul) {
        Some("Malgun Gothic")
    } else {
        None
    }
}

/// The font Word draws a missing font in when its name starts with a core font's (measured in
/// Word for Windows 16.0.20625, whatever the family class): Arial for `Arial MT`, `Arial,Bold`,
/// `Arial Narrow Foo` and the Helvetica names (`Helv…`), Times New Roman for `Times…`
/// (`TimesNewRoman`, `Times New (W1)`), Courier New for `Courier…`, Segoe UI for `Segoe UI…`.
/// Only the start counts (`Foo Arial` is drawn in Calibri), and no other installed font is
/// matched this way (`Verdana MT`, `Tahoma Foo` and `Georgia Foo` are drawn in Calibri). A
/// fallback list (`;`) is left to its candidates.
fn core_font_named_by(font: &str) -> Option<&'static str> {
    if font.contains(';') {
        return None;
    }
    let f = font.trim().to_ascii_lowercase();
    [("arial", "Arial"), ("helv", "Arial"), ("times", "Times New Roman"), ("courier", "Courier New"), ("segoe ui", "Segoe UI")]
        .into_iter()
        .find(|(prefix, _)| f.starts_with(prefix))
        .map(|(_, core)| core)
}

/// Fonts that ship with every Windows or Office install: Word never meets one missing, so
/// its font table alternate never replaces it. Keep the name for normal font substitution.
const SHIPPED_OFFICE_FONTS: &[&str] = &["Arial", "Times New Roman", "Courier New", "Calibri", "Cambria", "Palatino Linotype", "Book Antiqua"];

/// Symbol fonts that ship with Windows or Office: Word always has them, so it never lays one out
/// as Symbol, whatever the document's font table says of it.
const SHIPPED_SYMBOL_FONTS: &[&str] = &[
    "marlett",
    "mt extra",
    "ms outlook",
    "ms reference specialty",
    "bookshelf symbol 7",
    "segoe ui symbol",
    "segoe mdl2 assets",
    "segoe fluent icons",
];

/// `Some("Symbol")` when a run in `font` is laid out and drawn as one in Symbol that isn't
/// installed: Symbol's glyph for a code Symbol has, its empty box for one it lacks, its line
/// height. Word does that for a font the document's font table marks as a symbol font
/// ([`wordcraft_doc::Settings::symbol_class_fonts`]: the icon fonts of documents converted from
/// other word processors) when it isn't installed, isn't one of the symbol fonts drawn from
/// their own tables (Wingdings…), has no line of its own among the known missing fonts, and
/// isn't a symbol font Word always has ([`SHIPPED_SYMBOL_FONTS`]). The run keeps its font name.
pub(super) fn symbol_class_as(doc: &Document, font: &str) -> Option<&'static str> {
    let marked = &doc.settings.symbol_class_fonts;
    if marked.is_empty() {
        return None;
    }
    let f = font.trim();
    if f.is_empty() || wordcraft_doc::symbol_fonts::is_symbol_font(f) || SHIPPED_SYMBOL_FONTS.iter().any(|s| s.eq_ignore_ascii_case(f)) {
        return None;
    }
    let r = wordcraft_fonts::word::resolve(f, false, false);
    (r.substituted && wordcraft_fonts::word::missing_font_line(f, &r).is_none() && marked.iter().any(|m| m.eq_ignore_ascii_case(f)))
        .then_some("Symbol")
}

/// One face for a run in a Thai font that isn't installed (#1549): Word substitutes one font
/// (Cordia New) for the whole run, so the Latin letters, digits and ฿ keep the Thai letters' face
/// and size. `None` unless `font` is a Thai family, it was substituted (or drawn in its font
/// table alternate, #2702), and its stand-in `primary` lacks some of the run's Thai or Latin
/// characters; then the first face covering all of them, if one does. Other families keep Latin
/// text in their own substitute, as Word does.
pub(crate) fn thai_run_face(font: &str, substituted: bool, primary: FaceRef, text: &str, bold: bool, italic: bool) -> Option<FaceRef> {
    if !substituted || !wordcraft_fonts::word::is_thai_family(font) {
        return None;
    }
    let run: Vec<char> = text.chars().filter(|c| thai_or_latin(*c)).collect();
    if run.iter().all(|c| primary.covers(*c)) {
        return None;
    }
    wordcraft_fonts::FontDb::global().fallback_for_run(&run, primary.id(), bold, italic).map(|f| FaceRef::of(&f))
}

/// Text a Thai substitute draws: Thai letters, digits and signs (฿), and Latin letters, digits
/// and punctuation.
fn thai_or_latin(c: char) -> bool {
    matches!(u32::from(c), 0x0021..=0x024F | 0x0E00..=0x0E7F) && !c.is_whitespace() && !c.is_control() && c != SOFT_HYPHEN
}

/// The face text set in `font` is drawn in when `font` isn't installed, as layout picks it (a
/// missing font the document classes as roman is drawn in [`MISSING_ROMAN_FONT`]); `None` when it
/// is installed. Characters the face lacks are drawn in fallback faces.
pub fn substitute_face(doc: &Document, font: &str) -> Option<FaceRef> {
    substitute_face_with(doc, &crate::FontSubstitutes::default(), font)
}

/// [`substitute_face`] with the fonts the user picked to show missing fonts in.
pub fn substitute_face_with(doc: &Document, subs: &crate::FontSubstitutes, font: &str) -> Option<FaceRef> {
    if font.trim().is_empty() {
        return None;
    }
    let family = lookup_family(doc, subs, font);
    let r = wordcraft_fonts::word::resolve(family, false, false);
    (r.substituted || family != font).then_some(r.face)
}

const THEME_FONTS_PASSTHROUGH: &str = "wordcraft:theme.fonts";

/// The East Asian faces the theme's major or minor font scheme names, as `craft-docx` keeps them
/// in `wordcraft:theme.fonts`: (the `a:ea` face, or when it is empty the per-script `a:font` for
/// the settings' East Asian theme language, and whether `name` is one of its faces, `a:ea` or a
/// per-script `a:font`).
fn theme_ea_faces<'a>(doc: &'a Document, major: bool, name: Option<&str>) -> (Option<&'a str>, bool) {
    let Some(text) = doc.passthrough.get(THEME_FONTS_PASSTHROUGH).and_then(|b| std::str::from_utf8(b).ok()) else { return (None, false) };
    let key = if major { "major" } else { "minor" };
    let (mut ea, mut named) = (None, false);
    for line in text.lines() {
        let mut parts = line.splitn(4, '\t');
        let (Some(k), Some(kind), Some(which), Some(face)) = (parts.next(), parts.next(), parts.next(), parts.next()) else { continue };
        if k != key || face.trim().is_empty() {
            continue;
        }
        if kind == "face" && which == "ea" {
            ea = ea.or(Some(face));
        }
        if (kind == "script" || (kind == "face" && which == "ea")) && name.is_some_and(|n| n.eq_ignore_ascii_case(face)) {
            named = true;
        }
    }
    // An empty `a:ea` face: the per-script face for the settings' East Asian theme language.
    if ea.is_none()
        && let Some(script) = theme_font_lang_east_asia(doc).and_then(theme_ea_script)
    {
        ea = text.lines().find_map(|line| {
            let mut parts = line.splitn(4, '\t');
            let (k, kind, which, face) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
            (k == key && kind == "script" && which == script && !face.trim().is_empty()).then_some(face)
        });
    }
    (ea, named)
}

/// `w:themeFontLang/@w:eastAsia` of the document's original settings part
/// (`wordcraft:settings.orig`), found by element and attribute local names.
fn theme_font_lang_east_asia(doc: &Document) -> Option<&str> {
    let xml = std::str::from_utf8(doc.passthrough.get("wordcraft:settings.orig")?).ok()?;
    let mut rest = xml;
    while let Some(at) = rest.find("themeFontLang") {
        let before = rest.get(..at)?.chars().next_back();
        let after = rest.get(at + "themeFontLang".len()..)?;
        rest = after;
        let tag_start = matches!(before, Some('<' | ':')) && after.starts_with(|c: char| c.is_whitespace() || c == '/' || c == '>');
        if !tag_start {
            continue;
        }
        let tag = after.get(..after.find('>').unwrap_or(after.len()))?;
        return xml_attr_local(tag, "eastAsia");
    }
    None
}

/// The value of the attribute whose local name is `name` in a start tag's attribute text.
fn xml_attr_local<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = tag;
    while let Some(eq) = rest.find('=') {
        let key = rest.get(..eq)?.trim_end();
        let key = key.rsplit(|c: char| c.is_whitespace()).next().unwrap_or(key);
        let local = key.rsplit(':').next().unwrap_or(key);
        let value = rest.get(eq + 1..)?.trim_start();
        let quote = value.chars().next()?;
        if quote != '"' && quote != '\'' {
            return None;
        }
        let body = value.get(1..)?;
        let end = body.find(quote)?;
        if local == name {
            return body.get(..end);
        }
        rest = body.get(end + 1..)?;
    }
    None
}

/// The script (ISO 15924) of a theme's per-script East Asian font (`a:font/@script`) for an East
/// Asian theme language: a script the tag names first, else Japanese, Korean, or Chinese
/// (Traditional for Taiwan, Hong Kong and Macao, else Simplified).
fn theme_ea_script(lang: &str) -> Option<&'static str> {
    let mut parts = lang.trim().split(['-', '_']);
    let language = parts.next()?;
    let rest: Vec<&str> = parts.collect();
    if let Some(script) = rest.iter().find_map(|p| ["Hans", "Hant", "Jpan", "Hang"].into_iter().find(|s| s.eq_ignore_ascii_case(p))) {
        return Some(script);
    }
    if language.eq_ignore_ascii_case("ja") {
        Some("Jpan")
    } else if language.eq_ignore_ascii_case("ko") {
        Some("Hang")
    } else if language.eq_ignore_ascii_case("zh") {
        Some(if rest.iter().any(|p| ["TW", "HK", "MO"].iter().any(|r| r.eq_ignore_ascii_case(p))) { "Hant" } else { "Hans" })
    } else {
        None
    }
}

/// The East Asian font effective for a run: a `w:eastAsiaTheme` slot takes precedence over a
/// `w:eastAsia` font, an inherited one included. The docx reader resolves a slot into `font_ea`
/// (the theme's face for the document's East Asian script), so a `font_ea` the slot's theme
/// scheme names stands; any other is an inherited named font the slot hides, and the theme's
/// `a:ea` face is used instead. `None` when no font is named.
pub(super) fn east_asian_font<'a>(doc: &'a Document, rc: &'a ResolvedChar) -> Option<&'a str> {
    use wordcraft_doc::props::ThemeFont;
    let named = rc.font_ea.as_deref().filter(|f| !f.trim().is_empty());
    let Some(slot) = rc.font_ea_theme else { return named };
    match slot {
        ThemeFont::MajorEastAsia | ThemeFont::MinorEastAsia => {
            let (ea, names) = theme_ea_faces(doc, slot.is_major(), named);
            if names { named } else { ea }
        }
        ThemeFont::MajorAscii | ThemeFont::MajorHAnsi => Some(doc.settings.major_font.as_str()).filter(|f| !f.trim().is_empty()),
        ThemeFont::MinorAscii | ThemeFont::MinorHAnsi => Some(doc.settings.minor_font.as_str()).filter(|f| !f.trim().is_empty()),
        ThemeFont::MajorBidi | ThemeFont::MinorBidi => None,
    }
}

/// The face Chinese, Japanese and Korean text is drawn in when its East Asian font (`w:eastAsia`)
/// `font_ea` isn't installed and the run's font is `font`; `None` when `font_ea` is installed. As
/// layout draws it: an East Asian font is looked up by name alone (the roman-font rule of
/// [`substitute_face`] is for the run's font), and the text goes to the run's font when it has the
/// characters, else to the first fallback face that does.
pub fn east_asian_substitute_face(doc: &Document, font_ea: &str, font: &str) -> Option<FaceRef> {
    east_asian_substitute_face_with(doc, &crate::FontSubstitutes::default(), font_ea, font)
}

/// [`east_asian_substitute_face`] with the fonts the user picked to show missing fonts in: the
/// run's font and the East Asian font each take their choice.
pub fn east_asian_substitute_face_with(doc: &Document, subs: &crate::FontSubstitutes, font_ea: &str, font: &str) -> Option<FaceRef> {
    if font_ea.trim().is_empty() || !wordcraft_fonts::word::resolve(font_ea, false, false).substituted {
        return None;
    }
    if let Some(chosen) = subs.chosen(font_ea) {
        return Some(wordcraft_fonts::word::resolve(chosen, false, false).face);
    }
    // 日: one ideograph stands for the text, which isn't known yet.
    const IDEOGRAPH: char = '\u{65E5}';
    let primary = wordcraft_fonts::word::resolve(lookup_family(doc, subs, font), false, false).face;
    if primary.covers(IDEOGRAPH) {
        return Some(primary);
    }
    let fallback = wordcraft_fonts::FontDb::global().fallback_for_run(&[IDEOGRAPH], primary.id(), false, false);
    Some(fallback.map_or(primary, |f| FaceRef::of(&f)))
}

/// `font` as [`ParaLayout::substituted`](super::ParaLayout::substituted) records it: a hostile
/// file's font name can be megabytes long, so the first 256 characters. Look names up through
/// this to match it.
pub fn reported_font_name(font: &str) -> &str {
    font.char_indices().nth(256).and_then(|(i, _)| font.get(..i)).unwrap_or(font)
}

/// Whether `c` draws anything: not whitespace, a control, an object's placeholder or a Unicode
/// Default_Ignorable_Code_Point (soft hyphen, zero-width spaces and joiners, bidi controls,
/// variation selectors, Hangul fillers, the BOM, tags…).
pub fn draws_something(c: char) -> bool {
    !c.is_whitespace()
        && !c.is_control()
        && c != OBJ
        && !matches!(c,
            '\u{00AD}' | '\u{034F}' | '\u{061C}' | '\u{115F}'..='\u{1160}' | '\u{17B4}'..='\u{17B5}' | '\u{180B}'..='\u{180F}'
            | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{3164}' | '\u{FE00}'..='\u{FE0F}'
            | '\u{FEFF}' | '\u{FFA0}' | '\u{FFF0}'..='\u{FFF8}' | '\u{1BCA0}'..='\u{1BCA3}' | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0000}'..='\u{E0FFF}')
}

/// The character drawn for `c`: a non-breaking hyphen (U+2011) is the font's own hyphen-minus,
/// with its face, width and line height, as the reference layout draws it; many fonts have no
/// U+2011 glyph, and a fallback face's would make the line taller. Line breaking, offsets and
/// the text itself keep U+2011: only the face choice and the shaping use this.
pub(super) fn drawn_hyphen(c: char) -> char {
    if c == wordcraft_doc::para::NB_HYPHEN { '-' } else { c }
}
