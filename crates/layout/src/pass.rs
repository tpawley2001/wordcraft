use std::collections::VecDeque;

use super::cache::{LayoutCache, Totals, env_hash, hash_of};
use super::ctx::{Ctx, Pass, with_pct_base};
use super::fields::{BOOKMARK_NOT_DEFINED, BookmarkPages};
use super::floats::{EarlyFloats, WrapArea, early_covered, floating, left_out_objects, wrap_area};
use super::flow::{OutlinePass, place_outline_para, place_para};
use super::headers::{
    HfLinks, bookmark_names, bookmark_pages, first_page_number, headers_footers, headers_footers_refer_to_pages, marks_key, mirror_even_pages,
    section_side,
};
use super::notes::{MAX_NOTE_PAGES, NOTE_SEP, NoteSeps, default_sep_h, default_sep_size, note_info, place_endnotes};
use super::page::{PageBuilder, Pin, body_top_for, foot_top_for, item_bottom};
use super::placed::Placed;
use super::table_flow::place_table;
use super::{
    Arc, Block, Counters, DocLayout, Document, FieldCtx, HashMap, HashSet, InlineObject, LayoutOptions, Page, Paragraph, Path, SectionProps,
    SectionStart, StoryRef, TextDirection, ViewMode, balloons, outline, para, vertical,
};
use wordcraft_doc::legacy_form::LegacyForm;

/// How the view lays the document out: `web` for the continuous views, `reflow` for those and
/// the reading view, which both ignore the sections' page geometry.
#[derive(Clone, Copy)]
struct Mode {
    web: bool,
    reflow: bool,
}

impl Mode {
    fn of(view: ViewMode) -> Self {
        let web = matches!(view, ViewMode::Web | ViewMode::Draft | ViewMode::Outline);
        Mode { web, reflow: web || view == ViewMode::Read }
    }
}

/// Where a section's pages start and end: the body below the headers (on the first page, and on
/// the others) and the foot above the footers.
struct Tops {
    body: f32,
    first: f32,
    even: f32,
    foot: f32,
    first_foot: f32,
    even_foot: f32,
}

/// A section being laid out: its index, its properties as laid out (turned for vertical text),
/// how it starts and its [`Tops`].
struct Sec<'p> {
    si: usize,
    sect: &'p SectionProps,
    page_format: wordcraft_doc::section::NumFormat,
    start: SectionStart,
    tops: Tops,
}

/// Forget cached layouts made for another environment, and what the last pass used.
fn reset_cache(doc: &Document, cache: &mut LayoutCache, opts: &LayoutOptions) {
    let env = env_hash(doc, opts);
    if env != cache.env {
        cache.paras.clear();
        cache.measures.clear();
        cache.env = env;
    }
    cache.used.clear();
}

/// The walk state at the start of a pass, with the note references the body shows and the pages
/// of the bookmarks its `PAGEREF`s show (`None` until output has found them).
fn new_ctx<'a>(
    doc: &'a Document,
    cache: &'a mut LayoutCache,
    opts: &'a LayoutOptions,
    (note_pages, marks, totals): (&HashMap<u32, usize>, Option<&Arc<BookmarkPages>>, &Totals),
    page_sections: Vec<(usize, &'a SectionProps)>,
) -> Ctx<'a> {
    let notes = note_info(doc, opts.hides_deleted(StoryRef::Body), note_pages);
    let notes_hash = hash_of(&{
        let mut v: Vec<_> = notes.iter().map(|(a, b)| (*a, b.n, b.fmt)).collect();
        v.sort_by_key(|(a, ..)| *a);
        v
    });
    Ctx {
        doc,
        numbering: wordcraft_doc::numbering::NumberingIndex::new(&doc.numbering),
        styles: wordcraft_doc::resolve::StyleResolver::new(&doc.styles),
        owners: wordcraft_doc::numbering::ListOwners::new(&doc.styles, &doc.numbering),
        cache,
        opts,
        hide_deleted: opts.hides_deleted(StoryRef::Body),
        turned_cell: None,
        turned_depth: 0,
        counters: Counters::default(),
        part_starts: Arc::new(crate::list_stories::part_starts(doc)),
        fields: FieldCtx {
            page: 1,
            pages: totals.pages,
            section_pages: totals.section(0),
            section: 1,
            notes: Arc::new(notes),
            title: doc.core.title.as_str().into(),
            author: doc.core.creator.as_str().into(),
            filename: opts.filename.clone().unwrap_or_else(|| "".into()),
            filepath: opts.filepath.clone().unwrap_or_else(|| "".into()),
            bookmark_pages: marks.cloned().unwrap_or_default(),
            bookmarks_key: marks_key(marks.map(|m| &**m)),
            output: opts.output_page_refs && marks.is_some(),
            bookmarks: if opts.output_page_refs { Arc::new(bookmark_names(doc)) } else { Arc::default() },
            bookmark_error: opts.bookmark_error.clone().unwrap_or_else(|| BOOKMARK_NOT_DEFINED.into()),
            ..Default::default()
        },
        notes_hash,
        numbers: HashMap::new(),
        eq_count: 0,
        boxes: wordcraft_doc::BoxBudget::default(),
        chains: Default::default(),
        grid: para::Grid::default(),
        cell_grid_off: false,
        uses_totals: false,
        track_totals: true,
        pct_base: None,
        quiet_marks: Vec::new(),
        stacked_marks: Vec::new(),
        mirror: false,
        frame_run: None,
        even_gutter: false,
        table_keys: Vec::new(),
        folded: Vec::new(),
        fitted: HashMap::new(),
        header_tables: HashMap::new(),
        footer_wraps: HashMap::new(),
        pin: None,
        in_framed_table: false,
        fit_cell: false,
        floats_above: HashMap::new(),
        hf: Arc::new(HfLinks::new(page_sections)),
        alphas: Default::default(),
        header_repeats: 0,
        row_tops: Default::default(),
        keep_chain: None,
        footnote_seq: None,
    }
}

/// How section `si` starts on paper. A continuous section whose page width or height differs from
/// the section before starts a new page, as Next Page does: one page has one paper size
/// (ECMA-376 Part 1 §17.6.22 `continuous`, §17.6.13 `pgSz`). A change of margins alone does not.
/// Views without paper (`paper` false: web, draft, outline, read) keep the stored start.
fn effective_start(sections: &[(usize, &SectionProps)], si: usize, paper: bool) -> Option<SectionStart> {
    let sect = sections.get(si)?.1;
    let resized = |prev: &SectionProps| (prev.page_w - sect.page_w).abs() > 0.01 || (prev.page_h - sect.page_h).abs() > 0.01;
    let prev = si.checked_sub(1).and_then(|i| sections.get(i));
    Some(match prev {
        Some((_, prev)) if paper && sect.start == SectionStart::Continuous && resized(prev) => SectionStart::NextPage,
        _ => sect.start,
    })
}

/// A continuous section break after footnote references on the same page starts the next section
/// on a new page, as Next Page does, in a document laid out for an earlier Word (compatibility
/// mode below 15, ECMA-376 Part 1 §17.15.3.4) unless footnotes are laid out like Word 6/97
/// (`w:footnoteLayoutLikeWW8`, §17.15.3.9). The notes stay under their references; endnote
/// references don't count (measured in Word).
fn starts_after_notes(doc: &Document, pb: &PageBuilder, start: SectionStart) -> bool {
    let s = &doc.settings;
    start == SectionStart::Continuous
        && !pb.pages.is_empty()
        && pb.page_footnote_refs
        && s.compat_mode < wordcraft_doc::COMPAT_MODE_CURRENT
        && !s.footnote_layout_like_ww8
}

/// The blocks whose paragraph mark takes no room: the empty paragraph ending a section that a
/// continuous break follows, and empty paragraphs with hidden marks while hidden text is not shown.
/// A continuous break to a new paper size starts a page (see [`effective_start`]), so the
/// paragraph before it is laid out as before a Next Page break.
fn section_marks(doc: &Document, opts: &LayoutOptions, sections: &[(usize, &SectionProps)], paper: bool) -> (Vec<usize>, Vec<usize>) {
    let (stacked, mut quiet): (Vec<_>, Vec<_>) = (1..sections.len())
        .filter(|&si| effective_start(sections, si, paper) == Some(SectionStart::Continuous))
        .filter_map(|si| sections.get(si - 1).map(|(end, _)| *end))
        .filter(|end| doc.body.get(*end).and_then(|b| b.as_para()).is_some_and(|p| bare_mark(doc, opts, p)))
        .partition(|end| {
            // Only a leading run mark is quiet; later marks stack at the page bottom (Word, #3907).
            end.checked_sub(1).and_then(|i| doc.body.get(i)).and_then(|b| b.as_para()).is_some_and(|p| p.section.is_some() && bare_mark(doc, opts, p))
        });
    if !opts.show_hidden {
        quiet.extend(doc.body.iter().enumerate().filter_map(|(i, b)| {
            b.as_para().filter(|p| p.mark.hidden == Some(true) && p.plain_text().is_empty() && !has_inline_content(doc, opts, p)).map(|_| i)
        }));
    }
    quiet.sort_unstable();
    quiet.dedup();
    (stacked, quiet)
}

