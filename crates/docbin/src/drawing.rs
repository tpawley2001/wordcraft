//! Floating shapes and pictures: the `PlcfSpa` anchors of the main document and the headers
//! ([MS-DOC] §2.8.27 PlcfSpa, §2.9.253 Spa) joined with the OfficeArt shapes they name, and the
//! text box stories (`PlcftxbxTxt`, §2.8.30) that fill text boxes.

use std::collections::HashMap;

use wordcraft_doc::connector::{ArrowKind, ArrowSize, ArrowStyle, ShapeExtra};
use wordcraft_doc::fill::Fill;
use wordcraft_doc::freeform::{Freeform, legacy_arc_path, legacy_circular_arrow_path};
use wordcraft_doc::legacy_arrows::legacy_arrow_path;
use wordcraft_doc::line_dash::LineDash;
use wordcraft_doc::para::{Anchor, Float, FloatAlign, GroupChild, InlineObject, ShapeKind, Wrap, WrapText};
use wordcraft_doc::props::{LineSpacing, Rgb, VAlign};
use wordcraft_doc::{Align, CharProps, Document, Paragraph, PartKind, TextColor, para_block};

use crate::media::Pictures;
use crate::officeart::{Node, Props, Sp};

/// Most anchors (and text box stories) read per PLC.
const MAX_ANCHORS: usize = 10_000;
/// `Spa` and `FTXBXS` record sizes.
const CB_SPA: usize = 26;
const CB_FTXBXS: usize = 22;
/// Largest frame or offset kept (points; 22 inches, Word's own limit for sizes).
const MAX_PT: f32 = 1584.0;
/// Deepest group nesting flattened.
const MAX_GROUP_DEPTH: usize = 8;
/// The WordArt shape types (`MSOSPT`): plain text (136) to can down (175).
const WORD_ART: std::ops::RangeInclusive<u16> = 136..=175;
/// Most characters of WordArt text kept (as the DOCX reader keeps of a VML `textpath`).
const MAX_WORD_ART_CHARS: usize = 200;

/// The (CP, data) entries of a PLC with `cb`-byte data elements, the trailing CP dropped.
fn plc(table: &[u8], (fc, lcb): (u32, u32), cb: usize) -> Vec<(u32, &[u8])> {
    let Some(blob) = table.get(fc as usize..(fc as usize).saturating_add(lcb as usize)) else { return Vec::new() };
    let n = blob.len().saturating_sub(4) / (4 + cb);
    let n = n.min(MAX_ANCHORS);
    let data_at = (n + 1) * 4;
    (0..n)
        .filter_map(|i| {
            let cp = u32::from_le_bytes(blob.get(i * 4..i * 4 + 4)?.try_into().ok()?);
            let at = data_at + i * cb;
            Some((cp, blob.get(at..at + cb)?))
        })
        .collect()
}

/// The text box stories of a `PlcftxbxTxt` (or `PlcfHdrtxbxTxt`): (shape spid, story CP range
/// relative to the text box subdocument).
///
/// The CPs of a well-formed PLC ascend, so the stories are disjoint. A story starting before
/// the end of the last one kept (a hostile table pointing many text boxes at the same text,
/// each read into its own part) is dropped: every subdocument CP becomes at most one story.
pub(crate) fn textbox_stories(table: &[u8], pair: Option<(u32, u32)>) -> Vec<(u32, (u32, u32))> {
    let Some(pair) = pair else { return Vec::new() };
    let Some(blob) = table.get(pair.0 as usize..(pair.0 as usize).saturating_add(pair.1 as usize)) else { return Vec::new() };
    let mut out = Vec::new();
    let mut kept_to = 0u32;
    for (i, (cp, ftxbxs)) in plc(table, pair, CB_FTXBXS).iter().enumerate() {
        // The story runs to the next entry's CP (the PLC's last CP for the last entry).
        let Some(end) = blob.get((i + 1) * 4..(i + 1) * 4 + 4).and_then(|b| b.try_into().ok()).map(u32::from_le_bytes) else { continue };
        let Some(lid) = ftxbxs.get(14..18).and_then(|b| b.try_into().ok()).map(u32::from_le_bytes) else { continue };
        if end > *cp && *cp >= kept_to && lid != 0 {
            out.push((lid, (*cp, end)));
            kept_to = end;
        }
    }
    out
}

