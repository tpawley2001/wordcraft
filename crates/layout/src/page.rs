use super::boxes::{BoxInput, box_rules, layout_box};
use super::ctx::{Ctx, with_pin};
use super::floats::{EarlyFloats, WrapArea};
use super::flow::again;
use super::notes::{NOTE_SEP_W, NoteBox, NoteSeps, sep_rise, sep_weight, stack_fit_h, v_span};
use super::para::ClKind;
use super::placed::Placed;
use super::{Block, Border, FloatAlign, Page, ParaLayout, Rect, SectionProps, StoryRef, table};
use wordcraft_doc::para::Wrap;

#[derive(Clone)]
pub(crate) struct PageBuilder<'a> {
    pub(crate) pages: Vec<Page>,
    pub(crate) sect: &'a SectionProps,
    /// The current document section's numbering format, even when reflow uses first-section page geometry.
    pub(crate) page_format: wordcraft_doc::section::NumFormat,
    pub(crate) sect_idx: usize,
    pub(crate) col: usize,
    pub(crate) cols: Vec<(f32, f32)>,
    pub(crate) y: f32,
    pub(crate) top: f32,
    /// The body's top on this page: `top` moves down below the text when a continuous section
    /// starts mid-page.
    pub(crate) page_top: f32,
    pub(crate) bottom: f32,
    pub(crate) number: u32,
    pub(crate) web: bool,
    /// Footnotes waiting for the bottom of the current page (first the rest of notes continued
    /// from the page before).
    pub(crate) notes: Vec<NoteBox>,
    /// The parts of footnotes that didn't fit on their page, continued on the next one.
    pub(crate) carry: Vec<NoteBox>,
    /// Page bottom before footnotes took space.
    pub(crate) orig_bottom: f32,
    /// The paragraph above: its style, contextual spacing, space after, whether that is automatic
    /// and whether it is a list item.
    pub(crate) prev: Option<(String, bool, f32, bool, Option<u32>)>,
    /// The previous paragraph ended with a page break (its mark stayed with the break): the next
    /// paragraph, first on the new page, gets no space before (Word).
    pub(crate) after_break_mark: bool,
    /// A continuous section started on this page right under the paragraph above (`prev`): not
    /// under a taller column of the section before.
    pub(crate) prev_at_top: bool,
    /// Where the page break that set `after_break_mark` was: an empty closing mark of a section
    /// starting a new page goes under it there ([`crate::flow`]'s bare section marks).
    pub(crate) break_spot: Option<BreakSpot>,
    /// A page break left its page for the next section to start: only the empty mark closing the
    /// section before a continuous one followed it, and that mark stays on the break's page
    /// (Word), so the new page is the next section's first (#2109).
    pub(crate) break_pending: bool,
    /// The next section starts on a new page: this section's closing mark, when empty, needs no
    /// room (Word leaves it on a full page rather than starting a page for it).
    pub(crate) next_starts_page: bool,
    /// ... with a next page, odd page or even page break (not a continuous break to another
    /// paper size).
    pub(crate) next_breaks_page: bool,
    /// The number the next page takes instead of counting on: a section restarting its
    /// numbering, possibly at 0 (a cover page numbered 0).
    pub(crate) restart_at: Option<u32>,
    /// Wrap areas of floating objects on this page (see [`wrap_area`]).
    pub(crate) excl: Vec<WrapArea>,
    /// Wrap zones pre-seeded for a page redo (#1158), keyed by page index: the page at that
    /// index lays out with them known from the start. A seed for a page not reached yet stays
    /// for it; one whose page has passed is dropped. Empty in normal flow.
    pub(crate) seed: Option<(usize, Vec<WrapArea>)>,
    /// Wrap areas of each page finished inside the current block, with its index, so an anchor
    /// that crosses a page can still replay the page it started on (#1158).
    pub(crate) cleared_wraps: Vec<(usize, Vec<WrapArea>)>,
    /// Wrap areas of the floating tables on this page, which others may not overlap.
    pub(crate) float_tables: Vec<Rect>,
    /// Line numbering counter.
    pub(crate) line_no: u32,
    /// Index of the first body item of the current page (vertical alignment shifts from here).
    pub(crate) page_items_start: usize,
    /// Where each top-level block after the first starts on the current page: its first item's
    /// index counted after the items behind the text (justified vertical alignment spreads the
    /// blocks apart there).
    pub(crate) block_marks: Vec<usize>,
    /// The vertical alignment of the sections with text on the current page ([`Self::join_valign`]):
    /// a page finished when the next section starts is aligned as its own sections ask, not the
    /// next one.
    pub(crate) page_valign: wordcraft_doc::section::PageVAlign,
    /// The document's own footnote separators, laid out for the section's text width.
    pub(crate) seps: NoteSeps,
    /// Height of the default footnote separator (`notes::default_sep_h`), measured once per pass.
    pub(crate) default_sep_h: Option<f32>,
    /// ... and for each column's width, when the notes go under their columns
    /// ([`Self::col_notes`]).
    pub(crate) col_seps: Vec<NoteSeps>,
    /// The document is in a compatibility mode before 15 (`compatibilityMode`, ECMA-376 Part 1
    /// §17.15.3.4): in a section with several columns each footnote goes under its column.
    pub(crate) legacy_notes: bool,
    /// The top of the highest column's note area placed on the current page (`f32::MAX`: none).
    pub(crate) col_notes_top: f32,
    /// Where the last paragraph's lines ended: page count, column and y.
    pub(crate) para_end: Option<(usize, usize, f32)>,
    /// The end of a border group whose member placed last ends this page or column so far
    /// ([`crate::boxes::group_end`]): put on the page as it is left, the next member then starting the next
    /// page or column with a top border of its own (Word ends a group there).
    pub(crate) group_close: Vec<Placed>,
    /// Per page: how many items were inserted at the front of its list (behind the text), so a
    /// [`Snap`] can take them out again.
    pub(crate) behind: Vec<usize>,
    /// Per page: the items of its floating objects that are not behind the text (indices counted
    /// after the items behind it), drawn over all of its text once it is laid out
    /// ([`PageBuilder::raise_front`]).
    pub(crate) front: Vec<Vec<std::ops::Range<usize>>>,
    /// The bottom of the tallest column on the current page before the current one.
    pub(crate) max_y: f32,
    /// The bottom of the lowest line or table row placed on the current page (without the space
    /// after it).
    pub(crate) content_bottom: f32,
    /// Balancing columns: (page index, column height) — that page's columns end `height` below
    /// the top of the section on it.
    pub(crate) balance: Option<(usize, f32)>,
    /// Balancing without the strict widow/orphan and keep rules of Word 2013's layout (#6821): the
    /// last try when even the full column height does not hold the text with them.
    pub(crate) relaxed: bool,
    /// The page with the last explicit column break.
    pub(crate) col_break_page: Option<usize>,
    /// Mirror margins are on ([`super::ctx::Ctx::mirror`]): the gutter stays on the inside.
    pub(crate) mirror: bool,
    /// The section's footnotes go right below its text, not at the page bottom ...
    pub(crate) sect_beneath: bool,
    /// ... and so do the current page's (set as the page starts).
    pub(crate) beneath: bool,
    /// Top of the footer of the pages being started: a footer reaching above the bottom margin
    /// pushes the body up (`f32::MAX`: no footer).
    pub(crate) foot_top: f32,
    /// The selected even-page footer limit.
    pub(super) even_foot_top: f32,
    /// Where an even page's body starts when it shows another header than the odd pages (Different
    /// Odd & Even Pages): `None` takes the top the page is started with.
    pub(super) even_body_top: Option<f32>,
    /// The wrap areas pages start with ([`EarlyFloats`]) ...
    pub(crate) early: &'a EarlyFloats,
    /// ... and how many of the current page's `excl` they are (its first ones).
    pub(crate) seeded: usize,
    /// The wrap areas of the page-anchored body text frames on the current page. Text at the top
    /// of a column that one of them reaches into gains room by moving on.
    pub(crate) framed: Vec<Rect>,
    /// The body paragraphs (top-level blocks) placed in text frames that aren't anchored to the
    /// page both ways (#2406): their lines sit where their frame puts them, out of the flow, so
    /// the text's floor ([`Self::body_floor`]) leaves them out; they still make a page hold body
    /// content.
    pub(crate) framed_blocks: std::collections::BTreeSet<u32>,
    /// No layout pass follows for floats found above their anchors: each is kept clear of the
    /// text laid out before it ([`settle_early`]).
    pub(crate) settle: bool,
    /// The body paragraph whose objects are placed as positioned even past the paper's bottom
    /// edge ([`crate::floats::onto_paper`]): moved up, they left its first line no room.
    pub(crate) unshifted: Option<usize>,
    /// The lines between the columns of the section on the current page, drawn once its text
    /// there is laid out ([`PageBuilder::close_column_lines`]).
    pub(crate) column_lines: Option<ColumnLines>,
    /// Floating objects held where the section's first, unbalanced layout put them while its
    /// columns are balanced (compatibility mode below 15, see `balance_columns`).
    pub(crate) pins: Vec<Pin>,
    /// The bottom of the body text above a line that stays on this page without counting for the
    /// footnote area (a page break on a line of its own, or the empty mark closing a section,
    /// kept at the foot of a full page): the notes go below this, not below that line.
    pub(crate) mark_floor: Option<f32>,
    /// A footnote reference has been placed on the current page (not the rest of a note
    /// continued from the page before): see `pass::starts_after_notes`.
    pub(crate) page_footnote_refs: bool,
}