/// A paragraph with no text but floating pictures, shapes or text boxes (anchored, not in line)
/// lays out as an empty one: as a continuous section's closing mark it takes no room after
/// content, as in Word. Any character, in-line object, field or note reference makes it a
/// normal paragraph.
fn bare_mark(doc: &Document, opts: &LayoutOptions, p: &Paragraph) -> bool {
    if p.text.is_empty() {
        return true;
    }
    if p.text.chars().any(|c| c != wordcraft_doc::para::OBJ) {
        return false;
    }
    let left_out = left_out_objects(doc, p, None, opts.show_hidden, opts.hides_deleted(StoryRef::Body));
    p.text.chars().count() == p.objects.len() && p.objects.iter().enumerate().all(|(k, o)| o.is_floating() && !left_out(k))
}

/// An in-line picture, shape or chart, a note reference mark, or a field shown as something other
/// than its result, is visible content with no plain text, so its line keeps its room even when
/// the paragraph mark is hidden (#5288). Not one the layout leaves out (a hidden drawing, or one
/// in hidden or deleted text).
fn has_inline_content(doc: &Document, opts: &LayoutOptions, p: &Paragraph) -> bool {
    let left_out = left_out_objects(doc, p, None, opts.show_hidden, opts.hides_deleted(StoryRef::Body));
    // As the paragraph layout shows a field: its code, a legacy check box, a drop-down's entry.
    let shown_field = |o: &InlineObject| match o {
        InlineObject::Field { code, .. } => {
            *code != opts.field_codes
                || o.legacy_form().is_some_and(|f| matches!(f, LegacyForm::CheckBox { .. }) || f.shown_text().is_some_and(|t| !t.is_empty()))
        }
        _ => false,
    };
    p.objects
        .iter()
        .enumerate()
        .any(|(k, o)| !left_out(k) && (matches!(o, InlineObject::NoteRef { .. }) || (o.frame().is_some() && !o.is_floating()) || shown_field(o)))
}

/// The page the continuous views lay out on: the first section's, as wide as the window (and as
/// high in the reading view), with small margins and one column.
fn reflow_sect(first: &SectionProps, opts: &LayoutOptions) -> SectionProps {
    let mut s = first.clone();
    s.page_w = if opts.web_width.is_finite() { opts.web_width.clamp(144.0, 20_000.0) } else { 300.0 };
    if opts.view == ViewMode::Read {
        s.page_h = if opts.read_height.is_finite() { opts.read_height.clamp(144.0, 20_000.0) } else { 500.0 };
        s.margin_bottom = 18.0;
        s.page_borders = None;
        s.line_numbers = None;
    }
    s.margin_left = 18.0;
    s.margin_right = 18.0;
    s.margin_top = 18.0;
    s.gutter = 0.0;
    s.columns = Default::default();
    s.valign = wordcraft_doc::section::PageVAlign::Top;
    s
}

/// Draft and Outline wrapping at the margins ([`LayoutOptions::wrap_to_window`] off): each
/// section as [`reflow_sect`] makes it, with its text as wide as the section's text column on
/// paper (a multi-column section shown as one column, as wide as its first). All share one page
/// width: the view's ([`reflow_sect`]), or the widest section's when that is wider; narrower
/// sections take the difference on the right. Outline's symbols stand left of the text, so its
/// page is that much wider.
fn draft_sects(sections: &[(usize, &SectionProps)], first: &SectionProps, opts: &LayoutOptions) -> Vec<SectionProps> {
    const MARGIN: f32 = 18.0;
    let text_w = |s: &SectionProps| {
        let w = s.column_boxes().first().map_or_else(|| s.text_width(), |c| c.1);
        if w.is_finite() { w.clamp(18.0, 20_000.0) } else { s.text_width().clamp(18.0, 20_000.0) }
    };
    let widths: Vec<f32> = sections.iter().map(|(_, s)| text_w(s)).collect();
    let widest = widths.iter().copied().fold(text_w(first), f32::max);
    let symbol = if opts.view == ViewMode::Outline { crate::outline::SYMBOL_W } else { 0.0 };
    let page_w = (widest + 2.0 * MARGIN + symbol).max(reflow_sect(first, opts).page_w);
    let one = |s: &SectionProps, w: f32| {
        let mut r = reflow_sect(s, opts);
        r.page_w = page_w;
        r.margin_right = (page_w - MARGIN - w).max(MARGIN);
        r
    };
    let mut out: Vec<SectionProps> = sections.iter().zip(&widths).map(|((_, s), w)| one(s, *w)).collect();
    if out.is_empty() {
        out.push(one(first, text_w(first)));
    }
    out
}

fn new_page_builder<'p>(
    sect: &'p SectionProps,
    page_format: wordcraft_doc::section::NumFormat,
    early: &'p EarlyFloats,
    web: bool,
    settle: bool,
) -> PageBuilder<'p> {
    PageBuilder {
        pages: Vec::new(),
        sect,
        page_format,
        sect_idx: 0,
        col: 0,
        cols: Vec::new(),
        y: 0.0,
        top: 0.0,
        page_top: 0.0,
        bottom: 0.0,
        number: 0,
        web,
        notes: Vec::new(),
        carry: Vec::new(),
        orig_bottom: 0.0,
        prev: None,
        after_break_mark: false,
        prev_at_top: false,
        break_spot: None,
        break_pending: false,
        next_starts_page: false,
        next_breaks_page: false,
        restart_at: None,
        excl: Vec::new(),
        seed: None,
        cleared_wraps: Vec::new(),
        float_tables: Vec::new(),
        line_no: 0,
        page_items_start: 0,
        block_marks: Vec::new(),
        page_valign: wordcraft_doc::section::PageVAlign::Top,
        seps: NoteSeps::default(),
        default_sep_h: None,
        col_seps: Vec::new(),
        legacy_notes: false,
        col_notes_top: f32::MAX,
        para_end: None,
        group_close: Vec::new(),
        behind: Vec::new(),
        front: Vec::new(),
        max_y: 0.0,
        content_bottom: 0.0,
        balance: None,
        relaxed: false,
        col_break_page: None,
        mirror: false,
        sect_beneath: false,
        beneath: false,
        foot_top: f32::MAX,
        even_foot_top: f32::MAX,
        even_body_top: None,
        early,
        seeded: 0,
        framed: Vec::new(),
        framed_blocks: Default::default(),
        settle,
        unshifted: None,
        column_lines: None,
        pins: Vec::new(),
        mark_floor: None,
        page_footnote_refs: false,
    }
}

#[cfg(test)]
pub(super) fn with_flow_page(doc: &Document, test: impl FnOnce(&mut Ctx<'_>, &mut PageBuilder<'_>)) {
    let mut cache = LayoutCache::new();
    let opts = LayoutOptions::default();
    let mut ctx = new_ctx(doc, &mut cache, &opts, (&HashMap::new(), None, &Totals::first_guess(1)), doc.sections());
    let sect = &doc.last_section;
    let early = EarlyFloats::new();
    let mut page = new_page_builder(sect, sect.page_num_format, &early, false, false);
    page.new_page(0, sect.margin_top.abs());
    test(&mut ctx, &mut page);
}

/// Endnotes in document order, with the section of their reference; placed at the end of a
/// section that keeps them there, else at the end of the document.
fn endnote_queue(ctx: &Ctx) -> VecDeque<(u32, usize)> {
    // Endnotes referenced only from text collapsed headings hide are left out, as their
    // footnotes are (#1745).
    let mut folded_notes = HashSet::new();
    let mut visible_notes = HashSet::new();
    if !ctx.folded.is_empty() {
        ctx.doc.objects_in_reading_order_by_block(&mut |block, p, k| {
            if let Some(InlineObject::NoteRef { id, .. }) = p.objects.get(k) {
                if ctx.is_folded(block) {
                    folded_notes.insert(*id);
                } else {
                    visible_notes.insert(*id);
                }
            }
            true
        });
    }
    let mut ids: Vec<(u32, u32, usize)> = ctx
        .fields
        .notes
        .iter()
        .filter(|(id, _)| {
            ctx.doc.parts.get(id).is_some_and(|p| p.kind == wordcraft_doc::PartKind::Endnote)
                && (!folded_notes.contains(*id) || visible_notes.contains(*id))
        })
        .map(|(id, n)| (n.order, *id, n.section))
        .collect();
    ids.sort();
    ids.into_iter().map(|(_, id, sect)| (id, sect)).collect()
}

/// Vertical sections are laid out on their pages turned on their side (see `vertical`).
fn turned_sections(ctx: &mut Ctx, sections: &[(usize, &SectionProps)], web: bool) -> Vec<Option<SectionProps>> {
    sections
        .iter()
        .map(|(_, s)| {
            (!web && s.text_direction.is_turned()).then(|| {
                ctx.fields.page_format = s.page_num_format;
                let top = body_top_for(ctx, s, s.headers.default);
                vertical::unturned_sect(s, top, ctx.mirror)
            })
        })
        .collect()
}

