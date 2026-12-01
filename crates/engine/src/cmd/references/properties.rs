use super::{InlineObject, NumFormat, Paragraph, Pos};

/// The summary property a TITLE, SUBJECT, AUTHOR, KEYWORDS or COMMENTS field shows.
pub(super) fn summary_property<'a>(core: &'a wordcraft_doc::CoreProps, field: &str) -> &'a str {
    match field {
        "TITLE" => &core.title,
        "SUBJECT" => &core.subject,
        "AUTHOR" => &core.creator,
        "KEYWORDS" => &core.keywords,
        "COMMENTS" => &core.description,
        _ => "",
    }
}

/// Set a summary property from its field; a property set this way is never missing from the
/// file ([`wordcraft_doc::InFile::Present`]).
pub(super) fn set_summary_property(core: &mut wordcraft_doc::CoreProps, field: &str, value: String) {
    use wordcraft_doc::InFile::Present;
    let f = &mut core.in_file;
    match field {
        "TITLE" => (core.title, f.title) = (value, Present),
        "SUBJECT" => (core.subject, f.subject) = (value, Present),
        "AUTHOR" => (core.creator, f.creator) = (value, Present),
        "KEYWORDS" => (core.keywords, f.keywords) = (value, Present),
        "COMMENTS" => (core.description, f.description) = (value, Present),
        _ => {}
    }
}

/// Is `name` (a DOCPROPERTY name) Title, Subject, Author, Keywords or Comments, empty and with no
/// element in the file it was read from? Word shows [`UNKNOWN_DOC_PROPERTY`] for it.
fn summary_property_missing(core: &wordcraft_doc::CoreProps, name: &str) -> bool {
    let f = &core.in_file;
    let (value, state) = match name.trim().to_ascii_lowercase().as_str() {
        "title" => (&core.title, f.title),
        "subject" => (&core.subject, f.subject),
        "author" => (&core.creator, f.creator),
        "keywords" => (&core.keywords, f.keywords),
        "comments" => (&core.description, f.description),
        _ => return false,
    };
    value.is_empty() && state == wordcraft_doc::InFile::Missing
}

/// The new value a summary-property field gives its property: the argument after the field's
/// name (`SUBJECT "Quarterly report"`, or one word without quotes: `SUBJECT Draft`; a backslash
/// makes the next character plain, so `"x \* Upper"` is x * Upper), at most 255 characters as Word
/// allows.
pub(super) fn new_property_value(instr: &str) -> Option<String> {
    wordcraft_layout::fields::text_argument(instr).map(|a| a.chars().take(255).collect())
}

/// A count (NUMWORDS, NUMCHARS, REVNUM) in the field's `\*` number format (digits without one),
/// with the field's capitalization switches.
pub(super) fn count_text(instr: &str, n: usize) -> String {
    let fmt = wordcraft_layout::fields::format_switch(instr).unwrap_or(NumFormat::Decimal);
    wordcraft_layout::fields::field_number(instr, fmt, u32::try_from(n).unwrap_or(u32::MAX))
}

/// A field's computed text with its capitalization switches (`\* Upper`, `\* Lower`, `\* Caps`,
/// `\* FirstCap`) applied in order.
pub(super) fn text_result(instr: &str, text: String) -> String {
    text_result_in(instr, text, None)
}

/// [`text_result`] for a field in a run of language `lang`, which the capitalization switches
/// follow (Turkish dotted and dotless i, Greek capitals without accents).
pub(super) fn text_result_in(instr: &str, text: String, lang: Option<&str>) -> String {
    wordcraft_layout::fields::apply_case_switch_in(instr, text, lang)
}

/// The result of a DATE or TIME field with picture `pic` in language `lang`: Word's error for a
/// picture item it rejects (`yyy`), else the date with the field's `\*` switches. A number format
/// (`\* Ordinal`, `\* roman`, `\* CardText`…) applies when the date came out as a whole number
/// (`\@ "d"`), as on a number field; capitalization switches apply either way.
pub(super) fn date_field_result(instr: &str, pic: &str, lang: Option<&str>) -> String {
    let Some(text) = crate::cmd::insert::format_date_field_in(pic, lang) else {
        return "Error! Unknown character in picture string.".into();
    };
    let number = (!text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())).then(|| text.parse::<u32>().ok()).flatten();
    match (number, wordcraft_layout::fields::format_switch(instr)) {
        (Some(n), Some(fmt)) if crate::cmd::table_formula::number_format_covers(fmt, f64::from(n)) => {
            wordcraft_layout::fields::field_number(instr, fmt, n)
        }
        _ => text_result_in(instr, text, lang),
    }
}

