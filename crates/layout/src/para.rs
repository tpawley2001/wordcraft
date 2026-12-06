//! Paragraph layout: resolve runs, shape them into clusters, break lines (first-fit, as word
//! processors do), place tabs, list labels and alignment.

use std::collections::VecDeque;
use std::sync::Arc;

use wordcraft_doc::math::MathJc;
use wordcraft_doc::numbering::{Level, LevelSuffix};
use wordcraft_doc::para::{COLUMN_BREAK, InlineObject, LINE_BREAK, NoteKind, OBJ, PAGE_BREAK, PTabAlign, PTabBase, RubyAlign, SOFT_HYPHEN, WrapText};
use wordcraft_doc::props::{Align, CharProps, CombineBrackets, LineSpacing, ParaProps, TabAlign, TabLeader, TabStop, TextAlignment};
use wordcraft_doc::resolve::{ResolvedChar, ResolvedPara};
use wordcraft_doc::section::NumFormat;
use wordcraft_doc::{Document, Paragraph};
use wordcraft_fonts::FaceRef;

use crate::NumeralMode;
use crate::fields::{FIELD_SHADING, FieldCtx, field_code_text, reference_link, shown_field_text_in};

mod bidi;
mod builder;
#[cfg(test)]
pub(crate) use builder::TEST_TWINS;
#[cfg(test)]
mod caps_word_tests;
mod chars;
mod eqfield;
mod grid;
mod justify;
pub(crate) mod kashida;
#[cfg(test)]
mod ligature_default_tests;
#[cfg(test)]
mod office_font_alt_tests;
#[cfg(test)]
pub(crate) use justify::compress_space_room;
mod lines;
mod model;
mod paragraph;
mod proof;
mod tabs;
mod view;

pub use bidi::{bidi_levels, visual_order};
pub(crate) use builder::left_out;
#[cfg(test)]
use chars::MISSING_ROMAN_FONT;
pub(crate) use chars::caps_char;
#[cfg(test)]
pub(crate) use chars::lookup_family;
#[cfg(test)]
use chars::{MISSING_SANS_FONT, lookup_script_family};
pub use chars::{
    draws_something, east_asian_substitute_face, east_asian_substitute_face_with, reported_font_name, substitute_face, substitute_face_with,
};
#[cfg(test)]
pub(crate) use chars::{ligature_features, number_and_set_features, remap_range, thai_run_face};
pub(crate) use grid::TWIP_ROUNDING;
pub use grid::{Exclusion, Grid, east_asian, is_east_asian};
#[cfg(test)]
use lines::break_lines;
pub(crate) use lines::{row_text_start, takes_room};
pub(crate) use model::border_room;
pub use model::{
    CellText, ClKind, Cluster, Enclosed, FaceRun, Glyph, Label, LabelPicture, LabelRun, LangClass, Line, LineEnd, NumPart, PARA_MARK_WIDTH, ParaEnv,
    RubyLayout, RunLangs, StyleRun, VisCl,
};
pub(crate) use paragraph::effective_para;
#[cfg(test)]
pub(crate) use paragraph::glue_objects;
pub use paragraph::layout_para;
pub(crate) use paragraph::layout_para_with_styles;
#[cfg(test)]
pub(crate) use paragraph::word_widths;
pub use proof::{ProofRun, is_list_item, paragraph_issues, proof_runs, proof_text};
pub(crate) use view::Share;

/// A paragraph joined to the one before it at a hidden mark, below compatibility mode 15: its
/// lines (from the first line starting at or after byte `start` of the joined text) take its own
/// borders and shading, as Word draws them; the line it shares with the paragraph before takes
/// that paragraph's.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BoxPart {
    pub(crate) start: usize,
    pub(crate) borders: Option<wordcraft_doc::props::Borders>,
    pub(crate) shading: Option<wordcraft_doc::props::Rgb>,
}

/// The East Asian family requested by layout for this run, before installed-font substitution.
/// A theme slot takes precedence over the inherited name and can have no resolved face.
pub fn east_asian_font<'a>(doc: &'a Document, run: &'a ResolvedChar) -> Option<&'a str> {
    chars::east_asian_font(doc, run)
}

