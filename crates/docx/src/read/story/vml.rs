use super::drawing::DrawingLink;
use super::{
    Anchor, Arc, CharProps, El, Float, FloatAlign, InlineObject, MAX_STORY_DEPTH, MAX_VML_GROUP_DEPTH, Paragraph, PartKind, Reader, Rels, Rgb,
    ShapeExtra, ShapeKind, StoryCtx, TextColor, TextWarp, Wrap, int, measure, para_block, vml_color, vml_fill, vml_fraction, vml_preset_kind,
};

#[derive(Clone, Copy)]
struct VmlGroupSpace {
    origin: (f32, f32),
    scale: (f32, f32),
    depth: usize,
}

/// The hyperlink templates of one picture: each `v:shapetype`'s `href` (ECMA-376 Part 4,
/// VML), by its `id`, whether written beside the drawings or inside a group. Built once per
/// picture so a shape naming a missing template doesn't search the picture again. The first
/// shapetype with an id wins.
struct VmlLinks<'a> {
    pict: &'a El,
    templates: std::collections::HashMap<&'a str, Option<&'a str>>,
    /// Whether group members keep their own links (a preview read for its picture alone doesn't).
    member_links: bool,
}

impl<'a> VmlLinks<'a> {
    fn new(pict: &'a El, member_links: bool) -> Self {
        let mut links = Self { pict, templates: Default::default(), member_links };
        links.templates_in(pict);
        for group in pict.els().filter(|e| e.name == "v:group") {
            links.group(group, 0);
        }
        links
    }

    fn templates_in(&mut self, parent: &'a El) {
        for shapetype in parent.els().filter(|e| e.name == "v:shapetype") {
            if let Some(id) = shapetype.attr("id") {
                self.templates.entry(id).or_insert_with(|| shapetype.attr("href"));
            }
        }
    }

    fn group(&mut self, group: &'a El, depth: usize) {
        self.templates_in(group);
        if depth < MAX_VML_GROUP_DEPTH {
            for nested in group.els().filter(|e| e.name == "v:group") {
                self.group(nested, depth + 1);
            }
        }
    }

