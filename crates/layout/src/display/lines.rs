use super::glyphs::{Authors, check_box, text_color, upright_in_vertical};
use super::objects::{graphic_draws, inline_rect, object_draws, spun};
use super::options::{DisplayOptions, FieldShading};
use super::page::{char_box, stroke_of};
use super::paint::Stroke;
use super::{
    Block, Border, ClKind, DeleteMark, Document, Draw, InlineObject, InsertMark, LineEnd, MItem, ParaLayout, Path, Rect, Rgb, SectionStart, Spin,
    StoryRef, TextColor, Underline,
};
use crate::display::Paint;
use crate::fields::FIELD_SHADING;
use crate::para::RunLangs;
use std::sync::Arc;
use wordcraft_doc::graphic::PathSeg;
use wordcraft_doc::para::ShapeKind;
use wordcraft_doc::{Paragraph, Pos};

/// Append display items for the half-open line range `l0..l1` of a laid-out paragraph.
/// `(x, y)` positions the paragraph's left origin and the first selected line's top; later lines
/// retain their layout offsets. Includes glyphs, inline objects, decorations and requested markup.
/// `down` keeps vertical East Asian glyphs upright before the caller turns the resulting draws.
pub(super) struct LineRender<'a, 'authors, 'author_doc> {
    pub doc: &'a Document,
    pub story: StoryRef,
    pub path: &'a Path,
    pub pl: &'a ParaLayout,
    pub range: std::ops::Range<usize>,
    pub origin: (f32, f32),
    pub opts: &'a DisplayOptions,
    pub authors: &'authors Authors<'author_doc>,
    pub alpha: f32,
    pub down: bool,
}

struct LineContext<'a, 'authors, 'author_doc> {
    doc: &'a Document,
    story: StoryRef,
    path: &'a Path,
    pl: &'a ParaLayout,
    para: Option<&'a Paragraph>,
    line: &'a crate::para::Line,
    li: usize,
    x: f32,
    top: f32,
    base: f32,
    bottom: f32,
    opts: &'a DisplayOptions,
    authors: &'authors Authors<'author_doc>,
    alpha: f32,
    down: bool,
    auto: Option<Rgb>,
    /// With [`DisplayOptions::forms_data_only`], the offsets (ascending) of the paragraph's legacy
    /// form fields that show their data as text (text inputs and drop-downs).
    forms: &'a [usize],
}

impl LineContext<'_, '_, '_> {
    fn ink(&self, color: &TextColor, background: Option<Rgb>) -> Rgb {
        match (color, self.auto) {
            (TextColor::Auto, Some(rgb)) => rgb,
            _ => text_color(color, background),
        }
    }

    /// The run's highlight as drawn: none with Show highlighter marks off
    /// ([`DisplayOptions::hide_highlight`]); the text keeps it.
    fn highlight(&self, rc: &wordcraft_doc::resolve::ResolvedChar) -> Option<Rgb> {
        rc.highlight.filter(|_| !self.opts.hide_highlight)
    }
}

pub(super) fn lines(input: LineRender<'_, '_, '_>, out: &mut Vec<Draw>) {
    lines_into(input, out, None);
}

/// [`lines`] with the inline objects (pictures, shapes, groups, graphics) drawn into `objects`
/// instead of `out`, for a caller that clips them apart from the text.
pub(super) fn lines_apart(input: LineRender<'_, '_, '_>, out: &mut Vec<Draw>, objects: &mut Vec<Draw>) {
    lines_into(input, out, Some(objects));
}

fn lines_into(input: LineRender<'_, '_, '_>, out: &mut Vec<Draw>, mut objects: Option<&mut Vec<Draw>>) {
    let LineRender { doc, story, path, pl, range, origin: (x, y), opts, authors, alpha, down } = input;
    let (l0, l1) = (range.start, range.end);
    let Some(first) = pl.lines.get(l0) else { return };
    let para = doc.para(story, path);
    // Inside a text box whose shape style gives its text a colour, that is what automatic means.
    let auto = match story {
        StoryRef::Part(id) => doc.parts.get(&id).and_then(|p| p.body.auto_color),
        StoryRef::Body => None,
    };
    let forms: Vec<usize> = match para {
        Some(p) if opts.forms_data_only => p
            .objects_with_offsets()
            .filter(|(_, o)| o.legacy_form().is_some_and(|f| !matches!(f, wordcraft_doc::legacy_form::LegacyForm::CheckBox { .. })))
            .map(|(off, _)| off)
            .collect(),
        _ => Vec::new(),
    };
    // Worked out once for the lines drawn, not once per line.
    let bookmarks = match para {
        Some(p) if opts.bookmarks => bookmark_marks(p, &pl.left_out),
        _ => Vec::new(),
    };
    for li in l0..l1 {
        let Some(line) = pl.lines.get(li) else { continue };
        let top = y + (line.top - first.top);
        let base = top + (line.baseline - line.top);
        let bottom = top + line.height;
        let ctx = LineContext { doc, story, path, pl, para, line, li, x, top, base, bottom, opts, authors, alpha, down, auto, forms: &forms };
        if opts.forms_data_only {
            // Print only the data from a form: the form fields' data where it sits, nothing else.
            draw_glyph_runs(&ctx, out);
            inline_objects(&ctx, out);
            continue;
        }
        comment_backgrounds(&ctx, out);
        character_backgrounds(&ctx, out);
        draw_label_and_hyphen(&ctx, out);
        draw_glyph_runs(&ctx, out);
        proofing_marks(&ctx, out);
        tab_leaders(&ctx, out);
        inline_objects(&ctx, objects.as_deref_mut().unwrap_or(&mut *out));
        enclosures(&ctx, out);
        draw_rubies(&ctx, out);
        formatting_marks(&ctx, out);
        bookmark_brackets(&ctx, &bookmarks, out);
        bar_tabs(&ctx, out);
    }
}

/// Width of a bar tab's rule, points: a hairline (Word's PDF strokes 0.14 pt).
const BAR_TAB_WIDTH: f32 = 0.25;

/// A bar tab's rules beside line `ctx.li`: one vertical rule per bar tab, at the bar's position
/// from the column edge (from the right edge in a right-to-left paragraph, as tab stops are),
/// the line's full height, reaching up through the paragraph's space before on its first line
/// and down through its space after on its last, drawn over any text crossing it, as in Word.
fn bar_tabs(ctx: &LineContext<'_, '_, '_>, out: &mut Vec<Draw>) {
    let rp = &ctx.pl.rp;
    if ctx.line.beside || !rp.tabs.iter().any(|t| t.align == wordcraft_doc::props::TabAlign::Bar) {
        return;
    }
    let top = if ctx.li == 0 { ctx.top - rp.space_before.max(0.0) } else { ctx.top };
    let bottom = if ctx.li + 1 == ctx.pl.lines.len() { ctx.bottom + rp.space_after.max(0.0) } else { ctx.bottom };
    if !(top.is_finite() && bottom.is_finite()) || bottom <= top {
        return;
    }
    let color = ctx.auto.unwrap_or(Rgb(0, 0, 0));
    for t in rp.tabs.iter().filter(|t| t.align == wordcraft_doc::props::TabAlign::Bar && t.pos.is_finite()) {
        let at = if ctx.line.rtl { ctx.pl.col_width - t.pos } else { t.pos };
        let x = ctx.x + at;
        out.push(Draw::Line {
            x0: x,
            y0: top,
            x1: x,
            y1: bottom,
            width: BAR_TAB_WIDTH,
            color,
            stroke: Stroke::Solid,
            alpha: ctx.alpha,
            text_bg: None,
        });
    }
}

/// The grey of bookmark brackets (Word's).
pub const BOOKMARK_COLOR: Rgb = Rgb(0x80, 0x80, 0x80);

/// What Show bookmarks draws where a bookmark starts or ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BookmarkMark {
    /// Its start: a bracket opening onto its text.
    Open,
    /// Its end: a bracket closing it.
    Close,
    /// A bookmark around no text, which marks a place: an I-beam where it starts.
    Point,
}

/// The bookmark marks of `para` by byte offset, in text order, from one pass over its text, so a
/// paragraph of many bookmarks isn't scanned again for each one (#3614). Hidden bookmarks (named
/// with a leading `_`, as Word's `_Toc…`, `_Ref…` and `_GoBack` are) show nothing, as in Word. A
/// bookmark whose start and end in this paragraph have nothing shown between them (no text, and
/// no object other than markers: a picture counts) is a [`BookmarkMark::Point`]. What the layout
/// leaves out (`left_out`, in order: hidden text not shown, tracked deletions in No Markup) isn't
/// shown, so a bookmark round only that is a place too: Word draws an I-beam there. A paragraph
/// left out altogether (all of its text left out and its mark deleted or hidden, so the layout
/// joins it to the next one or gives it no room) shows none.
fn bookmark_marks(para: &Paragraph, left_out: &[std::ops::Range<usize>]) -> Vec<(usize, BookmarkMark)> {
    let mut marks = Vec::new();
    let mark_gone = para.mark.del.is_some() || para.mark.hidden == Some(true);
    if mark_gone && all_left_out(para.text.len(), left_out) {
        return marks;
    }
    // Each bookmark started and not yet ended: its mark, and the content shown (characters and
    // objects other than markers) before it.
    let mut open: std::collections::HashMap<&str, (usize, usize)> = std::collections::HashMap::new();
    let mut objects = para.objects.iter();
    let mut gone = left_out.iter().peekable();
    let mut content = 0usize;
    for (off, c) in para.text.char_indices() {
        // Past the left-out ranges that end by here; is `off` in the next one?
        while gone.next_if(|r| r.end <= off).is_some() {}
        let shown = !gone.peek().is_some_and(|r| r.start <= off);
        if c != wordcraft_doc::para::OBJ {
            content += usize::from(shown);
            continue;
        }
        let o = objects.next();
        if shown && o.is_some_and(|o| !o.is_marker()) {
            content += 1;
        }
        match o {
            Some(InlineObject::BookmarkStart { name }) if !name.starts_with('_') => {
                open.insert(name.as_str(), (marks.len(), content));
                marks.push((off, BookmarkMark::Open));
            }
            Some(InlineObject::BookmarkEnd { name }) if !name.starts_with('_') => match open.remove(name.as_str()) {
                Some((i, before)) if before == content => {
                    if let Some(m) = marks.get_mut(i) {
                        m.1 = BookmarkMark::Point;
                    }
                }
                _ => marks.push((off, BookmarkMark::Close)),
            },
            _ => {}
        }
    }
    marks
}

/// Whether `left_out` (in order, apart) covers every byte of `0..len`.
fn all_left_out(len: usize, left_out: &[std::ops::Range<usize>]) -> bool {
    let mut covered = 0usize;
    for r in left_out {
        if r.start > covered {
            return false;
        }
        covered = covered.max(r.end);
    }
    covered >= len
}

/// File › Options › Advanced › Show bookmarks: a grey bracket as tall as the line's caret where
/// each bookmark on it starts and ends, opening towards its text (to the right in left-to-right
/// text, to the left in right-to-left text), and an I-beam where one marks a place. They take no
/// room: the text doesn't move when they are shown. A bookmark is a place in the text, not text, so
/// one whose markers are in text left out still shows where that text would be, as in Word.
fn bookmark_brackets(ctx: &LineContext<'_, '_, '_>, marks: &[(usize, BookmarkMark)], out: &mut Vec<Draw>) {
    let line = ctx.line;
    // A paragraph the layout leaves out altogether has lines of no height: nothing to draw.
    if line.height <= 0.0 {
        return;
    }
    let from = marks.partition_point(|(off, _)| *off < line.start);
    let to = marks.partition_point(|(off, _)| *off < line.stop).max(from);
    let clusters = ctx.pl.clusters.get(line.c0..line.c1).unwrap_or_default();
    // As tall as the caret on the line.
    let (asc, desc) = ctx.pl.caret_metrics(ctx.li);
    let (top, bottom) = (ctx.base - asc, ctx.base + desc);
    let tick = ((bottom - top) * 0.2).clamp(1.0, 4.0);
    let rule = |x0: f32, y0: f32, x1: f32, y1: f32| Draw::Line {
        x0,
        y0,
        x1,
        y1,
        width: 0.75,
        color: BOOKMARK_COLOR,
        stroke: Stroke::Solid,
        alpha: ctx.alpha,
        text_bg: None,
    };
    for &(off, mark) in marks.get(from..to).unwrap_or_default() {
        // The bookmark's own marker on the line.
        let i = clusters.partition_point(|c| c.start < off);
        if !clusters.get(i).is_some_and(|c| c.start == off) {
            continue;
        }
        let k = line.c0 + i;
        let Some(left) = line.cl_left(k) else { continue };
        let x = ctx.x + left;
        out.push(rule(x, top, x, bottom));
        // Which way the ticks at the top and bottom point.
        let ahead = if line.cl_rtl(k) { -tick } else { tick };
        let (a, b) = match mark {
            BookmarkMark::Open => (x, x + ahead),
            BookmarkMark::Close => (x - ahead, x),
            BookmarkMark::Point => (x - tick / 2.0, x + tick / 2.0),
        };
        let (a, b) = (a.min(b), a.max(b));
        out.push(rule(a, top, b, top));
        out.push(rule(a, bottom, b, bottom));
    }
}

