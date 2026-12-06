use super::boxes::{BoxInput, clear_of_float_tables, layout_box};
use super::ctx::{Ctx, with_pct_base, with_pin};
use super::floats::{WrapArea, align_in, body_wraps, floating};
use super::flow::again;
use super::headers::{header_frame_wraps, header_items_cap, header_table_areas, placed_cost, starts_section};
use super::notes::table_notes;
use super::page::{PageBuilder, PageFrame, even_gutter_sect, page_frame};
use super::placed::Placed;
use super::{Anchor, Arc, Counters, HeightRule, Path, Rect, StoryRef, TableFloat, ViewMode, Wrap, table};

/// Footer tables and mid-page drawings let body flow resume below them.
pub(crate) fn footer_body_wraps(ctx: &mut Ctx, pb: &PageBuilder) -> Vec<WrapArea> {
    if pb.web || ctx.opts.view == ViewMode::Read {
        return Vec::new();
    }
    let Some(page) = pb.pages.last() else { return Vec::new() };
    let first = starts_section(&pb.pages, pb.pages.len().saturating_sub(1), &ctx.hf.sections);
    let key = (page.section, page.number, first);
    if let Some(areas) = ctx.footer_wraps.get(&key) {
        return areas.clone();
    }
    ctx.footer_wraps.insert(key, Vec::new());
    let doc = ctx.doc;
    let hf = Arc::clone(&ctx.hf);
    let Some((_, sect)) = hf.sections.get(page.section) else { return Vec::new() };
    if sect.text_direction.is_turned() {
        return Vec::new();
    }
    let set = hf.feet.set(page.section);
    let id = if sect.title_page && first {
        set.first
    } else if doc.settings.even_odd_headers && page.number.is_multiple_of(2) {
        set.even
    } else {
        set.default
    };
    let Some(id) = id else { return Vec::new() };
    let Some(part) = doc.parts.get(&id) else { return Vec::new() };
    let blocks = part.blocks.clone();
    let x = sect.text_left(ctx.mirror);
    let base = hf.defining_width(true, page.section, Some(id));
    let counters = std::mem::take(&mut ctx.counters);
    let boxes = std::mem::take(&mut ctx.boxes);
    let chains = std::mem::take(&mut ctx.chains);
    let fields = ctx.fields.clone();
    let grid = std::mem::take(&mut ctx.grid);
    let track = std::mem::replace(&mut ctx.track_totals, false);
    ctx.fields.page = page.number;
    let areas = again(ctx, 0, |ctx| {
        with_pct_base(ctx, base, |ctx| {
            let story = StoryRef::Part(id);
            let (h, ..) =
                with_pin(ctx, id, sect, page.number, None, |ctx| layout_box(ctx, BoxInput::other(story, &blocks, sect.text_width(), 0, None)).height);
            let y = sect.page_h - sect.footer - h;
            let even = even_gutter_sect(ctx.even_gutter, sect, page.number);
            let frame = PageFrame { sect, margin_area: None, origin: (x, y), number: page.number, mirror: ctx.mirror }.gutter_moved(even.as_ref());
            let (positioned, _, _, pinned) =
                with_pin(ctx, id, sect, page.number, None, |ctx| layout_box(ctx, BoxInput::other(story, &blocks, sect.text_width(), 0, Some(frame))));
            let mut areas = positioned.page_table_wraps;
            areas.extend(positioned.exclusions.into_iter().filter(|(_, top_bottom, ..)| *top_bottom));
            for (rect, ..) in &mut areas {
                rect.x += x;
                rect.y += y;
            }
            // Pinned bounds are already on the page. Reserved-band drawings cap it instead.
            areas.extend(pinned);
            areas.retain(|(rect, top_bottom, ..)| !*top_bottom || !super::footer_band_overlap(*rect, sect));
            areas
        })
    });
    ctx.counters = counters;
    ctx.boxes = boxes;
    ctx.chains = chains;
    ctx.fields = fields;
    ctx.grid = grid;
    ctx.track_totals = track;
    ctx.footer_wraps.insert(key, areas.clone());
    areas
}

fn row_keeps_next(row: &table::RowLayout) -> bool {
    kept_para_bottom(row).is_some()
}

/// When the row is kept with the next (Word takes the row's keep flag from the first paragraph
/// of its first cell), how far below the row's top that paragraph ends.
fn kept_para_bottom(row: &table::RowLayout) -> Option<f32> {
    let items = row.cells.first().and_then(|cell| row.items.get(cell.items.clone()))?;
    let (depth, story) = items
        .iter()
        .filter_map(|item| match item {
            Placed::Cell { table, story, .. } => Some((table.0.len() + 3, *story)),
            _ => None,
        })
        .min_by_key(|(depth, _)| *depth)?;
    let first = || {
        items.iter().filter_map(move |item| match item {
            Placed::Lines { path, story: own, para, l0, l1, y, .. } if path.0.len() == depth && path.0.last() == Some(&0) && *own == story => {
                Some((para, *l0, *l1, *y))
            }
            _ => None,
        })
    };
    if !first().next().is_some_and(|(para, ..)| para.rp.keep_next) {
        return None;
    }
    Some(first().fold(0.0f32, |bottom, (para, l0, l1, y)| {
        let base = para.lines.get(l0).map_or(0.0, |l| l.top);
        let end = para.lines.get(l0..l1).and_then(|ls| ls.last()).map_or(0.0, |l| l.top - base + l.height);
        bottom.max(y + end)
    }))
}

/// Measured in Word: a row kept with the next is not split while anything is above it on the
/// page; it starts the next page whole. The paragraph that keeps it may still split when it is
/// itself taller than the room (its last line then stays with what follows).
/// A row holding a nested table keeps today's split: its nested rows have their own cut
/// ([`nested_keep_cut`]), and the measured cases have no nested tables.
fn keeps_whole(row: &table::RowLayout, room: f32) -> bool {
    whole_kept_para_bottom(row).is_some_and(|bottom| bottom <= room + 0.01)
}

/// [`kept_para_bottom`] for a row the rule of [`keeps_whole`] applies to.
fn whole_kept_para_bottom(row: &table::RowLayout) -> Option<f32> {
    let mut depths = row.items.iter().filter_map(|it| if let Placed::Cell { table, .. } = it { Some(table.0.len()) } else { None });
    let own = depths.clone().min();
    if depths.any(|d| Some(d) != own) {
        return None;
    }
    kept_para_bottom(row)
}

/// The cut that leaves every row of a nested table marked "can't split" whole: just below the
/// top of the highest such row the cut at `room` runs through, moved up again while it runs
/// through another one (Word moves such a row on with the rest of the outer row, observed in the
/// docxide-pdf `nested-first-row-*-cant1` cases). Like the split itself, a row "runs through"
/// the cut when it ends below the room left for text there, above the row's bottom band; the cut
/// goes that band below the row's top, so the text and rows ending at its top stay.
/// shortcut: the moved row's side borders and shading keep that band's height on the page, and
/// on the next page its cell area and shading start that band less its top margin below its
/// first line (clicks there miss the cell). Only an explicit bottom cell margin or a thick outer
/// border shows it, never Word's defaults; upgrade with a separate drawing cut in split_row that
/// moves a nested cell starting between the limit and the cut whole from its top.
fn nested_keep_cut(doc: &wordcraft_doc::Document, row: &table::RowLayout, room: f32) -> f32 {
    let own = row.items.iter().filter_map(|it| if let Placed::Cell { table, .. } = it { Some(table.0.len()) } else { None }).min();
    // Each nested row's top and bottom when it can't split. A vertically merged cell runs past
    // its own row, so a row ends where its shortest cell does.
    let mut bands: std::collections::BTreeMap<(StoryRef, &[u32], usize), Option<(f32, f32)>> = std::collections::BTreeMap::new();
    // The split runs a cell aligned to the middle or bottom from its top: so do its bands.
    let mut shift = vec![0.0f32; row.items.len()];
    for al in row.cells.iter().filter_map(|c| c.align.as_ref()) {
        shift.get_mut(al.content.clone()).into_iter().flatten().for_each(|d| *d = al.dy);
    }
    for (it, &dy) in row.items.iter().zip(&shift) {
        let Placed::Cell { rect, table, row: r, story, .. } = it else { continue };
        if Some(table.0.len()) <= own {
            continue;
        }
        let rect = Rect { y: rect.y - dy, ..*rect };
        let band = bands
            .entry((*story, table.0.as_slice(), *r))
            .or_insert_with(|| doc.table(*story, table).filter(|t| t.row_cant_split(&doc.styles, *r)).map(|_| (rect.y, rect.bottom())));
        if let Some((top, bottom)) = band {
            *top = top.min(rect.y);
            *bottom = bottom.min(rect.bottom());
        }
    }
    let below = row.bottom.clamp(0.0, room.max(0.0));
    let mut bands: Vec<(f32, f32)> = bands.into_values().flatten().collect();
    // From the lowest top up: once the cut moves up to a row, the rows starting below it are
    // wholly under it, and a row the old cut ran through still runs through the new one.
    bands.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut cut = room;
    for (top, bottom) in bands {
        let limit = cut - below;
        if top < limit && bottom > limit + 0.01 {
            cut = top + below;
        }
    }
    cut
}

