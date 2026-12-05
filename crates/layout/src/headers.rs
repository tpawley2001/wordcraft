use super::boxes::{BoxInput, layout_box};
use super::cache::{Totals, hash_of};
use super::ctx::{Ctx, with_pct_base, with_pin};
use super::floats::WrapArea;
use super::flow::again;
use super::page::{PageBuilder, PageFrame, even_gutter_sect};
use super::placed::{HfSlot, Placed};
use super::{
    Arc, Block, Document, HashMap, HashSet, HeaderSet, InlineObject, Page, Path, Rect, SectionProps, SectionStart, StoryRef, ViewMode, fields,
    styleref, work,
};

/// Whether page `i` is the first page of its section (the one its First Page header and footer,
/// `w:titlePg`, go on): the section at the top of the page starts on it, its first block being the
/// first body content there and not continued from the page before. A section that starts part-way
/// down a page (a Continuous break) has no first page of its own: the next page is an ordinary
/// one, as Word prints it; one whose first paragraph begins part-way down a page and runs over is
/// treated the same way (inferred, not measured separately in Word). A section starting at the top of a page still the previous section's
/// (a page break, then that section's empty closing mark) has its first page on its first own page.
pub(crate) fn starts_section(pages: &[Page], i: usize, sections: &[(usize, &SectionProps)]) -> bool {
    let Some(page) = pages.get(i) else { return false };
    let start = match page.section.checked_sub(1) {
        None => 0,
        Some(k) => match sections.get(k) {
            Some((end, _)) => end.saturating_add(1),
            None => return false,
        },
    };
    let prev = i.checked_sub(1).and_then(|k| pages.get(k));
    // The body lines and pictures on a page: their block and top.
    let body = |p: &'_ Page| -> Vec<(usize, f32)> {
        p.items
            .iter()
            .filter_map(|it| match it {
                Placed::Lines { story: StoryRef::Body, path, y, .. } => path.0.first().map(|&b| (b as usize, *y)),
                Placed::Image { story: StoryRef::Body, path, rect, .. } => path.0.first().map(|&b| (b as usize, rect.y)),
                _ => None,
            })
            .collect()
    };
    if page.first_block != start {
        // The section started at the top of the page before, which is still an earlier
        // section's: nothing is drawn above its first line there (only empty closing marks,
        // taking no room), so this, its first own page, is its first page.
        return prev.is_some_and(|prev| {
            let items = body(prev);
            let Some(top) = items.iter().filter(|(b, _)| *b == start).map(|(_, y)| *y).reduce(f32::min) else { return false };
            prev.section < page.section && items.iter().all(|&(b, y)| b >= start || y >= top - 0.01)
        });
    }
    let Some(prev) = prev else { return true };
    !body(prev).iter().any(|(b, _)| *b == start)
}

/// Whether a section that starts on a new page needs a blank page first so it lands on the right
/// side, and the page number it restarts at. `last` is the number of the page before it and
/// `pages` how many pages there are so far.
/// - An odd- or even-page break counts on from the previous section's numbers. A section that
///   restarts its numbering gets no blank page unless the document prints both sides (different
///   odd and even headers, or mirror margins); a restart at the wrong parity takes the next number.
/// - With different odd and even headers or mirror margins, a next-page break that restarts the
///   numbers at an odd (even) number starts on an odd (even) sheet, the side told by the number of
///   the page before (not the page count), so a blank page goes first when the restart has the
///   same parity as `last`.
///
/// (Word's output for docxide-pdf's fixtures: bush_fires_act_comparison has a blank page 2.)
pub(crate) fn section_side(start: SectionStart, restart: Option<u32>, last: u32, pages: usize, even_odd: bool, mirror: bool) -> (bool, Option<u32>) {
    match start {
        SectionStart::OddPage | SectionStart::EvenPage => {
            let want_odd = start == SectionStart::OddPage;
            let continuing_odd = last.saturating_add(1) % 2 == 1;
            let filler = pages > 0 && continuing_odd != want_odd && (restart.is_none() || even_odd || mirror);
            let restart = restart.map(|n| if (n % 2 == 1) == want_odd { n } else { n.saturating_add(1) });
            (filler, restart)
        }
        SectionStart::NextPage => {
            let filler = (even_odd || mirror) && pages > 0 && restart.is_some_and(|n| n % 2 == last % 2);
            (filler, restart)
        }
        SectionStart::Continuous | SectionStart::NextColumn => (false, restart),
    }
}

/// The number the document's first page takes from its section's start type and restart
/// (`None`: it counts on from 0, so it is page 1). Word puts no blank page in front of an
/// even-page first section: it numbers that page 2 (or the first even number at or after the
/// restart), so later odd- and even-page breaks are decided against those numbers. An odd-page
/// first section restarting at an even number takes the next one, as later sections do.
pub(crate) fn first_page_number(start: SectionStart, restart: Option<u32>) -> Option<u32> {
    let to_even = |n: u32| if n.is_multiple_of(2) { n } else { n.saturating_add(1) };
    match start {
        SectionStart::EvenPage => Some(to_even(restart.unwrap_or(2))),
        SectionStart::OddPage => restart.map(|n| if n % 2 == 1 { n } else { n.saturating_add(1) }),
        SectionStart::NextPage | SectionStart::Continuous | SectionStart::NextColumn => restart,
    }
}

