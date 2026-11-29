//! Word's Find and Replace patterns (#543): special characters (`^p`, `^t`, `^#` …) and the
//! "Use wildcards" language (`?`, `*`, `[a-z]`, `{n,m}`, `@`, `<`, `>`, `( )`), translated to a
//! regular expression for the linear-time `regex` engine, so no pattern can backtrack
//! catastrophically. Replace text understands the same codes plus `^&` (the found text), `^c`
//! (the clipboard) and, with wildcards, `\1`–`\9` (the groups).
//!
//! The search reads a story as text with a paragraph mark (`\r`, [`PARA_MARK`]) between
//! paragraphs when the pattern can match one, so `^p` finds paragraph ends; a paragraph that ends
//! a section ends with [`SECT_MARK`] instead (`^b`).

use regex::escape;

/// A paragraph mark in the searched text.
pub const PARA_MARK: char = '\r';
/// The mark of a paragraph that ends a section (`^b`), in the searched text only.
pub const SECT_MARK: char = '\u{1D}';
/// An inline object that is neither a drawing, a note mark nor a field (an equation, ruby, a
/// positional tab…), in the searched text only. Drawings stay U+FFFC (`^g`); bookmark, comment,
/// permission and content-control anchors are left out of the searched text, as Word's Find
/// does not see them. Every sentinel is three UTF-8 bytes, like the U+FFFC it replaces.
pub const OBJ_MARK: char = '\u{E0F0}';
/// A footnote reference mark (`^f`), in the searched text only.
pub const FOOTNOTE_MARK: char = '\u{E0F1}';
/// An endnote reference mark (`^e`), in the searched text only.
pub const ENDNOTE_MARK: char = '\u{E0F2}';
/// A field kept as one object (`^d`), in the searched text only.
pub const FIELD_MARK: char = '\u{E0F3}';
/// The start of a range field (`^d`), in the searched text only.
pub const FIELD_START: char = '\u{E0F4}';
/// The end of a range field (`^d`), in the searched text only.
pub const FIELD_END: char = '\u{E0F5}';
/// Longest Find what text, in characters.
pub const MAX_PATTERN: usize = 1024;
/// Largest count in `{n,m}`.
const MAX_COUNT: u32 = 1000;
/// The `^?` atom in wildcard search, excluding paragraph and section marks.
const ANY: &str = r"[^\r\x{1D}]";
/// Any character in "Use wildcards" (`?`, `*`, `[!…]`): Word's wildcards match a paragraph mark
/// too, so such a match can run into the next paragraph.
const WILD_ANY: &str = r"[^\x{1D}]";

const HANGUL_S_BASE: u32 = 0xAC00;
const HANGUL_L_BASE: u32 = 0x1100;
const HANGUL_V_BASE: u32 = 0x1161;
const HANGUL_T_BASE: u32 = 0x11A7;
const HANGUL_L_COUNT: u32 = 19;
const HANGUL_V_COUNT: u32 = 21;
const HANGUL_T_COUNT: u32 = 28;
const HANGUL_N_COUNT: u32 = HANGUL_V_COUNT * HANGUL_T_COUNT;
const HANGUL_S_COUNT: u32 = HANGUL_L_COUNT * HANGUL_N_COUNT;

fn is_hangul_leading_jamo(c: char) -> bool {
    (HANGUL_L_BASE..HANGUL_L_BASE + HANGUL_L_COUNT).contains(&(c as u32))
}

fn is_hangul_medial_jamo(c: char) -> bool {
    (HANGUL_V_BASE..HANGUL_V_BASE + HANGUL_V_COUNT).contains(&(c as u32))
}

fn is_hangul_trailing_jamo(c: char) -> bool {
    (HANGUL_T_BASE + 1..HANGUL_T_BASE + HANGUL_T_COUNT).contains(&(c as u32))
}

fn is_hangul_lv_syllable(c: char) -> bool {
    let u = c as u32;
    (HANGUL_S_BASE..HANGUL_S_BASE + HANGUL_S_COUNT).contains(&u) && (u - HANGUL_S_BASE).is_multiple_of(HANGUL_T_COUNT)
}

fn has_conjoining_jamo(s: &str) -> bool {
    s.chars().any(|c| is_hangul_leading_jamo(c) || is_hangul_medial_jamo(c) || is_hangul_trailing_jamo(c))
}

fn has_hangul_or_jamo(s: &str) -> bool {
    s.chars().any(|c| matches!(c as u32, 0x1100..=0x11FF | 0xAC00..=0xD7A3))
}

/// Canonically compose Hangul conjoining Jamo sequences (`L+V` and `LV+T`) into precomposed
/// Hangul syllables (`U+AC00..=U+D7A3`), leaving every other scalar value untouched.
pub fn compose_hangul(s: &str) -> String {
    if !has_conjoining_jamo(s) {
        return s.to_string();
    }
    let mut out: Vec<char> = Vec::with_capacity(s.chars().count());
    for ch in s.chars() {
        if let Some(&last) = out.last() {
            if is_hangul_leading_jamo(last) && is_hangul_medial_jamo(ch) {
                let l_idx = (last as u32) - HANGUL_L_BASE;
                let v_idx = (ch as u32) - HANGUL_V_BASE;
                let lv = HANGUL_S_BASE + (l_idx * HANGUL_V_COUNT + v_idx) * HANGUL_T_COUNT;
                if let Some(lv_ch) = char::from_u32(lv)
                    && let Some(slot) = out.last_mut()
                {
                    *slot = lv_ch;
                    continue;
                }
            } else if is_hangul_lv_syllable(last) && is_hangul_trailing_jamo(ch) {
                let t_idx = (ch as u32) - HANGUL_T_BASE;
                if let Some(lvt_ch) = char::from_u32((last as u32) + t_idx)
                    && let Some(slot) = out.last_mut()
                {
                    *slot = lvt_ch;
                    continue;
                }
            }
        }
        out.push(ch);
    }
    out.into_iter().collect()
}