    /// The link of VML element `shape`: its own `href` when it has one (an empty one is no
    /// link, not its template's), else its shapetype's; trimmed, empty is none. VML has no
    /// ScreenTip: `title` and `alt` are not one.
    fn target(&self, shape: &'a El) -> Option<&'a str> {
        shape
            .attr("href")
            .or_else(|| {
                let id = shape.attr("type")?.trim().trim_start_matches('#');
                self.templates.get(id).copied().flatten()
            })
            .map(str::trim)
            .filter(|target| !target.is_empty())
    }

    /// [`Self::target`] of a group member, kept within the document's link budget.
    fn keep(&self, reader: &mut Reader<'_>, shape: &'a El) -> Option<String> {
        if !self.member_links {
            return None;
        }
        self.target(shape).and_then(|target| reader.keep_drawing_link(target))
    }
}

impl Reader<'_> {
    /// Every legacy VML drawing in one `w:pict`, in document order: a `w:pict` may hold any
    /// number of shapes (ECMA-376 Part 4, VML), and each one is its own object. A `v:group`
    /// becomes an [`InlineObject::Group`]; a shape filled with a picture, the picture with the
    /// shape's fill under it and its outline and text over it (see [`picture_fill_layers`]).
    pub(super) fn read_vml_all<'a>(&mut self, sc: &mut StoryCtx, pict: &'a El, rels: &Rels) -> Vec<(InlineObject, Option<&'a str>)> {
        self.vml_objects(sc, pict, rels, wordcraft_doc::para::MAX_GROUP_CHILDREN, true)
    }

    /// The first `limit` of [`Self::read_vml_all`], each object with the link of the VML element
    /// it was read from (see [`VmlLinks::target`]). A group's link is its own; its members keep
    /// theirs when `member_links`.
    fn vml_objects<'a>(
        &mut self,
        sc: &mut StoryCtx,
        pict: &'a El,
        rels: &Rels,
        limit: usize,
        member_links: bool,
    ) -> Vec<(InlineObject, Option<&'a str>)> {
        let links = VmlLinks::new(pict, member_links);
        let mut out = Vec::new();
        for e in pict.els().filter(|e| e.name.starts_with("v:") && e.local() != "shapetype") {
            if out.len() >= limit {
                break;
            }
            if sc.in_hf
                && let Some(wm) = vml_watermark(e)
            {
                // The document's watermark (the first one found); drawn on every page, not as
                // a shape, so it is not one of the objects this picture contributes.
                self.doc.settings.watermark.get_or_insert(wm);
                continue;
            }
            let o = if e.local() == "group" {
                self.read_vml_group(sc, &links, e, rels)
            } else {
                self.read_vml_shape(sc, pict, e, rels, None).map(|o| self.vml_picture_filled(pict, e, rels, o))
            };
            out.extend(o.map(|o| (o, links.target(e))));
        }
        out
    }

    /// The first VML drawing in `pict` and its link, for the places that show a single one: an
    /// OLE object's picture and a `mc:Fallback` preview.
    pub(super) fn read_vml<'a>(&mut self, sc: &mut StoryCtx, pict: &'a El, rels: &Rels) -> Option<(InlineObject, Option<&'a str>)> {
        self.vml_objects(sc, pict, rels, 1, true).into_iter().next()
    }

    /// [`Self::read_vml`] for native ink's preview, which keeps only its picture: its members'
    /// links aren't kept.
    pub(super) fn read_vml_preview<'a>(&mut self, sc: &mut StoryCtx, pict: &'a El, rels: &Rels) -> Option<(InlineObject, Option<&'a str>)> {
        self.vml_objects(sc, pict, rels, 1, false).into_iter().next()
    }

    /// A `v:group`: its own box from its `style`, its members in the space `coordsize` and
    /// `coordorigin` give it, nested groups flattened into it as [`Self::group_members`] does for
    /// DrawingML, except a linked one, which stays a group with its own link. `None` when it has
    /// no member we can show. `links.pict` is the picture the group sits in, where a member's
    /// `v:shapetype` is written.
    fn read_vml_group<'a>(&mut self, sc: &mut StoryCtx, links: &VmlLinks<'a>, grp: &'a El, rels: &Rels) -> Option<InlineObject> {
        let style = grp.attr("style").unwrap_or("");
        let len = |k: &str| vml_style(style, k).and_then(|v| measure(v, 1.0)).unwrap_or(0.0).clamp(0.0, crate::units::MAX_LEN_PT);
        let (w, h) = (len("width"), len("height"));
        let float = vml_float(grp, style, sc.in_hf);
        // The members' space; without a usable `coordsize` it is the group's own box.
        let (ch_w, ch_h) = vml_coordpair(grp, "coordsize").filter(|(cw, ch)| *cw > 0.0 && *ch > 0.0).unwrap_or((w.max(1.0), h.max(1.0)));
        let (cx, cy) = vml_coordpair(grp, "coordorigin").unwrap_or((0.0, 0.0));
        let mut children = Vec::new();
        let mut remaining = wordcraft_doc::para::MAX_GROUP_CHILDREN;
        self.vml_group_members(
            sc,
            links,
            grp,
            rels,
            VmlGroupSpace { origin: (-cx, -cy), scale: (1.0, 1.0), depth: 0 },
            (&mut children, &mut remaining),
        );
        if children.is_empty() {
            return None;
        }
        Some(InlineObject::Group { w, h, float, ch_w, ch_h, children, canvas: None, picture_fill: false })
    }

    /// The members of VML group `g` into `out`, mapped into the outermost group's space by `t`
    /// (x0, y0, sx, sy: outer = x0 + inner × sx). A member is placed by `left`/`top` in that
    /// space, except a `v:line`, which carries its own offset in `from`. At most `remaining`
    /// members are read, a budget shared with the groups nested in the outermost one (at most
    /// [`wordcraft_doc::para::MAX_GROUP_CHILDREN`]); a member filled with a picture gives all its
    /// layers or, when they don't fit, none, and reading stops there without the text box stories
    /// it made.
    fn vml_group_members<'a>(
        &mut self,
        sc: &mut StoryCtx,
        links: &VmlLinks<'a>,
        g: &'a El,
        rels: &Rels,
        space: VmlGroupSpace,
        output: (&mut Vec<wordcraft_doc::para::GroupChild>, &mut usize),
    ) {
        let (out, remaining) = output;
        let (x0, y0) = space.origin;
        let (sx, sy) = space.scale;
        let max = crate::units::MAX_LEN_PT;
        let fit = |v: f32, lo: f32| wordcraft_geom::finite(v).clamp(lo, max);
        for e in g.els() {
            if *remaining == 0 {
                return;
            }
            if !e.name.starts_with("v:") || e.local() == "shapetype" {
                continue;
            }
            if e.local() == "group" {
                self.vml_group_member(sc, links, e, rels, space, (&mut *out, &mut *remaining));
                continue;
            }
            let style = e.attr("style").unwrap_or("");
            let num = |k: &str| vml_style(style, k).and_then(|v| measure(v, 1.0)).map_or(0.0, wordcraft_geom::finite);
            let (ox, oy) = (num("left"), num("top"));
            let room = *remaining;
            let parts_before: Option<std::collections::BTreeSet<u32>> =
                (room < MAX_PICTURE_FILL_LAYERS).then(|| self.doc.parts.keys().copied().collect());
            let Some(mut obj) = self.read_vml_shape(sc, links.pict, e, rels, Some((sx, sy))) else { continue };
            // A member is placed by `x`/`y`, so a line's own offset comes off the member itself.
            let (dx, dy) = match obj.float_mut() {
                Some(f) => {
                    let d = (f.x, f.y);
                    (f.x, f.y) = (0.0, 0.0);
                    d
                }
                None => (0.0, 0.0),
            };
            let (x, y) = (fit(x0 + (ox + dx) * sx, -max), fit(y0 + (oy + dy) * sy, -max));
            let layers = match self.vml_picture_fill(e, rels, &obj) {
                Some(fill) => picture_fill_layers(obj, fill, false),
                None => vec![(0.0, 0.0, self.vml_shape_picture_fill(links.pict, e, rels, obj))],
            };
            if layers.len() > room {
                if let Some(before) = parts_before {
                    self.doc.parts.retain(|id, _| before.contains(id));
                }
                *remaining = 0;
                return;
            }
            for (lx, ly, obj) in layers {
                // Each layer is the member's, so each clicks through to its link.
                let link = links.keep(self, e);
                *remaining -= 1;
                out.push(wordcraft_doc::para::GroupChild { x: fit(x + lx, -max), y: fit(y + ly, -max), obj, link });
            }
        }
    }

    /// A `v:group` inside group `space`. One without a link of its own is flattened into the
    /// group it sits in; a linked one stays a group, with its members in its own box's space,
    /// so its link stays its own. It takes its members from the same `remaining` budget, and
    /// gives its own place back when none of them can be shown.
    fn vml_group_member<'a>(
        &mut self,
        sc: &mut StoryCtx,
        links: &VmlLinks<'a>,
        e: &'a El,
        rels: &Rels,
        space: VmlGroupSpace,
        output: (&mut Vec<wordcraft_doc::para::GroupChild>, &mut usize),
    ) {
        if space.depth >= MAX_VML_GROUP_DEPTH {
            return;
        }
        let (out, remaining) = output;
        let (x0, y0) = space.origin;
        let (sx, sy) = space.scale;
        let style = e.attr("style").unwrap_or("");
        let num = |k: &str| vml_style(style, k).and_then(|v| measure(v, 1.0)).map_or(0.0, wordcraft_geom::finite);
        let ((ox, oy), (ew, eh)) = ((num("left"), num("top")), (num("width"), num("height")));
        // Its members' space maps onto its own box.
        let (cw, ch) = vml_coordpair(e, "coordsize").filter(|(cw, ch)| *cw > 0.0 && *ch > 0.0).unwrap_or((ew.max(1.0), eh.max(1.0)));
        let (cox, coy) = vml_coordpair(e, "coordorigin").unwrap_or((0.0, 0.0));
        let Some(link) = links.keep(self, e) else {
            let (kx, ky) = (ew / cw, eh / ch);
            let nt = (x0 + (ox - cox * kx) * sx, y0 + (oy - coy * ky) * sy, sx * kx, sy * ky);
            let inner = VmlGroupSpace { origin: (nt.0, nt.1), scale: (nt.2, nt.3), depth: space.depth + 1 };
            self.vml_group_members(sc, links, e, rels, inner, (out, remaining));
            return;
        };
        *remaining -= 1;
        let max = crate::units::MAX_LEN_PT;
        let fit = |v: f32, lo: f32| wordcraft_geom::finite(v).clamp(lo, max);
        let (w, h) = (fit(ew * sx, 0.0), fit(eh * sy, 0.0));
        // Members are kept in the group's shown size: scaling before clamping keeps a member
        // with a large offset in a large coordinate space in its place.
        let (kx, ky) = (w / cw, h / ch);
        let inner = VmlGroupSpace { origin: (-cox * kx, -coy * ky), scale: (kx, ky), depth: space.depth + 1 };
        let mut children = Vec::new();
        self.vml_group_members(sc, links, e, rels, inner, (&mut children, &mut *remaining));
        if children.is_empty() {
            *remaining += 1;
            return;
        }
        let mut float = vml_float(e, style, sc.in_hf);
        (float.x, float.y) = (0.0, 0.0);
        let obj = InlineObject::Group { w, h, float, ch_w: w, ch_h: h, children, canvas: None, picture_fill: false };
        out.push(wordcraft_doc::para::GroupChild { x: fit(x0 + ox * sx, -max), y: fit(y0 + oy * sy, -max), obj, link: Some(link) });
    }

    /// The picture VML `shape` (read as `obj`) is filled with, when Word draws one on it: a frame
    /// fill Word draws (see [`vml_frame_fill`]) of a shape [`picture_fillable`], whose picture
    /// is in the package.
    fn vml_picture_fill(&mut self, shape: &El, rels: &Rels, obj: &InlineObject) -> Option<PictureFill> {
        let id = vml_frame_fill(shape).filter(|_| picture_fillable(obj))?;
        let media = self.media_for(rels, id)?;
        let clear = self.doc.media.get(&media).is_none_or(|bytes| !opaque_picture(bytes));
        Some(PictureFill { media, clear })
    }

    /// `obj`, read from VML `shape`, as Word draws it when it is filled with a picture: the
    /// picture alone when nothing else of the shape shows, otherwise a group of its layers (see
    /// [`picture_fill_layers`]) placed as the shape was. Any other shape filled with a picture
    /// keeps it as its own picture fill (see [`Self::vml_shape_picture_fill`]).
    fn vml_picture_filled(&mut self, pict: &El, shape: &El, rels: &Rels, obj: InlineObject) -> InlineObject {
        let Some(fill) = self.vml_picture_fill(shape, rels, &obj) else { return self.vml_shape_picture_fill(pict, shape, rels, obj) };
        let Some((w, h, float)) = obj.frame().map(|(w, h, f)| (w, h, f.clone())) else { return obj };
        let mut layers = picture_fill_layers(obj, fill, true);
        let alone = matches!(layers.as_slice(), [(_, _, InlineObject::Image { float: f, .. })] if f.spin().is_identity());
        if alone && let Some((_, _, mut picture)) = layers.pop() {
            if let Some(f) = picture.float_mut() {
                *f = float;
            }
            return picture;
        }
        let children = layers.into_iter().map(|(x, y, obj)| wordcraft_doc::para::GroupChild { x, y, obj, link: None }).collect();
        InlineObject::Group { w, h, float, ch_w: w, ch_h: h, children, canvas: None, picture_fill: true }
    }

    /// `obj`, read from VML `shape` in `pict`, with the picture its `v:fill` (or its shapetype's)
    /// fills it with as its picture fill, tiled or stretched (see [`vml_fill_picture`]): any
    /// filled closed shape (an oval, a rounded rectangle, a preset, a text box), whose picture is
    /// in the package. WordArt, shapes without a fill and shapes already filled with a picture are
    /// left as they are, and so is a shape whose picture is missing (its colour fill stays).
    fn vml_shape_picture_fill(&mut self, pict: &El, shape: &El, rels: &Rels, mut obj: InlineObject) -> InlineObject {
        let InlineObject::Shape { kind, fill: Some(_), extra, .. } = &mut obj else { return obj };
        if kind.is_open() || extra.picture.is_some() || extra.fit_box || shape.child("v:textpath").is_some() {
            return obj;
        }
        let Some((id, tile)) = vml_fill_picture(pict, shape) else { return obj };
        let Some(media) = self.media_for(rels, id).filter(|m| self.doc.media.get(m).is_some_and(|b| !b.is_empty())) else { return obj };
        extra.picture = Some(media);
        extra.picture_tile = tile;
        obj
    }

    /// One legacy VML picture, text box, line, rectangle, oval or preset shape (best effort).
    /// `pict` is the picture it sits in, where its `v:shapetype` is written -- for a group's
    /// member too, since Word writes each shapetype once, beside the group rather than inside
    /// it. `grp` scales a member from its group's space, and leaves placing it to the caller.
    fn read_vml_shape(&mut self, sc: &mut StoryCtx, pict: &El, shape: &El, rels: &Rels, grp: Option<(f32, f32)>) -> Option<InlineObject> {
        let style = shape.attr("style").unwrap_or("");
        let len = |k: &str| vml_style(style, k).and_then(|v| measure(v, 1.0)).unwrap_or(0.0).clamp(0.0, crate::units::MAX_LEN_PT);
        let (sx, sy) = grp.unwrap_or((1.0, 1.0));
        let (mut w, mut h) = ((len("width") * sx).min(crate::units::MAX_LEN_PT), (len("height") * sy).min(crate::units::MAX_LEN_PT));
        // A member of a group never floats: the group does, and places it.
        let mut float = match grp {
            Some(_) => {
                let mut f = Float { hidden: vml_style(style, "visibility").is_some_and(|v| v.eq_ignore_ascii_case("hidden")), ..Float::default() };
                f.set_spin(vml_spin(style));
                f
            }
            None => vml_float(shape, style, sc.in_hf),
        };
        if let Some(img) = shape.find("v:imagedata") {
            let Some(id) = img.attr("r:id").or_else(|| img.attr("r:pict")) else {
                // `r:href` names a file outside the package: never fetched.
                if let Some(href) = img.attr("r:href") {
                    let target = rels.by_id(href).map_or_else(|| href.to_string(), |r| r.target.clone());
                    self.note_missing_picture(&target, wordcraft_doc::MissingPictureReason::LinkOnly);
                }
                return None;
            };
            let media = self.media_for(rels, id)?;
            let alt = shape.attr("alt").or_else(|| img.attr("o:title")).unwrap_or("").to_string();
            // Brightness and contrast (Word's picture watermark "Washout" sets them, #1711).
            let frac = |k: &str| img.attr(k).and_then(crate::units::vml_number);
            let fx = wordcraft_doc::picfx::PicFx::from_vml(frac("gain").unwrap_or(1.0), frac("blacklevel").unwrap_or(0.0));
            // Crop: the share cut off each side (ECMA-376 Part 4 `imagedata`), negative pads (#7246).
            let side = |k: &str| frac(k).map_or(0.0, |v| v.clamp(-1.0, 1.0) as f32);
            let crop = [side("cropleft"), side("croptop"), side("cropright"), side("cropbottom")];
            return Some(InlineObject::Image { media, w, h, alt, float, crop, fx, ole: None });
        }
        // The shapetype the shape is drawn from (its `type`, ECMA-376 Part 4 VML), when written in
        // the same picture: what the shape leaves out, it takes from there.
        let type_id = shape.attr("type").map(|t| t.trim().trim_start_matches('#'));
        let shapetype = type_id.and_then(|id| pict.els().find(|e| e.name == "v:shapetype" && e.attr("id") == Some(id)));
        let attr = |name: &str| shape.attr(name).or_else(|| shapetype.and_then(|t| t.attr(name)));
        let on = |name: &str| {
            attr(name).is_none_or(|v| {
                let t = v.trim();
                !t.eq_ignore_ascii_case("f") && !t.eq_ignore_ascii_case("false") && t != "0"
            })
        };
        // A `v:stroke` switches the outline on or off (`on`), colours it (`color`) and can make it
        // fully transparent (`opacity`), as Google Docs writes its invisible horizontal rules
        // (ECMA-376 Part 4 §19.1.2.21). Word resolves each of these per property: the shape's own
        // `v:stroke`, then the shape's attribute (`stroked`, `strokecolor`), then the same two on
        // its shapetype. Freeforms keep the stroke's opacity themselves (below).
        let stroke_prop = |name: &str, shape_attr: Option<&str>| vml_stroke_prop(shape, shapetype, name, shape_attr);
        let enabled = stroke_prop("on", Some("stroked")).is_none_or(|v| {
            let t = v.trim();
            !(t.eq_ignore_ascii_case("f") || t.eq_ignore_ascii_case("false") || t == "0")
        });
        let freeform_stroke = enabled.then(|| stroke_prop("color", Some("strokecolor")).map_or(Some(Rgb::BLACK), vml_color)).flatten();
        let stroke_opacity = stroke_prop("opacity", None).and_then(vml_opacity).unwrap_or(1.0);
        // A fully transparent outline is kept as a shape without one, as Word keeps it.
        let transparent = stroke_opacity == 0.0;
        let stroke = freeform_stroke.filter(|_| !transparent);
        // A line that is off has no width: the model's width is the room an outline takes from
        // the shape's text, and Word gives a VML shape's line none while it is off, whatever its
        // `strokeweight` (measured in Word for Windows: text in a 3 pt box whose line is off,
        // by `stroked="f"` or `<v:stroke on="f"/>`, starts where it does without a line, in one
        // whose line is on 1.5 pt further in).
        let stroke_width = if enabled { attr("strokeweight").and_then(|v| measure(v, 1.0)).unwrap_or(0.75).clamp(0.0, 100.0) } else { 0.0 };
        let fill = vml_fill(shape, shapetype);
        let cap = match stroke_prop("endcap", None) {
            Some("square") => wordcraft_doc::connector::LineCap::Square,
            Some("round") => wordcraft_doc::connector::LineCap::Round,
            _ => wordcraft_doc::connector::LineCap::Flat,
        };
        let own_path = shape.attr("path").is_some() || shape.child("v:path").and_then(|p| p.attr("v")).is_some();
        // Right-arrow callouts (78) and curved right arrows (102) have no shape kind of their own:
        // their default outline is drawn as a freeform.
        let arrow = (shape.local() == "shape" && !own_path)
            .then(|| vml_spt(shape, shapetype, type_id))
            .flatten()
            .and_then(|spt| wordcraft_doc::legacy_arrows::legacy_arrow_path(spt, w, h))
            .map(|path| Arc::new(wordcraft_doc::freeform::Freeform { w, h, paths: vec![path], ..Default::default() }.sanitized()));
        let kind = match shape.local() {
            _ if arrow.is_some() => Some(ShapeKind::Freeform),
            "line" => Some(ShapeKind::Line),
            "rect" => Some(ShapeKind::Rectangle),
            "roundrect" => Some(ShapeKind::RoundedRectangle),
            "oval" => Some(ShapeKind::Ellipse),
            // A preset, unless the shape's own path replaces its shapetype's geometry.
            "shape" if !own_path => vml_spt(shape, shapetype, type_id).and_then(vml_preset_kind),
            _ => None,
        };
        // Word 2007 WordArt: a `v:shape` whose `v:textpath` draws its `string` (the header watermark
        // is taken before this). Shown as a text box holding that text, in the textpath's font and the
        // shape's `fillcolor`; the box itself has neither fill nor outline, as the letters are the art.
        if shape.local() == "shape"
            && let Some(tp) = shape.child("v:textpath")
            && !tp.attr("on").is_some_and(|v| matches!(v, "f" | "false" | "0"))
            && let Some(text) = tp.attr("string").map(|t| t.chars().take(200).collect::<String>()).filter(|t| !t.trim().is_empty())
            && sc.story_depth < MAX_STORY_DEPTH
        {
            let font = tp
                .attr("style")
                .and_then(|s| vml_style(s, "font-family"))
                .map(|f| css_string(f).chars().take(100).collect::<String>())
                .filter(|f| !f.is_empty());
            // The shapetype's WordArt shape (`o:spt` 136-175) bends the text like DrawingML's warp.
            let warp = vml_spt(shape, shapetype, type_id)
                .and_then(|spt| spt.checked_sub(136))
                .and_then(|i| VML_TEXT_WARPS.get(i as usize))
                .copied()
                .and_then(TextWarp::new);
            // The letters' fill, outline and shadow: the shape's own, with VML's defaults (white,
            // a 0.75pt black outline) for what it leaves out.
            let child = |name: &str| shape.child(name).or_else(|| shapetype.and_then(|t| t.child(name)));
            let fx = vml_text_effects(on("filled"), attr("fillcolor"), on("stroked"), attr("strokecolor"), attr("strokeweight"), child);
            let fill_color = match fx.fill {
                Some(wordcraft_doc::wordart::TextFill::Solid { color, .. }) => Some(TextColor::Rgb(color)),
                _ => None,
            };
            // The letters fill the box (`fitshape`): sized to its height, and with `fitpath`
            // stretched so their ink meets its edges.
            let props = CharProps {
                font,
                size: Some((h * 0.75).clamp(8.0, 200.0)),
                color: fill_color.or_else(|| attr("fillcolor").and_then(vml_color).map(TextColor::Rgb)),
                text_effects: (!fx.is_empty()).then(|| Box::new(fx)),
                ..CharProps::default()
            };
            let truthy = |v: Option<&str>| v.is_some_and(|v| matches!(v.trim(), "t" | "true" | "1"));
            let fit_box = truthy(tp.attr("fitpath")) || truthy(shapetype.and_then(|t| t.child("v:textpath")).and_then(|t| t.attr("fitshape")));
            let id = self.doc.add_part(PartKind::TextBox, vec![para_block(Paragraph::with_text(&text, props))]);
            if let Some(part) = self.doc.parts.get_mut(&id) {
                part.body.anchor = wordcraft_doc::props::VAlign::Center;
                part.body.inset = Some([0; 4]);
            }
            return Some(InlineObject::Shape {
                kind: ShapeKind::TextBox,
                w,
                h,
                fill: None,
                stroke: None,
                stroke_width,
                float,
                story: Some(id),
                freeform: None,
                effects: Default::default(),
                extra: ShapeExtra { warp, fit_box, ..ShapeExtra::default() },
            });
        }
        if let Some((tb, t)) = vml_textbox(shape, 0)
            && sc.story_depth < MAX_STORY_DEPTH
        {
            let id = self.read_textbox(sc, t, rels);
            if let Some(part) = self.doc.parts.get_mut(&id) {
                // Text direction (#5193), as Word reads it: `mso-layout-flow-alt:bottom-to-top` is
                // `vert270` whatever `layout-flow` says; otherwise `layout-flow:vertical…` (also
                // `vertical-ideographic`, our `eaVert`) is `vert`, and anything else horizontal.
                let tb_style = tb.attr("style").unwrap_or("");
                if vml_style(tb_style, "mso-layout-flow-alt").is_some_and(|v| v.eq_ignore_ascii_case("bottom-to-top")) {
                    part.body.vert = wordcraft_doc::props::TextVert::Vert270;
                } else if vml_style(tb_style, "layout-flow").is_some_and(|v| v.to_ascii_lowercase().starts_with("vertical")) {
                    part.body.vert = wordcraft_doc::props::TextVert::Vert;
                }
                // Internal margins `inset="l,t,r,b"` (ECMA-376 Part 4 §19.1.2.22), each one left
                // out keeping Word's default; a bare number is in EMUs, VML's base unit.
                // `o:insetmode="auto"` leaves them to the application.
                let mut inset = wordcraft_doc::TEXT_BOX_INSET;
                let custom = tb.attr("o:insetmode").is_none_or(|m| !m.eq_ignore_ascii_case("auto"));
                for (slot, v) in inset.iter_mut().zip(tb.attr("inset").filter(|_| custom).unwrap_or("").split(',')) {
                    if let Some(pt) = measure(v, 12_700.0) {
                        *slot = (pt.max(0.0) * 12_700.0).round().min(wordcraft_doc::MAX_TEXT_BOX_INSET as f32) as u32;
                    }
                }
                part.body.inset = (inset != wordcraft_doc::TEXT_BOX_INSET).then_some(inset);
                // Resize shape to fit text (DrawingML's `a:spAutoFit`).
                let fit = vml_style(tb.attr("style").unwrap_or(""), "mso-fit-shape-to-text").or_else(|| vml_style(style, "mso-fit-shape-to-text"));
                part.body.auto_fit = fit.is_some_and(|v| v.eq_ignore_ascii_case("t") || v.eq_ignore_ascii_case("true"));
                // Wrap text in shape turned off (DrawingML's `wrap="none"`).
                part.body.no_wrap = vml_style(style, "mso-wrap-style").is_some_and(|v| v.trim().eq_ignore_ascii_case("none"));
                // Where the text sits between the box's top and bottom (DrawingML's `anchor`).
                if let Some(a) = vml_style(tb.attr("style").unwrap_or(""), "v-text-anchor").or_else(|| vml_style(style, "v-text-anchor")) {
                    let al = a.trim().to_ascii_lowercase();
                    part.body.anchor = if al.starts_with("middle") || al == "center" {
                        wordcraft_doc::props::VAlign::Center
                    } else if al.starts_with("bottom") {
                        wordcraft_doc::props::VAlign::Bottom
                    } else {
                        wordcraft_doc::props::VAlign::Top
                    };
                }
            }
            let story = Some(id);
            // Text in a preset shape keeps the shape around it; otherwise it is a text box.
            let kind = kind.filter(|k| *k != ShapeKind::Rectangle && !k.is_open()).unwrap_or(ShapeKind::TextBox);
            return Some(InlineObject::Shape {
                kind,
                w,
                h,
                fill,
                stroke,
                stroke_width,
                float,
                story,
                freeform: arrow,
                effects: Default::default(),
                extra: ShapeExtra { cap, ..Default::default() },
            });
        }
        // A freeform: its `path`, in its `coordsize` space; a `v:fill` with no opacity
        // or `nf` in the path leaves it unfilled. Not WordArt (`v:textpath`).
        if shape.local() == "shape"
            && shape.child("v:textpath").is_none()
            && let Some(path) = shape.attr("path")
            && let Some(vp) = crate::read::freeform::vml_path(path, shape.attr("coordsize"), shape.attr("coordorigin"), w, h)
        {
            let opacity = |el: &str| shape.child(el).and_then(|e| e.attr("opacity")).and_then(vml_opacity).unwrap_or(1.0);
            let fill = fill.filter(|_| !vp.no_fill && opacity("v:fill") > 0.0);
            let stroke = freeform_stroke.filter(|_| !vp.no_stroke);
            if stroke.is_none() && fill.is_none() {
                return None;
            }
            let mut f = vp.freeform;
            f.alpha = stroke_opacity;
            return Some(InlineObject::Shape {
                kind: ShapeKind::Freeform,
                w,
                h,
                fill,
                stroke,
                stroke_width,
                float,
                story: None,
                freeform: Some(Arc::new(f)),
                effects: Default::default(),
                extra: ShapeExtra { cap, ..Default::default() },
            });
        }
        // A circular arrow (`o:spt` 99, 100) drawn from its shapetype: at Word's default geometry
        // (its adjust values are not read), filled, its head reaching past the box on the right.
        if shape.local() == "shape"
            && kind.is_some()
            && shape.child("v:textpath").is_none()
            && matches!(vml_spt(shape, shapetype, type_id), Some(99 | 100))
        {
            let path = wordcraft_doc::freeform::legacy_circular_arrow_path(w, h);
            let mut f = wordcraft_doc::freeform::Freeform { w, h, paths: vec![path], ..Default::default() }.sanitized();
            f.alpha = stroke_opacity;
            return Some(InlineObject::Shape {
                kind: ShapeKind::Freeform,
                w,
                h,
                fill,
                stroke,
                stroke_width,
                float,
                story: None,
                freeform: Some(Arc::new(f)),
                effects: Default::default(),
                extra: ShapeExtra { cap, ..Default::default() },
            });
        }
        let kind = kind?;
        let mut extra = ShapeExtra { cap, ..Default::default() };
        // A horizontal rule (`o:hr`, a pasted `<hr>`): across `o:hrpct` tenths of a percent of its
        // line, or its own width (`o:hrpct="0"`); a width of 0 with no percentage is the whole
        // line. `o:hralign` places a shorter one (Word, measured: 50 % centred, left, right).
        // Only a rule in the text, shown: a positioned or hidden one stays a plain shape, which
        // keeps its placement and visibility when saved.
        if attr("o:hr").is_some_and(|v| matches!(v.trim(), "t" | "true" | "1")) && float.wrap == Wrap::Inline && !float.hidden {
            let tenths = attr("o:hrpct").and_then(|v| v.trim().parse::<f32>().ok()).filter(|p| p.is_finite() && *p > 0.0);
            let pct = tenths.map_or(if w > 0.0 { 0.0 } else { 100.0 }, |t| (t / 10.0).min(100.0));
            let align = match attr("o:hralign").map(|a| a.trim().to_ascii_lowercase()).as_deref() {
                Some("center") => wordcraft_doc::props::Align::Center,
                Some("right") => wordcraft_doc::props::Align::Right,
                _ => wordcraft_doc::props::Align::Left,
            };
            let standard = attr("o:hrstd").is_some_and(|v| matches!(v.trim(), "t" | "true" | "1"));
            extra.hr = Some(wordcraft_doc::connector::HorizontalRule { pct, align, standard });
        }
        if kind == ShapeKind::Line {
            // Arrowheads (`v:stroke` startarrow / endarrow, with their width and length): any but
            // `none` is drawn.
            use wordcraft_doc::connector::{ArrowKind, ArrowSize, ArrowStyle};
            let stroke = shape.child("v:stroke");
            let arrow = |end: &str| {
                let s = stroke?;
                let kind = s.attr(&format!("{end}arrow")).filter(|v| *v != "none")?;
                let size = |what: &str| ArrowSize::from_vml(s.attr(&format!("{end}arrow{what}")).unwrap_or("medium"));
                Some(ArrowStyle { kind: ArrowKind::from_vml(kind), width: size("width"), length: size("length") })
            };
            if let Some(style) = arrow("start") {
                extra.arrow_start = true;
                extra.start_style = style;
            }
            if let Some(style) = arrow("end") {
                extra.arrow_end = true;
                extra.end_style = style;
            }
        }
        if shape.local() == "line" {
            // A line runs `from` → `to` (points, offsets from where its style places it). A preset
            // line (`v:shape`) runs corner to corner of the box its style gives it.
            let pt = |name: &str| -> (f32, f32) {
                let v = shape.attr(name).unwrap_or("0,0");
                let (x, y) = v.split_once(',').unwrap_or((v, "0"));
                let m = |s: &str| measure(s, 1.0).map_or(0.0, wordcraft_geom::finite).clamp(-crate::units::MAX_LEN_PT, crate::units::MAX_LEN_PT);
                (m(x), m(y))
            };
            let ((x0, y0), (x1, y1)) = (pt("from"), pt("to"));
            let max = crate::units::MAX_LEN_PT;
            (w, h) = (((x1 - x0).abs() * sx).min(max), ((y1 - y0).abs() * sy).min(max));
            float.x = (float.x + x0.min(x1)).clamp(-max, max);
            float.y = (float.y + y0.min(y1)).clamp(-max, max);
            // Drawn top-left to bottom-right; flipped for the other directions.
            float.flip_h ^= x1 < x0;
            float.flip_v ^= y1 < y0;
        }
        if stroke.is_none() && !transparent && (fill.is_none() || kind == ShapeKind::Line) {
            return None;
        }
        Some(InlineObject::Shape {
            kind,
            w,
            h,
            fill: fill.filter(|_| kind != ShapeKind::Line),
            stroke,
            stroke_width,
            float,
            story: None,
            freeform: arrow,
            effects: Default::default(),
            extra,
        })
    }

    /// An OLE object (`w:object`, ECMA-376 §17.3.3.19): shown as its picture (VML, or a DrawingML
    /// picture in `w:drawing`), and kept whole so saving writes the object back.
    pub(super) fn read_object(&mut self, sc: &mut StoryCtx, obj: &El, rels: &Rels) -> Option<(InlineObject, Option<DrawingLink>)> {
        let (mut o, link) = match self.read_vml(sc, obj, rels) {
            Some((o, target)) => (o, target.and_then(|t| self.keep_drawing_link(t)).map(|t| (t, None))),
            None => match obj.child("w:drawing").and_then(|d| Some((self.read_drawing(sc, d, rels)?, d))) {
                Some((o, d)) => (o, self.drawing_link(d, rels)),
                None => return self.read_control(sc, obj, rels).map(|c| (c, None)),
            },
        };
        // A control with no picture can come back as a plain VML shape (a recognised preset): keep
        // the control, not that shape, so saving writes its markup and parts back.
        if obj.child("w:control").is_some()
            && !matches!(o, InlineObject::Image { .. })
            && let Some(c) = self.read_control(sc, obj, rels)
        {
            return Some((c, None));
        }
        if let InlineObject::Image { ole, .. } = &mut o {
            *ole = self.keep_embedded(obj, rels, &[]);
            if ole.is_none() && obj.child("w:control").is_some() {
                log::warn!("docx: an ActiveX control's parts can't be kept; its image is kept without the control");
            }
        }
        Some((o, link))
    }

    /// An ActiveX control (`w:object` with a `w:control`, ECMA-376 §17.3.3.19): usually it has no
    /// picture, so it is drawn as an empty box of its VML shape's size, and kept whole so saving
    /// writes the control and its `activeX` parts back.
    fn read_control(&mut self, sc: &mut StoryCtx, obj: &El, rels: &Rels) -> Option<InlineObject> {
        let control = obj.child("w:control")?;
        // The shape the control names by `w:shapeid`; the first one when it names none.
        let id = control.attr("w:shapeid");
        let Some(shape) = obj.children("v:shape").find(|s| id.is_none_or(|id| s.attr("id") == Some(id))) else {
            log::warn!("docx: an ActiveX control has no VML shape; it is left out");
            return None;
        };
        let style = shape.attr("style").unwrap_or("");
        let len = |k: &str| vml_style(style, k).and_then(|v| measure(v, 1.0)).unwrap_or(0.0).clamp(0.0, crate::units::MAX_LEN_PT);
        let Some(ole) = self.keep_embedded(obj, rels, &[]) else {
            log::warn!("docx: an ActiveX control's parts can't be kept; it is left out");
            return None;
        };
        let mut o = InlineObject::Shape {
            kind: ShapeKind::Rectangle,
            w: len("width"),
            h: len("height"),
            fill: Some(wordcraft_doc::fill::Fill::solid(Rgb::WHITE)),
            stroke: Some(Rgb::BLACK),
            stroke_width: 0.75,
            float: vml_float(shape, style, sc.in_hf),
            story: None,
            freeform: None,
            effects: Default::default(),
            extra: ShapeExtra { ole: Some(ole), ..Default::default() },
        };
        // The control's description (its VML shape's alt text) stays on the placeholder.
        o.set_alt_text(shape.attr("alt").unwrap_or(""));
        Some(o)
    }

    /// A Word signature line (Insert › Signature Line): a `w:pict` whose one VML picture carries
    /// an `o:signatureline` (the suggested signer, title, e-mail and instructions). Shown as its
    /// picture, and kept whole like an OLE object so saving writes the signature line back,
    /// still signable in Word, not a plain picture. `None` for any other `w:pict`.
    pub(super) fn read_signature_line(&mut self, sc: &mut StoryCtx, pict: &El, rels: &Rels) -> Option<(InlineObject, Option<DrawingLink>)> {
        let mut drawings = pict.els().filter(|e| e.name.starts_with("v:") && e.local() != "shapetype");
        let shape = drawings.next().filter(|s| s.name == "v:shape")?;
        if drawings.next().is_some() || shape.child("o:signatureline").is_none() {
            return None;
        }
        let mut o = self.read_vml_shape(sc, pict, shape, rels, None)?;
        if let InlineObject::Image { ole, .. } = &mut o {
            *ole = self.keep_embedded(pict, rels, &[]);
        }
        let link = VmlLinks::new(pict, false).target(shape).and_then(|t| self.keep_drawing_link(t)).map(|t| (t, None));
        Some((o, link))
    }
}