/// Where section `si`'s pages start and end. Headers and footers left out are linked to the
/// previous section's, and take its room. `fixed`: the margins are the room (continuous views and
/// turned sections).
fn section_tops(ctx: &mut Ctx, hf: &HfLinks, (si, sect): (usize, &SectionProps), fixed: bool) -> Tops {
    ctx.fields.page_format = sect.page_num_format;
    let (heads, feet) = (hf.heads.set(si), hf.feet.set(si));
    let hb = |i: Option<u32>| hf.defining_width(false, si, i);
    let fb = |i: Option<u32>| hf.defining_width(true, si, i);
    let body = if fixed { sect.margin_top.abs() } else { with_pct_base(ctx, hb(heads.default), |c| body_top_for(c, sect, heads.default)) };
    let first = if fixed || !sect.title_page { body } else { with_pct_base(ctx, hb(heads.first), |c| body_top_for(c, sect, heads.first)) };
    // Even pages start below the even header (top margin when the section has none: none is drawn).
    let even = if fixed || !ctx.doc.settings.even_odd_headers || heads.even == heads.default {
        body
    } else {
        with_pct_base(ctx, hb(heads.even), |c| body_top_for(c, sect, heads.even))
    };
    let foot = if fixed { f32::MAX } else { with_pct_base(ctx, fb(feet.default), |c| foot_top_for(c, sect, feet.default)) };
    let first_foot = if fixed || !sect.title_page || feet.first == feet.default {
        foot
    } else {
        with_pct_base(ctx, fb(feet.first), |c| foot_top_for(c, sect, feet.first))
    };
    // Even pages show the even footer only (none when the section has none), as drawn.
    let even_foot = if fixed || !ctx.doc.settings.even_odd_headers || feet.even == feet.default {
        foot
    } else {
        with_pct_base(ctx, fb(feet.even), |c| foot_top_for(c, sect, feet.even))
    };
    Tops { body, first, even, foot, first_foot, even_foot }
}

/// Set up the walk state for a section before its header and footer room is measured: no grid yet
/// (the previous section's must not leak into headers, footers and separators), the field values
/// and the footnote separators.
fn begin_section_state<'p>(
    ctx: &mut Ctx,
    pb: &mut PageBuilder<'p>,
    (si, sect, page_format): (usize, &'p SectionProps, wordcraft_doc::section::NumFormat),
    totals: &Totals,
    web: bool,
) {
    let doc = ctx.doc;
    ctx.grid = para::Grid::default();
    pb.sect = sect;
    pb.page_format = page_format;
    ctx.fields.page_format = page_format;
    pb.sect_idx = si;
    pb.sect_beneath = doc.note_options(sect, false).pos == wordcraft_doc::section::NotePos::BeneathText;
    pb.legacy_notes = doc.settings.compat_mode < 15;
    if !web && !doc.footnote_separators.is_empty() {
        pb.seps = NoteSeps::new(ctx, &doc.footnote_separators, sect.text_width());
    }
    let seps = &doc.footnote_separators;
    // Measured only for a document with footnotes (the measuring paragraph is laid out anew each
    // pass, so it must not cost documents without notes their cached layout).
    let has_footnotes = || doc.parts.values().any(|p| p.kind == wordcraft_doc::PartKind::Footnote);
    let default_h = if !web && (seps.separator.is_none() || seps.continuation_separator.is_none()) && has_footnotes() {
        match pb.default_sep_h {
            Some(h) => h,
            None => {
                let h = default_sep_h(ctx, sect.text_width());
                pb.default_sep_h = Some(h);
                h
            }
        }
    } else {
        NOTE_SEP
    };
    pb.seps.default_h = default_h;
    pb.seps.default_size = default_sep_size(doc);
    // Under their own columns (`PageBuilder::col_notes`) the notes take separators as wide as
    // each column.
    pb.col_seps = Vec::new();
    let boxes = sect.column_boxes();
    if !web && pb.legacy_notes && boxes.len() > 1 && !doc.footnote_separators.is_empty() {
        pb.col_seps = boxes.iter().map(|&(_, w)| NoteSeps::new(ctx, &doc.footnote_separators, w)).collect();
    }
    for s in &mut pb.col_seps {
        s.default_h = default_h;
        s.default_size = pb.seps.default_size;
    }
    ctx.fields.section = u32::try_from(si).unwrap_or(u32::MAX).saturating_add(1);
    ctx.fields.section_pages = totals.section(si);
}

/// The section's own grid and line numbering, once its header and footer room is known.
fn apply_section_grid(ctx: &mut Ctx, pb: &mut PageBuilder<'_>, sect: &SectionProps) {
    ctx.grid = para::Grid::of(ctx.doc, sect);
    if sect.line_numbers.as_ref().is_some_and(|l| l.restart == wordcraft_doc::section::LineNumberRestart::Section) {
        pb.line_no = 0;
    }
}

/// The blank page that puts a section on the right side ends the previous section.
fn end_previous_section<'p>(ctx: &mut Ctx, pb: &mut PageBuilder<'p>, hf: &HfLinks<'p>, si: usize, block: usize) {
    let Some((_, prev)) = si.checked_sub(1).and_then(|k| hf.sections.get(k)) else { return };
    pb.sect = prev;
    pb.page_format = prev.page_num_format;
    ctx.fields.page_format = prev.page_num_format;
    pb.sect_idx = si - 1;
    let (ph, pf) = (hf.heads.set(si - 1), hf.feet.set(si - 1));
    let top = body_top_for(ctx, prev, ph.default);
    pb.foot_top = foot_top_for(ctx, prev, pf.default);
    // The blank page shows no footer: its parity picks nothing.
    pb.even_foot_top = pb.foot_top;
    pb.even_body_top = None;
    pb.new_page(block, top);
    if let Some(page) = pb.pages.last_mut() {
        page.blank = true;
    }
}

/// Start the section on a new page, after the blank one that puts it on the right side if any.
fn start_section_page<'p>(ctx: &mut Ctx, pb: &mut PageBuilder<'p>, hf: &HfLinks<'p>, sec: &Sec<'p>, (mode, block): (Mode, usize)) {
    // A page holds text running one way: a section turning the other way starts a page.
    if !mode.web {
        pb.take_back_break_page();
    }
    let s = &ctx.doc.settings;
    let (filler, restart) = if sec.si == 0 && pb.pages.is_empty() && !mode.web {
        (false, first_page_number(sec.sect.start, sec.sect.page_num_start))
    } else {
        section_side(sec.start, sec.sect.page_num_start, pb.number, pb.pages.len(), s.even_odd_headers, s.mirrors())
    };
    if filler && !mode.web {
        end_previous_section(ctx, pb, hf, sec.si, block);
        pb.sect = sec.sect;
        pb.page_format = sec.page_format;
        ctx.fields.page_format = sec.page_format;
        pb.sect_idx = sec.si;
    }
    if restart.is_some() {
        pb.restart_at = restart;
    }
    pb.foot_top = sec.tops.first_foot;
    pb.even_foot_top = if sec.sect.title_page { sec.tops.first_foot } else { sec.tops.even_foot };
    pb.even_body_top = Some(if sec.sect.title_page { sec.tops.first } else { sec.tops.even });
    pb.new_page(block, sec.tops.first);
}

/// Continuous: new column layout below the current text (its tallest column).
fn continue_page(pb: &mut PageBuilder, sect: &SectionProps, block: usize) {
    pb.close_column_lines();
    pb.join_valign(sect.valign);
    pb.cols = sect.column_boxes();
    pb.col = 0;
    // Its lines' bottom, without its space after: a space after reaching a taller column's bottom
    // doesn't put it there.
    pb.prev_at_top = pb.y - pb.prev.as_ref().map_or(0.0, |p| p.2.max(0.0)) + 0.01 >= pb.max_y;
    pb.top = pb.text_bottom();
    pb.y = pb.top;
    pb.max_y = pb.top;
    pb.open_column_lines(block);
}

/// Whether a section starting with a next column break (`start`) goes on in the next column of
/// the current page, as in Word: when the section before (still `pb.sect`) has as many columns on
/// the same page geometry and did not end in its last column. Otherwise it starts a new page, as
/// Next Page does.
fn starts_next_column(pb: &PageBuilder, sect: &SectionProps, start: SectionStart) -> bool {
    let prev = pb.sect;
    let same_page = prev.page_w == sect.page_w
        && prev.page_h == sect.page_h
        && prev.margin_left == sect.margin_left
        && prev.margin_right == sect.margin_right
        && prev.margin_top == sect.margin_top
        && prev.margin_bottom == sect.margin_bottom
        && prev.gutter == sect.gutter;
    start == SectionStart::NextColumn
        && !pb.pages.is_empty()
        && same_page
        && prev.columns.count == sect.columns.count
        && pb.cols.len() == sect.column_boxes().len()
        && pb.col + 1 < pb.cols.len()
}

