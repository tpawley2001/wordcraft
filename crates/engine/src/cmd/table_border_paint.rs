//! Table Design › Borders: Border Painter and Border Sampler. The pen (Line Style, Line Weight,
//! Pen Color) belongs to the app window and comes with each call. A Border Painter click
//! (`table.borderPainter` with page coordinates) paints just the table border under it, as the
//! layout draws it, in one undo step; `table.borderAt` reads the border under a point back, which
//! is what the Border Sampler copies into the pen.
//!
//! Cell borders (`w:tcBorders`, ECMA-376 §17.4.66) win over the table's (§17.4.38), so painting an
//! edge sets the side of every cell that draws it: an inside line is the right of one cell and the
//! left of the next (the bottom of one and the top of the one below), a vertically merged cell's
//! side (§17.4.85) runs down every row of the merge, and a line beside a cell spanning several grid
//! columns (§17.4.17) is painted on every neighbour along it.

use serde_json::{Value, json};
use wordcraft_doc::props::{Border, BorderStyle, Borders, Rgb, VMerge};
use wordcraft_doc::{Path, StoryRef, Table};
use wordcraft_geom::Rect;
use wordcraft_layout::{DocLayout, Placed};

use super::sel_result;
use crate::{CmdError, CmdResult, CommandSpec, Session, p};

/// How far (points) from a drawn border a click still reaches it.
pub const PAINT_REACH: f32 = 3.0;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("table.borderPainter", "Border Painter", "Table Design › Borders", border_painter).params(
            r#"{"page": n, "x": pt, "y": pt, "style"?: "single|double|dotted|dashed|thick|triple|dotDash|wave" (default single), "width"?: pt (1/4 to 6, default 1/2), "color"?: "RRGGBB" | "auto"} (a click in page points, 0-based page: paints the table border within 3 pt of it with that pen, on both cells that share it, a merged cell's whole side; "no table border there" otherwise) | {"kind"?: (as table.borders, default "all"), "style"?, "width"?, "color"?} (without a point: those borders of the selection's table). A colour that isn't RRGGBB or auto is an error. In the app the button turns the painter on as a canvas mode, drawing with the window's pen."#,
        ),
        CommandSpec::new("table.borderAt", "Border Sampler", "Table Design › Borders", border_at)
            .params(r#"{"page": n, "x": pt, "y": pt} → {"style", "width": pt, "color": "RRGGBB" | null} (the table border drawn within 3 pt of the point; an error where there is none. In the app, Border Sampler copies it into the pen and turns Border Painter on.)"#)
            .pure(),
    ]
}

/// The `color` parameter: absent, null, "" and "auto" are automatic; anything else must be RRGGBB.
fn color_param(v: &Value) -> Result<Option<Rgb>, CmdError> {
    match v.get("color") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(c)) if c.is_empty() || c.eq_ignore_ascii_case("auto") => Ok(None),
        Some(Value::String(c)) => Rgb::parse(c).map(Some).ok_or_else(|| CmdError::Params(format!("`color` {c:?} isn't RRGGBB or \"auto\""))),
        Some(_) => Err(CmdError::Params("`color` is \"RRGGBB\" or \"auto\"".into())),
    }
}

/// The pen a call paints with: Word's widths (1/4 to 6 pt), single ½ pt automatic by default.
fn pen_param(v: &Value) -> Result<Border, CmdError> {
    let color = color_param(v)?;
    let style = p::str(v, "style").map_or(BorderStyle::Single, BorderStyle::from_ooxml);
    if style == BorderStyle::None {
        return Err(CmdError::Params("Border Painter paints a line: `style` can't be none".into()));
    }
    let width = p::f32(v, "width").filter(|w| w.is_finite()).unwrap_or(0.5).clamp(0.25, 6.0);
    Ok(Border { style, width, color, space: 0.0 })
}

fn has_point(v: &Value) -> bool {
    ["page", "x", "y"].iter().any(|k| v.get(k).is_some_and(|x| !x.is_null()))
}

