use super::doc_state::{Selection, TypedWord, typed_range};
use super::locale::SYSTEM_LOCALE;
use super::snapshot_types::LayoutEntry;
use super::view::DRAFT_WIDTH;
use super::{Arc, DocLayout, Document, LayoutCache, LayoutOptions, Session, StoryRef, Value, ViewMode};

impl Session {
    /// The current layout (recomputed when the document or view changed).
    pub fn layout(&mut self) -> Arc<DocLayout> {
        let typing = self.typing_word();
        self.layout_with(typing)
    }

    /// The newest layout already made for the document as it is now, without laying it out:
    /// for readers that only have `&self` (the status bar's caret position). `None` before the
    /// first layout or after an edit not yet laid out.
    pub fn laid_out(&self) -> Option<Arc<DocLayout>> {
        self.layout[0].as_ref().filter(|e| e.0.0 == self.rev).map(|e| e.5.clone())
    }

    /// Most recently computed layout for the current document revision, if any.
    pub(crate) fn cached_layout(&self) -> Option<&DocLayout> {
        self.layout.iter().flatten().find(|e| e.0.0 == self.rev).map(|e| &*e.5)
    }

    /// The section (an index into [`Document::sections`]) of the page the caret was last on
    /// ([`Session::page_hint`]) when that page shows header or footer `part`, from a layout already
    /// made. A header or footer repeats on many pages and may be stored on an earlier section
    /// ("Link to Previous"), so while one is edited this is the section of the page in front of
    /// the person, not of the part.
    pub fn page_hint_section(&self, part: u32) -> Option<usize> {
        let current = self.laid_out();
        let cached = self.layout.iter().flatten().map(|e| e.5.clone());
        current
            .into_iter()
            .chain(cached)
            .find_map(|l| l.pages.get(self.page_hint).filter(|p| p.header_story == Some(part) || p.footer_story == Some(part)).map(|p| p.section))
    }

