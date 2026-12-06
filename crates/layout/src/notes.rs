use super::boxes::{BoxContext, BoxInput, BoxLayout, layout_box};
use super::ctx::Ctx;
use super::floats::left_out_objects;
use super::page::PageBuilder;
use super::placed::Placed;
use super::{
    Block, Blocks, Border, Document, HashMap, HideDeleted, InlineObject, Page, ParaLayout, Paragraph, Rect, StoryRef, TextDirection, fields, para,
};

/// Footnote and endnote numbers (each kind counted separately), in document order, as each
/// section's options say: starting at its "start at", numbered on, or starting again in each
/// section or (footnotes) on each page. `pages` gives the page each footnote was placed on by an
/// earlier pass (empty: numbered on). With `hide_deleted`, notes whose reference mark is a
/// tracked deletion are left out, as in the final text.
pub(crate) fn note_info(doc: &Document, hide_deleted: HideDeleted, pages: &HashMap<u32, usize>) -> HashMap<u32, fields::NoteNum> {
    use wordcraft_doc::section::NoteRestart;
    let sections = doc.sections();
    let opts: Vec<[wordcraft_doc::section::NoteOptions; 2]> =
        sections.iter().map(|(_, s)| [doc.note_options(s, false), doc.note_options(s, true)]).collect();
    let mut m = HashMap::new();
    // Per kind (footnotes, endnotes): the last number, and the section and page of the last note.
    let mut last: [Option<(u32, usize, Option<usize>)>; 2] = [None, None];
    let mut order = [0u32; 2];
    let mut si = 0usize;
    // Reading order, text boxes included where they are. A hidden reference mark still takes
    // its number, as in Word; a deleted one (or one in a deleted or hidden text box) does not,
    // and `para_notes` doesn't place its note either.
    let mut cur: Option<(usize, Vec<bool>)> = None;
    doc.objects_in_reading_order_by_block(&mut |block, p, k| {
        let key = p as *const Paragraph as usize;
        if cur.as_ref().is_none_or(|(at, _)| *at != key) {
            let gone = left_out_objects(doc, p, None, true, hide_deleted);
            cur = Some((key, (0..p.objects.len()).map(gone).collect()));
        }
        if cur.as_ref().is_some_and(|(_, gone)| gone.get(k).copied().unwrap_or(false)) {
            return false;
        }
        if let Some(InlineObject::NoteRef { kind, id, custom }) = p.objects.get(k) {
            while sections.get(si).is_some_and(|(end, _)| block > *end) && si + 1 < sections.len() {
                si += 1;
            }
            let ki = usize::from(*kind == wordcraft_doc::para::NoteKind::Endnote);
            let Some(o) = opts.get(si).and_then(|o| o.get(ki)) else { return true };
            let page = if ki == 0 { pages.get(id).copied() } else { None };
            let Some(slot) = last.get_mut(ki) else { return true };
            let n = match *slot {
                None => o.num_start,
                Some((prev, psect, ppage)) => {
                    let again = match o.num_restart {
                        NoteRestart::Continuous => false,
                        NoteRestart::EachSect => psect != si,
                        NoteRestart::EachPage => page.is_some() && page != ppage,
                    };
                    if again { o.num_start } else { prev.saturating_add(1) }
                }
            };
            // A custom mark (ECMA-376 §17.11.14 `w:customMarkFollows`) shows its own text and takes
            // no number: the next automatic note goes on from the one before it.
            if custom.is_empty() {
                *slot = Some((n, si, page));
            }
            let ord = order.get_mut(ki).map(|c| {
                *c = c.saturating_add(1);
                *c
            });
            m.insert(*id, fields::NoteNum { n, fmt: o.num_fmt, section: si, order: ord.unwrap_or(0) });
        }
        true
    });
    m
}

