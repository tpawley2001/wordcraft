//! STYLEREF fields (ECMA-376 Part 1 §17.16.5.59): the text, or the paragraph number, of the
//! nearest paragraph (or run) with a given style.
//!
//! In a header or footer the search starts on the page the header is drawn on: its first
//! paragraph of the style (with `\l`, its last), else the nearest one before the page, else the
//! nearest one after. In the body it starts at the field's own paragraph and goes back towards
//! the start of the document, then forward. Headers and footers are evaluated at layout time,
//! page by page ([`crate::FieldCtx::styleref`]); body fields are updated like other fields.
//!
//! Switches: `\l` searches the page bottom-up; `\n` the paragraph number, `\r` and `\w` the
//! number in full context (all levels; `\r` is treated like `\w`), `\s` a chapter number (the
//! number alone, or the heading's count when it isn't numbered); `\t` drops the text around
//! the number; `\p` adds "above" / "below" in the body (in a header or footer it adds nothing).
//! The capitalization switches apply to the text or number, never to an error message.
//!
//! The text is the paragraph's (or run's) as the body shows it: the tracked deletions the body
//! leaves out ([`crate::HideDeleted`]: all of them with No Markup or in balloons, else those
//! Track Changes Options mark Hidden) are left out, and those shown struck through are kept, as
//! plain text. Word for Windows does this in headers and in updated body fields: with Deletions
//! marked Hidden they are left out, struck through they are kept (#6263).

use std::collections::HashMap;

use wordcraft_doc::numbering::Counters;
use wordcraft_doc::para::InlineObject;
use wordcraft_doc::section::NumFormat;
use wordcraft_doc::{Document, Path, StoryRef, StyleKind};

use crate::HideDeleted;

/// The result when the style exists (or is a heading level 1-9) but no paragraph, or for a
/// character style no run, has it.
pub const NO_TEXT: &str = "Error! No text of specified style in document.";

/// The result when the field names no style.
pub const NO_STYLE_NAME: &str = "Error! No style name given.";

/// The longest style name a "not defined" result repeats, in characters: a hostile field code
/// can be very long, and the message stays bounded.
const MAX_ECHOED_NAME: usize = 255;

/// The result when the document has no style called `name` (as written in the field code).
pub fn not_defined(name: &str) -> String {
    let name = match name.char_indices().nth(MAX_ECHOED_NAME) {
        Some((end, _)) => name.get(..end).unwrap_or(name),
        None => name,
    };
    format!("Error! Use the Home tab to apply {name} to the text that you want to appear here.")
}

/// Which number a STYLEREF shows instead of the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Number {
    /// The text (no number switch).
    #[default]
    Text,
    /// `\n`: the paragraph's own number.
    Plain,
    /// `\r` / `\w`: the number with the levels above it.
    Full,
    /// `\s`: a chapter number.
    Chapter,
}

/// A parsed STYLEREF instruction.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StyleRefCode {
    /// Style name or alias, or a heading level `1`–`9`.
    pub style: String,
    /// More than one name argument was given (an unquoted name of several words, or text after
    /// the name): Word then finds no style, whatever the arguments are.
    pub extra: bool,
    /// `\l`: the last paragraph of the style on the page.
    pub last: bool,
    pub number: Number,
    /// `\p`: "above" / "below".
    pub position: bool,
    /// `\t`: only the number, without the text of its level.
    pub suppress: bool,
}

