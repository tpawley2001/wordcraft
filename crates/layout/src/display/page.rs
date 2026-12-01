use super::glyphs::{Authors, upright_east_asian};
use super::lines::{LineRender, lines, lines_apart};
use super::objects::{ShapeLook, effects_in, graphic_draws, object_draws, shape_draws, spun};
use super::options::{DisplayOptions, Hidden, MarkupOptions};
use super::paint::Stroke;
use super::{
    BezPath, Border, BorderStyle, ChangeBar, Document, Draw, HashMap, InlineObject, LineEnd, Page, Placed, Rect, Rgb, Spin, StoryRef, TextDirection,
    Underline,
};

/// Colour of moved text (both ends of a tracked move).
pub const MOVE_COLOR: Rgb = Rgb(0x1A, 0x7F, 0x37);

/// Colour for revisions by author index.
pub fn revision_color(i: u32) -> Rgb {
    const C: [Rgb; 6] =
        [Rgb(0xB0, 0x1E, 0x8F), Rgb(0x1E, 0x6E, 0xB0), Rgb(0x2E, 0x8B, 0x3E), Rgb(0xC0, 0x5A, 0x10), Rgb(0x70, 0x3C, 0xB0), Rgb(0x0E, 0x7C, 0x86)];
    C.get(i as usize % C.len()).copied().unwrap_or(C[0])
}

/// The stroke an underline of style `u` is drawn with. A double underline's stroke carries its
/// lines' thickness, which comes from the font (`lines::underline_line`); this one is a stand-in.
pub(super) fn stroke_of(u: Underline) -> Stroke {
    match u {
        Underline::Dotted | Underline::DottedHeavy => Stroke::UnderlineDotted,
        Underline::Dash | Underline::DashedHeavy => Stroke::UnderlineDash,
        Underline::DashLong | Underline::DashLongHeavy => Stroke::UnderlineDashLong,
        Underline::DotDash | Underline::DashDotHeavy => Stroke::UnderlineDotDash,
        Underline::DotDotDash | Underline::DashDotDotHeavy => Stroke::UnderlineDotDotDash,
        Underline::Double => Stroke::UnderlineDouble { line: 250 },
        Underline::Wave => Stroke::UnderlineWave,
        Underline::WavyHeavy => Stroke::UnderlineWavyHeavy,
        Underline::DoubleWave => Stroke::UnderlineDoubleWave,
        Underline::None | Underline::Single | Underline::Words | Underline::Thick => Stroke::Solid,
    }
}

/// Draw items for a page.
pub fn page_display(doc: &Document, page: &Page, opts: &DisplayOptions) -> Vec<Draw> {
    let mut out = Vec::new();
    let (ha, ba) = dimming(opts);
    let authors = Authors::new(doc, page);
    stories_display(doc, &[&page.header[..], &page.footer[..]], None, opts, &authors, ha, &mut out);
    let items = body_items(page, opts);
    stories_display(doc, &[items], None, opts, &authors, ba, &mut out);
    body_change_bars(doc, page, items, opts, ba, &mut out);
    if opts.picture_placeholders {
        out = picture_placeholders(out, 0);
    }
    out
}

/// Colour of a picture placeholder's outline (Show picture placeholders).
const PICTURE_PLACEHOLDER_COLOR: Rgb = Rgb(0x80, 0x80, 0x80);

/// Deepest nesting of turned, rotated and clipped groups searched for pictures.
const MAX_PLACEHOLDER_DEPTH: usize = 32;

/// `draws` with every picture swapped for a thin outline of its rectangle, inside rotated,
/// clipped and turned groups too (Show picture placeholders).
fn picture_placeholders(draws: Vec<Draw>, depth: usize) -> Vec<Draw> {
    if depth > MAX_PLACEHOLDER_DEPTH {
        return draws;
    }
    let mut out = Vec::with_capacity(draws.len());
    for d in draws {
        match d {
            Draw::Image { rect, .. } => {
                let (x0, y0, x1, y1) = (rect.x, rect.y, rect.right(), rect.bottom());
                for (a, b) in [((x0, y0), (x1, y0)), ((x1, y0), (x1, y1)), ((x1, y1), (x0, y1)), ((x0, y1), (x0, y0))] {
                    out.push(Draw::Line {
                        x0: a.0,
                        y0: a.1,
                        x1: b.0,
                        y1: b.1,
                        width: 0.75,
                        color: PICTURE_PLACEHOLDER_COLOR,
                        stroke: Stroke::Solid,
                        alpha: 1.0,
                        text_bg: None,
                    });
                }
            }
            Draw::Turned { x, y, turn, items } => out.push(Draw::Turned { x, y, turn, items: picture_placeholders(items, depth + 1) }),
            Draw::Rotated { cx, cy, spin, items } => out.push(Draw::Rotated { cx, cy, spin, items: picture_placeholders(items, depth + 1) }),
            Draw::Clip { rect, items } => out.push(Draw::Clip { rect, items: picture_placeholders(items, depth + 1) }),
            Draw::Figure { alt, kind, draws } => out.push(Draw::Figure { alt, kind, draws: picture_placeholders(draws, depth + 1) }),
            other => out.push(other),
        }
    }
    out
}

/// A page's draw items one placed item at a time, for a caller that draws and tags each item on
/// its own (the PDF export). What every item shares, the revision authors' colours and the cells
/// cut off at their edge, is worked out once for the page, not once for every item as calling
/// [`page_display`] with each would (#3866).
pub struct ItemDisplay<'a> {
    doc: &'a Document,
    page: &'a Page,
    authors: Authors<'a>,
    clips: Clips,
    warps: Vec<PageWarp<'a>>,
    /// The page's text boxes (see [`text_frames`]): a turned one's lines are drawn turned.
    turned: Vec<(u32, Rect, Spin)>,
}

/// A warped text box on a page, for [`ItemDisplay`]: its story, frame and warp, and its story's
/// lines in the same item list (the header, footer or body), in page order.
struct PageWarp<'a> {
    id: u32,
    rect: Rect,
    warp: BoxWarp,
    lines: Vec<&'a Placed>,
}

impl<'a> ItemDisplay<'a> {
    pub fn new(doc: &'a Document, page: &'a Page) -> Self {
        let cells: Vec<Placed> =
            page.header.iter().chain(&page.footer).chain(&page.items).filter(|c| matches!(c, Placed::Cell { clip: true, .. })).cloned().collect();
        // Warped boxes, found in each list on its own as `page_display` does: a box's lines are
        // drawn bent together, so the item-by-item path needs the whole box, not one line (#3866).
        let warps = [&page.header[..], &page.footer[..], &page.items[..]]
            .into_iter()
            .flat_map(|items| {
                warped_boxes(doc, items).into_iter().map(move |(id, rect, warp)| PageWarp { id, rect, warp, lines: story_lines(items, id) })
            })
            .collect();
        let turned = [&page.items, &page.header, &page.footer].into_iter().flat_map(|items| text_frames(items, None)).collect();
        ItemDisplay { doc, page, authors: Authors::new(doc, page), clips: clipped_cells(&cells), warps, turned }
    }