/// A page break whose paragraph mark stayed with it: the page (index) and column it is in, the
/// paragraph holding it, the column's x and width, that page's number and the line count there.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BreakSpot {
    pub(crate) page: usize,
    pub(crate) col: usize,
    pub(crate) block: usize,
    pub(crate) x: f32,
    pub(crate) w: f32,
    pub(crate) number: u32,
    pub(crate) line_no: u32,
}

/// A floating object anchored in paragraph `block` (object `oi`) that keeps `rect` on page
/// `page`, with the wrap area text keeps clear of there: its anchor doesn't place it again.
#[derive(Clone, Debug)]
pub(crate) struct Pin {
    pub(crate) page: usize,
    pub(crate) block: usize,
    pub(crate) oi: usize,
    pub(crate) rect: Rect,
    pub(crate) area: WrapArea,
}

/// Where the lines between a section's columns go on a page: the page, the top of the section's
/// text there (the body's top, or below the text before a continuous section break), and each
/// line's x and the following column's horizontal bounds in reading order.
#[derive(Clone, Debug)]
pub(crate) struct ColumnLines {
    page: usize,
    top: f32,
    xs: Vec<(f32, f32, f32)>,
    /// The first top-level block of the section's text on the page: its text is the page's
    /// items from there on.
    first_block: usize,
}

/// Page borders: the first items of every printed page whose place in its section
/// (`page_in_section`, 0 for its first page) `w:display` gives them ([`SectionProps::page_border_on`]).
/// Laid out here from the page edge, or, for borders measured from the text, from the section's
/// odd-page text area: [`place_text_page_borders`] moves those to the page's own text area once
/// its header and footer are known.
pub(crate) fn page_border_rules(s: &SectionProps, page_in_section: usize) -> Vec<Placed> {
    if !s.page_border_on(page_in_section) {
        return Vec::new();
    }
    let text = s.page_borders_from_text.then(|| BorderFrame::text(s, (s.text_left(false), s.text_left(false) + s.text_width()), (false, false)));
    border_rules_in(s, text)
}

/// What page borders measured from the text go round (`w:offsetFrom="text"`, ECMA-376 §17.6.10):
/// the edges of the text area on a page, each side's border sitting its space outside it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BorderFrame {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

impl BorderFrame {
    /// The text area of a page of `s` whose text runs across `(left, right)`: the top and bottom
    /// margins, or, where the page shows a header (footer) the border surrounds
    /// (`surround`: header, footer), the header (footer) distance when that is nearer the edge.
    pub(crate) fn text(s: &SectionProps, (left, right): (f32, f32), (header, footer): (bool, bool)) -> BorderFrame {
        let mut top = s.margin_top.abs();
        let mut bottom = s.page_h - s.margin_bottom.abs();
        if header && s.header.is_finite() {
            top = top.min(s.header);
        }
        if footer && s.footer.is_finite() {
            bottom = bottom.max(s.page_h - s.footer);
        }
        BorderFrame { left, top, right, bottom }
    }
}

/// The page border rules of `s`: each side's line `space` points in from the page edge (its outer
/// edge there), or, with `text`, `space` points out from that text area (its inner edge there),
/// the line widening towards the page edge. A line that would cross the page edge sits against it.
fn border_rules_in(s: &SectionProps, text: Option<BorderFrame>) -> Vec<Placed> {
    let mut v = Vec::new();
    let Some(b) = &s.page_borders else { return v };
    let sp = |e: &Option<Border>| e.map(|x| x.space).unwrap_or(24.0);
    let half = |e: &Option<Border>| e.filter(Border::is_drawn).map(|x| super::display::band_width(&x) / 2.0).unwrap_or(0.0);
    // Each side's line centre, half its band (`h`) from the edge `space` is measured from: in
    // from the page edge (`lo` sides, at 0) or out from the text, and no nearer the edge than `h`.
    let lo = |e: &Option<Border>, text_edge: Option<f32>| {
        let h = half(e);
        text_edge.map_or(sp(e) + h, |t| t - sp(e) - h).max(h)
    };
    let hi = |e: &Option<Border>, text_edge: Option<f32>, edge: f32| {
        let h = half(e);
        text_edge.map_or(edge - sp(e) - h, |t| t + sp(e) + h).min(edge - h)
    };
    let x0 = lo(&b.left, text.map(|f| f.left));
    let y0 = lo(&b.top, text.map(|f| f.top));
    let x1 = hi(&b.right, text.map(|f| f.right), s.page_w);
    let y1 = hi(&b.bottom, text.map(|f| f.bottom), s.page_h);
    box_rules(&mut v, (x0, y0, x1, y1), [b.top, b.bottom, b.left, b.right], [false; 2]);
    v
}

/// Page borders measured from the text, laid out again on each page (after its header, footer
/// and the mirrored margins' move are known) round the page's own text area: `page.body`'s sides,
/// and the header and footer the page shows unless `w:bordersDoNotSurroundHeader` /
/// `w:bordersDoNotSurroundFooter` (`surround` false) leave them out.
pub(crate) fn place_text_page_borders(pages: &mut [Page], sections: &[(usize, &SectionProps)], surround: (bool, bool)) {
    for page in pages.iter_mut().filter(|p| p.borders > 0) {
        let Some((_, s)) = sections.get(page.section) else { continue };
        if !s.page_borders_from_text {
            continue;
        }
        let shows = (surround.0 && page.header_story.is_some(), surround.1 && page.footer_story.is_some());
        let frame = BorderFrame::text(s, (page.body.x, page.body.x + page.body.w), shows);
        let rules = border_rules_in(s, Some(frame));
        let placed = page.items.iter().take(page.borders).take_while(|it| matches!(it, Placed::Rule { .. })).count();
        if placed == page.borders && rules.len() == placed {
            page.items.splice(..placed, rules);
        }
    }
}

