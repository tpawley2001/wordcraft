use wordcraft_layout::display::FieldShading;

use super::{DocLayout, Hash, Hasher, Page, Placed, Pos, Pos2, Rect, StoryRef, TextureHandle, WordApp, json, pos2};

/// Fingerprint of everything outside the layout that changes how pages render: the view's
/// marks, bookmarks and markup, dark mode, the page colour and watermark, header/body dimming, the media,
/// and (while a drag lasts) the object left out of the page.
/// Taken once per frame.
pub(super) fn view_key(app: &WordApp, dim_body: bool, hidden: Option<&Pos>, hinted: bool) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    // A page drawn unhinted mid-zoom must not pass for the hinted page (see [`hint_pages`]).
    hinted.hash(&mut h);
    // A page drawn under the system's earlier text settings, or the user's earlier smoothing choice, must not pass
    // for one drawn under these.
    (crate::screen_text::current().key(), app.session.prefs.text_smoothing).hash(&mut h);
    let v = &app.session.view;
    (v.marks, app.session.prefs.marks, v.markup_mode(), v.dark_mode, wordcraft_render::DARK_PAPER, v.hide_ink, v.draw.replay).hash(&mut h);
    (v.read_mode, v.read_page_color, app.session.prefs.paper_color).hash(&mut h);
    (app.ui.picture_placeholders, app.session.doc.settings.do_not_shade_form_data).hash(&mut h);
    (app.ui.show_highlight, app.ui.show_drawings, app.ui.show_backgrounds).hash(&mut h);
    (field_shading(app), selected_fields(app)).hash(&mut h);
    app.session.prefs.markup.hash(&mut h);
    app.session.prefs.show_bookmarks.hash(&mut h);
    (dim_body, v.show_document_text).hash(&mut h);
    let s = &app.session.doc.settings;
    format!("{:?}{:?}{:?}{:?}{:?}", s.page_color, s.page_picture, s.page_gradient, s.page_pattern, s.watermark).hash(&mut h);
    app.session.doc.media.len().hash(&mut h);
    // A page drawn without a dragged object must not pass for the page with it: the drag starts
    // and ends change the key once each, so the page is rendered again then and only then.
    hidden.hash(&mut h);
    // A turned text box is drawn straight while it is edited: redrawn when editing starts or stops.
    app.canvas.straight_box.hash(&mut h);
    h.finish()
}