/// [`table::split_row_keeping_cells`] that doesn't split a nested "can't split" row either.
fn split_keeping_nested(doc: &wordcraft_doc::Document, row: &table::RowLayout, room: f32) -> Option<(table::RowLayout, table::RowLayout)> {
    table::split_row_keeping_cells(row, nested_keep_cut(doc, row, room))
}

/// Whether repeated header rows `repeated_height` tall leave room on a continuation page or
/// column whose body is `body_h` tall. Word repeats header rows shorter than the body even when
/// the row after them overflows, and stops repeating them only when they alone fill it
/// (ECMA-376 §17.4.49 `tblHeader`; measured in Word).
fn header_block_fits(repeated_height: f32, body_h: f32) -> bool {
    repeated_height < body_h - 0.01
}

fn row_can_start(doc: &wordcraft_doc::Document, row: &wordcraft_doc::Row, laid: &table::RowLayout, room: f32, page_height: f32) -> bool {
    // Whole, the row needs the border below it too, as `place_table` places it.
    if laid.height + laid.edge <= room + 0.01 {
        return true;
    }
    // A kept row that does not fit whole starts the next page (see `place_table`).
    if row.props.header
        || row.props.cant_split
        || keeps_whole(laid, room)
        || (row.props.height_rule == HeightRule::Exact && row.props.height.is_some_and(|h| h > 0.0))
    {
        return false;
    }
    if row.props.height_rule == HeightRule::AtLeast && row.props.height.is_some_and(|h| h > room + 0.01 && h <= page_height + 0.01) {
        return false;
    }
    split_keeping_nested(doc, laid, room).is_some()
}

/// Whether row `ri`, which fits where it would start, goes on to the next page with the rows it
/// is kept with (keep with next, #2494): the row ending their chain can't start in the `room`
/// left below `ri`'s top once the chain is placed (`page_height` is a page's room under the
/// repeated header rows). A chain that doesn't fit in `room` at all moves on too.
fn kept_chain_moves(
    doc: &wordcraft_doc::Document,
    t: &wordcraft_doc::Table,
    tl: &table::TableLayout,
    kept: &[(usize, f32)],
    ri: usize,
    room: f32,
    page_height: f32,
) -> bool {
    kept.get(ri).is_some_and(|&(end, height)| {
        if end == ri {
            return false;
        }
        let (Some(next), Some(laid)) = (t.rows.get(end), tl.rows.get(end)) else { return false };
        let room = room - height;
        room < -0.01 || !row_can_start(doc, next, laid, room, page_height)
    })
}

/// The rows of laid-out table `tl` from `first` that are kept with the next (`row_keeps_next`,
/// the chain `place_table` resolves), whole: the row ending the chain and the chain's height. A
/// chain cut short would look as if it fits on a page when the table flow can't keep it there.
/// `total` is the table's row count (`tl` may hold only the first of them, [`layout_ahead_kept`]).
fn kept_chain(tl: &table::TableLayout, first: usize, total: usize) -> (usize, f32) {
    let rows = tl.rows.iter().enumerate().skip(first);
    let kept = rows.take_while(|(ri, row)| ri + 1 < total && row_keeps_next(row));
    kept.fold((first, 0.0), |(_, height), (ri, row)| (ri + 1, height + row.height))
}

/// The room table `t` (body block `block`) needs under a paragraph kept with it, for keep with
/// next: the room under which [`place_table`] moves its first row on to the next page. That is
/// its repeated header rows and the rows kept with the next after them (`row_keeps_next`, the
/// same chain `place_table` resolves, [`kept_chain`]), then the start of
/// the row after them as [`row_can_start`] decides it: the whole row when it can't split,
/// otherwise the least that splits off (a paragraph kept with the table goes over with it when
/// that much is not left, as in Word). None when the table floats or has no rows, or when the
/// rows would not fit on a page of `page_height` (the table flow does not move them then): the
/// caller's fixed start stands.
pub(crate) fn kept_rows_room(
    ctx: &mut Ctx,
    doc_table: &wordcraft_doc::Table,
    block: usize,
    width: f32,
    page_height: f32,
    counters: &Counters,
) -> Option<f32> {
    // The rows as laid out: deleted ones are left out while deletions are hidden.
    let shown = table::shown(ctx, doc_table);
    let t: &wordcraft_doc::Table = &shown;
    if t.props.float.is_some() || t.rows.is_empty() {
        return None;
    }
    let first = t.rows.iter().take_while(|row| row.props.header).count();
    // Laid out ahead of the flow without consuming its state (as `footer_table_wraps`).
    let tl = layout_ahead_kept(ctx, (doc_table, t), block, width, counters, first);
    let mut height: f32 = tl.rows.iter().take(first).map(|r| r.height).sum();
    // In Word 2007-2010 layout (compatibility modes 12 to 14) the header rows may stay alone at
    // the foot of a page (`place_table`), so a paragraph kept with the table keeps with them only,
    // with the border below the last of them.
    if first > 0 && header_rows_may_stay_alone(ctx.doc) {
        return (height <= page_height + 0.01).then(|| height + tl.rows.get(first - 1).map_or(0.0, |r| r.edge));
    }
    let (ri, chain) = kept_chain(&tl, first, t.rows.len());
    height += chain;
    if height > page_height + 0.01 {
        return None;
    }
    let (row, laid) = (t.rows.get(ri)?, tl.rows.get(ri)?);
    Some(height + row_start(ctx.doc, row, laid, page_height - height))
}

/// Table `doc_table` (body block `block`) laid out ahead of the flow without consuming its
/// state (as `footer_table_wraps`): list and equation numbers, text-box budgets and fields stay
/// where they were.
/// The first rows of table `doc_table` ([`layout_ahead`]) that a paragraph kept with it needs:
/// its `first` repeated header rows, the rows kept with the next after them ([`kept_chain`]) and
/// the row ending that chain, each laid out as in the whole table. A long table's other rows are
/// left out: more rows are laid out only while the chain runs on to the last one laid out. `t` is
/// the table's rows as shown ([`table::shown`]).
fn layout_ahead_kept(
    ctx: &mut Ctx,
    (doc_table, t): (&wordcraft_doc::Table, &wordcraft_doc::Table),
    block: usize,
    width: f32,
    counters: &Counters,
    first: usize,
) -> table::TableLayout {
    let total = t.rows.len();
    #[cfg(test)]
    if tests::WHOLE_LOOK_AHEAD.get() {
        return layout_ahead(ctx, doc_table, block, width, counters, total);
    }
    let mut want = first.saturating_add(1);
    loop {
        let count = prefix_rows(t, want);
        let tl = layout_ahead(ctx, doc_table, block, width, counters, count);
        if count >= total {
            return tl;
        }
        let (ri, _) = kept_chain(&tl, first, total);
        if ri < count {
            return tl;
        }
        want = count.saturating_mul(2).max(ri + 1);
    }
}

/// How many rows from the top of `t` hold its first `n` and every vertical merge running on
/// from them, so that each of the `n` rows is laid out as in the whole table.
fn prefix_rows(t: &wordcraft_doc::Table, n: usize) -> usize {
    let mut n = n.min(t.rows.len());
    while t.rows.get(n).is_some_and(|r| r.cells.iter().any(|c| c.props.vmerge == wordcraft_doc::props::VMerge::Continue)) {
        n += 1;
    }
    n
}

/// `count` is how many rows from the top are laid out (see [`table::layout_table_prefix`]).
fn layout_ahead(ctx: &mut Ctx, doc_table: &wordcraft_doc::Table, block: usize, width: f32, counters: &Counters, count: usize) -> table::TableLayout {
    let saved = (
        std::mem::replace(&mut ctx.counters, counters.clone()),
        std::mem::take(&mut ctx.boxes),
        std::mem::take(&mut ctx.chains),
        ctx.fields.clone(),
        ctx.grid,
        ctx.track_totals,
    );
    let tl =
        again(ctx, ctx.eq_count, |ctx| table::layout_table_prefix(ctx, StoryRef::Body, doc_table, &[block as u32], width, (1, false, None), count));
    (ctx.counters, ctx.boxes, ctx.chains, ctx.fields, ctx.grid, ctx.track_totals) = saved;
    tl
}

/// Whether [`place_table`] moves inline table `t` to a new page for the page break before its
/// first cell's first paragraph (set on it or by its style). A paragraph kept with such a table
/// keeps with nothing on its page.
pub(crate) fn table_breaks_before(ctx: &Ctx, t: &wordcraft_doc::Table) -> bool {
    let shown = table::shown(ctx, t);
    let first = shown.rows.first().and_then(|r| r.cells.first()).and_then(|c| c.blocks.first()).and_then(|b| b.as_para());
    table::float(ctx, &shown).is_none() && first.is_some_and(|p| ctx.styles.resolve_para(&p.props).page_break_before)
}

