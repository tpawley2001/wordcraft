//! Field results computed at layout time (page numbers) and note numbering.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::number_words::{self, NumberLang};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;
use wordcraft_doc::para::{CodeParas, code_hash};
use wordcraft_doc::section::NumFormat;

/// Context for fields that depend on where text lands.
#[derive(Clone, Debug, Default)]
pub struct FieldCtx {
    /// Current page number (as numbered) and its format.
    pub page: u32,
    pub page_format: NumFormat,
    /// Chapter number followed by the section's separator.
    pub chapter: String,
    pub bookmark_chapters: Arc<HashMap<String, String>>,
    /// Total pages in the document.
    pub pages: u32,
    /// Pages in the current section.
    pub section_pages: u32,
    pub section: u32,
    /// Note part id → its number.
    pub notes: Arc<HashMap<u32, NoteNum>>,
    /// Document title / author for TITLE / AUTHOR fields.
    pub title: Arc<str>,
    pub author: Arc<str>,
    pub filename: Arc<str>,
    pub filepath: Arc<str>,
    /// Body paragraphs for STYLEREF fields in headers and footers, and where the page being
    /// drawn is among them (set only while laying out headers and footers that need it).
    pub styleref: Option<(Arc<crate::styleref::StyleIndex>, crate::styleref::At)>,
    /// Where the body's bookmarks start, for `PAGEREF` in headers and footers: known once the
    /// body is paginated, empty while it is.
    pub bookmark_pages: Arc<BookmarkPages>,
    /// A key for caches standing for `bookmark_pages` (0 when it's empty).
    pub bookmarks_key: u64,
    /// Output ([`crate::LayoutOptions::output_page_refs`]) with `bookmark_pages` found for the
    /// whole document: a `PAGEREF` to a bookmark that is neither there nor in `bookmarks` shows
    /// `bookmark_error` instead of its result. Off while the pages aren't known yet (the first
    /// pass shows the stored results, the closest guess).
    pub output: bool,
    /// The names of all the document's bookmarks, for output (see `output`): one in a story that
    /// `bookmark_pages` doesn't place (a header, a comment) keeps the field's result.
    pub bookmarks: Arc<HashSet<String>>,
    /// What output shows for a `PAGEREF` to a missing bookmark ([`BOOKMARK_NOT_DEFINED`] when
    /// empty).
    pub bookmark_error: Arc<str>,
    /// Where a paragraph runs onto later pages: from text offset `.0` on, its fields are on page
    /// `.1` (ascending offsets). Empty except during the layout of a body paragraph split across
    /// pages, for its later pages (#1352); nothing else laid out meanwhile sees it.
    pub page_from: Vec<(usize, u32)>,
}

/// Bookmark name → the number and number format of the page it starts on.
pub type BookmarkPages = HashMap<String, (u32, NumFormat)>;

/// A footnote's or endnote's number, as its section's options give it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NoteNum {
    pub n: u32,
    pub fmt: NumFormat,
    /// Index of the section (`Document::sections`) its reference is in.
    pub section: usize,
    /// Place among the notes of its kind, in document order.
    pub order: u32,
}

impl FieldCtx {
    /// The mark of note `id` (its number in its format); `fmt` for a note not counted.
    pub fn note_mark(&self, id: u32, fmt: NumFormat) -> String {
        match self.notes.get(&id) {
            Some(n) => n.fmt.format(n.n),
            None => fmt.format(1),
        }
    }
    /// The page a field at text offset `off` of the paragraph being laid out is on.
    pub fn page_at(&self, off: usize) -> u32 {
        self.page_from.iter().rev().find(|(from, _)| *from <= off).map_or(self.page, |(_, page)| *page)
    }
    /// A key for caches: the parts of the context a page-dependent paragraph depends on.
    pub fn page_key(&self) -> (u32, u32, u32, u32, u64, NumFormat, String) {
        (self.page, self.pages, self.section_pages, self.section, self.bookmarks_key, self.page_format, self.chapter.clone())
    }
    /// A key for caches of paragraph `p` with STYLEREF fields (0 when they show their stored
    /// result): a hash of the results its STYLEREF fields have on this page, so an edit to body
    /// text that no STYLEREF shows leaves header paragraphs cached.
    pub fn styleref_key(&self, p: &wordcraft_doc::Paragraph) -> u64 {
        let Some((ix, at)) = &self.styleref else { return 0 };
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for o in &p.objects {
            if let wordcraft_doc::para::InlineObject::Field { instr, .. } = o
                && field_name(instr) == "STYLEREF"
            {
                std::hash::Hash::hash(&ix.eval(instr, *at), &mut h);
            }
        }
        std::hash::Hasher::finish(&h).max(1)
    }
}

/// A section-formatted page number with its resolved chapter prefix.
pub fn page_label(instr: &str, fmt: NumFormat, number: u32, chapter: &str) -> String {
    format!("{chapter}{}", field_number(instr, fmt, number))
}

/// The field's name (first word of the instruction, upper-cased).
pub fn field_name(instr: &str) -> String {
    instr.split_whitespace().next().unwrap_or("").trim_start_matches('=').to_ascii_uppercase()
}

/// One move of an ADVANCE field (ECMA-376 Part 1 §17.16.5.3), points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AdvanceMove {
    /// `\r` (and `\l`, negated): along the line, right positive.
    Right(f32),
    /// `\d` (and `\u`, negated): down, positive down.
    Down(f32),
    /// `\x`: to this distance from the column's left edge.
    X(f32),
    /// `\y`: the line to this distance from the page's top edge.
    Y(f32),
}

/// The largest distance an ADVANCE moves by or to, points (22 in, Word's largest page).
const ADVANCE_LIMIT: f32 = 1584.0;

/// The moves of an ADVANCE field, in the order its switches give them; `None` for other fields.
/// A switch's value may follow it with or without a space (`\r 72`, `\r72`); a switch without a
/// number is left out.
pub fn advance_moves(instr: &str) -> Option<Vec<AdvanceMove>> {
    if field_name(instr) != "ADVANCE" {
        return None;
    }
    let mut words = instr.split_whitespace().skip(1).peekable();
    let mut moves = Vec::new();
    while let Some(w) = words.next() {
        let Some(sw) = w.strip_prefix('\\') else { continue };
        let mut chars = sw.chars();
        let Some(kind) = chars.next().map(|c| c.to_ascii_lowercase()) else { continue };
        let rest = chars.as_str();
        let value = if rest.is_empty() {
            match words.peek() {
                Some(v) if !v.starts_with('\\') => words.next().unwrap_or_default(),
                _ => continue,
            }
        } else {
            rest
        };
        let Ok(n) = value.trim_matches('"').parse::<f32>() else { continue };
        let n = if n.is_finite() { n.clamp(-ADVANCE_LIMIT, ADVANCE_LIMIT) } else { continue };
        moves.push(match kind {
            'r' => AdvanceMove::Right(n),
            'l' => AdvanceMove::Right(-n),
            'd' => AdvanceMove::Down(n),
            'u' => AdvanceMove::Down(-n),
            'x' => AdvanceMove::X(n),
            'y' => AdvanceMove::Y(n),
            _ => continue,
        });
    }
    Some(moves)
}

/// REF and PAGEREF use the hyperlink switch to link their displayed text to the bookmark.
pub(crate) fn reference_link(instr: &str) -> Option<String> {
    let (name, args) = instr.trim_start().split_once(char::is_whitespace)?;
    if !name.eq_ignore_ascii_case("REF") && !name.eq_ignore_ascii_case("PAGEREF") {
        return None;
    }
    let args = args.trim_start();
    let (target, switches) = if let Some(quoted) = args.strip_prefix('"') {
        let end = quoted.find('"')?;
        (quoted.get(..end)?, quoted.get(end + 1..)?)
    } else {
        let end = args.find(|c: char| c.is_whitespace() || c == '\\').unwrap_or(args.len());
        (args.get(..end)?, args.get(end..)?)
    };
    if target.is_empty() {
        return None;
    }
    // Switch arguments can contain quoted backslashes; those are not switches.
    let mut chars = switches.chars().peekable();
    let mut quoted = false;
    while let Some(c) = chars.next() {
        if quoted && c == '\\' {
            chars.next();
        } else if c == '"' {
            quoted = !quoted;
        } else if !quoted
            && c == '\\'
            && chars.next().is_some_and(|s| s.eq_ignore_ascii_case(&'h'))
            && chars.peek().is_none_or(|c| !c.is_alphanumeric())
        {
            return Some(format!("#{target}"));
        }
    }
    None
}

/// The words after each `\*` in a field code, in the order they appear. Quoted text in the code is
/// not a switch (a backslash inside it escapes the next character).
fn general_switches(instr: &str) -> Vec<String> {
    let mut chars = instr.chars().peekable();
    let mut quoted = false;
    let mut words = Vec::new();
    while let Some(c) = chars.next() {
        match c {
            '\\' if quoted => {
                chars.next();
            }
            '"' => quoted = !quoted,
            '\\' if !quoted && chars.peek() == Some(&'*') => {
                chars.next();
                while chars.next_if(|c| c.is_whitespace()).is_some() {}
                let mut word = String::new();
                while let Some(c) = chars.next_if(|c| !c.is_whitespace() && *c != '\\' && *c != '"') {
                    word.push(c);
                }
                words.push(word);
            }
            _ => {}
        }
    }
    words
}

/// Word's result for a field with two picture switches (`\#`, `\@`).
pub const TOO_MANY_PICTURES: &str = "Error! Too many picture switches defined.";
/// Word's result for a field with a picture switch after a `\*` switch.
pub const PICTURE_NOT_FIRST: &str = "Error! Picture switch must be first formatting switch.";

