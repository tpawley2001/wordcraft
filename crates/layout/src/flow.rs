use super::boxes::{Edges, frame_float, frame_stack, group_end, joined, natural_width, push_para};
use super::cache::has_page_number_fields;
use super::ctx::Ctx;
use super::floats::{
    AnchoredFloat, FloatAnchor, LateFloats, ObjFrame, ObjectPlacement, WrapArea, anchor_floats, body_wraps, continued_exclusions, fitting,
    float_rect, floating, frame_wrap_area, goes_with_mark, late_floats, no_room_beside_shifted, place_late, place_objects, split_mark,
    square_float_past, wrap_area,
};
use super::notes::{DECOR_STORY, NoteBox, para_notes, table_notes};
use super::page::{BreakSpot, PageBuilder, PageFrame, even_gutter_sect, item_bottom};
use super::placed::Placed;
use super::table_flow::placed_intersects;
use super::{
    Anchor, Arc, Block, Counters, Document, HashMap, InlineObject, Level, LineEnd, Page, ParaLayout, Paragraph, Path, StoryRef, TextDirection,
    ViewMode, Wrap, WrapText, outline, para,
};
#[cfg(test)]
use crate::{WIDTH_RELAYS, WRAP_RELAYS};
use wordcraft_doc::props::Align;

/// A closing mark before a continuous section takes no room after content. An otherwise empty
/// section starting a new page retains its paragraph line.
pub(crate) fn place_para(ctx: &mut Ctx, pb: &mut PageBuilder, p: &Paragraph, block: usize, body_top: f32) {
    // Views that reflow the text (Web, Draft, Outline and Read Mode) keep framed paragraphs in
    // it: the frame's page offsets are for the paper, not the reflowed page.
    let paper = !pb.web && ctx.opts.view != ViewMode::Read;
    // A frame anchored to the page both ways on its own is placed at its page position; one that
    // shares its frame with the paragraphs around it, breaks the page before it or holds a hard
    // break goes the way of the other body frames.
    if paper && page_frame_alone(ctx.doc, p, block) && place_page_text_frame(ctx, pb, p, block) {
        return;
    }
    if paper && place_framed_para(ctx, pb, p, block, body_top) {
        return;
    }
    if !pb.web && ctx.quiet_marks.binary_search(&block).is_ok() {
        let follows_section = block.checked_sub(1).and_then(|i| ctx.doc.body.get(i)).and_then(|b| b.as_para()).is_some_and(|p| p.section.is_some());
        let section = pb.sect_idx;
        let own_page = pb.page().is_some_and(|page| page.section == section);
        // Word keeps the line when a new page's section contains only this mark.
        if p.section.is_some()
            && p.objects.is_empty()
            && (ctx.opts.show_hidden || !ctx.styles.resolve_char(p.props.style.as_deref(), &p.mark).hidden)
            && !ctx.has_label(p)
            && (block == 0 || follows_section)
            && pb.at_top()
            && own_page
        {
            place_para_in_flow(ctx, pb, p, block, body_top);
            return;
        }
        // Its (empty) line stays where the text ended, even at the bottom of a full column. It takes
        // no room, so it gets no line number and is not counted (Word).
        let (y, mut prev, bottom, content_bottom, at) = (pb.y, pb.prev.clone(), pb.bottom, pb.content_bottom, (pb.pages.len(), pb.col));
        let line_no = pb.line_no;
        // It still takes the paragraph above's space after away when it would before any other
        // paragraph: a list item ends the automatic space after the item above, a same-style one
        // the contextual spacing (measured in Word, #3976). An empty paragraph with a hidden mark
        // is laid out as nothing at all (#3982).
        let mut y_left = y;
        if p.section.is_some()
            && (ctx.opts.show_hidden || !ctx.styles.resolve_char(p.props.style.as_deref(), &p.mark).hidden)
            && !pb.at_top()
            && let Some(above) = prev.as_mut()
            && drops_space_after(ctx, above, &ctx.styles.resolve_para(&p.props), ctx.list_num(p))
        {
            y_left -= above.2;
            above.2 = 0.0;
        }
        let drawn = pb.page().map_or(0, |page| page.items.len());
        pb.bottom = f32::MAX / 4.0;
        place_para_in_flow(ctx, pb, p, block, body_top);
        pb.bottom = bottom;
        if (pb.pages.len(), pb.col) == at {
            // It is still the paragraph above for the next one's spacing: a mark of another style
            // keeps a same-style paragraph's space before after it (Word). The space after left
            // above it drops only as it would before the mark itself.
            // (Only a section's closing mark: a hidden empty paragraph is no paragraph at all.)
            if p.section.is_some() {
                let (style, list_item) = (ctx.styles.resolve_para(&p.props).style, ctx.list_num(p).is_some());
                prev = prev.map(|(above, ctxl, after, after_auto, listed)| {
                    let same = above == style;
                    (style.clone(), ctxl && same, after, after_auto, listed.filter(|_| list_item))
                });
            }
            (pb.y, pb.prev, pb.content_bottom, pb.line_no) = (y_left, prev, content_bottom, line_no);
            if let Some(page) = pb.page() {
                strip_mark(page, drawn, true);
            }
        }
        return;
    }
    if !pb.web && ctx.stacked_marks.binary_search(&block).is_ok() {
        // A run of empty continuous-section marks uses each remaining line, but never starts a
        // new page just for a mark; later text starts there instead.
        let (y, prev, bottom, content_bottom, at) = (pb.y, pb.prev.clone(), pb.bottom, pb.content_bottom, (pb.pages.len(), pb.col));
        let drawn = pb.page().map_or(0, |page| page.items.len());
        let line_no = pb.line_no;
        pb.bottom = f32::MAX / 4.0;
        place_para_in_flow(ctx, pb, p, block, body_top);
        if pb.pages.len() == at.0 {
            pb.bottom = bottom;
        }
        if (pb.pages.len(), pb.col) == at && pb.y > bottom + 0.01 {
            (pb.y, pb.prev, pb.content_bottom) = (bottom.max(y), prev, content_bottom);
            if p.objects.is_empty()
                && let Some(page) = pb.page()
            {
                strip_mark(page, drawn, false);
                // Its line number went with it: the mark takes no room, so it is not counted.
                pb.line_no = line_no;
            }
        }
        return;
    }
    if mark_under_break(ctx, pb, p, block) {
        return;
    }
    place_para_in_flow(ctx, pb, p, block, body_top);
}

/// A body paragraph in a text frame anchored to the page both ways (`w:framePr` with
/// `w:hAnchor="page"` and `w:vAnchor="page"`) is drawn at its page position, outside the flow:
/// its footnotes are placed on the page, and the body text after it wraps around it as its wrap
/// mode says (`notBeside` below it, `around` beside it).
fn place_page_text_frame(ctx: &mut Ctx, pb: &mut PageBuilder, p: &Paragraph, block: usize) -> bool {
    if pb.web {
        return false;
    }
    let Some(fr) = ctx.doc.styles.resolve_para_in(&p.props, None).frame else { return false };
    if fr.h_anchor != "page" || fr.v_anchor != "page" {
        return false;
    }
    let width = fr.w.unwrap_or_else(|| pb.col_w()).clamp(1.0, 1584.0);
    let label = ctx.next_label(p);
    let pl = ctx.para_labelled(p, width, None, &[], 0.0, label);
    let notes = para_notes(ctx.doc, p, &pl);
    let mut new_notes = Vec::new();
    for line in &pl.lines {
        new_notes.extend(notes_on_line(ctx, pb, line, &notes, &new_notes));
    }
    add_notes(pb, new_notes, &notes, pl.lines.last().map_or(0, |line| line.c1));
    let height = fr.h.map_or(pl.height, |h| if fr.h_exact { h } else { h.max(pl.height) });
    let float = frame_float(&fr);
    let page = PageFrame { sect: pb.sect, margin_area: None, origin: (0.0, 0.0), number: pb.number, mirror: ctx.mirror };
    let rect = float_rect(Some(page), (pb.col_x(), pb.col_w()), pb.y, width, height, &float);
    let path = [u32::try_from(block).unwrap_or(u32::MAX)];
    if let Some(page) = pb.page() {
        push_para(&mut page.items, (StoryRef::Body, &path), &pl, (0, pl.lines.len()), (rect.x, rect.y), width, Edges::own(&pl, 0, pl.lines.len()));
    }
    if let Some(area) = wrap_area(rect, &float, None) {
        pb.framed.push(area.0);
        pb.excl.push(area);
    }
    true
}

/// The most paragraphs one text frame in the body stacks: a longer run of paragraphs with the same
/// frame is cut into frames of this many, counted from the run's start.
const MAX_FRAME_PARAS: usize = 64;
/// How far back a run of paragraphs with the same frame is looked for when its start isn't known
/// yet (a longer run's start is taken from there).
const MAX_FRAME_RUN: usize = 4096;

/// The text frame body paragraph `q` is placed in, if any. A hard page or column break in it
/// stays in the frame and breaks nothing (`tests::frame_page_break`, measured in Word).
fn frame_of(doc: &Document, q: &Paragraph) -> Option<wordcraft_doc::props::TextFrame> {
    doc.styles.resolve_para(&q.props).frame
}

/// Whether body block `block` (`p`) is a paragraph in a text frame anchored to the page both ways
/// that is a frame of its own: no paragraph next to it shares the frame and it doesn't break the
/// page before it.
fn page_frame_alone(doc: &Document, p: &Paragraph, block: usize) -> bool {
    let Some(fr) = frame_of(doc, p) else { return false };
    if fr.h_anchor != "page" || fr.v_anchor != "page" || doc.styles.resolve_para(&p.props).page_break_before || frame_turn(doc, p).is_turned() {
        return false;
    }
    let same = |b: usize| match doc.body.get(b).map(|b| &**b) {
        Some(Block::Para(q)) if frame_of(doc, q).as_ref() == Some(&fr) => Some(q),
        _ => None,
    };
    let joins_before = block.checked_sub(1).and_then(same).is_some_and(|q| q.section.is_none());
    let joins_after =
        p.section.is_none() && block.checked_add(1).and_then(same).is_some_and(|q| !doc.styles.resolve_para(&q.props).page_break_before);
    !joins_before && !joins_after
}

/// Which way the text of framed paragraph `q` runs (`w:pPr/w:textDirection`, ECMA-376
/// §17.3.1.41): Word turns a paragraph's text only in a text frame (MS-OI29500 2.1.63), as a
/// table cell's (`tbRl` top to bottom with lines stacking leftwards, `btLr` bottom to top with
/// lines stacking rightwards).
fn frame_turn(doc: &Document, q: &Paragraph) -> TextDirection {
    doc.styles.resolve_para(&q.props).text_direction.map_or(TextDirection::Horizontal, |d| TextDirection::from_ooxml(d.ooxml()))
}

/// A body paragraph in a text frame (`w:framePr`, a form or letterhead laid out in frames, #2406)
/// that isn't a lone frame anchored to the page both ways ([`place_page_text_frame`]): placed
/// apart, where its frame goes on the page, like a floating object; the text around wraps around
/// the frame, and it takes no room in the flow. Consecutive paragraphs with the same frame share
/// it, stacked one under the other (Word). A page break before starts a new page and a frame of
/// its own there. A frame placed against the column or margin across and the page down stays in
/// the flow, and so does a continuous section's closing mark laid out as a mark of its own
/// (`quiet_marks`, `stacked_marks`). Returns false for a paragraph that isn't placed in a frame.
fn place_framed_para(ctx: &mut Ctx, pb: &mut PageBuilder, p: &Paragraph, block: usize, body_top: f32) -> bool {
    let doc = ctx.doc;
    let breaks_before = |q: &Paragraph| doc.styles.resolve_para(&q.props).page_break_before;
    let Some(fr) = frame_of(doc, p) else { return false };
    if (fr.v_anchor == "page" && fr.h_anchor != "page")
        || ctx.quiet_marks.binary_search(&block).is_ok()
        || ctx.stacked_marks.binary_search(&block).is_ok()
    {
        return false;
    }
    // Its lines are out of the flow: the text's floor (where footnotes go) leaves them out.
    if let Ok(b) = u32::try_from(block) {
        pb.framed_blocks.insert(b);
    }
    // A page holding only frames is still not empty: their lines don't move `pb.y`.
    if breaks_before(p) && (!pb.at_top() || pb.has_body_content()) {
        pb.new_page(block, body_top);
    }
    let same = |b: usize| match doc.body.get(b).map(|b| &**b) {
        Some(Block::Para(q)) if frame_of(doc, q).as_ref() == Some(&fr) => Some(q),
        _ => None,
    };
    // Where the run of paragraphs with this frame starts (a page break before, or a section break
    // after the paragraph before, starts a new one): the frames are cut from there, so every
    // paragraph of one finds the same first paragraph.
    let ends_section = |q: &Paragraph| q.section.is_some();
    let starts_run = |b: usize| b == 0 || same(b).is_some_and(breaks_before) || same(b - 1).is_none_or(ends_section);
    let start = match ctx.frame_run {
        Some((prev, start)) if prev.checked_add(1) == Some(block) && !starts_run(block) => start,
        _ => {
            let mut start = block;
            while block - start < MAX_FRAME_RUN && !starts_run(start) {
                start -= 1;
            }
            start
        }
    };
    ctx.frame_run = Some((block, start));
    let first = start + (block - start) / MAX_FRAME_PARAS * MAX_FRAME_PARAS;
    let mut last = block;
    while last - first + 1 < MAX_FRAME_PARAS && same(last).is_some_and(|q| !ends_section(q)) && same(last + 1).is_some_and(|q| !breaks_before(q)) {
        last += 1;
    }
    ctx.fields.page = pb.number;
    let (col_x, col_w) = (pb.col_x(), pb.col_w());
    // The frame's paragraphs, laid out to measure them (without list labels: the counters only
    // count each paragraph once, when it is placed).
    let eq_start = ctx.eq_count;
    let measure = |ctx: &mut Ctx, w: f32| -> Vec<Arc<ParaLayout>> {
        (first..=last).filter_map(same).map(|q| again(ctx, eq_start, |ctx| ctx.para_labelled(q, w, None, &[], 0.0, None))).collect()
    };
    // Turned text (the frame's first paragraph says which way) runs along the frame's height, its
    // lines stacking across its width; the frame keeps its place and size.
    let turn = (first..=last).find_map(same).map_or(TextDirection::Horizontal, |q| frame_turn(doc, q));
    let natural = |ctx: &mut Ctx| measure(ctx, col_w).iter().map(|pl| natural_width(pl)).fold(0.0, f32::max).clamp(1.0, 1584.0);
    let (fw, h) = if turn.is_turned() {
        // The line length: the frame's height.
        let len = match fr.h {
            Some(h) => h.clamp(1.0, 1584.0),
            None => natural(ctx),
        };
        let (_, across) = frame_stack(doc.settings.sum_paragraph_spacing, measure(ctx, len).iter());
        (len, fr.w.unwrap_or(across).clamp(1.0, 1584.0))
    } else {
        // A frame with no width holding two or more paragraphs (empty ones count) is as wide as
        // the column, as in Word; a frame of one paragraph is as wide as its text.
        let fw = match fr.w {
            Some(w) => w.clamp(1.0, 1584.0),
            None if (first..=last).filter_map(same).nth(1).is_some() => col_w.clamp(1.0, 1584.0),
            None => natural(ctx),
        };
        (fw, 0.0)
    };
    // Where this paragraph starts in the frame, and the height of the frame's text.
    let (tops, y) = frame_stack(doc.settings.sum_paragraph_spacing, measure(ctx, fw).iter());
    let offset = tops.get(block - first).copied().unwrap_or(0.0);
    // The frame's size on the page (`fw` is the line length, `h` the text's extent across them).
    let (fw, h, len) = if turn.is_turned() {
        (h, fw, fw)
    } else {
        let h = match fr.h {
            Some(h) if fr.h_exact => h,
            Some(h) => h.max(y),
            None => y,
        };
        (fw, h, fw)
    };
    let float = frame_float(&fr);
    let mut page = PageFrame { sect: pb.sect, margin_area: None, origin: (0.0, 0.0), number: pb.number, mirror: ctx.mirror };
    let mut r = float_rect(Some(page), (col_x, col_w), pb.y, fw, h, &float);
    // Like a floating table (#534), a frame that doesn't fit below the text before it moves to the
    // next page with its paragraphs: one placed relative to the paragraph when it would run off
    // the page, one placed on the page or margin (at the foot of the text area, say) when it would
    // also cover the text already on the page.
    if block == first && !pb.at_top() {
        let moves = if float.v_rel == Anchor::Paragraph {
            r.bottom() > pb.bottom + 0.01
        } else {
            let covers_text = pb.page().is_some_and(|page| page.items.iter().any(|item| placed_intersects(item, &r)));
            covers_text && pb.y + h > pb.bottom + 0.01
        };
        if moves {
            pb.advance(block, body_top);
            // Its PAGE fields show the page it moved to (#2406 review).
            ctx.fields.page = pb.number;
            page = PageFrame { sect: pb.sect, margin_area: None, origin: (0.0, 0.0), number: pb.number, mirror: ctx.mirror };
            r = float_rect(Some(page), (pb.col_x(), pb.col_w()), pb.y, fw, h, &float);
        }
    }
    // The frame's first paragraph makes the text around keep clear of the whole frame.
    if block == first
        && let Some(area) = frame_wrap_area(r, &float)
    {
        pb.excl.push(area);
    }
    let label = ctx.next_label(p);
    let pl = ctx.para_labelled(p, len, None, &[], 0.0, label);
    // Turned text is laid out unturned from (0, 0) and then turned onto the frame from its top
    // right corner (`tbRl`) or its bottom left one (`btLr`), as a turned table cell's is.
    let (x, y) = if turn.is_turned() { (0.0, offset) } else { (r.x, r.y + offset) };
    let path = [u32::try_from(block).unwrap_or(u32::MAX)];
    let mut items = Vec::new();
    push_para(&mut items, (StoryRef::Body, &path), &pl, (0, pl.lines.len()), (x, y), len, Edges::own(&pl, 0, pl.lines.len()));
    let at = ObjFrame { page: Some(page), col: (x, len), para_y: y, table_chr: None, pinned: None, late: None };
    let (behind, front) = place_objects(
        ctx,
        &ObjectPlacement {
            story: StoryRef::Body,
            path: &path,
            p,
            pl: &pl,
            lines: (0, pl.lines.len()),
            origin: (x, y),
            at: &at,
            floats: &HashMap::new(),
            first_piece: true,
            depth: 0,
        },
    );
    items.extend(front);
    let mut behind = behind;
    if turn.is_turned() {
        let (ox, oy) = if turn == TextDirection::Down { (r.right(), r.y) } else { (r.x, r.bottom()) };
        for it in items.iter_mut().chain(behind.iter_mut()) {
            it.turn(turn, ox, oy);
        }
    }
    // Footnotes referenced in the frame go to the bottom of this page, as in the flow.
    table_notes(ctx, pb, &items);
    let n_behind = behind.len();
    if let Some(pg) = pb.pages.last_mut() {
        for (i, it) in behind.into_iter().enumerate() {
            pg.items.insert(i.min(pg.items.len()), it);
        }
        pg.items.extend(items);
    }
    if let Some(b) = pb.behind.last_mut() {
        *b += n_behind;
    }
    true
}

