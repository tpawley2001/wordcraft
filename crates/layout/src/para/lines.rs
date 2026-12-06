use super::bidi::{even_row, reorder_line};
use super::grid::{Exclusion, Grid};
use super::justify::{
    HYPHENATION_ZONE, MAX_SPACE_SHRINK, RTF_MAX_SPACE_SHRINK, SpaceRoom, hyphen_glyph, leading_blank, rtf_space_room, shrink_line_spaces, space_room,
    wp_line_room, wp_squeeze_line,
};
use super::model::{ClKind, Cluster, Line, LineEnd, NumPart, ParaEnv, StyleRun};
use super::paragraph::word_widths;
use super::tabs::{cell_decimal_lead, next_set_tab, next_tab, pl_text_at, ptab_stop, resolve_tab};
use super::{Align, Arc, Level, LevelSuffix, LineSpacing, MathJc, ParaLayout, TabAlign, TabLeader, TabStop, TextAlignment, VecDeque, WrapText};

/// Narrow cells and float spans must retain their usable width.
const MIN_LINE_WIDTH: f32 = 1.0;

/// How far a word may run past what is left of its line and still be taken onto it: enough for
/// the rounding in the positions summed along the line, no more. Measured in Word for Windows
/// (16.0.20625; Arial and Times New Roman, 9 to 12 pt; lines set a known part of a twip narrower
/// than their text needs): a word 0.0002 pt too wide wraps, and when the line's spaces shrink to
/// take it Word keeps it up to about 0.001 pt too wide. A slack of a hundredth of a point kept
/// one word in five of those that miss their line by less than a twip, the unit indents,
/// margins and cell widths are written in (#6508).
const FIT_SLACK: f32 = 0.001;

/// What a paragraph's lines are broken with: the paragraph's measures and the state the lines
/// are broken in, from one to the next.
struct Breaker<'e> {
    level: Option<&'e Level>,
    /// The paragraph's text, which the clusters' byte ranges index.
    text: &'e str,
    rp: wordcraft_doc::resolve::ResolvedPara,
    /// The space before the paragraph that the flow laid out above it, which a Top-and-Bottom
    /// object in it is laid out again below (see [`ParaEnv::space_before`]).
    space_before: f32,
    /// Whether `[top - space_before, top]` holds laid-out space before (initially and after a
    /// Top-and-Bottom push), rather than a span cleared past a side-wrapping object (#8614, #8687).
    space_band: bool,
    mark_style: u32,
    /// The last line ends with an inline embedded object reaching past its right edge: the
    /// paragraph mark goes to a line of its own (see [`overflowing_ole_object_ends`]).
    mark_wraps: bool,
    /// The wrap areas, owned once a Keep-lines-together restart stretches some up (see
    /// [`Breaker::keep_lines_restart`]).
    exclusions: std::borrow::Cow<'e, [Exclusion]>,
    /// Below compatibility mode 15 a Keep-lines-together paragraph that reaches a floating
    /// object starts again beside it (see [`Breaker::keep_lines_restart`]): whether that is still
    /// to be decided for this paragraph.
    keep_lines_open: bool,
    n: usize,
    width: f32,
    base_right: f32,
    first_left: f32,
    /// The paragraph begins with a page or column break (see [`break_lines`]).
    opens_with_break: bool,
    /// The line being built follows that opening break: Word starts it at the first-line
    /// indent (a hanging indent's outdent and implicit tab stop apply), though it is not the
    /// paragraph's first line (measured in Word, compatibility modes 11 and 15). A break later in
    /// the paragraph leaves a continuation line.
    after_opening_break: bool,
    default_tab: f32,
    /// A table cell paragraph's lone decimal stop and the width of the text that ends at it: the
    /// first line starts as if a tab began it (see [`cell_decimal_lead`]).
    cell_decimal: Option<(f32, f32)>,
    hanging_at: Option<f32>,
    /// The label suffix prefers custom stops to the hanging indent in older modes.
    numbering_tab_skips_indent: bool,
    /// Where default tab stops are counted from (see [`next_tab`]).
    tab_origin: f32,
    /// Word 2013+ (compatibility mode 15) fits more text on a justified line by shrinking its
    /// spaces (`space_room`); on a line with tabs, only the spaces after a final left/default tab.
    shrink_spaces: bool,
    /// Word 2013+ layout (compatibility mode 15): the narrowest span beside a Tight or Through
    /// object is the same as beside any other ([`min_span`]).
    layout_2013: bool,
    /// A left, right, centred or justified paragraph of a document opened from RTF fits the word
    /// that overruns the line by shrinking its single spaces (`rtf_space_room`) instead, as far as
    /// their fonts allow (`space_rooms`); never on lines with tabs. With `\wraptrsp` left and
    /// justified paragraphs only (the only ones measured).
    rtf_squeeze: bool,
    /// WordPerfect-style justification (`Settings::wp_justification`, below compatibility mode
    /// 15): a justified line fits a word that overruns it by a small share of the line's width
    /// (`wp_line_room`) and is squeezed to end at its edge (`wp_squeeze_line`); tabs or not.
    wp_squeeze: bool,
    /// How far a single space in each of the paragraph's styles may shrink (for `rtf_squeeze`
    /// only): half a space in a fixed-pitch font, down to half the average character width in a
    /// proportional one, unless the document's proportional fonts don't squeeze.
    space_rooms: Vec<SpaceRoom>,
    /// `w:characterSpacingControl` compresses punctuation, below compatibility mode 15: a line
    /// takes the one character that overruns it by squeezing its full-width marks (see
    /// [`Scan::squeeze_punct`]).
    punct_squeeze: bool,
    /// `w:balanceSingleByteDoubleByteWidth`: full-width characters carry their character spacing
    /// twice, also in the em of [`Scan::within_half_em`].
    balance_dbcs: bool,
    /// With `\wraptrsp` (`Settings::wrap_trail_spaces`) that word stays only when its first
    /// character overruns the edge by less than half the space before it. In every paragraph,
    /// the option also wraps trailing spaces ([`Scan::space_wraps`]).
    wrap_trail_spaces: bool,
    /// Word 2003's indent rules (`w:doNotSuppressIndentation`) before Word 2013's layout, for an
    /// unnumbered paragraph: a row starts right after a floating object before the indent.
    tight_indent: bool,
    /// Word stretches a justified line ending in a manual line break unless the document says not to.
    expand_break: bool,
    /// Compatibility mode 14 and earlier: justification also widens the gap between an East
    /// Asian character and a space after it (Word-measured).
    cjk_space_gap: bool,
    /// Hyphenation Options: the zone, and how many lines in a row may end with a hyphen.
    zone: f32,
    hyph_limit: usize,
    /// The width of every word, measured once: the word beside a float is measured again for
    /// every row it is tried on, and measuring it again costs a lookup rather than another pass
    /// over the word (#18).
    widths: Vec<f32>,
    /// A right-to-left paragraph is laid out from its start edge, as if mirrored: indents, tabs,
    /// the list label and alignment are measured from the right. Lines are mirrored back (and
    /// bidirectional text reordered) once broken; floating objects are mirrored in.
    rtl_para: bool,
    /// The document grid's line pitch, for paragraphs that snap to it.
    grid: Option<Grid>,
    bidi: bool,
    /// The height of the row being laid out, as far as it is known before its line is measured,
    /// for meeting floating objects: from the font of its first character
    /// ([`Breaker::start_row`]), else the paragraph mark's ([`Breaker::mark_h`]).
    est_h: f32,
    /// The height of a line sized by the paragraph mark alone.
    mark_h: f32,
    table_h: f32,
    first_x0: Option<f32>,
    hcache: Vec<(u32, u32, f32)>,
    lines: Vec<Line>,
    /// The label is drawn on line 0 or, after an opening page break, line 1. Apply that
    /// line's alignment once both lines are known, before mirroring right-to-left labels.
    label_shifts: [f32; 2],
    /// The first cluster of the next line.
    i: usize,
    top: f32,
    first: bool,
    /// The rest of the current row: spans on the far side of floating objects, left to right.
    row_rest: VecDeque<(f32, f32)>,
    row_first: usize,
    /// Spans skipped in a row because the next word didn't fit (see `Scan::skip`).
    skipped: usize,
    /// A left tab past the right indent that wrapped to start the next line.
    wrapped_tab: Option<usize>,
    /// The stop such a tab wrapped towards: beside a floating object the line it starts on is
    /// the span that can reach it (see [`Breaker::begin_line`]).
    wrap_to: Option<f32>,
    /// Below compatibility mode 15 a tab that starts at the right edge, where a custom stop put
    /// the text, goes on to the next stop past the edge and the rest of the line overflows
    /// instead of wrapping (see [`Scan::tab`]).
    tab_overflow: bool,
    /// Before Word 2013 mode, tabs keep counting their stops behind a float (see `Scan::tab`).
    tabs_behind_floats: bool,
    /// Where tabs that ran behind a float left the text: the next span's line starts there.
    carry: Option<f32>,
    /// Clusters an ADVANCE field raised or lowered, with the style each had before (see
    /// [`Breaker::raise_after_advances`]), and the raised styles made: (style, raise bits, new style).
    raised: Vec<(usize, u32)>,
    raised_styles: Vec<(u32, u32, u32)>,
}

/// One line being broken: where it is, and what has been put on it.
struct Scan {
    /// The span's left and right edges, and the row's left edge.
    left: f32,
    right_edge: f32,
    /// Kashida justification: the share of the span kept free for kashida while the line is
    /// broken (`right_edge` is that much short of the span's edge until the line is aligned).
    kashida_room: f32,
    /// The clusters a kashida widened when the line was aligned (`Line::kashida`).
    kashida: Vec<usize>,
    row_lo: f32,
    /// The span is narrowed by a floating object.
    narrowed: bool,
    /// A line already sits on this row (a span before this one may have been skipped).
    beside: bool,
    c0: usize,
    line_start_x: f32,
    x: f32,
    xs: Vec<f32>,
    leaders: Vec<(usize, TabLeader)>,
    /// Cluster index after which we may break.
    last_break: Option<usize>,
    /// The last non-hyphen break and the x after it.
    last_plain: Option<(usize, f32)>,
    /// Where the spaces before the current word start.
    word_from: f32,
    /// Where the current run of spaces starts; a zero-width marker in it (a bookmark, hidden
    /// text) doesn't end it.
    space_from: f32,
    /// The width of the space before the current word (0 after another break).
    word_space: f32,
    /// Where the current word's first character ends, once it is placed.
    word_first_end: Option<f32>,
    /// After `hyph_limit` hyphenated lines in a row this one may not end with a hyphen.
    hyph_ok: bool,
    end: LineEnd,
    /// The cluster being looked at.
    j: usize,
    /// Tab cluster, stop, and x where the tab started.
    pending_tab: Option<(usize, TabStop, f32)>,
    /// The text after a pending decimal tab looked at so far for its '.'.
    decimal: Option<DecimalScan>,
    /// Whether spaces after the last tab may shrink in Word 2013+ mode.
    shrink_tab: bool,
    /// Tabs whose anchors were placed with unshrunk widths.
    non_left_tabs: Vec<usize>,
    /// The width of the spaces so far on this line, after its last tab and its first character
    /// (the spaces before that keep their width, so they give no room to shrink into) ...
    space_w: f32,
    /// ... and how many there are.
    space_n: u32,
    /// The width of the spaces before the line's first character.
    lead_space_w: f32,
    /// The room of the line's single inner spaces so far ([`SpaceRoom::room`]; a run of two or
    /// more spaces doesn't count: in RTF it keeps its width), how many of them are in a font that
    /// keeps the line from squeezing ([`SpaceRoom::Blocks`]), and the length, first space's room
    /// and whether that space blocks, of the run of spaces just placed.
    single_space_room: f32,
    blocking_spaces: usize,
    space_run: (usize, f32, bool),
    /// Whether a character is on the line yet ([`leading_blank`]).
    text_seen: bool,
    /// The last tab on the line went to a custom stop (or the hanging indent's stop).
    last_tab_set: bool,
    /// The RTF space squeeze may apply to the text after the line's last tab: true until a tab
    /// goes to anything but a left stop.
    rtf_after_tab: bool,
    /// A tab went past the right edge from a custom stop at it: nothing more wraps on this line.
    overflow: bool,
    /// A tab at the first line's hanging-indent stop.
    hanging_tab: Option<usize>,
    /// The first word doesn't fit a span narrowed by a floating object: it moves on whole.
    skip: bool,
    /// `w:overflowPunct`: the closing punctuation mark that hangs past the line's right margin.
    hang: Option<usize>,
    /// Compress punctuation: the overrun the line's marks give up, and the first and last
    /// clusters of the text that came onto the line by it (see [`Scan::squeeze_punct`]).
    punct_squeeze: Option<(f32, usize, usize)>,
    /// The punctuation squeeze was looked at on this line: it is tried once.
    punct_tried: bool,
    /// Where tabs behind a float had left the text when this line began.
    line_carry: Option<f32>,
    /// Where a tab that ran behind a float went.
    behind_float: Option<f32>,
}

/// Room (in em of the hyphen's font size) Word leaves over after an automatic hyphen: it takes a
/// hyphenation point only when the line has at least this much to spare beyond "prefix-".
/// Word-measured (Microsoft 365, compatibility mode 11, Times New Roman and Arial): the needed
/// spare varies by break, from 0.04 to 0.65 em; this is the smallest seen across the measured breaks.
const HYPHEN_SPARE_EM: f32 = 0.04;

/// The spare room an automatic hyphenation point after `c` needs (see [`HYPHEN_SPARE_EM`]). An
/// optional hyphen the user typed (U+00AD, a marker cluster) needs none.
fn auto_hyphen_spare(pl: &ParaLayout, c: &Cluster) -> f32 {
    if c.kind != ClKind::Text {
        return 0.0;
    }
    pl.styles.get(c.style as usize).map_or(0.0, |st| HYPHEN_SPARE_EM * st.size)
}

/// The stop of the positional tab at cluster `j`, if it is one.
fn ptab_at(bk: &Breaker, pl: &ParaLayout, j: usize) -> Option<TabStop> {
    let rp = &bk.rp;
    pl.ptabs.iter().find(|t| t.0 == j).map(|&(_, a, b, l)| ptab_stop(a, b, l, bk.width, (rp.indent_left, rp.indent_right)))
}

/// Whether anything but markers (a bookmark, say) is among the clusters `c0..j`: an empty line
/// has no room to wrap from.
fn has_content(pl: &ParaLayout, c0: usize, j: usize) -> bool {
    (c0..j).any(|k| pl.clusters.get(k).is_some_and(|c| c.kind != ClKind::Marker))
}

/// Whether text (or an object) follows the tab at `tj` before the next tab, break or the
/// paragraph's end; zero-width markers don't count.
fn text_follows(pl: &ParaLayout, tj: usize) -> bool {
    pl.clusters
        .iter()
        .skip(tj + 1)
        .take_while(|c| !matches!(c.kind, ClKind::Tab | ClKind::LineBreak | ClKind::PageBreak | ClKind::ColumnBreak))
        .any(|c| c.kind != ClKind::Marker)
}

/// A line's first item stays on it even when it doesn't fit; markers before it (a content
/// control's start, a bookmark) and floating objects' anchors take no room and don't count (Word:
/// a picture a little wider than the line, after an anchor, stays on the first line rather than
/// leaving the anchor a line of its own).
pub(crate) fn takes_room(c: &Cluster) -> bool {
    c.kind != ClKind::Marker && !(matches!(c.kind, ClKind::Object(_)) && c.adv == 0.0 && c.obj_h == 0.0)
}

/// How far the text after a decimal tab has been looked at for its alignment point (see
/// [`Scan::width_to_decimal`]): the tab, the next cluster to look at, the width before it,
/// whether the point is before that cluster, and whether the text's first number has started.
#[derive(Clone, Copy, Default)]
struct DecimalScan {
    tab: usize,
    next: usize,
    width: f32,
    found: bool,
    number: bool,
}

/// The objects' exclusions mirrored across a line of `width`, for a right-to-left paragraph.
fn mirrored_exclusions(exclusions: &[Exclusion], width: f32) -> Vec<Exclusion> {
    exclusions
        .iter()
        .map(|e| Exclusion {
            left: width - e.right,
            right: width - e.left,
            contour: e.contour.as_ref().map(|c| Arc::new(c.mirrored(e.right - e.left))),
            // Mirrored, the object's left side is the line's right.
            side: match e.side {
                WrapText::Left => WrapText::Right,
                WrapText::Right => WrapText::Left,
                s => s,
            },
            ..e.clone()
        })
        .collect()
}

/// The first row top at or below `bottom` reached from `top` in steps of `step`: `top + k * step`
/// for the smallest such `k` (at least 1). Without a usable step, `bottom` itself.
fn step_below(top: f32, step: f32, bottom: f32) -> f32 {
    if !(step.is_finite() && step > 0.0 && top.is_finite() && bottom > top) {
        return bottom;
    }
    // A hair of slack so a sum that lands on `bottom` up to rounding takes no extra step.
    let k = ((bottom - top) / step - 1e-4).ceil().max(1.0);
    let t = top + k * step;
    if !t.is_finite() {
        bottom
    } else if t < bottom {
        // Rounding left it a hair short: the object would still meet the row.
        bottom
    } else {
        t
    }
}

