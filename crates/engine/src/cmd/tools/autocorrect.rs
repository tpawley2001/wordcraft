use super::typing::{GERMAN_NOT_SENTENCE_END, INITIAL_CAPS_EXCEPTIONS, NOT_SENTENCE_END};
use super::{CmdError, CmdResult, Deserialize, Pos, Serialize, Session, Value, json, p};
use wordcraft_doc::math_autocorrect as ma;

/// Smileys replaced even when typed straight after a word ("ok:)"), as Word does.
pub(super) const SMILEYS: &[&str] = &[":-)", ":-(", ":-|", ";-)", ":)", ":(", ":|", ";)"];

/// Built-in entries whose replacement is a character of a symbol font:
/// `(typed, char, font, Unicode look-alike)`. Word's arrows are Wingdings characters, stored as
/// U+F000 + the font's code, as Insert › Symbol stores them (observed in Microsoft 365 Word,
/// English (US)). The look-alike is what interface text shows instead of the private-use
/// character, which interface fonts don't have.
pub const SYMBOL_ENTRIES: &[(&str, char, &str, char)] = &[
    ("-->", '\u{F0E0}', "Wingdings", '\u{2192}'),
    ("<--", '\u{F0DF}', "Wingdings", '\u{2190}'),
    ("==>", '\u{F0E8}', "Wingdings", '\u{21D2}'),
    ("<==", '\u{F0E7}', "Wingdings", '\u{21D0}'),
    ("<=>", '\u{F0F3}', "Wingdings", '\u{21D4}'),
];

/// `text` for interface display: each symbol-font character of [`SYMBOL_ENTRIES`] becomes its
/// Unicode look-alike (the document keeps the symbol-font character).
pub fn symbol_display_text(text: &str) -> String {
    text.chars().map(|c| SYMBOL_ENTRIES.iter().find(|e| e.1 == c).map_or(c, |e| e.3)).collect()
}

/// Built-in AutoCorrect replacements (our own list of common typos; the symbols as Word has them,
/// besides [`SYMBOL_ENTRIES`]; Word has no entry for "->", "<-" or "=>").
pub const AUTOCORRECT: &[(&str, &str)] = &[
    ("teh", "the"),
    ("adn", "and"),
    ("recieve", "receive"),
    ("recieved", "received"),
    ("seperate", "separate"),
    ("definately", "definitely"),
    ("occured", "occurred"),
    ("untill", "until"),
    ("wich", "which"),
    ("becuase", "because"),
    ("thier", "their"),
    ("alot", "a lot"),
    ("accomodate", "accommodate"),
    ("acheive", "achieve"),
    ("beleive", "believe"),
    ("calender", "calendar"),
    ("goverment", "government"),
    ("tommorow", "tomorrow"),
    ("wierd", "weird"),
    ("i", "I"),
    ("dont", "don't"),
    ("cant", "can't"),
    ("wont", "won't"),
    ("didnt", "didn't"),
    ("doesnt", "doesn't"),
    ("isnt", "isn't"),
    ("(c)", "©"),
    ("(r)", "®"),
    ("(tm)", "™"),
    ("...", "…"),
    ("(e)", "\u{20AC}"),
    (":)", "\u{1F60A}"),
    (":-)", "\u{1F60A}"),
    (";)", "\u{1F609}"),
    (";-)", "\u{1F609}"),
    (":(", "\u{2639}"),
    (":-(", "\u{2639}"),
    (":|", "\u{1F610}"),
    (":-|", "\u{1F610}"),
    ("1/2", "½"),
    ("1/4", "¼"),
    ("3/4", "¾"),
];

/// A built-in entry that is an English word (letters and apostrophes only), not a symbol.
fn is_english_entry(from: &str) -> bool {
    from.chars().any(char::is_alphabetic) && from.chars().all(|c| c.is_alphabetic() || c == '\'')
}

