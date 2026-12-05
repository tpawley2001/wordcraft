use super::boxes::{Edges, joined};
use super::ctx::Ctx;
use super::headers::header_frame_wraps;
use super::page::{PageBuilder, PageFrame, even_gutter_sect};
use super::placed::Placed;
use super::table_flow::footer_body_wraps;
use super::{
    Anchor, Arc, CharProps, Document, Float, FloatAlign, HashMap, HideDeleted, InlineObject, Level, LineEnd, ParaLayout, Paragraph, Path, Point,
    Rect, Spin, StoryRef, TextDirection, Wrap, WrapText, contour, display, para, textbox,
};

/// Turn a text box's laid-out text about the box's centre when the box (with its group) is
/// turned a quarter turn: 90° runs the text down, 270° up. Other angles leave it upright.
fn turn_box_text(items: &mut [Placed], rect: Rect, spin: Spin) {
    let turn = if (spin.deg - 90.0).abs() < 0.01 {
        TextDirection::Down
    } else if (spin.deg - 270.0).abs() < 0.01 {
        TextDirection::Up
    } else {
        return;
    };
    let (cx, cy) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
    let (ox, oy) = if turn == TextDirection::Down { (cx + cy, cy - cx) } else { (cx - cy, cy + cx) };
    for item in items {
        item.turn(turn, ox, oy);
    }
}

/// Where the upright text of a box with frame `rect`, turned by `spin`, is laid out: a box turned by
/// 45°–135° or 225°–315° shows its frame on its side, so the text runs across the turned bounds
/// (as wide as the frame is tall, about the same centre). Other angles keep the frame.
fn upright_text_rect(rect: Rect, spin: Spin) -> Rect {
    let deg = if spin.deg.is_finite() { spin.deg.rem_euclid(360.0) } else { 0.0 };
    if !((45.0..135.0).contains(&deg) || (225.0..315.0).contains(&deg)) {
        return rect;
    }
    let (cx, cy) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
    Rect::new(cx - rect.h / 2.0, cy - rect.w / 2.0, rect.h, rect.w)
}

/// Which of `p`'s objects (by index) the layout leaves out ([`para::left_out`]): anchored in hidden
/// text unless `show_hidden`, in a tracked deletion with `hide_deleted`, or a hidden drawing
/// (`Float::hidden`, whatever is shown). `table_chr` is the
/// cell's table-style character formatting ([`para::CellText::chr`]), resolved as the paragraph is
/// laid out with (`StyleSheet::resolve_char_in`).
pub(crate) fn left_out_objects(
    doc: &Document,
    p: &Paragraph,
    table_chr: Option<&CharProps>,
    show_hidden: bool,
    hide_deleted: HideDeleted,
) -> impl Fn(usize) -> bool {
    let mut left = Vec::new();
    // No text left out with hidden text shown and markup on (hidden drawings still are, below).
    if (hide_deleted.any() || !show_hidden) && !p.objects.is_empty() {
        let style = p.props.style.as_deref();
        let is_left = |c: &CharProps| {
            let rc = doc.styles.resolve_char_in(style, table_chr, c);
            para::left_out(doc, &rc, show_hidden, hide_deleted)
        };
        // Runs and objects are both in order: one walk finds each object's run (past the last run,
        // the paragraph mark, as `props_of_char` gives), resolving a run's formatting only once.
        let mut runs = p.run_ranges().peekable();
        let mut last: Option<(usize, bool)> = None;
        for off in p.object_offsets() {
            while runs.next_if(|(r, _)| r.end <= off).is_some() {}
            let l = match runs.peek() {
                Some((r, c)) => match last {
                    Some((end, l)) if end == r.end => l,
                    _ => {
                        let l = is_left(c);
                        last = Some((r.end, l));
                        l
                    }
                },
                None => is_left(&p.mark),
            };
            left.push(l);
        }
    }
    // A hidden drawing is left out whatever is shown (Word shows it in no view).
    move |k| left.get(k).copied().unwrap_or(false) || p.objects.get(k).and_then(InlineObject::frame).is_some_and(|(_, _, f)| f.hidden)
}

/// A floating (not inline) picture, chart or shape: its size and placement.
pub(crate) fn floating(o: &InlineObject) -> Option<(f32, f32, &Float)> {
    o.frame().filter(|(_, _, float)| float.wrap != Wrap::Inline)
}

/// The width floating `o`, saved `w` wide, is placed at: a text box that doesn't wrap is as wide as
/// its lines, so it lines up and text wraps around it at that width. A turned box keeps the
/// rectangle it turns about.
pub(crate) fn placed_width(ctx: &mut Ctx, o: &InlineObject, w: f32) -> f32 {
    match o {
        InlineObject::Shape { story: Some(id), float, .. } if float.rot == 0.0 => textbox::no_wrap_width(ctx, *id, w),
        _ => w,
    }
}

/// Before Word 2013 layout (compatibility mode below 15): whether floating object `float` of a
/// paragraph in `story` (`in_cell`: in a table cell) is placed from the page rather than from its
/// cell. Word does so for a body table cell's float with Layout in table cell off
/// ([`Float::outside_cell`]) that is measured from the page or its margins on both axes; from
/// mode 15 it ignores the setting (measured in Word). Header and footer cells go by [`Ctx::pin`].
pub(crate) fn from_page_in_cell(ctx: &Ctx, story: StoryRef, in_cell: bool, float: &Float) -> bool {
    in_cell && story == StoryRef::Body && ctx.doc.settings.compat_mode < 15 && float.outside_cell && super::ctx::page_anchored(float)
}

/// Move the body table cells' floats that are placed from the page ([`from_page_in_cell`]) to
/// where the page puts them, on the page their anchor's row was laid out on. The cell laid them
/// out without room or wrapping, so only they move, with what draws them and their text boxes'
/// text. Done before even pages are mirrored, as `float_rect` measures.
pub(crate) fn place_cell_floats_on_pages(ctx: &Ctx, pages: &mut [crate::Page], sections: &[(usize, &crate::SectionProps)]) {
    if ctx.doc.settings.compat_mode >= 15 {
        return;
    }
    for page in pages {
        let Some((_, sect)) = sections.get(page.section) else { continue };
        let even = even_gutter_sect(ctx.even_gutter, sect, page.number);
        let frame = PageFrame { sect, margin_top: None, origin: (0.0, 0.0), number: page.number, mirror: ctx.mirror }.gutter_moved(even.as_ref());
        // Each object to move: where it is (paragraph and offset), its text boxes' stories, by how much.
        let mut moves: Vec<(Path, usize, Vec<u32>, f32, f32)> = Vec::new();
        for item in &page.items {
            let Placed::Object { rect, story: StoryRef::Body, path, off, text_box, group_boxes, .. } = item else { continue };
            // In a table: a body paragraph's own path is its block alone.
            if path.0.len() < 2 {
                continue;
            }
            let Some(float) = ctx.doc.para(StoryRef::Body, path).and_then(|p| p.object_at(*off)).and_then(floating).map(|(_, _, f)| f) else {
                continue;
            };
            if !from_page_in_cell(ctx, StoryRef::Body, true, float) {
                continue;
            }
            let to = float_rect(Some(frame), (0.0, sect.text_width()), 0.0, rect.w, rect.h, float);
            let (dx, dy) = (to.x - rect.x, to.y - rect.y);
            if !dx.is_finite() || !dy.is_finite() || (dx.abs() < 0.001 && dy.abs() < 0.001) {
                continue;
            }
            let boxes = text_box.iter().copied().chain(group_boxes.iter().map(|(_, id)| *id)).collect();
            moves.push((path.clone(), *off, boxes, dx, dy));
        }
        for (path, off, boxes, dx, dy) in moves {
            let object = wordcraft_doc::Pos { story: StoryRef::Body, path: path.clone(), off };
            for item in &mut page.items {
                if draws_object(item, &object, &boxes) {
                    item.translate(dx, dy);
                }
            }
        }
    }
}

/// Whether `item` draws `object` (or is its area) or shows the text of one of its text boxes `boxes`.
fn draws_object(item: &Placed, object: &wordcraft_doc::Pos, boxes: &[u32]) -> bool {
    let in_box = |story: &StoryRef| matches!(story, StoryRef::Part(id) if boxes.contains(id));
    match item {
        Placed::Object { story, path, off, .. } | Placed::Image { story, path, off, .. } | Placed::Graphic { story, path, off, .. } => {
            (*story == object.story && *path == object.path && *off == object.off) || in_box(story)
        }
        Placed::Shape { object: Some(pos), .. } => pos == object || in_box(&pos.story),
        Placed::Lines { story, .. } | Placed::Cell { story, .. } => in_box(story),
        Placed::Clip { items, .. } => items.iter().any(|it| draws_object(it, object, boxes)),
        _ => false,
    }
}

/// From Word 2013 layout (`compatibilityMode` 15) a body picture that text wraps around,
/// positioned down from a paragraph or line that starts the page's body (`starts_body`), doesn't
/// start above that body's top: one an offset would put higher is held at the top (measured in
/// Word). Before mode 15, under text placed earlier on the page (it may then reach up over that
/// text), and for objects positioned from the margin or page or not wrapped (behind or in front
/// of text), it stays where its offset puts it. Shapes and text boxes are left where they are:
/// editing places them above the body's top from their paragraph (a caption over a picture,
/// ungrouped members), which Word keeps by anchoring them to the page instead.
fn clamp_wrapping_para_float(mut r: Rect, o: &InlineObject, float: &Float, (page_top, starts_body): (f32, bool), compat_mode: u32) -> Rect {
    if starts_body
        && matches!(o, InlineObject::Image { .. })
        && compat_mode >= wordcraft_doc::COMPAT_MODE_CURRENT
        && matches!(float.v_rel, Anchor::Paragraph | Anchor::Line)
        && !matches!(float.wrap, Wrap::Inline | Wrap::BehindText | Wrap::InFrontOfText)
        && r.y < page_top
    {
        r.y = page_top;
    }
    r
}

