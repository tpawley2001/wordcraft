use super::bidi::{Dir, bidi_levels, strong_rtl, visual_order};
use super::chars::{
    FeatureList, SegKey, caps_char, context_digit_dirs, drawn_hyphen, draws_something, is_khmer, is_mark, is_numeral_digit, is_private_use,
    ligature_features, lookup_family, lookup_script_family, number_and_set_features, remap_range, reported_font_name, thai_run_face,
};
use super::grid::{hint_ambiguous, takes_east_asian_font};
use super::model::{ClKind, Cluster, Enclosed, FaceRun, Glyph, NumPart, ParaEnv, RubyLayout, StyleRun, SymbolRun};
use super::{Arc, CombineBrackets, Document, FaceRef, NumeralMode, OBJ, ResolvedChar, RubyAlign, SOFT_HYPHEN};
use wordcraft_fonts::ShapeContext;

pub(super) struct Builder<'a> {
    pub(super) env: &'a ParaEnv<'a>,
    pub(super) styles: Vec<StyleRun>,
    /// Hash of a style's format → (index in `styles`, small caps), see `style`.
    pub(super) style_index: std::collections::HashMap<u64, Vec<(u32, bool)>>,
    pub(super) glyphs: Vec<Glyph>,
    pub(super) clusters: Vec<Cluster>,
    /// Bidi level per byte of the paragraph text (empty: all left to right).
    pub(super) levels: Vec<u8>,
    /// Text drawn by clusters that stand for an object, by cluster index (see `ParaLayout::shown`).
    pub(super) shown: Vec<(usize, String, Vec<std::ops::Range<usize>>)>,
    /// Those of them drawn in more than one face (see `ParaLayout::faces`).
    pub(super) faces: Vec<(usize, Vec<FaceRun>)>,
    /// One face for 割注 text covering all of it, so its two sub-lines shape into glyphs of the
    /// same font (the cluster draws with one face). `None` = per-character fallback.
    pub(super) force_face: Option<FaceRef>,
    /// Fonts asked for that aren't installed, and the faces drawn instead (see
    /// `ParaLayout::substituted`).
    pub(super) substituted: Vec<(String, FaceRef)>,
    /// Symbol-font codes with no glyph, drawn as the font's empty box: (cluster index, its
    /// start and end bytes, the box). Kept only while that cluster is still there (see
    /// [`Builder::missing_boxes`]).
    pub(super) boxes: Vec<(usize, usize, usize, Enclosed)>,
    /// The text being shaped is already Unicode (a `SYMBOL` field's character): a symbol font
    /// does not map it again as its own codes (see [`Builder::shape_atomic_unicode`]).
    pub(super) unicode_text: bool,
}

/// The face runs of `clusters`' glyphs (`faces` holding those already known to mix faces), or
/// none when they all share one face.
fn face_runs(clusters: &[(usize, Cluster)], faces: &[(usize, Vec<FaceRun>)]) -> Vec<FaceRun> {
    let mut runs: Vec<FaceRun> = Vec::new();
    for (k, c) in clusters {
        let own = match faces.binary_search_by_key(k, |(i, _)| *i) {
            Ok(i) => faces.get(i).map(|(_, r)| r.clone()).unwrap_or_default(),
            Err(_) => vec![FaceRun { style: c.style, glyphs: c.g0..c.g1 }],
        };
        for r in own.into_iter().filter(|r| r.glyphs.start < r.glyphs.end) {
            match runs.last_mut() {
                Some(last) if last.style == r.style && last.glyphs.end == r.glyphs.start => last.glyphs.end = r.glyphs.end,
                _ => runs.push(r),
            }
        }
    }
    if runs.windows(2).all(|w| w.first().map(|a| a.style) == w.get(1).map(|b| b.style)) {
        runs.clear();
    }
    runs
}

/// The fonts a run asks for that aren't installed (see [`Builder::note_missing_fonts`]).
struct MissingFonts<'a> {
    /// The Latin font.
    latin: Option<&'a str>,
    /// The complex-script font.
    complex: Option<&'a str>,
    /// The East Asian font the run names for its CJK text.
    east_asian: Option<&'a str>,
    /// The run names an East Asian font for its CJK text, installed or not.
    names_east_asian: bool,
    /// The missing East Asian font the user picked a font to show it in: its CJK text is drawn
    /// in that font (the East Asian face) and still asks for this one.
    east_asian_chosen: Option<&'a str>,
    /// The run is hinted East Asian (`w:hint="eastAsia"`): its characters of ambiguous script
    /// are East Asian text too ([`hint_ambiguous`]).
    hint: bool,
}

struct SegmentInput<'a> {
    text: &'a str,
    rc: &'a ResolvedChar,
    rc_cs: Option<&'a Arc<ResolvedChar>>,
    primary: FaceRef,
    primary_cs: Option<FaceRef>,
    primary_ea: Option<FaceRef>,
    run_face: Option<FaceRef>,
    ea_face: Option<FaceRef>,
    /// The run is hinted East Asian and its East Asian font is missing with no face standing in
    /// for it: characters of ambiguous script go to `ea_face`, as its CJK text does.
    hint_in_ea_face: bool,
    sym: Option<SymbolRun<'a>>,
    /// Codes the symbol font has no glyph for are its own empty box ([`SymbolRun::missing_box`]).
    boxes: bool,
    levels: &'a [u8],
    lbase: usize,
    use_levels: bool,
    context: &'a [bool],
}

/// Whether `face` draws `cluster`, a character and its combining marks, with no missing glyph.
/// The shaper composes a pair the face has a precomposed glyph for (`=` and U+0338 as `≠`), so a
/// face without the mark itself can still draw the pair.
fn draws_all(face: FaceRef, cluster: &str) -> bool {
    let glyphs = wordcraft_fonts::shape_in(&face, cluster, &[], |c| c, ShapeContext::default());
    !glyphs.is_empty() && glyphs.iter().all(|g| g.gid != 0)
}

/// A face other than `current` that draws all of `cluster` (CSS Fonts 4 §5.3, cluster matching):
/// the run's Thai face or its own font when one does, else the first face in fallback order with
/// every character of it that draws something.
fn mark_cluster_face(cluster: &str, current: FaceRef, run_face: Option<FaceRef>, primary: FaceRef, bold: bool, italic: bool) -> Option<FaceRef> {
    if let Some(f) = run_face.into_iter().chain([primary]).filter(|f| f.id() != current.id()).find(|f| draws_all(*f, cluster)) {
        return Some(f);
    }
    let chars: Vec<char> = cluster.chars().filter(|c| draws_something(*c)).collect();
    wordcraft_fonts::FontDb::global().fallback_for_run(&chars, primary.id(), bold, italic).map(|f| FaceRef::of(&f))
}

/// The character the marks after `c` (at byte `i`, drawn as `dc`) belong to: `c` unless it is a
/// mark itself, which leaves `base` as it was.
fn mark_base(base: Option<(usize, char)>, mark: bool, i: usize, c: char, dc: char) -> Option<(usize, char)> {
    if mark { base } else { (!c.is_control() && c != OBJ).then_some((i, dc)) }
}

/// Whether `c` is set at the small-capitals size. Small Caps draws lowercase letters, and the space
/// and ideographic space, at that size, as Word does; a no-break space, digits and punctuation keep
/// the full size, and All Caps wins over Small Caps (#7062). A mark is set like the character it
/// belongs to (the open segment `cur`), as for `complex`, even when the run's font already draws
/// the mark, so the two stay in one shaping run, can compose or position together, and match
/// their cluster whole (#7865, #8571).
fn small_key(cur: Option<SegKey>, mark: bool, rc: &ResolvedChar, c: char) -> bool {
    match cur {
        Some(k) if mark => k.small,
        _ => rc.small_caps && !rc.caps && (c.is_lowercase() || c == ' ' || c == '\u{3000}'),
    }
}

/// What [`place_mark`] reads about the run a mark is in.
struct MarkCtx<'t> {
    text: &'t str,
    run_face: Option<FaceRef>,
    primary: FaceRef,
    bold: bool,
    italic: bool,
}

/// The segment [`Builder::segment_keys`] has open: the segments before it, where it starts, and
/// its key.
struct OpenSeg<'s> {
    segs: &'s mut Vec<(usize, usize, SegKey)>,
    start: &'s mut usize,
    cur: &'s mut Option<SegKey>,
}

/// Where a combining mark `c` (drawn as `dc`; `mark` false for any other character, or one that
/// keeps its face anyway) goes, in the open segment: whether it stays in
/// that segment's face with the character it belongs to, and the face its character and marks
/// moved to when they did. A mark stays in the face of the character it belongs to (Arabic harakat
/// with their letter, so the letters join) while that face draws it. When it doesn't, the
/// character and its marks go together to a face that draws them all (CSS Fonts 4 §5.3, cluster
/// matching): the open segment is ended before the character. With no such face, a mark in
/// left-to-right text that isn't complex script is matched on its own like any other character;
/// in right-to-left or complex-script text it stays with its letter (#7865). A cluster is matched
/// once, at its first mark the face lacks (`matched`): matching it again at every later mark would
/// make a long run of marks quadratic. `base` is where the character the mark belongs to starts,
/// and that character as drawn.
fn place_mark(
    ctx: &MarkCtx<'_>,
    c: char,
    dc: char,
    mark: bool,
    base: Option<(usize, char)>,
    matched: &mut Option<(usize, bool)>,
    open: OpenSeg<'_>,
) -> (bool, Option<Option<FaceRef>>) {
    let Some(k) = (*open.cur).filter(|k| mark && !k.emoji) else { return (false, None) };
    let current = k.face.unwrap_or(ctx.primary);
    if !draws_something(c) || current.covers(dc) {
        return (true, None);
    }
    let fallback = k.complex || k.rtl;
    let Some((at, b)) = base.filter(|(at, _)| *at >= *open.start) else { return (fallback, None) };
    if let Some((done, stays)) = *matched
        && done == at
    {
        return (stays, None);
    }
    let marks = ctx.text.get(at..).unwrap_or("").chars().skip(1).map(drawn_hyphen).take_while(|m| is_mark(*m));
    let all: String = std::iter::once(b).chain(marks).inspect(|_| crate::work::steps(1)).collect();
    let placed = if draws_all(current, &all) {
        (true, None)
    } else if let Some(f) = mark_cluster_face(&all, current, ctx.run_face, ctx.primary, ctx.bold, ctx.italic) {
        // The character goes to that face with its marks.
        if at > *open.start {
            open.segs.push((*open.start, at, k));
            *open.start = at;
        }
        let face = (f.id() != ctx.primary.id()).then_some(f);
        *open.cur = Some(SegKey { face, ..k });
        (false, Some(face))
    } else {
        (fallback, None)
    };
    *matched = Some((at, placed.0 || placed.1.is_some()));
    placed
}

impl<'a> Builder<'a> {
    /// Displayed form of `c` at run-relative byte `at` (Word › Numeral): one char in, one
    /// char out. `rtl` is the shaping direction; in Context mode `context` (from
    /// [`context_digit_dirs`], empty otherwise) gives each digit's surroundings, since European
    /// numbers take an even bidi level.
    fn numeral_char(&self, context: &[bool], at: usize, c: char, rtl: bool) -> char {
        let dir = if !context.is_empty() && is_numeral_digit(c) { context.get(at).copied().unwrap_or(false) } else { rtl };
        self.env.numeral.map(c, dir)
    }

