use super::cache::{Key, LayoutCache, Totals, has_page_fields, has_total_fields, hash_of};
use super::floats::{EarlyFloats, WrapArea};
use super::headers::HfLinks;
use super::page::even_gutter_sect;
use super::placed::Placed;
use super::{
    Anchor, Arc, Block, CharProps, Counters, DocLayout, Document, FieldCtx, Float, HashMap, HashSet, HideDeleted, InlineObject, LayoutOptions, Level,
    ParaLayout, Paragraph, Rect, SectionProps, StoryRef, ViewMode, Wrap, contour, math, para, styleref, textbox,
};

/// The character style Word formats line numbers with: `w:styleId="LineNumber"` in English
/// Word; other languages localise the id (German `Zeilennummer`) but keep the built-in name.
const LINE_NUMBER_STYLE: &str = "LineNumber";
const LINE_NUMBER_STYLE_NAME: &str = "line number";

/// A layout pass: finished, or to be done again with the page totals it found, or with the
/// floats placed above their anchors it found ([`EarlyFloats`]).
pub(crate) enum Pass {
    Done(DocLayout),
    Again(Totals),
    Rewrap(EarlyFloats),
}

/// Walk state while paginating.
pub(crate) struct Ctx<'a> {
    pub(crate) doc: &'a Document,
    pub(crate) numbering: wordcraft_doc::numbering::NumberingIndex<'a>,
    pub(crate) styles: wordcraft_doc::resolve::StyleResolver<'a>,
    /// Which paragraph style owns each list level (style-numbered paragraphs of other styles
    /// show no number).
    pub(crate) owners: wordcraft_doc::numbering::ListOwners,
    pub(crate) cache: &'a mut LayoutCache,
    pub(crate) opts: &'a LayoutOptions,
    pub(crate) counters: Counters,
    /// The list counters each header, footer, text box and note part starts from
    /// ([`crate::list_stories::part_starts`]).
    pub(crate) part_starts: Arc<HashMap<u32, Counters>>,
    pub(crate) fields: FieldCtx,
    pub(crate) notes_hash: u64,
    pub(crate) numbers: HashMap<u32, Arc<ParaLayout>>,
    /// Automatic equation numbers so far.
    pub(crate) eq_count: u32,
    /// Bounds laying out text boxes inside text boxes, for the whole layout.
    pub(crate) boxes: wordcraft_doc::BoxBudget,
    /// Linked text boxes (Create Link).
    pub(crate) chains: textbox::Chains,
    /// The current section's document grid (body text only: none for headers and footers).
    pub(crate) grid: para::Grid,
    /// The text laid out now is a table cell's own text, which leaves out the grid's line pitch
    /// unless `adjustLineHeightInTable` is set (ECMA-376 §17.15.3.1). Cleared for a text box or note
    /// inside a cell, which is a story of its own.
    pub(crate) cell_grid_off: bool,
    /// Whether tracked deletions are left out in the story being laid out
    /// ([`LayoutOptions::hides_deleted`]): the body's, or the story of the [`layout_box`] at work.
    pub(crate) hide_deleted: HideDeleted,
    /// The turned table cell whose text the next [`crate::layout_box`] lays out, if any: where
    /// its floating objects keep text clear in the turned text's frame.
    pub(crate) turned_cell: Option<crate::table::TurnedCell>,
    /// How many turned table cells' text is being laid out around the current point (cells
    /// nested in turned cells).
    pub(crate) turned_depth: u32,
    /// Whether body text (or its notes) laid out so far shows a page total (`NUMPAGES`,
    /// `SECTIONPAGES`), which is only known once the whole body is paginated.
    pub(crate) uses_totals: bool,
    /// Whether to note `uses_totals` now (off while laying out headers and footers).
    pub(crate) track_totals: bool,
    /// The width a top-level table's percentage width is a share of, when it isn't the box's:
    /// an inherited header or footer's tables follow the section that defines it.
    pub(crate) pct_base: Option<f32>,
    /// Empty body paragraphs with hidden marks or continuous section breaks, in order:
    /// they take no room (see [`place_para`]).
    pub(crate) quiet_marks: Vec<usize>,
    /// Empty paragraphs closing a continuous section right after another section's mark, in
    /// order: each takes its line while it fits, then stays at the page's bottom (#3907).
    pub(crate) stacked_marks: Vec<usize>,
    /// Whether even pages are mirrored (mirrored margins, on pages): see [`mirror_even_pages`].
    pub(crate) mirror: bool,
    /// Whether even pages have their gutter on the right (Different odd and even pages without
    /// mirrored margins, on pages): see [`mirror_even_pages`] and
    /// [`even_gutter_sect`].
    pub(crate) even_gutter: bool,
    /// Cache-key hashes of the table-style text formatting cells were laid out with
    /// ([`Ctx::table_key`]).
    pub(crate) table_keys: Vec<(para::CellText, u64)>,
    /// Body blocks collapsed headings hide ([`outline::folded`]; empty when none are hidden).
    pub(crate) folded: Vec<bool>,
    /// The last body paragraph placed in a text frame and where its run of paragraphs with the
    /// same frame starts (see `flow::place_framed_para`), so the next one finds the run's start
    /// without scanning back.
    pub(crate) frame_run: Option<(usize, usize)>,
    /// While a header or footer with tables is laid out: its page, for floats in its cells placed
    /// on the page (see [`with_pin`]).
    pub(crate) pin: Option<Pin>,
    pub(crate) footer_wraps: HashMap<(usize, u32, bool), Vec<WrapArea>>,
    /// A page's header table areas and text frame wrap areas, in page coordinates
    /// ([`header_table_areas`](super::headers::header_table_areas)).
    pub(crate) header_tables: HashMap<(usize, u32, bool), (Vec<Rect>, Vec<WrapArea>)>,
    /// Heights of text boxes that resize to fit their text, by story, width and page fields,
    /// worked out once per matching layout context ([`textbox::fitted_height`]).
    pub(crate) fitted: HashMap<(u32, u32, (u32, u32, u32, u32, u64, wordcraft_doc::section::NumFormat, String)), Option<f32>>,
    /// Each body float's latest placement: on which page and with what wrap area, when it is
    /// above its anchor with text before it ([`EarlyFloats`]); tables use `usize::MAX` as the
    /// object index, since their block cannot also be a paragraph holding drawing objects.
    pub(crate) floats_above: HashMap<(usize, usize), Option<(usize, WrapArea)>>,
    /// The document's sections with their headers and footers linked ([`HfLinks`]).
    pub(crate) hf: Arc<HfLinks<'a>>,
    /// Pictures' transparency, decoded for Tight and Through wrapping ([`Ctx::wrap_outline`]).
    pub(crate) alphas: contour::Alphas,
    /// Items re-placed as repeated table header rows so far, in the whole layout (see
    /// [`MAX_HEADER_ITEMS`]).
    pub(crate) header_repeats: usize,
    /// How the rows of tables inside cells open at the top of a page ([`crate::table::RowTop`]),
    /// for the split of the rows around them.
    pub(crate) row_tops: crate::table::RowTops,
    /// The keep-with-next chain last looked at: its first and latest body paragraphs, the empty
    /// column it was measured against, and whether it is too long for it ([`Flow::keep_together`]).
    pub(crate) keep_chain: Option<(usize, usize, f32, bool)>,
    /// Each footnote's previous and next footnote in document order, built from `fields.notes`
    /// when a footnote is first laid out ([`crate::notes::footnote_box`]).
    pub(crate) footnote_seq: Option<Arc<HashMap<u32, (Option<u32>, Option<u32>)>>>,
    /// While a table standing in a text frame is laid out ([`crate::table::text_frame`]): its cells'
    /// paragraphs carry the frame, which places the table, not each paragraph.
    pub(crate) in_framed_table: bool,
    /// While a table cell set to Fit text lays out its own paragraphs ([`para::ParaEnv::fit_cell`]).
    pub(crate) fit_cell: bool,
}

