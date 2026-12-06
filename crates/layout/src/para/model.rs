use super::grid::{Exclusion, Grid};
use super::{Arc, CharProps, Document, FaceRef, FieldCtx, Level, NumFormat, NumeralMode, ParaProps, ResolvedChar, TabLeader};

/// How a run set in one of Word's symbol fonts (Symbol, Wingdings, Wingdings 2/3, Webdings)
/// shows its characters. Those fonts are proprietary and usually missing: a substitute has other
/// glyphs, or none, at their codes, so each character is drawn as its Unicode equivalent
/// ([`wordcraft_doc::symbol_fonts`]) from a face that has it. An installed font whose character
/// map is a symbol one, named or not, draws a plain 8-bit code from its glyph at the private-use
/// code (#5965). The text itself is unchanged.
#[derive(Clone, Copy)]
pub(super) struct SymbolRun<'a> {
    family: &'a str,
    /// The symbol font itself is installed (`face` is it).
    installed: bool,
    face: FaceRef,
}

impl<'a> SymbolRun<'a> {
    pub(super) fn of(family: &'a str, r: &wordcraft_fonts::word::Resolved) -> Option<Self> {
        let named = wordcraft_doc::symbol_fonts::is_symbol_font(family);
        (named || (!r.substituted && r.face.symbol_encoded())).then_some(SymbolRun { family, installed: !r.substituted, face: r.face })
    }

    /// The character drawn for `c`.
    pub(super) fn show(&self, c: char) -> char {
        if self.installed {
            if self.face.covers(c) {
                return c;
            }
            // A plain 8-bit code in the installed font: its glyph sits at the private-use code.
            if let Some(p) = (0x20..=0xFF).contains(&u32::from(c)).then(|| char::from_u32(0xF000 + u32::from(c))).flatten()
                && self.face.covers(p)
            {
                return p;
            }
        }
        let Some(u) = wordcraft_doc::symbol_fonts::symbol_char(self.family, c) else { return c };
        // A few list bullets have common look-alikes in far more fonts: use one when no face
        // has the exact character.
        let alt = match u {
            '\u{26AB}' => Some('\u{25CF}'),
            '\u{25FC}' => Some('\u{25A0}'),
            '\u{2B9A}' => Some('\u{27A2}'),
            _ => None,
        };
        let has = |ch: char| self.face.covers(ch) || wordcraft_fonts::FontDb::global().fallback_for(ch, self.face.id()).is_some();
        match alt {
            Some(a) if !has(u) && has(a) => a,
            _ => u,
        }
    }

    /// The symbol font itself is installed.
    pub(super) fn installed(&self) -> bool {
        self.installed
    }

    /// Whether `c` is a code the symbol font has no glyph for (Symbol 0x7F-0x9F, 0xF0, 0xFF; the
    /// others 0x7F), stored as U+F020-U+F0FF or as the 8-bit U+00A0-U+00FF. Word draws it as the
    /// font's own empty missing-character box ([`wordcraft_fonts::word::notdef_advance`]), never
    /// as another font's glyph: a private-use code means something else in every other font.
    /// Wingdings 0xFF (a flag in the real font) and an installed font's own glyphs are left alone.
    pub(super) fn missing_box(&self, c: char) -> bool {
        let u = u32::from(c);
        let code = match u {
            0xF020..=0xF0FF => u - 0xF000,
            0xA0..=0xFF if u != 0xAD => u,
            _ => return false,
        };
        if wordcraft_doc::symbol_fonts::symbol_char(self.family, c).is_some() {
            return false;
        }
        let first = self.family.split(';').map(str::trim).find(|f| wordcraft_doc::symbol_fonts::is_symbol_font(f));
        if code == 0xFF && first.is_some_and(|f| f.eq_ignore_ascii_case("wingdings")) {
            return false;
        }
        if self.installed && (self.face.covers(c) || char::from_u32(0xF000 + code).is_some_and(|p| self.face.covers(p))) {
            return false;
        }
        true
    }

    /// The advance (em) Word gives `c` when this is Symbol, Wingdings, Wingdings 2 or Wingdings 3
    /// and that font isn't installed: the width the font has
    /// ([`wordcraft_fonts::word::symbol_advance`]), not the drawn substitute's. `c` is a code
    /// stored as U+F020-U+F0FF or as U+0020-U+00FF (never the soft hyphen).
    pub(super) fn advance(&self, c: char) -> Option<f64> {
        if self.installed {
            return None;
        }
        let u = u32::from(c);
        let code = match u {
            0xF020..=0xF0FF => u - 0xF000,
            0x20..=0xFF if u != 0xAD => u,
            _ => return None,
        };
        wordcraft_fonts::word::symbol_advance(self.family, u8::try_from(code).ok()?)
    }