impl PageBuilder<'_> {
    /// Footnotes go under the column whose text refers to them, as wide as the column, and only
    /// that column's text ends above them: a section with two or more columns, notes at the page
    /// bottom, before compatibility mode 15 (`compatibilityMode` < 15, every .doc). `notes` then
    /// holds the current column's notes. From mode 15 the page keeps one note area.
    pub(crate) fn col_notes(&self) -> bool {
        self.legacy_notes && !self.web && !self.sect_beneath && self.cols.len() > 1
    }
    /// The width footnotes are laid out for: the current column's ([`Self::col_notes`]), else
    /// the section's text width.
    pub(crate) fn note_w(&self) -> f32 {
        if self.col_notes() { self.col_w() } else { self.sect.text_width() }
    }
    /// The footnote separators for the current note area.
    pub(crate) fn seps(&self) -> &NoteSeps {
        if self.col_notes() { self.col_seps.get(self.col).unwrap_or(&self.seps) } else { &self.seps }
    }
    /// The lowest bottom of the text the current note area goes below: the page's body text
    /// ([`Self::body_floor`]), or the current column's ([`Self::col_notes`]).
    pub(crate) fn note_floor(&self) -> f32 {
        if !self.col_notes() {
            return self.body_floor();
        }
        let Some(pg) = self.pages.last() else { return self.top };
        let left = self.sect.text_left(self.mirror);
        // An item belongs to the column nearest its left edge.
        let col_of = |x: f32| {
            let gap = |(cx, cw): &(f32, f32)| {
                let (a, b) = (left + cx, left + cx + cw);
                if x < a {
                    a - x
                } else if x > b {
                    x - b
                } else {
                    0.0
                }
            };
            self.cols.iter().enumerate().min_by(|(_, a), (_, b)| gap(a).total_cmp(&gap(b))).map(|(i, _)| i)
        };
        pg.items
            .iter()
            .skip(self.page_items_start)
            .filter_map(|it| match it {
                Placed::Lines { story: StoryRef::Body, x, .. } if col_of(*x) == Some(self.col) => Some(v_span(it).1),
                Placed::Cell { story: StoryRef::Body, rect, .. } if col_of(rect.x) == Some(self.col) => Some(v_span(it).1),
                _ => None,
            })
            .fold(self.top, f32::max)
    }
    /// Leaving the current column for the next one on the page ([`Self::col_notes`]): its notes
    /// go at its foot, and what of them doesn't fit there continues at the foot of the next
    /// column, whose text ends above it.
    fn leave_column_notes(&mut self) {
        let before = self.carry.len();
        self.flush_notes();
        self.notes = self.carry.split_off(before.min(self.carry.len()));
    }
    /// A continuous section starts below the columns on this page ([`Self::col_notes`]): the
    /// current column's notes go at its foot (what doesn't fit continues on the next page), and
    /// the text and notes that follow on the page stay above the columns' note areas.
    pub(crate) fn end_column_notes(&mut self) {
        if !self.col_notes() {
            return;
        }
        self.flush_notes();
        self.orig_bottom = self.orig_bottom.min(self.col_notes_top);
        self.cap_columns();
    }
    /// A section starting in the next column of the page ([`Self::col_notes`]): see
    /// [`Self::leave_column_notes`].
    pub(crate) fn next_column_notes(&mut self) {
        if self.col_notes() {
            self.leave_column_notes();
        }
    }
    /// Space footnotes need at the bottom of the page to fit.
    pub(crate) fn notes_h(&self) -> f32 {
        self.stack_h(&self.notes)
    }
    /// Space footnotes are drawn in when there is room: [`Self::notes_h`] with the last note's
    /// space after.
    fn notes_drawn_h(&self) -> f32 {
        self.notes_h() + self.notes.last().map_or(0.0, |n| n.hang)
    }
    /// The height a page's note area holding `notes` needs, with its separator and the room for
    /// the document's continuation notice ([`NoteSeps::area_h`]); the space after the last
    /// note's last paragraph may hang into the bottom margin ([`NoteBox::hang`]).
    pub(crate) fn stack_h(&self, notes: &[NoteBox]) -> f32 {
        match notes.first() {
            None => 0.0,
            Some(first) => self.seps().area_h(first.cont) + stack_fit_h(notes),
        }
    }
    /// Whether body text or a table is on the current page already (a text frame's lines are,
    /// though they leave `y` at the top).
    pub(crate) fn has_body_content(&self) -> bool {
        self.pages.last().is_some_and(|pg| {
            pg.items
                .iter()
                .skip(self.page_items_start)
                .any(|it| matches!(it, Placed::Lines { story: StoryRef::Body, .. } | Placed::Cell { story: StoryRef::Body, .. }))
        })
    }
    /// The lowest bottom of the body text and tables on the current page. A text frame's lines
    /// aren't in the flow (a frame at the foot of the page doesn't push the footnotes down, #2406
    /// review).
    pub(crate) fn body_floor(&self) -> f32 {
        let Some(pg) = self.pages.last() else { return self.top };
        let framed = |path: &wordcraft_doc::Path| matches!(path.0.as_slice(), [b] if self.framed_blocks.contains(b));
        pg.items
            .iter()
            .skip(self.page_items_start)
            .filter(|it| match it {
                Placed::Lines { story: StoryRef::Body, path, .. } => !framed(path),
                Placed::Cell { story: StoryRef::Body, .. } => true,
                _ => false,
            })
            .map(|it| v_span(it).1)
            .fold(self.top, f32::max)
    }
    /// Place the collected footnotes at the bottom of the current page (under the current
    /// column, [`Self::col_notes`]). When they don't all fit below the body (`bottom`), the note
    /// that doesn't is split at a line and its rest, with the notes after it, continues on the
    /// next page.
    pub(crate) fn flush_notes(&mut self) {
        let mark_floor = self.mark_floor.take();
        if self.notes.is_empty() {
            return;
        }
        let floor = mark_floor.unwrap_or_else(|| self.note_floor());
        let total = self.notes_h();
        let in_col = self.col_notes();
        let (x, width) = if in_col { (self.col_x(), self.col_w()) } else { (self.sect.text_left(self.mirror), self.sect.text_width()) };
        let seps = self.seps().clone();
        // The note area starts below the text (a page of continued notes alone: at its top).
        let area = self.bottom.max(floor);
        let fits = total <= self.orig_bottom - area + 0.01;
        // Drawn with the last note's space after above the margin when there is room for it,
        // otherwise right below the text with that space hanging past it.
        let hang = self.notes.last().map_or(0.0, |n| n.hang);
        let low = (self.orig_bottom - total - hang).max(floor.max(self.y).min(self.orig_bottom - total));
        let mut top = match (fits, self.beneath) {
            (false, _) => area,
            // Below the page's last line of text.
            (true, true) => mark_floor.unwrap_or_else(|| self.body_floor()).min(low),
            (true, false) => low,
        };
        let notes = std::mem::take(&mut self.notes);
        // A page that starts with a continued note gets the continuation separator.
        let cont = notes.first().is_some_and(|n| n.cont);
        let mut y = top + seps.sep_h(cont);
        let mut placed = Vec::new();
        // Where the continuation notice goes, below a note that continues on the next page.
        let mut notice_y = None;
        // The bottom of what is placed (with the notice).
        let mut end = y;
        let mut rest = notes.into_iter();
        while let Some(n) = rest.next() {
            let room = self.orig_bottom - y;
            // Its space after may hang below the margin when it ends the page's notes.
            if fits || n.h - n.hang <= room + 0.01 {
                let ny = y;
                y += n.h;
                end = y - n.hang;
                placed.push((n, ny));
                continue;
            }
            // Split at the last line that fits with the notice below it. The page's first note
            // always leaves something here (its first line, or all of it if it can't be split),
            // so continuing ends. Widow/orphan control in the note keeps two of a paragraph's
            // lines on either side; the page's first note gives that up before it gives up the
            // page's room.
            let first = placed.is_empty();
            let room = room - seps.notice_h();
            let fit = |cuts: Vec<f32>| cuts.into_iter().rev().find(|&c| c <= room + 0.01);
            let cut = fit(n.kept_cuts()).or_else(|| if first { fit(n.cuts()).or(n.cuts().first().copied()) } else { None });
            match cut {
                Some(c) => {
                    let (head, tail) = n.split(c);
                    notice_y = Some(y + head.h);
                    end = y + head.h + seps.notice_h();
                    placed.push((head, y));
                    self.carry.push(tail);
                }
                None if first => {
                    end = y + n.h - n.hang;
                    placed.push((n, y));
                }
                None => self.carry.push(n),
            }
            self.carry.extend(rest.by_ref());
            break;
        }
        // Notes that continue on the next page still end on the bottom margin, the room left
        // going above the separator (Word for Mac 16.114.4), unless they go beneath the text.
        if !fits && !self.beneath {
            let shift = (self.orig_bottom - end).max(0.0);
            top += shift;
            notice_y = notice_y.map(|ny| ny + shift);
            for (_, ny) in &mut placed {
                *ny += shift;
            }
        }
        if in_col {
            self.col_notes_top = self.col_notes_top.min(top);
        }
        if let Some(pg) = self.pages.last_mut() {
            match if cont { &seps.cont } else { &seps.sep } {
                Some((items, _)) => pg.items.extend(items.iter().cloned().map(|mut it| {
                    it.translate(x, top);
                    it
                })),
                None => {
                    let len = if cont { width } else { NOTE_SEP_W.min(width) };
                    let sy = top + seps.sep_h(cont) - sep_rise(seps.default_size);
                    let border = Border::single(sep_weight(seps.default_size));
                    pg.items.push(Placed::Rule { x0: x, y0: sy, x1: x + len, y1: sy, border });
                }
            }
            for (n, ny) in placed {
                for mut it in n.items {
                    it.translate(x, ny);
                    pg.items.push(it);
                }
            }
            if let (Some(ny), Some((items, _))) = (notice_y, &seps.notice) {
                pg.items.extend(items.iter().cloned().map(|mut it| {
                    it.translate(x, ny);
                    it
                }));
            }
        }
    }
    /// A top-level block starts here (see `block_marks`).
    pub(crate) fn mark_block(&mut self) {
        if let Some(pg) = self.pages.last() {
            let behind = self.behind.last().copied().unwrap_or(0);
            self.block_marks.push(pg.items.len().saturating_sub(behind));
        }
    }
    /// Justified vertical alignment: share the room left below the page's text out equally
    /// between the gaps of its blocks, so the last line sits on the bottom margin (above the
    /// footnotes). A page with one block, or several columns, stays at the top.
    fn justify_page(&mut self) {
        if self.web || self.cols.len() > 1 {
            return;
        }
        let behind = self.behind.last().copied().unwrap_or(0);
        let first = self.page_items_start;
        // The room is measured below the last paragraph's space after: Word for Mac 16.113.4 keeps
        // it inside the justified height (72 pt after leaves the last line 72 pt above the margin).
        let space = (self.orig_bottom - self.notes_drawn_h() - self.y).max(0.0);
        let Some(pg) = self.pages.last_mut() else { return };
        let front = pg.items.len().saturating_sub(behind);
        // Blocks that moved on to the next page whole leave a mark at the end: not a gap here.
        let mut cuts: Vec<usize> = self.block_marks.iter().copied().filter(|&m| m > first && m < front).collect();
        cuts.sort_unstable();
        cuts.dedup();
        if cuts.is_empty() || space <= 0.0 {
            return;
        }
        let gap = space / cuts.len() as f32;
        for (i, it) in pg.items.iter_mut().enumerate().skip(behind.saturating_add(first)) {
            let k = cuts.partition_point(|&c| c <= i.saturating_sub(behind));
            if k > 0 {
                it.translate(0.0, gap * k as f32);
            }
        }
    }
    /// A section that goes on on the current page (a continuous or next-column break) joins its
    /// vertical alignment to the page's, as Word does: any justified section justifies the page,
    /// sections that all ask for the same alignment get it, and mixed ones leave it at the top
    /// (Word-measured; [MS-OI29500] 2.1.561).
    pub(crate) fn join_valign(&mut self, v: wordcraft_doc::section::PageVAlign) {
        use wordcraft_doc::section::PageVAlign;
        self.page_valign = match (self.page_valign, v) {
            (PageVAlign::Justify, _) | (_, PageVAlign::Justify) => PageVAlign::Justify,
            (a, b) if a == b => a,
            _ => PageVAlign::Top,
        };
    }
    /// Section vertical alignment: move the page's body down (centre/bottom), or spread its
    /// blocks out (justified).
    pub(crate) fn apply_valign(&mut self) {
        let k = match self.page_valign {
            wordcraft_doc::section::PageVAlign::Top => return,
            wordcraft_doc::section::PageVAlign::Justify => return self.justify_page(),
            wordcraft_doc::section::PageVAlign::Center => 0.5,
            wordcraft_doc::section::PageVAlign::Bottom => 1.0,
        };
        if self.web {
            return;
        }
        let space = (self.orig_bottom - self.notes_drawn_h() - self.y).max(0.0) * k;
        let start = self.page_items_start;
        if let Some(pg) = self.pages.last_mut() {
            for it in pg.items.iter_mut().skip(start) {
                it.translate(0.0, space);
            }
        }
    }
    /// Takes back the page a page break has just started while nothing is on it, so a page start
    /// that follows (a next-page section) doesn't leave it blank: Word keeps the break's mark on
    /// the page before, and starts one page.
    pub(crate) fn take_back_break_page(&mut self) -> bool {
        let empty = self.after_break_mark
            && self.at_top()
            && self.notes.is_empty()
            && self.pages.len() > 1
            && self.pages.last().is_some_and(|p| p.items.len() == self.page_items_start);
        if !empty {
            return false;
        }
        self.pages.pop();
        self.behind.pop();
        self.front.pop();
        self.number = self.number.saturating_sub(1);
        self.after_break_mark = false;
        // The page before was aligned when it was left: nothing on it moves again.
        self.page_items_start = self.pages.last().map_or(0, |p| p.items.len());
        true
    }
    /// Draw each page's floating objects that are not behind the text over all of its text, in
    /// their own order: Word draws them on top, and the shading, borders and lines of the
    /// paragraphs and tables after their anchor would otherwise cover them (#5534). Once all
    /// pages are laid out, so going back to a [`Snap`] still finds the items where they went.
    /// Their place in reading order stays in [`Page::reading`].
    pub(crate) fn raise_front(&mut self) {
        for ((pg, ranges), behind) in self.pages.iter_mut().zip(&mut self.front).zip(&self.behind) {
            if ranges.is_empty() {
                continue;
            }
            let mut raised = vec![false; pg.items.len()];
            for r in ranges.drain(..) {
                let (start, end) = (r.start.saturating_add(*behind), r.end.saturating_add(*behind));
                raised.get_mut(start..end.min(pg.items.len())).into_iter().flatten().for_each(|f| *f = true);
            }
            let (top, under): (Vec<_>, Vec<_>) = std::mem::take(&mut pg.items).into_iter().zip(raised).enumerate().partition(|(_, (_, up))| *up);
            (pg.reading, pg.items) = under.into_iter().chain(top).map(|(at, (it, _))| (at, it)).unzip();
        }
    }
    /// Finish the current page: the lines between its columns, its vertical alignment and its
    /// footnotes, placed with the section state in effect (margins, gutter, separators).
    /// `new_page` starts with this; after it has run, `new_page` finds nothing left to finish.
    pub(crate) fn finish_page(&mut self) {
        self.close_group();
        self.close_column_lines();
        self.apply_valign();
        // The page is aligned once: finishing it again before it is left moves nothing twice.
        self.page_valign = wordcraft_doc::section::PageVAlign::Top;
        self.flush_notes();
    }
    /// Records the current page's wrap areas for tests (#1158).
    #[cfg(test)]
    pub(crate) fn record_wraps(&self) {
        if let Some(page) = self.pages.len().checked_sub(1) {
            let rects = self.excl.iter().map(|a| a.0).collect();
            crate::PAGE_WRAPS.with(|w| w.borrow_mut().insert(page, rects));
        }
    }
    pub(crate) fn new_page(&mut self, first_block: usize, body_top: f32) {
        self.break_pending = false;
        self.finish_page();
        self.beneath = self.sect_beneath;
        #[cfg(test)]
        self.record_wraps();
        if !self.excl.is_empty()
            && let Some(page) = self.pages.len().checked_sub(1)
        {
            self.cleared_wraps.push((page, self.excl.clone()));
        }
        self.excl.clear();
        // Floats placed above their anchors further down this page are known from its start.
        let early = self.early;
        self.excl.extend(early.get(&self.pages.len()).into_iter().flatten().map(|(_, _, a)| a.clone()));
        let page = self.pages.len();
        self.excl.extend(self.pins.iter().filter(|p| p.page == page).map(|p| p.area.clone()));
        // A page redo's pre-seeded zones (#1158): the page at `target` lays out with them known
        // from the start. `page` is the index of the page about to be pushed, so a block that
        // spans several pages seeds the one the redo meant, not merely the first it makes.
        if let Some((target, zones)) = self.seed.take() {
            if target == page {
                self.excl.extend(zones);
            } else if target > page {
                self.seed = Some((target, zones));
            }
        }
        self.seeded = self.excl.len();
        self.framed.clear();
        self.float_tables.clear();
        if self.sect.line_numbers.as_ref().is_some_and(|l| l.restart == wordcraft_doc::section::LineNumberRestart::Page) {
            self.line_no = 0;
        }
        let s = self.sect;
        self.number = self.restart_at.take().unwrap_or_else(|| self.number.saturating_add(1));
        let body_top = self.page_body_top(body_top, self.number);
        let (w, h) = if self.web { (s.page_w, f32::MAX / 4.0) } else { (s.page_w, s.page_h) };
        let bottom = self.body_bottom(body_top, self.number);
        let body = Rect::new(s.text_left(self.mirror), body_top, s.text_width(), (bottom - body_top).max(36.0));
        let mut decor = Vec::new();
        if !self.web {
            // The page's place in its section: the pages before it of the same section.
            let in_section = self.pages.iter().rev().take_while(|p| p.section == self.sect_idx).count();
            decor = page_border_rules(s, in_section);
        }
        self.page_items_start = decor.len();
        let borders = decor.len();
        self.block_marks.clear();
        self.page_valign = s.valign;
        self.pages.push(Page { w, h, section: self.sect_idx, number: self.number, body, first_block, items: decor, borders, ..Default::default() });
        self.behind.push(0);
        self.front.push(Vec::new());
        self.col = 0;
        self.cols = s.column_boxes();
        self.top = body_top;
        self.page_top = body_top;
        self.bottom = if self.web { f32::MAX / 8.0 } else { bottom };
        self.orig_bottom = self.bottom;
        self.y = self.top;
        // Notes continued from the page before come first in this page's note area.
        // (`cap_columns` below keeps the columns above them.)
        if !self.carry.is_empty() && !self.web {
            self.notes = std::mem::take(&mut self.carry);
        }
        self.max_y = self.top;
        self.content_bottom = self.top;
        self.col_notes_top = f32::MAX;
        self.page_footnote_refs = false;
        self.cap_columns();
        self.open_column_lines(first_block);
    }
    /// Start the lines between the current section's columns at `top` on this page, when it has
    /// them (Line between, `w:sep`).
    pub(crate) fn open_column_lines(&mut self, first_block: usize) {
        let s = self.sect;
        if self.web || !s.columns.separator || s.columns.count < 2 || self.pages.is_empty() {
            self.column_lines = None;
            return;
        }
        let xs = s
            .column_boxes()
            .windows(2)
            .filter_map(|w| match w {
                // Midway across the space between neighbours (leftwards in an RTL section).
                [(ax, aw), (bx, bw)] => {
                    let left = s.text_left(self.mirror);
                    let x = left + if bx >= ax { (ax + aw + bx) / 2.0 } else { (bx + bw + ax) / 2.0 };
                    Some((x, left + bx, left + bx + bw))
                }
                _ => None,
            })
            .collect();
        self.column_lines = Some(ColumnLines { page: self.pages.len() - 1, top: self.top, xs, first_block });
    }
    /// Draw the lines between the columns of the section's text on its page, from the top of
    /// that text to the bottom of its tallest column, as Word does: a continuous section in the
    /// middle of a page (columns for selected text, #5178) gets lines its own height, and a
    /// section with no text on the page none (space before alone included). They span the text's
    /// lines and table cells, not the space before its first paragraph or after its last. Called
    /// when the page or the section ends there, so the page's text below the section's top is the
    /// section's.
    pub(crate) fn close_column_lines(&mut self) {
        let Some(c) = self.column_lines.take() else { return };
        if c.page + 1 != self.pages.len() {
            return;
        }
        let flow_bottom = self.text_bottom();
        let Some(pg) = self.pages.get_mut(c.page) else { return };
        let Some((top, bottom)) = text_extent(&pg.items, c.first_block, None) else { return };
        let (top, bottom) = (top.max(c.top), bottom.min(flow_bottom));
        if bottom <= top + 0.5 {
            return;
        }
        for (x, left, right) in c.xs {
            // An empty following column gets no separator, even if an earlier column has text.
            if text_extent(&pg.items, c.first_block, Some((left, right))).is_some() {
                pg.items.push(Placed::Rule { x0: x, y0: top, x1: x, y1: bottom, border: Border::single(0.72) });
            }
        }
    }
    /// Where pinned object `oi` of paragraph `block` goes on the current page, if it is pinned
    /// ([`Pin`]).
    pub(crate) fn pinned(&self, block: usize, oi: usize) -> Option<Rect> {
        let page = self.pages.len().checked_sub(1)?;
        self.pins.iter().find(|p| (p.page, p.block, p.oi) == (page, block, oi)).map(|p| p.rect)
    }
    /// Balancing columns around pinned objects on this page with another column to go: a line
    /// pushed below the column's end by one moves on, even from the top of the first column.
    pub(crate) fn pinned_room_ahead(&self) -> bool {
        let page = self.pages.len().saturating_sub(1);
        self.balance.is_some_and(|(p, _)| p == page) && self.col + 1 < self.cols.len() && self.pins.iter().any(|p| p.page == page)
    }
    /// Where the columns end on this page: the page bottom above its footnotes, or higher up
    /// when the columns are balanced.
    pub(crate) fn cap_columns(&mut self) {
        self.bottom = self.uncapped_bottom();
        if let Some((page, h)) = self.balance
            && page + 1 == self.pages.len()
        {
            self.bottom = self.bottom.min(self.top + h);
        }
    }
    /// Where page `number`'s body starts when it is started at `body_top`: below the even header
    /// on an even page that shows one of its own.
    fn page_body_top(&self, body_top: f32, number: u32) -> f32 {
        match self.even_body_top {
            Some(even) if number.is_multiple_of(2) => even,
            _ => body_top,
        }
    }
    /// The bottom of the body on a page started with its body at `body_top`: a footer taller than
    /// the bottom margin pushes it up (Word: no gap), leaving it at least a little room.
    fn body_bottom(&self, body_top: f32, number: u32) -> f32 {
        // ODF keeps the footer's spacing above a footer too tall for the bottom margin.
        let gap = if self.sect.footer_gap.is_finite() { self.sect.footer_gap.clamp(0.0, 1584.0) } else { 0.0 };
        // Page `number`'s footer: the even pages' one when it differs.
        let foot_top = if number.is_multiple_of(2) { self.even_foot_top } else { self.foot_top };
        // An exact (negative) bottom margin ends the body at its size; the footer overlaps it.
        if self.sect.bottom_exact() {
            return self.sect.page_h - self.sect.margin_bottom.abs();
        }
        (self.sect.page_h - self.sect.margin_bottom).min((foot_top - gap).max(body_top + 36.0))
    }
    /// Whether the text now ends where the current page's footer starts: a footer taller than the
    /// bottom margin pushed the page's body up ([`Self::body_bottom`]) and nothing (balanced
    /// columns, notes, the minimum body height, an ODF gap above the footer) moved the bottom
    /// since. The page's own body rectangle is used, so a different first page's footer counts.
    pub(crate) fn at_footer_top(&self) -> bool {
        if self.web || (self.sect.footer_gap.is_finite() && self.sect.footer_gap > 0.0) {
            return false;
        }
        let margin = self.sect.page_h - self.sect.margin_bottom.abs();
        self.pages.last().is_some_and(|p| {
            let foot = p.body.y + p.body.h;
            p.body.h > 36.01 && foot < margin - 0.01 && (self.bottom - foot).abs() <= 0.01
        })
    }
    /// The room for text in the next column, or on the page [`Self::advance`] starts after the
    /// last: there, below its body top (`body_top`) and above its footer and the notes carried
    /// onto it (#3907 CodeRabbit: a different first page's header or footer doesn't shrink it).
    pub(crate) fn next_room(&self, body_top: f32) -> f32 {
        if self.col + 1 < self.cols.len() {
            // Under their own columns the notes so far don't shorten the next one.
            if self.col_notes() { self.orig_bottom - self.top } else { self.uncapped_bottom() - self.top }
        } else if self.web {
            f32::MAX / 8.0 - body_top
        } else {
            let number = self.restart_at.unwrap_or_else(|| self.number.saturating_add(1));
            let body_top = self.page_body_top(body_top, number);
            self.body_bottom(body_top, number) - self.stack_h(&self.carry) - body_top
        }
    }
    /// The bottom of the columns without balancing: above the footnotes.
    pub(crate) fn uncapped_bottom(&self) -> f32 {
        self.orig_bottom - self.notes_h()
    }
    /// Below the text on this page: the tallest column's bottom.
    pub(crate) fn text_bottom(&self) -> f32 {
        self.max_y.max(self.y)
    }
    pub(crate) fn col_x(&self) -> f32 {
        self.sect.text_left(self.mirror) + self.cols.get(self.col).map(|c| c.0).unwrap_or(0.0)
    }
    pub(crate) fn col_w(&self) -> f32 {
        self.cols.get(self.col).map(|c| c.1).unwrap_or_else(|| self.sect.text_width())
    }
    pub(crate) fn at_top(&self) -> bool {
        self.y <= self.top + 0.01
    }
    /// At the top with nothing above on this page, so moving on gains no room. A continuous
    /// section starting mid-page is at its top but not fresh: what doesn't fit there goes to the
    /// next page (#3907).
    /// A page-anchored body text frame reaching into the column's text leaves it not fresh: the
    /// text gains room below or beside the frame by moving on.
    pub(crate) fn fresh(&self) -> bool {
        self.fresh_reaching((0.0, 0.0))
    }
    /// [`Self::fresh`] for text that `reach` takes past the column's left and right edges (a
    /// paragraph's negative indents).
    pub(crate) fn fresh_reaching(&self, reach: (f32, f32)) -> bool {
        self.at_page_top() && !self.framed_here(reach)
    }
    /// At the top of the page's text with nothing placed above it. A page-anchored frame is not
    /// content above it: a paragraph with a page break before needs no new page for one.
    pub(crate) fn at_page_top(&self) -> bool {
        self.at_top() && self.top <= self.page_top + 0.01
    }
    /// A page-anchored body text frame's wrap area reaches into the current column's text,
    /// widened by `reach` on the left and right.
    fn framed_here(&self, (left, right): (f32, f32)) -> bool {
        let (x0, x1) = (self.col_x() - left, self.col_x() + self.col_w() + right);
        self.framed.iter().any(|r| r.x < x1 && r.right() > x0 && r.y < self.bottom && r.bottom() > self.y)
    }
    /// Move to the next column or page.
    pub(crate) fn advance(&mut self, block: usize, body_top: f32) {
        if self.col + 1 < self.cols.len() {
            self.close_group();
            self.max_y = self.max_y.max(self.y);
            let in_col = self.col_notes();
            if in_col {
                self.leave_column_notes();
            }
            self.col += 1;
            self.y = self.top;
            if in_col {
                // This column ends above its own notes (those continued into it).
                self.cap_columns();
            }
        } else {
            self.new_page(block, body_top);
        }
    }
    /// Ends a border group left open on the page or column being left (see `group_close`).
    pub(crate) fn close_group(&mut self) {
        let close = std::mem::take(&mut self.group_close);
        let behind = self.behind.last().copied().unwrap_or(0);
        let Some(pg) = self.pages.last_mut() else { return };
        let (end, n) = (pg.items.len().saturating_sub(behind), close.len());
        pg.items.extend(close);
        // A block that moved on whole left its mark at the end: it stays there, not a gap for
        // justified vertical alignment.
        self.block_marks.iter_mut().filter(|m| **m == end).for_each(|m| *m = m.saturating_add(n));
    }
    pub(crate) fn page(&mut self) -> Option<&mut Page> {
        self.pages.last_mut()
    }
}