/// Next column: the section's text starts at the top of the column after the one the section
/// before ended in, on the same page (as a column break moves on).
fn next_column(pb: &mut PageBuilder, sect: &SectionProps, block: usize) {
    pb.close_column_lines();
    pb.join_valign(sect.valign);
    pb.max_y = pb.max_y.max(pb.y);
    pb.cols = sect.column_boxes();
    pb.col = pb.col.saturating_add(1);
    pb.y = pb.top;
    pb.cap_columns();
    pb.open_column_lines(block);
}

/// Whether the section's last page balances its columns (see [`balance_columns`]), and set what
/// the builder needs to know about the sections after it. Newspaper columns are balanced when the
/// next section starts on the same page (a continuous break), as in Word. That page is laid out
/// again from the start of the block that reaches it, with shorter columns.
fn prepare_section_end(pb: &mut PageBuilder, sections: &[(usize, &SectionProps)], (si, web, paper): (usize, bool, bool)) -> bool {
    let next = effective_start(sections, si + 1, paper);
    // An ODF section may ask for balanced columns at the end of the document too, or for none.
    let follows = match pb.sect.balance_columns {
        None => next == Some(SectionStart::Continuous),
        Some(true) => next.is_none() || next == Some(SectionStart::Continuous),
        Some(false) => false,
    };
    let balance = !web && pb.cols.len() > 1 && pb.sect.valign == wordcraft_doc::section::PageVAlign::Top && follows;
    pb.col_break_page = None;
    pb.next_starts_page = !web && next.is_some_and(|s| s != SectionStart::Continuous);
    // A continuous break that starts a page only for its new paper size keeps the closing mark's
    // own page (Word: `first_page_once`).
    pb.next_breaks_page = pb.next_starts_page && sections.get(si + 1).is_some_and(|(_, s)| s.start != SectionStart::Continuous);
    balance
}

fn place_block(ctx: &mut Ctx, pb: &mut PageBuilder, outline: &Option<OutlinePass>, block: usize, body_top: f32) {
    let Some(b) = ctx.doc.body.get(block) else { return };
    // A block a collapsed heading hides (#1745) takes no room and draws nothing, though its list
    // numbers still count (folding doesn't renumber the list).
    if ctx.is_folded(block) {
        if let Block::Para(p) = &**b {
            let _ = ctx.next_label(p);
        }
        return;
    }
    match (&**b, outline) {
        (Block::Para(p), Some(o)) => place_outline_para(ctx, pb, p, block, o),
        (Block::Table(_), Some(o)) if o.hidden.get(block).copied().unwrap_or(false) => {}
        (Block::Para(p), None) => place_para(ctx, pb, p, block, body_top),
        (Block::Table(t), _) => place_table(ctx, pb, t, block, body_top),
        (Block::SubDocument(s), _) => crate::flow::place_sub_document(ctx, pb, s, block, body_top),
    }
}

/// Replays of one page for wrap zones that land on earlier lines (#1158): the first replay
/// almost always converges (the zones are known from the start); the cap is a backstop.
const MAX_WRAP_REDOS: u8 = 3;

/// A page to lay out again for wrap zones that landed on lines placed before them (#1158): its
/// index, the state at its start and the block there, and the zones.
struct WrapRedo<'s, 'p> {
    page: usize,
    snap: &'s Snap<'p>,
    start: usize,
    zones: Vec<WrapArea>,
}

/// The replay state of [`place_section_blocks`] (#1158).
struct Replay<'p> {
    /// The state at the current page's start (its first block in this section).
    page_start: Option<(Snap<'p>, usize)>,
    /// The page being redone: the seeds below are for it.
    redo_page: usize,
    /// The state at the start of the page being redone and the block there, to redo it again
    /// without a seed whose object did not stay on it.
    redo_from: Option<(Snap<'p>, usize)>,
    /// (page, block) pairs whose seed was dropped because the replayed layout moved the block's
    /// objects off that page: the page keeps the result without their zones, and the block does
    /// not ask for that page again.
    dropped: HashSet<(usize, usize)>,
    /// Replays used per page: a replay converges, but never loop forever, even when replays of
    /// two pages alternate.
    used: HashMap<usize, u8>,
    /// Zones that triggered replays on the page being redone, by triggering block, so a replay
    /// that moves an anchor replaces that block's zone instead of keeping both. Cleared when the
    /// redo moves to another page, so a page never wraps around the last one's shapes.
    seed: Vec<(usize, Vec<WrapArea>)>,
    /// Boxes counted in `ctx.boxes` up to the last replay: everything laid out since then is
    /// thrown away, so it is discounted from the text-box count like a balance pass.
    boxes_mark: usize,
    /// Text boxes laid out in replays thrown away.
    discarded: usize,
    /// A page was laid out again in this section.
    fired: bool,
}

/// The page to lay out again after block `block` (#1158): its wrap zones overlap body lines
/// placed earlier on that page, either the page it ends on or, when it crossed a page, the one
/// it started on (if its floats stayed there: a paragraph that moved on whole leaves only the
/// zones of an abandoned placement in `cleared_wraps`).
fn wrap_redo<'s, 'p>(
    pb: &PageBuilder,
    block: usize,
    (excl_before, pages_before): (usize, usize),
    page_start: Option<&'s (Snap<'p>, usize)>,
) -> Option<WrapRedo<'s, 'p>> {
    let (snap, start) = page_start?;
    if pb.pages.len() != pages_before {
        let page = pages_before.checked_sub(1)?;
        let anchored_here = pb
            .pages
            .get(page)?
            .items
            .iter()
            .any(|it| matches!(it, Placed::Object { story: StoryRef::Body, path, .. } if path.0.first() == Some(&(block as u32))));
        if !anchored_here {
            return None;
        }
        let zones = pb.cleared_wraps.iter().find_map(|(p, z)| (*p == page).then(|| z.get(excl_before..)).flatten())?;
        let hit = !zones.is_empty() && zone_hits_earlier(pb.pages.get(page)?, zones, *start, block);
        return hit.then(|| WrapRedo { page, snap, start: *start, zones: zones.to_vec() });
    }
    let zones = pb.excl.get(excl_before..).filter(|z| !z.is_empty())?;
    let page = pb.pages.len().checked_sub(1)?;
    zone_hits_earlier(pb.pages.get(page)?, zones, *start, block).then(|| WrapRedo { page, snap, start: *start, zones: zones.to_vec() })
}

/// Whether any of `zones` (wrap areas just added by block `block`) overlaps body lines placed on
/// `page` by the blocks the replay starts at or after and before `block`: earlier content laid
/// out before the zones existed, so it runs through them (#1158). Lines of another story (a text
/// box, a note), of a block the replay cannot move (one before `first`, in an earlier section or
/// the page before), and turned lines are left out; touching edges don't count.
fn zone_hits_earlier(page: &Page, zones: &[WrapArea], first: usize, block: usize) -> bool {
    let fresh: Vec<super::Rect> = zones.iter().map(|z| z.0.expand(-0.5)).collect();
    if fresh.is_empty() {
        return false;
    }
    page.items.iter().any(|it| {
        let Placed::Lines { story: StoryRef::Body, path, x, y, para, l0, l1, turn: TextDirection::Horizontal } = it else {
            return false;
        };
        let Some(top) = path.0.first().map(|t| *t as usize) else { return false };
        if top < first || top >= block {
            return false;
        }
        let Some(head) = para.lines.get(*l0) else { return false };
        para.lines.get(*l0..*l1).unwrap_or_default().iter().any(|ln| {
            let band = super::Rect::new(x + ln.left, y + (ln.top - head.top), (ln.right - ln.left).max(0.0), ln.height);
            fresh.iter().any(|z| z.intersects(&band))
        })
    })
}

/// Restores `snap` (the start of page `page`) to lay the page out again with `seed` known from
/// its start (#1158).
fn replay_page<'p>(ctx: &mut Ctx, pb: &mut PageBuilder<'p>, r: &mut Replay<'p>, snap: &Snap<'p>, page: usize, seed: Vec<WrapArea>) {
    #[cfg(test)]
    crate::WRAP_REPLAYS.with(|c| c.set(c.get() + 1));
    r.fired = true;
    // Boxes laid out since the snapshot are thrown away with the pages after it; boxes a later
    // snapshot keeps (laid out since the last replay) are not counted twice.
    let since = ctx.boxes.total().saturating_sub(snap.boxes.max(r.boxes_mark));
    r.discarded += since;
    r.boxes_mark = ctx.boxes.total();
    snap.restore(pb, ctx);
    pb.seed = None;
    // The snapshot may already be on the target page (the section or a column break started
    // it): seed it now. Else it is laid out later, when `new_page` reaches it.
    if pb.pages.len() == page + 1 {
        pb.excl.extend(seed);
        pb.seeded = pb.excl.len();
    } else if !seed.is_empty() {
        pb.seed = Some((page, seed));
    }
}