    /// [`Session::layout`] with `typing` as the word being typed.
    fn layout_with(&mut self, typing: Option<wordcraft_layout::TypingWord>) -> Arc<DocLayout> {
        // Read Mode's Paper Layout shows the printed pages: Print Layout's layout, unchanged.
        let paper = self.view.read_layout == crate::cmd::view::ReadLayout::Paper;
        // Immersive Reader lays the text out in Read Mode's columns, one at a time, as wide as its
        // Column Width, with the document's own line spacing (Text Spacing adds to it).
        let immersive = self.view.immersive;
        let mode = if immersive || (self.view.read_mode && !paper) { ViewMode::Read } else { self.view.mode };
        let width = match mode {
            ViewMode::Read if immersive => self.view.immersive_column_width.points(self.view.immersive_window),
            ViewMode::Read => self.view.read_width,
            ViewMode::Web => self.view.web_width,
            // Show text wrapped within the document window: Draft and Outline follow the window.
            ViewMode::Draft | ViewMode::Outline if self.prefs.wrap_to_window => self.view.web_width,
            _ => DRAFT_WIDTH,
        };
        // Wrapped at the margins, Draft and Outline lay out the same whatever the window; a width
        // no window has keeps that layout apart from a window-wrapped one in the memo below.
        let margins = matches!(mode, ViewMode::Draft | ViewMode::Outline) && !self.prefs.wrap_to_window;
        let (width, opts_width) = if margins { (-DRAFT_WIDTH, DRAFT_WIDTH) } else { (width, width) };
        let height = if mode == ViewMode::Read { self.view.read_height } else { 0.0 };
        let line_spacing = if mode == ViewMode::Read && !immersive { self.view.read_line_spacing.map(f32::to_bits) } else { None };
        let spacing = (line_spacing, immersive && self.view.text_spacing);
        // Deletions in balloons depend on the view (the Comments pane, Read Mode, side by side), so
        // a view change that moves them in or out of the text lays it out again.
        let (hide_deleted, hide_inserted) = (self.view.hides_deleted(), self.view.hides_inserted());
        let deleted = (hide_deleted, hide_inserted, self.prefs.markup.hidden_deletions(), self.revisions_in_balloons());
        let outline = (mode == ViewMode::Outline).then(|| self.view.outline.view());
        let shown = (self.view.marks || self.prefs.marks.hidden, self.view.field_codes, self.view.marks || self.prefs.marks.optional_hyphens);
        // A dictionary or Language pack installed, removed or edited (in this document's window or
        // any other) proofs it again, open or parked. So does a change to the fonts missing fonts
        // are shown in, which every open document follows.
        let rev = (self.rev, {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (wordcraft_proof::dictionary_generation(), &self.prefs.font_substitutes).hash(&mut h);
            h.finish()
        });
        let (proofing, numeral) = (self.view.proofing, self.view.numeral);
        let fits = |e: &Option<LayoutEntry>| {
            e.as_ref().is_some_and(|(r, w, h, m, sp, _, pf, o, hd, n, t, sh)| {
                *r == rev
                    && (*w == width || mode == ViewMode::Print)
                    && *h == height
                    && *m == mode
                    && *sp == spacing
                    && *pf == proofing
                    && *n == numeral
                    && *hd == deleted
                    && *o == outline
                    && *t == typing
                    && *sh == shown
            })
        };
        if !fits(&self.layout[0]) && fits(&self.layout[1]) {
            self.layout.swap(0, 1);
        }
        if fits(&self.layout[0])
            && let Some(e) = &self.layout[0]
        {
            return e.5.clone();
        }
        let (fn_name, fn_path) = self.resolved_filenames();
        let (filename, filepath): (Option<Arc<str>>, Option<Arc<str>>) = (Some(Arc::from(fn_name.as_str())), Some(Arc::from(fn_path.as_str())));
        let opts = LayoutOptions {
            view: mode,
            web_width: opts_width,
            read_height: height,
            read_line_spacing: spacing.0.map(f32::from_bits),
            read_text_spacing: spacing.1,
            show_hidden: shown.0,
            show_optional_hyphens: shown.2,
            hide_deleted,
            hide_inserted,
            hide_marked: deleted.2,
            deletions_in_balloons: deleted.3,
            proofing: self.view.proofing,
            numeral: self.view.numeral.resolve(SYSTEM_LOCALE.get().map(String::as_str)),
            comment_balloons: false,
            field_codes: shown.1,
            outline: outline.clone(),
            proof: wordcraft_layout::ProofOptions {
                grammar: self.prefs.mark_grammar,
                spelling: self.prefs.spelling(),
                sentence_spaces: self.prefs.sentence_spaces,
            },
            typing_word: typing,
            filename: filename.clone(),
            filepath: filepath.clone(),
            draft_font: self.view.draft_font.clone(),
            wrap_to_window: self.prefs.wrap_to_window,
            font_substitutes: self.prefs.font_substitutes.clone(),
            // The editor shows a body page reference as stored until fields are updated.
            output_page_refs: false,
            bookmark_error: None,
        };
        let l = Arc::new(wordcraft_layout::layout(&self.doc, &mut self.cache, &opts));
        let [newest, _] = std::mem::take(&mut self.layout);
        self.layout =
            [Some((rev, width, height, mode, spacing, l.clone(), self.view.proofing, outline, deleted, self.view.numeral, typing, shown)), newest];
        l
    }

    /// The recorded word while the caret and the word are as typing left them; else drops it.
    fn typing_word(&mut self) -> Option<wordcraft_layout::TypingWord> {
        let t = self.typing.as_ref()?;
        let p = if self.sel.is_collapsed() && self.sel.focus == t.at { self.doc.para_at(&t.at) } else { None };
        match p {
            Some(p) if typed_range(&p.text, t.at.off) == Some((t.start, t.end)) => {
                Some(wordcraft_layout::TypingWord { rev: p.rev, start: t.start, end: t.end })
            }
            _ => {
                self.typing = None;
                None
            }
        }
    }