/// The face runs of cluster `k`, when its glyphs come from several faces (see
/// [`crate::para::ParaLayout::faces`]).
fn faces_of(pl: &crate::para::ParaLayout, k: usize) -> Option<&[crate::para::FaceRun]> {
    pl.faces.binary_search_by_key(&k, |(i, _)| *i).ok().and_then(|i| pl.faces.get(i)).map(|(_, r)| r.as_slice())
}

/// A glyph run's next cluster and, of a cluster in several faces, its next face run.
type RunNext = (usize, usize);

/// The glyphs of one run from cluster `start` up to `stop`, all in style `style_index`, and the
/// cluster and face run (`seg`) after it. A cluster whose glyphs come from several faces (a field
/// result mixing scripts, #2491) is a run of its own per face: `face_run` is the one drawn.
fn collect_glyph_run(
    ctx: &LineContext<'_, '_, '_>,
    start: usize,
    style_index: u32,
    style: &crate::para::StyleRun,
    (stop, face_run, seg): (usize, Option<&crate::para::FaceRun>, usize),
) -> (RunNext, Vec<(u32, f32, f32)>, String, Vec<std::ops::Range<usize>>, Option<Arc<str>>) {
    let (pl, para, line, x) = (ctx.pl, ctx.para, ctx.line, ctx.x);
    let si = style_index;
    let st = style;
    let mut k = start;
    let stop = stop.min(line.c1);
    let run = pl.clusters.get(start..stop.min(pl.clusters.len()).max(start)).unwrap_or_default();
    let (n_glyphs, n_bytes) = run
        .iter()
        .take_while(|cluster| cluster.style == si)
        .filter(|cluster| matches!(cluster.kind, ClKind::Text | ClKind::Space))
        .fold((0usize, 0usize), |(glyphs, bytes), cluster| {
            (glyphs + cluster.g1.saturating_sub(cluster.g0) as usize, bytes + cluster.end.saturating_sub(cluster.start))
        });
    let mut glyphs = Vec::with_capacity(n_glyphs);
    let mut text = String::with_capacity(n_bytes);
    let mut ranges: Vec<std::ops::Range<usize>> = Vec::with_capacity(n_glyphs);
    let symbol_font = wordcraft_doc::symbol_fonts::is_symbol_font(&st.rc.font);
    // The run's language: that of its first letter. A letter in another language (East Asian or
    // complex-script text with a language of its own) starts a new run, so each keeps its own.
    let mut lang: Option<Option<&Arc<str>>> = None;
    while k < stop {
        let Some(c) = pl.clusters.get(k) else { break };
        if k > start && (c.style != si || faces_of(pl, k).is_some() || face_run.is_some()) {
            break;
        }
        if k > start && line.shift_at(k) != line.shift_at(start) {
            break;
        }
        if matches!(c.kind, ClKind::Text) && !symbol_font {
            let t = para.and_then(|p| p.text.get(c.start..c.end)).unwrap_or("");
            if let Some(here) = t.chars().find_map(|ch| RunLangs::class(&st.rc, ch)).map(|class| st.langs.get(class)) {
                match lang {
                    None => lang = Some(here),
                    Some(l) if l != here => break,
                    Some(_) => {}
                }
            }
        }
        let cx = x + line.cl_left(k).unwrap_or(0.0);
        let base = ctx.base + line.shift_at(k);
        if matches!(c.kind, ClKind::Text | ClKind::Space) {
            let a = text.len();
            // An object's cluster (a field, a note number) stands for the text it shows.
            let mut shown = None;
            if let Ok(i) = pl.shown.binary_search_by_key(&k, |(i, _, _)| *i)
                && let Some((_, s, r)) = pl.shown.get(i)
            {
                // All Caps field results read as the capitals drawn (#1473). `r` holds
                // byte ranges into `s`, so a character whose capital has another UTF-8
                // length keeps its own form and every range still lands where it did.
                text.extend(s.chars().map(|ch| {
                    let up = crate::para::caps_char(&st.rc, ch);
                    if up.len_utf8() == ch.len_utf8() { up } else { ch }
                }));
                shown = Some(r);
            } else if let Some(p) = para {
                let t = p.text.get(c.start..c.end).unwrap_or("");
                // Symbol-font characters (Wingdings…) read as the Unicode symbols drawn.
                if symbol_font {
                    text.push_str(&wordcraft_doc::symbol_fonts::map_text(&st.rc.font, t));
                } else if st.rc.caps || st.rc.small_caps {
                    // All Caps and Small Caps read as the capitals drawn (#1473), one
                    // character each, so a glyph never stands for two cases (ß stays ß).
                    text.extend(t.chars().map(|ch| crate::para::caps_char(&st.rc, ch)));
                } else {
                    text.push_str(t);
                }
            }
            let b = text.len();
            let cg = pl.glyphs.get(c.g0 as usize..c.g1 as usize).unwrap_or(&[]);
            if let Some(shown) = shown
                && cg.len() > 1
            {
                // A whole field result is one cluster of many glyphs: each glyph gets the
                // text it was shaped from (a ligature its letters), not the whole text as
                // one ligature. Without that, a character each (the last takes any remainder).
                let bounds: Vec<usize> = text.get(a..b).unwrap_or("").char_indices().map(|(i, _)| a + i).collect();
                let known = shown.len() == cg.len();
                for (n, g) in cg.iter().enumerate() {
                    let r = match shown.get(n).filter(|_| known) {
                        Some(r) => (a + r.start).min(b)..(a + r.end).min(b),
                        None => {
                            let from = bounds.get(n).or(bounds.last()).copied().unwrap_or(a);
                            let to = if n + 1 == cg.len() { b } else { bounds.get(n + 1).copied().unwrap_or(b) };
                            from..to
                        }
                    };
                    // Of a cluster in several faces, only this run's glyphs.
                    if face_run.is_some_and(|f| !f.glyphs.contains(&(c.g0 + n as u32))) {
                        continue;
                    }
                    glyphs.push((g.gid, cx + g.dx, base - st.shift - g.dy));
                    ranges.push(r.start..r.end.max(r.start));
                }
                if face_run.is_some() {
                    // Its text: what these glyphs were shaped from.
                    let from = ranges.iter().map(|r| r.start).min().unwrap_or(a);
                    let to = ranges.iter().map(|r| r.end).max().unwrap_or(from).max(from);
                    text = text.get(from..to).unwrap_or("").to_string();
                    for r in &mut ranges {
                        *r = r.start.saturating_sub(from)..r.end.saturating_sub(from);
                    }
                    // The cluster's next run, or the cluster after it.
                    let next = if faces_of(pl, k).is_some_and(|r| seg + 1 < r.len()) { (k, seg + 1) } else { (k + 1, 0) };
                    let lang = lang.unwrap_or(st.langs.latin.as_ref()).cloned();
                    return (next, glyphs, text, ranges, lang);
                }
                k += 1;
                continue;
            }
            if cg.is_empty() {
                // No glyph of its own (the second letter of a ligature such as لا): its
                // text belongs to the glyphs before it.
                let from = ranges.last().map(|r| r.start);
                for r in ranges.iter_mut().rev().take_while(|r| Some(r.start) == from) {
                    r.end = b;
                }
            }
            for g in cg {
                glyphs.push((g.gid, cx + g.dx, base - st.shift - g.dy));
                ranges.push(a..b);
            }
        }
        k += 1;
    }
    // Text with no letters (digits, punctuation) takes the run's own language.
    let lang = lang.unwrap_or(st.langs.latin.as_ref()).cloned();
    ((k, 0), glyphs, text, ranges, lang)
}

/// Where a glyph run starting at cluster `k` (at paragraph offset `at`) must end: the line's end,
/// or with [`DisplayOptions::forms_data_only`] the cluster itself, which is drawn only when it
/// shows a form field's data (`None` otherwise).
fn run_stop(ctx: &LineContext<'_, '_, '_>, k: usize, at: usize) -> Option<usize> {
    if !ctx.opts.forms_data_only {
        if !form_shading_on(ctx) {
            return Some(ctx.line.c1);
        }
        // With Form Field Shading, a form field's text is a run of its own (drawn on the grey),
        // and the text around it runs up to it.
        let field = is_form_cluster(ctx, k);
        let end = (k + 1..ctx.line.c1)
            .find(|&j| ctx.pl.clusters.get(j).is_some_and(|c| if field { c.start != at } else { is_form_cluster(ctx, j) }))
            .unwrap_or(ctx.line.c1);
        return Some(end);
    }
    ctx.forms.binary_search(&at).ok().map(|_| k + 1)
}