/// Parse `STYLEREF "Heading 1" \l \n …`. Quoted text stays whole and is always an argument
/// (even `"\l"`); each unquoted word that is not a switch is an argument of its own. The first
/// argument is the style name; any further one sets [`StyleRefCode::extra`].
pub fn parse(instr: &str) -> StyleRefCode {
    let mut words: Vec<(String, bool)> = Vec::new();
    let mut chars = instr.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else if c == '"' {
            chars.next();
            let mut w = String::new();
            while let Some(c) = chars.next() {
                match c {
                    '"' => break,
                    '\\' if matches!(chars.peek(), Some('"' | '\\')) => w.extend(chars.next()),
                    c => w.push(c),
                }
            }
            words.push((w, true));
        } else {
            // A backslash starts a switch even straight after text (`Title\l`). A one-letter
            // switch takes only its letter: text glued after it continues the argument the switch
            // interrupted (`Tit\le` names the style `Tite`), as in Word. A general switch
            // (`\*`, `\@`, `\#`) keeps glued text as its argument (`\*Upper`).
            let mut w = String::new();
            let mut interrupted: Option<usize> = None;
            while let Some(&c) = chars.peek() {
                if c.is_whitespace() || c == '"' {
                    break;
                }
                chars.next();
                if c != '\\' {
                    w.push(c);
                    continue;
                }
                if !w.is_empty() {
                    interrupted = Some(words.len());
                    words.push((std::mem::take(&mut w), false));
                }
                let mut switch = String::from('\\');
                switch.extend(chars.next_if(|c| !c.is_whitespace() && *c != '"' && *c != '\\'));
                let mut rest = String::new();
                while let Some(c) = chars.next_if(|c| !c.is_whitespace() && *c != '"' && *c != '\\') {
                    rest.push(c);
                }
                if matches!(switch.chars().nth(1), Some('*' | '@' | '#')) {
                    switch.push_str(&rest);
                } else if let Some((arg, _)) = interrupted.and_then(|i| words.get_mut(i)) {
                    arg.push_str(&rest);
                }
                words.push((switch, false));
            }
            if !w.is_empty() {
                words.push((w, false));
            }
        }
    }
    let mut code = StyleRefCode::default();
    let mut args = 0usize;
    let mut it = words.into_iter().skip(1);
    while let Some((w, quoted)) = it.next() {
        let switch = if quoted { None } else { w.strip_prefix('\\').map(|r| r.chars().next().map(|c| c.to_ascii_lowercase())) };
        match switch {
            Some(Some('l')) => code.last = true,
            Some(Some('n')) => code.number = Number::Plain,
            Some(Some('r' | 'w')) => code.number = Number::Full,
            Some(Some('s')) => code.number = Number::Chapter,
            Some(Some('p')) => code.position = true,
            Some(Some('t')) => code.suppress = true,
            // General switches (`\* MERGEFORMAT`, `\@ …`, `\# …`) take a word.
            // (`\*Upper` written as one word has its argument already.)
            Some(Some('*' | '@' | '#')) => {
                if w.chars().count() == 2 {
                    it.next();
                }
            }
            Some(_) => {}
            None => {
                args = args.saturating_add(1);
                if args == 1 {
                    code.style = w;
                } else {
                    code.extra = true;
                }
            }
        }
    }
    code
}

/// What the search looks for.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Target {
    Para(String),
    Char(String),
}

/// A body paragraph, as STYLEREF sees it.
#[derive(Clone, Debug)]
struct Entry {
    path: Path,
    style: String,
    text: String,
    /// Character-styled runs: (style id, text).
    runs: Vec<(String, String)>,
    /// The list label as shown (`Chapter 2.`).
    label: Option<String>,
    /// Each level up to the paragraph's that has a number (not a bullet, nor a "none" level):
    /// its index, its value formatted, and whether the label's own template shows it.
    levels: Vec<(u8, String, bool)>,
    /// The paragraph's own list level.
    level: u8,
    /// How many paragraphs of its style there are up to this one.
    ordinal: u32,
}

/// Where a STYLEREF field is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum At {
    /// In a header or footer of a page whose body starts at entry `first`; entries
    /// `first..=last` are on the page (`last` is `None` when no body paragraph is).
    Page { first: usize, last: Option<usize> },
    /// In body paragraph `i`.
    Body(usize),
}

/// The body's paragraphs with their styles, text and numbers, in document order.
#[derive(Clone, Debug, Default)]
pub struct StyleIndex {
    entries: Vec<Entry>,
    by_path: HashMap<Path, usize>,
    /// Lower-cased style name, alias or `name,aliases` list → (id, character style).
    styles: HashMap<String, (String, bool)>,
    /// Lower-cased style id → id: only for a heading level whose style has no `heading N` name.
    ids: HashMap<String, String>,
    /// Paragraph style id → the entries of that style, in order.
    para_entries: HashMap<String, Vec<usize>>,
    /// Character style id → the entries with a run of that style, in order.
    char_entries: HashMap<String, Vec<usize>>,
}

fn clean(s: &str) -> String {
    s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().trim().to_string()
}

