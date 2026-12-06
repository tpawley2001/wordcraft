use super::ctx::{Ctx, page_anchored};
use super::floats::{
    AnchoredFloat, ObjFrame, ObjectPlacement, WrapArea, align_in, float_rect, floating, frame_wrap_area, from_page_in_cell, left_out_objects,
    line_drops, place_objects, placed_width, rel_exclusions, settle_line_drops, wrap_area,
};
use super::page::{PageFrame, margin_y};
use super::placed::Placed;
use super::table_flow::below;
use super::{
    Anchor, Arc, Block, Blocks, Border, Document, Float, FloatAlign, HashMap, ParaLayout, Paragraph, Path, Rect, StoryRef, TableFloat, TextDirection,
    Wrap, display, para, table,
};
use wordcraft_doc::props::{BorderLine, BorderShade, BorderStyle};

/// Cell identity is independent of optional table-style formatting.
pub(crate) enum BoxContext<'a> {
    Other,
    /// A note separator reserves its content, but not its last paragraph's after-space.
    FootnoteSeparator,
    /// Outer cell edges relative to its text origin (not including wrap distances).
    Cell {
        text: Option<&'a para::CellText>,
        left: f32,
        right: f32,
        /// False for a turned text frame: its x axis becomes page y after rotation.
        clamp: bool,
        /// The cell is set to Fit text: its own paragraphs are fitted to its width.
        fit: bool,
        /// The width of the line at the cell's left edge (0 without one).
        left_line: f32,
    },
}

/// The styles of the paragraphs just before and just after a box's own in document order.
/// Word's contextual spacing looks across cell edges: a cell's first paragraph is beside the
/// last one of the cell before it, and its last paragraph beside the first one of the cell after
/// it (`beside_cell` in `table.rs`).
#[derive(Clone, Copy, Default)]
pub(crate) struct Around<'a> {
    pub(crate) before: Option<&'a str>,
    pub(crate) after: Option<&'a str>,
}

pub(crate) struct BoxInput<'a> {
    pub(crate) story: StoryRef,
    pub(crate) blocks: &'a Blocks,
    pub(crate) prefix: &'a [u32],
    pub(crate) width: f32,
    pub(crate) context: BoxContext<'a>,
    pub(crate) depth: usize,
    pub(crate) frame: Option<PageFrame<'a>>,
    pub(crate) around: Around<'a>,
}

impl<'a> BoxInput<'a> {
    pub(crate) fn other(story: StoryRef, blocks: &'a Blocks, width: f32, depth: usize, frame: Option<PageFrame<'a>>) -> Self {
        Self { story, blocks, prefix: &[], width, context: BoxContext::Other, depth, frame, around: Around::default() }
    }

    pub(crate) fn cell(story: StoryRef, blocks: &'a Blocks, prefix: &'a [u32], width: f32, cell: Option<&'a para::CellText>, depth: usize) -> Self {
        Self {
            story,
            blocks,
            prefix,
            width,
            context: BoxContext::Cell { text: cell, left: 0.0, right: width, clamp: false, fit: false, left_line: 0.0 },
            depth,
            frame: None,
            around: Around::default(),
        }
    }
}

struct ParagraphSpacing<'a> {
    index: usize,
    /// Whether automatic spacing drops between the previous paragraph and this one, both list
    /// items (`Ctx::list_items_join`).
    list_items_join: bool,
    style: &'a str,
    contextual: bool,
    before_auto: bool,
    space_before: f32,
    allow_same_style_space: bool,
    previous_style: Option<&'a (String, bool)>,
    previous_after_auto: bool,
    previous_after: &'a mut f32,
    y: &'a mut f32,
    sum_paragraph_spacing: bool,
}

struct TableBlockContext<'ctx, 'state, 'doc> {
    ctx: &'ctx mut Ctx<'doc>,
    story: StoryRef,
    table: &'state wordcraft_doc::Table,
    path: &'state [u32],
    width: f32,
    frame: Option<PageFrame<'state>>,
    in_cell: bool,
    /// The left edge of the cell the table is in, from the cell's text, and the width of the
    /// line there (see [`BoxContext::Cell`]).
    cell_left: Option<(f32, f32)>,
    depth: usize,
    y: &'state mut f32,
    items: &'state mut Vec<Placed>,
    exclusions: &'state mut Vec<WrapArea>,
    float_tables: &'state mut Vec<Rect>,
    table_areas: &'state mut Vec<Rect>,
    page_table_wraps: &'state mut Vec<WrapArea>,
    previous_after: &'state mut f32,
    previous_style: &'state mut Option<(String, bool)>,
}

fn paragraph_spacing(input: ParagraphSpacing<'_>) -> (bool, f32) {
    let ParagraphSpacing {
        index,
        list_items_join,
        style,
        contextual,
        before_auto,
        space_before,
        allow_same_style_space,
        previous_style,
        previous_after_auto,
        previous_after,
        y,
        sum_paragraph_spacing,
    } = input;
    let contextual = contextual && !allow_same_style_space;
    let mut before = space_before;
    if let Some((previous, previous_contextual)) = previous_style
        && previous == style
        && !allow_same_style_space
    {
        if *previous_contextual {
            *y -= *previous_after;
            before = (before - *previous_after).max(0.0);
            *previous_after = 0.0;
        }
        if contextual {
            before = 0.0;
        }
    }
    if index > 0 && list_items_join {
        if previous_after_auto {
            *y -= *previous_after;
            *previous_after = 0.0;
        }
        if before_auto {
            before = 0.0;
        }
    }
    if before_auto && index == 0 {
        before = 0.0;
    } else if index > 0 && before > 0.0 && *previous_after > 0.0 && !sum_paragraph_spacing {
        before = (before - *previous_after).max(0.0);
    }
    (contextual, before)
}

fn layout_table_block(input: TableBlockContext<'_, '_, '_>) -> bool {
    let TableBlockContext {
        ctx,
        story,
        table: t,
        path,
        width,
        frame,
        in_cell,
        cell_left,
        depth,
        y,
        items,
        exclusions,
        float_tables,
        table_areas,
        page_table_wraps,
        previous_after,
        previous_style,
    } = input;
    // Deeper than that is not laid out; a table whose rows are all hidden tracked deletions
    // takes no room.
    if depth > 8 || table::hides_whole(ctx, t) {
        return false;
    }
    // Page tables do not contribute to the footer text's intrinsic height.
    if frame.is_none()
        && !in_cell
        && matches!(story, StoryRef::Part(id) if ctx.doc.parts.get(&id).is_some_and(|p| p.kind == wordcraft_doc::PartKind::Footer))
        && table::float(ctx, t).is_some_and(|f| f.v_rel == Anchor::Page)
    {
        return false;
    }
    let table_float = table::float(ctx, t);
    let above = previous_style.as_ref().filter(|_| table_float.is_none());
    // The paragraph above is beside the table's first one: with contextual spacing its space
    // after goes before a paragraph of its own style, as between two paragraphs.
    if let Some((style, true)) = above
        && table::first_style(ctx.doc, t) == Some(style.as_str())
    {
        *y -= *previous_after;
    }
    let layout = table::layout_table(ctx, story, t, path, width, depth + 1, (in_cell, above.map(|(style, _)| style.as_str())));
    let (tx, ty) = match table_float {
        Some(float) => {
            // Unverified in Word: a floating table nested in a cell still moves out by its margin, unlike
            // an inline one (`table_frame`); left alone until a document shows otherwise.
            let place = FloatPlace { shift: table::float_offset_shift(ctx, t), modern: ctx.doc.settings.compat_mode >= 15 };
            let in_footer = matches!(story, StoryRef::Part(id) if ctx.doc.parts.get(&id).is_some_and(|p| p.kind == wordcraft_doc::PartKind::Footer));
            let (rect, area) = box_float_table_rect(frame, width, *y, &layout, &float, (place, in_footer), float_tables);
            let wrap = table::float_wrap(ctx, t, area);
            exclusions.extend(wrap.clone());
            float_tables.push(area);
            table_areas.push(area);
            if float.v_rel == Anchor::Page {
                page_table_wraps.extend(wrap);
            }
            (rect.x, rect.y)
        }
        None => {
            let x = nested_x_in_text_box(ctx, story, t, cell_left, layout.x);
            (x, below(exclusions, *y, x, x + layout.width))
        }
    };
    let mut row_y = ty;
    for row in &layout.rows {
        for item in &row.items {
            let mut item = item.clone();
            item.translate(tx, row_y);
            items.push(item);
        }
        row_y += row.height;
    }
    if table_float.is_none() {
        *y = row_y;
        *previous_after = 0.0;
        // The mark ending the table's last row is the paragraph above what follows.
        *previous_style = Some((table::ROW_END_STYLE.into(), false));
    }
    true
}

/// The floating objects of a header whose place on the page doesn't depend on their paragraph's
/// (set down from the page or from its top or bottom margin's area, and across from anything
/// but a character): their wrap areas go into `excl` before any text is laid out, and their
/// paragraph and object indexes are returned. Word wraps a header's text around such an object
/// wherever its anchor is: the paragraphs before the anchor's go round it or below it too
/// (measured in Word for Windows; the body does it with `EarlyFloats`). Only a header's own
/// paragraphs: a footer is measured without its place on the page, and a cell's objects are
/// placed by the cell. Not an object set down from the margin (`Anchor::Margin`): the header is
/// measured from the section's top margin and drawn from where the body starts below it, so
/// its place is not the same in both. Nor one in a text frame's paragraph, which is laid out
/// apart and draws no objects.
fn early_floats(
    ctx: &mut Ctx,
    story: StoryRef,
    blocks: &Blocks,
    (frame, width): (Option<PageFrame>, f32),
    excl: &mut Vec<WrapArea>,
) -> std::collections::HashSet<(usize, usize)> {
    let mut early = std::collections::HashSet::new();
    let header = matches!(story, StoryRef::Part(id) if ctx.doc.parts.get(&id).is_some_and(|p| p.kind == wordcraft_doc::PartKind::Header));
    let Some(frame) = frame.filter(|_| header) else { return early };
    let legacy = is_legacy_header(ctx, story);
    for (i, b) in blocks.iter().enumerate() {
        let Block::Para(p) = &**b else { continue };
        if p.objects.is_empty() || ctx.doc.styles.resolve_para(&p.props).frame.is_some() {
            continue;
        }
        let left_out = left_out_objects(ctx.doc, p, None, ctx.opts.show_hidden, ctx.hide_deleted);
        for (oi, o) in p.objects.iter().enumerate() {
            let Some((w, h, float)) = floating(o) else { continue };
            let on_page =
                matches!(float.v_rel, Anchor::Page | Anchor::TopMargin | Anchor::BottomMargin | Anchor::InsideMargin | Anchor::OutsideMargin)
                    && float.h_rel != Anchor::Character;
            if !on_page || (legacy && keeps_legacy_header_text(ctx, float.wrap)) || left_out(oi) {
                continue;
            }
            let w = placed_width(ctx, o, w);
            let h = ctx.float_height(o, w, h);
            let r = float_rect(Some(frame), (0.0, width), 0.0, w, h, float);
            let outline = ctx.wrap_outline(o);
            if let Some(area) = wrap_area(r, float, outline.as_deref().map(Vec::as_slice)) {
                excl.push(area);
                early.insert((i, oi));
            }
        }
    }
    early
}