/// Break a paragraph into lines, measure each line, apply the paragraph's alignment and place
/// the list label. Fills `pl.lines`, `pl.height` and the label's position.
///
/// `opens_with_break`: the paragraph begins with a page or column break
/// ([`crate::flow::opens_with_break`]); the line after it starts at the first-line position.
pub(super) fn break_lines(pl: &mut ParaLayout, text: &str, env: &ParaEnv, mark_style: u32, level: Option<&Level>, opens_with_break: bool) {
    let width = env.width.max(MIN_LINE_WIDTH);
    let mirrored = pl.rp.bidi.then(|| mirrored_exclusions(env.exclusions, width));
    let exclusions = mirrored.as_deref().unwrap_or(env.exclusions);
    let mut bk = Breaker::new(pl, text, (env, exclusions), mark_style, level);
    // A list label goes to the line after an opening page break (`ParaLayout::label_line`), and
    // its text there already follows the label as on a first line: unchanged.
    bk.opens_with_break = opens_with_break && pl.label.is_none();
    loop {
        if bk.row_rest.is_empty() {
            bk.start_row(pl);
            bk.keep_lines_row(pl);
        }
        let mut sc = bk.begin_line(pl);
        sc.scan(&mut bk, pl);
        if sc.skip {
            bk.skip_row(pl, &sc);
            continue;
        }
        let end = bk.close_line(pl, sc);
        if bk.next_line(pl, end) {
            if bk.keep_lines_end() {
                continue;
            }
            break;
        }
    }
    bk.finish(pl);
}

