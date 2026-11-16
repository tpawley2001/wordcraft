//! Task panes: Navigation (headings, pages, search results), Clipboard, Styles, Style Inspector,
//! Accessibility and Alt Text (see `a11y_pane`), Format Shape (see `format_shape`), Restrict Editing
//! ([`crate::dialogs_review`]), Comments, the Selection Pane, and the SmartArt Text Pane. `craft_ui::panes` draws them
//! around the document, with their title bars, menus and resize edges; the session's view flags say
//! which are open.

use std::collections::BTreeMap;

use craft_ui::panes::{Edge, PaneContent, PaneHost, PaneLabels, PaneRequest, PaneState, Place, SidePolicy};
use egui::{Stroke, Ui, vec2};
use serde_json::{Value, json};
use wordcraft_doc::numbering::{Counters, LevelSuffix};
use wordcraft_doc::section::NumFormat;
use wordcraft_doc::{Document, Path, Pos, StoryRef};
use wordcraft_engine::StylesPaneDock;

use crate::WordApp;
use crate::theme::{Tokens, regular, semibold};

mod comments;
mod host;
mod inspector;
mod nav;
mod reveal;
mod selection;
mod side;
mod state;

#[cfg(test)]
pub(crate) use comments::comment_draft;
use comments::comments;
pub(crate) use comments::{
    COMMENT_ROWS, CommentDrafts, comment_editor, commit_comment, commit_reply, flush_comment_drafts, has_comment_drafts, reply_editor,
};
use host::Content;
#[cfg(test)]
pub(crate) use host::apply;
pub use host::show;
pub(crate) use host::{F6Stop, note_f6_area, note_f6_target};
#[cfg(test)]
pub(crate) use host::{KeyRegion, key_region};
pub(crate) use host::{dock_command, overlay_open};
pub(crate) use inspector::describe_props;
use inspector::inspector;
use nav::nav;
#[cfg(test)]
use nav::{nav_heading, nav_headings, visible_headings};
use reveal::reveal;
use selection::selection;
use side::{clipboard, styles};
pub(crate) use state::float_rect;
#[cfg(test)]
use state::pane_state;
pub use state::{SavedDock, SavedPane, open};
pub(crate) use state::{lenient_order, lenient_places};

/// The task panes, in their default order: each edge's first pane is outermost.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pane {
    /// SmartArt Design › Text Pane, while a SmartArt graphic WordCraft can edit is selected.
    SmartArtText,
    Navigation,
    Clipboard,
    Styles,
    StyleInspector,
    RevealFormatting,
    Accessibility,
    AltText,
    FormatShape,
    RestrictEditing,
    Proofing,
    Comments,
    /// Layout › Arrange › Selection Pane (Alt+F10): the drawings by name, front-most first.
    Selection,
}

impl Pane {
    fn title(self) -> &'static str {
        match self {
            Self::SmartArtText => "Text Pane",
            Self::Navigation => "Navigation",
            Self::Clipboard => "Clipboard",
            Self::Styles => "Styles",
            Self::StyleInspector => "Style Inspector",
            Self::RevealFormatting => "Reveal Formatting",
            Self::Accessibility => "Accessibility",
            Self::AltText => "Alt Text",
            Self::FormatShape => "Format Shape",
            Self::RestrictEditing => "Restrict Editing",
            Self::Proofing => "Proofing",
            Self::Comments => "Comments",
            Self::Selection => "Selection",
        }
    }

    fn default_state(self) -> PaneState {
        let (edge, width) = match self {
            Self::SmartArtText => (Edge::Start, 250.0),
            Self::Navigation => (Edge::Start, 260.0),
            Self::Clipboard => (Edge::Start, 250.0),
            Self::Styles => (Edge::End, 250.0),
            Self::StyleInspector => (Edge::End, 240.0),
            Self::RevealFormatting => (Edge::End, 260.0),
            Self::Accessibility => (Edge::End, 280.0),
            Self::AltText => (Edge::End, 260.0),
            Self::FormatShape => (Edge::End, 280.0),
            Self::RestrictEditing => (Edge::End, 270.0),
            Self::Proofing => (Edge::End, 400.0),
            Self::Comments => (Edge::End, 290.0),
            Self::Selection => (Edge::End, 250.0),
        };
        PaneState::docked(edge, width)
    }

    /// The pane's key in `ui.json`'s `panePlaces`.
    pub fn key(self) -> &'static str {
        match self {
            Self::SmartArtText => "smartArtText",
            Self::Navigation => "navigation",
            Self::Clipboard => "clipboard",
            Self::Styles => "styles",
            Self::StyleInspector => "styleInspector",
            Self::RevealFormatting => "revealFormatting",
            Self::Accessibility => "accessibility",
            Self::AltText => "altText",
            Self::FormatShape => "formatShape",
            Self::RestrictEditing => "restrictEditing",
            Self::Proofing => "proofing",
            Self::Comments => "comments",
            Self::Selection => "selection",
        }
    }

    const ALL: [Self; 13] = [
        Self::SmartArtText,
        Self::Navigation,
        Self::Clipboard,
        Self::Styles,
        Self::StyleInspector,
        Self::RevealFormatting,
        Self::Accessibility,
        Self::AltText,
        Self::FormatShape,
        Self::RestrictEditing,
        Self::Proofing,
        Self::Comments,
        Self::Selection,
    ];

    fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|pane| pane.key() == key)
    }

    /// The command that closes the pane; Restrict Editing has none and closes in [`close`].
    fn close_command(self) -> Option<&'static str> {
        match self {
            Self::SmartArtText => Some("smartArt.textPane"),
            Self::Navigation => Some("view.navigationPane"),
            Self::Clipboard => Some("edit.clipboardPane"),
            Self::Styles => Some("view.stylesPane"),
            Self::StyleInspector => Some("styles.inspector"),
            Self::RevealFormatting => Some("view.revealFormattingPane"),
            Self::Accessibility => Some("view.accessibilityPane"),
            Self::AltText => Some("view.altTextPane"),
            Self::FormatShape => Some("view.formatShapePane"),
            Self::Comments => Some("view.commentsPane"),
            Self::Selection => Some("view.selectionPane"),
            Self::RestrictEditing | Self::Proofing => None,
        }
    }