/// Where a table in a cell starts, `x` being where its own layout puts it from the cell's text.
/// In a text box, from Word 2013's layout on, Word measures such a table's indent from the
/// cell's edge and not from its text: the table's edge sits the indent (never less than
/// nothing) and half of each of the two lines, the cell's and its own, after the cell's edge.
/// Measured in Word for Windows with cell margins of 0, 5.4 and 10 pt, lines of 0, 0.5 and
/// 3 pt and tables three deep; in the body the same tables keep to the cell's text. Centred,
/// end-aligned and right-to-left tables were not measured and keep their place.
fn nested_x_in_text_box(ctx: &Ctx, story: StoryRef, t: &wordcraft_doc::Table, cell_left: Option<(f32, f32)>, x: f32) -> f32 {
    let Some((edge, line)) = cell_left else { return x };
    let in_text_box = matches!(story, StoryRef::Part(id) if ctx.doc.parts.get(&id).is_some_and(|p| p.kind == wordcraft_doc::PartKind::TextBox));
    let start_aligned =
        !t.props.bidi_visual && !matches!(t.props.align, Some(wordcraft_doc::props::Align::Center | wordcraft_doc::props::Align::Right));
    if !in_text_box || !start_aligned || ctx.doc.settings.compat_mode < wordcraft_doc::COMPAT_MODE_CURRENT {
        return x;
    }
    let indent = t.props.indent.filter(|i| i.is_finite()).unwrap_or(0.0);
    edge + line / 2.0 + indent.max(0.0) + (x - indent)
}

/// Whether `story` is a header in a document of Word 2010's layout or older (compatibility mode
/// below 15), whose text keeps its place beside the header's own floating objects (#6805).
pub(crate) fn is_legacy_header(ctx: &Ctx, story: StoryRef) -> bool {
    ctx.doc.settings.compat_mode < wordcraft_doc::COMPAT_MODE_CURRENT
        && matches!(story, StoryRef::Part(id) if ctx.doc.parts.get(&id).is_some_and(|p| p.kind == wordcraft_doc::PartKind::Header))
}

/// Whether such a header keeps its text in place beside an object wrapped `wrap` (#6805): square
/// and top and bottom wrapping, and tight and through in mode 14, the legacy mode measured for them.
fn keeps_legacy_header_text(ctx: &Ctx, wrap: Wrap) -> bool {
    matches!(wrap, Wrap::TopAndBottom | Wrap::Square) || (ctx.doc.settings.compat_mode == 14 && matches!(wrap, Wrap::Tight | Wrap::Through))
}

/// Where a top and bottom object at `r` starts and ends for such a header.
/// The distance below it counts (Word: 14.4 pt more for 14.4 pt); the one above neither moves it
/// nor makes the header taller.
fn legacy_reach_of(float: &wordcraft_doc::para::Float, r: Rect) -> Option<(f32, f32)> {
    let below = if float.dist_bottom.is_finite() { float.dist_bottom.clamp(0.0, 1584.0) } else { 0.0 };
    let bounds = float.spin().bounds(r);
    (float.wrap == Wrap::TopAndBottom).then_some((bounds.y, bounds.bottom() + below))
}

/// The bottom of the lowest top and bottom object (`reach`) that starts above `text_bottom`, the
/// end of the header's text with the space after its last paragraph (Word counts an object
/// starting in it). Word also counts one starting a little further down (about 25 pt below one
/// line of text), not modelled here. Zero when there is none.
fn legacy_header_reach(text_bottom: f32, reach: &[(f32, f32)]) -> f32 {
    reach.iter().filter(|(top, _)| *top < text_bottom).map(|(_, bottom)| *bottom).fold(0.0, f32::max)
}

/// Lay out a block list into a free-standing box of `width` (no page breaks): table cells,
/// headers, footers, notes, text boxes. Returns items relative to (0, 0) and the height. `frame`
/// says where the box sits on its page, for floating objects positioned relative to the page or
/// its margins; without it (cells, notes, text boxes) they're positioned in the box.
pub(crate) fn layout_box(ctx: &mut Ctx, input: BoxInput<'_>) -> BoxLayout {
    // A header, footer, note or text box counts its lists in its own story, from where its story
    // has got to before it (the same numbers each time it is laid out); the story around this box
    // gets its counters back when it's done. A table cell keeps counting in its own story.
    let outer = match (input.story, &input.context) {
        (StoryRef::Part(id), BoxContext::Other | BoxContext::FootnoteSeparator) if input.prefix.is_empty() => {
            ctx.part_starts.get(&id).map(|start| std::mem::replace(&mut ctx.counters, start.clone()))
        }
        _ => None,
    };
    let laid = layout_box_in(ctx, input);
    if let Some(c) = outer {
        ctx.counters = c;
    }
    laid
}