/// The document's sections with their headers and footers (Word's "link to previous"), each
/// section's resolved once for the whole layout in document order rather than by looking back
/// over the sections before it whenever one is needed.
pub(crate) struct HfLinks<'a> {
    pub(crate) sections: Vec<(usize, &'a SectionProps)>,
    pub(crate) heads: Linked,
    pub(crate) feet: Linked,
}

impl<'a> HfLinks<'a> {
    pub(crate) fn new(sections: Vec<(usize, &'a SectionProps)>) -> Self {
        let heads = Linked::new(&sections, |s| s.headers);
        let feet = Linked::new(&sections, |s| s.footers);
        HfLinks { sections, heads, feet }
    }

    /// The text width of the section that defines header (or, `footer`, footer) `id`, when
    /// section `si` inherits it rather than naming it (`None` when it names it). Measured in
    /// Word: an inherited part's percentage-width tables are sized by that section, though it's
    /// laid out on `si`'s pages.
    pub(crate) fn defining_width(&self, footer: bool, si: usize, id: Option<u32>) -> Option<f32> {
        let id = id?;
        work::steps(1);
        let linked = if footer { &self.feet } else { &self.heads };
        let own = self.sections.get(si)?.1;
        if linked.own.get(si).is_some_and(|h| [h.default, h.first, h.even].contains(&Some(id))) {
            return None;
        }
        // The last section before `si` naming it.
        let namers = linked.namers.get(&id)?;
        let k = *namers.get(namers.partition_point(|&k| k < si).checked_sub(1)?)?;
        self.sections.get(k).map(|(_, s)| s.text_width()).filter(|w| (w - own.text_width()).abs() > 0.01)
    }
}

/// The headers (or footers) of every section: those it names, and with those it leaves out
/// inherited from the sections before it.
pub(crate) struct Linked {
    own: Vec<HeaderSet>,
    linked: Vec<HeaderSet>,
    /// The sections naming each part, in order.
    namers: HashMap<u32, Vec<usize>>,
}

impl Linked {
    fn new(sections: &[(usize, &SectionProps)], get: fn(&SectionProps) -> HeaderSet) -> Self {
        let own: Vec<HeaderSet> = sections.iter().map(|(_, s)| get(s)).collect();
        let mut linked = Vec::with_capacity(own.len());
        let mut namers: HashMap<u32, Vec<usize>> = HashMap::new();
        let mut prev = HeaderSet::default();
        for (si, o) in own.iter().enumerate() {
            work::steps(1);
            prev = HeaderSet { default: o.default.or(prev.default), first: o.first.or(prev.first), even: o.even.or(prev.even) };
            linked.push(prev);
            for id in [o.default, o.first, o.even].into_iter().flatten() {
                let v = namers.entry(id).or_default();
                if v.last() != Some(&si) {
                    v.push(si);
                }
            }
        }
        Linked { own, linked, namers }
    }