    fn segment_keys(&self, input: SegmentInput<'_>) -> Vec<(usize, usize, SegKey)> {
        let SegmentInput {
            text,
            rc,
            rc_cs,
            primary,
            primary_cs,
            primary_ea,
            run_face,
            ea_face,
            hint_in_ea_face,
            sym,
            boxes,
            levels,
            lbase,
            use_levels,
            context,
        } = input;
        let show = |c: char| sym.map_or(c, |m| m.show(c));
        // Emoji presentation sequences ("1️⃣", "⚖️", "👩‍💻") are drawn as the one emoji they are:
        // the whole cluster takes a colour emoji face covering it, where the text face would draw
        // its base and leave the keycap (U+20E3) or the joined emoji without a glyph. A run with
        // no non-ASCII text has none (no cluster scan); a symbol font's codes are its own.
        let clusters = if sym.is_none() && !text.is_ascii() { wordcraft_doc::cluster::cluster_starts(text) } else { Vec::new() };
        let mut cluster = 0usize;
        let mut cluster_end = 0usize;
        let mut cluster_face: Option<FaceRef> = None;
        // The face before is a metric twin, taken for a space: it stands in for nothing else.
        let mut twin = false;
        let mut seg_start = 0;
        let mut cur: Option<SegKey> = None;
        let mut segs = Vec::new();
        // The character the marks after it belong to: where it starts, and as drawn.
        let mut base: Option<(usize, char)> = None;
        // The character whose cluster was matched, and whether its marks stay with it.
        let mut matched: Option<(usize, bool)> = None;
        for (i, c) in text.char_indices() {
            let rtl = use_levels && levels.get(lbase + i).is_some_and(|l| l % 2 == 1);
            if !clusters.is_empty() && i >= cluster_end {
                while clusters.get(cluster + 1).is_some_and(|s| *s <= i) {
                    cluster += 1;
                }
                let start = clusters.get(cluster).copied().unwrap_or(i);
                cluster_end = clusters.get(cluster + 1).copied().unwrap_or(text.len());
                let cluster_text = text.get(start..cluster_end).unwrap_or("");
                cluster_face = if cluster_text.is_ascii() {
                    None
                } else {
                    let chars: Vec<char> = cluster_text.chars().collect();
                    wordcraft_fonts::emoji_sequence(&chars)
                        .then(|| wordcraft_fonts::FontDb::global().color_emoji_face(&chars, primary.id(), rc.bold, rc.italic))
                        .flatten()
                        .map(|f| FaceRef::of(&f))
                };
            }
            // An emoji cluster keeps its own face and its digits as typed: a numeral mode that
            // rewrote them would break the keycap the shaper draws.
            let emoji = cluster_face.filter(|_| i < cluster_end);
            let prev_emoji = cur.is_some_and(|k| k.emoji);
            let boxed = boxes && sym.is_some_and(|m| m.missing_box(c));
            // A non-breaking hyphen takes the face a hyphen would ([`drawn_hyphen`]); a symbol
            // font's codes keep their own mapping.
            let c = if sym.is_some() { show(c) } else { drawn_hyphen(c) };
            let dc = if emoji.is_some() { c } else { self.numeral_char(context, i, c, rtl) };
            let mark = is_mark(c);
            let complex = match cur {
                Some(k) if mark => k.complex,
                _ => rc_cs.is_some() && rc.uses_complex(dc),
            };
            let primary = if complex { primary_cs.unwrap_or(primary) } else { primary };
            let (bold, italic) = if complex { (rc.bold_cs, rc.italic_cs) } else { (rc.bold, rc.italic) };
            // A combining mark its character's face lacks ([`place_mark`], #7865). A symbol font's
            // codes and an emoji cluster keep their face.
            let ctx = MarkCtx { text, run_face, primary, bold, italic };
            let open = OpenSeg { segs: &mut segs, start: &mut seg_start, cur: &mut cur };
            let (with_base, moved) = place_mark(&ctx, c, dc, mark && emoji.is_none() && sym.is_none(), base, &mut matched, open);
            base = mark_base(base, mark, i, c, dc);
            let mut spaced = false;
            let face = match (emoji, cur) {
                (Some(face), _) => Some(face),
                (None, _) if moved.is_some() => moved.flatten(),
                (None, Some(k)) if mark && !k.emoji && (with_base || sym.is_some()) => {
                    spaced = twin;
                    k.face
                }
                // The symbol font's own missing-character box: never another face's glyph.
                _ if boxed => None,
                // 割注: one face for the whole notation (it is drawn as one cluster, with one face).
                _ if self.force_face.is_some_and(|f| f.covers(dc)) => self.force_face,
                _ if !complex && takes_east_asian_font(c, rc.hint_ea) && primary_ea.is_some_and(|f| f.covers(c)) => primary_ea,
                // A hinted run's quotes, dashes and bullets from a missing East Asian font are drawn
                // in the face its CJK text is.
                _ if !complex && hint_in_ea_face && hint_ambiguous(c) && ea_face.is_some_and(|f| f.covers(c)) => ea_face,
                _ if !c.is_control() && c != SOFT_HYPHEN && run_face.is_some_and(|f| f.covers(dc)) => run_face,
                _ if primary.covers(dc) || c.is_control() || c == SOFT_HYPHEN => None,
                // A space the font lacks (an old Arial has no narrow no-break space) is as wide as
                // in the font's metric twin, when one with it is installed. With none it stays in
                // the font, as wide as the shaper makes a space the font has no glyph for.
                _ if c.is_whitespace() => {
                    let (bold, italic) = if complex { (rc.bold_cs, rc.italic_cs) } else { (rc.bold, rc.italic) };
                    spaced = true;
                    space_twin(primary.get(), dc, bold, italic)
                }
                // A private-use code the run's font lacks: Word draws that font's missing glyph.
                _ if is_private_use(dc) => None,
                // Stay in the fallback face the word started in while it covers the letters.
                (None, Some(SegKey { face: Some(face), .. })) if !prev_emoji && !twin && face.covers(dc) => Some(face),
                _ if !complex && ea_face.is_some() && crate::kinsoku::is_east_asian(c) => ea_face,
                _ => wordcraft_fonts::FontDb::global().fallback_styled(dc, primary.id(), bold, italic).map(|f| FaceRef::of(&f)),
            };
            twin = spaced;
            let small = small_key(cur, mark, rc, c);
            let key = SegKey { face, small, complex, rtl, emoji: emoji.is_some() };
            match cur {
                Some(previous) if previous.same(&key) => {}
                Some(previous) => {
                    segs.push((seg_start, i, previous));
                    seg_start = i;
                    cur = Some(key);
                }
                None => cur = Some(key),
            }
        }
        if let Some(previous) = cur {
            segs.push((seg_start, text.len(), previous));
        }
        segs
    }

    /// Style index for a resolved char in `face` (caps-scaled `size` override for small caps).
    pub(super) fn style(&mut self, rc: &Arc<ResolvedChar>, face_override: Option<FaceRef>, small: bool) -> u32 {
        self.style_with_line(rc, face_override, small, None)
    }