pub(super) use wordcraft_layout::fields::doc_property_arg;

/// The value of a document property under the name a `DOCPROPERTY` field uses: a custom property
/// when one has this name, else the built-in property (Word's English names, case-insensitively,
/// as Word's field accepts) from `core`. `None` for a name this function doesn't map (see
/// [`doc_property_result`] for the computed ones).
pub(super) fn doc_property(doc: &wordcraft_doc::Document, core: &wordcraft_doc::CoreProps, name: &str) -> Option<String> {
    if let Some(v) = doc.custom_prop(name) {
        return Some(v.to_string());
    }
    let c = core;
    Some(match name.trim().to_ascii_lowercase().as_str() {
        "title" => c.title.clone(),
        "subject" => c.subject.clone(),
        "author" => c.creator.clone(),
        "keywords" => c.keywords.clone(),
        "comments" => c.description.clone(),
        "category" => c.category.clone(),
        "lastsavedby" => c.last_modified_by.clone(),
        "revisionnumber" => c.revision.to_string(),
        _ => return None,
    })
}

/// Word's text for a DOCPROPERTY field whose name is neither a custom property nor a built-in one.
pub use wordcraft_layout::fields::UNKNOWN_DOC_PROPERTY;

/// Word's text for a DOCPROPERTY field with no property name (`DOCPROPERTY \* Upper`).
pub const NO_DOC_PROPERTY_NAME: &str = "Error! No property name supplied.";

/// Built-in property names Word's DOCPROPERTY field knows but this application cannot compute
/// (the file size, the editing time, a line count that matches Word's, Word's own template and
/// application name). A field naming one keeps its stored result on Update Field: the name is
/// valid in Word, so showing [`UNKNOWN_DOC_PROPERTY`] for it would be wrong.
const UNCOMPUTED_BUILT_IN_PROPERTIES: [&str; 7] = ["Bytes", "Lines", "NameofApplication", "ODMADocId", "Security", "Template", "TotalEditingTime"];

/// Counts of the document body for NUMWORDS, NUMCHARS and the DOCPROPERTY count names, as the
/// body stands when a count field is updated. Header and footer text is not counted, as in Word.
/// Each count is taken from the body once, when a field first needs it; Update Field then keeps
/// it current a paragraph at a time ([`Self::replace_paragraph`]), so thousands of count fields
/// don't each walk the body again. The counts live for one update only.
#[derive(Clone, Debug, Default)]
pub(super) struct BodyCounts {
    /// Words, numbered-list labels included (NUMWORDS, `Words`).
    words: Option<usize>,
    /// The character and paragraph counts, taken together in one walk of the body.
    text: Option<TextCounts>,
    /// Laid-out pages; `None` when no field asked for them (so layout isn't needed).
    pub pages: Option<usize>,
}

/// The body's character and paragraph counts, or one paragraph's share of them.
#[derive(Clone, Copy, Debug, Default)]
struct TextCounts {
    /// Characters without white space (`Characters`).
    characters: usize,
    /// Characters with spaces, paragraph marks not counted.
    characters_with_spaces: usize,
    /// Non-empty paragraphs.
    paragraphs: usize,
    /// Characters that are not white space (NUMCHARS).
    non_white: usize,
}

impl TextCounts {
    /// One paragraph's share, from its plain text.
    fn of_paragraph(text: &str) -> Self {
        TextCounts {
            characters: wordcraft_doc::count_chars_no_spaces(text),
            characters_with_spaces: wordcraft_doc::count_chars(text),
            paragraphs: usize::from(!text.trim().is_empty()),
            non_white: non_white_chars(text),
        }
    }

