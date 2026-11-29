use super::cells::{cell, cell_lang, cell_text, selected_cells, with_table};
use super::layout::autofit;
use super::{
    Block, CmdError, CmdResult, InlineObject, Paragraph, Path, Pos, Selection, Session, StoryRef, Table, Value, json, p, para_block, sel_result,
};
use crate::cmd::sort_keys::{CellKey, SortType, cell_key, compare};

/// Sort the table's rows by up to three keys (`keys`), or by one column (`column`). Numbers are
/// read in each cell's language (`1,5` is one and a half in Polish); text sorts in the column's
/// language. Rows equal on every key keep their order; the header row stays on top.
pub(super) fn sort_table(s: &mut Session, v: &Value) -> CmdResult {
    let header = p::bool(v, "header");
    let (tp, _, _) = cell(s)?;
    let t = s.doc.table(s.sel.focus.story, &tp).ok_or_else(|| CmdError::Failed("no table".into()))?;
    let specs: Vec<(usize, SortType, bool)> = match v.get("keys") {
        Some(keys) => {
            let keys = keys.as_array().ok_or_else(|| CmdError::Params("`keys` must be a list".into()))?;
            if keys.is_empty() || keys.len() > 3 {
                return Err(CmdError::Params("`keys` takes one to three keys".into()));
            }
            let cols = t.rows.first().map_or(0, |r| r.cells.len());
            keys.iter()
                .map(|k| {
                    let col = p::u64(k, "column").ok_or_else(|| CmdError::Params("each key needs a `column`".into()))?;
                    let col =
                        usize::try_from(col).ok().filter(|&c| c < cols).ok_or_else(|| CmdError::Params(format!("no column {col} in the table")))?;
                    let ty = match p::str(k, "type") {
                        None => SortType::Auto,
                        Some("text") => SortType::Text,
                        Some("number") => SortType::Number,
                        Some("date") => SortType::Date,
                        Some(x) => return Err(CmdError::Params(format!("unknown type `{x}` (text, number or date)"))),
                    };
                    Ok((col, ty, p::bool(k, "descending").unwrap_or(false)))
                })
                .collect::<Result<_, CmdError>>()?
        }
        None => {
            let column = match v.get("column") {
                None => 0,
                Some(value) => value.as_u64().ok_or_else(|| CmdError::Params("`column` must be a non-negative JSON integer".into()))?,
            };
            let col = usize::try_from(column)
                .ok()
                .filter(|&col| t.rows.iter().any(|row| col < row.cells.len()))
                .ok_or_else(|| CmdError::Params("`column` is outside the table".into()))?;
            vec![(col, SortType::Auto, p::bool(v, "descending").unwrap_or(false))]
        }
    };
    let skip = usize::from(header.unwrap_or(t.rows.first().is_some_and(|r| r.props.header))).min(t.rows.len());
    // Each body row's values, one per key: a total order, so sorting never sees inconsistent
    // comparisons.
    let mut keys: Vec<Vec<CellKey>> = vec![Vec::with_capacity(specs.len()); t.rows.len().saturating_sub(skip)];
    for &(col, ty, _) in &specs {
        let column = || t.rows.iter().skip(skip).map(|r| r.cells.get(col));
        let lang = column().flatten().find_map(|c| cell_lang(&s.doc, c)).or_else(|| crate::cmd::default_lang(s));
        for (row, c) in keys.iter_mut().zip(column()) {
            let text = c.map(cell_text).unwrap_or_default();
            let num_lang = c.and_then(|c| cell_lang(&s.doc, c)).or_else(|| lang.clone());
            row.push(cell_key(&text, ty, lang.as_deref(), num_lang.as_deref()));
        }
    }
    let order: Vec<bool> = specs.iter().map(|&(_, _, desc)| desc).collect();
    with_table(s, move |t| {
        if skip > t.rows.len() {
            return;
        }
        let body = t.rows.split_off(skip);
        let mut rows: Vec<_> = keys.iter().cloned().zip(body).collect();
        rows.sort_by(|(a, _), (b, _)| compare(a, b, &order));
        t.rows.extend(rows.into_iter().map(|(_, r)| r));
    })
}

