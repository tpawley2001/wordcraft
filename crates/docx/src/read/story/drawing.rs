use super::{
    AltText, Anchor, Arc, Blocks, CHARTEX_REL, CHARTEX_URI, ConnEnd, ContentTypes, El, Embedded, Float, FloatAlign, Glow, Graphic, GraphicItem,
    GraphicKind, INK_REL, INK_URI, InlineObject, InnerShadow, MAX_STORY_DEPTH, Node, PartKind, Reader, Rels, Rgb, Shadow, ShapeEffects, ShapeExtra,
    ShapeKind, StoryCtx, TextWarp, Wrap, WrapText, cap_alt, children_of_choice, choice_understood, int, measure, on_off_attr, own_fill, preset_kind,
    rt, shape_paint, u32_of,
};
use wordcraft_doc::effects::{
    Bevel, BevelPreset, Camera3d, CameraPreset, FULL_TURN, LightDirection, LightRig3d, LightRigType, MAX_FOV, Material, Rotation3d, ShadowAlign,
    Shape3d,
};
use wordcraft_doc::para::RelSize;
use wordcraft_doc::wordart::Reflection;

/// A drawing's own hyperlink: its address and its ScreenTip (the run's `link` and `link_tip`).
pub(super) type DrawingLink = (String, Option<Box<str>>);

/// The longest link a drawing or group member keeps, in bytes.
const MAX_DRAWING_LINK: usize = 8 << 10;
/// The most bytes of drawing links one document copies.
const MAX_DRAWING_LINK_BYTES: usize = 64 << 20;