    /// The box drawn for a missing code when the symbol font isn't installed, at `size` points:
    /// (advance, box width, box height, stroke), points. Symbol's box is wider and lower than
    /// the others'.
    pub(super) fn missing_box_metrics(&self, size: f32) -> Option<(f32, f32, f32, f32)> {
        let adv = wordcraft_fonts::word::notdef_advance(self.family)? as f32;
        let (w, h) = if adv > 0.55 { (0.50, 0.68) } else { (0.38, 0.75) };
        Some((adv * size, w * size, h * size, 0.05 * size))
    }
}

/// Whether a bullet level's `text` has a private-use character that no installed font draws:
/// its font isn't installed and it isn't a symbol-font code with a Unicode equivalent.
/// Private-use codes mean something different in every font, so another face's glyph there is
/// an unrelated icon, not a bullet. An installed font that lacks the code keeps it: Word draws
/// that font's missing glyph (a box, which authors use as a check box).
pub(super) fn undrawable_bullet(text: &str, lvl: &Level, rc: &ResolvedChar) -> bool {
    lvl.format == NumFormat::Bullet
        && text.chars().any(|c| {
            super::chars::is_private_use(c)
                && wordcraft_doc::symbol_fonts::symbol_char(&rc.font, c).is_none()
                && wordcraft_fonts::word::resolve(&rc.font, rc.bold, rc.italic).substituted
        })
}

/// A face at a size with the formatting needed to draw it.
#[derive(Clone, Debug)]
pub struct StyleRun {
    pub face: FaceRef,
    /// The face the run's font resolves to, which `face` replaces where it lacks a character (a
    /// fallback face, the East Asian font for CJK): the face new text typed in the run asks for.
    pub requested_face: FaceRef,
    pub size: f32,
    pub synth_bold: bool,
    pub synth_italic: bool,
    pub rc: Arc<ResolvedChar>,
    /// Line ascent/descent at this size, points.
    pub ascent: f32,
    pub descent: f32,
    /// Baseline shift (superscript etc.), points, positive up.
    pub shift: f32,
    /// `face` stands in for the run's font, which isn't installed and has Word's widths
    /// ([`crate::display::missing_font_width`]): its characters take those widths.
    pub missing_widths: bool,
    /// The languages of the run's text, shared by every glyph run drawn in this style.
    pub langs: RunLangs,
}

/// Which of a run's languages a character takes: East Asian text its East Asian language,
/// complex-script text its complex-script language, other letters its language.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LangClass {
    Latin,
    EastAsian,
    Complex,
}

/// A run's three languages (`w:lang`'s `w:val`, `w:eastAsia` and `w:bidi`), each a tag a PDF can
/// carry (ASCII, not empty), shared so a glyph run takes its language without an allocation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunLangs {
    pub latin: Option<Arc<str>>,
    pub east_asian: Option<Arc<str>>,
    pub complex: Option<Arc<str>>,
}

impl RunLangs {
    pub fn of(rc: &ResolvedChar) -> RunLangs {
        let tag = |l: &Option<String>| l.as_deref().filter(|l| !l.is_empty() && l.is_ascii()).map(Arc::from);
        RunLangs { latin: tag(&rc.lang), east_asian: tag(&rc.lang_ea), complex: tag(&rc.lang_bidi) }
    }

    /// The language of text of class `class`.
    pub fn get(&self, class: LangClass) -> Option<&Arc<str>> {
        match class {
            LangClass::Latin => self.latin.as_ref(),
            LangClass::EastAsian => self.east_asian.as_ref(),
            LangClass::Complex => self.complex.as_ref(),
        }
    }

    /// The class of `c` in a run formatted `rc`: `None` for spaces, punctuation and digits, which
    /// take the language of the text around them.
    pub fn class(rc: &ResolvedChar, c: char) -> Option<LangClass> {
        if super::grid::east_asian(c) {
            Some(LangClass::EastAsian)
        } else if rc.uses_complex(c) && (c.is_alphabetic() || wordcraft_doc::bidi::is_complex_script(c)) {
            Some(LangClass::Complex)
        } else if c.is_alphabetic() {
            Some(LangClass::Latin)
        } else {
            None
        }
    }
}