/// Table Layout › Data › Convert to Text: the selected rows, or the whole table with the caret
/// in one cell, become paragraphs. Each row is one paragraph with its cells set apart by the
/// separator (a tab, a comma or another character); with `paragraph` each cell paragraph
/// stays a separate paragraph. The text keeps its formatting and objects; nested tables become
/// text too unless `nested` is false. Rows above and below the selection stay tables.
pub(super) fn to_text(s: &mut Session, v: &Value) -> CmdResult {
    let (tp, _, _) = cell(s)?;
    let sep = match p::str(v, "separator") {
        None | Some("tab") => Some("\t".to_owned()),
        Some("comma") => Some(", ".to_owned()),
        Some("paragraph") => None,
        Some("other") => match p::str(v, "char").and_then(|c| c.chars().next()) {
            // U+FFFC marks an object in the text, so it cannot set the cells apart.
            Some(c) if c != '\n' && c != '\r' && c != wordcraft_doc::para::OBJ => Some(c.to_string()),
            _ => {
                return Err(CmdError::Params(
                    "`char` with `other` must start with a character other than CR, LF or U+FFFC (the object marker); only the first character is used".into(),
                ));
            }
        },
        Some(x) => return Err(CmdError::Params(format!("unknown separator `{x}`"))),
    };
    let nested = p::bool(v, "nested").unwrap_or(true);
    let story = s.sel.focus.story;
    let mut t = s.doc.table(story, &tp).cloned().ok_or_else(|| CmdError::Failed("no table".into()))?;
    // Several cells selected: their rows. A caret (or a selection inside one cell): every row.
    let cells = selected_cells(s);
    let (r0, r1) = match (cells.iter().map(|x| x.0).min(), cells.iter().map(|x| x.0).max()) {
        (Some(a), Some(b)) if cells.len() > 1 || s.cell_range().is_some() => (a, b.min(t.rows.len().saturating_sub(1))),
        _ => (0, t.rows.len().saturating_sub(1)),
    };
    // `split_off` ends the vertical merges and row content controls that a cut crosses, and opens
    // them again (without their ids) below it.
    let mut tail = t.split_off(r1 + 1);
    let rows = t.split_off(r0).rows;
    t.controls.close = std::mem::take(&mut tail.controls.close);
    let mut blocks = Vec::new();
    if !t.rows.is_empty() {
        let mut head = Table {
            props: t.props.clone(),
            grid: t.grid.clone(),
            rows: std::mem::take(&mut t.rows),
            controls: Default::default(),
            grid_change: t.grid_change.clone(),
        };
        head.controls.open = std::mem::take(&mut t.controls.open);
        blocks.push(Block::Table(head));
    }
    let text_from = blocks.len();
    for row in rows {
        row_to_text(row, sep.as_deref(), nested, 1, &mut blocks)?;
    }
    // Rows without cells (only from a damaged file) still leave a paragraph in their place.
    if blocks.len() == text_from {
        blocks.push(Block::Para(Paragraph::new()));
    }
    // The caret goes to the first converted paragraph (into a nested table when there is none).
    let caret = match blocks.iter().enumerate().skip(text_from).find(|(_, b)| matches!(b, Block::Para(_))) {
        Some((k, _)) => tp.with_last(tp.last() + k),
        None => Path(tp.with_last(tp.last() + text_from).0.into_iter().chain([0, 0, 0]).collect()),
    };
    if !tail.rows.is_empty() {
        tail.controls.close = std::mem::take(&mut t.controls.close);
        // A floating table keeps its position in the part above; the part below goes in the text
        // flow.
        if text_from > 0 {
            tail.props.float = None;
        }
        blocks.push(Block::Table(tail));
    }
    carry_table_controls(&mut blocks, text_from, &mut t.controls)?;
    s.doc.remove_block(story, &tp)?;
    for (k, b) in blocks.into_iter().enumerate() {
        s.doc.insert_block(story, &tp.with_last(tp.last() + k), b)?;
    }
    s.sel = Selection::caret(s.doc.clamp(&Pos { story, path: caret, off: 0 }));
    sel_result(s)
}