struct ParaEnvInput<'a> {
    width: f32,
    label: Option<(String, Level)>,
    table: Option<&'a para::CellText>,
    exclusions: &'a [para::Exclusion],
    space_before: f32,
    eq_number: u32,
    typing_word: Option<(usize, usize)>,
    fitted: &'a [(usize, f32)],
}

/// The flow's wrap context for a paragraph's layout, as its cache key needs it: the areas text
/// flows around (relative to its first line) and the space before it the flow laid out, which
/// reaches up to them (see [`para::ParaEnv::space_before`]).
struct WrapAreas<'a> {
    exclusions: &'a [para::Exclusion],
    space_before: f32,
}

/// A header or footer (`story`) laid out for page `number` of a section (`sect`, `mirror`): its
/// table cells' floats placed on the page rather than in their cell ([`Float::outside_cell`],
/// Word's picture watermark in a header that starts with a table), drawn behind the header's
/// text (`behind`) or in front, in page coordinates. Once each (`seen`): a cell may be laid out
/// more than once.
pub(crate) struct Pin {
    pub(crate) story: StoryRef,
    pub(crate) sect: SectionProps,
    /// Rendered body top and bottom for header Margin anchors; absent in footers and height probes.
    pub(crate) margin_area: Option<(f32, f32)>,
    pub(crate) number: u32,
    pub(crate) mirror: bool,
    /// Where the page's left edge is in page coordinates as laid out: minus the gutter on an
    /// even page whose gutter moves to the right ([`Ctx::even_gutter`]), else 0.
    pub(crate) origin_x: f32,
    pub(crate) behind: Vec<Placed>,
    pub(crate) front: Vec<Placed>,
    /// Pinned top-and-bottom wrap areas, in page coordinates.
    pub(super) top_bottom: Vec<WrapArea>,
    pub(crate) seen: HashSet<(Vec<u32>, usize)>,
}