<<<<<<< ours
=======
    Ok(keys)
}

/// The panes open now, from the session's view flags, in the user's order.
pub fn open(app: &WordApp) -> Vec<Pane> {
    let v = &app.session.view;
    let smart_art = v.smart_art_pane && wordcraft_engine::cmd::smart_art::selected_smart_art(&app.session).is_some();
    let mut open = [
        (Pane::SmartArtText, smart_art),
        (Pane::Navigation, v.nav_pane),
        (Pane::Clipboard, v.clipboard_pane),
        (Pane::Styles, v.styles_pane),
        (Pane::StyleInspector, v.style_inspector),
        (Pane::Accessibility, v.accessibility_pane),
        (Pane::AltText, v.alt_text_pane),
        (Pane::FormatShape, v.format_shape_pane),
        (Pane::RestrictEditing, app.restrict.open),
        (Pane::Comments, v.comments_pane),
    ]
    .into_iter()
    .filter_map(|(pane, shown)| shown.then_some(pane))
    .collect::<Vec<_>>();
    let order = order(app);
    open.sort_by_key(|pane| order.iter().position(|p| p == pane).unwrap_or(usize::MAX));
    open
}

/// Where a task pane other than Styles sits, kept in `ui.json` (#1756). Styles keeps its place in
/// `view.stylesPaneDock` and `stylesPaneFloat`.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SavedPane {
    /// `None`: the pane's default edge.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dock: Option<SavedDock>,
    /// `[x, y, width, height]` of the floating pane, also kept while it is docked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub float: Option<[f32; 4]>,
    /// The docked width, kept between runs (#2571): the pane opens as wide as it was left.
    /// Clamped on load, so a damaged file cannot make a pane fill the window.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SavedDock {
    Left,
    Right,
    Float,
}

/// `panePlaces` as saved: unknown panes, places and rects are dropped, not the whole file.
pub(crate) fn lenient_places<'de, D: serde::Deserializer<'de>>(d: D) -> Result<BTreeMap<String, SavedPane>, D::Error> {
    let v = <Value as serde::Deserialize>::deserialize(d)?;
    let Some(map) = v.as_object() else { return Ok(BTreeMap::new()) };
    let dock = |v: &Value| match v.as_str() {
        Some("left") => Some(SavedDock::Left),
        Some("right") => Some(SavedDock::Right),
        Some("float") => Some(SavedDock::Float),
        _ => None,
    };
    Ok(Pane::ALL
        .iter()
        .filter(|pane| **pane != Pane::Styles)
        .filter_map(|pane| {
            let saved = map.get(pane.key())?;
            let place = SavedPane {
                dock: saved.get("dock").and_then(dock),
                float: saved.get("float").and_then(float_rect),
                width: saved.get("width").and_then(number).map(pane_width),
            };
            Some((pane.key().to_string(), place))
        })
        .collect())
}

/// Four finite numbers as `[x, y, width, height]`; `craft_ui::panes` brings a saved rect back
/// inside the window.
pub(crate) fn float_rect(v: &Value) -> Option<[f32; 4]> {
    let [x, y, w, h] = v.as_array().map(Vec::as_slice)? else { return None };
    let n = |v: &Value| v.as_f64().map(|n| n as f32).filter(|n| n.is_finite());
    n(x).zip(n(y)).zip(n(w)).zip(n(h)).map(|(((x, y), w), h)| [x, y, w, h])
}

/// A finite number as an `f32`.
fn number(v: &Value) -> Option<f32> {
    v.as_f64().map(|n| n as f32).filter(|n| n.is_finite())
}

/// A docked pane's width, clamped to the range a pane may take: a damaged or hand-edited
/// `ui.json` cannot give a pane the whole window or no room at all.
pub(crate) fn pane_width(w: f32) -> f32 {
    w.clamp(MIN_PANE_WIDTH, MAX_PANE_WIDTH)
}

/// The narrowest and widest a docked task pane may be, points (≈ 1.7 in to 16.7 in).
pub(crate) const MIN_PANE_WIDTH: f32 = 96.0;
pub(crate) const MAX_PANE_WIDTH: f32 = 1200.0;

