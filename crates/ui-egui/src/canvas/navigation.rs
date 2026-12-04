use super::pages::{page_screen_scale, to_screen};
use super::{DocLayout, Pos2, Rect, Ui, WordApp, pos2, vec2};

/// Page index and document coordinates under a screen point.
pub fn page_at(rects: &[Rect], bands: &[(f32, f32)], layout: &DocLayout, scale: f32, p: Pos2) -> Option<(usize, f32, f32)> {
    let i = nearest_page(rects, bands, p)?;
    let r = rects.get(i)?;
    let scale = layout.pages.get(i).map_or(scale, |page| page_screen_scale(*r, page, scale));
    Some((i, (p.x - r.min.x) / scale, (p.y - r.min.y) / scale))
}

/// The page whose visible band is under (or nearest to) a screen point.
/// Bands are offsets from each full page rect; a missing band uses the whole page.
pub fn nearest_page(rects: &[Rect], bands: &[(f32, f32)], p: Pos2) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for (i, r) in rects.iter().enumerate() {
        // Painting cuts the hidden margins to these bands. Measure against the same
        // visible rectangle, while page_at keeps the full origin for document coordinates.
        let r = bands.get(i).map_or(*r, |&(top, bottom)| Rect::from_min_max(pos2(r.min.x, r.min.y + top), pos2(r.max.x, r.min.y + bottom)));
        let d = if r.contains(p) {
            // A centre-distance tie-breaker for overlapping rectangles without bands.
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
pub(super) fn scrollbar_page_tip(app: &mut WordApp, ui: &Ui, scroll: egui::Id, rects: &[Rect], bands: &[(f32, f32)], pages: usize) {
    // egui's scroll bars sense under the scroll area's id with the axis (1: vertical).
    let dragged = ui.ctx().is_being_dragged(scroll.with(1usize));
    app.canvas.scrollbar_page =
        (dragged && !rects.is_empty() && pages > 0).then(|| top_page(rects, bands, app.canvas.scroll_offset.y).min(pages - 1));
    let (Some(page), Some(at)) = (app.canvas.scrollbar_page, ui.ctx().pointer_latest_pos()) else { return };
    let text = crate::i18n::fmt(tl!("Page {page} of {pages}"), &[("page", &(page + 1).to_string()), ("pages", &pages.to_string())]);
    egui::Area::new(egui::Id::unique("scrollbar_page_tip"))
        .order(egui::Order::Tooltip)
        .interactable(false)
        .pivot(egui::Align2::RIGHT_CENTER)
        .fixed_pos(at - vec2(16.0, 0.0))
        .show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                // Unwrapped: the area keeps last frame's width, too narrow once the number grows (#3341).
                ui.add(egui::Label::new(text).extend());
            });
        });
}

/// The page shown at height `y` (content coordinates), or the first one below it: the page at
/// the top of a window scrolled to `y`. The last page past the end. A page ends where its band
/// (`bands`, the part on screen) does: with Hide White Space the rects overlap in the hidden
/// margins, and the next page's text already shows there.
pub(super) fn top_page(rects: &[Rect], bands: &[(f32, f32)], y: f32) -> usize {
    let bottom = |i: usize, r: &Rect| r.min.y + bands.get(i).map_or(r.height(), |b| b.1);
    rects.iter().enumerate().position(|(i, r)| bottom(i, r) > y).unwrap_or(rects.len().saturating_sub(1))
}

/// The page being looked at (#3880): the page of `caret` (page, top, bottom in content
/// coordinates) while any of it is inside the window (`top` .. `top + height`), else the page at
/// the window's top ([`top_page`]). A page whose shown part at the top is no more than the gap to
/// the page below it (the next row down) does not count: Go To leaves the pages' margin above a
/// page, which is more than that gap, so a sliver of the page above still shows (#7149).
pub(super) fn viewed_page(caret: Option<(usize, f32, f32)>, rects: &[Rect], bands: &[(f32, f32)], top: f32, height: f32) -> usize {
    match caret {
        Some((page, from, to)) if on_screen(from, to, top, height) => page,
        _ => (0..rects.len()).position(|i| shown_end(rects, bands, i) > top + gap_below(rects, bands, i)).unwrap_or(rects.len().saturating_sub(1)),
    }
}