/// A master document's subdocument anchor, collapsed: one line in the flow showing its target as
/// a link (ECMA-376 Part 1 §17.17.1.1; Word shows collapsed subdocuments so). Its lines are marked
/// [`ParaLayout::anchor`], so the caret never goes into them, and carry no proofing marks.
pub(crate) fn place_sub_document(ctx: &mut Ctx, pb: &mut PageBuilder, s: &wordcraft_doc::SubDocument, block: usize, body_top: f32) {
    let p = s.shown(&ctx.doc.styles);
    let (page0, item0) = (pb.pages.len().saturating_sub(1), pb.pages.last().map_or(0, |pg| pg.items.len()));
    place_para_in_flow(ctx, pb, &p, block, body_top);
    let path = Path::top(block);
    for (k, page) in pb.pages.iter_mut().enumerate().skip(page0) {
        let from = if k == page0 { item0 } else { 0 };
        for it in page.items.iter_mut().skip(from) {
            if let Placed::Lines { story: StoryRef::Body, path: at, para, .. } = it
                && *at == path
            {
                let pl = Arc::make_mut(para);
                pl.anchor = true;
                pl.issues.clear();
            }
        }
    }
}

/// A paragraph closing a section before a next page, odd page or even page break, with nothing in
/// it but bookmarks.
/// Whether the current page holds the lines of a body paragraph in a text frame anchored down to
/// the text (`w:vAnchor="text"` or absent, ECMA-376 §17.3.1.11). Margin-anchored frames are left
/// as they were (not measured).
fn text_frame_on_page(doc: &Document, pb: &PageBuilder) -> bool {
    let text_anchored = |b: u32| {
        pb.framed_blocks.contains(&b)
            && usize::try_from(b).ok().and_then(|b| doc.body.get(b)).is_some_and(|blk| match &**blk {
                Block::Para(q) => frame_of(doc, q).is_some_and(|fr| fr.v_anchor != "page" && fr.v_anchor != "margin"),
                _ => false,
            })
    };
    pb.pages.last().is_some_and(|pg| {
        pg.items.iter().skip(pb.page_items_start).any(|it| match it {
            Placed::Lines { story: StoryRef::Body, path, .. } => matches!(path.0.as_slice(), [b] if text_anchored(*b)),
            _ => false,
        })
    })
}

fn bare_section_mark(pb: &PageBuilder, p: &Paragraph) -> bool {
    p.section.is_some() && pb.next_breaks_page && !pb.web && only_bookmarks(p)
}

/// Whether the paragraph holds nothing but bookmark markers, each character paired with its own
/// bookmark object (one pass, so a mark with many bookmarks costs no more than its length).
pub(crate) fn only_bookmarks(p: &Paragraph) -> bool {
    let mut objects = p.objects.iter();
    p.text.chars().all(|c| {
        c == wordcraft_doc::para::OBJ && matches!(objects.next(), Some(InlineObject::BookmarkStart { .. } | InlineObject::BookmarkEnd { .. }))
    }) && objects.next().is_none()
}

/// A bare section mark right after a page break whose mark stayed with it, nothing on the new page
/// yet: Word puts its line under the break, on the break's page, and the next section starts on
/// the page the break opened (one new page, not two). The page stays empty, so the section start
/// takes it back ([`PageBuilder::take_back_break_page`]). Its list label is not drawn.
fn mark_under_break(ctx: &mut Ctx, pb: &mut PageBuilder, p: &Paragraph, block: usize) -> bool {
    let Some(spot) = pb.break_spot else { return false };
    let empty = pb.after_break_mark
        && pb.at_top()
        && pb.notes.is_empty()
        && pb.pages.len() == spot.page + 2
        && pb.pages.last().is_some_and(|pg| pg.items.len() == pb.page_items_start);
    if !empty || !bare_section_mark(pb, p) {
        return false;
    }
    // The break's line where it is now (the page may have been aligned when it was finished).
    let path = Path::top(spot.block);
    let Some(y) = pb.pages.get(spot.page).and_then(|pg| {
        pg.items.iter().rev().find_map(|it| match it {
            Placed::Lines { story: StoryRef::Body, path: at, para, l0, l1, y, .. } if *at == path => item_bottom(*y, para, *l0, *l1),
            _ => None,
        })
    }) else {
        return false;
    };
    let _counted = ctx.next_label(p);
    let pl = ctx.para_labelled(p, spot.w, None, &[], 0.0, None);
    let x = spot.x + mirror_shift(ctx, &pl.rp, spot.number, false);
    let mut items = Vec::new();
    push_para(&mut items, (StoryRef::Body, &[block as u32]), &pl, (0, pl.lines.len()), (x, y), spot.w, Edges::default());
    let (col, line_no) = (pb.col, pb.line_no);
    (pb.col, pb.line_no) = (spot.col, spot.line_no);
    let numbers = line_numbers(ctx, pb, (p, &pl), (0, pl.lines.len()), y);
    pb.col = col;
    if let Some(pg) = pb.pages.get_mut(spot.page) {
        pg.items.extend(items);
        pg.items.extend(numbers);
    }
    if pb.sect.line_numbers.as_ref().is_some_and(|l| l.restart == wordcraft_doc::section::LineNumberRestart::Page) {
        pb.line_no = line_no;
    }
    let rp = &pl.rp;
    pb.prev = Some((rp.style.clone(), rp.contextual_spacing, 0.0, rp.after_auto, None));
    true
}

/// Remove the list label and the line numbers from a mark's lines; optionally keep its other
/// drawing items.
fn strip_mark(page: &mut Page, drawn: usize, keep_others: bool) {
    let tail = page.items.split_off(drawn.min(page.items.len()));
    page.items.extend(tail.into_iter().filter_map(|item| match item {
        Placed::Lines { story, path, para, l0, l1, x, y, turn } if para.label.is_some() => {
            let mut bare = (*para).clone();
            bare.label = None;
            Some(Placed::Lines { story, path, para: Arc::new(bare), l0, l1, x, y, turn })
        }
        Placed::Lines { story, .. } if story == DECOR_STORY => None,
        line @ Placed::Lines { .. } => Some(line),
        other => keep_others.then_some(other),
    }));
}

/// How many times one body paragraph is laid out again for the page numbers of the later pages
/// it runs onto (#1352).
const MAX_PAGE_RELAYS: usize = 64;

/// Run `f`, a layout of a paragraph again, with the automatic equation numbers it counted from
/// (`eq_start`) the first time, and leave the count where it was: laying it out again doesn't
/// count its numbered equations twice.
pub(crate) fn again<T>(ctx: &mut Ctx, eq_start: u32, f: impl FnOnce(&mut Ctx) -> T) -> T {
    let now = std::mem::replace(&mut ctx.eq_count, eq_start);
    let out = f(ctx);
    ctx.eq_count = now;
    out
}

/// How many times one body paragraph's lines are broken again for the wrap areas of the later
/// columns and pages it runs onto (#1374).
const MAX_WRAP_RELAYS: usize = 64;

/// How many times one body paragraph's lines are broken again for the width of a later column
/// it overflows into (#2382). Bounded, so a section of thousands of tiny unequal columns lays a
/// paragraph out at most this many more times.
const MAX_WIDTH_RELAYS: usize = 64;

/// How far down and right a strip keeping a paragraph's lines inside a narrower column reaches
/// (paragraph coordinates): past any line.
const STRIP_END: f32 = 1.0e9;

/// The most paragraphs of a keep-with-next chain measured ahead of its first one (a chain that
/// fits on a page has far fewer; the bound keeps the cost of measuring it linear).
const MAX_CHAIN_AHEAD: usize = 256;

/// Run `f` with `map` as the field context's page map (`FieldCtx::page_from`), then take it back.
fn with_page_map<T>(ctx: &mut Ctx, map: &mut Vec<(usize, u32)>, f: impl FnOnce(&mut Ctx) -> T) -> T {
    ctx.fields.page_from = std::mem::take(map);
    let out = f(ctx);
    *map = std::mem::take(&mut ctx.fields.page_from);
    out
}

/// The room for a paragraph's top and bottom borders; those of a group joined in one box are
/// drawn by its first and last paragraph.
#[derive(Clone, Copy)]
struct Rooms {
    /// Joined to the paragraph above (and placed after it in the same page or column), and to
    /// the one below.
    above: bool,
    below: bool,
    /// The room above its first line: the top border's, or under the paragraph above in its
    /// group the between border's (`between`).
    top: f32,
    between: bool,
    bottom: f32,
    /// Joined to the paragraph above in the document, wherever that one was placed.
    grouped: bool,
    /// The room above its first line starting a page or column: a group ends with its page or
    /// column (Word), so a member starting one takes its own top border.
    lone_top: f32,
}

impl Rooms {
    fn of(ctx: &Ctx, pb: &PageBuilder, block: usize, pl: &ParaLayout) -> Self {
        let above = joined((ctx.doc, &ctx.styles), &ctx.doc.body, block, block.checked_sub(1), None);
        let below = joined((ctx.doc, &ctx.styles), &ctx.doc.body, block, Some(block + 1), None);
        let (group, lone) = (Edges::grouped(pl, above, below), Edges::grouped(pl, false, below));
        let rooms = Rooms { above, below, top: group.top, between: group.between, bottom: group.bottom, grouped: above, lone_top: lone.top };
        rooms.here(pb)
    }

    /// The rooms where the flow is now: a member of a group whose paragraph above ended on
    /// another page or column starts a group of its own there.
    fn here(self, pb: &PageBuilder) -> Self {
        let under = self.grouped && pb.para_end.is_some_and(|(page, col, _)| (page, col) == (pb.pages.len(), pb.col));
        if under { self } else { Rooms { above: false, top: self.lone_top, between: false, ..self } }
    }
}

/// The lines of a paragraph that go on one page, and what goes with them.
struct Fit {
    /// The end of the lines (exclusive).
    l1: usize,
    /// How the last line ends, if it forces a break.
    forced: Option<LineEnd>,
    /// A page break followed only by the paragraph mark: the mark's (empty) line stays on this
    /// page with the break, so nothing of the paragraph goes to the next page (Word).
    mark_with_break: bool,
    /// The empty mark closing a section before a new page stays on a full page without room for
    /// it: the footnotes are placed as if it weren't there (Word, #3974).
    mark_over: bool,
    /// The paragraph's second line was left off only because its own top-and-bottom object pushed
    /// it below: right after the first line it would have fit. Orphan control then keeps the first
    /// line here, above the object (Word).
    own_object_stop: bool,
    /// The footnotes referenced on those lines.
    notes: Vec<NoteBox>,
}

/// A body paragraph being placed: its layout and what it was laid out for, which change as it is
/// laid out again for the columns and pages it runs onto.
struct Flow<'a> {
    p: &'a Paragraph,
    block: usize,
    body_top: f32,
    width: f32,
    label: Option<(String, Level)>,
    /// Its numbering instance when it shows a label.
    list: Option<u32>,
    /// Where it was expected to start; floats anchored here are placed again if it starts elsewhere.
    guess: f32,
    /// The space before it that its layout (`pl`) was broken with: the declared space before
    /// until the flow settles what it really lays out, then that, so a later relay keeps a
    /// Top-and-Bottom object in it pushing the first line to the same place.
    space_applied: f32,
    excl_mark: usize,
    /// Where its automatic equation numbers start: each layout of it again counts from here.
    eq_start: u32,
    float_rects: HashMap<usize, AnchoredFloat>,
    pl: Arc<ParaLayout>,
    rel: Vec<para::Exclusion>,
    /// The page its fields were laid out for, and the width (of the column its lines from `l0` are
    /// broken for).
    laid_page: u32,
    laid_width: f32,
    /// The width `pl` was laid out at: wider than `laid_width` when some of its lines were broken
    /// for a narrower column than another, kept inside it by `strips` (#2382).
    lay_w: f32,
    /// Areas on the right of the lines of the columns narrower than `lay_w` the paragraph runs
    /// through: each keeps the lines beside it as narrow as their column (#2382).
    strips: Vec<para::Exclusion>,
    /// The anchor paragraph's top (above its space before) the floats were placed from.
    anchor_y: f32,
    /// The pages this paragraph's fields are on after its first (`FieldCtx::page_from`), kept here
    /// and lent to the field context only while this paragraph itself is laid out, so footnotes,
    /// text boxes and headers laid out in between never see it (#1352).
    page_map: Vec<(usize, u32)>,
    /// How many times it was laid out again for a later page (bounded: a paragraph over hundreds
    /// of pages keeps the last number it got), and for the wrap areas of a later column (#1374).
    page_relays: usize,
    wrap_relays: usize,
    /// How many times its lines were broken again for the width of a later column (#2382).
    width_relays: usize,
    /// Whether the paragraph still starts at its own first line: a relay that resumes it in
    /// another column clears this, so a resumed piece is never the paragraph's first, even when
    /// it holds line 0, and places no floating objects again (#2382).
    first_piece: bool,
    /// The first line not placed yet.
    l0: usize,
    /// Its floats anchored on a later page or column than its first piece (#4250).
    late: LateFloats,
    /// Whether the floats past the first piece were checked ([`Flow::recheck_late`]), and those
    /// it held back.
    rechecked: bool,
    forced: Vec<usize>,
    /// The space before it at the top of the piece being placed (a paragraph starting with a page
    /// break has it on the new page): late floats there are positioned from above it.
    space_here: f32,
    /// The paragraph ended with a column break whose line took the anchors after it
    /// ([`Flow::ends_page`]): its space after stays in the column it ended in.
    ended_in_column: bool,
    /// The column (page count, column) and y where the text before it ended, above its space
    /// before, the space before laid out below it, and the column's content bottom then: a first
    /// line holding only a column break ends its column there, its space before going on to the
    /// next column.
    text_end: Option<((usize, usize), f32, f32, f32)>,
}

impl<'a> Flow<'a> {
    /// [`PageBuilder::fresh`] for this paragraph's text, which its negative indents take past the
    /// column's edges: the first line's indent while it is still to place, the other lines'
    /// indent while lines after the first are, on the physical sides the paragraph's direction
    /// puts them.
    fn fresh(&self, pb: &PageBuilder) -> bool {
        let rp = &self.pl.rp;
        let first = rp.indent_left + rp.indent_first;
        let leading = match (self.l0 == 0, self.pl.lines.len() > 1) {
            (true, true) => rp.indent_left.min(first),
            (true, false) => first,
            (false, _) => rp.indent_left,
        };
        let (leading, trailing) = ((-leading).max(0.0), (-rp.indent_right).max(0.0));
        pb.fresh_reaching(if rp.bidi { (trailing, leading) } else { (leading, trailing) })
    }
    fn new(ctx: &mut Ctx, pb: &mut PageBuilder, p: &'a Paragraph, (block, body_top): (usize, f32)) -> Self {
        let width = pb.col_w();
        // Floating objects anchored here join the page's wrap areas before the text is laid out; if
        // the paragraph then starts somewhere else (another column or page, or contextual spacing
        // drops its space before), they are placed again there.
        let space_before = ctx.body_space_before(&p.props);
        let excl_mark = pb.excl.len();
        let guess = pb.y + space_before;
        let label = ctx.next_label(p);
        let list = (!crate::ctx::deleted_away(ctx.doc, ctx.hide_deleted, p)).then(|| ctx.list_num(p)).flatten();
        let eq_start = ctx.eq_count;
        let (float_rects, pl, rel, late) =
            anchor_floats(ctx, pb, FloatAnchor { p, block, y0: guess, before: space_before, excl_mark, label: &label, place: true }, &[]);
        Flow {
            p,
            block,
            body_top,
            width,
            label,
            list,
            guess,
            space_applied: space_before,
            excl_mark,
            eq_start,
            float_rects,
            pl,
            rel,
            laid_page: pb.number,
            laid_width: pb.col_w(),
            lay_w: pb.col_w(),
            strips: Vec::new(),
            anchor_y: pb.y,
            page_map: Vec::new(),
            page_relays: 0,
            wrap_relays: 0,
            width_relays: 0,
            first_piece: true,
            l0: 0,
            late: LateFloats::new(&late, split_mark(&ctx.doc.settings)),
            rechecked: false,
            forced: Vec::new(),
            space_here: 0.0,
            ended_in_column: false,
            text_end: None,
        }
    }

    fn n(&self) -> usize {
        self.pl.lines.len()
    }

    /// Place the floats and lay the paragraph out again from `y0`, `before` the space before it,
    /// leaving those in `force` for a later piece.
    fn reanchor(&mut self, ctx: &mut Ctx, pb: &mut PageBuilder, (y0, before): (f32, f32), force: &[usize]) {
        let (rects, pl, rel, late) = again(ctx, self.eq_start, |ctx| {
            anchor_floats(
                ctx,
                pb,
                FloatAnchor { p: self.p, block: self.block, y0, before, excl_mark: self.excl_mark, label: &self.label, place: true },
                force,
            )
        });
        (self.float_rects, self.pl, self.rel) = (rects, pl, rel);
        self.late = LateFloats::new(&late, split_mark(&ctx.doc.settings));
        self.space_applied = before;
        (self.laid_page, self.laid_width, self.lay_w) = (pb.number, pb.col_w(), pb.col_w());
        self.strips.clear();
    }

    /// Lay the paragraph out again around the wrap areas `rel` (and its lines' strips for a
    /// narrower column), with its fields on their pages.
    fn relay(&mut self, ctx: &mut Ctx, rel: &[para::Exclusion]) -> Arc<ParaLayout> {
        let width = self.lay_w;
        if self.strips.is_empty() {
            return self.relay_at(ctx, width, rel);
        }
        let areas = [rel, self.strips.as_slice()].concat();
        self.relay_at(ctx, width, &areas)
    }

