//! Table layout: column widths, cell boxes, row heights, merged cells, borders and shading,
//! table-style conditional formatting. Rows are laid out as free-standing boxes; pagination
//! moves whole rows or splits them between lines (`split_row`).

use wordcraft_doc::numbering::Counters;
use wordcraft_doc::props::{Align, Border, Borders, CellDiagonals, HeightRule, Rgb, TableFloat, TextDirection, TextFrame, VAlign, VMerge};
use wordcraft_doc::styles::{PartSet, TableBands, TablePart, TableStyleProps};
use wordcraft_doc::{Block, Blocks, Cell, Paragraph, Row, StoryRef, Table};
use wordcraft_geom::Rect;

use crate::boxes::{Around, BoxContext};
use crate::para::{CellText, ClKind, Line, ParaLayout};
use crate::{BoxInput, BoxLayout, Ctx, Placed, layout_box};

/// Largest preferred table width, as a share of the text column, that a file can ask for.
const MAX_WIDTH_SHARE: f32 = 10.0;

pub struct RowLayout {
    pub height: f32,
    /// Items relative to the table's top-left (x) and the row's top (y).
    pub items: Vec<Placed>,
    /// The room the row keeps below its text: the bottom cell margin and border band. Part of a
    /// row split across pages keeps it too.
    pub bottom: f32,
    /// The width of the border below a row that another row follows (it belongs to the next
    /// row's top band). Word wants it on the page too: the row fits only where its height and
    /// this border do.
    pub edge: f32,
    /// The least height of a part of an at-least row that goes on to another page: the row's
    /// height, its cells' margins and the bands of the borders around the part there (the
    /// table's top border and the last row's bottom border). Zero for a row without one.
    pub floor: f32,
    /// The row's cells: the items each one owns and where its content ends.
    pub cells: Vec<CellPart>,
    /// Cells starting a vertical merge over later rows whose content is aligned to the middle or
    /// bottom of the merge, or turned: placed again when a page break cuts the merge.
    pub(crate) merges: Vec<MergeAlign>,
    /// Its turned cells that don't run on into the rows below: when the row splits, their text
    /// is laid out again in the part left on the page ([`lay_turned_in_part`]).
    pub(crate) turned: Vec<TurnedPart>,
}

/// A row's turned cell (see [`RowLayout::turned`]): what laying its text out again takes.
#[derive(Clone)]
pub(crate) struct TurnedPart {
    /// Its index in the row's `cells`.
    part: usize,
    /// Its text's items in the row's `items`.
    content: std::ops::Range<usize>,
    again: TurnedAgain,
    /// The cell's margins and border bands top and bottom together, and the gap below it
    /// (spacing between cells).
    insets: f32,
    below: f32,
    /// Where its text goes back in the items of the part left on the page (counted before any
    /// turned text is put back): where it was among its cell's, so it is drawn in the same order.
    at: usize,
}

/// A cell of a [`RowLayout`] that starts a vertical merge over later rows, its content aligned to
/// the middle or bottom of the merge or turned. When the merge runs onto the next page, Word
/// aligns the content (and runs turned lines) in the part of the merge on the page where it
/// starts, from the cell's top to the bottom of the last of its rows there, and draws nothing
/// in the parts on later pages (Word 16.0, #7932).
#[derive(Clone)]
pub(crate) struct MergeAlign {
    /// The merge's last row (laid-out index).
    pub last: usize,
    /// The cell's content in the row's `items`.
    pub content: std::ops::Range<usize>,
    valign: VAlign,
    /// How far horizontal content moved down, and the height it was aligned by.
    dy: f32,
    height: f32,
    /// The gap below the cell (spacing between cells) if the merge ended at each of its rows.
    belows: Vec<f32>,
    /// Turned text: how to lay it out again, the cell's insets and the line length it has.
    turned: Option<(TurnedAgain, f32, f32)>,
}

/// The content of merge `m` of a row placed again in the part of the merge on one page: `part`
/// tall from the row's top, its last row there `last` (laid-out index, the row's own index
/// `first`). `None` when it stays where it is.
pub(crate) fn merge_in_part(ctx: &mut Ctx, row: &RowLayout, m: &MergeAlign, (first, last): (usize, usize), part: f32) -> Option<Vec<Placed>> {
    if !(part.is_finite() && part > 0.0) {
        return None;
    }
    let below = last.checked_sub(first).and_then(|i| m.belows.get(i)).copied().unwrap_or(0.0);
    if let Some((again, insets, len)) = m.turned.as_ref() {
        // Without its content it can't be laid out again: it stays as it is.
        again.blocks.as_ref()?;
        let short = (part - below - insets).clamp(4.0, TURNED_LIMIT);
        return (short < len - 0.01).then(|| place_turned(ctx, again, short, None));
    }
    let dy = match m.valign {
        VAlign::Top => return None,
        VAlign::Center => ((part - below - m.height) / 2.0).max(0.0),
        VAlign::Bottom => (part - below - m.height).max(0.0),
    };
    if dy >= m.dy - 0.01 {
        return None;
    }
    let items = row.items.get(m.content.clone())?;
    Some(
        items
            .iter()
            .map(|it| {
                let mut it = it.clone();
                it.translate(0.0, dy - m.dy);
                it
            })
            .collect(),
    )
}

/// A cell of a [`RowLayout`].
pub struct CellPart {
    /// Top cell margin and visible border band retained on a continuation.
    pub(crate) top: f32,
    /// Its items in the row's `items` (its fill, text, borders and cell area).
    pub items: std::ops::Range<usize>,
    /// Where its content ends below the row's top, its last paragraph's space after included
    /// (what the part of the row left on a page must hold); `None` for turned text and a cell
    /// covered by a vertical merge.
    pub end: Option<f32>,
    /// How far a cell aligned to the middle or bottom of its row moved its content down, for
    /// splitting the row; `None` for a cell at the top.
    pub(crate) align: Option<CellAlign>,
    /// Its top edge where the row starts, or goes on, at the top of a page; `None` for a cell
    /// covered by a vertical merge and in a row of an exact height.
    pub(crate) page_top: Option<PageTop>,
}

/// A cell's top edge where its row starts, or goes on, at the top of a page the table doesn't
/// start on. Word draws there the border the row would have as the table's first row, the cell's
/// own top border or else the table's, and keeps the text clear of that one; the border between
/// the row and the one above stays behind on the page before.
#[derive(Clone)]
pub(crate) struct PageTop {
    /// That border.
    pub border: Option<Border>,
    /// From where to where it runs.
    pub x: (f32, f32),
    /// How much further down than in the row its band puts the cell's content (negative: up).
    pub lift: f32,
    /// The cell's content in the row's `items`.
    pub content: std::ops::Range<usize>,
}

/// The vertical alignment applied to a cell's content (see [`CellPart::align`]).
#[derive(Clone)]
pub(crate) struct CellAlign {
    /// The cell's content in the row's `items`.
    pub content: std::ops::Range<usize>,
    pub valign: VAlign,
    /// How far the content moved down.
    pub dy: f32,
    /// The height it was aligned by: the content and the cell's margins.
    pub height: f32,
}

/// How a row of a table inside a cell opens at the top of a page, where the row around it splits
/// just above it: like an outer row ([`PageTop`]), with the border it would have as its table's
/// first row.
#[derive(Clone, Default)]
pub(crate) struct RowTop {
    /// How much further down than in the table that border's band puts the row's content.
    pub lift: f32,
    /// The room over the text of the row's own continuation: the top cell margin and that
    /// border's band.
    pub top: f32,
    /// That border, cell by cell.
    pub borders: Vec<Option<Border>>,
}

/// [`RowTop`] by the table's story and path and the row's number.
pub(crate) type RowTops = std::collections::HashMap<(StoryRef, Vec<u32>, usize), RowTop>;

pub struct TableLayout {
    /// Table x offset within the column.
    pub x: f32,
    pub width: f32,
    pub rows: Vec<RowLayout>,
    /// Per row (laid-out index): what vertical merges running over a page or column break add
    /// to it where it ends or starts one (#8872).
    pub(crate) merge_edges: Vec<MergeEdges>,
}

/// Items of a row for vertical merges crossing a page or column break (#8872). Rows are laid
/// out before they meet a page, so these are placed only when the row starts or ends one. Word
/// draws such a merge as two boxes: the part on the first page closes with the cell's bottom
/// border at the last row there, and the part on the next page opens with a top border and keeps
/// the cell's shading.
#[derive(Clone, Default)]
pub(crate) struct MergeEdges {
    /// When the row is the first on a page or column: the continuing merge's fill (from the
    /// row's top to the merge's end) and the border opening it.
    pub top: Vec<Placed>,
    /// When the row is the last on a page or column: the bottom border closing a merge that
    /// runs on (at the row's bottom).
    pub end: Vec<Placed>,
    /// `(x, w)` of each vertical merge in the row that goes on to the next row: only these
    /// areas end with the last row on a page or column (#9191).
    pub spans: Vec<(f32, f32)>,
    /// `(x, w)` of each vertical merge ending in the row: when the row splits, it too goes on
    /// past the part left on the page.
    pub ends: Vec<(f32, f32)>,
}

impl MergeEdges {
    /// Whether `rect` (relative to the row's left) is the area of a merge that goes on past the
    /// row, or past this part of it when it `goes_on` to the next page or column.
    pub(crate) fn runs_on(&self, rect: &Rect, goes_on: bool) -> bool {
        let same = |&&(x, w): &&(f32, f32)| (rect.x - x).abs() < 0.01 && (rect.w - w).abs() < 0.01;
        self.spans.iter().any(|s| same(&s)) || (goes_on && self.ends.iter().any(|s| same(&s)))
    }
}

const DEFAULT_MARGINS: [f32; 4] = [0.0, 5.4, 0.0, 5.4];

/// The longest line turned text gets when measured for an automatically fitted column in a row
/// with no height (a Letter page's body height): longer text wraps.
const TURNED_MAX: f32 = 648.0;
/// The longest line turned text ever gets (Word's largest page, 22 inches).
const TURNED_LIMIT: f32 = 1584.0;

/// A cell whose text is turned, between the two passes of [`layout_table`].
/// A turned cell's text frame on the page, relative to the cell's content box (left edge, top
/// margin): its lines' start point. A floating object in it stands upright at its offsets from
/// that box ([`TurnedCell::frame_rect`]).
#[derive(Clone, Copy, Debug)]
pub(crate) struct TurnedCell {
    turn: TextDirection,
    x: f32,
    y: f32,
}

impl TurnedCell {
    /// The frame of text turned `turn` with line length `len`, in a cell `cw` wide whose lines
    /// sit `off` in from their start edge (vertical alignment).
    fn new(turn: TextDirection, cw: f32, len: f32, off: f32) -> TurnedCell {
        match turn {
            TextDirection::Up => TurnedCell { turn, x: off, y: len },
            _ => TurnedCell { turn, x: cw - off, y: 0.0 },
        }
    }

    /// Where upright rectangle `r` (from the cell's content box) lies in the turned text's frame.
    pub(crate) fn frame_rect(&self, r: Rect) -> Rect {
        let (u0, v0) = crate::placed::unturn_point(self.turn, self.x, self.y, r.x, r.y);
        let (u1, v1) = crate::placed::unturn_point(self.turn, self.x, self.y, r.right(), r.bottom());
        Rect::new(u0.min(u1), v0.min(v1), (u1 - u0).abs(), (v1 - v0).abs())
    }
}

/// How far vertically aligned turned lines reaching `across` sit in from their start edge in a
/// cell `cw` wide.
fn valign_offset(valign: VAlign, cw: f32, across: f32) -> f32 {
    match valign {
        VAlign::Top => 0.0,
        VAlign::Center => ((cw - across) / 2.0).max(0.0),
        VAlign::Bottom => (cw - across).max(0.0),
    }
}

/// A turned cell's text laid out (`lay`) in the frame its lines sit in (turned `turn`, lines
/// `len` long, the cell `cw` wide), `off` in from their start edge at first. Lines aligned to the
/// cell's centre or end move once their depth is known, so when objects in it keep text clear,
/// it is laid out again at the offset its alignment gives (twice at most), the objects' wrap
/// areas where the lines end up. A turned cell inside another turned cell's text is laid out
/// once: the outer cell's own layouts lay it out again, and retrying at every level would
/// multiply the layouts with each level of nesting.
fn turned_box_aligned(
    ctx: &mut Ctx,
    (turn, cw, len): (TextDirection, f32, f32),
    valign: VAlign,
    mut off: f32,
    snap: &(Counters, u32),
    mut lay: impl FnMut(&mut Ctx, TurnedCell) -> BoxLayout,
) -> BoxLayout {
    let mut b = lay(ctx, TurnedCell::new(turn, cw, len, off));
    let retries = if ctx.turned_depth > 0 { 0 } else { 2 };
    for _ in 0..retries {
        let wraps = b.items.iter().any(|it| {
            matches!(it, Placed::Object { wrap, .. } if !matches!(wrap, wordcraft_doc::para::Wrap::Inline | wordcraft_doc::para::Wrap::InFrontOfText | wordcraft_doc::para::Wrap::BehindText))
        });
        let next = valign_offset(valign, cw, b.height.max(b.floats_bottom));
        if !wraps || (next - off).abs() < 0.1 {
            break;
        }
        off = next;
        (ctx.counters, ctx.eq_count) = (snap.0.clone(), snap.1);
        b = lay(ctx, TurnedCell::new(turn, cw, len, off));
    }
    b
}

/// A turned cell's text and where it sits, to place it again with another line length: when the
/// row grew, and when a page break cuts the vertical merge it starts ([`MergeAlign`]).
#[derive(Clone)]
pub(crate) struct TurnedAgain {
    turn: TextDirection,
    /// Line length it was first laid out with, and how far its lines reached across the cell.
    len: f32,
    across: f32,
    /// List counters and equation count before the cell, to lay it out again the same way.
    snap: (Counters, u32),
    /// Top margin plus top border band.
    top: f32,
    /// The cell's content (`None`: not found, so never laid out again).
    blocks: Option<Blocks>,
    cpath: Vec<u32>,
    text: Option<CellText>,
    /// The styles of the paragraphs before and after the cell ([`beside_cell`]).
    around: (Option<String>, Option<String>),
    story: StoryRef,
    depth: usize,
    /// The cell's left edge, width and margins, and its vertical alignment.
    x: f32,
    w: f32,
    margins: [f32; 4],
    valign: VAlign,
}

/// A turned cell's lines `len` long placed in the cell (relative to the table's left and the
/// row's top): `laid` when it was laid out with that length already, else laid out again.
fn place_turned(ctx: &mut Ctx, tn: &TurnedAgain, len: f32, laid: Option<Vec<Placed>>) -> Vec<Placed> {
    let m = tn.margins;
    let mut across = tn.across;
    let again = laid.is_none() || (len - tn.len).abs() > 0.01;
    let mut cell_items = laid.unwrap_or_default();
    if again && let Some(blocks) = tn.blocks.as_ref() {
        // Same list numbers as the first layout: lay it out from the same counters.
        let now = (std::mem::replace(&mut ctx.counters, tn.snap.0.clone()), std::mem::replace(&mut ctx.eq_count, tn.snap.1));
        // From where its lines sat across the cell last time, for its objects' wrap
        // areas, in the frame the first layout had (as wide as the cell, 4pt at
        // least).
        let cw = (tn.w - m[1] - m[3]).max(4.0);
        let off = valign_offset(tn.valign, cw, tn.across);
        let (story, cpath, text, depth) = (tn.story, &tn.cpath, tn.text.as_ref(), tn.depth);
        let b = turned_box_aligned(ctx, (tn.turn, cw, len), tn.valign, off, &tn.snap, |ctx, tc| {
            let around = Around { before: tn.around.0.as_deref(), after: tn.around.1.as_deref() };
            turned_box(ctx, BoxInput { around, ..BoxInput::cell(story, blocks, cpath, len, text, depth) }, tc)
        });
        (cell_items, across) = (b.items, b.height.max(b.floats_bottom));
        (ctx.counters, ctx.eq_count) = now;
    }
    // Lines stack across the cell from its start edge (right for top-to-bottom text,
    // left for bottom-to-top); the vertical alignment moves them across it.
    let cw = (tn.w - m[1] - m[3]).max(0.0);
    let off = valign_offset(tn.valign, cw, across);
    let (ox, oy) = match tn.turn {
        TextDirection::Up => (tn.x + m[1] + off, tn.top + len),
        _ => (tn.x + m[1] + cw - off, tn.top),
    };
    // Floating pictures, shapes and text boxes anchored in the cell don't turn with
    // its text: they stand upright at their offsets from the cell (a vertical form's
    // text box anchored in a turned cell, placed beside the table). Word for Windows keeps them
    // upright too, but places them from where the turned text starts; that isn't matched.
    // Inline objects are drawn with their lines; a floating one's drawing, its area
    // and its text box's text are placed apart from them.
    // A group's text boxes too, each by the story it shows (a linked box's chain's).
    let mut boxes: Vec<StoryRef> = Vec::new();
    for it in &cell_items {
        let Placed::Object { wrap, text_box, story: s, path: p, off, .. } = it else { continue };
        if *wrap == wordcraft_doc::para::Wrap::Inline {
            continue;
        }
        let members = ctx.doc.para(*s, p).and_then(|para| para.object_at(*off)).map(|o| o.text_boxes()).unwrap_or_default();
        for id in members {
            boxes.push(StoryRef::Part(crate::textbox::shown_story(ctx, id)));
        }
        boxes.extend(text_box.map(StoryRef::Part));
    }
    for it in &mut cell_items {
        let upright = match it {
            Placed::Object { wrap, .. } => *wrap != wordcraft_doc::para::Wrap::Inline,
            Placed::Shape { .. } | Placed::Image { .. } | Placed::Graphic { .. } | Placed::Clip { .. } => true,
            Placed::Lines { story: s, .. } => boxes.contains(s),
            _ => false,
        };
        if upright {
            it.translate(tn.x + m[1], tn.top);
        } else {
            it.turn(tn.turn, ox, oy);
        }
    }
    cell_items
}

/// A turned cell's text laid out with line length `len`, its floating objects' wrap areas in its
/// frame ([`TurnedCell`]).
fn turned_box(ctx: &mut Ctx, input: BoxInput<'_>, cell: TurnedCell) -> BoxLayout {
    #[cfg(test)]
    TURNED_LAYOUTS.with(|n| n.set(n.get() + 1));
    ctx.turned_cell = Some(cell);
    ctx.turned_depth += 1;
    let b = layout_box(ctx, input);
    ctx.turned_depth -= 1;
    ctx.turned_cell = None;
    b
}

#[cfg(test)]
thread_local! {
    /// Turned cells laid out on this thread, to pin how often they are laid out.
    pub(crate) static TURNED_LAYOUTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

struct Turned {
    turn: TextDirection,
    /// Line length it was laid out with, and how far its lines reach across the cell.
    len: f32,
    across: f32,
    /// List counters and equation count before the cell, to lay it out again the same way.
    snap: (Counters, u32),
    /// Its table style parts and cell index in the row.
    region: Region,
    ci: usize,
    /// Top margin plus top border band.
    top: f32,
}

/// The number of grid columns of `t` ([`Table::cols`]), which walks every row (each row counted
/// as a step of [`crate::work`]).
fn grid_cols(t: &Table) -> usize {
    crate::work::steps(t.rows.len());
    t.cols()
}

/// How long the lines laid out in `items` are without the room they didn't use: the length
/// turned text needs so that nothing wraps.
fn natural_length(items: &[Placed]) -> f32 {
    let mut len = 0.0f32;
    for it in items {
        let Placed::Lines { para, l0, l1, x, .. } = it else { continue };
        let indents = para.rp.indent_left.max(0.0) + para.rp.indent_right.max(0.0) + para.rp.indent_first.max(0.0);
        for l in para.lines.get(*l0..*l1).unwrap_or(&[]) {
            let (mut lo, mut hi) = (f32::MAX, f32::MIN);
            for v in &l.vis {
                lo = lo.min(v.x);
                hi = hi.max(v.x + v.w);
            }
            if l.vis.is_empty()
                && let (Some(a), Some(b)) = (l.xs.first(), l.xs.last())
            {
                (lo, hi) = (*a, *b);
            }
            let hy = l.hyphen.map_or(0.0, |h| h.2);
            if hi >= lo {
                len = len.max(x.max(0.0) + hi - lo + hy + indents);
            }
        }
    }
    // A little slack, so laying the text out again at this length doesn't wrap it.
    len + 0.5
}

/// The table's style with its based-on chain merged.
fn table_style(ctx: &Ctx, t: &Table) -> Option<TableStyleProps> {
    ctx.doc.styles.table_style(t.props.style.as_deref()?)
}

/// The table's default cell margins: its own, else its style's, else Word's.
fn default_margins(t: &Table, style: Option<&TableStyleProps>) -> [f32; 4] {
    t.props.cell_margins.or(style.and_then(|s| s.parts.cell_margins)).unwrap_or(DEFAULT_MARGINS)
}

/// The default margins for the cells of `row`: each side its exceptions set
/// (`w:tblPrEx/w:tblCellMar`, an explicit 0 included), else the table's `defaults`.
fn row_margins(row: &wordcraft_doc::Row, defaults: [f32; 4]) -> [f32; 4] {
    let Some(props) = row.props.exceptions.as_ref() else { return defaults };
    let sides: [Option<f32>; 4] = match (props.cell_margins, props.partial_cell_margins) {
        (Some(m), _) => {
            let set = props.cell_margin_sides.unwrap_or([true; 4]);
            std::array::from_fn(|i| set.get(i).copied().unwrap_or(true).then(|| m.get(i).copied().unwrap_or(0.0)))
        }
        (None, Some(sides)) => sides,
        (None, None) => return defaults,
    };
    std::array::from_fn(|i| sides.get(i).copied().flatten().unwrap_or(defaults.get(i).copied().unwrap_or(0.0)))
}

/// The margins (top, left, bottom, right; points) of cell `cell` of row `row`: its own, else the
/// row's exceptions, else the table's defaults. The layout uses the left and right ones as they are (the app's ruler
/// measures a cell's indents from them) but gives every cell in a row the row's largest top and
/// bottom margins.
pub fn cell_margins(doc: &wordcraft_doc::Document, t: &Table, row: usize, cell: usize) -> [f32; 4] {
    let style = t.props.style.as_deref().and_then(|id| doc.styles.table_style(id));
    let defaults = default_margins(t, style.as_ref());
    let Some(row) = t.rows.get(row) else { return defaults };
    let defaults = row_margins(row, defaults);
    row.cells.get(cell).map_or(defaults, |cell| cell.props.resolved_margins(defaults))
}

/// The most paragraphs [`measure_table_columns`] lays out: a huge table is measured by its first
/// rows only, so AutoFit stays quick.
const MEASURE_BUDGET: usize = 4000;
/// The line length paragraphs are measured at: wide enough that nothing real wraps.
pub(crate) const MEASURE_WIDE: f32 = 15_840.0;
/// What an empty cell's text needs (about a paragraph mark), points.
const EMPTY_TEXT: f32 = 12.0;

/// What one paragraph needs: the longest run of text without a break opportunity (`min`) and
/// its longest line when nothing wraps (`max`), indents included.
fn measure_para(p: &wordcraft_doc::Paragraph, env: &crate::para::ParaEnv, styles: &wordcraft_doc::resolve::StyleResolver<'_>) -> (f32, f32) {
    use crate::para::ClKind;
    let pl = crate::para::layout_para_with_styles(p, env, styles);
    if let Some(widths) = hanging_content(&pl) {
        return widths;
    }
    let rp = &pl.rp;
    let indents = rp.indent_left.max(0.0) + rp.indent_right.max(0.0) + rp.indent_first.max(0.0);
    let (mut word, mut min) = (0.0f32, 0.0f32);
    let tails = field_tails(pl.clusters.as_slice());
    for (c, &tail) in pl.clusters.iter().zip(&tails) {
        match c.kind {
            _ if tail => {}
            ClKind::Text | ClKind::Object(_) => word += c.adv.max(0.0),
            ClKind::Marker => {}
            _ => {
                min = min.max(word);
                word = 0.0;
            }
        }
        if c.break_after {
            min = min.max(word);
            word = 0.0;
        }
    }
    min = min.max(word);
    let mut max = 0.0f32;
    for l in &pl.lines {
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for k in l.c0..l.c1 {
            let (Some(c), Some(a), Some(b)) = (pl.clusters.get(k), l.cl_left(k), l.cl_right(k)) else { continue };
            lo = lo.min(a.min(b));
            if !matches!(c.kind, ClKind::Space | ClKind::Marker | ClKind::LineBreak | ClKind::PageBreak | ClKind::ColumnBreak) {
                hi = hi.max(a.max(b));
            }
        }
        if hi > lo {
            max = max.max(hi - lo + l.hyphen.map_or(0.0, |h| h.2));
        }
    }
    let min = if min.is_finite() { min } else { 0.0 };
    let max = if max.is_finite() { max.max(min) } else { min };
    (min + indents, max + indents)
}

/// Which clusters are a field result's words after its first break opportunity. A result is
/// laid out in pieces that all carry the field's source range. Word widens a column for the
/// result's first word (with the text touching it before the field) but not for the result's
/// later words, which wrap in whatever width the column gets.
fn field_tails(clusters: &[crate::para::Cluster]) -> Vec<bool> {
    use crate::para::ClKind;
    let piece = |c: &crate::para::Cluster| matches!(c.kind, ClKind::Text | ClKind::Space);
    let same =
        |a: &crate::para::Cluster, b: Option<&crate::para::Cluster>| b.is_some_and(|b| piece(a) && piece(b) && (a.start, a.end) == (b.start, b.end));
    let mut tails = Vec::with_capacity(clusters.len());
    let mut tail = false;
    for (k, c) in clusters.iter().enumerate() {
        if !same(c, k.checked_sub(1).and_then(|i| clusters.get(i))) {
            tail = false;
        }
        tails.push(tail);
        tail |= c.break_after && same(c, clusters.get(k + 1));
    }
    tails
}

/// What each grid column of `t` needs for AutoFit to Contents, as (narrowest, widest) in points
/// with cell margins included: the narrowest fits each cell's longest word (text that can't
/// wrap), the widest fits every paragraph on one line. A cell spanning several columns spreads
/// what its columns lack over them. Paragraphs are laid out with the table style's formatting;
/// after [`MEASURE_BUDGET`] paragraphs the remaining rows are skipped.
pub fn measure_table_columns(doc: &wordcraft_doc::Document, t: &Table) -> Vec<(f32, f32)> {
    use wordcraft_doc::Block;
    let styles = wordcraft_doc::resolve::StyleResolver::new(&doc.styles);
    let style = t.props.style.as_deref().and_then(|id| doc.styles.table_style(id));
    let margins_def = default_margins(t, style.as_ref());
    let ncols = grid_cols(t).clamp(1, wordcraft_doc::table::MAX_COLS);
    let fields = crate::FieldCtx::default();
    let font_substitutes = crate::FontSubstitutes::default();
    let mut cols = vec![(0.0f32, 0.0f32); ncols];
    let mut measured = vec![false; ncols];
    // Cells spanning several columns: (first column, span, min, max), applied after the others.
    let mut spanned: Vec<(usize, usize, f32, f32)> = Vec::new();
    let mut budget = MEASURE_BUDGET;
    let bands = bands_of(t, style.as_ref());
    let tb = table_borders(t, style.as_ref());
    'rows: for (ri, row) in t.rows.iter().enumerate() {
        let margins_def = row_margins(row, margins_def);
        let mut g = row.first_grid();
        for (ci, cell) in row.cells.iter().enumerate() {
            let span = cell.span();
            let margins = cell.props.resolved_margins(margins_def);
            // What thick side borders keep clear counts too ([`text_insets`]).
            let (l, r) = text_insets(t, (style.as_ref(), &bands, &tb), (ri, ci, g), ncols, (margins[1].max(0.0), margins[3].max(0.0)));
            let side = l + r;
            let text = style.as_ref().map(|st| region_text(st, region_of(&bands, t, ri, g, span, ncols)));
            let env = crate::para::ParaEnv {
                doc,
                width: MEASURE_WIDE,
                label: None,
                fields: &fields,
                show_hidden: false,
                show_optional_hyphens: false,
                field_codes: false,
                hide_deleted: Default::default(),
                table: text.as_ref(),
                proofing: None,
                typing_word: None,
                // Measurement uses a fixed environment (like show_hidden/proofing above).
                numeral: crate::NumeralMode::default(),
                exclusions: &[],
                space_before: 0.0,
                eq_number: 0,
                read_line_spacing: None,
                text_spacing: false,
                grid: crate::para::Grid::default(),
                fitted: &[],
                draft_font: None,
                font_substitutes: &font_substitutes,
                fit_cell: false,
            };
            let (mut min, mut max) = (EMPTY_TEXT, EMPTY_TEXT);
            if cell.props.vmerge != VMerge::Continue && !cell.props.text_direction.is_turned() {
                for b in &cell.blocks {
                    match &**b {
                        Block::SubDocument(_) => {}
                        Block::Para(p) => {
                            if budget == 0 {
                                break 'rows;
                            }
                            budget -= 1;
                            let (a, b) = measure_para(p, &env, &styles);
                            min = min.max(a);
                            max = max.max(b);
                        }
                        // A nested table keeps its own column widths.
                        Block::Table(inner) => {
                            let w: f32 = inner.grid.iter().filter(|w| w.is_finite()).map(|w| w.clamp(0.0, 1584.0)).sum();
                            min = min.max(w);
                            max = max.max(w);
                        }
                    }
                }
            }
            let (min, max) = ((min + side).min(1584.0), (max + side).min(1584.0));
            if let Some(covered) = measured.get_mut(g..(g + span).min(ncols)) {
                covered.fill(true);
            }
            if span == 1 {
                if let Some(c) = cols.get_mut(g) {
                    c.0 = c.0.max(min);
                    c.1 = c.1.max(max);
                }
            } else {
                spanned.push((g, span, min, max));
            }
            g += span;
        }
        spanned.extend(row_gaps(row, g).map(|(g, span, w)| (g, span, w, w)));
    }
    for (g, span, min, max) in spanned {
        let Some(cs) = cols.get_mut(g..(g + span).min(ncols)) else { continue };
        if cs.is_empty() {
            continue;
        }
        let n = cs.len() as f32;
        let (have_min, have_max) = cs.iter().fold((0.0, 0.0), |(a, b), c| (a + c.0, b + c.1));
        for c in cs.iter_mut() {
            c.0 += ((min - have_min) / n).max(0.0);
            c.1 += ((max - have_max) / n).max(0.0);
            c.1 = c.1.max(c.0);
        }
    }
    // Columns outside completed cell measurements retain the default margin floor.
    let floor = margins_def[1].max(0.0) + margins_def[3].max(0.0) + EMPTY_TEXT;
    for (column, measured) in cols.iter_mut().zip(measured) {
        if !measured {
            column.0 = column.0.max(floor);
        }
        column.1 = column.1.max(column.0);
    }
    cols
}