/// Whether body block `block` has an object placed on page `page`.
fn objects_on(pb: &PageBuilder, page: usize, block: usize) -> bool {
    pb.pages.get(page).is_some_and(|p| {
        p.items.iter().any(|it| matches!(it, Placed::Object { story: StoryRef::Body, path, .. } if path.0.first() == Some(&(block as u32))))
    })
}

/// Whether body block `block` is a floating table. It goes where its text is: one that does not
/// fit moves on to the next column or page with its wrap area, so it is not an object anchored
/// in a later column over an earlier one, and a replay could push it off the page it seeded.
fn is_floating_table(ctx: &Ctx, block: usize) -> bool {
    ctx.doc.body.get(block).is_some_and(|b| matches!(&**b, Block::Table(t) if t.props.float.is_some()))
}

/// Place the blocks from `block` to `last`, balancing the columns of the last page if asked.
/// Returns the block after them and the text boxes laid out in the balancing attempts thrown away.
/// In several columns, a block whose floats' wrap areas land on lines placed earlier on the page
/// (an object anchored in a later column over an earlier one) lays that page out again with the
/// areas known from its start (#1158).
fn place_section_blocks<'p>(
    ctx: &mut Ctx,
    pb: &mut PageBuilder<'p>,
    outline: &Option<OutlinePass>,
    (mut block, last): (usize, usize),
    (balance, body_top): (bool, f32),
) -> (usize, usize) {
    let mut from = balance.then(|| (block, Snap::take(pb, ctx)));
    let multicol_section = pb.cols.len() > 1;
    let mut r = Replay {
        page_start: multicol_section.then(|| (Snap::take(pb, ctx), block)),
        redo_page: usize::MAX,
        redo_from: None,
        dropped: HashSet::new(),
        used: HashMap::new(),
        seed: Vec::new(),
        boxes_mark: 0,
        discarded: 0,
        fired: false,
    };
    while block <= last && ctx.doc.body.get(block).is_some() {
        let before = balance.then(|| (pb.pages.len(), Snap::take(pb, ctx)));
        // Snaps cost a builder clone, so only multi-column flow (the replay's domain) pays.
        let multicol = pb.cols.len() > 1;
        let pre = multicol.then(|| Snap::take(pb, ctx));
        let (excl_before, pages_before) = (pb.excl.len(), pb.pages.len());
        pb.cleared_wraps.clear();
        pb.mark_block();
        place_block(ctx, pb, outline, block, body_top);
        let crossed = pb.pages.len() != pages_before;
        // Floats above their paragraph beside text laid out before it are left to the pass that
        // starts the page with them known (#2048).
        let early_owned = ctx.floats_above.iter().any(|((b, _), v)| *b == block && v.is_some());
        #[cfg(test)]
        let multicol = multicol && !crate::NO_WRAP_REPLAY.with(|c| c.get());
        // A seeded block laid out again whose objects did not land on the seeded page (its anchor
        // moved on) leaves a wrap area with no object there: drop its seed and lay the page out
        // again without it.
        if multicol
            && let Some(i) = r.seed.iter().position(|(b, _)| *b == block)
            && !objects_on(pb, r.redo_page, block)
            && let Some((snap, start)) = r.redo_from.clone()
            && let used = r.used.entry(r.redo_page).or_insert(0)
            && *used < MAX_WRAP_REDOS
        {
            *used += 1;
            r.seed.remove(i);
            r.dropped.insert((r.redo_page, block));
            let seed: Vec<WrapArea> = r.seed.iter().flat_map(|(_, z)| z.iter().cloned()).collect();
            let page = r.redo_page;
            replay_page(ctx, pb, &mut r, &snap, page, seed);
            block = start;
            continue;
        }
        // A seeded block whose objects stayed on the seeded page: that page already started with
        // their wrap areas, so they are not floats above their paragraph for the #2048 pass. A
        // page found for them there could be stale in its next pass (an earlier float moves the
        // text on) and would force a page break before their paragraph.
        if multicol && r.seed.iter().any(|(b, _)| *b == block) && objects_on(pb, r.redo_page, block) {
            for ((b, _), v) in ctx.floats_above.iter_mut() {
                if *b == block && v.as_ref().is_some_and(|(page, _)| *page == r.redo_page) {
                    *v = None;
                }
            }
        }
        let redo = if multicol && !early_owned && !is_floating_table(ctx, block) {
            wrap_redo(pb, block, (excl_before, pages_before), r.page_start.as_ref()).filter(|w| !r.dropped.contains(&(w.page, block)))
        } else {
            None
        };
        if let Some(WrapRedo { page, snap, start, zones }) = redo
            && let used = r.used.entry(page).or_insert(0)
            && *used < MAX_WRAP_REDOS
        {
            *used += 1;
            #[cfg(test)]
            crate::WRAP_REPLAYS.with(|c| c.set(c.get() + 1));
            if r.redo_page != page {
                r.redo_page = page;
                r.seed.clear();
            }
            if let Some(e) = r.seed.iter_mut().find(|(b, _)| *b == block) {
                e.1 = zones;
            } else {
                r.seed.push((block, zones));
            }
            let seed: Vec<WrapArea> = r.seed.iter().flat_map(|(_, z)| z.iter().cloned()).collect();
            let snap = snap.clone();
            replay_page(ctx, pb, &mut r, &snap, page, seed);
            r.redo_from = Some((snap, start));
            block = start;
            continue;
        }
        if crossed {
            // A fresh page began during this block: replaying starts here.
            r.page_start = pre.map(|s| (s, block));
        }
        if let Some((pages, snap)) = before
            && pb.pages.len() != pages
        {
            from = Some((block, snap));
        }
        block += 1;
    }
    // A replay restarts the flow, so column balancing (which replays too) sits this section out
    // rather than replaying a stale state.
    let discarded = match from {
        Some((first, snap)) if !r.fired => balance_columns(ctx, pb, (first, block), &snap, body_top),
        _ => 0,
    };
    (block, discarded + r.discarded)
}

/// Endnotes at the end of the section: those referenced so far.
/// A section with Suppress endnotes (`no_endnote`) that isn't the last places none: they stay
/// queued for the next section that includes them (the last section prints whatever is left).
/// A page break left for the next section (#2109) is taken before them, so they start the new
/// page and the next section continues below them; no Word sample yet shows a section's
/// endnotes after such a break.
fn section_endnotes(
    ctx: &mut Ctx,
    pb: &mut PageBuilder,
    endnotes: &mut VecDeque<(u32, usize)>,
    (sect, si, block, body_top): (&SectionProps, usize, usize, f32),
    suppressed: bool,
) {
    if ctx.doc.note_options(sect, true).pos != wordcraft_doc::section::NotePos::SectEnd || pb.pages.is_empty() || suppressed {
        return;
    }
    let mut here = Vec::new();
    while let Some((id, _)) = endnotes.front().filter(|(_, s)| *s <= si).copied() {
        endnotes.pop_front();
        here.push(id);
    }
    if pb.break_pending && !here.is_empty() {
        pb.new_page(block.saturating_sub(1), body_top);
    }
    place_endnotes(ctx, pb, here, block.saturating_sub(1));
}

/// Finish the pages: vertical alignment, the footnotes still continuing after the last page
/// (each page takes at least a line of the first note, so this ends; the cap is a backstop), and
/// the turned pages of vertical sections.
fn finish_pages(pb: PageBuilder, doc: &Document, sections: &[(usize, &SectionProps)], web: bool) -> Vec<Page> {
    let mut pb = pb;
    #[cfg(test)]
    pb.record_wraps();
    // Each page is aligned once, before its notes go on it: `finish_page` leaves the page
    // top-aligned after, so a page of continued notes isn't moved down again past the bottom
    // margin when the next one starts.
    pb.finish_page();
    let last_block = doc.body.len().saturating_sub(1);
    for _ in 0..MAX_NOTE_PAGES {
        if pb.carry.is_empty() {
            break;
        }
        let top = pb.top;
        pb.new_page(last_block, top);
        pb.finish_page();
    }
    pb.carry.clear();
    pb.raise_front();
    let mut pages = pb.pages;
    if !web {
        for p in &mut pages {
            if let Some((_, s)) = sections.get(p.section) {
                vertical::turn_page(p, s.text_direction, s);
            }
        }
    }
    pages
}

/// The web page is one long page as high as its text.
fn fit_web_page(pages: &mut [Page]) {
    let Some(p) = pages.first_mut() else { return };
    let bottom = p
        .items
        .iter()
        .filter_map(|it| if let Placed::Lines { y, para, l0, l1, .. } = it { item_bottom(*y, para, *l0, *l1) } else { None })
        .fold(0.0f32, f32::max);
    p.h = bottom + 36.0;
}

