use super::types::{
    BoxLook, Cell, Dropped, FBlock, FComment, FTable, Flow, FlowOpts, Fmt, FmtChange, Img, Inline, Kind, ListInfo, MAX_DEPTH, MAX_GROUP_DEPTH,
    MAX_LINK, MAX_RUN_STRINGS, Member, Meta, Para, RevMark, Spacing, dropped,
};
use super::{
    Arc, Block, Blocks, CharProps, Document, InlineObject, NumFormat, NumRef, OBJ, PAGE_BREAK, ParaProps, Paragraph, StyleKind, Table, TextColor,
    Underline, VMerge, VertAlign,
};
use wordcraft_doc::numbering::{Counters, ListOwners};

/// The drawing links one conversion has copied, in bytes: drawings, group members and the
/// stories in them share one budget ([`MAX_RUN_STRINGS`]), each link at most [`MAX_LINK`].
#[derive(Default)]
struct DrawingLinks {
    bytes: usize,
}

impl DrawingLinks {
    fn keep(&mut self, target: Option<&str>) -> Option<String> {
        let target = target?;
        if target.len() > MAX_LINK {
            // Reported as a dropped link.
            let _ = super::kept_link(target);
            return None;
        }
        let Some(bytes) = self.bytes.checked_add(target.len()).filter(|&n| n <= MAX_RUN_STRINGS) else {
            dropped(Dropped::RunStrings);
            return None;
        };
        let target = super::kept_link(target)?;
        self.bytes = bytes;
        Some(target.to_string())
    }
}

pub(super) fn uses_kind(blocks: &[FBlock], k: Kind, depth: usize) -> bool {
    depth <= MAX_DEPTH
        && blocks.iter().any(|b| match b {
            FBlock::Para(p) => p.kind == k,
            FBlock::Table(t) => t.rows.iter().flatten().any(|c| uses_kind(&c.blocks, k, depth + 1)),
        })
}

// ---------------------------------------------------------------------------------------------
// Document → Flow

/// Is this a monospace family name?
pub fn is_mono(font: &str) -> bool {
    let f = font.to_ascii_lowercase();
    f.contains("courier") || f.contains("mono") || f.contains("consolas") || f.contains("menlo") || f.contains("code") || f == "monaco"
}

fn is_code_style(doc: &Document, id: &str) -> bool {
    let names = |s: &str| {
        let l = s.to_ascii_lowercase().replace([' ', '-', '_'], "");
        l == "code" || l.contains("preformatted") || l == "plaintext" || l == "codeblock" || l == "sourcecode"
    };
    doc.styles.chain(id).iter().any(|s| names(&s.id) || names(&s.name)) || names(id)
}

/// Character formatting from a run's character style chain plus direct formatting (the
/// paragraph style is left out: it is expressed by the paragraph kind).
fn effective(doc: &Document, cp: &CharProps) -> CharProps {
    let mut out = CharProps::default();
    if let Some(cs) = cp.style.as_deref() {
        for s in doc.styles.chain(cs) {
            if s.kind == StyleKind::Character {
                out.overlay(&s.chr);
            }
        }
    }
    let mut direct = cp.clone();
    direct.style = None;
    out.overlay(&direct);
    out
}

fn fmt_of(doc: &Document, cp: &CharProps, in_code: bool) -> Fmt {
    let e = effective(doc, cp);
    let code = !in_code && e.font.as_deref().is_some_and(is_mono);
    Fmt {
        bold: e.bold.unwrap_or(false),
        italic: e.italic.unwrap_or(false),
        underline: e.underline.is_some_and(|u| u != Underline::None) && e.link.is_none(),
        strike: e.strike.unwrap_or(false) || e.double_strike.unwrap_or(false),
        hidden: false,
        code,
        sup: e.vert_align == Some(VertAlign::Superscript),
        sub: e.vert_align == Some(VertAlign::Subscript),
        link: e.link.as_deref().map(Arc::from),
        link_tip: e.link.as_ref().and(e.link_tip.as_deref()).map(Arc::from),
        color: match e.color {
            Some(TextColor::Rgb(c)) => Some(c),
            _ => None,
        },
        size: e.size,
        font: if code || in_code { None } else { e.shown_font().map(Arc::from) },
        background: e.highlight.and_then(|h| h.rgb()).or(e.shading.and_then(wordcraft_doc::props::Shade::rgb)),
        ins: None,
        del: None,
        fmt_change: None,
        extra: None,
    }
}

/// The flow formatting before a tracked formatting change, `old` its properties: with
/// [`FlowOpts::hidden`] and [`FlowOpts::tabs_spacing`], its hidden text, position and border too, so
/// a format writing only what the change altered sees those.
fn old_fmt(doc: &Document, look: Option<&str>, old: &CharProps, in_code: bool, opts: FlowOpts) -> Fmt {
    let mut f = fmt_of(doc, old, in_code);
    if look.is_some() {
        resolve_look(doc, look, old, &mut f);
    }
    if !opts.chars {
        f.hidden = opts.hidden && effective(doc, old).hidden == Some(true);
        let e = effective(doc, old);
        if opts.tabs_spacing {
            let (highlight, shading) = highlight_of(&e);
            let x = CharProps {
                position: e.position.filter(|v| *v != 0.0 && v.is_finite()),
                border: e.border.and_then(|b| b.drawn_line()),
                highlight,
                shading,
                ..Default::default()
            };
            f.extra = (x != CharProps::default()).then(|| Box::new(x));
        }
    }
    f
}

/// The flow formatting of a run with properties `props`: with `opts.chars`, its extra formatting,
/// its custom character style by name (only its direct formatting then its own) and a
/// monospaced font by its name.
fn run_fmt(doc: &Document, para_style: Option<&str>, look: Option<&str>, props: &CharProps, in_code: bool, opts: FlowOpts) -> Fmt {
    let mut f = fmt_of(doc, props, in_code);
    if !opts.chars {
        if opts.tabs_spacing {
            // Character spacing, underline style and colour, and the character effects RTF writes; double strikethrough is
            // its own word there, not single strikethrough.
            let e = effective(doc, props);
            let set = |v: Option<bool>| v.filter(|b| *b);
            let (highlight, shading) = highlight_of(&e);
            let x = CharProps {
                spacing: e.spacing.filter(|v| *v != 0.0 && v.is_finite()),
                caps: set(e.caps),
                small_caps: set(e.small_caps),
                outline: set(e.outline),
                shadow: set(e.shadow),
                emboss: set(e.emboss),
                engrave: set(e.engrave),
                double_strike: set(e.double_strike),
                scale: e.scale.filter(|v| *v != 100.0 && v.is_finite()),
                kern: e.kern.filter(|v| *v > 0.0 && v.is_finite()),
                position: e.position.filter(|v| *v != 0.0 && v.is_finite()),
                underline: e.underline.filter(|u| f.underline && *u != Underline::Single),
                underline_color: e.underline_color,
                no_proof: set(e.no_proof),
                web_hidden: set(e.web_hidden),
                spec_vanish: set(e.spec_vanish),
                snap_to_grid: e.snap_to_grid.filter(|b| !*b),
                // Two lines in one, horizontal in vertical and Fit Text, with their region ids.
                east_asian_layout: e.east_asian_layout.clone().filter(|l| *l != Default::default()),
                fit_text: e.fit_text.filter(|t| t.width.is_finite() && t.width > 0.0),
                emphasis: e.emphasis.filter(|m| *m != wordcraft_doc::props::EmphasisMark::None),
                border: e.border.and_then(|b| b.drawn_line()),
                highlight,
                shading,
                // The run's direction and its complex-script and East Asian formatting.
                rtl: set(e.rtl),
                font_cs: e.font_cs.clone().filter(|f| !f.is_empty()),
                font_ea: e.font_ea.clone().filter(|f| !f.is_empty()),
                size_cs: e.size_cs.filter(|s| s.is_finite()),
                bold_cs: e.bold_cs,
                italic_cs: e.italic_cs,
                // The text's languages (Latin, complex script, East Asian).
                lang: e.lang.clone().filter(|l| !l.is_empty()),
                lang_bidi: e.lang_bidi.clone().filter(|l| !l.is_empty()),
                lang_ea: e.lang_ea.clone().filter(|l| !l.is_empty()),
                ..Default::default()
            };
            if x.double_strike.is_some() {
                f.strike = e.strike.unwrap_or(false);
            }
            f.extra = (x != CharProps::default()).then(|| Box::new(x));
        }
        if opts.langs {
            // The text's languages (Latin, complex script, East Asian).
            let e = effective(doc, props);
            let (lang, lang_bidi, lang_ea) =
                (e.lang.filter(|l| !l.is_empty()), e.lang_bidi.filter(|l| !l.is_empty()), e.lang_ea.filter(|l| !l.is_empty()));
            if lang.is_some() || lang_bidi.is_some() || lang_ea.is_some() {
                let x = f.extra.get_or_insert_with(Default::default);
                (x.lang, x.lang_bidi, x.lang_ea) = (lang, lang_bidi, lang_ea);
            }
        }
        if opts.styles
            && let Some(id) = props.style.as_deref().filter(|id| is_custom_char_style(doc, id))
        {
            f.extra.get_or_insert_with(Default::default).style = Some(id.to_string());
        }
        if let Some(look) = look {
            resolve_look(doc, Some(look), props, &mut f);
        }
        return f;
    }
    let custom = props.style.as_deref().filter(|id| is_custom_char_style(doc, id));
    let direct;
    let props_now = match custom {
        Some(_) => {
            direct = CharProps { style: None, ..props.clone() };
            f = fmt_of(doc, &direct, in_code);
            &direct
        }
        None => props,
    };
    let e = effective(doc, props_now);
    f.extra = extra_of(&e);
    // Kerning on or off where it differs from the document's default.
    let kerns = |k: Option<f32>| k.is_some_and(|k| k.is_finite() && k > 0.0);
    let (kern, default) = (kerns(e.kern.or(doc.styles.default_chr.kern)), kerns(doc.styles.default_chr.kern));
    if kern != default {
        f.extra.get_or_insert_with(Default::default).kern = Some(if kern { 1.0 } else { 0.0 });
    }
    if let Some(id) = custom {
        f.extra.get_or_insert_with(Default::default).style = Some(id.to_string());
    }
    // A size stated without a complex-script size leaves the complex size to what is above it
    // (a style's, or this size where none says one): said where it isn't this size, since a
    // writer that gives every script the one size would otherwise change it.
    let sized = props.size.is_some() || custom.is_some_and(|id| doc.styles.chain(id).iter().any(|s| s.chr.size.is_some()));
    if props.size_cs.is_none() && sized && f.extra.as_ref().is_none_or(|x| x.size_cs.is_none()) {
        let cs = doc.styles.resolve_char(para_style, props).size_cs;
        if f.size != Some(cs) {
            f.extra.get_or_insert_with(Default::default).size_cs = Some(cs);
        }
    }
    if f.code {
        f.code = false;
        f.font = e.shown_font().map(Arc::from);
    }
    f
}

/// The paragraph style whose character formatting a paragraph of `kind` with style `style` states
/// ([`FlowOpts::style_look`]): its own when the document defines it, else Normal. A rule has no
/// text to state it for.
fn look_style<'a>(doc: &Document, style: Option<&'a str>, kind: Kind, opts: FlowOpts) -> Option<&'a str> {
    if !opts.style_look || opts.chars || kind == Kind::Rule {
        return None;
    }
    let defined = |id: &&str| doc.styles.get(id).is_some_and(|s| s.kind == wordcraft_doc::styles::StyleKind::Paragraph);
    Some(style.filter(defined).unwrap_or("Normal"))
}

/// Of `look` ([`look_style`]), the style whose paragraph formatting a paragraph of `kind` states
/// too: one of the document's own, or the built-in style a heading, title, quote or code paragraph
/// stands for. Normal's paragraph formatting is left to the paragraph.
fn para_look_style<'a>(doc: &Document, look: Option<&'a str>, kind: Kind) -> Option<&'a str> {
    look.filter(|id| kind != Kind::Normal || is_custom_style(doc, id))
}