    /// After a successful command: a `text.*` edit at the caret records the word being typed;
    /// any other caret move ends it.
    pub(super) fn note_typing(&mut self, id: &str, before: Option<&Document>, sel_before: &Selection) {
        let at = &self.sel.focus;
        let edited = || before.is_some_and(|d| d.para_at(at).map(|p| &p.text) != self.doc.para_at(at).map(|p| &p.text));
        if id.starts_with("text.") && edited() {
            self.typing = self.word_being_typed();
        } else if self.sel != *sel_before {
            self.typing = None;
        }
    }

    /// The word the collapsed caret ends or sits in, as [`TypedWord`].
    fn word_being_typed(&self) -> Option<TypedWord> {
        if !self.sel.is_collapsed() {
            return None;
        }
        let at = self.sel.focus.clone();
        let (start, end) = typed_range(&self.doc.para_at(&at)?.text, at.off)?;
        Some(TypedWord { at, start, end })
    }

    /// The page as command `id` would leave it, for a live preview (Insert › Table's grid, #3931):
    /// the command runs on a copy of the document, with this caret and view, and the copy is laid
    /// out. The copy comes back with its layout, which is drawn from it: the layout's paragraph
    /// paths name the copy's paragraphs, not this document's, and so is the copy's selection,
    /// which is where the caret would be. The document, the selection, the undo history and Repeat
    /// are untouched. `None` when the command fails or isn't allowed here.
    pub fn preview_layout(&mut self, id: &str, params: &Value) -> Option<(Document, Selection, Arc<DocLayout>)> {
        // The word being typed keeps going without a squiggle on the preview: the command moves
        // the copy's caret off it and may split its paragraph, so it is found again by its place.
        let typing = self.typing_word();
        let at = self.sel.focus.clone();
        let mut copy = Session::with_registry(self.doc.clone(), self.registry.clone());
        copy.sel = self.sel.clone();
        copy.column = self.column.clone();
        copy.widened = self.widened.clone();
        copy.view = self.view.clone();
        copy.page_hint = self.page_hint;
        copy.hf_section = self.hf_section;
        copy.prefs = self.prefs.clone();
        copy.path = self.path.clone();
        copy.file_name = self.file_name.clone();
        copy.author = self.author.clone();
        copy.last_highlight = self.last_highlight;
        copy.last_bookmark = self.last_bookmark.clone();
        copy.system_region = self.system_region.clone();
        copy.editing_lang = self.editing_lang.clone();
        // The copy shares the paragraph layouts, so only what the command changed is laid out.
        std::mem::swap(&mut copy.cache, &mut self.cache);
        let layout = copy.run(id, params).is_ok().then(|| {
            let typing = typing.and_then(|t| {
                let p = copy.doc.para_at(&at)?;
                (t.end <= p.len()).then_some(wordcraft_layout::TypingWord { rev: p.rev, ..t })
            });
            copy.layout_with(typing)
        });
        std::mem::swap(&mut copy.cache, &mut self.cache);
        layout.map(|l| (copy.doc, copy.sel, l))
    }

    /// A layout for output (PDF, images, print): no proofing marks, print view, and page
    /// references in the body showing their bookmarks' pages, as Word prints them.
    pub fn export_layout(&self) -> Arc<DocLayout> {
        self.export_layout_with(false)
    }

    /// [`Session::export_layout`]; with `markup` (Print Markup) each page also has the markup
    /// area with the comments in balloons. Fields Word fills in for output show their fresh
    /// results ([`crate::cmd::references::output_fields_in`]).
    pub fn export_layout_with(&self, markup: bool) -> Arc<DocLayout> {
        let out = crate::cmd::references::output_fields_in(&self.doc, Some(&self.output_context()), self.output_hides_deleted(false));
        self.export_layout_of(out.as_ref().unwrap_or(&self.doc), markup)
    }