/// A laid-out paragraph.
#[derive(Clone, Debug)]
pub struct ParaLayout {
    pub rp: ResolvedPara,
    /// Fonts the shown text (and list label) asks for that aren't installed, each with a face
    /// it was drawn in instead: a substitute or a fallback face covering its characters.
    pub substituted: Vec<(String, FaceRef)>,
    pub styles: Vec<StyleRun>,
    /// Resolved style index for the paragraph mark (including table character formatting).
    pub mark_style: u32,
    pub glyphs: Vec<Glyph>,
    pub clusters: Vec<Cluster>,
    pub lines: Vec<Line>,
    pub label: Option<Label>,
    /// Sum of line heights (without space before/after).
    pub height: f32,
    /// The width of the column the lines were broken in: where a right-to-left paragraph's tab
    /// positions are measured back from.
    pub col_width: f32,
    pub text_len: usize,
    /// Drawing segments that start inside a whole-paragraph grapheme/complex-script cluster.
    /// Font or run formatting can split the drawing, but cannot introduce an edit/wrap stop.
    joined_cluster_starts: Vec<usize>,
    /// Paragraph contains fields whose text depends on the page.
    pub has_page_fields: bool,
    /// Note references (part id) in this paragraph, by cluster index.
    pub notes: Vec<(usize, u32)>,
    /// Proofing issues: (byte start, byte end, grammar?).
    pub issues: Vec<(usize, usize, bool)>,
    /// Drop cap: (clusters at the start that form it, lines it drops, the indent of those lines:
    /// the letter's width and its distance from the text, or 0 in the margin).
    pub drop_cap: Option<(usize, u8, f32)>,
    /// Clusters after which the line may break with a hyphen (soft hyphens, auto hyphenation), sorted.
    pub hyph_after: Vec<u32>,
    /// Clusters no line may start with, not even when a word too long for the line is split: a
    /// footnote or endnote mark and what is glued to it (see `glue_note_marks`), sorted.
    pub(crate) no_line_start: Vec<u32>,
    /// Kashida justification: the clusters after which a kashida stretches the join to the next
    /// letter, one per Arabic word, sorted (see `kashida::kashida_points`). Empty unless the
    /// paragraph is justified with a kashida level.
    pub(crate) kashida_after: Vec<u32>,
    /// Justification between East Asian characters: the clusters whose first character is East
    /// Asian text (see `grid::east_asian`), sorted. Empty unless the paragraph is justified and
    /// not on a character grid.
    pub(crate) east_asian: Vec<u32>,
    /// Bidi embedding level of each byte of the paragraph text (UAX #9, before the per-line
    /// rule L1). Empty when the paragraph is plain left-to-right text.
    pub bidi_levels: Vec<u8>,
    /// Width of the drop cap letter itself (without the gap to the text).
    pub drop_cap_w: f32,
    /// Below compatibility mode 15, the later paragraphs of a paragraph joined at hidden marks
    /// ([`crate::join`]), each drawn with its own borders and shading: empty otherwise.
    pub(crate) box_parts: Vec<BoxPart>,
    /// Laid out as nothing (its text and mark are all hidden or left out, see `collapse`): the
    /// flow places the paragraphs around it as if they touched, its own spacing counting for
    /// nothing and the one after it merging its space before with the one before it.
    pub(crate) gone: bool,
    /// Laid-out equations by object index.
    pub maths: Vec<(usize, Arc<crate::math::MathLayout>)>,
    /// The legacy check boxes among its objects (inline objects' indexes).
    pub check_boxes: Vec<usize>,
    /// DISPLAYBARCODE fields drawn as symbols (inline objects' indexes), each sized as its box.
    pub barcodes: Vec<(usize, Arc<crate::barcode_draw::BarcodeSymbol>)>,
    /// The paragraph offsets (ascending) of the legacy form fields laid out as forms rather than
    /// as their field codes: their clusters are what Form Field Shading draws on grey.
    pub forms: Vec<usize>,
    /// The paragraph offsets (ascending) of the other fields ([`wordcraft_doc::InlineObject::Field`]),
    /// laid out as their results or codes, each with whether layout drew its code on grey (no
    /// highlight or shading of its own). Field shading ([`crate::display::FieldShading`]) draws
    /// their clusters on grey.
    pub fields: Vec<(usize, bool)>,
    /// The note separators among its objects (inline objects' indexes). A line holding one is at
    /// least as tall as the paragraph mark's font, as in Word.
    pub note_seps: Vec<usize>,
    /// Ruby (Phonetic Guide) text over base-text clusters, in cluster order.
    pub rubies: Vec<RubyLayout>,
    /// Display equations (on lines of their own): cluster index and justification.
    pub displays: Vec<(usize, wordcraft_doc::math::MathJc)>,
    /// Positional tabs (laid out as tab clusters): cluster index, alignment, base and leader.
    pub ptabs: Vec<(usize, PTabAlign, PTabBase, TabLeader)>,
    /// The markers that end a field (laid out as zero-width marker clusters): cluster indexes, in order.
    pub field_ends: Vec<usize>,
    /// Inline embedded (OLE) objects, each its `EMBED` field's whole result: cluster indexes, in
    /// order.
    pub ole_objects: Vec<usize>,
    /// ADVANCE fields (laid out as zero-width marker clusters): cluster index and the field's
    /// moves, in cluster order. The line breaker moves the text after each along the line and up
    /// or down ([`crate::fields::AdvanceMove`]); a `\y` move is the page flow's.
    pub advances: Vec<(usize, Vec<crate::fields::AdvanceMove>)>,
    /// Byte ranges of the text laid out as nothing ([`left_out`]): hidden text that is not shown,
    /// tracked deletions in the final text. Resolved as laid out, table formatting included.
    pub left_out: Vec<std::ops::Range<usize>>,
    /// The text drawn by clusters that stand for an object (field results, note numbers,
    /// equations) rather than for the paragraph's own text, by cluster index, sorted, with each of
    /// the cluster's glyphs' byte range in that text (a ligature's glyph spans its letters).
    pub shown: Vec<(usize, String, Vec<std::ops::Range<usize>>)>,
    /// Clusters standing for an object whose glyphs come from more than one face (a field result
    /// mixing Latin and Chinese text, #2491), by cluster index, sorted: each face's style and its
    /// glyphs. A glyph id only means something in its own face, so each run is drawn in its own.
    pub faces: Vec<(usize, Vec<FaceRun>)>,
    /// Shapes drawn around overstruck field text (enclosed characters, `EQ \o`), by cluster index.
    pub enclosures: Vec<(usize, Enclosed)>,
    /// Room after a cluster between Asian text and Latin text or digits ([`auto_space`]), by
    /// cluster index, sorted. It is part of the cluster's advance, but takes no room at a line's end.
    pub auto_space: Vec<(usize, f32)>,
    /// It shows a master document's subdocument anchor ([`wordcraft_doc::SubDocument`]): drawn
    /// like a link, but not text the caret goes into (clicks and Up/Down skip it).
    pub anchor: bool,
}