    /// The draw items of `it` alone, as [`page_display`] gives them for a page holding just it
    /// (and, for a line in a clipped cell, the cell's clip). `it` is an item of the page this
    /// display was made for, or a copy of one: a warped box's lines are matched by value.
    pub fn draws(&self, it: &Placed, opts: &DisplayOptions) -> Vec<Draw> {
        let mut out = Vec::new();
        let straight = straight_objects(&[&self.page.items, &self.page.header, &self.page.footer], opts.straight_text_box);
        let it = &*straightened(it, &straight);
        let items = std::slice::from_ref(it);
        let (_, ba) = dimming(opts);
        if let Some(w) = self.warp_of(it, opts) {
            // The box's text is drawn bent, once, where its first line outside a clipped cell is
            // (as `page_display` does: lines in a clipped cell are drawn flat in their clip); its
            // other lines draw nothing.
            let hidden = opts.hide_object.as_ref().is_some_and(|p| Hidden::new(self.doc, p).hides(it));
            if !hidden && w.lines.iter().find(|l| !self.in_clip(l, opts)).is_some_and(|f| same_line(f, it)) {
                let input = WarpedText { doc: self.doc, lines: &w.lines, rect: w.rect, warp: &w.warp, opts, authors: &self.authors, alpha: ba };
                warped_text(input, &mut out);
            }
        } else {
            stories_display(self.doc, &[items], Some(&self.clips), opts, &self.authors, ba, &mut out);
        }
        // A line of a turned text box turns with it (as `stories_display` turns them on a page).
        if let Some((_, rect, spin)) = self.turn_of(it, opts) {
            let mut turned = Vec::new();
            spun(*spin, *rect, std::mem::take(&mut out), &mut turned);
            out = turned;
        }
        body_change_bars(self.doc, self.page, items, opts, ba, &mut out);
        out
    }

    /// The warped box whose text `it` is a line of, unless the line is cut off by a clipped cell
    /// (which `stories_display` draws flat, in its clip, before looking for warps).
    fn warp_of(&self, it: &Placed, opts: &DisplayOptions) -> Option<&PageWarp<'a>> {
        let Placed::Lines { story: StoryRef::Part(id), .. } = it else { return None };
        if self.warps.is_empty() || self.in_clip(it, opts) {
            return None;
        }
        self.warps.iter().find(|w| w.id == *id && w.lines.iter().any(|l| same_line(l, it)))
    }

    /// Whether line `it` is drawn on its own in a clipped cell's clip, as `stories_display` draws
    /// it: in a clipped cell and not in a turned text box (whose lines are drawn together).
    fn in_clip(&self, it: &Placed, opts: &DisplayOptions) -> bool {
        let Placed::Lines { story, path, .. } = it else { return false };
        cell_clip(&self.clips, *story, &path.0).is_some() && self.turn_of(it, opts).is_none()
    }

    /// The turned text box line `it` was laid out in, unless that box is drawn straight (being edited).
    fn turn_of(&self, it: &Placed, opts: &DisplayOptions) -> Option<&(u32, Rect, Spin)> {
        turned_frame(&self.turned, it).and_then(|k| self.turned.get(k)).filter(|(id, ..)| opts.straight_text_box != Some(*id))
    }
}

/// Whether `a` and `b` are the same line run of a text box story: the same story, paragraph path
/// and lines, so a copy of a page item matches the page's own.
fn same_line(a: &Placed, b: &Placed) -> bool {
    match (a, b) {
        (
            Placed::Lines { story: StoryRef::Part(ia), path: pa, l0: a0, l1: a1, .. },
            Placed::Lines { story: StoryRef::Part(ib), path: pb, l0: b0, l1: b1, .. },
        ) => ia == ib && pa == pb && a0 == b0 && a1 == b1,
        _ => false,
    }
}

/// The lines of text box story `id` among `items`, in order.
fn story_lines(items: &[Placed], id: u32) -> Vec<&Placed> {
    items.iter().filter(|i| matches!(i, Placed::Lines { story: StoryRef::Part(s), .. } if *s == id)).collect()
}

/// A page's draw items as two layers, its headers and footers then its body, each at full
/// strength with the opacity to draw it at. A dimmed layer is faded as one picture, as Word dims
/// it: where its lines or fills overlap (a table's borders meeting) they don't darken each other.
pub fn page_layers(doc: &Document, page: &Page, opts: &DisplayOptions) -> [(f32, Vec<Draw>); 2] {
    let (ha, ba) = dimming(opts);
    let (mut hf, mut body) = (Vec::new(), Vec::new());
    let authors = Authors::new(doc, page);
    stories_display(doc, &[&page.header[..], &page.footer[..]], None, opts, &authors, 1.0, &mut hf);
    let items = body_items(page, opts);
    stories_display(doc, &[items], None, opts, &authors, 1.0, &mut body);
    body_change_bars(doc, page, items, opts, 1.0, &mut body);
    if opts.picture_placeholders {
        hf = picture_placeholders(hf, 0);
        body = picture_placeholders(body, 0);
    }
    [(ha, hf), (ba, body)]
}

/// The page's body items to draw: all of them, or with [`DisplayOptions::hide_body`] only the
/// page borders its section gives it (always the page's first items).
fn body_items<'p>(page: &'p Page, opts: &DisplayOptions) -> &'p [Placed] {
    if !opts.hide_body {
        return &page.items;
    }
    let n = page.items.iter().take(page.borders).take_while(|it| matches!(it, Placed::Rule { .. })).count();
    page.items.get(..n).unwrap_or_default()
}

/// The opacity of the headers/footers and of the body.
fn dimming(opts: &DisplayOptions) -> (f32, f32) {
    let a = |dim: bool| if dim { 0.45 } else { 1.0 };
    (a(opts.dim_header), a(opts.dim_body))
}

fn body_change_bars(doc: &Document, page: &Page, items: &[Placed], opts: &DisplayOptions, alpha: f32, out: &mut Vec<Draw>) {
    if opts.forms_data_only {
        return;
    }
    let kinds = opts.revisions.insertions_deletions || opts.revisions.formatting;
    if opts.simple_markup {
        // Simple Markup: a red bar beside every changed line, wherever Changed lines are set
        // (outside when they are off), and an icon in the margin for each comment.
        let mut m = opts.revisions.clone();
        if m.changed_lines == ChangeBar::None {
            m.changed_lines = ChangeBar::Outside;
        }
        m.changed_lines_color = Some(SIMPLE_MARKUP_BAR);
        if kinds {
            change_bars(doc, page, items, &m, alpha, out);
        }
        if m.comments {
            comment_icons(doc, page, items, alpha, out);
        }
    } else if opts.markup && kinds && opts.revisions.changed_lines != ChangeBar::None {
        change_bars(doc, page, items, &opts.revisions, alpha, out);
    }
}

/// The colour of Simple Markup's bars beside changed lines.
pub const SIMPLE_MARKUP_BAR: Rgb = Rgb(0xFF, 0x00, 0x00);

/// The colour of Simple Markup's comment icon.
const COMMENT_ICON: Rgb = Rgb(0x60, 0x60, 0x60);