/// The top of the highest and the bottom of the lowest body text line or table cell among
/// `items` of top-level blocks from `first_block` on (the space before and after paragraphs left
/// out), `None` when there are none. Lines in table cells count by their cell's box, which clips
/// what overflows an exact row height. Items are picked by the block they belong to, not by their
/// order (objects behind the text go first) or place (a floating table of an earlier section can
/// sit lower).
fn text_extent(items: &[Placed], first_block: usize, column: Option<(f32, f32)>) -> Option<(f32, f32)> {
    let in_column = |x: f32| column.is_none_or(|(left, right)| x >= left - 0.5 && x < right);
    let ours = |path: &wordcraft_doc::Path| path.0.first().is_some_and(|b| *b as usize >= first_block);
    items
        .iter()
        .filter_map(|it| match it {
            Placed::Lines { story: StoryRef::Body, path, x, y, para, l0, l1, .. } if path.depth() == 0 && ours(path) && in_column(*x) => {
                Some((*y, item_bottom(*y, para, *l0, *l1)?))
            }
            Placed::Cell { story: StoryRef::Body, table, rect, .. } if ours(table) && in_column(rect.x + rect.w / 2.0) => {
                Some((rect.y, rect.bottom()))
            }
            _ => None,
        })
        .filter(|(t, b)| t.is_finite() && b.is_finite())
        .reduce(|(t0, b0), (t1, b1)| (t0.min(t1), b0.max(b1)))
}