/// The number each footnote and endnote shows, in its section's number format (part id → mark),
/// counted in document order with tracked deletions left out (as in the final text). Notes
/// numbered again on each page count on here: the page they land on needs a layout.
pub fn note_marks(doc: &Document) -> HashMap<u32, String> {
    note_info(doc, HideDeleted::ALL, &HashMap::new()).into_iter().map(|(id, n)| (id, n.fmt.format(n.n))).collect()
}

/// Note part ids → numbers, numbered on (see [`note_info`]).
#[cfg(test)]
pub(crate) fn note_numbers(doc: &Document, hide_deleted: HideDeleted) -> HashMap<u32, u32> {
    note_info(doc, hide_deleted, &HashMap::new()).into_iter().map(|(id, n)| (id, n.n)).collect()
}

/// The page each footnote's text starts on.
pub(crate) fn footnote_pages(doc: &Document, pages: &[Page]) -> HashMap<u32, usize> {
    let mut m = HashMap::new();
    for (pi, p) in pages.iter().enumerate() {
        for it in &p.items {
            if let Placed::Lines { story: StoryRef::Part(id), .. } | Placed::Cell { story: StoryRef::Part(id), .. } = it
                && doc.parts.get(id).is_some_and(|part| part.kind == wordcraft_doc::PartKind::Footnote)
            {
                m.entry(*id).or_insert(pi);
            }
        }
    }
    m
}

/// Height of the default footnote separator when the document's Normal style can't give one
/// (see [`default_sep_h`]).
pub(crate) const NOTE_SEP: f32 = 12.0;

/// Length of the default (short) note separator line.
pub(crate) const NOTE_SEP_W: f32 = 144.0;

/// The story of text drawn on a page that belongs to no story of the document (line numbers,
/// note separators and continuation notices): not hit by clicks.
pub const DECOR_STORY: StoryRef = StoryRef::Part(u32::MAX);

/// A note separator or continuation notice laid out from y = 0 (its items and height).
pub(crate) type SepBox = (Vec<Placed>, f32);

/// The document's own footnote or endnote separators and continuation notice, laid out (`None`:
/// the defaults).
#[derive(Clone)]
pub(crate) struct NoteSeps {
    pub(crate) sep: Option<SepBox>,
    pub(crate) cont: Option<SepBox>,
    pub(crate) notice: Option<SepBox>,
    /// Height of the default separator, used for `sep` / `cont` when the document has no story
    /// for them ([`default_sep_h`]).
    pub(crate) default_h: f32,
    /// Font size of the default separator ([`default_sep_size`]): its line is [`sep_weight`] of
    /// it thick and sits [`sep_rise`] of it above the separator's bottom.
    pub(crate) default_size: f32,
}

impl Default for NoteSeps {
    fn default() -> Self {
        NoteSeps { sep: None, cont: None, notice: None, default_h: NOTE_SEP, default_size: NORMAL_SIZE }
    }
}

/// The font size Word gives text with no size of its own (ECMA-376 Part 1 §17.3.2.38), points.
const NORMAL_SIZE: f32 = 10.0;

/// Thickness of a note separator line drawn at `size` pt: Word draws it 1/20 of the separator's
/// font size thick (measured in Word 16.0.20527: 8 pt -> 0.36, 12 pt -> 0.60, 24 pt -> 1.20 pt,
/// on its 0.12 pt device grid).
pub(crate) fn sep_weight(size: f32) -> f32 {
    sep_size(size) / 20.0
}

/// A separator font size as Word uses it for the line: a size that isn't one is
/// [`NORMAL_SIZE`], and it is at most 1638 pt.
fn sep_size(size: f32) -> f32 {
    if size.is_finite() && size > 0.0 { size.min(1638.0) } else { NORMAL_SIZE }
}

/// How far above the bottom of its separator line (where the first note's line starts) Word
/// draws the centre of a note separator line drawn at `size` pt: its bottom edge 0.42 x the size
/// above the note, whatever the font or the note text's size (measured in Word 16.0.20527:
/// 8 pt -> 3.28, 10 pt -> 4.12, 12 pt -> 5.08, 28 pt -> 11.68 pt), plus half its thickness.
pub(crate) fn sep_rise(size: f32) -> f32 {
    0.42 * sep_size(size) + sep_weight(size) / 2.0
}