impl<'e> Breaker<'e> {
    fn new(pl: &ParaLayout, text: &'e str, (env, exclusions): (&'e ParaEnv<'e>, &'e [Exclusion]), mark_style: u32, level: Option<&'e Level>) -> Self {
        let rp = pl.rp.clone();
        let width = env.width.max(MIN_LINE_WIDTH);
        let settings = &env.doc.settings;
        let grid = Some(env.grid).filter(|g| g.line.is_some() && rp.snap_to_grid);
        // The estimate matches what `measure` lays out, so a float is met by the line that is drawn.
        // Rows of text are estimated again from their own font as they start (`Breaker::start_row`).
        let est_h = row_estimate(pl, rp.line_spacing, grid.as_ref(), mark_style);
        Breaker {
            level,
            text,
            mark_style,
            keep_lines_open: rp.keep_lines && settings.compat_mode < wordcraft_doc::COMPAT_MODE_CURRENT && exclusions.iter().any(|e| !e.table),
            exclusions: std::borrow::Cow::Borrowed(exclusions),
            n: pl.clusters.len(),
            width,
            base_right: (if rp.adjust_right_indent { env.grid.adjusted_right(width, rp.indent_right) } else { None })
                .unwrap_or(width - rp.indent_right)
                .max(1.0),
            first_left: rp.indent_left + rp.indent_first,
            opens_with_break: false,
            cell_decimal: env.table.and_then(|_| cell_decimal_lead(pl, text, &rp.tabs)),
            after_opening_break: false,
            default_tab: settings.default_tab,
            numbering_tab_skips_indent: settings.dont_use_indent_as_numbering_tab && settings.compat_mode < wordcraft_doc::COMPAT_MODE_CURRENT,
            // `w:noTabHangInd` (below compatibility mode 15) removes the hanging indent's implicit stop.
            hanging_at: if rp.indent_first < 0.0 && !(settings.no_tab_hang_ind && settings.compat_mode < wordcraft_doc::COMPAT_MODE_CURRENT) {
                Some(rp.indent_left)
            } else {
                None
            },
            tab_origin: if settings.odf.is_some_and(|o| o.tabs_from_indent) { rp.indent_left } else { 0.0 },
            shrink_spaces: rp.align == Align::Justify && settings.compat_mode >= wordcraft_doc::COMPAT_MODE_CURRENT && !settings.squeezes_like_rtf(),
            layout_2013: settings.compat_mode >= wordcraft_doc::COMPAT_MODE_CURRENT,
            wp_squeeze: rp.align == Align::Justify
                && settings.wp_justification
                && settings.compat_mode < wordcraft_doc::COMPAT_MODE_CURRENT
                && !settings.squeezes_like_rtf(),
            rtf_squeeze: settings.squeezes_like_rtf()
                && match rp.align {
                    Align::Justify => true,
                    Align::Left => true,
                    Align::Right | Align::Center => !settings.wrap_trail_spaces,
                    Align::Distribute => false,
                },
            space_rooms: if settings.squeezes_like_rtf() {
                let proportional = settings.squeezes_proportional_spaces();
                pl.styles.iter().map(|st| style_space_room(st, proportional)).collect()
            } else {
                Vec::new()
            },
            punct_squeeze: settings.compat_mode < wordcraft_doc::COMPAT_MODE_CURRENT
                && settings.char_spacing != wordcraft_doc::CharSpacing::DoNotCompress,
            balance_dbcs: settings.balance_sbcs_dbcs_width,
            wrap_trail_spaces: settings.wrap_trail_spaces,
            tight_indent: settings.do_not_suppress_indentation
                && settings.compat_mode < wordcraft_doc::COMPAT_MODE_CURRENT
                && level.is_none()
                && pl.label.is_none()
                // A drop cap sits at the indent: starting its lines at a float's edge would put
                // them over the letter.
                && pl.drop_cap.is_none(),
            expand_break: !settings.do_not_expand_shift_return,
            cjk_space_gap: settings.compat_mode < 15,
            // From compatibility mode 15 Word ignores the hyphenation zone and uses the default
            // (measured: a 1-inch and a 1-twip zone break exactly like the default).
            zone: Some(settings.hyphenation_zone)
                .filter(|z| z.is_finite() && *z >= 0.0 && settings.compat_mode < 15)
                .unwrap_or(HYPHENATION_ZONE)
                .min(1584.0),
            hyph_limit: settings.consecutive_hyphen_limit as usize,
            widths: word_widths(&pl.clusters, &pl.hyph_after),
            rtl_para: rp.bidi,
            grid,
            bidi: rp.bidi || !pl.bidi_levels.is_empty(),
            est_h,
            mark_h: est_h,
            // Exact spacing fixes the table-contact boundary even when the mark has other metrics.
            // Keep the existing estimate for shapes and for non-exact spacing.
            table_h: if let LineSpacing::Exactly(h) = rp.line_spacing { h } else { est_h },
            space_before: env.space_before,
            rp,
            first_x0: None,
            hcache: Vec::new(),
            lines: Vec::new(),
            label_shifts: [0.0; 2],
            i: 0,
            top: 0.0,
            first: true,
            space_band: true,
            row_rest: VecDeque::new(),
            row_first: 0,
            skipped: 0,
            wrapped_tab: None,
            wrap_to: None,
            tab_overflow: settings.compat_mode < wordcraft_doc::COMPAT_MODE_CURRENT,
            tabs_behind_floats: settings.compat_mode < wordcraft_doc::COMPAT_MODE_CURRENT,
            carry: None,
            raised: Vec::new(),
            raised_styles: Vec::new(),
            mark_wraps: false,
        }
    }

    /// A new row starts at cluster `self.i`: estimates its height from the font of its first
    /// character that sizes a line (not a space, tab, marker or floating object's anchor), as
    /// `measure` sizes a line of text without the paragraph mark. A row starting with an inline
    /// object, a break or nothing, or the first row under a list label, keeps the paragraph
    /// mark's estimate. Word keeps a line above an object wrapped top and bottom when its line
    /// box ends at the object's top, whatever the size of the mark (measured: Times New Roman
    /// 10 pt text before a 12 pt mark).
    fn start_row(&mut self, pl: &ParaLayout) {
        let first_text = pl
            .clusters
            .get(self.i..)
            .into_iter()
            .flatten()
            .find(|c| match c.kind {
                ClKind::Space | ClKind::Tab | ClKind::Marker => false,
                ClKind::Object(_) => c.adv != 0.0 || c.obj_h != 0.0,
                _ => true,
            })
            .filter(|c| c.kind == ClKind::Text && !c.warichu);
        let labelled = self.lines.is_empty() && pl.label.is_some();
        self.est_h = match first_text {
            Some(c) if !labelled && self.i >= pl.drop_cap.map_or(0, |d| d.0) => row_estimate(pl, self.rp.line_spacing, self.grid.as_ref(), c.style),
            _ => self.mark_h,
        };
        if !matches!(self.rp.line_spacing, LineSpacing::Exactly(_)) {
            self.table_h = self.est_h;
        }
    }

    /// Below compatibility mode 15 (measured in Word in modes 11, 12 and 14), a paragraph with Keep
    /// lines together whose full-width lines would reach a floating object (not a floating table)
    /// starts again beside it: its first line goes to the top of the first line that meets the
    /// object (or to the object's top, when that is inside the first line), the room above stays
    /// empty, and every line wraps around the object. An object whose top is at or above the
    /// paragraph's top wraps it in place, as in mode 15. Decided once, at the first row that
    /// meets an object (a new row is about to start at `self.top`).
    fn keep_lines_row(&mut self, pl: &ParaLayout) {
        if !self.keep_lines_open {
            return;
        }
        let lo = self.row_left(pl);
        let (top, h, hi) = (self.top, self.est_h, self.base_right);
        let Some(reach) = self.exclusions.iter().filter(|e| !e.table && e.intersects_row(top, h, h, lo, hi)).map(|e| e.top).reduce(f32::min) else {
            return;
        };
        self.keep_lines_open = false;
        let start = if self.lines.is_empty() { reach } else { top };
        if start > 0.0 {
            self.restart(start, |e| e.intersects_row(top, h, h, lo, hi));
        }
    }

    /// After the last line of a Keep-lines-together paragraph (see [`Breaker::keep_lines_row`])
    /// none of whose lines met an object: whether the last line's band with the space after
    /// reaches one. Then the paragraph starts again at that line's top, beside the object.
    fn keep_lines_end(&mut self) -> bool {
        if !self.keep_lines_open {
            return false;
        }
        self.keep_lines_open = false;
        let Some(last) = self.lines.last() else { return false };
        let (top, single) = (last.top, self.lines.len() == 1);
        let h = self.top - top + self.rp.space_after.max(0.0);
        let (lo, hi) = (self.rp.indent_left.min(self.first_left), self.base_right);
        let meets = |e: &Exclusion| !e.table && e.intersects_row(top, h, h, lo, hi);
        let Some(reach) = self.exclusions.iter().filter(|e| meets(e)).map(|e| e.top).reduce(f32::min) else { return false };
        let start = if single { reach.max(top) } else { top };
        if start <= 0.0 {
            return false;
        }
        self.restart(start, meets);
        true
    }

    /// Lay the paragraph out again from its first line at `start`, the wrap areas that `met`
    /// reaching up to it so that every line goes beside (or below) them.
    fn restart(&mut self, start: f32, met: impl Fn(&Exclusion) -> bool) {
        // Each area met is stretched up to `start` by a plain rectangle above it (its outline, if
        // any, stays measured from its own top).
        let mut areas = self.exclusions.to_vec();
        let above: Vec<Exclusion> = areas
            .iter()
            .filter(|e| !e.table && e.top > start && met(e))
            .map(|e| Exclusion { top: start, bottom: e.top, contour: None, ..e.clone() })
            .collect();
        areas.extend(above);
        self.exclusions = std::borrow::Cow::Owned(areas);
        self.lines.clear();
        self.label_shifts = [0.0; 2];
        self.first_x0 = None;
        self.i = 0;
        self.top = start;
        self.first = true;
        self.after_opening_break = false;
        self.row_rest.clear();
        self.row_first = 0;
        self.skipped = 0;
        self.wrapped_tab = None;
        self.wrap_to = None;
    }

    /// Whether the line being built starts at the first-line indent: the paragraph's first line,
    /// or the line after a page or column break that opens it.
    fn first_position(&self) -> bool {
        self.first || self.after_opening_break
    }

    /// The left edge of the row's first span: the indent, behind a drop cap on its lines.
    fn row_left(&self, pl: &ParaLayout) -> f32 {
        let lo = if self.first_position() { self.first_left } else { self.rp.indent_left };
        match pl.drop_cap {
            Some((_, dl, dw)) if dw > 0.0 && self.lines.len() < dl as usize => self.first_left.max(self.rp.indent_left) + dw,
            _ => lo,
        }
    }

    /// The next span of text: the rest of the row, else the first of the next row (flowing around
    /// floating objects: the spans beside them, or below them). Its left and right edges, and
    /// whether a floating object narrows it.
    fn next_span(&mut self, pl: &ParaLayout) -> (f32, f32, bool) {
        let narrowed = !self.row_rest.is_empty();
        if let Some((left, right)) = self.row_rest.pop_front() {
            return (left, right, narrowed);
        }
        let mut guard = 0;
        loop {
            let lo = self.row_left(pl);
            // A Top-and-Bottom object ending in the paragraph's space before (or reaching into
            // its first line) is a block the first line starts below, with that space before
            // laid out again under it (#7143). The band looks `space_before` above `self.top`
            // initially and after a Top-and-Bottom push, so a second Top-and-Bottom object
            // stacked below the first re-applies that space too (#8687), but not after a
            // side-wrapping push (`row_spans` or `skip_row`), where the span above `self.top` was
            // cleared past a side-wrapping object rather than laid out as space before (#8614).
            // An object above a gap that collapsing, contextual spacing or a page top removed
            // takes no room, while the part of a merged gap that was laid out still does.
            if self.first && self.space_band && self.space_before > 0.0 {
                let before = self.space_before;
                let band = (self.top - before, self.est_h + before, self.table_h + before);
                if let Some(below) = self
                    .exclusions
                    .iter()
                    .filter(|e| e.top_bottom && e.intersects_row(band.0, band.1, band.2, lo, self.base_right))
                    .map(|e| e.bottom)
                    .reduce(f32::max)
                    && below + before > self.top
                    && guard < 50
                {
                    self.top = below + before;
                    guard += 1;
                    continue;
                }
            }
            let row = (self.top, self.est_h, self.table_h);
            match row_spans(&self.exclusions, row, (lo, self.base_right), self.tight_indent, self.layout_2013)
                .map(|mut spans| (spans.pop_front(), spans))
            {
                Ok((Some((a, b)), rest)) => {
                    // Under Word 2003's indent rules a row can start left of the indent too.
                    let moved = if self.tight_indent { (a - lo).abs() > 0.01 } else { a > lo };
                    let narrowed = !rest.is_empty() || moved || b < self.base_right;
                    self.row_rest = rest;
                    self.row_first = self.lines.len();
                    return (a, b.max(a + MIN_LINE_WIDTH), narrowed);
                }
                Err(below) if below > self.top && guard < 50 => {
                    self.top = below;
                    self.space_band = false;
                    guard += 1;
                }
                Ok((None, _)) | Err(_) => {
                    self.row_first = self.lines.len();
                    return (lo, self.base_right.max(lo + MIN_LINE_WIDTH), narrowed);
                }
            }
        }
    }

    /// The start of a line: its span, and the list label if it is the first.
    fn begin_line(&mut self, pl: &mut ParaLayout) -> Scan {
        let row_lo = if self.first_position() { self.first_left } else { self.rp.indent_left };
        // A span that ends before the carried place is passed over: the text goes to the row's next
        // span. On the row's last one (spaces after the last tab can carry past its end) it starts at
        // the span's left instead of past the margin; not compared with Word.
        // A left tab that wrapped (see `Scan::tab`) goes to a stop its own span could not reach.
        // Beside a floating object a later span of the row can reach it, and that is where Word
        // puts the tab, so its text lands on the stop instead of at the object's far edge (#3409,
        // measured in Word for Windows in compatibility mode 15). The row's last span is taken
        // whether or not it reaches: the tab then takes no room there, as it does on a line
        // narrowed by nothing but the right indent.
        let want = self.wrap_to.take();
        let (beside, (left, right_edge, narrowed)) = loop {
            let beside = !self.row_rest.is_empty() && self.lines.len() > self.row_first;
            let span = self.next_span(pl);
            let passed = self.carry.is_some_and(|c| c >= span.1 - 0.01) || want.is_some_and(|pos| pos > span.1 + 0.01);
            if !(passed && !self.row_rest.is_empty()) {
                break (beside, span);
            }
        };
        let line_carry = self.carry.take();
        let x = if self.first {
            self.cell_decimal_start(right_edge, self.place_label(pl, left))
        } else {
            line_carry.filter(|c| *c < right_edge - 0.01).map_or(left, |c| c.max(left))
        };
        let kashida_room = if pl.kashida_after.is_empty() { 0.0 } else { super::kashida::reserve(self.rp.kashida) * (right_edge - left).max(0.0) };
        Scan {
            left,
            right_edge: right_edge - kashida_room,
            kashida_room,
            kashida: Vec::new(),
            row_lo,
            narrowed,
            beside,
            c0: self.i,
            line_start_x: x,
            x,
            xs: Vec::new(),
            leaders: Vec::new(),
            last_break: None,
            last_plain: None,
            word_from: left,
            space_from: left,
            word_space: 0.0,
            word_first_end: None,
            hyph_ok: self.hyph_limit == 0 || self.lines.iter().rev().take_while(|l| l.hyphen.is_some()).count() < self.hyph_limit,
            end: LineEnd::Para,
            j: self.i,
            pending_tab: None,
            decimal: None,
            shrink_tab: true,
            non_left_tabs: Vec::new(),
            space_w: 0.0,
            space_n: 0,
            lead_space_w: 0.0,
            single_space_room: 0.0,
            blocking_spaces: 0,
            space_run: (0, 0.0, false),
            text_seen: false,
            last_tab_set: false,
            rtf_after_tab: true,
            overflow: false,
            hanging_tab: None,
            skip: false,
            hang: None,
            punct_squeeze: None,
            punct_tried: false,
            line_carry,
            behind_float: None,
        }
    }

    /// Where a table cell paragraph with a lone decimal stop starts its first line: its text up to
    /// the decimal separator ends at the stop, as after a tab; never left of `x` (the indent, or
    /// after a label) nor so far right that the text passes `right_edge`.
    fn cell_decimal_start(&self, right_edge: f32, x: f32) -> f32 {
        match self.cell_decimal {
            Some((stop, width)) => (stop - width).min(right_edge - width).max(x),
            None => x,
        }
    }

    /// Place the label on the first line, `left` being the first-line indent. Returns where the
    /// text starts.
    fn place_label(&self, pl: &mut ParaLayout, left: f32) -> f32 {
        let Some(lab) = pl.label.as_mut() else { return left };
        // The number is aligned at the first-line indent: its left edge, centre or right edge.
        lab.x = match self.level.map(|l| l.align) {
            Some(Align::Center) => left - lab.width / 2.0,
            Some(Align::Right) => left - lab.width,
            _ => left,
        };
        let end = lab.x + lab.width;
        match self.level.map(|l| l.suffix).unwrap_or(LevelSuffix::Tab) {
            // An empty label (a "none" level with no text) that ends right at the left indent takes
            // no tab: the text starts there, as in Word (#4985), and not at the next stop.
            LevelSuffix::Tab if lab.width <= 0.01 && (end - self.rp.indent_left).abs() <= 0.01 => end,
            LevelSuffix::Tab => {
                let custom = self.numbering_tab_skips_indent.then(|| next_set_tab(end, &self.rp.tabs, None)).flatten();
                let t = custom.unwrap_or_else(|| next_tab(end, &self.rp.tabs, self.default_tab, self.hanging_at, self.tab_origin)).pos;
                // The level's own tab stop after the number, when it comes first. A paragraph
                // whose tabs clear a stop at that position (its style's or its own) doesn't use
                // it: the text goes to the next stop, as in Word.
                let cleared = |p: &f32| self.rp.tab_clears.iter().any(|c| (c - p).abs() <= 0.05);
                match self.level.and_then(|l| l.tab).filter(|p| p.is_finite() && *p > end + 0.01 && !cleared(p)) {
                    Some(p) if p < t => p,
                    _ => t,
                }
            }
            LevelSuffix::Space => end + pl.styles.get(lab.style as usize).map(|s| s.size * 0.25).unwrap_or(3.0),
            LevelSuffix::Nothing => end,
        }
    }

    /// The first word doesn't fit the span beside a floating object: try the row's next span,
    /// or the next row. A row with nothing on it moves down one row height at a time until it
    /// clears the first object that ends, so it lands up to a row height below that object.
    fn skip_row(&mut self, pl: &ParaLayout, sc: &Scan) {
        self.skipped += 1;
        if !self.row_rest.is_empty() {
            // The word goes on to the row's next span, still from the carried place.
            self.carry = sc.line_carry;
            return;
        }
        self.top = if self.lines.len() > self.row_first {
            self.top
                + even_row(
                    self.lines.get_mut(self.row_first..).unwrap_or_default(),
                    self.rp.text_alignment.unwrap_or_default(),
                    pl.drop_cap.map_or(0, |d| d.0),
                )
        } else {
            // Nothing on this row: every row above the first object that ends meets the same
            // objects (and maybe more), so the word fits none of them either. Take the whole
            // run of one-row steps at once. A floating table that ends first still lets the
            // text start right below it.
            self.space_band = false;
            match self
                .exclusions
                .iter()
                .filter(|e| e.intersects_row(self.top, self.est_h, self.table_h, sc.row_lo, self.base_right))
                .map(|e| (e.bottom, e.table))
                .reduce(|a, b| if b.0 < a.0 || (b.0 == a.0 && b.1) { b } else { a })
            {
                Some((bottom, true)) => bottom,
                Some((bottom, false)) => step_below(self.top, self.est_h, bottom),
                None => self.top + self.est_h,
            }
        };
    }

    /// Finish the line scanned: lay out its clusters, measure and align it, and add it.
    /// Returns how it ends.
    fn close_line(&mut self, pl: &mut ParaLayout, mut sc: Scan) -> LineEnd {
        if let Some(bx) = sc.behind_float.filter(|_| sc.end == LineEnd::Wrap) {
            self.carry = Some(sc.x.max(bx));
        }
        if sc.end == LineEnd::Para || sc.end == LineEnd::Wrap {
            let kern = if sc.end == LineEnd::Wrap && sc.j > sc.c0 { line_end_kern(pl, sc.j - 1) } else { 0.0 };
            let (xc, to_dot) = (sc.x - kern, sc.pending_to_dot(pl));
            resolve_tab(pl, &mut sc.pending_tab, &mut sc.xs, sc.c0, xc, &mut sc.x, to_dot);
        }
        if sc.j >= self.n && sc.end != LineEnd::Wrap && !matches!(sc.end, LineEnd::LineBreak | LineEnd::PageBreak | LineEnd::ColumnBreak) {
            sc.end = LineEnd::Para;
            self.mark_wraps = self.n > sc.c0 && sc.x > sc.right_edge + 0.01 && overflowing_ole_object_ends(pl, self.n);
        }
        let (c1, j, hyphen) = self.settle_clusters(pl, &mut sc);
        self.raise_after_advances(pl, (sc.c0, c1));
        let v = self.measure(pl, (sc.c0, c1));
        let shifts = self.text_shifts(pl, (sc.c0, c1), &v);
        self.align(pl, &mut sc, c1);
        let start = pl.clusters.get(sc.c0).map(|c| c.start).unwrap_or(pl.text_len);
        let stop = if c1 > sc.c0 { pl.clusters.get(c1 - 1).map(|c| c.end).unwrap_or(pl.text_len) } else { start };
        if self.first_x0.is_none() {
            self.first_x0 = sc.xs.first().copied();
        }
        let end = sc.end;
        let mut line = Line {
            top: self.top,
            height: v.height,
            baseline: v.baseline,
            text_asc: v.text_asc,
            text_desc: v.text_desc,
            band: v.band,
            hang: v.hang,
            c0: sc.c0,
            c1,
            xs: sc.xs,
            leaders: sc.leaders,
            end,
            start,
            stop,
            left: sc.left,
            right: sc.right_edge,
            hyphen,
            kashida: sc.kashida,
            beside: sc.beside,
            vis: Vec::new(),
            rtl: self.rtl_para,
            shifts,
        };
        if self.bidi {
            reorder_line(pl, &mut line, self.width);
        }
        self.lines.push(line);
        self.after_opening_break = self.opens_with_break && self.lines.len() == 1 && matches!(end, LineEnd::PageBreak | LineEnd::ColumnBreak);
        self.first = false;
        self.skipped = 0;
        self.i = j;
        end
    }

    /// ADVANCE fields' `\u` and `\d` moves: the text after the field, to the end of the line,
    /// is raised or lowered as by a character position (`w:position`), so the line grows on that
    /// side and the next line keeps its pitch below it (Word). Each line starts on the baseline
    /// again. A cluster laid out on another line before (a Keep-lines-together restart) gets its
    /// own style back first.
    fn raise_after_advances(&mut self, pl: &mut ParaLayout, (c0, c1): (usize, usize)) {
        if pl.advances.is_empty() {
            return;
        }
        let mut down = 0.0f32;
        for k in c0..c1 {
            if let Ok(i) = pl.advances.binary_search_by_key(&k, |a| a.0)
                && let Some((_, moves)) = pl.advances.get(i)
            {
                for m in moves {
                    if let crate::fields::AdvanceMove::Down(n) = m {
                        down = (down + n).clamp(-1584.0, 1584.0);
                    }
                }
            }
            let Some((style, kind)) = pl.clusters.get(k).map(|c| (c.style, c.kind)) else { continue };
            let orig = self.raised.iter().find(|r| r.0 == k).map_or(style, |r| r.1);
            let want = if down == 0.0 || kind == ClKind::Marker { orig } else { self.raised_style(pl, orig, -down) };
            if want != style {
                if !self.raised.iter().any(|r| r.0 == k) {
                    self.raised.push((k, style));
                }
                if let Some(c) = pl.clusters.get_mut(k) {
                    c.style = want;
                }
            }
        }
    }

    /// Style `style` raised by `raise` points more (negative: lowered), made once.
    fn raised_style(&mut self, pl: &mut ParaLayout, style: u32, raise: f32) -> u32 {
        if let Some(r) = self.raised_styles.iter().find(|r| r.0 == style && r.1 == raise.to_bits()) {
            return r.2;
        }
        let Some(mut st) = pl.styles.get(style as usize).cloned() else { return style };
        let Ok(new) = u32::try_from(pl.styles.len()) else { return style };
        let mut rc = (*st.rc).clone();
        rc.position += raise;
        st.rc = Arc::new(rc);
        st.shift += raise;
        pl.styles.push(st);
        self.raised_styles.push((style, raise.to_bits(), new));
        new
    }

    /// The line's clusters up to `c1` (at least one, so the paragraph progresses) with an x each
    /// and the line's end, a hyphen after the last if it wrapped at a hyphenation point. Returns
    /// the end of the clusters, where the next line starts and the hyphen.
    fn settle_clusters(&mut self, pl: &ParaLayout, sc: &mut Scan) -> (usize, usize, Option<(u32, u32, f32)>) {
        let (c0, n) = (sc.c0, self.n);
        let c1 = sc.j.max(c0);
        let (c1, j) = if c1 == c0 && c0 < n { (c0 + 1, c0 + 1) } else { (c1, sc.j) };
        while sc.xs.len() < c1 - c0 {
            let last = sc.xs.last().copied().unwrap_or(sc.line_start_x);
            let adv = pl.clusters.get(c0 + sc.xs.len().saturating_sub(1)).map(|c| c.adv).unwrap_or(0.0);
            sc.xs.push(if sc.xs.is_empty() { sc.line_start_x } else { last + adv });
        }
        sc.xs.truncate(c1 - c0);
        let hyphen = (sc.end == LineEnd::Wrap && c1 > c0 && pl.hyph_after.binary_search(&((c1 - 1) as u32)).is_ok())
            .then(|| pl.clusters.get(c1 - 1).map(|c| hyphen_glyph(pl, c.style, &mut self.hcache)))
            .flatten();
        let end_x = match (sc.xs.last(), c1.checked_sub(1).and_then(|k| pl.clusters.get(k).map(|c| (k, c)))) {
            (Some(lx), Some((k, c))) => lx + c.adv - line_end_kern(pl, k) + hyphen.map_or(0.0, |h| h.2),
            _ => sc.line_start_x,
        };
        sc.xs.push(end_x);
        (c1, j, hyphen)
    }

    /// The line's ascent and descent over its baseline from the clusters `c0..c1`, and the
    /// tallest picture on it (which sits on the baseline).
    fn extents(&self, pl: &ParaLayout, (c0, c1): (usize, usize)) -> Extents {
        let rp = &self.rp;
        let mut ex = Extents {
            asc: 0.0,
            desc: 0.0,
            obj_asc: 0.0,
            obj_desc: 0.0,
            text: false,
            font_asc: 0.0,
            font_desc: 0.0,
            unshifted_asc: 0.0,
            unshifted_desc: 0.0,
            unmarked_desc: 0.0,
            unroomed_asc: 0.0,
            single: 0.0,
        };
        let mut any = false;
        let dropped = pl.drop_cap.map_or(0, |d| d.0);
        for (k, c) in pl.clusters.get(c0..c1).into_iter().flatten().enumerate() {
            // Spaces and tabs never make a line taller, whatever their size: Word sizes a line by
            // its other characters (a line of only them takes the paragraph mark's), measured in
            // Word for Windows with 9 pt text and 11–20 pt tabs, spaces and ideographic spaces.
            // Floating and hidden drawings have no inline extent; their anchor font takes no height.
            let anchor = matches!(c.kind, ClKind::Object(_)) && c.adv == 0.0 && c.obj_h == 0.0;
            if matches!(c.kind, ClKind::Marker | ClKind::Space | ClKind::Tab) || anchor || c0 + k < dropped {
                continue;
            }
            let Some(st) = pl.styles.get(c.style as usize) else { continue };
            let object = if let ClKind::Object(o) = c.kind { Some(o) } else { None };
            let math = object.is_some_and(|o| pl.maths.iter().any(|(k, _)| *k == o));
            let check_box = object.is_some_and(|o| pl.check_boxes.contains(&o));
            // A picture sits on the baseline of its run (raised or lowered by its position):
            // the line keeps that font's ascent and descent, and grows to fit it.
            let (mut fa, mut fd) = (None, None);
            let mut plain = None;
            let mut unmarked = None;
            let mut unroomed = None;
            let (a, d) = if c.warichu {
                // 割注: its two half-size sub-lines sit in a normal line, which keeps the
                // run's full-size height (Word does not grow the line for them).
                (c.obj_h, c.obj_d)
            } else if check_box {
                // Word sizes a line by a legacy check box as by text of the box's size (measured
                // with Arial at 10 and 20 pt: a 20 pt box's line is 23 pt, times the spacing).
                // The box is drawn on the unshifted baseline, so the line still holds all of it.
                let (a, d) = st.line_extent();
                let k = if st.ascent > 0.0 { c.obj_h / st.ascent } else { 1.0 };
                ((a * k).max(c.obj_h), (d * k).max(c.obj_d))
            } else if object.is_some() && c.obj_h + c.obj_d > 0.0 {
                if math {
                    // Exact spacing keeps the run's baseline; tall math may overflow the
                    // fixed line box without moving adjacent text up by its denominator.
                    // Its font's height is the line's text height all the same.
                    (fa, fd) = (Some(st.ascent), Some(st.descent));
                    if matches!(rp.line_spacing, LineSpacing::Exactly(_)) { (st.ascent, st.descent) } else { (c.obj_h, c.obj_d) }
                } else {
                    ex.obj_asc = ex.obj_asc.max(c.obj_h);
                    // A lowered picture reaches below the baseline, with exact spacing no further
                    // than its height (the line's box is fixed; its baseline stays where it was).
                    let reach = if matches!(rp.line_spacing, LineSpacing::Exactly(_)) { c.obj_d.min(c.obj_h + c.obj_d) } else { c.obj_d };
                    ex.obj_desc = ex.obj_desc.max(reach);
                    (st.ascent, st.descent)
                }
            } else {
                // `obj_h` is set on text clusters only under ruby text and for EQ fields (with
                // `obj_d`), which the line grows to fit.
                let (a, d) = st.line_extent();
                let below = |d: f32| if c.obj_d > 0.0 { d.max(c.obj_d - st.shift) } else { d };
                let room = st.border_room();
                let (mut um, mut ur) = (below(d - st.mark_room_below() - room), a - room);
                // The multiple-spacing extra is the text's share without its raise or lowering.
                let (ua, ud) = st.unshifted_line_extent();
                let (mut ua, mut ud) = (ua.max(c.obj_h + st.shift), below(ud));
                let (mut a, mut d) = (a.max(c.obj_h + st.shift), below(d));
                // A cluster drawn in several faces (a field result mixing scripts, #2491) reaches
                // as far as its tallest face, as the same text in clusters of its own would.
                for fs in face_styles(pl, c0 + k) {
                    let (fa, fd) = fs.line_extent();
                    let room = fs.border_room();
                    (a, d) = (a.max(fa), d.max(fd));
                    (um, ur) = (um.max(fd - fs.mark_room_below() - room), ur.max(fa - room));
                    let (fua, fud) = fs.unshifted_line_extent();
                    (ua, ud) = (ua.max(fua), ud.max(fud));
                }
                (unmarked, unroomed, plain) = (Some(um), Some(ur), Some((ua, ud)));
                (a, d)
            };
            ex.asc = ex.asc.max(a);
            ex.desc = ex.desc.max(d);
            ex.unmarked_desc = ex.unmarked_desc.max(unmarked.unwrap_or(d));
            ex.unroomed_asc = ex.unroomed_asc.max(unroomed.unwrap_or(a));
            ex.font_asc = ex.font_asc.max(fa.unwrap_or(a));
            ex.font_desc = ex.font_desc.max(fd.unwrap_or(d));
            let (ua, ud) = plain.unwrap_or((fa.unwrap_or(a), fd.unwrap_or(d)));
            ex.unshifted_asc = ex.unshifted_asc.max(ua);
            ex.unshifted_desc = ex.unshifted_desc.max(ud);
            ex.single = ex.single.max(ua + ud);
            any = true;
            // Text needs its descent below the line; so do inline math (an object with its own
            // descent) and a check box. A line break ending the line is no text.
            ex.text |= math || check_box || !matches!(c.kind, ClKind::Object(_) | ClKind::LineBreak | ClKind::PageBreak | ClKind::ColumnBreak);
        }
        // A note separator's line is as tall as the larger of the separator's font and the
        // paragraph mark's (Word: a 1 pt separator under an 11 pt mark takes an 11 pt line, a
        // 20 pt mark a 20 pt one). On lines with text the mark doesn't count.
        let note_sep = pl.clusters.get(c0..c1).into_iter().flatten().any(|c| matches!(c.kind, ClKind::Object(o) if pl.note_seps.contains(&o)));
        if note_sep && let Some(st) = pl.styles.get(self.mark_style as usize) {
            ex.asc = ex.asc.max(st.ascent);
            ex.desc = ex.desc.max(st.descent);
            ex.unmarked_desc = ex.unmarked_desc.max(st.descent);
            ex.unroomed_asc = ex.unroomed_asc.max(st.ascent);
            ex.font_asc = ex.font_asc.max(st.ascent);
            ex.font_desc = ex.font_desc.max(st.descent);
            ex.unshifted_asc = ex.unshifted_asc.max(st.ascent);
            ex.unshifted_desc = ex.unshifted_desc.max(st.descent);
            any = true;
        }
        let mut mark_unshifted = None;
        if (!any || (ex.asc == 0.0 && ex.desc == 0.0))
            && let Some(st) = pl.styles.get(self.mark_style as usize)
        {
            // A raised or lowered mark moves its line's box like raised text.
            (ex.asc, ex.desc) = st.shifted(st.ascent, st.descent);
            ex.unmarked_desc = ex.desc;
            ex.unroomed_asc = ex.asc;
            mark_unshifted = Some((st.ascent, st.descent));
        }
        if !any || (ex.font_asc == 0.0 && ex.font_desc == 0.0) {
            (ex.font_asc, ex.font_desc) = (ex.asc, ex.desc);
            (ex.unshifted_asc, ex.unshifted_desc) = mark_unshifted.unwrap_or((ex.asc, ex.desc));
        }
        ex
    }

    /// The line's height, baseline and text extent.
    fn measure(&self, pl: &ParaLayout, range: (usize, usize)) -> Measure {
        let rp = &self.rp;
        let Extents {
            mut asc,
            mut desc,
            obj_asc,
            obj_desc,
            text,
            font_asc: bare_asc,
            font_desc: bare_desc,
            unshifted_asc,
            unshifted_desc,
            unmarked_desc,
            unroomed_asc,
            single,
        } = self.extents(pl, range);
        // Room for dots below the text and a run border's room above and below are added once:
        // multiple spacing doesn't scale them, as it doesn't scale the room for marks above (Word
        // measured at single spacing only).
        let mark_below = (desc - unmarked_desc).max(0.0) + (asc - unroomed_asc).max(0.0);
        let mut unshifted = unshifted_asc + unshifted_desc;
        let mut text_natural = asc + desc;
        // An inline equation taller than its text is sized like a picture beside text: with
        // multiple spacing at or above single the line takes the spacing's share of the text's
        // height only, not of the equation's (Word, measured with a 3x3 matrix at single, 1.15,
        // 1.5 and double spacing: 38.04 pt, then 0.15, 0.5 and 1 times the 13.8 pt text line more).
        let math_tall = matches!(rp.line_spacing, LineSpacing::Multiple(m) if m >= 1.0) && bare_asc + bare_desc < text_natural;
        if math_tall {
            text_natural = bare_asc + bare_desc;
        }
        let font_desc = desc;
        desc = desc.max(obj_desc);
        let (text_asc, text_desc) = (asc.max(obj_asc), desc);
        // With multiple spacing a line of only pictures (and spaces) is as tall as they reach,
        // raised or lowered, and never less than its font's height, a list label's font counting
        // too: they end at its bottom, and the spacing adds its share of the font's height. Beside
        // text they take the text's ascent and descent too, each only where it reaches further.
        // Word, measured with Arial at 10 and 20 pt, single, 1.15 and 1.5 spacing: a 30 pt picture
        // alone takes 30, 30 + 0.15 and 30 + 0.5 times the font's height, lowered 10 or 30 pt or
        // not; raised 10 pt, 10 more; a 6 pt one, the font's height; beside text and lowered
        // 10 pt, 30. Not on a line lowered further than the picture's height, which layout limits
        // to that height where Word's line keeps growing.
        let spacing = if let LineSpacing::Multiple(m) = rp.line_spacing { Some(m) } else { None };
        let pictures_alone = !text && obj_asc + obj_desc > 0.0 && spacing.is_some();
        // With at-least spacing (no document grid) a line of only pictures is as tall as they
        // reach or the minimum, whichever is more; the font's ascent, descent and height do not
        // count, and the pictures end at the line's bottom. Word, measured with Arial at 10 and
        // 20 pt: at least 12, a 400 pt picture alone, 400 (both sizes); a 6 pt one, 12, the
        // picture 6-12 below the top; a 20 pt one at Arial 20, 20. At least 30: a 20 pt picture,
        // 30, the picture 10-30 below the top; a 29 pt one, 30. Beside text, a 400 pt picture
        // takes the text's descent too (402.1 at Arial 10). Word for Mac 16.114.4, Georgia 11 pt
        // at least 12 pt: an 80 pt picture alone takes 80 pt, not 80 plus the font's 2.4 pt
        // descent. Lowered pictures and a list label were not measured: they follow the
        // multiple-spacing rule above.
        let least_alone = !text && obj_asc + obj_desc > 0.0 && self.grid.is_none() && matches!(rp.line_spacing, LineSpacing::AtLeast(_));
        // The leading of a line of only pictures is the paragraph mark's natural height, whatever
        // the pictures' own runs' size (Word for Mac 16.93, measured: a 2 cm picture at double
        // spacing in a 20 pt run before an 8 pt mark takes 9.2 pt below it).
        let mut mark_desc = font_desc;
        if pictures_alone
            && self.grid.is_none()
            && let Some(st) = pl.styles.get(self.mark_style as usize)
        {
            text_natural = st.ascent + st.descent;
            unshifted = text_natural;
            asc = st.ascent;
            mark_desc = st.descent;
        }
        let below = if pictures_alone { obj_desc } else { desc };
        let text_pictures = if pictures_alone {
            obj_asc + obj_desc
        } else if obj_asc > asc || obj_desc > font_desc || math_tall {
            asc.max(obj_asc) + desc
        } else {
            0.0
        };
        // The list label is on the first line, or on the second when the paragraph opens with a
        // page break (`ParaLayout::label_line`): a first line holding only the break hands it on.
        let break_only = |c0: usize, c1: usize| {
            pl.clusters.get(c0..c1).is_some_and(|cs| {
                cs.iter().any(|c| matches!(c.kind, ClKind::PageBreak)) && cs.iter().all(|c| matches!(c.kind, ClKind::PageBreak | ClKind::Marker))
            })
        };
        let label_here = (self.first && !break_only(range.0, range.1))
            || (self.lines.len() == 1 && self.lines.first().is_some_and(|l| l.end == LineEnd::PageBreak && break_only(l.c0, l.c1)));
        let mut label_extra = 0.0;
        let mut label_floor = false;
        if label_here && let Some(lab) = &pl.label {
            if !matches!(rp.line_spacing, LineSpacing::Exactly(_)) {
                // Automatic/minimum spacing keeps text descent. Only the label's ascent
                // overflow adds room, unscaled by the automatic spacing multiplier.
                label_extra = (lab.ascent - asc).max(0.0);
                asc = asc.max(lab.ascent);
                if pictures_alone || least_alone {
                    let styles = lab.runs.iter().filter_map(|r| pl.styles.get(r.style as usize));
                    let (a, d) = styles.fold((asc, mark_desc), |(a, d), st| (a.max(st.ascent), d.max(st.descent)));
                    text_natural = a + d;
                    unshifted = text_natural;
                    label_extra = 0.0;
                    label_floor = true;
                }
            } else {
                for st in lab.runs.iter().filter_map(|r| pl.styles.get(r.style as usize)) {
                    asc = asc.max(st.ascent);
                    desc = desc.max(st.descent);
                }
            }
        }
        // Keep the picture floor independent of list-label metrics.
        let natural = asc + desc;
        let pictures = if obj_asc > asc { obj_asc + desc } else { 0.0 };
        // Document grid: the line takes whole line pitches, its text centred in them.
        let grid = self.grid.as_ref();
        // `centred` is the height the text is centred in, at the bottom of the line: on a grid an
        // at-least line taller than the text's grid box puts the extra above the box (Word-measured).
        let (height, centred) = match (rp.line_spacing, grid) {
            (LineSpacing::Multiple(m), Some(g)) => {
                let h = g.multiple_height(natural, m).max(g.snap_height(pictures));
                (h, Some(h))
            }
            (LineSpacing::AtLeast(v), Some(g)) => {
                let grid_box = g.snap_height(natural.max(pictures));
                (grid_box.max(v), Some(grid_box))
            }
            (LineSpacing::Multiple(m), None) => {
                // Position grows the single-spacing box once, and so does the room for dots below
                // the text; only the rest of the text gets the extra spacing. Below single
                // spacing the text without the dots' room is compressed.
                // The extra is a multiple of the tallest of the line's runs, not of the line: a
                // line mixing fonts is as much taller as its runs' extents make it, once (Word for
                // Mac and Windows: 10 pt Times New Roman with 10 pt Courier New at 1.5 and double
                // spacing).
                let scaled = text_natural - mark_below;
                let leading = if single > 0.0 && !pictures_alone && !label_floor { single.min(unshifted) } else { unshifted };
                let extra = (m - 1.0).max(0.0) * (leading - mark_below).max(0.0);
                ((scaled * m.min(1.0) + mark_below + extra + label_extra).max(text_pictures + extra), None)
            }
            // A list label's font is a floor, as with multiple spacing (unmeasured for at-least).
            (LineSpacing::AtLeast(v), None) if least_alone => ((obj_asc + obj_desc).max(v).max(if label_floor { text_natural } else { 0.0 }), None),
            (LineSpacing::AtLeast(v), None) => (natural.max(text_pictures).max(v), None),
            (LineSpacing::Exactly(v), _) => (v, None),
        };
        let baseline = if let Some(grid_box) = centred {
            let up = asc.max(obj_asc);
            self.top + (height - grid_box).max(0.0) + ((grid_box - up - desc) / 2.0).max(0.0) + up
        } else if least_alone {
            self.top + height - obj_desc
        } else if let Some(m) = spacing.filter(|_| pictures_alone) {
            self.top + (text_natural * m.min(1.0) - text_pictures).max(0.0) + obj_asc
        } else if matches!(rp.line_spacing, LineSpacing::Exactly(_)) && exact_as_text(text, (obj_asc, obj_desc), asc) {
            // An exact line with text, or an empty one (a paragraph mark alone), keeps its baseline
            // where text alone puts it; a taller picture beside the text is cut off at the line's
            // top (Word for Mac: a 50pt picture and text in a 30pt exact line, baseline 24pt down).
            // So does a line of only pictures taller than the text (Word 365 probes on #1172: a
            // 100pt picture alone 32pt above the bottom of an exactly 160pt line, 2.4pt at 12pt).
            self.top + baseline_offset(rp.line_spacing, asc, height, below)
        } else if matches!(rp.line_spacing, LineSpacing::Exactly(_)) {
            // An exact line of only pictures no taller than the text keeps them standing on the
            // font's descent above the line's bottom (not measured against Word).
            self.top + height - below
        } else {
            self.top + baseline_offset(rp.line_spacing, asc, height, below).max(obj_asc.min(height - below))
        };
        // Under multiple spacing above single the text sits at the top of the line (the baseline
        // is the ascent down) and a highlight fills only the height the line has at single
        // spacing, the extra space below staying unfilled (Word, measured with Times New Roman at
        // 1.5, double and 3 times: the same band as single spacing). Not on a document grid.
        let band = match (rp.line_spacing, grid) {
            (LineSpacing::Multiple(m), None) if m > 1.0 && !pictures_alone => Some((text_natural + label_extra).max(text_pictures)),
            _ => None,
        };
        // The room below the text the line's extra leading leaves (under a line of only pictures,
        // below the pictures' own descent): multiple spacing only, and not on a document grid,
        // where the text is centred in its pitches (no evidence that the slack may hang).
        let hang = leading_room(self.top + height - baseline, if pictures_alone { obj_desc } else { desc }, centred.is_none() && spacing.is_some());
        Measure { height, baseline, text_asc, text_desc, band, hang }
    }

    /// Each cluster's baseline shift under the paragraph's `w:textAlignment` (ECMA-376 §17.3.1.39),
    /// for the clusters `c0..c1` of a line measured as `v`. A character's box runs from its ascent
    /// above its baseline to its descent below it (a picture's rises its height from the baseline).
    /// `Top` puts each box's top on the line's top, `Bottom` its bottom on the line's bottom, and
    /// `Center` its middle on the line's middle. Empty when the characters stay on the baseline.
    fn text_shifts(&self, pl: &ParaLayout, (c0, c1): (usize, usize), v: &Measure) -> Vec<f32> {
        let align = self.rp.text_alignment.unwrap_or_default();
        if matches!(align, TextAlignment::Auto | TextAlignment::Baseline) {
            return Vec::new();
        }
        let base = v.baseline - self.top;
        let dropped = pl.drop_cap.map_or(0, |d| d.0);
        let clusters = pl.clusters.get(c0..c1).unwrap_or_default();
        clusters
            .iter()
            .enumerate()
            .map(|(k, c)| {
                // A drop cap is placed by its own rules; a cluster without a style has no box.
                let Some(st) = pl.styles.get(c.style as usize) else { return 0.0 };
                if c0 + k < dropped {
                    return 0.0;
                }
                let (a, d) = if matches!(c.kind, ClKind::Object(_)) && (c.obj_h > 0.0 || c.obj_d > 0.0) {
                    (c.obj_h, c.obj_d)
                } else {
                    let (a, d) = face_styles(pl, c0 + k).map(StyleRun::line_extent).fold(st.line_extent(), |(a, d), (fa, fd)| (a.max(fa), d.max(fd)));
                    (a.max(c.obj_h + st.shift), d)
                };
                let at = match align {
                    TextAlignment::Top => a,
                    TextAlignment::Bottom => v.height - d,
                    TextAlignment::Center => (v.height - a - d) / 2.0 + a,
                    TextAlignment::Auto | TextAlignment::Baseline => base,
                };
                at - base
            })
            .collect()
    }

    /// Alignment / justification of the line (trailing spaces hang).
    fn align(&mut self, pl: &mut ParaLayout, sc: &mut Scan, c1: usize) {
        let rp = &self.rp;
        let c0 = sc.c0;
        // The room kept for kashida while breaking is the line's again.
        sc.right_edge += std::mem::take(&mut sc.kashida_room);
        // A mark hanging past the margin (`w:overflowPunct`) is no part of the line's content; a
        // break before it (a hyphenation point) leaves it to the next line.
        let hang = sc.hang.filter(|h| *h >= c0 && *h < c1);
        // The text the punctuation squeeze brought on is on the line: its marks give up the overrun.
        let squeezed =
            sc.punct_squeeze.filter(|s| s.2 < c1).is_some_and(|(overrun, from, _)| squeeze_marks(pl, self.text, &mut sc.xs, (c0, c1, from), overrun));
        let content_end = content_end(pl, sc, c1, hang);
        let slack = if squeezed { (sc.right_edge - content_end).max(0.0) } else { sc.right_edge - content_end };
        let last_tab = (c0..c1).rev().find(|k| pl.clusters.get(*k).is_some_and(|c| c.kind == ClKind::Tab));
        let align_from = last_tab.map(|k| k + 1).unwrap_or(c0);
        let display = pl.displays.iter().find(|(ci, _)| *ci >= c0 && *ci < c1).map(|d| d.1);
        let shift = match (display, rp.align) {
            (Some(MathJc::Left), _) => 0.0,
            (Some(MathJc::Right), _) => slack,
            (Some(_), _) => slack / 2.0,
            (None, Align::Center) => slack / 2.0,
            (None, Align::Right) => slack,
            _ => 0.0,
        };
        if shift > 0.0 && slack > 0.0 {
            // Ordinary tabs move with paragraph alignment; positional tabs keep their anchors.
            let whole_line = display.is_none() && pl.label.is_none() && !self.rtl_para && !pl.ptabs.iter().any(|(ci, ..)| *ci >= c0 && *ci < c1);
            let shift_from = if whole_line { c0 } else { align_from };
            for v in sc.xs.iter_mut().skip(shift_from - c0) {
                *v += shift;
            }
            // After a tab the label stays, as the text before the tab does.
            if last_tab.is_none()
                && let Some(label_shift) = self.label_shifts.get_mut(self.lines.len())
            {
                *label_shift = shift;
            }
        }
        // A line ending in a manual line break is stretched too, unless `doNotExpandShiftReturn` says not to.
        let stretch_end = sc.end == LineEnd::Wrap || (sc.end == LineEnd::LineBreak && self.expand_break);
        let justify = display.is_none() && ((rp.align == Align::Justify && stretch_end) || rp.align == Align::Distribute);
        // A line that only fits with shrunk spaces is shrunk, the last line of the paragraph too.
        // The RTF squeeze takes only the spaces after the line's last tab (counted from there).
        let rtf_squeeze = self.rtf_squeeze && sc.blocking_spaces == 0 && sc.rtf_after_tab && sc.pending_tab.is_none();
        // Word 2013+ shrinks only after a final left/default tab; other tab anchors use
        // unshrunk widths and must not move.
        let can_shrink_tab = last_tab.is_none_or(|k| !sc.non_left_tabs.contains(&k));
        let shrink = display.is_none() && ((self.shrink_spaces && can_shrink_tab) || rtf_squeeze) && slack < 0.0;
        if display.is_none() && self.wp_squeeze && slack < 0.0 {
            let room = wp_line_room(sc.left, sc.right_edge);
            wp_squeeze_line(pl, &mut sc.xs, (c0, c1, align_from), (content_end, slack), room);
        } else if shrink {
            let cap = if rtf_squeeze { RTF_MAX_SPACE_SHRINK } else { MAX_SPACE_SHRINK };
            if let Some(xs) = sc.xs.get_mut(align_from - c0..) {
                let rooms = rtf_squeeze.then_some(self.space_rooms.as_slice());
                shrink_line_spaces(pl, xs, (align_from, c1), (content_end, slack), cap, rtf_squeeze, rooms);
            }
        } else if justify && slack > 0.0 && rp.align == Align::Justify && !pl.kashida_after.is_empty() {
            sc.kashida = super::kashida::justify(pl, &mut sc.xs, (c0, c1), slack);
            if sc.kashida.is_empty() {
                justify_line(pl, &mut sc.xs, (c0, c1, align_from), (content_end, slack), (false, hang), self.cjk_space_gap);
            }
        } else if justify && slack > 0.0 {
            justify_line(pl, &mut sc.xs, (c0, c1, align_from), (content_end, slack), (rp.align == Align::Distribute, hang), self.cjk_space_gap);
        }
    }

    /// After a line: whether the paragraph is done. Else the next line starts, below the row
    /// when the line ends it.
    fn next_line(&mut self, pl: &ParaLayout, end: LineEnd) -> bool {
        // Text that wrapped continues on the row's far side; anything else ends the row.
        if end != LineEnd::Wrap || self.i >= self.n {
            self.row_rest.clear();
        }
        if self.row_rest.is_empty() {
            self.top += even_row(
                self.lines.get_mut(self.row_first..).unwrap_or_default(),
                self.rp.text_alignment.unwrap_or_default(),
                pl.drop_cap.map_or(0, |d| d.0),
            );
        }
        if self.i >= self.n {
            // A paragraph ending with a line break gets an empty last line, as does one ending
            // with an embedded object past the right edge.
            if matches!(end, LineEnd::LineBreak | LineEnd::PageBreak | LineEnd::ColumnBreak) || (end == LineEnd::Para && self.mark_wraps) {
                self.empty_last_line(pl);
            }
            return true;
        }
        self.lines.len() > 200_000
    }

    fn empty_last_line(&mut self, pl: &ParaLayout) {
        let rp = &self.rp;
        let grid = self.grid.as_ref();
        let (asc, desc) = pl.styles.get(self.mark_style as usize).map(|s| s.shifted(s.ascent, s.descent)).unwrap_or((10.0, 3.0));
        let natural = asc + desc;
        let h = match (rp.line_spacing, grid) {
            (LineSpacing::Multiple(m), Some(g)) => g.multiple_height(natural, m),
            (LineSpacing::AtLeast(v), Some(g)) => g.snap_height(natural).max(v),
            (LineSpacing::Multiple(m), None) => natural * m,
            (LineSpacing::AtLeast(v), None) => natural.max(v),
            (LineSpacing::Exactly(v), _) => v,
        };
        // The empty line's caret follows the alignment, as an empty paragraph's does.
        let slack = (self.base_right - rp.indent_left).max(0.0);
        let shift = match rp.align {
            Align::Center => slack / 2.0,
            Align::Right => slack,
            _ => 0.0,
        };
        let (width, x0) = (self.width, rp.indent_left);
        let (x0, left, right) = if self.rtl_para { (width - x0, width - self.base_right, width - x0) } else { (x0, x0, self.base_right) };
        // An exact line ignores the grid (`measure`): 0.8 down, as the line before the break.
        let baseline = self.top
            + if grid.is_some() && !matches!(rp.line_spacing, LineSpacing::Exactly(_)) {
                h - desc
            } else {
                baseline_offset(rp.line_spacing, asc, h, desc)
            };
        let multiple = matches!(rp.line_spacing, LineSpacing::Multiple(_)) && grid.is_none();
        self.lines.push(Line {
            top: self.top,
            height: h,
            baseline,
            text_asc: asc,
            text_desc: desc,
            band: match (rp.line_spacing, grid) {
                (LineSpacing::Multiple(m), None) if m > 1.0 => Some(natural),
                _ => None,
            },
            hang: leading_room(self.top + h - baseline, desc, multiple),
            c0: self.n,
            c1: self.n,
            xs: vec![if self.rtl_para { x0 - shift } else { x0 + shift }],
            leaders: Vec::new(),
            end: LineEnd::Para,
            start: pl.text_len,
            stop: pl.text_len,
            left,
            right,
            hyphen: None,
            kashida: Vec::new(),
            beside: false,
            vis: Vec::new(),
            rtl: self.rtl_para,
            shifts: Vec::new(),
        });
        self.top += h;
    }

    /// Hang the drop cap from the first line's caps down to line N's baseline, left of the text.
    fn hang_drop_cap(&mut self, pl: &mut ParaLayout) {
        let rp = &self.rp;
        let lines = &self.lines;
        let Some((nc, dl, dw)) = pl.drop_cap else { return };
        let (Some(l0), Some(ln)) = (lines.first(), lines.get((dl as usize).min(lines.len()).saturating_sub(1))) else { return };
        let short = lines.len() < dl as usize;
        let dy = if short { (dl as f32 - 1.0) * l0.height } else { ln.baseline - l0.baseline };
        let lead = self.first_x0.unwrap_or(0.0) - self.first_left.max(rp.indent_left);
        // In margin, the letter's right edge stays the distance left of the text column (or of a
        // hanging first line), whatever the alignment or first-line indent: always in the margin.
        let edge = self.first_left.min(rp.indent_left);
        let in_margin = (self.first_x0.unwrap_or(0.0) - edge).max(0.0) + pl.drop_cap_w + rp.drop_cap_distance;
        let dx = if rp.drop_cap_margin { in_margin } else { dw.min(lead) };
        // Toward the start edge: left, or right (and from the letter's right edge) when mirrored.
        let dx = if self.rtl_para { pl.drop_cap_w - dx } else { dx };
        if short {
            self.top = self.top.max(l0.top + l0.height * dl as f32);
        }
        for c in pl.clusters.get(..nc).unwrap_or(&[]).to_vec() {
            for g in pl.glyphs.get_mut(c.g0 as usize..c.g1 as usize).into_iter().flatten() {
                g.dy -= dy;
                g.dx -= dx;
            }
        }
    }

    /// Store the lines and the paragraph's height, and move the label into place.
    fn finish(mut self, pl: &mut ParaLayout) {
        self.hang_drop_cap(pl);
        pl.height = self.top;
        pl.col_width = self.width;
        pl.lines = std::mem::take(&mut self.lines);
        let label_shift = self.label_shifts.get(pl.label_line()).copied().unwrap_or(0.0);
        if let Some(lab) = pl.label.as_mut() {
            lab.x += label_shift;
            if self.rtl_para {
                lab.x = self.width - lab.x - lab.width;
            }
        }
    }
}

