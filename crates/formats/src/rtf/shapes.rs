//! RTF 1.9.1 shape instructions. Only the text story and its placement are interpreted;
//! unknown instructions remain outside the document flow.
use super::model::BoxLook;
use super::shape_picture::PicPlace;
use super::state::{Dest, Output};
use super::{Inline, Reader};
use wordcraft_doc::legacy_arrows::legacy_arrow_path;
use wordcraft_doc::para::{Anchor, Float, ShapeKind, Wrap, WrapText};
use wordcraft_doc::preset::legacy_preset_kind;

pub(super) struct Shape {
    depth: usize,
    text_depth: Option<usize>,
    parent: Option<Box<Output>>,
    blocks: Option<Vec<super::FBlock>>,
    rect: [i32; 4],
    float: Float,
    behind: bool,
    kind: ShapeKind,
    /// The `shapeType` property ([MS-ODRAW] MSOSPT), when given.
    spt: Option<u32>,
    /// The `fillColor` property, a COLORREF (red in the low byte).
    fill_color: Option<wordcraft_doc::props::Rgb>,
    look: BoxLook,
    name: String,
    value: String,
    /// Whether its `\shpinst` has been read.
    inst: bool,
    /// The placement a picture frame's picture takes (see [`super::shape_picture`]).
    pic: PicPlace,
    /// The depth of its `\shprslt` group while that holds a picture frame's picture.
    rslt_depth: Option<usize>,
    /// Its `\shpinst` came without a `\shp` of its own (a group's, or a stray one).
    bare: bool,
}

impl Shape {
    fn new(depth: usize) -> Self {
        Shape {
            depth,
            text_depth: None,
            parent: None,
            blocks: None,
            rect: [0; 4],
            float: Float { wrap: Wrap::InFrontOfText, v_rel: Anchor::Paragraph, ..Default::default() },
            behind: false,
            kind: ShapeKind::TextBox,
            spt: None,
            fill_color: None,
            look: BoxLook { inset: Some([7.2, 3.6, 7.2, 3.6]), ..Default::default() },
            name: String::new(),
            value: String::new(),
            inst: false,
            pic: PicPlace::default(),
            rslt_depth: None,
            bare: false,
        }
    }

    /// A picture frame (`shapeType` 75, or none given, with no text of its own): its result is
    /// the picture, which floats as the shape says.
    fn is_picture(&self) -> bool {
        self.blocks.is_none() && self.text_depth.is_none() && self.spt.is_none_or(|t| t == 75)
    }

    /// Whether it is a preset shape drawn even without text: its `shapeType` names a preset
    /// geometry ([MS-ODRAW] 2.4.24 MSOSPT, see [`legacy_preset_kind`]). Text boxes (202) without
    /// text, lines, picture frames, freeforms and WordArt are not.
    fn is_drawn_preset(&self) -> bool {
        !self.bare && self.spt.is_some_and(|t| !matches!(t, 20 | 32 | 202) && legacy_preset_kind(t).is_some())
    }

    /// Reads a placement word of `\shp` or `\shpinst`; whether it was one.
    fn place_word(&mut self, w: &str, p: Option<i32>) -> bool {
        if !self.pic.word(w, p) && w != "shpz" {
            return false;
        }
        let v = p.unwrap_or(0);
        match w {
            "shpleft" => self.rect[0] = v,
            "shptop" => self.rect[1] = v,
            "shpright" => self.rect[2] = v,
            "shpbottom" => self.rect[3] = v,
            "shpbxpage" => self.float.h_rel = Anchor::Page,
            "shpbxmargin" => self.float.h_rel = Anchor::Margin,
            "shpbxcolumn" => self.float.h_rel = Anchor::Column,
            "shpbypage" => self.float.v_rel = Anchor::Page,
            "shpbymargin" => self.float.v_rel = Anchor::Margin,
            "shpbypara" => self.float.v_rel = Anchor::Paragraph,
            "shpfblwtxt" => self.behind = v != 0,
            // 0 both sides, 1 left, 2 right, 3 the larger side.
            "shpwrk" => {
                self.float.wrap_text = match v {
                    1 => WrapText::Left,
                    2 => WrapText::Right,
                    3 => WrapText::Largest,
                    _ => WrapText::BothSides,
                }
            }
            "shpz" => self.float.z = v.saturating_add(1).max(0) as u32,
            "shpwr" => {
                self.float.wrap = match v {
                    1 => Wrap::TopAndBottom,
                    2 => Wrap::Square,
                    4 => Wrap::Tight,
                    5 => Wrap::Through,
                    _ => Wrap::InFrontOfText,
                }
            }
            _ => {}
        }
        true
    }
}

