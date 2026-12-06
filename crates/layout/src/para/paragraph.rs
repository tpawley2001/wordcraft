use super::bidi::{Dir, bidi_levels, visual_order};
use super::builder::{Builder, left_out, overstrike};
use super::chars::caps_char;
use super::grid::{auto_space, snap_chars, widen_balanced_spaces};
use super::justify::hyphenation_points;
use super::lines::{break_lines, takes_room};
use super::model::{ClKind, Cluster, Enclosed, Glyph, Label, LabelPicture, LabelRun, NumPart, ParaEnv, RubyLayout, StyleRun, undrawable_bullet};
use super::proof::{ProofRun, proof_issues};
use wordcraft_fonts::ShapeContext;

use super::{
    Arc, COLUMN_BREAK, CharProps, FIELD_SHADING, InlineObject, LINE_BREAK, NoteKind, OBJ, PAGE_BREAK, PTabAlign, PTabBase, ParaLayout, Paragraph,
    ResolvedChar, ResolvedPara, TabLeader, field_code_text, reference_link, shown_field_text_in,
};

/// A run's formatting resolved in the paragraph's style and table.
struct Resolver<'a> {
    styles: &'a wordcraft_doc::resolve::StyleResolver<'a>,
    style: Option<&'a str>,
    table: Option<&'a CharProps>,
    draft_font: Option<(&'a str, f32)>,
    /// Immersive Reader's Text Spacing: 0.05 em more after each letter.
    text_spacing: bool,
}

impl Resolver<'_> {
    fn char(&self, c: &CharProps) -> Arc<ResolvedChar> {
        let mut rc = self.styles.resolve_char_in(self.style, self.table, c);
        // The draft font replaces every font and size; the rest of the formatting stays.
        if let Some((name, size)) = self.draft_font {
            rc.font = name.to_string();
            rc.font_cs = name.to_string();
            rc.font_ea = None;
            rc.size = size;
            rc.size_cs = size;
        }
        if self.text_spacing {
            rc.spacing += TEXT_SPACING_LETTER * rc.size;
        }
        Arc::new(rc)
    }
}

/// What is the same all through laying a paragraph out.
struct Cx<'a> {
    p: &'a Paragraph,
    env: &'a ParaEnv<'a>,
    rp: &'a ResolvedPara,
    res: Resolver<'a>,
    math_props: wordcraft_doc::math::MathProps,
    /// The first character, if it is to be a drop cap.
    drop_first: Option<char>,
    /// The text on the page, when its letters can join across runs (see [`shown_text`]).
    shown: Option<String>,
}

/// Where a cluster for an object or a break goes in the paragraph: its text, style and first glyph.
#[derive(Clone, Copy)]
struct Slot {
    start: usize,
    end: usize,
    style: u32,
    g: u32,
}

impl Slot {
    fn cluster(self, kind: ClKind, adv: f32, (obj_h, obj_d): (f32, f32)) -> Cluster {
        Cluster {
            start: self.start,
            end: self.end,
            adv,
            kind,
            style: self.style,
            g0: self.g,
            g1: self.g,
            break_after: false,
            obj_h,
            obj_d,
            dot: false,
            num: NumPart::None,
            warichu: false,
            kern: 0.0,
        }
    }
}

/// The paragraph as shaped so far, with what the layout takes from its contents.
struct Shaped<'a> {
    b: Builder<'a>,
    has_page_fields: bool,
    notes: Vec<(usize, u32)>,
    obj_index: usize,
    drop_cap: Option<(usize, u8, f32)>,
    drop_cap_w: f32,
    maths: Vec<(usize, Arc<crate::math::MathLayout>)>,
    check_boxes: Vec<usize>,
    /// DISPLAYBARCODE fields drawn as symbols: object index and symbol.
    barcodes: Vec<(usize, Arc<crate::barcode_draw::BarcodeSymbol>)>,
    /// Offsets of the legacy form fields laid out as forms (not as their codes), ascending.
    forms: Vec<usize>,
    /// Offsets of the other fields (results or codes), with whether the code was put on grey.
    fields: Vec<(usize, bool)>,
    note_seps: Vec<usize>,
    enclosures: Vec<(usize, Enclosed)>,
    rubies: Vec<RubyLayout>,
    displays: Vec<(usize, wordcraft_doc::math::MathJc)>,
    ptabs: Vec<(usize, PTabAlign, PTabBase, TabLeader)>,
    /// Cluster indexes of the markers that end a field.
    field_ends: Vec<usize>,
    /// Cluster indexes of inline embedded (OLE) objects.
    ole_objects: Vec<usize>,
    /// ADVANCE fields: their marker clusters' indexes and moves, in order.
    advances: Vec<(usize, Vec<crate::fields::AdvanceMove>)>,
    /// The pieces of field results laid out to wrap ([`Builder::shape_wrapping`]), but each
    /// result's last: their cluster indexes and whether a line may break after them.
    field_breaks: Vec<(usize, bool)>,
    /// Field results' edges: the result's first and last cluster indexes and whether a line may
    /// break before and after it, judged from the text on either side (`None`: leave the
    /// paragraph's own opportunity).
    field_edges: Vec<FieldEdge>,
    eq_counter: u32,
    /// The byte ranges of runs left out of the layout, in order, adjacent runs merged.
    left: Vec<std::ops::Range<usize>>,
    /// The byte ranges of objects with nothing to show (bookmarks, comment anchors), in order.
    bare: Vec<std::ops::Range<usize>>,
    /// Each run's proofing language and whether it is checked (spelling, grammar, hyphenation).
    runs: Vec<ProofRun>,
    /// How far into the shown text ([`Cx::shown`]) the runs so far have come.
    shown_at: usize,
    /// Where in the shown text a letter's context may begin: past the drop cap, once one is drawn.
    shown_floor: usize,
}

/// Immersive Reader's Text Spacing: extra space after each letter (em).
const TEXT_SPACING_LETTER: f32 = 0.05;
/// Immersive Reader's Text Spacing: extra width of each word space (em), on top of the letter's.
pub(super) const TEXT_SPACING_WORD: f32 = 0.25;
/// Immersive Reader's Text Spacing: line spacing is this many times the paragraph's.
const TEXT_SPACING_LINES: f32 = 1.2;

fn is_special(c: char) -> bool {
    matches!(c, '\t' | LINE_BREAK | PAGE_BREAK | COLUMN_BREAK | OBJ | '\r')
}

/// The paragraph's formatting: its style's, the table's and the list level's indents.
fn paragraph_props(p: &Paragraph, env: &ParaEnv, styles: &wordcraft_doc::resolve::StyleResolver<'_>) -> ResolvedPara {
    let doc = env.doc;
    let mut rp = styles.resolve_para_spaced(&p.props, env.table.map(|t| &t.para), !doc.settings.sum_paragraph_spacing);
    // Before compatibility mode 15 Word splits a cell paragraph at any line, without widow/orphan
    // control, in DOCX and Word 97-2003 files alike.
    if env.table.is_some() && doc.settings.compat_mode < wordcraft_doc::COMPAT_MODE_CURRENT {
        rp.widow_control = false;
    }
    if let Some(spacing) = env.read_line_spacing.filter(|s| s.is_finite() && (1.0..=2.0).contains(s)) {
        rp.line_spacing = wordcraft_doc::props::LineSpacing::Multiple(spacing);
    }
    if env.text_spacing {
        use wordcraft_doc::props::LineSpacing;
        rp.line_spacing = match rp.line_spacing {
            LineSpacing::Multiple(m) => LineSpacing::Multiple(m * TEXT_SPACING_LINES),
            LineSpacing::AtLeast(pt) => LineSpacing::AtLeast(pt * TEXT_SPACING_LINES),
            LineSpacing::Exactly(pt) => LineSpacing::Exactly(pt * TEXT_SPACING_LINES),
        };
    }
    if rp.indent_chars.iter().any(|c| *c != 0.0) {
        let style = p.props.style.as_deref();
        let table = env.table.map(|t| &t.chr);
        if env.grid.snap_all {
            // snapToChars grids: the grid pitch when snapping, otherwise the paragraph mark's size
            // (Word's behaviour on these grids is not measured yet).
            let size = styles.resolve_char_in(style, table, &p.mark).size;
            let unit = if rp.snap_to_grid { env.grid.chars } else { None };
            rp.set_char_unit(unit.unwrap_or(size));
        } else {
            // Word-measured: a first-line (or hanging) character is the text's font size (the
            // first run's; the mark's with no text), a left or right one the paragraph style's,
            // each plus a linesAndChars grid's character space, whatever the paragraph's snapToGrid.
            let extra = env.grid.chars.map_or(0.0, |c| c - env.grid.font_size);
            let extra = if extra.is_finite() { extra } else { 0.0 };
            let first_run = p.runs.iter().find(|r| r.len > 0).map_or(&p.mark, |r| &r.props);
            let text = styles.resolve_char_in(style, table, first_run).size;
            let sides = styles.resolve_char(style, &CharProps::default()).size;
            rp.set_char_units(text + extra, sides + extra);
        }
    }
    // Spacing in lines: a line is the section's line pitch when it has a line grid, else 12 pt.
    if rp.space_lines.iter().any(|l| *l != 0.0) {
        rp.set_line_unit(env.grid.line.unwrap_or(wordcraft_doc::resolve::LINE_UNIT));
    }
    list_indents(&mut rp, p, (doc, env.label.as_ref().map(|(_, l)| l)), styles);
    div_indents(&mut rp, doc);
    // ODF (XSL's box model): padding takes room whether or not a side has a border.
    if doc.settings.odf.is_some() {
        odf_padding(&mut rp);
    }
    rp
}

/// A paragraph's indents as [`layout_para`] resolves them (list level, character-unit, div and
/// ODF padding indents; `table`: the cell's text properties), without laying it out or counting
/// its list label: for comparing neighbouring paragraphs (border groups). Character units take
/// the sizes off a document grid.
pub(crate) fn effective_para(
    doc: &wordcraft_doc::Document,
    styles: &wordcraft_doc::resolve::StyleResolver<'_>,
    p: &Paragraph,
    table: Option<&super::CellText>,
) -> ResolvedPara {
    let mut rp = styles.resolve_para_in(&p.props, table.map(|t| &t.para));
    if rp.indent_chars.iter().any(|c| *c != 0.0) {
        let style = p.props.style.as_deref();
        let first_run = p.runs.iter().find(|r| r.len > 0).map_or(&p.mark, |r| &r.props);
        let text = styles.resolve_char_in(style, table.map(|t| &t.chr), first_run).size;
        let sides = styles.resolve_char(style, &CharProps::default()).size;
        rp.set_char_units(text, sides);
    }
    // The level whose label the paragraph would get (as `Counters::next_label` finds it).
    let level = p.props.numbering.filter(|n| n.num != 0).and_then(|n| doc.numbering.level(n.num, n.level.min(8)));
    list_indents(&mut rp, p, (doc, level), styles);
    div_indents(&mut rp, doc);
    if doc.settings.odf.is_some() {
        odf_padding(&mut rp);
    }
    rp
}