pub(crate) fn item_bottom(y: f32, para: &ParaLayout, l0: usize, l1: usize) -> Option<f32> {
    let f = para.lines.get(l0)?;
    let l = para.lines.get(l1.checked_sub(1)?)?;
    Some(y + l.top + l.height - f.top)
}

/// Where body text starts: the top margin, or below the header if it's taller (not when the top
/// margin is exact, ECMA-376 §17.6.11: the text starts at its size and the header overlaps it).
pub(crate) fn body_top_for(ctx: &mut Ctx, sect: &SectionProps, header: Option<u32>) -> f32 {
    if sect.top_exact() {
        return sect.margin_top.abs();
    }
    let Some(id) = header else { return sect.margin_top };
    let Some(part) = ctx.doc.parts.get(&id) else { return sect.margin_top };
    let blocks = part.blocks.clone();
    // Placed as `headers_footers` draws it, so page-relative floats wrap the same way.
    let frame = PageFrame { sect, margin_area: None, origin: (sect.text_left(ctx.mirror), sect.header), number: 1, mirror: ctx.mirror };
    let track = std::mem::replace(&mut ctx.track_totals, false);
    let (h, ..) = with_pin(ctx, id, sect, 1, None, |ctx| {
        let mut laid = layout_box(ctx, BoxInput::other(StoryRef::Part(id), &blocks, sect.text_width(), 0, Some(frame)));
        // A header stops at half the page: the body starts below what is kept of it.
        if let Some(cut) = super::headers::half_page_cut(&laid.items, StoryRef::Part(id), &blocks, sect.page_h) {
            super::headers::clip_header(&mut laid.items, StoryRef::Part(id), &blocks, cut);
        }
        let after = last_space_after_bottom(&laid.items, StoryRef::Part(id), blocks.len()).unwrap_or(0.0);
        // Before Word 2013's layout a header's top and bottom objects count as `layout_box` found
        // them (`BoxLayout::legacy_reach`, #6805), with the distance below them.
        let legacy = crate::boxes::is_legacy_header(ctx, StoryRef::Part(id));
        let drawn = drawn_extent(&laid.items, StoryRef::Part(id), (after, legacy));
        drawn.map_or(laid.height, |d| d.max(after).max(laid.legacy_reach))
    });
    ctx.track_totals = track;
    // Word starts the body right below a header that reaches past the top margin, no gap;
    // ODF keeps the header's spacing.
    let gap = if sect.header_gap.is_finite() { sect.header_gap.clamp(0.0, 1584.0) } else { 0.0 };
    sect.margin_top.max(sect.header + h + gap)
}