    /// [`Self::style`] for characters drawn from `line_font` rather than the run's font: East
    /// Asian characters in the run's East Asian font. When `line_font` is missing and Word has a
    /// line for it (SimSun), the style takes that line instead of the substitute's.
    fn style_with_line(&mut self, rc: &Arc<ResolvedChar>, face_override: Option<FaceRef>, small: bool, line_font: Option<&str>) -> u32 {
        let family = lookup_family(self.env.doc, self.env.font_substitutes, &rc.font);
        let r = wordcraft_fonts::word::resolve(family, rc.bold, rc.italic);
        let face = face_override.unwrap_or(r.face);
        // The display list reads every run's format (link target, strike kind, underline colour,
        // baseline shift…) from its StyleRun, so runs share one only when their formats are equal.
        // Keyed by a hash of the commonly varying fields (no allocation: this runs for every shaped
        // piece), then confirmed by comparing whole formats within the bucket.
        let key = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (face.id(), small, &rc.font, rc.size.to_bits(), rc.bold, rc.italic, rc.color, rc.highlight, rc.shading).hash(&mut h);
            (rc.underline_color, rc.strike, rc.double_strike, &rc.link, rc.ins, rc.del, rc.hidden, line_font).hash(&mut h);
            h.finish()
        };
        // `line_font` is in the key: CJK text measured with its East Asian font keeps its own style.
        let bucket = self.style_index.entry(key).or_default();
        // Formats that never compare equal (a NaN from a hostile file) get their own styles; a capped
        // scan keeps such a bucket from turning quadratic.
        for &(i, s) in bucket.iter().rev().take(64) {
            if s == small
                && let Some(st) = self.styles.get(i as usize)
                && st.face.id() == face.id()
                && (Arc::ptr_eq(&st.rc, rc) || *st.rc == **rc)
            {
                return i;
            }
        }
        // Small capitals are set at 80% of the size rounded to the half point (16 pt -> 13, 14 -> 11,
        // 12 -> 9.5, #7062), but a small-caps piece is measured for the line at the full size: a
        // Small Caps line is as tall as without Small Caps, as in Word (#7063).
        let size = if small { rc.small_caps_size() } else { rc.draw_size() };
        let line_size = rc.draw_size();
        // Word sizes missing symbol fonts (and Apple's one-em Symbol) by their own metrics.
        // Keep these heights independent of the fallback face drawing each glyph: its taller
        // ascent or descent must not enlarge a symbol run. Other known missing-font lines use
        // the same override; installed fonts otherwise keep their real face metrics.
        // A Word 97-2003 file with "add only 2 pt of external leading" lays a Courier New line
        // out one em tall, and a line of any other font (installed or not) its size plus 2 pt:
        // the font's own descent below the baseline, the rest above it.
        // "Don't add leading between rows of text" (below compatibility mode 15) drops a font's
        // external leading.
        let leading = {
            let s = &self.env.doc.settings;
            !(s.no_leading && s.compat_mode < 15)
        };
        let ext_2pt = self.env.doc.settings.ext_leading_2pt_only;
        let line = if ext_2pt && is_courier_new(&rc.font) {
            Some(one_em_line(&r.face))
        } else if ext_2pt {
            None
        } else {
            // East Asian characters drawn from a missing East Asian font take that font's line, or
            // the line of the face Word draws it in by its name (Microsoft YaHei for 仿宋_GB2312).
            line_font
                .map(|f| super::chars::face_named_by_script(f).unwrap_or(f))
                .and_then(|f| wordcraft_fonts::word::missing_font_line_leading(f, &wordcraft_fonts::word::resolve(f, rc.bold, rc.italic), leading))
                .or_else(|| {
                    // A missing font the font table marks as a symbol font has Symbol's line.
                    // A measured name Word draws in another face (Palatino) has the line of the
                    // font table alternate it is drawn in (Book Antiqua). A missing font drawn in a
                    // face picked by the script of its name (Microsoft YaHei for 仿宋_GB2312) has
                    // that face's line.
                    let by_name = super::chars::face_named_by_script(&rc.font).is_some_and(|f| f == family);
                    let font = super::chars::symbol_class_as(self.env.doc, &rc.font)
                        .unwrap_or(if by_name || wordcraft_fonts::word::measured_as_substitute(&rc.font) { family } else { &rc.font });
                    wordcraft_fonts::word::missing_font_line_leading(font, &r, leading)
                })
        };
        let (ascent, descent) = match line {
            Some((a, d)) => (a * f64::from(line_size), d * f64::from(line_size)),
            None if ext_2pt => {
                // A superscript or subscript counts like the same text not raised or lowered: the
                // line of its full size, stored at the drawn size (`StyleRun::line_extent` scales it
                // back by size / drawn size).
                let (full, draw) = (f64::from(rc.size), f64::from(rc.draw_size()));
                if rc.vert_align != wordcraft_doc::props::VertAlign::Baseline && full.is_finite() && full > 0.0 && draw > 0.0 {
                    let k = draw / full;
                    let (a, d) = size_plus_2pt_line(&r.face, f64::from(line_size) / k);
                    (a * k, d * k)
                } else {
                    size_plus_2pt_line(&r.face, f64::from(line_size))
                }
            }
            None => {
                // A character Times New Roman or its metric twin lacks: the twin lacks more than
                // Times New Roman ("‒", "₽" in Liberation Serif), so the line is as tall as the
                // run's font, as with Times New Roman in Word, not as the taller fallback. East
                // Asian text keeps its face's height.
                let metrics = if face_override.is_some() && is_times_twin(&r.face.family) && !face.is_east_asian() { r.face } else { face };
                // Without leading, the line loses the part of its gap outside the font's Windows
                // cell.
                let (a, d) =
                    if !leading { wordcraft_fonts::word::line_metrics_no_leading(&metrics) } else { wordcraft_fonts::word::line_metrics(&metrics) };
                let k = f64::from(line_size) / metrics.upem.max(1.0);
                (a * k, d * k)
            }
        };
        // A fallback face (letters the requested font lacks) is emboldened or slanted when it has
        // no bold or italic of its own.
        let (synth_bold, synth_italic) = match face_override {
            None => (r.synth_bold, r.synth_italic),
            Some(f) => (rc.bold && f.get().weight < 600.0, rc.italic && !f.get().italic),
        };
        let st = StyleRun {
            face,
            requested_face: r.face,
            size,
            synth_bold,
            synth_italic,
            rc: rc.clone(),
            ascent: ascent as f32,
            descent: descent as f32,
            shift: rc.baseline_shift(),
            missing_widths: r.substituted && face.id() == r.face.id() && has_missing_widths(&rc.font, rc.bold, rc.italic),
            langs: super::model::RunLangs::of(rc),
        };
        // A `u32` index (like the glyph ranges) counts more distinct formats than a paragraph can
        // hold in memory, so every format keeps its own style.
        let i = u32::try_from(self.styles.len()).unwrap_or(u32::MAX);
        self.styles.push(st);
        self.style_index.entry(key).or_default().push((i, small));
        i
    }

    /// Record that text asking for `font` (not installed) was drawn in `drawn`, once per pair;
    /// at most 64 pairs a paragraph, so a hostile file can't grow the list without bound. Symbol
    /// fonts (Symbol, Wingdings…) are drawn as their Unicode equivalents on purpose: not worth
    /// reporting (most Word bullets would be). A blank name (a file's `w:ascii=" "`) names no font
    /// to report.
    fn note_substituted(&mut self, font: &str, drawn: FaceRef) {
        if font.trim().is_empty() || wordcraft_doc::symbol_fonts::is_symbol_font(font) {
            return;
        }
        let font = reported_font_name(font);
        if !self.substituted.iter().any(|(f, d)| d.id() == drawn.id() && f == font) && self.substituted.len() < 64 {
            self.substituted.push((font.to_string(), drawn));
        }
    }

    /// Record the `missing` fonts the segments of `text` ask for, with the faces they are drawn
    /// in (`primary`, the complex-script and the East Asian font's faces, or a segment's own).
    /// Segments that draw nothing ([`draws_something`]) ask for no font.
    fn note_missing_fonts(
        &mut self,
        text: &str,
        segs: &[(usize, usize, SegKey)],
        (primary, primary_cs, primary_ea): (FaceRef, Option<FaceRef>, Option<FaceRef>),
        missing: &MissingFonts,
    ) {
        if missing.latin.is_none() && missing.complex.is_none() && missing.east_asian.is_none() && missing.east_asian_chosen.is_none() {
            return;
        }
        for &(a, b, key) in segs {
            let Some(sub) = text.get(a..b).filter(|t| t.chars().any(draws_something)) else { continue };
            let drawn = key.face.unwrap_or(if key.complex { primary_cs.unwrap_or(primary) } else { primary });
            if key.complex {
                if let Some(cs) = missing.complex {
                    self.note_substituted(cs, drawn);
                }
                continue;
            }
            // The segment's CJK characters drawn in the installed East Asian font ask for nothing
            // missing; other characters a fallback put in that same face still ask for the Latin
            // font.
            let in_ea_font = key.face.zip(primary_ea).is_some_and(|(f, ea)| f.id() == ea.id());
            let ea = |c: char| takes_east_asian_font(c, missing.hint);
            let latin_chars = sub.chars().any(|c| draws_something(c) && !ea(c));
            // CJK text asks for the East Asian font when the run names one; the Latin font only
            // for the other characters, or for CJK text when no East Asian font is named.
            let asks_latin = latin_chars || (!missing.names_east_asian && !in_ea_font);
            if let Some(f) = missing.latin.filter(|_| asks_latin) {
                self.note_substituted(f, drawn);
            }
            // A missing East Asian font has no face of its own: CJK text drawn in the East Asian
            // face is in its font table alternate (#2702) and still asks for it.
            if let Some(f) = missing.east_asian.filter(|_| sub.chars().any(ea)) {
                self.note_substituted(f, drawn);
            }
            if let Some(f) = missing.east_asian_chosen.filter(|_| in_ea_font && sub.chars().any(ea)) {
                self.note_substituted(f, drawn);
            }
        }
    }

    /// Shape `text` (a piece of the paragraph starting at byte `base`) in one style and append clusters.
    pub(super) fn shape(&mut self, text: &str, base: usize, rc: &Arc<ResolvedChar>, kind_override: Option<ClKind>) {
        self.shape_with(text, base, rc, kind_override, Dir::Para);
    }

    /// `dir`: the bidi levels `text` is shaped by (see [`Dir`]).
    pub(super) fn shape_with(&mut self, text: &str, base: usize, rc: &Arc<ResolvedChar>, kind_override: Option<ClKind>, dir: Dir<'_>) {
        self.shape_around(text, base, rc, kind_override, dir, ShapeContext::default());
    }

    /// `around`: the text shown beside `text`, which its first and last letters may join.
    pub(super) fn shape_around(
        &mut self,
        text: &str,
        base: usize,
        rc: &Arc<ResolvedChar>,
        kind_override: Option<ClKind>,
        dir: Dir<'_>,
        around: ShapeContext<'_>,
    ) {
        if text.is_empty() {
            return;
        }
        // Complex-script characters (Persian, Arabic…) use the run's complex-script font, size,
        // bold and italic.
        let rc_cs: Option<Arc<ResolvedChar>> = text.chars().any(|c| rc.uses_complex(c)).then(|| Arc::new(rc.complex()));
        let family = lookup_family(self.env.doc, self.env.font_substitutes, &rc.font);
        let resolved = wordcraft_fonts::word::resolve(family, rc.bold, rc.italic);
        // The requested font is missing when it was substituted, or when another family stands in
        // for it: its font table alternate (#2702), which may itself be installed.
        let requested_missing = resolved.substituted || !family.eq_ignore_ascii_case(&rc.font);
        let primary = resolved.face;
        // Symbol-font characters are laid out as their Unicode equivalents.
        // A missing font the font table marks as a symbol font is drawn as Symbol.
        let sym = self.symbol_run(&rc.font, &resolved);
        let show = |c: char| sym.map_or(c, |m| m.show(c));
        // A code the symbol font has no glyph for is its empty box, in the paragraph's own text
        // (list labels and field results keep their characters).
        let boxes = matches!(dir, Dir::Para);
        // A font isn't installed when it was substituted, or looked up as a missing roman font or
        // its font table alternate (#2702).
        let resolved_cs = rc_cs.as_ref().map(|r| {
            let family = lookup_script_family(self.env.doc, self.env.font_substitutes, &r.font);
            let resolved = wordcraft_fonts::word::resolve(family, r.bold, r.italic);
            (resolved.face, resolved.substituted || !family.eq_ignore_ascii_case(&r.font))
        });
        let primary_cs = resolved_cs.map(|(face, _)| face);
        // Chinese, Japanese and Korean characters use the run's East Asian font (`w:eastAsiaTheme`
        // over `w:eastAsia`) when it, or the font table alternate it is drawn in (#2702), is
        // installed and has them.
        // A missing East Asian font the user picked a font to show it in (Font Substitution) is
        // drawn and measured in that font, as if it were installed: (font, face, missing, chosen).
        // With `w:hint="eastAsia"`, characters of ambiguous script (curly quotes, dashes,
        // ellipses) take the East Asian font too.
        let ea_text = |c: char| takes_east_asian_font(c, rc.hint_ea);
        let wanted_ea = super::chars::east_asian_font(self.env.doc, rc)
            .filter(|f| !f.eq_ignore_ascii_case(&rc.font) && text.chars().any(ea_text))
            .map(|f| match self.env.font_substitutes.chosen(f) {
                Some(chosen) => {
                    let mut r = wordcraft_fonts::word::resolve(chosen, rc.bold, rc.italic);
                    r.substituted = false;
                    (f, r, false, true)
                }
                None => {
                    let family = lookup_script_family(self.env.doc, self.env.font_substitutes, f);
                    let resolved = wordcraft_fonts::word::resolve(family, rc.bold, rc.italic);
                    (f, resolved, resolved.substituted || !family.eq_ignore_ascii_case(f), false)
                }
            });
        // A substitute chosen for the East Asian font by name (仿宋_GB2312 drawn in an installed
        // FangSong, not in whatever CJK face comes first) stands in for it too; a named family none
        // of whose substitutes is installed resolves to the generic fallback, which stands in for
        // nothing: the run's own fonts are used instead.
        let primary_ea = wanted_ea.and_then(|(f, r, _, _)| {
            let fallback = || wordcraft_fonts::word::resolve(wordcraft_fonts::FALLBACK_FAMILY, rc.bold, rc.italic).face;
            (!r.substituted || (wordcraft_fonts::word::has_named_substitutes(f) && r.face.id() != fallback().id())).then_some(r.face)
        });
        // A hinted run's characters of ambiguous script from a missing East Asian font with no
        // face standing in for it: Word's advances for that font, when it has them (SimSun).
        let hint_widths = wanted_ea.filter(|_| rc.hint_ea && primary_ea.is_none()).map(|(f, _, _, _)| f);
        // The levels by byte of `text`, from `lbase` on.
        let (levels, lbase): (&[u8], usize) = match dir {
            Dir::Para => (&self.levels, base),
            Dir::Own(l) => (l, 0),
            Dir::Guess => (&[], 0),
        };
        let use_levels = !levels.is_empty();
        let context = if self.env.numeral == NumeralMode::Context && use_levels { context_digit_dirs(text, levels, lbase) } else { Vec::new() };
        // A missing Thai font: one face for the run's Thai and Latin text (#1549). A run with its
        // own complex-script font keeps that font for the Thai letters.
        let run_face: Option<FaceRef> = if primary_cs.is_none_or(|f| f.id() == primary.id()) {
            thai_run_face(&rc.font, requested_missing, primary, text, rc.bold, rc.italic)
        } else {
            None
        };
        // One fallback face for the run's East Asian characters: the first face in fallback order
        // covering every character the primary font lacks, so the run draws in a single CJK face
        // instead of mixing faces per character (e.g. a bundled Japanese Mincho for JIS-covered
        // ideographs beside a Simplified-Chinese sans for the rest). Whitespace and characters the
        // primary covers don't constrain the choice. `None` keeps the per-character fallback.
        let ea_face: Option<FaceRef> = {
            let ea: Vec<char> = text
                .chars()
                .filter(|c| crate::kinsoku::is_east_asian(*c) && !primary.covers(*c) && !c.is_whitespace() && !c.is_control() && *c != SOFT_HYPHEN)
                .collect();
            if ea.is_empty() {
                None
            } else {
                wordcraft_fonts::FontDb::global().fallback_for_run(&ea, primary.id(), rc.bold, rc.italic).map(|f| FaceRef::of(&f))
            }
        };
        let segs = self.segment_keys(SegmentInput {
            text,
            rc,
            rc_cs: rc_cs.as_ref(),
            primary,
            primary_cs,
            primary_ea,
            run_face,
            ea_face,
            hint_in_ea_face: hint_widths.is_some(),
            sym,
            boxes,
            levels,
            lbase,
            use_levels,
            context: &context,
        });
        let missing = MissingFonts {
            latin: requested_missing.then_some(rc.font.as_str()),
            complex: rc_cs.as_ref().filter(|_| resolved_cs.is_some_and(|(_, missing)| missing)).map(|r| r.font.as_str()),
            east_asian: wanted_ea.filter(|(_, _, missing, _)| *missing).map(|(f, _, _, _)| f),
            names_east_asian: wanted_ea.is_some(),
            east_asian_chosen: wanted_ea.filter(|(_, _, _, chosen)| *chosen).map(|(f, _, _, _)| f),
            hint: rc.hint_ea,
        };
        self.note_missing_fonts(text, &segs, (primary, primary_cs, primary_ea), &missing);
        let no_kern = [wordcraft_fonts::feature_value(b"kern", 0)];
        for (a, b, key) in segs {
            let Some(sub) = text.get(a..b) else { continue };
            let rc = match (&rc_cs, key.complex) {
                (Some(cs), true) => cs.clone(),
                _ => rc.clone(),
            };
            let rc = &rc;
            let small = key.small;
            // CJK text drawn from the run's missing East Asian font is measured with that font.
            let line_font = missing.east_asian.filter(|_| !key.complex && sub.chars().any(ea_text));
            // A complex-script segment the run's complex-script face covers is drawn in that face,
            // looked up as a script font ([`lookup_script_family`]): `style` would look its font
            // up as a run font, in Calibri or a core font, which have no Arabic or Hebrew.
            let face = key.face.or(primary_cs.filter(|_| key.complex));
            let si = self.style_with_line(rc, face, small, line_font);
            let Some(st) = self.styles.get(si as usize).cloned() else { continue };
            // All Caps and Small Caps draw each letter's one-character capital ([`caps_char`],
            // which follows the run's language): one document character is one drawn character.
            let upper = rc.caps || rc.small_caps;
            // Displayed text: numeral substitution is 1 char → 1 char; `map_starts` holds where
            // each document char's displayed form starts and `orig_of` maps it back to the char's
            // original byte offset (+ a `sub.len()` sentinel).
            let substituted = !key.emoji && sub.char_indices().any(|(i, c)| self.numeral_char(&context, a + i, c, key.rtl) != c);
            let mut mapped = String::new();
            let mut map_starts: Vec<usize> = Vec::new();
            let mut orig_of: Vec<usize> = Vec::new();
            if substituted {
                mapped = String::with_capacity(sub.len().saturating_add(8));
                for (i, c) in sub.char_indices() {
                    map_starts.push(mapped.len());
                    orig_of.push(i);
                    mapped.push(self.numeral_char(&context, a + i, c, key.rtl));
                }
                orig_of.push(sub.len());
            }
            let shape_text = if substituted { mapped.as_str() } else { sub };
            let map = |c: char| {
                let d = show(c);
                if sym.is_none() && drawn_hyphen(c) != c {
                    // Drawn and measured as the font's own hyphen ([`drawn_hyphen`]).
                    drawn_hyphen(c)
                } else if d != c {
                    d
                } else if c == '\u{a0}' {
                    // Word sets a no-break space as wide as a space; some fonts draw their own
                    // U+00A0 glyph wider. Only the shaping changes: line breaking reads the text.
                    ' '
                } else if upper {
                    caps_char(rc, c)
                } else {
                    c
                }
            };
            // The shaper kerns by default; Word kerns only when Kerning for fonts covers the size.
            // Word draws no ligatures unless the run asks for them (`w14:ligatures`; Font ›
            // Advanced › Ligatures defaults to None), so without it every ligature feature is
            // turned off instead of leaving the shaper's default (standard and contextual on).
            // Required ligatures and complex-script forms (`rlig`, `ccmp`, init/medi/fina…) stay.
            let [kern_off] = no_kern;
            // Khmer shaping builds its syllables (pre-base vowels, stacked signs) in `liga` and
            // `clig`, so a run's ligature setting never reaches Khmer text: Word ignores it there.
            let khmer = shape_text.chars().any(is_khmer);
            let ligatures = rc.ligatures.filter(|_| !khmer);
            let [liga, clig, hlig, dlig] = ligature_features(ligatures.unwrap_or_default());
            let all = [kern_off, liga, clig, hlig, dlig];
            let from = usize::from(rc.kerned());
            let to = if khmer { 1 } else { all.len() };
            // Number forms, number spacing, stylistic sets and contextual alternates come after.
            let mut list = FeatureList::new();
            list.extend(all.get(from..to).unwrap_or_default());
            list.extend(table_width_ligatures(ligatures.is_some() || key.complex || !st.missing_widths, shape_text).as_slice());
            if rc.num_form.is_some() || rc.num_spacing.is_some() || rc.stylistic_sets.is_some() || rc.contextual_alternates.is_some() {
                let khmer = rc.contextual_alternates.is_some() && shape_text.chars().any(is_khmer);
                list.extend(number_and_set_features(rc, khmer).as_slice());
            }
            let features: &[wordcraft_fonts::Feature] = list.as_slice();
            // Letters join across a change of font or direction inside the run too.
            let around = ShapeContext {
                before: if a == 0 { around.before } else { text.get(..a).unwrap_or("") },
                after: if b == text.len() { around.after } else { text.get(b..).unwrap_or("") },
            };
            // The run's language (`w:lang`) picks the font's forms for it, as in Word: Serbian
            // italic б г д п т, not the Russian ones (#5068). It is the language of the run's
            // non-complex text; complex-script text has its own (`w:lang/@w:bidi`, not resolved
            // yet) and keeps the font's default forms.
            let lang = if key.complex { None } else { rc.lang.as_deref() };
            let shaped = if use_levels {
                wordcraft_fonts::shape_run_in_lang(&st.face, shape_text, features, map, key.rtl, around, lang)
            } else {
                wordcraft_fonts::shape_in_lang(&st.face, shape_text, features, map, around, lang)
            };
            let k = st.size / st.face.upem.max(1.0) as f32;
            let hscale = rc.scale / 100.0;
            // A missing font Word has advances for (Univers, Verdana, Tahoma, Century Gothic,
            // SimSun, Aptos, Aptos Display, Trebuchet MS, Garamond) keeps them: the substitute's glyph is drawn at the start of a cell as wide
            // as the real font's (`missing_font_advance`).
            let word_advances = resolved.substituted && !key.complex && st.face.id() == primary.id() && st.size.is_finite() && st.size > 0.0;
            // A missing font Word has per-form Arabic advances for (Traditional Arabic) keeps them
            // for every character it has one for, joining forms decided over the segment and the
            // text around it (letters join across format changes).
            let font_missing = if key.complex { resolved_cs.is_some_and(|(_, missing)| missing) } else { resolved.substituted };
            let arabic: Vec<(usize, Option<f64>)> = if font_missing
                && st.size.is_finite()
                && st.size > 0.0
                && wordcraft_fonts::word_widths_arabic::has_arabic_widths(&rc.font)
            {
                let shown: String = shape_text.chars().map(map).collect();
                wordcraft_fonts::word_widths_arabic::missing_arabic_char_advances(&rc.font, rc.bold, rc.italic, &shown, around.before, around.after)
                    .map(|w| shape_text.char_indices().map(|(i, _)| i).zip(w).collect())
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            // Group glyphs by cluster byte offset; graphemes may span several shaper clusters.
            // Complex-script syllables the graphemes split (Myanmar vowel signs, stacked
            // consonants) stay one cluster: the caret never stops inside them.
            let bounds: Vec<usize> = wordcraft_doc::cluster::cluster_starts(shape_text);
            let seg_c0 = self.clusters.len();
            let kerned_ltr = rc.kerned() && !key.rtl;
            let mut unscaled = None;
            let mut gi = 0usize;
            for (bi, &gs) in bounds.iter().enumerate() {
                let ge = bounds.get(bi + 1).copied().unwrap_or(shape_text.len());
                let g0 = self.glyphs.len() as u32;
                let gi0 = gi;
                let mut adv = 0.0f32;
                while let Some(g) = shaped.get(gi) {
                    if g.cluster >= ge {
                        break;
                    }
                    self.glyphs.push(Glyph { gid: g.gid, dx: adv + g.x_offset as f32 * k * hscale, dy: g.y_offset as f32 * k });
                    adv += g.x_advance as f32 * k * hscale;
                    gi += 1;
                }
                let s = shape_text.get(gs..ge).unwrap_or("");
                // Clusters index the document text, never the displayed text.
                let (cs, ce) = if substituted { remap_range(&map_starts, &orig_of, sub.len(), gs, ge) } else { (gs, ge) };
                let boxed = sym.filter(|_| boxes).and_then(|m| self.missing_symbol_box(m, s, &st, hscale, g0, (base + a + cs, base + a + ce)));
                let g1 = self.glyphs.len() as u32;
                let ch = s.chars().next().unwrap_or(' ');
                let kind = kind_override.unwrap_or(if ch == ' ' || ch == '\u{3000}' {
                    ClKind::Space
                } else if ch == SOFT_HYPHEN {
                    ClKind::Marker
                } else {
                    ClKind::Text
                });
                // A missing Symbol font's character is as wide as Symbol makes it; the substitute's
                // glyph is drawn at the cluster's start.
                let sym_adv = sym
                    .and_then(|m| m.advance(single_char(sub.get(cs..ce).unwrap_or(""))?))
                    .map(|em| em as f32 * st.size * hscale)
                    .filter(|w| w.is_finite());
                // The substitute's kerning pairs aren't the missing font's: Word's advance stands.
                // A hinted run's quote, dash or bullet from a missing East Asian font is as wide as
                // Word makes it in that font (SimSun's full-width quotes), as its CJK text is.
                let hint_adv = hint_widths
                    .filter(|_| !key.complex && st.size.is_finite() && st.size > 0.0)
                    .and_then(|f| self.ea_hint_advance(f, s, map, rc, st.size * hscale, g0));
                let set_adv = boxed
                    .or(sym_adv)
                    .or(hint_adv)
                    .or_else(|| arabic_advance(&arabic, gs, ge, st.size * hscale))
                    .or_else(|| word_advances.then(|| self.missing_font_advance(s, map, rc, st.size * hscale, g0)).flatten());
                // What kerning added to a single-glyph text cluster's advance: its pair with the next
                // glyph. An advance set from Word's own widths holds no kerning from the shaper.
                let single = kerned_ltr && set_adv.is_none() && kind == ClKind::Text && g1 == g0 + 1 && gi == gi0 + 1;
                let kern = single_glyph_kern(shaped.get(gi0).filter(|_| single), &mut unscaled, &st.face).map_or(0.0, |pair| pair * k * hscale);
                let adv = set_adv.unwrap_or(adv);
                let adv = if kind == ClKind::Marker {
                    0.0
                } else {
                    adv + rc.spacing + self.balanced_dbcs_spacing(ch, rc) + self.extra_word_space(kind, rc.size)
                };
                self.clusters.push(Cluster {
                    start: base + a + cs,
                    end: base + a + ce,
                    adv,
                    kind,
                    style: si,
                    g0,
                    g1: if kind == ClKind::Marker { g0 } else { g1 },
                    break_after: false,
                    obj_h: 0.0,
                    obj_d: 0.0,
                    dot: s == ".",
                    num: NumPart::of(s),
                    warichu: false,
                    kern,
                });
            }
            if matches!(dir, Dir::Para) {
                self.split_ligature_advances(seg_c0, rc.spacing, key.rtl);
            }
        }
    }

    /// Fit Text (`w:fitText`, ECMA-376 §17.3.2.14), once the paragraph's runs are shaped: a run,
    /// or the runs next to each other sharing its id, take exactly the set width, as Word lays
    /// them out (measured). `run_ends` holds each run's end byte, in order. Growing, the extra room
    /// is split evenly after every cluster but the last (a lone cluster takes all of it); spaces
    /// count. Shrinking, every cluster and its glyphs are squeezed by width / natural width.
    /// With "Balance SBCS characters and DBCS characters" on (`w:balanceSingleByteDoubleByteWidth`,
    /// ECMA-376 Part 1 §17.15.3.1), Word gives a double-byte (full-width) character its run's
    /// character spacing twice; this is the second copy (0 otherwise). Fitted runs ignore the
    /// spacing, so they get none.
    fn balanced_dbcs_spacing(&self, ch: char, rc: &ResolvedChar) -> f32 {
        if self.env.doc.settings.balance_sbcs_dbcs_width && rc.fit_text.is_none() && crate::kinsoku::is_double_byte(ch) { rc.spacing } else { 0.0 }
    }

    pub(super) fn fit_text(&mut self, run_ends: &[usize]) {
        let fit_of = |b: &Self, i: usize| {
            let c = b.clusters.get(i)?;
            let fit = b.styles.get(c.style as usize)?.rc.fit_text?;
            Some((fit, run_ends.partition_point(|&e| e <= c.start)))
        };
        let mut i = 0;
        while i < self.clusters.len() {
            let Some((fit, run)) = fit_of(self, i) else {
                i += 1;
                continue;
            };
            let mut j = i + 1;
            while let Some((next, next_run)) = fit_of(self, j) {
                if next_run != run && (fit.id.is_none() || next.id != fit.id) {
                    break;
                }
                j += 1;
            }
            self.fit_region(i, j, fit.width);
            i = j;
        }
    }

    /// Lays clusters `c0..c1` out `width` points wide (see [`Self::fit_text`]).
    fn fit_region(&mut self, c0: usize, c1: usize, width: f32) {
        if !(width.is_finite() && width > 0.0) {
            return;
        }
        let counted: Vec<usize> = (c0..c1).filter(|&k| self.clusters.get(k).is_some_and(|c| c.kind != ClKind::Marker)).collect();
        let natural: f32 = counted.iter().filter_map(|&k| self.clusters.get(k)).map(|c| c.adv).sum();
        let Some(&last) = counted.last() else { return };
        if !natural.is_finite() || natural < 0.0 {
            return;
        }
        if natural <= width {
            self.spread(&counted, last, width - natural);
            return;
        }
        self.squeeze(&counted, width / natural);
    }

    /// Lays the whole paragraph out `width` points wide, as Word does in a table cell set to Fit
    /// text (ECMA-376 Part 1 §17.4.68, `w:tcFitText`): wider text takes one whole-percent
    /// horizontal scale and the leftover is spread as spacing; narrower text keeps its glyph
    /// widths and the extra room goes after every character but the last. Either way the text
    /// ends exactly `width` from its start.
    pub(super) fn fit_para(&mut self, width: f32) {
        if !(width.is_finite() && width > 0.0) {
            return;
        }
        let counted: Vec<usize> = (0..self.clusters.len()).filter(|&k| self.clusters.get(k).is_some_and(|c| c.kind != ClKind::Marker)).collect();
        let Some(&last) = counted.last() else { return };
        let sum = |b: &Self| -> f32 { counted.iter().filter_map(|&k| b.clusters.get(k)).map(|c| c.adv).sum() };
        let natural = sum(self);
        if !natural.is_finite() || natural <= 0.0 {
            return;
        }
        if natural > width {
            self.squeeze(&counted, ((100.0 * width / natural).floor() / 100.0).max(0.01));
        }
        let room = width - sum(self);
        if room > 0.0 {
            self.spread(&counted, last, room);
        }
    }

    /// Adds `room` points evenly after every cluster of `counted` but `last` (after the only one
    /// when there is one).
    fn spread(&mut self, counted: &[usize], last: usize, room: f32) {
        let extra = room / counted.len().saturating_sub(1).max(1) as f32;
        for &k in counted {
            if (k != last || counted.len() == 1)
                && let Some(c) = self.clusters.get_mut(k)
            {
                c.adv += extra;
            }
        }
    }

    /// Scales the clusters of `counted` horizontally by `f`.
    fn squeeze(&mut self, counted: &[usize], f: f32) {
        // Squeezed glyphs are drawn narrower too, as a character scale would draw them.
        let mut restyled: Vec<(u32, u32)> = Vec::new();
        for &k in counted {
            let Some(c) = self.clusters.get(k) else { continue };
            let (style, g0, g1) = (c.style, c.g0 as usize, c.g1 as usize);
            for g in self.glyphs.get_mut(g0..g1).unwrap_or_default() {
                g.dx *= f;
            }
            let new_style = match restyled.iter().find(|(old, _)| *old == style) {
                Some(&(_, new)) => Some(new),
                None => self.styles.get(style as usize).cloned().and_then(|mut st| {
                    let mut rc = (*st.rc).clone();
                    rc.scale = (rc.scale * f).max(0.01);
                    st.rc = Arc::new(rc);
                    let new = u32::try_from(self.styles.len()).ok()?;
                    self.styles.push(st);
                    restyled.push((style, new));
                    Some(new)
                }),
            };
            if let Some(c) = self.clusters.get_mut(k) {
                c.adv *= f;
                if let Some(new) = new_style {
                    c.style = new;
                }
            }
        }
    }

    /// Immersive Reader's Text Spacing widens each word space by a quarter em (`size`).
    fn extra_word_space(&self, kind: ClKind, size: f32) -> f32 {
        if kind == ClKind::Space && self.env.text_spacing { super::paragraph::TEXT_SPACING_WORD * size } else { 0.0 }
    }

    /// A code a missing symbol font has no glyph for, as the one-character cluster `s` whose
    /// glyphs start at `g0` (doc bytes `range`): Word draws that font's empty box, as wide as the
    /// font's own. One blank glyph keeps the character in the text output and the box is drawn
    /// over it (`enclosures`). Returns its advance (points). An installed symbol font draws its
    /// own missing glyph (glyph 0), so this is `None` for it.
    fn missing_symbol_box(&mut self, sym: SymbolRun<'_>, s: &str, st: &StyleRun, hscale: f32, g0: u32, range: (usize, usize)) -> Option<f32> {
        let c = single_char(s)?;
        if sym.installed() || !sym.missing_box(c) {
            return None;
        }
        let (box_adv, bw, bh, stroke) = sym.missing_box_metrics(st.size)?;
        let adv = box_adv * hscale;
        let bw = bw * hscale;
        if !(adv.is_finite() && bw.is_finite() && bh.is_finite()) {
            return None;
        }
        self.glyphs.truncate(g0 as usize);
        self.glyphs.push(Glyph { gid: st.face.glyph_for(' '), dx: 0.0, dy: 0.0 });
        let enclosed = Enclosed { kind: wordcraft_doc::para::ShapeKind::Rectangle, x: (adv - bw) / 2.0, top: bh, w: bw, h: bh, stroke };
        self.boxes.push((self.clusters.len(), range.0, range.1, enclosed));
        Some(adv)
    }

    /// The width (points) Word gives the one-character cluster `s` of a missing font it has
    /// advances for, when its single glyph starts at `g0`; `em` is the drawn size in points,
    /// character scale included.
    /// Word's advance for the one-character cluster `s` of a run hinted East Asian, drawn from its
    /// missing East Asian font `font_ea` (`em` points): only for characters of ambiguous script.
    fn ea_hint_advance(&self, font_ea: &str, s: &str, map: impl Fn(char) -> char, rc: &ResolvedChar, em: f32, g0: u32) -> Option<f32> {
        let mut chars = s.chars();
        let (Some(c), None) = (chars.next(), chars.next()) else { return None };
        if !hint_ambiguous(c) || self.glyphs.len() != (g0 as usize).saturating_add(1) {
            return None;
        }
        let w = crate::display::missing_font_width(font_ea, rc.bold, rc.italic, map(c))? as f32 * em;
        w.is_finite().then_some(w)
    }

    fn missing_font_advance(&self, s: &str, map: impl Fn(char) -> char, rc: &ResolvedChar, em: f32, g0: u32) -> Option<f32> {
        let mut chars = s.chars();
        let (Some(c), None) = (chars.next(), chars.next()) else { return None };
        if self.glyphs.len() != (g0 as usize).saturating_add(1) {
            return None;
        }
        let c = map(c);
        let em_w = crate::display::missing_font_width(&rc.font, rc.bold, rc.italic, c)?;
        let w = em_w as f32 * em;
        w.is_finite().then_some(w)
    }

    /// A ligature glyph (fi, ffi, lam-alef) sits on the first cluster of the letters it draws and
    /// the clusters after it have no glyph and no width, so the caret, clicks and selection edges
    /// inside it all land after the whole glyph. Give each letter an even share of the glyph's
    /// advance, as Word and browsers do (#1974). The glyph stays on the first cluster; in
    /// right-to-left text that cluster is the rightmost, so the glyph moves back by the other
    /// letters' shares to start at the ligature's left edge. Clusters are grapheme clusters, so a
    /// letter with a combining mark is never split.
    fn split_ligature_advances(&mut self, from: usize, spacing: f32, rtl: bool) {
        let mut i = from;
        while let Some(head) = self.clusters.get(i) {
            if head.kind != ClKind::Text || head.g1 <= head.g0 {
                i += 1;
                continue;
            }
            let n =
                self.clusters.get(i + 1..).unwrap_or(&[]).iter().take_while(|c| c.kind == ClKind::Text && c.g1 <= c.g0 && c.adv == spacing).count();
            if n == 0 {
                i += 1;
                continue;
            }
            // The letters after the head are glyphless and carry only their character spacing, so
            // the ligature's width is the glyph's advance (spacing included) plus those spacings.
            let unit = (head.adv + spacing * n as f32) / (n + 1) as f32;
            let (g0, g1) = (head.g0 as usize, head.g1 as usize);
            if unit.is_finite() {
                for c in self.clusters.get_mut(i..=i + n).unwrap_or(&mut []) {
                    c.adv = unit;
                }
                if rtl {
                    for g in self.glyphs.get_mut(g0..g1).unwrap_or(&mut []) {
                        g.dx -= unit * n as f32;
                    }
                }
            }
            // The ligature glyph's kerning pair with the following glyph belongs after its last
            // letter, not on the head inside the ligature (#8618).
            if let Some((head, rest)) = self.clusters.get_mut(i..=i + n).and_then(|cs| cs.split_first_mut())
                && let Some(last) = rest.last_mut()
            {
                last.kern = std::mem::take(&mut head.kern);
            }
            i += n + 1;
        }
    }

    /// How a run in `font` maps its characters as symbol-font codes; `None` for text that is not
    /// in a symbol font, or is already Unicode ([`Builder::unicode_text`]).
    fn symbol_run<'f>(&self, font: &'f str, resolved: &wordcraft_fonts::word::Resolved) -> Option<SymbolRun<'f>> {
        if self.unicode_text {
            return None;
        }
        SymbolRun::of(super::chars::symbol_class_as(self.env.doc, font).unwrap_or(font), resolved)
    }

    /// [`Builder::shape_atomic`] for text that is already Unicode, whatever font the run is set
    /// in: a symbol font's character map is not applied to it (© stays ©, not Symbol's 0xA9 ♥).
    pub(super) fn shape_atomic_unicode(&mut self, text: &str, start: usize, end: usize, rc: &Arc<ResolvedChar>) {
        let was = std::mem::replace(&mut self.unicode_text, true);
        self.shape_atomic(text, start, end, rc);
        self.unicode_text = was;
    }

    /// A field's result: one cluster as [`Builder::shape_atomic`] lays it out, unless it is wider
    /// than `room` (the line's width). Then each of its graphemes is a cluster of its own, so the
    /// line can break inside the result as in ordinary text, as Word wraps a long field result
    /// (#5838). Every piece stands for the whole field in the paragraph (`start..end`), so caret
    /// stops, form and field shading treat each as the field; each draws its own part of the
    /// result. A result that reads right to left, or sits in right-to-left text, stays one
    /// cluster. Returns each piece but the last: its cluster index and the byte offset in `text`
    /// it ends at, where the caller decides whether a line may break.
    pub(super) fn shape_wrapping(&mut self, text: &str, (start, end): (usize, usize), rc: &Arc<ResolvedChar>, room: f32) -> Vec<(usize, usize)> {
        let (c0, g0, s0, f0) = (self.clusters.len(), self.glyphs.len(), self.shown.len(), self.faces.len());
        self.shape_atomic(text, start, end, rc);
        let wide = self.clusters.len() == c0 + 1 && self.clusters.get(c0).is_some_and(|c| c.kind == ClKind::Text && c.adv > room);
        let rtl = self.levels.get(start).is_some_and(|l| l % 2 == 1) || text.chars().any(wordcraft_fonts::is_rtl);
        if !wide || rtl {
            return Vec::new();
        }
        self.clusters.truncate(c0);
        self.glyphs.truncate(g0);
        self.shown.truncate(s0);
        self.faces.truncate(f0);
        self.shape_with(text, start, rc, None, Dir::Guess);
        let n = self.clusters.len();
        let mut pieces = Vec::new();
        for k in c0..n {
            let Some(c) = self.clusters.get_mut(k) else { continue };
            let (a, b) = (c.start.saturating_sub(start), c.end.saturating_sub(start));
            let piece = text.get(a..b).unwrap_or("").to_string();
            let ranges = (c.g0..c.g1).map(|_| 0..piece.len()).collect();
            (c.start, c.end) = (start, end);
            self.shown.push((k, piece, ranges));
            if k + 1 < n {
                pieces.push((k, b));
            }
        }
        pieces
    }

    /// One cluster for a whole object with its display text (fields, note references).
    pub(super) fn shape_atomic(&mut self, text: &str, start: usize, end: usize, rc: &Arc<ResolvedChar>) {
        // Right-to-left text in the result reads like ordinary text (UAX #9, #1670): the result is
        // an isolate whose direction is its first strong letter's (else the text's around the
        // field), and each level run is shaped (mirrored, joined) and placed in that direction.
        let around = self.levels.get(start).is_some_and(|l| l % 2 == 1);
        let rtl_base = text.chars().find_map(strong_rtl).unwrap_or(around);
        let lv = bidi_levels(text, rtl_base);
        let before = self.clusters.len();
        self.shape_with(text, start, rc, None, if lv.is_empty() { Dir::Guess } else { Dir::Own(&lv) });
        let added: Vec<Cluster> = self.clusters.drain(before..).collect();
        // Shaping picks a face per character (an East Asian font, a fallback): the merged cluster
        // keeps which glyphs are in which face (#2491).
        let runs = face_runs(&added.iter().cloned().map(|c| (usize::MAX, c)).collect::<Vec<_>>(), &[]);
        let Some(first) = added.first() else {
            let si = self.style(rc, None, false);
            let g = self.glyphs.len() as u32;
            self.clusters.push(Cluster {
                start,
                end,
                adv: 0.0,
                kind: ClKind::Marker,
                style: si,
                g0: g,
                g1: g,
                break_after: false,
                obj_h: 0.0,
                obj_d: 0.0,
                dot: false,
                num: NumPart::None,
                warichu: false,
                kern: 0.0,
            });
            return;
        };
        let order = if lv.is_empty() {
            (0..added.len()).collect()
        } else {
            let cl_lv: Vec<u8> = added.iter().map(|c| lv.get(c.start.saturating_sub(start)).copied().unwrap_or(u8::from(rtl_base))).collect();
            visual_order(&cl_lv)
        };
        // Merge into one cluster: rebase glyph dx onto the first cluster drawn, and keep each
        // glyph's text (a ligature's glyph takes the letters of the clusters after it that have none).
        let mut x = 0.0;
        for c in order.iter().filter_map(|&i| added.get(i)) {
            for g in self.glyphs.get_mut(c.g0 as usize..c.g1 as usize).into_iter().flatten() {
                g.dx += x;
            }
            x += c.adv;
        }
        let mut ranges: Vec<std::ops::Range<usize>> = Vec::new();
        for c in &added {
            let (a, b) = (c.start.saturating_sub(start), c.end.saturating_sub(start));
            if c.g1 <= c.g0 {
                let from = ranges.last().map(|r| r.start);
                for r in ranges.iter_mut().rev().take_while(|r| Some(r.start) == from) {
                    r.end = b;
                }
            }
            ranges.extend((c.g0..c.g1).map(|_| a..b));
        }
        let g0 = first.g0;
        // The cluster is drawn in one face: that of its first text. A space taken from another
        // face (the font's metric twin, for a space the font lacks) keeps its width and draws
        // nothing, so its glyph becomes the cluster's face's own space: the twin's glyph number
        // would name some other glyph there, or none.
        let space = |c: &Cluster| {
            text.get(c.start.saturating_sub(start)..c.end.saturating_sub(start)).is_some_and(|t| !t.is_empty() && t.chars().all(char::is_whitespace))
        };
        let style = added.iter().find(|c| !space(c)).unwrap_or(first).style;
        if let Some(face) = self.styles.get(style as usize).map(|s| s.face).filter(|f| f.covers(' ')) {
            let blank = face.glyph_for(' ');
            for c in added.iter().filter(|c| space(c)) {
                if self.styles.get(c.style as usize).is_some_and(|s| s.face != face) {
                    self.glyphs.get_mut(c.g0 as usize..c.g1 as usize).into_iter().flatten().for_each(|g| g.gid = blank);
                }
            }
        }
        let g1 = added.last().map(|c| c.g1).unwrap_or(g0);
        self.shown.push((self.clusters.len(), text.to_string(), ranges));
        if !runs.is_empty() {
            self.faces.push((self.clusters.len(), runs));
        }
        self.clusters.push(Cluster {
            start,
            end,
            adv: x,
            kind: ClKind::Text,
            style,
            g0,
            g1,
            break_after: false,
            obj_h: 0.0,
            obj_d: 0.0,
            dot: false,
            num: NumPart::None,
            warichu: false,
            kern: 0.0,
        });
    }

    /// 割注 (`w:eastAsianLayout/@w:combine`, two lines in one), as Word sets it: the run's text at
    /// half size, broken at the first line-break opportunity (`opps`, byte offsets in `text`) that
    /// leaves the upper sub-line at least half the text's width, so the upper line takes the extra
    /// character of an odd count. With no such opportunity (one Latin word) the half-size text
    /// stays one line on the main baseline. Both sub-lines start at the same x and the run takes
    /// the wider one's width. Brackets (`combineBrackets`) are drawn at the run's full size on the
    /// main baseline, one before and one after both sub-lines; they are not text, so they are kept
    /// in `rubies` with their own style. The notation is one atomic cluster: the line cannot break
    /// inside it, and the caret stops before and after it (not between its characters).
    pub(super) fn shape_warichu(
        &mut self,
        text: &str,
        start: usize,
        rc: &Arc<ResolvedChar>,
        (brackets, opps): (CombineBrackets, &[usize]),
        rubies: &mut Vec<RubyLayout>,
    ) -> bool {
        if text.is_empty() {
            return false;
        }
        let (open, close) = match brackets {
            CombineBrackets::None => (None, None),
            CombineBrackets::Round => (Some('('), Some(')')),
            CombineBrackets::Square => (Some('['), Some(']')),
            CombineBrackets::Angle => (Some('<'), Some('>')),
            CombineBrackets::Curly => (Some('{'), Some('}')),
        };
        let (g0, c0, s0, f0) = (self.glyphs.len(), self.clusters.len(), self.shown.len(), self.faces.len());
        // The brackets, at the run's own size: their glyphs (each with its style) and width.
        let bracket = |b: &mut Self, c: Option<char>| -> (Vec<(u32, Glyph)>, f32) {
            let Some(c) = c else { return (Vec::new(), 0.0) };
            b.shape(&c.to_string(), start, rc, None);
            let mut glyphs = Vec::new();
            let mut x = 0.0;
            for cl in b.clusters.get(c0..).into_iter().flatten() {
                for g in b.glyphs.get(cl.g0 as usize..cl.g1 as usize).into_iter().flatten() {
                    glyphs.push((cl.style, Glyph { dx: g.dx + x, ..*g }));
                }
                x += cl.adv;
            }
            b.clusters.truncate(c0);
            b.glyphs.truncate(g0);
            b.shown.truncate(s0);
            b.faces.truncate(f0);
            (glyphs, x)
        };
        let (open_glyphs, open_w) = bracket(self, open);
        let (close_glyphs, close_w) = bracket(self, close);
        // The notation is drawn as one cluster, which has one face: shape it all in a single face
        // that covers it, so no glyph is drawn with another font's glyph id. If no face covers it,
        // the characters fall into different fallback faces and the run is kept as ordinary text
        // (each character in its own face) rather than drawn with the first one's face.
        let primary = wordcraft_fonts::word::resolve(lookup_family(self.env.doc, self.env.font_substitutes, &rc.font), rc.bold, rc.italic).face;
        let chars: Vec<char> = text.chars().filter(|c| !c.is_whitespace() && !c.is_control()).collect();
        self.force_face = (!chars.iter().all(|c| primary.covers(*c)))
            .then(|| wordcraft_fonts::FontDb::global().fallback_for_run(&chars, primary.id(), rc.bold, rc.italic).map(|f| FaceRef::of(&f)))
            .flatten();
        let mut half_rc: ResolvedChar = (**rc).clone();
        half_rc.size = (rc.size * 0.5).max(0.1);
        // Complex-script text (Arabic, Persian, Hebrew…) is shaped through `ResolvedChar::complex`,
        // which reads `size_cs`; halve it too so those glyphs sit on the half-size sub-lines.
        half_rc.size_cs = (rc.size_cs * 0.5).max(0.1);
        let half = Arc::new(half_rc);
        // The line keeps the run's full-size height: Word does not grow the line for 割注.
        let full_si = self.style(rc, None, false);
        let (full_asc, full_desc) = self.styles.get(full_si as usize).map_or((rc.size, rc.size * 0.25), StyleRun::line_extent);
        self.shape(text, start, &half, None);
        self.force_face = None;
        let undo = |b: &mut Self| {
            b.glyphs.truncate(g0);
            b.clusters.truncate(c0);
            b.shown.truncate(s0);
            b.faces.truncate(f0);
            false
        };
        // The combined cluster draws all its glyphs with the first cluster's style: one face and
        // one size. Shaping per character can still split the text across faces (a symbol or a
        // substituted numeral the run's face lacks, say) or sizes (complex-script text is shaped
        // at `size_cs`, the rest at `size`). Then the run goes back to the ordinary path, where
        // each character keeps its own face and size.
        let draw_of = |b: &Self, k: usize| {
            let st = b.clusters.get(k).and_then(|c| b.styles.get(c.style as usize))?;
            Some((st.face.id(), st.size.to_bits(), st.rc.size.to_bits(), st.rc.size_cs.to_bits()))
        };
        let parts: Vec<(usize, usize, f32, bool, usize, usize)> = self
            .clusters
            .get(c0..)
            .into_iter()
            .flatten()
            .map(|c| (c.start, c.end, c.adv, c.kind == ClKind::Space, c.g0 as usize, c.g1 as usize))
            .collect();
        let first_style = draw_of(self, c0);
        if parts.is_empty() || (c0..self.clusters.len()).any(|k| draw_of(self, k) != first_style) {
            return undo(self);
        }
        // A sub-line's width: its trailing spaces take no room.
        let width = |ps: &[(usize, usize, f32, bool, usize, usize)]| -> f32 {
            let n = ps.iter().rposition(|p| !p.3).map_or(0, |i| i + 1);
            ps.get(..n).into_iter().flatten().map(|p| p.2).sum()
        };
        let total = width(&parts);
        let mut opps: Vec<usize> = opps.iter().copied().filter(|&o| o > 0 && o < text.len()).collect();
        opps.sort_unstable();
        let split = opps.iter().find_map(|&o| {
            let n = parts.iter().take_while(|p| p.1 <= start + o).count();
            (n > 0 && n < parts.len() && parts.get(..n).is_some_and(|up| width(up) >= total / 2.0 - 0.01)).then_some(n)
        });
        let (upper, lower) = parts.split_at(split.unwrap_or(parts.len()));
        // The sub-lines' baselines from the main one (up positive), measured in Word with 12 pt MS
        // Mincho: the upper 6.12 pt above, the lower 1.80 pt below.
        let (up, down) = if lower.is_empty() { (0.0, 0.0) } else { (rc.size * 0.51, -rc.size * 0.15) };
        let mut ranges: Vec<std::ops::Range<usize>> = vec![0..0; self.glyphs.len().saturating_sub(g0)];
        for (line, dy) in [(upper, up), (lower, down)] {
            let mut px = open_w;
            for &(cstart, cend, cadv, _, cg0, cg1) in line {
                let s = cstart.saturating_sub(start).min(text.len());
                let rel = s..cend.saturating_sub(start).min(text.len()).max(s);
                if cg1 <= cg0 {
                    // A letter of a ligature with no glyph: its bytes belong to the glyph before it.
                    if let Some(last) = ranges.iter_mut().rev().find(|r| r.start != r.end) {
                        last.end = last.end.max(rel.end);
                    }
                }
                for gi in cg0..cg1 {
                    if let Some(r) = ranges.get_mut(gi.saturating_sub(g0)) {
                        *r = rel.clone();
                    }
                    if let Some(glyph) = self.glyphs.get_mut(gi) {
                        glyph.dx += px;
                        glyph.dy += dy;
                    }
                }
                px += cadv;
            }
        }
        let inner = width(upper).max(width(lower));
        let Some(style) = self.clusters.get(c0).map(|c| c.style) else { return undo(self) };
        self.clusters.truncate(c0);
        self.shown.truncate(s0);
        self.faces.truncate(f0);
        let g1 = self.glyphs.len() as u32;
        self.shown.push((c0, text.to_string(), ranges));
        if !open_glyphs.is_empty() || !close_glyphs.is_empty() {
            let marks: String = [open, close].into_iter().flatten().collect();
            let open_len = open.map_or(0, char::len_utf8);
            let mut ranges = vec![0..open_len; open_glyphs.len()];
            ranges.extend(std::iter::repeat_n(open_len..marks.len(), close_glyphs.len()));
            let at = open_w + inner;
            let glyphs = open_glyphs.into_iter().chain(close_glyphs.into_iter().map(|(s, g)| (s, Glyph { dx: g.dx + at, ..g }))).collect();
            rubies.push(RubyLayout { cluster: c0, glyphs, text: marks, ranges, raise: 0.0 });
        }
        self.clusters.push(Cluster {
            start,
            end: start + text.len(),
            adv: open_w + inner + close_w,
            kind: ClKind::Text,
            style,
            g0: g0 as u32,
            g1,
            break_after: false,
            obj_h: full_asc,
            obj_d: full_desc,
            dot: false,
            num: NumPart::None,
            warichu: true,
            kern: 0.0,
        });
        true
    }

    /// Shape `texts` on top of one another as one cluster for `start..end`: each aligned within
    /// the cluster (at least `width` wide) and raised `dy`. Returns the cluster's index.
    fn shape_overstruck(
        &mut self,
        texts: &[&str],
        (start, end): (usize, usize),
        rc: &Arc<ResolvedChar>,
        align: wordcraft_doc::eq::OAlign,
        (width, dy): (f32, f32),
    ) -> Option<usize> {
        use wordcraft_doc::eq::OAlign;
        let (c0, s0, f0) = (self.clusters.len(), self.shown.len(), self.faces.len());
        for t in texts {
            self.shape_atomic(t, start, end, rc);
        }
        let added: Vec<Cluster> = self.clusters.drain(c0..).collect();
        let shown: Vec<(usize, String, Vec<std::ops::Range<usize>>)> = self.shown.drain(s0..).collect();
        let faces: Vec<(usize, Vec<FaceRun>)> = self.faces.drain(f0..).collect();
        let runs = face_runs(
            &added.iter().cloned().enumerate().map(|(i, c)| (c0 + i, c)).filter(|(_, c)| c.kind == ClKind::Text).collect::<Vec<_>>(),
            &faces,
        );
        let adv = added.iter().filter(|c| c.kind == ClKind::Text).map(|c| c.adv).fold(width.max(0.0), f32::max);
        let (mut text, mut ranges) = (String::new(), Vec::new());
        let (mut g0, mut g1) = (u32::MAX, 0u32);
        for (ci, t, r) in &shown {
            let Some(c) = added.get(ci.saturating_sub(c0)) else { continue };
            let dx = match align {
                OAlign::Left => 0.0,
                OAlign::Center => (adv - c.adv) / 2.0,
                OAlign::Right => adv - c.adv,
            };
            for g in self.glyphs.get_mut(c.g0 as usize..c.g1 as usize).into_iter().flatten() {
                g.dx += dx;
                g.dy += dy;
            }
            let off = text.len();
            ranges.extend(r.iter().map(|x| x.start + off..x.end + off));
            text.push_str(t);
            g0 = g0.min(c.g0);
            g1 = g1.max(c.g1);
        }
        let g = self.glyphs.len() as u32;
        let (g0, g1) = if g0 <= g1 { (g0, g1) } else { (g, g) };
        let style = match added.iter().find(|c| c.kind == ClKind::Text) {
            Some(c) => c.style,
            None => self.style(rc, None, false),
        };
        let k = self.clusters.len();
        if !text.is_empty() {
            self.shown.push((k, text, ranges));
        }
        if !runs.is_empty() {
            self.faces.push((k, runs));
        }
        self.clusters.push(Cluster {
            start,
            end,
            adv,
            kind: ClKind::Text,
            style,
            g0,
            g1,
            break_after: false,
            obj_h: 0.0,
            obj_d: 0.0,
            dot: false,
            num: NumPart::None,
            warichu: false,
            kern: 0.0,
        });
        Some(k)
    }
}

