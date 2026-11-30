//! Asian typography line-breaking rules (the paragraph's `kinsoku` and `word_wrap` flags), applied
//! on top of the Unicode line-break opportunities (UAX #14).
//!
//! - Kinsoku on (the default): which characters may not start or end a line depends on the text's
//!   East Asian language and the document's settings ([`Rules`], Word-measured): Japanese takes
//!   the standard set, or the strict one (which also keeps the small kana and the prolonged sound
//!   mark off a line start) when the document asks for it, or the document's own lists; Chinese
//!   (PRC, Singapore) takes the Chinese set or its own lists; text in an explicit non-CJK East
//!   Asian language takes no lists. Between two East Asian characters a line may break wherever
//!   these sets allow, even where UAX #14 would not (before a small kana, `ー` or `々`). Traditional
//!   Chinese and Korean keep the one fixed set ([`Rules::LEGACY`]). A line too narrow for any
//!   opportunity still takes the emergency break in `para::break_lines`.
//! - Kinsoku off: a line may break between any two East Asian characters, punctuation included.
//! - Word wrap off: Latin words may break at any character.
//! - Automatic spacing (`autoSpaceDE`, `autoSpaceDN`): which neighbouring characters get room
//!   between Asian text and Latin text or digits ([`auto_space`]).
//!
//! Only East Asian characters are in the lists, and the extra breaks need letters on both sides,
//! so text with no East Asian characters breaks exactly as before unless word wrap is off.

use unicode_segmentation::UnicodeSegmentation;

/// 行頭禁則: the fixed set of East Asian characters a line may not start with that Traditional
/// Chinese and Korean text keeps ([`Rules::LEGACY`], not measured), and that [`no_line_start`]
/// tests, grouped as JIS X 4051 §4 does:
/// - 小書きの仮名 (small kana): hiragana `ぁぃぅぇぉっゃゅょゎゕゖ`, katakana `ァィゥェォッャュョヮヵヶ`,
///   the katakana phonetic extensions (U+31F0…U+31FF) and the halfwidth small kana `ｧｨｩｪｫｬｭｮｯ`;
/// - 長音記号 (the prolonged sound mark): `ー` and its halfwidth form `ｰ`;
/// - 繰り返し記号 (iteration marks, with the sound marks): `゛゜ヽヾゝゞ々〻ﾞﾟ`;
/// - 閉じ括弧類 and the rest: closing brackets and quotes, the ideographic comma and full stop,
///   the fullwidth and halfwidth punctuation, the middle dot, `％` and `￠`.
const NO_START: &str = "ぁぃぅぇぉっゃゅょゎゕゖァィゥェォッャュョヮヵヶㇰㇱㇲㇳㇴㇵㇶㇷㇸㇹㇺㇻㇼㇽㇾㇿｧｨｩｪｫｬｭｮｯーｰ゛゜ヽヾゝゞ々〻ﾞﾟ、。，．・：；？！〉》」』】〕〗〙〛〞〟）］｝｠｡｣､･％￠";

/// East Asian characters a line may not end with: opening brackets and quotes, currency signs.
const NO_END: &str = "〈《「『【〔〖〘〚〝（［｛｟｢＄￡￥";

// The sets Word applies by language (Word-measured; the Latin members only count next to East
// Asian text, so breaks between Latin words, digits and spaces are left alone).
macro_rules! common_no_start {
    () => {
        "、。，．：；？！〉》」』】〕）］｝％￠!%),.:;?]}¢°’”‰′″℃"
    };
}
macro_rules! common_no_end {
    () => {
        "〈《「『【〔（［｛＄￡￥([{£¥‘“$"
    };
}
/// Japanese, standard: also the iteration and sound marks, the middle dot and the halfwidth marks.
const JA_NO_START: &str = concat!(common_no_start!(), "゛゜ヽヾゝゞ々ﾞﾟ・｡｣､･");
/// Japanese, strict (`w:strictFirstAndLastChars`): also the small kana and the prolonged sound mark.
const JA_STRICT_NO_START: &str = concat!(common_no_start!(), "゛゜ヽヾゝゞ々ﾞﾟ・｡｣､･", "ぁぃぅぇぉっゃゅょゎァィゥェォッャュョヮヵヶｧｨｩｪｫｬｭｮｯーｰ");
const JA_NO_END: &str = concat!(common_no_end!(), "｢");
/// Chinese (PRC, Singapore).
const ZH_NO_START: &str = concat!(common_no_start!(), "〗〞～");
const ZH_NO_END: &str = concat!(common_no_end!(), "〖〝");