/// A line's ascent and descent over the baseline, and the tallest picture on it.
struct Extents {
    asc: f32,
    desc: f32,
    obj_asc: f32,
    /// How far its lowest picture reaches below the baseline.
    obj_desc: f32,
    /// Whether the line holds text besides its pictures (spaces and tabs don't count).
    text: bool,
    /// The ascent and descent without inline equations' own extents (their runs' font instead).
    font_asc: f32,
    font_desc: f32,
    /// Text extents without `w:position`, retaining script sizing and emphasis marks.
    unshifted_asc: f32,
    unshifted_desc: f32,
    /// The descent without the room dots below the text and a run border add
    /// (`StyleRun::mark_room_below`, `StyleRun::border_room`).
    unmarked_desc: f32,
    /// The ascent without a run border's room (`StyleRun::border_room`).
    unroomed_asc: f32,
    /// The tallest of its runs' own heights (ascent plus descent, without `w:position`): the
    /// multiple's leading.
    single: f32,
}

/// A line's height and baseline, and the extent of its text.
struct Measure {
    height: f32,
    baseline: f32,
    text_asc: f32,
    text_desc: f32,
    /// The line's single-spacing height when multiple spacing made it taller (see `Line::band`).
    band: Option<f32>,
    /// How far the leading below the text may hang past the page bottom ([`Line::hang`]).
    hang: f32,
}