/// A face that measures like `face` and has the space `c`, which `face` lacks
/// ([`wordcraft_fonts::word::twin_with`]).
fn space_twin(face: &wordcraft_fonts::FontFace, c: char, bold: bool, italic: bool) -> Option<FaceRef> {
    #[cfg(test)]
    if let Some(groups) = TEST_TWINS.with(std::cell::Cell::get) {
        return wordcraft_fonts::word::twin_among(groups, wordcraft_fonts::FontDb::global(), face, c, bold, italic);
    }
    wordcraft_fonts::word::twin_with(face, c, bold, italic)
}

#[cfg(test)]
thread_local! {
    /// Fonts that stand in for metric twins in a test (no bundled font is another's twin).
    pub(crate) static TEST_TWINS: std::cell::Cell<Option<&'static [&'static [&'static str]]>> = const { std::cell::Cell::new(None) };
}

/// Lay out an `EQ \o` field (ECMA-376 Part 1 §17.16.5.20): its arguments drawn on top of one
/// another, as one cluster. An enclosure symbol among them (○ □ △ ◇, see
/// [`wordcraft_doc::eq::EncloseShape`]) is drawn as a shape around the text rather than as a
/// glyph, so it never depends on the font: "shrink text" scales the text to fit inside a shape
/// one em high, "enlarge symbol" grows the shape around text at its own size.
pub(super) fn overstrike(
    b: &mut Builder,
    o: &wordcraft_doc::eq::Overstrike,
    instr: &str,
    start: usize,
    end: usize,
    rc: &Arc<ResolvedChar>,
    enclosures: &mut Vec<(usize, Enclosed)>,
) {
    use wordcraft_doc::eq::{EncloseShape, EncloseStyle, Enclosure};
    use wordcraft_doc::para::ShapeKind;
    let shapes: Vec<EncloseShape> = o.args.iter().filter_map(|a| EncloseShape::from_symbol(a)).collect();
    let texts: Vec<&str> = o.args.iter().filter(|a| !a.is_empty() && EncloseShape::from_symbol(a).is_none()).map(String::as_str).collect();
    let Some(shape) = shapes.first().copied() else {
        b.shape_overstruck(&texts, (start, end), rc, o.align, (0.0, 0.0));
        return;
    };
    let style = Enclosure::parse(instr).map(|e| e.style).unwrap_or_default();
    let s = rc.size.clamp(1.0, 1638.0);
    // The widest text at the run's own size.
    let (c0, g0, s0, f0) = (b.clusters.len(), b.glyphs.len(), b.shown.len(), b.faces.len());
    for t in &texts {
        b.shape_atomic(t, start, end, rc);
    }
    let w0 = b.clusters.get(c0..).map(|cs| cs.iter().map(|c| c.adv).fold(0.0f32, f32::max)).unwrap_or(0.0).max(0.0);
    b.clusters.truncate(c0);
    b.glyphs.truncate(g0);
    b.shown.truncate(s0);
    b.faces.truncate(f0);
    // The shape's box (`bw` × `bh`, centred `cy` above the baseline) and the text's size.
    let cy = s * 0.34;
    let (bw, bh, size) = match style {
        EncloseStyle::Shrink => {
            // Room for the text inside each shape: (height, width) as fractions of the box.
            let (fh, fw) = match shape {
                EncloseShape::Circle => (0.62, 0.7),
                EncloseShape::Square => (0.68, 0.78),
                EncloseShape::Triangle => (0.45, 0.5),
                EncloseShape::Diamond => (0.5, 0.55),
            };
            let bh = s * 1.05;
            let mut t = s * fh;
            if w0 > 0.0 && w0 * t / s > bh * fw {
                t = bh * fw * s / w0;
            }
            (bh, bh, t.max(s * 0.2))
        }
        EncloseStyle::Enlarge => {
            let (kh, kw) = match shape {
                EncloseShape::Circle => (1.4, 1.4),
                EncloseShape::Square => (1.3, 1.3),
                EncloseShape::Triangle => (1.75, 2.0),
                EncloseShape::Diamond => (1.7, 1.8),
            };
            let bh = s * kh;
            (bh.max(w0 * kw), bh, s)
        }
    };
    // A triangle's middle is low; the text sits there.
    let ty = if shape == EncloseShape::Triangle { cy - bh * 0.13 } else { cy };
    let trc = if (size - rc.size).abs() > 0.01 {
        let mut r = (**rc).clone();
        r.size = size;
        Arc::new(r)
    } else {
        rc.clone()
    };
    let pad = s * 0.05;
    let Some(k) = b.shape_overstruck(&texts, (start, end), &trc, o.align, (bw + 2.0 * pad, ty - size * 0.34)) else { return };
    let adv = b.clusters.get(k).map(|c| c.adv).unwrap_or(bw);
    let kind = match shape {
        EncloseShape::Circle => ShapeKind::Ellipse,
        EncloseShape::Square => ShapeKind::Rectangle,
        EncloseShape::Triangle => ShapeKind::Triangle,
        EncloseShape::Diamond => ShapeKind::Diamond,
    };
    let stroke = (s * 0.06).clamp(0.4, 4.0);
    enclosures.push((k, Enclosed { kind, x: (adv - bw) / 2.0, top: cy + bh / 2.0, w: bw, h: bh, stroke }));
}

impl Builder<'_> {
    /// One cluster for ruby `base` text (an [`InlineObject::Ruby`] at `start..end`), as wide as the
    /// wider of the base and the ruby, with the ruby text laid out over it by `align`. The line
    /// grows to fit the ruby through the cluster's `obj_h`.
    pub(super) fn ruby(
        &mut self,
        base: &str,
        ruby: &str,
        align: RubyAlign,
        raise: f32,
        (start, end): (usize, usize),
        (rc, ruby_rc): (&Arc<ResolvedChar>, &Arc<ResolvedChar>),
    ) -> Option<RubyLayout> {
        self.shape_atomic(base, start, end, rc);
        let ci = self.clusters.len().checked_sub(1)?;
        let (bc, bg) = (self.clusters.len(), self.glyphs.len());
        self.shape_with(ruby, 0, ruby_rc, None, Dir::Guess);
        let cl: Vec<Cluster> = self.clusters.drain(bc..).collect();
        let ruby_w: f32 = cl.iter().map(|c| c.adv).sum();
        let base_w = self.clusters.get(ci).map_or(0.0, |c| c.adv);
        let w = base_w.max(ruby_w);
        let n = cl.len().max(1) as f32;
        // Where the narrower text starts, and the extra gap between its letters (ruby only).
        let lead = |room: f32| match align {
            RubyAlign::Left => 0.0,
            RubyAlign::Right | RubyAlign::RightVertical => room,
            _ => room / 2.0,
        };
        let (x0, gap) = match align {
            RubyAlign::DistributeLetter if cl.len() > 1 => (0.0, (w - ruby_w) / (n - 1.0)),
            RubyAlign::DistributeSpace => ((w - ruby_w) / n / 2.0, (w - ruby_w) / n),
            _ => (lead(w - ruby_w), 0.0),
        };
        let mut glyphs = Vec::new();
        let mut ranges = Vec::new();
        let mut x = x0;
        for c in &cl {
            for g in self.glyphs.get(c.g0 as usize..c.g1 as usize).into_iter().flatten() {
                glyphs.push((c.style, Glyph { dx: g.dx + x, ..*g }));
                ranges.push(c.start..c.end);
            }
            x += c.adv + gap;
        }
        self.glyphs.truncate(bg);
        // The base text centres (or aligns) under a wider ruby.
        let shift = lead(w - base_w);
        let ascent = cl.iter().filter_map(|c| self.styles.get(c.style as usize)).map(|s| s.ascent).fold(0.0f32, f32::max);
        let c = self.clusters.get_mut(ci)?;
        for g in self.glyphs.get_mut(c.g0 as usize..c.g1 as usize).into_iter().flatten() {
            g.dx += shift;
        }
        c.adv = w;
        c.obj_h = raise + ascent;
        Some(RubyLayout { cluster: ci, glyphs, text: ruby.to_string(), ranges, raise })
    }
}