/// The DrawingML text warps of VML's WordArt shapes, `o:spt` 136 (plain text) to 175 (can down), in
/// order: the same shapes under their DrawingML names (`ST_TextShapeType`).
pub(crate) const VML_TEXT_WARPS: [&str; 40] = [
    "textPlain",
    "textStop",
    "textTriangle",
    "textTriangleInverted",
    "textChevron",
    "textChevronInverted",
    "textRingInside",
    "textRingOutside",
    "textArchUp",
    "textArchDown",
    "textCircle",
    "textButton",
    "textArchUpPour",
    "textArchDownPour",
    "textCirclePour",
    "textButtonPour",
    "textCurveUp",
    "textCurveDown",
    "textCascadeUp",
    "textCascadeDown",
    "textWave1",
    "textWave2",
    "textDoubleWave1",
    "textWave4",
    "textInflate",
    "textDeflate",
    "textInflateBottom",
    "textDeflateBottom",
    "textInflateTop",
    "textDeflateTop",
    "textDeflateInflate",
    "textDeflateInflateDeflate",
    "textFadeRight",
    "textFadeLeft",
    "textFadeUp",
    "textFadeDown",
    "textSlantUp",
    "textSlantDown",
    "textCanUp",
    "textCanDown",
];

/// A VML shape's preset type (`o:spt`): its own, its shapetype's, or the number in Word's
/// shapetype id `_x0000_tNN` (`type_id`), Word writing each shapetype only at its first use.
fn vml_spt(shape: &El, shapetype: Option<&El>, type_id: Option<&str>) -> Option<u32> {
    let num = |v: &str| v.trim().parse::<u32>().ok();
    shape
        .attr("o:spt")
        .and_then(num)
        .or_else(|| shapetype.and_then(|t| t.attr("o:spt")).and_then(num))
        .or_else(|| type_id?.strip_prefix("_x0000_t").and_then(num))
}

