use super::{DEFAULT_TAB, MAX_DICTIONARY, UiState, WordApp, desktop_theme, recent_fonts_from, theme};

/// What the operating system says about light and dark. macOS and Windows answer through winit;
/// winit reports nothing on Linux, where the desktop portal does ([`desktop_theme`]). `None` means
/// nobody answered, not a preference.
fn system_theme(ctx: &egui::Context, desktop_dark: Option<bool>) -> Option<egui::Theme> {
    ctx.system_theme().or_else(|| desktop_dark.map(|dark| if dark { egui::Theme::Dark } else { egui::Theme::Light }))
}

impl WordApp {
    /// Preferences to save between runs: the UI state plus the current user name and editing
    /// preferences.
    pub fn prefs(&self) -> UiState {
        let mut ui = self.ui.clone();
        ui.author = Some(self.session.author.clone());
        ui.initials = self.session.initials.clone();
        ui.dictionary = wordcraft_engine::proof::user_dictionary();
        ui.editing = self.session.prefs.clone();
        // Kept for older versions, which read the option from here.
        ui.print_backgrounds = self.session.prefs.print_background;
        ui.read_aloud_rate = self.session.read_aloud.rate();
        ui.read_aloud_skip_citations = self.session.read_aloud.skip_citations;
        ui.dark_page = self.session.view.dark_mode;
        ui.nav_pane = self.session.view.nav_pane;
        // View › Show preferences: the session's current state is the person's choice.
        ui.ruler = self.session.view.ruler;
        ui.gridlines = self.session.view.gridlines;
        ui.table_gridlines = self.session.view.table_gridlines;
        ui.marks = self.session.view.marks;
        // Also under the key the upstream change used, so a `ui.json` read by either keeps ¶.
        ui.show_formatting_marks = self.session.view.marks;
        ui.styles_pane_dock = self.session.view.styles_pane_dock;
        ui.check_spelling = self.session.view.proofing;
        ui.keyboard = self.session.keymap.clone();
        ui.ribbon = self.session.ribbon.clone();
        ui.ink_pens = self.session.view.draw.pens.clone();
        ui
    }

    /// Restore preferences saved by [`WordApp::prefs`].
    pub fn apply_prefs(&mut self, ui: UiState) {
        self.ui = ui;
        self.ui.backstage = false;
        // Word opens on Home every launch, so the tab `ui.json` holds is not restored. Going File
        // and back to the editor within the run still returns to the tab that was showing.
        self.ui.tab = DEFAULT_TAB.into();
        let recent_fonts = recent_fonts_from(self.ui.recent_fonts.iter().map(String::as_str));
        self.ui.recent_fonts = recent_fonts;
        // A `ui.json` from before the theme setting: its dark-mode switch picks Dark or Light.
        if let Some(dark) = self.ui.legacy_dark.take() {
            self.ui.theme = if dark { theme::Appearance::Dark } else { theme::Appearance::Light };
        }
        // A `ui.json` from before #822: its interface size was on top of the display scale, so it
        // becomes absolute on the first frame that knows that scale (`logic`). A chosen `uiScale`
        // (the current key) wins; "auto" can't be told from a missing key, so the old size does.
        self.legacy_interface_size =
            self.ui.legacy_interface_size.take().filter(|_| self.ui.interface_size.is_auto()).and_then(|old| theme::legacy_interface_percent(&old));
        // The session owns the name from here on; `prefs` copies it back when saving.
        // A saved empty name stays empty (#4368); one of only spaces keeps the default.
        if let Some(author) = self.ui.author.take()
            && (author.is_empty() || !author.trim().is_empty())
        {
            self.session.author = author;
        }
        self.session.initials = std::mem::take(&mut self.ui.initials).chars().take(wordcraft_engine::cmd::options::MAX_INITIALS_CHARS).collect();
        // A bound custom dictionary file is the source of truth: it is read at start-up. Restoring
        // the `ui.json` copy first would let a missing or unreadable file's words reach the default
        // `custom-dictionary.txt` on the next Add to Dictionary (#5840).
        let saved_words = std::mem::take(&mut self.ui.dictionary);
        if self.ui.editing.custom_dictionary.is_none() {
            for w in saved_words.iter().take(MAX_DICTIONARY) {
                let w = w.trim();
                if !w.is_empty() && w.chars().count() <= wordcraft_engine::cmd::options::MAX_WORD_CHARS {
                    wordcraft_engine::proof::add_word(w);
                }
            }
        }
        self.session.prefs = std::mem::take(&mut self.ui.editing);
        // A `ui.json` from before Print background colors and images was an editing preference:
        // its "Print the page color" turns it on.
        if self.ui.print_backgrounds {
            self.session.prefs.print_background = true;
        }
        // Check spelling as you type follows the saved preference (#1792).
        self.session.view.proofing = self.session.prefs.check_spelling;
        self.session.view.read_page_color = self.session.prefs.read_page_color;
        // The saved dictionaries folder (#1063) is searched from the start.
        if let Some(f) = self.session.prefs.dictionaries_folder.as_deref() {
            wordcraft_engine::cmd::options::use_dictionaries_folder(Some(f));
        }
        self.session.read_aloud.set_rate(self.ui.read_aloud_rate);
        self.session.read_aloud.skip_citations = self.ui.read_aloud_skip_citations;
        self.session.view.dark_mode = self.ui.dark_page;
        self.session.view.nav_pane = self.ui.nav_pane;
        // View › Show preferences, as the person left them (#4027).
        self.session.view.ruler = self.ui.ruler;
        self.session.view.gridlines = self.ui.gridlines;
        self.session.view.table_gridlines = self.ui.table_gridlines;
        // Show/Hide ¶ is one application-wide setting, as in Word: `marks` is its key, and
        // `showFormattingMarks` (written alongside it) also turns it on. The layout shows or hides
        // the marks, so it is redone when the setting changes.
        let marks = self.ui.marks || self.ui.show_formatting_marks;
        self.ui.marks = marks;
        self.ui.show_formatting_marks = marks;
        if self.session.view.marks != marks {
            self.session.view.marks = marks;
            self.session.relayout();
        }
        self.session.view.styles_pane_dock = self.ui.styles_pane_dock;
        self.session.view.proofing = self.ui.check_spelling;
        self.session.prefs.check_spelling = self.ui.check_spelling;
        // Keys for commands this version doesn't have are dropped.
        self.session.keymap = std::mem::take(&mut self.ui.keyboard);
        let reg = self.session.registry.clone();
        self.session.keymap.retain_known(&reg);
        // So are ribbon and toolbar commands.
        self.session.ribbon = std::mem::take(&mut self.ui.ribbon);
        self.session.ribbon.retain_known(&reg);
        self.session.view.draw.pens = std::mem::take(&mut self.ui.ink_pens);
        self.session.set_draft_font(self.ui.shown_draft_font());
    }