/// Where a floating object goes, in the coordinates of the box `frame` places on the page.
/// `col` is the column (or cell) left edge and width, `y0` the anchor paragraph's top. Without a
/// frame (table cells, text boxes, notes) positions relative to the page or margins fall back
/// to the box itself.
pub(crate) fn float_rect(frame: Option<PageFrame>, col: (f32, f32), y0: f32, w: f32, h: f32, float: &Float) -> Rect {
    // Thinner than a point stays thin (a 0.25 pt rule, a flat line): Word keeps the size.
    let (w, h) = (wordcraft_geom::finite(w).clamp(0.0, 4000.0), wordcraft_geom::finite(h).clamp(0.0, 4000.0));
    // Each axis: the reference area's start and extent, in page coordinates. Across, as laid out
    // before an even page is mirrored (less the shift it then gets).
    let page_x = |f: &PageFrame| {
        let (s, even) = (f.sect, f.even());
        let (left, right, shift) = f.sides();
        let (start, extent) = match float.h_rel {
            Anchor::Page => (0.0, s.page_w),
            Anchor::Margin => (left, s.text_width()),
            Anchor::LeftMargin => (0.0, left),
            Anchor::RightMargin => (s.page_w - right, right),
            Anchor::InsideMargin if even => (s.page_w - right, right),
            Anchor::OutsideMargin if !even => (s.page_w - right, right),
            Anchor::InsideMargin | Anchor::OutsideMargin => (0.0, left),
            _ => return None,
        };
        Some((start - shift, extent))
    };
    let page_y = |f: &PageFrame| {
        let s = f.sect;
        let top = f.margin_top.unwrap_or(s.margin_top.abs());
        match float.v_rel {
            Anchor::Page => Some((0.0, s.page_h)),
            Anchor::Margin => {
                let mut reference = s.clone();
                reference.margin_top = top;
                Some((top, reference.text_height()))
            }
            Anchor::TopMargin | Anchor::InsideMargin => Some((0.0, s.margin_top.abs())),
            Anchor::BottomMargin | Anchor::OutsideMargin => Some((s.page_h - s.margin_bottom.abs(), s.margin_bottom.abs())),
            _ => None,
        }
    };
    let hx = frame.and_then(|f| page_x(&f).map(|(a, e)| (a - f.origin.0, e))).unwrap_or(col);
    let vy = frame.and_then(|f| page_y(&f).map(|(a, e)| (a - f.origin.1, e))).unwrap_or((y0, 0.0));
    let h_align = PageFrame::h_align(frame.as_ref(), float.h_align);
    let mut x = align_in(hx, float.x, w, h_align);
    if matches!(h_align, Some(FloatAlign::End | FloatAlign::Outside)) && float.spin().deg == 0.0 {
        // Right alignment includes the unrotated object's right effect extent.
        x -= float.effect_extent()[2];
    }
    // Without a frame (a cell) `vy` has no height to align in: the object starts at the anchor
    // line instead of being pushed up by half its height or more.
    let v_align = if frame.is_none() { None } else { float.v_align };
    Rect::new(x, align_in(vy, float.y, h, v_align), w, h)
}

/// Where an object of `size` starts on one axis of `area` (start, extent): at `offset` from the
/// area's start, or aligned in it when `align` is set.
pub(crate) fn align_in((start, extent): (f32, f32), offset: f32, size: f32, align: Option<FloatAlign>) -> f32 {
    match align {
        None => start + if offset.is_finite() { offset.clamp(-31_680.0, 31_680.0) } else { 0.0 },
        Some(FloatAlign::Start | FloatAlign::Inside) => start,
        Some(FloatAlign::Center) => start + (extent - size) / 2.0,
        Some(FloatAlign::End | FloatAlign::Outside) => start + extent - size,
    }
}

/// An area text keeps clear of: its bounds, whether text may only go above and below it, and
/// (Tight and Through wrapping) the outline text follows inside it, the sides text may go on,
/// and what it comes from (a floating table: inclusive line-bottom contact, #3977; Tight and
/// Through wrapping: a narrower gap beside it before Word 2013 layout, #6316).
pub(crate) type WrapArea = (Rect, bool, Option<Arc<contour::Contour>>, WrapText, AreaKind);

/// What a [`WrapArea`] keeps text clear of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AreaKind {
    /// A floating picture, shape, text box or chart wrapped Square or Top and Bottom.
    Object,
    /// A floating object wrapped Tight or Through, with or without an outline.
    Tight,
    /// A floating table.
    Table,
    /// A text frame (`w:framePr`): a wider gap beside it stays empty.
    Frame,
}

/// Wrap areas a page starts with (#2048): by page index, the floating objects (block, object
/// index; a table uses `usize::MAX`) placed above their anchor, with text before it on the page,
/// and their areas. Layout places a float only when it reaches its anchor, so the text above that
/// was laid out without it: the pass is done again with these known from the page's start.
#[derive(Clone, Default)]
pub(crate) struct EarlyFloats {
    /// By page index: (block, object index, wrap area).
    pub(crate) areas: HashMap<usize, Vec<(usize, usize, WrapArea)>>,
    /// Body paragraphs that start a new page: the room a page started with for one of their
    /// floats pushed them off it, so that page is laid out without the float and ends before
    /// them, and they go on the next with it, as in Word ([`merge_early`]).
    pub(crate) breaks: std::collections::HashSet<usize>,
}

impl EarlyFloats {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// The early floats page `page` starts with.
    pub(crate) fn get(&self, page: &usize) -> Option<&Vec<(usize, usize, WrapArea)>> {
        self.areas.get(page)
    }
}

/// Layout passes made again at most for [`EarlyFloats`] (a float moving with the text it pushes
/// down may move again). The pass after the last one keeps each float clear of the text laid
/// out before it ([`settle_early`]).
pub(crate) const MAX_REWRAP_PASSES: usize = 3;

/// Whether the text kept clear of `seed` is kept clear of `area` too: the same table-contact
/// rule and wrap side, `area` inside `seed`, and no outline on `seed` other than `area`'s own
/// in the same place.
fn covers(seed: &WrapArea, area: &WrapArea) -> bool {
    let (s, r) = (seed.0, area.0);
    let inside = r.x >= s.x - 0.5 && r.y >= s.y - 0.5 && r.right() <= s.right() + 0.5 && r.bottom() <= s.bottom() + 0.5;
    let same_place = (r.x - s.x).abs() < 0.5 && (r.y - s.y).abs() < 0.5 && (r.w - s.w).abs() < 0.5 && (r.h - s.h).abs() < 0.5;
    let outline = seed.2.is_none() || (same_place && seed.2 == area.2);
    seed.4 == area.4 && (seed.3 == area.3 || seed.1) && (seed.1 || !area.1) && inside && outline
}

/// In a pass no other follows ([`MAX_REWRAP_PASSES`]), a float at `r` with wrap area `area`
/// placed above the top of its paragraph (`top`), beside text laid out before it, that the page
/// did not start with room for: it moves into the room the page started with for it (`seed`), or
/// else down to its paragraph's top, so no text laid out before it runs under it. `wrap` gives
/// the wrap area of a rectangle.
fn settle_early(
    r: Rect,
    area: Option<WrapArea>,
    seed: Option<&WrapArea>,
    top: f32,
    wrap: impl Fn(Rect) -> Option<WrapArea>,
) -> (Rect, Option<WrapArea>) {
    let Some(a) = area.as_ref().filter(|a| a.0.y < top - 0.5) else { return (r, area) };
    if seed.is_some_and(|s| covers(s, a)) {
        return (r, area);
    }
    if let Some(s) = seed {
        let moved = Rect { x: r.x + (s.0.x - a.0.x), y: r.y + (s.0.y - a.0.y), ..r };
        let moved_area = wrap(moved);
        if moved_area.as_ref().is_some_and(|m| covers(s, m)) {
            return (moved, moved_area);
        }
    }
    let down = Rect { y: r.y + (top - a.0.y), ..r };
    (down, wrap(down))
}

/// The early floats a pass found, `found`, are all among those the pass started with, `early`,
/// each inside the area the page started with for it.
pub(crate) fn early_covered(found: &EarlyFloats, early: &EarlyFloats) -> bool {
    found.areas.iter().all(|(page, v)| {
        v.iter().all(|(b, k, area)| early.get(page).is_some_and(|w| w.iter().any(|(eb, ek, seed)| (eb, ek) == (b, k) && covers(seed, area))))
    })
}

/// Adds the early floats a pass found to those pages start with (#2048). A float whose wrap
/// area pushed its own anchor paragraph off the page that started with it (`found.breaks`) has
/// no place there: back on that page without it, its anchor fits again. Its room is taken away
/// and the paragraph starts the next page from then on, as in Word, so the page ends before it
/// and the float goes on the next page with it: a forced break the passes cannot swap back. A
/// float found somewhere else on the same page keeps text clear of both places (one plain
/// rectangle around them), so the other areas only grow.
pub(crate) fn merge_early(early: &mut EarlyFloats, found: EarlyFloats) {
    for b in found.breaks {
        for v in early.areas.values_mut() {
            v.retain(|(eb, ..)| *eb != b);
        }
        early.breaks.insert(b);
    }
    for (page, v) in found.areas {
        let have = early.areas.entry(page).or_default();
        for (b, k, area) in v {
            match have.iter_mut().find(|(eb, ek, _)| (*eb, *ek) == (b, k)) {
                Some((_, _, seed)) if !covers(seed, &area) => {
                    let beside = seed.3 == area.3 && !seed.1 && !area.1;
                    *seed = (seed.0.union(&area.0), !beside, None, area.3, area.4);
                }
                Some(_) => {}
                None => have.push((b, k, area)),
            }
        }
    }
}

/// The area text keeps clear of around a floating object at `r` (its rectangle grown by the
/// distances from text; Tight and Through: around `outline`, unit coordinates across `r`, when
/// it has one), and whether text may only go above and below it. `None` when text flows over
/// or under the object.
pub(crate) fn wrap_area(r: Rect, float: &Float, outline: Option<&[(f32, f32)]>) -> Option<WrapArea> {
    if matches!(float.wrap, Wrap::Inline | Wrap::BehindText | Wrap::InFrontOfText) {
        return None;
    }
    if matches!(float.wrap, Wrap::Tight | Wrap::Through)
        && let Some((area, c)) = outline.and_then(|o| contour::contour_area(r, float, o))
    {
        return Some((area, false, Some(Arc::new(c)), float.wrap_text, AreaKind::Tight));
    }
    let d = |v: f32| if v.is_finite() { v.clamp(0.0, 1584.0) } else { 0.0 };
    let (side, top, bottom) = (d(float.dist), d(float.dist_top), d(float.dist_bottom));
    // A rotated object keeps text clear of its rotated bounds.
    let r = float.spin().bounds(r);
    let kind = if matches!(float.wrap, Wrap::Tight | Wrap::Through) { AreaKind::Tight } else { AreaKind::Object };
    Some((Rect::new(r.x - side, r.y - top, r.w + side * 2.0, r.h + top + bottom), float.wrap == Wrap::TopAndBottom, None, float.wrap_text, kind))
}