/// Decompose a precomposed Hangul syllable (`U+AC00..=U+D7A3`) into `(L, V, Option<T>)`.
pub fn decompose_hangul_syllable(c: char) -> Option<(char, char, Option<char>)> {
    let u = c as u32;
    if !(HANGUL_S_BASE..HANGUL_S_BASE + HANGUL_S_COUNT).contains(&u) {
        return None;
    }
    let s_idx = u - HANGUL_S_BASE;
    let l = char::from_u32(HANGUL_L_BASE + s_idx / HANGUL_N_COUNT)?;
    let v = char::from_u32(HANGUL_V_BASE + (s_idx % HANGUL_N_COUNT) / HANGUL_T_COUNT)?;
    let t_idx = s_idx % HANGUL_T_COUNT;
    let t = if t_idx > 0 { Some(char::from_u32(HANGUL_T_BASE + t_idx)?) } else { None };
    Some((l, v, t))
}

/// Canonically Hangul-composed haystack view with an exact mapping back to raw haystack byte
/// offsets. Borrows `slice` directly (`0` allocations) whenever no conjoining Hangul Jamo is
/// present.
#[derive(Debug)]
pub struct CanonicalHay<'a>(CanonicalHayInner<'a>);

#[derive(Debug)]
enum CanonicalHayInner<'a> {
    Borrowed { slice: &'a str, base: usize },
    Composed { composed: String, boundaries: Vec<(usize, usize)> },
}

impl<'a> CanonicalHay<'a> {
    /// Build a canonical view over `slice` whose raw haystack starts at byte offset `base`.
    pub fn new(slice: &'a str, base: usize) -> Self {
        if !has_conjoining_jamo(slice) {
            return Self(CanonicalHayInner::Borrowed { slice, base });
        }
        let units = hangul_units(slice);
        let mut composed = String::with_capacity(slice.len());
        let mut boundaries = Vec::with_capacity(units.len().saturating_add(1));
        boundaries.push((0, base));
        for (ch, _, unit_end_rel) in units {
            composed.push(ch);
            if let Some(orig_end) = base.checked_add(unit_end_rel) {
                boundaries.push((composed.len(), orig_end));
            }
        }
        Self(CanonicalHayInner::Composed { composed, boundaries })
    }

    /// Build a canonical view over `hay` split into contiguous live segments by `cuts`, without
    /// composing Jamo across any cut boundary while keeping neighbouring live segments adjacent
    /// in [`Self::as_str`] so word-boundary assertions (`\b`) see the surrounding live text.
    pub(crate) fn with_cuts(hay: &'a str, cuts: &[usize]) -> (Self, Vec<(usize, usize)>) {
        if !has_conjoining_jamo(hay) {
            let mut spans = Vec::with_capacity(cuts.len());
            let mut from = 0;
            for &cut in cuts {
                if cut > from && cut <= hay.len() {
                    spans.push((from, cut));
                    from = cut;
                }
            }
            return (Self(CanonicalHayInner::Borrowed { slice: hay, base: 0 }), spans);
        }
        let mut composed = String::with_capacity(hay.len());
        let mut boundaries = Vec::with_capacity(hay.len() / 3 + 2);
        boundaries.push((0, 0));
        let mut spans = Vec::with_capacity(cuts.len());
        let mut from = 0;
        for &cut in cuts {
            if cut <= from {
                continue;
            }
            let Some(seg) = hay.get(from..cut) else {
                from = cut;
                continue;
            };
            let canon_from = composed.len();
            for (ch, _, unit_end_rel) in hangul_units(seg) {
                composed.push(ch);
                if let Some(orig_end) = from.checked_add(unit_end_rel) {
                    boundaries.push((composed.len(), orig_end));
                }
            }
            let canon_cut = composed.len();
            if canon_cut > canon_from {
                spans.push((canon_from, canon_cut));
            }
            from = cut;
        }
        (Self(CanonicalHayInner::Composed { composed, boundaries }), spans)
    }

    /// The canonically composed string to search.
    pub fn as_str(&self) -> &str {
        match &self.0 {
            CanonicalHayInner::Borrowed { slice, .. } => slice,
            CanonicalHayInner::Composed { composed, .. } => composed.as_str(),
        }
    }

    /// Map a UTF-8 boundary offset in [`Self::as_str`] back to the corresponding raw haystack byte
    /// offset (`None` if `norm_off` is out of bounds or not a canonical unit boundary).
    pub fn to_hay_offset(&self, norm_off: usize) -> Option<usize> {
        match &self.0 {
            CanonicalHayInner::Borrowed { slice, base } => slice.is_char_boundary(norm_off).then(|| base.checked_add(norm_off)).flatten(),
            CanonicalHayInner::Composed { boundaries, .. } => {
                boundaries.binary_search_by_key(&norm_off, |&(n, _)| n).ok().and_then(|idx| boundaries.get(idx).map(|&(_, orig)| orig))
            }
        }
    }
}

/// Segment `s` into canonical Hangul / Unicode scalar units paired with their exact UTF-8 byte
/// spans `(canonical_char, start_byte, end_byte)` in `s`.
fn hangul_units(s: &str) -> Vec<(char, usize, usize)> {
    let mut out = Vec::with_capacity(s.chars().count());
    let mut it = s.char_indices().peekable();
    while let Some((start, c)) = it.next() {
        if is_hangul_leading_jamo(c)
            && let Some(&(v_off, v)) = it.peek()
            && is_hangul_medial_jamo(v)
        {
            it.next();
            let mut end = v_off + v.len_utf8();
            let lv_u = HANGUL_S_BASE + ((c as u32 - HANGUL_L_BASE) * HANGUL_V_COUNT + (v as u32 - HANGUL_V_BASE)) * HANGUL_T_COUNT;
            let mut composed = lv_u;
            if let Some(&(t_off, t)) = it.peek()
                && is_hangul_trailing_jamo(t)
            {
                it.next();
                end = t_off + t.len_utf8();
                composed = lv_u + (t as u32 - HANGUL_T_BASE);
            }
            out.push((char::from_u32(composed).unwrap_or(c), start, end));
        } else if is_hangul_lv_syllable(c)
            && let Some(&(t_off, t)) = it.peek()
            && is_hangul_trailing_jamo(t)
        {
            it.next();
            let end = t_off + t.len_utf8();
            let composed = (c as u32) + (t as u32 - HANGUL_T_BASE);
            out.push((char::from_u32(composed).unwrap_or(c), start, end));
        } else {
            out.push((c, start, start + c.len_utf8()));
        }
    }
    out
}