/// The text rectangle of shape `o` at its saved size ([`shape_text_insets_in`]).
pub(crate) fn shape_text_insets(o: &InlineObject) -> [f32; 4] {
    match o {
        InlineObject::Shape { w, h, .. } => shape_text_insets_in(o, *w, *h),
        _ => [0.0; 4],
    }
}

/// How far inside its frame shape `o`, drawn `w` × `h`, keeps its text, before the text box's own
/// margins: its preset's text rectangle ([`wordcraft_doc::connector::text_insets`]) and half its
/// outline's width on every side. The outline counts by its width alone, drawn or not: measured
/// in Word for Windows, text in a rectangle with an outline of 0.5, 3 and 6 pt starts 0.25, 1.5
/// and 3 pt further in from the left and the top and ends as much short of the right and the
/// bottom, the same with the outline's fill taken off, and a shape that resizes to fit its text
/// is taller by the whole width. (A VML or .doc line that is off takes no room in Word; those are
/// read as no width.)
pub(crate) fn shape_text_insets_in(o: &InlineObject, w: f32, h: f32) -> [f32; 4] {
    match o {
        InlineObject::Shape { kind, extra, stroke_width, .. } => {
            let outline = if stroke_width.is_finite() { stroke_width.clamp(0.0, 100.0) / 2.0 } else { 0.0 };
            // A custom shape's own text rectangle (#6819), as fractions of its frame.
            let own = match extra.text_rect.and_then(wordcraft_doc::connector::TextRect::sanitized) {
                Some(wordcraft_doc::connector::TextRect::Frac { l, t, r, b }) => [l * w, t * h, (1.0 - r) * w, (1.0 - b) * h],
                _ => [0.0; 4],
            };
            let preset = wordcraft_doc::connector::text_insets(*kind, extra.corner, w, h);
            let mut inset = preset;
            for (v, o) in inset.iter_mut().zip(own) {
                *v += o + outline;
            }
            inset
        }
        _ => [0.0; 4],
    }
}

/// Whether a float's position on both axes is measured on the page (from its edges or margins),
/// not from its column, paragraph, character or line: one that can be placed on the page from
/// anywhere.
pub(crate) fn page_anchored(f: &Float) -> bool {
    use Anchor::*;
    matches!(f.h_rel, Page | Margin | LeftMargin | RightMargin | InsideMargin | OutsideMargin)
        && matches!(f.v_rel, Page | Margin | TopMargin | BottomMargin | InsideMargin | OutsideMargin)
}

/// Run `f`, a layout of header or footer `id` for page `number` of `sect`, with the floats in its
/// table cells that are placed on the page put there (see [`Pin`]). Returns `f`'s result and those
/// floats' items, in page coordinates: behind the text, in front, and top-and-bottom wrap bounds.
pub(crate) fn with_pin<T>(
    ctx: &mut Ctx,
    id: u32,
    sect: &SectionProps,
    number: u32,
    margin_area: Option<(f32, f32)>,
    f: impl FnOnce(&mut Ctx) -> T,
) -> (T, Vec<Placed>, Vec<Placed>, Vec<WrapArea>) {
    let tables = ctx.doc.parts.get(&id).is_some_and(|p| p.blocks.iter().any(|b| matches!(**b, Block::Table(_))));
    if !tables {
        return (f(ctx), Vec::new(), Vec::new(), Vec::new());
    }
    // An even page whose gutter moves to the right: measured on the page as it ends up.
    let (sect, origin_x) = match even_gutter_sect(ctx.even_gutter && !ctx.mirror, sect, number) {
        Some(even) => {
            let x = -even.gutter;
            (even, x)
        }
        None => (sect.clone(), 0.0),
    };
    let pin = Pin {
        story: StoryRef::Part(id),
        sect,
        margin_area,
        number,
        mirror: ctx.mirror,
        origin_x,
        behind: Vec::new(),
        front: Vec::new(),
        top_bottom: Vec::new(),
        seen: HashSet::new(),
    };
    let outer = ctx.pin.replace(pin);
    let out = f(ctx);
    let pin = std::mem::replace(&mut ctx.pin, outer);
    let (behind, front, top_bottom) = pin.map(|p| (p.behind, p.front, p.top_bottom)).unwrap_or_default();
    (out, behind, front, top_bottom)
}