/// Simple Markup's comment icons: a small speech bubble in the right margin beside each body line
/// where a comment starts, instead of the comment's balloon.
fn comment_icons(doc: &Document, page: &Page, items: &[Placed], alpha: f32, out: &mut Vec<Draw>) {
    let x = page.body.right() + 6.0;
    for it in items {
        let Placed::Lines { story, path, para: pl, l0, l1, y, turn, .. } = it else { continue };
        if turn.is_turned() {
            continue;
        }
        let Some(para) = doc.para(*story, path) else { continue };
        let starts: Vec<usize> = para
            .objects_with_offsets()
            .filter(|(_, o)| matches!(o, InlineObject::CommentStart { id } if doc.comments.contains_key(id)))
            .map(|(off, _)| off)
            .collect();
        if starts.is_empty() {
            continue;
        }
        let Some(first) = pl.lines.get(*l0) else { continue };
        // The line each comment starts on: the last line of the paragraph starting at or before it.
        let start_of = |li: usize| pl.lines.get(li).and_then(|l| pl.clusters.get(l.c0)).map_or(usize::MAX, |c| c.start);
        let mut lines: Vec<usize> = starts.iter().map(|&o| (0..pl.lines.len()).rev().find(|&li| start_of(li) <= o).unwrap_or(0)).collect();
        lines.dedup();
        // Only those placed here: the rest of the paragraph may be on another page.
        for li in lines.into_iter().filter(|li| (*l0..*l1).contains(li)) {
            let Some(line) = pl.lines.get(li) else { continue };
            comment_icon(x, y + (line.top - first.top) + 1.0, alpha, out);
        }
    }
}

/// A speech bubble 10 pt wide and 8 pt high with its tail at the bottom left, its top left at (x, y).
fn comment_icon(x: f32, y: f32, alpha: f32, out: &mut Vec<Draw>) {
    let (w, h) = (10.0, 7.0);
    let pts = [(x, y), (x + w, y), (x + w, y + h), (x + 4.0, y + h), (x + 1.5, y + h + 2.5), (x + 2.0, y + h), (x, y + h), (x, y)];
    for pair in pts.windows(2) {
        let [(x0, y0), (x1, y1)] = pair else { continue };
        out.push(Draw::Line { x0: *x0, y0: *y0, x1: *x1, y1: *y1, width: 0.75, color: COMMENT_ICON, stroke: Stroke::Solid, alpha, text_bg: None });
    }
}

/// Draw items for the placed items of `stories`, faded by `a`.
/// `shared` gives the page's clipped cells when the caller worked them out already.
fn stories_display(
    doc: &Document,
    stories: &[&[Placed]],
    shared: Option<&Clips>,
    opts: &DisplayOptions,
    authors: &Authors,
    a: f32,
    out: &mut Vec<Draw>,
) {
    let hidden = opts.hide_object.as_ref().map(|p| Hidden::new(doc, p));
    let straight = straight_objects(stories, opts.straight_text_box);
    for items in stories {
        let warps = warped_boxes(doc, items);
        let frames = text_frames(items, opts.straight_text_box);
        let boxes = text_frames(items, None);
        let mut spun_frames: Vec<usize> = Vec::new();
        let own;
        let clips = match shared {
            Some(c) => c,
            None => {
                own = clipped_cells(items);
                &own
            }
        };
        let mut done: Vec<u32> = Vec::new();
        for it in items.iter() {
            let it = &*straightened(it, &straight);
            // The object being dragged is drawn by its preview instead: leave it out here.
            if hidden.as_ref().is_some_and(|h| h.hides(it)) {
                continue;
            }
            // A line in a clipped cell is drawn in its clip; in a turned text box, with the box's
            // other lines (clipped there), so it is drawn once.
            if let Placed::Lines { story, path, para, l0, l1, x, y, turn } = it
                && let Some((rect, outer)) = cell_clip(clips, *story, &path.0)
                && turned_frame(&frames, it).is_none()
            {
                let mut inner = Vec::new();
                if outer && !turn.is_turned() && !opts.forms_data_only && !(opts.hide_drawings && is_drawing(doc, it)) {
                    // A line of a nested table clipped by the cell around it: Word cuts its text at
                    // that cell's sides but not its inline pictures, which run on past them
                    // (measured in Word for Windows). They are still cut at its top and bottom.
                    let mut objects = Vec::new();
                    let input =
                        LineRender { doc, story: *story, path, pl: para, range: *l0..*l1, origin: (*x, *y), opts, authors, alpha: a, down: false };
                    lines_apart(input, &mut inner, &mut objects);
                    out.push(Draw::Clip { rect, items: inner });
                    if !objects.is_empty() {
                        out.push(Draw::Clip { rect: Rect::new(rect.x - 4000.0, rect.y, rect.w + 8000.0, rect.h), items: objects });
                    }
                } else {
                    item(doc, it, opts, authors, a, &mut inner);
                    out.push(Draw::Clip { rect, items: inner });
                }
                continue;
            }
            match it {
                Placed::Lines { story: StoryRef::Part(id), .. } if warps.iter().any(|(w, ..)| w == id) => {
                    // A warped text box's lines are drawn together, bent, where its first one is.
                    if done.contains(id) {
                        continue;
                    }
                    done.push(*id);
                    if let Some((_, rect, warp)) = warps.iter().find(|(w, ..)| w == id) {
                        let lines = story_lines(items, *id);
                        warped_text(WarpedText { doc, lines: &lines, rect: *rect, warp, opts, authors, alpha: a }, out);
                    }
                }
                _ => match turned_frame(&frames, it) {
                    // A turned text box's lines are drawn together, turned with it about its
                    // centre, where its first one is. Linked boxes show one story: each line goes
                    // with the box it was laid out in.
                    Some(k) => {
                        if spun_frames.contains(&k) {
                            continue;
                        }
                        spun_frames.push(k);
                        if let Some((_, rect, spin)) = frames.get(k) {
                            let mut inner = Vec::new();
                            for line in items.iter().filter(|i| turned_frame(&frames, i) == Some(k)) {
                                if let Placed::Lines { story, path, .. } = line
                                    && let Some((rect, _)) = cell_clip(clips, *story, &path.0)
                                {
                                    let mut clipped = Vec::new();
                                    item(doc, line, opts, authors, a, &mut clipped);
                                    inner.push(Draw::Clip { rect, items: clipped });
                                } else {
                                    item(doc, line, opts, authors, a, &mut inner);
                                }
                            }
                            super::objects::spun(*spin, *rect, inner, out);
                        }
                    }
                    // An unturned text box cuts its text off at its edges, as Word does: an
                    // inline picture wider than the box keeps its size and is clipped there.
                    None => match box_clip(&boxes, it) {
                        Some(rect) => {
                            let mut inner = Vec::new();
                            item(doc, it, opts, authors, a, &mut inner);
                            if inner.iter().any(|d| sticks_out(d, rect)) {
                                out.push(Draw::Clip { rect, items: inner });
                            } else {
                                out.extend(inner);
                            }
                        }
                        None => item(doc, it, opts, authors, a, out),
                    },
                },
            }
        }
    }
}