/// `f`, the flow formatting of a run with properties `props`, with its bold, italic, underline,
/// strikethrough, font, size and colour as they resolve in a paragraph of style `para_style`
/// (document defaults, the paragraph style chain, the character style chain, direct formatting).
/// A link keeps its own underline and colour.
fn resolve_look(doc: &Document, para_style: Option<&str>, props: &CharProps, f: &mut Fmt) {
    let rc = doc.styles.resolve_char(para_style, props);
    f.bold = rc.bold;
    f.italic = rc.italic;
    // Double strikethrough is its own word where the run's extra formatting holds it.
    let double_apart = f.extra.as_ref().is_some_and(|x| x.double_strike.is_some());
    f.strike = rc.strike || (rc.double_strike && !double_apart);
    if f.link.is_none() {
        f.underline = rc.underline != Underline::None;
        f.color = match rc.color {
            TextColor::Rgb(c) => Some(c),
            _ => None,
        };
        let style = Some(rc.underline).filter(|u| f.underline && *u != Underline::Single);
        if style.is_some() || f.extra.as_ref().is_some_and(|x| x.underline.is_some()) {
            f.extra.get_or_insert_with(Default::default).underline = style;
        }
    }
    f.size = Some(rc.size).filter(|s| s.is_finite());
    if !f.code && !rc.font.is_empty() {
        f.font = Some(Arc::from(rc.font.as_str()));
    }
    // All caps and small caps, which only the extra formatting holds.
    if rc.caps || rc.small_caps || f.extra.as_ref().is_some_and(|x| x.caps.is_some() || x.small_caps.is_some()) {
        let x = f.extra.get_or_insert_with(Default::default);
        x.caps = rc.caps.then_some(true);
        x.small_caps = rc.small_caps.then_some(true);
    }
}

/// The character formatting paragraph style `para_style` of `doc` gives text without formatting
/// of its own (`None`: Normal's), as [`FlowOpts::style_look`] resolves runs.
pub fn style_look(doc: &Document, para_style: Option<&str>) -> Fmt {
    let mut f = Fmt::default();
    resolve_look(doc, para_style, &CharProps::default(), &mut f);
    f
}

/// `out`, a flow paragraph of document paragraph `p`, when its formatting is stated (`look`, its
/// style: [`FlowOpts::style_look`]), with its effective alignment, spacing, indents and keeps: its own
/// where it sets them, else its style chain's where those differ from none. A list paragraph
/// keeps its list level's left and first-line indents unless it sets its own.
fn state_para_look(doc: &Document, look: Option<&str>, p: &ParaProps, out: &mut Para) {
    if look.is_none() {
        return;
    }
    use wordcraft_doc::props::{Align, LineSpacing};
    let rp = doc.styles.resolve_para(p);
    let some = |v: f32| (v != 0.0 && v.is_finite()).then_some(v);
    out.align = p.align.or(Some(rp.align).filter(|a| *a != Align::Left));
    let s = &mut out.spacing;
    s.before = p.space_before.or(some(rp.space_before));
    s.after = p.space_after.or(some(rp.space_after));
    s.right = p.indent_right.or(some(rp.indent_right));
    if out.list.is_none() {
        s.left = p.indent_left.or(some(rp.indent_left));
        s.first = p.indent_first.or(some(rp.indent_first));
    }
    s.line = p.line_spacing.or(Some(rp.line_spacing).filter(|l| *l != LineSpacing::Multiple(1.0)));
    out.keep_next = rp.keep_next;
    out.page_break |= rp.page_break_before;
    if rp.keep_lines {
        out.extra.get_or_insert_with(Default::default).keep_lines = Some(true);
    }
}

/// The highlight in `e` (effective character properties) and, with one, the shading under it;
/// without a highlight the shading is [`Fmt::background`] alone.
fn highlight_of(e: &CharProps) -> (Option<wordcraft_doc::props::Highlight>, Option<wordcraft_doc::props::Shade>) {
    let highlight = e.highlight.filter(|h| h.rgb().is_some());
    (highlight, highlight.and(e.shading.and_then(wordcraft_doc::props::Shade::rgb)).map(wordcraft_doc::props::Shade::Color))
}

/// The formatting in `e` (effective character properties) that only [`Fmt::extra`] holds;
/// `None` when it sets none of it.
fn extra_of(e: &CharProps) -> Option<Box<CharProps>> {
    let set = |v: Option<bool>| v.filter(|b| *b);
    let (highlight, shading) = highlight_of(e);
    let x = CharProps {
        // What it turns off, over what the style of its paragraph or span turns on, too.
        bold: e.bold.filter(|b| !*b),
        italic: e.italic.filter(|b| !*b),
        strike: e.strike.filter(|b| !*b),
        underline: e.underline.filter(|u| *u != Underline::Single),
        underline_color: e.underline_color,
        double_strike: set(e.double_strike),
        caps: e.caps,
        small_caps: e.small_caps,
        hidden: set(e.hidden),
        spacing: e.spacing.filter(|v| *v != 0.0 && v.is_finite()),
        scale: e.scale.filter(|v| *v != 100.0 && v.is_finite()),
        emphasis: e.emphasis.filter(|m| *m != wordcraft_doc::props::EmphasisMark::None),
        position: e.position.filter(|v| *v != 0.0 && v.is_finite()),
        outline: set(e.outline),
        shadow: set(e.shadow),
        emboss: set(e.emboss),
        engrave: set(e.engrave),
        border: e.border.and_then(|b| b.drawn_line()),
        lang: e.lang.clone().filter(|l| !l.is_empty()),
        rtl: set(e.rtl),
        font_cs: e.font_cs.clone().filter(|f| !f.is_empty()),
        font_ea: e.font_ea.clone().filter(|f| !f.is_empty()),
        size_cs: e.size_cs.filter(|s| s.is_finite()),
        bold_cs: e.bold_cs,
        italic_cs: e.italic_cs,
        lang_bidi: e.lang_bidi.clone().filter(|l| !l.is_empty()),
        lang_ea: e.lang_ea.clone().filter(|l| !l.is_empty()),
        no_proof: set(e.no_proof),
        snap_to_grid: e.snap_to_grid.filter(|b| !*b),
        east_asian_layout: e.east_asian_layout.clone().filter(|l| *l != Default::default()),
        highlight,
        shading,
        ..Default::default()
    };
    (x != CharProps::default()).then(|| Box::new(x))
}

/// Whether character style `id` of `doc` is one of its own rather than one WordCraft gives links,
/// note and comment marks or placeholders.
pub fn is_custom_char_style(doc: &Document, id: &str) -> bool {
    !is_fixed_char_style(id) && doc.styles.get(id).is_some_and(|s| s.kind == wordcraft_doc::styles::StyleKind::Character)
}

/// Whether character style id `id` is one the flow model's formatting, links and notes stand
/// for rather than one of a document's own (see [`is_custom_char_style`]).
pub fn is_fixed_char_style(id: &str) -> bool {
    ["DefaultParagraphFont", "Hyperlink", "FollowedHyperlink", "FootnoteReference", "EndnoteReference", "CommentReference", "PlaceholderText"]
        .contains(&id)
}

/// Whether paragraph style `id` of `doc` is one of its own rather than one the flow model's
/// paragraph kinds, lists and notes stand for (Normal, the headings, Title, Quote, Code, List
/// Paragraph, the note texts).
pub fn is_custom_style(doc: &Document, id: &str) -> bool {
    !is_fixed_style(id) && doc.styles.get(id).is_some_and(|s| s.kind == wordcraft_doc::styles::StyleKind::Paragraph)
}

/// Whether paragraph style id `id` is one the flow model's paragraph kinds and notes stand for
/// rather than one of a document's own (see [`is_custom_style`]).
pub fn is_fixed_style(id: &str) -> bool {
    // The styles the kinds stand for, and the names formats write fixed styles under.
    let kinds =
        ["Normal", "Title", "Quote", super::types::CODE_STYLE, "FootnoteText", "EndnoteText", "Standard", "Footnote", "Endnote", "Quotations"];
    let heading = id.strip_prefix("Heading").is_some_and(|n| n.len() == 1 && n.chars().all(|c| c.is_ascii_digit()));
    heading || kinds.contains(&id)
}

/// Whether `doc`'s tab stops are measured from each paragraph's indent (an ODF document whose
/// file says so): [`Para::extra`]'s tab stops then are too.
pub fn tabs_from_indent(doc: &Document) -> bool {
    doc.settings.odf.is_some_and(|o| o.tabs_from_indent)
}

/// [`Para::extra`] as `opts` asks for it: all of it ([`FlowOpts::paras`]), the paragraph's own
/// tab stops ([`FlowOpts::tabs_spacing`]), widow/orphan control ([`FlowOpts::widow`]), shading
/// ([`FlowOpts::shading`]), indents in characters ([`FlowOpts::indent_chars`]), other flags
/// ([`FlowOpts::para_flags`]) and custom style ([`FlowOpts::styles`]) alone, or nothing.
fn flow_para_extra(doc: &Document, p: &wordcraft_doc::props::ParaProps, opts: FlowOpts) -> Option<Box<wordcraft_doc::props::ParaProps>> {
    if opts.paras {
        return para_extra(doc, p);
    }
    let tabs = p.tabs.clone().filter(|t| opts.tabs_spacing && !t.is_empty());
    let widow_control = p.widow_control.filter(|_| opts.widow);
    let mut x = wordcraft_doc::props::ParaProps { tabs, widow_control, ..Default::default() };
    if opts.para_flags {
        x.contextual_spacing = p.contextual_spacing;
        x.mirror_indents = p.mirror_indents;
        x.space_before_auto = p.space_before_auto;
        x.space_after_auto = p.space_after_auto;
        x.space_before_lines = p.space_before_lines;
        x.space_after_lines = p.space_after_lines;
        x.suppress_hyphens = p.suppress_hyphens;
        x.snap_to_grid = p.snap_to_grid;
        x.keep_lines = p.keep_lines;
        x.suppress_line_numbers = p.suppress_line_numbers;
        x.kinsoku = p.kinsoku;
        x.word_wrap = p.word_wrap;
        x.overflow_punct = p.overflow_punct;
        x.auto_space_de = p.auto_space_de;
        x.auto_space_dn = p.auto_space_dn;
        x.text_alignment = p.text_alignment;
        x.bidi = p.bidi.filter(|b| *b);
    }
    // Kept for every format: the writers that know no kashida write plain justification.
    x.kashida = p.kashida.filter(|_| p.align == Some(wordcraft_doc::Align::Justify));
    // A format that doesn't write the document's styles states a style's shading too.
    x.shading = match (opts.shading, opts.styles) {
        (false, _) => None,
        (true, true) => p.shading,
        (true, false) => p.shading.or_else(|| doc.styles.resolve_para(p).shading),
    };
    if opts.indent_chars {
        x.indent_left_chars = p.indent_left_chars;
        x.indent_right_chars = p.indent_right_chars;
        x.indent_first_chars = p.indent_first_chars;
    }
    if let Some(lines) = p.drop_cap.filter(|l| opts.frames && *l > 0) {
        (x.drop_cap, x.drop_cap_margin, x.drop_cap_distance) = (Some(lines), p.drop_cap_margin, p.drop_cap_distance);
    } else {
        x.frame = p.frame.clone().filter(|_| opts.frames);
    }
    x.style = p.style.clone().filter(|id| opts.styles && is_custom_style(doc, id));
    if opts.auto_space {
        let rp = doc.styles.resolve_para(p);
        x.auto_space_de = (!rp.auto_space_de).then_some(false);
        x.auto_space_dn = (!rp.auto_space_dn).then_some(false);
        x.adjust_right_indent = (!rp.adjust_right_indent).then_some(false);
    }
    (x != wordcraft_doc::props::ParaProps::default()).then(|| Box::new(x))
}