/// `stylesPaneWidth` as saved: a width outside the range is clamped, not the whole file dropped.
pub(crate) fn lenient_width<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<f32>, D::Error> {
    let v = <Value as serde::Deserialize>::deserialize(d)?;
    Ok(match v {
        Value::Null => None,
        // An unreadable width (`1e40` overflows an f32) is dropped, not clamped: the pane then
        // opens at its default, as with a missing key.
        Value::Number(n) => n.as_f64().map(|n| n as f32).filter(|w| w.is_finite()).map(pane_width),
        _ => None,
    })
}

/// A pane's place and size: Styles' from `view.stylesPaneDock` and its own preferences, the
/// others' from `panePlaces`.
fn pane_state(app: &WordApp, pane: Pane) -> PaneState {
    if pane == Pane::Styles {
        return styles_state(app);
    }
    let default = pane.default_state();
    let Some(saved) = app.ui.pane_places.get(pane.key()) else { return default };
    let place = match saved.dock {
        Some(SavedDock::Left) => Place::Docked(Edge::Start),
        Some(SavedDock::Right) => Place::Docked(Edge::End),
        Some(SavedDock::Float) => Place::Floating,
        None => default.place,
    };
    PaneState { place, size: saved.width.map(pane_width).or(default.size), float_rect: saved.float }
}

/// The Styles pane's place and size, from `view.stylesPaneDock` and the UI preferences (#1756).
fn styles_state(app: &WordApp) -> PaneState {
    let place = match app.session.view.styles_pane_dock {
        StylesPaneDock::Right => Place::Docked(Edge::End),
        StylesPaneDock::Left => Place::Docked(Edge::Start),
        StylesPaneDock::Floating => Place::Floating,
    };
    PaneState { place, size: app.ui.styles_pane_width.map(pane_width).or(Pane::Styles.default_state().size), float_rect: app.ui.styles_pane_float }
}

fn labels() -> PaneLabels {
    PaneLabels {
        menu: tl!("Pane Options").into(),
        move_start: tl!("Dock Left").into(),
        move_end: tl!("Dock Right").into(),
        float: tl!("Float").into(),
        close: tl!("Close").into(),
        move_pane: tl!("Move Pane: {title}").into(),
        resize: tl!("Resize Pane").into(),
        ..PaneLabels::default()
    }
}

struct Content<'a> {
    app: &'a mut WordApp,
>>>>>>> theirs
}