/// The kinsoku sets for text in one language.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rules<'a> {
    /// Characters a line may not start with.
    pub no_start: &'a str,
    /// Characters a line may not end with.
    pub no_end: &'a str,
    /// Whether a line may break between two East Asian characters wherever the sets allow, even
    /// where UAX #14 has no opportunity (`false`: only UAX #14's opportunities, minus the sets).
    pub open: bool,
}

impl<'a> Rules<'a> {
    /// Japanese, standard: Word's default.
    pub const JAPANESE: Rules<'static> = Rules { no_start: JA_NO_START, no_end: JA_NO_END, open: true };
    /// Japanese, strict.
    pub const JAPANESE_STRICT: Rules<'static> = Rules { no_start: JA_STRICT_NO_START, no_end: JA_NO_END, open: true };
    /// Simplified Chinese.
    pub const CHINESE: Rules<'static> = Rules { no_start: ZH_NO_START, no_end: ZH_NO_END, open: true };
    /// An explicit East Asian language that is not Chinese, Japanese or Korean: no lists.
    pub const NONE: Rules<'static> = Rules { no_start: "", no_end: "", open: true };
    /// Traditional Chinese and Korean, not measured: the one fixed set WordCraft has always used.
    pub const LEGACY: Rules<'static> = Rules { no_start: NO_START, no_end: NO_END, open: false };