/// The area a text frame at `r` keeps text clear of: a floating object's, but text beside the
/// frame needs more room (an inch: Word leaves a narrower gap beside it empty, #2523).
pub(crate) fn frame_wrap_area(r: Rect, float: &Float) -> Option<WrapArea> {
    wrap_area(r, float, None).map(|(r, top_bottom, contour, side, _)| (r, top_bottom, contour, side, AreaKind::Frame))
}

/// Wrap areas relative to a paragraph whose column starts at `x0` and whose top is `y0`, with
/// `space_before` the space before it that the flow laid out above it.
pub(crate) fn rel_exclusions(excl: &[WrapArea], x0: f32, y0: f32, space_before: f32) -> Vec<para::Exclusion> {
    let before = if space_before > 0.0 { space_before } else { 0.0 };
    excl.iter()
        .map(|(r, tb, c, side, kind)| para::Exclusion {
            top: r.y - y0,
            bottom: r.bottom() - y0,
            left: r.x - x0,
            right: r.right() - x0,
            top_bottom: *tb,
            contour: c.clone(),
            side: *side,
            table: *kind == AreaKind::Table,
            tight: *kind == AreaKind::Tight,
            frame: *kind == AreaKind::Frame,
        })
        // Top-and-Bottom areas ending within the paragraph's applied space before can still take
        // room, with that space laid out again below them (#7143). Any ending at or above it
        // (like side-wrapping areas above the first line) cannot reach the paragraph and is
        // dropped so paragraphs below keep empty exclusions and hit the cache (#8613).
        .filter(|e| e.bottom > 0.0 || (e.top_bottom && e.bottom > -before))
        .collect()
}