/// Whether inline table `doc_table` (body block `block`), after a paragraph kept with it whose
/// bottom (with its space after) is at `start` on the current page, can begin there as
/// [`place_table`] places it: below its own space before and the floating objects in its way,
/// its repeated header rows and the rows kept with the next after them, then the start of the
/// row after them as [`row_can_start`] decides it. A first row that can't split (Can't Split or
/// an exact height) and doesn't fit cannot begin, however tall: Word moves the kept paragraph
/// on with it once (Word for Mac, synthetic controls). None when the table floats, opens with a
/// page break, is hidden, has no rows or its header rows may stay alone at the foot of a page
/// ([`header_rows_may_stay_alone`]): the caller's own rule stands.
pub(crate) fn kept_table_can_start(
    ctx: &mut Ctx,
    pb: &PageBuilder,
    doc_table: &wordcraft_doc::Table,
    block: usize,
    start: f32,
    body_top: f32,
) -> Option<bool> {
    if pb.web || table::hides_whole(ctx, doc_table) || table_breaks_before(ctx, doc_table) {
        return None;
    }
    let shown = table::shown(ctx, doc_table);
    let t: &wordcraft_doc::Table = &shown;
    let first = t.rows.iter().take_while(|row| row.props.header).count();
    if table::float(ctx, t).is_some() || t.rows.is_empty() || (first > 0 && header_rows_may_stay_alone(ctx.doc)) || !start.is_finite() {
        return None;
    }
    let counters = ctx.counters.clone();
    let tl = layout_ahead_kept(ctx, (doc_table, t), block, pb.col_w(), &counters, first);
    let gap = t.props.space_before.filter(|s| s.is_finite() && *s > 0.0 && start > pb.top + 0.01).map_or(0.0, |s| s.min(MAX_TABLE_SPACE));
    let (x0, x1) = (pb.col_x() + tl.x, pb.col_x() + tl.x + tl.width);
    let y = floats_clear_y(ctx, pb, start + gap, x0, x1, tl.rows.first().map_or(0.0, |r| r.height));
    let mut height: f32 = tl.rows.iter().take(first).map(|r| r.height).sum();
    let (ri, chain) = kept_chain(&tl, first, t.rows.len());
    height += chain;
    let room = pb.bottom - y - height;
    let Some((row, laid)) = t.rows.get(ri).zip(tl.rows.get(ri)) else {
        let edge = ri.checked_sub(1).and_then(|i| tl.rows.get(i)).map_or(0.0, |r| r.edge);
        return Some(edge <= room + 0.01);
    };
    let page_height = pb.bottom - body_top - height;
    // Rows kept with the next that, with the start of the row after them, are taller than a
    // page: moving the paragraph gains nothing (see `kept_rows_room`), so its own rule stands.
    if ri > first && (page_height < -0.01 || row_start(ctx.doc, row, laid, page_height) > page_height + 0.01) {
        return None;
    }
    if room < -0.01 {
        return Some(false);
    }
    Some(row_can_start(ctx.doc, row, laid, room, page_height))
}

/// Whether a table's repeated header rows are laid out as one unit that a page never breaks and
/// that moves on with the table when it doesn't fit ([`place_table`]). Word does this from Word
/// 2007 layout (compatibility mode 12) and for Word 97-2003 binary files. For RTF files and DOCX
/// files in Word 2003 layout (mode 11 and below) it lays them out like ordinary rows on the
/// table's first page: a page may break between them, they may stay alone at the foot of a page,
/// and they repeat only on pages after the one holding the last of them (Word-measured).
fn header_rows_are_one_unit(doc: &wordcraft_doc::Document) -> bool {
    doc.settings.compat_mode >= wordcraft_doc::LEGACY_COMPAT_MODE || doc.settings.word97_binary
}

/// Whether a table's repeated header rows may stay alone at the foot of a page, without the row
/// after them: in Word 2007-2010 layout (compatibility modes 12 to 14, measured in modes 12 and
/// 14). Word 2013 layout does not let them, nor does Word for a Word 97-2003 binary file (mode
/// 11, measured on .doc files against Word's own PDFs); RTF and mode-11 DOCX files don't keep
/// them as a unit at all ([`header_rows_are_one_unit`]).
fn header_rows_may_stay_alone(doc: &wordcraft_doc::Document) -> bool {
    (wordcraft_doc::LEGACY_COMPAT_MODE..wordcraft_doc::COMPAT_MODE_CURRENT).contains(&doc.settings.compat_mode)
}