/// Column widths for AutoFit to Contents, the way Word shares the room: every column gets its
/// widest content when that all fits in `avail`; otherwise each gets its narrowest plus a share
/// of the remaining room in proportion to how much wider its content would like to be. When
/// even the narrowest widths don't fit, the columns keep them (the table runs past the margin,
/// as in Word).
pub fn autofit_widths(cols: &[(f32, f32)], avail: f32) -> Vec<f32> {
    let clean = |v: f32| if v.is_finite() { v.clamp(0.0, 1584.0) } else { 0.0 };
    let cols: Vec<(f32, f32)> = cols.iter().map(|&(a, b)| (clean(a), clean(b).max(clean(a)))).collect();
    let avail = clean(avail);
    let (sum_min, sum_max) = cols.iter().fold((0.0f32, 0.0f32), |(a, b), c| (a + c.0, b + c.1));
    if sum_max <= avail {
        return cols.iter().map(|c| c.1).collect();
    }
    if sum_min >= avail || sum_max <= sum_min {
        return cols.iter().map(|c| c.0).collect();
    }
    let k = (avail - sum_min) / (sum_max - sum_min);
    cols.iter().map(|c| c.0 + (c.1 - c.0) * k).collect()
}

/// How far an older-mode document (compatibility mode below 15) moves a floating table out past
/// its offset: the table's default left cell margin (`w:tblCellMar`, else its style's, else
/// Word's), so text in cells using it lines up with the offset. An inline table moves out by its
/// first cell's own margin instead (`table_frame`, #6973); a floating one with a first cell
/// margin of its own was not measured.
///
/// A first cell's start border wider than twice that margin moves it out by half that border
/// instead, so the text it keeps clear of the border still lines up (measured in Word for Windows,
/// mode 14: 6 pt borders and 0.75 pt margins, the table's own and a row exception's).
pub(crate) fn first_cell_left_inset(ctx: &Ctx, t: &Table) -> f32 {
    let style = table_style(ctx, t);
    let margins_def = default_margins(t, style.as_ref());
    side_inset(margins_def[1], legacy_start_border(t, style.as_ref(), &table_borders(t, style.as_ref())))
}

/// The first cell's start border a table before Word 2013's layout lines its text up past
/// ([`first_cell_left_inset`]); none with spacing between cells, whose borders stand inside the
/// table's edge (not measured).
fn legacy_start_border(t: &Table, style: Option<&TableStyleProps>, tborders: &Borders) -> Option<Border> {
    if cell_spacing(t, t.rows.first()).is_some() {
        return None;
    }
    first_row_side(t, style, grid_cols(t).max(1), tborders, 0, false)
}

/// What a table style gives the cells in one set of parts: shading, vertical alignment and each
/// part's cell borders, lowest precedence first.
struct RegionLook {
    fill: Option<Rgb>,
    v_align: Option<VAlign>,
    borders: Vec<(TablePart, Borders)>,
    /// The cells' diagonals, the whole table's included.
    diagonals: CellDiagonals,
}

/// A cell's shading: its own colour, else its table style's (`styled`), unless its own No Color
/// (`w:fill="auto"`) covers that.
fn cell_fill(props: &wordcraft_doc::props::CellProps, styled: Option<Rgb>) -> Option<Rgb> {
    props.shading.or(if props.shading_auto { None } else { styled })
}

fn region_look(st: &TableStyleProps, region: Region) -> RegionLook {
    let mut out = RegionLook { fill: None, v_align: None, borders: Vec::new(), diagonals: CellDiagonals::default() };
    for part in region.iter() {
        let f = st.part(part);
        // A part that says "no colour" with `w:fill="auto"` covers the parts below it.
        out.fill = st.parts.fill_over(part, out.fill);
        out.v_align = f.v_align.or(out.v_align);
        out.diagonals.overlay(&f.diagonals);
        // The whole table's borders are the table borders, applied on their own.
        if part != TablePart::WholeTable
            && let Some(b) = f.borders
        {
            out.borders.push((part, b));
        }
    }
    out
}

/// A cell's borders from the table style's parts it is in ([`wordcraft_doc::styles::part_borders`]).
/// A side away from the table's edge already holds the part's inside line there.
fn region_borders(parts: &[(TablePart, Borders)], rows: (usize, usize), edges: (bool, bool)) -> Borders {
    wordcraft_doc::styles::part_borders(parts, rows, edges)
}

/// A cell's start (left) or `end` (right) border: its own, else the row's exceptions
/// (`w:tblPrEx`), the table style's conditional parts (`region`, from [`region_borders`]), the
/// table's. Each but the cell's and the style parts' gives its outer side on the table's edge and
/// its inside line elsewhere.
fn cell_side_border(own: &Borders, row: &Borders, region: &Borders, table: &Borders, outer: bool, end: bool) -> Option<Border> {
    let side = |b: &Borders| if end { b.right } else { b.left };
    let away = |b: &Borders| if outer { side(b) } else { b.inside_v };
    side(own).or(away(row)).or(side(region)).or(away(table))
}

/// The borders the layout draws for cell `ci` of row `ri`, before a right-to-left table mirrors
/// them: the cell's own, then its row's table property exceptions, then the table style's
/// conditional parts it is in, then the table's outer or inside borders. Home › Borders toggles
/// on these, so a line the table style shows counts as shown (#7874). For many cells of one
/// table, [`CellBorders`] resolves the table's part once.
pub fn cell_borders(doc: &wordcraft_doc::Document, t: &Table, ri: usize, ci: usize) -> Borders {
    CellBorders::new(doc, t).of(ri, ci)
}

/// [`cell_borders`] for the cells of one table: its style, borders and grid width resolved once.
pub struct CellBorders<'a> {
    t: &'a Table,
    style: Option<TableStyleProps>,
    bands: TableBands,
    tborders: Borders,
    ncols: usize,
}

impl<'a> CellBorders<'a> {
    pub fn new(doc: &wordcraft_doc::Document, t: &'a Table) -> Self {
        let style = t.props.style.as_deref().and_then(|id| doc.styles.table_style(id));
        let tborders = table_borders(t, style.as_ref());
        let bands = bands_of(t, style.as_ref());
        CellBorders { t, style, bands, tborders, ncols: grid_cols(t).max(1) }
    }

    /// The borders cell `ci` of row `ri` draws, as [`cell_borders`] gives them.
    pub fn of(&self, ri: usize, ci: usize) -> Borders {
        let t = self.t;
        let Some(cell) = t.rows.get(ri).and_then(|row| row.cells.get(ci)) else { return Borders::default() };
        let (g, span) = (t.grid_col(ri, ci), cell.span());
        let look = self.style.as_ref().map(|st| region_look(st, region_of(&self.bands, t, ri, g, span, self.ncols)));
        resolved_cell_borders(t, ri, ci, (g, span, self.ncols), look.as_ref().map(|l| l.borders.as_slice()), self.tborders)
    }
}

/// [`cell_borders`] for cell `ci` of row `ri`, which starts at grid column `g` and is `span`
/// columns wide in a table of `ncols`, given its style `parts` and the table borders `tb`.
fn resolved_cell_borders(
    t: &Table,
    ri: usize,
    ci: usize,
    (g, span, ncols): (usize, usize, usize),
    parts: Option<&[(TablePart, Borders)]>,
    tb: Borders,
) -> Borders {
    let nrows = t.rows.len();
    let Some(row) = t.rows.get(ri) else { return Borders::default() };
    // Effective borders: cell > table (outer vs inside).
    let edge = |own: Option<Border>, outer: bool, outer_b: Option<Border>, inner_b: Option<Border>| own.or(if outer { outer_b } else { inner_b });
    let cb = row.cells.get(ci).and_then(|c| c.props.borders).unwrap_or_default();
    // A row's table property exceptions (`w:tblPrEx`) override the table's borders for its cells.
    let row_borders = row.props.exceptions.as_ref().and_then(|e| e.borders).unwrap_or_default();
    // A row that skips grid columns (`w:gridBefore`/`w:gridAfter`) has its edge at its own
    // first and last cell.
    let (first_g, last_g) = (g == row.first_grid(), g + span >= ncols.saturating_sub(row.grid_after()));
    let rb = parts.map(|p| region_borders(p, (ri, nrows), (first_g, last_g))).unwrap_or_default();
    Borders {
        top: edge(cb.top.or(if ri == 0 { row_borders.top } else { row_borders.between }).or(rb.top), ri == 0, tb.top, tb.between),
        bottom: edge(
            cb.bottom.or(if ri + 1 == nrows { row_borders.bottom } else { row_borders.between }).or(rb.bottom),
            ri + 1 == nrows,
            tb.bottom,
            tb.between,
        ),
        left: cell_side_border(&cb, &row_borders, &rb, &tb, first_g, false),
        right: cell_side_border(&cb, &row_borders, &rb, &tb, last_g, true),
        between: None,
        inside_v: None,
    }
}

/// Half of a visible border: the part of it outside the edge it is centred on.
fn outer_half(b: Option<Border>) -> f32 {
    b.filter(Border::is_visible).map_or(0.0, |b| b.width.clamp(0.0, 12.0) / 2.0)
}

/// The cell at index `ci` of row `ri`, at grid column `g` of `ncols`: its logical start (left)
/// and end (right) borders as `layout_table` resolves them ([`cell_side_border`]), the table
/// style's conditional parts included. A right-to-left table draws them mirrored.
fn cell_sides(
    t: &Table,
    style: Option<&TableStyleProps>,
    bands: &TableBands,
    tb: &Borders,
    (ri, ci, g): (usize, usize, usize),
    ncols: usize,
) -> (Option<Border>, Option<Border>) {
    let Some(row) = t.rows.get(ri) else { return (None, None) };
    let Some(cell) = row.cells.get(ci) else { return (None, None) };
    let span = cell.span();
    let edges = (g == row.first_grid(), g.saturating_add(span) >= ncols.saturating_sub(row.grid_after()));
    let region = style
        .map(|st| region_borders(&region_look(st, region_of(bands, t, ri, g, span, ncols)).borders, (ri, t.rows.len()), edges))
        .unwrap_or_default();
    let row_b = row.props.exceptions.as_ref().and_then(|e| e.borders).unwrap_or_default();
    let own = cell.props.borders.unwrap_or_default();
    (cell_side_border(&own, &row_b, &region, tb, edges.0, false), cell_side_border(&own, &row_b, &region, tb, edges.1, true))
}

/// How far in from its left edge a cell's text starts, its left margin being `m` and its start
/// border `border` ([`text_insets`]).
fn side_inset(m: f32, border: Option<Border>) -> f32 {
    m.max(outer_half(border))
}

/// How far in from its left and right edges the text of the cell at index `ci` of row `ri`, at
/// grid column `g`, sits, its left and right margins being `ml` and `mr`. Measured in Word for
/// Windows (two-column tables, 0.5 to 6 pt borders, 0.25 to 3 pt margins, compatibility modes 14
/// and 15, left to right and right to left):
///
/// - The text starts at the left margin or half the cell's own start border (`w:left`), whichever
///   is wider, from the left edge, in a right-to-left table too: Word doesn't mirror a cell's text
///   insets, only its borders.
/// - The text is as wide as the cell less both margins, or less half the border painted on each
///   edge, whichever leaves less. On an edge two cells share, the wider of their borders is
///   painted.
///
/// So a border wider than twice the margin keeps the text clear of it, and a cell beside a wider
/// neighbour's border starts its text where it would anyway (under that border, as Word draws it)
/// but gives up the width. With spacing between cells (`spaced`) each cell draws its own borders,
/// so no edge is shared (not measured).
fn text_insets(
    t: &Table,
    (style, bands, tb): (Option<&TableStyleProps>, &TableBands, &Borders),
    (ri, ci, g): (usize, usize, usize),
    ncols: usize,
    (ml, mr): (f32, f32),
) -> (f32, f32) {
    let Some(row) = t.rows.get(ri) else { return (ml, mr) };
    let own = cell_sides(t, style, bands, tb, (ri, ci, g), ncols);
    let shared = cell_spacing(t, Some(row)).is_none();
    let wider = |a: Option<Border>, b: Option<Border>| outer_half(a).max(outer_half(b));
    // The neighbours' grid columns from this cell's: no walk along the row.
    let prev_end = ci.checked_sub(1).filter(|_| shared).and_then(|p| {
        let pg = g.saturating_sub(row.cells.get(p).map_or(1, |c| c.span()));
        cell_sides(t, style, bands, tb, (ri, p, pg), ncols).1
    });
    let next_g = g.saturating_add(row.cells.get(ci).map_or(1, |c| c.span()));
    let next_start = (shared && ci + 1 < row.cells.len()).then(|| cell_sides(t, style, bands, tb, (ri, ci + 1, next_g), ncols).0).flatten();
    // A right-to-left table paints a cell's start border on its right and the next cell is on
    // its left.
    let (left_edge, right_edge) =
        if t.props.bidi_visual { (wider(own.1, next_start), wider(own.0, prev_end)) } else { (wider(own.0, prev_end), wider(own.1, next_start)) };
    let left = side_inset(ml, own.0);
    let total = (ml + mr).max(left_edge + right_edge);
    (left, (total - left).max(0.0))
}

struct CellBox {
    items: Vec<Placed>,
    h: f32,
    x: f32,
    w: f32,
    valign: VAlign,
    fill: Option<Rgb>,
    borders: Borders,
    /// Its diagonals: its own, else its table style's.
    diagonals: CellDiagonals,
    vmerge: VMerge,
    margins: [f32; 4],
    g: usize,
    span: usize,
    /// Turned text: `items` are still in the turned frame (placed in the second pass).
    turned: Option<Turned>,
    /// Where the content ends below the cell's top (before vertical alignment).
    end: f32,
    /// The border the cell would have at its top in the table's first row, and how much wider
    /// its band is than the one the cell's content is laid out under (see [`PageTop`]).
    opening: Option<Border>,
    lift: f32,
}

/// Most spacing between cells (points) layout honours; bounds hostile input.
const MAX_CELL_SPACING: f32 = 144.0;

/// The spacing between cells (`w:tblCellSpacing`) for a row: its own, else the table's; `None`
/// when neither sets it. Every gap between cells, and between the table's edge and its outer
/// cells, is twice it. Set at all, even to 0 (tables pasted from web pages), it separates the
/// cells: each draws its own four borders, each taking its room (Word 365, 2026-11: a 0.75 pt
/// border round every cell steps rows 13.5 pt apart with spacing 0, 12.75 pt without spacing).
fn cell_spacing(t: &Table, row: Option<&Row>) -> Option<f32> {
    let s = row.and_then(|r| r.props.cell_spacing).or(t.props.cell_spacing)?;
    Some(if s.is_finite() { s.clamp(0.0, MAX_CELL_SPACING) } else { 0.0 })
}

/// The room a visible border takes (its drawn width, bounded).
/// The least height of each part of an at-least `row` split across pages: its height and `around`
/// (the cells' margins and the border bands round the part); zero for any other row.
fn at_least_floor(row: &wordcraft_doc::Row, around: f32) -> f32 {
    match (row.props.height, row.props.height_rule) {
        (Some(h), HeightRule::AtLeast) if h > 0.0 => h + around,
        _ => 0.0,
    }
}

fn border_band(b: Option<Border>) -> f32 {
    b.filter(Border::is_visible).map_or(0.0, |b| b.drawn_width().clamp(0.0, 12.0))
}

struct TableFrame {
    ncols: usize,
    colx: Vec<f32>,
    acc: f32,
    total: f32,
    margins_def: [f32; 4],
    tborders: Borders,
    rtl: bool,
    x: f32,
}

/// The table's preferred width as `(percentage, points)`. Word takes a width stated in the
/// FIRST row's table property exceptions (`w:tblPrEx/w:tblW`) as the whole table's, in place of
/// its own `w:tblW`, and ignores one in any later row ([MS-OI29500] 2.1.167; Word-measured). A
/// zero or non-finite exception width counts as automatic, so the table keeps its own.
fn preferred_width(t: &Table) -> (Option<f32>, Option<f32>) {
    let stated = |v: Option<f32>| v.filter(|w| w.is_finite() && *w > 0.0);
    if let Some(e) = t.rows.first().and_then(|r| r.props.exceptions.as_ref()) {
        let (pct, width) = (stated(e.width_pct), stated(e.width));
        if pct.is_some() || width.is_some() {
            return (pct, width);
        }
    }
    (t.props.width_pct, t.props.width)
}

/// The table's borders: its style's, overlaid by its own side by side.
fn table_borders(t: &Table, style: Option<&TableStyleProps>) -> Borders {
    let mut borders = style.and_then(|s| s.parts.borders).unwrap_or_default();
    if let Some(own) = t.props.borders {
        borders.overlay(&own);
    }
    borders
}

/// What of the width it is given a table whose width comes from its columns cannot use
/// (measured on Word with synthetic documents: the table start-aligned, centred and end-aligned,
/// floating, in a text box, in a cell and in a section's column):
/// - from Word 2013's layout on (compatibility mode 15), its indent and the outer halves of its
///   outer borders, which stand inside the margins;
/// - before it, its indent less its outer cell margins: the table starts its first cell's start
///   margin before the margin and may run its last cell's end margin past the other one, its
///   borders centred on those edges.
///
/// A centred, end-aligned or floating table has no indent: a floating one has the same room
/// wherever it is put, and runs off the page from there.
fn outside(ctx: &Ctx, t: &Table, margins_def: [f32; 4], tborders: &Borders) -> f32 {
    let placed = t.props.float.is_some() || matches!(t.props.align, Some(Align::Center | Align::Right));
    let indent = if placed { 0.0 } else { t.props.indent.unwrap_or(0.0) };
    let row = t.rows.first();
    let (first, last) = (row.and_then(|r| r.cells.first()), row.and_then(|r| r.cells.last()));
    if ctx.doc.settings.compat_mode >= 15 {
        let half =
            |own: Option<Border>, table: Option<Border>| own.or(table).filter(Border::is_visible).map_or(0.0, |b| b.width.clamp(0.0, 12.0) / 2.0);
        let start = half(first.and_then(|c| c.props.borders.and_then(|b| b.left)), tborders.left);
        let end = half(last.and_then(|c| c.props.borders.and_then(|b| b.right)), tborders.right);
        indent + start + end
    } else {
        let margins = |c: Option<&wordcraft_doc::Cell>| c.map_or(margins_def, |c| c.props.resolved_margins(margins_def));
        indent - margins(first)[1] - margins(last)[3]
    }
}

/// The room a table whose width comes from its columns has in `avail`: Word narrows the table
/// to it (see [`outside`]).
fn own_room(ctx: &Ctx, t: &Table, avail: f32, margins_def: [f32; 4], tborders: &Borders) -> f32 {
    let room = avail - outside(ctx, t, margins_def, tborders);
    if room.is_finite() && room > 0.0 { room } else { avail }
}

/// The columns of a table whose width comes from its columns, as Word takes them, whatever the
/// saved grid says: each as wide as the widest of the cells that occupy it alone, and what a
/// cell over several columns lacks goes to the last of them. An automatic cell asks for
/// nothing. (Measured: cells of 100 and 250 pt over a grid of 150 and 332 make a 350 pt table;
/// rows giving a column 50 and 60 pt make it 60; a 200 pt cell over columns of 50 and 60 makes
/// them 50 and 150.) `None`, the grid standing, when a cell gives a percentage or a width that
/// is no number, or a column has no cell of its own with a width.
fn cell_widths(t: &Table, ncols: usize) -> Option<Vec<f32>> {
    let mut widths = vec![0.0f32; ncols];
    let mut spans = Vec::new();
    for row in &t.rows {
        let mut g = row.first_grid();
        for cell in &row.cells {
            let span = cell.span();
            if cell.props.width_pct.is_some() {
                return None;
            }
            match cell.props.width {
                Some(w) if w.is_finite() && w > 0.0 && span == 1 => {
                    let col = widths.get_mut(g)?;
                    *col = col.max(w.min(UNBOUNDED));
                }
                Some(w) if w.is_finite() && w > 0.0 => spans.push((g, span, w.min(UNBOUNDED))),
                Some(w) if !w.is_finite() => return None,
                _ => {}
            }
            g = g.saturating_add(span);
        }
    }
    if widths.iter().any(|w| *w <= 0.0) {
        return None;
    }
    // Left to right by their last columns: a cell over several columns is settled once the
    // columns before its last one are, so the order of the rows doesn't change the result.
    spans.sort_by_key(|&(g, span, _)| g.saturating_add(span));
    for (g, span, w) in spans {
        let cols = widths.get_mut(g..g.saturating_add(span).min(ncols))?;
        let lack = w - cols.iter().sum::<f32>();
        if lack > 0.0
            && let Some(last) = cols.last_mut()
        {
            *last += lack;
        }
    }
    Some(widths)
}

/// The table's column widths before autofit: its grid, or equal shares of `avail` without one,
/// then the cells' absolute and percentage widths. Nested measurement needs the same preferred
/// weights as layout before sharing span minima. Rows that outrank a stale grid
/// ([`stale_grid_widths`]) were measured in Word from compatibility mode 12 on; in mode 11 Word
/// still autofits from the grid (`table_no_wrap::n1_no_cell_set_not_to_wrap_is_unchanged`).
fn preferred_grid(t: &Table, avail: f32, compat_mode: u32) -> Vec<f32> {
    let ncols = grid_cols(t).max(1);
    let mut grid: Vec<f32> = if t.grid.len() == ncols {
        // Grid units can be narrower than a text box, including omitted row-end columns.
        t.grid.iter().copied().map(wordcraft_doc::table::grid_col_width).collect()
    } else {
        vec![avail / ncols as f32; ncols]
    };
    if compat_mode >= 12 {
        apply_cell_widths(t, &mut grid);
    } else {
        apply_cell_edges(t, &mut grid);
    }
    apply_pct_widths(t, &mut grid, avail);
    grid
}

/// How much wider than the text a percentage width's base is. Before Word 2013 layout
/// (compatibility mode 15) a start-aligned table is outdented by its left cell margin so the cell
/// text lines up with the body text, and its percentage is of the text width plus the table's
/// left and right default cell margins, so a 100% table's cell text spans the text width.
///
/// When cells set their own margins, the base adds the left margin of the first row's first cell
/// and the right margin of the first row's last cell, each as that cell resolves it; margins of
/// other cells do not count.
///
/// Measured for top-level body tables (autofit and fixed, with and without an indent, in modes
/// 11, 12 and 14, with and without cell margins of their own) and assumed for top-level header
/// and footer tables, which share the section's width. Not measured, so they keep the text width
/// as the base: nested tables and tables in notes or text boxes, percentages over 100%, floating
/// tables and right-to-left tables. Centred and end-aligned tables (modes 11, 12 and 14, fixed
/// and autofit) take the same base: a centred one is centred on the text, and an end-aligned
/// one's last cell's text ends at the right margin. Also not measured, and taken from
/// the first row as above: rows whose last cells set different margins, rows with different
/// numbers of cells, and rows that skip grid columns before or after their cells.
fn legacy_pct_margins(ctx: &Ctx, story: StoryRef, t: &Table, depth: usize, style: Option<&TableStyleProps>) -> f32 {
    if !legacy_pct_measured(ctx, story, t, depth) {
        return 0.0;
    }
    let def = default_margins(t, style);
    let cells = t.rows.first().map(|r| r.cells.as_slice()).unwrap_or_default();
    let left = cells.first().map_or(def, |c| c.props.resolved_margins(def))[1];
    let right = cells.last().map_or(def, |c| c.props.resolved_margins(def))[3];
    side_margin(left) + side_margin(right)
}

/// A cell margin as the percentage base and its outdent count it: finite and in range.
fn side_margin(v: f32) -> f32 {
    if v.is_finite() { v.clamp(0.0, 1584.0) } else { 0.0 }
}

/// Whether `legacy_pct_margins` widens this table's percentage base (the measured cases).
fn legacy_pct_measured(ctx: &Ctx, story: StoryRef, t: &Table, depth: usize) -> bool {
    let top_level = depth <= 1
        && match story {
            StoryRef::Body => true,
            StoryRef::Part(id) => {
                ctx.doc.parts.get(&id).is_some_and(|p| matches!(p.kind, wordcraft_doc::PartKind::Header | wordcraft_doc::PartKind::Footer))
            }
        };
    ctx.doc.settings.compat_mode < 15
        && top_level
        && preferred_width(t).0.is_some_and(|p| p > 0.0 && p <= 100.0)
        && t.props.float.is_none()
        && !t.props.bidi_visual
}

fn table_frame(ctx: &mut Ctx, story: StoryRef, t: &Table, avail: f32, depth: usize, in_cell: bool, style: Option<&TableStyleProps>) -> TableFrame {
    let ncols = grid_cols(t).max(1);
    // Whether the table ran past the room it had into the margins (`w:growAutofit`).
    let mut grown = false;
    // A top-level table in an inherited header or footer takes its share of the defining
    // section's width (`Ctx::pct_base`).
    let pct_base = if depth <= 1 { ctx.pct_base.unwrap_or(avail) } else { avail };
    let pct_base = pct_base + legacy_pct_margins(ctx, story, t, depth, style);
    let tborders = table_borders(t, style);
    let new_borders = ctx.doc.settings.compat_mode >= 15;
    let halves = OuterHalves::of(t, style, ncols, &tborders, new_borders);
    let (start_half, end_half) = (halves.start, halves.end);
    // The tables measured were fixed ones whose cells give no percentage. An AutoFit table, or one
    // whose cells give percentages (`apply_pct_widths`), keeps the whole base, as before: the
    // tests of those (`a_table_with_a_preferred_width_and_automatic_cells_follows_its_content`,
    // `percentage_cell_widths_size_the_columns_whichever_rows_ask`) fill the text width.
    let shares = || t.rows.iter().any(|r| r.cells.iter().any(|c| c.props.width_pct.is_some()));
    let target = match preferred_width(t) {
        // Word keeps a percentage past 100%; the cap only bounds hostile input. From Word 2013
        // (compatibility mode 15) the columns are that share of the room left after the halves
        // of the outer borders standing outside the edges: 50% of 451.3pt with 6pt lines is
        // 222.65pt. A width in points is the columns' own (measured in Word for Windows, 25% to
        // 120%, equal and unequal lines).
        (Some(p), _) if p > 0.0 => {
            let room = if new_borders && t.props.fixed && !shares() { (pct_base - start_half - end_half).max(0.0) } else { pct_base };
            Some(room * (p / 100.0).min(MAX_WIDTH_SHARE))
        }
        (_, Some(w)) if w > 0.0 => Some(w),
        _ => None,
    };
    // Whether the table's width comes from its columns (no `w:tblW` of its own, not fixed).
    let by_columns = target.is_none() && !t.props.fixed;
    let mut grid = preferred_grid(t, avail, ctx.doc.settings.compat_mode);
    if by_columns && let Some(widths) = cell_widths(t, ncols) {
        grid = widths;
    }
    let mut total: f32 = grid.iter().sum();
    if let Some(tw) = target {
        if total > 0.0 && total < 1.0 {
            // Divide first: a tiny positive total can overflow the scale factor.
            grid.iter_mut().for_each(|w| *w = (*w / total) * tw);
        } else {
            let k = tw / total.max(1.0);
            grid.iter_mut().for_each(|w| *w *= k);
        }
        total = tw;
    }
    let margins_def = default_margins(t, style);
    // An autofit table whose width comes from its columns (no `w:tblW` of its own) is squeezed
    // into its room when they add up to more, however little; the preferred widths are kept for
    // `autofit` to share the room out by. A table that sets its own width keeps it, past the
    // margin and even past the page (Word, observed with synthetic documents: 1.1 to 2 times the
    // text area).
    // Cells that give percentages share the table's width: those are narrowed in proportion, and
    // their room is `apply_pct_widths`'s, not narrowed by the outer borders (not measured here).
    let room = if by_columns && !shares() { own_room(ctx, t, avail, margins_def, &tborders) } else { avail };
    let preferred = (by_columns && !shares()).then(|| grid.clone());
    if by_columns && total > room + 0.01 {
        let k = room / total.max(1.0);
        grid.iter_mut().for_each(|w| *w *= k);
        total = room;
    }
    if !t.props.fixed {
        // Measuring lays paragraphs out once more; it mustn't count their equations twice.
        let eq_count = ctx.eq_count;
        let content = column_content(ctx, story, t, style, depth, &grid);
        ctx.eq_count = eq_count;
        if let Some(content) = content {
            let pins = no_wrap_widths(t, grid.len());
            pin_no_wrap(&mut grid, &pins, total);
            // Automatic and point-width tables before Word 2013's layout may grow to the cell
            // margins beyond the text area: their first cell's text stands at the left margin.
            // Percentage widths keep their separately measured reach. A table with a point width
            // grows only once its columns can give no more (the cap below).
            let legacy_reach = !preferred_width(t).0.is_some_and(|p| p > 0.0) && ctx.doc.settings.compat_mode < 15 && !in_cell;
            // A table whose width comes from its columns reaches as far as its room (`own_room`).
            let reach = if preferred.is_some() {
                room
            } else if !legacy_reach {
                avail
            } else {
                let def = default_margins(t, style);
                let right = t.rows.first().and_then(|r| r.cells.last()).map_or(def, |c| c.props.resolved_margins(def))[3];
                avail + (side_margin(def[1]) + side_margin(right)).min(avail.max(0.0))
            };
            match preferred_autofit(t, &content, room, depth) {
                Some(widths) => grid.copy_from_slice(&widths),
                None => {
                    let extra = if target.is_some() { 0.0 } else { (reach - total).max(0.0) };
                    autofit(&mut grid, &content, t, room, extra, preferred.as_deref(), target);
                }
            }
            // "Allow tables to extend into margins" (`w:growAutofit`, before Word 2013's layout):
            // no column narrower than its longest word, however far the table then runs past
            // the margins. Otherwise never wider than the room it had.
            let grow = ctx.doc.settings.grow_autofit && ctx.doc.settings.compat_mode < 15 && !in_cell;
            if grow {
                for (w, c) in grid.iter_mut().zip(&content) {
                    *w = w.max(c.0);
                }
            }
            let fitted: f32 = grid.iter().sum();
            let cap = reach.max(total);
            grown = grow && fitted > cap;
            if fitted > cap && !grow {
                grid.iter_mut().for_each(|w| *w *= cap / fitted);
            }
            total = grid.iter().sum();
        }
    }
    let mut colx = Vec::with_capacity(ncols + 1);
    let mut acc = 0.0;
    for w in &grid {
        colx.push(acc);
        acc += w;
    }
    colx.push(acc);
    // Word 2013 and later (compatibility mode 15) put the table's border at the margin (plus its
    // indent); earlier modes line the first cell's text up with it instead, outside cells.
    let indent = t.props.indent.unwrap_or(0.0);
    let first_cell = t.rows.first().and_then(|r| r.cells.first());
    // A right-to-left table (`w:bidiVisual`) mirrors: its first column stands at the right, its
    // start alignment and indent are measured from the right margin, and each cell's start
    // (left) border is drawn on its right. Its text insets aren't mirrored ([`text_insets`]).
    let rtl = t.props.bidi_visual;
    // How far in from the start margin the table's edge sits when it is start-aligned.
    // Mode 15 puts every table's edge at the margin, and in every mode a table nested in a cell
    // keeps its edge at the cell's text, so its own margin insets its text (Word's PDFs of
    // documents in mode 12). Only a table outside cells before mode 15 moves out by its margin.
    let start_offset = if ctx.doc.settings.compat_mode >= 15 || in_cell {
        // The border is centred on the edge, so half of it sits outside: Word moves the table in
        // by that half. Word for Windows, Nov 2026: a nested table's 1.5pt left line sits 0.75pt
        // right of its cell's text in mode 14 and in mode 15, whatever its own margins.
        // With spacing between cells the table's border stands inside its edge (`spaced_x`).
        indent + start_half
    } else if t.props.float.is_some() || rtl {
        // A floating or right-to-left table moves out by the table's default left cell margin
        // (not measured with a first cell's own). Half a thicker start border instead, as the
        // text keeps clear of it ([`first_cell_left_inset`]).
        indent - side_inset(margins_def[1], legacy_start_border(t, style, &tborders))
    } else {
        // Otherwise by the first cell's own left margin (`w:tcMar`, else the table's default),
        // so with an indent the first cell's text is at the margin plus that indent whatever the
        // margins (Word, modes 11, 12 and 14, #6973). A file without Normal Table behind the
        // table has the indent that cancels this margin from the reader, so its edge is at the
        // margin. A percentage-width table's base counts the same margin ([`legacy_pct_margins`]).
        // Half a thicker start border instead keeps that text clear of it ([`text_insets`]).
        let own = first_cell.map_or(margins_def, |c| c.props.resolved_margins(margins_def))[1];
        indent - side_inset(side_margin(own), legacy_start_border(t, style, &tborders))
    };
    // The reading view fits the table into what the start offset leaves of the column, mirrored
    // or not (#7988). It keeps at least half the fitted width, so the position clamp below pulls
    // in an excessive indent instead of squeezing the table to a sliver (#8063).
    let room = (avail - start_offset.max(0.0)).max(acc.min(avail) / 2.0).max(1.0);
    if ctx.opts.view == crate::ViewMode::Read && acc > room && !matches!(t.props.align, Some(Align::Center | Align::Right)) {
        let k = room / acc;
        colx.iter_mut().for_each(|c| *c *= k);
        acc = room;
        total = room;
    }
    // Spacing between cells widens the table by a gap before, between and after its columns and
    // by its side borders; the cells keep their widths.
    let spacing = cell_spacing(t, t.rows.first());
    let total = if let Some(spacing) = spacing {
        total + 2.0 * spacing * (ncols as f32 + 1.0) + border_band(tborders.left) + border_band(tborders.right)
    } else {
        total
    };
    let legacy_end = if in_cell || spacing.is_some() { 0.0 } else { -margins_def[3] };
    let placed = Placement { avail, total, start_offset, legacy_end, grown_centre: grown.then_some(start_offset - indent), new_borders, depth };
    let x = placed.x(t.props.align, rtl, &halves);
    // The reading view has no margin to hang a negative indent into: keep the table inside the column (#8020).
    // The clamp also pulls in an over-large positive indent. A table wider than the column keeps its start edge.
    let x = if ctx.opts.view == crate::ViewMode::Read {
        if total > avail { if rtl { avail - total } else { 0.0 } } else { x.clamp(0.0, avail - total) }
    } else {
        x
    };
    TableFrame { ncols, colx, acc, total, margins_def, tborders, rtl, x }
}

