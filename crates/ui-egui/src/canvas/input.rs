use super::balloons::over_balloon;
use super::folds::{fold_arrow_min_side, folds_headings};
use super::links::{field_showing_code, follow_hint, follow_link, is_generated_bookmark_link, link_and_tip_under, link_hover_text, link_under};
use super::navigation::page_at;
use super::revision_tip::revision_under;
use super::story::{double_click_leaves, enters_header_footer, part_kind, text_box_host};
use super::{CanvasState, DocLayout, LabelDrag, ListLevel, PartKind, Pos, Pos2, Rect, StoryRef, Ui, WordApp, json, move_level};

/// Drag-select auto-scroll (#688): the pointer within this many points of the viewport's edge
/// starts scrolling, like Word.
pub(super) const EDGE_MARGIN: f32 = 32.0;

/// Auto-scroll speed (points/s) at the margin's inner boundary and at (or past) the edge.
const EDGE_SPEED_MIN: f32 = 45.0;

pub(super) const EDGE_SPEED_MAX: f32 = 720.0;

/// Longest frame time trusted for auto-scroll (a stall shouldn't jump the page).
pub(super) const EDGE_MAX_DT: f32 = 0.1;

/// See [`CanvasState::unit_drag`].
pub(super) struct UnitDrag {
    pub(super) unit: &'static str,
    /// Clicks in a row that made it (2 or 3; 1 for Ctrl/⌘+click).
    clicks: u8,
    start: Pos,
    end: Pos,
    last: Pos,
}

/// See [`CanvasState::multi_drag`]. A drag past the click distance adds the piece from `start`
/// to the pointer (`select.add`); a click without one selects the sentence on release, and the
/// selection is kept so that a second click (a Ctrl/⌘+double-click) adds the word instead.
pub(super) struct MultiDrag {
    /// The selection the piece is added to.
    sel: wordcraft_engine::Selection,
    column: Option<wordcraft_engine::ColumnBlock>,
    /// Where the press hit, its screen point and the last position the pointer hit.
    start: Pos,
    at: Pos2,
    last: Pos,
    /// A piece was added (dragged, or the word of a double-click).
    added: bool,
    /// Clicks in a row (1, or 2 for a double-click).
    clicks: u8,
}

impl MultiDrag {
    /// A Ctrl/⌘+press on the current selection that hasn't added a piece yet.
    #[cfg(test)]
    pub(super) fn pressed(s: &wordcraft_engine::Session) -> Self {
        let start = s.sel.focus.clone();
        Self { sel: s.sel.clone(), column: s.column.clone(), start: start.clone(), at: Pos2::ZERO, last: start, added: false, clicks: 1 }
    }

    /// Put back the selection the piece is added to, clamped to the document as it is now; if
    /// the document changed under it, its pieces are dropped and only the clamped selection stays.
    fn restore(&self, s: &mut wordcraft_engine::Session) {
        let sel = wordcraft_engine::Selection { anchor: s.doc.clamp(&self.sel.anchor), focus: s.doc.clamp(&self.sel.focus) };
        s.column = if sel == self.sel { self.column.clone() } else { None };
        s.sel = sel;
    }
}

/// After a whole-document selection from a press (not a line, so it can't grow): holds the press
/// so its release isn't a caret click.
pub(crate) fn hold_document_selection(app: &mut WordApp, clicks: u8) {
    let (start, end) = app.session.sel.ordered();
    app.canvas.unit_drag = Some(UnitDrag { unit: "document", clicks, start, last: end.clone(), end });
    app.canvas.dragging = true;
}