    /// The sets for text whose East Asian language is `lang` (`w:lang`'s `w:eastAsia`; `None`
    /// when neither the run, its styles nor the document defaults set one) in a document with
    /// the kinsoku settings `k`.
    pub fn for_lang(lang: Option<&str>, k: &'a wordcraft_doc::KinsokuSettings) -> Rules<'a> {
        let custom = |tag: &str| {
            k.custom_for(tag).map(|c| Rules {
                no_start: c.no_start.as_deref().unwrap_or_default(),
                no_end: c.no_end.as_deref().unwrap_or_default(),
                open: true,
            })
        };
        // No language anywhere: taken as Japanese (not measured).
        let lang = lang.map(str::trim).filter(|l| !l.is_empty()).unwrap_or("ja-JP");
        let primary = lang.split(['-', '_']).next().unwrap_or_default();
        if primary.eq_ignore_ascii_case("ja") {
            if k.strict { Rules::JAPANESE_STRICT } else { custom("ja-JP").unwrap_or(Rules::JAPANESE) }
        } else if ["zh-CN", "zh-SG"].iter().any(|t| t.eq_ignore_ascii_case(lang)) {
            custom(lang).unwrap_or(Rules::CHINESE)
        } else if primary.eq_ignore_ascii_case("zh") || primary.eq_ignore_ascii_case("ko") {
            Rules::LEGACY
        } else {
            Rules::NONE
        }
    }
}

/// The closing punctuation [`closing_punct`] covers: [`NO_START`]'s marks without the small kana
/// and the prolonged sound mark, which may not start a line either but don't end text.
const CLOSING_PUNCT: &str = "、。，．・：；？！゛゜ヽヾゝゞ々〻〉》」』】〕〗〙〛〞〟）］｝｠｡｣､･ﾞﾟ％￠";

/// Whether `c` is closing punctuation: a mark that ends text and may not start a line (the
/// ideographic comma and full stop, closing brackets and quotes, the middle dot, ...). With the
/// paragraph's `w:overflowPunct` one that would start the next line hangs past the right margin.
pub fn closing_punct(c: char) -> bool {
    CLOSING_PUNCT.contains(c)
}

/// Whether kinsoku forbids `c` at the start of a line (行頭禁則).
pub(crate) fn no_line_start(c: char) -> bool {
    NO_START.contains(c)
}

/// Whether `c` is East Asian text: CJK ideographs, kana, bopomofo, CJK punctuation, and
/// fullwidth/halfwidth forms (not spaces, not combining sound marks).
pub fn is_east_asian(c: char) -> bool {
    matches!(c as u32,
        0x2E80..=0x2FFF          // radicals, ideographic description
        | 0x3001..=0x303F        // CJK symbols and punctuation (not the ideographic space)
        | 0x3040..=0x3098        // hiragana
        | 0x309B..=0x30FF        // sound marks, katakana
        | 0x3100..=0x312F        // bopomofo
        | 0x3190..=0x31FF        // kanbun, CJK strokes, katakana extensions
        | 0x3400..=0x4DBF        // CJK extension A
        | 0x4E00..=0x9FFF        // CJK unified ideographs
        | 0xF900..=0xFAFF        // compatibility ideographs
        | 0xFE30..=0xFE4F        // CJK compatibility forms
        | 0xFF01..=0xFFEF        // fullwidth and halfwidth forms
        | 0x20000..=0x3FFFF) // supplementary ideographs
}

/// Whether `c` is a double-byte (full-width) character for "Balance SBCS characters and DBCS
/// characters": the East Asian characters except the half-width forms (half-width katakana,
/// hangul and symbols), plus the ideographic space and the hangul syllables.
pub(crate) fn is_double_byte(c: char) -> bool {
    match c as u32 {
        0xFF61..=0xFFDC | 0xFFE8..=0xFFEE => false,
        0x3000 | 0xAC00..=0xD7A3 => true,
        _ => is_east_asian(c),
    }
}

/// Adjust the break opportunities `opps` (byte offsets into `text`: a line may start there) for
/// the paragraph's kinsoku and word-wrap settings, with Word's default sets for text with no East
/// Asian language. The result is sorted and has no duplicates.
pub fn apply(text: &str, opps: &mut Vec<usize>, kinsoku: bool, word_wrap: bool) {
    apply_with(text, opps, kinsoku, word_wrap, |_| Rules::JAPANESE);
}

/// [`apply`], with `rules(i)` the kinsoku sets for the character at byte offset `i` of `text`.
/// A break is kept off the start of a line by the next character's sets, and off its end by the
/// previous character's.
pub fn apply_with<'r>(text: &str, opps: &mut Vec<usize>, kinsoku: bool, word_wrap: bool, rules: impl Fn(usize) -> Rules<'r>) {
    let next_char = |i: usize| text.get(i..).and_then(|t| t.chars().next());
    let prev_char = |i: usize| text.get(..i).and_then(|t| t.chars().next_back());
    if kinsoku {
        // Whether the sets forbid a line starting at `i` (the Latin members only next to East
        // Asian text).
        let forbidden = |i: usize| {
            let (p, n) = (prev_char(i), next_char(i));
            let ea = |c: Option<char>| c.is_some_and(is_east_asian);
            let start = n.is_some_and(|c| rules(i).no_start.contains(c) && (is_east_asian(c) || ea(p)));
            let end = p.is_some_and(|c| {
                let at = i.saturating_sub(c.len_utf8());
                rules(at).no_end.contains(c) && (is_east_asian(c) || ea(n))
            });
            start || end
        };
        // Between two East Asian characters, wherever the sets allow.
        for (i, c) in text.char_indices().skip(1) {
            if is_east_asian(c)
                && let Some(p) = prev_char(i)
                && is_east_asian(p)
                && rules(i).open
                && rules(i.saturating_sub(p.len_utf8())).open
            {
                opps.push(i);
            }
        }
        opps.retain(|&i| !forbidden(i));
    } else {
        // Between any two East Asian characters.
        for (i, c) in text.char_indices().skip(1) {
            if is_east_asian(c) && prev_char(i).is_some_and(is_east_asian) {
                opps.push(i);
            }
        }
    }
    if word_wrap {
        // Word's default `<w:wordWrap/>`: Korean wraps by space-delimited 어절 (like Latin words),
        // not between syllables as UAX #14's `H2`/`H3`/`JL`/`JV`/`JT` classes allow. Keep breaks
        // after spaces, hyphens and CJK ideographs (`漢字|한글`, `서울-|부산`), while keeping mixed
        // Latin/digit+Hangul words (`macOS에서`, `Word를`, `2026년에`) and attached brackets/percent
        // (`(한국어)를`, `한국어(Korean)`, `50%가`) intact.
        opps.retain(|&i| {
            let (Some(p), Some(n)) = (prev_char(i), next_char(i)) else { return true };
            if is_non_ea_word_char(p) && is_non_ea_word_char(n) && (is_hangul(p) || is_hangul(n)) {
                return false;
            }
            if is_hangul(p) && matches!(n, '.' | ',' | '!' | '?' | ':' | ';' | '…' | ')' | ']' | '}' | '”' | '’' | '(' | '[' | '{') {
                return false;
            }
            if matches!(p, ')' | ']' | '}' | '%' | '‰' | '」' | '』' | '）' | '〉' | '》' | '】' | '〕' | '〗' | '〙' | '〛' | '］' | '｝')
                && is_hangul(n)
            {
                return false;
            }
            true
        });
    } else {
        // Between any two letters or digits that are not East Asian (whole graphemes, so accents
        // and NFD conjoining Hangul Jamo stay with their syllables).
        let breakable = |g: &str| g.chars().next().is_some_and(|c| is_hangul(c) || (c.is_alphanumeric() && !is_east_asian(c)));
        let mut prev: Option<&str> = None;
        for (i, g) in text.grapheme_indices(true) {
            if prev.is_some_and(breakable) && breakable(g) {
                opps.push(i);
            }
            prev = Some(g);
        }
        if kinsoku {
            opps.retain(|&i| {
                let (Some(p), Some(n)) = (prev_char(i), next_char(i)) else { return true };
                !(matches!(p, ')' | ']' | '}' | '%' | '‰' | '」' | '』' | '）' | '〉' | '》' | '】' | '〕' | '〗' | '〙' | '〛' | '］' | '｝')
                    && is_hangul(n))
            });
        }
    }
    // Never split a conjoining Hangul Jamo syllable across lines, regardless of kinsoku/word_wrap.
    opps.retain(|&i| !prev_char(i).zip(next_char(i)).is_some_and(|(p, n)| splits_conjoining_jamo(p, n)));
    opps.sort_unstable();
    opps.dedup();
}

