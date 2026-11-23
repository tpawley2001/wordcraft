//! Find and Replace's English-only options: Sounds like (a Soundex code per word) and Find all
//! word forms (a word's inflections, and Replace in the matched word's form).

/// A Soundex digit for an ASCII letter: 0 for the vowels (and Y), `None` for H and W.
fn sound_digit(c: u8) -> Option<u8> {
    Some(match c {
        b'B' | b'F' | b'P' | b'V' => b'1',
        b'C' | b'G' | b'J' | b'K' | b'Q' | b'S' | b'X' | b'Z' => b'2',
        b'D' | b'T' => b'3',
        b'L' => b'4',
        b'M' | b'N' => b'5',
        b'R' => b'6',
        b'H' | b'W' => return None,
        _ => b'0',
    })
}

/// The American Soundex code of `word`'s ASCII letters, or `None` when it has none.
pub(crate) fn soundex(word: &str) -> Option<[u8; 4]> {
    let mut letters = word.bytes().filter(u8::is_ascii_alphabetic).map(|b| b.to_ascii_uppercase());
    let first = letters.next()?;
    let mut out = [first, b'0', b'0', b'0'];
    let mut n = 1;
    let mut last = sound_digit(first).unwrap_or(b'0');
    for c in letters {
        let Some(d) = sound_digit(c) else { continue };
        if d != b'0' && d != last {
            if let Some(slot) = out.get_mut(n) {
                *slot = d;
            }
            n += 1;
        }
        last = d;
    }
    Some(out)
}

/// What Sounds like compares: the Soundex code, with a leading "sch" read as "s" (Schmidt
/// sounds like Smith).
pub(crate) fn sound_key(word: &str) -> Option<[u8; 4]> {
    let lower = word.to_ascii_lowercase();
    match lower.strip_prefix("sch") {
        Some(rest) => soundex(&format!("s{rest}")),
        None => soundex(&lower),
    }
}

/// Common irregular verbs: base, past, past participle.
const VERBS: &[(&str, &str, &str)] = &[
    ("have", "had", "had"),
    ("do", "did", "done"),
    ("go", "went", "gone"),
    ("sit", "sat", "sat"),
    ("stand", "stood", "stood"),
    ("run", "ran", "run"),
    ("take", "took", "taken"),
    ("give", "gave", "given"),
    ("write", "wrote", "written"),
    ("come", "came", "come"),
    ("see", "saw", "seen"),
    ("get", "got", "gotten"),
    ("make", "made", "made"),
    ("know", "knew", "known"),
    ("think", "thought", "thought"),
    ("say", "said", "said"),
    ("tell", "told", "told"),
    ("find", "found", "found"),
    ("leave", "left", "left"),
    ("feel", "felt", "felt"),
    ("bring", "brought", "brought"),
    ("buy", "bought", "bought"),
    ("catch", "caught", "caught"),
    ("teach", "taught", "taught"),
    ("keep", "kept", "kept"),
    ("sleep", "slept", "slept"),
    ("meet", "met", "met"),
    ("begin", "began", "begun"),
    ("drink", "drank", "drunk"),
    ("sing", "sang", "sung"),
    ("swim", "swam", "swum"),
    ("eat", "ate", "eaten"),
    ("fall", "fell", "fallen"),
    ("fly", "flew", "flown"),
    ("grow", "grew", "grown"),
    ("speak", "spoke", "spoken"),
    ("break", "broke", "broken"),
    ("choose", "chose", "chosen"),
    ("wear", "wore", "worn"),
];

/// Irregular nouns: singular, plural.
const NOUNS: &[(&str, &str)] = &[
    ("mouse", "mice"),
    ("child", "children"),
    ("man", "men"),
    ("woman", "women"),
    ("foot", "feet"),
    ("tooth", "teeth"),
    ("person", "people"),
    ("goose", "geese"),
];

/// The forms of "be", each with the slot Replace writes it in.
const BE: &[(&str, Slot)] = &[
    ("be", Slot::Base),
    ("am", Slot::Base),
    ("are", Slot::Base),
    ("is", Slot::S),
    ("was", Slot::Past),
    ("were", Slot::Past),
    ("been", Slot::Part),
    ("being", Slot::Ing),
];

/// Which inflection a form is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    Base,
    /// Third person singular, or a noun's plural.
    S,
    Past,
    Part,
    Ing,
    Er,
    Est,
}