impl StyleRun {
    /// The missing font whose widths this style's glyphs take, when [`Self::missing_widths`].
    pub fn missing_widths(&self) -> Option<crate::display::MissingWidths> {
        self.missing_widths.then(|| crate::display::MissingWidths { family: self.rc.font.clone(), bold: self.rc.bold, italic: self.rc.italic })
    }

    /// How far the run reaches above and below the line's baseline. Word sizes a superscript
    /// or subscript's line at the full font size and leaves out its raise or drop; only a
    /// `w:position` raise or lowering counts (Word for Mac: an 11pt subscript beside 11pt text
    /// keeps the 12.675pt line, and a line of 24pt subscript is as tall as plain 24pt text).
    /// The shift moves both edges: a wholly shifted line is no taller than plain text while the
    /// lowering stays within the text's ascent and the raise within its descent, and only unshifted
    /// text beside it keeps the room the shift leaves (docxide-pdf `shifted-text-position`).
    /// shortcut: on a `w:textAlignment="top"` line Word grows by the drop less the font's external
    /// leading (docxide-pdf `czech_municipal_grant_form`); add that once layout uses the text
    /// alignment DOCX now keeps (`ParaProps::text_alignment`, #5498; laid out by #4864).
    pub fn line_extent(&self) -> (f32, f32) {
        let draw = self.rc.draw_size();
        let k = if draw > 0.0 { self.rc.size / draw } else { 1.0 };
        self.boxed(self.shifted(self.ascent * k, self.descent * k))
    }

    /// [`Self::line_extent`] without the run's `w:position` raise or lowering.
    pub fn unshifted_line_extent(&self) -> (f32, f32) {
        let draw = self.rc.draw_size();
        let k = if draw > 0.0 { self.rc.size / draw } else { 1.0 };
        self.boxed((self.ascent * k, self.descent * k))
    }

    /// The text box `(a, d)` with the room emphasis marks and a run border add around it.
    fn boxed(&self, (mut a, mut d): (f32, f32)) -> (f32, f32) {
        // Emphasis marks sit above the characters (or below), and the line makes room for them
        // (see `display::lines::emphasis_mark`).
        let size = if self.rc.size.is_finite() { self.rc.size.clamp(0.0, 1638.0) } else { 0.0 };
        match self.rc.emphasis {
            wordcraft_doc::props::EmphasisMark::None => {}
            // Dots below add 0.2875 x the size under the run's own descent (and any `w:position`
            // lowering), the same amount as marks above (measured: Times New Roman and Calibri
            // within 0.03 x size at 8-36 pt).
            wordcraft_doc::props::EmphasisMark::UnderDot => d += self.mark_room_below(),
            // Marks above add 0.2875 x the size over the run's own ascent, as Word does
            // (measured: Times New Roman and Arial exactly, Cambria and Calibri within 0.02 x size).
            _ => a += size * 0.2875,
        }
        // A run border's box sits outside the text by its space and line width, and the line
        // makes room for it above and below (Word, single spacing: 8-24 pt within 0.12 pt).
        let room = self.border_room();
        (a + room, d + room)
    }

    /// The room a run border (`w:bdr`, ECMA-376 17.3.2.4) takes on each side of its text: its
    /// space plus its line width, points (Word: the box's outer edge lies that far outside the
    /// glyphs and the plain line). 0 without a border; only the space for a width-0 one.
    pub fn border_room(&self) -> f32 {
        border_room(self.rc.border.as_ref())
    }

    /// The room dots below the text (`w:em w:val="underDot"`) add under the run's descent:
    /// 0.2875 x the size (Word, single spacing: the line after sits that much lower than after a
    /// plain line). Multiple line spacing leaves it unscaled, like the room for marks above,
    /// which sits above the baseline where the spacing's extra doesn't reach (not measured).
    pub fn mark_room_below(&self) -> f32 {
        if self.rc.emphasis != wordcraft_doc::props::EmphasisMark::UnderDot {
            return 0.0;
        }
        let size = if self.rc.size.is_finite() { self.rc.size.clamp(0.0, 1638.0) } else { 0.0 };
        size * 0.2875
    }