/// Clicks in a row for a press at `at` (time `now`) after `last`: within the double-click
/// delay and distance it counts up to 3 (a triple-click), otherwise it starts again at 1.
pub(crate) fn press_count(last: Option<(f64, Pos2, u8)>, now: f64, at: Pos2, delay: f64, dist: f32) -> u8 {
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

/// Whether wheel input counts as being over the canvas. Another widget's drag (a scrollbar, say)
/// owns the wheel, but a drag-select on the canvas itself keeps scrolling so a long passage can be selected.
pub(super) fn wheel_hovered(over_canvas: bool, any_drag: bool, drag_selecting: bool) -> bool {
    over_canvas && (!any_drag || drag_selecting)
}

/// The drag auto-scroll along one axis for a pointer at `p` inside the viewport band `lo..hi`, in
/// the wheel's convention (positive = content moves down the screen, toward the document's start):
/// nothing while the pointer is [`EDGE_MARGIN`] or more inside, then ramping from
/// [`EDGE_SPEED_MIN`] at the margin to [`EDGE_SPEED_MAX`] at the edge (and capping beyond it),
/// applied over `dt` seconds. Junk numbers scroll nothing.
pub(super) fn edge_scroll(p: f32, lo: f32, hi: f32, dt: f32) -> f32 {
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
pub(super) fn clamped_scroll(before: egui::Vec2, delta: egui::Vec2, max: egui::Vec2) -> egui::Vec2 {
    (before - delta).clamp(egui::Vec2::ZERO, max)
}

/// Paint the selection with the Format Painter's formatting, when it is armed and something is
/// selected.
fn apply_format_painter(app: &mut WordApp) {
    if app.session.painter.is_some() {
        let _ = app.run("edit.pasteFormat", json!({}));
    }
}

/// Routes pointer input: pen or eraser ink, object and crop drags, table border, selection and move
/// handles, then page hit testing, outlines, headers and footers, equations, selection and caret
/// interaction.
pub(super) fn mouse(app: &mut WordApp, ui: &Ui, resp: &egui::Response, rects: &[Rect], layout: &DocLayout, scale: f32) {
    let Some(pointer) = route_pointer_targets(app, ui, resp, rects, layout, scale) else {
        return;
    };
    // While drag-selecting, the pointer may sit past the viewport's edge (or the window's):
    // hit-test where it would be inside the view, so as the edge auto-scroll moves the content the
    // selection keeps growing under a stationary pointer (#688).
    let p = if app.canvas.dragging
        && ui.input(|i| i.pointer.primary_down())
        && let Some(vp) = app.canvas.viewport
    {
        vp.clamp(pointer)
    } else {
        pointer
    };
    let Some((page, x, y)) = page_at(rects, &app.canvas.page_bands, layout, scale, p) else { return };
    let story = app.session.sel.focus.story;
    let fold_min = fold_arrow_min_side(rects, layout, page, scale);
    handle_page_pointer(app, PagePointer { ui, resp, layout, rects, scale, p, page, x, y, story, fold_min });
}

fn route_pointer_targets(app: &mut WordApp, ui: &Ui, resp: &egui::Response, rects: &[Rect], layout: &DocLayout, scale: f32) -> Option<Pos2> {
    // A pen or the eraser (Draw tab) owns the pointer.
    if crate::ink::pointer(app, ui, resp, rects, layout, scale) {
        return None;
    }
    let pointer = resp.interact_pointer_pos().or_else(|| resp.hover_pos());
    // An object (or crop handle) drag follows the pointer anywhere until it's released.
    let dragging = app.canvas.obj_drag.is_some() || app.canvas.crop_drag.is_some();
    let object_pointer = pointer.or_else(|| dragging.then(|| ui.input(|i| i.pointer.latest_pos())).flatten());
    if let Some(at) = object_pointer
        && crate::objects::pointer(app, ui, resp, rects, layout, scale, at)
    {
        return None;
    }
    // Select Objects (Home › Select): a drag on the page draws a selection rectangle, and the
    // text takes no clicks.
    if crate::select_objects::pointer(app, ui, resp, rects, layout, scale) {
        return None;
    }
    // A press on a table border (or the table's resize handle) drags it instead of the caret.
    if crate::table_resize::pointer(app, ui, resp, rects, layout, scale) {
        return None;
    }
    // A press on a table's selection area, insert button or move handle.
    if crate::table_mouse::pointer(app, ui, resp, rects, layout, scale) {
        return None;
    }
    // A drag that started on a list number or bullet moves that level's indents directly (#4282):
    // the number and the text at the level follow the pointer, as in Word, without the ruler.
    if let Some(mut d) = app.canvas.label_drag.clone() {
        let (down, at) = ui.input(|i| (i.pointer.primary_down(), i.pointer.latest_pos()));
        if down {
            if let Some(at) = at
                && scale.is_finite()
                && scale > 0.0
            {
                let dx = (at.x - d.start_x) / scale;
                let dx = if d.rtl { -dx } else { dx };
                if dx.abs() >= 1.0 {
                    let aligned = d.start_aligned + dx;
                    let indent = d.start_indent + dx;
                    if (aligned - d.last_aligned).abs() >= 0.01 || (indent - d.last_indent).abs() >= 0.01 {
                        if d.moved {
                            app.session.join_next_undo();
                        }
                        d.moved = true;
                        d.last_aligned = aligned;
                        d.last_indent = indent;
                        move_level(app, &d.level, json!({"alignedAt": aligned, "indentAt": indent}));
                    }
                }
            }
            app.canvas.label_drag = Some(d);
        } else {
            app.canvas.label_drag = None;
        }
        return None;
    }
    pointer
}

#[derive(Clone, Copy)]
struct PagePointer<'a> {
    ui: &'a Ui,
    resp: &'a egui::Response,
    layout: &'a DocLayout,
    rects: &'a [Rect],
    scale: f32,
    p: Pos2,
    page: usize,
    x: f32,
    y: f32,
    story: StoryRef,
    /// The smallest fold arrow hit target on `page`, in page points ([`fold_arrow_min_side`]).
    fold_min: f32,
}

fn handle_page_pointer(app: &mut WordApp, pointer: PagePointer<'_>) {
    let PagePointer { ui, resp, layout, p, page, x, y, story, .. } = pointer;
    let mods = ui.input(|i| i.modifiers);
    if skip_equation_or_outline(app, &pointer) {
        return;
    }
    let on_frame = app.canvas.eq_options.is_some_and(|f| f.strip.contains(p) || f.grip.contains(p));
    if handle_completed_click(app, &pointer) {
        return;
    }
    let hf_zone = if app.session.view.mode == wordcraft_layout::ViewMode::Print && !app.session.view.read_mode {
        layout.header_footer_zone(page, y)
    } else {
        None
    };
    let hf_enter = enters_header_footer(app, story, hf_zone);
    let pressed = ui.input(|i| i.pointer.primary_pressed()) && resp.contains_pointer() && !over_balloon(app, p);
    // The equation frame's grip and options strip stay in the equation: the grip drags it (or a
    // click selects it), the strip's click opens its menu (in `show`).
    if pressed && on_frame {
        if app.canvas.eq_options.is_some_and(|f| f.grip.contains(p)) {
            app.canvas.eq_grip = Some(super::GripDrag { start: p, moved: false, drop: None });
        }
        return;
    }
    if pressed {
        if handle_primary_press(app, &pointer, mods, hf_zone, hf_enter) {
            return;
        }
    } else if handle_equation_drag(app, &pointer, mods) {
        // The equation's grip or a selection inside it took the pointer.
    } else if app.canvas.dragging
        && ui.input(|i| i.pointer.primary_down())
        && let Some(m) = app.canvas.multi_drag.as_mut()
    {
        // Each frame adds the piece to the selection as it was, so the drag shows it live (the
        // button held after a double-click keeps the word).
        let dist = ui.ctx().options(|o| o.input_options.max_click_dist);
        if m.clicks == 1
            && let Some(pos) = layout.hit(page, x, y, m.start.story)
            && pos != m.last
            && (m.added || (p - m.at).length() > dist)
        {
            m.last = pos.clone();
            m.added = true;
            m.restore(&mut app.session);
            let _ = app.session.run("select.add", &json!({"anchor": m.start, "focus": pos}));
            app.session.set_page_hint(page);
            app.canvas.caret_visible_since = crate::now_ms();
        }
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
            _ => layout.hit_with(page, x, y, story, app.canvas.straight_box),
        };
        if let Some(pos) = target
            && pos != d.last
        {
            d.last = pos.clone();
            let params = json!({"unit": d.unit, "start": d.start, "end": d.end, "pos": pos});
            let _ = app.run("select.dragUnit", params);
            app.session.set_page_hint(page);
            app.canvas.caret_visible_since = crate::now_ms();
        }
    } else if app.canvas.dragging && ui.input(|i| i.pointer.primary_down()) {
        // Through the command, so from one table cell into another the drag takes whole cells
        // (Word); straight to the session, as the app's `run` would scroll on every frame.
        let last = match &app.canvas.plain_drag {
            Some((_, last)) => last.clone(),
            None => app.session.sel_ends().focus.clone(),
        };
        if let Some((pos, upstream)) = layout.hit_with_affinity(page, x, y, story, app.canvas.straight_box)
            && pos != last
        {
            // Whole words and a whole paragraph's mark (File › Options › Advanced) were added
            // to the last frame's selection; the drag goes on from the press.
            let press = app.canvas.plain_drag.as_ref().map(|(press, _)| press.clone());
            if let Some(press) = &press
                && app.session.sel_ends() == &app.session.sel
            {
                app.session.sel = wordcraft_engine::Selection { anchor: press.clone(), focus: last };
            }
            let pj = serde_json::to_value(&pos).unwrap_or_default();
            let _ = app.session.run("caret.set", &json!({"pos": pj, "extend": true, "upstream": upstream}));
            if let Some(press) = press {
                let focus = app.session.sel.focus.clone();
                // Not when the drag took whole table cells (the command widened it).
                if app.session.sel_ends() == &app.session.sel && app.session.sel.anchor == press {
                    app.session.sel = wordcraft_engine::cmd::caret::plain_drag_selection(&mut app.session, &press, &focus);
                }
                app.canvas.plain_drag = Some((press, pos));
            }
            app.session.set_page_hint(page);
            app.canvas.caret_visible_since = crate::now_ms();
        }
        // The pointer was clamped into the viewport above, so when the edge auto-scroll moves the
        // content under it, this hit-test keeps the selection growing (#688).
    } else if app.canvas.dragging && ui.input(|i| i.pointer.primary_released()) {
        app.canvas.dragging = false;
        app.canvas.math_drag = false;
        app.canvas.column_drag = None;
        app.canvas.unit_drag = None;
        app.canvas.plain_drag = None;
        // A Ctrl/⌘+click that didn't drag selects the sentence (kept for a double-click, above).
        match app.canvas.multi_drag.as_ref() {
            Some(m) if !m.added => {
                let pj = serde_json::to_value(&m.start).unwrap_or_default();
                let _ = app.run("caret.set", json!({"pos": pj}));
                let _ = app.run("select.sentence", json!({}));
            }
            _ => app.canvas.multi_drag = None,
        }
        apply_format_painter(app);
    }
    // Use Ctrl+Click to follow hyperlink off: a press on a link released without a drag follows it.
    if ui.input(|i| i.pointer.primary_released())
        && let Some(link) = app.canvas.link_press.take()
        && resp.clicked()
    {
        app.canvas.dragging = false;
        follow_link(app, link);
        return;
    }
    show_hover_link(app, &pointer);
}