/// The text boxes among `items`: the story each shows, its frame (unturned) and how its text
/// turns with it (not at all for most; see [`crate::box_text_spin`]). Linked boxes all show the
/// first box's story, so a story can have several frames. The story `straight` (being edited) is
/// drawn straight: its frames don't turn their text.
fn text_frames(items: &[Placed], straight: Option<u32>) -> Vec<(u32, Rect, Spin)> {
    items
        .iter()
        .filter_map(|it| {
            let Placed::Object { rect, spin, text_box: Some(id), .. } = it else { return None };
            let text = if straight == Some(*id) { Spin::default() } else { crate::box_text_spin(*spin) };
            Some((*id, *rect, text))
        })
        .collect()
}

/// The text box objects among `lists` that show story `straight` (being edited, so drawn
/// straight): their anchors, which their shapes name (see [`Placed::Shape`]'s `object`).
fn straight_objects(lists: &[&[Placed]], straight: Option<u32>) -> Vec<wordcraft_doc::Pos> {
    let Some(id) = straight else { return Vec::new() };
    lists
        .iter()
        .flat_map(|items| items.iter())
        .filter_map(|it| match it {
            Placed::Object { story, path, off, text_box: Some(t), .. } if *t == id => {
                Some(wordcraft_doc::Pos { story: *story, path: path.clone(), off: *off })
            }
            _ => None,
        })
        .collect()
}

/// `it` as drawn while the text boxes anchored at `straight` are edited: the shape of one of
/// them unturned (its text is unturned by [`text_frames`]); anything else as it is.
fn straightened<'a>(it: &'a Placed, straight: &[wordcraft_doc::Pos]) -> std::borrow::Cow<'a, Placed> {
    match it {
        Placed::Shape { object: Some(o), spin, .. } if !spin.is_identity() && straight.contains(o) => {
            let mut flat = it.clone();
            if let Placed::Shape { spin, .. } = &mut flat {
                *spin = Spin::default();
            }
            std::borrow::Cow::Owned(flat)
        }
        _ => std::borrow::Cow::Borrowed(it),
    }
}

/// Which of `frames` the text box line `it` was laid out in, if that frame is turned: of the
/// frames showing its story, the one it is in (or nearest, for a line on an edge).
fn turned_frame(frames: &[(u32, Rect, Spin)], it: &Placed) -> Option<usize> {
    let k = nearest_frame(frames, it)?;
    frames.get(k).is_some_and(|(.., spin)| !spin.is_identity()).then_some(k)
}

/// The frame among `frames` a text box line `it` was laid out in: the nearest of its story's.
fn nearest_frame(frames: &[(u32, Rect, Spin)], it: &Placed) -> Option<usize> {
    let Placed::Lines { story: StoryRef::Part(id), x, y, .. } = it else { return None };
    let away = |r: &Rect| {
        let dx = (r.x - x).max(x - r.right()).max(0.0);
        let dy = (r.y - y).max(y - r.bottom()).max(0.0);
        dx * dx + dy * dy
    };
    frames.iter().enumerate().filter(|(_, (s, ..))| s == id).min_by(|(_, (_, a, _)), (_, (_, b, _))| away(a).total_cmp(&away(b))).map(|(k, _)| k)
}

/// Whether `d` draws a picture or shape reaching past `frame` (a text box's): only then is its
/// line clipped, so text that fits draws as it did.
fn sticks_out(d: &Draw, frame: Rect) -> bool {
    match d {
        Draw::Image { rect, .. } | Draw::Shape { rect, .. } => {
            rect.x < frame.x - 0.5 || rect.y < frame.y - 0.5 || rect.right() > frame.right() + 0.5 || rect.bottom() > frame.bottom() + 0.5
        }
        Draw::Figure { draws: items, .. } | Draw::Rotated { items, .. } | Draw::Turned { items, .. } => items.iter().any(|d| sticks_out(d, frame)),
        _ => false,
    }
}

/// The area to clip text box line `it` to: its box's frame, when the box is not turned (`frames`
/// from [`text_frames`] with nothing drawn straight). Word cuts a box's text off at its edges.
fn box_clip(frames: &[(u32, Rect, Spin)], it: &Placed) -> Option<Rect> {
    let (_, rect, spin) = frames.get(nearest_frame(frames, it)?)?;
    (spin.is_identity() && rect.w.is_finite() && rect.h.is_finite()).then_some(*rect)
}

/// One object drawn alone, as its page draws it: the picture, shape or group `o` in `rect` (its
/// unturned frame) and the text of the text box story `text_box` on `page`. A dragged object's
/// preview, which mustn't show what was behind it (#1010).
pub fn object_display(doc: &Document, page: &Page, o: &InlineObject, rect: Rect, text_box: Option<u32>, opts: &DisplayOptions) -> Vec<Draw> {
    let mut out = Vec::new();
    object_draws(o, rect, Spin::default(), 1.0, opts, &mut out);
    let Some(id) = text_box else { return out };
    let authors = Authors::new(doc, page);
    for items in [&page.items, &page.header, &page.footer] {
        let lines = story_lines(items, id);
        match warped_boxes(doc, items).into_iter().find(|(w, ..)| *w == id) {
            Some((_, rect, warp)) if !lines.is_empty() => {
                warped_text(WarpedText { doc, lines: &lines, rect, warp: &warp, opts, authors: &authors, alpha: 1.0 }, &mut out)
            }
            _ => lines.into_iter().for_each(|it| item(doc, it, opts, &authors, 1.0, &mut out)),
        }
    }
    out
}

/// The cells among `items` whose content is cut off at their edge (see [`Placed::Cell`]'s
/// `clip`), by story and the path of their content (table, row, cell): their area, and the
/// order they come in (the first of two that hold a line clips it).
type Clips = HashMap<StoryRef, HashMap<Vec<u32>, (usize, Rect)>>;

fn clipped_cells(items: &[Placed]) -> Clips {
    let mut clips = Clips::new();
    let cells = items.iter().filter_map(|it| match it {
        Placed::Cell { rect, table, row, cell, story, clip: true, .. } => {
            let mut prefix = table.0.clone();
            prefix.extend([u32::try_from(*row).ok()?, u32::try_from(*cell).ok()?]);
            Some((*story, prefix, *rect))
        }
        _ => None,
    });
    for (i, (story, prefix, rect)) in cells.enumerate() {
        crate::work::steps(1);
        clips.entry(story).or_default().entry(prefix).or_insert((i, rect));
    }
    clips
}

/// The area to clip a line at `path` of `story` to: its cell's, when that cell is clipped, and
/// whether it is a cell around the line's own (a table the line's table is nested in). Only the
/// cells holding the line are looked up, not every clipped cell on the page.
fn cell_clip(clips: &Clips, story: StoryRef, path: &[u32]) -> Option<(Rect, bool)> {
    let cells = clips.get(&story)?;
    // A cell around the line's own leaves at least a nested table's block, row and cell, and the
    // paragraph, after its path (a content control between adds a level but no cell).
    (0..=path.len())
        .filter_map(|n| {
            crate::work::steps(1);
            cells.get(path.get(..n)?).map(|&(i, r)| (i, r, path.len() >= n + 4))
        })
        .min_by_key(|(i, ..)| *i)
        .map(|(_, r, outer)| (r, outer))
}