/// Font size of the built-in separator: the Normal style's.
pub(crate) fn default_sep_size(doc: &wordcraft_doc::Document) -> f32 {
    sep_size(doc.styles.para_style_props("Normal").1.size.unwrap_or(NORMAL_SIZE))
}

/// Height of the default footnote separator, as Word lays it out: an empty paragraph in the
/// document's Normal style holding the separator line, one single-spaced line of the Normal
/// style's font at its size (the style's paragraph spacing, line spacing and the document grid
/// don't count). [`NOTE_SEP`] when the document has no usable Normal style.
pub(crate) fn default_sep_h(ctx: &mut Ctx, width: f32) -> f32 {
    let styles = &ctx.doc.styles;
    if styles.get("Normal").is_none() {
        return NOTE_SEP;
    }
    // The size as stored (resolving clamps it): one that isn't a size leaves the default.
    if styles.para_style_props("Normal").1.size.is_some_and(|s| !s.is_finite() || s <= 0.0) {
        return NOTE_SEP;
    }
    let mut p = Paragraph::new().styled("Normal");
    p.props.space_before = Some(0.0);
    p.props.space_after = Some(0.0);
    p.props.space_before_auto = Some(false);
    p.props.space_after_auto = Some(false);
    p.props.line_spacing = Some(wordcraft_doc::props::LineSpacing::Multiple(1.0));
    p.props.snap_to_grid = Some(false);
    let blocks: Blocks = vec![std::sync::Arc::new(Block::Para(p))];
    let h = layout_box(ctx, BoxInput::other(DECOR_STORY, &blocks, width.max(1.0), 0, None)).height;
    if h.is_finite() && h > 0.0 { h } else { NOTE_SEP }
}

impl NoteSeps {
    /// Lay out `seps` `width` wide.
    pub(crate) fn new(ctx: &mut Ctx, seps: &wordcraft_doc::NoteSeparators, width: f32) -> NoteSeps {
        let mut lay = |blocks: &Option<Blocks>, separator| blocks.as_ref().map(|b| sep_box(ctx, b, width, separator));
        NoteSeps {
            sep: lay(&seps.separator, true),
            cont: lay(&seps.continuation_separator, true),
            notice: lay(&seps.continuation_notice, false),
            default_h: NOTE_SEP,
            default_size: default_sep_size(ctx.doc),
        }
    }
    /// Height of the separator above a page's notes (`cont`: the continuation separator, when the
    /// first is continued from the page before).
    pub(crate) fn sep_h(&self, cont: bool) -> f32 {
        let own = if cont { &self.cont } else { &self.sep };
        own.as_ref().map_or(self.default_h, |s| s.1)
    }
    /// Height of the notice below a note that continues on the next page.
    pub(crate) fn notice_h(&self) -> f32 {
        self.notice.as_ref().map_or(0.0, |s| s.1)
    }
    /// The room a page's footnotes take besides the notes themselves: the separator above them
    /// (see [`Self::sep_h`]) and, when the document has a continuation notice, its height below
    /// them. Word keeps the notice's room on every page with footnotes, empty when no note
    /// continues (Word 16.0.20527: the notes of a report end the notice's height above the
    /// bottom margin on every page), so the page holds the same lines whether or not one splits.
    pub(crate) fn area_h(&self, cont: bool) -> f32 {
        self.sep_h(cont) + self.notice_h()
    }
}

/// A note separator or continuation notice story (`blocks`) laid out `width` wide. A footnote
/// separator (`trim_after`) doesn't reserve its last paragraph's space after.
fn sep_box(ctx: &mut Ctx, blocks: &Blocks, width: f32, trim_after: bool) -> SepBox {
    let mut input = BoxInput::other(DECOR_STORY, blocks, width, 0, None);
    if trim_after {
        input.context = BoxContext::FootnoteSeparator;
    }
    let bl = layout_box(ctx, input);
    let mut items = bl.items;
    items.extend(separator_rules(blocks, &items));
    (items, bl.height)
}