    /// `self` with `before` taken out and `after` put in.
    fn replaced(self, before: Self, after: Self) -> Self {
        let swap = |total: usize, b: usize, a: usize| total.saturating_sub(b).saturating_add(a);
        TextCounts {
            characters: swap(self.characters, before.characters, after.characters),
            characters_with_spaces: swap(self.characters_with_spaces, before.characters_with_spaces, after.characters_with_spaces),
            paragraphs: swap(self.paragraphs, before.paragraphs, after.paragraphs),
            non_white: swap(self.non_white, before.non_white, after.non_white),
        }
    }
}

fn non_white_chars(text: &str) -> usize {
    text.chars().filter(|c| !c.is_whitespace()).count()
}

/// One body paragraph's share of the counts a [`BodyCounts`] has taken, before or after Update
/// Field writes its results.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct ParagraphCounts {
    words: usize,
    text: TextCounts,
}

#[cfg(test)]
std::thread_local! {
    /// How many times the body's words and characters were counted on this thread (tests only).
    pub(super) static BODY_RECOUNTS: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 0)) };
}

impl BodyCounts {
    /// No counts taken yet; `pages` is the laid-out page count when the caller needs it.
    pub(super) fn new(pages: Option<usize>) -> Self {
        BodyCounts { pages, ..Default::default() }
    }

    /// The counts of `doc`'s body, all taken now; `pages` is the laid-out page count when the
    /// caller needs it. Every field's result is counted as shown (a count field's own stored
    /// result too), as Word does; an empty paragraph is not.
    pub(super) fn of(doc: &wordcraft_doc::Document, pages: Option<usize>) -> Self {
        let mut counts = Self::new(pages);
        counts.words(doc);
        counts.text(doc);
        counts
    }

    /// The body's words (Chinese and Japanese characters count one each, list labels count).
    pub(super) fn words(&mut self, doc: &wordcraft_doc::Document) -> usize {
        *self.words.get_or_insert_with(|| {
            #[cfg(test)]
            BODY_RECOUNTS.with(|c| c.set((c.get().0.saturating_add(1), c.get().1)));
            doc.word_count()
        })
    }

    /// The body's characters that are not white space (NUMCHARS).
    pub(super) fn non_white_chars(&mut self, doc: &wordcraft_doc::Document) -> usize {
        self.text(doc).non_white
    }

    fn text(&mut self, doc: &wordcraft_doc::Document) -> TextCounts {
        *self.text.get_or_insert_with(|| {
            #[cfg(test)]
            BODY_RECOUNTS.with(|c| c.set((c.get().0, c.get().1.saturating_add(1))));
            let mut counts = TextCounts { non_white: non_white_chars(&doc.plain_text(wordcraft_doc::StoryRef::Body)), ..Default::default() };
            for path in doc.para_paths(wordcraft_doc::StoryRef::Body) {
                let Some(p) = doc.para(wordcraft_doc::StoryRef::Body, &path) else { continue };
                let share = TextCounts::of_paragraph(&p.plain_text());
                counts.characters = counts.characters.saturating_add(share.characters);
                counts.characters_with_spaces = counts.characters_with_spaces.saturating_add(share.characters_with_spaces);
                counts.paragraphs = counts.paragraphs.saturating_add(share.paragraphs);
            }
            counts
        })
    }

    /// The count a DOCPROPERTY name (lower case) gives, taken from the body if it isn't yet.
    fn get(&mut self, doc: &wordcraft_doc::Document, key: &str) -> Option<usize> {
        match key {
            "words" => Some(self.words(doc)),
            "characters" => Some(self.text(doc).characters),
            "characterswithspaces" => Some(self.text(doc).characters_with_spaces),
            "paragraphs" => Some(self.text(doc).paragraphs),
            "pages" => self.pages,
            _ => None,
        }
    }

    /// The share of the counts taken so far that the body paragraph `p` gives.
    pub(super) fn paragraph(&self, p: &Paragraph) -> ParagraphCounts {
        if self.words.is_none() && self.text.is_none() {
            return ParagraphCounts::default();
        }
        let text = p.plain_text();
        ParagraphCounts {
            words: if self.words.is_some() { wordcraft_doc::count_words(&text) } else { 0 },
            text: if self.text.is_some() { TextCounts::of_paragraph(&text) } else { TextCounts::default() },
        }
    }