/// A paragraph in an HTML div (`w:divId`) is indented by the div's left and right margins, and
/// those of the divs it is nested in, on top of its own indents (as Word lays it out). The
/// margins are the page's left and right, whichever way the paragraph runs. The divs' top and
/// bottom margins and borders aren't applied: Word's handling of them isn't measured yet.
fn div_indents(rp: &mut ResolvedPara, doc: &wordcraft_doc::Document) {
    let Some((left, right)) = rp.div_id.as_deref().and_then(|id| wordcraft_doc::div_margins(&doc.settings.web_divs, id)) else { return };
    let (start, end) = if rp.bidi { (right, left) } else { (left, right) };
    rp.indent_left = (rp.indent_left + start).clamp(-MAX_DIV_INDENT, MAX_DIV_INDENT);
    rp.indent_right = (rp.indent_right + end).clamp(-MAX_DIV_INDENT, MAX_DIV_INDENT);
}

/// The largest indent a div may give (Word's 22").
const MAX_DIV_INDENT: f32 = 1584.0;

/// ODF keeps a paragraph's padding on a side without a border (XSL's box model; Word drops it): the room
/// it takes is added to the spacing above or below, or to the indent beside.
fn odf_padding(rp: &mut ResolvedPara) {
    let [top, left, bottom, right] = rp.padding;
    rp.space_before += top;
    rp.space_after += bottom;
    // Padding is on a physical side, the indents on a logical one: in a right-to-left paragraph
    // the left padding is at its end.
    let (start, end) = if rp.bidi { (right, left) } else { (left, right) };
    rp.indent_left += start;
    rp.indent_right += end;
}

/// List level indents apply unless the paragraph sets its own, or, for a list from the style,
/// the style giving the list (or one based on it) does (`indents_over_list`). A paragraph
/// that switches its style's list off (`num: 0`) drops the styles' indents, as Word does. A
/// paragraph whose style carries a list level another style owns shows no label but still takes
/// the level's indents (`ListOwners`), as in Word.
/// (`label`: the list level of the paragraph's label, if it gets one.)
fn list_indents(
    rp: &mut ResolvedPara,
    p: &Paragraph,
    (doc, label): (&wordcraft_doc::Document, Option<&wordcraft_doc::numbering::Level>),
    styles: &wordcraft_doc::resolve::StyleResolver<'_>,
) {
    let own_left = p.props.indent_left.is_some() || p.props.indent_left_chars.is_some_and(|c| c != 0.0);
    let own_first = p.props.indent_first.is_some() || p.props.indent_first_chars.is_some_and(|c| c != 0.0);
    let unlabelled =
        || p.props.numbering.is_none().then_some(rp.numbering).flatten().filter(|n| n.num != 0).and_then(|n| doc.numbering.level(n.num, n.level));
    if let Some(lvl) = label.or_else(unlabelled) {
        let (style_left, style_first) =
            if p.props.numbering.is_some() { (false, false) } else { styles.indents_over_list(p.props.style.as_deref().unwrap_or("Normal")) };
        if !own_left && !style_left {
            rp.indent_left = lvl.indent;
        }
        if !own_first && !style_first {
            rp.indent_first = -lvl.hanging;
        }
    } else if p.props.numbering.is_some_and(|n| n.num == 0) {
        if !own_left {
            rp.indent_left = 0.0;
        }
        if !own_first {
            rp.indent_first = 0.0;
        }
    }
}

/// The first character, if it is to be a drop cap.
fn drop_cap_char(p: &Paragraph, rp: &ResolvedPara) -> Option<char> {
    (rp.drop_cap > 0)
        .then(|| p.text.chars().next())
        .flatten()
        .filter(|c| !matches!(*c, '\t' | LINE_BREAK | PAGE_BREAK | COLUMN_BREAK | OBJ | '\r' | ' '))
        .filter(|c| p.text.len() > c.len_utf8())
}

/// A field's result with the link of the reference it makes, if its run has none.
fn linked(rc: &Arc<ResolvedChar>, instr: &str) -> Arc<ResolvedChar> {
    match reference_link(instr) {
        Some(link) if rc.link.is_none() => {
            let mut linked = (**rc).clone();
            linked.link = Some(link);
            Arc::new(linked)
        }
        _ => rc.clone(),
    }
}

impl<'a> Shaped<'a> {
    fn new(b: Builder<'a>, eq_counter: u32) -> Self {
        Shaped {
            b,
            has_page_fields: false,
            notes: Vec::new(),
            obj_index: 0,
            drop_cap: None,
            drop_cap_w: 0.0,
            maths: Vec::new(),
            check_boxes: Vec::new(),
            barcodes: Vec::new(),
            forms: Vec::new(),
            fields: Vec::new(),
            note_seps: Vec::new(),
            enclosures: Vec::new(),
            rubies: Vec::new(),
            displays: Vec::new(),
            ptabs: Vec::new(),
            field_ends: Vec::new(),
            ole_objects: Vec::new(),
            advances: Vec::new(),
            field_breaks: Vec::new(),
            field_edges: Vec::new(),
            eq_counter,
            left: Vec::new(),
            bare: Vec::new(),
            runs: Vec::new(),
            shown_at: 0,
            shown_floor: 0,
        }
    }

    fn push(&mut self, slot: Slot, kind: ClKind, adv: f32, h: f32) {
        self.b.clusters.push(slot.cluster(kind, adv, (h, 0.0)));
    }

    /// Shape one run of the paragraph.
    fn run(&mut self, cx: &Cx, range: std::ops::Range<usize>, props: &CharProps) {
        let rc = cx.res.char(props);
        self.runs.push(ProofRun::of(range.clone(), &rc));
        let Some(text) = cx.p.text.get(range.clone()) else { return };
        if left_out(cx.env.doc, &rc, self.b.env.show_hidden, self.b.env.hide_deleted) {
            self.left_out_run(cx, &rc, &range, text);
        } else {
            self.visible_run(cx, (&rc, props), &range, text);
        }
    }

    /// A run left out of the layout: markers for its characters, so offsets stay.
    fn left_out_run(&mut self, cx: &Cx, rc: &Arc<ResolvedChar>, range: &std::ops::Range<usize>, text: &str) {
        match self.left.last_mut() {
            Some(last) if last.end == range.start => last.end = range.end,
            _ => self.left.push(range.clone()),
        }
        let si = self.b.style(rc, None, false);
        let g = self.b.glyphs.len() as u32;
        // Word still prints the note of a hidden reference mark (and numbers it); a deleted
        // reference is gone from the final text, note and all.
        let keeps_notes = !self.b.env.hide_deleted.leaves_out(cx.env.doc, rc.ins, rc.del);
        for (i, c) in text.char_indices() {
            let mut note = None;
            if c == OBJ {
                if let Some(InlineObject::NoteRef { id, .. }) = cx.p.objects.get(self.obj_index)
                    && keeps_notes
                {
                    note = Some(*id);
                }
                self.obj_index += 1;
            }
            if let Some(id) = note {
                self.notes.push((self.b.clusters.len(), id));
            }
            let slot = Slot { start: range.start + i, end: range.start + i + c.len_utf8(), style: si, g };
            self.push(slot, ClKind::Marker, 0.0, 0.0);
        }
    }

    /// A run shown: its text, with the breaks and objects in it as clusters of their own.
    fn visible_run(&mut self, cx: &Cx, (rc, props): (&Arc<ResolvedChar>, &CharProps), range: &std::ops::Range<usize>, text: &str) {
        let shown_start = self.shown_at;
        let around = self.next_shown(cx, text.len());
        let mut seg = self.drop_cap_letter(cx, rc, text, range.start);
        if seg > 0 {
            // A drop cap is drawn apart from its word: nothing after it joins it, in this run or
            // in the runs after it (the letter can be formatted on its own).
            self.shown_floor = shown_start.saturating_add(seg);
        }
        // The first piece continues what came before the run. After a drop cap or a break nothing
        // joins: that letter is drawn apart, and a break is no letter. The same goes for the end.
        let mut before = if seg == 0 { around.before } else { "" };
        for (i, c) in text.char_indices() {
            if i < seg || !is_special(c) {
                continue;
            }
            if let Some(s) = text.get(seg..i) {
                self.b.shape_around(s, range.start + seg, rc, None, Dir::Para, ShapeContext { before, after: "" });
            }
            before = "";
            seg = i + c.len_utf8();
            let style = self.b.style(rc, None, false);
            let slot = Slot { start: range.start + i, end: range.start + i + c.len_utf8(), style, g: self.b.glyphs.len() as u32 };
            self.special(cx, c, slot, (rc, props));
        }
        // 割注 (`w:eastAsianLayout/@w:combine`): the whole run at half size, on two sub-lines inside
        // one line. A run holding a tab, break or object is left as ordinary text (its pieces
        // would need brackets of their own); Word's dialog applies the setting to plain text.
        // Word ignores the setting on a run whose direction is not its paragraph's (Microsoft's
        // notes on ISO 29500 §17.3.2.10); runs in an equation are laid out by the math layout and
        // never come here.
        if seg == 0
            && let Some(brackets) = rc.combine
            && rc.rtl == cx.rp.bidi
            && !text.chars().any(|c| matches!(c, '\t' | LINE_BREAK | PAGE_BREAK | COLUMN_BREAK | OBJ | '\r'))
            && self.b.shape_warichu(
                text,
                range.start,
                rc,
                (brackets, &break_positions(text, cx.rp, KeepDashed::Off, |_| run_kinsoku(cx, rc), |_| rc.cs || rc.rtl)),
                &mut self.rubies,
            )
        {
            return;
        }
        if let Some(s) = text.get(seg..) {
            self.b.shape_around(s, range.start + seg, rc, None, Dir::Para, ShapeContext { before, after: around.after });
        }
    }

