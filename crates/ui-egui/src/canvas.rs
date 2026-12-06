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
mod folds;
mod geometry;
mod immersive;
mod input;
mod links;
mod margins;
mod navigation;
mod pages;
mod reading;
mod revision_tip;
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
use folds::paint_fold_arrows;
pub(crate) use geometry::SEAM;
#[cfg(test)]
pub(crate) use geometry::WHITE_SPACE_PAD;
pub use geometry::{Geometry, geometry, markup_width, sync_fit_zoom};
#[cfg(test)]
use geometry::{collapse_white_space, columns_for, place_pages};
use geometry::{floating_comments, on_page_gap, on_visible_page, white_space_hidden};
#[cfg(test)]
use input::{EDGE_MARGIN, EDGE_MAX_DT, EDGE_SPEED_MAX};
use input::{MultiDrag, UnitDrag, clamped_scroll, edge_scroll, mouse, wheel_hovered};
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
pub(crate) use pages::{
    PageKeys, dark_page, keep_thumbnails, page_doc, page_screen_scale, page_thumbnail, preview_sel, screen_render_options, thumbnail_render_options,
};
use pages::{
    crop_marks, drawing_grid, drawing_grid_from, drawing_grid_step, frame_lcd, gridline_segments, own_scale, page_image, page_key,
    page_render_options, page_shows, shown_layout, texel_aligned_rect, text_boundaries, view_key, visible_tiles,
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
pub(crate) const RULER: f32 = 22.0;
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
    /// The Navigation pane's page thumbnails, by page ([`page_thumbnail`]).
    thumbnails: HashMap<usize, (u64, TextureHandle)>,
    /// Whether the Pages tab drew its thumbnails this frame; when it didn't (the tab or the pane
    /// closed), the canvas drops them.
    thumbnails_shown: bool,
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
    /// The drag started inside the equation being edited: it selects part of the equation.
    pub(crate) math_drag: bool,
    /// A press on the equation frame's grip: a drag moves the equation, a click selects it.
    pub(crate) eq_grip: Option<GripDrag>,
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
    /// The last double-click on empty page space placed the caret with Click and Type; its
    /// release must not select a word.
    click_and_type: bool,
    /// A plain single-click drag: where the press put the caret and the last position the
    /// pointer hit (character-precise), for automatic word and smart paragraph selection.
    plain_drag: Option<(Pos, Pos)>,
    /// The list level clicked on its number or bullet (#4282): a ruler drag then moves the whole
    /// level (`list.indents`) instead of the caret paragraph's indents.
    pub(crate) list_level: Option<ListLevel>,
    /// A drag that started on a number or bullet: it moves the picked level's indents directly.
    pub(super) label_drag: Option<LabelDrag>,
    /// Ctrl/⌘+press with text selected: adding a separate piece to the selection (#788).
    multi_drag: Option<MultiDrag>,
    pub last_highlight: String,
    pub last_font_color: String,
    pub last_shading: String,
    /// The paragraph border kind the Home › Borders button applies: the last one picked from its
    /// menu (`para.borders` kind; #2718). Kept per window, as the colours are.
    pub last_border: String,
    pub open_url: Option<String>,
    /// Screen rects of pages last frame (for the control channel: page ↔ screen coordinates).
    pub page_rects: Vec<Rect>,
    /// Visible vertical bands of the same frame, as offsets from each full page rect.
    pub page_bands: Vec<(f32, f32)>,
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
    /// How close the pointer has come to the mini toolbar since it was shown for this selection
    /// at this place (selection, the bar's rect, the distance): the fade measures from there.
    pub mini_closest: Option<(wordcraft_engine::Selection, Rect, f32)>,
    /// A picture, shape or text box being dragged by its frame.
    pub(crate) obj_drag: Option<crate::objects::ObjectDrag>,
    /// A rectangle being dragged inside the selected drawing canvas to pick its members.
    pub(crate) member_band: Option<crate::objects::MemberBand>,
    /// Home › Select › Select Objects mode is on ([`crate::select_objects`]).
    pub(crate) select_objects: bool,
    /// Select Objects: the rectangle being dragged, from where it was pressed to the pointer.
    pub(crate) marquee: Option<(egui::Pos2, egui::Pos2)>,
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
    /// The pen Draw Table and the table borders draw with (Table Design > Borders).
    pub table_pen: crate::table_pen::Pen,
    /// Border Styles › Recently Used Borders: the last pens picked there, newest first.
    pub recent_pens: Vec<crate::table_pen::Pen>,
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
            last_border: old.last_border,
            table_pen: old.table_pen,
            recent_pens: old.recent_pens,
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
        self.math_drag = false;
        self.eq_grip = None;
        self.column_drag = None;
        self.unit_drag = None;
        self.plain_drag = None;
        self.multi_drag = None;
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

    /// The pages the Navigation pane has a thumbnail of.
    #[cfg(test)]
    pub(crate) fn thumbnail_pages(&self) -> Vec<usize> {
        let mut pages: Vec<usize> = self.thumbnails.keys().copied().collect();
        pages.sort_unstable();
        pages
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
            thumbnails: HashMap::new(),
            thumbnails_shown: false,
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
            math_drag: false,
            eq_grip: None,
            column_drag: None,
            last_press: None,
            link_press: None,
            hf_press_switched: false,
            unit_drag: None,
            click_and_type: false,
            plain_drag: None,
            list_level: None,
            label_drag: None,
            multi_drag: None,
            last_highlight: "yellow".into(),
            last_font_color: "C00000".into(),
            last_shading: "FFF2CC".into(),
            last_border: "bottom".into(),
            open_url: None,
            page_rects: Vec::new(),
            page_bands: Vec::new(),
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
            member_band: None,
            select_objects: false,
            marquee: None,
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
            mini_closest: None,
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
            table_pen: Default::default(),
            recent_pens: Vec::new(),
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

/// Update the deferred viewport sizes and return the text anchor to restore after reflow.
fn update_viewport(app: &mut WordApp, ui: &Ui, full: Rect, now: f64) -> Option<Pos> {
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
            let window = ((full.width() - scroll_bar_room(app)) / scale).max(0.0);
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
            let w = web_layout_width(full.width() - scroll_bar_room(app), scale);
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

/// The document window split into the horizontal ruler, the vertical ruler and the page area
/// (File › Options › Advanced › Show vertical ruler in Print Layout view).
pub(crate) fn ruler_split(full: Rect, show_ruler: bool, vertical: bool) -> (Option<Rect>, Option<Rect>, Rect) {
    if show_ruler && !vertical {
        let h = Rect::from_min_max(full.min, pos2(full.max.x, full.min.y + RULER));
        (Some(h), None, Rect::from_min_max(pos2(full.min.x, full.min.y + RULER), full.max))
    } else if show_ruler {
        let h = Rect::from_min_max(pos2(full.min.x + RULER, full.min.y), pos2(full.max.x, full.min.y + RULER));
        let v = Rect::from_min_max(pos2(full.min.x, full.min.y + RULER), pos2(full.min.x + RULER, full.max.y));
        (Some(h), Some(v), Rect::from_min_max(pos2(full.min.x + RULER, full.min.y + RULER), full.max))
    } else {
        (None, None, full)
    }
}

/// The document window's scroll bars shown: (horizontal, vertical) (File › Options › Advanced ›
/// Show horizontal / vertical scroll bar); neither in Read Mode.
pub(crate) fn scroll_bars_shown(app: &WordApp) -> (bool, bool) {
    let on = !app.session.view.read_mode;
    (on && app.ui.horizontal_scroll_bar, on && app.ui.vertical_scroll_bar)
}

/// The room the pages leave at the right for the vertical scroll bar: none while it is hidden.
fn scroll_bar_room(app: &WordApp) -> f32 {
    if scroll_bars_shown(app).1 { SCROLLBAR } else { 0.0 }
}

/// The rectangle the document's scroll area lays itself out in: the page area, grown by one bar's
/// room on the axis whose bar is hidden while the other shows, so that bar lies outside the clip
/// (the page area) and the pages keep the whole area. `bars` is [`scroll_bars_shown`].
fn hidden_bar_rect(area: Rect, bars: (bool, bool), bar: f32, bar_on_left: bool) -> Rect {
    match bars {
        (true, false) if bar_on_left => Rect::from_min_max(pos2(area.min.x - bar, area.min.y), area.max),
        (true, false) => Rect::from_min_max(area.min, pos2(area.max.x + bar, area.max.y)),
        (false, true) => Rect::from_min_max(area.min, pos2(area.max.x, area.max.y + bar)),
        _ => area,
    }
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
    let (hruler, vruler, area) = ruler_split(full, show_ruler, app.ui.vertical_ruler);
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
            zoom_anchor = page_at(&app.canvas.page_rects, &app.canvas.page_bands, layout, app.canvas.scale, p).map(|at| (p, at));
        }
        let pct =
            (app.canvas.scale / PX_PER_PT * zoom_delta * 100.0).clamp(if read_mode { 75.0 } else { 10.0 }, if read_mode { 150.0 } else { 500.0 });
        let id = if read_mode { "view.readTextSize" } else { "view.zoom" };
        app.canvas.wheel.cancel();
        let _ = app.run(id, json!({"value": pct}));
    }
    let avail = if read_mode { area.size() } else { area.size() - vec2(scroll_bar_room(app), 0.0) };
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
    let scale_before = app.canvas.scale;
    app.canvas.scale = geo.scale;
    sync_fit_zoom(app, geo.scale);
    // A zoom with no pointer (the slider, the Zoom dialog, a fit zoom in a resized window, #8160)
    // keeps the text that was at the top of the window there, as a wheel zoom keeps the place
    // under the pointer.
    let top_anchor = if rescaled
        && zoom_anchor.is_none()
        && !read_mode
        && let Some(vp) = app.canvas.viewport
    {
        top_anchor(&app.canvas.page_rects, &app.canvas.page_bands, layout, scale_before, vp.min).map(|at| (vp.min, at))
    } else {
        None
    };
    let anchored = if let Some((p, (page, x, y))) = zoom_anchor
        && let (Some(pr), Some(lp), Some(vp)) = (geo.rects.get(page), layout.pages.get(page), app.canvas.viewport)
    {
        let s = page_screen_scale(*pr, lp, geo.scale);
        app.canvas.scroll_max = (geo.size - vp.size()).max(egui::Vec2::ZERO);
        app.canvas.scroll_request = Some(pr.min.to_vec2() + vec2(x, y) * s - (p - vp.min));
        true
    } else if let Some((p, (page, x, y))) = top_anchor
        && let (Some(pr), Some(lp), Some(vp)) = (geo.rects.get(page), layout.pages.get(page), app.canvas.viewport)
    {
        let s = page_screen_scale(*pr, lp, geo.scale);
        app.canvas.scroll_max = (geo.size - vp.size()).max(egui::Vec2::ZERO);
        let at = pr.min.to_vec2() + vec2(x, y) * s - (p - vp.min);
        // Across, the place is kept only on a page wider than the window; a narrower one is
        // centred and there is nothing to keep.
        let x = if pr.width() > vp.width() { at.x } else { app.canvas.scroll_offset.x };
        app.canvas.scroll_request = Some(vec2(x, at.y));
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

/// The page at the top edge `y` of the window and the page-relative point there (as
/// [`page_at`]): the first page whose visible band reaches below that edge, so in the gap
/// between two pages the one below. `rects` are the pages on screen at `scale`.
fn top_anchor(rects: &[Rect], bands: &[(f32, f32)], layout: &DocLayout, scale: f32, p: Pos2) -> Option<(usize, f32, f32)> {
    let i = rects.iter().enumerate().position(|(i, r)| bands.get(i).map_or(r.max.y, |&(_, bottom)| r.min.y + bottom) > p.y)?;
    let r = rects.get(i)?;
    let s = layout.pages.get(i).map_or(scale, |page| page_screen_scale(*r, page, scale));
    (s > 0.0).then(|| (i, (p.x - r.min.x) / s, (p.y - r.min.y) / s))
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
    if !down && !released {
        app.canvas.eq_grip = None;
    }
    if app.canvas.dragging && !down && !released {
        app.canvas.dragging = false;
        app.canvas.math_drag = false;
        app.canvas.column_drag = None;
        app.canvas.unit_drag = None;
        app.canvas.plain_drag = None;
        app.canvas.multi_drag = None;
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
    // File › Options › Advanced › Show horizontal / vertical scroll bar, and Read Mode: a hidden bar
    // only hides; the area still scrolls both ways (our own wheel, key and caret scrolling).
    // egui has one visibility for both bars: with one hidden, both are always laid out and the
    // hidden one's strip lies outside the clip ([`hidden_bar_rect`]).
    let (h_bar, v_bar) = scroll_bars_shown(app);
    if !h_bar && !v_bar {
        scroll_area = scroll_area.scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
    } else if h_bar != v_bar {
        scroll_area = scroll_area.scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible);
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
            // The pages' own fitted scale: the last frame's may still be the columns' (#7634).
            paper_width(&layout) * paper_scale(&layout, full.size()) + GAP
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
    /// Subpixel text for the page rasters made at the screen's own scale ([`frame_lcd`]).
    lcd: Option<wordcraft_render::LcdOrder>,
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
        lcd,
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
            // Subpixel text only on a raster that is the screen's own: scaled, each colour's edge would miss its stripe.
            opts.lcd = lcd.filter(|_| own_scale(scale_px, geo.scale * ppp));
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
                    opts.lcd = lcd.filter(|_| own_scale(scale_px, geo.scale * ppp));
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
                    // With more than one section, each tag also names the page's section.
                    if app.session.doc.sections().len() > 1 {
                        let section = crate::i18n::fmt(tl!("Section {n}"), &[("n", &page.section.saturating_add(1).to_string())]);
                        let text = painter.layout_no_wrap(section, regular(11.0), t.accent_text);
                        let width = text.size().x + 12.0;
                        let badge = Rect::from_min_size(pos2(visual_sr.max.x - width - 2.0, tr.min.y), vec2(width, tr.height()));
                        painter.rect_filled(badge, 2.0, t.checked);
                        painter.galley(badge.center() - text.size() / 2.0, text, t.accent_text);
                    }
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
        && let Some((page, x, y)) = page_at(rects, &geo.bands, layout, geo.scale, p)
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
        && let Some((page, x, y)) = page_at(rects, &geo.bands, layout, geo.scale, p)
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
        && let Some((page, x, y)) = page_at(rects, &geo.bands, layout, geo.scale, p)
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
    let over_grip = ui.input(|i| i.pointer.latest_pos()).is_some_and(|p| app.canvas.eq_options.is_some_and(|f| f.grip.contains(p)));
    if let Some(c) = crate::ink::pointer_cursor(app, ui, &rects, layout, geo.scale, resp.hovered()) {
        ui.ctx().set_cursor_icon(c);
    } else if app.canvas.eq_grip.as_ref().is_some_and(|g| g.moved) {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    } else if resp.hovered() && over_grip {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    } else if resp.hovered() || app.canvas.obj_drag.is_some() {
        let latest = ui.input(|i| i.pointer.latest_pos());
        let mods = ui.input(|i| i.modifiers);
        let over_object = latest.and_then(|p| crate::objects::cursor(app, layout, &rects, geo.scale, p, mods));
        // The selection bar: Word shows a right-pointing arrow there; egui has none, so the
        // plain arrow stands in (#856).
        let in_bar = app.session.sel.focus.story == StoryRef::Body
            && (app.canvas.unit_drag.as_ref().is_some_and(|d| d.unit == "line")
                || latest
                    .and_then(|p| page_at(&rects, &geo.bands, layout, geo.scale, p))
                    .is_some_and(|(pg, x, y)| layout.selection_bar_at(pg, x, y).is_some()));
        // An armed Format Painter shows over the text, as Word's brush does; egui has no brush,
        // so the copy pointer stands in (#3453). The selection bar keeps its arrow.
        // The workspace around and between the pages keeps the arrow, as Word's does (#4114); a
        // drag that started on a page keeps the I-beam wherever it goes, one that started in the
        // workspace does not.
        let on_page = |p| on_visible_page(&rects, &geo.bands, p);
        let drag_from_page = resp.dragged() && ui.input(|i| i.pointer.press_origin()).is_some_and(on_page);
        let off_page = !drag_from_page && !latest.is_some_and(on_page);
        // Select Objects (Home › Select) shows the arrow over the text too: a click there picks
        // objects, not a caret position.
        let fallback = if in_bar || off_page || app.canvas.select_objects {
            egui::CursorIcon::Default
        } else if app.session.painter_armed() {
            egui::CursorIcon::Copy
        } else {
            egui::CursorIcon::Text
        };
        // A Format Painter holding a shape's formatting shows its pointer over the objects too.
        let over_object = over_object.map(|c| if app.session.shape_painter.is_some() { egui::CursorIcon::Copy } else { c });
        // Ctrl/⌘ held over a link shows the hand, as a click there follows it (#8975).
        let fallback = if fallback == egui::CursorIcon::Text
            && !app.session.painter_armed()
            && latest.is_some_and(|p| input::ctrl_over_link(app, ui, layout, &rects, &geo.bands, geo.scale, p))
        {
            egui::CursorIcon::PointingHand
        } else {
            fallback
        };
        ui.ctx().set_cursor_icon(over_object.unwrap_or(fallback));
    }
    paint_fold_arrows(app, ui, layout, &rects, geo.scale, out.inner_rect);
    crate::table_resize::cursor(app, ui, &resp, layout, &rects, geo.scale);
    crate::table_mouse::cursor(app, ui, &resp, layout, &rects, geo.scale);
    crate::table_pen::cursor(app, ui, &resp);
    // Windows' I-beam is lost on white paper there: draw one that shows (#1746).
    if app.canvas.drawn_ibeam
        && !app.canvas.select_objects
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
    if let Some(h) = hruler {
        rulers(app, ui, h, vruler, &rects, layout, geo.scale);
    } else if app.canvas.table_resize.as_ref().is_some_and(crate::table_resize::ResizeDrag::on_ruler) {
        // Hidden rulers can't finish a border drag they started: drop it with its preview (#8915).
        app.canvas.table_resize = None;
    }
    crate::mini_toolbar::track_dismissal(app, ui.ctx(), area);
    if let Some(sel) = app.canvas.mini_anchor
        && app.ui.mini_toolbar
    {
        crate::mini_toolbar::show(app, ui.ctx(), sel, out.inner_rect);
    }
    // Layout Options beside the selected picture (#6184).
    crate::picture_layout::show(app, ui.ctx(), layout, &rects, out.inner_rect);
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
    crate::select_objects::paint(app, painter, t);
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
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
    }
    app.canvas.auto_scroll.paint(ui, out.inner_rect);
    if let Some(h) = hruler {
        rulers(app, ui, h, vruler, &rects, layout, geo.scale);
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
    // The panes drew before the canvas: no Pages tab this frame, no thumbnails kept.
    if !std::mem::take(&mut app.canvas.thumbnails_shown) {
        app.canvas.thumbnails.clear();
    }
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
    let scroll_style = if ui.spacing().scroll == egui::style::ScrollStyle::floating() { canvas_scroll_style() } else { ui.spacing().scroll };
    let bars = scroll_bars_shown(app);
    let bar_rect = hidden_bar_rect(area, bars, scroll_style.allocated_width(), ui.style().right_to_left);
    let mut ui_area = ui.new_child(egui::UiBuilder::new().max_rect(bar_rect));
    if bar_rect != area {
        // The hidden bar's strip is outside the page area: clip it away there, and only there.
        let mut clip = ui.clip_rect();
        if bar_rect.min.x < area.min.x {
            clip.min.x = clip.min.x.max(area.min.x);
        }
        if bar_rect.max.x > area.max.x {
            clip.max.x = clip.max.x.min(area.max.x);
        }
        if bar_rect.max.y > area.max.y {
            clip.max.y = clip.max.y.min(area.max.y);
        }
        ui_area.set_clip_rect(clip);
    }
    // The bars are drawn with `ui_area`'s style; what the pages draw gets the inherited one back.
    let inherited = std::sync::Arc::clone(ui_area.style());
    ui_area.spacing_mut().scroll = scroll_style;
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
        // Subpixel text, where it is asked for and the pages are at rest; a page drawn the other way is another raster.
        let lcd = frame_lcd(app, ppp, zooming);
        let page_view = {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (view_key(app, dim_body, hidden.as_ref().map(|(_, p)| p), hinted), lcd).hash(&mut h);
            h.finish()
        };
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
            lcd,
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
        app.canvas.page_bands.clone_from(&geo.bands);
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
        find_marks(app, &painter, &rects, &layout, geo.scale, &t);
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
        // The page keeps the keyboard focus while another window is active, but the caret shows and blinks only in the
        // active window: a window in the background asks for no frames to blink it (#7674).
        let active = focused && ui.ctx().input(|input| input.focused);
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
            let selection = app.session.math_selection();
            // The argument the caret is in (a numerator, a radicand…) is shaded, unless part
            // of the equation is selected.
            if selection.is_none()
                && !m.pos.path.is_empty()
                && let Some((x0, x1, up, down)) = ml.arg_extent(&m.pos.path)
            {
                let arg = Rect::from_min_max(
                    pos2(pr.min.x + (ex + x0) * s, pr.min.y + (base - up) * s),
                    pos2(pr.min.x + (ex + x1) * s, pr.min.y + (base + down) * s),
                );
                painter.rect_filled(arg.expand(1.0), 0.0, t.selection);
            }
            paint_math_selection(&painter, &t, *pr, &bx, s, &frame, selection.as_ref());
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
            paint_drop_caret(&painter, &t, &layout, &rects, app.session.page_hint, app.canvas.eq_grip.as_ref().and_then(|g| g.drop.as_ref()), s);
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
                        shown: active,
                        since_ms: since,
                        on,
                    },
                );
                // No caret while part of the equation is selected.
                if look.opacity > 0.0 && active && selection.is_none() {
                    let caret_color = caret_color_at(app, &layout, pi, ex + slot.x, base - slot.y + (slot.d - slot.a) / 2.0, page_view, dim_body);
                    painter.line_segment(look.bar, Stroke::new(1.5, caret_color.gamma_multiply(look.opacity)));
                }
                if active {
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(530 - (since as u64 % 530)));
                }
                if focused {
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
            let shown = preview_sel(app).unwrap_or(&app.session.sel).is_collapsed() && active;
            let look = crate::caret_glide::look(
                app,
                ui,
                crate::caret_glide::LookRequest { content_origin, geometry: &geo, target: bar, shown, since_ms: since, on },
            );
            if shown && look.opacity > 0.0 {
                let color = preedit_color.unwrap_or_else(|| caret_color(app));
                painter.line_segment(look.bar, Stroke::new(1.5, color.gamma_multiply(look.opacity)));
            }
            if active {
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

/// The matches Find marks on the page: Reading Highlight's, or else the Navigation pane's while
/// it is open, but only for the query its search box shows, so a Find dialog search or a stale
/// pane query leaves no highlights, as in Word (#9408).
pub(crate) fn found_marks(app: &mut WordApp) -> Vec<(Pos, Pos)> {
    if !app.session.find.highlight && (app.nav_query.is_empty() || app.nav_query != app.session.find.query) {
        return Vec::new();
    }
    app.session.find_highlights().iter().take(5000).cloned().collect()
}

/// Find › Reading Highlight, or the Navigation pane's matches. Their places are the document's,
/// not the preview's. The match the selection is on stands out from the rest.
fn find_marks(app: &mut WordApp, painter: &egui::Painter, rects: &[Rect], layout: &DocLayout, scale: f32, t: &Tokens) {
    if preview_sel(app).is_some() {
        return;
    }
    let marks = found_marks(app);
    let current = app.session.sel.ordered();
    for (a, b) in &marks {
        let color = if (a, b) == (&current.0, &current.1) { t.find_current } else { t.find_highlight };
        for (pi, r) in layout.selection_rects(&app.session.doc, a, b, app.session.page_hint) {
            if let Some(pr) = rects.get(pi) {
                let s = layout.pages.get(pi).map_or(scale, |page| page_screen_scale(*pr, page, scale));
                let hr = Rect::from_min_size(pos2(pr.min.x + r.x * s, pr.min.y + r.y * s), vec2(r.w * s, r.h * s));
                painter.rect_filled(hr, 0.0, color);
            }
        }
    }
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
mod tests_click_and_type;
#[cfg(test)]
mod tests_ctrl_click_drag;
#[cfg(test)]
mod tests_ctrl_click_links;
#[cfg(test)]
mod tests_link_list_context;
#[cfg(test)]
mod tests_link_menu_actions;
#[cfg(test)]
mod tests_note_clicks;
#[cfg(test)]
mod tests_rtl_gutter;
#[cfg(test)]
mod tests_smart_cursoring;

/// A press on the equation frame's grip: where it began, whether the pointer has moved off it
/// (a drag, not a click), and the text position the equation would be dropped at.
#[derive(Clone, Debug)]
pub struct GripDrag {
    start: Pos2,
    moved: bool,
    drop: Option<Pos>,
}

/// A selection inside the equation being edited, highlighted from its first to its last caret
/// position: in the top-level argument the whole frame's height, as in Word; deeper, the
/// argument's.
fn paint_math_selection(
    painter: &egui::Painter,
    t: &Tokens,
    pr: Rect,
    bx: &wordcraft_layout::hit::EquationBox,
    s: f32,
    frame: &EquationFrame,
    sp: Option<&wordcraft_doc::math_edit::MathSpan>,
) {
    let Some(sp) = sp else { return };
    let (ex, base, ml) = (bx.x, bx.base, &bx.math);
    let (Some(a), Some(b)) = (ml.slot(&sp.path, sp.start), ml.slot(&sp.path, sp.end)) else { return };
    let (x0, x1) = (pr.min.x + (ex + a.x) * s, pr.min.x + (ex + b.x) * s);
    let (y0, y1) = match ml.arg_extent(&sp.path) {
        Some((_, _, up, down)) if !sp.path.is_empty() => (pr.min.y + (base - up) * s, pr.min.y + (base + down) * s),
        _ => (frame.outline.min.y + 1.0, frame.outline.max.y - 1.0),
    };
    painter.rect_filled(Rect::from_min_max(pos2(x0.min(x1), y0), pos2(x0.max(x1), y1)), 0.0, t.selection);
}

/// Dragging the equation frame's grip: a dotted caret where the equation will land.
fn paint_drop_caret(painter: &egui::Painter, t: &Tokens, layout: &DocLayout, rects: &[Rect], page_hint: usize, to: Option<&Pos>, s: f32) {
    let Some(c) = to.and_then(|to| layout.caret_on(to, page_hint)) else { return };
    let Some(dr) = rects.get(c.page) else { return };
    let scale = layout.pages.get(c.page).map_or(s, |page| page_screen_scale(*dr, page, s));
    let x = (dr.min.x + c.x * scale).round() + 0.5;
    let (y0, y1) = (dr.min.y + c.top * scale, dr.min.y + (c.top + c.height) * scale);
    let mut y = y0;
    while y < y1 {
        painter.line_segment([pos2(x, y), pos2(x, (y + 2.0).min(y1))], Stroke::new(1.5, t.equation_box));
        y += 4.0;
    }
}