    /// The space before the paragraph, after the one between it and the previous paragraph is
    /// settled: same-style contextual spacing removes it, or subtracts the previous paragraph's
    /// after-space from the merged gap (ISO/IEC 29500-1 §17.3.1.9).
    fn gap_before(&self, ctx: &Ctx, pb: &mut PageBuilder, broke_before: bool) -> f32 {
        let mut before = self.pl.rp.space_before;
        let prev_para = pb.prev.clone();
        // At the top of a page, measured in Word for Windows: no space before after a paragraph that
        // ended with a page break, nor (from Word 2013's layout, compatibility mode 15) for a page
        // break before; a section break or, in older modes, a page break before keeps it.
        let after_break_mark = std::mem::take(&mut pb.after_break_mark);
        // The top of a continuous section mid-page right under the paragraph above: the gap between
        // them is settled as anywhere else (Word: same-style contextual spacing drops it).
        let under_prev = pb.at_top() && !pb.at_page_top() && pb.col == 0 && pb.prev_at_top;
        if pb.at_top() && (after_break_mark || (broke_before && ctx.doc.settings.compat_mode >= 15)) {
            before = 0.0;
        } else if pb.at_top()
            && !under_prev
            && !ctx.doc.settings.sum_paragraph_spacing
            && let Some((_, _, after, _, _)) = &prev_para
        {
            // After a page break before or a section break the space between the paragraphs is
            // still counted as one: the previous paragraph's space after (left on its page) comes
            // off the space before here (Word: 24 pt before after 10 pt after leaves 14 pt).
            before = (before - after.max(0.0)).max(0.0);
        }
        if let Some(prev) = pb.prev.take()
            && (!pb.at_top() || under_prev)
        {
            before = self.merge_gap(ctx, pb, before, prev);
            // The space after above came off: the section, and its lines between columns, start
            // that much higher, every column of it.
            if under_prev && pb.y < pb.top {
                // Balanced columns end as far below the new top, or at the page bottom if nearer
                // (a mark being placed with no bottom stays as it is).
                if let Some((page, h)) = pb.balance
                    && page + 1 == pb.pages.len()
                    && pb.bottom <= pb.top + h + 0.01
                {
                    pb.bottom = pb.bottom.min(pb.y + h);
                }
                (pb.top, pb.max_y) = (pb.y, pb.y);
                pb.open_column_lines(self.block);
            }
        }
        // Automatic spacing: none at the top of the document.
        if self.pl.rp.before_auto && self.block == 0 {
            before = 0.0;
        }
        // An empty paragraph after a document's leading table, placed floating on this page, has no
        // space before (Word's PDFs: 0 pt and 12 pt before put the text after it at the same place).
        // Only that shape is observed: later pages and columns keep theirs.
        if self.block == 1
            && self.fresh(pb)
            && !pb.web
            && pb.pages.last().is_some_and(|pg| pg.float_tables.contains(&Path::top(0)))
            && only_markers(self.p, 0..self.p.text.len())
        {
            before = 0.0;
        }
        before
    }

    /// `before`, the space before the paragraph, with the previous paragraph (`prev`) taken into account.
    fn merge_gap(&self, ctx: &Ctx, pb: &mut PageBuilder, before: f32, prev: (String, bool, f32, bool, Option<u32>)) -> f32 {
        let (after, before) = paragraph_gap(ctx, before, &self.pl.rp, self.list, &prev);
        // What the rules take off the space after above comes off the flow.
        pb.y -= prev.2 - after;
        before
    }

    /// Keep lines together: if it doesn't fit but would on an empty column, move it. Keep with
    /// next alone moves a paragraph only when it would fit here by itself (Word for Windows): one
    /// that doesn't breaks as usual, its last lines going over with the next paragraph. Returns
    /// the space before applied (`before`, or what is left of it at the top of the next column).
    fn keep_together(&self, ctx: &mut Ctx, pb: &mut PageBuilder, rooms: Rooms, before: f32) -> f32 {
        // A terminal page-break mark stays with the break and draws no bottom border there.
        let break_mark = !pb.web && ends_in_break_mark(self.p, &self.pl);
        let height = self.pl.height + rooms.top + if break_mark { 0.0 } else { rooms.bottom };
        // A chain of kept paragraphs too long for an empty column flows like ordinary
        // paragraphs, breaking at each column end (Word). A kept paragraph with nothing above it
        // on the page (only its own space before) never moves for keep with next: Word leaves it
        // there and the next paragraph breaks as usual.
        // Balancing from Word 2013's layout keeps it with the next one there too (#6821).
        let at_top = pb.y - before.max(0.0) <= pb.top + 0.01 && pb.top <= pb.page_top + 0.01 && !Self::strict_widow_control(ctx, pb);
        // A kept paragraph holding a page or column break keeps nothing with the next one (Word):
        // the text after the break already starts a fresh page or column, with nothing above it
        // to move away from, and moving it would leave the page its break opens without text.
        // With text after the break, keep lines doesn't move it either (the break splits it
        // anyway); a break at its end still keeps the lines before it together.
        let has_break = holds_break(&self.pl);
        if text_after_break(self.p, &self.pl) {
            return before;
        }
        // A paragraph closing a section that the next one starts on a new page keeps with
        // nothing: what follows is not on this page (Word ignores Keep with next there; measured
        // for a next-page break, odd and even by analogy).
        let closes_page = pb.next_starts_page && self.p.section.is_some();
        let keep_next = self.pl.rp.keep_next && !closes_page && !at_top && !has_break && !self.long_keep_chain(ctx, pb, height);
        let rp = &self.pl.rp;
        // It fits by itself where its last line does, that line's leading past its text in the bottom
        // margin (Word moves a kept double-spaced caption whose text ends above the margin).
        let last = self.pl.lines.len().saturating_sub(1);
        let own = self.pl.lines.last().map_or(height, |l| height - l.height + fit_height(pb, &self.pl, last, pb.notes.is_empty()));
        if !(rp.keep_lines || (keep_next && pb.y + own <= pb.bottom + 0.01)) {
            return before;
        }
        // The last line counted may leave its leading in the bottom margin, as `fit_height` lets
        // it when that line is placed: this paragraph's own, or that of the last line kept with
        // it. Not when this paragraph brings a footnote: placed, it puts the note area under the
        // lines that follow, which then need their whole height.
        let free = pb.notes.is_empty() && (pb.web || !has_lookahead_footnote(ctx.doc, self.p, &self.pl, self.pl.lines.len().saturating_sub(1)));
        let at_margin = free && pb.bottom >= pb.sect.page_h - pb.sect.margin_bottom.abs() - 0.01;
        let own_leading = match self.pl.lines.last() {
            Some(l) if break_mark || rooms.bottom <= 0.0 => l.height - fit_height(pb, &self.pl, last, free),
            _ => 0.0,
        };
        let next = ctx.next_shown(self.block).and_then(|b| ctx.doc.body.get(b)).is_some();
        // Kept with an inline table: it stays only when the table can begin below it here, and
        // moves on with it otherwise, even before a first row that can't split and is taller
        // than a page (Word for Mac, synthetic controls).
        let table_starts = if keep_next {
            let start = pb.y + height + space_after_kept(ctx, self.block, rp, self.list);
            let doc = ctx.doc;
            match ctx.next_shown(self.block).and_then(|b| doc.body.get(b).map(|t| (b, t))) {
                Some((b, t)) => match &**t {
                    Block::Table(t) => super::table_flow::kept_table_can_start(ctx, pb, t, b, start, self.body_top),
                    _ => None,
                },
                None => None,
            }
        } else {
            None
        };
        if let Some(starts) = table_starts {
            if !starts && (!self.fresh(pb) || Self::strict_widow_control(ctx, pb)) && height <= pb.next_room(self.body_top) {
                pb.advance(self.block, self.body_top);
                pb.y += rp.space_before.min(0.0);
                return rp.space_before.min(0.0);
            }
            if !rp.keep_lines || pb.y + height <= pb.bottom + 0.01 {
                return before;
            }
        }
        let need = if keep_next && next && table_starts.is_none() {
            // With the table rows a kept paragraph moves with; when those cannot fit on an empty
            // column with it, the fixed start of the table, as before. The kept paragraph's space
            // after counts as placement leaves it before a paragraph (merged with the next one's
            // space before, or dropped by contextual or automatic list spacing): from Word 2013's
            // layout (compatibility mode 15; measured in Word for Mac) and, in every mode, on a
            // page with footnotes referenced on it. Below mode 15 a page without notes, or with
            // only the rest of a note continued from the page before (which gives way to the text
            // and goes on to the next page), leaves it out (a Word 97-2003 file with 12 pt after
            // its paragraphs fits on a page what counting it would move).
            let room = pb.next_room(self.body_top);
            let own_notes = pb.notes.iter().any(|n| !n.cont);
            let counts_after = own_notes || ctx.doc.settings.compat_mode >= wordcraft_doc::COMPAT_MODE_CURRENT;
            let above = (rp.style.clone(), rp.contextual_spacing, rp.space_after, rp.after_auto, self.list);
            let above = counts_after.then_some(&above);
            let ahead = Ahead { width: self.width, new_page: pb.next_starts_page, page: Some(room), web: pb.web };
            let (rows, leading) = next_first_line(ctx, self.block, &mut ctx.counters.clone(), ahead, above);
            let (rows, leading) = if height + rows <= room + 0.01 {
                (rows, leading)
            } else {
                next_first_line(ctx, self.block, &mut ctx.counters.clone(), Ahead { page: None, ..ahead }, above)
            };
            height + rows - if at_margin { leading } else { 0.0 }
        } else {
            // Nothing after it to keep with: its own last line's leading may go into the margin.
            height - own_leading
        };
        // (Against the whole column: balanced columns grow to hold it.)
        // With the 0.01 pt of slack the other fit checks take. Balancing from Word 2013's layout
        // keeps the lines and the next paragraph together at the top of a column too (#6821).
        // There it starts its border group anew, with its own top border (`lone_top`).
        let there = need + rooms.lone_top - rooms.top;
        if pb.y + need > pb.bottom + 0.01 && (!self.fresh(pb) || Self::strict_widow_control(ctx, pb)) && there <= pb.next_room(self.body_top) {
            pb.advance(self.block, self.body_top);
            pb.y += rp.space_before.min(0.0);
            return rp.space_before.min(0.0);
        }
        before
    }

    /// Whether the keep-with-next chain this paragraph belongs to (the run of kept body
    /// paragraphs and the room the paragraph after it needs to start), measured from its first
    /// paragraph, would not fit in an empty column. Measured once a chain (and only until it is
    /// known not to fit), so layout stays linear in the number of paragraphs.
    fn long_keep_chain(&self, ctx: &mut Ctx, pb: &PageBuilder, height: f32) -> bool {
        let room = pb.next_room(self.body_top);
        let b = self.block;
        let start = match ctx.keep_chain {
            Some((start, last, _, _)) if start <= b && b <= last.saturating_add(1) => start,
            _ => {
                let mut start = b;
                while start > 0 && kept_para(ctx.doc, start - 1) {
                    start -= 1;
                }
                start
            }
        };
        if let Some((s, last, r, long)) = ctx.keep_chain
            && s == start
            && (r - room).abs() < 0.01
        {
            ctx.keep_chain = Some((s, last.max(b), r, long));
            return long;
        }
        let mut counters = ctx.counters.clone();
        let mut total = 0.0;
        let mut link = start;
        // The paragraph above the next link, for the gap between them as placement merges it
        // (#6593): summing both spaces of each gap took a chain that fits for one too long.
        let mut above: Option<PrevSpacing> = None;
        let long = loop {
            if link == b {
                total += height + above.as_ref().map_or(0.0, |a| gap_into(ctx, a, &self.pl.rp, self.list));
                above = Some(spacing_of(&self.pl.rp, self.list));
            } else {
                match chain_link(ctx, link, self.width, &mut counters, above.as_ref()) {
                    // A link holding a page or column break ends the chain there.
                    Some((h, None)) => break total + h > room + 0.01,
                    Some((h, Some(spacing))) => {
                        total += h;
                        above = Some(spacing);
                    }
                    None => break false,
                }
            }
            if total > room + 0.01 {
                break true;
            }
            if !kept_para(ctx.doc, link + 1) {
                let ahead = Ahead { width: self.width, new_page: pb.next_starts_page, page: None, web: pb.web };
                total += next_first_line(ctx, link, &mut counters, ahead, above.as_ref()).0;
                break total > room + 0.01;
            }
            link += 1;
        };
        ctx.keep_chain = Some((start, b, room, long));
        long
    }

    /// Balancing from Word 2013's layout, a paragraph that was moved to the top of a column by
    /// the lines before it (not by `keep_together`) keeps its lines, or itself with the next
    /// paragraph, together there too: asks again, and places the paragraph's floats again where it
    /// ends up (#6821).
    fn keep_again(&mut self, ctx: &mut Ctx, pb: &mut PageBuilder, rooms: Rooms) {
        while self.l0 == 0 && (self.pl.rp.keep_lines || self.pl.rp.keep_next) && self.fresh(pb) && Self::strict_widow_control(ctx, pb) {
            let (col, pages) = (pb.col, pb.pages.len());
            let before = self.keep_together(ctx, pb, rooms, 0.0);
            if (pb.col, pb.pages.len()) == (col, pages) {
                break;
            }
            // Reflow before testing the new column: wraps can change the paragraph's height.
            let y0 = pb.y;
            self.reanchor(ctx, pb, (y0, before), &[]);
            self.anchor_y = y0 - before;
            (self.rechecked, self.forced) = (false, Vec::new());
        }
    }

    /// The lines going into a new column (or page) were broken around the wrap areas where the
    /// paragraph started: break them again around this column's (the lines before stay as they
    /// were, and so do the paragraph's own floating objects), when they differ (#1374).
    fn relay_wrap(&mut self, ctx: &mut Ctx, pb: &mut PageBuilder) {
        if self.l0 == 0 || pb.web || self.wrap_relays >= MAX_WRAP_RELAYS {
            return;
        }
        let Some((resume, t)) = self.pl.lines.get(self.l0).map(|l| (l.start, l.top)) else { return };
        let here = continued_exclusions(&self.rel, &body_wraps(ctx, pb), pb.col_x(), pb.y, t, self.laid_width, true);
        if here == self.rel {
            return;
        }
        self.wrap_relays += 1;
        ctx.fields.page = self.laid_page;
        #[cfg(test)]
        WRAP_RELAYS.with(|c| c.set(c.get() + 1));
        let relaid = self.relay(ctx, &here);
        // Only if the rest still starts at the same line, at the same height (an outline
        // reaching above it could move the lines before down, and the column's areas with them),
        // or lower, pushed down by an area covering the column's top, with the lines before
        // exactly as placed (Word starts the continued lines below it, as a paragraph starting
        // there would be).
        let Some(k) = relaid.lines.iter().position(|l| l.start == resume) else { return };
        let Some(top) = relaid.lines.get(k).map(|l| l.top) else { return };
        let drop = top - t;
        if drop.abs() < 0.01 {
            (self.pl, self.rel, self.l0) = (relaid, here, k);
            self.first_piece = false;
        } else if drop > 0.0 && k == self.l0 && same_lines(&self.pl, &relaid, k) {
            (self.pl, self.rel, self.l0) = (relaid, here, k);
            self.first_piece = false;
            // The lines from the resume point are placed from where the new break puts them.
            pb.y += drop;
        }
    }

    /// The lines going into a column of another width are broken again for that column (#2382):
    /// a paragraph overflowing a narrow column into a wide one (or the other way) keeps the width
    /// of the column it started in otherwise, and its lines run a word or two wide of the column
    /// they are in. Like the lines after a column break (#934), which are broken again for the
    /// column they land in. Equal columns lay nothing out again.
    fn relay_width(&mut self, ctx: &mut Ctx, pb: &mut PageBuilder) {
        if self.l0 == 0 || pb.web || self.width_relays >= MAX_WIDTH_RELAYS || (pb.col_w() - self.laid_width).abs() <= 0.5 {
            return;
        }
        let Some((resume, t)) = self.pl.lines.get(self.l0).map(|l| (l.start, l.top)) else { return };
        self.width_relays += 1;
        ctx.fields.page = self.laid_page;
        #[cfg(test)]
        WIDTH_RELAYS.with(|c| c.set(c.get() + 1));
        let width_now = pb.col_w();
        let wraps = body_wraps(ctx, pb);
        if self.relay_from_resume(ctx, pb, &wraps, (resume, t), width_now) {
            return;
        }
        // The areas of the column the text is laid out again for are read as paragraph heights
        // from the top of the line the relay resumes at. The new width usually moves that line
        // (fewer lines come before it), so, when there are areas to place and the relaid line's
        // top says they sit elsewhere, they are read from the top it got and the lines laid out
        // again for them; a top that still moves keeps the lines as they are.
        let mut offset = t;
        let mut here = continued_exclusions(&self.rel, &wraps, pb.col_x(), pb.y, offset, width_now, false);
        let mut relayed = resume_relaid(&self.relay_at(ctx, width_now, &here), resume);
        let moved = relayed.as_ref().and_then(|(k, r)| r.lines.get(*k)).map(|l| l.top);
        if let Some(t1) = moved
            && (t1 - offset).abs() > 0.01
            && !here.is_empty()
        {
            offset = t1;
            here = continued_exclusions(&self.rel, &wraps, pb.col_x(), pb.y, offset, width_now, false);
            relayed = match resume_relaid(&self.relay_at(ctx, width_now, &here), resume) {
                Some((k, r)) if r.lines.get(k).is_some_and(|l| (l.top - offset).abs() < 0.01) => Some((k, r)),
                _ => None,
            };
        }
        if let Some((k, relaid)) = relayed {
            (self.pl, self.rel, self.l0) = (relaid, here, k);
            (self.laid_width, self.lay_w) = (width_now, width_now);
            self.strips.clear();
            self.first_piece = false;
        }
    }

    /// The width relay that goes on with the paragraph from the resume: the lines before it stay
    /// as they are, and the text from the resume on is broken for the new column from there, as
    /// Word goes on with the paragraph in it. The paragraph is laid out at the wider of the width
    /// it had and the new column's, with strips on the right: one beside the lines before the
    /// resume keeps them as they were (into a wider column), one from the resume's top down keeps
    /// the rest as narrow as the new column (into a narrower one). (Laying the whole paragraph out
    /// at the new width cuts the line the resume falls in, and its tail opens the column as a
    /// short line: the column holds a line less than in Word, which can push the text after it
    /// onto another page, or make a balanced continuous section's last page taller.) A justified
    /// paragraph going into a wider column takes the tail cut ([`resume_relaid`]), whose tail
    /// keeps natural spacing. False when this doesn't apply or the lines don't come out so (a
    /// right-to-left paragraph, Keep lines together's restart around areas below compatibility
    /// mode 15, a word too wide for the column); the paragraph is then laid out at the new width.
    fn relay_from_resume(&mut self, ctx: &mut Ctx, pb: &PageBuilder, wraps: &[WrapArea], (resume, t): (usize, f32), width_now: f32) -> bool {
        let rp = &self.pl.rp;
        let keep_restart = rp.keep_lines && ctx.doc.settings.compat_mode < wordcraft_doc::COMPAT_MODE_CURRENT;
        let justified = matches!(rp.align, Align::Justify | Align::Distribute);
        let wider = width_now > self.lay_w + 0.5;
        if (wider && justified) || rp.bidi || keep_restart || !t.is_finite() {
            return false;
        }
        let strip = |top: f32, bottom: f32, left: f32| para::Exclusion {
            top,
            bottom,
            left,
            right: STRIP_END,
            top_bottom: false,
            contour: None,
            side: WrapText::Left,
            table: false,
            tight: false,
            frame: false,
        };
        // The strips of the columns the lines before the resume are in end at it.
        let mut strips: Vec<para::Exclusion> =
            self.strips.iter().filter(|e| e.top < t).map(|e| para::Exclusion { bottom: e.bottom.min(t), ..e.clone() }).collect();
        let width = self.lay_w.max(width_now);
        if wider {
            strips.push(strip(-STRIP_END, t, self.lay_w - rp.indent_right));
        }
        if width_now < width - 0.5 {
            strips.push(strip(t, STRIP_END, width_now - rp.indent_right));
        }
        let here = continued_exclusions(&self.rel, wraps, pb.col_x(), pb.y, t, width_now, true);
        let areas = [here.as_slice(), strips.as_slice()].concat();
        let relaid = self.relay_at(ctx, width, &areas);
        let k = self.l0;
        // The lines before the resume as placed, and the rest from it on one under another (a
        // word too wide for the strip's side would send its line below the strip, far down).
        let rest = relaid.lines.get(k..).unwrap_or_default();
        let unbroken = rest.first().is_some_and(|l| l.start == resume && (l.top - t).abs() < 0.01)
            && rest.iter().all(|l| l.top.is_finite() && l.top < STRIP_END / 2.0)
            && rest.windows(2).all(|w| match w {
                [a, b] => b.top >= a.top - 0.01,
                _ => true,
            });
        if !unbroken || !same_lines(&self.pl, &relaid, k) {
            return false;
        }
        (self.pl, self.rel, self.strips) = (relaid, here, strips);
        (self.laid_width, self.lay_w) = (width_now, width);
        self.first_piece = false;
        true
    }