/// Whether text with this formatting is left out of the layout: hidden text unless it is shown, and
/// tracked deletions in the final text. It takes no room, draws nothing and is no place to break.
pub(crate) fn left_out(doc: &Document, rc: &ResolvedChar, show_hidden: bool, hide_deleted: crate::HideDeleted) -> bool {
    (rc.hidden && !show_hidden) || hide_deleted.leaves_out(doc, rc.ins, rc.del)
}

/// Times New Roman or one of its metric twins.
fn is_times_twin(family: &str) -> bool {
    ["Times New Roman", "Liberation Serif", "Tinos"].iter().any(|f| family.eq_ignore_ascii_case(f))
}

/// `font` names Courier New (its first non-empty family).
fn is_courier_new(font: &str) -> bool {
    font.split(';').map(str::trim).find(|f| !f.is_empty()).is_some_and(|f| f.eq_ignore_ascii_case("courier new"))
}

/// (ascent, descent) in points of a line `size` + 2 pt tall: `face`'s own descent (without line gap)
/// at `size`, the rest above the baseline.
fn size_plus_2pt_line(face: &wordcraft_fonts::FontFace, size: f64) -> (f64, f64) {
    let (_, d) = wordcraft_fonts::word::line_metrics_no_leading(face);
    let descent = d * size / face.upem.max(1.0);
    let descent = if descent.is_finite() { descent.max(0.0) } else { 0.0 };
    let total = size + 2.0;
    ((total - descent).max(0.0), descent)
}