impl Reader<'_> {
    // ---- drawings ----

    /// Read a `w:drawing` frame and dispatch its payload to the picture, shape or graphic reader.
    /// Frame dimensions are converted from EMUs to bounded point values; placement, alternative
    /// text and drawing ids are carried into the object. Returns `None` when the frame or payload
    /// cannot be read. Ink written by WordCraft keeps its tool's caps rather than an outline cap.
    pub(super) fn read_drawing(&mut self, sc: &mut StoryCtx, d: &El, rels: &Rels) -> Option<InlineObject> {
        let (c, anchored) = match d.child("wp:inline") {
            Some(c) => (c, false),
            None => (d.child("wp:anchor")?, true),
        };
        let ext = c.child("wp:extent");
        let dim = |n: &str| ext.and_then(|e| e.attr(n)).and_then(|v| measure(v, 12_700.0)).unwrap_or(0.0).clamp(0.0, crate::units::MAX_LEN_PT);
        let (w, h) = (dim("cx"), dim("cy"));
        let (alt, meta) = nv_alt(c.child("wp:docPr"));
        let mut float = if anchored { anchor_float(c) } else { Float::default() };
        float.alt = meta;
        float.hidden = c.child("wp:docPr").is_some_and(|p| on_off_attr(p, "hidden"));
        float.name = c.child("wp:docPr").map(docpr_name).unwrap_or_default();
        // Lock aspect ratio (ECMA-376 Part 1 §20.1.2.2.19): absent means unlocked.
        let locks = c.child("wp:cNvGraphicFramePr").and_then(|p| p.child("a:graphicFrameLocks"));
        float.lock_aspect = Some(locks.is_some_and(|l| on_off_attr(l, "noChangeAspect")));
        let has_extent = c.child("wp:effectExtent").is_some();
        if let Some(e) = c.child("wp:effectExtent") {
            for (slot, n) in float.effect.iter_mut().zip(["l", "t", "r", "b"]) {
                // Negative for a rotated object narrower than its frame; settled below.
                *slot = e.attr(n).and_then(|v| measure(v, 12_700.0)).unwrap_or(0.0).clamp(-1584.0, 1584.0);
            }
        }
        let gd = c.child("a:graphic").and_then(|g| g.child("a:graphicData"))?;
        // Checked by URI before the blip search: a diagram's data can hold a blip further down.
        let uri = crate::strict::transitional_uri(gd.attr("uri").unwrap_or(""));
        if uri == INK_URI {
            let content = gd.child("w14:contentPart")?;
            let part = crate::read::part_of(rels, content.attr("r:id")?, INK_REL)?;
            let pkg = self.pkg;
            if self.content_types.get_or_insert_with(|| ContentTypes::read(pkg)).of(&part) != Some("application/inkml+xml") {
                return None;
            }
            let source = self.keep_embedded(c.child("a:graphic")?, rels, &[])?;
            float.set_spin(xfrm_spin(content.child("w14:xfrm")));
            float.bare_turn = !anchored && float.rot != 0.0 && float.effect == [0.0; 4] && (!has_extent || !float.turn_records_nothing(w, h));
            let (px, py) = float.effect_spin_pad(w, h);
            for (e, p) in float.effect.iter_mut().zip([px, py, px, py]) {
                if *e != 0.0 {
                    *e = (*e - p).clamp(0.0, 1584.0);
                }
            }
            // The renderer's existing missing-picture box marks ink without a usable preview.
            // InkML stays opaque: no approximation of its strokes or conversion to freeforms.
            let items = vec![GraphicItem::Image { rect: [0.0, 0.0, w, h], media: String::new(), crop: [0.0; 4] }];
            let graphic = Arc::new(Graphic { kind: GraphicKind::Ink, items, w, h, source: Some(source), ..Default::default() });
            return Some(InlineObject::Graphic { w, h, alt, float, graphic });
        }
        let graphic_kind = if uri.ends_with("/chart") {
            Some(GraphicKind::Chart)
        } else if uri.ends_with("/diagram") {
            Some(GraphicKind::Diagram)
        } else {
            kept_kind(gd)
        };
        if let Some(kind) = graphic_kind {
            // Kept so saving writes the chart or diagram back: the frame around it is written
            // from the object's (possibly moved or resized) size and position.
            let extra: Vec<String> = match kind {
                GraphicKind::Chart | GraphicKind::Ink | GraphicKind::Model3d => Vec::new(),
                GraphicKind::Diagram => self.diagram_drawing_rel(gd, rels).into_iter().collect(),
            };
            let source = c.child("a:graphic").and_then(|g| self.keep_embedded(g, rels, &extra));
            let kept = kept_kind(gd).is_some();
            // A kept model or chart whose parts are gone can't be saved back: nothing to show.
            if kept && source.is_none() {
                return None;
            }
            let mut graphic = self.graphic(kind, gd, rels, w, h, source);
            // A kept model or chart can't be drawn from its own part: the missing-picture box.
            if kept {
                Arc::make_mut(&mut graphic).items = vec![GraphicItem::Image { rect: [0.0, 0.0, w, h], media: String::new(), crop: [0.0; 4] }];
            }
            float.effect = float.effect.map(|e| e.max(0.0));
            return Some(InlineObject::Graphic { w, h, alt, float, graphic });
        }
        // A textbox may contain a picture; its descendant blip is not the outer payload.
        let direct_shape = gd.child("wps:wsp");
        // Word 2007's shapes, pictures and text in a drawing (`lc:lockedCanvas`): read as the
        // group they are.
        let locked_canvas = gd.child("lc:lockedCanvas").map(|lc| super::locked_canvas::as_group(lc, &self.doc.settings.theme_colors));
        let mut obj = if let Some(c) = gd.child("wpc:wpc") {
            self.read_canvas(sc, c, rels, w, h, float)
        } else if let Some(g) = gd.child("wpg:wgp").or(locked_canvas.as_ref()) {
            self.read_group(sc, g, rels, w, h, float)?
        } else if direct_shape.is_none() && gd.find("a:blip").is_some() {
            // A picture (a shape's picture fill has an `a:blip` too).
            self.read_pic(gd, rels, w, h, alt.clone(), float)?
        } else {
            let wsp = direct_shape.or_else(|| gd.find("wps:wsp"))?;
            let mut obj = self.read_wsp(sc, wsp, rels, w, h, float);
            // A freeform: whether it's ink WordCraft wrote.
            if let InlineObject::Shape { freeform: Some(f), extra, .. } = &mut obj
                && let Some(name) = c.child("wp:docPr").and_then(|p| p.attr("name"))
                && let Some(tool) = crate::read::freeform::ink_tool(name)
            {
                let f = Arc::make_mut(f);
                f.ink = Some(tool);
                f.order = crate::read::freeform::ink_order(name);
                // Ink's round ends belong to its tool, not the optional shape outline. Keep
                // its canonical model unchanged when reading the round cap the writer adds.
                extra.cap = Default::default();
            }
            // Ink's name follows its tool (written from it on save), not the stored name.
            if let InlineObject::Shape { freeform: Some(f), float, .. } = &mut obj
                && f.ink.is_some()
            {
                float.name.clear();
            }
            obj
        };
        if !alt.is_empty() {
            obj.set_alt_text(&alt);
        }
        if let InlineObject::Group { picture_fill, canvas: None, .. } = &mut obj {
            *picture_fill = picture_fill_mark(c.child("wp:docPr"));
        }
        self.set_shape_id(&mut obj, c.child("wp:docPr").and_then(|p| p.attr("id")));
        // Word's effect extent also covers a rotated object's overhang; the model keeps that
        // apart (it follows from the angle), so take it back out.
        // Shadow or glow room the file didn't record: saving records it (and the turn's room).
        let fx_room = matches!(&obj, InlineObject::Shape { effects, .. } if effects.extent() != [0.0; 4]);
        if let Some(f) = obj.float_mut() {
            // None recorded: Word keeps an inline one's line to the frame (see `Float::bare_turn`).
            // A zero extent where Word's measure records nothing (a quarter turn) is Word's own.
            f.bare_turn = !anchored && !fx_room && f.rot != 0.0 && f.effect == [0.0; 4] && (!has_extent || !f.turn_records_nothing(w, h));
            let (px, py) = f.effect_spin_pad(w, h);
            for (e, p) in f.effect.iter_mut().zip([px, py, px, py]) {
                // Zero adds no effects room when rotation contracts this axis.
                if *e != 0.0 {
                    *e = (*e - p).clamp(0.0, 1584.0);
                }
            }
        }
        Some(obj)
    }

    /// The hyperlink Word keeps on a drawing itself: its `wp:docPr`'s `a:hlinkClick` (ECMA-376
    /// Part 1 §20.4.2.5, §21.1.2.3.5) naming an external hyperlink relationship. Word stores a
    /// picture's link there rather than in a `w:hyperlink` around its run (#5267). Its `#name`
    /// part, when the address has one, stays part of the address. With it, the link's ScreenTip
    /// (`tooltip`, §20.1.2.2.24), when it has a non-empty one; a tip without an address is dropped.
    /// The address is kept within the document's link budget (see [`Self::keep_drawing_link`]).
    pub(super) fn drawing_link(&mut self, d: &El, rels: &Rels) -> Option<DrawingLink> {
        let frame = d.child("wp:inline").or_else(|| d.child("wp:anchor"))?;
        // Word writes the link on the frame and, since 2010, on the picture's own properties too;
        // the frame's wins, and the picture's stands in when the frame's names nothing usable.
        let own = || {
            let pic = frame.child("a:graphic")?.child("a:graphicData")?.child("pic:pic")?;
            pic.child("pic:nvPicPr")?.child("pic:cNvPr")
        };
        let (url, tip) = frame.child("wp:docPr").and_then(|p| Self::click_link(p, rels)).or_else(|| own().and_then(|p| Self::click_link(p, rels)))?;
        Some((self.keep_drawing_link(&url)?, tip))
    }

    /// A group member's own link: the `a:hlinkClick` of its non-visual properties `nv` naming an
    /// external hyperlink relationship (a member has no `w:hyperlink` around it, so its link is
    /// always written as one), kept within the document's link budget.
    fn member_link(&mut self, nv: Option<&El>, rels: &Rels) -> Option<String> {
        let id = nv?.child("a:hlinkClick")?.attr("r:id")?;
        let rel = rels.by_id(id).filter(|r| r.external && crate::package::rel_is(&r.kind, rt::HYPERLINK))?;
        self.keep_drawing_link(&rel.target)
    }

    /// `target` trimmed, when it is a link a drawing keeps: not empty, at most
    /// [`MAX_DRAWING_LINK`] bytes, and within the [`MAX_DRAWING_LINK_BYTES`] all drawings' links
    /// in the document may copy (a template or relationship can be named many times). A link
    /// over either is dropped; its drawing stays.
    pub(super) fn keep_drawing_link(&mut self, target: &str) -> Option<String> {
        let target = target.trim();
        if target.is_empty() || target.len() > MAX_DRAWING_LINK || target.len() > MAX_DRAWING_LINK_BYTES.saturating_sub(self.drawing_link_bytes) {
            return None;
        }
        self.drawing_link_bytes = self.drawing_link_bytes.saturating_add(target.len());
        Some(target.to_string())
    }

    /// The `a:hlinkClick` of non-visual properties `nv` (`CT_NonVisualDrawingProps`): a web or
    /// file address (an external hyperlink relationship) or a place in the document (an internal
    /// one whose target is `#Name`), with its ScreenTip. `a:hlinkHover` is no link.
    fn click_link(nv: &El, rels: &Rels) -> Option<DrawingLink> {
        let click = nv.child("a:hlinkClick")?;
        let id = click.attr("r:id")?;
        let rel = rels.by_id(id).filter(|r| crate::package::rel_is(&r.kind, rt::HYPERLINK))?;
        let url = if rel.external { rel.target.trim() } else { rels.place(id)? };
        let url = Some(url.to_string()).filter(|u| !u.is_empty())?;
        Some((url, click.attr("tooltip").filter(|t| !t.is_empty()).map(Box::from)))
    }

    /// Native ink, an Office 2016 chart or a 3D model kept with its fallback (`mc:AlternateContent`), and the
    /// [`Self::drawing_link`] of the choice it was read from, else of its fallback: another
    /// choice's link is not this object's.
    pub(super) fn read_alternate(&mut self, sc: &mut StoryCtx, ac: &El, rels: &Rels) -> Option<(InlineObject, Option<DrawingLink>)> {
        if let Some(linked) = self.read_ink_alternate(sc, ac, rels) {
            return Some(linked);
        }
        let object = self.read_kept_alternate(sc, ac, rels)?;
        let mut drawings = [kept_choice(ac), ac.child("mc:Fallback")].into_iter().flatten().filter_map(|e| e.child("w:drawing"));
        let link = drawings.find_map(|d| self.drawing_link(d, rels));
        Some((object, link))
    }

    /// Keep the selected native-ink branch and its picture fallback as one object. Reading only
    /// the fallback flattens the ink; reading only the choice loses its preview on the next save.
    /// Its link is the native drawing's, else its fallback drawing's, else its VML preview's.
    fn read_ink_alternate(&mut self, sc: &mut StoryCtx, ac: &El, rels: &Rels) -> Option<(InlineObject, Option<DrawingLink>)> {
        let choice = children_of_choice(ac).filter(|e| e.name == "mc:Choice")?;
        let drawing = choice.child("w:drawing")?;
        if drawing.find("a:graphicData")?.attr("uri") != Some(INK_URI) {
            return None;
        }
        let fallback = ac.child("mc:Fallback");
        let native = self.read_drawing(sc, drawing, rels);
        // The native drawing's link is taken first, so a preview's can't spend its budget.
        let native_link = match native {
            Some(_) => {
                self.drawing_link(drawing, rels).or_else(|| fallback.and_then(|f| f.child("w:drawing")).and_then(|d| self.drawing_link(d, rels)))
            }
            None => None,
        };
        let pict = fallback.and_then(|f| f.child("w:pict"));
        let preview = pict.and_then(|p| if native.is_some() { self.read_vml_preview(sc, p, rels) } else { self.read_vml(sc, p, rels) });
        let Some(mut object) = native else {
            return preview.map(|(object, target)| (object, target.and_then(|t| self.keep_drawing_link(t)).map(|t| (t, None))));
        };
        let (preview, preview_link) = preview.map(|(object, link)| (Some(object), link)).unwrap_or_default();
        if let InlineObject::Graphic { w, h, graphic, .. } = &mut object {
            let graphic = Arc::make_mut(graphic);
            if let Some(InlineObject::Image { media, .. }) = preview {
                graphic.items = vec![GraphicItem::Image { rect: [0.0, 0.0, *w, *h], media, crop: [0.0; 4] }];
            }
            if let Some(fallback) = fallback {
                let kept =
                    El { name: "mc:AlternateContent".into(), attrs: Vec::new(), kids: vec![Node::El(choice.clone()), Node::El(fallback.clone())] };
                if let Some(source) = self.keep_embedded(&kept, rels, &[]) {
                    graphic.source = Some(source);
                }
                // A malformed or over-budget fallback must not discard a valid native part.
            }
        }
        let link = native_link.or_else(|| preview_link.and_then(|t| self.keep_drawing_link(t)).map(|t| (t, None)));
        Some((object, link))
    }

    /// An Office 2016 chart (`cx:chart`: waterfall, sunburst, box & whisker…) or a 3D model
    /// (`am3d:model3d`) drawn from its fallback picture (a chart from its data when its layout is
    /// drawn), keeping both branches so saving writes the chart or model back rather than only
    /// the picture. With no fallback to draw from it shows the missing-picture box. `None` (read
    /// the fallback alone) when it can't be kept whole.
    fn read_kept_alternate(&mut self, sc: &mut StoryCtx, ac: &El, rels: &Rels) -> Option<InlineObject> {
        // A requirement in a namespace we can't name couldn't be written back.
        let keepable = |c: &El| {
            let requires = c.attr("Requires").unwrap_or("");
            requires.split_whitespace().next().is_some() && requires.split_whitespace().all(|p| p != "?")
        };
        let choice = kept_choice(ac)?;
        let kind = kept_choice_kind(choice).filter(|_| keepable(choice))?;
        // An empty fallback offers no picture, the same as none (it's optional, ECMA-376 Part 3).
        let fallback = ac.child("mc:Fallback").filter(|f| !f.kids.is_empty());
        let kids = [Some(choice), fallback].into_iter().flatten().map(|e| Node::El(e.clone())).collect();
        let kept = El { name: "mc:AlternateContent".into(), attrs: Vec::new(), kids };
        let source = self.keep_embedded(&kept, rels, &[])?;
        // A fallback that is a picture shows when the choice can't be drawn. One that isn't (run
        // text, tabs, breaks: what some writers put there) is kept for saving but never shown,
        // as a reader that understands the choice ignores its fallback (ECMA-376 Part 3 §10.2.1).
        let picture = match fallback.and_then(|f| f.child("w:drawing")) {
            Some(d) => match self.read_drawing(sc, d, rels) {
                // A fallback whose picture is missing offers nothing to draw: the choice shows.
                Some(InlineObject::Image { media, w, h, alt, float, crop, .. }) if !self.doc.missing_media.contains(&media) => {
                    Some((media, w, h, alt, float, crop))
                }
                _ => None,
            },
            None => None,
        };
        let Some((media, w, h, alt, float, crop)) = picture else {
            let mut object = self.read_drawing(sc, choice.child("w:drawing")?, rels)?;
            if let InlineObject::Graphic { graphic, w, h, .. } = &mut object {
                let drawn = if kind == GraphicKind::Chart { self.chartex_drawn(choice, rels, *w, *h) } else { None };
                let graphic = Arc::make_mut(graphic);
                graphic.source = Some(source);
                if let Some(items) = drawn {
                    graphic.items = items;
                }
            }
            return Some(object);
        };
        let drawn = if kind == GraphicKind::Chart { self.chartex_drawn(choice, rels, w, h) } else { None };
        let items = drawn.unwrap_or_else(|| vec![GraphicItem::Image { rect: [0.0, 0.0, w, h], media, crop }]);
        let graphic = Arc::new(Graphic { kind, items, w, h, source: Some(source), ..Default::default() });
        Some(InlineObject::Graphic { w, h, alt, float, graphic })
    }

    /// The chart part of a chartex choice (`cx:chart r:id`) drawn from its data, `None` when its
    /// layout isn't drawn (or the file's graphic budget is spent) so the fallback picture shows.
    fn chartex_drawn(&mut self, choice: &El, rels: &Rels, w: f32, h: f32) -> Option<Vec<GraphicItem>> {
        if self.chunks.graphic == 0 {
            return None;
        }
        let id = choice.find("cx:chart")?.attr("r:id")?;
        let part = crate::read::part_of(rels, id, CHARTEX_REL)?;
        let space = self.graphic_part(&part)?;
        let items = crate::read::chart::chartex::chartex_items(&space, &self.doc.settings.theme_colors, w, h)?;
        self.chunks.graphic = self.chunks.graphic.saturating_sub(graphic_work(&items));
        Some(items)
    }

    /// A group or canvas member that is native ink (`content`, a `w14:contentPart`, inside
    /// `alternate` when it has a picture fallback): what to write back (the whole alternate when
    /// it can be kept, else the ink alone) and its fallback picture (a `Document::media` key).
    /// `None` when the ink's part is missing or isn't InkML.
    fn ink_member(&mut self, content: &El, alternate: Option<&El>, rels: &Rels) -> Option<(Arc<Embedded>, Option<String>)> {
        let InlineObject::Graphic { graphic, .. } = self.read_ink_content_part(content, rels)? else { return None };
        let mut source = graphic.source.clone()?;
        let mut preview = None;
        let choice = alternate.and_then(children_of_choice).filter(|c| c.name == "mc:Choice");
        if let (Some(choice), Some(fallback)) = (choice, alternate.and_then(|a| a.child("mc:Fallback"))) {
            let kept = El { name: "mc:AlternateContent".into(), attrs: Vec::new(), kids: vec![Node::El(choice.clone()), Node::El(fallback.clone())] };
            // A malformed or over-budget fallback must not discard a valid native part.
            if let Some(whole) = self.keep_embedded(&kept, rels, &[]) {
                source = whole;
                preview = match fallback.child("pic:pic").and_then(|p| self.read_pic(p, rels, 0.0, 0.0, String::new(), Float::default())) {
                    Some(InlineObject::Image { media, .. }) => Some(media),
                    _ => None,
                };
            }
        }
        Some((source, preview))
    }

    pub(super) fn read_ink_content_part(&mut self, content: &El, rels: &Rels) -> Option<InlineObject> {
        let part = crate::read::part_of(rels, content.attr("r:id")?, INK_REL)?;
        let pkg = self.pkg;
        if self.content_types.get_or_insert_with(|| ContentTypes::read(pkg)).of(&part) != Some("application/inkml+xml") {
            return None;
        }
        let source = self.keep_embedded(content, rels, &[])?;
        let graphic = Arc::new(Graphic { kind: GraphicKind::Ink, source: Some(source), ..Default::default() });
        Some(InlineObject::Graphic { w: 0.0, h: 0.0, alt: String::new(), float: Float::default(), graphic })
    }

    /// The chart or SmartArt diagram in an `a:graphicData`, as items in points from its top-left
    /// corner. Charts are drawn from their cached data, SmartArt diagrams from the drawing Word
    /// stores beside them. Built once per part and size; input and output both spend the file's
    /// graphic budget. Later uncached sizes are empty, but keep their source for saving.
    fn graphic(&mut self, kind: GraphicKind, gd: &El, rels: &Rels, w: f32, h: f32, source: Option<Arc<Embedded>>) -> Arc<Graphic> {
        let mut from_data = false;
        let part = match kind {
            GraphicKind::Chart => gd.child("c:chart").and_then(|c| c.attr("r:id")).and_then(|id| crate::read::part_of(rels, id, rt::CHART)),
            // No drawing part (as other programs save it): laid out from the data part.
            GraphicKind::Diagram => self.diagram_part(gd, rels).or_else(|| {
                from_data = true;
                self.diagram_data_part(gd, rels)
            }),
            GraphicKind::Ink | GraphicKind::Model3d => None,
        };
        let Some(path) = part else {
            return Arc::new(Graphic { kind, items: Vec::new(), w, h, source, chart: None, smart_art: None, chart_data: None });
        };
        let key = (kind, path, w.to_bits(), h.to_bits());
        if let Some(g) = self.graphics.get(&key) {
            return g.clone();
        }
        let items = if self.chunks.graphic == 0 {
            Vec::new()
        } else {
            // Few (or no) drawing items can still require scanning a large part on each size
            // miss. Charge before building, including diagram relationships read by the build.
            let input = self.pkg.get(&key.1).map_or(1, |bytes| bytes.len().max(1));
            let part_rels = if kind == GraphicKind::Diagram { self.pkg.get(&crate::package::rels_path(&key.1)).map_or(0, <[u8]>::len) } else { 0 };
            self.chunks.graphic = self.chunks.graphic.saturating_sub(input.saturating_add(part_rels));
            if from_data { self.diagram_from_data(gd, rels, &key.1, w, h) } else { self.graphic_items(kind, &key.1, w, h) }
        };
        self.chunks.graphic = self.chunks.graphic.saturating_sub(graphic_work(&items));
        // A chart or SmartArt that is exactly what WordCraft writes for its model can be edited
        // (and is written from the model); any other stays as it was read.
        let chart = match kind {
            GraphicKind::Chart if !items.is_empty() => self.graphic_part(&key.1).and_then(|space| crate::chart_spec::spec_of(&space)).map(Arc::new),
            _ => None,
        };
        let smart_art = match kind {
            GraphicKind::Diagram if !items.is_empty() && !from_data => self.smart_art_spec(gd, rels).map(Arc::new),
            _ => None,
        };
        // Any other chart the model can hold keeps its data for formats that write charts from
        // their data (ODT); its part is still written back as read.
        let chart_data = match kind {
            GraphicKind::Chart if !items.is_empty() && chart.is_none() => {
                self.graphic_part(&key.1).and_then(|space| crate::chart_spec::snapshot_of(&space)).map(Arc::new)
            }
            _ => None,
        };
        let source = if chart.is_some() || smart_art.is_some() { None } else { source };
        let g = Arc::new(Graphic { kind, items, w, h, source, chart, smart_art, chart_data });
        self.graphics.insert(key, g.clone());
        g
    }

    /// The items of the chart part or diagram drawing part at `path`.
    fn graphic_items(&mut self, kind: GraphicKind, path: &str, w: f32, h: f32) -> Vec<GraphicItem> {
        match kind {
            GraphicKind::Chart => match self.graphic_part(path) {
                Some(space) => crate::read::chart::chart_items(&space, &self.doc.settings.theme_colors, w, h),
                None => Vec::new(),
            },
            GraphicKind::Diagram => self.diagram_drawing(path, w, h),
            GraphicKind::Ink | GraphicKind::Model3d => Vec::new(),
        }
    }

    /// A picture: the first `a:blip` in `pic` and its crop.
    fn read_pic(&mut self, pic: &El, rels: &Rels, w: f32, h: f32, alt: String, mut float: Float) -> Option<InlineObject> {
        let blip = pic.find("a:blip")?;
        let props = pic.find("pic:spPr");
        float.set_spin(xfrm_spin(props));
        let media = match (blip.attr("r:embed"), blip.attr("r:link")) {
            // An embedded picture whose part can't be found (no such relationship, or its part
            // is absent or empty): recorded as missing, it keeps its place and size as an empty
            // frame, as Word shows it (`Document::missing_media`). An external target is dropped.
            (Some(embed), _) => match rels.by_id(embed) {
                Some(r) if !r.external && !self.pkg.get_shared(&r.target).is_some_and(|b| !b.is_empty()) => {
                    let target = r.target.clone();
                    self.note_missing_picture(&target, wordcraft_doc::MissingPictureReason::MissingPart);
                    self.missing_media_key()
                }
                None => {
                    self.note_missing_picture(embed, wordcraft_doc::MissingPictureReason::MissingPart);
                    self.missing_media_key()
                }
                Some(_) => {
                    let media = self.media_for(rels, embed)?;
                    self.read_svg_blip(blip, rels, &media);
                    media
                }
            },
            (None, Some(link)) => {
                // A linked picture holds no copy: nothing is fetched. It is recorded as missing and
                // keeps its place and size as a frame (`Document::linked_media`).
                let target = rels.by_id(link).map_or_else(|| link.to_string(), |r| r.target.clone());
                self.note_missing_picture(&target, wordcraft_doc::MissingPictureReason::LinkOnly);
                self.linked_media_for(rels, link)?
            }
            // Neither (what Word saves for a picture whose part was missing): the same frame.
            (None, None) => self.missing_media_key(),
        };
        let mut crop = [0.0f32; 4];
        if let Some(sr) = pic.find("a:srcRect") {
            for (i, n) in ["l", "t", "r", "b"].iter().enumerate() {
                if let Some(v) = sr.attr(n).and_then(int)
                    && let Some(slot) = crop.get_mut(i)
                {
                    // A negative side pads the picture instead of cropping it (§20.1.8.55).
                    *slot = (v.clamp(-100_000, 100_000) as f32 / 100_000.0).clamp(-1.0, 1.0);
                }
            }
        }
        // A soft edge (ECMA-376 §20.1.8.53 `a:softEdge`, radius in EMUs) in the picture's effects.
        let radius =
            props.and_then(|e| e.child("a:effectLst")).and_then(|e| e.child("a:softEdge")).and_then(|e| e.attr("rad")).and_then(int).unwrap_or(0);
        let fx = crate::units::blip_fx(blip).with_soft_edge_emu(radius);
        Some(InlineObject::Image { media, w, h, alt, float, crop, fx, ole: None })
    }

    /// The SVG version of a picture whose PNG is `media` ([MS-ODRAWXML] 2.26.1.1: an
    /// `asvg:svgBlip` in the blip's `a:extLst`), kept in `Document::svg_media`. An extension that
    /// links an outside file, or whose relationship or part is missing or empty, is ignored.
    fn read_svg_blip(&mut self, blip: &El, rels: &Rels, media: &str) {
        let svg = blip
            .child("a:extLst")
            .into_iter()
            .flat_map(El::els)
            .filter(|e| e.name == "a:ext" && e.attr("uri") == Some(crate::xml::SVG_BLIP_EXT))
            .flat_map(El::els)
            .find(|e| e.local() == "svgBlip");
        let Some(rid) = svg.and_then(|e| e.attr("r:embed")) else { return };
        let ok = rels.by_id(rid).is_some_and(|r| !r.external && self.pkg.get_shared(&r.target).is_some_and(|b| !b.is_empty()));
        if !ok {
            return;
        }
        if let Some(key) = self.media_for(rels, rid).filter(|k| k != media) {
            self.doc.svg_media.insert(media.to_string(), key);
        }
    }

    /// A `wpg:wgp` group (`w` × `h`): its pictures, shapes and text boxes, nested groups
    /// flattened into it unless they carry their own link. `None` when it has no member we can
    /// show.
    fn read_group(&mut self, sc: &mut StoryCtx, g: &El, rels: &Rels, w: f32, h: f32, mut float: Float) -> Option<InlineObject> {
        let x = group_xfrm(g.child("wpg:grpSpPr"));
        float.set_spin(xfrm_spin(g.child("wpg:grpSpPr")));
        // The members' space; without `a:chExt` it is the group's own size.
        let (ch_w, ch_h) = match x.ch_ext {
            Some((cw, ch)) if cw > 0.0 && ch > 0.0 => (cw, ch),
            _ => (w.max(1.0), h.max(1.0)),
        };
        let (cx, cy) = x.ch_off.unwrap_or((0.0, 0.0));
        let mut children = Vec::new();
        let outer = self.group_fill.take();
        self.group_fill = own_fill(g.child("wpg:grpSpPr"), &self.doc.settings.theme_colors, None).flatten();
        let mut remaining = wordcraft_doc::para::MAX_GROUP_CHILDREN;
        self.group_members(sc, g, rels, (-cx, -cy, 1.0, 1.0), 0, (&mut children, &mut remaining));
        self.group_fill = outer;
        if children.is_empty() {
            return None;
        }
        Some(InlineObject::Group { w, h, float, ch_w, ch_h, children, canvas: None, picture_fill: false })
    }

    /// A `wpc:wpc` Drawing Canvas (`w` × `h`, ECMA-376 Part 1 §20.4 and the Word 2010 canvas
    /// schema): its `wpc:bg` fill, `wpc:whole` outline and members, which sit in the canvas's
    /// own space (offsets from its top-left corner, unscaled). An empty canvas is kept.
    /// The canvas schema has no `a:xfrm` of its own (nor does the anchor), so a turned or
    /// flipped canvas keeps its turn in our `wpc:extLst` extension ([`CANVAS_SPIN_EXT`]).
    fn read_canvas(&mut self, sc: &mut StoryCtx, c: &El, rels: &Rels, w: f32, h: f32, mut float: Float) -> InlineObject {
        let spin_ext = c.child("wpc:extLst").and_then(|l| l.els().find(|e| e.name == "a:ext" && e.attr("uri") == Some(crate::CANVAS_SPIN_EXT)));
        float.set_spin(xfrm_spin(spin_ext));
        let solid = |e: Option<&El>| {
            e.and_then(|f| f.child("a:solidFill")).and_then(|f| f.child("a:srgbClr")).and_then(|c| c.attr("val")).and_then(Rgb::parse)
        };
        let ln = c.child("wpc:whole").and_then(|e| e.child("a:ln"));
        let style = wordcraft_doc::para::CanvasStyle {
            fill: own_fill(c.child("wpc:bg"), &self.doc.settings.theme_colors, None).flatten(),
            stroke: solid(ln),
            stroke_width: ln.and_then(|l| l.attr("w")).and_then(|v| measure(v, 12_700.0)).unwrap_or(0.0).clamp(0.0, 100.0),
        };
        let mut children = Vec::new();
        let mut remaining = wordcraft_doc::para::MAX_GROUP_CHILDREN;
        self.group_members(sc, c, rels, (0.0, 0.0, 1.0, 1.0), 0, (&mut children, &mut remaining));
        InlineObject::Group { w, h, float, ch_w: w.max(1.0), ch_h: h.max(1.0), children, canvas: Some(style), picture_fill: false }
    }

    /// The members of group `g` into `out`, mapped into the outermost group's space by `t`
    /// (x0, y0, sx, sy: outer = x0 + inner × sx), each with its own link. At most `remaining`
    /// are read, a budget shared with the linked groups nested in the outermost one.
    fn group_members(
        &mut self,
        sc: &mut StoryCtx,
        g: &El,
        rels: &Rels,
        t: (f32, f32, f32, f32),
        depth: usize,
        output: (&mut Vec<wordcraft_doc::para::GroupChild>, &mut usize),
    ) {
        let (out, remaining) = output;
        let (x0, y0, sx, sy) = t;
        for e in g.els() {
            if *remaining == 0 {
                return;
            }
            // Native ink (`w14:contentPart`), alone or with a picture fallback: kept whole, in its
            // place among the members. Ink that can't be kept gives way to its fallback.
            let (e, ink) = match e.name.as_str() {
                "w14:contentPart" => (e, self.ink_member(e, None, rels)),
                "mc:AlternateContent" => {
                    let choice = children_of_choice(e);
                    match choice.filter(|c| c.name == "mc:Choice").and_then(|c| c.els().next()).filter(|c| c.name == "w14:contentPart") {
                        Some(content) => match self.ink_member(content, Some(e), rels) {
                            Some(ink) => (content, Some(ink)),
                            None => match e.child("mc:Fallback").and_then(|f| f.els().next()) {
                                Some(c) => (c, None),
                                None => continue,
                            },
                        },
                        None => match choice.and_then(|c| c.els().next()) {
                            Some(c) => (c, None),
                            None => continue,
                        },
                    }
                }
                _ => (e, None),
            };
            let sppr = match e.name.as_str() {
                "wps:wsp" => e.child("wps:spPr"),
                "pic:pic" => e.child("pic:spPr"),
                "w14:contentPart" if ink.is_some() => Some(e),
                // A group inside a canvas is a whole `wpg:wgp`.
                "wpg:grpSp" | "wpg:wgp" => e.child("wpg:grpSpPr"),
                _ => continue,
            };
            if e.name == "wpg:grpSp" || e.name == "wpg:wgp" {
                self.group_member_group(sc, e, rels, t, depth, (&mut *out, &mut *remaining));
                continue;
            }
            let x = group_xfrm(sppr);
            let ((ox, oy), (ew, eh)) = (x.off, x.ext);
            let max = crate::units::MAX_LEN_PT;
            let fit = |v: f32, lo: f32| wordcraft_geom::finite(v).clamp(lo, max);
            let (w, h) = (fit(ew * sx, 0.0), fit(eh * sy, 0.0));
            let nv = match e.name.as_str() {
                "pic:pic" => e.child("pic:nvPicPr").and_then(|p| p.child("pic:cNvPr")),
                "w14:contentPart" => e.child("w14:nvContentPartPr").and_then(|p| p.child("w14:cNvPr")),
                _ => e.child("wps:cNvPr"),
            };
            let link = self.member_link(nv, rels);
            let (alt, meta) = nv_alt(nv);
            let float = Float { alt: meta, hidden: nv.is_some_and(|p| on_off_attr(p, "hidden")), ..Float::default() };
            let obj = if let Some((source, preview)) = ink {
                let mut float = float;
                float.set_spin(xfrm_spin(e.child("w14:xfrm")));
                // As drawing-level ink: its fallback picture, else the missing-picture box.
                let items = vec![GraphicItem::Image { rect: [0.0, 0.0, w, h], media: preview.unwrap_or_default(), crop: [0.0; 4] }];
                let graphic = Arc::new(Graphic { kind: GraphicKind::Ink, items, w, h, source: Some(source), ..Default::default() });
                Some(InlineObject::Graphic { w, h, alt: alt.clone(), float, graphic })
            } else if e.name == "pic:pic" {
                self.read_pic(e, rels, w, h, alt.clone(), float)
            } else {
                let mut o = self.read_wsp(sc, e, rels, w, h, float);
                self.set_shape_id(&mut o, e.child("wps:cNvPr").and_then(|p| p.attr("id")));
                Some(o)
            };
            let obj = obj.map(|mut o| {
                o.set_alt_text(&alt);
                o
            });
            if let Some(obj) = obj {
                *remaining -= 1;
                out.push(wordcraft_doc::para::GroupChild { x: fit(x0 + ox * sx, -max), y: fit(y0 + oy * sy, -max), obj, link });
            }
        }
    }

    /// A group `e` inside a group, placed by `t` as [`Self::group_members`] places members. One
    /// without a link of its own is flattened into the group it sits in; a linked one stays a
    /// group, with its members in its own box's space, so its link stays its own. It takes its
    /// members from the same `remaining` budget, and gives its own place back when none of
    /// them can be shown.
    fn group_member_group(
        &mut self,
        sc: &mut StoryCtx,
        e: &El,
        rels: &Rels,
        t: (f32, f32, f32, f32),
        depth: usize,
        output: (&mut Vec<wordcraft_doc::para::GroupChild>, &mut usize),
    ) {
        if depth >= 8 {
            return;
        }
        let (out, remaining) = output;
        let (x0, y0, sx, sy) = t;
        let sppr = e.child("wpg:grpSpPr");
        let x = group_xfrm(sppr);
        let ((ox, oy), (ew, eh)) = (x.off, x.ext);
        // Its members' space maps onto its own box.
        let (cox, coy) = x.ch_off.unwrap_or((0.0, 0.0));
        let (cw, ch) = x.ch_ext.filter(|(cw, ch)| *cw > 0.0 && *ch > 0.0).unwrap_or((ew.max(1.0), eh.max(1.0)));
        let nv = e.child("wpg:cNvPr");
        let link = self.member_link(nv, rels);
        // Its own fill, for its members' `a:grpFill` (#1500).
        // One without a fill of its own passes its group's on.
        let own = own_fill(sppr, &self.doc.settings.theme_colors, self.group_fill.as_ref()).unwrap_or_else(|| self.group_fill.clone());
        let outer = std::mem::replace(&mut self.group_fill, own);
        match link {
            None => {
                let (kx, ky) = (ew / cw, eh / ch);
                let nt = (x0 + (ox - cox * kx) * sx, y0 + (oy - coy * ky) * sy, sx * kx, sy * ky);
                self.group_members(sc, e, rels, nt, depth + 1, (out, remaining));
            }
            Some(link) => {
                *remaining -= 1;
                let max = crate::units::MAX_LEN_PT;
                let fit = |v: f32, lo: f32| wordcraft_geom::finite(v).clamp(lo, max);
                let (w, h) = (fit(ew * sx, 0.0), fit(eh * sy, 0.0));
                // Members are kept in the group's shown size: scaling before clamping keeps a
                // member with a large offset in a large coordinate space in its place.
                let (kx, ky) = (w / cw, h / ch);
                let mut children = Vec::new();
                self.group_members(sc, e, rels, (-cox * kx, -coy * ky, kx, ky), depth + 1, (&mut children, &mut *remaining));
                if children.is_empty() {
                    *remaining += 1;
                } else {
                    let (alt, meta) = nv_alt(nv);
                    let mut float = Float { alt: meta, hidden: nv.is_some_and(|p| on_off_attr(p, "hidden")), ..Float::default() };
                    float.set_spin(xfrm_spin(sppr));
                    let mut obj = InlineObject::Group { w, h, float, ch_w: w, ch_h: h, children, canvas: None, picture_fill: false };
                    obj.set_alt_text(&alt);
                    out.push(wordcraft_doc::para::GroupChild { x: fit(x0 + ox * sx, -max), y: fit(y0 + oy * sy, -max), obj, link: Some(link) });
                }
            }
        }
        self.group_fill = outer;
    }

    /// Build a shape from `wps:wsp`, using frame dimensions `w` and `h` in points and the caller's
    /// placement. Reads geometry, paint, effects and connector ends, and creates a text-box story
    /// when present within the nesting limit. Explicit outline caps are preserved; missing or
    /// unknown caps use flat ends, without resolving theme-inherited caps.
    fn read_wsp(&mut self, sc: &mut StoryCtx, wsp: &El, rels: &Rels, w: f32, h: f32, mut float: Float) -> InlineObject {
        let sppr = wsp.child("wps:spPr");
        float.set_spin(xfrm_spin(sppr));
        let prst = sppr.and_then(|s| s.child("a:prstGeom")).and_then(|g| g.attr("prst")).unwrap_or("rect");
        let txbx = wsp.child("wps:txbx").and_then(|t| t.child("w:txbxContent"));
        let mut kind = preset_kind(prst);
        let is_tb = wsp.child("wps:cNvSpPr").and_then(|c| c.attr("txBox")).is_some_and(|v| v == "1" || v == "true");
        if is_tb || (txbx.is_some() && kind == ShapeKind::Rectangle) {
            kind = ShapeKind::TextBox;
        }
        // Explicit paint, else the theme's through the style references (#611).
        let paint = shape_paint(sppr, wsp.child("wps:style"), &self.doc.settings.theme_colors, &self.theme_fills, self.group_fill.as_ref());
        let (stroke, stroke_width) = (paint.stroke, paint.stroke_width);
        let fill = if kind.is_open() { None } else { paint.fill };
        let ln = sppr.and_then(|s| s.child("a:ln"));
        let mut effects = sppr.and_then(|s| s.child("a:effectLst")).map(effect_list).unwrap_or_default();
        effects.bevel = sppr.and_then(|s| s.child("a:sp3d")).and_then(top_bevel);
        // All-default 3-D (a bevel's required `a:scene3d`, for one) is no 3-D setting.
        effects.three_d = sppr.and_then(shape_3d).map(Shape3d::sanitized).filter(|d| *d != Shape3d::default());
        let effects = effects.sanitized();
        let story = match txbx {
            Some(t) if sc.story_depth < MAX_STORY_DEPTH => Some(self.read_textbox(sc, t, rels)),
            _ => None,
        };
        // A box continuing another's text (Create Link): its own, empty story, linked up once the
        // whole document is read.
        let linked = wsp.child("wps:linkedTxbx").filter(|_| txbx.is_none());
        let story = match linked {
            Some(l) => {
                kind = ShapeKind::TextBox;
                let id = l.attr("id").and_then(|v| v.trim().parse::<u32>().ok());
                let seq = l.attr("seq").and_then(|v| v.trim().parse::<u32>().ok());
                match (id, seq) {
                    (Some(id), Some(seq)) if seq > 0 => {
                        let part = self.doc.add_part(PartKind::TextBox, Blocks::new());
                        self.txbx_links.push((id, seq, part));
                        Some(part)
                    }
                    _ => story,
                }
            }
            None => {
                if let (Some(part), Some(id)) = (story, wsp.child("wps:txbx").and_then(|t| t.attr("id")).and_then(|v| v.trim().parse::<u32>().ok())) {
                    self.txbx_links.push((id, 0, part));
                }
                story
            }
        };
        // Text direction and alignment (`wps:bodyPr`).
        if let (Some(id), Some(bp)) = (story, wsp.child("wps:bodyPr"))
            && let Some(part) = self.doc.parts.get_mut(&id)
        {
            if let Some(v) = bp.attr("vert") {
                part.body.vert = wordcraft_doc::props::TextVert::from_ooxml(v);
            }
            if let Some(a) = bp.attr("anchor") {
                part.body.anchor = wordcraft_doc::props::valign_from_anchor(a);
            }
            part.body.upright = on_off_attr(bp, "upright");
            // Internal margins, each defaulting to Word's (#743).
            let mut inset = wordcraft_doc::TEXT_BOX_INSET;
            for (slot, n) in inset.iter_mut().zip(["lIns", "tIns", "rIns", "bIns"]) {
                if let Some(v) = bp.attr(n).and_then(int) {
                    *slot = u32::try_from(v.clamp(0, i64::from(wordcraft_doc::MAX_TEXT_BOX_INSET))).unwrap_or(0);
                }
            }
            part.body.inset = (inset != wordcraft_doc::TEXT_BOX_INSET).then_some(inset);
            part.body.auto_fit = bp.child("a:spAutoFit").is_some();
            part.body.no_wrap = bp.attr("wrap") == Some("none");
        }
        // The shape style's text colour (`a:fontRef`, often `lt1`: white on the accent fill).
        if let Some(id) = story
            && let Some(c) = wsp.child("wps:style").and_then(|s| s.child("a:fontRef"))
            && let Some(rgb) = crate::read::drawing_color::color(c, &self.doc.settings.theme_colors)
            && let Some(part) = self.doc.parts.get_mut(&id)
        {
            part.body.auto_color = Some(rgb);
        }
        let mut extra = ShapeExtra {
            dash: crate::read::shape_style::line_dash(ln),
            cap: wordcraft_doc::connector::LineCap::from_ooxml(ln.and_then(|e| e.attr("cap")).unwrap_or("flat")),
            outline_fill: paint.outline_fill,
            ..ShapeExtra::default()
        };
        // A rounded rectangle's own corner (`adj`, ECMA-376 §20.1.10.56); other presets drawn as
        // rounded rectangles keep the default.
        if prst == "roundRect" {
            extra.corner = sppr
                .and_then(|s| s.child("a:prstGeom"))
                .and_then(|g| preset_adj(g, "adj"))
                .and_then(|v| u32::try_from(v.clamp(0, i64::from(wordcraft_doc::connector::MAX_CORNER))).ok());
        }
        // A can's or cube's depth (`adj`): kept as read, each drawing limits it to its own range.
        if matches!(prst, "can" | "cube") {
            extra.corner =
                sppr.and_then(|s| s.child("a:prstGeom")).and_then(|g| preset_adj(g, "adj")).and_then(|v| u32::try_from(v.clamp(0, 10_000_000)).ok());
        }
        // An elbow's or curve's preset and adjust values: Word routes connectors around shapes
        // with `bentConnector4`, adjust values outside 0..100000 and so on, and they were drawn
        // as the elbow through the middle and saved as `bentConnector3`.
        if let Some(n) = prst
            .strip_prefix("bentConnector")
            .or_else(|| prst.strip_prefix("curvedConnector"))
            .and_then(|n| n.parse::<u8>().ok())
            .filter(|n| (2..=5).contains(n))
        {
            let g = sppr.and_then(|s| s.child("a:prstGeom"));
            let adj = (1..=3).map(|k| g.and_then(|g| preset_adj(g, &format!("adj{k}")).or_else(|| if k == 1 { preset_adj(g, "adj") } else { None })));
            extra.connector = wordcraft_doc::connector::ConnectorGeom::new(n, adj).map(Box::new);
        }
        // Arrowheads: any end type but `none` (ECMA-376 §20.1.10.33) is drawn as a triangle of its
        // width and length.
        let arrow = |tag: &str| {
            let e = ln.and_then(|l| l.child(tag))?;
            let kind = e.attr("type").filter(|t| *t != "none")?;
            let size = |name: &str| wordcraft_doc::connector::ArrowSize::from_ooxml(e.attr(name).unwrap_or("med"));
            Some(wordcraft_doc::connector::ArrowStyle {
                kind: wordcraft_doc::connector::ArrowKind::from_ooxml(kind),
                width: size("w"),
                length: size("len"),
            })
        };
        if let Some(style) = arrow("a:headEnd") {
            extra.arrow_start = true;
            extra.start_style = style;
        }
        if let Some(style) = arrow("a:tailEnd") {
            extra.arrow_end = true;
            extra.end_style = style;
        }
        // A connector's glued ends (ECMA-376 §20.1.2.2.36, §20.1.2.2.13).
        if let Some(cn) = wsp.child("wps:cNvCnPr") {
            let end = |tag: &str| {
                let e = cn.child(tag)?;
                let id = e.attr("id").and_then(u32_of).filter(|v| *v != 0)?;
                let site = e.attr("idx").and_then(u32_of).unwrap_or(0).min(wordcraft_doc::connector::MAX_SITE);
                Some(ConnEnd { id, site })
            };
            extra.start = end("a:stCxn");
            extra.end = end("a:endCxn");
            self.glued.extend(extra.start.iter().chain(extra.end.iter()).map(|e| e.id));
        }
        extra.warp = wsp.child("wps:bodyPr").and_then(|b| b.child("a:prstTxWarp")).and_then(text_warp);
        // A picture fill (ECMA-376 §20.1.8.14), stretched over the box, or tiled (`a:tile`).
        // A picture that isn't in the package is no fill.
        if !kind.is_open() {
            let blip_fill = sppr.and_then(|s| s.child("a:blipFill"));
            extra.picture = blip_fill.and_then(|f| f.child("a:blip")).and_then(|b| b.attr("r:embed")).and_then(|id| self.media_for(rels, id));
            extra.picture_tile = extra.picture.is_some() && blip_fill.is_some_and(|f| f.child("a:tile").is_some());
        }
        // A freeform: its custom geometry (#743: in a group too).
        let freeform = sppr.and_then(|s| crate::read::freeform::cust_geom(s, w, h)).map(|mut f| {
            f.alpha = crate::read::freeform::line_alpha(ln);
            kind = ShapeKind::Freeform;
            Arc::new(f)
        });
        // Where its text goes (#6819): its text rectangle, or none at all.
        if freeform.is_some() {
            extra.text_rect = sppr.and_then(crate::read::freeform::text_rect);
        }
        InlineObject::Shape { kind, w, h, fill, stroke, stroke_width, float, story, freeform, effects, extra }
    }

    /// Keep drawing id `id` on a shape read from a file (see [`Reader::glued`]).
    fn set_shape_id(&mut self, obj: &mut InlineObject, id: Option<&str>) {
        if let InlineObject::Shape { extra, .. } = obj
            && let Some(id) = id.and_then(u32_of).filter(|v| *v != 0)
        {
            extra.id = id;
            self.shape_ids = true;
        }
    }

    pub(super) fn read_textbox(&mut self, sc: &StoryCtx, content: &El, rels: &Rels) -> u32 {
        let mut inner = StoryCtx { story_depth: sc.story_depth + 1, ..Default::default() };
        let mut blocks = Blocks::new();
        // Shapes in the text aren't members of a group the box may be in.
        let group = self.group_fill.take();
        self.read_blocks(&mut inner, content, rels, &mut blocks, self.chunks.depth);
        self.group_fill = group;
        self.flush_pending(&mut inner, &mut blocks);
        self.doc.add_part(PartKind::TextBox, blocks)
    }
}