impl Reader {
    pub(super) fn shape_word(&mut self, w: &str, p: Option<i32>, starred: bool) -> bool {
        let depth = self.depth();
        if self.st.dest == Dest::Body {
            // A `\shp` group owns its instructions and its fallback result; its placement words
            // may come before `\shpinst`.
            if w == "shp" && self.shapes.len() < 32 {
                self.shapes.push(Shape::new(depth));
                return true;
            }
            if let Some(s) = self.shapes.last_mut().filter(|s| s.depth == depth && !s.inst)
                && s.place_word(w, p)
            {
                return true;
            }
            // A picture frame's result is one picture in the anchor paragraph: its paragraph
            // marks are not the document's.
            if matches!(w, "par" | "pard") && self.shapes.last().is_some_and(|s| s.rslt_depth.is_some()) {
                return true;
            }
        }
        if w == "shpinst" && self.st.dest == Dest::Body {
            if let Some(s) = self.shapes.last_mut().filter(|s| s.depth.saturating_add(1) == depth && !s.inst) {
                s.inst = true;
                self.st.dest = Dest::ShapeInst;
                return true;
            }
            if self.shapes.len() >= 32 {
                self.st.dest = Dest::Skip;
                return true;
            }
            // A `\shpinst` outside a `\shp`: the enclosing group stands for it.
            let mut s = Shape::new(depth.saturating_sub(1));
            s.inst = true;
            s.bare = true;
            self.shapes.push(s);
            self.st.dest = Dest::ShapeInst;
            return true;
        }
        // The fallback result is skipped when the shape itself is drawn.
        if w == "shprslt"
            && self
                .shapes
                .last()
                .is_some_and(|s| s.blocks.is_some() || s.is_drawn_preset() || s.spt.is_some_and(|t| matches!(t, 78 | 99 | 100 | 102)))
        {
            self.st.dest = Dest::Skip;
            return true;
        }
        if w == "shprslt"
            && self.st.dest == Dest::Body
            && let Some(s) = self.shapes.last_mut().filter(|s| s.depth.saturating_add(1) == depth && s.is_picture())
        {
            s.rslt_depth = Some(depth);
            return true;
        }
        if matches!(self.st.dest, Dest::ShapeName | Dest::ShapeValue) {
            return true;
        }
        if self.st.dest != Dest::ShapeInst {
            return false;
        }
        if w == "shptxt" {
            let parent = self.swap_output(Output::default());
            let depth = self.depth();
            if let Some(s) = self.shapes.last_mut() {
                s.parent = Some(Box::new(parent));
                s.text_depth = Some(depth);
            }
            self.st.dest = Dest::Body;
            self.st.intbl = false;
            self.st.field = None;
            return true;
        }
        let Some(s) = self.shapes.last_mut() else { return true };
        if s.place_word(w, p) {
            return true;
        }
        match w {
            "sp" => {
                s.name.clear();
                s.value.clear();
            }
            "sn" => self.st.dest = Dest::ShapeName,
            "sv" => self.st.dest = Dest::ShapeValue,
            _ => {
                if starred {
                    self.st.dest = Dest::Skip;
                }
            }
        }
        true
    }

    pub(super) fn shape_property_text(&mut self, text: &str) {
        if let Some(s) = self.shapes.last_mut() {
            let target = if self.st.dest == Dest::ShapeName { &mut s.name } else { &mut s.value };
            if target.len().saturating_add(text.len()) <= 256 {
                target.push_str(text);
            }
        }
    }

    /// The placement of a picture read in a picture frame's `\shprslt`; `None` elsewhere.
    pub(super) fn shape_picture_float(&self) -> Option<Box<Float>> {
        self.shapes.last().filter(|s| s.rslt_depth.is_some()).and_then(|s| s.pic.float())
    }

    /// Whether a shape's text is being read (its group is still open).
    pub(super) fn in_shape_text(&self) -> bool {
        self.shapes.iter().any(|s| s.parent.is_some())
    }