/// The least room in which [`row_can_start`] lets `laid` start: its height when it can't split.
fn row_start(doc: &wordcraft_doc::Document, row: &wordcraft_doc::Row, laid: &table::RowLayout, page_height: f32) -> f32 {
    let (mut lo, mut hi) = (0.0f32, (laid.height + laid.edge).max(0.0));
    if !hi.is_finite() {
        return 0.0;
    }
    // A kept row starts only whole while its kept paragraph fits, yet may split in less room
    // than that paragraph: `row_can_start` does not flip once, so the search below would stop
    // in the split range. The row needs its full height.
    if whole_kept_para_bottom(laid).is_some() {
        return hi;
    }
    // `row_can_start` is true from the row's height down to the least piece that splits off.
    for _ in 0..24 {
        if hi - lo < 0.01 {
            break;
        }
        let mid = (lo + hi) / 2.0;
        if row_can_start(doc, row, laid, mid, page_height) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    hi
}

pub(crate) fn place_table(ctx: &mut Ctx, pb: &mut PageBuilder, doc_table: &wordcraft_doc::Table, block: usize, body_top: f32) {
    // A table after a page break is on the new page: a section's empty closing mark after it is
    // not moved back across it to the break.
    pb.after_break_mark = false;
    // A table whose rows are all tracked deletions, with deletions hidden, is not there at all.
    if table::hides_whole(ctx, doc_table) {
        return;
    }
    // The rows as laid out: deleted ones are left out while deletions are hidden.
    let shown = table::shown(ctx, doc_table);
    let t: &wordcraft_doc::Table = &shown;
    let above = pb.prev.take();
    // A page break before the first row's paragraph moves the whole table to a new page, as
    // Word does (and as an ODT table starting a page opens). Before the table is laid out, so
    // its cells' fields (PAGE) are those of the page it lands on.
    let first = t.rows.first().and_then(|r| r.cells.first()).and_then(|c| c.blocks.first()).and_then(|b| b.as_para());
    let float = table::float(ctx, t);
    if float.is_none() && !pb.at_top() && !pb.web && first.is_some_and(|p| ctx.styles.resolve_para(&p.props).page_break_before) {
        pb.new_page(block, body_top);
        ctx.fields.page = pb.number;
    }
    let width = pb.col_w();
    // Where numbering and the count of text boxes stood before the table, for laying a floating
    // one out again on the page it moves to.
    let snap = (ctx.counters.clone(), ctx.eq_count, ctx.boxes.total());
    // The paragraph above is beside the table's first one, as between two paragraphs: with
    // contextual spacing its space after goes before a paragraph of its own style. Not at the
    // top of a page or column, where the paragraph above was left behind.
    let above = above
        .filter(|_| float.is_none() && !pb.at_top())
        .map(|(style, ctxl, after, ..)| (table::known_style(ctx.doc, &style).to_string(), ctxl, after));
    if let Some((style, true, after)) = &above
        && table::first_style(ctx.doc, t) == Some(style.as_str())
    {
        pb.y -= after;
    }
    let mut tl =
        table::layout_table(ctx, StoryRef::Body, doc_table, &[block as u32], width, 1, (false, above.as_ref().map(|(style, ..)| style.as_str())));
    if let Some(f) = float.filter(|_| !pb.web) {
        // Before Word 2013 layout (compatibility mode 15) an offset places the first cell's text,
        // so the edge sits a cell margin further out (and the indent further); from it the edge,
        // half its border in.
        let legacy = table::float_offset_shift(ctx, t);
        let h: f32 = tl.rows.iter().map(|r| r.height).sum();
        // A frame doesn't break across pages: a table in one stays whole where the frame says.
        if t.props.float.is_none() || h <= pb.uncapped_bottom() - pb.top + 0.01 {
            place_floating_table(ctx, pb, FloatingTable { doc_table, t, tl, snap }, &f, legacy, block, body_top);
            return;
        }
        // Too tall for a page: Word lets it run across pages like a table in the text, from its
        // own left edge.
        tl.x = float_table_x(pb, tl.width, &f, legacy, ctx) - pb.col_x();
    }
    // Its own space above (ODT), not at the top of a page.
    if let Some(s) = t.props.space_before.filter(|s| s.is_finite() && *s > 0.0 && !pb.at_top()) {
        pb.y += s.min(MAX_TABLE_SPACE);
    }
    // A table in the text flow starts below the floating objects in its way.
    below_floats(ctx, pb, pb.col_x() + tl.x, pb.col_x() + tl.x + tl.width, tl.rows.first().map_or(0.0, |r| r.height));
    let header_rows: Vec<usize> = (0..t.rows.len()).take_while(|r| t.rows.get(*r).is_some_and(|row| row.props.header)).collect();
    // What one more repeat of the header rows costs (see `MAX_HEADER_ITEMS`; the items repeated
    // so far are counted in the whole layout).
    let header_cap = header_items_cap();
    let header_cost = header_rows
        .iter()
        .filter_map(|i| tl.rows.get(*i))
        .map(|r| r.items.iter().map(|it| placed_cost(it, header_cap)).fold(0, usize::saturating_add).max(1))
        .fold(0, usize::saturating_add);
    // Resolve kept chains once; nested paragraphs cannot keep their enclosing row.
    let mut kept: Vec<(usize, f32)> = (0..tl.rows.len()).map(|i| (i, 0.0)).collect();
    for i in (0..tl.rows.len().saturating_sub(1)).rev() {
        let Some(row) = tl.rows.get(i) else { continue };
        if i < header_rows.len() || !row_keeps_next(row) {
            continue;
        }
        let Some((end, height)) = kept.get(i + 1).copied() else { continue };
        if let Some(group) = kept.get_mut(i) {
            *group = (end, row.height + height);
        }
    }
    let repeated_height: f32 = header_rows.iter().filter_map(|i| tl.rows.get(*i)).map(|r| r.height).sum();
    // The page and column of the last body row placed, and the borders closing its merges that
    // run on (drawn if the next row starts a new page or column), #8872.
    let last_page = std::cell::Cell::new((0u32, usize::MAX));
    // Where the items of this table's rows on the page and column start; none before one is placed.
    let page_from = std::cell::Cell::new(None::<usize>);
    let pending_end: std::cell::RefCell<Vec<Placed>> = std::cell::RefCell::new(Vec::new());
    // The page `(x, w)` of the merges going on past the last body row placed: only their areas
    // end with the page or column (#9191).
    let pending_spans: std::cell::RefCell<Vec<(f32, f32)>> = std::cell::RefCell::new(Vec::new());
    // Places `row` (a part of body row `body`, or a repeated header row for `None`; `goes_on`
    // when the rest of the row goes on to the next page or column) and returns where its items
    // start in the page's items.
    let place = |pb: &mut PageBuilder, row: &table::RowLayout, body: Option<usize>, goes_on: bool| -> usize {
        let (x, y) = (pb.col_x() + tl.x, pb.y);
        let limit = pb.bottom.max(y + row.height);
        let edges = body.and_then(|ri| tl.merge_edges.get(ri));
        // A merged cell runs over the pages of its rows: on each its area is the rows there.
        let starts_page = body.is_some() && last_page.get() != (pb.number, pb.col);
        // How much shorter than its row this part is (the part of a split row that goes on).
        let shorter = body.and_then(|ri| tl.rows.get(ri)).map_or(0.0, |r| r.height - row.height);
        let mut fills = Vec::new();
        let mut rules = Vec::new();
        if let Some(edges) = edges {
            last_page.set((pb.number, pb.col));
            // A merge ending in a row that splits goes on past the part left here too.
            let ends = edges.ends.iter().filter(|_| goes_on);
            *pending_spans.borrow_mut() = edges.spans.iter().chain(ends).map(|&(sx, sw)| (x + sx, sw)).collect();
            *pending_end.borrow_mut() = edges
                .end
                .iter()
                .filter_map(|it| match it {
                    Placed::Rule { x0, x1, border, .. } => {
                        Some(Placed::Rule { x0: x0 + x, y0: y + row.height, x1: x1 + x, y1: y + row.height, border: *border })
                    }
                    _ => None,
                })
                .collect();
            if starts_page {
                // A continuation shorter than its row (the rest of a split row) ends its
                // shading and picture with the row. A single image covering the whole clip is a
                // stretched picture (or the too-many-tiles fallback) and is refit to the shorter
                // clip (#9457); tiles wholly below the new bottom go and those crossing it keep
                // their geometry.
                for it in &edges.top {
                    let mut it = it.clone();
                    match &mut it {
                        Placed::Fill { rect, .. } => {
                            rect.h = (rect.h - shorter).max(0.0);
                            fills.push(it);
                        }
                        Placed::Clip { rect, items, .. } => {
                            let orig = *rect;
                            rect.h = (rect.h - shorter).max(0.0);
                            let clip = *rect;
                            if let [Placed::Image { rect: image, .. }] = items.as_mut_slice()
                                && *image == orig
                            {
                                *image = clip;
                            } else {
                                items.retain(|item| !matches!(item, Placed::Image { rect: image, .. } if !clip.intersects(image)));
                            }
                            fills.push(it);
                        }
                        _ => rules.push(it),
                    }
                }
            }
        }
        let Some(pg) = pb.page() else {
            pb.y += row.height;
            pb.content_bottom = pb.content_bottom.max(pb.y);
            return 0;
        };
        if starts_page {
            page_from.set(Some(pg.items.len()));
        }
        // Continuing shading and pictures go under the row's items (their text and borders),
        // the merge's top rules over them.
        let mut start = pg.items.len();
        for (k, it) in fills.iter().chain(&row.items).chain(&rules).enumerate() {
            if k == fills.len() {
                start = pg.items.len();
            }
            let mut it = it.clone();
            // Only a merge's area goes on past the row (other clips, such as a floating canvas,
            // keep their size), #9191; a header row's are all cut as before.
            let merged = match &it {
                Placed::Fill { rect, .. } | Placed::Clip { rect, .. } | Placed::Cell { rect, .. } => edges.is_none_or(|e| e.runs_on(rect, goes_on)),
                _ => false,
            };
            it.translate(x, y);
            // A merged cell spans rows that may land on later pages: its area ends at this
            // page's bottom (the continuation rows draw their own part), #8872.
            if merged
                && let Placed::Fill { rect, .. } | Placed::Clip { rect, .. } | Placed::Cell { rect, .. } = &mut it
                && rect.bottom() > limit
            {
                rect.h = (limit - rect.y).max(0.0);
            }
            pg.items.push(it);
        }
        pb.y += row.height;
        pb.content_bottom = pb.content_bottom.max(pb.y);
        start
    };
    // The page or column ends here: close the merges running on to the next one, #8872.
    let close_merges = |pb: &mut PageBuilder| {
        let end = std::mem::take(&mut *pending_end.borrow_mut());
        let spans = std::mem::take(&mut *pending_spans.borrow_mut());
        let bottom = pb.y;
        let from = page_from.take();
        if let Some(pg) = pb.page()
            && let Some(from) = from
        {
            // The areas of the merges going on end with the last row on the page (#9191).
            for it in pg.items.iter_mut().skip(from) {
                if let Placed::Fill { rect, .. } | Placed::Clip { rect, .. } | Placed::Cell { rect, .. } = it
                    && spans.iter().any(|&(sx, sw)| (rect.x - sx).abs() < 0.01 && (rect.w - sw).abs() < 0.01)
                    && rect.y < bottom
                    && rect.bottom() > bottom
                {
                    rect.h = bottom - rect.y;
                }
            }
            pg.items.extend(end);
        }
    };
    // Measured in Word: an at-least row's minimum height is reserved, not split. Where less room
    // than that is left on a page that already holds something, the row starts the next page
    // whole; a row taller than a page then splits from the top of that page.
    let short_of_min = |ri: usize, room: f32| {
        t.rows.get(ri).is_some_and(|r| r.props.height_rule == HeightRule::AtLeast && r.props.height.is_some_and(|h| h > room + 0.01))
    };
    // Repeated header rows are one unit ([`header_rows_are_one_unit`]): a page never breaks
    // between two of them. Where they don't all fit (with the border below the last) under what
    // is on the page, but do on a page, the table starts on the next page.
    let first = header_rows.len();
    let headers_height: f32 = tl.rows.iter().take(first).map(|r| r.height).sum();
    let headers_edge = first.checked_sub(1).and_then(|i| tl.rows.get(i)).map_or(0.0, |r| r.edge);
    let one_unit = header_rows_are_one_unit(ctx.doc);
    if first > 1
        && one_unit
        && !pb.at_top()
        && pb.y + headers_height + headers_edge > pb.bottom + 0.01
        && headers_height + headers_edge <= pb.bottom - body_top + 0.01
    {
        pb.advance(block, body_top);
        let height = tl.rows.first().map_or(0.0, |r| r.height);
        below_header_wraps(ctx, pb, pb.col_x() + tl.x, pb.col_x() + tl.x + tl.width, height);
    }
    // Like Word, repeated header rows don't stay alone at the bottom of a page: when the first row
    // after them can't start under them there, the table starts on the next page. In Word
    // 2007-2010 layout (compatibility modes 12 to 14) they do ([`header_rows_may_stay_alone`]),
    // and where they are not one unit (RTF and Word 2003-layout DOCX) they break like ordinary rows.
    if !header_rows.is_empty()
        && one_unit
        && !header_rows_may_stay_alone(ctx.doc)
        && !pb.fresh()
        && let Some(row) = tl.rows.get(first)
    {
        let room = pb.bottom - pb.y - headers_height;
        let splittable = !t.rows.get(first).is_some_and(|r| r.props.cant_split);
        let cannot_start = row.height + row.edge > room + 0.01
            && (short_of_min(first, room) || keeps_whole(row, room) || !(splittable && split_keeping_nested(ctx.doc, row, room).is_some()));
        // Nor when the first row fits but goes on with the rows it is kept with (keep with next),
        // which a fresh page keeps together: the header rows go with it instead of staying alone
        // above the gap. Where no page would keep them together, the rows stay under the headers.
        let page_height = pb.bottom - body_top - repeated_height;
        let kept_moves = !cannot_start
            && !pb.web
            && kept_chain_moves(ctx.doc, t, &tl, &kept, first, room, page_height)
            && !kept_chain_moves(ctx.doc, t, &tl, &kept, first, page_height, page_height);
        if cannot_start || kept_moves {
            pb.advance(block, body_top);
            let height = tl.rows.first().map_or(0.0, |r| r.height);
            below_header_wraps(ctx, pb, pb.col_x() + tl.x, pb.col_x() + tl.x + tl.width, height);
        }
    }
    // For the move-on rule, the table's own header rows at the top of a page leave it empty.
    let table_at_top = pb.at_top();
    let table_at_fresh = pb.fresh();
    // Whether the row before was split across a page break: its tail is above the next row.
    let mut prev_split = false;
    // Cells starting a vertical merge on this page that are placed again if a page break cuts
    // the merge ([`table::MergeAlign`]).
    let mut merges: Vec<PendingMerge> = Vec::new();
    for (ri, row) in tl.rows.iter().enumerate() {
        // Measured in Word: only the first row of a run of rows kept with the next is checked
        // against the room left (the first kept row, or the first after a split row's tail).
        // Rows after it are placed like any row and split at the foot of a page.
        let run_start = ri >= header_rows.len()
            && row_keeps_next(row)
            && (prev_split || ri.checked_sub(1).and_then(|prev| kept.get(prev)).is_none_or(|&(end, _)| end < ri));
        // Word never splits a row of an exact height: it moves on whole.
        let splittable = ri >= header_rows.len()
            && !t
                .rows
                .get(ri)
                .is_some_and(|r| r.props.cant_split || (r.props.height_rule == HeightRule::Exact && r.props.height.is_some_and(|h| h > 0.0)));
        // A Can't Split row (not an exact one) that is taller than a page, under the repeated
        // header rows, splits where the page ends, as in Word 2013 layout (measured with
        // synthetic documents, #4736): it moves to a fresh page first, then continues across
        // pages. Before Word 2013 layout (and in RTF) Word never splits it: it starts a new page
        // whole and runs off the page ([MS-OI29500] 2.1.120, Word-measured in modes 11 to 14).
        // Column balancing caps `bottom` for a trial; a row that fits the uncapped body is not
        // oversized.
        let oversized_cant_split = ri >= header_rows.len()
            && ctx.doc.settings.compat_mode >= wordcraft_doc::COMPAT_MODE_CURRENT
            && t.rows
                .get(ri)
                .is_some_and(|r| r.props.cant_split && !(r.props.height_rule == HeightRule::Exact && r.props.height.is_some_and(|h| h > 0.0)))
            && row.height + row.edge > (pb.uncapped_bottom() - pb.page_top - repeated_height).max(0.0) + 0.01;
        // When the first body row is such a row and is taller than a whole page, Word gives the
        // table's own header rows a page of their own before it; the row's middle parts have no
        // repeated headers, and its last part repeats them when they fit.
        let separate_headers =
            ri == first && !pb.web && !header_rows.is_empty() && oversized_cant_split && row.height + row.edge > pb.sect.text_height() + 0.01;
        let mut rest: Option<table::RowLayout> = None;
        // The row as it opens a page the table doesn't start on, once it has moved on whole.
        let mut opened: Option<table::RowLayout> = None;
        // On a new page holding only the repeated header rows.
        let mut fresh = false;
        // Nothing but this table's header rows above it on a page it started at the top of.
        let under_top_headers = ri == first && table_at_top;
        // The same, on a page with nothing above the table (a continuous section's top may be
        // part-way down a page).
        let under_fresh_headers = ri == first && table_at_fresh;
        // Each pass places the part of the row that fits, then breaks the page.
        for _ in 0..1000 {
            // The part that goes on from the page before is at least as tall as an at-least
            // row's height says, down to this page's bottom at most.
            if let Some(part) = rest.as_mut() {
                table::grow_to_floor(part, pb.bottom - pb.y);
            }
            let cur = rest.as_ref().or(opened.as_ref()).unwrap_or(row);
            // Each row clears exclusions, including after repeated headers.
            below_header_wraps(ctx, pb, pb.col_x() + tl.x, pb.col_x() + tl.x + tl.width, cur.height);
            // A footer's top-and-bottom drawing on the page stops rows above it; they go on below it.
            let (x0, x1) = (pb.col_x() + tl.x, pb.col_x() + tl.x + tl.width);
            let footer_areas: Vec<_> = footer_body_wraps(ctx, pb).into_iter().filter(|(_, top_bottom, ..)| *top_bottom).collect();
            pb.y = below(&footer_areas, pb.y, x0, x1);
            let free_bottom =
                footer_areas.iter().filter(|(r, ..)| r.y > pb.y + 0.01 && r.x < x1 && r.right() > x0).map(|(r, ..)| r.y).fold(pb.bottom, f32::min);
            // A fitting kept row follows the next row when that row cannot start below it.
            // Move only the prefix's start; an oversized follower cannot separate its kept rows.
            // A run that does not fit moves on even when longer than a page: its rows then split
            // from the top of the next page.
            let defer_kept = run_start
                && pb.y + cur.height <= free_bottom + 0.01
                && !pb.web
                && !pb.at_top()
                && !fresh
                && !under_top_headers
                // Not the first row under the table's own header rows: whether it goes on, with
                // them, is settled above, and going on alone would leave them behind.
                && !(ri == first && first > 0)
                && rest.is_none()
                && kept_chain_moves(ctx.doc, t, &tl, &kept, ri, free_bottom - pb.y, pb.bottom - body_top - repeated_height);
            // A row another row follows needs room for the border below it too (measured in Word).
            if pb.y + cur.height + cur.edge <= free_bottom + 0.01 && !defer_kept {
                break;
            }
            // An at-least row with less room than its minimum moves on whole, unless nothing
            // is above it on this page (moving on would gain nothing).
            let room = free_bottom - pb.y;
            // Its first part on a page that already holds something leaves no cell empty
            // (#4272): moving on can give the cell room there.
            let first_part = rest.is_none() && !pb.at_top() && !fresh && !under_top_headers;
            // A kept row starts the next page whole, and splits there only when taller than it.
            let kept_whole = run_start && keeps_whole(cur, room);
            let moves_on = first_part && (short_of_min(ri, room) || kept_whole);
            // A row that fits the room but for the border below it is still placed whole; an
            // oversized row splits only on a fresh page.
            let split_oversized =
                oversized_cant_split && cur.height > room + 0.01 && (pb.fresh() || fresh || (under_fresh_headers && !separate_headers));
            // Whether the header rows repeat over what goes on to the next page (a row with
            // separate headers gets them only over its last part).
            let headed = ri >= header_rows.len()
                && !header_rows.is_empty()
                && !separate_headers
                && header_block_fits(repeated_height, pb.next_room(body_top))
                && ctx.header_repeats.saturating_add(header_cost) <= header_cap;
            let split = match ((splittable || split_oversized) && !moves_on && !defer_kept, first_part) {
                (false, _) => None,
                (true, true) => table::split_row_opening(cur, nested_keep_cut(ctx.doc, cur, room), true, &ctx.row_tops, headed),
                // On a fresh page, a nested row taller than the room splits rather than overflowing.
                (true, false) => table::split_row_opening(cur, nested_keep_cut(ctx.doc, cur, room), false, &ctx.row_tops, headed)
                    .or_else(|| table::split_row_opening(cur, room, false, &ctx.row_tops, headed)),
            };
            let part_here = split.is_some();
            match split {
                Some((mut a, b)) => {
                    table::lay_turned_in_part(ctx, &mut a);
                    place(pb, &a, Some(ri), true);
                    table_notes(ctx, pb, &a.items);
                    rest = Some(b);
                }
                // Like Word, a row that does not fit on an empty page, or under the header rows
                // repeated there, is placed anyway and runs into the bottom margin.
                None if free_bottom >= pb.bottom - 0.01 && (pb.fresh() || fresh) => break,
                None => {}
            }
            if free_bottom < pb.bottom - 0.01 {
                // A footer drawing interrupts this page, not the remaining table rows.
                pb.y = below(&footer_areas, free_bottom, x0, x1);
                continue;
            }
            // The last row with something on this page.
            let last_here = if part_here { ri } else { ri.saturating_sub(1) };
            fit_cut_merges(ctx, pb, &tl, &mut merges, (ri, last_here));
            close_merges(pb);
            pb.advance(block, body_top);
            let height = header_rows.first().and_then(|i| tl.rows.get(*i)).map_or_else(|| rest.as_ref().unwrap_or(row).height, |r| r.height);
            below_header_wraps(ctx, pb, pb.col_x() + tl.x, pb.col_x() + tl.x + tl.width, height);
            // A column at a continuous section's mid-page top is not a fresh page.
            fresh = pb.fresh();
            // Repeat header rows, up to the layout's cap; with separate headers, only before the
            // row's last part, where it fits under them. Header rows that alone fill the page
            // body are not repeated (Word), or no body row would ever fit under them.
            let remaining = rest.as_ref().unwrap_or(row);
            let repeat = (!separate_headers || remaining.height + remaining.edge + repeated_height <= pb.bottom - pb.y + 0.01)
                && header_block_fits(repeated_height, pb.bottom - pb.top);
            let mut under_headers = false;
            if ri >= header_rows.len() && repeat && ctx.header_repeats.saturating_add(header_cost) <= header_cap {
                ctx.header_repeats = ctx.header_repeats.saturating_add(header_cost);
                for h in header_rows.iter().filter_map(|hr| tl.rows.get(*hr)) {
                    below_header_wraps(ctx, pb, pb.col_x() + tl.x, pb.col_x() + tl.x + tl.width, h.height);
                    place(pb, h, None, false);
                    under_headers = true;
                }
            }
            // A row that starts the new page whole opens with the border of a first row, as in
            // Word, not with the one it shares with the row left behind.
            if rest.is_none() && ri > 0 && !under_headers {
                opened = table::at_page_top(row);
            }
        }
        prev_split = rest.is_some();
        let last = rest.as_ref().or(opened.as_ref()).unwrap_or(row);
        let top = pb.y;
        let base = place(pb, last, Some(ri), false);
        if rest.is_none() {
            merges.extend((0..row.merges.len()).map(|merge| PendingMerge { base, row: ri, merge, top }));
        }
        table_notes(ctx, pb, &last.items);
    }
    // Its own space below (ODT).
    if let Some(s) = t.props.space_after.filter(|s| s.is_finite() && *s > 0.0) {
        pb.y += s.min(MAX_TABLE_SPACE);
    }
    // The mark ending the table's last row is the paragraph above what follows.
    pb.prev = Some((table::ROW_END_STYLE.into(), false, 0.0, false, None));
}

/// A cell starting a vertical merge, placed on the current page: where its row's items start in
/// the page's items, the row (laid-out index), the merge in [`table::RowLayout::merges`] and the
/// row's top on the page.
struct PendingMerge {
    base: usize,
    row: usize,
    merge: usize,
    top: f32,
}

/// Before the page breaks in row `ri` (whose last row with something on the page is `last_here`):
/// place the content of each merge started on the page that runs onto the next one again in its
/// part on this page, as Word does (#7932). Merges that ended on the page stay as they are.
fn fit_cut_merges(ctx: &mut Ctx, pb: &mut PageBuilder, tl: &table::TableLayout, merges: &mut Vec<PendingMerge>, (ri, last_here): (usize, usize)) {
    let x = pb.col_x() + tl.x;
    let bottom = pb.y;
    // From the last placed, so replacing a cell's items leaves the earlier ones where they are.
    for pm in merges.drain(..).rev() {
        let Some(row) = tl.rows.get(pm.row) else { continue };
        let Some(m) = row.merges.get(pm.merge) else { continue };
        if m.last < ri {
            continue;
        }
        let Some(mut items) = table::merge_in_part(ctx, row, m, (pm.row, last_here.max(pm.row)), bottom - pm.top) else { continue };
        for it in &mut items {
            it.translate(x, pm.top);
        }
        let range = pm.base + m.content.start..pm.base + m.content.end;
        if let Some(pg) = pb.page()
            && range.end <= pg.items.len()
        {
            pg.items.splice(range, items);
        }
    }
}

/// The most space a table's own space above or below can add, points (22 inches, Word's
/// largest paragraph spacing).
const MAX_TABLE_SPACE: f32 = 1584.0;

// A body block is either a paragraph or a table, so this cannot collide with a paragraph's
// object index in the early-float map.
const FLOATING_TABLE_OBJECT: usize = usize::MAX;

/// Remember a floating table which intersects earlier text. Like a floating drawing, it must
/// be known before that text is laid out on the next pass. Keep an existing seed after the text
/// moves clear of it, and replace that seed's exclusion instead of appending it twice.
fn remember_floating_table(ctx: &mut Ctx, pb: &mut PageBuilder, block: usize, area: WrapArea, covers_text: bool) {
    let page = pb.pages.len().saturating_sub(1);
    let key = (block, FLOATING_TABLE_OBJECT);
    let seed = pb.early.get(&page).and_then(|v| v.iter().position(|(b, k, _)| (*b, *k) == key)).filter(|k| *k < pb.seeded);
    let above = (area.0.y < pb.y - 0.5 && (covers_text || seed.is_some())).then(|| (page, area.clone()));
    ctx.floats_above.insert(key, above);
    if let Some(slot) = seed.and_then(|k| pb.excl.get_mut(k)) {
        *slot = area.clone();
    } else {
        pb.excl.push(area.clone());
    }
    pb.float_tables.push(area.0);
}

/// A floating table laid out where its anchor stands (`doc_table` as in the document, `t` its rows
/// shown), with where numbering (list counters, equation count) and the count of text boxes laid
/// out stood before it.
struct FloatingTable<'a> {
    doc_table: &'a wordcraft_doc::Table,
    t: &'a wordcraft_doc::Table,
    tl: table::TableLayout,
    snap: (Counters, u32, usize),
}