/// The first `mc:Choice` of an `mc:AlternateContent` a reader would take, when it is one or comes
/// before it: one the reader understands (`children_of_choice` reads it unless it's kept) or one
/// holding an Office 2016 chart or a 3D model.
fn kept_choice(ac: &El) -> Option<&El> {
    let keepable = |c: &El| c.attr("Requires").unwrap_or("").split_whitespace().all(|p| p != "?");
    ac.children("mc:Choice").find(|c| choice_understood(c) || (keepable(c) && kept_choice_kind(c).is_some()))
}

/// What a `mc:Choice` kept opaque holds: an Office 2016 chart or a 3D model.
fn kept_choice_kind(c: &El) -> Option<GraphicKind> {
    kept_kind(c.child("w:drawing").and_then(|d| d.find("a:graphicData"))?)
}

/// What an `a:graphicData` kept opaque holds: an Office 2016 chart or a 3D model.
fn kept_kind(gd: &El) -> Option<GraphicKind> {
    if gd.attr("uri") == Some(CHARTEX_URI) {
        Some(GraphicKind::Chart)
    } else if gd.child("am3d:model3d").is_some() {
        Some(GraphicKind::Model3d)
    } else {
        None
    }
}

/// The alternative text of a `wp:docPr`, `pic:cNvPr` or `wps:cNvPr` (ECMA-376
/// `CT_NonVisualDrawingProps`): the description (the title when there is none, as before), and
/// the title and decorative mark (the `adec:decorative` extension of [MS-ODRAWXML]).
fn nv_alt(p: Option<&El>) -> (String, AltText) {
    let Some(p) = p else { return Default::default() };
    let title = cap_alt(p.attr("title").unwrap_or(""));
    let descr = p.attr("descr").filter(|s| !s.is_empty()).map(cap_alt).unwrap_or_else(|| title.clone());
    let decorative = p
        .child("a:extLst")
        .into_iter()
        .flat_map(|l| l.children("a:ext"))
        .filter(|x| x.attr("uri").is_some_and(|u| u.eq_ignore_ascii_case(crate::xml::DECORATIVE_EXT)))
        .flat_map(|x| x.els())
        .any(|d| d.local() == "decorative" && on_off_attr(d, "val"));
    (descr, AltText { text: String::new(), title, decorative })
}

