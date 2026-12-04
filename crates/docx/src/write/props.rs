//! Property writers, in ECMA-376 schema element order.

use wordcraft_doc::props::{
    Align, Border, BorderStyle, Borders, CellDiagonals, CellProps, CharProps, EastAsianLayout, HeightRule, Highlight, LineSpacing, MergeState,
    ParaProps, RowProps, Shade, TabAlign, TabLeader, TableFloat, TableLook, TableProps, TextColor, ThemeFont, VAlign, VMerge, VertAlign,
};

use crate::units::{n, twips};
use crate::xml::W;
use wordcraft_doc::numbering::Numbering;

fn toggle(w: &mut W, name: &str, v: Option<bool>) {
    match v {
        Some(true) => w.empty(name, &[]),
        Some(false) => w.val(name, "0"),
        None => {}
    }
}

fn round(v: f32) -> i64 {
    let v = wordcraft_geom::finite(v);
    v.round().clamp(-1e9, 1e9) as i64
}

thread_local! {
    /// The theme's (major, minor) Latin fonts of the document being saved, for [`latin_slot`].
    static THEME_FONTS: std::cell::RefCell<Option<(String, String)>> = const { std::cell::RefCell::new(None) };
}

/// Holds the document's theme fonts while a package is written; restores the previous ones on
/// drop (a nested write, as for an embedded document, gets its own).
pub(crate) struct ThemeFontsGuard(Option<(String, String)>);

impl ThemeFontsGuard {
    pub(crate) fn set(major: &str, minor: &str) -> ThemeFontsGuard {
        ThemeFontsGuard(THEME_FONTS.with(|t| t.replace(Some((major.to_string(), minor.to_string())))))
    }
}

impl Drop for ThemeFontsGuard {
    fn drop(&mut self) {
        let prev = self.0.take();
        THEME_FONTS.with(|t| *t.borrow_mut() = prev);
    }
}

/// A Latin theme slot worth writing: it names `font` in the theme being saved. Otherwise (the
/// font was changed, or the theme was, or no theme is known) it is left out, so Word shows
/// `font` as WordCraft does.
fn latin_slot(slot: Option<ThemeFont>, font: Option<&String>) -> Option<&'static str> {
    let (slot, font) = (slot?, font?);
    let names = |(major, minor): &(String, String)| {
        let named = if slot.is_major() { major } else { minor };
        !named.is_empty() && named.eq_ignore_ascii_case(font)
    };
    THEME_FONTS.with(|t| t.borrow().as_ref().is_some_and(names)).then_some(slot.as_str())
}

/// `w:rFonts`: the run's Latin, East Asian and complex-script fonts and its script hint.
fn r_fonts(w: &mut W, c: &CharProps) {
    // Emit only explicit properties so absent values keep inheriting from the style chain.
    let mut fonts: Vec<(&str, &str)> = Vec::new();
    if let Some(f) = &c.font {
        fonts.extend([("w:ascii", f.as_str()), ("w:hAnsi", f.as_str())]);
    }
    if let Some(ea) = &c.font_ea {
        fonts.push(("w:eastAsia", ea));
    }
    if let Some(cs) = &c.font_cs {
        fonts.push(("w:cs", cs));
    }
    // The theme slots still worth writing (a Latin one only while it names `font`).
    if let Some(t) = latin_slot(c.font_ascii_theme, c.font.as_ref()) {
        fonts.push(("w:asciiTheme", t));
    }
    if let Some(t) = latin_slot(c.font_hansi_theme, c.font.as_ref()) {
        fonts.push(("w:hAnsiTheme", t));
    }
    if let Some(t) = c.font_ea_theme {
        fonts.push(("w:eastAsiaTheme", t.as_str()));
    }
    if let Some(t) = c.font_cs_theme {
        fonts.push(("w:cstheme", t.as_str()));
    }
    match c.hint_ea {
        Some(true) => fonts.push(("w:hint", "eastAsia")),
        Some(false) => fonts.push(("w:hint", "default")),
        None => {}
    }
    if !fonts.is_empty() {
        w.empty("w:rFonts", &fonts);
    }
}

