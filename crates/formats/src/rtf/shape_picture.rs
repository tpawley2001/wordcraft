//! A floating picture saved as a shape (RTF 1.9.1 "Pictures" in "Shapes"): Word writes it as a
//! `\shp` whose `\shpinst` holds its placement and wrapping and whose `\shprslt` holds the same
//! picture again for readers without shapes. The picture is read once, from `\shprslt`, and gets
//! the placement read here (storytold/wordcraft#6221).
use wordcraft_doc::para::{Anchor, Float, FloatAlign, Wrap, WrapText};

/// The placement words and properties of one `\shp`, as a picture frame uses them.
#[derive(Clone, Debug, Default)]
pub(super) struct PicPlace {
    /// `\shpleft`, `\shptop` (twips), and whether any of the four edges was given.
    pos: [i32; 2],
    has_rect: bool,
    bx: Option<Anchor>,
    by: Option<Anchor>,
    bx_ignore: bool,
    by_ignore: bool,
    /// `\shpwr`, `\shpwrk` and `\shpfblwtxt`.
    wr: Option<i32>,
    wrk: i32,
    behind: bool,
    posrelh: Option<i32>,
    posrelv: Option<i32>,
    posh: Option<i32>,
    posv: Option<i32>,
    pseudo_inline: bool,
    hidden: bool,
    flip_h: bool,
    flip_v: bool,
    /// Degrees in 16.16 fixed point.
    rotation: Option<i32>,
    behind_prop: Option<bool>,
    /// `dxWrapDistLeft`, `dxWrapDistRight`, `dyWrapDistTop`, `dyWrapDistBottom` (EMUs).
    dist: [Option<i32>; 4],
}

impl PicPlace {
    /// Reads a placement word of `\shp` or `\shpinst`; whether it was one.
    pub(super) fn word(&mut self, w: &str, p: Option<i32>) -> bool {
        let v = p.unwrap_or(0);
        match w {
            "shpleft" => self.pos[0] = v,
            "shptop" => self.pos[1] = v,
            "shpright" | "shpbottom" => {}
            "shpbxpage" => self.bx = Some(Anchor::Page),
            "shpbxmargin" => self.bx = Some(Anchor::Margin),
            "shpbxcolumn" => self.bx = Some(Anchor::Column),
            "shpbxignore" => self.bx_ignore = true,
            "shpbypage" => self.by = Some(Anchor::Page),
            "shpbymargin" => self.by = Some(Anchor::Margin),
            "shpbypara" => self.by = Some(Anchor::Paragraph),
            "shpbyignore" => self.by_ignore = true,
            "shpwr" => self.wr = Some(v),
            "shpwrk" => self.wrk = v,
            "shpfblwtxt" => self.behind = v != 0,
            _ => return false,
        }
        if matches!(w, "shpleft" | "shptop" | "shpright" | "shpbottom") {
            self.has_rect = true;
        }
        true
    }

    /// Reads a shape property (`{\sp{\sn name}{\sv value}}`) with a number value.
    pub(super) fn prop(&mut self, name: &str, v: i32) {
        let on = v != 0;
        match name {
            "posrelh" => self.posrelh = Some(v),
            "posrelv" => self.posrelv = Some(v),
            "posh" => self.posh = Some(v),
            "posv" => self.posv = Some(v),
            "fPseudoInline" => self.pseudo_inline = on,
            "fHidden" => self.hidden = on,
            "fFlipH" => self.flip_h = on,
            "fFlipV" => self.flip_v = on,
            "rotation" => self.rotation = Some(v),
            "fBehindDocument" => self.behind_prop = Some(on),
            "dxWrapDistLeft" => self.dist[0] = Some(v),
            "dxWrapDistRight" => self.dist[1] = Some(v),
            "dyWrapDistTop" => self.dist[2] = Some(v),
            "dyWrapDistBottom" => self.dist[3] = Some(v),
            _ => {}
        }
    }