fn draw_glyph_runs(ctx: &LineContext<'_, '_, '_>, out: &mut Vec<Draw>) {
    let (doc, pl, line, x, opts, authors, alpha, down) = (ctx.doc, ctx.pl, ctx.line, ctx.x, ctx.opts, ctx.authors, ctx.alpha, ctx.down);
    let (mut k, mut seg) = (line.c0, 0);
    while k < line.c1 {
        let Some(c) = pl.clusters.get(k) else { break };
        let face_run = faces_of(pl, k).and_then(|r| r.get(seg));
        let si = face_run.map_or(c.style, |r| r.style);
        let Some(st) = pl.styles.get(si as usize) else {
            (k, seg) = (k + 1, 0);
            continue;
        };
        let data_only = opts.forms_data_only;
        let Some(stop) = run_stop(ctx, k, c.start) else {
            (k, seg) = (k + 1, 0);
            continue;
        };
        let (run_start, first_seg) = (k, seg == 0);
        let ((run_end, next_seg), mut glyphs, text, ranges, lang) = collect_glyph_run(ctx, run_start, si, st, (stop, face_run, seg));
        (k, seg) = (run_end, next_seg);
        let base = ctx.base + line.shift_at(run_start);
        let rc = &st.rc;
        let m = &opts.revisions;
        // Without markup a deletion is never drawn as ordinary text, even in a layout that
        // kept it; nor when its mark is Hidden.
        if rc.del.is_some() && ((!opts.markup && !opts.original) || (opts.markup && m.hides_deletion(doc.move_name(rc.del).is_some()))) {
            continue;
        }
        let shown = opts.markup && m.insertions_deletions;
        let del = rc.del.filter(|_| shown);
        let ins = rc.ins.filter(|_| shown && del.is_none());
        let author = |r: u32| authors.color(r);
        // Moved text: the Moves marks and colours (by default green, double strikethrough
        // where it was, double underline where it went).
        let moved_to = doc.move_name(ins).is_some();
        let moved_from = del.is_some() && doc.move_name(del).is_some();
        // Moved text marked (none) is plain text, its colour setting aside (Word for Mac).
        let plain_move = (moved_from && m.move_from_mark == DeleteMark::None) || (moved_to && m.move_to_mark == InsertMark::None);
        let color = match (ins, del) {
            _ if plain_move => text_color(&rc.color, rc.shading.or(ctx.highlight(rc))),
            (_, Some(r)) if moved_from => m.move_from_color.unwrap_or_else(|| author(r)),
            (Some(r), _) if moved_to => m.move_to_color.unwrap_or_else(|| author(r)),
            (Some(r), _) => m.insert_color.unwrap_or_else(|| author(r)),
            (None, Some(r)) => m.delete_color.unwrap_or_else(|| author(r)),
            _ => ctx.ink(&rc.color, rc.shading.or(ctx.highlight(rc))),
        };
        // The highlight or shading drawn under this run (as filled in the backgrounds pass),
        // else a form field's grey.
        let form_bg = (form_shading_on(ctx) && is_form_cluster(ctx, run_start)).then_some(FIELD_SHADING);
        let text_bg = ctx.highlight(rc).or(rc.shading).or(form_bg);
        let ins_mark = ins.map(|_| if moved_to { m.move_to_mark } else { m.insert_mark });
        let del_mark = del.map(|_| if moved_from { m.move_from_mark } else { m.delete_mark });
        if del_mark == Some(DeleteMark::Caret) {
            // A caret where the text was, instead of the text (once for a cluster in several faces).
            if !data_only
                && first_seg
                && let Some(cx) = line.cl_left(run_start).map(|c| x + c)
            {
                let h = st.size * 0.3;
                let w = (st.size / 18.0).max(0.6);
                out.push(Draw::Line {
                    x0: cx - h * 0.6,
                    y0: base + 1.0,
                    x1: cx,
                    y1: base + 1.0 - h,
                    width: w,
                    color,
                    stroke: Stroke::Solid,
                    alpha,
                    text_bg,
                });
                out.push(Draw::Line {
                    x0: cx,
                    y0: base + 1.0 - h,
                    x1: cx + h * 0.6,
                    y1: base + 1.0,
                    width: w,
                    color,
                    stroke: Stroke::Solid,
                    alpha,
                    text_bg,
                });
            }
            continue;
        }
        if del_mark == Some(DeleteMark::Hash) {
            // Each deleted character shows as #.
            let gid = st.face.glyph_for('#');
            for g in &mut glyphs {
                g.0 = gid;
            }
        }
        let synth_bold = st.synth_bold || ins_mark == Some(InsertMark::Bold) || del_mark == Some(DeleteMark::Bold);
        let synth_italic = st.synth_italic || ins_mark == Some(InsertMark::Italic) || del_mark == Some(DeleteMark::Italic);
        // Text effects draw the letters from their outlines; the glyphs stay, invisible, for
        // the PDF's text. Not for colour glyphs (no outlines), top-to-bottom text with upright
        // characters (their outlines would lie on their side), `#` deletion marks, or WordArt
        // in revision colours.
        let upright = down && (rc.vert || text.chars().any(upright_in_vertical));
        let art =
            (!upright && !glyphs.is_empty() && del_mark != Some(DeleteMark::Hash) && (rc.text_effects.is_none() || ins.is_none() && del.is_none()))
                .then(|| crate::wordart::run_effects(rc, color))
                .flatten()
                .filter(|_| !st.face.has_color_glyphs());
        // Effects that change nothing but the colour (Word writes them on ordinary text) draw
        // as ordinary glyphs, in the solid fill's colour when there is one.
        let (art, glyph_color) = match art {
            Some(fx) if fx.is_plain() => (None, fx.solid_fill_color().unwrap_or(color)),
            a => (a, color),
        };
        let has_art = art.is_some();
        if let Some(mut fx) = art {
            if synth_bold {
                crate::wordart::embolden(&mut fx, color, st.size);
            }
            let path = crate::wordart::glyph_path(&st.face, st.size, &glyphs, synth_italic);
            out.push(Draw::Art { path, fx: Box::new(fx), color, alpha, text_bg });
        }
        if !glyphs.is_empty() {
            let run = Draw::Glyphs {
                face: st.face,
                size: st.size,
                glyphs,
                color: glyph_color,
                alpha: if has_art { 0.0 } else { alpha },
                synth_bold,
                synth_italic,
                text,
                link: rc.link.clone(),
                ranges,
                text_bg,
                x_scale: rc.scale / 100.0,
                missing_widths: st.missing_widths(),
                list_label: false,
                lang,
            };
            if down && rc.vert {
                // 縦中横: the run stands upright across the line (see [`tate_chu_yoko`]).
                let start = x + line.cl_left(run_start).unwrap_or(0.0);
                // A bidirectional line's visible boxes stop at its last cluster: a run that ends
                // the line ends at that cluster's trailing edge.
                let end = x + match line.vis.last() {
                    Some(last) if run_end == line.c1 => last.trailing(),
                    _ => line.cl_left(run_end).unwrap_or(0.0),
                };
                out.extend(tate_chu_yoko(run, (start, end), base));
            } else {
                out.push(run);
            }
        }
        if data_only {
            continue;
        }
        let marks = (ins_mark, del_mark);
        run_decorations(ctx, (run_start, run_end), st, color, marks, text_bg, out);
    }
}

/// The underline, strikethrough and emphasis marks across the glyph run `run_start..run_end`
/// drawn in `color`, with the revision marks `(ins_mark, del_mark)`.
fn run_decorations(
    ctx: &LineContext<'_, '_, '_>,
    (run_start, run_end): (usize, usize),
    st: &crate::para::StyleRun,
    color: Rgb,
    (ins_mark, del_mark): (Option<InsertMark>, Option<DeleteMark>),
    text_bg: Option<Rgb>,
    out: &mut Vec<Draw>,
) {
    let (pl, line, x, base) = (ctx.pl, ctx.line, ctx.x, ctx.base);
    let rc = &st.rc;
    // Decorations across the run (underline skips trailing spaces of the line). Right-to-left
    // text inside a run can split it into several visual spans.
    let mut end_k = run_end;
    while end_k > run_start
        && pl.clusters.get(end_k - 1).is_some_and(|c| matches!(c.kind, ClKind::Space | ClKind::Marker | ClKind::LineBreak))
        && end_k == line.c1
    {
        end_k -= 1;
    }
    let underline = match (ins_mark, del_mark) {
        (Some(InsertMark::Underline), _) | (_, Some(DeleteMark::Underline)) => Underline::Single,
        (Some(InsertMark::DoubleUnderline), _) | (_, Some(DeleteMark::DoubleUnderline)) => Underline::Double,
        _ => rc.underline,
    };
    let double = rc.double_strike || del_mark == Some(DeleteMark::DoubleStrikethrough);
    let struck = rc.strike || double || ins_mark == Some(InsertMark::Strikethrough) || del_mark == Some(DeleteMark::Strikethrough);
    // Decorations follow the baseline of their clusters (`w:textAlignment` can shift parts of a
    // run, such as an inline picture and the text after it in the same character style).
    let mut decor_start = run_start;
    while decor_start < end_k && (underline != Underline::None || struck) {
        let shift = line.shift_at(decor_start);
        let mut decor_end = decor_start + 1;
        while decor_end < end_k && line.shift_at(decor_end) == shift {
            decor_end += 1;
        }
        let base = base + shift;
        decor_span(ctx, (decor_start, decor_end), st, (base, color, text_bg), (underline, struck, double), (ins_mark, del_mark), out);
        decor_start = decor_end;
    }
    // Emphasis marks (Font › Emphasis mark): one over (or under) each character.
    if rc.emphasis != wordcraft_doc::props::EmphasisMark::None {
        let script = MarkScript::of(rc.lang_ea.as_deref());
        for kk in run_start..end_k {
            if pl.clusters.get(kk).is_none_or(|c| c.kind != ClKind::Text) {
                continue;
            }
            let a = x + line.cl_left(kk).unwrap_or(0.0);
            let b = x + line.cl_right(kk).unwrap_or(a - x);
            out.push(emphasis_mark(rc.emphasis, script, (a + b) / 2.0, base + line.shift_at(kk) - st.shift, st.size, color));
        }
    }
}

/// The underline and strikethrough across clusters `k0..k1` of a run in style `st`, all on
/// baseline `base`.
fn decor_span(
    ctx: &LineContext<'_, '_, '_>,
    (k0, k1): (usize, usize),
    st: &crate::para::StyleRun,
    (base, color, text_bg): (f32, Rgb, Option<Rgb>),
    (underline, struck, double): (Underline, bool, bool),
    (ins_mark, del_mark): (Option<InsertMark>, Option<DeleteMark>),
    out: &mut Vec<Draw>,
) {
    let (pl, line, x, alpha) = (ctx.pl, ctx.line, ctx.x, ctx.alpha);
    let rc = &st.rc;
    let (ucentre, uthick, scentre, sthick) = decoration_lines(st);
    for (x0, x1) in line.spans(k0, k1).into_iter().map(|(a, b)| (x + a, x + b)).filter(|(a, b)| b > a) {
        if underline != Underline::None {
            let uy = base - st.shift + ucentre;
            let ucolor = rc.underline_color.unwrap_or(color);
            if underline == Underline::Words {
                for (a, b) in word_spans(pl, line, (k0, k1), x, (x0, x1)) {
                    out.push(Draw::Line { x0: a, y0: uy, x1: b, y1: uy, width: uthick, color: ucolor, stroke: Stroke::Solid, alpha, text_bg });
                }
            } else {
                // A revision mark's double underline keeps its own double line.
                let marked = matches!((ins_mark, del_mark), (Some(InsertMark::DoubleUnderline), _) | (_, Some(DeleteMark::DoubleUnderline)));
                let (centre, w, stroke) = if marked { (ucentre, uthick, Stroke::Double) } else { underline_line(underline, st, ucentre, uthick) };
                let uy = base - st.shift + centre;
                out.push(Draw::Line { x0, y0: uy, x1, y1: uy, width: w, color: ucolor, stroke, alpha, text_bg });
            }
        }
        if struck {
            let sy = base - st.shift - scentre;
            let (width, stroke) = strike_line(double, sthick);
            out.push(Draw::Line { x0, y0: sy, x1, y1: sy, width, color, stroke, alpha, text_bg });
        }
    }
}

/// The run's underline (centre below the baseline, thickness) and strikethrough (centre above
/// the baseline, thickness), in points at the drawn size. As Word draws them, they come from the
/// font: the underline from its `post` table, the strikethrough from its `OS/2` table. A font
/// without usable values falls back to 0.12 and 0.28 of the size, `size / 18` thick. Lines are
/// at least 0.25 pt thick.
fn decoration_lines(st: &crate::para::StyleRun) -> (f32, f32, f32, f32) {
    const MIN_THICK: f32 = 0.25;
    let size = st.size;
    let face = st.face.get();
    let fallback = (size / 18.0).max(0.5);
    let (uc, ut) = face.underline_metrics().map_or((size * 0.12, fallback), |(c, t)| (c as f32 * size, (t as f32 * size).max(MIN_THICK)));
    let (sc, sw) = face.strikeout_metrics().map_or((size * 0.28, fallback), |(c, t)| (c as f32 * size, (t as f32 * size).max(MIN_THICK)));
    (uc, ut, sc, sw)
}

/// An underline of `style` for the run `st` whose single underline is centred `ucentre` below
/// the baseline and is `uthick` thick: (centre below the baseline, line width, stroke). Single,
/// words-only and dashed underlines use the single underline's line; double, thick, heavy and
/// wavy underlines the band from [`underline_band`] (a heavy dashed underline is the thick
/// underline's line, drawn in its pattern).
fn underline_line(style: Underline, st: &crate::para::StyleRun, ucentre: f32, uthick: f32) -> (f32, f32, Stroke) {
    let stroke = stroke_of(style);
    if !matches!(style, Underline::Double | Underline::Wave | Underline::DoubleWave | Underline::WavyHeavy) && !style.is_heavy() {
        return (ucentre, uthick, stroke);
    }
    let b = underline_band(ucentre - uthick / 2.0, uthick, st.size);
    match style {
        Underline::Double => {
            let height = 2.0 * b.line + b.gap;
            // Each line's share of the band, in thousandths (at most a half).
            let line = (b.line / height * 1000.0).round().clamp(0.0, 500.0) as u16;
            (b.top + height / 2.0, height, Stroke::UnderlineDouble { line })
        }
        Underline::Wave | Underline::DoubleWave | Underline::WavyHeavy => (b.top + b.wave / 2.0, b.wave, stroke),
        _ => (b.top + (b.line + b.gap) / 2.0, b.line + b.gap, stroke),
    }
}