/// Non-overlapping `(start_byte, end_byte)` matches of `needle` in `hay` under Hangul NFC/NFD
/// canonical equivalence, returning exact UTF-8 byte offsets into `hay`.
pub(crate) fn canonical_match_ranges(hay: &str, needle: &str) -> Vec<(usize, usize)> {
    if needle.is_empty() {
        return Vec::new();
    }
    if !has_hangul_or_jamo(hay) && !has_hangul_or_jamo(needle) {
        return hay.match_indices(needle).map(|(i, m)| (i, i + m.len())).collect();
    }
    let needle = compose_hangul(needle);
    let canon = CanonicalHay::new(hay, 0);
    canon.as_str().match_indices(needle.as_str()).filter_map(|(i, m)| Some((canon.to_hay_offset(i)?, canon.to_hay_offset(i + m.len())?))).collect()
}

/// How the Find what text is read.
#[derive(Clone, Copy, Debug, Default)]
pub struct Opts {
    pub match_case: bool,
    pub whole_word: bool,
    pub prefix: bool,
    pub suffix: bool,
    pub ignore_punct: bool,
    pub ignore_space: bool,
    /// Word's "Use wildcards".
    pub wildcards: bool,
    /// A regular expression (WordCraft's own option; wins over wildcards).
    pub regex: bool,
    /// Take the text literally: no `^` codes.
    pub literal: bool,
    /// Field codes are shown (View › Field Codes): only then does `^d` find fields, as in Word.
    pub field_codes: bool,
    /// Differences the search ignores (Match Diacritics, Kashida, Alef Hamza off; #4800). Only
    /// a normal search folds: wildcard and regular-expression patterns match exactly.
    pub fold: super::find_fold::Fold,
}

impl Opts {
    /// The text and Find what text are folded before they are compared.
    pub fn folds(&self) -> bool {
        self.fold.any() && !self.regex && !self.wildcards
    }
}

/// A pattern ready for the regex engine.
#[derive(Debug)]
pub struct Compiled {
    pub pattern: String,
    pub case_insensitive: bool,
    /// The pattern can match a paragraph mark, so the search must read across paragraphs.
    pub spans_paras: bool,
}

/// What a `^` code stands for in Find what.
fn find_code(c: char) -> Option<&'static str> {
    Some(match c {
        'p' => r"\r",
        'b' => r"\x{1D}",
        't' => r"\t",
        '?' => ANY,
        '#' => "[0-9]",
        '$' => r"\p{L}",
        '^' => r"\^",
        'l' => r"\n",
        'm' => r"\x{0C}",
        'n' => r"\x{0E}",
        '+' => r"\x{2014}",
        '=' => r"\x{2013}",
        's' => r"\x{A0}",
        '~' => r"\x{2011}",
        '-' => r"\x{AD}",
        'w' => r"[ \t\x{A0}]+",
        'g' => r"\x{FFFC}",
        '%' => "§",
        'v' => "¶",
        _ => return None,
    })
}

/// What a `^` code for an object stands for in normal Find what (not wildcards): `^f` / `^e`
/// note marks, `^2` either, `^d` a field while field codes are shown, `^a` / `^5` (comment
/// marks, which Microsoft 365 Word's Find does not stop at) nothing. A range field reads as
/// [`FIELD_START`] [`FIELD_END`] with its content left out, so `^d` takes the outermost field
/// whole.
fn object_code(c: char, o: &Opts) -> Option<&'static str> {
    const NOTHING: &str = r"[^\s\S]";
    Some(match c {
        'f' => r"\x{E0F1}",
        'e' => r"\x{E0F2}",
        '2' => r"[\x{E0F1}\x{E0F2}]",
        'd' if o.field_codes => r"(?:\x{E0F3}|\x{E0F4}[^\x{E0F4}\x{E0F5}]*\x{E0F5})",
        'd' | 'a' | '5' => NOTHING,
        _ => return None,
    })
}

/// What a `^` code stands for in Replace with.
fn replace_code(c: char) -> Option<char> {
    Some(match c {
        'p' => PARA_MARK,
        't' => '\t',
        '^' => '^',
        'l' => '\n',
        'm' => '\u{0C}',
        'n' => '\u{0E}',
        '+' => '\u{2014}',
        '=' => '\u{2013}',
        's' => '\u{A0}',
        '~' => '\u{2011}',
        '-' => '\u{AD}',
        '%' => '§',
        'v' => '¶',
        _ => return None,
    })
}

/// A character code (`^13`, `^0151`, `^u8212`) as the character it stands for here.
fn code_char(n: u32) -> Option<char> {
    Some(match n {
        13 => PARA_MARK,
        11 => '\n',
        12 => '\u{0C}',
        14 => '\u{0E}',
        30 => '\u{2011}',
        31 => '\u{AD}',
        n => char::from_u32(n)?,
    })
}

/// A Windows-1252 code as its Unicode scalar: 128–159 hold typographic characters there (151 is
/// an em dash); the five undefined slots and every other code stay as they are.
fn ansi(n: u32) -> u32 {
    const HIGH: [u32; 32] = [
        0x20AC, 0x81, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0x8D, 0x017D, 0x8F, 0x90, 0x2018,
        0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x9D, 0x017E, 0x0178,
    ];
    n.checked_sub(128).and_then(|k| HIGH.get(k as usize)).copied().unwrap_or(n)
}