    /// Lay the paragraph out again for `width` around the wrap areas `rel`, with its fields on
    /// their pages.
    fn relay_at(&mut self, ctx: &mut Ctx, width: f32, rel: &[para::Exclusion]) -> Arc<ParaLayout> {
        let (p, eq_start, label, space_before) = (self.p, self.eq_start, &self.label, self.space_applied);
        with_page_map(ctx, &mut self.page_map, |ctx| again(ctx, eq_start, |ctx| ctx.para_labelled(p, width, None, rel, space_before, label.clone())))
    }

    /// Page fields in the lines going onto a new page show that page's number: lay the
    /// paragraph out again with the fields from there on on this page (the lines before stay as
    /// they were, so the line the rest starts with is still there), breaking the rest again for
    /// the new results' widths (#1352). Only a paragraph with page fields pays for this.
    fn relay_pages(&mut self, ctx: &mut Ctx, pb: &PageBuilder) {
        if self.l0 == 0 || !self.pl.has_page_fields || pb.web || self.page_relays >= MAX_PAGE_RELAYS {
            return;
        }
        let Some(resume) = self.pl.lines.get(self.l0).map(|l| l.start) else { return };
        if self.page_map.last().map_or(self.laid_page, |e| e.1) == pb.number || !has_page_number_fields(self.p) {
            return;
        }
        self.page_relays += 1;
        self.page_map.push((resume, pb.number));
        ctx.fields.page = self.laid_page;
        let rel = self.rel.clone();
        let relaid = self.relay(ctx, &rel);
        match relaid.lines.iter().position(|l| l.start == resume) {
            Some(k) => {
                (self.pl, self.l0) = (relaid, k);
                self.first_piece = false;
            }
            None => {
                self.page_map.pop();
            }
        }
    }

    /// The lines from `l0` that go on this page (`lead`: the room above the first line, from a
    /// float pushing it down or its border; `bottom_room`: its bottom border's, which the last
    /// line takes along), with the footnotes on them.
    fn fit_lines(&self, ctx: &mut Ctx, pb: &PageBuilder, notes: &[(usize, u32)], (lead, bottom_room): (f32, f32)) -> Fit {
        let (pl, n, l0) = (&self.pl, self.n(), self.l0);
        let first_top = pl.lines.get(l0).map_or(0.0, |f| f.top);
        let mut fit = Fit { l1: l0, forced: None, mark_with_break: false, mark_over: false, own_object_stop: false, notes: Vec::new() };
        // Worked out only for a last line on a page with notes.
        let mut after_on_page: Option<f32> = None;
        while let Some(l) = pl.lines.get(fit.l1) {
            let line_notes = notes_on_line(ctx, pb, l, notes, &fit.notes);
            let limit = notes_limit(pb, &fit.notes, &line_notes);
            let free = pb.notes.is_empty() && fit.notes.is_empty() && line_notes.is_empty();
            // The last line takes its bottom border's room along: it has to fit on the page too.
            let band = if fit.l1 + 1 == n { bottom_room } else { 0.0 };
            let bottom = pb.y + lead + (l.top + fit_height(pb, pl, fit.l1, free) - first_top) + band;
            // In compatibility mode 15, on a page with footnotes the paragraph's last line keeps
            // its space after clear of the separator (Word): if the space doesn't fit, the line
            // goes to the next page (and, with widow control, one more with it). Before mode 15
            // (RTF, .doc, older DOCX) Word doesn't count it: only the line has to fit above the
            // separator, as on a page without notes, where the space after may run past the
            // bottom margin as usual.
            let keeps_after = ctx.doc.settings.compat_mode >= wordcraft_doc::COMPAT_MODE_CURRENT;
            let tail = if keeps_after && !free && fit.l1 + 1 == n {
                *after_on_page.get_or_insert_with(|| space_after_kept(ctx, self.block, &pl.rp, self.list))
            } else {
                0.0
            };
            let over = bottom + tail > limit + 0.01;
            let split = bottom > limit + 0.01 && notes_split(pb, (&fit.notes, &line_notes), bottom);
            // A later line holding only a page break stays on this page after the lines before it
            // (Word keeps the empty mark there), unless footnotes need the room.
            let late_break = free && l.end == LineEnd::PageBreak && self.only_breaks(l);
            if over && fit.l1 > l0 && !split && !late_break {
                fit.own_object_stop = self.stopped_by_own_object(fit.l1, (pb.y + lead - first_top, limit));
                break;
            }
            // A paragraph's first line pushed down by its own top-and-bottom object goes to the
            // next page with it when the two don't fit, even if the line holds only a break: the
            // object is drawn there, above it, instead of past the page's foot. A line pushed down
            // by an earlier paragraph's object has nothing to move with and stays as before.
            let pushed =
                fit.l1 == 0 && l.top > 0.01 && self.p.objects.iter().any(|o| floating(o).is_some_and(|(_, _, f)| f.wrap == Wrap::TopAndBottom));
            let fresh = self.fresh(pb) && !pb.pinned_room_ahead();
            if over
                && fit.l1 == l0
                && !fresh
                && !split
                && (pushed
                    || !self.stays_at_bottom(pb, l, !free || !crate::floats::split_mark(&ctx.doc.settings))
                    || self.after_hanging_leading(pb, l))
            {
                break;
            }
            // Kept without room and not a break: the empty mark closing the section (#3974). A
            // mark showing a list label draws something, so it keeps the room it takes.
            fit.mark_over |=
                over && fit.l1 == l0 && !fresh && !split && self.label.is_none() && !matches!(l.end, LineEnd::PageBreak | LineEnd::ColumnBreak);
            let mine = fit.notes.len();
            fit.notes.extend(line_notes);
            fit.l1 += 1;
            if self.ends_page(pb, l, &ctx.doc.settings, &mut fit) {
                break;
            }
            if split {
                self.keep_last_line(ctx, pb, &mut fit, notes, (lead, first_top, mine));
                break;
            }
        }
        fit
    }

    /// Whether the paragraph's second line (`l`, with the first line taken alone) is pushed down
    /// past the room left only by the paragraph's own top-and-bottom object: there is a gap above
    /// it, and placed right after the first line it would end within `limit` (`base`: where the
    /// paragraph's line tops are measured from on the page).
    fn stopped_by_own_object(&self, l: usize, (base, limit): (f32, f32)) -> bool {
        if l != 1 || self.l0 != 0 {
            return false;
        }
        let (Some(first), Some(next)) = (self.pl.lines.first(), self.pl.lines.get(1)) else { return false };
        let first_bottom = first.top + first.height;
        let own = self.p.objects.iter().any(|o| floating(o).is_some_and(|(_, _, f)| f.wrap == Wrap::TopAndBottom));
        own && !next.beside && next.top > first_bottom + 0.01 && base + first_bottom + next.height <= limit + 0.01
    }

    /// The line just taken (`fit.l1` is after it) ends the page because its notes overflow
    /// ([`notes_split`]). When only the paragraph's last line is left and widow control would take
    /// this line back to the next page with it, Word keeps the last line here too, if it fits
    /// above the notes that must stay: those of the lines before, whole (or, when this line's
    /// first note starts the page's notes, that note's first piece). This line's notes then give
    /// way to it in the same split at the page's foot ([`PageBuilder::flush_notes`]): whole while
    /// they fit, the first that doesn't split at a line or carried whole, and the last line's own
    /// notes are carried after them. `mine` is where this line's notes start in `fit.notes`.
    fn keep_last_line(&self, ctx: &mut Ctx, pb: &PageBuilder, fit: &mut Fit, notes: &[(usize, u32)], (lead, first_top, mine): (f32, f32, usize)) {
        let (pl, n) = (&self.pl, self.n());
        if pb.web || fit.forced.is_some() || fit.l1 + 1 != n || !pl.rp.widow_control || self.settled_end(ctx, pb, fit).0 >= fit.l1 {
            return;
        }
        let Some(last) = pl.lines.get(fit.l1).filter(|l| !l.beside) else { return };
        let bottom = pb.y + lead + (last.top + fit_height(pb, pl, fit.l1, false) - first_top);
        let kept = fit.notes.get(..mine).unwrap_or(&[]);
        let before: f32 = pb.notes.iter().chain(kept).map(|n| n.h).sum();
        // The page's first note always leaves something on it (`flush_notes`).
        let first = if pb.notes.is_empty() && kept.is_empty() {
            match fit.notes.get(mine) {
                Some(f) => f.first_piece() + pb.seps().notice_h(),
                None => return,
            }
        } else {
            0.0
        };
        let sep = pb.seps().sep_h(pb.notes.first().is_some_and(|n| n.cont));
        if pb.note_floor().max(bottom) + sep + before + first > pb.orig_bottom + 0.01 {
            return;
        }
        let last_notes = notes_on_line(ctx, pb, last, notes, &fit.notes);
        fit.notes.extend(last_notes);
        fit.l1 += 1;
    }

    /// Whether the line (the paragraph's line `l0`) may overflow the page: one holding nothing but
    /// a page or column break, with text after it in the paragraph, stays at the bottom of the
    /// page even when it doesn't fit (it only ends the page, and moving it would leave a blank
    /// page behind it, as in Word), and so does an empty paragraph closing a section before a new
    /// page (measured in Word: it stays on a full page instead of starting one of its own).
    /// Measured in Word: a paragraph of only a page break is an ordinary line, and when its mark's
    /// text doesn't fit it goes to the next page, blank page and all (`moves`). With "Split apart
    /// page break and paragraph mark" on (`w:splitPgBreakAndParaMark`, which Word ignores from
    /// compatibility mode 15) the paragraph stays on the full page, in every mode from 11 to 14,
    /// unless footnotes need the room (measured in Word, `tests::break_line_notes`).
    fn stays_at_bottom(&self, pb: &PageBuilder, l: &para::Line, moves: bool) -> bool {
        let p = self.p;
        let mark_only_after = moves
            && l.end == LineEnd::PageBreak
            && self.pl.lines.get(self.l0 + 1..).is_some_and(|rest| rest.iter().all(|m| only_markers(p, m.start..m.stop)));
        let only_break = matches!(l.end, LineEnd::PageBreak | LineEnd::ColumnBreak) && !mark_only_after && self.only_breaks(l);
        only_break || (pb.next_starts_page && p.section.is_some() && p.text.is_empty())
    }

    /// Whether the paragraph opens with a page break and has more after it (`l` is its first
    /// line), on a page whose last line already hangs its line-spacing leading past the bottom
    /// ([`fit_height`]): the page is over-full, so the paragraph starts on the next page and its
    /// break acts there, leaving that page blank (measured in Word). A paragraph holding only the
    /// break is not affected.
    fn after_hanging_leading(&self, pb: &PageBuilder, l: &para::Line) -> bool {
        let p = self.p;
        self.l0 == 0
            && l.end == LineEnd::PageBreak
            && pb.content_bottom > pb.bottom + 0.01
            && p.text.get(l.start..l.stop).is_some_and(|t| !t.is_empty() && t.chars().all(|c| c == wordcraft_doc::para::PAGE_BREAK))
            && !only_markers(p, l.stop..p.text.len())
    }

    /// Whether the line holds nothing but page and column breaks.
    fn only_breaks(&self, l: &para::Line) -> bool {
        self.p
            .text
            .get(l.start..l.stop)
            .is_some_and(|t| t.chars().all(|c| matches!(c, wordcraft_doc::para::PAGE_BREAK | wordcraft_doc::para::COLUMN_BREAK)))
    }

    /// Whether the line holds nothing but a column break (and zero-width markers or floating
    /// objects' anchors, which take no room in a line) in a document below compatibility mode 15,
    /// where the rest of the paragraph goes to the next column ([`Flow::ends_page`]): the line
    /// adds no height to the column it ends, which is exactly as tall as the text before it
    /// (measured in Word, single and exact line heights). Mode 15 documents were not measured and
    /// keep the line's height; lines holding only a page break are not affected.
    fn takes_no_room(&self, ctx: &Ctx, pb: &PageBuilder, l: &para::Line) -> bool {
        if l.end != LineEnd::ColumnBreak || pb.web || ctx.doc.settings.compat_mode >= 15 {
            return false;
        }
        let p = self.p;
        let Some(text) = p.text.get(l.start..l.stop) else { return false };
        let empty = |i: usize| p.object_at(l.start + i).is_some_and(|o| o.is_marker() || floating(o).is_some());
        text.contains(wordcraft_doc::para::COLUMN_BREAK)
            && text.char_indices().all(|(i, c)| c == wordcraft_doc::para::COLUMN_BREAK || (c == wordcraft_doc::para::OBJ && empty(i)))
    }

    /// Whether the line (just taken, `fit.l1` is after it) forces a break, noted in `fit`.
    fn ends_page(&self, pb: &PageBuilder, l: &para::Line, settings: &wordcraft_doc::Settings, fit: &mut Fit) -> bool {
        if !matches!(l.end, LineEnd::PageBreak | LineEnd::ColumnBreak) || pb.web {
            return false;
        }
        fit.forced = Some(l.end);
        let last = self.pl.lines.get(fit.l1).filter(|_| fit.l1 + 1 == self.n());
        let mark_follows = last.is_some_and(|m| only_markers(self.p, m.start..m.stop));
        // Floating objects anchored (`wp:anchor`) after the break with nothing else but the mark
        // belong to the break's line: they start no line on the next page or column (Word).
        let anchors_follow = last.is_some_and(|m| only_anchors(self.p, m.start..m.stop));
        // A Word 97-2003 document (`splitPgBreakAndParaMark`, below mode 15) puts the mark on the
        // new page instead: an empty line there with the paragraph's spacing (measured in Word).
        // Objects anchored after a `w:br w:type="page"` there go with the mark: they are anchored
        // to its line on the new page (measured in Word); objects positioned from the page or a
        // margin keep the mark with the break, as before (not measured).
        let split = split_mark(settings) && l.end == LineEnd::PageBreak && last.is_none_or(|m| all_go_with_mark(self.p, m.start..m.stop));
        if !split && (anchors_follow || (l.end == LineEnd::PageBreak && mark_follows)) {
            fit.l1 += 1;
            fit.mark_with_break = true;
        }
        true
    }

    /// The end of the lines on this page after widow/orphan control, and keeping the rows beside
    /// floating objects together.
    /// Also says whether, balancing from Word 2013's layout, widow/orphan control alone moved every
    /// line back (the next column has them, #6821).
    fn settled_end(&self, ctx: &Ctx, pb: &PageBuilder, fit: &Fit) -> (usize, bool) {
        let (n, l0, mut l1) = (self.n(), self.l0, fit.l1);
        // Widow/orphan control (2-line minimum at either end). Balancing the columns of a
        // section's last page from Word 2013's layout (compatibility mode 15) applies it at the
        // top of a column too, where moving on is no loss, and never leaves one line of a
        // paragraph that goes on in the next column, even when the paragraph began in an earlier
        // one (#6821).
        let strict = Self::strict_widow_control(ctx, pb);
        // Before it (mode 14), balancing never leaves one line of a paragraph begun in an earlier
        // column of the page in a column with more after it, by a widow fix or otherwise: the
        // columns grow instead. At the first column the last lines of a paragraph begun on the
        // page before keep a widow rather than leave one line there (#6830).
        let legacy = !strict && Self::balancing(pb) && ctx.doc.settings.compat_mode < 15;
        if fit.forced.is_none() && l1 < n && self.pl.rp.widow_control && n >= 2 {
            // A first line that only its own top-and-bottom object keeps from the next one stays
            // above the object, the rest going on (Word).
            if l1 - l0 == 1 && l0 == 0 && (!self.fresh(pb) || strict) && !fit.own_object_stop {
                l1 = l0; // orphan: move the first line to the next page
            } else if n - l1 == 1 && (l1 - l0 >= 3 || (l0 > 0 && l1 - l0 >= 2 && !(legacy && pb.col == 0))) {
                l1 -= 1; // widow: take one more line along
            } else if n - l1 == 1 && l0 == 0 && l1 - l0 == 2 && (!self.fresh(pb) || strict) {
                // Neither split of a three-line paragraph is allowed (two and a widow, or an
                // orphan and two): it moves whole, as in Word.
                l1 = l0;
            }
            // One line of a continued paragraph, with more after it (what was left of two lines
            // after the widow line went along included): the rest moves with it.
            if (strict || (legacy && pb.col > 0)) && l0 > 0 && l1 - l0 == 1 && l1 < n {
                l1 = l0;
            }
        }
        let moved_on = (strict || legacy) && fit.l1 > l0 && l1 == l0;
        // A row (text both sides of a floating object) stays together.
        while l1 > l0 && l1 < n && self.pl.lines.get(l1).is_some_and(|l| l.beside) {
            l1 -= 1;
        }
        (l1, moved_on)
    }