/// What building the floating objects needs.
pub(crate) struct Build<'a> {
    /// The BLIP store and the stream holding BLIPs not embedded in it (WordDocument).
    pub(crate) bstore: &'a [&'a [u8]],
    pub(crate) delay: &'a [u8],
    /// Text box part ids by shape spid.
    pub(crate) stories: &'a HashMap<u32, u32>,
}

/// Where building the floating objects puts what it reads: pictures' media, and the text parts
/// of WordArt.
pub(crate) struct Out<'a> {
    pub(crate) pics: &'a mut Pictures,
    pub(crate) doc: &'a mut Document,
    /// The paragraphs the document may still have; WordArt lines are paragraphs too.
    pub(crate) paragraphs: &'a crate::ParaBudget,
}

/// The floating objects anchored by `PlcfSpa` (at `pair`), as (absolute anchor CP, object, the
/// room the shape takes beyond its frame when it sits in line with text: [`inline_reach`]),
/// sorted by CP. `cp_base` turns the PLC's CPs into absolute ones (the header subdocument's
/// start for `PlcSpaHdr`).
pub(crate) fn anchors(
    table: &[u8],
    pair: Option<(u32, u32)>,
    cp_base: u32,
    shapes: &HashMap<u32, Node>,
    b: &Build,
    sink: &mut Out,
) -> Vec<(u32, InlineObject, [f32; 4])> {
    let Some(pair) = pair else { return Vec::new() };
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (cp, spa) in plc(table, pair, CB_SPA) {
        let i32_at = |o: usize| spa.get(o..o + 4).and_then(|b| b.try_into().ok()).map(i32::from_le_bytes).unwrap_or(0);
        let spid = i32_at(0) as u32;
        let [xl, yt, xr, yb] = [4, 8, 12, 16].map(i32_at);
        let flags = spa.get(20..22).map(|b| u16::from_le_bytes([b[0], b[1]])).unwrap_or(0);
        let Some(node) = shapes.get(&spid) else { continue };
        // Word anchors each shape once. A repeated spid would build another copy of the shape,
        // and of every member of a group, per anchor (#3710).
        if !seen.insert(spid) {
            continue;
        }
        let tw = |v: i64| (v as f32 / 20.0).clamp(-2.0 * MAX_PT, 2.0 * MAX_PT);
        let (mut x, mut y) = (tw(xl as i64), tw(yt as i64));
        let (mut w, mut h) = (tw(xr as i64 - xl as i64).clamp(0.0, MAX_PT), tw(yb as i64 - yt as i64).clamp(0.0, MAX_PT));
        let sp = node.sp();
        let rot = wordcraft_geom::normalize_degrees(if sp.props.rot.is_finite() { sp.props.rot } else { 0.0 });
        // A shape turned by 45°–135° (or 225°–315°) is anchored by its turned bounds: the
        // unrotated frame has the other aspect, about the same centre.
        if (45.0..135.0).contains(&rot) || (225.0..315.0).contains(&rot) {
            x += (w - h) / 2.0;
            y += (h - w) / 2.0;
            std::mem::swap(&mut w, &mut h);
        }
        let mut float = spa_float(flags, &sp.props);
        float.x = x;
        float.y = y;
        float.rot = rot;
        float.flip_h = sp.flip_h();
        float.flip_v = sp.flip_v();
        let obj = match node {
            Node::Shape(sp) => leaf(sp, w, h, (1.0, 1.0), float, b, sink),
            Node::Group(sp, members) => group(sp, members, w, h, float, b, sink),
        };
        match obj {
            Some(obj) => out.push((cp_base.saturating_add(cp), obj, inline_reach(&sp.props))),
            None => sink.pics.dropped(cp_base.saturating_add(cp)),
        }
    }
    out.sort_by_key(|(cp, _, _)| *cp);
    out
}