/// AutoCorrect Options (Word keeps them per user; the front end saves them with its preferences).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AutoCorrectPrefs {
    /// All of AutoCorrect and AutoFormat As You Type.
    pub enabled: bool,
    /// Replace text as you type (the replacement list).
    pub replace_text: bool,
    /// Correct TWo INitial CApitals: "WOrd" → "Word" (not the exceptions, e.g. "IDs").
    pub two_initial_caps: bool,
    /// Capitalize the first letter of sentences.
    pub cap_sentences: bool,
    /// Capitalize the first letter of table cells.
    pub cap_cells: bool,
    /// Capitalize names of days.
    pub cap_days: bool,
    /// Correct accidental usage of cAPS LOCK: "wORD" → "Word".
    pub caps_lock: bool,
    /// AutoFormat As You Type: "straight quotes" with “smart quotes”.
    pub smart_quotes: bool,
    /// Fractions (1/2) with fraction characters (½).
    pub fractions: bool,
    /// Ordinals (1st) with superscript.
    pub ordinals: bool,
    /// *Bold* and _italic_ with real formatting: the marks are removed and the text between them
    /// is made bold or italic. Off unless the user turns it on.
    pub bold_italic: bool,
    /// Hyphens (--) with dashes.
    pub dashes: bool,
    /// Internet addresses with hyperlinks.
    pub links: bool,
    /// Automatic bulleted lists.
    pub bullets: bool,
    /// Automatic numbered lists.
    pub numbering: bool,
    /// Border lines.
    pub border_lines: bool,
    /// Set left- and first-indent with tabs and backspaces: Tab at the start of a line of a
    /// paragraph with text indents it instead of typing a tab, and Backspace at its start takes
    /// the indent back. Off by default.
    pub tab_indent: bool,
    /// Built-in Heading styles: a second Enter after a line of five or fewer words that ends in a
    /// letter or digit makes it Heading 1 (Heading 2 or 3 after one or two leading tabs).
    /// Off by default.
    pub heading_styles: bool,
    /// A second Space after a word, number or closing bracket or quote turns the first into a
    /// period (macOS's "Add period with double-space"); off by default.
    pub double_space_period: bool,
    /// The user's entries: added, or replacing a built-in one.
    pub entries: Vec<(String, String)>,
    /// Built-in entries the user deleted.
    pub removed: Vec<String>,
    /// Abbreviations the user added after which a sentence doesn't end ("approx.").
    pub exceptions: Vec<String>,
    /// Built-in abbreviations the user deleted from the exceptions.
    pub exceptions_removed: Vec<String>,
    /// The user's words that keep two initial capitals (besides the built-in ones).
    pub initial_caps_exceptions: Vec<String>,
    /// Undoing (or backspacing and retyping) an automatic sentence capital adds the word before
    /// it to the exceptions (First Letter's "Automatically add words to list").
    pub auto_add_first_letter: bool,
    /// The same for undoing a TWo INitial CApitals fix (INitial CAps's switch).
    pub auto_add_initial_caps: bool,
    /// Math AutoCorrect's Replace text as you type (in equations).
    pub math_replace_text: bool,
    /// Use Math AutoCorrect rules outside of math regions; off by default.
    pub math_outside: bool,
    /// The user's Math AutoCorrect entries: added, or replacing a built-in one.
    pub math_entries: Vec<(String, String)>,
    /// Built-in Math AutoCorrect entries the user deleted.
    pub math_removed: Vec<String>,
    /// Recognized Functions the user added.
    pub functions_added: Vec<String>,
    /// Built-in Recognized Functions the user deleted.
    pub functions_removed: Vec<String>,
}

impl Default for AutoCorrectPrefs {
    fn default() -> Self {
        AutoCorrectPrefs {
            enabled: true,
            replace_text: true,
            two_initial_caps: true,
            cap_sentences: true,
            cap_cells: true,
            cap_days: true,
            caps_lock: true,
            smart_quotes: true,
            fractions: true,
            ordinals: true,
            bold_italic: false,
            dashes: true,
            links: true,
            bullets: true,
            numbering: true,
            border_lines: true,
            tab_indent: false,
            heading_styles: false,
            double_space_period: false,
            entries: Vec::new(),
            removed: Vec::new(),
            exceptions: Vec::new(),
            exceptions_removed: Vec::new(),
            initial_caps_exceptions: Vec::new(),
            auto_add_first_letter: true,
            auto_add_initial_caps: true,
            math_replace_text: true,
            math_outside: false,
            math_entries: Vec::new(),
            math_removed: Vec::new(),
            functions_added: Vec::new(),
            functions_removed: Vec::new(),
        }
    }
}

/// Longest AutoCorrect "replace" text, in characters.
const MAX_FROM: usize = 255;