impl ParaLayout {
    /// The room a horizontal rule at cluster `k` is placed in, from its left edge to the end of
    /// what the line has left. A first-line indent moves that end along (Word, measured with
    /// 50 % and fixed-width rules beside floats on either side and with first-line and hanging
    /// indents: 36 pt of first-line indent ends the room 36 pt past the right margin).
    pub(crate) fn rule_room(&self, line: &Line, k: usize) -> f32 {
        let adv = self.clusters.get(k).map_or(0.0, |c| c.adv);
        if line.rtl {
            return adv;
        }
        let first = if line.c0 == 0 { self.rp.indent_first } else { 0.0 };
        (line.right + first - line.cl_left(k).unwrap_or(0.0)).max(0.0)
    }

    /// Estimate directly owned layout buffers, excluding shared fonts, formatting and maths.
    /// Cache retention uses capacities, since shortening a vector does not free its allocation.
    pub(crate) fn owned_buffer_bytes(&self) -> usize {
        fn bytes<T>(v: &Vec<T>) -> usize {
            v.capacity().saturating_mul(std::mem::size_of::<T>())
        }
        let mut total = [
            bytes(&self.styles),
            bytes(&self.glyphs),
            bytes(&self.clusters),
            bytes(&self.lines),
            bytes(&self.joined_cluster_starts),
            bytes(&self.notes),
            bytes(&self.issues),
            bytes(&self.hyph_after),
            bytes(&self.bidi_levels),
            bytes(&self.maths),
            bytes(&self.barcodes),
            bytes(&self.rubies),
            bytes(&self.displays),
            bytes(&self.ptabs),
            bytes(&self.left_out),
            bytes(&self.shown),
            bytes(&self.enclosures),
            bytes(&self.auto_space),
        ]
        .into_iter()
        .fold(0usize, usize::saturating_add);
        for line in &self.lines {
            total = total.saturating_add(bytes(&line.xs)).saturating_add(bytes(&line.vis)).saturating_add(bytes(&line.leaders));
        }
        for (_, text, ranges) in &self.shown {
            total = total.saturating_add(text.capacity()).saturating_add(bytes(ranges));
        }
        for ruby in &self.rubies {
            total = total.saturating_add(bytes(&ruby.glyphs)).saturating_add(ruby.text.capacity()).saturating_add(bytes(&ruby.ranges));
        }
        if let Some(label) = &self.label {
            total = total.saturating_add(label.text.capacity()).saturating_add(bytes(&label.glyphs)).saturating_add(bytes(&label.runs));
            for run in &label.runs {
                total = total.saturating_add(run.text.capacity());
            }
        }
        total
    }

    /// Returns whether `off` is a legal caret and edit boundary, that is, not the interior start of a
    /// joined grapheme cluster.
    fn is_edit_boundary(&self, off: usize) -> bool {
        self.joined_cluster_starts.binary_search(&off).is_err()
    }

    /// At a legal group start, include every following drawing segment of that grapheme.
    /// Interior segments keep their own advance; they are never independent wrap candidates.
    fn atomic_advance(&self, k: usize) -> f32 {
        let Some(c) = self.clusters.get(k) else { return 0.0 };
        let mut advance = c.adv;
        if self.joined_cluster_starts.is_empty() || !self.is_edit_boundary(c.start) {
            return advance;
        }
        for next in self.clusters.get(k + 1..).into_iter().flatten() {
            if self.is_edit_boundary(next.start) {
                break;
            }
            advance += next.adv;
        }
        advance
    }

    /// Size of the paragraph's mark (¶), points: its first run's size, as the mark is drawn.
    pub fn mark_size(&self) -> f32 {
        self.styles.first().map(|s| s.size).unwrap_or(11.0)
    }
    /// How much room the drawn ¶ takes after the text, points: the 1 pt gap before it and the
    /// glyph, at least [`PARA_MARK_WIDTH`]. A selection running past the paragraph's end
    /// highlights this much, so the highlight covers the whole mark, as in Word.
    pub fn mark_width(&self) -> f32 {
        (1.0 + self.mark_size() * 0.6).max(PARA_MARK_WIDTH)
    }