fn border_painter(s: &mut Session, v: &Value) -> CmdResult {
    let pen = pen_param(v)?;
    if has_point(v) {
        return paint_at(s, v, pen);
    }
    s.run(
        "table.borders",
        &json!({
            "kind": p::str(v, "kind").unwrap_or("all"),
            "style": pen.style.ooxml(),
            "width": pen.width,
            "color": pen.color.map(Rgb::hex),
        }),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Top,
    Bottom,
    Left,
    Right,
}

/// A cell edge under a point.
#[derive(Clone, Debug)]
struct Edge {
    story: StoryRef,
    table: Path,
    row: usize,
    cell: usize,
    /// The side as drawn on the page (left is the page's left).
    side: Side,
    rect: Rect,
}

/// The nearest cell edge within [`PAINT_REACH`] of (`x`, `y`) on `page`, a nested table's before
/// the table holding it.
fn edge_at(l: &DocLayout, page: usize, x: f32, y: f32) -> Option<Edge> {
    if !x.is_finite() || !y.is_finite() {
        return None;
    }
    let pg = l.pages.get(page)?;
    let mut best: Option<(f32, usize, Edge)> = None;
    for it in &pg.items {
        let Placed::Cell { rect, table, row, cell, story, covered: false, .. } = it else { continue };
        let (left, top, right, bottom) = (rect.x, rect.y, rect.right(), rect.bottom());
        let along_x = x >= left - PAINT_REACH && x <= right + PAINT_REACH;
        let along_y = y >= top - PAINT_REACH && y <= bottom + PAINT_REACH;
        let sides = [
            (Side::Top, (y - top).abs(), along_x),
            (Side::Bottom, (y - bottom).abs(), along_x),
            (Side::Left, (x - left).abs(), along_y),
            (Side::Right, (x - right).abs(), along_y),
        ];
        let depth = table.0.len();
        for (side, d, along) in sides {
            let better = best.as_ref().is_none_or(|(bd, bdepth, _)| d < *bd - 0.01 || (d <= *bd + 0.01 && depth > *bdepth));
            if along && d <= PAINT_REACH && better {
                best = Some((d, depth, Edge { story: *story, table: table.clone(), row: *row, cell: *cell, side, rect: *rect }));
            }
        }
    }
    best.map(|(_, _, e)| e)
}

/// The border a Border Painter or Sampler click at (`x`, `y`) would take, end to end in page
/// points, for the app's highlight.
pub fn paint_target(l: &DocLayout, page: usize, x: f32, y: f32) -> Option<((f32, f32), (f32, f32))> {
    let e = edge_at(l, page, x, y)?;
    let r = e.rect;
    Some(match e.side {
        Side::Top => ((r.x, r.y), (r.right(), r.y)),
        Side::Bottom => ((r.x, r.bottom()), (r.right(), r.bottom())),
        Side::Left => ((r.x, r.y), (r.x, r.bottom())),
        Side::Right => ((r.right(), r.y), (r.right(), r.bottom())),
    })
}

/// The logical side of a drawn one: a right-to-left table draws its start (left) on the right.
fn logical(t: &Table, side: Side) -> Side {
    match (t.props.bidi_visual, side) {
        (true, Side::Left) => Side::Right,
        (true, Side::Right) => Side::Left,
        (_, side) => side,
    }
}

fn side_of(b: &mut Borders, side: Side) -> &mut Option<Border> {
    match side {
        Side::Top => &mut b.top,
        Side::Bottom => &mut b.bottom,
        Side::Left => &mut b.left,
        Side::Right => &mut b.right,
    }
}

/// Sets one side of cell (`r`, `c`)'s own borders, when the cell is there.
fn set_side(t: &mut Table, r: usize, c: usize, side: Side, b: Border) {
    let Some(cell) = t.rows.get_mut(r).and_then(|row| row.cells.get_mut(c)) else { return };
    let mut own = cell.props.borders.unwrap_or_default();
    *side_of(&mut own, side) = Some(b);
    cell.props.borders = Some(own);
}

/// Whether cell (`r`, `c`) continues a vertical merge from the row above.
fn continues(t: &Table, r: usize, c: usize) -> bool {
    t.rows.get(r).and_then(|row| row.cells.get(c)).is_some_and(|x| x.props.vmerge == VMerge::Continue)
}

/// Whether the cell of row `r` at grid column `g` continues a merge from above.
fn continues_at(t: &Table, r: usize, g: usize) -> bool {
    t.cell_at_grid(r, g).is_some_and(|c| continues(t, r, c))
}

/// The grid columns cell (`r`, `c`) covers.
fn grid_span(t: &Table, r: usize, c: usize) -> (usize, usize) {
    let g = t.grid_col(r, c);
    let span = t.rows.get(r).and_then(|row| row.cells.get(c)).map_or(1, |x| x.span().max(1));
    (g, g.saturating_add(span))
}

/// The last row of the vertical merge holding row `r` in grid column `g`.
fn merge_end(t: &Table, r: usize, g: usize) -> usize {
    let mut last = r;
    while last + 1 < t.rows.len() && continues_at(t, last + 1, g) {
        last += 1;
    }
    last
}

/// The first row of the vertical merge holding row `r` in grid column `g`.
fn merge_start(t: &Table, r: usize, g: usize) -> usize {
    let mut first = r;
    while first > 0 && continues_at(t, first, g) {
        first -= 1;
    }
    first
}

/// Widens grid columns `a..z` to whole cells of rows `rows` (skipping columns `skip` says a merge
/// runs through), until nothing grows. Bounded: the range only grows, up to the grid's width.
fn widen_columns(t: &Table, rows: &[usize], (mut a, mut z): (usize, usize), skip: impl Fn(&Table, usize) -> bool) -> (usize, usize) {
    for _ in 0..=t.cols() {
        let (mut na, mut nz) = (a, z);
        for g in a..z {
            if skip(t, g) {
                continue;
            }
            for &r in rows {
                if let Some(c) = t.cell_at_grid(r, g) {
                    let (s0, s1) = grid_span(t, r, c);
                    na = na.min(s0);
                    nz = nz.max(s1);
                }
            }
        }
        if (na, nz) == (a, z) {
            break;
        }
        (a, z) = (na, nz);
    }
    (a, z)
}

/// Paints the horizontal line below row `upper` (above row 0 when `None`) over grid columns
/// `g0..g1`, widened to whole cells on both sides: the cells above take the pen as their bottom
/// (a vertical merge's from its last row) and those below as their top. Where a merge runs
/// through the line there is no line to paint.
fn paint_horizontal(t: &mut Table, upper: Option<usize>, (g0, g1): (usize, usize), b: Border) {
    let lower = upper.map_or(0, |u| u.saturating_add(1));
    let lower = (lower < t.rows.len()).then_some(lower);
    let crosses = |t: &Table, g: usize| lower.is_some_and(|l| continues_at(t, l, g));
    let rows: Vec<usize> = [upper, lower].into_iter().flatten().collect();
    let (a, z) = widen_columns(t, &rows, (g0, g1.max(g0.saturating_add(1))), crosses);
    for g in a..z {
        if crosses(t, g) {
            continue;
        }
        if let Some(u) = upper
            && let Some(c) = t.cell_at_grid(u, g)
        {
            set_side(t, u, c, Side::Bottom, b);
        }
        if let Some(l) = lower
            && let Some(c) = t.cell_at_grid(l, g)
        {
            set_side(t, l, c, Side::Top, b);
        }
    }
}

/// Widens rows `a..=z` to whole vertical merges on both sides of grid line `gb`.
fn widen_rows(t: &Table, gb: usize, (mut a, mut z): (usize, usize)) -> (usize, usize) {
    for _ in 0..=t.rows.len() {
        let (mut na, mut nz) = (a, z);
        for r in a..=z {
            for g in [gb.checked_sub(1), Some(gb)].into_iter().flatten() {
                if t.cell_at_grid(r, g).is_some() {
                    na = na.min(merge_start(t, r, g));
                    nz = nz.max(merge_end(t, r, g));
                }
            }
        }
        if (na, nz) == (a, z) {
            break;
        }
        (a, z) = (na, nz);
    }
    (a, z)
}

/// Paints the vertical line at grid line `gb` over rows `r0..=r1`, widened to whole vertical
/// merges: the cell left of it takes the pen as its right side and the one right of it as its
/// left, row by row, as the layout draws sides.
fn paint_vertical(t: &mut Table, gb: usize, rows: (usize, usize), b: Border) {
    let (a, z) = widen_rows(t, gb, rows);
    for r in a..=z {
        let left = gb.checked_sub(1).and_then(|g| t.cell_at_grid(r, g));
        let right = t.cell_at_grid(r, gb);
        // One cell spanning over the line: there's no line in this row.
        if left.is_some() && left == right {
            continue;
        }
        if let Some(c) = left {
            set_side(t, r, c, Side::Right, b);
        }
        if let Some(c) = right {
            set_side(t, r, c, Side::Left, b);
        }
    }
}

/// Paints the logical `side` of cell (`row`, `cell`) as the layout draws it.
fn paint_edge(t: &mut Table, row: usize, cell: usize, side: Side, b: Border) {
    let (g0, g1) = grid_span(t, row, cell);
    let last = merge_end(t, row, g0);
    match side {
        Side::Top => paint_horizontal(t, row.checked_sub(1), (g0, g1), b),
        Side::Bottom => paint_horizontal(t, Some(last), (g0, g1), b),
        Side::Left => paint_vertical(t, g0, (row, last), b),
        Side::Right => paint_vertical(t, g1, (row, last), b),
    }
}

fn page_param(s: &mut Session, v: &Value) -> Result<(std::sync::Arc<DocLayout>, usize, f32, f32), CmdError> {
    let page =
        p::u64(v, "page").map(|n| usize::try_from(n).unwrap_or(usize::MAX)).ok_or_else(|| CmdError::Params("`page` (number) is required".into()))?;
    let (x, y) = (p::req_f32(v, "x")?, p::req_f32(v, "y")?);
    let l = s.layout();
    if l.pages.get(page).is_none() {
        return Err(CmdError::Params(format!("no page {page}")));
    }
    Ok((l, page, x, y))
}

fn no_border() -> CmdError {
    CmdError::Failed("no table border there".into())
}

fn paint_at(s: &mut Session, v: &Value, pen: Border) -> CmdResult {
    let (l, page, x, y) = page_param(s, v)?;
    let e = edge_at(&l, page, x, y).ok_or_else(no_border)?;
    let t = s.doc.table_mut(e.story, &e.table)?;
    let side = logical(t, e.side);
    paint_edge(t, e.row, e.cell, side, pen);
    let paths: Vec<Path> = s.doc.para_paths(e.story).into_iter().filter(|p| p.0.len() > e.table.0.len() && p.0.starts_with(&e.table.0)).collect();
    for path in paths {
        s.doc.para_mut(e.story, &path)?.touch();
    }
    sel_result(s)
}

/// The border drawn on the logical `side` of cell (`row`, `cell`): the cell's own, else the
/// neighbour's that shares it, else the row's exceptions, the table's and its style's whole-table
/// borders (outer or inside). Conditional table-style parts aren't consulted.
fn drawn_border(s: &Session, t: &Table, row: usize, cell: usize, side: Side) -> Option<Border> {
    let (g0, g1) = grid_span(t, row, cell);
    let last = merge_end(t, row, g0);
    let own_row = if side == Side::Bottom { last } else { row };
    let own_cell = t.cell_at_grid(own_row, g0).unwrap_or(cell);
    let own = |r: usize, c: usize, sd: Side| {
        t.rows.get(r).and_then(|x| x.cells.get(c)).and_then(|x| x.props.borders).and_then(|mut b| *side_of(&mut b, sd))
    };
    let neighbour = match side {
        Side::Top => row.checked_sub(1).and_then(|r| t.cell_at_grid(r, g0).map(|c| (r, c, Side::Bottom))),
        Side::Bottom => t.cell_at_grid(last + 1, g0).map(|c| (last + 1, c, Side::Top)),
        Side::Left => g0.checked_sub(1).and_then(|g| t.cell_at_grid(row, g)).map(|c| (row, c, Side::Right)),
        Side::Right => t.cell_at_grid(row, g1).map(|c| (row, c, Side::Left)),
    };
    let outer = neighbour.is_none();
    let pick = |b: Borders| {
        let mut b = b;
        match (side, outer) {
            (_, true) => *side_of(&mut b, side),
            (Side::Top | Side::Bottom, false) => b.between,
            (Side::Left | Side::Right, false) => b.inside_v,
        }
    };
    let row_ex = t.rows.get(own_row).and_then(|r| r.props.exceptions.as_ref()).and_then(|e| e.borders);
    let styled = t.props.style.as_deref().and_then(|id| s.doc.styles.table_style(id)).and_then(|st| st.parts.borders);
    own(own_row, own_cell, side)
        .or_else(|| neighbour.and_then(|(r, c, sd)| own(r, c, sd)))
        .or_else(|| row_ex.and_then(pick))
        .or_else(|| t.props.borders.and_then(pick))
        .or_else(|| styled.and_then(pick))
}

fn border_at(s: &mut Session, v: &Value) -> CmdResult {
    let (l, page, x, y) = page_param(s, v)?;
    let e = edge_at(&l, page, x, y).ok_or_else(no_border)?;
    let t = s.doc.table(e.story, &e.table).ok_or_else(no_border)?;
    let side = logical(t, e.side);
    let b = drawn_border(s, t, e.row, e.cell, side).filter(Border::is_visible).ok_or_else(no_border)?;
    Ok(json!({"style": b.style.ooxml(), "width": b.width, "color": b.color.map(Rgb::hex)}))
}

#[cfg(test)]
#[path = "tests_border_painter_merged.rs"]
mod tests;
