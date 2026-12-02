use super::{
    Arc, Block, Blocks, Cell, CharProps, El, InlineObject, MAX_COLS, MAX_ROWS, MAX_TABLE_DEPTH, Node, NumChange, PB, Paragraph, Phase, PropChange,
    Reader, Rels, RevisionKind, Row, Run, RunCtx, StoryCtx, Table, children_of_choice, clean_text, collect, last_para_mut, para_block,
    placeholder_of, sectpr, sheet_from_page, tcpr, trpr,
};
use wordcraft_doc::SubDocument;
use wordcraft_doc::para::{COLUMN_BREAK, LINE_BREAK, PAGE_BREAK};
use wordcraft_doc::props::{CellMergeChange, MergeState, ParaProps, TableProps};

impl Reader<'_> {
    /// Read a story's blocks from a container element (`w:body`, `w:hdr`, `w:tc`, `w:txbxContent`…).
    pub fn read_blocks(&mut self, sc: &mut StoryCtx, parent: &El, rels: &Rels, out: &mut Blocks, depth: usize) {
        if depth > crate::xml::MAX_DEPTH {
            return;
        }
        let prepared;
        // A story starts at its document's depth (a nested altChunk document's is deeper).
        let parent = if depth == self.chunks.depth {
            prepared = self.prepare_comment_ranges(parent);
            &prepared
        } else {
            parent
        };
        // Stray story-level breaks belong to this container's next paragraph.
        // The XML element limit also bounds this buffer.
        let mut pending_breaks = String::new();
        let els: Vec<&El> = parent.els().collect();
        let mut i = 0usize;
        while let Some(&e) = els.get(i) {
            i += 1;
            match e.name.as_str() {
                "w:br" => pending_breaks.push(match e.attr("w:type") {
                    Some("page") => PAGE_BREAK,
                    Some("column") => COLUMN_BREAK,
                    _ => LINE_BREAK,
                }),
                "w:p" => {
                    let (mut p, taken, anchors) = self.read_para(sc, e, els.get(i..).unwrap_or(&[]), rels, depth);
                    i = i.saturating_add(taken);
                    let shift = pending_breaks.len();
                    if !pending_breaks.is_empty() {
                        let props = p.runs.first().map(|r| r.props.clone()).unwrap_or_default();
                        // Offset zero is always a valid character boundary.
                        let _ = p.insert_text(0, &pending_breaks, &props);
                        pending_breaks.clear();
                    }
                    if !anchors.is_empty() {
                        Self::split_at_anchors(p, anchors, shift, out);
                        continue;
                    }
                    // A framed drop-cap paragraph merges into the paragraph it starts.
                    if let Some(Block::Para(prev)) = out.last().map(|b| &**b)
                        && prev.merges_drop_cap_into(&p)
                        && let Some(Block::Para(mut first)) = out.pop().map(|b| (*b).clone())
                    {
                        // Word stores the letter at the size it draws it (50 pt for three lines of
                        // 11 pt text), as .doc does. A letter with a size of its own is drawn at that
                        // size instead of being scaled up a second time from the text's (#5294), and
                        // a save writes that size back.
                        if first.runs.first().is_some_and(|r| r.props.size.is_some()) {
                            first.props.drop_cap_sized = Some(true);
                        }
                        out.push(para_block(Paragraph::merge_drop_cap(first, p)));
                        continue;
                    }
                    out.push(para_block(p));
                }
                "w:tbl" => {
                    pending_breaks.clear();
                    if depth / 4 >= MAX_TABLE_DEPTH {
                        out.push(para_block(Paragraph::with_text(&clean_text(&e.deep_text()), CharProps::default())));
                    } else if let Some(t) = self.read_table(sc, e, rels, depth) {
                        out.push(Arc::new(Block::Table(t)));
                    }
                }
                "w:sdt" => self.read_block_sdt(sc, e, rels, out, depth),
                // A master document's subdocument (ECMA-376 Part 1 §17.17.1.1): only its link is
                // kept; the file it names is never opened. One whose relationship is missing or of
                // another type is left out.
                "w:subDoc" => {
                    if let Some((target, external)) = e.attr("r:id").and_then(|id| rels.sub_document(id.trim())) {
                        pending_breaks.clear();
                        out.push(Arc::new(Block::SubDocument(SubDocument { target: target.to_string(), external })));
                    }
                }
                "w:altChunk" => self.read_alt_chunk(sc, e, rels, out, depth),
                "w:customXml" | "w:smartTag" | "w:ins" | "w:moveTo" => self.read_blocks(sc, e, rels, out, depth + 1),
                // Math is allowed straight in a story (EG_BlockLevelElts takes EG_RunLevelElements,
                // which takes EG_MathContent): it gets a paragraph of its own (#1273).
                "m:oMathPara" | "m:oMath" => {
                    let wrapped = El { name: "w:p".into(), attrs: Vec::new(), kids: vec![Node::El(e.clone())] };
                    let (p, _, _) = self.read_para(sc, &wrapped, &[], rels, depth);
                    out.push(para_block(p));
                }
                "mc:AlternateContent" => {
                    if let Some(c) = children_of_choice(e) {
                        self.read_blocks(sc, c, rels, out, depth + 1);
                    }
                }
                "w:bookmarkStart" | "w:bookmarkEnd" | "w:commentRangeStart" | "w:commentRangeEnd" | "w:permStart" | "w:permEnd" => {
                    if let Some(o) = self.marker(e) {
                        sc.pending.push(o);
                    }
                }
                "w:moveFromRangeStart" | "w:moveFromRangeEnd" | "w:moveToRangeStart" | "w:moveToRangeEnd" => self.move_range(e),
                _ => {}
            }
        }
    }

    /// Paragraph `p` split around the subdocument anchors in it (each at its text offset, plus
    /// `shift`): the text before an anchor, the anchor, the text after it. A piece with no
    /// content and no section break is left out, so `<w:p><w:subDoc/></w:p>` gives the anchor
    /// alone.
    fn split_at_anchors(mut p: Paragraph, anchors: Vec<(usize, SubDocument)>, shift: usize, out: &mut Blocks) {
        let mut tail = Vec::with_capacity(anchors.len().saturating_mul(2));
        for (at, d) in anchors.into_iter().rev() {
            // Offsets come from the reader and fall on character boundaries; if one didn't, the
            // anchor goes after the text instead of splitting it.
            if let Ok(after) = p.split_off(at.saturating_add(shift))
                && (!after.text.is_empty() || after.section.is_some())
            {
                tail.push(Arc::new(Block::Para(after)));
            }
            tail.push(Arc::new(Block::SubDocument(d)));
        }
        if !p.text.is_empty() || p.section.is_some() {
            out.push(para_block(p));
        }
        out.extend(tail.into_iter().rev());
    }

    /// A block-level content control: its content's blocks, between a start marker at the start
    /// of the first paragraph and an end marker at the end of the last (a table at either end
    /// carries the control instead).
    fn read_block_sdt(&mut self, sc: &mut StoryCtx, e: &El, rels: &Rels, out: &mut Blocks, depth: usize) {
        let Some(content) = e.child("w:sdtContent") else { return };
        let mut ctl = crate::read::sdt::sdt_pr(e.child("w:sdtPr"), true);
        ctl.end_pr_xml = crate::read::sdt::sdt_end_pr(e.child("w:sdtEndPr"));
        ctl.run_props = e.child("w:sdtPr").and_then(|pr| pr.child("w:rPr")).map(|r| self.pc.rpr(r));
        let mut inner = Blocks::new();
        self.read_blocks(sc, content, rels, &mut inner, depth + 1);
        // A table of contents' control is handed to the TOC later, when the writer puts it back
        // (`toc_control_to_toc`).
        if inner.is_empty() {
            out.extend(inner);
            return;
        }
        if ctl.showing_placeholder
            && let Some(Block::Para(p)) = inner.first().map(|b| &**b)
        {
            ctl.placeholder_text = placeholder_of(&p.plain_text());
        }
        // An anchor can't carry a control's markers: with one at either end, the control is left
        // out and its content kept.
        if inner.first().is_some_and(|b| matches!(**b, Block::SubDocument(_))) || inner.last().is_some_and(|b| matches!(**b, Block::SubDocument(_))) {
            out.extend(inner);
            return;
        }
        if let Some(first) = inner.first_mut() {
            match Arc::make_mut(first) {
                Block::Para(p) => {
                    let props = p.props_of_char(0).clone();
                    let _ = p.insert_object(0, InlineObject::ControlStart { control: Box::new(ctl) }, &props);
                }
                Block::Table(t) => t.controls.open.insert(0, ctl),
                Block::SubDocument(_) => {}
            }
        }
        if let Some(last) = inner.last_mut() {
            match Arc::make_mut(last) {
                Block::Para(p) => {
                    let (at, props) = (p.len(), p.runs.last().map(|r| r.props.clone()).unwrap_or_else(|| p.mark.clone()));
                    let _ = p.insert_object(at, InlineObject::ControlEnd, &props);
                }
                Block::Table(t) => t.controls.close = t.controls.close.saturating_add(1),
                Block::SubDocument(_) => {}
            }
        }
        out.extend(inner);
    }

    /// Markers left over at the end of a story go to its last paragraph (after a final table:
    /// the last paragraph of its last cell, so a bookmark around the table keeps its end).
    pub fn flush_pending(&mut self, sc: &mut StoryCtx, out: &mut Blocks) {
        if sc.pending.is_empty() {
            return;
        }
        if let Some(p) = last_para_mut(out, 0) {
            for o in sc.pending.drain(..) {
                let props = p.runs.last().map(|r| r.props.clone()).unwrap_or_default();
                p.text.push(wordcraft_doc::para::OBJ);
                p.objects.push(o);
                p.runs.push(Run { len: wordcraft_doc::para::OBJ.len_utf8(), props });
            }
            p.normalize();
        }
        sc.pending.clear();
    }

    /// Markers read before content placed whole (a chunk's `next`) stay before it: at the end of
    /// the paragraph before, or after a table or with none, at the start of the content's first
    /// paragraph, as a paragraph read there would take them (with a table first, the next
    /// paragraph read takes them).
    pub fn flush_pending_before(&mut self, sc: &mut StoryCtx, out: &mut Blocks, next: &mut [Block]) {
        if out.last().is_some_and(|b| matches!(**b, Block::Para(_))) {
            return self.flush_pending(sc, out);
        }
        if let Some(Block::Para(p)) = next.first_mut() {
            for o in sc.pending.drain(..).rev() {
                let _ = p.insert_object(0, o, &CharProps::default());
            }
        }
    }

    /// The model id for an editing exception's file id `w:id`: the one it already has, or the
    /// next free one. Bounded: a hostile file can't grow the map without end.
    fn perm_id(&mut self, id: String) -> Option<u32> {
        if let Some(n) = self.perms.get(&id) {
            return Some(*n);
        }
        if self.perms.len() >= 100_000 {
            return None;
        }
        let n = self.next_perm;
        self.next_perm = n.saturating_add(1);
        self.perms.insert(id, n);
        Some(n)
    }

    pub(super) fn marker(&mut self, e: &El) -> Option<InlineObject> {
        let id = e.attr("w:id").map(str::trim).unwrap_or("").to_string();
        match e.name.as_str() {
            "w:bookmarkStart" => {
                if self.bookmarks.len() >= 100_000 {
                    return None;
                }
                let name = e.attr("w:name").map(str::trim).unwrap_or("").to_string();
                if name.is_empty() || name.len() > 256 {
                    return None;
                }
                self.bookmarks.insert(id, name.clone());
                Some(InlineObject::BookmarkStart { name })
            }
            "w:bookmarkEnd" => self
                .bookmarks
                .get(&id)
                .cloned()
                .or_else(|| e.attr("w:name").map(str::trim).filter(|n| !n.is_empty() && n.len() <= 256).map(str::to_string))
                .map(|name| InlineObject::BookmarkEnd { name }),
            "w:commentRangeStart" => e.attr("::comment").and_then(|s| s.parse().ok()).map(|id| InlineObject::CommentStart { id }),
            "w:permStart" => {
                let id = self.perm_id(id)?;
                let text = |a: &str| e.attr(a).filter(|v| v.len() <= 256).unwrap_or("").to_string();
                let (group, editor) = (text("w:edGrp"), text("w:ed"));
                if group.is_empty() && editor.is_empty() {
                    return None;
                }
                Some(InlineObject::PermStart { id, group, editor, cols: perm_cols(e) })
            }
            // An end nothing started yet (an orphan, or one before its start) still gets an id,
            // so it is kept and saved again; the model pairs only a start with a later end, so
            // it opens nothing.
            "w:permEnd" => self.perm_id(id).map(|id| InlineObject::PermEnd { id }),
            "w:commentRangeEnd" => {
                let cid = e.attr("::comment")?.parse().ok()?;
                Some(InlineObject::CommentEnd { id: cid })
            }
            _ => None,
        }
    }

    /// A paragraph's own properties and mark formatting from its `w:pPr` (not its section), with
    /// the mark's move elements (read after the content).
    fn para_ppr<'e>(&mut self, ppr: &'e El) -> (ParaProps, CharProps, [Option<&'e El>; 2]) {
        let mut mark_moves: [Option<&El>; 2] = [None, None];
        let (mut props, mut mark) = self.pc.ppr(ppr);
        crate::read::props::resolve_level_only(&self.doc.styles, &mut props, "Normal");
        if let Some(n) = props.numbering {
            self.named_lists.insert(n.num);
        }
        // A tracked paragraph mark (ECMA-376 §17.13.5.16 / §17.13.5.15): `w:ins` / `w:del`
        // in the mark's `w:rPr`.
        if let Some(rpr) = ppr.child("w:rPr") {
            for k in rpr.els() {
                match k.name.as_str() {
                    "w:ins" => mark.ins = Some(self.revision(RevisionKind::Insert, k)),
                    "w:del" => mark.del = Some(self.revision(RevisionKind::Delete, k)),
                    // A moved paragraph mark (§17.13.5.21, §17.13.5.24): its move range
                    // usually starts in the paragraph's content, so it is read after that.
                    "w:moveTo" => mark_moves[1] = Some(k),
                    "w:moveFrom" => mark_moves[0] = Some(k),
                    _ => {}
                }
            }
            mark.fmt_change = self.rpr_change(rpr);
        }
        // Tracked formatting changes (§17.13.5.29, §17.13.5.19): the paragraph properties
        // before the change, and a change of the list numbering.
        if let Some(ch) = ppr.child("w:pPrChange") {
            let old = ch
                .child("w:pPr")
                .map(|o| {
                    let mut old = self.pc.ppr(o).0;
                    crate::read::props::resolve_level_only(&self.doc.styles, &mut old, "Normal");
                    old.formatting()
                })
                .unwrap_or_default();
            props.fmt_change = PropChange::boxed(self.revision(RevisionKind::Format, ch), old);
        }
        if let Some(ch) = ppr.child("w:numPr").and_then(|n| n.child("w:numberingChange")) {
            // Multi-level numbering caches (`w:original`) routinely exceed 256 chars while staying
            // bounded against hostile attributes.
            const MAX_CHANGE_ORIGINAL: usize = 4096;
            let original = ch.attr("w:original").unwrap_or("").chars().take(MAX_CHANGE_ORIGINAL).collect();
            props.num_change = Some(Box::new(NumChange { rev: self.revision(RevisionKind::Format, ch), original }));
        }
        (props, mark, mark_moves)
    }

    /// Read paragraph `e`. A field whose code runs on into the following paragraphs `next` (Word
    /// hides those paragraph marks with the code) makes them one paragraph: the first one's
    /// properties with the last one's space after. Returns how many of `next` were taken.
    ///
    /// Also returns the subdocument anchors met in it, each with the text offset it splits the
    /// paragraph at (in order).
    fn read_para(&mut self, sc: &mut StoryCtx, e: &El, next: &[&El], rels: &Rels, depth: usize) -> (Paragraph, usize, Vec<(usize, SubDocument)>) {
        let mut pb = PB::default();
        let mut para = Paragraph::new();
        // Word's paragraph id: eight hex digits, valid from 1 to 0x7FFFFFFF ([MS-DOCX] `w14:paraId`).
        para.para_id = e.attr("w14:paraId").and_then(|v| u32::from_str_radix(v, 16).ok()).filter(|v| (1..0x8000_0000).contains(v));
        let mut mark_moves: [Option<&El>; 2] = [None, None];
        self.moves.closed_here = [None, None];
        for o in std::mem::take(&mut sc.pending) {
            pb.push_obj(o, &CharProps::default());
        }
        if let Some(ppr) = e.child("w:pPr") {
            (para.props, para.mark, mark_moves) = self.para_ppr(ppr);
            if let Some(s) = ppr.child("w:sectPr") {
                para.section = Some(Box::new(self.read_section(s, rels)));
            }
        }
        let ctx = RunCtx::default();
        self.read_inline_children(sc, &mut pb, e, rels, &ctx, depth + 1);
        // Paragraphs a field's code runs on into.
        let mut taken = 0usize;
        while para.section.is_none() && Self::code_open_at_mark(sc) {
            let rest = next.get(taken..).unwrap_or(&[]);
            let Some(n) = super::fields::code_paragraphs(rest) else { break };
            for q in rest.iter().take(n) {
                let (props, mark) = match q.child("w:pPr") {
                    Some(ppr) => {
                        let (props, mark, _) = self.para_ppr(ppr);
                        (props, mark)
                    }
                    None => Default::default(),
                };
                let after = (para.props.space_after, para.props.space_after_auto);
                para.props.space_after = props.space_after;
                para.props.space_after_auto = props.space_after_auto;
                Self::code_mark(sc, props, mark, after);
                self.read_inline_children(sc, &mut pb, q, rels, &ctx, depth + 1);
            }
            taken += n;
        }
        self.spill_fields(sc, &mut pb);
        if let Some(k) = mark_moves[0] {
            para.mark.del = Some(self.move_revision(false, k, true));
        }
        if let Some(k) = mark_moves[1] {
            para.mark.ins = Some(self.move_revision(true, k, true));
        }
        let end = pb.text.len();
        let anchors = pb.sub_docs.into_iter().map(|(at, d)| (at.unwrap_or(end).min(end), d)).collect();
        para.text = pb.text;
        para.runs = pb.runs;
        para.objects = pb.objects;
        // Paragraph boundaries inside an instruction are hidden with the field code.
        // The result paragraph still takes a line, even when its cached text is empty.
        if sc.fields.iter().any(|f| f.phase == Phase::Instr) && para.plain_text().is_empty() {
            para.mark.hidden = Some(true);
        }
        // A cell's paragraphs are marked once their table is read: its style counts.
        if !sc.in_cell {
            self.doc.styles.mark_runs_as_word_draws_them(&mut para, None);
        }
        para.normalize();
        (para, taken, anchors)
    }

    /// A tracked run formatting change in `rpr` (`w:rPrChange`, §17.13.5.31): the formatting
    /// before it. A change nested inside it is ignored.
    pub(super) fn rpr_change(&mut self, rpr: &El) -> Option<Box<PropChange<CharProps>>> {
        let ch = rpr.child("w:rPrChange")?;
        let old = ch.child("w:rPr").map(|o| self.pc.rpr(o).formatting()).unwrap_or_default();
        PropChange::boxed(self.revision(RevisionKind::Format, ch), old)
    }

    pub fn read_section(&mut self, s: &El, rels: &Rels) -> wordcraft_doc::SectionProps {
        let mode = self.doc.settings.multiple_pages();
        let (mut sp, refs) = sectpr(&self.pc, s);
        sheet_from_page(&mut sp, s, mode);
        // §17.13.5.32: the section's properties before a tracked change (no header references).
        if let Some(ch) = s.child("w:sectPrChange") {
            let old = ch
                .child("w:sectPr")
                .map(|o| {
                    let mut old = sectpr(&self.pc, o).0;
                    sheet_from_page(&mut old, o, mode);
                    old
                })
                .unwrap_or_default();
            sp.fmt_change = PropChange::boxed(self.revision(RevisionKind::Format, ch), old);
        }
        for r in refs {
            let Some(rel) = rels.by_id(&r.rid) else { continue };
            if rel.external {
                continue;
            }
            let target = rel.target.clone();
            let Some(id) = self.load_header_footer(&target, r.footer) else { continue };
            let set = if r.footer { &mut sp.footers } else { &mut sp.headers };
            match r.kind.as_str() {
                "first" => set.first = Some(id),
                "even" => set.even = Some(id),
                _ => set.default = Some(id),
            }
        }
        sp
    }

    // ---- tables ----

    /// The range markers that come before `el` among its parent's children: they start the
    /// content `el` holds, so they wait for its first paragraph.
    fn pend_markers(&mut self, sc: &mut StoryCtx, marks: &[(&El, Vec<&El>)], el: &El) {
        let Some((_, before)) = marks.iter().find(|(k, _)| std::ptr::eq(*k, el)) else { return };
        for m in before {
            if let Some(o) = self.marker(m) {
                sc.pending.push(o);
            }
        }
    }

    /// The range markers after a row's last cell (or a table's last row): they end at the end
    /// of that cell. With no cell to take them they wait for the next paragraph.
    fn close_markers(&mut self, sc: &mut StoryCtx, tail: &[&El], cell: Option<&mut Cell>) {
        if tail.is_empty() {
            return;
        }
        let mut held = std::mem::take(&mut sc.pending);
        for m in tail {
            if let Some(o) = self.marker(m) {
                sc.pending.push(o);
            }
        }
        if let Some(cell) = cell {
            self.flush_pending(sc, &mut cell.blocks);
        }
        held.append(&mut sc.pending);
        sc.pending = held;
    }

    /// Without a default table style, the format supplies no implicit cell margins.
    fn table_margin_defaults(&self, props: &mut TableProps) {
        if !self.has_default_table_style
            && props.cell_margins.is_none()
            && props.style.as_deref().and_then(|id| self.doc.styles.table_style(id)).is_none_or(|s| s.parts.cell_margins.is_none())
        {
            // Keep these direct: saving adds Normal Table, whose margins must not take over.
            props.cell_margins = Some([0.0; 4]);
        }
    }

    fn read_table(&mut self, sc: &mut StoryCtx, t: &El, rels: &Rels, depth: usize) -> Option<Table> {
        let mut table = Table::default();
        if let Some(p) = t.child("w:tblPr") {
            table.props = self.pc.tblpr(p);
            if let Some(ch) = p.child("w:tblPrChange") {
                let mut old = ch.child("w:tblPr").map(|o| self.pc.tblpr(o)).unwrap_or_default();
                if ch.child("w:tblPr").is_none_or(|p| p.child("w:tblStyle").is_none()) {
                    old.style = self.default_table_style_id.clone();
                }
                self.table_margin_defaults(&mut old);
                table.props.fmt_change = PropChange::boxed(self.revision(RevisionKind::Format, ch), old);
            }
        }
        if t.child("w:tblPr").is_none_or(|p| p.child("w:tblStyle").is_none()) {
            table.props.style = self.default_table_style_id.clone();
        }
        // The margins the file gives the table, before the zeros for a file with no default table
        // style.
        let file_margins = table.props.cell_margins;
        self.table_margin_defaults(&mut table.props);
        let grid_cols = |g: &El| -> Vec<f32> {
            g.children("w:gridCol").take(MAX_COLS).map(|c| crate::units::tw(c, "w:w").unwrap_or(0.0).clamp(0.0, crate::units::MAX_LEN_PT)).collect()
        };
        if let Some(g) = t.child("w:tblGrid") {
            table.grid = grid_cols(g);
            // The grid before a tracked change of the column widths (§17.13.5.33). It has only
            // `w:id`: it belongs to the table's property change when there is one.
            if let Some(ch) = g.child("w:tblGridChange") {
                let old = ch.child("w:tblGrid").map(grid_cols).unwrap_or_default();
                if !old.is_empty() {
                    let rev = match table.props.fmt_change.as_ref() {
                        Some(c) => c.rev,
                        None => self.revision(RevisionKind::Format, ch),
                    };
                    table.grid_change = PropChange::boxed(rev, old);
                }
            }
        }
        let mut rows = Vec::new();
        collect(t, "w:tr", &mut rows, &mut Vec::new(), 0);
        // Range markers between the rows (and between the cells, below) belong to the content
        // that follows them, or — after the last row or cell — to the content before (#5075).
        let (row_marks, table_tail) = range_markers(t, "w:tr");
        for (tr, row_controls) in rows.into_iter().take(MAX_ROWS) {
            self.pend_markers(sc, &row_marks, tr);
            let (cell_marks, row_tail) = range_markers(tr, "w:tc");
            let mut row = Row { props: tr.child("w:trPr").map(trpr).unwrap_or_default(), cells: Vec::new(), controls: row_controls };
            row.props.exceptions = tr.child("w:tblPrEx").map(|e| {
                let mut x = self.pc.row_tblpr(e);
                // An exception's look is written back only when the file stated one.
                x.look_set = e.child("w:tblLook").is_some();
                // A tracked change of the exceptions (§17.13.5.35) holds the old ones.
                if let Some(ch) = e.child("w:tblPrExChange") {
                    let old = ch.child("w:tblPrEx").map(|o| {
                        let mut old = self.pc.row_tblpr(o);
                        old.look_set = o.child("w:tblLook").is_some();
                        old
                    });
                    x.fmt_change = PropChange::boxed(self.revision(RevisionKind::Format, ch), old.unwrap_or_default());
                }
                Box::new(x)
            });
            // The row itself inserted (§17.13.5.17) or deleted (§17.13.5.12) with tracking; both
            // precede `w:trPrChange`.
            if let Some(i) = tr.child("w:trPr").and_then(|p| p.child("w:ins")) {
                row.props.ins = Some(self.revision(RevisionKind::Insert, i));
            }
            if let Some(d) = tr.child("w:trPr").and_then(|p| p.child("w:del")) {
                row.props.del = Some(self.revision(RevisionKind::Delete, d));
            }
            if let Some(ch) = tr.child("w:trPr").and_then(|p| p.child("w:trPrChange")) {
                let old = ch.child("w:trPr").map(trpr).unwrap_or_default();
                row.props.fmt_change = PropChange::boxed(self.revision(RevisionKind::Format, ch), old);
            }
            let mut tcs = Vec::new();
            collect(tr, "w:tc", &mut tcs, &mut Vec::new(), 0);
            for (tc, cell_controls) in tcs.into_iter().take(MAX_COLS) {
                self.pend_markers(sc, &cell_marks, tc);
                let (mut props, hcont) = tc
                    .child("w:tcPr")
                    .map(|p| tcpr(&self.pc, p))
                    .unwrap_or_else(|| (wordcraft_doc::props::CellProps { span: 1, ..Default::default() }, false));
                if let Some(p) = tc.child("w:tcPr") {
                    // The cell inserted, deleted, or merged or split vertically with tracking
                    // (§17.13.5.1-3); they precede `w:tcPrChange`.
                    if let Some(i) = p.child("w:cellIns") {
                        props.ins = Some(self.revision(RevisionKind::Insert, i));
                    }
                    if let Some(d) = p.child("w:cellDel") {
                        props.del = Some(self.revision(RevisionKind::Delete, d));
                    }
                    if let Some(m) = p.child("w:cellMerge") {
                        let state = |name: &str| match m.attr(name) {
                            Some("cont") => Some(MergeState::Cont),
                            Some("rest") => Some(MergeState::Rest),
                            _ => None,
                        };
                        let (vmerge, vmerge_orig) = (state("w:vMerge"), state("w:vMergeOrig"));
                        let rev = self.revision(RevisionKind::Format, m);
                        props.merge_change = Some(Box::new(CellMergeChange { rev, vmerge, vmerge_orig }));
                    }
                }
                if let Some(ch) = tc.child("w:tcPr").and_then(|p| p.child("w:tcPrChange")) {
                    let old = ch.child("w:tcPr").map(|o| tcpr(&self.pc, o).0).unwrap_or_default();
                    props.fmt_change = PropChange::boxed(self.revision(RevisionKind::Format, ch), old);
                }
                if hcont && let Some(prev) = row.cells.last_mut() {
                    prev.props.span = (prev.props.span + props.span.max(1)).min(63);
                    continue;
                }
                let mut blocks = Blocks::new();
                let outer = std::mem::replace(&mut sc.in_cell, true);
                self.read_blocks(sc, tc, rels, &mut blocks, depth + 4);
                self.flush_pending(sc, &mut blocks);
                sc.in_cell = outer;
                row.cells.push(Cell { props, blocks, controls: cell_controls });
            }
            self.close_markers(sc, &row_tail, row.cells.last_mut());
            if !row.cells.is_empty() {
                table.rows.push(row);
            }
        }
        self.close_markers(sc, &table_tail, table.rows.last_mut().and_then(|r| r.cells.last_mut()));
        if table.rows.is_empty() {
            return None;
        }
        if table.grid.is_empty() {
            // An explicitly empty grid keeps the existing inch-per-column fallback.
            table.grid = if t.child("w:tblGrid").is_none() { grid_from_cells(&table) } else { vec![72.0; table.cols().clamp(1, MAX_COLS)] };
        }
        if !sc.in_cell {
            self.settle_start_without_normal_table(&mut table, file_margins);
        }
        // The cells' paragraphs, with the run formatting the table style gives each cell (a
        // table inside has marked its own).
        let chrs = self.doc.styles.table_cells_chr(&table);
        for (ri, row) in table.rows.iter_mut().enumerate() {
            for (ci, cell) in row.cells.iter_mut().enumerate() {
                let chr = chrs.as_ref().and_then(|c| c.get(ri)?.get(ci));
                for b in &mut cell.blocks {
                    if let Block::Para(p) = Arc::make_mut(b) {
                        self.doc.styles.mark_runs_as_word_draws_them(p, chr);
                        p.normalize();
                    }
                }
            }
        }
        table.restart_orphan_continues();
        Some(table)
    }

    /// Before mode 15 Word stands a table out by its first cell's margin only with Normal Table
    /// behind it: the table's style is based on it, or it names no style and the file flags it the
    /// default. Otherwise its edge is at the margin (measured in Word for Windows). That goes on
    /// the table as the indent that cancels the margin, so the layout need not know the file's
    /// styles and a save, which may add Normal Table, looks the same in Word.
    ///
    /// Not without a margin from the table or its style: Word has no margin then, and an indent
    /// for ours would move the table once saved. The zeros [`Self::table_margin_defaults`] gives a
    /// table in a file with no default table style are that absence too, so `file_margins` is the
    /// table's own as the file wrote them. Not with an indent from a style: that's the indent Word
    /// starts from.
    fn settle_start_without_normal_table(&self, table: &mut Table, file_margins: Option<[f32; 4]>) {
        if self.doc.settings.compat_mode >= 15 || table.props.indent.is_some() || table.props.float.is_some() {
            return;
        }
        let styles = &self.doc.styles;
        let read = self.pc.styles_read;
        let named = table.props.style.as_deref().filter(|id| read && styles.table_style(id).is_some());
        if read && named.map_or(self.pc.default_normal_table, |id| styles.table_style_has_normal_table(id)) {
            return;
        }
        let sets_indent = |id: &str| styles.chain(id).iter().any(|s| self.pc.table_styles_with_indent.contains(&s.id));
        let indented = match named {
            Some(id) => sets_indent(id),
            None => read && self.pc.default_table_styles.iter().any(|id| sets_indent(id)),
        };
        let margins = file_margins.or_else(|| styles.table_style(named?)?.parts.cell_margins);
        if let (false, Some(margins)) = (indented, margins) {
            // A margin of zero has nothing to cancel, and Word would read an indent of zero as set.
            table.props.indent = table.rows.first().and_then(|r| r.cells.first()).map(|c| c.props.resolved_margins(margins)[1]).filter(|m| *m > 0.0);
        }
    }
}