fn is_vowel(c: u8) -> bool {
    matches!(c, b'a' | b'e' | b'i' | b'o' | b'u')
}

/// The stem ends in a consonant and `y` (try → tries, tried).
fn consonant_y(w: &str) -> Option<&str> {
    let stem = w.strip_suffix('y')?;
    stem.bytes().last().filter(|c| !is_vowel(*c)).map(|_| stem)
}

/// How many vowel groups the word has (a rough syllable count).
fn syllables(w: &str) -> usize {
    let b = w.as_bytes();
    (0..b.len()).filter(|&i| b.get(i).is_some_and(|c| is_vowel(*c)) && (i == 0 || b.get(i - 1).is_some_and(|c| !is_vowel(*c)))).count()
}

/// The final consonant doubles before -ed, -ing, -er: a short word ending consonant, vowel,
/// consonant (stop → stopped), or any such word when `stressed` (begin → beginning).
fn doubles(w: &str, stressed: bool) -> bool {
    let b = w.as_bytes();
    let n = b.len();
    let (Some(&c1), Some(&v), Some(&c2)) = (n.checked_sub(3).and_then(|i| b.get(i)), n.checked_sub(2).and_then(|i| b.get(i)), b.last()) else {
        return false;
    };
    !is_vowel(c1) && is_vowel(v) && !is_vowel(c2) && !matches!(c2, b'w' | b'x' | b'y') && (stressed || syllables(w) == 1)
}

/// `w` with a suffix that starts with a vowel (-ed, -ing, -er, -est).
fn suffixed(w: &str, suffix: &str, stressed: bool) -> String {
    if let Some(stem) = consonant_y(w).filter(|_| suffix != "ing") {
        return format!("{stem}i{suffix}");
    }
    if suffix == "ing" {
        if let Some(stem) = w.strip_suffix("ie") {
            return format!("{stem}ying");
        }
    }
    if let Some(stem) = w.strip_suffix('e').filter(|s| !s.ends_with(['e', 'o', 'y']) && !s.is_empty()) {
        return format!("{stem}{suffix}");
    }
    if doubles(w, stressed) {
        let last = w.get(w.len().saturating_sub(1)..).unwrap_or("");
        return format!("{w}{last}{suffix}");
    }
    format!("{w}{suffix}")
}

/// The -s form: a plural, or a verb's third person singular.
fn s_form(w: &str) -> String {
    match w {
        "have" => return "has".into(),
        "do" => return "does".into(),
        "go" => return "goes".into(),
        _ => {}
    }
    if let Some(stem) = consonant_y(w) {
        format!("{stem}ies")
    } else if w.ends_with(['s', 'x', 'z']) || w.ends_with("ch") || w.ends_with("sh") {
        format!("{w}es")
    } else {
        format!("{w}s")
    }
}

/// Every form of the lemma `w` (lowercase ASCII), with its slot, the lemma first.
fn paradigm(w: &str) -> Vec<(String, Slot)> {
    if w == "be" {
        return BE.iter().map(|(f, s)| (f.to_string(), *s)).collect();
    }
    if let Some((_, plural)) = NOUNS.iter().find(|(n, _)| *n == w) {
        return vec![(w.to_string(), Slot::Base), (plural.to_string(), Slot::S)];
    }
    if let Some((_, past, part)) = VERBS.iter().find(|(v, _, _)| *v == w) {
        return vec![
            (w.to_string(), Slot::Base),
            (s_form(w), Slot::S),
            (past.to_string(), Slot::Past),
            (part.to_string(), Slot::Part),
            (suffixed(w, "ing", true), Slot::Ing),
        ];
    }
    let mut out = vec![
        (w.to_string(), Slot::Base),
        (s_form(w), Slot::S),
        (suffixed(w, "ed", false), Slot::Past),
        (suffixed(w, "ed", false), Slot::Part),
        (suffixed(w, "ing", false), Slot::Ing),
    ];
    // Short words may be adjectives: -er and -est.
    if syllables(w) == 1 {
        out.push((suffixed(w, "er", false), Slot::Er));
        out.push((suffixed(w, "est", false), Slot::Est));
    }
    out
}