/// The items drawing floating object `o` at `rect` (a group: its members), turned by its own
/// spin inside `outer` (its group's, about `outer`'s centre point).
fn float_items(o: &InlineObject, rect: Rect, outer: (Spin, Point), story: StoryRef, path: &[u32], off: usize) -> Vec<Placed> {
    let own = o.frame().map(|(_, _, f)| f.spin()).unwrap_or_default();
    let (ospin, oc) = outer;
    let rect = carried(rect, ospin, oc);
    let spin = own.within(ospin);
    match o {
        InlineObject::Image { media, crop, fx, .. } => {
            vec![Placed::Image { rect, media: media.clone(), crop: *crop, story, path: Path(path.to_vec()), off, spin, fx: *fx }]
        }
        InlineObject::Shape { kind, fill, stroke, stroke_width, effects, freeform, extra, .. } => {
            let object = wordcraft_doc::Pos { story, path: Path(path.to_vec()), off };
            vec![Placed::Shape {
                rect,
                kind: *kind,
                fill: fill.clone(),
                stroke: *stroke,
                stroke_width: *stroke_width,
                effects: Box::new(*effects),
                freeform: freeform.clone(),
                spin,
                extra: Box::new(extra.clone()),
                object: Some(object),
                alt: shape_figure_alt(o).unwrap_or_default().to_string(),
            }]
        }
        InlineObject::Graphic { graphic, .. } => {
            vec![Placed::Graphic { rect, graphic: graphic.clone(), story, path: Path(path.to_vec()), off, spin }]
        }
        InlineObject::Group { .. } => {
            let centre = Point::new(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
            match o.canvas_style() {
                // A Drawing Canvas: its background and outline, then its members clipped to its
                // frame, all turned together: the members sit in the unturned frame and the clip
                // carries the turn (drawn as the turn around the clip).
                Some(c) => {
                    let members = group_members(o, rect)
                        .into_iter()
                        .flat_map(|(r, m)| float_items(m, r, (Spin::default(), centre), story, path, off))
                        .collect();
                    vec![
                        Placed::Shape {
                            rect,
                            kind: wordcraft_doc::para::ShapeKind::Rectangle,
                            fill: c.fill.clone(),
                            stroke: c.stroke,
                            stroke_width: c.stroke_width,
                            effects: Default::default(),
                            freeform: None,
                            spin,
                            extra: Default::default(),
                            object: Some(wordcraft_doc::Pos { story, path: Path(path.to_vec()), off }),
                            alt: String::new(),
                        },
                        Placed::Clip { rect, spin, items: members },
                    ]
                }
                None => group_members(o, rect).into_iter().flat_map(|(r, c)| float_items(c, r, (spin, centre), story, path, off)).collect(),
            }
        }
        _ => Vec::new(),
    }
}

/// The description a shape is tagged with as a figure in tagged PDF: its own, when it has one,
/// isn't marked decorative and shows no text. A shape without one is an artifact screen readers
/// skip, and a text box's text is read as text, so its description isn't used.
pub fn shape_figure_alt(o: &InlineObject) -> Option<&str> {
    match o {
        InlineObject::Shape { story: None, float, .. } if !float.alt.decorative && !float.alt.text.trim().is_empty() => Some(&float.alt.text),
        _ => None,
    }
}

/// A group's members, each with its rectangle when the group is at `rect`.
/// `rect` moved (not turned) to where `spin` about `centre` takes its centre: a group member's
/// frame inside its turned group.
fn carried(rect: Rect, spin: Spin, centre: Point) -> Rect {
    let (cx, cy) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
    let (nx, ny) = spin.apply(centre.x, centre.y, cx, cy);
    Rect::new(rect.x + nx - cx, rect.y + ny - cy, rect.w, rect.h)
}

/// Whether shape `o` shows none of its text: custom geometry without a text rectangle, as Word
/// draws it (#6819). The text is kept, but not laid out, drawn or hit.
fn text_hidden(o: &InlineObject) -> bool {
    matches!(o, InlineObject::Shape { extra, .. } if extra.text_rect == Some(wordcraft_doc::connector::TextRect::Hidden))
}

fn group_members(o: &InlineObject, rect: Rect) -> Vec<(Rect, &InlineObject)> {
    // Hidden members aren't placed (nor their text boxes laid out).
    o.group_rects(rect.x, rect.y, rect.w, rect.h)
        .into_iter()
        .filter(|(_, c)| !c.frame().is_some_and(|(_, _, f)| f.hidden))
        .map(|([x, y, w, h], c)| (Rect::new(x, y, w, h), c))
        .collect()
}

/// The text box filling group `o`'s whole frame `rect`, unturned in it: a click inside the group
/// goes into its text, as for a text box of its own. Only for a group read from a VML text box
/// filled with a picture (the picture and the text box over it, `picture_fill`); any other group
/// is taken whole.
fn framing_text_box(doc: &Document, o: &InlineObject, rect: Rect) -> Option<u32> {
    let same = |a: f32, b: f32| (a - b).abs() < 0.01;
    group_members(o, rect).into_iter().find_map(|(r, c)| {
        let unturned = c.frame().is_some_and(|(_, _, f)| f.spin().is_identity());
        let fills = same(r.x, rect.x) && same(r.y, rect.y) && same(r.w, rect.w) && same(r.h, rect.h);
        c.text_box().filter(|id| unturned && fills && doc.parts.get(id).is_some_and(|p| p.kind == wordcraft_doc::PartKind::TextBox))
    })
}

/// The text boxes in group `o` (placed at `rect`) laid over a picture member with the same frame,
/// as a text box filled with a picture is once grouped: the picture and the text box over it are
/// one drawing, which a click takes whole.
fn picture_framed_text_boxes(o: &InlineObject, rect: Rect) -> Vec<u32> {
    let members = group_members(o, rect);
    let same = |a: Rect, b: Rect| (a.x - b.x).abs() < 0.01 && (a.y - b.y).abs() < 0.01 && (a.w - b.w).abs() < 0.01 && (a.h - b.h).abs() < 0.01;
    members
        .iter()
        .enumerate()
        .filter_map(|(i, (r, c))| {
            let id = c.text_box()?;
            members.get(..i)?.iter().any(|(pr, p)| matches!(p, InlineObject::Image { .. }) && same(*pr, *r)).then_some(id)
        })
        .collect()
}

/// Position the floating objects anchored in `p` for a paragraph whose text starts at `y0` in
/// the current column, add their wrap areas to the page (replacing any from an earlier attempt,
/// from `excl_mark` on) and lay the paragraph out around them, with its list `label`. `p` is
/// body block `block`. A float the page started with ([`EarlyFloats`]) keeps its place among the
/// page's wrap areas (its area as placed now). Without `place` (a later piece of the paragraph
/// broken again for another column) the floats stay where its first piece placed and drew them:
/// they aren't placed again in the new column, and their record for the page they are drawn on
/// ([`EarlyFloats`]) stands. Floats anchored on a later page ([`late_floats`]), and those in
/// `force`, aren't placed here: the paragraph is laid out without them, and they're returned.
pub(crate) fn anchor_floats(
    ctx: &mut Ctx,
    pb: &mut PageBuilder,
    anchor: FloatAnchor,
    force: &[usize],
) -> (HashMap<usize, AnchoredFloat>, Arc<ParaLayout>, Vec<para::Exclusion>, Vec<usize>) {
    let FloatAnchor { p, block, y0, place, .. } = anchor;
    ctx.fields.page = pb.number;
    // Each layout of it here counts its automatic equation numbers from the same place.
    let eq0 = ctx.eq_count;
    let (rects, pl, rel) = anchor_floats_but(ctx, pb, anchor, force);
    if !place || pb.web || p.objects.is_empty() {
        return (rects, pl, rel, force.to_vec());
    }
    // Not those left out, nor those the page started with (#2048 settled them here).
    let page = pb.pages.len().saturating_sub(1);
    let seeded: Vec<usize> =
        pb.early.get(&page).map(|v| v.iter().take(pb.seeded).filter(|(b, ..)| *b == block).map(|(_, k, _)| *k).collect()).unwrap_or_default();
    let (bottom, more, col_top) = (pb.bottom, pb.cols.len().saturating_sub(pb.col + 1), pb.top);
    let fit = |pl: &ParaLayout| fitting(pl, 0, y0 + pl.lines.first().map_or(0.0, |l| l.top.max(0.0)), bottom, (more, col_top));
    let left_out = left_out_objects(ctx.doc, p, None, ctx.opts.show_hidden, ctx.hide_deleted);
    let mut late: Vec<usize> = late_floats(p, &pl, fit(&pl), split_mark(&ctx.doc.settings))
        .into_iter()
        .chain(force.iter().copied())
        .filter(|oi| !left_out(*oi) && !seeded.contains(oi))
        .collect();
    late.sort_unstable();
    late.dedup();
    if late.as_slice() == force {
        return (rects, pl, rel, late);
    }
    ctx.eq_count = eq0;
    let (rects, pl, rel) = anchor_floats_but(ctx, pb, anchor, &late);
    // Without them in the way more of the paragraph may fit, and some of their anchors with it.
    let still = late_floats(p, &pl, fit(&pl), split_mark(&ctx.doc.settings));
    let fewer: Vec<usize> = late.iter().copied().filter(|oi| force.binary_search(oi).is_ok() || still.binary_search(oi).is_ok()).collect();
    if fewer.len() == late.len() {
        return (rects, pl, rel, late);
    }
    ctx.eq_count = eq0;
    let (rects, pl, rel) = anchor_floats_but(ctx, pb, anchor, &fewer);
    (rects, pl, rel, fewer)
}

/// Whether one of `p`'s `wp:wrapSquare` objects positioned down from its paragraph or line
/// (`wp:positionV relativeFrom="paragraph"` / `"line"`, no alignment), placed at its rectangle in
/// `rects` for the paragraph's top `top`, ends below `limit` and would end within `room` below
/// the paragraph's top on the next page: Word starts the paragraph there and the object goes with it.
pub(crate) fn square_float_past(p: &Paragraph, rects: &HashMap<usize, AnchoredFloat>, top: f32, limit: f32, room: f32) -> bool {
    rects.iter().any(|(oi, AnchoredFloat { rect: r, .. })| {
        let Some((_, _, float)) = p.objects.get(*oi).and_then(floating) else { return false };
        square_down_from_para(float) && r.bottom() > limit + 0.01 && r.bottom() - top <= room + 0.01
    })
}

/// Whether `float` is a `wp:wrapSquare` object positioned down from its paragraph or line
/// (`wp:positionV relativeFrom="paragraph"` / `"line"`, no alignment).
fn square_down_from_para(float: &Float) -> bool {
    float.wrap == Wrap::Square && matches!(float.v_rel, Anchor::Paragraph | Anchor::Line) && float.v_align.is_none()
}

/// Before `compatibilityMode` 15 ([MS-DOCX] 2.5.5), a `wp:wrapSquare` object positioned down
/// from its paragraph or line, at `r`, of a paragraph with text above it on the page, that would
/// end below the paper's bottom edge (`page_h`): it moves up to end at that edge, keeping its
/// size and horizontal place, and text wraps around it there (measured in Word). Not one taller
/// than the room from the body's top (`top`) to that edge.
pub(crate) fn onto_paper(mode: u32, float: &Float, r: Rect, text_before: bool, (top, page_h): (f32, f32)) -> Option<Rect> {
    let past = r.bottom() > page_h + 0.01 && r.h <= page_h - top;
    (mode < wordcraft_doc::COMPAT_MODE_CURRENT && text_before && square_down_from_para(float) && past).then_some(Rect { y: page_h - r.h, ..r })
}

/// Whether the paragraph whose first line is `line_top` (page coordinates; `pushed`: moved down
/// from the paragraph's top by what is in its way) has no room for that line beside one of its
/// objects moved onto the paper ([`onto_paper`], at its rectangle in `rects`, ending at
/// `page_h`): the line went below it. The paragraph then starts on the next page with the object
/// placed as positioned ([`square_float_past`]).
pub(crate) fn no_room_beside_shifted(p: &Paragraph, rects: &HashMap<usize, AnchoredFloat>, (line_top, pushed): (f32, bool), page_h: f32) -> bool {
    pushed
        && rects.iter().any(|(oi, AnchoredFloat { rect: r, .. })| {
            p.objects.get(*oi).and_then(floating).is_some_and(|(_, _, f)| square_down_from_para(f))
                && (r.bottom() - page_h).abs() < 0.01
                && line_top >= r.bottom() - 0.5
        })
}

/// The floating objects of `p` (laid out as `pl`) whose anchor line ([`anchor_lines`]) is at or
/// after `fit`, in order: Word draws them on the page their anchor line is on (#4250).
pub(crate) fn late_floats(p: &Paragraph, pl: &ParaLayout, fit: usize, split: bool) -> Vec<usize> {
    let lines = anchor_lines(p, pl, split);
    let late =
        |(oi, o): (usize, &InlineObject)| (floating(o).is_some() && lines.get(oi).copied().flatten().is_some_and(|li| li >= fit)).then_some(oi);
    p.objects.iter().enumerate().filter_map(late).collect()
}

/// The end of the lines of `pl` from `l0` that fit on the page: line `l0`'s top at `top` in the
/// column, whose bottom is at `bottom`, then `more` columns from `col_top` (at least one line; a
/// page break ends them, a column break its column).
pub(crate) fn fitting(pl: &ParaLayout, l0: usize, top: f32, bottom: f32, (mut more, col_top): (usize, f32)) -> usize {
    let Some(first) = pl.lines.get(l0) else { return l0 };
    // A line's place in its column: `shift` plus its top.
    let (mut shift, mut start, mut fit) = (top - first.top, l0, l0 + 1);
    for (li, l) in pl.lines.iter().enumerate().skip(l0) {
        if li > start && shift + l.top + l.height > bottom + 0.01 {
            if more == 0 {
                break;
            }
            (more, start, shift) = (more - 1, li, col_top - l.top);
        }
        fit = li + 1;
        match l.end {
            LineEnd::PageBreak => break,
            LineEnd::ColumnBreak if more == 0 => break,
            LineEnd::ColumnBreak => {
                more -= 1;
                start = li + 1;
                shift = pl.lines.get(start).map_or(shift, |n| col_top - n.top);
            }
            _ => {}
        }
    }
    fit
}

/// Place late float `oi` of body paragraph `p` ([`LateFloats`]) in the current column,
/// positioned from `top`, where the paragraph continues; its wrap area joins the page's.
pub(crate) fn place_late(ctx: &mut Ctx, pb: &mut PageBuilder, p: &Paragraph, oi: usize, top: f32, late: &mut LateFloats) {
    let Some(o) = p.objects.get(oi) else { return };
    let Some((w, h, float)) = floating(o) else { return };
    let h = ctx.float_height(o, w, h);
    let even = even_gutter_sect(ctx.even_gutter, pb.sect, pb.number);
    let frame = PageFrame { sect: pb.sect, margin_top: None, origin: (0.0, 0.0), number: pb.number, mirror: ctx.mirror }.gutter_moved(even.as_ref());
    let rect = clamp_wrapping_para_float(
        float_rect(Some(frame), (pb.col_x(), pb.col_w()), top, w, h, float),
        o,
        float,
        (pb.page_top, pb.col == 0 && top <= pb.top + 0.5),
        ctx.doc.settings.compat_mode,
    );
    let outline = ctx.wrap_outline(o);
    let area = wrap_area(rect, float, outline.as_deref().map(Vec::as_slice)).map(|a| {
        let bounds = a.0;
        pb.excl.push(a);
        bounds
    });
    late.placed.insert(oi, Some(LatePlace { rect, top, spot: (pb.pages.len(), pb.col), drawn: false, area }));
}

/// The line of `pl` each object of `p` goes with (by object index; None if it isn't laid out):
/// the one holding its anchor, or for anchors on a line after a page or column break that holds
/// nothing taking room ([`para::takes_room`]: only anchors and markers such as bookmarks), the
/// break's: Word keeps them on the page before (a cover page's title box, #1632). With text after
/// them they are on the new page with it (#4262). The text may be in the same row's
/// continuation on the far side of a wrapping object, not in the anchor's segment (Leaf #107).
/// With `split` ([`split_mark`]) an object positioned from its paragraph ([`goes_with_mark`])
/// after a page break stays on its own line: the paragraph mark's line on the new page.
pub(crate) fn anchor_lines(p: &Paragraph, pl: &ParaLayout, split: bool) -> Vec<Option<usize>> {
    let mut out = vec![None; p.objects.len()];
    for (li, l) in pl.lines.iter().enumerate() {
        let clusters = pl.clusters.get(l.c0..l.c1).unwrap_or_default();
        let before = li.checked_sub(1).and_then(|k| pl.lines.get(k)).map(|l| l.end);
        let after_break = matches!(before, Some(LineEnd::PageBreak | LineEnd::ColumnBreak));
        let stays = |oi: usize| split && before == Some(LineEnd::PageBreak) && p.objects.get(oi).is_some_and(goes_with_mark);
        // A wrap can leave only the zero-width anchor in the row's left segment, with its
        // text on the right. That is still visible content after the break, not a cover box.
        let lead = after_break
            && !clusters.iter().any(para::takes_room)
            && !pl
                .lines
                .iter()
                .skip(li + 1)
                .take_while(|next| next.beside)
                .any(|next| pl.clusters.get(next.c0..next.c1).unwrap_or_default().iter().any(para::takes_room));
        for c in clusters {
            let para::ClKind::Object(oi) = c.kind else { continue };
            if let Some(slot) = out.get_mut(oi).filter(|s| s.is_none()) {
                *slot = Some(if lead && !stays(oi) { li.saturating_sub(1) } else { li });
            }
        }
    }
    out
}

/// Whether the paragraph mark after a `w:br w:type="page"` goes to the new page
/// (`w:splitPgBreakAndParaMark` below `compatibilityMode` 15), and with it the objects
/// (`wp:anchor`) anchored between the break and the mark.
pub(crate) fn split_mark(settings: &wordcraft_doc::Settings) -> bool {
    settings.split_pg_break_and_para_mark && settings.compat_mode < 15
}

/// Whether `o` is a floating object positioned vertically from its paragraph or line, which goes
/// to the new page with the paragraph mark ([`split_mark`]) when anchored after the break.
pub(crate) fn goes_with_mark(o: &InlineObject) -> bool {
    floating(o).is_some_and(|(_, _, f)| matches!(f.v_rel, Anchor::Paragraph | Anchor::Line))
}

/// A floating object placed before its paragraph's objects are drawn.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AnchoredFloat {
    pub(crate) rect: Rect,
    /// The top its vertical offset was measured from when it was placed again from the pushed
    /// first line ([`replace_from_first_line`]); otherwise the paragraph's.
    pub(crate) pushed_origin: Option<f32>,
}

impl AnchoredFloat {
    pub(crate) fn new(rect: Rect) -> Self {
        Self { rect, pushed_origin: None }
    }
}