/// Move a converted table's enclosing controls to the ends of its replacement blocks.
fn carry_table_controls(blocks: &mut [Block], text_from: usize, controls: &mut wordcraft_doc::control::ControlWrap) -> Result<(), CmdError> {
    // A content control around the table keeps both ends: on the text where no table part is
    // left to carry them.
    let (open, close) = (std::mem::take(&mut controls.open), std::mem::take(&mut controls.close));
    match blocks.get_mut(text_from) {
        Some(Block::Para(p)) => {
            for (k, mut control) in open.into_iter().enumerate() {
                control.block = true;
                let start = InlineObject::ControlStart { control: Box::new(control) };
                p.insert_object(k * wordcraft_doc::para::OBJ.len_utf8(), start, &Default::default())?;
            }
        }
        Some(Block::SubDocument(_)) => {}
        Some(Block::Table(x)) => {
            let inner = std::mem::replace(&mut x.controls.open, open);
            x.controls.open.extend(inner);
        }
        None => {}
    }
    match blocks.last_mut() {
        Some(Block::Para(p)) => {
            // The count is read from the file; at most 1,024 ends go onto the text.
            for _ in 0..close.min(1024) {
                let end = p.len();
                p.insert_object(end, InlineObject::ControlEnd, &Default::default())?;
            }
        }
        Some(Block::Table(x)) => x.controls.close = x.controls.close.saturating_add(close),
        Some(Block::SubDocument(_)) => {}
        None => {}
    }
    Ok(())
}

/// One row of Convert to Text as blocks: a paragraph per row (and per further paragraph in a
/// cell) with the cells set apart by `sep`, or each cell's blocks as they are without one.
fn row_to_text(row: wordcraft_doc::Row, sep: Option<&str>, nested: bool, depth: usize, out: &mut Vec<Block>) -> Result<(), CmdError> {
    let Some(sep_text) = sep else {
        for cell in row.cells {
            for b in converted_cell_blocks(cell.blocks, sep, nested, depth)? {
                out.push(match b {
                    Block::Para(mut para) => {
                        para.section = None;
                        para.touch();
                        Block::Para(para)
                    }
                    other => other,
                });
            }
        }
        return Ok(());
    };
    let mut line: Option<Paragraph> = None;
    for (ci, cell) in row.cells.into_iter().enumerate() {
        if ci > 0 {
            // The separator takes no formatting from the text before it.
            line.get_or_insert_with(Paragraph::new).append(Paragraph::with_text(sep_text, Default::default()));
        }
        let mut first = true;
        for b in converted_cell_blocks(cell.blocks, sep, nested, depth)? {
            match b {
                Block::Para(mut para) => {
                    para.section = None;
                    match line.as_mut() {
                        Some(p) if first => p.append(para),
                        _ => {
                            if let Some(done) = line.take() {
                                out.push(Block::Para(done));
                            }
                            para.touch();
                            line = Some(para);
                        }
                    }
                }
                other => {
                    // A nested table stays a table between the row's paragraphs.
                    if let Some(done) = line.take() {
                        out.push(Block::Para(done));
                    }
                    out.push(other);
                }
            }
            first = false;
        }
    }
    if let Some(done) = line {
        out.push(Block::Para(done));
    }
    Ok(())
}

/// Expand tables before joining cell paragraphs, so the first nested row can continue a line.
fn converted_cell_blocks(blocks: Vec<std::sync::Arc<Block>>, sep: Option<&str>, nested: bool, depth: usize) -> Result<Vec<Block>, CmdError> {
    let mut out = Vec::new();
    for block in blocks {
        match std::sync::Arc::unwrap_or_clone(block) {
            Block::Table(mut table) if nested && depth < wordcraft_doc::table::MAX_TABLE_DEPTH => {
                let from = out.len();
                for row in std::mem::take(&mut table.rows) {
                    row_to_text(row, sep, nested, depth + 1, &mut out)?;
                }
                if out.len() == from {
                    out.push(Block::Para(Paragraph::new()));
                }
                carry_table_controls(&mut out, from, &mut table.controls)?;
            }
            other => out.push(other),
        }
    }
    Ok(out)
}