impl PaneContent<Pane> for Content<'_> {
    fn title(&self, pane: &Pane) -> String {
        tl!(pane.title()).into()
    }

    fn body(&mut self, ui: &mut Ui, pane: &Pane) {
        let app = &mut *self.app;
        crate::rtl::root(ui, |ui| match pane {
            Pane::SmartArtText => crate::dialogs_smart_art::text_pane(app, ui),
            Pane::Navigation => nav(app, ui),
            Pane::Clipboard => clipboard(app, ui),
            Pane::Styles => styles(app, ui),
            Pane::StyleInspector => inspector(app, ui),
            Pane::RevealFormatting => reveal(app, ui),
            Pane::Accessibility => crate::a11y_pane::accessibility(app, ui),
            Pane::AltText => crate::a11y_pane::alt_text(app, ui),
            Pane::FormatShape => {
                egui::ScrollArea::vertical().show(ui, |ui| crate::format_shape::pane(app, ui));
            }
            Pane::RestrictEditing => crate::dialogs_review::restrict_pane(app, ui),
            Pane::Proofing => crate::proofing_pane::show(app, ui),
            Pane::Comments => comments(app, ui),
            Pane::Selection => selection(app, ui),
        })
    }

    fn default_state(&self, pane: &Pane) -> PaneState {
        pane.default_state()
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
<<<<<<< ours
mod tests_f6_regions;
#[cfg(test)]
mod tests_update_style_prompt;
=======
mod tests {
    use super::{Content, Pane};
    use craft_ui::panes::PaneContent;
    use egui::vec2;

    /// #1902: Clipboard Delete returns focus to the document like paste does.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn clipboard_delete_returns_focus_to_the_document() {
        use egui_kittest::kittest::Queryable;

        let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("Hello")), crate::Services::default());
        app.run("select.all", serde_json::json!({})).unwrap();
        app.run("edit.copy", serde_json::json!({})).unwrap();
        assert_eq!(app.session.clip_history.items().len(), 1);
        app.run("edit.clipboardPane", serde_json::json!({"value": true})).unwrap();
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
            |ui, app: &mut crate::WordApp| {
                let ctx = ui.ctx().clone();
                app.logic(&ctx);
                app.ui(ui);
            },
            app,
        );
        h.run_steps(4);
        // Focus the button for real: a bare accesskit click leaves egui focus empty, and an
        // unrelated chrome-click helper would hand focus to the canvas on its own.
        h.get_by_label("Delete").focus();
        h.run_steps(2);
        h.state_mut().canvas.want_focus = false;
        h.get_by_label("Delete").click();
        h.run_steps(4);
        assert!(h.state().canvas.focused, "Delete returns focus to the document");
        assert!(h.state().session.clip_history.items().is_empty(), "the item was deleted");
    }

    /// F6 past the last pane gives the document the keyboard, and typing reaches it (#1756).
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn f6_past_the_last_pane_types_into_the_document() {
        let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("")), crate::Services::default());
        app.run("view.navigationPane", serde_json::json!({"value": true})).unwrap();
        app.run("edit.clipboardPane", serde_json::json!({"value": true})).unwrap();
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
            |ui, app: &mut crate::WordApp| {
                let ctx = ui.ctx().clone();
                app.logic(&ctx);
                app.ui(ui);
            },
            app,
        );
        h.run_steps(4);
        assert!(h.state().canvas.focused);
        let f6 = egui::Event::Key { key: egui::Key::F6, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
        for pane in ["Navigation", "Clipboard"] {
            h.input_mut().events.push(f6.clone());
            h.run_steps(2);
            assert!(!h.state().canvas.focused, "F6 moved the keyboard to the {pane} pane");
        }
        h.input_mut().events.push(f6);
        h.run_steps(2);
        assert!(h.state().canvas.focused, "F6 past the last pane returns to the document");
        h.input_mut().events.push(egui::Event::Text("typed".into()));
        h.run_steps(2);
        assert_eq!(h.state().session.doc.plain_text(wordcraft_doc::StoryRef::Body).trim(), "typed");
    }

    fn pane_harness(app: crate::WordApp) -> egui_kittest::Harness<'static, crate::WordApp> {
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
            |ui, app: &mut crate::WordApp| {
                let ctx = ui.ctx().clone();
                app.logic(&ctx);
                app.ui(ui);
            },
            app,
        );
        h.run_steps(4);
        h
    }

    fn press(h: &mut egui_kittest::Harness<'static, crate::WordApp>, key: egui::Key, modifiers: egui::Modifiers) {
        h.input_mut().events.push(egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers });
        h.run_steps(2);
    }

    /// F6 and Shift+F6 with a dialog open leave the keyboard in the dialog: no pane title bar and
    /// no document behind it takes it.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn f6_in_an_open_dialog_keeps_focus_there() {
        for panes in [true, false] {
            let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("")), crate::Services::default());
            app.run("view.navigationPane", serde_json::json!({"value": panes})).unwrap();
            app.run("ui.dialog", serde_json::json!({"name": "replace"})).unwrap();
            let mut h = pane_harness(app);
            let focused = h.ctx.memory(|m| m.focused());
            for shift in [false, true] {
                press(&mut h, egui::Key::F6, if shift { egui::Modifiers::SHIFT } else { egui::Modifiers::NONE });
                assert_eq!(h.ctx.memory(|m| m.focused()), focused, "panes open: {panes}, shift: {shift}");
                assert!(!h.state().canvas.focused && h.state().dialog.is_some(), "panes open: {panes}, shift: {shift}");
            }
        }
    }

    /// #2571: the docked widths — the Navigation pane's among them — are saved with the other
    /// preferences and come back on the next run.
    #[test]
    fn pane_widths_are_kept_between_runs() {
        let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("")), crate::Services::default());
        app.ui.pane_places.entry(Pane::Navigation.key().into()).or_default().width = Some(320.0);
        app.ui.styles_pane_width = Some(280.0);
        let saved = serde_json::to_vec(&app.prefs()).expect("the preferences serialize");

        let mut next = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("")), crate::Services::default());
        next.apply_prefs(crate::UiState::from_json(&saved).expect("the saved preferences"));
        assert_eq!(super::pane_state(&next, Pane::Navigation).size, Some(320.0), "the Navigation pane's width");
        assert_eq!(super::styles_state(&next).size, Some(280.0), "the Styles pane's width");
    }

    /// A damaged or hand-edited width is clamped (or dropped), so a pane never takes the window.
    #[test]
    fn hostile_pane_widths_are_clamped() {
        let ui = crate::UiState::from_json(br#"{"panePlaces":{"navigation":{"width":1e9},"comments":{"width":-20}},"stylesPaneWidth":50000}"#)
            .expect("the preferences");
        assert_eq!(ui.pane_places["navigation"].width, Some(super::MAX_PANE_WIDTH));
        assert_eq!(ui.pane_places["comments"].width, Some(super::MIN_PANE_WIDTH));
        assert_eq!(ui.styles_pane_width, Some(super::MAX_PANE_WIDTH), "a huge but readable width");
        let overflow = crate::UiState::from_json(br#"{"stylesPaneWidth":1e40}"#).expect("the preferences");
        assert_eq!(overflow.styles_pane_width, None, "a width that overflows f32 is dropped");
    }

    /// Ctrl and F-key shortcuts run while F6 has put the keyboard on a pane's title bar; a pane's
    /// text field keeps Ctrl+H for itself.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn shortcuts_run_while_a_pane_title_bar_has_focus() {
        let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("")), crate::Services::default());
        app.run("view.navigationPane", serde_json::json!({"value": true})).unwrap();
        let mut h = pane_harness(app);
        press(&mut h, egui::Key::F6, egui::Modifiers::NONE);
        assert!(!h.state().canvas.focused && h.ctx.memory(|m| m.focused()).is_some(), "the title bar has the keyboard");
        press(&mut h, egui::Key::H, egui::Modifiers::COMMAND);
        assert_eq!(h.state().dialog.as_ref().map(|d| d.name()), Some("replace"), "Ctrl+H opened Replace");
        press(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
        assert!(h.state().dialog.is_none());

        h.state_mut().nav_search_focus = true;
        h.run_steps(2);
        assert!(h.ctx.text_edit_focused());
        press(&mut h, egui::Key::H, egui::Modifiers::COMMAND);
        assert!(h.state().dialog.is_none(), "the search field keeps Ctrl+H");
    }

    /// A dialog button with the keyboard keeps Ctrl+Z away from the document behind the dialog.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn shortcuts_stay_out_of_the_document_while_a_dialog_button_has_focus() {
        use egui_kittest::kittest::Queryable;

        let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("")), crate::Services::default());
        app.run("text.insert", serde_json::json!({"text": "kept"})).unwrap();
        app.run("ui.dialog", serde_json::json!({"name": "wordCount"})).unwrap();
        let mut h = pane_harness(app);
        // Two buttons are labelled Close (the dialog's title bar and its own row); either will do.
        if let Some(close) = h.query_all_by_label("Close").next() {
            close.focus();
        }
        h.run_steps(2);
        assert!(!h.state().canvas.focused, "the document gave up the keyboard");
        assert!(!h.ctx.text_edit_focused() && h.ctx.memory(|m| m.focused()).is_some(), "Close has the keyboard");
        press(&mut h, egui::Key::Z, egui::Modifiers::COMMAND);
        assert_eq!(h.state().session.doc.plain_text(wordcraft_doc::StoryRef::Body).trim(), "kept", "Ctrl+Z left the document alone");
        assert_eq!(h.state().dialog.as_ref().map(|d| d.name()), Some("wordCount"));
    }

    /// Escape during a pane's title-bar drag cancels the drag and leaves full screen on.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn escape_during_a_pane_drag_keeps_full_screen() {
        use egui_kittest::kittest::Queryable;

        let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("")), crate::Services::default());
        app.run("view.navigationPane", serde_json::json!({"value": true})).unwrap();
        app.run("view.fullScreen", serde_json::json!({"value": true})).unwrap();
        let mut h = pane_harness(app);
        let title = h.get_by_label_contains("Move Pane: ").rect().center();
        let button =
            |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        h.input_mut().events.extend([egui::Event::PointerMoved(title), button(title, true)]);
        h.run_steps(2);
        let away = title + egui::vec2(300.0, 200.0);
        h.input_mut().events.push(egui::Event::PointerMoved(away));
        h.run_steps(2);
        assert!(h.ctx.dragged_id().is_some(), "the title bar is dragged");
        press(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
        assert!(h.state().session.view.full_screen);
        h.input_mut().events.push(button(away, false));
        h.run_steps(2);
        assert!(h.state().session.view.full_screen);
        let docked = craft_ui::panes::Place::Docked(craft_ui::panes::Edge::Start);
        assert_eq!(super::pane_state(h.state(), Pane::Navigation).place, docked, "the drag was cancelled");
    }

    /// With Navigation docked left, Comments dropped over Navigation's outer third docks left of
    /// it, where the preview showed, and the order survives a restart; over Navigation's inner
    /// third it goes back inside.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn comments_dropped_over_navigations_outer_third_docks_left_of_it() {
        use egui_kittest::kittest::Queryable;

        let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("")), crate::Services::default());
        app.run("view.navigationPane", serde_json::json!({"value": true})).unwrap();
        app.run("view.commentsPane", serde_json::json!({"value": true})).unwrap();
        let mut h = pane_harness(app);
        // A docked pane's title bar starts at its panel's left edge.
        let panel = |h: &egui_kittest::Harness<'static, crate::WordApp>, pane: Pane| h.get_by_label(&format!("Move Pane: {}", pane.title())).rect();
        let button =
            |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        let drag = |h: &mut egui_kittest::Harness<'static, crate::WordApp>, to: egui::Pos2| {
            let from = h.get_by_label("Move Pane: Comments").rect().center();
            h.input_mut().events.extend([egui::Event::PointerMoved(from), button(from, true)]);
            h.run_steps(1);
            h.input_mut().events.push(egui::Event::PointerMoved(from + egui::vec2(-8.0, 6.0)));
            h.run_steps(1);
            h.input_mut().events.push(egui::Event::PointerMoved(to));
            h.run_steps(1);
            h.input_mut().events.push(button(to, false));
            h.run_steps(3);
        };
        let nav = panel(&h, Pane::Navigation);
        drag(&mut h, egui::pos2(nav.left() + 60.0, nav.center().y));
        let (comments, nav_after) = (panel(&h, Pane::Comments), panel(&h, Pane::Navigation));
        assert_eq!(comments.left(), nav.left(), "Comments is outermost");
        assert!(nav_after.left() > comments.right(), "Navigation sits inside it");
        assert_eq!(super::open(h.state()), vec![Pane::Comments, Pane::Navigation]);

        let saved = serde_json::to_vec(&h.state().prefs()).unwrap();
        let mut next = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), crate::Services::default());
        next.apply_prefs(serde_json::from_slice(&saved).unwrap());
        next.session.view.comments_pane = true;
        assert_eq!(super::open(&next), vec![Pane::Comments, Pane::Navigation], "the order is kept");

        let nav = panel(&h, Pane::Navigation);
        let width = Pane::Navigation.default_state().size.unwrap();
        drag(&mut h, egui::pos2(nav.left() + width * 0.85, nav.center().y));
        assert_eq!(super::open(h.state()), vec![Pane::Navigation, Pane::Comments]);
        assert!(panel(&h, Pane::Comments).left() > panel(&h, Pane::Navigation).right(), "back inside Navigation");

        let mut junk = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), crate::Services::default());
        junk.apply_prefs(serde_json::from_str(r#"{"paneOrder": ["comments", 3, "nope", "comments", "navigation"], "navPane": true}"#).unwrap());
        assert_eq!(junk.ui.pane_order, vec!["comments", "navigation"], "unknown and repeated keys are dropped");
        for bad in [serde_json::json!({"pane": "comments", "before": "comments"}), serde_json::json!({"pane": "comments", "before": 7})] {
            assert!(junk.run("ui.paneDock", bad.clone()).is_err(), "{bad}");
        }
        junk.run("ui.paneDock", serde_json::json!({"pane": "navigation", "before": null})).unwrap();
        assert_eq!(junk.ui.pane_order.last().map(String::as_str), Some("navigation"));
    }

    /// An F6 the user bound runs its command; plain F6 still moves to the panes when only
    /// Shift+F6 is bound.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn a_user_bound_f6_runs_its_command() {
        for key in ["F6", "Shift+F6"] {
            let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("")), crate::Services::default());
            app.run("view.navigationPane", serde_json::json!({"value": true})).unwrap();
            app.session.keymap = wordcraft_engine::keymap::KeyMap::from_value(&serde_json::json!({"assigned": {key: "view.focus"}}));
            let mut h = pane_harness(app);
            assert!(h.state().canvas.focused);
            let m = if key == "F6" { egui::Modifiers::NONE } else { egui::Modifiers::SHIFT };
            press(&mut h, egui::Key::F6, m);
            assert!(h.state().session.view.focus_mode, "{key} ran its command");
            press(&mut h, egui::Key::F6, m);
            assert!(!h.state().session.view.focus_mode, "{key} ran its command again");
            if key == "Shift+F6" {
                h.state_mut().canvas.want_focus = true;
                h.run_steps(2);
                press(&mut h, egui::Key::F6, egui::Modifiers::NONE);
                assert!(!h.state().canvas.focused, "plain F6 moved the keyboard to the pane");
            }
        }
    }

    /// Every pane's body fits a pane at the 200 pt minimum width (the host clips what doesn't):
    /// button rows wrap and fields narrow. Restrict Editing shows its style list and password
    /// fields.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn pane_bodies_fit_the_narrowest_pane() {
        // 200 pt less the 10 pt body margins and the frame's 1 pt strokes.
        const BODY: f32 = 178.0;
        let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("Hello")), crate::Services::default());
        app.run("select.all", serde_json::json!({})).unwrap();
        app.run("edit.copy", serde_json::json!({})).unwrap();
        app.restrict = crate::dialogs_review::RestrictPane {
            open: true,
            formatting: true,
            show_styles: true,
            editing: true,
            asking: true,
            ..Default::default()
        };
        let panes = [
            Pane::Navigation,
            Pane::Clipboard,
            Pane::Styles,
            Pane::StyleInspector,
            Pane::Accessibility,
            Pane::AltText,
            Pane::FormatShape,
            Pane::RestrictEditing,
            Pane::Comments,
        ];
        let widths = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let seen = widths.clone();
        let mut fonts = false;
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(400.0, 1200.0)).build_ui_state(
            move |ui, app: &mut crate::WordApp| {
                // Fonts take effect the frame after they are installed.
                if !fonts {
                    crate::theme::install_fonts(ui.ctx());
                    fonts = true;
                    return;
                }
                let mut row = Vec::new();
                for pane in panes {
                    let width = ui
                        .allocate_ui_with_layout(vec2(BODY, 1200.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                            ui.set_max_width(BODY);
                            Content { app: &mut *app }.body(ui, &pane);
                            ui.min_rect().width()
                        })
                        .inner;
                    row.push((pane, width));
                }
                *seen.borrow_mut() = row;
            },
            app,
        );
        h.run_steps(3);
        let widths = widths.borrow();
        assert_eq!(widths.len(), panes.len());
        let wide: Vec<_> = widths.iter().filter(|(_, width)| *width > BODY + 0.5).collect();
        assert!(wide.is_empty(), "wider than the pane: {wide:?}");
    }

    /// A pane other than Styles floated from its menu comes back floating, at the same rect, after
    /// a restart; junk in `panePlaces` reads as the defaults (#1756).
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn a_floated_pane_floats_again_after_a_restart() {
        use craft_ui::panes::Place;
        use egui_kittest::kittest::Queryable;
        let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("")), crate::Services::default());
        app.run("view.navigationPane", serde_json::json!({"value": true})).unwrap();
        let mut h = pane_harness(app);
        let bar = h.get_by_label_contains("Move Pane: ").rect();
        let on_row = |r: egui::Rect| r.center().y > bar.top() && r.center().y < bar.bottom();
        h.get_all_by_label("Pane Options").find(|n| on_row(n.rect())).expect("the menu button beside the title bar").click();
        h.run_steps(2);
        h.get_by_label("Float").click();
        h.run_steps(3);
        assert_eq!(super::pane_state(h.state(), Pane::Navigation).place, Place::Floating);
        let rect = h.state().ui.pane_places.get("navigation").and_then(|p| p.float).expect("the float rect is kept");

        let saved = serde_json::to_vec(&h.state().prefs()).unwrap();
        let mut next = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), crate::Services::default());
        next.apply_prefs(serde_json::from_slice(&saved).unwrap());
        let state = super::pane_state(&next, Pane::Navigation);
        assert_eq!((state.place, state.float_rect), (Place::Floating, Some(rect)));
        assert_eq!(super::pane_state(&next, Pane::Clipboard), Pane::Clipboard.default_state(), "other panes keep their defaults");

        let mut junk = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), crate::Services::default());
        junk.apply_prefs(
            serde_json::from_str(
                r#"{"panePlaces": {"navigation": {"dock": "top", "float": [1, "x", 3, 4]}, "clipboard": 7, "nope": {}}, "navPane": true}"#,
            )
            .unwrap(),
        );
        assert_eq!(super::pane_state(&junk, Pane::Navigation), Pane::Navigation.default_state(), "junk reads as the default");
        assert!(junk.session.view.nav_pane, "the rest of the file still loads");
        let mut odd = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), crate::Services::default());
        odd.apply_prefs(serde_json::from_str(r#"{"panePlaces": [1, 2], "navPane": true}"#).unwrap());
        assert!(odd.ui.pane_places.is_empty() && odd.session.view.nav_pane);
    }

    /// `ui.paneDock` docks or floats any pane and reads its place, as the pane's menu does
    /// (#1756); Styles goes through `view.stylesPaneDock`; junk is refused and changes nothing.
    #[test]
    fn pane_dock_command_docks_floats_and_reads_each_pane() {
        use craft_ui::panes::{Edge, Place};
        use serde_json::json;
        let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("")), crate::Services::default());
        assert_eq!(app.run("ui.paneDock", json!({"pane": "navigation"})).unwrap(), json!({"pane": "navigation", "dock": "left"}));
        assert_eq!(app.run("ui.paneDock", json!({"pane": "comments"})).unwrap(), json!({"pane": "comments", "dock": "right"}));
        assert_eq!(app.run("ui.paneDock", json!({"pane": "navigation", "dock": "float"})).unwrap()["dock"], "float");
        assert_eq!(super::pane_state(&app, Pane::Navigation).place, Place::Floating);
        app.run("ui.paneDock", json!({"pane": "comments", "dock": "left"})).unwrap();
        assert_eq!(super::pane_state(&app, Pane::Comments).place, Place::Docked(Edge::Start));
        assert_eq!(app.run("ui.paneDock", json!({"pane": "styles", "dock": "float"})).unwrap(), json!({"pane": "styles", "dock": "float"}));
        assert_eq!(app.session.view.styles_pane_dock, wordcraft_engine::StylesPaneDock::Floating);
        assert!(!app.ui.pane_places.contains_key("styles"), "Styles keeps its place in the view state");
        for junk in [
            json!({}),
            json!({"pane": "nope", "dock": "left"}),
            json!({"pane": 3}),
            json!({"pane": "navigation", "dock": "top"}),
            json!({"pane": "navigation", "dock": 1}),
            json!({"pane": "navigation", "dock": null}),
        ] {
            assert!(app.run("ui.paneDock", junk.clone()).is_err(), "{junk}");
        }
        assert_eq!(super::pane_state(&app, Pane::Navigation).place, Place::Floating, "junk changed nothing");
    }

    /// #3032: Delete is greyed out for built-in styles in the Styles pane (the engine refuses
    /// them — `crates/engine/src/cmd/para.rs`), while custom styles keep it enabled.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn built_in_styles_grey_out_delete_in_the_styles_pane() {
        use egui_kittest::kittest::{NodeT, Queryable};

        /// Draw only the pane, so each style name labels exactly one node — the ribbon's Styles
        /// gallery shows the same names — right-click the row, and report whether its Delete is
        /// greyed out.
        fn delete_is_disabled(style: &str) -> bool {
            let mut app =
                crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("Hello")), crate::Services::default());
            app.run("styles.create", serde_json::json!({"name": "Callout"})).unwrap();
            // The pane writes in the "semibold" family, which the app installs with the rest of the
            // interface fonts (`chrome::title_bar`). Fonts take effect the frame after they are set,
            // so the first frame only installs them and the pane is drawn from the second on.
            let mut fonts = false;
            let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(400.0, 1200.0)).build_ui_state(
                |ui, app: &mut crate::WordApp| {
                    if !fonts {
                        crate::theme::install_fonts(ui.ctx());
                        fonts = true;
                        return;
                    }
                    super::styles(app, ui);
                },
                app,
            );
            h.run_steps(4);
            h.get_by_label(style).click_secondary();
            h.run_steps(3);
            h.get_by_label("Delete").accesskit_node().is_disabled()
        }
        assert!(delete_is_disabled("Normal"), "the built-in style's Delete is greyed out");
        assert!(!delete_is_disabled("Callout"), "the custom style's Delete stays enabled");
    }
}
>>>>>>> theirs