/// The band a double, thick or wavy underline fills, in points below the baseline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct UnderlineBand {
    /// The top of the band (of a double underline's upper line).
    pub top: f32,
    /// The thickness of each of a double underline's lines.
    pub line: f32,
    /// The room between a double underline's lines.
    pub gap: f32,
    /// The height a wavy underline's centre line spans, from `top`.
    pub wave: f32,
}

/// The band of a double, thick or wavy underline for a font whose single underline's top is
/// `top` below the baseline and which is `thick` thick, at `size` points. A double underline is
/// two lines `line` thick, `gap` apart, from `top`; a thick underline runs from `top` to the top
/// of the double's lower line; a wavy underline's centre line runs from `top` down `wave`.
///
/// Fitted to Microsoft 365 Word (16.0, compatibility mode 15), measured 2026-11-14 in its PDF
/// export of synthetic documents: Times New Roman (`post` underline position -223, thickness
/// 100, 2048 units per em) and Arial (-217, 150) at 8, 11, 14, 24 and 36 pt, double, thick,
/// wave and wavyDouble underlines. Word puts every edge on a 0.12 pt grid; this rule gives every
/// measured edge to within 0.10 pt:
/// - `line = max(0.52 x thick, 0.24)`, `gap = max(size / 20, 0.96)`;
/// - `top` is the single underline's top raised by `max(0.052 x size, min(1.2 x thick, 0.66))`
///   (but never above the baseline);
/// - `wave = max(0.75 x (line + gap) - 0.27, 0.36)`.
pub(crate) fn underline_band(top: f32, thick: f32, size: f32) -> UnderlineBand {
    let finite = |v: f32| if v.is_finite() { v.clamp(0.0, 1638.0) } else { 0.0 };
    let (top, thick, size) = (finite(top), finite(thick), finite(size));
    let line = (0.52 * thick).max(0.24);
    let gap = (size / 20.0).max(0.96);
    let top = (top - (0.052 * size).max((1.2 * thick).min(0.66))).max(0.0);
    let wave = (0.75 * (line + gap) - 0.27).max(0.36);
    UnderlineBand { top, line, gap, wave }
}

/// The East Asian language family that picks an emphasis mark's shape, as Word does from the
/// run's East Asian language (`w:lang/@w:eastAsia`, ECMA-376 17.3.2.20).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MarkScript {
    /// Japanese, every other language and untagged text.
    Default,
    /// Simplified Chinese: `zh` other than Traditional (`zh-CN`, `zh-SG`, `zh-Hans`, bare `zh`).
    Simplified,
    /// Traditional Chinese: `zh` with region `TW`, `HK` or `MO`, or script `Hant`.
    Traditional,
    /// Korean: `ko` in any region.
    Korean,
}

impl MarkScript {
    /// The family of the language tag `lang` (case-insensitive, `-` or `_` separators).
    fn of(lang: Option<&str>) -> Self {
        let Some(lang) = lang else { return Self::Default };
        let mut parts = lang.split(['-', '_']).map(str::trim);
        let primary = parts.next().unwrap_or("");
        if primary.eq_ignore_ascii_case("ko") {
            return Self::Korean;
        }
        if !primary.eq_ignore_ascii_case("zh") {
            return Self::Default;
        }
        if parts.any(|p| ["tw", "hk", "mo", "hant"].iter().any(|t| p.eq_ignore_ascii_case(t))) { Self::Traditional } else { Self::Simplified }
    }
}

/// An emphasis mark `mark` for a character centred at `cx` on baseline `base`, in a font of
/// `size` points, in the shape Word gives East Asian language family `script`: a dot or a hollow
/// circle above, a comma (sesame) above, or a dot below.
///
/// Sizes and places are Word's, in units of `size` (measured in Word's PDF export), all centred
/// on the character:
///
/// | mark | language | shape | centre |
/// |---|---|---|---|
/// | dot | default (Japanese, others, untagged) | filled, 0.12 across | 1.065 above the baseline |
/// | dot | Simplified Chinese | the dot below | |
/// | dot | Traditional Chinese | filled, 0.200 wide x 0.205 tall | 0.905 above |
/// | dot | Korean | filled, 0.095 wide x 0.100 tall | 0.916 above |
/// | circle | Traditional Chinese | ring 0.215 x 0.215 over its 0.03 stroke | 0.885 above |
/// | circle | every other language | ring 0.21 wide x 0.195 tall over its 0.041 stroke | 1.065 above |
/// | underDot | every language | filled, 0.1275 wide x 0.135 tall | 0.31 below |
///
/// The comma, in every language, is an ideographic comma stroke 0.225 wide (from 0.0675 left of
/// the centre) and 0.2325 tall (from 1.143 to 0.911 above the baseline), pointed at its top left
/// and swelling to a round end at the bottom right.
fn emphasis_mark(mark: wordcraft_doc::props::EmphasisMark, script: MarkScript, cx: f32, base: f32, size: f32, color: Rgb) -> Draw {
    use wordcraft_doc::props::EmphasisMark as E;
    let size = if size.is_finite() { size.clamp(1.0, 1638.0) } else { 12.0 };
    // A point `u` across from the centre and `v` below the baseline, in units of the size.
    let at = |u: f32, v: f32| (cx + u * size, base + v * size);
    let shape = |w: f32, h: f32, cy: f32, fill: bool, stroke_width: f32| {
        let (x, y) = at(-w / 2.0, cy - h / 2.0);
        Draw::Shape {
            rect: Rect::new(x, y, w * size, h * size),
            kind: ShapeKind::Ellipse,
            fill: fill.then_some(Paint::Solid(color, 1.0)),
            stroke: (!fill).then_some(color),
            stroke_width: stroke_width * size,
            dash: Vec::new(),
            cap: Default::default(),
            effects: Default::default(),
            corner: None,
        }
    };
    match mark {
        // The ring's rect is its outer extent less the stroke.
        E::Circle if script == MarkScript::Traditional => shape(0.215 - 0.03, 0.215 - 0.03, -0.885, false, 0.03),
        E::Circle => shape(0.21 - 0.041, 0.195 - 0.041, -1.065, false, 0.041),
        E::UnderDot => shape(0.1275, 0.135, 0.31, true, 0.0),
        E::Dot if script == MarkScript::Simplified => shape(0.1275, 0.135, 0.31, true, 0.0),
        E::Dot if script == MarkScript::Traditional => shape(0.200, 0.205, -0.905, true, 0.0),
        E::Dot if script == MarkScript::Korean => shape(0.095, 0.100, -0.916, true, 0.0),
        E::Comma => {
            let mv = |u: f32, v: f32| {
                let (x, y) = at(u, v);
                PathSeg::Move(x, y)
            };
            let cubic = |u1: f32, v1: f32, u2: f32, v2: f32, u: f32, v: f32| {
                let ((x1, y1), (x2, y2), (x, y)) = (at(u1, v1), at(u2, v2), at(u, v));
                PathSeg::Cubic(x1, y1, x2, y2, x, y)
            };
            Draw::Path {
                segs: vec![
                    // From the pointed top-left tip down the upper edge to the right of the end,
                    mv(-0.0675, -1.143),
                    cubic(0.0, -1.13, 0.09, -1.08, 0.1575, -0.96),
                    // round under the end,
                    cubic(0.1575, -0.93, 0.12, -0.911, 0.07, -0.911),
                    // and back up the lower edge to the tip.
                    cubic(-0.01, -0.911, -0.01, -1.0, -0.0675, -1.143),
                    PathSeg::Close,
                ],
                fill: Some(Paint::Solid(color, 1.0)),
                stroke: None,
                stroke_width: 0.0,
                dash: Vec::new(),
                cap: Default::default(),
            }
        }
        _ => shape(0.12, 0.12, -1.065, true, 0.0),
    }
}

/// The words among clusters `k0..k1` that lie inside `(x0, x1)`, as their left and right edges:
/// a Words underline draws one line per word, since flat-ended lines per letter would show seams
/// where they meet.
fn word_spans(pl: &ParaLayout, line: &crate::para::Line, (k0, k1): (usize, usize), x: f32, (x0, x1): (f32, f32)) -> Vec<(f32, f32)> {
    let mut words: Vec<(f32, f32)> = Vec::new();
    // A space ends a word even when condensed spacing leaves it no width.
    let mut apart = true;
    for k in k0..k1 {
        let Some(c) = pl.clusters.get(k) else { continue };
        // A bookmark or comment anchor inside a word takes no room and doesn't part it.
        if c.kind == ClKind::Marker {
            continue;
        }
        if c.kind != ClKind::Text {
            apart = true;
            continue;
        }
        let a = x + line.cl_left(k).unwrap_or(0.0);
        let b = x + line.cl_right(k).unwrap_or(a - x);
        if a < x0 - 0.01 || b > x1 + 0.01 {
            apart = true;
            continue; // drawn with its own span
        }
        match words.last_mut() {
            Some(w) if !apart && a <= w.1 + 0.01 && b >= w.0 - 0.01 => *w = (w.0.min(a), w.1.max(b)),
            _ => words.push((a, b)),
        }
        apart = false;
    }
    words
}

fn comment_backgrounds(ctx: &LineContext<'_, '_, '_>, out: &mut Vec<Draw>) {
    let Some(para) = ctx.para.filter(|_| ctx.opts.markup && ctx.opts.revisions.comments) else { return };
    // Starts still open in this paragraph, by comment id. Only comments the document has are
    // shaded, and an end shades from the paragraph start only when its start is in an earlier
    // paragraph (the page's carry says so): an end left alone (its start deleted or never there)
    // shades nothing (#3504). A paragraph inside a range begun earlier and ending later is
    // shaded all over.
    let carry = ctx.authors.comment_carry(ctx.story, ctx.path);
    let mut open: Vec<(u32, usize)> = Vec::new();
    let mut ranges = Vec::new();
    if carry.is_some_and(|c| c.through) {
        ranges.push((0, para.len()));
    }
    for (off, o) in para.objects_with_offsets() {
        match o {
            InlineObject::CommentStart { id } if ctx.doc.comments.contains_key(id) => open.push((*id, off)),
            InlineObject::CommentEnd { id } if ctx.doc.comments.contains_key(id) => {
                if let Some(k) = open.iter().position(|(i, _)| i == id) {
                    let (_, start) = open.remove(k);
                    ranges.push((start, off));
                } else if carry.is_some_and(|c| c.ending.contains(id)) {
                    ranges.push((0, off));
                }
            }
            _ => {}
        }
    }
    ranges.extend(open.into_iter().map(|(_, start)| (start, para.len())));
    // Overlapping comments shade their union once.
    ranges.sort_unstable();
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (start, end) in ranges {
        match merged.last_mut() {
            Some(last) if start <= last.1 => last.1 = last.1.max(end),
            _ => merged.push((start, end)),
        }
    }
    for (start, end) in merged {
        if end <= ctx.line.start || start >= ctx.line.stop {
            continue;
        }
        for (x0, x1) in ctx.pl.x_spans(ctx.li, start.max(ctx.line.start), end.min(ctx.line.stop)) {
            if x1 > x0 {
                out.push(Draw::Fill {
                    rect: Rect::new(ctx.x + x0, ctx.top, x1 - x0, ctx.line.height),
                    color: Rgb(0xEF, 0xE3, 0xF7),
                    alpha: ctx.alpha,
                    text_bg: false,
                });
            }
        }
    }
}