    /// The text shown on either side of the next `len` bytes shown, and moves past them. What
    /// comes before starts after a drop cap ([`Shaped::shown_floor`]).
    fn next_shown<'c>(&mut self, cx: &'c Cx, len: usize) -> ShapeContext<'c> {
        let Some(shown) = &cx.shown else { return ShapeContext::default() };
        let start = self.shown_at;
        self.shown_at = start.saturating_add(len);
        ShapeContext { before: shown.get(self.shown_floor.min(start)..start).unwrap_or(""), after: shown.get(self.shown_at..).unwrap_or("") }
    }

    /// Drop cap: the first character, sized so its capital spans `lines` lines. Returns how much
    /// of the run's text it took.
    fn drop_cap_letter(&mut self, cx: &Cx, rc: &Arc<ResolvedChar>, text: &str, start: usize) -> usize {
        let rp = cx.rp;
        let Some(c) = cx.drop_first.filter(|_| start == 0) else { return 0 };
        let Some(first) = text.get(..c.len_utf8()) else { return 0 };
        let line_h = (rc.size * 1.2).max(1.0);
        let lines = rp.drop_cap as f32;
        // Capital height is ~0.7 em: the letter's cap spans from line 1's caps to line N's baseline.
        let mut big = (**rc).clone();
        // `clamp` would panic here when the text itself is larger than 1000 pt.
        // A letter already at its drawn size (Word 97-2003 stores it so) keeps it.
        big.size = if rp.drop_cap_sized { rc.size } else { (((lines - 1.0) * line_h + rc.size * 0.7) / 0.7).min(1000.0).max(rc.size) };
        if let Some(f) = &rp.drop_cap_font {
            big.font = f.clone();
            big.font_cs = f.clone();
            big.font_ea = Some(f.clone());
            big.font_ea_theme = None;
        }
        let before = self.b.clusters.len();
        self.b.shape(first, 0, &Arc::new(big), None);
        let w: f32 = self.b.clusters.get(before..).map(|c| c.iter().map(|c| c.adv).sum()).unwrap_or(0.0);
        // Dropped: the first lines step aside by the letter and its distance from the text.
        // In margin: they keep their indent and the letter hangs left of them.
        let indent = if rp.drop_cap_margin { 0.0 } else { w + rp.drop_cap_distance };
        self.drop_cap = Some((self.b.clusters.len() - before, rp.drop_cap, indent));
        self.drop_cap_w = w;
        // The letter hangs beside the text; lines flow at the indent `break_lines` adds.
        for c in self.b.clusters.iter_mut().skip(before) {
            c.adv = 0.0;
        }
        c.len_utf8()
    }

    /// The cluster for the special character `c` (a tab, a break or an object).
    fn special(&mut self, cx: &Cx, c: char, slot: Slot, (rc, props): (&Arc<ResolvedChar>, &CharProps)) {
        match c {
            '\t' => self.push(slot, ClKind::Tab, 0.0, 0.0),
            LINE_BREAK | '\r' => self.push(slot, ClKind::LineBreak, 0.0, 0.0),
            // Word ignores explicit page breaks in cells and text frames (`w:framePr`), preserving
            // their source offsets.
            PAGE_BREAK if cx.env.table.is_some() || cx.rp.frame.is_some() => self.push(slot, ClKind::Marker, 0.0, 0.0),
            PAGE_BREAK => self.push(slot, ClKind::PageBreak, 0.0, 0.0),
            COLUMN_BREAK => self.push(slot, ClKind::ColumnBreak, 0.0, 0.0),
            _ => {
                let k = self.obj_index;
                self.obj_index += 1;
                self.object(cx, k, slot, (rc, props));
            }
        }
    }

    /// The cluster for the object `k`.
    fn object(&mut self, cx: &Cx, k: usize, slot: Slot, (rc, props): (&Arc<ResolvedChar>, &CharProps)) {
        let Some(o) = cx.p.objects.get(k) else {
            self.bare_marker(slot);
            return;
        };
        match o {
            _ if o.is_drawing() => self.drawing(cx, (k, o), slot, rc.position),
            InlineObject::Field { .. } => self.field(cx, (k, o), slot, rc),
            InlineObject::NoteRef { kind, id, custom } => self.note_ref(cx, (*kind, *id, custom), slot, rc),
            InlineObject::Equation { linear, display, math } => self.equation(cx, k, slot, rc, (linear, *display, math)),
            // A note separator's line: a short one, or one across the column.
            _ if o.as_note_separator().is_some() => {
                let cont = o.as_note_separator() == Some(true);
                let maxw = (cx.env.width - cx.rp.indent_left.max(0.0) - cx.rp.indent_right.max(0.0)).max(1.0);
                self.push(slot, ClKind::Object(k), if cont { maxw } else { crate::NOTE_SEP_W.min(maxw) }, 0.0);
                self.note_seps.push(k);
            }
            InlineObject::Ruby { .. } => self.ruby(cx, o, slot, (rc, props)),
            InlineObject::Opaque { text, .. } => self.b.shape_atomic(text, slot.start, slot.end, rc),
            InlineObject::PositionalTab { align, relative_to, leader } => {
                self.push(slot, ClKind::Tab, 0.0, 0.0);
                self.ptabs.push((self.b.clusters.len() - 1, *align, *relative_to, *leader));
            }
            InlineObject::FieldEnd => {
                self.field_ends.push(self.b.clusters.len());
                self.bare_marker(slot);
            }
            _ => self.bare_marker(slot),
        }
    }

    fn bare_marker(&mut self, slot: Slot) {
        self.bare.push(slot.start..slot.end);
        self.push(slot, ClKind::Marker, 0.0, 0.0);
    }

    /// A picture, shape or text box: inline, as wide and high as it is; a floating one takes no room.
    /// An inline drawing: it stands on the baseline, raised or lowered by its run's position
    /// (`raise`, points, as Word moves an inline picture with `w:position`). Its cluster reaches
    /// `obj_h` above the baseline and `obj_d` below it (negative when raised clear of it; `obj_h`
    /// negative when lowered further than its height, drawn with its top on the baseline).
    fn drawing(&mut self, cx: &Cx, (k, o): (usize, &InlineObject), slot: Slot, raise: f32) {
        let env = cx.env;
        // A hidden one takes no room, and with no height its line doesn't draw it.
        if let Some((w, saved_h, float)) = o.frame()
            && float.wrap == wordcraft_doc::para::Wrap::Inline
            && !float.hidden
        {
            // A picture wider than the line keeps its size, as in Word: it runs past
            // the margin and the page edge clips it (in a text box, the box's edge: #2459).
            let maxw = (env.width - cx.rp.indent_left.max(0.0) - cx.rp.indent_right.max(0.0)).max(18.0);
            let fitted = env.fitted.iter().find(|(i, _)| *i == k).map(|(_, h)| *h);
            let h = fitted.unwrap_or(saved_h);
            // A horizontal rule takes its whole line; display draws it at its share. Measured for
            // a table column (an unbounded line) a share of its line asks for no width, following
            // the column rather than widening it; one of its own width asks for that.
            let w = match o {
                InlineObject::Shape { extra, .. } => match extra.hr {
                    Some(_) if env.width < crate::table::MEASURE_WIDE => maxw,
                    Some(hr) if hr.pct > 0.0 => 1.0,
                    _ => w,
                },
                _ => w,
            };
            // Word keeps the height in whole twips and drops the rest of the EMUs: 2007874 EMU
            // (3161.99tw) is drawn 158.05pt high, and only that has to fit above the bottom margin
            // (Word for Mac and Windows). Back to whole EMUs first: f32 points keep them to the EMU
            // for pictures up to a page high. A shape resized to fit its text keeps the height
            // layout gave it: no saved EMUs to drop.
            let h = if fitted.is_some() { h } else { (((h as f64 * 12_700.0).round() / 635.0).floor() / 20.0) as f32 };
            let (w, h) = (w.clamp(1.0, 4000.0), h.clamp(1.0, 4000.0));
            // The line makes room for effects (shadows) around the picture too, and
            // for a rotated one's bounds, as Word does.
            let [el, et, er, eb] = float.effect_extent();
            let (px, py) = float.line_pad(w, h, env.doc.settings.compat_mode >= wordcraft_doc::COMPAT_MODE_CURRENT);
            let tall = h + et + eb + 2.0 * py;
            // Lowered further than its height, its top stays on the baseline while the line
            // reaches as far down as the lowering (Word, measured: a 6 pt picture lowered 30 pt
            // makes a 30 pt line); `obj_h` is then negative. Word's positions run to 1584 pt.
            let raise = if raise.is_finite() { raise.clamp(-1584.0, 1584.0) } else { 0.0 };
            if matches!(o, InlineObject::Image { ole: Some(e), .. } if e.is_ole_object()) {
                self.ole_objects.push(self.b.clusters.len());
            }
            self.b.clusters.push(slot.cluster(ClKind::Object(k), w + el + er + 2.0 * px, (tall + raise, -raise)));
        } else {
            self.push(slot, ClKind::Object(k), 0.0, 0.0);
        }
    }

    /// A field: a legacy form field, its code in braces, or its result.
    fn field(&mut self, cx: &Cx, (k, o): (usize, &InlineObject), slot: Slot, rc: &Arc<ResolvedChar>) {
        let InlineObject::Field { instr, result, code, locked, code_paras, .. } = o else { return };
        let env = cx.env;
        let form = if env.field_codes != *code { None } else { o.legacy_form() };
        if form.is_some() {
            self.forms.push(slot.start);
        }
        if let Some(wordcraft_doc::legacy_form::LegacyForm::CheckBox { size, .. }) = form {
            self.check_box((k, slot), rc, size);
        } else if let Some(text) = form.as_ref().and_then(|f| f.shown_text()) {
            // A drop-down shows its selected entry, whatever result was saved.
            self.b.shape_atomic(text, slot.start, slot.end, rc);
        } else if env.field_codes != *code {
            // The code in braces on grey, like Word's field shading.
            let mut shaded = (**rc).clone();
            let grey = shaded.highlight.is_none() && shaded.shading.is_none();
            if grey {
                shaded.shading = Some(FIELD_SHADING);
            }
            self.fields.push((slot.start, grey));
            self.b.shape_atomic(&field_code_text(instr), slot.start, slot.end, &Arc::new(shaded));
        } else if let Some(moves) = crate::fields::advance_moves(instr) {
            // ADVANCE shows nothing: it moves the text after it, as the lines are broken.
            self.advances.push((self.b.clusters.len(), moves));
            self.bare_marker(slot);
        } else if *locked && crate::fields::field_name(instr) == "PAGEREF" {
            // A locked page reference keeps its result, as Word prints and exports it.
            self.b.shape_atomic(result, slot.start, slot.end, &linked(rc, instr));
        } else {
            self.fields.push((slot.start, false));
            self.field_result(cx, k, (instr, result, *locked, code_paras.as_deref()), slot, rc);
        }
    }

    /// Word draws a legacy check box as a square as tall as the text's line (its ascent and
    /// descent), scaled to an explicit size, and takes that much room on the line (see
    /// `display::check_box`).
    fn check_box(&mut self, (k, slot): (usize, Slot), rc: &Arc<ResolvedChar>, size: Option<f32>) {
        let (a, d) = self.b.styles.get(slot.style as usize).map_or((rc.size * 0.8, rc.size * 0.2), |s| (s.ascent, s.descent));
        let scale = size.map_or(1.0, |sz| sz / rc.size.max(0.5));
        let (a, d) = (a * scale, d * scale);
        self.b.clusters.push(slot.cluster(ClKind::Object(k), a + d, (a.max(0.01), d)));
        self.check_boxes.push(k);
    }

    fn field_result(
        &mut self,
        cx: &Cx,
        k: usize,
        (instr, result, locked, code_paras): (&str, &str, bool, Option<&wordcraft_doc::para::CodeParas>),
        slot: Slot,
        rc: &Arc<ResolvedChar>,
    ) {
        let (start, end) = (slot.start, slot.end);
        if let Some(code) = crate::barcode_draw::displaybarcode_code(instr) {
            self.barcode(k, code, slot, rc);
            return;
        }
        // An `\o` whose arguments hold switches (Combine Characters' `\s\up6(…)`, `\s\do2(…)`)
        // and no enclosure symbol is laid out as an equation, so the switches apply.
        let nested = || {
            use wordcraft_doc::eq::{EncloseShape, EqNode};
            matches!(wordcraft_doc::eq::parse_eq(instr), Some(EqNode::Overstrike { ref items, .. })
                if items.iter().any(|i| !matches!(i, EqNode::Text(_)))
                    && !items.iter().any(|i| matches!(i, EqNode::Text(t) if EncloseShape::from_symbol(t).is_some())))
        };
        match wordcraft_doc::eq::parse_overstrike(instr).filter(|_| !nested()) {
            Some(o) => overstrike(&mut self.b, &o, instr, start, end, rc, &mut self.enclosures),
            None if let Some(eq) = wordcraft_doc::eq::parse_eq(instr) => {
                super::eqfield::eq_field(&mut self.b, &eq, (start, end), rc, &mut self.enclosures, &mut self.rubies);
            }
            None => {
                let page = cx.env.fields.page_at(start);
                // A DOCPROPERTY named with a nested page number shows the property that page names.
                let (t, page_dep) =
                    match (!locked).then(|| crate::fields::doc_property_on_page(cx.env.doc, instr, code_paras, cx.env.fields, page)).flatten() {
                        Some(t) => (t, true),
                        None => shown_field_text_in(instr, result, locked, cx.env.fields, page, rc.lang.as_deref()),
                    };
                self.has_page_fields |= page_dep;
                // A SYMBOL field's character is already Unicode: a run in a symbol font must not
                // map it again as one of its own codes (© would become Symbol's 0xA9, ♥).
                if crate::fields::field_name(instr) == "SYMBOL" {
                    self.b.shape_atomic_unicode(&t, start, end, &linked(rc, instr));
                } else {
                    // A result longer than the line wraps at its own break opportunities. Measured
                    // for a table column (an unbounded line), every result is laid out in pieces,
                    // so AutoFit sees its words rather than one long one.
                    let room = if cx.env.width >= crate::table::MEASURE_WIDE {
                        0.0
                    } else {
                        (cx.env.width - cx.rp.indent_left.max(0.0) - cx.rp.indent_right.max(0.0)).max(1.0)
                    };
                    let first = self.b.clusters.len();
                    let pieces = self.b.shape_wrapping(&t, (start, end), &linked(rc, instr), room);
                    let squeeze = KeepDashed::of(&cx.env.doc.settings);
                    let rules = run_kinsoku(cx, rc);
                    let cs = rc.cs || rc.rtl;
                    if !pieces.is_empty() {
                        let opps = break_positions(&t, cx.rp, squeeze, |_| rules, |_| cs);
                        self.field_breaks.extend(pieces.into_iter().map(|(k, at)| (k, opps.contains(&at))));
                    }
                    if let Some(last) = self.b.clusters.len().checked_sub(1).filter(|&l| l >= first) {
                        let before = cx.p.text.get(..start).and_then(|s| s.chars().next_back());
                        let after = cx.p.text.get(end..).and_then(|s| s.chars().next());
                        let edge = |a: Option<char>, b: Option<char>| match (a, b) {
                            (Some(a), Some(b)) if a != OBJ && b != OBJ => {
                                Some(break_positions(&format!("{a}{b}"), cx.rp, squeeze, |_| rules, |_| cs).contains(&a.len_utf8()))
                            }
                            _ => None,
                        };
                        self.field_edges.push(FieldEdge {
                            first,
                            last,
                            before: edge(before, t.chars().next()),
                            after: edge(t.chars().next_back(), after),
                        });
                    }
                }
            }
        }
    }

    /// A DISPLAYBARCODE field: its symbol as one inline object of the symbol's box, standing on
    /// the baseline like a picture; or, when the code can't be drawn, Word's error text in bold.
    fn barcode(&mut self, k: usize, code: &str, slot: Slot, rc: &Arc<ResolvedChar>) {
        match crate::barcode_draw::barcode_symbol(code) {
            Ok(sym) => {
                let (w, h) = (sym.width_pt.clamp(1.0, 4000.0), sym.height_pt.clamp(1.0, 4000.0));
                self.b.clusters.push(slot.cluster(ClKind::Object(k), w, (h, 0.0)));
                self.barcodes.push((k, Arc::new(sym)));
            }
            Err(text) => {
                let mut bold = (**rc).clone();
                bold.bold = true;
                self.b.shape_atomic(text, slot.start, slot.end, &Arc::new(bold));
            }
        }
    }

    /// A footnote or endnote reference: its mark, raised.
    fn note_ref(&mut self, cx: &Cx, (kind, id, custom): (NoteKind, u32, &str), slot: Slot, rc: &Arc<ResolvedChar>) {
        let doc = cx.env.doc;
        let num = if custom.is_empty() {
            let fmt = match kind {
                NoteKind::Footnote => doc.settings.footnote_format,
                NoteKind::Endnote => doc.settings.endnote_format,
            };
            cx.env.fields.note_mark(id, fmt)
        } else {
            custom.into()
        };
        let mut sup = (**rc).clone();
        sup.vert_align = wordcraft_doc::props::VertAlign::Superscript;
        self.b.shape_atomic(&num, slot.start, slot.end, &Arc::new(sup));
        self.notes.push((self.b.clusters.len().saturating_sub(1), id));
    }

    fn equation(&mut self, cx: &Cx, k: usize, slot: Slot, rc: &Arc<ResolvedChar>, (linear, display, math): (&str, bool, &wordcraft_doc::math::Math)) {
        let avail = (cx.env.width - cx.rp.indent_left.max(0.0) - cx.rp.indent_right.max(0.0)).max(12.0);
        let ml = crate::math::layout_equation(math, linear, rc, display, avail, &cx.math_props, &mut self.eq_counter);
        // The line is at least as tall as the text around it.
        let (a, d) = self.b.styles.get(slot.style as usize).map(|s| (s.ascent, s.descent)).unwrap_or((0.0, 0.0));
        self.b.clusters.push(slot.cluster(ClKind::Object(k), ml.width, (ml.ascent.max(a).max(0.01), ml.descent.max(d))));
        if display {
            self.displays.push((self.b.clusters.len() - 1, math.jc));
        }
        self.maths.push((k, Arc::new(ml)));
    }

    fn ruby(&mut self, cx: &Cx, o: &InlineObject, slot: Slot, (rc, props): (&Arc<ResolvedChar>, &CharProps)) {
        let InlineObject::Ruby { base, ruby, align, size, raise, props: ruby_props, .. } = o else { return };
        let mut rr = (*cx.res.char(&props.clone().overlaid(ruby_props))).clone();
        let size = if size.is_finite() { size.clamp(1.0, 1584.0) } else { rc.size * 0.5 };
        (rr.size, rr.size_cs, rr.position) = (size, size, 0.0);
        rr.vert_align = wordcraft_doc::props::VertAlign::Baseline;
        let raise = if raise.is_finite() { raise.clamp(0.0, 1584.0) } else { rc.size };
        if let Some(r) = self.b.ruby(base, ruby, *align, raise, (slot.start, slot.end), (rc, &Arc::new(rr))) {
            self.rubies.push(r);
        }
    }
}