    /// The automatic space in cluster `k`'s advance ([`auto_space`]), 0 without one.
    pub(crate) fn auto_space_after(&self, k: usize) -> f32 {
        self.auto_space.binary_search_by_key(&k, |a| a.0).ok().and_then(|i| self.auto_space.get(i)).map_or(0.0, |a| a.1)
    }
    /// The line the list label is drawn on: the first, unless the paragraph opens with a page or
    /// column break, when Word draws it with the text on the next page or in the next column
    /// (#7057).
    pub fn label_line(&self) -> usize {
        let opens_with_break = self.lines.len() > 1
            && self.lines.first().is_some_and(|l| {
                matches!(l.end, LineEnd::PageBreak | LineEnd::ColumnBreak)
                    && self
                        .clusters
                        .get(l.c0..l.c1)
                        .is_some_and(|cs| cs.iter().all(|c| matches!(c.kind, ClKind::PageBreak | ClKind::ColumnBreak | ClKind::Marker)))
            });
        usize::from(opens_with_break)
    }
    /// x of byte offset `off` within line `li` (clamped to the line).
    pub fn x_of(&self, li: usize, off: usize) -> Option<f32> {
        let l = self.lines.get(li)?;
        let off = if self.is_edit_boundary(off) {
            off
        } else {
            // Explicit offsets at a font boundary inside a grapheme use its leading edge too.
            let k = self.clusters.partition_point(|c| c.start < off);
            self.clusters.get(..k).into_iter().flatten().rev().find(|c| self.is_edit_boundary(c.start)).map_or(0, |c| c.start)
        };
        let mut from = l.c0;
        self.x_from(l, off, &mut from)
    }
    /// [`Self::x_of`] on line `l`, looking for the cluster at `off` from cluster `*from` on (the
    /// clusters before it must all end at or before `off`: so they do when `from` was left there
    /// by an offset no greater), and leaving `from` at the cluster found. Walks a line's carets
    /// in order in one pass over its clusters.
    fn x_from(&self, l: &Line, off: usize, from: &mut usize) -> Option<f32> {
        if !l.vis.is_empty() {
            return self.x_of_bidi(l, off, from);
        }
        for k in *from..l.c1 {
            crate::work::steps(1);
            let c = self.clusters.get(k)?;
            if off <= c.start || off < c.end {
                *from = k;
                return l.xs.get(k - l.c0).copied();
            }
        }
        *from = l.c1;
        l.xs.last().copied()
    }
    /// Each caret offset on line `li` ([`Self::line_offsets`]) with its x ([`Self::x_of`]).
    pub fn line_carets(&self, li: usize) -> Vec<(usize, Option<f32>)> {
        let Some(l) = self.lines.get(li) else { return Vec::new() };
        let (mut from, mut last) = (l.c0, 0);
        self.line_offsets(li)
            .into_iter()
            .map(|off| {
                if off < last {
                    from = l.c0;
                }
                last = off;
                (off, self.x_from(l, off, &mut from))
            })
            .collect()
    }
    /// The farthest right a caret goes on left-to-right line `li`: spaces at the end of a line
    /// hang past its right edge, but the caret after them stays at the edge, as in Word (#2146);
    /// text that overflows the line still carries it. Markers and breaks after the spaces hang
    /// with them, as where the line's content ends (#6434). `None` on bidirectional lines.
    pub fn caret_limit(&self, li: usize) -> Option<f32> {
        let l = self.lines.get(li)?;
        if !l.vis.is_empty() {
            return None;
        }
        let hangs = |c: &Cluster| matches!(c.kind, ClKind::Space | ClKind::Marker | ClKind::LineBreak | ClKind::PageBreak | ClKind::ColumnBreak);
        let ink = (l.c0..l.c1).rev().find(|&k| self.clusters.get(k).is_some_and(|c| !hangs(c)));
        let end = match ink {
            Some(k) => l.xs.get(k + 1 - l.c0).copied(),
            None => l.xs.first().copied(),
        };
        Some(end.unwrap_or(l.left).max(l.right))
    }
    /// The line holding offset `off` (a position at a wrap point belongs to the next line).
    pub fn line_of(&self, off: usize) -> usize {
        for (i, l) in self.lines.iter().enumerate() {
            let next_start = self.lines.get(i + 1).map(|n| n.start);
            match next_start {
                Some(ns) if off < ns => return i,
                // A field result wrapped over several lines: each line of it starts at the field,
                // and the caret before the field is on the first, which runs on past it.
                Some(ns) if off == ns && l.stop > ns => return i,
                Some(_) => {}
                None => return i,
            }
            if matches!(l.end, LineEnd::LineBreak | LineEnd::PageBreak | LineEnd::ColumnBreak) && off < l.stop {
                return i;
            }
        }
        self.lines.len().saturating_sub(1)
    }
    /// The wrapped line that ends at `off`, when `off` also starts the line after it: the end
    /// of the previous line, a caret stop of its own (Word: Left from the next line's start
    /// first shows the caret after the last character). `None` at a paragraph or hard break.
    pub fn wrap_end_line(&self, off: usize) -> Option<usize> {
        let next = self.line_of(off);
        let prev = next.checked_sub(1)?;
        let l = self.lines.get(prev)?;
        (l.end == LineEnd::Wrap && l.stop == off).then_some(prev)
    }
    /// Caret x on a bidirectional line: the leading edge of the cluster after `off` (the right
    /// edge of right-to-left text), except where `off` leaves an embedded run (the cluster before
    /// it has the higher level), which keeps the caret at that run's trailing edge, so each
    /// visual boundary of the common mixed cases has its own offset.
    fn x_of_bidi(&self, l: &Line, off: usize, from: &mut usize) -> Option<f32> {
        let k = (*from..l.c1).find(|&k| {
            crate::work::steps(1);
            self.clusters.get(k).is_some_and(|c| off < c.end || off <= c.start)
        });
        *from = k.unwrap_or(l.c1);
        let Some(k) = k else { return Some(l.end_x()) };
        let c = self.clusters.get(k)?;
        let here = l.vis.get(k - l.c0)?;
        if off > c.start || k == l.c0 {
            return Some(here.leading());
        }
        let prev = l.vis.get(k - 1 - l.c0)?;
        Some(if prev.level > here.level { prev.trailing() } else { here.leading() })
    }

