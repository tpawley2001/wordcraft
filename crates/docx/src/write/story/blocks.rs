use super::grid::saved_grid;
use super::toc::{toa_spans, written_toc_span};
use super::{Block, Blocks, CellRevision, CharProps, MAX_DEPTH, PartRels, RowRevisions, Table, W, Writer, tblpr, tcpr, trpr, twips};
use wordcraft_doc::props::CellProps;
use wordcraft_doc::table::MAX_COLS;

impl Writer<'_> {
    fn write_trailing_para(&mut self, w: &mut W, depth: usize) {
        // A header with no paragraph of its own before: the watermark goes in this one.
        if depth == 0
            && let Some(run) = self.pending_watermark.take()
        {
            w.raw("<w:p>");
            w.raw(&run);
            w.raw("</w:p>");
        } else {
            w.raw("<w:p/>");
        }
    }

    /// Write a block list. `top` = body level (sections allowed).
    pub fn blocks(&mut self, w: &mut W, bl: &Blocks, rels: &mut PartRels, top: bool, depth: usize) {
        if depth > MAX_DEPTH {
            w.raw("<w:p/>");
            return;
        }
        if depth == 0 {
            w.begin_comment_story();
        }
        let plan = crate::write::sdt::plan(bl);
        let toc = if top { written_toc_span(bl) } else { None };
        let toas = if top { toa_spans(bl) } else { Vec::new() };
        // Whether the heading's TOC field was written and still needs its end.
        let mut toc_field_open = false;
        // Whether the last block written was a table (one that wrote a `w:tbl`).
        let mut ends_in_table = false;
        for (i, b) in bl.iter().enumerate() {
            for c in plan.opens.get(i).into_iter().flatten() {
                crate::write::sdt::open(w, c);
            }
            // Only the body's own blocks: a text box in a TOA heading writes blocks of its own,
            // which must not clear the heading's flags before its field is written.
            if top {
                self.toa_open_here = toas.iter().any(|(start, _)| *start == i);
                self.toa_end_here = toas.iter().any(|(_, end)| *end == i);
            }
            self.update_toc_before_block(i, toc, toc_field_open, w);
            match &**b {
                Block::Para(p) => {
                    self.inline_controls = plan.inline_in(i);
                    self.para(w, p, rels, top, depth);
                    self.write_flattened(w, rels, depth);
                    ends_in_table = false;
                }
                Block::Table(t) => ends_in_table = self.table(w, t, rels, depth),
                // A master document's subdocument: the anchor and its relationship, always together.
                // `w:subDoc` is paragraph content (§17.17.1.1), so it gets a paragraph of its own.
                Block::SubDocument(s) => {
                    let id = rels.add(crate::package::rt::SUB_DOCUMENT, &s.target, s.external);
                    w.open("w:p", &[]);
                    w.empty("w:subDoc", &[("r:id", &id)]);
                    w.close("w:p");
                    ends_in_table = false;
                }
            }
            self.update_toc_after_block(i, toc, &mut toc_field_open, w);
            for _ in 0..plan.closes.get(i).copied().unwrap_or(0) {
                crate::write::sdt::close(w);
            }
        }
        if depth == 0 {
            self.move_ranges(w, &[]);
        }
        // A header or footer may end in a table (ECMA-376 Part 1 §17.10.3–4: any block-level
        // content), and Word keeps it so: an extra empty paragraph would make it taller on reopen.
        // Other stories and table cells (§17.4.66) end in a paragraph; so does a header whose
        // watermark has no paragraph yet, or whose last table wrote nothing.
        let table_may_end = depth == 0 && self.hf_story && ends_in_table && self.pending_watermark.is_none();
        // A subdocument anchor is never last: the caret needs a paragraph after it.
        let anchor_last = bl.last().is_some_and(|b| matches!(**b, Block::SubDocument(_)));
        if anchor_last || (bl.last().is_none_or(|b| matches!(**b, Block::Table(_))) && !table_may_end) {
            self.write_trailing_para(w, depth);
        }
        if depth == 0 {
            w.end_comment_story();
        }
    }

    /// The moves (revision, destination?) in `props`.
    pub(super) fn moves_of(&self, props: &CharProps) -> Vec<(u32, bool)> {
        [(props.del, false), (props.ins, true)]
            .into_iter()
            .filter_map(|(r, to)| r.filter(|r| self.doc.move_name(Some(*r)).is_some()).map(|r| (r, to)))
            .collect()
    }

    /// Bring the open move ranges to `want` (ECMA-376 §17.13.5.22–27): end the ranges of moves
    /// that stop here, start those that begin. A range is written around each stretch of a
    /// move's text (and paragraph marks), with the move's name, author and date.
    pub(super) fn move_ranges(&mut self, w: &mut W, want: &[(u32, bool)]) {
        let mut k = 0;
        while k < self.open_moves.len() {
            match self.open_moves.get(k) {
                Some((rev, id, to)) if !want.contains(&(*rev, *to)) => {
                    w.empty(if *to { "w:moveToRangeEnd" } else { "w:moveFromRangeEnd" }, &[("w:id", id)]);
                    self.open_moves.remove(k);
                }
                _ => k += 1,
            }
        }
        for &(rev, to) in want {
            if self.open_moves.iter().any(|(r, _, t)| *r == rev && *t == to) {
                continue;
            }
            let name = self.doc.move_name(Some(rev)).unwrap_or("").to_string();
            let (id, author, date) = self.rev_attrs(rev);
            let tag = if to { "w:moveToRangeStart" } else { "w:moveFromRangeStart" };
            if date.is_empty() {
                w.empty(tag, &[("w:id", &id), ("w:name", &name), ("w:author", &author)]);
            } else {
                w.empty(tag, &[("w:id", &id), ("w:name", &name), ("w:author", &author), ("w:date", &date)]);
            }
            self.open_moves.push((rev, id, to));
        }
    }

    /// Write a table; false when it has no cells and nothing was written.
    fn table(&mut self, w: &mut W, t: &Table, rels: &mut PartRels, depth: usize) -> bool {
        if t.rows.iter().all(|r| r.cells.is_empty()) {
            return false;
        }
        let (grid, spans) = saved_grid(t);
        w.open("w:tbl", &[]);
        let chg = t.props.fmt_change.as_ref().map(|c| self.change_attrs(c.rev));
        tblpr(w, &t.props, chg.as_ref());
        w.open("w:tblGrid", &[]);
        for gw in &grid {
            w.empty("w:gridCol", &[("w:w", &twips(gw.max(0.0)))]);
        }
        // A tracked change of the column widths: the old grid, as stored (§17.13.5.33).
        if let Some(c) = t.grid_change.as_deref().filter(|c| !c.old.is_empty()) {
            self.next_rev_id += 1;
            w.open("w:tblGridChange", &[("w:id", &self.next_rev_id.to_string())]);
            w.open("w:tblGrid", &[]);
            for gw in c.old.iter().take(MAX_COLS) {
                w.empty("w:gridCol", &[("w:w", &twips(gw.max(0.0)))]);
            }
            w.close("w:tblGrid");
            w.close("w:tblGridChange");
        }
        w.close("w:tblGrid");
        // Controls around rows and cells (repeating sections): opens and closes balanced
        // whatever editing left, the ones still open closed at the end.
        let mut open_rows = 0u32;
        for (r, spans) in t.rows.iter().zip(&spans) {
            if r.cells.is_empty() {
                continue;
            }
            for c in &r.controls.open {
                crate::write::sdt::open(w, c);
                open_rows += 1;
            }
            w.open("w:tr", &[]);
            // In the file's order, so ids follow it: the exceptions' change, the row's own
            // insertion and deletion, then its formatting change.
            let known = |rev: Option<u32>| rev.filter(|&d| self.doc.revisions.get(d as usize).is_some());
            let revs = RowRevisions {
                exceptions: r.props.exceptions.as_ref().and_then(|x| x.fmt_change.as_ref()).map(|c| self.change_attrs(c.rev)),
                ins: known(r.props.ins).map(|d| self.change_attrs(d)),
                del: known(r.props.del).map(|d| self.change_attrs(d)),
            };
            let chg = r.props.fmt_change.as_ref().map(|c| self.change_attrs(c.rev));
            trpr(w, &r.props, chg.as_ref(), &revs);
            let mut open_cells = 0u32;
            for (i, c) in r.cells.iter().enumerate() {
                for ctl in &c.controls.open {
                    crate::write::sdt::open(w, ctl);
                    open_cells += 1;
                }
                w.open("w:tc", &[]);
                // `w:tcPr` takes one structural change: a deletion over an insertion (the cell
                // inserted and then deleted is gone), else the insertion, else the merge.
                let rev = match (known(c.props.del), known(c.props.ins), c.props.merge_change.as_deref()) {
                    (Some(d), _, _) => Some(CellRevision::Del(self.change_attrs(d))),
                    (None, Some(i), _) => Some(CellRevision::Ins(self.change_attrs(i))),
                    (None, None, Some(m)) if known(Some(m.rev)).is_some() => {
                        Some(CellRevision::Merge(self.change_attrs(m.rev), m.vmerge, m.vmerge_orig))
                    }
                    _ => None,
                };
                let chg = c.props.fmt_change.as_ref().map(|c| self.change_attrs(c.rev));
                // The span on the saved grid, which differs from the model's when the grid was rebuilt.
                match spans.get(i) {
                    Some(&span) if span != c.props.span => tcpr(w, &CellProps { span, ..c.props.clone() }, chg.as_ref(), rev.as_ref()),
                    _ => tcpr(w, &c.props, chg.as_ref(), rev.as_ref()),
                }
                self.blocks(w, &c.blocks, rels, false, depth + 1);
                w.close("w:tc");
                let n = c.controls.close.min(open_cells);
                for _ in 0..n {
                    crate::write::sdt::close(w);
                }
                open_cells -= n;
            }
            for _ in 0..open_cells {
                crate::write::sdt::close(w);
            }
            w.close("w:tr");
            let n = r.controls.close.min(open_rows);
            for _ in 0..n {
                crate::write::sdt::close(w);
            }
            open_rows -= n;
        }
        for _ in 0..open_rows {
            crate::write::sdt::close(w);
        }
        w.close("w:tbl");
        true
    }
}