/// The text frame a table stands in: every paragraph in its cells carries the frame (`w:framePr`,
/// the same position on each; adjacent paragraphs with identical frame properties form one frame,
/// ECMA-376 Part 1 §17.3.1.11), and the whole table is placed where the frame says. `None` for a floating table, or unless each paragraph directly in its cells has
/// a frame at the first one's position.
pub(crate) fn text_frame(ctx: &Ctx, t: &Table) -> Option<TextFrame> {
    if t.props.float.is_some() {
        return None;
    }
    let same = |a: &TextFrame, b: &TextFrame| {
        (a.h_anchor.as_str(), a.v_anchor.as_str(), a.x_align.as_deref(), a.y_align.as_deref())
            == (b.h_anchor.as_str(), b.v_anchor.as_str(), b.x_align.as_deref(), b.y_align.as_deref())
            && (a.x - b.x).abs() < 0.01
            && (a.y - b.y).abs() < 0.01
    };
    let mut first: Option<TextFrame> = None;
    for p in t.rows.iter().flat_map(|r| &r.cells).flat_map(|c| &c.blocks).filter_map(|b| b.as_para()) {
        let fr = ctx.styles.resolve_para(&p.props).frame?;
        match &first {
            Some(f) if !same(f, &fr) => return None,
            Some(_) => {}
            None => first = Some(fr),
        }
    }
    first
}

/// Where a table floats: its own floating position, or the text frame it stands in.
pub(crate) fn float(ctx: &Ctx, t: &Table) -> Option<TableFloat> {
    t.props.float.or_else(|| text_frame(ctx, t).map(|fr| crate::boxes::frame_table_float(&fr)))
}

/// How far left of its offset a floating table placed by one has its edge. Before Word 2013
/// layout (compatibility mode 15) the offset places the first cell's text, so the edge sits a
/// cell margin further out, and a `w:tblpPr` table's indent (`w:tblInd`) moves it on; from it the
/// edge is at the offset, moved in by half its left border, the indent ignored (measured in Word
/// for Windows). The same goes before mode 15 for the offset of the text frame a table stands in:
/// in Word for Windows' print of a framed table in mode 11 the first cell's text starts at the
/// frame's offset, in mode 15 the table's border does. A right-to-left table (`w:bidiVisual`)
/// has its left edge at the offset before Word 2013 layout: Word moves it by neither a cell
/// margin nor the indent nor a border (#8517). From it Word moves it by the `w:left` borders of
/// its first row's first and last cells, as XML names them (the first cell's is drawn on the
/// table's right): out by half the last cell's, and in by 0.72 pt when the first cell has none
/// (#8949, measured in Word for Windows).
pub(crate) fn float_offset_shift(ctx: &Ctx, t: &Table) -> f32 {
    if float(ctx, t).is_none() {
        return 0.0;
    }
    let own_float = t.props.float.is_some();
    if t.props.bidi_visual {
        if ctx.doc.settings.compat_mode < 15 || !own_float || cell_spacing(t, t.rows.first()).is_some() {
            return 0.0;
        }
        let borders = float_borders(ctx, t);
        let last = t.rows.first().map_or(0, |r| r.cells.len().saturating_sub(1));
        let start = if first_row_left_border(t, &borders, 0) > 0.0 { 0.0 } else { RTL_FLOAT_BARE_START };
        return first_row_left_border(t, &borders, last) / 2.0 - start;
    }
    if ctx.doc.settings.compat_mode < 15 {
        let indent = if own_float { t.props.indent.filter(|i| i.is_finite()).unwrap_or(0.0) } else { 0.0 };
        return first_cell_left_inset(ctx, t) - indent;
    }
    // With spacing between cells the border stands inside the edge (`spaced_x`), as inline.
    if !own_float || cell_spacing(t, t.rows.first()).is_some() {
        return 0.0;
    }
    -first_row_left_border(t, &float_borders(ctx, t), 0) / 2.0
}

/// A floating table's borders: its style's with its own over them.
fn float_borders(ctx: &Ctx, t: &Table) -> Borders {
    let mut borders = table_style(ctx, t).and_then(|s| s.parts.borders).unwrap_or_default();
    if let Some(own) = t.props.borders {
        borders.overlay(&own);
    }
    borders
}

/// How far in Word (from mode 15) moves a floating right-to-left table whose first cell has no
/// `w:left` border, in points (measured in Word for Windows, #8949).
const RTL_FLOAT_BARE_START: f32 = 0.72;

/// The halves of a table's outer borders, as its first row's cells draw them, that stand outside
/// its edges; with spacing between cells the borders stand inside them (`spaced_x`), so none.
struct OuterHalves {
    start: f32,
    end: f32,
    /// A right-to-left table's shift from Word 2013 (see [`Placement::x`]): half the start border
    /// of its first row's last cell.
    rtl_shift: f32,
}

impl OuterHalves {
    fn of(t: &Table, style: Option<&TableStyleProps>, ncols: usize, tborders: &Borders, new_borders: bool) -> Self {
        if cell_spacing(t, t.rows.first()).is_some() {
            return Self { start: 0.0, end: 0.0, rtl_shift: 0.0 };
        }
        let Some(r) = t.rows.first() else {
            return Self { start: outer_half(tborders.left), end: outer_half(tborders.right), rtl_shift: 0.0 };
        };
        let last = r.cells.len().saturating_sub(1);
        let side = |ci: usize, end: bool| outer_half(first_row_side(t, style, ncols, tborders, ci, end));
        let rtl_shift = if new_borders && t.props.bidi_visual { side(last, false) } else { 0.0 };
        Self { start: side(0, false), end: side(last, true), rtl_shift }
    }
}

/// Where a table stands across its room, from its alignment.
struct Placement {
    avail: f32,
    total: f32,
    /// How far in from the start margin a start-aligned table's edge sits.
    start_offset: f32,
    /// How far in from the end margin an end-aligned table's edge sits before Word 2013.
    legacy_end: f32,
    /// For a table grown into the margins, how far its centred place moves (its start offset
    /// less its indent).
    grown_centre: Option<f32>,
    new_borders: bool,
    depth: usize,
}

impl Placement {
    fn x(&self, align: Option<Align>, rtl: bool, halves: &OuterHalves) -> f32 {
        let Self { avail, total, start_offset, legacy_end, grown_centre, new_borders, depth } = *self;
        // At the end margin Word 2013+ puts an end-aligned table's end border's outer edge on it,
        // and earlier modes the last cell's text (measured in Word for Windows, tables of a
        // percentage or a width in points), by the table's default right cell margin as at the
        // start (#3407). A right-to-left table aligned to the end (the left margin) keeps its edge
        // on the margin whatever its borders in Word 2013+, and its last cell's text on it before
        // (measured too). "Before" was measured in mode 14 only: modes 11 and 12 take the same
        // rule, not checked in Word. A table in a cell keeps its edge at the cell's text before
        // mode 15, as at the start.
        let end_offset = if new_borders { halves.end } else { legacy_end };
        let rtl_end_offset = if new_borders { 0.0 } else { legacy_end };
        // A right-to-left table aligned to the start (the right margin) stands further left in
        // Word 2013+ by half the start border of its first row's last cell: the line between the
        // last two columns, or the table's start border in a one-column table (measured in Word
        // for Windows, inside lines of 0 to 6pt, one to three columns, a percentage or a width in
        // points, and lines from the table style's header row, last column and column bands). In
        // a table cell that half moves to the other side: the start-aligned table keeps only its
        // start border's outer half from the cell's right edge, and the end-aligned one stands
        // that half in from the cell's left edge (measured too: inside lines of 0 to 6pt, one and
        // two columns, outer tables with 1.5pt and 6pt lines).
        let (rtl_start_shift, rtl_end_shift) = if depth > 1 { (0.0, halves.rtl_shift) } else { (halves.rtl_shift, 0.0) };
        match (align, rtl) {
            // A table grown into the margins is centred, then moved out by its first cell's text
            // margin like a start-aligned one (Word 365, mode 11 and 14: the cells' text runs
            // symmetrically into both margins).
            (Some(Align::Center), false) if grown_centre.is_some() => (avail - total) / 2.0 + grown_centre.unwrap_or(0.0),
            // Word 2013+ centres a table halfway between where it stands start- and end-aligned:
            // for a left-to-right table that centres its outer edges, its borders' outer halves
            // included (measured in Word for Windows, a percentage or a width in points, unequal
            // lines, at the top level and in a cell).
            (Some(Align::Center), false) if new_borders => (avail - total + halves.start - halves.end) / 2.0,
            (Some(Align::Center), true) if new_borders => (avail - total - halves.start - rtl_start_shift + rtl_end_shift) / 2.0,
            (Some(Align::Center), _) => (avail - total) / 2.0,
            // End alignment: the right margin, or the left one in a right-to-left table.
            (Some(Align::Right), false) => avail - total - end_offset,
            (Some(Align::Right), true) => rtl_end_offset + rtl_end_shift,
            (_, true) => avail - total - start_offset - rtl_start_shift,
            (_, false) => start_offset,
        }
    }
}

/// The start (left) or `end` (right) border of the first row's cell `ci` as `layout_table` draws
/// it ([`cell_sides`]), the table style's conditional parts included.
fn first_row_side(t: &Table, style: Option<&TableStyleProps>, ncols: usize, tborders: &Borders, ci: usize, end: bool) -> Option<Border> {
    let row = t.rows.first()?;
    let g = row.first_grid().saturating_add(row.cells.iter().take(ci).map(|c| c.span()).fold(0usize, usize::saturating_add));
    let (start, last) = cell_sides(t, style, &bands_of(t, style), tborders, (0, ci, g), ncols);
    if end { last } else { start }
}

/// The width of the `w:left` border of cell `cell` in a table's first row: the cell's own border,
/// else its row's `w:tblPrEx` one, else the table's (`borders`, with its style's). The table's is
/// its left border for the first cell and its inside vertical one for the others. Word (from
/// mode 15) moves a floating table in by half the first cell's.
fn first_row_left_border(t: &Table, borders: &Borders, cell: usize) -> f32 {
    let row = t.rows.first();
    let table_side = |b: Borders| if cell == 0 { b.left } else { b.inside_v };
    let own = row.and_then(|r| r.cells.get(cell)).and_then(|c| c.props.borders.and_then(|b| b.left));
    let exception = row.and_then(|r| r.props.exceptions.as_ref()).and_then(|e| e.borders).and_then(table_side);
    own.or(exception).or(table_side(*borders)).filter(Border::is_visible).map_or(0.0, |b| b.width.clamp(0.0, 12.0))
}

/// The area text keeps clear of around a floating table, as its frame wraps text: none for a
/// frame text runs over (`w:wrap="none"`), above and below only for one text isn't beside
/// (`notBeside`), and around it otherwise.
pub(crate) fn float_wrap(ctx: &Ctx, t: &Table, area: Rect) -> Option<crate::floats::WrapArea> {
    let wrap = text_frame(ctx, t).map(|fr| fr.wrap);
    match wrap.as_deref() {
        Some("none") => None,
        Some("notBeside") => Some((area, true, None, wordcraft_doc::para::WrapText::BothSides, crate::floats::AreaKind::Table)),
        _ => Some((area, false, None, wordcraft_doc::para::WrapText::BothSides, crate::floats::AreaKind::Table)),
    }
}

/// Whether `row` is left out of the layout: it is itself a tracked deletion (`w:trPr/w:del`)
/// and deletions are hidden. Only the row's own mark does that; deleted text in its cells
/// leaves an empty row.
fn row_hidden(ctx: &Ctx, row: &Row) -> bool {
    ctx.hide_deleted.hides(ctx.doc, row.props.del) || (row.props.hidden && !ctx.opts.show_hidden && hidden_row_content(ctx, row, 0))
}

/// Deepest nesting of tables [`hidden_row_content`] looks into; deeper content counts as shown.
const MAX_HIDDEN_DEPTH: usize = 8;

/// Whether everything in `row`'s cells is hidden text: every paragraph has a hidden mark and no
/// run that is not hidden (an empty paragraph with a hidden mark counts as hidden). With its row
/// mark hidden (`RowProps::hidden`, `w:trPr/w:hidden`) such a row takes no room, as Word lays
/// it out; a row with any shown text or cell mark keeps its room. Not measured in Word: a cell
/// holding a nested table counts as hidden when every row of that table is left out by the same
/// rule, and an object counts as shown unless its run is hidden.
fn hidden_row_content(ctx: &Ctx, row: &Row, depth: usize) -> bool {
    if depth > MAX_HIDDEN_DEPTH {
        return false;
    }
    let hidden = |c: &wordcraft_doc::props::CharProps, style: Option<&str>| ctx.styles.resolve_char(style, c).hidden;
    let para_hidden = |p: &Paragraph| {
        let style = p.props.style.as_deref();
        hidden(&p.mark, style) && p.run_ranges().all(|(r, c)| r.is_empty() || hidden(c, style))
    };
    row.cells.iter().all(|cell| {
        cell.blocks.iter().all(|b| match &**b {
            Block::SubDocument(_) => true,
            Block::Para(p) => para_hidden(p),
            Block::Table(t) => t.rows.iter().all(|r| r.props.hidden && hidden_row_content(ctx, r, depth + 1)),
        })
    })
}

/// Whether every row of `t` is left out ([`row_hidden`]): the table takes no room at all.
pub(crate) fn hides_whole(ctx: &Ctx, t: &Table) -> bool {
    !t.rows.is_empty() && t.rows.iter().all(|r| row_hidden(ctx, r))
}

/// The table as laid out: without the rows [`row_hidden`] leaves out (no height, borders or
/// content, no part in header-row repeats or kept rows), with the document index of each row
/// kept. `None` when every row is shown. A vertical merge whose first cell is in a row left
/// out starts at the next row shown.
pub(crate) fn shown_rows(ctx: &Ctx, t: &Table) -> Option<(Table, Vec<usize>)> {
    if !t.rows.iter().any(|r| row_hidden(ctx, r)) {
        return None;
    }
    let mut rows = Vec::new();
    let mut map = Vec::new();
    // Grid columns whose merge started in a row left out.
    let mut restarts: Vec<usize> = Vec::new();
    for (ri, row) in t.rows.iter().enumerate() {
        let grids: Vec<(usize, VMerge)> = row
            .cells
            .iter()
            .scan(row.first_grid(), |g, c| {
                let at = *g;
                *g = g.saturating_add(c.span());
                Some((at, c.props.vmerge))
            })
            .collect();
        if row_hidden(ctx, row) {
            restarts.retain(|g| grids.iter().any(|&(at, v)| at == *g && v == VMerge::Continue));
            restarts.extend(grids.iter().filter(|(_, v)| *v == VMerge::Restart).map(|(at, _)| *at));
            continue;
        }
        let mut row = row.clone();
        for (cell, (at, v)) in row.cells.iter_mut().zip(grids) {
            if v == VMerge::Continue && restarts.contains(&at) {
                cell.props.vmerge = VMerge::Restart;
            }
        }
        restarts.clear();
        rows.push(row);
        map.push(ri);
    }
    Some((Table { props: t.props.clone(), grid: t.grid.clone(), rows, controls: t.controls.clone(), grid_change: t.grid_change.clone() }, map))
}

/// [`shown_rows`] as a table to read row properties from, alongside a layout of `t`.
/// Its rows' header and can't-split flags are the effective ones, the table style's included
/// ([`Table::with_style_rows`]).
pub(crate) fn shown<'t>(ctx: &Ctx, t: &'t Table) -> std::borrow::Cow<'t, Table> {
    let shown = match shown_rows(ctx, t) {
        Some((shown, _)) => std::borrow::Cow::Owned(shown),
        None => std::borrow::Cow::Borrowed(t),
    };
    match shown.with_style_rows(&ctx.doc.styles) {
        Some(styled) => std::borrow::Cow::Owned(styled),
        None => shown,
    }
}

/// The style of the mark that ends a table row. Measured in Word for Windows: for contextual
/// spacing the mark counts as a paragraph in the default paragraph style, so a paragraph in
/// that style beside it (the last one of the row's last cell, the first one of the next row's
/// first cell, the one after the table) gives up its space on that side, and one in another
/// style keeps it.
pub(crate) const ROW_END_STYLE: &str = "Normal";

/// The style `style` compares as for contextual spacing: Word formats a paragraph naming a style
/// the document lacks as the default one, and treats it as that style beside its neighbours.
pub(crate) fn known_style<'a>(doc: &wordcraft_doc::Document, style: &'a str) -> &'a str {
    if doc.styles.get(style).is_some() { style } else { ROW_END_STYLE }
}

fn para_style<'a>(doc: &wordcraft_doc::Document, p: &'a Paragraph) -> &'a str {
    p.props.style.as_deref().map_or(ROW_END_STYLE, |style| known_style(doc, style))
}

/// The style of the first paragraph of table `t` in document order: that of its first cell,
/// which may start with a table of its own.
pub(crate) fn first_style<'a>(doc: &wordcraft_doc::Document, t: &'a Table) -> Option<&'a str> {
    first_style_in(doc, &t.rows.first()?.cells.first()?.blocks)
}

fn first_style_in<'a>(doc: &wordcraft_doc::Document, mut blocks: &'a Blocks) -> Option<&'a str> {
    // Nested tables: bounded like their layout.
    for _ in 0..8 {
        match &**blocks.first()? {
            Block::Para(p) => return Some(para_style(doc, p)),
            Block::Table(t) => blocks = &t.rows.first()?.cells.first()?.blocks,
            Block::SubDocument(_) => return None,
        }
    }
    None
}

/// The style of the last paragraph of `blocks` in document order: after a table comes the mark
/// ending its last row.
fn last_style<'a>(doc: &wordcraft_doc::Document, blocks: &'a Blocks) -> Option<&'a str> {
    match &**blocks.last()? {
        Block::Para(p) => Some(para_style(doc, p)),
        Block::Table(_) => Some(ROW_END_STYLE),
        Block::SubDocument(_) => None,
    }
}

/// The paragraphs beside cell `ci` of row `ri` in document order, for contextual spacing
/// (measured in Word for Windows, see `docs/layout-parity.md`): before it the last paragraph of
/// the cell before it in the row, after it the first paragraph of the cell after it. The row's
/// first cell follows the mark ending the row above, or the paragraph before the table
/// (`before`); its last cell is followed by its own row's mark.
fn beside_cell<'a>(doc: &wordcraft_doc::Document, t: &'a Table, (ri, ci): (usize, usize), before: Option<&'a str>) -> Around<'a> {
    let Some(row) = t.rows.get(ri) else { return Around::default() };
    Around {
        before: match (ri, ci.checked_sub(1)) {
            (_, Some(left)) => row.cells.get(left).and_then(|c| last_style(doc, &c.blocks)),
            (0, None) => before,
            (_, None) => Some(ROW_END_STYLE),
        },
        after: match row.cells.get(ci + 1) {
            Some(next) => first_style_in(doc, &next.blocks),
            None => Some(ROW_END_STYLE),
        },
    }
}

/// Lay out table `t`. While deletions are hidden its deleted rows are left out
/// ([`shown_rows`]); cell paths and [`Placed::Cell`] rows still name the document's rows.
/// `in_cell`: the table is nested in a table cell. `before` is the style of the paragraph before
/// the table in document order, when the table follows one in the text flow.
pub fn layout_table(
    ctx: &mut Ctx,
    story: StoryRef,
    t: &Table,
    path: &[u32],
    avail: f32,
    depth: usize,
    (in_cell, before): (bool, Option<&str>),
) -> TableLayout {
    layout_table_rows(ctx, story, t, path, avail, (depth, in_cell, before), usize::MAX)
}

/// [`layout_table`] with only the first `count` rows laid out (of the rows shown, see
/// [`shown_rows`]): column widths, borders and spacing stay those of the whole table, for look
/// aheads that need only a table's first rows. A vertical merge running on past the prefix
/// is cut short there, so callers take enough rows that none does
/// (`table_flow::prefix_rows`).
pub(crate) fn layout_table_prefix(
    ctx: &mut Ctx,
    story: StoryRef,
    t: &Table,
    path: &[u32],
    avail: f32,
    (depth, in_cell, before): (usize, bool, Option<&str>),
    count: usize,
) -> TableLayout {
    layout_table_rows(ctx, story, t, path, avail, (depth, in_cell, before), count)
}

fn layout_table_rows(
    ctx: &mut Ctx,
    story: StoryRef,
    t: &Table,
    path: &[u32],
    avail: f32,
    (depth, in_cell, before): (usize, bool, Option<&str>),
    count: usize,
) -> TableLayout {
    // In a text frame, the frame places the table: its cells' paragraphs run with their text.
    let outer = ctx.in_framed_table;
    ctx.in_framed_table = outer || text_frame(ctx, t).is_some();
    let layout = match shown_rows(ctx, t) {
        Some((shown, map)) => layout_shown(ctx, story, &shown, &map, path, avail, (depth, in_cell, before, count)),
        None => layout_shown(ctx, story, t, &[], path, avail, (depth, in_cell, before, count)),
    };
    ctx.in_framed_table = outer;
    layout
}

/// The document's index of laid-out row `ri`: `map` holds them when rows were left out.
fn doc_row(map: &[usize], ri: usize) -> u32 {
    map.get(ri).copied().unwrap_or(ri) as u32
}