/// The error text Word shows instead of a field's result when its formatting switches are out of
/// order: more than one picture switch (`\#` and `\@` counted together), or a picture switch after
/// a `\*` switch ([MS-OI29500] 2.1.453). Quoted text is not a switch, as in [`general_switches`].
pub fn switch_order_error(instr: &str) -> Option<&'static str> {
    let mut chars = instr.chars();
    let mut quoted = false;
    let mut pictures = 0;
    let mut general = false;
    let mut picture_after_general = false;
    while let Some(c) = chars.next() {
        match c {
            '\\' if quoted => {
                chars.next();
            }
            '"' => quoted = !quoted,
            '\\' => match chars.next() {
                Some('*') => general = true,
                Some('#' | '@') => {
                    pictures += 1;
                    picture_after_general |= general;
                }
                _ => {}
            },
            _ => {}
        }
    }
    if pictures > 1 {
        Some(TOO_MANY_PICTURES)
    } else if picture_after_general {
        Some(PICTURE_NOT_FIRST)
    } else {
        None
    }
}

/// The number format a `\*` switch word names (`roman` lowercase, `ROMAN` and `Roman` uppercase;
/// the other names ignore case).
fn number_format(word: &str) -> Option<NumFormat> {
    Some(match word {
        "roman" => NumFormat::LowerRoman,
        w if w.eq_ignore_ascii_case("roman") => NumFormat::UpperRoman,
        "alphabetic" => NumFormat::LowerLetter,
        w if w.eq_ignore_ascii_case("alphabetic") => NumFormat::UpperLetter,
        w if w.eq_ignore_ascii_case("CardText") => NumFormat::CardinalText,
        w if w.eq_ignore_ascii_case("OrdText") => NumFormat::OrdinalText,
        w if w.eq_ignore_ascii_case("Ordinal") => NumFormat::Ordinal,
        w if w.eq_ignore_ascii_case("Arabic") => NumFormat::Decimal,
        w if w.eq_ignore_ascii_case("ArabicDash") => NumFormat::NumberInDash,
        w if w.eq_ignore_ascii_case("DollarText") => NumFormat::DollarText,
        w if w.eq_ignore_ascii_case("Hex") => NumFormat::Hex,
        // Chinese numerals: counting (一百〇一), legal (壹佰零壹), digit by digit (一〇一).
        w if w.eq_ignore_ascii_case("ChineseNum1") => NumFormat::ChineseCountingThousand,
        w if w.eq_ignore_ascii_case("ChineseNum2") => NumFormat::ChineseLegalSimplified,
        w if w.eq_ignore_ascii_case("ChineseNum3") => NumFormat::IdeographDigital,
        _ => return None,
    })
}

/// The `\* FORMAT` switch value (Arabic, roman, ROMAN, alphabetic, ALPHABETIC, CardText, Ordinal,
/// ArabicDash, DollarText, Hex…); the last format switch wins, as in Word (`\* ArabicDash \* roman`
/// shows roman). `{ PAGE \* ArabicDash }` shows "- 31 -".
pub fn format_switch(instr: &str) -> Option<NumFormat> {
    general_switches(instr).iter().rev().find_map(|w| number_format(w))
}

/// A field's capitalization switch (`\* Upper`, `\* Lower`, `\* Caps`, `\* FirstCap`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CaseSwitch {
    Upper,
    Lower,
    Caps,
    FirstCap,
}

/// The capitalization switches in a field code, in the order they appear.
fn case_switches(instr: &str) -> Vec<CaseSwitch> {
    general_switches(instr)
        .iter()
        .filter_map(|word| match word.to_ascii_lowercase().as_str() {
            "upper" => Some(CaseSwitch::Upper),
            "lower" => Some(CaseSwitch::Lower),
            "caps" => Some(CaseSwitch::Caps),
            "firstcap" => Some(CaseSwitch::FirstCap),
            _ => None,
        })
        .collect()
}

/// [`apply_case_switch`] for a field whose text is in `lang` (a `w:lang` tag such as `tr-TR`), as
/// Word does: in Turkish and Azerbaijani `i` capitalizes to `İ` and `I` lowercases to `ı`; in Greek
/// `\* Upper` drops the accents of the letters it capitalizes (`άλφα` gives "ΑΛΦΑ", `élan` "ELAN"),
/// while capitals already in the text keep theirs. In every language `İ` lowercases to `i`, and
/// `\* Caps` and `\* FirstCap` raise a digraph to its title-case letter (`ǆ` gives `ǅ`).
pub fn apply_case_switch_in(instr: &str, text: String, lang: Option<&str>) -> String {
    let rules = CaseLang::of(lang);
    case_switches(instr).into_iter().fold(text, |text, case| apply_case(text, case, rules))
}

/// `text` with the field's capitalization switches applied in the order they appear, so
/// `\* Lower \* Caps` shows "WEEKLY REPORT" as "Weekly Report". `\* Upper` capitalizes every
/// letter, `\* Lower` makes every letter lowercase, `\* Caps` capitalizes the first letter of each
/// word and lowercases the others (`wEEKLY rEPORT` gives "Weekly Report"), and `\* FirstCap`
/// capitalizes the first letter of the first word and leaves the rest. A word is a run of letters
/// and digits, hyphens, slashes and other punctuation start a new one, and an apostrophe inside a
/// word does not (`o'neil` gives "O'neil"). A letter whose capital is more than one letter (ß)
/// stays as it is. Without a switch, the function returns `text` unchanged. The language-neutral
/// form of [`apply_case_switch_in`].
pub fn apply_case_switch(instr: &str, text: String) -> String {
    apply_case_switch_in(instr, text, None)
}

/// The case rules of a field's language.
#[derive(Clone, Copy, PartialEq, Eq)]
enum CaseLang {
    /// Turkish and Azerbaijani: dotted and dotless i are separate letters.
    Turkic,
    /// Greek: capitals made by `\* Upper` lose their accents.
    Greek,
    Other,
}

impl CaseLang {
    /// The rules for a `w:lang` tag, by its primary subtag.
    fn of(lang: Option<&str>) -> Self {
        let primary = lang.and_then(|l| l.split(['-', '_']).next()).unwrap_or("");
        if primary.eq_ignore_ascii_case("tr") || primary.eq_ignore_ascii_case("az") {
            Self::Turkic
        } else if primary.eq_ignore_ascii_case("el") {
            Self::Greek
        } else {
            Self::Other
        }
    }
}

/// `c` in capitals when that is one letter (ß has no single-letter capital).
fn upper_char(c: char, lang: CaseLang) -> char {
    if lang == CaseLang::Turkic && c == 'i' {
        return '\u{130}';
    }
    let mut up = c.to_uppercase();
    match (up.next(), up.next()) {
        (Some(u), None) => u,
        _ => c,
    }
}

/// `c` as the first letter of a capitalized word: its title-case letter for the digraphs that have
/// one (`ǆ` gives `ǅ`), else its capital.
fn title_char(c: char, lang: CaseLang) -> char {
    match c {
        '\u{1C4}'..='\u{1C6}' => '\u{1C5}',
        '\u{1C7}'..='\u{1C9}' => '\u{1C8}',
        '\u{1CA}'..='\u{1CC}' => '\u{1CB}',
        '\u{1F1}'..='\u{1F3}' => '\u{1F2}',
        _ => upper_char(c, lang),
    }
}

/// `c` in lowercase when that is one letter; `İ` is `i` (`ı` in Turkish, where `I` is `ı` too).
fn lower_char(c: char, lang: CaseLang) -> char {
    match (c, lang) {
        ('I', CaseLang::Turkic) => return '\u{131}',
        ('\u{130}', _) => return 'i',
        _ => {}
    }
    let mut low = c.to_lowercase();
    match (low.next(), low.next()) {
        (Some(l), None) => l,
        _ => c,
    }
}

/// `text` in capitals; in Greek a letter that was not a capital loses its accents and other marks.
fn upper_text(text: &str, lang: CaseLang) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        let u = upper_char(c, lang);
        if lang == CaseLang::Greek && u != c {
            let bare: String = std::iter::once(u).nfd().filter(|m| !is_combining_mark(*m)).collect();
            out.extend(bare.nfc());
        } else {
            out.push(u);
        }
    }
    out
}

fn is_apostrophe(c: char) -> bool {
    matches!(c, '\'' | '\u{2019}')
}

/// Whether the character at `i` starts a word: nothing before it, or something other than a letter,
/// a digit or an apostrophe that follows one.
fn starts_word(chars: &[char], i: usize) -> bool {
    let before = |back: usize| i.checked_sub(back).and_then(|at| chars.get(at)).copied();
    match before(1) {
        None => true,
        Some(c) if c.is_alphanumeric() => false,
        Some(c) if is_apostrophe(c) => !before(2).is_some_and(char::is_alphanumeric),
        Some(_) => true,
    }
}

/// `text` with one capitalization switch applied (see [`apply_case_switch_in`]).
fn apply_case(text: String, case: CaseSwitch, lang: CaseLang) -> String {
    match case {
        CaseSwitch::Upper => upper_text(&text, lang),
        CaseSwitch::Lower => text.chars().map(|c| lower_char(c, lang)).collect(),
        CaseSwitch::Caps => {
            let chars: Vec<char> = text.chars().collect();
            chars
                .iter()
                .enumerate()
                .map(|(i, &c)| if c.is_alphabetic() && starts_word(&chars, i) { title_char(c, lang) } else { lower_char(c, lang) })
                .collect()
        }
        CaseSwitch::FirstCap => {
            // The first letter, digit or apostrophe decides: only a letter is raised.
            let mut raised = false;
            text.chars()
                .map(|c| {
                    let first = !raised && (c.is_alphanumeric() || is_apostrophe(c));
                    raised |= first;
                    if first { title_char(c, lang) } else { c }
                })
                .collect()
        }
    }
}

/// What Word shows for a number a `\*` format can't write.
pub const NUMBER_FORMAT_ERROR: &str = "Error! Number cannot be represented in specified format.";