/// `extra` with the outline level of `p`, a paragraph of `kind`, when it is apart from a heading
/// style and `opts` keeps it so ([`FlowOpts::outline_apart`]).
fn outline_apart(
    doc: &Document,
    p: &wordcraft_doc::props::ParaProps,
    kind: Kind,
    opts: FlowOpts,
    mut extra: Option<Box<wordcraft_doc::props::ParaProps>>,
) -> Option<Box<wordcraft_doc::props::ParaProps>> {
    if opts.outline_apart
        && !matches!(kind, Kind::Heading(_))
        && let Some(l) = doc.styles.resolve_para(p).outline_level.filter(|l| *l < 9)
    {
        extra.get_or_insert_with(Default::default).outline_level = Some(l);
    }
    extra
}

/// The paragraph formatting only [`Para::extra`] holds that `p` sets itself; `None` when none.
fn para_extra(doc: &Document, p: &wordcraft_doc::props::ParaProps) -> Option<Box<wordcraft_doc::props::ParaProps>> {
    let tabs = p.tabs.clone().filter(|t| !t.is_empty()).map(|mut tabs| {
        // Measured from the paragraph's indent where the document measures them so (ODT).
        if tabs_from_indent(doc) {
            let indent = doc.styles.resolve_para(p).indent_left;
            for t in &mut tabs {
                t.pos = (t.pos - indent).clamp(-1584.0, 1584.0);
            }
        }
        tabs
    });
    let style = p.style.clone().filter(|id| is_custom_style(doc, id));
    // Its own, else its custom style's: the kind doesn't say (it stops at Heading 6, and is the
    // heading style's where the style is based on one).
    let outline_level = p.outline_level.or_else(|| style.as_ref().and_then(|_| doc.styles.resolve_para(p).outline_level));
    let x = wordcraft_doc::props::ParaProps {
        tabs,
        shading: p.shading,
        style,
        contextual_spacing: p.contextual_spacing,
        bidi: p.bidi.filter(|b| *b),
        drop_cap: p.drop_cap.filter(|l| *l > 1),
        drop_cap_distance: p.drop_cap_distance.filter(|_| p.drop_cap.is_some_and(|l| l > 1)),
        // Not kept: only over a custom style, which may keep them.
        keep_lines: p.keep_lines.filter(|k| *k || p.style.as_deref().is_some_and(|id| is_custom_style(doc, id))),
        suppress_line_numbers: p.suppress_line_numbers,
        outline_level,
        widow_control: p.widow_control.filter(|w| !*w),
        // Hyphenated (the document hyphenates and the paragraph doesn't opt out): `Some(false)`.
        suppress_hyphens: (doc.settings.auto_hyphenation && p.suppress_hyphens != Some(true)).then_some(false),
        // East Asian typography and font alignment, as stated.
        snap_to_grid: p.snap_to_grid,
        kinsoku: p.kinsoku,
        word_wrap: p.word_wrap,
        overflow_punct: p.overflow_punct,
        auto_space_de: p.auto_space_de,
        auto_space_dn: p.auto_space_dn,
        text_alignment: p.text_alignment,
        kashida: p.kashida,
        ..Default::default()
    };
    (x != wordcraft_doc::props::ParaProps::default()).then(|| Box::new(x))
}

/// Revision `i` as a flow mark (unknown author and date when there is none).
fn rev_mark(doc: &Document, i: u32) -> RevMark {
    doc.revisions.get(i as usize).map(|r| RevMark { author: r.author.clone(), date: r.date.clone(), id: Some(i) }).unwrap_or_default()
}

/// The insertion and deletion `cp` tracks, as flow marks.
fn rev_marks(doc: &Document, cp: &CharProps) -> (Option<RevMark>, Option<RevMark>) {
    (cp.ins.map(|i| rev_mark(doc, i)), cp.del.map(|i| rev_mark(doc, i)))
}

/// Paragraph kind and list membership of a document paragraph.
pub fn para_kind(doc: &Document, p: &Paragraph) -> (Kind, Option<ListInfo>) {
    let blank = p.plain_text().trim().is_empty() && p.objects.iter().all(|o| o.is_marker());
    let (kind, list) = props_kind(doc, &p.props, blank, false);
    (kind, list.filter(|_| wordcraft_doc::numbering::takes_list_number(p)))
}

/// Paragraph kind and list membership of paragraph properties; `blank` = the paragraph shows
/// nothing (a bottom border then makes it a rule); with `outline_apart` an outline level alone
/// doesn't make a heading ([`FlowOpts::outline_apart`]).
fn props_kind(doc: &Document, props: &ParaProps, blank: bool, outline_apart: bool) -> (Kind, Option<ListInfo>) {
    let rp = doc.styles.resolve_para(props);
    let style = props.style.as_deref().unwrap_or("Normal");
    // A heading's kind is its style's (Heading 2 looks as Heading 2 whatever its outline level,
    // which the paragraph may set apart); else its outline level's.
    let style_level =
        doc.styles.chain(style).iter().find_map(|s| s.id.strip_prefix("Heading").and_then(|n| n.parse::<u8>().ok()).filter(|n| (1..=9).contains(n)));
    let kind = if let Some(l) = style_level.filter(|_| rp.outline_level.is_some()) {
        Kind::Heading(l.min(6))
    } else if let Some(l) = rp.outline_level.filter(|_| !outline_apart) {
        Kind::Heading((l + 1).min(6))
    } else if doc.styles.chain(style).iter().any(|s| s.id == "Title") {
        Kind::Title
    } else if doc.styles.chain(style).iter().any(|s| s.id == "Quote" || s.id == "IntenseQuote") {
        Kind::Quote
    } else if is_code_style(doc, style) {
        Kind::Code
    } else if blank && rp.borders.and_then(|b| b.bottom).is_some_and(|b| b.is_drawn()) {
        Kind::Rule
    } else {
        Kind::Normal
    };
    let list = rp.numbering.and_then(|n| {
        let lv = doc.numbering.level(n.num, n.level)?;
        Some(ListInfo {
            ordered: !matches!(lv.format, NumFormat::Bullet | NumFormat::None),
            level: n.level.min(8),
            // The list's own start for the level (`w:lvlOverride/w:startOverride`, ECMA-376
            // 17.9.26) before its definition's.
            start: doc.numbering.num(n.num).and_then(|x| x.start_overrides.iter().find(|(l, _)| *l == n.level).map(|(_, v)| *v)).unwrap_or(lv.start),
            list: n.num,
            label: Some(super::types::Label {
                chr: super::types::LabelChr::of(&lv.chr),
                sequential_letters: lv.sequential_letters,
                ..super::types::Label::of_level(lv.format, &lv.text).placed(lv.indent, lv.hanging, lv.align)
            }),
            // A numbered label's own font (a bullet's is its glyph's); a name too long to keep
            // inline is left out.
            font: lv.chr.font.as_deref().filter(|_| !matches!(lv.format, NumFormat::Bullet | NumFormat::None)).and_then(super::types::LabelFont::new),
        })
    });
    (kind, list)
}

fn media_ext(key: &str, data: &[u8]) -> String {
    match image::guess_format(data) {
        Ok(image::ImageFormat::Png) => "png".into(),
        Ok(image::ImageFormat::Jpeg) => "jpeg".into(),
        Ok(image::ImageFormat::Gif) => "gif".into(),
        Ok(image::ImageFormat::WebP) => "webp".into(),
        Ok(image::ImageFormat::Bmp) => "bmp".into(),
        _ => key.rsplit('.').next().filter(|e| e.len() <= 5 && *e != key).unwrap_or("png").to_ascii_lowercase(),
    }
}

/// The flow inlines for a note reference, comment mark or field `o` of `doc`, when `opts` asks
/// for them; `None` for other objects. `f` is the formatting of the run `o` is in.
fn rich_inlines(doc: &Document, o: &InlineObject, f: &Fmt, opts: FlowOpts, links: &mut DrawingLinks) -> Option<Vec<Inline>> {
    Some(match o {
        InlineObject::NoteRef { kind, id, custom } if opts.notes => {
            // The note's content without its own mark (a note holds no notes).
            let story = doc.parts.get(id).map(|part| &part.blocks);
            let mut blocks = story
                .map(|b| flow_blocks(doc, b, 0, FlowOpts { notes: false, ..opts }, &mut ListCount::new(doc, Counters::default()), links))
                .unwrap_or_default();
            // The space after the mark is the mark's (see `to_doc`'s `note`); a tab or more
            // spaces there are the note's own.
            if let Some(FBlock::Para(first)) = blocks.first_mut() {
                let k = first.inlines.iter().take_while(|i| matches!(i, Inline::Text(t, _) if t.is_empty())).count();
                first.inlines.drain(..k);
                if let Some(Inline::Text(t, _)) = first.inlines.first_mut()
                    && t.starts_with(' ')
                {
                    t.remove(0);
                }
            }
            let endnote = *kind == wordcraft_doc::para::NoteKind::Endnote;
            vec![Inline::Note { endnote, custom: custom.clone(), blocks, fmt: f.clone() }]
        }
        // The comment, then the replies in its thread (replies to replies too, each answering the
        // comment that starts the thread), which have no place of their own.
        InlineObject::CommentStart { id } if opts.comments => {
            let Some(c) = doc.comments.get(id) else { return Some(Vec::new()) };
            let mut out = vec![Inline::Comment { id: *id, comment: Box::new(flow_comment(doc, c, None, opts, links)) }];
            let mut thread = std::collections::BTreeSet::from([*id]);
            let mut k = 0;
            while let Some(Inline::Comment { id: at, .. }) = out.get(k) {
                let at = *at;
                k += 1;
                for (rid, r) in doc.comments.iter().filter(|(_, r)| r.parent == Some(at)) {
                    if thread.insert(*rid) {
                        out.push(Inline::Comment { id: *rid, comment: Box::new(flow_comment(doc, r, Some(*id), opts, links)) });
                    }
                }
            }
            out
        }
        InlineObject::CommentEnd { id } if opts.comments => {
            if doc.comments.contains_key(id) {
                vec![Inline::CommentEnd(*id)]
            } else {
                Vec::new()
            }
        }
        // A text box's content, without notes, comments or boxes of its own.
        // A drawing shape, text box or group (pictures have their own place below).
        InlineObject::Shape { .. } | InlineObject::Group { .. } if opts.boxes => {
            let mut inline = drawing_inline(doc, o, opts, 0, (1.0, 1.0), links)?;
            if let Inline::Shape { link, .. } | Inline::Group { link, .. } = &mut inline {
                *link = links.keep(f.link.as_deref());
            }
            vec![inline]
        }
        InlineObject::FieldStart { instr, .. } if opts.fields => vec![Inline::FieldStart(instr.clone())],
        InlineObject::FieldEnd if opts.fields => vec![Inline::FieldEnd],
        // Where a bookmark ends, so it covers its text (Word's `_GoBack` is the last edit's spot).
        InlineObject::BookmarkEnd { name } if opts.fields && name != "_GoBack" => vec![Inline::AnchorEnd(name.clone())],
        InlineObject::Field { instr, result, locked, form, .. } if opts.fields => {
            vec![Inline::Field { instr: instr.clone(), result: result.clone(), fmt: f.clone(), locked: *locked, form: form.clone() }]
        }
        _ => return None,
    })
}