fn layout_shown(
    ctx: &mut Ctx,
    story: StoryRef,
    t: &Table,
    map: &[usize],
    path: &[u32],
    avail: f32,
    (depth, in_cell, before, count): (usize, bool, Option<&str>, usize),
) -> TableLayout {
    let style = table_style(ctx, t);
    // Cell text formatting and looks per set of style parts, built once per table.
    let mut cell_text: Vec<(Region, CellText)> = Vec::new();
    let mut looks: Vec<(Region, RegionLook)> = Vec::new();
    let TableFrame { ncols, colx, acc, total, margins_def, tborders, rtl, x } = table_frame(ctx, story, t, avail, depth, in_cell, style.as_ref());
    let nrows = t.rows.len();
    // The rows laid out: all of them, or the first `count` (`layout_table_prefix`).
    let laid = count.min(nrows);
    // First pass: lay out every cell's content.

    let mut rows: Vec<Vec<CellBox>> = Vec::with_capacity(laid);
    let mut heights: Vec<f32> = Vec::with_capacity(laid);
    let mut bottoms: Vec<f32> = Vec::with_capacity(laid);
    let mut edges: Vec<f32> = Vec::with_capacity(laid);
    let mut floors: Vec<f32> = Vec::with_capacity(laid);
    let mut gaps: Vec<(f32, f32)> = Vec::with_capacity(laid);
    let mut spaced_rows: Vec<bool> = Vec::with_capacity(laid);
    let bands = bands_of(t, style.as_ref());
    for (ri, row) in t.rows.iter().take(laid).enumerate() {
        let margins_def = row_margins(row, margins_def);
        // Spacing between cells: each cell is its own box, 2x the spacing from its neighbours and
        // the table's edge; the table's top border stands above the first row's gap and its
        // bottom border below the last row's (Word, 2026-11).
        let spacing = cell_spacing(t, Some(row));
        let (lead, trail) = row_gaps_spaced(spacing, (ri, nrows), tborders);
        spaced_rows.push(spacing.is_some());
        // The room the row's start border takes before its cells' text: the first cell's own
        // left border, else the table's.
        let start_band = border_band(row.cells.first().and_then(|c| c.props.borders.and_then(|b| b.left)).or(tborders.left));
        let mut g = row.first_grid();
        let mut cells = Vec::with_capacity(row.cells.len());
        let mut rh = 0.0f32;
        // The tallest cell margins plus border bands in the row.
        let mut row_insets = 0.0f32;
        let mut row_below = 0.0f32;
        let mut row_edge = 0.0f32;
        // Every cell an empty one with a hidden end-of-cell mark: the row is only its borders.
        let mut collapsed = true;
        let all_turned = row_all_turned(row);
        // Word gives every cell in a row the row's largest top and bottom margins: a cell without
        // its own lines up with a neighbour that has 5.65pt ones.
        let (row_top, row_bottom) = row
            .cells
            .iter()
            .map(|c| c.props.resolved_margins(margins_def))
            .fold((0.0f32, 0.0f32), |(top, bottom), m| (top.max(m[0]), bottom.max(m[2])));
        // How far the row's later cells move along because an earlier cell was widened to its
        // margins (towards the row's end: right, or left in a right-to-left table).
        let mut push = 0.0f32;
        for (ci, cell) in row.cells.iter().enumerate() {
            let span = cell.span();
            let x0 = colx.get(g).copied().unwrap_or(acc);
            let x1 = colx.get((g + span).min(ncols)).copied().unwrap_or(acc);
            // Right to left: grid columns run from the right edge. A cell's text insets stay
            // where they are, as Word lays them out ([`text_insets`]).
            let (x0, x1) = if rtl { ((acc - x1).max(0.0), (acc - x0).max(0.0)) } else { (x0, x1) };
            let (x0, x1) = spaced_x(SpacedCell { x0, x1, g, span, ncols, rtl }, spacing, start_band);
            let m = cell.props.resolved_margins(margins_def);
            // The text stays clear of thick side borders ([`text_insets`]).
            let (left, right) = text_insets(t, (style.as_ref(), &bands, &tborders), (ri, ci, g), ncols, (m[1], m[3]));
            let margins = [row_top, left, row_bottom, right];
            let (x0, x1) = widen_to_margins((x0, x1), min_cell_width(cell, [row_top, m[1], row_bottom, m[3]]), rtl, &mut push);
            let cw = (x1 - x0 - margins[1] - margins[3]).max(4.0);
            let region = region_of(&bands, t, ri, g, span, ncols);
            // Conditional formatting, later parts winning ([`TablePart::ALL`]): whole table, row
            // bands, column bands, first/last column, header/total row, corner cells.
            if let Some(st) = &style
                && !cell_text.iter().any(|(r, _)| *r == region)
            {
                cell_text.push((region, region_text(st, region)));
                looks.push((region, region_look(st, region)));
            }
            let look = looks.iter().find(|(r, _)| *r == region).map(|(_, l)| l);
            let fill = cell_fill(&cell.props, look.and_then(|l| l.fill));
            let text = cell_text.iter().find(|(r, _)| *r == region).map(|(_, c)| c);
            let mut cpath = path.to_vec();
            cpath.push(doc_row(map, ri));
            cpath.push(ci as u32);
            let parts = look.map(|l| l.borders.as_slice());
            let mut borders = resolved_cell_borders(t, ri, ci, (g, span, ncols), parts, tborders);
            // The cell's own, its row's exception and the table's borders, for the page-edge rules below.
            let (cb, tb) = (cell.props.borders.unwrap_or_default(), tborders);
            let row_borders = row.props.exceptions.as_ref().and_then(|e| e.borders).unwrap_or_default();
            // The logical start (left) and end (right) borders, drawn mirrored in an RTL table.
            if rtl {
                std::mem::swap(&mut borders.left, &mut borders.right);
            }
            // Where the row starts, or goes on, at the top of a page Word opens it with the border
            // it would have as the table's first row: the cell's own top border, else the table's.
            // Neither the inside border nor the border under the row above is drawn there
            // (measured in Word for Windows: with 0.5 pt inside borders and a 3 pt border round the
            // table the text starts 3 pt under the page's top; with inside borders alone, at it).
            let opening = cb.top.or(row_borders.top).or(tb.top);
            // Word keeps the cell's text clear of its top border (and the last row's of its bottom
            // border): the border's width sits on top of the cell margin.
            let band = |b: Option<Border>| b.filter(Border::is_visible).map_or(0.0, |b| b.drawn_width().clamp(0.0, 12.0));
            let (band_t, band_b) = (band(borders.top), if ri + 1 == nrows { band(borders.bottom) } else { 0.0 });
            // Where two rows meet, the row above's bottom border also takes room. Word for Windows
            // (compatibility modes 11 and 15 alike, single-column tables of identical rows): the
            // cell's own top border (its own, or the table's top or inside border resolved onto it)
            // adds its full width on top of the top margin, but the row above's bottom border, where
            // the cell has no top border of its own, sits in the top margin and adds only the part
            // wider than it (3 pt top margins and 0.75 pt borders: bottom borders alone step as with
            // no borders, top borders alone or all four sides add 0.75 pt; a 3 pt bottom border under
            // a 1 pt top margin adds 2 pt). With both, the own top border adds its width and the
            // border above only what is wider than that border and the margin together (not
            // measured: the simplest rule that agrees with both cases above).
            // Spaced cells draw all four of their own borders, each taking its room.
            let (band_t, band_b) = if spacing.is_some() { (band(borders.top), band(borders.bottom)) } else { (band_t, band_b) };
            let band_t = if cell.props.vmerge == VMerge::Continue || spacing.is_some() {
                band_t
            } else {
                let above = rows
                    .last()
                    .into_iter()
                    .flatten()
                    .filter(|above| above.g < g + span && g < above.g + above.span)
                    .filter(|above| {
                        above.vmerge == VMerge::None
                            || !t.cell_at_grid(ri, above.g).is_some_and(|ci| {
                                t.grid_col(ri, ci) == above.g && row.cells.get(ci).is_some_and(|c| c.props.vmerge == VMerge::Continue)
                            })
                    })
                    .map(|above| band(above.borders.bottom))
                    .fold(0.0, f32::max);
                band_t + (above - band_t - margins[0]).max(0.0)
            };
            let insets = margins[0] + margins[2] + band_t + band_b;
            let turn = cell.props.text_direction;
            let mut turned = None;
            let around = beside_cell(ctx.doc, t, (ri, ci), before);
            let (items, h) = if cell.props.vmerge == VMerge::Continue {
                count_hidden_cell_labels(ctx, &cell.blocks);
                (Vec::new(), 0.0)
            } else if turn.is_turned() {
                collapsed = false;
                // Turned text: its lines run along the cell's height, and the row's height sets
                // their length: turned text never makes a row taller (Word for Windows: rows at
                // least 50pt holding 5 to 80 turned words, and nothing upright but a short label,
                // stay 50pt; rows with no height are as tall as the label). They are laid out here
                // at the height the row has so far and again in the second pass at its final
                // height; what doesn't fit across the cell is cut off at its edges.
                let snap = (ctx.counters.clone(), ctx.eq_count);
                let (len, auto_h) = turned_row_len(ctx, row, (all_turned, insets, row_bottom), story, &cell.blocks, (&cpath, cw, text, depth));
                let valign = cell.props.valign.or_else(|| look.and_then(|l| l.v_align)).unwrap_or_default();
                let BoxLayout { items, height, floats_bottom, .. } = turned_box_aligned(ctx, (turn, cw, len), valign, 0.0, &snap, |ctx, tc| {
                    turned_box(ctx, BoxInput { around, ..BoxInput::cell(story, &cell.blocks, &cpath, len, text, depth) }, tc)
                });
                let across = height.max(floats_bottom);
                turned = Some(Turned { turn, len, across, snap, region, ci, top: lead + margins[0] + band_t });
                (items, auto_h)
            } else {
                let BoxLayout { mut items, mut height, floats_bottom, last_top, table_areas, .. } = layout_box(
                    ctx,
                    BoxInput {
                        context: BoxContext::Cell {
                            text,
                            left: -margins[1],
                            right: x1 - x0 - margins[1],
                            clamp: true,
                            fit: cell.props.fit_text,
                            left_line: borders.left.filter(Border::is_visible).map_or(0.0, |b| b.width.clamp(0.0, 12.0)),
                        },
                        around,
                        ..BoxInput::cell(story, &cell.blocks, &cpath, cw, text, depth)
                    },
                );
                // A hidden end-of-cell mark: an empty last paragraph takes no room (Word for
                // Windows: a row of empty such cells is only its borders).
                if cell.props.hide_mark && cell.blocks.last().and_then(|b| b.as_para()).is_some_and(|p| p.text.is_empty()) {
                    height = last_top;
                } else {
                    collapsed = false;
                    if hide_end_mark_below_float(&cell.blocks, &mut items, EndMark { depth: cpath.len(), last_top, areas: &table_areas }) {
                        height = last_top;
                    }
                }
                for it in &mut items {
                    it.translate(x0 + margins[1], lead + margins[0] + band_t);
                }
                // The cell grows to hold its floating tables.
                (items, height.max(floats_bottom))
            };
            let h = h + insets + lead;
            let end = h - margins[2] - band_b;
            if cell.props.vmerge != VMerge::Restart {
                rh = rh.max(h);
            }
            row_insets = row_insets.max(insets);
            row_below = row_below.max(margins[2] + band_b);
            if ri + 1 < nrows && spacing.is_none() {
                // Where a page ends under this row Word closes the table with the border the row
                // would have as its last one: the cell's own bottom border, else the table's.
                // The row needs room for that one; the inside border under it is not drawn there
                // (measured in Word for Windows: with 0.5 pt inside borders and a 3 pt border
                // round the table, the last row on a page ends 3 pt above the margin; with inside
                // borders alone it ends at the margin).
                let closing = cb.bottom.or(row_borders.bottom).or(tb.bottom);
                row_edge = row_edge.max(band(closing));
            }
            cells.push(CellBox {
                items,
                h,
                x: x0,
                w: x1 - x0,
                // The style's vertical alignment unless the cell has its own.
                // The cell's own alignment, even Top, beats the table style's.
                valign: cell.props.valign.or_else(|| look.and_then(|l| l.v_align)).unwrap_or_default(),
                fill,
                borders,
                diagonals: cell.props.diagonals.or(look.map(|l| l.diagonals).unwrap_or_default()),
                vmerge: cell.props.vmerge,
                margins,
                g,
                span,
                turned,
                end,
                opening,
                lift: band(opening) - band_t,
            });
            g += span;
        }
        shift_div_row(ctx, row, &mut cells);
        // A table inside a cell: how each of its rows opens at the top of a page, for the split
        // of the row around it (when its cells agree; an exact height keeps its band, and cells
        // spaced apart draw their own borders).
        if depth > 1 {
            let key = (story, path.to_vec(), doc_row(map, ri) as usize);
            let lift = cells.first().map_or(0.0, |c| c.lift);
            let exact = row.props.height_rule == HeightRule::Exact && row.props.height.is_some_and(|h| h > 0.0);
            if !exact && spacing.is_none() && lift.is_finite() && cells.iter().all(|c| c.vmerge != VMerge::Continue && (c.lift - lift).abs() < 0.01) {
                let band = cells.iter().map(|c| border_band(c.opening)).fold(0.0, f32::max);
                ctx.row_tops.insert(key, RowTop { lift, top: row_top + band, borders: cells.iter().map(|c| c.opening).collect() });
            } else {
                ctx.row_tops.remove(&key);
            }
        }
        // Word adds the cells' top and bottom margins and border bands to an at-least row height:
        // a 30pt row with 5pt margins and 0.5pt borders is 40.5pt tall even when its text needs less.
        // An exact height gains only the bottom margin: it runs from the top border to the bottom
        // of the text area (a 35pt row with 4pt margins steps 39pt).
        let rh = match (row.props.height, row.props.height_rule) {
            (Some(h), HeightRule::Exact) if h > 0.0 => h + row_bottom + lead,
            (Some(h), _) if h > 0.0 => rh.max(h + row_insets + lead),
            _ => rh,
        };
        let rh = rh + trail;
        // A part of an at-least row that goes on to another page is that tall as well, with the
        // cells' margins and the bands of the borders around it there: the table's top border,
        // which Word draws at the top of the part whatever the row's own top border is, and the
        // last row's bottom border.
        floors.push(at_least_floor(row, row_top + row_below + border_band(tborders.top)));
        gaps.push((lead, trail));
        bottoms.push(row_below + trail);
        edges.push(row_edge);
        heights.push(
            if (collapsed && !cells.is_empty()) || matches!((row.props.height, row.props.height_rule), (Some(h), HeightRule::Exact) if h > 0.0) {
                rh.max(0.0)
            } else {
                rh.max(4.0)
            },
        );
        rows.push(cells);
    }
    grow_vertical_merges(&rows, &mut heights);
    let spacing = Spacing { gaps, spaced: spaced_rows, tborders };
    finish_table_rows(
        ctx,
        TableRows { story, table: t, map, path, depth, cell_text, rows, heights, bottoms, edges, floors, x, total, spacing, before },
    )
}

/// The length a turned cell's lines are laid out with in `row` (`all_turned`: every cell of the
/// row holds turned text; `insets` the cell's top and bottom margins and borders, `row_bottom` the
/// row's bottom margin), and the height it gives the row (0 when it gives none). An exact height
/// runs to the bottom of the text area; the cells' margins and borders add to an at-least one (so
/// the text has all of it). A row with no height whose cells all hold turned text is as tall as
/// one line: its last paragraph mark's line plus that paragraph's space after (Word for Windows: a
/// cell of 1 to 40 words, or of several paragraphs, is as tall as the last mark's line whatever
/// the text; its space before doesn't count).
fn turned_row_len(
    ctx: &mut Ctx,
    row: &Row,
    (all_turned, insets, row_bottom): (bool, f32, f32),
    story: StoryRef,
    blocks: &Blocks,
    cell: (&[u32], f32, Option<&CellText>, usize),
) -> (f32, f32) {
    match (row.props.height, row.props.height_rule) {
        (Some(h), HeightRule::Exact) if h > 0.0 => ((h + row_bottom - insets).clamp(4.0, TURNED_LIMIT), 0.0),
        (Some(h), _) if h > 0.0 => (h.clamp(4.0, TURNED_LIMIT), 0.0),
        _ if all_turned => {
            let len = mark_line(ctx, story, blocks, cell).map_or(4.0, |l| l.clamp(4.0, TURNED_LIMIT));
            (len, len)
        }
        _ => (4.0, 0.0),
    }
}

/// Whether every cell of `row` holds turned text (or continues a merge from above), and one does.
fn row_all_turned(row: &Row) -> bool {
    row.cells.iter().all(|c| c.props.vmerge == VMerge::Continue || c.props.text_direction.is_turned())
        && row.cells.iter().any(|c| c.props.text_direction.is_turned())
}

/// The height of the line of the last paragraph mark of `blocks` (laid out as an empty upright
/// paragraph `cw` wide with the mark's formatting) plus that paragraph's space after; its space
/// before doesn't count. `None` when the cell doesn't end with a paragraph.
fn mark_line(ctx: &mut Ctx, story: StoryRef, blocks: &Blocks, (cpath, cw, text, depth): (&[u32], f32, Option<&CellText>, usize)) -> Option<f32> {
    let last = blocks.last()?.as_para()?;
    let mut p = last.clone();
    p.text.clear();
    p.runs.clear();
    p.objects.clear();
    p.props.numbering = None;
    p.props.space_before = Some(0.0);
    p.props.space_before_lines = Some(0.0);
    p.props.space_before_auto = Some(false);
    p.touch();
    let one: Blocks = vec![std::sync::Arc::new(wordcraft_doc::Block::Para(p))];
    let snap = (ctx.counters.clone(), ctx.eq_count);
    let b = layout_box(ctx, BoxInput::cell(story, &one, cpath, cw.max(4.0), text, depth));
    (ctx.counters, ctx.eq_count) = snap;
    Some(b.height)
}

/// The narrowest a cell is laid out: its left and right margins together. A percentage-wide cell
/// squeezed by shares past 100% keeps its width instead, its text clipped (Word: a fixed table's
/// last column at 2 pt).
fn min_cell_width(cell: &wordcraft_doc::Cell, margins: [f32; 4]) -> f32 {
    if cell.props.width_pct.is_some() { 0.0 } else { margins[1] + margins[3] }
}

/// A cell `(x0, x1)` moved along by what earlier cells of its row gained (`push`) and, when it is
/// narrower than its left and right margins together (`min`), made that wide, its gain added to
/// `push` for the cells after it. Word lays a 3 pt cell with 5.4 pt margins out about 10.8 pt wide
/// and moves the rest of that row along, so its text stays inside it (Word for Windows, RTF
/// `\trgaph108` tables, 2026-11); ordinary cells keep their edges.
fn widen_to_margins((x0, x1): (f32, f32), min: f32, rtl: bool, push: &mut f32) -> (f32, f32) {
    let gain = (min - (x1 - x0)).max(0.0);
    let p = *push;
    *push += gain;
    if rtl { (x0 - p - gain, x1 - p) } else { (x0 + p, x1 + p + gain) }
}

/// The gaps a row with spacing `spacing` between its cells keeps above and below its cells (row
/// `ri` of `n`): 2x the spacing above each row's cells, with the table's top border above the
/// first row's, and 2x it with the table's bottom border below the last row's. 0 without spacing.
fn row_gaps_spaced(spacing: Option<f32>, (ri, n): (usize, usize), tb: Borders) -> (f32, f32) {
    let Some(spacing) = spacing else { return (0.0, 0.0) };
    let top = if ri == 0 { border_band(tb.top) } else { 0.0 };
    let bottom = if ri + 1 == n { 2.0 * spacing + border_band(tb.bottom) } else { 0.0 };
    (top + 2.0 * spacing, bottom)
}

/// A cell's grid place, for [`spaced_x`].
struct SpacedCell {
    x0: f32,
    x1: f32,
    g: usize,
    span: usize,
    ncols: usize,
    rtl: bool,
}

/// Where a cell stands across a row with spacing between its cells: after the row's start border
/// (`start_band`, its first cell's left border or the table's) and a gap of 2x the spacing before
/// each column left of it and before itself, as wide as its columns and the gaps between them.
/// Unchanged without spacing. Word, 2026-11: with spacing 0 and 0.75 pt (3 pt) borders round
/// every cell, the first cell's text is 0.375 pt (1.5 pt) right of the same table without spacing.
fn spaced_x(c: SpacedCell, spacing: Option<f32>, start_band: f32) -> (f32, f32) {
    let Some(spacing) = spacing else { return (c.x0, c.x1) };
    let left_cols = if c.rtl { c.ncols.saturating_sub(c.g + c.span) } else { c.g };
    let gap = 2.0 * spacing;
    let x0 = c.x0 + start_band + gap * (left_cols as f32 + 1.0);
    (x0, x0 + (c.x1 - c.x0).max(0.0) + gap * c.span.saturating_sub(1) as f32)
}

/// A row in an HTML div (`w:divId`) moves right by the div's left margin, and those of the divs
/// it is nested in, as if the table's indent grew by it.
fn shift_div_row(ctx: &Ctx, row: &Row, cells: &mut [CellBox]) {
    let Some((dx, _)) = row.props.div_id.as_deref().and_then(|id| wordcraft_doc::div_margins(&ctx.doc.settings.web_divs, id)) else { return };
    if dx == 0.0 {
        return;
    }
    for c in cells {
        c.x += dx;
        // Turned text is placed from `x` in the second pass.
        if c.turned.is_none() {
            for it in &mut c.items {
                it.translate(dx, 0.0);
            }
        }
    }
}

/// Where a cell's end mark stands: its path depth, its top and the areas of the cell's
/// floating tables (see [`hide_end_mark_below_float`]).
struct EndMark<'a> {
    depth: usize,
    last_top: f32,
    areas: &'a [Rect],
}

/// A cell ending with an empty paragraph right after the floating table it anchors, pushed
/// below the table because it left no room beside or above it: Word gives that end-of-cell
/// mark no line there, the cell ends with the table. Moves the mark's line up to its anchor,
/// inside the cell (the caret and the end-of-cell marker stay off the next row), and says
/// whether the cell drops it. A mark that shows something (a number, shading, a border) keeps
/// its line.
/// A table raised above text before it in the cell keeps the line in Word. One first in its
/// cell counts as not raised: Word keeps it at the cell's top (WordCraft still draws it a
/// little above).
fn hide_end_mark_below_float(blocks: &Blocks, items: &mut [Placed], at: EndMark<'_>) -> bool {
    let EndMark { depth, last_top, areas } = at;
    let n = blocks.len();
    if !blocks.last().and_then(|b| b.as_para()).is_some_and(|p| crate::flow::only_markers(p, 0..p.text.len())) {
        return false;
    }
    let Some(Block::Table(t)) = n.checked_sub(2).and_then(|i| blocks.get(i)).map(|b| &**b) else { return false };
    let (Some(f), Some(area)) = (t.props.float, areas.last()) else { return false };
    // The table as placed (its area less its distance from the text) starts at the mark's top.
    if (area.y + f.dist_from_text()[1]).max(0.0) < last_top - 0.01 {
        return false;
    }
    let last = u32::try_from(n.saturating_sub(1)).unwrap_or(u32::MAX);
    // Pushed below the floats: a line moved past an exclusion starts below its paragraph's top.
    let Some(y) = items.iter_mut().find_map(|it| match it {
        Placed::Lines { path, para, y, .. }
            if path.0.len() == depth + 1
                && path.0.last() == Some(&last)
                && para.lines.first().is_some_and(|l| l.top > 0.01)
                && para.label.is_none()
                && para.rp.shading.is_none()
                && !para.rp.borders.is_some_and(|b| b.any_visible()) =>
        {
            Some(y)
        }
        _ => None,
    }) else {
        return false;
    };
    *y = last_top;
    true
}

/// A hidden cell isn't drawn, but its numbered paragraphs with text still use up their
/// numbers, as in Word (`hidden_cell_counts`). A table nested in it counts nothing (not
/// measured).
fn count_hidden_cell_labels(ctx: &mut Ctx, blocks: &Blocks) {
    for p in blocks.iter().filter_map(|b| b.as_para()) {
        if crate::list_stories::hidden_cell_counts(p) {
            let _ = ctx.next_label(p);
        }
    }
}

fn grow_vertical_merges(rows: &[Vec<CellBox>], heights: &mut [f32]) {
    // Vertically merged cells: grow the last row of the merge if the content is taller.
    for ri in 0..rows.len() {
        let restarts: Vec<(usize, f32, usize)> =
            rows.get(ri).map(|r| r.iter().filter(|c| c.vmerge == VMerge::Restart).map(|c| (c.g, c.h, c.span)).collect()).unwrap_or_default();
        for (g, h, _) in restarts {
            let mut end = ri;
            while rows.get(end + 1).is_some_and(|r| r.iter().any(|c| c.g == g && c.vmerge == VMerge::Continue)) {
                end += 1;
            }
            let have: f32 = heights.get(ri..=end).map(|s| s.iter().sum()).unwrap_or(0.0);
            if h > have
                && let Some(last) = heights.get_mut(end)
            {
                *last += h - have;
            }
        }
    }
}

struct TableRows<'a> {
    story: StoryRef,
    table: &'a Table,
    /// The document's index of each row laid out (empty: the same as laid out).
    map: &'a [usize],
    path: &'a [u32],
    depth: usize,
    cell_text: Vec<(Region, CellText)>,
    rows: Vec<Vec<CellBox>>,
    heights: Vec<f32>,
    bottoms: Vec<f32>,
    edges: Vec<f32>,
    floors: Vec<f32>,
    x: f32,
    total: f32,
    spacing: Spacing,
    /// The style of the paragraph before the table (see [`layout_table`]).
    before: Option<&'a str>,
}

/// A table's spacing between cells as laid out: per row, the gap above its cells (with the
/// table's top border in the first row) and below them (the last row's, with its bottom border),
/// both 0 without spacing; per row, whether its cells are spaced (spacing set, even to 0); and
/// the table's borders, drawn round the whole table when spaced.
struct Spacing {
    gaps: Vec<(f32, f32)>,
    spaced: Vec<bool>,
    tborders: Borders,
}

/// Place the laid-out cells of every row: vertical alignment, turned text, borders and the cell
/// rectangles, clipped where the row's exact height or a fixed table's column is too small for
/// the cell's text.
fn finish_table_rows(ctx: &mut Ctx, input: TableRows<'_>) -> TableLayout {
    let TableRows { story, table: t, map, path, depth, cell_text, rows, heights, bottoms, edges, floors, x, total, spacing, before } = input;
    // Grid columns holding a vertical-merge continuation, per row.
    let cont: Vec<Vec<usize>> = t
        .rows
        .iter()
        .take((rows.len() + 1).min(t.rows.len()))
        .map(|r| {
            let mut gx = r.first_grid();
            r.cells
                .iter()
                .filter_map(|x| {
                    let g = gx;
                    gx += x.span();
                    (x.props.vmerge == VMerge::Continue).then_some(g)
                })
                .collect()
        })
        .collect();
    // Second pass: place cells with their row height, fills and borders.
    let mut out = Vec::with_capacity(rows.len());
    let mut merge_edges = Vec::with_capacity(rows.len());
    let mut merge_runs = MergeRuns {
        heights: &heights,
        cont: &cont,
        fills: std::collections::HashMap::new(),
        pictures: std::collections::HashMap::new(),
        story,
        path,
    };
    for (ri, cells) in rows.into_iter().enumerate() {
        let rh = heights.get(ri).copied().unwrap_or(0.0);
        let mut merge_at = MergeEdges::default();
        let exact = t.rows.get(ri).is_some_and(|r| r.props.height_rule == HeightRule::Exact && r.props.height.is_some_and(|h| h > 0.0));
        let mut items = Vec::new();
        let mut parts = Vec::with_capacity(cells.len());
        let mut merges = Vec::new();
        let mut turned = Vec::new();
        // With spacing between cells: the gap above the row's cells and below them.
        let (lead, trail) = spacing.gaps.get(ri).copied().unwrap_or((0.0, 0.0));
        let spaced = spacing.spaced.get(ri).copied().unwrap_or(false);
        if spaced {
            spaced_table_edges(&mut items, &spacing, (ri, t.rows.len()), total, rh, t.props.shading);
        }
        for (ci, c) in cells.into_iter().enumerate() {
            let first = items.len();
            // A restart cell spans several rows: its height is their sum.
            let mut span_h = rh;
            // The gap below the cell (the last row's, when spaced).
            let mut below = trail;
            // The merge's last row.
            let mut merge_last = ri;
            if c.vmerge == VMerge::Restart {
                let mut k = ri + 1;
                while cont.get(k).is_some_and(|v| v.contains(&c.g)) {
                    span_h += heights.get(k).copied().unwrap_or(0.0);
                    below = spacing.gaps.get(k).map_or(0.0, |g| g.1);
                    merge_last = k;
                    k += 1;
                }
            }
            // A spaced cell is its own box inside the row, below its gap.
            let rect = if spaced { Rect::new(c.x, lead, c.w, (span_h - lead - below).max(0.0)) } else { Rect::new(c.x, 0.0, c.w, span_h) };
            if c.vmerge != VMerge::Continue
                && let Some(f) = c.fill
            {
                items.push(Placed::Fill { rect, color: f });
            }
            // Its background picture, over the shading and under the text, cut off at its edges.
            let picture = t.rows.get(ri).and_then(|r| r.cells.get(ci)).and_then(|cell| cell.props.picture.as_deref());
            if c.vmerge != VMerge::Continue {
                push_cell_picture(&mut items, picture, rect, story, path);
            }
            // Frames text doesn't wrap around, behind it (#1871) or in front of it (#6939), count
            // towards vertical alignment even without inline content: Word centres down to their
            // bottom. They do not increase the row's flow height.
            let align_h = c
                .items
                .iter()
                .filter_map(|item| match item {
                    Placed::Object { rect, wrap: wordcraft_doc::para::Wrap::BehindText | wordcraft_doc::para::Wrap::InFrontOfText, .. } => {
                        Some(rect.bottom())
                    }
                    _ => None,
                })
                .fold(c.h, f32::max);
            let mut dy = match c.valign {
                VAlign::Top => 0.0,
                VAlign::Center => ((span_h - below - align_h) / 2.0).max(0.0),
                VAlign::Bottom => (span_h - below - align_h).max(0.0),
            };
            let end = (c.vmerge != VMerge::Continue && c.turned.is_none()).then_some(c.end + dy);
            // Turned text that doesn't fit across its cell is cut off at the cell's edges.
            let clip_turned = c.turned.is_some();
            let mut cell_items = c.items;
            let mut turned_again = None;
            if let Some(tn) = c.turned {
                dy = 0.0;
                let mut cpath = path.to_vec();
                cpath.extend([doc_row(map, ri), tn.ci as u32]);
                let again = TurnedAgain {
                    turn: tn.turn,
                    len: tn.len,
                    across: tn.across,
                    snap: tn.snap,
                    top: tn.top,
                    blocks: t.rows.get(ri).and_then(|r| r.cells.get(tn.ci)).map(|cell| cell.blocks.clone()),
                    cpath,
                    text: cell_text.iter().find(|(r, _)| *r == tn.region).map(|(_, c)| c.clone()),
                    around: {
                        let around = beside_cell(ctx.doc, t, (ri, tn.ci), before);
                        (around.before.map(str::to_string), around.after.map(str::to_string))
                    },
                    story,
                    depth,
                    x: c.x,
                    w: c.w,
                    margins: c.margins,
                    valign: c.valign,
                };
                // The lines run the cell's whole height (laid out again if the row grew): the
                // cell's height so far is only its margins and borders.
                let len = (span_h - below - c.h).clamp(4.0, TURNED_LIMIT);
                cell_items = place_turned(ctx, &again, len, Some(cell_items));
                turned_again = Some((again, len));
            }
            let content = items.len();
            // A nested table wider than the cell (a percentage of more than 100%, say) is cut off
            // at the cell's edges, as Word draws it: its fills, lines and cell areas end there, and
            // its text is clipped when drawn. Turned text is left alone, and so is a cell holding
            // a floating table, which can sit anywhere.
            let (lo, hi) = (c.x, c.x + c.w);
            let blocks = t.rows.get(ri).and_then(|r| r.cells.get(ci)).map_or(&[][..], |cell| &cell.blocks[..]);
            let floats = blocks.iter().any(|b| matches!(&**b, wordcraft_doc::Block::Table(nt) if nt.props.float.is_some()));
            // Word leaves a table that starts the cell whole, running on over the next cell, and
            // cuts one only after something else (a paragraph, even an empty one, or a table that
            // fits; measured in Word for Windows). The items of a first table come first, up to
            // the area of its last cell.
            let whole = if blocks.first().is_some_and(|b| matches!(&**b, wordcraft_doc::Block::Table(_))) {
                let mut table = path.to_vec();
                table.extend([doc_row(map, ri), ci as u32, 0]);
                cell_items.iter().rposition(|it| matches!(it, Placed::Cell { table: tp, .. } if tp.0 == table)).map_or(0, |k| k + 1)
            } else {
                0
            };
            // Only a table whose own cells run past the edges is cut: half a thick border reaching
            // over the edge isn't.
            let overruns =
                |its: &[Placed]| its.iter().any(|it| matches!(it, Placed::Cell { rect, .. } if rect.x < lo - 0.01 || rect.right() > hi + 0.01));
            let wider = !clip_turned && !floats && overruns(cell_items.get(whole..).unwrap_or_default());
            // A first table left whole runs on with its text too: its lines don't make the cell clip.
            let spared = if !clip_turned && !floats && overruns(cell_items.get(..whole).unwrap_or_default()) { whole } else { 0 };
            let mut cut = false;
            for (k, mut it) in cell_items.into_iter().enumerate() {
                it.translate(0.0, dy);
                if wider && k >= whole {
                    match crop_to_cell(it, lo, hi) {
                        Cropped::Kept(it) => items.push(it),
                        Cropped::Cut(Some(it)) => {
                            cut = true;
                            items.push(it);
                        }
                        Cropped::Cut(None) => cut = true,
                    }
                } else {
                    items.push(it);
                }
            }
            let content = content..items.len();
            // A middle or bottom cell as tall as its row moves nowhere, and still is lined up in
            // the part of a split row left on a page (see `align_in_part`). Not turned text.
            let aligned = c.valign != VAlign::Top && turned_again.is_none();
            let align = (dy > 0.0 || aligned).then_some(CellAlign { content: content.clone(), valign: c.valign, dy, height: align_h });
            // A turned cell of its row alone: when the row splits, its text is laid out again in
            // the part left on the page ([`lay_turned_in_part`]).
            if c.vmerge == VMerge::None
                && let Some((again, _)) = turned_again.take()
            {
                turned.push(TurnedPart { part: ci, content: content.clone(), again, insets: c.h, below, at: 0 });
            }
            if merge_last > ri && (c.valign != VAlign::Top || turned_again.is_some()) {
                merges.push(MergeAlign {
                    last: merge_last,
                    content: content.clone(),
                    valign: c.valign,
                    dy,
                    height: align_h,
                    belows: (ri..=merge_last).map(|k| spacing.gaps.get(k).map_or(0.0, |g| g.1)).collect(),
                    turned: turned_again.map(|(again, len)| (again, c.h, len)),
                });
            }
            let b = c.borders;
            if spaced && c.vmerge != VMerge::Continue {
                // Each spaced cell draws its own box (a merged one over all its rows).
                spaced_box(&mut items, b, rect);
            }
            let (x0, x1, y0, y1) = (c.x, c.x + c.w, 0.0, rh);
            // Horizontal edges run on over half of each visible vertical edge, so the corners
            // close the way Word draws them instead of leaving a notch at thick borders. A width-0
            // edge (a DOCX table border with `w:sz="0"` or none) is drawn too, at Word's thinnest
            // line, but takes no room.
            let half = |o: Option<Border>| o.filter(Border::is_visible).map_or(0.0, |e| crate::display::band_width(&e) / 2.0);
            let (hx0, hx1) = (x0 - half(b.left), x1 + half(b.right));
            let top_vis = c.vmerge != VMerge::Continue && !spaced;
            if top_vis && let Some(e) = b.top.filter(Border::is_drawn) {
                items.push(Placed::Rule { x0: hx0, y0, x1: hx1, y1: y0, border: e });
            }
            let last_of_merge = c.vmerge == VMerge::None || !cont.get(ri + 1).is_some_and(|v| v.contains(&c.g));
            if last_of_merge
                && !spaced
                && let Some(e) = b.bottom.filter(Border::is_drawn)
            {
                items.push(Placed::Rule { x0: hx0, y0: y1, x1: hx1, y1, border: e });
            }
            let cell = MergeCell { g: c.g, vmerge: c.vmerge, fill: c.fill, picture, x: c.x, w: c.w, opening: c.opening, bottom: b.bottom, spaced };
            merge_runs.note(&mut merge_at, cell, (ri, rh), (hx0, hx1), last_of_merge);
            if let Some(e) = b.left.filter(|e| e.is_drawn() && !spaced) {
                items.push(Placed::Rule { x0, y0, x1: x0, y1, border: e });
            }
            if let Some(e) = b.right.filter(|e| e.is_drawn() && !spaced) {
                items.push(Placed::Rule { x0: x1, y0, x1, y1, border: e });
            }
            let cell_rect = match (spaced, c.vmerge == VMerge::Continue) {
                (true, true) => Rect::new(c.x, lead, c.w, (rh - lead - trail).max(0.0)),
                (true, false) => rect,
                (false, true) => Rect::new(c.x, 0.0, c.w, rh),
                (false, false) => Rect::new(c.x, 0.0, c.w, span_h),
            };
            // The diagonals run corner to corner of the cell, once across a vertical merge.
            if c.vmerge != VMerge::Continue {
                let (top, bottom) = (cell_rect.y, cell_rect.bottom());
                if let Some(e) = c.diagonals.tl2br.filter(Border::is_visible) {
                    items.push(Placed::Rule { x0: cell_rect.x, y0: top, x1: cell_rect.right(), y1: bottom, border: e });
                }
                if let Some(e) = c.diagonals.tr2bl.filter(Border::is_visible) {
                    items.push(Placed::Rule { x0: cell_rect.right(), y0: top, x1: cell_rect.x, y1: bottom, border: e });
                }
            }
            items.push(Placed::Cell {
                rect: cell_rect,
                covered: c.vmerge == VMerge::Continue,
                table: wordcraft_doc::Path(path.to_vec()),
                row: doc_row(map, ri) as usize,
                cell: ci,
                story,
                // A fixed table's cell too narrow for any text (its lines are laid out 4 pt wide)
                // clips them, as Word does, rather than letting them run past its edges.
                // Turned text that doesn't fit across its cell is cut off at the cell's edges, and
                // so is text set out of its cell.
                clip: (exact && c.h > span_h + 0.01)
                    || (t.props.fixed && c.w - c.margins[1] - c.margins[3] < 4.0)
                    || clip_turned
                    || cut
                    || hangs_out(items.get(content.start + spared..).unwrap_or_default(), (c.x, c.x + c.w)),
            });
            // On a continuation the cell opens with the border of a first row (see [`PageTop`]);
            // a spaced cell keeps its own box.
            let top = c.margins[0] + border_band(if spaced { c.borders.top } else { c.opening });
            let top = if spaced { top + lead } else { top };
            let page_top =
                (c.vmerge != VMerge::Continue && !exact && !spaced).then_some(PageTop { border: c.opening, x: (hx0, hx1), lift: c.lift, content });
            parts.push(CellPart { top, items: first..items.len(), end, align, page_top });
        }
        out.push(RowLayout {
            height: rh,
            items,
            bottom: bottoms.get(ri).copied().unwrap_or(0.0),
            edge: edges.get(ri).copied().unwrap_or(0.0),
            floor: floors.get(ri).copied().unwrap_or(0.0),
            cells: parts,
            merges,
            turned,
        });
        merge_edges.push(merge_at);
    }
    TableLayout { x, width: total, rows: out, merge_edges }
}