#[cfg(test)]
mod navigation_tests {
    use std::sync::Arc;

    use super::*;

    /// Numbered headings are listed with the number they show, and numbered body paragraphs in
    /// the same list still count (#3418).
    #[test]
    fn headings_show_their_list_numbers() {
        use wordcraft_doc::props::NumRef;
        use wordcraft_doc::{CharProps, ListKind, Paragraph, para_block};
        let mut doc = Document::new();
        let num = Arc::make_mut(&mut doc.numbering).add_list(ListKind::Legal);
        let para = |text: &str, style: &str, level: Option<u8>| {
            let mut p = Paragraph::with_text(text, CharProps::default()).styled(style);
            p.props.numbering = level.map(|level| NumRef { num, level });
            para_block(p)
        };
        doc.body = vec![
            para("Intro", "Heading1", Some(0)),
            para("Scope", "Heading2", Some(1)),
            para("A numbered body paragraph", "Normal", Some(1)),
            para("Terms", "Heading2", Some(1)),
            para("Method", "Heading1", Some(0)),
            para("Appendix", "Heading1", None),
        ];
        let texts: Vec<String> = nav_headings(&doc).into_iter().map(|(_, _, t)| t).collect();
        assert_eq!(texts, ["1. Intro", "1.1. Scope", "1.3. Terms", "2. Method", "Appendix"]);
    }