/// How far a single space in `st` may shrink in the RTF / Compress punctuation squeeze: half a
/// space in a fixed-pitch font; in a proportional one down to half the font's average character
/// width (OS/2 `xAvgCharWidth`) when `proportional` squeezing is on, else the line doesn't
/// squeeze. A metric twin drawn for Times New Roman or Arial uses Word's average of the requested
/// font: the twins store a wider one, which would leave no room where Word has some. A
/// proportional face without an average has no room.
fn style_space_room(st: &super::model::StyleRun, proportional: bool) -> SpaceRoom {
    if st.face.is_fixed_pitch() {
        return SpaceRoom::Half;
    }
    if !proportional {
        return SpaceRoom::Blocks;
    }
    let avg_em = wordcraft_fonts::twin_avg_char_width_em(&st.rc.font, &st.face.family).or_else(|| st.face.avg_char_width_em());
    let scale = if st.rc.scale.is_finite() && st.rc.scale > 0.0 { st.rc.scale / 100.0 } else { 1.0 };
    match avg_em {
        Some(em) if em.is_finite() && st.size.is_finite() => SpaceRoom::Average(em * st.size * scale),
        _ => SpaceRoom::Average(f32::INFINITY),
    }
}

/// Where the line's content ends: trailing spaces and markers hang, and so does the punctuation
/// mark at `hang` that `w:overflowPunct` lets past the margin (the line's last cluster).
fn content_end(pl: &ParaLayout, sc: &Scan, c1: usize, hang: Option<usize>) -> f32 {
    let (mut content_end, c1) = match hang.and_then(|h| sc.xs.get(h - sc.c0).map(|x| (*x, h))) {
        Some((x, h)) => (x, h),
        None => (sc.xs.last().copied().unwrap_or(sc.line_start_x), c1),
    };
    for k in (sc.c0..c1).rev() {
        match pl.clusters.get(k).map(|c| c.kind) {
            Some(ClKind::Space) | Some(ClKind::Marker) | Some(ClKind::LineBreak) | Some(ClKind::PageBreak) | Some(ClKind::ColumnBreak) => {
                content_end = sc.xs.get(k - sc.c0).copied().unwrap_or(content_end);
            }
            _ => {
                // The automatic space after the line's last character goes with the wrap.
                content_end -= pl.auto_space_after(k);
                break;
            }
        }
    }
    content_end
}

/// Full-width closing marks: they give up their right half when squeezed.
const CLOSING_MARKS: &str = "、。，．；：）〕］｝〉》」』】”’";

/// A full-width closing mark directly followed by another one (`，。`) loses its right half, in
/// every Compress punctuation setting and compatibility mode (Word-measured, justified). The
/// second mark keeps its advance. A halved mark is no longer full-width, so the Compress
/// punctuation squeeze ([`squeezable_mark`]) leaves it alone. Full-width: as wide as an
/// ideograph in the same style in the paragraph, else as the font size (`size_of`).
pub(super) fn halve_adjacent_closing_marks(clusters: &mut [Cluster], text: &str, size_of: impl Fn(u32) -> Option<f32>) {
    let first = |c: &Cluster| text.get(c.start..c.end).and_then(|s| s.chars().next());
    // The first ideograph's advance per style, found in one pass.
    let mut ideograph: Vec<Option<f32>> = Vec::new();
    for n in clusters.iter() {
        if n.kind == ClKind::Text && first(n).is_some_and(|ch| matches!(ch as u32, 0x4E00..=0x9FFF)) {
            let i = n.style as usize;
            if ideograph.len() <= i {
                ideograph.resize(i + 1, None);
            }
            if let Some(slot) = ideograph.get_mut(i) {
                slot.get_or_insert(n.adv);
            }
        }
    }
    let full = |style: u32| ideograph.get(style as usize).copied().flatten().or_else(|| size_of(style));
    let closing = |c: &Cluster| {
        c.kind == ClKind::Text
            && text.get(c.start..c.end).is_some_and(|s| s.chars().count() == 1 && s.chars().next().is_some_and(|ch| CLOSING_MARKS.contains(ch)))
            && full(c.style).is_some_and(|w| w > 0.0 && c.adv >= w * 0.9)
    };
    // Walk backwards, remembering whether the next character is a full-width closing mark.
    // Zero-width markers (bookmarks, hidden text) don't count as the next character.
    let mut next_closing = false;
    for c in clusters.iter_mut().rev() {
        if c.kind == ClKind::Marker && c.adv == 0.0 {
            continue;
        }
        let is_closing = closing(c);
        if is_closing && next_closing {
            c.adv /= 2.0;
        }
        next_closing = is_closing;
    }
}

/// Compress punctuation: whether the cluster `k` on the line starting at cluster `c0` is a
/// full-width mark that may give up half its advance, and how much that is. A closing mark (`，。）”`)
/// gives up its right half, an opening one (`（“`) its left half, which is the room before it: not
/// at the line's start. `？！` and ideographs don't squeeze, nor marks tagged with an East Asian
/// language other than Chinese or Japanese. True for opening marks.
fn squeezable_mark(pl: &ParaLayout, text: &str, c0: usize, k: usize) -> Option<(bool, f32)> {
    const OPENING: &str = "（〔［｛〈《「『【“‘";
    let c = pl.clusters.get(k)?;
    if c.kind != ClKind::Text {
        return None;
    }
    let ch = text.get(c.start..c.end)?.chars().next()?;
    let opening = OPENING.contains(ch);
    if !(opening || CLOSING_MARKS.contains(ch)) || (opening && k == c0) {
        return None;
    }
    // Word squeezes only Chinese or Japanese text (`w:lang w:eastAsia`, primary subtag `zh` or
    // `ja`); an English-, French- or Korean-tagged mark keeps its advance (Word-measured). Text
    // with no East Asian language squeezes.
    if let Some(lang) = pl.styles.get(c.style as usize).and_then(|s| s.langs.east_asian.as_deref()) {
        let primary = lang.split(['-', '_']).next().unwrap_or(lang);
        if !(primary.eq_ignore_ascii_case("zh") || primary.eq_ignore_ascii_case("ja")) {
            return None;
        }
    }
    // Full-width: as wide as an ideograph in the same style on the line (1 em in the usual CJK
    // fonts), else as the font size.
    let ideograph = |n: &Cluster| {
        n.style == c.style
            && n.kind == ClKind::Text
            && text.get(n.start..n.end).and_then(|s| s.chars().next()).is_some_and(|ch| matches!(ch as u32, 0x4E00..=0x9FFF))
    };
    let full = match pl.clusters.iter().skip(c0).take(k.saturating_sub(c0) + 64).find(|n| ideograph(n)) {
        Some(n) => n.adv,
        None => pl.styles.get(c.style as usize)?.size,
    };
    (full > 0.0 && c.adv >= full * 0.9).then_some((opening, c.adv / 2.0))
}

/// Compress punctuation: the line's full-width marks before cluster `from` give up `overrun`
/// between them, evenly (each at most half its advance): what comes after a closing mark moves
/// left, and an opening mark moves left itself. False when the line has no such mark.
fn squeeze_marks(pl: &ParaLayout, text: &str, xs: &mut [f32], (c0, c1, from): (usize, usize, usize), overrun: f32) -> bool {
    let marks = (c0..from.min(c1)).filter(|k| squeezable_mark(pl, text, c0, *k).is_some()).count();
    if marks == 0 {
        return false;
    }
    let per = overrun / marks as f32;
    let mut moved = 0.0;
    // `xs` ends with where the line's content ends, which moves too.
    for (q, v) in xs.iter_mut().enumerate() {
        let k = c0 + q;
        let mark = if k < from && k < c1 { squeezable_mark(pl, text, c0, k) } else { None };
        if let Some((true, half)) = mark {
            moved += per.min(half);
        }
        *v -= moved;
        if let Some((false, half)) = mark {
            moved += per.min(half);
        }
    }
    true
}

/// Stretch the line to its right edge: its spaces widen by `slack` between them, or all its
/// clusters by an equal share when `distribute`. With East Asian text on the line the gaps between
/// consecutive East Asian characters widen too, each by half a space's share (Word-measured: a
/// line of ideographs ends at the margin; below compatibility mode 15, `cjk_space_gap`, the gap
/// between an East Asian character and a space after it widens as well). A line with no spaces
/// is spread between all its characters when it has East Asian text, else left as it is.
/// A punctuation mark hanging past the margin at `hang` takes no share: it follows the character
/// before it.
fn justify_line(
    pl: &ParaLayout,
    xs: &mut [f32],
    (c0, c1, align_from): (usize, usize, usize),
    (content_end, slack): (f32, f32),
    (distribute, hang): (bool, Option<usize>),
    cjk_space_gap: bool,
) {
    // Spaces before the line's first character (after the last tab) keep their width, as in Word:
    // text indented with spaces stays where the spaces put it. Zero-width markers (a bookmark,
    // hidden text), floating objects' anchors and the break a line ends with don't count as a
    // character.
    let blank = |k: usize| pl.clusters.get(k).is_some_and(leading_blank);
    let text_from = (align_from..c1).find(|k| !blank(*k)).unwrap_or(c1);
    // The gaps are between the first and last characters: spaces hanging at the line's end take
    // none, so the last character reaches the margin; nor does a punctuation mark hanging past it.
    let text_to = (text_from..hang.unwrap_or(c1)).rev().find(|k| !blank(*k)).map_or(text_from, |k| k + 1);
    // Spaces inside the content.
    let spaces: Vec<usize> = (text_from..c1)
        .filter(|k| pl.clusters.get(*k).is_some_and(|c| c.kind == ClKind::Space) && xs.get(k - c0).copied().unwrap_or(f32::MAX) < content_end - 0.01)
        .collect();
    let east_asian = |k: usize| u32::try_from(k).is_ok_and(|k| pl.east_asian.binary_search(&k).is_ok());
    let spread_all = !distribute && spaces.is_empty() && text_to >= text_from + 2 && (text_from..text_to).any(east_asian);
    if distribute || spread_all {
        let cnt = (text_to - text_from).saturating_sub(1).max(1) as f32;
        let per = slack / cnt;
        for (q, v) in xs.iter_mut().enumerate().skip(text_from - c0) {
            let k = (q + c0 - text_from) as f32;
            *v += per * k.min(cnt);
        }
        return;
    }
    // The gaps after East Asian characters that widen: before the next East Asian character on
    // the line (zero-width markers between them don't count), and below mode 15 before a space.
    let next = |k: usize| (k + 1..text_to).find(|j| pl.clusters.get(*j).is_none_or(|c| c.kind != ClKind::Marker));
    let gaps: Vec<usize> = if pl.east_asian.is_empty() {
        Vec::new()
    } else {
        (text_from..text_to)
            .filter(|k| east_asian(*k) && next(*k).is_some_and(|j| east_asian(j) || (cjk_space_gap && spaces.binary_search(&j).is_ok())))
            .collect()
    };
    let space_weight = if gaps.is_empty() { 1.0 } else { 2.0 };
    let total = spaces.len() as f32 * space_weight + gaps.len() as f32;
    if total <= 0.0 {
        return;
    }
    let unit = slack / total;
    let mut add = 0.0;
    let (mut si, mut gi) = (0, 0);
    for k in text_from..c1 {
        if let Some(v) = xs.get_mut(k - c0) {
            *v += add;
        }
        if spaces.get(si) == Some(&k) {
            add += unit * space_weight;
            si += 1;
        }
        if gaps.get(gi) == Some(&k) {
            add += unit;
            gi += 1;
        }
    }
    if let Some(v) = xs.last_mut() {
        *v += add;
    }
}