/// What [`MergeEdges`] takes from a table's rows as they are placed.
struct MergeRuns<'a> {
    heights: &'a [f32],
    /// Grid columns holding a vertical-merge continuation, per row.
    cont: &'a [Vec<usize>],
    /// The shading of each grid column's current vertical merge (none for an unshaded one).
    fills: std::collections::HashMap<usize, Rgb>,
    /// The background picture of each grid column's current vertical merge (none without one).
    pictures: std::collections::HashMap<usize, &'a wordcraft_doc::props::CellPicture>,
    story: StoryRef,
    path: &'a [u32],
}

/// What [`MergeRuns::note`] reads of a cell.
#[derive(Clone, Copy)]
struct MergeCell<'a> {
    g: usize,
    vmerge: VMerge,
    fill: Option<Rgb>,
    /// The cell's background picture.
    picture: Option<&'a wordcraft_doc::props::CellPicture>,
    x: f32,
    w: f32,
    opening: Option<Border>,
    bottom: Option<Border>,
    /// With spacing between cells (each cell its own box): nothing to add.
    spaced: bool,
}

impl<'a> MergeRuns<'a> {
    /// Add to `edges` what cell `c` of row `ri` (`rh` tall) gives a merge crossing a page or
    /// column break there: its horizontal borders run from `hx0` to `hx1`.
    fn note(&mut self, edges: &mut MergeEdges, c: MergeCell<'a>, (ri, rh): (usize, f32), (hx0, hx1): (f32, f32), last_of_merge: bool) {
        if c.vmerge == VMerge::Restart {
            match c.fill {
                Some(f) => self.fills.insert(c.g, f),
                None => self.fills.remove(&c.g),
            };
            match c.picture {
                Some(pic) => self.pictures.insert(c.g, pic),
                None => self.pictures.remove(&c.g),
            };
        }
        if !last_of_merge {
            edges.spans.push((c.x, c.w));
        } else if c.vmerge == VMerge::Continue {
            edges.ends.push((c.x, c.w));
        }
        if c.spaced {
            return;
        }
        // A merge running on past this row closes here if a page or column ends here.
        if !last_of_merge && let Some(e) = c.bottom.filter(Border::is_drawn) {
            edges.end.push(Placed::Rule { x0: hx0, y0: rh, x1: hx1, y1: rh, border: e });
        }
        // A merge going on in this row opens here, with its shading, if a page or column starts
        // here: with the border a first row would have, as at a split row's page top.
        if c.vmerge == VMerge::Continue {
            let mut left = rh;
            let mut k = ri + 1;
            while self.cont.get(k).is_some_and(|v| v.contains(&c.g)) {
                left += self.heights.get(k).copied().unwrap_or(0.0);
                k += 1;
            }
            let rect = Rect::new(c.x, 0.0, c.w, left);
            if let Some(color) = self.fills.get(&c.g) {
                edges.top.push(Placed::Fill { rect, color: *color });
            }
            // Its background picture too, over the shading (#9192).
            push_cell_picture(&mut edges.top, self.pictures.get(&c.g).copied(), rect, self.story, self.path);
            if let Some(e) = c.opening.filter(Border::is_drawn) {
                edges.top.push(Placed::Rule { x0: hx0, y0: 0.0, x1: hx1, y1: 0.0, border: e });
            }
        }
    }
}

/// What [`crop_to_cell`] did to an item.
enum Cropped {
    /// Inside the cell, left as it was.
    Kept(Placed),
    /// It ran past the cell's edges: the part inside, if any.
    Cut(Option<Placed>),
}

/// A fill, line or cell area inside a table cell cut to the cell's left and right edges `lo` and
/// `hi`: what a nested table wider than the cell draws there. Text and objects are left as they
/// are (the cell clips the text when drawn).
fn crop_to_cell(it: Placed, lo: f32, hi: f32) -> Cropped {
    const SLACK: f32 = 0.01;
    let past = |a: f32, b: f32| a < lo - SLACK || b > hi + SLACK;
    match it {
        Placed::Fill { rect, color } if past(rect.x, rect.right()) => {
            let (a, b) = (rect.x.max(lo), rect.right().min(hi));
            Cropped::Cut((b > a).then(|| Placed::Fill { rect: Rect::new(a, rect.y, b - a, rect.h), color }))
        }
        // A nested cell keeps its own clipping: its text is cut at the outer cell's edges, not at
        // the cropped nested cell's (text indented past its own cell still shows inside the outer).
        Placed::Cell { rect, covered, table, row, cell, story, clip } if past(rect.x, rect.right()) => {
            let (a, b) = (rect.x.max(lo), rect.right().min(hi));
            Cropped::Cut((b > a).then(|| Placed::Cell { rect: Rect::new(a, rect.y, b - a, rect.h), covered, table, row, cell, story, clip }))
        }
        Placed::Rule { x0, y0, x1, y1, border } if past(x0.min(x1), x0.max(x1)) => {
            if (x0 - x1).abs() < SLACK {
                // A vertical line past the edge isn't drawn at all.
                Cropped::Cut(None)
            } else {
                let (a, b) = (x0.min(x1).max(lo), x0.max(x1).min(hi));
                Cropped::Cut((b > a).then_some(Placed::Rule { x0: a, y0, x1: b, y1, border }))
            }
        }
        it => Cropped::Kept(it),
    }
}

/// Draw the four borders of a box, each inside its edges (a spaced cell's own, or a spaced
/// table's).
fn spaced_box(items: &mut Vec<Placed>, b: Borders, r: Rect) {
    let (x0, y0, x1, y1) = (r.x, r.y, r.right(), r.bottom());
    if let Some(e) = b.top.filter(Border::is_drawn) {
        let y = y0 + border_band(Some(e)) / 2.0;
        items.push(Placed::Rule { x0, y0: y, x1, y1: y, border: e });
    }
    if let Some(e) = b.bottom.filter(Border::is_drawn) {
        let y = y1 - border_band(Some(e)) / 2.0;
        items.push(Placed::Rule { x0, y0: y, x1, y1: y, border: e });
    }
    if let Some(e) = b.left.filter(Border::is_drawn) {
        let x = x0 + border_band(Some(e)) / 2.0;
        items.push(Placed::Rule { x0: x, y0, x1: x, y1, border: e });
    }
    if let Some(e) = b.right.filter(Border::is_drawn) {
        let x = x1 - border_band(Some(e)) / 2.0;
        items.push(Placed::Rule { x0: x, y0, x1: x, y1, border: e });
    }
}

/// A spaced table's own part of row `ri` of `n`: its shading behind the row (seen in the gaps
/// between the cells) and its outer borders round the whole table, the top one in the first
/// row and the bottom one in the last.
fn spaced_table_edges(items: &mut Vec<Placed>, spacing: &Spacing, (ri, n): (usize, usize), width: f32, rh: f32, shading: Option<Rgb>) {
    let row = Rect::new(0.0, 0.0, width, rh);
    if let Some(color) = shading {
        items.push(Placed::Fill { rect: row, color });
    }
    let tb = spacing.tborders;
    let sides = Borders {
        top: tb.top.filter(|_| ri == 0),
        bottom: tb.bottom.filter(|_| ri + 1 == n),
        left: tb.left,
        right: tb.right,
        between: None,
        inside_v: None,
    };
    spaced_box(items, sides, row);
}

/// Split a row at `cut` (points below the row's top) so the part above fits on this page.
/// Paragraph lines break between lines; fills, vertical rules and cell areas are cut; the
/// rest moves up to the top of the continuation. `None` when no line fits above the cut.
///
/// Like Word, the part left on the page keeps the cells' bottom margin and border below its
/// text and a cell's last paragraph its space after (a row only that much taller than the room
/// left splits rather than moving on whole), and widow control keeps two lines of a paragraph on
/// either side of the break. A cell aligned to the middle or bottom of the row is aligned within
/// the part left on the page when all its text fits there, and starts at the top of the cell
/// otherwise. Each cell's text goes on at the top of the continuation, and the
/// continuation is as tall as the cell needing the most room, and at least the rest of the row;
/// an at-least row's continuation grows to the row's least height where it is placed (see
/// [`grow_to_floor`]). The row's turned cells keep their text in the part left on the page, to
/// be laid out again at its height ([`lay_turned_in_part`]); the continuation has none of it.
#[cfg(test)]
pub fn split_row(row: &RowLayout, cut: f32) -> Option<(RowLayout, RowLayout)> {
    split_row_with(row, cut, false, None, false)
}

/// [`split_row`] or [`split_row_keeping_cells`] (`whole_cells`) where the rows of the tables in
/// the row's cells are known: one of them that moves on whole opens the continuation with the
/// border in `tops`. This is the split the page flow places.
///
/// `under_headers`: the continuation goes under the table's repeated header rows. It keeps
/// clear of its opening border all the same, but the border drawn on that edge is the one the
/// row has in the table, under the header row's bottom border (measured in Word for Windows:
/// under a header row of a table with a 3 pt top border and 0.5 pt lines between its rows the
/// text that goes on starts 3 pt lower, and the line drawn there is the 0.5 pt one).
pub(crate) fn split_row_opening(row: &RowLayout, cut: f32, whole_cells: bool, tops: &RowTops, under_headers: bool) -> Option<(RowLayout, RowLayout)> {
    split_row_with(row, cut, whole_cells, Some(tops), under_headers)
}

/// Lay out the text of the turned cells of `part`, the part of a row [`split_row`] left on a
/// page, again at the part's height. Word keeps a split row's turned text in that part, its lines
/// as long as the part is tall (starting at its bottom for bottom-to-top text), and puts none in
/// the continuation (Word for Windows: a row of 70 upright lines beside a turned caption, split
/// from the first page). Turned text otherwise moved on whole like a picture, and being as long
/// as the whole row, it never fitted: the row was pushed on page after page.
pub(crate) fn lay_turned_in_part(ctx: &mut Ctx, part: &mut RowLayout) {
    let turned = std::mem::take(&mut part.turned);
    // Items already put back before the next cell's place.
    let mut added = 0usize;
    for tp in turned {
        let len = (part.height - tp.below - tp.insets).clamp(4.0, TURNED_LIMIT);
        let items = place_turned(ctx, &tp.again, len, None);
        let at = tp.at.saturating_add(added).min(part.items.len());
        added += items.len();
        part.items.splice(at..at, items);
    }
}

/// [`split_row`] for the first part of a row on a page that already holds something: `None`
/// also when a cell would be left empty on this page because its first line, starting above the
/// cut, runs below it (#4272). A line is never split, and an inline picture is one line, so a
/// cell holding only a picture taller than the room keeps nothing there; rather than leave the
/// other cells' text beside an empty cell, the row moves on whole (see `docs/layout-parity.md`,
/// Tables). Content of a cell aligned below the cut doesn't count.
pub fn split_row_keeping_cells(row: &RowLayout, cut: f32) -> Option<(RowLayout, RowLayout)> {
    split_row_with(row, cut, true, None, false)
}

fn split_row_with(row: &RowLayout, cut: f32, whole_cells: bool, tops: Option<&RowTops>, under_headers: bool) -> Option<(RowLayout, RowLayout)> {
    // Also rejects a NaN cut.
    if !(cut > 0.0 && cut < row.height) {
        return None;
    }
    let limit = cut - row.bottom.clamp(0.0, cut);
    let fits = |bottom: f32| bottom <= limit + 0.01;
    // A cell's background picture (a clip as big as the cell's area): split with the area like
    // shading, not moved on like a picture in the text.
    let areas: Vec<Rect> =
        row.items.iter().filter_map(|it| if let Placed::Cell { rect, covered: false, .. } = it { Some(*rect) } else { None }).collect();
    let background = |it: &Placed| matches!(it, Placed::Clip { rect, .. } if areas.contains(rect));
    // Each cell's items: every item of a row is in one of its cells.
    let (mut cells, mut ends, realign) = cells_from_top(row, limit);
    let turned_at = without_turned_text(row, &mut cells);
    // A nested table's cell is deeper than the row's own.
    let own_depth = row.items.iter().filter_map(|it| if let Placed::Cell { table, .. } = it { Some(table.0.len()) } else { None }).min();
    // The first line of each paragraph that moves on (`l1` when all of them stay), by cell and
    // item.
    // The top of a cell's text on this page decides which paragraph starts the cell's part of the
    // page. Only text in the flow counts: a floating picture or shape anchored in the cell can sit
    // above it without the text being any less the first.
    let content_top = |it: &Placed| -> Option<f32> {
        if background(it) {
            return None;
        }
        if let Some((_, _, _, y)) = text_lines(it) {
            return Some(y);
        }
        it.turned_bounds().map(|r| r.y)
    };
    let splits: Vec<Vec<usize>> = cells
        .iter()
        .zip(&ends)
        .map(|(items, end)| {
            // Where the cell's text ends: the paragraph ending lowest is the cell's last.
            let lowest =
                items.iter().filter_map(|it| text_lines(it).and_then(|(p, l0, l1, y)| crate::item_bottom(y, p, l0, l1))).fold(f32::MIN, f32::max);
            // The top of what the cell holds on this page: a paragraph there starts the cell's
            // part of the page, so a row that doesn't start below other content has nowhere to
            // move it to (see `line_split`).
            let cell_top = items.iter().filter_map(&content_top).fold(f32::MAX, f32::min);
            items
                .iter()
                .map(|it| {
                    let Some((para, l0, l1, y)) = text_lines(it) else { return 0 };
                    // The cell's last paragraph ends with the cell's content (its space after).
                    let last = l1 == para.lines.len() && crate::item_bottom(y, para, l0, l1).is_some_and(|b| b >= lowest - 0.01);
                    let first = !whole_cells && y <= cell_top + 0.01;
                    line_split(para, (l0, l1), y, limit, end.filter(|_| last), first)
                })
                .collect()
        })
        .collect();
    // A cell that widow/orphan control leaves with nothing on this page, though its first line
    // would fit there, takes the whole row on with it: Word doesn't leave the other cells behind
    // beside an empty one (observed with synthetic documents). Trailing space alone defers the
    // row only in the case below.
    // A cell holding only a one-line paragraph whose line fits but whose space after doesn't
    // would keep nothing here too: Word moves the whole row on rather than leave that cell empty
    // beside the others' first lines, in every compatibility mode and with widow control off
    // (measured in Word 16.0 with synthetic documents). Not for a row that starts its page: it
    // could never fit better.
    for (items, splits) in cells.iter().zip(&splits) {
        if widow_leaves_cell_empty(items, splits, limit)
            || (whole_cells && one_line_cell_moves_on(items, splits, limit, row.height, own_depth, &areas))
        {
            return None;
        }
    }
    let lowered = align_in_part(row, &mut cells, &splits, &realign, &mut ends, cut);
    // The top of the first thing that moves on in each cell.
    let mut moved = vec![f32::MAX; cells.len()];
    // Whether each cell keeps anything on this page, and whether a line or picture of it that
    // moves on starts above the cut but runs below it (its space after aside).
    let mut kept_cells = vec![false; cells.len()];
    let mut cut_through = vec![false; cells.len()];
    for ((((items, splits), m), kept), through) in cells.iter().zip(&splits).zip(&mut moved).zip(&mut kept_cells).zip(&mut cut_through) {
        for (it, &split) in items.iter().zip(splits) {
            if background(it) {
                continue;
            }
            let mut runs_over = |top: f32, bottom: f32| *through |= top < limit - 0.01 && bottom > limit + 0.01;
            let top = if let Some(r) = it.turned_bounds() {
                // Turned text moves as a whole, like a picture.
                if fits(r.bottom()) {
                    *kept = true;
                    None
                } else {
                    runs_over(r.y, r.bottom());
                    Some(r.y)
                }
            } else {
                match it {
                    Placed::Lines { para, l0, l1, y, .. } => {
                        *kept |= split > *l0;
                        let base = para.lines.get(*l0).map(|l| l.top).unwrap_or(0.0);
                        (split < *l1).then(|| {
                            let Some(l) = para.lines.get(split) else { return *y };
                            runs_over(y + l.top - base, y + l.top - base + l.height);
                            y + l.top - base
                        })
                    }
                    Placed::Image { rect, .. } | Placed::Shape { rect, .. } | Placed::Graphic { rect, .. } | Placed::Clip { rect, .. } => {
                        if fits(rect.bottom()) {
                            *kept = true;
                            None
                        } else {
                            runs_over(rect.y, rect.bottom());
                            Some(rect.y)
                        }
                    }
                    // A nested table's cell the cut runs through goes on from the cut, so what is
                    // below the cut keeps its size and the text after it stays below it (a
                    // floating table's fixed-height row in an otherwise fitting cell splits the
                    // row there). A row that is just taller than its text (a minimum height)
                    // moves on whole, as in Word.
                    Placed::Cell { rect, table, .. } if Some(table.0.len()) > own_depth && rect.y < cut && rect.bottom() > cut + 0.01 => Some(cut),
                    _ => None,
                }
            };
            if let Some(top) = top {
                *m = m.min(top);
            }
        }
    }
    let kept_any = kept_cells.iter().any(|&k| k);
    let first_moved = moved.iter().copied().fold(f32::MAX, f32::min);
    if !kept_any || first_moved == f32::MAX {
        return None;
    }
    // A cell left with nothing here because its first line or picture runs below the cut.
    if whole_cells && kept_cells.iter().zip(&cut_through).any(|(&kept, &through)| !kept && through) {
        return None;
    }
    let opened = nested_openers(&cells, &splits, &mut moved, own_depth, tops);
    let first_moved = moved.iter().copied().fold(f32::MAX, f32::min);
    // Each cell resumes below its own top margin and border band.
    let shifts: Vec<f32> = moved.iter().zip(&row.cells).map(|(&m, c)| ((if m < f32::MAX { m } else { first_moved }) - c.top).max(0.0)).collect();
    // The continuation is as tall as the cell needing the most room (what it moves on and the
    // bottom margin, the rest of the row for turned text), and at least the rest of the row.
    // A cell lined up lower in the part left here goes on with as much as if it had not moved.
    let full = (row.height - shifts.iter().zip(&lowered).map(|(s, d)| s - d).fold(f32::MAX, f32::min)).max(4.0);
    let mut need = row.height - cut;
    for ((end, &m), &s) in ends.iter().zip(&moved).zip(&shifts) {
        if m < f32::MAX {
            need = need.max(end.map_or(row.height, |e| e + row.bottom) - s);
        }
    }
    let height = need.clamp(4.0, full);
    // What runs to the row's bottom (cell areas, shading, side borders) ends at the
    // continuation's.
    let rest = (row.height - height).max(0.0);
    let geo_shift = |bottom: f32, shift: f32| if bottom >= row.height - 0.01 { rest } else { shift };
    let (mut a, mut b) = (Vec::new(), Vec::new());
    let mut parts = Vec::with_capacity(cells.len());
    // Where each cell's turned text goes back in `a`.
    let mut put_back = vec![usize::MAX; cells.len()];
    for (ci, (((((c, items), splits), &shift), end), opened)) in
        row.cells.iter().zip(&cells).zip(&splits).zip(&shifts).zip(&ends).zip(&opened).enumerate()
    {
        let start = b.len();
        let turned_here = turned_at.get(ci).copied().flatten();
        for (k, (it, &split)) in items.iter().zip(splits).enumerate() {
            mark_put_back(&mut put_back, ci, turned_here == Some(k), a.len());
            // A background picture: the part above the cut stays, and the continuation's area
            // shows the rest of it, from the cut down.
            if let Placed::Clip { rect, spin, items: pictures } = it
                && background(it)
            {
                let (above, below) = split_rect(*rect, cut, geo_shift(rect.bottom(), shift));
                a.extend(above.map(|rect| Placed::Clip { rect, spin: *spin, items: pictures.clone() }));
                b.extend(below.map(|r| {
                    let mut pictures = pictures.clone();
                    for p in &mut pictures {
                        p.translate(0.0, r.y - rect.y.max(cut));
                    }
                    Placed::Clip { rect: r, spin: *spin, items: pictures }
                }));
                continue;
            }
            if let Some(r) = it.turned_bounds() {
                let mut it = it.clone();
                if fits(r.bottom()) {
                    a.push(it);
                } else {
                    it.translate(0.0, -shift);
                    b.push(it);
                }
                continue;
            }
            match it {
                Placed::Lines { story, path, para, l0, l1, x, y, turn } => {
                    let base = para.lines.get(*l0).map(|l| l.top).unwrap_or(0.0);
                    if split > *l0 {
                        a.push(Placed::Lines {
                            story: *story,
                            path: path.clone(),
                            para: para.clone(),
                            l0: *l0,
                            l1: split,
                            x: *x,
                            y: *y,
                            turn: *turn,
                        });
                    }
                    if split < *l1 {
                        let top = para.lines.get(split).map(|l| y + l.top - base).unwrap_or(*y);
                        b.push(Placed::Lines {
                            story: *story,
                            path: path.clone(),
                            para: para.clone(),
                            l0: split,
                            l1: *l1,
                            x: *x,
                            y: top - shift,
                            turn: *turn,
                        });
                    }
                }
                Placed::Image { rect, .. }
                | Placed::Shape { rect, .. }
                | Placed::Graphic { rect, .. }
                | Placed::Clip { rect, .. }
                | Placed::Object { rect, .. } => {
                    if fits(rect.bottom()) {
                        a.push(it.clone());
                    } else {
                        let mut it = it.clone();
                        it.translate(0.0, -shift);
                        b.push(it);
                    }
                }
                // Shading and cell areas: the part above the cut stays, the rest moves up with the
                // continuation (a nested table's cell below the cut moves whole).
                Placed::Fill { rect, color } => {
                    let (above, below) = split_rect(*rect, cut, geo_shift(rect.bottom(), shift));
                    a.extend(above.map(|rect| Placed::Fill { rect, color: *color }));
                    b.extend(below.map(|rect| Placed::Fill { rect, color: *color }));
                }
                Placed::Cell { rect, covered, table, row: r, cell, story, clip } => {
                    let (above, below) = split_rect(*rect, cut, geo_shift(rect.bottom(), shift));
                    let cell_at =
                        |rect| Placed::Cell { rect, covered: *covered, table: table.clone(), row: *r, cell: *cell, story: *story, clip: *clip };
                    a.extend(above.map(cell_at));
                    b.extend(below.map(cell_at));
                }
                Placed::Rule { .. } => {
                    let at = RuleCut {
                        cut,
                        height: row.height,
                        rest,
                        shift,
                        reopen: under_headers || c.page_top.is_none(),
                        edge: opened.as_ref().and_then(|o| o.edge),
                    };
                    split_rule(it, &at, &mut a, &mut b);
                }
            }
        }
        // Turned text that came last in its cell goes back after what the cell keeps.
        mark_put_back(&mut put_back, ci, true, a.len());
        // The border a nested row opens the part that goes on with, under the cell's own.
        for &(x0, x1, below, border) in opened.iter().flat_map(|o| &o.rules) {
            b.push(Placed::Rule { x0, y0: c.top + below, x1, y1: c.top + below, border });
        }
        // The border the part that goes on opens with at the top of its page.
        let page_top = c.page_top.as_ref().map(|t| PageTop { border: t.border, x: t.x, lift: 0.0, content: 0..0 });
        if let Some(PageTop { border: Some(border), x, .. }) = page_top.as_ref().filter(|t| !under_headers && t.border.is_some_and(|e| e.is_drawn()))
        {
            b.push(Placed::Rule { x0: x.0, y0: 0.0, x1: x.1, y1: 0.0, border: *border });
        }
        parts.push(CellPart { top: c.top, items: start..b.len(), end: end.map(|e| e - shift), align: None, page_top });
    }
    let turned = row.turned.iter().map(|tp| TurnedPart { at: put_back.get(tp.part).copied().unwrap_or(usize::MAX), ..tp.clone() }).collect();
    // The part left on the page is placed and never split again.
    Some((
        RowLayout { height: cut, items: a, bottom: row.bottom, edge: 0.0, floor: 0.0, cells: Vec::new(), merges: Vec::new(), turned },
        RowLayout { height, items: b, bottom: row.bottom, edge: row.edge, floor: row.floor, cells: parts, merges: Vec::new(), turned: Vec::new() },
    ))
}

/// Grow `row`, the part of an at-least row that goes on from the page before, to the row's least
/// height, as far as the `room` on its page allows.
///
/// Measured in Word for Windows: every part of such a row is at least as tall as the row's
/// height says, the cells' margins and the bands of the table's top border and the last row's
/// bottom border on top, and a part that tall would not fit on the page ends at the page's
/// bottom. The text that goes on stays at the top of the part, also in cells aligned to the
/// middle or bottom; the cells' areas, shading and borders that run to the part's bottom follow
/// it down.
pub fn grow_to_floor(row: &mut RowLayout, room: f32) {
    let height = row.floor.min(room);
    // Also rejects NaN.
    if !(row.height > 0.0 && height.is_finite() && height > row.height + 0.01) {
        return;
    }
    let (old, grow) = (row.height, height - row.height);
    let to_bottom = |y: f32| y >= old - 0.01;
    for it in &mut row.items {
        match it {
            Placed::Fill { rect, .. } | Placed::Cell { rect, .. } if rect.y <= 0.01 && to_bottom(rect.bottom()) => rect.h += grow,
            Placed::Rule { y0, y1, .. } => {
                if (*y0 - *y1).abs() < 0.01 {
                    if to_bottom(*y0) {
                        *y0 += grow;
                        *y1 += grow;
                    }
                } else if *y1 >= *y0 && to_bottom(*y1) {
                    *y1 += grow;
                } else if *y0 > *y1 && to_bottom(*y0) {
                    *y0 += grow;
                }
            }
            _ => {}
        }
    }
    row.height = height;
}

/// Where a border of a row being split goes (see [`split_rule`]).
struct RuleCut {
    cut: f32,
    /// The row's height.
    height: f32,
    /// How far up the continuation is for what runs to the row's bottom, and for the rest.
    rest: f32,
    shift: f32,
    /// The continuation repeats the row's top border (it opens with one of its own otherwise).
    reopen: bool,
    /// The top edge of a nested row that opens the continuation with the borders drawn on it.
    edge: Option<f32>,
}