    pub(super) fn close_shape_group(&mut self) {
        let depth = self.depth();
        if self.st.dest == Dest::ShapeValue
            && let Some(s) = self.shapes.last_mut()
            && let Ok(v) = s.value.trim().parse::<i32>()
        {
            match s.name.trim() {
                "shapeType" => {
                    s.spt = u32::try_from(v).ok();
                    // Lines keep being read as boxes (they are drawn only with text).
                    s.kind = s.spt.filter(|t| !matches!(t, 20 | 32)).and_then(legacy_preset_kind).unwrap_or(ShapeKind::Rectangle);
                }
                // A plain colour; system and scheme colours (high byte set) are not read.
                "fillColor" if (0..0x0100_0000).contains(&v) => {
                    let [r, g, b, _] = v.to_le_bytes();
                    s.fill_color = Some(wordcraft_doc::props::Rgb(r, g, b));
                }
                "fFilled" if v == 0 => s.look.fill = None,
                "fLine" if v == 0 => s.look.line = None,
                name => {
                    s.pic.prop(name, v);
                    let index = match name {
                        "dxTextLeft" => Some(0),
                        "dyTextTop" => Some(1),
                        "dxTextRight" => Some(2),
                        "dyTextBottom" => Some(3),
                        _ => None,
                    };
                    if let Some(slot) = index.and_then(|i| s.look.inset.as_mut().and_then(|a| a.get_mut(i))) {
                        *slot = (v as f32 / 12700.0).clamp(0.0, 1584.0);
                    }
                }
            }
        }
        if let Some(s) = self.shapes.last_mut().filter(|s| s.rslt_depth == Some(depth)) {
            s.rslt_depth = None;
        }
        if self.shapes.last().is_some_and(|s| s.text_depth == Some(depth)) {
            if self.para_has || !self.para.inlines.is_empty() {
                self.end_para(false);
            }
            self.close_table();
            let parent = self.shapes.last_mut().and_then(|s| {
                s.text_depth = None;
                s.parent.take()
            });
            if let Some(parent) = parent {
                let output = self.swap_output(*parent);
                if let Some(s) = self.shapes.last_mut() {
                    s.blocks = Some(output.body);
                }
            }
        }
        if self.shapes.last().is_some_and(|s| s.depth == depth)
            && let Some(mut s) = self.shapes.pop()
        {
            let [left, top, right, bottom] = s.rect;
            let w = (i64::from(right) - i64::from(left)).clamp(20, 31680) as f32 / 20.0;
            let h = (i64::from(bottom) - i64::from(top)).clamp(20, 31680) as f32 / 20.0;
            // Circular arrows (99, 100), right-arrow callouts (78) and curved right arrows (102) have
            // no shape kind of their own: their default outline is drawn as a freeform, with or
            // without text, filled in its fill colour.
            let path = s
                .spt
                .and_then(|spt| {
                    if matches!(spt, 99 | 100) {
                        Some(wordcraft_doc::freeform::legacy_circular_arrow_path(w, h))
                    } else {
                        legacy_arrow_path(spt, w, h)
                    }
                })
                .map(|path| std::sync::Arc::new(wordcraft_doc::freeform::Freeform { w, h, paths: vec![path], ..Default::default() }.sanitized()));
            // A preset shape is drawn without text too, as Word does.
            let drawn = path.is_some() || s.is_drawn_preset();
            let Some(blocks) = s.blocks.or_else(|| drawn.then(Vec::new)) else { return };
            if path.is_some() {
                s.kind = ShapeKind::Freeform;
            }
            if (drawn || s.spt == Some(202))
                && let (Some(c), Some(fill)) = (s.fill_color, s.look.fill.as_mut())
            {
                *fill = wordcraft_doc::fill::Fill::solid(c);
            }
            s.float.x = left as f32 / 20.0;
            s.float.y = top as f32 / 20.0;
            if s.behind && s.float.wrap == Wrap::InFrontOfText {
                s.float.wrap = Wrap::BehindText;
            }
            self.para.inlines.push(Inline::Shape {
                link: None,
                kind: s.kind,
                w: (i64::from(right) - i64::from(left)).clamp(0, 31680) as f32 / 20.0,
                h: (i64::from(bottom) - i64::from(top)).clamp(0, 31680) as f32 / 20.0,
                float: Some(Box::new(s.float)),
                blocks,
                look: s.look,
                path,
            });
            self.para_has = true;
        }
    }
}