/// Word rebuilds a missing grid with columns no narrower than 26 twips.
const MIN_GRID_COL: f32 = 1.3;

/// Rebuild a missing grid from preferred cell widths, sizing single columns before spans.
/// Spans share their remaining width among unsized columns, then widen their last column
/// if necessary. A span never narrows a column that another cell has already sized.
fn grid_from_cells(table: &Table) -> Vec<f32> {
    let cols = table.cols().clamp(1, MAX_COLS);
    let mut grid: Vec<Option<f32>> = vec![None; cols];
    let mut spanning = Vec::new();
    for row in &table.rows {
        let mut g = row.first_grid();
        for cell in &row.cells {
            let span = cell.span();
            if let Some(w) = cell.props.width.filter(|w| w.is_finite() && *w > 0.0) {
                let w = w.max(MIN_GRID_COL);
                if span == 1 {
                    if let Some(slot) = grid.get_mut(g) {
                        *slot = Some(slot.map_or(w, |cur| cur.max(w)));
                    }
                } else {
                    spanning.push((g, span, w));
                }
            }
            g += span;
        }
    }
    spanning.sort_by(|a: &(usize, usize, f32), b| (a.0 + a.1, a.0).cmp(&(b.0 + b.1, b.0)).then(a.2.total_cmp(&b.2)));
    for (g, span, w) in spanning {
        let end = (g + span).min(cols);
        let Some(cs) = grid.get_mut(g..end) else { continue };
        // A clipped span contributes only its kept share, with no last-column remainder.
        let clipped = end < g + span;
        let w = if clipped { w * cs.len() as f32 / span as f32 } else { w };
        let known: f32 = cs.iter().flatten().sum();
        let unknown = cs.iter().filter(|c| c.is_none()).count();
        if unknown > 0 {
            let each = ((w - known) / unknown as f32).max(MIN_GRID_COL);
            for c in cs.iter_mut().filter(|c| c.is_none()) {
                *c = Some(each);
            }
        }
        let lacking = w - cs.iter().flatten().sum::<f32>();
        if lacking > 0.0
            && !clipped
            && let Some(Some(last)) = cs.last_mut()
        {
            *last += lacking;
        }
    }
    grid.into_iter().map(|w| w.unwrap_or(72.0).clamp(MIN_GRID_COL, crate::units::MAX_LEN_PT)).collect()
}

