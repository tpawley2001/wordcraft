use super::object::ink_name;
use super::{
    AltText, Anchor, Fill, Float, GradientFlip, GradientKind, InlineObject, PartRels, PathShape, Rgb, ShapeEffects, ShapeKind, W, Wrap, Writer, emu,
    n, rt,
};

pub(super) struct DrawingInfo<'a> {
    pub float: &'a Float,
    pub size: (f32, f32),
    pub docpr: &'a str,
    pub name: &'a str,
    pub alt: &'a str,
    /// The drawing's hyperlink (`a:hlinkClick`), see [`Writer::drawing_link`].
    pub link: Option<&'a DrawingLink>,
    /// Our mark of a group read from a VML shape filled with a picture, in its `wp:docPr`.
    pub picture_fill: bool,
}

/// The hyperlink a drawing carries on itself (`wp:docPr/a:hlinkClick`): its relationship id and
/// its ScreenTip (`tooltip`, ECMA-376 Part 1 §20.1.2.2.24), the run's `link_tip`.
pub(super) struct DrawingLink {
    pub rid: String,
    pub tip: Option<Box<str>>,
}

/// The drawing id, placement and hyperlink of one group member. A drawing on its own keeps
/// its link on `wp:docPr` instead.
pub(super) struct MemberInfo<'a> {
    pub id: Option<&'a str>,
    pub off: (f32, f32),
    pub link: Option<&'a DrawingLink>,
}