/// The pointer held after a press on the equation frame's grip (a drag moves the equation, a
/// click selects it) or inside the equation being edited (a drag selects part of it). Returns
/// true when it was one of those.
fn handle_equation_drag(app: &mut WordApp, pointer: &PagePointer<'_>, mods: egui::Modifiers) -> bool {
    let PagePointer { ui, layout, p, page, x, y, story, .. } = *pointer;
    if let Some(g) = app.canvas.eq_grip.as_mut() {
        if ui.input(|i| i.pointer.primary_down()) {
            // Dragging the grip: the equation will land at the text position under the pointer.
            g.moved |= (p - g.start).length() > 3.0;
            if g.moved {
                g.drop = layout.hit(page, x, y, story);
            }
        } else if let Some(g) = app.canvas.eq_grip.take() {
            match g.drop {
                // Ctrl (Option on the Mac) copies it there instead, as when dragging text in Word.
                Some(to) if g.moved => {
                    let copy = if cfg!(target_os = "macos") { mods.alt } else { mods.ctrl };
                    let _ = app.run("equation.moveTo", json!({"to": to, "copy": copy}));
                }
                // A click on the grip selects the whole equation.
                _ if !g.moved => {
                    if let Some(m) = app.session.math.clone() {
                        let _ = app.run("equation.exit", json!({"before": true}));
                        let end = Pos { off: m.at.off + wordcraft_doc::para::OBJ.len_utf8(), ..m.at.clone() };
                        app.session.sel = wordcraft_engine::Selection { anchor: m.at, focus: end };
                    }
                }
                _ => {}
            }
        }
        return true;
    }
    if app.canvas.math_drag && ui.input(|i| i.pointer.primary_down()) {
        // Dragging from inside the equation being edited selects part of it, up to the caret
        // position nearest the pointer, even with the pointer outside the equation.
        if let Some(m) = app.session.math.clone()
            && let Some(bx) = layout.equation_box(&m.at, app.session.page_hint)
            && bx.page == page
            && let Some(slot) = bx.math.hit(x - bx.x, bx.base - y)
            && (slot.path != m.pos.path || slot.off != m.pos.off)
        {
            let pos = wordcraft_doc::math_edit::MathPos::new(slot.path.clone(), slot.off);
            let _ = app.session.run("equation.edit", &json!({"pos": serde_json::to_value(&pos).unwrap_or_default(), "extend": true}));
            app.canvas.caret_visible_since = crate::now_ms();
        }
        return true;
    }
    false
}