/// A range's table columns (`w:colFirst`, `w:colLast`, §17.13.7.2), zero-based. One of the two
/// alone limits the range to that one column; a pair in the wrong order is put right; a value
/// that isn't a number is ignored. Clamped to the columns a table can have.
fn perm_cols(e: &El) -> Option<[u32; 2]> {
    let col = |a: &str| e.attr(a).and_then(|v| v.trim().parse::<u64>().ok()).map(|v| v.min(MAX_COLS as u64) as u32);
    match (col("w:colFirst"), col("w:colLast")) {
        (Some(a), Some(b)) => Some([a.min(b), a.max(b)]),
        (Some(a), None) | (None, Some(a)) => Some([a, a]),
        (None, None) => None,
    }
}

/// The range markers (bookmarks, comment ranges, editing exceptions) among `parent`'s direct
/// children: those before each `child` element, and those after the last one.
fn range_markers<'a>(parent: &'a El, child: &str) -> (Vec<(&'a El, Vec<&'a El>)>, Vec<&'a El>) {
    const MARKERS: [&str; 6] = ["w:bookmarkStart", "w:bookmarkEnd", "w:commentRangeStart", "w:commentRangeEnd", "w:permStart", "w:permEnd"];
    let mut out = Vec::new();
    let mut run: Vec<&El> = Vec::new();
    for k in parent.els() {
        if MARKERS.contains(&k.name.as_str()) {
            // Bounded: a hostile row can't pile markers up without end.
            if run.len() < 10_000 {
                run.push(k);
            }
        } else if k.name == child && !run.is_empty() {
            out.push((k, std::mem::take(&mut run)));
        }
    }
    (out, run)
}