/// (ascent, descent) in em of a line one em tall, split in `face`'s own ascent:descent ratio.
fn one_em_line(face: &wordcraft_fonts::FontFace) -> (f64, f64) {
    let (a, d) = wordcraft_fonts::word::line_metrics(face);
    let total = a + d;
    if total.is_finite() && total > 0.0 { (a / total, d / total) } else { (0.8, 0.2) }
}

/// The one character of `s`, if it has exactly one.
fn single_char(s: &str) -> Option<char> {
    let mut chars = s.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => Some(c),
        _ => None,
    }
}

/// The standard ligatures turned off for text laid out with a missing font's widths (`keep`
/// false): such a font takes one width per character, and Word forms no standard ligatures unless
/// the run asks for them (`w14:ligatures`), so each letter keeps its own glyph and width and a PDF
/// reader sees no overlap inside "fi". Khmer builds its syllables with them and keeps them.
fn table_width_ligatures(keep: bool, text: &str) -> Option<wordcraft_fonts::Feature> {
    (!keep && !text.chars().any(is_khmer)).then(|| wordcraft_fonts::feature_value(b"liga", 0))
}

/// Word's width (points) of the cluster at bytes `gs..ge` of a segment whose characters (byte
/// offset, advance in em) are `chars` ([`wordcraft_fonts::word_widths_arabic`]); `em` is the drawn
/// size in points. `None` when the cluster has a character without a width.
fn arabic_advance(chars: &[(usize, Option<f64>)], gs: usize, ge: usize, em: f32) -> Option<f32> {
    let from = chars.partition_point(|&(i, _)| i < gs);
    let to = chars.partition_point(|&(i, _)| i < ge);
    let inside = chars.get(from..to).filter(|c| !c.is_empty())?;
    let total: f64 = inside.iter().map(|&(_, w)| w).sum::<Option<f64>>()?;
    let w = total as f32 * em;
    w.is_finite().then_some(w)
}