/// The floats found above their anchors, if they aren't all in the `early` floats' wrap areas,
/// or the body paragraphs whose floats a page started with that are no longer on that page
/// (`breaks`, [`crate::floats::merge_early`]).
fn uncovered_floats(ctx: &mut Ctx, early: &EarlyFloats, pages: &[Page]) -> Option<EarlyFloats> {
    let mut above: Vec<((usize, usize), usize, WrapArea)> =
        ctx.floats_above.drain().filter_map(|(k, v)| v.map(|(page, area)| (k, page, area))).collect();
    above.sort_by_key(|(k, ..)| *k);
    let mut found = EarlyFloats::new();
    for ((block, oi), page, area) in above {
        found.areas.entry(page).or_default().push((block, oi, area));
    }
    for (page, v) in &early.areas {
        for (b, ..) in v {
            if early.breaks.contains(b) || !ctx.doc.body.get(*b).is_some_and(|x| matches!(**x, Block::Para(_))) {
                continue;
            }
            if first_page_of(pages, *b).is_some_and(|at| at > *page) {
                found.breaks.insert(*b);
            }
        }
    }
    (!found.breaks.is_empty() || !early_covered(&found, early)).then_some(found)
}

/// The page body block `block`'s first line is on.
fn first_page_of(pages: &[Page], block: usize) -> Option<usize> {
    let is_block =
        |it: &Placed| matches!(it, Placed::Lines { story: StoryRef::Body, path, .. } if path.0.first().is_some_and(|b| *b as usize == block));
    pages.iter().position(|p| p.items.iter().any(is_block))
}

/// Fill in what depends on the finished pagination: page totals and page references in headers
/// and footers (they don't make the body lay out again), mirrored margins. The totals found if the
/// body must be laid out again for them.
fn fill_headers_footers(
    ctx: &mut Ctx,
    pages: &mut [Page],
    sections: &[(usize, &SectionProps)],
    (totals, may_repeat): (&Totals, bool),
) -> Option<Totals> {
    let found = Totals::of(pages, sections);
    if ctx.uses_totals && may_repeat && found != *totals {
        return Some(found);
    }
    ctx.track_totals = false;
    super::headers::chapter_numbers(ctx.doc, pages, sections);
    if headers_footers_refer_to_pages(ctx.doc) {
        let (marks, chapters) = bookmark_pages(ctx.doc, pages, sections);
        let mut sorted: Vec<_> = chapters.iter().collect();
        sorted.sort();
        ctx.fields.bookmarks_key = marks_key(Some(&marks)) ^ super::cache::hash_of(&sorted);
        ctx.fields.bookmark_chapters = Arc::new(chapters);
        ctx.fields.bookmark_pages = Arc::new(marks);
        // The pages are known now: output shows a reference to a missing bookmark as Word does.
        ctx.fields.output = ctx.opts.output_page_refs;
    }
    headers_footers(ctx, pages, sections, &found);
    if ctx.doc.settings.mirrors() {
        mirror_even_pages(pages, sections, false);
    } else if ctx.even_gutter {
        mirror_even_pages(pages, sections, true);
    }
    let st = &ctx.doc.settings;
    super::page::place_text_page_borders(pages, sections, (!st.borders_do_not_surround_header, !st.borders_do_not_surround_footer));
    None
}

/// Evict paragraph layouts that weren't used this pass if the cache grew large.
fn evict_unused(cache: &mut LayoutCache) {
    cache.prune_unused(64 * 1024 * 1024);
}

pub(crate) fn index_lines(pages: &[Page]) -> HashMap<(StoryRef, Path), Vec<(usize, usize)>> {
    let mut index: HashMap<(StoryRef, Path), Vec<(usize, usize)>> = HashMap::new();
    for (pi, p) in pages.iter().enumerate() {
        for (ii, it) in p.items.iter().enumerate() {
            if let Placed::Lines { story, path, .. } = it {
                index.entry((*story, path.clone())).or_default().push((pi, ii));
            }
        }
    }
    index
}

/// One layout pass, numbering footnotes restarted on each page by `note_pages` ([`note_info`]),
/// with `totals` assumed for the page totals in the body and `marks` for the pages its `PAGEREF`s
/// show. With `may_repeat`, a pass whose body shows totals that turn out different asks to be
/// done again. Pages start with the wrap areas of the `early` floats; with `may_rewrap`, a pass
/// that finds others asks to be done again.
pub(crate) fn layout_pass(
    doc: &Document,
    cache: &mut LayoutCache,
    opts: &LayoutOptions,
    (note_pages, marks): (&HashMap<u32, usize>, Option<&Arc<BookmarkPages>>),
    totals: &Totals,
    may_repeat: bool,
    (early, may_rewrap): (&EarlyFloats, bool),
) -> Pass {
    reset_cache(doc, cache, opts);
    // 2 pages per sheet and Book fold lay each page out on half the sheet (#1836): the sections
    // are laid out with the page size, and the pages carry it on to the renderer and the PDF.
    let multiple = doc.settings.multiple_pages();
    let sheet_sections = doc.sections();
    let half_sections: Vec<SectionProps> =
        if multiple.halves_page() { sheet_sections.iter().map(|(_, s)| s.for_multiple_pages(multiple)).collect() } else { Vec::new() };
    let page_sections: Vec<(usize, &SectionProps)> =
        if multiple.halves_page() { sheet_sections.iter().zip(&half_sections).map(|((end, _), s)| (*end, s)).collect() } else { sheet_sections };
    let mut ctx = new_ctx(doc, cache, opts, (note_pages, marks, totals), page_sections);
    let hf = Arc::clone(&ctx.hf);
    let sections = &hf.sections;
    let mode = Mode::of(opts.view);
    ctx.mirror = doc.settings.mirrors() && !mode.reflow;
    ctx.even_gutter = doc.settings.even_odd_headers && !doc.settings.mirrors() && !mode.reflow;
    (ctx.stacked_marks, ctx.quiet_marks) = section_marks(doc, opts, sections, !mode.reflow);
    let outline = (opts.view == ViewMode::Outline).then(|| OutlinePass::new(doc, opts.outline.clone().unwrap_or_default()));
    // Outline view collapses headings its own way (view state); the other views hide what
    // "Collapsed by default" headings fold.
    if outline.is_none() {
        ctx.folded = outline::folded(doc);
    }
    let default_sect = SectionProps::default();
    let first_sect = sections.first().map_or(&default_sect, |(_, s)| *s);
    // Draft and Outline wrap each section at its own margins unless they wrap to the window.
    let by_margins = matches!(opts.view, ViewMode::Draft | ViewMode::Outline) && !opts.wrap_to_window;
    let draft = if by_margins { draft_sects(sections, first_sect, opts) } else { Vec::new() };
    let web_sect = (mode.reflow && !by_margins).then(|| reflow_sect(first_sect, opts));
    let sect_ref = draft.first().or(web_sect.as_ref()).unwrap_or(first_sect);
    let mut pb = new_page_builder(sect_ref, first_sect.page_num_format, early, mode.web, !may_rewrap && !mode.reflow);
    pb.mirror = ctx.mirror;
    let mut endnotes = endnote_queue(&ctx);
    // Text boxes laid out in balancing attempts that were thrown away.
    let mut boxes_discarded = 0usize;
    let mut block = 0usize;
    let turned = turned_sections(&mut ctx, sections, mode.web);
    let mut prev_turn = TextDirection::Horizontal;
    for (si, (end, sect)) in sections.iter().enumerate() {
        let page_format = sect.page_num_format;
        let turn = if mode.reflow { TextDirection::Horizontal } else { sect.text_direction };
        let sect: &SectionProps = match turned.get(si) {
            Some(Some(t)) => t,
            _ if by_margins => draft.get(si).unwrap_or(sect_ref),
            _ if mode.reflow => sect_ref,
            _ => sect,
        };
        let start = if si == 0 { SectionStart::NextPage } else { effective_start(sections, si, !mode.reflow).unwrap_or(sect.start) };
        let start = if !mode.reflow && starts_after_notes(doc, &pb, start) { SectionStart::NextPage } else { start };
        let next_col = !mode.web && !pb.break_pending && turn == prev_turn && starts_next_column(&pb, sect, start);
        if !mode.web && !pb.pages.is_empty() && !next_col && (start != SectionStart::Continuous || turn != prev_turn || pb.break_pending) {
            // The page the section before ends on (or the page its break ended) is finished with
            // that section's margins and footnote separators, before this section's replace
            // them: the footnotes pending on it belong to the section whose page it is (#5289,
            // #2109). Finishing it again in `new_page` finds nothing left to do.
            pb.finish_page();
        } else if !mode.web && !pb.pages.is_empty() {
            // Notes under the columns of the section before go at the foot of the column it
            // ended in, with that section's separators (see `PageBuilder::col_notes`).
            if next_col { pb.next_column_notes() } else { pb.end_column_notes() }
        }
        // This section's fields and separators, without the previous section's grid, before its
        // header and footer room is measured; its own grid once that room is known (#4501).
        begin_section_state(&mut ctx, &mut pb, (si, sect, page_format), totals, mode.web);
        let tops = section_tops(&mut ctx, &hf, (si, sect), mode.reflow || turn.is_turned());
        // Measuring the room took the (reflow) section's own number format; the body keeps the
        // document section's.
        ctx.fields.page_format = page_format;
        apply_section_grid(&mut ctx, &mut pb, sect);
        let sec = Sec { si, sect, page_format, start, tops };
        if mode.web && si > 0 {
            // one long page; Draft and Outline at the margins take this section's text width
            if by_margins {
                pb.cols = sect.column_boxes();
                pb.col = 0;
            }
        } else if next_col {
            next_column(&mut pb, sect, block);
        } else if pb.pages.is_empty() || start != SectionStart::Continuous || turn != prev_turn || pb.break_pending {
            start_section_page(&mut ctx, &mut pb, &hf, &sec, (mode, block));
        } else {
            continue_page(&mut pb, sect, block);
        }
        prev_turn = turn;
        pb.foot_top = sec.tops.foot;
        pb.even_foot_top = sec.tops.even_foot;
        pb.even_body_top = Some(sec.tops.even);
        if si > 0 {
            // Lists set to restart after a section break count from their start again in the
            // body; headers, footers, notes and text boxes keep their own counts.
            ctx.counters.section_start_indexed(&ctx.numbering);
        }
        let last = (*end).min(doc.body.len().saturating_sub(1));
        let balance = prepare_section_end(&mut pb, sections, (si, mode.web, !mode.reflow));
        let (next, discarded) = place_section_blocks(&mut ctx, &mut pb, &outline, (block, last), (balance, sec.tops.body));
        (block, boxes_discarded) = (next, boxes_discarded + discarded);
        let suppressed = si + 1 < sections.len() && sections.get(si).is_some_and(|(_, s)| s.no_endnote == Some(true));
        section_endnotes(&mut ctx, &mut pb, &mut endnotes, (sect, si, block, sec.tops.body), suppressed);
    }
    // A page break that ends the document starts no page: Word ends on the page holding it.
    // Not when the paragraph mark after a break moves to the new page (`w:splitPgBreakAndParaMark`
    // below compatibility mode 15): the last paragraph mark then sits on that page.
    if !mode.web && !crate::floats::split_mark(&ctx.doc.settings) {
        pb.take_back_break_page();
    }
    if pb.pages.is_empty() {
        pb.new_page(0, sect_ref.margin_top.abs());
    }
    // The rest of the endnotes after the last paragraph.
    let rest: Vec<u32> = endnotes.into_iter().map(|(id, _)| id).collect();
    place_endnotes(&mut ctx, &mut pb, rest, block);
    pb.close_group();
    let mut pages = finish_pages(pb, doc, sections, mode.web);
    if !mode.web && !mode.reflow {
        super::floats::place_cell_floats_on_pages(&ctx, &mut pages, sections);
    }
    for pg in &mut pages {
        crate::stacking::restack(doc, &mut pg.items);
    }
    if mode.web {
        fit_web_page(&mut pages);
    }
    ctx.grid = para::Grid::default();
    if !mode.reflow
        && may_rewrap
        && let Some(found) = uncovered_floats(&mut ctx, early, &pages)
    {
        return Pass::Rewrap(found);
    }
    if !mode.reflow
        && let Some(found) = fill_headers_footers(&mut ctx, &mut pages, sections, (totals, may_repeat))
    {
        return Pass::Again(found);
    }
    evict_unused(ctx.cache);
    let mut lay = DocLayout { index: index_lines(&pages), pages, ms: 0.0, text_boxes: 0 };
    if opts.comment_balloons && !mode.web {
        balloons::add(&mut ctx, &mut lay);
    }
    lay.text_boxes = ctx.boxes.total().saturating_sub(boxes_discarded);
    Pass::Done(lay)
}