/// The text break opportunities and hyphenation points come from: the paragraph's as laid out.
/// Hidden text that is not shown and, without markup, tracked deletions are left out, so a space
/// or soft hyphen there is no place to break, and words are hyphenated as they read. An object
/// with nothing to show is left out too: its U+FFFC has the line-break class CB, but a bookmark
/// never moves a break.
struct BreakText<'a> {
    text: std::borrow::Cow<'a, str>,
    /// For each char of `text`, its end there and in the paragraph.
    ends: Vec<(usize, usize)>,
    skipped: bool,
}

impl<'a> BreakText<'a> {
    fn new(source: &'a str, mut skip: Vec<std::ops::Range<usize>>) -> Self {
        skip.sort_unstable_by_key(|range| range.start);
        let (text, ends) = break_text(source, &skip);
        BreakText { text, ends, skipped: !skip.is_empty() }
    }

    /// The offset in the paragraph of the offset `i` in the text.
    fn to_para(&self, i: usize) -> Option<usize> {
        if self.skipped { self.ends.binary_search_by_key(&i, |end| end.0).ok().and_then(|k| self.ends.get(k)).map(|end| end.1) } else { Some(i) }
    }
}

/// Run borders take their room (Word): a group of consecutive runs with equal borders, which
/// ECMA-376 17.3.2.4 draws as one box, gets the border's space plus line width before its first
/// character and after its last. Zero-width markers neither split nor end a group.
fn border_room_advances(b: &mut Builder) {
    let border_of = |styles: &[StyleRun], c: &Cluster| styles.get(c.style as usize).and_then(|st| st.rc.border).filter(|_| c.kind != ClKind::Marker);
    let shown: Vec<usize> = (0..b.clusters.len()).filter(|&k| b.clusters.get(k).is_some_and(|c| c.kind != ClKind::Marker)).collect();
    for (n, &k) in shown.iter().enumerate() {
        let Some(c) = b.clusters.get(k) else { continue };
        let border = border_of(&b.styles, c);
        let room = super::model::border_room(border.as_ref());
        if room <= 0.0 {
            continue;
        }
        let same = |j: Option<&usize>| j.and_then(|&j| b.clusters.get(j)).map(|o| border_of(&b.styles, o)) == Some(border);
        let first = n == 0 || !same(n.checked_sub(1).and_then(|p| shown.get(p)));
        let last = !same(shown.get(n + 1));
        let (g0, g1) = (c.g0 as usize, c.g1 as usize);
        if first {
            for g in b.glyphs.get_mut(g0..g1).into_iter().flatten() {
                g.dx += room;
            }
        }
        if let Some(c) = b.clusters.get_mut(k) {
            c.adv += room * (f32::from(u8::from(first)) + f32::from(u8::from(last)));
        }
    }
}

/// The kinsoku sets for text formatted `rc`.
fn run_kinsoku<'a>(cx: &Cx<'a>, rc: &ResolvedChar) -> crate::kinsoku::Rules<'a> {
    crate::kinsoku::Rules::for_lang(rc.lang_ea.as_deref(), &cx.env.doc.settings.kinsoku)
}

/// The slashes in a complex-script run (`w:cs`, or `w:rtl`), by their offset in the paragraph:
/// Word breaks around those as around Thai.
fn cs_slashes(clusters: &[Cluster], source: &str, styles: &[StyleRun]) -> std::collections::HashSet<usize> {
    clusters
        .iter()
        .filter(|c| source.get(c.start..c.end) == Some("/") && styles.get(c.style as usize).is_some_and(|s| s.rc.cs || s.rc.rtl))
        .map(|c| c.start)
        .collect()
}