/// Whether a group's `wp:docPr` carries our mark of a VML shape filled with a picture: an
/// `a:ext` of URI [`crate::PICTURE_FILL_EXT`] in its `a:extLst` (names and descriptions play no
/// part).
fn picture_fill_mark(p: Option<&El>) -> bool {
    p.and_then(|p| p.child("a:extLst")).is_some_and(|l| l.children("a:ext").any(|x| x.attr("uri") == Some(crate::PICTURE_FILL_EXT)))
}

fn anchor_float(c: &El) -> Float {
    // `relativeHeight`: the stacking order Word draws floating objects in (higher on top), which
    // need not be their order in the file.
    let z = c.attr("relativeHeight").and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(0);
    let mut f = Float { wrap: Wrap::Square, z, ..Float::default() };
    let behind = on_off_attr(c, "behindDoc");
    // Word wraps a position relative to the page's size (`wp14:pctPosVOffset`) in
    // `mc:AlternateContent`; its Fallback gives the same position as an offset (#743).
    let kids = c.els().flat_map(|k| match k.name.as_str() {
        "mc:AlternateContent" => k.child("mc:Fallback").map(|f| f.els().collect()).unwrap_or_default(),
        _ => vec![k],
    });
    for k in kids {
        match k.name.as_str() {
            "wp:wrapSquare" => {
                f.wrap = Wrap::Square;
                f.wrap_text = k.attr("wrapText").and_then(WrapText::from_ooxml).unwrap_or_default();
            }
            "wp:wrapTight" | "wp:wrapThrough" => {
                f.wrap = if k.name == "wp:wrapTight" { Wrap::Tight } else { Wrap::Through };
                f.wrap_text = k.attr("wrapText").and_then(WrapText::from_ooxml).unwrap_or_default();
                f.wrap_polygon = k.child("wp:wrapPolygon").and_then(wrap_polygon).map(Arc::new);
            }
            "wp:wrapTopAndBottom" => f.wrap = Wrap::TopAndBottom,
            "wp:wrapNone" => f.wrap = if behind { Wrap::BehindText } else { Wrap::InFrontOfText },
            "wp:positionH" | "wp:positionV" => {
                let horiz = k.name == "wp:positionH";
                let rel = match (k.attr("relativeFrom").unwrap_or(""), horiz) {
                    ("page", _) => Anchor::Page,
                    ("margin", _) => Anchor::Margin,
                    ("leftMargin", true) => Anchor::LeftMargin,
                    ("rightMargin", true) => Anchor::RightMargin,
                    ("insideMargin", _) => Anchor::InsideMargin,
                    ("outsideMargin", _) => Anchor::OutsideMargin,
                    ("character", true) => Anchor::Character,
                    ("topMargin", false) => Anchor::TopMargin,
                    ("bottomMargin", false) => Anchor::BottomMargin,
                    ("line", false) => Anchor::Line,
                    ("paragraph", false) => Anchor::Paragraph,
                    (_, true) => Anchor::Column,
                    (_, false) => Anchor::Paragraph,
                };
                let align = k.child("wp:align").and_then(|a| FloatAlign::from_ooxml(a.text().trim()));
                let off = k.child("wp:posOffset").and_then(|o| measure(&o.text(), 12_700.0)).unwrap_or(0.0);
                if horiz {
                    f.h_rel = rel;
                    f.h_align = align;
                    f.x = off;
                } else {
                    f.v_rel = rel;
                    f.v_align = align;
                    f.y = off;
                }
            }
            _ => {}
        }
    }
    (f.rel_w, f.rel_h) = relative_size(c);
    let dist = |n: &str| c.attr(n).and_then(|v| measure(v, 12_700.0)).unwrap_or(0.0).clamp(0.0, 1584.0);
    f.dist = dist("distL").max(dist("distR"));
    f.dist_top = dist("distT");
    f.dist_bottom = dist("distB");
    // Required by the schema; a file leaving it out lays out in the cell, as before.
    f.outside_cell = !on_off_attr(c, "layoutInCell") && c.attr("layoutInCell").is_some();
    // Lock anchor and Allow overlap (§20.4.2.3), also required; left out: not locked, may overlap.
    f.lock_anchor = on_off_attr(c, "locked");
    f.no_overlap = c.attr("allowOverlap").is_some() && !on_off_attr(c, "allowOverlap");
    f
}