    /// The picture's placement: floating when the shape places it outside the line, else `None`
    /// (in line), unless it is turned, mirrored or hidden.
    pub(super) fn float(&self) -> Option<Box<Float>> {
        let align = |v: Option<i32>| match v? {
            1 => Some(FloatAlign::Start),
            2 => Some(FloatAlign::Center),
            3 => Some(FloatAlign::End),
            4 => Some(FloatAlign::Inside),
            5 => Some(FloatAlign::Outside),
            _ => None,
        };
        let points = |v: i32, per: f32| (v as f32 / per).clamp(-1584.0, 1584.0);
        let rot = self.rotation.map_or(0.0, |r| (r as f32 / 65_536.0).rem_euclid(360.0));
        let mut f = Float { flip_h: self.flip_h, flip_v: self.flip_v, rot, hidden: self.hidden, ..Float::default() };
        let placed = self.wr.is_some()
            || self.behind
            || self.behind_prop == Some(true)
            || self.has_rect
            || self.bx.is_some()
            || self.by.is_some()
            || self.posrelh.is_some()
            || self.posrelv.is_some()
            || self.posh.is_some()
            || self.posv.is_some();
        if !self.pseudo_inline && placed {
            let behind = self.behind_prop.unwrap_or(self.behind);
            // `\shpwr`: 1 top and bottom, 2 around, 3 none, 4 tight, 5 through.
            f.wrap = match self.wr {
                Some(1) => Wrap::TopAndBottom,
                Some(2) => Wrap::Square,
                Some(4) => Wrap::Tight,
                Some(5) => Wrap::Through,
                _ if behind => Wrap::BehindText,
                _ => Wrap::InFrontOfText,
            };
            // `\shpwrk`: 0 both sides, 1 left, 2 right, 3 the larger side.
            f.wrap_text = match self.wrk {
                1 => WrapText::Left,
                2 => WrapText::Right,
                3 => WrapText::Largest,
                _ => WrapText::BothSides,
            };
            let rel_h = self.posrelh.and_then(|v| match v {
                0 => Some(Anchor::Margin),
                1 => Some(Anchor::Page),
                2 => Some(Anchor::Column),
                3 => Some(Anchor::Character),
                4 => Some(Anchor::LeftMargin),
                5 => Some(Anchor::RightMargin),
                6 => Some(Anchor::InsideMargin),
                7 => Some(Anchor::OutsideMargin),
                _ => None,
            });
            let rel_v = self.posrelv.and_then(|v| match v {
                0 => Some(Anchor::Margin),
                1 => Some(Anchor::Page),
                2 => Some(Anchor::Paragraph),
                3 => Some(Anchor::Line),
                4 => Some(Anchor::TopMargin),
                5 => Some(Anchor::BottomMargin),
                6 => Some(Anchor::InsideMargin),
                7 => Some(Anchor::OutsideMargin),
                _ => None,
            });
            // `\shpbxignore`/`\shpbyignore`: the `posrel*` property decides, else the word.
            f.h_rel = if self.bx_ignore { rel_h.or(self.bx) } else { self.bx.or(rel_h) }.unwrap_or(Anchor::Column);
            f.v_rel = if self.by_ignore { rel_v.or(self.by) } else { self.by.or(rel_v) }.unwrap_or(Anchor::Paragraph);
            f.x = points(self.pos[0], 20.0);
            f.y = points(self.pos[1], 20.0);
            f.h_align = align(self.posh);
            f.v_align = align(self.posv);
            let dist = |v: Option<i32>, d: f32| v.map_or(d, |v| points(v, 12_700.0).max(0.0));
            f.dist = dist(self.dist[0].or(self.dist[1]), 9.0);
            f.dist_top = dist(self.dist[2], 0.0);
            f.dist_bottom = dist(self.dist[3], 0.0);
        }
        (f != Float::default()).then(|| Box::new(f))
    }
}