    /// Section `si`'s headers (or footers), those it leaves out inherited.
    pub(crate) fn set(&self, si: usize) -> HeaderSet {
        self.linked.get(si).copied().unwrap_or_default()
    }
}

/// Header rows are re-placed on every page a table spills onto, so a table is O(header items ×
/// pages) placed items — and an exact-height header row keeps all its overflowing text without
/// growing, so a few KB of document could otherwise fill memory. Once this many items (a row
/// counts at least one) have been repeated across the whole layout (every table together), later pages carry no header rows;
/// pagination still finishes. Far above any real table (three ordinary header rows over some
/// 5 000 pages).
pub(crate) const MAX_HEADER_ITEMS: usize = 500_000;

#[cfg(test)]
thread_local! {
    /// A smaller [`MAX_HEADER_ITEMS`] for tests, so a short table can reach it.
    pub(crate) static HEADER_ITEMS_CAP: std::cell::Cell<usize> = const { std::cell::Cell::new(MAX_HEADER_ITEMS) };
}

/// [`MAX_HEADER_ITEMS`], or the test cap ([`HEADER_ITEMS_CAP`]) in tests.
pub(crate) fn header_items_cap() -> usize {
    #[cfg(test)]
    return HEADER_ITEMS_CAP.with(|c| c.get());
    #[cfg(not(test))]
    MAX_HEADER_ITEMS
}

/// What re-placing `it` costs against [`MAX_HEADER_ITEMS`] (and laying it out against
/// [`textbox::MAX_FLOW_WORK`]): one, and for a clipped group (a floating Drawing Canvas) every
/// member below it, nested groups included, as placing clones them all. Counted with an explicit
/// stack, and counting stops once the total passes `limit` (the result is then just over it), so
/// neither deep nesting nor a huge group makes the count itself costly.
pub(crate) fn placed_cost(it: &Placed, limit: usize) -> usize {
    placed_cost_by(it, limit, |_| 1)
}

/// [`placed_cost`] with each item (the group itself and every member) costing `cost` of it.
pub(crate) fn placed_cost_by(it: &Placed, limit: usize, cost: impl Fn(&Placed) -> usize) -> usize {
    let mut count = 0usize;
    let mut stack: Vec<std::slice::Iter<Placed>> = Vec::new();
    let mut next = Some(it);
    loop {
        let cur = match next.take() {
            Some(c) => c,
            None => loop {
                match stack.last_mut() {
                    None => return count,
                    Some(iter) => match iter.next() {
                        Some(c) => break c,
                        None => {
                            stack.pop();
                        }
                    },
                }
            },
        };
        count = count.saturating_add(cost(cur));
        if count > limit {
            return count;
        }
        if let Placed::Clip { items, .. } = cur {
            stack.push(items.iter());
        }
    }
}

/// Which header/footer slot a page uses: the first page of a title-page section, an even page
/// when even and odd pages differ, or the default.
fn header_footer_slot(sect: &SectionProps, first: bool, even_odd: bool, page_number: u32) -> HfSlot {
    if sect.title_page && first {
        HfSlot::First
    } else if even_odd && page_number.is_multiple_of(2) {
        HfSlot::Even
    } else {
        HfSlot::Default
    }
}

/// The part a page in `slot` shows. An even page shows the even part only (none when the
/// section has none), as `section_tops` measures it.
fn part_for_slot(set: HeaderSet, slot: HfSlot) -> Option<u32> {
    match slot {
        HfSlot::First => set.first,
        HfSlot::Even => set.even,
        HfSlot::Default => set.default,
    }
}

/// Whether `id` is the part `section_tops` measured the body top of a page in `slot` with
/// (`body_top_for`, the declared margins): the first, even or default part of the section. A
/// turned section or an exact top margin has a fixed body top, measured with no header.
fn measured_for_body(sect: &SectionProps, set: HeaderSet, slot: HfSlot, id: u32) -> bool {
    if sect.top_exact() || sect.text_direction.is_turned() {
        return false;
    }
    part_for_slot(set, slot) == Some(id)
}

/// Whether a header laid out with the rendered body area grows past `body_top` and retrying
/// with the declared margins (`margin_area: None`) produces a shorter layout. Both
/// [`header_table_areas`] and [`headers_footers`] use this so body table avoidance matches the
/// header actually drawn. Only a header the body top was measured with (`header_measured`,
/// [`measured_for_body`]) is retried: retrying any other can only move the drawn header away
/// from where the body top expects it.
fn lay_header_box<T>(
    ctx: &mut Ctx,
    frame: PageFrame<'_>,
    header_y: f32,
    body_top: f32,
    header_measured: bool,
    mut lay: impl FnMut(&mut Ctx, PageFrame<'_>) -> (f32, T),
) -> T {
    // List counters and equation numbers before the header, so a second layout counts from the
    // same place and only the layout kept advances them.
    let before = (ctx.counters.clone(), ctx.eq_count);
    let (laid_h, laid) = lay(ctx, frame);
    if header_measured && header_y + laid_h > body_top + 0.01 {
        let rendered = (std::mem::replace(&mut ctx.counters, before.0), ctx.eq_count);
        ctx.eq_count = before.1;
        let (measured_h, measured) = lay(ctx, PageFrame { margin_area: None, ..frame });
        if measured_h < laid_h - 0.01 {
            return measured;
        }
        (ctx.counters, ctx.eq_count) = rendered;
    }
    laid
}

/// Header tables can displace a non-overlapping body table. Page-positioned drawings keep
/// their own wrapping rules, so only table areas are retained from the header layout.
pub(crate) fn header_table_areas(ctx: &mut Ctx, pb: &PageBuilder) -> Vec<Rect> {
    header_obstacles(ctx, pb).0
}

/// The wrap areas of the page's header (page coordinates) that reach below the body's top: its
/// text frames (Word's PDF export, every compatibility mode) and its floating pictures, shapes
/// and tables that wrap text (`wp:anchor` in the header part, ECMA-376 Part 1 §20.4.2.3). Body
/// text and tables keep clear of them like of a body float with the same wrap. A footer's
/// frames are left alone. At most [`MAX_HEADER_WRAPS`] (hostile files).
pub(crate) fn header_frame_wraps(ctx: &mut Ctx, pb: &PageBuilder) -> Vec<WrapArea> {
    header_obstacles(ctx, pb).1
}

/// Most wrap areas of one header handed to the body: each body paragraph and table row checks
/// them, so a header with thousands of objects must not make layout quadratic.
const MAX_HEADER_WRAPS: usize = 64;

/// [`header_table_areas`] and [`header_frame_wraps`], from one layout of the page's header
/// (with that page's fields), cached by section, page number and whether it is the section's
/// first page.
fn header_obstacles(ctx: &mut Ctx, pb: &PageBuilder) -> (Vec<Rect>, Vec<WrapArea>) {
    if pb.web || ctx.opts.view == ViewMode::Read {
        return Default::default();
    }
    let Some(page) = pb.pages.last() else { return Default::default() };
    let first = starts_section(&pb.pages, pb.pages.len().saturating_sub(1), &ctx.hf.sections);
    let key = (page.section, page.number, first);
    if let Some(areas) = ctx.header_tables.get(&key) {
        return areas.clone();
    }
    let hf = Arc::clone(&ctx.hf);
    let Some((_, sect)) = hf.sections.get(page.section) else { return Default::default() };
    if sect.text_direction.is_turned() {
        return Default::default();
    }
    let set = hf.heads.set(page.section);
    let slot = header_footer_slot(sect, first, ctx.doc.settings.even_odd_headers, page.number);
    let Some(id) = part_for_slot(set, slot) else { return Default::default() };
    let Some(part) = ctx.doc.parts.get(&id) else { return Default::default() };
    let blocks = part.blocks.clone();
    let x = sect.text_left(ctx.mirror);
    let body_top = page.body.y;
    let header_measured = measured_for_body(sect, set, slot, id);
    let even = even_gutter_sect(ctx.even_gutter, sect, page.number);
    let frame =
        PageFrame { sect, margin_area: Some((page.body.y, page.body.bottom())), origin: (x, sect.header), number: page.number, mirror: ctx.mirror }
            .gutter_moved(even.as_ref());
    let base = hf.defining_width(false, page.section, Some(id));
    let counters = std::mem::take(&mut ctx.counters);
    let boxes = std::mem::take(&mut ctx.boxes);
    let chains = std::mem::take(&mut ctx.chains);
    let fields = ctx.fields.clone();
    let grid = std::mem::take(&mut ctx.grid);
    // Noted while the header is laid out: a header whose wrap areas depend on NUMPAGES or
    // SECTIONPAGES (an object placed after their text) asks for the body to be laid out again
    // once the totals are known, as the body's own fields do (bounded by the pass count).
    let used_totals = ctx.uses_totals;
    ctx.fields.page_format = sect.page_num_format;
    ctx.fields.page = page.number;
    let laid = lay_header_box(ctx, frame, sect.header, body_top, header_measured, |ctx, frame| {
        let res = again(ctx, 0, |ctx| {
            with_pct_base(ctx, base, |ctx| layout_box(ctx, BoxInput::other(StoryRef::Part(id), &blocks, sect.text_width(), 0, Some(frame))))
        });
        (res.height, res)
    });
    let (mut areas, mut frames) = (laid.table_areas, laid.frame_wraps);
    // Text frames count from the body's top down. Pictures, shapes and tables count whole: a
    // floating table placed on the page may sit above the body's top. A text frame outside
    // legacy mode is among the box's own wrap areas too.
    let frame_rects: Vec<Rect> = frames.iter().map(|(r, ..)| *r).collect();
    frames.retain(|(r, ..)| r.bottom() + sect.header > body_top);
    for area in laid.exclusions {
        if frames.len() >= MAX_HEADER_WRAPS {
            break;
        }
        let finite = [area.0.x, area.0.y, area.0.w, area.0.h].iter().all(|v| v.is_finite());
        if finite && !frame_rects.contains(&area.0) {
            frames.push(area);
        }
    }
    if !sect.top_exact()
        && let Some(cut) = half_page_cut(&laid.items, StoryRef::Part(id), &blocks, sect.page_h)
    {
        areas.retain_mut(|r| clamp_rect(r, cut, 0.01));
    }
    ctx.counters = counters;
    ctx.boxes = boxes;
    ctx.chains = chains;
    ctx.fields = fields;
    ctx.grid = grid;
    // Only obstacles for the body make its layout depend on the header's totals.
    if areas.is_empty() && frames.is_empty() {
        ctx.uses_totals = used_totals;
    }
    for r in &mut areas {
        r.x += x;
        r.y += sect.header;
    }
    for (r, ..) in &mut frames {
        r.x += x;
        r.y += sect.header;
    }
    let out = (areas, frames);
    ctx.header_tables.insert(key, out.clone());
    out
}

/// Whether a header, a footer or a text box shows a `PAGEREF` field, which they resolve from the
/// paginated body (see [`bookmark_pages`]).
pub(crate) fn headers_footers_refer_to_pages(doc: &Document) -> bool {
    use wordcraft_doc::PartKind;
    doc.parts.iter().filter(|(_, part)| matches!(part.kind, PartKind::Header | PartKind::Footer | PartKind::TextBox)).any(|(id, _)| {
        let story = StoryRef::Part(*id);
        doc.para_paths(story)
            .iter()
            .filter_map(|path| doc.para(story, path))
            .any(|p| p.objects.iter().any(|o| matches!(o, InlineObject::Field { instr, .. } if fields::field_name(instr) == "PAGEREF")))
    })
}

/// Whether a story laid out with the body (the body itself, text boxes, footnotes and endnotes)
/// shows an unlocked `PAGEREF` field, which output resolves from the paginated document
/// ([`crate::LayoutOptions::output_page_refs`]); a locked one keeps its result, so it needs no
/// extra pass. Headers and footers are filled in after pagination and need none either.
pub(crate) fn flow_refers_to_pages(doc: &Document) -> bool {
    use wordcraft_doc::PartKind;
    let refers = |story: StoryRef| {
        doc.para_paths(story).iter().filter_map(|path| doc.para(story, path)).any(|p| {
            p.objects.iter().any(|o| matches!(o, InlineObject::Field { instr, locked, .. } if !*locked && fields::field_name(instr) == "PAGEREF"))
        })
    };
    refers(StoryRef::Body)
        || doc
            .parts
            .iter()
            .filter(|(_, part)| matches!(part.kind, PartKind::TextBox | PartKind::Footnote | PartKind::Endnote))
            .any(|(id, _)| refers(StoryRef::Part(*id)))
}

/// The names of all the document's bookmarks, in any story: a `PAGEREF` to one of them that
/// [`bookmark_pages`] can't place keeps its result rather than showing Word's error.
pub(crate) fn bookmark_names(doc: &Document) -> HashSet<String> {
    let mut names = HashSet::new();
    let stories = std::iter::once(StoryRef::Body).chain(doc.parts.keys().map(|id| StoryRef::Part(*id)));
    for story in stories {
        for path in doc.para_paths(story) {
            let Some(p) = doc.para(story, &path) else { continue };
            for o in &p.objects {
                if let InlineObject::BookmarkStart { name } = o {
                    names.insert(name.clone());
                }
            }
        }
    }
    names
}

/// Where each bookmark in the body, a footnote or an endnote, or in a text box anchored in one of
/// them, starts: the number and number format of the page it is placed on (with two of the same
/// name, the first found), and its page's chapter number. A bookmark in a text box is on the page of the box's anchor (measured
/// in Word for Windows); one in a note, on the page that shows that part of the note.
pub(crate) fn bookmark_pages(
    doc: &Document,
    pages: &[Page],
    sections: &[(usize, &SectionProps)],
) -> (fields::BookmarkPages, HashMap<String, String>) {
    use wordcraft_doc::PartKind;
    // Each paragraph's bookmarks: name, offset, and its line in the paragraph layout last looked
    // up (the pieces of a paragraph usually share one).
    let mut wanted: Wanted = HashMap::new();
    let mut seen = HashSet::new();
    let mut stories = vec![StoryRef::Body];
    let mut notes: Vec<u32> =
        doc.parts.iter().filter(|(_, part)| matches!(part.kind, PartKind::Footnote | PartKind::Endnote)).map(|(id, _)| *id).collect();
    notes.sort_unstable();
    stories.extend(notes.into_iter().map(StoryRef::Part));
    for &story in &stories {
        for path in doc.para_paths(story) {
            let Some(p) = doc.para(story, &path) else { continue };
            if !p.objects.iter().any(|o| matches!(o, InlineObject::BookmarkStart { .. })) {
                continue;
            }
            for (off, o) in p.object_offsets().into_iter().zip(&p.objects) {
                if let InlineObject::BookmarkStart { name } = o
                    && seen.insert(name.as_str())
                {
                    wanted.entry(story).or_default().entry(path.clone()).or_default().push((name.clone(), off, None));
                }
            }
        }
    }
    if doc.parts.values().any(|part| part.kind == PartKind::TextBox) {
        let mut boxes = HashSet::new();
        for &story in &stories {
            for path in doc.para_paths(story) {
                let Some(p) = doc.para(story, &path) else { continue };
                for (off, o) in p.object_offsets().into_iter().zip(&p.objects) {
                    for id in o.text_boxes() {
                        box_bookmarks(doc, id, (story, &path, off), &mut boxes, &mut wordcraft_doc::BoxBudget::default(), &mut seen, &mut wanted);
                    }
                }
            }
        }
    }
    let mut out = fields::BookmarkPages::new();
    let mut chapters = HashMap::new();
    for page in pages {
        if wanted.is_empty() {
            break;
        }
        let format = sections.get(page.section).map(|(_, s)| s.page_num_format).unwrap_or_default();
        for it in &page.items {
            let Placed::Lines { story, path, para, l0, l1, .. } = it else { continue };
            let Some(paras) = wanted.get_mut(story) else { continue };
            let Some(marks) = paras.get_mut(path) else { continue };
            let layout = Arc::as_ptr(para) as usize;
            marks.retain_mut(|(name, off, line)| {
                let li = match *line {
                    Some((k, li)) if k == layout => li,
                    _ => {
                        let li = para.line_of(*off);
                        *line = Some((layout, li));
                        li
                    }
                };
                if !(*l0..*l1).contains(&li) {
                    return true;
                }
                chapters.insert(name.clone(), page.chapter.clone());
                out.insert(std::mem::take(name), (page.number, format));
                false
            });
            if marks.is_empty() {
                paras.remove(path);
                if paras.is_empty() {
                    wanted.remove(story);
                }
            }
        }
    }
    (out, chapters)
}

/// The bookmarks [`bookmark_pages`] looks for, by story and paragraph: name, offset, and the line
/// in the paragraph layout last looked up.
type Wanted = HashMap<StoryRef, HashMap<Path, Vec<(String, usize, Option<(usize, usize)>)>>>;

/// Add the bookmarks of text box `id`, and of the boxes inside it, to `wanted` at `anchor` (the
/// story, paragraph and offset of the outermost box). A box shown twice, or inside itself, counts
/// once, and the boxes inside one go as deep as layout shows them ([`wordcraft_doc::BoxBudget`]): a
/// bookmark in a box nested deeper has no page.
fn box_bookmarks<'d>(
    doc: &'d Document,
    id: u32,
    anchor: (StoryRef, &Path, usize),
    boxes: &mut HashSet<u32>,
    budget: &mut wordcraft_doc::BoxBudget,
    seen: &mut HashSet<&'d str>,
    wanted: &mut Wanted,
) {
    if boxes.contains(&id) || !budget.enter(id) {
        return;
    }
    boxes.insert(id);
    let story = StoryRef::Part(id);
    for path in doc.para_paths(story) {
        let Some(p) = doc.para(story, &path) else { continue };
        for o in &p.objects {
            if let InlineObject::BookmarkStart { name } = o
                && seen.insert(name.as_str())
            {
                wanted.entry(anchor.0).or_default().entry(anchor.1.clone()).or_default().push((name.clone(), anchor.2, None));
            }
            for inner in o.text_boxes() {
                box_bookmarks(doc, inner, anchor, boxes, budget, seen, wanted);
            }
        }
    }
    budget.leave();
}

/// A key for caches standing for `marks`: 0 while the pages aren't known (`None`), something else
/// once they are, even with no bookmarks (output then shows missing ones as errors).
pub(crate) fn marks_key(marks: Option<&fields::BookmarkPages>) -> u64 {
    let Some(marks) = marks else { return 0 };
    let mut v: Vec<_> = marks.iter().collect();
    v.sort_by(|a, b| a.0.cmp(b.0));
    hash_of(&v).max(1)
}

pub(crate) fn chapter_numbers(doc: &Document, pages: &mut [Page], sections: &[(usize, &SectionProps)]) {
    if !sections.iter().any(|(_, s)| s.chapter_style.is_some()) {
        return;
    }
    let mut counters = wordcraft_doc::numbering::Counters::default();
    let owners = wordcraft_doc::numbering::ListOwners::new(&doc.styles, &doc.numbering);
    let mut headings = Vec::new();
    for path in doc.para_paths(StoryRef::Body) {
        let Some(p) = doc.para(StoryRef::Body, &path) else { continue };
        let props = doc.styles.resolve_para(&p.props);
        let Some(n) = owners.counted(&p.props, props.numbering).filter(|_| wordcraft_doc::numbering::takes_list_number(p)) else { continue };
        let Some((label, definition)) = counters.next_label(&doc.numbering, n.num, n.level) else { continue };
        if matches!(definition.format, wordcraft_doc::section::NumFormat::Bullet | wordcraft_doc::section::NumFormat::None) {
            continue;
        }
        let level = p.props.outline_level.or(props.outline_level).filter(|l| *l < 9).or_else(|| {
            p.props
                .style
                .as_deref()
                .and_then(|s| s.strip_prefix("Heading"))
                .and_then(|s| s.trim().parse::<u8>().ok())
                .filter(|n| (1..=9).contains(n))
                .map(|n| n - 1)
        });
        if let Some(level) = level {
            let label = label.trim_end_matches(|c: char| !c.is_alphanumeric()).to_string();
            if !label.is_empty() {
                headings.push((path, level + 1, label));
            }
        }
    }
    for page in pages {
        let Some((_, sect)) = sections.get(page.section) else { continue };
        let Some(level) = sect.chapter_style else { continue };
        let top = page
            .items
            .iter()
            .filter_map(|it| match it {
                Placed::Lines { story: StoryRef::Body, path, .. } => Some(path.clone()),
                _ => None,
            })
            .min()
            .unwrap_or_else(|| Path::top(page.first_block));
        if let Some((_, _, label)) = headings.iter().rev().find(|(path, l, _)| *l == level && *path <= top) {
            use wordcraft_doc::section::ChapterSep;
            let sep = match sect.chapter_sep.unwrap_or(ChapterSep::Hyphen) {
                ChapterSep::Hyphen => "-",
                ChapterSep::Period => ".",
                ChapterSep::Colon => ":",
                ChapterSep::EmDash => "—",
                ChapterSep::EnDash => "–",
            };
            page.chapter = format!("{label}{sep}");
        }
    }
}

pub(crate) fn headers_footers(ctx: &mut Ctx, pages: &mut [Page], sections: &[(usize, &SectionProps)], totals: &Totals) {
    let total = pages.len() as u32;
    let hf = Arc::clone(&ctx.hf);
    let even_odd = ctx.doc.settings.even_odd_headers;
    // The headings come from the body: its deletions are left out as the body leaves them out.
    let hide = ctx.opts.hides_deleted(StoryRef::Body);
    let styles = styleref::headers_use_styleref(ctx.doc).then(|| ctx.cache.style_index(ctx.doc, hide));
    let first_of_section: HashSet<usize> = (0..pages.len()).filter(|&i| starts_section(pages, i, sections)).collect();
    for (i, page) in pages.iter_mut().enumerate() {
        let Some((_, sect)) = sections.get(page.section) else { continue };
        // Inherit header/footer references from earlier sections (Word's "link to previous").
        page.hf_slot = header_footer_slot(sect, first_of_section.contains(&i), even_odd, page.number);
        let heads = hf.heads.set(page.section);
        let hid = part_for_slot(heads, page.hf_slot);
        let fid = part_for_slot(hf.feet.set(page.section), page.hf_slot);
        // The blank page putting the next section on its side shows no header or footer. It
        // still uses its slot's parts, so editing its header or footer edits the section's
        // existing part instead of putting a new empty one in its place.
        if page.blank {
            page.header.clear();
            page.footer.clear();
            let exists = |id: Option<u32>| id.filter(|id| ctx.doc.parts.contains_key(id));
            (page.header_story, page.footer_story) = (exists(hid), exists(fid));
            continue;
        }
        ctx.fields.page = page.number;
        ctx.fields.page_format = sect.page_num_format;
        ctx.fields.chapter = page.chapter.clone();
        ctx.fields.pages = total;
        ctx.fields.section_pages = totals.section(page.section);
        ctx.fields.section = page.section as u32 + 1;
        // STYLEREF: the body paragraphs on this page.
        ctx.fields.styleref = styles.as_ref().map(|ix| {
            let paths = page.items.iter().filter_map(|it| match it {
                Placed::Lines { story: StoryRef::Body, path, .. } => Some(path),
                _ => None,
            });
            (ix.clone(), ix.page_at(paths, page.first_block))
        });
        let w = sect.text_width();
        let x = sect.text_left(ctx.mirror);
        if let Some(id) = hid
            && let Some(part) = ctx.doc.parts.get(&id)
        {
            let blocks = part.blocks.clone();
            let even = even_gutter_sect(ctx.even_gutter, sect, page.number);
            let frame = PageFrame {
                sect,
                margin_area: Some((page.body.y, page.body.bottom())),
                origin: (x, sect.header),
                number: page.number,
                mirror: ctx.mirror,
            }
            .gutter_moved(even.as_ref());
            let base = hf.defining_width(false, page.section, hid);
            let lay_header = |ctx: &mut Ctx, frame: PageFrame| {
                with_pin(ctx, id, sect, page.number, frame.margin_area, |ctx| {
                    with_pct_base(ctx, base, |c| layout_box(c, BoxInput::other(StoryRef::Part(id), &blocks, w, 0, Some(frame))))
                })
            };
            let (laid, behind, front, _) =
                lay_header_box(ctx, frame, sect.header, page.body.y, measured_for_body(sect, heads, page.hf_slot, id), |ctx, frame| {
                    let res = lay_header(ctx, frame);
                    (res.0.height, res)
                });
            let mut items = laid.items;
            if !sect.top_exact()
                && let Some(cut) = half_page_cut(&items, StoryRef::Part(id), &blocks, sect.page_h)
            {
                clip_header(&mut items, StoryRef::Part(id), &blocks, cut);
            }
            for it in &mut items {
                it.translate(x, sect.header);
            }
            page.header = behind.into_iter().chain(items).chain(front).collect();
            page.header_story = Some(id);
        }
        if let Some(id) = fid
            && let Some(part) = ctx.doc.parts.get(&id)
        {
            let blocks = part.blocks.clone();
            let base = hf.defining_width(true, page.section, fid);
            // The footer's height fixes where it sits, which page-relative floats need.
            let (h, ..) = with_pin(ctx, id, sect, page.number, None, |ctx| {
                with_pct_base(ctx, base, |c| layout_box(c, BoxInput::other(StoryRef::Part(id), &blocks, w, 0, None)).height)
            });
            let even = even_gutter_sect(ctx.even_gutter, sect, page.number);
            let frame = PageFrame { sect, margin_area: None, origin: (x, sect.page_h - sect.footer - h), number: page.number, mirror: ctx.mirror }
                .gutter_moved(even.as_ref());
            let (mut items, behind, front, _) = with_pin(ctx, id, sect, page.number, frame.margin_area, |ctx| {
                with_pct_base(ctx, base, |c| layout_box(c, BoxInput::other(StoryRef::Part(id), &blocks, w, 0, Some(frame))).items)
            });
            for it in &mut items {
                it.translate(x, sect.page_h - sect.footer - h);
            }
            page.footer = behind.into_iter().chain(items).chain(front).collect();
            page.footer_story = Some(id);
        }
    }
    ctx.fields.styleref = None;
    ctx.fields.chapter.clear();
}

/// Mirrored margins: even pages have the inside margin (and gutter) on the right, so their
/// header, text, notes and footer move to start at the outside margin. Page borders, measured
/// from the page edge, stay. With `gutter_only` (Different odd and even pages without mirrored
/// margins, [`Ctx::even_gutter`]) only the gutter moves to the right of even pages, so what is
/// on them moves left by the gutter; a gutter `w:rtlGutter` already puts on the right stays.
pub(crate) fn mirror_even_pages(pages: &mut [Page], sections: &[(usize, &SectionProps)], gutter_only: bool) {
    for page in pages.iter_mut().filter(|p| p.number % 2 == 0) {
        let Some((_, s)) = sections.get(page.section) else { continue };
        let dx = if !gutter_only {
            s.margin_right - s.margin_left - s.gutter
        } else if s.rtl_gutter {
            0.0
        } else {
            -s.gutter
        };
        if dx.abs() < 0.001 || !dx.is_finite() {
            continue;
        }
        // The page's own borders lead its items (a `firstPage` border is on one page only).
        for it in page.items.iter_mut().skip(page.borders).chain(page.header.iter_mut()).chain(page.footer.iter_mut()) {
            it.translate(dx, 0.0);
        }
        page.body.x += dx;
    }
}

/// Where a header stops: the top of its first in-flow line or top-level table row whose bottom
/// lies more than half the page height below the top of the header's content (box coordinates,
/// the header's origin at 0). A header is never taller than that: the line or row that crosses
/// it is not printed, nor is anything after it, and the body starts below what is kept (a row
/// is dropped whole, as header rows never split). `None` for a header within the limit, which
/// lays out unchanged. Measured in Word on Letter, Letter landscape and A4 pages with header
/// distances of 18, 36 and 72pt: the limit doesn't depend on the margins. The header's first
/// line or row always stays, so a header is never left out altogether. Floating tables, text
/// frames and turned text are positioned on their own and don't count.
pub(crate) fn half_page_cut(items: &[Placed], story: StoryRef, blocks: &[Arc<Block>], page_h: f32) -> Option<f32> {
    let limit = page_h / 2.0;
    if !limit.is_finite() || limit <= 0.0 {
        return None;
    }
    // Every in-flow line and top-level row: (top, bottom).
    let mut units: Vec<(f32, f32)> = Vec::new();
    // Top-level tables' rows: (table, row) -> (top, bottom).
    let mut rows: HashMap<(u32, usize), (f32, f32)> = HashMap::new();
    for it in items {
        match it {
            Placed::Lines { story: s, path, para, l0, l1, y, turn, .. } if *s == story && path.0.len() == 1 => {
                if turn.is_turned() || para.rp.frame.is_some() {
                    continue;
                }
                let Some(first) = para.lines.get(*l0) else { continue };
                for line in para.lines.iter().take(*l1).skip(*l0) {
                    let top = y + line.top - first.top;
                    units.push((top, top + line.height));
                }
            }
            Placed::Cell { rect, table, row, story: s, .. } if *s == story && table.0.len() == 1 => {
                let Some(&t) = table.0.first() else { continue };
                if floating_table(blocks, t) {
                    continue;
                }
                let e = rows.entry((t, *row)).or_insert((rect.y, rect.bottom()));
                e.0 = e.0.min(rect.y);
                e.1 = e.1.max(rect.bottom());
            }
            _ => {}
        }
    }
    // A row ends where the next one starts (a merged cell reaches further down), the last at
    // its cells' bottom.
    for (&(t, r), &(top, bottom)) in &rows {
        let bottom = rows.get(&(t, r.saturating_add(1))).map_or(bottom, |next| next.0);
        units.push((top, bottom));
    }
    units.retain(|(top, bottom)| top.is_finite() && bottom.is_finite());
    units.sort_by(|a, b| a.0.total_cmp(&b.0));
    let first_top = units.first()?.0;
    let cut = units.iter().filter(|(top, bottom)| *top > first_top + 0.01 && *bottom > limit + 0.01).map(|u| u.0).fold(f32::INFINITY, f32::min);
    cut.is_finite().then_some(cut)
}

/// Whether the header's top-level block `i` is a floating table.
fn floating_table(blocks: &[Arc<Block>], i: u32) -> bool {
    blocks.get(i as usize).is_some_and(|b| matches!(&**b, Block::Table(t) if t.props.float.is_some()))
}

/// Leaves out of a header's `items` (box coordinates) what lies below `cut` (see
/// [`half_page_cut`]): its lines, table cells, shading, borders and inline pictures. Floating
/// objects, floating tables and text boxes anchored in the header stay as they are.
pub(crate) fn clip_header(items: &mut Vec<Placed>, story: StoryRef, blocks: &[Arc<Block>], cut: f32) {
    const EPS: f32 = 0.01;
    // Floating tables keep their cells, shading and borders.
    let kept: Vec<Rect> = items
        .iter()
        .filter_map(|it| match it {
            Placed::Cell { rect, table, story: s, .. } if *s == story && table.0.first().is_some_and(|&t| floating_table(blocks, t)) => Some(*rect),
            _ => None,
        })
        .collect();
    let in_kept = |x: f32, y: f32| kept.iter().any(|r| x >= r.x - EPS && x <= r.right() + EPS && y >= r.y - EPS && y <= r.bottom() + EPS);
    let mut cut_paths: Vec<Path> = Vec::new();
    items.retain_mut(|it| match it {
        Placed::Lines { story: s, path, para, l0, l1, y, .. } if *s == story => {
            if path.0.first().is_some_and(|&t| floating_table(blocks, t)) {
                return true;
            }
            let Some(first) = para.lines.get(*l0) else { return true };
            let first_top = first.top;
            let keep = para.lines.iter().take(*l1).skip(*l0).take_while(|l| *y + l.top - first_top < cut - EPS).count();
            let end = l0.saturating_add(keep);
            if end < *l1 {
                cut_paths.push(path.clone());
                *l1 = end;
            }
            *l1 > *l0
        }
        Placed::Cell { rect, story: s, table, .. } if *s == story => {
            table.0.first().is_some_and(|&t| floating_table(blocks, t)) || clamp_rect(rect, cut, EPS)
        }
        Placed::Fill { rect, .. } => in_kept(rect.x, rect.y) || clamp_rect(rect, cut, EPS),
        Placed::Rule { x0, y0, x1, y1, .. } => {
            if in_kept(*x0, *y0) && in_kept(*x1, *y1) {
                return true;
            }
            if y0.min(*y1) >= cut - EPS && y0.max(*y1) > cut + EPS {
                return false;
            }
            // A border running on past the cut (a cell's side) stops there.
            *y0 = if *y0 > cut + EPS { cut } else { *y0 };
            *y1 = if *y1 > cut + EPS { cut } else { *y1 };
            true
        }
        _ => true,
    });
    // Inline pictures on the lines left out.
    items.retain(|it| match it {
        Placed::Image { rect, story: s, path, .. } | Placed::Graphic { rect, story: s, path, .. } if *s == story => {
            !(rect.y >= cut - EPS && cut_paths.contains(path))
        }
        _ => true,
    });
}

/// Keeps a box that starts above `cut`, cut off there; `false` for one that starts at or below it.
fn clamp_rect(rect: &mut Rect, cut: f32, eps: f32) -> bool {
    if rect.y >= cut - eps {
        return false;
    }
    if rect.bottom() > cut {
        rect.h = cut - rect.y;
    }
    true
}