/// Paint highlights and shading before glyphs, grouping adjacent equal character borders.
fn character_backgrounds(ctx: &LineContext<'_, '_, '_>, out: &mut Vec<Draw>) {
    // At-least spacing adds room above the text. Keep that room unfilled, using the
    // tallest text's single-spacing extent and aligning the band with the line bottom.
    let (band_top, band_height) = if matches!(ctx.pl.rp.line_spacing, wordcraft_doc::props::LineSpacing::AtLeast(_)) {
        let height = (ctx.line.text_asc + ctx.line.text_desc).clamp(0.0, ctx.line.height.max(0.0));
        (ctx.bottom - height, height)
    } else {
        (ctx.top, ctx.line.band_height())
    };
    // Field shading and Form Field Shading go first: a run's own shading or highlight is drawn
    // over them.
    field_shading(ctx, band_top, band_height, out);
    form_field_shading(ctx, band_top, band_height, out);
    let mut open: Option<(Border, f32, f32)> = None;
    for k in ctx.line.c0..ctx.line.c1 {
        let (Some(cluster), Some(left), Some(right)) = (ctx.pl.clusters.get(k), ctx.line.cl_left(k), ctx.line.cl_right(k)) else { continue };
        let Some(style) = ctx.pl.styles.get(cluster.style as usize) else { continue };
        if cluster.kind == ClKind::Marker {
            continue;
        }
        if let Some(color) = ctx.highlight(&style.rc).or(style.rc.shading)
            && !(color == FIELD_SHADING && screen_code_grey(ctx, cluster.start))
        {
            out.push(Draw::Fill {
                rect: Rect::new(ctx.x + left, band_top, (right - left).max(0.0), band_height),
                color,
                alpha: ctx.alpha,
                text_bg: true,
            });
        }
        let border = style.rc.border;
        if let Some((open_border, x0, x1)) = open.as_mut()
            && Some(*open_border) == border
        {
            *x0 = x0.min(ctx.x + left);
            *x1 = x1.max(ctx.x + right);
            continue;
        }
        if let Some((previous, x0, x1)) = open.take() {
            run_box(&previous, x0, x1, ctx.top, ctx.bottom, ctx.alpha, out);
        }
        open = border.map(|border| (border, ctx.x + left, ctx.x + right));
    }
    if let Some((border, x0, x1)) = open {
        run_box(&border, x0, x1, ctx.top, ctx.bottom, ctx.alpha, out);
    }
}

/// Whether the field at paragraph offset `at` shows its code on the grey layout gave it, drawn on
/// screen ([`DisplayOptions::placeholders`]) by [`field_shading`] instead, as its setting says.
/// Print and PDF keep the code's grey.
fn screen_code_grey(ctx: &LineContext<'_, '_, '_>, at: usize) -> bool {
    ctx.opts.placeholders && ctx.pl.fields.binary_search_by_key(&at, |f| f.0).ok().and_then(|i| ctx.pl.fields.get(i)).is_some_and(|f| f.1)
}

/// Field shading ([`DisplayOptions::field_shading`]): one grey fill behind each stretch of the
/// line that shows a shaded field (an object field's result or code, a range field's result),
/// the height of the character shading. Screen only.
fn field_shading(ctx: &LineContext<'_, '_, '_>, band_top: f32, band_height: f32, out: &mut Vec<Draw>) {
    let opts = ctx.opts;
    if opts.field_shading == FieldShading::Never || opts.forms_data_only {
        return;
    }
    let (mode, sel) = (opts.field_shading, opts.field_shading_selection.as_ref());
    let at = |off: usize| Pos::new(ctx.story, ctx.path.clone(), off);
    // The paragraph's byte spans inside shaded range fields' results.
    let spans: Vec<(usize, usize)> = ctx
        .authors
        .field_ranges()
        .iter()
        .filter(|r| r.start.story == ctx.story && r.start.path <= *ctx.path && r.end.path >= *ctx.path)
        .filter(|r| mode.shades(sel, &r.start, &r.end))
        .map(|r| {
            let from = if r.start.path == *ctx.path { r.start.off.saturating_add(OBJ_LEN) } else { 0 };
            let to = if r.end.path == *ctx.path { r.end.off } else { usize::MAX };
            (from, to)
        })
        .collect();
    let object_shaded = |off: usize| ctx.pl.fields.binary_search_by_key(&off, |f| f.0).is_ok() && mode.shades(sel, &at(off), &at(off));
    let mut fill = |x0: f32, x1: f32| {
        if x1 - x0 > 0.0 && x0.is_finite() && x1.is_finite() {
            out.push(Draw::Fill { rect: Rect::new(x0, band_top, x1 - x0, band_height), color: FIELD_SHADING, alpha: ctx.alpha, text_bg: true });
        }
    };
    // The shaded stretch so far: its extent.
    let mut open: Option<(f32, f32)> = None;
    for k in ctx.line.c0..ctx.line.c1 {
        let (Some(cluster), Some(left), Some(right)) = (ctx.pl.clusters.get(k), ctx.line.cl_left(k), ctx.line.cl_right(k)) else { continue };
        if cluster.kind == ClKind::Marker {
            continue;
        }
        let shaded = object_shaded(cluster.start) || spans.iter().any(|&(from, to)| from <= cluster.start && cluster.start < to);
        if !shaded {
            if let Some((a, b)) = open.take() {
                fill(a, b);
            }
            continue;
        }
        let (x0, x1) = (ctx.x + left.min(right), ctx.x + left.max(right));
        match open.as_mut() {
            Some((a, b)) => {
                *a = a.min(x0);
                *b = b.max(x1);
            }
            None => open = Some((x0, x1)),
        }
    }
    if let Some((a, b)) = open {
        fill(a, b);
    }
}

/// The length of an object's placeholder character in a paragraph's text.
const OBJ_LEN: usize = wordcraft_doc::para::OBJ.len_utf8();

/// Whether legacy form fields are drawn on grey ([`DisplayOptions::form_field_shading`], the
/// document's Form Field Shading on, not Print only the data from a form).
fn form_shading_on(ctx: &LineContext<'_, '_, '_>) -> bool {
    let opts = ctx.opts;
    opts.form_field_shading && !opts.forms_data_only && !ctx.doc.settings.do_not_shade_form_data && !ctx.pl.forms.is_empty()
}

/// Whether cluster `k` shows a legacy form field laid out as a form (not as its code).
fn is_form_cluster(ctx: &LineContext<'_, '_, '_>, k: usize) -> bool {
    ctx.pl.clusters.get(k).is_some_and(|c| c.kind != ClKind::Marker && ctx.pl.forms.binary_search(&c.start).is_ok())
}

/// Form Field Shading (`w:doNotShadeFormData` off, ECMA-376 Part 1 §17.15.1.42): one grey fill
/// behind each legacy form field's part of the line (a text field's result, a drop-down's entry, a
/// check box's square), the height of the character shading. Screen only
/// ([`DisplayOptions::form_field_shading`]); fields shown as their codes keep their code shading.
fn form_field_shading(ctx: &LineContext<'_, '_, '_>, band_top: f32, band_height: f32, out: &mut Vec<Draw>) {
    if !form_shading_on(ctx) {
        return;
    }
    let mut fill = |x0: f32, x1: f32| {
        if x1 - x0 > 0.0 && x0.is_finite() && x1.is_finite() {
            out.push(Draw::Fill { rect: Rect::new(x0, band_top, x1 - x0, band_height), color: FIELD_SHADING, alpha: ctx.alpha, text_bg: true });
        }
    };
    // The field being shaded on this line: its offset and extent so far.
    let mut open: Option<(usize, f32, f32)> = None;
    for k in ctx.line.c0..ctx.line.c1 {
        let (Some(cluster), Some(left), Some(right)) = (ctx.pl.clusters.get(k), ctx.line.cl_left(k), ctx.line.cl_right(k)) else { continue };
        if !is_form_cluster(ctx, k) {
            continue;
        }
        let (x0, x1) = (ctx.x + left.min(right), ctx.x + left.max(right));
        match open.as_mut() {
            Some((at, a, b)) if *at == cluster.start => {
                *a = a.min(x0);
                *b = b.max(x1);
            }
            _ => {
                if let Some((_, a, b)) = open.take() {
                    fill(a, b);
                }
                open = Some((cluster.start, x0, x1));
            }
        }
    }
    if let Some((_, a, b)) = open {
        fill(a, b);
    }
}

/// A run border's box over one line of its group. The group's clusters already hold the
/// border's room (space plus width) at its ends and the line holds it above and below, so the
/// box's sides stand inside the clusters' outer edges (their strokes reach exactly to them) and
/// its top and bottom run along the line's edges between them.
fn run_box(b: &Border, x0: f32, x1: f32, top: f32, bottom: f32, alpha: f32, out: &mut Vec<Draw>) {
    if crate::para::border_room(Some(b)) <= 0.0 {
        // No room was taken (an invisible border): the box as before.
        char_box(b, x0, x1, top, bottom, alpha, out);
        return;
    }
    let half = super::page::band_width(b) / 2.0;
    let (l, r) = (x0 + half, (x1 - half).max(x0 + half));
    super::page::rule(x0, top, x1, top, b, alpha, out);
    super::page::rule(x0, bottom, x1, bottom, b, alpha, out);
    super::page::rule(l, top, l, bottom, b, alpha, out);
    super::page::rule(r, top, r, bottom, b, alpha, out);
}

/// Where a list number's highlight, shading and border end: the line's text start when that lies
/// right of the number (`gx + width`), else the number's own right edge.
fn label_box_end(ctx: &LineContext<'_, '_, '_>, gx: f32, width: f32) -> f32 {
    let right = gx + width;
    let text = (ctx.line.c0..ctx.line.c1)
        .find(|&k| ctx.pl.clusters.get(k).is_some_and(|c| c.kind != ClKind::Marker))
        .and_then(|k| ctx.line.cl_left(k))
        .map(|left| ctx.x + left);
    match text {
        Some(t) if t.is_finite() && t > right => t,
        _ => right,
    }
}

/// A list number's highlight or shading and its border, from its left edge to the text; painted
/// before the number's glyphs.
fn label_backgrounds(ctx: &LineContext<'_, '_, '_>, gx: f32, width: f32, st: &crate::para::StyleRun, fill: Option<Rgb>, out: &mut Vec<Draw>) {
    if fill.is_none() && st.rc.border.is_none() {
        return;
    }
    let end = label_box_end(ctx, gx, width);
    if let Some(color) = fill {
        out.push(Draw::Fill { rect: Rect::new(gx, ctx.top, (end - gx).max(0.0), ctx.line.band_height()), color, alpha: ctx.alpha, text_bg: true });
    }
    if let Some(border) = &st.rc.border {
        char_box(border, gx, end, ctx.top, ctx.bottom, ctx.alpha, out);
    }
}

/// A list number's underline and strikethrough, over its characters only (a label has no spaces
/// to skip, so a words-only underline is one line), measured as [`run_decorations`] measures text.
fn label_decorations(ctx: &LineContext<'_, '_, '_>, gx: f32, width: f32, st: &crate::para::StyleRun, fill: Option<Rgb>, out: &mut Vec<Draw>) {
    let rc = &st.rc;
    let struck = rc.strike || rc.double_strike;
    if (rc.underline == Underline::None && !struck) || width.is_nan() || width <= 0.0 {
        return;
    }
    let (x0, x1) = (gx, gx + width);
    let color = ctx.ink(&rc.color, fill);
    let (ucentre, uthick, scentre, sthick) = decoration_lines(st);
    if rc.underline != Underline::None {
        let (centre, w, stroke) = underline_line(rc.underline, st, ucentre, uthick);
        let uy = ctx.base - st.shift + centre;
        let ucolor = rc.underline_color.unwrap_or(color);
        out.push(Draw::Line { x0, y0: uy, x1, y1: uy, width: w, color: ucolor, stroke, alpha: ctx.alpha, text_bg: fill });
    }
    if struck {
        let sy = ctx.base - st.shift - scentre;
        let (width, stroke) = strike_line(rc.double_strike, sthick);
        out.push(Draw::Line { x0, y0: sy, x1, y1: sy, width, color, stroke, alpha: ctx.alpha, text_bg: fill });
    }
}