    /// `asc` and `desc` moved by the run's `w:position` raise (negative: lowering).
    pub fn shifted(&self, asc: f32, desc: f32) -> (f32, f32) {
        let raise = self.rc.position;
        ((asc + raise).max(0.0), (desc - raise).max(0.0))
    }
}

/// [`StyleRun::border_room`] of a border: space plus line width, clamped to a sane range.
pub(crate) fn border_room(b: Option<&wordcraft_doc::props::Border>) -> f32 {
    let Some(b) = b.filter(|b| b.is_drawn()) else { return 0.0 };
    let finite = |v: f32| if v.is_finite() { v.clamp(0.0, 200.0) } else { 0.0 };
    finite(b.space) + finite(b.width)
}

/// A positioned glyph inside its cluster.
#[derive(Clone, Copy, Debug)]
pub struct Glyph {
    pub gid: u32,
    /// Offset from the cluster's x, points.
    pub dx: f32,
    pub dy: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClKind {
    Text,
    Space,
    Tab,
    LineBreak,
    PageBreak,
    ColumnBreak,
    /// Inline object with its index in `Paragraph::objects`.
    Object(usize),
    /// Zero-width marker (bookmark, comment anchor) or hidden text.
    Marker,
}

/// Glyphs `glyphs` of a cluster, drawn in style `style`'s face (see [`super::ParaLayout::faces`]).
#[derive(Clone, Debug, PartialEq)]
pub struct FaceRun {
    pub style: u32,
    pub glyphs: std::ops::Range<u32>,
}

/// One drawing segment of a grapheme cluster (or object, tab, break).
/// Font/style changes may split its drawing; paragraph edit/wrap boundaries keep it atomic.
#[derive(Clone, Debug)]
pub struct Cluster {
    pub start: usize,
    pub end: usize,
    pub adv: f32,
    pub kind: ClKind,
    /// Index into `ParaLayout::styles`.
    pub style: u32,
    /// Glyph range in `ParaLayout::glyphs`.
    pub g0: u32,
    pub g1: u32,
    /// A line may break after this cluster.
    pub break_after: bool,
    /// Height above the baseline for objects (images), points.
    pub obj_h: f32,
    /// Depth below the baseline for objects (equations), points.
    pub obj_d: f32,
    /// The cluster is a '.', the decimal separator decimal tabs align on.
    pub dot: bool,
    /// Whether the cluster can be part of a number: text after a decimal tab without a '.'
    /// aligns on the end of its first number.
    pub num: NumPart,
    /// 割注 (`w:eastAsianLayout/@w:combine`): the run's text set on two half-size sub-lines in one
    /// line. `obj_h`/`obj_d` hold the run's full-size line ascent and descent there, so the line
    /// keeps its normal height; the line cannot break inside the cluster.
    pub warichu: bool,
    /// The kerning between this cluster and the next (part of `adv`, usually negative): a line
    /// that ends between them lays the cluster out without it.
    pub kern: f32,
}

/// What a cluster is to a number after a decimal tab: a number starts at a digit and goes on
/// over digits and commas.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NumPart {
    #[default]
    None,
    Digit,
    Comma,
}