    /// Keeps the counts taken current after the body paragraph `p`, whose share was `before`,
    /// was changed. Numbering and the paragraphs themselves don't change, only `p`'s text.
    pub(super) fn replace_paragraph(&mut self, before: ParagraphCounts, p: &Paragraph) {
        let after = self.paragraph(p);
        if let Some(words) = &mut self.words {
            *words = words.saturating_sub(before.words).saturating_add(after.words);
        }
        if let Some(text) = &mut self.text {
            *text = text.replaced(before.text, after.text);
        }
    }
}

/// Does this DOCPROPERTY field code name a count of the body's text (`Words`, `Characters`,
/// `CharactersWithSpaces`, `Paragraphs`), which Update Field takes again when it reaches the field?
pub(super) fn doc_property_names_text_count(instr: &str) -> bool {
    wordcraft_layout::fields::field_name(instr) == "DOCPROPERTY"
        && doc_property_arg(instr)
            .is_some_and(|n| ["words", "characters", "characterswithspaces", "paragraphs"].contains(&n.trim().to_ascii_lowercase().as_str()))
}

/// Does this DOCPROPERTY field code name the `Pages` property (so Update Field needs the layout)?
pub(super) fn doc_property_names_pages(instr: &str) -> bool {
    wordcraft_layout::fields::field_name(instr) == "DOCPROPERTY" && doc_property_arg(instr).is_some_and(|n| n.trim().eq_ignore_ascii_case("pages"))
}

/// The value of an extended property the file stored and the model keeps as is
/// ([`wordcraft_doc::APP_KEPT`]): `Company`, `Manager`, `HyperlinkBase`. Empty when there is none.
pub(super) fn kept_app_property(doc: &wordcraft_doc::Document, name: &str) -> String {
    let Some(bytes) = doc.passthrough.get(wordcraft_doc::APP_KEPT) else { return String::new() };
    let text = String::from_utf8_lossy(bytes);
    text.lines().filter_map(|l| l.split_once('\t')).find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.to_string()).unwrap_or_default()
}

/// A `\#` numeric picture applied to a count, then the capitalization switches; else
/// [`count_text`] (the `\*` number formats).
pub(super) fn doc_property_count(instr: &str, n: usize) -> String {
    let (_, switch) = crate::cmd::table_formula::split_switch(instr);
    match switch.and_then(crate::cmd::table_formula::picture_of) {
        Some(picture) => text_result(instr, crate::cmd::table_formula::format_picture(n as f64, &picture)),
        None => count_text(instr, n),
    }
}

/// The new result of a DOCPROPERTY field on Update Field; `None` keeps the stored result. A field
/// with no name gives [`NO_DOC_PROPERTY_NAME`]; a name that is neither a custom property nor a
/// built-in one gives [`UNKNOWN_DOC_PROPERTY`], as does Title, Subject, Author, Keywords or Comments
/// when it is empty and the file had no element for it. Both are stored as is: Word does not apply the `\*`
/// capitalization switches to an error text. `date` formats a core date (an RFC 3339 instant) with
/// the field's `\@` picture or the given default, `None` when it isn't a date.
pub(super) fn doc_property_result(
    doc: &wordcraft_doc::Document,
    core: &wordcraft_doc::CoreProps,
    counts: &mut BodyCounts,
    date: impl Fn(&str, &str) -> Option<String>,
    instr: &str,
) -> Option<String> {
    let Some(name) = doc_property_arg(instr) else { return Some(NO_DOC_PROPERTY_NAME.to_string()) };
    if doc.custom_prop(&name).is_none() && summary_property_missing(core, &name) {
        return Some(UNKNOWN_DOC_PROPERTY.to_string());
    }
    if let Some(v) = doc_property(doc, core, &name) {
        return Some(text_result(instr, v));
    }
    let key = name.trim().to_ascii_lowercase();
    const DATE_PICTURE: &str = "M/d/yyyy h:mm AM/PM";
    match key.as_str() {
        "company" | "manager" | "hyperlinkbase" => return Some(text_result(instr, kept_app_property(doc, &key))),
        "createtime" => return date(&core.created, DATE_PICTURE),
        "lastsavedtime" => return date(&core.modified, DATE_PICTURE),
        "lastprinted" if core.last_printed.trim().is_empty() => return Some(String::new()),
        "lastprinted" => return date(&core.last_printed, DATE_PICTURE),
        _ => {}
    }
    if let Some(n) = counts.get(doc, &key) {
        return Some(doc_property_count(instr, n));
    }
    if UNCOMPUTED_BUILT_IN_PROPERTIES.iter().any(|n| n.eq_ignore_ascii_case(&key)) {
        return None;
    }
    Some(UNKNOWN_DOC_PROPERTY.to_string())
}