impl Scan {
    /// Put clusters on the line until it is full or ends.
    fn scan(&mut self, bk: &mut Breaker, pl: &mut ParaLayout) {
        while self.j < bk.n && !self.step(bk, pl) {}
    }

    /// Put the cluster at `j` on the line. True when the line ends here.
    fn step(&mut self, bk: &mut Breaker, pl: &mut ParaLayout) -> bool {
        let Some(c) = pl.clusters.get(self.j).cloned() else { return true };
        match c.kind {
            ClKind::LineBreak | ClKind::PageBreak | ClKind::ColumnBreak => {
                let to_dot = self.pending_to_dot(pl);
                resolve_tab(pl, &mut self.pending_tab, &mut self.xs, self.c0, self.x, &mut self.x, to_dot);
                self.xs.push(self.x);
                self.end = match c.kind {
                    ClKind::LineBreak => LineEnd::LineBreak,
                    ClKind::PageBreak => LineEnd::PageBreak,
                    _ => LineEnd::ColumnBreak,
                };
                self.j += 1;
                true
            }
            ClKind::Tab => self.tab(bk, pl),
            ClKind::Marker if pl.advances.binary_search_by_key(&self.j, |a| a.0).is_ok() => self.advance(bk, pl, c),
            _ => self.cluster(bk, pl, &c),
        }
    }

    /// An ADVANCE field's marker: its `\r`, `\l` and `\x` moves, in order, put the text
    /// after it further along the line or back over the text before (Word lets them overlap).
    /// A move past the line's right edge wraps the text after the field to the next line, where
    /// the move is dropped. True when the line ends before it.
    fn advance(&mut self, bk: &mut Breaker, pl: &mut ParaLayout, mut c: Cluster) -> bool {
        let mut x = self.x;
        if let Ok(i) = pl.advances.binary_search_by_key(&self.j, |a| a.0)
            && let Some((_, moves)) = pl.advances.get(i)
        {
            for m in moves {
                match *m {
                    crate::fields::AdvanceMove::Right(n) => x += n,
                    crate::fields::AdvanceMove::X(n) => x = n,
                    _ => {}
                }
            }
        }
        let mut dx = x - self.x;
        if dx > 0.0 && x > self.right_edge + 0.01 {
            if (self.c0..self.j).any(|k| pl.clusters.get(k).is_some_and(takes_room)) {
                self.wrap(bk, pl);
                return true;
            }
            dx = 0.0;
        }
        c.adv = dx;
        if let Some(cl) = pl.clusters.get_mut(self.j) {
            cl.adv = dx;
        }
        self.cluster(bk, pl, &c)
    }

    /// A tab: its stop, and the room to it. True when the line ends before it.
    fn tab(&mut self, bk: &mut Breaker, pl: &mut ParaLayout) -> bool {
        let j = self.j;
        // Only the spaces after a line's last tab shrink (measured in Word for Mac).
        self.space_w = 0.0;
        self.space_n = 0;
        let to_dot = self.pending_to_dot(pl);
        resolve_tab(pl, &mut self.pending_tab, &mut self.xs, self.c0, self.x, &mut self.x, to_dot);
        let rp = &bk.rp;
        let ptab = ptab_at(bk, pl, j);
        let stop = ptab.unwrap_or_else(|| next_tab(self.x, &rp.tabs, bk.default_tab, bk.hanging_at, bk.tab_origin));
        if bk.rtf_squeeze {
            // Measured in Word: only the single spaces after the line's last (left) tab may be
            // squeezed; spaces before it, or between two tabs, never count. After a centre,
            // right, decimal, bar or positional tab nothing is squeezed (unverified).
            self.rtf_after_tab = ptab.is_none() && stop.align == TabAlign::Left;
            self.single_space_room = 0.0;
            self.blocking_spaces = 0;
            self.space_run = (0, 0.0, false);
        }
        // A positional tab whose place the text has passed goes there on the next line
        // (ECMA-376 §17.3.3.23); a line with nothing but markers on it is empty.
        if ptab.is_some() && stop.pos < self.x - 0.01 && has_content(pl, self.c0, j) {
            self.end = LineEnd::Wrap;
            return true;
        }
        self.xs.push(self.x);
        let set = ptab.is_none() && next_set_tab(self.x, &rp.tabs, bk.hanging_at).is_some();
        if bk.tab_overflow && ptab.is_none() && !set && self.last_tab_set && self.x >= self.right_edge - 0.01 && stop.pos > self.right_edge + 0.01 {
            // A custom stop put the text at the right edge and this tab starts there: like Word
            // (below compatibility mode 15), it goes on to the next default stop past the edge,
            // and the rest of the line stays on it, overflowing, up to the next explicit break
            // (a footer's last piece after a right tab at the margin and one more tab).
            self.overflow = true;
        }
        self.last_tab_set = set;
        if self.overflow {
            self.place_tab(pl, stop);
            self.last_break = Some(j);
            self.j += 1;
            return false;
        }
        if ptab.is_none()
            && stop.pos > self.right_edge + 0.01
            && stop.align == TabAlign::Left
            && self.right_edge < bk.base_right - 0.01
            && bk.tabs_behind_floats
            && bk.row_rest.back().is_some_and(|s| stop.pos < s.1 - 0.01)
            // Something that takes room comes before it (not just a float's anchor).
            && (self.c0..j).any(|k| pl.clusters.get(k).is_some_and(takes_room))
        {
            // A float cuts the line short before the stop and the row goes on past
            // it, and past the stop. Before Word 2013 mode the tab still goes to its
            // stop, behind the float, and the text after it goes on in the next span,
            // from there at the earliest; in Word 2013 mode it starts the next span
            // and goes to the first stop there (below). One Word PDF for each mode; the
            // mode deciding it is inferred (they also differ in header against body).
            if let Some(c) = pl.clusters.get_mut(j) {
                c.adv = 0.0;
            }
            self.x = stop.pos.max(self.x);
            self.behind_float = Some(self.x);
            self.last_break = Some(j);
            self.j += 1;
            return false;
        }
        if ptab.is_none()
            && stop.pos > self.right_edge + 0.01
            && stop.align == TabAlign::Left
            && self.x < self.right_edge - 0.01
            && next_set_tab(self.x, &rp.tabs, bk.hanging_at).is_none()
            && !text_follows(pl, j)
            // Not where a float cuts the line short and the row goes on past it to the stop:
            // that edge is not the right indent (below).
            && !(self.right_edge < bk.base_right - 0.01 && bk.row_rest.back().is_some_and(|s| stop.pos < s.1 - 0.01))
        {
            // A default stop past the right indent with no text after the tab: like Word, the
            // tab ends at the right indent instead of wrapping, and only the next tab wraps
            // (form fill-in lines of underlined tabs take one line).
            self.place_tab(pl, TabStop { pos: self.right_edge, ..stop });
            self.last_break = Some(j);
            self.j += 1;
            return false;
        }
        if ptab.is_none() && stop.pos > self.right_edge + 0.01 && stop.align == TabAlign::Left {
            // A tab that already wrapped (and, beside a floating object, moved clear of it)
            // keeps to the indent: its stop was not used on the line it came from.
            if bk.wrapped_tab != Some(j) && self.custom_stop_used_past_indent(bk, stop) {
                // Like Word, a custom left stop past the right indent is used: the text after
                // the tab goes there on this line, past the indent (a TOC entry's dot leader
                // and page number), instead of wrapping.
                self.place_tab(pl, stop);
                self.overflow = true;
                self.last_break = Some(j);
                self.j += 1;
                return false;
            }
            // Not when only markers (a bookmark, say) are before it: the line is empty.
            if has_content(pl, self.c0, j) {
                // Tab past the right indent wraps: like Word, it starts the next line
                // and goes to the first stop there (a TOC entry's leader and page number).
                self.xs.pop();
                self.end = LineEnd::Wrap;
                bk.wrapped_tab = Some(j);
                bk.wrap_to = Some(stop.pos);
                return true;
            }
            if bk.wrapped_tab == Some(j) && self.narrowed && stop.pos > bk.base_right + 0.01 && bk.skipped < 50 {
                // A left tab past the right indent that wrapped into a span narrowed by a
                // floating object (the far side of it, say): like Word, it goes on to the
                // first line clear of the object (#6577). A stop inside the right indent
                // keeps the zero-width path below.
                self.skip = true;
                return true;
            }
            if bk.wrapped_tab == Some(j) {
                // Still past the right indent on the line it wrapped to: it takes no
                // room, and its text starts at the indent rather than on a line of its own.
                if let Some(c) = pl.clusters.get_mut(j) {
                    c.adv = 0.0;
                }
                self.last_break = Some(j);
                self.j += 1;
                return false;
            }
        }
        self.place_tab(pl, stop);
        if bk.first_position() && bk.hanging_at.is_some_and(|h| (stop.pos - h).abs() < 0.01) {
            self.hanging_tab = Some(j);
        }
        self.last_break = Some(j);
        self.j += 1;
        false
    }

    /// Whether a left tab to `stop`, past the line's right indent, still goes to it on this line.
    /// Measured in Word: a custom stop is used before compatibility mode 15 wherever it is, and
    /// in mode 15 when it is inside the right margin; otherwise the tab wraps (#1840). Not where
    /// a float narrows the line: its edge is not the right indent.
    fn custom_stop_used_past_indent(&self, bk: &Breaker, stop: TabStop) -> bool {
        let custom = next_set_tab(self.x, &bk.rp.tabs, bk.hanging_at).is_some_and(|t| (t.pos - stop.pos).abs() < 0.01);
        let at_indent = !self.narrowed && self.right_edge >= bk.base_right - 0.01;
        custom && at_indent && (bk.tab_overflow || stop.pos < bk.width - 0.01)
    }

    /// Give the tab at `j` its room to `stop`, or wait for the text after it (a right, centre or
    /// decimal tab).
    fn place_tab(&mut self, pl: &mut ParaLayout, stop: TabStop) {
        let j = self.j;
        self.shrink_tab = stop.align == TabAlign::Left;
        if !self.shrink_tab {
            self.non_left_tabs.push(j);
        }
        match stop.align {
            TabAlign::Left | TabAlign::Bar | TabAlign::Clear => {
                let w = (stop.pos - self.x).max(0.0);
                if let Some(c) = pl.clusters.get_mut(j) {
                    c.adv = w;
                }
                self.x += w;
            }
            _ => {
                // A tab laid out again after a wrap keeps no width from the line before.
                if let Some(c) = pl.clusters.get_mut(j) {
                    c.adv = 0.0;
                }
                self.pending_tab = Some((j, stop, self.x));
            }
        }
        if stop.leader != TabLeader::None {
            self.leaders.push((j, stop.leader));
        }
    }

    /// Whether text after a right/centre tab grows leftwards into the tab's space first. Up to a
    /// right stop it fits even past the right indent (Word: a TOC entry whose text ends less than
    /// a digit short of the indent keeps its page number on its line when the stop is at the
    /// margin); unshifted, the text after the tab ends at `x - room`.
    fn absorbs(&self, pl: &ParaLayout, advance: f32) -> bool {
        self.pending_tab.is_some_and(|(tj, stop, _)| {
            let room = pl.clusters.get(tj).map(|t| t.adv).unwrap_or(0.0);
            match stop.align {
                // Not where a floating object narrows the line: the text would run into it.
                TabAlign::Right => room >= advance || (!self.narrowed && self.x - room + advance <= stop.pos + 0.01),
                // A decimal tab's digits after the point run on past the stop: no fit up to it.
                // Once the point is on the line the text no longer grows into the tab's room, so a
                // number after other text that runs past the edge wraps with its tab; a tab that
                // starts its line keeps its number.
                TabAlign::Decimal => room >= advance && !(has_content(pl, self.c0, tj) && self.decimal.is_some_and(|d| d.tab == tj && d.found)),
                // A centre tab that starts its line (moved on with its text) keeps its text with
                // it, centred on the stop, rather than standing on a line of its own.
                TabAlign::Center => room >= advance / 2.0 && (self.x + advance / 2.0 <= self.right_edge + 0.01 || !has_content(pl, self.c0, tj)),
                _ => false,
            }
        })
    }

    /// A text or object cluster. True when the line ends before or at it.
    fn cluster(&mut self, bk: &mut Breaker, pl: &mut ParaLayout, c: &Cluster) -> bool {
        let (j, c0) = (self.j, self.c0);
        if self.overflowing_field_result_ends(pl, c) {
            self.end = LineEnd::Wrap;
            return true;
        }
        // A display equation sits on a line of its own.
        let is_display = pl.displays.iter().any(|(ci, _)| *ci == j);
        if is_display && has_content(pl, c0, j) {
            self.end = LineEnd::Wrap;
            return true;
        }
        if self.space_wraps(bk, pl, c) {
            self.end = LineEnd::Wrap;
            return true;
        }
        // A grapheme can have several drawing segments; fit it as one unit while keeping
        // each segment's font, glyphs and position for painting.
        let advance = pl.atomic_advance(j);
        let absorbs = self.absorbs(pl, advance);
        let shrink = if bk.rtf_squeeze && self.rtf_after_tab && self.pending_tab.is_none() && self.blocking_spaces == 0 {
            // The whole word decides, from the character that first crosses the edge on.
            let word_end = self.x + bk.widths.get(j).copied().unwrap_or(advance) - pl.auto_space_after(j);
            let first_end = match self.word_first_end {
                Some(e) => e,
                None if c.kind != ClKind::Space && c.kind != ClKind::Marker => self.x + advance,
                None => f32::NEG_INFINITY,
            };
            let first = bk.wrap_trail_spaces.then_some((first_end - self.right_edge, self.word_space));
            rtf_space_room(self.single_space_room, word_end - self.right_edge, self.word_from, self.right_edge, first)
        } else if bk.wp_squeeze {
            wp_line_room(self.left, self.right_edge)
        } else if bk.shrink_spaces && self.shrink_tab {
            space_room(self.space_w, self.space_n, self.x + advance - pl.auto_space_after(j) - self.word_from)
        } else {
            0.0
        };
        let punct_room = self.punct_squeeze.filter(|s| j <= s.2).map_or(0.0, |s| s.0);
        let mut fits = absorbs
            || self.overflow
            || self.x + advance - pl.auto_space_after(j) - line_end_kern(pl, j) <= self.right_edge + shrink + punct_room + FIT_SLACK
            || c.kind == ClKind::Space
            || c.kind == ClKind::Marker;
        let mut hangs = !fits && self.hangs(bk, pl, c);
        if hangs && bk.punct_squeeze && !self.within_half_em(bk, pl, c, advance) && self.squeeze_punct(bk, pl, c, advance, false) {
            // A closing mark overrunning by more than half an em comes in by squeezing the marks
            // before it when they have the room (Word-measured); otherwise it hangs.
            hangs = false;
            fits = true;
        } else if !fits && !hangs && self.squeeze_punct(bk, pl, c, advance, true) {
            fits = true;
        }
        if hangs {
            self.hang = Some(j);
        } else if !fits && pl.is_edit_boundary(c.start) && (c0..j).any(|k| pl.clusters.get(k).is_some_and(takes_room)) {
            self.wrap(bk, pl);
            return true;
        }
        self.xs.push(self.x);
        let blank = |c: &Cluster| matches!(c.kind, ClKind::Space | ClKind::Marker);
        if blank(c) && !(j > c0 && pl.clusters.get(j - 1).is_some_and(blank)) {
            self.space_from = self.x;
        }
        self.x += c.adv;
        if c.kind == ClKind::Space {
            if !self.text_seen {
                self.lead_space_w += c.adv;
            } else {
                // A space joining a single one makes a run: neither counts any more.
                match self.space_run.0 {
                    0 => {
                        let kind = if bk.rtf_squeeze { bk.space_rooms.get(c.style as usize).copied() } else { None };
                        let blocks = kind == Some(SpaceRoom::Blocks);
                        let room = kind.map_or(0.0, |k| k.room(c.adv));
                        self.single_space_room += room;
                        self.blocking_spaces = self.blocking_spaces.saturating_add(usize::from(blocks));
                        self.space_run.1 = room;
                        self.space_run.2 = blocks;
                    }
                    1 => {
                        self.single_space_room -= self.space_run.1;
                        self.blocking_spaces = self.blocking_spaces.saturating_sub(usize::from(self.space_run.2));
                    }
                    _ => {}
                }
                self.space_run.0 = self.space_run.0.saturating_add(1);
                // The spaces before the line's first character keep their width: they give no
                // room to shrink into.
                self.space_w += c.adv;
                self.space_n = self.space_n.saturating_add(1);
            }
        } else if !leading_blank(c) {
            self.text_seen = true;
            self.space_run = (0, 0.0, false);
            if self.word_first_end.is_none() {
                self.word_first_end = Some(self.x);
            }
        }
        self.shift_pending_tab(pl);
        if is_display {
            self.end_display(pl, bk.n);
            return true;
        }
        if c.break_after {
            self.note_break(bk, pl, c, shrink);
        } else if hangs {
            // The hang is only worth anything if the line ends after the mark.
            self.last_break = Some(j);
        }
        self.j += 1;
        false
    }

    /// `w:overflowPunct` (on by default): whether the cluster `c`, which doesn't fit, is a closing
    /// punctuation mark that hangs past the right margin instead of starting the next line and
    /// pulling the character before it down with it. It must start on the line, after something
    /// that takes room, and be alone: before another mark that may not start a line (`。」`) the
    /// run goes down together with the character before it, as without the option, so no line
    /// starts with a closing mark either way. Not beside a floating object, whose edge is no margin.
    fn hangs(&self, bk: &Breaker, pl: &ParaLayout, c: &Cluster) -> bool {
        let first_char = |c: &Cluster| if c.kind == ClKind::Text { bk.text.get(c.start..c.end).and_then(|s| s.chars().next()) } else { None };
        let j = self.j;
        if !bk.rp.overflow_punct
            || self.narrowed
            || self.hang.is_some()
            || self.x > self.right_edge + 0.01
            || !first_char(c).is_some_and(crate::kinsoku::closing_punct)
            || !(self.c0..j).any(|k| pl.clusters.get(k).is_some_and(takes_room))
        {
            return false;
        }
        let next = pl.clusters.iter().skip(j + 1).find(|n| n.kind != ClKind::Marker);
        !next.and_then(first_char).is_some_and(crate::kinsoku::no_line_start)
    }