/// Click and Type starts only below the last body line on the page: beside a line, the
/// double-click belongs to word selection.
fn below_last_body_line(layout: &DocLayout, page: usize, y: f32) -> bool {
    let Some(p) = layout.pages.get(page) else { return false };
    let last = wordcraft_layout::hit::page_lines(p, StoryRef::Body).into_iter().map(|line| line.bottom).fold(p.body.y, f32::max);
    y > last
}

/// A press. `true` when it was handled and the pointer is done (no hover tooltip this frame).
fn handle_primary_press(
    app: &mut WordApp,
    pointer: &PagePointer<'_>,
    mods: egui::Modifiers,
    hf_zone: Option<(Option<StoryRef>, bool)>,
    hf_enter: bool,
) -> bool {
    let PagePointer { ui, layout, p, page, x, y, story, fold_min, .. } = *pointer;
    let now = ui.input(|i| i.time);
    let (delay, dist) = ui.ctx().options(|o| (o.input_options.max_double_click_delay, o.input_options.max_click_dist));
    let clicks = press_count(app.canvas.last_press, now, p, delay, dist);
    app.canvas.last_press = Some((now, p, clicks));
    app.canvas.unit_drag = None;
    app.canvas.link_press = None;
    app.canvas.plain_drag = None;
    let prev_multi = app.canvas.multi_drag.take();
    if clicks <= 1 {
        app.canvas.hf_press_switched = false;
        app.canvas.click_and_type = false;
    }
    // A double-click that enters or leaves a header/footer is handled on release.
    let hf_switch = hf_enter || app.canvas.hf_press_switched || (double_click_leaves(app, story) && hf_zone.is_none());
    // Clicking into a footnote/endnote or a text box edits it; clicking outside a text box goes
    // back to where it is. While editing a header/footer, only its own text boxes are in reach.
    let story = pointer_story(app, layout, page, x, y, story);
    // While editing a header/footer, a press in another one (the footer while editing the
    // header, or another page's own) edits that one, with the caret at the press. Hit-tested
    // against the story being edited, the press put the caret back in it, scrolling the view
    // away from the band that was clicked.
    if !mods.shift
        && matches!(part_kind(app, story), Some(PartKind::Header | PartKind::Footer))
        && let Some((_, header)) = hf_zone
        && enters_header_footer(app, story, hf_zone)
    {
        app.canvas.column_drag = None;
        app.canvas.hf_press_switched = true;
        let id = if header { "insert.editHeader" } else { "insert.editFooter" };
        if app.run(id, json!({ "page": page })).is_ok() {
            let to = app.session.sel.focus.story;
            if let Some(pos) = app.session.layout().hit_with(page, x, y, to, app.canvas.straight_box) {
                app.session.sel = wordcraft_engine::Selection::caret(pos);
            }
            app.session.set_page_hint(page);
        }
        return true;
    }
    // A press in the header/footer area from the body leaves the caret where it is, as in
    // Word (#2103): moving it to the nearest body text scrolled the view there, away from the
    // footer the double-click was aiming at.
    if hf_switch && !mods.shift && hf_zone.is_some() && story == StoryRef::Body && app.session.sel.focus.story == StoryRef::Body {
        app.canvas.column_drag = None;
        return true;
    }
    // A press in an equation puts the caret there and starts a drag that selects part of it;
    // Shift+click in the equation being edited selects up to the click.
    if let Some((at, inner)) = layout.equation_hit(page, x, y, story)
        && (!mods.shift || app.session.math.as_ref().is_some_and(|m| m.at == at))
    {
        app.session.sel = wordcraft_engine::Selection::caret(at);
        let _ = app.run("equation.edit", json!({"pos": serde_json::to_value(&inner).unwrap_or_default(), "extend": mods.shift}));
        app.session.set_page_hint(page);
        app.canvas.dragging = true;
        app.canvas.math_drag = true;
        return true;
    }
    if app.session.math.is_some() {
        let _ = app.run("equation.exit", json!({}));
    }
    // A heading's fold arrow in the left margin (#1745) expands or collapses it.
    if story == StoryRef::Body
        && !mods.shift
        && !mods.alt
        && folds_headings(app)
        && let Some(block) = layout.fold_arrow_at(page, x, y, fold_min)
    {
        let _ = app.run("outline.toggleHeading", json!({ "block": block }));
        return true;
    }
    // The selection bar (the left margin beside body text, #856): a click selects the line,
    // a double-click the paragraph, a triple-click or Ctrl/⌘+click the document; Shift+click
    // extends by lines; dragging grows the selection by the clicked unit.
    if story == StoryRef::Body
        && !mods.alt
        && let Some(line) = layout.selection_bar_at(page, x, y)
    {
        app.canvas.column_drag = None;
        app.session.set_page_hint(page);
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
        return true;
    }
    // Clicking a number or bullet picks its list level (#4282): the caret goes into the item,
    // and the ruler then moves every item at that level, as clicking the number does in Word.
    app.canvas.list_level = None;
    if !mods.shift
        && !mods.command
        && !mods.alt
        && clicks <= 1
        && let Some((path, level)) = layout.label_at(page, x, y, story)
    {
        app.canvas.column_drag = None;
        app.session.set_page_hint(page);
        let at = Pos { story, path, off: 0 };
        let pj = serde_json::to_value(&at).unwrap_or_default();
        let _ = app.run("caret.set", json!({"pos": pj}));
        app.canvas.list_level = wordcraft_engine::cmd::lists::caret_list(&app.session).map(|num| ListLevel { num, level, at: at.clone() });
        if let Some(l) = app.canvas.list_level.clone()
            && let Some(lvl) = app.session.doc.numbering.level(l.num, l.level)
        {
            // The press starts a direct drag too: moving the pointer left or right moves the
            // level, not only the ruler (#4282).
            app.canvas.label_drag = Some(LabelDrag {
                level: l,
                start_x: p.x,
                start_aligned: lvl.indent - lvl.hanging,
                start_indent: lvl.indent,
                rtl: app.session.doc.para_at(&at).is_some_and(|p| app.session.doc.styles.resolve_para(&p.props).bidi),
                last_aligned: lvl.indent - lvl.hanging,
                last_indent: lvl.indent,
                moved: false,
            });
            let hint = crate::i18n::fmt(
                tl!("List level {level}: drag it or the ruler to move every item at this level"),
                &[("level", &(level as u32 + 1).to_string())],
            );
            app.status(hint);
        }
        return true;
    }
    // Click and Type: double-clicking empty page space below the last line adds the paragraphs
    // needed to reach the click. A double-click on a line, an object or a header/footer keeps
    // its own behaviour.
    if clicks == 2
        && story == StoryRef::Body
        && !hf_switch
        && hf_zone.is_none()
        && !mods.shift
        && !mods.alt
        && !mods.command
        && below_last_body_line(layout, page, y)
        && layout.line_at_point(page, x, y, story).is_none()
        && layout.object_at(page, x, y, 0.0).is_none()
        && app.run("caret.clickAndType", json!({"page": page, "x": x, "y": y})).is_ok()
    {
        app.canvas.click_and_type = true;
        app.canvas.dragging = false;
        app.canvas.column_drag = None;
        app.canvas.unit_drag = None;
        app.session.set_page_hint(page);
        return true;
    }
    let Some((pos, upstream)) = layout.hit_with_affinity(page, x, y, story, app.canvas.straight_box) else { return true };
    // Ctrl/⌘+click follows a hyperlink. With File › Options › Advanced › Use Ctrl+Click to follow
    // hyperlink off, a plain click does instead, on release, so a drag from a link still selects.
    if app.ui.ctrl_click_follows_links {
        if mods.command
            && let Some(link) = link_under(app, layout, page, x, y, &pos)
        {
            follow_link(app, link);
            return true;
        }
    } else if clicks == 1 && !mods.shift && !mods.command && !mods.alt {
        app.canvas.link_press = link_under(app, layout, page, x, y, &pos);
    }
    let pj = serde_json::to_value(&pos).unwrap_or_default();
    // With text selected, Ctrl/⌘+drag adds a separate piece and Ctrl/⌘+double-click the word
    // (#788); a Ctrl/⌘+click without a drag still selects the sentence, on release. With no
    // text selected, Ctrl/⌘+click and drag selects by sentences (#549).
    if mods.command && !mods.shift && !mods.alt && !hf_switch {
        if clicks == 2
            && let Some(mut m) = prev_multi
        {
            m.restore(&mut app.session);
            let _ = app.run("select.add", json!({"word": pj}));
            m.clicks = 2;
            m.added = true;
            app.canvas.multi_drag = Some(m);
            app.session.set_page_hint(page);
            app.canvas.dragging = true;
            return true;
        }
        if clicks == 1 && (!app.session.sel.is_collapsed() || app.session.selection_pieces().is_some()) {
            let (sel, column) = (app.session.sel.clone(), app.session.column.clone());
            app.canvas.multi_drag = Some(MultiDrag { sel, column, start: pos.clone(), at: p, last: pos, added: false, clicks: 1 });
            app.canvas.column_drag = None;
            app.session.set_page_hint(page);
            app.canvas.dragging = true;
            return true;
        }
    }
    // Alt+drag selects a column (block) of text.
    if mods.alt && !mods.shift && !mods.command {
        let _ = app.run("caret.set", json!({"pos": pj}));
        app.session.set_page_hint(page);
        app.canvas.column_drag = Some(((page, x, y), (page, x, y)));
        app.canvas.dragging = true;
        return true;
    }
    app.canvas.column_drag = None;
    // A single click in a MACROBUTTON field selects the whole field, as Word's "click here and
    // type" placeholder does, so the next typed text replaces it.
    if clicks == 1
        && !mods.shift
        && !mods.command
        && !mods.alt
        && let Some(sel) = wordcraft_engine::cmd::fields::click_selection(&app.session, &pos)
    {
        let _ = app.run("caret.set", json!({"pos": pj}));
        app.session.sel = sel;
        app.session.set_page_hint(page);
        app.canvas.dragging = true;
        return true;
    }
    let _ = app.run("caret.set", json!({"pos": pj, "extend": mods.shift, "upstream": upstream}));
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
    } else if !mods.shift {
        // A plain press: the drag from it may select whole words and paragraph marks.
        let at = app.session.sel.focus.clone();
        app.canvas.plain_drag = Some((at.clone(), at));
    }
    app.session.set_page_hint(page);
    app.canvas.dragging = true;
    // Format painter applies on mouse up
    false
}