/// Table Layout › Data › Formula: inserts a formula field at the caret, evaluated now and again
/// by Update Field. What a formula can use is described in [`super::table_formula`]. A formula
/// that doesn't evaluate (an unknown function, a syntax error) is an error and inserts nothing.
pub(super) fn formula(s: &mut Session, v: &Value) -> CmdResult {
    let (tp, r, c) = cell(s)?;
    let raw = p::str(v, "formula").unwrap_or("=SUM(ABOVE)");
    let t = s.doc.table(s.sel.focus.story, &tp).ok_or_else(|| CmdError::Failed("no table".into()))?;
    let default_lang = crate::cmd::default_lang(s);
    let instr = auto_formula_instr(t, r, c, raw, default_lang.as_deref());
    let text = crate::cmd::table_formula::evaluate_field_with(t, Some(&s.doc), default_lang.as_deref(), r, c, &instr)?;
    let props = s.typing_props();
    let at = s.sel.focus.clone();
    let end = s.doc.insert_object(
        &at,
        wordcraft_doc::InlineObject::Field {
            instr: instr.clone(),
            result: text.clone(),
            locked: false,
            dirty: false,
            code: false,
            form: String::new(),
            code_paras: None,
        },
        &props,
    )?;
    s.sel = Selection::caret(end);
    Ok(json!({"result": text, "formula": instr}))
}

/// A formula as a field stores it: upper case, with one leading `=`. The `\#` numeric picture and
/// the `\*` switches are kept as typed.
pub(crate) fn formula_instr(raw: &str) -> String {
    let body = raw.trim();
    let body = body.strip_prefix('=').unwrap_or(body);
    match crate::cmd::table_formula::split_switch(body) {
        (formula, Some(switch)) => format!("={} {switch}", formula.trim().to_ascii_uppercase()),
        (formula, None) => format!("={}", formula.trim().to_ascii_uppercase()),
    }
}

/// A bare function name (`=SUM`, no parentheses) takes its direction from the cell: ABOVE when a
/// cell above holds a number, else LEFT.
fn auto_formula_instr(t: &Table, r: usize, c: usize, raw: &str, lang: Option<&str>) -> String {
    let instr = formula_instr(raw);
    let body = instr.strip_prefix('=').unwrap_or(&instr);
    if !body.contains('(') && matches!(body, "SUM" | "AVERAGE" | "COUNT" | "MAX" | "MIN" | "PRODUCT") {
        let g = t.grid_col(r, c);
        let has_above = (0..r).rev().any(|row| {
            t.cell_at_grid(row, g)
                .and_then(|ci| t.rows.get(row)?.cells.get(ci))
                .and_then(|cl| crate::cmd::table_formula::cell_number_in(cl, lang))
                .is_some()
        });
        let dir = if has_above { "ABOVE" } else { "LEFT" };
        format!("={body}({dir})")
    } else {
        instr
    }
}

/// The paragraphs Convert Text to Table would convert: the selected ones, as text. Refused
/// rather than dropping content when a table lies between them.
pub fn text_table_lines(s: &Session) -> Result<Vec<String>, CmdError> {
    let (a, b) = s.sel.ordered();
    if a.path.parent() != b.path.parent() || a.story != b.story {
        return Err(CmdError::Failed("select paragraphs to convert".into()));
    }
    let end = b.path.last() - usize::from(a.path.last() < b.path.last() && b.off == 0);
    // Section breaks cannot live in table cells. Refuse before conversion would discard their page setup.
    if (a.path.last()..=end).any(|i| s.doc.para(a.story, &a.path.with_last(i)).is_some_and(|p| p.section.is_some())) {
        return Err(CmdError::Failed("select paragraphs without section breaks to convert".into()));
    }
    let lines: Vec<String> = (a.path.last()..=end).filter_map(|i| s.doc.para(a.story, &a.path.with_last(i)).map(|p| p.plain_text())).collect();
    // Refuse rather than drop content: a table between the paragraphs would be removed with them.
    if lines.len() != end - a.path.last() + 1 {
        return Err(CmdError::Failed("select only paragraphs to convert".into()));
    }
    Ok(lines)
}