/// Picture outlines by media name, bytes (address and length) and crop ([`LayoutCache`]), each
/// with a weak reference to those bytes. The cache outlives the documents it is used with, and
/// an address names the same bytes only while their allocation lives: the weak reference keeps
/// it (not the bytes in it), so a picture loaded later can't be given a freed picture's address
/// and length and be taken for it.
///
/// Each also holds the pixels its picture took of a layout's decoding budget, which a layout
/// finding the entry charges as if it had decoded the picture ([`contour::Alphas::charge`]).
pub(crate) type Outlines = HashMap<(String, usize, usize, [u32; 4]), (std::sync::Weak<Vec<u8>>, Option<Arc<Vec<(f32, f32)>>>, u64)>;

/// Picture `bytes`'s outline within `crop`, kept in `outlines` under `key`. One refused for this
/// layout's decoding budget wraps as its rectangle and isn't kept: a later layout may decode it.
/// One kept from before is charged to the budget as if decoded now.
pub(crate) fn picture_outline(
    outlines: &mut Outlines,
    alphas: &mut contour::Alphas,
    key: (String, usize, usize, [u32; 4]),
    bytes: &Arc<Vec<u8>>,
    crop: [f32; 4],
) -> Option<Arc<Vec<(f32, f32)>>> {
    if let Some((_, o, cost)) = outlines.get(&key) {
        // Kept from an earlier layout, but it still costs this one's budget: the same pictures
        // get outlines whatever the cache holds.
        alphas.charge(bytes, *cost).ok()?;
        return o.clone();
    }
    let outline = alphas.outline(bytes, crop).ok()?.map(Arc::new);
    if outlines.len() >= 256 {
        outlines.clear();
    }
    outlines.insert(key, (Arc::downgrade(bytes), outline.clone(), alphas.cost(bytes)));
    outline
}