/// A field's `\@` date picture: the quoted text after it (switches may follow), or one word.
pub fn date_picture(instr: &str) -> Option<String> {
    let rest = instr.split_once("\\@")?.1.trim_start();
    let pic = match rest.strip_prefix('"') {
        Some(q) => q.split('"').next().unwrap_or(""),
        None => rest.split_whitespace().next().unwrap_or(""),
    };
    (!pic.is_empty()).then(|| pic.to_string())
}

/// The text a bookmark marks (field results included), up to its end in the same paragraph or
/// the paragraph's end. `None` when there is no such bookmark.
/// A bookmark in a header, footer, note, comment or text box counts too, as Word's F9 finds it
/// (measured in Word for Windows); the body's come first.
pub fn bookmark_text(doc: &wordcraft_doc::Document, name: &str) -> Option<String> {
    let (_, start) = all_bookmarks(doc).into_iter().find(|(n, _)| n == name)?;
    bookmark_text_at(doc, name, &start)
}

/// Does the bookmark `name` that starts at `start` end in the paragraph it starts in?
pub(super) fn bookmark_ends_in_its_paragraph(doc: &wordcraft_doc::Document, name: &str, start: &Pos) -> bool {
    doc.para(start.story, &start.path).is_some_and(|para| {
        para.object_offsets()
            .into_iter()
            .any(|o| o > start.off && matches!(para.object_at(o), Some(InlineObject::BookmarkEnd { name: n }) if n == name))
    })
}

/// Every bookmark start in the document: the body's, then those of each header, footer, note,
/// comment and text box in story order.
pub(super) fn all_bookmarks(doc: &wordcraft_doc::Document) -> Vec<(String, Pos)> {
    let mut out = doc.bookmarks();
    for id in doc.parts.keys() {
        let story = wordcraft_doc::StoryRef::Part(*id);
        for path in doc.para_paths(story) {
            let Some(p) = doc.para(story, &path) else { continue };
            for (off, o) in p.objects_with_offsets() {
                if let InlineObject::BookmarkStart { name } = o {
                    out.push((name.clone(), Pos { story, path: path.clone(), off }));
                }
            }
        }
    }
    out
}

/// [`bookmark_text`] for the bookmark `name` that starts at `start`, for a caller that has
/// looked the document's bookmarks up once. Reads the document as it is now, field results
/// included.
pub(crate) fn bookmark_text_at(doc: &wordcraft_doc::Document, name: &str, start: &Pos) -> Option<String> {
    BookmarkTextIndex::default().text_at(doc, name, start)
}

/// Marker locations shared by textual REF reads during one Update Fields call. Result writes
/// change object strings, not markers; no text or object value is retained in this index.
#[derive(Default)]
pub(super) struct BookmarkTextIndex {
    paragraphs: std::collections::HashMap<(wordcraft_doc::StoryRef, wordcraft_doc::Path), BookmarkParagraph>,
    /// Whether each bookmark ends in a later paragraph, looked up once per name: many REFs to one
    /// bookmark would otherwise walk its story each.
    spans: std::collections::HashMap<String, bool>,
}

impl BookmarkTextIndex {
    /// Does the bookmark `name` that starts at `start` end in a later paragraph than the one it
    /// starts in? Word's F9 shows such a bookmark's paragraphs as paragraphs of a REF's result,
    /// which a field's one-paragraph result can't hold. Only a bookmark that doesn't end in its
    /// own paragraph looks at the paragraphs after it.
    pub(super) fn spans_paragraphs(&mut self, doc: &wordcraft_doc::Document, name: &str, start: &Pos) -> bool {
        if let Some(&spans) = self.spans.get(name) {
            return spans;
        }
        let spans = self.find_spans(doc, name, start);
        self.spans.insert(name.to_string(), spans);
        spans
    }