/// The parts of border `it` of a row split at `at.cut`: for the part left on the page (`a`) and
/// for the continuation (`b`). Horizontal: the top edge stays, the bottom edge moves, and both
/// fragments close. Vertical: cut in two. Diagonal (a cell's `tl2br`/`tr2bl`): cut in two where
/// it crosses the cut, the continuation starting where the moved line meets the part's top.
fn split_rule(it: &Placed, at: &RuleCut, a: &mut Vec<Placed>, b: &mut Vec<Placed>) {
    let Placed::Rule { x0, y0, x1, y1, border } = it else { return };
    let rule = |y0: f32, y1: f32| Placed::Rule { x0: *x0, y0, x1: *x1, y1, border: *border };
    if (y0 - y1).abs() >= 0.01 && (x0 - x1).abs() >= 0.01 {
        split_diagonal_rule((*x0, *y0, *x1, *y1), *border, at, a, b);
    } else if (y0 - y1).abs() >= 0.01 {
        let (t, bt) = (y0.min(*y1), y0.max(*y1));
        if t < at.cut {
            a.push(rule(t, bt.min(at.cut)));
        }
        if bt > at.cut {
            let shift = if bt >= at.height - 0.01 { at.rest } else { at.shift };
            b.push(rule((t - shift).max(0.0), bt - shift));
        }
    } else if *y0 <= 0.01 {
        a.push(it.clone());
        if at.reopen {
            b.push(rule(0.0, 0.0));
        }
    } else if *y0 >= at.height - 0.01 {
        a.push(rule(at.cut, at.cut));
        b.push(rule(y0 - at.rest, y1 - at.rest));
    } else if *y0 <= at.cut {
        a.push(it.clone());
        // The borders on the top edge of a nested row that opens the continuation go on with it.
        if at.edge.is_some_and(|top| (y0 - top).abs() < 0.01) {
            b.push(rule(y0 - at.shift, y1 - at.shift));
        }
    } else {
        b.push(rule(y0 - at.shift, y1 - at.shift));
    }
}

/// [`split_rule`] for a diagonal line from `(x0, y0)` to `(x1, y1)`.
fn split_diagonal_rule((x0, y0, x1, y1): (f32, f32, f32, f32), border: Border, at: &RuleCut, a: &mut Vec<Placed>, b: &mut Vec<Placed>) {
    // From its top end to its bottom end.
    let ((xt, top), (xb, bottom)) = if y0 <= y1 { ((x0, y0), (x1, y1)) } else { ((x1, y1), (x0, y0)) };
    let x_at = |y: f32| xt + (xb - xt) * (y - top) / (bottom - top);
    if top < at.cut {
        let end = bottom.min(at.cut);
        a.push(Placed::Rule { x0: xt, y0: top, x1: x_at(end), y1: end, border });
    }
    if bottom > at.cut {
        let shift = if bottom >= at.height - 0.01 { at.rest } else { at.shift };
        // What moves above the continuation's top is not drawn.
        let start = top.max(at.cut).max(shift).min(bottom);
        b.push(Placed::Rule { x0: x_at(start), y0: start - shift, x1: xb, y1: bottom - shift, border });
    }
}

/// The top edge of the nested tables' rows that open the continuation of a split row.
struct NestedTop {
    /// Where the top edge of a row that moves on whole is in the split row, when the border it
    /// opens with isn't known: the borders drawn on that edge go on with it.
    edge: Option<f32>,
    /// The borders they open with: from where to where, how far below the cell's own, and the
    /// border.
    rules: Vec<(f32, f32, f32, Border)>,
}

/// For each cell of a row being split, the nested tables' rows that open the part that goes on,
/// if any do: the rows the first thing of the cell to move on is in. `moved`, the top of that
/// first thing, becomes the top of what the continuation starts with.
///
/// Such a row opens the part as the outer row does, under the border it would have as its
/// table's first row (`tops`), its text clear of that one: a row that goes on itself (some of
/// its text stays, by `splits`) under its top margin and that border's band, and inside it a row
/// that moves on whole from its own top edge. Without `tops` the first keeps no room and the
/// second the edge it has in its table, border and band.
fn nested_openers(
    cells: &CellItems<'_>,
    splits: &[Vec<usize>],
    moved: &mut [f32],
    own_depth: Option<usize>,
    tops: Option<&RowTops>,
) -> Vec<Option<NestedTop>> {
    let mut opened: Vec<Option<NestedTop>> = Vec::with_capacity(cells.len());
    for ((items, splits), m) in cells.iter().zip(splits).zip(moved) {
        opened.push(None);
        if *m == f32::MAX {
            continue;
        }
        // The nested rows the first thing to move on is in, from the outermost in.
        let mut rows = nested_rows(items, splits, own_depth, *m);
        rows.sort_by_key(|r| r.table.len());
        let (mut room, mut top, mut edge, mut rules) = (0.0f32, *m, None, Vec::new());
        for r in &rows {
            let known = tops.and_then(|t| t.get(&(r.story, r.table.to_vec(), r.row)));
            for &(ci, x0, x1) in &r.sides {
                if let Some(b) = known.and_then(|k| k.borders.get(ci).copied().flatten()).filter(|b| b.is_drawn()) {
                    rules.push((x0, x1, room, b));
                }
            }
            if r.whole {
                // It starts the part from its top edge; what is in it stays as it is.
                top = r.top - known.map_or(0.0, |k| k.lift);
                edge = known.is_none().then_some(r.top);
                break;
            }
            room += known.map_or(0.0, |k| k.top);
        }
        if rows.is_empty() || !(top - room).is_finite() {
            continue;
        }
        *m = top - room;
        if let Some(o) = opened.last_mut() {
            *o = Some(NestedTop { edge, rules });
        }
    }
    opened
}

/// A row of a table inside a cell of a row being split.
struct NestedRow<'a> {
    story: StoryRef,
    table: &'a [u32],
    row: usize,
    top: f32,
    /// None of its text stays on this page.
    whole: bool,
    /// Its cells' numbers and sides.
    sides: Vec<(usize, f32, f32)>,
}

/// The rows of the tables inside a cell with `items` that `at` (below the row's top) is in;
/// `splits` says what stays of the cell.
fn nested_rows<'a>(items: &'a [Placed], splits: &[usize], own_depth: Option<usize>, at: f32) -> Vec<NestedRow<'a>> {
    let mut rows: Vec<NestedRow<'a>> = Vec::new();
    for it in items {
        let Placed::Cell { rect, table, row, cell, story, covered: false, .. } = it else { continue };
        if Some(table.0.len()) <= own_depth || !(rect.y <= at && rect.bottom() > at) {
            continue;
        }
        let of_cell = |path: &wordcraft_doc::Path| {
            path.0.get(..table.0.len()) == Some(table.0.as_slice())
                && path.0.get(table.0.len()) == u32::try_from(*row).ok().as_ref()
                && path.0.get(table.0.len() + 1) == u32::try_from(*cell).ok().as_ref()
        };
        let moves = items.iter().zip(splits).all(|(o, &split)| match o {
            Placed::Lines { story: own, path, l0, .. } => !(own == story && of_cell(path) && split > *l0),
            _ => true,
        });
        let side = (*cell, rect.x, rect.x + rect.w);
        match rows.iter_mut().find(|r| (r.story, r.table, r.row) == (*story, table.0.as_slice(), *row)) {
            Some(r) => {
                (r.top, r.whole) = (r.top.min(rect.y), r.whole && moves);
                r.sides.push(side);
            }
            None => rows.push(NestedRow { story: *story, table: &table.0, row: *row, top: rect.y, whole: moves, sides: vec![side] }),
        }
    }
    rows
}

/// `row` as it stands at the top of a page the table doesn't start on: each cell opens with the
/// border of a first row (see [`PageTop`]) and its content keeps clear of that one, so the row
/// is as much taller or shorter as that border's band differs from the one the row has under
/// the row above.
///
/// `None` when the row stays as it is: a row with a cell covered by a vertical merge, of an
/// exact height or spaced apart, a row with a merge or turned text placed again in its parts,
/// and one whose cells would move by different amounts.
pub(crate) fn at_page_top(row: &RowLayout) -> Option<RowLayout> {
    let lift = row.cells.first()?.page_top.as_ref()?.lift;
    let same = |c: &CellPart| c.page_top.as_ref().is_some_and(|t| (t.lift - lift).abs() < 0.01);
    // Also rejects NaN.
    if !(lift.abs() < 1000.0 && row.height + lift > 0.0 && row.cells.iter().all(same) && row.merges.is_empty() && row.turned.is_empty()) {
        return None;
    }
    // Every item of the row is in one of its cells.
    if row.cells.iter().map(|c| c.items.len()).sum::<usize>() != row.items.len() {
        return None;
    }
    let mut items = Vec::with_capacity(row.items.len() + row.cells.len());
    let mut cells = Vec::with_capacity(row.cells.len());
    for c in &row.cells {
        let top = c.page_top.as_ref()?;
        let first = items.len();
        let mut content = first..first;
        for i in c.items.clone() {
            let it = row.items.get(i)?;
            if top.content.contains(&i) {
                if i == top.content.start {
                    content.start = items.len();
                }
                let mut it = it.clone();
                it.translate(0.0, lift);
                items.push(it);
                content.end = items.len();
                continue;
            }
            // The cell's own area, shading and borders: they start at the row's top and run on
            // to its bottom, which moves.
            match it {
                // The border the cell has in the row: the opening one replaces it (below).
                Placed::Rule { y0, y1, .. } if (y0 - y1).abs() < 0.01 && *y0 <= 0.01 => {}
                Placed::Rule { x0, y0, x1, y1, border } if (y0 - y1).abs() >= 0.01 => {
                    items.push(Placed::Rule { x0: *x0, y0: y0.min(*y1), x1: *x1, y1: y0.max(*y1) + lift, border: *border });
                }
                Placed::Fill { rect, color } => {
                    items.push(Placed::Fill { rect: Rect::new(rect.x, rect.y, rect.w, (rect.h + lift).max(0.0)), color: *color })
                }
                Placed::Cell { .. } | Placed::Clip { .. } => {
                    let mut it = it.clone();
                    if let Placed::Cell { rect, .. } | Placed::Clip { rect, .. } = &mut it {
                        rect.h = (rect.h + lift).max(0.0);
                    }
                    items.push(it);
                }
                _ => {
                    let mut it = it.clone();
                    it.translate(0.0, lift);
                    items.push(it);
                }
            }
        }
        if let Some(border) = top.border.filter(|b| b.is_drawn()) {
            items.push(Placed::Rule { x0: top.x.0, y0: 0.0, x1: top.x.1, y1: 0.0, border });
        }
        cells.push(CellPart {
            top: c.top,
            items: first..items.len(),
            end: c.end.map(|e| e + lift),
            align: c.align.as_ref().map(|al| CellAlign { content: content.clone(), valign: al.valign, dy: al.dy, height: al.height + lift }),
            page_top: Some(PageTop { border: top.border, x: top.x, lift: 0.0, content }),
        });
    }
    Some(RowLayout {
        height: row.height + lift,
        items,
        bottom: row.bottom,
        edge: row.edge,
        floor: row.floor,
        cells,
        merges: Vec::new(),
        turned: Vec::new(),
    })
}

type CellItems<'a> = Vec<std::borrow::Cow<'a, [Placed]>>;

/// Where cell `ci`'s turned text goes back in the part left on the page: at `at` when it was
/// `here`, unless an earlier place is already marked.
fn mark_put_back(put_back: &mut [usize], ci: usize, here: bool, at: usize) {
    if here && let Some(slot) = put_back.get_mut(ci) {
        *slot = (*slot).min(at);
    }
}

/// Leave the text of `row`'s own turned cells out of their items (`cells`, by cell): when the
/// row splits it is neither kept nor moved on, but laid out again in the part left on the page
/// ([`lay_turned_in_part`]). By cell, where the text was among the cell's items left.
fn without_turned_text(row: &RowLayout, cells: &mut CellItems<'_>) -> Vec<Option<usize>> {
    let mut at = vec![None; cells.len()];
    for tp in &row.turned {
        let (Some(c), Some(items)) = (row.cells.get(tp.part), cells.get_mut(tp.part)) else { continue };
        let start = tp.content.start.saturating_sub(c.items.start).min(items.len());
        let end = tp.content.end.saturating_sub(c.items.start).min(items.len());
        if start < end {
            items.to_mut().drain(start..end);
        }
        if let Some(a) = at.get_mut(tp.part) {
            *a = Some(start);
        }
    }
    at
}

/// The items of each cell of a row being split, with each cell's content end, and the cells
/// aligned to the middle or bottom that fit above `limit`. Those cells go back to the top first:
/// Word runs such a cell from its top when its text doesn't all fit above the cut, and lines it
/// up within the part left on the page (in [`align_in_part`]) when it does.
fn cells_from_top(row: &RowLayout, limit: f32) -> (CellItems<'_>, Vec<Option<f32>>, Vec<Option<&CellAlign>>) {
    let mut ends = Vec::with_capacity(row.cells.len());
    let mut realign = Vec::with_capacity(row.cells.len());
    let cells = row
        .cells
        .iter()
        .map(|c| {
            let items = row.items.get(c.items.clone()).unwrap_or(&[]);
            let Some(al) = c.align.as_ref() else {
                ends.push(c.end);
                realign.push(None);
                return std::borrow::Cow::Borrowed(items);
            };
            let mut items = std::borrow::Cow::Borrowed(items);
            shift_content(&mut items, c, al, -al.dy);
            let end = c.end.map(|e| e - al.dy);
            ends.push(end);
            realign.push(end.is_some_and(|e| e <= limit + 0.01).then_some(al));
            items
        })
        .collect();
    (cells, ends, realign)
}

/// Line up the middle and bottom cells marked in `realign` within the part of the row left on the
/// page: as tall as the other cells' text kept there (by `splits`) and the bottom margin.
///
/// A middle or bottom cell whose text goes on to the next page is lined up in that part too, by
/// the text it keeps here: it moves down by the difference between the tallest text kept in the
/// part and its own (half of it when centred), so a cell keeping as much as the tallest stays.
/// Measured in Word for Windows with a row cut after 17 lines: a cell that keeps 15 of them
/// starts one line down when centred and two lines down when bottom-aligned, beside a cell that
/// keeps all 17; on the following pages every cell starts at the top. Returns how far each cell
/// that goes on was moved down here.
fn align_in_part(
    row: &RowLayout,
    cells: &mut [std::borrow::Cow<[Placed]>],
    splits: &[Vec<usize>],
    realign: &[Option<&CellAlign>],
    ends: &mut [Option<f32>],
    cut: f32,
) -> Vec<f32> {
    let mut lowered = vec![0.0; cells.len()];
    if row.cells.iter().all(|c| c.align.is_none()) {
        return lowered;
    }
    let limit = cut - row.bottom.clamp(0.0, cut);
    let mut kept = f32::MIN;
    // Where the text each of those cells keeps on the page ends.
    let mut own = vec![f32::MIN; cells.len()];
    for ((((items, splits), _), end), own) in
        cells.iter().zip(splits).zip(realign).zip(ends.iter()).zip(&mut own).filter(|(((_, al), _), _)| al.is_none())
    {
        // No further than the cell's content: its last paragraph may have dropped its space after.
        let end = end.unwrap_or(f32::MAX);
        for (it, &split) in items.iter().zip(splits) {
            let bottom = match (it.turned_bounds(), it) {
                (Some(r), _) => Some(r.bottom()),
                // A paragraph kept whole ends with its space after.
                (None, Placed::Lines { para, l0, y, .. }) if split > *l0 => crate::item_bottom(*y, para, *l0, split)
                    .filter(|&b| b <= limit + 0.01)
                    .map(|b| if split == para.lines.len() { (b + para.rp.space_after).min(end.max(b)).min(limit) } else { b }),
                (None, Placed::Image { rect, .. } | Placed::Shape { rect, .. } | Placed::Graphic { rect, .. } | Placed::Clip { rect, .. }) => {
                    Some(rect.bottom())
                }
                // A row of a nested table that stays: down to its bottom border, below its text.
                (None, Placed::Cell { rect, .. }) => Some(rect.bottom()),
                _ => None,
            };
            if let Some(b) = bottom.filter(|&b| b <= limit + 0.01) {
                kept = kept.max(b);
                *own = own.max(b);
            }
        }
    }
    // A middle or bottom cell whose text all stays counts as kept text too, so the others line
    // up against it.
    if kept > f32::MIN {
        kept = ends.iter().zip(realign).filter(|(_, al)| al.is_some()).filter_map(|(end, _)| *end).fold(kept, f32::max);
    }
    let part = if kept > f32::MIN { kept + row.bottom } else { cut };
    for (((((items, al), c), end), own), lowered) in cells.iter_mut().zip(realign).zip(&row.cells).zip(ends).zip(own).zip(&mut lowered) {
        let Some(e) = *end else { continue };
        let (al, dy) = match (al, c.align.as_ref()) {
            (Some(al), _) => {
                let room = (part - al.height).max(0.0);
                let dy = if al.valign == VAlign::Center { room / 2.0 } else { room };
                (*al, dy.min((limit - e).max(0.0)))
            }
            // Its text goes on: what it keeps here, against the tallest text kept.
            (None, Some(al)) if own > f32::MIN => {
                let room = (kept - own).max(0.0);
                *lowered = if al.valign == VAlign::Center { room / 2.0 } else { room };
                (al, *lowered)
            }
            _ => continue,
        };
        shift_content(items, c, al, dy);
        *end = Some(e + dy);
    }
    lowered
}

/// Move the content of cell `c` (its items `items`) down by `dy`.
fn shift_content(items: &mut std::borrow::Cow<[Placed]>, c: &CellPart, al: &CellAlign, dy: f32) {
    for k in al.content.clone() {
        if let Some(it) = k.checked_sub(c.items.start).and_then(|k| items.to_mut().get_mut(k)) {
            it.translate(0.0, dy);
        }
    }
}

/// Whether widow/orphan control leaves a cell with nothing on this page though its first line
/// would fit there.
fn widow_leaves_cell_empty(items: &[Placed], splits: &[usize], limit: f32) -> bool {
    let fits = |bottom: f32| bottom <= limit + 0.01;
    let first = items.iter().zip(splits).find_map(|(it, &split)| text_lines(it).map(|t| (t, split)));
    let Some(((para, l0, l1, y), split)) = first else { return false };
    split == l0
        && para.rp.widow_control
        && l1.saturating_sub(l0) > 1
        && crate::item_bottom(y, para, l0, l1).is_some_and(|bottom| !fits(bottom))
        && para.lines.get(l0).is_some_and(|l| fits(y + l.top - para.lines.get(l0).map_or(0.0, |f| f.top) + l.height))
}

/// Whether a cell's only content is a one-line paragraph (not a nested table, picture or
/// vertically merged cell) that `line_split` moved on although its line fits above `limit`: only
/// its space after doesn't.
fn one_line_cell_moves_on(items: &[Placed], splits: &[usize], limit: f32, row_height: f32, own_depth: Option<usize>, areas: &[Rect]) -> bool {
    // Everything in the cell other than its own area, rules, fills and background picture.
    let mut content = items.iter().zip(splits.iter().copied()).filter(|(it, _)| match it {
        Placed::Lines { .. } | Placed::Image { .. } | Placed::Shape { .. } | Placed::Graphic { .. } => true,
        Placed::Clip { rect, .. } => !areas.contains(rect),
        Placed::Cell { table, .. } => Some(table.0.len()) > own_depth,
        _ => false,
    });
    let (Some((it, split)), None) = (content.next(), content.next()) else { return false };
    let Some((para, l0, l1, y)) = text_lines(it) else { return false };
    // A vertically merged cell runs past this row: not observed, left as it was.
    let merged =
        items.iter().any(|c| matches!(c, Placed::Cell { rect, table, .. } if Some(table.0.len()) == own_depth && rect.h > row_height + 0.01));
    !merged && l0 == 0 && l1 == 1 && para.lines.len() == 1 && split == l0 && para.lines.first().is_some_and(|l| y + l.height <= limit + 0.01)
}

/// A cell paragraph's placed lines (not turned text): the paragraph, its lines `l0..l1` and the
/// top of line `l0`.
fn text_lines(it: &Placed) -> Option<(&ParaLayout, usize, usize, f32)> {
    match it {
        Placed::Lines { para, l0, l1, y, .. } if it.turned_bounds().is_none() => Some((para, *l0, *l1, *y)),
        _ => None,
    }
}

/// The first of lines `l0..l1` of `para` (placed with line `l0`'s top at `y`) that does not fit
/// above `limit`: the last line of a cell's last paragraph needs room down to the cell's content
/// `end`, its space after. Widow control keeps two lines on either side of the break, or moves
/// the paragraph on whole.
///
/// `first`: the paragraph is the topmost content of its cell on a page the row doesn't start
/// below other content on (the row continues from the page before, or starts the page). Moving
/// it whole would gain nothing, and Word then splits it where the lines fall (measured with
/// synthetic documents, Word for Windows 16.0, compatibility mode 15): a lone first line stays,
/// and a three-line paragraph with room for two splits two and one, not leaving the first line
/// alone (a continuation's lone line stays too). A paragraph of four lines or more still takes
/// one more line along with its widow.
/// Without this, nothing was kept and the row ran off the bottom of the page (#6823).
fn line_split(para: &ParaLayout, (l0, l1): (usize, usize), y: f32, limit: f32, end: Option<f32>, first: bool) -> usize {
    let n = para.lines.len();
    let mut k = l0;
    while k < l1 {
        let Some(bottom) = crate::item_bottom(y, para, l0, k + 1) else { break };
        let bottom = if k + 1 == n { end.map_or(bottom, |e| e.max(bottom)) } else { bottom };
        if bottom > limit + 0.01 {
            break;
        }
        k += 1;
    }
    // The body's rule differs: there a widow takes a line along only when three or more lines are
    // on the page (`place_para_in_flow`).
    if para.rp.widow_control && k > l0 && k < l1 {
        // A widow: take one more line along, unless that leaves nothing of a paragraph that
        // starts the page on it, or its first line alone.
        if n - k == 1 {
            let taken = k - 1;
            if !(first && (taken <= l0 || (l0 == 0 && taken == 1))) {
                k = taken;
            }
        }
        // An orphan (the first line alone): the paragraph moves on whole.
        if l0 == 0 && k == 1 && !first {
            k = 0;
        }
    }
    k
}

/// Most copies of a tiled cell picture drawn.
const MAX_TILES: usize = 400;

/// Add a cell's background picture, cut off at the cell's edges `rect`, to `items`.
fn push_cell_picture(items: &mut Vec<Placed>, pic: Option<&wordcraft_doc::props::CellPicture>, rect: Rect, story: StoryRef, path: &[u32]) {
    if let Some(pic) = pic {
        let images = cell_picture(pic, rect, story, path);
        if !images.is_empty() {
            items.push(Placed::Clip { rect, spin: wordcraft_geom::Spin::default(), items: images });
        }
    }
}

/// A cell's background picture in `rect` (the cell's area): once at its own size where its
/// alignment puts it, tiled from the cell's top left, or stretched over the cell.
fn cell_picture(pic: &wordcraft_doc::props::CellPicture, rect: Rect, story: StoryRef, path: &[u32]) -> Vec<Placed> {
    use wordcraft_doc::props::PictureRepeat;
    let [w, h] = pic.size;
    let image = |r: Rect| Placed::Image {
        rect: r,
        media: pic.media.clone(),
        crop: [0.0; 4],
        story,
        path: wordcraft_doc::Path(path.to_vec()),
        off: usize::MAX,
        spin: wordcraft_geom::Spin::default(),
        fx: Default::default(),
    };
    let sized = w.is_finite() && h.is_finite() && w > 0.1 && h > 0.1;
    match pic.repeat {
        PictureRepeat::Stretch => vec![image(rect)],
        PictureRepeat::Tile if sized => {
            let (cols, rows) = ((rect.w / w).ceil().max(1.0), (rect.h / h).ceil().max(1.0));
            // Too many tiles to draw (or a cell of no finite size): one picture stretched over
            // the cell, as a page's picture is, so the cell is always covered.
            let tiles = cols * rows;
            if !tiles.is_finite() || tiles > MAX_TILES as f32 {
                return vec![image(rect)];
            }
            let (cols, rows) = (cols as usize, rows as usize);
            (0..rows)
                .flat_map(|r| (0..cols).map(move |c| (r, c)))
                .map(|(r, c)| image(Rect::new(rect.x + c as f32 * w, rect.y + r as f32 * h, w, h)))
                .collect()
        }
        _ if sized => {
            let at = |a: f32| if a.is_finite() { a.clamp(0.0, 1.0) } else { 0.0 };
            let x = rect.x + (rect.w - w) * at(pic.align[0]);
            let y = rect.y + (rect.h - h) * at(pic.align[1]);
            vec![image(Rect::new(x, y, w, h))]
        }
        _ => Vec::new(),
    }
}

/// The parts of `r` above `cut` and below it, the latter moved up by `shift` (onto the
/// continuation of a row split at `cut`).
fn split_rect(r: Rect, cut: f32, shift: f32) -> (Option<Rect>, Option<Rect>) {
    let above = (r.y < cut).then(|| Rect::new(r.x, r.y, r.w, (r.bottom().min(cut) - r.y).max(0.0)));
    let top = (r.y - shift).max(0.0);
    let below = (r.bottom() > cut).then(|| Rect::new(r.x, top, r.w, (r.bottom() - shift - top).max(0.0)));
    (above, below)
}

/// A cell's table style parts.
type Region = PartSet;

/// How `t`'s rows and columns fall into its style's parts.
fn bands_of(t: &Table, style: Option<&TableStyleProps>) -> TableBands {
    TableBands::new(&t.props.look, style.map(|s| &s.parts), t.rows.iter().map(|r| r.props.header))
}

/// The parts of the cell at grid column `g` spanning `span` of `ncols` columns in row `ri`.
fn region_of(bands: &TableBands, t: &Table, ri: usize, g: usize, span: usize, ncols: usize) -> Region {
    PartSet::of_cell(bands, (ri, t.rows.len()), (g, span, ncols))
}

/// The table style's text formatting in `region`: each part's character formatting and paragraph
/// alignment over the last, lowest precedence first (ECMA-376 §17.7.6).
fn region_text(st: &TableStyleProps, region: Region) -> CellText {
    let mut chr = wordcraft_doc::CharProps::default();
    let mut para = st.para.clone();
    for part in region.iter() {
        let f = st.part(part);
        chr.overlay(&f.chr);
        if f.align.is_some() {
            para.align = f.align;
        }
    }
    CellText { para, chr }
}

/// Each column's narrowest and widest content, cell margins included: its longest word and its
/// longest line. A cell spanning columns shares what they lack between them; nested tables count
/// with their own. `None` when every cell is empty.
fn column_content(ctx: &mut Ctx, story: StoryRef, t: &Table, style: Option<&TableStyleProps>, depth: usize, grid: &[f32]) -> Option<Vec<(f32, f32)>> {
    let margins_def = default_margins(t, style);
    // The grid's width once: counting it walks every row.
    let ncols = grid_cols(t);
    let mut cols = vec![(0.0f32, 0.0f32); ncols.max(1)];
    let mut spanning = Vec::new();
    let mut any = false;
    // Whether the grid holds preferred widths (computed once: it walks every cell).
    let preferred = !is_automatic(t);
    // The style's borders, overlaid by the table's own: what a spanning cell's side borders take.
    let mut tborders = style.and_then(|s| s.parts.borders).unwrap_or_default();
    if let Some(own) = t.props.borders {
        tborders.overlay(&own);
    }
    let bands = bands_of(t, style);
    for (ri, row) in t.rows.iter().enumerate() {
        let margins_def = row_margins(row, margins_def);
        let mut g = row.first_grid();
        for (ci, cell) in row.cells.iter().enumerate() {
            let span = cell.span();
            if cell.props.vmerge != VMerge::Continue {
                let text = style.map(|st| region_text(st, region_of(&bands, t, ri, g, cell.span(), cols.len())));
                let m = cell.props.resolved_margins(margins_def);
                // The margins, or what thick side borders keep clear where that is more
                // ([`text_insets`]), as layout insets the text.
                let (l, r) = text_insets(t, (style, &bands, &tborders), (ri, ci, g), cols.len(), (m[1], m[3]));
                let side = l + r;
                // Turned text asks for the room its lines take across the column, never for
                // the width of its words laid flat (Word: a column of turned headers keeps its
                // grid width when one line fits).
                // A turned cell in a column with a preferred width doesn't give any of it up to
                // other columns either.
                let (lo, hi) = if cell.props.text_direction.is_turned() {
                    let across = turned_across(ctx, story, cell, row, m, text.as_ref(), depth);
                    let keep = grid.get(g).filter(|w| preferred && span == 1 && w.is_finite()).map_or(0.0, |w| (w - side).clamp(0.0, UNBOUNDED));
                    (across.max(keep), across.max(keep))
                } else {
                    blocks_content(ctx, story, &cell.blocks, text.as_ref(), depth)
                };
                any |= hi > 0.0;
                let mut need = (lo + side, hi + side);
                // A cell set not to wrap keeps its column at least as wide as its point width,
                // else (an automatic or a percentage width) as its longest paragraph on one line:
                // one unbreakable piece. Not in a table with fixed layout, nested or not.
                if span == 1 && !t.props.fixed && is_no_wrap_measured(cell) {
                    need.0 = need.0.max(no_wrap_dxa(cell).unwrap_or(need.1));
                }
                match cols.get_mut(g) {
                    Some(col) if span == 1 => *col = (col.0.max(need.0), col.1.max(need.1)),
                    _ => {
                        let edges = (g == row.first_grid(), g.saturating_add(span) >= ncols.saturating_sub(row.grid_after()));
                        // A spanning cell counts its margins and its borders' room as measured for
                        // spans ([`side_borders`]), not what they keep its text clear of.
                        let clear = side - m[1] - m[3];
                        spanning.push((g, span, (need.0 - clear, need.1 - clear), side_borders(cell, &tborders, edges)));
                    }
                }
            }
            g += span;
        }
        spanning.extend(row_gaps(row, g).map(|(g, span, w)| (g, span, (w, w), 0.0)));
    }
    for (g, span, need, borders) in spanning {
        let Some(cs) = cols.get_mut(g..g.saturating_add(span).min(ncols)) else { continue };
        let n = cs.len().max(1) as f32;
        let have_hi: f32 = cs.iter().map(|c| c.1).sum();
        let preferred = (!is_automatic(t)).then(|| grid.get(g..g + cs.len())).flatten();
        share_span_min(cs, preferred, need.0, borders);
        for c in cs {
            c.1 += (need.1 - have_hi).max(0.0) / n;
        }
    }
    any.then_some(cols)
}