fn pointer_story(app: &WordApp, layout: &DocLayout, page: usize, x: f32, y: f32, story: StoryRef) -> StoryRef {
    let is_note = |s| matches!(part_kind(app, s), Some(PartKind::Footnote | PartKind::Endnote));
    let is_box = |s| part_kind(app, s) == Some(PartKind::TextBox);
    let host = if is_box(story) { text_box_host(app, layout).unwrap_or(StoryRef::Body) } else { story };
    let in_hf = matches!(part_kind(app, host), Some(PartKind::Header | PartKind::Footer));
    let hf_box = if in_hf { layout.header_footer_text_box_at(page, x, y).map(StoryRef::Part) } else { None };
    match (hf_box, layout.story_at(page, x, y)) {
        (Some(b), _) => b,
        (None, Some(s)) if is_note(s) => s,
        (None, Some(s)) if is_box(s) && !in_hf => s,
        (None, Some(StoryRef::Body)) if is_note(story) => StoryRef::Body,
        (None, None) if is_note(story) && above_note(layout, page, x, y, story) => StoryRef::Body,
        _ if is_box(story) => host,
        _ => story,
    }
}

/// Whether (x, y) on `page`, on no story's text, lies above the text of `note` on that page and
/// there is body text there: blank space beside or below the body text, which is the body's, as the
/// notes sit below the body. Blank space beside or between the note's own lines stays the note's.
fn above_note(layout: &DocLayout, page: usize, x: f32, y: f32, note: StoryRef) -> bool {
    // The note's topmost line on the page: the one nearest the page's top-left corner.
    let note_top = layout.hit(page, 0.0, 0.0, note).and_then(|pos| layout.caret_on(&pos, page)).filter(|c| c.page == page).map(|c| c.top);
    note_top.is_none_or(|top| y < top - 2.0) && layout.hit(page, x, y, StoryRef::Body).is_some()
}