/// The cells Convert Text to Table makes of `lines`, row by row, and the column count. `sep`
/// `None` separates at paragraphs: each paragraph is a cell, `columns` (default 1) to a row.
/// Otherwise each paragraph starts a row; `columns` defaults to the most fields in one, and a
/// paragraph with more fields than that carries on over the next rows.
pub fn text_table_cells(lines: &[String], sep: Option<char>, columns: Option<usize>) -> (Vec<Vec<&str>>, usize) {
    let Some(sep) = sep else {
        let cols = columns.unwrap_or(1).clamp(1, wordcraft_doc::table::MAX_COLS);
        return (lines.chunks(cols).map(|ch| ch.iter().map(String::as_str).collect()).collect(), cols);
    };
    let cols = columns.unwrap_or_else(|| lines.iter().map(|l| l.split(sep).count()).max().unwrap_or(1)).max(1);
    let mut rows = Vec::new();
    for l in lines {
        let fields: Vec<&str> = l.split(sep).collect();
        rows.extend(fields.chunks(cols.min(wordcraft_doc::table::MAX_COLS)).map(<[&str]>::to_vec));
    }
    (rows, cols)
}

/// The cells Convert Text to Table makes of `paras`, row by row, and the column count, as
/// [`text_table_cells`] makes them of their text. Each cell is its field of the source paragraph
/// cut out of it with white space preserved, except for one ordinary space directly after a
/// comma separator. Its formatting, objects (pictures, fields, notes…) and tracked changes go
/// with it.
fn text_table_paras(paras: Vec<Paragraph>, sep: Option<char>, columns: Option<usize>) -> Result<(Vec<Vec<Paragraph>>, usize), CmdError> {
    use wordcraft_doc::para::OBJ;
    use wordcraft_doc::table::MAX_COLS;
    // Each paragraph's fields as byte ranges; an object is never a separator.
    let fields: Vec<Vec<std::ops::Range<usize>>> = paras
        .iter()
        .map(|p| {
            let mut out = Vec::new();
            let mut from = 0;
            if let Some(sep) = sep.filter(|c| *c != OBJ) {
                for (i, c) in p.text.char_indices().filter(|(_, c)| *c == sep) {
                    out.push(from..i);
                    from = i + c.len_utf8();
                }
            }
            out.push(from..p.text.len());
            out
        })
        .collect();
    let cols = match sep {
        None => columns.unwrap_or(1).clamp(1, MAX_COLS),
        Some(_) => columns.unwrap_or_else(|| fields.iter().map(Vec::len).max().unwrap_or(1)).max(1),
    };
    let per_row = cols.min(MAX_COLS);
    let mut rows: Vec<Vec<Paragraph>> = Vec::new();
    let mut row: Vec<Paragraph> = Vec::new();
    for (mut work, ranges) in paras.into_iter().zip(fields) {
        // The section break stays out of the cells.
        work.section = None;
        let mut pieces = Vec::with_capacity(ranges.len());
        // Last field first, so the earlier offsets stay valid.
        for r in ranges.into_iter().rev() {
            let field = work.text.get(r.clone()).unwrap_or("");
            // Word includes one U+0020 after a comma in the separator, never other white space.
            let start = r.start + usize::from(sep == Some(',') && r.start > 0 && field.starts_with(' '));
            let mut piece = work.split_off(start)?;
            piece.split_off(r.end - start)?;
            pieces.push(piece);
        }
        pieces.reverse();
        for piece in pieces {
            row.push(piece);
            if row.len() == per_row {
                rows.push(std::mem::take(&mut row));
            }
        }
        // With a separator, each paragraph starts a row.
        if sep.is_some() && !row.is_empty() {
            rows.push(std::mem::take(&mut row));
        }
    }
    if !row.is_empty() {
        rows.push(row);
    }
    Ok((rows, cols))
}

/// Word's largest Initial column width, 22 in, in points.
const MAX_INITIAL_WIDTH: f64 = 22.0 * 72.0;