/// The text boxes among `items` whose text is warped (Text Effects › Transform, drawn bent): their
/// story, frame and warp. Empty, without a walk of the document, when none is.
fn warped_boxes(doc: &Document, items: &[Placed]) -> Vec<(u32, Rect, BoxWarp)> {
    // Keep only requested offsets. A page may show a few boxes from a much longer paragraph,
    // and several placements may share an offset or a text-box story.
    let mut needed: HashMap<_, HashMap<_, Option<BoxWarp>>> = HashMap::new();
    for it in items {
        if let Placed::Object { story, path, off, text_box: Some(_), .. } = it {
            needed.entry((*story, path)).or_default().insert(*off, None);
        }
    }
    for ((story, path), offsets) in &mut needed {
        let Some(p) = doc.para(*story, path) else { continue };
        offsets.retain(|off, _| p.text.get(*off..).is_some_and(|tail| tail.starts_with(wordcraft_doc::para::OBJ)));
        let Some(last) = offsets.keys().max().copied() else { continue };
        // Stop at the last requested byte offset, including when it precedes a long run of
        // ordinary text. Pair markers and objects exactly as Paragraph::objects_with_offsets.
        let markers = p.text.char_indices().take_while(|(off, _)| *off <= last).filter(|(_, c)| *c == wordcraft_doc::para::OBJ);
        for ((off, _), object) in markers.zip(&p.objects) {
            if let Some(warp) = offsets.get_mut(&off)
                && let InlineObject::Shape { extra, .. } = object
            {
                // Legacy WordArt stretched to its box is drawn by the same path, flat or bent.
                let bent = extra.warp.clone().filter(|w| extra.fit_box || !w.is_plain());
                let bent = bent.or_else(|| extra.fit_box.then(|| wordcraft_doc::wordart::TextWarp::new("textPlain")).flatten());
                *warp = bent.map(|warp| BoxWarp { warp, fit_box: extra.fit_box });
            }
        }
    }
    items
        .iter()
        .filter_map(|it| {
            let Placed::Object { rect, story, path, off, text_box: Some(id), .. } = it else { return None };
            let warp = needed.get(&(*story, path))?.get(off)?.as_ref()?;
            Some((*id, *rect, warp.clone()))
        })
        .collect()
}

/// How a warped text box's text is drawn: bent by `warp`, and with `fit_box` stretched so its
/// ink fills the whole frame (legacy WordArt's `fitpath`) rather than the frame inside its margins.
#[derive(Clone)]
struct BoxWarp {
    warp: wordcraft_doc::wordart::TextWarp,
    fit_box: bool,
}

/// The text of a warped text box at `rect`: its lines' letters as outlines bent by `warp`, the
/// box's text stretched over the frame inside its margins (as WordArt is). Underlines, marks and
/// other decorations are left out; a warp that is drawn flat leaves the text as it is. Items the
/// warp doesn't bend, such as a vertical table cell's turned lines, are drawn as laid out.
struct WarpedText<'doc, 'opts, 'lines, 'placed, 'authors, 'author_doc> {
    doc: &'doc Document,
    lines: &'lines [&'placed Placed],
    rect: Rect,
    warp: &'lines BoxWarp,
    opts: &'opts DisplayOptions,
    authors: &'authors Authors<'author_doc>,
    alpha: f32,
}

fn warped_text(input: WarpedText<'_, '_, '_, '_, '_, '_>, out: &mut Vec<Draw>) {
    let WarpedText { doc, lines, rect, warp, opts, authors, alpha } = input;
    let mut raw = Vec::new();
    for it in lines {
        item(doc, it, opts, authors, alpha, &mut raw);
    }
    // The letters: runs with effects as they are, plain runs from their glyphs.
    let mut arts: Vec<(BezPath, Box<wordcraft_doc::wordart::TextEffects>, Rgb, f32)> = Vec::new();
    let mut hidden = Vec::new();
    let mut kept = Vec::new();
    for d in &raw {
        match d {
            Draw::Art { path, fx, color, alpha, .. } => arts.push((path.clone(), fx.clone(), *color, *alpha)),
            Draw::Glyphs { face, size, glyphs, color, alpha, synth_italic, .. } => {
                if *alpha > 0.0 {
                    arts.push((crate::wordart::glyph_path(face, *size, glyphs, *synth_italic), Box::default(), *color, *alpha));
                }
                let mut g = d.clone();
                if let Draw::Glyphs { alpha, .. } = &mut g {
                    *alpha = 0.0;
                }
                hidden.push(g);
            }
            // Not bent (a vertical cell's turned lines, turned objects): kept as laid out.
            Draw::Turned { .. } | Draw::Rotated { .. } => kept.push(d.clone()),
            _ => {}
        }
    }
    let src = arts.iter().filter_map(|(p, ..)| crate::wordart::path_box(p)).reduce(|a, b| a.union(b));
    let BoxWarp { warp, fit_box } = warp;
    let frame = if *fit_box { rect } else { Rect::new(rect.x + 7.2, rect.y + 3.6, (rect.w - 14.4).max(1.0), (rect.h - 7.2).max(1.0)) };
    if *fit_box
        && warp.is_plain()
        && let Some(b) = src.filter(|b| b.width() > 1e-3 && b.height() > 1e-3 && frame.w > 0.0 && frame.h > 0.0)
    {
        // Flat, stretched across and down so the letters' ink meets the frame's edges.
        let (kx, ky) = (f64::from(frame.w) / b.width(), f64::from(frame.h) / b.height());
        let fit = kurbo::Affine::new([kx, 0.0, 0.0, ky, f64::from(frame.x) - b.x0 * kx, f64::from(frame.y) - b.y0 * ky]);
        for (path, fx, color, alpha) in arts {
            out.push(Draw::Art { path: fit * path, fx, color, alpha, text_bg: None });
        }
        out.extend(hidden);
        out.extend(kept);
        return;
    }
    let fitted = src.and_then(|b| crate::wordart::Warp::new(warp, frame, (b.height() / b.width().max(1e-3)) as f32).map(|w| (b, w)));
    let Some((src, w)) = fitted else {
        out.extend(raw);
        return;
    };
    for (path, fx, color, alpha) in arts {
        // No text background: the bent letters leave their highlight behind.
        out.push(Draw::Art { path: crate::wordart::warp_path(&path, src, &w), fx, color, alpha, text_bg: None });
    }
    out.extend(hidden);
    out.extend(kept);
}

/// The automatic colour of the bars beside changed lines.
pub const CHANGE_BAR: Rgb = Rgb(0x50, 0x50, 0x50);