/// The lemmas `w` might come from, by taking a suffix off (`w` itself first).
fn lemma_candidates(w: &str) -> Vec<String> {
    let mut out = vec![w.to_string()];
    for (suffix, y_suffix) in [("s", "ies"), ("es", "ies"), ("ed", "ied"), ("ing", ""), ("er", "ier"), ("est", "iest")] {
        if let Some(stem) = w.strip_suffix(suffix) {
            out.push(stem.to_string());
            out.push(format!("{stem}e"));
            if let Some(single) = stem.get(..stem.len().saturating_sub(1)).filter(|s| stem.len() >= 2 && s.bytes().last() == stem.bytes().last()) {
                out.push(single.to_string());
            }
        }
        if let Some(stem) = w.strip_suffix(y_suffix).filter(|_| !y_suffix.is_empty()) {
            out.push(format!("{stem}y"));
        }
        if suffix == "ing" {
            if let Some(stem) = w.strip_suffix("ying") {
                out.push(format!("{stem}ie"));
            }
        }
    }
    out.retain(|c| c.len() >= 3 && c.bytes().any(|b| is_vowel(b) || b == b'y'));
    out
}

/// What `w` (lowercase ASCII) may be: each lemma it is a form of, and which form. A word in the
/// irregular tables is read only from them.
fn analyses(w: &str) -> Vec<(String, Slot)> {
    let irregular = VERBS.iter().map(|v| v.0).chain(NOUNS.iter().map(|n| n.0)).chain(["be"]);
    let mut out: Vec<(String, Slot)> = Vec::new();
    for lemma in irregular {
        out.extend(paradigm(lemma).into_iter().filter(|(f, _)| f == w).map(|(_, s)| (lemma.to_string(), s)));
    }
    if !out.is_empty() {
        return out;
    }
    for lemma in lemma_candidates(w) {
        for (f, s) in paradigm(&lemma) {
            if f == w && !out.iter().any(|(l, x)| *l == lemma && *x == s) {
                out.push((lemma.clone(), s));
            }
        }
    }
    // An inflection of a shorter lemma (stopped → stop) wins over the word as its own lemma.
    if out.iter().any(|(l, _)| l != w) {
        out.retain(|(l, _)| l != w);
    }
    out
}

/// A word Find all word forms inflects: ASCII letters only.
fn inflectable(w: &str) -> bool {
    !w.is_empty() && w.bytes().all(|b| b.is_ascii_alphabetic())
}

/// `word`'s English inflections, lowercase, the word itself first. Looking up any form gives
/// the whole set (`sat` gives sit, sits, sat, sitting). A word that is not all ASCII letters
/// has only itself.
pub(crate) fn word_forms(word: &str) -> Vec<String> {
    let w = word.to_lowercase();
    let mut out = vec![w.clone()];
    if !inflectable(&w) {
        return out;
    }
    for (lemma, _) in analyses(&w) {
        for (f, _) in paradigm(&lemma) {
            if !out.contains(&f) {
                out.push(f);
            }
        }
    }
    out
}

/// `text` in the capitalisation of `like`: all capitals, a first capital, or lowercase.
fn recase(text: &str, like: &str) -> String {
    let mut letters = like.chars().filter(|c| c.is_alphabetic());
    let first_upper = letters.next().is_some_and(char::is_uppercase);
    let rest: Vec<char> = letters.collect();
    if first_upper && !rest.is_empty() && rest.iter().all(|c| c.is_uppercase()) {
        text.to_uppercase()
    } else if first_upper {
        let mut cs = text.chars();
        cs.next().map(|c| c.to_uppercase().chain(cs).collect()).unwrap_or_default()
    } else {
        text.to_lowercase()
    }
}

/// For Replace with Find all word forms: `replacement` in the form `matched` has, as a form of
/// the lemma whose forms are `target_lemma_forms` (matched `sat`, replacement `stand` gives
/// `stood`), in `matched`'s capitalisation. When the form can't be told, the replacement as typed.
pub(crate) fn inflect_like(target_lemma_forms: &[String], matched: &str, replacement: &str) -> String {
    let m = matched.to_lowercase();
    let rep = replacement.to_lowercase();
    if !inflectable(&m) || !inflectable(&rep) {
        return replacement.to_string();
    }
    let found = analyses(&m);
    let Some((_, slot)) = found.iter().find(|(l, _)| target_lemma_forms.contains(l)).or(found.first()) else {
        return replacement.to_string();
    };
    let Some((form, _)) = paradigm(&rep).into_iter().find(|(_, s)| s == slot) else {
        return replacement.to_string();
    };
    recase(&form, matched)
}