    /// Keep with next for the end of a paragraph begun in an earlier column (#6829): in columns
    /// being balanced, the piece holding its last line must leave room below for the next
    /// paragraph to start (as [`Self::keep_together`] asks of a paragraph's start), or its last
    /// lines (two under widow/orphan control) go over with that paragraph, as in Word. All of
    /// them going over returns `l0`, and the caller moves on even from a column's top: the
    /// balancing pass then runs onto another page and the columns are tried taller. The room
    /// counts the space after the paragraph as placement leaves it (merged with the next one's
    /// space before, or dropped by contextual or list spacing), under the same compatibility rule
    /// as `keep_together`, and a row beside a floating object stays whole. Nothing moves in the
    /// full-height pass that is the balancing's fallback, nor when the paragraph's tail and the
    /// next paragraph's start could not fit a full column.
    fn kept_tail_end(&self, ctx: &mut Ctx, pb: &PageBuilder, rooms: Rooms, fit: &Fit) -> usize {
        let (rp, n, l0) = (&self.pl.rp, self.n(), self.l0);
        // Not in the full-height fallback pass, which must keep the original layout.
        let column = pb.uncapped_bottom() - pb.top;
        let balancing = !pb.relaxed && pb.balance.is_some_and(|(page, h)| page + 1 == pb.pages.len() && h + 0.01 < column);
        if l0 == 0 || fit.l1 < n || fit.forced.is_some() || !rp.keep_next || !balancing || pb.web {
            return fit.l1;
        }
        let Some(next) = ctx.next_shown(self.block).filter(|b| ctx.doc.body.get(*b).is_some()) else { return fit.l1 };
        // The paragraph closing a section (or one whose next shown block is past a section's end,
        // what collapsed headings hide between them): the next paragraph starts below the
        // balanced columns, full width, never in this column, so it asks for no room here
        // (#9206).
        let closes_section = (self.block..next).filter_map(|b| ctx.doc.body.get(b)).any(|b| b.as_para().is_some_and(|p| p.section.is_some()));
        if closes_section {
            return fit.l1;
        }
        let (Some(first), Some(last)) = (self.pl.lines.get(l0), self.pl.lines.last()) else { return fit.l1 };
        let tail = last.top + last.height - first.top + rooms.bottom;
        let room = pb.next_room(self.body_top);
        let own_notes = pb.notes.iter().any(|n| !n.cont);
        let counts_after = own_notes || ctx.doc.settings.compat_mode >= wordcraft_doc::COMPAT_MODE_CURRENT;
        let above = (rp.style.clone(), rp.contextual_spacing, rp.space_after, rp.after_auto, self.list);
        let ahead = Ahead { width: self.width, new_page: pb.next_starts_page, page: Some(room), web: pb.web };
        let (rows, _) = next_first_line(ctx, self.block, &mut ctx.counters.clone(), ahead, counts_after.then_some(&above));
        // A need no column can hold is left alone, as `keep_together` leaves it.
        if pb.y + tail + rows <= pb.bottom + 0.01 || tail + rows > column + 0.01 {
            return fit.l1;
        }
        let mut l1 = n.saturating_sub(if rp.widow_control { 2 } else { 1 }).max(l0);
        // A row (text both sides of a floating object) stays together (`settled_end`).
        while l1 > l0 && self.pl.lines.get(l1).is_some_and(|l| l.beside) {
            l1 -= 1;
        }
        // Nor is one line of the paragraph left here with more after it (`settled_end`).
        if Self::strict_widow_control(ctx, pb) && l1 - l0 == 1 {
            l1 = l0;
        }
        l1
    }

    /// Whether the columns of this page are being balanced (`balance_columns`) and the document
    /// has Word 2013's layout: Word then keeps the lines of a paragraph together that widow or
    /// orphan control would split, at the top of a column as anywhere (#6821). Before compatibility
    /// mode 15 it splits them.
    fn strict_widow_control(ctx: &Ctx, pb: &PageBuilder) -> bool {
        ctx.doc.settings.compat_mode >= 15 && Self::balancing(pb)
    }

    /// Whether the columns of this page are being balanced (`balance_columns`), the rules not
    /// relaxed.
    fn balancing(pb: &PageBuilder) -> bool {
        !pb.relaxed && pb.balance.is_some_and(|(page, _)| page + 1 == pb.pages.len())
    }

    /// Nothing fits on this page: move to the next column or page, and place the floats again
    /// there if this is the paragraph's start.
    fn move_on(&mut self, ctx: &mut Ctx, pb: &mut PageBuilder) {
        pb.advance(self.block, self.body_top);
        if self.l0 == 0 {
            let y0 = pb.y;
            self.reanchor(ctx, pb, (y0, 0.0), &[]);
            self.anchor_y = y0;
            // Its floats are checked again on the new page.
            (self.rechecked, self.forced) = (false, Vec::new());
        }
    }

    /// Whether a `wp:wrapSquare` object this paragraph anchors with its first piece ends past the
    /// page's limit and would fit on the next page: the body's bottom from `compatibilityMode` 15
    /// on, the paper's bottom edge before it (an object may hang into the bottom margin there).
    fn square_float_past(&self, ctx: &Ctx, pb: &PageBuilder) -> bool {
        if self.l0 != 0 || self.float_rects.is_empty() {
            return false;
        }
        let next_top = if pb.col + 1 < pb.cols.len() { pb.top } else { self.body_top };
        let (limit, room) = if ctx.doc.settings.compat_mode >= wordcraft_doc::COMPAT_MODE_CURRENT {
            (pb.bottom, pb.next_room(self.body_top))
        } else {
            (pb.sect.page_h, pb.sect.page_h - next_top)
        };
        square_float_past(self.p, &self.float_rects, self.anchor_y, limit, room)
    }

    /// Before `compatibilityMode` 15 a `wp:wrapSquare` object that would end below the paper is
    /// moved up onto it ([`crate::floats::onto_paper`]). When that leaves the paragraph's first
    /// line no room beside it (the line went below it), the objects are placed again as
    /// positioned, and [`Flow::square_float_past`] decides whether the paragraph moves on.
    fn keep_line_room(&mut self, ctx: &mut Ctx, pb: &mut PageBuilder) {
        if self.l0 != 0 || self.float_rects.is_empty() || ctx.doc.settings.compat_mode >= wordcraft_doc::COMPAT_MODE_CURRENT {
            return;
        }
        let Some(first) = self.pl.lines.first() else { return };
        let line = (pb.y + first.top, first.top > 0.01);
        if no_room_beside_shifted(self.p, &self.float_rects, line, pb.sect.page_h) {
            pb.unshifted = Some(self.block);
            let y0 = pb.y;
            self.reanchor(ctx, pb, (y0, (y0 - self.anchor_y).max(0.0)), &[]);
        }
    }

    /// Put the lines `l0..fit.l1` on the page, with their notes, objects and line numbers.
    fn emit(&mut self, ctx: &mut Ctx, pb: &mut PageBuilder, rooms: Rooms, (lead, fit, notes): (f32, Fit, &[(usize, u32)])) {
        let (l0, l1, n) = (self.l0, fit.l1, self.n());
        let top_here = (l0 == 0 || self.after_page_break(pb)) && !self.top_moves_on(pb, &fit);
        if fit.mark_over && !pb.web {
            pb.mark_floor = Some(pb.note_floor());
        }
        add_notes(pb, fit.notes, notes, self.pl.lines.get(l1.saturating_sub(1)).map_or(0, |l| l.c1));
        // Mirror indents: on a page where the inside indent is on the right, the paragraph's lines
        // (broken for the same width) move over by the indents' difference.
        let x = pb.col_x() + mirror_shift(ctx, &self.pl.rp, pb.number, pb.web);
        let y = pb.y + lead;
        // Notes that no longer fit below the text (a long one, or the rest of one continued from
        // the page before) get what's left under it and continue on the next page.
        if !pb.notes.is_empty()
            && !pb.web
            && !fit.mark_over
            && let Some(placed_bottom) = item_bottom(y, &self.pl, l0, l1)
            && placed_bottom > pb.bottom + 0.01
        {
            // A page break on a line of its own, kept at the foot of a full page, takes no room
            // from the notes: they are placed as if the line were not there (measured in Word),
            // nor does the empty paragraph mark kept with it.
            let lone_break = l1 == l0 + 1 + usize::from(fit.mark_with_break)
                && self.pl.lines.get(l0).is_some_and(|l| l.end == LineEnd::PageBreak && self.only_breaks(l));
            if lone_break {
                pb.mark_floor = Some(pb.note_floor());
            } else {
                pb.bottom = pb.note_floor().max(placed_bottom).min(pb.orig_bottom);
            }
        }
        let mut items = Vec::new();
        let mut edges = Edges {
            top: if top_here { rooms.top } else { 0.0 },
            bottom: if l1 >= n { rooms.bottom } else { 0.0 },
            up: 0.0,
            joined: [l0 == 0 && rooms.above, l1 >= n && rooms.below],
            draw: [top_here && (!rooms.above || rooms.between), l1 >= n && !rooms.below],
            between: l0 == 0 && rooms.between,
        };
        if l0 == 0
            && rooms.above
            && let Some((page, col, end)) = pb.para_end
            && page == pb.pages.len()
            && col == pb.col
        {
            edges.up = (y - edges.top - end).max(0.0);
        }
        // The width of the column this piece is placed in: after a relay to another column it is
        // the destination's, not the width the paragraph started in (#2382), so its shading and
        // borders cover the column the lines are in.
        let col_w = pb.col_w();
        let end = push_para(&mut items, (StoryRef::Body, &[self.block as u32]), &self.pl, (l0, l1), (x, y), col_w, edges);
        // An empty paragraph standing in for one joined away (`crate::join`) is passed over by
        // border groups: the paragraph before it still ends where it did.
        if !crate::join::stand_in(self.p) {
            pb.para_end = Some((pb.pages.len(), pb.col, end));
            // Should the next member of its group start another page or column, the group ends here.
            pb.group_close = if l1 >= n && rooms.below { group_end(&self.pl, x, col_w, end) } else { Vec::new() };
        }
        // Late floats whose anchor line came here after all are placed with these lines.
        self.late.piece = (pb.pages.len(), pb.col);
        if !pb.web && !self.late.placed.is_empty() {
            let top = if l0 == 0 { self.anchor_y } else { y - self.space_here };
            self.place_due(ctx, pb, 0..l1, top);
        }
        self.space_here = 0.0;
        // Pictures, shapes and text boxes in these lines (web view: floats placed by this piece).
        let even = even_gutter_sect(ctx.even_gutter, pb.sect, pb.number);
        let at = ObjFrame {
            page: Some(
                PageFrame { sect: pb.sect, margin_area: None, origin: (0.0, 0.0), number: pb.number, mirror: ctx.mirror }.gutter_moved(even.as_ref()),
            ),
            col: (x, col_w),
            para_y: if pb.web { y } else { self.anchor_y },
            table_chr: None,
            pinned: None,
            late: Some(&self.late),
        };
        let (behind, front) = place_objects(
            ctx,
            &ObjectPlacement {
                story: StoryRef::Body,
                path: &[self.block as u32],
                p: self.p,
                pl: &self.pl,
                lines: (l0, l1),
                origin: (x, y),
                at: &at,
                floats: &self.float_rects,
                first_piece: self.first_piece,
                depth: 0,
            },
        );
        self.late.drew();
        let raised = items.len()..items.len() + front.len();
        items.extend(front);
        // A paragraph mark kept with its page break shares the break's numbered line (Word).
        let numbered_end = if fit.mark_with_break { l1.saturating_sub(1) } else { l1 };
        items.extend(line_numbers(ctx, pb, (self.p, &self.pl), (l0, numbered_end), y));
        add_items(pb, behind, items, raised);
        if let (Some(f), Some(l)) = (self.pl.lines.get(l0), self.pl.lines.get(l1 - 1)) {
            pb.y = if !self.takes_no_room(ctx, pb, l) {
                y + (l.top + l.height - f.top)
            } else if let Some(prev) = l1.checked_sub(2).filter(|k| *k >= l0).and_then(|k| self.pl.lines.get(k)) {
                y + (prev.top + prev.height - f.top)
            } else {
                // The piece is the break's line alone: the column ends where its text did, above
                // the paragraph's space before when this is its first line.
                match self.text_end {
                    Some((at, end, ..)) if l0 == 0 && at == (pb.pages.len(), pb.col) => end.min(pb.y),
                    _ => pb.y,
                }
            };
            pb.content_bottom = pb.content_bottom.max(pb.y);
        }
        self.l0 = l1;
    }

    /// The lines from `l0` go on after a page break in this paragraph: they start the new page
    /// below the paragraph's top border, drawn there (Word).
    fn after_page_break(&self, pb: &PageBuilder) -> bool {
        !pb.web && self.l0.checked_sub(1).and_then(|k| self.pl.lines.get(k)).is_some_and(|l| l.end == LineEnd::PageBreak)
    }

    /// The lines `l0..fit.l1` end at a page break with more of the paragraph's text after it:
    /// its top border goes on to the next page with that text, and this piece shows none (Word).
    /// A break followed only by the paragraph mark keeps the border here.
    fn top_moves_on(&self, pb: &PageBuilder, fit: &Fit) -> bool {
        !pb.web
            && !fit.mark_with_break
            && fit.l1 < self.n()
            && fit.l1.checked_sub(1).and_then(|k| self.pl.lines.get(k)).is_some_and(|l| l.end == LineEnd::PageBreak)
    }

    /// The paragraph has text after its first line (not only its mark, as after a break-only
    /// paragraph whose mark goes to the new page).
    fn text_after_first_line(&self) -> bool {
        self.pl.lines.first().and_then(|l| self.p.text.get(l.stop..)).is_some_and(|t| !t.is_empty())
    }

    /// Start the next page or column if the lines just placed end one, or are not the last.
    fn after_lines(&mut self, ctx: &mut Ctx, pb: &mut PageBuilder, forced: Option<LineEnd>, mark_with_break: bool) {
        let (block, body_top) = (self.block, self.body_top);
        // A paragraph that starts with a page break starts on the new page, its space before
        // there in an RTF or .doc file; a .docx drops it when text follows the break (Word).
        let starts_with_break = self.l0 == 1
            && self.pl.lines.first().is_some_and(|l| {
                self.p.text.get(l.start..l.stop).is_some_and(|t| !t.is_empty() && t.chars().all(|c| c == wordcraft_doc::para::PAGE_BREAK))
            });
        match forced {
            // The new page waits for the continuous section after the closing mark (#2109).
            Some(LineEnd::PageBreak) if mark_with_break && next_section_takes_break_page(ctx, pb, block) => {
                pb.break_pending = true;
                pb.after_break_mark = true;
            }
            Some(LineEnd::PageBreak) if mark_with_break => {
                pb.break_spot = pb.pages.len().checked_sub(1).map(|page| BreakSpot {
                    page,
                    col: pb.col,
                    block,
                    x: pb.col_x(),
                    w: pb.col_w(),
                    number: pb.number,
                    line_no: pb.line_no,
                });
                pb.new_page(block, body_top);
                pb.after_break_mark = true;
            }
            Some(LineEnd::PageBreak)
                if starts_with_break && !pb.web && (ctx.doc.settings.space_before_after_page_break || !self.text_after_first_line()) =>
            {
                pb.new_page(block, body_top);
                self.space_here = self.pl.rp.space_before.max(0.0);
                pb.y += self.space_here;
            }
            Some(LineEnd::PageBreak) => pb.new_page(block, body_top),
            // A paragraph whose first line holds only a column break has its space before at the
            // top of the next column, not in the column the break ends; a column starting the page
            // drops it in Word 2013 layout, as after a page break. The break's line keeps its
            // height in Word 2013 layout and takes no room in older layouts (`takes_no_room`).
            // Only while the paragraph is in the column it started in: one that keep together
            // moved on had its space before dropped there, and keeps the plain break (Word).
            Some(LineEnd::ColumnBreak) if self.opens_with_column_break() && !pb.web && self.started_here(pb) => {
                self.ended_in_column = mark_with_break;
                pb.col_break_page = Some(pb.pages.len().saturating_sub(1));
                let modern = ctx.doc.settings.compat_mode >= wordcraft_doc::COMPAT_MODE_CURRENT;
                if let Some((_, y, gap, content_bottom)) = self.text_end {
                    if modern {
                        pb.y -= gap;
                        pb.content_bottom = content_bottom.max(pb.y);
                    } else {
                        (pb.y, pb.content_bottom) = (y, content_bottom);
                    }
                }
                pb.advance(block, body_top);
                self.rewidth_after_column_break(ctx, pb);
                self.space_here = if modern && pb.at_page_top() { 0.0 } else { self.pl.rp.space_before.max(0.0) };
                pb.y += self.space_here;
            }
            Some(LineEnd::ColumnBreak) => {
                self.ended_in_column = mark_with_break;
                pb.col_break_page = Some(pb.pages.len().saturating_sub(1));
                pb.advance(block, body_top);
                self.rewidth_after_column_break(ctx, pb);
            }
            _ if self.l0 < self.n() => pb.advance(block, body_top),
            _ => {}
        }
    }

    /// Whether the lines placed so far are the first line alone, holding only column breaks.
    fn opens_with_column_break(&self) -> bool {
        self.l0 == 1
            && self.pl.lines.first().is_some_and(|l| {
                self.p.text.get(l.start..l.stop).is_some_and(|t| !t.is_empty() && t.chars().all(|c| c == wordcraft_doc::para::COLUMN_BREAK))
            })
    }

    /// Whether the paragraph is still in the column (page count, column) it started in.
    fn started_here(&self, pb: &PageBuilder) -> bool {
        self.text_end.is_some_and(|(at, ..)| at == (pb.pages.len(), pb.col))
    }

    /// Unequal columns: the text after a column break is broken for its own column's width (Word),
    /// not the width of the column it started in.
    fn rewidth_after_column_break(&mut self, ctx: &mut Ctx, pb: &mut PageBuilder) {
        if (pb.col_w() - self.width).abs() <= 0.5 {
            return;
        }
        let Some(resume) = self.pl.lines.get(self.l0).map(|l| l.start) else { return };
        let y0 = pb.y;
        // The floats were placed and drawn with the first piece: they stay there.
        let (p, block, excl_mark, eq_start, label) = (self.p, self.block, self.excl_mark, self.eq_start, &self.label);
        let (rects, relaid, relaid_rel, _) = with_page_map(ctx, &mut self.page_map, |ctx| {
            again(ctx, eq_start, |ctx| anchor_floats(ctx, pb, FloatAnchor { p, block, y0, before: 0.0, excl_mark, label, place: false }, &[]))
        });
        if let Some(k) = relaid.lines.iter().position(|l| l.start == resume) {
            (self.float_rects, self.pl, self.rel) = (rects, relaid, relaid_rel);
            (self.laid_page, self.laid_width, self.lay_w) = (pb.number, pb.col_w(), pb.col_w());
            self.strips.clear();
            self.anchor_y = y0;
            self.space_applied = 0.0;
            self.l0 = k;
        }
    }

    /// Late floats anchored in the lines that fit in this column are placed here, so these lines
    /// are broken again around them ([`Flow::relay_wrap`]).
    fn place_due_late(&mut self, ctx: &mut Ctx, pb: &mut PageBuilder) {
        if self.l0 == 0 || pb.web || self.late.placed.is_empty() {
            return;
        }
        self.late.piece = (pb.pages.len(), pb.col);
        let lines = self.l0..fitting(&self.pl, self.l0, pb.y, pb.bottom, (0, pb.top));
        self.place_due(ctx, pb, lines, pb.y - self.space_here);
    }

    /// Place the late floats due with this piece whose anchor line is in `lines`, positioned from
    /// `top`.
    fn place_due(&mut self, ctx: &mut Ctx, pb: &mut PageBuilder, lines: std::ops::Range<usize>, top: f32) {
        for oi in self.late.due(self.p, &self.pl, lines) {
            place_late(ctx, pb, self.p, oi, top, &mut self.late);
        }
    }