    /// Follow the desktop's light/dark choice while the app runs (Linux, where winit reports no
    /// system theme; see [`desktop_theme`]). The desktop app calls this once at start-up; unit
    /// tests and `ui_shot` don't, so what they draw doesn't depend on the host's desktop theme.
    pub fn watch_desktop_theme(&mut self, ctx: &egui::Context) {
        let ctx = ctx.clone();
        self.desktop_theme = desktop_theme::DesktopTheme::start(move || ctx.request_repaint());
    }

    /// Take the colour theme the suite's apps share from `store`, now and whenever one of them
    /// changes it, and keep the one picked here in it. The desktop app calls this once at start-up,
    /// after the preferences are loaded; tests and `ui_shot` never touch the person's own file.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn follow_suite_theme(&mut self, store: Option<crate::suite_themes::ThemeStore>) {
        self.theme_store = store;
        self.read_suite_theme();
    }

    /// The suite's colour theme, when another app has changed it.
    pub(super) fn read_suite_theme(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(theme) = self.theme_store.as_mut().and_then(crate::suite_themes::ThemeStore::poll) {
            self.ui.color_theme = theme;
        }
    }

    /// Pick a colour theme, for this app and the rest of the suite.
    pub(super) fn pick_color_theme(&mut self, theme: crate::suite_themes::ColorTheme) {
        self.ui.color_theme = theme;
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(Err(e)) = self.theme_store.as_mut().map(|s| s.save(theme)) {
            log::warn!("{e}");
        }
    }

    /// Whether the interface theme setting currently resolves to dark (`System` asks the OS).
    pub fn ui_is_dark(&self) -> bool {
        self.ui.theme.is_dark(self.ctx.as_ref().and_then(|ctx| system_theme(ctx, self.desktop_dark)))
    }

    /// Whether animation effects are on: the Animation effects setting, where `System` follows
    /// what the system last reported (on when it reports nothing).
    pub fn animations_on(&self) -> bool {
        self.ui.animations.enabled(self.system_animations)
    }

    /// What the system last said about its animation effects (`None`: it doesn't say).
    pub fn system_animations(&self) -> Option<bool> {
        self.system_animations
    }

    /// Ask the host for the system's animation setting.
    pub(super) fn read_system_animations(&mut self) {
        self.system_animations = self.services.animations_enabled.as_ref().and_then(|ask| ask());
    }

    /// Carry View › Full Screen (`view.fullScreen`, F11), Focus and Full Screen View (#1678) to
    /// the window, and follow the window when the system takes it in or out of full screen (the
    /// macOS title bar button, the window manager): in is Full Screen, out ends all three. Leaving
    /// full screen gives the window back its earlier size and place: the system keeps them, and
    /// [`window_geometry`] never saves a full-screen size (#980).
    pub(crate) fn sync_full_screen(&mut self, ctx: &egui::Context) {
        let v = &self.session.view;
        let want = v.full_screen || v.focus_mode || v.full_screen_view;
        let seen = ctx.input(|i| i.viewport().fullscreen);
        if seen != self.seen_full_screen {
            self.seen_full_screen = seen;
            if let Some(on) = seen
                && on != want
            {
                let v = &mut self.session.view;
                v.full_screen = on;
                if !on {
                    v.focus_mode = false;
                    v.full_screen_view = false;
                }
                self.sent_full_screen = on;
            }
        }
        let v = &self.session.view;
        let want = v.full_screen || v.focus_mode || v.full_screen_view;
        if want != self.sent_full_screen {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(want));
            self.sent_full_screen = want;
        }
    }
}