/// The room a shape placed in line with text takes on its line beyond its frame (left, top,
/// right, bottom, points), as Word lays it out: its outline's width on every side, and on each
/// side a plain offset shadow points to, the offset and the outline's width again. Every value
/// is finite and within 0 to [`MAX_PT`]; a missing property takes its default.
pub(crate) fn inline_reach(p: &crate::officeart::Props) -> [f32; 4] {
    let pt = |emu: f32| emu / 12_700.0;
    // The outline is on unless `fLine` says otherwise, as for a floating shape's stroke; its
    // width defaults to 0.75 pt.
    let w = if p.line == Some(false) { 0.0 } else { p.line_width.map_or(0.75, |e| pt(e as f32)) };
    let w = if w.is_finite() { w.clamp(0.0, MAX_PT) } else { 0.0 };
    let mut reach = [w; 4];
    if p.shadow == Some(true) && p.shadow_type.unwrap_or(0) == 0 {
        let [dx, dy] = p.shadow_offset.map(|v| pt(v.unwrap_or(25_400) as f32));
        // (side when negative, side when positive): left/right, top/bottom.
        for (d, (neg, pos)) in [(dx, (0, 2)), (dy, (1, 3))] {
            let side = if d < 0.0 { neg } else { pos };
            if d != 0.0
                && let Some(r) = reach.get_mut(side)
            {
                *r += d.abs() + w;
            }
        }
    }
    reach.map(|v| if v.is_finite() { v.clamp(0.0, MAX_PT) } else { 0.0 })
}

/// Placement from a `Spa`'s flags (fHdr, bx, by, wr, wrk, fRcaSimple, fBelowText, fAnchorLock)
/// and the shape's position properties, which take precedence when present.
fn spa_float(flags: u16, p: &crate::officeart::Props) -> Float {
    let bx = (flags >> 1) & 3;
    let by = (flags >> 3) & 3;
    let wr = (flags >> 5) & 0xF;
    let wrk = (flags >> 9) & 0xF;
    let below = flags & (1 << 14) != 0;
    let wrap = match wr {
        1 => Wrap::TopAndBottom,
        3 => {
            if below {
                Wrap::BehindText
            } else {
                Wrap::InFrontOfText
            }
        }
        4 => Wrap::Tight,
        5 => Wrap::Through,
        _ => Wrap::Square,
    };
    // wrk: the sides text may use, for square (2), tight (4) and through (5) wrapping.
    let wrap_text = match (wr, wrk) {
        (2 | 4 | 5, 1) => WrapText::Left,
        (2 | 4 | 5, 2) => WrapText::Right,
        (2 | 4 | 5, 3) => WrapText::Largest,
        _ => WrapText::BothSides,
    };
    let h_rel = match p.posrelh.unwrap_or(bx as u32) {
        0 => Anchor::Margin,
        1 => Anchor::Page,
        3 => Anchor::Character,
        _ => Anchor::Column,
    };
    let v_rel = match p.posrelv.unwrap_or(by as u32) {
        0 => Anchor::Margin,
        1 => Anchor::Page,
        3 => Anchor::Line,
        _ => Anchor::Paragraph,
    };
    let align = |v: Option<u32>| match v {
        Some(1) => Some(FloatAlign::Start),
        Some(2) => Some(FloatAlign::Center),
        Some(3) => Some(FloatAlign::End),
        Some(4) => Some(FloatAlign::Inside),
        Some(5) => Some(FloatAlign::Outside),
        _ => None,
    };
    // Distances from text, EMUs; Word's defaults are 0.125" at the sides, none above and below.
    let emu = |v: Option<u32>, def: f32| v.map_or(def, |e| (e as f32 / 12_700.0).clamp(0.0, MAX_PT));
    let [dl, dt, dr, db] = p.wrap_dist;
    Float {
        wrap,
        wrap_text,
        h_rel,
        v_rel,
        h_align: align(p.posh),
        v_align: align(p.posv),
        dist: emu(dl, 9.0).max(emu(dr, 9.0)),
        dist_top: emu(dt, 0.0),
        dist_bottom: emu(db, 0.0),
        // Only Tight and Through wrapping follow the polygon.
        wrap_polygon: if matches!(wrap, Wrap::Tight | Wrap::Through) { p.wrap_polygon().map(std::sync::Arc::new) } else { None },
        // Layout in table cell off: placed as if the table weren't there.
        outside_cell: p.layout_in_cell == Some(false),
        ..Float::default()
    }
}