impl Writer<'_> {
    /// A group member's own hyperlink relationship. A member has no run of its own, so even a
    /// place in the document (`#name`) is written as its own hyperlink relationship.
    pub(super) fn member_link(target: Option<&str>, rels: &mut PartRels) -> Option<DrawingLink> {
        let url = target.filter(|url| !url.is_empty())?;
        Some(DrawingLink { rid: rels.add(rt::HYPERLINK, url, true), tip: None })
    }

    /// The relationship of the hyperlink a drawing in a run with `props` carries on itself, as
    /// Word writes a picture's link (`wp:docPr/a:hlinkClick`, #5267): a web or file address. A
    /// link to a place in the document (`#name`) is only the `w:hyperlink` around the run. The
    /// run's ScreenTip goes with it, as Word writes it.
    pub(super) fn drawing_link(props: &wordcraft_doc::CharProps, rels: &mut PartRels) -> Option<DrawingLink> {
        let url = props.link.as_deref().filter(|l| !l.is_empty() && !l.starts_with('#'))?;
        let tip = props.link_tip.clone().filter(|t| !t.is_empty());
        Some(DrawingLink { rid: rels.add(rt::HYPERLINK, url, true), tip })
    }

    /// A picture's `pic:pic` (the image in `media/{file}`), placed and linked as `member` says.
    pub(super) fn pic(&mut self, w: &mut W, o: &InlineObject, file: &str, member: MemberInfo<'_>, rels: &mut PartRels) {
        let InlineObject::Image { media, w: iw, h: ih, alt, crop, float, fx, .. } = o else { return };
        // A picture linked to a file (ECMA-376 §20.1.8.13 `r:link`): an external relationship to
        // it, and no media part.
        // A picture whose part was missing from its file: no relationship at all (`<a:blip/>`),
        // as Word saves it; both of CT_Blip's relationship attributes are optional.
        let link = self
            .doc
            .linked_media
            .get(media)
            .map(String::as_str)
            .or_else(|| self.doc.missing_media.contains(media).then_some(""))
            .filter(|_| !self.doc.media.contains_key(media));
        let (blip, rid, file) = match link {
            Some(target) => {
                let name = target.rsplit(['\\', '/']).next().filter(|n| !n.is_empty()).unwrap_or("Picture");
                ("r:link", (!target.is_empty()).then(|| rels.add(rt::IMAGE, &link_target(target), true)), name.to_string())
            }
            None => {
                self.used_media.insert(media.clone());
                ("r:embed", Some(rels.add(rt::IMAGE, &format!("media/{file}"), false)), file.to_string())
            }
        };
        // Its SVG version ([MS-ODRAWXML] 2.26.1.1), a part of its own beside the PNG fallback.
        let svg = link
            .is_none()
            .then(|| self.doc.svg_media.get(media))
            .flatten()
            .filter(|k| self.doc.media.contains_key(*k))
            .and_then(|k| self.media_files.get(k).map(|f| (k.clone(), f.clone())))
            .map(|(key, svg_file)| {
                self.used_media.insert(key);
                rels.add(rt::IMAGE, &format!("media/{svg_file}"), false)
            });
        let file = file.as_str();
        w.open("pic:pic", &[]);
        w.open("pic:nvPicPr", &[]);
        nv_props(w, "pic:cNvPr", (member.id.unwrap_or("0"), file), alt, &float.alt, (float.hidden, false), member.link);
        w.open("pic:cNvPicPr", &[]);
        w.empty("a:picLocks", &[("noChangeAspect", "1"), ("noChangeArrowheads", "1")]);
        w.close("pic:cNvPicPr");
        w.close("pic:nvPicPr");
        w.open("pic:blipFill", &[]);
        // Brightness, contrast and transparency (#1711, #1766) as `a:blip` effects (ECMA-376
        // §20.1.8.13 CT_Blip: an unbounded choice of effects, in any order).
        let fx = fx.clamped();
        let attrs: Vec<(&str, &str)> = rid.as_deref().map(|rid| (blip, rid)).into_iter().collect();
        if !fx.changes_pixels() && fx.transparency == 0 && svg.is_none() {
            w.empty("a:blip", &attrs);
        } else {
            w.open("a:blip", &attrs);
            if fx.transparency != 0 {
                w.empty("a:alphaModFix", &[("amt", &n(i64::from(100_000 - fx.transparency)))]);
            }
            if fx.bright != 0 || fx.contrast != 0 {
                w.empty("a:lum", &[("bright", &n(i64::from(fx.bright))), ("contrast", &n(i64::from(fx.contrast)))]);
            }
            // The extension list comes after the effects (CT_Blip).
            if let Some(svg) = &svg {
                w.open("a:extLst", &[]);
                w.open("a:ext", &[("uri", crate::xml::SVG_BLIP_EXT)]);
                w.empty("asvg:svgBlip", &[("xmlns:asvg", crate::xml::SVG_BLIP_NS), ("r:embed", svg)]);
                w.close("a:ext");
                w.close("a:extLst");
            }
            w.close("a:blip");
        }
        if crop.iter().any(|c| wordcraft_geom::finite(*c) != 0.0) {
            let c = |v: f32| n((wordcraft_geom::finite(v).clamp(-1.0, 1.0) * 100_000.0).round() as i64);
            w.empty("a:srcRect", &[("l", &c(crop[0])), ("t", &c(crop[1])), ("r", &c(crop[2])), ("b", &c(crop[3]))]);
        }
        w.open("a:stretch", &[]);
        w.empty("a:fillRect", &[]);
        w.close("a:stretch");
        w.close("pic:blipFill");
        w.open("pic:spPr", &[("bwMode", "auto")]);
        xfrm(w, member.off, *iw, *ih, float.spin());
        w.open("a:prstGeom", &[("prst", "rect")]);
        w.empty("a:avLst", &[]);
        w.close("a:prstGeom");
        // A soft edge (§20.1.8.53), after the geometry in CT_ShapeProperties' order.
        if let Some(radius) = fx.soft_edge_emu {
            w.open("a:effectLst", &[]);
            w.empty("a:softEdge", &[("rad", &n(i64::from(radius)))]);
            w.close("a:effectLst");
        }
        w.close("pic:spPr");
        w.close("pic:pic");
    }

    /// A shape's or text box's `wps:wsp`, at `member.off` in its group (or 0, 0). In a group it
    /// carries its own `wps:cNvPr` with drawing id `member.id` and the member's own link.
    pub(super) fn wsp(&mut self, w: &mut W, o: &InlineObject, member: MemberInfo<'_>, rels: &mut PartRels, depth: usize) {
        let InlineObject::Shape { kind, w: sw, h: sh, fill, stroke, stroke_width, story, effects, float, freeform, extra } = o else { return };
        let geom = freeform.as_deref().filter(|_| *kind == ShapeKind::Freeform);
        w.open("wps:wsp", &[]);
        if let Some(id) = member.id {
            let name = shape_name(*kind, freeform.as_deref(), id);
            nv_props(w, "wps:cNvPr", (id, &name), &float.alt.text, &float.alt, (float.hidden, false), member.link);
        }
        if kind.is_connector() {
            // A connector's glued ends (ECMA-376 §20.1.2.2.8 `cNvCxnSpPr`).
            let ends = [("a:stCxn", extra.start), ("a:endCxn", extra.end)];
            if ends.iter().any(|(_, e)| e.is_some()) {
                w.open("wps:cNvCnPr", &[]);
                for (tag, e) in ends {
                    if let Some(e) = e {
                        w.empty(tag, &[("id", &e.id.to_string()), ("idx", &e.site.to_string())]);
                    }
                }
                w.close("wps:cNvCnPr");
            } else {
                w.empty("wps:cNvCnPr", &[]);
            }
        } else if *kind == ShapeKind::TextBox {
            w.empty("wps:cNvSpPr", &[("txBox", "1")]);
        } else {
            w.empty("wps:cNvSpPr", &[]);
        }
        w.open("wps:spPr", &[]);
        xfrm(w, member.off, *sw, *sh, float.spin());
        let prst = match kind {
            ShapeKind::Rectangle | ShapeKind::TextBox | ShapeKind::Freeform => "rect",
            ShapeKind::RoundedRectangle => "roundRect",
            ShapeKind::Ellipse => "ellipse",
            ShapeKind::FlowchartOr => "flowChartOr",
            ShapeKind::Triangle => "triangle",
            ShapeKind::RightTriangle => "rtTriangle",
            ShapeKind::Diamond => "diamond",
            ShapeKind::Line => "line",
            ShapeKind::StraightConnector => "straightConnector1",
            ShapeKind::ElbowConnector => "bentConnector3",
            ShapeKind::CurvedConnector => "curvedConnector3",
            ShapeKind::Arrow => "rightArrow",
            ShapeKind::ArrowLeft => "leftArrow",
            ShapeKind::ArrowUp => "upArrow",
            ShapeKind::ArrowDown => "downArrow",
            ShapeKind::ArrowLeftRight => "leftRightArrow",
            ShapeKind::ArrowUpDown => "upDownArrow",
            ShapeKind::Heart => "heart",
            ShapeKind::Frame => "frame",
            ShapeKind::Hexagon => "hexagon",
            ShapeKind::Octagon => "octagon",
            ShapeKind::Pentagon => "pentagon",
            ShapeKind::Parallelogram => "parallelogram",
            ShapeKind::Trapezoid => "trapezoid",
            ShapeKind::Plus => "plus",
            ShapeKind::Chevron => "chevron",
            ShapeKind::Decagon => "decagon",
            ShapeKind::FlowchartPreparation => "flowChartPreparation",
            // Each star writes back the preset it was read from (`star4` … `star32`).
            ShapeKind::Star
            | ShapeKind::Star4
            | ShapeKind::Star6
            | ShapeKind::Star7
            | ShapeKind::Star8
            | ShapeKind::Star10
            | ShapeKind::Star12
            | ShapeKind::Star16
            | ShapeKind::Star24
            | ShapeKind::Star32 => kind.star_preset().unwrap_or("star5"),
            ShapeKind::Can => "can",
            ShapeKind::Cube => "cube",
            ShapeKind::FlowchartMagneticDisk => "flowChartMagneticDisk",
        };
        match geom {
            Some(f) => cust_geom(w, f, *sw, *sh, extra.text_rect.and_then(wordcraft_doc::connector::TextRect::sanitized)),
            None => prst_geom(w, *kind, prst, extra),
        }
        let alpha = geom.map_or(1.0, |f| f.alpha);
        let ink = geom.is_some_and(|f| f.is_ink());
        // A picture fill (ECMA-376 §20.1.8.14), stretched over the shape, in place of a colour.
        let picture =
            extra.picture.as_ref().filter(|_| !ink && !kind.is_open()).and_then(|m| self.media_files.get(m).cloned().map(|file| (m.clone(), file)));
        if let Some((media, file)) = picture {
            let rid = rels.add(rt::IMAGE, &format!("media/{file}"), false);
            self.used_media.insert(media);
            w.open("a:blipFill", &[("rotWithShape", "1")]);
            w.empty("a:blip", &[("r:embed", &rid)]);
            if extra.picture_tile {
                // At the picture's own size from the box's top-left corner (§20.1.8.58).
                w.empty("a:tile", &[("tx", "0"), ("ty", "0"), ("sx", "100000"), ("sy", "100000"), ("flip", "none"), ("algn", "tl")]);
            } else {
                w.open("a:stretch", &[]);
                w.empty("a:fillRect", &[]);
                w.close("a:stretch");
            }
            w.close("a:blipFill");
        } else {
            write_fill(w, fill.as_ref().filter(|_| !ink && !kind.is_open()));
        }
        match stroke {
            Some(c) => {
                let width = emu(stroke_width.clamp(0.0, 100.0));
                let cap = if ink { "rnd" } else { extra.cap.ooxml() };
                let ln: &[(&str, &str)] = if ink || !extra.cap.is_flat() { &[("w", width.as_str()), ("cap", cap)] } else { &[("w", width.as_str())] };
                w.open("a:ln", ln);
                // An outline gradient read from a file, while the outline keeps its colour (#1500).
                let grad = extra.outline_fill.as_ref().filter(|f| !ink && f.main_color() == *c);
                if grad.is_some() {
                    write_fill(w, grad);
                } else {
                    w.open("a:solidFill", &[]);
                    if alpha < 1.0 {
                        w.open("a:srgbClr", &[("val", &c.hex())]);
                        w.empty("a:alpha", &[("val", &n((alpha.clamp(0.0, 1.0) * 100_000.0).round() as i64))]);
                        w.close("a:srgbClr");
                    } else {
                        w.empty("a:srgbClr", &[("val", &c.hex())]);
                    }
                    w.close("a:solidFill");
                }
                line_dash(w, &extra.dash);
                if ink {
                    w.empty("a:round", &[]);
                }
                arrow_ends(w, extra);
                w.close("a:ln");
            }
            None => {
                let cap = extra.cap.ooxml();
                let ln: &[(&str, &str)] = if extra.cap.is_flat() { &[] } else { &[("cap", cap)] };
                w.open("a:ln", ln);
                w.empty("a:noFill", &[]);
                line_dash(w, &extra.dash);
                w.close("a:ln");
            }
        }
        effect_list(w, effects);
        bevel_3d(w, effects);
        w.close("wps:spPr");
        // Its text, within the same bounds layout shows boxes inside boxes with. A box linked
        // from another (Create Link) shows the rest of that box's text: it names the chain and
        // its place in it instead.
        let part = (*story).and_then(|id| self.doc.parts.get(&id).filter(|p| p.kind == wordcraft_doc::PartKind::TextBox).map(|p| (id, p)));
        let link = part.and_then(|(id, _)| self.txbx_links.get(&id).copied());
        if self.in_txbx > 0 {
            // Inside a text box: no text box of its own; its text follows as paragraphs.
            if let Some((id, _)) = part {
                self.flattened.push(id);
            }
        } else if let Some((n, seq)) = link.filter(|(_, seq)| *seq > 0) {
            w.empty("wps:linkedTxbx", &[("id", &n.to_string()), ("seq", &seq.to_string())]);
        } else if let Some((id, part)) = part
            && self.boxes.enter(id)
        {
            match link {
                Some((n, _)) => w.open("wps:txbx", &[("id", &n.to_string())]),
                None => w.open("wps:txbx", &[]),
            }
            w.open("w:txbxContent", &[]);
            w.begin_comment_story();
            self.in_txbx += 1;
            if self.written_boxes.insert(id) {
                // A box whose anchor is deleted goes with it: its text is written deleted too,
                // in `w:del` / `w:delText` (§17.13.5.14), where readers look for deleted text.
                // Shapes inside it are written with their own anchors' tracking.
                let del = self.box_del.take();
                let blocks = match del {
                    Some(del) => deleted_blocks(&part.blocks, del, 0),
                    None => part.blocks.clone(),
                };
                self.blocks(w, &blocks, rels, false, depth + 1);
                self.write_flattened(w, rels, depth + 1);
                self.box_del = del;
            } else {
                w.empty("w:p", &[]);
            }
            self.in_txbx = self.in_txbx.saturating_sub(1);
            w.end_comment_story();
            w.close("w:txbxContent");
            w.close("wps:txbx");
            self.boxes.leave();
        }
        // Text direction and alignment, when not the defaults.
        let body = part.map(|(_, p)| p.body).unwrap_or_default();
        let mut attrs: Vec<(&str, &str)> = body_flags(&body);
        // Internal margins, when the box has its own.
        let inset = body.inset.map(|i| i.map(|v| v.min(wordcraft_doc::MAX_TEXT_BOX_INSET).to_string()));
        if let Some(inset) = &inset {
            for (n, v) in ["lIns", "tIns", "rIns", "bIns"].into_iter().zip(inset) {
                attrs.push((n, v));
            }
        }
        let warp = extra.warp.as_ref().and_then(|t| t.sanitized());
        if warp.is_none() && !body.auto_fit {
            w.empty("wps:bodyPr", &attrs);
        } else {
            w.open("wps:bodyPr", &attrs);
            if let Some(warp) = &warp {
                text_warp(w, warp);
            }
            if body.auto_fit {
                w.empty("a:spAutoFit", &[]);
            }
            w.close("wps:bodyPr");
        }
        w.close("wps:wsp");
    }

    /// A `w:drawing` holding `graphic` (an `a:graphic`) in a frame of the object's size and place.
    pub(super) fn graphic_frame(&mut self, w: &mut W, info: DrawingInfo<'_>, graphic: &crate::xml::El) {
        w.open("w:drawing", &[]);
        let float = info.float;
        self.drawing_open(w, info);
        frame_pr(w, float, false);
        w.raw(&graphic.to_xml());
        drawing_close(w, float);
        w.close("w:drawing");
    }

    /// Open drawing `docpr` (`wp:inline` or `wp:anchor`) up to its `wp:docPr`, which carries our
    /// mark of a group read from a VML shape filled with a picture when `picture_fill`.
    pub(super) fn drawing_open(&mut self, w: &mut W, info: DrawingInfo<'_>) {
        let DrawingInfo { float, size: (iw, ih), docpr, name, alt, link, picture_fill } = info;
        // The name the drawing was read or renamed with; ink keeps the name its tool gives it.
        let name = if float.name.is_empty() || name.starts_with("Ink ") { name } else { float.name.as_str() };
        let (cx, cy) = (emu(iw.max(0.0)), emu(ih.max(0.0)));
        if float.wrap == Wrap::Inline {
            w.open("wp:inline", &[("distT", "0"), ("distB", "0"), ("distL", "0"), ("distR", "0")]);
        } else {
            let d = emu(float.dist.clamp(0.0, 1584.0));
            let (dt, db) = (emu(float.dist_top.clamp(0.0, 1584.0)), emu(float.dist_bottom.clamp(0.0, 1584.0)));
            // The stacking order read from the file is kept; objects without one stack in
            // document order above it.
            self.z = if float.z > 0 { float.z } else { self.z.saturating_add(1) };
            let behind = if float.wrap == Wrap::BehindText { "1" } else { "0" };
            w.open(
                "wp:anchor",
                &[
                    ("distT", &dt),
                    ("distB", &db),
                    ("distL", &d),
                    ("distR", &d),
                    ("simplePos", "0"),
                    ("relativeHeight", &self.z.to_string()),
                    ("behindDoc", behind),
                    ("locked", if float.lock_anchor { "1" } else { "0" }),
                    ("layoutInCell", if float.outside_cell { "0" } else { "1" }),
                    ("allowOverlap", if float.no_overlap { "0" } else { "1" }),
                ],
            );
            w.empty("wp:simplePos", &[("x", "0"), ("y", "0")]);
            let rel = |a: Anchor, horiz: bool| match (a, horiz) {
                (Anchor::Margin, _) => "margin",
                (Anchor::Page, _) => "page",
                (Anchor::InsideMargin, _) => "insideMargin",
                (Anchor::OutsideMargin, _) => "outsideMargin",
                (Anchor::LeftMargin, true) => "leftMargin",
                (Anchor::RightMargin, true) => "rightMargin",
                (Anchor::Character, true) => "character",
                (Anchor::TopMargin, false) => "topMargin",
                (Anchor::BottomMargin, false) => "bottomMargin",
                (Anchor::Line, false) => "line",
                (_, true) => "column",
                (_, false) => "paragraph",
            };
            for (tag, horiz, a, rf, off) in
                [("wp:positionH", true, float.h_align, float.h_rel, float.x), ("wp:positionV", false, float.v_align, float.v_rel, float.y)]
            {
                w.open(tag, &[("relativeFrom", rel(rf, horiz))]);
                match a {
                    Some(a) => w.leaf("wp:align", &[], a.ooxml(horiz)),
                    None => w.leaf("wp:posOffset", &[], &emu(off)),
                }
                w.close(tag);
            }
        }
        w.empty("wp:extent", &[("cx", &cx), ("cy", &cy)]);
        // Word's effect extent also covers a rotated object's overhang as Word measures it, unless
        // the file it came from kept none (see `Float::saved_effect_extent`).
        if let Some(ext) = float.saved_effect_extent(iw, ih) {
            let [el, et, er, eb] = ext.map(emu);
            w.empty("wp:effectExtent", &[("l", &el), ("t", &et), ("r", &er), ("b", &eb)]);
        }
        match float.wrap {
            Wrap::Inline => {}
            Wrap::Square => w.empty("wp:wrapSquare", &[("wrapText", float.wrap_text.ooxml())]),
            Wrap::Tight | Wrap::Through => {
                let tag = if float.wrap == Wrap::Tight { "wp:wrapTight" } else { "wp:wrapThrough" };
                w.open(tag, &[("wrapText", float.wrap_text.ooxml())]);
                // The object's own polygon, or its rectangle (the schema requires one).
                let s = wordcraft_doc::wrap::WRAP_SPACE;
                let (edited, pts) = match float.wrap_polygon.as_deref() {
                    Some(p) if p.points.len() >= 3 => (p.edited, p.points.clone()),
                    _ => (false, vec![[0, 0], [0, s], [s, s], [s, 0]]),
                };
                w.open("wp:wrapPolygon", &[("edited", if edited { "1" } else { "0" })]);
                // Closed: back to the start.
                for (i, [x, y]) in pts.iter().chain(pts.first()).enumerate() {
                    w.empty(if i == 0 { "wp:start" } else { "wp:lineTo" }, &[("x", &x.to_string()), ("y", &y.to_string())]);
                }
                w.close("wp:wrapPolygon");
                w.close(tag);
            }
            Wrap::TopAndBottom => w.empty("wp:wrapTopAndBottom", &[]),
            Wrap::BehindText | Wrap::InFrontOfText => w.empty("wp:wrapNone", &[]),
        }
        nv_props(w, "wp:docPr", (docpr, name), alt, &float.alt, (float.hidden, picture_fill), link);
    }
}