/// Where the space after a header's last block ends, when that block is an in-flow paragraph (a
/// top-level paragraph that isn't in a text frame): Word counts that space in the header's height
/// when it starts the body below the header (ECMA-376 §17.3.1.33, §17.6.11; measured from PDFs
/// Word exported). `None` when the last block is a table or a framed paragraph, or isn't drawn.
fn last_space_after_bottom(items: &[Placed], story: StoryRef, blocks: usize) -> Option<f32> {
    let last = wordcraft_doc::Path::top(blocks.checked_sub(1)?);
    items.iter().rev().find_map(|it| match it {
        Placed::Lines { story: s, path, para, l0, l1, y, turn, .. }
            if *s == story && *path == last && *l1 == para.lines.len() && para.rp.frame.is_none() && !turn.is_turned() =>
        {
            let first = para.lines.get(*l0)?;
            let end = para.lines.get(l1.checked_sub(1)?)?;
            let after = if para.rp.space_after.is_finite() { para.rp.space_after.max(0.0) } else { 0.0 };
            Some(y + end.top - first.top + end.height + after)
        }
        _ => None,
    })
}

/// How far down a header's in-flow content reaches, as Word measures it to start the body below
/// it (measured from PDFs Word exported): its lines, and table cells down to their shading and
/// borders, while the empty paragraphs in cells (a cell's paragraph after a nested table) and
/// the rest of a borderless cell don't count. Empty paragraphs outside tables do (pressing Enter
/// in a header pushes the body down), and a line of only inline pictures that a float moved down
/// reaches down to its baseline. Text frames don't count. Floating objects only count through the lines they move down,
/// except a Top and Bottom one anchored in the header itself (not in its table cells): it moves
/// no header lines, but the body starts below it, when it starts above the end of the header's
/// text (`after`: where the space after its last paragraph ends; one set further down changes
/// nothing, measured in Word, #6805), and not before Word 2013's layout (`legacy`), where
/// `layout_box` measures them. `None` for turned text, which this doesn't measure.
pub(crate) fn drawn_extent(items: &[Placed], story: StoryRef, (after, legacy): (f32, bool)) -> Option<f32> {
    let mut bottom = 0.0f32;
    let mut objects = Vec::new();
    for it in items {
        match it {
            Placed::Lines { story: s, path, para, l0, l1, y, turn, .. } if *s == story => {
                if turn.is_turned() {
                    return None;
                }
                let in_cell = path.0.len() > 1;
                // A text frame adds nothing to the header's height, in every mode (Word's PDF
                // export); its part below the top margin is an obstacle for the body instead.
                if !in_cell && para.rp.frame.is_some() {
                    continue;
                }
                let first = para.lines.get(*l0)?;
                for (k, line) in para.lines.iter().enumerate().take(*l1).skip(*l0) {
                    let clusters = para.clusters.get(line.c0..line.c1).unwrap_or_default();
                    let text = clusters.iter().any(|c| c.kind == ClKind::Text);
                    let pictures = clusters.iter().any(|c| matches!(c.kind, ClKind::Object(_)) && c.obj_h > 0.0);
                    if !text && !pictures && in_cell {
                        continue;
                    }
                    // A line of only inline pictures that a floating object moved down reaches
                    // down to its pictures, on its baseline: Word starts the body right below an
                    // inline canvas under a top-and-bottom text box, without the descent.
                    let above = k.checked_sub(1).and_then(|p| para.lines.get(p)).map_or(0.0, |p| p.top + p.height);
                    let moved = line.top > above + 0.01;
                    let reach = if pictures && !text && moved { line.baseline - line.top } else { line.height };
                    bottom = bottom.max(y + line.top - first.top + reach);
                }
            }
            Placed::Fill { rect, .. } => bottom = bottom.max(rect.bottom()),
            Placed::Rule { y0, y1, border, .. } if border.is_visible() => bottom = bottom.max(y0.max(*y1)),
            Placed::Object { rect, spin, story: s, path, wrap: Wrap::TopAndBottom, .. } if *s == story && path.0.len() == 1 && !legacy => {
                objects.push(spin.bounds(*rect));
            }
            _ => {}
        }
    }
    let text_end = bottom.max(after);
    for r in objects.iter().filter(|r| r.y < text_end) {
        bottom = bottom.max(r.bottom());
    }
    bottom.is_finite().then_some(bottom)
}