    fn find_spans(&mut self, doc: &wordcraft_doc::Document, name: &str, start: &Pos) -> bool {
        let Some(para) = doc.para(start.story, &start.path) else { return false };
        let index = self.paragraphs.entry((start.story, start.path.clone())).or_insert_with(|| BookmarkParagraph::new(para));
        if index.ends.get(name).is_some_and(|v| v.last().is_some_and(|off| *off > start.off)) {
            return false;
        }
        let ends = |p: &wordcraft_doc::Paragraph| p.objects.iter().any(|o| matches!(o, InlineObject::BookmarkEnd { name: n } if n == name));
        doc.para_paths(start.story).into_iter().skip_while(|p| *p != start.path).skip(1).any(|path| doc.para(start.story, &path).is_some_and(ends))
    }

    /// Read current object values between this start and the first later matching end.
    /// Paragraph marker positions are cached only for this update; malformed storage uses the fragment reader.
    pub(super) fn text_at(&mut self, doc: &wordcraft_doc::Document, name: &str, start: &Pos) -> Option<String> {
        let para = doc.para(start.story, &start.path)?;
        let index = self.paragraphs.entry((start.story, start.path.clone())).or_insert_with(|| BookmarkParagraph::new(para));
        let end = index.ends.get(name).and_then(|v| v.get(v.partition_point(|off| *off <= start.off))).copied().unwrap_or(para.len());
        // The existing fragment reader has specific fallback behavior for mismatched marker
        // storage. Keep that behavior rather than interpreting malformed objects differently.
        if index.offsets.len() != para.objects.len() {
            return Some(doc.copy_range(start, &Pos { off: end, ..start.clone() }).plain_text().trim().to_string());
        }
        let text = para.text.get(start.off..end)?;
        let mut object = index.offsets.partition_point(|off| *off < start.off);
        let mut out = String::new();
        for c in text.chars() {
            if c == wordcraft_doc::para::OBJ {
                if let Some(o) = para.objects.get(object) {
                    out.push_str(o.plain_text());
                }
                object += 1;
            } else {
                out.push(c);
            }
        }
        Some(out.trim().to_string())
    }
}

struct BookmarkParagraph {
    offsets: Vec<usize>,
    ends: std::collections::HashMap<String, Vec<usize>>,
}