/// Close a drawing opened by `drawing_open`: a floating one's relative width and height
/// (`wp14:sizeRelH`, `wp14:sizeRelV`) go last in its `wp:anchor`, as Word writes them.
pub(super) fn drawing_close(w: &mut W, float: &Float) {
    if float.wrap == Wrap::Inline {
        w.close("wp:inline");
        return;
    }
    for (tag, pct, rel) in [("wp14:sizeRelH", "wp14:pctWidth", float.rel_w), ("wp14:sizeRelV", "wp14:pctHeight", float.rel_h)] {
        if let Some(r) = rel {
            w.open(tag, &[("relativeFrom", r.ooxml_from())]);
            w.leaf(pct, &[], &r.ooxml_pct().to_string());
            w.close(tag);
        }
    }
    w.close("wp:anchor");
}

/// Tables inside a deleted text box are marked this many levels deep (deeper ones are written
/// as they are: the bound only limits work on hostile nesting).
const MAX_DELETED_TABLE_DEPTH: usize = 16;

/// The blocks of a text box whose shape is deleted by `del`, with every run deleted by it. Runs
/// already deleted keep their own revision (a move source stays `w:moveFrom` / `w:t`).
fn deleted_blocks(blocks: &[std::sync::Arc<wordcraft_doc::Block>], del: u32, depth: usize) -> wordcraft_doc::Blocks {
    use wordcraft_doc::Block;
    blocks
        .iter()
        .map(|b| match &**b {
            Block::Para(p) => {
                let mut p = p.clone();
                let len = p.len();
                // Bounds are the paragraph's own, so this can't fail.
                let _ = p.format(0, len, &|c| {
                    if c.del.is_none() {
                        c.del = Some(del);
                    }
                });
                std::sync::Arc::new(Block::Para(p))
            }
            Block::Table(t) if depth < MAX_DELETED_TABLE_DEPTH => {
                let mut t = t.clone();
                for c in t.rows.iter_mut().flat_map(|r| r.cells.iter_mut()) {
                    c.blocks = deleted_blocks(&c.blocks, del, depth + 1);
                }
                std::sync::Arc::new(Block::Table(t))
            }
            _ => b.clone(),
        })
        .collect()
}