/// A `wp:anchor`'s relative width and height (`wp14:sizeRelH`, `wp14:sizeRelV`, Office Drawing
/// Extensions), also inside an `mc:AlternateContent` Choice (its Fallback holds the absolute size).
fn relative_size(c: &El) -> (Option<RelSize>, Option<RelSize>) {
    let kids = c.els().flat_map(|k| match k.name.as_str() {
        "mc:AlternateContent" => k.children("mc:Choice").filter(|ch| choice_understood(ch)).flat_map(|ch| ch.els()).collect(),
        _ => vec![k],
    });
    let (mut rw, mut rh) = (None, None);
    for k in kids {
        let (slot, pct, horiz) = match k.name.as_str() {
            "wp14:sizeRelH" => (&mut rw, "wp14:pctWidth", true),
            "wp14:sizeRelV" => (&mut rh, "wp14:pctHeight", false),
            _ => continue,
        };
        let from = k.attr("relativeFrom").unwrap_or("");
        *slot = k.child(pct).and_then(|p| RelSize::from_ooxml(from, &p.text(), horiz));
    }
    (rw, rh)
}

/// A `wp:wrapPolygon`: `wp:start`, then the `wp:lineTo` points (ECMA-376 Part 1, §20.4.2.16).
fn wrap_polygon(e: &El) -> Option<wordcraft_doc::wrap::WrapPolygon> {
    let pts = e
        .els()
        .filter(|k| k.name == "wp:start" || k.name == "wp:lineTo")
        .take(wordcraft_doc::wrap::MAX_WRAP_POINTS + 1)
        .filter_map(|k| Some((int(k.attr("x")?)?, int(k.attr("y")?)?)));
    let mut pts: Vec<(i64, i64)> = pts.collect();
    // The last point usually repeats the start to close the polygon.
    if pts.len() > 3 && pts.first() == pts.last() {
        pts.pop();
    }
    let edited = on_off_attr(e, "edited");
    // An unedited polygon round the whole frame says nothing the object doesn't (it's what we
    // write when there's no outline): keep deriving the outline.
    let s = i64::from(wordcraft_doc::wrap::WRAP_SPACE);
    let mut corners = pts.clone();
    corners.sort_unstable();
    if !edited && corners == [(0, 0), (0, s), (s, 0), (s, s)] {
        return None;
    }
    wordcraft_doc::wrap::WrapPolygon::new(edited, pts)
}