impl Ctx<'_> {
    /// The outline Tight and Through wrapping follow around `o` (see [`contour::wrap_outline`]);
    /// pictures' are worked out once per picture and crop.
    pub(crate) fn wrap_outline(&mut self, o: &InlineObject) -> Option<Arc<Vec<(f32, f32)>>> {
        let (doc, cache, alphas) = (self.doc, &mut *self.cache, &mut self.alphas);
        contour::wrap_outline(o, |media, crop| {
            let bytes = doc.media.get(media)?;
            let key = (media.to_string(), Arc::as_ptr(bytes) as usize, bytes.len(), crop.map(f32::to_bits));
            picture_outline(&mut cache.outlines, alphas, key, bytes, crop)
        })
    }

    /// A laid-out line number (cached).
    pub(crate) fn number_para(&mut self, n: u32) -> Arc<ParaLayout> {
        if let Some(p) = self.numbers.get(&n) {
            return p.clone();
        }
        // Word formats line numbers with the "Line Number" character style over the document's
        // defaults (measured in Word for Mac: Aptos 12 pt black in a document whose defaults are
        // Aptos 12 pt), not in a fixed small grey.
        let styles = &self.doc.styles;
        let style = styles
            .get(LINE_NUMBER_STYLE)
            .or_else(|| styles.find(LINE_NUMBER_STYLE_NAME).filter(|s| s.kind == wordcraft_doc::StyleKind::Character))
            .map(|s| s.id.clone());
        let mut p = Paragraph::with_text(&n.to_string(), CharProps { style, ..Default::default() });
        p.props.space_after = Some(0.0);
        p.props.space_before = Some(0.0);
        (p.props.space_before_lines, p.props.space_after_lines) = (Some(0.0), Some(0.0));
        let env = para::ParaEnv {
            doc: self.doc,
            width: 60.0,
            label: None,
            fields: &self.fields,
            show_hidden: false,
            show_optional_hyphens: false,
            field_codes: false,
            hide_deleted: Default::default(),
            table: None,
            proofing: None,
            typing_word: None,
            numeral: self.opts.numeral,
            exclusions: &[],
            space_before: 0.0,
            eq_number: 0,
            read_line_spacing: None,
            text_spacing: false,
            grid: para::Grid::default(),
            fitted: &[],
            draft_font: None,
            font_substitutes: &self.opts.font_substitutes,
            fit_cell: false,
        };
        let pl = Arc::new(para::layout_para_with_styles(&p, &env, &self.styles));
        self.numbers.insert(n, pl.clone());
        pl
    }

    /// The list label of `p`, advancing the list counters: call it once per paragraph, in
    /// document order (only for paragraphs that will show).
    /// Whether `p` gets a list label ([`Ctx::next_label`] is `Some`), without counting it.
    pub(crate) fn has_label(&self, p: &Paragraph) -> bool {
        self.counted_numbering(p).is_some_and(|n| self.numbering.shows_label(n.num, n.level))
    }

    /// The numbering instance for list spacing, including an empty section mark that draws no label.
    pub(crate) fn list_num(&self, p: &Paragraph) -> Option<u32> {
        let resolved = if p.props.numbering.is_some() { None } else { self.styles.resolve_para(&p.props).numbering };
        self.owners.counted(&p.props, resolved).filter(|n| self.numbering.shows_label(n.num, n.level)).map(|n| n.num)
    }

    /// Whether automatic spacing drops between two paragraphs with these list instances (`None`:
    /// not a list item), as between the items of an HTML list. Measured in Word: from Word 2010's
    /// layout (compatibility mode 13 and up) any two items, of one list or two, at any level; in
    /// Word 2007 mode only items of one list (the same `w:num`, at any level), and two lists keep it.
    pub(crate) fn list_items_join(&self, prev: Option<u32>, next: Option<u32>) -> bool {
        match (prev, next) {
            (Some(a), Some(b)) => a == b || self.doc.settings.compat_mode >= 13,
            _ => false,
        }
    }

    /// Whether body block `block` is hidden by a collapsed heading.
    pub(crate) fn is_folded(&self, block: usize) -> bool {
        self.folded.get(block).copied().unwrap_or(false)
    }

    /// The body block shown after `block` (skipping what collapsed headings hide), if any.
    pub(crate) fn next_shown(&self, block: usize) -> Option<usize> {
        let next = block.checked_add(1)?;
        if self.folded.is_empty() {
            return Some(next);
        }
        (next..self.doc.body.len()).find(|b| !self.is_folded(*b))
    }

    /// The list reference `p` is counted and labelled at: direct numbering, or its style's when
    /// the style owns the list level ([`wordcraft_doc::numbering::ListOwners`]).
    pub(crate) fn counted_numbering(&self, p: &Paragraph) -> Option<wordcraft_doc::props::NumRef> {
        let resolved = if p.props.numbering.is_some() { None } else { self.styles.resolve_para(&p.props).numbering };
        self.owners.counted(&p.props, resolved).filter(|_| wordcraft_doc::numbering::takes_list_number(p))
    }

    pub(crate) fn next_label(&mut self, p: &Paragraph) -> Option<(String, Level)> {
        if deleted_away(self.doc, self.hide_deleted, p) {
            return None;
        }
        let n = self.counted_numbering(p)?;
        self.counters.next_label_indexed(&self.numbering, n.num, n.level)
    }

    /// Lay out `p` with its already counted `label`, so laying a paragraph out again (around
    /// floating objects, or after it moved) doesn't advance the list counters twice.
    /// `space_before` is the space before `p` that the flow laid out above it ([`para::ParaEnv`]).
    pub(crate) fn para_labelled(
        &mut self,
        p: &Paragraph,
        width: f32,
        table: Option<&para::CellText>,
        exclusions: &[para::Exclusion],
        space_before: f32,
        label: Option<(String, Level)>,
    ) -> Arc<ParaLayout> {
        let fitted = self.fitted_boxes(p);
        let (key, eq_number) = self.para_key(p, width, table, WrapAreas { exclusions, space_before }, label.as_ref(), &fitted);
        self.cache.used.insert(key.clone());
        if let Some(pl) = self.cache.paras.get(&key) {
            self.cache.hits += 1;
            return self.with_box_parts(p, pl.clone());
        }
        self.cache.misses += 1;
        let typing = key.typing;
        let pl = Arc::new(para::layout_para_with_styles(
            p,
            &self.para_env(ParaEnvInput { width, label, table, exclusions, space_before, eq_number, typing_word: typing, fitted: &fitted }),
            &self.styles,
        ));
        let pl = self.with_box_parts(p, pl);
        self.cache.paras.insert(key, pl.clone());
        pl
    }

    /// `pl` (the layout of `p`) with the later paragraphs' own borders and shading when `p` holds
    /// paragraphs joined at hidden marks below compatibility mode 15 ([`para::BoxPart`]).
    fn with_box_parts(&self, p: &Paragraph, mut pl: Arc<ParaLayout>) -> Arc<ParaLayout> {
        let parts = self.cache.joined_boxes.get(&p.rev).map_or(&[][..], Vec::as_slice);
        if pl.box_parts != parts {
            Arc::make_mut(&mut pl).box_parts = parts.to_vec();
        }
        pl
    }

    /// `p` laid out on its own, as the paragraph after a kept one is measured before it is placed
    /// (no wrap areas, typed word or resized text boxes), through the cache when
    /// [`Ctx::para_labelled`] would lay it out with those same inputs: it is then not laid out a
    /// second time when it is placed. Counts nothing (list labels, equation numbers, page totals).
    /// `None` when the inputs differ.
    pub(crate) fn para_ahead(&mut self, p: &Paragraph, width: f32, label: Option<(String, Level)>) -> Option<Arc<ParaLayout>> {
        let resized = p
            .objects
            .iter()
            .any(|o| matches!(o, InlineObject::Shape { story: Some(_), float, .. } if float.wrap == Wrap::Inline && float.rot == 0.0));
        if self.boxes.inside() || resized || self.hide_deleted != self.opts.hides_deleted(StoryRef::Body) {
            return None;
        }
        let kept = (self.eq_count, self.uses_totals);
        let (key, eq_number) = self.para_key(p, width, None, WrapAreas { exclusions: &[], space_before: 0.0 }, label.as_ref(), &[]);
        (self.eq_count, self.uses_totals) = kept;
        if key.typing.is_some() {
            return None;
        }
        self.cache.used.insert(key.clone());
        if let Some(pl) = self.cache.paras.get(&key) {
            self.cache.hits += 1;
            return Some(self.with_box_parts(p, pl.clone()));
        }
        self.cache.misses += 1;
        let pl = Arc::new(para::layout_para_with_styles(
            p,
            &self.para_env(ParaEnvInput { width, label, table: None, exclusions: &[], space_before: 0.0, eq_number, typing_word: None, fitted: &[] }),
            &self.styles,
        ));
        let pl = self.with_box_parts(p, pl);
        self.cache.paras.insert(key, pl.clone());
        Some(pl)
    }

    /// What `measure` reads from `p` laid out as [`Ctx::para_labelled`] would, remembering only
    /// the result: a table's columns measure every cell once at an unbounded width, and keeping
    /// those layouts would double what a long table holds (and walk them all again on each pass).
    pub(crate) fn para_measured(
        &mut self,
        p: &Paragraph,
        width: f32,
        table: Option<&para::CellText>,
        label: Option<(String, Level)>,
        measure: impl FnOnce(&ParaLayout) -> (f32, f32),
    ) -> (f32, f32) {
        let fitted = self.fitted_boxes(p);
        let (key, eq_number) = self.para_key(p, width, table, WrapAreas { exclusions: &[], space_before: 0.0 }, label.as_ref(), &fitted);
        self.cache.used.insert(key.clone());
        if let Some(m) = self.cache.measures.get(&key) {
            self.cache.hits += 1;
            return *m;
        }
        self.cache.misses += 1;
        let typing = key.typing;
        let m = measure(&para::layout_para_with_styles(
            p,
            &self.para_env(ParaEnvInput { width, label, table, exclusions: &[], space_before: 0.0, eq_number, typing_word: typing, fitted: &fitted }),
            &self.styles,
        ));
        self.cache.measures.insert(key, m);
        m
    }

    /// The heights of `p`'s inline text boxes that resize to fit their text, by object index
    /// ([`para::ParaEnv::fitted`]).
    fn fitted_boxes(&mut self, p: &Paragraph) -> Vec<(usize, f32)> {
        let mut out = Vec::new();
        for (k, o) in p.objects.iter().enumerate() {
            let InlineObject::Shape { story: Some(id), w, float, .. } = o else { continue };
            if float.wrap != Wrap::Inline || float.rot != 0.0 {
                continue;
            }
            if let Some(h) = self.fitted_height(*id, *w, shape_text_insets(o)) {
                out.push((k, h));
            }
        }
        out
    }

    /// The height of text box `id`, `w` wide, when it resizes to fit its text (once per layout).
    fn fitted_height(&mut self, id: u32, w: f32, inset: [f32; 4]) -> Option<f32> {
        let key = (id, w.to_bits(), self.fields.page_key());
        if let Some(h) = self.fitted.get(&key) {
            return *h;
        }
        let h = textbox::fitted_height(self, id, w, inset);
        self.fitted.insert(key, h);
        h
    }

    /// The height floating object `o`, `w` wide and `h` tall, takes: a text box that resizes to
    /// fit its text is as tall as its text, anything else its own height.
    pub(crate) fn float_height(&mut self, o: &InlineObject, w: f32, h: f32) -> f32 {
        match o {
            InlineObject::Shape { story: Some(id), .. } => self.fitted_height(*id, w, shape_text_insets(o)).unwrap_or(h),
            _ => h,
        }
    }

    /// The cache key of `p` laid out with these inputs, and its first automatic equation number
    /// (advancing the count past its equations).
    fn para_key(
        &mut self,
        p: &Paragraph,
        width: f32,
        table: Option<&para::CellText>,
        wrap: WrapAreas<'_>,
        label: Option<&(String, Level)>,
        fitted: &[(usize, f32)],
    ) -> (Key, u32) {
        let WrapAreas { exclusions, space_before } = wrap;
        let page = if has_page_fields(p) { Some(self.fields.page_key()) } else { None };
        if self.track_totals && !self.uses_totals && has_total_fields(p) {
            self.uses_totals = true;
        }
        // Automatic equation numbers count through the document.
        let eq_here: u32 = p
            .objects
            .iter()
            .map(|o| match o {
                InlineObject::Equation { math, display, .. } => math::auto_numbers(math, *display),
                _ => 0,
            })
            .sum();
        let eq_number = self.eq_count;
        self.eq_count = self.eq_count.saturating_add(eq_here);
        let key = Key {
            rev: p.rev,
            width: width.to_bits(),
            label: label.map(|(t, l)| format!("{t}|{}|{}|{:?}|{:?}|{:?}|{:?}", l.indent, l.hanging, l.suffix, l.align, l.tab, l.chr)),
            page_from: if page.is_some() && !self.fields.page_from.is_empty() { hash_of(&self.fields.page_from) } else { 0 },
            page,
            table: table.map(|t| self.table_key(t)).unwrap_or(0),
            notes: if p.objects.iter().any(|o| matches!(o, InlineObject::NoteRef { .. })) { self.notes_hash } else { 0 },
            excl: if exclusions.is_empty() { 0 } else { hash_of(&format!("{exclusions:?}")) },
            space_before: space_before.to_bits(),
            eq: if eq_here > 0 { eq_number } else { 0 },
            read_spacing: if self.opts.view == ViewMode::Read { self.opts.read_line_spacing.map(f32::to_bits) } else { None },
            text_spacing: self.opts.view == ViewMode::Read && self.opts.read_text_spacing,
            grid: self.para_grid().key(),
            fitted: if fitted.is_empty() { 0 } else { hash_of(&format!("{fitted:?}")) },
            hide_deleted: self.hide_deleted,
            sref: if self.fields.styleref.is_some() && styleref::has_styleref(p) { self.fields.styleref_key(p) } else { 0 },
            typing: self.opts.typing_word.filter(|t| t.rev == p.rev).map(|t| (t.start, t.end)),
            fit_cell: self.fit_cell,
        };
        (key, eq_number)
    }

    /// The cache-key hash of a cell's table-style text formatting. Hashing it means formatting it
    /// as text, which a long table would otherwise do for each of its paragraphs on every pass; a
    /// document's tables only give their text a few different formats.
    fn table_key(&mut self, t: &para::CellText) -> u64 {
        if let Some((_, h)) = self.table_keys.iter().find(|(c, _)| c == t) {
            return *h;
        }
        let h = hash_of(&format!("{t:?}"));
        if self.table_keys.len() >= 64 {
            self.table_keys.clear();
        }
        self.table_keys.push((t.clone(), h));
        h
    }

    /// The document grid as paragraphs in the current story lay out on: without its line pitch
    /// where the text is a table cell's own (see [`Ctx::cell_grid_off`]).
    pub(crate) fn para_grid(&self) -> para::Grid {
        if self.cell_grid_off { para::Grid { line: None, ..self.grid } } else { self.grid }
    }

    /// The space before a body paragraph with properties `props`, as its layout will have it:
    /// spacing in lines measured in the section's line pitch (see `paragraph_props`).
    pub(crate) fn body_space_before(&self, props: &wordcraft_doc::props::ParaProps) -> f32 {
        let mut rp = self.styles.resolve_para_spaced(props, None, !self.doc.settings.sum_paragraph_spacing);
        if rp.space_lines.iter().any(|l| *l != 0.0) {
            rp.set_line_unit(self.para_grid().line.unwrap_or(wordcraft_doc::resolve::LINE_UNIT));
        }
        rp.space_before
    }

    fn para_env<'b>(&'b self, input: ParaEnvInput<'b>) -> para::ParaEnv<'b> {
        let ParaEnvInput { width, label, table, exclusions, space_before, eq_number, typing_word, fitted } = input;
        para::ParaEnv {
            doc: self.doc,
            width,
            label,
            fields: &self.fields,
            show_hidden: self.opts.show_hidden,
            show_optional_hyphens: self.opts.show_optional_hyphens,
            field_codes: self.opts.field_codes,
            hide_deleted: self.hide_deleted,
            table,
            proofing: self.opts.proofing.then_some(self.opts.proof),
            typing_word,
            numeral: self.opts.numeral,
            exclusions,
            space_before,
            eq_number,
            read_line_spacing: if self.opts.view == ViewMode::Read { self.opts.read_line_spacing } else { None },
            text_spacing: self.opts.view == ViewMode::Read && self.opts.read_text_spacing,
            grid: self.para_grid(),
            fitted,
            draft_font: self.opts.draft_font(),
            font_substitutes: &self.opts.font_substitutes,
            fit_cell: self.fit_cell,
        }
    }
}