/// Mark the clusters a line may break after.
/// `keep`: which dashes inside a word a line never ends after (see [`break_positions`]).
/// `anchor`: whether object `k` is a floating object (its cluster is its anchor).
/// `rules(i)`: the kinsoku sets for the character that ends at offset `i` of the paragraph.
/// `cs_slashes`: the paragraph offsets of the slashes in a complex-script run ([`cs_slashes`]).
fn mark_break_opportunities<'r>(
    clusters: &mut [Cluster],
    bt: &BreakText,
    rp: &ResolvedPara,
    keep: KeepDashed,
    anchor: impl Fn(usize) -> bool,
    rules: impl Fn(usize) -> crate::kinsoku::Rules<'r>,
    cs_slashes: &std::collections::HashSet<usize>,
) {
    let cs_slash = |i: usize| !cs_slashes.is_empty() && bt.to_para(i + 1).and_then(|end| end.checked_sub(1)).is_some_and(|s| cs_slashes.contains(&s));
    let at = |i: usize| {
        let end = bt.text.get(i..).and_then(|t| t.chars().next()).map_or(i, |c| i + c.len_utf8());
        bt.to_para(end).map_or(crate::kinsoku::Rules::JAPANESE, &rules)
    };
    let opps: std::collections::HashSet<usize> =
        break_positions(&bt.text, rp, keep, at, cs_slash).into_iter().filter_map(|i| bt.to_para(i)).collect();
    for c in clusters.iter_mut() {
        c.break_after = opps.contains(&c.end) || matches!(c.kind, ClKind::Object(_) | ClKind::Tab);
    }
    glue_objects_across(clusters, anchor);
}

/// An inline object that takes room on the line (an inline picture, equation, legacy form check
/// box or inline shape) is a character of the word it touches: Word keeps it and the text right
/// after it (no space between) on one line. Zero-size objects (hidden pictures, empty separators)
/// keep their break; floating objects' anchors are below.
///
/// Touching sized objects (only markers between them) go with that word as one unit, as in Word:
/// `glue` is where the run of sized objects starts while only objects and markers follow it;
/// markers between them and the text keep no break either. Inside the run the line never breaks,
/// whatever ends it (a space, a tab, the paragraph end); only a run wider than the line is split,
/// at the last object that fits, as a long word is.
#[cfg(test)]
pub(crate) fn glue_objects(clusters: &mut [Cluster]) {
    glue_objects_across(clusters, |_| false);
}

/// The glue above, where `anchor(k)` tells the objects that are floating (a text box or picture
/// wrapped other than in line with text): their zero-size cluster is the object's anchor, which
/// takes no part in a run of touching objects. A run goes on across it as across a marker, and an
/// anchor right before a run (only markers and anchors between) keeps no break: it stays on the
/// line of the run's first object, which Word never leaves for a line of its own (Word-measured:
/// a top-and-bottom box anchored before a 40 pt and a 544 pt picture in a 468 pt column stays on
/// the first picture's line, the paragraph no taller than without the box).
fn glue_objects_across(clusters: &mut [Cluster], anchor: impl Fn(usize) -> bool) {
    let mut glue: Option<usize> = None;
    // Where the anchors (and markers) right before the current cluster start.
    let mut anchors: Option<usize> = None;
    for i in 0..clusters.len() {
        let Some(kind) = clusters.get(i).map(|c| (c.kind, c.adv > 0.0 || c.obj_h > 0.0)) else { break };
        match kind {
            (ClKind::Marker, _) => {}
            (ClKind::Object(k), false) if anchor(k) => {
                anchors = anchors.or(Some(i));
                continue;
            }
            (ClKind::Text, _) => {
                for c in glue.and_then(|g| clusters.get_mut(g..i)).into_iter().flatten() {
                    c.break_after = false;
                }
                glue = None;
            }
            // Touching sized objects never part, whatever ends the run: the line breaks only
            // after its last object (or inside it when the run alone is wider than the line).
            (ClKind::Object(_), true) => {
                for c in glue.or(anchors).and_then(|g| clusters.get_mut(g..i)).into_iter().flatten() {
                    c.break_after = false;
                }
                glue = glue.or(Some(i));
            }
            _ => glue = None,
        }
        if kind.0 != ClKind::Marker {
            anchors = None;
        }
    }
}

/// The list label, shaped; none on a paragraph containing only a page break: Word hides it there.
/// The list counter has already advanced, so the following item keeps its number.
fn list_label(cx: &Cx, b: &mut Builder, mark_style: u32) -> Option<Label> {
    let (p, rp) = (cx.p, cx.rp);
    let break_only =
        b.clusters.iter().any(|c| c.kind == ClKind::PageBreak) && b.clusters.iter().all(|c| matches!(c.kind, ClKind::PageBreak | ClKind::Marker));
    let (text, lvl) = cx.env.label.as_ref().filter(|_| !break_only)?;
    let rc = label_char(&cx.res.char(&p.mark.clone().overlaid(&lvl.chr)), &lvl.chr);
    // A bullet no installed font can draw would come from whatever icon font has its
    // private-use code (Font Awesome's Twitter logo at U+F081, #1683): it shows the level's
    // default bullet instead.
    let fixed = undrawable_bullet(text, lvl, &rc)
        .then(|| wordcraft_doc::numbering::default_bullet(usize::from(rp.numbering.map_or(0, |n| n.level))).to_string());
    let text: &str = fixed.as_deref().unwrap_or(text);
    if let Some(size) = lvl.picture.as_ref().and_then(|pic| picture_bullet_size(cx.env.doc, pic, rc.size)) {
        return Some(picture_label(b, &rc, lvl, size, mark_style));
    }
    // A Symbol/Wingdings bullet (U+F0B7…) is drawn as its Unicode equivalent when the font
    // isn't installed (shaping maps it); the label's text reads as that character too.
    let shown = |t: &str| -> String { wordcraft_doc::symbol_fonts::map_text(&rc.font, t) };
    let cl = shape_label(b, text, &rc, rp.bidi);
    let mut glyphs = Vec::new();
    let mut runs: Vec<LabelRun> = Vec::new();
    let mut ascent = 0.0f32;
    let mut x = 0.0;
    let mut style = mark_style;
    for c in &cl.clusters {
        style = c.style;
        if let Some(st) = b.styles.get(style as usize) {
            ascent = ascent.max(st.ascent + st.shift.max(0.0));
        }
        let g0 = glyphs.len();
        for g in cl.glyphs.get(c.g0 as usize..c.g1 as usize).into_iter().flatten() {
            glyphs.push(Glyph { dx: g.dx + x, ..*g });
        }
        // A label in an All Caps paragraph reads as the capitals drawn (#1473).
        let chars: String = shown(text.get(c.start..c.end).unwrap_or("")).chars().map(|ch| caps_char(&rc, ch)).collect();
        match runs.last_mut() {
            Some(r) if r.style == c.style => {
                r.glyphs.end = glyphs.len();
                r.text.push_str(&chars);
            }
            _ => runs.push(LabelRun { style: c.style, glyphs: g0..glyphs.len(), text: chars }),
        }
        x += c.adv;
    }
    Some(Label { text: shown(text), ascent, style, glyphs, runs, x: 0.0, width: x, picture: None })
}

/// How tall Word draws a picture bullet against its label font's size: measured in Word's own
/// PDFs, an 18 pt bullet is drawn about 15.3 pt tall, a 12 pt one about 10.2 pt, whatever the
/// picture's own size.
const PICTURE_BULLET_HEIGHT: f32 = 0.85;

/// The size a picture bullet is drawn at for a label font of `font_size` points: tall in
/// proportion to the font, as wide as its pixels' shape gives. `None` when the picture can't be
/// read (missing, not a picture, no size), so the character bullet shows instead.
fn picture_bullet_size(doc: &wordcraft_doc::Document, pic: &wordcraft_doc::numbering::PictureBullet, font_size: f32) -> Option<(f32, f32)> {
    let bytes = doc.media.get(&pic.media)?;
    let (pw, ph) = if wordcraft_metafile::is_metafile(bytes) {
        let m = wordcraft_metafile::parse(bytes).ok().filter(wordcraft_metafile::Picture::has_size)?;
        (m.width, m.height)
    } else {
        let p = wordcraft_geom::picture::probe(bytes).ok().filter(|p| p.fits(wordcraft_geom::MAX_DECODED_BYTES))?;
        (p.width as f32, p.height as f32)
    };
    let h = (font_size * PICTURE_BULLET_HEIGHT).clamp(0.0, 1584.0);
    let aspect = pw / ph;
    (aspect.is_finite() && aspect > 0.0 && h > 0.0).then(|| (wordcraft_geom::finite((h * aspect).min(1584.0)), h))
}

/// A list label that shows the level's picture bullet (`size`, from [`picture_bullet_size`])
/// instead of its characters; its style is the bullet character's, so the suffix space and
/// decorations measure as they would for the character.
fn picture_label(b: &mut Builder, rc: &Arc<ResolvedChar>, lvl: &wordcraft_doc::numbering::Level, (w, h): (f32, f32), mark_style: u32) -> Label {
    let cl = shape_label(b, " ", rc, false);
    let style = cl.clusters.first().map_or(mark_style, |c| c.style);
    let ascent = b.styles.get(style as usize).map_or(0.0, |st| st.ascent + st.shift.max(0.0)).max(h);
    let media = lvl.picture.as_ref().map(|p| p.media.clone()).unwrap_or_default();
    Label {
        text: lvl.text.clone(),
        ascent,
        style,
        glyphs: Vec::new(),
        runs: vec![LabelRun { style, glyphs: 0..0, text: String::new() }],
        x: 0.0,
        width: w,
        picture: Some(LabelPicture { media, w, h }),
    }
}

/// A list number's resolved formatting: the paragraph mark's (direct, style, character style)
/// with the level's laid over it, except that its underline and shading come from the level
/// alone and it is never small caps, as Word draws it.
fn label_char(rc: &Arc<ResolvedChar>, level: &CharProps) -> Arc<ResolvedChar> {
    let underline = level.underline.unwrap_or(wordcraft_doc::props::Underline::None);
    if rc.underline == underline
        && rc.underline_color == level.underline_color
        && rc.shading == level.shading.and_then(wordcraft_doc::props::Shade::rgb)
        && !rc.small_caps
        && rc.kern == 0.0
    {
        return rc.clone();
    }
    let mut r = ResolvedChar::clone(rc);
    r.underline = underline;
    r.underline_color = level.underline_color;
    r.shading = level.shading.and_then(wordcraft_doc::props::Shade::rgb);
    r.small_caps = false;
    // Word never kerns a list number, whatever the kerning of the paragraph mark or the level
    // (measured in Word for Mac: "11)" in Times New Roman with kerning on is 16 pt wide, not
    // the 15.55 pt of the kerned "11", so it passes a 312-twip hanging indent and the text goes on
    // to the next tab stop).
    r.kern = 0.0;
    Arc::new(r)
}

/// A label's clusters (in visual order) and the glyphs they index, shaped and taken back out of
/// the builder.
struct LabelShape {
    clusters: Vec<Cluster>,
    glyphs: Vec<Glyph>,
}