/// Comment `c` (a reply to `parent`) of `doc` as a flow comment: its text holds no comments or
/// notes of its own.
/// The flow inline for picture, shape or group `o` of `doc` (a member of groups `depth` deep),
/// its size scaled by `scale` (a group's members are in its own coordinates). A shape or text
/// box keeps its text, but not notes, comments or boxes of its own. `None` for what a flow has
/// no drawing for: a freeform's paths, a picture whose data is missing.
fn drawing_inline(doc: &Document, o: &InlineObject, opts: FlowOpts, depth: usize, scale: (f32, f32), links: &mut DrawingLinks) -> Option<Inline> {
    use wordcraft_doc::para::ShapeKind;
    let (sx, sy) = scale;
    match o {
        // A freeform needs its paths.
        InlineObject::Shape { kind, w, h, float, story, fill, stroke, stroke_width, extra, freeform, .. }
            if *kind != ShapeKind::Freeform || freeform.is_some() =>
        {
            // A connector stays one in formats that glue them (ODT, with boxes); elsewhere it is a
            // straight line.
            let kind = match kind {
                ShapeKind::StraightConnector | ShapeKind::ElbowConnector | ShapeKind::CurvedConnector if !opts.boxes => ShapeKind::Line,
                k => *k,
            };
            let inner = FlowOpts { notes: false, comments: false, boxes: false, ..opts };
            let part = story.and_then(|id| doc.parts.get(&id));
            let blocks =
                part.map(|p| flow_blocks(doc, &p.blocks, 0, inner, &mut ListCount::new(doc, Counters::default()), links)).unwrap_or_default();
            let look = BoxLook {
                fill: fill.clone().filter(|_| kind != ShapeKind::Line),
                line: stroke.filter(|_| stroke_width.is_finite() && *stroke_width > 0.0).map(|c| (c, stroke_width.min(12.0))),
                dash: extra.dash.clone(),
                arrows: (extra.arrow_start, extra.arrow_end),
                inset: part.and_then(|p| p.body.inset.is_some().then(|| p.body.insets_pt())),
                auto_fit: part.is_some_and(|p| p.body.auto_fit),
                vert: part.map(|p| p.body.vert).unwrap_or_default(),
                anchor: part.map(|p| p.body.anchor).unwrap_or_default(),
                // Kept only while it is still the freeform it was read as.
                geometry: extra.odf_geometry.clone().filter(|_| (kind == ShapeKind::Freeform && freeform.is_some()) || kind == ShapeKind::Rectangle),
                conn: (opts.boxes && (extra.id != 0 || extra.start.is_some() || extra.end.is_some()))
                    .then(|| Box::new(crate::model::Conn { id: extra.id, start: extra.start, end: extra.end })),
                // A text box is named after its story; a linked one names the box it continues in.
                chain: story.filter(|_| opts.boxes).map(|id| {
                    let next = part.and_then(|p| p.body.next).map(|n| format!("Frame{n}"));
                    Box::new(crate::model::Chain { name: format!("Frame{id}"), next })
                }),
            };
            let path = freeform.clone().filter(|_| kind == ShapeKind::Freeform);
            Some(Inline::Shape { kind, w: w * sx, h: h * sy, float: kept_float(float), blocks, look, path, link: None })
        }
        InlineObject::Image { media, w, h, alt, float, ole, crop, fx } => {
            let data = doc.media.get(media)?;
            let alt = if o.is_decorative() { "" } else { alt.as_str() };
            Some(Inline::Image(Img {
                link: None,
                data: data.clone(),
                ext: media_ext(media, data),
                w: w * sx,
                h: h * sy,
                alt: alt.to_string(),
                float: kept_float(float),
                object: ole.as_deref().filter(|_| opts.boxes).and_then(|e| super::odf_object::load(doc, e)),
                ole: ole.as_deref().and_then(|e| super::ole_object::load(doc, e)),
                crop: if opts.paras || opts.crop { *crop } else { [0.0; 4] },
                title: float.alt.title.clone(),
                fx: fx.clamped(),
            }))
        }
        InlineObject::Group { w, h, float, ch_w, ch_h, children, .. } if depth <= MAX_GROUP_DEPTH => {
            let ratio = |outer: f32, inner: f32| {
                let r = outer / inner;
                if r.is_finite() && r > 0.0 { r } else { 1.0 }
            };
            let inner = (sx * ratio(*w, *ch_w), sy * ratio(*h, *ch_h));
            let members: Vec<Member> = children
                .iter()
                .filter_map(|c| {
                    drawing_inline(doc, &c.obj, opts, depth + 1, inner, links).map(|inline| Member {
                        link: links.keep(c.link.as_deref()),
                        x: c.x * inner.0,
                        y: c.y * inner.1,
                        inline,
                    })
                })
                .collect();
            (!members.is_empty()).then(|| Inline::Group { w: w * sx, h: h * sy, float: kept_float(float), members, link: None })
        }
        _ => None,
    }
}

/// The placement a flow keeps for a drawing: when it floats, or turns or mirrors it in line.
fn kept_float(f: &wordcraft_doc::para::Float) -> Option<Box<wordcraft_doc::para::Float>> {
    let turned = f.rot.is_finite() && f.rot.rem_euclid(360.0) > 0.001 && f.rot.rem_euclid(360.0) < 359.999;
    (f.wrap != wordcraft_doc::para::Wrap::Inline || turned || f.flip_h || f.flip_v).then(|| Box::new(f.clone()))
}

fn flow_comment(doc: &Document, c: &wordcraft_doc::Comment, parent: Option<u32>, opts: FlowOpts, links: &mut DrawingLinks) -> FComment {
    let story = doc.parts.get(&c.part).map(|p| &p.blocks);
    let blocks = story
        .map(|b| flow_blocks(doc, b, 0, FlowOpts { notes: false, comments: false, ..opts }, &mut ListCount::new(doc, Counters::default()), links))
        .unwrap_or_default();
    FComment { author: c.author.clone(), initials: c.initials.clone(), date: c.date.clone(), resolved: c.resolved, parent, blocks }
}

/// Whether `li`, the list of heading `p`, is the number its outline level has from its heading
/// style's list, not a list of its own: it states that level, and the heading style of that level
/// numbers with that list there. Past Heading 6 no such style gives the written outline a number.
/// A list over the same definition as the style's counts on with it (Word's rule), so it is that
/// number too.
fn numbered_by_outline(doc: &Document, p: &Paragraph, li: &ListInfo) -> bool {
    p.props.outline_level == Some(li.level) && li.level < 6 && outline_list(doc, li.list, li.level)
}

/// Whether list `num` at `level` is the heading numbering of that level: the list Heading
/// `level + 1` numbers with, or another over the same definition.
fn outline_list(doc: &Document, num: u32, level: u8) -> bool {
    let Some(s) = doc.styles.para_style_props(&format!("Heading{}", level + 1)).0.numbering.filter(|s| s.level == level) else { return false };
    let of = |n: u32| doc.numbering.num(n).map(|x| x.abstract_id);
    s.num == num || (of(num).is_some() && of(num) == of(s.num))
}

/// The restart of a heading numbered through its own list over its heading style's definition
/// (as Word restarts a numbered heading) with a start of its own at its level: the number it shows.
fn outline_restart(doc: &Document, p: &Paragraph, kind: Kind) -> Option<Option<u32>> {
    let n = p.props.numbering.filter(|n| n.num != 0 && n.level < 6)?;
    if !matches!(kind, Kind::Heading(_)) || doc.styles.resolve_para(&p.props).outline_level != Some(n.level) || !outline_list(doc, n.num, n.level) {
        return None;
    }
    let start = doc.numbering.num(n.num)?.start_overrides.iter().find(|(l, _)| *l == n.level).map(|(_, v)| *v)?;
    Some(Some(start))
}

/// A paragraph's list membership as the flow keeps it: without the list's identity and label
/// unless `opts` asks for them, and none for a heading numbered only through its style or
/// [`numbered_by_outline`] (or restarting it, [`outline_restart`]), which a format with heading
/// numbering of its own (ODT's outline style) numbers instead, in its first six levels.
fn flow_list(doc: &Document, kind: Kind, list: Option<ListInfo>, p: &Paragraph, opts: FlowOpts) -> Option<ListInfo> {
    if !wordcraft_doc::numbering::takes_list_number(p) {
        return None;
    }
    let mut li = list?;
    if !opts.lists {
        li.list = 0;
        if !opts.labels {
            li.label = None;
        }
    } else if matches!(kind, Kind::Heading(_))
        && li.level < 6
        && (p.props.numbering.is_none() || numbered_by_outline(doc, p, &li) || outline_restart(doc, p, kind).is_some())
    {
        return None;
    }
    Some(li)
}

/// The spacing and indents a paragraph sets itself (its style's are not included).
fn direct_spacing(p: &wordcraft_doc::props::ParaProps) -> Spacing {
    Spacing {
        before: p.space_before,
        after: p.space_after,
        line: p.line_spacing,
        left: p.indent_left,
        right: p.indent_right,
        first: p.indent_first,
        ..Default::default()
    }
}

/// A document paragraph as flow paragraphs: a page break character inside the text ends the
/// paragraph, and the text after it starts a new one that carries `page_break`.
/// An object's text in the flow: ASK and SET show nothing, whatever result they hold.
fn shown_text(o: &InlineObject) -> &str {
    match o {
        InlineObject::Field { instr, .. } if super::shows_nothing(instr) => "",
        o => o.plain_text(),
    }
}

/// List counters for one flow, with the paragraph styles that own each list level, built once.
struct ListCount {
    counters: Counters,
    owners: ListOwners,
}

impl ListCount {
    fn new(doc: &Document, counters: Counters) -> Self {
        ListCount { counters, owners: ListOwners::new(&doc.styles, &doc.numbering) }
    }

    /// For one paragraph flowed alone: its counters start afresh, and every list paragraph counts.
    fn lone() -> Self {
        ListCount { counters: Counters::default(), owners: ListOwners::default() }
    }
}

pub fn flow_paras(doc: &Document, p: &Paragraph) -> Vec<Para> {
    flow_paras_in(doc, p, FlowOpts::default(), &mut ListCount::lone(), &mut DrawingLinks::default())
}

/// [`flow_paras`] with what `opts` keeps, for a story built apart from the body (a note's or
/// comment's text) that must keep what the body keeps.
pub fn flow_paras_with(doc: &Document, p: &Paragraph, opts: FlowOpts) -> Vec<Para> {
    flow_paras_in(doc, p, opts, &mut ListCount::lone(), &mut DrawingLinks::default())
}

/// Count `p` in `counters` as the page counts list paragraphs, in document order: its list's
/// counters advance. The values of its list's levels then, when it is a numbered item.
/// Only a paragraph whose list level `owners` counts for it takes a number ([`ListOwners`]).
pub fn count_list_para(doc: &Document, owners: &ListOwners, p: &Paragraph, counters: &mut Counters) -> Option<(NumRef, [u32; 9])> {
    let n = owners.counted_numbering(&doc.styles, &p.props).filter(|_| wordcraft_doc::numbering::takes_list_number(p))?;
    counters.next_label(&doc.numbering, n.num, n.level)?;
    Some((n, counters.values(&doc.numbering, n.num)?))
}