/// A shape's `cNvPr`/`docPr` name: ink is "Ink <pen> <id>" (and "#<order>" when its drawing
/// order is known), which reading looks for.
pub(super) fn shape_name(kind: ShapeKind, freeform: Option<&wordcraft_doc::freeform::Freeform>, id: &str) -> String {
    let f = freeform.filter(|_| kind == ShapeKind::Freeform);
    match (f.and_then(|f| f.ink), f.and_then(|f| f.order)) {
        // The drawing order rides along for Ink Replay: `Ink Pen 3 #12`.
        (Some(tool), Some(n)) => format!("Ink {} {id} #{n}", ink_name(tool)),
        (Some(tool), None) => format!("Ink {} {id}", ink_name(tool)),
        (None, _) => format!("Shape {id}"),
    }
}

/// A freeform's geometry as DrawingML custom geometry (`a:custGeom`): each path in EMUs of its
/// own coordinate space (the shape's size when it has none), from `a:moveTo` along `a:lnTo`.
fn cust_geom(w: &mut W, f: &wordcraft_doc::freeform::Freeform, sw: f32, sh: f32, text_rect: Option<wordcraft_doc::connector::TextRect>) {
    use wordcraft_doc::connector::TextRect;
    let (pw, ph) = (if f.w > 0.0 { f.w } else { sw.max(0.0) }, if f.h > 0.0 { f.h } else { sh.max(0.0) });
    w.open("a:custGeom", &[]);
    w.empty("a:avLst", &[]);
    w.empty("a:gdLst", &[]);
    w.empty("a:ahLst", &[]);
    w.empty("a:cxnLst", &[]);
    // The text rectangle (ECMA-376 §20.1.9.22): none for a shape that shows no text, else in EMUs
    // of the shape's extent.
    match text_rect {
        None => w.empty("a:rect", &[("l", "0"), ("t", "0"), ("r", "r"), ("b", "b")]),
        Some(TextRect::Hidden) => {}
        Some(TextRect::Frac { l, t, r, b }) => {
            let (sw, sh) = (sw.max(0.0), sh.max(0.0));
            let (l, t, r, b) = (emu(l * sw), emu(t * sh), emu(r * sw), emu(b * sh));
            w.empty("a:rect", &[("l", &l), ("t", &t), ("r", &r), ("b", &b)]);
        }
    }
    w.open("a:pathLst", &[]);
    let pt = |w: &mut W, tag: &str, [x, y]: [f32; 2]| {
        w.open(tag, &[]);
        w.empty("a:pt", &[("x", &emu(x)), ("y", &emu(y))]);
        w.close(tag);
    };
    for p in f.paths.iter().take(wordcraft_doc::freeform::MAX_PATHS) {
        let mut attrs = vec![("w", emu(pw)), ("h", emu(ph))];
        if !p.closed || f.is_ink() {
            attrs.push(("fill", "none".to_string()));
        }
        let attrs: Vec<(&str, &str)> = attrs.iter().map(|(k, v)| (*k, v.as_str())).collect();
        w.open("a:path", &attrs);
        for (i, xy) in p.pts.iter().take(wordcraft_doc::freeform::MAX_POINTS).enumerate() {
            pt(w, if i == 0 { "a:moveTo" } else { "a:lnTo" }, *xy);
        }
        // A tap: a zero-length line, so it shows as a dot.
        if let (1, Some(xy)) = (p.pts.len(), p.pts.first()) {
            pt(w, "a:lnTo", *xy);
        }
        if p.closed {
            w.empty("a:close", &[]);
        }
        w.close("a:path");
    }
    w.close("a:pathLst");
    w.close("a:custGeom");
}