    /// [`Session::export_layout_with`] of `doc`, this document as it is output.
    pub(crate) fn export_layout_of(&self, doc: &Document, markup: bool) -> Arc<DocLayout> {
        self.output_layout_of(doc, markup, false, false, false)
    }

    /// Which body text an output layout with `final_text` leaves out ([`Session::output_layout_of`]:
    /// every deletion with `final_text`, else those Track Changes Options mark Hidden), so
    /// STYLEREF fields filled in for output agree with its text.
    pub(crate) fn output_hides_deleted(&self, final_text: bool) -> wordcraft_layout::HideDeleted {
        self.output_layout_options(final_text).hides_deleted(StoryRef::Body)
    }

    /// The tracked-change options of [`Session::output_layout_of`] with `final_text`.
    fn output_layout_options(&self, final_text: bool) -> LayoutOptions {
        let original = final_text && self.view.markup_mode() == crate::view::Markup::Original;
        LayoutOptions {
            // Without markup, the Original view prints the text before the changes.
            hide_deleted: final_text && !original,
            hide_inserted: original,
            hide_marked: self.prefs.markup.hidden_deletions(),
            ..Default::default()
        }
    }

    /// Which body text the view leaves out ([`LayoutOptions::hides_deleted`]): every deletion
    /// with No Markup or in balloons, else those Track Changes Options mark Hidden, so updated
    /// STYLEREF fields agree with what the view shows.
    pub(crate) fn body_hides_deleted(&self) -> wordcraft_layout::HideDeleted {
        self.hides_deleted_in(StoryRef::Body)
    }

    /// Which text of `story` the view leaves out: [`Self::body_hides_deleted`] for any story
    /// (deletions in balloons stay inline outside the body).
    pub(crate) fn hides_deleted_in(&self, story: StoryRef) -> wordcraft_layout::HideDeleted {
        LayoutOptions {
            hide_deleted: self.view.hides_deleted(),
            hide_inserted: self.view.hides_inserted(),
            hide_marked: self.prefs.markup.hidden_deletions(),
            deletions_in_balloons: self.revisions_in_balloons(),
            ..Default::default()
        }
        .hides_deleted(story)
    }

    /// Output layout with print visibility independent of the screen's display settings.
    /// `final_text` leaves tracked deletions out (a print job without markup, as Word's "No
    /// Markup"); with markup, deletions Track Changes Options mark Hidden take no space, as on
    /// screen.
    pub(crate) fn output_layout_of(&self, doc: &Document, markup: bool, show_hidden: bool, field_codes: bool, final_text: bool) -> Arc<DocLayout> {
        let (fn_name, fn_path) = self.resolved_filenames();
        let opts = LayoutOptions {
            view: ViewMode::Print,
            show_hidden,
            field_codes,
            comment_balloons: markup && self.prefs.markup.comments,
            numeral: self.view.numeral.resolve(SYSTEM_LOCALE.get().map(String::as_str)),
            filename: Some(Arc::from(fn_name.as_str())),
            filepath: Some(Arc::from(fn_path.as_str())),
            font_substitutes: self.prefs.font_substitutes.clone(),
            output_page_refs: true,
            bookmark_error: crate::locale::bookmark_error(),
            ..self.output_layout_options(final_text)
        };
        Arc::new(wordcraft_layout::layout(doc, &mut LayoutCache::new(), &opts))
    }

    /// Show missing fonts in the fonts the user picked for them (File › Options › Advanced ›
    /// Font Substitution), keyed by [`wordcraft_layout::FontSubstitutes::key`]: the setting the
    /// UI keeps between runs. A screen and print setting: the document doesn't change.
    pub fn set_font_substitutes(&mut self, subs: wordcraft_layout::FontSubstitutes) {
        // The layout follows: it is keyed on these choices.
        self.prefs.font_substitutes = subs;
    }