/// The largest number cardinal, ordinal and dollar text write in words.
const MAX_TEXT_NUMBER: u32 = 999_999;

/// Formats `n` in `fmt` as a field shows it (see [`field_value`]).
pub fn field_number(instr: &str, fmt: NumFormat, n: u32) -> String {
    field_value(instr, fmt, f64::from(n))
}

/// [`field_value`] for a field whose result is in `lang` (a `w:lang` tag such as `de-DE`):
/// `\* CardText`, `\* OrdText`, `\* Ordinal` and `\* DollarText` write German, French, Spanish,
/// Italian, Dutch, Portuguese and Swedish words as Word does (see [`crate::number_words`]), with the
/// same ranges, rounding and error text. Any other language, or `None`, writes English.
pub fn field_value_in(instr: &str, fmt: NumFormat, value: f64, lang: Option<&str>) -> String {
    let Some(lang) = lang.and_then(NumberLang::from_tag) else {
        return field_value(instr, fmt, value);
    };
    let text = match fmt {
        NumFormat::DollarText => dollar_parts(value).map(|(whole, cents)| number_words::dollar(lang, whole, cents)),
        NumFormat::CardinalText => text_number(fmt, value).map(|n| number_words::cardinal(lang, n)),
        NumFormat::OrdinalText => text_number(fmt, value).map(|n| number_words::ordinal(lang, n)),
        NumFormat::Ordinal => whole_number(fmt, value).map(|n| number_words::ordinal_number(lang, n)),
        _ => return field_value(instr, fmt, value),
    };
    apply_case_switch(instr, text.unwrap_or_else(|| NUMBER_FORMAT_ERROR.to_string()))
}

/// `value` rounded as a `\*` format writes it (see [`field_value`]), or `None` when it can't.
fn whole_number(fmt: NumFormat, value: f64) -> Option<i64> {
    // Word rounds half away from zero, except that a fraction between a half and one is an error.
    let size = value.abs();
    let bounded_format = !matches!(fmt, NumFormat::Decimal | NumFormat::NumberInDash | NumFormat::Ordinal);
    if !size.is_finite() || (bounded_format && size > 1e15) || (0.5..1.0).contains(&size) {
        return None;
    }
    let rounded = value.round();
    // `i64::MAX as f64` rounds up to 2^63, so use an exclusive upper bound.
    if rounded < i64::MIN as f64 || rounded >= -(i64::MIN as f64) {
        return None;
    }
    Some(rounded as i64)
}

/// `value` rounded for cardinal or ordinal text, which write 0 to 999,999.
fn text_number(fmt: NumFormat, value: f64) -> Option<u32> {
    whole_number(fmt, value).and_then(|n| u32::try_from(n).ok()).filter(|n| *n <= MAX_TEXT_NUMBER)
}

/// Formats `value` in `fmt` as a field shows it, then applies the field's capitalization switches
/// (`\* CardText \* Caps` shows "Twenty-One", every hyphen-separated part capitalized). A format writes a whole number, so `value` is rounded
/// first (2.5 gives 3, -2.5 gives -3); one between 0.5 and 1 in size, or past the format's range,
/// shows [`NUMBER_FORMAT_ERROR`] instead. As Word writes them: cardinal and ordinal text for 0 to
/// 999,999 in lowercase (`\* CardText` shows "twenty-one"), roman numerals for 1 to 32,767 and
/// letters for 1 to 780 (0 shows a space), `\* Hex` uppercase hexadecimal digits for 0 to 65,535
/// (`1CA`), `\* DollarText` as [`dollar_text`] does, and `\* Arabic`, `\* ArabicDash` and
/// `\* Ordinal` any number.
pub fn field_value(instr: &str, fmt: NumFormat, value: f64) -> String {
    let text = value_text(fmt, value).unwrap_or_else(|| NUMBER_FORMAT_ERROR.to_string());
    apply_case_switch(instr, text)
}

fn value_text(fmt: NumFormat, value: f64) -> Option<String> {
    if fmt == NumFormat::DollarText {
        return dollar_text(value);
    }
    let n = whole_number(fmt, value)?;
    let in_range = |max: u32| u32::try_from(n).ok().filter(|n| *n <= max);
    match fmt {
        // The field words, not the list label (which caps the first letter only and has Word's
        // list quirks).
        NumFormat::CardinalText => in_range(MAX_TEXT_NUMBER).map(|n| wordcraft_doc::section::cardinal_text(n).to_lowercase()),
        NumFormat::OrdinalText => in_range(MAX_TEXT_NUMBER).map(|n| wordcraft_doc::section::ordinal_text(n).to_lowercase()),
        NumFormat::LowerRoman | NumFormat::UpperRoman => in_range(32_767).map(|n| if n == 0 { " ".into() } else { fmt.format(n) }),
        NumFormat::LowerLetter | NumFormat::UpperLetter => in_range(780).map(|n| if n == 0 { " ".into() } else { fmt.format(n) }),
        NumFormat::Hex => in_range(65_535).map(|n| format!("{n:X}")),
        NumFormat::Decimal => Some(n.to_string()),
        NumFormat::NumberInDash => Some(format!("- {n} -")),
        NumFormat::Ordinal => {
            let abs = n.unsigned_abs();
            let suffix = match (abs % 100, abs % 10) {
                (11..=13, _) => "th",
                (_, 1) => "st",
                (_, 2) => "nd",
                (_, 3) => "rd",
                _ => "th",
            };
            Some(format!("{}{}{}", if n < 0 { "-" } else { "" }, abs, suffix))
        }
        _ => in_range(u32::MAX).map(|n| fmt.format(n)),
    }
}

/// `value` as `\* DollarText` writes it, before any capitalization switch: the whole part (cut off,
/// not rounded) in lowercase cardinal text, "and", and the first two decimals of its size, rounded
/// in decimal, over 100 (14.555 gives "fourteen and 56/100", -0.5 "zero and 50/100"). Decimals that
/// round up to 100 show 00 without adding to the whole part (1.995 gives "one and 00/100").
/// `None` for NaN, or for a whole part below 0 or past 999,999 (shown as [`NUMBER_FORMAT_ERROR`]).
pub fn dollar_text(value: f64) -> Option<String> {
    // `whole` is within 0..=999,999.
    dollar_parts(value).map(|(whole, cents)| format!("{} and {cents:02}/100", NumFormat::CardinalText.format(whole).to_lowercase()))
}

/// The whole part and cents `\* DollarText` writes for `value` (see [`dollar_text`]).
fn dollar_parts(value: f64) -> Option<(u32, u32)> {
    let whole = value.trunc();
    if !value.is_finite() || !(0.0..=f64::from(MAX_TEXT_NUMBER)).contains(&whole) {
        return None;
    }
    let digits = value.abs().to_string();
    let mut decimals = digits.split_once('.').map_or("", |(_, d)| d).chars().map(|c| c.to_digit(10).unwrap_or(0));
    let first_two = decimals.next().unwrap_or(0) * 10 + decimals.next().unwrap_or(0);
    let cents = (first_two + u32::from(decimals.next().unwrap_or(0) >= 5)) % 100;
    // `whole` is within 0..=999,999 here.
    Some((whole as u32, cents))
}

/// The text argument of a field such as `TITLE "Quarterly report"`: the quoted text after the
/// field's name, where a backslash makes the next character plain (`"x \* Upper"` is x * Upper), or
/// one word without quotes. `None` when a switch (or nothing) follows the name.
pub fn text_argument(instr: &str) -> Option<String> {
    let rest = instr.trim_start().split_once(char::is_whitespace)?.1.trim_start();
    let mut chars = rest.chars();
    match chars.next()? {
        '"' => {
            let mut text = String::new();
            while let Some(c) = chars.next() {
                match c {
                    '"' => break,
                    '\\' => text.extend(chars.next()),
                    c => text.push(c),
                }
            }
            Some(text)
        }
        '\\' => None,
        _ => Some(rest.split_whitespace().next().unwrap_or_default().to_string()),
    }
}

/// The light grey behind a field shown as its code.
pub const FIELD_SHADING: wordcraft_doc::props::Rgb = wordcraft_doc::props::Rgb(0xD9, 0xD9, 0xD9);

/// What a field shows in code view: its instruction in braces, `{ PAGE }`.
pub fn field_code_text(instr: &str) -> String {
    format!("{{ {} }}", instr.trim())
}

/// Display text for a field and whether it depends on the page it lands on.
pub fn field_text(instr: &str, result: &str, ctx: &FieldCtx) -> (String, bool) {
    field_text_on(instr, result, ctx, ctx.page)
}

/// Display text for a field on page `page` (see [`field_text`]).
pub fn field_text_on(instr: &str, result: &str, ctx: &FieldCtx, page: u32) -> (String, bool) {
    field_text_in(instr, result, ctx, page, None)
}