/// Whether Word has character widths for the missing font `family` in a style
/// ([`crate::display::missing_font_width`]).
fn has_missing_widths(family: &str, bold: bool, italic: bool) -> bool {
    ('!'..='~').any(|c| crate::display::missing_font_width(family, bold, italic, c).is_some())
}

/// [`pair_with_next`] for the glyph of a single-glyph text cluster (None without one), with the
/// face's unscaled metrics built on first use and kept for the rest of the shaped segment.
fn single_glyph_kern<'f>(
    g: Option<&wordcraft_fonts::ShapedGlyph>,
    unscaled: &mut Option<wordcraft_fonts::UnscaledMetrics<'f>>,
    face: &'f wordcraft_fonts::FontFace,
) -> Option<f32> {
    g.map(|g| pair_with_next(g, unscaled.get_or_insert_with(|| face.unscaled_metrics()).advance(g.gid)))
}

/// What kerning added to a glyph's advance (in font units) for its pair with the next glyph. An
/// old-style `kern` table's pair is split between its two glyphs, the second's half in its advance
/// and its offset alike: that half is the pair with the glyph before, which stays on the line.
fn pair_with_next(g: &wordcraft_fonts::ShapedGlyph, plain_advance: f64) -> f32 {
    let added = g.x_advance as f32 - plain_advance as f32;
    let before = if added != 0.0 { g.x_offset as f32 } else { 0.0 };
    added - before
}