/// Where the footer starts (as `headers_footers` places it), `f32::MAX` without one (or when the
/// file gave the bottom margin negative: the footer doesn't raise the body, ECMA-376 §17.6.11).
pub(crate) fn foot_top_for(ctx: &mut Ctx, sect: &SectionProps, footer: Option<u32>) -> f32 {
    if sect.bottom_exact() {
        return f32::MAX;
    }
    let Some(part) = footer.and_then(|id| ctx.doc.parts.get(&id).map(|p| (id, p))) else { return f32::MAX };
    let (id, blocks) = (part.0, part.1.blocks.clone());
    // Both passes are speculative: footer labels and equations must not advance body state.
    let counters = std::mem::take(&mut ctx.counters);
    let boxes = std::mem::take(&mut ctx.boxes);
    let chains = std::mem::take(&mut ctx.chains);
    let fields = ctx.fields.clone();
    let uses_totals = ctx.uses_totals;
    // Footer totals are filled after pagination; only body totals request another pass.
    let track = std::mem::replace(&mut ctx.track_totals, false);
    let (laid, ..) = with_pin(ctx, id, sect, 1, None, |ctx| {
        again(ctx, 0, |ctx| layout_box(ctx, BoxInput::other(StoryRef::Part(id), &blocks, sect.text_width(), 0, None)))
    });
    let top = sect.page_h - sect.footer - laid.height;
    let x = sect.margin_left + sect.gutter;
    let frame = PageFrame { sect, margin_area: None, origin: (x, top), number: fields.page, mirror: ctx.mirror };
    // Position the same story from the same numbering and box-budget baseline.
    ctx.counters = Default::default();
    ctx.boxes = Default::default();
    ctx.chains = Default::default();
    ctx.fields = fields.clone();
    let (positioned, _, _, pinned_wraps) = with_pin(ctx, id, sect, frame.number, None, |ctx| {
        again(ctx, 0, |ctx| layout_box(ctx, BoxInput::other(StoryRef::Part(id), &blocks, sect.text_width(), 0, Some(frame))))
    });
    ctx.counters = counters;
    ctx.boxes = boxes;
    ctx.chains = chains;
    ctx.fields = fields;
    ctx.uses_totals = uses_totals;
    ctx.track_totals = track;
    let wrap_top = positioned
        .exclusions
        .iter()
        .filter(|(r, tb, ..)| *tb && super::footer_band_overlap(Rect::new(r.x, r.y + top, r.w, r.h), sect))
        .map(|(r, ..)| top + r.y)
        .chain(pinned_wraps.iter().filter(|(r, ..)| super::footer_band_overlap(*r, sect)).map(|(r, ..)| r.y))
        .fold(top, f32::min);
    // Flow-table strokes extend above their cell boxes. Floating decorations keep their wrap rules.
    let flow_cells: Vec<_> = laid
        .items
        .iter()
        .filter_map(|item| match item {
            Placed::Cell { rect, table, story: own, .. }
                if *own == StoryRef::Part(id)
                    && table.0.len() == 1
                    && table
                        .0
                        .first()
                        .and_then(|i| blocks.get(*i as usize))
                        .is_some_and(|b| matches!(&**b, Block::Table(t) if table::float(ctx, t).is_none())) =>
            {
                Some(rect)
            }
            _ => None,
        })
        .collect();
    laid.items
        .iter()
        .filter_map(|item| match item {
            Placed::Rule { x0, x1, y0, y1, border }
                if border.is_visible()
                    && (y0 - y1).abs() < 0.01
                    && flow_cells.iter().any(|r| (r.y - y0).abs() < 0.01 && *x0 <= r.x + 0.01 && *x1 >= r.right() - 0.01) =>
            {
                Some(top + y0 - border.drawn_width() / 2.0)
            }
            _ => None,
        })
        .fold(wrap_top, f32::min)
}