/// `w:rPr` content (without the wrapper). Link and revision marks are not run properties.
pub fn rpr_inner(w: &mut W, c: &CharProps) {
    if let Some(s) = &c.style {
        w.val("w:rStyle", s);
    }
    r_fonts(w, c);
    toggle(w, "w:b", c.bold);
    toggle(w, "w:bCs", c.bold_cs);
    toggle(w, "w:i", c.italic);
    toggle(w, "w:iCs", c.italic_cs);
    toggle(w, "w:caps", c.caps);
    toggle(w, "w:smallCaps", c.small_caps);
    toggle(w, "w:strike", c.strike);
    toggle(w, "w:dstrike", c.double_strike);
    toggle(w, "w:outline", c.outline);
    toggle(w, "w:shadow", c.shadow);
    toggle(w, "w:emboss", c.emboss);
    toggle(w, "w:imprint", c.engrave);
    toggle(w, "w:noProof", c.no_proof);
    toggle(w, "w:snapToGrid", c.snap_to_grid);
    toggle(w, "w:vanish", c.hidden);
    toggle(w, "w:webHidden", c.web_hidden);
    match c.color {
        Some(TextColor::Auto) => w.val("w:color", "auto"),
        Some(TextColor::Rgb(rgb)) => w.val("w:color", &rgb.hex()),
        None => {}
    }
    if let Some(s) = c.spacing {
        w.val("w:spacing", &twips(s.clamp(-1584.0, 1584.0)));
    }
    if let Some(s) = c.scale {
        w.val("w:w", &n(round(s.clamp(1.0, 600.0))));
    }
    if let Some(k) = c.kern {
        w.val("w:kern", &n(wordcraft_geom::to_half_points(k.clamp(0.0, 1638.0))));
    }
    if let Some(p) = c.position {
        w.val("w:position", &n(wordcraft_geom::to_half_points(p.clamp(-1584.0, 1584.0))));
    }
    let half = |s: f32| n(wordcraft_geom::to_half_points(s.clamp(1.0, 1638.0)).max(2));
    if let Some(s) = c.size {
        w.val("w:sz", &half(s));
    }
    if let Some(s) = c.size_cs {
        w.val("w:szCs", &half(s));
    }
    if let Some(h) = c.highlight {
        w.val("w:highlight", if h == Highlight::None { "none" } else { h.ooxml() });
    }
    match (c.underline, c.underline_color) {
        (Some(u), Some(col)) => w.empty("w:u", &[("w:val", u.ooxml()), ("w:color", &col.hex())]),
        (Some(u), None) => w.val("w:u", u.ooxml()),
        // A colour-only w:u, as read: keep it without inventing an underline
        (None, Some(col)) => w.empty("w:u", &[("w:color", &col.hex())]),
        (None, None) => {}
    }
    if let Some(b) = &c.border {
        border_el(w, "w:bdr", b);
    }
    match c.shading {
        Some(Shade::Color(s)) => w.empty("w:shd", &[("w:val", "clear"), ("w:color", "auto"), ("w:fill", &s.hex())]),
        // No Color over a style's shading.
        Some(Shade::None) => w.empty("w:shd", &[("w:val", "clear"), ("w:color", "auto"), ("w:fill", "auto")]),
        None => {}
    }
    if let Some(f) = c.fit_text.filter(|f| f.width.is_finite() && f.width > 0.0) {
        let val = twips(f.width.min(1584.0));
        match f.id {
            Some(id) => w.empty("w:fitText", &[("w:val", &val), ("w:id", &id.to_string())]),
            None => w.empty("w:fitText", &[("w:val", &val)]),
        }
    }
    if let Some(v) = c.vert_align {
        w.val(
            "w:vertAlign",
            match v {
                VertAlign::Baseline => "baseline",
                VertAlign::Superscript => "superscript",
                VertAlign::Subscript => "subscript",
            },
        );
    }
    toggle(w, "w:rtl", c.rtl);
    toggle(w, "w:cs", c.cs);
    // Emphasis mark (§17.3.2.12), after `w:cs` and before `w:lang`.
    if let Some(m) = c.emphasis {
        w.val("w:em", m.ooxml());
    }
    let mut lang_attrs: Vec<(&str, &str)> = Vec::with_capacity(3);
    if let Some(l) = &c.lang {
        lang_attrs.push(("w:val", l));
    }
    if let Some(ea) = &c.lang_ea {
        lang_attrs.push(("w:eastAsia", ea));
    }
    if let Some(b) = &c.lang_bidi {
        lang_attrs.push(("w:bidi", b));
    }
    if !lang_attrs.is_empty() {
        w.empty("w:lang", &lang_attrs);
    }
    // After w:lang (CT_RPr's sequence).
    if let Some(l) = &c.east_asian_layout {
        east_asian_layout(w, l);
    }
    // After w:eastAsianLayout (CT_RPr's sequence, ECMA-376 §17.3.2.36).
    toggle(w, "w:specVanish", c.spec_vanish);
    if let Some(fx) = &c.text_effects {
        super::wordart::rpr_effects(w, fx);
    }
    if let Some(l) = c.ligatures {
        w.empty("w14:ligatures", &[("w14:val", &l.ooxml())]);
    }
    opentype_features(w, c);
}

/// The OpenType number and alternate settings ([MS-DOCX] 2.6.1), in its sequence after
/// `w14:ligatures`: numForm, numSpacing, stylisticSets, cntxtAlts.
fn opentype_features(w: &mut W, c: &CharProps) {
    if let Some(f) = c.num_form {
        w.empty("w14:numForm", &[("w14:val", f.ooxml())]);
    }
    if let Some(s) = c.num_spacing {
        w.empty("w14:numSpacing", &[("w14:val", s.ooxml())]);
    }
    if let Some(sets) = &c.stylistic_sets {
        if sets.is_empty() {
            w.empty("w14:stylisticSets", &[]);
        } else {
            w.open("w14:stylisticSets", &[]);
            for s in sets.iter().filter(|s| (1..=wordcraft_doc::props::StyleSet::MAX_ID).contains(&s.id)) {
                w.empty("w14:styleSet", &[("w14:id", &s.id.to_string()), ("w14:val", if s.on { "true" } else { "false" })]);
            }
            w.close("w14:stylisticSets");
        }
    }
    if let Some(on) = c.contextual_alternates {
        w.empty("w14:cntxtAlts", &[("w14:val", if on { "true" } else { "false" })]);
    }
}

/// `w:eastAsianLayout` with the attributes that are set (ISO/IEC 29500-1 §17.3.2.10).
fn east_asian_layout(w: &mut W, l: &EastAsianLayout) {
    let on = |v: bool| if v { "1" } else { "0" };
    let id = l.id.map(|v| v.to_string());
    let mut a: Vec<(&str, &str)> = Vec::new();
    if let Some(id) = &id {
        a.push(("w:id", id));
    }
    if let Some(v) = l.combine {
        a.push(("w:combine", on(v)));
    }
    if let Some(b) = l.combine_brackets {
        a.push(("w:combineBrackets", b.ooxml()));
    }
    if let Some(v) = l.vert {
        a.push(("w:vert", on(v)));
    }
    if let Some(v) = l.vert_compress {
        a.push(("w:vertCompress", on(v)));
    }
    w.empty("w:eastAsianLayout", &a);
}