/// Read a numeric code after `^` (`13`, `0151`, `u8212`) starting at `chars[i]`; returns the
/// character and how many characters it took.
fn numeric_code(chars: &[char], i: usize) -> Option<(char, usize)> {
    let (start, max) = if chars.get(i) == Some(&'u') { (i + 1, 5) } else { (i, 4) };
    let digits: String = chars.get(start..).unwrap_or(&[]).iter().take(max).take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    let n: u32 = digits.parse().ok()?;
    // `^0nnn` is a Windows-1252 (ANSI) code; `^nnn` and `^unnnn` are Unicode.
    let n = if start == i && digits.starts_with('0') { ansi(n) } else { n };
    Some((code_char(n).filter(|c| !c.is_control() || *c == '\t' || matches!(n, 11..=14))?, start - i + digits.chars().count()))
}

/// Normal Find distinguishes ASCII, Windows-1252 and Unicode decimal codes. Invalid
/// numeric codes are consumed as a search that cannot match, rather than as literal text.
fn find_numeric(chars: &[char], i: usize) -> Option<(Option<char>, usize)> {
    let unicode = chars.get(i) == Some(&'u');
    let start = i + usize::from(unicode);
    let leading_zero = chars.get(start) == Some(&'0');
    let max = if unicode {
        MAX_PATTERN
    } else if leading_zero {
        4
    } else {
        3
    };
    let digits: String = chars.get(start..)?.iter().take(max).take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    let ch = digits.parse::<u32>().ok().and_then(|n| {
        if unicode {
            char::from_u32(n)
        } else if leading_zero {
            numeric_code(chars, i).map(|(ch, _)| ch)
        } else if (1..=127).contains(&n) {
            code_char(n)
        } else {
            None
        }
    });
    Some((ch, start - i + digits.len()))
}

/// A literal character as a regex atom.
fn lit(c: char) -> String {
    if c == PARA_MARK {
        return r"\r".into();
    }
    escape(c.encode_utf8(&mut [0; 4]))
}

/// Translate Word's Find what text.
pub fn compile(query: &str, o: &Opts) -> Result<Compiled, String> {
    if query.chars().count() > MAX_PATTERN {
        return Err(format!("the Find what text is longer than {MAX_PATTERN} characters"));
    }
    let norm = compose_hangul(query);
    let query = norm.as_str();
    let (pat, spans) = if o.regex {
        (query.to_string(), false)
    } else if o.literal {
        (super::find_fold::fold_str(query, if o.folds() { o.fold } else { Default::default() }).chars().map(lit).collect(), false)
    } else if o.wildcards {
        wildcards(query)?
    } else {
        special(query, o)
    };
    let wrap = |p: String| format!("(?:{p})");
    let pat = if o.wildcards && !o.regex {
        pat
    } else if o.whole_word {
        format!(r"\b{}\b", wrap(pat))
    } else {
        match (o.prefix, o.suffix) {
            (true, true) => format!(r"\b{}\b", wrap(pat)),
            (true, false) => format!(r"\b{}", wrap(pat)),
            (false, true) => format!(r"{}\b", wrap(pat)),
            (false, false) => pat,
        }
    };
    // Word's wildcard search always matches case.
    let case_insensitive = !o.match_case && (!o.wildcards || o.regex);
    Ok(Compiled { pattern: pat, case_insensitive, spans_paras: spans })
}

/// Normal search: literal text with `^` codes, optionally skipping punctuation and white space.
fn special(query: &str, o: &Opts) -> (String, bool) {
    let chars: Vec<char> = query.chars().collect();
    let mut atoms: Vec<String> = Vec::new();
    let mut spans = false;
    let fold = if o.folds() { o.fold } else { Default::default() };
    // Literal characters since the last code, folded together (a mark folds with its letter).
    let mut text = String::new();
    let flush = |text: &mut String, atoms: &mut Vec<String>| {
        // A typed apostrophe or double quote also finds smart quotes; explicit codes stay exact.
        atoms.extend(super::find_fold::fold_str(text, fold).chars().map(|c| match c {
            '\'' => "['‘’]".into(),
            '"' => "[\"“”]".into(),
            _ => lit(c),
        }));
        text.clear();
    };
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        i += 1;
        if c == '^'
            && let Some(&n) = chars.get(i)
        {
            if let Some(code) = object_code(n, o) {
                flush(&mut text, &mut atoms);
                atoms.push(code.to_string());
                i += 1;
                continue;
            }
            if let Some(code) = find_code(n) {
                spans |= matches!(n, 'p' | 'b' | '?');
                flush(&mut text, &mut atoms);
                atoms.push(if n == '?' { r"[^\x{AD}]".to_string() } else { code.to_string() });
                i += 1;
                continue;
            }
            if let Some((ch, used)) = find_numeric(&chars, i) {
                spans |= ch == Some(PARA_MARK);
                flush(&mut text, &mut atoms);
                atoms.push(ch.map(lit).unwrap_or_else(|| r"[^\s\S]".into()));
                i += used;
                continue;
            }
            // Not a code: the caret itself.
        }
        if (o.ignore_punct && is_punct(c)) || (o.ignore_space && is_space(c)) {
            continue;
        }
        text.push(c);
    }
    flush(&mut text, &mut atoms);
    let filler = match (o.ignore_punct, o.ignore_space) {
        (true, true) => r"[\p{P} \t\x{A0}]*",
        (true, false) => r"\p{P}*",
        (false, true) => r"[ \t\x{A0}]*",
        (false, false) => "",
    };
    (atoms.join(filler), spans)
}

fn is_punct(c: char) -> bool {
    c.is_ascii_punctuation() || matches!(c, '\u{2010}'..='\u{2027}' | '\u{00A1}' | '\u{00BF}' | '\u{00AB}' | '\u{00BB}')
}

fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\u{A0}')
}