/// A Hangul or non-East-Asian word character (letters, digits and combining marks/joiners,
/// excluding U+200B zero-width space so explicit break opportunities stay intact).
fn is_non_ea_word_char(c: char) -> bool {
    is_hangul(c)
        || (!is_east_asian(c)
            && (c.is_alphanumeric()
                || (!c.is_ascii()
                    && !c.is_control()
                    && c != '\u{200B}'
                    && matches!(unicode_bidi::bidi_class(c), unicode_bidi::BidiClass::NSM | unicode_bidi::BidiClass::BN))))
}

/// Whether breaking between `prev` and `next` splits a conjoining Hangul Jamo syllable (`L+V+T`).
fn splits_conjoining_jamo(prev: char, next: char) -> bool {
    let (p, n) = (u32::from(prev), u32::from(next));
    let is_l = |u: u32| matches!(u, 0x1100..=0x115F | 0xA960..=0xA97F);
    let is_v = |u: u32| matches!(u, 0x1160..=0x11A7 | 0xD7B0..=0xD7C6);
    let is_t = |u: u32| matches!(u, 0x11A8..=0x11FF | 0xD7CB..=0xD7FF);
    let is_s = |u: u32| matches!(u, 0xAC00..=0xD7A3);
    (is_l(p) && (is_l(n) || is_v(n))) || ((is_v(p) || is_s(p)) && (is_v(n) || is_t(n))) || (is_t(p) && is_t(n))
}

