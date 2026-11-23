//! Review › Compare › Show Source Documents: beside a compared or combined document, the two
//! documents it compared, read-only, in a column on the right (Original above, Revised below), as
//! in Word. Each pane follows the compared document's scrolling and can be scrolled on its own with
//! the mouse wheel until the compared document scrolls again.

use std::collections::HashMap;
use std::sync::Arc;

use egui::{Rect, Sense, Ui, pos2, vec2};

use crate::WordApp;
use crate::theme::Tokens;

/// The share of the document area's width the source column takes.
const COLUMN_SHARE: f32 = 0.3;
/// The space between pages in a pane, in points.
const PAGE_GAP: f32 = 8.0;
/// Pages rendered per pane and frame at most: the rest come on the next frames.
const RENDERS_PER_FRAME: usize = 1;

/// One pane's state across frames.
#[derive(Clone, Default)]
struct PaneState {
    /// Where the compared document was last frame (page index + fraction down it).
    followed: f32,
    /// How far the pane was scrolled by itself since, in pages.
    own: f32,
}

/// The column's state: page textures and each pane's scrolling.
#[derive(Clone, Default)]
struct Column {
    /// Which comparison the textures belong to (the original source's address).
    sources: usize,
    textures: HashMap<(&'static str, usize, u32), egui::TextureHandle>,
    panes: [PaneState; 2],
}

/// The rect the document itself keeps in `area`, after the source column took its share; `area`
/// whole when no sources show.
pub fn document_rect(app: &WordApp, area: Rect) -> Rect {
    if shown(app).is_empty() {
        return area;
    }
    let mut r = area;
    r.max.x = area.max.x - column_width(area);
    r
}

fn column_width(area: Rect) -> f32 {
    (area.width() * COLUMN_SHARE).round()
}

/// The sources that show, top to bottom.
fn shown(app: &WordApp) -> Vec<&'static str> {
    let s = &app.session;
    if s.compare_sources.is_none() {
        return Vec::new();
    }
    let show = s.sources_shown;
    let mut v = Vec::new();
    if show.original() {
        v.push("original");
    }
    if show.revised() {
        v.push("revised");
    }
    v
}

/// Where the compared document is scrolled to: the top visible page and how far down it, from the
/// page rects the canvas drew this frame.
fn followed(app: &WordApp, doc_area: Rect) -> f32 {
    let top = doc_area.min.y;
    let rects = &app.canvas.page_rects;
    let Some((i, r)) = rects.iter().enumerate().find(|(_, r)| r.max.y > top) else {
        return rects.len().saturating_sub(1) as f32;
    };
    let frac = if r.height() > 0.0 { ((top - r.min.y) / r.height()).clamp(0.0, 0.999) } else { 0.0 };
    i as f32 + frac
}

/// Draw the source column in `area` (the whole document area) beside the document, which was
/// drawn in [`document_rect`].
pub fn show(app: &mut WordApp, ui: &mut Ui, area: Rect) {
    let which = shown(app);
    if which.is_empty() {
        return;
    }
    let doc_area = document_rect(app, area);
    let col = Rect::from_min_max(pos2(doc_area.max.x, area.min.y), area.max);
    let t = Tokens::get(ui.ctx());
    let painter = ui.painter_at(col);
    painter.rect_filled(col, 0.0, t.panel);
    painter.vline(col.min.x + 0.5, col.y_range(), egui::Stroke::new(1.0, t.border));
    let id = egui::Id::unique("wordcraft_source_panes");
    let mut state: Column = ui.ctx().data_mut(|d| d.get_temp(id)).unwrap_or_default();
    let key = app.session.compare_sources.as_ref().map_or(0, |s| Arc::as_ptr(&s.original) as usize);
    if state.sources != key {
        state = Column { sources: key, ..Default::default() };
    }
    let at = followed(app, doc_area);
    let h = col.height() / which.len() as f32;
    for (n, w) in which.iter().enumerate() {
        let rect = Rect::from_min_size(pos2(col.min.x + 1.0, col.min.y + h * n as f32), vec2(col.width() - 1.0, h));
        let slot = usize::from(*w == "revised");
        pane(app, ui, rect, w, at, &mut state, slot);
    }
    ui.ctx().data_mut(|d| d.insert_temp(id, state));
}