/// The lines drawn by the note separators (see [`InlineObject::note_separator`]) in a separator
/// story's laid-out `items` (`blocks` its paragraphs): across each one's place in its line,
/// [`sep_rise`] of its run's size above the line's bottom.
fn separator_rules(blocks: &Blocks, items: &[Placed]) -> Vec<Placed> {
    let mut rules = Vec::new();
    for it in items {
        let Placed::Lines { para, path, l0, l1, x, y, turn: TextDirection::Horizontal, .. } = it else { continue };
        let [i] = path.0.as_slice() else { continue };
        let Some(Block::Para(p)) = blocks.get(*i as usize).map(|b| &**b) else { continue };
        let Some(first) = para.lines.get(*l0) else { continue };
        for line in para.lines.get(*l0..*l1).unwrap_or(&[]) {
            for k in line.c0..line.c1 {
                let Some(para::ClKind::Object(oi)) = para.clusters.get(k).map(|c| c.kind) else { continue };
                if p.objects.get(oi).and_then(InlineObject::as_note_separator).is_none() {
                    continue;
                }
                let (Some(a), Some(b)) = (line.cl_left(k), line.cl_right(k)) else { continue };
                let size = para.clusters.get(k).and_then(|c| para.styles.get(c.style as usize)).map_or(NORMAL_SIZE, |st| st.rc.size);
                let ry = y + line.top - first.top + line.height - sep_rise(size);
                let border = Border::single(sep_weight(size));
                rules.push(Placed::Rule { x0: x + a.min(b), y0: ry, x1: x + a.max(b), y1: ry, border });
            }
        }
    }
    rules
}

/// The most pages added after the body for footnotes still continuing.
pub(crate) const MAX_NOTE_PAGES: usize = 10_000;

/// A footnote waiting for the bottom of a page: its items laid out from y = 0, and its height.
#[derive(Clone)]
pub(crate) struct NoteBox {
    pub(crate) id: u32,
    pub(crate) items: Vec<Placed>,
    pub(crate) h: f32,
    /// The rest of a note that didn't fit on an earlier page (drawn below the continuation
    /// separator).
    pub(crate) cont: bool,
    /// The space after the note's last paragraph, inside `h`: when the note is the last on its
    /// page, Word lets it hang into the bottom margin, so it doesn't count when fitting the notes
    /// (Microsoft 365 Word, compatibility mode 11).
    pub(crate) hang: f32,
}

/// The height a page's note stack needs to fit (without separator): all of every note but the
/// space after the last note's last paragraph ([`NoteBox::hang`]).
pub(crate) fn stack_fit_h<'a>(notes: impl IntoIterator<Item = &'a NoteBox>) -> f32 {
    let mut last = 0.0;
    let mut sum = 0.0;
    for n in notes {
        sum += n.h;
        last = n.hang;
    }
    (sum - last).max(0.0)
}

/// The vertical extent of an item laid out in a horizontal frame.
pub(crate) fn v_span(it: &Placed) -> (f32, f32) {
    it.vertical_span()
}

impl NoteBox {
    /// Lines of the note's own paragraphs, which may be split between pages (not those of its
    /// tables or text boxes).
    fn splittable(&self, it: &Placed) -> bool {
        matches!(it, Placed::Lines { story: StoryRef::Part(s), path, turn: TextDirection::Horizontal, .. } if *s == self.id && path.0.len() == 1)
    }