    /// Compress punctuation (`w:characterSpacingControl`, below compatibility mode 15): whether
    /// the cluster `c`, which doesn't fit (and doesn't hang), comes onto the line by squeezing the
    /// line's full-width marks. As measured in Word, left-aligned and justified alike: the
    /// character, with the characters after it that may not start a line (a following `。`),
    /// stays when its overrun is no more than the marks can give up (half of each), and the marks
    /// then give up exactly the overrun, evenly ([`squeeze_marks`]). Only once per line: Word
    /// never squeezes a second character on, however much room the marks have left.
    ///
    /// With `limit`, the character itself must overrun by no more than half an em
    /// ([`Scan::within_half_em`], the em counting the character spacing); the characters after it
    /// may add more, up to the marks' room.
    /// Without it (a closing mark that would otherwise hang) only the room counts.
    fn squeeze_punct(&mut self, bk: &Breaker, pl: &ParaLayout, c: &Cluster, advance: f32, limit: bool) -> bool {
        if !bk.punct_squeeze || self.punct_tried || self.overflow || self.narrowed || self.pending_tab.is_some() || c.kind != ClKind::Text {
            return false;
        }
        self.punct_tried = true;
        let j = self.j;
        if limit && !self.within_half_em(bk, pl, c, advance) {
            return false;
        }
        let (mut end, mut last) = (self.x + advance, j);
        for (k, n) in pl.clusters.iter().enumerate().skip(j + 1) {
            if n.kind == ClKind::Marker || !pl.is_edit_boundary(n.start) {
                continue;
            }
            let first = if n.kind == ClKind::Text { bk.text.get(n.start..n.end).and_then(|s| s.chars().next()) } else { None };
            if !first.is_some_and(crate::kinsoku::no_line_start) {
                break;
            }
            end += pl.atomic_advance(k);
            last = k;
        }
        let overrun = end - pl.auto_space_after(last) - self.right_edge;
        let room: f32 = (self.c0..j).filter_map(|k| squeezable_mark(pl, bk.text, self.c0, k)).map(|(_, half)| half).sum();
        if overrun <= 0.0 || overrun > room + 0.001 {
            return false;
        }
        self.punct_squeeze = Some((overrun, j, last));
        true
    }

    /// Compress punctuation: whether the cluster `c` (the one at `self.j`), with advance
    /// `advance`, passes the right edge by no more than half an em (Word-measured: further and
    /// Word wraps the character, however much room the line's marks have). The em is an
    /// ideograph's advance in `c`'s style as laid out, with its character spacing (Word-measured:
    /// SimSun 9 pt with 0.75 pt spacing pulls in up to 4.875 pt, 5.25 pt with Balance SBCS/DBCS
    /// width), else the font size plus the spacing a full-width character gets.
    fn within_half_em(&self, bk: &Breaker, pl: &ParaLayout, c: &Cluster, advance: f32) -> bool {
        let j = self.j;
        let style = pl.styles.get(c.style as usize);
        let ideograph = |n: &&Cluster| {
            n.style == c.style
                && n.kind == ClKind::Text
                && bk.text.get(n.start..n.end).and_then(|s| s.chars().next()).is_some_and(|ch| matches!(ch as u32, 0x4E00..=0x9FFF))
        };
        let spacing = style.map_or(0.0, |s| s.rc.spacing);
        let em = match pl.clusters.iter().skip(self.c0).take(j.saturating_sub(self.c0) + 64).find(ideograph) {
            Some(n) => n.adv,
            None => style.map_or(0.0, |s| s.size) + if bk.balance_dbcs { 2.0 * spacing } else { spacing },
        };
        self.x + advance - pl.auto_space_after(j) - self.right_edge <= em / 2.0 + 0.01
    }

    /// With `Settings::wrap_trail_spaces`, whether the space `c` at `j` starts the next line
    /// instead of hanging past the right edge. As measured in Word (left and justified text): a
    /// space that starts at or past the edge, after text that fits, begins the next line and
    /// keeps its width there (mid-paragraph the next line's text starts after it); a space that
    /// starts before the edge stays, even when it overruns. At a paragraph's end that leaves one
    /// more line holding only the wrapped spaces and the mark. Not measured, so trailing spaces
    /// still hang as without the option: spaces before a tab or a manual break, spaces after a
    /// word that itself overruns the line (a narrow table cell), after a right, centre or
    /// decimal tab, and East Asian (ideographic) spaces. After a word kept past the edge by the
    /// RTF space squeeze, the first space of the run after it stays and the others start the next
    /// line (Word, justified and left-aligned RTF).
    fn space_wraps(&self, bk: &Breaker, pl: &ParaLayout, c: &Cluster) -> bool {
        // An ideographic space is three bytes, a plain one one.
        if !bk.wrap_trail_spaces
            || c.kind != ClKind::Space
            || c.end.saturating_sub(c.start) != 1
            || self.overflow
            || self.pending_tab.is_some()
            || self.x < self.right_edge - 0.001
        {
            return false;
        }
        // Where the run of spaces this one ends starts: the text before it must fit.
        let mut k = self.j;
        while k > self.c0 && pl.clusters.get(k - 1).is_some_and(|p| p.kind == ClKind::Space) {
            k -= 1;
        }
        let run_start = self.xs.get(k - self.c0).copied().unwrap_or(self.x);
        if !(self.c0..k).any(|i| pl.clusters.get(i).is_some_and(takes_room)) {
            return false;
        }
        if run_start > self.right_edge + 0.01 && !(k < self.j && self.squeezed_into_line(bk, run_start)) {
            return false;
        }
        let next = pl.clusters.iter().skip(self.j + 1).find(|n| n.kind != ClKind::Space);
        !next.is_some_and(|n| matches!(n.kind, ClKind::Tab | ClKind::LineBreak | ClKind::PageBreak | ClKind::ColumnBreak))
    }

    /// Whether the text up to `end`, past the right edge, stays on the line by the RTF space
    /// squeeze: the line's single inner spaces (not the run of spaces after `end`) can give up
    /// the overrun.
    fn squeezed_into_line(&self, bk: &Breaker, end: f32) -> bool {
        if !bk.rtf_squeeze || !self.rtf_after_tab || self.blocking_spaces > 0 {
            return false;
        }
        // A single space just placed after `end` is counted among the singles; it trails.
        let trailing = if self.space_run.0 == 1 { self.space_run.1 } else { 0.0 };
        end - self.right_edge < self.single_space_room - trailing
    }

    /// Whether `c`, at `j`, ends a field whose result's last item, just before it on this line, is
    /// an inline object reaching past the line's right edge. Word starts a new line there (the
    /// field's end and what follows go to it), though a bare picture as wide, or one followed by
    /// an empty field, keeps its single line.
    ///
    /// An inline embedded (OLE) object is an `EMBED` field's whole result in Word, so whatever
    /// follows one reaching past the edge (text, a marker) goes to a new line too; at the end of
    /// the paragraph the mark does ([`overflowing_ole_object_ends`]).
    fn overflowing_field_result_ends(&self, pl: &ParaLayout, c: &Cluster) -> bool {
        let j = self.j;
        if j <= self.c0 || self.x <= self.right_edge + 0.01 {
            return false;
        }
        let field_end = c.kind == ClKind::Marker
            && pl.field_ends.binary_search(&j).is_ok()
            && pl.clusters.get(j - 1).is_some_and(|p| matches!(p.kind, ClKind::Object(_)) && p.adv > 0.0);
        field_end || overflowing_ole_object_ends(pl, j)
    }

    /// The width of the text after the tab at `tj`, up to cluster `j`, before its alignment
    /// point. Measured in Word ([MS-OI29500] 2.1.556 note b): the point is the first '.' found
    /// before the text's first number has ended; a number starts at a digit and goes on over
    /// digits and commas, and the first other character ends it, the point then being the
    /// number's end. Text with no digit and no '.' has no point (it ends at the stop). The text
    /// is shifted after each of its clusters, so the clusters already looked at are not walked
    /// again: a long run without a point after a decimal tab is looked at once, not once per
    /// cluster.
    fn width_to_decimal(&mut self, pl: &ParaLayout, tj: usize, j: usize) -> Option<f32> {
        let start = DecimalScan { tab: tj, next: tj + 1, ..DecimalScan::default() };
        let d = self.decimal.get_or_insert(start);
        if d.tab != tj || d.next > j.saturating_add(1) {
            *d = start;
        }
        while !d.found && d.next <= j {
            crate::work::steps(1);
            let cc = pl.clusters.get(d.next)?;
            // A '.', the next tab, or (once a number has started) anything but a digit or a
            // comma ends the search; a marker (a bookmark) is skipped.
            let ends = pl_text_at(cc) || cc.kind == ClKind::Tab || (d.number && cc.kind != ClKind::Marker && cc.num == NumPart::None);
            if ends {
                d.found = d.number || pl_text_at(cc);
                break;
            }
            d.number |= cc.num == NumPart::Digit;
            d.width += cc.adv;
            d.next += 1;
        }
        (d.found || d.number).then_some(d.width)
    }

    /// For a pending decimal tab, the width of the text after it up to its first '.' among the
    /// clusters before `j`.
    fn pending_to_dot(&mut self, pl: &ParaLayout) -> Option<f32> {
        let (tj, stop, _) = self.pending_tab?;
        if stop.align != TabAlign::Decimal || self.j <= tj + 1 {
            return None;
        }
        self.width_to_decimal(pl, tj, self.j - 1)
    }

    /// Text after a decimal/centre/right tab shifts as it grows.
    fn shift_pending_tab(&mut self, pl: &mut ParaLayout) {
        let Some((tj, stop, tx)) = self.pending_tab else { return };
        let old = pl.clusters.get(tj).map(|c| c.adv).unwrap_or(0.0);
        // `x` includes the room the tab has so far; only a right tab's text is measured without
        // it (a centre tab keeps its earlier measure; a decimal tab's text with no point yet
        // gives its room up as it grows, so a number that can't reach its stop wraps).
        let seg_w = self.x - tx - if stop.align == TabAlign::Right { old } else { 0.0 };
        let shift = match stop.align {
            TabAlign::Right => stop.pos - tx - seg_w,
            TabAlign::Center => stop.pos - tx - (self.x - tx) / 2.0,
            // Width up to the first '.' in the segment.
            TabAlign::Decimal => stop.pos - tx - self.width_to_decimal(pl, tj, self.j).unwrap_or(seg_w),
            _ => 0.0,
        };
        let shift = shift.max(0.0);
        if (shift - old).abs() > 0.001 {
            let delta = shift - old;
            if let Some(c) = pl.clusters.get_mut(tj) {
                c.adv = shift;
            }
            let from = tj + 1 - self.c0;
            for v in self.xs.iter_mut().skip(from) {
                *v += delta;
            }
            self.x += delta;
        }
    }

    /// A display equation ends its line: markers right after it stay on its line; anything else
    /// starts a new one.
    fn end_display(&mut self, pl: &ParaLayout, n: usize) {
        self.j += 1;
        while self.j < n && pl.clusters.get(self.j).is_some_and(|c| c.kind == ClKind::Marker) {
            self.xs.push(self.x);
            self.j += 1;
        }
        self.end = if self.j >= n { LineEnd::Para } else { LineEnd::Wrap };
    }

    /// The cluster (already on the line) is followed by a break opportunity, or a hyphenation point.
    fn note_break(&mut self, bk: &mut Breaker, pl: &ParaLayout, c: &Cluster, shrink: f32) {
        let j = self.j;
        if pl.hyph_after.binary_search(&(j as u32)).is_err() {
            self.last_break = Some(j);
            self.last_plain = Some((j, self.x));
            // From the start of the spaces before the word, all of them: Word lets a word after a
            // run of spaces ("terms      and") overrun as far as the word and the run allow.
            self.word_from = if matches!(c.kind, ClKind::Space | ClKind::Marker) { self.space_from } else { self.x };
            self.word_space = if c.kind == ClKind::Space { c.adv } else { 0.0 };
            self.word_first_end = None;
        } else if self.hyph_ok
            && !pl.clusters.get(j + 1).is_some_and(|n| n.kind == ClKind::Text && n.g1 <= n.g0)
            && self.x - line_end_kern(pl, j) + hyphen_glyph(pl, c.style, &mut bk.hcache).2 + auto_hyphen_spare(pl, c)
                <= self.right_edge + shrink + FIT_SLACK
        {
            self.last_break = Some(j);
        }
    }

    /// The cluster at `j` doesn't fit: wrap, backing up to the last break opportunity on the line.
    fn wrap(&mut self, bk: &mut Breaker, pl: &ParaLayout) {
        let c0 = self.c0;
        self.end = LineEnd::Wrap;
        // Hyphenate only when the plain break leaves more than the hyphenation zone empty.
        if let (Some(bk_i), Some((pj, px))) = (self.last_break, self.last_plain)
            && pj >= c0
            && pj < bk_i
            && pl.hyph_after.binary_search(&(bk_i as u32)).is_ok()
            && self.right_edge - px <= bk.zone
        {
            self.last_break = Some(pj);
        }
        self.tab_with_its_text(bk, pl);
        if let Some(b) = self.last_break.filter(|b| *b >= c0) {
            self.xs.truncate(b + 1 - c0);
            self.j = b + 1;
            // Recompute x for the kept clusters.
            self.x = self.xs.last().copied().unwrap_or(self.line_start_x) + pl.clusters.get(b).map(|c| c.adv).unwrap_or(0.0);
        } else {
            self.break_long_word(bk, pl);
        }
    }

    /// The text after a tab doesn't fit: like Word, the tab goes to the next line with its text
    /// and takes the first stop there (a TOC entry's page number stays at the right margin, after
    /// a leader; a left tab's text starts at the first stop) instead of ending this line. Not at
    /// the first line's hanging-indent stop (a label such as "[1]" keeps its tab), nor when the
    /// word after it wouldn't fit after the tab there either: the tab would get a line of its own.
    // shortcut: measured against the next line unnarrowed; beside a float the tab can still get
    // a span of its own, upgrade if that shows up in documents.
    fn tab_with_its_text(&mut self, bk: &Breaker, pl: &ParaLayout) {
        // The room after the tab once it's moved: past its stop on the next line (a positional
        // tab's own place, else the first stop).
        let moved_room = |tj| {
            let next_stop =
                ptab_at(bk, pl, tj).unwrap_or_else(|| next_tab(bk.rp.indent_left, &bk.rp.tabs, bk.default_tab, bk.hanging_at, bk.tab_origin));
            match next_stop.align {
                TabAlign::Left | TabAlign::Bar | TabAlign::Clear => bk.base_right - next_stop.pos,
                _ => bk.base_right - bk.rp.indent_left,
            }
        };
        if let Some(tj) = self.last_break
            && pl.clusters.get(tj).is_some_and(|c| c.kind == ClKind::Tab)
            && self.hanging_tab != Some(tj)
            // A tab that ran behind a float hands its text to the row's next span instead.
            && self.behind_float.is_none()
            && (self.c0..tj).any(|k| pl.clusters.get(k).is_some_and(takes_room))
            && bk.widths.get(tj + 1).is_some_and(|w| *w <= moved_room(tj) + 0.01)
        {
            self.last_break = Some(tj - 1);
            self.pending_tab = None;
            self.leaders.retain(|(k, _)| *k < tj);
            self.non_left_tabs.retain(|&k| k < tj);
        }
    }

    /// No opportunity to break: break here (a long word), unless the span is beside a floating
    /// object and the word fits the full line; then it tries the row's next span, or the next row.
    /// The word runs to the next break that isn't a hyphenation point.
    fn break_long_word(&mut self, bk: &Breaker, pl: &ParaLayout) {
        let (c0, j) = (self.c0, self.j);
        let full = bk.base_right - self.row_lo;
        self.skip = self.narrowed && bk.skipped < 50 && bk.widths.get(c0).is_some_and(|w| *w <= full + 0.01);
        // Never split a ligature's letters or a grapheme's drawing segments across
        // lines: back up to their first segment (unless it starts the line).
        let glyphless = |k: usize| pl.clusters.get(k).is_some_and(|c| c.kind == ClKind::Text && c.g1 <= c.g0);
        let mut b = j;
        while b > c0 + 1 && (glyphless(b) || pl.clusters.get(b).is_some_and(|c| !pl.is_edit_boundary(c.start))) {
            b -= 1;
        }
        while b > c0 && pl.clusters.get(b).is_some_and(|c| !pl.is_edit_boundary(c.start)) {
            b -= 1;
        }
        // Nor start the next line with a cluster glued to the one before it (a note mark and its
        // neighbours, #5402): back up to before the glued run.
        let glued = |k: usize| u32::try_from(k).is_ok_and(|k| pl.no_line_start.binary_search(&k).is_ok());
        while b > c0 + 1 && glued(b) {
            b -= 1;
            while b > c0 + 1 && pl.clusters.get(b).is_some_and(|c| glyphless(b) || !pl.is_edit_boundary(c.start)) {
                b -= 1;
            }
        }
        // The glued run starts the line: it stays on this line whole, running past its edge (a
        // column a letter or two wide), rather than splitting.
        if glued(b) && b <= c0 + 1 && !self.skip {
            let mut k = j;
            while k < bk.n && glued(k) {
                self.xs.push(self.x);
                self.x += pl.clusters.get(k).map_or(0.0, |c| c.adv);
                k += 1;
            }
            self.j = k;
            return;
        }
        if b < j
            && b > c0
            && !self.skip
            && let Some(bx) = self.xs.get(b - c0).copied()
        {
            self.xs.truncate(b - c0);
            self.x = bx;
            self.j = b;
        }
    }
}