    /// ADVANCE fields' `\y` moves: a line holding one is placed with its top that far from the
    /// page's top, and the lines after it follow at their pitch (Word). A place above where the
    /// line already is changes nothing. The first line of the piece being placed moves the page's
    /// place down; a later one moves down with the lines after it. A line that wouldn't fit there
    /// goes on to the next page, unless the page is fresh: then the move is dropped, so the line is
    /// placed and nothing loops.
    fn advance_down(&mut self, pb: &mut PageBuilder, top_room: f32) {
        if pb.web || !self.pl.advances.iter().any(|(_, m)| m.iter().any(|m| matches!(m, crate::fields::AdvanceMove::Y(_)))) {
            return;
        }
        let l0 = self.l0;
        for k in l0..self.n() {
            let Some(line) = self.pl.lines.get(k) else { break };
            let Some(want) = self
                .pl
                .advances
                .iter()
                .filter(|(c, _)| (line.c0..line.c1).contains(c))
                .flat_map(|(_, m)| m.iter())
                .filter_map(|m| if let crate::fields::AdvanceMove::Y(y) = m { Some(*y) } else { None })
                .reduce(f32::max)
            else {
                continue;
            };
            let Some(first) = self.pl.lines.get(l0) else { break };
            let lead = if l0 == 0 { first.top.max(0.0) + top_room } else { 0.0 };
            let at = pb.y + lead + (line.top - first.top);
            let delta = want - at;
            if delta <= 0.01 || (want + line.height > pb.bottom + 0.01 && self.fresh(pb)) {
                continue;
            }
            if k == l0 {
                pb.y += delta;
            } else {
                let pl = Arc::make_mut(&mut self.pl);
                for l in pl.lines.iter_mut().skip(k) {
                    l.top += delta;
                    l.baseline += delta;
                }
                pl.height += delta;
            }
        }
    }

    /// "Suppress extra line spacing at top of page" (`Settings::suppress_top_spacing`): how far
    /// the first line of a page moves up, its height shrinking by as much so the next line keeps
    /// its pitch. Measured in Word (12 and 18 pt text): an At least line of H pt moves up by
    /// H - 9.6 pt, an Exactly line (its baseline at 0.8 H) by 0.8 H - 9.6 pt; other spacings, and
    /// lines with anything above them on the page, stay.
    fn top_spacing_cut(&self, ctx: &Ctx, pb: &PageBuilder) -> f32 {
        /// Where Word puts the first line's text instead (unverified: most likely 0.8 em of the
        /// 12 pt default font).
        const KEPT: f32 = 9.6;
        if !ctx.doc.settings.suppress_top_spacing || pb.web || !pb.at_page_top() {
            return 0.0;
        }
        // A first line pushed down by a floating object is not at the top.
        if self.l0 == 0 && self.pl.lines.first().is_some_and(|l| l.top > 0.01) {
            return 0.0;
        }
        let cut = match self.pl.rp.line_spacing {
            wordcraft_doc::props::LineSpacing::AtLeast(h) => h - KEPT,
            wordcraft_doc::props::LineSpacing::Exactly(h) => 0.8 * h - KEPT,
            wordcraft_doc::props::LineSpacing::Multiple(_) => 0.0,
        };
        if cut.is_finite() { cut.max(0.0) } else { 0.0 }
    }

    /// The room a top-and-bottom late float placed with this piece takes above its first line,
    /// when the piece starts after a page or column break (`w:br`): the text after the break
    /// starts below the object anchored there (Word). `height` is the first line's.
    fn below_late(&self, pb: &PageBuilder, height: f32) -> f32 {
        let after_break =
            self.l0.checked_sub(1).and_then(|k| self.pl.lines.get(k)).is_some_and(|l| matches!(l.end, LineEnd::PageBreak | LineEnd::ColumnBreak));
        if !after_break || pb.web {
            return 0.0;
        }
        let spot = (pb.pages.len(), pb.col);
        let top_and_bottom = |oi: usize| self.p.objects.get(oi).and_then(floating).is_some_and(|(_, _, f)| f.wrap == Wrap::TopAndBottom);
        self.late
            .placed
            .iter()
            .filter_map(|(oi, at)| at.filter(|a| a.spot == spot && !a.drawn && top_and_bottom(*oi)).and_then(|a| a.area))
            .filter(|r| r.y < pb.y + height && r.bottom() > pb.y)
            .map(|r| r.bottom() - pb.y)
            .fold(0.0, f32::max)
    }

    /// Late floats placed for lines past `l1` wait for the next piece. An overflow line keeps
    /// its floats because it is still emitted here. Whether the lines from `l0` are to be broken
    /// again without the released floats. Does nothing once the wrap relays are used up
    /// ([`MAX_WRAP_RELAYS`]).
    fn settle_late(&mut self, pb: &mut PageBuilder, l1: usize, overflow: bool) -> bool {
        let l0 = self.l0;
        if l0 == 0 || pb.web || self.late.placed.is_empty() || self.wrap_relays >= MAX_WRAP_RELAYS {
            return false;
        }
        let end = l1 + usize::from(overflow);
        let moved = self.late.release(self.p, &self.pl, end, &mut pb.excl) || self.late.keep_back(self.p, &self.pl, l0..end);
        moved && l1 > l0
    }

    /// The first piece's lines end at `l1` on this page. Floats anchored past them, on the next
    /// page, though [`anchor_floats`] thought they would fit here (footnotes, widow control…),
    /// are held back after all, once; and those held back whose anchor came back once they were
    /// out of the way are placed here as before, with the text wrapping around them rather than
    /// over it (before the notes of these lines are kept: the wrap can push their references on).
    /// Whether the paragraph was laid out again.
    fn recheck_late(&mut self, ctx: &mut Ctx, pb: &mut PageBuilder, l1: usize) -> bool {
        if self.l0 != 0 || pb.web {
            return false;
        }
        if l1 < self.n() && !self.rechecked && pb.col + 1 >= pb.cols.len() {
            self.rechecked = true;
            self.forced = late_floats(self.p, &self.pl, l1, split_mark(&ctx.doc.settings))
                .into_iter()
                .filter(|oi| !self.late.placed.contains_key(oi))
                .collect();
            if !self.forced.is_empty() {
                let mut force = self.forced.clone();
                force.extend(self.late.placed.keys());
                force.sort_unstable();
                let top = (pb.y, pb.y - self.anchor_y);
                self.reanchor(ctx, pb, top, &force);
                return true;
            }
        }
        let back = if self.forced.is_empty() { Vec::new() } else { self.late.due(self.p, &self.pl, 0..l1) };
        if !back.iter().any(|oi| self.forced.contains(oi)) {
            return false;
        }
        // The others are still held back.
        self.forced.retain(|oi| !back.contains(oi));
        let (keep, top) = (std::mem::take(&mut self.forced), (pb.y, pb.y - self.anchor_y));
        self.reanchor(ctx, pb, top, &keep);
        true
    }

    /// Whether the paragraph is laid out as nothing and the spacing around it passes over it: not
    /// one carrying a section break.
    fn passes_over(&self) -> bool {
        self.pl.gone && self.p.section.is_none()
    }

    /// Leave the space after the paragraph, for the next one to merge with.
    fn finish(&self, pb: &mut PageBuilder, rooms: Rooms) {
        if self.passes_over() {
            return;
        }
        // A mark that stayed with its page break keeps its space after on that page too, and its
        // bottom border, drawn there: the next page starts with the next paragraph (Word,
        // compatibility modes 12 to 15).
        let rp = &self.pl.rp;
        let (bottom_room, space_after) = if pb.after_break_mark || self.ended_in_column { (0.0, 0.0) } else { (rooms.bottom, rp.space_after) };
        pb.y += bottom_room + space_after;
        pb.prev = Some((rp.style.clone(), rp.contextual_spacing, space_after, rp.after_auto, self.list));
    }
}

/// The footnotes referenced on line `l` that aren't on the page yet, laid out.
fn notes_on_line(ctx: &mut Ctx, pb: &PageBuilder, l: &para::Line, notes: &[(usize, u32)], new_notes: &[NoteBox]) -> Vec<NoteBox> {
    let mut out = Vec::new();
    if pb.web {
        return out;
    }
    for (ci, id) in notes {
        if *ci >= l.c0
            && *ci < l.c1
            && !pb.notes.iter().chain(new_notes).any(|x| x.id == *id)
            && let Some(note) = crate::notes::footnote_box(ctx, *id, pb.note_w())
        {
            out.push(note);
        }
    }
    out
}

/// The bottom of the room for text on a page with the notes of the lines before (`new_notes`)
/// and those of this line (`line_notes`) at its foot.
fn notes_limit(pb: &PageBuilder, new_notes: &[NoteBox], line_notes: &[NoteBox]) -> f32 {
    if new_notes.is_empty() && line_notes.is_empty() {
        return pb.bottom;
    }
    // `pb.bottom` is above the page's notes so far: move it up by what the added notes take,
    // the space after only of the last one hanging ([`PageBuilder::stack_h`]).
    let all = || pb.notes.iter().chain(new_notes).chain(line_notes);
    let all_h = all().next().map_or(0.0, |first| pb.seps().area_h(first.cont) + crate::notes::stack_fit_h(all()));
    pb.bottom - (all_h - pb.notes_h())
}

/// How much of the line has to fit. Multiple spacing above single puts its extra leading below
/// the text (see `baseline_offset`), and Word lets that leading of a page's last line hang past
/// the page's bottom: only the text has to fit. That holds whether the bottom is the bottom
/// margin or the top of a footer taller than the margin (measured in Word at 1.15 and double
/// spacing: the line stays while its text ends at or above the footer's top, with up to all of
/// its leading past it; the top border of the footer's first paragraph belongs to the footer).
/// Footnotes (`free` is false) and any other bottom (balanced columns, notes carried over, the
/// minimum body height, an ODF gap above the footer) keep the whole line clear.
/// A line whose tallest item is an inline picture only needs the picture to fit: the text's
/// descent and the leading below it may run past the bottom (Word for Windows: a 472 pt picture
/// in 1.5-spaced 12 pt text stayed on the page with 1.7 pt to spare, less than the descent).
/// The leading never hangs past the page's bottom edge, nor where [`leading_hangs`] says it doesn't.
fn fit_height(pb: &PageBuilder, pl: &para::ParaLayout, k: usize, free: bool) -> f32 {
    let Some(l) = pl.lines.get(k) else { return 0.0 };
    let at_margin = pb.bottom >= pb.sect.page_h - pb.sect.margin_bottom.abs() - 0.01;
    let at_body_bottom = at_margin || pb.at_footer_top();
    if at_body_bottom && free { l.height - leading_hang(pl, k).min((pb.sect.page_h - pb.bottom).max(0.0)) } else { l.height }
}

/// Whether line `k` of `pl` may leave its extra leading below the page's bottom (see
/// [`fit_height`]): not under shading or side borders, which run down the line's whole box, nor
/// on a paragraph's last line with a bottom border, which has to be on the page (also when it
/// closes its border group at the page's end), nor on a document grid, where the text is centred
/// in its pitches (the line's `hang` is none there; no evidence the slack may hang).
fn leading_hangs(pl: &ParaLayout, k: usize) -> bool {
    let b = pl.rp.borders.unwrap_or_default();
    let shown = |e: Option<wordcraft_doc::props::Border>| e.is_some_and(|e| e.is_visible());
    multiple_above_single(pl)
        && pl.lines.get(k).is_some_and(|l| l.hang > 0.0)
        && pl.rp.shading.is_none()
        && !shown(b.left)
        && !shown(b.right)
        && !(k + 1 >= pl.lines.len() && shown(b.bottom))
}

/// How far line `k` of `pl` may hang below the page's bottom ([`leading_below`] where
/// [`leading_hangs`]).
fn leading_hang(pl: &ParaLayout, k: usize) -> f32 {
    match pl.lines.get(k) {
        Some(l) if leading_hangs(pl, k) => leading_below(l, pl),
        _ => 0.0,
    }
}

/// Whether the paragraph's lines are spaced at a multiple above single, which puts their extra
/// leading below the text.
fn multiple_above_single(pl: &ParaLayout) -> bool {
    matches!(pl.rp.line_spacing, wordcraft_doc::props::LineSpacing::Multiple(m) if m > 1.0)
}

/// The part of a line below its text (or its tallest inline picture), which [`fit_height`] lets
/// run past the bottom of the page.
fn leading_below(l: &para::Line, pl: &para::ParaLayout) -> f32 {
    // `baseline` is from the paragraph's top; the text ends a descent below it.
    let below = picture_below(l, pl).unwrap_or(l.text_desc);
    l.height - (l.baseline - l.top + below).clamp(0.0, l.height)
}

/// Whether the lines of laid-out paragraph `p` through line `last` bring a footnote onto the page.
/// Endnotes take no room on it.
fn has_lookahead_footnote(doc: &Document, p: &Paragraph, pl: &ParaLayout, last: usize) -> bool {
    pl.lines.first().zip(pl.lines.get(last)).is_some_and(|(first, last)| {
        para_notes(doc, p, pl)
            .iter()
            .any(|(ci, id)| *ci >= first.c0 && *ci < last.c1 && doc.parts.get(id).is_some_and(|part| part.kind == wordcraft_doc::PartKind::Footnote))
    })
}

/// How far the line's pictures reach below its baseline, when an inline picture is its tallest
/// item (it reaches the line's top); `None` otherwise. Equations, check boxes and note
/// separators are not pictures.
fn picture_below(l: &para::Line, pl: &para::ParaLayout) -> Option<f32> {
    let up = l.baseline - l.top;
    let mut reach: Option<f32> = None;
    for c in pl.clusters.get(l.c0..l.c1).into_iter().flatten() {
        let para::ClKind::Object(o) = c.kind else { continue };
        if c.obj_h <= 0.0 || pl.maths.iter().any(|(k, _)| *k == o) || pl.check_boxes.contains(&o) || pl.note_seps.contains(&o) {
            continue;
        }
        if c.obj_h + 0.01 >= up {
            reach = Some(reach.unwrap_or(0.0).max(c.obj_d.max(0.0)));
        }
    }
    reach
}

/// Notes too long for the rest of the page continue on the next one: the line still fits if the
/// notes already on the page, and the first line of the first note it adds, fit below it (Word:
/// a line referring to several notes stays when its first note can start). Its notes then take
/// the rest of the page in order (whole while they fit, the first that doesn't split at a line or
/// carried whole), and the rest continue on the next page ([`PageBuilder::flush_notes`]).
fn notes_split(pb: &PageBuilder, (new_notes, line_notes): (&[NoteBox], &[NoteBox]), bottom: f32) -> bool {
    line_notes.first().is_some_and(|first| {
        let before: f32 = pb.notes.iter().chain(new_notes).map(|n| n.h).sum();
        let sep = pb.seps().sep_h(pb.notes.first().is_some_and(|n| n.cont));
        pb.note_floor().max(bottom) + sep + before + first.first_piece() + pb.seps().notice_h() <= pb.orig_bottom + 0.01
    })
}

/// Keep the notes of the lines that are placed (those referenced before `placed_end`) on the page.
fn add_notes(pb: &mut PageBuilder, mut new_notes: Vec<NoteBox>, notes: &[(usize, u32)], placed_end: usize) {
    new_notes.retain(|n| notes.iter().any(|(ci, nid)| *nid == n.id && *ci < placed_end));
    pb.page_footnote_refs |= new_notes.iter().any(|n| !n.cont);
    let before = pb.notes_h();
    pb.notes.extend(new_notes);
    if pb.balance.is_some() {
        // Balanced columns end where the balance puts them unless the notes reach higher.
        pb.cap_columns();
    } else {
        // Relative, so a bottom moved down for notes continuing on the next page stays put.
        pb.bottom -= pb.notes_h() - before;
    }
}

/// Line numbers for lines `l0..l1` of `p`'s layout `pl` laid out from `y`, beside the column they
/// are in: each column of a multi-column section gets its own (#6018), as in Word. Left of the
/// column, right-aligned there; in a right-to-left section right of it, left-aligned. A framed
/// paragraph and an empty paragraph that only carries a section mark get none and are not counted.
fn line_numbers(ctx: &mut Ctx, pb: &mut PageBuilder, (p, pl): (&Paragraph, &ParaLayout), (l0, l1): (usize, usize), y: f32) -> Vec<Placed> {
    let mut items = Vec::new();
    let numbered = !pb.web && !pl.rp.suppress_line_numbers && pl.rp.frame.is_none() && !only_section_mark(p);
    if let Some(ln) = pb.sect.line_numbers.clone().filter(|_| numbered)
        && let Some(first) = pl.lines.get(l0)
    {
        for li in l0..l1 {
            let Some(line) = pl.lines.get(li).filter(|l| !l.beside) else { continue };
            pb.line_no = pb.line_no.saturating_add(1);
            let n = pb.line_no.saturating_add(ln.start.saturating_sub(1));
            if ln.count_by > 1 && !n.is_multiple_of(ln.count_by) {
                continue;
            }
            let num = ctx.number_para(n);
            let w = num.lines.first().and_then(|l| l.xs.last().copied()).unwrap_or(10.0);
            let dist = if ln.distance > 0.0 {
                ln.distance
            } else if pb.sect.columns.count >= 2 {
                9.0
            } else {
                18.0
            };
            let x = if pb.sect.rtl { pb.col_x() + pb.col_w() + dist } else { pb.col_x() - dist - w };
            let ly = y + (line.top - first.top) + (line.baseline - line.top) - num.lines.first().map(|l| l.baseline).unwrap_or(10.0);
            items.push(Placed::Lines {
                story: DECOR_STORY,
                path: Path(vec![]),
                para: num.clone(),
                l0: 0,
                l1: 1,
                x,
                y: ly,
                turn: TextDirection::Horizontal,
            });
        }
    }
    items
}

/// A paragraph holding nothing but a section mark (and bookmarks): Word gives it no line number.
fn only_section_mark(p: &Paragraph) -> bool {
    p.section.is_some() && only_bookmarks(p)
}

/// Add a piece's items to the last page: those `behind` the text at the front, the rest at the end,
/// the `raised` ones among them (its floating objects) to be drawn over the page's text.
fn add_items(pb: &mut PageBuilder, behind: Vec<Placed>, items: Vec<Placed>, raised: std::ops::Range<usize>) {
    let n_behind = behind.len();
    if let Some(pg) = pb.pages.last_mut() {
        let at = pg.items.len().saturating_sub(pb.behind.last().copied().unwrap_or(0));
        if !raised.is_empty()
            && let Some(f) = pb.front.last_mut()
        {
            f.push(at.saturating_add(raised.start)..at.saturating_add(raised.end));
        }
        for (i, it) in behind.into_iter().enumerate() {
            pg.items.insert(i.min(pg.items.len()), it);
        }
        pg.items.extend(items);
    }
    if let Some(b) = pb.behind.last_mut() {
        *b += n_behind;
    }
}