/// [`flow_paras`]; `tracked` keeps tracked changes: deleted text stays, and text carries its
/// insertion and deletion marks. `counters` count the document's list paragraphs so far.
fn flow_paras_in(doc: &Document, p: &Paragraph, opts: FlowOpts, counters: &mut ListCount, links: &mut DrawingLinks) -> Vec<Para> {
    let tracked = opts.tracked;
    let blank = p.plain_text().trim().is_empty() && p.objects.iter().all(|o| o.is_marker());
    let (kind, list) = props_kind(doc, &p.props, blank, opts.outline_apart);
    let list = flow_list(doc, kind, list, p, opts);
    let mut done: Vec<Para> = Vec::new();
    // A width-0 side (Word's thinnest line) is written at that line: no other format has width 0.
    let borders = if kind == Kind::Rule { None } else { p.props.borders.map(|b| b.thinnest_drawn()).filter(|b| b.takes_room()) };
    // An ordered item's number as the page shows it, its format, and the numbers and formats of
    // the levels above it.
    let counted = count_list_para(doc, &counters.owners, p, &mut counters.counters).filter(|_| list.is_some_and(|l| l.ordered));
    let list_value = counted.and_then(|(n, v)| v.get(n.level as usize).copied());
    let list_format = counted.and_then(|(n, _)| doc.numbering.level(n.num, n.level).map(|lv| lv.format));
    let list_outer = counted.map_or_else(Vec::new, |(n, v)| {
        (0..n.level.min(8))
            .map(|k| {
                let lv = doc.numbering.level(n.num, k);
                // A level not counted yet shows its start.
                let at = v.get(k as usize).copied().filter(|x| *x != 0).or(lv.map(|l| l.start)).unwrap_or(1);
                (at, lv.map(|l| l.format))
            })
            .collect()
    });
    let mut out = Para {
        kind,
        list,
        list_value,
        list_format,
        list_outer,
        outline_restart: outline_restart(doc, p, kind),
        explicit_list: None,
        align: p.props.align,
        page_break: p.props.page_break_before.unwrap_or(false),
        keep_next: p.props.keep_next.unwrap_or(false),
        inlines: Vec::new(),
        spacing: direct_spacing(&p.props),
        borders,
        section: None,
        mark_ins: None,
        mark_del: None,
        fmt_change: None,
        extra: None,
        mark: None,
        kept: None,
        wrap: None,
        index: None,
        group: None,
    };
    out.extra = outline_apart(doc, &p.props, kind, opts, flow_para_extra(doc, &p.props, opts));
    let look = look_style(doc, p.props.style.as_deref(), kind, opts);
    let para_look = para_look_style(doc, look, kind);
    state_para_look(doc, para_look, &p.props, &mut out);
    // The writer states the look of the style it names.
    let name_look = |out: &mut Para| {
        if let Some(id) = look {
            out.extra.get_or_insert_with(Default::default).style = Some(id.to_string());
        }
    };
    name_look(&mut out);
    let in_code = kind == Kind::Code;
    let mut k = 0usize;
    let mut control = OpenControl::default();
    for (range, props) in p.run_ranges() {
        let Some(text) = p.text.get(range.clone()) else { continue };
        // Deleted objects and page breaks stay out even when tracking: the flow has no marks for them.
        let hidden = props.hidden.unwrap_or(false) || props.del.is_some();
        // Formats that keep hidden text get it, marked hidden.
        let hidden_text = (props.hidden.unwrap_or(false) && !opts.chars && !opts.hidden) || (props.del.is_some() && !tracked);
        let hidden_obj = (props.hidden.unwrap_or(false) && !opts.chars) || props.del.is_some();
        let mut f = run_fmt(doc, p.props.style.as_deref(), look, props, in_code, opts);
        f.hidden = opts.hidden && !opts.chars && props.hidden == Some(true);
        if tracked {
            (f.ins, f.del) = rev_marks(doc, props);
            f.fmt_change = props
                .fmt_change
                .as_deref()
                .map(|c| Box::new(FmtChange { mark: rev_mark(doc, c.rev), old: old_fmt(doc, look, &c.old, in_code, opts) }));
        }
        let mut buf = String::new();
        for c in text.chars() {
            if c == PAGE_BREAK {
                if !hidden {
                    out.push_text(&std::mem::take(&mut buf), &f);
                    let mut next = Para {
                        kind,
                        list: None,
                        list_value: None,
                        list_format: None,
                        list_outer: Vec::new(),
                        outline_restart: None,
                        explicit_list: None,
                        align: p.props.align,
                        page_break: true,
                        keep_next: p.props.keep_next.unwrap_or(false),
                        inlines: Vec::new(),
                        spacing: direct_spacing(&p.props),
                        borders,
                        section: None,
                        mark_ins: None,
                        mark_del: None,
                        fmt_change: None,
                        extra: None,
                        mark: None,
                        kept: None,
                        wrap: None,
                        index: None,
                        group: None,
                    };
                    state_para_look(doc, para_look, &p.props, &mut next);
                    name_look(&mut next);
                    let prev = std::mem::replace(&mut out, next);
                    if prev.inlines.is_empty() {
                        out.page_break |= prev.page_break;
                        // The text after the break is the list item (with its number and
                        // format) when nothing came before the break.
                        out.list = prev.list;
                        out.list_value = prev.list_value;
                        out.list_format = prev.list_format;
                        out.list_outer = prev.list_outer;
                    } else {
                        done.push(prev);
                    }
                }
                continue;
            }
            if c != OBJ {
                buf.push(c);
                continue;
            }
            let obj = p.objects.get(k);
            k += 1;
            control.interrupt(obj, &mut out, &f);
            // Hidden text a format leaves out, a deleted object, or a hidden drawing: not in the
            // copy (a format keeping hidden text keeps its objects too, as it keeps the text).
            // A flow keeping objects' revisions keeps a deleted drawing or equation, marked.
            let marked = tracked && opts.obj_revs && obj.is_some_and(revisable);
            if (hidden_obj && !(marked && props.hidden != Some(true))) || obj.and_then(InlineObject::frame).is_some_and(|(_, _, f)| f.hidden) {
                continue;
            }
            let from = out.inlines.len();
            if let Some(items) = obj.and_then(|o| rich_inlines(doc, o, &f, opts, links)) {
                if !buf.is_empty() {
                    out.push_text(&std::mem::take(&mut buf), &f);
                }
                out.inlines.extend(items);
                raise_drawings(&mut out.inlines, from, props.position.filter(|_| opts.paras));
                mark_objects(&mut out.inlines, from, &f, marked);
                continue;
            }
            match obj {
                Some(o @ InlineObject::Image { media, w, h, alt, float, ole, crop, fx }) => {
                    if !buf.is_empty() {
                        out.push_text(&std::mem::take(&mut buf), &f);
                    }
                    // A picture marked decorative keeps its description in the document, but
                    // exports with none (`alt=""`), so screen readers skip it.
                    let alt = if o.is_decorative() { "" } else { alt.as_str() };
                    match doc.media.get(media) {
                        Some(data) => out.inlines.push(Inline::Image(Img {
                            link: links.keep(f.link.as_deref()),
                            data: data.clone(),
                            ext: media_ext(media, data),
                            w: *w,
                            h: *h,
                            alt: alt.to_string(),
                            float: kept_float(float).filter(|_| opts.paras),
                            object: ole.as_deref().filter(|_| opts.boxes).and_then(|e| super::odf_object::load(doc, e)),
                            ole: ole.as_deref().and_then(|e| super::ole_object::load(doc, e)),
                            crop: if opts.paras || opts.crop { *crop } else { [0.0; 4] },
                            title: float.alt.title.clone(),
                            fx: fx.clamped(),
                        })),
                        None if !alt.is_empty() => buf.push_str(alt),
                        None => {}
                    }
                }
                Some(InlineObject::Graphic { alt, w, h, float, graphic }) => {
                    if !buf.is_empty() {
                        out.push_text(&std::mem::take(&mut buf), &f);
                    }
                    out.inlines.extend(graphic_inline(doc, (alt, *w, *h), float, graphic, opts));
                }
                Some(InlineObject::Equation { linear, display, math }) => {
                    if !buf.is_empty() {
                        out.push_text(&std::mem::take(&mut buf), &f);
                    }
                    // The linear format is the shared form; an equation known only by its
                    // structure gets it from there.
                    let linear = if linear.is_empty() { wordcraft_doc::math::to_linear(&math.nodes) } else { linear.clone() };
                    out.inlines.push(Inline::Equation { linear, display: *display });
                }
                Some(InlineObject::Ruby { base, ruby, align, size, raise, base_size, props, .. }) => {
                    if !buf.is_empty() {
                        out.push_text(&std::mem::take(&mut buf), &f);
                    }
                    // The base text and reading, in the run's formatting, its alignment and a
                    // reading size other than the default for its base size; the raise stays
                    // in the document model for formats that don't state it; the raise, base size
                    // and reading font go along for formats that do (RTF).
                    let size = Some(*size).filter(|s| (s - crate::model::ruby_default_size(*base_size)).abs() > 0.01);
                    out.inlines.push(Inline::Ruby {
                        base: base.clone(),
                        ruby: ruby.clone(),
                        fmt: f.clone(),
                        align: *align,
                        size,
                        raise: Some(*raise),
                        base_size: Some(*base_size),
                        font: props.font.clone(),
                    });
                }
                Some(InlineObject::BookmarkStart { name }) if name != "_GoBack" => {
                    if !buf.is_empty() {
                        out.push_text(&std::mem::take(&mut buf), &f);
                    }
                    out.inlines.push(Inline::Anchor(name.clone()));
                }
                Some(o @ (InlineObject::ControlStart { .. } | InlineObject::ControlEnd)) if control.object(o, opts, &mut buf, &mut out, &f) => {}
                Some(o) => buf.push_str(shown_text(o)),
                None => {}
            }
            raise_drawings(&mut out.inlines, from, props.position.filter(|_| opts.paras));
            mark_objects(&mut out.inlines, from, &f, marked);
        }
        if !hidden_text {
            control.run_end(&buf, &mut out, &f);
        }
    }
    control.finish(&mut out);
    if tracked {
        let (ins, del) = rev_marks(doc, &p.mark);
        (out.mark_ins, out.mark_del) = (ins.map(Box::new), del.map(Box::new));
        // The formatting change belongs to the paragraph the mark ends.
        out.fmt_change = p.props.fmt_change.as_deref().map(|c| {
            let blank = out.inlines.is_empty();
            let (kind, mut list) = props_kind(doc, &c.old, blank, opts.outline_apart);
            if !opts.lists
                && let Some(li) = &mut list
            {
                (li.list, li.label) = (0, None);
            }
            let old = Para {
                kind,
                list,
                align: c.old.align,
                page_break: c.old.page_break_before.unwrap_or(false),
                spacing: direct_spacing(&c.old),
                borders: c.old.borders,
                extra: flow_para_extra(doc, &c.old, opts),
                ..Default::default()
            };
            Box::new(FmtChange { mark: rev_mark(doc, c.rev), old })
        });
    }
    // The paragraph that ends a section carries its properties (the last piece of it does).
    out.section.clone_from(&p.section);
    out.mark = empty_mark(&out, p, opts);
    // Still what the file it came from had (a whole paragraph): its markup, for its format. Not
    // for one starting a page: the break may be its element's or the one before's (a break after
    // it), and only the model says which is written where.
    if opts.paras && done.is_empty() && p.props.page_break_before != Some(true) {
        // With its comments and its text boxes' text, while they're as read.
        out.kept = doc
            .kept
            .of("odt")
            .and_then(|k| {
                k.para(p).filter(|xml| (!xml.contains("<office:annotation") || k.comments_as_read(doc, p, xml)) && k.stories_as_read(doc, p))
            })
            .cloned();
        // With the group it is written as read with, if any (see `model::Group`).
        out.group =
            out.kept.as_ref().and_then(|_| doc.kept.of("odt")?.group(p)).map(|id| Box::new(crate::model::Group { links: Vec::new(), id: Some(id) }));
    }
    // The sections kept as read that it opens or closes.
    if opts.paras {
        out.wrap = doc.kept.of("odt").and_then(|k| k.wrap(p)).map(|w| Box::new(w.clone()));
    }
    done.push(out);
    done
}

/// A chart or diagram in a flow: an editable chart for formats that keep charts (ODT), a
/// diagram's drawing as a group for formats that keep shapes, else its alt text.
fn graphic_inline(
    doc: &Document,
    (alt, w, h): (&str, f32, f32),
    float: &wordcraft_doc::para::Float,
    graphic: &wordcraft_doc::graphic::Graphic,
    opts: FlowOpts,
) -> Option<Inline> {
    // A chart WordCraft can't edit is written from its data only where paragraphs keep all
    // their formatting (ODT); other formats keep its drawing or alt text.
    let data = graphic.chart_data.as_ref().filter(|_| opts.paras);
    if let Some(spec) = graphic.chart.as_ref().or(data).filter(|_| opts.boxes) {
        return Some(Inline::Chart(crate::model::Chart {
            spec: spec.clone(),
            w,
            h,
            alt: alt.to_string(),
            float: kept_float(float).filter(|_| opts.paras),
            source: graphic.source.as_deref().and_then(|e| super::odf_object::load(doc, e)),
        }));
    }
    // A diagram (SmartArt) for formats without one: its drawing as a group of shapes, text boxes
    // and pictures every reader draws.
    if opts.boxes
        && let Some(group) = graphic_group(doc, (w, h), float, graphic)
    {
        return Some(group);
    }
    (!alt.trim().is_empty()).then(|| Inline::Figure(alt.to_string()))
}