/// [`anchor_floats`], leaving out the floats in `late` (in order).
fn anchor_floats_but(
    ctx: &mut Ctx,
    pb: &mut PageBuilder,
    anchor: FloatAnchor,
    late: &[usize],
) -> (HashMap<usize, AnchoredFloat>, Arc<ParaLayout>, Vec<para::Exclusion>) {
    let FloatAnchor { p, block, y0, before, label, place, .. } = anchor;
    ctx.fields.page = pb.number;
    ctx.fields.page_format = pb.page_format;
    let (col_x, width) = (pb.col_x(), pb.col_w());
    let placing = !pb.web && place;
    let (mut rects, mut areas) = if placing { place_anchored(ctx, pb, anchor, late, (&HashMap::new(), None)) } else { Default::default() };
    let eq_start = ctx.eq_count;
    let mut rel = rel_exclusions(&body_wraps(ctx, pb), col_x, y0, before);
    let mut pl = ctx.para_labelled(p, width, None, &rel, before, label.clone());
    // Before Word 2013 layout a float offset from its column is measured from where the first
    // line's text starts beside a float on its left: placed again once that line is known.
    let mut first_line = None;
    if placing
        && p.objects.iter().filter_map(floating).any(|(_, _, f)| legacy_column_offset(ctx, f))
        && let Some(first) = pl.lines.first().filter(|l| !l.rtl)
    {
        first_line = Some((first.top, first.height));
        let (moved, slots) = place_anchored(ctx, pb, anchor, late, (&HashMap::new(), first_line));
        areas = slots;
        if moved != rects {
            rects = moved;
            ctx.eq_count = eq_start;
            rel = rel_exclusions(&body_wraps(ctx, pb), col_x, y0, before);
            pl = ctx.para_labelled(p, width, None, &rel, before, label.clone());
        }
    }
    // Objects placed from a line after the first start at that line (#3978): placed again once
    // the lines are known, and the paragraph laid out around them there. A line that starts below
    // the page's text (on a later page) keeps the paragraph's top, as before.
    // Moving a wrapped object can move its anchor to another line: placed again until the lines
    // stop moving it ([`settle_line_drops`]).
    if placing && p.objects.iter().filter_map(floating).any(|(_, _, f)| f.v_rel == Anchor::Line) {
        let joined_above = joined(&ctx.styles, &ctx.doc.body, block, block.checked_sub(1), None);
        let bottom = pb.bottom;
        let measure = |pl: &ParaLayout| {
            let room = if joined_above { 0.0 } else { Edges::own(pl, 0, pl.lines.len()).top };
            let mut drops = line_drops(p, pl, before, room);
            drops.retain(|_, d| y0 - before + *d < bottom);
            drops
        };
        let first = measure(&pl);
        settle_line_drops(first, |drops| {
            (rects, areas) = place_anchored(ctx, pb, anchor, late, (drops, first_line));
            ctx.eq_count = eq_start;
            rel = rel_exclusions(&body_wraps(ctx, pb), col_x, y0, before);
            pl = ctx.para_labelled(p, width, None, &rel, before, label.clone());
            measure(&pl)
        });
    }
    // A wrapping object that pushed the first line down moves the floats measured from it (#6567).
    let lead = pl.lines.first().map_or(0.0, |l| l.top.max(0.0));
    let lead = if placing && lead > 0.0 { anchor_lead(ctx, pb, anchor, (lead, &areas), eq_start) } else { lead };
    let pushed = if placing && lead > 0.0 { replace_from_first_line(ctx, pb, anchor, lead, (&mut rects, &areas)) } else { HashMap::new() };
    let rects = rects.into_iter().map(|(oi, rect)| (oi, AnchoredFloat { rect, pushed_origin: pushed.get(&oi).copied() })).collect();
    (rects, pl, rel)
}

/// How far down the paragraph of [`anchor_floats`] starts, for the floats measured from it
/// ([`replace_from_first_line`]): `lead`, how far its first line was pushed, unless the
/// paragraph's own objects (wrap areas in `areas`) that start below its top pushed it. Those only
/// push its lines past them; the paragraph still starts where the objects of other paragraphs
/// (or its own reaching up over its top) leave it, and Word places its floats once from there
/// (Word-measured: a picture hung above a paragraph whose own picture below pushes its line on
/// stays above it, and the paragraph on its page). Laid out again without those areas to find
/// it; `eq_start` is the equation number the paragraph's layouts count from.
fn anchor_lead(ctx: &mut Ctx, pb: &PageBuilder, anchor: FloatAnchor, (lead, areas): (f32, &AreaSlots), eq_start: u32) -> f32 {
    let FloatAnchor { p, y0, before, label, .. } = anchor;
    // Only floats above the paragraph move with the lead.
    if !p.objects.iter().filter_map(floating).any(|(_, _, f)| f.y < 0.0) {
        return lead;
    }
    let below: Vec<usize> = areas.values().flatten().map(|(k, _)| *k).filter(|k| pb.excl.get(*k).is_some_and(|a| a.0.y > y0 + 0.01)).collect();
    if below.is_empty() {
        return lead;
    }
    let wraps = body_wraps(ctx, pb);
    let off = wraps.len().saturating_sub(pb.excl.len());
    let others: Vec<WrapArea> =
        wraps.into_iter().enumerate().filter(|(i, _)| i.checked_sub(off).is_none_or(|k| !below.contains(&k))).map(|(_, a)| a).collect();
    let rel = rel_exclusions(&others, pb.col_x(), y0, before);
    let kept = ctx.eq_count;
    ctx.eq_count = eq_start;
    let pl = ctx.para_labelled(p, pb.col_w(), None, &rel, before, label.clone());
    ctx.eq_count = kept;
    pl.lines.first().map_or(0.0, |l| l.top.max(0.0)).min(lead)
}

/// Whether `float`, anchored in a body paragraph, is offset from its column (no alignment)
/// before Word 2013 layout (`compatibilityMode` below 15, and `.doc` files): Word measures it
/// from where the paragraph's first line of text starts after a float on its left pushes it in,
/// not from the column's edge (Word-measured).
fn legacy_column_offset(ctx: &Ctx, float: &Float) -> bool {
    ctx.doc.settings.compat_mode < wordcraft_doc::COMPAT_MODE_CURRENT
        && float.h_rel == Anchor::Column
        && float.h_align.is_none()
        && float.wrap != Wrap::Inline
}

/// The most times [`settle_line_drops`] lays a paragraph out again.
pub(crate) const LINE_DROP_PASSES: usize = 4;

/// Settles the objects of a paragraph placed from a later line ([`line_drops`]). `drops` are
/// those its layout with every such object at the paragraph's top gives; `relayout` places the
/// objects that far down, lays the paragraph out around them and returns the drops that layout
/// gives. Wrapped text can move an anchor to another line once its object moves, so this goes
/// on until a layout gives the drops it was made with (each object at the top of its anchor's
/// line), at most [`LINE_DROP_PASSES`] times: an anchor that keeps moving between lines (the
/// object pushing it down a line, and from there no longer in its way) keeps the last layout.
/// No drops (every anchor on the first line) places the objects at the paragraph's top. A
/// paragraph with no drops is not laid out again. Returns how many times it was.
pub(crate) fn settle_line_drops(mut drops: HashMap<usize, f32>, mut relayout: impl FnMut(&HashMap<usize, f32>) -> HashMap<usize, f32>) -> usize {
    // The drops the current layout was made with: none, the objects at the paragraph's top.
    let mut placed = HashMap::new();
    let mut passes = 0;
    while passes < LINE_DROP_PASSES && !same_drops(&drops, &placed) {
        let next = relayout(&drops);
        placed = std::mem::replace(&mut drops, next);
        passes += 1;
    }
    passes
}

fn same_drops(a: &HashMap<usize, f32>, b: &HashMap<usize, f32>) -> bool {
    a.len() == b.len() && a.iter().all(|(k, d)| b.get(k).is_some_and(|e| (d - e).abs() < 0.01))
}