/// The value of property `key` in a VML `style` attribute (CSS declarations; the last one wins).
/// The first `v:textbox` under `e` holding text, with its `w:txbxContent` (depth-first, bounded
/// like `El::find`): in a group, a member's margins go with that member's text.
/// A VML `coordsize="w,h"` or `coordorigin="x,y"` pair (ECMA-376 Part 4 §14.1.2): the member
/// space of a group, in its own unitless coordinates.
fn vml_coordpair(e: &El, name: &str) -> Option<(f32, f32)> {
    let v = e.attr(name)?;
    let (x, y) = v.split_once(',')?;
    let n = |s: &str| measure(s.trim(), 1.0).map(wordcraft_geom::finite);
    Some((n(x)?, n(y)?))
}

fn vml_textbox(e: &El, depth: usize) -> Option<(&El, &El)> {
    if depth > crate::xml::MAX_DEPTH {
        return None;
    }
    e.els().find_map(|c| match c.child("w:txbxContent") {
        Some(t) if c.name == "v:textbox" => Some((c, t)),
        _ => vml_textbox(c, depth + 1),
    })
}

fn vml_style<'a>(style: &'a str, key: &str) -> Option<&'a str> {
    style.rsplit(';').filter_map(|d| d.split_once(':')).find(|(k, _)| k.trim().eq_ignore_ascii_case(key)).map(|(_, v)| v.trim())
}