fn pane(app: &WordApp, ui: &mut Ui, rect: Rect, which: &'static str, at: f32, state: &mut Column, slot: usize) {
    let Some(src) = app.session.compare_sources.as_ref() else { return };
    let Some((_, name, pages)) = src.get(which) else { return };
    let t = Tokens::get(ui.ctx());
    let template = if which == "original" { tl!("Original Document ({name})") } else { tl!("Revised Document ({name})") };
    let caption = crate::i18n::fmt(template, &[("name", name)]);
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt(("source_pane", which)).max_rect(rect.shrink(4.0)));
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    child.add(egui::Label::new(egui::RichText::new(caption.clone()).strong().color(t.text)).truncate());
    let body = Rect::from_min_max(pos2(rect.min.x + 4.0, child.min_rect().max.y + 4.0), rect.max - vec2(4.0, 4.0));
    if body.height() < 8.0 || body.width() < 8.0 {
        return;
    }
    // Read-only: the pane takes hovers (for the wheel) and nothing reaches the document.
    let resp = ui.interact(body, egui::Id::unique(("source_pane_body", which)), Sense::hover());
    let last = pages.saturating_sub(1) as f32;
    let followed = at.min(last + 0.999);
    let ps = state.panes.get_mut(slot).map(std::mem::take).unwrap_or_default();
    let mut own = if (ps.followed - followed).abs() > f32::EPSILON { 0.0 } else { ps.own };
    let ppp = ui.ctx().pixels_per_point();
    let scale = ppp.clamp(1.0, 2.0);
    // A page's height in the pane, from the first rendered page's shape (Letter until then).
    let aspect = state.textures.iter().find(|((w, _, _), _)| *w == which).map_or(11.0 / 8.5, |(_, tex)| {
        let [w, h] = tex.size();
        if w > 0 { h as f32 / w as f32 } else { 11.0 / 8.5 }
    });
    let page_w = body.width();
    let page_h = page_w * aspect;
    let step = page_h + PAGE_GAP;
    if resp.hovered() {
        let dy = ui.input(|i| i.smooth_scroll_delta.y);
        if dy != 0.0 && step > 0.0 {
            own -= dy / step;
        }
    }
    let pos = (followed + own).clamp(0.0, last + 0.999);
    own = pos - followed;
    if let Some(p) = state.panes.get_mut(slot) {
        *p = PaneState { followed, own };
    }
    let painter = ui.painter_at(body);
    let first = pos.floor().max(0.0) as usize;
    let mut y = body.min.y - (pos - first as f32) * step;
    let mut renders = 0;
    let mut page = first;
    while y < body.max.y && page < pages {
        let r = Rect::from_min_size(pos2(body.min.x, y), vec2(page_w, page_h));
        painter.rect_filled(r, 0.0, egui::Color32::WHITE);
        painter.rect_stroke(r, 0.0, egui::Stroke::new(1.0, t.border), egui::StrokeKind::Outside);
        let k = (which, page, scale.to_bits());
        if !state.textures.contains_key(&k) && renders < RENDERS_PER_FRAME {
            renders += 1;
            if let Some(tex) = render(app, ui.ctx(), which, page, scale) {
                state.textures.insert(k, tex);
            }
        } else if !state.textures.contains_key(&k) {
            ui.ctx().request_repaint();
        }
        if let Some(tex) = state.textures.get(&k) {
            painter.image(tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), egui::Color32::WHITE);
        }
        y += step;
        page += 1;
    }
    let label = crate::i18n::fmt(tl!("{document}, page {n}"), &[("document", &caption), ("n", &(first + 1).to_string())]);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, false, label.clone()));
}

fn render(app: &WordApp, ctx: &egui::Context, which: &str, page: usize, scale: f32) -> Option<egui::TextureHandle> {
    let png = app.session.source_document_png(which, page, scale).ok()?;
    let img = image::load_from_memory(&png).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let ci = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    Some(ctx.load_texture(format!("source_{which}_{page}"), ci, egui::TextureOptions::LINEAR))
}