/// Pagination state saved before a block, to lay the blocks from there out again (balancing
/// columns): the builder without its pages, how far its last page had got, and the walk state.
#[derive(Clone)]
struct Snap<'a> {
    pb: PageBuilder<'a>,
    pages: usize,
    items: usize,
    behind: usize,
    counters: Counters,
    eq_count: u32,
    page_field: u32,
    boxes: usize,
    header_repeats: usize,
}

impl<'a> Snap<'a> {
    fn take(pb: &mut PageBuilder<'a>, ctx: &Ctx) -> Self {
        // The pages stay out of the copy: it would cost the whole document per block.
        let (pages, behind, front) = (std::mem::take(&mut pb.pages), std::mem::take(&mut pb.behind), std::mem::take(&mut pb.front));
        let copy = pb.clone();
        (pb.pages, pb.behind, pb.front) = (pages, behind, front);
        Snap {
            pb: copy,
            pages: pb.pages.len(),
            items: pb.pages.last().map_or(0, |p| p.items.len()),
            behind: pb.behind.last().copied().unwrap_or(0),
            counters: ctx.counters.clone(),
            eq_count: ctx.eq_count,
            page_field: ctx.fields.page,
            boxes: ctx.boxes.total(),
            header_repeats: ctx.header_repeats,
        }
    }

    /// Go back to this state: drop the pages added since and what was added to the last one
    /// (appended, or inserted at the front behind the text).
    fn restore(&self, pb: &mut PageBuilder<'a>, ctx: &mut Ctx) {
        let (mut pages, mut behind, mut front) = (std::mem::take(&mut pb.pages), std::mem::take(&mut pb.behind), std::mem::take(&mut pb.front));
        pages.truncate(self.pages);
        behind.truncate(self.pages);
        front.truncate(self.pages);
        // The objects in front of the text that were added to the last page since go with them.
        let kept = self.items.saturating_sub(self.behind);
        if let Some(f) = front.last_mut() {
            f.retain(|r| r.end <= kept);
        }
        if let Some(pg) = pages.last_mut() {
            let k = behind.last().copied().unwrap_or(0).saturating_sub(self.behind).min(pg.items.len());
            pg.items.drain(..k);
            pg.items.truncate(self.items);
        }
        if let Some(b) = behind.last_mut() {
            *b = self.behind;
        }
        *pb = self.pb.clone();
        (pb.pages, pb.behind, pb.front) = (pages, behind, front);
        ctx.counters = self.counters.clone();
        ctx.eq_count = self.eq_count;
        ctx.fields.page = self.page_field;
        ctx.header_repeats = self.header_repeats;
    }
}

/// One balancing pass: blocks `first..end` laid out again from `snap` with the columns on `page`
/// ending `h` below `top`; true if the page's text fits them.
fn balance_pass<'a>(
    ctx: &mut Ctx,
    pb: &mut PageBuilder<'a>,
    snap: &Snap<'a>,
    (first, end): (usize, usize),
    (page, top, h): (usize, f32, f32),
    (pins, body_top): (&[Pin], f32),
) -> bool {
    let relaxed = pb.relaxed;
    snap.restore(pb, ctx);
    // Pinned objects are in the way from the start of the page (or of the pass, on it).
    pb.pins = pins.to_vec();
    if pb.pages.len() == page + 1 {
        pb.excl.extend(pins.iter().map(|p| p.area.clone()));
    }
    pb.relaxed = relaxed;
    pb.balance = Some((page, h));
    pb.cap_columns();
    for block in first..end {
        if ctx.doc.body.get(block).is_none() {
            break;
        }
        place_block(ctx, pb, &None, block, body_top);
        // Spilled onto another page: too short (and no need to lay out the rest).
        if pb.pages.len() > page + 1 {
            break;
        }
    }
    pb.balance = None;
    pb.cap_columns();
    pb.pages.len() == page + 1 && pb.content_bottom <= top + h + 0.5
}

/// Balancing lays out at most this many pages again per pass (a block reaching the last page
/// from further back is left unbalanced), so its cost stays a small multiple of one page.
const BALANCE_MAX_PAGES: usize = 16;

/// Passes of the binary search on the column height (enough for well under a point).
const BALANCE_PASSES: usize = 12;