/// The relationship id of the picture a VML shape is filled with, drawn as layers (see
/// [`picture_fill_layers`]): a `v:fill` of type `frame` (ECMA-376 Part 4 §19.1.2.5, VML `fill`)
/// with an `r:id`, opaque (`opacity` 1) and stretched over the shape (`aspect` `ignore`, the
/// default). Word draws it with or without an `o:title` (Microsoft 365 Word 16.0.20625: a
/// rectangle and a text box whose frame fill has no `o:title` show the picture over the whole box,
/// and Word saves it back with a title it makes up). Other picture fills are kept as the shape's
/// own (see [`vml_fill_picture`]). A fill turned off leaves the shape unfilled, which
/// [`picture_fillable`] turns down.
fn vml_frame_fill(shape: &El) -> Option<&str> {
    let fill = shape.child("v:fill")?;
    let frame = fill.attr("type").is_some_and(|t| t.trim().eq_ignore_ascii_case("frame"));
    let opaque = fill.attr("opacity").and_then(vml_fraction).is_none_or(|o| o >= 1.0);
    let stretched = fill.attr("aspect").is_none_or(|a| a.trim().eq_ignore_ascii_case("ignore"));
    if !frame || !opaque || !stretched {
        return None;
    }
    fill.attr("r:id")
}