/// A graphic's drawing items ([`wordcraft_doc::graphic::GraphicItem`]) as a group `w` × `h`
/// points: its shapes as shapes, its text as borderless text boxes centred on their places, its
/// pictures as pictures. `None` when nothing in it can be drawn so (paths are left out).
fn graphic_group(
    doc: &Document,
    (w, h): (f32, f32),
    float: &wordcraft_doc::para::Float,
    graphic: &wordcraft_doc::graphic::Graphic,
) -> Option<Inline> {
    use wordcraft_doc::graphic::{GraphicItem, TextAlign};
    use wordcraft_doc::para::ShapeKind;
    let ratio = |outer: f32, inner: f32| {
        let r = outer / inner;
        if r.is_finite() && r > 0.0 { r } else { 1.0 }
    };
    let (sx, sy) = (ratio(w, graphic.w), ratio(h, graphic.h));
    let finite = |r: &[f32; 4]| r.iter().all(|v| v.is_finite()) && r[2] >= 0.0 && r[3] >= 0.0;
    let plain = BoxLook { fill: None, line: None, inset: Some([0.0; 4]), ..BoxLook::default() };
    let members: Vec<Member> = graphic
        .items
        .iter()
        .take(10_000)
        .filter_map(|item| match item {
            GraphicItem::Shape { rect, kind, fill, stroke, stroke_width } if finite(rect) => {
                let look = BoxLook {
                    fill: fill.map(wordcraft_doc::fill::Fill::solid).filter(|_| *kind != ShapeKind::Line),
                    line: stroke.filter(|_| stroke_width.is_finite() && *stroke_width > 0.0).map(|c| (c, stroke_width.min(12.0))),
                    ..plain.clone()
                };
                let inline =
                    Inline::Shape { kind: *kind, w: rect[2] * sx, h: rect[3] * sy, float: None, blocks: Vec::new(), look, path: None, link: None };
                Some(Member { link: None, x: rect[0] * sx, y: rect[1] * sy, inline })
            }
            GraphicItem::Text { rect, text, size, color, bold, align, font, .. } if finite(rect) && !text.trim().is_empty() => {
                let size = if size.is_finite() { size.clamp(1.0, 400.0) } else { 11.0 };
                // One line, centred vertically in its place as the graphic draws it.
                let line = size * 1.2;
                let (bw, bh) = (rect[2] * sx, line.max(1.0));
                let y = rect[1] * sy + (rect[3] * sy - bh) / 2.0;
                let fmt = Fmt { bold: *bold, color: Some(*color), size: Some(size), font: font.as_deref().map(Arc::from), ..Fmt::default() };
                let para = Para {
                    align: Some(match align {
                        TextAlign::Left => wordcraft_doc::Align::Left,
                        TextAlign::Right => wordcraft_doc::Align::Right,
                        _ => wordcraft_doc::Align::Center,
                    }),
                    inlines: vec![Inline::Text(text.clone(), fmt)],
                    spacing: Spacing { before: Some(0.0), after: Some(0.0), ..Spacing::default() },
                    ..Para::default()
                };
                let inline = Inline::Shape {
                    link: None,
                    kind: ShapeKind::Rectangle,
                    w: bw,
                    h: bh,
                    float: None,
                    blocks: vec![FBlock::Para(para)],
                    look: plain.clone(),
                    path: None,
                };
                Some(Member { link: None, x: rect[0] * sx, y, inline })
            }
            GraphicItem::Image { rect, media, crop } if finite(rect) => {
                let data = doc.media.get(media)?;
                let img = Img {
                    link: None,
                    data: data.clone(),
                    ext: media_ext(media, data),
                    w: rect[2] * sx,
                    h: rect[3] * sy,
                    alt: String::new(),
                    float: None,
                    object: None,
                    ole: None,
                    crop: *crop,
                    title: String::new(),
                    fx: Default::default(),
                };
                Some(Member { link: None, x: rect[0] * sx, y: rect[1] * sy, inline: Inline::Image(img) })
            }
            _ => None,
        })
        .collect();
    if members.is_empty() {
        return None;
    }
    // A group is as big as its members together (ODF 1.3 §10.3.15): an invisible rectangle the
    // size of the graphic keeps the room around its drawing.
    let frame = Inline::Shape { kind: ShapeKind::Rectangle, w, h, float: None, blocks: Vec::new(), look: plain, path: None, link: None };
    let all = std::iter::once(Member { link: None, x: 0.0, y: 0.0, inline: frame }).chain(members).collect();
    Some(Inline::Group { w, h, float: kept_float(float), members: all, link: None })
}

/// The mark formatting of `out`, the last piece of `p`, when it holds no text (its height, its
/// drawings' formatting), for
/// formats that keep it (flows asked for paragraph formatting or for marks).
fn empty_mark(out: &Para, p: &Paragraph, opts: FlowOpts) -> Option<Box<CharProps>> {
    let m = CharProps { ins: None, del: None, fmt_change: None, ..p.mark.clone() };
    ((opts.paras || opts.marks) && out.textless() && !m.is_empty()).then(|| Box::new(m))
}

/// A drawing or equation: the objects a flow keeping objects' revisions marks
/// ([`FlowOpts::obj_revs`]).
fn revisable(o: &InlineObject) -> bool {
    matches!(
        o,
        InlineObject::Image { .. }
            | InlineObject::Graphic { .. }
            | InlineObject::Equation { .. }
            | InlineObject::Shape { .. }
            | InlineObject::Group { .. }
    )
}

/// Put the run's tracked insertion and deletion (`f`) before each object from `from` on, as an
/// [`Inline::ObjRev`]; nothing when the run has neither or the flow keeps no object marks
/// (`marked` false).
fn mark_objects(inlines: &mut Vec<Inline>, from: usize, f: &Fmt, marked: bool) {
    if !marked || (f.ins.is_none() && f.del.is_none()) {
        return;
    }
    let rev = crate::model::ObjRev { ins: f.ins.clone(), del: f.del.clone() };
    let mut k = from;
    while k < inlines.len() {
        if inlines.get(k).is_some_and(Inline::is_object) {
            inlines.insert(k, Inline::ObjRev(Box::new(rev.clone())));
            k += 1;
        }
        k += 1;
    }
}

/// The drawings from `from` on (just added) raised by their run's position `raise` (points): a
/// drawing in line keeps it as its float's `y` (see [`crate::model::Img::float`]).
fn raise_drawings(inlines: &mut [Inline], from: usize, raise: Option<f32>) {
    let Some(r) = raise.filter(|r| r.is_finite() && *r != 0.0) else { return };
    for i in inlines.iter_mut().skip(from) {
        let float = match i {
            Inline::Image(img) => &mut img.float,
            Inline::Chart(c) => &mut c.float,
            Inline::Shape { float, .. } | Inline::Group { float, .. } => float,
            _ => continue,
        };
        let f = float.get_or_insert_with(Default::default);
        if f.wrap == wordcraft_doc::para::Wrap::Inline {
            f.y = r;
        }
    }
}

/// A content control of plain text being read (formats with form controls): it, its text so
/// far and that text's formatting.
#[derive(Default)]
struct OpenControl(Option<(Box<wordcraft_doc::control::ContentControl>, String, Option<Fmt>)>);

impl OpenControl {
    /// Object `obj` comes: anything but the control's end makes the control its text after all.
    fn interrupt(&mut self, obj: Option<&InlineObject>, out: &mut Para, f: &Fmt) {
        if !matches!(obj, Some(InlineObject::ControlEnd))
            && let Some((_, text, fmt)) = self.0.take()
        {
            out.push_text(&text, &fmt.unwrap_or_else(|| f.clone()));
        }
    }

    /// A content control starts or ends (`o`): whether it is one read here (a plain-text
    /// control, in a flow that keeps them).
    fn object(&mut self, o: &InlineObject, opts: FlowOpts, buf: &mut String, out: &mut Para, f: &Fmt) -> bool {
        match o {
            InlineObject::ControlStart { control: c } if opts.boxes && !c.block && plain_control(&c.kind) => {
                if !buf.is_empty() {
                    out.push_text(&std::mem::take(buf), f);
                }
                self.0 = Some((c.clone(), String::new(), None));
                true
            }
            InlineObject::ControlEnd if self.0.is_some() => {
                self.close(buf, out, f);
                true
            }
            _ => false,
        }
    }

    /// The control ends: it, with its text (the rest in `buf`), goes into `out`.
    fn close(&mut self, buf: &mut String, out: &mut Para, f: &Fmt) {
        if let Some((c, mut text, fmt)) = self.0.take() {
            text.push_str(&std::mem::take(buf));
            out.inlines.push(Inline::Control { control: c, text, fmt: fmt.unwrap_or_else(|| f.clone()) });
        }
    }

    /// A run ends with `buf`: the control's text when one is open, else the paragraph's.
    fn run_end(&mut self, buf: &str, out: &mut Para, f: &Fmt) {
        match &mut self.0 {
            Some((_, text, fmt)) => {
                text.push_str(buf);
                fmt.get_or_insert_with(|| f.clone());
            }
            None => out.push_text(buf, f),
        }
    }

    /// The paragraph ends: a control it doesn't close is its text.
    fn finish(&mut self, out: &mut Para) {
        if let Some((_, text, fmt)) = self.0.take() {
            out.push_text(&text, &fmt.unwrap_or_default());
        }
    }
}

/// A content control that holds plain text, as a form control does.
fn plain_control(kind: &wordcraft_doc::control::ControlKind) -> bool {
    use wordcraft_doc::control::ControlKind as K;
    matches!(kind, K::Text { .. } | K::CheckBox { .. } | K::DropDown { .. } | K::ComboBox { .. } | K::Date { .. })
}

/// The index kept as read starting at block `i` of `bl`, while the paragraphs it takes are all
/// as read: how many blocks, and its markup.
fn kept_index(doc: &Document, bl: &Blocks, i: usize) -> Option<(usize, std::sync::Arc<str>)> {
    let k = doc.kept.of("odt")?;
    let p = bl.get(i)?.as_para()?;
    let (n, run, xml) = k.index(p)?;
    let paras: Vec<&Paragraph> = bl.get(i..i + n)?.iter().filter_map(|b| b.as_para()).collect();
    (paras.len() == *n && wordcraft_doc::kept::run_fingerprint(paras.into_iter()) == *run).then(|| (*n, xml.clone()))
}

fn flow_blocks(doc: &Document, bl: &Blocks, depth: usize, tracked: FlowOpts, counters: &mut ListCount, links: &mut DrawingLinks) -> Vec<FBlock> {
    let mut out = Vec::new();
    let mut skip = 0usize;
    for (i, b) in bl.iter().enumerate() {
        if skip > 0 {
            skip -= 1;
            continue;
        }
        // An index kept as read, while every paragraph it takes still is what was read: its
        // flow paragraphs, the first carrying its markup and how many there are.
        if tracked.paras
            && depth == 0
            && let Some(ix) = kept_index(doc, bl, i)
        {
            let from = out.len();
            for b in bl.get(i..i + ix.0).unwrap_or(&[]) {
                if let Block::Para(p) = &**b {
                    out.extend(flow_paras_in(doc, p, tracked, counters, links).into_iter().map(FBlock::Para));
                }
            }
            let n = out.len() - from;
            if let Some(FBlock::Para(first)) = out.get_mut(from) {
                first.index = Some(Box::new((ix.1, n)));
            }
            skip = ix.0.saturating_sub(1);
            continue;
        }
        match &**b {
            Block::SubDocument(_) => {}
            Block::Para(p) => out.extend(flow_paras_in(doc, p, tracked, counters, links).into_iter().map(FBlock::Para)),
            Block::Table(t) if depth < MAX_DEPTH => out.push(FBlock::Table(flow_table(doc, t, depth, tracked, counters, links))),
            Block::Table(t) => {
                for r in &t.rows {
                    for c in &r.cells {
                        out.extend(flow_blocks(doc, &c.blocks, depth, tracked, counters, links));
                    }
                }
            }
        }
    }
    out
}