fn place_para_in_flow(ctx: &mut Ctx, pb: &mut PageBuilder, p: &Paragraph, block: usize, body_top: f32) {
    let mut f = Flow::new(ctx, pb, p, (block, body_top));
    let spot = |pb: &PageBuilder| (pb.pages.len(), pb.col);
    let placed_at = spot(pb);
    // A continuous section's top mid-page is not a page top, so the break still applies.
    // A bare section mark starts no page of its own: the section break after it starts one.
    // A paragraph its own float pushed off a page starts the next one ([`crate::floats::EarlyFloats::breaks`]).
    let forced = pb.early.breaks.contains(&block);
    // A text frame anchored to the text is content above it, though its lines don't move `pb.y`
    // (Word: a page break before after such a frame starts a new page; one after a frame anchored
    // to the page doesn't).
    let at_top = pb.at_page_top() && !text_frame_on_page(ctx.doc, pb);
    let broke_before = (f.pl.rp.page_break_before || forced) && !at_top && !pb.web && !bare_section_mark(pb, p);
    if broke_before {
        pb.new_page(block, body_top);
    }
    // A paragraph laid out as nothing leaves the gap to the paragraph before it to the next one,
    // which merges with that one as if they touched (Word: a hidden paragraph between 12 pt after
    // and 12 pt before leaves one 12 pt gap, whatever its own spacing).
    let before = if f.passes_over() { 0.0 } else { f.gap_before(ctx, pb, broke_before) };
    f.text_end = Some((spot(pb), pb.y, before, pb.content_bottom));
    pb.y += before;
    let mut rooms = Rooms::of(ctx, pb, block, &f.pl);
    let applied_before = f.keep_together(ctx, pb, rooms, before);
    rooms = rooms.here(pb);
    // A different top only matters when there is something to wrap around, or when the
    // paragraph's own top moved (the first paragraph of a continuous section rising by the space
    // after taken off above it): floats anchored to the paragraph follow it. A space before that
    // contextual spacing dropped leaves the top, and those floats, where they are.
    let top_then = f.guess - ctx.body_space_before(&p.props);
    let top_moved = (pb.y - applied_before - top_then).abs() > 0.01;
    if spot(pb) != placed_at || ((pb.y - f.guess).abs() > 0.01 && (top_moved || !body_wraps(ctx, pb).is_empty())) {
        let y0 = pb.y;
        f.reanchor(ctx, pb, (y0, applied_before), &[]);
        f.anchor_y = y0 - applied_before;
    }
    if !f.fresh(pb) && !pb.web {
        f.keep_line_room(ctx, pb);
    }
    if !f.fresh(pb) && !pb.web && f.square_float_past(ctx, pb) {
        f.move_on(ctx, pb);
    }
    while f.l0 < f.n() {
        rooms = rooms.here(pb);
        f.keep_again(ctx, pb, rooms);
        f.place_due_late(ctx, pb);
        f.relay_width(ctx, pb);
        f.relay_wrap(ctx, pb);
        f.relay_pages(ctx, pb);
        // What is laid out for these lines from here (their footnotes) is on this page.
        ctx.fields.page = pb.number;
        // (Any of these may have moved it on to another page or column.)
        rooms = rooms.here(pb);
        f.advance_down(pb, rooms.top);
        // A paragraph's first line may start below its top (pushed down by a floating object).
        let Some(first) = f.pl.lines.get(f.l0) else { break };
        let lead = if f.l0 == 0 {
            first.top.max(0.0) + rooms.top
        } else {
            f.below_late(pb, first.height) + if f.after_page_break(pb) { rooms.top } else { 0.0 }
        } - f.top_spacing_cut(ctx, pb);
        let notes = para_notes(ctx.doc, p, &f.pl);
        let mut fit = f.fit_lines(ctx, pb, &notes, (lead, rooms.bottom));
        let (settled, widowed) = f.settled_end(ctx, pb, &fit);
        fit.l1 = settled;
        // Balancing, the end of a continued paragraph kept with the next one (#6829).
        let end = f.kept_tail_end(ctx, pb, rooms, &fit);
        let kept_over = end < settled;
        fit.l1 = end;
        // The top border goes on with the text after a page break: the piece before it takes
        // no room for it (it ends at the break, so more room fits no more lines).
        let lead = if f.l0 == 0 && f.top_moves_on(pb, &fit) { lead - rooms.top } else { lead };
        // On a fresh column an unfitting line can overflow. Strict widow control instead moves
        // the lines on without emitting anything and must release their late floats as well.
        // Lines kept with the next paragraph move on from a column's top too.
        let overflow = end == f.l0 && f.fresh(pb) && !widowed && !kept_over;
        if f.settle_late(pb, end, overflow) {
            continue;
        }
        if fit.l1 == f.l0 {
            // Balancing: widow/orphan control moved all the lines that fit on to the next column
            // (or, short of room, the page after, which fails the try), where the lines of a
            // column's first paragraph would otherwise overflow it. Lines pushed back for a row
            // beside a floating object keep the overflow as before.
            if !overflow || pb.pinned_room_ahead() {
                f.move_on(ctx, pb);
                continue;
            }
            fit.l1 = f.l0 + 1; // can't fit even one line on an empty page: overflow
        }
        if f.recheck_late(ctx, pb, fit.l1) {
            continue;
        }
        let (forced, mark_with_break) = (fit.forced, fit.mark_with_break);
        f.emit(ctx, pb, rooms, (lead, fit, &notes));
        f.after_lines(ctx, pb, forced, mark_with_break);
    }
    f.finish(pb, rooms);
}

/// The line a paragraph laid out again for another column width continues the text from `resume`
/// on at, and the layout to place it from: the line starting exactly there, or, when the new
/// width cuts that text mid-line, the line holding it as its tail (a natural column overflow cuts
/// a line at the new width's break, unlike a column break, which is a break of its own). The tail
/// is placed per the paragraph's alignment. `None` when the tail cut is not supported (a
/// bidirectional line), leaving the lines as they are (#2382).
fn resume_relaid(relaid: &Arc<ParaLayout>, resume: usize) -> Option<(usize, Arc<ParaLayout>)> {
    if let Some(k) = relaid.lines.iter().position(|l| l.start == resume) {
        return Some((k, relaid.clone()));
    }
    let k = relaid.lines.iter().position(|l| l.start < resume && resume < l.stop)?;
    let line = relaid.lines.get(k)?;
    // Right-to-left lines carry per-cluster visual boxes this tail cut does not reorder.
    if !line.vis.is_empty() || line.rtl {
        return None;
    }
    let jc = (line.c0..line.c1).find(|&c| relaid.clusters.get(c).is_some_and(|cl| cl.start == resume))?;
    let base = *line.xs.get(jc - line.c0)?;
    // The tail continues on a fresh line of its own, at the paragraph's continuation indent, and
    // keeps the paragraph's alignment: an end-aligned tail sits at the line's right edge and a
    // centred one is centred by its own width, as Word lays the rest out in the new column.
    let indent = relaid.rp.indent_left;
    let mut content_end = line.xs.last().copied().unwrap_or(base);
    for c in (jc..line.c1).rev() {
        match relaid.clusters.get(c).map(|cl| cl.kind) {
            Some(para::ClKind::Space | para::ClKind::Marker | para::ClKind::LineBreak | para::ClKind::PageBreak | para::ClKind::ColumnBreak) => {
                content_end = line.xs.get(c - line.c0).copied().unwrap_or(content_end);
            }
            _ => {
                content_end -= relaid.auto_space_after(c);
                break;
            }
        }
    }
    let start = match relaid.rp.align {
        Align::Right => base + (line.right - content_end),
        Align::Center => indent + ((line.right - indent) - (content_end - base)) / 2.0,
        _ => indent,
    };
    let shift = start - base;
    // A justified line was stretched to the width of the column it was broken for; its tail is
    // only the text from `resume` on, so it keeps natural word spacing, like a last line, rather
    // than the stretched gaps of a line that then stops short of the right edge.
    let xs: Vec<f32> = match relaid.rp.align {
        Align::Justify | Align::Distribute => {
            let mut out = Vec::with_capacity(line.c1 - jc + 1);
            let mut x = indent;
            for c in jc..line.c1 {
                out.push(x);
                x += relaid.clusters.get(c).map_or(0.0, |cl| cl.adv);
            }
            out.push(x);
            out
        }
        _ => line.xs.get(jc - line.c0..)?.iter().map(|x| x + shift).collect(),
    };
    let leaders = line.leaders.iter().filter(|(c, _)| *c >= jc).cloned().collect();
    let tail = para::Line { start: resume, c0: jc, xs, leaders, left: indent, right: line.right, ..line.clone() };
    // Keep the head (the text before `resume`) as line `k` and put the tail after it: the piece
    // placed from the tail then starts at a later line, as a continuation of the paragraph, so
    // `push_para` draws no top border on it and display no list label (both belong to the
    // paragraph's first piece).
    let mut pl = (**relaid).clone();
    if let Some(head) = pl.lines.get_mut(k) {
        head.stop = resume;
        head.c1 = jc;
        head.xs.truncate(jc - line.c0 + 1);
        head.leaders.retain(|(c, _)| *c < jc);
        head.hyphen = None;
        head.end = LineEnd::Wrap;
    }
    pl.lines.insert(k + 1, tail);
    Some((k + 1, Arc::new(pl)))
}

/// Whether the first `k` lines of `a` and `b` start at the same text and the same height.
fn same_lines(a: &ParaLayout, b: &ParaLayout, k: usize) -> bool {
    match (a.lines.get(..k), b.lines.get(..k)) {
        (Some(x), Some(y)) => x.iter().zip(y).all(|(p, q)| p.start == q.start && (p.top - q.top).abs() < 0.01),
        _ => false,
    }
}

/// Whether `range` of `p`'s text holds nothing but zero-width markers (bookmarks, field and
/// control boundaries…), or nothing at all: a line of them takes no room after a page break.
pub(crate) fn only_markers(p: &Paragraph, range: std::ops::Range<usize>) -> bool {
    let Some(text) = p.text.get(range.clone()) else { return false };
    let mut objects = p.objects_with_offsets().skip_while(|(off, _)| *off < range.start);
    text.char_indices()
        .all(|(i, c)| c == wordcraft_doc::para::OBJ && objects.next().is_some_and(|(off, object)| off == range.start + i && object.is_marker()))
}

/// Whether every floating object anchored in `range` of `p`'s text is positioned from its
/// paragraph ([`goes_with_mark`]).
fn all_go_with_mark(p: &Paragraph, range: std::ops::Range<usize>) -> bool {
    let Some(text) = p.text.get(range.clone()) else { return false };
    text.char_indices().filter_map(|(i, _)| p.object_at(range.start + i)).filter(|o| floating(o).is_some()).all(goes_with_mark)
}

/// Whether `range` of `p`'s text holds the anchor of at least one floating object and otherwise
/// only zero-width markers: a line that takes no room of its own.
fn only_anchors(p: &Paragraph, range: std::ops::Range<usize>) -> bool {
    let Some(text) = p.text.get(range.clone()) else { return false };
    let object = |i: usize| p.object_at(range.start + i);
    let floating = |o: &InlineObject| floating(o).is_some();
    text.char_indices().any(|(i, _)| object(i).is_some_and(floating))
        && text.char_indices().all(|(i, c)| c == wordcraft_doc::para::OBJ && object(i).is_some_and(|o| o.is_marker() || floating(o)))
}

/// Whether the page a page break in `block` ends its page for is left for the next section to
/// start: all that follows the break in its section is the empty mark closing it before a
/// continuous section (a quiet mark), with nothing in it to draw. Word keeps that mark on the
/// break's page, so the next section starts at the top of the new page, which is its first page
/// and takes its first-page header (#2109). A mark holding anything but markers, such as a hidden
/// mark's paragraph holding a picture, goes on the new page. One column only: a section with
/// columns lays its last page out again to balance them. Two cases not measured in Word keep the
/// layout from before: a break in a paragraph that itself closes a section, the mark after it
/// being the next section's, and a mark with page break before, directly or from its style.
fn next_section_takes_break_page(ctx: &Ctx, pb: &PageBuilder, block: usize) -> bool {
    let Some(next) = block.checked_add(1) else { return false };
    let para = |i: usize| ctx.doc.body.get(i).and_then(|b| b.as_para());
    !pb.web
        && !pb.next_starts_page
        && pb.cols.len() <= 1
        && ctx.quiet_marks.binary_search(&next).is_ok()
        && para(block).is_some_and(|p| p.section.is_none())
        && para(next).is_some_and(|mark| {
            mark.section.is_some() && only_markers(mark, 0..mark.text.len()) && !ctx.styles.resolve_para(&mark.props).page_break_before
        })
}

#[cfg(test)]
#[path = "flow_marker_tests.rs"]
mod marker_tests;

/// The outline of the body for an Outline view pass.
pub(crate) struct OutlinePass {
    view: outline::OutlineView,
    levels: Vec<u8>,
    pub(crate) hidden: Vec<bool>,
}

impl OutlinePass {
    pub(crate) fn new(doc: &Document, view: outline::OutlineView) -> Self {
        let levels = outline::levels(doc);
        let hidden = outline::hidden(&levels, &view);
        OutlinePass { view, levels, hidden }
    }
}

/// A body paragraph in Outline view (one long sheet: no page or column breaks, no floats
/// wrapping): indented by its level behind its symbol; hidden when collapsed or deeper than Show
/// Level; body text cut to its first line with Show First Line Only.
pub(crate) fn place_outline_para(ctx: &mut Ctx, pb: &mut PageBuilder, p: &Paragraph, block: usize, o: &OutlinePass) {
    // List numbers count the hidden paragraphs too.
    let label = ctx.next_label(p);
    if o.hidden.get(block).copied().unwrap_or(false) {
        return;
    }
    let level = o.levels.get(block).copied().unwrap_or(outline::BODY);
    let indent = outline::indent(&o.levels, block);
    let x = pb.col_x() + indent + outline::SYMBOL_W;
    // Wrapped at the margins, the symbol stands left of the text column, as wide as on paper.
    let symbol = if ctx.opts.wrap_to_window { outline::SYMBOL_W } else { 0.0 };
    let width = (pb.col_w() - indent - symbol).max(72.0);
    let q = outline::outline_para(ctx.doc, p, o.view.plain);
    ctx.fields.page = pb.number;
    let pl = ctx.para_labelled(&q, width, None, &[], 0.0, label);
    pb.y += pl.rp.space_before.max(0.0);
    let n = pl.lines.len();
    let l1 = if o.view.first_line_only && level >= outline::BODY { n.min(1) } else { n };
    // Its borders take their room above and below its lines.
    let edges = Edges::own(&pl, 0, l1);
    let y = pb.y + pl.lines.first().map(|f| f.top.max(0.0)).unwrap_or(0.0) + edges.top;
    let bottom_room = edges.bottom;
    let mut items = Vec::new();
    push_para(&mut items, (StoryRef::Body, &[block as u32]), &pl, (0, l1), (x, y), width, edges);
    let even = even_gutter_sect(ctx.even_gutter, pb.sect, pb.number);
    let at = ObjFrame {
        page: Some(
            PageFrame { sect: pb.sect, margin_area: None, origin: (0.0, 0.0), number: pb.number, mirror: ctx.mirror }.gutter_moved(even.as_ref()),
        ),
        col: (x, width),
        para_y: y,
        table_chr: None,
        pinned: None,
        late: None,
    };
    let (behind, front) = place_objects(
        ctx,
        &ObjectPlacement {
            story: StoryRef::Body,
            path: &[block as u32],
            p: &q,
            pl: &pl,
            lines: (0, l1),
            origin: (x, y),
            at: &at,
            floats: &HashMap::new(),
            first_piece: true,
            depth: 0,
        },
    );
    items.extend(front);
    let children = level < outline::BODY && outline::has_children(&o.levels, block);
    // Collapsed, or with something under it hidden by Show Level: the wavy line says so.
    let collapsed = children && o.hidden.get(block + 1).copied().unwrap_or(false);
    items.extend(outline::symbol_items(&pl, x, y, level, children, collapsed));
    if let Some(pg) = pb.page() {
        for (i, it) in behind.into_iter().enumerate() {
            pg.items.insert(i.min(pg.items.len()), it);
        }
        pg.items.extend(items);
    }
    if let (Some(f), Some(l)) = (pl.lines.first(), l1.checked_sub(1).and_then(|k| pl.lines.get(k))) {
        pb.y = y + (l.top + l.height - f.top);
    }
    pb.y += bottom_room + pl.rp.space_after.max(0.0);
}

/// How far a paragraph with mirrored indents (`w:mirrorIndents`) moves right on page `number`:
/// its left and right indents are the inside and outside ones, which swap sides on even pages in
/// compatibility mode 15 and on odd pages before it (Word-measured: modes 11, 12 and 14, and RTF).
fn mirror_shift(ctx: &Ctx, rp: &wordcraft_doc::resolve::ResolvedPara, number: u32, web: bool) -> f32 {
    let swap_on_even = ctx.doc.settings.compat_mode >= wordcraft_doc::COMPAT_MODE_CURRENT;
    if !rp.mirror_indents || web || number.is_multiple_of(2) != swap_on_even {
        return 0.0;
    }
    let (left, right) = rp.visual_indents();
    right - left
}

/// Whether a paragraph (resolved as `rp`, in list instance `list` when it gets a list label)
/// takes away the space after of the paragraph above it (`above`, as in `PageBuilder::prev`):
/// same-style contextual spacing the one above asks for, or automatic spacing between two list
/// items. The tests `Flow::merge_gap` makes.
fn drops_space_after(
    ctx: &Ctx,
    above: &(String, bool, f32, bool, Option<u32>),
    rp: &wordcraft_doc::resolve::ResolvedPara,
    list: Option<u32>,
) -> bool {
    let (style, ctxl, _, after_auto, prev_list) = above;
    (crate::table::known_style(ctx.doc, style) == crate::table::known_style(ctx.doc, &rp.style) && *ctxl)
        || (*after_auto && ctx.list_items_join(*prev_list, list))
}

/// The space after the previous paragraph (`prev`) that is left and the space before the
/// paragraph resolved as `rp` (numbering instance `list`) that is applied, `before` being its own:
/// the rules placement (`Flow::merge_gap`) and the keep-with-next lookahead share.
fn paragraph_gap(
    ctx: &Ctx,
    mut before: f32,
    rp: &wordcraft_doc::resolve::ResolvedPara,
    list: Option<u32>,
    prev: &(String, bool, f32, bool, Option<u32>),
) -> (f32, f32) {
    let (style, ctxl, after, after_auto, prev_list) = prev;
    let mut after = *after;
    // Contextual spacing suppresses each paragraph's own side of the gap. (`drops_space_after`
    // makes the same tests for the previous paragraph's side.) A style the document doesn't
    // define is Normal, as the mark ending a table row is (see `place_table`).
    if crate::table::known_style(ctx.doc, style) == crate::table::known_style(ctx.doc, &rp.style) {
        if *ctxl {
            before = (before - after).max(0.0);
            after = 0.0;
        }
        if rp.contextual_spacing {
            before = 0.0;
        }
    }
    // Automatic spacing: none between two list items (as in an HTML list; measured in Word:
    // any two items at any level, of one list or, from compatibility mode 13, of two).
    if ctx.list_items_join(*prev_list, list) {
        if *after_auto {
            after = 0.0;
        }
        if rp.before_auto {
            before = 0.0;
        }
    }
    // The space between two paragraphs is the larger of the first's space after and the
    // second's space before, not their sum.
    if before > 0.0 && after > 0.0 && !ctx.doc.settings.sum_paragraph_spacing {
        before = (before - after).max(0.0);
    }
    (after, before)
}