/// The height of a line of text in style `style` alone under `spacing` (at least 1 pt; 14 pt for
/// a style not in the layout).
fn row_estimate(pl: &ParaLayout, spacing: LineSpacing, grid: Option<&Grid>, style: u32) -> f32 {
    pl.styles
        .get(style as usize)
        .map(|st| {
            let natural = st.ascent + st.descent;
            match (spacing, grid) {
                (LineSpacing::Multiple(m), Some(g)) => g.multiple_height(natural, m),
                (LineSpacing::Multiple(m), None) => natural * m,
                _ => natural,
            }
        })
        .unwrap_or(14.0)
        .max(1.0)
}

/// The kerning cluster `j` loses when the line ends after it inside a word: Word measures a line's
/// last letter without its pair with the letter that goes on to the next line (a cell's width
/// swept a twip at a time in Word: the letters before a broken kerning pair fit only where they
/// fit on their own, without the pair).
fn line_end_kern(pl: &ParaLayout, j: usize) -> f32 {
    match (pl.clusters.get(j), pl.clusters.get(j + 1)) {
        (Some(c), Some(next)) if next.kind == ClKind::Text => c.kern,
        _ => 0.0,
    }
}

/// Narrowest span text flows into beside a floating table, points. Word puts an empty
/// paragraph beside a floating table in a 21.3pt gap but not in an 18.6pt one.
const MIN_SPAN: f32 = 20.0;

/// Narrowest span text flows into beside a floating picture or shape, points: Word puts a line
/// in an 18pt gap to its wrap area but not in a 17.95pt one, for square, tight and through
/// wrapping alike, whatever the text (#6316).
const MIN_SPAN_OBJECT: f32 = 18.0;

/// Tight and Through wrapping before Word 2013 layout (compatibility mode 14 and below) need
/// only half that: 9pt fits, 8.95pt doesn't.
const MIN_SPAN_CONTOUR_OLD: f32 = 9.0;

/// Narrowest span text flows into beside a text frame, points. Word for Windows leaves a gap of
/// 63pt beside a frame (its distance from text taken off) empty and fills one of 81pt, on either
/// side and for a framed paragraph or table alike (#2523); an inch is between.
pub(crate) const FRAME_MIN_SPAN: f32 = 72.0;

/// The narrowest span text goes into beside `e`, with Word 2013 layout or later (`current`).
fn min_span(e: &Exclusion, current: bool) -> f32 {
    if e.frame {
        return FRAME_MIN_SPAN;
    }
    match (e.table, e.tight) {
        (true, _) => MIN_SPAN,
        (false, true) if !current => MIN_SPAN_CONTOUR_OLD,
        _ => MIN_SPAN_OBJECT,
    }
}

/// Where a row starts under Word 2003's indent rules: right after the floating objects that end
/// at or before the indent `lo` on this row and let text past their right side (their outline's
/// right edge for Tight and Through wrapping), never left of the paragraph's own left edge (0) or
/// right of `lo`; `lo` if there are none.
fn tight_row_start(exclusions: &[Exclusion], (top, h, table_h): (f32, f32, f32), lo: f32) -> f32 {
    exclusions
        .iter()
        .filter(|e| !e.top_bottom && e.side != WrapText::Left && e.right <= lo && e.intersects_row(top, h, table_h, f32::NEG_INFINITY, lo))
        .filter_map(|e| match &e.contour {
            None => Some(e.right),
            Some(c) => c.occupied(top - e.top, top + h - e.top).into_iter().map(|(_, b)| b + e.left).reduce(f32::max),
        })
        .reduce(f32::max)
        // A float out in the left margin doesn't pull the text into the margin after it.
        .map_or(lo, |edge| edge.max(0.0).min(lo))
}

/// How far below a line's top its baseline sits. Multiple spacing at or above single keeps the
/// text at the top of the line and puts the extra leading below the baseline; below single it
/// shrinks the whole box, ascent included (Word's output for docxide-pdf's fixtures: 1.15-spaced
/// Times New Roman 12pt sits one ascent below the line top, not 1.8pt lower). At-least spacing
/// keeps the descent below the baseline and the rest above it. Exact spacing puts the baseline
/// four fifths of the way down the line, whatever the font and its size (Word for Mac: Georgia,
/// Arial, Times New Roman and Verdana at 10 to 22pt, exact lines of 6 to 40pt, all within the
/// 0.24pt its PDF positions are rounded to).
fn baseline_offset(spacing: LineSpacing, asc: f32, height: f32, desc: f32) -> f32 {
    match spacing {
        LineSpacing::Multiple(m) => asc * m.min(1.0),
        LineSpacing::AtLeast(_) => height - desc,
        LineSpacing::Exactly(_) => height * EXACT_BASELINE,
    }
}

/// Whether an exactly spaced line keeps its baseline where text alone puts it: with text, empty,
/// or with pictures (`(ascent, descent)`) rising above the text's ascent `asc`.
fn exact_as_text(text: bool, (obj_asc, obj_desc): (f32, f32), asc: f32) -> bool {
    text || obj_asc + obj_desc <= 0.0 || obj_asc > asc
}

/// The room below a line's kept descent `desc` (`below`: from its baseline to its bottom), which
/// may hang below the page ([`Line::hang`]); none unless `multiple` (multiple spacing off a grid).
fn leading_room(below: f32, desc: f32, multiple: bool) -> f32 {
    if multiple { (below - desc).max(0.0) } else { 0.0 }
}

/// Where an exactly spaced line's baseline sits, as a share of the line's height from its top.
const EXACT_BASELINE: f32 = 0.8;

/// Where the text of a row at `top` (`h` tall) in a paragraph `width` wide starts, before the
/// paragraph's own indent: after the floating objects on its left that push it in (0 when none
/// do, or the row has no room beside them); `current`: Word 2013 layout or later.
pub(crate) fn row_text_start(exclusions: &[Exclusion], (top, h): (f32, f32), width: f32, current: bool) -> f32 {
    match row_spans(exclusions, (top, h, h), (0.0, width), false, current) {
        Ok(spans) => spans.front().map_or(0.0, |s| s.0.max(0.0)),
        Err(_) => 0.0,
    }
}

/// The spans of a row at `top` (about `h` tall) between `lo` and `hi` that text can use around
/// the exclusions, left to right (Square wrapping uses both sides of an object); a span must be
/// as wide as the minimum of each object it borders (`current`: Word 2013 layout or later).
/// `Err(y)`: none here, try again at `y` (below what's in the way). With `tight_indent` (Word
/// 2003's indent rules, `w:doNotSuppressIndentation`) a row starts right after a floating object
/// that ends before `lo`, the indent ignored (ECMA-376 Part 4 §14.8.3.12: a paragraph indented
/// 1" tightly wraps an object at 0.25").
fn row_spans(
    exclusions: &[Exclusion],
    (top, h, table_h): (f32, f32, f32),
    (lo, hi): (f32, f32),
    tight_indent: bool,
    current: bool,
) -> Result<VecDeque<(f32, f32)>, f32> {
    let lo = if tight_indent { tight_row_start(exclusions, (top, h, table_h), lo) } else { lo };
    let here: Vec<&Exclusion> = exclusions.iter().filter(|e| e.intersects_row(top, h, table_h, lo, hi)).collect();
    if let Some(below) = here.iter().filter(|e| e.top_bottom).map(|e| e.bottom).reduce(f32::max) {
        return Err(below);
    }
    // What each object takes of the row: its whole area, or (Tight, Through) the stretches its
    // outline takes, as (left, right, bottom of the object's area, the narrowest span beside it).
    let mut taken: Vec<(f32, f32, f32, f32)> = Vec::new();
    for e in &here {
        let first = taken.len();
        let min = min_span(e, current);
        match &e.contour {
            None => taken.push((e.left, e.right, e.bottom, min)),
            Some(c) => taken.extend(c.occupied(top - e.top, top + h - e.top).into_iter().map(|(a, b)| (a + e.left, b + e.left, e.bottom, min))),
        }
        // Text on one side only: the object's other side of the row is taken too.
        let Some(mine) = taken.get(first..).filter(|t| !t.is_empty() && !e.side.is_both()) else { continue };
        let left = mine.iter().map(|t| t.0).fold(f32::INFINITY, f32::min);
        let right = mine.iter().map(|t| t.1).fold(f32::NEG_INFINITY, f32::max);
        let text_left = match e.side {
            WrapText::Left => true,
            WrapText::Right => false,
            // The side with more room on this line (right on a tie, as Word does).
            _ => left - lo > hi - right,
        };
        taken.truncate(first);
        taken.push(if text_left { (left, hi.max(right), e.bottom, min) } else { (lo.min(left), right, e.bottom, min) });
    }
    taken.retain(|(l, r, _, _)| *r > lo && *l < hi);
    if taken.is_empty() {
        return Ok(VecDeque::from([(lo, hi)]));
    }
    // Each span with the minimum of what borders it on the left and on the right (nothing at the
    // row's ends): an object cutting a span becomes the new edge of both pieces, and an object
    // ending right at a span's edge borders it too, the larger minimum winning (a picture and a
    // table both ending at 70: the span after them needs the table's).
    let mut spans = vec![(lo, hi, 0.0_f32, 0.0_f32)];
    for &(left, right, _, min) in &taken {
        spans = spans
            .into_iter()
            .flat_map(|(a, b, ml, mr)| {
                if right <= a || left >= b {
                    let ml = if (right - a).abs() < 0.01 { ml.max(min) } else { ml };
                    let mr = if (left - b).abs() < 0.01 { mr.max(min) } else { mr };
                    vec![(a, b, ml, mr)]
                } else {
                    vec![(a, left.min(b), ml, min), (right.max(a), b, min, mr)]
                }
            })
            .collect();
    }
    let spans: VecDeque<(f32, f32)> = spans.into_iter().filter(|(a, b, ml, mr)| b - a >= ml.max(*mr)).map(|(a, b, ..)| (a, b)).collect();
    if spans.is_empty() {
        // Nothing wide enough: the line goes below the first object that ends.
        return Err(taken.iter().map(|t| t.2).reduce(f32::min).unwrap_or(top));
    }
    Ok(spans)
}

/// Whether the line's clusters end, before cluster `j`, with an inline embedded (OLE) object of
/// some width: Word ends its line there when the object reaches past the right edge, so the
/// paragraph mark or text after it starts a line of its own.
fn overflowing_ole_object_ends(pl: &ParaLayout, j: usize) -> bool {
    j > 0 && pl.ole_objects.binary_search(&(j - 1)).is_ok() && pl.clusters.get(j - 1).is_some_and(|p| p.adv > 0.0)
}

/// The styles of cluster `k`'s face runs, when its glyphs come from several faces (see
/// [`ParaLayout::faces`]); none otherwise.
fn face_styles(pl: &ParaLayout, k: usize) -> impl Iterator<Item = &StyleRun> {
    let runs = pl.faces.binary_search_by_key(&k, |(i, _)| *i).ok().and_then(|i| pl.faces.get(i)).map(|(_, r)| r.as_slice()).unwrap_or_default();
    runs.iter().filter_map(|r| pl.styles.get(r.style as usize))
}

#[cfg(test)]
mod tests {
    use wordcraft_doc::para::{Anchor, Float, InlineObject, ShapeKind, Wrap, WrapText};
    use wordcraft_doc::{Document, Pos};

    use crate::{LayoutCache, LayoutOptions, Placed, layout};

    /// A row that clears an object steps down by whole rows; a step that is zero, negative or not
    /// finite falls back to the object's bottom instead of looping.
    #[test]
    fn step_below_takes_whole_rows_or_falls_back_to_the_bottom() {
        let at = |t: f32, h: f32, b: f32| super::step_below(t, h, b);
        assert!((at(23.0, 11.5, 228.0) - 230.0).abs() < 1e-3);
        assert!((at(0.0, 10.0, 30.0) - 30.0).abs() < 1e-3, "an exact fit takes no extra row");
        assert!((at(0.0, 10.0, 0.5) - 10.0).abs() < 1e-3, "at least one row");
        for h in [0.0, -3.0, f32::NAN, f32::INFINITY] {
            assert_eq!(at(5.0, h, 228.0), 228.0, "step {h}");
        }
        assert!((at(5.0, 1e-30, 228.0) - 228.0).abs() < 0.01, "a step too small to count with");
    }

    /// Two `Largest` floats on the same lines, each with its narrower side facing outwards: each
    /// keeps text off that side, so the text sits between them (as Word lays out a `.doc` whose
    /// `Spa`s have wrk 3).
    #[test]
    fn largest_wrap_floats_side_by_side_keep_text_between_them() {
        let mut d = Document::from_text(&"Words flow around the shapes here. ".repeat(40));
        // A at 20 (20pt free on its left), B at 300 (68pt free on its right) in the 468pt column.
        for x in [20.0, 300.0] {
            let float = Float {
                wrap: Wrap::Square,
                wrap_text: WrapText::Largest,
                x,
                h_rel: Anchor::Column,
                v_rel: Anchor::Paragraph,
                dist: 9.0,
                ..Default::default()
            };
            let shape = InlineObject::Shape {
                kind: ShapeKind::Rectangle,
                w: 100.0,
                h: 100.0,
                fill: None,
                stroke: None,
                stroke_width: 1.0,
                float,
                story: None,
                effects: Default::default(),
                freeform: None,
                extra: Default::default(),
            };
            d.insert_object(&Pos::body(0, 0), shape, &Default::default()).unwrap();
        }
        let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
        let Some(Placed::Lines { para, .. }) = l.pages[0].items.iter().find(|i| matches!(i, Placed::Lines { .. })) else { panic!("no lines") };
        let beside: Vec<_> = para.lines.iter().filter(|ln| ln.top < 100.0).map(|ln| (ln.left, ln.right)).collect();
        // Between A's right edge and distance (20 + 100 + 9) and B's left edge less its distance.
        assert!(!beside.is_empty() && beside.iter().all(|&(a, b)| a >= 129.0 - 0.01 && b <= 291.0 + 0.01), "{beside:?}");
    }

    use super::{Exclusion, VecDeque, row_spans};

    /// An exclusion from the row's left edge to `right`, 100pt tall.
    fn area(right: f32, table: bool, tight: bool) -> Exclusion {
        Exclusion {
            top: 0.0,
            bottom: 100.0,
            left: 0.0,
            right,
            top_bottom: false,
            contour: None,
            side: WrapText::BothSides,
            table,
            tight,
            frame: false,
        }
    }

    /// Whether a line at the top of a 100pt row finds a span `gap` points wide beside `e`.
    fn fits(e: Exclusion, gap: f32, current: bool) -> bool {
        let hi = e.right + gap;
        row_spans(&[e], (0.0, 12.0, 12.0), (0.0, hi), false, current).is_ok()
    }

    /// #6316: 18pt beside pictures and shapes; Tight and Through 9pt before Word 2013 layout;
    /// floating tables keep 20.
    #[test]
    fn the_narrowest_span_depends_on_the_object() {
        for current in [true, false] {
            assert!(fits(area(50.0, false, false), 18.0, current) && !fits(area(50.0, false, false), 17.9, current));
            assert!(fits(area(50.0, true, false), 20.0, current) && !fits(area(50.0, true, false), 19.9, current));
        }
        assert!(fits(area(50.0, false, true), 18.0, true) && !fits(area(50.0, false, true), 17.9, true));
        assert!(fits(area(50.0, false, true), 9.0, false) && !fits(area(50.0, false, true), 8.9, false));
        // A span between a picture and a table needs the table's 20.
        let both = |gap: f32| {
            let table = Exclusion { left: 50.0 + gap, right: 300.0, ..area(0.0, true, false) };
            row_spans(&[area(50.0, false, false), table], (0.0, 12.0, 12.0), (0.0, 300.0), false, true).is_ok()
        };
        assert!(both(20.0) && !both(19.9));
        // A span bordered only by a picture needs 18, whichever order the objects come in, also
        // when a table cut the span first (a table at 0..70, a picture at 80..100, a 19pt span
        // right of the picture).
        let table = area(70.0, true, false);
        let picture = Exclusion { left: 80.0, right: 100.0, ..area(0.0, false, false) };
        for order in [[table.clone(), picture.clone()], [picture.clone(), table.clone()]] {
            let spans = row_spans(&order, (0.0, 12.0, 12.0), (0.0, 119.0), false, true);
            assert_eq!(spans, Ok(VecDeque::from([(100.0, 119.0)])), "{order:?}");
        }
    }

    /// A picture and a table ending at the same edge: the span after them needs the table's 20,
    /// whichever comes first, and on the other side too.
    #[test]
    fn objects_sharing_an_edge_need_the_larger_minimum() {
        let row = (0.0, 12.0, 12.0);
        let (picture, table) = (area(70.0, false, false), area(70.0, true, false));
        for order in [[picture.clone(), table.clone()], [table.clone(), picture.clone()]] {
            assert!(row_spans(&order, row, (0.0, 89.0), false, true).is_err(), "19pt: {order:?}");
            assert_eq!(row_spans(&order, row, (0.0, 90.0), false, true), Ok(VecDeque::from([(70.0, 90.0)])), "20pt: {order:?}");
        }
        let picture = Exclusion { left: 30.0, right: 100.0, ..picture };
        let table = Exclusion { left: 30.0, right: 100.0, ..table };
        for order in [[picture.clone(), table.clone()], [table.clone(), picture.clone()]] {
            assert!(row_spans(&order, row, (11.0, 100.0), false, true).is_err(), "19pt: {order:?}");
            assert_eq!(row_spans(&order, row, (10.0, 100.0), false, true), Ok(VecDeque::from([(10.0, 30.0)])), "20pt: {order:?}");
        }
    }
}