/// What a graphic's items cost to keep and draw: one per item, plus one per path segment.
fn graphic_work(items: &[GraphicItem]) -> usize {
    items.iter().map(|it| if let GraphicItem::Path { segs, .. } = it { segs.len() + 1 } else { 1 }).sum()
}

/// A shape's `a:effectLst` (ECMA-376 Part 1 §20.1.8.26): its outer shadow, glow and soft edges.
/// Other effects are dropped.
/// A preset text warp (`a:prstTxWarp`, ECMA-376 §20.1.9.19) and its adjust values
/// (`a:avLst/a:gd` with `fmla="val N"`). Unknown presets are dropped.
fn text_warp(e: &El) -> Option<TextWarp> {
    let mut w = TextWarp::new(e.attr("prst")?)?;
    for gd in e.child("a:avLst").into_iter().flat_map(|l| l.children("a:gd")) {
        let (Some(name), Some(f)) = (gd.attr("name"), gd.attr("fmla")) else { continue };
        if let Some(v) = f.trim().strip_prefix("val").and_then(|v| v.trim().parse::<i64>().ok()) {
            w.set_adj(name, v);
        }
    }
    Some(w)
}

/// A preset geometry's adjust value `name` (`a:avLst/a:gd` with `fmla="val N"`).
fn preset_adj(geom: &El, name: &str) -> Option<i64> {
    let gd = geom.child("a:avLst")?.children("a:gd").find(|g| g.attr("name") == Some(name))?;
    gd.attr("fmla")?.trim().strip_prefix("val")?.trim().parse::<i64>().ok()
}