/// "Use wildcards" search.
fn wildcards(query: &str) -> Result<(String, bool), String> {
    let chars: Vec<char> = query.chars().collect();
    let mut out = String::new();
    let mut spans = false;
    // How many `(` groups are open.
    let mut depth: u32 = 0;
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        i += 1;
        match c {
            '?' => {
                spans = true;
                out.push_str(WILD_ANY);
            }
            '*' => {
                spans = true;
                out.push_str(WILD_ANY);
                out.push_str("*?");
            }
            // One or more: as few as it can (Word's `@`; `{n,}` is greedy), but as many as it can
            // inside a group, so `([A-Z][a-z]@)` captures a whole word for `\1`.
            '@' => out.push_str(if depth > 0 { "+" } else { "+?" }),
            '<' => out.push_str(r"\b{start}"),
            '>' => out.push_str(r"\b{end}"),
            '(' => {
                depth = depth.saturating_add(1);
                out.push(c);
            }
            ')' => {
                depth = depth.saturating_sub(1);
                out.push(c);
            }
            '{' => {
                let end = chars.get(i..).and_then(|r| r.iter().position(|c| *c == '}')).ok_or("a { needs a closing }")?;
                let body: String = chars.get(i..i + end).unwrap_or(&[]).iter().collect();
                out.push_str(&count(&body)?);
                i += end + 1;
            }
            '[' => {
                let end = chars.get(i..).and_then(|r| r.iter().position(|c| *c == ']')).ok_or("a [ needs a closing ]")?;
                spans |= chars.get(i) == Some(&'!');
                out.push_str(&class(chars.get(i..i + end).unwrap_or(&[]))?);
                i += end + 1;
            }
            '\\' => match chars.get(i) {
                Some(d) if d.is_ascii_digit() => return Err("back-references (\\1) work in Replace with, not in Find what".into()),
                Some(&n) => {
                    out.push_str(&lit(n));
                    i += 1;
                }
                None => out.push_str(r"\\"),
            },
            '^' => {
                let Some(&n) = chars.get(i) else {
                    out.push_str(r"\^");
                    continue;
                };
                if let Some(code) = find_code(n) {
                    spans |= matches!(n, 'p' | 'b');
                    out.push_str(code);
                    i += 1;
                } else if let Some((ch, used)) = numeric_code(&chars, i) {
                    spans |= ch == PARA_MARK;
                    out.push_str(&lit(ch));
                    i += used;
                } else {
                    out.push_str(r"\^");
                }
            }
            c => out.push_str(&lit(c)),
        }
    }
    Ok((out, spans))
}

/// `{n}`, `{n,}`, `{n,m}` (`;` also separates); `{,m}` has no lower bound and is refused, as
/// in Word.
fn count(body: &str) -> Result<String, String> {
    let bad = || format!("{{{body}}} is not a valid count");
    let num = |s: &str| -> Result<Option<u32>, String> {
        let s = s.trim();
        if s.is_empty() {
            return Ok(None);
        }
        let n: u32 = s.parse().map_err(|_| bad())?;
        if n > MAX_COUNT {
            return Err(format!("counts go up to {MAX_COUNT}"));
        }
        Ok(Some(n))
    };
    match body.split_once([',', ';']) {
        None => Ok(format!("{{{}}}", num(body)?.ok_or_else(bad)?)),
        Some((a, b)) => {
            let a = num(a)?.ok_or_else(bad)?;
            match num(b)? {
                Some(b) if b < a => Err(bad()),
                Some(b) => Ok(format!("{{{a},{b}}}")),
                None => Ok(format!("{{{a},}}")),
            }
        }
    }
}

/// `[abc]`, `[a-z]`, `[!x]`: the characters inside are literal; `[!x]` also matches a paragraph
/// mark.
fn class(inner: &[char]) -> Result<String, String> {
    let (neg, inner) = match inner.split_first() {
        Some(('!', rest)) => (true, rest),
        _ => (false, inner),
    };
    if inner.is_empty() {
        return Err("[ ] needs at least one character".into());
    }
    let mut out = String::from(if neg { r"[^\x{1D}" } else { "[" });
    let mut i = 0;
    while let Some(&c) = inner.get(i) {
        let c = if c == '\\' && i + 1 < inner.len() {
            i += 1;
            inner.get(i).copied().unwrap_or(c)
        } else {
            c
        };
        i += 1;
        if inner.get(i) == Some(&'-')
            && let Some(&hi) = inner.get(i + 1)
        {
            if hi < c {
                return Err(format!("[{c}-{hi}] is not in ascending order"));
            }
            out.push_str(&format!("{}-{}", lit(c), lit(hi)));
            i += 2;
        } else {
            out.push_str(&lit(c));
        }
    }
    out.push(']');
    Ok(out)
}

/// A piece of Replace with text.
#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    Lit(String),
    /// `^&`: the text found.
    Found,
    /// `\n` with wildcards, or `$n` / `${n}` / `\n` with a regex: group `n` (0 is the match).
    Group(usize),
    /// `${name}` / `$name` with a regex: a named group, resolved to a [`Piece::Group`] once the
    /// pattern is built ([`resolve_names`]); one left unresolved expands to nothing.
    Named(String),
    /// `^c`: the clipboard.
    Clip,
    /// A straight `"` or `'` typed as itself (not a regex, not with special characters off, which
    /// takes the text as written, and not given by its code such as `^034`): curled with smart
    /// quotes on, as typing curls it ([`Quotes`]).
    Quote(char),
}

/// How a quote typed in Replace with goes in (#7307).
#[derive(Clone, Copy, Debug)]
pub enum Quotes {
    /// As typed.
    Straight,
    /// Curled by the typing rule ("straight quotes with smart quotes"): `before` is the character
    /// in front of the match, `None` at a paragraph's start.
    Smart { before: Option<char> },
}

/// Read Replace with text: `^` codes (unless `literal`), `\1`–`\9` with wildcards, and with a
/// regex also `$n`, `${n}`, `${name}`, `$name`, `$$`, `\n` (paragraph mark), `\t` and `\\`.
/// Pushes the pending literal text, if any.
fn flush_literal(cur: &mut String, out: &mut Vec<Piece>) {
    if !cur.is_empty() {
        out.push(Piece::Lit(std::mem::take(cur)));
    }
}