impl NumPart {
    pub fn of(s: &str) -> Self {
        match s.chars().next() {
            Some(c) if c.is_ascii_digit() => NumPart::Digit,
            _ if s == "," => NumPart::Comma,
            _ => NumPart::None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineEnd {
    /// Wrapped (or last line).
    Wrap,
    LineBreak,
    PageBreak,
    ColumnBreak,
    /// End of paragraph.
    Para,
}

/// A laid-out line. Coordinates are relative to the paragraph's content box: x from the
/// column's left edge, y from the top of the first line.
#[derive(Clone, Debug)]
pub struct Line {
    pub top: f32,
    pub height: f32,
    pub baseline: f32,
    /// The text's own ascent and descent on this line, without line-spacing leading (the caret's extent).
    pub text_asc: f32,
    pub text_desc: f32,
    /// How far down from the line's top a highlight or character shading reaches, when less than
    /// the whole line: the line's single-spacing height under multiple line spacing above single,
    /// whose extra space Word leaves unfilled. `None`: the whole line.
    pub band: Option<f32>,
    /// The room below the text's descent (below a picture-only last line's pictures): multiple
    /// spacing's extra leading (none on a document grid). The last line on a page may hang it
    /// into the bottom margin.
    pub hang: f32,
    /// Cluster index range.
    pub c0: usize,
    pub c1: usize,
    /// x of each cluster in the line, plus the end x (len = c1 - c0 + 1).
    pub xs: Vec<f32>,
    /// For tab clusters: the leader to draw across them.
    pub leaders: Vec<(usize, TabLeader)>,
    pub end: LineEnd,
    /// Byte range of the paragraph covered by the line.
    pub start: usize,
    pub stop: usize,
    /// Left and right edges available to the line.
    pub left: f32,
    pub right: f32,
    /// The line ends at a hyphenation point: (style, glyph, advance) of the hyphen drawn there.
    pub hyphen: Option<(u32, u32, f32)>,
    /// Kashida justification: the clusters whose box is wider than their glyphs by a kashida
    /// (a stretched join to the letter before, drawn as a tatweel). Drawing only: no text.
    pub kashida: Vec<usize>,
    /// The text continues the previous line's row on the far side of a floating object (same top
    /// and height): one row, two lines. Row counts (line numbers, keeping rows on one page) skip it.
    pub beside: bool,
    /// Bidirectional lines (right-to-left text, or any line of a right-to-left paragraph): each
    /// cluster's visual box, in cluster order (len = c1 - c0), after the Unicode Bidirectional
    /// Algorithm reordered the line. Empty for plain left-to-right lines, whose clusters sit at
    /// `xs`. Read cluster geometry through [`Line::cl_left`] and friends, which handle both.
    pub vis: Vec<VisCl>,
    /// The paragraph reads right to left (its start edge is on the right).
    pub rtl: bool,
    /// Each cluster's baseline shift from the line's baseline (points, down positive) under the
    /// paragraph's `w:textAlignment`: one per cluster of the line. Empty when every cluster sits
    /// on the baseline.
    pub shifts: Vec<f32>,
}

/// Where a cluster of a bidirectional line is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VisCl {
    /// Left edge and width, points (paragraph coordinates, like `Line::xs`).
    pub x: f32,
    pub w: f32,
    /// Embedding level after rule L1 of UAX #9 (odd = right to left).
    pub level: u8,
}

impl VisCl {
    pub fn is_rtl(&self) -> bool {
        self.level % 2 == 1
    }
    /// The edge a caret before this cluster sits at (right edge of right-to-left text).
    pub fn leading(&self) -> f32 {
        if self.is_rtl() { self.x + self.w } else { self.x }
    }
    /// The edge a caret after this cluster sits at.
    pub fn trailing(&self) -> f32 {
        if self.is_rtl() { self.x } else { self.x + self.w }
    }
}

/// Width of a paragraph mark's box, points: what a selection running past the paragraph's end
/// highlights, and how much room the mark takes for assistive technology.
pub const PARA_MARK_WIDTH: f32 = 5.0;

impl Line {
    /// How far cluster `k`'s baseline sits below the line's (0 when the line keeps its baseline).
    pub fn shift_at(&self, k: usize) -> f32 {
        k.checked_sub(self.c0).and_then(|i| self.shifts.get(i)).copied().unwrap_or(0.0)
    }

    /// The height a highlight or character shading fills from the line's top (see [`Line::band`]).
    pub fn band_height(&self) -> f32 {
        self.band.map_or(self.height, |b| if b.is_finite() { b.clamp(0.0, self.height.max(0.0)) } else { self.height })
    }

    /// How far below the line's top its text ends, without the leading spacing puts under it. Tight
    /// spacing can put that below the line's own height.
    pub fn text_depth(&self) -> f32 {
        (self.baseline - self.top + self.text_desc).max(0.0)
    }
    /// Left edge of cluster `k` (a paragraph cluster index on this line).
    pub fn cl_left(&self, k: usize) -> Option<f32> {
        let i = k.checked_sub(self.c0)?;
        if self.vis.is_empty() { self.xs.get(i).copied() } else { self.vis.get(i).map(|v| v.x) }
    }
    /// Right edge of cluster `k`.
    pub fn cl_right(&self, k: usize) -> Option<f32> {
        let i = k.checked_sub(self.c0)?;
        if self.vis.is_empty() { self.xs.get(i + 1).copied() } else { self.vis.get(i).map(|v| v.x + v.w) }
    }
    /// Is cluster `k` right-to-left text?
    pub fn cl_rtl(&self, k: usize) -> bool {
        k.checked_sub(self.c0).and_then(|i| self.vis.get(i)).is_some_and(VisCl::is_rtl)
    }
    /// Caret x after the line's last cluster (its logical end), hyphen included.
    pub fn end_x(&self) -> f32 {
        let h = self.hyphen.map_or(0.0, |h| h.2);
        match self.vis.last() {
            Some(v) if v.is_rtl() => v.x - h,
            Some(v) => v.x + v.w + h,
            None => self.xs.last().copied().unwrap_or(self.left),
        }
    }
    /// x of the line's visual end for the paragraph's direction, where its paragraph mark goes:
    /// the right edge of the rightmost cluster in a left-to-right paragraph, the left edge of the
    /// leftmost in a right-to-left one. Differs from [`Line::end_x`] when the logically last text
    /// runs the other way (Hebrew ending a left-to-right paragraph, Latin ending a right-to-left one).
    pub fn visual_end_x(&self) -> f32 {
        let end = self.end_x();
        if self.rtl { self.vis.iter().map(|v| v.x).fold(end, f32::min) } else { self.vis.iter().map(|v| v.x + v.w).fold(end, f32::max) }
    }
    /// The box of the mark ending the line (its paragraph mark or line break) as its left edge and
    /// width: [`PARA_MARK_WIDTH`] at the line's visual end, past the text in a left-to-right
    /// paragraph and before it in a right-to-left one.
    pub fn mark_box(&self) -> (f32, f32) {
        let x = self.visual_end_x();
        (if self.rtl { x - PARA_MARK_WIDTH } else { x }, PARA_MARK_WIDTH)
    }
    /// x where the hyphen of a hyphenated line (advance `adv`) is drawn.
    pub fn hyphen_x(&self, adv: f32) -> f32 {
        match self.vis.last() {
            Some(v) if v.is_rtl() => v.x - adv,
            Some(v) => v.x + v.w,
            None => self.xs.last().copied().unwrap_or(0.0) - adv,
        }
    }
    /// Visual extents, left to right, of clusters `k0..k1`: one span on a left-to-right line,
    /// possibly several where bidirectional text splits a logical range.
    pub fn spans(&self, k0: usize, k1: usize) -> Vec<(f32, f32)> {
        let (k0, k1) = (k0.max(self.c0), k1.min(self.c1));
        if k0 >= k1 {
            return Vec::new();
        }
        if self.vis.is_empty() {
            return match (self.cl_left(k0), self.cl_left(k1).or_else(|| self.xs.last().copied())) {
                (Some(a), Some(b)) => vec![(a, b)],
                _ => Vec::new(),
            };
        }
        let mut boxes: Vec<(f32, f32)> =
            self.vis.get(k0 - self.c0..k1 - self.c0).unwrap_or(&[]).iter().filter(|v| v.w > 0.0).map(|v| (v.x, v.x + v.w)).collect();
        boxes.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut out: Vec<(f32, f32)> = Vec::new();
        for (a, b) in boxes {
            match out.last_mut() {
                Some(last) if a <= last.1 + 0.01 => last.1 = last.1.max(b),
                _ => out.push((a, b)),
            }
        }
        out
    }
}

/// The list label drawn on the first text line (after an opening page break, if any).
#[derive(Clone, Debug)]
pub struct Label {
    pub text: String,
    /// Maximum line ascent of every shaped font in the label, including its leading.
    pub ascent: f32,
    /// Style of the label's last run (the suffix space and the bidi tests measure with it).
    pub style: u32,
    pub glyphs: Vec<Glyph>,
    /// Font runs over `glyphs`, in drawing order: font fallback can split a label ("1、" takes
    /// the digit from the Latin face and the comma from a CJK one), and each glyph id only means
    /// something in the face it was shaped with.
    pub runs: Vec<LabelRun>,
    pub x: f32,
    pub width: f32,
    /// A picture bullet drawn instead of the glyphs (which are then empty), sitting on the
    /// baseline; `width` is its width.
    pub picture: Option<LabelPicture>,
}

/// A list level's picture bullet as laid out: its media key and drawn size, points.
#[derive(Clone, Debug, PartialEq)]
pub struct LabelPicture {
    pub media: String,
    pub w: f32,
    pub h: f32,
}

/// Ruby text laid out over its base text's cluster.
#[derive(Clone, Debug)]
pub struct RubyLayout {
    /// The base text's cluster (the one cluster standing for an [`InlineObject::Ruby`]).
    pub cluster: usize,
    /// Glyphs with their style (index into `ParaLayout::styles`); `dx` is from the cluster's left
    /// edge.
    pub glyphs: Vec<(u32, Glyph)>,
    /// The ruby text and each glyph's byte range in it.
    pub text: String,
    pub ranges: Vec<std::ops::Range<usize>>,
    /// The ruby's baseline above the base text's, points.
    pub raise: f32,
}

/// One font run of a list label.
#[derive(Clone, Debug)]
pub struct LabelRun {
    /// Index into `ParaLayout::styles`.
    pub style: u32,
    /// Glyph range in `Label::glyphs`.
    pub glyphs: std::ops::Range<usize>,
    /// The run's characters (for the PDF text layer).
    pub text: String,
}

/// A shape drawn over a cluster (an enclosed character's circle, square, triangle or diamond),
/// relative to the cluster's left edge and baseline, in the cluster's text colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Enclosed {
    pub kind: wordcraft_doc::para::ShapeKind,
    /// Left edge from the cluster's x; top above the baseline (up is positive), points.
    pub x: f32,
    pub top: f32,
    pub w: f32,
    pub h: f32,
    pub stroke: f32,
}

/// What a table style gives the text of a cell: its paragraph and run formatting, with the
/// cell's conditional formatting (header row, first column…) applied. It sits between document
/// defaults and the paragraph's style (`StyleSheet::resolve_para_in`, `resolve_char_in`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CellText {
    pub para: ParaProps,
    pub chr: CharProps,
}