/// Bars in the margin beside body lines with tracked insertions or deletions, or (when shown)
/// tracked formatting changes of their text, paragraph or paragraph mark.
fn change_bars(doc: &Document, page: &Page, items: &[Placed], m: &MarkupOptions, alpha: f32, out: &mut Vec<Draw>) {
    // Outside: the left margin, or the outer one of a right-hand page with mirrored margins.
    let right = match m.changed_lines {
        ChangeBar::Right => true,
        ChangeBar::Outside => doc.settings.mirrors() && page.number % 2 == 1,
        _ => false,
    };
    let bx = if right { page.body.right() + 9.0 } else { page.body.x - 9.0 };
    let color = m.changed_lines_color.unwrap_or(CHANGE_BAR);
    for it in items {
        let Placed::Lines { story, path, para: pl, l0, l1, y, turn, .. } = it else { continue };
        if turn.is_turned() {
            continue;
        }
        let Some(first) = pl.lines.get(*l0) else { continue };
        let (text, fmt) = (m.insertions_deletions, m.formatting);
        let para = doc.para(*story, path);
        let mark_rev = para.is_some_and(|p| (text && (p.mark.ins.is_some() || p.mark.del.is_some())) || (fmt && p.mark.fmt_change.is_some()));
        // A paragraph whose own formatting changed is marked on every line.
        let para_fmt = fmt && para.is_some_and(|p| p.props.fmt_change.is_some());
        for li in *l0..*l1 {
            let Some(line) = pl.lines.get(li) else { continue };
            let changed = para_fmt
                || (line.c0..line.c1)
                    .filter_map(|k| pl.clusters.get(k).and_then(|c| pl.styles.get(c.style as usize)))
                    .any(|st| (text && (st.rc.ins.is_some() || st.rc.del.is_some())) || (fmt && st.rc.fmt.is_some()))
                || (mark_rev && line.end == LineEnd::Para);
            if changed {
                let top = y + (line.top - first.top);
                out.push(Draw::Line {
                    x0: bx,
                    y0: top,
                    x1: bx,
                    y1: top + line.height,
                    width: 0.75,
                    color,
                    stroke: Stroke::Solid,
                    alpha,
                    text_bg: None,
                });
            }
        }
    }
}

fn border_stroke(s: BorderStyle) -> Stroke {
    if s == BorderStyle::DotDotDash {
        return Stroke::BorderDotDotDash;
    }
    match s.draw_as() {
        BorderStyle::Dotted => Stroke::BorderDotted,
        BorderStyle::Dashed => Stroke::BorderDashed,
        BorderStyle::DotDash => Stroke::BorderDotDash,
        BorderStyle::Wave => Stroke::Wave,
        _ => Stroke::Solid,
    }
}

/// The width a border line is drawn at: a width-0 border at Word's thinnest line.
pub(crate) fn rule_width(b: &Border) -> f32 {
    if b.style == BorderStyle::Thick {
        b.width.max(1.5)
    } else if b.width <= 0.0 {
        Border::THINNEST
    } else {
        b.width.max(0.25)
    }
}

/// A border line from `(x0, y0)` to `(x1, y1)` (paragraph rules and character borders). A
/// stacked border ([`Border::is_stacked`]: double, triple, compound and 3-D lines) becomes one
/// solid line per [`Border::lines`] entry, its band of [`Border::drawn_width`] centred on the
/// segment and its lines in order from the band's top (horizontal) or left (vertical) edge.
pub(super) fn rule(x0: f32, y0: f32, x1: f32, y1: f32, b: &Border, alpha: f32, out: &mut Vec<Draw>) {
    if !b.is_stacked() {
        out.push(Draw::Line {
            x0,
            y0,
            x1,
            y1,
            width: rule_width(b),
            color: b.color.unwrap_or(Rgb::BLACK),
            stroke: border_stroke(b.style),
            alpha,
            text_bg: None,
        });
        return;
    }
    let (dx, dy) = (x1 - x0, y1 - y0);
    let len = dx.hypot(dy);
    if !len.is_finite() || len < 1e-6 {
        return;
    }
    // The unit normal pointing down or right, so offsets run from the top or left edge.
    let (mut nx, mut ny) = (-dy / len, dx / len);
    if nx + ny < 0.0 {
        (nx, ny) = (-nx, -ny);
    }
    let start = -b.drawn_width() / 2.0;
    for l in b.lines() {
        let off = start + l.offset + l.width / 2.0;
        out.push(Draw::Line {
            x0: x0 + nx * off,
            y0: y0 + ny * off,
            x1: x1 + nx * off,
            y1: y1 + ny * off,
            width: l.width,
            color: b.shade_color(l.shade),
            stroke: Stroke::Solid,
            alpha,
            text_bg: None,
        });
    }
}

/// The width a border's drawn band takes across its direction: its [`Border::drawn_width`] for
/// a stacked border, else the width its one stroke is drawn at.
pub(crate) fn band_width(b: &Border) -> f32 {
    if b.is_stacked() { b.drawn_width() } else { rule_width(b) }
}

/// Closed box around one line segment of a character-border group, widened by `space`.
pub(super) fn char_box(b: &Border, x0: f32, x1: f32, top: f32, bottom: f32, alpha: f32, out: &mut Vec<Draw>) {
    let (l, r) = (x0 - b.space, x1 + b.space);
    // The top and bottom lines run on over half the side lines, closing the corners.
    let half = band_width(b) / 2.0;
    rule(l - half, top, r + half, top, b, alpha, out);
    rule(l - half, bottom, r + half, bottom, b, alpha, out);
    rule(l, top, l, bottom, b, alpha, out);
    rule(r, top, r, bottom, b, alpha, out);
}

fn item(doc: &Document, it: &Placed, opts: &DisplayOptions, authors: &Authors, alpha: f32, out: &mut Vec<Draw>) {
    item_in(doc, it, opts, authors, alpha, Spin::default(), out)
}

/// [`item`] drawn inside the turn `outer` (a turned Drawing Canvas's members): a shape's
/// effects follow all the turns it is drawn inside.
fn item_in(doc: &Document, it: &Placed, opts: &DisplayOptions, authors: &Authors, alpha: f32, outer: Spin, out: &mut Vec<Draw>) {
    // Print only the data from a form: no fills, borders, pictures or shapes, only the form
    // fields' data in the lines of text.
    if opts.forms_data_only && !matches!(it, Placed::Lines { .. } | Placed::Clip { .. }) {
        return;
    }
    if opts.hide_drawings && is_drawing(doc, it) {
        return;
    }
    match it {
        Placed::Fill { rect, color } => out.push(Draw::Fill { rect: *rect, color: *color, alpha, text_bg: false }),
        Placed::Rule { x0, y0, x1, y1, border } => rule(*x0, *y0, *x1, *y1, border, alpha, out),
        Placed::Image { rect, media, crop, spin, fx, .. } => {
            let alpha = alpha * fx.opacity();
            spun(
                *spin,
                *rect,
                vec![Draw::Image { rect: *rect, media: media.clone(), crop: *crop, alpha, alt: String::new(), fx: *fx, decorative: false }],
                out,
            )
        }
        Placed::Shape { rect, kind, fill, stroke, stroke_width, effects, freeform, spin, extra, .. } => {
            let mut items = Vec::new();
            let fx = effects_in(**effects, spin.within(outer));
            shape_draws(
                *rect,
                &ShapeLook {
                    kind: *kind,
                    fill: fill.as_ref(),
                    stroke: *stroke,
                    stroke_width: *stroke_width,
                    effects: fx,
                    freeform: freeform.as_deref(),
                    extra,
                },
                opts,
                &mut items,
            );
            spun(*spin, *rect, items, out)
        }
        Placed::Graphic { rect, graphic, spin, .. } => spun(*spin, *rect, graphic_draws(doc, graphic, *rect, alpha), out),
        Placed::Clip { rect, spin, items } => {
            let mut inner = Vec::new();
            for it in items {
                item_in(doc, it, opts, authors, alpha, spin.within(outer), &mut inner);
            }
            spun(*spin, *rect, vec![Draw::Clip { rect: *rect, items: inner }], out)
        }
        Placed::Cell { .. } | Placed::Object { .. } => {}
        Placed::Lines { story, path, para, l0, l1, x, y, turn } if turn.is_turned() => {
            let mut items = Vec::new();
            lines(
                LineRender {
                    doc,
                    story: *story,
                    path,
                    pl: para,
                    range: *l0..*l1,
                    origin: (0.0, 0.0),
                    opts,
                    authors,
                    alpha,
                    down: *turn == TextDirection::Down,
                },
                &mut items,
            );
            if *turn == TextDirection::Down {
                items = upright_east_asian(items);
            }
            out.push(Draw::Turned { x: *x, y: *y, turn: *turn, items });
        }
        Placed::Lines { story, path, para, l0, l1, x, y, .. } => {
            lines(LineRender { doc, story: *story, path, pl: para, range: *l0..*l1, origin: (*x, *y), opts, authors, alpha, down: false }, out)
        }
    }
}