/// One shape as a picture or a drawn shape, `w` × `h` frame units: points, or a group's own
/// units for a member, `pt` points to the unit across and down.
fn leaf(sp: &Sp, w: f32, h: f32, pt: (f32, f32), float: Float, b: &Build, out: &mut Out) -> Option<InlineObject> {
    let p = &sp.props;
    if let Some(pib) = p.pib {
        let media = out.pics.bse(pib, b.bstore, b.delay)?;
        return Some(InlineObject::Image { media, w, h, alt: p.alt.clone(), float, crop: p.crop, fx: Default::default(), ole: None });
    }
    if WORD_ART.contains(&sp.spt) {
        return word_art(p, (w, h), pt, float, out);
    }
    let story = b.stories.get(&sp.spid).copied().filter(|_| sp.textbox || sp.spt == 202);
    // A freeform's path is not read: better left out than drawn as a box.
    if sp.spt == 0 {
        return None;
    }
    if sp.spt == 19 {
        return Some(legacy_arc(p, w, h, float, story));
    }
    let mut kind = wordcraft_doc::preset::legacy_preset_kind(sp.spt as u32).unwrap_or(ShapeKind::Rectangle);
    // Circular arrows (99, 100) are drawn at Word's default geometry, filled, in their box (the
    // head reaches past it on the right, as in Word); their adjust values are not read.
    let circular = matches!(sp.spt, 99 | 100);
    if circular {
        kind = ShapeKind::Freeform;
    }
    if story.is_some() && kind == ShapeKind::Rectangle {
        kind = ShapeKind::TextBox;
    }
    let line = matches!(kind, ShapeKind::Line | ShapeKind::StraightConnector | ShapeKind::ElbowConnector | ShapeKind::CurvedConnector);
    // Brackets and braces (85 to 88, bracket and brace pairs 185, 186) are unfilled unless
    // `fFilled` says otherwise, as Word's VML shapetypes for them say (`filled="f"`). They are
    // drawn as their box here, which a default fill would make an opaque block over the text.
    let unfilled = p.filled == Some(false) || (matches!(sp.spt, 85..=88 | 185 | 186) && p.filled != Some(true));
    let fill = if line || unfilled { None } else { Some(Fill::solid(p.fill_color.unwrap_or(Rgb::WHITE))) };
    let stroke = if p.line == Some(false) { None } else { Some(p.line_color.unwrap_or(Rgb::BLACK)) };
    let stroke_width = line_width(p);
    // Right-arrow callouts (78) and curved right arrows (102) have no shape kind of their own:
    // their default outline is drawn as a freeform, keeping fill, outline and text.
    let path = if circular { Some(legacy_circular_arrow_path(w, h)) } else { legacy_arrow_path(sp.spt as u32, w, h) };
    let freeform = path.map(|path| std::sync::Arc::new(Freeform { w, h, paths: vec![path], ..Freeform::default() }.sanitized()));
    if freeform.is_some() {
        kind = ShapeKind::Freeform;
    }
    Some(InlineObject::Shape { kind, w, h, fill, stroke, stroke_width, float, story, freeform, effects: Default::default(), extra: line_extra(p) })
}