/// Longest "with" text, in characters.
const MAX_TO: usize = 2000;

/// Most entries (and exceptions) kept.
const MAX_ENTRIES: usize = 10_000;

/// Built-in fractions: AutoFormat's (Fractions), not the replacement list's.
const FRACTIONS: [&str; 3] = ["1/2", "1/4", "3/4"];

impl AutoCorrectPrefs {
    /// Drop what a damaged or hostile saved value could hold: empty or overlong entries,
    /// duplicates, too many of them.
    pub fn cleaned(mut self) -> Self {
        let ok = |t: &str, max: usize| !t.trim().is_empty() && t.chars().count() <= max && !t.contains(['\n', '\r']);
        let mut seen = std::collections::HashSet::new();
        self.entries.retain(|(a, b)| ok(a, MAX_FROM) && b.chars().count() <= MAX_TO && !b.contains(['\n', '\r']) && seen.insert(a.clone()));
        self.entries.truncate(MAX_ENTRIES);
        for list in [&mut self.removed, &mut self.exceptions, &mut self.exceptions_removed, &mut self.initial_caps_exceptions] {
            let mut seen = std::collections::HashSet::new();
            list.retain(|a| ok(a, MAX_FROM) && seen.insert(a.clone()));
            list.truncate(MAX_ENTRIES);
        }
        let mut seen = std::collections::HashSet::new();
        self.math_entries.retain(|(a, b)| ma::valid_name(a) && ma::valid_value(b) && seen.insert(a.clone()));
        self.math_entries.truncate(MAX_ENTRIES);
        let mut seen = std::collections::HashSet::new();
        self.math_removed.retain(|a| ma::builtin_value(a).is_some() && seen.insert(a.clone()));
        for list in [&mut self.functions_added, &mut self.functions_removed] {
            let mut seen = std::collections::HashSet::new();
            list.retain(|a| ma::valid_function(a) && seen.insert(a.clone()));
            list.truncate(MAX_ENTRIES);
        }
        self
    }

    /// The Math AutoCorrect options in effect for typing.
    pub fn math(&self) -> ma::MathAutoCorrect {
        ma::MathAutoCorrect {
            replace_text: self.math_replace_text,
            entries: self.math_entries.clone(),
            removed: self.math_removed.clone(),
            functions_added: self.functions_added.clone(),
            functions_removed: self.functions_removed.clone(),
        }
    }

    /// The replacement for `word` in English text, if any: the user's entry, else a built-in
    /// one not deleted. Built-in lowercase entries also match a capitalised word ("Teh" → "The").
    pub fn replacement(&self, word: &str) -> Option<String> {
        self.replacement_in(word, true)
    }

    /// The replacement for `word` in text that is (`english`) or isn't English: the built-in
    /// English words ("teh", "i", "dont") apply only to English text, as Word keeps a list per
    /// language (#835: Polish "i" means "and"); symbols, fractions and the user's entries apply
    /// whatever the language.
    pub fn replacement_in(&self, word: &str, english: bool) -> Option<String> {
        if let Some((_, b)) = self.entries.iter().find(|(a, _)| a == word) {
            return Some(b.clone());
        }
        AUTOCORRECT
            .iter()
            .filter(|(a, _)| english || !is_english_entry(a))
            .filter(|(a, _)| !self.removed.iter().any(|r| r == a) && !self.entries.iter().any(|(e, _)| e == a))
            .filter(|(a, _)| self.fractions || !FRACTIONS.contains(a))
            .find(|(a, _)| {
                *a == word || (a.chars().all(char::is_lowercase) && word.to_lowercase() == *a && word.chars().next().is_some_and(char::is_uppercase))
            })
            .map(|(a, b)| {
                if *a != word && b.chars().next().is_some_and(char::is_lowercase) {
                    let mut c = b.chars();
                    c.next().map(|x| x.to_uppercase().chain(c).collect::<String>()).unwrap_or_default()
                } else {
                    b.to_string()
                }
            })
    }

    /// The built-in symbol-font entry for `word` (the character and its font), unless the user
    /// deleted it or replaced it with their own entry.
    pub fn symbol_replacement(&self, word: &str) -> Option<(char, &'static str)> {
        if self.removed.iter().any(|r| r == word) || self.entries.iter().any(|(e, _)| e == word) {
            return None;
        }
        SYMBOL_ENTRIES.iter().find(|(a, _, _, _)| *a == word).map(|(_, c, f, _)| (*c, *f))
    }