    /// Visual extents, left to right, of the text between byte offsets `from..to` on line `li`
    /// (one span unless bidirectional text splits the range).
    pub fn x_spans(&self, li: usize, from: usize, to: usize) -> Vec<(f32, f32)> {
        let Some(l) = self.lines.get(li) else { return Vec::new() };
        if l.vis.is_empty() {
            return match (self.x_of(li, from), self.x_of(li, to)) {
                (Some(a), Some(b)) => vec![(a, b)],
                _ => Vec::new(),
            };
        }
        let ks: Vec<usize> = (l.c0..l.c1).filter(|&k| self.clusters.get(k).is_some_and(|c| c.start < to && c.end > from)).collect();
        match (ks.first(), ks.last()) {
            (Some(&a), Some(&b)) => l.spans(a, b + 1),
            _ => Vec::new(),
        }
    }

    /// Caret offsets a click or arrow key can reach on line `li`: whole-grapheme starts and the
    /// line end, except after a line-ending break or past a wrapped line's trailing space.
    pub fn line_offsets(&self, li: usize) -> Vec<usize> {
        let Some(l) = self.lines.get(li) else { return Vec::new() };
        let mut v: Vec<usize> =
            (l.c0..l.c1).filter_map(|k| self.clusters.get(k).filter(|c| self.is_edit_boundary(c.start)).map(|c| c.start)).collect();
        let last_break =
            l.c1 > l.c0 && self.clusters.get(l.c1 - 1).is_some_and(|c| matches!(c.kind, ClKind::LineBreak | ClKind::PageBreak | ClKind::ColumnBreak));
        let wrapped = l.c1 > l.c0 && l.end == LineEnd::Wrap && self.lines.get(li + 1).is_some();
        if !last_break && !wrapped || l.c1 == l.c0 {
            v.push(l.stop);
        }
        v
    }

    /// Byte offset closest to x on line `li`.
    pub fn off_at_x(&self, li: usize, x: f32) -> usize {
        let Some(l) = self.lines.get(li) else { return self.text_len };
        if !l.vis.is_empty() {
            let mut best = (l.start, f32::MAX);
            for (off, cx) in self.line_carets(li) {
                let d = cx.map_or(f32::MAX, |cx| (cx - x).abs());
                if d < best.1 {
                    best = (off, d);
                }
            }
            return best.0;
        }
        let mut best = l.start;
        let mut bestd = f32::MAX;
        for k in l.c0..=l.c1 {
            let Some(cx) = l.xs.get(k - l.c0) else { break };
            let off = if k < l.c1 { self.clusters.get(k).map(|c| c.start).unwrap_or(l.stop) } else { l.stop };
            if !self.is_edit_boundary(off) {
                continue;
            }
            // Don't place the caret after a line-ending break on its own line. A wrapped line's
            // end is a stop: the caret shows there (after its last character) and at the start
            // of the next line, the same offset with the other affinity.
            if k == l.c1 && k > l.c0 {
                let lastc = self.clusters.get(k - 1);
                if lastc.is_some_and(|c| matches!(c.kind, ClKind::LineBreak | ClKind::PageBreak | ClKind::ColumnBreak)) {
                    continue;
                }
            }
            let d = (cx - x).abs();
            if d < bestd {
                bestd = d;
                best = off;
            }
        }
        best
    }
    /// The caret's ascent/descent on a line: the text's own, without line-spacing leading, kept inside the line box.
    pub fn caret_metrics(&self, li: usize) -> (f32, f32) {
        let Some(l) = self.lines.get(li) else { return (10.0, 3.0) };
        (l.text_asc.min(l.baseline - l.top), l.text_desc.min(l.top + l.height - l.baseline))
    }
}

#[cfg(test)]
mod label_spacing_tests {
    use super::*;

    const ROBOTO_METRICS: (f32, f32) = (11.1328125, 2.9296875);

    // Inject measured metric pairs after shaping so these regressions do not depend on
    // the fonts installed on the test host. Word for Mac 16.113.3, original Roboto probes.
    fn measured_label_lines(spacing: LineSpacing, label_metrics: (f32, f32), label_ascent: f32, wrap: bool, text_metrics: (f32, f32)) -> Vec<Line> {
        let doc = Document::new();
        let fields = FieldCtx::default();
        let font_substitutes = crate::FontSubstitutes::default();
        let level = Level { chr: CharProps { size: Some(24.0), ..Default::default() }, suffix: LevelSuffix::Nothing, ..Default::default() };
        let env = ParaEnv {
            doc: &doc,
            fields: &fields,
            width: 100.0,
            label: Some(("•".into(), level.clone())),
            show_hidden: false,
            show_optional_hyphens: false,
            hide_deleted: Default::default(),
            table: None,
            proofing: None,
            typing_word: None,
            field_codes: false,
            grid: Grid::default(),
            exclusions: &[],
            space_before: 0.0,
            eq_number: 0,
            numeral: crate::NumeralMode::default(),
            read_line_spacing: None,
            text_spacing: false,
            fitted: &[],
            draft_font: None,
            font_substitutes: &font_substitutes,
            fit_cell: false,
        };
        let mut p = Paragraph::with_text(if wrap { "Alpha probe synthetic business text repeated" } else { "Alpha probe" }, Default::default());
        p.props.line_spacing = Some(spacing);
        let mut pl = layout_para(&p, &env);
        let label = pl.label.as_mut().unwrap();
        label.ascent = label_ascent;
        let label_style = label.style;
        for (i, st) in pl.styles.iter_mut().enumerate() {
            (st.ascent, st.descent) = if i == label_style as usize { label_metrics } else { text_metrics };
        }
        let mark_style = pl.clusters[0].style;
        break_lines(&mut pl, &p.text, &env, mark_style, Some(&level), false);
        pl.lines
    }