/// Whether `it` is a drawing created in Word, which [`DisplayOptions::hide_drawings`] leaves out:
/// a shape (lines, WordArt, a text box's or a canvas's own fill and outline; ink strokes are not
/// drawings), a text box's text, or a drawing canvas's members. Pictures, charts and diagrams
/// are not drawings, and a table cell's background picture (a clip of pictures with no object of
/// their own) isn't either.
fn is_drawing(doc: &Document, it: &Placed) -> bool {
    match it {
        Placed::Shape { freeform, .. } => !freeform.as_ref().is_some_and(|f| f.ink.is_some()),
        Placed::Lines { story: StoryRef::Part(id), .. } => doc.parts.get(id).is_some_and(|p| p.kind == wordcraft_doc::PartKind::TextBox),
        Placed::Clip { items, .. } => !items.iter().all(|i| matches!(i, Placed::Image { off: usize::MAX, .. })),
        _ => false,
    }
}

#[cfg(test)]
mod tests_clips {
    use super::*;
    use wordcraft_doc::Path as DocPath;

    /// A cell whose area is told apart by `x`.
    fn cell(story: StoryRef, table: Vec<u32>, row: usize, cell: usize, clip: bool, x: f32) -> Placed {
        Placed::Cell { rect: Rect::new(x, 0.0, 1.0, 1.0), covered: false, table: DocPath(table), row, cell, story, clip }
    }

    /// Which cell (by its `x`) clips a line at `path` of `story`.
    fn found(clips: &Clips, story: StoryRef, path: &[u32]) -> Option<f32> {
        cell_clip(clips, story, path).map(|(r, _)| r.x)
    }

    /// A line in a cell cut off at its edge is drawn with that cell's clip, found by path in an
    /// index built once per page: every line used to look through every clipped cell on the page,
    /// so a page of exact-height rows cost lines x cells.
    #[test]
    fn a_line_finds_its_clipped_cell_by_path() {
        let mut page = Page {
            items: vec![cell(StoryRef::Body, vec![0], 0, 1, false, 1.0), cell(StoryRef::Body, vec![2], 1, 0, true, 2.0)],
            ..Default::default()
        };
        // A nested clipped cell inside the second one; the outer one comes first in the page.
        page.items.push(cell(StoryRef::Body, vec![2, 1, 0, 3], 0, 0, true, 3.0));
        page.footer.push(cell(StoryRef::Part(7), vec![0], 0, 0, true, 4.0));
        // The page's cells in header, footer, items order, as the PDF export and layout see them.
        let all: Vec<Placed> = page.header.iter().chain(&page.footer).chain(&page.items).cloned().collect();
        let clips = clipped_cells(&all);
        assert_eq!(found(&clips, StoryRef::Body, &[2, 1, 0, 0]), Some(2.0));
        assert_eq!(found(&clips, StoryRef::Body, &[2, 1, 0, 3, 0, 0, 1]), Some(2.0), "the first cell in page order wins, as in layout");
        assert_eq!(found(&clips, StoryRef::Body, &[0, 0, 1, 0]), None, "that cell isn't clipped");
        assert_eq!(found(&clips, StoryRef::Body, &[2, 0, 0, 0]), None, "another row");
        assert_eq!(found(&clips, StoryRef::Part(7), &[0, 0, 0, 2]), Some(4.0));
        assert_eq!(found(&clips, StoryRef::Body, &[0, 0, 0, 2]), None, "another story");
    }

    /// Thousands of clipped cells and as many lines: a lookup each, not a pass over the cells each.
    #[test]
    fn looking_up_many_clipped_cells_takes_linear_time() {
        let make = |n: usize| (0..n).map(|r| cell(StoryRef::Body, vec![0], r, 0, true, r as f32)).collect::<Vec<_>>();
        crate::tests::linear::assert_linear_steps("clip lookups", 1000, make, |cells| {
            let clips = clipped_cells(cells);
            let hits = (0..cells.len() as u32).filter(|r| cell_clip(&clips, StoryRef::Body, &[0, *r, 0, 0]).is_some()).count();
            assert_eq!(hits, cells.len());
        });
    }
}

#[cfg(test)]
mod tests_warp_lookups {
    use super::*;
    use wordcraft_doc::para::{OBJ, ShapeKind};
    use wordcraft_doc::wordart::TextWarp;
    use wordcraft_doc::{Block, CharProps, Paragraph, Path};

    /// The warps alone: [`super::warped_boxes`] also carries legacy WordArt's fit-to-box flag.
    fn warped_boxes(doc: &Document, items: &[Placed]) -> Vec<(u32, Rect, TextWarp)> {
        super::warped_boxes(doc, items).into_iter().map(|(id, rect, b)| (id, rect, b.warp)).collect()
    }

    fn shape(warp: Option<TextWarp>) -> InlineObject {
        InlineObject::Shape {
            kind: ShapeKind::Rectangle,
            w: 100.0,
            h: 30.0,
            fill: None,
            stroke: None,
            stroke_width: 0.0,
            float: Default::default(),
            story: Some(7),
            freeform: None,
            effects: Default::default(),
            extra: wordcraft_doc::connector::ShapeExtra { warp, ..Default::default() },
        }
    }

    fn placed(story: StoryRef, path: Path, off: usize, id: Option<u32>) -> Placed {
        Placed::Object {
            rect: Rect::new(off as f32, 2.0, 100.0, 30.0),
            spin: Default::default(),
            story,
            path,
            off,
            text_box: id,
            wrap: Default::default(),
            origin: Default::default(),
            group_boxes: Vec::new(),
        }
    }