/// Shape a label's `text`. A right-to-left paragraph's label reads right to left too ("1." shows
/// as ".1"), and its brackets are mirrored (UAX #9 L4), which the shaper does for the runs the
/// levels report as right to left ("(" drawn as ")"), so "(1)" reads "(1)" and not ")1(".
fn shape_label(b: &mut Builder, text: &str, rc: &Arc<ResolvedChar>, bidi: bool) -> LabelShape {
    let lv = if bidi { bidi_levels(text, true) } else { Vec::new() };
    let before_c = b.clusters.len();
    let before_g = b.glyphs.len();
    b.shape_with(text, 0, rc, None, if lv.is_empty() { Dir::Guess } else { Dir::Own(&lv) });
    let mut clusters: Vec<Cluster> = b.clusters.drain(before_c..).collect();
    if !lv.is_empty() {
        let cl_lv: Vec<u8> = clusters.iter().map(|c| lv.get(c.start).copied().unwrap_or(1)).collect();
        let order = visual_order(&cl_lv);
        clusters = order.iter().filter_map(|&i| clusters.get(i).cloned()).collect();
    }
    // The clusters index glyphs by position in the builder: keep the label's, with them rebased.
    let glyphs: Vec<Glyph> = b.glyphs.get(before_g..).map(<[Glyph]>::to_vec).unwrap_or_default();
    for c in &mut clusters {
        c.g0 = c.g0.saturating_sub(before_g as u32);
        c.g1 = c.g1.saturating_sub(before_g as u32);
    }
    b.glyphs.truncate(before_g);
    LabelShape { clusters, glyphs }
}

/// Where the paragraph's graphemes would be split by the shaping: shaping happens separately per
/// font/style segment. Segment-local grapheme starts can therefore land inside a paragraph
/// grapheme (e.g. an emoji whose components use different fallback faces). The drawing segments
/// are retained and only those illegal edit stops recorded.
fn joined_cluster_starts(p: &Paragraph, clusters: &[Cluster]) -> Vec<usize> {
    if p.text.is_ascii() {
        return Vec::new();
    }
    let boundaries = wordcraft_doc::cluster::cluster_starts(&p.text);
    let mut joined: Vec<usize> =
        clusters.iter().filter_map(|c| (c.start < p.text.len() && boundaries.binary_search(&c.start).is_err()).then_some(c.start)).collect();
    joined.sort_unstable();
    joined.dedup();
    joined
}

/// The paragraph's text without the runs left out of the layout, if it has letters that join their
/// neighbours: a letter joins the next one on the page, across a change of formatting and past
/// text that isn't shown (#4093). `None` for every other paragraph, which don't need it.
fn shown_text(cx: &Cx) -> Option<String> {
    let text = &cx.p.text;
    if text.is_ascii() || !text.chars().any(wordcraft_fonts::joins_cursively) {
        return None;
    }
    let mut shown = String::with_capacity(text.len());
    for (range, props) in cx.p.run_ranges() {
        let rc = cx.res.char(props);
        if !left_out(cx.env.doc, &rc, cx.env.show_hidden, cx.env.hide_deleted)
            && let Some(run) = text.get(range)
        {
            shown.push_str(run);
        }
    }
    Some(shown)
}

/// Each run's end byte and the installed East Asian font (`w:eastAsiaTheme` over `w:eastAsia`)
/// it resolves to, `None` when none is resolved or it isn't installed. Empty when `wanted` is
/// false or the text is ASCII, which has no East Asian characters to look the fonts up for.
fn installed_east_asian_fonts(cx: &Cx, wanted: bool) -> Vec<(usize, Option<wordcraft_fonts::FaceRef>)> {
    if !wanted || cx.p.text.is_ascii() {
        return Vec::new();
    }
    cx.p.run_ranges()
        .map(|(range, props)| {
            let rc = cx.res.char(props);
            let face = super::chars::east_asian_font(cx.env.doc, &rc).map(|f| wordcraft_fonts::word::resolve(f, rc.bold, rc.italic));
            (range.end, face.filter(|r| !r.substituted).map(|r| r.face))
        })
        .collect()
}

/// Where a field's shown result begins and ends among the clusters, and whether a line may break
/// on either side of it (`None`: an object or the paragraph's edge is there).
struct FieldEdge {
    first: usize,
    last: usize,
    before: Option<bool>,
    after: Option<bool>,
}

/// How much narrower than its cell's text width Word fits a paragraph of a cell set to Fit text
/// (21 twips; measured for 108-216 pt cells with and without cell margins).
const CELL_FIT_SLACK: f32 = 1.05;

/// Lay out one paragraph.
pub fn layout_para(p: &Paragraph, env: &ParaEnv) -> ParaLayout {
    layout_para_with_styles(p, env, &wordcraft_doc::resolve::StyleResolver::linear(&env.doc.styles))
}

/// [`layout_para`] with the style lookups of one layout pass.
pub(crate) fn layout_para_with_styles(p: &Paragraph, env: &ParaEnv, styles: &wordcraft_doc::resolve::StyleResolver<'_>) -> ParaLayout {
    #[cfg(test)]
    crate::test_fonts();
    let doc = env.doc;
    let rp = paragraph_props(p, env, styles);
    let res = Resolver {
        styles,
        style: p.props.style.as_deref(),
        table: env.table.map(|t| &t.chr),
        draft_font: env.draft_font,
        text_spacing: env.text_spacing,
    };
    let levels = bidi_levels(&p.text, rp.bidi);
    let b = Builder {
        env,
        styles: Vec::new(),
        style_index: Default::default(),
        glyphs: Vec::new(),
        clusters: Vec::new(),
        levels,
        shown: Vec::new(),
        faces: Vec::new(),
        force_face: None,
        substituted: Vec::new(),
        boxes: Vec::new(),
        unicode_text: false,
    };
    let mut cx =
        Cx { p, env, rp: &rp, res, math_props: doc.settings.math.clone().unwrap_or_default(), drop_first: drop_cap_char(p, &rp), shown: None };
    cx.shown = shown_text(&cx);
    let mut sh = Shaped::new(b, env.eq_number);
    let mark_rc = cx.res.char(&p.mark);
    let mark_style = sh.b.style(&mark_rc, None, false);
    for (range, props) in p.run_ranges() {
        sh.run(&cx, range, props);
    }
    let run_ends: Vec<usize> = p.run_ranges().map(|(range, _)| range.end).collect();
    sh.b.fit_text(&run_ends);
    {
        let sizes: Vec<f32> = sh.b.styles.iter().map(|st| st.size).collect();
        super::lines::halve_adjacent_closing_marks(&mut sh.b.clusters, &p.text, |s| sizes.get(s as usize).copied());
    }
    if rp.snap_to_grid {
        snap_chars(&mut sh.b, &p.text, &env.grid);
    }
    widen_balanced_spaces(&mut sh.b, &p.text);
    // Text snapping to every cell of a character grid (`snapToChars`) keeps to its cells. On a
    // `linesAndChars` grid Word keeps the automatic space, as on a line grid (#6584).
    let auto_space = if rp.snap_to_grid && env.grid.snap_all && env.grid.chars.is_some() {
        Vec::new()
    } else {
        let ea = installed_east_asian_fonts(&cx, rp.auto_space_de || rp.auto_space_dn);
        // Runs come in order, so their ends rise: the run holding `at` is a binary search away.
        let ea_lacks = |at: usize, c: char| {
            ea.get(ea.partition_point(|(end, _)| *end <= at)).and_then(|(_, face)| *face).is_some_and(|f: wordcraft_fonts::FaceRef| !f.covers(c))
        };
        auto_space(&mut sh.b, &p.text, rp.auto_space_de, rp.auto_space_dn, ea_lacks)
    };
    border_room_advances(&mut sh.b);
    // A table cell set to Fit text: each paragraph on one line 21 twips short of the cell's text
    // width (Word-measured).
    if env.fit_cell {
        sh.b.fit_para(env.width - CELL_FIT_SLACK);
    }
    let mut skip = sh.left.clone();
    skip.extend(sh.bare.iter().cloned());
    let bt = BreakText::new(&p.text, skip);
    // Below compatibility mode 15 with Compress punctuation, and in documents opened from RTF,
    // Word keeps hyphenated and dashed words whole (the same documents squeeze their spaces).
    let anchor = |k: usize| p.objects.get(k).and_then(InlineObject::frame).is_some_and(|(_, _, f)| f.wrap != wordcraft_doc::para::Wrap::Inline);
    // Kinsoku follows each character's East Asian language and the document's settings.
    let spans: Vec<(usize, usize, u32)> = sh.b.clusters.iter().map(|c| (c.start, c.end, c.style)).collect();
    let langs: Vec<Option<std::sync::Arc<str>>> = sh.b.styles.iter().map(|st| st.langs.east_asian.clone()).collect();
    let kinsoku_rules = |end: usize| {
        let k = spans.partition_point(|&(_, e, _)| e < end);
        let lang = spans
            .get(k..)
            .and_then(|rest| rest.iter().take(8).find(|&&(s, e, _)| s < end && e >= end))
            .and_then(|&(_, _, st)| langs.get(st as usize))
            .and_then(|l| l.as_deref());
        crate::kinsoku::Rules::for_lang(lang, &doc.settings.kinsoku)
    };
    let slashes = cs_slashes(&sh.b.clusters, &p.text, &sh.b.styles);
    mark_break_opportunities(&mut sh.b.clusters, &bt, &rp, KeepDashed::of(&doc.settings), anchor, kinsoku_rules, &slashes);
    // Inside a wrapping field result the line breaks where the result's own text may.
    for &(k, brk) in &sh.field_breaks {
        if let Some(c) = sh.b.clusters.get_mut(k) {
            c.break_after = brk;
        }
    }
    // A field's begin and end are no break opportunities of their own (Word): text touching the
    // result is one word with it, and the line breaks there only where the two texts would.
    for e in &sh.field_edges {
        if let (Some(brk), Some(k)) = (e.before, e.first.checked_sub(1))
            && let Some(c) = sh.b.clusters.get_mut(k)
        {
            c.break_after = brk;
        }
        if let (Some(brk), Some(c)) = (e.after, sh.b.clusters.get_mut(e.last)) {
            c.break_after = brk;
        }
    }
    let label = list_label(&cx, &mut sh.b, mark_style);
    let joined_cluster_starts = joined_cluster_starts(p, &sh.b.clusters);
    let Shaped {
        b,
        has_page_fields,
        notes,
        drop_cap,
        drop_cap_w,
        maths,
        check_boxes,
        barcodes,
        forms,
        fields,
        note_seps,
        enclosures,
        rubies,
        displays,
        ptabs,
        field_ends,
        ole_objects,
        advances,
        left,
        runs,
        ..
    } = sh;
    let mut pl = ParaLayout {
        rp,
        substituted: b.substituted,
        styles: b.styles,
        mark_style,
        glyphs: b.glyphs,
        clusters: b.clusters,
        faces: b.faces,
        shown: b.shown,
        lines: Vec::new(),
        label,
        height: 0.0,
        col_width: env.width,
        text_len: p.text.len(),
        joined_cluster_starts,
        has_page_fields,
        notes,
        issues: env
            .proofing
            .map(|o| {
                proof_issues(
                    p,
                    &runs,
                    &o,
                    env.typing_word,
                    p.props.numbering.or_else(|| styles.resolve_para(&p.props).numbering).is_some_and(|n| n.num != 0),
                )
            })
            .unwrap_or_default(),
        drop_cap,
        hyph_after: Vec::new(),
        no_line_start: Vec::new(),
        kashida_after: Vec::new(),
        east_asian: Vec::new(),
        bidi_levels: b.levels,
        drop_cap_w,
        box_parts: Vec::new(),
        gone: false,
        maths,
        check_boxes,
        barcodes,
        forms,
        fields,
        note_seps,
        rubies,
        displays,
        ptabs,
        field_ends,
        ole_objects,
        advances,
        left_out: Vec::new(),
        enclosures,
        auto_space,
        anchor: false,
    };
    pl.forms.sort_unstable();
    pl.forms.dedup();
    pl.fields.sort_unstable();
    pl.fields.dedup_by_key(|f| f.0);
    // Missing symbol-font codes draw their box, where the cluster shaped for it is still there.
    let boxes = b
        .boxes
        .into_iter()
        .filter(|(k, start, end, _)| pl.clusters.get(*k).is_some_and(|c| c.start == *start && c.end == *end && c.kind == ClKind::Text));
    pl.enclosures.extend(boxes.map(|(k, _, _, e)| (k, e)));
    let auto = env.doc.settings.auto_hyphenation && !pl.rp.suppress_hyphens;
    pl.hyph_after = hyphenation_points(&bt.text, |i| bt.to_para(i), &pl, auto, env.doc.settings.hyphenate_caps, &runs);
    // A paragraph whose text and mark are all a deletion the layout leaves out (a deleted
    // paragraph in the final text, or moved-away text marked Hidden) is gone: it takes no room.
    // So is one whose mark is hidden and whose text is empty or hidden too: Word shows nothing of
    // it, not even its list number, though the number is counted (#3982).
    let mark_left_out = env.hide_deleted.leaves_out(doc, mark_rc.ins, mark_rc.del) || (mark_rc.hidden && !env.show_hidden);
    // Zero-width markers (bookmarks, comment and permission ranges) don't count: a deleted
    // heading keeps its bookmark, and takes no room all the same.
    let gone = mark_left_out && nothing_shown(p, &left);
    pl.left_out = left;
    keep_graphemes_whole(&mut pl);
    if env.show_optional_hyphens {
        show_optional_hyphens(&mut pl, &p.text);
    }
    glue_note_marks(&mut pl);
    if pl.rp.align == wordcraft_doc::props::Align::Justify && pl.rp.kashida.is_some() {
        pl.kashida_after = super::kashida::kashida_points(&p.text, &pl.clusters);
    }
    if pl.rp.align == wordcraft_doc::props::Align::Justify && !(pl.rp.snap_to_grid && env.grid.chars.is_some()) {
        pl.east_asian = east_asian_clusters(&p.text, &pl.clusters);
    }
    break_lines(&mut pl, &p.text, env, mark_style, env.label.as_ref().map(|(_, l)| l), crate::flow::opens_with_break(p));
    if gone {
        collapse(&mut pl);
    }
    pl
}