/// Places the floating objects of [`anchor_floats`]'s paragraph on the page and adds their wrap
/// areas (replacing those from an earlier attempt), leaving out those in `late` (in order), objects
/// placed from a later line `drops` lower ([`line_drops`]). With `first_line` (the band of the
/// paragraph's first line, top and height below `y0`) a float offset from its column before
/// Word 2013 layout ([`legacy_column_offset`]) is measured from where that line's text starts
/// beside the floats on its left. Returns their rectangles by object index, and their wrap areas'
/// slots ([`AreaSlots`]).
fn place_anchored(
    ctx: &mut Ctx,
    pb: &mut PageBuilder,
    anchor: FloatAnchor,
    late: &[usize],
    (drops, first_line): (&HashMap<usize, f32>, Option<(f32, f32)>),
) -> (HashMap<usize, Rect>, AreaSlots) {
    let FloatAnchor { p, block, y0, before, excl_mark, .. } = anchor;
    let (col_x, width) = (pb.col_x(), pb.col_w());
    let mut rects = HashMap::new();
    let mut areas = HashMap::new();
    // (A mark from a page before may be short of the areas this page started with.)
    pb.excl.truncate(excl_mark.max(pb.seeded));
    let page = pb.pages.len().saturating_sub(1);
    let early = pb.early.get(&page);
    // The paragraph's top, and whether text was placed before it on the page.
    let top = y0 - before;
    let text_before = top > pb.top + 0.5 || pb.col > 0;
    let even = even_gutter_sect(ctx.even_gutter, pb.sect, pb.number);
    let frame = PageFrame { sect: pb.sect, margin_top: None, origin: (0.0, 0.0), number: pb.number, mirror: ctx.mirror }.gutter_moved(even.as_ref());
    // An object left out of the layout (hidden, or deleted in the final text) is not placed, so
    // it takes no room either.
    let left_out = left_out_objects(ctx.doc, p, None, ctx.opts.show_hidden, ctx.hide_deleted);
    for (oi, o) in p.objects.iter().enumerate() {
        let Some((w, h, float)) = floating(o) else { continue };
        if left_out(oi) {
            continue;
        }
        if late.binary_search(&oi).is_ok() {
            ctx.floats_above.remove(&(block, oi));
            continue;
        }
        // Held where the unbalanced layout put it (its wrap area is on the page already).
        if let Some(r) = pb.pinned(block, oi) {
            rects.insert(oi, r);
            ctx.floats_above.insert((block, oi), None);
            continue;
        }
        let w = placed_width(ctx, o, w);
        let h = ctx.float_height(o, w, h);
        // Positions relative to the paragraph start above its space before (Word for Windows),
        // those relative to a later line at that line.
        let drop = drops.get(&oi).copied().unwrap_or(0.0);
        let lead = first_line.filter(|_| legacy_column_offset(ctx, float)).map_or(0.0, |band| {
            let own = early.and_then(|v| v.iter().position(|(b, k, _)| (*b, *k) == (block, oi))).filter(|k| *k < pb.seeded);
            let others: Vec<WrapArea> = pb.excl.iter().enumerate().filter(|(k, _)| Some(*k) != own).map(|(_, a)| a.clone()).collect();
            para::row_text_start(
                &rel_exclusions(&others, col_x, y0, before),
                band,
                width,
                ctx.doc.settings.compat_mode >= wordcraft_doc::COMPAT_MODE_CURRENT,
            )
        });
        // Before Word 2013 layout Word places an object positioned down from its paragraph or line
        // from the paragraph's top rounded to the nearest twip (Word-measured, mode 11).
        let snap = twip_snapped(ctx.doc.settings.compat_mode, float);
        let from = if snap { to_twip(top) } else { top };
        let mut r = float_rect(Some(frame), (col_x + lead, width), from + drop, w, h, float);
        let outline = ctx.wrap_outline(o);
        let outline = outline.as_deref().map(Vec::as_slice);
        // Before `compatibilityMode` 15 a `wp:wrapSquare` object that would end below the
        // paper is moved up onto it ([`onto_paper`]), unless its paragraph keeps it as placed.
        if pb.unshifted != Some(block)
            && let Some(up) = onto_paper(ctx.doc.settings.compat_mode, float, r, text_before, (pb.top, pb.sect.page_h))
        {
            r = up;
        }
        // Positioned from its paragraph to start above the paper, it moves onto the page: to
        // the paper's top edge before `compatibilityMode` 15, to the top margin from 15 (as in Word).
        if matches!(float.v_rel, Anchor::Paragraph) && float.v_align.is_none() && r.y < 0.0 {
            r.y = if ctx.doc.settings.compat_mode < wordcraft_doc::COMPAT_MODE_CURRENT { 0.0 } else { pb.sect.margin_top.max(0.0) };
        }
        r = clamp_wrapping_para_float(r, o, float, (pb.page_top, !text_before), ctx.doc.settings.compat_mode);
        let mut area = wrap_area(r, float, outline);
        let seed = early.and_then(|v| v.iter().take(pb.seeded).find(|(b, k, _)| (*b, *k) == (block, oi))).map(|(_, _, a)| a);
        // A float the page started with keeps the place found for it when its paragraph moved
        // (down below it, pushed by the room it was given, or on to the next column): Word
        // places it once, from where its paragraph was laid out without it, and doesn't move
        // it again with the text it pushes.
        if let (true, Some(s), Some(a)) = (text_before, seed, area.as_ref())
            && (a.0.y > s.0.y + 0.5 || !covers(s, a))
        {
            // A seed reaching up into the line before the paragraph (see below) keeps its bottom.
            let reached = snap && a.1 && s.1 && s.0.h > a.0.h && s.0.h - a.0.h <= crate::para::TWIP_ROUNDING + 0.03;
            let dy = if reached { a.0.bottom() - s.0.bottom() } else { a.0.y - s.0.y };
            let back = Rect { x: r.x - (a.0.x - s.0.x), y: r.y - dy, ..r };
            if let Some(b) = wrap_area(back, float, outline).filter(|b| covers(s, b)) {
                (r, area) = (back, Some(b));
            }
        }
        if pb.settle && text_before {
            let seed = early.and_then(|v| v.iter().find(|(b, k, _)| (*b, *k) == (block, oi))).map(|(_, _, a)| a);
            (r, area) = settle_early(r, area, seed, top, |r| wrap_area(r, float, outline));
        }
        // Rounded up into the line before its paragraph on this page (a top-and-bottom object at
        // +0, the paragraph's top rounded down): Word moves that line below the object, so the
        // page is laid out again with the object known from the start, its area reaching the
        // line's bottom past the twip a line may end below a top-and-bottom object.
        let prev_end = pb.para_end.filter(|(pg, col, _)| *pg == pb.pages.len() && *col == pb.col).map(|(.., end)| end);
        let mut reaches_back = false;
        if snap
            && text_before
            && !early.is_some_and(|v| v.iter().any(|(b, k, _)| (*b, *k) == (block, oi)))
            && let Some(a) = area.as_mut().filter(|a| a.1 && a.2.is_none())
            && prev_end.is_some_and(|end| overlaps_line_before(r.y, top, end))
        {
            let reach = (a.0.y - r.y).max(0.0) + crate::para::TWIP_ROUNDING;
            a.0 = Rect { y: a.0.y - reach, h: a.0.h + reach, ..a.0 };
            reaches_back = true;
        }
        rects.insert(oi, r);
        // Above the paragraph, beside text laid out before it: the page is laid out again
        // with it known from the start (#2048).
        let above = area.as_ref().filter(|a| text_before && (a.0.y < top - 0.5 || reaches_back)).map(|a| (page, a.clone()));
        ctx.floats_above.insert((block, oi), above);
        // Its wrap area's slot in the page's areas and its bottom, for [`replace_from_first_line`].
        let slot = area.map(|area| {
            let b = area.0.bottom();
            let k = match early.and_then(|v| v.iter().position(|(b, k, _)| (*b, *k) == (block, oi))).filter(|k| *k < pb.seeded) {
                Some(k) => {
                    if let Some(slot) = pb.excl.get_mut(k) {
                        *slot = area;
                    }
                    k
                }
                None => {
                    let k = pb.excl.len();
                    pb.excl.push(area);
                    k
                }
            };
            (k, b)
        });
        areas.insert(oi, slot);
    }
    (rects, areas)
}

/// The wrap area slots [`place_anchored`] gives each placed float of a paragraph (by object
/// index): its index in the page's areas and its bottom, or None for one that takes no room.
type AreaSlots = HashMap<usize, Option<(usize, f32)>>;

/// Floats of [`anchor_floats`]'s paragraph placed above it with a negative offset from it, when a
/// wrapping object (a Top-and-Bottom frame, say) pushed its first line `lead` down: Word measures
/// them from where that line starts, so they are placed again that far down (#6567). Only down:
/// across each stays where it was placed. One whose wrap area would then reach the first line
/// stays where it was, as that line was laid out without it in the way; so does one that already
/// reaches the first line. Returns the top each one moved, positioned from its paragraph or line,
/// is now measured from (the pushed first line's paragraph top), by object index.
fn replace_from_first_line(
    ctx: &mut Ctx,
    pb: &mut PageBuilder,
    anchor: FloatAnchor,
    lead: f32,
    (rects, areas): (&mut HashMap<usize, Rect>, &AreaSlots),
) -> HashMap<usize, f32> {
    let mut pushed = HashMap::new();
    let FloatAnchor { p, block, y0, before, .. } = anchor;
    let (col_x, width) = (pb.col_x(), pb.col_w());
    let page = pb.pages.len().saturating_sub(1);
    let top = y0 - before;
    let text_before = top > pb.top + 0.5 || pb.col > 0;
    let frame = PageFrame { sect: pb.sect, margin_top: None, origin: (0.0, 0.0), number: pb.number, mirror: ctx.mirror };
    let line = y0 + lead - 0.5;
    for (oi, o) in p.objects.iter().enumerate() {
        let Some((_, _, float)) = floating(o) else { continue };
        let Some(&area) = areas.get(&oi) else { continue };
        let Some(&r) = rects.get(&oi) else { continue };
        if float.y < 0.0 && area.map_or(r.bottom(), |(_, b)| b) < line {
            // Only down: across it stays where it was placed (`settle_early` may have moved it).
            let moved = Rect { y: float_rect(Some(frame), (col_x, width), top + lead, r.w, r.h, float).y, ..r };
            // A wrap area moved onto the first line would cover text laid out without it.
            if area.is_some_and(|(_, b)| b + (moved.y - r.y) > line) {
                continue;
            }
            rects.insert(oi, moved);
            if !matches!(
                float.v_rel,
                Anchor::Page | Anchor::Margin | Anchor::TopMargin | Anchor::BottomMargin | Anchor::InsideMargin | Anchor::OutsideMargin
            ) {
                pushed.insert(oi, top + lead);
            }
            if let Some((k, _)) = area
                && let Some(slot) = pb.excl.get_mut(k)
            {
                slot.0.y += moved.y - r.y;
                let above = (text_before && slot.0.y < top - 0.5).then(|| (page, slot.clone()));
                ctx.floats_above.insert((block, oi), above);
            }
        }
    }
    pushed
}

/// Whether `float` is placed from its paragraph's top rounded to the nearest twip: positioned
/// down from its paragraph or line (`wp:positionV relativeFrom="paragraph"` / `"line"`, ECMA-376
/// Part 1 §20.4.3.5), not aligned, before Word 2013 layout (`compatibilityMode` below 15). Word
/// keeps the text's lines at full precision (Word-measured, mode 11; mode 15 keeps the exact top).
fn twip_snapped(compat_mode: u32, float: &Float) -> bool {
    compat_mode < wordcraft_doc::COMPAT_MODE_CURRENT && matches!(float.v_rel, Anchor::Paragraph | Anchor::Line) && float.v_align.is_none()
}

/// `y` (points) rounded to the nearest twip (1/20 pt).
fn to_twip(y: f32) -> f32 {
    if y.is_finite() { (y * 20.0).round() / 20.0 } else { y }
}

/// Whether a line of the text before a paragraph at `top`, ending at `end`, reaches below an
/// object starting at `obj_top` that its rounding moved up into that line: the line ends at the
/// paragraph's top or above it, more than a thousandth of a point but less than a twip below the
/// object's top.
fn overlaps_line_before(obj_top: f32, top: f32, end: f32) -> bool {
    end <= top + 0.001 && end > obj_top + 0.001 && end - obj_top < 0.05
}