impl StyleIndex {
    /// The index of `doc`'s body, without the text `hide` leaves out (`HideDeleted::default()`:
    /// every deletion kept).
    pub fn build(doc: &Document, hide: HideDeleted) -> StyleIndex {
        // Word finds a style by its name, by any one of its aliases (`w:aliases`, or the parts
        // of a name that holds commas) or by the whole `name,aliases` list, never by its id. The
        // first style to claim a key keeps it, and names are indexed before any alias so that a
        // name beats another style's alias.
        let mut styles: HashMap<String, (String, bool)> = HashMap::new();
        let mut ids: HashMap<String, String> = HashMap::new();
        for st in &doc.styles.styles {
            let v = (st.id.clone(), st.kind == StyleKind::Character);
            let name = st.name.trim();
            if !name.is_empty() {
                styles.entry(name.to_lowercase()).or_insert(v);
            }
            ids.entry(st.id.to_lowercase()).or_insert_with(|| st.id.clone());
        }
        for st in &doc.styles.styles {
            let v = (st.id.clone(), st.kind == StyleKind::Character);
            let aliases = st.aliases.as_deref().unwrap_or("");
            let parts: Vec<&str> = st.name.split(',').chain(aliases.split(',')).map(str::trim).filter(|a| !a.is_empty()).collect();
            let full = parts.join(",").to_lowercase();
            for key in parts.iter().map(|a| a.to_lowercase()).chain(std::iter::once(full)) {
                if !key.is_empty() {
                    styles.entry(key).or_insert_with(|| v.clone());
                }
            }
        }
        let numbering = wordcraft_doc::numbering::NumberingIndex::new(&doc.numbering);
        let mut counters = Counters::default();
        let owners = wordcraft_doc::numbering::ListOwners::new(&doc.styles, &doc.numbering);
        let mut ordinals: HashMap<String, u32> = HashMap::new();
        let mut entries = Vec::new();
        let mut by_path = HashMap::new();
        let mut para_entries: HashMap<String, Vec<usize>> = HashMap::new();
        let mut char_entries: HashMap<String, Vec<usize>> = HashMap::new();
        for path in doc.para_paths(StoryRef::Body) {
            let Some(p) = doc.para(StoryRef::Body, &path) else { continue };
            let style = p.props.style.clone().unwrap_or_else(|| "Normal".to_string());
            let ord = ordinals.entry(style.clone()).or_insert(0);
            *ord = ord.saturating_add(1);
            let ordinal = *ord;
            let num = owners.counted_numbering(&doc.styles, &p.props).filter(|_| wordcraft_doc::numbering::takes_list_number(p));
            let (mut label, mut levels, mut level) = (None, Vec::new(), 0u8);
            if let Some(n) = num
                && let Some((l, def)) = counters.next_label_indexed(&numbering, n.num, n.level)
                && def.format != NumFormat::Bullet
            {
                let vals = counters.values_indexed(&numbering, n.num).unwrap_or_default();
                for (k, v) in vals.iter().enumerate().take(usize::from(n.level.min(8)) + 1) {
                    let Some(lv) = numbering.level(n.num, k as u8) else { continue };
                    if matches!(lv.format, NumFormat::None | NumFormat::Bullet) {
                        continue;
                    }
                    let v = if *v == 0 { lv.start } else { *v };
                    let fmt = if def.legal && lv.format != NumFormat::DecimalZero { NumFormat::Decimal } else { lv.format };
                    levels.push((k as u8, fmt.format(v), def.text.contains(&format!("%{}", k + 1))));
                }
                label = Some(l);
                level = n.level.min(8);
            }
            let mut runs: Vec<(String, String)> = Vec::new();
            let mut off = 0usize;
            for r in &p.runs {
                let end = off.saturating_add(r.len);
                if let Some(cs) = &r.props.style
                    && !hide.leaves_out(doc, r.props.ins, r.props.del)
                    && let Some(t) = p.text.get(off..end)
                {
                    let t: String = t.chars().filter(|c| *c != wordcraft_doc::para::OBJ).collect();
                    match runs.last_mut() {
                        Some((s, prev)) if s == cs => prev.push_str(&t),
                        _ => runs.push((cs.clone(), t)),
                    }
                }
                off = end;
            }
            let i = entries.len();
            by_path.insert(path.clone(), i);
            para_entries.entry(style.clone()).or_default().push(i);
            for (cs, _) in &runs {
                let list = char_entries.entry(cs.clone()).or_default();
                if list.last() != Some(&i) {
                    list.push(i);
                }
            }
            let left_out: Vec<_> = p.run_ranges().filter(|(_, c)| hide.leaves_out(doc, c.ins, c.del)).map(|(r, _)| r).collect();
            let text = if left_out.is_empty() { p.plain_text() } else { p.text_without(&left_out) };
            entries.push(Entry { path, style, text: clean(&text), runs, label, levels, level, ordinal });
        }
        StyleIndex { entries, by_path, styles, ids, para_entries, char_entries }
    }