fn layout_box_in(ctx: &mut Ctx, input: BoxInput<'_>) -> BoxLayout {
    let BoxInput { story, blocks, prefix, width, context, depth, frame, around } = input;
    // Deletions in balloons leave the body's text only: a header, note or text box keeps its own
    // inline (restored for the story around this box when it's done).
    let outer_hide = std::mem::replace(&mut ctx.hide_deleted, ctx.opts.hides_deleted(story));
    // A turned cell's text (boxes and cells inside it lay out their own text upright).
    let turned = ctx.turned_cell.take();
    let empty_cell = para::CellText::default();
    let separator = matches!(&context, BoxContext::FootnoteSeparator);
    let (in_cell, table, cell_edges, fit, cell_line) = match context {
        BoxContext::Other | BoxContext::FootnoteSeparator => (false, None, None, false, 0.0),
        BoxContext::Cell { text, left, right, clamp, fit, left_line } => {
            (true, Some(text.unwrap_or(&empty_cell)), clamp.then_some((left, right)), fit, left_line)
        }
    };
    let outer_fit = std::mem::replace(&mut ctx.fit_cell, fit);
    // ECMA-376 §17.15.3.1: a table cell's own lines take the grid's line pitch only with
    // `adjustLineHeightInTable`. A text box or note in the cell is laid out on the section's grid.
    let outer_cell_grid = std::mem::replace(&mut ctx.cell_grid_off, in_cell && !ctx.doc.settings.adjust_line_height_in_table);
    // Word 16.113.3: the override applies in modes 11/12/14, but not mode 15.
    let allow_same_style_space =
        in_cell && ctx.doc.settings.allow_space_of_same_style_in_table && matches!(ctx.doc.settings.compat_mode, 11 | 12 | 14);
    let mut items = Vec::new();
    // Pictures behind the text go first; `behind` counts them.
    let mut behind = 0;
    // Wrap areas of the box's floating objects.
    let mut excl: Vec<WrapArea> = Vec::new();
    // Areas of the box's floating tables, which other floating tables may have to avoid.
    let mut float_tables: Vec<Rect> = Vec::new();
    // Deepest a floating picture or shape that takes part in the text flow reaches, so the box
    // (a table cell especially) grows to hold it instead of letting it hang past the box's own
    // bottom edge (#3108). Behind-text and in-front-of-text objects don't: a page-anchored logo or
    // watermark behind a cell's text must not stretch its row (see `align_h` in table.rs).
    let mut float_objects_bottom = 0.0f32;
    // A header in a document of Word 2010's layout or older (compatibility mode below 15): its
    // text keeps its place beside its own objects, which wrap nothing, and only a top and bottom
    // object reaching down from the text makes the header taller (#6805). Not in a table cell.
    let legacy_header = !in_cell && is_legacy_header(ctx, story);
    // A body cell before Word 2013 layout: its floats may be placed from the page.
    let page_cells = in_cell && story == StoryRef::Body && ctx.doc.settings.compat_mode < 15;
    // Top and bottom objects of such a header: where each starts and ends.
    let mut legacy_reach: Vec<(f32, f32)> = Vec::new();
    let mut table_areas = Vec::new();
    let mut page_table_wraps = Vec::new();
    // Wrap areas of a header's or footer's own text frames, for the body.
    let mut frame_wraps = Vec::new();
    let mut y = 0.0f32;
    let mut prev_after = 0.0f32;
    // The after-space a footnote separator's final paragraph added (trimmed from its height).
    let mut trailing_after = 0.0f32;
    let mut prev_after_auto = false;
    let mut prev_list: Option<u32> = None;
    let mut prev_style: Option<(String, bool)> = around.before.map(|style| (style.into(), false));
    let mut last_top = 0.0f32;
    // Word has no frames in a text box: a framed paragraph there (its style's frame, usually)
    // runs with the box's text (#2357). In a table standing in a frame, the frame places the
    // table and its cells' paragraphs run with their text.
    let frames = !ctx.in_framed_table
        && !matches!(story, StoryRef::Part(id) if ctx.doc.parts.get(&id).is_some_and(|p| p.kind == wordcraft_doc::PartKind::TextBox));
    // Nor in a table cell for a frame placed against the page or the margin: Word keeps its text
    // in the cell (from storytold/wordcraft#6523).
    let cell_frame = |fr: &wordcraft_doc::props::TextFrame| !in_cell || fr.v_anchor == "text";
    // Word, before Word 2013 (compatibility mode below 15): a Top and Bottom object anchored in a
    // header or footer doesn't move that header's or footer's own lines of text (they run as if it
    // were in front of the text); it still counts for where the body starts. From mode 15 the
    // header's or footer's text wraps it as body text does (`text_over` below). From mode 15 a paragraph of only inline pictures goes below it (Word's
    // PDF: a header's inline logo under a Top and Bottom text box, `tests::header_extent`). Its table
    // cells, like the body, keep text above and below it.
    let hf_over = !in_cell
        && matches!(story, StoryRef::Part(id) if ctx.doc.parts.get(&id).is_some_and(|p| matches!(p.kind, wordcraft_doc::PartKind::Header | wordcraft_doc::PartKind::Footer)));
    // The bottom of the last paragraph's lines.
    let mut prev_end = 0.0f32;
    let early = early_floats(ctx, story, blocks, (frame, width), &mut excl);
    // The last paragraph of the text frame placed last: the ones up to it are in that frame.
    let mut frame_end = 0;
    for (i, b) in blocks.iter().enumerate() {
        if i < frame_end {
            continue;
        }
        last_top = y;
        let mut path = prefix.to_vec();
        path.push(i as u32);
        match &**b {
            Block::SubDocument(_) => {}
            Block::Para(p) => {
                let label = ctx.next_label(p);
                let list = (!crate::ctx::deleted_away(ctx.doc, ctx.hide_deleted, p)).then(|| ctx.list_num(p)).flatten();
                let end_mark = (in_cell && i + 1 == blocks.len()).then(|| cell_end_mark(ctx, p)).flatten();
                let laid = end_mark.as_ref().unwrap_or(p);
                // Laid out again below (in a frame, around floats): each time from the same
                // equation number, so its numbered equations count once.
                let eq_start = ctx.eq_count;
                let mut pl = ctx.para_labelled(laid, width, table, &[], 0.0, label.clone());
                // The paragraph a cell needs after a table (ECMA-376 Part 1 §17.4.66): when it is
                // the cell's last block, empty and right after an in-flow nested table, Word gives
                // it no room at all, whatever its mark, spacing or borders (measured in Word's
                // PDFs, `tests::nested_tail_paragraph`). It keeps a zero-height place at the
                // table's bottom edge for the caret.
                if push_collapsed(&mut items, (story, &path), (in_cell, blocks, i, p), &pl, y) {
                    continue;
                }
                // A text frame (a footer's page number in a frame, say) is placed apart, like a
                // floating object, and the text after it wraps around it; it takes no room in
                // the flow. Word before 2013 (compatibility mode below 15) lays a header's or
                // footer's own text out as if its frame were not there, drawn over it, whatever
                // the frame's wrap (measured in Word's PDF export). A header's frame is an
                // obstacle for the body text in every mode (`frame_wraps`). The paragraphs right
                // after it with the same frame share it, one under the other (ECMA-376
                // §17.3.1.11).
                if let Some(fr) = pl.rp.frame.clone().filter(|fr| frames && cell_frame(fr)) {
                    let (pfs, fw) = frame_run(ctx, (blocks, i), (p, end_mark.clone(), pl, label), &fr, (in_cell, width, table, eq_start));
                    frame_end = i + pfs.len();
                    let (tops, text_h) = frame_stack(ctx.doc.settings.sum_paragraph_spacing, pfs.iter().map(|(_, pf)| pf));
                    let h = match fr.h {
                        Some(h) if fr.h_exact => h,
                        Some(h) => h.max(text_h),
                        None => text_h,
                    };
                    let float = frame_float(&fr);
                    let r = float_rect(frame, (0.0, width), y, fw, h, &float);
                    for (k, ((q, pf), top)) in pfs.iter().zip(tops).enumerate() {
                        path.pop();
                        path.push((i + k) as u32);
                        let (q, top_y) = (*q, r.y + top);
                        push_para(&mut items, (story, &path), pf, (0, pf.lines.len()), (r.x, top_y), fw, Edges::own(pf, 0, pf.lines.len()));
                        // A cell's frame (one placed against the text): its pictures, shapes and
                        // text boxes are drawn where they would be without the frame, the ones
                        // placed from the paragraph from the paragraph's top in the frame.
                        if in_cell && !q.objects.is_empty() {
                            let at = (frame, width, table, y);
                            cell_frame_objects(ctx, (&mut items, &mut behind), (story, &path, depth), (q, pf, (r.x, top_y)), at);
                        }
                    }
                    let legacy = ctx.doc.settings.compat_mode < 15;
                    // The wider empty gap beside a frame was measured beside body frames (#2523);
                    // a header's or footer's own text goes in a narrower one, as beside an object
                    // (`tests::hf_frame_flow`).
                    let object_area = wrap_area(r, &float, None);
                    let own_area = if hf_over { object_area.clone() } else { frame_wrap_area(r, &float) };
                    frame_areas(r, (own_area, object_area), (hf_over, legacy), (&mut excl, &mut float_tables, &mut frame_wraps));
                    continue;
                }
                let style = table::known_style(ctx.doc, &pl.rp.style).to_string();
                let (ctxl, before) = paragraph_spacing(ParagraphSpacing {
                    index: i,
                    list_items_join: ctx.list_items_join(prev_list, list),
                    style: &style,
                    contextual: pl.rp.contextual_spacing,
                    before_auto: pl.rp.before_auto,
                    space_before: pl.rp.space_before,
                    allow_same_style_space,
                    previous_style: prev_style.as_ref(),
                    previous_after_auto: prev_after_auto,
                    previous_after: &mut prev_after,
                    y: &mut y,
                    sum_paragraph_spacing: ctx.doc.settings.sum_paragraph_spacing,
                });
                // Paragraph-relative floats start above the effective space before, as in the
                // body path. Keep text and wrap exclusions relative to the text's actual top.
                let para_top = y;
                let applied = if i == 0 { before } else { before.max(0.0) };
                y += applied;
                // Floating objects anchored here: place them, then wrap the text around them.
                // One left out of the layout (hidden, or deleted in the final text) takes no room.
                let mut floats = HashMap::new();
                // A header or footer cell's floats placed on the page: no room taken in the cell.
                let mut pinned = HashMap::new();
                // Before Word 2013 (compatibility mode below 15) only: the anchor paragraph keeps
                // its lines in place over a Top and Bottom object, whether they hold text, only an
                // inline picture (a letterhead logo beside its text box) or nothing (a letterhead
                // banner); from mode 15 a line the object's band would cover goes below it, as in
                // the body.
                let text_over = hf_over && ctx.doc.settings.compat_mode < 15;
                let left_out = left_out_objects(ctx.doc, p, table.map(|t| &t.chr), ctx.opts.show_hidden, ctx.hide_deleted);
                // Bordered paragraphs: room for their borders, those of a group joined in one box.
                let (above, below) = (
                    joined((ctx.doc, &ctx.styles), blocks, i, i.checked_sub(1), table),
                    joined((ctx.doc, &ctx.styles), blocks, i, Some(i + 1), table),
                );
                let excl_mark = excl.len();
                // Objects placed from a line after the first start at that line (#3978): placed
                // again once the lines are known, and the text laid out around them there, until
                // the lines stop moving them (`settle_line_drops`).
                let reach_mark = legacy_reach.len();
                let mut relaid = false;
                let mut place = |drops: &HashMap<usize, f32>| {
                    excl.truncate(excl_mark);
                    legacy_reach.truncate(reach_mark);
                    floats.clear();
                    pinned.clear();
                    for (oi, o) in p.objects.iter().enumerate() {
                        let Some((w, h, float)) = floating(o) else { continue };
                        if left_out(oi) {
                            continue;
                        }
                        let w = placed_width(ctx, o, w);
                        let h = ctx.float_height(o, w, h);
                        if let Some(pin) = ctx.pin.as_ref().filter(|pin| in_cell && pin.story == story && float.outside_cell && page_anchored(float))
                        {
                            let page = PageFrame {
                                sect: &pin.sect,
                                margin_area: pin.margin_area,
                                origin: (pin.origin_x, 0.0),
                                number: pin.number,
                                mirror: pin.mirror,
                            };
                            pinned.insert(oi, float_rect(Some(page), (0.0, width), para_top, w, h, float));
                            continue;
                        }
                        // Placed from the paragraph or its line: from the paragraph's top above its
                        // space before, or the top of the later line holding the anchor. Frameless
                        // page/margin fallbacks keep the text's top.
                        let float_y = match float.v_rel {
                            Anchor::Paragraph => para_top,
                            Anchor::Line => para_top + drops.get(&oi).copied().unwrap_or(0.0),
                            _ => y,
                        };
                        let mut r = float_rect(frame, (0.0, width), float_y, w, h, float);
                        // Before Word 2013 layout, a body cell's float with Layout in table cell
                        // off is placed on the page once the pages are known
                        // (`place_cell_floats_on_pages`): no room in the cell, nothing wrapped.
                        if from_page_in_cell(ctx, story, in_cell, float) {
                            floats.insert(oi, AnchoredFloat::new(r));
                            continue;
                        }
                        // Only move an offset-positioned float when its box crosses the outer
                        // cell edge. Cell text margins and wrap distances do not move the object.
                        if let Some((left, right)) = cell_edges
                            && !float.outside_cell
                            && float.h_align.is_none()
                            && float.wrap != Wrap::InFrontOfText
                        {
                            r.x = keep_in_cell(r.x, r.w, left, right);
                        }
                        if legacy_header && keeps_legacy_header_text(ctx, float.wrap) {
                            // These objects do not reflow the legacy header's own text in Word.
                            legacy_reach.extend(legacy_reach_of(float, r));
                        } else if early.contains(&(i, oi)) {
                            // One placed before the text (`early_floats`) is in the wrap areas already.
                        } else if !(text_over && float.wrap == Wrap::TopAndBottom) {
                            // In a turned cell the object stands upright while the text turns:
                            // text keeps clear of where it stands, in the text's own frame (its
                            // outline left aside).
                            match turned {
                                // Its distances from text are on the object's own sides, so
                                // they're added before the area turns into the text's frame.
                                Some(tc) => excl.extend(wrap_area(r, float, None).map(|mut a| {
                                    a.0 = tc.frame_rect(a.0);
                                    a
                                })),
                                None => {
                                    let outline = ctx.wrap_outline(o);
                                    excl.extend(wrap_area(r, float, outline.as_deref().map(Vec::as_slice)));
                                }
                            }
                        }
                        floats.insert(oi, AnchoredFloat::new(r));
                    }
                    let rel = rel_exclusions(&excl, 0.0, y, applied);
                    // Laid out again when there is anything to wrap around, or was before.
                    if !rel.is_empty() || relaid {
                        ctx.eq_count = eq_start;
                        pl = ctx.para_labelled(p, width, table, &rel, applied, label.clone());
                        relaid = true;
                    }
                    let room = Edges::grouped(&pl, above, false).top;
                    line_drops(p, &pl, y - para_top, room)
                };
                let first = place(&HashMap::new());
                settle_line_drops(first, place);
                let mut edges = Edges::grouped(&pl, above, below);
                let lead = pl.lines.first().map_or(0.0, |l| l.top.max(0.0)) + edges.top;
                if above {
                    edges.up = (y + lead - edges.top - prev_end).max(0.0);
                }
                prev_end = push_para(&mut items, (story, &path), &pl, (0, pl.lines.len()), (0.0, y + lead), width, edges);
                // Pictures, shapes and text boxes: drawn, their areas and text boxes' text.
                if !p.objects.is_empty() {
                    let at = ObjFrame {
                        page: frame,
                        col: (0.0, width),
                        para_y: para_top,
                        table_chr: table.map(|t| &t.chr),
                        pinned: Some(&pinned),
                        late: None,
                    };
                    let (back, front) = place_objects(
                        ctx,
                        &ObjectPlacement {
                            story,
                            path: &path,
                            p,
                            pl: &pl,
                            lines: (0, pl.lines.len()),
                            origin: (0.0, y + lead),
                            at: &at,
                            floats: &floats,
                            first_piece: true,
                            depth,
                        },
                    );
                    for placed in back.iter().chain(front.iter()) {
                        if let Placed::Object { rect, spin, wrap, off, .. } = placed
                            && !matches!(wrap, Wrap::Inline | Wrap::BehindText | Wrap::InFrontOfText)
                            && !(page_cells
                                && p.object_at(*off).and_then(floating).is_some_and(|(_, _, f)| from_page_in_cell(ctx, story, in_cell, f)))
                        {
                            float_objects_bottom = float_objects_bottom.max(spin.bounds(*rect).bottom());
                        }
                    }
                    let at = behind.min(items.len());
                    behind += back.len();
                    items.splice(at..at, back);
                    items.extend(front);
                }
                // Automatic space after: none after the last paragraph of a cell or box. Nor
                // contextual spacing after a cell's last paragraph when the paragraph after the
                // cell is in its style.
                let last = i + 1 == blocks.len();
                let after = space_after(&pl, last, ctxl && around.after == Some(style.as_str()));
                y += edges.top + pl.height + edges.bottom + after;
                trailing_after = if separator && last { after } else { 0.0 };
                prev_after = after;
                prev_after_auto = pl.rp.after_auto;
                prev_list = list;
                prev_style = Some((style, ctxl));
            }
            Block::Table(t) => {
                if !layout_table_block(TableBlockContext {
                    ctx,
                    story,
                    table: t,
                    path: &path,
                    width,
                    frame,
                    in_cell,
                    cell_left: cell_edges.map(|(left, _)| (left, cell_line)),
                    depth,
                    y: &mut y,
                    items: &mut items,
                    exclusions: &mut excl,
                    float_tables: &mut float_tables,
                    table_areas: &mut table_areas,
                    page_table_wraps: &mut page_table_wraps,
                    previous_after: &mut prev_after,
                    previous_style: &mut prev_style,
                }) {
                    continue;
                }
            }
        }
    }
    let legacy_reach = legacy_header_reach(y, &legacy_reach);
    y = y.max(legacy_reach);
    let floats_bottom = float_tables.iter().map(|r| r.bottom()).fold(float_objects_bottom, f32::max);
    ctx.hide_deleted = outer_hide;
    ctx.turned_cell = turned;
    ctx.cell_grid_off = outer_cell_grid;
    ctx.fit_cell = outer_fit;
    // A footnote separator's final paragraph doesn't reserve its after-space (Word for Mac
    // 16.114.3, 0/6/12 pt): neither the body nor the notes move. A trailing table makes the gap
    // before it internal, so only a final paragraph's is trimmed; floats and frames the untrimmed
    // height covered stay clear of the notes.
    let height = (y - trailing_after).max(floats_bottom.min(y));
    BoxLayout {
        items,
        height: height.max(0.0),
        floats_bottom,
        last_top: last_top.max(0.0),
        table_areas,
        page_table_wraps,
        frame_wraps,
        exclusions: excl,
        legacy_reach,
    }
}