    #[test]
    fn fallback_label_ascent() {
        crate::test_fonts();
        let body = (1921.0 / 2048.0 * 11.0, 434.0 / 2048.0 * 11.0);
        let low = measured_label_lines(LineSpacing::Multiple(1.15), (9.802246, 2.379395), 9.802246, false, body);
        let tall = measured_label_lines(LineSpacing::Multiple(1.15), (11.0, 3.586), 11.0, false, body);
        assert!((low[0].height - 14.546265).abs() < 0.001);
        assert!((tall[0].height - low[0].height - 0.682129).abs() < 0.001);
    }

    #[test]
    fn large_label_overflow_is_not_multiplied() {
        crate::test_fonts();
        for (multiple, expected) in [(1.0, 25.20), (1.25, 28.80), (2.0, 39.36)] {
            let lines = measured_label_lines(LineSpacing::Multiple(multiple), (22.265625, 5.859375), 22.265625, false, ROBOTO_METRICS);
            assert!((lines[0].height - expected).abs() <= 0.25, "{multiple}: {} vs {expected}", lines[0].height);
            if multiple == 1.0 {
                assert!((lines[0].height - lines[0].baseline - 2.9296875).abs() < 0.001, "label descent must not move the text baseline");
            }
        }
    }

    #[test]
    fn small_label_descent_does_not_inflate_text_spacing() {
        crate::test_fonts();
        let lines = measured_label_lines(LineSpacing::Multiple(1.25), (8.499023, 3.5009766), 9.0, false, ROBOTO_METRICS);
        assert!((lines[0].height - 17.52).abs() <= 0.25, "{}", lines[0].height);
    }

    #[test]
    fn label_leading_and_earlier_font_ascent_are_retained() {
        crate::test_fonts();
        // Apple Symbols 24 pt: full leading gives an 18 pt label ascent. The text
        // pitch is still Roboto 12 pt. A shorter final fallback run must not hide it.
        for metrics in [(16.998047, 7.001953), (8.0, 3.0)] {
            let lines = measured_label_lines(LineSpacing::Multiple(1.25), metrics, 18.0, false, ROBOTO_METRICS);
            assert!((lines[0].height - 24.48).abs() <= 0.25, "{}", lines[0].height);
        }
    }

    #[test]
    fn minimum_spacing_keeps_text_descent_and_label_leading() {
        crate::test_fonts();
        for (metrics, ascent, expected) in
            [((22.265625, 5.859375), 22.265625, 25.20), ((8.499023, 3.5009766), 9.0, 13.92), ((16.998047, 7.001953), 18.0, 20.88)]
        {
            let lines = measured_label_lines(LineSpacing::AtLeast(12.0), metrics, ascent, false, ROBOTO_METRICS);
            assert!((lines[0].height - expected).abs() <= 0.25, "{}", lines[0].height);
        }
    }

    #[test]
    fn labels_keep_fixed_and_minimum_spacing_rules() {
        crate::test_fonts();
        for (spacing, expected) in [(LineSpacing::Exactly(24.0), 24.0), (LineSpacing::AtLeast(30.0), 30.0)] {
            let lines = measured_label_lines(spacing, (22.265625, 5.859375), 22.265625, false, ROBOTO_METRICS);
            assert!((lines[0].height - expected).abs() < 0.001);
        }
    }