/// A strikethrough's line width and stroke, given the single strikethrough's thickness. Word draws
/// a double strikethrough as two lines each as thick as the single one, the upper just above it and
/// the lower just below it (measured in Word 16.0's PDF export, 7-36 pt): one line three
/// thicknesses wide whose outer thirds are filled. `UnderlineDouble` is the stroke that draws that
/// shape; it is not specific to underlines.
fn strike_line(double: bool, thickness: f32) -> (f32, Stroke) {
    if double { (thickness * 3.0, Stroke::UnderlineDouble { line: 333 }) } else { (thickness, Stroke::Solid) }
}

fn draw_label_and_hyphen(ctx: &LineContext<'_, '_, '_>, out: &mut Vec<Draw>) {
    // A list number goes with its paragraph mark: when the mark is a tracked deletion the number
    // is drawn as deleted text is, in the deletion's colour and with its mark (struck through by
    // default, a caret, #s, bold…), and not at all where deletions aren't shown (#4828). Only
    // when the item is deleted whole, its text too: a deleted mark alone joins the item to the
    // next one, and its text and number stay as they are.
    let m = &ctx.opts.revisions;
    let whole = ctx.para.is_some_and(|p| p.runs.iter().all(|r| r.len == 0 || r.props.del.is_some()));
    let mark_del = ctx.para.filter(|_| whole).and_then(|p| p.mark.del);
    let moved = mark_del.is_some() && ctx.doc.move_name(mark_del).is_some();
    let hidden = mark_del.is_some() && if ctx.opts.markup { m.hides_deletion(moved) } else { !ctx.opts.original };
    let deleted = mark_del.filter(|_| ctx.opts.markup && m.insertions_deletions);
    let del_mark = deleted.map(|_| if moved { m.move_from_mark } else { m.delete_mark });
    // Moved-away text marked (none) is plain text, and so is its number.
    let plain_move = moved && del_mark == Some(DeleteMark::None);
    let del_color =
        deleted.filter(|_| !plain_move).map(|r| if moved { m.move_from_color } else { m.delete_color }.unwrap_or_else(|| ctx.authors.color(r)));
    if ctx.li == ctx.pl.label_line()
        && !hidden
        && let Some(label) = &ctx.pl.label
    {
        let gx = ctx.x + label.x;
        let decor = ctx.pl.styles.get(label.style as usize);
        let fill = decor.and_then(|st| ctx.highlight(&st.rc).or(st.rc.shading));
        if let Some(st) = decor {
            label_backgrounds(ctx, gx, label.width, st, fill, out);
        }
        let first = label.runs.first().and_then(|r| ctx.pl.styles.get(r.style as usize));
        if let (Some(DeleteMark::Caret), Some(color), Some(style)) = (del_mark, del_color, first) {
            // A caret where the number was, instead of the number.
            let (h, w, y) = (style.size * 0.3, (style.size / 18.0).max(0.6), ctx.base + 1.0);
            for (x0, y0, x1, y1) in [(gx - h * 0.6, y, gx, y - h), (gx, y - h, gx + h * 0.6, y)] {
                out.push(Draw::Line { x0, y0, x1, y1, width: w, color, stroke: Stroke::Solid, alpha: ctx.alpha, text_bg: None });
            }
            return draw_hyphen(ctx, out);
        }
        if let Some(pic) = &label.picture {
            // A picture bullet sits on the baseline, in place of the bullet character.
            let rect = Rect::new(gx, ctx.base - pic.h, pic.w, pic.h);
            out.push(Draw::Image {
                rect,
                media: pic.media.clone(),
                crop: [0.0; 4],
                alpha: ctx.alpha,
                alt: String::new(),
                fx: wordcraft_doc::picfx::PicFx::default(),
                decorative: true,
            });
        }
        for run in label.runs.iter().filter(|_| label.picture.is_none()) {
            let Some(style) = ctx.pl.styles.get(run.style as usize) else { continue };
            let color = del_color.unwrap_or_else(|| ctx.ink(&style.rc.color, fill));
            // Each deleted character shows as #.
            let hash = (del_mark == Some(DeleteMark::Hash)).then(|| style.face.glyph_for('#'));
            out.push(Draw::Glyphs {
                face: style.face,
                size: style.size,
                glyphs: label
                    .glyphs
                    .get(run.glyphs.clone())
                    .into_iter()
                    .flatten()
                    .map(|g| (hash.unwrap_or(g.gid), gx + g.dx, ctx.base - style.shift - g.dy))
                    .collect(),
                color,
                alpha: ctx.alpha,
                synth_bold: style.synth_bold || del_mark == Some(DeleteMark::Bold),
                synth_italic: style.synth_italic || del_mark == Some(DeleteMark::Italic),
                text: run.text.clone(),
                link: None,
                ranges: Vec::new(),
                text_bg: fill,
                x_scale: 1.0,
                missing_widths: None,
                list_label: true,
                lang: None,
            });
        }
        if let Some(st) = decor {
            label_decorations(ctx, gx, label.width, st, fill, out);
        }
        // Struck through or underlined once, across the whole number, in its first run's size.
        if let (Some(color), Some(mark), Some(style)) = (del_color, del_mark, first) {
            let strike_y = ctx.base - style.shift - style.size * 0.28;
            let under_y = ctx.base - style.shift + style.size * 0.12;
            let line = match mark {
                DeleteMark::Strikethrough => Some((strike_y, Stroke::Solid)),
                DeleteMark::DoubleStrikethrough => Some((strike_y, Stroke::Double)),
                DeleteMark::Underline => Some((under_y, Stroke::Solid)),
                DeleteMark::DoubleUnderline => Some((under_y, stroke_of(Underline::Double))),
                _ => None,
            };
            if let Some((y, stroke)) = line {
                let width = (style.size / 18.0).max(0.5);
                out.push(Draw::Line { x0: gx, y0: y, x1: gx + label.width, y1: y, width, color, stroke, alpha: ctx.alpha, text_bg: None });
            }
        }
    }
    draw_hyphen(ctx, out);
    draw_kashida(ctx, out);
}

/// Kashida justification: a tatweel stretched across each kashida's gap (beside the glyphs of
/// the cluster it widened), drawing only (no text).
fn draw_kashida(ctx: &LineContext<'_, '_, '_>, out: &mut Vec<Draw>) {
    for &k in &ctx.line.kashida {
        let (Some(c), Some(left), Some(right)) = (ctx.pl.clusters.get(k), ctx.line.cl_left(k), ctx.line.cl_right(k)) else { continue };
        let w = right - left - c.adv;
        let (Some(style), Some((glyph, adv))) = (ctx.pl.styles.get(c.style as usize), crate::para::kashida::tatweel(ctx.pl, c.style)) else {
            continue;
        };
        if w <= 0.05 || !w.is_finite() {
            continue;
        }
        out.push(Draw::Glyphs {
            face: style.face,
            size: style.size,
            glyphs: vec![(glyph, ctx.x + left + c.adv, ctx.base - style.shift)],
            color: ctx.ink(&style.rc.color, None),
            alpha: ctx.alpha,
            synth_bold: style.synth_bold,
            synth_italic: style.synth_italic,
            text: String::new(),
            link: None,
            ranges: Vec::new(),
            text_bg: None,
            x_scale: style.rc.scale / 100.0 * w / adv,
            missing_widths: None,
            list_label: false,
            lang: None,
        });
    }
}

fn draw_hyphen(ctx: &LineContext<'_, '_, '_>, out: &mut Vec<Draw>) {
    if let Some((style_index, glyph, advance)) = ctx.line.hyphen
        && let Some(style) = ctx.pl.styles.get(style_index as usize)
    {
        let hx = ctx.x + ctx.line.hyphen_x(advance);
        let shift = ctx.line.c1.checked_sub(1).map_or(0.0, |k| ctx.line.shift_at(k));
        out.push(Draw::Glyphs {
            face: style.face,
            size: style.size,
            glyphs: vec![(glyph, hx, ctx.base + shift - style.shift)],
            color: ctx.ink(&style.rc.color, None),
            alpha: ctx.alpha,
            synth_bold: style.synth_bold,
            synth_italic: style.synth_italic,
            text: "-".into(),
            link: None,
            ranges: Vec::new(),
            text_bg: None,
            x_scale: style.rc.scale / 100.0,
            missing_widths: None,
            list_label: false,
            lang: None,
        });
    }
}

fn formatting_marks(ctx: &LineContext<'_, '_, '_>, out: &mut Vec<Draw>) {
    let (doc, story, path, para, pl, line, x, base, opts, authors, alpha) =
        (ctx.doc, ctx.story, ctx.path, ctx.para, ctx.pl, ctx.line, ctx.x, ctx.base, ctx.opts, ctx.authors, ctx.alpha);
    let marks = opts.always.shown(opts.marks);
    if marks.any() {
        let msize = pl.mark_size();
        for k in line.c0..line.c1 {
            let Some(c) = pl.clusters.get(k) else { continue };
            let cx = x + line.cl_left(k).unwrap_or(0.0);
            let nx = x + line.cl_right(k).unwrap_or(cx - x);
            let size = pl.styles.get(c.style as usize).map(|s| s.size).unwrap_or(msize);
            let arrow = if line.rtl { '←' } else { '→' };
            match c.kind {
                ClKind::Space if marks.spaces => {
                    if para.and_then(|p| p.text.get(c.start..c.end)) == Some("\u{3000}") {
                        let advance = nx - cx;
                        let style = pl.styles.get(c.style as usize);
                        let scale = style.map_or(1.0, |s| (s.rc.scale / 100.0).max(0.0));
                        let em = size * scale;
                        let native = style.map_or(em, |s| {
                            let gid = s.face.glyph_for('\u{3000}');
                            if gid == 0 { em } else { (s.face.advance(gid) / s.face.upem.max(1.0)) as f32 * em }
                        });
                        let width = ideographic_space_mark_width(advance, em, native);
                        out.push(Draw::Mark {
                            x: (cx + nx - width) / 2.0,
                            baseline: base,
                            size,
                            width: Some(width),
                            ch: '□',
                            color: Some(Rgb(0x60, 0x60, 0x60)),
                        });
                    } else {
                        out.push(Draw::Mark {
                            x: (cx + nx) / 2.0 - size * 0.12,
                            baseline: base - size * 0.08,
                            size,
                            width: None,
                            ch: '·',
                            color: None,
                        });
                    }
                }
                ClKind::Tab if marks.tabs => out.push(Draw::Mark {
                    x: cx + ((nx - cx) / 2.0 - size * 0.3).max(0.0),
                    baseline: base,
                    size,
                    width: None,
                    ch: arrow,
                    color: None,
                }),
                // A shown optional hyphen: laid out as a glyphless text cluster as wide as ¬.
                ClKind::Text if marks.optional_hyphens && c.g1 == c.g0 && para.and_then(|p| p.text.get(c.start..c.end)) == Some("\u{ad}") => {
                    out.push(Draw::Mark { x: cx.min(nx), baseline: base, size, width: None, ch: '¬', color: None })
                }
                ClKind::LineBreak if marks.paragraphs => {
                    out.push(Draw::Mark { x: cx + 1.0, baseline: base, size, width: None, ch: '↵', color: None })
                }
                ClKind::PageBreak | ClKind::ColumnBreak if marks.paragraphs => {
                    let label = if c.kind == ClKind::PageBreak { '⤓' } else { '⇥' };
                    out.push(Draw::Line {
                        x0: cx + 2.0,
                        y0: base - size * 0.3,
                        x1: x + line.right,
                        y1: base - size * 0.3,
                        width: 0.5,
                        color: Rgb(0x60, 0x60, 0x60),
                        stroke: Stroke::Dotted,
                        alpha,
                        text_bg: None,
                    });
                    out.push(Draw::Mark { x: cx + 1.0, baseline: base, size, width: None, ch: label, color: None });
                }
                _ => {}
            }
        }
        // A deleted paragraph mark that isn't shown (no markup, or its mark is Hidden) draws no ¶.
        let mark_gone = para.is_some_and(|p| {
            p.mark.del.is_some() && if opts.markup { opts.revisions.hides_deletion(doc.move_name(p.mark.del).is_some()) } else { !opts.original }
        });
        if line.end == LineEnd::Para && marks.paragraphs && !mark_gone {
            // The mark follows the line's visual end, past every glyph, even where the
            // logically last text runs against the paragraph's direction.
            let ex = x + line.visual_end_x();
            let size = pl.lines.first().map(|_| msize).unwrap_or(msize);
            // A right-to-left paragraph's mark sits at its end, on the left.
            let mx = if line.rtl { ex - 1.0 - size * 0.6 } else { ex + 1.0 };
            // A tracked (inserted or deleted) paragraph mark is drawn in its author's colour.
            let m = &opts.revisions;
            let by_author = |r: u32| authors.color(r);
            let color = para.filter(|_| opts.markup && m.insertions_deletions).and_then(|p| match (p.mark.ins, p.mark.del) {
                (_, Some(r)) if doc.move_name(Some(r)).is_some() => Some(m.move_from_color.unwrap_or_else(|| by_author(r))),
                (Some(r), None) if doc.move_name(Some(r)).is_some() => Some(m.move_to_color.unwrap_or_else(|| by_author(r))),
                (_, Some(r)) => Some(m.delete_color.unwrap_or_else(|| by_author(r))),
                (Some(r), None) => Some(m.insert_color.unwrap_or_else(|| by_author(r))),
                _ => None,
            });
            // Otherwise the mark takes its own resolved font colour (its run properties, else the
            // paragraph/character styles, else the defaults); automatic keeps the UI's mark colour.
            let color = color.or_else(|| match &pl.styles.get(pl.mark_style as usize)?.rc.color {
                TextColor::Rgb(c) => Some(*c),
                TextColor::Auto => None,
            });
            // The last paragraph of a section ends in a section break instead of a plain ¶.
            if let Some(start) = section_break_after(doc, story, path) {
                let (x0, x1) = if line.rtl { (x + line.left, ex - 2.0) } else { (ex + 2.0, x + line.right) };
                section_break_mark(start, x0, x1, base, size, alpha, out);
            } else {
                out.push(Draw::Mark { x: mx, baseline: base, size, width: None, ch: '¶', color });
            }
        }
    }
}