    /// The entry of the body paragraph at `path`.
    pub fn index_of(&self, path: &Path) -> Option<usize> {
        self.by_path.get(path).copied()
    }

    /// Where the header or footer of a page is, from the body paragraphs on the page (by path)
    /// and the page's first top-level block.
    pub fn page_at<'a>(&self, paths: impl Iterator<Item = &'a Path>, first_block: usize) -> At {
        let mut range: Option<(usize, usize)> = None;
        for i in paths.filter_map(|p| self.index_of(p)) {
            range = Some(range.map_or((i, i), |(a, b)| (a.min(i), b.max(i))));
        }
        match range {
            Some((first, last)) => At::Page { first, last: Some(last) },
            None => {
                // Body paths are in document order, including paragraphs inside tables, so
                // their top-level block indexes never decrease.
                let first = self.entries.partition_point(|e| e.path.0.first().is_none_or(|b| (*b as usize) < first_block));
                At::Page { first, last: None }
            }
        }
    }

    /// What a STYLEREF of `style` looks for, or its error text: no name, or a name that is
    /// neither a heading level 1-9 nor a style of the document.
    fn target(&self, style: &str) -> Result<Target, String> {
        let style = style.trim();
        if style.is_empty() {
            return Err(NO_STYLE_NAME.to_string());
        }
        if let Ok(n) = style.parse::<u8>()
            && (1..=9).contains(&n)
        {
            // The built-in style is named `heading N` whatever its id (localized Word writes
            // ids like `berschrift1`); else an id `HeadingN`.
            let id = self
                .styles
                .get(&format!("heading {n}"))
                .map(|s| s.0.clone())
                .or_else(|| self.ids.get(&format!("heading{n}")).cloned())
                .unwrap_or_else(|| format!("Heading{n}"));
            return Ok(Target::Para(id));
        }
        let Some((id, chr)) = self.styles.get(&style.to_lowercase()) else { return Err(not_defined(style)) };
        Ok(if *chr { Target::Char(id.clone()) } else { Target::Para(id.clone()) })
    }

    fn text_of(&self, i: usize, t: &Target) -> Option<String> {
        let e = self.entries.get(i)?;
        match t {
            Target::Para(id) => (e.style == *id).then(|| e.text.clone()),
            Target::Char(id) => e.runs.iter().find(|(s, _)| s == id).map(|(_, t)| clean(t)),
        }
    }

    /// The entries `t` matches, in order.
    fn matches(&self, t: &Target) -> &[usize] {
        let list = match t {
            Target::Para(id) => self.para_entries.get(id),
            Target::Char(id) => self.char_entries.get(id),
        };
        list.map_or(&[], Vec::as_slice)
    }

    /// The first entry of `found` (the entries a target matches, in order) in a STYLEREF's search
    /// order from `at`, with whether it counts as below the field. From a body paragraph: that
    /// paragraph and back to the start, then on from it. From a header or footer: the page's
    /// paragraphs (from the last when `last`), then back from the page, then on from it. A binary
    /// search over `found`, so a target few or no paragraphs have costs no walk over the body.
    fn first_in_order(found: &[usize], n: usize, at: At, last_first: bool) -> Option<(usize, bool)> {
        let at_or_before = |k: usize| found.partition_point(|&p| p <= k).checked_sub(1).and_then(|j| found.get(j)).copied();
        let from = |k: usize| found.get(found.partition_point(|&p| p < k)).copied().filter(|&p| p < n);
        match at {
            At::Body(i) => {
                let i = i.min(n.checked_sub(1)?);
                at_or_before(i).map(|p| (p, false)).or_else(|| from(i.saturating_add(1)).map(|p| (p, true)))
            }
            At::Page { first, last } => {
                if let Some(l) = last.filter(|&l| first <= l).map(|l| l.min(n.saturating_sub(1))) {
                    let on = if last_first { at_or_before(l).filter(|&p| p >= first) } else { from(first).filter(|&p| p <= l) };
                    if let Some(p) = on {
                        return Some((p, true));
                    }
                }
                let before = first.min(n).checked_sub(1).and_then(at_or_before);
                let after = last.map_or(first, |l| l.saturating_add(1));
                before.map(|p| (p, false)).or_else(|| from(after).map(|p| (p, true)))
            }
        }
    }

    /// The field's result as shown, the capitalization switches (`\* Upper`, `\* Lower`,
    /// `\* Caps`, `\* FirstCap`) applied. An error message keeps its capitalization, as in Word.
    pub fn eval(&self, instr: &str, at: At) -> String {
        self.eval_in(instr, at, None)
    }

    /// [`Self::eval`] for a field in a run of language `lang`, which the capitalization switches
    /// follow (see [`crate::fields::apply_case_switch_in`]).
    pub fn eval_in(&self, instr: &str, at: At, lang: Option<&str>) -> String {
        match self.result(&parse(instr), at) {
            Ok(text) => crate::fields::apply_case_switch_in(instr, text, lang),
            Err(error) => error,
        }
    }

    /// The field's text or number, or (`Err`) Word's error message.
    fn result(&self, code: &StyleRefCode, at: At) -> Result<String, String> {
        if code.extra {
            // Word reads a second argument as no style name at all.
            return Err(not_defined(""));
        }
        let target = self.target(&code.style)?;
        let no_text = || NO_TEXT.to_string();
        let (i, below) = Self::first_in_order(self.matches(&target), self.entries.len(), at, code.last).ok_or_else(no_text)?;
        let text = self.text_of(i, &target).ok_or_else(no_text)?;
        let e = self.entries.get(i).ok_or_else(no_text)?;
        // In a header or footer `\p` adds nothing: the text shows, as without it.
        let position = code.position && matches!(at, At::Body(_));
        let mut out = match code.number {
            Number::Text if position => String::new(),
            Number::Text => text,
            // The last number the label shows (`3` of `3 Response`, or of a "none" level's `%1`);
            // a label of the paragraph's own number that shows none recognisably, its last word;
            // else, as for an unnumbered heading or a "none" level's `Note`, the heading's count.
            Number::Chapter => {
                let own = e.levels.iter().any(|(k, ..)| *k == e.level);
                e.label
                    .as_deref()
                    .and_then(|l| {
                        let shown = l.split_whitespace().rev().find_map(|w| number_span(w, &e.levels));
                        shown.map(|n| n.trim_matches(|c: char| !c.is_alphanumeric()).to_string()).or_else(|| own.then(|| chapter_number(l)))
                    })
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| e.ordinal.to_string())
            }
            Number::Plain | Number::Full => {
                let own = match &e.label {
                    Some(l) if code.suppress => suppress(l, &e.levels, e.level),
                    Some(l) => l.trim().trim_end_matches('.').to_string(),
                    None => e.ordinal.to_string(),
                };
                if code.number == Number::Full && e.label.is_some() {
                    // Levels above the paragraph's that the label's own template doesn't show. By
                    // level, not position: a "none" level has no entry, its own (#4985) included.
                    let above: Vec<&str> = e.levels.iter().filter(|(k, _, shown)| *k < e.level && !shown).map(|(_, v, _)| v.as_str()).collect();
                    // An empty label of its own (a "none" level with no text) adds no part: `3`, not `3.`.
                    above.into_iter().chain(Some(own.as_str()).filter(|o| !o.is_empty())).collect::<Vec<_>>().join(".")
                } else {
                    own
                }
            }
        };
        if position {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(if below { "below" } else { "above" });
        }
        Ok(out)
    }
}