/// Whether nothing of `p` is shown but zero-width markers: every character is in a range of
/// `left` (sorted, apart) or is a bookmark, comment or permission range mark.
fn nothing_shown(p: &Paragraph, left: &[std::ops::Range<usize>]) -> bool {
    let mut ranges = left.iter().peekable();
    let mut obj = 0usize;
    for (i, c) in p.text.char_indices() {
        let o = if c == OBJ {
            let o = p.objects.get(obj);
            obj = obj.saturating_add(1);
            o
        } else {
            None
        };
        while ranges.peek().is_some_and(|r| r.end <= i) {
            ranges.next();
        }
        if ranges.peek().is_some_and(|r| r.start <= i) {
            continue;
        }
        let marker = o.is_some_and(|o| {
            matches!(
                o,
                InlineObject::BookmarkStart { .. }
                    | InlineObject::BookmarkEnd { .. }
                    | InlineObject::CommentStart { .. }
                    | InlineObject::CommentEnd { .. }
                    | InlineObject::PermStart { .. }
                    | InlineObject::PermEnd { .. }
            )
        });
        if !marker {
            return false;
        }
    }
    true
}

/// Neither ordinary nor hyphenated wrapping may split a drawing group inside a grapheme.
/// Optional hyphens shown (File › Options › Display, or Show/Hide ¶): each soft hyphen's
/// zero-width marker becomes a text cluster as wide as ¬ in its run's font and size, with no
/// glyphs of its own (the display draws ¬ there as a formatting mark). A line may end after it
/// as after any break opportunity, and no `-` is added there: the ¬ already stands at the end.
fn show_optional_hyphens(pl: &mut ParaLayout, text: &str) {
    let mut widths: Vec<(u32, f32)> = Vec::new();
    let mut shown: Vec<(usize, f32)> = Vec::new();
    for (k, c) in pl.clusters.iter().enumerate() {
        if c.kind != ClKind::Marker || text.get(c.start..c.end) != Some("\u{ad}") {
            continue;
        }
        let w = match widths.iter().find(|w| w.0 == c.style) {
            Some(w) => w.1,
            None => {
                let w = pl.styles.get(c.style as usize).map_or(0.0, |st| {
                    let adv = wordcraft_fonts::shape(&st.face, "\u{ac}", &[], |ch| ch).first().map_or(0, |g| g.x_advance);
                    adv as f32 * st.size / st.face.upem.max(1.0) as f32 * st.rc.scale / 100.0
                });
                let w = if w.is_finite() { w.max(0.0) } else { 0.0 };
                widths.push((c.style, w));
                w
            }
        };
        shown.push((k, w));
    }
    for &(k, w) in &shown {
        if let Some(c) = pl.clusters.get_mut(k) {
            c.kind = ClKind::Text;
            c.adv = w;
            c.g1 = c.g0;
            c.break_after = true;
        }
    }
    pl.hyph_after.retain(|&k| shown.binary_search_by_key(&(k as usize), |s| s.0).is_err());
}

fn keep_graphemes_whole(pl: &mut ParaLayout) {
    for c in &mut pl.clusters {
        c.break_after &= pl.joined_cluster_starts.binary_search(&c.end).is_err();
    }
    pl.hyph_after.retain(|&k| pl.clusters.get(k as usize).is_some_and(|c| pl.joined_cluster_starts.binary_search(&c.end).is_err()));
    for k in pl.hyph_after.clone() {
        if let Some(c) = pl.clusters.get_mut(k as usize) {
            c.break_after = true;
        }
    }
}

/// A footnote or endnote mark stays with what it follows and with what follows it: "end.¹" never
/// leaves "¹" to start the next line, as the #5402 report shows Word doing, and "ash-¹" doesn't
/// break at the hyphen. "¹," keeps its comma too; that side hasn't been checked in Word. Only a space, a tab or a manual break beside a mark is a place to
/// break. Applied to the clusters after every other source of break opportunities (UAX #14,
/// objects, hyphenation, whole graphemes), so none of them can bring a break back. Clusters that
/// take no room (a bookmark, a hidden mark or hidden text) are looked through, and a hidden mark
/// glues nothing. The clusters it glues are also kept from starting a line when a word too long
/// for the line is split (`no_line_start`).
fn glue_note_marks(pl: &mut ParaLayout) {
    if pl.notes.is_empty() {
        return;
    }
    let breaks = |c: &Cluster| matches!(c.kind, ClKind::Space | ClKind::Tab | ClKind::LineBreak | ClKind::PageBreak | ClKind::ColumnBreak);
    let n = pl.clusters.len();
    let mut glued: Vec<u32> = Vec::new();
    for &(m, _) in &pl.notes {
        if !pl.clusters.get(m).is_some_and(takes_room) {
            continue;
        }
        // Before: no line starts between the cluster the mark follows and the mark.
        let before = (0..m).rev().find(|&k| pl.clusters.get(k).is_some_and(takes_room));
        if let Some(k) = before.filter(|&k| pl.clusters.get(k).is_some_and(|c| !breaks(c))) {
            glued.extend((k + 1..=m).filter_map(|i| u32::try_from(i).ok()));
        }
        // After: none between the mark and the cluster that follows it.
        let after = (m + 1..n).find(|&k| pl.clusters.get(k).is_some_and(takes_room));
        if let Some(k) = after.filter(|&k| pl.clusters.get(k).is_some_and(|c| !breaks(c))) {
            glued.extend((m + 1..=k).filter_map(|i| u32::try_from(i).ok()));
        }
    }
    glued.sort_unstable();
    glued.dedup();
    for &k in &glued {
        if let Some(c) = (k as usize).checked_sub(1).and_then(|i| pl.clusters.get_mut(i)) {
            c.break_after = false;
        }
    }
    pl.hyph_after.retain(|h| glued.binary_search(&h.saturating_add(1)).is_err());
    pl.no_line_start = glued;
}

/// The width of the word that starts at each cluster: the clusters up to the first break
/// opportunity that isn't a hyphenation point, their advance, spaces aside.
///
/// The word is the same set the scan this replaces gathered, which stopped at that first
/// opportunity rather than running on to the end of the paragraph.
///
/// Every word is measured once, before the line is broken, so a word that has to be measured
/// again — it doesn't fit the span beside a floating object, so it moves on to the next row —
/// costs a lookup rather than another pass over it (#18, #3412).
///
/// The width is the sum of the advances, the negative ones included: a font that pulls a glyph
/// back takes the width off again, so a word whose advances alternate is measured by that sum
/// and not by how wide it gets on the way. The sum is taken over the whole word for that
/// reason, and the words after a break are left out of it: they are words of their own.
///
/// The sum is added up from the word's end rather than its start, which is the same number in
/// all but the last bits of a float: the sum a float holds depends on the order it is added in,
/// and the two differ by far less than the tenth of a point the comparison that uses the width
/// allows.
pub(crate) fn word_widths(clusters: &[Cluster], hyph_after: &[u32]) -> Vec<f32> {
    let n = clusters.len();
    let mut width = vec![0.0f32; n + 1];
    for k in (0..n).rev() {
        let c = &clusters[k];
        let adv = if c.kind == ClKind::Space { 0.0 } else { c.adv };
        // The word ends at a break opportunity. A hyphenation point isn't one: the break there
        // is optional, so the word runs on to the next.
        width[k] = if c.break_after && hyph_after.binary_search(&(k as u32)).is_err() { adv } else { adv + width[k + 1] };
    }
    width
}

/// Lays a paragraph out as nothing: no height, no spacing, no label, its lines (kept for the
/// caret and hit testing) all at its top with no height.
fn collapse(pl: &mut ParaLayout) {
    for l in &mut pl.lines {
        l.top = 0.0;
        l.height = 0.0;
        l.baseline = 0.0;
    }
    pl.height = 0.0;
    pl.rp.space_before = 0.0;
    pl.rp.space_after = 0.0;
    pl.label = None;
    // It draws nothing, so no font it asks for is shown in another (its label was shaped).
    pl.substituted.clear();
    // Its shading and borders would be drawn across the page at no height.
    pl.rp.shading = None;
    pl.rp.borders = None;
    pl.gone = true;
}

fn break_text<'a>(source: &'a str, skip: &[std::ops::Range<usize>]) -> (std::borrow::Cow<'a, str>, Vec<(usize, usize)>) {
    // The text and, for each char of it, its end there and in the paragraph.
    if skip.is_empty() {
        (source.into(), Vec::new())
    } else {
        let (mut text, mut ends) = (String::new(), Vec::new());
        let mut next = skip.iter().peekable();
        for (i, c) in source.char_indices() {
            // `skip` is in order: skip the ranges that end here, then is `i` in the next one?
            while next.next_if(|r| r.end <= i).is_some() {}
            if next.peek().is_some_and(|r| r.start <= i) {
                continue;
            }
            text.push(c);
            ends.push((text.len(), i + c.len_utf8()));
        }
        (text.into(), ends)
    }
}