/// The picture VML `shape` (in `pict`, where its shapetype is written) is filled with: the
/// relationship id (`r:id`, or `o:relid`) of its `v:fill`'s picture, or its shapetype's, when
/// the fill is a `frame` (stretched over the shape) or a `tile` (repeated at the picture's own
/// size from the shape's top-left), ECMA-376 Part 4 §19.1.2.5; and whether it is tiled. Word
/// draws and keeps both on any filled shape, with or without an `o:title` (Microsoft 365 Word
/// 16.0.20625, an oval, a rectangle and a text box). A fill turned off (`on` false) has none.
fn vml_fill_picture<'a>(pict: &'a El, shape: &'a El) -> Option<(&'a str, bool)> {
    let type_id = shape.attr("type").map(|t| t.trim().trim_start_matches('#'));
    let shapetype = || type_id.and_then(|id| pict.els().find(|e| e.name == "v:shapetype" && e.attr("id") == Some(id)));
    let fill = shape.child("v:fill").or_else(|| shapetype().and_then(|t| t.child("v:fill")))?;
    let off = fill.attr("on").is_some_and(|v| {
        let t = v.trim();
        t.eq_ignore_ascii_case("f") || t.eq_ignore_ascii_case("false") || t == "0"
    });
    let kind = fill.attr("type").map(str::trim)?;
    let tile = kind.eq_ignore_ascii_case("tile");
    if off || !(tile || kind.eq_ignore_ascii_case("frame")) {
        return None;
    }
    let id = fill.attr("r:id").or_else(|| fill.attr("o:relid")).filter(|id| !id.trim().is_empty())?;
    Some((id, tile))
}

/// The picture a VML shape is filled with: its media key, and whether it may let the shape's
/// fill colour through (it isn't known to be opaque, see [`opaque_picture`]).
struct PictureFill {
    media: String,
    clear: bool,
}

/// Whether Word draws a picture fill on `obj`, a shape read from VML: a rectangle or text box
/// with a solid fill (the colour a frame fill has under its picture), unturned or turned by
/// quarter turns, not flipped. Word draws the picture upright over the turned shape, cut to its
/// outline; at other angles that cut isn't followed.
fn picture_fillable(obj: &InlineObject) -> bool {
    let InlineObject::Shape {
        kind: ShapeKind::Rectangle | ShapeKind::TextBox,
        fill: Some(wordcraft_doc::fill::Fill::Solid { .. }),
        freeform: None,
        float,
        ..
    } = obj
    else {
        return false;
    };
    let spin = float.spin();
    let quarters = spin.deg / 90.0;
    !spin.flip_h && !spin.flip_v && (quarters - quarters.round()).abs() < 1e-4
}

/// Most layers [`picture_fill_layers`] gives one shape: its fill colour, its picture, and its
/// outline and text.
const MAX_PICTURE_FILL_LAYERS: usize = 3;

/// The layers Word draws for `obj`, a VML shape [`picture_fillable`] filled with `fill`, each at
/// its offset in the shape's frame: the shape's fill colour when the picture may let it through,
/// the picture stretched over the frame, and the shape with no fill when its outline or text
/// shows. The picture is upright: on a shape turned by a quarter turn it covers the turned frame.
/// `own_frame`: the layers make up a group turned as the shape was, so the picture turns back;
/// otherwise they are members of the shape's group, each turned (and hidden) as the shape was.
/// Anything else is one layer, as it is. At most [`MAX_PICTURE_FILL_LAYERS`].
fn picture_fill_layers(obj: InlineObject, fill: PictureFill, own_frame: bool) -> Vec<(f32, f32, InlineObject)> {
    if !picture_fillable(&obj) {
        return vec![(0.0, 0.0, obj)];
    }
    let InlineObject::Shape { kind, w, h, fill: Some(colour), stroke, stroke_width, float, story, freeform: None, effects, extra } = obj else {
        return vec![(0.0, 0.0, obj)];
    };
    let spin = float.spin();
    let (layer, upright) = if own_frame {
        let mut back = Float::default();
        back.set_spin(wordcraft_geom::Spin::new(-spin.deg, false, false));
        (Float::default(), back)
    } else {
        (float.clone(), Float { hidden: float.hidden, ..Float::default() })
    };
    let (pw, ph) = if (spin.deg / 90.0).round() as i64 % 2 == 1 { (h, w) } else { (w, h) };
    let mut layers = Vec::with_capacity(3);
    if fill.clear {
        let under = InlineObject::Shape {
            kind: ShapeKind::Rectangle,
            w,
            h,
            fill: Some(colour),
            stroke: None,
            stroke_width,
            float: layer.clone(),
            story: None,
            freeform: None,
            effects: Default::default(),
            extra: ShapeExtra::default(),
        };
        layers.push((0.0, 0.0, under));
    }
    let picture = InlineObject::Image {
        media: fill.media,
        w: pw,
        h: ph,
        alt: String::new(),
        float: upright,
        crop: [0.0; 4],
        fx: Default::default(),
        ole: None,
    };
    layers.push(((w - pw) / 2.0, (h - ph) / 2.0, picture));
    if stroke.is_some() || story.is_some() {
        layers.push((
            0.0,
            0.0,
            InlineObject::Shape { kind, w, h, fill: None, stroke, stroke_width, float: layer, story, freeform: None, effects, extra },
        ));
    }
    layers
}

/// Whether picture `bytes` lets nothing through: a JPEG, or a PNG with neither an alpha channel
/// (colour types 4 and 6) nor a transparent colour (a `tRNS` chunk before its image data), PNG
/// (ISO/IEC 15948) §11.2.2 and §11.3.2.1. Anything else may be transparent.
fn opaque_picture(bytes: &[u8]) -> bool {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return true;
    }
    let Some(png) = bytes.strip_prefix(b"\x89PNG\r\n\x1a\n") else { return false };
    if png.get(4..8) != Some(b"IHDR".as_slice()) || !matches!(png.get(17), Some(0 | 2 | 3)) {
        return false;
    }
    let mut at = 0usize;
    for _ in 0..64 {
        let Some(len) = png.get(at..at.saturating_add(4)).and_then(|b| <[u8; 4]>::try_from(b).ok()).map(u32::from_be_bytes) else { return false };
        match png.get(at.saturating_add(4)..at.saturating_add(8)) {
            Some(b"tRNS") | None => return false,
            Some(b"IDAT") => return true,
            Some(_) => {}
        }
        let Some(next) = usize::try_from(len).ok().and_then(|l| l.checked_add(12)).and_then(|l| at.checked_add(l)) else { return false };
        at = next;
    }
    false
}

/// A `v:textpath` style value with one pair of surrounding quotes removed and the writer's CSS
/// escapes mapped back: `\` + up to six hex digits + one optional space is that character, and
/// `\x` is `x` (#3994; `write::watermark::run` writes them). Only the surrounding pair goes, so a
/// font name that starts or ends with an apostrophe keeps it. Word writes font names raw, and a
/// lone trailing `\` none of CSS would accept stays literal.
fn css_string(v: &str) -> String {
    let v = v.trim();
    let v = ['"', '\''].into_iter().find_map(|q| v.strip_prefix(q)?.strip_suffix(q)).unwrap_or(v).trim();
    let mut out = String::with_capacity(v.len());
    let mut chars = v.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        let mut hex = String::new();
        while hex.len() < 6 {
            match chars.clone().next() {
                Some(h) if h.is_ascii_hexdigit() => {
                    hex.push(h);
                    chars.next();
                }
                _ => break,
            }
        }
        if hex.is_empty() {
            match chars.next() {
                Some(e) => out.push(e),
                None => out.push('\\'),
            }
        } else {
            if let Some(d) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                out.push(d);
            }
            // One whitespace after the escape is its terminator, not part of the value.
            if chars.clone().next().is_some_and(char::is_whitespace) {
                chars.next();
            }
        }
    }
    out
}