    #[test]
    fn text_box_warp_lookups_preserve_item_order_and_missing_objects() {
        let arch = TextWarp::new("textArchUp").unwrap();
        let wave = TextWarp::new("textWave1").unwrap();
        let objects = vec![
            InlineObject::BookmarkStart { name: "original".into() },
            shape(None),
            shape(TextWarp::new("textPlain")),
            shape(Some(arch.clone())),
            InlineObject::FieldEnd,
            shape(Some(wave.clone())),
        ];
        let mut p = Paragraph::new();
        p.text = format!("é{}λ", OBJ.to_string().repeat(objects.len() + 1));
        p.runs = vec![wordcraft_doc::para::Run { len: p.text.len(), props: CharProps::default() }];
        p.objects = objects;
        let mut d = Document::from_text("");
        d.body = vec![Block::Para(p).into()];
        let item = |index, id| placed(StoryRef::Body, Path::top(0), 2 + index * OBJ.len_utf8(), id);
        let items = vec![
            item(5, Some(11)),
            item(0, Some(8)),
            item(1, Some(9)),
            item(2, Some(10)),
            item(3, Some(11)),
            item(3, Some(12)),
            item(5, None),
            item(6, Some(13)),
            placed(StoryRef::Body, Path::top(0), 3, Some(14)),
            placed(StoryRef::Body, Path::top(0), 0, Some(14)),
            placed(StoryRef::Body, Path::top(1), 2, Some(14)),
            placed(StoryRef::Part(7), Path::top(0), 2, Some(14)),
        ];
        let got = warped_boxes(&d, &items);
        assert_eq!(
            got,
            vec![
                (11, Rect::new(17.0, 2.0, 100.0, 30.0), wave),
                (11, Rect::new(11.0, 2.0, 100.0, 30.0), arch.clone()),
                (12, Rect::new(11.0, 2.0, 100.0, 30.0), arch)
            ]
        );
        // Extra stored objects without a matching marker are not addressable.
        let p = d.para_mut(StoryRef::Body, &Path::top(0)).unwrap();
        p.text.truncate(2 + 4 * OBJ.len_utf8());
        assert_eq!(warped_boxes(&d, &items), got[1..]);
        assert!(warped_boxes(&d, &[]).is_empty());
    }

    #[test]
    fn text_box_warp_lookups_keep_paragraph_and_story_keys_separate() {
        let presets = ["textArchUp", "textWave1", "textArchDown", "textSlantUp"];
        let para = |preset| {
            let mut p = Paragraph::new();
            p.text = OBJ.to_string();
            p.runs = vec![wordcraft_doc::para::Run { len: p.text.len(), props: CharProps::default() }];
            p.objects = vec![shape(TextWarp::new(preset))];
            p
        };
        let mut d = Document::from_text("");
        d.body = vec![Block::Para(para(presets[0])).into(), Block::Para(para(presets[1])).into()];
        let mut table = wordcraft_doc::Table::new(1, 1, 100.0);
        table.rows[0].cells[0].blocks = vec![Block::Para(para(presets[2])).into()];
        d.body.push(Block::Table(table).into());
        let id = d.add_part(wordcraft_doc::PartKind::Header, vec![Block::Para(para(presets[3])).into()]);
        let items = vec![
            placed(StoryRef::Body, Path::top(0), 0, Some(1)),
            placed(StoryRef::Body, Path::top(1), 0, Some(1)),
            placed(StoryRef::Body, Path(vec![2, 0, 0, 0]), 0, Some(1)),
            placed(StoryRef::Part(id), Path::top(0), 0, Some(1)),
        ];
        assert_eq!(warped_boxes(&d, &items), presets.map(|p| (1, Rect::new(0.0, 2.0, 100.0, 30.0), TextWarp::new(p).unwrap())));
    }

    /// #3614: deciding whether text boxes have a warp is part of every page repaint,
    /// including pages whose boxes are all plain. Measure discovery without shaping text.
    #[test]
    #[ignore = "performance regression; run explicitly"]
    fn text_box_warp_lookups_do_not_rescan_the_paragraph_prefix() {
        let make = |n: usize| {
            let mut objects = Vec::new();
            let mut items = Vec::new();
            for i in 0..n {
                objects.extend((0..16).map(|_| InlineObject::BookmarkEnd { name: "padding".into() }));
                items.push(placed(StoryRef::Body, Path::top(0), objects.len() * OBJ.len_utf8(), Some(i as u32)));
                objects.push(shape(None));
            }
            let mut p = Paragraph::new();
            p.text = OBJ.to_string().repeat(objects.len());
            p.runs = vec![wordcraft_doc::para::Run { len: p.text.len(), props: CharProps::default() }];
            p.objects = objects;
            let mut d = Document::from_text("");
            d.body = vec![Block::Para(p).into()];
            (d, items)
        };
        let (small, big) = (make(500), make(4000));
        let scan = |(doc, items): &(Document, Vec<Placed>)| assert!(std::hint::black_box(warped_boxes(doc, items)).is_empty());
        let (a, b, ratio) = crate::tests::cost_ratio(8, || scan(&small), || scan(&big));
        eprintln!("text-box warp discovery: {a:.6}s -> {b:.6}s, {ratio:.2}x for 8x boxes");
        assert!(ratio < 24.0, "text-box warp discovery rescanned paragraph prefixes: {ratio:.2}x");
    }

    /// #3614: an invalid request must not extend the prefix walk into unrelated trailing text.
    #[test]
    #[ignore = "performance regression; run explicitly"]
    fn text_box_warp_lookups_stop_at_the_last_valid_requested_offset() {
        let make = |suffix: usize| {
            let mut p = Paragraph::new();
            p.text = format!("{OBJ}{}", "x".repeat(suffix));
            p.runs = vec![wordcraft_doc::para::Run { len: p.text.len(), props: CharProps::default() }];
            p.objects = vec![shape(TextWarp::new("textArchUp"))];
            let mut d = Document::from_text("");
            d.body = vec![Block::Para(p).into()];
            d
        };
        let (short, long) = (make(0), make(1_000_000));
        let items = vec![
            placed(StoryRef::Body, Path::top(0), 0, Some(7)),
            placed(StoryRef::Body, Path::top(0), usize::MAX, Some(8)),
            placed(StoryRef::Body, Path::top(0), 1, Some(9)),
            placed(StoryRef::Body, Path::top(0), OBJ.len_utf8(), Some(10)),
        ];
        let expected = vec![(7, Rect::new(0.0, 2.0, 100.0, 30.0), TextWarp::new("textArchUp").unwrap())];
        assert_eq!(warped_boxes(&short, &items), expected);
        assert_eq!(warped_boxes(&long, &items), expected);
        let scan = |doc: &Document| {
            for _ in 0..1000 {
                std::hint::black_box(warped_boxes(doc, &items));
            }
        };
        let (a, b, _) = crate::tests::cost_ratio(1, || scan(&short), || scan(&long));
        eprintln!("text-box warp suffix: {a:.6}s -> {b:.6}s for 1000 calls with one million trailing bytes");
        assert!(b <= a * 8.0 + 0.005, "text-box warp lookup scanned the suffix: {a:.6}s -> {b:.6}s");
    }
}