    /// Where the note may be split, ascending: the bottoms of its lines that have more lines
    /// below them and don't cut through a picture, table or other unsplittable item.
    pub(crate) fn cuts(&self) -> Vec<f32> {
        let blocked: Vec<(f32, f32)> =
            self.items.iter().filter(|it| !self.splittable(it) && !matches!(it, Placed::Fill { .. } | Placed::Rule { .. })).map(v_span).collect();
        let mut last_top = f32::MIN;
        let mut cuts = Vec::new();
        for it in &self.items {
            let Placed::Lines { para, l0, l1, y, .. } = it else { continue };
            if !self.splittable(it) {
                continue;
            }
            let Some(first) = para.lines.get(*l0) else { continue };
            for l in para.lines.get(*l0..*l1).unwrap_or(&[]) {
                last_top = last_top.max(y + l.top - first.top);
                cuts.push(y + l.top - first.top + l.height);
            }
        }
        cuts.retain(|&b| b > 0.01 && b <= last_top + 0.01 && !blocked.iter().any(|&(t, e)| t < b - 0.01 && e > b + 0.01));
        cuts.sort_by(f32::total_cmp);
        cuts.dedup_by(|a, b| (*a - *b).abs() < 0.01);
        cuts
    }

    /// Where the note may be split with its paragraphs' widow/orphan control kept, ascending.
    pub(crate) fn kept_cuts(&self) -> Vec<f32> {
        let mut cuts = self.cuts();
        if cuts.is_empty() {
            return cuts;
        }
        // Collect the first and penultimate line bottoms that would leave an orphan or
        // widow. A continued fragment can still have the paragraph's last line.
        let mut forbidden = Vec::new();
        for it in self.items.iter().filter(|it| self.splittable(it)) {
            let Placed::Lines { para, l0, l1, y, .. } = it else { continue };
            let n = para.lines.len();
            if !para.rp.widow_control || n < 2 {
                continue;
            }
            let Some(first) = para.lines.get(*l0) else { continue };
            let line_bottom = |k: usize| para.lines.get(k).map(|l| y + l.top - first.top + l.height);
            if *l0 == 0 && *l1 >= 2 {
                forbidden.extend(line_bottom(0));
            }
            if *l1 == n {
                forbidden.extend(line_bottom(n - 2));
            }
        }
        // Non-finite bottoms cannot be within the cut tolerance.
        forbidden.retain(|end| end.is_finite());
        if forbidden.is_empty() {
            return cuts;
        }
        forbidden.sort_by(f32::total_cmp);
        let mut next = 0;
        cuts.retain(|&cut| {
            while let Some(&end) = forbidden.get(next) {
                if (end - cut).abs() < 0.01 {
                    return false;
                }
                if end >= cut {
                    break;
                }
                next += 1;
            }
            true
        });
        cuts
    }

    /// The least of the note that must stay with its reference: its first line, or more under
    /// widow/orphan control (all of it if it can't be split).
    pub(crate) fn first_piece(&self) -> f32 {
        // Widow/orphan control may keep more lines together (two, or a short paragraph whole).
        self.kept_cuts().first().copied().unwrap_or(self.h).min(self.h)
    }