    /// The replacement list as the dialog shows it, sorted: `(from, to, built in)`.
    pub fn list(&self) -> Vec<(String, String, bool)> {
        let mut v: Vec<(String, String, bool)> = AUTOCORRECT
            .iter()
            .filter(|(a, _)| !self.removed.iter().any(|r| r == a) && !self.entries.iter().any(|(e, _)| e == a))
            .map(|(a, b)| (a.to_string(), b.to_string(), true))
            .chain(
                SYMBOL_ENTRIES
                    .iter()
                    .filter(|(a, _, _, _)| !self.removed.iter().any(|r| r == a) && !self.entries.iter().any(|(e, _)| e == a))
                    .map(|(a, c, _, _)| (a.to_string(), c.to_string(), true)),
            )
            .chain(self.entries.iter().map(|(a, b)| (a.clone(), b.clone(), false)))
            .collect();
        v.sort_by(|x, y| x.0.to_lowercase().cmp(&y.0.to_lowercase()).then(x.0.cmp(&y.0)));
        v
    }

    /// Add a First Letter exception (lowercase; one the built-in list has just stops being deleted).
    pub(super) fn add_exception(&mut self, e: String) {
        if !plain_word(&e) {
            return;
        }
        self.exceptions_removed.retain(|r| *r != e);
        if !NOT_SENTENCE_END.contains(&e.as_str()) && !self.exceptions.contains(&e) && self.exceptions.len() < MAX_ENTRIES {
            self.exceptions.push(e);
        }
    }

    /// Add a word that keeps its two initial capitals.
    fn add_initial_caps_exception(&mut self, w: &str) {
        if !plain_word(w) {
            return;
        }
        if !INITIAL_CAPS_EXCEPTIONS.contains(&w)
            && !self.initial_caps_exceptions.iter().any(|e| e == w)
            && self.initial_caps_exceptions.len() < MAX_ENTRIES
        {
            self.initial_caps_exceptions.push(w.to_string());
        }
    }

    /// Abbreviations after which a sentence doesn't end, lowercase.
    pub fn exception_list(&self) -> Vec<String> {
        let mut v: Vec<String> = NOT_SENTENCE_END
            .iter()
            .filter(|a| !self.exceptions_removed.iter().any(|r| r.eq_ignore_ascii_case(a)))
            .map(ToString::to_string)
            .chain(self.exceptions.iter().map(|a| a.to_lowercase()))
            .collect();
        v.sort();
        v.dedup();
        v
    }
}

/// Is `w` a word an exception list may hold: one short line, no spaces or object characters?
fn plain_word(w: &str) -> bool {
    !w.trim().is_empty() && w.chars().count() <= MAX_FROM && !w.contains(|c: char| c.is_whitespace() || c == '\u{FFFC}')
}

/// The newest automatic capitalisation (a sentence capital, a TWo INitial CApitals fix), kept so
/// that undoing it, or backspacing it and typing the word again, makes an exception (#1857).
#[derive(Clone, Debug)]
pub struct AutoCap {
    /// Undo steps pushed (ever) right after the change (`u64::MAX` until the caller has pushed its step).
    pub(crate) depth: u64,
    pub(super) story: wordcraft_doc::StoryRef,
    pub(super) path: wordcraft_doc::Path,
    /// Byte offset of the word in its paragraph.
    pub(super) start: usize,
    /// The token before a sentence capital's word, lowercase ("there."); empty when none or when
    /// the capital wasn't a sentence one.
    pub(super) prev: String,
    /// The TWo INitial CApitals word as typed ("TWo").
    pub(super) two_caps: Option<String>,
    /// The English replacement of lowercase i with uppercase I: the caret offset the correction
    /// left, where a Backspace still restores the lowercase i.
    pub(super) pronoun_i: Option<usize>,
    /// The user backspaced into the word after the change.
    pub(super) backspaced: bool,
}