    /// Show Draft and Outline views in `font` (File › Options › Advanced › Use draft font), or in
    /// the document's own fonts (`None`). A screen setting: the document doesn't change.
    pub fn set_draft_font(&mut self, font: Option<wordcraft_layout::DraftFont>) {
        if self.view.draft_font != font {
            self.view.draft_font = font;
            self.layout = Default::default();
        }
    }

    /// Fit inserted and pasted pictures to the paragraph's available line width, including
    /// indents and nested cell margins, capped by its own section's column (#5428).
    /// Measure printed pages even in reflowing views: the size is stored in the document.
    /// Unlaid-out positions fall back to the narrowest section's text width.
    pub(crate) fn room_at(&mut self, pos: &wordcraft_doc::Pos) -> f32 {
        let fallback = crate::io::text_width(&self.doc);
        let layout = if !self.view.read_mode && !self.view.immersive && self.view.mode == ViewMode::Print {
            self.layout()
        } else {
            self.output_layout_of(&self.doc, false, false, false, false)
        };
        let Some((caret, page)) = layout.caret_on(pos, self.page_hint).and_then(|c| Some((c, layout.pages.get(c.page)?))) else {
            return fallback;
        };
        // Continuous sections can share a page; use the body's position to select its section.
        let at = match (pos.story, pos.path.0.first()) {
            (StoryRef::Body, Some(b)) => self.doc.section_index_of(*b as usize),
            _ => page.section,
        };
        let section = self.doc.sections().get(at).map(|(_, sp)| sp.for_multiple_pages(self.doc.settings.multiple_pages()));
        let column = match (&section, pos.story) {
            (Some(sp), StoryRef::Body) => {
                let boxes = sp.column_boxes();
                let x = caret.x - page.body.x;
                boxes.iter().find(|(cx, w)| x >= cx - 0.5 && x <= cx + w + 0.5).map_or_else(|| sp.text_width(), |(_, w)| *w)
            }
            (Some(sp), StoryRef::Part(_)) => sp.text_width(),
            (None, _) => fallback,
        };
        let lines = wordcraft_layout::hit::page_lines(page, pos.story)
            .iter()
            .filter(|h| *h.path == pos.path)
            .map(|h| h.right - h.left)
            .filter(|w| w.is_finite())
            .fold(0.0f32, f32::max);
        let room = if lines >= 1.0 { lines.min(column) } else { column };
        if room.is_finite() && room >= 1.0 { room } else { fallback }
    }

    /// Invalidate the cached layout (fonts changed etc.).
    pub fn relayout(&mut self) {
        self.layout = Default::default();
        self.cache.clear();
    }

    /// Set the language new documents are written in ([`Session::editing_lang`]; `None` or a
    /// malformed tag: US English). A document nobody has touched yet — untitled, unchanged, no
    /// undo steps, no text — switches too, so the blank document a session starts with follows
    /// the saved proofing default, or the interface language when none is saved. Nothing else
    /// changes and no undo step is added.
    pub fn set_editing_language(&mut self, tag: Option<&str>) {
        let tag = self
            .prefs
            .default_language
            .as_deref()
            .and_then(wordcraft_proof::lang::normalize_tag)
            .or_else(|| tag.and_then(wordcraft_proof::lang::normalize_tag));
        if self.editing_lang == tag {
            return;
        }
        self.editing_lang = tag;
        let untouched = self.path.is_none() && !self.dirty && self.history.is_empty() && self.redo.is_empty();
        if untouched && self.doc.plain_text(StoryRef::Body).trim().is_empty() && self.doc.paragraph_count() <= 1 {
            Arc::make_mut(&mut self.doc.styles).default_chr.lang = Some(self.editing_lang.clone().unwrap_or_else(|| "en-US".into()));
            self.rev = self.rev.wrapping_add(1);
            // Not an edit: the document is as untouched as it was.
            if self.made_rev == self.rev.wrapping_sub(1) {
                self.made_rev = self.rev;
            }
            self.relayout();
        }
    }
}