// In Word's observed marks, a one-em space has an outline about .83 em wide
// including its stroke; a .6665-em proportional space has one about .40 em wide.
// The remaining advance carries tracking or grid adjustment, rather than changing height.
fn ideographic_space_mark_width(advance: f32, em: f32, native: f32) -> f32 {
    if !advance.is_finite() || !em.is_finite() || !native.is_finite() || advance <= 0.0 {
        return 0.0;
    }
    (advance - em * 0.22 - (em - native).max(0.0) * 0.29).clamp(0.0, advance.max(0.0))
}

fn draw_rubies(ctx: &LineContext<'_, '_, '_>, out: &mut Vec<Draw>) {
    let (pl, line, opts, x, alpha) = (ctx.pl, ctx.line, ctx.opts, ctx.x, ctx.alpha);
    for r in pl.rubies.iter().filter(|r| (line.c0..line.c1).contains(&r.cluster)) {
        let Some(bst) = pl.clusters.get(r.cluster).and_then(|c| pl.styles.get(c.style as usize)) else { continue };
        if bst.rc.del.is_some() && !opts.markup && !opts.original {
            continue;
        }
        let cx = x + line.cl_left(r.cluster).unwrap_or(0.0);
        // The ruby follows its base's baseline, shifted with it under `w:textAlignment`.
        let y = ctx.base + line.shift_at(r.cluster) - bst.shift - r.raise;
        let mut i = 0;
        while let Some(&(style, _)) = r.glyphs.get(i) {
            let n = r.glyphs.get(i..).map_or(0, |g| g.iter().take_while(|(s, _)| *s == style).count()).max(1);
            let run = r.glyphs.get(i..i + n).unwrap_or(&[]);
            let ranges = r.ranges.get(i..i + n).map(<[_]>::to_vec).unwrap_or_default();
            i += n;
            let Some(st) = pl.styles.get(style as usize) else { continue };
            out.push(Draw::Glyphs {
                face: st.face,
                size: st.size,
                glyphs: run.iter().map(|(_, g)| (g.gid, cx + g.dx, y - g.dy)).collect(),
                color: ctx.ink(&st.rc.color, st.rc.shading.or(ctx.highlight(&st.rc))),
                alpha,
                synth_bold: st.synth_bold,
                synth_italic: st.synth_italic,
                text: r.text.clone(),
                link: None,
                ranges,
                text_bg: ctx.highlight(&st.rc).or(st.rc.shading),
                x_scale: 1.0,
                missing_widths: st.missing_widths(),
                list_label: false,
                lang: r.text.chars().find_map(|c| RunLangs::class(&st.rc, c)).and_then(|k| st.langs.get(k)).cloned(),
            });
        }
    }
}

fn inline_objects(ctx: &LineContext<'_, '_, '_>, out: &mut Vec<Draw>) {
    let (doc, story, path, pl, para, line, x, base, opts, alpha) =
        (ctx.doc, ctx.story, ctx.path, ctx.pl, ctx.para, ctx.line, ctx.x, ctx.base, ctx.opts, ctx.alpha);
    for k in line.c0..line.c1 {
        let Some(c) = pl.clusters.get(k) else { continue };
        let ClKind::Object(oi) = c.kind else { continue };
        if c.obj_h + c.obj_d <= 0.0 {
            continue;
        }
        // A dragged inline object is left out too: its preview stands in for it.
        if opts.hide_object.as_ref().is_some_and(|p| p.story == story && p.path == *path && p.off == c.start) {
            continue;
        }
        let cx = x + line.cl_left(k).unwrap_or(0.0);
        let base = base + line.shift_at(k);
        let obj = para.and_then(|p| p.objects.get(oi));
        // Only form data: of the objects, just the legacy check boxes.
        if opts.forms_data_only && !obj.is_some_and(|o| matches!(o, InlineObject::Field { .. })) {
            continue;
        }
        let modern = doc.settings.compat_mode >= wordcraft_doc::COMPAT_MODE_CURRENT;
        let rect = inline_rect(obj, cx, base, c.adv, (c.obj_h, c.obj_d), pl.rule_room(line, k), modern);
        let spin = obj.and_then(InlineObject::frame).map(|(_, _, f)| f.spin()).unwrap_or_default();
        match obj {
            // A turn its line keeps no room for overhangs the line; Word cuts it at the line's top
            // and bottom, not at its sides.
            Some(o @ (InlineObject::Image { .. } | InlineObject::Shape { .. } | InlineObject::Group { .. }))
                if o.frame().is_some_and(|(w, h, f)| f.is_bare_turn() && f.spin_pad(w, h).1 > f.line_pad(w, h, modern).1 + 0.01) =>
            {
                let mut items = Vec::new();
                object_draws(o, rect, Spin::default(), alpha, opts, &mut items);
                let band = Rect::new(rect.x - 4000.0, ctx.top, rect.w + 8000.0, (ctx.bottom - ctx.top).max(0.0));
                out.push(Draw::Clip { rect: band, items });
            }
            Some(o @ (InlineObject::Image { .. } | InlineObject::Shape { .. } | InlineObject::Group { .. })) => {
                object_draws(o, rect, Spin::default(), alpha, opts, out)
            }
            Some(InlineObject::Graphic { graphic, alt, .. }) => {
                let mut draws = Vec::new();
                spun(spin, rect, graphic_draws(doc, graphic, rect, alpha), &mut draws);
                out.push(Draw::Figure { alt: alt.clone(), kind: Some(graphic.kind), draws })
            }
            Some(InlineObject::Equation { .. }) => {
                if let Some((_, ml)) = pl.maths.iter().find(|(k, _)| *k == oi) {
                    equation(&ml.items, cx, base, alpha, opts.placeholders, out);
                }
            }
            Some(InlineObject::Field { .. }) if let Some((_, sym)) = pl.barcodes.iter().find(|(k, _)| *k == oi) => {
                // A DISPLAYBARCODE symbol: black on white, drawn as a graphic's items.
                let g = wordcraft_doc::graphic::Graphic { items: sym.items(), w: sym.width_pt, h: sym.height_pt, ..Default::default() };
                out.extend(graphic_draws(doc, &g, rect, alpha));
            }
            Some(o @ InlineObject::Field { .. }) => {
                if let Some(wordcraft_doc::legacy_form::LegacyForm::CheckBox { checked, .. }) = o.legacy_form() {
                    let color = pl.styles.get(c.style as usize).map_or(Rgb::BLACK, |st| text_color(&st.rc.color, None));
                    let frame = Rect::new(cx, base - c.obj_h.max(0.0), c.adv, c.obj_h + c.obj_d);
                    check_box(frame, checked, color, alpha, out);
                }
            }
            _ => {}
        }
    }
}

fn proofing_marks(ctx: &LineContext<'_, '_, '_>, out: &mut Vec<Draw>) {
    // Spaces hanging past the right margin are marked only up to where the caret stops (#6434).
    let limit = ctx.pl.caret_limit(ctx.li);
    for (start, end, grammar) in &ctx.pl.issues {
        if *end <= ctx.line.start || *start >= ctx.line.stop {
            continue;
        }
        for (x0, x1) in ctx.pl.x_spans(ctx.li, (*start).max(ctx.line.start), (*end).min(ctx.line.stop)) {
            let (x0, x1) = limit.map_or((x0, x1), |m| (x0.min(m), x1.min(m)));
            if x1 - x0 < 1.0 {
                continue;
            }
            let y = ctx.base + 2.5;
            let color = if *grammar { Rgb(0x2B, 0x57, 0xC0) } else { Rgb(0xE0, 0x24, 0x24) };
            out.push(Draw::Line {
                x0: ctx.x + x0,
                y0: y,
                x1: ctx.x + x1,
                y1: y,
                width: 0.8,
                color,
                stroke: if *grammar { Stroke::Double } else { Stroke::Wave },
                alpha: ctx.alpha,
                text_bg: None,
            });
        }
    }
}

fn tab_leaders(ctx: &LineContext<'_, '_, '_>, out: &mut Vec<Draw>) {
    for (k, leader) in &ctx.line.leaders {
        let (Some(cluster), Some(left), Some(right)) = (ctx.pl.clusters.get(*k), ctx.line.cl_left(*k), ctx.line.cl_right(*k)) else { continue };
        let Some(style) = ctx.pl.styles.get(cluster.style as usize) else { continue };
        let Some(ch) = leader.char() else { continue };
        let gid = style.face.glyph_for(ch);
        // A missing font with Word's widths spaces its leader by Word's width of the character,
        // not the stand-in glyph's (12 pt Aptos dots: every 3.48 pt in Word's PDF).
        let missing = style.missing_widths();
        let upem = style.face.upem as f32;
        let units = match missing.as_ref().and_then(|m| m.advance(ch)) {
            Some(em) if em.is_finite() && em > 0.0 => em as f32 * upem,
            _ => style.face.advance(gid) as f32,
        };
        let advance = leader_pitch(units, upem, style.size);
        let y = ctx.base + ctx.line.shift_at(*k);
        let glyphs = leader_xs(ctx.x + left, ctx.x + right, advance).into_iter().map(|gx| (gid, gx, y)).collect();
        out.push(Draw::Glyphs {
            face: style.face,
            size: style.size,
            glyphs,
            color: ctx.ink(&style.rc.color, None),
            alpha: ctx.alpha,
            synth_bold: false,
            synth_italic: false,
            text: String::new(),
            link: None,
            ranges: Vec::new(),
            text_bg: None,
            x_scale: 1.0,
            missing_widths: missing,
            list_label: false,
            lang: None,
        });
    }
}

/// Where a tab leader's glyphs go between page x `left` (the end of the text before the tab) and
/// `right` (the start of the text after it), `pitch` apart: on the page's grid of that pitch, from
/// the first place at or after `left` to the last glyph that ends by `right`, as Word draws them.
/// Each place is worked out from its grid index, so a long leader doesn't drift and lose its last
/// glyph to rounding.
pub(crate) fn leader_xs(left: f32, right: f32, pitch: f32) -> Vec<f32> {
    if !(left.is_finite() && right.is_finite() && pitch.is_finite() && pitch > 0.0) {
        return Vec::new();
    }
    let first = (left / pitch - LEADER_GRID_SLACK).ceil() as i64;
    (first..first.saturating_add(MAX_LEADER_GLYPHS)).map(|k| k as f32 * pitch).take_while(|x| x + pitch <= right + LEADER_FIT_SLACK).collect()
}

