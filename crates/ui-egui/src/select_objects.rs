//! Home › Editing › Select › Select Objects: a mode for picking the floating pictures, shapes
//! and text boxes that lie over (or behind) the text.
//!
//! While it is on, a click on an object selects it as always ([`crate::objects::pointer`] takes
//! that first); a press-drag that starts anywhere else on the page draws a dashed rectangle and,
//! on release, selects every floating object wholly inside it, as one multi-object selection
//! (`select.range` for the first, `select.addObject` for the others). A click on the text does
//! nothing: the caret stays where it is. Escape, typing, or the menu item again
//! (`ui.selectObjects`) leaves the mode.

use egui::{Pos2, Rect, Stroke, Ui};
use serde_json::json;
use wordcraft_doc::para::{OBJ, Wrap};
use wordcraft_doc::{Pos, StoryRef};
use wordcraft_layout::DocLayout;
use wordcraft_layout::hit::ObjectHit;

use crate::WordApp;
use crate::theme::Tokens;

/// A drag shorter than this (screen points either way) is a click, not a rectangle.
const MIN_DRAG: f32 = 3.0;

impl WordApp {
    /// Whether Home › Select › Select Objects is on.
    pub fn select_objects_mode(&self) -> bool {
        self.canvas.select_objects
    }

    /// `ui.selectObjects`: `value` true or false turns the mode on or off; no value toggles it.
    pub(crate) fn select_objects_command(&mut self, p: &serde_json::Value) -> Result<serde_json::Value, String> {
        let on = match p.get("value") {
            None => !self.canvas.select_objects,
            Some(serde_json::Value::Bool(on)) => *on,
            Some(_) => return Err("`value` must be true or false".into()),
        };
        self.set_select_objects_mode(on);
        Ok(json!({"selectObjects": self.canvas.select_objects}))
    }

    /// Turns Select Objects mode on or off; off drops a rectangle being drawn.
    pub fn set_select_objects_mode(&mut self, on: bool) {
        self.canvas.select_objects = on;
        if !on {
            self.canvas.marquee = None;
        }
    }
}

/// The page pointer while Select Objects is on. Returns true when the mode took it (always, while
/// on), so the text gets no click, drag or double-click.
pub fn pointer(app: &mut WordApp, ui: &Ui, resp: &egui::Response, pages: &[Rect], layout: &DocLayout, scale: f32) -> bool {
    if !app.canvas.select_objects {
        app.canvas.marquee = None;
        return false;
    }
    let (down, latest, origin) = ui.input(|i| (i.pointer.primary_down(), i.pointer.latest_pos(), i.pointer.press_origin()));
    if let Some((from, to)) = app.canvas.marquee {
        if down {
            app.canvas.marquee = Some((from, latest.unwrap_or(to)));
        } else {
            app.canvas.marquee = None;
            let to = latest.unwrap_or(to);
            if (to.x - from.x).abs() >= MIN_DRAG || (to.y - from.y).abs() >= MIN_DRAG {
                select_inside(app, layout, pages, scale, Rect::from_two_pos(from, to));
            } else {
                select_text_box_at(app, layout, pages, scale, from);
            }
        }
        return true;
    }
    if down
        && resp.is_pointer_button_down_on()
        && let Some(from) = origin
    {
        app.canvas.marquee = Some((from, latest.unwrap_or(from)));
    }
    true
}

/// The floating pictures, shapes and text boxes of the body whose frames (as drawn, turned)
/// lie wholly inside `area` (screen), in page order and front-most first on each page.
pub fn objects_inside(layout: &DocLayout, pages: &[Rect], scale: f32, area: Rect) -> Vec<ObjectHit> {
    let mut out: Vec<ObjectHit> = Vec::new();
    for (i, page) in pages.iter().enumerate() {
        if !page.intersects(area) {
            continue;
        }
        for o in layout.page_objects(i) {
            let inside = o.story == StoryRef::Body
                && o.wrap != Wrap::Inline
                && o.member.is_none()
                && area.contains_rect(crate::frame::to_screen(*page, scale, o.bounds()));
            if inside && !out.iter().any(|p| p.pos() == o.pos()) {
                out.push(o);
            }
        }
    }
    out
}

/// Selects the objects inside `area`: the first as the selection, the others added to it.
/// Nothing inside leaves the selection as it was.
fn select_inside(app: &mut WordApp, layout: &DocLayout, pages: &[Rect], scale: f32, area: Rect) {
    let found: Vec<Pos> = objects_inside(layout, pages, scale, area).iter().map(ObjectHit::pos).collect();
    let Some(first) = found.first().cloned() else { return };
    select_one(app, &first);
    // `select.addObject` takes an object out again when it is already among the picked ones,
    // so only those still missing (or picked earlier and outside the rectangle) are passed.
    let picked = wordcraft_engine::cmd::objects::picked_objects(&app.session);
    let toggle: Vec<&Pos> = found.iter().filter(|p| !picked.contains(p)).chain(picked.iter().filter(|p| !found.contains(p))).collect();
    if !toggle.is_empty() {
        let _ = app.run("select.addObject", json!({"objects": toggle}));
    }
}

/// Selects the object at `pos` alone.
fn select_one(app: &mut WordApp, pos: &Pos) {
    let end = Pos { off: pos.off + OBJ.len_utf8(), ..pos.clone() };
    let _ = app.run("select.range", json!({"anchor": pos, "focus": end}));
}

/// A click inside a floating text box's text selects the box (its border was the objects'
/// already); a click on the body text does nothing.
fn select_text_box_at(app: &mut WordApp, layout: &DocLayout, pages: &[Rect], scale: f32, at: Pos2) {
    let Some((page, x, y)) = crate::canvas::page_at(pages, &app.canvas.page_bands, layout, scale, at) else { return };
    let Some(StoryRef::Part(id)) = layout.story_at(page, x, y) else { return };
    let Some(o) = layout.text_box(id, page).filter(|o| o.story == StoryRef::Body && o.wrap != Wrap::Inline) else { return };
    select_one(app, &o.pos());
}

/// The rectangle being drawn: a dashed outline.
pub fn paint(app: &WordApp, painter: &egui::Painter, t: &Tokens) {
    let Some((from, to)) = app.canvas.marquee.filter(|_| app.canvas.select_objects) else { return };
    let r = Rect::from_two_pos(from, to);
    let corners = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
    painter.extend(egui::Shape::dashed_line(&corners, Stroke::new(1.0, t.text), 4.0, 3.0));
}