/// Word's default cell margins (top, left, bottom, right), points.
const WORD_CELL_MARGINS: [f32; 4] = [0.0, 5.4, 0.0, 5.4];

/// What a table's style and borders give one cell, worked out as the layout does, for formats
/// that keep cell formatting (ODT) but have no table styles of Word's kind: its shading, its four
/// edges (a side without a line is a "none" border), its vertical alignment, and its text's
/// character formatting and alignment.
struct StyledCell {
    fill: Option<wordcraft_doc::props::Rgb>,
    borders: wordcraft_doc::props::Borders,
    /// The style's diagonals for the cell (its own are applied over them).
    diagonals: wordcraft_doc::props::CellDiagonals,
    v_align: Option<wordcraft_doc::props::VAlign>,
    chr: CharProps,
    align: Option<wordcraft_doc::Align>,
    /// The style's paragraph formatting (spacing, line spacing) under each paragraph's own.
    para: ParaProps,
}

fn styled_cell(t: &Table, style: Option<&wordcraft_doc::styles::TableStyleProps>, (ri, ci): (usize, usize), ncols: usize) -> Option<StyledCell> {
    use wordcraft_doc::props::{Border, BorderStyle, Borders};
    use wordcraft_doc::styles::{PartSet, TableBands, TablePart};
    let row = t.rows.get(ri)?;
    let cell = row.cells.get(ci)?;
    let nrows = t.rows.len();
    let g = t.grid_col(ri, ci);
    let span = cell.span();
    let mut out = StyledCell {
        fill: None,
        borders: Borders::default(),
        diagonals: Default::default(),
        v_align: None,
        chr: CharProps::default(),
        align: None,
        para: style.map(|s| s.para.clone()).unwrap_or_default(),
    };
    let mut part_borders = Vec::new();
    if let Some(st) = style {
        let bands = TableBands::new(&t.props.look, Some(&st.parts), t.rows.iter().map(|r| r.props.header));
        for part in PartSet::of_cell(&bands, (ri, nrows), (g, span, ncols)).iter() {
            let f = st.part(part);
            // A part that says "no colour" (`w:fill="auto"`) covers the parts below it.
            out.fill = st.parts.fill_over(part, out.fill);
            out.v_align = f.v_align.or(out.v_align);
            out.chr.overlay(&f.chr);
            out.align = f.align.or(out.align);
            out.diagonals.overlay(&f.diagonals);
            if part != TablePart::WholeTable
                && let Some(b) = f.borders
            {
                part_borders.push((part, b));
            }
        }
    }
    let mut tb = style.and_then(|s| s.parts.borders).unwrap_or_default();
    if let Some(own) = t.props.borders {
        tb.overlay(&own);
    }
    let cb = cell.props.borders.unwrap_or_default();
    let rowb = row.props.exceptions.as_ref().and_then(|e| e.borders).unwrap_or_default();
    let (first_g, last_g) = (g == row.first_grid(), g + span >= ncols.saturating_sub(row.grid_after()));
    let rb = wordcraft_doc::styles::part_borders(&part_borders, (ri, nrows), (first_g, last_g));
    let edge = |own: Option<Border>, outer: bool, outer_b: Option<Border>, inner_b: Option<Border>| own.or(if outer { outer_b } else { inner_b });
    let none = Border { style: BorderStyle::None, width: 0.0, color: None, space: 0.0 };
    let top = edge(cb.top.or(if ri == 0 { rowb.top } else { rowb.between }).or(rb.top), ri == 0, tb.top, tb.between);
    let bottom = edge(cb.bottom.or(if ri + 1 == nrows { rowb.bottom } else { rowb.between }).or(rb.bottom), ri + 1 == nrows, tb.bottom, tb.between);
    let left = edge(
        cb.left.or(if first_g { rowb.left } else { rowb.inside_v }).or(if first_g { rb.left } else { rb.inside_v }),
        first_g,
        tb.left,
        tb.inside_v,
    );
    let right = edge(
        cb.right.or(if last_g { rowb.right } else { rowb.inside_v }).or(if last_g { rb.right } else { rb.inside_v }),
        last_g,
        tb.right,
        tb.inside_v,
    );
    out.borders = Borders {
        top: top.or(Some(none)),
        bottom: bottom.or(Some(none)),
        left: left.or(Some(none)),
        right: right.or(Some(none)),
        between: None,
        inside_v: None,
    };
    Some(out)
}

/// `blocks` with what a table style's character and paragraph formatting changes (see
/// [`wordcraft_doc::styles::StyleSheet::table_para_patch`]) stated on each paragraph and run.
fn with_cell_text(doc: &Document, blocks: &Blocks, chr: &CharProps, align: Option<wordcraft_doc::Align>, para: &ParaProps) -> Blocks {
    if chr.is_empty() && align.is_none() && para.is_empty() {
        return blocks.clone();
    }
    blocks
        .iter()
        .map(|b| match &**b {
            Block::Para(p) => {
                let mut p = p.clone();
                let pstyle = p.props.style.clone();
                if !chr.is_empty() {
                    for r in &mut p.runs {
                        let mut props = doc.styles.table_char_patch(pstyle.as_deref(), r.props.style.as_deref(), chr);
                        props.overlay(&r.props);
                        r.props = props;
                    }
                    let mut mark = doc.styles.table_char_patch(pstyle.as_deref(), p.mark.style.as_deref(), chr);
                    mark.overlay(&p.mark);
                    p.mark = mark;
                }
                // A part's alignment is table style paragraph formatting too, under the paragraph's styles.
                let table = ParaProps { align: align.or(para.align), ..para.clone() };
                if !table.is_empty() {
                    let mut props = doc.styles.table_para_patch(&p.props, &table);
                    props.overlay(&p.props);
                    p.props = props;
                }
                Arc::new(Block::Para(p))
            }
            _ => b.clone(),
        })
        .collect()
}