/// Explicit DrawingML outline dashes, before joins and arrowheads.
fn line_dash(w: &mut W, dash: &wordcraft_doc::line_dash::LineDash) {
    use wordcraft_doc::line_dash::{LineDash, MAX_DASH_STOPS};
    if dash.is_solid() {
        return;
    }
    if let Some(preset) = dash.ooxml() {
        w.empty("a:prstDash", &[("val", preset)]);
        return;
    }
    if let LineDash::Custom(stops) = dash {
        if stops.is_empty() {
            return;
        }
        w.open("a:custDash", &[]);
        for (d, sp) in stops.iter().take(MAX_DASH_STOPS) {
            w.empty("a:ds", &[("d", &d.to_string()), ("sp", &sp.to_string())]);
        }
        w.close("a:custDash");
    }
}

/// A shape's `a:effectLst` (ECMA-376 Part 1 §20.1.8.26), children in schema order.
/// A line's arrowheads (`a:headEnd`, `a:tailEnd`, ECMA-376 §20.1.8.38 / §20.1.8.57).
fn arrow_ends(w: &mut W, extra: &wordcraft_doc::connector::ShapeExtra) {
    for (on, tag, style) in [(extra.arrow_start, "a:headEnd", extra.start_style), (extra.arrow_end, "a:tailEnd", extra.end_style)] {
        if on {
            w.empty(tag, &[("type", style.kind.ooxml()), ("w", style.width.ooxml()), ("len", style.length.ooxml())]);
        }
    }
}