/// Place floating table `tl` (`w:tblpPr`, or the text frame it stands in): at its own position, which takes no room in the text
/// flow; intersecting text before and after it wraps around it as its frame says
/// ([`table::float_wrap`]).
fn place_floating_table(ctx: &mut Ctx, pb: &mut PageBuilder, ft: FloatingTable, f: &TableFloat, legacy: f32, block: usize, body_top: f32) {
    let FloatingTable { doc_table, t, mut tl, snap } = ft;
    let [dl, dt, dr, db] = f.dist_from_text();
    for attempt in 0..2 {
        let h: f32 = tl.rows.iter().map(|r| r.height).sum::<f32>().clamp(0.0, 100_000.0);
        let w = tl.width.clamp(1.0, 100_000.0);
        let s = pb.sect;
        let h_area = float_table_h_area(pb, f, ctx);
        // The text a table anchored to it stands in: where the next paragraph starts.
        let v_area = match f.v_rel {
            Anchor::Page => (0.0, s.page_h),
            Anchor::Margin => (s.margin_top.abs(), s.text_height()),
            _ => (pb.y, 0.0),
        };
        let x = float_table_x(pb, w, f, legacy, ctx);
        let mut obstacles = if f.overlap { Vec::new() } else { header_table_areas(ctx, pb) };
        if !f.overlap {
            // TopAndBottom spans this table's current and possible distance-adjusted x.
            let left = x.min(h_area.0 + dl) - dl;
            let right = x.max(h_area.0 + dl) + w + dr;
            obstacles.extend(header_frame_wraps(ctx, pb).into_iter().map(
                |(r, top_bottom, ..)| {
                    if top_bottom { Rect::new(left, r.y, right - left, r.h) } else { r }
                },
            ));
        }
        obstacles.extend_from_slice(&pb.float_tables);
        let mut r = clear_of_float_tables(
            Rect::new(x, align_in(v_area, f.y, h, f.v_align), w, h),
            f,
            ctx.doc.settings.compat_mode >= 15,
            // Moved below another, it keeps its distance from the text's edge, half its border in.
            h_area.0 - legacy,
            &obstacles,
        );
        if ctx.doc.settings.compat_mode >= 15 {
            r = beside_pictures(ctx, pb, r, f.overlap);
        }
        // Word leaves a one-row table placed relative to the paragraph at its offset, past the
        // bottom margin, on its anchor's page; only the page's bottom edge stops it, moving it up
        // to end there (never above the page's top).
        let one_row = f.v_rel == Anchor::Paragraph && tl.rows.len() == 1;
        if one_row && r.bottom() > s.page_h {
            r.y = r.y.min(s.page_h - h).max(0.0);
        }
        // Like Word, a table that doesn't fit below the text before it moves to the next page with
        // its anchor: one placed relative to the paragraph with more than one row when it would
        // run off the page, one placed on the page or margin when it would also cover the text
        // already on the page. Only the table itself decides that; text in its clearance around
        // it is wrapped again below.
        let area = r.inset(-dl, -dt, -dr, -db);
        let (covers_text, enters_wrap_area) = pb.page().map_or((false, false), |page| {
            let earlier = &page.items;
            (earlier.iter().any(|item| placed_intersects(item, &r)), earlier.iter().any(|item| placed_intersects(item, &area)))
        });
        let moves = if f.v_rel == Anchor::Paragraph { !one_row && r.bottom() > pb.bottom + 0.01 } else { covers_text && pb.y + h > pb.bottom + 0.01 };
        if attempt == 0 && moves && !pb.at_top() {
            pb.advance(block, body_top);
            // Laid out again on the page it moves to, so its cells' fields (PAGE) are that page's;
            // the first layout's numbering and text boxes are thrown away with it.
            ctx.fields.page = pb.number;
            (ctx.counters, ctx.eq_count) = (snap.0.clone(), snap.1);
            ctx.boxes.rewind(snap.2);
            tl = table::layout_table(ctx, StoryRef::Body, doc_table, &[block as u32], pb.col_w(), 1, (false, None));
            let (h, w) = (tl.rows.iter().map(|r| r.height).sum::<f32>().clamp(0.0, 100_000.0), tl.width.clamp(1.0, 100_000.0));
            if f.v_rel == Anchor::Paragraph {
                let x = float_table_x(pb, w, f, legacy, ctx);
                below_header_wraps(ctx, pb, x, x + w, h);
            }
            continue;
        }
        if let Some(pg) = pb.page() {
            let mut y = r.y;
            for row in &tl.rows {
                for it in &row.items {
                    let mut it = it.clone();
                    it.translate(r.x, y);
                    pg.items.push(it);
                }
                y += row.height;
            }
            pg.float_tables.push(Path::top(block));
        }
        // Its notes go to the foot of the page it is drawn on, in row order.
        for row in &tl.rows {
            table_notes(ctx, pb, &row.items);
        }
        // Placed on the page or margin, it may sit over text laid out before it: that text is
        // laid out again with the table's wrap area known from the page's start.
        let rewrap = enters_wrap_area && matches!(f.v_rel, Anchor::Page | Anchor::Margin);
        match table::float_wrap(ctx, t, area) {
            Some(wrap) => remember_floating_table(ctx, pb, block, wrap, rewrap),
            // Text runs over a frame that doesn't wrap it.
            None => pb.float_tables.push(area),
        }
        return;
    }
}