/// The top of page `i`'s shown band in content coordinates (the whole page without a band).
fn shown_start(rects: &[Rect], bands: &[(f32, f32)], i: usize) -> f32 {
    rects.get(i).map_or(0.0, |r| r.min.y + bands.get(i).map_or(0.0, |b| b.0))
}

/// The bottom of page `i`'s shown band in content coordinates (the whole page without a band).
fn shown_end(rects: &[Rect], bands: &[(f32, f32)], i: usize) -> f32 {
    rects.get(i).map_or(0.0, |r| r.min.y + bands.get(i).map_or(r.height(), |b| b.1))
}

/// The gap between page `i`'s row and the row below it: from the bottom of the row (the tallest
/// page between `i` and the page below, as pages of different heights share a row) to the top of
/// the next row (its highest page: shorter pages may sit lower). The page below is the first later
/// page whose shown part starts at or below `i`'s end, whatever the column (an incomplete last
/// row, a Two Up cover) and with Hide White Space (a seam). 0 without a page below.
fn gap_below(rects: &[Rect], bands: &[(f32, f32)], i: usize) -> f32 {
    let end = shown_end(rects, bands, i);
    let Some(j) = ((i + 1)..rects.len()).find(|&j| shown_start(rects, bands, j) >= end) else { return 0.0 };
    let row_end = (i..j).map(|k| shown_end(rects, bands, k)).fold(end, f32::max);
    // The next row: the pages from `j` on that share its height on screen.
    let (row_top, row_bottom) = (shown_start(rects, bands, j), shown_end(rects, bands, j));
    let next_top = (j..rects.len())
        .take_while(|&k| shown_start(rects, bands, k) < row_bottom && shown_end(rects, bands, k) > row_top)
        .map(|k| shown_start(rects, bands, k))
        .fold(row_top, f32::min);
    (next_top - row_end).max(0.0)
}

/// Whether any of `from` .. `to` (content coordinates) is inside the window `top` .. `top + height`:
/// the "caret on screen" test of [`viewed_page`] and Use smart cursoring.
pub(super) fn on_screen(from: f32, to: f32, top: f32, height: f32) -> bool {
    to >= top && from <= top + height
}

/// Convert a page position (points) to screen coordinates (for agents and tests).
pub fn page_to_screen(app: &mut WordApp, page: usize, x: f32, y: f32) -> Option<Pos2> {
    let r = app.canvas.page_rects.get(page)?;
    let layout = app.session.layout();
    let scale = layout.pages.get(page).map_or(app.canvas.scale, |page_data| page_screen_scale(*r, page_data, app.canvas.scale));
    Some(to_screen(pos2(0.0, 0.0), *r, scale, x, y))
}

/// The window's top edge (`bottom` false) or bottom edge as a page and a height on it (points),
/// for Top of Window / Bottom of Window. An edge in the gap between pages is the top of the next
/// page (the bottom of the previous one for `bottom`).
pub fn window_edge(app: &mut WordApp, bottom: bool) -> Option<(usize, f32)> {
    let view = app.canvas.viewport?;
    let edge = if bottom { view.max.y } else { view.min.y };
    let layout = app.session.layout();
    let rects = &app.canvas.page_rects;
    let scale = app.canvas.scale;
    let on = |i: usize, r: &Rect| {
        let page = layout.pages.get(i)?;
        let s = page_screen_scale(*r, page, scale);
        (s > 0.0).then(|| ((edge - r.min.y) / s).clamp(0.0, page.h))
    };
    if bottom {
        rects.iter().enumerate().rev().find(|(_, r)| r.min.y < edge).and_then(|(i, r)| Some((i, on(i, r)?)))
    } else {
        rects.iter().enumerate().find(|(_, r)| r.max.y > edge).and_then(|(i, r)| Some((i, on(i, r)?)))
    }
}