/// How Find reads Find what with Sounds like or Find all word forms on.
pub(crate) enum Mode {
    /// Words with this sound (`None`: the query has none, nothing is found).
    SoundsLike(Option<[u8; 4]>),
    /// Any form of the query's words; the forms of all of them.
    WordForms(Vec<String>),
}

impl Mode {
    /// The mode for the search options, or `None` for a normal search. A regular-expression
    /// or wildcard search ignores both options.
    pub(crate) fn of(f: &crate::session::FindState) -> Option<Mode> {
        if f.regex || f.wildcards {
            return None;
        }
        if f.sounds_like {
            let q = f.query.trim();
            let one_word = !q.is_empty() && !q.contains(char::is_whitespace);
            return Some(Mode::SoundsLike(sound_key(q).filter(|_| one_word)));
        }
        if f.all_word_forms {
            let forms = f.query.split_whitespace().flat_map(word_forms).collect();
            return Some(Mode::WordForms(forms));
        }
        None
    }

    /// The pattern: whole words, ignoring case.
    pub(crate) fn compile(&self, query: &str) -> super::find_pattern::Compiled {
        let pattern = match self {
            Mode::SoundsLike(Some(_)) => r"\b\w+\b".to_string(),
            Mode::SoundsLike(None) => r"[^\s\S]".to_string(),
            Mode::WordForms(_) => {
                let words: Vec<String> = query
                    .split(' ')
                    .map(|w| {
                        if w.is_empty() {
                            String::new()
                        } else {
                            format!("(?:{})", word_forms(w).iter().map(|f| regex::escape(f)).collect::<Vec<_>>().join("|"))
                        }
                    })
                    .collect();
                format!(r"\b(?:{})\b", words.join(" "))
            }
        };
        super::find_pattern::Compiled { pattern, case_insensitive: true, spans_paras: false }
    }

    /// Whether a match the pattern found counts.
    pub(crate) fn keeps(&self, matched: &str) -> bool {
        match self {
            Mode::SoundsLike(key) => key.is_some() && sound_key(matched) == *key,
            Mode::WordForms(_) => true,
        }
    }

    /// Replace with's text for a match.
    pub(crate) fn replacement(&self, matched: &str, rep: String) -> String {
        match self {
            Mode::WordForms(forms) => inflect_like(forms, matched, &rep),
            Mode::SoundsLike(_) => rep,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has(forms: &[String], w: &str) -> bool {
        forms.iter().any(|f| f == w)
    }

    #[test]
    fn word_forms_cover_regular_and_irregular_inflections() {
        let stop = word_forms("stopped");
        assert_eq!(stop.first().map(String::as_str), Some("stopped"));
        for w in ["stop", "stops", "stopping"] {
            assert!(has(&stop, w), "{w} in {stop:?}");
        }
        let tries = word_forms("try");
        for w in ["tries", "tried", "trying"] {
            assert!(has(&tries, w), "{w} in {tries:?}");
        }
        let boxes = word_forms("boxes");
        assert!(has(&boxes, "box"), "{boxes:?}");
        let be = word_forms("were");
        for w in ["is", "am", "been", "being"] {
            assert!(has(&be, w), "{w} in {be:?}");
        }
        assert!(has(&word_forms("children"), "child"));
        assert!(has(&word_forms("begin"), "beginning"));
        assert!(!has(&word_forms("sit"), "seat"));
        assert_eq!(word_forms("café"), vec!["café".to_string()]);
    }

    #[test]
    fn inflect_like_writes_the_matched_form() {
        let sit = word_forms("sit");
        for (matched, expected) in [("sat", "stood"), ("sitting", "standing"), ("Sits", "Stands"), ("SAT", "STOOD"), ("sit", "stand")] {
            assert_eq!(inflect_like(&sit, matched, "stand"), expected, "{matched}");
        }
        let stop = word_forms("stop");
        assert_eq!(inflect_like(&stop, "stopped", "walk"), "walked");
        assert_eq!(inflect_like(&word_forms("mouse"), "mice", "goose"), "geese");
        // A replacement it can't inflect stays as typed.
        assert_eq!(inflect_like(&sit, "sat", "stand up"), "stand up");
    }

    #[test]
    fn sound_key_reads_sch_as_s() {
        assert_eq!(sound_key("Schmidt"), sound_key("Smith"));
        assert_ne!(sound_key("they"), sound_key("their"));
    }
}