/// A floating table at `r` that may not overlap a square-wrapped body picture on the page (the
/// table's `w:tblOverlap` is "never", or the picture's `allowOverlap` is off), where the picture
/// starts at or before the table's left edge and its wrap area meets the table: as in Word (mode
/// 15), the table moves right to start at the picture's right edge (its box, without the
/// distance from text), staying at its height. One that would then run past its column stays
/// where it was (not measured).
fn beside_pictures(ctx: &Ctx, pb: &mut PageBuilder, r: Rect, overlap: bool) -> Rect {
    let col_right = pb.col_x() + pb.col_w();
    let Some(page) = pb.page() else { return r };
    // (box, wrap area) of each picture that keeps the table off.
    let pictures: Vec<(Rect, Rect)> = page
        .items
        .iter()
        .filter_map(|item| {
            let Placed::Object { rect, story: StoryRef::Body, path, off, wrap: Wrap::Square, .. } = item else { return None };
            if path.0.len() != 1 {
                return None;
            }
            let (_, _, float) = ctx.doc.para(StoryRef::Body, path).and_then(|p| p.object_at(*off)).and_then(floating)?;
            if overlap && !float.no_overlap {
                return None;
            }
            let pad = |v: f32| if v.is_finite() { v.clamp(0.0, 1584.0) } else { 0.0 };
            let (d, dt, db) = (pad(float.dist), pad(float.dist_top), pad(float.dist_bottom));
            Some((*rect, rect.inset(-d, -dt, -d, -db)))
        })
        .collect();
    let mut moved = r;
    for _ in 0..pictures.len().min(64) {
        let Some(right) = pictures
            .iter()
            .filter(|(b, area)| b.x <= moved.x + 0.5 && b.right() > moved.x + 0.01 && area.intersects(&moved))
            .map(|(b, _)| b.right())
            .reduce(f32::max)
        else {
            break;
        };
        moved.x = right;
    }
    if moved.right() > col_right + 0.5 { r } else { moved }
}