fn effect_list(l: &El) -> ShapeEffects {
    let pt = |e: &El, n: &str| e.attr(n).and_then(|v| measure(v, 12_700.0)).unwrap_or(0.0);
    let shadow = l.child("a:outerShdw").map(|e| {
        let (color, transparency) = effect_color(e);
        // `dir`: 60000ths of a degree, clockwise.
        let angle = e.attr("dir").and_then(int).map(|v| (v.rem_euclid(21_600_000) as f32) / 60_000.0).unwrap_or(0.0);
        // `rotWithShape` is true unless it says otherwise (ECMA-376 §20.1.8.49).
        let rot_with_shape = e.attr("rotWithShape").is_none_or(|v| !matches!(v, "0" | "false" | "off"));
        // `sx`, `sy`: 1000ths of a percent; `kx`, `ky`: 60000ths of a degree; `algn` absent = `b`.
        let num = |n: &str, scale: f32, dflt: f32| e.attr(n).and_then(int).map(|v| v as f32 / scale).unwrap_or(dflt);
        let file_align = e.attr("algn").map_or(Some(ShadowAlign::Bottom), ShadowAlign::from_ooxml);
        let s = Shadow {
            color: color.unwrap_or(Rgb::BLACK),
            transparency,
            blur: pt(e, "blurRad"),
            distance: pt(e, "dist"),
            angle,
            rot_with_shape,
            scale_x: num("sx", 1000.0, 100.0),
            scale_y: num("sy", 1000.0, 100.0),
            skew_x: num("kx", 60_000.0, 0.0),
            skew_y: num("ky", 60_000.0, 0.0),
            align: None,
        }
        .sanitized();
        // Keep the anchor only when it isn't the one the writer derives, so a shadow made here
        // reopens equal.
        let (dx, dy) = s.offset();
        let align = file_align.filter(|a| *a != ShadowAlign::derived(dx, dy));
        Shadow { align, ..s }
    });
    let glow = l.child("a:glow").map(|e| {
        let (color, transparency) = effect_color(e);
        Glow { color: color.unwrap_or(Glow::default().color), size: pt(e, "rad"), transparency }
    });
    let soft_edge = l.child("a:softEdge").map(|e| pt(e, "rad"));
    // `a:innerShdw` (§20.1.8.40): `blurRad`, `dist` and `dir` all default to 0.
    let inner_shadow = l.child("a:innerShdw").map(|e| {
        let (color, transparency) = effect_color(e);
        let angle = e.attr("dir").and_then(int).map(|v| (v.rem_euclid(21_600_000) as f32) / 60_000.0).unwrap_or(0.0);
        InnerShadow { color: color.unwrap_or(Rgb::BLACK), transparency, blur: pt(e, "blurRad"), distance: pt(e, "dist"), angle }
    });
    // `a:reflection` (§20.1.8.50): absent `stA` and `endPos` are 100%.
    let reflection = l.child("a:reflection").map(|e| {
        let pct = |n: &str| e.attr(n).and_then(int).map(|v| v as f32 / 1000.0).unwrap_or(100.0);
        Reflection { transparency: 100.0 - pct("stA"), size: pct("endPos"), distance: pt(e, "dist"), blur: pt(e, "blurRad") }
    });
    ShapeEffects { shadow, glow, soft_edge, inner_shadow, reflection, ..Default::default() }.sanitized()
}