#[cfg(test)]
mod table_margin_tests {
    use std::io::Write;
    use wordcraft_doc::Block;

    // Original synthetic ECMA-376 XML, generated here under the repository licence.
    fn read_table(props: &str, styles: &str) -> wordcraft_doc::Table {
        let document = format!(
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:tbl><w:tblPr>{props}</w:tblPr><w:tr><w:tc><w:p/></w:tc></w:tr></w:tbl></w:body></w:document>"#
        );
        let styles = format!(r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">{styles}</w:styles>"#);
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (path, xml) in [
            ("word/document.xml", document.as_str()),
            ("word/styles.xml", styles.as_str()),
            (
                "_rels/.rels",
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="main" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#,
            ),
            (
                "word/_rels/document.xml.rels",
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="styles" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#,
            ),
        ] {
            zip.start_file(path, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(xml.as_bytes()).unwrap();
        }
        let doc = crate::read(&zip.finish().unwrap().into_inner()).unwrap();
        doc.body
            .iter()
            .find_map(|b| match &**b {
                Block::Table(t) => Some(t.clone()),
                _ => None,
            })
            .unwrap()
    }

    #[test]
    fn tracked_old_table_properties_keep_their_own_margin_defaults() {
        let table = read_table(
            r#"<w:tblCellMar><w:left w:w="108" w:type="dxa"/></w:tblCellMar><w:tblPrChange w:id="1" w:author="Editor"><w:tblPr/></w:tblPrChange>"#,
            "",
        );
        let old = &table.props.fmt_change.as_ref().unwrap().old;
        assert_eq!(old.cell_margins, Some([0.0; 4]));
        assert_ne!(table.props.cell_margins, old.cell_margins);
        let table = read_table(
            r#"<w:tblPrChange w:id="1" w:author="Editor"><w:tblPr><w:tblStyle w:val="Derived"/></w:tblPr></w:tblPrChange>"#,
            r#"<w:style w:type="table" w:styleId="Base"><w:tblPr><w:tblCellMar><w:left w:w="72"/></w:tblCellMar></w:tblPr></w:style><w:style w:type="table" w:styleId="Derived"><w:basedOn w:val="Base"/></w:style>"#,
        );
        assert_eq!(table.props.cell_margins, Some([0.0; 4]));
        assert_eq!(table.props.fmt_change.as_ref().unwrap().old.cell_margins, None);
    }

    #[test]
    fn implicit_default_applies_to_tracked_properties_but_keeps_explicit_styles() {
        let styles = r#"<w:style w:type="table" w:styleId="Custom" w:default="true"><w:name w:val=" My Default "/></w:style>"#;
        let table = read_table(r#"<w:tblStyle w:val="Missing"/><w:tblPrChange w:id="1"><w:tblPr/></w:tblPrChange>"#, styles);
        assert_eq!(table.props.style.as_deref(), Some("Missing"));
        assert_eq!(table.props.fmt_change.as_ref().unwrap().old.style.as_deref(), Some("Custom"));
        let table = read_table(r#"<w:tblPrChange w:id="1"><w:tblPr><w:tblStyle w:val="Missing"/></w:tblPr></w:tblPrChange>"#, styles);
        assert_eq!(table.props.style.as_deref(), Some("Custom"));
        assert_eq!(table.props.fmt_change.as_ref().unwrap().old.style.as_deref(), Some("Missing"));
        assert_eq!(read_table(r#"<w:tblStyle/>"#, styles).props.style, None);
    }

    #[test]
    fn implicit_default_uses_last_surviving_definition() {
        let first = r#"<w:style w:type="table" w:styleId="First" w:default="1"><w:name w:val="First"/></w:style>"#;
        let second = r#"<w:style w:type="table" w:styleId="Second" w:default="true"><w:name w:val="Second"/></w:style>"#;
        assert_eq!(read_table("", &format!("{first}{second}")).props.style.as_deref(), Some("Second"));
        assert_eq!(read_table("", &format!("{first}{second}{first}")).props.style.as_deref(), Some("First"));
        let replacement = r#"<w:style w:type="table" w:styleId="Second"/>"#;
        assert_eq!(read_table("", &format!("{first}{second}{replacement}")).props.style.as_deref(), Some("First"));
        let normal = r#"<w:style w:type="table" w:styleId="Second" w:default="1"><w:name w:val=" NORMAL TABLE "/></w:style>"#;
        assert_eq!(read_table("", &format!("{first}{second}{normal}")).props.style, None);
    }

    #[test]
    fn last_definition_decides_whether_a_table_style_is_default() {
        let default = r#"<w:style w:type="table" w:styleId="TableNormal" w:default="true"/>"#;
        let ordinary = r#"<w:style w:type="table" w:styleId="TableNormal"/>"#;
        assert_eq!(read_table("", &format!("{default}{ordinary}")).props.cell_margins, Some([0.0; 4]));
        assert_eq!(read_table("", &format!("{ordinary}{default}")).props.cell_margins, None);
    }
}