/// Which of two adjacent characters is the Asian one, when the paragraph's automatic spacing puts
/// room between them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AsianSide {
    Left,
    Right,
}

/// Whether the paragraph's `autoSpaceDE` (Asian and Latin text) or `autoSpaceDN` (Asian text and
/// digits) spaces `a` from the `b` right after it, and which side is Asian. Asian text is
/// ideographs, kana and bopomofo, not their punctuation: Word leaves "5、" and "、8" alone. Hangul
/// is neither Asian nor Latin here, and Latin punctuation such as `%` or `(` is not Latin.
pub fn auto_space(a: char, b: char, de: bool, dn: bool) -> Option<AsianSide> {
    let spaced = |other: char| (de && is_latin_letter(other)) || (dn && other.is_ascii_digit());
    if is_asian_text(a) && spaced(b) {
        Some(AsianSide::Left)
    } else if is_asian_text(b) && spaced(a) {
        Some(AsianSide::Right)
    } else {
        None
    }
}

fn is_asian_text(c: char) -> bool {
    is_east_asian(c) && c.is_alphanumeric() && !is_hangul(c)
}

fn is_latin_letter(c: char) -> bool {
    c.is_alphabetic() && !is_east_asian(c) && !is_hangul(c)
}

/// Hangul jamo, compatibility jamo, extended jamo, syllables and halfwidth Hangul.
fn is_hangul(c: char) -> bool {
    matches!(c as u32, 0x1100..=0x11FF | 0x3130..=0x318F | 0xA960..=0xA97F | 0xAC00..=0xD7FF | 0xFFA0..=0xFFDC)
}

#[cfg(test)]
mod tests {
    use super::{AsianSide, apply, auto_space, closing_punct, no_line_start};

    #[test]
    fn closing_punctuation_is_the_marks_of_the_no_start_set() {
        for c in ['、', '。', '，', '．', '・', '：', '；', '？', '！', '」', '』', '】', '〕', '）', '｡', '｣', '％'] {
            assert!(closing_punct(c) && no_line_start(c), "{c} closes text");
        }
        // Small kana and the prolonged sound mark may not start a line but end no text; opening
        // brackets, ideographs and Latin punctuation are no closing punctuation either.
        for c in ['っ', 'ャ', 'ー', '「', '（', '漢', 'あ', '.', ',', 'A', ' '] {
            assert!(!closing_punct(c), "{c} does not close text");
        }
    }

    #[test]
    fn auto_space_pairs() {
        crate::test_fonts();
        assert_eq!(auto_space('院', '9', true, true), Some(AsianSide::Left));
        assert_eq!(auto_space('A', 'カ', true, true), Some(AsianSide::Right));
        assert_eq!(auto_space('院', '9', true, false), None);
        assert_eq!(auto_space('A', '字', false, true), None);
        for (a, b) in [('5', '、'), ('、', '8'), ('漢', '%'), ('漢', '한'), ('한', 'A'), ('a', 'b'), ('漢', '字'), ('漢', '１')] {
            assert_eq!(auto_space(a, b, true, true), None, "{a}{b}");
        }
    }