/// The outline's width in points (`lineWidth` is in EMUs; Word's default is 0.75 pt). A line that
/// is off has none: the model's width is the room an outline takes from the shape's text, and
/// Word gives a .doc shape's line none while it is off (measured in Word for Windows with a .doc
/// it saved itself: text in a box whose 3 pt line is off starts where it does in a box without a
/// line, in a box whose 3 pt line is on 1.5 pt further in).
fn line_width(p: &Props) -> f32 {
    if p.line == Some(false) {
        return 0.0;
    }
    p.line_width.map_or(0.75, |e| (e as f32 / 12_700.0).clamp(0.0, 100.0))
}

/// The outline's dash style and arrowheads.
fn line_extra(p: &Props) -> ShapeExtra {
    ShapeExtra {
        dash: match p.line_dashing {
            1 => LineDash::SystemDash,
            2 => LineDash::SystemDot,
            3 => LineDash::SystemDashDot,
            4 => LineDash::SystemDashDotDot,
            5 => LineDash::Dot,
            6 => LineDash::Dash,
            7 => LineDash::LongDash,
            8 => LineDash::DashDot,
            9 => LineDash::LongDashDot,
            10 => LineDash::LongDashDotDot,
            _ => LineDash::Solid,
        },
        arrow_start: p.arrow_start != 0,
        arrow_end: p.arrow_end != 0,
        start_style: arrow_style(p.arrow_start, p.arrow_start_width, p.arrow_start_length),
        end_style: arrow_style(p.arrow_end, p.arrow_end_width, p.arrow_end_length),
        ..Default::default()
    }
}

/// Decode an OfficeArt line end, retaining default style when that end has no arrow.
fn arrow_style(kind: u32, width: Option<u32>, length: Option<u32>) -> ArrowStyle {
    if kind == 0 {
        return ArrowStyle::default();
    }
    let size = |value| match value {
        Some(0) => ArrowSize::Small,
        Some(2) => ArrowSize::Large,
        _ => ArrowSize::Medium,
    };
    ArrowStyle {
        kind: match kind {
            2 => ArrowKind::Stealth,
            3 => ArrowKind::Diamond,
            4 => ArrowKind::Oval,
            5 => ArrowKind::Arrow,
            _ => ArrowKind::Triangle,
        },
        width: size(width),
        length: size(length),
    }
}

/// An arc (`msosptArc`, type 19) as the open path from its start to its end angle
/// (`adjustValue`, `adjust2Value`, 16.16 degrees) in its `geoLeft`..`geoBottom` window. It is
/// never filled: drawn as its box, it was an opaque white block over the drawing.
fn legacy_arc(p: &Props, w: f32, h: f32, float: Float, story: Option<u32>) -> InlineObject {
    let angle = |v: Option<i32>, default: f32| v.map_or(default, |v| v as f32 / 65_536.0);
    let [gl, gt, gr, gb] = p.geo;
    let geo = [gl.unwrap_or(0), gt.unwrap_or(0), gr.unwrap_or(21_600), gb.unwrap_or(21_600)].map(|v| v as f32);
    let path = legacy_arc_path(angle(p.adjust[0], -90.0), angle(p.adjust[1], 0.0), geo, w, h);
    let freeform = Freeform { w, h, paths: vec![path], ..Freeform::default() }.sanitized();
    let stroke = if p.line == Some(false) { None } else { Some(p.line_color.unwrap_or(Rgb::BLACK)) };
    let stroke_width = line_width(p);
    InlineObject::Shape {
        kind: ShapeKind::Freeform,
        w,
        h,
        fill: None,
        stroke,
        stroke_width,
        float,
        story,
        freeform: Some(std::sync::Arc::new(freeform)),
        effects: Default::default(),
        extra: line_extra(p),
    }
}