impl AutoCap {
    /// The start of a just-corrected I when Backspace removes the separator after it.
    pub(crate) fn pronoun_before_separator(&self, a: &Pos, f: &Pos, undo_steps: u64) -> Option<Pos> {
        (self.pronoun_i.is_some()
            && !self.backspaced
            && self.story == f.story
            && self.path == f.path
            && self.start.checked_add(1) == Some(a.off)
            && self.depth.checked_add(1) == Some(undo_steps))
        .then(|| Pos { off: self.start, ..f.clone() })
    }

    /// Whether a pending lowercase i restore has gone stale: the caret moved away from where the
    /// correction left it, or a selection was made (#9392).
    pub(crate) fn pronoun_is_stale(&self, sel: &crate::Selection) -> bool {
        self.pronoun_i.is_some_and(|caret| {
            !self.backspaced && (!sel.is_collapsed() || sel.focus.story != self.story || sel.focus.path != self.path || sel.focus.off != caret)
        })
    }

    pub(crate) fn add_exceptions(self, ac: &mut AutoCorrectPrefs) {
        if ac.auto_add_first_letter && !self.prev.is_empty() {
            ac.add_exception(self.prev);
        }
        if ac.auto_add_initial_caps
            && let Some(w) = self.two_caps
        {
            ac.add_initial_caps_exception(&w);
        }
    }

    /// A Backspace deleted `a..f`; it reached back over the capitalised word's first letter.
    pub(crate) fn note_backspace(&mut self, a: &Pos, f: &Pos) {
        if f.story == self.story && f.path == self.path && a.off <= self.start && f.off > self.start {
            self.backspaced = true;
        }
    }
}

/// Saved AutoCorrect options: anything that doesn't read as them reads as the defaults (a
/// damaged `ui.json` never loses the other preferences).
pub fn lenient_autocorrect<'de, D: serde::Deserializer<'de>>(d: D) -> Result<AutoCorrectPrefs, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(serde_json::from_value::<AutoCorrectPrefs>(v).map(AutoCorrectPrefs::cleaned).unwrap_or_default())
}