impl BookmarkParagraph {
    /// Index marker offsets and ordered closing positions without retaining object text.
    fn new(para: &wordcraft_doc::Paragraph) -> Self {
        let offsets = para.object_offsets();
        let mut ends: std::collections::HashMap<String, Vec<usize>> = Default::default();
        for (&off, o) in offsets.iter().zip(&para.objects) {
            if let InlineObject::BookmarkEnd { name } = o {
                ends.entry(name.clone()).or_default().push(off);
            }
        }
        Self { offsets, ends }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wordcraft_doc::{Document, Paragraph, StoryRef, para::OBJ, para::Run, para_block, props::CharProps};

    /// Build original marker storage, including deliberately mismatched object counts.
    fn paragraph(text: String, objects: Vec<InlineObject>) -> Paragraph {
        let mut p = Paragraph::new();
        p.text = text;
        p.runs = vec![Run { len: p.len(), props: CharProps::default() }];
        p.objects = objects;
        p
    }

    /// Construct a named opening marker for an original synthetic paragraph.
    fn start(name: &str) -> InlineObject {
        InlineObject::BookmarkStart { name: name.into() }
    }

    /// Construct a named closing marker for an original synthetic paragraph.
    fn end(name: &str) -> InlineObject {
        InlineObject::BookmarkEnd { name: name.into() }
    }

    /// First starts and closing ends win, while object results are read from the current document.
    #[test]
    fn bookmark_text_preserves_first_start_end_and_live_results() {
        let objects = vec![end("Target"), start("Target"), end("Other"), end("Target"), end("Target"), start("Target"), end("Target")];
        let mut d = Document::new();
        d.body = vec![
            para_block(paragraph(format!("{OBJ}é{OBJ}  α{OBJ}β  {OBJ}excluded{OBJ}{OBJ}duplicate{OBJ}"), objects)),
            para_block(paragraph(format!("{OBJ}later duplicate{OBJ}"), vec![start("Target"), end("Target")])),
        ];
        assert_eq!(bookmark_text(&d, "Target").as_deref(), Some("αβ"));
        assert_eq!(bookmark_text(&d, "target"), None, "names are case-sensitive");
        assert_eq!(bookmark_text(&d, "Absent"), None);
        let at = Pos::body(0, OBJ.len_utf8() + 'é'.len_utf8());
        assert_eq!(bookmark_text_at(&d, "Target", &at).as_deref(), Some("αβ"));
        // Text is read now, including fields whose result changed since start positions were found.
        d.body = vec![para_block(paragraph(
            format!("é{OBJ} {OBJ} {OBJ}tail"),
            vec![
                start("Target"),
                InlineObject::Field {
                    instr: "TITLE".into(),
                    result: "Original".into(),
                    locked: false,
                    dirty: false,
                    code: false,
                    form: String::new(),
                    code_paras: None,
                },
                end("Target"),
            ],
        ))];
        let at = Pos::body(0, 'é'.len_utf8());
        assert_eq!(bookmark_text_at(&d, "Target", &at).as_deref(), Some("Original"));
        if let InlineObject::Field { result, .. } = &mut d.para_mut(StoryRef::Body, &at.path).unwrap().objects[1] {
            *result = "Changed result".into();
        }
        assert_eq!(bookmark_text_at(&d, "Target", &at).as_deref(), Some("Changed result"));
    }

    /// Missing ends and mismatched marker storage retain the existing paragraph-end fallbacks.
    #[test]
    fn bookmark_text_preserves_missing_end_and_unpaired_object_fallbacks() {
        let mut d = Document::new();
        d.body = vec![para_block(paragraph(format!("{OBJ}before{OBJ}  tail Ω  "), vec![end("Target"), start("Target")]))];
        assert_eq!(bookmark_text(&d, "Target").as_deref(), Some("tail Ω"), "an earlier end is not a closing end");
        d.body.push(para_block(paragraph(format!("next paragraph{OBJ}"), vec![end("Target")])));
        assert_eq!(bookmark_text(&d, "Target").as_deref(), Some("tail Ω"), "ends in later paragraphs are ignored");
        d.body = vec![para_block(paragraph(format!("{OBJ} empty {OBJ}{OBJ} tail"), vec![start("Target"), end("Other")]))];
        assert_eq!(bookmark_text(&d, "Target").as_deref(), Some("empty  tail"), "markers without objects do not invent ends");
        d.body = vec![para_block(paragraph(format!("{OBJ}tail"), vec![start("Target"), end("Target")]))];
        assert_eq!(bookmark_text(&d, "Target").as_deref(), Some("tail"), "objects without markers do not invent ends");
        d.body = vec![para_block(paragraph(format!("{OBJ}{OBJ} tail"), vec![start("Target"), end("Target")]))];
        assert_eq!(bookmark_text(&d, "Target").as_deref(), Some(""));
    }

    /// Unrelated markers preserve target text without quadratic closing-marker lookup work.
    #[test]
    fn bookmark_text_end_lookup_scales_with_unrelated_markers() {
        let document = |n| {
            let mut objects = vec![start("Target")];
            objects.extend(std::iter::repeat_n(start("Other"), n));
            objects.push(end("Target"));
            let mut d = Document::new();
            d.body = vec![para_block(paragraph(format!("é{OBJ} α{}Ω {OBJ}tail", OBJ.to_string().repeat(n)), objects))];
            d
        };
        let (small, big) = (document(2_000), document(16_000));
        let at = Pos::body(0, 'é'.len_utf8());
        let check = |d| assert_eq!(bookmark_text_at(d, "Target", &at).as_deref(), Some("αΩ"));
        check(&small);
        check(&big);
        let measure = |d| {
            let cpu = || std::fs::read_to_string("/proc/thread-self/schedstat").ok()?.split_whitespace().next()?.parse::<u64>().ok();
            let mut total = 0_u64;
            let mut calls = 0;
            while total < 10_000_000 && calls < 128 {
                let before = cpu();
                check(d);
                let elapsed = match (before, cpu()) {
                    (Some(a), Some(b)) if b > a => b - a,
                    _ => return None,
                };
                total += elapsed;
                calls += 1;
            }
            Some(total as f64 * 1e-9 / f64::from(calls))
        };
        let (Some(a), Some(b)) = (measure(&small), measure(&big)) else {
            eprintln!("Bookmark text: CPU counter unavailable; semantic checks passed, timing assertion skipped");
            return;
        };
        eprintln!("Bookmark text: small={a:.9}s big={b:.9}s ratio={:.2}", b / a);
        assert!(b < a * 24.0 + 0.005, "8x markers must not take quadratic end lookup work: {a:.9}s -> {b:.9}s");
    }
    /// Indexed reads match the fragment reader for object values, offsets and malformed storage.
    #[test]
    fn indexed_bookmark_text_matches_fragment_text_for_objects_and_malformed_storage() {
        let field = InlineObject::Field {
            instr: "TITLE".into(),
            result: "  field β  ".into(),
            locked: false,
            dirty: false,
            code: true,
            form: String::new(),
            code_paras: None,
        };
        let objects = vec![
            end("Target"),
            InlineObject::ControlStart { control: Box::default() },
            start("Target"),
            field,
            InlineObject::PositionalTab { align: Default::default(), relative_to: Default::default(), leader: Default::default() },
            InlineObject::Equation { linear: "x+y".into(), display: false, math: Default::default() },
            InlineObject::Ruby {
                base: "漢字".into(),
                ruby: "かんじ".into(),
                align: Default::default(),
                size: 6.0,
                raise: 8.0,
                base_size: 12.0,
                lang: "ja-JP".into(),
                props: Box::default(),
            },
            InlineObject::Opaque { format: "docx".into(), xml: String::new(), text: "opaque Ω".into() },
            InlineObject::ControlEnd,
            end("Target"),
            end("Target"),
            start("Target"),
            end("Target"),
            start("Other"),
        ];
        let text = format!("é{} tail λ", (0..objects.len()).map(|_| format!(" {OBJ} ψ")).collect::<String>());
        for mismatch in [0, 1, 2] {
            let mut p = paragraph(text.clone(), objects.clone());
            match mismatch {
                1 => p.objects.truncate(3),
                2 => p.objects.push(end("Extra")),
                _ => {}
            }
            let mut d = Document::new();
            d.body = vec![para_block(p)];
            let original = d.clone();
            let p = d.para(StoryRef::Body, &wordcraft_doc::Path::top(0)).unwrap();
            let mut index = BookmarkTextIndex::default();
            for off in p.object_offsets().into_iter().chain([p.len()]) {
                let at = Pos::body(0, off);
                for name in ["Target", "Other", "Missing"] {
                    let end = p
                        .objects_with_offsets()
                        .find_map(|(o, v)| (o > off && matches!(v, InlineObject::BookmarkEnd { name: n } if n == name)).then_some(o))
                        .unwrap_or(p.len());
                    let expected = d.copy_range(&at, &Pos::body(0, end)).plain_text().trim().to_string();
                    assert_eq!(index.text_at(&d, name, &at), Some(expected), "mismatch={mismatch} off={off} name={name}");
                }
            }
            assert_eq!(d, original, "text extraction must not modify the source");
        }
    }

    /// A reused marker index reads changed field values without caching the old result text.
    #[test]
    fn indexed_bookmark_text_reads_changed_result_without_rebuilding_markers() {
        let mut d = Document::new();
        d.body = vec![para_block(paragraph(
            format!("{OBJ}{OBJ}{OBJ}"),
            vec![
                start("Target"),
                InlineObject::Field {
                    instr: "TITLE".into(),
                    result: "Old".into(),
                    locked: false,
                    dirty: true,
                    code: false,
                    form: String::new(),
                    code_paras: None,
                },
                end("Target"),
            ],
        ))];
        let at = Pos::body(0, 0);
        let mut index = BookmarkTextIndex::default();
        assert_eq!(index.text_at(&d, "Target", &at).as_deref(), Some("Old"));
        if let InlineObject::Field { result, .. } = &mut d.para_mut(StoryRef::Body, &at.path).unwrap().objects[1] {
            *result = "Changed αβ".into();
        }
        assert_eq!(index.text_at(&d, "Target", &at).as_deref(), Some("Changed αβ"));
        assert_eq!(index.paragraphs.len(), 1);
        assert_eq!(index.text_at(&d, "Target", &Pos::body(1, 0)), None);
    }
}