/// A preset text warp (`a:prstTxWarp`, ECMA-376 §20.1.9.19) with its adjust values.
fn text_warp(w: &mut W, warp: &wordcraft_doc::wordart::TextWarp) {
    w.open("a:prstTxWarp", &[("prst", &warp.preset)]);
    if warp.adj.is_empty() {
        w.empty("a:avLst", &[]);
    } else {
        w.open("a:avLst", &[]);
        for (name, v) in &warp.adj {
            w.empty("a:gd", &[("name", name), ("fmla", &format!("val {v}"))]);
        }
        w.close("a:avLst");
    }
    w.close("a:prstTxWarp");
}

fn effect_list(w: &mut W, effects: &ShapeEffects) {
    let fx = effects.sanitized();
    if fx.shadow.is_none() && fx.glow.is_none() && fx.soft_edge.is_none() && fx.inner_shadow.is_none() && fx.reflection.is_none() {
        return;
    }
    let color = |w: &mut W, c: Rgb, transparency: f32| {
        let alpha = n(((100.0 - transparency.clamp(0.0, 100.0)) * 1000.0).round() as i64);
        w.open("a:srgbClr", &[("val", &c.hex())]);
        w.empty("a:alpha", &[("val", &alpha)]);
        w.close("a:srgbClr");
    };
    w.open("a:effectLst", &[]);
    if let Some(g) = fx.glow {
        w.open("a:glow", &[("rad", &emu(g.size))]);
        color(w, g.color, g.transparency);
        w.close("a:glow");
    }
    // CT_EffectList order (§20.1.8.26): innerShdw comes after glow and before outerShdw.
    if let Some(s) = fx.inner_shadow {
        let (blur, dist) = (emu(s.blur), emu(s.distance));
        let dir = n((s.angle * 60_000.0).round() as i64);
        let mut attrs: Vec<(&str, &str)> = vec![("blurRad", &blur)];
        if s.distance > 0.0 {
            attrs.extend([("dist", dist.as_str()), ("dir", dir.as_str())]);
        }
        w.open("a:innerShdw", &attrs);
        color(w, s.color, s.transparency);
        w.close("a:innerShdw");
    }
    if let Some(s) = fx.shadow {
        let dir = n((s.angle * 60_000.0).round() as i64);
        // Anchor scaling at the corner the shadow falls away from unless the shadow names one.
        let (dx, dy) = s.offset();
        let algn = s.align.unwrap_or(wordcraft_doc::effects::ShadowAlign::derived(dx, dy)).to_ooxml();
        let pct = |v: f32| n((v * 1000.0).round() as i64);
        let deg = |v: f32| n((v * 60_000.0).round() as i64);
        let (sx, sy, kx, ky) = (pct(s.scale_x), pct(s.scale_y), deg(s.skew_x), deg(s.skew_y));
        let (blur, dist) = (emu(s.blur), emu(s.distance));
        let mut attrs: Vec<(&str, &str)> = vec![("blurRad", &blur), ("dist", &dist), ("dir", &dir)];
        for (name, v, default) in [("sx", &sx, "100000"), ("sy", &sy, "100000"), ("kx", &kx, "0"), ("ky", &ky, "0")] {
            if v != default {
                attrs.push((name, v));
            }
        }
        attrs.push(("algn", algn));
        attrs.push(("rotWithShape", if s.rot_with_shape { "1" } else { "0" }));
        w.open("a:outerShdw", &attrs);
        color(w, s.color, s.transparency);
        w.close("a:outerShdw");
    }
    if let Some(r) = fx.reflection {
        // A mirror image under the shape (§20.1.8.50): flipped (`sy` -100%), straight down
        // (`dir` 90°), fading from `stA` at its top to `endA` at `endPos` of its height.
        let st_a = n(((100.0 - r.transparency) * 1000.0).round() as i64);
        let end_pos = n((r.size * 1000.0).round() as i64);
        w.empty(
            "a:reflection",
            &[
                ("blurRad", &emu(r.blur)),
                ("stA", &st_a),
                ("stPos", "0"),
                ("endA", "300"),
                ("endPos", &end_pos),
                ("dist", &emu(r.distance)),
                ("dir", "5400000"),
                ("sy", "-100000"),
                ("algn", "bl"),
                ("rotWithShape", "0"),
            ],
        );
    }
    if let Some(r) = fx.soft_edge {
        w.empty("a:softEdge", &[("rad", &emu(r))]);
    }
    w.close("a:effectLst");
}

/// A shape's 3-D Format and 3-D Rotation: `a:scene3d` then `a:sp3d` (ECMA-376 §20.1.4.1.26,
/// §20.1.5.12), schema defaults left out. A shape with only a top bevel gets a front camera and a
/// light from the top, which Word needs to light the bevel. Nothing without a bevel or 3-D data.
fn bevel_3d(w: &mut W, effects: &ShapeEffects) {
    let fx = effects.sanitized();
    if fx.bevel.is_none() && fx.three_d.is_none() {
        return;
    }
    let d = fx.three_d.unwrap_or_default();
    let rot = |w: &mut W, r: Option<wordcraft_doc::effects::Rotation3d>| {
        if let Some(r) = r {
            w.empty("a:rot", &[("lat", &r.lat.to_string()), ("lon", &r.lon.to_string()), ("rev", &r.rev.to_string())]);
        }
    };
    w.open("a:scene3d", &[]);
    let (fov, zoom) = (d.camera.fov.map(|v| v.to_string()), d.camera.zoom.map(|v| v.to_string()));
    let mut cam: Vec<(&str, &str)> = vec![("prst", d.camera.preset.id())];
    if let Some(v) = &fov {
        cam.push(("fov", v));
    }
    if let Some(v) = &zoom {
        cam.push(("zoom", v));
    }
    if d.camera.rot.is_some() {
        w.open("a:camera", &cam);
        rot(w, d.camera.rot);
        w.close("a:camera");
    } else {
        w.empty("a:camera", &cam);
    }
    let light = [("rig", d.light.rig.id()), ("dir", d.light.dir.id())];
    if d.light.rot.is_some() {
        w.open("a:lightRig", &light);
        rot(w, d.light.rot);
        w.close("a:lightRig");
    } else {
        w.empty("a:lightRig", &light);
    }
    w.close("a:scene3d");
    let (z, depth, contour) = (emu(d.z), emu(d.depth), emu(d.contour));
    let mut attrs: Vec<(&str, &str)> = Vec::new();
    for (name, v) in [("z", &z), ("extrusionH", &depth), ("contourW", &contour)] {
        if v != "0" {
            attrs.push((name, v));
        }
    }
    if d.material != wordcraft_doc::effects::Material::WarmMatte {
        attrs.push(("prstMaterial", d.material.id()));
    }
    let colors = [("a:extrusionClr", d.depth_color), ("a:contourClr", d.contour_color)];
    if fx.bevel.is_none() && d.bottom_bevel.is_none() && colors.iter().all(|c| c.1.is_none()) {
        w.empty("a:sp3d", &attrs);
        return;
    }
    w.open("a:sp3d", &attrs);
    if let Some(b) = fx.bevel {
        bevel(w, "a:bevelT", b);
    }
    if let Some(b) = d.bottom_bevel {
        bevel(w, "a:bevelB", b);
    }
    for (name, c) in colors {
        if let Some(c) = c {
            w.open(name, &[]);
            w.empty("a:srgbClr", &[("val", &c.hex())]);
            w.close(name);
        }
    }
    w.close("a:sp3d");
}