pub(crate) fn placed_intersects(item: &Placed, rect: &Rect) -> bool {
    match item {
        Placed::Lines { para, l0, l1, x, y, .. } => para.lines.get(*l0..*l1).is_some_and(|lines| {
            lines.iter().enumerate().any(|(offset, line)| {
                if para.label.is_some() && *l0 + offset == 0 {
                    return Rect::new(x + line.left, y + line.top, line.right - line.left, line.height).intersects(rect);
                }
                para.clusters.get(line.c0..line.c1).is_some_and(|clusters| {
                    clusters.iter().enumerate().any(|(index, cluster)| {
                        if !matches!(
                            cluster.kind,
                            crate::para::ClKind::Text | crate::para::ClKind::Space | crate::para::ClKind::Tab | crate::para::ClKind::Object(_)
                        ) {
                            return false;
                        }
                        let ci = line.c0 + index;
                        let Some(left) = line.cl_left(ci) else { return false };
                        let Some(right) = line.cl_right(ci) else { return false };
                        Rect::new(x + left, y + line.top, right - left, line.height).intersects(rect)
                    })
                })
            })
        }),
        Placed::Fill { rect: bounds, .. }
        | Placed::Image { rect: bounds, .. }
        | Placed::Shape { rect: bounds, .. }
        | Placed::Graphic { rect: bounds, .. }
        | Placed::Cell { rect: bounds, .. }
        | Placed::Object { rect: bounds, .. }
        | Placed::Clip { rect: bounds, .. } => bounds.intersects(rect),
        Placed::Rule { x0, y0, x1, y1, .. } => Rect::new(x0.min(*x1), y0.min(*y1), (x1 - x0).abs(), (y1 - y0).abs()).intersects(rect),
    }
}

/// The area a floating table's `x` is measured in: its start and width on the page, as laid out
/// before an even page is mirrored (see [`float_rect`]).
fn float_table_h_area(pb: &PageBuilder, f: &TableFloat, ctx: &Ctx) -> (f32, f32) {
    let even = even_gutter_sect(ctx.even_gutter, pb.sect, pb.number);
    let frame = page_frame(pb, ctx.mirror).gutter_moved(even.as_ref());
    let (left, _, shift) = frame.sides();
    let (s, dx) = (frame.sect, frame.origin.0);
    match f.h_rel {
        Anchor::Page => (-shift - dx, s.page_w),
        Anchor::Margin => (left - shift - dx, s.text_width()),
        _ => (pb.col_x(), pb.col_w()),
    }
}

/// A floating table's left edge on the page (`legacy`: how far left of an offset its edge stands,
/// [`table::float_offset_shift`]).
fn float_table_x(pb: &PageBuilder, w: f32, f: &TableFloat, legacy: f32, ctx: &Ctx) -> f32 {
    let align = PageFrame::h_align(Some(&page_frame(pb, ctx.mirror)), f.h_align);
    let x = align_in(float_table_h_area(pb, f, ctx), f.x, w, align);
    if f.h_align.is_none() { x - legacy } else { x }
}

/// Move `pb.y` below the floating objects in the way of something spanning `x0..x1` that
/// starts there (a table in the text flow doesn't wrap around them), and below the page
/// header's wrap areas its first `height` would reach into ([`below_header`]).
fn below_floats(ctx: &mut Ctx, pb: &mut PageBuilder, x0: f32, x1: f32, height: f32) {
    pb.y = floats_clear_y(ctx, pb, pb.y, x0, x1, height);
}

/// Where [`below_floats`] moves a table starting at `y` to, without moving the page's cursor.
fn floats_clear_y(ctx: &mut Ctx, pb: &PageBuilder, mut y: f32, x0: f32, x1: f32, height: f32) -> f32 {
    let body = body_wraps(ctx, pb);
    let header = header_frame_wraps(ctx, pb);
    for _ in 0..8 {
        let next = below_header(&header, below(&body, y, x0, x1), x0, x1, height);
        if next <= y {
            break;
        }
        y = next;
    }
    y
}

/// Move `pb.y` below the page header's wrap areas in the way of a table row of `height` spanning
/// `x0..x1` that starts there. Only the header's objects: a body float beside the table, or one
/// the table started below, doesn't move its later rows.
fn below_header_wraps(ctx: &mut Ctx, pb: &mut PageBuilder, x0: f32, x1: f32, height: f32) {
    let header = header_frame_wraps(ctx, pb);
    if !header.is_empty() {
        pb.y = below_header(&header, pb.y, x0, x1, height);
    }
}