fn handle_completed_click(app: &mut WordApp, pointer: &PagePointer<'_>) -> bool {
    let PagePointer { ui, resp, layout, page, x, y, story, fold_min, .. } = *pointer;
    let mods = ui.input(|i| i.modifiers);
    // Click and Type already placed the caret on the double-click's press; its release must not
    // select a word.
    if app.canvas.click_and_type && resp.double_clicked() {
        app.canvas.click_and_type = false;
        app.canvas.dragging = false;
        app.canvas.unit_drag = None;
        return true;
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
        // Double-clicking a word (or triple-clicking a paragraph) with the Format Painter armed
        // paints it, as dragging across it does (#4410).
        apply_format_painter(app);
        return true;
    }
    // The press of a Ctrl/⌘+double-click already added the word.
    if released_clicks > 0 && app.canvas.multi_drag.as_ref().is_some_and(|m| m.clicks == released_clicks) {
        app.canvas.multi_drag = None;
        app.canvas.dragging = false;
        return true;
    }
    // Double-click in the header/footer area edits it (creating it when the page has none, #960);
    // double-click in the body leaves it. Print Layout only: the other views show no margins.
    let hf_zone = if app.session.view.mode == wordcraft_layout::ViewMode::Print && !app.session.view.read_mode {
        layout.header_footer_zone(page, y)
    } else {
        None
    };
    let hf_enter = enters_header_footer(app, story, hf_zone);
    if resp.double_clicked() {
        // The second press on a heading's fold arrow already toggled it: its release selects nothing.
        if story == StoryRef::Body && !mods.shift && !mods.alt && folds_headings(app) && layout.fold_arrow_at(page, x, y, fold_min).is_some() {
            return true;
        }
        // Its first press already moved into the header/footer and placed the caret.
        if app.canvas.hf_press_switched {
            return true;
        }
        if let Some((_, header)) = hf_zone
            && hf_enter
        {
            let id = if header { "insert.editHeader" } else { "insert.editFooter" };
            if app.run(id, json!({ "page": page })).is_ok()
                && let Some(pos) = app.session.layout().hit_with(page, x, y, app.session.sel.focus.story, app.canvas.straight_box)
            {
                app.session.sel = wordcraft_engine::Selection::caret(pos);
            }
            return true;
        }
        if double_click_leaves(app, story) && hf_zone.is_none() {
            let _ = app.run("insert.closeHeader", json!({}));
            if let Some(pos) = layout.hit_with(page, x, y, StoryRef::Body, app.canvas.straight_box) {
                app.session.sel = wordcraft_engine::Selection::caret(pos);
            }
            return true;
        }
        // Double-click a field showing its code: edit the code.
        if let Some(pos) = layout.hit_with(page, x, y, story, app.canvas.straight_box)
            && let Some(field) = field_showing_code(app, &pos)
        {
            app.session.sel = wordcraft_engine::Selection::caret(field);
            let _ = app.run("fields.setCode", json!({}));
            return true;
        }
        // Double-clicking a GOTOBUTTON follows it, as Alt+Shift+F9 does.
        if let Some(pos) = layout.hit_with(page, x, y, story, app.canvas.straight_box)
            && wordcraft_engine::cmd::fields::field_name_at(&app.session, &pos).as_deref() == Some("GOTOBUTTON")
        {
            app.session.sel = wordcraft_engine::Selection::caret(pos);
            let _ = app.run("fields.click", json!({}));
            return true;
        }
        let _ = app.run("select.word", json!({}));
        return true;
    }
    if resp.triple_clicked() {
        let _ = app.run("select.paragraph", json!({"cell": true}));
        return true;
    }
    false
}