/// Shares a span's extra minimum (its longest word beyond what its columns already need). In a
/// table whose grid holds preferred widths, a cell that fits its columns' preferred widths,
/// `borders` (its side borders' room, see [`side_borders`]) counted, leaves them alone, as in Word
/// ([`share_fitting_span`]); one that doesn't fit shares its extra in grid proportion. Each column
/// keeps its own text minimum; automatic tables share the extra equally. Measured in Word for
/// Windows with a 300 pt table of 150, 100, 25 and 25 pt columns under a cell spanning them all:
/// with a picture up to 300 pt wide in that cell the columns keep their widths, with one 300.5 pt
/// wide the first three come out 144.2, 98.2 and 29.1 pt; with 1.5 pt borders a 298.9 pt picture
/// already moves them.
fn share_span_min(cols: &mut [(f32, f32)], grid: Option<&[f32]>, need: f32, borders: f32) {
    let extra = (need - cols.iter().map(|c| c.0).sum::<f32>()).max(0.0);
    let weight = |w: &f32| if w.is_finite() { w.clamp(0.0, UNBOUNDED) } else { 0.0 };
    let total = grid.map_or(0.0, |grid| grid.iter().take(cols.len()).map(weight).sum::<f32>());
    match grid {
        Some(grid) if total > 0.0 && need + borders <= total + 0.01 => share_fitting_span(cols, grid, need),
        Some(grid) if total > 0.0 => {
            for (c, w) in cols.iter_mut().zip(grid) {
                c.0 += extra * weight(w) / total;
            }
        }
        _ => {
            let share = extra / cols.len().max(1) as f32;
            for c in cols {
                c.0 += share;
            }
        }
    }
}

/// The minimum `need` of a cell that fits its columns' preferred widths `grid`, shared among them:
/// a column that needs more for itself than its share by preferred width keeps that, and what is
/// left of the cell's minimum goes to the other columns by their preferred widths. The columns
/// then need the cell's minimum between them and no more (or what they need for themselves, when
/// that is more), and none of them more than its preferred width unless its own content does. So
/// a column with wide content of its own takes room from the others: with a 300 pt picture over
/// columns of 150, 100, 25 and 25 pt and a 50 pt picture in the third, the table stays 300 pt wide
/// and the third column is 50 pt, as in Word (which takes the 25 pt from the second column alone;
/// here every other column gives its share).
fn share_fitting_span(cols: &mut [(f32, f32)], grid: &[f32], need: f32) {
    let weight = |w: &f32| if w.is_finite() { w.clamp(0.0, UNBOUNDED) } else { 0.0 };
    let (mut rest, mut weights) = (need, grid.iter().take(cols.len()).map(weight).sum::<f32>());
    // Columns keeping their own minimum: each one leaves the others less to share, so more of
    // them may come to need more than their share.
    let mut own = vec![false; cols.len()];
    loop {
        let mut more = false;
        for ((c, w), own) in cols.iter().zip(grid).zip(own.iter_mut()) {
            if !*own && (weights <= 0.0 || c.0 > rest * weight(w) / weights) {
                *own = true;
                rest -= c.0;
                weights -= weight(w);
                more = true;
            }
        }
        if !more {
            break;
        }
    }
    for ((c, w), own) in cols.iter_mut().zip(grid).zip(&own) {
        if !own && weights > 0.0 {
            c.0 = c.0.max(rest * weight(w) / weights);
        }
    }
}

/// The room a cell's left and right borders take from its width when Word decides whether the
/// cell fits its columns: half of each border, less a quarter of a point. `edges` tells whether
/// the cell is the first and the last of its row. Measured in Word for Windows with a picture in a
/// cell spanning a 300 pt table: with borders of 0.5, 1.5, 3 and 6 pt all round, the widest
/// picture that leaves the columns alone is 299.7, 298.7, 297.2 and 294.1 pt (the next ones tried,
/// 299.8, 298.9, 297.3 and 294.5 pt, move them).
fn side_borders(cell: &Cell, table: &Borders, (first, last): (bool, bool)) -> f32 {
    let own = cell.props.borders.unwrap_or_default();
    let half = |b: Option<Border>| b.filter(Border::is_visible).map_or(0.0, |b| b.width.clamp(0.0, 12.0) / 2.0);
    let left = half(own.left.or(if first { table.left } else { table.inside_v }));
    let right = half(own.right.or(if last { table.right } else { table.inside_v }));
    (left + right - 0.25).max(0.0)
}

/// The grid columns row `row` leaves empty before its first cell and after its last one (which
/// ends at grid column `end`) when it gives their width (`w:wBefore`, `w:wAfter`): (first column,
/// columns, width in points). Column widths make room for them like for an empty cell.
fn row_gaps(row: &Row, end: usize) -> impl Iterator<Item = (usize, usize, f32)> {
    let p = &row.props;
    [(0, row.first_grid(), p.w_before), (end, row.grid_after(), p.w_after)]
        .into_iter()
        .filter(|&(_, n, _)| n > 0)
        .filter_map(|(g, n, w)| w.filter(|w| w.is_finite() && *w > 0.0).map(|w| (g, n, w.min(1584.0))))
}

/// How far a turned cell's lines reach across its column: its paragraphs laid out as the turned
/// cell is drawn (lines as long as the row's height allows; in a row with no height, as long as
/// the text needs unwrapped, as the row's final height isn't known yet), the extent of their lines stacked side by side. List counters and the equation
/// count are put back, so measuring doesn't use up numbers. A turned cell inside another turned
/// cell's text (or its measure) asks for nothing: measuring it would lay out what it holds once
/// more at every level of nesting, so the layouts would multiply with the depth.
fn turned_across(ctx: &mut Ctx, story: StoryRef, cell: &Cell, row: &Row, m: [f32; 4], text: Option<&CellText>, depth: usize) -> f32 {
    if ctx.turned_depth > 0 {
        return 0.0;
    }
    let snap = (ctx.counters.clone(), ctx.eq_count);
    ctx.turned_depth += 1;
    let len = match (row.props.height, row.props.height_rule) {
        (Some(h), HeightRule::Exact) if h > 0.0 => (h - m[0].max(0.0) - m[2].max(0.0)).clamp(4.0, TURNED_LIMIT),
        (Some(h), _) if h > 0.0 => h.clamp(4.0, TURNED_LIMIT),
        _ => {
            let probe = layout_box(ctx, BoxInput::cell(story, &cell.blocks, &[], TURNED_MAX, text, depth)).items;
            (ctx.counters, ctx.eq_count) = (snap.0.clone(), snap.1);
            natural_length(&probe).clamp(4.0, TURNED_MAX)
        }
    };
    let laid = layout_box(ctx, BoxInput::cell(story, &cell.blocks, &[], len, text, depth));
    ctx.turned_depth -= 1;
    (ctx.counters, ctx.eq_count) = snap;
    let across = laid.height.max(laid.floats_bottom);
    if across.is_finite() { across.clamp(0.0, UNBOUNDED) } else { 0.0 }
}

/// The narrowest and widest a block list can be laid out.
pub(crate) fn blocks_content(ctx: &mut Ctx, story: StoryRef, blocks: &Blocks, text: Option<&CellText>, depth: usize) -> (f32, f32) {
    let (mut lo, mut hi) = (0.0f32, 0.0f32);
    for b in blocks.iter() {
        let (l, h) = match &**b {
            Block::Para(p) => {
                let label = list_level(ctx, p).map(|l| (String::new(), l));
                ctx.para_measured(p, UNBOUNDED, text, label, para_content)
            }
            // A nested table: its fixed width, else its columns' but at least its preferred width
            // (its own, else its grid's when it has preferred widths at all). One whose width
            // comes from its columns is narrowed to the cell, as far as its columns' longest
            // words, and doesn't widen the cell before that; with room to spare it is as wide as
            // layout makes it: the widths its columns ask for (its cells', else its grid's), a
            // column narrower than its longest word as wide as the word, however long its text,
            // and what it takes beside its columns (its indent and the halves of its outer lines).
            Block::Table(nt) if depth < 8 => {
                let grid = if is_automatic(nt) { 0.0 } else { nt.grid.iter().filter(|w| w.is_finite()).map(|w| w.max(0.0)).sum() };
                let width = preferred_width(nt).1.filter(|w| w.is_finite()).unwrap_or(grid).clamp(0.0, UNBOUNDED);
                if nt.props.fixed && width > 0.0 {
                    (width, width)
                } else {
                    let style = table_style(ctx, nt);
                    let by_columns = preferred_width(nt) == (None, None) && !nt.props.fixed && !is_automatic(nt);
                    let own = if by_columns { cell_widths(nt, grid_cols(nt).max(1)) } else { None };
                    let weights = own.unwrap_or_else(|| preferred_grid(nt, width, ctx.doc.settings.compat_mode));
                    let cols = column_content(ctx, story, nt, style.as_ref(), depth + 1, &weights).unwrap_or_default();
                    let (l, h) = cols.iter().fold((0.0, 0.0), |(l, h), c| (l + c.0, h + c.1));
                    if by_columns {
                        let out = outside(ctx, nt, default_margins(nt, style.as_ref()), &table_borders(nt, style.as_ref()));
                        let word = |i: usize| cols.get(i).map_or(0.0, |c: &(f32, f32)| if c.0.is_finite() { c.0 } else { 0.0 });
                        // Cells that give percentages share the grid's total out instead.
                        let shares = nt.rows.iter().any(|r| r.cells.iter().any(|c| c.props.width_pct.is_some()));
                        let wide = if shares { width.max(h) } else { weights.iter().enumerate().map(|(i, w)| w.max(word(i))).sum() };
                        ((l + out).max(0.0), (wide + out).max(0.0))
                    } else {
                        (width.max(l), width.max(h))
                    }
                }
            }
            Block::Table(_) | Block::SubDocument(_) => (0.0, 0.0),
        };
        lo = lo.max(l);
        hi = hi.max(h);
    }
    (lo, hi)
}

/// The list level `p` is in, for its indents (without counting it: measuring isn't laying out).
fn list_level(ctx: &Ctx, p: &Paragraph) -> Option<wordcraft_doc::numbering::Level> {
    let n = p.props.numbering.or_else(|| ctx.styles.resolve_para(&p.props).numbering).filter(|n| n.num != 0)?;
    ctx.numbering.level(n.num, n.level).cloned()
}

/// A width to lay a paragraph out in so that only its own line breaks end lines.
pub(crate) const UNBOUNDED: f32 = 100_000.0;

/// A paragraph's longest word and longest line (between line breaks), indents included.
fn para_content(pl: &ParaLayout) -> (f32, f32) {
    let (lo, hi, _) = para_widths(pl);
    (lo, hi)
}

/// [`para_content`], and the length of its first line (up to the first line break), indents
/// included. (A hanging paragraph without a label gives its longest line as its first.)
fn para_widths(pl: &ParaLayout) -> (f32, f32, f32) {
    if let Some((lo, hi)) = hanging_content(pl) {
        return (lo, hi, hi);
    }
    let indents = pl.rp.indent_left.max(0.0) + pl.rp.indent_right.max(0.0) + pl.rp.indent_first.max(0.0);
    let (mut word, mut line, mut spaces) = (0.0f32, 0.0f32, 0.0f32);
    let (mut lo, mut hi) = (0.0f32, 0.0f32);
    let mut first = None;
    let tails = field_tails(&pl.clusters);
    for (c, &tail) in pl.clusters.iter().zip(&tails) {
        let adv = if c.adv.is_finite() { c.adv.clamp(0.0, UNBOUNDED) } else { 0.0 };
        match c.kind {
            // A field result's later words take room on the line but make no word to fit.
            _ if tail && c.kind == ClKind::Space => spaces += adv,
            _ if tail => {
                line += spaces + adv;
                spaces = 0.0;
            }
            ClKind::Space => {
                lo = lo.max(word);
                word = 0.0;
                spaces += adv;
            }
            ClKind::LineBreak | ClKind::PageBreak | ClKind::ColumnBreak => {
                lo = lo.max(word);
                hi = hi.max(line);
                first.get_or_insert(line);
                (word, line, spaces) = (0.0, 0.0, 0.0);
            }
            _ => {
                word += adv;
                line += spaces + adv;
                spaces = 0.0;
                if c.break_after {
                    lo = lo.max(word);
                    word = 0.0;
                }
            }
        }
    }
    (lo.max(word) + indents, hi.max(line) + indents, first.unwrap_or(line) + indents)
}

/// A paragraph's longest line and its first line, as [`para_widths`] gives them.
pub(crate) fn para_lines(pl: &ParaLayout) -> (f32, f32) {
    let (_, hi, first) = para_widths(pl);
    (hi, first)
}

/// How far a list label pushes the first line's text past its indent, in a paragraph laid out
/// left aligned and left to right (the rest of the pair is unused).
pub(crate) fn label_shift(pl: &ParaLayout) -> (f32, f32) {
    let start = pl.rp.indent_left.max(0.0) + pl.rp.indent_first.max(0.0);
    // The leftmost: reordered right-to-left text runs from its far end.
    let text = pl.lines.first().and_then(|l| l.xs.iter().copied().reduce(f32::min)).unwrap_or(start);
    ((text - start).max(0.0), 0.0)
}

/// Whether `cell` is set not to wrap (`w:noWrap`) in a way the column widths follow: not turned
/// and with no percentage width.
fn is_no_wrap(cell: &Cell) -> bool {
    is_no_wrap_measured(cell) && cell.props.width_pct.is_none()
}

/// Whether `cell` is set not to wrap (`w:noWrap`) in a way its column's narrowest width follows:
/// not turned, whatever its preferred width. One with a percentage width keeps its text on one
/// line without pinning its column to a width ([`is_no_wrap`]).
fn is_no_wrap_measured(cell: &Cell) -> bool {
    cell.props.no_wrap && !cell.props.text_direction.is_turned()
}

/// A cell set not to wrap with a point preferred width (`w:tcW` dxa): that width.
fn no_wrap_dxa(cell: &Cell) -> Option<f32> {
    is_no_wrap(cell).then_some(cell.props.width).flatten().filter(|w| w.is_finite() && *w > 0.0).map(|w| w.min(1584.0))
}

/// Each grid column's no-wrap preferred width: the widest point width (`w:tcW` dxa) of a
/// single-column cell set not to wrap in it (Word: such a column starts from that width and never
/// gives any of it up).
fn no_wrap_widths(t: &Table, ncols: usize) -> Vec<Option<f32>> {
    let mut pins = vec![None; ncols];
    if t.props.fixed {
        return pins;
    }
    for row in &t.rows {
        let mut g = row.first_grid();
        for cell in &row.cells {
            let span = cell.span();
            if span == 1
                && cell.props.vmerge != VMerge::Continue
                && let (Some(w), Some(pin)) = (no_wrap_dxa(cell), pins.get_mut(g))
            {
                *pin = Some(pin.map_or(w, |p: f32| p.max(w)));
            }
            g = g.saturating_add(span);
        }
    }
    pins
}

/// Start each column with a no-wrap preferred width (`pins`) at that width; the other columns
/// share what is left of the table's width `total` in their current proportions.
fn pin_no_wrap(grid: &mut [f32], pins: &[Option<f32>], total: f32) {
    if grid.len() != pins.len() || pins.iter().all(Option::is_none) {
        return;
    }
    let pinned: f32 = pins.iter().flatten().sum();
    let free: f32 = grid.iter().zip(pins).filter(|(_, p)| p.is_none()).map(|(w, _)| *w).sum();
    let room = if total.is_finite() { (total - pinned).max(0.0) } else { 0.0 };
    let k = if free > 0.0 && free.is_finite() { room / free } else { 1.0 };
    for (w, p) in grid.iter_mut().zip(pins) {
        *w = match p {
            Some(p) => *p,
            None => *w * k,
        };
    }
}

/// Intrinsic widths when the first line starts somewhere other than the positive left indent.
/// A short label can fit entirely on that line. For longer text, try each break opportunity:
/// the prefix stays at the first-line origin and the remaining words need the later-line origin.
/// Numbered paragraphs and positional tabs retain their existing measurement; positional stops
/// depend on the measuring width, so their advances cannot bound a fixed content prefix.
fn hanging_content(pl: &ParaLayout) -> Option<(f32, f32)> {
    let rp = &pl.rp;
    if (rp.indent_left >= 0.0 && rp.indent_first >= 0.0) || pl.label.is_some() || rp.numbering.is_some_and(|n| n.num != 0) || !pl.ptabs.is_empty() {
        return None;
    }
    let left = rp.indent_left.max(0.0);
    let first = (rp.indent_left + rp.indent_first).max(0.0);
    let right = rp.indent_right.max(0.0);
    // Only the first explicit line can use the first-line origin. Its breakable fragments
    // store (width, end of prefix); a reverse pass considers all splits in linear time.
    let mut words = Vec::new();
    let (mut word, mut line, mut spaces) = (0.0f32, 0.0f32, 0.0f32);
    let (mut later_min, mut tab_min, mut max) = (0.0f32, 0.0f32, 0.0f32);
    let mut first_line = true;
    let clusters = pl.clusters.iter().map(|c| (c.kind, c.adv, c.break_after));
    for (kind, adv, break_after) in clusters.chain(std::iter::once((ClKind::LineBreak, 0.0, false))) {
        let adv = if adv.is_finite() { adv.clamp(0.0, UNBOUNDED) } else { 0.0 };
        let hard_break = matches!(kind, ClKind::LineBreak | ClKind::PageBreak | ClKind::ColumnBreak);
        let boundary = match kind {
            ClKind::Space => {
                spaces += adv;
                true
            }
            ClKind::Tab => {
                // A tab endpoint occupies the prefix even when no text follows it.
                line += spaces + adv;
                spaces = 0.0;
                if first_line {
                    // A fixed tab bounds the whole prefix, independently of word splits.
                    tab_min = tab_min.max(line + first);
                } else {
                    later_min = later_min.max(line + left);
                }
                true
            }
            ClKind::Marker => false,
            ClKind::LineBreak | ClKind::PageBreak | ClKind::ColumnBreak => true,
            _ => {
                word += adv;
                line += spaces + adv;
                spaces = 0.0;
                break_after
            }
        };
        if boundary && word > 0.0 {
            if first_line {
                words.push((word, line));
            } else {
                later_min = later_min.max(word + left);
            }
            word = 0.0;
        }
        if hard_break {
            if line > 0.0 {
                max = max.max(line + if first_line { first } else { left });
            }
            (line, spaces) = (0.0, 0.0);
            first_line = false;
        }
    }
    let mut min = words.last().map_or(0.0, |&(_, end)| end + first);
    let mut remaining = 0.0f32;
    for (a, b) in words.iter().zip(words.iter().skip(1)).rev() {
        remaining = remaining.max(b.0 + left);
        min = min.min((a.1 + first).max(remaining));
    }
    let min = min.max(later_min).max(tab_min);
    Some((min + right, max.max(min) + right))
}

/// Whether text among a cell's `items` reaches out of the cell, whose edges are at `x0` and `x1`:
/// a line whose own edges lie outside them (a negative left, first-line or right indent larger
/// than the cell's margin), or whose text does (set at a tab stop past the cell). Word cuts such
/// text off at the cell's edges, with borders or without, in a first column and beside another
/// cell alike (measured in Word for Windows: a line of underscores set 21.3 pt out of its cell
/// to the left starts at the cell's edge, three of them and part of the fourth gone; a line that
/// a right indent of -40 pt lets run 34.6 pt past the cell ends at its edge; the first letter
/// of a numbered clause that the tab after its number takes to a stop past the cell is not
/// drawn; text set out by less than the cell's margin is whole).
fn hangs_out(items: &[Placed], (x0, x1): (f32, f32)) -> bool {
    let outside = |a: f32, b: f32| a < x0 - 0.01 || b > x1 + 0.01;
    items.iter().any(|it| match it {
        Placed::Lines { x: at, para, l0, l1, turn: TextDirection::Horizontal, .. } if !para.rp.bidi => {
            para.lines.get(*l0..*l1).is_some_and(|lines| {
                lines.iter().any(|l| outside(at + l.left, at + l.right) || text_reach(para, l).is_some_and(|(a, b)| outside(at + a, at + b)))
            })
        }
        _ => false,
    })
}

/// Where a line's text starts and where it ends, without the spaces after its last word (they
/// hang past the edge of any wrapped line). `None` for a line with nothing but spaces, and for
/// one in visual order, whose clusters are not where `xs` has them.
fn text_reach(para: &ParaLayout, l: &Line) -> Option<(f32, f32)> {
    if !l.vis.is_empty() {
        return None;
    }
    let last = (l.c0..l.c1).rev().find(|c| para.clusters.get(*c).is_some_and(|cl| cl.kind != ClKind::Space))?;
    Some((*l.xs.first()?, *l.xs.get(last + 1 - l.c0)?))
}

/// Whether nothing in `t` asks for a width (its own or any cell's): its columns then follow
/// their content alone.
fn is_automatic(t: &Table) -> bool {
    preferred_width(t) == (None, None) && cells_automatic(t)
}

/// Whether no cell of `t` asks for a width.
fn cells_automatic(t: &Table) -> bool {
    t.rows.iter().all(|r| r.cells.iter().all(|c| c.props.width.is_none() && c.props.width_pct.is_none()))
}

/// Consistent cell boundaries replace a stale grid without changing its total width.
/// Every boundary must be declared; missing or conflicting preferences keep the grid.
fn apply_cell_widths(t: &Table, grid: &mut [f32]) {
    if let Some(widths) = stale_grid_widths(t, grid) {
        grid.copy_from_slice(&widths);
        return;
    }
    apply_cell_edges(t, grid);
}

/// [`apply_cell_widths`] without the stale-grid rule: the rows' edges are kept only where they
/// add up to the grid's total.
fn apply_cell_edges(t: &Table, grid: &mut [f32]) {
    const WIDTH_EPSILON: f32 = 0.01;
    let total: f32 = grid.iter().sum();
    if grid.is_empty() || !total.is_finite() {
        return;
    }
    let mut edges = vec![None; grid.len() + 1];
    edges[0] = Some(0.0);
    edges[grid.len()] = Some(total);
    for row in &t.rows {
        let Some(pct_total) = rounded_pct_total(row, grid.len()) else { return };
        let (mut g, mut x) = (0usize, 0.0f32);
        for cell in &row.cells {
            let width = match (cell.props.width_pct, cell.props.width) {
                (Some(pct), _) => total * pct / pct_total,
                (_, Some(width)) => width,
                _ => return,
            };
            if !width.is_finite() || width <= 0.0 {
                return;
            }
            if cell.props.width_pct.is_some()
                && cell.props.width.is_some_and(|absolute| !absolute.is_finite() || (absolute - width).abs() > WIDTH_EPSILON)
            {
                return;
            }
            g = g.saturating_add(cell.span());
            x += width;
            let Some(edge) = edges.get_mut(g) else { return };
            if !x.is_finite() || edge.is_some_and(|previous: f32| (previous - x).abs() > WIDTH_EPSILON) {
                return;
            }
            if edge.is_none() {
                *edge = Some(x);
            }
        }
        if g != grid.len() {
            return;
        }
    }
    let widths: Option<Vec<f32>> = edges.windows(2).map(|pair| Some(pair[1]? - pair[0]?)).collect();
    let Some(widths) = widths.filter(|widths| widths.iter().all(|w| *w > 0.0)) else { return };
    // A grid Word wrote from these percentages is within its rounding of them and is kept
    // exactly, as `apply_pct_widths` keeps it (#6575).
    let rounding = 0.05 + total * 0.0002;
    let pct = t.rows.iter().any(|r| r.cells.iter().any(|c| c.props.width_pct.is_some()));
    if pct && grid.iter().zip(&widths).all(|(g, w)| (g - w).abs() <= rounding) {
        return;
    }
    grid.copy_from_slice(&widths);
}

/// An autofit table whose own point width differs from its grid's total, but matches its rows
/// of complete point-width cells (within 0.5 pt), takes its columns from the cell edges: Word
/// treats the grid as stale (storytold/wordcraft#6525). Fixed and percentage-width tables, rows
/// with skipped columns and conflicting edges keep the grid.
fn stale_grid_widths(t: &Table, grid: &[f32]) -> Option<Vec<f32>> {
    const WIDTH_EPSILON: f32 = 0.5;
    const EDGE_EPSILON: f32 = 0.01;
    let width = t.props.width.filter(|w| w.is_finite() && (w - grid.iter().sum::<f32>()).abs() > WIDTH_EPSILON)?;
    if t.props.fixed || t.props.width_pct.is_some() || t.rows.is_empty() {
        return None;
    }
    let mut edges = vec![None; grid.len() + 1];
    *edges.first_mut()? = Some(0.0);
    for row in &t.rows {
        if row.first_grid() != 0 || row.grid_after() != 0 {
            return None;
        }
        let (mut g, mut x) = (0usize, 0.0f32);
        for cell in &row.cells {
            x += cell.props.width.filter(|w| w.is_finite() && *w > 0.0 && cell.props.width_pct.is_none())?;
            g = g.saturating_add(cell.span());
            let edge = edges.get_mut(g)?;
            if edge.is_some_and(|previous: f32| (previous - x).abs() > EDGE_EPSILON) {
                return None;
            }
            edge.get_or_insert(x);
        }
        if g != grid.len() {
            return None;
        }
    }
    if ((*edges.last()?)? - width).abs() > WIDTH_EPSILON {
        return None;
    }
    let widths: Option<Vec<f32>> = edges
        .windows(2)
        .map(|pair| match pair {
            [Some(a), Some(b)] => Some(b - a),
            _ => None,
        })
        .collect();
    widths.filter(|widths| widths.iter().all(|w| *w > 0.0))
}

// Word retains a complete percentage row rounded down by one OOXML fiftieth-percent unit.
// Normalize that remainder before solving shared boundaries; real conflicts still reject the row.
fn rounded_pct_total(row: &Row, columns: usize) -> Option<f32> {
    const PERCENT_TOTAL: f64 = 100.0;
    const OOXML_PCT_UNIT: f64 = 1.0 / 50.0;
    if row.cells.iter().fold(0usize, |n, c| n.saturating_add(c.span())) != columns {
        return Some(PERCENT_TOTAL as f32);
    }
    let total = row.cells.iter().try_fold((0.0, 0.0), |(sum, error), cell| {
        let pct = cell.props.width_pct.filter(|p| p.is_finite() && *p > 0.0)?;
        // Only the representation error of the supplied f32 values may cross the unit bound.
        let step = if pct.next_up().is_finite() { f64::from(pct.next_up()) - f64::from(pct) } else { f64::from(pct) - f64::from(pct.next_down()) };
        Some((sum + f64::from(pct), error + step / 2.0))
    });
    match total {
        Some((sum, error)) if PERCENT_TOTAL - sum > error && PERCENT_TOTAL - sum <= OOXML_PCT_UNIT + error => Some(sum as f32),
        Some((sum, error)) if (PERCENT_TOTAL - sum).abs() > error => None,
        _ => Some(PERCENT_TOTAL as f32),
    }
}

/// The preferred width of every grid column, when each row has one cell per column, each with a
/// point width (`w:tcW` dxa) and every row agrees; `None` otherwise (spans, skipped columns,
/// percentages, automatic or differing widths, turned text).
fn column_preferred_widths(t: &Table, ncols: usize) -> Option<Vec<f32>> {
    let first = t.rows.first()?;
    let widths: Vec<f32> = first.cells.iter().map(|c| c.props.width.filter(|w| w.is_finite() && *w > 0.0)).collect::<Option<_>>()?;
    if widths.len() != ncols {
        return None;
    }
    let same = t.rows.iter().all(|r| {
        r.first_grid() == 0
            && r.grid_after() == 0
            && r.cells.len() == ncols
            && r.cells.iter().zip(&widths).all(|(c, w)| {
                c.span() == 1
                    && c.props.width_pct.is_none()
                    && !c.props.text_direction.is_turned()
                    && c.props.width.is_some_and(|cw| (cw - w).abs() < 0.01)
            })
    });
    same.then_some(widths)
}

/// Word's autofit for a top-level table whose cells' preferred widths (`w:tcW` dxa, the same in
/// every row) do not add up to its width. Word ignores the saved grid and starts from each
/// column's preferred width, raised to its longest word (`p`). When the columns then ask for
/// more than the table's width `W` (`w:tblW` dxa, or the available width when automatic), each
/// gives up room in proportion to its slack over its longest word; when they ask for less (a
/// point table width only), they widen to `W` in proportion to `p`. When even the longest words
/// don't fit in `W`, `None`: the general path keeps today's handling.
fn preferred_autofit(t: &Table, content: &[(f32, f32)], avail: f32, depth: usize) -> Option<Vec<f32>> {
    let (width_pct, width) = preferred_width(t);
    if depth > 1 || t.props.fixed || width_pct.is_some() || !avail.is_finite() || avail <= 0.0 {
        return None;
    }
    let table_w = match width {
        Some(w) if w.is_finite() && w > 0.0 => Some(w.min(1584.0)),
        Some(_) => return None,
        None => None,
    };
    let pref = column_preferred_widths(t, content.len())?;
    let asked: f32 = pref.iter().sum();
    let w = table_w.unwrap_or(avail);
    // Preferred widths that add up to the table's width keep today's handling (grid and donors).
    // An automatic table only changes when its columns ask for more than the room and its saved
    // grid disagrees with them (as Word saves it): a grid that matches the cells is a table
    // deliberately widened past the margin, which keeps its widths (not measured).
    let saved: f32 = t.grid.iter().filter(|w| w.is_finite()).sum();
    if (asked - w).abs() < 0.5 || (table_w.is_none() && (asked <= w || (saved - asked).abs() < 0.5)) {
        return None;
    }
    let mins: Vec<f32> = content.iter().map(|c| c.0).collect();
    share_preferred(&pref, &mins, w)
}

/// The column widths for preferred widths `pref` and narrowest widths `mins` (longest word plus
/// the cell margins) in a table `w` wide: see [`preferred_autofit`]. `None` when the narrowest
/// widths alone don't fit.
pub(crate) fn share_preferred(pref: &[f32], mins: &[f32], w: f32) -> Option<Vec<f32>> {
    let clean = |v: f32| if v.is_finite() { v.clamp(0.0, 1584.0) } else { 0.0 };
    if pref.len() != mins.len() || !w.is_finite() || w <= 0.0 {
        return None;
    }
    let mins: Vec<f32> = mins.iter().map(|m| clean(*m)).collect();
    let p: Vec<f32> = pref.iter().zip(&mins).map(|(p, m)| clean(*p).max(*m)).collect();
    let sum_p: f32 = p.iter().sum();
    let sum_min: f32 = mins.iter().sum();
    if sum_min > w {
        return None;
    }
    if sum_p > w {
        let slack: f32 = p.iter().zip(&mins).map(|(p, m)| p - m).sum();
        if slack < 0.01 {
            return None;
        }
        let excess = sum_p - w;
        return Some(p.iter().zip(&mins).map(|(p, m)| (p - excess * (p - m) / slack).max(*m)).collect());
    }
    if sum_p < w && sum_p > 0.0 {
        return Some(p.iter().map(|p| p / sum_p * w).collect());
    }
    Some(p)
}