/// [`field_text_on`] for a field in a run of language `lang`, which its capitalization switches
/// follow (see [`apply_case_switch_in`]).
pub fn field_text_in(instr: &str, result: &str, ctx: &FieldCtx, page: u32, lang: Option<&str>) -> (String, bool) {
    let name = field_name(instr);
    // A computed result with its formatting switches out of order shows Word's error instead.
    if let Some(error) = switch_order_error(instr) {
        match name.as_str() {
            "PAGE" | "NUMPAGES" | "SECTIONPAGES" | "SECTION" | "PAGEREF" | "STYLEREF" => return (error.to_string(), true),
            "TITLE" | "AUTHOR" | "FILENAME" if result.is_empty() => return (error.to_string(), false),
            _ => {}
        }
    }
    let fmt = format_switch(instr);
    match name.as_str() {
        "PAGE" => (page_label(instr, fmt.unwrap_or(ctx.page_format), page, &ctx.chapter), true),
        "NUMPAGES" => (field_number(instr, fmt.unwrap_or(NumFormat::Decimal), ctx.pages), true),
        "SECTIONPAGES" => (field_number(instr, fmt.unwrap_or(NumFormat::Decimal), ctx.section_pages), true),
        "SECTION" => (field_number(instr, fmt.unwrap_or(NumFormat::Decimal), ctx.section), true),
        "PAGEREF" => match pageref_page(instr, ctx) {
            Some((n, page_format)) => {
                let chapter = pageref_target(instr).and_then(|target| ctx.bookmark_chapters.get(target)).map(String::as_str).unwrap_or("");
                (page_label(instr, fmt.unwrap_or(page_format), n, chapter), true)
            }
            // Printed or exported, a reference to a bookmark the document lacks shows Word's
            // error (measured in Word for Windows).
            None if ctx.output
                && !has_switch(instr, 'p')
                && pageref_target(instr).is_some_and(|t| !ctx.bookmark_pages.contains_key(t) && !ctx.bookmarks.contains(t)) =>
            {
                let text = if ctx.bookmark_error.is_empty() { BOOKMARK_NOT_DEFINED } else { &ctx.bookmark_error };
                (text.to_string(), true)
            }
            None => (result.to_string(), false),
        },
        "TITLE" if result.is_empty() => (apply_case_switch_in(instr, text_argument(instr).unwrap_or_else(|| ctx.title.to_string()), lang), false),
        "AUTHOR" if result.is_empty() => (apply_case_switch_in(instr, text_argument(instr).unwrap_or_else(|| ctx.author.to_string()), lang), false),
        "FILENAME" if result.is_empty() => {
            let text = if has_switch(instr, 'p') && !ctx.filepath.is_empty() {
                ctx.filepath.to_string()
            } else if !ctx.filename.is_empty() {
                ctx.filename.to_string()
            } else {
                "Document1".into()
            };
            (apply_case_switch_in(instr, text, lang), false)
        }
        "SYMBOL" => (symbol_field_text(instr, result), false),
        // GOTOBUTTON and MACROBUTTON show the text in their code, whatever result is stored.
        "GOTOBUTTON" | "MACROBUTTON" => (button_display_text(instr).unwrap_or_default(), false),
        // ASK and SET only assign text to a bookmark: they never show a result (ECMA-376 §17.16.5).
        "ASK" | "SET" => (String::new(), false),
        "STYLEREF" => match &ctx.styleref {
            Some((ix, at)) => (ix.eval_in(instr, *at, lang), true),
            None => (result.to_string(), false),
        },
        _ => (result.to_string(), false),
    }
}

/// Word's text for a DOCPROPERTY field whose name is neither a custom property nor a built-in one.
pub const UNKNOWN_DOC_PROPERTY: &str = "Error! Unknown document property name.";

/// Word's built-in property names a DOCPROPERTY field accepts (lower case). A name built from
/// nested page fields that lands on one keeps the field's stored result in layout: Update Field
/// works those out.
const BUILT_IN_DOC_PROPERTIES: [&str; 26] = [
    "title",
    "subject",
    "author",
    "keywords",
    "comments",
    "category",
    "lastsavedby",
    "revisionnumber",
    "company",
    "manager",
    "hyperlinkbase",
    "createtime",
    "lastsavedtime",
    "lastprinted",
    "words",
    "characters",
    "characterswithspaces",
    "paragraphs",
    "pages",
    "bytes",
    "lines",
    "nameofapplication",
    "odmadocid",
    "security",
    "template",
    "totaleditingtime",
];

/// The property name of a `DOCPROPERTY` field: the word (or quoted text) after the field name,
/// before any switch (`DOCPROPERTY "Project Name" \* MERGEFORMAT`).
pub fn doc_property_arg(instr: &str) -> Option<String> {
    let rest = instr.trim().split_once(char::is_whitespace)?.1.trim_start();
    let name = match rest.strip_prefix('"') {
        Some(q) => q.split('"').next().unwrap_or(""),
        None => rest.split([' ', '\\']).next().unwrap_or(""),
    };
    (!name.is_empty()).then(|| name.to_string())
}

/// Is this nested field's text different from page to page?
fn page_dependent_nested(instr: &str) -> bool {
    matches!(field_name(instr).as_str(), "PAGE" | "NUMPAGES" | "SECTIONPAGES" | "SECTION")
}

/// The names of the nested PAGE, NUMPAGES, SECTIONPAGES and SECTION fields in the property name
/// of field `o`, when it is an unlocked DOCPROPERTY field whose code is unedited since it was read
/// (see [`doc_property_on_page`]); empty for any other object.
pub fn doc_property_page_fields(o: &wordcraft_doc::para::InlineObject) -> Vec<String> {
    let wordcraft_doc::para::InlineObject::Field { instr, locked: false, code_paras: Some(code), .. } = o else { return Vec::new() };
    if field_name(instr) != "DOCPROPERTY" || code.code != code_hash(instr) || code.nested_len.len() != code.nested.len() {
        return Vec::new();
    }
    code.nested.iter().map(|n| field_name(&n.instr)).filter(|n| matches!(n.as_str(), "PAGE" | "NUMPAGES" | "SECTIONPAGES" | "SECTION")).collect()
}

/// The code of a field read with nested fields (`code`), with the stored text of each nested
/// PAGE, NUMPAGES, SECTIONPAGES and SECTION field replaced by its text on page `page`. `None` when
/// the code has no such nested field, was edited since it was read, or its nested fields don't
/// fit it.
fn code_on_page(instr: &str, code: &CodeParas, ctx: &FieldCtx, page: u32) -> Option<String> {
    if code.code != code_hash(instr) || code.nested_len.len() != code.nested.len() || !code.nested.iter().any(|n| page_dependent_nested(&n.instr)) {
        return None;
    }
    let mut out = String::with_capacity(instr.len() + 8);
    let mut from = 0usize;
    for (nested, &len) in code.nested.iter().zip(&code.nested_len) {
        let end = nested.at.checked_add(len)?;
        if nested.at < from {
            return None;
        }
        out.push_str(instr.get(from..nested.at)?);
        let stored = instr.get(nested.at..end)?;
        if page_dependent_nested(&nested.instr) {
            out.push_str(&field_text_on(&nested.instr, stored, ctx, page).0);
        } else {
            out.push_str(stored);
        }
        from = end;
    }
    out.push_str(instr.get(from..)?);
    Some(out)
}

/// What an unlocked DOCPROPERTY field whose property name holds a nested PAGE, NUMPAGES,
/// SECTIONPAGES or SECTION field shows on page `page`: the custom property its name has there
/// (with the field's `\*` case switches), or Word's [`UNKNOWN_DOC_PROPERTY`] when there is no
/// property of that name (measured with Microsoft 365 Word, storytold/wordcraft#7639). `None` for
/// any other field, and for a name that is one of Word's built-in properties (the field keeps its
/// stored result).
pub fn doc_property_on_page(doc: &wordcraft_doc::Document, instr: &str, code: Option<&CodeParas>, ctx: &FieldCtx, page: u32) -> Option<String> {
    if field_name(instr) != "DOCPROPERTY" {
        return None;
    }
    let shown = code_on_page(instr, code?, ctx, page)?;
    let name = doc_property_arg(&shown)?;
    if let Some(v) = doc.custom_prop(&name) {
        return Some(apply_case_switch(instr, v.to_string()));
    }
    let key = name.trim().to_ascii_lowercase();
    if BUILT_IN_DOC_PROPERTIES.contains(&key.as_str()) {
        return None;
    }
    Some(UNKNOWN_DOC_PROPERTY.to_string())
}

/// What a field that may be `locked` shows on page `page`: [`field_text_on`], except that a locked
/// `SYMBOL` field shows its stored result, as updating keeps it. Layout, unlink and Find all read
/// fields through this, so unlinking writes what is on screen.
pub fn shown_field_text(instr: &str, result: &str, locked: bool, ctx: &FieldCtx, page: u32) -> (String, bool) {
    shown_field_text_in(instr, result, locked, ctx, page, None)
}

/// [`shown_field_text`] for a field in a run of language `lang` (see [`field_text_in`]).
pub fn shown_field_text_in(instr: &str, result: &str, locked: bool, ctx: &FieldCtx, page: u32, lang: Option<&str>) -> (String, bool) {
    if locked && field_name(instr) == "SYMBOL" {
        return (result.to_string(), false);
    }
    field_text_in(instr, result, ctx, page, lang)
}

/// The display text of a `GOTOBUTTON` or `MACROBUTTON` field (ECMA-376 Part 1 §17.16.5.24,
/// §17.16.5.34); `None` for any other field.
pub fn button_display_text(instr: &str) -> Option<String> {
    let rest = instr.trim_start();
    let name = rest.split_whitespace().next()?;
    if !name.eq_ignore_ascii_case("GOTOBUTTON") && !name.eq_ignore_ascii_case("MACROBUTTON") {
        return None;
    }
    // The destination or macro name is the second word; the display text is everything after it.
    // General switches before either are skipped, not applied.
    let after_name = skip_general_switches(rest.get(name.len()..)?);
    let target = after_name.split_whitespace().next().unwrap_or("");
    let text = skip_general_switches(after_name.get(target.len()..).unwrap_or("")).trim();
    // A single quoted string shows without its quotes.
    let text = match text.strip_prefix('"').and_then(|t| t.strip_suffix('"')) {
        Some(inner) if !inner.contains('"') => inner,
        _ => text,
    };
    Some(text.to_string())
}