/// Fingerprint of a page's laid-out content. A layout never changes once made, so this is
/// taken once per page and layout ([`PageKeys`]), not every frame.
pub(super) fn page_content_key(page: &Page) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (page.w.to_bits(), page.h.to_bits()).hash(&mut h);
    // A comment range from an earlier page shades this one: its paragraphs can be unchanged.
    page.comment_carry.hash(&mut h);
    for list in [&page.items, &page.header, &page.footer] {
        list.len().hash(&mut h);
        for it in list.iter() {
            match it {
                Placed::Lines { para, l0, l1, x, y, turn, .. } => {
                    (std::sync::Arc::as_ptr(para) as usize, l0, l1, x.to_bits(), y.to_bits(), turn).hash(&mut h);
                }
                Placed::Fill { rect, color } => format!("{rect:?}{color:?}").hash(&mut h),
                Placed::Rule { x0, y0, x1, y1, border } => format!("{x0}{y0}{x1}{y1}{border:?}").hash(&mut h),
                Placed::Image { rect, media, crop, spin, fx, .. } => format!("{rect:?}{media}{crop:?}{spin:?}{fx:?}").hash(&mut h),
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
    pub(super) layout: Option<std::sync::Arc<DocLayout>>,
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

/// What page `i` shows, whatever its size: its content and the view (`view_key` with the
/// hinting fixed). A raster that showed this may be stretched to stand in for the page.
pub(super) fn page_shows(app: &mut WordApp, layout: &std::sync::Arc<DocLayout>, i: usize, view: u64) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (view, app.canvas.page_keys.content(layout, i)).hash(&mut h);
    h.finish()
}

/// The texture cache key of page `i`: its content, the view, and the raster scale.
pub(super) fn page_key(app: &mut WordApp, layout: &std::sync::Arc<DocLayout>, i: usize, view: u64, scale_px: f32) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (view, scale_px.to_bits(), app.canvas.page_keys.content(layout, i)).hash(&mut h);
    h.finish()
}

/// Page `i` of `layout` drawn `width` points wide, for the Navigation pane's Pages tab, from a
/// cache of its own: the page's texture is kept only near the view, at the page's zoom. A
/// thumbnail out of date (an edit, a change of view) shows until `budget` lets it be drawn again,
/// one page off the budget each, so typing in a long document waits for no thumbnails.
pub(crate) fn page_thumbnail(
    app: &mut WordApp,
    ctx: &egui::Context,
    layout: &std::sync::Arc<DocLayout>,
    i: usize,
    width: f32,
    budget: &mut usize,
) -> Option<TextureHandle> {
    let page = layout.pages.get(i)?;
    // Thumbnails aren't tiled as the page is: one texture holds the whole page.
    let max_side = ctx.input(|i| i.max_texture_side).min(wordcraft_render::MAX_SIDE as usize).max(1) as f32;
    let scale_px = thumbnail_scale(width * ctx.pixels_per_point(), page.w, page.h, max_side);
    let view = view_key(app, false, None, true);
    let key = page_key(app, layout, i, view, scale_px);
    let fresh = app.canvas.thumbnails.get(&i).is_some_and(|(k, _)| *k == key);
    if !fresh && *budget > 0 {
        *budget -= 1;
        let img = wordcraft_render::render_page(&app.session.doc, page, scale_px, &page_render_options(app, false));
        let ci = page_image(&img);
        match app.canvas.thumbnails.get_mut(&i) {
            Some((k, tex)) => {
                tex.set(ci, egui::TextureOptions::LINEAR);
                *k = key;
            }
            None => {
                let tex = ctx.load_texture(format!("thumbnail{i}"), ci, egui::TextureOptions::LINEAR);
                app.canvas.thumbnails.insert(i, (key, tex));
            }
        }
    }
    app.canvas.thumbnails.get(&i).map(|(_, tex)| tex.clone())
}

/// The raster scale of a thumbnail `width_px` pixels wide of a `page_w` × `page_h` point page,
/// at most one pixel a point. A very tall Web or Draft page is drawn smaller still, so the whole
/// page fits within `max_side` pixels: the backend's largest texture, at most
/// [`wordcraft_render::MAX_SIDE`] (the renderer would cut it off there).
pub(super) fn thumbnail_scale(width_px: f32, page_w: f32, page_h: f32, max_side: f32) -> f32 {
    // A pixel short of the largest side: the renderer rounds the raster's sides up.
    let side = (max_side - 1.0).max(1.0);
    let (w, h) = (page_w.max(1.0), page_h.clamp(1.0, 1e6));
    let scale = (width_px / w).clamp(0.02, 1.0);
    if scale.is_finite() { scale.min(side / w).min(side / h) } else { 0.02 }
}

/// The Pages tab drew this frame: keep the thumbnails of the pages in `keep` (those near the
/// pane's view) and drop the rest. Once a frame passes without it, the canvas drops them all.
pub(crate) fn keep_thumbnails(app: &mut WordApp, keep: std::ops::Range<usize>) {
    app.canvas.thumbnails_shown = true;
    app.canvas.thumbnails.retain(|i, _| keep.contains(i));
}

pub(super) fn to_screen(origin: Pos2, page_rect: Rect, scale: f32, x: f32, y: f32) -> Pos2 {
    pos2(origin.x + page_rect.min.x + x * scale, origin.y + page_rect.min.y + y * scale)
}

/// A page raster as an egui image. Both hold premultiplied RGBA8, so the pixels go across as they
/// are: un-premultiplying them for egui to premultiply again gave the same image for two more
/// passes over every pixel of the page, on each keystroke.
pub(super) fn page_image(img: &wordcraft_render::Rendered) -> egui::ColorImage {
    egui::ColorImage::from_rgba_premultiplied([img.width as usize, img.height as usize], &img.pixels)
}

/// Place a raster at a physical-pixel-aligned origin and its exact device-pixel size.
pub(super) fn texel_aligned_rect(layout: Rect, texture_px: egui::Vec2, ppp: f32) -> Rect {
    let snap = |v: f32| (v * ppp).round() / ppp;
    Rect::from_min_size(pos2(snap(layout.min.x), snap(layout.min.y)), texture_px / ppp)
}

/// Tile indices intersecting the view, in a fixed grid of raster pixels. The grid follows the
/// document, not the viewport, so scrolling never changes tile contents or their cache keys.
pub(super) fn visible_tiles(page_rect: Rect, clip: Rect, screen_scale: f32, raster_scale: f32, tile_height_px: usize) -> std::ops::Range<usize> {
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
pub(super) const DRAWING_GRID_MIN_PX: f32 = 4.0;

/// Most grid lines drawn each way on one page (page sizes come from files).
pub(super) const DRAWING_GRID_MAX_LINES: usize = 2000;

/// How far each crop mark runs into the margin, in points (WordCraft's choice), unless the page
/// edge is nearer.
pub(super) const CROP_MARK_LEN: f32 = 18.0;

/// File › Options › Advanced › Show crop marks: the eight short lines at the corners of the
/// page's text area, in document points, each from a corner out into the margins. Screen only.
/// A mark with no margin to run into is left out.
pub(super) fn crop_marks(body: wordcraft_geom::Rect, page_w: f32, page_h: f32) -> Vec<[(f32, f32); 2]> {
    let (l, t, r, b) = (body.x, body.y, body.right(), body.bottom());
    if ![l, t, r, b, page_w, page_h].iter().all(|v| v.is_finite()) {
        return Vec::new();
    }
    // Room from the body's edges to the page's: left, up, right, down.
    let room = |d: f32| d.clamp(0.0, CROP_MARK_LEN);
    let (left, up, right, down) = (room(l), room(t), room(page_w - r), room(page_h - b));
    let mut out = Vec::with_capacity(8);
    for (x, y, across, down_by) in [(l, t, -left, -up), (r, t, right, -up), (l, b, -left, down), (r, b, right, down)] {
        if across != 0.0 {
            out.push([(x, y), (x + across, y)]);
        }
        if down_by != 0.0 {
            out.push([(x, y), (x, y + down_by)]);
        }
    }
    out
}

/// File › Options › Advanced › Show text boundaries: the page's text area, or one rectangle per
/// column when its section has several. `columns` are the section's
/// ([`wordcraft_doc::SectionProps::column_boxes`]): x from the text area's left edge and width, as
/// layout places the columns. Screen only.
pub(super) fn text_boundaries(page: &Page, columns: &[(f32, f32)]) -> Vec<wordcraft_geom::Rect> {
    let body = page.body;
    if columns.len() <= 1 {
        return vec![body];
    }
    columns.iter().map(|&(x, w)| wordcraft_geom::Rect::new(body.x + x, body.y, w, body.h)).collect()
}

/// The View › Gridlines drawing grid over a page's text area, in document points: the x of each
/// vertical line and the y of each horizontal line, starting at the margins and `step` (across,
/// down) apart, never outside the margins. Drawn on screen only — never printed or exported.
pub(super) fn drawing_grid(body: wordcraft_geom::Rect, step: (f32, f32)) -> (Vec<f32>, Vec<f32>) {
    let axis = |start: f32, len: f32, step: f32| -> Vec<f32> {
        if !(step.is_finite() && step > 0.0 && start.is_finite() && len.is_finite() && len >= 0.0) {
            return Vec::new();
        }
        let end = start + len + 0.01;
        (0..DRAWING_GRID_MAX_LINES).map(|k| start + k as f32 * step).take_while(|p| *p <= end).collect()
    };
    (axis(body.x, body.w, step.0), axis(body.y, body.h, step.1))
}

/// The drawing grid's lines across and down a page, in page points: vertical lines every
/// `step.0` from `origin.0` and horizontal ones every `step.1` from `origin.1`, kept inside
/// `body`. A step of 0 draws none of that direction.
pub(super) fn drawing_grid_from(origin: (f32, f32), body: wordcraft_geom::Rect, step: (f32, f32)) -> (Vec<f32>, Vec<f32>) {
    let axis = |start: f32, step: f32, lo: f32, hi: f32| -> Vec<f32> {
        if !(step.is_finite() && step > 0.0 && start.is_finite() && lo.is_finite() && hi.is_finite() && hi >= lo) {
            return Vec::new();
        }
        let first = start + ((lo - start) / step).ceil() * step;
        if !first.is_finite() {
            return Vec::new();
        }
        (0..DRAWING_GRID_MAX_LINES).map(|k| first + k as f32 * step).take_while(|p| p.is_finite() && *p <= hi + 0.01).collect()
    };
    (axis(origin.0, step.0, body.x, body.right()), axis(origin.1, step.1, body.y, body.bottom()))
}

/// Global View Gridlines outlines every table (#1628). While editing a header/footer, also
/// outline that story's cells (#2197), without adding printable borders or changing the view flag.
pub(super) fn gridline_cells(page: &Page, all: bool, editing: Option<StoryRef>) -> impl Iterator<Item = wordcraft_geom::Rect> + '_ {
    // Automatic header/footer guides need not scan a potentially large body placement list.
    let body = if all { page.items.as_slice() } else { &[] };
    body.iter().chain(&page.header).chain(&page.footer).filter_map(move |it| match it {
        Placed::Cell { rect, covered: false, story, .. } if all || Some(*story) == editing => Some(*rect),
        _ => None,
    })
}

/// The table gridline segments to draw on a page, in document points: the edges of the
/// [`gridline_cells`], each shared edge once, minus the parts a printed border already draws. Word shows gridlines only
/// where a cell has no border; drawn over a border, the thin blue guide tinted every bordered
/// table blue and made its lines look uneven when zoomed out (#5967).
pub(super) fn gridline_segments(page: &Page, all: bool, editing: Option<StoryRef>) -> Vec<(wordcraft_geom::Point, wordcraft_geom::Point)> {
    use wordcraft_geom::Point;
    // A rule this close to a cell edge (points) is drawn on it.
    const ON_EDGE: f32 = 0.25;
    // Rules by the line they run along (horizontal or not, coordinate in quarter points), so
    // each cell edge looks only at the rules on its own line. Body rules cannot cover header or
    // footer cells, so they are left out when only those are outlined, as in `gridline_cells`.
    let key = |c: f32| (c * 4.0).round() as i64;
    let body = if all { page.items.as_slice() } else { &[] };
    let mut rules: std::collections::HashMap<(bool, i64), Vec<(f32, f32, f32)>> = std::collections::HashMap::new();
    for it in body.iter().chain(&page.header).chain(&page.footer) {
        let Placed::Rule { x0, y0, x1, y1, border } = it else { continue };
        if !border.is_visible() {
            continue;
        }
        let (horizontal, c0, c1, s0, s1) = if (y0 - y1).abs() <= ON_EDGE { (true, *y0, *y1, *x0, *x1) } else { (false, *x0, *x1, *y0, *y1) };
        if (c0 - c1).abs() <= ON_EDGE && c0.is_finite() {
            rules.entry((horizontal, key(c0))).or_default().push((c0, s0.min(s1), s0.max(s1)));
        }
    }
    // The rules covering the line at `at`, sorted and merged into disjoint spans. Cells share their
    // edges, so each distinct line is sorted once (not once per cell edge) and every edge then
    // binary-searches its start.
    let mut merged: std::collections::HashMap<(bool, u32), Vec<(f32, f32)>> = std::collections::HashMap::new();
    // The parts of [a, b] along a line at `at` that no rule on the same line covers; `horizontal`
    // picks rules running along x at y = `at`, otherwise along y at x = `at`.
    let mut uncovered = |horizontal: bool, at: f32, a: f32, b: f32| -> Vec<(f32, f32)> {
        let covers = merged.entry((horizontal, at.to_bits())).or_insert_with(|| {
            let k = key(at);
            let mut covers: Vec<(f32, f32)> = (k - 1..=k + 1)
                .filter_map(|k| rules.get(&(horizontal, k)))
                .flatten()
                .filter(|(c, _, _)| (c - at).abs() <= ON_EDGE)
                .map(|&(_, s0, s1)| (s0, s1))
                .collect();
            covers.sort_by(|p, q| p.0.total_cmp(&q.0));
            let mut spans: Vec<(f32, f32)> = Vec::with_capacity(covers.len());
            for (c0, c1) in covers {
                match spans.last_mut() {
                    Some(last) if c0 <= last.1 + ON_EDGE => last.1 = last.1.max(c1),
                    _ => spans.push((c0, c1)),
                }
            }
            spans
        });
        let mut out = Vec::new();
        let mut from = a;
        for &(c0, c1) in &covers[covers.partition_point(|s| s.1 < a)..] {
            if c0 > from + ON_EDGE {
                out.push((from, c0.min(b)));
            }
            from = from.max(c1);
            if from >= b {
                break;
            }
        }
        if from + ON_EDGE < b {
            out.push((from, b));
        }
        out
    };
    // Neighbouring cells share an edge: gather every edge by the line it runs along and merge the
    // spans on each line, so a shared edge is one gridline, not one per cell (#3432).
    let cells: Vec<wordcraft_geom::Rect> = gridline_cells(page, all, editing).collect();
    let mut segs = Vec::new();
    for horizontal in [true, false] {
        // (line coordinate, start, end) of each cell edge in this direction.
        let mut edges: Vec<(f32, f32, f32)> = Vec::with_capacity(cells.len() * 2);
        for r in &cells {
            let (l, t, rt, bt) = (r.x, r.y, r.x + r.w, r.y + r.h);
            if horizontal {
                edges.extend([(t, l, rt), (bt, l, rt)]);
            } else {
                edges.extend([(l, t, bt), (rt, t, bt)]);
            }
        }
        edges.sort_by(|p, q| p.0.total_cmp(&q.0).then(p.1.total_cmp(&q.1)));
        let mut rest = edges.as_slice();
        while let Some(&(at, _, _)) = rest.first() {
            let n = rest.iter().take_while(|e| (e.0 - at).abs() <= ON_EDGE).count().max(1);
            let (line, tail) = rest.split_at(n.min(rest.len()));
            rest = tail;
            let mut spans: Vec<(f32, f32)> = line.iter().map(|&(_, a, b)| (a.min(b), a.max(b))).collect();
            spans.sort_by(|p, q| p.0.total_cmp(&q.0));
            let mut joined: Vec<(f32, f32)> = Vec::with_capacity(spans.len());
            for (a, b) in spans {
                match joined.last_mut() {
                    Some(last) if a <= last.1 + ON_EDGE => last.1 = last.1.max(b),
                    _ => joined.push((a, b)),
                }
            }
            for (a, b) in joined {
                segs.extend(
                    uncovered(horizontal, at, a, b)
                        .into_iter()
                        .map(|(s0, s1)| if horizontal { (Point::new(s0, at), Point::new(s1, at)) } else { (Point::new(at, s0), Point::new(at, s1)) }),
                );
            }
        }
    }
    segs
}

/// The drawing grid's spacing in points at a screen scale: the document's spacing (`w:drawingGrid*Spacing`;
/// ECMA-376's 1/8 inch when it doesn't say), doubled until the lines are at least
/// [`DRAWING_GRID_MIN_PX`] apart on screen.
pub(super) fn drawing_grid_step(spacing: f32, scale: f32) -> f32 {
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

/// Draw the document canvas in the space `ui` has left, one frame: the pages, caret, selection
/// and rulers, with the mouse editing and the pointer shape over them.
/// The layout the page shows: the document's own, or with the table Insert › Table's grid is
/// hovering over (#3931). The preview is laid out on a copy, so the document and its undo history
/// change only when a square is clicked.
pub(super) fn shown_layout(app: &mut WordApp) -> std::sync::Arc<DocLayout> {
    let table = app.canvas.table_preview.take().map(|(rows, cols)| ("insert.table".to_string(), json!({"rows": rows, "cols": cols})));
    let command = app.canvas.command_preview.take();
    app.canvas.command_previewed = command.clone().filter(|_| table.is_none());
    let Some((id, params)) = table.or(command) else {
        app.canvas.table_preview_layout = None;
        return app.session.layout();
    };
    // The caret can move, or the view change, with the grid still hovered: the table then goes
    // somewhere else, or the page is laid out to another width.
    let key = ((id.clone(), params.clone(), app.session.document_id(), app.session.rev(), app.session.sel.clone()), app.session.layout());
    if let Some((k, _, _, l)) = &app.canvas.table_preview_layout
        && k.0 == key.0
        && std::sync::Arc::ptr_eq(&k.1, &key.1)
    {
        return l.clone();
    }
    match app.session.preview_layout(&id, &params) {
        Some((doc, sel, l)) => {
            app.canvas.table_preview_layout = Some((key, doc, sel, l.clone()));
            l
        }
        None => {
            app.canvas.table_preview_layout = None;
            app.session.layout()
        }
    }
}

/// The document the pages of [`shown_layout`] are drawn from: the previewed copy while the page
/// shows Insert › Table's preview, whose paragraph paths are the layout's (#3931).
pub(crate) fn page_doc(app: &WordApp) -> &wordcraft_doc::Document {
    app.canvas.table_preview_layout.as_ref().map_or(&app.session.doc, |(_, doc, _, _)| doc)
}

/// The previewed copy's selection while the page shows Insert › Table's preview: the caret and
/// selection are drawn from it, as the document's own name other places in the preview's layout.
pub(crate) fn preview_sel(app: &WordApp) -> Option<&wordcraft_engine::Selection> {
    app.canvas.table_preview_layout.as_ref().map(|(_, _, sel, _)| sel)
}

/// Whether the pages are drawn dark: View › Switch Modes, or in Read Mode the Page color's
/// Inverse (Switch Modes is ignored there). Drawing over the pages (ink, drag previews) follows it.
pub(crate) fn dark_page(app: &WordApp) -> bool {
    use wordcraft_engine::cmd::view::ReadPageColor;
    let v = &app.session.view;
    if v.immersive {
        v.immersive_page_color == "inverse"
    } else if v.read_mode {
        v.read_page_color == ReadPageColor::Inverse
    } else {
        v.dark_mode
    }
}

/// The paper Immersive Reader's Page Color draws: `none` is the screen tint `none_paper`, Sepia
/// Read Mode's sepia, Inverse white (drawn inverted, as Read Mode's Inverse is), `#RRGGBB` that
/// colour. Anything else is the screen tint.
pub(crate) fn immersive_paper(color: &str, none_paper: wordcraft_doc::props::Rgb) -> wordcraft_doc::props::Rgb {
    use wordcraft_doc::props::Rgb;
    match color {
        "sepia" => wordcraft_render::SEPIA_PAPER,
        "inverse" => Rgb::WHITE,
        _ => {
            let hex = color.strip_prefix('#').filter(|h| h.len() == 6 && h.is_ascii());
            let byte = |i: usize| hex.and_then(|h| h.get(i..i + 2)).and_then(|b| u8::from_str_radix(b, 16).ok());
            match (byte(0), byte(2), byte(4)) {
                (Some(r), Some(g), Some(b)) => Rgb(r, g, b),
                _ => none_paper,
            }
        }
    }
}

/// Render options for this view's page rasters: marks, bookmarks, markup, dark page,
/// header/body dimming.
pub(super) fn page_render_options(app: &WordApp, dim_body: bool) -> wordcraft_render::RenderOptions {
    let mut opts = screen_render_options();
    // Pages, and only pages, follow the system's own text settings once they are known ([`crate::screen_text`]);
    // `view_key` has them, so a change redraws the pages.
    crate::screen_text::current().apply(&mut opts);
    opts.display.marks = app.session.view.marks;
    opts.display.always = app.session.prefs.marks;
    opts.display.bookmarks = app.session.prefs.show_bookmarks;
    opts.display.placeholders = true;
    // Display for Review: All Markup marks the changes; Simple Markup draws bars beside them;
    // Original shows the deleted text plain.
    let mode = app.session.view.markup_mode();
    opts.display.markup = mode == wordcraft_engine::Markup::All;
    opts.display.simple_markup = mode == wordcraft_engine::Markup::Simple;
    opts.display.original = mode == wordcraft_engine::Markup::Original;
    // Ink Replay draws the ink itself, stroke by stroke, over pages without it.
    opts.display.hide_ink = app.session.view.hide_ink || app.session.view.draw.replay;
    opts.display.revisions = app.session.prefs.markup.clone();
    opts.dark = dark_page(app);
    opts.dark_paper = wordcraft_render::DARK_PAPER;
    // A screen tint (View › Paper color) paints the page, unless the page is drawn dark.
    if !opts.dark {
        opts.paper = app.session.prefs.paper_color.color();
    }
    // In Read Mode the Page color sets the paper: Sepia and Inverse as before, None the
    // selected screen tint (white without one).
    if app.session.view.read_mode {
        use wordcraft_engine::cmd::view::ReadPageColor;
        opts.read_paper = Some(match app.session.view.read_page_color {
            ReadPageColor::None => app.session.prefs.paper_color.color(),
            ReadPageColor::Sepia => wordcraft_render::SEPIA_PAPER,
            ReadPageColor::Inverse => wordcraft_doc::props::Rgb::WHITE,
        });
    }
    // Immersive Reader's Page Color paints the reading background the same way.
    if app.session.view.immersive {
        opts.read_paper = Some(immersive_paper(&app.session.view.immersive_page_color, app.session.prefs.paper_color.color()));
    }
    // Read Mode shows the pages as they print, with nothing faded (#7634).
    let reading = app.session.view.read_mode;
    opts.display.dim_header = !dim_body && !reading;
    opts.display.dim_body = dim_body && !reading;
    // Header & Footer › Show Document Text off: the body isn't drawn while a header or footer is edited.
    opts.display.hide_body = dim_body && !app.session.view.show_document_text;
    opts.display.picture_placeholders = app.ui.picture_placeholders;
    // The turned text box being edited is drawn straight, on screen only (#6056).
    opts.display.straight_text_box = app.canvas.straight_box;
    // Show highlighter marks and Show drawings and text boxes on screen off: not drawn here.
    opts.display.hide_highlight = !app.ui.show_highlight;
    opts.display.hide_drawings = !app.ui.show_drawings;
    // Show background colors and images in Print Layout view off: the page shows the paper it
    // would without a page color. Read Mode and Immersive Reader keep their own.
    if !app.ui.show_backgrounds && opts.read_paper.is_none() {
        opts.read_paper = Some(app.session.prefs.paper_color.color());
    }
    // Form Field Shading is a screen aid: on here, where the document asks for it, never in print or PDF.
    opts.display.form_field_shading = true;
    // Field shading too: never in print or PDF.
    opts.display.field_shading = field_shading(app);
    if opts.display.field_shading == FieldShading::WhenSelected {
        opts.display.field_shading_selection = Some(app.session.sel.ordered());
    }
    opts
}

/// File › Options › Advanced › Field shading ([`crate::UiState::field_shading`]) for drawing.
pub(super) fn field_shading(app: &WordApp) -> FieldShading {
    match app.ui.field_shading.as_str() {
        "never" => FieldShading::Never,
        "always" => FieldShading::Always,
        _ => FieldShading::WhenSelected,
    }
}

/// With Field shading When selected, the fields the selection shades (their starts), for the
/// page key: a page is drawn again when the caret enters or leaves a field, not at every move.
fn selected_fields(app: &WordApp) -> Vec<Pos> {
    if field_shading(app) != FieldShading::WhenSelected {
        return Vec::new();
    }
    let doc = &app.session.doc;
    let sel = app.session.sel.ordered();
    let (a, b) = &sel;
    let mut out: Vec<Pos> =
        doc.field_ranges(a.story).into_iter().filter(|r| FieldShading::WhenSelected.shades(Some(&sel), &r.start, &r.end)).map(|r| r.start).collect();
    if a != b {
        for path in doc.para_paths_in(a, b) {
            let Some(p) = doc.para(a.story, &path) else { continue };
            for (off, o) in p.objects_with_offsets() {
                let at = Pos::new(a.story, path.clone(), off);
                if matches!(o, wordcraft_doc::InlineObject::Field { .. }) && FieldShading::WhenSelected.shades(Some(&sel), &at, &at) {
                    out.push(at);
                }
            }
        }
    }
    out
}

/// Subpixel (LCD) text for the page rasters of a screen with `ppp` device pixels per point, as File › Options ›
/// General › Screen text smoothing says. "Use system setting" draws it where the system asks for it
/// ([`crate::screen_text`]) and the screen is below two device pixels per point: on a denser screen the stripes are
/// too fine to gain from, and a page has four times the pixels to rasterise three times. "Subpixel (LCD)" draws it
/// on any screen, in the system's stripe order, RGB when it names none (macOS never does).
pub(super) fn lcd_for(
    choice: wordcraft_engine::cmd::view::TextSmoothing,
    asked: Option<crate::screen_text::SubpixelOrder>,
    stripes: Option<crate::screen_text::SubpixelOrder>,
    ppp: f32,
) -> Option<wordcraft_render::LcdOrder> {
    use crate::screen_text::SubpixelOrder;
    use wordcraft_engine::cmd::view::TextSmoothing;
    use wordcraft_render::LcdOrder;
    let order = |stripes: SubpixelOrder| match stripes {
        SubpixelOrder::Rgb => LcdOrder::Rgb,
        SubpixelOrder::Bgr => LcdOrder::Bgr,
    };
    match choice {
        TextSmoothing::Grayscale => None,
        // The user's own choice, in the order of their screen even where the system has smoothing off (a BGR panel
        // with ClearType off must not get RGB edges).
        TextSmoothing::Subpixel => Some(asked.or(stripes).map(order).unwrap_or(LcdOrder::Rgb)),
        // Written so a density that isn't a number is greyscale too.
        TextSmoothing::System => asked.map(order).filter(|_| ppp < 2.0),
    }
}

/// Subpixel text for this frame's page rasters: [`lcd_for`] with the user's choice and what the system says, on a
/// screen of `ppp` device pixels per point. None while a pointer zoom moves (`zooming`): its rasters are stretched
/// to in-between sizes, and a stretched raster's colour edges miss their stripes. A page raster takes it only where
/// it is drawn at the screen's own scale, one raster pixel per device pixel ([`own_scale`]).
pub(super) fn frame_lcd(app: &WordApp, ppp: f32, zooming: bool) -> Option<wordcraft_render::LcdOrder> {
    let text = crate::screen_text::current();
    lcd_for(app.session.prefs.text_smoothing, text.subpixel, text.stripes, ppp).filter(|_| !zooming)
}

/// Is a page raster made at `scale_px` pixels per point the screen's own at `screen_px` device pixels per point
/// (the view's scale times the screen's density)? Not where the page was rasterised smaller to fit the largest
/// texture: such a raster is scaled up on its way to the screen.
pub(super) fn own_scale(scale_px: f32, screen_px: f32) -> bool {
    scale_px.is_finite() && screen_px.is_finite() && (scale_px - screen_px).abs() <= 0.0001_f32.max(screen_px.abs() * 0.0001)
}

/// Render options for rasters shown on screen other than the pages themselves (style and font previews, a dragged
/// object), so their text looks as it does in the platform's other apps (exports never change): on macOS it is
/// darkened the way the system draws it; on Linux and the BSDs it is hinted lightly, as FreeType's `hintslight`
/// draws it there (not darkened: hinted text already has FreeType's weight, and darkening made it look semi-bold).
/// Baselines sit on whole device pixels (hinting does that; unhinted text is moved there). These are fixed per
/// platform: such rasters are cached without the system's text settings in their keys, so they must not follow
/// them. Pages do ([`page_render_options`]).
pub(crate) fn screen_render_options() -> wordcraft_render::RenderOptions {
    let mut opts = wordcraft_render::RenderOptions { baseline_snap: true, ..Default::default() };
    crate::screen_text::ScreenText::PLATFORM.apply(&mut opts);
    opts
}

/// Render options for the template thumbnails of File › New: the platform's text, as [`screen_render_options`],
/// without the baseline snapping. A thumbnail is a page shrunk to a tile, drawn as it was before pages were
/// sharpened.
pub(crate) fn thumbnail_render_options() -> wordcraft_render::RenderOptions {
    let mut opts = wordcraft_render::RenderOptions::default();
    crate::screen_text::ScreenText::PLATFORM.apply(&mut opts);
    opts
}