    /// Where a line may start, as the text from there to the next opportunity.
    fn breaks(text: &str, kinsoku: bool, word_wrap: bool) -> Vec<String> {
        let mut opps: Vec<usize> = unicode_linebreak::linebreaks(text).map(|(i, _)| i).filter(|&i| i < text.len()).collect();
        apply(text, &mut opps, kinsoku, word_wrap);
        opps.iter().map(|&i| text.get(i..).and_then(|t| t.chars().next()).map(String::from).unwrap_or_default()).collect()
    }

    #[test]
    fn kinsoku_and_word_wrap_break_opportunities() {
        crate::test_fonts();
        let ja = "日本語、「漢字」。テスト";
        let on = breaks(ja, true, true);
        for c in ["、", "」", "。", "漢"] {
            assert!(!on.iter().any(|s| s == c), "kinsoku: no line starts with {c}: {on:?}");
        }
        assert!(on.iter().any(|s| s == "「"), "a line may start at an opening bracket: {on:?}");
        assert!(on.iter().any(|s| s == "テ"), "{on:?}");
        let off = breaks(ja, false, true);
        for c in ["、", "」", "。", "漢"] {
            assert!(off.iter().any(|s| s == c), "kinsoku off: a line may start with {c}: {off:?}");
        }
        // Latin text: unchanged by kinsoku, broken anywhere without word wrap.
        let en = "Hello wonderful (world), 50%.";
        assert_eq!(breaks(en, true, true), breaks(en, false, true));
        assert_eq!(breaks(en, true, true), ["w", "(", "5"]);
        let any = breaks("Hello café", true, false);
        assert_eq!(any, ["e", "l", "l", "o", "c", "a", "f", "é"]);
    }

    /// Where a line may start under `rules`.
    fn breaks_with(text: &str, rules: super::Rules<'static>) -> Vec<String> {
        let mut opps: Vec<usize> = unicode_linebreak::linebreaks(text).map(|(i, _)| i).filter(|&i| i < text.len()).collect();
        super::apply_with(text, &mut opps, true, true, |_| rules);
        opps.iter().map(|&i| text.get(i..).and_then(|t| t.chars().next()).map(String::from).unwrap_or_default()).collect()
    }

    #[test]
    fn kinsoku_no_line_starts_with_a_small_kana_or_the_prolonged_sound_mark() {
        // A break opportunity sits right before each of these (after a kanji, or after a 、).
        // Word's strict Japanese set (`w:strictFirstAndLastChars`) drops it; its standard set, the
        // default, keeps it (Word-measured). ゕ and ㇺ may start a line in both.
        let ja = "漢っ、ゃ漢ー漢ッ漢ャ漢ゕ漢ヶ漢ㇺ漢ｯ漢ｬ漢ｰ";
        let non_starters = ["っ", "ゃ", "ー", "ッ", "ャ", "ヶ", "ｯ", "ｬ", "ｰ"];
        let strict = breaks_with(ja, super::Rules::JAPANESE_STRICT);
        for c in non_starters {
            assert!(!strict.iter().any(|s| s == c), "strict: no line starts with {c}: {strict:?}");
        }
        let standard = breaks(ja, true, true);
        for c in non_starters.iter().chain(&["ゕ", "ㇺ"]) {
            assert!(standard.iter().any(|s| s == c), "standard: a line may start with {c}: {standard:?}");
        }
        for c in ["ゕ", "ㇺ"] {
            assert!(strict.iter().any(|s| s == c), "strict: a line may start with {c}: {strict:?}");
        }
        // Kinsoku off: a line may break between any two East Asian characters, these included.
        let off = breaks(ja, false, true);
        for c in non_starters {
            assert!(off.iter().any(|s| s == c), "kinsoku off: a line may start with {c}: {off:?}");
        }
        // Text with no East Asian characters breaks exactly as before either way.
        let en = "Hello wonderful (world), 50%.";
        assert_eq!(breaks(en, true, true), breaks(en, false, true));
        assert_eq!(breaks(en, true, true), ["w", "(", "5"]);
        assert_eq!(breaks_with(en, super::Rules::JAPANESE_STRICT), ["w", "(", "5"]);
        assert_eq!(breaks_with(en, super::Rules::CHINESE), ["w", "(", "5"]);
    }