/// Placement of a VML shape (ECMA-376 Part 4, VML): `position:absolute` in its style makes it
/// float, offset by `left`/`margin-left` and `top`/`margin-top` from the area named by
/// `mso-position-horizontal-relative` / `mso-position-vertical-relative` (unless aligned with
/// `mso-position-horizontal` / `mso-position-vertical`), wrapped as its `w10:wrap` says. Without
/// wrapping (`none`, or no `w10:wrap`) it's in front of the text, or behind it at a negative
/// `z-index`. Anything else stays inline.
fn vml_float(shape: &El, style: &str, in_hf: bool) -> Float {
    let get = |k: &str| vml_style(style, k);
    let hidden = get("visibility").is_some_and(|v| v.eq_ignore_ascii_case("hidden"));
    if !get("position").is_some_and(|p| p.eq_ignore_ascii_case("absolute")) {
        // Inline: only the turn (an OLE object turned in WordCraft is saved so, #319).
        let mut f = Float { hidden, ..Float::default() };
        f.set_spin(vml_spin(style));
        return f;
    }
    let off = |k: &str| get(k).and_then(|v| measure(v, 1.0)).unwrap_or(0.0);
    let max = crate::units::MAX_LEN_PT;
    let behind = get("z-index").and_then(int).is_some_and(|z| z < 0);
    let wrap_el = shape.child("w10:wrap");
    let wrap_type = wrap_el.and_then(|w| w.attr("type")).unwrap_or("none");
    let wrap = match wrap_type {
        t if t.eq_ignore_ascii_case("square") => Wrap::Square,
        t if t.eq_ignore_ascii_case("tight") => Wrap::Tight,
        t if t.eq_ignore_ascii_case("through") => Wrap::Through,
        t if t.eq_ignore_ascii_case("topAndBottom") || t.eq_ignore_ascii_case("top-and-bottom") => Wrap::TopAndBottom,
        _ if behind => Wrap::BehindText,
        _ => Wrap::InFrontOfText,
    };
    let wrap_text = wrap_el.and_then(|w| w.attr("side")).and_then(wordcraft_doc::para::WrapText::from_ooxml).unwrap_or_default();
    let h_rel_str = get("mso-position-horizontal-relative").unwrap_or("text");
    let h_rel = match h_rel_str {
        s if s.eq_ignore_ascii_case("page") => Anchor::Page,
        s if s.eq_ignore_ascii_case("margin") => Anchor::Margin,
        s if s.eq_ignore_ascii_case("char") => Anchor::Character,
        s if s.eq_ignore_ascii_case("left-margin-area") => Anchor::LeftMargin,
        s if s.eq_ignore_ascii_case("right-margin-area") => Anchor::RightMargin,
        s if s.eq_ignore_ascii_case("inner-margin-area") => Anchor::InsideMargin,
        s if s.eq_ignore_ascii_case("outer-margin-area") => Anchor::OutsideMargin,
        _ => Anchor::Column,
    };
    let v_rel_str = get("mso-position-vertical-relative").unwrap_or("text");
    let v_rel = match v_rel_str {
        s if s.eq_ignore_ascii_case("page") => Anchor::Page,
        s if s.eq_ignore_ascii_case("margin") => Anchor::Margin,
        s if s.eq_ignore_ascii_case("line") => Anchor::Line,
        s if s.eq_ignore_ascii_case("top-margin-area") => Anchor::TopMargin,
        s if s.eq_ignore_ascii_case("bottom-margin-area") => Anchor::BottomMargin,
        s if s.eq_ignore_ascii_case("inner-margin-area") => Anchor::InsideMargin,
        s if s.eq_ignore_ascii_case("outer-margin-area") => Anchor::OutsideMargin,
        _ => Anchor::Paragraph,
    };
    // An unstated side distance is 9 pt for a shape text wraps around (ECMA-376 Part 4, VML
    // `mso-wrap-distance-left` / `-right`; Word keeps text that far away). Top and bottom default
    // to 0, and the side distance has no effect for the other wraps.
    let side_default = if matches!(wrap, Wrap::Square | Wrap::Tight | Wrap::Through) { 9.0 } else { 0.0 };
    let dist_or = |k: &str, d: f32| get(k).and_then(|v| measure(v, 1.0)).filter(|v| v.is_finite()).unwrap_or(d).clamp(0.0, 1584.0);
    let dist = |k: &str| dist_or(k, 0.0);
    let mut f = Float {
        wrap,
        wrap_text,
        h_rel,
        v_rel,
        x: (off("left") + off("margin-left")).clamp(-max, max),
        y: (off("top") + off("margin-top")).clamp(-max, max),
        h_align: get("mso-position-horizontal").and_then(FloatAlign::from_ooxml),
        v_align: get("mso-position-vertical").and_then(FloatAlign::from_ooxml),
        dist: dist_or("mso-wrap-distance-left", side_default).max(dist_or("mso-wrap-distance-right", side_default)),
        dist_top: dist("mso-wrap-distance-top"),
        dist_bottom: dist("mso-wrap-distance-bottom"),
        hidden,
        // Word for Mac draws a VML shape anchored in a header table cell on the page whatever
        // `o:allowincell` says (user-checked), as for Word's picture and text watermarks. In the
        // body, `o:allowincell` false (Office's default is true) is Layout in table cell off.
        outside_cell: in_hf
            || shape.attr("o:allowincell").is_some_and(|v| {
                let t = v.trim();
                t.eq_ignore_ascii_case("f") || t.eq_ignore_ascii_case("false") || t == "0"
            }),
        rel_w: vml_rel_size(style, true),
        rel_h: vml_rel_size(style, false),
        ..Float::default()
    };
    f.set_spin(vml_spin(style));
    f
}

/// A floating VML shape's size as a share of the page or a margin area: Word's `mso-width-percent` /
/// `mso-height-percent` style properties, in tenths of a percent (1000 = 100 %), of the area named by
/// `mso-width-relative` / `mso-height-relative` (page when unstated or not an area of that axis).
/// Missing, 0, negative or unreadable is no relative size; above 1000 % is capped as in DrawingML.
fn vml_rel_size(style: &str, horizontal: bool) -> Option<wordcraft_doc::para::RelSize> {
    use wordcraft_doc::para::{MAX_REL_SIZE, RelSize, SizeFrom};
    let (pct_key, rel_key) = if horizontal { ("mso-width-percent", "mso-width-relative") } else { ("mso-height-percent", "mso-height-relative") };
    let n = vml_style(style, pct_key)?.trim().parse::<f64>().ok().filter(|v| v.is_finite() && *v > 0.0)?;
    let rel = vml_style(style, rel_key).unwrap_or("page").trim();
    let is = |v: &str| rel.eq_ignore_ascii_case(v);
    let from = if is("margin") {
        SizeFrom::Margin
    } else if is("inner-margin-area") {
        SizeFrom::InsideMargin
    } else if is("outer-margin-area") {
        SizeFrom::OutsideMargin
    } else if horizontal && is("left-margin-area") {
        SizeFrom::LeftMargin
    } else if horizontal && is("right-margin-area") {
        SizeFrom::RightMargin
    } else if !horizontal && is("top-margin-area") {
        SizeFrom::TopMargin
    } else if !horizontal && is("bottom-margin-area") {
        SizeFrom::BottomMargin
    } else {
        SizeFrom::Page
    };
    Some(RelSize { from, pct: ((n / 1000.0) as f32).min(MAX_REL_SIZE) })
}

/// Word's text watermark (Design › Watermark): a VML shape in a header whose `v:textpath` draws
/// its `string` as text (ECMA-376 Part 4, VML `textpath`), in the textpath's `font-family`, filled
/// with the shape's `fillcolor`, semitransparent when its `v:fill` has an `opacity` below 1, and
/// diagonal when the shape is turned. Only Word's watermark shape counts (its `id`), or text
/// placed absolutely and centred both ways; other header WordArt (a logo or a title) is None.
fn vml_watermark(shape: &El) -> Option<wordcraft_doc::Watermark> {
    let tp = shape.child("v:textpath")?;
    if tp.attr("on").is_some_and(|v| matches!(v, "f" | "false" | "0")) {
        return None;
    }
    let style = shape.attr("style").unwrap_or("");
    let centred = |k: &str| vml_style(style, k).is_some_and(|v| v.eq_ignore_ascii_case("center"));
    // Word's own ids start `PowerPlusWaterMarkObject`; other tools name theirs with "watermark" too.
    let word = shape.attr("id").is_some_and(|id| id.to_ascii_lowercase().contains("watermark"));
    let placed = vml_style(style, "position").is_some_and(|p| p.eq_ignore_ascii_case("absolute"))
        && centred("mso-position-horizontal")
        && centred("mso-position-vertical");
    if !word && !placed {
        return None;
    }
    let text: String = tp.attr("string")?.chars().take(200).collect();
    if text.trim().is_empty() {
        return None;
    }
    let default = wordcraft_doc::Watermark::default();
    let font = tp
        .attr("style")
        .and_then(|s| vml_style(s, "font-family"))
        .map(|f| css_string(f).chars().take(100).collect::<String>())
        .filter(|f| !f.is_empty())
        .unwrap_or(default.font);
    // The shape's `fillcolor`, else its `v:fill` child's `color` (ECMA-376 Part 4, VML `fill`).
    let fill = shape.child("v:fill");
    let color = shape.attr("fillcolor").or_else(|| fill.and_then(|f| f.attr("color"))).and_then(vml_color).unwrap_or(default.color);
    let opacity = fill.and_then(|f| f.attr("opacity")).and_then(vml_opacity).unwrap_or(1.0);
    // The box the text is stretched to (`fitshape`).
    let len = |k: &str| vml_style(style, k).and_then(|v| measure(v, 1.0)).filter(|v| v.is_finite() && *v > 0.0).map(|v| v.min(4000.0));
    let size = len("width").zip(len("height")).map(|(w, h)| [w, h]);
    // Diagonal unless turned a whole number of turns (within a degree).
    let deg = vml_spin(style).deg.rem_euclid(360.0);
    let diagonal = deg > 1.0 && deg < 359.0;
    Some(wordcraft_doc::Watermark { text, font, color, diagonal, semitransparent: opacity < 1.0, size })
}