    #[test]
    fn long_headings_wrap_without_stretching_navigation() {
        // A heading that runs well past the width, and a single word wider than the pane.
        let headings = ["An extremely long heading with words that must stay inside the navigation pane ".repeat(20), "x".repeat(400)];
        // Draw one heading in a pane of `width`: the pane rect, the heading row's rect, the label's
        // line count and whether it was elided.
        let render = |width: f32, level: u8, text: &str| -> (egui::Rect, egui::Rect, usize, bool) {
            let ctx = egui::Context::default();
            crate::theme::install_fonts(&ctx);
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(900.0, 600.0));
            let mut panel_rect = egui::Rect::NOTHING;
            let mut heading_rect = egui::Rect::NOTHING;
            let output = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| {
                let result = egui::Panel::left("navigation_test")
                    .default_size(width)
                    .resizable(true)
                    .show(ui, |ui| egui::ScrollArea::vertical().show(ui, |ui| nav_heading(ui, level, text, true, None).1).inner);
                panel_rect = result.response.rect;
                heading_rect = result.inner.rect;
            });
            let (rows, elided) = output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) => Some((t.galley.rows.len(), t.galley.elided)),
                    _ => None,
                })
                .unwrap_or((0, false));
            output.drop_without_applying_deltas();
            (panel_rect, heading_rect, rows, elided)
        };
        for (width, level) in [(260.0, 0), (180.0, 5)] {
            let (_, one_line, _, _) = render(width, level, "Kilns");
            for text in &headings {
                let (panel_rect, heading_rect, rows, elided) = render(width, level, text);
                assert!(panel_rect.width() < width + 20.0, "long heading expanded the {width}px pane to {panel_rect:?}");
                assert!(heading_rect.max.x <= panel_rect.max.x, "heading escaped pane: {heading_rect:?} / {panel_rect:?}");
                // The heading wraps onto further lines instead of ending in an ellipsis (#3015).
                assert!(rows > 1, "long heading must wrap onto further lines at {width}px, got {rows}");
                assert!(!elided, "long heading must not end in an ellipsis at {width}px");
                // ... and its row grows with the text, where a short heading keeps one row.
                assert!(heading_rect.height() > one_line.height(), "a wrapped heading row is taller at {width}px: {heading_rect:?} vs {one_line:?}");
            }
        }
    }

    /// Word lists headings flush left, each level indented under its parent (#1199).
    #[test]
    fn headings_align_left_and_indent_by_level() {
        let text_left = |level: u8| {
            let ctx = egui::Context::default();
            crate::theme::install_fonts(&ctx);
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(900.0, 600.0));
            let mut panel_left = 0.0;
            let output = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| {
                let result = egui::Panel::left("navigation_test").default_size(260.0).show(ui, |ui| nav_heading(ui, level, "Kilns", false, None));
                panel_left = result.response.rect.min.x;
            });
            let x = output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == "Kilns" => Some(t.pos.x + t.galley.rect.min.x),
                    _ => None,
                })
                .unwrap();
            output.drop_without_applying_deltas();
            x - panel_left
        };
        let (top, second) = (text_left(0), text_left(1));
        assert!(top < 40.0, "a top-level heading starts at the pane's left edge, not centred: {top}px in");
        assert!((second - top - 14.0).abs() < 0.5, "a level-2 heading is indented 14px under its parent: {top} / {second}");
    }

    /// Collapsing a heading hides everything nested under it, and only that (#1997).
    #[test]
    fn collapsed_heading_hides_its_descendants_only() {
        // 1 / 1.1 / 1.1.1 / 1.2 / 1.2.1 / 2 / 2.1
        let levels = [0, 1, 2, 1, 2, 0, 1];
        let none = [false; 7];
        assert_eq!(visible_headings(&levels, &none), vec![true; 7]);
        let mut c = none;
        c[3] = true; // collapse 1.2
        assert_eq!(visible_headings(&levels, &c), vec![true, true, true, true, false, true, true]);
        c[3] = false;
        c[0] = true; // collapse 1
        assert_eq!(visible_headings(&levels, &c), vec![true, false, false, false, false, true, true]);
        // A collapsed child inside a collapsed parent stays hidden and does not reopen siblings.
        c[1] = true;
        assert_eq!(visible_headings(&levels, &c), vec![true, false, false, false, false, true, true]);
    }
}