    #[test]
    fn korean_word_wrap_breaks_by_eojeol_and_preserves_syllables_when_off() {
        // Default word_wrap == true: Korean wraps at spaces (어절), never between syllables or before trailing punctuation.
        assert_eq!(breaks("한국어 문서입니다.", true, true), ["문"]);
        assert_eq!(breaks("한국어 문서입니다.", false, true), ["문"]);
        // Mixed English/digit stems + Korean particles stay together as single 어절 units.
        assert_eq!(breaks("macOS에서 Word를 2026년에", true, true), ["W", "2"]);
        // CJK ideographs still break before Hangul, while Hangul syllables stay joined.
        assert_eq!(breaks("漢字한글", true, true), ["字", "한"]);
        // Hyphens allow breaking before the post-hyphen Hangul word.
        assert_eq!(breaks("서울-부산", true, true), ["부"]);
        // Opening/closing brackets and quotes stay attached to the enclosed Korean word.
        assert!(breaks("(한국어)", true, true).is_empty());
        assert!(breaks("“한국어”", true, true).is_empty());
        assert!(breaks("(한국어)를", true, true).is_empty());
        assert_eq!(breaks("안녕 (한국어) 문서", true, true), ["(", "문"]);
        assert_eq!(breaks("안녕 “한국어” 문서", true, true), ["“", "문"]);
        // NFD decomposed Hangul ("한글 문서") also wraps only at spaces when word_wrap == true.
        let nfd = "\u{1112}\u{1161}\u{11AB}\u{1100}\u{1173}\u{11AF} \u{1106}\u{116E}\u{11AB}\u{1109}\u{1165}";
        assert_eq!(breaks(nfd, true, true), ["\u{1106}"]);
        // word_wrap == false (`<w:wordWrap w:val="0"/>`): syllable breaks are permitted, while
        // kinsoku still protects punctuation and NFD conjoining Jamo never split mid-syllable.
        assert_eq!(breaks("한국어 문서입니다.", true, false), ["국", "어", "문", "서", "입", "니", "다"]);
        assert_eq!(breaks("한국어。", true, false), ["국", "어"]);
        assert_eq!(breaks(nfd, true, false), ["\u{1100}", "\u{1106}", "\u{1109}"]);
        assert_eq!(breaks(nfd, false, false), ["\u{1100}", "\u{1106}", "\u{1109}"]);
    }

    #[test]
    fn korean_word_wrap_keeps_braces_and_cjk_closing_brackets_attached() {
        // ASCII opening brace `{` after Hangul stays attached just like `(` and `[`.
        assert!(breaks("한글{중괄호}", true, true).is_empty());
        assert!(breaks("한글{중괄호}를", true, true).is_empty());
        assert_eq!(breaks("안녕 한글{중괄호} 문서", true, true), ["한", "문"]);

        // Korean particles after CJK closing brackets and corner quotes stay attached.
        for token in ["「한글」을", "『한국어』가", "《문서》를", "（한글）을", "【제목】이", "〈항목〉은", "〔부록〕에"]
        {
            assert!(breaks(token, true, true).is_empty(), "{token}: {:?}", breaks(token, true, true));
        }
        assert_eq!(breaks("안녕 「한글」을 읽다", true, true), ["「", "읽"]);
        assert_eq!(breaks("안녕 『한국어』가 좋다", true, true), ["『", "좋"]);
        // With `word_wrap = false` and `kinsoku = true`, inter-syllable breaks remain permitted
        // while closing-bracket + Hangul particle boundaries stay protected.
        assert_eq!(breaks("「조항」을", true, false), ["항"]);
        assert!(breaks("「조항」을", false, false).contains(&"을".to_string()));
        // Explicit U+200B zero-width space keeps its break opportunity under `word_wrap = true`,
        // whereas U+2060 word joiner suppresses breaking.
        assert_eq!(breaks("한국어\u{200B}단어", true, true), ["단"]);
        assert!(breaks("한국어\u{2060}단어", true, true).is_empty());
    }