    /// Split the note at line bottom `cut`: the part above (`cut` tall) and the rest, moved up to
    /// start at 0 and marked as a continuation.
    pub(crate) fn split(self, cut: f32) -> (NoteBox, NoteBox) {
        let (mut head, mut tail) = (Vec::new(), Vec::new());
        for it in self.items {
            let (top, bottom) = v_span(&it);
            if bottom <= cut + 0.01 {
                head.push(it);
                continue;
            }
            if top >= cut - 0.01 {
                tail.push(it);
                continue;
            }
            match it {
                Placed::Lines { story, path, para, l0, l1, x, y, turn } => {
                    let Some(first) = para.lines.get(l0) else { continue };
                    let ft = first.top;
                    // The first line that ends below the cut starts the tail.
                    let k = (l0..l1).find(|&k| para.lines.get(k).is_none_or(|l| y + l.top - ft + l.height > cut + 0.01)).unwrap_or(l1);
                    let ky = para.lines.get(k).map_or(y, |l| y + l.top - ft);
                    if k > l0 {
                        head.push(Placed::Lines { story, path: path.clone(), para: para.clone(), l0, l1: k, x, y, turn });
                    }
                    if k < l1 {
                        tail.push(Placed::Lines { story, path, para, l0: k, l1, x, y: ky, turn });
                    }
                }
                Placed::Fill { rect, color } => {
                    head.push(Placed::Fill { rect: Rect::new(rect.x, rect.y, rect.w, cut - rect.y), color });
                    tail.push(Placed::Fill { rect: Rect::new(rect.x, cut, rect.w, rect.y + rect.h - cut), color });
                }
                Placed::Rule { x0, y0, x1, y1, border } => {
                    head.push(Placed::Rule { x0, y0: y0.min(cut), x1, y1: y1.min(cut), border });
                    tail.push(Placed::Rule { x0, y0: y0.max(cut), x1, y1: y1.max(cut), border });
                }
                // Not split (cuts avoid them): stays above.
                other => head.push(other),
            }
        }
        // The rest starts at its first line (the space between paragraphs goes with the break).
        let start = tail.iter().filter(|it| matches!(it, Placed::Lines { .. })).map(|it| v_span(it).0).fold(f32::MAX, f32::min);
        let start = if start == f32::MAX { cut } else { start.max(cut) };
        for it in &mut tail {
            it.translate(0.0, -start);
            // Shading cut at the break starts at the rest's top.
            if let Placed::Fill { rect, .. } = it
                && rect.y < 0.0
            {
                rect.h = (rect.h + rect.y).max(0.0);
                rect.y = 0.0;
            }
        }
        let rest = (self.h - start).max(0.0);
        let hang = self.hang.min(rest);
        (NoteBox { id: self.id, items: head, h: cut, cont: self.cont, hang: 0.0 }, NoteBox { id: self.id, items: tail, h: rest, cont: true, hang })
    }
}

/// Footnote `id` laid out `width` wide for the bottom of a page (`None`: no such footnote).
///
/// Word lays the footnotes of a document out as one run of paragraphs, in document order: the
/// last paragraph of a footnote and the first of the next footnote are neighbours, wherever the
/// two notes land. So contextual spacing (ECMA-376 §17.3.1.9 `w:contextualSpacing`), which
/// drops the space between neighbours of one style, reaches across notes, as between two
/// paragraphs of one box (`paragraph_spacing` in `boxes.rs`): the note loses its space after when its last paragraph
/// asks for that and the next footnote starts in the same style, and its first paragraph's space
/// before is reduced the same way against the previous footnote's last paragraph.
pub(crate) fn footnote_box(ctx: &mut Ctx, id: u32, width: f32) -> Option<NoteBox> {
    let doc = ctx.doc;
    let part = doc.parts.get(&id).filter(|p| p.kind == wordcraft_doc::PartKind::Footnote)?;
    let BoxLayout { mut items, height, .. } = layout_box(ctx, BoxInput::other(StoryRef::Part(id), &part.blocks, width, 0, None));
    let mut h = height.max(0.0);
    let (prev, next) = footnote_neighbours(ctx, id);
    let end = |note: Option<u32>, last: bool| {
        let blocks = &doc.parts.get(&note?)?.blocks;
        let b = if last { blocks.last() } else { blocks.first() }?;
        match &**b {
            Block::Para(p) => Some(doc.styles.resolve_para_spaced(&p.props, None, !doc.settings.sum_paragraph_spacing)),
            Block::Table(_) | Block::SubDocument(_) => None,
        }
    };
    // The space `layout_box` adds after the box's last paragraph (none when automatic).
    let after_of = |rp: &wordcraft_doc::resolve::ResolvedPara| if rp.after_auto { 0.0 } else { rp.space_after.max(0.0) };
    if let (Some(last), Some(following)) = (end(Some(id), true), end(next, false))
        && last.contextual_spacing
        && last.style == following.style
    {
        // Never above the bottom of the note's own items.
        let floor = items.iter().map(|it| v_span(it).1).fold(0.0f32, f32::max).min(h);
        h = (h - after_of(&last)).max(floor);
    }
    if let (Some(first), Some(before_it)) = (end(Some(id), false), end(prev, true))
        && first.style == before_it.style
    {
        let before = if first.before_auto { 0.0 } else { first.space_before.max(0.0) };
        let mut kept = before;
        if before_it.contextual_spacing {
            kept = (kept - after_of(&before_it)).max(0.0);
        }
        if first.contextual_spacing {
            kept = 0.0;
        }
        // Never above the top of the note's own items.
        let top = items.iter().map(|it| v_span(it).0).fold(f32::MAX, f32::min);
        let top = if top.is_finite() { top.max(0.0) } else { 0.0 };
        let up = (before - kept).clamp(0.0, top);
        if up > 0.0 {
            for it in &mut items {
                it.translate(0.0, -up);
            }
            h = (h - up).max(0.0);
        }
    }
    // What is left below the note's own items of its last paragraph's space after.
    let floor = items.iter().map(|it| v_span(it).1).fold(0.0f32, f32::max);
    // From Word 2013 layout (compatibility mode 15) Word counts that space after when fitting notes.
    let hang = if doc.settings.compat_mode >= wordcraft_doc::COMPAT_MODE_CURRENT {
        0.0
    } else {
        end(Some(id), true).map_or(0.0, |last| after_of(&last).min(h - floor).max(0.0))
    };
    Some(NoteBox { id, items, h, cont: false, hang })
}