/// For the floating objects of `p` placed relative to their line (`Anchor::Line`, ECMA-376
/// Part 1 §20.4.2.11) whose anchor is on a line after the first of its layout `pl`: how far
/// below the paragraph's top, above its space `before`, that line starts, `room` being the room
/// above its first line (its top border). Word measures such an object from the top of the line
/// holding its anchor; on the first line that is the paragraph's top, above the space before, as
/// for an object placed from the paragraph (Word for Mac 16, #3978).
pub(crate) fn line_drops(p: &Paragraph, pl: &ParaLayout, before: f32, room: f32) -> HashMap<usize, f32> {
    let mut drops = HashMap::new();
    let Some(first) = pl.lines.first().filter(|_| p.objects.iter().filter_map(floating).any(|(_, _, f)| f.v_rel == Anchor::Line)) else {
        return drops;
    };
    for line in pl.lines.iter().skip(1) {
        for k in line.c0..line.c1 {
            let Some(para::ClKind::Object(oi)) = pl.clusters.get(k).map(|c| c.kind) else { continue };
            if p.objects.get(oi).and_then(floating).is_some_and(|(_, _, f)| f.v_rel == Anchor::Line) {
                let drop = before + room + first.top.max(0.0) + (line.top - first.top);
                drops.insert(oi, wordcraft_geom::finite(drop).clamp(0.0, 31_680.0));
            }
        }
    }
    drops
}

pub(crate) fn body_wraps(ctx: &mut Ctx, pb: &PageBuilder) -> Vec<WrapArea> {
    let mut areas = footer_body_wraps(ctx, pb);
    areas.extend(header_frame_wraps(ctx, pb));
    areas.extend_from_slice(&pb.excl);
    areas
}

/// Where a paragraph's floating objects are positioned from, when they aren't placed already:
/// the box on its page, the column (left, width) and the paragraph's top. Also where offsets
/// relative to the column and paragraph start, for dragging.
#[derive(Clone, Copy)]
pub(crate) struct ObjFrame<'a> {
    pub(crate) page: Option<PageFrame<'a>>,
    pub(crate) col: (f32, f32),
    pub(crate) para_y: f32,
    /// A table's character formatting under the paragraph's (see `left_out_objects`).
    pub(crate) table_chr: Option<&'a CharProps>,
    /// Floats placed on the page from a header or footer cell (by object index, in page
    /// coordinates): their items go to [`Ctx::pin`].
    pub(crate) pinned: Option<&'a HashMap<usize, Rect>>,
    /// A body paragraph's floats that go on a later page or column than its first piece.
    pub(crate) late: Option<&'a LateFloats>,
}

/// Where a late float ([`LateFloats`]) was placed: its rect, the top it's positioned from, the
/// page and column, `(pages, col)`, whether it's drawn, and the bounds of its wrap area.
#[derive(Clone, Copy)]
pub(crate) struct LatePlace {
    pub(crate) rect: Rect,
    pub(crate) top: f32,
    pub(crate) spot: (usize, usize),
    pub(crate) drawn: bool,
    pub(crate) area: Option<Rect>,
}

/// A body paragraph's floating objects anchored on a later page than its first line
/// ([`late_floats`]): Word draws them there, positioned from where the paragraph continues
/// (#4250). Each is placed when the paragraph gets there, and drawn with that piece.
pub(crate) struct LateFloats {
    /// By object index, where it was placed, once it is.
    pub(crate) placed: HashMap<usize, Option<LatePlace>>,
    /// The page and column of the piece being placed.
    pub(crate) piece: (usize, usize),
    /// [`anchor_lines`], and the paragraph layout they're for.
    pub(crate) lines: Option<(Arc<ParaLayout>, Vec<Option<usize>>)>,
    /// Those a piece let go ([`LateFloats::release`]), and those it keeps all the same
    /// ([`LateFloats::keep_back`]): (piece, object index).
    pub(crate) held: Vec<((usize, usize), usize)>,
    pub(crate) kept: Vec<((usize, usize), usize)>,
    /// [`split_mark`], for [`anchor_lines`].
    pub(crate) split: bool,
}

impl LateFloats {
    pub(crate) fn new(late: &[usize], split: bool) -> Self {
        LateFloats { placed: late.iter().map(|oi| (*oi, None)).collect(), piece: (0, 0), lines: None, held: Vec::new(), kept: Vec::new(), split }
    }

    /// [`anchor_lines`] for `pl`.
    pub(crate) fn refresh(&mut self, p: &Paragraph, pl: &Arc<ParaLayout>) {
        if !self.lines.as_ref().is_some_and(|(of, _)| Arc::ptr_eq(of, pl)) {
            self.lines = Some((pl.clone(), anchor_lines(p, pl, self.split)));
        }
    }

    /// The line object `oi` goes with ([`anchor_lines`]).
    pub(crate) fn anchor(&self, oi: usize) -> Option<usize> {
        self.lines.as_ref().and_then(|(_, v)| v.get(oi).copied().flatten())
    }

    /// Those placed with this piece whose anchor line is past `end` after all (notes, widow
    /// control or a row kept together took lines [`fitting`] counted) wait for the next piece,
    /// their wrap areas out of `excl`. Whether there were any.
    pub(crate) fn release(&mut self, p: &Paragraph, pl: &Arc<ParaLayout>, end: usize, excl: &mut Vec<WrapArea>) -> bool {
        self.refresh(p, pl);
        let piece = self.piece;
        let out: Vec<usize> = self
            .placed
            .iter()
            .filter(|(oi, at)| at.is_some_and(|a| a.spot == piece && !a.drawn) && !self.kept.contains(&(piece, **oi)))
            .filter(|(oi, _)| self.anchor(**oi).is_some_and(|li| li >= end))
            .map(|(oi, _)| *oi)
            .collect();
        for oi in &out {
            if let Some(Some(a)) = self.placed.insert(*oi, None)
                && let Some(k) = a.area.and_then(|r| excl.iter().rposition(|w| w.0 == r))
            {
                excl.remove(k);
            }
            self.held.push((piece, *oi));
        }
        !out.is_empty()
    }

    /// Those this piece let go whose anchor line came back into `lines` without them (their own
    /// wrap pushed it on): kept with this piece after all, as before. Whether there were any.
    pub(crate) fn keep_back(&mut self, p: &Paragraph, pl: &Arc<ParaLayout>, lines: std::ops::Range<usize>) -> bool {
        self.refresh(p, pl);
        let piece = self.piece;
        let back: Vec<_> =
            self.held.iter().filter(|(pc, oi)| *pc == piece && self.anchor(*oi).is_some_and(|li| lines.contains(&li))).copied().collect();
        self.held.retain(|h| !back.contains(h));
        self.kept.extend(&back);
        !back.is_empty()
    }

    /// Those to place with this piece: not placed yet (nor let go by it), or placed for a column
    /// the paragraph then didn't go into, with their anchor line in `lines`, in order.
    pub(crate) fn due(&mut self, p: &Paragraph, pl: &Arc<ParaLayout>, lines: std::ops::Range<usize>) -> Vec<usize> {
        self.refresh(p, pl);
        let mut due: Vec<usize> = self
            .placed
            .iter()
            .filter(|(_, at)| at.is_none_or(|a| a.spot != self.piece && !a.drawn))
            .filter(|(oi, _)| !self.held.contains(&(self.piece, **oi)) && self.anchor(**oi).is_some_and(|li| lines.contains(&li)))
            .map(|(oi, _)| *oi)
            .collect();
        due.sort_unstable();
        due
    }

    /// Late float `oi` if it's drawn with this piece.
    pub(crate) fn here(&self, oi: usize) -> Option<LatePlace> {
        self.placed.get(&oi).copied().flatten().filter(|a| a.spot == self.piece && !a.drawn)
    }

    /// The lines holding the anchors of those drawn with this piece (an anchor right after a
    /// break is on the line after its [`anchor_lines`] one).
    pub(crate) fn lines_here(&self) -> Vec<usize> {
        self.placed.keys().filter(|oi| self.here(**oi).is_some()).filter_map(|oi| self.anchor(*oi)).flat_map(|li| [li, li + 1]).collect()
    }

    /// Those drawn with this piece are drawn.
    pub(crate) fn drew(&mut self) {
        let piece = self.piece;
        for a in self.placed.values_mut().flatten().filter(|a| a.spot == piece) {
            a.drawn = true;
        }
    }
}

/// What [`anchor_floats`] anchors: paragraph `p` (body block `block`) starting at `y0` with
/// `before` of space above it, its list `label`, the wrap areas to keep from `excl_mark` on, and
/// whether to `place` its floats.
#[derive(Clone, Copy)]
pub(crate) struct FloatAnchor<'a> {
    pub p: &'a Paragraph,
    pub block: usize,
    pub y0: f32,
    pub before: f32,
    pub excl_mark: usize,
    pub label: &'a Option<(String, Level)>,
    pub place: bool,
}

/// What [`place_objects`] places: the objects of paragraph `p` (layout `pl`, story `story` at
/// `path`) in `lines`, whose lines start at `origin`, in frame `at`; `depth` is the nesting.
#[derive(Clone, Copy)]
pub(crate) struct ObjectPlacement<'a> {
    pub story: StoryRef,
    pub path: &'a [u32],
    pub p: &'a Paragraph,
    pub pl: &'a ParaLayout,
    pub lines: (usize, usize),
    pub origin: (f32, f32),
    pub at: &'a ObjFrame<'a>,
    pub floats: &'a HashMap<usize, AnchoredFloat>,
    /// These lines hold the paragraph's own start: a later piece, even one holding line 0 after
    /// the rest of the paragraph was laid out again for another column (#2382), places no
    /// floating objects but its late ones.
    pub first_piece: bool,
    pub depth: usize,
}