fn skip_equation_or_outline(app: &mut WordApp, pointer: &PagePointer<'_>) -> bool {
    let PagePointer { ui, resp, layout, p, page, x, y, story, .. } = pointer;
    // Inside an equation, clicks place the caret in it (and double-clicks don't select words);
    // so do clicks on the grip and options strip of its frame.
    let on_frame = app.canvas.eq_options.is_some_and(|f| f.strip.contains(*p) || f.grip.contains(*p));
    if (resp.double_clicked() || resp.triple_clicked()) && (on_frame || layout.equation_hit(*page, *x, *y, *story).is_some()) {
        return true;
    }
    // Outline view: a paragraph's symbol selects it with what is under it; a double-click
    // expands or collapses the heading.
    if app.session.view.mode == wordcraft_layout::ViewMode::Outline
        && let Some(block) = layout.outline_symbol_at(*page, *x, *y)
    {
        if resp.double_clicked() {
            let _ = app.run("outline.toggle", json!({ "block": block }));
        } else if ui.input(|i| i.pointer.primary_pressed()) && resp.contains_pointer() {
            let _ = app.run("outline.selectSubtree", json!({ "block": block }));
            app.session.set_page_hint(*page);
        }
        return true;
    }
    false
}

/// Whether Ctrl/⌘ is held with the pointer over a link on the page (`p`, screen point), where
/// Word shows the pointing hand since a click there follows the link (#8975).
pub(super) fn ctrl_over_link(app: &WordApp, ui: &Ui, layout: &DocLayout, rects: &[Rect], bands: &[(f32, f32)], scale: f32, p: Pos2) -> bool {
    let mods = ui.input(|i| i.modifiers);
    if !mods.command {
        return false;
    }
    // A linked text box's own link follows on Ctrl/⌘+click inside it, but not with Shift held
    // (#9146); a text link inside it follows either way.
    if !mods.shift && crate::objects::link_at(app, layout, rects, scale, p).is_some() {
        return true;
    }
    let Some((page, x, y)) = page_at(rects, bands, layout, scale, p) else { return false };
    let story = pointer_story(app, layout, page, x, y, app.session.sel.focus.story);
    layout.hit_with(page, x, y, story, app.canvas.straight_box).is_some_and(|pos| link_under(app, layout, page, x, y, &pos).is_some())
}