    #[test]
    fn label_overflow_only_affects_the_first_wrapped_line() {
        crate::test_fonts();
        let lines = measured_label_lines(LineSpacing::Multiple(1.25), (22.265625, 5.859375), 22.265625, true, ROBOTO_METRICS);
        assert!(lines.len() > 1);
        assert!((lines[0].height - 28.80).abs() <= 0.25);
        for line in &lines[1..] {
            assert!((line.height - 17.52).abs() <= 0.25, "{}", line.height);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The ASCII shortcuts give the bidi class's answer for every character.
    #[test]
    fn strong_and_mark_shortcuts_match_the_bidi_class() {
        use unicode_bidi::BidiClass::{AL, BN, L, NSM, R};
        for c in (0..=0x10ffff).filter_map(char::from_u32) {
            let class = unicode_bidi::bidi_class(c);
            let strong = match class {
                R | AL => Some(true),
                L => Some(false),
                _ => None,
            };
            assert_eq!(bidi::strong_rtl(c), strong, "{:04x}", c as u32);
            assert_eq!(chars::is_mark(c), matches!(class, NSM | BN) && !c.is_control(), "{:04x}", c as u32);
        }
    }

    #[test]
    fn symbols_ignore_roman_hint() {
        crate::test_fonts();
        let mut d = Document::new();
        d.settings.roman_fonts = vec!["Symbol (PCL6)".into(), "Wingdings".into(), "No Such Roman Font".into()];
        for family in ["Symbol (PCL6)", "Wingdings"] {
            assert_eq!(lookup_family(&d, &crate::FontSubstitutes::default(), family), family);
        }
        assert_eq!(lookup_family(&d, &crate::FontSubstitutes::default(), "No Such Roman Font"), MISSING_ROMAN_FONT);
    }

    #[test]
    fn roman_fonts_with_named_substitutes_keep_their_name() {
        crate::test_fonts();
        let mut d = Document::new();
        d.settings.roman_fonts = vec!["CG Times".into(), "Zzyzx Roman".into()];
        assert_eq!(lookup_family(&d, &crate::FontSubstitutes::default(), "CG Times"), "CG Times");
        assert_eq!(lookup_family(&d, &crate::FontSubstitutes::default(), "Zzyzx Roman"), MISSING_ROMAN_FONT);
    }

    #[test]
    fn a_missing_font_with_measured_metrics_ignores_its_font_table_alternate() {
        use crate::{LayoutCache, LayoutOptions, Placed, layout};
        use std::sync::Arc;
        use wordcraft_doc::{Path, StoryRef};
        crate::test_fonts();
        // Word's PDFs of documents whose font table gives Univers the alternate Arial still draw and
        // measure the text as Univers (12 pt lines 14.88 pt apart): the alternate doesn't apply to a
        // missing font whose Word metrics are known. Geneva, which has none, still takes Arial.
        let text = "Lanterns swing over the harbour while the night watch counts the boats coming in, \
                    one after another, until the tide turns and the quay is quiet again.";
        let lines_of = |font: &str, alt: Option<&str>| {
            let mut d = Document::from_text(text);
            Arc::make_mut(&mut d.styles).default_chr.size = Some(12.0);
            if let Some(alt) = alt {
                d.settings.font_alt_names = vec![(font.into(), alt.into())];
            }
            let p = d.para_mut(StoryRef::Body, &Path::top(0)).unwrap();
            p.props.line_spacing = Some(LineSpacing::Multiple(1.0));
            p.runs[0].props.font = Some(font.into());
            let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
            let Some(Placed::Lines { para, .. }) = l.pages[0].items.iter().find(|i| matches!(i, Placed::Lines { .. })) else { panic!("no text") };
            let face = para.styles[para.clusters.first().expect("a cluster").style as usize].face;
            let lines: Vec<_> = para.lines.iter().map(|l| (l.height, l.start, l.stop, l.xs.clone())).collect();
            (face, lines)
        };
        let univers = lines_of("Univers", None);
        assert!(univers.1.len() > 1, "the paragraph wraps");
        assert!((univers.1[0].0 - 14.88).abs() < 0.01, "Univers' measured line: {}", univers.1[0].0);
        assert_eq!(lines_of("Univers", Some("Arial")), univers);
        assert_eq!(lookup_family(&Document::new(), &crate::FontSubstitutes::default(), "Univers"), "Univers");
        // Control: Geneva has no measured metrics, so its alternate draws it.
        let arial = lines_of("Arial", None);
        assert_eq!(lines_of("Geneva", Some("Arial")), arial);
        assert_ne!(arial.1, univers.1);
    }

    #[test]
    fn a_missing_font_not_classed_roman_is_looked_up_as_calibri() {
        // Measured in Word for Windows 16.0.20625: a run font that isn't installed and has no
        // alternate it can draw is drawn in Calibri whether the font table classes it as swiss,
        // modern, auto, decorative or script. The generic sans substitutes don't start with
        // Calibri (Carlito first, then Arial), so on Windows such a run came out in Arial.
        crate::test_fonts();
        let subs = crate::FontSubstitutes::default();
        let mut d = Document::new();
        d.settings.listed_fonts = Some(["No Such Swiss Font", "No Such Modern Font", "No Such Brand Font"].map(String::from).to_vec());
        assert_eq!(lookup_family(&d, &subs, "No Such Swiss Font"), MISSING_SANS_FONT);
        d.settings.modern_fonts = vec!["No Such Modern Font".into()];
        assert_eq!(lookup_family(&d, &subs, "No Such Modern Font"), MISSING_SANS_FONT);
        // An alternate that can't be drawn leaves a font that isn't roman in Calibri too.
        d.settings.font_alt_names = vec![("No Such Brand Font".into(), "No Such Alternate".into())];
        assert_eq!(lookup_family(&d, &subs, "No Such Brand Font"), MISSING_SANS_FONT);
        // The other rules still come first, and these fonts keep their name.
        d.settings.font_alt_names.push(("No Such Mono Brand".into(), "Courier New".into()));
        assert_eq!(lookup_family(&d, &subs, "No Such Mono Brand"), "Courier New");
        d.settings.roman_fonts = vec!["No Such Roman Font".into()];
        assert_eq!(lookup_family(&d, &subs, "No Such Roman Font"), MISSING_ROMAN_FONT);
        let installed = wordcraft_fonts::FALLBACK_FAMILY;
        assert_eq!(lookup_family(&d, &subs, installed), installed);
        // Fonts with Word's own measured metrics keep them, Arial Black too.
        for kept in ["Wingdings", "Angsana New", "Times New Roman", "Liberation Sans;Arial", "Univers", "Arial Black"] {
            assert_eq!(lookup_family(&d, &subs, kept), kept, "{kept}");
        }
    }

    #[test]
    fn a_missing_listed_font_is_calibri_whatever_its_name() {
        // Measured in Microsoft 365 Word for Windows (2026-12): a missing run font the font table
        // lists without the roman class and with no alternate is drawn in Calibri even when its
        // name says Serif, Mono or Code (w:family auto or swiss, w:pitch variable or fixed). Word
        // doesn't guess a serif or monospace substitute from the name.
        crate::test_fonts();
        let subs = crate::FontSubstitutes::default();
        let mut d = Document::new();
        d.settings.listed_fonts = Some(["Zqxw Serif", "Zqxw Mono", "Zqxw Code", "Zqxw Plain"].map(String::from).to_vec());
        for font in ["Zqxw Serif", "Zqxw Mono", "Zqxw Code", "Zqxw Plain"] {
            assert_eq!(lookup_family(&d, &subs, font), MISSING_SANS_FONT, "{font}");
        }
        // The roman class still makes it Cambria, whatever the name.
        d.settings.roman_fonts = vec!["Zqxw Mono".into()];
        assert_eq!(lookup_family(&d, &subs, "Zqxw Mono"), MISSING_ROMAN_FONT);
        // Without a Word font table the name still picks the substitute (rule 6).
        let mut plain = Document::new();
        plain.settings.listed_fonts = None;
        assert_eq!(lookup_family(&plain, &subs, "Zqxw Serif"), "Zqxw Serif");
    }

    #[test]
    fn a_missing_font_the_font_table_does_not_list_is_looked_up_as_cambria() {
        // Measured in Word for Windows 16.0 (#7064 row F): a missing run font the font table
        // doesn't list is drawn in Cambria; one it lists without the roman class in Calibri.
        crate::test_fonts();
        let subs = crate::FontSubstitutes::default();
        let mut d = Document::new();
        d.settings.listed_fonts = Some(vec!["Calibri".into(), "Zzyzx Sans".into()]);
        assert_eq!(lookup_family(&d, &subs, "Zzyzx Sans"), MISSING_SANS_FONT);
        d.settings.listed_fonts = Some(vec!["Calibri".into()]);
        assert_eq!(lookup_family(&d, &subs, "Zzyzx Sans"), MISSING_ROMAN_FONT);
        // A core font's name still comes first.
        assert_eq!(lookup_family(&d, &subs, "Times Zzyzx"), "Times New Roman");
    }

    #[test]
    fn without_a_font_table_a_missing_font_keeps_its_name() {
        // ODT, HTML and Markdown have no Word font table: a missing font keeps its name, so its
        // metric twin or serif, mono or sans substitute draws it, not Calibri.
        crate::test_fonts();
        let subs = crate::FontSubstitutes::default();
        let d = Document::new();
        assert!(d.settings.listed_fonts.is_none());
        for font in ["Liberation Serif", "Georgia", "Liberation Mono", "Zzyzx Sans"] {
            assert_eq!(lookup_family(&d, &subs, font), font, "{font}");
        }
        assert_eq!(lookup_family(&d, &subs, "Times Zzyzx"), "Times New Roman");
    }

    #[test]
    fn a_missing_font_named_after_a_core_font_is_drawn_in_that_font() {
        // Measured in Word for Windows 16.0.20625: a missing font whose name starts with Arial or
        // Helv is drawn in Arial, with Times in Times New Roman, with Courier in Courier New, with
        // Segoe UI in Segoe UI, whatever its family class; its font table alternate still comes
        // first. Other names (Verdana MT, Georgia Foo, Foo Arial) are drawn in Calibri.
        crate::test_fonts();
        let subs = crate::FontSubstitutes::default();
        let mut d = Document::new();
        d.settings.roman_fonts = vec!["Arial Foo".into(), "Times MT Missing".into()];
        d.settings.modern_fonts = vec!["Helvetica Foo".into()];
        d.settings.listed_fonts = Some(["Verdana MT", "Georgia Foo", "Foo Arial"].map(String::from).to_vec());
        for (font, drawn) in [
            ("Arial MT", "Arial"),
            ("ArialFoo", "Arial"),
            ("Arial Foo", "Arial"),
            ("Helvetica Foo", "Arial"),
            ("Helv Foo", "Arial"),
            ("Times MT Missing", "Times New Roman"),
            ("Times New Roman Foo", "Times New Roman"),
            ("Courier Foo", "Courier New"),
            ("Segoe UI Foo", "Segoe UI"),
            ("Verdana MT", MISSING_SANS_FONT),
            ("Georgia Foo", MISSING_SANS_FONT),
            ("Foo Arial", MISSING_SANS_FONT),
        ] {
            assert_eq!(lookup_family(&d, &subs, font), drawn, "{font}");
        }
        d.settings.font_alt_names = vec![("Arial Foo".into(), "Courier New".into())];
        assert_eq!(lookup_family(&d, &subs, "Arial Foo"), "Courier New");
    }

    #[test]
    fn a_missing_east_asian_or_complex_script_font_keeps_its_name() {
        // Calibri has no CJK, Arabic or Hebrew: a missing East Asian or complex-script font with no
        // alternate keeps its name, so the script's own fallback draws it (Word: MS Mincho for
        // Chinese text in a missing `w:eastAsia` font).
        crate::test_fonts();
        let subs = crate::FontSubstitutes::default();
        let mut d = Document::new();
        assert_eq!(lookup_script_family(&d, &subs, "No Such East Asian Font"), "No Such East Asian Font");
        // Its alternate and the roman rule still apply.
        d.settings.font_alt_names = vec![("No Such East Asian Font".into(), "Courier New".into())];
        assert_eq!(lookup_script_family(&d, &subs, "No Such East Asian Font"), "Courier New");
        d.settings.roman_fonts = vec!["No Such Arabic Font".into()];
        assert_eq!(lookup_script_family(&d, &subs, "No Such Arabic Font"), MISSING_ROMAN_FONT);
    }
}