/// The pictures, shapes and text boxes in lines `l0..l1` of paragraph `p` (story `story`, at
/// `path`), whose lines start at (x, y): floating ones drawn, every one's area (hit testing,
/// selection) and text boxes' text. Floating rects come from `floats` (by object index) or are
/// worked out from `at`. Returns what goes behind the text, and what goes in front.
pub(crate) fn place_objects(ctx: &mut Ctx, req: &ObjectPlacement) -> (Vec<Placed>, Vec<Placed>) {
    let ObjectPlacement { story, path, p, pl, lines: (l0, l1), origin: (x, y), at, floats, first_piece, depth } = *req;
    // Each object's items (behind the text, in front), with its stacking order: drawn lowest
    // first once all are placed, as Word stacks floating objects by `relativeHeight`, not by
    // their order in the paragraph. Inline objects and objects without one keep their order.
    let mut stack: Vec<(u32, Vec<Placed>, Vec<Placed>)> = Vec::new();
    // The highest order so far: an object without one (inserted here) stacks above the objects
    // before it, as the writer gives it the next order up on save.
    let mut z_top = 0u32;
    let Some(fl) = pl.lines.get(l0) else { return (Vec::new(), Vec::new()) };
    // Objects left out of the layout (hidden, or deleted in the final text) aren't placed. Worked
    // out for the first object this piece would draw, not up front: it walks the whole paragraph,
    // and each later piece of a long paragraph (one per page) paid that walk, with nothing of its
    // own to draw, so laying out a long paragraph holding a float was quadratic.
    let (doc, show_hidden, hide_deleted) = (ctx.doc, ctx.opts.show_hidden, ctx.hide_deleted);
    let mut left_out = None;
    // The paragraph's first piece draws its floating objects, whichever of its lines holds the
    // anchor, except those anchored on a later page (`at.late`): the piece there draws them
    // (#4250). Inline objects go with their own line.
    let first = first_piece && l0 == 0;
    let late = at.late.filter(|l| !l.placed.is_empty());
    // A later piece looks only at its own lines and those holding the anchors of the late floats
    // it draws, in order: walking every line of the paragraph for each piece made a paragraph of
    // many pages quadratic (#6757).
    let (piece, mut late_lines) =
        if first { (0..pl.lines.len(), Vec::new()) } else { (l0..l1.min(pl.lines.len()), late.map(LateFloats::lines_here).unwrap_or_default()) };
    late_lines.retain(|li| !piece.contains(li));
    late_lines.sort_unstable();
    late_lines.dedup();
    let (before, after) = late_lines.split_at(late_lines.partition_point(|li| *li < piece.start));
    for li in before.iter().copied().chain(piece).chain(after.iter().copied()) {
        crate::work::steps(1);
        let in_piece = (l0..l1).contains(&li);
        let Some(line) = pl.lines.get(li) else { continue };
        for k in line.c0..line.c1 {
            let Some(c) = pl.clusters.get(k) else { continue };
            let para::ClKind::Object(oi) = c.kind else { continue };
            let Some(obj) = p.objects.get(oi) else { continue };
            let Some((w, h, float)) = obj.frame() else { continue };
            let floating = float.wrap != Wrap::Inline;
            let is_late = floating && late.is_some_and(|l| l.placed.contains_key(&oi));
            let late_here = late.and_then(|l| l.here(oi)).filter(|_| floating);
            let skip = if is_late {
                late_here.is_none()
            } else if floating {
                !first
            } else {
                !in_piece
            };
            if skip {
                continue;
            }
            if left_out.get_or_insert_with(|| left_out_objects(doc, p, at.table_chr, show_hidden, hide_deleted))(oi) {
                continue;
            }
            let pinned = at.pinned.and_then(|m| m.get(&oi)).copied().filter(|_| floating);
            let (rect, origin_y) = if let Some(r) = pinned {
                (r, at.para_y)
            } else if let Some(l) = late_here {
                (l.rect, l.top)
            } else if floating {
                match floats.get(&oi) {
                    Some(placed) => (placed.rect, placed.pushed_origin.unwrap_or(at.para_y)),
                    None => {
                        // Not placed already (web view, outline): one placed from a later line starts there.
                        let drop = match pl.lines.first() {
                            Some(first) if li > 0 && float.v_rel == Anchor::Line => (line.top - first.top).max(0.0),
                            _ => 0.0,
                        };
                        let w = placed_width(ctx, obj, w);
                        let h = ctx.float_height(obj, w, h);
                        (float_rect(at.page, at.col, at.para_y + drop, w, h, float), at.para_y)
                    }
                }
            } else {
                let cx = x + line.cl_left(k).unwrap_or(0.0);
                let modern = ctx.doc.settings.compat_mode >= wordcraft_doc::COMPAT_MODE_CURRENT;
                let r = display::inline_rect(Some(obj), cx, y + (line.baseline - fl.top), c.adv, (c.obj_h, c.obj_d), pl.rule_room(line, k), modern);
                (r, at.para_y)
            };
            let (mut behind, mut front) = (Vec::new(), Vec::new());
            let layer = if float.wrap == Wrap::BehindText { &mut behind } else { &mut front };
            // Floating ones are drawn here; inline ones with their line.
            if floating {
                layer.extend(float_items(obj, rect, (Spin::default(), Point::default()), story, path, c.start));
            }
            let text_box = match obj {
                InlineObject::Shape { story: Some(id), .. }
                    if !text_hidden(obj) && ctx.doc.parts.get(id).is_some_and(|p| p.kind == wordcraft_doc::PartKind::TextBox) =>
                {
                    Some(*id)
                }
                InlineObject::Group { picture_fill: true, .. } => framing_text_box(ctx.doc, obj, rect),
                _ => None,
            };
            // A box linked from another shows (and edits) that box's story.
            let shown = text_box.map(|id| textbox::shown_story(ctx, id));
            // Its text (a group: its text boxes', each where the group's turn carries it), unless
            // the box budget says no (a box inside itself, too deep, too many). Group and member
            // spins also turn the text a quarter turn; upright text stays upright, and shape flips
            // don't mirror the lettering.
            let centre = Point::new(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
            // Each with the shape holding it, whose text rectangle it is set in.
            let boxes: Vec<(u32, Rect, Spin, &InlineObject)> = match obj {
                InlineObject::Group { .. } => group_members(obj, rect)
                    .into_iter()
                    .filter_map(|(r, c)| {
                        c.text_box()
                            .filter(|_| !text_hidden(c))
                            .filter(|id| ctx.doc.parts.get(id).is_some_and(|p| p.kind == wordcraft_doc::PartKind::TextBox))
                            .map(|id| {
                                (
                                    id,
                                    carried(r, float.spin(), centre),
                                    c.frame().map_or(Spin::default(), |(_, _, f)| f.spin()).within(float.spin()),
                                    c,
                                )
                            })
                    })
                    .collect(),
                _ => text_box.map(|id| (id, rect, float.spin(), obj)).into_iter().collect(),
            };
            // A group's text boxes are where a click edits their text (#6027): kept on the
            // group's area, relative to it so they move with it. A group read from a text box
            // filled with a picture is that text box (`text_box` above), and a text box laid
            // over a picture of its own frame (such a text box's layers, grouped) is taken with
            // its group.
            let group_boxes = match obj {
                InlineObject::Group { picture_fill: true, .. } if text_box.is_some() => Vec::new(),
                InlineObject::Group { .. } => {
                    let framed = picture_framed_text_boxes(obj, rect);
                    boxes
                        .iter()
                        .filter(|(id, ..)| !framed.contains(id))
                        .map(|&(id, r, ..)| (Rect::new(r.x - rect.x, r.y - rect.y, r.w, r.h), textbox::shown_story(ctx, id)))
                        .collect()
                }
                _ => Vec::new(),
            };
            front.push(Placed::Object {
                rect,
                spin: float.spin(),
                story,
                path: Path(path.to_vec()),
                off: c.start,
                text_box: shown,
                wrap: float.wrap,
                origin: Point::new(at.col.0, origin_y),
                group_boxes,
            });
            for (id, rect, spin, shape) in boxes {
                let upright = ctx.doc.parts.get(&id).is_some_and(|part| part.body.upright);
                // Upright text in a box turned about a quarter turn runs across the box's turned
                // bounds, as the page shows them.
                let text_rect = if upright { upright_text_rect(rect, spin) } else { rect };
                // The shape's text rectangle at the size its text is set in.
                let inset = crate::ctx::shape_text_insets_in(shape, text_rect.w, text_rect.h);
                let mut items = textbox::box_items(ctx, id, text_rect, inset, depth);
                let layer = if float.wrap == Wrap::BehindText { &mut behind } else { &mut front };
                if !upright {
                    turn_box_text(&mut items, rect, spin);
                }
                layer.extend(items);
            }
            // Placed on the page from a header or footer cell: drawn with the header, once.
            if pinned.is_some() {
                if let Some(pin) = ctx.pin.as_mut()
                    && pin.seen.insert((path.to_vec(), c.start))
                {
                    pin.behind.extend(behind);
                    pin.front.extend(front);
                    if let Some(area @ (_, true, ..)) = wrap_area(rect, float, None) {
                        pin.top_bottom.push(area);
                    }
                }
                continue;
            }
            let z = if floating && float.z > 0 {
                z_top = z_top.max(float.z);
                float.z
            } else {
                z_top
            };
            stack.push((z, behind, front));
        }
    }
    // Stable: equal orders (none given) keep the paragraph's order.
    stack.sort_by_key(|(z, _, _)| *z);
    let (mut behind, mut front) = (Vec::new(), Vec::new());
    for (_, b, f) in stack {
        behind.extend(b);
        front.extend(f);
    }
    (behind, front)
}

/// The wrap areas for a paragraph laid out against `rel` (relative to its top) whose lines from the
/// one at `t` (relative to its top) on go into the column starting at `x0`, that line at `y` on
/// the page, which has the wrap areas `excl` (#1374). The areas the lines before were broken
/// around end at `t`; the column's start there (one reaching above `t` with an outline keeps its
/// whole outline, so it may change a line before, and the paragraph is then not broken again).
/// Areas well clear of the column (outside `-width..2 * width`, room for negative indents) can't
/// touch its lines and are left out. With `start`, the areas the paragraph started with, above
/// `t`, are kept in the paragraph's first column and its own x: the wrap relay lays the lines
/// before the resume out for the same column they are in again, while a width relay lays them out
/// for the new column and places only the resume on, so those areas would only wrap the resumed
/// lines around objects that are not in their column (#2382).
pub(crate) fn continued_exclusions(
    rel: &[para::Exclusion],
    excl: &[WrapArea],
    x0: f32,
    y: f32,
    t: f32,
    width: f32,
    start: bool,
) -> Vec<para::Exclusion> {
    let here = rel_exclusions(excl, x0, y - t, 0.0).into_iter().filter(|e| e.bottom > t && e.right > -width && e.left < 2.0 * width).map(|e| {
        if e.top <= t && e.contour.is_none() {
            // The line ending at `t` is placed already (on the page or column before). A
            // table's inclusive top-contact rule must not move that line while the tail
            // is laid out again.
            para::Exclusion { top: t + if e.table { 0.02 } else { 0.0 }, ..e }
        } else {
            e
        }
    });
    if !start {
        return here.collect();
    }
    let before = rel.iter().filter(|e| e.top < t).map(|e| para::Exclusion { bottom: e.bottom.min(t), ..e.clone() });
    before.chain(here).collect()
}

/// Is an object floating (not laid out inline)?
pub fn is_floating(o: &InlineObject) -> bool {
    o.is_floating()
}