/// A character that continues a word or a path segment after a slash: a letter, a digit or `_`.
fn word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Which dashes inside a word a line never ends after.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeepDashed {
    /// Break after every dash as usual.
    Off,
    /// No break after a hyphen-minus, an en dash or an em dash inside a word.
    All,
    /// As `All`, but the line may still end after an en dash (compatibility mode 14).
    NotEnDash,
}

impl KeepDashed {
    /// Where the space squeeze applies (`Settings::squeezes_like_rtf`), Word keeps dashed words
    /// whole; outside RTF, mode 14 and later still break after an en dash.
    fn of(settings: &wordcraft_doc::Settings) -> Self {
        if !settings.squeezes_like_rtf() {
            Self::Off
        } else if !settings.rtf_justification && settings.compat_mode >= 14 {
            Self::NotEnDash
        } else {
            Self::All
        }
    }

    /// Is `c` a dash this keeps a line from ending after, inside a word?
    fn keeps(self, c: char) -> bool {
        match self {
            Self::Off => false,
            Self::All => matches!(c, '-' | '\u{2013}' | '\u{2014}'),
            Self::NotEnDash => matches!(c, '-' | '\u{2014}'),
        }
    }
}

/// Where a line may break in `text`. With `keep` on, never before or after a hyphen-minus (U+002D)
/// or an em dash (U+2014) inside a word (no whitespace on either side), nor an en dash (U+2013)
/// unless `keep` is [`KeepDashed::NotEnDash`]: Word moves the whole word to the next line, whatever
/// is around the dash (letters, digits, punctuation, another hyphen, a quotation mark). A word
/// longer than the line still breaks wherever it must. `cs_slash(i)`: whether the slash at offset
/// `i` is in a complex-script run (`w:cs`).
fn break_positions<'r>(
    text: &str,
    rp: &wordcraft_doc::resolve::ResolvedPara,
    keep: KeepDashed,
    rules: impl Fn(usize) -> crate::kinsoku::Rules<'r>,
    cs_slash: impl Fn(usize) -> bool,
) -> Vec<usize> {
    let mut found = Vec::new();
    // Measured in Word for Windows (compatibility modes 14 and 15, Thai in `w:cs` runs): a slash
    // with Thai after it is a place to break after ("planning/" | "แผนการ", "2563/" | "แผนการ",
    // ".../wiki/" | "ภาษาไทย"). One with Thai only before it is when the slash itself is in a
    // `w:cs` run, as Thai text types it ("ปีงบประมาณ/" | "2563"), not when it is in a Latin run
    // ("แผนการ" + "/planning" stays whole). Between Latin letters and digits it never is.
    let thai = |c: Option<char>| c.is_some_and(|c| matches!(c, '\u{0e00}'..='\u{0e7f}'));
    let next_char = |i: usize| text.get(i..).and_then(|t| t.chars().next());
    let break_after_slash = |i: usize| {
        text.get(..i)
            .and_then(|t| t.strip_suffix('/'))
            .is_some_and(|t| thai(next_char(i)) || (i > 0 && cs_slash(i - 1) && thai(t.chars().next_back())))
            && next_char(i).is_some_and(char::is_alphanumeric)
    };
    for (i, o) in unicode_linebreak::linebreaks(text) {
        // Word keeps "and/or" and web addresses whole: no break right after a slash before a letter,
        // digit or underscore ("/_back"), unless Thai is next to it (above), nor after the question
        // mark of a query ("/?type="), which takes an ASCII one (a question mark in CJK text keeps
        // its break). A word too long for the line still breaks anywhere.
        let next = next_char(i);
        let after_slash = match text.get(..i).and_then(|t| t.chars().next_back()) {
            Some('/') => next.is_some_and(word_char) && !break_after_slash(i),
            Some('?') => next.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_'),
            _ => false,
        };
        if (o == unicode_linebreak::BreakOpportunity::Allowed || i < text.len()) && !after_slash {
            found.push(i);
        }
    }
    found.extend(text.match_indices('/').map(|(i, _)| i + 1).filter(|&i| break_after_slash(i)));
    // UAX #14 (LB13) also forbids a break between a space and a slash, so with the break after the
    // slash gone as well, "caption /word" had no break at all and the word split mid-letter. Word
    // wraps "/word" whole to the next line: break before a slash that starts a word.
    let before_slash: Vec<usize> = text
        .match_indices('/')
        .filter(|&(i, _)| {
            text.get(..i).and_then(|t| t.chars().next_back()).is_some_and(|c| c.is_whitespace() && !matches!(c, '\u{a0}' | '\u{2007}' | '\u{202f}'))
                && text.get(i + 1..).and_then(|t| t.chars().next()).is_some_and(word_char)
        })
        .map(|(i, _)| i)
        .collect();
    if !before_slash.is_empty() {
        found.extend(before_slash);
    }
    // A `w:cs` slash between a Latin letter or digit and Thai goes with the Thai: Word breaks
    // before it too ("planning" | "/แผนการ"), where LB13 forbids a break before a slash.
    found.extend(text.match_indices('/').map(|(i, _)| i).filter(|&i| {
        let prev = text.get(..i).and_then(|t| t.chars().next_back());
        cs_slash(i) && thai(next_char(i + 1)) && prev.is_some_and(|c| c.is_alphanumeric() && !thai(Some(c)))
    }));

    // Word breaks after a hyphen even when a digit follows ("2016-" / "2022"), where UAX #14
    // keeps a hyphen and a number together (LB25), and when a slash and a letter follow
    // ("Dataprotection-" / "/Secrecyviolation", #3408), where LB13 forbids a break before the
    // slash: add those positions back. Word keeps "fitness-/1589" whole, so a slash before a digit
    // gains no break. Word also breaks between two hyphens in a row ("--------" is a ruled line
    // that wraps at any hyphen), where UAX #14 keeps them together (LB21): without it a row of
    // hyphens after a gap moves to the next line whole instead of filling the line first. Only
    // U+002D is added here; Word also breaks after a hyphen before an opening double quotation mark
    // (`ab-“cdef`), where UAX #14 forbids a break before the quotation mark. A non-breaking hyphen
    // (U+2011) and a minus sign (U+2212) stay unbreakable, and the other dashes keep their ordinary
    // UAX #14 breaks.
    let hyphen_breaks: Vec<usize> = text
        .match_indices('-')
        .filter_map(|(pos, _)| {
            let i = pos + 1;
            let mut next = text.get(i..).unwrap_or_default().chars();
            match next.next() {
                Some(n) if n.is_ascii_digit() => Some(i),
                Some('/') => next.next().is_some_and(char::is_alphabetic).then_some(i),
                Some('-' | '\u{201C}') => Some(i),
                _ => None,
            }
        })
        .collect();
    found.extend(hyphen_breaks);
    // Word breaks after an ordinary space whatever follows it, where UAX #14 keeps a space with
    // closing punctuation or a closing bracket after it (LB13: "status :=", "word ) ,") and an
    // opening bracket with the space after it (LB14: "( word"). Not before another space or a
    // no-break space: the spaces stay together; nor before a word joiner or a zero-width space,
    // which UAX #14 never lets start a line (LB11, LB7).
    found.extend(text.match_indices(' ').map(|(i, _)| i + 1).filter(|&i| {
        text.get(i..).and_then(|t| t.chars().next()).is_some_and(|c| !c.is_whitespace() && !matches!(c, '\u{2060}' | '\u{FEFF}' | '\u{200B}'))
    }));
    // The breaks added above come after UAX #14's: put them back in order.
    found.sort_unstable();
    found.dedup();
    // Myanmar has no spaces between words: it wraps between syllables.
    if text.chars().any(|c| matches!(u32::from(c), 0x1000..=0x109F | 0xA9E0..=0xA9FF | 0xAA60..=0xAA7F)) {
        found.extend(wordcraft_doc::cluster::myanmar_breaks(text));
        found.sort_unstable();
        found.dedup();
    }
    // UAX #14 breaks between a full stop and an opening parenthesis; Word keeps
    // "2023.(Example" whole and wraps it at the space before.
    found.retain(|&i| !(text.get(..i).is_some_and(|t| t.ends_with('.')) && text.get(i..).is_some_and(|t| t.starts_with('('))));
    if keep != KeepDashed::Off {
        // A kept dash inside a word: no break after it, nor before it (UAX #14 allows one before
        // an em dash), so the word moves whole.
        let inside = |before: Option<char>, dash: Option<char>, after: Option<char>| {
            dash.is_some_and(|c| keep.keeps(c)) && before.is_some_and(|c| !c.is_whitespace()) && after.is_some_and(|c| !c.is_whitespace())
        };
        found.retain(|&i| {
            let mut before = text.get(..i).unwrap_or_default().chars().rev();
            let mut after = text.get(i..).unwrap_or_default().chars();
            let (b1, a1) = (before.next(), after.next());
            !(inside(before.next(), b1, a1) || inside(b1, a1, after.next()))
        });
    }
    // Asian typography: kinsoku and breaking Latin words anywhere.
    crate::kinsoku::apply_with(text, &mut found, rp.kinsoku, rp.word_wrap, rules);
    found
}

/// The clusters of `text` whose first character is East Asian text, sorted: a justified line
/// spreads its slack between them (see `lines::justify_line`).
fn east_asian_clusters(text: &str, clusters: &[Cluster]) -> Vec<u32> {
    clusters
        .iter()
        .enumerate()
        .filter(|(_, c)| c.kind == ClKind::Text && text.get(c.start..c.end).and_then(|s| s.chars().next()).is_some_and(super::grid::east_asian))
        .filter_map(|(k, _)| u32::try_from(k).ok())
        .collect()
}

#[cfg(test)]
mod padding_tests {
    /// ODF padding is physical: a right-to-left paragraph's left padding widens its end indent
    /// (the indents being logical), a left-to-right one's its start indent.
    #[test]
    fn a_right_to_left_paragraphs_left_padding_is_at_its_end() {
        let doc = wordcraft_doc::Document::new();
        let mut rp = doc.styles.resolve_para(&wordcraft_doc::props::ParaProps::default());
        rp.padding = [1.0, 10.0, 2.0, 3.0];
        let (left, right) = (rp.indent_left, rp.indent_right);
        let mut ltr = rp.clone();
        super::odf_padding(&mut ltr);
        assert_eq!((ltr.indent_left - left, ltr.indent_right - right), (10.0, 3.0));
        rp.bidi = true;
        super::odf_padding(&mut rp);
        assert_eq!((rp.indent_left - left, rp.indent_right - right), (3.0, 10.0));
        // Shown on the page: the left padding still on the left.
        assert_eq!(rp.visual_indents(), (right + 10.0, left + 3.0));
        assert_eq!((rp.space_before, rp.space_after), (ltr.space_before, ltr.space_after));
    }
}