/// A bevel (`a:bevelT`, `a:bevelB`, ECMA-376 §20.1.5.3), the schema defaults (76200 EMU, circle)
/// left out.
fn bevel(w: &mut W, name: &str, b: wordcraft_doc::effects::Bevel) {
    let (bw, bh) = (emu(b.width), emu(b.height));
    let mut attrs: Vec<(&str, &str)> = Vec::new();
    if bw != "76200" {
        attrs.push(("w", &bw));
    }
    if bh != "76200" {
        attrs.push(("h", &bh));
    }
    if b.preset != wordcraft_doc::effects::BevelPreset::Circle {
        attrs.push(("prst", b.preset.id()));
    }
    w.empty(name, &attrs);
}

fn xfrm(w: &mut W, (x, y): (f32, f32), cw: f32, ch: f32, spin: wordcraft_geom::Spin) {
    w.open("a:xfrm", &spin_attrs(spin).iter().map(|(k, v)| (*k, v.as_str())).collect::<Vec<_>>());
    w.empty("a:off", &[("x", &emu(x)), ("y", &emu(y))]);
    w.empty("a:ext", &[("cx", &emu(cw.max(0.0))), ("cy", &emu(ch.max(0.0)))]);
    w.close("a:xfrm");
}

/// An `a:xfrm` holding only a rotation and flips.
pub(super) fn xfrm_spin_only(w: &mut W, spin: wordcraft_geom::Spin) {
    w.empty("a:xfrm", &spin_attrs(spin).iter().map(|(k, v)| (*k, v.as_str())).collect::<Vec<_>>());
}

/// The `a:xfrm` attributes of a rotation and flips (ECMA-376 §20.1.7.6: `rot` in 60000ths of a
/// degree, clockwise), none for an unturned object.
pub(in super::super) fn spin_attrs(spin: wordcraft_geom::Spin) -> Vec<(&'static str, String)> {
    let mut a = Vec::new();
    let rot = (wordcraft_geom::normalize_degrees(spin.deg) as f64 * 60_000.0).round() as i64 % 21_600_000;
    if rot != 0 {
        a.push(("rot", rot.to_string()));
    }
    if spin.flip_h {
        a.push(("flipH", "1".to_string()));
    }
    if spin.flip_v {
        a.push(("flipV", "1".to_string()));
    }
    a
}

/// A drawing's `wp:docPr` (or a group member's `pic:cNvPr`/`wps:cNvPr`, ECMA-376
/// `CT_NonVisualDrawingProps`) with its alt text `descr`, its title, and the decorative mark as
/// the `adec:decorative` extension ([MS-ODRAWXML]), and with `picture_fill` our mark of a group
/// read from a VML shape filled with a picture ([`crate::PICTURE_FILL_EXT`]) after it. A
/// description that is only the title (read from a file with no description) is not written
/// twice. `link` is the drawing's hyperlink (`a:hlinkClick`, the first child the schema allows)
/// with its ScreenTip.
pub(in super::super) fn nv_props(
    w: &mut W,
    tag: &str,
    (id, name): (&str, &str),
    descr: &str,
    alt: &AltText,
    (hidden, picture_fill): (bool, bool),
    link: Option<&DrawingLink>,
) {
    let mut attrs = vec![("id", id), ("name", name)];
    if descr != alt.title || descr.is_empty() {
        attrs.push(("descr", descr));
    }
    if !alt.title.is_empty() {
        attrs.push(("title", alt.title.as_str()));
    }
    if hidden {
        attrs.push(("hidden", "1"));
    }
    if !alt.decorative && !picture_fill && link.is_none() {
        w.empty(tag, &attrs);
        return;
    }
    w.open(tag, &attrs);
    if let Some(link) = link {
        let mut attrs = vec![("r:id", link.rid.as_str())];
        if let Some(tip) = link.tip.as_deref() {
            attrs.push(("tooltip", tip));
        }
        w.empty("a:hlinkClick", &attrs);
    }
    if alt.decorative || picture_fill {
        w.open("a:extLst", &[]);
        if alt.decorative {
            w.open("a:ext", &[("uri", crate::xml::DECORATIVE_EXT)]);
            w.empty("adec:decorative", &[("xmlns:adec", crate::xml::DECORATIVE_NS), ("val", "1")]);
            w.close("a:ext");
        }
        if picture_fill {
            w.open("a:ext", &[("uri", crate::PICTURE_FILL_EXT)]);
            w.empty("wcpf:pictureFill", &[("xmlns:wcpf", crate::PICTURE_FILL_EXT)]);
            w.close("a:ext");
        }
        w.close("a:extLst");
    }
    w.close(tag);
}