/// The footnotes before and after footnote `id` in document order (as numbered in
/// `ctx.fields.notes`), worked out once per layout pass.
fn footnote_neighbours(ctx: &mut Ctx, id: u32) -> (Option<u32>, Option<u32>) {
    let doc = ctx.doc;
    let seq = ctx
        .footnote_seq
        .get_or_insert_with(|| {
            let mut order: Vec<(u32, u32)> = ctx
                .fields
                .notes
                .iter()
                .filter(|(n, _)| doc.parts.get(n).is_some_and(|p| p.kind == wordcraft_doc::PartKind::Footnote))
                .map(|(n, num)| (num.order, *n))
                .collect();
            order.sort_unstable();
            let mut m = HashMap::with_capacity(order.len());
            for (i, (_, n)) in order.iter().enumerate() {
                let prev = i.checked_sub(1).and_then(|k| order.get(k)).map(|(_, p)| *p);
                let next = order.get(i + 1).map(|(_, x)| *x);
                m.insert(*n, (prev, next));
            }
            std::sync::Arc::new(m)
        })
        .clone();
    seq.get(&id).copied().unwrap_or((None, None))
}

/// Passes the layout makes at most for footnotes numbered again on each page: their numbers
/// depend on the pages they land on, which (barely) depend on the numbers' widths.
pub(crate) const MAX_NOTE_PASSES: usize = 3;