/// Balance the columns on the last page of a section followed by a continuous break, as Word
/// does: lay blocks `first..end` out again from `snap` (taken before `first`) with the shortest
/// columns that still hold that page's text — a binary search on the column height, where a
/// height fits when nothing moves to another page and nothing (an unsplittable row, a line
/// taller than the column) runs past it. Keep-together, keep-with-next and widow/orphan control
/// apply as usual, so the columns may come out a little uneven. Not balanced: a page with an
/// explicit column break, which says where the columns end. Returns the text boxes laid out in the
/// passes thrown away.
fn balance_columns<'a>(ctx: &mut Ctx, pb: &mut PageBuilder<'a>, blocks: (usize, usize), snap: &Snap<'a>, body_top: f32) -> usize {
    let page = pb.pages.len().saturating_sub(1);
    let ncols = pb.cols.len().max(1) as f32;
    let top = pb.top;
    let full = pb.uncapped_bottom() - top;
    let used = pb.content_bottom.min(pb.uncapped_bottom()) - top;
    if pb.col_break_page == Some(page)
        || snap.pages == 0
        || (page + 1).saturating_sub(snap.pages) > BALANCE_MAX_PAGES
        || used <= 1.0
        || full <= 1.0
        || pb.cols.len() < 2
    {
        return 0;
    }
    let pins = if ctx.doc.settings.compat_mode < wordcraft_doc::COMPAT_MODE_CURRENT { pinned_floats(ctx, pb, blocks, page) } else { Vec::new() };
    let pass = |ctx: &mut Ctx, pb: &mut PageBuilder<'a>, h: f32| balance_pass(ctx, pb, snap, blocks, (page, top, h), (&pins, body_top));
    // The text on the page fills `ncols` columns at least `used / ncols` high; the original layout
    // (`full`) fits, and so, nearly always, do columns as high as its tallest one. Text pushed
    // below a pinned object makes `used` say nothing about the text alone: search from 0.
    let mut lo = if pins.is_empty() { (used / ncols - 1.0).max(0.0) } else { 0.0 };
    let mut hi = full;
    let mut last = None;
    let discard = |ctx: &Ctx| ctx.boxes.total().saturating_sub(snap.boxes);
    let mut thrown = discard(ctx);
    if used < full - 0.5 {
        let ok = pass(ctx, pb, used);
        if ok {
            hi = used;
        }
        last = Some((used, ok));
    }
    for _ in 0..BALANCE_PASSES {
        if hi - lo <= 1.0 {
            break;
        }
        let mid = (lo + hi) / 2.0;
        thrown = discard(ctx);
        let ok = pass(ctx, pb, mid);
        if ok {
            hi = mid;
        } else {
            lo = mid;
        }
        last = Some((mid, ok));
    }
    // End on the best height (the full column, as laid out first, when none was shorter).
    let mut fits = true;
    if last != Some((hi, true)) {
        thrown = discard(ctx);
        fits = pass(ctx, pb, hi);
        if !fits && hi < full {
            thrown = discard(ctx);
            fits = pass(ctx, pb, full);
        }
    }
    // Their wrap areas stay on the page for the next section; nothing else is held.
    pb.pins.clear();
    // From Word 2013's layout the strict widow/orphan and keep rules (`Flow::strict_widow_control`)
    // can push text past even the full column (on a page whose columns are only a couple of lines
    // high, where moving a line on to the next column never helps). The layout first made, without
    // them, always fit it, so lay the page out as it was then rather than leave the pass that
    // spilled to a new page.
    if !fits {
        thrown = discard(ctx);
        pb.relaxed = true;
        pass(ctx, pb, full);
        pb.relaxed = false;
    }
    if fits && ctx.doc.settings.compat_mode <= 14 {
        legacy_balanced_end(pb, blocks, page, top);
    }
    thrown
}

/// Where the text after balanced columns starts in documents in compatibility mode 14 or lower
/// (Word 2010's layout), measured in Word (#6833): only part of the last paragraph's space after
/// counts. With `N` lines of height `L` on the page, `S` the last paragraph's space after and `cu`
/// the columns used (at most `N`), Word takes a column height `H = (N·L + S) / cu`, raised a line
/// at a time until greedily filled columns of that height hold the lines. The next section starts
/// at `H` when that is between the lowest line and the lowest column bottom with the space after.
/// Which line goes in which column doesn't change. Only for a page of plain text lines packed from
/// the section's top (no table, picture, float, border or spacing between them); anything else
/// keeps the end as laid out. For lines of unequal height the step is the first line left over
/// (only equal lines were measured).
fn legacy_balanced_end(pb: &mut PageBuilder, (first, end): (usize, usize), page: usize, top: f32) {
    const EPS: f32 = 0.05;
    let Some(pg) = pb.pages.get(page) else { return };
    let bottom = pb.text_bottom();
    // Per column (by its left edge, in the order filled): the lines' (top, height).
    let mut cols: Vec<(f32, Vec<(f32, f32)>)> = Vec::new();
    let mut after = None;
    for it in &pg.items {
        let rect = match it {
            Placed::Lines { story: StoryRef::Body, path, para, l0, l1, x, y, .. } => {
                let Some(b) = path.0.first().map(|b| *b as usize) else { return };
                if b < first || b >= end {
                    continue;
                }
                let (Some(f), Some(lines), 0) = (para.lines.get(*l0), para.lines.get(*l0..*l1), path.depth()) else { return };
                if cols.last().is_none_or(|c| (c.0 - *x).abs() > 0.5) {
                    cols.push((*x, Vec::new()));
                }
                let Some((_, col)) = cols.last_mut() else { return };
                for l in lines {
                    if l.beside || l.height <= EPS {
                        return;
                    }
                    col.push((y + l.top - f.top, l.height));
                }
                after = Some(para.rp.space_after);
                continue;
            }
            Placed::Lines { .. } | Placed::Fill { .. } | Placed::Rule { .. } => continue,
            Placed::Image { rect, .. }
            | Placed::Shape { rect, .. }
            | Placed::Graphic { rect, .. }
            | Placed::Clip { rect, .. }
            | Placed::Cell { rect, .. }
            | Placed::Object { rect, .. } => rect,
        };
        if rect.y < bottom && rect.y + rect.h > top {
            return;
        }
    }
    let Some(sa) = after.filter(|a| *a > EPS) else { return };
    // Every column packed from the top, line under line.
    let mut lines_bottom = top;
    for (_, col) in &cols {
        let mut at = top;
        for &(t, h) in col {
            if (t - at).abs() > EPS {
                return;
            }
            at = t + h;
        }
        lines_bottom = lines_bottom.max(at);
    }
    // The flow ends the last paragraph's full space after below its last line, nothing more.
    let Some(&(t, h)) = cols.last().and_then(|(_, c)| c.last()) else { return };
    if (pb.y - (t + h + sa)).abs() > EPS {
        return;
    }
    let heights: Vec<f32> = cols.iter().flat_map(|(_, c)| c.iter().map(|&(_, h)| h)).collect();
    let n = heights.len();
    let cu = pb.cols.len().min(n).max(1);
    let mut col_h = (heights.iter().sum::<f32>() + sa) / cu as f32;
    let mut held = false;
    for _ in 0..=n {
        match first_left_over(&heights, cu, col_h + EPS) {
            None => {
                held = true;
                break;
            }
            Some(step) => col_h += step,
        }
    }
    if !held {
        return;
    }
    let end_y = lines_bottom.max((top + col_h).min(bottom));
    if end_y < pb.y - EPS && end_y >= pb.max_y - EPS {
        let kept = end_y - (t + h);
        pb.y = end_y;
        if let Some(prev) = pb.prev.as_mut() {
            prev.2 = kept;
        }
    }
}

/// Lines of `heights` filled in order into `cols` columns `h` high (whole lines, a line too tall
/// for an empty column left over): the height of the first line that doesn't fit, if any.
fn first_left_over(heights: &[f32], cols: usize, h: f32) -> Option<f32> {
    let (mut col, mut used) = (0, 0.0);
    for &lh in heights {
        if used + lh > h {
            col += 1;
            used = 0.0;
            if col >= cols || lh > h {
                return Some(lh);
            }
        }
        used += lh;
    }
    None
}

/// The floating objects Word holds while it balances the columns on `page`, in documents in a
/// compatibility mode below 15: those anchored in body paragraphs `first..end` that text wraps
/// around, where the first, unbalanced layout placed them on that page. Balancing moves only
/// the text around them, and they don't make the columns any taller.
fn pinned_floats(ctx: &mut Ctx, pb: &PageBuilder, (first, end): (usize, usize), page: usize) -> Vec<Pin> {
    use wordcraft_doc::para::Wrap;
    let Some(pg) = pb.pages.get(page) else { return Vec::new() };
    let mut pins: Vec<Pin> = Vec::new();
    for it in &pg.items {
        let Placed::Object { rect, story: StoryRef::Body, path, off, wrap, .. } = it else { continue };
        if !matches!(wrap, Wrap::TopAndBottom | Wrap::Square | Wrap::Tight | Wrap::Through) {
            continue;
        }
        let [b] = path.0.as_slice() else { continue };
        let block = *b as usize;
        if block < first || block >= end || pins.iter().any(|p| p.block == block && p.rect == *rect) {
            continue;
        }
        let Some(Block::Para(p)) = ctx.doc.body.get(block).map(|b| &**b) else { continue };
        let Some(oi) = p.objects_with_offsets().position(|(o, _)| o == *off) else { continue };
        let Some(o) = p.objects.get(oi) else { continue };
        let Some((_, _, float)) = floating(o) else { continue };
        let outline = ctx.wrap_outline(o);
        if let Some(area) = wrap_area(*rect, float, outline.as_deref().map(Vec::as_slice)) {
            pins.push(Pin { page, block, oi, rect: *rect, area });
        }
    }
    pins
}

/// Milliseconds since an arbitrary epoch (monotonic on native; the browser's clock on the web).
pub fn now_ms() -> f64 {
    #[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
    {
        static T0: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        T0.get_or_init(std::time::Instant::now).elapsed().as_secs_f64() * 1000.0
    }
    // `Instant::now()` panics on wasm32-unknown-unknown, so ask the browser's clock.
    #[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
    {
        let ms = js_sys::Date::now();
        if ms.is_finite() { ms } else { 0.0 }
    }
}