/// The `^` code whose letter is `chars[i]` (`^&`, `^c`, a replace code or a numeric one): pushes
/// its piece and returns the characters it used, or `None` when it isn't a code.
fn caret_code(chars: &[char], i: usize, cur: &mut String, out: &mut Vec<Piece>) -> Option<usize> {
    let &n = chars.get(i)?;
    if n == '&' || n == 'c' {
        flush_literal(cur, out);
        out.push(if n == '&' { Piece::Found } else { Piece::Clip });
        return Some(1);
    }
    if let Some(ch) = replace_code(n) {
        cur.push(ch);
        return Some(1);
    }
    let (ch, used) = numeric_code(chars, i)?;
    cur.push(ch);
    Some(used)
}

pub fn parse_replace(with: &str, o: &Opts) -> Vec<Piece> {
    // With a regex, `special: false` turns off only the `^` codes; group references still expand.
    if o.literal && !o.regex {
        return vec![Piece::Lit(with.to_string())];
    }
    let chars: Vec<char> = with.chars().collect();
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        i += 1;
        if o.regex && (c == '$' || c == '\\') {
            match regex_ref(&chars, i, c) {
                Some((Ref::Char(ch), used)) => {
                    cur.push(ch);
                    i += used;
                }
                Some((Ref::Group(pc), used)) => {
                    flush_literal(&mut cur, &mut out);
                    out.extend(pc);
                    i += used;
                }
                // Not a reference or an escape: the character as written.
                None => cur.push(c),
            }
            continue;
        }
        if c == '\\' && o.wildcards {
            match chars.get(i) {
                Some(d) if d.is_ascii_digit() && *d != '0' => {
                    flush_literal(&mut cur, &mut out);
                    out.push(Piece::Group(d.to_digit(10).unwrap_or(0) as usize));
                    i += 1;
                    continue;
                }
                Some(&n) => {
                    cur.push(n);
                    i += 1;
                    continue;
                }
                None => {}
            }
        }
        if c == '^'
            && !o.literal
            && let Some(used) = caret_code(&chars, i, &mut cur, &mut out)
        {
            i += used;
            continue;
        }
        if matches!(c, '"' | '\'') && !o.regex {
            flush_literal(&mut cur, &mut out);
            out.push(Piece::Quote(c));
            continue;
        }
        cur.push(c);
    }
    flush_literal(&mut cur, &mut out);
    out
}

/// What a `$` or `\` starts in regex Replace with text.
enum Ref {
    /// An escape: `$$`, `\n`, `\t`, `\\`.
    Char(char),
    /// A group reference; `None` for a number too large to be a group (expands to nothing).
    Group(Option<Piece>),
}

/// A group named by its number or name, as the `regex` crate reads it.
fn group_ref(name: &str) -> Option<Piece> {
    if name.bytes().all(|b| b.is_ascii_digit()) { name.parse().ok().map(Piece::Group) } else { Some(Piece::Named(name.to_string())) }
}

/// Read a regex reference or escape after `c` (`$` or `\`) at `chars[i..]`: what it is and how
/// many characters it uses after `c`, or `None` when `c` is a plain character.
fn regex_ref(chars: &[char], i: usize, c: char) -> Option<(Ref, usize)> {
    let next = *chars.get(i)?;
    if c == '\\' {
        return match next {
            'n' => Some((Ref::Char(PARA_MARK), 1)),
            't' => Some((Ref::Char('\t'), 1)),
            // `\$` and `\^` keep a `$` or `^` as typed (no group, no `^` code).
            '\\' | '$' | '^' => Some((Ref::Char(next), 1)),
            '1'..='9' => Some((Ref::Group(next.to_digit(10).map(|d| Piece::Group(d as usize))), 1)),
            _ => None,
        };
    }
    if next == '$' {
        return Some((Ref::Char('$'), 1));
    }
    let rest = chars.get(i..).unwrap_or_default();
    if next == '{' {
        // `${…}`: everything up to the closing brace; unclosed or empty, the `$` is literal.
        let close = rest.iter().position(|&ch| ch == '}')?;
        let name: String = rest.get(1..close)?.iter().collect();
        if name.is_empty() {
            return None;
        }
        return Some((Ref::Group(group_ref(&name)), close + 1));
    }
    // `$name`: the longest run of letters, digits and `_`.
    let len = rest.iter().take_while(|ch| ch.is_ascii_alphanumeric() || **ch == '_').count();
    if len == 0 {
        return None;
    }
    let name: String = rest.get(..len)?.iter().collect();
    Some((Ref::Group(group_ref(&name)), len))
}

/// Turn named group references into numbered ones with `index` (a name's group number);
/// an unknown name is dropped, so it expands to nothing.
pub fn resolve_names(pieces: Vec<Piece>, index: &dyn Fn(&str) -> Option<usize>) -> Vec<Piece> {
    pieces
        .into_iter()
        .filter_map(|p| match p {
            Piece::Named(n) => index(&n).map(Piece::Group),
            p => Some(p),
        })
        .collect()
}

/// Searched text as it is inserted again: marks become paragraph breaks.
fn as_inserted(s: &str) -> String {
    // Object sentinels go back to the object character the paragraph text holds.
    s.chars()
        .map(|c| match c {
            SECT_MARK => '\r',
            OBJ_MARK..=FIELD_END => '\u{FFFC}',
            c => c,
        })
        .collect()
}

/// Fill in Replace with text for one match: `found` is the matched text, `group(n)` a group's.
/// A typed quote is curled by what goes in before it: the replacement so far, else `before`.
pub fn expand(pieces: &[Piece], found: &str, group: &dyn Fn(usize) -> Option<String>, clip: &str, quotes: Quotes) -> String {
    let mut out = String::new();
    for p in pieces {
        match p {
            Piece::Lit(t) => out.push_str(t),
            Piece::Found => out.push_str(&as_inserted(found)),
            Piece::Group(n) => out.push_str(&as_inserted(&group(*n).unwrap_or_default())),
            Piece::Clip => out.push_str(&clip.replace("\r\n", "\r").replace('\n', "\r")),
            Piece::Named(_) => {}
            Piece::Quote(q) => {
                let curly = match quotes {
                    Quotes::Smart { before } => super::text::smart_quote(out.chars().next_back().or(before), *q, None, false),
                    Quotes::Straight => None,
                };
                match curly {
                    Some(c) => out.push_str(c),
                    None => out.push(*q),
                }
            }
        }
    }
    out
}

