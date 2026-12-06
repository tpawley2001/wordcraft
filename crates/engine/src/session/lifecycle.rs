use super::doc_state::MAX_UI_REQUESTS;
use super::prefs::Prefs;
use super::view::ViewState;
use super::{Arc, DocState, Document, ImeEditOutcome, Registry, Session, Value};

impl Session {
    /// Queue a request for the front end. A headless session never drains the queue, so only
    /// the newest [`MAX_UI_REQUESTS`] are kept.
    pub fn push_ui_request(&mut self, req: Value) {
        if self.ui_requests.len() >= MAX_UI_REQUESTS {
            self.ui_requests.remove(0);
        }
        self.ui_requests.push(req);
    }

    /// Save the custom dictionary through [`Session::user_dict_path`], if the host wired one up,
    /// with `removed` (words just taken out) left out of the merge with the file. A failed save
    /// keeps the words in memory and never fails the command (#40), as does a file outside the
    /// automation roots in force: it is read, then replaced beside itself (#3737).
    pub(crate) fn persist_user_dictionary(&self, removed: &[String]) {
        let Some(path) = self.user_dict_path.as_deref() else { return };
        let name = path.to_string_lossy();
        if let Err(e) = crate::file_access::check_read(&name)
            .and_then(|()| crate::file_access::check_write(&name))
            .and_then(|()| crate::custom_dict::save_custom_dictionary(path, removed))
        {
            log::warn!("custom dictionary: save failed: {e}");
        }
    }

    /// Use `dir` as the themes folder: read the custom colour and font sets and themes kept there,
    /// and save new ones to it (#1869). See [`crate::cmd::themes`].
    pub fn load_custom_themes(&mut self, dir: &std::path::Path) {
        self.custom_themes = crate::cmd::themes::CustomThemes::load(dir);
        self.themes_dir = Some(dir.to_path_buf());
    }

    /// Start an editing session at the document beginning with empty history and
    /// default view, preferences and a yellow highlighter independent of document undo.
    pub fn new(mut doc: Document) -> Self {
        // Content controls bound to a document property show the property (Word refreshes them on open).
        crate::cmd::controls::bound::refresh(&mut doc);
        // Plain-text controls bound to a custom XML part show the part's value, as in Word.
        crate::cmd::controls::bound_xml::refresh(&mut doc);
        Self::with_registry(doc, Arc::new(crate::cmd::registry()))
    }

    /// Initialise session defaults while sharing the immutable command registry with previews.
    pub(crate) fn with_registry(doc: Document, registry: Arc<Registry>) -> Self {
        let DocState {
            doc,
            sel,
            view,
            pending,
            pending_at,
            path,
            file_name,
            dirty,
            read_only,
            pending_move,
            find,
            goal_x,
            page_hint,
            new_header_parts,
            hf_return,
            hf_section,
            history,
            undo_evicted,
            redo,
            typing_open,
            join_next,
            equation_join_next,
            ime_text_join,
            join_anchor,
            autocap,
            rev,
            document_id,
            untitled,
            made_rev,
            ime_body_epoch,
            cache,
            layout,
            typing,
            originals,
            md_source,
            md_file,
            picture_looks,
            applied_styles,
            versions,
            autosave,
            bib_style,
            merge,
            math,
            password,
            #[cfg(not(target_arch = "wasm32"))]
            recovery_slot,
            also_selected,
            ungrouped,
            column,
            column_mode,
            extend_mode,
            extend_history,
            widened,
            edit_marks,
            go_back_step,
            compare_sources,
        } = DocState::new(doc, 1, ViewState::default());
        Session {
            doc,
            sel,
            view,
            pending,
            pending_accent: None,
            composed_at: None,
            pending_at,
            last_highlight: wordcraft_doc::props::Highlight::Yellow,
            last_bookmark: None,
            path,
            file_name,
            user_dict_path: None,
            default_user_dict_path: None,
            themes_dir: None,
            custom_themes: Default::default(),
            dirty,
            read_only,
            clipboard: None,
            clipboard_link: None,
            clipboard_source: None,
            pending_move,
            clipboard_text: String::new(),
            clipboard_html: String::new(),
            clipboard_rtf: String::new(),
            clip_history: Default::default(),
            last_copy: None,
            find,
            goal_x,
            page_hint,
            caret_upstream: false,
            registry,
            author: crate::brand::DEFAULT_AUTHOR.into(),
            initials: String::new(),
            painter: None,
            shape_painter: None,
            pending_text_move: None,
            copied_format: None,
            status: String::new(),
            new_header_parts,
            hf_return,
            hf_section,
            review_style: None,
            history,
            undo_evicted,
            redo,
            typing_open,
            join_next,
            equation_join_next,
            ime_text_join,
            join_anchor,
            autocap,
            rev,
            document_id,
            untitled,
            made_rev,
            protect_facts: std::sync::Mutex::new(None),
            ime_body_epoch,
            ime_state_revision: None,
            ime_state_seen: None,
            ime_edit_outcome: ImeEditOutcome::default(),
            ime_dispatch_active: false,
            ime_nested_outcome: None,
            #[cfg(any(test, feature = "test-support"))]
            ime_state_exhausted: false,
            pending_ime_application_change: false,
            ime_origin: false,
            cache,
            layout,
            typing,
            originals,
            md_source,
            md_file,
            picture_looks,
            applied_styles,
            last_command: None,
            recording: None,
            macros: Default::default(),
            versions,
            building_blocks: Default::default(),
            autosave,
            bib_style,
            merge,
            ui_requests: Vec::new(),
            math,
            math_left: false,
            math_latex: false,
            math_normal_text: false,
            also_selected,
            ungrouped,
            member: None,
            prefs: Prefs::default(),
            system_region: Default::default(),
            keymap: crate::KeyMap::default(),
            ribbon: crate::RibbonLayout::default(),
            editing_lang: None,
            read_aloud: Default::default(),
            windows: Default::default(),
            password,
            #[cfg(not(target_arch = "wasm32"))]
            recovery: None,
            #[cfg(not(target_arch = "wasm32"))]
            recovery_slot,
            column,
            column_mode,
            extend_mode,
            extend_history,
            widened,
            edit_marks,
            go_back_step,
            compare_sources,
            sources_shown: Default::default(),
            others: Vec::new(),
            order: vec![document_id],
            untitled_count: 1,
        }
    }
}
