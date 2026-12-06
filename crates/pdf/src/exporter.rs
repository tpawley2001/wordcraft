use super::export::Fit;
use super::glyphs::{baseline, cluster_ends, glyph_id, glyph_outlines, left_to_right, split_clusters_with_actual, visual_order};
use super::options::{PdfA, PdfError, PdfOptions};
use super::paint::{
    append_path, fill, grown, inner_shadow, norm, ok, paint_fill, pdf_line_cap, rect_path, shape_bevel, shape_effects, shape_path, shape_reflection,
    solid_shape,
};
use super::picture::{Vector, build_vector, load_image_interpolated, paint_of, vector_picture};
use super::tags::{
    ListPlace, PendingItem, Role, Slot, TableSlot, TagEntry, figure_alt, graphic_alt, holds_picture, holds_text, list_group, list_numbering, slot_in,
};
use super::{
    Annotation, Arc, Artifact, ArtifactType, ClKind, ContentTag, DocLayout, DocPath, Document, Draw, FaceRef, Fill, FillRule, Font, HashMap, HashSet,
    Identifier, Image, InlineObject, ItemDisplay, KrillaGlyph, LineCap, LineEnd, LineJoin, LineStyle, LinkAnnotation, ListNumbering, MissingWidths,
    Node, NonZeroU16, NonZeroU32, Outline, OutlineNode, Page, PathBuilder, Placed, Point, Rect, Rgb, ShapeKind, Size, SpanTag, StoryRef, Stroke,
    StrokeDash, Surface, TableHeaderScope, Tag, TagGroup, TagKind, TagTree, Target, Transform, ValidationError, WriteError, XyzDestination, krilla,
    rgb, with_advances, write,
};
use wordcraft_doc::picfx::PicFx;

mod draw;
mod nav;
mod text;

/// A link's clickable area on the current page: (left, top, right, bottom), its target, and the
/// `Link` structure element its text is in, if tagged.
pub(crate) struct LinkArea {
    pub(crate) rect: (f32, f32, f32, f32),
    pub(crate) target: String,
    pub(crate) owner: Option<(usize, usize)>,
    /// Where it is read ([`TagEntry::read`]): a link with no `Link` element of its own (one in a
    /// header or footer) gets one there.
    pub(crate) read: (usize, usize),
}

pub(crate) struct Exporter<'a> {
    pub(crate) doc: &'a Document,
    pub(crate) lay: &'a DocLayout,
    pub(crate) opts: &'a PdfOptions,
    /// [`PdfOptions::forms_data_only`] for the sheets being drawn: on only for the main
    /// document's pages, so an appendix (the properties page) prints in full.
    pub(crate) forms_data_only: bool,
    /// [`PdfOptions::background`] and [`PdfOptions::drawings`] for the sheets being drawn, as
    /// `forms_data_only`: an appendix prints in full.
    pub(crate) background: bool,
    pub(crate) drawings: bool,
    /// Layout page index to the first output sheet side and its placement transform.
    pub(crate) out_index: HashMap<usize, (usize, Fit)>,
    /// Embedded fonts by face id and, for a face standing in for a missing font with Word's
    /// widths, that font (`None`: krilla can't read it). See [`Exporter::missing_advances`].
    pub(crate) fonts: HashMap<(u32, Option<MissingWidths>), (FaceRef, Option<Font>)>,
    /// Word's advances (font units by glyph id) a stand-in face's glyphs take for a missing font,
    /// empty when the face keeps its own (see [`Exporter::missing_advances`]).
    pub(crate) missing_advances: HashMap<(u32, MissingWidths), Arc<HashMap<u16, u16>>>,
    pub(crate) font_error: Option<PdfError>,
    /// Faces whose glyphs are drawn as outlines because krilla can't subset them.
    pub(crate) outlined: &'a HashSet<u32>,
    pub(crate) cmaps: HashMap<u32, Arc<HashMap<u32, char>>>,
    /// Embedded pictures by media key and the brightness and contrast baked into them, so one
    /// picture with the same corrections is embedded once however often it's drawn.
    pub(crate) images: HashMap<(String, i32, i32), Option<Image>>,
    /// Parsed metafiles by media key (`None`: not readable).
    pub(crate) vectors: HashMap<String, Option<Arc<Vector>>>,
    pub(crate) tags: Vec<TagEntry>,
    pub(crate) tag_index: HashMap<(StoryRef, DocPath), usize>,
    /// The structure entry of the paragraph whose lines are being drawn: a picture inline in a
    /// list item is tagged inside the item, not after it.
    pub(crate) inline_owner: Option<usize>,
    /// The paragraph the content being drawn belongs to (an inline picture's, or a floating
    /// picture's anchor), for the figures it makes: one in a table cell stays in that cell.
    pub(crate) anchor: Option<(StoryRef, Vec<u32>)>,
    /// Cell lines already drawn (story, paragraph, first line): drawn again, they are a header
    /// row repeated at the top of a later page.
    pub(crate) drawn_lines: HashSet<(StoryRef, DocPath, usize)>,
    /// Where the item being drawn is read ([`TagEntry::read`]).
    pub(crate) read: (usize, usize),
    /// Link areas on the current page.
    pub(crate) links: Vec<LinkArea>,
    /// The `Link` structure element the link text being drawn goes in: (entry, child index).
    pub(crate) link_owner: Option<(usize, usize)>,
    /// The `Link` element last opened, with its target: the next run of the same link in the
    /// same paragraph continues it (a link across formatting changes or lines is one link).
    pub(crate) open_link: Option<(usize, usize, String)>,
    /// The `Link` element of each link run, in drawing order, by (structure entry, first line):
    /// a header row repeated on a later page draws the same runs again, and the k-th run's
    /// annotation joins the k-th run's `Link` of the first time.
    pub(crate) link_runs: HashMap<(usize, usize), Vec<usize>>,
    /// The turns (turned cell text, rotated groups) around the items being drawn, composed: maps
    /// their own coordinates to the page's, so a link in turned text gets its area on the page.
    pub(crate) turn: [f32; 6],
    /// The last link area pushed, in its own (unturned) coordinates, and the turn it was drawn
    /// in: the next run of the same link on that line extends it before it is turned.
    pub(crate) last_link: Option<([f32; 4], [f32; 6])>,
    /// Bookmark positions by name (the first of a name wins), gathered once: looking each internal
    /// link up by walking the whole document made a long document with a linked table of contents
    /// take seconds to export.
    /// Bookmarks by exact name, and by ASCII-lowercased name for the case-blind fallback; the
    /// first in document order wins either way.
    pub(crate) bookmarks: std::cell::OnceCell<(HashMap<String, wordcraft_doc::Pos>, HashMap<String, wordcraft_doc::Pos>)>,
}