/// Word sizes each column by the percentage its cells ask for, whichever rows ask: cells without a
/// preferred width take no part, so a header row of percentages sizes the automatic rows below it.
/// The percentages are shares of the table's width, scaled up when they come short of 100%; past
/// 100% the columns take their shares left to right until the width runs out
/// (`overfull_shares`). A table without a
/// width of its own takes `avail` when autofit and its grid's width when fixed. Where rows ask
/// different percentages of a column it takes the largest. A merged cell's percentage is shared
/// by the columns under it that ask none of their own, in their grid proportions (Word shares it
/// by their content), and makes no column narrower than it asks. Measured in Word. Columns no cell
/// sizes and absolute widths keep the grid.
fn apply_pct_widths(t: &Table, grid: &mut [f32], avail: f32) {
    let mut pcts: Vec<Option<f32>> = vec![None; grid.len()];
    let mut merged: Vec<(usize, usize, f32)> = Vec::new();
    for row in &t.rows {
        let mut g = row.first_grid();
        for cell in &row.cells {
            if cell.props.width.is_some() {
                return;
            }
            if let Some(p) = cell.props.width_pct {
                if !p.is_finite() || p <= 0.0 {
                    return;
                }
                if cell.span() == 1 {
                    let Some(slot) = pcts.get_mut(g) else { return };
                    *slot = Some(slot.map_or(p, |q| q.max(p)));
                } else {
                    merged.push((g, cell.span(), p));
                }
            }
            g = g.saturating_add(cell.span());
        }
    }
    for (g, span, p) in merged {
        let Some(cols) = pcts.get_mut(g..g.saturating_add(span)) else { return };
        let Some(weights) = grid.get(g..g.saturating_add(span)) else { return };
        let own: f32 = cols.iter().flatten().sum();
        let free: f32 = cols.iter().zip(weights).filter(|(c, _)| c.is_none()).map(|(_, w)| *w).sum();
        let rest = (p - own).max(0.0);
        if free > 0.0 {
            for (c, w) in cols.iter_mut().zip(weights) {
                if c.is_none() {
                    *c = Some(rest * w / free);
                }
            }
        } else if own > 0.0 && rest > 0.0 {
            // Every column asks its own, short of the merged cell's: they grow to it together.
            cols.iter_mut().flatten().for_each(|c| *c *= p / own);
        }
    }
    let Some(pcts) = pcts.into_iter().collect::<Option<Vec<f32>>>() else { return };
    if pcts.iter().any(|p| *p <= 0.0) {
        return;
    }
    let sum: f32 = pcts.iter().sum();
    let (own_pct, own_w) = preferred_width(t);
    let own_width = own_pct.is_some_and(|p| p > 0.0) || own_w.is_some_and(|w| w > 0.0);
    // A table with its own width is scaled to it afterwards; any positive total will do. A fixed
    // table without one keeps its grid's width.
    let total = if own_width || t.props.fixed { grid.iter().sum() } else { avail };
    if !sum.is_finite() || sum <= 0.0 || !total.is_finite() || total <= 0.0 {
        return;
    }
    if sum <= 100.0 {
        let shares: Vec<f32> = pcts.iter().map(|p| total * (p / sum)).collect();
        // A grid Word wrote from these same percentages is within its rounding of them (whole
        // twips, and percentages in fiftieths): it is kept exactly. Rebuilt, a column could come
        // out a few hundredths of a point narrower and wrap its text differently (#6575).
        let rounding = 0.05 + total * 0.0002;
        if grid.iter().zip(&shares).all(|(g, s)| (g - s).abs() <= rounding) {
            return;
        }
        grid.copy_from_slice(&shares);
        return;
    }
    // A grid too narrow for the floor in every column shares its width out instead, so the table
    // keeps it.
    let floor = if t.props.fixed { FIXED_PCT_MIN_COLUMN.min(total / pcts.len() as f32) } else { 0.0 };
    grid.copy_from_slice(&overfull_shares(&pcts, total, floor));
}

/// Over 100%, as Word lays it out: the columns take their shares left to right until the table's
/// width runs out; the column it runs out in takes what is left, and those after it nothing. In an
/// autofit table autofit then widens them to their longest words at the others' expense. In a
/// fixed table they keep `floor` each, their text clipped, and the shares are of what is left
/// once those are set aside.
fn overfull_shares(pcts: &[f32], total: f32, floor: f32) -> Vec<f32> {
    let mut starved = 0;
    loop {
        let room = (total - floor * starved as f32).max(0.0);
        let mut used = 0.0;
        let mut short = 0;
        let widths: Vec<f32> = pcts
            .iter()
            .map(|p| {
                let w = (room * p / 100.0).min(room - used);
                if w < floor || w <= 0.0 {
                    short += 1;
                    return floor;
                }
                used += w;
                w
            })
            .collect();
        // More columns starved than were set aside for: set aside for them and share again.
        if short <= starved || starved >= pcts.len() {
            return widths;
        }
        starved = short;
    }
}

/// The narrowest a fixed table's columns get when the percentages before them fill the table
/// (measured in Word: 2 pt, with or without a table width).
const FIXED_PCT_MIN_COLUMN: f32 = 2.0;

/// The 4 pt a nearly empty column is given at least comes out of the other columns, in
/// proportion to what each has above it, so the table keeps `room` (its own width).
fn floors_within(grid: &mut [f32], room: f32) {
    let over = grid.iter().sum::<f32>() - room;
    let spare: f32 = grid.iter().map(|w| (w - 4.0).max(0.0)).sum();
    if over > 0.01 && spare + 0.01 >= over {
        let k = (over / spare).min(1.0);
        grid.iter_mut().for_each(|w| *w -= (*w - 4.0).max(0.0) * k);
    }
}

/// Word's autofit for a table whose widths may follow its content (`tblLayout` not fixed).
/// - With no preferred width anywhere (the table's and every cell's automatic) the columns come
///   from their content alone: each its widest line if they all fit in `avail`, else shared out
///   between narrowest and widest in proportion to how much each can give.
/// - With a preferred width for the table (`target`, percent or points) but none for its cells,
///   the grid is ignored too and the columns share that width by their content: in proportion
///   to their widest lines when those fit, else between narrowest and widest as above (measured
///   in Word: a 100 % table of six automatic cells, with one grid column or six equal ones). A
///   nearly empty column keeps 4 pt, which comes out of the others so the table keeps its width
///   (measured on Word: 102.8, 217.0 and 131.5 pt laid out, 102.7, 216.7 and 131.5 drawn).
/// - A table whose width comes from its columns (`preferred`, see `table_frame`) keeps them
///   while they fit `avail`, its room: a column narrower than its longest word grows to it, and
///   the table with it (measured on Word: cells of 50 and 250 pt, the first holding an 85 pt
///   word, come out 95.78 and 250.01 pt wide). Wider than the room (a template library writes
///   cells of 6000 and 24000 twips on an A4 page) the table is squeezed the way Word does it:
///   every column gets its longest word, and the room left is shared in proportion to how far
///   each preferred width exceeds that, so a column of short labels keeps most of its lines
///   whole while one of running text wraps. (Measured against Word: 116 pt predicted, 116 pt
///   drawn; 94.35 and 387.05 predicted, 94.34 and 387.20 drawn.)
/// - Otherwise the grid stands, but no column is narrower than its longest word: those columns
///   widen, the table first growing into `room` (a table without a preferred width: measured in
///   Word, the other columns keep their widths), then the columns with room to spare giving up
///   the rest, equal widths each down to their own longest word. Their own words are never broken
///   while a column can give.
fn autofit(grid: &mut [f32], content: &[(f32, f32)], t: &Table, avail: f32, room: f32, preferred: Option<&[f32]>, target: Option<f32>) {
    if grid.len() != content.len() || !avail.is_finite() {
        return;
    }
    if let Some(tw) = target.filter(|w| w.is_finite() && *w > 0.0)
        && cells_automatic(t)
    {
        let (lo, hi) = content.iter().fold((0.0f32, 0.0f32), |(l, h), c| (l + c.0, h + c.1.max(c.0)));
        for (w, c) in grid.iter_mut().zip(content) {
            let (min, max) = (c.0, c.1.max(c.0));
            *w = if hi <= tw && hi > 0.01 {
                max * tw / hi
            } else if lo < tw && hi - lo >= 0.01 {
                min + (max - min) * (tw - lo) / (hi - lo)
            } else {
                min
            }
            .max(4.0);
        }
        if hi <= tw && hi > 0.01 {
            floors_within(grid, tw);
        }
        return;
    }
    if is_automatic(t) {
        let (lo, hi) = content.iter().fold((0.0f32, 0.0f32), |(l, h), c| (l + c.0, h + c.1.max(c.0)));
        let k = if hi <= avail {
            1.0
        } else if lo >= avail || hi - lo < 0.01 {
            0.0
        } else {
            (avail - lo) / (hi - lo)
        };
        for (w, c) in grid.iter_mut().zip(content) {
            *w = (c.0 + (c.1.max(c.0) - c.0) * k).max(4.0);
        }
        return;
    }
    if let Some(pref) = preferred.filter(|p| p.len() == grid.len()) {
        // No column under 4 pt, unless it is given narrower: Word saves slivers of half a point
        // beside a ragged edge and keeps them.
        let floor = |p: &f32| if p.is_finite() { p.clamp(0.0, 4.0) } else { 4.0 };
        let mins: Vec<f32> = content.iter().zip(pref).map(|(c, p)| if c.0.is_finite() { c.0.max(floor(p)) } else { floor(p) }).collect();
        let lo: f32 = mins.iter().sum();
        let room = (avail - lo).max(0.0);
        let give: Vec<f32> = pref.iter().zip(&mins).map(|(p, m)| if p.is_finite() { (p - m).max(0.0) } else { 0.0 }).collect();
        let total_give: f32 = give.iter().sum();
        // While they fit, the preferred widths stand and a column narrower than its longest word
        // grows to it, the table with it.
        let k = if total_give > 0.01 { (room / total_give).min(1.0) } else { 0.0 };
        for ((w, m), g) in grid.iter_mut().zip(&mins).zip(&give) {
            *w = m + g * k;
        }
        return;
    }
    let short: f32 = grid.iter().zip(content).map(|(w, c)| (c.0 - *w).max(0.0)).sum();
    if short < 0.01 {
        return;
    }
    // The table grows into the room beside it first; the donors give the rest, equal widths
    // each until they reach their own content minimum.
    let mut remaining = (short - room.max(0.0)).max(0.0);
    let mut rooms: Vec<_> = grid.iter().zip(content).map(|(w, c)| *w - c.0).filter(|room| *room > 0.0).collect();
    rooms.sort_by(f32::total_cmp);
    let mut share = 0.0;
    for (i, r) in rooms.iter().enumerate() {
        if remaining < 0.01 {
            break;
        }
        share = remaining / (rooms.len() - i) as f32;
        if share <= *r {
            break;
        }
        remaining -= r;
    }
    for (w, c) in grid.iter_mut().zip(content) {
        *w = if *w < c.0 { c.0 } else { *w - (*w - c.0).min(share) };
    }
}

#[cfg(test)]
mod width_tests {
    use super::*;

    fn span_floor_table() -> Table {
        let mut table = Table::new(1, 2, 100.0);
        table.props.style = None;
        table.props.cell_margins = Some([0.0, 20.0, 0.0, 20.0]);
        table.rows[0].props.exceptions = Some(Box::new(wordcraft_doc::props::TableProps { cell_margins: Some([0.0; 4]), ..Default::default() }));
        table.rows[0].cells.truncate(1);
        table.rows[0].cells[0].props.span = 2;
        table.rows[0].cells[0].blocks.clear();
        table
    }

    #[test]
    fn rows_outrank_grid_total() {
        let mut table = Table::new(3, 4, 400.0);
        let rows = [vec![(4, 400.0)], vec![(2, 150.0), (1, 200.0), (1, 50.0)], vec![(1, 60.0), (1, 90.0), (2, 250.0)]];
        for (row, widths) in table.rows.iter_mut().zip(rows) {
            row.cells.truncate(widths.len());
            for (cell, (span, width)) in row.cells.iter_mut().zip(widths) {
                cell.props.span = span;
                cell.props.width = Some(width);
            }
        }
        table.grid = vec![100.0, 200.0, 250.0, 100.0];
        table.props.width = Some(400.0);
        let mut grid = table.grid.clone();

        apply_cell_widths(&table, &mut grid);
        assert_eq!(grid, [60.0, 90.0, 200.0, 50.0]);

        table.props.fixed = true;
        grid.copy_from_slice(&table.grid);
        apply_cell_widths(&table, &mut grid);
        assert_eq!(grid, [100.0, 200.0, 250.0, 100.0], "a fixed table keeps its grid");
    }

    #[test]
    fn span_minima_share_cell_floor() {
        let table = span_floor_table();
        assert_eq!(measure_table_columns(&wordcraft_doc::Document::new(), &table), vec![(6.0, 6.0); 2]);
    }

    #[test]
    fn span_minima_keep_uncovered() {
        let mut table = span_floor_table();
        table.grid.resize(4, 25.0);
        let mut sibling = wordcraft_doc::table::Cell::empty();
        sibling.blocks.clear();
        sibling.props.margins = Some([0.0, 3.0, 0.0, 7.0]);
        table.rows[0].cells.push(sibling);
        assert_eq!(measure_table_columns(&wordcraft_doc::Document::new(), &table), vec![(6.0, 6.0), (6.0, 6.0), (22.0, 22.0), (52.0, 52.0)]);
    }

    #[test]
    fn span_minima_cover_clamped_grid() {
        let mut table = span_floor_table();
        let mut leading = wordcraft_doc::table::Cell::empty();
        leading.blocks.clear();
        table.rows[0].cells.insert(0, leading);
        table.rows[0].cells[1].props.span = u32::MAX;
        let columns = measure_table_columns(&wordcraft_doc::Document::new(), &table);
        assert_eq!(columns.len(), wordcraft_doc::table::MAX_COLS);
        assert_eq!(columns[0], (12.0, 12.0));
        let share = 12.0 / (wordcraft_doc::table::MAX_COLS - 1) as f32;
        assert_eq!(columns[1..], vec![(share, share); wordcraft_doc::table::MAX_COLS - 1]);
    }

    #[test]
    fn span_minima_keep_budget_tail() {
        let mut table = span_floor_table();
        table.grid.resize(5, 20.0);
        let mut spent = wordcraft_doc::table::Cell::empty();
        spent.blocks = vec![wordcraft_doc::para_block(wordcraft_doc::Paragraph::new()); MEASURE_BUDGET];
        table.rows[0].cells.push(spent);
        let mut tail = wordcraft_doc::table::Cell::empty();
        tail.props.span = 2;
        table.rows[0].cells.push(tail);
        assert_eq!(
            measure_table_columns(&wordcraft_doc::Document::new(), &table),
            vec![(6.0, 6.0), (6.0, 6.0), (12.0, 12.0), (52.0, 52.0), (52.0, 52.0)]
        );
    }

    #[test]
    fn span_minima_skip_partial_cell() {
        let mut table = span_floor_table();
        table.rows[0].cells[0].blocks = vec![wordcraft_doc::para_block(wordcraft_doc::Paragraph::new()); MEASURE_BUDGET + 1];
        assert_eq!(measure_table_columns(&wordcraft_doc::Document::new(), &table), vec![(52.0, 52.0); 2]);
    }

    #[test]
    fn autofit_shares_donor_loss() {
        crate::test_fonts();
        let table = Table::new(1, 4, 260.0);
        let mut grid = [30.0, 120.0, 20.0, 90.0];
        let content = [(28.0, 28.0), (40.0, 120.0), (40.0, 40.0), (30.0, 90.0)];
        autofit(&mut grid, &content, &table, 260.0, 0.0, None, None);
        assert_eq!(grid, [28.0, 111.0, 40.0, 81.0]);
    }

    /// #5074 review (and #6575): a grid Word wrote from the cells' percentages is kept exactly,
    /// while one that is off by more than Word's rounding is rebuilt from them.
    #[test]
    fn a_grid_matching_its_percentages_is_kept() {
        let mut t = Table::new(1, 3, 300.0);
        t.props.width = Some(300.0);
        for (cell, p) in t.rows[0].cells.iter_mut().zip([33.32, 33.34, 33.34]) {
            cell.props.width = None;
            cell.props.width_pct = Some(p);
        }
        let mut grid = [99.95, 100.05, 100.0];
        apply_pct_widths(&t, &mut grid, 468.0);
        assert_eq!(grid, [99.95, 100.05, 100.0], "kept");
        let mut stale = [90.0, 110.0, 100.0];
        apply_pct_widths(&t, &mut stale, 468.0);
        assert!(stale.iter().zip([99.96, 100.02, 100.02]).all(|(g, w)| (g - w).abs() < 0.01), "rebuilt: {stale:?}");
    }

    /// #6606 review: a table with a width of its own keeps it when a nearly empty column takes
    /// its 4 pt: they come out of the column the table is stretched by.
    #[test]
    fn a_stretched_table_keeps_its_width_beside_a_nearly_empty_column() {
        let mut table = Table::new(1, 2, 100.0);
        table.rows[0].cells.iter_mut().for_each(|c| c.props.width = None);
        let mut grid = [50.0, 50.0];
        autofit(&mut grid, &[(20.0, 20.0), (0.0, 0.0)], &table, 468.0, 0.0, None, Some(100.0));
        assert!((grid.iter().sum::<f32>() - 100.0).abs() < 0.01 && grid[1] >= 4.0 - 0.01 && grid[0] > grid[1], "{grid:?}");
        // The other column may give all it has above its own 4 pt.
        let mut table = Table::new(1, 2, 8.0);
        table.rows[0].cells.iter_mut().for_each(|c| c.props.width = None);
        let mut grid = [4.0, 4.0];
        autofit(&mut grid, &[(2.0, 2.0), (0.0, 0.0)], &table, 468.0, 0.0, None, Some(8.0));
        assert!(grid.iter().all(|w| (w - 4.0).abs() < 0.01), "{grid:?}");
    }

    #[test]
    fn autofit_exhausts_donors() {
        crate::test_fonts();
        let table = Table::new(1, 2, 50.0);
        let mut grid = [30.0, 20.0];
        autofit(&mut grid, &[(25.0, 25.0), (40.0, 40.0)], &table, 50.0, 0.0, None, None);
        assert_eq!(grid, [25.0, 40.0]);
    }

    #[test]
    fn autofit_keeps_fitting_widths() {
        crate::test_fonts();
        let table = Table::new(1, 3, 120.0);
        let mut grid = [30.0, 40.0, 50.0];
        autofit(&mut grid, &[(10.0, 10.0), (20.0, 20.0), (30.0, 30.0)], &table, 120.0, 0.0, None, None);
        assert_eq!(grid, [30.0, 40.0, 50.0]);
    }
}

#[cfg(test)]
mod cell_width_tests {
    use super::*;

    fn merged_width_table() -> Table {
        let mut table = Table::new(3, 4, 400.0);
        let rows = [vec![(4, 400.0)], vec![(2, 150.0), (1, 200.0), (1, 50.0)], vec![(1, 60.0), (1, 90.0), (2, 250.0)]];
        for (row, widths) in table.rows.iter_mut().zip(rows) {
            row.cells.truncate(widths.len());
            for (cell, (span, width)) in row.cells.iter_mut().zip(widths) {
                cell.props.span = span;
                cell.props.width = Some(width);
            }
        }
        table
    }

    #[test]
    fn merged_rows_replace_stale_grid() {
        let table = merged_width_table();
        let mut grid = table.grid.clone();
        apply_cell_widths(&table, &mut grid);
        assert_eq!(grid, [60.0, 90.0, 200.0, 50.0]);
    }

    #[test]
    fn percent_rows_replace_grid() {
        let mut table = merged_width_table();
        for cell in table.rows.iter_mut().flat_map(|row| &mut row.cells) {
            cell.props.width_pct = cell.props.width.map(|width| width / 4.0);
            cell.props.width = None;
        }
        let mut grid = table.grid.clone();
        apply_cell_widths(&table, &mut grid);
        assert_eq!(grid, [60.0, 90.0, 200.0, 50.0]);

        table.rows[1].cells[0].props.width_pct = None;
        table.rows[1].cells[0].props.width = Some(150.0);
        grid.copy_from_slice(&table.grid);
        apply_cell_widths(&table, &mut grid);
        assert_eq!(grid, [60.0, 90.0, 200.0, 50.0]);
    }

    fn rounded_width_table() -> Table {
        let mut table = Table::new(3, 6, 468.0);
        table.grid = vec![25.0, 25.0, 30.0, 300.0, 44.0, 44.0];
        for row in &mut table.rows {
            for (cell, pct) in row.cells.iter_mut().zip([18.58, 7.28, 16.04, 18.36, 17.38, 22.34]) {
                cell.props.width = None;
                cell.props.width_pct = Some(pct);
            }
        }
        table
    }

    #[test]
    fn rounded_percent_rows_fit() {
        for total in [468.0, 422.05, 1584.0] {
            let table = rounded_width_table();
            let mut grid: Vec<_> = table.grid.iter().map(|width| width * total / 468.0).collect();
            apply_cell_widths(&table, &mut grid);
            for (width, pct) in grid.iter().zip([18.58, 7.28, 16.04, 18.36, 17.38, 22.34]) {
                assert!((width - total * pct / 99.98).abs() < 0.01, "{grid:?}");
            }
            assert!((grid.iter().sum::<f32>() - total).abs() < 0.01);
        }
    }

    #[test]
    fn rounded_spans_share_edges() {
        let mut table = rounded_width_table();
        table.rows[0].cells.remove(1);
        table.rows[0].cells[0].props.span = 2;
        table.rows[0].cells[0].props.width_pct = Some(25.86);
        let mut grid = table.grid.clone();
        apply_cell_widths(&table, &mut grid);
        assert!((grid[0] - 468.0 * 18.58 / 99.98).abs() < 0.01);
        assert!((grid[1] - 468.0 * 7.28 / 99.98).abs() < 0.01);
    }

    #[test]
    fn rounding_has_one_unit_limit() {
        for (first, expected) in [
            (18.58, Some(99.98)),
            (18.5801, Some(99.9801)),
            (18.599998, Some(100.0)),
            (18.57999, None),
            (18.5799, None),
            (18.56, None),
            (18.62, None),
        ] {
            let mut table = rounded_width_table();
            table.rows[0].cells[0].props.width_pct = Some(first);
            let total = rounded_pct_total(&table.rows[0], 6);
            assert_eq!(total.is_some(), expected.is_some(), "first {first}: {total:?}");
            if let (Some(actual), Some(expected)) = (total, expected) {
                assert!((actual - expected).abs() < 0.00002, "first {first}: {actual} != {expected}");
            }
        }
    }

    #[test]
    fn mixed_preferences_must_agree() {
        for offset in [0.0, 2.0, f32::NAN] {
            let mut table = rounded_width_table();
            table.rows[0].cells[0].props.width = Some(468.0 * 18.58 / 99.98 + offset);
            let mut grid = table.grid.clone();
            apply_cell_widths(&table, &mut grid);
            if offset == 0.0 {
                assert!((grid[0] - 468.0 * 18.58 / 99.98).abs() < 0.01);
            } else {
                assert_eq!(grid, table.grid, "conflicting or invalid absolute width keeps the grid");
            }
        }
    }

    #[test]
    fn overfull_percent_rows_keep_grid() {
        for total in [1.0, 100.0, 468.0, 1000.0] {
            let mut table = Table::new(2, 2, total);
            for cell in table.rows.iter_mut().flat_map(|row| &mut row.cells) {
                cell.props.width = None;
                cell.props.width_pct = Some(50.001);
            }
            let mut grid = table.grid.clone();
            apply_cell_widths(&table, &mut grid);
            assert_eq!(grid, table.grid, "width {total}");
        }
    }

    #[test]
    fn percent_roundoff_keeps_widths() {
        let mut table = Table::new(2, 3, 468.0);
        // A stale grid, so replacing it shows (one within rounding of the shares is kept).
        table.grid = vec![100.0, 168.0, 200.0];
        let percentages = [33.34, 33.32, 33.34];
        for row in &mut table.rows {
            for (cell, pct) in row.cells.iter_mut().zip(percentages) {
                cell.props.width = None;
                cell.props.width_pct = Some(pct);
            }
        }
        let mut grid = table.grid.clone();
        apply_cell_widths(&table, &mut grid);
        for (width, pct) in grid.iter().zip(percentages) {
            assert!((width - 468.0 * pct / 100.0).abs() < 0.0001, "{grid:?}");
        }
        assert_ne!(grid, table.grid);
    }

    /// #6575: a grid Word wrote from the same percentages stays exactly as written.
    #[test]
    fn percent_rows_keep_matching_grid() {
        let mut table = Table::new(2, 3, 300.0);
        table.grid = vec![99.95, 100.05, 100.0];
        for cell in table.rows.iter_mut().flat_map(|row| &mut row.cells) {
            cell.props.width = None;
        }
        for row in &mut table.rows {
            for (cell, pct) in row.cells.iter_mut().zip([33.32, 33.34, 33.34]) {
                cell.props.width_pct = Some(pct);
            }
        }
        let mut grid = table.grid.clone();
        apply_cell_widths(&table, &mut grid);
        assert_eq!(grid, table.grid);
    }

    /// A gridSpan=2 cell's right edge is shared with the percentage cells of the other rows.
    #[test]
    fn spanned_percent_row_keeps_boundary() {
        let mut table = Table::new(2, 3, 300.0);
        table.grid = vec![10.0, 10.0, 280.0];
        table.rows[0].cells.truncate(2);
        table.rows[0].cells[0].props.span = 2;
        for (row, pcts) in table.rows.iter_mut().zip([vec![60.0, 40.0], vec![20.0, 40.0, 40.0]]) {
            for (cell, pct) in row.cells.iter_mut().zip(pcts) {
                cell.props.width = None;
                cell.props.width_pct = Some(pct);
            }
        }
        let mut grid = table.grid.clone();
        apply_cell_widths(&table, &mut grid);
        let spanned = grid[0] + grid[1];
        assert!((spanned - 180.0).abs() < 0.01 && (grid[0] - 60.0).abs() < 0.01, "{grid:?}");
        assert!((grid.iter().sum::<f32>() - 300.0).abs() < 0.01, "{grid:?}");
    }

    /// A row of 101% is not normalised: the grid is left to the other width rules.
    #[test]
    fn percent_row_over_100_keeps_grid() {
        let mut table = Table::new(1, 3, 300.0);
        table.grid = vec![50.0, 100.0, 150.0];
        for (cell, pct) in table.rows[0].cells.iter_mut().zip([33.0, 34.0, 34.0]) {
            cell.props.width = None;
            cell.props.width_pct = Some(pct);
        }
        let mut grid = table.grid.clone();
        apply_cell_widths(&table, &mut grid);
        assert_eq!(grid, table.grid);
    }

    #[test]
    fn grid_after_row_keeps_grid() {
        let mut table = Table::new(2, 3, 300.0);
        for row in &mut table.rows {
            for cell in &mut row.cells {
                cell.props.width = Some(100.0);
            }
        }
        table.rows[1].props.grid_after = 1;
        table.grid = vec![150.0, 150.0, 150.0];
        table.props.width = Some(300.0);
        let mut grid = table.grid.clone();

        apply_cell_widths(&table, &mut grid);
        assert_eq!(grid, [150.0, 150.0, 150.0]);
    }

    #[test]
    fn grid_before_row_keeps_grid() {
        let mut table = Table::new(2, 3, 300.0);
        for row in &mut table.rows {
            for cell in &mut row.cells {
                cell.props.width = Some(100.0);
            }
        }
        table.rows[1].props.grid_before = 1;
        table.grid = vec![150.0, 150.0, 150.0];
        table.props.width = Some(300.0);
        let mut grid = table.grid.clone();

        apply_cell_widths(&table, &mut grid);
        assert_eq!(grid, [150.0, 150.0, 150.0]);
    }

    #[test]
    fn disagreeing_row_edges_keep_grid() {
        let mut table = Table::new(2, 3, 300.0);
        for (cell, width) in table.rows[0].cells.iter_mut().zip([100.0, 100.0, 100.0]) {
            cell.props.width = Some(width);
        }
        for (cell, width) in table.rows[1].cells.iter_mut().zip([120.0, 80.0, 100.0]) {
            cell.props.width = Some(width);
        }
        table.grid = vec![150.0, 150.0, 150.0];
        table.props.width = Some(300.0);
        let mut grid = table.grid.clone();

        apply_cell_widths(&table, &mut grid);
        assert_eq!(grid, [150.0, 150.0, 150.0]);
    }

    #[test]
    fn rounding_keeps_conflict_guard() {
        for case in 0..8 {
            let mut table = rounded_width_table();
            match case {
                0 => table.rows[1].cells[0].props.width_pct = Some(18.56),
                1 => table.rows[1].cells[0].props.width_pct = Some(18.60),
                2 => table.rows[1].cells[0].props.width_pct = Some(f32::NAN),
                3 => table.rows[1].cells[0].props.width_pct = None,
                4 => table.rows[1].cells[0].props.width_pct = Some(0.0),
                5 => table.rows[1].cells[0].props.span = 2,
                6 => {
                    table.rows[1].cells[0].props.width_pct = Some(19.58);
                    table.rows[1].cells[3].props.width_pct = Some(17.36);
                }
                _ => table.rows.iter_mut().for_each(|row| row.cells[0].props.width_pct = Some(18.5799)),
            }
            let mut grid = table.grid.clone();
            apply_cell_widths(&table, &mut grid);
            assert_eq!(grid, table.grid, "case {case}");
        }
    }

    #[test]
    fn uncertain_widths_keep_grid() {
        for case in 0..7 {
            let mut table = merged_width_table();
            match case {
                0 => {
                    table.rows[2].cells[1].props.width = Some(95.0);
                    table.rows[2].cells[2].props.width = Some(245.0);
                }
                1 => table.rows[2].cells[1].props.width = None,
                2 => table.rows[2].cells[1].props.width_pct = Some(20.0),
                3 => table.rows.truncate(2),
                4 => table.rows[2].cells[1].props.span = 2,
                5 => table.rows[2].cells[1].props.width = Some(0.0),
                _ => table.rows[2].cells[1].props.width = Some(f32::NAN),
            }
            let mut grid = table.grid.clone();
            apply_cell_widths(&table, &mut grid);
            assert_eq!(grid, table.grid, "case {case}");
        }
    }
}