pub(super) fn from_text(s: &mut Session, v: &Value) -> CmdResult {
    let sep = match p::str(v, "separator") {
        None | Some("tab") => Some('\t'),
        Some("comma") => Some(','),
        Some("paragraph") => None,
        Some("other") => match p::str(v, "char").and_then(|c| c.chars().next()) {
            Some(c) if c != '\n' && c != '\r' => Some(c),
            _ => {
                return Err(CmdError::Params(
                    "`char` with `other` must start with a character other than CR or LF; only the first character is used".into(),
                ));
            }
        },
        Some(x) => return Err(CmdError::Params(format!("unknown separator `{x}`"))),
    };
    let fit = match p::str(v, "autofit") {
        None | Some("initial") => None,
        Some(m @ ("fixed" | "contents" | "window")) => Some(m),
        Some(x) => return Err(CmdError::Params(format!("unknown AutoFit behavior `{x}`"))),
    };
    // Initial column width: 0 (or none) is Auto, the text width shared out; Word takes 0 to 22 in.
    let col_width = match v.get("width") {
        // Only the Initial column width uses it; AutoFit sizes the columns itself.
        _ if matches!(fit, Some("contents" | "window")) => 0.0,
        None | Some(Value::Null) => 0.0,
        Some(w) => match w.as_f64() {
            Some(w) if (0.0..=MAX_INITIAL_WIDTH).contains(&w) => w as f32,
            _ => return Err(CmdError::Params("`width` must be between 0 and 1584 pt (22 in)".into())),
        },
    };
    let columns = p::u64(v, "columns").map(|n| n.clamp(1, wordcraft_doc::table::MAX_COLS as u64) as usize);
    let (a, b) = s.sel.ordered();
    // Checks the selection: only paragraphs, a table between them is refused.
    text_table_lines(s)?;
    let end = b.path.last() - usize::from(a.path.last() < b.path.last() && b.off == 0);
    let paras: Vec<Paragraph> = (a.path.last()..=end).filter_map(|i| s.doc.para(a.story, &a.path.with_last(i)).cloned()).collect();
    let (cells, cols) = text_table_paras(paras, sep, columns)?;
    // Control markers cannot pair across cell stories. Check the proposed cells before
    // replacing the source paragraphs, or balancing the new table would remove the form.
    let controls_fit = cells.iter().flatten().all(|para| {
        para.objects
            .iter()
            .try_fold(0usize, |depth, object| match object {
                InlineObject::ControlStart { .. } => depth.checked_add(1),
                InlineObject::ControlEnd => depth.checked_sub(1),
                _ => Some(depth),
            })
            .is_some_and(|depth| depth == 0)
    });
    if !controls_fit {
        return Err(CmdError::Failed("select text without content-control boundaries across table cells to convert".into()));
    }
    // A table has at most 63 columns; a longer row would lose its last fields.
    if cols > wordcraft_doc::table::MAX_COLS {
        return Err(CmdError::Failed("a table can have at most 63 columns".into()));
    }
    if cells.len() > wordcraft_doc::table::MAX_ROWS {
        return Err(CmdError::Failed(format!("a table can have at most {} rows", wordcraft_doc::table::MAX_ROWS)));
    }
    let width = crate::cmd::page::laid_out_sect(s).text_width();
    let mut t = Table::new(cells.len().max(1), cols, width);
    if col_width > 0.0 {
        // Every column gets that preferred width, even past the margins (layout fits the table
        // to the text width, as Word draws it); the table itself has no preferred width.
        t.grid.iter_mut().for_each(|w| *w = col_width);
        t.rows.iter_mut().flat_map(|row| row.cells.iter_mut()).for_each(|c| c.props.width = Some(col_width));
    }
    for (r, l) in cells.into_iter().enumerate() {
        for (c, para) in l.into_iter().enumerate() {
            if let Some(cl) = t.rows.get_mut(r).and_then(|row| row.cells.get_mut(c)) {
                cl.blocks = vec![para_block(para)];
            }
        }
    }
    for i in (a.path.last()..=end).rev() {
        s.doc.remove_block(a.story, &a.path.with_last(i))?;
    }
    s.doc.insert_block(a.story, &a.path, Block::Table(t))?;
    let mut first = a.path.0.clone();
    first.extend([0, 0, 0]);
    s.sel = Selection::caret(Pos { story: a.story, path: Path(first), off: 0 });
    match fit {
        Some(mode) => autofit(s, &json!({ "mode": mode })),
        None => sel_result(s),
    }
}