/// `y`, moved below the wrap areas in `excl` in the way of something spanning `x0..x1` that
/// starts there.
pub(crate) fn below(excl: &[WrapArea], mut y: f32, x0: f32, x1: f32) -> f32 {
    for _ in 0..64 {
        let in_the_way = excl.iter().filter(|(r, ..)| r.y <= y + 0.01 && r.bottom() > y && r.x < x1 && r.right() > x0);
        let Some(bottom) = in_the_way.map(|(r, ..)| r.bottom()).reduce(f32::max) else { break };
        y = bottom;
    }
    y
}

/// `y`, moved below the header wrap areas in `excl` that a row of `height` spanning `x0..x1`
/// starting there would overlap; a top-and-bottom area spans the whole width.
fn below_header(excl: &[WrapArea], mut y: f32, x0: f32, x1: f32, height: f32) -> f32 {
    for _ in 0..64 {
        let in_the_way =
            excl.iter().filter(|(r, top_bottom, ..)| r.y < y + height.max(0.01) && r.bottom() > y && (*top_bottom || (r.x < x1 && r.right() > x0)));
        let Some(bottom) = in_the_way.map(|(r, ..)| r.bottom()).reduce(f32::max) else { break };
        y = bottom;
    }
    y
}

#[cfg(test)]
#[path = "tests/keep_next_table_chain_more.rs"]
mod keep_next_table_chain_more;
#[cfg(test)]
#[path = "tests/kept_row_not_split_more.rs"]
mod kept_row_not_split_more;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Document, Paragraph};
    use std::cell::Cell;
    use wordcraft_doc::Table;
    use wordcraft_doc::props::{Border, BorderStyle, Borders, VAlign, VMerge};

    thread_local! {
        /// Lay the whole table out in the look aheads (`layout_ahead_kept`), as before #8684.
        pub(super) static WHOLE_LOOK_AHEAD: Cell<bool> = const { Cell::new(false) };
    }

    /// `f` with the look aheads laying out the whole table.
    fn whole<T>(f: impl FnOnce() -> T) -> T {
        WHOLE_LOOK_AHEAD.set(true);
        let out = f();
        WHOLE_LOOK_AHEAD.set(false);
        out
    }

    fn make_long_table(rows: usize, headers: usize, fixed: bool) -> Table {
        let mut t = Table::new(rows, 1, 468.0);
        t.props.fixed = fixed;
        let b = Some(Border { style: BorderStyle::Single, width: 1.0, color: None, space: 0.0 });
        t.props.borders = Some(Borders { top: b, bottom: b, left: b, right: b, between: b, inside_v: b });
        for (ri, row) in t.rows.iter_mut().enumerate() {
            row.props.header = ri < headers;
            let text = if ri < headers { format!("Header {ri}") } else { format!("Row {ri} {}", "word ".repeat(30)) };
            row.cells[0].blocks = vec![wordcraft_doc::para_block(Paragraph::with_text(&text, Default::default()))];
        }
        t
    }

    fn doc_with(t: Table, compat: u32) -> Document {
        let mut doc = Document::new();
        doc.settings.compat_mode = compat;
        doc.body = vec![wordcraft_doc::para_block(Paragraph::with_text("Heading", Default::default())), Arc::new(wordcraft_doc::Block::Table(t))];
        doc
    }

    fn table_of(doc: &Document) -> &Table {
        match doc.body.get(1).map(|b| &**b) {
            Some(wordcraft_doc::Block::Table(t)) => t,
            _ => panic!("no table"),
        }
    }

    /// The room a paragraph kept with the table needs, and whether the table can start below a
    /// paragraph ending 600 pt down the first page.
    fn kept_needs(doc: &Document) -> (Option<f32>, Option<bool>) {
        let t = table_of(doc);
        let mut got = (None, None);
        crate::pass::with_flow_page(doc, |ctx, pb| {
            let counters = ctx.counters.clone();
            got = (kept_rows_room(ctx, t, 1, 468.0, 648.0, &counters), kept_table_can_start(ctx, pb, t, 1, pb.top + 600.0, pb.top));
        });
        got
    }

    /// The look ahead for a paragraph kept with a table lays out only the rows it inspects
    /// instead of every row of a long table (#8304), with the same room as the whole table's.
    #[test]
    fn kept_rows_room_lays_out_only_needed_rows_upstream() {
        crate::test_fonts();
        for fixed in [true, false] {
            let doc = doc_with(make_long_table(200, 1, fixed), wordcraft_doc::COMPAT_MODE_CURRENT);
            let t = table_of(&doc);
            let (mut need, mut cached_paras) = (None, 0);
            crate::pass::with_flow_page(&doc, |ctx, _| {
                let counters = ctx.counters.clone();
                need = kept_rows_room(ctx, t, 1, 468.0, 648.0, &counters);
                cached_paras = ctx.cache.paras.len();
            });
            assert_eq!(cached_paras, 2, "fixed={fixed}: expected only header + first body row laid out, cached {cached_paras} paras");
            // The row layouts this look ahead skips: the work counter sees none of them here
            // (it counts only the walks over every row, which column widths still take).
            let (mut full, mut full_paras) = (None, 0);
            whole(|| {
                crate::pass::with_flow_page(&doc, |ctx, _| {
                    let counters = ctx.counters.clone();
                    full = kept_rows_room(ctx, t, 1, 468.0, 648.0, &counters);
                    full_paras = ctx.cache.paras.len();
                })
            });
            assert!(need.is_some(), "fixed={fixed}");
            assert_eq!(need, full, "fixed={fixed}");
            assert!(cached_paras * 5 < full_paras, "fixed={fixed}: prefix look-ahead laid out {cached_paras} paras vs full {full_paras}");
        }
    }

    /// The look ahead over the first rows matches the whole table's across header counts,
    /// compatibility modes, vertical merges running past the first body row and chains of rows
    /// kept with the next.
    #[test]
    fn kept_table_look_ahead_matches_full_layout_on_edge_cases_upstream() {
        crate::test_fonts();
        let keep = |t: &mut Table, rows: std::ops::Range<usize>| {
            for ri in rows {
                if let Some(wordcraft_doc::Block::Para(p)) = t.rows[ri].cells[0].blocks.first_mut().map(Arc::make_mut) {
                    p.props.keep_next = Some(true);
                }
            }
        };
        let cases: Vec<(u32, Table)> = vec![
            (wordcraft_doc::COMPAT_MODE_CURRENT, make_long_table(0, 0, true)),
            (wordcraft_doc::COMPAT_MODE_CURRENT, make_long_table(2, 2, true)),
            (wordcraft_doc::COMPAT_MODE_CURRENT, make_long_table(6, 0, false)),
            (wordcraft_doc::COMPAT_MODE_CURRENT, make_long_table(6, 2, false)),
            (wordcraft_doc::LEGACY_COMPAT_MODE, make_long_table(6, 2, true)),
            (wordcraft_doc::LEGACY_COMPAT_MODE, make_long_table(6, 0, true)),
            {
                // Tall vertical merge starting in a header row and ending past the first body row.
                let mut t = make_long_table(5, 1, true);
                t.rows[0].cells[0].props.vmerge = VMerge::Restart;
                t.rows[0].cells[0].blocks = vec![wordcraft_doc::para_block(Paragraph::with_text(&"line\n".repeat(12), Default::default()))];
                t.rows[1].cells[0].props.vmerge = VMerge::Continue;
                t.rows[2].cells[0].props.vmerge = VMerge::Continue;
                (wordcraft_doc::COMPAT_MODE_CURRENT, t)
            },
            {
                // First body row starts a bottom-aligned vertical merge across later rows.
                let mut t = make_long_table(5, 1, true);
                t.rows[1].cells[0].props.vmerge = VMerge::Restart;
                t.rows[1].cells[0].props.valign = Some(VAlign::Bottom);
                t.rows[1].cells[0].blocks = vec![wordcraft_doc::para_block(Paragraph::with_text(&"word ".repeat(50), Default::default()))];
                t.rows[2].cells[0].props.vmerge = VMerge::Continue;
                t.rows[3].cells[0].props.vmerge = VMerge::Continue;
                (wordcraft_doc::COMPAT_MODE_CURRENT, t)
            },
            {
                // Rows kept with the next past the first rows laid out.
                let mut t = make_long_table(40, 1, true);
                keep(&mut t, 1..9);
                (wordcraft_doc::COMPAT_MODE_CURRENT, t)
            },
            {
                // Every row kept with the next: the chain runs to the table's last row.
                let mut t = make_long_table(12, 0, true);
                keep(&mut t, 0..12);
                (wordcraft_doc::COMPAT_MODE_CURRENT, t)
            },
        ];
        for (i, (compat, t)) in cases.into_iter().enumerate() {
            let doc = doc_with(t, compat);
            let got = kept_needs(&doc);
            let want = whole(|| kept_needs(&doc));
            assert_eq!(got, want, "case {i}");
        }
    }
}