/// Place endnotes `ids` below the text so far: a separator (the document's own, else a short
/// line), then each note, moving to the next column or page when one doesn't fit.
pub(crate) fn place_endnotes(ctx: &mut Ctx, pb: &mut PageBuilder, ids: Vec<u32>, block: usize) {
    if ids.is_empty() || pb.web {
        return;
    }
    // The document's own endnote separator, else a short line.
    let width = pb.col_w();
    if let Some((items, h)) = ctx.doc.endnote_separators.separator.as_ref().map(|b| sep_box(ctx, b, width, false)) {
        let (x, y) = (pb.col_x(), pb.y);
        if let Some(pg) = pb.page() {
            pg.items.extend(items.into_iter().map(|mut it| {
                it.translate(x, y);
                it
            }));
        }
        pb.y += h;
    } else {
        // Word's built-in endnote separator is one single-spaced line of the Normal style, like
        // the footnote one (measured in Word 16.0.20527: Normal 10 / 12 / 20 pt).
        let size = default_sep_size(ctx.doc);
        let h = default_sep_h(ctx, width);
        let (x, ry) = (pb.col_x(), pb.y + h - sep_rise(size));
        if let Some(pg) = pb.page() {
            let border = Border::single(sep_weight(size));
            pg.items.push(Placed::Rule { x0: x, y0: ry, x1: x + NOTE_SEP_W, y1: ry, border });
        }
        pb.y += h;
    }
    let mut added = 0usize;
    for id in ids {
        let Some(part) = ctx.doc.parts.get(&id) else { continue };
        let blocks = part.blocks.clone();
        let BoxLayout { items, height: h, .. } = layout_box(ctx, BoxInput::other(StoryRef::Part(id), &blocks, pb.col_w(), 0, None));
        // A note longer than the room left continues at a line break in the next column or on
        // a new page (Word). Each page takes at least a line, so this ends; the page cap is a
        // backstop (the rest then runs off the last page).
        let mut note = NoteBox { id, items, h, cont: false, hang: 0.0 };
        loop {
            let room = pb.bottom - pb.y;
            let cut = if note.h <= room + 0.01 || added >= MAX_NOTE_PAGES {
                None
            } else {
                let cuts = note.cuts();
                match cuts.iter().rev().find(|&&c| c <= room + 0.01).or(cuts.first().filter(|_| pb.at_top())) {
                    Some(&c) => Some(c),
                    None if pb.at_top() => None,
                    None => {
                        pb.advance(block, pb.top);
                        added += 1;
                        continue;
                    }
                }
            };
            let (head, rest) = match cut {
                Some(c) => {
                    let (head, rest) = note.split(c);
                    (head, Some(rest))
                }
                None => (note, None),
            };
            let (x, y) = (pb.col_x(), pb.y);
            if let Some(pg) = pb.page() {
                for mut it in head.items {
                    it.translate(x, y);
                    pg.items.push(it);
                }
            }
            pb.y += head.h;
            let Some(rest) = rest else { break };
            note = rest;
            pb.advance(block, pb.top);
            added += 1;
        }
    }
}

/// Footnotes referenced in a paragraph laid out as `pl`: in its text, and inside its text boxes
/// (on the box's cluster), as (cluster, note id).
pub(crate) fn para_notes(doc: &Document, p: &Paragraph, pl: &ParaLayout) -> Vec<(usize, u32)> {
    let mut notes = pl.notes.clone();
    if p.objects.iter().any(|o| !o.text_boxes().is_empty()) {
        for (ci, c) in pl.clusters.iter().enumerate() {
            if let para::ClKind::Object(oi) = c.kind
                && let Some(o) = p.objects.get(oi).filter(|o| !o.frame().is_some_and(|(_, _, f)| f.hidden))
            {
                for id in o.text_boxes() {
                    notes.extend(doc.notes_in_text_box(id).into_iter().map(|n| (ci, n)));
                }
            }
        }
    }
    notes
}

/// Footnotes referenced in the cell lines of a placed table row (or part of one) go to the
/// bottom of the page, like those of body paragraphs; notes that don't fit there continue on
/// the next page (see [`PageBuilder::flush_notes`]).
pub(crate) fn table_notes(ctx: &mut Ctx, pb: &mut PageBuilder, items: &[Placed]) {
    if pb.web {
        return;
    }
    let mut ids: Vec<u32> = Vec::new();
    for it in items {
        let Placed::Lines { story: StoryRef::Body, para, l0, l1, .. } = it else { continue };
        let (Some(a), Some(b)) = (para.lines.get(*l0), para.lines.get(l1.saturating_sub(1))) else { continue };
        for (ci, id) in &para.notes {
            if *ci >= a.c0 && *ci < b.c1 && !ids.contains(id) && !pb.notes.iter().any(|n| n.id == *id) {
                ids.push(*id);
            }
        }
    }
    let before = pb.notes_h();
    for id in ids {
        if let Some(note) = footnote_box(ctx, id, pb.note_w()) {
            pb.page_footnote_refs = true;
            pb.notes.push(note);
        }
    }
    pb.bottom -= pb.notes_h() - before;
}