/// `s` without its leading white space and any run of general switches (ECMA-376 Part 1
/// §17.16.4.3) at its start: `\*`, `\#` and `\@` with one argument (attached or after spaces;
/// a quoted argument runs to its closing quote) and `\!` alone.
fn skip_general_switches(s: &str) -> &str {
    let mut s = s.trim_start();
    loop {
        let Some(after) = s.strip_prefix('\\') else { return s };
        let mut chars = after.chars();
        match chars.next() {
            Some('!') if chars.next().is_none_or(char::is_whitespace) => s = after.get(1..).unwrap_or("").trim_start(),
            Some('*' | '#' | '@') => {
                let arg = after.get(1..).unwrap_or("").trim_start();
                let rest = match arg.strip_prefix('"') {
                    Some(quoted) => quoted.find('"').and_then(|i| quoted.get(i + 1..)).unwrap_or(""),
                    None => arg.find(char::is_whitespace).and_then(|i| arg.get(i..)).unwrap_or(""),
                };
                s = rest.trim_start();
            }
            _ => return s,
        }
    }
}

/// The words of a field instruction: quoted text is one word (without its quotes) and a
/// backslash starts a new word (`\f"Symbol"` is `\f`, `Symbol`).
fn instr_words(instr: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut chars = instr.chars();
    while let Some(c) = chars.next() {
        if c == '"' {
            if !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
            words.push(chars.by_ref().take_while(|c| *c != '"').collect());
        } else if c.is_whitespace() || c == '\\' {
            if !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
            if c == '\\' {
                word.push(c);
            }
        } else {
            word.push(c);
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

/// The character a `SYMBOL` field shows (ECMA-376 Part 1 §17.16.5.61): the code is decimal or
/// `0x` hexadecimal (a negative decimal code down to -32768 is a signed 16-bit one, as older
/// converters wrote codes above 0x7FFF: -3913 is 0xF0B7); in a symbol font (`\f`) it is a font
/// code (0x20–0xFF, or its private-use form 0xF020–0xF0FF) shown as its Unicode equivalent, or
/// nothing when it has none. Otherwise `\u` reads it as Unicode (Word shows nothing outside the
/// Basic Multilingual Plane: a larger code keeps its low 16 bits), `\j` as one Shift-JIS
/// character and the default (`\a` ANSI) as Windows-1252. Control characters other than tab show
/// nothing. `\s` and `\h` only change size.
pub fn symbol_text(instr: &str) -> String {
    symbol_code_text(instr, &instr_words(instr)).unwrap_or_else(String::from)
}

/// What a `SYMBOL` field whose stored result is `result` shows: [`symbol_text`], except that a
/// field naming a font with no symbol table here (`\f "MT Extra"`, Marlett, ZapfDingbats) whose
/// code gives no character keeps a stored result, which was made with that font at hand. Without
/// a font, Word shows `###` for an unreadable code whatever result is stored.
pub fn symbol_field_text(instr: &str, result: &str) -> String {
    let words = instr_words(instr);
    match symbol_code_text(instr, &words) {
        Ok(text) => text,
        Err(_) if !result.is_empty() && symbol_font_arg(&words).is_some_and(|f| !wordcraft_doc::symbol_fonts::is_symbol_font(f)) => {
            result.to_string()
        }
        Err(shown) => shown.to_string(),
    }
}

/// The font a `SYMBOL` field's `\f` switch names.
fn symbol_font_arg(words: &[String]) -> Option<&String> {
    words.iter().position(|w| w.eq_ignore_ascii_case("\\f")).and_then(|i| words.get(i + 1)).filter(|w| !w.starts_with('\\'))
}

/// A `SYMBOL` field's code: decimal, `0x` hexadecimal, or a negative decimal read as a signed
/// 16-bit number (-32768..=-1 is 0x8000..=0xFFFF).
fn symbol_code(word: &str) -> Option<u32> {
    if let Some(hex) = word.strip_prefix("0x").or_else(|| word.strip_prefix("0X")) {
        return u32::from_str_radix(hex, 16).ok();
    }
    if word.starts_with('-') {
        return word.parse::<i32>().ok().filter(|n| (-0x8000..=-1).contains(n)).and_then(|n| u32::try_from(n + 0x1_0000).ok());
    }
    word.parse::<u32>().ok()
}

/// The text a `SYMBOL` field's code gives (see [`symbol_text`]): `Err` when it gives no character,
/// with what is shown then (`###` for a code that can't be read or is too large, nothing for one
/// the font or encoding has no character for). Code 0 and control codes show nothing on purpose.
fn symbol_code_text(instr: &str, words: &[String]) -> Result<String, &'static str> {
    let code = words.get(1).filter(|w| !w.starts_with('\\')).and_then(|w| symbol_code(w));
    let Some(mut code) = code else { return Err("###") };
    let unicode = has_switch(instr, 'u');
    if unicode {
        code &= 0xFFFF;
    }
    // A raw CR or LF would end up in paragraph text when the field is unlinked.
    let control = |c: char| c != '\t' && ('\0'..='\u{1f}').contains(&c);
    if code == 0 || char::from_u32(code).is_some_and(control) {
        return Ok(String::new());
    }
    let symbol_font = symbol_font_arg(words).filter(|f| wordcraft_doc::symbol_fonts::is_symbol_font(f));
    let shown = match symbol_font {
        // A font code is never a soft hyphen: look it up through its private-use form so Symbol
        // 0xAD is its up arrow like every other code.
        Some(font) if code <= 0xFF || (0xF020..=0xF0FF).contains(&code) => {
            char::from_u32(0xF000 | (code & 0xFF)).and_then(|c| wordcraft_doc::symbol_fonts::symbol_char(font, c))
        }
        Some(_) if unicode => None,
        _ if has_switch(instr, 'j') => shift_jis(code),
        _ if code > 0xFF && !unicode => return Err("###"),
        _ if unicode => char::from_u32(code),
        _ => match code {
            0x80..=0x9F => windows_1252(code),
            _ => char::from_u32(code),
        },
    };
    match shown {
        Some(c) if control(c) => Ok(String::new()),
        Some(c) => Ok(c.to_string()),
        None => Err(""),
    }
}

/// The one character the Shift-JIS code `code` (one byte, or two with the lead byte high) stands
/// for; `None` when it is not exactly one valid character.
fn shift_jis(code: u32) -> Option<char> {
    // Word shows 0x5C and 0x7E as the ASCII backslash and tilde, not as Shift-JIS's yen sign and
    // overline.
    if code == 0x5C || code == 0x7E {
        return char::from_u32(code);
    }
    let bytes: Vec<u8> = match code {
        0..=0xFF => vec![u8::try_from(code).ok()?],
        0x100..=0xFFFF => u16::try_from(code).ok()?.to_be_bytes().to_vec(),
        _ => return None,
    };
    let (text, had_errors) = encoding_rs::SHIFT_JIS.decode_without_bom_handling(&bytes);
    if had_errors {
        return None;
    }
    let mut chars = text.chars();
    chars.next().filter(|_| chars.next().is_none())
}

/// The character Windows-1252 puts at `code` in 0x80..=0x9F (`None` for its five unused codes).
fn windows_1252(code: u32) -> Option<char> {
    const HIGH: [u32; 32] = [
        0x20AC, 0, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, // 0x80
        0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0, 0x017D, 0, // 0x88
        0, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, // 0x90
        0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0, 0x017E, 0x0178, // 0x98
    ];
    let i = usize::try_from(code.checked_sub(0x80)?).ok()?;
    HIGH.get(i).copied().filter(|u| *u != 0).and_then(char::from_u32)
}

/// What Word prints for a `PAGEREF` to a bookmark the document doesn't have, in English (Word
/// prints it in its interface language: see [`crate::LayoutOptions::bookmark_error`]).
pub const BOOKMARK_NOT_DEFINED: &str = "Error! Bookmark not defined.";

/// Extract the bookmark target from a `PAGEREF` instruction.
fn pageref_target(instr: &str) -> Option<&str> {
    let mut parts = instr.split_whitespace();
    let name = parts.next()?;
    let after_name = &instr[instr.find(name)? + name.len()..];
    let trimmed = after_name.trim_start();
    if let Some(rest) = trimmed.strip_prefix('"') {
        let bookmark = rest.split('"').next()?;
        if !bookmark.is_empty() {
            return Some(bookmark);
        }
    }
    let word = parts.next()?;
    let target = word.split('\\').next().unwrap_or("").trim_matches('"');
    if !target.is_empty() {
        return Some(target);
    }
    None
}

/// The page a `PAGEREF` field's bookmark starts on, when known (see
/// [`FieldCtx::bookmark_pages`]) and the field shows its number (`\p` shows "above" or "below").
fn pageref_page(instr: &str, ctx: &FieldCtx) -> Option<(u32, NumFormat)> {
    let target = pageref_target(instr)?;
    if has_switch(instr, 'p') {
        return None;
    }
    ctx.bookmark_pages.get(target).copied()
}

/// Whether `instr` has the one-letter switch `\sw`, also run together with another (`\p\h`).
fn has_switch(instr: &str, sw: char) -> bool {
    instr.split('\\').skip(1).any(|s| {
        let mut chars = s.chars();
        chars.next().is_some_and(|c| c.eq_ignore_ascii_case(&sw)) && chars.next().is_none_or(|c| !c.is_alphanumeric())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ADVANCE values are read in order, with or without a space, and clamped to Word's 1584 pt
    /// page limit; a switch without a number is left out.
    #[test]
    fn advance_moves_read_and_clamp() {
        assert_eq!(advance_moves(r"ADVANCE \r 1e9 \u7.5 \x"), Some(vec![AdvanceMove::Right(1584.0), AdvanceMove::Down(-7.5)]));
        assert_eq!(advance_moves(r"advance \l 20 \y NaN \d -3"), Some(vec![AdvanceMove::Right(-20.0), AdvanceMove::Down(-3.0)]));
        assert_eq!(advance_moves("PAGE"), None);
    }

    /// Huge ADVANCE moves lay out: a `\y` past the page bottom lets its line go on to the next
    /// page and no further, and nothing loops or makes a giant page.
    #[test]
    fn hostile_advance_values_lay_out() {
        use wordcraft_doc::{Document, InlineObject, Paragraph, para_block};
        crate::test_fonts();
        for instr in [r"\y 1e30", r"\d 1e30", r"\u 1e30 \r -1e30", r"\x NaN \y inf", r"\r", r"\y 700 \y 700"] {
            let mut d = Document::new();
            d.body = ["Top", "Alpha Bravo Charlie", "Next"]
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    let mut p = Paragraph::new();
                    p.text.push_str(t);
                    p.runs.push(wordcraft_doc::Run { len: t.len(), props: Default::default() });
                    if i == 1 {
                        for at in [12, 6] {
                            let f = InlineObject::Field {
                                instr: format!("ADVANCE {instr}"),
                                result: String::new(),
                                locked: false,
                                dirty: false,
                                code: false,
                                form: String::new(),
                                code_paras: None,
                            };
                            p.insert_object(at, f, &Default::default()).expect("insert");
                        }
                    }
                    para_block(p)
                })
                .collect();
            let l = crate::layout(&d, &mut crate::LayoutCache::new(), &crate::LayoutOptions::default());
            assert!((1..=3).contains(&l.pages.len()), "{instr}: {} pages", l.pages.len());
            for page in &l.pages {
                for g in crate::display::page_display(&d, page, &Default::default()).iter().filter_map(|d| match d {
                    crate::display::Draw::Glyphs { glyphs, .. } => Some(glyphs),
                    _ => None,
                }) {
                    assert!(g.iter().all(|g| g.1.is_finite() && g.2.abs() < 4000.0), "{instr}: glyphs {g:?}");
                }
            }
        }
    }

    #[test]
    fn ref_link_switches() {
        crate::test_fonts();
        for instr in [r"REF mark\w\h", r#" REF "mark" \h"#, "REF\tmark \\H"] {
            assert_eq!(reference_link(instr).as_deref(), Some("#mark"), "{instr}");
        }
        for instr in ["", "REF", r"REF \h", r#"REF "" \h"#, r#"REF "mark \h"#, r"REF mark \hidden", r"NOTEREF mark \h", r#"REF mark \d "\h""#] {
            assert_eq!(reference_link(instr), None, "{instr}");
        }
    }

    #[test]
    fn filename_field() {
        let ctx = FieldCtx { filename: "report.docx".into(), filepath: "/home/user/docs/report.docx".into(), ..Default::default() };
        assert_eq!(field_text("FILENAME", "", &ctx), ("report.docx".into(), false));
        assert_eq!(field_text(r"FILENAME \p", "", &ctx), ("/home/user/docs/report.docx".into(), false));
        assert_eq!(field_text(r"FILENAME \* MERGEFORMAT", "", &ctx), ("report.docx".into(), false));
        assert_eq!(field_text("FILENAME", "cached.docx", &ctx), ("cached.docx".into(), false));

        let def_ctx = FieldCtx::default();
        assert_eq!(field_text("FILENAME", "", &def_ctx), ("Document1".into(), false));
        assert_eq!(field_text(r"FILENAME \p", "", &def_ctx), ("Document1".into(), false));
    }

    /// A page number drawn by layout shows Word's error when its picture switch follows `\*` or
    /// is not the only one; a quoted `\*` is not a switch, and `\*` after the picture is fine.
    #[test]
    fn page_number_with_switches_out_of_order_shows_words_error() {
        let ctx = FieldCtx { page: 4, pages: 12, ..Default::default() };
        assert_eq!(field_text(r#"PAGE \* roman \# "0""#, "", &ctx).0, PICTURE_NOT_FIRST);
        assert_eq!(field_text(r#"NUMPAGES \# "0" \@ "d""#, "", &ctx).0, TOO_MANY_PICTURES);
        assert_ne!(field_text(r#"PAGE \# "0" \* roman"#, "", &ctx).0, PICTURE_NOT_FIRST);
        assert_eq!(switch_order_error(r#"QUOTE "a \* b" \@ "d""#), None);
    }

    #[test]
    fn page_fields() {
        crate::test_fonts();
        let ctx = FieldCtx { page: 4, pages: 12, ..Default::default() };
        assert_eq!(field_text("PAGE", "", &ctx), ("4".into(), true));
        assert_eq!(field_text(" PAGE \\* ROMAN ", "", &ctx).0, "IV");
        assert_eq!(field_text("PAGE \\*roman", "", &ctx).0, "iv");
        assert_eq!(field_text("PAGE \\*roman\\*MERGEFORMAT", "", &ctx).0, "iv");
        assert_eq!(field_text("NUMPAGES \\* CardText", "", &ctx).0, "twelve");
        assert_eq!(field_text("NUMPAGES \\* CHINESENUM1", "", &ctx).0, "十二");
        assert_eq!(field_text("PAGE \\* ChineseNum2", "", &ctx).0, "肆");
        assert_eq!(field_text("DATE \\@ \"M/d/yyyy\"", "1/2/2026", &ctx), ("1/2/2026".into(), false));
        assert_eq!(field_name("=SUM(ABOVE)"), "SUM(ABOVE)");
        assert_eq!(field_code_text(" PAGE \\* ROMAN "), "{ PAGE \\* ROMAN }");
        assert_eq!(field_code_text(""), "{  }");
    }

    /// Measured in Microsoft 365 Word: `\* FirstCap` raises only the first letter and `\* Caps`
    /// every word of dollar text.
    #[test]
    fn case_switches_on_formula_values_as_measured_in_word() {
        assert_eq!(field_value(r"= 35 \* CardText \* FirstCap", NumFormat::CardinalText, 35.0), "Thirty-five");
        assert_eq!(field_value(r"= 12.5 \* DollarText \* Caps", NumFormat::DollarText, 12.5), "Twelve And 50/100");
    }

    /// Cardinal and ordinal text is lowercase unless a capitalization switch follows; `\* Upper`,
    /// `\* Lower`, `\* Caps` and `\* FirstCap` apply to the page fields and the TITLE, AUTHOR and
    /// FILENAME fallbacks. A switch inside quotes is text. Every expected value below is what Word
    /// 16.0 (build 16.0.20527) showed on 2026-10-26 for the same field code in a new document.
    #[test]
    fn capitalization_switches() {
        let ctx = FieldCtx {
            page: 21,
            pages: 790,
            title: "weekly report on sales".into(),
            filename: "Weekly Sales Report.doc".into(),
            ..Default::default()
        };
        let text = |instr: &str| field_text(instr, "", &ctx).0;
        assert_eq!(text(r"NUMPAGES \* CardText"), "seven hundred ninety");
        assert_eq!(text(r"NUMPAGES \* CardText \* Caps"), "Seven Hundred Ninety");
        assert_eq!(text(r"PAGE \* OrdText"), "twenty-first");
        assert_eq!(text(r"PAGE \* OrdText \* FirstCap"), "Twenty-first");
        assert_eq!(text(r"PAGE \* OrdText \* Caps"), "Twenty-First");
        assert_eq!(text(r"PAGE \* CardText \* Upper"), "TWENTY-ONE");
        assert_eq!(text(r"PAGE \* CardText \* Caps"), "Twenty-One", "measured in Word: every hyphen-separated part is capitalised");
        assert_eq!(text(r"PAGE \* roman \* upper"), "XXI");
        assert_eq!(text(r"PAGE \* roman \* Caps"), "Xxi");
        assert_eq!(text(r"PAGE \* hex \* Caps"), "15");
        assert_eq!(text(r"TITLE \* FirstCap \* MERGEFORMAT"), "Weekly report on sales");
        assert_eq!(text(r"TITLE \*Caps"), "Weekly Report On Sales");
        assert_eq!(text(r"FILENAME \* Lower"), "weekly sales report.doc");
        assert_eq!(text(r"AUTHOR \* Upper"), "");
        // `\* Caps` lowercases the other letters; `\* FirstCap` leaves them.
        for (title, caps, first_cap) in [
            ("WEEKLY REPORT", "Weekly Report", "WEEKLY REPORT"),
            ("wEEKLY rEPORT", "Weekly Report", "WEEKLY rEPORT"),
            ("(weekly) report", "(Weekly) Report", "(Weekly) report"),
            ("  q3 - final", "  Q3 - Final", "  Q3 - final"),
            ("don't stop-now o'neil x-ray 3rd", "Don't Stop-Now O'neil X-Ray 3rd", "Don't stop-now o'neil x-ray 3rd"),
            ("hello_world a.b.c a/b (x)y", "Hello_World A.B.C A/B (X)Y", "Hello_world a.b.c a/b (x)y"),
            ("ab 'cd' ef x'y 'z", "Ab 'Cd' Ef X'y 'Z", "Ab 'cd' ef x'y 'z"),
            ("don\u{2019}t \u{2019}x", "Don\u{2019}t \u{2019}X", "Don\u{2019}t \u{2019}x"),
            ("a1b2 c3d", "A1b2 C3d", "A1b2 c3d"),
            ("1a b", "1a B", "1a b"),
            ("ÀBC DÉF", "Àbc Déf", "ÀBC DÉF"),
            ("ΑΒΓ ΔΕΖ", "Αβγ Δεζ", "ΑΒΓ ΔΕΖ"),
            ("-x y", "-X Y", "-X y"),
            ("a--b", "A--B", "A--b"),
            // The first letter, digit or apostrophe decides FirstCap, and only a letter is raised.
            ("'quoted' text", "'Quoted' Text", "'quoted' text"),
            ("3 apples", "3 Apples", "3 apples"),
        ] {
            let ctx = FieldCtx { title: title.into(), ..Default::default() };
            assert_eq!(field_text(r"TITLE \* Caps", "", &ctx).0, caps, "Caps of {title}");
            assert_eq!(field_text(r"TITLE \* FirstCap", "", &ctx).0, first_cap, "FirstCap of {title}");
        }
        // Quoted text is an argument, not a switch, and it shows in place of the title.
        assert_eq!(text(r#"TITLE "WEEKLY REPORT" \* Caps"#), "Weekly Report");
        assert_eq!(text(r#"TITLE "wEEKLY rEPORT" \* FirstCap"#), "WEEKLY rEPORT");
        assert_eq!(text(r#"TITLE "x \* Upper""#), "x * Upper");
        assert_eq!(text(r#"AUTHOR "x \* Lower""#), "x * Lower");
        assert_eq!(text(r#"TITLE "a \"q\" b" \* Upper"#), "A \"Q\" B");
        assert_eq!(text(r#"TITLE "a \\ b""#), r"a \ b");
        assert_eq!(text(r#"TITLE "a \n b""#), "a n b", "a backslash only makes the next character plain");
        assert_eq!(text(r#"TITLE "a \* b \\ c" \* Caps"#), r"A * B \ C");
        assert_eq!(text(r#"TITLE "a \\* b""#), r"a \* b");
        // Word keeps ß, and any letter without a one-letter capital, as it is.
        assert_eq!(text(r#"TITLE "éé straße" \* Upper"#), "ÉÉ STRAßE");
        assert_eq!(text(r#"TITLE "ABC straße" \* Lower"#), "abc straße");
        assert_eq!(field_text(r"REF mark \* Upper", "stored", &ctx).0, "stored", "a stored result shows as it is");
    }

    /// `\* DollarText` writes lowercase cardinal text with the decimals over 100, `\* Hex` uppercase
    /// hexadecimal digits, and `\* ArabicDash` the number between hyphens. Expected values are
    /// Word 16.0 (build 16.0.20527) results on 2026-10-26.
    #[test]
    fn dollar_text_hex_and_arabic_dash_switches() {
        let ctx = FieldCtx { page: 31, pages: 458, section: 790, ..Default::default() };
        let text = |instr: &str| field_text(instr, "", &ctx).0;
        assert_eq!(text(r"PAGE \* ArabicDash"), "- 31 -");
        assert_eq!(text(r"PAGE \*arabicdash \* MERGEFORMAT"), "- 31 -");
        assert_eq!(text(r"NUMPAGES \* ArabicDash"), "- 458 -", "any number field reads ArabicDash");
        assert_eq!(text(r"NUMPAGES \* Hex"), "1CA");
        for instr in [r"NUMPAGES \* hex", r"NUMPAGES \* HEX", r"NUMPAGES \* Hex \* Upper"] {
            assert_eq!(text(instr), "1CA", "{instr}");
        }
        assert_eq!(text(r"NUMPAGES \* hex \* Lower"), "1ca");
        assert_eq!(text(r"PAGE \* Hex"), "1F");
        assert_eq!(text(r"SECTION \* DollarText"), "seven hundred ninety and 00/100");
        assert_eq!(text(r"SECTION \* DollarText \* Upper"), "SEVEN HUNDRED NINETY AND 00/100");
        assert_eq!(text(r"SECTION \* DollarText \* Caps"), "Seven Hundred Ninety And 00/100");
        assert_eq!(text(r"PAGE \* DollarText \* FirstCap"), "Thirty-one and 00/100");
        assert_eq!(text(r"PAGE \* Ordinal"), "31st");
    }

    /// With several format switches the last one counts: Word showed `i` for `NUMPAGES \*
    /// ArabicDash \* roman` and `- 1 -` with them the other way round, `one` for `PAGE \* Hex \*
    /// CardText` and `1` for `PAGE \* roman \* Arabic`. A switch inside quotes is not one.
    #[test]
    fn the_last_format_switch_wins() {
        let text = |instr: &str, n: u32| field_text(instr, "", &FieldCtx { page: n, pages: n, ..Default::default() }).0;
        assert_eq!(text(r"NUMPAGES \* ArabicDash \* roman", 1), "i");
        assert_eq!(text(r"NUMPAGES \* roman \* ArabicDash", 1), "- 1 -");
        assert_eq!(text(r"PAGE \* Hex \* CardText", 1), "one");
        assert_eq!(text(r"PAGE \* roman \* Arabic", 1), "1");
        assert_eq!(text(r"PAGE \* roman \* MERGEFORMAT", 4), "iv", "a switch that is no format doesn't count");
        assert_eq!(text(r"PAGE \* ROMAN \* roman", 5), "v");
        assert_eq!(text(r#"PAGE \* roman "\* CardText""#, 5), "v", "quoted text is not a switch");
        // Word reads the names without regard to case, except that lowercase roman and
        // alphabetic select lowercase output.
        for (instr, shown) in [
            (r"PAGE \* CARDTEXT", "five"),
            (r"PAGE \* cardtext", "five"),
            (r"PAGE \* ordtext", "fifth"),
            (r"PAGE \* ORDTEXT", "fifth"),
            (r"PAGE \* Roman", "V"),
            (r"PAGE \* ROMAN", "V"),
            (r"PAGE \* rOmAn", "V"),
            (r"PAGE \* Alphabetic", "E"),
            (r"PAGE \* alphabetic", "e"),
            (r"PAGE \* aLpHaBeTiC", "E"),
            (r"PAGE \* ordinal", "5th"),
            (r"PAGE \* ARABIC", "5"),
        ] {
            assert_eq!(text(instr, 5), shown, "{instr}");
        }
    }

    /// `\* DollarText` cuts the whole part off and rounds the first two decimals in decimal, half
    /// up; decimals that round to 100 show 00 and leave the whole part alone. Word 16.0 (build
    /// 16.0.20527), 2026-10-26.
    #[test]
    fn dollar_text_follows_words_rounding() {
        for (value, text) in [
            (0.999, "zero and 00/100"),
            (1.995, "one and 00/100"),
            (2.999, "two and 00/100"),
            (0.995, "zero and 00/100"),
            (999_999.995, "nine hundred ninety-nine thousand nine hundred ninety-nine and 00/100"),
            (999_999.999, "nine hundred ninety-nine thousand nine hundred ninety-nine and 00/100"),
            (999_999.99, "nine hundred ninety-nine thousand nine hundred ninety-nine and 99/100"),
            (12.345, "twelve and 35/100"),
            (14.555, "fourteen and 56/100"),
            (2.675, "two and 68/100"),
            (1.4, "one and 40/100"),
            (0.5, "zero and 50/100"),
            (0.0, "zero and 00/100"),
            (0.004, "zero and 00/100"),
            (0.005, "zero and 01/100"),
            (-0.004, "zero and 00/100"),
            (-0.005, "zero and 01/100"),
            (-0.01, "zero and 01/100"),
            (-0.5, "zero and 50/100"),
            (1234.5, "one thousand two hundred thirty-four and 50/100"),
            (9.20 + 5.35, "fourteen and 55/100"),
        ] {
            assert_eq!(dollar_text(value).as_deref(), Some(text), "{value}");
        }
        for value in [-1.0, -1.5, 1_000_000.0, 1_000_000.4, f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e300] {
            assert_eq!(dollar_text(value), None, "{value}");
        }
    }

    /// A number a format can't write shows Word's error text, in capitals under `\* Upper`; the
    /// others are rounded first. Word 16.0 (build 16.0.20527), 2026-10-26, for `=` fields with the
    /// same results.
    #[test]
    #[allow(clippy::cognitive_complexity)]
    fn numbers_outside_a_format_show_words_error() {
        let shown = |instr: &str, fmt: NumFormat, value: f64| field_value(instr, fmt, value);
        let error = NUMBER_FORMAT_ERROR;
        assert_eq!(error, "Error! Number cannot be represented in specified format.");
        for (fmt, value) in [
            (NumFormat::CardinalText, 1_000_140.0),
            (NumFormat::CardinalText, 1_000_000.0),
            (NumFormat::CardinalText, 999_999.5),
            (NumFormat::CardinalText, -1.0),
            (NumFormat::CardinalText, -0.6),
            (NumFormat::OrdinalText, 1_000_000.0),
            (NumFormat::OrdinalText, -5.0),
            (NumFormat::LowerRoman, -5.0),
            (NumFormat::LowerRoman, 32_768.0),
            (NumFormat::UpperRoman, 50_000.0),
            (NumFormat::LowerRoman, 32_767.5),
            (NumFormat::LowerRoman, 1_000_000.0),
            (NumFormat::LowerLetter, -5.0),
            (NumFormat::LowerLetter, 781.0),
            (NumFormat::UpperLetter, 999_999.0),
            (NumFormat::Hex, -5.0),
            (NumFormat::Hex, 65_536.0),
            (NumFormat::Hex, 999_999.0),
            (NumFormat::Hex, 65_535.5),
            (NumFormat::DollarText, -1.0),
            (NumFormat::DollarText, 1_000_000.0),
            // From a half up to one, in size, Word shows the error for every format.
            (NumFormat::CardinalText, 0.5),
            (NumFormat::OrdinalText, 0.7),
            (NumFormat::LowerRoman, 0.6),
            (NumFormat::Hex, 0.9),
            (NumFormat::LowerLetter, 0.5),
            (NumFormat::NumberInDash, 0.5),
            (NumFormat::Ordinal, 0.9),
            (NumFormat::Decimal, 0.99),
            (NumFormat::Decimal, -0.99),
            (NumFormat::LowerRoman, -0.5),
            (NumFormat::CardinalText, f64::NAN),
        ] {
            assert_eq!(shown("=0", fmt, value), error, "{fmt:?} {value}");
        }
        assert_eq!(shown(r"=1000140 \* CardText \* Upper", NumFormat::CardinalText, 1_000_140.0), error.to_uppercase());
        // At the ends of each range.
        assert_eq!(shown("", NumFormat::CardinalText, 999_999.0), "nine hundred ninety-nine thousand nine hundred ninety-nine");
        assert_eq!(shown("", NumFormat::CardinalText, 999_999.4), "nine hundred ninety-nine thousand nine hundred ninety-nine");
        assert_eq!(shown("", NumFormat::OrdinalText, 999_999.0), "nine hundred ninety-nine thousand nine hundred ninety-ninth");
        assert_eq!(shown("", NumFormat::OrdinalText, 0.0), "zeroth");
        assert_eq!(shown("", NumFormat::CardinalText, 0.0), "zero");
        assert_eq!(shown("", NumFormat::CardinalText, -0.4), "zero");
        assert_eq!(shown("", NumFormat::OrdinalText, 0.4), "zeroth");
        assert_eq!(shown("", NumFormat::LowerRoman, 32_767.0), format!("{}dcclxvii", "m".repeat(32)));
        assert_eq!(shown("", NumFormat::LowerRoman, 32_767.4), format!("{}dcclxvii", "m".repeat(32)));
        assert_eq!(shown("", NumFormat::LowerRoman, 5000.0), "mmmmm");
        assert_eq!(shown("", NumFormat::UpperRoman, 1000.0), "M");
        assert_eq!(shown("", NumFormat::LowerRoman, 3999.0), "mmmcmxcix");
        assert_eq!(shown("", NumFormat::LowerLetter, 780.0), "z".repeat(30));
        assert_eq!(shown("", NumFormat::LowerLetter, 27.0), "aa");
        assert_eq!(shown("", NumFormat::UpperLetter, 53.0), "AAA");
        assert_eq!(shown("", NumFormat::Hex, 65_535.0), "FFFF");
        assert_eq!(shown("", NumFormat::Hex, 0.0), "0");
        assert_eq!(shown("", NumFormat::Hex, -0.4), "0");
        // Roman numerals and letters show a space for 0.
        for fmt in [NumFormat::LowerRoman, NumFormat::UpperLetter] {
            for value in [0.0, 0.49, -0.49] {
                assert_eq!(shown("", fmt, value), " ", "{fmt:?} {value}");
            }
        }
        // Rounding is half away from zero for every format.
        assert_eq!(shown("", NumFormat::CardinalText, 2.5), "three");
        assert_eq!(shown("", NumFormat::CardinalText, 2.6), "three");
        assert_eq!(shown("", NumFormat::OrdinalText, 2.5), "third");
        assert_eq!(shown("", NumFormat::LowerRoman, 2.5), "iii");
        assert_eq!(shown("", NumFormat::LowerRoman, 1.4), "i");
        assert_eq!(shown("", NumFormat::LowerRoman, 1.5), "ii");
        assert_eq!(shown("", NumFormat::Hex, 2.5), "3");
        // Arabic, ArabicDash and Ordinal write any number.
        assert_eq!(shown("", NumFormat::Decimal, 1_234_567.891), "1234568");
        assert_eq!(shown("", NumFormat::Decimal, 2.5), "3");
        assert_eq!(shown("", NumFormat::Decimal, -2.5), "-3");
        assert_eq!(shown("", NumFormat::Decimal, 0.4), "0");
        assert_eq!(shown("", NumFormat::NumberInDash, -5.0), "- -5 -");
        assert_eq!(shown("", NumFormat::NumberInDash, -1.4), "- -1 -");
        assert_eq!(shown("", NumFormat::NumberInDash, 2.5), "- 3 -");
        assert_eq!(shown("", NumFormat::NumberInDash, 1_000_000.0), "- 1000000 -");
        assert_eq!(shown("", NumFormat::Ordinal, 2.5), "3rd");
        assert_eq!(shown("", NumFormat::Ordinal, -1.0), "-1st");
        assert_eq!(shown("", NumFormat::Ordinal, 1_000_000.0), "1000000th");
        // Page-number fields use the same rules.
        assert_eq!(field_number(r"SEQ x \* Upper", NumFormat::CardinalText, 1_000_140), error.to_uppercase());
        assert_eq!(field_number("SEQ x", NumFormat::CardinalText, 999_999), "nine hundred ninety-nine thousand nine hundred ninety-nine");
    }

    #[test]
    fn unbounded_numeric_field_formats_accept_large_values() {
        let value = 1_000_000_000_000_001.0;
        assert_eq!(field_value("", NumFormat::Decimal, value), "1000000000000001");
        assert_eq!(field_value("", NumFormat::NumberInDash, value), "- 1000000000000001 -");
        assert_eq!(field_value("", NumFormat::Ordinal, value), "1000000000000001st");
        for (fmt, expected) in [
            (NumFormat::Decimal, "-9223372036854775808"),
            (NumFormat::NumberInDash, "- -9223372036854775808 -"),
            (NumFormat::Ordinal, "-9223372036854775808th"),
        ] {
            assert_eq!(field_value("", fmt, 2_f64.powi(63)), NUMBER_FORMAT_ERROR);
            assert_eq!(field_value("", fmt, -2_f64.powi(63)), expected);
        }
    }

    /// The text argument of a TITLE-like field: quoted text with a backslash making the next
    /// character plain, or one word; a switch or nothing after the name is no argument.
    #[test]
    fn text_arguments() {
        for (instr, text) in [
            (r#"TITLE "Quarterly report""#, Some("Quarterly report")),
            (r#" SUBJECT   "a \"q\" b" \* Upper"#, Some(r#"a "q" b"#)),
            (r#"TITLE "x \* Upper""#, Some("x * Upper")),
            (r#"TITLE "a \\ b""#, Some(r"a \ b")),
            (r#"TITLE "end\""#, Some("end\"")),
            (r#"TITLE "open"#, Some("open")),
            (r#"TITLE "trailing\"#, Some("trailing")),
            (r#"TITLE """#, Some("")),
            ("SUBJECT Draft two", Some("Draft")),
            ("TITLE", None),
            (r"TITLE \* Caps", None),
            ("", None),
        ] {
            assert_eq!(text_argument(instr).as_deref(), text, "{instr}");
        }
    }

    /// Several capitalization switches apply in the order they appear (Word 16.0, 2026-10-26).
    #[test]
    fn capitalization_switches_apply_in_order() {
        let ctx = FieldCtx { title: "WEEKLY REPORT".into(), ..Default::default() };
        let text = |instr: &str| field_text(instr, "", &ctx).0;
        assert_eq!(text(r"TITLE \* Lower \* Caps"), "Weekly Report");
        assert_eq!(text(r"TITLE \* Lower \* FirstCap"), "Weekly report");
        assert_eq!(text(r"TITLE \* Caps \* Lower"), "weekly report");
        assert_eq!(text(r"TITLE \* Lower \* MERGEFORMAT \* Upper"), "WEEKLY REPORT");
        assert_eq!(text(r#"TITLE "ABC DEF" \* Lower \* FirstCap"#), "Abc def");
    }

    /// #1765: ASK and SET only assign text to a bookmark; they show nothing, whatever result is stored.
    #[test]
    fn ask_and_set_show_nothing() {
        crate::test_fonts();
        let ctx = FieldCtx::default();
        assert_eq!(field_text(r#" ASK Nominativo "Inserire nome" \d "«NOME»" "#, "«NOME» «COGNOME»", &ctx), (String::new(), false));
        assert_eq!(field_text(r#"SET Codice "COD""#, "COD", &ctx), (String::new(), false));
        assert_eq!(field_text("set Codice COD", "COD", &ctx).0, "");
        // Other fields still show their stored result.
        assert_eq!(field_text("MERGEFIELD NOME", "«NOME»", &ctx).0, "«NOME»");
    }

    #[test]
    fn page_references_show_their_bookmarks_page() {
        crate::test_fonts();
        let pages = HashMap::from([
            ("End_1".to_string(), (3, NumFormat::Decimal)),
            ("Intro".to_string(), (4, NumFormat::LowerRoman)),
            ("Chapter One".to_string(), (7, NumFormat::Decimal)),
        ]);
        let ctx = FieldCtx { bookmark_pages: Arc::new(pages), bookmarks_key: 1, ..Default::default() };
        assert_eq!(field_text("PAGEREF End_1 \\* Arabic \\* MERGEFORMAT", "9", &ctx), ("3".into(), true));
        assert_eq!(field_text(" PAGEREF End_1 \\h ", "9", &ctx).0, "3");
        assert_eq!(field_text("PAGEREF End_1\\h", "9", &ctx).0, "3");
        // The page's own format, unless a switch says otherwise.
        assert_eq!(field_text("PAGEREF Intro", "9", &ctx).0, "iv");
        assert_eq!(field_text("PAGEREF Intro \\* Arabic", "9", &ctx).0, "4");
        assert_eq!(field_text("PAGEREF \"End_1\"", "9", &ctx).0, "3");
        assert_eq!(field_text("PAGEREF \"Chapter One\" \\h", "9", &ctx).0, "7");
        assert_eq!(field_text("PAGEREF \"Chapter One\"\\h", "9", &ctx).0, "7");
        // Unknown bookmarks, "above"/"below" (\p) and a context without pages keep the result.
        assert_eq!(field_text("PAGEREF Missing", "9", &ctx), ("9".into(), false));
        for instr in ["PAGEREF End_1 \\p", "PAGEREF End_1 \\P", "PAGEREF End_1 \\p\\h", "PAGEREF End_1\\h\\p"] {
            assert_eq!(field_text(instr, "above", &ctx), ("above".into(), false), "{instr}");
        }
        assert_eq!(field_text("PAGEREF End_1 \\* MERGEFORMAT", "9", &ctx).0, "3", "\\* isn't \\p");
        assert_eq!(field_text("PAGEREF \\h", "9", &ctx), ("9".into(), false));
        assert_eq!(field_text("PAGEREF", "9", &ctx), ("9".into(), false));
        assert_eq!(field_text("PAGEREF End_1", "9", &FieldCtx::default()), ("9".into(), false));
    }
}