/// The number part of a label (`Chapter 2.` → `2`).
fn chapter_number(label: &str) -> String {
    let word = label.split_whitespace().last().unwrap_or("");
    word.trim_matches(|c: char| !c.is_alphanumeric()).to_string()
}

/// `\t`: the label without its words that hold no number (`Chapter 2.` → `2`). A "none" level's
/// label (`level` has no number of its own) holding none is left with nothing (`Note`, #4985);
/// any other label that holds none is kept whole.
fn suppress(label: &str, levels: &[(u8, String, bool)], level: u8) -> String {
    // Each word's numbers, without the text attached to them (`Section3` → `3`).
    let kept: Vec<&str> = label.split_whitespace().filter_map(|w| number_span(w, levels)).collect();
    let none = !levels.iter().any(|(k, ..)| *k == level);
    let s = match kept.is_empty() {
        true if none => String::new(),
        true => label.trim().to_string(),
        false => kept.join(" "),
    };
    s.trim_end_matches('.').to_string()
}

/// The part of `word` that holds the numbers the label's template shows (`levels` flagged shown),
/// with the delimiters around it (`(3)`, `1.1`, `2.`), without the text attached (`Section3` →
/// `3`); `None` when it holds none. A number written in letters (`a`, `iv`) counts only standing
/// apart from other letters: the `a` of `Chapter` isn't one.
fn number_span<'w>(word: &'w str, levels: &[(u8, String, bool)]) -> Option<&'w str> {
    let alpha = |c: Option<char>| c.is_some_and(char::is_alphabetic);
    let mut span: Option<(usize, usize)> = None;
    for (_, v, _) in levels.iter().filter(|(_, v, shown)| *shown && !v.is_empty()) {
        let letters = v.chars().any(char::is_alphabetic);
        for (i, _) in word.match_indices(v.as_str()) {
            let end = i.saturating_add(v.len());
            let before = word.get(..i).and_then(|s| s.chars().next_back());
            let after = word.get(end..).and_then(|s| s.chars().next());
            if letters && (alpha(before) || alpha(after)) {
                continue;
            }
            span = Some(span.map_or((i, end), |(a, b)| (a.min(i), b.max(end))));
        }
    }
    let (a, b) = span?;
    let lead: usize = word.get(..a)?.chars().rev().take_while(|c| !c.is_alphanumeric()).map(char::len_utf8).sum();
    let trail: usize = word.get(b..)?.chars().take_while(|c| !c.is_alphanumeric()).map(char::len_utf8).sum();
    word.get(a.saturating_sub(lead)..b.saturating_add(trail))
}