/// Where a box of laid-out items sits on its page, for floating objects positioned relative to
/// the page or its margins.
#[derive(Clone, Copy)]
pub(crate) struct PageFrame<'a> {
    pub(crate) sect: &'a SectionProps,
    /// Override the Margin anchor area (its top and bottom) with the rendered body's, without
    /// changing the declared margin bands: a header or footer that reaches past its margin moves
    /// the area Word measures from (#2485).
    pub(crate) margin_area: Option<(f32, f32)>,
    /// Page position of the box's (0, 0); (0, 0) for body text.
    pub(crate) origin: (f32, f32),
    /// The page's number: inside and outside are left and right on odd pages, the other way
    /// round on even ones.
    pub(crate) number: u32,
    /// Whether an even page is mirrored ([`mirror_even_pages`]).
    pub(crate) mirror: bool,
}

impl PageFrame<'_> {
    pub(crate) fn even(&self) -> bool {
        self.number.is_multiple_of(2)
    }

    /// The widths of the page's left and right margins (the gutter is on the inside, or on the
    /// right with `rtl_gutter`), and how
    /// far [`mirror_even_pages`] moves what is laid out on it.
    pub(crate) fn sides(&self) -> (f32, f32, f32) {
        let s = self.sect;
        // A gutter `w:rtlGutter` puts on the right widens the right margin instead.
        let (inside, outside) = (s.text_left(self.mirror), s.margin_right + (s.gutter - s.left_gutter(self.mirror)));
        let shift = outside - inside;
        if self.mirror && self.even() && shift.is_finite() { (outside, inside, shift) } else { (inside, outside, 0.0) }
    }

    /// Alignment `a` across the page: inside and outside become right and left on an even page.
    pub(crate) fn h_align(frame: Option<&Self>, a: Option<FloatAlign>) -> Option<FloatAlign> {
        match a {
            Some(FloatAlign::Inside) if frame.is_some_and(Self::even) => Some(FloatAlign::End),
            Some(FloatAlign::Outside) if frame.is_some_and(Self::even) => Some(FloatAlign::Start),
            a => a,
        }
    }
}

/// The Margin anchor area down the page, start and extent: the rendered body when `f` has one
/// (both edges: Word centres a header picture between the body's top and the footer's top, not
/// down to the declared bottom margin), else the declared margins; at least 18 pt, as
/// [`SectionProps::text_height`]. The rendered bottom only ever lifts the area: a body held at
/// its minimum height below the declared bottom margin doesn't stretch it.
pub(crate) fn margin_y(f: &PageFrame) -> (f32, f32) {
    let s = f.sect;
    match f.margin_area {
        Some((top, bottom)) => (top, (bottom.min(s.page_h - s.margin_bottom.abs()) - top).max(18.0)),
        None => (s.margin_top.abs(), s.text_height()),
    }
}

/// The page `pb` is filling, for placing floating objects on it (`mirror`: [`Ctx::mirror`]).
pub(crate) fn page_frame<'a>(pb: &PageBuilder<'a>, mirror: bool) -> PageFrame<'a> {
    PageFrame { sect: pb.sect, margin_area: None, origin: (0.0, 0.0), number: pb.number, mirror }
}

/// With Different odd and even pages and no mirrored margins (`on`: [`Ctx::even_gutter`]), an
/// even page has its gutter on the right, and [`super::headers::mirror_even_pages`] moves what is
/// laid out on it left by the gutter. The section `s` as page `number` then has it (the gutter on
/// the right, as `w:rtlGutter` puts it), for measuring floats from the page; `None` on odd pages
/// and when nothing moves.
pub(crate) fn even_gutter_sect(on: bool, s: &SectionProps, number: u32) -> Option<SectionProps> {
    let moves = on && number.is_multiple_of(2) && !s.rtl_gutter && s.gutter.is_finite() && s.gutter > 0.0;
    moves.then(|| SectionProps { rtl_gutter: true, ..s.clone() })
}

impl<'a> PageFrame<'a> {
    /// This frame on a page whose gutter moves to the right (`even`: [`even_gutter_sect`]): the
    /// page's margins as they end up, and the box's origin where the move takes it, so that what
    /// is placed from the page edge stays there once the page's content has moved.
    pub(crate) fn gutter_moved<'b>(self, even: Option<&'b SectionProps>) -> PageFrame<'b>
    where
        'a: 'b,
    {
        match even {
            Some(s) if !self.mirror => PageFrame { sect: s, origin: (self.origin.0 - s.gutter, self.origin.1), ..self },
            _ => self,
        }
    }
}

#[cfg(test)]
#[path = "tests/footnotes_in_columns_more.rs"]
mod footnotes_in_columns_more;