pub(super) fn quick_table(s: &mut Session, v: &Value) -> CmdResult {
    if let Some(name) = p::str(v, "entry") {
        // A Tables gallery entry, inserted with its own behaviour like any building block.
        let e = crate::cmd::tools::gallery_entry(&s.doc, name, "tbls").ok_or_else(|| CmdError::Params(format!("no Quick Tables entry `{name}`")))?;
        let (frag, behavior) = crate::cmd::tools::entry_fragment(&s.doc, e);
        crate::cmd::tools::insert_with_behavior(s, &frag, &behavior)?;
        return sel_result(s);
    }
    let kind = p::str(v, "kind").unwrap_or("tabular");
    let (data, style) = quick_table_data(kind).ok_or_else(|| CmdError::Params(format!("unknown Quick Tables kind `{kind}`")))?;
    let cols = data.iter().map(Vec::len).max().unwrap_or(1);
    let width = crate::cmd::page::laid_out_sect(s).text_width();
    let mut t = Table::new(data.len(), cols, width);
    t.props.style = Some(style.into());
    if kind == "doubleTable" && cols == 5 {
        // A narrow empty column keeps the two lists apart.
        let gap = (width * 0.04).max(6.0);
        let w = ((width - gap) / 4.0).max(6.0);
        t.grid = vec![w, w, gap, w, w];
        for row in &mut t.rows {
            for (c, cl) in row.cells.iter_mut().enumerate() {
                cl.props.width = t.grid.get(c).copied();
            }
        }
    }
    for (r, row) in data.iter().enumerate() {
        let Some(tr) = t.rows.get_mut(r) else { continue };
        if row.len() == 1 && cols > 1 {
            // A subhead or title row: one cell across every column.
            tr.cells.truncate(1);
            if let Some(cl) = tr.cells.first_mut() {
                cl.props.span = cols as u32;
                cl.props.width = Some(t.grid.iter().sum());
            }
        }
        for (c, txt) in row.iter().enumerate() {
            if let Some(cl) = tr.cells.get_mut(c) {
                cl.blocks = vec![para_block(Paragraph::with_text(txt, Default::default()))];
            }
        }
    }
    if let Some(r) = t.rows.first_mut() {
        r.props.header = true;
    }
    let story = s.sel.focus.story;
    let at = crate::cmd::delete_selection(s)?;
    let new = s.doc.split_paragraph(&at)?;
    s.doc.insert_block(story, &new.path, Block::Table(t))?;
    let mut first = new.path.0.clone();
    first.extend([0, 0, 0]);
    s.sel = Selection::caret(Pos { story, path: Path(first), off: 0 });
    let _ = StoryRef::Body;
    sel_result(s)
}

/// A month laid out a week per row: an optional title row, an optional weekday row, then `days`
/// day numbers starting `offset` cells into the first week, padded to whole weeks.
fn calendar_rows(title: Option<&str>, weekdays: Option<[&str; 7]>, offset: usize, days: usize) -> Vec<Vec<String>> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    rows.extend(title.map(|t| vec![t.to_string()]));
    rows.extend(weekdays.map(|w| w.iter().map(|d| d.to_string()).collect()));
    let mut cells: Vec<String> = std::iter::repeat_n(String::new(), offset).chain((1..=days).map(|d| d.to_string())).collect();
    cells.resize(cells.len().div_ceil(7) * 7, String::new());
    rows.extend(cells.chunks(7).map(<[String]>::to_vec));
    rows
}