/// No turn: a PDF matrix `[a b c d e f]` mapping (x, y) to (ax + cy + e, bx + dy + f).
pub(crate) const NO_TURN: [f32; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// `inner` followed by `outer`: a point in `inner`'s coordinates mapped through both.
fn then(outer: [f32; 6], inner: [f32; 6]) -> [f32; 6] {
    let [a, b, c, d, e, f] = outer;
    let [ia, ib, ic, id, ie, iff] = inner;
    [a * ia + c * ib, b * ia + d * ib, a * ic + c * id, b * ic + d * id, a * ie + c * iff + e, b * ie + d * iff + f]
}

/// The page rectangle (left, top, right, bottom) around rectangle `r` turned by `m`: its four
/// corners mapped, then their extent (a turned run of text gets a tall, narrow area).
pub(crate) fn turned_rect(m: [f32; 6], [x0, y0, x1, y1]: [f32; 4]) -> [f32; 4] {
    let [a, b, c, d, e, f] = m;
    let mut out = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
    for (x, y) in [(x0, y0), (x1, y0), (x0, y1), (x1, y1)] {
        let (px, py) = (a * x + c * y + e, b * x + d * y + f);
        out = [out[0].min(px), out[1].min(py), out[2].max(px), out[3].max(py)];
    }
    out
}

impl Exporter<'_> {
    /// Enter a turn `m` inside the current one; returns the current one, to restore on leaving.
    pub(crate) fn push_turn(&mut self, m: [f32; 6]) -> [f32; 6] {
        let outer = self.turn;
        self.turn = then(outer, m);
        outer
    }

    /// The face a krilla font was made from, by name.
    fn font_name(&self, font: &Font) -> String {
        match self.fonts.values().find(|(_, f)| f.as_ref() == Some(font)) {
            Some((face, _)) => format!("{} {}", face.family, face.style),
            None => "a font".to_string(),
        }
    }

    /// Why krilla's PDF/A validation failed, readably: each distinct problem once, the first few.
    pub(crate) fn conformance_error<'e>(&self, errors: impl Iterator<Item = &'e ValidationError>) -> PdfError {
        const SHOWN: usize = 5;
        let mut seen = Vec::new();
        let mut total = 0usize;
        for error in errors {
            let line = self.describe(error);
            if !seen.contains(&line) {
                total = total.saturating_add(1);
                if seen.len() < SHOWN {
                    seen.push(line);
                }
            }
        }
        let level = self.opts.pdfa.map_or("PDF/A", PdfA::name);
        let mut msg = format!("the document can't be saved as {level}: {}", seen.join("; "));
        if total > seen.len() {
            msg.push_str(&format!(" (and {} more)", total - seen.len()));
        }
        PdfError::Conformance(msg)
    }

    fn describe(&self, error: &ValidationError) -> String {
        let text = |t: &str| t.chars().take(40).collect::<String>();
        match error {
            ValidationError::ContainsNotDefGlyph(font, _, t) => {
                format!("{} has no glyph for \"{}\"", self.font_name(font), text(t))
            }
            ValidationError::NoCodepointMapping(font, glyph, _) => {
                format!("glyph {} of {} has no Unicode text", glyph.to_u32(), self.font_name(font))
            }
            ValidationError::InvalidCodepointMapping(font, _, c, _) | ValidationError::UnicodePrivateArea(font, _, c, _) => {
                format!("{} maps a glyph to the invalid or private-use character U+{:04X}", self.font_name(font), u32::from(*c))
            }
            ValidationError::RestrictedLicense(font) => format!("the licence of {} does not allow embedding it", self.font_name(font)),
            ValidationError::MissingCMYKProfile => "a CMYK colour needs a CMYK colour profile".to_string(),
            ValidationError::MissingDocumentDate => "the document has no creation date".to_string(),
            ValidationError::ImageInterpolation(_) => "a picture asks for interpolation".to_string(),
            ValidationError::ContainsPostScript(_) => "a gradient needs PostScript".to_string(),
            ValidationError::TooLongString => "a text string is longer than 32,767 bytes".to_string(),
            ValidationError::TooLongName => "a name (a font name, say) is longer than 127 bytes".to_string(),
            ValidationError::TooManyIndirectObjects => "the document has too many objects".to_string(),
            ValidationError::TooHighQNestingLevel => "graphics are nested too deeply".to_string(),
            ValidationError::EmbeddedPDF(_) => "an embedded PDF can't be checked".to_string(),
            ValidationError::EmbeddedFile(..) => "an embedded file is not allowed".to_string(),
            other => format!("{other:?}"),
        }
    }

    /// The embedded font for `face`; with `missing`, a copy of it whose glyphs declare the missing
    /// font's widths the layout spaced them by (see [`Self::missing_advances`]). A face drawn both
    /// as itself and as a stand-in is two PDF fonts.
    fn font(&mut self, face: &FaceRef, missing: Option<&MissingWidths>) -> Option<Font> {
        if self.outlined.contains(&face.id()) {
            return None;
        }
        let advances = missing.and_then(|m| Some((m, self.missing_advances(face, m)?)));
        let key = (face.id(), advances.as_ref().map(|(m, _)| (*m).clone()));
        if let Some((_, font)) = self.fonts.get(&key) {
            return font.clone();
        }
        let variant = advances.as_ref().and_then(|(m, a)| {
            let data = with_advances(face.data(), face.index(), a);
            if data.is_none() {
                // Not an OpenType file we can copy: the face keeps its own widths.
                self.missing_advances.insert((face.id(), (*m).clone()), Arc::default());
            }
            data
        });
        if advances.is_some() && variant.is_none() {
            return self.font(face, None);
        }
        let font = match &variant {
            // The copy is one static face (stand-ins with variations keep their own widths).
            Some(data) => write::font(data, 0, None),
            None => write::font(face.data(), face.index(), face.is_variable().then_some(face.coords.as_slice())),
        };
        let font = match font {
            Ok(font) => Some(font),
            // Keep WordCraft's existing policy: unreadable faces are skipped.
            Err(WriteError::InvalidFont) => None,
            Err(error) => {
                // Allocation, validation or backend failures must fail the export,
                // rather than return a PDF with missing text.
                self.font_error.get_or_insert_with(|| error.into());
                None
            }
        };
        self.fonts.insert(key, (*face, font.clone()));
        font
    }

    /// Word's advances, in `face`'s font units by glyph id, for the characters of the missing font
    /// `missing` that `face` stands in for: the widths layout gave those characters
    /// (`missing_font_advance` in the paragraph builder). A glyph two characters of different
    /// widths share keeps its own advance, as does every glyph of a face with variations (its
    /// metric variations would override the copy's advances). `None` when no glyph changes.
    pub(crate) fn missing_advances(&mut self, face: &FaceRef, missing: &MissingWidths) -> Option<Arc<HashMap<u16, u16>>> {
        if face.is_variable() {
            return None;
        }
        let map = self
            .missing_advances
            .entry((face.id(), missing.clone()))
            .or_insert_with(|| {
                let upem = face.upem.max(1.0);
                let mut map: HashMap<u16, u16> = HashMap::new();
                let mut shared = HashSet::new();
                // The tables cover Windows-1252, whose characters lie in U+0020-U+2122.
                for c in ('\u{20}'..='\u{2122}').filter(|c| !c.is_control()) {
                    let Some(w) = missing.advance(c) else { continue };
                    let Ok(g) = u16::try_from(face.glyph_for(c)) else { continue };
                    let units = (w * upem).round();
                    if g == 0 || !units.is_finite() || !(0.0..=f64::from(u16::MAX)).contains(&units) {
                        continue;
                    }
                    let units = units as u16;
                    if *map.entry(g).or_insert(units) != units {
                        shared.insert(g);
                    }
                }
                map.retain(|g, _| !shared.contains(g));
                Arc::new(map)
            })
            .clone();
        (!map.is_empty()).then_some(map)
    }

    fn cmap(&mut self, face: &FaceRef) -> Arc<HashMap<u32, char>> {
        self.cmaps
            .entry(face.id())
            .or_insert_with(|| {
                let mut m = HashMap::new();
                for (c, g) in face.chars() {
                    m.entry(g).or_insert(c);
                }
                Arc::new(m)
            })
            .clone()
    }

    /// The metafile picture for a media key, parsed once. None when the bytes are not a metafile
    /// (the raster path takes them) or do not parse (the raster path then draws the grey box).
    fn vector(&mut self, key: &str) -> Option<Arc<Vector>> {
        let doc = self.doc;
        let bytes = doc.media.get(key)?;
        if !wordcraft_metafile::is_metafile(bytes) {
            return None;
        }
        if let Some(v) = self.vectors.get(key) {
            return v.clone();
        }
        let v = build_vector(bytes).map(Arc::new);
        if v.is_none() {
            log::warn!("PDF: metafile `{key}` could not be read");
        }
        self.vectors.insert(key.to_string(), v.clone());
        v
    }

    fn image(&mut self, key: &str, fx: PicFx) -> Option<Image> {
        // Corrected pixels are embedded apart from the picture's own (#1711, #1766).
        let fx = fx.clamped();
        let cache_key = (key.to_string(), fx.bright, fx.contrast);
        if let Some(i) = self.images.get(&cache_key) {
            return i.clone();
        }
        // PDF/A forbids asking viewers to interpolate images.
        let interpolate = self.opts.pdfa.is_none();
        let img = self.doc.media.get(key).and_then(|d| load_image_interpolated(d, fx, interpolate));
        if img.is_none() {
            log::warn!("PDF: picture `{key}` could not be decoded");
        }
        self.images.insert(cache_key, img.clone());
        img
    }

    /// Run `f` inside a Span of the paragraph content at structure entry `i`, in language `lang`
    /// when given (ISO 32000-1 §14.9.2: it overrides the document's language there).
    fn para_span(&mut self, s: &mut Surface, i: usize, lang: Option<&str>, f: impl FnOnce(&mut Self, &mut Surface)) {
        let id = s.start_tagged(ContentTag::Span(SpanTag::empty().with_lang(lang)));
        f(self, s);
        s.end_tagged();
        if let Some(e) = self.tags.get_mut(i) {
            e.children.push(Node::Leaf(id));
        }
    }

    /// Run `f` inside a Span of link text in the `Link` element at child `c` of structure entry
    /// `i` (made there if it isn't yet), in language `lang` when given.
    fn link_span(&mut self, s: &mut Surface, i: usize, c: usize, lang: Option<&str>, f: impl FnOnce(&mut Self, &mut Surface)) {
        let id = s.start_tagged(ContentTag::Span(SpanTag::empty().with_lang(lang)));
        f(self, s);
        s.end_tagged();
        if let Some(e) = self.tags.get_mut(i) {
            match e.children.get_mut(c) {
                Some(Node::Group(g)) => g.push(Node::Leaf(id)),
                _ => e.children.push(Node::Group(TagGroup::with_children(Tag::Link, vec![Node::Leaf(id)]))),
            }
        }
    }

    /// The child index of the `Link` element for a run of link text to `target` in structure
    /// entry `i`: the one the previous run opened when nothing came between them in the entry,
    /// otherwise a new one at the end.
    fn link_slot(&mut self, i: usize, target: &str) -> usize {
        let len = self.tags.get(i).map_or(0, |e| e.children.len());
        match &self.open_link {
            Some((e, c, t)) if *e == i && c.checked_add(1) == Some(len) && t == target => *c,
            _ => {
                self.open_link = Some((i, len, target.to_string()));
                len
            }
        }
    }

    /// Link text `d` to `target` in the paragraph at structure entry `idx`, first drawn on the
    /// line at `l0`: in a `Link` element that also gets its annotation (see `link_slot`).
    fn link_text(&mut self, s: &mut Surface, d: &Draw, idx: usize, l0: usize, target: &str) {
        let c = self.link_slot(idx, target);
        self.link_runs.entry((idx, l0)).or_default().push(c);
        let lang = match d {
            Draw::Glyphs { lang: Some(l), .. } if self.doc.styles.default_chr.lang.as_deref() != Some(&**l) => Some(&**l),
            _ => None,
        };
        self.link_owner = Some((idx, c));
        self.link_span(s, idx, c, lang, |me, s| me.draw(s, d));
        self.link_owner = None;
    }

    /// Whether link text to `target` is tagged as a `Link`: only when it gets an annotation,
    /// since a `Link` with nothing to follow would announce a link that isn't there.
    fn tags_link(&self, target: &str) -> bool {
        self.opts.tagged && self.opts.links && self.link_target(target).is_some()
    }

    /// Glyphs `d` as the paragraph content at structure entry `idx`: a Span carrying their
    /// language when it isn't the document's, so a screen reader reads them in it.
    fn para_text(&mut self, s: &mut Surface, d: &Draw, idx: usize) {
        if !self.opts.tagged {
            self.draw(s, d);
            return;
        }
        let lang = match d {
            Draw::Glyphs { lang: Some(l), .. } if self.doc.styles.default_chr.lang.as_deref() != Some(&**l) => Some(&**l),
            _ => None,
        };
        match d {
            // Glyphs tag themselves, so a cluster split for the text layer can carry its own
            // `/ActualText` (see `glyphs`).
            Draw::Glyphs { .. } => self.draw_glyphs_item(s, d, Some((idx, lang))),
            _ => self.para_span(s, idx, lang, |me, s| me.draw(s, d)),
        }
    }

    /// Run `f` inside a marked-content section for `role`.
    fn tagged(&mut self, s: &mut Surface, role: Role, alt: Option<&str>, f: impl FnOnce(&mut Self, &mut Surface)) {
        if !self.opts.tagged {
            f(self, s);
            return;
        }
        match role {
            Role::Artifact(kind) => {
                s.start_tagged(ContentTag::Artifact(Artifact::new(kind, None)));
                f(self, s);
                s.end_tagged();
            }
            Role::Para(i) => self.para_span(s, i, None, f),
            Role::Label(i) => {
                let id = s.start_tagged(ContentTag::Span(SpanTag::empty()));
                f(self, s);
                s.end_tagged();
                if let Some(e) = self.tags.get_mut(i) {
                    // A numbered heading is no list item: its number reads as part of its text.
                    if e.list.is_some() {
                        e.label.push(Node::Leaf(id));
                    } else {
                        e.children.push(Node::Leaf(id));
                    }
                }
            }
            Role::Figure => {
                let id: Identifier = s.start_tagged(ContentTag::Other);
                f(self, s);
                s.end_tagged();
                let alt = alt.map(str::to_string).filter(|a| !a.is_empty()).or_else(|| Some("picture".to_string()));
                let g = TagGroup::with_children(Tag::Figure(alt), vec![Node::Leaf(id)]);
                // Inline in a list item: part of the item's body, so the list goes on after it.
                match self.inline_owner.and_then(|i| self.tags.get_mut(i)).filter(|e| e.list.is_some()) {
                    Some(item) => item.children.push(Node::Group(g)),
                    None => {
                        let (at, read) = (self.anchor.clone(), self.read);
                        self.tags.push(TagEntry { at, read, ..TagEntry::new(Tag::Div.into(), vec![Node::Group(g)]) });
                    }
                }
            }
        }
    }

    /// Turned lines of the paragraph at structure entry `idx`, drawn in their turned frame: a list
    /// item's number or bullet is its label, a picture a Figure (an artifact when decorative), the
    /// rest the paragraph's content, as before.
    fn turned_lines(&mut self, s: &mut Surface, d: &Draw, idx: usize) {
        let Draw::Turned { x, y, turn, items } = d else {
            self.tagged(s, Role::Para(idx), None, |me, s| me.draw(s, d));
            return;
        };
        if !ok(*x) || !ok(*y) {
            return;
        }
        let m = Draw::turn_matrix(*turn, *x, *y);
        let [a, b, c, d, e, f] = m;
        s.push_transform(&Transform::from_row(a, b, c, d, e, f));
        let outer = self.push_turn(m);
        for it in items {
            match it {
                Draw::Glyphs { list_label: true, .. } => self.tagged(s, Role::Label(idx), None, |me, s| me.draw(s, it)),
                Draw::Image { decorative: true, .. } => self.tagged(s, Role::Artifact(ArtifactType::Other), None, |me, s| me.draw(s, it)),
                Draw::Image { alt, .. } => self.tagged(s, Role::Figure, Some(alt), |me, s| me.draw(s, it)),
                Draw::Rotated { items, .. } if items.iter().any(holds_picture) => self.rotated_pictures(s, it),
                Draw::Figure { alt, kind, draws: inner } => self.tagged(s, Role::Figure, Some(figure_alt(alt, *kind)), |me, s| {
                    for d in inner {
                        me.draw(s, d);
                    }
                }),
                _ => self.para_text(s, it, idx),
            }
        }
        self.turn = outer;
        s.pop();
    }

    /// A rotated inline picture or group: turned as a whole, with each picture in it tagged on its
    /// own, so a decorative picture is an artifact while the others stay figures with their alt
    /// text. A described shape's figure keeps its description; anything else is an artifact.
    fn rotated_pictures(&mut self, s: &mut Surface, d: &Draw) {
        match d {
            Draw::Rotated { cx, cy, spin, items } => {
                if !ok(*cx) || !ok(*cy) {
                    return;
                }
                let m = spin.matrix(*cx, *cy);
                let [a, b, c, d, e, f] = m;
                s.push_transform(&Transform::from_row(a, b, c, d, e, f));
                let outer = self.push_turn(m);
                for it in items {
                    self.rotated_pictures(s, it);
                }
                self.turn = outer;
                s.pop();
            }
            // A turned picture cut at its line's top and bottom.
            Draw::Clip { rect, items } => {
                let Some(clip) = rect_path(rect) else { return };
                s.push_clip_path(&clip, &FillRule::NonZero);
                for it in items {
                    self.rotated_pictures(s, it);
                }
                s.pop();
            }
            Draw::Image { decorative: true, .. } => self.tagged(s, Role::Artifact(ArtifactType::Other), None, |me, s| me.draw(s, d)),
            Draw::Image { alt, .. } => self.tagged(s, Role::Figure, Some(alt), |me, s| me.draw(s, d)),
            Draw::Figure { alt, draws, .. } => self.tagged(s, Role::Figure, Some(alt), |me, s| {
                for d in draws {
                    me.draw(s, d);
                }
            }),
            _ => self.tagged(s, Role::Artifact(ArtifactType::Other), None, |me, s| me.draw(s, d)),
        }
    }

    /// One draw of a paragraph's line, tagged for what it is: text as the paragraph's content
    /// (structure entry `idx`), pictures and figures on their own, anything else an artifact.
    fn line_item(&mut self, s: &mut Surface, d: &Draw, idx: usize, l0: usize) {
        match d {
            // A list item's number or bullet: its label, apart from its text.
            Draw::Glyphs { list_label: true, .. } => self.tagged(s, Role::Label(idx), None, |me, s| me.draw(s, d)),
            // Link text: in a `Link` element with its annotation. Without an annotation (a print
            // job, an unsafe target) it stays plain text.
            Draw::Glyphs { link: Some(target), .. } if self.tags_link(target) => self.link_text(s, d, idx, l0, target),
            Draw::Glyphs { .. } => self.para_text(s, d, idx),
            // Turned text (a table cell's text direction): turned as a whole, its label, text
            // and pictures tagged as in straight lines (see `turned_lines`).
            Draw::Turned { .. } => self.turned_lines(s, d, idx),
            // A picture marked decorative: an artifact screen readers skip.
            Draw::Image { decorative: true, .. } => self.tagged(s, Role::Artifact(ArtifactType::Other), None, |me, s| me.draw(s, d)),
            Draw::Image { alt, .. } => self.tagged(s, Role::Figure, Some(alt), |me, s| me.draw(s, d)),
            // A rotated inline picture, or a rotated group holding pictures: turned as a
            // whole, each picture tagged on its own (see `rotated_pictures`).
            Draw::Rotated { items, .. } if items.iter().any(holds_picture) => self.rotated_pictures(s, d),
            // A clip (a turned picture cut at its line, an exact-height cell's lines, a canvas's
            // members): each draw in it tagged as it would be outside it.
            Draw::Clip { rect, items } => {
                let Some(clip) = rect_path(rect) else { return };
                s.push_clip_path(&clip, &FillRule::NonZero);
                for it in items {
                    self.line_item(s, it, idx, l0);
                }
                s.pop();
            }
            // A turned text box's line: still the paragraph's text. A rotated shape
            // without text falls to the artifacts below.
            Draw::Rotated { items, .. } if items.iter().any(holds_text) => self.tagged(s, Role::Para(idx), None, |me, s| me.draw(s, d)),
            // An inline chart, diagram or described shape: its text is part of the figure, not the paragraph.
            Draw::Figure { alt, kind, draws: inner } => self.tagged(s, Role::Figure, Some(figure_alt(alt, *kind)), |me, s| {
                for d in inner {
                    me.draw(s, d);
                }
            }),
            _ => self.tagged(s, Role::Artifact(ArtifactType::Other), None, |me, s| me.draw(s, d)),
        }
    }

    /// Draw `d` of a header row repeated on a later page: the same runs as the first time, so
    /// the `k`-th link run's annotation joins the `Link` of the `k`-th link run in `runs` (the
    /// structure entry and its `Link` child indices, as `link_runs` recorded them).
    fn repeated_link_runs(&mut self, s: &mut Surface, d: &Draw, runs: &Option<(usize, Vec<usize>)>, k: &mut usize) {
        match d {
            Draw::Clip { rect, items } => {
                let Some(clip) = rect_path(rect) else { return };
                s.push_clip_path(&clip, &FillRule::NonZero);
                for it in items {
                    self.repeated_link_runs(s, it, runs, k);
                }
                s.pop();
            }
            _ => {
                self.link_owner = match (runs, d) {
                    (Some((i, slots)), Draw::Glyphs { link: Some(t), list_label: false, .. }) if self.tags_link(t) => {
                        let c = slots.get(*k).map(|c| (*i, *c));
                        *k = k.saturating_add(1);
                        c
                    }
                    _ => None,
                };
                self.draw(s, d);
                self.link_owner = None;
            }
        }
    }

    pub(crate) fn page(&mut self, s: &mut Surface, page: &Page, w: f32, h: f32) {
        self.read = (self.read.0.saturating_add(1), 0);
        // Only the form data: the page's background and watermark aren't drawn either.
        let data_only = self.forms_data_only;
        // Print background colors and images off: no page colour or page picture (the watermark
        // is not part of the background and still prints).
        let background = self.background && !data_only;
        // A gradient's or pattern's `page_color` is only the colour older readers show for it:
        // painting it under the fill would show through a translucent fill.
        let fills = self.doc.settings.page_gradient.is_some() || self.doc.settings.page_pattern.is_some();
        if let Some(c) = self.doc.settings.page_color.filter(|_| background && !fills)
            && let Some(p) = rect_path(&Rect::new(0.0, 0.0, w, h))
        {
            self.tagged(s, Role::Artifact(ArtifactType::Other), None, |_, s| {
                s.set_stroke(None);
                s.set_fill(Some(fill(c, 1.0)));
                s.draw_path(&p);
                s.set_fill(None);
            });
        }
        if let Some(g) = self.doc.settings.page_gradient.clone().filter(|_| background) {
            self.tagged(s, Role::Artifact(ArtifactType::Other), None, |me, s| me.page_gradient(s, g, w, h));
        }
        if let Some(p) = self.doc.settings.page_pattern.clone().filter(|_| background) {
            self.tagged(s, Role::Artifact(ArtifactType::Other), None, |me, s| me.page_pattern(s, &p, w, h));
        }
        if let Some(pic) = self.doc.settings.page_picture.clone().filter(|_| background) {
            self.tagged(s, Role::Artifact(ArtifactType::Other), None, |me, s| me.page_picture(s, &pic, w, h));
        }
        if let Some(wm) = self.doc.settings.watermark.clone()
            && !data_only
            && !wm.text.trim().is_empty()
        {
            let area = page.body;
            self.tagged(s, Role::Artifact(ArtifactType::Watermark), None, |me, s| me.watermark(s, &wm, w, h, area));
        }
        let mut dopts = self.opts.display_options();
        dopts.forms_data_only = data_only;
        dopts.hide_drawings = !self.drawings;
        // What the items share (the authors' colours, the clipped cells) is worked out once per page.
        let shown = ItemDisplay::new(self.doc, page);
        // The header is read before the page's text and the footer after it: their links'
        // `Link` elements go there (the header and footer themselves are artifacts).
        for (it, place) in page.header.iter().map(|it| (it, 0)).chain(page.footer.iter().map(|it| (it, usize::MAX))) {
            self.read.1 = place;
            let draws = shown.draws(it, &dopts);
            self.tagged(s, Role::Artifact(ArtifactType::Other), None, |me, s| {
                for d in &draws {
                    me.draw(s, d);
                }
            });
        }
        for (i, it) in page.items.iter().enumerate() {
            self.read.1 = page.reading.get(i).copied().unwrap_or(i).saturating_add(1).min(usize::MAX - 1);
            let draws = shown.draws(it, &dopts);
            match it {
                // A table's header row repeated at the top of a later page: read once, where the
                // table starts, and an artifact on the pages after (as Word exports it).
                // Its links stay links: their annotations join the `Link` elements of the first time.
                Placed::Lines { story, path, l0, .. } if path.cell().is_some() && !self.drawn_lines.insert((*story, path.clone(), *l0)) => {
                    let runs = self.tag_index.get(&(*story, path.clone())).and_then(|i| self.link_runs.get(&(*i, *l0)).map(|r| (*i, r.clone())));
                    self.tagged(s, Role::Artifact(ArtifactType::Other), None, |me, s| {
                        let mut k = 0usize;
                        for d in &draws {
                            me.repeated_link_runs(s, d, &runs, &mut k);
                        }
                        me.link_owner = None;
                    });
                }
                Placed::Lines { story, path, para, l0, l1, .. } => {
                    let idx = self.entry(*story, path, para, *l0..*l1);
                    self.inline_owner = Some(idx);
                    self.anchor = Some((*story, path.0.clone()));
                    for d in &draws {
                        self.line_item(s, d, idx, *l0);
                    }
                    self.inline_owner = None;
                    self.anchor = None;
                }
                Placed::Image { story, path, off, .. } => {
                    self.anchor = Some((*story, path.0.clone()));
                    let obj = self.doc.para(*story, path).and_then(|p| p.object_at(*off));
                    // A cell's background picture (no object of its own) is decoration too.
                    let role = if obj.is_some_and(InlineObject::is_decorative) || *off == usize::MAX {
                        Role::Artifact(ArtifactType::Other)
                    } else {
                        Role::Figure
                    };
                    let alt = match obj {
                        Some(InlineObject::Image { alt, .. }) => alt.clone(),
                        _ => String::new(),
                    };
                    self.tagged(s, role, Some(&alt), |me, s| {
                        for d in &draws {
                            me.draw(s, d);
                        }
                    });
                    self.anchor = None;
                }
                // A floating shape with a description: a figure (see `shape_figure_alt`).
                Placed::Shape { alt, .. } if !alt.is_empty() => self.tagged(s, Role::Figure, Some(alt), |me, s| {
                    for d in &draws {
                        me.draw(s, d);
                    }
                }),
                Placed::Graphic { story, path, off, graphic, .. } => {
                    self.anchor = Some((*story, path.0.clone()));
                    let alt = match self.doc.para(*story, path).and_then(|p| p.object_at(*off)) {
                        Some(InlineObject::Graphic { alt, .. }) => graphic_alt(alt, graphic.kind).to_string(),
                        _ => graphic.kind.noun().to_string(),
                    };
                    self.tagged(s, Role::Figure, Some(&alt), |me, s| {
                        for d in &draws {
                            me.draw(s, d);
                        }
                    });
                    self.anchor = None;
                }
                _ => self.tagged(s, Role::Artifact(ArtifactType::Other), None, |me, s| {
                    for d in &draws {
                        me.draw(s, d);
                    }
                }),
            }
        }
    }

    /// A heading's text for bookmarks and tags: what the pages show. That leaves out what its
    /// layout `pl` left out (hidden text, resolved as laid out, so table formatting counts too) and,
    /// without markup, tracked deletions.
    fn title_text(&self, p: &wordcraft_doc::Paragraph, pl: &wordcraft_layout::para::ParaLayout) -> String {
        let mut dropped = pl.left_out.clone();
        if self.opts.shows_original() {
            dropped.extend(p.run_ranges().filter(|(_, c)| c.ins.is_some()).map(|(r, _)| r));
        } else if !self.opts.include_markup {
            dropped.extend(p.deleted_ranges());
        }
        p.text_without(&dropped)
    }

    /// The structure entry for a paragraph on this page (created on first sight, in reading order).
    /// A paragraph's continuation on a later page gets an entry of its own, so the previous
    /// page's footer links and this page's header links are read before the continued text.
    fn entry(&mut self, story: StoryRef, path: &DocPath, pl: &wordcraft_layout::para::ParaLayout, lines: std::ops::Range<usize>) -> usize {
        // Only the piece holding a heading's first visible line is the heading: a continuation on
        // a later page, or a leading page or column break placed apart from its text, is not.
        let heading: Option<TagKind> = match pl.rp.outline_level {
            Some(l) if l < 6 && lines.contains(&nav::first_heading_line(pl)) => {
                let title = self.doc.para(story, path).map(|p| self.title_text(p, pl).trim().chars().take(200).collect::<String>());
                Some(Tag::Hn(NonZeroU16::new(u16::from(l) + 1).unwrap_or(NonZeroU16::MIN), title).into())
            }
            _ => None,
        };
        if let Some(i) = self.tag_index.get(&(story, path.clone())).copied()
            && let Some(e) = self.tags.get_mut(i)
            && e.read.0 == self.read.0
        {
            // A break-only piece in an earlier column can already have opened this page's entry:
            // empty, or holding only the list number the layout still draws before the break.
            if let Some(kind) = heading
                && !matches!(e.kind, TagKind::Hn(..))
            {
                e.kind = kind;
                if e.children.is_empty() {
                    e.read = self.read;
                }
            }
            return i;
        }
        // The outline level as layout resolved it (a table style's paragraph formatting included),
        // the same one that decides below whether a numbered paragraph is a list item.
        let kind = heading.unwrap_or_else(|| Tag::P.into());
        // A numbered or bulleted paragraph that shows its label is a list item (a numbered
        // heading stays a heading).
        let list = match (pl.rp.outline_level, pl.rp.numbering) {
            (None, Some(num)) if num.num != 0 && pl.label.is_some() => path.0.split_last().map(|(block, container)| ListPlace {
                story,
                container: container.to_vec(),
                block: *block,
                num: num.num,
                level: num.level,
                numbering: self.doc.numbering.level(num.num, num.level).map_or(ListNumbering::None, |l| list_numbering(l.format)),
            }),
            _ => None,
        };
        self.tags.push(TagEntry { list, at: Some((story, path.0.clone())), read: self.read, ..TagEntry::new(kind, Vec::new()) });
        let i = self.tags.len() - 1;
        self.tag_index.insert((story, path.clone()), i);
        i
    }

    pub(crate) fn tag_tree(&mut self) -> TagTree {
        let mut tree = TagTree::new().with_lang(self.doc.styles.default_chr.lang.clone());
        let mut slots = Vec::new();
        // In reading order: a floating object drawn over the text after it is read after its
        // anchor (#5534). The sort is stable, so what is read at one place keeps its order.
        let mut tags = std::mem::take(&mut self.tags);
        tags.sort_by_key(|e| e.read);
        self.tag_index.clear();
        for e in tags {
            match e.at.clone() {
                Some((story, path)) => slot_in(&mut slots, story, &path, 0, e),
                None => slots.push(Slot::Entry(e)),
            }
        }
        for n in self.nodes(slots) {
            tree.push(n);
        }
        tree
    }

    /// The structure of `slots`: consecutive list items of one container grouped into lists,
    /// tables as tables.
    fn nodes(&self, slots: Vec<Slot>) -> Vec<Node> {
        let mut out = Vec::new();
        // Consecutive list items of one container, waiting to be grouped into a list.
        let mut run: Vec<PendingItem> = Vec::new();
        let mut last: Option<ListPlace> = None;
        let flush = |run: &mut Vec<PendingItem>, out: &mut Vec<Node>| {
            let mut i = 0;
            while i < run.len() {
                let Some(Some((num, level, numbering, _, _))) = run.get(i) else { break };
                let list = (*num, *level, *numbering);
                out.push(list_group(run, &mut i, list));
            }
            run.clear();
        };
        for slot in slots {
            let e = match slot {
                Slot::Entry(e) => e,
                Slot::Table(t) => {
                    flush(&mut run, &mut out);
                    last = None;
                    out.push(self.table_node(t));
                    continue;
                }
            };
            // A list item with a number but no text still counts: it keeps its list together.
            if e.children.is_empty() && e.label.is_empty() {
                continue;
            }
            match e.list {
                Some(place) => {
                    let follows = last
                        .as_ref()
                        .is_some_and(|p| p.story == place.story && p.container == place.container && p.block.checked_add(1) == Some(place.block));
                    if !follows {
                        flush(&mut run, &mut out);
                    }
                    run.push(Some((place.num, place.level, place.numbering, e.label, e.children)));
                    last = Some(place);
                }
                None => {
                    flush(&mut run, &mut out);
                    last = None;
                    out.push(Node::Group(TagGroup::with_children(e.kind, e.children)));
                }
            }
        }
        flush(&mut run, &mut out);
        out
    }

    /// A table's structure, as Word exports it: its leading header rows ("Repeat as header row at
    /// the top of each page") in `THead` with `TH` cells scoped to their column, the other rows in
    /// `TBody` with `TD` cells. Every cell of the table is there, empty ones included, so the
    /// grid a screen reader announces matches the page; a merged cell is one cell with its
    /// `RowSpan` / `ColSpan`.
    fn table_node(&self, t: TableSlot) -> Node {
        let TableSlot { story, path, mut cells } = t;
        let Some(table) = self.doc.table(story, &DocPath(path)) else {
            // Not a table any more (can't happen for a laid out document): its content, kept.
            let content = cells.into_values().flat_map(|s| self.nodes(s)).collect();
            return Node::Group(TagGroup::with_children(Tag::Div, content));
        };
        use wordcraft_doc::props::VMerge;
        // A cell that continues a vertical merge from the cell above it is part of that cell. A
        // "continue" with nothing to continue above it (malformed, but found in real files) is a
        // cell of its own.
        let covered = |r: usize, c: usize| {
            table.rows.get(r).and_then(|row| row.cells.get(c)).is_some_and(|x| x.props.vmerge == VMerge::Continue)
                && table.vertical_extent(r, c).is_some_and(|(top, _)| top < r)
        };
        // What a vertically merged cell's later rows hold belongs to the merged cell.
        for (r, row) in table.rows.iter().enumerate() {
            for c in 0..row.cells.len() {
                if !covered(r, c) {
                    continue;
                }
                let Some(moved) = cells.remove(&(r, c)) else { continue };
                let top = table.vertical_extent(r, c).map_or(r, |(top, _)| top);
                let at = table.cell_at_grid(top, table.grid_col(r, c)).map_or((r, c), |tc| (top, tc));
                cells.entry(at).or_default().extend(moved);
            }
        }
        let heads = (0..table.rows.len()).take_while(|r| table.row_header(&self.doc.styles, *r)).count();
        let grid = table.cols();
        // The grid columns row `r` leaves out before and after its cells (`w:gridBefore`,
        // `w:gridAfter`, or a row shorter than the table).
        let gaps = |r: usize| {
            table.rows.get(r).map_or((0, 0), |row| {
                let before = row.first_grid();
                (before, grid.saturating_sub(before + row.cells.iter().map(wordcraft_doc::table::Cell::span).sum::<usize>()))
            })
        };
        // A row whose columns are all covered by merges from above has no cell of its own and no
        // `TR`: a merged cell's `RowSpan` counts only the rows that have one. Columns a row leaves
        // out are a cell of their own (an empty one, below), so such a row keeps its `TR`.
        let has_tr = |r: usize| {
            let (before, after) = gaps(r);
            before > 0 || after > 0 || table.rows.get(r).is_some_and(|row| (0..row.cells.len()).any(|c| !covered(r, c)))
        };
        let span = |n: usize| NonZeroU32::new(u32::try_from(n).unwrap_or(1)).filter(|n| n.get() > 1);
        let (mut head, mut body) = (Vec::new(), Vec::new());
        // An empty cell standing for `n` grid columns a row leaves out (`w:gridBefore`,
        // `w:gridAfter`, or a row shorter than the table): every row then spans the same
        // columns, as a screen reader's grid (and PDF/UA) needs.
        let gap = |n: usize| Node::Group(TagGroup::with_children(Tag::TD.with_col_span(span(n)), Vec::new()));
        for (r, row) in table.rows.iter().enumerate() {
            let mut tr = Vec::new();
            let (before, after) = gaps(r);
            if before > 0 {
                tr.push(gap(before));
            }
            for (c, cell) in row.cells.iter().enumerate() {
                if covered(r, c) {
                    continue;
                }
                let content = cells.remove(&(r, c)).map(|s| self.nodes(s)).unwrap_or_default();
                let rows = span(table.vertical_extent(r, c).map_or(1, |(_, k)| (r..r + k).filter(|&i| has_tr(i)).count()));
                let cols = span(cell.span());
                let tag: TagKind = if r < heads {
                    Tag::TH(TableHeaderScope::Column).with_row_span(rows).with_col_span(cols).into()
                } else {
                    Tag::TD.with_row_span(rows).with_col_span(cols).into()
                };
                tr.push(Node::Group(TagGroup::with_children(tag, content)));
            }
            // A row whose columns all continue merges from above has no row of its own.
            if !has_tr(r) {
                continue;
            }
            if after > 0 {
                tr.push(gap(after));
            }
            let tr = Node::Group(TagGroup::with_children(Tag::TR, tr));
            if r < heads { head.push(tr) } else { body.push(tr) }
        }
        // Content of a cell the table doesn't have (can't happen for a laid out document): kept,
        // in a row of its own.
        if !cells.is_empty() {
            let tds = cells.into_values().map(|s| Node::Group(TagGroup::with_children(Tag::TD, self.nodes(s)))).collect();
            body.push(Node::Group(TagGroup::with_children(Tag::TR, tds)));
        }
        // Header rows alone (no other rows) are the table's body: a THead needs a TBody after it.
        if body.is_empty() {
            std::mem::swap(&mut head, &mut body);
        }
        let mut parts = Vec::new();
        if !head.is_empty() {
            parts.push(Node::Group(TagGroup::with_children(Tag::THead, head)));
        }
        if !body.is_empty() {
            parts.push(Node::Group(TagGroup::with_children(Tag::TBody, body)));
        }
        Node::Group(TagGroup::with_children(Tag::Table, parts))
    }

    /// The watermark text stretched over its box (Word's `v:textpath fitshape`): its advance across
    /// the box's width, its em down the box's height with the em's foot (the font's descent below
    /// the baseline) on the box's bottom; the box centred on the margins (`area`, else the page)
    /// and, when diagonal, turned 45° counterclockwise.
    fn watermark(&mut self, s: &mut Surface, wm: &wordcraft_doc::Watermark, w: f32, h: f32, area: Rect) {
        let Some((face, text, shaped)) = wordcraft_layout::watermark_run(wm, super::WATERMARK_MAX_CHARS) else { return };
        let upem = face.upem.max(1.0) as f32;
        let raw_w: f32 = shaped.iter().map(|g| g.x_advance as f32).sum::<f32>() / upem;
        if raw_w <= 0.0 || !raw_w.is_finite() {
            return;
        }
        let [bw, bh] = wm.frame(w, h);
        let size = bh.min(2000.0);
        let stretch = bw / (raw_w * size);
        let descent = (wordcraft_fonts::word::line_metrics(&face).1 / face.upem.max(1.0)) as f32;
        let angle = if wm.diagonal { -std::f32::consts::FRAC_PI_4 } else { 0.0 };
        let (c, sn) = (angle.cos(), angle.sin());
        let (dx, dy) = (-bw / 2.0, bh / 2.0 - descent.clamp(0.0, 1.0) * bh);
        let (cx, cy) = if area.w > 0.0 && area.h > 0.0 { (area.x + area.w / 2.0, area.y + area.h / 2.0) } else { (w / 2.0, h.min(2000.0) / 2.0) };
        let font = self.font(&face, None);
        if font.is_none() && !self.outlined.contains(&face.id()) {
            return;
        }
        let ends = cluster_ends(&shaped.iter().map(|g| g.cluster).collect::<Vec<_>>(), text.len());
        let count = face.glyph_count();
        let glyphs: Vec<KrillaGlyph> = shaped
            .iter()
            .enumerate()
            .map(|(i, g)| {
                let end = ends.get(i).copied().unwrap_or(text.len());
                let start = g.cluster.min(end);
                KrillaGlyph::new(
                    glyph_id(g.gid, count),
                    g.x_advance as f32 / upem,
                    g.x_offset as f32 / upem,
                    g.y_offset as f32 / upem,
                    0.0,
                    start..end,
                    None,
                )
            })
            .collect();
        s.push_transform(&Transform::from_row(c * stretch, sn * stretch, -sn, c, c * dx - sn * dy + cx, sn * dx + c * dy + cy));
        s.set_stroke(None);
        s.set_fill(Some(fill(wm.color, if wm.semitransparent { 0.5 } else { 1.0 })));
        match font {
            Some(font) => {
                s.draw_glyphs(Point::from_xy(0.0, 0.0), &glyphs, font, &text, size, false);
            }
            None => {
                let k = size / upem;
                let mut x = 0.0;
                let mut pen = Vec::with_capacity(shaped.len());
                for g in &shaped {
                    pen.push((g.gid, x + g.x_offset as f32 * k, -(g.y_offset as f32) * k));
                    x += g.x_advance as f32 * k;
                }
                if let Some(path) = glyph_outlines(&face, size, &pen) {
                    s.draw_path(&path);
                }
            }
        }
        s.set_fill(None);
        s.pop();
    }
}