/// A VML `opacity`, 0..=1.
fn vml_opacity(v: &str) -> Option<f32> {
    vml_fraction(v).map(|f| f.clamp(0.0, 1.0))
}

/// Word 2007 WordArt's look as text effects (ECMA-376 Part 4: `v:fill` §19.1.2.5, `v:stroke`
/// §19.1.2.21, `v:shadow` §19.1.2.18): the letters filled `fillcolor` (white by default) unless
/// `filled` or `v:fill/@on` is off, outlined `strokecolor` at `strokeweight` (black, 0.75pt by
/// default) unless `stroked` or `v:stroke/@on` is off, and a crisp shadow: its `offset` copy, plus
/// a second copy (`double`, `emboss`) or a transform of it (`perspective`). `child`
/// finds the shape's (or its shapetype's) `v:fill`, `v:stroke` and `v:shadow`.
fn vml_text_effects<'a>(
    filled: bool,
    fillcolor: Option<&str>,
    stroked: bool,
    strokecolor: Option<&str>,
    strokeweight: Option<&str>,
    child: impl Fn(&str) -> Option<&'a El>,
) -> wordcraft_doc::wordart::TextEffects {
    use wordcraft_doc::effects::{ShadowExtra, ShadowTransform};
    use wordcraft_doc::wordart::{TextEffects, TextFill, TextOutline};
    let truthy = |v: &str| matches!(v.trim(), "t" | "true" | "1");
    let off = |e: Option<&El>| e.and_then(|e| e.attr("on")).is_some_and(|v| !truthy(v));
    // Transparency in percent from an element's `opacity` (fully opaque by default).
    let transparency = |e: Option<&El>| (1.0 - e.and_then(|e| e.attr("opacity")).and_then(vml_opacity).unwrap_or(1.0)) * 100.0;
    let fill_el = child("v:fill");
    let fill = if !filled || off(fill_el) {
        TextFill::None
    } else {
        TextFill::Solid { color: fillcolor.and_then(vml_color).unwrap_or(Rgb::WHITE), transparency: transparency(fill_el) }
    };
    let stroke_el = child("v:stroke");
    let outline = (stroked && !off(stroke_el)).then(|| TextOutline {
        color: Some(stroke_el.and_then(|s| s.attr("color")).or(strokecolor).and_then(vml_color).unwrap_or(Rgb::BLACK)),
        width: stroke_el
            .and_then(|s| s.attr("weight"))
            .or(strokeweight)
            .and_then(|v| measure(v, 1.0))
            .map_or(0.75, wordcraft_geom::finite)
            .clamp(0.0, wordcraft_doc::wordart::MAX_OUTLINE),
        transparency: transparency(stroke_el),
    });
    // Shadow colour keywords: the letters' line colour (when outlined) or fill colour.
    let fill_color = match &fill {
        TextFill::Solid { color, .. } => Some(*color),
        _ => None,
    };
    let line_color = outline.and_then(|o| o.color);
    let shadow_el = child("v:shadow").filter(|s| s.attr("on").is_some_and(truthy));
    let kind = shadow_el.map(|s| s.attr("type").map_or_else(String::new, |t| t.trim().to_ascii_lowercase()));
    let (mut shadow, mut shadow_extra) = (None, None);
    if let (Some(s), Some(kind)) = (shadow_el, kind.as_deref())
        && matches!(kind, "" | "single" | "double" | "emboss" | "perspective")
    {
        let max = crate::units::MAX_LEN_PT;
        let len = |v: &str| measure(v, 1.0).map_or(0.0, wordcraft_geom::finite).clamp(-max, max);
        let pair = |name: &str, d: f32| match s.attr(name) {
            Some(o) => {
                let (x, y) = o.split_once(',').unwrap_or((o, ""));
                (len(x), len(y))
            }
            None => (d, d),
        };
        let (dx, dy) = pair("offset", 2.0);
        let keyword = |k: &str| match k.to_ascii_lowercase().as_str() {
            "lineorfill" => line_color.or(fill_color),
            "fill" => fill_color,
            "line" => line_color,
            _ => None,
        };
        let color = s.attr("color").and_then(|c| vml_color_expr(c, keyword)).unwrap_or(Rgb(0x80, 0x80, 0x80));
        let transparency = transparency(Some(s)).clamp(0.0, 100.0);
        // The second copy's colour: `color2` when a plain colour, else the first copy's lightened
        // (VML's "shadow add(102)").
        let color2 = || {
            s.attr("color2")
                .and_then(|c| vml_color_expr(c, |k| k.eq_ignore_ascii_case("shadow").then_some(color)))
                .unwrap_or_else(|| lighten(color, 102))
        };
        let copy = |(dx, dy): (f32, f32)| wordcraft_doc::effects::ShadowCopy { dx, dy, color: color2(), transparency };
        shadow_extra = match kind {
            "double" => Some(ShadowExtra { second: Some(copy(pair("offset2", -2.0))), transform: None }),
            "emboss" => Some(ShadowExtra { second: Some(copy((-dx, -dy))), transform: None }),
            "perspective" => {
                let d = ShadowTransform::default();
                let mut matrix = d.matrix;
                let items = s.attr("matrix").unwrap_or("");
                for (m, v) in matrix.iter_mut().zip(items.split(',')) {
                    if let Some(f) = vml_fraction(v).filter(|_| !v.trim().is_empty()) {
                        *m = f;
                    }
                }
                let mut origin = d.origin;
                for (o, v) in origin.iter_mut().zip(s.attr("origin").unwrap_or("").split(',')) {
                    *o = vml_fraction(v).unwrap_or(0.0);
                }
                Some(ShadowExtra { second: None, transform: Some(ShadowTransform { matrix, origin }) })
            }
            _ => None,
        };
        shadow = Some(wordcraft_doc::effects::Shadow {
            color,
            transparency,
            blur: 0.0,
            distance: dx.hypot(dy),
            angle: dy.atan2(dx).to_degrees().rem_euclid(360.0),
            rot_with_shape: false,
            ..Default::default()
        });
    }
    TextEffects { fill: Some(fill), outline, shadow, shadow_extra, ..TextEffects::default() }.sanitized()
}

/// `c` with `n` added to each channel (VML's `add(n)`), clamped to 255.
fn lighten(c: Rgb, n: u8) -> Rgb {
    Rgb(c.0.saturating_add(n), c.1.saturating_add(n), c.2.saturating_add(n))
}

/// A VML colour or colour expression (as shadow colours are written, e.g. "lineOrFill
/// darken(153)", "shadow add(102)"): a plain colour or a keyword (`keyword` gives its colour),
/// then optionally `darken(n)` (each channel scaled by n/255), `lighten(n)` (moved toward white
/// likewise) or `add(n)`.
fn vml_color_expr(v: &str, keyword: impl Fn(&str) -> Option<Rgb>) -> Option<Rgb> {
    let v = v.trim();
    let (base, rest) = v.split_once(char::is_whitespace).unwrap_or((v, ""));
    let c = vml_color(base).or_else(|| keyword(base))?;
    let rest = rest.trim();
    let Some((op, arg)) = rest.split_once('(') else { return Some(c) };
    let Some(n) = arg.trim_end().strip_suffix(')').and_then(|n| n.trim().parse::<f32>().ok()).filter(|n| n.is_finite()) else { return Some(c) };
    let n = n.clamp(0.0, 255.0);
    let ch = |x: u8, f: &dyn Fn(f32) -> f32| f(f32::from(x)).round().clamp(0.0, 255.0) as u8;
    let map = |f: &dyn Fn(f32) -> f32| Rgb(ch(c.0, f), ch(c.1, f), ch(c.2, f));
    Some(match op.trim().to_ascii_lowercase().as_str() {
        "darken" => map(&|x| x * n / 255.0),
        "lighten" => map(&|x| 255.0 - (255.0 - x) * n / 255.0),
        "add" => map(&|x| x + n),
        _ => c,
    })
}

/// One stroke property as Word resolves it: the shape's own `v:stroke` attribute `name`, then the
/// shape's attribute `shape_attr` (`stroked`, `strokecolor`), then the same two on its shapetype.
fn vml_stroke_prop<'a>(shape: &'a El, shapetype: Option<&'a El>, name: &str, shape_attr: Option<&str>) -> Option<&'a str> {
    let level = move |e: &'a El| e.child("v:stroke").and_then(|s| s.attr(name)).or_else(move || shape_attr.and_then(|a| e.attr(a)));
    level(shape).or_else(|| shapetype.and_then(level))
}

/// A VML shape's turn: `rotation` in degrees, or 65536ths of one with an `fd` suffix; `flip`: `x`
/// and/or `y`.
fn vml_spin(style: &str) -> wordcraft_geom::Spin {
    let get = |k: &str| vml_style(style, k);
    let rot = get("rotation").and_then(|v| match v.strip_suffix("fd") {
        Some(fd) => fd.trim().parse::<f32>().ok().map(|f| f / 65_536.0),
        None => v.trim().parse::<f32>().ok(),
    });
    let flip = get("flip").unwrap_or("");
    wordcraft_geom::Spin::new(rot.unwrap_or(0.0), flip.contains('x'), flip.contains('y'))
}