/// A WordArt shape (`msosptTextPlainText` 136 to `msosptTextCanDown` 175) as a text box holding
/// its `gtextUNICODE` text, in its `gtextFont` and the shape's fill colour, with neither fill nor
/// outline: the letters are the art, so a filled box would hide them. The text is not bent to the
/// shape's warp. `None` (the shape left out) when it has no text, or the part cap or the
/// paragraph budget is reached. The frame `w` × `h` is in frame units, `pt` points each (a group
/// member's frame is in its group's units, but its text is sized in points).
fn word_art(p: &Props, (w, h): (f32, f32), pt: (f32, f32), float: Float, out: &mut Out) -> Option<InlineObject> {
    let text: String = p.gtext.chars().take(MAX_WORD_ART_CHARS).collect();
    let text = text.replace("\r\n", "\n");
    let lines: Vec<&str> = text.split(['\n', '\r']).collect();
    if text.trim().is_empty() || out.doc.parts.len() >= crate::MAX_PARTS {
        return None;
    }
    // Each line is a paragraph, charged to the document's paragraph budget like any other.
    if !lines.iter().all(|_| out.paragraphs.spend()) {
        return None;
    }
    let font = Some(p.gtext_font.chars().take(100).collect::<String>()).filter(|f| !f.trim().is_empty());
    // Word stretches the letters to fill the box. Without the font's metrics here, each line gets
    // its share of the height, but no more than lets its longest line fit the width at about
    // two-fifths of an em per letter, so a line isn't wrapped and cut off. Combining marks
    // (Arabic harakat, accents) take no width of their own.
    let letters = lines.iter().map(|l| l.chars().filter(|c| !is_mark(*c)).count()).max().unwrap_or(0).max(1);
    let (w_pt, h_pt) = (w * pt.0, h * pt.1);
    let size = (h_pt * 0.75 / lines.len() as f32).min(w_pt / (letters as f32 * 0.4));
    let size = if size.is_finite() { size.clamp(8.0, 200.0) } else { 8.0 };
    let color = if p.filled == Some(false) { p.line_color } else { p.fill_color };
    let props = CharProps {
        font: font.clone(),
        font_cs: font,
        size: Some(size),
        size_cs: Some(size),
        color: color.map(TextColor::Rgb),
        ..CharProps::default()
    };
    // Resize shape to fit text makes the box as tall as its text, which here is shorter than the
    // frame; Word keeps the frame, so the text after the shape keeps its place. Each line is at
    // least 1.2 em (a font's height, so a wrapped line adds about one line), and space before it
    // makes up the rest of its share of the frame's height.
    let line = size * 1.2;
    let room = h_pt / lines.len() as f32 - line;
    let room = if room.is_finite() { room.clamp(0.0, MAX_PT) } else { 0.0 };
    let blocks = lines
        .iter()
        .map(|text| {
            let mut para = Paragraph::with_text(text, props.clone());
            para.props.align = Some(Align::Center);
            para.props.space_before = Some(room);
            para.props.space_after = Some(0.0);
            para.props.line_spacing = Some(LineSpacing::AtLeast(line));
            para.mark = props.clone();
            para_block(para)
        })
        .collect();
    let id = out.doc.add_part(PartKind::TextBox, blocks);
    if let Some(part) = out.doc.parts.get_mut(&id) {
        part.body.anchor = VAlign::Center;
        part.body.inset = Some([0; 4]);
        // The size above is an estimate: a line wider than it allows wraps, and the box grows to
        // hold it rather than hide the text past its bottom.
        part.body.auto_fit = true;
    }
    Some(InlineObject::Shape {
        kind: ShapeKind::TextBox,
        w,
        h,
        fill: None,
        stroke: None,
        stroke_width: 0.0,
        float,
        story: Some(id),
        freeform: None,
        effects: Default::default(),
        extra: Default::default(),
    })
}

/// A combining mark that sits on the letter before it: combining diacritics, Arabic harakat and
/// Quranic marks, and Hebrew points.
fn is_mark(c: char) -> bool {
    matches!(c, '\u{0300}'..='\u{036F}' | '\u{0591}'..='\u{05C7}' | '\u{0610}'..='\u{061A}' | '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{06D6}'..='\u{06ED}')
}