/// Whether Replace with has a quote typed as itself, which smart quotes curl.
pub fn has_typed_quote(pieces: &[Piece]) -> bool {
    pieces.iter().any(|p| matches!(p, Piece::Quote(_)))
}

/// The match already reads as its replacement: the same text, with a curly quote of the same
/// kind (single or double) wherever the replacement has a curly one. Replace leaves such a match
/// alone and doesn't count it (#7307), so a typed `'` that also finds curly apostrophes keeps one
/// set the other way on purpose (’90s).
pub fn already_curled(found: &str, rep: &str) -> bool {
    let kind = |c: char| match c {
        '\u{2018}' | '\u{2019}' => Some('\''),
        '\u{201C}' | '\u{201D}' => Some('"'),
        _ => None,
    };
    found.chars().count() == rep.chars().count() && found.chars().zip(rep.chars()).all(|(f, r)| f == r || (kind(f).is_some() && kind(f) == kind(r)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finds(query: &str, hay: &str) -> bool {
        let c = compile(query, &Opts::default()).unwrap();
        regex::Regex::new(&c.pattern).unwrap().is_match(hay)
    }

    fn replaced(with: &str) -> String {
        expand(&parse_replace(with, &Opts::default()), "", &|_| None, "", Quotes::Straight)
    }

    fn curled(with: &str, o: &Opts, before: Option<char>) -> String {
        expand(&parse_replace(with, o), "", &|_| None, "", Quotes::Smart { before })
    }

    #[test]
    fn a_typed_quote_curls_by_what_goes_before_it_and_a_coded_one_stays_straight() {
        let o = Opts::default();
        // Opening at a paragraph's start or after a space, closing after a letter.
        assert_eq!(curled("\"", &o, None), "\u{201C}");
        assert_eq!(curled("\"", &o, Some(' ')), "\u{201C}");
        assert_eq!(curled("\"", &o, Some('d')), "\u{201D}");
        assert_eq!(curled("'", &o, Some('n')), "\u{2019}");
        // Inside the replacement, the text before it decides.
        assert_eq!(curled("\"quoted\"", &o, Some(' ')), "\u{201C}quoted\u{201D}");
        assert_eq!(curled(" 'a'", &o, Some('x')), " \u{2018}a\u{2019}");
        assert_eq!(curled("^p\"", &o, Some('x')), "\r\u{201C}");
        // Given by its code, a quote stays straight; with smart quotes off, typed ones do too.
        for code in ["^034", "^039", "^u34", "^0039"] {
            let straight = if code.ends_with("34") { "\"" } else { "'" };
            assert_eq!(curled(code, &o, Some('x')), straight, "{code}");
        }
        assert_eq!(replaced("\"a'"), "\"a'");
        // A regex replacement and an escaped wildcard one are taken as written.
        assert_eq!(curled("\"", &Opts { regex: true, ..o }, None), "\"");
        assert_eq!(curled("\\\"", &Opts { wildcards: true, ..o }, None), "\"");
        assert_eq!(curled("\"", &Opts { wildcards: true, ..o }, None), "\u{201C}");
    }

    #[test]
    fn a_match_already_curled_the_same_kind_reads_as_its_replacement() {
        assert!(already_curled("\u{2019}", "\u{2018}"));
        assert!(already_curled("don\u{2019}t", "don\u{2019}t"));
        assert!(already_curled("\u{201C}", "\u{201D}"));
        assert!(!already_curled("'", "\u{2019}"), "a straight quote is curled");
        assert!(!already_curled("\u{2019}", "\u{201D}"), "a single quote isn't a double one");
        assert!(!already_curled("dont", "don\u{2019}t"));
    }

    #[test]
    fn normal_numeric_codes_preserve_controls_and_unicode_scalars() {
        for (query, text) in [("^1", "\u{1}"), ("^127", "\u{7f}"), ("^u150", "\u{96}"), ("^u128512", "😀"), ("^u000000169", "©")] {
            assert!(finds(query, text), "{query}");
        }
        for query in ["^0", "^128", "^169", "^233", "^00169", "^u55296", "^u1114112"] {
            assert!(!finds(query, query), "invalid numeric code {query} must not become literal text");
        }
        // Wildcard and Replace with decoding retain their existing control filtering.
        for query in ["^10", "^127", "^u150"] {
            let c = compile(query, &Opts { wildcards: true, ..Opts::default() }).unwrap();
            assert!(regex::Regex::new(&c.pattern).unwrap().is_match(query));
            assert_eq!(replaced(query), query);
        }
    }

    #[test]
    fn ansi_codes_128_to_159_are_windows_1252() {
        for (code, ch) in [("^0151", '\u{2014}'), ("^0150", '\u{2013}'), ("^0128", '\u{20AC}'), ("^0145", '\u{2018}')] {
            let hay = format!("a{ch}b");
            assert!(finds(code, &hay), "{code} should find {ch:?}");
            assert!(!finds(code, code), "{code} should not match its literal text");
            let w = Opts { wildcards: true, ..Opts::default() };
            let c = compile(code, &w).unwrap();
            assert!(regex::Regex::new(&c.pattern).unwrap().is_match(&hay), "wildcard {code} should find {ch:?}");
        }
        assert_eq!(replaced("x^0151y"), "x\u{2014}y");
        assert_eq!(replaced("^0128"), "\u{20AC}");
        // Unchanged: other codes and the undefined Windows-1252 slots.
        assert!(finds("^13", "a\rb"));
        assert!(finds("^0065", "A"));
        for undefined in ["^0129", "^0141", "^0143", "^0144", "^0157"] {
            assert_eq!(replaced(undefined), undefined);
        }
        // Without the leading zero the code is not read as Windows-1252.
        assert!(!finds("^151", "\u{2014}"));
        assert!(!finds("^150", "\u{2013}"));
    }

    #[test]
    fn hangul_compose_decompose_and_canonical_ranges() {
        let nfd_hangul = "\u{1112}\u{1161}\u{11AB}\u{1100}\u{1173}\u{11AF}";
        assert_eq!(nfd_hangul.len(), 18);
        assert_eq!("한글".len(), 6);
        assert_eq!(compose_hangul(nfd_hangul), "한글");
        assert_eq!(compose_hangul("\u{AC00}\u{11AB}"), "간");
        assert_eq!(compose_hangul("plain ASCII 123"), "plain ASCII 123");

        for ch in ['가', '하', '한', '글', '힣'] {
            let (l, v, t) = decompose_hangul_syllable(ch).unwrap();
            let mut s = String::new();
            s.push(l);
            s.push(v);
            if let Some(t) = t {
                s.push(t);
            }
            assert_eq!(compose_hangul(&s), ch.to_string());
        }
        assert_eq!(decompose_hangul_syllable('A'), None);

        assert_eq!(canonical_match_ranges(nfd_hangul, "한글"), vec![(0, 18)]);
        assert_eq!(canonical_match_ranges("한글", nfd_hangul), vec![(0, 6)]);
        assert_eq!(canonical_match_ranges("한\u{1100}\u{1173}\u{11AF}과 \u{1112}\u{1161}\u{11AB}글", "한글"), vec![(0, 12), (16, 28)]);

        // An LV syllable (`하` / `하`) never matches the LV prefix of `한` / `한`.
        for hay in ["한", "\u{1112}\u{1161}\u{11AB}", "\u{D558}\u{11AB}"] {
            for needle in ["하", "\u{1112}\u{1161}"] {
                assert!(canonical_match_ranges(hay, needle).is_empty(), "hay={hay:?} needle={needle:?}");
            }
        }
        let canon_han = CanonicalHay::new("\u{1112}\u{1161}\u{11AB}", 10);
        assert_eq!(canon_han.as_str(), "한");
        assert_eq!(canon_han.to_hay_offset(0), Some(10));
        assert_eq!(canon_han.to_hay_offset(3), Some(19));
        assert_eq!(canon_han.to_hay_offset(1), None);
        assert_eq!(canon_han.to_hay_offset(6), None);
    }

    #[test]
    fn canonical_hay_and_compile_cover_nfd_hangul_wildcards_and_specials() {
        // Fast path: non-Jamo slices borrow directly with exact offset mapping.
        let fast = "한글 ASCII 😀";
        let canon_fast = CanonicalHay::new(fast, 5);
        assert!(std::ptr::eq(canon_fast.as_str().as_ptr(), fast.as_ptr()));
        assert_eq!(canon_fast.to_hay_offset(0), Some(5));
        assert_eq!(canon_fast.to_hay_offset(fast.len()), Some(5 + fast.len()));
        assert_eq!(canon_fast.to_hay_offset(1), None);

        // `compile("하", &Opts::default())` emits literal `"하"` (no raw Jamo prefix alternation).
        let c_ha = compile("하", &Opts::default()).unwrap();
        assert_eq!(c_ha.pattern, "하");
        assert!(!regex::Regex::new(&c_ha.pattern).unwrap().is_match("\u{1112}\u{1161}\u{11AB}"));

        let search_canon = |query: &str, opts: &Opts, hay: &str| -> Vec<(usize, usize)> {
            let c = compile(query, opts).unwrap();
            let re = regex::RegexBuilder::new(&c.pattern).case_insensitive(c.case_insensitive).build().unwrap();
            let canon = CanonicalHay::new(hay, 0);
            re.find_iter(canon.as_str()).filter_map(|m| Some((canon.to_hay_offset(m.start())?, canon.to_hay_offset(m.end())?))).collect()
        };
        let w = Opts { wildcards: true, ..Opts::default() };

        // Wildcard `"가*하"` on NFD `"가한하"` matches the full 21-byte range.
        let nfd_gahanha = "\u{1100}\u{1161}\u{1112}\u{1161}\u{11AB}\u{1112}\u{1161}";
        assert_eq!(search_canon("가*하", &w, nfd_gahanha), vec![(0, 21)]);

        // Wildcard quantifiers `"하@"` and `"하{1,2}"` on NFD `"하한"` match `"하"` (`0..6`).
        let nfd_hahan = "\u{1112}\u{1161}\u{1112}\u{1161}\u{11AB}";
        assert_eq!(search_canon("하@", &w, nfd_hahan), vec![(0, 6)]);
        assert_eq!(search_canon("하{1,2}", &w, nfd_hahan), vec![(0, 6)]);

        // 3-char patterns (`^?^?^?`, `^$^$^$`, `???`) do not match 1-syllable NFD `"한"`.
        let nfd_han = "\u{1112}\u{1161}\u{11AB}";
        assert!(search_canon("^?^?^?", &Opts::default(), nfd_han).is_empty());
        assert!(search_canon("^$^$^$", &Opts::default(), nfd_han).is_empty());
        assert!(search_canon("???", &w, nfd_han).is_empty());

        // Wildcard character classes (`[하]`, `[\u{1112}\u{1161}]`, `[가-나]`, `[!하]`) on NFD.
        let nfd_ha = "\u{1112}\u{1161}";
        let nfd_ga = "\u{1100}\u{1161}";
        assert_eq!(search_canon("[하]", &w, nfd_ha), vec![(0, 6)]);
        assert_eq!(search_canon("[\u{1112}\u{1161}]", &w, nfd_ha), vec![(0, 6)]);
        assert_eq!(search_canon("[가-나]", &w, nfd_ga), vec![(0, 6)]);
        assert!(search_canon("[!하]", &w, nfd_ha).is_empty());
        assert_eq!(search_canon("[!하]", &w, nfd_han), vec![(0, 9)]);
    }
}