/// The space after body paragraph `block` (resolved as `rp`) that is really left below it: none
/// when contextual spacing or automatic spacing between list items drops it before the next
/// paragraph. Same tests as the spacing between paragraphs in `place_para_in_flow`: contextual
/// spacing removes this paragraph's space after only when this one asks for it, and the next
/// counts as a list item even when its empty section mark draws no label.
fn space_after_kept(ctx: &Ctx, block: usize, rp: &wordcraft_doc::resolve::ResolvedPara, list: Option<u32>) -> f32 {
    let after = rp.space_after.max(0.0);
    if after <= 0.0 {
        return 0.0;
    }
    match ctx.next_shown(block).and_then(|b| ctx.doc.body.get(b)).map(|b| &**b) {
        Some(Block::Para(next)) => {
            let nrp = ctx.styles.resolve_para_spaced(&next.props, None, !ctx.doc.settings.sum_paragraph_spacing);
            if nrp.style == rp.style && rp.contextual_spacing {
                return 0.0;
            }
            if rp.after_auto && ctx.list_items_join(list, ctx.list_num(next)) {
                return 0.0;
            }
        }
        // A table's first paragraph is the next one (see `place_table`).
        Some(Block::Table(t))
            if crate::table::float(ctx, t).is_none()
                && rp.contextual_spacing
                && crate::table::first_style(ctx.doc, t) == Some(crate::table::known_style(ctx.doc, &rp.style)) =>
        {
            return 0.0;
        }
        _ => {}
    }
    after
}

/// What [`next_first_line`] measures for: the column `width`; `new_page`, whether the next section
/// starts on a new page; `page`, the height of an empty column (for the table rows a kept
/// paragraph moves with); `web`, Web Layout, which has no notes on pages.
#[derive(Clone, Copy)]
struct Ahead {
    width: f32,
    new_page: bool,
    page: Option<f32>,
    web: bool,
}

/// The room the paragraphs after `block` need on the page for keep with next: enough of the
/// next one to start there — its first line, two of its lines with widow/orphan control (it
/// doesn't leave a single line at the bottom of a page; it moves over whole instead), all three
/// of a three-line one under that control (two would leave a widow), or all
/// of it under keep lines together — or all of it and what it keeps with in turn when it is
/// kept with the next too (a chain moves together in Word). Word carries a kept heading over
/// when the paragraph after it cannot start on the page (#966). A table needs a fixed start, or
/// with `page` (the height of an empty column) the rows the table flow moves on together with
/// its first row: a paragraph kept with the table goes with them (Word). `new_page`: the next
/// section starts on a new page, so the chain ends at the paragraph closing this one.
fn next_first_line(
    ctx: &mut Ctx,
    block: usize,
    counters: &mut Counters,
    Ahead { width, new_page, page, web }: Ahead,
    above: Option<&(String, bool, f32, bool, Option<u32>)>,
) -> (f32, f32) {
    // A chain is measured link by link, however long (Word moves a kept chain of 17 paragraphs
    // as one), up to a bound on the links counted.
    let mut room = 0.0;
    let mut at = block;
    // The paragraph above the next link, for the gap between them, and the space after it that
    // counts before what is not a paragraph (none for `block` itself).
    let mut above = above.cloned();
    let mut tail = 0.0;
    let mut noted = false;
    for links in 0..MAX_CHAIN_AHEAD {
        // What collapsed headings hide is skipped (#1745).
        let Some(next) = ctx.next_shown(at) else { return (room + tail, 0.0) };
        match ctx.doc.body.get(next).map(|b| &**b) {
            Some(Block::Para(p)) => {
                let pl = para_ahead(ctx, p, width, counters);
                let list = ctx.list_num(p);
                // Its space before, merged with the space after above as placement merges them.
                let before = match &above {
                    Some(above) => {
                        let (after, before) = paragraph_gap(ctx, pl.rp.space_before, &pl.rp, list, above);
                        after + before
                    }
                    None => tail + pl.rp.space_before,
                };
                // Its border room in its group: under the paragraph before, the between border's,
                // and joined to the one after, none below.
                let group_below = joined((ctx.doc, &ctx.styles), &ctx.doc.body, next, ctx.next_shown(next), None);
                let own = Edges::grouped(&pl, joined((ctx.doc, &ctx.styles), &ctx.doc.body, next, Some(at), None), group_below);
                let top = own.top;
                // An empty paragraph closing a section before a new page stays on a full page
                // (`Flow::stays_at_bottom`), so the kept paragraph before it needs no room for it.
                if new_page && p.section.is_some() && p.text.is_empty() {
                    return (room + tail, 0.0);
                }
                // A link beginning with a page or column break already has its first line (the
                // empty part before the break) on this page: the keep is met and the chain ends
                // before it (Word leaves the kept paragraph where it is).
                if starts_with_break(p, &pl) {
                    return (room + tail, 0.0);
                }
                // A link holding a page or column break ends the chain at its break line: what
                // follows starts a new page or column anyway (Word).
                // One kept together with nothing after its break but markers moves whole
                // (`Flow::keep_together`), its bottom border too unless a page-break mark ends
                // it: the paragraph kept with it needs room for all of that (#6919).
                if pl.rp.keep_lines && holds_break(&pl) && !text_after_break(p, &pl) {
                    let bottom = if ends_in_break_mark(p, &pl) { 0.0 } else { own.bottom };
                    return (room + before + top + pl.height + bottom, 0.0);
                }
                if let Some(h) = up_to_break(&pl) {
                    return (room + before + top + h, 0.0);
                }
                // The paragraph closing the section, when the next section starts a new page, keeps
                // with nothing on this page (Word ignores its Keep with next), nor does the
                // document's last paragraph: it needs the room of any other, its last line's
                // leading hanging as it may.
                if pl.rp.keep_next
                    && links + 1 < MAX_CHAIN_AHEAD
                    && !(new_page && p.section.is_some())
                    && ctx.next_shown(next).is_some_and(|b| ctx.doc.body.get(b).is_some())
                {
                    room += before + top + pl.height + own.bottom;
                    // A footnote in a kept link puts the note area under the lines after it.
                    noted |= !web && has_lookahead_footnote(ctx.doc, p, &pl, pl.lines.len().saturating_sub(1));
                    above = Some((pl.rp.style.clone(), pl.rp.contextual_spacing, pl.rp.space_after, pl.rp.after_auto, list));
                    tail = pl.rp.space_after;
                    at = next;
                    continue;
                }
                // The room this one needs to start on the page with the kept paragraph before
                // it (#966).
                let last = if pl.rp.keep_lines {
                    pl.lines.len().saturating_sub(1)
                } else if pl.rp.widow_control && pl.lines.len() >= 2 {
                    // Neither split of three lines is allowed (`settled_end`).
                    if pl.lines.len() == 3 { 2 } else { 1 }
                } else {
                    0
                };
                let to = match (pl.lines.first(), pl.lines.get(last)) {
                    (Some(first), Some(l)) => l.top + l.height - first.top,
                    _ => 0.0,
                };
                // The bottom border's room goes with the paragraph's last line.
                let need = if pl.rp.keep_lines { pl.height } else { to } + if last + 1 >= pl.lines.len() { own.bottom } else { 0.0 };
                // Only the leading of a note-free multiple-spaced last line may go into the
                // bottom margin: placement needs a line bringing a footnote whole.
                let leading = match pl.lines.get(last) {
                    Some(_) if !noted && (web || !has_lookahead_footnote(ctx.doc, p, &pl, last)) => leading_hang(&pl, last),
                    _ => 0.0,
                };
                return (room + before + top + need, leading);
            }
            // A subdocument anchor's one line.
            Some(Block::SubDocument(s)) => {
                let pl = para_ahead(ctx, &s.shown(&ctx.doc.styles), width, counters);
                return (room + tail + pl.rp.space_before + pl.lines.first().map_or(0.0, |l| l.height), 0.0);
            }
            // A table opening with a page break starts a new page: the chain ends before it.
            Some(Block::Table(t)) if super::table_flow::table_breaks_before(ctx, t) => return (room + tail, 0.0),
            Some(Block::Table(t)) => {
                return (
                    room + tail + page.and_then(|page| super::table_flow::kept_rows_room(ctx, t, next, width, page, counters)).unwrap_or(24.0),
                    0.0,
                );
            }
            None => return (room + tail, 0.0),
        }
    }
    (room + tail, 0.0)
}

/// Whether a line of laid-out paragraph `pl` ends in a page or column break: the paragraph after
/// it starts on a later page or column wherever this one goes, so keep with next can't hold them
/// together.
fn holds_break(pl: &ParaLayout) -> bool {
    pl.lines.iter().any(|l| matches!(l.end, LineEnd::PageBreak | LineEnd::ColumnBreak))
}

/// Whether paragraph `p` (laid out as `pl`) has more than zero-width markers after its first page
/// or column break line: the break splits it, so keep lines together doesn't move it.
fn text_after_break(p: &Paragraph, pl: &ParaLayout) -> bool {
    pl.lines
        .iter()
        .position(|l| matches!(l.end, LineEnd::PageBreak | LineEnd::ColumnBreak))
        .is_some_and(|i| pl.lines.iter().skip(i + 1).any(|l| !only_markers(p, l.start..l.stop)))
}

/// Whether `pl` ends with a page break and then only its mark, which stays with the break and
/// draws no bottom border there.
fn ends_in_break_mark(p: &Paragraph, pl: &ParaLayout) -> bool {
    pl.lines.len() >= 2
        && pl
            .lines
            .get(pl.lines.len() - 2)
            .is_some_and(|line| line.end == LineEnd::PageBreak && pl.lines.last().is_some_and(|mark| only_markers(p, mark.start..mark.stop)))
}

/// The height of a laid-out paragraph from its first line's top to the bottom of its first page
/// or column break line, when it holds one: a keep-with-next chain ends there.
fn up_to_break(pl: &ParaLayout) -> Option<f32> {
    let k = pl.lines.iter().position(|l| matches!(l.end, LineEnd::PageBreak | LineEnd::ColumnBreak))?;
    let (first, last) = (pl.lines.first()?, pl.lines.get(k)?);
    Some(last.top + last.height - first.top)
}

/// Whether laid-out paragraph `p` begins with a page or column break: its first line ends at
/// one and holds nothing before it but zero-width markers.
fn starts_with_break(p: &Paragraph, pl: &ParaLayout) -> bool {
    pl.lines.first().is_some_and(|first| matches!(first.end, LineEnd::PageBreak | LineEnd::ColumnBreak)) && opens_with_break(p)
}

/// Whether paragraph `p`'s first page or column break holds nothing before it but zero-width
/// markers: the line it ends is the paragraph's first and only that break's.
pub(crate) fn opens_with_break(p: &Paragraph) -> bool {
    p.text.find([wordcraft_doc::para::PAGE_BREAK, wordcraft_doc::para::COLUMN_BREAK]).is_some_and(|b| only_markers(p, 0..b))
}

/// Whether body block `block` is a paragraph with keep with next.
fn kept_para(doc: &Document, block: usize) -> bool {
    matches!(doc.body.get(block).map(|b| &**b), Some(Block::Para(p)) if doc.styles.resolve_para(&p.props).keep_next)
}

/// A paragraph's spacing as the gap below it sees it (as in `PageBuilder::prev`): its style,
/// contextual spacing, space after, automatic space after and list instance.
type PrevSpacing = (String, bool, f32, bool, Option<u32>);

/// The spacing of a paragraph resolved as `rp` (list instance `list`) seen from the gap below it.
fn spacing_of(rp: &wordcraft_doc::resolve::ResolvedPara, list: Option<u32>) -> PrevSpacing {
    (rp.style.clone(), rp.contextual_spacing, rp.space_after, rp.after_auto, list)
}

/// The gap between paragraph `above` and one resolved as `rp` (list instance `list`) as
/// placement leaves it: what is left of the space after above plus the space before applied.
fn gap_into(ctx: &Ctx, above: &PrevSpacing, rp: &wordcraft_doc::resolve::ResolvedPara, list: Option<u32>) -> f32 {
    let (after, before) = paragraph_gap(ctx, rp.space_before, rp, list, above);
    after + before
}

/// The room kept body paragraph `block` takes in its chain, as [`next_first_line`] counts it:
/// the gap from the link `above` it merged as placement merges it (none for the chain's first
/// paragraph, whose space before is above the chain), and its spacing for the gap to the next
/// link, or `None` when the chain ends in it (at a page or column break it holds, counted up to
/// that break line). None when it is not a paragraph.
fn chain_link(ctx: &mut Ctx, block: usize, width: f32, counters: &mut Counters, above: Option<&PrevSpacing>) -> Option<(f32, Option<PrevSpacing>)> {
    let Some(Block::Para(p)) = ctx.doc.body.get(block).map(|b| &**b) else { return None };
    let pl = para_ahead(ctx, p, width, counters);
    let list = ctx.list_num(p);
    let own = Edges::grouped(
        &pl,
        joined((ctx.doc, &ctx.styles), &ctx.doc.body, block, block.checked_sub(1), None),
        joined((ctx.doc, &ctx.styles), &ctx.doc.body, block, Some(block + 1), None),
    );
    let top = own.top;
    let before = above.map_or(0.0, |a| gap_into(ctx, a, &pl.rp, list));
    if let Some(h) = up_to_break(&pl) {
        return Some((before + top + h, None));
    }
    Some((before + top + pl.height + own.bottom, Some(spacing_of(&pl.rp, list))))
}

/// Body paragraph `p` laid out ahead of the flow, for keep with next.
fn para_ahead(ctx: &mut Ctx, p: &Paragraph, width: f32, counters: &mut Counters) -> Arc<ParaLayout> {
    // Keep list indents and label metrics without consuming the document counters.
    let rp = ctx.styles.resolve_para(&p.props);
    // A paragraph a hidden deletion removes whole takes no number (#4861).
    let label = ctx
        .owners
        .counted(&p.props, rp.numbering)
        .filter(|_| wordcraft_doc::numbering::takes_list_number(p))
        .filter(|_| !crate::ctx::deleted_away(ctx.doc, ctx.hide_deleted, p))
        .and_then(|n| counters.next_label_indexed(&ctx.numbering, n.num, n.level));
    match ctx.para_ahead(p, width, label.clone()) {
        Some(pl) => pl,
        None => {
            let env = para::ParaEnv {
                doc: ctx.doc,
                width,
                label,
                fields: &ctx.fields,
                show_hidden: ctx.opts.show_hidden,
                show_optional_hyphens: ctx.opts.show_optional_hyphens,
                field_codes: ctx.opts.field_codes,
                hide_deleted: ctx.opts.hides_deleted(StoryRef::Body),
                table: None,
                proofing: None,
                typing_word: None,
                numeral: ctx.opts.numeral,
                exclusions: &[],
                space_before: 0.0,
                eq_number: ctx.eq_count,
                read_line_spacing: if ctx.opts.view == ViewMode::Read { ctx.opts.read_line_spacing } else { None },
                text_spacing: ctx.opts.view == ViewMode::Read && ctx.opts.read_text_spacing,
                grid: ctx.para_grid(),
                fitted: &[],
                draft_font: ctx.opts.draft_font(),
                font_substitutes: &ctx.opts.font_substitutes,
                fit_cell: false,
            };
            Arc::new(para::layout_para_with_styles(p, &env, &ctx.styles))
        }
    }
}

#[cfg(test)]
#[path = "tests/break_then_float_more.rs"]
mod break_then_float_more;

#[cfg(test)]
mod tests {
    use super::*;
    use wordcraft_doc::Pos;
    use wordcraft_doc::para::{Anchor, Float, LINE_BREAK, Wrap, WrapText};
    use wordcraft_doc::props::LineSpacing;

    #[test]
    fn strict_balancing_remeasures_kept_lines_in_the_next_column() {
        crate::test_fonts();
        let mut doc = Document::new();
        doc.settings.compat_mode = 15;
        doc.last_section.columns.count = 2;
        let mut p = Paragraph::with_text("One two three four five six", Default::default());
        p.props.line_spacing = Some(LineSpacing::Exactly(14.0));
        p.props.keep_lines = Some(true);
        doc.body = vec![wordcraft_doc::para_block(p)];
        let p = doc.body[0].as_para().unwrap();

        crate::pass::with_flow_page(&doc, |ctx, pb| {
            let top = pb.top;
            pb.balance = Some((0, 28.1));
            pb.cap_columns();
            // A preceding floating object leaves a narrow strip of the first column, but does
            // not occupy the second column. The same kept paragraph fits there in one line.
            pb.excl.push((
                crate::Rect::new(pb.col_x(), top, pb.col_w() - 26.0, 100.0),
                false,
                None,
                WrapText::BothSides,
                crate::floats::AreaKind::Object,
            ));
            place_para_in_flow(ctx, pb, p, 0, top);

            assert_eq!(pb.pages.len(), 1, "a fitting candidate kept the balance attempt on its page");
            assert_eq!(pb.col, 1);
            assert!(
                pb.pages[0]
                    .items
                    .iter()
                    .any(|item| { matches!(item, Placed::Lines { x, l0: 0, l1: 1, story: StoryRef::Body, .. } if (*x - pb.col_x()).abs() < 0.01) })
            );
        });
    }

    #[test]
    fn strict_widow_control_releases_a_late_float_when_no_line_is_emitted() {
        crate::test_fonts();
        let mut doc = Document::new();
        doc.settings.compat_mode = 15;
        doc.last_section.columns.count = 2;
        let mut p = Paragraph::with_text(&format!("First{LINE_BREAK}Second{LINE_BREAK}Third"), Default::default());
        p.props.line_spacing = Some(LineSpacing::Exactly(14.0));
        p.props.widow_control = Some(true);
        doc.body = vec![wordcraft_doc::para_block(p)];
        let anchor = Pos::body(0, "First".len() + LINE_BREAK.len_utf8());
        let float = Float { wrap: Wrap::Square, h_rel: Anchor::Column, v_rel: Anchor::Paragraph, ..Default::default() };
        doc.insert_object(&anchor, crate::tests::rect_shape(20.0, 20.0, float), &Default::default()).unwrap();
        let p = doc.body[0].as_para().unwrap();

        crate::pass::with_flow_page(&doc, |ctx, pb| {
            let top = pb.top;
            let height = 14.1;
            pb.advance(0, top); // start in the last column of the previous page
            pb.bottom = top + height;
            pb.balance = Some((1, height));
            let mut flow = Flow::new(ctx, pb, p, (0, top));
            assert!(pb.excl.is_empty(), "the float waits for its anchor line");

            // Continue after the first line. The balance attempt can fit only one of the two lines left.
            flow.l0 = 1;
            pb.advance(0, top);
            assert!(flow.fresh(pb));
            assert!((pb.bottom - pb.top - height).abs() < 0.01);
            flow.place_due_late(ctx, pb);
            assert_eq!(pb.excl.len(), 1, "the anchor line fits before widow control");

            let fit = flow.fit_lines(ctx, pb, &[], (0.0, 0.0));
            assert_eq!(fit.l1, 2);
            let (end, widowed) = flow.settled_end(ctx, pb, &fit);
            assert_eq!((end, widowed), (1, true));
            let overflow = end == flow.l0 && flow.fresh(pb) && !widowed;
            assert!(!flow.settle_late(pb, end, overflow));
            assert!(pb.excl.is_empty(), "no text is emitted here, so no wrap area may remain here");
        });
    }
}