/// `tools.autocorrect`: change AutoCorrect Options and report them.
pub(super) fn autocorrect_options(s: &mut Session, v: &Value) -> CmdResult {
    let ac = &mut s.prefs.autocorrect;
    for (k, f) in [
        ("enabled", &mut ac.enabled as &mut bool),
        ("replaceText", &mut ac.replace_text),
        ("twoInitialCaps", &mut ac.two_initial_caps),
        ("capSentences", &mut ac.cap_sentences),
        ("capCells", &mut ac.cap_cells),
        ("capDays", &mut ac.cap_days),
        ("capsLock", &mut ac.caps_lock),
        ("smartQuotes", &mut ac.smart_quotes),
        ("fractions", &mut ac.fractions),
        ("ordinals", &mut ac.ordinals),
        ("boldItalic", &mut ac.bold_italic),
        ("dashes", &mut ac.dashes),
        ("links", &mut ac.links),
        ("bullets", &mut ac.bullets),
        ("numbering", &mut ac.numbering),
        ("borderLines", &mut ac.border_lines),
        ("tabIndent", &mut ac.tab_indent),
        ("headingStyles", &mut ac.heading_styles),
        ("doubleSpacePeriod", &mut ac.double_space_period),
        ("autoAddFirstLetter", &mut ac.auto_add_first_letter),
        ("autoAddInitialCaps", &mut ac.auto_add_initial_caps),
        ("mathReplaceText", &mut ac.math_replace_text),
        ("mathOutside", &mut ac.math_outside),
    ] {
        if let Some(b) = p::bool(v, k) {
            *f = b;
        }
    }
    let bad = |t: &str, max: usize| t.trim().is_empty() || t.chars().count() > max || t.contains(['\n', '\r']);
    if let Some(add) = v.get("add") {
        let (Some(f), Some(t)) = (add.get("from").and_then(Value::as_str), add.get("to").and_then(Value::as_str)) else {
            return Err(CmdError::Params("`add` is {\"from\": string, \"to\": string}".into()));
        };
        if bad(f, MAX_FROM) || t.chars().count() > MAX_TO || t.contains(['\n', '\r']) {
            return Err(CmdError::Params(format!("an entry replaces 1–{MAX_FROM} characters (one line) with at most {MAX_TO}")));
        }
        ac.entries.retain(|(a, _)| a != f);
        if ac.entries.len() >= MAX_ENTRIES {
            return Err(CmdError::Params("too many AutoCorrect entries".into()));
        }
        ac.entries.push((f.to_string(), t.to_string()));
        ac.removed.retain(|r| r != f);
    }
    if let Some(f) = p::str(v, "delete") {
        let n = ac.entries.len();
        ac.entries.retain(|(a, _)| a != f);
        let built_in = AUTOCORRECT.iter().any(|(a, _)| *a == f) || SYMBOL_ENTRIES.iter().any(|(a, _, _, _)| *a == f);
        if built_in && !ac.removed.iter().any(|r| r == f) {
            ac.removed.push(f.to_string());
        } else if n == ac.entries.len() {
            return Err(CmdError::Params(format!("no AutoCorrect entry {f:?}")));
        }
    }
    if let Some(e) = p::str(v, "addException") {
        let e = e.trim().to_lowercase();
        if bad(&e, MAX_FROM) || e.contains(char::is_whitespace) {
            return Err(CmdError::Params("an exception is one abbreviation, like \"approx.\"".into()));
        }
        ac.add_exception(e);
    }
    if let Some(e) = p::str(v, "deleteException") {
        let e = e.trim().to_lowercase();
        ac.exceptions.retain(|r| *r != e);
        // A built-in one (English, or German for German text) is remembered as removed.
        let built_in = NOT_SENTENCE_END.contains(&e.as_str()) || GERMAN_NOT_SENTENCE_END.contains(&e.as_str());
        if built_in && !ac.exceptions_removed.contains(&e) {
            ac.exceptions_removed.push(e);
        }
    }
    if let Some(w) = p::str(v, "addInitialCapsException") {
        let w = w.trim();
        if bad(w, MAX_FROM) || w.contains(char::is_whitespace) {
            return Err(CmdError::Params("an INitial CAps exception is one word, like \"IDs\"".into()));
        }
        ac.add_initial_caps_exception(w);
    }
    if let Some(w) = p::str(v, "deleteInitialCapsException") {
        let w = w.trim();
        ac.initial_caps_exceptions.retain(|e| e != w);
    }
    math_options(ac, v)?;
    let ac = &s.prefs.autocorrect;
    let math = ac.math();
    Ok(json!({
        "enabled": ac.enabled,
        "replaceText": ac.replace_text,
        "twoInitialCaps": ac.two_initial_caps,
        "capSentences": ac.cap_sentences,
        "capCells": ac.cap_cells,
        "capDays": ac.cap_days,
        "capsLock": ac.caps_lock,
        "smartQuotes": ac.smart_quotes,
        "fractions": ac.fractions,
        "ordinals": ac.ordinals,
        "boldItalic": ac.bold_italic,
        "dashes": ac.dashes,
        "links": ac.links,
        "bullets": ac.bullets,
        "numbering": ac.numbering,
        "borderLines": ac.border_lines,
        "tabIndent": ac.tab_indent,
        "headingStyles": ac.heading_styles,
        "doubleSpacePeriod": ac.double_space_period,
        "autoAddFirstLetter": ac.auto_add_first_letter,
        "autoAddInitialCaps": ac.auto_add_initial_caps,
        "entries": ac.list().into_iter().map(|(a, b, builtin)| json!({"from": a, "to": b, "builtIn": builtin})).collect::<Vec<_>>(),
        "user": ac.entries,
        "exceptions": ac.exception_list(),
        "initialCapsExceptions": INITIAL_CAPS_EXCEPTIONS.iter().map(|e| e.to_string()).chain(ac.initial_caps_exceptions.iter().cloned()).collect::<Vec<_>>(),
        "mathReplaceText": ac.math_replace_text,
        "mathOutside": ac.math_outside,
        "mathEntryCount": math.count(),
        "mathUser": ac.math_entries,
        "functions": math.functions(),
    }))
}