/// Does `c` produce any `w:rPr` content (besides a tracked change)?
pub fn has_rpr(c: &CharProps) -> bool {
    !c.formatting().is_empty()
}

/// Attributes of a tracked change element: `w:id`, `w:author`, `w:date`.
pub type ChangeAttrs = Vec<(&'static str, String)>;

/// Open a tracked change element (`w:rPrChange`, `w:pPrChange`, `w:tblPrChange`…).
pub fn open_change(w: &mut W, tag: &str, a: &ChangeAttrs) {
    let refs: Vec<(&str, &str)> = a.iter().map(|(k, v)| (*k, v.as_str())).collect();
    w.open(tag, &refs);
}

/// A tracked change element with no content: `<tag attrs/>` (`w:ins`, `w:del`, `w:cellIns`…).
pub fn empty_change(w: &mut W, tag: &str, a: &[(&'static str, String)]) {
    let refs: Vec<(&str, &str)> = a.iter().map(|(k, v)| (*k, v.as_str())).collect();
    w.empty(tag, &refs);
}

/// A tracked change element holding the properties before the change: `<tag attrs><inner>…</inner></tag>`.
fn change_el(w: &mut W, tag: &str, inner: &str, a: &ChangeAttrs, body: impl FnOnce(&mut W)) {
    open_change(w, tag, a);
    w.open(inner, &[]);
    body(w);
    w.close(inner);
    w.close(tag);
}

pub fn rpr(w: &mut W, c: &CharProps) {
    if has_rpr(c) {
        w.open("w:rPr", &[]);
        rpr_inner(w, c);
        w.close("w:rPr");
    }
}

pub fn align_val(a: Align) -> &'static str {
    match a {
        Align::Left => "left",
        Align::Center => "center",
        Align::Right => "right",
        Align::Justify => "both",
        Align::Distribute => "distribute",
    }
}

/// A tab stop's or positional tab's `w:leader` value.
pub fn tab_leader(l: TabLeader) -> &'static str {
    match l {
        TabLeader::None => "none",
        TabLeader::Dot => "dot",
        TabLeader::Hyphen => "hyphen",
        TabLeader::Underscore => "underscore",
        TabLeader::Heavy => "heavy",
        TabLeader::MiddleDot => "middleDot",
    }
}

fn border_el(w: &mut W, name: &str, b: &Border) {
    let sz = n(round(b.width.clamp(0.0, 12.0) * 8.0));
    let space = n(round(b.space.clamp(0.0, 31.0)));
    let color = b.color.map(|c| c.hex()).unwrap_or_else(|| "auto".into());
    let style = if b.style == BorderStyle::None { "nil" } else { b.style.ooxml() };
    w.empty(name, &[("w:val", style), ("w:sz", &sz), ("w:space", &space), ("w:color", &color)]);
}

/// Borders element. `inner` names the between/insideH element (`w:between` for paragraphs,
/// `w:insideH` for tables/cells; `None` for page borders).
pub fn borders(w: &mut W, tag: &str, b: &Borders, inner: Option<&str>, extra: &[(&str, &str)]) {
    w.open(tag, extra);
    border_edges(w, b, inner);
    w.close(tag);
}

/// The edges of [`borders`], without the element around them.
fn border_edges(w: &mut W, b: &Borders, inner: Option<&str>) {
    if let Some(x) = &b.top {
        border_el(w, "w:top", x);
    }
    if let Some(x) = &b.left {
        border_el(w, "w:left", x);
    }
    if let Some(x) = &b.bottom {
        border_el(w, "w:bottom", x);
    }
    if let Some(x) = &b.right {
        border_el(w, "w:right", x);
    }
    if let Some(name) = inner {
        if let Some(x) = &b.between {
            border_el(w, name, x);
        }
        if name == "w:insideH"
            && let Some(x) = &b.inside_v
        {
            border_el(w, "w:insideV", x);
        }
    }
}

/// A cell's `w:tcBorders`: its edges as [`borders`] writes them, then its diagonals, last in
/// `CT_TcBorders` (after `w:insideV`). Nothing when it has neither.
pub fn tc_borders(w: &mut W, b: Option<&Borders>, d: &CellDiagonals) {
    if b.is_none() && d.is_empty() {
        return;
    }
    w.open("w:tcBorders", &[]);
    if let Some(b) = b {
        border_edges(w, b, Some("w:insideH"));
    }
    if let Some(x) = &d.tl2br {
        border_el(w, "w:tl2br", x);
    }
    if let Some(x) = &d.tr2bl {
        border_el(w, "w:tr2bl", x);
    }
    w.close("w:tcBorders");
}

/// `w:pPr` content except the paragraph mark `w:rPr` and `w:sectPr`, which the caller appends.
/// `w:pPr` content (without the wrapper); `num_change` are the attributes of a tracked list
/// numbering change (`w:numberingChange`, written in `w:numPr`).
/// `lists` is the document's numbering: a list id it doesn't define is written as `w:numId` 0.
pub fn ppr_inner(w: &mut W, p: &ParaProps, lists: &Numbering, framed: bool, num_change: Option<&ChangeAttrs>) {
    ppr_inner_level(w, p, lists, framed, num_change, None);
}

/// [`ppr_inner`] for a style that may keep a list level with no list (`Style::list_level_only`):
/// with no list of its own, that level is written as a `w:numPr` holding only `w:ilvl`.
pub fn ppr_inner_level(w: &mut W, p: &ParaProps, lists: &Numbering, framed: bool, num_change: Option<&ChangeAttrs>, level_only: Option<u8>) {
    let level_only = level_only.filter(|_| p.numbering.is_none());
    if let Some(s) = &p.style {
        w.val("w:pStyle", s);
    }
    toggle(w, "w:keepNext", p.keep_next);
    toggle(w, "w:keepLines", p.keep_lines);
    toggle(w, "w:pageBreakBefore", p.page_break_before);
    write_frame(w, p, framed);
    toggle(w, "w:widowControl", p.widow_control);
    if p.numbering.is_some() || num_change.is_some() || level_only.is_some() {
        w.open("w:numPr", &[]);
        if let Some(nr) = p.numbering {
            w.val("w:ilvl", &n(nr.level.min(8) as i64));
            // A list the document doesn't define shows no number, but a reader that follows Word
            // gives an undefined `w:numId` its default list; 0 means no list (ECMA-376 §17.9.18).
            let num = if nr.num != 0 && lists.abstract_of(nr.num).is_none() { 0 } else { nr.num };
            w.val("w:numId", &n(num as i64));
        } else if let Some(level) = level_only {
            w.val("w:ilvl", &n(level.min(8) as i64));
        }
        if let Some(a) = num_change {
            let refs: Vec<(&str, &str)> = a.iter().map(|(k, v)| (*k, v.as_str())).collect();
            w.empty("w:numberingChange", &refs);
        }
        w.close("w:numPr");
    }
    toggle(w, "w:suppressLineNumbers", p.suppress_line_numbers);
    if let Some(b) = &p.borders {
        borders(w, "w:pBdr", b, Some("w:between"), &[]);
    }
    if let Some(s) = p.shading {
        w.empty("w:shd", &[("w:val", "clear"), ("w:color", "auto"), ("w:fill", &s.hex())]);
    }
    write_tabs(w, p);
    write_text_flow(w, p);
    write_spacing(w, p);
    write_indentation(w, p);
    toggle(w, "w:contextualSpacing", p.contextual_spacing);
    toggle(w, "w:mirrorIndents", p.mirror_indents);
    if let Some(a) = p.align {
        let kashida = p.kashida.filter(|_| a == Align::Justify).map(|k| match k {
            wordcraft_doc::props::Kashida::Low => "lowKashida",
            wordcraft_doc::props::Kashida::Medium => "mediumKashida",
            wordcraft_doc::props::Kashida::High => "highKashida",
        });
        w.val("w:jc", kashida.unwrap_or(align_val(a)));
    }
    if let Some(direction) = p.text_direction {
        w.val("w:textDirection", direction.ooxml());
    }
    if let Some(t) = p.text_alignment {
        w.val("w:textAlignment", t.ooxml());
    }
    if let Some(l) = p.outline_level {
        w.val("w:outlineLvl", &n(l.min(9) as i64));
    }
    // CT_PPrBase: `w:divId` follows `w:outlineLvl` and precedes `w:cnfStyle`.
    if let Some(id) = p.div_id.as_deref().filter(|id| !id.is_empty()) {
        w.val("w:divId", id);
    }
    // [MS-DOCX] extension, after the base properties: every part root declares `w15` and lists it in `mc:Ignorable`.
    toggle(w, "w15:collapsed", p.collapsed);
}

fn write_frame(w: &mut W, p: &ParaProps, framed: bool) {
    if framed && let Some(lines) = p.drop_cap.filter(|l| *l > 0) {
        // ECMA-376 §17.3.1.11: the drop cap's frame — dropped or in the margin, the lines it
        // spans and its distance from the text (`w:hSpace`, twips).
        let kind = if p.drop_cap_margin == Some(true) { "margin" } else { "drop" };
        let lines = n(lines.min(10) as i64);
        let space = p.drop_cap_distance.filter(|d| d.is_finite() && *d > 0.0).map(|d| twips(d.min(wordcraft_doc::resolve::MAX_DROP_CAP_DISTANCE)));
        let mut a: Vec<(&str, &str)> = vec![("w:dropCap", kind), ("w:lines", &lines)];
        if let Some(h) = &space {
            a.push(("w:hSpace", h));
        }
        a.extend([("w:wrap", "around"), ("w:vAnchor", "text"), ("w:hAnchor", "text")]);
        w.empty("w:framePr", &a);
    } else if let Some(f) = &p.frame {
        let (fw, fh, fx, fy) = (f.w.map(twips), f.h.map(twips), twips(f.x), twips(f.y));
        let (hs, vs) = (twips(f.h_space), twips(f.v_space));
        let mut a: Vec<(&str, &str)> = Vec::new();
        if let Some(v) = &fw {
            a.push(("w:w", v));
        }
        if let Some(v) = &fh {
            a.push(("w:h", v));
            a.push(("w:hRule", if f.h_exact { "exact" } else { "atLeast" }));
        }
        if f.h_space > 0.0 {
            a.push(("w:hSpace", &hs));
        }
        if f.v_space > 0.0 {
            a.push(("w:vSpace", &vs));
        }
        a.push(("w:wrap", &f.wrap));
        if let Some(anchor_lock) = f.anchor_lock {
            a.push(("w:anchorLock", if anchor_lock { "1" } else { "0" }));
        }
        a.push(("w:vAnchor", &f.v_anchor));
        a.push(("w:hAnchor", &f.h_anchor));
        match &f.x_align {
            Some(x) => a.push(("w:xAlign", x)),
            None => a.push(("w:x", &fx)),
        }
        match &f.y_align {
            Some(y) => a.push(("w:yAlign", y)),
            None => a.push(("w:y", &fy)),
        }
        w.empty("w:framePr", &a);
    }
}

fn write_tabs(w: &mut W, p: &ParaProps) {
    if let Some(tabs) = &p.tabs
        && !tabs.is_empty()
    {
        w.open("w:tabs", &[]);
        for t in tabs.iter().take(64) {
            let val = match t.align {
                TabAlign::Left => "left",
                TabAlign::Center => "center",
                TabAlign::Right => "right",
                TabAlign::Decimal => "decimal",
                TabAlign::Bar => "bar",
                TabAlign::Clear => "clear",
            };
            let pos = twips(t.pos);
            match t.leader {
                TabLeader::None => w.empty("w:tab", &[("w:val", val), ("w:pos", &pos)]),
                l => w.empty("w:tab", &[("w:val", val), ("w:leader", tab_leader(l)), ("w:pos", &pos)]),
            }
        }
        w.close("w:tabs");
    }
}

fn write_text_flow(w: &mut W, p: &ParaProps) {
    toggle(w, "w:suppressAutoHyphens", p.suppress_hyphens);
    toggle(w, "w:kinsoku", p.kinsoku);
    toggle(w, "w:wordWrap", p.word_wrap);
    toggle(w, "w:overflowPunct", p.overflow_punct);
    toggle(w, "w:topLinePunct", p.top_line_punct);
    toggle(w, "w:autoSpaceDE", p.auto_space_de);
    toggle(w, "w:autoSpaceDN", p.auto_space_dn);
    toggle(w, "w:bidi", p.bidi);
    toggle(w, "w:adjustRightInd", p.adjust_right_indent);
    toggle(w, "w:snapToGrid", p.snap_to_grid);
}

fn write_spacing(w: &mut W, p: &ParaProps) {
    if p.space_before.is_some()
        || p.space_after.is_some()
        || p.space_before_lines.is_some()
        || p.space_after_lines.is_some()
        || p.line_spacing.is_some()
        || p.space_before_auto.is_some()
        || p.space_after_auto.is_some()
    {
        let before = p.space_before.map(|v| twips(v.max(0.0)));
        let after = p.space_after.map(|v| twips(v.max(0.0)));
        // Line units in hundredths of a line.
        let hundredths = |v: f32| ((if v.is_finite() { v.clamp(0.0, 132.0) } else { 0.0 } * 100.0).round() as i64).to_string();
        let (before_lines, after_lines) = (p.space_before_lines.map(hundredths), p.space_after_lines.map(hundredths));
        let line = p.line_spacing.map(|l| match l {
            LineSpacing::Multiple(m) => (n(round(m.clamp(0.06, 132.0) * 240.0)), "auto"),
            LineSpacing::AtLeast(v) => (twips(v.abs()), "atLeast"),
            LineSpacing::Exactly(v) => (twips(v.abs()), "exact"),
        });
        let mut a: Vec<(&str, &str)> = Vec::new();
        if let Some(b) = &before {
            a.push(("w:before", b));
        }
        if let Some(l) = &before_lines {
            a.push(("w:beforeLines", l));
        }
        if let Some(on) = p.space_before_auto {
            a.push(("w:beforeAutospacing", if on { "1" } else { "0" }));
        }
        if let Some(x) = &after {
            a.push(("w:after", x));
        }
        if let Some(l) = &after_lines {
            a.push(("w:afterLines", l));
        }
        if let Some(on) = p.space_after_auto {
            a.push(("w:afterAutospacing", if on { "1" } else { "0" }));
        }
        if let Some((l, r)) = &line {
            a.push(("w:line", l));
            a.push(("w:lineRule", r));
        }
        w.empty("w:spacing", &a);
    }
}

fn write_indentation(w: &mut W, p: &ParaProps) {
    let chars = [p.indent_left_chars, p.indent_right_chars, p.indent_first_chars];
    if p.indent_left.is_some() || p.indent_right.is_some() || p.indent_first.is_some() || chars.iter().any(Option::is_some) {
        let l = p.indent_left.map(twips);
        let r = p.indent_right.map(twips);
        let f = p.indent_first.map(|v| (v < 0.0, twips(v.abs())));
        // Character units in hundredths of a character.
        let hundredths = |v: f32| ((v.clamp(-1584.0, 1584.0) * 100.0).round() as i64).to_string();
        let [lc, rc, fc] = chars.map(|c| c.map(|v| (v < 0.0, hundredths(v.abs()), hundredths(v))));
        let mut a: Vec<(&str, &str)> = Vec::new();
        if let Some((_, _, v)) = &lc {
            a.push(("w:leftChars", v));
        }
        if let Some(l) = &l {
            a.push(("w:left", l));
        }
        if let Some((_, _, v)) = &rc {
            a.push(("w:rightChars", v));
        }
        if let Some(r) = &r {
            a.push(("w:right", r));
        }
        if let Some((hang, v, _)) = &fc {
            a.push((if *hang { "w:hangingChars" } else { "w:firstLineChars" }, v));
        }
        if let Some((hang, v)) = &f {
            a.push((if *hang { "w:hanging" } else { "w:firstLine" }, v));
        }
        w.empty("w:ind", &a);
    }
}

pub fn margins(w: &mut W, tag: &str, m: &[f32; 4]) {
    margin_sides(w, tag, &m.map(Some));
}

fn margin_sides(w: &mut W, tag: &str, m: &[Option<f32>; 4]) {
    w.open(tag, &[]);
    for (name, value) in ["w:top", "w:left", "w:bottom", "w:right"].iter().zip(m.iter()) {
        if let Some(v) = value {
            w.empty(name, &[("w:w", &twips(v.clamp(0.0, 1584.0))), ("w:type", "dxa")]);
        }
    }
    w.close(tag);
}

pub fn look_attrs(l: &TableLook) -> Vec<(&'static str, String)> {
    let mut bits = 0u32;
    if l.header_row {
        bits |= 0x0020;
    }
    if l.total_row {
        bits |= 0x0040;
    }
    if l.first_column {
        bits |= 0x0080;
    }
    if l.last_column {
        bits |= 0x0100;
    }
    if !l.banded_rows {
        bits |= 0x0200;
    }
    if !l.banded_columns {
        bits |= 0x0400;
    }
    let b = |v: bool| if v { "1".to_string() } else { "0".to_string() };
    vec![
        ("w:val", format!("{bits:04X}")),
        ("w:firstRow", b(l.header_row)),
        ("w:lastRow", b(l.total_row)),
        ("w:firstColumn", b(l.first_column)),
        ("w:lastColumn", b(l.last_column)),
        ("w:noHBand", b(!l.banded_rows)),
        ("w:noVBand", b(!l.banded_columns)),
    ]
}

/// `w:tblPr`, with the properties before a tracked change last when `change` gives its attributes.
pub fn tblpr(w: &mut W, t: &TableProps, change: Option<&ChangeAttrs>) {
    w.open("w:tblPr", &[]);
    tblpr_inner(w, t);
    if let (Some(a), Some(ch)) = (change, &t.fmt_change) {
        change_el(w, "w:tblPrChange", "w:tblPr", a, |w| tblpr_inner(w, &ch.old));
    }
    w.close("w:tblPr");
}

fn tblpr_inner(w: &mut W, t: &TableProps) {
    if let Some(s) = &t.style {
        w.val("w:tblStyle", s);
    }
    if let Some(f) = &t.float {
        table_float(w, f);
    }
    if t.bidi_visual {
        w.empty("w:bidiVisual", &[]);
    }
    if let Some(p) = t.width_pct {
        w.empty("w:tblW", &[("w:w", &n(round(p.clamp(0.0, 1000.0) * 50.0))), ("w:type", "pct")]);
    } else if let Some(v) = t.width {
        w.empty("w:tblW", &[("w:w", &twips(v.max(0.0))), ("w:type", "dxa")]);
    } else {
        w.empty("w:tblW", &[("w:w", "0"), ("w:type", "auto")]);
    }
    if let Some(a) = t.align {
        w.val("w:jc", align_val(if a == Align::Justify || a == Align::Distribute { Align::Left } else { a }));
    }
    cell_spacing(w, t.cell_spacing);
    if let Some(i) = t.indent {
        w.empty("w:tblInd", &[("w:w", &twips(i)), ("w:type", "dxa")]);
    }
    if let Some(b) = &t.borders {
        borders(w, "w:tblBorders", b, Some("w:insideH"), &[]);
    }
    if let Some(s) = t.shading {
        w.empty("w:shd", &[("w:val", "clear"), ("w:color", "auto"), ("w:fill", &s.hex())]);
    }
    if t.fixed {
        w.empty("w:tblLayout", &[("w:type", "fixed")]);
    }
    table_margins(w, t);
    let look = look_attrs(&t.look);
    let refs: Vec<(&str, &str)> = look.iter().map(|(k, v)| (*k, v.as_str())).collect();
    w.empty("w:tblLook", &refs);
    if let Some(c) = &t.caption {
        w.val("w:tblCaption", c);
    }
    if let Some(d) = &t.description {
        w.val("w:tblDescription", d);
    }
}

/// The tracked changes a row carries besides its formatting change, as [`trpr`] writes them.
#[derive(Default)]
pub struct RowRevisions {
    /// The change of the row's table property exceptions (`w:tblPrExChange`, §17.13.5.35).
    pub exceptions: Option<ChangeAttrs>,
    /// The row's own tracked insertion (`w:ins`, §17.13.5.17) and deletion (`w:del`, §17.13.5.12).
    pub ins: Option<ChangeAttrs>,
    pub del: Option<ChangeAttrs>,
}

/// `w:trPr` (when the row has any), with a tracked change last as for [`tblpr`]. The row's own
/// insertion and deletion are written after the row properties and before `w:trPrChange`
/// (CT_TrPr); the exceptions' change goes last in `w:tblPrEx`.
pub fn trpr(w: &mut W, r: &RowProps, change: Option<&ChangeAttrs>, revs: &RowRevisions) {
    if let Some(x) = &r.exceptions {
        tblprex(w, x, revs.exceptions.as_ref());
    }
    let (ins, del) = (revs.ins.as_ref(), revs.del.as_ref());
    let change = change.zip(r.fmt_change.as_ref());
    let gaps = r.grid_before > 0 || r.grid_after > 0 || r.w_before.is_some() || r.w_after.is_some();
    let own = r.cell_spacing.is_some() || r.align.is_some();
    if r.height.is_none()
        && !r.header
        && !r.cant_split
        && !r.header_off
        && !r.cant_split_off
        && !r.hidden
        && !gaps
        && r.div_id.is_none()
        && !own
        && change.is_none()
        && ins.is_none()
        && del.is_none()
    {
        return;
    }
    w.open("w:trPr", &[]);
    trpr_inner(w, r);
    if let Some(a) = ins {
        empty_change(w, "w:ins", a);
    }
    if let Some(a) = del {
        empty_change(w, "w:del", a);
    }
    if let Some((a, ch)) = change {
        change_el(w, "w:trPrChange", "w:trPr", a, |w| trpr_inner(w, &ch.old));
    }
    w.close("w:trPr");
}

/// A table's or row exception's `w:tblCellMar`: only the sides the file set (all four for a
/// table made in the app).
fn table_margins(w: &mut W, t: &TableProps) {
    if let Some(m) = &t.cell_margins {
        match t.cell_margin_sides {
            Some(set) => {
                let mut sides = [None; 4];
                for ((out, v), on) in sides.iter_mut().zip(m.iter()).zip(set.iter()) {
                    if *on {
                        *out = Some(*v);
                    }
                }
                margin_sides(w, "w:tblCellMar", &sides);
            }
            None => margins(w, "w:tblCellMar", m),
        }
    } else if let Some(sides) = &t.partial_cell_margins {
        margin_sides(w, "w:tblCellMar", sides);
    }
}

/// `w:tblPrEx`: only the properties the row overrides (it takes no style or float), with its
/// look only when the file stated one, and their tracked change (`w:tblPrExChange`) last.
fn tblprex(w: &mut W, t: &TableProps, change: Option<&ChangeAttrs>) {
    w.open("w:tblPrEx", &[]);
    tblprex_inner(w, t);
    if let (Some(a), Some(ch)) = (change, &t.fmt_change) {
        change_el(w, "w:tblPrExChange", "w:tblPrEx", a, |w| tblprex_inner(w, &ch.old));
    }
    w.close("w:tblPrEx");
}

/// The properties inside a `w:tblPrEx` (the row's exceptions, or the old ones in its change).
fn tblprex_inner(w: &mut W, t: &TableProps) {
    if let Some(p) = t.width_pct {
        w.empty("w:tblW", &[("w:w", &n(round(p.clamp(0.0, 1000.0) * 50.0))), ("w:type", "pct")]);
    } else if let Some(v) = t.width {
        w.empty("w:tblW", &[("w:w", &twips(v.max(0.0))), ("w:type", "dxa")]);
    }
    if let Some(a) = t.align {
        w.val("w:jc", align_val(if a == Align::Justify || a == Align::Distribute { Align::Left } else { a }));
    }
    cell_spacing(w, t.cell_spacing);
    if let Some(i) = t.indent {
        w.empty("w:tblInd", &[("w:w", &twips(i)), ("w:type", "dxa")]);
    }
    if let Some(b) = &t.borders {
        borders(w, "w:tblBorders", b, Some("w:insideH"), &[]);
    }
    if let Some(s) = t.shading {
        w.empty("w:shd", &[("w:val", "clear"), ("w:color", "auto"), ("w:fill", &s.hex())]);
    }
    if t.fixed {
        w.empty("w:tblLayout", &[("w:type", "fixed")]);
    }
    table_margins(w, t);
    if t.look_set {
        let look = look_attrs(&t.look);
        let refs: Vec<(&str, &str)> = look.iter().map(|(k, v)| (*k, v.as_str())).collect();
        w.empty("w:tblLook", &refs);
    }
}

fn trpr_inner(w: &mut W, r: &RowProps) {
    // `w:divId`, then the grid gaps, in the schema's order (as Word writes them).
    if let Some(id) = r.div_id.as_deref().filter(|id| !id.is_empty()) {
        w.val("w:divId", id);
    }
    if r.grid_before > 0 {
        w.val("w:gridBefore", &n(r.grid_before.into()));
    }
    if r.grid_after > 0 {
        w.val("w:gridAfter", &n(r.grid_after.into()));
    }
    for (name, width) in [("w:wBefore", r.w_before), ("w:wAfter", r.w_after)] {
        if let Some(v) = width {
            w.empty(name, &[("w:w", &twips(v)), ("w:type", "dxa")]);
        }
    }
    if r.cant_split {
        w.empty("w:cantSplit", &[]);
    } else if r.cant_split_off {
        w.empty("w:cantSplit", &[("w:val", "0")]);
    }
    if let Some(h) = r.height {
        let rule = match r.height_rule {
            HeightRule::Auto => "auto",
            HeightRule::AtLeast => "atLeast",
            HeightRule::Exact => "exact",
        };
        w.empty("w:trHeight", &[("w:val", &twips(h.abs())), ("w:hRule", rule)]);
    }
    if r.header {
        w.empty("w:tblHeader", &[]);
    } else if r.header_off {
        w.empty("w:tblHeader", &[("w:val", "0")]);
    }
    cell_spacing(w, r.cell_spacing);
    if let Some(a) = r.align {
        w.val("w:jc", align_val(if a == Align::Justify || a == Align::Distribute { Align::Left } else { a }));
    }
    if r.hidden {
        w.empty("w:hidden", &[]);
    }
}

/// `w:tblCellSpacing` (twips), when set.
fn cell_spacing(w: &mut W, spacing: Option<f32>) {
    if let Some(s) = spacing.filter(|s| s.is_finite()) {
        w.empty("w:tblCellSpacing", &[("w:w", &twips(s.clamp(0.0, 1584.0))), ("w:type", "dxa")]);
    }
}

/// The tracked structural change a cell carries, as [`tcpr`] writes it: `CT_TcPr` takes one of
/// `w:cellIns`, `w:cellDel` (§17.13.5.1-2) and `w:cellMerge` (§17.13.5.3).
pub enum CellRevision {
    Ins(ChangeAttrs),
    Del(ChangeAttrs),
    /// The change's attributes and the merge states it records (`w:vMerge`, `w:vMergeOrig`).
    Merge(ChangeAttrs, Option<MergeState>, Option<MergeState>),
}

/// `w:tcPr`, with the cell's insertion, deletion or merge change after its properties and a
/// tracked formatting change last, as for [`tblpr`].
pub fn tcpr(w: &mut W, c: &CellProps, change: Option<&ChangeAttrs>, rev: Option<&CellRevision>) {
    w.open("w:tcPr", &[]);
    tcpr_inner(w, c);
    match rev {
        Some(CellRevision::Ins(a)) => empty_change(w, "w:cellIns", a),
        Some(CellRevision::Del(a)) => empty_change(w, "w:cellDel", a),
        Some(CellRevision::Merge(a, now, orig)) => {
            let state = |m: &MergeState| match m {
                MergeState::Cont => "cont",
                MergeState::Rest => "rest",
            };
            let mut attrs: Vec<(&'static str, String)> = a.clone();
            attrs.extend(now.as_ref().map(|m| ("w:vMerge", state(m).to_string())));
            attrs.extend(orig.as_ref().map(|m| ("w:vMergeOrig", state(m).to_string())));
            empty_change(w, "w:cellMerge", &attrs);
        }
        None => {}
    }
    if let (Some(a), Some(ch)) = (change, &c.fmt_change) {
        change_el(w, "w:tcPrChange", "w:tcPr", a, |w| tcpr_inner(w, &ch.old));
    }
    w.close("w:tcPr");
}

fn tcpr_inner(w: &mut W, c: &CellProps) {
    match (c.width, c.width_pct) {
        (Some(v), _) => w.empty("w:tcW", &[("w:w", &twips(v.max(0.0))), ("w:type", "dxa")]),
        (None, Some(p)) => w.empty("w:tcW", &[("w:w", &n((p.clamp(0.0, 100.0) * 50.0).round() as i64)), ("w:type", "pct")]),
        (None, None) => w.empty("w:tcW", &[("w:w", "0"), ("w:type", "auto")]),
    }
    if c.span > 1 {
        w.val("w:gridSpan", &n(c.span.min(63) as i64));
    }
    match c.vmerge {
        VMerge::Restart => w.val("w:vMerge", "restart"),
        VMerge::Continue => w.empty("w:vMerge", &[]),
        VMerge::None => {}
    }
    tc_borders(w, c.borders.as_ref(), &c.diagonals);
    if let Some(s) = c.shading {
        w.empty("w:shd", &[("w:val", "clear"), ("w:color", "auto"), ("w:fill", &s.hex())]);
    } else if c.shading_auto {
        w.empty("w:shd", &[("w:val", "clear"), ("w:color", "auto"), ("w:fill", "auto")]);
    }
    if c.no_wrap {
        w.empty("w:noWrap", &[]);
    }
    if let Some(m) = &c.margins {
        margins(w, "w:tcMar", m);
    } else if let Some(m) = &c.partial_margins {
        margin_sides(w, "w:tcMar", m);
    }
    if c.text_direction.is_turned() || c.text_direction_set {
        w.val("w:textDirection", c.text_direction.ooxml());
    }
    if c.fit_text {
        w.empty("w:tcFitText", &[]);
    }
    match c.valign {
        None => {}
        Some(VAlign::Top) => w.val("w:vAlign", "top"),
        Some(VAlign::Center) => w.val("w:vAlign", "center"),
        Some(VAlign::Bottom) => w.val("w:vAlign", "bottom"),
    }
    if c.hide_mark {
        w.empty("w:hideMark", &[]);
    }
}

/// `w:tblpPr` and `w:tblOverlap` for a floating table.
fn table_float(w: &mut W, f: &TableFloat) {
    use wordcraft_doc::para::Anchor;
    let rel = |a: Anchor, text: &'static str| match a {
        Anchor::Page => "page",
        Anchor::Margin => "margin",
        _ => text,
    };
    let [left, top, right, bottom] = f.dist_from_text().map(twips);
    let fin = |v: f32| twips(if v.is_finite() { v.clamp(-31_680.0, 31_680.0) } else { 0.0 });
    let (x, y) = (fin(f.x), fin(f.y));
    let mut a: Vec<(&str, &str)> = vec![
        ("w:leftFromText", &left),
        ("w:rightFromText", &right),
        ("w:topFromText", &top),
        ("w:bottomFromText", &bottom),
        ("w:vertAnchor", rel(f.v_rel, "text")),
        ("w:horzAnchor", rel(f.h_rel, "text")),
    ];
    match f.h_align {
        Some(h) => a.push(("w:tblpXSpec", h.ooxml(true))),
        None => a.push(("w:tblpX", &x)),
    }
    match f.v_align {
        Some(v) => a.push(("w:tblpYSpec", v.ooxml(false))),
        None => a.push(("w:tblpY", &y)),
    }
    w.empty("w:tblpPr", &a);
    if !f.overlap {
        w.val("w:tblOverlap", "never");
    }
}

#[cfg(test)]
mod border_tests {
    use super::*;

    #[test]
    fn diagonal_borders_are_written_only_for_cells() {
        let diagonal = Border::default();
        let diagonals = CellDiagonals { tl2br: Some(diagonal), tr2bl: Some(diagonal) };
        // Paragraph, table and page borders have no diagonals to write.
        for tag in ["w:pBdr", "w:tblBorders", "w:pgBorders"] {
            let mut w = W::default();
            super::borders(&mut w, tag, &Borders::box_(diagonal), Some("w:insideH"), &[]);
            assert!(!w.s.contains("w:tl2br") && !w.s.contains("w:tr2bl"), "{tag}: {}", w.s);
        }
        let mut w = W::default();
        let edges = Borders { inside_v: Some(diagonal), ..Borders::default() };
        tc_borders(&mut w, Some(&edges), &diagonals);
        assert!(w.s.contains("w:tl2br") && w.s.contains("w:tr2bl"), "{}", w.s);
        // `CT_TcBorders` order: the diagonals come after `w:insideV`, `w:tl2br` first.
        let at = |name: &str| w.s.find(name).unwrap_or(usize::MAX);
        assert!(at("w:insideV") < at("w:tl2br") && at("w:tl2br") < at("w:tr2bl"), "{}", w.s);
        // A cell with only diagonals still gets its `w:tcBorders`.
        let mut w = W::default();
        tc_borders(&mut w, None, &diagonals);
        assert!(w.s.starts_with("<w:tcBorders><w:tl2br"), "{}", w.s);
    }
}