fn flow_table(doc: &Document, t: &Table, depth: usize, tracked: FlowOpts, counters: &mut ListCount, links: &mut DrawingLinks) -> FTable {
    let mut rows = Vec::new();
    // Formats that keep cell formatting get the table style's and the table's borders cell by cell.
    let style = t.props.style.as_deref().and_then(|id| doc.styles.table_style(id));
    let bake = tracked.paras;
    let ncols =
        t.rows.iter().map(|r| r.first_grid() + r.cells.iter().map(|c| c.span()).sum::<usize>() + r.grid_after()).max().unwrap_or(0).max(t.grid.len());
    for (ri, r) in t.rows.iter().enumerate() {
        let header = r.props.header || (ri == 0 && t.props.look.header_row && t.rows.len() > 1);
        let mut cells = Vec::new();
        for (ci, c) in r.cells.iter().enumerate() {
            let styled = if bake { styled_cell(t, style.as_ref(), (ri, ci), ncols) } else { None };
            let mut rowspan = 1;
            if c.props.vmerge == VMerge::Restart {
                let g = t.grid_col(ri, ci);
                for (k, below) in t.rows.iter().enumerate().skip(ri + 1) {
                    let cont = t.cell_at_grid(k, g).and_then(|i| below.cells.get(i)).is_some_and(|bc| bc.props.vmerge == VMerge::Continue);
                    if !cont {
                        break;
                    }
                    rowspan += 1;
                }
            }
            let blocks = match &styled {
                Some(st) => flow_blocks(doc, &with_cell_text(doc, &c.blocks, &st.chr, st.align, &st.para), depth + 1, tracked, counters, links),
                None => flow_blocks(doc, &c.blocks, depth + 1, tracked, counters, links),
            };
            cells.push(Cell {
                blocks,
                colspan: c.span() as u32,
                rowspan,
                covered: c.props.vmerge == VMerge::Continue,
                header,
                // A cell's own "no colour" (`w:fill="auto"`) covers its table style's fill.
                shading: c.props.shading.or_else(|| if c.props.shading_auto { None } else { styled.as_ref().and_then(|s| s.fill) }),
                borders: styled.as_ref().map(|s| s.borders).or(c.props.borders),
                // The cell's own diagonals, else its table style's.
                diagonals: c.props.diagonals.or(styled.as_ref().map(|s| s.diagonals).unwrap_or_default()),
                valign: c.props.valign.or(styled.as_ref().and_then(|s| s.v_align)),
                // Formats that keep cell padding get each cell's, its table's or Word's default.
                margins: tracked.paras.then(|| c.props.resolved_margins(t.props.cell_margins.unwrap_or(WORD_CELL_MARGINS))),
                // The sides the cell sets itself, for formats that write only those (RTF).
                own_margins: c.props.margins.map(|m| m.map(Some)).or(c.props.partial_margins).unwrap_or([None; 4]),
                no_wrap: c.props.no_wrap,
                fit_text: c.props.fit_text,
                pref_width: c.props.width,
                pref_width_pct: c.props.width_pct,
                pref_auto: c.props.width.is_none() && c.props.width_pct.is_none(),
                hide_mark: c.props.hide_mark,
                // A tracked change of its formatting, for formats that keep revisions (RTF); its
                // width only when that changed.
                fmt_change: c.props.fmt_change.as_deref().filter(|_| tracked.tracked).map(|ch| {
                    let width = ch.old.width.filter(|w| Some(*w) != c.props.width);
                    Box::new(FmtChange { mark: rev_mark(doc, ch.rev), old: wordcraft_doc::props::CellProps { width, ..ch.old.clone() } })
                }),
                direction: c.props.text_direction,
                // Its background picture, for formats that keep cell formatting (ODT).
                picture: c.props.picture.as_deref().filter(|_| tracked.paras).and_then(|p| {
                    let data = doc.media.get(&p.media)?;
                    let img = Img {
                        link: None,
                        data: data.clone(),
                        ext: media_ext(&p.media, data),
                        w: p.size[0],
                        h: p.size[1],
                        alt: String::new(),
                        float: None,
                        object: None,
                        ole: None,
                        crop: [0.0; 4],
                        title: String::new(),
                        fx: Default::default(),
                    };
                    Some(Box::new(crate::model::CellPic { img, repeat: p.repeat, align: p.align }))
                }),
                width: None,
            });
        }
        rows.push(cells);
    }
    // Without a table style and without visible table or cell borders the table shows no grid.
    let visible = |b: &Option<wordcraft_doc::props::Borders>| b.as_ref().is_some_and(|b| b.any_visible());
    let borderless =
        t.props.style.is_none() && !visible(&t.props.borders) && t.rows.iter().flat_map(|r| &r.cells).all(|c| !visible(&c.props.borders));
    // Formats that keep them get the table's alignment, width and row heights.
    use wordcraft_doc::props::HeightRule;
    let heights = || {
        t.rows
            .iter()
            .map(|r| match (r.props.height, r.props.height_rule) {
                (Some(h), HeightRule::Exact) => Some((h, true)),
                (Some(h), HeightRule::AtLeast) => Some((h, false)),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let keep_rows = || t.rows.iter().map(|r| r.props.cant_split).collect::<Vec<_>>();
    // Formats that keep only the rows' heights and keeps (RTF) get those alone, when a row has one,
    // and the table's style and look, when it has a style, its alignment and left edge, and its fixed layout.
    let placed = t.props.align.is_some()
        || t.props.indent.is_some()
        || t.props.width.is_some()
        || t.props.width_pct.is_some()
        || t.props.bidi_visual
        || t.props.float.is_some();
    let cell_margins = t.props.cell_margins.filter(|m| m.iter().all(|v| v.is_finite()));
    // The rows that repeat at the top of each page (Repeat as header row), not the look's header.
    let header_rows = t.rows.iter().take_while(|r| r.props.header).count();
    let row_gaps = row_gaps(t);
    // Formats that keep revisions (RTF) get the table's and its rows' tracked formatting changes.
    let table_change =
        t.props.fmt_change.as_deref().filter(|_| tracked.tracked).map(|c| Box::new(FmtChange { mark: rev_mark(doc, c.rev), old: c.old.clone() }));
    let row_changes: Vec<_> = if tracked.tracked && t.rows.iter().any(|r| r.props.fmt_change.is_some()) {
        t.rows.iter().map(|r| r.props.fmt_change.as_deref().map(|c| Box::new(FmtChange { mark: rev_mark(doc, c.rev), old: c.old.clone() }))).collect()
    } else {
        Vec::new()
    };
    let rows_only = (!tracked.paras && tracked.rows)
        .then(|| (heights(), keep_rows()))
        .filter(|(h, k)| {
            h.iter().any(Option::is_some)
                || k.contains(&true)
                || t.props.style.is_some()
                || placed
                || cell_margins.is_some()
                || t.props.fixed
                || header_rows > 0
                || !row_gaps.is_empty()
                || t.props.borders.is_some()
                || table_change.is_some()
                || !row_changes.is_empty()
        })
        .map(|(heights, keep_rows)| super::types::TableExtra {
            align: t.props.align,
            indent: t.props.indent,
            width: t.props.width,
            width_pct: t.props.width_pct,
            heights,
            keep_rows,
            bidi_visual: t.props.bidi_visual,
            float: t.props.float,
            style: t.props.style.clone(),
            look: t.props.style.is_some().then_some(t.props.look),
            cell_margins,
            fixed: t.props.fixed,
            header_rows,
            row_gaps,
            // The table's own borders, which formats that state them by row (RTF) write.
            borders: t.props.borders,
            fmt_change: table_change,
            row_changes,
            ..Default::default()
        });
    let extra = tracked.paras.then(|| {
        let heights = heights();
        super::types::TableExtra {
            align: t.props.align,
            indent: None,
            width: t.props.width,
            width_pct: t.props.width_pct,
            heights,
            keep_rows: keep_rows(),
            fixed: t.props.fixed,
            space: [t.props.space_before, t.props.space_after],
            header_rows,
            style: None,
            look: None,
            cell_margins: None,
            bidi_visual: false,
            float: None,
            row_gaps: Vec::new(),
            keeps_style: false,
            borders: None,
            fmt_change: None,
            row_changes: Vec::new(),
        }
    });
    // Kept whole for formats that ask for it: its header rows count even without the rest.
    let extra = extra.or(rows_only).map(Box::new);
    let kept = (tracked.paras && depth == 0).then(|| doc.kept.of("odt").and_then(|k| k.table(t)).cloned()).flatten();
    let wrap = (tracked.paras && depth == 0).then(|| doc.kept.of("odt").and_then(|k| k.table_wrap(t)).cloned().map(Box::new)).flatten();
    FTable { rows, widths: t.grid.clone(), borderless, extra, kept, wrap }
}

/// Each row's empty grid columns before and after its cells and their widths, by row; empty when
/// no row has any.
fn row_gaps(t: &Table) -> Vec<super::types::RowGap> {
    if t.rows.iter().all(|r| r.first_grid() == 0 && r.grid_after() == 0) {
        return Vec::new();
    }
    let width = |n: usize, w: Option<f32>| w.filter(|w| n > 0 && w.is_finite() && *w >= 0.0).map(|w| w.min(1584.0));
    t.rows
        .iter()
        .map(|r| super::types::RowGap {
            before: r.first_grid() as u32,
            after: r.grid_after() as u32,
            w_before: width(r.first_grid(), r.props.w_before),
            w_after: width(r.grid_after(), r.props.w_after),
        })
        .collect()
}

/// The document body as a flow.
pub fn from_doc(doc: &Document) -> Flow {
    flow_of(doc, FlowOpts::default(), Counters::default())
}

/// [`from_doc`] for a part of a document (a copy): its list paragraphs count on from `counters`,
/// the source's list counters where the part starts ([`count_list_para`]), so its items keep the
/// numbers they show there.
pub fn from_doc_counting_from(doc: &Document, counters: Counters) -> Flow {
    flow_of(doc, FlowOpts::default(), counters)
}

/// [`from_doc_counting_from`] keeping what `opts` asks for.
pub fn from_doc_counting_with(doc: &Document, opts: FlowOpts, counters: Counters) -> Flow {
    flow_of(doc, opts, counters)
}

/// [`from_doc`] keeping tracked changes: deleted text stays, and text carries its insertion and
/// deletion marks ([`Fmt::ins`], [`Fmt::del`]), for formats that can write revisions (RTF): see
/// [`FlowOpts::tracked`].
pub fn from_doc_tracked(doc: &Document) -> Flow {
    flow_of(doc, FlowOpts::tracked(), Counters::default())
}

/// [`from_doc`] keeping what `opts` asks for.
pub fn from_doc_with(doc: &Document, opts: FlowOpts) -> Flow {
    // Paragraphs kept as read are checked against the document's comments and page setup:
    // worked out once for the whole document, not once per paragraph.
    wordcraft_doc::kept::while_writing(doc, || flow_of(doc, opts, Counters::default()))
}

/// `blocks` of `doc` (a header, footer or note) as flow blocks, keeping what `opts` asks for.
pub fn part_flow(doc: &Document, blocks: &Blocks, opts: FlowOpts) -> Vec<FBlock> {
    flow_blocks(doc, blocks, 0, opts, &mut ListCount::new(doc, Counters::default()), &mut DrawingLinks::default())
}

fn flow_of(doc: &Document, tracked: FlowOpts, counters: Counters) -> Flow {
    let mut counters = ListCount::new(doc, counters);
    let c = &doc.core;
    Flow {
        blocks: flow_blocks(doc, &doc.body, 0, tracked, &mut counters, &mut DrawingLinks::default()),
        meta: Meta {
            title: c.title.clone(),
            author: c.creator.clone(),
            subject: c.subject.clone(),
            keywords: c.keywords.clone(),
            description: c.description.clone(),
            created: c.created.clone(),
            lang: doc.styles.default_chr.lang.clone().filter(|l| !l.is_empty()),
            lang_bidi: doc.styles.default_chr.lang_bidi.as_deref().filter(|l| !l.is_empty()).map(String::from),
            lang_ea: doc.styles.default_chr.lang_ea.as_deref().filter(|l| !l.is_empty()).map(String::from),
        },
    }
}

/// List labels in document order for list paragraphs of a flow ("1.", "a.", "•"), computed by a
/// simple per-level counter (what text exports show).
#[derive(Default)]
pub struct ListCounter {
    counts: [u32; 9],
    ordered: [bool; 9],
}

impl ListCounter {
    pub fn reset(&mut self) {
        *self = ListCounter::default();
    }
    /// Advance for `li` and return its number (1-based; bullets also count).
    pub fn next(&mut self, li: ListInfo) -> u32 {
        let lv = li.level.min(8) as usize;
        if self.ordered.get(lv).copied() != Some(li.ordered)
            && let (Some(o), Some(c)) = (self.ordered.get_mut(lv), self.counts.get_mut(lv))
        {
            *o = li.ordered;
            *c = 0;
        }
        let n = match self.counts.get_mut(lv) {
            Some(c) => {
                if *c == 0 {
                    *c = li.start.saturating_sub(1);
                }
                *c = c.saturating_add(1);
                *c
            }
            None => 1,
        };
        for d in self.counts.iter_mut().skip(lv + 1) {
            *d = 0;
        }
        n
    }
    pub fn label(&mut self, li: ListInfo) -> String {
        let n = self.next(li);
        if !li.ordered {
            return ["•", "◦", "▪"].get(li.level as usize % 3).copied().unwrap_or("•").to_string();
        }
        match li.level % 3 {
            0 => format!("{n}."),
            1 => format!("{}.", wordcraft_doc::section::letters(n)),
            _ => format!("{}.", wordcraft_doc::section::roman(n)),
        }
    }
}

#[cfg(test)]
mod drawing_link_tests {
    use super::*;

    #[test]
    fn vml_hyperlinks_share_one_conversion_budget() {
        let group = || Inline::Group {
            w: 12.0,
            h: 8.0,
            float: None,
            link: Some("root".into()),
            members: vec![Member {
                x: 0.0,
                y: 0.0,
                link: Some("member".into()),
                inline: Inline::Shape {
                    kind: wordcraft_doc::para::ShapeKind::Rectangle,
                    w: 12.0,
                    h: 8.0,
                    float: None,
                    blocks: Vec::new(),
                    look: BoxLook::default(),
                    path: None,
                    link: None,
                },
            }],
        };
        let flow = Flow {
            blocks: vec![
                FBlock::Para(Para { kind: Kind::Normal, inlines: vec![group()], ..Default::default() }),
                FBlock::Para(Para { kind: Kind::Normal, inlines: vec![group()], ..Default::default() }),
            ],
            ..Default::default()
        };
        let doc = super::super::to_doc(&flow);
        // Use the real conversion consumer near its existing limit, without a
        // 64 MiB fixture. Both groups and both paragraphs share this same counter.
        let mut links = DrawingLinks { bytes: MAX_RUN_STRINGS - 14 };
        let opts = FlowOpts { boxes: true, paras: true, ..Default::default() };
        let blocks = flow_blocks(&doc, &doc.body, 0, opts, &mut ListCount::new(&doc, Counters::default()), &mut links);
        assert_eq!(blocks.len(), 2);
        let FBlock::Para(first) = &blocks[0] else { panic!() };
        let FBlock::Para(second) = &blocks[1] else { panic!() };
        let [Inline::Group { link: first_root, members: first_members, .. }] = first.inlines.as_slice() else { panic!("first group") };
        let [Inline::Group { link: second_root, members: second_members, .. }] = second.inlines.as_slice() else { panic!("second group") };
        assert_eq!(first_root.as_deref(), Some("root"));
        assert_eq!(first_members.len(), 1);
        assert_eq!(first_members[0].link.as_deref(), Some("member"));
        assert_eq!(second_members.len(), 1);
        assert!(second_members[0].link.is_none(), "later member exceeds the conversion's remaining bytes");
        assert_eq!(second_root.as_deref(), Some("root"), "a fitting root target remains independent of its member");
        assert_eq!(links.bytes, MAX_RUN_STRINGS);
    }
}

#[cfg(test)]
mod table_style_fill_tests {
    use super::*;

    /// A table style's "no colour" (`w:fill="auto"`) covers the shading beneath it, as in Word: a
    /// header row that says so over a red whole table, and a cell that says so itself, have no fill.
    /// A part that says nothing (or `w:val="nil"`) lets the red show.
    #[test]
    fn a_no_colour_fill_covers_the_table_style_shading_beneath_it() {
        use wordcraft_doc::props::{Rgb, TableLook};
        use wordcraft_doc::styles::{FillOff, Style, StyleKind, TablePart, TableStyleParts};
        let red = Rgb(0xC0, 0, 0);
        let mut parts = TableStyleParts { fill: Some(red), ..Default::default() };
        parts.fills_off.insert(TablePart::FirstRow, FillOff::Auto);
        parts.fills_off.insert(TablePart::LastRow, FillOff::Nil);
        let mut d = Document::from_text("");
        std::sync::Arc::make_mut(&mut d.styles).upsert(Style {
            id: "Shaded".into(),
            name: "Shaded".into(),
            kind: StyleKind::Table,
            table: Some(parts),
            ..Default::default()
        });
        let mut t = Table::new(3, 2, 200.0);
        t.props.style = Some("Shaded".into());
        t.props.look = TableLook { header_row: true, total_row: true, ..Default::default() };
        for row in &mut t.rows {
            for c in &mut row.cells {
                c.blocks = vec![wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text("x", Default::default()))];
            }
        }
        t.rows[1].cells[1].props.shading_auto = true;
        d.body = vec![std::sync::Arc::new(wordcraft_doc::Block::Table(t))];
        // As the formats that keep cell formatting (ODT, LaTeX) ask for it.
        let flow = from_doc_with(&d, FlowOpts { paras: true, ..Default::default() });
        let Some(FBlock::Table(t)) = flow.blocks.iter().find(|b| matches!(b, FBlock::Table(_))) else { panic!("no table") };
        let shading: Vec<Vec<Option<Rgb>>> = t.rows.iter().map(|r| r.iter().map(|c| c.shading).collect()).collect();
        assert_eq!(shading, vec![vec![None, None], vec![Some(red), None], vec![Some(red), Some(red)]]);
    }
}