/// How far, in grid places, `left` may be past a place and still start the leader there: so text
/// ending on a grid place, give or take float rounding, doesn't lose the first glyph.
const LEADER_GRID_SLACK: f32 = 0.001;

/// How far, in points, a leader's last glyph may end past `right` and still be drawn: the same
/// allowance for rounding at the other end.
const LEADER_FIT_SLACK: f32 = 0.001;

/// The most glyphs one leader draws, so a hostile tab position can't make it loop for long.
const MAX_LEADER_GLYPHS: i64 = 2000;

/// How far apart a tab leader's glyphs are drawn, as measured in Word: the glyph's advance (`units`
/// of the font's `upem`) at the font size rounded to whole 600-dpi pixels, rounded to a whole
/// pixel. So a TH SarabunPSK dot at 16 pt (133 px, 162/1000 em: 21.5 px) is drawn every 22 px,
/// 2.64 pt rather than 2.59, a Tahoma one at 22 pt (183 px, 620/2048 em: 55.4 px) every 55 px,
/// 6.6 pt, and an Arial one at 14 pt (116.7 px, so 117; 569/2048 em: 32.5 px) every 33 px,
/// 3.96 pt. At least 1 pt.
pub(crate) fn leader_pitch(units: f32, upem: f32, size: f32) -> f32 {
    const DPI: f32 = 600.0;
    let ppem = (size * DPI / 72.0).round();
    let px = (units * ppem / upem.max(1.0)).round();
    (px * 72.0 / DPI).max(1.0)
}

fn enclosures(ctx: &LineContext<'_, '_, '_>, out: &mut Vec<Draw>) {
    for (k, enclosure) in &ctx.pl.enclosures {
        if *k < ctx.line.c0 || *k >= ctx.line.c1 {
            continue;
        }
        let (Some(cluster), Some(left)) = (ctx.pl.clusters.get(*k), ctx.line.cl_left(*k)) else { continue };
        let Some(style) = ctx.pl.styles.get(cluster.style as usize) else { continue };
        let base = ctx.base + ctx.line.shift_at(*k);
        let rect = Rect::new(ctx.x + left + enclosure.x, base - style.shift - enclosure.top, enclosure.w, enclosure.h);
        out.push(Draw::Shape {
            rect,
            kind: enclosure.kind,
            fill: None,
            stroke: Some(ctx.ink(&style.rc.color, None)),
            stroke_width: enclosure.stroke,
            effects: Default::default(),
            corner: None,
            dash: Vec::new(),
            cap: Default::default(),
        });
    }
}

/// The kind of section break that ends at body paragraph `path`: the start type of the section
/// that follows it. `None` for any other paragraph, and for the document's last section.
fn section_break_after(doc: &Document, story: StoryRef, path: &Path) -> Option<SectionStart> {
    if story != StoryRef::Body || path.0.len() != 1 {
        return None;
    }
    let i = *path.0.first()? as usize;
    match doc.body.get(i).map(|b| &**b) {
        Some(Block::Para(p)) if p.section.is_some() => {}
        _ => return None,
    }
    let secs = doc.sections();
    let k = secs.iter().position(|(end, _)| *end == i)?;
    secs.get(k + 1).map(|(_, s)| s.start)
}

/// On-screen name of a section break.
pub fn section_break_label(start: SectionStart) -> &'static str {
    match start {
        SectionStart::NextPage => "Section Break (Next Page)",
        SectionStart::Continuous => "Section Break (Continuous)",
        SectionStart::EvenPage => "Section Break (Even Page)",
        SectionStart::OddPage => "Section Break (Odd Page)",
        SectionStart::NextColumn => "Section Break (Next Column)",
    }
}

/// Width of a [`Draw::MarkText`] label.
pub fn mark_text_width(text: &str, size: f32) -> f32 {
    #[cfg(test)]
    crate::test_fonts();
    let face = wordcraft_fonts::word::resolve("Source Sans 3", false, false).face;
    let k = size / face.upem.max(1.0) as f32;
    text.chars().map(|c| face.advance(face.glyph_for(c)) as f32 * k).sum()
}

/// A section break mark between `x0` and `x1`: a dotted double rule with the break's name centred
/// in it (just the name when there is no room for the rule).
fn section_break_mark(start: SectionStart, x0: f32, x1: f32, base: f32, size: f32, alpha: f32, out: &mut Vec<Draw>) {
    let text = section_break_label(start);
    let lsize = (size * 0.8).clamp(6.0, 11.0);
    let w = mark_text_width(text, lsize);
    let gap = lsize * 0.4;
    let mid = base - size * 0.3;
    let color = Rgb(0x60, 0x60, 0x60);
    if x1 - x0 <= w + 4.0 * gap {
        out.push(Draw::MarkText { x: x0, baseline: base, size: lsize, text: text.into() });
        return;
    }
    let tx = (x0 + x1 - w) / 2.0;
    for (a, b) in [(x0, tx - gap), (tx + w + gap, x1)] {
        for y in [mid - 1.2, mid + 1.2] {
            out.push(Draw::Line { x0: a, y0: y, x1: b, y1: y, width: 0.5, color, stroke: Stroke::Dotted, alpha, text_bg: None });
        }
    }
    out.push(Draw::MarkText { x: tx, baseline: mid + lsize * 0.33, size: lsize, text: text.into() });
}

/// An equation's glyphs and rules with its origin at (`x`, `base`).
fn equation(items: &[MItem], x: f32, base: f32, alpha: f32, screen: bool, out: &mut Vec<Draw>) {
    for it in items {
        match it {
            MItem::Glyphs { face, size, color, synth_bold, synth_italic, glyphs, text, ranges } => out.push(Draw::Glyphs {
                face: *face,
                size: *size,
                glyphs: glyphs.iter().map(|(g, gx, gy)| (*g, x + gx, base - gy)).collect(),
                color: *color,
                alpha,
                synth_bold: *synth_bold,
                synth_italic: *synth_italic,
                text: text.clone(),
                link: None,
                ranges: ranges.clone(),
                text_bg: None,
                x_scale: 1.0,
                missing_widths: None,
                list_label: false,
                lang: None,
            }),
            MItem::Rect { x: rx, y, w, h, color } => {
                out.push(Draw::Fill { rect: Rect::new(x + rx, base - y - h, *w, *h), color: *color, alpha, text_bg: false })
            }
            MItem::Line { x0, y0, x1, y1, width, color, dotted } => out.push(Draw::Line {
                x0: x + x0,
                y0: base - y0,
                x1: x + x1,
                y1: base - y1,
                width: *width,
                color: *color,
                stroke: if *dotted { Stroke::Dotted } else { Stroke::Solid },
                alpha,
                text_bg: None,
            }),
            MItem::ScreenOnly(inner) => {
                if screen {
                    equation(std::slice::from_ref(inner), x, base, alpha, screen, out);
                }
            }
        }
    }
}

/// Draws a horizontal-in-vertical run (`w:eastAsianLayout/@w:vert`, 縦中横) in top-to-bottom text:
/// Word turns the run 90° left from the way vertical text lies, so its characters stand upright
/// side by side across the line, reading left to right, inside the length the run takes along the
/// line (a pair of half-width digits fits one character's height). Each cluster is drawn in its own
/// frame turned -90° about the em square the page's +90° turn cancels, keeping its text and byte
/// range, so the text reads (and extracts) once and in order. `run` is the run's
/// [`Draw::Glyphs`]; `(start, end)` its extent along the line in the unturned frame; `base` its
/// baseline.
fn tate_chu_yoko(run: Draw, (start, end): (f32, f32), base: f32) -> Vec<Draw> {
    let Draw::Glyphs { face, size, ref glyphs, ref text, ref ranges, x_scale, .. } = run else { return vec![run] };
    // One slot per cluster: a cluster shaped to several glyphs (a letter and its combining mark)
    // stands in one slot, its glyphs keeping their places in it, and its text is drawn once.
    let mut slots: Vec<std::ops::Range<usize>> = Vec::with_capacity(glyphs.len());
    for i in 0..glyphs.len() {
        match slots.last_mut() {
            Some(last) if ranges.get(i).is_some() && ranges.get(i) == ranges.get(last.start) => last.end = i + 1,
            _ => slots.push(i..i + 1),
        }
    }
    let n = slots.len();
    let len = (end - start).max(0.0);
    // The run's length shared across its clusters; a pair of half-width digits makes one character.
    let step = if n > 0 && len > 0.0 { len / n as f32 } else { size };
    // The em square's centre across the line, where upright East Asian characters put it.
    let across = base - size * 0.38;
    // The run's centre along the line: every cluster is drawn there, across the line.
    let cx = start + len / 2.0;
    let mut out = Vec::with_capacity(n);
    for (k, slot) in slots.iter().enumerate() {
        let Some(&first) = glyphs.get(slot.start) else { continue };
        // The cluster's advance, which centres its ink in its em square: up to the next cluster's
        // first glyph, else the cluster's own width from the face (a lone half-width digit is
        // narrower than an em).
        let advance = match glyphs.get(slot.end) {
            Some(next) => (first.1 - next.1).abs(),
            None => slot
                .clone()
                .filter_map(|i| {
                    glyphs.get(i).map(|&(gid, gx, _)| gx + face.advance(gid) as f32 * size / face.upem.max(1.0) as f32 * x_scale - first.1)
                })
                .fold(0.0, f32::max)
                .abs(),
        };
        // Reading runs left to right on the page, so the first cluster is the leftmost: a frame
        // y further toward the line's start is further left once turned.
        let cy = across + (n as f32 - 1.0) * 0.5 * step - k as f32 * step;
        let (t, range) = match ranges.get(slot.start).and_then(|r| text.get(r.clone())) {
            Some(t) => (t.to_string(), 0..t.len()),
            None => (String::new(), 0..0),
        };
        let items: Vec<(u32, f32, f32)> = slot
            .clone()
            .filter_map(|i| glyphs.get(i).map(|&(gid, gx, gy)| (gid, cx - advance / 2.0 + (gx - first.1), cy + size * 0.38 + (gy - first.2))))
            .collect();
        let mut g = run.clone();
        if let Draw::Glyphs { glyphs, text, ranges, .. } = &mut g {
            *ranges = vec![range; items.len()];
            *glyphs = items;
            *text = t;
        }
        out.push(Draw::Rotated { cx, cy, spin: Spin::new(-90.0, false, false), items: vec![g] });
    }
    out
}

#[cfg(test)]
mod space_mark_tests {
    use super::ideographic_space_mark_width;

    #[test]
    fn width_tracks_native_space_proportions_and_actual_advance() {
        for size in [5.0, 5.5, 6.5, 7.5, 8.0, 9.0, 10.0, 10.5, 11.0, 12.0, 14.0, 16.0, 18.0, 20.0, 22.0, 24.0, 26.0, 28.0, 36.0, 48.0, 72.0] {
            let full = ideographic_space_mark_width(size, size, size);
            let prop = ideographic_space_mark_width(size * 0.6665, size, size * 0.6665);
            assert!((full / size - 0.78).abs() < 0.001);
            assert!((prop / size - 0.35).abs() < 0.001);
            let expanded = ideographic_space_mark_width(size * 0.8, size, size * 0.6665);
            assert!((expanded - prop - size * (0.8 - 0.6665)).abs() < 0.001);
            assert_eq!(ideographic_space_mark_width(0.0, size, size), 0.0);
        }
    }

    #[test]
    fn invalid_space_metrics_do_not_create_an_outline() {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(ideographic_space_mark_width(bad, 12.0, 12.0), 0.0);
            assert_eq!(ideographic_space_mark_width(12.0, bad, 12.0), 0.0);
            assert_eq!(ideographic_space_mark_width(12.0, 12.0, bad), 0.0);
        }
        assert_eq!(ideographic_space_mark_width(-1.0, 12.0, 12.0), 0.0);
    }
}