/// Insert › Table › Quick Tables' built-in tables: each kind's rows (a one-cell row spans the
/// table) and its table style, or None for an unknown kind.
fn quick_table_data(kind: &str) -> Option<(Vec<Vec<String>>, &'static str)> {
    let own = |rows: &[&[&str]]| rows.iter().map(|r| r.iter().map(|c| c.to_string()).collect()).collect::<Vec<Vec<String>>>();
    let long = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    Some(match kind {
        "calendar" | "calendar1" => (calendar_rows(Some("January"), Some(long), 2, 31), "GridTable4AccentOrange"),
        "calendar2" => (calendar_rows(None, Some(["M", "T", "W", "T", "F", "S", "S"]), 4, 31), "GridTable1Light"),
        "calendar3" => (calendar_rows(Some("March"), Some(["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]), 3, 31), "PlainTable1"),
        "calendar4" => (calendar_rows(Some("April"), None, 1, 30), "GridTable4AccentPurple"),
        "doubleTable" => (
            own(&[
                &["Fruit", "Price", "", "Vegetable", "Price"],
                &["Apples", "2.10", "", "Carrots", "0.90"],
                &["Pears", "2.40", "", "Leeks", "1.30"],
                &["Plums", "3.00", "", "Onions", "0.80"],
                &["Cherries", "4.50", "", "Peppers", "1.60"],
            ]),
            "ListTable3AccentGreen",
        ),
        "matrix" => (
            own(&[&["", "Column A", "Column B", "Column C"], &["Row 1", "1", "2", "3"], &["Row 2", "4", "5", "6"], &["Row 3", "7", "8", "9"]]),
            "GridTable4AccentBlue",
        ),
        "tabular" => (
            own(&[
                &["Item", "Needed"],
                &["Books", "1"],
                &["Magazines", "3"],
                &["Notebooks", "1"],
                &["Paper pads", "1"],
                &["Pens", "3"],
                &["Pencils", "2"],
            ]),
            "GridTable4AccentBlue",
        ),
        "withSubheads1" => (
            own(&[
                &["Class", "Room", "Students"],
                &["Morning"],
                &["Drawing", "A1", "18"],
                &["Pottery", "B2", "12"],
                &["Afternoon"],
                &["Singing", "Hall", "30"],
                &["Chess", "C4", "16"],
                &["Weaving", "B1", "9"],
            ]),
            "ListTable3AccentBlue",
        ),
        "withSubheads2" => (
            own(&[
                &["Team", "Members", "Hours"],
                &["North office"],
                &["Design", "4", "120"],
                &["Support", "6", "210"],
                &["South office"],
                &["Sales", "5", "160"],
                &["Training", "3", "90"],
                &["Total", "18", "580"],
            ]),
            "GridTable4AccentGreen",
        ),
        _ => return None,
    })
}

#[cfg(test)]
mod to_text_tests {
    use super::*;
    use wordcraft_doc::control::ContentControl;

    #[test]
    fn nested_conversion_keeps_controls_and_drops_cell_sections() {
        for sep in [Some("\t"), Some(", "), None] {
            let mut nested = Table::new(2, 1, 100.0);
            nested.controls.open.push(ContentControl { id: Some(42), tag: "nested".into(), ..Default::default() });
            nested.controls.close = 1;
            for (row, text) in nested.rows.iter_mut().zip(["one", "two"]) {
                let mut para = Paragraph::with_text(text, Default::default());
                para.section = Some(Default::default());
                row.cells[0].blocks = vec![para_block(para)];
            }
            let mut outer = Table::new(1, 1, 100.0);
            outer.rows[0].cells[0].blocks = vec![std::sync::Arc::new(Block::Table(nested))];
            let mut out = Vec::new();
            row_to_text(outer.rows.remove(0), sep, true, 1, &mut out).unwrap();
            assert_eq!(out.len(), 2);
            let first = out[0].as_para().unwrap();
            let last = out[1].as_para().unwrap();
            assert!(first.section.is_none() && last.section.is_none());
            assert!(matches!(&first.objects[0], InlineObject::ControlStart { control } if control.id == Some(42)));
            assert!(matches!(last.objects.last(), Some(InlineObject::ControlEnd)));
            assert_eq!(first.plain_text(), "one");
            assert_eq!(last.plain_text(), "two");
        }
    }

    #[test]
    fn conversion_stops_at_the_model_depth_limit() {
        let mut table = Table::new(1, 1, 100.0);
        table.rows[0].cells[0].blocks = vec![std::sync::Arc::new(Block::Table(Table::new(1, 1, 100.0)))];
        let mut out = Vec::new();
        row_to_text(table.rows.remove(0), Some("\t"), true, wordcraft_doc::table::MAX_TABLE_DEPTH, &mut out).unwrap();
        assert!(matches!(out.as_slice(), [Block::Table(_)]));
    }
}