/// `tools.autocorrect`'s Math AutoCorrect changes: `mathAdd`, `mathDelete`, `addFunction`,
/// `deleteFunction`.
fn math_options(ac: &mut AutoCorrectPrefs, v: &Value) -> Result<(), CmdError> {
    if let Some(add) = v.get("mathAdd") {
        let (Some(f), Some(t)) = (add.get("from").and_then(Value::as_str), add.get("to").and_then(Value::as_str)) else {
            return Err(CmdError::Params("`mathAdd` is {\"from\": string, \"to\": string}".into()));
        };
        if !ma::valid_name(f) || !ma::valid_value(t) {
            return Err(CmdError::Params(format!(
                "a Math AutoCorrect entry replaces 1–{} characters (no spaces) with 1–{} (one line)",
                ma::MAX_NAME,
                ma::MAX_VALUE
            )));
        }
        ac.math_entries.retain(|(a, _)| a != f);
        if ac.math_entries.len() >= MAX_ENTRIES {
            return Err(CmdError::Params("too many Math AutoCorrect entries".into()));
        }
        ac.math_entries.push((f.to_string(), t.to_string()));
        ac.math_removed.retain(|r| r != f);
    }
    if let Some(f) = p::str(v, "mathDelete") {
        let n = ac.math_entries.len();
        ac.math_entries.retain(|(a, _)| a != f);
        if ma::builtin_value(f).is_some() && !ac.math_removed.iter().any(|r| r == f) {
            ac.math_removed.push(f.to_string());
        } else if n == ac.math_entries.len() {
            return Err(CmdError::Params(format!("no Math AutoCorrect entry {f:?}")));
        }
    }
    if let Some(f) = p::str(v, "addFunction") {
        if !ma::valid_function(f) {
            return Err(CmdError::Params(format!("a function name is 1–{} letters", ma::MAX_FUNCTION)));
        }
        ac.functions_removed.retain(|r| r != f);
        if !ma::WORD_FUNCTIONS.contains(&f) && !ac.functions_added.iter().any(|a| a == f) {
            if ac.functions_added.len() >= MAX_ENTRIES {
                return Err(CmdError::Params("too many functions".into()));
            }
            ac.functions_added.push(f.to_string());
        }
    }
    if let Some(f) = p::str(v, "deleteFunction") {
        let n = ac.functions_added.len();
        ac.functions_added.retain(|a| a != f);
        if ma::WORD_FUNCTIONS.contains(&f) && !ac.functions_removed.iter().any(|r| r == f) {
            ac.functions_removed.push(f.to_string());
        } else if n == ac.functions_added.len() {
            return Err(CmdError::Params(format!("no recognized function {f:?}")));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use wordcraft_doc::{Document, StoryRef};

    #[test]
    fn one_undo_gives_back_a_typed_wingdings_arrow() {
        let mut s = Session::new(Document::new());
        for c in "so ==> ".chars() {
            s.run("text.insert", &json!({"text": c.to_string()})).unwrap();
        }
        assert_eq!(s.doc.plain_text(StoryRef::Body), "So \u{F0E8} ");
        s.run("edit.undo", &json!({})).unwrap();
        assert_eq!(s.doc.plain_text(StoryRef::Body), "So ==> ");
    }

    #[test]
    fn symbol_entries_are_listed_and_can_be_deleted() {
        let mut ac = AutoCorrectPrefs::default();
        assert!(ac.list().iter().any(|(a, b, builtin)| a == "<=>" && b == "\u{F0F3}" && *builtin));
        assert!(!ac.list().iter().any(|(a, _, _)| a == "->" || a == "<-" || a == "=>"));
        ac.removed.push("<=>".into());
        assert_eq!(ac.symbol_replacement("<=>"), None);
        assert_eq!(ac.symbol_replacement("<=="), Some(('\u{F0E7}', "Wingdings")));
    }

    #[test]
    fn symbol_entries_display_as_unicode_look_alikes() {
        assert_eq!(symbol_display_text("\u{F0E0}"), "\u{2192}");
        assert_eq!(symbol_display_text("\u{F0DF}"), "\u{2190}");
        assert_eq!(symbol_display_text("\u{F0E8}"), "\u{21D2}");
        assert_eq!(symbol_display_text("\u{F0E7}"), "\u{21D0}");
        assert_eq!(symbol_display_text("\u{F0F3}"), "\u{21D4}");
        assert_eq!(symbol_display_text("a \u{F0E0} \u{20AC}"), "a \u{2192} \u{20AC}");
        for (_, b, _) in AutoCorrectPrefs::default().list() {
            assert!(!symbol_display_text(&b).chars().any(|c| ('\u{F000}'..='\u{F0FF}').contains(&c)), "{b}");
        }
    }
}