/// A label as counted for a paragraph ([`Ctx::next_label`]).
type Label = Option<(String, super::Level)>;

/// The paragraphs of the text frame that block `i` of `blocks` starts (`first`: it, its cell
/// closing mark when it is laid out with one, its layout at the box's `width` and its label),
/// with the ones right after it that have the same frame `fr`, each laid out at the frame's
/// width, and that width. Each time from the same equation number (`eq_start`), so numbered
/// equations count once.
fn frame_run<'b>(
    ctx: &mut Ctx,
    (blocks, i): (&'b Blocks, usize),
    first: (&'b Paragraph, Option<Paragraph>, Arc<ParaLayout>, Label),
    fr: &wordcraft_doc::props::TextFrame,
    (in_cell, width, table, eq_start): (bool, f32, Option<&para::CellText>, u32),
) -> (Vec<(&'b Paragraph, Arc<ParaLayout>)>, f32) {
    let mut run = vec![first];
    for (j, b) in blocks.iter().enumerate().skip(i + 1) {
        let Block::Para(q) = &**b else { break };
        if ctx.doc.styles.resolve_para(&q.props).frame.as_ref() != Some(fr) {
            break;
        }
        let label = ctx.next_label(q);
        let end_mark = (in_cell && j + 1 == blocks.len()).then(|| cell_end_mark(ctx, q)).flatten();
        let ql = ctx.para_labelled(end_mark.as_ref().unwrap_or(q), width, table, &[], 0.0, label.clone());
        run.push((q, end_mark, ql, label));
    }
    let fw = fr.w.unwrap_or_else(|| run.iter().map(|(.., pl, _)| natural_width(pl)).fold(1.0, f32::max)).clamp(1.0, 1584.0);
    let relay = (fw - width).abs() > 0.01;
    if relay {
        ctx.eq_count = eq_start;
    }
    let pfs = run
        .into_iter()
        .map(|(q, end_mark, pl, label)| {
            let pf = if relay { ctx.para_labelled(end_mark.as_ref().unwrap_or(q), fw, table, &[], 0.0, label) } else { pl };
            (q, pf)
        })
        .collect();
    (pfs, fw)
}

/// The pictures, shapes and text boxes of paragraph `q` (laid out as `pf` at `origin`) in a cell's
/// text frame: drawn where they would be without the frame (`frame`, `width`, the cell's `table`
/// text and the flow's `y`), the ones placed from the paragraph from its top in the frame.
fn cell_frame_objects(
    ctx: &mut Ctx,
    (items, behind): (&mut Vec<Placed>, &mut usize),
    (story, path, depth): (StoryRef, &[u32], usize),
    (q, pf, origin): (&Paragraph, &Arc<ParaLayout>, (f32, f32)),
    (frame, width, table, y): (Option<PageFrame>, f32, Option<&para::CellText>, f32),
) {
    let top_y = origin.1;
    let left_out = left_out_objects(ctx.doc, q, table.map(|t| &t.chr), ctx.opts.show_hidden, ctx.hide_deleted);
    let mut floats = HashMap::new();
    for (oi, o) in q.objects.iter().enumerate() {
        let Some((w, h, float)) = floating(o).filter(|_| !left_out(oi)) else { continue };
        let w = placed_width(ctx, o, w);
        let h = ctx.float_height(o, w, h);
        let float_y = if matches!(float.v_rel, Anchor::Paragraph | Anchor::Line) { top_y } else { y };
        floats.insert(oi, AnchoredFloat::new(float_rect(frame, (0.0, width), float_y, w, h, float)));
    }
    let at = ObjFrame { page: frame, col: (0.0, width), para_y: top_y, table_chr: table.map(|t| &t.chr), pinned: None, late: None };
    let placement =
        ObjectPlacement { story, path, p: q, pl: pf, lines: (0, pf.lines.len()), origin, at: &at, floats: &floats, first_piece: true, depth };
    let (back, front) = place_objects(ctx, &placement);
    let at = (*behind).min(items.len());
    *behind += back.len();
    items.splice(at..at, back);
    items.extend(front);
}

/// Most text frames of one header handed to the body as obstacles (hostile files).
const MAX_FRAME_WRAPS: usize = 64;

/// Where text frame `r` with wrap area `area` keeps text clear: in a header or footer
/// (`hf`) it is handed to the body (`page`, at most [`MAX_FRAME_WRAPS`], finite only, as a
/// floating object's area `body_area`), and
/// below compatibility mode 15 (`legacy`) the header's or footer's own text runs past it (Word
/// lays that text out as if the frame were not there). Elsewhere the box's text wraps around it
/// (`own`) and other floating tables keep clear of it (`tables`).
fn frame_areas(
    r: Rect,
    (area, body_area): (Option<WrapArea>, Option<WrapArea>),
    (hf, legacy): (bool, bool),
    (own, tables, page): (&mut Vec<WrapArea>, &mut Vec<Rect>, &mut Vec<WrapArea>),
) {
    if hf && page.len() < MAX_FRAME_WRAPS {
        page.extend(body_area.filter(|(a, ..)| [a.x, a.y, a.w, a.h].iter().all(|v| v.is_finite())));
    }
    if !(hf && legacy) {
        own.extend(area);
        tables.push(r);
    }
}

/// The space after a paragraph laid out as `pl`: none after the last one of a box when it is
/// automatic, nor when contextual spacing drops it beside the paragraph after the box
/// (`contextual`: it has contextual spacing and that paragraph is in its style).
fn space_after(pl: &ParaLayout, last: bool, contextual: bool) -> f32 {
    if last && (pl.rp.after_auto || contextual) { 0.0 } else { pl.rp.space_after }
}

/// Whether paragraph `p`, block `i` of a cell's `blocks`, is the cell's empty closing paragraph
/// right after an in-flow nested table: Word gives it no room. Not after a floating table, nor
/// one that is not the cell's last block.
pub(crate) fn closes_nested_table(blocks: &Blocks, i: usize, p: &Paragraph) -> bool {
    i + 1 == blocks.len()
        && p.text.is_empty()
        && p.objects.is_empty()
        && i.checked_sub(1).and_then(|k| blocks.get(k)).is_some_and(|b| matches!(&**b, Block::Table(t) if t.props.float.is_none()))
}

/// When paragraph `p` (in a cell, block `i` of its `blocks`, laid out as `pl`) closes a nested table
/// (`closes_nested_table`, and no list label), place it at `y` taking no room: its lines are
/// flattened to zero height (so the caret and hit testing still find it), with no shading or
/// borders. Returns whether it did.
/// A table cell's last paragraph as laid out when its mark is a deletion the layout leaves out:
/// the same paragraph with its mark kept, as that mark ends the cell and cannot go. Word lays a
/// wholly deleted one out as an empty line in the mark's font, so the row keeps that line.
/// `None` when the mark stays anyway.
fn cell_end_mark(ctx: &Ctx, p: &Paragraph) -> Option<Paragraph> {
    use std::hash::{Hash, Hasher};
    if !ctx.hide_deleted.hides(ctx.doc, p.mark.del) {
        return None;
    }
    let mut q = p.clone();
    q.mark.del = None;
    // A layout revision of its own, apart from the document's (a counter) and the paragraph's
    // own: the cache keeps the two layouts apart.
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (3u8, p.rev).hash(&mut h);
    q.rev = h.finish() | (1 << 63);
    Some(q)
}

fn push_collapsed(
    items: &mut Vec<Placed>,
    (story, path): (StoryRef, &[u32]),
    (in_cell, blocks, i, p): (bool, &Blocks, usize, &Paragraph),
    pl: &Arc<ParaLayout>,
    y: f32,
) -> bool {
    if !in_cell || !closes_nested_table(blocks, i, p) || pl.label.is_some() {
        return false;
    }
    let mut pl = pl.clone();
    let flat = Arc::make_mut(&mut pl);
    for line in &mut flat.lines {
        line.top = 0.0;
        line.height = 0.0;
        line.baseline = 0.0;
        line.text_asc = 0.0;
        line.text_desc = 0.0;
    }
    flat.height = 0.0;
    let l1 = flat.lines.len();
    items.push(Placed::Lines { story, path: Path(path.to_vec()), para: pl, l0: 0, l1, x: 0.0, y, turn: TextDirection::Horizontal });
    true
}

/// The paragraphs of one text frame stacked one under the other: the top of each in the frame and
/// the height of their text (the space between two collapses to the larger one unless the
/// document adds them up).
pub(crate) fn frame_stack<'p>(sum_spacing: bool, pls: impl Iterator<Item = &'p Arc<ParaLayout>>) -> (Vec<f32>, f32) {
    let (mut y, mut prev_after) = (0.0f32, 0.0f32);
    let tops = pls
        .enumerate()
        .map(|(k, pl)| {
            y += if k == 0 || sum_spacing { pl.rp.space_before } else { (pl.rp.space_before - prev_after).max(0.0) };
            let top = y;
            y += pl.height + pl.rp.space_after;
            prev_after = pl.rp.space_after;
            top
        })
        .collect();
    (tops, y)
}

/// The width a text frame without one takes: its widest line, with the paragraph's indents.
pub(crate) fn natural_width(pl: &ParaLayout) -> f32 {
    let widest = (0..pl.lines.len())
        .filter_map(|li| {
            let l = pl.lines.get(li)?;
            Some((pl.x_of(li, l.stop)? - pl.x_of(li, l.start)?).abs())
        })
        .fold(0.0f32, f32::max);
    widest + pl.rp.indent_left.max(0.0) + pl.rp.indent_right.max(0.0)
}

/// A text frame's placement as a floating object's (`w:framePr` → anchors, alignment, wrap).
/// A table in a text frame floats where the frame says ([`table::text_frame`]).
pub(crate) fn frame_table_float(fr: &wordcraft_doc::props::TextFrame) -> TableFloat {
    let f = frame_float(fr);
    let (h, v) = (fr.h_space, fr.v_space);
    TableFloat { h_rel: f.h_rel, v_rel: f.v_rel, x: f.x, y: f.y, h_align: f.h_align, v_align: f.v_align, dist: [h, v, h, v], overlap: true }
}

pub(crate) fn frame_float(fr: &wordcraft_doc::props::TextFrame) -> Float {
    let anchor = |a: &str, text: Anchor| match a {
        "page" => Anchor::Page,
        "margin" => Anchor::Margin,
        _ => text,
    };
    let align = |a: Option<&str>| match a {
        Some("left" | "top") => Some(FloatAlign::Start),
        Some("center") => Some(FloatAlign::Center),
        Some("right" | "bottom") => Some(FloatAlign::End),
        Some("inside") => Some(FloatAlign::Inside),
        Some("outside") => Some(FloatAlign::Outside),
        _ => None,
    };
    Float {
        wrap: match fr.wrap.as_str() {
            "notBeside" => Wrap::TopAndBottom,
            "none" => Wrap::InFrontOfText,
            "tight" => Wrap::Tight,
            "through" => Wrap::Through,
            _ => Wrap::Square,
        },
        h_rel: anchor(&fr.h_anchor, Anchor::Column),
        v_rel: anchor(&fr.v_anchor, Anchor::Paragraph),
        x: fr.x,
        // Inline: at the paragraph's place, as a frame at 0 from its anchor is drawn.
        y: if fr.y_align.as_deref() == Some("inline") { 0.0 } else { fr.y },
        h_align: align(fr.x_align.as_deref()),
        v_align: align(fr.y_align.as_deref()),
        dist: fr.h_space,
        dist_top: fr.v_space,
        dist_bottom: fr.v_space,
        ..Default::default()
    }
}

/// A laid-out box: items relative to its top-left, the height of its text flow, where its
/// floating tables end (a table cell grows to hold them) and where its last block starts (the
/// height without it).
pub(crate) struct BoxLayout {
    pub(crate) exclusions: Vec<WrapArea>,
    pub(crate) items: Vec<Placed>,
    pub(crate) table_areas: Vec<Rect>,
    pub(crate) page_table_wraps: Vec<WrapArea>,
    /// A header's or footer's text frames' wrap areas (outside its table cells, at most
    /// [`MAX_FRAME_WRAPS`]), relative to the box: the body text wraps around a header's.
    pub(crate) frame_wraps: Vec<WrapArea>,
    pub(crate) height: f32,
    pub(crate) floats_bottom: f32,
    pub(crate) last_top: f32,
    /// A legacy header's (compatibility mode below 15) top and bottom objects: the bottom of the
    /// lowest one starting above the end of its text (`legacy_header_reach`), zero otherwise.
    pub(crate) legacy_reach: f32,
}

/// How a floating table placed by an offset stands from it.
#[derive(Clone, Copy)]
struct FloatPlace {
    /// How far left of the offset its edge stands ([`table::float_offset_shift`]).
    shift: f32,
    /// Word 2013 layout (compatibility mode 15).
    modern: bool,
}

/// Where floating table `tl` goes in a box `width` wide whose next paragraph starts at `y`, and
/// the area text keeps clear of. Positions relative to the page or its margins need the box's
/// `frame`; without one (a table cell) they're relative to the box. `in_footer` says the box is
/// a footer.
fn box_float_table_rect(
    frame: Option<PageFrame>,
    width: f32,
    y: f32,
    tl: &table::TableLayout,
    f: &TableFloat,
    (place, in_footer): (FloatPlace, bool),
    float_tables: &[Rect],
) -> (Rect, Rect) {
    let h = tl.rows.iter().map(|r| r.height).sum::<f32>().clamp(0.0, 100_000.0);
    let w = tl.width.clamp(1.0, 100_000.0);
    // Across, as laid out before an even page is mirrored (see `float_rect`).
    let page_x = |fr: &PageFrame| {
        let (left, _, shift) = fr.sides();
        match f.h_rel {
            Anchor::Page => Some((-shift, fr.sect.page_w)),
            Anchor::Margin => Some((left - shift, fr.sect.text_width())),
            _ => None,
        }
    };
    let page_y = |fr: &PageFrame| {
        let s = fr.sect;
        match f.v_rel {
            Anchor::Page => Some((0.0, s.page_h)),
            Anchor::Margin => Some(margin_y(fr)),
            _ => None,
        }
    };
    let h_area = frame.and_then(|fr| page_x(&fr).map(|(a, e)| (a - fr.origin.0, e))).unwrap_or((0.0, width));
    // In a cell an offset from the page or margin has nothing to measure from: the table stands
    // where the text is.
    let (v_area, y_off) = match frame.and_then(|fr| page_y(&fr).map(|(a, e)| (a - fr.origin.1, e))) {
        Some(area) => (area, f.y),
        None if matches!(f.v_rel, Anchor::Page | Anchor::Margin) => ((y, 0.0), 0.0),
        None => ((y, 0.0), f.y),
    };
    // Nor is there an area to align in: the table starts where the text is.
    let v_align = if frame.is_none() && matches!(f.v_rel, Anchor::Page | Anchor::Margin) { None } else { f.v_align };
    let x = align_in(h_area, f.x, w, PageFrame::h_align(frame.as_ref(), f.h_align)) - if f.h_align.is_none() { place.shift } else { 0.0 };
    let mut r = Rect::new(x, align_in(v_area, y_off, h, v_align), w, h);
    // A header or footer has no next page to move to: a table placed by an offset from its
    // paragraph that runs off the page (converters write page offsets that way) stays on it.
    // Done before clearing the other tables, so they are cleared from where it ends up.
    if let Some(fr) = frame.filter(|_| f.v_rel != Anchor::Page && f.v_rel != Anchor::Margin) {
        r.y = r.y.min(fr.sect.page_h - fr.origin.1 - h).max(-fr.origin.1);
    }
    // Likewise across, for one placed from its column (and so for a page-wide table that
    // starts at a column offset). `mirror_even_pages` moves it by `shift` afterwards.
    if let Some(fr) = frame.filter(|_| f.h_rel != Anchor::Page && f.h_rel != Anchor::Margin) {
        let shift = fr.sides().2;
        r.x = r.x.min(fr.sect.page_w - fr.origin.0 - w - shift).max(-fr.origin.0 - shift);
    }
    let clamped = r;
    let mut r = clear_of_float_tables(r, f, place.modern, h_area.0 - place.shift, float_tables);
    // Cleared downwards it would leave the page again. Word (observed) keeps such a table where
    // the page edge put it and, in a footer, moves it right, beside the table it met; it does not stack them up
    // or let one run off the bottom. It doesn't bring the table back onto the page across.
    if f.v_rel != Anchor::Page && f.v_rel != Anchor::Margin && frame.is_some_and(|fr| r.bottom() + fr.origin.1 > fr.sect.page_h + 0.01) {
        let [dl, dt, dr, db] = f.dist_from_text();
        let mut beside = Rect::new(clamped.x, clamped.y, clamped.w, clamped.h);
        // (In a header Word lays them over each other, observed, so only a footer moves aside.)
        for _ in 0..if in_footer { 64 } else { 0 } {
            let area = beside.inset(-dl, -dt, -dr, -db);
            let Some(right) = float_tables.iter().filter(|o| !f.overlap && o.intersects(&area)).map(|o| o.right()).reduce(f32::max) else { break };
            beside.x = right + dl + 0.01;
        }
        r = beside;
    }
    let [dl, dt, dr, db] = f.dist_from_text();
    (r, r.inset(-dl, -dt, -dr, -db))
}

/// Floating table `f` at `r`, moved below the floating tables in its way when it may not
/// overlap them. In Word 2013+ layout (`modern`) one placed by an offset keeps its distance from
/// the text's left edge (`text_left`); before it, it keeps its own left edge, also when its first
/// cell has no left margin.
pub(crate) fn clear_of_float_tables(mut r: Rect, f: &TableFloat, modern: bool, text_left: f32, others: &[Rect]) -> Rect {
    let [dl, dt, dr, db] = f.dist_from_text();
    let keeps_text_distance = modern && f.h_align.is_none() && f.x >= 0.0 && matches!(f.h_rel, Anchor::Margin | Anchor::Column);
    for _ in 0..64 {
        let area = r.inset(-dl, -dt, -dr, -db);
        let Some(below) = others.iter().filter(|o| !f.overlap && o.intersects(&area)).map(|o| o.bottom()).reduce(f32::max) else { break };
        r.y = below + dt;
        if keeps_text_distance {
            r.x = r.x.max(text_left + dl);
        }
    }
    r
}

/// Keep a float's box within the outer cell edges, relative to the cell's text origin.
/// Offsets that fit are unchanged, including those inside the text margins. Wrap distances
/// affect surrounding text only. An oversized object starts at the outer left edge.
pub(crate) fn keep_in_cell(x: f32, w: f32, left: f32, right: f32) -> f32 {
    let left = if left.is_finite() { left } else { 0.0 };
    let end = right - w;
    if !end.is_finite() || end <= left {
        return left;
    }
    // max/min also place a non-finite offset at a finite edge without panicking.
    x.max(left).min(end)
}

/// A text box's default internal margins (Word's: 0.1" left/right, 0.05" top/bottom); a box's
/// own come from its [`wordcraft_doc::TextBody`].
#[cfg(test)]
pub(crate) const BOX_INSET_X: f32 = 7.2;

#[cfg(test)]
pub(crate) const BOX_INSET_Y: f32 = 3.6;

/// [`fit_box_past`] with no margin past `height`: only the half point of slack.
#[cfg(test)]
pub(crate) fn fit_box(items: Vec<Placed>, height: f32) -> Vec<Placed> {
    fit_box_past(items, height, 0.0)
}

/// Keep what fits in a box `height` tall (items relative to its top): lines whose text doesn't fit
/// are dropped (whole lines; one that only partly fits too) and so is anything starting below.
/// Text, and the shading and borders cut to match it, may use the `margin` past `height`; what
/// stays whole may not, or it would run on past the box. The half point of slack is for the inner
/// edge only: text may not run past the box's own edge.
/// The first line always stays, so even a tiny box shows the start of its text.
pub(crate) fn fit_box_past(items: Vec<Placed>, height: f32, margin: f32) -> Vec<Placed> {
    let whole = height + 0.5;
    let limit = whole.max(height + margin);
    // Sized to what is kept, not to `items`: a box showing a few lines of a long story keeps
    // no room for the rest of it.
    let mut out = Vec::new();
    let mut kept_line = false;
    for it in items {
        if let Some(r) = it.turned_bounds() {
            // Turned text (in a table cell) stays whole.
            if r.y < whole {
                out.push(it);
            }
            continue;
        }
        match it {
            Placed::Lines { story, path, para, l0, l1, x, y, turn } => {
                let Some(first) = para.lines.get(l0) else { continue };
                let mut end = l0;
                for k in l0..l1 {
                    let Some(l) = para.lines.get(k) else { break };
                    if y + (l.top - first.top) + l.text_depth() > limit && kept_line {
                        break;
                    }
                    end = k + 1;
                    kept_line = true;
                }
                if end > l0 {
                    out.push(Placed::Lines { story, path, para, l0, l1: end, x, y, turn });
                }
            }
            Placed::Fill { rect, color } if rect.y < limit => {
                out.push(Placed::Fill { rect: Rect::new(rect.x, rect.y, rect.w, rect.h.min(limit - rect.y)), color });
            }
            Placed::Rule { x0, y0, x1, y1, border } if y0.min(y1) < limit => {
                out.push(Placed::Rule { x0, y0: y0.min(limit), x1, y1: y1.min(limit), border });
            }
            Placed::Image { rect, .. }
            | Placed::Shape { rect, .. }
            | Placed::Graphic { rect, .. }
            | Placed::Clip { rect, .. }
            | Placed::Cell { rect, .. }
            | Placed::Object { rect, .. }
                if rect.y < whole =>
            {
                out.push(it);
            }
            _ => {}
        }
    }
    out
}

/// Word joins neighbouring paragraphs with the same borders into one box: the top border goes
/// above the first of them only, the bottom one below the last, and the shading and side borders
/// run on through the space between them (`table`: the cell's paragraph properties). Besides the
/// borders, Word compares the right indents and the leftmost text edge, `min(left, left + first)`
/// (the first line or the hanging lines, whichever starts further left), not the left indents: a
/// hanging-indent paragraph whose hanging lines meet its neighbours' text edge stays in their box
/// (Microsoft 365 Word, measured on RTF probes). The indents are compared as laid out, list
/// level indents included ([`para::effective_para`]); a framed paragraph stands apart.
fn border_group(
    (doc, styles): (&Document, &wordcraft_doc::resolve::StyleResolver<'_>),
    a: &Paragraph,
    b: &Paragraph,
    table: Option<&para::CellText>,
) -> bool {
    let cell = table.map(|t| &t.para);
    let (ra, rb) = (styles.resolve_para_in(&a.props, cell), styles.resolve_para_in(&b.props, cell));
    if ra.borders.is_none() || ra.frame.is_some() || rb.frame.is_some() || ra.borders != rb.borders {
        return false;
    }
    let (a, b) = (para::effective_para(doc, styles, a, table), para::effective_para(doc, styles, b, table));
    let text_edge = |p: &wordcraft_doc::resolve::ResolvedPara| p.indent_left.min(p.indent_left + p.indent_first);
    (text_edge(&a) - text_edge(&b)).abs() < 0.01 && a.indent_right == b.indent_right
}

/// Whether paragraph `i` of `blocks` and the one at `j` are of one border group. The empty
/// paragraphs standing in for those joined away ([`crate::join::stand_in`]) are passed over: the
/// paragraph holding a joined chain's text groups with the paragraph beyond them, and they group
/// with nothing. Where the chain's last paragraph keeps its own borders on its lines (below
/// compatibility mode 15, [`crate::join::boxed_stand_in`]), it is that paragraph that groups
/// with the paragraph after the chain. A section break ends a group, and so does a paragraph
/// mark tracked as deleted on either side (a paragraph deleted whole may be left out, drawing no
/// borders).
pub(crate) fn joined(
    doc: (&Document, &wordcraft_doc::resolve::StyleResolver<'_>),
    blocks: &Blocks,
    i: usize,
    j: Option<usize>,
    table: Option<&para::CellText>,
) -> bool {
    let stand_in = |k: usize| matches!(blocks.get(k).map(|b| &**b), Some(Block::Para(p)) if crate::join::stand_in(p));
    if stand_in(i) {
        return false;
    }
    let boxed = |k: usize| matches!(blocks.get(k).map(|b| &**b), Some(Block::Para(p)) if crate::join::boxed_stand_in(p));
    let mut j = j;
    // The chain's last paragraph keeping its own box: the last stand-in passed going down from
    // the paragraph holding the chain's text, the first going up to it.
    let mut own = None;
    while let Some(k) = j.filter(|&k| stand_in(k)) {
        if boxed(k) && (k > i || own.is_none()) {
            own = Some(k);
        }
        j = if k > i { k.checked_add(1) } else { k.checked_sub(1) };
    }
    let down = j.is_some_and(|j| j > i);
    let (a, b) = match own {
        Some(k) if down => (k, j),
        Some(k) => (i, Some(k)),
        None => (i, j),
    };
    let Some(b) = b.filter(|&b| b != a) else { return false };
    match (blocks.get(a.min(b)).map(|b| &**b), blocks.get(a.max(b)).map(|b| &**b)) {
        (Some(Block::Para(up)), Some(Block::Para(down))) => {
            up.section.is_none() && up.mark.del.is_none() && down.mark.del.is_none() && border_group(doc, up, down, table)
        }
        _ => false,
    }
}

/// The runs of `pl`'s lines drawn with one set of borders and shading, in order: each one's first
/// line, borders and shading; the first from line 0 with the paragraph's own, then those of the
/// paragraphs joined to it at hidden marks that keep their own ([`crate::para::BoxPart`]).
fn box_runs(pl: &ParaLayout) -> Vec<(usize, Option<wordcraft_doc::props::Borders>, Option<wordcraft_doc::props::Rgb>)> {
    let mut runs = vec![(0, pl.rp.borders, pl.rp.shading)];
    for part in &pl.box_parts {
        let from = pl.lines.iter().position(|l| l.start >= part.start).unwrap_or(pl.lines.len());
        runs.push((from, part.borders, part.shading));
    }
    runs
}

/// The room a paragraph's top, bottom or between border takes in the text flow: its distance from the
/// text plus its whole band (Word: a triple 1 pt border takes 5 pt, a thin-thick large gap 3 pt
/// one 5.25 pt). A width-0 border, drawn at the thinnest line, takes only its distance.
fn border_room(b: Option<Border>) -> f32 {
    b.filter(Border::is_drawn).map_or(0.0, |b| {
        let (space, width) = border_parts(&b);
        space + width
    })
}

/// Most room a paragraph border takes from the text, points (distance plus band).
const MAX_BORDER_ROOM: f32 = 64.0;

/// `b` with its distance and width clamped as [`border_parts`] clamps them, for drawing.
fn tame(b: Border) -> Border {
    if !b.is_drawn() {
        return b;
    }
    let clamp = |v: f32| if v.is_finite() { v.clamp(0.0, MAX_BORDER_ROOM) } else { 0.0 };
    Border { width: clamp(b.width), space: clamp(b.space).min(MAX_BORDER_ROOM - clamp(b.width)), ..b }
}

/// [`tame`] on each of a paragraph's borders.
fn tame_borders(b: wordcraft_doc::props::Borders) -> wordcraft_doc::props::Borders {
    let t = |o: Option<Border>| o.map(tame);
    wordcraft_doc::props::Borders {
        top: t(b.top),
        left: t(b.left),
        bottom: t(b.bottom),
        right: t(b.right),
        between: t(b.between),
        inside_v: t(b.inside_v),
    }
}

/// A border's distance from the text and its drawn band, clamped (hostile values from files and
/// commands): never negative, together at most [`MAX_BORDER_ROOM`].
fn border_parts(b: &Border) -> (f32, f32) {
    let clamp = |v: f32| if v.is_finite() { v.clamp(0.0, MAX_BORDER_ROOM) } else { 0.0 };
    let width = clamp(b.drawn_width());
    (clamp(b.space).min(MAX_BORDER_ROOM - width), width)
}

/// How far beyond its distance a paragraph's left or right border's inner edge lies from the
/// text edge, points. Microsoft 365 Word (Nov 2026; RTF and DOCX compatibility modes 14 and 15,
/// line widths 0.5 to 4.5 pt, distances 0 to 10 pt) draws each side line `distance + 1.5 pt`
/// from the indent on its side, whatever the width; top and bottom borders take no such gap.
const SIDE_BORDER_GAP: f32 = 1.5;

/// The room a paragraph's left or right border takes beside the text, out to its outer edge:
/// [`border_room`] plus [`SIDE_BORDER_GAP`] when it is drawn.
fn side_border_room(b: Option<Border>) -> f32 {
    if b.is_some_and(|b| b.is_drawn()) { border_room(b) + SIDE_BORDER_GAP } else { 0.0 }
}

/// How a piece of a paragraph meets the paragraphs around it: the room taken by its top and
/// bottom borders (0: none drawn there — the paragraph goes on from or into one of its border
/// group, or it is split there) and how far its shading and side borders reach up to join the
/// paragraph above in its group, and whether it goes on from the paragraph above and into the one
/// below in that group (its side lines don't run on past those ends). `draw` says whether its
/// top and bottom borders are drawn at its ends at all, for a width-0 border, which is drawn
/// but may take no room.
#[derive(Clone, Copy, Default)]
pub(crate) struct Edges {
    pub(crate) top: f32,
    pub(crate) bottom: f32,
    pub(crate) up: f32,
    pub(crate) joined: [bool; 2],
    pub(crate) draw: [bool; 2],
    /// The top edge is the group's between border (ECMA-376 Part 1 §17.3.1.5), not the top border.
    pub(crate) between: bool,
}

impl Edges {
    /// A paragraph on its own: its top and bottom borders at its ends.
    pub(crate) fn own(pl: &ParaLayout, l0: usize, l1: usize) -> Edges {
        let b = pl.rp.borders.unwrap_or_default();
        // The bottom border is the last joined paragraph's when it keeps its own.
        let last = pl.box_parts.last().map_or(pl.rp.borders, |p| p.borders).unwrap_or_default();
        Edges {
            top: if l0 == 0 { border_room(b.top) } else { 0.0 },
            bottom: if l1 >= pl.lines.len() { border_room(last.bottom) } else { 0.0 },
            up: 0.0,
            joined: [false; 2],
            draw: [l0 == 0, l1 >= pl.lines.len()],
            between: false,
        }
    }
    /// A whole paragraph in its border group: joined to the paragraph `above` it, the between
    /// border takes the top border's place (taking room like it; not verified against Word: no
    /// public reference uses `w:between`), and joined to the one below, no bottom border.
    pub(crate) fn grouped(pl: &ParaLayout, above: bool, below: bool) -> Edges {
        let mut e = Edges::own(pl, 0, pl.lines.len());
        if above {
            e.top = border_room(pl.rp.borders.and_then(|b| b.between));
            e.between = true;
        }
        if below {
            e.bottom = 0.0;
            e.draw[1] = false;
        }
        e.joined = [above, below];
        e
    }
}

/// The end of a border group below member `pl` (its text ending at `x`, `end`, the box `width`
/// wide), should the next member start another page or column: Word ends the group there, so the
/// bottom border goes below it, the side lines (and the shading) reaching down to it. shortcut: the
/// rule's room (its distance plus width, up to [`MAX_BORDER_ROOM`]) isn't reserved against the
/// body bottom, so it may reach into the bottom margin; reserve it once a Word comparison shows
/// Word does.
pub(crate) fn group_end(pl: &ParaLayout, x: f32, width: f32, end: f32) -> Vec<Placed> {
    let (_, borders, shading) = box_runs(pl).pop().unwrap_or((0, pl.rp.borders, pl.rp.shading));
    let Some(b) = borders.map(tame_borders) else { return Vec::new() };
    let Some(t) = b.bottom.filter(Border::is_drawn) else { return Vec::new() };
    let (left, right) = text_x(pl, x, width);
    let (lx, rx) = (left - side_border_room(b.left), right + side_border_room(b.right));
    let (space, w) = border_parts(&t);
    let mut close = Vec::new();
    if let Some(c) = shading {
        let (sl, sr) = shading_x(Some(&b), (left, right), (lx, rx));
        close.push(Placed::Fill { rect: Rect::new(sl, end, sr - sl, space + w), color: c });
    }
    let half = |o: Option<Border>| o.filter(Border::is_visible).map_or(0.0, |t| border_parts(&t).1 / 2.0);
    let (cl, cr) = (lx + half(b.left), rx - half(b.right));
    box_rules(&mut close, (cl, end, cr, end + space + w / 2.0), [None, Some(t), b.left, b.right], [true, false]);
    close
}

/// The left and right text edges of a paragraph's box placed at `x` in a `width` wide column:
/// indents are logical, a right-to-left paragraph's start indent (and hanging indent) is on the right.
fn text_x(pl: &ParaLayout, x: f32, width: f32) -> (f32, f32) {
    let start = pl.rp.indent_left.min(pl.rp.indent_left + pl.rp.indent_first);
    let (li, ri) = if pl.rp.bidi { (pl.rp.indent_right, start) } else { (start, pl.rp.indent_right) };
    (x + li, x + width - ri)
}

/// The left and right of a paragraph's shading: out to the side borders' outer edges `(lx, rx)`,
/// and at least the left border's distance past the text edges `(left, right)` (4 pt without a
/// left border); none past the text edges without borders.
fn shading_x(borders: Option<&wordcraft_doc::props::Borders>, (left, right): (f32, f32), (lx, rx): (f32, f32)) -> (f32, f32) {
    let pad = borders.map(|b| b.left.map_or(4.0, |l| border_parts(&l).0)).unwrap_or(0.0);
    (lx.min(left - pad), rx.max(right + pad))
}

/// Paragraph lines plus their shading and borders; returns the bottom of the lines. The
/// shading fills the box out to the borders, the room they take included (Word). The lines of
/// paragraphs joined to it at hidden marks that keep their own borders and shading (below
/// compatibility mode 15) are boxed apart, each with its own ([`box_runs`]): the top border and
/// the room above go with the first lines, the bottom border and the room below with the last.
pub(crate) fn push_para(
    items: &mut Vec<Placed>,
    (story, path): (StoryRef, &[u32]),
    pl: &Arc<ParaLayout>,
    (l0, l1): (usize, usize),
    (x, y): (f32, f32),
    width: f32,
    e: Edges,
) -> f32 {
    let (Some(first), Some(last)) = (pl.lines.get(l0), l1.checked_sub(1).and_then(|k| pl.lines.get(k))) else {
        return y;
    };
    let h = last.top + last.height - first.top;
    let runs = box_runs(pl);
    let mut fills = Vec::new();
    let mut rules = Vec::new();
    for (k, &(from, borders, shading)) in runs.iter().enumerate() {
        let to = runs.get(k + 1).map_or(pl.lines.len(), |r| r.0);
        let (a, b) = (from.max(l0), to.min(l1));
        let Some(top_line) = pl.lines.get(a).filter(|_| a < b) else { continue };
        let mut pe = e;
        if a > l0 {
            (pe.top, pe.up, pe.joined[0]) = (0.0, 0.0, false);
        }
        if b < l1 {
            (pe.bottom, pe.joined[1]) = (0.0, false);
        }
        let piece = Piece { lines: (a, b), at: (x, y + top_line.top - first.top), width, edges: pe, borders, shading };
        push_box(&mut fills, &mut rules, pl, piece);
    }
    items.extend(fills);
    items.push(Placed::Lines { story, path: Path(path.to_vec()), para: pl.clone(), l0, l1, x, y, turn: TextDirection::Horizontal });
    items.extend(rules);
    y + h
}

/// Lines of a paragraph boxed with one set of borders and shading ([`push_box`]).
struct Piece {
    lines: (usize, usize),
    at: (f32, f32),
    width: f32,
    edges: Edges,
    borders: Option<wordcraft_doc::props::Borders>,
    shading: Option<wordcraft_doc::props::Rgb>,
}

/// The shading (into `fills`) and border lines (into `rules`) of `piece` of `pl`.
fn push_box(fills: &mut Vec<Placed>, rules: &mut Vec<Placed>, pl: &ParaLayout, piece: Piece) {
    let Piece { lines: (l0, l1), at: (x, y), width, edges: e, borders, shading } = piece;
    // Hostile sizes (from files and commands) are drawn clamped, as they take room.
    let borders = borders.map(tame_borders);
    let (Some(first), Some(last)) = (pl.lines.get(l0), l1.checked_sub(1).and_then(|k| pl.lines.get(k))) else {
        return;
    };
    let h = last.top + last.height - first.top;
    let (left, right) = text_x(pl, x, width);
    let (top, bottom) = (y - e.top - e.up, y + h + e.bottom);
    // The outer edges of the side borders.
    let sides = borders.unwrap_or_default();
    let (lx, rx) = (left - side_border_room(sides.left), right + side_border_room(sides.right));
    if let Some(c) = shading {
        let (sl, sr) = shading_x(borders.as_ref(), (left, right), (lx, rx));
        fills.push(Placed::Fill { rect: Rect::new(sl, top, sr - sl, bottom - top), color: c });
    }
    if let Some(b) = &borders {
        // All four lines lie beyond their distance from the text, the side lines 1.5 pt further
        // ([`SIDE_BORDER_GAP`]; `lx`, `rx`: their outer edges); `box_rules` runs the top and bottom over the side lines to those edges.
        let half = |o: Option<Border>| o.filter(Border::is_visible).map_or(0.0, |t| border_parts(&t).1 / 2.0);
        let (cl, cr) = (lx + half(b.left), rx - half(b.right));
        // A line with width takes room where it is drawn; a width-0 one is drawn where `e` says.
        let here = |t: &Border, room: f32, draw: bool| if t.is_visible() { room > 0.0 } else { draw && t.is_drawn() };
        let tb = b.top.filter(|t| !e.between && here(t, e.top, e.draw[0]));
        let bb = b.bottom.filter(|t| here(t, e.bottom, e.draw[1]));
        let beyond = |t: &Border| {
            let (space, width) = border_parts(t);
            space + width / 2.0
        };
        // A group member after the first has the between border above it, in the top border's
        // place, across to the side lines' outer edges; the side lines run on up through it.
        if let Some(t) = b.between.filter(|t| e.between && here(t, e.top, e.draw[0])) {
            let my = y - beyond(&t);
            rules.push(Placed::Rule { x0: lx, y0: my, x1: rx, y1: my, border: t });
        }
        let ty = tb.map_or(top, |t| y - beyond(&t));
        let by = bb.map_or(bottom, |t| y + h + beyond(&t));
        // Beside a float, the top and bottom lines stop where the text stops (Word): each line
        // of the first and last row that a float narrowed gives a piece of the rule, ending at
        // that line's edge on the float's side. Indents alone never shorten it.
        let first_row = l0..(l0 + 1..l1).find(|&k| !beside(pl, k)).unwrap_or(l1);
        let last_row = (l0..l1).rev().find(|&k| !beside(pl, k)).unwrap_or(l0)..l1;
        let rows = [first_row, last_row].map(|r| float_spans(pl, r, (x, width), (lx, rx)));
        box_rules_along(rules, (cl, ty, cr, by), [tb, bb, b.left, b.right], e.joined, rows);
    }
}

/// Line `k` continues its row on the far side of a float.
fn beside(pl: &ParaLayout, k: usize) -> bool {
    pl.lines.get(k).is_some_and(|l| l.beside)
}

/// Where a float narrowed the lines `row` (one row, split into a line per side of a float): each
/// line's `(left, right)` ends, `None` where the line reaches the box edge. `None` when no float
/// narrowed the row. `start_of` mirrors the line breaker's edges without floats: a first-line or
/// hanging indent and a drop cap narrow lines too, and never shorten the rule.
fn float_spans(pl: &ParaLayout, row: std::ops::Range<usize>, (x, width): (f32, f32), (lx, rx): (f32, f32)) -> Option<Vec<Span>> {
    let first_left = pl.rp.indent_left + pl.rp.indent_first;
    let row0_end = (1..pl.lines.len()).find(|&k| !beside(pl, k)).unwrap_or(pl.lines.len());
    let start_of = |k: usize| match pl.drop_cap {
        Some((_, dl, dw)) if dw > 0.0 && k < usize::from(dl) => first_left.max(pl.rp.indent_left) + dw,
        _ if k < row0_end => first_left,
        _ => pl.rp.indent_left,
    };
    let spans: Vec<Span> = row
        .clone()
        .zip(pl.lines.get(row).unwrap_or_default())
        .map(|(k, line)| {
            let (lmin, rmax) = if pl.rp.bidi { (pl.rp.indent_right, width - start_of(k)) } else { (start_of(k), width - pl.rp.indent_right) };
            let l = (line.left > lmin + 0.01).then(|| lx.max(x + line.left));
            let r = (line.right < rmax - 0.01).then(|| rx.min(x + line.right));
            if r.unwrap_or(rx) > l.unwrap_or(lx) { (l, r) } else { (None, None) }
        })
        .collect();
    (spans.len() > 1 || spans.iter().any(|s| s.0.is_some() || s.1.is_some())).then_some(spans)
}

/// A piece of a top or bottom border: its left and right ends, `None` at the box's corner.
type Span = (Option<f32>, Option<f32>);

/// The visible lines of a border box with corners `(x0, y0)` and `(x1, y1)` (`[top, bottom, left,
/// right]`), ending square as Word draws them: a top or bottom line runs on over half the side
/// line it meets, or half its own width where there is none, so single-line boxes close at the
/// corners; a side line runs on to the outer edge of the top or bottom line it meets, or by half
/// its own width where there is none, unless the box goes on there (`joined`: at the top, at the
/// bottom).
pub(crate) fn box_rules(items: &mut Vec<Placed>, corners: (f32, f32, f32, f32), sides: [Option<Border>; 4], joined: [bool; 2]) {
    box_rules_along(items, corners, sides, joined, [None, None]);
}

/// [`box_rules`] with the top and bottom lines in pieces where a float narrowed them (`rows`: top,
/// bottom): a piece ends square at a corner as there, and exactly at its own end beside the float.
fn box_rules_along(
    items: &mut Vec<Placed>,
    (x0, y0, x1, y1): (f32, f32, f32, f32),
    sides: [Option<Border>; 4],
    joined: [bool; 2],
    rows: [Option<Vec<Span>>; 2],
) {
    let [top, bottom, left, right] = sides.map(|b| b.filter(Border::is_drawn));
    let half = |t: &Border| display::band_width(t) / 2.0;
    // A stacked border (double, triple, compound, 3-D) goes as one rule per line, so each line
    // can meet the line of the same depth (from the outside in) of the border it turns into.
    let stack = |b: Option<Border>| b.filter(Border::is_stacked).map(|b| b.lines()).unwrap_or_default();
    let [top_l, bottom_l, left_l, right_l] = [top, bottom, left, right].map(stack);
    // Line `k` of a side's stack and where its two edges lie across the side's band centred on `at`.
    let edges = |b: &Border, lines: &[BorderLine], k: usize, at: f32| {
        lines.get(k).map(|l| {
            let a = at - b.drawn_width() / 2.0 + l.offset;
            (a, a + l.width)
        })
    };
    // The same count of lines on both borders: they pair up line by line.
    let pairs = |a: &[BorderLine], b: &[BorderLine]| !a.is_empty() && a.len() == b.len();
    for ((t, y, lines, is_top), spans) in [(top, y0, &top_l, true), (bottom, y1, &bottom_l, false)].into_iter().zip(rows) {
        let Some(t) = t else { continue };
        let over = |side: Option<Border>| half(&side.unwrap_or(t));
        let (l, r) = (x0 - over(left), x1 + over(right));
        let spans = spans.unwrap_or_else(|| vec![(None, None)]);
        if lines.is_empty() {
            for &(a, b) in &spans {
                items.push(Placed::Rule { x0: a.unwrap_or(l), y0: y, x1: b.unwrap_or(r), y1: y, border: t });
            }
            continue;
        }
        let n = lines.len();
        for (k, line) in lines.iter().enumerate() {
            // Depth from the outside: a top border's first line is its outermost, a bottom's last.
            let depth = if is_top { k } else { n - 1 - k };
            let lk = left.filter(|_| pairs(lines, &left_l)).and_then(|b| edges(&b, &left_l, depth, x0)).map_or(l, |e| e.0);
            let rk = right.filter(|_| pairs(lines, &right_l)).and_then(|b| edges(&b, &right_l, n - 1 - depth, x1)).map_or(r, |e| e.1);
            let ly = y - t.drawn_width() / 2.0 + line.offset + line.width / 2.0;
            for &(a, b) in &spans {
                items.push(Placed::Rule { x0: a.unwrap_or(lk), y0: ly, x1: b.unwrap_or(rk), y1: ly, border: line_border(&t, line) });
            }
        }
    }
    for (t, x, lines, is_left) in [(left, x0, &left_l, true), (right, x1, &right_l, false)] {
        let Some(t) = t else { continue };
        let end = |o: Option<Border>, joined: bool| if joined { 0.0 } else { half(&o.unwrap_or(t)) };
        let (ya, yb) = (y0 - end(top, joined[0]), y1 + end(bottom, joined[1]));
        if lines.is_empty() {
            items.push(Placed::Rule { x0: x, y0: ya, x1: x, y1: yb, border: t });
            continue;
        }
        let n = lines.len();
        for (k, line) in lines.iter().enumerate() {
            let depth = if is_left { k } else { n - 1 - k };
            let tk = match top {
                Some(b) if !joined[0] && pairs(lines, &top_l) => edges(&b, &top_l, depth, y0).map_or(ya, |e| e.0),
                _ => ya,
            };
            let bk = match bottom {
                Some(b) if !joined[1] && pairs(lines, &bottom_l) => edges(&b, &bottom_l, n - 1 - depth, y1).map_or(yb, |e| e.1),
                _ => yb,
            };
            let lx = x - t.drawn_width() / 2.0 + line.offset + line.width / 2.0;
            items.push(Placed::Rule { x0: lx, y0: tk, x1: lx, y1: bk, border: line_border(&t, line) });
        }
    }
}

/// One line of a stacked border as a border of its own: solid, the line's width, in its shade.
fn line_border(b: &Border, line: &BorderLine) -> Border {
    let color = if line.shade == BorderShade::Own { b.color } else { Some(b.shade_color(line.shade)) };
    Border { style: BorderStyle::Single, width: line.width, color, space: b.space }
}
