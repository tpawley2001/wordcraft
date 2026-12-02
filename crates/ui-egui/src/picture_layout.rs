//! Layout Options: the button Word shows beside a selected picture, opening the Wrap Text
//! choices (the seven wrapping styles, Move with Text / Fix Position on Page and Set as Default
//! Layout). Every choice runs the same command as the ribbon's Wrap Text menu (`arrange.wrap`,
//! `arrange.moveWithText`), so the picture stays selected and each change is one undo step.

use egui::{CornerRadius, Id, Order, Rect, Sense, Stroke, Vec2, pos2, vec2};
use wordcraft_doc::Pos;
use wordcraft_doc::para::InlineObject;
use wordcraft_layout::DocLayout;

use crate::theme::Tokens;
use crate::{WordApp, icons};

/// The button's side.
const SIZE: f32 = 28.0;
/// Between the picture (and its frame's handles) and the button.
const GAP: f32 = 10.0;

/// The menu's open state, kept for one picture across consecutive frames.
#[derive(Clone, Default)]
struct MenuState {
    picture: Option<(u64, Pos)>,
    frame: u64,
    open: bool,
}

fn state_id() -> Id {
    Id::unique("wc_picture_layout_menu")
}

/// The selected picture and its screen rect (its turned bounds), when the button belongs beside
/// it: not while a dialog, the File page, a menu, Crop or a frame drag has the pointer, and only
/// for a picture of which some part shows in `viewport`.
fn anchor(app: &WordApp, layout: &DocLayout, rects: &[Rect], viewport: Rect) -> Option<(Pos, Rect)> {
    if app.session.view.read_mode
        || app.modal_open()
        || app.ui.backstage
        || app.canvas.context_menu_open
        || app.canvas.crop.is_some()
        || app.canvas.obj_drag.is_some()
        || app.canvas.member_band.is_some()
        || app.ui.keytips != crate::keytips::Phase::Off
        || app.session.cell_range().is_some()
        || wordcraft_engine::cmd::canvas::selected_member(&app.session).is_some()
    {
        return None;
    }
    let (pos, InlineObject::Image { .. }) = crate::objects::selected(app)? else { return None };
    let object = layout.object(&pos, app.session.page_hint)?;
    let page_rect = *rects.get(object.page)?;
    let scale = layout.pages.get(object.page).map_or(app.canvas.scale, |p| crate::canvas::page_screen_scale(page_rect, p, app.canvas.scale));
    let picture = crate::frame::to_screen(page_rect, scale, object.bounds());
    (picture.is_finite() && picture.intersect(viewport).is_positive()).then_some((pos, picture))
}

/// Where the button goes: beside the picture's top right corner, or its top left when there is
/// no room on the right; inside `viewport` either way.
pub(crate) fn place(picture: Rect, viewport: Rect) -> Rect {
    let right = picture.right() + GAP;
    let left = picture.left() - GAP - SIZE;
    let x = if right + SIZE <= viewport.right() {
        right
    } else if left >= viewport.left() {
        left
    } else {
        right
    };
    let x = x.clamp(viewport.left(), (viewport.right() - SIZE).max(viewport.left()));
    let y = picture.top().clamp(viewport.top(), (viewport.bottom() - SIZE).max(viewport.top()));
    Rect::from_min_size(pos2(x, y), vec2(SIZE, SIZE))
}

/// Draws the button beside the selected picture and, while it is open, its menu. `rects` are the
/// pages' screen rects, `viewport` the document area the button stays inside.
pub(crate) fn show(app: &mut WordApp, ctx: &egui::Context, layout: &DocLayout, rects: &[Rect], viewport: Rect) {
    let Some((pos, picture)) = anchor(app, layout, rects, viewport) else {
        ctx.data_mut(|d| d.remove::<MenuState>(state_id()));
        return;
    };
    let mut state = ctx.data(|d| d.get_temp::<MenuState>(state_id())).unwrap_or_default();
    let selected = Some((app.session.document_id(), pos));
    let frame = ctx.cumulative_frame_nr();
    // Another picture, or a canvas hidden for a while (Read Mode, the File page), starts closed.
    if state.picture != selected || frame.saturating_sub(state.frame) > 1 {
        state.open = false;
    }
    state.picture = selected;
    state.frame = frame;
    let button = place(picture, viewport);
    let t = Tokens::get(ctx);
    let label = crate::tl!("Layout Options");
    let enabled = crate::widgets::enabled(app, "arrange.wrap");
    // The Middle layer, as the mini toolbar: above the page, below every menu and tooltip; a
    // click on the button stops there and never reaches the page.
    let area = egui::Area::new(Id::unique("wc_picture_layout")).order(Order::Middle).interactable(true).fixed_pos(button.min);
    area.show(ctx, |ui| {
        let sense = if enabled { Sense::click() } else { Sense::hover() };
        let resp = ui.interact(button, Id::unique("wc_picture_layout_button"), sense);
        let p = ui.painter();
        p.rect_filled(button.translate(Vec2::new(0.0, 1.0)), CornerRadius::same(4), t.page_shadow);
        let fill = if resp.hovered() || state.open { t.hover } else { t.menu };
        p.rect_filled(button, CornerRadius::same(4), fill);
        p.rect_stroke(button, CornerRadius::same(4), Stroke::new(1.0, t.border_strong), egui::StrokeKind::Inside);
        let icon = if enabled { t.icon } else { t.text_disabled };
        icons::paint(p, button.shrink(4.0), "wrapText", icon, t.accent);
        crate::widgets::focus_ring(ui, button, &resp, &t);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
        if resp.clicked() {
            state.open = !state.open;
        }
        let resp = resp.on_hover_text(label);
        egui::Popup::menu(&resp).open_bool(&mut state.open).show(|ui| crate::ribbon::wrap_text_items(ui, app));
    });
    ctx.data_mut(|d| d.insert_temp(state_id(), state));
}

#[cfg(test)]
mod tests;