/// A shape's top bevel (`a:sp3d/a:bevelT`, ECMA-376 §20.1.5.12, §20.1.5.3): `w` and `h` default
/// to 76200 EMU (6 pt), `prst` to circle (also for a value not in the gallery).
fn top_bevel(sp3d: &El) -> Option<Bevel> {
    bevel(sp3d.child("a:bevelT")?)
}

/// A bevel (`a:bevelT`, `a:bevelB`, ECMA-376 §20.1.5.3).
fn bevel(b: &El) -> Option<Bevel> {
    let len = |n: &str| b.attr(n).and_then(|v| measure(v, 12_700.0)).unwrap_or(6.0);
    let preset = b.attr("prst").and_then(BevelPreset::from_id).unwrap_or_default();
    Some(Bevel { preset, width: len("w"), height: len("h") }.sanitized())
}

/// A shape's 3-D Format and 3-D Rotation beyond the top bevel (`a:scene3d`, `a:sp3d`, ECMA-376
/// §20.1.4.1.26, §20.1.5.12); `None` without either. An unknown preset is the schema default
/// and a value that doesn't parse is left out.
fn shape_3d(sppr: &El) -> Option<Shape3d> {
    let scene = sppr.child("a:scene3d");
    let sp3d = sppr.child("a:sp3d");
    if scene.is_none() && sp3d.is_none() {
        return None;
    }
    let angle = |e: &El, n: &str| e.attr(n).and_then(int).map(|v| v.clamp(0, i64::from(FULL_TURN) - 1) as u32);
    let rot = |e: &El| {
        e.child("a:rot").map(|r| Rotation3d {
            lat: angle(r, "lat").unwrap_or(0),
            lon: angle(r, "lon").unwrap_or(0),
            rev: angle(r, "rev").unwrap_or(0),
        })
    };
    let mut d = Shape3d::default();
    if let Some(c) = scene.and_then(|s| s.child("a:camera")) {
        d.camera = Camera3d {
            preset: c.attr("prst").and_then(CameraPreset::from_id).unwrap_or_default(),
            fov: c.attr("fov").and_then(int).map(|v| v.clamp(0, i64::from(MAX_FOV)) as u32),
            zoom: c.attr("zoom").and_then(int).map(|v| v.clamp(0, i64::from(i32::MAX)) as u32),
            rot: rot(c),
        };
    }
    if let Some(l) = scene.and_then(|s| s.child("a:lightRig")) {
        d.light = LightRig3d {
            rig: l.attr("rig").and_then(LightRigType::from_id).unwrap_or_default(),
            dir: l.attr("dir").and_then(LightDirection::from_id).unwrap_or_default(),
            rot: rot(l),
        };
    }
    if let Some(s) = sp3d {
        let len = |n: &str| s.attr(n).and_then(|v| measure(v, 12_700.0)).unwrap_or(0.0);
        d.z = len("z");
        d.depth = len("extrusionH");
        d.contour = len("contourW");
        d.material = s.attr("prstMaterial").and_then(Material::from_id).unwrap_or_default();
        d.bottom_bevel = s.child("a:bevelB").and_then(bevel);
        d.depth_color = s.child("a:extrusionClr").and_then(|e| effect_color(e).0);
        d.contour_color = s.child("a:contourClr").and_then(|e| effect_color(e).0);
    }
    Some(d.sanitized())
}

/// The colour inside an effect (`a:srgbClr`, `a:prstClr`, `a:sysClr`; theme colours aren't
/// resolved here) and its transparency, percent (from `a:alpha`, opaque when absent).
fn effect_color(e: &El) -> (Option<Rgb>, f32) {
    let Some(c) = e.els().find(|c| matches!(c.name.as_str(), "a:srgbClr" | "a:prstClr" | "a:sysClr" | "a:schemeClr" | "a:scrgbClr" | "a:hslClr"))
    else {
        return (None, 0.0);
    };
    let rgb = match c.name.as_str() {
        "a:srgbClr" => c.attr("val").and_then(Rgb::parse),
        "a:sysClr" => c.attr("lastClr").and_then(Rgb::parse),
        "a:prstClr" => match c.attr("val").unwrap_or("") {
            "black" => Some(Rgb::BLACK),
            "white" => Some(Rgb::WHITE),
            "gray" | "grey" => Some(Rgb(0x80, 0x80, 0x80)),
            _ => None,
        },
        _ => None,
    };
    // `a:alpha`: opacity in 1000ths of a percent.
    let opacity = c.child("a:alpha").and_then(|a| a.attr("val")).and_then(int).map(|v| v.clamp(0, 100_000) as f32 / 1000.0).unwrap_or(100.0);
    (rgb, 100.0 - opacity)
}

/// A DrawingML `a:xfrm` (ECMA-376 §20.1.7.5/6) in points: offset, extent and, for a group, its
/// members' offset and extent.
struct Xfrm {
    off: (f32, f32),
    ext: (f32, f32),
    ch_off: Option<(f32, f32)>,
    ch_ext: Option<(f32, f32)>,
}

/// The rotation and flips of the `a:xfrm` in shape properties `sppr` (ECMA-376 §20.1.7.6:
/// `rot` in 60000ths of a degree, clockwise; `flipH`, `flipV`). None when missing or junk.
fn xfrm_spin(sppr: Option<&El>) -> wordcraft_geom::Spin {
    let Some(x) = sppr.and_then(|s| if matches!(s.name.as_str(), "a:xfrm" | "w14:xfrm") { Some(s) } else { s.child("a:xfrm") }) else {
        return wordcraft_geom::Spin::default();
    };
    let rot = x.attr("rot").and_then(int).map(|v| v.rem_euclid(21_600_000) as f32 / 60_000.0).unwrap_or(0.0);
    wordcraft_geom::Spin::new(rot, on_off_attr(x, "flipH"), on_off_attr(x, "flipV"))
}

/// The `a:xfrm` in shape properties `sppr` (zeros when missing).
fn group_xfrm(sppr: Option<&El>) -> Xfrm {
    // A content part (native ink) has its own `w14:xfrm`.
    let x = sppr.and_then(|s| s.child("a:xfrm").or_else(|| s.child("w14:xfrm")));
    let pair = |name: &str, a: &str, b: &str, lim: f32| {
        let e = x.and_then(|x| x.child(name))?;
        let v = |n: &str| e.attr(n).and_then(|v| measure(v, 12_700.0)).map(|v| v.clamp(-lim, lim)).unwrap_or(0.0);
        Some((v(a), v(b)))
    };
    let max = crate::units::MAX_LEN_PT;
    let pos = |p: Option<(f32, f32)>| p.map(|(a, b)| (a.max(0.0), b.max(0.0)));
    Xfrm {
        off: pair("a:off", "x", "y", max).unwrap_or((0.0, 0.0)),
        ext: pos(pair("a:ext", "cx", "cy", max)).unwrap_or((0.0, 0.0)),
        ch_off: pair("a:chOff", "x", "y", max),
        ch_ext: pos(pair("a:chExt", "cx", "cy", max)),
    }
}

/// A drawing's `wp:docPr/@name`, capped like alt text. A default name, a kind followed by the
/// drawing's own id ("Picture 3" with `id="3"`, as Word and our writer generate), isn't kept:
/// the Selection Pane shows a default anyway, and the writer generates it again on save.
fn docpr_name(p: &El) -> String {
    let name = p.attr("name").unwrap_or_default().trim();
    let generated = p
        .attr("id")
        .and_then(|id| name.strip_suffix(id))
        .and_then(|kind| kind.strip_suffix(' '))
        .is_some_and(|kind| !kind.is_empty() && kind.chars().all(|c| c.is_ascii_alphabetic() || c == ' '));
    if generated { String::new() } else { cap_alt(name) }
}