#[cfg(test)]
mod tests {
    use crate::{Document, LayoutCache, LayoutOptions, Placed, layout};

    /// How many clusters of "current revision" in `font` at `size` have a width that isn't finite.
    fn non_finite_widths(font: &str, size: f32) -> usize {
        let chr = wordcraft_doc::CharProps { font: Some(font.into()), size: Some(size), ..Default::default() };
        let mut d = Document::new();
        d.body = vec![wordcraft_doc::para_block(wordcraft_doc::Paragraph::with_text("current revision", chr))];
        let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
        l.pages
            .iter()
            .flat_map(|p| &p.items)
            .filter_map(
                |it| if let Placed::Lines { para, .. } = it { Some(para.clusters.iter().filter(|c| !c.adv.is_finite()).count()) } else { None },
            )
            .sum()
    }

    #[test]
    fn hostile_univers_sizes_add_no_bad_widths() {
        crate::test_fonts();
        // A file naming a missing Univers at a 0, NaN or huge size: Word's advances are scaled by
        // the size, and must bring no NaN or infinity a font without such a table doesn't have.
        for size in [0.0, f32::NAN, f32::INFINITY, -12.0, f32::MAX, 12.0] {
            assert!(non_finite_widths("Univers", size) <= non_finite_widths("Arial", size), "size {size}");
        }
        assert_eq!(non_finite_widths("Univers", 12.0), 0);
    }
}

#[cfg(test)]
#[path = "../tests/missing_font_simsun.rs"]
mod missing_font_simsun;

#[cfg(test)]
#[path = "../tests/missing_font_japanese_shruti.rs"]
mod missing_font_japanese_shruti;