/// Lay out with percentage-width tables sized by `base` (see [`HfLinks::defining_width`]).
pub(crate) fn with_pct_base<T>(ctx: &mut Ctx, base: Option<f32>, f: impl FnOnce(&mut Ctx) -> T) -> T {
    let before = std::mem::replace(&mut ctx.pct_base, base);
    let out = f(ctx);
    ctx.pct_base = before;
    out
}

/// Whether `p`'s text and paragraph mark are all a deletion `hide` leaves out: the paragraph is
/// gone, as if the deletion were accepted, so it isn't counted in its list (#4861). A paragraph
/// whose mark is only hidden is still counted (#3982).
pub(crate) fn deleted_away(doc: &Document, hide: HideDeleted, p: &Paragraph) -> bool {
    hide.leaves_out(doc, p.mark.ins, p.mark.del) && p.runs.iter().all(|r| r.len == 0 || hide.leaves_out(doc, r.props.ins, r.props.del))
}

#[cfg(test)]
mod tests {
    use super::*;
    use wordcraft_doc::para::{Float, ShapeKind, Wrap};
    use wordcraft_doc::{PartKind, TextBody, para_block};

    #[test]
    fn fitted_text_box_cache_separates_page_field_contexts() {
        let mut doc = Document::from_text("Parent");
        let mut story_para = Paragraph::new();
        story_para
            .insert_object(
                0,
                InlineObject::Field {
                    instr: "PAGE".into(),
                    result: "1".into(),
                    locked: false,
                    dirty: false,
                    code: false,
                    form: String::new(),
                    code_paras: None,
                },
                &Default::default(),
            )
            .unwrap();
        let id = doc.add_part(PartKind::TextBox, vec![para_block(story_para)]);
        if let Some(part) = doc.parts.get_mut(&id) {
            part.body = TextBody { auto_fit: true, ..Default::default() };
        }
        let mut p = Paragraph::new();
        p.insert_object(
            0,
            InlineObject::Shape {
                kind: ShapeKind::TextBox,
                w: 100.0,
                h: 20.0,
                fill: None,
                stroke: None,
                stroke_width: 0.0,
                float: Float { wrap: Wrap::Inline, ..Default::default() },
                story: Some(id),
                freeform: None,
                effects: Default::default(),
                extra: Default::default(),
            },
            &Default::default(),
        )
        .unwrap();
        let opts = LayoutOptions::default();
        let mut cache = LayoutCache::new();
        let mut ctx = Ctx {
            doc: &doc,
            numbering: wordcraft_doc::numbering::NumberingIndex::new(&doc.numbering),
            styles: wordcraft_doc::resolve::StyleResolver::new(&doc.styles),
            owners: wordcraft_doc::numbering::ListOwners::new(&doc.styles, &doc.numbering),
            cache: &mut cache,
            opts: &opts,
            counters: Default::default(),
            part_starts: Default::default(),
            fields: FieldCtx::default(),
            notes_hash: 0,
            numbers: Default::default(),
            eq_count: 0,
            boxes: Default::default(),
            chains: Default::default(),
            grid: Default::default(),
            cell_grid_off: false,
            hide_deleted: opts.hides_deleted(StoryRef::Body),
            turned_cell: None,
            turned_depth: 0,
            in_framed_table: false,
            fit_cell: false,
            uses_totals: false,
            track_totals: false,
            pct_base: None,
            quiet_marks: Vec::new(),
            stacked_marks: Vec::new(),
            mirror: false,
            frame_run: None,
            even_gutter: false,
            table_keys: Vec::new(),
            pin: None,
            footer_wraps: Default::default(),
            header_tables: Default::default(),
            fitted: Default::default(),
            floats_above: Default::default(),
            hf: Arc::new(HfLinks::new(doc.sections())),
            alphas: Default::default(),
            header_repeats: 0,
            row_tops: Default::default(),
            keep_chain: None,
            footnote_seq: None,
            folded: Vec::new(),
        };

        ctx.fitted_boxes(&p);
        assert_eq!(ctx.fitted.len(), 1);
        ctx.fields.page_format = wordcraft_doc::section::NumFormat::CardinalText;
        ctx.fitted_boxes(&p);
        assert_eq!(ctx.fitted.len(), 2, "the same box with a different PAGE format needs its own height");
        ctx.fitted_boxes(&p);
        assert_eq!(ctx.fitted.len(), 2, "matching field context reuses the fitted height");
    }
}