fn show_hover_link(app: &WordApp, pointer: &PagePointer<'_>) {
    let PagePointer { ui, resp, layout, rects, scale, p, page, x, y, story, .. } = pointer;
    // Hover a link: show its target, unless the context menu is opening or open: a tooltip draws
    // above the menu and would cover its first items (#3368). A linked picture or shape under the
    // pointer comes first: it lies over the text (#5267). Otherwise a tracked change under the
    // pointer shows its kind, author and time (#7887); a link's tip comes first, as following the
    // link is what a click there can do.
    if !resp.hovered() || app.canvas.dragging || app.canvas.context_menu_open || resp.secondary_clicked() || ui.input(|i| i.pointer.secondary_down())
    {
        return;
    }
    // The text is the story under the pointer, as a click there takes it: a note or text box over
    // the body.
    let story = pointer_story(app, layout, *page, *x, *y, *story);
    let at = layout.hit_with(*page, *x, *y, story, app.canvas.straight_box);
    let link = crate::objects::link_at(app, layout, rects, *scale, *p).map(|link| (link, None, true)).or_else(|| {
        at.as_ref()
            .and_then(|pos| link_and_tip_under(app, layout, *page, *x, *y, pos))
            .map(|(link, tip)| (link, tip, app.ui.ctrl_click_follows_links))
    });
    let tip = match link {
        Some((link, screen_tip, ctrl_click)) => {
            // Linked pictures and shapes keep Ctrl/⌘+click: a plain click selects them.
            let target = if is_generated_bookmark_link(&link) { tl!("Current Document").to_string() } else { link };
            link_hover_text(&target, screen_tip.as_deref(), &follow_hint(ctrl_click))
        }
        None => match at.and_then(|pos| revision_under(app, layout, *page, *x, *y, &pos)) {
            Some(tip) => tip,
            None => return,
        },
    };
    egui::Tooltip::always_open(ui.ctx().clone(), ui.layer_id(), egui::Id::unique("link_tip"), egui::PopupAnchor::Pointer).show(|ui| {
        ui.label(tip);
    });
}