    /// Byte offsets where a line may *start* after UAX #14 + [`apply`].
    fn start_offsets(text: &str, kinsoku: bool, word_wrap: bool) -> Vec<usize> {
        let mut opps: Vec<usize> = unicode_linebreak::linebreaks(text).map(|(i, _)| i).filter(|&i| i < text.len()).collect();
        apply(text, &mut opps, kinsoku, word_wrap);
        opps
    }

    /// Closing punctuation must not begin a line when kinsoku is on.
    ///
    /// Rules: Word/OOXML Asian typography (`w:kinsoku`); aligns with JLREQ prohibited line-start
    /// characters for 、。」 etc. UAX #14 already forbids many of these (LB13/LB14 family); the
    /// kinsoku lists reinforce the Japanese/Chinese sets.
    #[test]
    fn kinsoku_forbids_line_start_on_closing_japanese_punctuation() {
        // 「今日は、晴れです。」— break must not start at 、 or 。
        let t = "今日は、晴れです。";
        let opps = start_offsets(t, true, true);
        for punct in ['、', '。'] {
            let i = t.find(punct).unwrap();
            assert!(!opps.contains(&i), "UAX#14+kinsoku: no line start at {punct} (off {i}): {opps:?}");
        }
        // A line may still start at 晴, after the comma.
        let hare = t.find('晴').unwrap();
        assert!(opps.contains(&hare), "{opps:?}");
    }

    /// Opening punctuation must not end a line when kinsoku is on (no opportunity *after* it
    /// that would leave it at the line end alone as the previous character of a break).
    ///
    /// JLREQ / Word kinsoku: 「『【（ must not sit at line end.
    #[test]
    fn kinsoku_forbids_break_after_opening_japanese_punctuation() {
        let t = "彼は「こんにちは」と言った。";
        let opps = start_offsets(t, true, true);
        // Opportunity immediately after 「 would make 「 the last character of the previous line.
        let after_open = t.find('「').unwrap() + '「'.len_utf8();
        assert!(!opps.contains(&after_open), "no break after opening 「: {opps:?}");
    }

    /// Mixed Latin/CJK: Latin word breaks still follow UAX #14; CJK characters remain East Asian
    /// for kinsoku classification (`is_east_asian`).
    #[test]
    fn mixed_latin_cjk_break_opportunities_respect_kinsoku_punctuation() {
        let t = "WordCraftは「open」です。";
        let opps = start_offsets(t, true, true);
        assert!(!opps.contains(&t.find('。').unwrap()), "{opps:?}");
        let after_open = t.find('「').unwrap() + '「'.len_utf8();
        assert!(!opps.contains(&after_open), "{opps:?}");
        // Latin "open" may break before its letters when word_wrap is off.
        let any = start_offsets(t, true, false);
        assert!(any.iter().any(|&i| t.get(i..).is_some_and(|s| s.starts_with('p'))), "{any:?}");
    }

    /// SIP ideographs participate in East Asian kinsoku classification.
    #[test]
    fn supplementary_ideograph_counts_as_east_asian_for_kinsoku() {
        use super::is_east_asian;
        assert!(is_east_asian('\u{20000}'));
        assert!(is_east_asian('漢') && is_east_asian('あ') && is_east_asian('。'));
        assert!(!is_east_asian('A') && !is_east_asian(' '));
        // Between two EA characters, kinsoku-off inserts a break opportunity.
        let t = "漢\u{20000}";
        let off = start_offsets(t, false, true);
        assert!(off.contains(&"漢".len()), "{off:?}");
    }
}
