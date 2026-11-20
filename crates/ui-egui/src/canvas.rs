//! The document canvas: pages on a grey background, rendered into cached page textures (or
//! visible full-resolution tiles for exceptionally tall pages), with the caret, selection,
//! rulers and mouse editing drawn by egui on top.

use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

use egui::{Color32, Pos2, Rect, Sense, Stroke, TextureHandle, Ui, pos2, vec2};
use serde_json::{Value, json};
use wordcraft_doc::{PartKind, Pos, StoryRef};
use wordcraft_layout::display::CommentDisplay;
use wordcraft_layout::{DocLayout, Page, Placed};

use crate::WordApp;
use crate::theme::{Tokens, regular, semibold};

mod balloons;
mod column_ruler;
mod context_menu;
#[cfg(test)]
pub(crate) use context_menu::issue_heading;
mod cursor;
mod geometry;
mod immersive;
mod input;
mod links;
mod margins;
mod navigation;
mod pages;
mod reading;
mod rulers;
#[cfg(test)]
mod show_options_tests;
mod story;
mod style_area;

#[cfg(test)]
use balloons::balloon_text;
use balloons::{balloons, dashed, over_balloon};
pub use balloons::{deselect_balloon, select_balloon};
use context_menu::{context_menu, context_suggestions};
use cursor::{caret_color_at, preedit_cursor_chars};
pub(crate) use cursor::{caret_color_on, caret_contrast, paper_caret_color};
pub use cursor::{caret_screen, pos_from_screen};
pub(crate) use geometry::SEAM;
#[cfg(test)]
pub(crate) use geometry::WHITE_SPACE_PAD;
pub use geometry::{Geometry, geometry, markup_width, sync_fit_zoom};
#[cfg(test)]
use geometry::{collapse_white_space, columns_for, place_pages};
use geometry::{floating_comments, on_page_gap, on_visible_page, white_space_hidden};
#[cfg(test)]
use input::{EDGE_MARGIN, EDGE_MAX_DT, EDGE_SPEED_MAX};
use input::{UnitDrag, clamped_scroll, edge_scroll, mouse, wheel_hovered};
pub(crate) use input::{hold_document_selection, press_count};
pub(crate) use links::follow_link;
#[cfg(test)]
use links::{field_link, is_followable_link, is_generated_bookmark_link};
#[cfg(test)]
use margins::MIN_TEXT;
#[cfg(test)]
pub(crate) use margins::{MarginEdge, dragged_margin, margin_drag};
#[cfg(test)]
use navigation::top_page;
pub use navigation::{nearest_page, page_at, page_to_screen, window_edge};
use navigation::{on_screen, scrollbar_page_tip, viewed_page};
#[cfg(test)]
use pages::{DRAWING_GRID_MAX_LINES, DRAWING_GRID_MIN_PX};
pub(crate) use pages::{PageKeys, dark_page, page_doc, page_screen_scale, preview_sel, screen_render_options};
use pages::{
    crop_marks, drawing_grid, drawing_grid_from, drawing_grid_step, gridline_segments, page_image, page_key, page_render_options, page_shows,
    shown_layout, texel_aligned_rect, text_boundaries, view_key, visible_tiles,
};
pub(crate) use reading::turn_read_page;
#[cfg(test)]
use reading::{READ_NAV_BAR, RESIZE_SETTLE, place_read_pages};
use reading::{
    Settle, paper_layout, paper_scale, paper_width, read_wheel_turns, reading_anchor_page, reading_animation_step, reading_page_start, reading_size,
    reading_viewport, web_layout_width,
};
use rulers::rulers;
#[cfg(test)]
use rulers::{RULER_LABEL_PX, RULER_MAX_MARKS, RULER_SPARSEST, RulerMark, UNIT_TICK, ruler_d, ruler_density, ruler_marks, ruler_x};
pub use story::{EquationFrame, editing_header_footer, in_text_box};
use story::{dims_body, equation_frame};
pub(crate) use story::{part_kind, text_box_host};

/// Points on screen per document point at 100% (96 px per inch, like a word processor).
pub const PX_PER_PT: f32 = 96.0 / 72.0;
const GAP: f32 = 18.0;
/// Width reserved for the vertical scrollbar beside the canvas.
const SCROLLBAR: f32 = 14.0;
const RULER: f32 = 22.0;
/// Maximum device-pixel height of a tile on very tall Web/Draft pages.
const TILE_HEIGHT_PX: usize = 1024;
/// Page textures are kept for pages within this many viewport heights of the view; farther ones
/// are rendered again when they come back.
const TEXTURE_KEEP_SCREENS: f32 = 3.0;

/// The document's scroll bars (#5746): solid, so they show wherever the pointer is (egui's
/// floating ones are invisible until the pointer nears them), and with their margin exactly as
/// wide as the [`SCROLLBAR`] room the pages leave, so they neither cover nor move the pages.
fn canvas_scroll_style() -> egui::style::ScrollStyle {
    let solid = egui::style::ScrollStyle::solid();
    egui::style::ScrollStyle { bar_width: SCROLLBAR - solid.bar_inner_margin - solid.bar_outer_margin, ..solid }
}

/// The document's scroll bar thumb (#5746): egui paints a solid bar's track in
/// `extreme_bg_color` and its thumb in the widget fills, which our palette sets alike (`input`), so
/// the thumb would vanish into its track. Grey at rest, darker (lighter in the dark theme) under
/// the pointer and while dragged. Only the scroll area's own visuals: the pages' contents keep theirs.
fn canvas_scroll_thumb(visuals: &mut egui::Visuals, t: &Tokens) {
    visuals.widgets.inactive.bg_fill = t.border_strong;
    visuals.widgets.hovered.bg_fill = t.input_border;
    visuals.widgets.active.bg_fill = t.text_dim;
}

/// A list level picked by clicking its number or bullet (#4282): the list, the level, and the
/// caret position it was picked at — the caret moving elsewhere lets it go.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ListLevel {
    pub num: u32,
    pub level: u8,
    pub at: Pos,
}

/// A drag that started on a list number or bullet (#4282): the picked level and where the
/// pointer went down, so moving it changes the level's indents directly on the page, as in Word.
#[derive(Clone, Debug)]
pub(crate) struct LabelDrag {
    pub(crate) level: ListLevel,
    pub(crate) start_x: f32,
    pub(crate) start_aligned: f32,
    pub(crate) start_indent: f32,
    /// The paragraph reads right-to-left: a rightward pointer move means a smaller indent.
    pub(crate) rtl: bool,
    /// The last position sent to `list.indents`, so a stationary pointer does not repeat it.
    pub(crate) last_aligned: f32,
    pub(crate) last_indent: f32,
    pub(crate) moved: bool,
}

pub struct CanvasState {
    /// Page rasters: (key, what the page showed, texture). The key ([`page_key`]) includes the
    /// raster scale; what the page showed ([`page_shows`]) doesn't, so a zoom can tell whether
    /// a raster may stand in for the page at another size.
    textures: HashMap<usize, (u64, u64, TextureHandle)>,
    /// Visible full-resolution tiles of pages too tall for one GPU texture.
    tiles: HashMap<(usize, usize), (u64, TextureHandle)>,
    /// Page content fingerprints of the current layout, for the texture cache (#811).
    pub(crate) page_keys: PageKeys,
    /// Whether the document has tracked formatting changes, moves and deletions, by document
    /// revision: finding out walks every paragraph, too slow for every frame (#811).
    markup_facts: std::cell::Cell<Option<((u64, u64), [bool; 3])>>,
    pub scroll_to_caret: bool,
    /// The turned text box being edited this frame (the caret's story), drawn straight on screen
    /// and hit as drawn (see [`wordcraft_layout::display::DisplayOptions::straight_text_box`]).
    pub(crate) straight_box: Option<u32>,
    /// Set while a command runs for a mouse drag on a table: the pointer is already
    /// on the target, so the view stays put instead of following the caret (#1738).
    pub keep_view: bool,
    /// A heading navigation click aligns its page against the navigation pane, not just visible.
    pub(crate) nav_to_caret: bool,
    /// Touchpad travel not yet converted to an entire reading-column turn.
    read_wheel_accum: f32,
    /// Last actual viewport seen during a resize, distinct from the committed reading page size.
    read_viewport: Settle,
    /// The same for Web Layout's window-wide text width (#1876).
    web_viewport: Settle,
    /// Reading controls (as opposed to window resizes) must reflow without debounce.
    pub(crate) read_force_reflow: bool,
    /// First text position on the column currently leading the reading viewport, captured from
    /// last frame's layout. Survives changing page sizes, even when the caret stays elsewhere.
    pub(crate) read_first_visible: Option<Pos>,
    /// Width in points of one reading page (a column, or Paper Layout's widest page) as last
    /// drawn: a page turn moves by this plus the gap.
    pub(crate) read_page_w: f32,
    /// An animated column-turn destination; intermediate offsets are allowed during the motion.
    read_target_page: Option<usize>,
    pub caret_visible_since: f64,
    /// The caret's colour and the fingerprint of where it was worked out ([`caret_color_at`]).
    caret_bg: Option<(u64, Color32)>,
    dragging: bool,
    /// Alt+drag: where the column (block) selection started (page, x, y) and its last end.
    column_drag: Option<((usize, f32, f32), (usize, f32, f32))>,
    /// The last primary press on the page (time, screen point, clicks in a row), to count
    /// double- and triple-presses as they go down (egui reports them on release).
    pub(crate) last_press: Option<(f64, Pos2, u8)>,
    /// With Use Ctrl+Click to follow hyperlink off: the link a plain press landed on, followed
    /// when the button comes up without a drag.
    link_press: Option<String>,
    /// The first press of the current run of presses moved header/footer editing into another
    /// header/footer; the double-click it starts doesn't select a word there.
    hf_press_switched: bool,
    /// A drag after a double-click, triple-click or Ctrl/⌘+click: the unit it extends by, the
    /// unit first selected, and the last position the pointer hit.
    unit_drag: Option<UnitDrag>,
    /// A plain single-click drag: where the press put the caret and the last position the
    /// pointer hit (character-precise), for automatic word and smart paragraph selection.
    plain_drag: Option<(Pos, Pos)>,
    /// The list level clicked on its number or bullet (#4282): a ruler drag then moves the whole
    /// level (`list.indents`) instead of the caret paragraph's indents.
    pub(crate) list_level: Option<ListLevel>,
    /// A drag that started on a number or bullet: it moves the picked level's indents directly.
    pub(super) label_drag: Option<LabelDrag>,
    pub last_highlight: String,
    pub last_font_color: String,
    pub last_shading: String,
    pub open_url: Option<String>,
    /// Screen rects of pages last frame (for the control channel: page ↔ screen coordinates).
    pub page_rects: Vec<Rect>,
    /// While the vertical scrollbar is dragged: the page at the top of the window (0-based),
    /// which a tip beside the pointer names (#2551).
    pub scrollbar_page: Option<usize>,
    /// The page being looked at (0-based), for the status bar (#3880): the caret's page while the
    /// caret is on screen, else the page at the top of the window. None until the canvas is drawn,
    /// and in Read Mode.
    pub viewed_page: Option<usize>,
    /// Whether the caret's line was inside the window when the canvas was last drawn (true until
    /// then, and in Read Mode), for Use smart cursoring.
    pub caret_in_view: bool,
    /// Effective scale (screen points per document point).
    pub scale: f32,
    /// Whether this frame's pages were drawn hinted ([`hint_pages`]).
    pub(crate) pages_hinted: bool,
    /// Page rasters rendered so far (whole pages, not tiles), for tests.
    pub(crate) rasters: u64,
    pub canvas_rect: Option<Rect>,
    pub focused: bool,
    /// The page's widget id and the pass that last drew it, so a click elsewhere can hand the
    /// keyboard straight back to it (`WordApp::refocus_after_chrome_click`).
    pub(crate) widget_id: Option<(egui::Id, u64)>,
    pub render_ms: f64,
    pub ime_preedit: String,
    /// The chars of `ime_preedit` the input method marks as its cursor or selection, as it reports
    /// them (unchecked).
    pub(crate) ime_preedit_range: Option<std::ops::Range<usize>>,
    /// Document faces added to the interface fonts so the input method's composition (#565) and a
    /// file name in the window caption can be drawn.
    pub(crate) ime_faces: Vec<std::sync::Arc<wordcraft_fonts::FontFace>>,
    /// The document face this window's composition is drawn in, as the fonts were last installed
    /// (its [`crate::theme::composition_family`]).
    pub(crate) ime_face: Option<wordcraft_fonts::FaceRef>,
    pub want_focus: bool,
    pub context_issue: Option<serde_json::Value>,
    pub context_synonyms: Option<serde_json::Value>,
    /// The right-click context menu is open (the mini toolbar stands down while it is).
    pub context_menu_open: bool,
    /// Shift+F10 (or `ui.contextMenu`) asked for the context menu at the caret (#821).
    pub context_menu_from_keys: bool,
    /// Where the context menu stands: the right-click point, or below the caret.
    pub context_menu_at: Option<Pos2>,
    /// Where the shape's Style/Fill/Outline bar stands (`shape_bar`), while it is up.
    pub shape_bar: Option<Rect>,
    /// One of the shape bar's drop-downs was open last frame (the bar stays while it is).
    pub(crate) shape_bar_popup: bool,
    /// The frame drawn around the equation being edited, on screen (its options strip opens the
    /// equation's menu).
    pub eq_options: Option<EquationFrame>,
    /// Screen rect of the selection's first line, for the floating mini toolbar.
    pub mini_anchor: Option<Rect>,
    /// The selection the mini toolbar was put away for by a click outside the document (the
    /// ribbon, a pane, the status bar); it comes back when the selection changes.
    pub mini_dismissed: Option<wordcraft_engine::Selection>,
    /// A picture, shape or text box being dragged by its frame.
    pub(crate) obj_drag: Option<crate::objects::ObjectDrag>,
    /// Crop mode (Picture Format › Crop) is on for the picture here (`crop`).
    pub(crate) crop: Option<wordcraft_doc::Pos>,
    /// A crop handle being dragged.
    pub(crate) crop_drag: Option<crate::crop::CropDrag>,
    /// An ink stroke being drawn with a pen (Draw tab).
    pub(crate) ink: Option<crate::ink::InkDrag>,
    /// The eraser is down: whether it has erased anything in this drag yet.
    pub(crate) erasing: Option<bool>,
    /// The lasso being drawn or dragged, and Ink Replay (Draw tab).
    pub(crate) ink_ui: crate::ink::InkUi,
    /// Wheel/touchpad scrolling (smooth notches, touchpad momentum).
    pub(crate) wheel: crate::scroll::CanvasScroll,
    /// Middle-click scrolling (#1065).
    pub(crate) auto_scroll: crate::autoscroll::AutoScroll,
    /// The scroll offset and its maximum at the end of last frame.
    pub(crate) scroll_offset: egui::Vec2,
    pub(crate) scroll_max: egui::Vec2,
    /// Explicit scroll position to apply on the next frame (reading navigation buttons/keys, a
    /// window moving into another viewport).
    pub(crate) scroll_request: Option<egui::Vec2>,
    /// Vertical scrolling this window did since its last frame, for the window it scrolls with
    /// (View › Window › Synchronous Scrolling).
    pub(crate) sync_scroll_out: f32,
    /// This frame's scroll mirrors the other window's: it isn't passed back (no ping-pong).
    pub(crate) sync_scroll_mirrored: bool,
    /// View › Window › Split: the second pane's scroll and which pane is active (#3254).
    pub(crate) split: crate::split_view::SplitPanes,
    /// The viewport (the content's visible rect on screen) at the end of last frame; the
    /// drag-select edge auto-scroll decides this frame's scroll from it (#688).
    pub(crate) viewport: Option<egui::Rect>,
    /// Synchronous Scrolling (#322): document points the partner window scrolled, still to apply…
    pub(crate) sync_in: f32,
    /// …and this window's own scrolling since the last frame, for the partner.
    pub(crate) sync_out: f32,
    /// Pages per row last frame; when it changes the caret's page is scrolled back into view.
    pub cols: usize,
    /// The comment whose balloon is selected (its text is editable in place, like Word's).
    pub balloon: Option<u32>,
    /// Give the selected balloon's text field keyboard focus on its next frame.
    pub(crate) balloon_focus: bool,
    /// The selected balloon shows a reply field.
    pub(crate) balloon_reply: bool,
    /// The selected balloon's height last frame (screen points), for its click area.
    balloon_h: f32,
    /// Screen rects of the comment balloons last frame (for the control channel and tests).
    pub balloon_rects: Vec<(u32, Rect)>,
    /// A paste event arrived since the last Mod+V release (see `keys::canvas_events`).
    pub(crate) pasted: bool,
    /// A V (or Paste key) press reached the canvas since its last release. egui-winit keeps Mod+V
    /// presses, so a release without one was Mod+V even when Mod went up first.
    pub(crate) v_pressed: bool,
    /// The modifiers last held with Mod, for a Mod+V whose Mod is released before V.
    pub(crate) paste_mods: Option<egui::Modifiers>,
    /// The modifiers a paste event is read with: those of Mod+V's press or a Mod change, until an
    /// unrelated key, a pointer press or a focus change. (`paste_mods` also serves the release path.)
    pub(crate) paste_event_mods: Option<egui::Modifiers>,
    /// On the web, Mod+Shift+V pasted formatting from its key press: the browser's paste event
    /// that follows is the same keystroke and pastes nothing (#5616). Any other key press clears it.
    pub(crate) ignore_next_paste: bool,
    /// When `ignore_next_paste` was set (input time, seconds): the browser's paired paste comes
    /// with the key, so the wait ends after `PASTE_WAIT` and a later paste isn't dropped.
    pub(crate) paste_wait_since: Option<f64>,
    /// The platform sends a paste event after Mod+Shift+V's key (a browser does; a desktop shell
    /// doesn't). Only then does the key leave a paste event to ignore or to let paste text.
    pub(crate) paste_event_follows_chord: bool,
    /// Draw Table or Eraser is on (`table_pen`): presses draw instead of moving the caret.
    pub table_tool: Option<crate::table_pen::TableTool>,
    /// The Draw Table stroke (or eraser press) in progress.
    pub(crate) table_stroke: Option<crate::table_pen::PenStroke>,
    /// A table border or the table's resize handle being dragged (`table_resize`).
    pub(crate) table_resize: Option<crate::table_resize::ResizeDrag>,
    /// The last key ran an Alt shortcut: the text its key sends (it may arrive a frame later)
    /// isn't typed. The next key press clears it.
    pub(crate) swallow_text: bool,
    /// An input method's `DeleteSurrounding` just erased text with this formatting: the text it
    /// sends next replaces it, keeps the formatting and joins the same undo step
    /// (`keys::delete_surrounding`, #1480).
    pub(crate) ime_join_text: Option<wordcraft_doc::props::CharProps>,
    /// An automatic change (AutoCorrect, AutoFormat) altered the text around the caret: the
    /// input method is asked to start afresh (#1480).
    pub(crate) ime_reset: bool,
    /// A replacement or an unsupported IME mutation means the next observation must interrupt
    /// the live composition, whatever the surrounding text looks like. Unlike [`Self::ime_reset`]
    /// this is not limited to the web text agent.
    pub(crate) ime_interrupt_now: bool,
    /// A nonempty preedit lost its body/equation target. The next canvas event batch must
    /// reject that old composition's queued replacement before dispatching any mutation.
    pub(crate) ime_interrupted_preedit: bool,
    /// The last bounded surrounding window and the `(revision, cursor, anchor)` it was built
    /// from. An idle pass reuses it instead of walking a long paragraph again.
    pub(crate) ime_window_cache: Option<(u64, wordcraft_doc::Pos, wordcraft_doc::Pos, Option<wordcraft_doc::ime_text::ImeWindow>)>,
    /// Per-viewport IME owner, generation and change-cause state.
    pub(crate) ime_tracker: egui::ImeContextTracker,
    /// The viewport whose IME state [`Self::ime_tracker`] holds, so closing one releases it.
    pub(crate) ime_viewport: Option<egui::ViewportId>,
    /// Alt+numpad entry in progress: the digits typed while Alt is held (#961).
    pub(crate) alt_code: String,
    /// The character an Alt code just typed: if the platform also sends its own composed
    /// character as text on the Alt release (Windows does), it isn't typed twice.
    pub(crate) alt_code_echo: Option<crate::keys::AltCodeEcho>,
    /// Alt+numpad entry in the focused text box, while the page doesn't have the keyboard (#4403).
    pub(crate) field_alt_code: crate::keys::FieldAltCode,
    /// Create Link is waiting for a click on the text box to link to: the linking box's object.
    pub(crate) link_from: Option<wordcraft_doc::Pos>,
    /// What screen readers were last told about the document (#488).
    pub(crate) a11y: crate::a11y::A11yCache,
    /// A press on a table's selection area or move handle, held (`table_mouse`).
    pub(crate) table_drag: Option<crate::table_mouse::TableDrag>,
    /// The kind of tab stop a click on the ruler sets (the selector in the rulers' corner).
    pub tab_kind: wordcraft_doc::props::TabAlign,
    /// A tab stop being placed or dragged on the ruler (`ruler_tabs`).
    pub(crate) tab_drag: Option<crate::ruler_tabs::TabDrag>,
    /// Whether the I-beam over the page is drawn rather than the system's (`ibeam`).
    pub(crate) drawn_ibeam: bool,
    /// The rows and columns hovered in Insert › Table's grid this frame: the page shows that
    /// table where it would go (#3931). Set by the grid each frame, taken by [`show`].
    pub(crate) table_preview: Option<(usize, usize)>,
    /// A command (id, params) the page shows run on the selection, without running it: the
    /// formatting button the floating mini toolbar is hovered over. Set each frame, taken by [`show`].
    pub(crate) command_preview: Option<(String, serde_json::Value)>,
    /// The command preview the page last drew, so the bar repaints only when its hover changes.
    pub(crate) command_previewed: Option<(String, serde_json::Value)>,
    /// The scroll offset held while a command preview is shown, so the page does not move as
    /// the previewed text reflows.
    pub(crate) preview_scroll: Option<egui::Vec2>,
    /// The last previewed table's layout, the copy of the document it was laid out from and the
    /// copy's selection, with
    /// what it was laid out for (command, params, document id, revision, selection, and the
    /// document's own layout, which a view change replaces), so a still pointer doesn't lay the
    /// document out every frame. Set only while the page shows the preview.
    table_preview_layout: Option<(TablePreviewKey, wordcraft_doc::Document, wordcraft_engine::Selection, std::sync::Arc<DocLayout>)>,
}

type TablePreviewKey = ((String, serde_json::Value, u64, u64, wordcraft_engine::Selection), std::sync::Arc<DocLayout>);

impl CanvasState {
    /// Another document is shown in the window: everything about the page that was shown (drags,
    /// menus, the input method's composition, a scroll in progress, rendered pages…) starts
    /// afresh. What belongs to the window or the user stays: the colours last applied, the
    /// ruler's tab kind, the faces added for interface text, the page area's size. The scroll
    /// position comes back by itself, as the page's scroll area keeps one per document in egui's
    /// memory. `seen`: the document was shown before, so the view stays where it was rather than
    /// going to the caret.
    pub(crate) fn show_other_document(&mut self, seen: bool) {
        let old = std::mem::take(self);
        let ime_reset = !old.ime_preedit.is_empty() || old.ime_preedit_range.is_some();
        *self = CanvasState {
            last_highlight: old.last_highlight,
            last_font_color: old.last_font_color,
            last_shading: old.last_shading,
            ime_faces: old.ime_faces,
            tab_kind: old.tab_kind,
            scale: old.scale,
            canvas_rect: old.canvas_rect,
            read_viewport: old.read_viewport,
            web_viewport: old.web_viewport,
            scroll_to_caret: !seen,
            ime_reset,
            ..CanvasState::default()
        };
    }

    /// Stop a text-selection drag when the pointer gesture becomes an object drag.
    pub(crate) fn cancel_text_drag(&mut self) {
        self.dragging = false;
        self.column_drag = None;
        self.unit_drag = None;
        self.plain_drag = None;
    }

    /// The object a drag has taken off its page: which page, and which object. `None` unless an
    /// object is being **moved** (resizing and turning show the object itself where it is).
    ///
    /// A dragged object's page is not laid out again while it is dragged (that would relayout the
    /// whole document every frame), so the page's raster still shows it where it was — the user
    /// sees it twice: once in place, once under the pointer. Rendering the page without that one
    /// object fixes it (see [`wordcraft_layout::display::DisplayOptions::hide_object`]); erasing
    /// the page would make the other objects blink.
    fn dragged_off_page(&self) -> Option<(usize, Pos)> {
        crate::objects::dragged_off_page(self.obj_drag.as_ref())
    }

    /// How many pages have a cached rendering.
    #[cfg(test)]
    pub(crate) fn texture_count(&self) -> usize {
        self.textures.len() + self.tiles.len()
    }
}

impl Default for CanvasState {
    /// Creates empty canvas state: texture and tile caches, page keys, settle and scroll flags, caret
    /// visibility, and inactive drag and column-selection state.
    fn default() -> Self {
        CanvasState {
            textures: HashMap::new(),
            tiles: HashMap::new(),
            page_keys: PageKeys::default(),
            markup_facts: std::cell::Cell::new(None),
            scroll_to_caret: true,
            straight_box: None,
            keep_view: false,
            nav_to_caret: false,
            read_wheel_accum: 0.0,
            read_viewport: Settle::default(),
            web_viewport: Settle::default(),
            read_force_reflow: false,
            read_first_visible: None,
            read_page_w: 0.0,
            read_target_page: None,
            caret_visible_since: 0.0,
            caret_bg: None,
            dragging: false,
            column_drag: None,
            last_press: None,
            link_press: None,
            hf_press_switched: false,
            unit_drag: None,
            plain_drag: None,
            list_level: None,
            label_drag: None,
            last_highlight: "yellow".into(),
            last_font_color: "C00000".into(),
            last_shading: "FFF2CC".into(),
            open_url: None,
            page_rects: Vec::new(),
            scrollbar_page: None,
            viewed_page: None,
            caret_in_view: true,
            scale: PX_PER_PT,
            pages_hinted: screen_render_options().hinting,
            rasters: 0,
            canvas_rect: None,
            focused: false,
            widget_id: None,
            render_ms: 0.0,
            ime_preedit: String::new(),
            ime_preedit_range: None,
            ime_faces: Vec::new(),
            ime_face: None,
            want_focus: true,
            context_issue: None,
            context_synonyms: None,
            obj_drag: None,
            crop: None,
            crop_drag: None,
            ink: None,
            erasing: None,
            ink_ui: Default::default(),
            context_menu_open: false,
            context_menu_from_keys: false,
            context_menu_at: None,
            shape_bar: None,
            shape_bar_popup: false,
            eq_options: None,
            mini_anchor: None,
            mini_dismissed: None,
            pasted: false,
            v_pressed: false,
            paste_mods: None,
            paste_event_mods: None,
            ignore_next_paste: false,
            paste_wait_since: None,
            paste_event_follows_chord: cfg!(target_arch = "wasm32"),
            swallow_text: false,
            ime_join_text: None,
            ime_reset: false,
            ime_interrupt_now: false,
            ime_interrupted_preedit: false,
            ime_window_cache: None,
            ime_tracker: egui::ImeContextTracker::new(),
            ime_viewport: None,
            alt_code: String::new(),
            alt_code_echo: None,
            field_alt_code: Default::default(),
            wheel: Default::default(),
            auto_scroll: Default::default(),
            scroll_offset: egui::Vec2::ZERO,
            scroll_max: egui::Vec2::ZERO,
            scroll_request: None,
            sync_scroll_out: 0.0,
            sync_scroll_mirrored: false,
            split: Default::default(),
            viewport: None,
            sync_in: 0.0,
            sync_out: 0.0,
            cols: 1,
            balloon: None,
            balloon_focus: false,
            balloon_reply: false,
            balloon_h: 0.0,
            balloon_rects: Vec::new(),
            table_tool: None,
            table_stroke: None,
            table_resize: None,
            link_from: None,
            a11y: Default::default(),
            table_drag: None,
            tab_kind: Default::default(),
            tab_drag: None,
            drawn_ibeam: crate::ibeam::DRAWN,
            table_preview: None,
            command_preview: None,
            command_previewed: None,
            preview_scroll: None,
            table_preview_layout: None,
        }
    }
}

<<<<<<< ours
/// Update the deferred viewport sizes and return the text anchor to restore after reflow.
fn update_viewport(app: &mut WordApp, ui: &Ui, full: Rect, now: f64) -> Option<Pos> {
=======
/// See [`CanvasState::unit_drag`].
struct UnitDrag {
    unit: &'static str,
    /// Clicks in a row that made it (2 or 3; 1 for Ctrl/⌘+click).
    clicks: u8,
    start: Pos,
    end: Pos,
    last: Pos,
}

/// Clicks in a row for a press at `at` (time `now`) after `last`: within the double-click
/// delay and distance it counts up to 3 (a triple-click), otherwise it starts again at 1.
fn press_count(last: Option<(f64, Pos2, u8)>, now: f64, at: Pos2, delay: f64, dist: f32) -> u8 {
    match last {
        Some((t, p, n)) if now - t >= 0.0 && now - t < delay && p.distance(at) <= dist => n.saturating_add(1).min(3),
        _ => 1,
    }
}

impl CanvasState {
    /// True while a mouse drag-select is in progress (the mini toolbar waits for mouse-up).
    pub fn drag_selecting(&self) -> bool {
        self.dragging
    }
}

/// Page positions in content space (points), for the current zoom.
pub struct Geometry {
    pub rects: Vec<Rect>,
    pub size: egui::Vec2,
    pub scale: f32,
    /// Pages per row.
    pub cols: usize,
    /// Per page, the vertical range (pixels from the page rect's top) that is on screen. The
    /// whole page, except with Hide White Space, which cuts the margins between pages.
    pub bands: Vec<(f32, f32)>,
}

/// Room kept above the first line and below the last line of a page when white space is hidden (points).
const WHITE_SPACE_PAD: f32 = 6.0;
/// The line drawn between two pages when white space is hidden (pixels).
const SEAM: f32 = 1.0;

/// Hide White Space: stack single-column pages (`rects`, full pages) so that only each page's
/// text area (`bodies`: top and bottom of the body in points, plus a little room) shows, with a
/// [`SEAM`] between pages. The first page keeps its top and the last its bottom. Rects keep the
/// full page size, so page coordinates still map as `(p - rect.min) / scale`; neighbouring rects
/// overlap in the hidden margins. Returns the moved rects, the visible band of each, and the
/// content height.
fn collapse_white_space(rects: &[Rect], bodies: &[(f32, f32)], scale: f32, avail_h: f32) -> (Vec<Rect>, Vec<(f32, f32)>, f32) {
    let n = rects.len();
    let scale = if scale.is_finite() { scale.clamp(0.01, 10.0) } else { PX_PER_PT };
    let avail_h = if avail_h.is_finite() { avail_h } else { 0.0 };
    let mut out = Vec::with_capacity(n);
    let mut bands = Vec::with_capacity(n);
    let Some(first) = rects.first() else { return (out, bands, avail_h) };
    let mut cursor = first.min.y;
    for (i, r) in rects.iter().enumerate() {
        let h = if r.height().is_finite() { r.height().max(0.0) } else { 0.0 };
        let (bt, bb) = bodies.get(i).copied().unwrap_or((0.0, h));
        let fin = |v: f32, d: f32| if v.is_finite() { v } else { d };
        let top = if i == 0 { 0.0 } else { (fin(bt, 0.0) * scale - WHITE_SPACE_PAD * scale).clamp(0.0, h) };
        let bot = if i + 1 == n { h } else { (fin(bb, 0.0) * scale + WHITE_SPACE_PAD * scale).clamp(top, h) };
        let y = cursor - top;
        out.push(Rect::from_min_size(pos2(r.min.x, y), r.size()));
        bands.push((top, bot));
        cursor = y + bot + SEAM;
    }
    (out, bands, (cursor - SEAM + GAP).max(avail_h))
}

/// True when any page is cut to a band (white space is hidden).
fn white_space_hidden(rects: &[Rect], bands: &[(f32, f32)]) -> bool {
    rects.iter().zip(bands).any(|(r, b)| b.0 > 0.5 || b.1 < r.height() - 0.5)
}

/// True when a double-click at `p` is on the space between two pages (or on the seam when white
/// space is hidden): Word's way to toggle Hide White Space.
fn on_page_gap(rects: &[Rect], bands: &[(f32, f32)], p: Pos2) -> bool {
    let hidden = white_space_hidden(rects, bands);
    rects.windows(2).enumerate().any(|(i, w)| {
        let (a, b) = (w[0], w[1]);
        let in_x = p.x >= a.min.x.min(b.min.x) && p.x <= a.max.x.max(b.max.x);
        let (y0, y1) = match bands.get(i) {
            Some(&(_, bot)) if hidden => (a.min.y + bot - 3.0, a.min.y + bot + SEAM + 3.0),
            _ => (a.max.y, b.min.y),
        };
        in_x && p.y >= y0 && p.y <= y1
    })
}

/// Width of the card that floats beside a page when comments show only for the selected text (points).
const FLOAT_WIDTH: f32 = 216.0;

/// Comments show as a floating card rather than in a margin column (#1055): the option is on,
/// balloons are shown at all, and no other markup needs the column.
fn floating_comments(app: &WordApp) -> bool {
    let s = &app.session;
    let m = &s.prefs.markup;
    s.balloons_shown() && m.comments && m.comment_display == CommentDisplay::Selected && !s.doc.comments.is_empty() && markup_width(app) <= 0.0
}

/// The comment shown when only the selected one is: the clicked balloon, else the comment whose
/// range holds the caret.
fn shown_comment(app: &WordApp) -> Option<u32> {
    app.canvas.balloon.or_else(|| wordcraft_engine::cmd::review::comment_range_at_caret(&app.session))
}

/// Width of the markup area beside each page for comment and revision balloons (points), or 0.
pub fn markup_width(app: &WordApp) -> f32 {
    // Word shows comments either in balloons (contextual) or in the Comments pane (list); Track
    // Changes Options can put every revision inline (`Session::balloons_shown`).
    let s = &app.session;
    if !s.balloons_shown() {
        return 0.0;
    }
    let m = &s.prefs.markup;
    let comments = m.comments && !s.doc.comments.is_empty() && m.comment_display == CommentDisplay::Margin;
    let [has_formats, has_moves, has_deletions] = match app.canvas.markup_facts.get() {
        Some((rev, facts)) if rev == (s.document_id(), s.rev()) => facts,
        _ => {
            use wordcraft_engine::cmd::{moves, review};
            let facts = [review::has_format_changes(&s.doc), moves::has_moves(&s.doc), review::has_deletions(&s.doc)];
            app.canvas.markup_facts.set(Some(((s.document_id(), s.rev()), facts)));
            facts
        }
    };
    let formats = m.formatting && has_formats;
    let moves = m.insertions_deletions && has_moves;
    let deletions = s.revisions_in_balloons() && has_deletions;
    if s.balloons_shown() && (comments || formats || moves || deletions) { 216.0 } else { 0.0 }
}

/// A page dimension (points) safe to lay out: finite, at least 1 pt, at most `cap`.
fn sane_dim(v: f32, cap: f32) -> f32 {
    if v.is_finite() { v.clamp(1.0, cap) } else { 72.0 }
}

/// How many pages fit side by side: as many slots of `slot_px` (a page plus its markup area, on
/// screen) as the width holds with a gap around each, like Word's Print Layout when zoomed out.
/// At least `min_cols`, never more than `pages` (or 1 when `auto` is off and `min_cols` is 1).
fn columns_for(avail_w: f32, slot_px: f32, pages: usize, min_cols: usize, auto: bool) -> usize {
    let fit = if auto && avail_w.is_finite() && slot_px.is_finite() && slot_px > 0.0 {
        // Saturating float → int cast; bounded by the page count below.
        ((avail_w - GAP) / (slot_px + GAP)).floor().max(1.0) as usize
    } else {
        1
    };
    fit.max(min_cols).min(pages.max(1)).max(1)
}

/// Place pages (sizes in points) in rows of `cols`, left to right then top to bottom, each in a slot
/// as wide as the widest page plus `markup` and centred in `avail_w`. Returns the screen-space rects
/// (relative to the content's top-left) and the content size.
fn place_pages(sizes: &[(f32, f32)], markup: f32, scale: f32, cols: usize, avail: egui::Vec2) -> (Vec<Rect>, egui::Vec2) {
    let cols = cols.max(1);
    let scale = if scale.is_finite() { scale.clamp(0.01, 10.0) } else { PX_PER_PT };
    let markup = if markup.is_finite() { markup.clamp(0.0, 10_000.0) } else { 0.0 };
    let avail = vec2(if avail.x.is_finite() { avail.x.max(0.0) } else { 0.0 }, if avail.y.is_finite() { avail.y.max(0.0) } else { 0.0 });
    let maxw = sizes.iter().map(|&(w, _)| sane_dim(w, 1e5)).fold(0.0f32, f32::max).max(72.0) + markup;
    let slot = maxw * scale;
    let row_w = cols as f32 * slot + (cols as f32 - 1.0) * GAP;
    let content_w = (row_w + 2.0 * GAP).max(avail.x);
    let mut rects = Vec::with_capacity(sizes.len());
    let mut y = GAP;
    for row in sizes.chunks(cols) {
        let mut x = (content_w - row_w) / 2.0;
        let mut h = 0.0f32;
        for &(w, ph) in row {
            let (w, ph) = (sane_dim(w, 1e5), sane_dim(ph, 1e6));
            // Pages narrower than the widest keep their markup area beside them.
            let px = x + (maxw - markup - w).max(0.0) * scale / 2.0;
            rects.push(Rect::from_min_size(pos2(px, y), vec2(w * scale, ph * scale)));
            h = h.max(ph * scale);
            x += slot + GAP;
        }
        y += h + GAP;
    }
    (rects, vec2(content_w, y.max(avail.y)))
}

/// Full pagination is expensive. During a resize keep the already laid-out pages and reflow
/// once the viewport has been stable this long (seconds).
const RESIZE_SETTLE: f64 = 0.16;

/// A layout size that follows the window (Read Mode's columns, Web Layout's width): the last
/// viewport seen and when it last changed, so a window drag reflows once it settles, not per frame.
#[derive(Clone, Copy, Debug, Default)]
struct Settle {
    viewport: Option<egui::Vec2>,
    resized_at: f64,
}

impl Settle {
    /// Whether nothing has been seen since the view was entered (or [`Settle::leave`]).
    fn entering(&self) -> bool {
        self.viewport.is_none()
    }

    /// Notes this frame's viewport `size` at time `now`. Returns whether a layout size that
    /// `changed` should be applied now: at once when entering or `forced`, otherwise only after
    /// the viewport has held still for [`RESIZE_SETTLE`].
    fn apply(&mut self, size: egui::Vec2, now: f64, changed: bool, forced: bool) -> bool {
        let entering = self.entering();
        if self.viewport.is_none_or(|v| (v - size).length_sq() > 0.5) {
            self.viewport = Some(size);
            self.resized_at = now;
        }
        changed && (entering || forced || now - self.resized_at >= RESIZE_SETTLE)
    }

    fn leave(&mut self) {
        self.viewport = None;
    }
}

/// Web Layout's text width in points for a work area `avail_px` wide at `scale`: the whole width,
/// clamped to what the layout accepts so a tiny or huge window never gives zero or a giant page.
fn web_layout_width(avail_px: f32, scale: f32) -> f32 {
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { PX_PER_PT };
    let w = avail_px / scale;
    if w.is_finite() { w.clamp(144.0, 20_000.0) } else { 800.0 }
}

/// Reading columns use readable text at the user's chosen zoom. The window holds roughly 3–5
/// narrow, full-height columns, and a resize reflows the text, not just the paper scale.
fn reading_size(avail: egui::Vec2, scale: f32, requested: Option<f32>) -> (f32, f32) {
    let width = if avail.x.is_finite() { avail.x.max(0.0) } else { 0.0 };
    let height = if avail.y.is_finite() { avail.y.max(0.0) } else { 0.0 };
    let px = if let Some(pt) = requested.filter(|v| v.is_finite()) {
        // Keep a selected full-page column usable on a narrow window, not clipped offscreen.
        (pt.clamp(144.0, 612.0) * scale).min((width - 2.0 * GAP).max(144.0))
    } else {
        let count = (width / 295.0).round().clamp(1.0, 5.0);
        ((width - (count + 1.0) * GAP) / count).max(192.0)
    };
    // The columns end above the page-turn bar, which used to cover their last lines (#1772).
    (px / scale, (height - GAP - READ_NAV_BAR).max(192.0) / scale)
}

/// Height kept free under Read Mode's columns for the page-turn bar at the bottom right.
const READ_NAV_BAR: f32 = 44.0;

/// The part of the canvas Read Mode scrolls in: as many whole columns as fit, centred. A chosen
/// column width (or a resize) otherwise left the last column cut off at the right edge (#1772).
/// `scale` is pixels per point: the column width is only re-laid out when it moves by more than
/// half a point, so each column may overrun by that much before one is dropped.
fn reading_viewport(full: Rect, column_px: f32, scale: f32) -> Rect {
    if !column_px.is_finite() || column_px <= 0.0 || !full.width().is_finite() {
        return full;
    }
    let step = column_px + GAP;
    let slack = if scale.is_finite() { (0.5 * scale).clamp(0.0, 4.0) } else { 0.0 };
    // A hair of tolerance too: columns sized to fill the canvas exactly come back from points
    // as 2.9999998 of them, and flooring that dropped a whole column.
    let whole = ((full.width() - GAP) / (step - slack) + 1e-3).floor().max(1.0);
    let width = (whole * step + GAP).min(full.width());
    Rect::from_min_size(pos2(full.center().x - width / 2.0, full.min.y), vec2(width, full.height()))
}

/// A single horizontal row of reflowed reading pages; no wrapping at the viewport edge.
fn place_read_pages(sizes: &[(f32, f32)], scale: f32, avail: egui::Vec2) -> (Vec<Rect>, egui::Vec2) {
    let mut x = GAP;
    let mut rects = Vec::with_capacity(sizes.len());
    for &(w, h) in sizes {
        let w = sane_dim(w, 20_000.0) * scale;
        let h = sane_dim(h, 20_000.0) * scale;
        rects.push(Rect::from_min_size(pos2(x, GAP), vec2(w, h)));
        x += w + GAP;
    }
    // Extra trailing canvas allows even the last column to sit directly beside the nav pane.
    let end = rects.last().map_or(avail.x, |p| p.left() + avail.x - GAP);
    (rects, vec2(x.max(end).max(avail.x), avail.y.max(0.0)))
}

/// Text at the start of a reading page. Unlike the editing caret, this records what the reader
/// can currently see, even when the caret is elsewhere in the document.
fn reading_page_start(layout: &DocLayout, page: usize) -> Option<Pos> {
    let p = layout.pages.get(page)?;
    p.items
        .iter()
        .find_map(|item| match item {
            Placed::Lines { story: StoryRef::Body, path, para, l0, .. } => Some(Pos::new(StoryRef::Body, path.clone(), para.lines.get(*l0)?.start)),
            _ => None,
        })
        .or_else(|| Some(Pos::body(p.first_block, 0)))
}

/// Resolve a reading anchor after page breaks change. Preserves the first visible text instead
/// of jumping to the editing caret (which may be thousands of columns away).
fn reading_anchor_page(layout: &DocLayout, anchor: &Pos) -> Option<usize> {
    layout.caret_on(anchor, 0).map(|c| c.page)
}

/// Turn one reading column left/right. Multiple ticks during an animation queue additional
/// columns, rather than rounding the partially animated position and losing a tick.
pub(crate) fn turn_read_page(app: &mut WordApp, direction: f32) {
    let step = app.session.view.read_width * app.canvas.scale + GAP;
    if step.is_finite() && step > 0.0 {
        let current = app.canvas.read_target_page.unwrap_or_else(|| (app.canvas.scroll_offset.x / step).round().max(0.0) as usize);
        let next = if direction < 0.0 { current.saturating_sub(1) } else { current.saturating_add(1) };
        app.canvas.read_target_page = Some(next.min(app.canvas.cols.saturating_sub(1)));
    }
}

/// Ease toward an exact column boundary; a late frame never overshoots. The final offset
/// is snapped exactly, so stopping leaves no partially visible column.
fn reading_animation_step(current: f32, target: f32, dt: f32) -> f32 {
    if !current.is_finite() || !target.is_finite() {
        return target.max(0.0);
    }
    let t = 1.0 - (-18.0 * dt.clamp(0.0, 0.1)).exp();
    let next = current + (target - current) * t;
    if (target - next).abs() <= 0.5 { target } else { next }
}

/// One mechanical wheel notch turns one column; precise touchpads accumulate to a turn.
/// Do not feed reading input into the editor's animated pixel scroller.
fn read_wheel_turns(events: &[egui::Event], hovered: bool, accum: &mut f32) -> i32 {
    if !hovered {
        return 0;
    }
    let mut turns = 0i32;
    for event in events {
        if let egui::Event::MouseWheel { unit, delta, modifiers, .. } = event {
            if modifiers.command || modifiers.ctrl || !delta.is_finite() {
                continue;
            }
            let d = delta.x + delta.y;
            match unit {
                egui::MouseWheelUnit::Line => {
                    // Browsers typically emit three lines for one physical notch.
                    let n = if cfg!(target_arch = "wasm32") { (d / 3.0).round() } else { d.round() };
                    turns = turns.saturating_sub(n.clamp(-5.0, 5.0) as i32);
                    *accum = 0.0;
                }
                egui::MouseWheelUnit::Page => {
                    turns -= d.signum() as i32;
                    *accum = 0.0;
                }
                egui::MouseWheelUnit::Point => {
                    *accum = (*accum + d).clamp(-300.0, 300.0);
                    if accum.abs() >= 55.0 {
                        turns -= accum.signum() as i32;
                        // Discard excess pixels: a large wheel tick must not turn twice on
                        // the next event, while small touchpad deltas still add up to a turn.
                        *accum = 0.0;
                    }
                }
            }
        }
    }
    turns.clamp(-5, 5)
}

pub fn geometry(app: &WordApp, l: &DocLayout, avail: egui::Vec2) -> Geometry {
    let v = &app.session.view;
    let markup = markup_width(app);
    let maxw = l.pages.iter().map(|p| sane_dim(p.w, 1e5)).fold(0.0f32, f32::max).max(72.0) + markup;
    let maxh = l.pages.iter().map(|p| sane_dim(p.h, 20_000.0)).fold(0.0f32, f32::max).max(72.0);
    let web = v.mode != wordcraft_layout::ViewMode::Print;
    let mut scale = v.zoom.clamp(0.1, 5.0) * PX_PER_PT;
    if v.read_mode {
        scale = v.read_zoom.clamp(0.75, 1.5) * PX_PER_PT;
        let sizes: Vec<(f32, f32)> = l.pages.iter().map(|p| (p.w, p.h)).collect();
        let (rects, size) = place_read_pages(&sizes, scale, avail);
        // Reading columns show whole pages (Hide White Space doesn't apply).
        let bands = rects.iter().map(|r| (0.0, r.height())).collect();
        return Geometry { rects, size, scale, cols: sizes.len().max(1), bands };
    }
    match v.fit.as_str() {
        "pageWidth" => scale = ((avail.x - 2.0 * GAP - 20.0) / maxw).clamp(0.1, 6.0),
        "onePage" => scale = ((avail.y - 2.0 * GAP) / maxh).min((avail.x - 2.0 * GAP) / maxw).clamp(0.05, 6.0),
        "multiplePages" => scale = ((avail.y - 2.0 * GAP) / maxh).min((avail.x - 3.0 * GAP) / (2.0 * maxw)).clamp(0.05, 6.0),
        _ => {}
    }
    if web {
        scale = PX_PER_PT * v.zoom.clamp(0.1, 5.0);
    }
    if !scale.is_finite() {
        scale = PX_PER_PT;
    }
    // Pages flow side by side in Print Layout whenever more than one fits across; One Page and
    // Page Width show one per row (and so does a zoom after One Page, #768), Web Layout has no pages. Reading Mode is handled above.
    let (min_cols, auto) = if web || v.fit == "onePage" || v.fit == "pageWidth" || v.single_column {
        (1, false)
    } else if v.multi_page {
        (2, true)
    } else {
        (1, true)
    };
    let cols = columns_for(avail.x, maxw * scale, l.pages.len(), min_cols, auto);
    let sizes: Vec<(f32, f32)> = l.pages.iter().map(|p| (p.w, p.h)).collect();
    if v.mode == wordcraft_layout::ViewMode::Web {
        // The sheet runs from side to side of the work area, no centred page with grey margins.
        let rects: Vec<Rect> = sizes
            .iter()
            .scan(0.0f32, |y, &(w, h)| {
                let r = Rect::from_min_size(pos2(0.0, *y), vec2(sane_dim(w, 1e5) * scale, sane_dim(h, 1e6) * scale));
                *y = r.bottom();
                Some(r)
            })
            .collect();
        let size = vec2(rects.iter().map(|r| r.right()).fold(avail.x.max(0.0), f32::max), rects.last().map_or(0.0, |r| r.bottom()).max(avail.y));
        let bands = rects.iter().map(|r| (0.0, r.height())).collect();
        return Geometry { rects, size, scale, cols: 1, bands };
    }
    let (mut rects, mut size) = place_pages(&sizes, markup, scale, cols, avail);
    let mut bands: Vec<(f32, f32)> = rects.iter().map(|r| (0.0, r.height())).collect();
    let editing_part = matches!(app.session.sel.focus.story, StoryRef::Part(_));
    if v.hide_white_space && v.mode == wordcraft_layout::ViewMode::Print && !v.read_mode && cols == 1 && !editing_part && rects.len() > 1 {
        let bodies: Vec<(f32, f32)> = l.pages.iter().map(|p| (p.body.y, p.body.bottom())).collect();
        let (r, b, h) = collapse_white_space(&rects, &bodies, scale, avail.y);
        (rects, bands) = (r, b);
        size.y = h;
    }
    Geometry { rects, size, scale, cols, bands }
}

/// While a fit mode (Page Width, One Page, Multiple Pages) sizes the page, keep the session's zoom
/// equal to what is shown, as Word does. Zoom In/Out, the Zoom dialog and `view.state` then start
/// from the visible zoom; before, they stepped from the stale manual zoom, so Zoom In from a 163%
/// Page Width jumped to 110% (issue #67).
pub fn sync_fit_zoom(app: &mut WordApp, scale: f32) {
    let v = &mut app.session.view;
    if v.fit.is_empty() || v.read_mode || v.mode != wordcraft_layout::ViewMode::Print || !scale.is_finite() {
        return;
    }
    v.zoom = (scale / PX_PER_PT).clamp(0.1, 5.0);
}

/// Fingerprint of everything outside the layout that changes how pages render: the view's
/// marks and markup, dark mode, the page colour and watermark, header/body dimming, the media,
/// and (while a drag lasts) the object left out of the page.
/// Taken once per frame.
fn view_key(app: &WordApp, dim_body: bool, hidden: Option<&Pos>) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let v = &app.session.view;
    (v.marks, app.session.prefs.marks, v.show_markup, v.dark_mode, wordcraft_render::DARK_PAPER, v.hide_ink, v.draw.replay).hash(&mut h);
    app.session.prefs.markup.hash(&mut h);
    dim_body.hash(&mut h);
    format!("{:?}{:?}{:?}", app.session.doc.settings.page_color, app.session.doc.settings.page_picture, app.session.doc.settings.watermark)
        .hash(&mut h);
    app.session.doc.media.len().hash(&mut h);
    // A page drawn without a dragged object must not pass for the page with it: the drag starts
    // and ends change the key once each, so the page is rendered again then and only then.
    hidden.hash(&mut h);
    h.finish()
}

/// Fingerprint of a page's laid-out content. A layout never changes once made, so this is
/// taken once per page and layout ([`PageKeys`]), not every frame.
fn page_content_key(page: &Page) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (page.w.to_bits(), page.h.to_bits()).hash(&mut h);
    for list in [&page.items, &page.header, &page.footer] {
        list.len().hash(&mut h);
        for it in list.iter() {
            match it {
                Placed::Lines { para, l0, l1, x, y, turn, .. } => {
                    (std::sync::Arc::as_ptr(para) as usize, l0, l1, x.to_bits(), y.to_bits(), turn).hash(&mut h);
                }
                Placed::Fill { rect, color } => format!("{rect:?}{color:?}").hash(&mut h),
                Placed::Rule { x0, y0, x1, y1, border } => format!("{x0}{y0}{x1}{y1}{border:?}").hash(&mut h),
                Placed::Image { rect, media, spin, .. } => format!("{rect:?}{media}{spin:?}").hash(&mut h),
                Placed::Shape { rect, kind, fill, stroke, stroke_width, effects, freeform, spin, extra, .. } => {
                    format!("{rect:?}{kind:?}{fill:?}{stroke:?}{stroke_width}{effects:?}{spin:?}{extra:?}").hash(&mut h);
                    freeform.as_ref().map(|f| std::sync::Arc::as_ptr(f) as usize).hash(&mut h);
                }
                Placed::Graphic { rect, graphic, spin, .. } => {
                    (std::sync::Arc::as_ptr(graphic) as usize, rect.x.to_bits(), rect.y.to_bits(), rect.w.to_bits(), rect.h.to_bits()).hash(&mut h);
                    format!("{spin:?}").hash(&mut h)
                }
                Placed::Clip { rect, spin, items } => format!("{rect:?}{spin:?}{items:?}").hash(&mut h),
                Placed::Cell { .. } | Placed::Object { .. } => {}
            }
        }
    }
    h.finish()
}

/// The content fingerprints of one layout's pages, taken when a page is first needed (#811).
/// Hashing every item of every page each frame cost tens of milliseconds a frame in a long
/// table (thousands of cell borders per page), idle or scrolling.
#[derive(Default)]
pub(crate) struct PageKeys {
    /// The layout these are for; held so its address can't be reused by another one.
    layout: Option<std::sync::Arc<DocLayout>>,
    keys: Vec<Option<u64>>,
    /// Pages fingerprinted since the layout last changed.
    pub(crate) hashed: usize,
}

impl PageKeys {
    fn content(&mut self, layout: &std::sync::Arc<DocLayout>, i: usize) -> u64 {
        if !self.layout.as_ref().is_some_and(|l| std::sync::Arc::ptr_eq(l, layout)) {
            self.layout = Some(layout.clone());
            self.keys = vec![None; layout.pages.len()];
            self.hashed = 0;
        }
        if let Some(Some(k)) = self.keys.get(i) {
            return *k;
        }
        let k = layout.pages.get(i).map_or(0, page_content_key);
        if let Some(slot) = self.keys.get_mut(i) {
            *slot = Some(k);
            self.hashed += 1;
        }
        k
    }
}

/// The texture cache key of page `i`: its content, the view, and the raster scale.
fn page_key(app: &mut WordApp, layout: &std::sync::Arc<DocLayout>, i: usize, view: u64, scale_px: f32) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (view, scale_px.to_bits(), app.canvas.page_keys.content(layout, i)).hash(&mut h);
    h.finish()
}

fn to_screen(origin: Pos2, page_rect: Rect, scale: f32, x: f32, y: f32) -> Pos2 {
    pos2(origin.x + page_rect.min.x + x * scale, origin.y + page_rect.min.y + y * scale)
}

/// A page raster as an egui image. Both hold premultiplied RGBA8, so the pixels go across as they
/// are: un-premultiplying them for egui to premultiply again gave the same image for two more
/// passes over every pixel of the page, on each keystroke.
fn page_image(img: &wordcraft_render::Rendered) -> egui::ColorImage {
    egui::ColorImage::from_rgba_premultiplied([img.width as usize, img.height as usize], &img.pixels)
}

/// Place a raster at a physical-pixel-aligned origin and its exact device-pixel size.
fn texel_aligned_rect(layout: Rect, texture_px: egui::Vec2, ppp: f32) -> Rect {
    let snap = |v: f32| (v * ppp).round() / ppp;
    Rect::from_min_size(pos2(snap(layout.min.x), snap(layout.min.y)), texture_px / ppp)
}

/// Tile indices intersecting the view, in a fixed grid of raster pixels. The grid follows the
/// document, not the viewport, so scrolling never changes tile contents or their cache keys.
fn visible_tiles(page_rect: Rect, clip: Rect, screen_scale: f32, raster_scale: f32, tile_height_px: usize) -> std::ops::Range<usize> {
    if !page_rect.intersects(clip)
        || !screen_scale.is_finite()
        || !raster_scale.is_finite()
        || screen_scale <= 0.0
        || raster_scale <= 0.0
        || tile_height_px == 0
    {
        return 0..0;
    }
    let total_px = (page_rect.height() / screen_scale * raster_scale).ceil() as usize;
    let count = total_px.div_ceil(tile_height_px);
    let at = |y: f32| ((y - page_rect.min.y).clamp(0.0, page_rect.height()) / screen_scale * raster_scale) / tile_height_px as f32;
    let first = (at(clip.top()).floor() as usize).min(count);
    let last = (at(clip.bottom()).ceil() as usize).min(count);
    first..last.max(first)
}

pub(crate) fn page_screen_scale(rect: Rect, page: &Page, fallback: f32) -> f32 {
    if page.w > 0.0 { rect.width() / page.w } else { fallback }
}

/// Closest the drawing grid's lines get on screen; zoomed far out, every other line is skipped.
const DRAWING_GRID_MIN_PX: f32 = 4.0;
/// Most grid lines drawn each way on one page (page sizes come from files).
const DRAWING_GRID_MAX_LINES: usize = 2000;

/// The View › Gridlines drawing grid over a page's text area, in document points: the x of each
/// vertical line and the y of each horizontal line, starting at the margins and `step` (across,
/// down) apart, never outside the margins. Drawn on screen only — never printed or exported.
fn drawing_grid(body: wordcraft_geom::Rect, step: (f32, f32)) -> (Vec<f32>, Vec<f32>) {
    let axis = |start: f32, len: f32, step: f32| -> Vec<f32> {
        if !(step.is_finite() && step > 0.0 && start.is_finite() && len.is_finite() && len >= 0.0) {
            return Vec::new();
        }
        let end = start + len + 0.01;
        (0..DRAWING_GRID_MAX_LINES).map(|k| start + k as f32 * step).take_while(|p| *p <= end).collect()
    };
    (axis(body.x, body.w, step.0), axis(body.y, body.h, step.1))
}

/// The cells Table Layout › View Gridlines outlines on a page: the body's tables and the
/// header's and footer's (#1628), skipping cells covered by a merge.
#[cfg(test)]
fn gridline_cells(page: &Page) -> impl Iterator<Item = wordcraft_geom::Rect> + '_ {
    page.items.iter().chain(&page.header).chain(&page.footer).filter_map(|it| match it {
        Placed::Cell { rect, covered: false, .. } => Some(*rect),
        _ => None,
    })
}

/// Merge overlapping or touching 1D intervals on an edge line.
fn union_intervals(mut intervals: Vec<(f32, f32)>) -> Vec<(f32, f32)> {
    if intervals.is_empty() {
        return Vec::new();
    }
    intervals.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
    let mut merged = Vec::with_capacity(intervals.len());
    let (mut cur_start, mut cur_end) = intervals[0];
    for (start, end) in intervals.into_iter().skip(1) {
        if start <= cur_end + 0.25 {
            cur_end = cur_end.max(end);
        } else {
            merged.push((cur_start, cur_end));
            cur_start = start;
            cur_end = end;
        }
    }
    merged.push((cur_start, cur_end));
    merged
}

/// Subtract a visible rule interval `[r0, r1]` from disjoint edge intervals `intervals`.
fn subtract_rule(intervals: Vec<(f32, f32)>, r0: f32, r1: f32) -> Vec<(f32, f32)> {
    const TOL: f32 = 0.5;
    let mut out = Vec::with_capacity(intervals.len());
    for (s0, s1) in intervals {
        if r1 <= s0 + TOL || r0 >= s1 - TOL {
            out.push((s0, s1));
            continue;
        }
        if r0 > s0 + TOL {
            out.push((s0, r0));
        }
        if r1 < s1 - TOL {
            out.push((r1, s1));
        }
    }
    out
}

/// The line segments Table Layout › View Gridlines draws for a list of placed items (body,
/// header, or footer): cell boundaries that do not already have a visible border (#3432).
fn items_gridline_segments(items: &[Placed]) -> Vec<(wordcraft_geom::Point, wordcraft_geom::Point)> {
    let cells: Vec<wordcraft_geom::Rect> = items
        .iter()
        .filter_map(|it| match it {
            Placed::Cell { rect, covered: false, .. } if rect.w > 0.1 && rect.h > 0.1 => Some(*rect),
            _ => None,
        })
        .collect();

    if cells.is_empty() {
        return Vec::new();
    }

    let mut h_rules: Vec<(f32, f32, f32)> = Vec::new();
    let mut v_rules: Vec<(f32, f32, f32)> = Vec::new();
    for it in items {
        if let Placed::Rule { x0, y0, x1, y1, border } = it
            && border.is_visible()
        {
            if (y0 - y1).abs() < 0.5 {
                let y = (y0 + y1) / 2.0;
                let x_min = x0.min(*x1);
                let x_max = x0.max(*x1);
                if x_max - x_min > 0.1 {
                    h_rules.push((y, x_min, x_max));
                }
            } else if (x0 - x1).abs() < 0.5 {
                let x = (x0 + x1) / 2.0;
                let y_min = y0.min(*y1);
                let y_max = y0.max(*y1);
                if y_max - y_min > 0.1 {
                    v_rules.push((x, y_min, y_max));
                }
            }
        }
    }

    let mut segments = Vec::new();

    // 1. Horizontal cell edges (top and bottom of each cell).
    let mut h_edges: Vec<(f32, f32, f32)> = Vec::with_capacity(cells.len() * 2);
    for r in &cells {
        h_edges.push((r.y, r.x, r.right()));
        h_edges.push((r.bottom(), r.x, r.right()));
    }
    h_edges.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));

    let mut h_clusters: Vec<(f32, Vec<(f32, f32)>)> = Vec::new();
    for (y, x0, x1) in h_edges {
        if let Some((cy, intervals)) = h_clusters.last_mut()
            && (*cy - y).abs() < 0.25
        {
            intervals.push((x0, x1));
            continue;
        }
        h_clusters.push((y, vec![(x0, x1)]));
    }

    for (y, intervals) in h_clusters {
        let mut merged = union_intervals(intervals);
        for &(ry, rx0, rx1) in &h_rules {
            if (ry - y).abs() < 0.5 {
                merged = subtract_rule(merged, rx0, rx1);
            }
        }
        for (x0, x1) in merged {
            if x1 - x0 > 0.5 {
                segments.push((wordcraft_geom::Point::new(x0, y), wordcraft_geom::Point::new(x1, y)));
            }
        }
    }

    // 2. Vertical cell edges (left and right of each cell).
    let mut v_edges: Vec<(f32, f32, f32)> = Vec::with_capacity(cells.len() * 2);
    for r in &cells {
        v_edges.push((r.x, r.y, r.bottom()));
        v_edges.push((r.right(), r.y, r.bottom()));
    }
    v_edges.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));

    let mut v_clusters: Vec<(f32, Vec<(f32, f32)>)> = Vec::new();
    for (x, y0, y1) in v_edges {
        if let Some((cx, intervals)) = v_clusters.last_mut()
            && (*cx - x).abs() < 0.25
        {
            intervals.push((y0, y1));
            continue;
        }
        v_clusters.push((x, vec![(y0, y1)]));
    }

    for (x, intervals) in v_clusters {
        let mut merged = union_intervals(intervals);
        for &(rx, ry0, ry1) in &v_rules {
            if (rx - x).abs() < 0.5 {
                merged = subtract_rule(merged, ry0, ry1);
            }
        }
        for (y0, y1) in merged {
            if y1 - y0 > 0.5 {
                segments.push((wordcraft_geom::Point::new(x, y0), wordcraft_geom::Point::new(x, y1)));
            }
        }
    }

    segments
}

/// The line segments Table Layout › View Gridlines draws on a page: cell boundaries that do
/// not already have a visible border, across the body, header, and footer tables (#3432).
pub fn gridline_segments(page: &Page) -> Vec<(wordcraft_geom::Point, wordcraft_geom::Point)> {
    let mut segments = Vec::new();
    segments.extend(items_gridline_segments(&page.items));
    segments.extend(items_gridline_segments(&page.header));
    segments.extend(items_gridline_segments(&page.footer));
    segments
}

/// The drawing grid's spacing in points at a screen scale: the document's spacing (`w:drawingGrid*Spacing`;
/// ECMA-376's 1/8 inch when it doesn't say), doubled until the lines are at least
/// [`DRAWING_GRID_MIN_PX`] apart on screen.
fn drawing_grid_step(spacing: f32, scale: f32) -> f32 {
    let mut step = if spacing.is_finite() && spacing > 0.0 { spacing } else { wordcraft_doc::DEFAULT_GRID };
    if !(scale.is_finite() && scale > 0.0) {
        return step;
    }
    for _ in 0..16 {
        if step * scale >= DRAWING_GRID_MIN_PX {
            break;
        }
        step *= 2.0;
    }
    step
}

pub fn show(app: &mut WordApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let full = ui.available_rect_before_wrap();
    // During a resize keep the already laid-out pages ([`Settle`]); ordinary reading controls
    // and zoom update now.
>>>>>>> theirs
    let mut reflow_anchor: Option<Pos> = None;
    if app.session.view.read_mode {
        app.canvas.web_viewport.leave();
        let entering = app.canvas.read_viewport.entering();
        let scale = app.session.view.read_zoom.clamp(0.75, 1.5) * PX_PER_PT;
        let (w, h) = reading_size(full.size(), scale, app.session.view.read_column_width);
        let changed = (app.session.view.read_width - w).abs() > 0.5 || (app.session.view.read_height - h).abs() > 0.5;
        let forced = std::mem::take(&mut app.canvas.read_force_reflow) || entering;
        if app.canvas.read_viewport.apply(full.size(), now, changed, forced) {
            if !entering {
                reflow_anchor = app.canvas.read_first_visible.clone();
            }
            app.session.view.read_width = w;
            app.session.view.read_height = h;
            app.canvas.scroll_to_caret = entering;
        } else if changed {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(170));
        }
        if forced && !entering && reflow_anchor.is_none() {
            // A spacing change can repaginate without changing physical page dimensions.
            reflow_anchor = app.canvas.read_first_visible.clone();
        }
    } else {
        if app.session.view.immersive {
            // Immersive Reader's Wide column follows the window; each page of its single column
            // is a window high. Only a real change lays the text out again.
            let scale = app.session.view.zoom.clamp(0.1, 5.0) * PX_PER_PT;
            let window = ((full.width() - SCROLLBAR) / scale).max(0.0);
            let height = ((full.height() - 2.0 * GAP) / scale).max(192.0);
            let v = &mut app.session.view;
            if window.is_finite() && (v.immersive_window - window).abs() > 0.5 {
                v.immersive_window = window;
            }
            if height.is_finite() && (v.read_height - height).abs() > 0.5 {
                v.read_height = height;
            }
        }
        let mode = app.session.view.mode;
        let to_window = matches!(mode, wordcraft_layout::ViewMode::Draft | wordcraft_layout::ViewMode::Outline) && app.session.prefs.wrap_to_window;
        if mode == wordcraft_layout::ViewMode::Web || to_window {
            // Web Layout wraps to the work area (#1876), and so do Draft and Outline with Show text
            // wrapped within the document window: at once on entry or a zoom (the viewport
            // holds still), after a window drag has settled, and only on a real change.
            let scale = app.session.view.zoom.clamp(0.1, 5.0) * PX_PER_PT;
            let w = web_layout_width(full.width() - SCROLLBAR, scale);
            let changed = (app.session.view.web_width - w).abs() > 0.5;
            let entering = app.canvas.web_viewport.entering();
            if app.canvas.web_viewport.apply(full.size(), now, changed, false) {
                app.session.view.web_width = w;
                // The pixel offset no longer points at the same text: keep the caret's line in view.
                app.canvas.scroll_to_caret |= !entering;
            } else if changed {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(170));
            }
        } else {
            app.canvas.web_viewport.leave();
        }
        app.canvas.read_viewport.leave();
        app.canvas.read_force_reflow = false;
        app.canvas.read_first_visible = None;
        app.canvas.read_target_page = None;
    }
    reflow_anchor
}

struct CanvasView {
    area: Rect,
    hruler: Option<Rect>,
    vruler: Option<Rect>,
    paper: Color32,
    animate: bool,
    /// A pointer zoom is moving the scale over several frames ([`pointer_zoom`]).
    zooming: bool,
    /// Whether this frame draws the pages hinted ([`hint_pages`]).
    hinted: bool,
    opts: egui::InputOptions,
    geo: Geometry,
    dim_body: bool,
    grid_story: Option<StoryRef>,
    caret: Option<wordcraft_layout::hit::Caret>,
    /// The zoom changed this frame (#322): the scroll offset moved with it, nobody scrolled.
    rescaled: bool,
}

fn prepare_view(app: &mut WordApp, ui: &Ui, full: Rect, layout: &DocLayout) -> CanvasView {
    let read_mode = app.session.view.read_mode;
    // The paper under each page, as the page raster draws it without a page color: the dark page
    // of View › Switch Modes, or in Read Mode the Page color's white, sepia or dark paper.
    let paper = {
        let p = page_render_options(app, false).blank_paper();
        Color32::from_rgb(p.0, p.1, p.2)
    };
    let show_ruler = app.session.view.ruler
        && app.session.view.mode == wordcraft_layout::ViewMode::Print
        && !read_mode
        && !app.session.view.immersive
        && crate::chrome::Screen::of(&app.session.view) == crate::chrome::Screen::Normal;
    let (hruler, vruler, area) = if show_ruler {
        let h = Rect::from_min_max(pos2(full.min.x + RULER, full.min.y), pos2(full.max.x, full.min.y + RULER));
        let v = Rect::from_min_max(pos2(full.min.x, full.min.y + RULER), pos2(full.min.x + RULER, full.max.y));
        (Some(h), Some(v), Rect::from_min_max(pos2(full.min.x + RULER, full.min.y + RULER), full.max))
    } else {
        (None, None, full)
    };
    let area = if paper_layout(&app.session.view) {
        app.canvas.read_page_w = paper_width(layout);
        let scale = paper_scale(layout, area.size());
        reading_viewport(area, app.canvas.read_page_w * scale, scale)
    } else if read_mode {
        app.canvas.read_page_w = app.session.view.read_width;
        let column = app.session.view.read_width * app.session.view.read_zoom.clamp(0.75, 1.5) * PX_PER_PT;
        reading_viewport(area, column, app.session.view.read_zoom.clamp(0.75, 1.5) * PX_PER_PT)
    } else {
        area
    };
    app.canvas.canvas_rect = Some(area);
    let animate = app.animations_on();
    let opts = ui.ctx().options(|o| o.input_options);
    let zoom_delta = ui.input(|i| app.canvas.wheel.zoom(i, &opts, animate));
    let mut zoom_anchor = None;
    if (zoom_delta - 1.0).abs() > 1e-3 && ui.rect_contains_pointer(area) {
        if !read_mode && let Some(p) = ui.input(|i| i.pointer.latest_pos()) {
            zoom_anchor = page_at(&app.canvas.page_rects, layout, app.canvas.scale, p).map(|at| (p, at));
        }
        let pct =
            (app.canvas.scale / PX_PER_PT * zoom_delta * 100.0).clamp(if read_mode { 75.0 } else { 10.0 }, if read_mode { 150.0 } else { 500.0 });
        let id = if read_mode { "view.readTextSize" } else { "view.zoom" };
        app.canvas.wheel.cancel();
        let _ = app.run(id, json!({"value": pct}));
    }
    let avail = if read_mode { area.size() } else { area.size() - vec2(SCROLLBAR, 0.0) };
    let geo = geometry(app, layout, avail);
    if read_mode {
        app.canvas.scroll_max = (geo.size - area.size()).max(egui::Vec2::ZERO);
    }
    let rescaled = (geo.scale - app.canvas.scale).abs() > 1e-6;
    if rescaled {
        ui.ctx().request_repaint();
    }
    // Does the zoom move over several frames? An eased wheel notch or a pinch does; with animation
    // effects off a wheel step lands finished in its own frame (and is drawn so at once).
    let gliding = animate || ui.input(|i| i.multi_touch().is_some() || i.events.iter().any(|e| matches!(e, egui::Event::Zoom(_))));
    let zooming = pointer_zoom(zoom_delta, rescaled, gliding);
    let hinted = hint_pages(zoom_delta, rescaled, gliding);
    app.canvas.pages_hinted = hinted;
    // A zoom moves the scroll offset without anyone scrolling: not passed on to a partner window.
    let rescaled = (geo.scale - app.canvas.scale).abs() > 1e-4;
    app.canvas.scale = geo.scale;
    sync_fit_zoom(app, geo.scale);
    let anchored = if let Some((p, (page, x, y))) = zoom_anchor
        && let (Some(pr), Some(lp), Some(vp)) = (geo.rects.get(page), layout.pages.get(page), app.canvas.viewport)
    {
        let s = page_screen_scale(*pr, lp, geo.scale);
        app.canvas.scroll_max = (geo.size - vp.size()).max(egui::Vec2::ZERO);
        app.canvas.scroll_request = Some(pr.min.to_vec2() + vec2(x, y) * s - (p - vp.min));
        true
    } else {
        false
    };
    if geo.cols != app.canvas.cols {
        app.canvas.cols = geo.cols;
        if !read_mode && !anchored {
            app.canvas.scroll_to_caret = true;
        }
    }
    let caret = layout.caret_on(&preview_sel(app).unwrap_or(app.session.sel_ends()).focus, app.session.page_hint);
    let dim_body = dims_body(app, layout);
    let grid_story = text_box_host(app, layout).unwrap_or(app.session.sel.focus.story);
    let grid_story = matches!(part_kind(app, grid_story), Some(PartKind::Header | PartKind::Footer)).then_some(grid_story);
    if let Some(c) = caret
        && !app.session.selects_whole_story()
    {
        app.session.page_hint = c.page;
    }
    CanvasView { area, hruler, vruler, paper, animate, zooming, hinted, opts, geo, dim_body, grid_story, caret, rescaled }
}

fn update_caret_scroll(app: &mut WordApp, view: &CanvasView) -> Option<Rect> {
    let mut target = None;
    if app.canvas.nav_to_caret {
        app.canvas.read_target_page = None;
        if let Some(c) = view.caret
            && let Some(pr) = view.geo.rects.get(c.page)
        {
            let x = (pr.left() - GAP).max(0.0);
            let y = if app.session.view.read_mode { 0.0 } else { (pr.top() + c.top * view.geo.scale - 40.0).max(0.0) };
            app.canvas.scroll_request = Some(vec2(x, y));
        }
        app.canvas.nav_to_caret = false;
    } else if app.canvas.scroll_to_caret && app.session.view.read_mode && app.canvas.scroll_request.is_none() {
        if let Some(c) = view.caret
            && let Some(pr) = view.geo.rects.get(c.page)
        {
            let x = pr.left() + c.x * view.geo.scale;
            let left = app.canvas.scroll_offset.x;
            if x < left || x > left + view.area.width() {
                app.canvas.read_target_page = None;
                app.canvas.scroll_request = Some(vec2((pr.left() - GAP).max(0.0), 0.0));
            }
        }
    } else if app.canvas.scroll_to_caret
        && let Some(c) = view.caret
        && let Some(pr) = view.geo.rects.get(c.page)
    {
        let r = Rect::from_min_size(
            pos2(pr.min.x + c.x * view.geo.scale, pr.min.y + c.top * view.geo.scale),
            vec2((c.width * view.geo.scale).max(2.0), c.height * view.geo.scale),
        );
        target = Some(r.expand2(vec2(40.0, 60.0)));
    }
    app.canvas.scroll_to_caret = false;
    target
}

struct ScrollMotion {
    wheel: egui::Vec2,
    auto: egui::Vec2,
    middle: egui::Vec2,
}

/// Computes this frame's scroll motion from mouse wheel/touchpad input, edge autoscroll, and middle-drag.
fn scroll_motion(app: &mut WordApp, ui: &Ui, full: Rect, view: &CanvasView) -> ScrollMotion {
    // Read Mode's centred columns leave margins at the sides; the wheel turns pages over them too.
    let wheel_area = if app.session.view.read_mode { full } else { view.area };
    let hovered = wheel_hovered(ui.rect_contains_pointer(wheel_area), ui.ctx().dragged_id().is_some(), app.canvas.drag_selecting());
    let notch = crate::scroll::notch_px(app.canvas.scale / PX_PER_PT) * app.ui.scroll_speed.wheel_factor();
    let wheel_delta = if app.session.view.read_mode {
        let turns = ui.input(|i| read_wheel_turns(&i.events, hovered, &mut app.canvas.read_wheel_accum));
        for _ in 0..turns.unsigned_abs() {
            turn_read_page(app, turns.signum() as f32);
        }
        if let Some(page) = app.canvas.read_target_page {
            let step = app.canvas.read_page_w * view.geo.scale + GAP;
            let x = (page as f32 * step).min(app.canvas.scroll_max.x);
            let dt = ui.input(|i| i.stable_dt);
            let next = if view.animate { reading_animation_step(app.canvas.scroll_offset.x, x, dt) } else { x };
            app.canvas.scroll_request = Some(vec2(next, 0.0));
            if next == x {
                app.canvas.read_target_page = None;
            } else {
                ui.ctx().request_repaint();
            }
        }
        // Discard any pixel-scroll inertia left from editing mode.
        app.canvas.wheel = Default::default();
        egui::Vec2::ZERO
    } else if app.session.view.immersive && app.session.view.line_focus > 0 {
        // Line Focus: each wheel notch moves the caret, and the band with it, one line.
        let turns = ui.input(|i| read_wheel_turns(&i.events, hovered, &mut app.canvas.read_wheel_accum));
        for _ in 0..turns.unsigned_abs() {
            let _ = app.run(if turns > 0 { "caret.down" } else { "caret.up" }, json!({}));
        }
        if turns != 0 {
            app.canvas.scroll_to_caret = true;
        }
        app.canvas.wheel = Default::default();
        egui::Vec2::ZERO
    } else {
        app.canvas.read_wheel_accum = 0.0;
        ui.input(|i| app.canvas.wheel.frame(i, &view.opts, hovered, notch, view.area.height(), view.animate))
    };
    // Dragging a selection near the viewport's edge scrolls on (#688): from a crawl at the margin
    // to full speed at the edge, through the same offset the wheel writes.
    let (down, released, pointer, dt) = ui.input(|i| (i.pointer.primary_down(), i.pointer.primary_released(), i.pointer.latest_pos(), i.stable_dt));
    // A release `mouse` returned before seeing (double-click paths, off the canvas) ends the drag here (#1019).
    if app.canvas.dragging && !down && !released {
        app.canvas.dragging = false;
        app.canvas.column_drag = None;
        app.canvas.unit_drag = None;
        app.canvas.plain_drag = None;
    }
    let auto_delta = if !app.session.view.read_mode
        && app.canvas.drag_selecting()
        && down
        && let Some(vp) = app.canvas.viewport
        && let Some(p) = pointer
    {
        vec2(edge_scroll(p.x, vp.min.x, vp.max.x, dt), edge_scroll(p.y, vp.min.y, vp.max.y, dt))
    } else {
        egui::Vec2::ZERO
    };
    // Middle-click scrolling (#1065): Print Layout and the other editing views, not Read Mode.
    let middle_delta = if app.session.view.read_mode || app.dialog.is_some() {
        app.canvas.auto_scroll.cancel();
        egui::Vec2::ZERO
    } else {
        app.canvas.auto_scroll.update(ui, view.area)
    };
    ScrollMotion { wheel: wheel_delta, auto: auto_delta, middle: middle_delta }
}

/// The scroll area, and the vertical offset this frame starts from once the partner window's
/// scrolling is applied (Synchronous Scrolling, #322): what the window scrolls beyond it is its own.
fn configure_scroll_area(app: &mut WordApp, ui: &Ui, view: &CanvasView, motion: ScrollMotion) -> (egui::ScrollArea, f32) {
    let delta = motion.wheel + motion.auto + motion.middle;
    // The canvas scrolls itself on wheel/touchpad input (crate::scroll): touchpads 1:1 with
    // momentum, wheel notches eased in (or all at once with animation effects off). Applied
    // before drawing, so it shows this frame. In reading mode, wheel and touchpad events turn
    // whole columns instead.
    let mut scroll_area = egui::ScrollArea::both()
        // One scroll position per open document, so switching back finds the page as it was left.
        .id_salt(("canvas_scroll", app.session.document_id(), app.canvas.split.drawing))
        .auto_shrink([false, false])
        // Bringing the caret into view glides there, or jumps with animation effects off.
        .animated(view.animate)
        .scroll_source(egui::scroll_area::ScrollSource { mouse_wheel: false, ..Default::default() });
    if app.session.view.read_mode {
        scroll_area = scroll_area.scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
    }
    // Synchronous Scrolling (#322): the partner window's scrolling, in document points.
    let synced = std::mem::take(&mut app.canvas.sync_in) * view.geo.scale;
    let before = app.canvas.scroll_offset;
    let mut from_partner = 0.0;
    if delta != egui::Vec2::ZERO || app.canvas.scroll_request.is_some() || app.session.view.read_mode || synced != 0.0 {
        let step = app.canvas.read_page_w * view.geo.scale + GAP;
        let snapped = if step.is_finite() && step > 0.0 { vec2((before.x / step).round() * step, 0.0) } else { egui::Vec2::ZERO };
        let after = match app.canvas.scroll_request.take() {
            Some(request) => request.clamp(egui::Vec2::ZERO, app.canvas.scroll_max),
            None if app.session.view.read_mode => snapped.clamp(egui::Vec2::ZERO, app.canvas.scroll_max),
            None => clamped_scroll(before, delta, app.canvas.scroll_max),
        };
        let after = if synced != 0.0 {
            let y = (after.y + synced).clamp(0.0, app.canvas.scroll_max.y);
            from_partner = y - after.y;
            vec2(after.x, y)
        } else {
            after
        };
        if after == before && motion.wheel != egui::Vec2::ZERO {
            app.canvas.wheel.hit_edge();
        }
        if motion.auto != egui::Vec2::ZERO && after != before {
            // The scroll keeps going without new input.
            ui.ctx().request_repaint();
        }
        scroll_area = scroll_area.scroll_offset(after);
    }
    if app.canvas.wheel.is_animating() {
        ui.ctx().request_repaint();
    }
<<<<<<< ours
    (scroll_area, before.y + from_partner)
}

fn prepare_layout(app: &mut WordApp, ui: &Ui, full: Rect) -> std::sync::Arc<DocLayout> {
    let now = ui.input(|i| i.time);
    let reflow_anchor = update_viewport(app, ui, full, now);
    // While a modal dialog ("Save changes?" too) is up, keys answer it rather than edit the
    // document behind it, also in the frame it opens, before the canvas has given up focus.
    if app.canvas.focused && !app.modal_open() && !app.canvas.split.passive {
        crate::keys::canvas_events(app, ui.ctx());
    } else {
        app.canvas.alt_code.clear();
    }
    crate::ink::replay_tick(app, ui.ctx());
    let layout = shown_layout(app);
    if let Some(anchor) = reflow_anchor
        && let Some(page) = reading_anchor_page(&layout, &anchor)
    {
        let step = if paper_layout(&app.session.view) {
            paper_width(&layout) * app.canvas.scale + GAP
        } else {
            app.session.view.read_width * app.session.view.read_zoom.clamp(0.75, 1.5) * PX_PER_PT + GAP
        };
        app.canvas.read_target_page = None;
        app.canvas.scroll_request = Some(vec2(page as f32 * step, 0.0));
    }
    layout
}

struct CanvasFinish<'a> {
    app: &'a mut WordApp,
    ui: &'a mut Ui,
    layout: &'a std::sync::Arc<DocLayout>,
    geo: &'a Geometry,
    caret: Option<wordcraft_layout::hit::Caret>,
    ime_geometry: Option<(Rect, Rect)>,
    ime_interrupt: bool,
    area: Rect,
    dim_body: bool,
    hruler: Option<Rect>,
    vruler: Option<Rect>,
    scroll_base: f32,
    rescaled: bool,
    scroll_style: egui::style::ScrollStyle,
}

/// What a window's own scrolling is measured against for Synchronous Scrolling (#322).
#[derive(Clone, Copy)]
struct ScrollSync {
    /// The vertical offset the frame started from, the partner's scrolling included.
    base: f32,
    /// The zoom changed: the offset moved, nobody scrolled.
    rescaled: bool,
    /// The scroll style applied to the canvas scroll area (#5853).
    style: egui::style::ScrollStyle,
}

/// Update scroll offset, scrollbar tip, and current viewed page state for the canvas frame.
fn update_canvas_scroll_state(
    app: &mut WordApp,
    ui: &mut Ui,
    layout: &std::sync::Arc<DocLayout>,
    geo: &Geometry,
    caret: Option<wordcraft_layout::hit::Caret>,
    out: &egui::scroll_area::ScrollAreaOutput<(egui::Response, Vec<Rect>)>,
    sync: ScrollSync,
) {
    let offset = out.state.clamped_offset();
    let moved = offset.y - app.canvas.scroll_offset.y;
    if std::mem::take(&mut app.canvas.sync_scroll_mirrored) {
        // The other window's scroll, mirrored here: not sent back.
    } else if moved.is_finite() && moved != 0.0 {
        app.canvas.sync_scroll_out += moved;
    }
    app.canvas.scroll_offset = offset;
    scrollbar_page_tip(app, ui, out.id, &geo.rects, &geo.bands, layout.pages.len());
    // The page the status bar names (#3880): the caret's, or a whole-story selection's page, while
    // it is on screen; else the page at the top of the window.
    let caret_extent =
        caret.and_then(|c| geo.rects.get(c.page).map(|r| (c.page, r.top() + c.top * geo.scale, r.top() + (c.top + c.height) * geo.scale)));
    app.canvas.caret_in_view = app.session.view.read_mode
        || caret_extent.is_none_or(|(_, from, to)| on_screen(from, to, app.canvas.scroll_offset.y, out.inner_rect.height()));
    app.canvas.viewed_page = (!app.session.view.read_mode && !geo.rects.is_empty()).then(|| {
        let extent = if app.session.selects_whole_story() {
            let page = app.session.page_hint.min(geo.rects.len() - 1);
            geo.rects.get(page).map(|r| (page, r.top(), r.bottom()))
        } else {
            caret_extent
        };
        viewed_page(extent, &geo.rects, &geo.bands, app.canvas.scroll_offset.y, out.inner_rect.height()).min(layout.pages.len().saturating_sub(1))
    });
    crate::ink::replay_bar(app, ui, out.inner_rect);
    app.canvas.scroll_max = (out.content_size - out.inner_rect.size()).max(egui::Vec2::ZERO);
    scrollbar_track_paging(app, ui, out, sync.style);
    // This window's own scrolling (wheel, scroll bar, keys, caret), for a partner window.
    let own = app.canvas.scroll_offset.y - sync.base;
    if app.session.windows.sync_scroll && !sync.rescaled && own.abs() > 0.01 && geo.scale > 0.0 {
        app.canvas.sync_out += own / geo.scale;
    }
    if app.session.view.read_mode {
        let step = app.canvas.read_page_w * geo.scale + GAP;
        if step.is_finite() && step > 0.0 {
            let page = (app.canvas.scroll_offset.x / step).round().max(0.0) as usize;
            app.canvas.read_first_visible = reading_page_start(layout, page.min(layout.pages.len().saturating_sub(1)));
=======
    let out = scroll_area.show_viewport(&mut ui_area, |ui, viewport| {
        origin = ui.min_rect().min - viewport.min.to_vec2();
        let content = Rect::from_min_size(ui.min_rect().min, geo.size);
        // A fixed id: an automatic one follows how many widgets came before, which Read Mode's
        // chrome changes, and a new id dropped the keyboard focus, so the arrows, Page Up/Down
        // and Escape did nothing in Read Mode until the reader clicked a page (#1772).
        ui.advance_cursor_after_rect(content);
        let resp = ui.interact(content, egui::Id::new("wordcraft_canvas"), Sense::click_and_drag());
        if let Some(tr) = scroll_target {
            ui.scroll_to_rect(Rect::from_min_size(ui.min_rect().min + tr.min.to_vec2(), tr.size()), None);
        }
        // Read Mode's neighbouring columns end right at the viewport's edges: keep their
        // shadows from showing there as hairlines.
        let clip = if app.session.view.read_mode { ui.clip_rect().shrink2(vec2(3.0, 0.0)) } else { ui.clip_rect() };
        let painter = ui.painter_at(clip);
        let ppp = ui.ctx().pixels_per_point();
        let max_tex = ui.ctx().input(|i| i.max_texture_side).min(wordcraft_render::MAX_SIDE as usize).max(1) as f32;
        let mut visible_tile_keys = HashSet::new();
        let mut rendered = 0;
        let t0 = crate::now_ms();
        let mut rects = Vec::with_capacity(geo.rects.len());
        let content_origin = ui.min_rect().min;
        // The object a move has taken off its page: the page is drawn again without it (or it
        // would be on the page where it was and under the pointer at once).
        let hidden = app.canvas.dragged_off_page();
        let view = view_key(app, dim_body, hidden.as_ref().map(|(_, p)| p));
        for (i, pr) in geo.rects.iter().enumerate() {
            let sr = pr.translate(content_origin.to_vec2());
            let Some(page) = layout.pages.get(i) else { continue };
            let (band_top, band_bot) = geo.bands.get(i).copied().unwrap_or((0.0, sr.height()));
            // A Web/Draft page can be arbitrarily tall. Shrinking the whole page into one GPU
            // texture makes the text blurry; split those pages into native-resolution tiles.
            let width_scale = (geo.scale * ppp).min(max_tex / page.w.max(1.0)).max(0.05);
            let tiled = page.h.clamp(1.0, 1e6) * width_scale > max_tex;
            let scale_px = if tiled { width_scale } else { width_scale.min(max_tex / page.h.clamp(1.0, 1e6)).max(0.05) };
            let tile_height_px = TILE_HEIGHT_PX.min(max_tex as usize).max(1);
            // Hide White Space shows only a band of the page; everything below paints into it.
            let band_of = |r: Rect| Rect::from_min_max(pos2(r.min.x - 4.0, r.min.y + band_top), pos2(r.max.x + 4.0, r.min.y + band_bot));
            let visible = band_of(sr).intersects(ui.clip_rect().expand(200.0));
            // Only pages on screen or with a texture need their key (#811).
            let cached = !tiled && app.canvas.textures.contains_key(&i);
            let key =
                if visible || cached { page_key(app, &layout, i, view, scale_px) ^ if tiled { (tile_height_px as u64) << 32 } else { 0 } } else { 0 };
            let mut fresh = cached && app.canvas.textures.get(&i).is_some_and(|(k, _)| *k == key);
            // The page a drag took an object off: render it this frame whatever the budget, or the
            // raster with the object still on it shows for a frame.
            let forced = hidden.as_ref().is_some_and(|(page, _)| *page == i);
            // Render before placing the page: a page re-rendered in this frame (a zoom step, an
            // edit) then sits on the pixel grid in this frame too, rather than a frame later.
            if visible && !tiled && !fresh && (forced || rendered < 2 || !app.canvas.textures.contains_key(&i) && rendered < 4) {
                let mut opts = page_render_options(app, dim_body);
                // Only on the page it is on: the `Pos` can't match an object of another page.
                opts.display.hide_object = hidden.as_ref().filter(|(page, _)| *page == i).map(|(_, p)| p.clone());
                let img = wordcraft_render::render_page(&app.session.doc, page, scale_px, &opts);
                let ci = page_image(&img);
                match app.canvas.textures.get_mut(&i) {
                    Some((k, tex)) => {
                        tex.set(ci, egui::TextureOptions::LINEAR);
                        *k = key;
                    }
                    None => {
                        let tex = ui.ctx().load_texture(format!("page{i}"), ci, egui::TextureOptions::LINEAR);
                        app.canvas.textures.insert(i, (key, tex));
                    }
                }
                rendered += 1;
                fresh = true;
            } else if visible && !tiled && !fresh {
                ui.ctx().request_repaint();
            }
            let current_scale = geo.scale * ppp;
            let visual_sr = if fresh && (scale_px - current_scale).abs() <= 0.0001_f32.max(current_scale.abs() * 0.0001) {
                app.canvas.textures.get(&i).map_or(sr, |(_, tex)| texel_aligned_rect(sr, tex.size_vec2(), ppp))
            } else {
                sr
            };
            rects.push(visual_sr);
            if !visible {
                continue;
            }
            let band = band_of(visual_sr);
            let painter = if band_top <= 0.0 && band_bot >= sr.height() {
                painter.clone()
            } else {
                painter.with_clip_rect(painter.clip_rect().intersect(band))
            };
            // Shadow and paper.
            painter.rect_filled(visual_sr.translate(vec2(0.0, 2.0)).expand(1.5), 1.0, t.page_shadow);
            painter.rect_filled(visual_sr, 0.0, if dark_page { Color32::from_gray(dark_paper) } else { Color32::WHITE });
            if tiled {
                // Render before painting to keep the frame sharp immediately after an edit or
                // zoom. Tiles are fixed to raster-pixel boundaries, independent of scrolling.
                app.canvas.textures.remove(&i);
                let total_px = (page.h.clamp(1.0, 1e6) * scale_px).ceil() as usize;
                let screen_per_raster_px = geo.scale / scale_px;
                let base = pos2((sr.min.x * ppp).round() / ppp, (sr.min.y * ppp).round() / ppp);
                for tile in visible_tiles(sr, ui.clip_rect().expand(200.0).intersect(band), geo.scale, scale_px, tile_height_px) {
                    let start_px = tile.saturating_mul(tile_height_px);
                    let height_px = total_px.saturating_sub(start_px).min(tile_height_px);
                    if height_px == 0 {
                        continue;
                    }
                    let id = (i, tile);
                    visible_tile_keys.insert(id);
                    let fresh = app.canvas.tiles.get(&id).is_some_and(|(k, _)| *k == key);
                    if !fresh && rendered < 4 {
                        let mut opts = page_render_options(app, dim_body);
                        // Only on the page it is on: the `Pos` can't match an object of another page.
                        opts.display.hide_object = hidden.as_ref().filter(|(page, _)| *page == i).map(|(_, p)| p.clone());
                        // The tiny subtraction avoids a 1px overshoot from round-tripping f32
                        // pixels through page points and render_area's ceil() conversion.
                        let img = wordcraft_render::render_area(
                            &app.session.doc,
                            page,
                            0.0,
                            start_px as f32 / scale_px,
                            page.w,
                            (height_px as f32 - 0.01).max(0.01) / scale_px,
                            scale_px,
                            &opts,
                        );
                        let ci = page_image(&img);
                        match app.canvas.tiles.get_mut(&id) {
                            Some((k, tex)) => {
                                tex.set(ci, egui::TextureOptions::LINEAR);
                                *k = key;
                            }
                            None => {
                                let tex = ui.ctx().load_texture(format!("page{i}-tile{tile}"), ci, egui::TextureOptions::LINEAR);
                                app.canvas.tiles.insert(id, (key, tex));
                            }
                        }
                        rendered += 1;
                    } else if !fresh {
                        ui.ctx().request_repaint();
                    }
                    if let Some((_, tex)) = app.canvas.tiles.get(&id) {
                        let rect = Rect::from_min_size(
                            pos2(base.x, base.y + start_px as f32 * screen_per_raster_px),
                            vec2(tex.size_vec2().x * screen_per_raster_px, height_px as f32 * screen_per_raster_px),
                        );
                        painter.image(tex.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                    }
                }
            } else if let Some((_, tex)) = app.canvas.textures.get(&i) {
                painter.image(tex.id(), visual_sr, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
            let page_scale = page_screen_scale(visual_sr, page, geo.scale);
            // Header/footer editing chrome.
            if let StoryRef::Part(id) = app.session.sel.focus.story {
                let sect_body = page.body;
                if page.header_story == Some(id) || page.footer_story == Some(id) {
                    let hy = visual_sr.min.y + sect_body.y * page_scale - 4.0;
                    let fy = visual_sr.min.y + sect_body.bottom() * page_scale + 4.0;
                    for (y, label) in [(hy, "Header"), (fy, "Footer")] {
                        dashed(&painter, pos2(visual_sr.min.x, y), pos2(visual_sr.max.x, y), Stroke::new(1.0, t.accent));
                        let tr = Rect::from_min_size(pos2(visual_sr.min.x + 2.0, if label == "Header" { y } else { y - 18.0 }), vec2(52.0, 18.0));
                        painter.rect_filled(tr, 2.0, t.checked);
                        painter.text(tr.center(), egui::Align2::CENTER_CENTER, tl!(label), regular(11.0), t.accent_text);
                    }
                }
            }
            // View › Gridlines: the drawing grid over the text area (Print Layout, on screen only).
            if app.session.view.gridlines && app.session.view.mode == wordcraft_layout::ViewMode::Print && !app.session.view.read_mode {
                let settings = &app.session.doc.settings;
                // A section with a document grid (`w:docGrid`) shows that grid: lines at the line
                // pitch and, for a character grid, columns at the character pitch.
                let sections = app.session.doc.sections();
                let sect = sections.get(page.section).map(|(_, s)| *s);
                let step = match sect.and_then(|s| s.grid_line_pitch().map(|lp| (s, lp))) {
                    Some((s, lp)) => {
                        let size = app.session.doc.styles.resolve_char(Some("Normal"), &Default::default()).size;
                        let cp = s.grid_char_pitch(size).map_or(f32::INFINITY, |cp| drawing_grid_step(cp, page_scale));
                        (cp, drawing_grid_step(lp, page_scale))
                    }
                    None => (drawing_grid_step(settings.grid_h, page_scale), drawing_grid_step(settings.grid_v, page_scale)),
                };
                let (xs, ys) = drawing_grid(page.body, step);
                let stroke = Stroke::new(1.0, t.blue.linear_multiply(0.22));
                let (x0, x1) = (visual_sr.min.x + page.body.x * page_scale, visual_sr.min.x + page.body.right() * page_scale);
                let (y0, y1) = (visual_sr.min.y + page.body.y * page_scale, visual_sr.min.y + page.body.bottom() * page_scale);
                for x in xs {
                    let sx = visual_sr.min.x + x * page_scale;
                    painter.line_segment([pos2(sx, y0), pos2(sx, y1)], stroke);
                }
                for y in ys {
                    let sy = visual_sr.min.y + y * page_scale;
                    painter.line_segment([pos2(x0, sy), pos2(x1, sy)], stroke);
                }
            }
            // Table Layout › View Gridlines: cell outlines for edges without visible borders (on screen only, #3432).
            if app.session.view.table_gridlines {
                let stroke = Stroke::new(0.5, t.blue.linear_multiply(0.6));
                for (a, b) in gridline_segments(page) {
                    painter.line_segment(
                        [
                            pos2(visual_sr.min.x + a.x * page_scale, visual_sr.min.y + a.y * page_scale),
                            pos2(visual_sr.min.x + b.x * page_scale, visual_sr.min.y + b.y * page_scale),
                        ],
                        stroke,
                    );
                }
            }
        }
        // Hide White Space: a thin line where one page ends and the next begins.
        for (i, pair) in rects.windows(2).enumerate() {
            let Some(&(_, bot)) = geo.bands.get(i) else { continue };
            if white_space_hidden(&geo.rects, &geo.bands) {
                let y = pair[0].min.y + bot;
                painter.rect_filled(Rect::from_min_max(pos2(pair[0].min.x, y), pos2(pair[0].max.x, y + SEAM)), 0.0, t.border_strong);
            }
        }
        if rendered > 0 {
            app.canvas.render_ms = crate::now_ms() - t0;
        }
        // Drop textures of pages that no longer exist, and of pages scrolled well out of view
        // (#811): scrolling through a long document kept every page it had shown in memory.
        let n = layout.pages.len();
        let clip = ui.clip_rect();
        let near = clip.expand2(vec2(clip.width(), clip.height() * TEXTURE_KEEP_SCREENS));
        app.canvas.textures.retain(|k, _| *k < n && geo.rects.get(*k).is_some_and(|r| r.translate(content_origin.to_vec2()).intersects(near)));
        app.canvas.tiles.retain(|id, _| visible_tile_keys.contains(id));
        app.canvas.page_rects = rects.clone();
        let view_rect = ui.clip_rect();
        if floating_comments(app) {
            // Its own layer, so presses on the card never reach the canvas under it.
            let ctx = ui.ctx().clone();
            egui::Area::new(egui::Id::new("floating_comment")).order(egui::Order::Foreground).fixed_pos(Pos2::ZERO).sense(Sense::hover()).show(
                &ctx,
                |aui| {
                    aui.set_clip_rect(view_rect);
                    let ap = aui.painter().clone();
                    balloons(app, aui, &ap, &rects, &layout, geo.scale, view_rect);
                },
            );
        } else {
            balloons(app, ui, &painter, &rects, &layout, geo.scale, view_rect);
        }
        // Find › Reading Highlight.
        let marks: Vec<(Pos, Pos)> = app.session.find_highlights().iter().take(5000).cloned().collect();
        for (a, b) in &marks {
            for (pi, r) in layout.selection_rects(&app.session.doc, a, b, app.session.page_hint) {
                if let Some(pr) = rects.get(pi) {
                    let scale = layout.pages.get(pi).map_or(geo.scale, |page| page_screen_scale(*pr, page, geo.scale));
                    let hr = Rect::from_min_size(pos2(pr.min.x + r.x * scale, pr.min.y + r.y * scale), vec2(r.w * scale, r.h * scale));
                    painter.rect_filled(hr, 0.0, t.find_highlight);
                }
            }
        }
        // Selection (a selected object shows its frame instead): whole table cells shade the
        // cells (an empty one too), a column selection each row's piece, text running into or
        // across a table the whole cells of the rows it takes.
        let selected: Vec<_> = if crate::objects::selected(app).is_some() {
            Vec::new()
        } else if let Some(range) = app.session.cell_range() {
            wordcraft_engine::cmd::table_mouse::cell_rects(&layout, &app.session.doc, range)
        } else if !app.session.sel.is_collapsed() {
            match app.session.column_segments() {
                Some(segs) => segs.iter().flat_map(|(a, b)| layout.selection_rects(&app.session.doc, a, b, app.session.page_hint)).collect(),
                None => {
                    let (a, b) = app.session.sel.ordered();
                    wordcraft_engine::cmd::table_mouse::selection_rects(&layout, &app.session.doc, &a, &b, app.session.page_hint)
                }
            }
        } else {
            Vec::new()
        };
        let visible_clip = ui.clip_rect();
        let mut screen_rects: Vec<Rect> = Vec::with_capacity(selected.len());
        for (pi, r) in selected {
            if let Some(pr) = rects.get(pi) {
                let scale = layout.pages.get(pi).map_or(geo.scale, |page| page_screen_scale(*pr, page, geo.scale));
                let sr = Rect::from_min_size(pos2(pr.min.x + r.x * scale, pr.min.y + r.y * scale), vec2(r.w * scale, r.h * scale));
                painter.rect_filled(sr, 0.0, t.selection);
                screen_rects.push(sr);
            }
        }
        // Anchor only to visible selection geometry. A selection can span pages, and its
        // document-first line may be scrolled offscreen; using it would pin the toolbar to an
        // old screen position unrelated to the visible selection.
        app.canvas.mini_anchor = crate::mini_toolbar::visible_anchor(screen_rects, visible_clip);
        // Content controls: the frame of the one the caret is in (all of them in Design Mode).
        crate::content_controls::paint(app, &painter, &t, &layout, &rects, geo.scale);
        // Read Aloud: the sentence being spoken.
        if let Some((a, b)) = crate::read_aloud::highlight(app) {
            for (pi, r) in layout.selection_rects(&app.session.doc, &a, &b, app.session.page_hint) {
                if let Some(pr) = rects.get(pi) {
                    let sr =
                        Rect::from_min_size(pos2(pr.min.x + r.x * geo.scale, pr.min.y + r.y * geo.scale), vec2(r.w * geo.scale, r.h * geo.scale));
                    painter.rect_filled(sr, 0.0, t.accent.gamma_multiply(0.16));
                    painter.hline(sr.x_range(), sr.max.y - 0.5, egui::Stroke::new(1.5, t.accent));
                }
            }
        }
        // Caret.
        let focused = resp.has_focus() || app.canvas.focused;
        // After an automatic change, the web's text agent starts afresh (`keys::note_automatic_change`).
        // Only there: on X11 an interrupt recreates the input context and fcitx drops later keys (#1169).
        let ime_reset = std::mem::take(&mut app.canvas.ime_reset) && cfg!(target_arch = "wasm32") && app.canvas.ime_preedit.is_empty();
        // Editing an equation: shade it and draw the caret inside it.
        let mut math_caret = false;
        if let Some(m) = app.session.math.clone()
            && let Some((pi, ex, base, ml)) = layout.equation_geom(&m.at, app.session.page_hint)
            && let Some(pr) = rects.get(pi)
        {
            math_caret = true;
            let s = geo.scale;
            let zone = Rect::from_min_max(
                pos2(pr.min.x + ex * s - 2.0, pr.min.y + (base - ml.ascent) * s - 2.0),
                pos2(pr.min.x + (ex + ml.width) * s + 2.0, pr.min.y + (base + ml.descent) * s + 2.0),
            );
            painter.rect_filled(zone, 2.0, Color32::from_black_alpha(16));
            if let Some(slot) = ml.slot(&m.pos.path, m.pos.off) {
                let x = (pr.min.x + (ex + slot.x) * s).round() + 0.5;
                let y0 = pr.min.y + (base - slot.y - slot.a) * s;
                let y1 = pr.min.y + (base - slot.y + slot.d) * s;
                let since = crate::now_ms() - app.canvas.caret_visible_since;
                // The caret glides and fades like Word's (`caret_glide`).
                let on = ((since / 530.0) as u64).is_multiple_of(2);
                let look = crate::caret_glide::look(app, ui, content_origin, &geo, [pos2(x, y0), pos2(x, y1)], focused, since, on);
                if look.opacity > 0.0 && focused {
                    let caret_color = caret_color_at(app, &layout, pi, ex + slot.x, base - slot.y + (slot.d - slot.a) / 2.0, view, dim_body);
                    painter.line_segment(look.bar, Stroke::new(1.5, caret_color.gamma_multiply(look.opacity)));
                }
                if focused {
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(530 - (since as u64 % 530)));
                    let cr = Rect::from_min_max(pos2(x, y0), pos2(x + 1.0, y1));
                    ui.ctx().output_mut(|o| {
                        o.ime = Some(egui::output::IMEOutput {
                            rect: cr,
                            cursor_rect: cr,
                            purpose: Default::default(),
                            should_interrupt_composition: ime_reset,
                        });
                    });
                }
            }
        }
        if !math_caret
            && let Some(c) = layout.caret_on(&app.session.sel.focus, app.session.page_hint)
            && let Some(pr) = rects.get(c.page)
        {
            let scale = layout.pages.get(c.page).map_or(geo.scale, |page| page_screen_scale(*pr, page, geo.scale));
            let x = pr.min.x + c.x * scale;
            let y0 = pr.min.y + c.top * scale;
            let y1 = y0 + c.height * scale;
            let since = crate::now_ms() - app.canvas.caret_visible_since;
            let on = ((since / 530.0) as u64).is_multiple_of(2);
            // The caret contrasts with what lies under it, like Word's inverted caret (#299):
            // worked out only when something is drawn in it.
            let caret_color = |app: &mut WordApp| caret_color_at(app, &layout, c.page, c.x + c.width / 2.0, c.top + c.height / 2.0, view, dim_body);
            let bar = if c.width > 0.0 {
                // Turned text (a table cell's text direction): the caret lies across the page.
                [pos2(x, y0.round() + 0.5), pos2(x + c.width * scale, y0.round() + 0.5)]
            } else {
                [pos2(x.round() + 0.5, y0), pos2(x.round() + 0.5, y1)]
            };
            // The caret glides and fades like Word's (`caret_glide`).
            let shown = app.session.sel.is_collapsed() && focused;
            let look = crate::caret_glide::look(app, ui, content_origin, &geo, bar, shown, since, on);
            if shown && look.opacity > 0.0 {
                painter.line_segment(look.bar, Stroke::new(1.5, caret_color(app).gamma_multiply(look.opacity)));
            }
            if focused {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(530 - (since as u64 % 530)));
            }
            // IME candidate window placement.
            let cr = Rect::from_min_max(pos2(x, y0), pos2(x + 1.0, y1));
            if focused {
                ui.ctx().output_mut(|o| {
                    o.ime = Some(egui::output::IMEOutput {
                        rect: cr,
                        cursor_rect: cr,
                        purpose: Default::default(),
                        should_interrupt_composition: ime_reset,
                    });
                });
            }
            if !app.canvas.ime_preedit.is_empty() {
                // The composition is interface text, but it may be in a script the interface fonts lack
                // (Bangla, Thai ...): borrow the document fonts' fallback faces, or it draws as boxes (#565).
                let new = crate::theme::faces_for_preedit(
                    &app.canvas.ime_preedit,
                    &app.canvas.ime_faces,
                    |c| (c as u32) < 0x250,
                    |c| wordcraft_fonts::FontDb::global().fallback_for(c, u32::MAX),
                );
                if !new.is_empty() {
                    app.canvas.ime_faces.extend(new);
                    crate::theme::install_fonts_language_extra(
                        ui.ctx(),
                        app.fonts_hans,
                        app.fonts_korean,
                        app.fonts_system_cjk,
                        &app.canvas.ime_faces,
                    );
                    ui.ctx().request_repaint();
                }
                let caret_color = caret_color(app);
                let g = painter.text(pos2(x, y1), egui::Align2::LEFT_BOTTOM, &app.canvas.ime_preedit, regular(c.height * scale * 0.8), caret_color);
                painter.line_segment([pos2(g.min.x, g.max.y), pos2(g.max.x, g.max.y)], Stroke::new(1.0, caret_color));
            }
        }
        crate::objects::paint(app, &painter, &t, &layout, &rects, geo.scale);
        crate::dialogs_smart_art::frame_button(app, ui.ctx(), &layout, &rects, geo.scale, ui.clip_rect());
        crate::ink::paint(app, &painter, &rects, &layout, geo.scale);
        crate::table_pen::paint(app, &painter, &t, &layout, &rects, geo.scale);
        crate::table_resize::paint(app, &painter, &t, &layout, &rects, geo.scale);
        crate::table_mouse::paint(app, &painter, &t, &layout, &rects, geo.scale);
        (resp, rects)
    });
    app.canvas.scroll_offset = out.state.offset;
    scrollbar_page_tip(app, ui, out.id, &geo.rects, &geo.bands, layout.pages.len());
    crate::ink::replay_bar(app, ui, out.inner_rect);
    app.canvas.scroll_max = (out.content_size - out.inner_rect.size()).max(egui::Vec2::ZERO);
    if app.session.view.read_mode {
        let step = app.session.view.read_width * geo.scale + GAP;
        if step.is_finite() && step > 0.0 {
            let page = (app.canvas.scroll_offset.x / step).round().max(0.0) as usize;
            app.canvas.read_first_visible = reading_page_start(&layout, page.min(layout.pages.len().saturating_sub(1)));
        }
    }
    // The viewport barely moves between frames; the auto-scroll decides this frame's scroll before
    // the scroll area is built, so it reads last frame's viewport.
    app.canvas.viewport = Some(out.inner_rect);
    let (resp, rects) = out.inner;
    // A click on the page leaves the selected comment balloon.
    if app.canvas.balloon.is_some()
        && ui.input(|i| i.pointer.any_pressed())
        && resp.contains_pointer()
        && !ui.input(|i| i.pointer.latest_pos()).is_some_and(|p| over_balloon(app, p))
    {
        deselect_balloon(app);
    }
    // Space and Enter also set `Response::clicked` on a focused click-sensing widget
    // (egui's fake primary click). `request_focus` always interrupts IME; on X11 that
    // destroys the XIM context and fcitx then drops every later key (#1169). A pointer
    // click, an accessibility click, or a drag still takes focus, including a click on
    // a canvas that already has it, so a composition commits. `want_focus` focuses only
    // while the canvas does not, and does not interrupt an editor that already has it.
    let keyboard_click = ui.memory(|m| m.has_focus(resp.id)) && ui.input(|i| i.key_pressed(egui::Key::Space) || i.key_pressed(egui::Key::Enter));
    let pointer_click = resp.clicked_by(egui::PointerButton::Primary);
    let accesskit_click = resp.clicked() && !pointer_click && !keyboard_click;
    let focus_click = pointer_click || accesskit_click || resp.drag_started();
    if focus_click || (app.canvas.want_focus && !resp.has_focus()) {
        resp.request_focus();
    }
    if focus_click || app.canvas.want_focus {
        app.canvas.want_focus = false;
    }
    app.canvas.widget_id = Some((resp.id, ui.ctx().cumulative_pass_nr()));
    if resp.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(resp.id, egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true })
        });
    }
    app.canvas.focused = resp.has_focus();
    // Screen readers: the document under the canvas, with the caret (#488).
    crate::a11y::expose(app, ui.ctx(), resp.id, &layout, &rects, area);
    // The buttons that start or stop middle-click scrolling don't also click the page.
    let middle_gesture = app.canvas.auto_scroll.blocks_input();
    // Double-click the space between two pages (or the line between them) to hide or show it.
    if resp.double_clicked()
        && app.session.view.mode == wordcraft_layout::ViewMode::Print
        && !app.session.view.read_mode
        && let Some(p) = resp.interact_pointer_pos()
        && on_page_gap(&rects, &geo.bands, p)
    {
        let _ = app.run("view.hideWhiteSpace", json!({"value": !app.session.view.hide_white_space}));
    } else
    // Draw Table / Eraser own the mouse while on (no caret moves); else the usual editing.
    if !middle_gesture && !crate::table_pen::pointer(app, ui, &resp, &rects, &layout, geo.scale) {
        mouse(app, ui, &resp, &rects, &layout, geo.scale);
    }
    // A click on a check box ticks it; on a list's button opens the list.
    if !middle_gesture {
        crate::content_controls::clicks(app, &resp);
    }
    let secondary_clicked = resp.secondary_clicked() && !middle_gesture;
    // Selected table cells: a right-click off them drops them, even between the selection's ends
    // (beside a selected column), so the menu acts on the cell clicked.
    if secondary_clicked
        && let Some(range) = app.session.cell_range()
        && let Some(p) = resp.interact_pointer_pos()
        && let Some((page, x, y)) = page_at(&rects, &layout, geo.scale, p)
    {
        let at = wordcraft_geom::Point::new(x, y);
        let on_cells =
            wordcraft_engine::cmd::table_mouse::cell_rects(&layout, &app.session.doc, range).iter().any(|(pi, r)| *pi == page && r.contains(at));
        if !on_cells && let Some(pos) = layout.hit(page, x, y, app.session.sel.focus.story) {
            app.session.sel = wordcraft_engine::Selection::caret(pos);
        }
    }
    // Right-click: move the caret there (unless inside the selection), then the context menu.
    // Right-click in an equation puts the caret there and opens the equation menu.
    if secondary_clicked
        && let Some(p) = resp.interact_pointer_pos()
        && let Some((page, x, y)) = page_at(&rects, &layout, geo.scale, p)
    {
        match layout.equation_hit(page, x, y, app.session.sel.focus.story) {
            Some((at, inner)) => {
                app.session.sel = wordcraft_engine::Selection::caret(at);
                let _ = app.run("equation.edit", json!({"pos": serde_json::to_value(&inner).unwrap_or_default()}));
            }
            None if app.session.math.is_some() => {
                let _ = app.run("equation.exit", json!({}));
            }
            None => {}
        }
    }
    // Right-click on a picture, shape or text box selects it (its menu offers Wrap Text).
    if secondary_clicked
        && app.session.math.is_none()
        && let Some(p) = resp.interact_pointer_pos()
        && let Some((page, x, y)) = page_at(&rects, &layout, geo.scale, p)
    {
        if crate::objects::select_at(app, &layout, &rects, geo.scale, p) {
            app.canvas.context_issue = None;
            app.canvas.context_synonyms = None;
        } else if let Some(pos) = layout.hit(page, x, y, app.session.sel.focus.story) {
            let (a, b) = app.session.sel.ordered();
            if !(a <= pos && pos <= b) || app.session.sel.is_collapsed() {
                app.session.sel = wordcraft_engine::Selection::caret(pos);
            }
            context_suggestions(app);
        }
    }
    // Shift+F10 opens the same menu below the caret, for the selection or the word there (#821).
    let from_keys = std::mem::take(&mut app.canvas.context_menu_from_keys);
    if from_keys {
        context_suggestions(app);
        app.canvas.context_menu_at = caret_screen(app).map(|(p, h)| p + egui::vec2(0.0, h));
    } else if secondary_clicked {
        app.canvas.context_menu_at = resp.interact_pointer_pos();
    }
    let open = if secondary_clicked || from_keys {
        Some(egui::SetOpenCommand::Bool(true))
    } else if resp.clicked() {
        Some(egui::SetOpenCommand::Bool(false))
    } else {
        None
    };
    let menu = egui::Popup::menu(&resp).open_memory(open);
    let menu = match app.canvas.context_menu_at {
        Some(p) => menu.at_position(p),
        None => menu.at_pointer_fixed(),
    };
    menu.show(|ui| context_menu(app, ui));
    // Stand down while the context menu owns the pointer so the two never double up; the open
    // state also covers the click that dismisses the menu.
    app.canvas.context_menu_open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
    if let Some(c) = crate::ink::cursor(app).filter(|_| resp.hovered() || app.canvas.ink.is_some()) {
        ui.ctx().set_cursor_icon(c);
    } else if resp.hovered() || app.canvas.obj_drag.is_some() {
        let latest = ui.input(|i| i.pointer.latest_pos());
        let over_object = latest.and_then(|p| crate::objects::cursor(app, &layout, &rects, geo.scale, p));
        // The selection bar: Word shows a right-pointing arrow there; egui has none, so the
        // plain arrow stands in (#856).
        let in_bar = app.session.sel.focus.story == StoryRef::Body
            && (app.canvas.unit_drag.as_ref().is_some_and(|d| d.unit == "line")
                || latest.and_then(|p| page_at(&rects, &layout, geo.scale, p)).is_some_and(|(pg, x, y)| layout.selection_bar_at(pg, x, y).is_some()));
        let fallback = if in_bar { egui::CursorIcon::Default } else { egui::CursorIcon::Text };
        ui.ctx().set_cursor_icon(over_object.unwrap_or(fallback));
    }
    crate::table_resize::cursor(app, ui, &resp, &layout, &rects, geo.scale);
    crate::table_mouse::cursor(app, ui, &resp, &layout, &rects, geo.scale);
    crate::table_pen::cursor(app, ui, &resp);
    app.canvas.auto_scroll.paint(ui, area);
    let _ = origin;
    if let (Some(h), Some(v)) = (hruler, vruler) {
        rulers(app, ui, h, v, &rects, &layout, geo.scale);
    }
    crate::mini_toolbar::track_dismissal(app, ui.ctx(), area);
    if let Some(sel) = app.canvas.mini_anchor
        && app.ui.mini_toolbar
    {
        crate::mini_toolbar::show(app, ui.ctx(), sel, out.inner_rect);
    }
    if app.session.view.read_mode {
        // Fixed navigation chrome, independent of the horizontally moving columns.
        let step = app.session.view.read_width * app.canvas.scale + GAP;
        let current = if step > 0.0 { (app.canvas.scroll_offset.x / step).round() as usize + 1 } else { 1 };
        let total = layout.pages.len();
        let footer = Rect::from_min_size(pos2(area.max.x - 260.0, area.max.y - 38.0), vec2(250.0, 32.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(footer), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui.add_enabled(app.canvas.scroll_offset.x > 0.5, egui::Button::new("‹")).on_hover_text(tl!("Previous Page")).clicked() {
                        turn_read_page(app, -1.0);
                    }
                    ui.label(format!("{} / {}", current.min(total.max(1)), total));
                    if ui
                        .add_enabled(app.canvas.scroll_offset.x + 0.5 < app.canvas.scroll_max.x, egui::Button::new("›"))
                        .on_hover_text(tl!("Next Page"))
                        .clicked()
                    {
                        turn_read_page(app, 1.0);
                    }
                    if ui.button(tl!("Edit Document")).clicked() {
                        let _ = app.run("view.printLayout", json!({}));
                    }
                });
            });
        });
    }
}

/// Comment balloons in the markup area right of each page, joined to their anchors, with each
/// comment's replies under it. Clicking a balloon selects it, like Word: its text becomes editable
/// in place, with Reply, Resolve and Delete (the same commands as the Comments pane).
fn balloons(app: &mut WordApp, ui: &mut Ui, painter: &egui::Painter, rects: &[Rect], layout: &DocLayout, scale: f32, view: Rect) {
    app.canvas.balloon_rects.clear();
    let mw = markup_width(app);
    let float = floating_comments(app);
    if app.canvas.balloon.is_some_and(|id| (mw <= 0.0 && !float) || !app.session.doc.comments.contains_key(&id)) {
        deselect_balloon(app);
    }
    if mw <= 0.0 && !float {
        return;
    }
    let t = Tokens::get(ui.ctx());
    let clip = view;
    let only_shown = app.session.prefs.markup.comment_display == CommentDisplay::Selected;
    let shown = shown_comment(app);
    // Replies hang under the comment they answer rather than getting balloons of their own.
    let is_reply = |c: &wordcraft_doc::Comment| c.parent.is_some_and(|p| app.session.doc.comments.contains_key(&p));
    let mut replies: HashMap<u32, Vec<u32>> = HashMap::new();
    for (id, c) in &app.session.doc.comments {
        if let Some(p) = c.parent.filter(|_| is_reply(c)) {
            replies.entry(p).or_default().push(*id);
        }
    }
    // (page, anchor x, anchor y, item) for each anchored, unresolved-or-not comment, each
    // tracked formatting change (Word's default shows those in balloons too) and, when revisions
    // go in balloons, each tracked deletion.
    let mut by_page: HashMap<usize, Vec<(f32, f32, Balloon, Pos)>> = HashMap::new();
    let m = &app.session.prefs.markup;
    let comments = if m.comments { wordcraft_engine::cmd::review::comment_list(&app.session) } else { Vec::new() };
    for (id, pos) in comments {
        let Some(pos) = pos else { continue };
        if app.session.doc.comments.get(&id).is_some_and(is_reply) || (only_shown && shown != Some(id)) {
            continue;
        }
        let Some(c) = layout.caret_on(&pos, app.session.page_hint) else { continue };
        by_page.entry(c.page).or_default().push((c.x, c.top + c.height, Balloon::Comment(id), pos));
    }
    let formats = if m.formatting { wordcraft_engine::cmd::review::format_changes(&app.session) } else { Vec::new() };
    for (pos, author, props) in formats.into_iter().take(500) {
        let Some(c) = layout.caret_on(&pos, app.session.page_hint) else { continue };
        let what = crate::panes::describe_props(&props).join(", ");
        let text = if what.is_empty() { tl!("Formatted").to_string() } else { format!("{}: {what}", tl!("Formatted")) };
        by_page.entry(c.page).or_default().push((c.x, c.top + c.height, Balloon::Format(author, text), pos));
    }
    // Each end of a tracked move.
    let moves = if m.insertions_deletions { wordcraft_engine::cmd::review::move_changes(&app.session) } else { Vec::new() };
    for (pos, author, from) in moves.into_iter().take(500) {
        let Some(c) = layout.caret_on(&pos, app.session.page_hint) else { continue };
        let text = if from { tl!("Moved from") } else { tl!("Moved to") }.to_string();
        by_page.entry(c.page).or_default().push((c.x, c.top + c.height, Balloon::Format(author, text), pos));
    }
    // Show revisions in balloons: each tracked deletion, taken out of the text, at its place.
    let deletions = if app.session.revisions_in_balloons() { wordcraft_engine::cmd::review::deletion_balloons(&app.session) } else { Vec::new() };
    for d in deletions {
        let Some(c) = layout.caret_on(&d.at, app.session.page_hint) else { continue };
        let text = format!("{}: {}", tl!("Deleted"), d.text);
        by_page.entry(c.page).or_default().push((c.x, c.top + c.height, Balloon::Format(d.author, text), d.at));
    }
    let palette = t.author_colors;
    let leaders = t.leader_colors;
    let mut authors: Vec<String> = Vec::new();
    let mut clicked: Option<(u32, Pos)> = None;
    // The markup area extends each page.
    for (pi, pr) in rects.iter().enumerate() {
        let page_scale = layout.pages.get(pi).map_or(scale, |page| page_screen_scale(*pr, page, scale));
        let area = Rect::from_min_max(pos2(pr.max.x, pr.min.y), pos2(pr.max.x + mw * page_scale, pr.max.y));
        if mw > 0.0 && area.intersects(clip) {
            painter.rect_filled(area, 0.0, t.markup_area);
            painter.line_segment([area.left_top(), area.left_bottom()], Stroke::new(1.0, t.markup_edge));
        }
    }
    let mut pages: Vec<usize> = by_page.keys().copied().collect();
    pages.sort_unstable();
    for pi in pages {
        let Some(list) = by_page.get_mut(&pi) else { continue };
        let Some(pr) = rects.get(pi) else { continue };
        if !pr.expand(400.0).intersects(clip) {
            continue;
        }
        list.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.total_cmp(&b.0)));
        let page_scale = layout.pages.get(pi).map_or(scale, |page| page_screen_scale(*pr, page, scale));
        // Beside the page in the column; floating, beside it when the view has room, else over its edge.
        let (x0, w, over_page) = if mw > 0.0 {
            (pr.max.x + 10.0, (mw * page_scale - 20.0).max(60.0), false)
        } else {
            let w = (FLOAT_WIDTH * page_scale - 20.0).max(60.0);
            let beside = pr.max.x + 10.0;
            if beside + w <= view.max.x - 8.0 { (beside, w, false) } else { ((view.max.x - w - 8.0).max(view.min.x + 8.0), w, true) }
        };
        let mut next_y = pr.min.y;
        for (ax, ay, item, pos) in list.iter() {
            let id = match item {
                Balloon::Comment(id) => id,
                Balloon::Format(author, text) => {
                    // A read-only card: who formatted, and how.
                    let author = author_name(author);
                    let ai = authors.iter().position(|a| *a == author).unwrap_or_else(|| {
                        authors.push(author.clone());
                        authors.len() - 1
                    });
                    let color = palette.get(ai % palette.len()).copied().unwrap_or(t.blue);
                    let fs = (11.0 * page_scale / PX_PER_PT).clamp(8.0, 16.0);
                    let anchor = pos2(pr.min.x + ax * page_scale, pr.min.y + ay * page_scale);
                    let top = (anchor.y - 12.0).max(next_y);
                    let head = painter.layout(author, semibold(fs), t.text, w - 16.0);
                    let body = painter.layout(text.clone(), regular(fs), t.text_dim, w - 16.0);
                    let card = Rect::from_min_size(pos2(x0, top), vec2(w, head.size().y + body.size().y + 16.0));
                    next_y = card.max.y + 6.0;
                    if !card.intersects(clip) {
                        continue;
                    }
                    let lead = Stroke::new(1.0, color.linear_multiply(0.7));
                    let on_page = Stroke::new(1.0, leaders.get(ai % leaders.len()).copied().unwrap_or(color).linear_multiply(0.7));
                    dashed(painter, anchor, pos2(pr.max.x, anchor.y), on_page);
                    painter.line_segment([pos2(pr.max.x, anchor.y), pos2(x0, top + 10.0)], lead);
                    card_shapes(painter, &t, card, color, false, None);
                    let y = card.min.y + 6.0;
                    let hh = head.size().y;
                    painter.galley(pos2(card.min.x + 10.0, y), head, t.text);
                    painter.galley(pos2(card.min.x + 10.0, y + hh + 4.0), body, t.text_dim);
                    continue;
                }
            };
            let Some(c) = app.session.doc.comments.get(id) else { continue };
            let resolved = c.resolved;
            let author = author_name(&c.author);
            let ai = authors.iter().position(|a| *a == author).unwrap_or_else(|| {
                authors.push(author.clone());
                authors.len() - 1
            });
            let color = palette.get(ai % palette.len()).copied().unwrap_or(t.blue);
            let fs = (11.0 * page_scale / PX_PER_PT).clamp(8.0, 16.0);
            let thread: Vec<u32> = replies.get(id).cloned().unwrap_or_default();
            let anchor = pos2(pr.min.x + ax * page_scale, pr.min.y + ay * page_scale);
            // Over the page the card goes under the commented line, not on it.
            let top = (anchor.y + if over_page { 4.0 } else { -12.0 }).max(next_y);
            let active = app.canvas.balloon == Some(*id);
            // Lay out a read-only balloon's text: the comment, then each reply under a rule.
            let mut lines: Vec<(std::sync::Arc<egui::Galley>, f32)> = Vec::new();
            let card = if active {
                Rect::from_min_size(pos2(x0, top), vec2(w, app.canvas.balloon_h.max(24.0)))
            } else {
                let dim = |r: bool| if r { t.text_dim } else { t.text };
                lines.push((balloon_text(painter, author, semibold(fs), t.text, w - 16.0), 0.0));
                let body = app.session.doc.plain_text(StoryRef::Part(c.part));
                lines.push((balloon_text(painter, body.trim().to_string(), regular(fs), dim(resolved), w - 16.0), 4.0));
                for rid in &thread {
                    let Some(r) = app.session.doc.comments.get(rid) else { continue };
                    lines.push((balloon_text(painter, author_name(&r.author), semibold(fs), t.text, w - 16.0), 9.0));
                    let text = app.session.doc.plain_text(StoryRef::Part(r.part));
                    lines.push((balloon_text(painter, text.trim().to_string(), regular(fs), dim(resolved), w - 16.0), 4.0));
                }
                let h = lines.iter().map(|(g, gap)| g.size().y + gap).sum::<f32>() + 12.0;
                Rect::from_min_size(pos2(x0, top), vec2(w, h))
            };
            if !card.intersects(clip) {
                next_y = card.max.y + 6.0;
                continue;
            }
            let selected = active || (app.session.sel.focus.path == pos.path && app.session.sel.focus.story == pos.story);
            // Leader: from the anchor along the text to the page edge, then to the card.
            let lead = Stroke::new(if selected { 1.5 } else { 1.0 }, color.linear_multiply(if selected { 1.0 } else { 0.7 }));
            if !over_page {
                let on_page = Stroke::new(
                    lead.width,
                    leaders.get(ai % leaders.len()).copied().unwrap_or(color).linear_multiply(if selected { 1.0 } else { 0.7 }),
                );
                dashed(painter, anchor, pos2(pr.max.x, anchor.y), on_page);
                painter.line_segment([pos2(pr.max.x, anchor.y), pos2(x0, top + 10.0)], lead);
            }
            let card = if active {
                active_balloon(app, ui, painter, *id, &thread, card, fs, color)
            } else {
                card_shapes(painter, &t, card, color, selected, None);
                let mut y = card.min.y + 6.0;
                for (i, (g, gap)) in lines.into_iter().enumerate() {
                    y += gap;
                    if i >= 2 && i % 2 == 0 {
                        // A reply starts: a hairline between it and what it answers.
                        painter.hline(card.min.x + 10.0..=card.max.x - 8.0, y - gap / 2.0, Stroke::new(1.0, t.border));
                    }
                    let h = g.size().y;
                    painter.galley(pos2(card.min.x + 10.0, y), g, t.text);
                    y += h;
                }
                let r = ui.interact(card, ui.id().with(("balloon", *id)), Sense::click());
                if r.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if r.clicked() {
                    clicked = Some((*id, pos.clone()));
                }
                card
            };
            next_y = card.max.y + 6.0;
            app.canvas.balloon_rects.push((*id, card));
        }
    }
    if let Some((id, p)) = clicked {
        select_balloon(app, id);
        app.session.sel = wordcraft_engine::Selection::caret(p);
    }
}

/// What a balloon in the markup area shows.
enum Balloon {
    Comment(u32),
    /// A tracked formatting change, move or deletion: its author and "Formatted: …" /
    /// "Moved from" / "Deleted: …".
    Format(String, String),
}

fn author_name(a: &str) -> String {
    if a.is_empty() { tl!("Author").to_string() } else { a.to_string() }
}

/// A balloon card's background, border and author-colour stripe; `slot` paints them under
/// widgets added before the card's size was known.
fn card_shapes(painter: &egui::Painter, t: &Tokens, card: Rect, color: Color32, selected: bool, slot: Option<egui::layers::ShapeIdx>) {
    let shapes = vec![
        egui::Shape::rect_filled(card.translate(vec2(0.0, 1.0)), 4.0, t.page_shadow),
        egui::Shape::rect_filled(card, 4.0, if selected { t.checked } else { t.balloon }),
        egui::Shape::rect_stroke(card, 4.0, Stroke::new(if selected { 1.5 } else { 1.0 }, color), egui::StrokeKind::Inside),
        egui::Shape::rect_filled(Rect::from_min_size(card.min, vec2(4.0, card.height())), egui::CornerRadius { nw: 4, sw: 4, ne: 0, se: 0 }, color),
    ];
    match slot {
        Some(i) => painter.set(i, egui::Shape::Vec(shapes)),
        None => {
            painter.extend(shapes);
        }
    }
}

/// Does `text` hold right-to-left letters (Arabic, Hebrew, Syriac, Thaana, N'Ko …)?
fn has_rtl(text: &str) -> bool {
    text.chars().any(|c| matches!(unicode_bidi::bidi_class(c), unicode_bidi::BidiClass::R | unicode_bidi::BidiClass::AL))
}

/// The row `line` of paragraph `p` of `para` in display order, for egui: the bidi runs left to
/// right as they are shown, and inside a right-to-left run its words reversed. The letters of each
/// word stay in logical order, because egui's shaper already runs an Arabic word right to left.
fn visual_row(info: &unicode_bidi::BidiInfo, p: &unicode_bidi::ParagraphInfo, para: &str, line: std::ops::Range<usize>) -> String {
    // `visual_runs` indexes the line's first byte: an empty line (an empty last row) would panic.
    if line.start >= line.end || line.end > p.range.end {
        return String::new();
    }
    let (levels, runs) = info.visual_runs(p, line);
    let mut out = String::new();
    for run in runs {
        let rtl = levels.get(run.start).is_some_and(|l| l.is_rtl());
        // Runs lie on character boundaries; a missing slice is skipped, never a panic.
        let Some(piece) = para.get(run) else { continue };
        if rtl {
            let mut words: Vec<&str> = piece.split_inclusive(char::is_whitespace).collect();
            words.reverse();
            for w in words {
                // The space that followed a word now goes before it.
                let word = w.trim_end_matches(char::is_whitespace);
                out.push_str(w.get(word.len()..).unwrap_or_default());
                out.extend(word.chars().map(mirrored));
            }
        } else {
            out.push_str(piece);
        }
    }
    out
}

/// `c` as drawn in a right-to-left run: brackets face the other way (Unicode's Bidi_Mirrored
/// pairs that interface text uses), since egui draws the character it is given.
fn mirrored(c: char) -> char {
    match c {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '{' => '}',
        '}' => '{',
        '<' => '>',
        '>' => '<',
        '«' => '»',
        '»' => '«',
        '‹' => '›',
        '›' => '‹',
        _ => c,
    }
}

/// A read-only balloon's text, wrapped to `width`. egui joins Arabic letters but places them left
/// to right, so a right-to-left comment read its words backwards. Each wrapped row is put into
/// display order (Unicode bidi, per paragraph) and a right-to-left paragraph's rows are set against
/// the right edge. Text without right-to-left letters is laid out exactly as before.
fn balloon_text(painter: &egui::Painter, text: String, font: egui::FontId, color: Color32, width: f32) -> std::sync::Arc<egui::Galley> {
    if !has_rtl(&text) {
        return painter.layout(text, font, color, width);
    }
    let format = egui::TextFormat::simple(font.clone(), color);
    let mut job = egui::text::LayoutJob::default();
    let mut rows: Vec<(String, bool)> = Vec::new();
    for para in text.split('\n') {
        let info = unicode_bidi::BidiInfo::new(para, None);
        if info.paragraphs.is_empty() {
            rows.push((String::new(), false));
        }
        for p in &info.paragraphs {
            let rtl = p.level.is_rtl();
            // Wrap in logical order at spaces, by the words' widths (the order doesn't change a word's
            // width), then put each row in display order. egui's own rows can't be used: it draws a
            // lam-alef pair as one glyph, so its glyph count isn't the character count.
            let mut start = p.range.start;
            let mut end = start;
            let mut used = 0.0;
            for word in para.get(p.range.clone()).unwrap_or_default().split_inclusive(char::is_whitespace) {
                let w = painter.layout_no_wrap(word.trim_end().to_string(), font.clone(), color).size().x;
                let gap = painter.layout_no_wrap(word.get(word.trim_end().len()..).unwrap_or_default().to_string(), font.clone(), color).size().x;
                if end > start && used + w > width {
                    rows.push((visual_row(&info, p, para, start..end).trim().to_string(), rtl));
                    start = end;
                    used = 0.0;
                }
                used += w + gap;
                end += word.len();
            }
            rows.push((visual_row(&info, p, para, start..end).trim().to_string(), rtl));
        }
    }
    let last = rows.len().saturating_sub(1);
    for (i, (row, rtl)) in rows.into_iter().enumerate() {
        let lead = if rtl { (width - painter.layout_no_wrap(row.clone(), font.clone(), color).size().x).max(0.0) } else { 0.0 };
        let row = if i < last { row + "\n" } else { row };
        job.append(&row, lead, format.clone());
    }
    painter.layout_job(job)
}

/// The selected balloon: the comment and its replies as editable fields (each edit is one undo
/// step via `review.editComment`), an optional reply field, and Reply / Resolve / Delete.
/// `card` carries last frame's size; returns this frame's.
#[allow(clippy::too_many_arguments)]
fn active_balloon(app: &mut WordApp, ui: &mut Ui, painter: &egui::Painter, id: u32, thread: &[u32], card: Rect, fs: f32, color: Color32) -> Rect {
    let t = Tokens::get(ui.ctx());
    let slot = painter.add(egui::Shape::Noop);
    // The card's own click area sits under its fields, so a click on its padding stays here.
    let _ = ui.interact(card, ui.id().with(("balloon", id)), Sense::click());
    let inner = Rect::from_min_max(pos2(card.min.x + 10.0, card.min.y + 6.0), pos2(card.max.x - 6.0, card.min.y + 20_000.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)));
    child.spacing_mut().item_spacing.y = 3.0;
    let (font, bold, small) = (regular(fs), semibold(fs), regular((fs * 0.9).max(8.0)));
    let focus = std::mem::take(&mut app.canvas.balloon_focus);
    let name = |app: &WordApp, cid: u32| app.session.doc.comments.get(&cid).map(|c| author_name(&c.author)).unwrap_or_default();
    let resolved = app.session.doc.comments.get(&id).is_some_and(|c| c.resolved);
    child.horizontal(|ui| {
        ui.label(egui::RichText::new(name(app, id)).font(bold.clone()).color(t.text));
        if resolved {
            ui.label(egui::RichText::new(tl!("Resolved")).font(small.clone()).color(t.resolved_text));
        }
    });
    crate::panes::comment_editor(app, &mut child, id, Some(font.clone()), focus && !app.canvas.balloon_reply);
    for rid in thread {
        child.add_space(4.0);
        child.label(egui::RichText::new(name(app, *rid)).font(bold.clone()).color(t.text));
        crate::panes::comment_editor(app, &mut child, *rid, Some(font.clone()), false);
    }
    if app.canvas.balloon_reply && crate::panes::reply_editor(app, &mut child, id, Some(font.clone()), focus) {
        app.canvas.balloon_reply = false;
    }
    let (mut reply, mut resolve, mut delete) = (false, false, false);
    child.add_space(2.0);
    child.horizontal(|ui| {
        let button = |ui: &mut Ui, s: &str| ui.add(egui::Button::new(egui::RichText::new(s).font(small.clone())).small()).clicked();
        reply = button(ui, tl!("Reply"));
        resolve = button(ui, if resolved { tl!("Reopen") } else { tl!("Resolve") });
        delete = button(ui, tl!("Delete"));
    });
    let card = Rect::from_min_max(card.min, pos2(card.max.x, child.min_rect().max.y + 6.0));
    app.canvas.balloon_h = card.height();
    card_shapes(painter, &t, card, color, true, Some(slot));
    if reply {
        app.canvas.balloon_reply = true;
        app.canvas.balloon_focus = true;
    }
    if resolve {
        let _ = app.run("review.resolveComment", json!({"id": id}));
    }
    if delete {
        deselect_balloon(app);
        let _ = app.run("review.deleteComment", json!({"id": id}));
    }
    card
}

/// Select a comment's balloon (its text gets the keyboard), writing back any edit in the one
/// selected before.
pub fn select_balloon(app: &mut WordApp, id: u32) {
    if app.canvas.balloon == Some(id) {
        return;
    }
    deselect_balloon(app);
    app.canvas.balloon = Some(id);
    app.canvas.balloon_focus = true;
    app.canvas.balloon_h = 0.0;
}

/// A press over a balloon card belongs to the card, though the canvas under it also contains the pointer (#1013).
fn over_balloon(app: &WordApp, p: Pos2) -> bool {
    app.canvas.balloon_rects.iter().any(|(_, r)| r.contains(p))
}

/// Leave the selected balloon, writing back what was typed in it (its fields may not be drawn
/// again to notice they lost focus).
pub fn deselect_balloon(app: &mut WordApp) {
    let Some(id) = app.canvas.balloon.take() else { return };
    app.canvas.balloon_reply = false;
    app.canvas.balloon_focus = false;
    let thread: Vec<u32> =
        std::iter::once(id).chain(app.session.doc.comments.iter().filter(|(_, c)| c.parent == Some(id)).map(|(k, _)| *k)).collect();
    for c in thread {
        // A refusal is on the status line; the draft stays for when the balloon is selected again.
        let _ = crate::panes::commit_comment(app, c);
    }
    let _ = crate::panes::commit_reply(app, id);
}

fn dashed(p: &egui::Painter, a: Pos2, b: Pos2, s: Stroke) {
    p.extend(egui::Shape::dashed_line(&[a, b], s, 4.0, 3.0));
}

/// Page index and document coordinates under a screen point.
pub fn page_at(rects: &[Rect], layout: &DocLayout, scale: f32, p: Pos2) -> Option<(usize, f32, f32)> {
    let i = nearest_page(rects, p)?;
    let r = rects.get(i)?;
    let scale = layout.pages.get(i).map_or(scale, |page| page_screen_scale(*r, page, scale));
    Some((i, (p.x - r.min.x) / scale, (p.y - r.min.y) / scale))
}

/// The page whose screen rect is under (or nearest to) a screen point.
pub fn nearest_page(rects: &[Rect], p: Pos2) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for (i, r) in rects.iter().enumerate() {
        let d = if r.contains(p) {
            // Pages overlap in the margins Hide White Space cuts: the one whose middle is nearer wins.
            1e-3 * (p.y - r.center().y).abs() / r.height().max(1.0)
        } else {
            let dx = (r.min.x - p.x).max(p.x - r.max.x).max(0.0);
            let dy = (r.min.y - p.y).max(p.y - r.max.y).max(0.0);
            dx + dy * 2.0
        };
        if best.is_none_or(|(_, bd)| d < bd) {
            best = Some((i, d));
        }
    }
    best.map(|(i, _)| i)
}

/// While the vertical scrollbar of the canvas scroll area `scroll` is dragged, a tip beside the
/// pointer says which page is at the top of the window, as the status bar says it ("Page 15 of
/// 42"): dragging through a long document, you see where you'll land (#2551). `rects` are the
/// pages in content coordinates, `bands` the part of each on screen ([`Geometry::bands`]).
fn scrollbar_page_tip(app: &mut WordApp, ui: &Ui, scroll: egui::Id, rects: &[Rect], bands: &[(f32, f32)], pages: usize) {
    // egui's scroll bars sense under the scroll area's id with the axis (1: vertical).
    let dragged = ui.ctx().is_being_dragged(scroll.with(1usize));
    app.canvas.scrollbar_page =
        (dragged && !rects.is_empty() && pages > 0).then(|| top_page(rects, bands, app.canvas.scroll_offset.y).min(pages - 1));
    let (Some(page), Some(at)) = (app.canvas.scrollbar_page, ui.ctx().pointer_latest_pos()) else { return };
    let text = crate::i18n::fmt(tl!("Page {page} of {pages}"), &[("page", &(page + 1).to_string()), ("pages", &pages.to_string())]);
    egui::Area::new(egui::Id::new("scrollbar_page_tip"))
        .order(egui::Order::Tooltip)
        .interactable(false)
        .pivot(egui::Align2::RIGHT_CENTER)
        .fixed_pos(at - vec2(16.0, 0.0))
        .show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.label(text);
            });
        });
}

/// The page shown at height `y` (content coordinates), or the first one below it: the page at
/// the top of a window scrolled to `y`. The last page past the end. A page ends where its band
/// (`bands`, the part on screen) does: with Hide White Space the rects overlap in the hidden
/// margins, and the next page's text already shows there.
fn top_page(rects: &[Rect], bands: &[(f32, f32)], y: f32) -> usize {
    let bottom = |i: usize, r: &Rect| r.min.y + bands.get(i).map_or(r.height(), |b| b.1);
    rects.iter().enumerate().position(|(i, r)| bottom(i, r) > y).unwrap_or(rects.len().saturating_sub(1))
}

/// Whether wheel input counts as being over the canvas. Another widget's drag (a scrollbar, say)
/// owns the wheel, but a drag-select on the canvas itself keeps scrolling so a long passage can be selected.
fn wheel_hovered(over_canvas: bool, any_drag: bool, drag_selecting: bool) -> bool {
    over_canvas && (!any_drag || drag_selecting)
}

/// The drag auto-scroll along one axis for a pointer at `p` inside the viewport band `lo..hi`, in
/// the wheel's convention (positive = content moves down the screen, toward the document's start):
/// nothing while the pointer is [`EDGE_MARGIN`] or more inside, then ramping from
/// [`EDGE_SPEED_MIN`] at the margin to [`EDGE_SPEED_MAX`] at the edge (and capping beyond it),
/// applied over `dt` seconds. Junk numbers scroll nothing.
fn edge_scroll(p: f32, lo: f32, hi: f32, dt: f32) -> f32 {
    if !(p.is_finite() && lo.is_finite() && hi.is_finite() && dt.is_finite()) || hi <= lo {
        return 0.0;
    }
    let dt = dt.clamp(0.0, EDGE_MAX_DT);
    let speed = |into: f32| egui::emath::lerp(EDGE_SPEED_MIN..=EDGE_SPEED_MAX, (into / EDGE_MARGIN).clamp(0.0, 1.0));
    if p < lo + EDGE_MARGIN {
        speed(lo + EDGE_MARGIN - p) * dt
    } else if p > hi - EDGE_MARGIN {
        -speed(p - (hi - EDGE_MARGIN)) * dt
    } else {
        0.0
    }
}

/// The scroll offset after `delta` (the wheel's convention) reaches `before`: clamped to the
/// scrollable range, so a document shorter than the viewport never moves.
fn clamped_scroll(before: egui::Vec2, delta: egui::Vec2, max: egui::Vec2) -> egui::Vec2 {
    (before - delta).clamp(egui::Vec2::ZERO, max)
}

fn mouse(app: &mut WordApp, ui: &Ui, resp: &egui::Response, rects: &[Rect], layout: &DocLayout, scale: f32) {
    // A pen or the eraser (Draw tab) owns the pointer.
    if crate::ink::pointer(app, ui, resp, rects, layout, scale) {
        return;
    }
    let pointer = resp.interact_pointer_pos().or_else(|| resp.hover_pos());
    // An object (or crop handle) drag follows the pointer anywhere until it's released.
    let dragging = app.canvas.obj_drag.is_some() || app.canvas.crop_drag.is_some();
    let object_pointer = pointer.or_else(|| dragging.then(|| ui.input(|i| i.pointer.latest_pos())).flatten());
    if let Some(at) = object_pointer
        && crate::objects::pointer(app, ui, resp, rects, layout, scale, at)
    {
        return;
    }
    // A press on a table border (or the table's resize handle) drags it instead of the caret.
    if crate::table_resize::pointer(app, ui, resp, rects, layout, scale) {
        return;
    }
    // A press on a table's selection area, insert button or move handle.
    if crate::table_mouse::pointer(app, ui, resp, rects, layout, scale) {
        return;
    }
    let Some(p) = pointer else { return };
    // While drag-selecting, the pointer may sit past the viewport's edge (or the window's):
    // hit-test where it would be inside the view, so as the edge auto-scroll moves the content the
    // selection keeps growing under a stationary pointer (#688).
    let p = if app.canvas.dragging
        && ui.input(|i| i.pointer.primary_down())
        && let Some(vp) = app.canvas.viewport
    {
        vp.clamp(p)
    } else {
        p
    };
    let Some((page, x, y)) = page_at(rects, layout, scale, p) else { return };
    let mods = ui.input(|i| i.modifiers);
    let story = app.session.sel.focus.story;
    // Inside an equation, clicks place the caret in it (and double-clicks don't select words).
    if (resp.double_clicked() || resp.triple_clicked()) && layout.equation_hit(page, x, y, story).is_some() {
        return;
    }
    // Outline view: a paragraph's symbol selects it with what is under it; a double-click
    // expands or collapses the heading.
    if app.session.view.mode == wordcraft_layout::ViewMode::Outline
        && let Some(block) = layout.outline_symbol_at(page, x, y)
    {
        if resp.double_clicked() {
            let _ = app.run("outline.toggle", json!({ "block": block }));
        } else if ui.input(|i| i.pointer.primary_pressed()) && resp.contains_pointer() {
            let _ = app.run("outline.selectSubtree", json!({ "block": block }));
            app.session.page_hint = page;
        }
        return;
    }
    // The press already selected the word or paragraph (and a drag may have grown it).
    let released_clicks = if resp.triple_clicked() {
        3
    } else if resp.double_clicked() {
        2
    } else {
        0
    };
    if released_clicks > 0 && app.canvas.unit_drag.as_ref().is_some_and(|d| d.clicks == released_clicks) {
        app.canvas.unit_drag = None;
        app.canvas.dragging = false;
        return;
    }
    // Double-click in the header/footer area edits it (creating it when the page has none, #960);
    // double-click in the body leaves it. Print Layout only: the other views show no margins.
    let hf_zone = if app.session.view.mode == wordcraft_layout::ViewMode::Print && !app.session.view.read_mode {
        layout.header_footer_zone(page, y)
    } else {
        None
    };
    if resp.double_clicked() {
        // Also from another header/footer: with Different First Page on, page 1's header is not
        // the one being edited on page 2 (#2826).
        if let Some((shown, header)) = hf_zone
            && (story == StoryRef::Body || (shown != Some(story) && matches!(part_kind(app, story), Some(PartKind::Header | PartKind::Footer))))
        {
            let id = if header { "insert.editHeader" } else { "insert.editFooter" };
            if app.run(id, json!({ "page": page })).is_ok()
                && let Some(pos) = app.session.layout().hit(page, x, y, app.session.sel.focus.story)
            {
                app.session.sel = wordcraft_engine::Selection::caret(pos);
            }
            return;
        }
        if matches!(story, StoryRef::Part(_)) && !in_text_box(app) && hf_zone.is_none() {
            let _ = app.run("insert.closeHeader", json!({}));
            if let Some(pos) = layout.hit(page, x, y, StoryRef::Body) {
                app.session.sel = wordcraft_engine::Selection::caret(pos);
            }
            return;
        }
        // Double-click a field showing its code: edit the code.
        if let Some(pos) = layout.hit(page, x, y, story)
            && let Some(field) = field_showing_code(app, &pos)
        {
            app.session.sel = wordcraft_engine::Selection::caret(field);
            let _ = app.run("fields.setCode", json!({}));
            return;
        }
        let _ = app.run("select.word", json!({}));
        return;
    }
    if resp.triple_clicked() {
        let _ = app.run("select.paragraph", json!({}));
        return;
    }
    let pressed = ui.input(|i| i.pointer.primary_pressed()) && resp.contains_pointer() && !over_balloon(app, p);
    if pressed {
        let now = ui.input(|i| i.time);
        let (delay, dist) = ui.ctx().options(|o| (o.input_options.max_double_click_delay, o.input_options.max_click_dist));
        let clicks = press_count(app.canvas.last_press, now, p, delay, dist);
        app.canvas.last_press = Some((now, p, clicks));
        app.canvas.unit_drag = None;
        // A double-click that enters or leaves a header/footer is handled on release.
        let hf_switch =
            (hf_zone.is_some() && story == StoryRef::Body) || (matches!(story, StoryRef::Part(_)) && !in_text_box(app) && hf_zone.is_none());
        // Clicking into a footnote/endnote or a text box edits it; clicking outside a text box goes
        // back to where it is. While editing a header/footer, only its own text boxes are in reach.
        let story = {
            let is_note = |s: StoryRef| matches!(part_kind(app, s), Some(PartKind::Footnote | PartKind::Endnote));
            let is_box = |s: StoryRef| part_kind(app, s) == Some(PartKind::TextBox);
            let host = if is_box(story) { text_box_host(app, layout).unwrap_or(StoryRef::Body) } else { story };
            let in_hf = matches!(part_kind(app, host), Some(PartKind::Header | PartKind::Footer));
            let hf_box = if in_hf { layout.header_footer_text_box_at(page, x, y).map(StoryRef::Part) } else { None };
            match (hf_box, layout.story_at(page, x, y)) {
                (Some(b), _) => b,
                (None, Some(s)) if is_note(s) => s,
                (None, Some(s)) if is_box(s) && !in_hf => s,
                (None, Some(StoryRef::Body)) if is_note(story) => StoryRef::Body,
                _ if is_box(story) => host,
                _ => story,
            }
        };
        if !mods.shift
            && let Some((at, inner)) = layout.equation_hit(page, x, y, story)
        {
            app.session.sel = wordcraft_engine::Selection::caret(at);
            let _ = app.run("equation.edit", json!({"pos": serde_json::to_value(&inner).unwrap_or_default()}));
            app.session.page_hint = page;
            return;
        }
        if app.session.math.is_some() {
            let _ = app.run("equation.exit", json!({}));
        }
        // The selection bar (the left margin beside body text, #856): a click selects the line,
        // a double-click the paragraph, a triple-click or Ctrl/⌘+click the document; Shift+click
        // extends by lines; dragging grows the selection by the clicked unit.
        if story == StoryRef::Body
            && !mods.alt
            && let Some(line) = layout.selection_bar_at(page, x, y)
        {
            app.canvas.column_drag = None;
            app.session.page_hint = page;
            let lj = serde_json::to_value(&line).unwrap_or_default();
            let (unit, start, end) = if mods.shift {
                let anchor = app.session.sel.anchor.clone();
                let aj = serde_json::to_value(&anchor).unwrap_or_default();
                let _ = app.run("select.dragUnit", json!({"unit": "line", "start": aj, "end": aj, "pos": lj}));
                ("line", anchor.clone(), anchor)
            } else {
                let unit = match clicks {
                    _ if mods.command => "document",
                    3.. => "document",
                    2 => "paragraph",
                    _ => "line",
                };
                let _ = app.run("caret.set", json!({"pos": lj}));
                let id = match unit {
                    "document" => "select.all",
                    "paragraph" => "select.paragraph",
                    _ => "select.line",
                };
                let params = if id == "select.all" { json!({"whole": true}) } else { json!({}) };
                let _ = app.run(id, params);
                let (start, end) = app.session.sel.ordered();
                (unit, start, end)
            };
            app.canvas.unit_drag = Some(UnitDrag { unit, clicks, start, end, last: line });
            app.canvas.dragging = true;
            return;
        }
        let Some(pos) = layout.hit(page, x, y, story) else { return };
        // Ctrl/⌘+click follows a hyperlink.
        if mods.command
            && let Some(link) = link_under(app, layout, page, x, y, &pos)
        {
            if let Some(name) = link.strip_prefix('#') {
                // The caret goes to the bookmark's start, as in Word (Go To selects its text).
                if app.run("edit.goto", json!({"bookmark": name})).is_ok() {
                    let _ = app.run("select.collapse", json!({}));
                }
            } else if is_followable_link(&link) {
                app.canvas.open_url = Some(link);
            } else {
                app.status(tl!("Only web (http, https) and email (mailto) links can be followed"));
            }
            return;
        }
        let pj = serde_json::to_value(&pos).unwrap_or_default();
        // Alt+drag selects a column (block) of text.
        if mods.alt && !mods.shift && !mods.command {
            let _ = app.run("caret.set", json!({"pos": pj}));
            app.session.page_hint = page;
            app.canvas.column_drag = Some(((page, x, y), (page, x, y)));
            app.canvas.dragging = true;
            return;
        }
        app.canvas.column_drag = None;
        let _ = app.run("caret.set", json!({"pos": pj, "extend": mods.shift}));
        // Double-click selects a word, triple-click a paragraph, Ctrl/⌘+click a sentence; holding
        // the button and dragging then extends by whole units (Word, #549).
        let unit = match clicks {
            _ if mods.shift => None,
            3 if !hf_switch => Some("paragraph"),
            2 if !hf_switch => Some("word"),
            1 if mods.command => Some("sentence"),
            _ => None,
        };
        if let Some(unit) = unit {
            let _ = app.run(&format!("select.{unit}"), json!({}));
            let (start, end) = app.session.sel.ordered();
            app.canvas.unit_drag = Some(UnitDrag { unit, clicks, start, end, last: pos });
        }
        app.session.page_hint = page;
        app.canvas.dragging = true;
        // Format painter applies on mouse up.
    } else if app.canvas.dragging
        && ui.input(|i| i.pointer.primary_down())
        && let Some((from, last)) = app.canvas.column_drag
    {
        if last != (page, x, y) {
            app.canvas.column_drag = Some((from, (page, x, y)));
            let story = app.session.sel.focus.story;
            let _ = app.run(
                "select.column",
                json!({"from": {"page": from.0, "x": from.1, "y": from.2}, "to": {"page": page, "x": x, "y": y}, "story": story}),
            );
        }
    } else if app.canvas.dragging
        && ui.input(|i| i.pointer.primary_down())
        && let Some(d) = app.canvas.unit_drag.as_mut()
    {
        // Lines grow line by line wherever the pointer is across; the whole document can't grow.
        let target = match d.unit {
            "line" => layout.body_line_at(page, y),
            "document" => None,
            _ => layout.hit(page, x, y, story),
        };
        if let Some(pos) = target
            && pos != d.last
        {
            d.last = pos.clone();
            let params = json!({"unit": d.unit, "start": d.start, "end": d.end, "pos": pos});
            let _ = app.run("select.dragUnit", params);
            app.session.page_hint = page;
            app.canvas.caret_visible_since = crate::now_ms();
        }
    } else if app.canvas.dragging && ui.input(|i| i.pointer.primary_down()) {
        // Through the command, so from one table cell into another the drag takes whole cells
        // (Word); straight to the session, as the app's `run` would scroll on every frame.
        if let Some(pos) = layout.hit(page, x, y, story)
            && pos != app.session.sel_ends().focus
        {
            let pj = serde_json::to_value(&pos).unwrap_or_default();
            let _ = app.session.run("caret.set", &json!({"pos": pj, "extend": true}));
            app.session.page_hint = page;
            app.canvas.caret_visible_since = crate::now_ms();
        }
        // The pointer was clamped into the viewport above, so when the edge auto-scroll moves the
        // content under it, this hit-test keeps the selection growing (#688).
    } else if app.canvas.dragging && ui.input(|i| i.pointer.primary_released()) {
        app.canvas.dragging = false;
        app.canvas.column_drag = None;
        app.canvas.unit_drag = None;
        if app.session.painter.is_some() && !app.session.sel.is_collapsed() {
            let _ = app.run("edit.pasteFormat", json!({}));
        }
    }
    // Hover a link: show its target.
    if resp.hovered()
        && !app.canvas.dragging
        && let Some(pos) = layout.hit(page, x, y, story)
        && let Some(link) = link_under(app, layout, page, x, y, &pos)
    {
        let key = if cfg!(target_os = "macos") { "⌘" } else { "Ctrl" };
        let target = if is_generated_bookmark_link(&link) { tl!("Current Document").to_string() } else { link };
        let tip = format!("{target}\n{}", crate::i18n::fmt(tl!("{key}+Click to follow link"), &[("key", key)]));
        egui::Tooltip::always_open(ui.ctx().clone(), ui.layer_id(), egui::Id::new("link_tip"), egui::PopupAnchor::Pointer).show(|ui| {
            ui.label(tip);
        });
    }
}

/// Horizontal and vertical rulers for the caret's page and paragraph. Each spans that page's
/// rect on screen at the page's own scale and is clipped to its strip, whatever the layout
/// (one column, One Page, Multiple Pages), and follows the caret to another page (#1878).
fn rulers(app: &mut WordApp, ui: &mut Ui, h: Rect, v: Rect, rects: &[Rect], layout: &DocLayout, scale: f32) {
    let t = Tokens::get(ui.ctx());
    let p = ui.painter();
    let corner = Rect::from_min_max(pos2(v.min.x, h.min.y), pos2(v.max.x, h.max.y));
    p.rect_filled(corner, 0.0, t.canvas);
    p.rect_filled(h, 0.0, t.canvas);
    p.rect_filled(v, 0.0, t.canvas);
    crate::ruler_tabs::selector(app, ui, corner);
    let pi = app.session.page_hint.min(layout.pages.len().saturating_sub(1));
    let (Some(page), Some(pr)) = (layout.pages.get(pi), rects.get(pi)) else { return };
    let scale = page_screen_scale(*pr, page, scale);
    let sect = app.session.doc.sections().get(page.section).map(|(_, s)| (*s).clone()).unwrap_or_default();
    // Horizontal.
    let hp = ui.painter_at(h);
    let x0 = pr.min.x;
    let bar = Rect::from_min_max(pos2(x0, h.min.y + 4.0), pos2(x0 + page.w * scale, h.max.y - 3.0));
    hp.rect_filled(bar, 0.0, t.ruler_margin);
    let text = Rect::from_min_max(pos2(x0 + page.body.x * scale, bar.min.y), pos2(x0 + page.body.right() * scale, bar.max.y));
    hp.rect_filled(text, 0.0, t.ruler);
    let rp = app.session.doc.para_at(&app.session.sel.focus).map(|para| app.session.doc.styles.resolve_para(&para.props));
    // Graduations in the File › Options unit.
    let (unit, div, step) = ruler_scale(app.session.units());
    // The caret paragraph's reading direction anchors the whole scale (#692): for a right-to-left
    // paragraph it runs from the page's right edge and the numbers increase right-to-left, so the
    // ruler matches the indent and tab markers, which sit at the paragraph's start edge.
    let rtl = rp.as_ref().is_some_and(|rp| rp.bidi);
    let origin = if rtl { page.w - page.body.right() } else { page.body.x };
    // A distance along the reading direction (points from the page's start edge) and back.
    let sx = |d: f32| ruler_x(d, x0, scale, page.w, rtl);
    let s_at = |x: f32| ruler_d(x, x0, scale, page.w, rtl);
    // The caret paragraph's column (in a table, the cell's text) and where it starts, from the
    // page's start edge (the right edge when right-to-left).
    let (col_x, w) = crate::table_ruler::text_area(app, layout, pi).unwrap_or((page.body.x, page.body.w));
    let start = if rtl { page.w - (col_x + w) } else { col_x };
    // Indents and tabs are measured from the paragraph's start edge: the right margin of a
    // right-to-left paragraph, where the start-indent markers sit.
    let px = |s: f32| sx(start + s);
    let dist_at = |x: f32| s_at(x) - start;
    // The markers the numbers keep clear of (#1878): the indents, the tab stops, a table's columns.
    let mut keep_clear: Vec<Rect> = Vec::new();
    if let Some(rp) = &rp {
        let [first, left, right] = [rp.indent_left + rp.indent_first, rp.indent_left, w - rp.indent_right].map(px);
        keep_clear.extend(indent_marker_rects(first, left, right, bar));
        keep_clear.extend(crate::ruler_tabs::marker_rects(app, bar, &px, &rp.tabs));
    }
    keep_clear.extend(crate::table_ruler::column_markers(app, ui.ctx(), layout, pi, bar, x0, scale));
    for (d, mark) in ruler_marks(origin, page.body.w, page.w, (unit, div, step), scale) {
        ruler_mark(&hp, pos2(sx(d), bar.center().y), mark, true, &keep_clear, &t);
    }
    // Margins: the edges of the white text area drag the section's margins. Registered before
    // the indent markers, so a marker sitting on an edge keeps the pointer where they overlap.
    let (le, re) = (x0 + page.body.x * scale, x0 + page.body.right() * scale);
    // An even page of a mirrored layout is the odd page reflected: its left edge is the stored right margin.
    let mirrored = app.session.doc.settings.mirror_margins && page.number.is_multiple_of(2);
    for (edge, zone) in [
        (MarginEdge::Left, Rect::from_min_max(pos2(le - 10.0, bar.min.y), pos2(le + 3.0, bar.max.y))),
        (MarginEdge::Right, Rect::from_min_max(pos2(re - 3.0, bar.min.y), pos2(re + 10.0, bar.max.y))),
    ] {
        margin_handle(app, ui, edge, zone, |p| (p.x - x0) / scale, &sect, mirrored);
    }
    // Indent markers for the caret's paragraph.
    if let Some(rp) = rp {
        let first = px(rp.indent_left + rp.indent_first);
        let left = px(rp.indent_left);
        let right = px(w - rp.indent_right);
        let c = t.text_dim;
        hp.add(egui::Shape::convex_polygon(
            vec![pos2(first - 4.5, bar.min.y), pos2(first + 4.5, bar.min.y), pos2(first, bar.min.y + 5.0)],
            t.ruler,
            Stroke::new(1.0, c),
        ));
        hp.add(egui::Shape::convex_polygon(
            vec![pos2(left - 4.5, bar.max.y - 3.0), pos2(left + 4.5, bar.max.y - 3.0), pos2(left, bar.max.y - 8.0)],
            t.ruler,
            Stroke::new(1.0, c),
        ));
        hp.rect(
            Rect::from_min_max(pos2(left - 4.5, bar.max.y - 3.0), pos2(left + 4.5, bar.max.y + 1.0)),
            0.0,
            t.ruler,
            Stroke::new(1.0, c),
            egui::StrokeKind::Inside,
        );
        hp.add(egui::Shape::convex_polygon(
            vec![pos2(right - 4.5, bar.max.y - 1.0), pos2(right + 4.5, bar.max.y - 1.0), pos2(right, bar.max.y - 6.0)],
            t.ruler,
            Stroke::new(1.0, c),
        ));
        // Tab stops: drawn and registered before the indent markers' drags, which win where they overlap.
        let step = unit / div as f32 / 2.0;
        let ruler = crate::ruler_tabs::Ruler { bar, text, width: w, step, rtl, x_of: &px, dist_at: &dist_at };
        crate::ruler_tabs::stops(app, ui, &hp, &ruler, &rp.tabs);
        // In a table, its column borders: registered after the tab stops (whose set-a-stop zone
        // spans the text area, so a border marker keeps its drag) and before the indent markers,
        // which keep the pointer where they overlap.
        crate::table_ruler::columns(app, ui, layout, pi, bar, x0, scale);
        // Dragging the left-indent marker.
        let id = ui.id().with("ruler_left");
        let mr = Rect::from_center_size(pos2(left, bar.max.y - 3.0), vec2(12.0, 12.0));
        let r = ui.interact(mr, id, Sense::click_and_drag());
        if r.dragged()
            && let Some(pp) = r.interact_pointer_pos()
        {
            let pt = dist_at(pp.x).clamp(-col_x, (w - 18.0).max(-col_x));
            let snapped = (pt / 4.5).round() * 4.5;
            if !r.drag_started() {
                app.session.join_next_undo();
            }
            let _ = app.run("para.indents", json!({"left": snapped}));
        }
        let fr = Rect::from_center_size(pos2(first, bar.min.y + 3.0), vec2(12.0, 10.0));
        let r = ui.interact(fr, ui.id().with("ruler_first"), Sense::click_and_drag());
        if r.dragged()
            && let Some(pp) = r.interact_pointer_pos()
        {
            let pt = dist_at(pp.x) - rp.indent_left;
            if !r.drag_started() {
                app.session.join_next_undo();
            }
            let _ = app.run("para.indents", json!({"firstLine": (pt / 4.5).round() * 4.5}));
        }
        let rr = Rect::from_center_size(pos2(right, bar.max.y - 3.0), vec2(12.0, 12.0));
        let r = ui.interact(rr, ui.id().with("ruler_right"), Sense::click_and_drag());
        if r.dragged()
            && let Some(pp) = r.interact_pointer_pos()
        {
            let pt = w - dist_at(pp.x);
            if !r.drag_started() {
                app.session.join_next_undo();
            }
            let _ = app.run("para.indents", json!({"right": (pt / 4.5).round() * 4.5}));
        }
    }
    // Vertical.
    let vp = ui.painter_at(v);
    let y0 = pr.min.y;
    let vbar = Rect::from_min_max(pos2(v.min.x + 4.0, y0), pos2(v.max.x - 3.0, pr.max.y));
    vp.rect_filled(vbar, 0.0, t.ruler_margin);
    let (te, be) = (y0 + page.body.y * scale, y0 + page.body.bottom() * scale);
    vp.rect_filled(Rect::from_min_max(pos2(vbar.min.x, te), pos2(vbar.max.x, be)), 0.0, t.ruler);
    for (edge, ey) in [(MarginEdge::Top, te), (MarginEdge::Bottom, be)] {
        let zone = Rect::from_min_max(pos2(vbar.min.x, ey - 4.0), pos2(vbar.max.x, ey + 4.0));
        margin_handle(app, ui, edge, zone, |p| (p.y - y0) / scale, &sect, false);
    }
    // The same graduations down the page; the numbers keep clear of a table's row markers.
    let keep_clear = crate::table_ruler::row_markers(app, ui.ctx(), layout, pi, vbar, y0, scale);
    for (d, mark) in ruler_marks(page.body.y, page.body.h, page.h.min(20_000.0), (unit, div, step), scale) {
        ruler_mark(&vp, pos2(vbar.center().x, y0 + d * scale), mark, false, &keep_clear, &t);
    }
    // In a table, its rows' bottom borders.
    crate::table_ruler::rows(app, ui, layout, pi, vbar, y0, scale);
}

/// The indent markers' outlines on the horizontal ruler `bar`, each centred on its screen x:
/// first line (a flag at the top), left and right (at the bottom).
fn indent_marker_rects(first: f32, left: f32, right: f32, bar: Rect) -> [Rect; 3] {
    [
        Rect::from_min_max(pos2(first - 4.5, bar.min.y), pos2(first + 4.5, bar.min.y + 5.0)),
        Rect::from_min_max(pos2(left - 4.5, bar.max.y - 8.0), pos2(left + 4.5, bar.max.y + 1.0)),
        Rect::from_min_max(pos2(right - 4.5, bar.max.y - 6.0), pos2(right + 4.5, bar.max.y - 1.0)),
    ]
}

/// One mark drawn along a ruler.
#[derive(Clone, Copy, Debug, PartialEq)]
enum RulerMark {
    /// A number, `n` units from the start margin.
    Label(i32),
    /// A tick line, `len` screen points long.
    Tick(f32),
}

/// A whole unit's tick where it has no number.
const UNIT_TICK: f32 = 7.0;
/// The least room between two numbers on a ruler (screen points).
const RULER_LABEL_PX: f32 = 30.0;
/// The least room between two ticks on a ruler (screen points).
const RULER_TICK_PX: f32 = 4.0;
/// The sparsest a ruler gets: past this it is left blank.
const RULER_SPARSEST: i32 = 1 << 20;
/// Most marks on one ruler (page sizes come from files).
const RULER_MAX_MARKS: usize = 2000;

/// How a ruler thins out as the page shrinks on screen (#1878).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RulerDensity {
    /// A number every this many units: 1, 2, 4, 8…
    label_every: i32,
    /// A tick every this many of the unit's subdivisions: 1, 2, 4…
    tick_every: i32,
}

/// The density of a ruler whose unit takes `px_per_unit` screen points and has `div`
/// subdivisions: the fewest units between numbers (doubling from 1) that keep them at least
/// `RULER_LABEL_PX` apart, and the fewest subdivisions between ticks that keep those at least
/// `RULER_TICK_PX` apart. The numbers' text keeps its size.
fn ruler_density(px_per_unit: f32, div: i32) -> RulerDensity {
    let px = if px_per_unit.is_finite() { px_per_unit.max(0.0) } else { 0.0 };
    let every = |px: f32, room: f32| {
        let mut n = 1;
        while px * (n as f32) < room && n < RULER_SPARSEST {
            n *= 2;
        }
        n
    };
    RulerDensity { label_every: every(px, RULER_LABEL_PX), tick_every: every(px / div.max(1) as f32, RULER_TICK_PX) }
}

/// The marks of a ruler with their distance from the page's start edge (points along the
/// reading direction): ticks from the page edge out to `width` on the grid of the start margin
/// `origin`, numbered in whole units from that margin across the `text` area only (the margins
/// get ticks, #1878). Whole units, halves, quarters and the rest get shorter ticks in turn, and
/// zoomed out the numbers and ticks thin out (`ruler_density`).
fn ruler_marks(origin: f32, text: f32, width: f32, (unit, div, step): (f32, i32, i32), scale: f32) -> Vec<(f32, RulerMark)> {
    let div = div.max(2);
    let mut marks = Vec::new();
    if !(unit.is_finite() && unit > 0.0 && origin.is_finite() && text.is_finite() && width.is_finite() && scale.is_finite()) {
        return marks;
    }
    let density = ruler_density(scale * unit, div);
    let per_label = div.saturating_mul(density.label_every);
    // The first subdivision at or before the page edge, on the ticks' grid.
    let edge = ((origin / unit).ceil().clamp(-1e6, 1e6) as i32).saturating_mul(div).saturating_neg();
    let mut k = edge.div_euclid(density.tick_every) * density.tick_every;
    for _ in 0..RULER_MAX_MARKS {
        let d = origin + k as f32 * unit / div as f32;
        if d > width + 1e-3 {
            break;
        }
        if d >= -1e-3 && k != 0 {
            let in_text = k > 0 && d <= origin + text + 1e-3;
            let mark = if k % per_label == 0 && in_text {
                RulerMark::Label(k / div * step)
            } else if k % div == 0 {
                RulerMark::Tick(UNIT_TICK)
            } else if k % (div / 2) == 0 {
                RulerMark::Tick(5.0)
            } else if div >= 8 && k % (div / 4) == 0 {
                RulerMark::Tick(3.0)
            } else {
                RulerMark::Tick(1.5)
            };
            marks.push((d, mark));
        }
        k = k.saturating_add(density.tick_every);
    }
    marks
}

/// Draw one graduation at `at` on a ruler, across it when `horizontal`: a tick, or a number,
/// unless its text would sit on a marker in `keep_clear`, where a whole unit's tick stands in.
fn ruler_mark(p: &egui::Painter, at: Pos2, mark: RulerMark, horizontal: bool, keep_clear: &[Rect], t: &Tokens) {
    let len = match mark {
        RulerMark::Label(n) => {
            let galley = p.layout_no_wrap(n.to_string(), regular(9.5), t.ruler_tick);
            let r = Rect::from_center_size(at, galley.size());
            if !keep_clear.iter().any(|o| o.intersects(r)) {
                p.galley(r.min, galley, t.ruler_tick);
                return;
            }
            UNIT_TICK
        }
        RulerMark::Tick(len) => len,
    };
    let (a, b) = if horizontal {
        (pos2(at.x, at.y - len / 2.0), pos2(at.x, at.y + len / 2.0))
    } else {
        (pos2(at.x - len / 2.0, at.y), pos2(at.x + len / 2.0, at.y))
    };
    p.line_segment([a, b], Stroke::new(1.0, t.ruler_tick));
}

/// Screen x of a point `d` points from the page's start edge, on a page whose left edge sits at
/// `x0` drawn at `scale`. A right-to-left paragraph reads from the right, so its scale mirrors.
fn ruler_x(d: f32, x0: f32, scale: f32, page_w: f32, rtl: bool) -> f32 {
    if rtl { x0 + (page_w - d) * scale } else { x0 + d * scale }
}

/// The inverse of [`ruler_x`]: the distance from the page's start edge under screen `x`.
fn ruler_d(x: f32, x0: f32, scale: f32, page_w: f32, rtl: bool) -> f32 {
    if rtl { page_w - (x - x0) / scale } else { (x - x0) / scale }
}

/// A ruler's graduation for a unit: points per numbered step, divisions per step, and how much
/// each step counts (millimetre rulers number every centimetre as 10, 20…).
fn ruler_scale(u: wordcraft_geom::Unit) -> (f32, i32, i32) {
    use wordcraft_geom::Unit;
    match u {
        Unit::Centimeters => (wordcraft_geom::PT_PER_CM, 4, 1),
        Unit::Millimeters => (wordcraft_geom::PT_PER_CM, 4, 10),
        Unit::Points => (72.0, 8, 72),
        Unit::Picas => (72.0, 8, 6),
        Unit::Inches => (72.0, 8, 1),
    }
}

/// One edge of a page's text area on a ruler.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum MarginEdge {
    Left,
    Right,
    Top,
    Bottom,
}

impl MarginEdge {
    fn param(self) -> &'static str {
        match self {
            MarginEdge::Left => "left",
            MarginEdge::Right => "right",
            MarginEdge::Top => "top",
            MarginEdge::Bottom => "bottom",
        }
    }
    fn label(self) -> &'static str {
        match self {
            MarginEdge::Left => "Left Margin",
            MarginEdge::Right => "Right Margin",
            MarginEdge::Top => "Top Margin",
            MarginEdge::Bottom => "Bottom Margin",
        }
    }
}

/// The least text width (or height) a margin drag leaves: one inch, in points.
const MIN_TEXT: f32 = 72.0;

/// The margin (points) after dragging `edge` of the text area on a ruler to `at` points from the
/// page's left (or top) edge: snapped to 1/16 inch, never negative, and leaving at least an inch
/// of text between it and the opposite margin.
pub(crate) fn dragged_margin(edge: MarginEdge, at: f32, s: &wordcraft_doc::section::SectionProps) -> f32 {
    let (raw, room, cur) = match edge {
        MarginEdge::Left => (at - s.gutter, s.page_w - s.margin_right - s.gutter - MIN_TEXT, s.margin_left),
        MarginEdge::Right => (s.page_w - at, s.page_w - s.margin_left - s.gutter - MIN_TEXT, s.margin_right),
        MarginEdge::Top => (at, s.page_h - s.margin_bottom - MIN_TEXT, s.margin_top),
        MarginEdge::Bottom => (s.page_h - at, s.page_h - s.margin_top - MIN_TEXT, s.margin_bottom),
    };
    if !raw.is_finite() || !room.is_finite() {
        return cur;
    }
    ((raw / 4.5).round() * 4.5).clamp(0.0, room.max(0.0))
}

/// The stored margin a drag of the visible `edge` to `at` points edits, and its new value. On an
/// even page of a mirrored layout (`mirrored`) the text area is the odd page's reflected, so the
/// visible left edge is the stored right margin and the other way round: the pointer is reflected
/// across the page and the edge swapped (#2914). Top and bottom are the same on every page.
pub(crate) fn margin_drag(edge: MarginEdge, at: f32, s: &wordcraft_doc::section::SectionProps, mirrored: bool) -> (MarginEdge, f32) {
    let (edge, at) = match edge {
        MarginEdge::Left if mirrored => (MarginEdge::Right, s.page_w - at),
        MarginEdge::Right if mirrored => (MarginEdge::Left, s.page_w - at),
        e => (e, at),
    };
    (edge, dragged_margin(edge, at, s))
}

/// A draggable margin edge on a ruler: `to_pt` turns the pointer into points from the page's
/// left (or top) edge, and `mirrored` is an even page of a mirrored layout ([`margin_drag`]). A
/// whole drag is one undo step, through `layout.margins`.
fn margin_handle(
    app: &mut WordApp,
    ui: &Ui,
    edge: MarginEdge,
    zone: Rect,
    to_pt: impl Fn(Pos2) -> f32,
    sect: &wordcraft_doc::section::SectionProps,
    mirrored: bool,
) {
    let cursor =
        if matches!(edge, MarginEdge::Left | MarginEdge::Right) { egui::CursorIcon::ResizeHorizontal } else { egui::CursorIcon::ResizeVertical };
    let r = ui.interact(zone, ui.id().with(("ruler_margin", edge)), Sense::drag()).on_hover_cursor(cursor);
    let r = if r.dragged() { r } else { r.on_hover_text(tl!(edge.label())) };
    if r.dragged()
        && let Some(pp) = r.interact_pointer_pos()
    {
        let (stored, v) = margin_drag(edge, to_pt(pp), sect, mirrored);
        if !r.drag_started() {
            app.session.join_next_undo();
        }
        let _ = app.run("layout.margins", json!({ stored.param(): v }));
    }
}

/// Convert a page position (points) to screen coordinates (for agents and tests).
pub fn page_to_screen(app: &mut WordApp, page: usize, x: f32, y: f32) -> Option<Pos2> {
    let r = app.canvas.page_rects.get(page)?;
    let layout = app.session.layout();
    let scale = layout.pages.get(page).map_or(app.canvas.scale, |page_data| page_screen_scale(*r, page_data, app.canvas.scale));
    Some(to_screen(pos2(0.0, 0.0), *r, scale, x, y))
}

/// Whether the caret is in a text box's story.
pub fn in_text_box(app: &WordApp) -> bool {
    part_kind(app, app.session.sel.focus.story) == Some(PartKind::TextBox)
}

fn part_kind(app: &WordApp, s: StoryRef) -> Option<PartKind> {
    match s {
        StoryRef::Part(id) => app.session.doc.parts.get(&id).map(|p| p.kind),
        StoryRef::Body => None,
    }
}

/// The story a text box's story sits in (where the box is), when the caret is in a text box.
pub(crate) fn text_box_host(app: &WordApp, layout: &DocLayout) -> Option<StoryRef> {
    match app.session.sel.focus.story {
        StoryRef::Part(id) if in_text_box(app) => layout.text_box(id, app.session.page_hint).map(|o| o.story),
        _ => None,
    }
}

/// Editing a header or footer, or a text box in one.
pub fn editing_header_footer(app: &WordApp, layout: &DocLayout) -> bool {
    let story = text_box_host(app, layout).unwrap_or(app.session.sel.focus.story);
    matches!(part_kind(app, story), Some(PartKind::Header | PartKind::Footer))
}

/// Notes share the body editing context; other non-body stories dim the body.
fn dims_body(app: &WordApp, layout: &DocLayout) -> bool {
    match app.session.sel.focus.story {
        StoryRef::Body => false,
        StoryRef::Part(_) if in_text_box(app) => editing_header_footer(app, layout),
        StoryRef::Part(_) => !matches!(part_kind(app, app.session.sel.focus.story), Some(PartKind::Footnote | PartKind::Endnote)),
    }
}

/// The spelling suggestions and synonyms the context menu offers for the selection or the word
/// at the caret.
fn context_suggestions(app: &mut WordApp) {
    app.canvas.context_issue = app.session.run("review.suggestions", &json!({})).ok().filter(|v| !v.is_null());
    app.canvas.context_synonyms = app.session.run("review.thesaurus", &json!({})).ok().and_then(|v| v.get("synonyms").cloned());
}

/// Caret position on screen.
pub fn caret_screen(app: &mut WordApp) -> Option<(Pos2, f32)> {
    let l = app.session.layout();
    let c = l.caret_on(&app.session.sel.focus, app.session.page_hint)?;
    let p = page_to_screen(app, c.page, c.x, c.top)?;
    let scale = app
        .canvas
        .page_rects
        .get(c.page)
        .and_then(|r| l.pages.get(c.page).map(|page| page_screen_scale(*r, page, app.canvas.scale)))
        .unwrap_or(app.canvas.scale);
    Some((p, c.height.max(c.width) * scale))
}

pub fn pos_from_screen(app: &mut WordApp, p: Pos2) -> Option<Pos> {
    let layout = app.session.layout();
    let (page, x, y) = page_at(&app.canvas.page_rects, &layout, app.canvas.scale, p)?;
    let story = app.session.sel.focus.story;
    app.session.layout().hit(page, x, y, story)
}

/// Right-click inside an equation: its structures' actions, display and conversion.
fn equation_menu(app: &mut WordApp, ui: &mut Ui) {
    ui.set_min_width(260.0);
    let acts = app.session.run("equation.structureActions", &json!({})).ok().and_then(|v| v.get("actions").cloned()).unwrap_or_default();
    let mut last_level = None;
    for a in acts.as_array().into_iter().flatten() {
        let (Some(action), Some(label), Some(level)) =
            (a.get("action").and_then(|v| v.as_str()), a.get("label").and_then(|v| v.as_str()), a.get("level").and_then(|v| v.as_u64()))
        else {
            continue;
        };
        if last_level.is_some_and(|l| l != level) {
            ui.separator();
        }
        last_level = Some(level);
        if ui.button(tl!(label)).clicked() {
            let _ = app.run("equation.structure", json!({"action": action, "level": level}));
            app.canvas.want_focus = true;
            ui.close();
        }
    }
    if last_level.is_some() {
        ui.separator();
    }
    let display = app.session.run("equation.get", &json!({})).ok().and_then(|v| v.get("display").and_then(|d| d.as_bool())).unwrap_or(false);
    let items: [(&str, &str, serde_json::Value); 5] = [
        (if display { "Change to Inline" } else { "Change to Display" }, "equation.display", json!({"value": !display})),
        ("Professional", "equation.convert", json!({"to": "professional"})),
        ("Linear", "equation.convert", json!({"to": "linear"})),
        ("Equation Number", "equation.number", json!({})),
        ("Close Equation", "equation.exit", json!({})),
    ];
    for (label, id, params) in items {
        if ui.button(tl!(label)).clicked() {
            let _ = app.run(id, params);
            app.canvas.want_focus = true;
            ui.close();
        }
    }
}

fn context_menu(app: &mut WordApp, ui: &mut Ui) {
    if app.session.math.is_some() {
        return equation_menu(app, ui);
    }
    ui.set_min_width(220.0);
    let item = |ui: &mut Ui, app: &mut WordApp, label: &str, id: &str, params: serde_json::Value| {
        let sc = crate::widgets::shortcut_text(app, id);
        let on = crate::widgets::enabled(app, id);
        if ui.add_enabled(on, egui::Button::new(tl!(label)).shortcut_text(sc)).clicked() {
            let _ = app.run(id, params);
            ui.close();
        }
    };
    if let Some(issue) = app.canvas.context_issue.clone() {
        let sugg: Vec<String> = issue
            .get("suggestions")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
            .unwrap_or_default();
        // English rules' messages are catalog keys; Polish rules already explain in Polish.
        ui.label(egui::RichText::new(tl!(issue.get("message").and_then(|m| m.as_str()).unwrap_or(""))).small().weak());
        if sugg.is_empty() {
            ui.label(egui::RichText::new(tl!("(no suggestions)")).italics());
        }
        for sgt in sugg {
            if ui.button(egui::RichText::new(&sgt).strong()).clicked() {
                let _ = app.run("review.applySuggestion", json!({"text": sgt}));
                ui.close();
            }
        }
        if issue.get("kind").and_then(|k| k.as_str()) == Some("spelling") {
            item(ui, app, "Ignore All", "review.ignoreAll", json!({}));
            item(ui, app, "Add to Dictionary", "review.addToDictionary", json!({}));
        }
        ui.separator();
    }
    item(ui, app, "Cut", "edit.cut", json!({}));
    item(ui, app, "Copy", "edit.copy", json!({}));
    item(ui, app, "Paste", "edit.paste", json!({}));
    ui.separator();
    if let Some(syn) = app.canvas.context_synonyms.clone().and_then(|v| v.as_array().cloned()).filter(|a| !a.is_empty()) {
        ui.menu_button(tl!("Synonyms"), |ui| {
            for w in syn.iter().filter_map(|x| x.as_str()) {
                if ui.button(w).clicked() {
                    let _ = app.run("select.word", json!({}));
                    let (a, b) = app.session.sel.ordered();
                    let trimmed = app.session.doc.para_at(&a).and_then(|p| p.text.get(a.off..b.off)).map(|t| t.trim_end().len()).unwrap_or(0);
                    let end = wordcraft_doc::Pos { off: a.off + trimmed, ..b };
                    app.session.sel = wordcraft_engine::Selection { anchor: a, focus: end };
                    let _ = app.run("text.insert", json!({"text": w, "raw": true}));
                    ui.close();
                }
            }
        });
    }
    item(ui, app, "Font…", "ui.dialog", json!({"name": "font"}));
    item(ui, app, "Paragraph…", "ui.dialog", json!({"name": "paragraph"}));
    item(ui, app, "Link…", "ui.dialog", json!({"name": "link"}));
    item(ui, app, "New Comment", "review.newComment", json!({}));
    if !wordcraft_engine::cmd::fields::selected(&app.session).is_empty() {
        ui.separator();
        item(ui, app, tl!("Update Field"), "references.updateFields", json!({}));
        item(ui, app, tl!("Edit Field…"), "fields.setCode", json!({}));
        item(ui, app, tl!("Toggle Field Codes"), "fields.toggleCode", json!({}));
    } else if wordcraft_engine::cmd::references::caret_in_toc(&app.session) {
        // The TOC field sits in the table's heading; its entries are plain paragraphs.
        ui.separator();
        item(ui, app, tl!("Update Field"), "references.updateToc", json!({}));
        item(ui, app, tl!("Remove Table of Contents"), "references.removeToc", json!({}));
    }
    let selected_object = wordcraft_engine::cmd::objects::selected(&app.session).is_some();
    if selected_object || app.session.sel.focus.path.cell().is_some() {
        item(ui, app, "View Alt Text…", "view.altTextPane", json!({"value": true}));
    }
    // A selected picture, shape, text box or chart: its own items, then Wrap Text (#513).
    let picture = crate::ribbon::has_picture_selected(&app.session);
    let object = wordcraft_engine::cmd::objects::object_selection(&app.session).is_some();
    if picture || object {
        ui.separator();
    }
    if picture {
        item(ui, app, "Change Picture…", "ui.changePicture", json!({}));
        item(ui, app, "Reset Picture", "picture.reset", json!({}));
        item(ui, app, "Size and Crop…", "ui.tab", json!({"tab": "Picture Format"}));
    }
    if picture || object {
        // A numbered caption under (or over) the picture, shape, text box or chart (#1230).
        item(ui, app, "Insert Caption…", "references.caption", json!({}));
    }
    if object {
        ui.menu_button(tl!("Wrap Text"), |ui| crate::ribbon::wrap_text_items(ui, app));
    }
    if app.session.sel.focus.path.cell().is_some() {
        // The table's items follow what is selected, as in Word (2019, Windows).
        let pick = table_pick(&app.session);
        ui.separator();
        ui.menu_button(tl!("Insert"), |ui| {
            item(ui, app, "Insert Columns to the Left", "table.insertColumnLeft", json!({}));
            item(ui, app, "Insert Columns to the Right", "table.insertColumnRight", json!({}));
            item(ui, app, "Insert Rows Above", "table.insertRowAbove", json!({}));
            item(ui, app, "Insert Rows Below", "table.insertRowBelow", json!({}));
        });
        // Every Delete is there whatever is selected, as on Word's Delete button: with the caret
        // in a cell, Delete Table is how the table goes (#1198).
        ui.menu_button(tl!("Delete"), |ui| {
            item(ui, app, "Delete Cells", "table.deleteCells", json!({}));
            item(ui, app, "Delete Columns", "table.deleteColumn", json!({}));
            item(ui, app, "Delete Rows", "table.deleteRow", json!({}));
            item(ui, app, "Delete Table", "table.deleteTable", json!({}));
        });
        if pick == TablePick::Cell {
            item(ui, app, "Split Cells", "table.split", json!({}));
        }
        if matches!(pick, TablePick::Cells | TablePick::Rows | TablePick::Columns) {
            item(ui, app, "Merge Cells", "table.merge", json!({}));
        }
        if matches!(pick, TablePick::Rows | TablePick::Columns | TablePick::Table) {
            item(ui, app, "Distribute Rows", "table.distributeRows", json!({}));
            item(ui, app, "Distribute Columns", "table.distributeColumns", json!({}));
        }
        if pick == TablePick::Table {
            ui.menu_button(tl!("AutoFit"), |ui| {
                item(ui, app, "AutoFit Contents", "table.autofit", json!({"mode": "contents"}));
                item(ui, app, "AutoFit Window", "table.autofit", json!({"mode": "window"}));
                item(ui, app, "Fixed Column Width", "table.autofit", json!({"mode": "fixed"}));
            });
        }
        item(ui, app, "Text Direction", "table.textDirection", json!({}));
        if pick == TablePick::Table {
            item(ui, app, "Insert Caption…", "references.caption", json!({}));
        }
        item(ui, app, "Table Properties…", "table.properties", json!({}));
    }
}

/// What of a table the selection is: Word's context menu offers different table items for each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TablePick {
    /// The caret or text in one cell, or that one cell.
    Cell,
    /// Cells of more than one row or column, but not whole rows or columns.
    Cells,
    Rows,
    Columns,
    Table,
}

fn table_pick(s: &wordcraft_engine::Session) -> TablePick {
    if let Some(r) = s.cell_range()
        && let Some(t) = s.doc.table(r.story, &r.table)
    {
        let all_rows = r.rows == (0, t.rows.len().saturating_sub(1));
        let all_cols = r.cols == (0, t.cols().saturating_sub(1));
        return match (all_rows, all_cols) {
            (true, true) => TablePick::Table,
            (true, false) => TablePick::Columns,
            (false, true) => TablePick::Rows,
            _ if r.cells(t).len() > 1 => TablePick::Cells,
            _ => TablePick::Cell,
        };
    }
    // Text running from one cell into another of the same table.
    match (s.sel.anchor.path.cell(), s.sel.focus.path.cell()) {
        (Some((ta, ra, ca)), Some((tb, rb, cb))) if ta == tb && (ra, ca) != (rb, cb) => TablePick::Cells,
        _ => TablePick::Cell,
    }
}

/// The simple field at or just before `pos` when it shows its code (View › Field Codes, or its
/// own toggle): where it is.
fn field_showing_code(app: &WordApp, pos: &wordcraft_doc::Pos) -> Option<wordcraft_doc::Pos> {
    let para = app.session.doc.para_at(pos)?;
    let width = wordcraft_doc::para::OBJ.len_utf8();
    [Some(pos.off), pos.off.checked_sub(width)].into_iter().flatten().find_map(|off| match para.object_at(off) {
        Some(wordcraft_doc::para::InlineObject::Field { code, .. }) if *code != app.session.view.field_codes => {
            Some(wordcraft_doc::Pos { off, ..pos.clone() })
        }
        _ => None,
    })
}

/// Render options for this view's page rasters: marks, markup, dark page, header/body dimming.
fn page_render_options(app: &WordApp, dim_body: bool) -> wordcraft_render::RenderOptions {
    let mut opts = screen_render_options();
    opts.display.marks = app.session.view.marks;
    opts.display.always = app.session.prefs.marks;
    opts.display.placeholders = true;
    opts.display.markup = app.session.view.show_markup;
    // Ink Replay draws the ink itself, stroke by stroke, over pages without it.
    opts.display.hide_ink = app.session.view.hide_ink || app.session.view.draw.replay;
    opts.display.revisions = app.session.prefs.markup.clone();
    opts.dark = app.session.view.dark_mode;
    opts.dark_paper = wordcraft_render::DARK_PAPER;
    opts.display.dim_header = !dim_body;
    opts.display.dim_body = dim_body;
    opts
}

/// The caret colour that shows against `bg`: black or white, whichever contrasts more (WCAG
/// contrast ratio), as Word's caret inverts what lies under it (#299). A white caret on white
/// paper, or a black one on a dark page colour or highlight, would vanish.
pub(crate) fn caret_contrast(bg: wordcraft_doc::props::Rgb) -> Color32 {
    let lin = |v: u8| {
        let c = v as f32 / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    let l = 0.2126 * lin(bg.0) + 0.7152 * lin(bg.1) + 0.0722 * lin(bg.2);
    // Contrast with black (l + 0.05) / 0.05 against with white 1.05 / (l + 0.05).
    if (l + 0.05) * (l + 0.05) >= 0.05 * 1.05 { Color32::BLACK } else { Color32::WHITE }
}

/// The caret colour at page point (`x`, `y`) of page `page`: [`caret_contrast`] of the paper,
/// shading or highlight there. Cached until the layout, the view or the point changes, so the
/// blink doesn't rebuild the page's draw list every frame.
fn caret_color_at(app: &mut WordApp, layout: &std::sync::Arc<DocLayout>, page: usize, x: f32, y: f32, view: u64, dim_body: bool) -> Color32 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (std::sync::Arc::as_ptr(layout) as usize, page, x.to_bits(), y.to_bits(), view).hash(&mut h);
    let key = h.finish();
    if let Some((k, c)) = app.canvas.caret_bg
        && k == key
    {
        return c;
    }
    let Some(p) = layout.pages.get(page) else { return Color32::BLACK };
    let bg = wordcraft_render::background_at(&app.session.doc, p, &page_render_options(app, dim_body), x, y);
    let c = caret_contrast(bg);
    app.canvas.caret_bg = Some((key, c));
    c
}

/// Render options for page rasters shown on screen: on macOS, text is darkened the way the system
/// draws it, so a page looks as it does in other Mac apps (exports never are).
pub(crate) fn screen_render_options() -> wordcraft_render::RenderOptions {
    wordcraft_render::RenderOptions { text_darkening: cfg!(target_os = "macos"), ..Default::default() }
}

/// The hyperlink under the pointer at (x, y) on `page`, where `pos` is the caret position the
/// point hits. The hit snaps to the nearest text, so the link only counts when the point is on
/// the linked character itself, not beside, above or below it (issue #413).
fn link_under(app: &WordApp, layout: &DocLayout, page: usize, x: f32, y: f32, pos: &Pos) -> Option<String> {
    let doc = &app.session.doc;
    let para = doc.para_at(pos)?;
    let at = wordcraft_geom::Point::new(x, y);
    // The caret falls between characters: the one under the point is on either side of it.
    [(pos.off, para.next_boundary(pos.off)), (para.prev_boundary(pos.off), pos.off)].into_iter().filter(|(a, b)| a < b).find_map(|(a, b)| {
        let link = para.props_of_char(a).link.clone().filter(|l| !l.is_empty())?;
        let (from, to) = (Pos { off: a, ..pos.clone() }, Pos { off: b, ..pos.clone() });
        layout.selection_rects(doc, &from, &to, page).into_iter().any(|(pi, r)| pi == page && r.contains(at)).then_some(link)
    })
}

/// A link to a hidden bookmark (`#_Toc…`, `#_Ref…`): a name the program made, which nobody
/// chose or sees, so the hover tip says where it goes instead of showing it (#2177).
fn is_generated_bookmark_link(link: &str) -> bool {
    link.strip_prefix("#_").is_some()
}

/// Whether Ctrl/⌘+click may hand a document's hyperlink to the system: web and email links only,
/// so a document can't launch `file:` paths, programs or custom-scheme handlers.
fn is_followable_link(url: &str) -> bool {
    wordcraft_doc::link::is_web_or_mail_link(url)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table_resize::tests::{H, cell, screen, steps, table_window};

    /// A window-following layout size (#1876, Read Mode): applied at once on entry or when forced,
    /// held while the window is dragged, applied once the size has been still for the settle time.
    #[test]
    fn settle_waits_for_a_drag_to_stop() {
        let mut s = Settle::default();
        assert!(s.entering());
        assert!(s.apply(vec2(1400.0, 700.0), 1.0, true, false), "entering applies at once");
        assert!(!s.apply(vec2(1400.0, 700.0), 1.01, false, false), "nothing changed");
        assert!(!s.apply(vec2(1300.0, 700.0), 1.02, true, false), "a drag frame waits");
        assert!(!s.apply(vec2(1200.0, 700.0), 1.10, true, false), "still dragging");
        assert!(!s.apply(vec2(1200.0, 700.0), 1.20, true, false), "not settled yet");
        assert!(s.apply(vec2(1200.0, 700.0), 1.11 + RESIZE_SETTLE, true, false), "settled");
        assert!(s.apply(vec2(1100.0, 700.0), 2.0, true, true), "forced applies mid-drag");
        assert!(s.apply(vec2(1100.0, 700.0), 5.0, true, false), "a zoom with a still window applies now");
        s.leave();
        assert!(s.entering());
    }

    /// #2545: notes belong to the body editing context, not the faded header/footer context.
    #[test]
    fn editing_notes_keeps_the_body_and_active_note_opaque() {
        use wordcraft_layout::display::{Draw, page_display};
        for command in ["references.footnote", "references.endnote"] {
            let mut app = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("Body marker.")), Default::default());
            app.run(command, json!({"text": "Note marker."})).unwrap();
            let note = app.session.sel.focus.story;
            assert!(matches!(part_kind(&app, note), Some(PartKind::Footnote | PartKind::Endnote)));
            app.run("insert.header", json!({"text": "Header marker."})).unwrap();
            let header = app.session.sel.focus.story;
            for story in [note, StoryRef::Body, header] {
                app.session.sel = wordcraft_engine::Selection::caret(app.session.doc.end_of(story));
                let layout = app.session.layout();
                for dark in [false, true] {
                    app.session.view.dark_mode = dark;
                    let opts = page_render_options(&app, dims_body(&app, &layout));
                    let draws = page_display(&app.session.doc, &layout.pages[0], &opts.display);
                    for marker in ["Body", "Note", "Header"] {
                        let alphas: Vec<f32> = draws
                            .iter()
                            .filter_map(|d| match d {
                                Draw::Glyphs { text, alpha, .. } if text.contains(marker) => Some(*alpha),
                                _ => None,
                            })
                            .collect();
                        assert!(!alphas.is_empty(), "{command}: {marker} is drawn");
                        let active = if marker == "Header" { story == header } else { story != header };
                        assert!(
                            alphas.iter().all(|a| if active { *a == 1.0 } else { *a > 0.0 && *a < 1.0 }),
                            "{command}, {story:?}, dark={dark}, {marker}: {alphas:?}"
                        );
                    }
                }
            }
        }
    }

    /// What `page_image` replaced: the raster un-premultiplied, for egui to premultiply again.
    fn by_straight_alpha(img: &wordcraft_render::Rendered) -> egui::ColorImage {
        egui::ColorImage::from_rgba_unmultiplied([img.width as usize, img.height as usize], &img.to_straight())
    }

    /// #2177: only a link to a program-made hidden bookmark hides its name in the hover tip.
    #[test]
    fn hover_tip_hides_generated_bookmark_names_only() {
        assert!(is_generated_bookmark_link("#_Toc123456"));
        assert!(is_generated_bookmark_link("#_Ref42"));
        assert!(!is_generated_bookmark_link("#Chapter1"));
        assert!(!is_generated_bookmark_link("https://example.com/_x"));
        assert!(!is_generated_bookmark_link(""));
    }

    #[test]
    fn page_image_keeps_every_pixel_the_straight_alpha_round_trip_gave() {
        // Every premultiplied pixel there is: a channel from 0 up to its alpha, for each alpha.
        let mut pixels = Vec::new();
        for a in 0..=255u8 {
            for c in 0..=a {
                pixels.extend([c, a, a - c, a]);
            }
        }
        let every = wordcraft_render::Rendered { width: (pixels.len() / 4) as u32, height: 1, pixels };
        assert!(page_image(&every).pixels == by_straight_alpha(&every).pixels, "a premultiplied pixel changed");
        // And real pages as the canvas draws them: text, a table, a picture.
        let mut s = wordcraft_engine::Session::new(wordcraft_engine::sample::sample_document());
        let layout = s.layout();
        assert!(!layout.pages.is_empty());
        for page in &layout.pages {
            let img = wordcraft_render::render_page(&s.doc, page, 2.0, &screen_render_options());
            let ours = page_image(&img);
            assert_eq!(ours.size, [img.width as usize, img.height as usize]);
            assert!(ours.pixels == by_straight_alpha(&img).pixels, "a page pixel changed");
        }
    }

    #[test]
    fn wheel_scrolls_while_drag_selecting() {
        assert!(wheel_hovered(true, false, false));
        assert!(wheel_hovered(true, true, true), "wheel keeps scrolling during a drag-select");
        assert!(!wheel_hovered(true, true, false), "another widget's drag still owns the wheel");
        assert!(!wheel_hovered(false, true, true));
    }

    /// #1772: the page-turn bar at the bottom right covered the last lines of the column under it.
    #[test]
    fn reading_columns_end_above_the_page_turn_bar() {
        let scale = PX_PER_PT;
        for (w, h) in [(1280.0, 740.0), (900.0, 700.0), (2000.0, 1200.0)] {
            for requested in [None, Some(180.0), Some(350.0), Some(612.0)] {
                let (_, ph) = reading_size(vec2(w, h), scale, requested);
                let bottom = GAP + ph * scale;
                assert!(bottom <= h - READ_NAV_BAR + 0.5, "{w}×{h} {requested:?}: column ends at {bottom}, bar starts at {}", h - READ_NAV_BAR);
            }
        }
    }

    /// #1772: a chosen column width (or a resized window) left the last visible column cut off at
    /// the right edge. The reading viewport shows only whole columns, centred.
    #[test]
    fn reading_viewport_shows_whole_columns() {
        let scale = PX_PER_PT;
        for (w, h) in [(1280.0, 740.0), (900.0, 700.0), (1440.0, 820.0), (500.0, 600.0)] {
            let full = Rect::from_min_size(pos2(10.0, 20.0), vec2(w, h));
            for requested in [None, Some(180.0), Some(240.0), Some(350.0), Some(612.0)] {
                for zoom in [0.75, 1.0, 1.5] {
                    let (cw, _) = reading_size(full.size(), scale * zoom, requested);
                    let column = cw * scale * zoom;
                    let area = reading_viewport(full, column, scale * zoom);
                    assert!(full.contains_rect(area), "inside the canvas");
                    assert_eq!(area.height(), full.height());
                    assert!((area.center().x - full.center().x).abs() < 0.5, "centred");
                    // Columns at rest start at GAP + k·step from the viewport's left edge. Past
                    // the whole ones, only a column short by under half a point each may show.
                    let step = column + GAP;
                    let whole = ((area.width() - GAP) / step + 1e-3).floor().max(1.0);
                    let used = whole * step + GAP;
                    let short = used + step - area.width();
                    assert!(
                        area.width() <= used + 0.5 || whole == 1.0 || short <= (whole + 1.0) * 0.5 * scale * zoom + 0.5,
                        "{w}×{h} {requested:?} {zoom}: {} wide shows a cut column (columns use {used})",
                        area.width()
                    );
                }
            }
        }
        // With no width chosen the columns are sized to fill the canvas exactly, so none may be
        // dropped: the stored width (pt) and back to px must still fit every one of them.
        for zoom in [0.75, 1.0, 1.25, 1.5] {
            let scale = PX_PER_PT * zoom;
            for w in (300..=4000).step_by(7) {
                let full = Rect::from_min_size(pos2(0.0, 0.0), vec2(w as f32, 700.0));
                let count = (full.width() / 295.0).round().clamp(1.0, 5.0);
                let px = (full.width() - (count + 1.0) * GAP) / count;
                if px < 192.0 {
                    continue; // the minimum width overflows; whole columns then shrink the view
                }
                let (cw, _) = reading_size(full.size(), scale, None);
                let column = cw * scale;
                let area = reading_viewport(full, column, scale);
                let needed = count * column + (count + 1.0) * GAP;
                assert!(area.width() >= needed - 0.5, "{w} at {zoom}: {} wide drops a column of {count} ({needed})", area.width());
            }
        }
        // Junk sizes never panic and fall back to the whole canvas.
        let full = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
        assert_eq!(reading_viewport(full, f32::NAN, 1.0), full);
        assert_eq!(reading_viewport(full, 0.0, f32::NAN), full);
    }

    #[test]
    fn reading_viewport_keeps_columns_when_the_window_shrinks_a_little() {
        // The column width is only re-laid out when it changes by more than half a point, so a
        // window a few pixels narrower keeps slightly too wide columns: none may drop out.
        for (zoom, shrink) in [(1.0, 1.0), (1.0, 3.0), (1.5, 1.0), (1.5, 3.0), (0.75, 1.0)] {
            let scale = PX_PER_PT * zoom;
            for w in (300..=4000).step_by(7) {
                let before = vec2(w as f32, 700.0);
                let count = (before.x / 295.0).round().clamp(1.0, 5.0);
                if (before.x - (count + 1.0) * GAP) / count < 192.0 {
                    continue;
                }
                let after = before - vec2(shrink, 0.0);
                if (after.x / 295.0).round() != count {
                    continue; // a different column count reflows anyway
                }
                let (kept, _) = reading_size(before, scale, None);
                let (fresh, _) = reading_size(after, scale, None);
                if (kept - fresh).abs() > 0.5 {
                    continue; // re-laid out at once
                }
                let full = Rect::from_min_size(pos2(0.0, 0.0), after);
                let area = reading_viewport(full, kept * scale, scale);
                assert!(
                    area.width() >= full.width() - 0.5,
                    "{w}-{shrink} at {zoom}: kept {kept}pt columns, view narrowed to {} of {}",
                    area.width(),
                    full.width()
                );
            }
        }
    }

    #[test]
    fn reading_animation_eases_then_lands_exactly_on_column_start() {
        let goal = 330.0;
        let one = reading_animation_step(0.0, goal, 1.0 / 60.0);
        assert!(one > 0.0 && one < goal);
        let mut pos = one;
        for _ in 0..60 {
            let next = reading_animation_step(pos, goal, 1.0 / 60.0);
            assert!((pos..=goal).contains(&next));
            pos = next;
        }
        assert_eq!(pos, goal);
        assert!(reading_animation_step(500.0, goal, 0.1).is_finite());
    }

    #[test]
    fn reading_wheel_snaps_one_column_per_tick_and_respects_touchpads() {
        let ev = |unit, y| egui::Event::MouseWheel { unit, delta: vec2(0.0, y), phase: egui::TouchPhase::Move, modifiers: egui::Modifiers::NONE };
        let mut partial = 0.0;
        for _ in 0..6 {
            assert_eq!(read_wheel_turns(&[ev(egui::MouseWheelUnit::Point, -65.0)], true, &mut partial), 1);
            assert_eq!(partial, 0.0, "a large wheel tick cannot spill into the next column");
        }
        assert_eq!(read_wheel_turns(&[ev(egui::MouseWheelUnit::Line, -1.0)], true, &mut partial), 1);
        assert_eq!(read_wheel_turns(&[ev(egui::MouseWheelUnit::Line, 1.0)], true, &mut partial), -1);
        assert_eq!(read_wheel_turns(&[ev(egui::MouseWheelUnit::Point, -20.0)], true, &mut partial), 0);
        assert_eq!(read_wheel_turns(&[ev(egui::MouseWheelUnit::Point, -20.0)], true, &mut partial), 0);
        assert_eq!(read_wheel_turns(&[ev(egui::MouseWheelUnit::Point, -20.0)], true, &mut partial), 1);
        assert_eq!(read_wheel_turns(&[ev(egui::MouseWheelUnit::Line, -1.0)], false, &mut partial), 0);
        let (rects, size) = place_read_pages(&[(240.0, 500.0); 10], 1.0, vec2(1100.0, 600.0));
        let last_left = rects.last().unwrap().left();
        assert!((size.x - 1100.0 - (last_left - GAP)).abs() < 1.0, "last column aligns against the pane");
        assert!(reading_size(vec2(1440.0, 750.0), PX_PER_PT, Some(612.0)).0 <= 612.0);
    }

    /// #299: the caret is black on light backgrounds and white on dark ones, whatever the UI
    /// theme: on white paper, a dark page colour, a dark page (Switch Modes) and a highlight.
    #[test]
    fn caret_contrasts_with_what_lies_under_it() {
        use wordcraft_doc::props::Rgb;
        assert_eq!(caret_contrast(Rgb::WHITE), Color32::BLACK);
        assert_eq!(caret_contrast(Rgb::BLACK), Color32::WHITE);
        assert_eq!(caret_contrast(Rgb(0xFF, 0xFF, 0x00)), Color32::BLACK, "yellow highlight");
        assert_eq!(caret_contrast(Rgb(0x00, 0x00, 0x80)), Color32::WHITE, "dark blue");
        assert_eq!(caret_contrast(Rgb(0x33, 0x33, 0x33)), Color32::WHITE, "dark paper");
        assert_eq!(caret_contrast(Rgb(0xC0, 0xC0, 0xC0)), Color32::BLACK, "light grey");

        let doc = wordcraft_doc::Document::from_text("Hello WordCraft");
        let mut a = WordApp::new(wordcraft_engine::Session::new(doc), Default::default());
        let at = |a: &mut WordApp, off: usize| {
            let layout = a.session.layout();
            let c = layout.caret_on(&Pos::body(0, off), 0).unwrap();
            let view = view_key(a, false, None);
            caret_color_at(a, &layout, c.page, c.x, c.top + c.height / 2.0, view, false)
        };
        assert_eq!(at(&mut a, 2), Color32::BLACK, "white paper");
        a.run("design.pageColor", json!({"color": "#102040"})).unwrap();
        assert_eq!(at(&mut a, 2), Color32::WHITE, "dark page colour");
        a.run("design.pageColor", json!({})).unwrap();
        assert_eq!(at(&mut a, 2), Color32::BLACK, "page colour removed");
        a.session.view.dark_mode = true;
        assert_eq!(at(&mut a, 2), Color32::WHITE, "dark page");
        a.session.view.dark_mode = false;
        a.run("select.text", json!({"text": "Hello"})).unwrap();
        a.run("format.highlight", json!({"color": "black"})).unwrap();
        assert_eq!(at(&mut a, 2), Color32::WHITE, "inside a black highlight");
        assert_eq!(at(&mut a, 9), Color32::BLACK, "past it");
        assert_eq!(at(&mut a, 2), Color32::WHITE, "again, from the cache");
    }

    /// #299: the caret's colour is worked out only when the caret is drawn: with text selected
    /// there is no caret, so the page's draw list isn't built for it.
    #[test]
    fn caret_colour_is_not_worked_out_while_the_caret_is_hidden() {
        let mut a = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("Hello WordCraft")), Default::default());
        a.run("select.text", json!({"text": "Hello"})).unwrap();
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
            |ui, app: &mut WordApp| {
                let ctx = ui.ctx().clone();
                app.logic(&ctx);
                app.ui(ui);
            },
            a,
        );
        h.run_steps(4);
        assert!(h.state().canvas.caret_bg.is_none(), "no caret, no colour lookup");
    }

    /// #167: dragging a ruler's margin edge sets that margin, snapped, never negative, and
    /// always leaving an inch of text.
    #[test]
    fn margin_drags_are_clamped() {
        let s = wordcraft_doc::section::SectionProps {
            page_w: 612.0,
            page_h: 792.0,
            margin_left: 72.0,
            margin_right: 72.0,
            margin_top: 72.0,
            margin_bottom: 72.0,
            gutter: 0.0,
            ..Default::default()
        };
        assert_eq!(dragged_margin(MarginEdge::Left, 100.0, &s), 99.0, "snapped to 1/16 inch");
        assert_eq!(dragged_margin(MarginEdge::Right, 612.0 - 36.0, &s), 36.0);
        assert_eq!(dragged_margin(MarginEdge::Left, -50.0, &s), 0.0, "never negative");
        assert_eq!(dragged_margin(MarginEdge::Left, 600.0, &s), 612.0 - 72.0 - 72.0, "an inch of text is left");
        assert_eq!(dragged_margin(MarginEdge::Right, 0.0, &s), 612.0 - 72.0 - 72.0);
        assert_eq!(dragged_margin(MarginEdge::Top, 9.0, &s), 9.0);
        assert_eq!(dragged_margin(MarginEdge::Bottom, 100.0, &s), 792.0 - 72.0 - 72.0);
        let g = wordcraft_doc::section::SectionProps { gutter: 36.0, ..s.clone() };
        assert_eq!(dragged_margin(MarginEdge::Left, 144.0, &g), 108.0, "the gutter isn't margin");
        assert_eq!(dragged_margin(MarginEdge::Left, f32::NAN, &s), 72.0, "junk keeps the margin");

        // Through the command: the result is applied and is one undo step.
        let mut app = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), Default::default());
        let sect = wordcraft_engine::cmd::page::sect(&app.session);
        let v = dragged_margin(MarginEdge::Left, sect.page_w, &sect);
        app.run("layout.margins", json!({"left": v})).unwrap();
        let after = wordcraft_engine::cmd::page::sect(&app.session);
        assert!(after.page_w - after.margin_left - after.margin_right - after.gutter >= MIN_TEXT - 0.01);
        assert!(app.session.undo());
        assert_eq!(wordcraft_engine::cmd::page::sect(&app.session).margin_left, sect.margin_left);
    }

    /// #2914: on an even page of a mirrored layout the page is the odd page reflected, so dragging
    /// its visible left edge edits the stored right margin and the visible right edge the left one.
    #[test]
    fn ruler_margin_drags_on_even_mirrored_pages_move_the_visible_edge() {
        let mut app = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("one")), Default::default());
        app.session.doc.settings.mirror_margins = true;
        app.run("layout.margins", json!({"left": 72.0, "right": 36.0})).unwrap();
        app.run("caret.docEnd", json!({})).unwrap();
        app.run("insert.pageBreak", json!({})).unwrap();
        let sect = wordcraft_engine::cmd::page::sect(&app.session);
        let body = |app: &mut WordApp, page: usize| {
            let l = app.session.layout();
            let b = l.pages.get(page).expect("the page exists").body;
            (b.x, b.right(), l.pages[page].number)
        };
        let (x, right, number) = body(&mut app, 1);
        assert_eq!(number, 2, "the second page is even");
        assert!((x - 36.0).abs() < 0.01 && (right - (sect.page_w - 72.0)).abs() < 0.01, "mirrored: outside margin on the left ({x}, {right})");
        // Odd pages and unmirrored layouts keep the plain mapping.
        assert_eq!(margin_drag(MarginEdge::Left, 90.0, &sect, false), (MarginEdge::Left, 90.0));
        assert_eq!(margin_drag(MarginEdge::Right, sect.page_w - 90.0, &sect, false), (MarginEdge::Right, 90.0));

        // The visible left edge of the even page, dragged to 90 pt, becomes the right margin.
        let (edge, v) = margin_drag(MarginEdge::Left, 90.0, &sect, true);
        assert_eq!(edge, MarginEdge::Right);
        app.run("layout.margins", json!({edge.param(): v})).unwrap();
        let after = wordcraft_engine::cmd::page::sect(&app.session);
        assert_eq!((after.margin_left, after.margin_right), (72.0, 90.0), "the left margin was not touched");
        let (x, right, _) = body(&mut app, 1);
        assert!((x - 90.0).abs() < 0.01 && (right - (sect.page_w - 72.0)).abs() < 0.01, "the visible left edge moved to the pointer ({x}, {right})");
        let (x, right, _) = body(&mut app, 0);
        assert!((x - 72.0).abs() < 0.01 && (right - (sect.page_w - 90.0)).abs() < 0.01, "the odd page follows ({x}, {right})");

        // The visible right edge, dragged to 500 pt, becomes the left margin (snapped to 1/16 inch).
        let sect = after;
        let (edge, v) = margin_drag(MarginEdge::Right, 500.0, &sect, true);
        assert_eq!(edge, MarginEdge::Left);
        app.run("layout.margins", json!({edge.param(): v})).unwrap();
        let (_, right, _) = body(&mut app, 1);
        assert!((right - 500.0).abs() <= 2.25, "the visible right edge is at the pointer ({right})");
        // Top and bottom are not mirrored.
        assert_eq!(margin_drag(MarginEdge::Top, 50.0, &sect, true), (MarginEdge::Top, dragged_margin(MarginEdge::Top, 50.0, &sect)));
    }

    /// Show revisions in balloons: a document whose only revision is a deletion gets the markup
    /// area for its balloon; the other modes have nothing to show there, and neither does the view
    /// while the Comments pane is open.
    #[test]
    fn a_deletion_alone_opens_the_markup_area_when_revisions_go_in_balloons() {
        let mut a = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), Default::default());
        a.run("document.setText", json!({"text": "keep gone"})).unwrap();
        a.run("review.trackChanges", json!({"value": true})).unwrap();
        a.run("select.range", json!({"anchor": {"block": 0, "off": 5}, "focus": {"block": 0, "off": 9}})).unwrap();
        a.run("text.delete", json!({})).unwrap();
        assert_eq!(markup_width(&a), 0.0, "comments and formatting only: nothing to show");
        a.run("review.trackingOptions", json!({"balloons": "revisions"})).unwrap();
        assert!(markup_width(&a) > 0.0, "the deletion's balloon needs the markup area");
        a.run("view.commentsPane", json!({"value": true})).unwrap();
        assert_eq!(markup_width(&a), 0.0);
        a.run("view.commentsPane", json!({"value": false})).unwrap();
        a.run("review.trackingOptions", json!({"insertionsDeletions": false})).unwrap();
        assert_eq!(markup_width(&a), 0.0, "deletions not shown at all");
    }

    /// #549: presses count as double/triple as they go down; slow or far presses start again.
    #[test]
    fn presses_count_up_to_three() {
        let at = pos2(100.0, 100.0);
        assert_eq!(press_count(None, 5.0, at, 0.3, 6.0), 1);
        assert_eq!(press_count(Some((5.0, at, 1)), 5.1, at, 0.3, 6.0), 2);
        assert_eq!(press_count(Some((5.1, at, 2)), 5.2, at + vec2(3.0, 0.0), 0.3, 6.0), 3);
        assert_eq!(press_count(Some((5.2, at, 3)), 5.3, at, 0.3, 6.0), 3, "stays a triple");
        assert_eq!(press_count(Some((5.0, at, 1)), 5.5, at, 0.3, 6.0), 1, "too slow");
        assert_eq!(press_count(Some((5.0, at, 1)), 5.1, at + vec2(20.0, 0.0), 0.3, 6.0), 1, "too far");
        assert_eq!(press_count(Some((5.0, at, 1)), 4.0, at, 0.3, 6.0), 1, "the clock went back");
    }

    /// #549: double-click a word and drag: the selection grows by whole words; triple-click and
    /// drag: by whole paragraphs (Word's behaviour).
    #[test]
    fn multi_click_drag_extends_by_units() {
        use egui::{Event, PointerButton};
        let mut a = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), Default::default());
        a.run("text.insert", json!({"text": "Alpha beta gamma delta\rSecond para\rThird para"})).unwrap();
        a.run("view.commentsPane", json!({"value": false})).unwrap();
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).with_step_dt(1.0 / 60.0).build_ui_state(
            |ui, app: &mut WordApp| {
                let ctx = ui.ctx().clone();
                app.logic(&ctx);
                app.ui(ui);
            },
            a,
        );
        for _ in 0..6 {
            h.step();
        }
        let screen = |h: &mut egui_kittest::Harness<'_, WordApp>, pos: Pos| {
            let c = h.state_mut().session.layout().caret(&pos).expect("caret");
            page_to_screen(h.state_mut(), c.page, c.x + 1.0, c.top + c.height / 2.0).expect("on screen")
        };
        let button =
            |at: Pos2, pressed: bool| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        let multi_drag = |h: &mut egui_kittest::Harness<'_, WordApp>, from: Pos2, to: Pos2, clicks: usize| {
            h.event(Event::PointerMoved(from));
            for i in 0..clicks {
                h.event(button(from, true));
                h.step();
                if i + 1 < clicks {
                    h.event(button(from, false));
                    h.step();
                }
            }
            for k in 1..=4 {
                h.event(Event::PointerMoved(from + (to - from) * (k as f32 / 4.0)));
                h.step();
            }
            h.event(button(to, false));
            for _ in 0..3 {
                h.step();
            }
        };
        // Double-click inside "beta", drag into "gamma": "beta gamma " is selected.
        let (from, to) = (screen(&mut h, Pos::body(0, 8)), screen(&mut h, Pos::body(0, 13)));
        multi_drag(&mut h, from, to, 2);
        let (s, e) = h.state().session.sel.ordered();
        assert_eq!((s, e), (Pos::body(0, 6), Pos::body(0, 17)), "whole words");
        // Let the double-click time pass, then triple-click the second paragraph and drag into the third.
        for _ in 0..40 {
            h.step();
        }
        let (from, to) = (screen(&mut h, Pos::body(1, 3)), screen(&mut h, Pos::body(2, 2)));
        multi_drag(&mut h, from, to, 3);
        let sel = h.state().session.sel.clone();
        assert_eq!((sel.anchor, sel.focus), (Pos::body(1, 0), Pos::body(2, 10)), "whole paragraphs");
        // A plain double-click (no drag) still selects just the word.
        h.state_mut().run("select.collapse", json!({})).unwrap();
        for _ in 0..40 {
            h.step();
        }
        let at = screen(&mut h, Pos::body(0, 1));
        multi_drag(&mut h, at, at, 2);
        let (s, e) = h.state().session.sel.ordered();
        assert_eq!((s, e), (Pos::body(0, 0), Pos::body(0, 6)));
    }

    /// #2551: dragging the vertical scrollbar shows the page at the top of the window beside the
    /// pointer ("Page 7 of 10"), and the tip goes when the button is let go.
    #[test]
    fn dragging_the_scrollbar_names_the_page_at_the_top() {
        use egui::accesskit::Role;
        use egui::{Event, PointerButton};
        use egui_kittest::kittest::Queryable;
        for hide_white_space in [false, true] {
            let mut a = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), Default::default());
            for _ in 0..9 {
                a.run("text.insert", json!({"text": "Page text"})).unwrap();
                a.run("layout.break", json!({"kind": "page"})).unwrap();
            }
            a.run("view.commentsPane", json!({"value": false})).unwrap();
            a.run("view.hideWhiteSpace", json!({"value": hide_white_space})).unwrap();
            let (rev, sel) = (a.session.rev(), a.session.sel.clone());
            let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).with_step_dt(1.0 / 60.0).build_ui_state(
                |ui, app: &mut WordApp| {
                    let ctx = ui.ctx().clone();
                    app.logic(&ctx);
                    app.ui(ui);
                },
                a,
            );
            for _ in 0..6 {
                h.step();
            }
            assert_eq!(h.state_mut().session.layout().pages.len(), 10);
            let bar = h
                .query_all_by_role(Role::ScrollBar)
                .map(|n| n.rect())
                .filter(|r| r.height() > r.width())
                .max_by(|a, b| a.height().total_cmp(&b.height()))
                .expect("the canvas's vertical scrollbar");
            let button =
                |at: Pos2, pressed: bool| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() };
            let from = pos2(bar.center().x, bar.top() + 8.0);
            h.event(Event::PointerMoved(from));
            h.step();
            assert_eq!(h.state().canvas.scrollbar_page, None, "no tip before a drag");
            h.event(button(from, true));
            h.step();
            let to = pos2(from.x, bar.top() + bar.height() * 0.65);
            for k in 1..=6 {
                h.event(Event::PointerMoved(from + (to - from) * (k as f32 / 6.0)));
                h.step();
            }
            let page = h.state().canvas.scrollbar_page.expect("a tip while the scrollbar is dragged");
            assert!((4..10).contains(&page), "a page well down the document: {page}");
            assert!(h.query_by_label(&format!("Page {} of 10", page + 1)).is_some(), "the tip names page {}", page + 1);
            h.event(button(to, false));
            h.step();
            h.step();
            assert_eq!(h.state().canvas.scrollbar_page, None, "the tip goes with the button");
            assert!(h.query_by_label(&format!("Page {} of 10", page + 1)).is_none(), "and its text");
            assert_eq!((h.state().session.rev(), &h.state().session.sel), (rev, &sel), "scrolling changes neither the document nor the selection");
        }
    }

    /// `top_page`: the page at a window's top, the one below in a gap, the last one past the end.
    #[test]
    fn the_page_at_the_top_of_the_window() {
        let rects: Vec<Rect> = (0..3).map(|i| Rect::from_min_size(pos2(0.0, i as f32 * 110.0), vec2(80.0, 100.0))).collect();
        let whole: Vec<(f32, f32)> = rects.iter().map(|r| (0.0, r.height())).collect();
        assert_eq!(top_page(&rects, &whole, 0.0), 0);
        assert_eq!(top_page(&rects, &whole, 99.0), 0);
        assert_eq!(top_page(&rects, &whole, 105.0), 1, "in the gap: the page below");
        assert_eq!(top_page(&rects, &whole, 250.0), 2);
        assert_eq!(top_page(&rects, &whole, 1e6), 2, "past the end: the last page");
        assert_eq!(top_page(&[], &[], 0.0), 0);

        // Hide White Space: the rects overlap in the hidden margins. Just past the seam the next
        // page's text shows, so that page is at the top, though the previous rect reaches further.
        let sizes = [(612.0, 792.0); 3];
        let (full, _) = place_pages(&sizes, 0.0, 1.0, 1, vec2(800.0, 600.0));
        let (moved, bands, _) = collapse_white_space(&full, &[(72.0, 720.0); 3], 1.0, 600.0);
        let seam = moved[0].min.y + bands[0].1;
        assert!(moved[0].max.y > seam + SEAM + 2.0, "the rects overlap past the seam");
        assert_eq!(top_page(&moved, &bands, seam - 2.0), 0);
        assert_eq!(top_page(&moved, &bands, seam + SEAM + 2.0), 1, "across the seam: the next page");
    }

    /// #1014: Ctrl+drag on a shape leaves it and drops a copy; a plain drag moves it.
    #[test]
    fn ctrl_drag_copies_an_object() {
        use egui::{Event, Modifiers, PointerButton};
        let mut a = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), Default::default());
        a.run("text.insert", json!({"text": "Some text"})).unwrap();
        a.run("view.commentsPane", json!({"value": false})).unwrap();
        a.run("insert.shape", json!({"kind": "rectangle"})).unwrap();
        a.run("arrange.bounds", json!({"width": 100, "height": 60, "page": 0, "x": 200, "y": 300})).unwrap();
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).with_step_dt(1.0 / 60.0).build_ui_state(
            |ui, app: &mut WordApp| {
                let ctx = ui.ctx().clone();
                app.logic(&ctx);
                app.ui(ui);
            },
            a,
        );
        for _ in 0..6 {
            h.step();
        }
        let objects = |h: &mut egui_kittest::Harness<'_, WordApp>| {
            let doc = &h.state().session.doc;
            doc.para(wordcraft_doc::StoryRef::Body, &wordcraft_doc::Path::top(0)).map_or(0, |p| p.objects.len())
        };
        let xs = |h: &mut egui_kittest::Harness<'_, WordApp>| {
            let mut v: Vec<i32> = Vec::new();
            for x in (0..600).step_by(50) {
                if h.state_mut().session.layout().find_object(0, |o| (o.rect.x - x as f32).abs() < 0.5).is_some() {
                    v.push(x);
                }
            }
            v
        };
        let drag = |h: &mut egui_kittest::Harness<'_, WordApp>, mods: Modifiers| {
            let from = page_to_screen(h.state_mut(), 0, 250.0, 330.0).expect("on screen");
            let to = page_to_screen(h.state_mut(), 0, 400.0, 330.0).expect("on screen");
            h.event(Event::ModifiersChanged(mods));
            h.event(Event::PointerMoved(from));
            h.event(Event::PointerButton { pos: from, button: PointerButton::Primary, pressed: true, modifiers: mods });
            h.step();
            for k in 1..=4 {
                h.event(Event::PointerMoved(from + (to - from) * (k as f32 / 4.0)));
                h.step();
            }
            h.event(Event::PointerButton { pos: to, button: PointerButton::Primary, pressed: false, modifiers: mods });
            for _ in 0..3 {
                h.step();
            }
            h.event(Event::ModifiersChanged(Modifiers::NONE));
            h.step();
        };
        assert_eq!((objects(&mut h), xs(&mut h)), (1, vec![200]));
        drag(&mut h, Modifiers::COMMAND);
        assert_eq!((objects(&mut h), xs(&mut h)), (2, vec![200, 350]), "the original stays, a copy lands 150pt right");
        // Without Ctrl the object under the pointer (the original) is moved, not copied again:
        // it lands on the copy.
        drag(&mut h, Modifiers::NONE);
        assert_eq!((objects(&mut h), xs(&mut h)), (2, vec![350]));
    }

    /// #856: the left margin beside body text is Word's selection bar. A click selects the line,
    /// a double-click the paragraph, a triple-click (or Ctrl/⌘+click) the document; dragging
    /// selects whole lines and Shift+click extends by lines.
    #[test]
    fn selection_bar_clicks_select_lines() {
        use egui::{Event, Modifiers, PointerButton};
        let long = "The quick brown fox jumps over the lazy dog. ".repeat(8);
        let mut a = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), Default::default());
        a.run("text.insert", json!({"text": format!("{}\rSecond para\rThird para", long.trim_end())})).unwrap();
        a.run("view.commentsPane", json!({"value": false})).unwrap();
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).with_step_dt(1.0 / 60.0).build_ui_state(
            |ui, app: &mut WordApp| {
                let ctx = ui.ctx().clone();
                app.logic(&ctx);
                app.ui(ui);
            },
            a,
        );
        for _ in 0..6 {
            h.step();
        }
        // A point in the left margin beside the line `li` lines below the one holding `pos`.
        let margin = |h: &mut egui_kittest::Harness<'_, WordApp>, pos: Pos, li: f32| {
            let c = h.state_mut().session.layout().caret(&pos).expect("caret");
            page_to_screen(h.state_mut(), c.page, 30.0, c.top + c.height * (li + 0.5)).expect("on screen")
        };
        let line_start = |h: &mut egui_kittest::Harness<'_, WordApp>, at: Pos2| {
            let (rects, scale) = (h.state().canvas.page_rects.clone(), h.state().canvas.scale);
            let layout = h.state_mut().session.layout();
            let (pg, x, y) = page_at(&rects, &layout, scale, at).expect("page");
            layout.selection_bar_at(pg, x, y).expect("in the selection bar")
        };
        let span = |h: &mut egui_kittest::Harness<'_, WordApp>, pos: &Pos| h.state_mut().session.layout().line_span(pos, 0).expect("line");
        let button =
            |at: Pos2, pressed: bool| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        let clicks_drag = |h: &mut egui_kittest::Harness<'_, WordApp>, from: Pos2, to: Pos2, clicks: usize| {
            h.event(Event::PointerMoved(from));
            for i in 0..clicks {
                h.event(button(from, true));
                h.step();
                if i + 1 < clicks {
                    h.event(button(from, false));
                    h.step();
                }
            }
            for k in 1..=4 {
                h.event(Event::PointerMoved(from + (to - from) * (k as f32 / 4.0)));
                h.step();
            }
            h.event(button(to, false));
            for _ in 0..3 {
                h.step();
            }
        };
        let pause = |h: &mut egui_kittest::Harness<'_, WordApp>| {
            for _ in 0..40 {
                h.step();
            }
        };
        // Click beside the second line: that whole line is selected, not a caret at its start.
        let at = margin(&mut h, Pos::body(0, 0), 1.0);
        let l2 = line_start(&mut h, at);
        assert!(l2.off > 0 && l2.path == wordcraft_doc::Path::top(0));
        clicks_drag(&mut h, at, at, 1);
        let (_, l2_end, _) = span(&mut h, &l2);
        assert_eq!(h.state().session.sel.ordered(), (l2.clone(), l2_end.clone()), "the line");
        // Double-click: the paragraph, mark included.
        pause(&mut h);
        clicks_drag(&mut h, at, at, 2);
        assert_eq!(h.state().session.sel.ordered(), (Pos::body(0, 0), Pos::body(1, 0)), "the paragraph");
        // Triple-click: the whole document.
        pause(&mut h);
        clicks_drag(&mut h, at, at, 3);
        assert_eq!(h.state().session.sel.ordered(), (Pos::body(0, 0), Pos::body(2, 10)), "everything");
        // Drag from beside the first line down past the third: three whole lines.
        pause(&mut h);
        let (from, to) = (margin(&mut h, Pos::body(0, 0), 0.0), margin(&mut h, Pos::body(0, 0), 2.0));
        let l3 = line_start(&mut h, to);
        clicks_drag(&mut h, from, to, 1);
        let (_, l3_end, _) = span(&mut h, &l3);
        let sel = h.state().session.sel.clone();
        assert_eq!((sel.anchor, sel.focus), (Pos::body(0, 0), l3_end), "three lines");
        // Shift+click beside "Second para" extends by lines, to that paragraph's mark.
        pause(&mut h);
        let second = margin(&mut h, Pos::body(1, 0), 0.0);
        h.event(Event::ModifiersChanged(Modifiers::SHIFT));
        h.step();
        clicks_drag(&mut h, second, second, 1);
        h.event(Event::ModifiersChanged(Modifiers::default()));
        h.step();
        let sel = h.state().session.sel.clone();
        assert_eq!((sel.anchor, sel.focus), (Pos::body(0, 0), Pos::body(2, 0)), "extended by lines");
        // Hovering the bar shows the arrow, not the I-beam.
        h.event(Event::PointerMoved(at));
        h.step();
        assert_eq!(h.output().platform_output.cursor_icon, egui::CursorIcon::Default);
    }

    /// #1085: a selected balloon's buttons work (pressing them is not a click on the page that
    /// leaves the balloon): a new comment with no text resolves and deletes from its balloon.
    #[test]
    fn an_empty_comment_balloon_deletes() {
        for body in ["", "Some text here"] {
            let mut a = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), Default::default());
            if !body.is_empty() {
                a.run("text.insert", json!({"text": body})).unwrap();
                a.run("select.text", json!({"text": "text"})).unwrap();
            }
            let id = a.run("review.newComment", json!({})).unwrap()["id"].as_u64().unwrap() as u32;
            a.run("view.commentsPane", json!({"value": false})).unwrap();
            let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
                |ui, app: &mut WordApp| {
                    let ctx = ui.ctx().clone();
                    app.logic(&ctx);
                    app.ui(ui);
                },
                a,
            );
            for _ in 0..6 {
                h.step();
            }
            let click = |h: &mut egui_kittest::Harness<'_, WordApp>, at: egui::Pos2| {
                h.event(egui::Event::PointerMoved(at));
                h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() });
                h.step();
                h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() });
                for _ in 0..3 {
                    h.step();
                }
            };
            let card = h.state().canvas.balloon_rects.iter().find(|(i, _)| *i == id).map(|(_, r)| *r).expect("the comment has a balloon");
            click(&mut h, card.left_top() + vec2(30.0, 8.0));
            assert_eq!(h.state().canvas.balloon, Some(id), "{body:?}: the click selected the balloon");
            use egui_kittest::kittest::Queryable;
            let resolve = h.get_by_label("Resolve").rect().center();
            click(&mut h, resolve);
            assert!(h.state().session.doc.comments[&id].resolved, "{body:?}: Resolve worked");
            assert_eq!(h.state().canvas.balloon, Some(id), "{body:?}: the balloon stays selected");
            let del = h.get_by_label("Delete").rect().center();
            click(&mut h, del);
            assert!(h.state().session.doc.comments.is_empty(), "{body:?}: the empty comment was deleted");
        }
    }

    /// A typed character is laid out and painted in the frame that delivers the key, not the next
    /// one: keys are handled before the canvas takes the layout it paints.
    #[test]
    fn a_keystroke_is_painted_in_its_own_frame() {
        let mut a = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), Default::default());
        a.run("text.insert", json!({"text": "Some text"})).unwrap();
        a.canvas.want_focus = true;
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
            |ui, app: &mut WordApp| {
                let ctx = ui.ctx().clone();
                app.logic(&ctx);
                app.ui(ui);
            },
            a,
        );
        for _ in 0..6 {
            h.step();
        }
        assert!(h.state().canvas.focused, "the canvas has the keyboard focus");
        h.event(egui::Event::Text("x".into()));
        h.step();
        assert_eq!(h.state().session.doc.plain_text(StoryRef::Body), "Some textx");
        let latest = h.state_mut().session.layout();
        let painted = h.state().canvas.page_keys.layout.clone();
        assert!(painted.is_some_and(|l| std::sync::Arc::ptr_eq(&l, &latest)), "the frame painted the layout with the typed character");
    }

    /// #167: a comment balloon edits in place like Word's: click it, type, leave it, and the
    /// comment has the new text as one undo step.
    /// Lays `text` out as a read-only balloon does, with a document face that covers Arabic, and
    /// returns each glyph's character and left edge.
    fn balloon_glyphs(text: &str, width: f32) -> Option<Vec<(char, f32)>> {
        let face = wordcraft_fonts::FontDb::global().fallback_for('ش', u32::MAX)?;
        let ctx = egui::Context::default();
        let mut fonts = crate::theme::font_definitions(false, false);
        crate::theme::add_fallback_faces(&mut fonts, &[face]);
        ctx.set_fonts(fonts);
        ctx.run_ui(egui::RawInput::default(), |_| {}).drop_without_applying_deltas();
        let mut out = Vec::new();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let g = balloon_text(ui.painter(), text.to_string(), egui::FontId::proportional(14.0), Color32::BLACK, width);
            for r in &g.rows {
                out.extend(r.row.glyphs.iter().map(|gl| (gl.chr, r.pos.x + gl.pos.x)));
            }
        })
        .drop_without_applying_deltas();
        Some(out)
    }

    /// Where egui draws a right-to-left balloon's words, measured: the first word on the right.
    #[test]
    fn a_right_to_left_balloon_reads_from_the_right() {
        let x = |g: &[(char, f32)], c: char| g.iter().find(|(ch, _)| *ch == c).map(|(_, x)| *x).unwrap();
        let Some(g) = balloon_glyphs("شركة اي", 400.0) else { return };
        assert!(x(&g, 'ش') > x(&g, 'ي'), "the first word is right of the second: {g:?}");
        assert!(x(&g, 'ش') > 300.0, "the line is set against the right edge: {g:?}");
        // A Latin word inside keeps its letters left to right; its brackets face it.
        let g = balloon_glyphs("الربط (APIs) هنا", 400.0).unwrap();
        assert!(x(&g, 'A') < x(&g, 's'));
        assert!(x(&g, 'ط') > x(&g, 'A') && x(&g, 'A') > x(&g, 'ه'), "{g:?}");
        // The opening bracket, on the right in Arabic, is drawn mirrored: `(APIs)` on screen.
        assert!(x(&g, '(') < x(&g, 'A') && x(&g, ')') > x(&g, 's'), "brackets face the word: {g:?}");
        // A paragraph that starts in Latin runs left to right.
        let g = balloon_glyphs("@Ahmed برجاء مراجعة", 400.0).unwrap();
        assert!(x(&g, '@') < x(&g, 'ب') && x(&g, '@') < 50.0, "{g:?}");
        assert!(x(&g, 'ب') > x(&g, 'م'), "the Arabic words still read from the right: {g:?}");
        // Wrapped rows stay inside the width.
        let long = "بيان الأنظمة المطلوب ربطها ومتطلبات التكامل وواجهات الربط البرمجي وآلية تبادل البيانات";
        let g = balloon_glyphs(long, 200.0).unwrap();
        assert!(g.iter().all(|(_, x)| *x <= 200.0), "{g:?}");
    }

    #[test]
    fn balloon_rows_put_right_to_left_words_in_display_order() {
        let row = |text: &str| {
            let info = unicode_bidi::BidiInfo::new(text, None);
            let p = info.paragraphs.first().unwrap();
            visual_row(&info, p, text, p.range.clone())
        };
        // Words swap, each word's letters stay as they are (egui shapes the word).
        assert_eq!(row("شركة اي للكهرباء"), "للكهرباء اي شركة");
        // A Latin name and a number inside Arabic keep their own order.
        assert_eq!(row("يجب ربط Odoo 19 هنا"), "هنا Odoo 19 ربط يجب");
        assert_eq!(row("Should include Meters system API"), "Should include Meters system API");
        assert!(!has_rtl("Should include Meters system API"));
        assert!(has_rtl("נא לבדוק"));
        // An empty row at the end of the text (egui's last row after a wrap) is empty, not a panic.
        let text = "شركة اي";
        let info = unicode_bidi::BidiInfo::new(text, None);
        let p = info.paragraphs.first().unwrap();
        assert_eq!(visual_row(&info, p, text, text.len()..text.len()), "");
        assert_eq!(visual_row(&info, p, text, 0..text.len() + 5), "");
    }

    #[test]
    fn a_balloon_edits_its_comment() {
        let mut a = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), Default::default());
        a.run("text.insert", json!({"text": "Some text here"})).unwrap();
        a.run("select.text", json!({"text": "text"})).unwrap();
        let id = a.run("review.newComment", json!({"text": "Original"})).unwrap()["id"].as_u64().unwrap() as u32;
        a.run("view.commentsPane", json!({"value": false})).unwrap();
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
            |ui, app: &mut WordApp| {
                let ctx = ui.ctx().clone();
                app.logic(&ctx);
                app.ui(ui);
            },
            a,
        );
        for _ in 0..6 {
            h.step();
        }
        let card = h.state().canvas.balloon_rects.iter().find(|(i, _)| *i == id).map(|(_, r)| *r).expect("the comment has a balloon");
        let at = card.left_top() + vec2(30.0, 8.0);
        h.event(egui::Event::PointerMoved(at));
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() });
        h.step();
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() });
        for _ in 0..3 {
            h.step();
        }
        assert_eq!(h.state().canvas.balloon, Some(id), "the click selected the balloon");
        let depth = h.state().session.undo_depth();
        for piece in ["Edited", " twice"] {
            h.event(egui::Event::Text(piece.into()));
            h.step();
        }
        assert_eq!(h.state().session.undo_depth(), depth, "nothing is written while typing");
        leave_field(&mut h);
        let part = h.state().session.doc.comments[&id].part;
        let text = h.state().session.doc.plain_text(StoryRef::Part(part));
        assert!(text.contains("Edited twice") && text.contains("Original"), "{text:?}");
        assert_eq!(h.state().session.undo_depth(), depth + 1, "one undo step for the edit");
        assert!(h.state_mut().session.undo());
        assert_eq!(h.state().session.doc.plain_text(StoryRef::Part(part)), "Original");
    }

    /// #960: double-clicking the top margin of a document without a header creates one and
    /// edits it (the bottom margin: a footer), as in Word; typing goes into it, and
    /// double-clicking the body leaves it. One left empty is taken away again.
    #[test]
    fn double_click_margin_creates_header_and_footer() {
        use egui::{Event, PointerButton};
        let mut a = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), Default::default());
        a.run("text.insert", json!({"text": "Body text"})).unwrap();
        a.run("view.commentsPane", json!({"value": false})).unwrap();
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 2200.0)).with_step_dt(1.0 / 60.0).build_ui_state(
            |ui, app: &mut WordApp| {
                let ctx = ui.ctx().clone();
                app.logic(&ctx);
                app.ui(ui);
            },
            a,
        );
        for _ in 0..6 {
            h.step();
        }
        let double_click = |h: &mut egui_kittest::Harness<'_, WordApp>, at: Pos2| {
            h.event(Event::PointerMoved(at));
            for _ in 0..2 {
                h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers: Default::default() });
                h.step();
                h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers: Default::default() });
                h.step();
            }
            // Let the double-click time pass before the next one.
            for _ in 0..40 {
                h.step();
            }
        };
        let kind = |h: &egui_kittest::Harness<'_, WordApp>| part_kind(h.state(), h.state().session.sel.focus.story);
        let page = h.state_mut().session.layout().pages[0].clone();
        assert!(page.header_story.is_none() && page.footer_story.is_none());
        let (x, top, bottom) = (page.body.x + 20.0, page.body.y / 2.0, (page.body.bottom() + page.h) / 2.0);
        let body = page_to_screen(h.state_mut(), 0, x, page.body.y + 6.0).expect("body on screen");
        // Top margin: a new header, the caret in it, typing goes there.
        let at = page_to_screen(h.state_mut(), 0, x, top).expect("top margin on screen");
        double_click(&mut h, at);
        assert_eq!(kind(&h), Some(PartKind::Header), "editing a new header");
        let header = h.state().session.sel.focus.story;
        h.event(Event::Text("Running head".into()));
        for _ in 0..3 {
            h.step();
        }
        assert_eq!(h.state().session.doc.plain_text(header), "Running head");
        assert_eq!(h.state().session.doc.plain_text(StoryRef::Body), "Body text");
        // Double-click the body: back in it, the header kept.
        double_click(&mut h, body);
        assert_eq!(h.state().session.sel.focus.story, StoryRef::Body);
        assert_eq!(h.state_mut().session.layout().pages[0].header_story.map(StoryRef::Part), Some(header));
        // Bottom margin: a new footer; left empty, leaving takes it away again.
        let at = page_to_screen(h.state_mut(), 0, x, bottom).expect("bottom margin on screen");
        double_click(&mut h, at);
        assert_eq!(kind(&h), Some(PartKind::Footer), "editing a new footer");
        double_click(&mut h, body);
        assert_eq!(h.state().session.sel.focus.story, StoryRef::Body);
        assert!(h.state().session.doc.last_section.footers.default.is_none(), "the empty footer is gone");
        // And a written footer stays.
        double_click(&mut h, at);
        let footer = h.state().session.sel.focus.story;
        assert_eq!(kind(&h), Some(PartKind::Footer));
        h.event(Event::Text("Page foot".into()));
        h.step();
        double_click(&mut h, body);
        assert_eq!(h.state().session.sel.focus.story, StoryRef::Body);
        assert_eq!(h.state().session.doc.plain_text(footer), "Page foot");
    }

    /// #2826: editing the default header, then turning on Different First Page: a double-click in
    /// page 1's top margin goes into page 1's own (new) header, and typing lands there.
    #[test]
    fn double_click_reaches_the_first_page_header_from_another_header() {
        use egui::{Event, PointerButton};
        let mut a = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), Default::default());
        a.run("text.insert", json!({"text": "Body text"})).unwrap();
        a.run("view.commentsPane", json!({"value": false})).unwrap();
        a.run("insert.header", json!({"text": "Head"})).unwrap();
        let head = a.session.sel.focus.story;
        a.run("layout.differentFirstPage", json!({"value": true})).unwrap();
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 2200.0)).with_step_dt(1.0 / 60.0).build_ui_state(
            |ui, app: &mut WordApp| {
                let ctx = ui.ctx().clone();
                app.logic(&ctx);
                app.ui(ui);
            },
            a,
        );
        for _ in 0..6 {
            h.step();
        }
        let page = h.state_mut().session.layout().pages[0].clone();
        assert!(page.header_story.is_none());
        let at = page_to_screen(h.state_mut(), 0, page.body.x + 20.0, page.body.y / 2.0).expect("top margin on screen");
        h.event(Event::PointerMoved(at));
        for _ in 0..2 {
            h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers: Default::default() });
            h.step();
            h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers: Default::default() });
            h.step();
        }
        let first = h.state().session.sel.focus.story;
        assert_eq!(part_kind(h.state(), first), Some(PartKind::Header));
        assert_ne!(first, head, "page 1's own header, not the default one");
        h.event(Event::Text("Cover".into()));
        for _ in 0..3 {
            h.step();
        }
        assert_eq!(h.state().session.doc.plain_text(first), "Cover");
        assert_eq!(h.state_mut().session.layout().pages[0].header_story.map(StoryRef::Part), Some(first));
    }

    /// #513: right-clicking a picture selects it and offers Wrap Text, as in Word; choosing
    /// Square there wraps text around it.
    /// #1348: an app with one comment ("Original") on some text, its balloon on screen.
    fn comment_harness() -> (egui_kittest::Harness<'static, WordApp>, u32) {
        let mut a = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), Default::default());
        a.run("text.insert", json!({"text": "Some text here"})).unwrap();
        a.run("select.text", json!({"text": "text"})).unwrap();
        let id = a.run("review.newComment", json!({"text": "Original"})).unwrap()["id"].as_u64().unwrap() as u32;
        a.run("view.commentsPane", json!({"value": false})).unwrap();
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
            |ui, app: &mut WordApp| {
                let ctx = ui.ctx().clone();
                app.logic(&ctx);
                app.ui(ui);
            },
            a,
        );
        for _ in 0..6 {
            h.step();
        }
        (h, id)
    }

    /// Click comment `id`'s balloon (from no selected balloon), so its text has the keyboard.
    fn click_balloon(h: &mut egui_kittest::Harness<'static, WordApp>, id: u32) {
        h.state_mut().canvas.balloon = None;
        for _ in 0..2 {
            h.step();
        }
        let card = h.state().canvas.balloon_rects.iter().find(|(i, _)| *i == id).map(|(_, r)| *r).expect("the comment has a balloon");
        let at = card.left_top() + vec2(30.0, 8.0);
        h.event(egui::Event::PointerMoved(at));
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() });
        h.step();
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() });
        for _ in 0..3 {
            h.step();
        }
        assert_eq!(h.state().canvas.balloon, Some(id), "the click selected the balloon");
    }

    fn type_in(h: &mut egui_kittest::Harness<'static, WordApp>, text: &str) {
        h.event(egui::Event::Text(text.into()));
        h.step();
    }

    /// Leave the comment field by clicking on the page (which also leaves the balloon).
    fn leave_field(h: &mut egui_kittest::Harness<'static, WordApp>) {
        let at = h.state().canvas.page_rects[0].center();
        h.event(egui::Event::PointerMoved(at));
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
            h.step();
        }
        for _ in 0..3 {
            h.step();
>>>>>>> theirs
        }
    }
    // The viewport barely moves between frames; the auto-scroll decides this frame's scroll before
    // the scroll area is built, so it reads last frame's viewport.
    app.canvas.viewport = Some(out.inner_rect);
}

/// Advance the vertical scroll by one screen when clicking in the track above or below the elevator (#5853).
///
/// In Word, clicking in the vertical scrollbar track above the elevator moves one screen up,
/// and clicking below it moves one screen down. Sensed here over the track regions outside the
/// elevator so egui does not jump the scroll offset to the clicked position.
///
/// Paging regions track egui's selected vertical scrollbar side (`ui.style().right_to_left`)
/// and allocated scrollbar width (`scroll_style.allocated_width()`), placing the paging bounds
/// on the left in RTL and on the right in LTR across solid, floating, and thin scroll styles.
fn scrollbar_track_paging(
    app: &mut WordApp,
    ui: &mut Ui,
    out: &egui::scroll_area::ScrollAreaOutput<(egui::Response, Vec<Rect>)>,
    scroll_style: egui::style::ScrollStyle,
) {
    let scroll_id = out.id.with(1usize);
    let dragging_bar = ui.ctx().is_being_dragged(scroll_id);
    if app.session.view.read_mode || !out.inner_rect.is_finite() || !out.content_size.is_finite() || app.canvas.scroll_max.y <= 0.0 || dragging_bar {
        return;
    }
    let step = out.inner_rect.height();
    if !step.is_finite() || step <= 0.0 {
        return;
    }
    let inner_rect = out.inner_rect;
    let full_width = scroll_style.bar_width;
    let outer_margin = scroll_style.bar_outer_margin;
    let allocated_width = scroll_style.allocated_width();
    let vertical_bar_on_left = ui.style().right_to_left;
    let (bar_left, bar_right) = if vertical_bar_on_left {
        let outer_edge = (inner_rect.min.x - allocated_width).max(ui.clip_rect().min.x) + outer_margin;
        (outer_edge, outer_edge + full_width)
    } else {
        let outer_edge = (inner_rect.max.x + allocated_width).min(ui.clip_rect().max.x) - outer_margin;
        (outer_edge - full_width, outer_edge)
    };
    if !bar_left.is_finite() || !bar_right.is_finite() || bar_right <= bar_left {
        return;
    }
    let handle_min_length = ui.spacing().scroll.handle_min_length;
    let content_h = out.content_size.y;
    let offset_y = app.canvas.scroll_offset.y;
    let max_offset_y = app.canvas.scroll_max.y;

    let from_content = |content: f32| egui::remap_clamp(content, 0.0..=content_h, inner_rect.min.y..=inner_rect.max.y);
    let handle_size = (from_content(offset_y + step) - from_content(offset_y)).max(handle_min_length);
    let handle_start = if max_offset_y > 0.0 {
        egui::remap_clamp(offset_y, 0.0..=max_offset_y, inner_rect.min.y..=(inner_rect.max.y - handle_size))
    } else {
        inner_rect.min.y
    };
    let handle_end = handle_start + handle_size;

    let track_above = Rect::from_min_max(pos2(bar_left, inner_rect.min.y), pos2(bar_right, handle_start));
    if track_above.height() > 0.0 {
        let resp = ui.interact(track_above, out.id.with("track_above"), Sense::click_and_drag());
        if resp.clicked() && resp.interact_pointer_pos().is_some_and(|p| track_above.contains(p)) {
            let target_y = (offset_y - step).max(0.0);
            app.canvas.scroll_request = Some(vec2(app.canvas.scroll_offset.x, target_y));
            app.canvas.scroll_offset.y = target_y;
            ui.ctx().request_repaint();
        }
    }

    let track_below = Rect::from_min_max(pos2(bar_left, handle_end), pos2(bar_right, inner_rect.max.y));
    if track_below.height() > 0.0 {
        let resp = ui.interact(track_below, out.id.with("track_below"), Sense::click_and_drag());
        if resp.clicked() && resp.interact_pointer_pos().is_some_and(|p| track_below.contains(p)) {
            let target_y = (offset_y + step).min(max_offset_y);
            app.canvas.scroll_request = Some(vec2(app.canvas.scroll_offset.x, target_y));
            app.canvas.scroll_offset.y = target_y;
            ui.ctx().request_repaint();
        }
    }
}

fn update_canvas_focus(app: &mut WordApp, ui: &mut Ui, resp: &egui::Response, ime_geometry: Option<(Rect, Rect)>, ime_interrupt: bool) {
    // Space and Enter also set `Response::clicked` on a focused click-sensing widget
    // (egui's fake primary click). Re-requesting an already focused widget no longer
    // interrupts IME in 0.37. A pointer
    // click, an accessibility click, or a drag still takes focus, including a click on
    // a canvas that already has it, so a composition commits. `want_focus` focuses only
    // while the canvas does not, and does not interrupt an editor that already has it.
    let keyboard_click = ui.memory(|m| m.has_focus(resp.id)) && ui.input(|i| i.key_pressed(egui::Key::Space) || i.key_pressed(egui::Key::Enter));
    let pointer_click = resp.clicked_by(egui::PointerButton::Primary);
    let accesskit_click = resp.clicked() && !pointer_click && !keyboard_click;
    let focus_click = pointer_click || accesskit_click || resp.drag_started();
    if focus_click {
        ui.memory_mut(|memory| memory.interrupt_ime());
    }
    // Not while a modal dialog is open: it has the keyboard, and the page takes it when it closes.
    let wants = app.canvas.want_focus && !app.modal_open();
    if focus_click || (wants && !resp.has_focus()) {
        resp.request_focus();
    }
    if focus_click || wants {
        app.canvas.want_focus = false;
    }
    app.canvas.widget_id = Some((resp.id, ui.ctx().cumulative_pass_nr()));
    if resp.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(resp.id, egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true })
        });
    }
    app.canvas.focused = resp.has_focus();
    // One observation per viewport pass, after every event and command for the pass has been
    // applied: the owner, generation, bounded surrounding text and change cause all come from
    // this same settled state.
    crate::keys::observe_ime(app, ui.ctx(), ime_geometry, ime_interrupt);
}

fn dismiss_balloon_on_canvas_click(app: &mut WordApp, ui: &Ui, resp: &egui::Response) {
    if app.canvas.balloon.is_some()
        && ui.input(|i| i.pointer.any_pressed())
        && resp.contains_pointer()
        && !ui.input(|i| i.pointer.latest_pos()).is_some_and(|p| over_balloon(app, p))
    {
        deselect_balloon(app);
    }
}

struct PagePaint<'a> {
    app: &'a mut WordApp,
    ui: &'a Ui,
    layout: &'a std::sync::Arc<DocLayout>,
    geo: &'a Geometry,
    t: &'a Tokens,
    painter: &'a egui::Painter,
    dim_body: bool,
    paper: Color32,
    hidden: Option<(usize, Pos)>,
    view: u64,
    /// The view without the hinting, which a stretched raster may differ in (see `stretched`).
    shown_view: u64,
    zooming: bool,
    hinted: bool,
    content_origin: Pos2,
    ppp: f32,
    max_tex: f32,
    grid_story: Option<StoryRef>,
}

struct PagePaintOutput {
    rects: Vec<Rect>,
    visible_tile_keys: HashSet<(usize, usize)>,
    rendered: usize,
}

/// Are pages drawn hinted this frame (as [`screen_render_options`] says)? Not while a pointer
/// zoom moving over several frames ([`pointer_zoom`]) changes the scale: each such frame is a new
/// size shown for a moment, and hinting every one would cost each page about 1.5 ms more and fill
/// the hint caches with sizes nobody rests on, pushing out the one the zoom ends at. The first
/// frame at rest draws the page hinted (the hinting is in the page's key). A zoom that leaves the
/// scale as it is (at 10 % or 500 %, or over the ribbon) keeps the pages hinted, and other scale
/// changes (the Zoom dialog or slider, a fit zoom following the window, a wheel step with
/// animation effects off) are drawn hinted at once.
fn hint_pages(zoom_delta: f32, rescaled: bool, gliding: bool) -> bool {
    screen_render_options().hinting && !pointer_zoom(zoom_delta, rescaled, gliding)
}

/// Is a pointer zoom (Ctrl/⌘+wheel, a pinch: `zoom_delta` other than 1) changing the scale this
/// frame (`rescaled`) on its way over several frames (`gliding`: easing in, or following the
/// fingers)? Its frames are in-between sizes, each shown for a moment. A wheel step with
/// animation effects off lands finished in its frame: not in between.
fn pointer_zoom(zoom_delta: f32, rescaled: bool, gliding: bool) -> bool {
    let gesture = zoom_delta.is_nan() || (zoom_delta - 1.0).abs() > 1e-3;
    gesture && rescaled && gliding
}

/// A page raster is stretched at most this much (either way) during a pointer zoom before it is
/// rendered again at the zoom's current size.
const STRETCH_MAX: f32 = 1.5;

/// Can a page raster `tex_w` pixels wide, of a page `page_w` points wide, stand in for one at
/// `scale_px` pixels per point while a zoom goes on ([`STRETCH_MAX`])?
fn stretch_fits(tex_w: usize, page_w: f32, scale_px: f32) -> bool {
    let had = tex_w as f32 / page_w.max(1.0);
    let ratio = scale_px / had;
    ratio.is_finite() && (1.0 / STRETCH_MAX..=STRETCH_MAX).contains(&ratio)
}

fn draw_page_gridlines(app: &WordApp, painter: &egui::Painter, t: &Tokens, page: &Page, visual_sr: Rect, page_scale: f32) {
    // View › Gridlines: the drawing grid over the text area (Print Layout, on screen only).
    if app.session.view.gridlines && app.session.view.mode == wordcraft_layout::ViewMode::Print && !app.session.view.read_mode {
        let settings = &app.session.doc.settings;
        // A section with a document grid (`w:docGrid`) shows that grid: lines at the line
        // pitch and, for a character grid, columns at the character pitch.
        let sections = app.session.doc.sections();
        let sect = sections.get(page.section).map(|(_, s)| *s);
        let step = match sect.and_then(|s| s.grid_line_pitch().map(|lp| (s, lp))) {
            Some((s, lp)) => {
                let size = app.session.doc.styles.resolve_char(Some("Normal"), &Default::default()).size;
                let cp = s.grid_char_pitch(size).map_or(f32::INFINITY, |cp| drawing_grid_step(cp, page_scale));
                (cp, drawing_grid_step(lp, page_scale))
            }
            // The drawing grid: a line every `grid_every_*` units (none when 0), from the body's
            // top-left or, when the grid doesn't use the margins, from its own origin on the page.
            None => {
                let every = |n: u8, spacing: f32| if n == 0 { 0.0 } else { drawing_grid_step(spacing * f32::from(n), page_scale) };
                let origin = if settings.grid_use_margins { (page.body.x, page.body.y) } else { (settings.grid_origin_x, settings.grid_origin_y) };
                let (xs, ys) = drawing_grid_from(
                    origin,
                    page.body,
                    (every(settings.grid_every_h, settings.grid_h), every(settings.grid_every_v, settings.grid_v)),
                );
                draw_grid_lines(painter, t, visual_sr, page_scale, page.body, (xs, ys));
                return;
            }
        };
        let (xs, ys) = drawing_grid(page.body, step);
        draw_grid_lines(painter, t, visual_sr, page_scale, page.body, (xs, ys));
    }
}

/// File › Options › Advanced › Show document content: crop marks at the text area's corners and
/// dotted text boundaries (Print Layout, on screen only; never printed or exported).
fn draw_text_area_guides(app: &WordApp, painter: &egui::Painter, page: &Page, visual_sr: Rect, page_scale: f32) {
    if app.session.view.mode != wordcraft_layout::ViewMode::Print || app.session.view.read_mode {
        return;
    }
    // Grey, as Word draws them: legible on white paper and on a dark page alike.
    let stroke = Stroke::new(1.0, Color32::GRAY);
    let at = |(x, y): (f32, f32)| pos2(visual_sr.min.x + x * page_scale, visual_sr.min.y + y * page_scale);
    if app.ui.crop_marks {
        for [a, b] in crop_marks(page.body, page.w, page.h) {
            painter.line_segment([at(a), at(b)], stroke);
        }
    }
    if app.ui.text_boundaries {
        let sections = app.session.doc.sections();
        let columns = sections.get(page.section).map(|(_, s)| s.column_boxes()).unwrap_or_default();
        for r in text_boundaries(page, &columns) {
            let (tl, tr, br, bl) = (at((r.x, r.y)), at((r.right(), r.y)), at((r.right(), r.bottom())), at((r.x, r.bottom())));
            painter.extend(egui::Shape::dotted_line(&[tl, tr, br, bl, tl], stroke.color, 3.0, 0.5));
        }
    }
}

/// Grid lines at page points `xs` and `ys`, clipped to the body, on screen.
fn draw_grid_lines(
    painter: &egui::Painter,
    t: &Tokens,
    visual_sr: Rect,
    page_scale: f32,
    body: wordcraft_geom::Rect,
    (xs, ys): (Vec<f32>, Vec<f32>),
) {
    let stroke = Stroke::new(1.0, t.blue.linear_multiply(0.22));
    let (x0, x1) = (visual_sr.min.x + body.x * page_scale, visual_sr.min.x + body.right() * page_scale);
    let (y0, y1) = (visual_sr.min.y + body.y * page_scale, visual_sr.min.y + body.bottom() * page_scale);
    for x in xs {
        let sx = visual_sr.min.x + x * page_scale;
        painter.line_segment([pos2(sx, y0), pos2(sx, y1)], stroke);
    }
    for y in ys {
        let sy = visual_sr.min.y + y * page_scale;
        painter.line_segment([pos2(x0, sy), pos2(x1, sy)], stroke);
    }
}

fn paint_pages(pass: PagePaint<'_>) -> PagePaintOutput {
    let PagePaint {
        app,
        ui,
        layout,
        geo,
        t,
        painter,
        dim_body,
        paper,
        hidden,
        view,
        shown_view,
        zooming,
        hinted,
        content_origin,
        ppp,
        max_tex,
        grid_story,
    } = pass;
    let mut visible_tile_keys = HashSet::new();
    let mut rendered = 0;
    let mut rects = Vec::with_capacity(geo.rects.len());
    for (i, pr) in geo.rects.iter().enumerate() {
        let sr = pr.translate(content_origin.to_vec2());
        let Some(page) = layout.pages.get(i) else { continue };
        let (band_top, band_bot) = geo.bands.get(i).copied().unwrap_or((0.0, sr.height()));
        // A Web/Draft page can be arbitrarily tall. Shrinking the whole page into one GPU
        // texture makes the text blurry; split those pages into native-resolution tiles.
        let width_scale = (geo.scale * ppp).min(max_tex / page.w.max(1.0)).max(0.05);
        let tiled = page.h.clamp(1.0, 1e6) * width_scale > max_tex;
        let scale_px = if tiled { width_scale } else { width_scale.min(max_tex / page.h.clamp(1.0, 1e6)).max(0.05) };
        let tile_height_px = TILE_HEIGHT_PX.min(max_tex as usize).max(1);
        // Hide White Space shows only a band of the page; everything below paints into it.
        let band_of = |r: Rect| Rect::from_min_max(pos2(r.min.x - 4.0, r.min.y + band_top), pos2(r.max.x + 4.0, r.min.y + band_bot));
        let visible = band_of(sr).intersects(ui.clip_rect().expand(200.0));
        // Only pages on screen or with a texture need their key (#811).
        let cached = !tiled && app.canvas.textures.contains_key(&i);
        let key =
            if visible || cached { page_key(app, layout, i, view, scale_px) ^ if tiled { (tile_height_px as u64) << 32 } else { 0 } } else { 0 };
        let mut fresh = cached && app.canvas.textures.get(&i).is_some_and(|(k, _, _)| *k == key);
        // The page a drag took an object off: render it this frame whatever the budget, or the
        // raster with the object still on it shows for a frame.
        let forced = hidden.as_ref().is_some_and(|(page, _)| *page == i);
        // Render before placing the page: a page re-rendered in this frame (a zoom step, an
        // edit) then sits on the pixel grid in this frame too, rather than a frame later.
        // During a pointer zoom the page's last raster is stretched to the new size instead of
        // rendered at each in-between size (each shown for a frame, a few ms a page on a 4K
        // screen): it is rendered once the zoom stops, or before stretching softens it too much.
        // Only a raster of what the page shows now: a zoom that reflows the pages (Read Mode's
        // text size, Web Layout's width) renders them anew.
        let shows = if visible || cached { page_shows(app, layout, i, shown_view) } else { 0 };
        let stretched = zooming
            && !forced
            && app.canvas.textures.get(&i).is_some_and(|(_, showed, tex)| *showed == shows && stretch_fits(tex.size()[0], page.w, scale_px));
        if visible && !tiled && !fresh && !stretched && (forced || rendered < 2 || !app.canvas.textures.contains_key(&i) && rendered < 4) {
            let mut opts = page_render_options(app, dim_body);
            opts.hinting &= hinted;
            // Only on the page it is on: the `Pos` can't match an object of another page.
            opts.display.hide_object = hidden.as_ref().filter(|(page, _)| *page == i).map(|(_, p)| p.clone());
            let img = wordcraft_render::render_page(page_doc(app), page, scale_px, &opts);
            let ci = page_image(&img);
            match app.canvas.textures.get_mut(&i) {
                Some((k, showed, tex)) => {
                    tex.set(ci, egui::TextureOptions::LINEAR);
                    *k = key;
                    *showed = shows;
                }
                None => {
                    let tex = ui.ctx().load_texture(format!("page{i}"), ci, egui::TextureOptions::LINEAR);
                    app.canvas.textures.insert(i, (key, shows, tex));
                }
            }
            rendered += 1;
            app.canvas.rasters += 1;
            fresh = true;
        } else if visible && !tiled && !fresh {
            ui.ctx().request_repaint();
        }
        let current_scale = geo.scale * ppp;
        let visual_sr = if fresh && (scale_px - current_scale).abs() <= 0.0001_f32.max(current_scale.abs() * 0.0001) {
            app.canvas.textures.get(&i).map_or(sr, |(_, _, tex)| texel_aligned_rect(sr, tex.size_vec2(), ppp))
        } else {
            sr
        };
        rects.push(visual_sr);
        if !visible {
            continue;
        }
        let band = band_of(visual_sr);
        let painter =
            if band_top <= 0.0 && band_bot >= sr.height() { painter.clone() } else { painter.with_clip_rect(painter.clip_rect().intersect(band)) };
        // Shadow and paper.
        painter.rect_filled(visual_sr.translate(vec2(0.0, 2.0)).expand(1.5), 1.0, t.page_shadow);
        painter.rect_filled(visual_sr, 0.0, paper);
        if tiled {
            // Render before painting to keep the frame sharp immediately after an edit or
            // zoom. Tiles are fixed to raster-pixel boundaries, independent of scrolling.
            app.canvas.textures.remove(&i);
            let total_px = (page.h.clamp(1.0, 1e6) * scale_px).ceil() as usize;
            let screen_per_raster_px = geo.scale / scale_px;
            let base = pos2((sr.min.x * ppp).round() / ppp, (sr.min.y * ppp).round() / ppp);
            for tile in visible_tiles(sr, ui.clip_rect().expand(200.0).intersect(band), geo.scale, scale_px, tile_height_px) {
                let start_px = tile.saturating_mul(tile_height_px);
                let height_px = total_px.saturating_sub(start_px).min(tile_height_px);
                if height_px == 0 {
                    continue;
                }
                let id = (i, tile);
                visible_tile_keys.insert(id);
                let fresh = app.canvas.tiles.get(&id).is_some_and(|(k, _)| *k == key);
                if !fresh && rendered < 4 {
                    let mut opts = page_render_options(app, dim_body);
                    opts.hinting &= hinted;
                    // Only on the page it is on: the `Pos` can't match an object of another page.
                    opts.display.hide_object = hidden.as_ref().filter(|(page, _)| *page == i).map(|(_, p)| p.clone());
                    // The tiny subtraction avoids a 1px overshoot from round-tripping f32
                    // pixels through page points and render_area's ceil() conversion.
                    let img = wordcraft_render::render_area(
                        page_doc(app),
                        page,
                        wordcraft_geom::Rect::new(0.0, start_px as f32 / scale_px, page.w, (height_px as f32 - 0.01).max(0.01) / scale_px),
                        scale_px,
                        &opts,
                    );
                    let ci = page_image(&img);
                    match app.canvas.tiles.get_mut(&id) {
                        Some((k, tex)) => {
                            tex.set(ci, egui::TextureOptions::LINEAR);
                            *k = key;
                        }
                        None => {
                            let tex = ui.ctx().load_texture(format!("page{i}-tile{tile}"), ci, egui::TextureOptions::LINEAR);
                            app.canvas.tiles.insert(id, (key, tex));
                        }
                    }
                    rendered += 1;
                } else if !fresh {
                    ui.ctx().request_repaint();
                }
                if let Some((_, tex)) = app.canvas.tiles.get(&id) {
                    let rect = Rect::from_min_size(
                        pos2(base.x, base.y + start_px as f32 * screen_per_raster_px),
                        vec2(tex.size_vec2().x * screen_per_raster_px, height_px as f32 * screen_per_raster_px),
                    );
                    painter.image(tex.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                }
            }
        } else if let Some((_, _, tex)) = app.canvas.textures.get(&i) {
            painter.image(tex.id(), visual_sr, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        let page_scale = page_screen_scale(visual_sr, page, geo.scale);
        // Header/footer editing chrome.
        if let StoryRef::Part(id) = app.session.sel.focus.story {
            let sect_body = page.body;
            if page.header_story == Some(id) || page.footer_story == Some(id) {
                let hy = visual_sr.min.y + sect_body.y * page_scale - 4.0;
                let fy = visual_sr.min.y + sect_body.bottom() * page_scale + 4.0;
                for (y, label) in [(hy, "Header"), (fy, "Footer")] {
                    dashed(&painter, pos2(visual_sr.min.x, y), pos2(visual_sr.max.x, y), Stroke::new(1.0, t.accent));
                    let tr = Rect::from_min_size(pos2(visual_sr.min.x + 2.0, if label == "Header" { y } else { y - 18.0 }), vec2(52.0, 18.0));
                    painter.rect_filled(tr, 2.0, t.checked);
                    painter.text(tr.center(), egui::Align2::CENTER_CENTER, tl!(label), regular(11.0), t.accent_text);
                }
            }
        }
        draw_page_gridlines(app, &painter, t, page, visual_sr, page_scale);
        draw_text_area_guides(app, &painter, page, visual_sr, page_scale);
        // The current header/footer's cells have editing guides; explicit View Gridlines
        // still outlines every table. Both are drawn only where no border is (#5967), and
        // neither kind of guide is part of the document.
        if app.session.view.table_gridlines || grid_story.is_some() {
            let at = |p: wordcraft_geom::Point| pos2(visual_sr.min.x + p.x * page_scale, visual_sr.min.y + p.y * page_scale);
            for (a, b) in gridline_segments(page, app.session.view.table_gridlines, grid_story) {
                painter.line_segment([at(a), at(b)], Stroke::new(0.5, t.blue.linear_multiply(0.6)));
            }
        }
    }
    PagePaintOutput { rects, visible_tile_keys, rendered }
}

fn paint_read_aloud_highlight(
    app: &mut WordApp,
    painter: &egui::Painter,
    layout: &std::sync::Arc<DocLayout>,
    rects: &[Rect],
    geo: &Geometry,
    t: &Tokens,
) {
    if let Some((a, b)) = crate::read_aloud::highlight(app) {
        for (pi, r) in layout.selection_rects(&app.session.doc, &a, &b, app.session.page_hint) {
            if let Some(pr) = rects.get(pi) {
                let sr = Rect::from_min_size(pos2(pr.min.x + r.x * geo.scale, pr.min.y + r.y * geo.scale), vec2(r.w * geo.scale, r.h * geo.scale));
                painter.rect_filled(sr, 0.0, t.accent.gamma_multiply(0.16));
                painter.hline(sr.x_range(), sr.max.y - 0.5, egui::Stroke::new(1.5, t.accent));
            }
        }
    }
}

fn canvas_response(ui: &mut Ui, id: egui::Id, content: Rect, scroll_target: Option<Rect>) -> egui::Response {
    // A fixed id: an automatic one follows how many widgets came before, which Read Mode's
    // chrome changes, and a new id dropped the keyboard focus, so the arrows, Page Up/Down
    // and Escape did nothing in Read Mode until the reader clicked a page (#1772).
    // It also keeps the focus when Focus hides the rulers (#1678). A split window's top pane has
    // its own (`split_view`).
    ui.advance_cursor_after_rect(content);
    let response = ui.interact(content, id, Sense::click_and_drag());
    if let Some(target) = scroll_target {
        ui.scroll_to_rect(Rect::from_min_size(ui.min_rect().min + target.min.to_vec2(), target.size()), None);
    }
    response
}

fn handle_primary_pointer(
    app: &mut WordApp,
    ui: &Ui,
    resp: &egui::Response,
    rects: &[Rect],
    layout: &DocLayout,
    geo: &Geometry,
    middle_gesture: bool,
) {
    // A press that began on a drop-down's list button opens the list (`content_controls::clicks`) and must
    // not move the caret: the button hangs over what follows the control, and a caret placed
    // there leaves the control, which closes the list in the frame it opens (#5389).
    // A press and its release in one frame (a quick click on a slow frame) leave no `press_origin`;
    // the press is still among the frame's events. A table tool owns the pointer instead: a stroke
    // may start over the button.
    let press = ui.input(|i| {
        i.pointer.press_origin().or_else(|| {
            i.events.iter().find_map(|e| match e {
                egui::Event::PointerButton { pos, pressed: true, .. } => Some(*pos),
                _ => None,
            })
        })
    });
    if app.canvas.table_tool.is_none() && press.is_some_and(|p| app.controls.on_button(p)) {
        return;
    }
    // Double-click the space between two pages (or the line between them) to hide or show it.
    if resp.double_clicked()
        && app.session.view.mode == wordcraft_layout::ViewMode::Print
        && !app.session.view.read_mode
        && let Some(p) = resp.interact_pointer_pos()
        && on_page_gap(rects, &geo.bands, p)
    {
        let _ = app.run("view.hideWhiteSpace", json!({"value": !app.session.view.hide_white_space}));
    } else
    // Draw Table / Eraser own the mouse while on (no caret moves); else the usual editing.
    if !middle_gesture && !crate::table_pen::pointer(app, ui, resp, rects, layout, geo.scale) {
        mouse(app, ui, resp, rects, layout, geo.scale);
    }
}

fn paint_white_space_seams(painter: &egui::Painter, rects: &[Rect], geo: &Geometry, t: &Tokens) {
    for (i, pair) in rects.windows(2).enumerate() {
        let Some(&(_, bot)) = geo.bands.get(i) else { continue };
        if white_space_hidden(&geo.rects, &geo.bands) {
            let y = pair[0].min.y + bot;
            painter.rect_filled(Rect::from_min_max(pos2(pair[0].min.x, y), pos2(pair[0].max.x, y + SEAM)), 0.0, t.border_strong);
        }
    }
}

fn handle_secondary_selection(app: &mut WordApp, resp: &egui::Response, rects: &[Rect], layout: &DocLayout, geo: &Geometry, secondary_clicked: bool) {
    // Selected table cells: a right-click off them drops them, even between the selection's ends
    // (beside a selected column), so the menu acts on the cell clicked.
    if secondary_clicked
        && let Some(range) = app.session.cell_range()
        && let Some(p) = resp.interact_pointer_pos()
        && let Some((page, x, y)) = page_at(rects, layout, geo.scale, p)
    {
        let at = wordcraft_geom::Point::new(x, y);
        let on_cells =
            wordcraft_engine::cmd::table_mouse::cell_rects(layout, &app.session.doc, range).iter().any(|(pi, r)| *pi == page && r.contains(at));
        if !on_cells && let Some((pos, upstream)) = layout.hit_with_affinity(page, x, y, app.session.sel.focus.story, app.canvas.straight_box) {
            app.session.sel = wordcraft_engine::Selection::caret(pos);
            app.session.caret_upstream = upstream;
        }
    }
    // Right-click: move the caret there (unless inside the selection), then the context menu.
    // Right-click in an equation puts the caret there and opens the equation menu.
    if secondary_clicked
        && let Some(p) = resp.interact_pointer_pos()
        && let Some((page, x, y)) = page_at(rects, layout, geo.scale, p)
    {
        match layout.equation_hit(page, x, y, app.session.sel.focus.story) {
            Some((at, inner)) => {
                app.session.sel = wordcraft_engine::Selection::caret(at);
                let _ = app.run("equation.edit", json!({"pos": serde_json::to_value(&inner).unwrap_or_default()}));
            }
            None if app.session.math.is_some() => {
                let _ = app.run("equation.exit", json!({}));
            }
            None => {}
        }
    }
    // Right-click on a picture, shape or text box selects it (its menu offers Wrap Text).
    if secondary_clicked
        && app.session.math.is_none()
        && let Some(p) = resp.interact_pointer_pos()
        && let Some((page, x, y)) = page_at(rects, layout, geo.scale, p)
    {
        if crate::objects::select_at(app, layout, rects, geo.scale, p) {
            app.canvas.context_issue = None;
            app.canvas.context_synonyms = None;
        } else if let Some((pos, upstream)) = layout.hit_with_affinity(page, x, y, app.session.sel.focus.story, app.canvas.straight_box) {
            let (a, b) = app.session.sel.ordered();
            if !(a <= pos && pos <= b) || app.session.sel.is_collapsed() {
                app.session.sel = wordcraft_engine::Selection::caret(pos);
                app.session.caret_upstream = upstream;
            }
            context_suggestions(app);
        }
    }
}

/// Updates scroll, focus, pointer input, context menu, shape bar, rulers and Read Mode chrome
/// after the canvas scroll area has been drawn.
fn finish_canvas_frame(finish: CanvasFinish<'_>, out: egui::scroll_area::ScrollAreaOutput<(egui::Response, Vec<Rect>)>) {
    let CanvasFinish {
        app,
        ui,
        layout,
        geo,
        caret,
        ime_geometry,
        ime_interrupt,
        area,
        dim_body,
        hruler,
        vruler,
        scroll_base,
        rescaled,
        scroll_style,
    } = finish;
    if app.canvas.split.passive {
        finish_passive_pane(PassivePane { app, ui, layout, geo, hruler, vruler }, out);
        return;
    }
    update_canvas_scroll_state(app, ui, layout, geo, caret, &out, ScrollSync { base: scroll_base, rescaled, style: scroll_style });
    let (resp, rects) = out.inner;
    // A click on the page leaves the selected comment balloon.
    dismiss_balloon_on_canvas_click(app, ui, &resp);
    update_canvas_focus(app, ui, &resp, ime_geometry, ime_interrupt);
    // Screen readers: the document under the canvas, with the caret (#488).
    crate::a11y::expose(app, ui.ctx(), resp.id, layout, &rects, area);
    // The buttons that start or stop middle-click scrolling don't also click the page.
    let middle_gesture = app.canvas.auto_scroll.blocks_input();
    handle_primary_pointer(app, ui, &resp, &rects, layout, geo, middle_gesture);
    // A click on a check box ticks it; on a list's button opens the list.
    if !middle_gesture {
        crate::content_controls::clicks(app, &resp);
    }
    let secondary_clicked = resp.secondary_clicked() && !middle_gesture;
    handle_secondary_selection(app, &resp, &rects, layout, geo, secondary_clicked);
    // Shift+F10 opens the same menu below the caret, for the selection or the word there (#821).
    let from_keys = std::mem::take(&mut app.canvas.context_menu_from_keys);
    // A click on the equation frame's options strip opens the equation's menu below the strip.
    let eq_strip = app.canvas.eq_options.map(|f| f.strip).filter(|r| resp.clicked() && resp.interact_pointer_pos().is_some_and(|p| r.contains(p)));
    if from_keys {
        context_suggestions(app);
        app.canvas.context_menu_at = caret_screen(app).map(|(p, h)| p + egui::vec2(0.0, h));
    } else if let Some(r) = eq_strip {
        app.canvas.context_menu_at = Some(r.left_bottom());
    } else if secondary_clicked {
        app.canvas.context_menu_at = resp.interact_pointer_pos();
    }
    // Keep the parent independently of egui's one memory popup: the toolbar's font, size and
    // colour controls use that slot for their own lists (as in a collapsed ribbon group).
    let mut open = app.canvas.context_menu_open;
    if secondary_clicked || from_keys || eq_strip.is_some() {
        egui::Popup::close_all(ui.ctx());
        open = true;
    } else if open && ui.input(|i| i.pointer.any_click()) {
        let layer = ui.input(|i| i.pointer.interact_pos()).and_then(|p| ui.ctx().layer_id_at(p));
        if !layer.is_some_and(|l| matches!(l.order, egui::Order::Foreground | egui::Order::Tooltip)) {
            open = false;
        }
    }
    let child_open = egui::Popup::is_any_open(ui.ctx());
    let mut shown = open;
    if open {
        app.escape_free = false;
    }
    let menu = crate::rtl::menu(&resp).open_bool(&mut shown);
    let menu = menu.at_position(app.canvas.context_menu_at.unwrap_or(out.inner_rect.left_top()));
    let with_toolbar = crate::mini_toolbar::context_menu_visible(app);
    let menu = if with_toolbar { menu.frame(egui::Frame::NONE).close_behavior(egui::PopupCloseBehavior::IgnoreClicks) } else { menu };
    let popup = menu.show(|ui| {
        if with_toolbar {
            crate::mini_toolbar::show_in_context_menu(app, ui);
            ui.add_space(4.0);
            // The command panel keeps its own width, not the toolbar's: the popup's justified
            // layout would stretch it, so it takes the width egui measures in its sizing pass.
            let width_id = ui.scope_id().with("context_menu_width");
            let width = ui.data(|d| d.get_temp::<f32>(width_id)).filter(|_| !ui.is_sizing_pass());
            // Let the panel grow from the cursor instead of bounding it by all of the popup's
            // remaining height. That oversized child could paint after the toolbar while its
            // hit rectangles retained the pre-toolbar position (#4424).
            let size = egui::vec2(width.unwrap_or(ui.available_width()), 0.0);
            let rect = egui::Rect::from_min_size(ui.cursor().min, size);
            let panel = ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| context_menu(app, ui)).response.rect.width()
            });
            if ui.is_sizing_pass() {
                ui.data_mut(|d| d.insert_temp(width_id, panel.inner));
            }
        } else {
            context_menu(app, ui);
        }
    });
    // Escape closes the child list first; a second Escape closes the context menu.
    if open && !shown && child_open && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        shown = true;
    }
    // The standalone selection toolbar stands down while the context popup owns the pointer.
    app.canvas.context_menu_open = shown;
    // A shape's menu comes with Word's Style / Fill / Outline bar just above it.
    let menu_rect = popup.filter(|_| app.canvas.context_menu_open).map(|r| r.response.rect);
    crate::shape_bar::update(app, ui.ctx(), menu_rect, area);
    if let Some(c) = crate::ink::cursor(app).filter(|_| resp.hovered() || app.canvas.ink.is_some()) {
        ui.ctx().set_cursor_icon(c);
    } else if resp.hovered() || app.canvas.obj_drag.is_some() {
        let latest = ui.input(|i| i.pointer.latest_pos());
        let over_object = latest.and_then(|p| crate::objects::cursor(app, layout, &rects, geo.scale, p));
        // The selection bar: Word shows a right-pointing arrow there; egui has none, so the
        // plain arrow stands in (#856).
        let in_bar = app.session.sel.focus.story == StoryRef::Body
            && (app.canvas.unit_drag.as_ref().is_some_and(|d| d.unit == "line")
                || latest.and_then(|p| page_at(&rects, layout, geo.scale, p)).is_some_and(|(pg, x, y)| layout.selection_bar_at(pg, x, y).is_some()));
        // An armed Format Painter shows over the text, as Word's brush does; egui has no brush,
        // so the copy pointer stands in (#3453). The selection bar keeps its arrow.
        // The workspace around and between the pages keeps the arrow, as Word's does (#4114); a
        // drag that started on a page keeps the I-beam wherever it goes, one that started in the
        // workspace does not.
        let on_page = |p| on_visible_page(&rects, &geo.bands, p);
        let drag_from_page = resp.dragged() && ui.input(|i| i.pointer.press_origin()).is_some_and(on_page);
        let off_page = !drag_from_page && !latest.is_some_and(on_page);
        let fallback = if in_bar || off_page {
            egui::CursorIcon::Default
        } else if app.session.painter_armed() {
            egui::CursorIcon::Copy
        } else {
            egui::CursorIcon::Text
        };
        // A Format Painter holding a shape's formatting shows its pointer over the objects too.
        let over_object = over_object.map(|c| if app.session.shape_painter.is_some() { egui::CursorIcon::Copy } else { c });
        ui.ctx().set_cursor_icon(over_object.unwrap_or(fallback));
    }
    crate::table_resize::cursor(app, ui, &resp, layout, &rects, geo.scale);
    crate::table_mouse::cursor(app, ui, &resp, layout, &rects, geo.scale);
    crate::table_pen::cursor(app, ui, &resp);
    // Windows' I-beam is lost on white paper there: draw one that shows (#1746).
    if app.canvas.drawn_ibeam
        && (resp.hovered() || resp.dragged())
        && let Some(p) = ui.input(|i| i.pointer.latest_pos())
    {
        let opts = page_render_options(app, dim_body);
        let bg = if on_visible_page(&rects, &geo.bands, p) {
            opts.paper_of(&app.session.doc)
        } else {
            let c = Tokens::get(ui.ctx()).canvas;
            wordcraft_doc::props::Rgb(c.r(), c.g(), c.b())
        };
        crate::ibeam::replace(ui.ctx(), p, bg);
    }
    app.canvas.auto_scroll.paint(ui, area);
    if let (Some(h), Some(v)) = (hruler, vruler) {
        rulers(app, ui, h, v, &rects, layout, geo.scale);
    }
    crate::mini_toolbar::track_dismissal(app, ui.ctx(), area);
    if let Some(sel) = app.canvas.mini_anchor
        && app.ui.mini_toolbar
    {
        crate::mini_toolbar::show(app, ui.ctx(), sel, out.inner_rect);
    }
    if app.session.view.read_mode {
        // Fixed navigation chrome, independent of the horizontally moving columns.
        let step = app.canvas.read_page_w * app.canvas.scale + GAP;
        let current = if step > 0.0 { (app.canvas.scroll_offset.x / step).round() as usize + 1 } else { 1 };
        let total = layout.pages.len();
        let footer = Rect::from_min_size(pos2(area.max.x - 260.0, area.max.y - 38.0), vec2(250.0, 32.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(footer), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui.add_enabled(app.canvas.scroll_offset.x > 0.5, egui::Button::new("‹")).on_hover_text(tl!("Previous Page")).clicked() {
                        turn_read_page(app, -1.0);
                    }
                    ui.label(format!("{} / {}", current.min(total.max(1)), total));
                    if ui
                        .add_enabled(app.canvas.scroll_offset.x + 0.5 < app.canvas.scroll_max.x, egui::Button::new("›"))
                        .on_hover_text(tl!("Next Page"))
                        .clicked()
                    {
                        turn_read_page(app, 1.0);
                    }
                    if ui.button(tl!("Edit Document")).clicked() {
                        let _ = app.run("view.printLayout", json!({}));
                    }
                });
            });
        });
    }
}

/// Drops the textures of pages that no longer exist or lie well out of view (`near`, in content
/// coordinates), and of tiles not on screen. In a split window the pass of the pane that isn't
/// active only notes what it shows, and the active pane's pass keeps that too (#3254).
fn retain_textures(app: &mut WordApp, geo: &Geometry, n: usize, near: Rect, visible_tile_keys: HashSet<(usize, usize)>) {
    if app.canvas.split.passive {
        app.canvas.split.keep = Some((near, visible_tile_keys));
        return;
    }
    let keep = app.canvas.split.keep.take().filter(|_| app.canvas.split.drawing.is_some());
    let other = keep.as_ref().map(|(r, _)| *r);
    app.canvas.textures.retain(|k, _| *k < n && geo.rects.get(*k).is_some_and(|r| r.intersects(near) || other.is_some_and(|o| r.intersects(o))));
    app.canvas.tiles.retain(|id, _| visible_tile_keys.contains(id) || keep.as_ref().is_some_and(|(_, k)| k.contains(id)));
}

/// Object frames, ink and table tools over the pages. The SmartArt frame button is a window of
/// its own: only the active pane of a split window shows it.
fn paint_object_overlays(app: &mut WordApp, ui: &Ui, painter: &egui::Painter, t: &Tokens, layout: &DocLayout, rects: &[Rect], scale: f32) {
    crate::objects::paint(app, painter, t, layout, rects, scale);
    if !app.canvas.split.passive {
        crate::dialogs_smart_art::frame_button(app, ui.ctx(), layout, rects, scale, ui.clip_rect());
    }
    crate::ink::paint(app, painter, rects, layout, scale);
    crate::table_pen::paint(app, painter, t, layout, rects, scale);
    crate::table_resize::paint(app, painter, t, layout, rects, scale);
    crate::table_mouse::paint(app, painter, t, layout, rects, scale);
}

struct PassivePane<'a> {
    app: &'a mut WordApp,
    ui: &'a mut Ui,
    layout: &'a std::sync::Arc<DocLayout>,
    geo: &'a Geometry,
    hruler: Option<Rect>,
    vruler: Option<Rect>,
}

/// The end of a split window's pane that isn't active (#3254): it keeps its scroll and takes the
/// mouse, and a press makes it the active pane; keys, focus and menus stay with the active pane.
fn finish_passive_pane(pane: PassivePane<'_>, out: egui::scroll_area::ScrollAreaOutput<(egui::Response, Vec<Rect>)>) {
    let PassivePane { app, ui, layout, geo, hruler, vruler } = pane;
    app.canvas.scroll_offset = out.state.clamped_offset();
    app.canvas.scroll_max = (out.content_size - out.inner_rect.size()).max(egui::Vec2::ZERO);
    app.canvas.viewport = Some(out.inner_rect);
    let (resp, rects) = out.inner;
    let middle_gesture = app.canvas.auto_scroll.blocks_input();
    handle_primary_pointer(app, ui, &resp, &rects, layout, geo, middle_gesture);
    if resp.is_pointer_button_down_on() || resp.clicked() || resp.drag_started() || resp.secondary_clicked() {
        app.canvas.split.activate = true;
    }
<<<<<<< ours
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
=======

    #[test]
    fn gridlines_only_drawn_on_edges_without_visible_borders() {
        use wordcraft_doc::props::Border;
        let cell = |x: f32, y: f32, w: f32, h: f32| Placed::Cell {
            rect: wordcraft_geom::Rect::new(x, y, w, h),
            covered: false,
            table: Default::default(),
            row: 0,
            cell: 0,
            story: StoryRef::Body,
            clip: false,
        };
        // Table with 2 cells side by side without borders: (0, 0, 50, 20) and (50, 0, 50, 20).
        let page_no_borders = Page { items: vec![cell(0.0, 0.0, 50.0, 20.0), cell(50.0, 0.0, 50.0, 20.0)], ..Default::default() };
        let segs = gridline_segments(&page_no_borders);
        // Horizontal: top (0..100, y=0), bottom (0..100, y=20)
        // Vertical: left (x=0, 0..20), middle (x=50, 0..20), right (x=100, 0..20)
        assert_eq!(segs.len(), 5);

        // Same table, but with top border on the first cell (0..50, y=0).
        let page_partial_border = Page {
            items: vec![
                cell(0.0, 0.0, 50.0, 20.0),
                cell(50.0, 0.0, 50.0, 20.0),
                Placed::Rule { x0: 0.0, y0: 0.0, x1: 50.0, y1: 0.0, border: Border::single(0.5) },
            ],
            ..Default::default()
        };
        let segs_partial = gridline_segments(&page_partial_border);
        assert_eq!(segs_partial.len(), 5);
        let top_segs: Vec<_> = segs_partial.iter().filter(|(a, b)| a.y == 0.0 && b.y == 0.0).collect();
        assert_eq!(top_segs.len(), 1);
        assert_eq!(top_segs[0].0.x, 50.0);
        assert_eq!(top_segs[0].1.x, 100.0);

        // Same table with full borders on all edges: no gridlines drawn (#3432).
        let page_full_borders = Page {
            items: vec![
                cell(0.0, 0.0, 50.0, 20.0),
                cell(50.0, 0.0, 50.0, 20.0),
                Placed::Rule { x0: 0.0, y0: 0.0, x1: 100.0, y1: 0.0, border: Border::single(0.5) },
                Placed::Rule { x0: 0.0, y0: 20.0, x1: 100.0, y1: 20.0, border: Border::single(0.5) },
                Placed::Rule { x0: 0.0, y0: 0.0, x1: 0.0, y1: 20.0, border: Border::single(0.5) },
                Placed::Rule { x0: 50.0, y0: 0.0, x1: 50.0, y1: 20.0, border: Border::single(0.5) },
                Placed::Rule { x0: 100.0, y0: 0.0, x1: 100.0, y1: 20.0, border: Border::single(0.5) },
            ],
            ..Default::default()
        };
        assert!(gridline_segments(&page_full_borders).is_empty());
    }

    #[test]
    fn grid_table_4_styled_table_omits_gridlines_over_borders() {
        let mut app = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), crate::Services::default());
        app.run("insert.table", json!({"rows": 2, "cols": 2})).unwrap();
        // Plain table has gridlines.
        let l = app.session.layout();
        assert!(!gridline_segments(&l.pages[0]).is_empty());
        // Grid Table 4 – Blue has visible borders on all cells, so gridlines are omitted (#3432).
        app.run("table.style", json!({"style": "GridTable4AccentBlue"})).unwrap();
        let l = app.session.layout();
        assert!(gridline_segments(&l.pages[0]).is_empty());
    }

    #[test]
    fn drawing_grid_starts_at_the_margins_and_stays_inside_them() {
        // Letter page with 1" margins: the text area is 468 x 648 pt from (72, 72).
        let body = wordcraft_geom::Rect::new(72.0, 72.0, 468.0, 648.0);
        let (xs, ys) = drawing_grid(body, (HALF_CM, HALF_CM));
        assert_eq!(xs.first().copied(), Some(72.0));
        assert_eq!(ys.first().copied(), Some(72.0));
        assert!(xs.iter().all(|x| (72.0..=540.0).contains(x)), "{xs:?}");
        assert!(ys.iter().all(|y| (72.0..=720.0).contains(y)), "{ys:?}");
        // 0.5 cm apart, the same both ways: 468 pt holds 33 steps, 648 pt holds 45.
        assert_eq!(xs.len(), 34);
        assert_eq!(ys.len(), 46);
        for w in xs.windows(2).chain(ys.windows(2)) {
            assert!((w[1] - w[0] - HALF_CM).abs() < 0.01, "{w:?}");
        }
        // The document's own spacing, different across and down: 1/8 inch across, 1/4 inch down.
        let (xs, ys) = drawing_grid(body, (9.0, 18.0));
        assert_eq!((xs.len(), ys.len()), (53, 37));
        // A grid line that lands on the margin is kept.
        let (xs, _) = drawing_grid(wordcraft_geom::Rect::new(0.0, 0.0, 100.0, 10.0), (25.0, 25.0));
        assert_eq!(xs, vec![0.0, 25.0, 50.0, 75.0, 100.0]);
>>>>>>> theirs
    }
    app.canvas.auto_scroll.paint(ui, out.inner_rect);
    if let (Some(h), Some(v)) = (hruler, vruler) {
        rulers(app, ui, h, v, &rects, layout, geo.scale);
    }
}

/// Lays out and paints the document pages for print, Read and Web views, settles viewports, draw
/// rulers and overlays, anchors zoom and scrolling, and routes pointer, selection, IME and caret
/// input.
/// While the page shows a command preview the view stays where it was when the preview began:
/// no scrolling to the caret, and the offset is held against the previewed text's reflow.
fn hold_scroll_for_preview(app: &mut WordApp) -> bool {
    if app.canvas.command_previewed.is_none() {
        app.canvas.preview_scroll = None;
        return false;
    }
    let at = *app.canvas.preview_scroll.get_or_insert(app.canvas.scroll_offset);
    app.canvas.scroll_request = Some(at);
    true
}

/// The live selection's rects on screen, from the document's own layout rather than a command
/// preview's, which can move the lines (Align Right) from under the mini toolbar's pointer.
fn live_selection_screen_rects(app: &mut WordApp, rects: &[Rect], scale: f32) -> Vec<Rect> {
    let layout = app.session.layout();
    let selected: Vec<_> = if crate::objects::selected(app).is_some() {
        Vec::new()
    } else if let Some(range) = app.session.cell_range() {
        wordcraft_engine::cmd::table_mouse::cell_rects(&layout, &app.session.doc, range)
    } else if !app.session.sel.is_collapsed() {
        match app.session.column_segments() {
            Some(segs) => segs.iter().flat_map(|(a, b)| layout.selection_rects(&app.session.doc, a, b, app.session.page_hint)).collect(),
            None => {
                let (a, b) = app.session.sel.ordered();
                wordcraft_engine::cmd::table_mouse::selection_rects(&layout, &app.session.doc, &a, &b, app.session.page_hint)
            }
        }
    } else {
        Vec::new()
    };
    selected
        .into_iter()
        .filter_map(|(pi, r)| {
            let pr = rects.get(pi)?;
            let scale = layout.pages.get(pi).map_or(scale, |page| page_screen_scale(*pr, page, scale));
            Some(Rect::from_min_size(pos2(pr.min.x + r.x * scale, pr.min.y + r.y * scale), vec2(r.w * scale, r.h * scale)))
        })
        .collect()
}

/// Where the text caret is drawn: a command preview's focus, or the live caret with its wrap
/// affinity, so a collapsed caret at a short line's end (upstream) stays on that line.
fn drawn_caret(app: &WordApp, layout: &DocLayout) -> Option<wordcraft_layout::hit::Caret> {
    if let Some(sel) = preview_sel(app) {
        return layout.caret_on(&sel.focus, app.session.page_hint);
    }
    let upstream = app.session.caret_upstream && app.session.sel.is_collapsed();
    layout.caret_on_affinity(&app.session.sel.focus, app.session.page_hint, upstream)
}

/// Render the document canvas, pages, scroll bars, rulers, and interactive controls for the current frame.
pub fn show(app: &mut WordApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let full = ui.available_rect_before_wrap();
    let layout = prepare_layout(app, ui, full);
    // Word shows a turned text box straight while you edit it (#6056).
    app.canvas.straight_box = layout.turned_box_story(app.session.sel.focus.story);
    let view = prepare_view(app, ui, full, &layout);
    // Only the active pane of a split window follows the caret.
    let passive = app.canvas.split.passive;
    let scroll_target = if passive || hold_scroll_for_preview(app) { None } else { update_caret_scroll(app, &view) };
    let widget_id = app.canvas.split.widget_id();
    let motion = scroll_motion(app, ui, full, &view);
    let (scroll_area, scroll_base) = configure_scroll_area(app, ui, &view, motion);
    let CanvasView { area, hruler, vruler, paper, zooming, hinted, geo, dim_body, grid_story, caret, rescaled, .. } = view;
    let mut origin = area.min;
    let mut ui_area = ui.new_child(egui::UiBuilder::new().max_rect(area));
    // The bars are drawn with `ui_area`'s style; what the pages draw gets the inherited one back.
    let inherited = std::sync::Arc::clone(ui_area.style());
    if ui.spacing().scroll == egui::style::ScrollStyle::floating() {
        ui_area.spacing_mut().scroll = canvas_scroll_style();
    }
    canvas_scroll_thumb(ui_area.visuals_mut(), &t);
    let mut ime_geometry: Option<(Rect, Rect)> = None;
    let mut ime_interrupt = false;
    let out = scroll_area.show_viewport(&mut ui_area, |ui, viewport| {
        ui.set_style(inherited);
        origin = ui.min_rect().min - viewport.min.to_vec2();
        let content = Rect::from_min_size(ui.min_rect().min, geo.size);
        let resp = canvas_response(ui, widget_id, content, scroll_target);
        // Read Mode's neighbouring columns end right at the viewport's edges: keep their
        // shadows from showing there as hairlines.
        let clip = if app.session.view.read_mode { ui.clip_rect().shrink2(vec2(3.0, 0.0)) } else { ui.clip_rect() };
        let painter = ui.painter_at(clip);
        let ppp = ui.ctx().pixels_per_point();
        let max_tex = ui.ctx().input(|i| i.max_texture_side).min(wordcraft_render::MAX_SIDE as usize).max(1) as f32;
        let content_origin = ui.min_rect().min;
        let hidden = app.canvas.dragged_off_page();
        let page_view = view_key(app, dim_body, hidden.as_ref().map(|(_, p)| p), hinted);
        // The view without the hinting, which a stretched raster may differ in (see `stretched`).
        let shown_view = view_key(app, dim_body, hidden.as_ref().map(|(_, p)| p), true);
        let t0 = crate::now_ms();
        let PagePaintOutput { rects, visible_tile_keys, rendered } = paint_pages(PagePaint {
            app,
            ui,
            layout: &layout,
            geo: &geo,
            t: &t,
            painter: &painter,
            dim_body,
            paper,
            hidden,
            view: page_view,
            shown_view,
            zooming,
            hinted,
            content_origin,
            ppp,
            max_tex,
            grid_story,
        });
        paint_white_space_seams(&painter, &rects, &geo, &t);
        style_area::show(app, ui, &layout, &rects, geo.scale, paper, &t);
        if rendered > 0 {
            app.canvas.render_ms = crate::now_ms() - t0;
        }
        // Drop textures of pages that no longer exist, and of pages scrolled well out of view
        // (#811): scrolling through a long document kept every page it had shown in memory.
        let n = layout.pages.len();
        let clip = ui.clip_rect();
        let near = clip.expand2(vec2(clip.width(), clip.height() * TEXTURE_KEEP_SCREENS));
        retain_textures(app, &geo, n, near.translate(-content_origin.to_vec2()), visible_tile_keys);
        app.canvas.page_rects = rects.clone();
        let view_rect = ui.clip_rect();
        if floating_comments(app) && !passive {
            // Its own layer, so presses on the card never reach the canvas under it.
            let ctx = ui.ctx().clone();
            egui::Area::new(egui::Id::unique("floating_comment"))
                .order(egui::Order::Foreground)
                .interactable(!app.modal_open())
                .fixed_pos(Pos2::ZERO)
                .sense(Sense::hover())
                .show(&ctx, |aui| {
                    aui.set_clip_rect(view_rect);
                    let ap = aui.painter().clone();
                    balloons(app, aui, &ap, &rects, &layout, geo.scale, view_rect);
                });
        } else {
            balloons(app, ui, &painter, &rects, &layout, geo.scale, view_rect);
        }
        // Find › Reading Highlight. Its places are the document's, not the preview's.
        let marks: Vec<(Pos, Pos)> =
            if preview_sel(app).is_some() { Vec::new() } else { app.session.find_highlights().iter().take(5000).cloned().collect() };
        for (a, b) in &marks {
            for (pi, r) in layout.selection_rects(&app.session.doc, a, b, app.session.page_hint) {
                if let Some(pr) = rects.get(pi) {
                    let scale = layout.pages.get(pi).map_or(geo.scale, |page| page_screen_scale(*pr, page, geo.scale));
                    let hr = Rect::from_min_size(pos2(pr.min.x + r.x * scale, pr.min.y + r.y * scale), vec2(r.w * scale, r.h * scale));
                    painter.rect_filled(hr, 0.0, t.find_highlight);
                }
            }
        }
        list_level_wash(app, &painter, &rects, &layout, geo.scale, &t);
        // Selection (a selected object shows its frame instead): whole table cells shade the
        // cells (an empty one too), a column selection each row's piece, text running into or
        // across a table the whole cells of the rows it takes.
        let selected: Vec<_> = if let Some(sel) = preview_sel(app) {
            let (a, b) = sel.ordered();
            if a == b {
                Vec::new()
            } else {
                wordcraft_engine::cmd::table_mouse::selection_rects(&layout, page_doc(app), &a, &b, app.session.page_hint)
            }
        } else if crate::objects::selected(app).is_some() {
            Vec::new()
        } else if let Some(range) = app.session.cell_range() {
            wordcraft_engine::cmd::table_mouse::cell_rects(&layout, &app.session.doc, range)
        } else if !app.session.sel.is_collapsed() {
            match app.session.column_segments() {
                Some(segs) => segs.iter().flat_map(|(a, b)| layout.selection_rects(&app.session.doc, a, b, app.session.page_hint)).collect(),
                None => {
                    let (a, b) = app.session.sel.ordered();
                    wordcraft_engine::cmd::table_mouse::selection_rects(&layout, &app.session.doc, &a, &b, app.session.page_hint)
                }
            }
        } else {
            Vec::new()
        };
        let visible_clip = ui.clip_rect();
        let mut screen_rects: Vec<Rect> = Vec::with_capacity(selected.len());
        for (pi, r) in selected {
            if let Some(pr) = rects.get(pi) {
                let scale = layout.pages.get(pi).map_or(geo.scale, |page| page_screen_scale(*pr, page, geo.scale));
                let sr = Rect::from_min_size(pos2(pr.min.x + r.x * scale, pr.min.y + r.y * scale), vec2(r.w * scale, r.h * scale));
                painter.rect_filled(sr, 0.0, t.selection);
                screen_rects.push(sr);
            }
        }
        // Anchor only to visible selection geometry. A selection can span pages, and its
        // document-first line may be scrolled offscreen; using it would pin the toolbar to an
        // old screen position unrelated to the visible selection.
        // Alignment previews can move the selected text while the pointer is still over a mini
        // toolbar button. Keep the bar anchored to the live selection until the preview ends, or
        // it can move out from under the pointer and flicker between preview and live layouts.
        let anchor_rects = if app.canvas.command_previewed.is_some() { live_selection_screen_rects(app, &rects, geo.scale) } else { screen_rects };
        app.canvas.mini_anchor = crate::mini_toolbar::visible_anchor(anchor_rects, visible_clip);
        // Content controls: the frame of the one the caret is in (all of them in Design Mode).
        crate::content_controls::paint(app, &painter, &t, &layout, &rects, geo.scale);
        paint_read_aloud_highlight(app, &painter, &layout, &rects, &geo, &t);
        // Immersive Reader's Syllables and Line Focus.
        immersive::paint(app, &painter, &layout, &rects, geo.scale, caret, visible_clip);
        // Caret.
        let focused = resp.has_focus() || app.canvas.focused;
        // After an automatic change the web's text agent starts afresh
        // (`keys::note_automatic_change`) — only there, because on X11 an interrupt recreates the
        // input context and fcitx drops later keys (#1169). A body replacement interrupts on every
        // platform: the composition belonged to the text that was swapped out.
        let ime_reset = std::mem::take(&mut app.canvas.ime_reset) && cfg!(target_arch = "wasm32") && app.canvas.ime_preedit.is_empty();
        let replaced = std::mem::take(&mut app.canvas.ime_interrupt_now);
        ime_interrupt = ime_reset || replaced;
        // Editing an equation: frame it as Word does (a box as tall as its line, a grip at its
        // top left, an options strip at its right) and draw the caret inside it.
        let mut math_caret = false;
        app.canvas.eq_options = None;
        if let Some(m) = app.session.math.clone().filter(|_| !passive)
            && let Some(bx) = layout.equation_box(&m.at, app.session.page_hint)
            && let Some(pr) = rects.get(bx.page)
        {
            math_caret = true;
            let (pi, ex, base, ml) = (bx.page, bx.x, bx.base, bx.math.clone());
            let s = geo.scale;
            let frame = equation_frame(*pr, &bx, s);
            // The argument the caret is in (a numerator, a radicand…) is shaded.
            if !m.pos.path.is_empty()
                && let Some((x0, x1, up, down)) = ml.arg_extent(&m.pos.path)
            {
                let arg = Rect::from_min_max(
                    pos2(pr.min.x + (ex + x0) * s, pr.min.y + (base - up) * s),
                    pos2(pr.min.x + (ex + x1) * s, pr.min.y + (base + down) * s),
                );
                painter.rect_filled(arg.expand(1.0), 0.0, Color32::from_black_alpha(26));
            }
            painter.rect_filled(frame.strip, 0.0, t.equation_box.gamma_multiply(0.35));
            let (c, w) = (frame.strip.center(), frame.strip.width() * 0.3);
            painter.add(egui::Shape::convex_polygon(
                vec![pos2(c.x - w, c.y - w * 0.6), pos2(c.x + w, c.y - w * 0.6), pos2(c.x, c.y + w * 0.6)],
                t.equation_box,
                Stroke::NONE,
            ));
            painter.rect_stroke(frame.outline, 2.0, Stroke::new(1.0, t.equation_box), egui::StrokeKind::Inside);
            painter.rect_filled(frame.grip, 1.0, Color32::WHITE);
            painter.rect_stroke(frame.grip, 1.0, Stroke::new(1.0, t.equation_box), egui::StrokeKind::Inside);
            for k in 0..3 {
                painter.circle_filled(
                    pos2(frame.grip.center().x, frame.grip.min.y + frame.grip.height() * (k as f32 + 1.0) / 4.0),
                    0.9,
                    t.equation_box,
                );
            }
            app.canvas.eq_options = Some(frame);
            if let Some(slot) = ml.slot(&m.pos.path, m.pos.off) {
                let x = (pr.min.x + (ex + slot.x) * s).round() + 0.5;
                let y0 = pr.min.y + (base - slot.y - slot.a) * s;
                let y1 = pr.min.y + (base - slot.y + slot.d) * s;
                let since = crate::now_ms() - app.canvas.caret_visible_since;
                // The caret glides and fades like Word's (`caret_glide`).
                let on = ((since / 530.0) as u64).is_multiple_of(2);
                let look = crate::caret_glide::look(
                    app,
                    ui,
                    crate::caret_glide::LookRequest {
                        content_origin,
                        geometry: &geo,
                        target: [pos2(x, y0), pos2(x, y1)],
                        shown: focused,
                        since_ms: since,
                        on,
                    },
                );
                if look.opacity > 0.0 && focused {
                    let caret_color = caret_color_at(app, &layout, pi, ex + slot.x, base - slot.y + (slot.d - slot.a) / 2.0, page_view, dim_body);
                    painter.line_segment(look.bar, Stroke::new(1.5, caret_color.gamma_multiply(look.opacity)));
                }
                if focused {
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(530 - (since as u64 % 530)));
                    let cr = Rect::from_min_max(pos2(x, y0), pos2(x + 1.0, y1));
                    ime_geometry = Some((cr, cr));
                }
            }
        }
        if !math_caret
            && !passive
            && let Some(c) = drawn_caret(app, &layout)
            && let Some(pr) = rects.get(c.page)
        {
            let scale = layout.pages.get(c.page).map_or(geo.scale, |page| page_screen_scale(*pr, page, geo.scale));
            let x = pr.min.x + c.x * scale;
            let y0 = pr.min.y + c.top * scale;
            let y1 = y0 + c.height * scale;
            let since = crate::now_ms() - app.canvas.caret_visible_since;
            let on = ((since / 530.0) as u64).is_multiple_of(2);
            // The caret contrasts with what lies under it, like Word's inverted caret (#299):
            // worked out only when something is drawn in it.
            let caret_color =
                |app: &mut WordApp| caret_color_at(app, &layout, c.page, c.x + c.width / 2.0, c.top + c.height / 2.0, page_view, dim_body);
            // An input method's composition is drawn from the caret, and the caret and the candidate
            // window move to the input method's cursor inside it.
            let mut preedit_color = None;
            let mut ime_dx = 0.0;
            if focused && !app.canvas.ime_preedit.is_empty() {
                let color = caret_color(app);
                let at = CompositionAt { pr: *pr, scale, x, y1, height: c.height, turned: c.width > 0.0, color, max_tex, ppp };
                ime_dx = paint_composition(app, ui.ctx(), &painter, &layout, &at);
                preedit_color = Some(color);
            }
            let x = x + ime_dx;
            let bar = if c.width > 0.0 {
                // Turned text (a table cell's text direction): the caret lies across the page.
                [pos2(x, y0.round() + 0.5), pos2(x + c.width * scale, y0.round() + 0.5)]
            } else {
                [pos2(x.round() + 0.5, y0), pos2(x.round() + 0.5, y1)]
            };
            // The caret glides and fades like Word's (`caret_glide`).
            let shown = preview_sel(app).unwrap_or(&app.session.sel).is_collapsed() && focused;
            let look = crate::caret_glide::look(
                app,
                ui,
                crate::caret_glide::LookRequest { content_origin, geometry: &geo, target: bar, shown, since_ms: since, on },
            );
            if shown && look.opacity > 0.0 {
                let color = preedit_color.unwrap_or_else(|| caret_color(app));
                painter.line_segment(look.bar, Stroke::new(1.5, color.gamma_multiply(look.opacity)));
            }
            if focused {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(530 - (since as u64 % 530)));
            }
            // IME candidate window placement.
            let cr = Rect::from_min_max(pos2(x, y0), pos2(x + 1.0, y1));
            if focused {
                ime_geometry = Some((cr, cr));
            }
        }
        paint_object_overlays(app, ui, &painter, &t, &layout, &rects, geo.scale);
        (resp, rects)
    });
    let scroll_style = ui_area.spacing().scroll;
    finish_canvas_frame(
        CanvasFinish {
            app,
            ui,
            layout: &layout,
            geo: &geo,
            caret,
            ime_geometry,
            ime_interrupt,
            area,
            dim_body,
            hruler,
            vruler,
            scroll_base,
            rescaled,
            scroll_style,
        },
        out,
    );
}

/// The list level picked by a click on its number or bullet, while the caret is still where that
/// click put it (#4282).
pub(crate) fn picked_level(app: &WordApp) -> Option<ListLevel> {
    let l = app.canvas.list_level.clone()?;
    let para = app.session.doc.para_at(&app.session.sel.focus)?;
    let n = para.props.numbering.or_else(|| app.session.doc.styles.resolve_para(&para.props).numbering).filter(|n| n.num != 0)?;
    (l.at == app.session.sel.focus && n.num == l.num && n.level == l.level).then_some(l)
}

/// Run `list.indents` for a level picked by clicking its number: the level's definition moves, so
/// every item at that level does (#4282).
pub(crate) fn move_level(app: &mut WordApp, l: &ListLevel, mut params: Value) {
    if let Some(o) = params.as_object_mut() {
        o.insert("num".into(), json!(l.num));
        o.insert("level".into(), json!(l.level));
    }
    let _ = app.run("list.indents", params);
}

/// The number or bullet of every paragraph at the picked list level, for the light wash that shows
/// which items a drag will move (#4282). Only the label is shaded, not the text. Lists that share
/// the picked list's definition count too, as `list.indents` moves them together.
pub(crate) fn list_level_rects(
    layout: &DocLayout,
    doc: &wordcraft_doc::Document,
    picked: &ListLevel,
    _page_hint: usize,
) -> Vec<(usize, wordcraft_geom::Rect)> {
    let Some(num) = doc.numbering.num(picked.num) else { return Vec::new() };
    let aid = num.abstract_id;
    let nums: Vec<u32> = doc.numbering.nums.iter().filter(|n| n.abstract_id == aid).map(|n| n.id).collect();
    let stories: Vec<StoryRef> = std::iter::once(StoryRef::Body).chain(doc.parts.keys().map(|k| StoryRef::Part(*k))).collect();
    let mut targets: HashSet<(StoryRef, wordcraft_doc::Path)> = HashSet::new();
    for story in stories {
        for path in doc.para_paths(story) {
            let Some(para) = doc.para(story, &path) else { continue };
            let numbering = para.props.numbering.or_else(|| doc.styles.resolve_para(&para.props).numbering);
            if numbering.is_some_and(|n| nums.contains(&n.num) && n.level == picked.level) {
                targets.insert((story, path));
            }
        }
    }
    layout.label_rects_matching(&targets)
}

/// A picked list level (#4282): a light wash over every item at that level, so a drag's target
/// is visible before it starts. The selection, when there is one, draws over it.
fn list_level_wash(app: &WordApp, painter: &egui::Painter, rects: &[Rect], layout: &DocLayout, scale: f32, t: &Tokens) {
    if preview_sel(app).is_some() {
        return;
    }
    let Some(level) = picked_level(app) else { return };
    for (pi, r) in list_level_rects(layout, &app.session.doc, &level, app.session.page_hint) {
        let Some(pr) = rects.get(pi) else { continue };
        let s = layout.pages.get(pi).map_or(scale, |page| page_screen_scale(*pr, page, scale));
        let sr = Rect::from_min_size(pos2(pr.min.x + r.x * s, pr.min.y + r.y * s), vec2(r.w * s, r.h * s));
        painter.rect_filled(sr, 0.0, t.selection.gamma_multiply(0.28));
    }
}

#[cfg(test)]
mod field_shading_more_tests;
#[cfg(test)]
mod field_shading_tests;
#[cfg(test)]
mod show_content_tests;
/// Where [`paint_composition`] draws an input method's composition: from the caret at `x` on the
/// page drawn at `pr` (`scale` screen points to the point), whose bottom is at `y1` and whose
/// height is `height` points, across the page in turned text. `max_tex` and `ppp` are the
/// texture side and pixels per point the composition's glyphs must fit.
struct CompositionAt {
    pr: Rect,
    scale: f32,
    x: f32,
    y1: f32,
    height: f32,
    turned: bool,
    color: Color32,
    max_tex: f32,
    ppp: f32,
}

/// Draw the input method's composition and return how far into it the input method's cursor
/// lies, in screen points.
fn paint_composition(app: &mut WordApp, ctx: &egui::Context, painter: &egui::Painter, layout: &DocLayout, at: &CompositionAt) -> f32 {
    // The composition is interface text, but it may be in a script the interface fonts lack
    // (Bangla, Thai ...): borrow the document fonts' fallback faces, or it draws as boxes (#565).
    // CJK uses the CJK UI font, as the window caption does: the faces a document falls back
    // to for it are mostly too large to borrow (Microsoft YaHei on Windows is 19 MB), and a
    // build without craft-fonts has no CJK interface face of its own.
    if !app.want_system_cjk && app.canvas.ime_preedit.chars().any(wordcraft_fonts::is_cjk) {
        app.want_system_cjk = true;
        ctx.request_repaint();
    }
    let new = crate::theme::faces_for_preedit(&app.canvas.ime_preedit, &app.canvas.ime_faces, crate::theme::caption_char_covered, |c| {
        wordcraft_fonts::FontDb::global().fallback_for(c, u32::MAX)
    });
    // Word draws the composition in the font and size of the text it goes into: take the
    // face, size and baseline the layout gives text typed here (not in turned text). The
    // face is the one the run's font asks for, not a fallback face that drew the
    // character before the caret (a Chinese character in a Latin font).
    let typing = if at.turned { None } else { layout.typing_style(&app.session.sel.focus, app.session.page_hint) };
    let face = typing.as_ref().map(|(run, _)| run.requested_face);
    if !new.is_empty() || face != app.canvas.ime_face {
        app.canvas.ime_faces.extend(new);
        app.canvas.ime_face = face;
        // With every other window's faces too: the fonts are the app's.
        app.apply_ui_fonts(ctx);
        ctx.request_repaint();
    }
    // New fonts apply from the next frame; until the window's composition family is bound (or
    // without a style run) the composition is drawn as before, in the interface font.
    let family = crate::theme::composition_family(app.windows.shown());
    let bound = ctx.fonts(|f| f.definitions().families.contains_key(&family));
    // egui draws each glyph into its font atlas and panics on one wider than the atlas
    // (1,638-point text at 500% is about 11,000 points): keep the composition's glyphs
    // within a quarter of the atlas side, and at most 1,024 pixels, as each glyph stays
    // in the atlas. Larger text gets a smaller composition.
    let most = (at.max_tex / 4.0).min(1024.0) / at.ppp;
    let size = |s: f32| s.min(most).max(1.0);
    let (font, base) = match &typing {
        Some((run, base)) if bound && run.size.is_finite() && run.size > 0.0 => {
            (egui::FontId::new(size(run.size * at.scale), family), Some(at.pr.min.y + base * at.scale))
        }
        _ => (regular(size(at.height * at.scale * 0.8)), None),
    };
    let g = painter.layout_no_wrap(app.canvas.ime_preedit.clone(), font, Color32::PLACEHOLDER);
    let cursor = preedit_cursor_chars(&app.canvas.ime_preedit, app.canvas.ime_preedit_range.as_ref());
    let dx = g.pos_from_cursor(egui::text::CCursor::new(cursor)).min.x;
    // The galley's first baseline sits on the line's baseline, as typed text would.
    let baseline = g.rows.first().and_then(|r| r.glyphs.first().map(|gl| r.pos.y + gl.pos.y)).unwrap_or(g.size().y);
    let top = base.map_or(at.y1 - g.size().y, |b| b - baseline);
    let r = Rect::from_min_size(pos2(at.x, top), g.size());
    painter.galley(r.min, g, at.color);
    painter.line_segment([pos2(r.min.x, r.max.y), pos2(r.max.x, r.max.y)], Stroke::new(1.0, at.color));
    dx
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_auto_word_select;
#[cfg(test)]
mod tests_ctrl_click_drag;
#[cfg(test)]
mod tests_ctrl_click_links;
#[cfg(test)]
mod tests_rtl_gutter;
#[cfg(test)]
mod tests_smart_cursoring;