/// A group: its members flattened into the group's own coordinate space (nested groups mapped
/// through their child anchors).
fn group(sp: &Sp, members: &[Node], w: f32, h: f32, float: Float, b: &Build, out: &mut Out) -> Option<InlineObject> {
    let [l, t, r, btm] = sp.group_space.unwrap_or([0, 0, 0, 0]);
    let (cw, ch) = ((r as f64 - l as f64) as f32, (btm as f64 - t as f64) as f32);
    let (ch_w, ch_h) = if cw > 0.0 && ch > 0.0 { (cw, ch) } else { (w.max(1.0), h.max(1.0)) };
    let mut children = Vec::new();
    // Map: outer = x0 + inner × s; the top group's space starts at its FSPGR origin.
    // Points to one unit of the group's own space, for the members' text.
    let pt = (w / ch_w, h / ch_h);
    members_into(members, (-(l as f32), -(t as f32), 1.0, 1.0), pt, 0, b, out, &mut children);
    if children.is_empty() {
        return None;
    }
    Some(InlineObject::Group { w, h, float, ch_w, ch_h, children, canvas: None, picture_fill: false })
}

fn members_into(nodes: &[Node], t: (f32, f32, f32, f32), pt: (f32, f32), depth: usize, b: &Build, sink: &mut Out, out: &mut Vec<GroupChild>) {
    let (x0, y0, sx, sy) = t;
    let fit = |v: f32| if v.is_finite() { v.clamp(-1e7, 1e7) } else { 0.0 };
    for n in nodes {
        if out.len() >= wordcraft_doc::para::MAX_GROUP_CHILDREN {
            return;
        }
        let sp = n.sp();
        let Some([l, t, r, btm]) = sp.child else { continue };
        let (ox, oy) = (l as f32, t as f32);
        let (ew, eh) = ((r as f64 - l as f64) as f32, (btm as f64 - t as f64) as f32);
        match n {
            Node::Group(_, members) => {
                if depth >= MAX_GROUP_DEPTH {
                    continue;
                }
                let [gl, gt, gr, gb] = sp.group_space.unwrap_or([l, t, r, btm]);
                let (gw, gh) = ((gr as f64 - gl as f64) as f32, (gb as f64 - gt as f64) as f32);
                let (kx, ky) = if gw > 0.0 && gh > 0.0 { (ew / gw, eh / gh) } else { (1.0, 1.0) };
                let nt = (fit(x0 + (ox - gl as f32 * kx) * sx), fit(y0 + (oy - gt as f32 * ky) * sy), fit(sx * kx), fit(sy * ky));
                members_into(members, nt, pt, depth + 1, b, sink, out);
            }
            Node::Shape(sp) => {
                let float = Float { rot: sp.props.rot, flip_h: sp.flip_h(), flip_v: sp.flip_v(), ..Float::default() };
                let (w, h) = (fit(ew * sx).max(0.0), fit(eh * sy).max(0.0));
                if let Some(obj) = leaf(sp, w, h, pt, float, b, sink) {
                    out.push(GroupChild { link: None, x: fit(x0 + ox * sx), y: fit(y0 + oy * sy), obj });
                }
            }
        }
    }
}

#[cfg(test)]
mod line_style_tests {
    use super::*;

    #[test]
    fn absent_arrows_ignore_sizes_and_unknown_values_use_defaults() {
        assert_eq!(arrow_style(0, Some(2), Some(0)), ArrowStyle::default());
        assert_eq!(arrow_style(u32::MAX, Some(u32::MAX), Some(3)), ArrowStyle::default());
        assert_eq!(arrow_style(1, None, None), ArrowStyle::default());
        for (value, kind) in [(3, ArrowKind::Diamond), (4, ArrowKind::Oval)] {
            let style = arrow_style(value, Some(0), Some(2));
            assert_eq!(style.kind, kind);
            assert_eq!(style.width, ArrowSize::Small);
            assert_eq!(style.length, ArrowSize::Large);
        }
    }
}