/// Inputs that change a paragraph's layout beyond its own content.
pub struct ParaEnv<'a> {
    pub doc: &'a Document,
    /// Column width, points.
    pub width: f32,
    pub label: Option<(String, Level)>,
    pub fields: &'a FieldCtx,
    pub show_hidden: bool,
    /// Optional hyphens shown as ¬ ([`crate::LayoutOptions::show_optional_hyphens`]).
    pub show_optional_hyphens: bool,
    /// Show field codes instead of results ([`crate::LayoutOptions::field_codes`]).
    pub field_codes: bool,
    /// Which tracked deletions to leave out, like hidden text (all of them in the final, "No
    /// Markup" text).
    pub hide_deleted: crate::HideDeleted,
    /// The table style's formatting for text in this paragraph's cell (`None` outside tables).
    pub table: Option<&'a CellText>,
    /// Check spelling (and grammar, as the options say) for squiggles; `None` = no squiggles.
    pub proofing: Option<crate::ProofOptions>,
    /// The byte range of the word being typed in this paragraph: it gets no spelling squiggle
    /// until the caret leaves it ([`crate::LayoutOptions::typing_word`]).
    pub typing_word: Option<(usize, usize)>,
    /// How digits look on screen (an unresolved `System` shows Western digits).
    pub numeral: NumeralMode,
    /// Areas text must flow around (floating objects), relative to the paragraph: x from the
    /// column's left edge, y from the top of the first line (its top with the space before
    /// applied, which is where [`ParaEnv::space_before`] reaches up to).
    pub exclusions: &'a [Exclusion],
    /// The space before the paragraph that the flow above it actually laid out: its declared
    /// space before less what collapsing against the previous paragraph's space after, contextual
    /// spacing or a page top took away (and the negative space applied at a page top). A
    /// Top-and-Bottom object reaching into it is laid out again below it (#7143).
    pub space_before: f32,
    /// Automatic equation numbers used before this paragraph.
    pub eq_number: u32,
    pub read_line_spacing: Option<f32>,
    /// Immersive Reader's Text Spacing: 0.05 em more between letters, 0.25 em more per word
    /// space and 1.2 times the line spacing (screen only).
    pub text_spacing: bool,
    /// The section's document grid (`Grid::default()`: none).
    pub grid: Grid,
    /// Heights of the paragraph's inline text boxes that resize to fit their text, by object
    /// index: they take these instead of their saved heights.
    pub fitted: &'a [(usize, f32)],
    /// The draft font's name and size, which every run takes ([`crate::LayoutOptions::draft_font`]).
    pub draft_font: Option<(&'a str, f32)>,
    /// The fonts the user picked to show missing fonts in ([`crate::LayoutOptions::font_substitutes`]).
    pub font_substitutes: &'a crate::FontSubstitutes,
    /// In a table cell set to Fit text (`w:tcFitText`): the paragraph is fitted on one line the
    /// cell's width.
    pub fit_cell: bool,
}