/// Does `p` hold a STYLEREF field?
pub fn has_styleref(p: &wordcraft_doc::Paragraph) -> bool {
    p.objects.iter().any(is_styleref)
}

fn is_styleref(o: &InlineObject) -> bool {
    matches!(o, InlineObject::Field { instr, .. } if crate::fields::field_name(instr) == "STYLEREF")
}

/// Does any header or footer of `doc` hold a STYLEREF field?
pub fn headers_use_styleref(doc: &Document) -> bool {
    doc.parts.keys().any(|id| doc.para_paths(StoryRef::Part(*id)).iter().any(|p| doc.para(StoryRef::Part(*id), p).is_some_and(has_styleref)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_names_levels_and_switches() {
        crate::test_fonts();
        let c = parse(r#"STYLEREF "Heading 1" \l \n \t \* MERGEFORMAT"#);
        assert_eq!(c.style, "Heading 1");
        assert!(c.last && c.suppress && !c.position);
        assert_eq!(c.number, Number::Plain);
        assert_eq!(parse("STYLEREF 1 \\s").style, "1");
        assert_eq!(parse("STYLEREF 1 \\s").number, Number::Chapter);
        let two = parse("STYLEREF Heading 2 \\p");
        assert_eq!((two.style.as_str(), two.extra, two.position), ("Heading", true, true));
        assert!(!parse(r#"STYLEREF "Heading 2" \* MERGEFORMAT"#).extra);
        assert!(parse(r#"STYLEREF "Heading 2" "\l""#).extra);
        assert_eq!(parse("STYLEREF").style, "");
    }

    /// The search order the index's binary search follows, walked entry by entry as it was before
    /// the index: the body paragraph and back, then on; or the page (from its last paragraph when
    /// `last_first`), back from it, then on.
    fn first_by_walk(found: &[usize], n: usize, at: At, last_first: bool) -> Option<(usize, bool)> {
        let order: Vec<(usize, bool)> = match at {
            At::Page { first, last } => {
                let on: Vec<usize> = match last {
                    Some(l) if first <= l => (first..l.min(n.saturating_sub(1)).saturating_add(1)).collect(),
                    _ => Vec::new(),
                };
                let after = last.map_or(first, |l| l.saturating_add(1));
                let page: Vec<usize> = if last_first { on.into_iter().rev().collect() } else { on };
                page.into_iter().map(|i| (i, true)).chain((0..first.min(n)).rev().map(|i| (i, false))).chain((after..n).map(|i| (i, true))).collect()
            }
            At::Body(i) => (0..=i.min(n.saturating_sub(1))).rev().map(|k| (k, false)).chain((i.saturating_add(1)..n).map(|k| (k, true))).collect(),
        };
        order.into_iter().find(|(i, _)| *i < n && found.contains(i))
    }

    #[test]
    fn the_index_finds_what_walking_the_body_finds() {
        // Every placement of matches among up to 7 paragraphs, from every body paragraph and every
        // page range (in and past the body), both ways round.
        for n in 0..=7usize {
            for mask in 0u32..(1 << n) {
                let found: Vec<usize> = (0..n).filter(|i| mask & (1 << i) != 0).collect();
                let mut ats: Vec<At> = (0..=n + 1).map(At::Body).collect();
                for first in 0..=n + 1 {
                    ats.push(At::Page { first, last: None });
                    for last in 0..=n + 1 {
                        ats.push(At::Page { first, last: Some(last) });
                    }
                }
                for at in ats {
                    for last_first in [false, true] {
                        assert_eq!(
                            StyleIndex::first_in_order(&found, n, at, last_first),
                            first_by_walk(&found, n, at, last_first),
                            "n {n}, found {found:?}, {at:?}, last {last_first}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn suppress_keeps_the_number() {
        crate::test_fonts();
        assert_eq!(suppress("Chapter 2.", &[(0, "2".into(), true)], 0), "2");
        assert_eq!(suppress("Chapter", &[(0, "a".into(), false)], 1), "", "an ancestor's number the label doesn't show");
        assert_eq!(suppress("Section3", &[(0, "3".into(), true)], 1), "3", "the text attached to the number");
        assert_eq!(suppress("Chapter a.", &[(0, "a".into(), true)], 0), "a", "a letter number standing apart, not Chapter's a");
        assert_eq!(suppress("(iv)", &[(0, "iv".into(), true)], 0), "(iv)", "delimiters stay");
        assert_eq!(suppress("1.2", &[(0, "1".into(), true), (1, "2".into(), true)], 1), "1.2");
        assert_eq!(suppress("Note", &[(0, "3".into(), false)], 1), "", "a none level's label");
        assert_eq!(suppress("Appendix", &[(0, "3".into(), false)], 0), "Appendix", "kept whole when the level has a number");
        assert_eq!(chapter_number("Chapter IV."), "IV");
    }

    /// Headers containing a defined but unused style used to rescan every body paragraph for
    /// every field on every page. The bound distinguishes that walk from an indexed lookup.
    #[test]
    fn many_missing_header_style_results_finish_without_a_body_scan() {
        let d = Document::from_text(&vec!["Original body paragraph."; 50_000].join("\n"));
        let ix = StyleIndex::build(&d, HideDeleted::default());
        let started = std::time::Instant::now();
        for i in 0..20_000 {
            let first = 25_000 + i % 20_000;
            assert_eq!(ix.eval("STYLEREF 9", At::Page { first, last: Some(first + 1) }), NO_TEXT);
        }
        assert!(started.elapsed().as_secs_f64() < 5.0, "missing-style lookups took {:?}", started.elapsed());
    }

    /// A simple document walk is the compatibility oracle for the indexed nearest match.
    fn scan_match(ix: &StyleIndex, target: &Target, at: At, last: bool) -> Option<(usize, bool)> {
        let n = ix.entries.len();
        let mut order = Vec::new();
        match at {
            At::Page { first, last: end } => {
                let on = match end {
                    Some(end) if first <= end => first..end.min(n.saturating_sub(1)).saturating_add(1),
                    _ => 0..0,
                };
                let mut page: Vec<_> = on.collect();
                if last {
                    page.reverse();
                }
                order.extend(page.into_iter().map(|i| (i, true)));
                order.extend((0..first.min(n)).rev().map(|i| (i, false)));
                order.extend((end.map_or(first, |i| i.saturating_add(1))..n).map(|i| (i, true)));
            }
            At::Body(i) => {
                order.extend((0..=i.min(n.saturating_sub(1))).rev().map(|i| (i, false)));
                order.extend((i.saturating_add(1)..n).map(|i| (i, true)));
            }
        }
        order.into_iter().find(|(i, _)| {
            ix.entries.get(*i).is_some_and(|e| match target {
                Target::Para(style) => &e.style == style,
                Target::Char(style) => e.runs.iter().any(|(s, _)| s == style),
            })
        })
    }

    fn search_document() -> Document {
        use wordcraft_doc::{Block, Pos, Table};
        let mut d = Document::from_text(&vec!["first middle last"; 42].join("\n"));
        let mut table = Table::new(2, 2, 200.0);
        table.rows[0].cells[0].blocks.push(std::sync::Arc::new(Block::Table(Table::new(1, 1, 100.0))));
        d.body.insert(4, std::sync::Arc::new(Block::Table(table)));
        for (i, path) in d.para_paths(StoryRef::Body).into_iter().enumerate() {
            let p = d.para_mut(StoryRef::Body, &path).unwrap();
            p.props.style = Some(
                if i % 7 == 0 {
                    "Heading1"
                } else if i % 7 == 3 {
                    "Heading2"
                } else {
                    "Normal"
                }
                .into(),
            );
            if i % 11 == 0 {
                p.text.clear();
                p.runs.clear();
            } else if p.text == "first middle last" {
                for (start, end, style) in [(0, 5, "Strong"), (6, 12, "Emphasis"), (13, 17, "Strong")] {
                    d.format_range(
                        &Pos { story: StoryRef::Body, path: path.clone(), off: start },
                        &Pos { story: StoryRef::Body, path: path.clone(), off: end },
                        &|c: &mut wordcraft_doc::CharProps| c.style = Some(style.into()),
                    )
                    .unwrap();
                }
            }
        }
        d
    }

    #[test]
    fn indexed_matches_keep_the_document_walk_order_and_empty_results() {
        let ix = StyleIndex::build(&search_document(), HideDeleted::default());
        let n = ix.entries.len();
        for instr in ["STYLEREF 1", "STYLEREF 2", "STYLEREF Normal", "STYLEREF Strong", "STYLEREF Emphasis", "STYLEREF 9"] {
            let target = ix.target(&parse(instr).style).unwrap();
            for first in (0..n + 2).chain([usize::MAX]) {
                let mut positions = vec![At::Body(first), At::Page { first, last: None }];
                positions.extend(
                    [0, first.saturating_sub(2), first, first.saturating_add(2), usize::MAX].map(|last| At::Page { first, last: Some(last) }),
                );
                for at in positions {
                    for last in [false, true] {
                        assert_eq!(
                            StyleIndex::first_in_order(ix.matches(&target), n, at, last),
                            scan_match(&ix, &target, at, last),
                            "{instr}, {at:?}, last={last}"
                        );
                    }
                }
            }
        }
        // An empty heading still wins the search, rather than falling through to later text.
        assert_eq!(ix.eval("STYLEREF 1", At::Body(0)), "");
        // Several nonadjacent Strong runs still return the first matching run's text.
        assert_eq!(ix.eval("STYLEREF Strong", At::Body(1)), "first");
        let styled_paragraphs = ix.entries.iter().filter(|e| e.runs.iter().any(|(s, _)| s == "Strong")).count();
        assert_eq!(ix.matches(&Target::Char("Strong".into())).len(), styled_paragraphs);
        let empty = StyleIndex::default();
        assert_eq!(StyleIndex::first_in_order(empty.matches(&Target::Para("Normal".into())), 0, At::Body(usize::MAX), false), None);
    }

    #[test]
    fn a_page_without_body_paths_finds_its_next_top_level_block() {
        let ix = StyleIndex::build(&search_document(), HideDeleted::default());
        for block in (0..50).chain([usize::MAX]) {
            let first = ix.entries.iter().position(|e| e.path.0.first().is_some_and(|b| *b as usize >= block)).unwrap_or(ix.entries.len());
            assert_eq!(ix.page_at(std::iter::empty(), block), At::Page { first, last: None });
        }
        assert_eq!(StyleIndex::default().page_at(std::iter::empty(), 0), At::Page { first: 0, last: None });
    }
}