/// A shape's fill: `a:solidFill` (with `a:alpha` when transparent), `a:gradFill` with everything
/// read from the file, or `a:noFill`.
pub(super) fn write_fill(w: &mut W, f: Option<&Fill>) {
    let pct = |v: f32| n((v * 1000.0).round() as i64);
    let color = |w: &mut W, c: Rgb, transparency: f32| {
        if transparency > 0.0 {
            w.open("a:srgbClr", &[("val", &c.hex())]);
            w.empty("a:alpha", &[("val", &pct(100.0 - transparency))]);
            w.close("a:srgbClr");
        } else {
            w.empty("a:srgbClr", &[("val", &c.hex())]);
        }
    };
    let rect = |r: [f32; 4]| [("l", pct(r[0])), ("t", pct(r[1])), ("r", pct(r[2])), ("b", pct(r[3]))];
    match f.and_then(Fill::sanitized) {
        None => w.empty("a:noFill", &[]),
        Some(Fill::Solid { color: c, transparency }) => {
            w.open("a:solidFill", &[]);
            color(w, c, transparency);
            w.close("a:solidFill");
        }
        Some(Fill::Gradient(g)) => {
            // `rotWithShape` and `scaled` are written only when set: an absent one reads back off.
            let mut attrs = if g.rot_with_shape { vec![("rotWithShape", "1")] } else { vec![] };
            match g.flip {
                GradientFlip::None => {}
                GradientFlip::X => attrs.insert(0, ("flip", "x")),
                GradientFlip::Y => attrs.insert(0, ("flip", "y")),
                GradientFlip::Xy => attrs.insert(0, ("flip", "xy")),
            }
            w.open("a:gradFill", &attrs);
            w.open("a:gsLst", &[]);
            for s in &g.stops {
                w.open("a:gs", &[("pos", &pct(s.pos))]);
                color(w, s.color, s.transparency);
                w.close("a:gs");
            }
            w.close("a:gsLst");
            match g.kind {
                GradientKind::Linear { angle, scaled } => {
                    let ang = n((angle * 60_000.0).round() as i64);
                    let attrs: &[(&str, &str)] = if scaled { &[("ang", &ang), ("scaled", "1")] } else { &[("ang", &ang)] };
                    w.empty("a:lin", attrs)
                }
                GradientKind::Path { shape, focus } => {
                    let path = match shape {
                        PathShape::Circle => "circle",
                        PathShape::Rect => "rect",
                        PathShape::Shape => "shape",
                    };
                    w.open("a:path", &[("path", path)]);
                    let r = rect(focus);
                    w.empty("a:fillToRect", &r.iter().map(|(k, v)| (*k, v.as_str())).collect::<Vec<_>>());
                    w.close("a:path");
                }
            }
            if let Some(t) = g.tile {
                let r = rect(t);
                w.empty("a:tileRect", &r.iter().map(|(k, v)| (*k, v.as_str())).collect::<Vec<_>>());
            }
            w.close("a:gradFill");
        }
    }
}

/// A linked picture's relationship target: a local or network path as a `file:` URI, as Word
/// writes it; a URL as it is.
fn link_target(path: &str) -> String {
    let drive = matches!(path.as_bytes(), [d, b':', ..] if d.is_ascii_alphabetic());
    if drive || path.starts_with("\\\\") { format!("file:///{path}") } else { path.to_string() }
}

/// `wp:cNvGraphicFramePr`, with Lock aspect ratio (`a:graphicFrameLocks/@noChangeAspect`, ECMA-376
/// Part 1 §20.1.2.2.19) when the object keeps its proportions. `a` is declared on the part's root.
pub(super) fn frame_pr(w: &mut W, float: &Float, picture: bool) {
    if float.locks_aspect(picture) {
        w.open("wp:cNvGraphicFramePr", &[]);
        w.empty("a:graphicFrameLocks", &[("noChangeAspect", "1")]);
        w.close("wp:cNvGraphicFramePr");
    } else {
        w.empty("wp:cNvGraphicFramePr", &[]);
    }
}

/// `a:prstGeom` for preset `prst`: with a rounded rectangle's corner, a can's or cube's depth, or an elbow's or curve's
/// preset and adjust values as they were read.
fn prst_geom(w: &mut W, kind: ShapeKind, prst: &str, extra: &wordcraft_doc::connector::ShapeExtra) {
    // Normalized: a document's geometry didn't necessarily come through `ConnectorGeom::new`.
    let connector =
        extra.connector.as_ref().filter(|_| matches!(kind, ShapeKind::ElbowConnector | ShapeKind::CurvedConnector)).and_then(|c| c.normalized());
    let connector = connector.as_ref();
    let named;
    let prst = match connector {
        Some(c) => {
            named = format!("{}{}", if kind == ShapeKind::ElbowConnector { "bentConnector" } else { "curvedConnector" }, c.preset.clamp(2, 5));
            named.as_str()
        }
        None => prst,
    };
    w.open("a:prstGeom", &[("prst", prst)]);
    // A rounded rectangle's corner, or a can's or cube's depth as read (the drawing limits it).
    let adj = match kind {
        ShapeKind::RoundedRectangle => extra.corner.map(|c| c.min(wordcraft_doc::connector::MAX_CORNER)),
        ShapeKind::Can | ShapeKind::Cube => extra.corner.map(|c| c.min(10_000_000)),
        _ => None,
    };
    match (adj, connector) {
        (Some(c), _) => {
            w.open("a:avLst", &[]);
            let fmla = format!("val {c}");
            w.empty("a:gd", &[("name", "adj"), ("fmla", &fmla)]);
            w.close("a:avLst");
        }
        (None, Some(c)) if !c.adj.is_empty() => {
            w.open("a:avLst", &[]);
            for (k, v) in c.adj.iter().enumerate() {
                let (name, fmla) = (format!("adj{}", k + 1), format!("val {v}"));
                w.empty("a:gd", &[("name", &name), ("fmla", &fmla)]);
            }
            w.close("a:avLst");
        }
        _ => w.empty("a:avLst", &[]),
    }
    w.close("a:prstGeom");
}

/// `wps:bodyPr`'s text direction, alignment and keep-text-upright attributes, when not the defaults.
fn body_flags(body: &wordcraft_doc::TextBody) -> Vec<(&'static str, &'static str)> {
    let mut attrs = Vec::new();
    if body.vert != wordcraft_doc::props::TextVert::Horz {
        attrs.push(("vert", body.vert.ooxml()));
    }
    if body.anchor != wordcraft_doc::props::VAlign::Top {
        attrs.push(("anchor", wordcraft_doc::props::anchor_ooxml(body.anchor)));
    }
    if body.upright {
        attrs.push(("upright", "1"));
    }
    if body.no_wrap {
        attrs.push(("wrap", "none"));
    }
    attrs
}
