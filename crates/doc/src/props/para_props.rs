use super::char_props::{NumChange, PropChange};
use super::color::Rgb;
use super::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
    Justify,
    Distribute,
}

/// Arabic kashida justification (`w:jc` `lowKashida`, `mediumKashida`, `highKashida`, ISO 29500
/// §17.18.44): the paragraph is justified ([`Align::Justify`]) and its Arabic words are stretched
/// at the joins between letters, more at each level. Only means something with `Align::Justify`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kashida {
    Low,
    Medium,
    High,
}

impl Align {
    /// Alignment is logical (`Left` is the start edge, ISO 29500 `start`): the alignment as seen
    /// on the page, or the logical one for a visual choice, in a paragraph that reads right to
    /// left when `rtl` (Left and Right swap; the swap is its own inverse).
    pub fn visual(self, rtl: bool) -> Align {
        match self {
            Align::Left if rtl => Align::Right,
            Align::Right if rtl => Align::Left,
            a => a,
        }
    }
}

/// Paragraph-level text flow (`w:pPr/w:textDirection`, ECMA-376 §17.3.1.41).
///
/// Kept separate from [`super::TextDirection`], whose three values model the table-cell direction
/// control. These values preserve the exact OOXML direction through JSON and DOCX saves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ParagraphTextDirection {
    LrTb,
    LrTbV,
    Tb,
    TbRl,
    TbRlV,
    TbLr,
    TbLrV,
    BtLr,
    TbV,
    Rl,
    RlV,
    Lr,
    LrV,
}

impl ParagraphTextDirection {
    pub fn from_ooxml(value: &str) -> Option<Self> {
        match value {
            "lrTb" => Some(Self::LrTb),
            "lrTbV" => Some(Self::LrTbV),
            "tb" => Some(Self::Tb),
            "tbRl" => Some(Self::TbRl),
            "tbRlV" => Some(Self::TbRlV),
            "tbLr" => Some(Self::TbLr),
            "tbLrV" => Some(Self::TbLrV),
            "btLr" => Some(Self::BtLr),
            "tbV" => Some(Self::TbV),
            "rl" => Some(Self::Rl),
            "rlV" => Some(Self::RlV),
            "lr" => Some(Self::Lr),
            "lrV" => Some(Self::LrV),
            _ => None,
        }
    }

    pub fn ooxml(self) -> &'static str {
        match self {
            Self::LrTb => "lrTb",
            Self::LrTbV => "lrTbV",
            Self::Tb => "tb",
            Self::TbRl => "tbRl",
            Self::TbRlV => "tbRlV",
            Self::TbLr => "tbLr",
            Self::TbLrV => "tbLrV",
            Self::BtLr => "btLr",
            Self::TbV => "tbV",
            Self::Rl => "rl",
            Self::RlV => "rlV",
            Self::Lr => "lr",
            Self::LrV => "lrV",
        }
    }
}

/// Vertical alignment of characters of different sizes on a line (`w:textAlignment`,
/// ECMA-376 §17.3.1.39).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum TextAlignment {
    #[default]
    Auto,
    Top,
    Center,
    Baseline,
    Bottom,
}

impl TextAlignment {
    pub fn ooxml(self) -> &'static str {
        match self {
            TextAlignment::Auto => "auto",
            TextAlignment::Top => "top",
            TextAlignment::Center => "center",
            TextAlignment::Baseline => "baseline",
            TextAlignment::Bottom => "bottom",
        }
    }
    pub fn from_ooxml(s: &str) -> Option<TextAlignment> {
        match s {
            "auto" => Some(TextAlignment::Auto),
            "top" => Some(TextAlignment::Top),
            "center" => Some(TextAlignment::Center),
            "baseline" => Some(TextAlignment::Baseline),
            "bottom" => Some(TextAlignment::Bottom),
            _ => None,
        }
    }
}

/// Line spacing rule.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "rule", content = "value")]
pub enum LineSpacing {
    /// Multiple of single spacing (1.0 = single, 1.15, 1.5, 2.0 = double).
    Multiple(f32),
    /// At least this many points.
    AtLeast(f32),
    /// Exactly this many points.
    Exactly(f32),
}

impl Default for LineSpacing {
    fn default() -> Self {
        LineSpacing::Multiple(1.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum TabAlign {
    #[default]
    Left,
    Center,
    Right,
    Decimal,
    Bar,
    /// Clears an inherited stop at this position.
    Clear,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum TabLeader {
    #[default]
    None,
    Dot,
    Hyphen,
    Underscore,
    MiddleDot,
    /// A heavy line (ECMA-376 `heavy`, [MS-DOC] tlc 4). Word draws it exactly like
    /// [`TabLeader::Underscore`]; it is its own value so a save keeps the file's leader.
    Heavy,
}

impl TabLeader {
    pub fn char(self) -> Option<char> {
        match self {
            TabLeader::None => None,
            TabLeader::Dot => Some('.'),
            TabLeader::Hyphen => Some('-'),
            TabLeader::Underscore | TabLeader::Heavy => Some('_'),
            TabLeader::MiddleDot => Some('·'),
        }
    }
}

/// Two tab positions closer than this (points) are the same stop: `para.tabs` replaces at this
/// tolerance, and the Tabs dialog and the ruler merge and detect no-ops with it.
pub const TAB_POS_EPS: f32 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TabStop {
    /// Points from the paragraph's left indent origin (the text column's left edge).
    pub pos: f32,
    #[serde(default)]
    pub align: TabAlign,
    #[serde(default)]
    pub leader: TabLeader,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
/// Border line patterns, including exact ODF double-line widths.
pub enum BorderStyle {
    #[default]
    None,
    Single,
    Double,
    /// ODF inner stroke, gap and outer stroke in twentieths of a point. Word formats
    /// write [`BorderStyle::word`]; the border width is that line's Word width.
    DoubleWidths {
        inner: u8,
        gap: u8,
        outer: u8,
    },
    Dotted,
    Dashed,
    Thick,
    Triple,
    DotDash,
    Wave,
    // ECMA-376 Part 1, 17.18.2 `ST_Border` compound, 3-D and inset/outset lines. Kept so a save writes
    // the source's `w:val`. The compound and 3-D lines are drawn line by line (`Border::lines`);
    // the dashed and wavy ones as their nearest basic style (`draw_as`).
    DotDotDash,
    DoubleWave,
    DashDotStroked,
    /// The compound lines of thin and thick strokes (`thinThickSmallGap` to
    /// `thinThickThinLargeGap`), kept so a file writes back the line it read; drawn as the
    /// stack of lines `Border::lines` gives.
    ThinThickSmallGap,
    ThickThinSmallGap,
    ThinThickThinSmallGap,
    ThinThickMediumGap,
    ThickThinMediumGap,
    ThinThickThinMediumGap,
    ThinThickLargeGap,
    ThickThinLargeGap,
    ThinThickThinLargeGap,
    ThreeDEmboss,
    ThreeDEngrave,
    Outset,
    Inset,
}

impl BorderStyle {
    /// The inner stroke, gap and outer stroke of an exact double line, points.
    pub fn stroke_widths(self) -> Option<[f32; 3]> {
        match self {
            Self::DoubleWidths { inner, gap, outer } => Some([inner, gap, outer].map(|part| f32::from(part) / 20.0)),
            _ => None,
        }
    }

    /// The Word line an exact double line is written as: the double or thin/thick pattern
    /// nearest the proportions of its strokes and gap. Other styles are themselves.
    pub fn word(self) -> BorderStyle {
        let Some([inner, gap, outer]) = self.stroke_widths() else { return self };
        use BorderStyle::*;
        if inner == outer {
            return Double;
        }
        let total = inner + gap + outer;
        let target = [outer / total, gap / total, inner / total];
        let mut best = Double;
        let mut error = f32::INFINITY;
        for style in [Double, ThinThickSmallGap, ThickThinSmallGap, ThinThickMediumGap, ThickThinMediumGap, ThinThickLargeGap, ThickThinLargeGap] {
            if let Some(pattern) = style.compound_pattern() {
                let sum: f32 = pattern.iter().sum();
                let distance: f32 = pattern.iter().zip(target).map(|(part, want)| (part / sum - want).powi(2)).sum();
                if distance < error {
                    best = style;
                    error = distance;
                }
            }
        }
        best
    }

    /// Relative stroke and gap widths of the double, triple and thin/thick lines, from the
    /// outside toward the enclosed content, used to convert between a Word line width and the
    /// total band ODF states: one unit is 0.6 times the line width. The small, medium and large
    /// gaps are one, two and four thin strokes.
    pub fn compound_pattern(self) -> Option<&'static [f32]> {
        use BorderStyle::*;
        Some(match self {
            Double => &[1.0, 2.0, 1.0],
            Triple => &[1.0, 2.0, 1.0, 2.0, 1.0],
            ThinThickSmallGap => &[1.0, 1.0, 2.0],
            ThickThinSmallGap => &[2.0, 1.0, 1.0],
            ThinThickMediumGap => &[1.0, 2.0, 2.0],
            ThickThinMediumGap => &[2.0, 2.0, 1.0],
            ThinThickLargeGap => &[1.0, 4.0, 2.0],
            ThickThinLargeGap => &[2.0, 4.0, 1.0],
            ThinThickThinSmallGap => &[1.0, 1.0, 2.0, 1.0, 1.0],
            ThinThickThinMediumGap => &[1.0, 2.0, 2.0, 2.0, 1.0],
            ThinThickThinLargeGap => &[1.0, 4.0, 2.0, 4.0, 1.0],
            _ => return Option::None,
        })
    }

    pub fn ooxml(self) -> &'static str {
        match self {
            BorderStyle::None => "nil",
            BorderStyle::Single => "single",
            BorderStyle::DoubleWidths { .. } => self.word().ooxml(),
            BorderStyle::Double => "double",
            BorderStyle::Dotted => "dotted",
            BorderStyle::Dashed => "dashed",
            BorderStyle::Thick => "thick",
            BorderStyle::Triple => "triple",
            BorderStyle::DotDash => "dotDash",
            BorderStyle::Wave => "wave",
            BorderStyle::DotDotDash => "dotDotDash",
            BorderStyle::DoubleWave => "doubleWave",
            BorderStyle::DashDotStroked => "dashDotStroked",
            BorderStyle::ThinThickSmallGap => "thinThickSmallGap",
            BorderStyle::ThickThinSmallGap => "thickThinSmallGap",
            BorderStyle::ThinThickThinSmallGap => "thinThickThinSmallGap",
            BorderStyle::ThinThickMediumGap => "thinThickMediumGap",
            BorderStyle::ThickThinMediumGap => "thickThinMediumGap",
            BorderStyle::ThinThickThinMediumGap => "thinThickThinMediumGap",
            BorderStyle::ThinThickLargeGap => "thinThickLargeGap",
            BorderStyle::ThickThinLargeGap => "thickThinLargeGap",
            BorderStyle::ThinThickThinLargeGap => "thinThickThinLargeGap",
            BorderStyle::ThreeDEmboss => "threeDEmboss",
            BorderStyle::ThreeDEngrave => "threeDEngrave",
            BorderStyle::Outset => "outset",
            BorderStyle::Inset => "inset",
        }
    }
    pub fn from_ooxml(s: &str) -> BorderStyle {
        match s {
            "nil" | "none" => BorderStyle::None,
            "double" => BorderStyle::Double,
            "dotted" => BorderStyle::Dotted,
            "dashed" | "dashSmallGap" => BorderStyle::Dashed,
            "thick" => BorderStyle::Thick,
            "triple" => BorderStyle::Triple,
            "dotDash" => BorderStyle::DotDash,
            "wave" => BorderStyle::Wave,
            "dotDotDash" => BorderStyle::DotDotDash,
            "doubleWave" => BorderStyle::DoubleWave,
            "dashDotStroked" => BorderStyle::DashDotStroked,
            "thinThickSmallGap" => BorderStyle::ThinThickSmallGap,
            "thickThinSmallGap" => BorderStyle::ThickThinSmallGap,
            "thinThickThinSmallGap" => BorderStyle::ThinThickThinSmallGap,
            "thinThickMediumGap" => BorderStyle::ThinThickMediumGap,
            "thickThinMediumGap" => BorderStyle::ThickThinMediumGap,
            "thinThickThinMediumGap" => BorderStyle::ThinThickThinMediumGap,
            "thinThickLargeGap" => BorderStyle::ThinThickLargeGap,
            "thickThinLargeGap" => BorderStyle::ThickThinLargeGap,
            "thinThickThinLargeGap" => BorderStyle::ThinThickThinLargeGap,
            "threeDEmboss" => BorderStyle::ThreeDEmboss,
            "threeDEngrave" => BorderStyle::ThreeDEngrave,
            "outset" => BorderStyle::Outset,
            "inset" => BorderStyle::Inset,
            _ => BorderStyle::Single,
        }
    }
    /// The basic style this one is painted as: itself for the basic styles, the nearest basic style for the
    /// compound, 3-D and inset/outset lines (which keep their own value for saving).
    pub fn draw_as(self) -> BorderStyle {
        match self {
            BorderStyle::None
            | BorderStyle::Single
            | BorderStyle::Double
            | BorderStyle::Dotted
            | BorderStyle::Dashed
            | BorderStyle::Thick
            | BorderStyle::Triple
            | BorderStyle::DotDash
            | BorderStyle::Wave => self,
            BorderStyle::DoubleWidths { .. } => BorderStyle::Double,
            BorderStyle::DotDotDash => BorderStyle::DotDash,
            BorderStyle::DoubleWave => BorderStyle::Wave,
            BorderStyle::DashDotStroked => BorderStyle::DotDash,
            BorderStyle::ThinThickSmallGap => BorderStyle::Double,
            BorderStyle::ThickThinSmallGap => BorderStyle::Double,
            BorderStyle::ThinThickThinSmallGap => BorderStyle::Triple,
            BorderStyle::ThinThickMediumGap => BorderStyle::Double,
            BorderStyle::ThickThinMediumGap => BorderStyle::Double,
            BorderStyle::ThinThickThinMediumGap => BorderStyle::Triple,
            BorderStyle::ThinThickLargeGap => BorderStyle::Double,
            BorderStyle::ThickThinLargeGap => BorderStyle::Double,
            BorderStyle::ThinThickThinLargeGap => BorderStyle::Triple,
            BorderStyle::ThreeDEmboss => BorderStyle::Single,
            BorderStyle::ThreeDEngrave => BorderStyle::Single,
            BorderStyle::Outset => BorderStyle::Single,
            BorderStyle::Inset => BorderStyle::Single,
        }
    }
}

/// The colour a line of a border is drawn in: the border's own colour, or one of the three shades a
/// 3-D (emboss / engrave) border is drawn with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BorderShade {
    Own,
    Light,
    Mid,
    Dark,
}

/// One of the parallel lines a border is drawn as: `offset` from the top (horizontal borders) or left
/// (vertical borders) edge of the border's band, `width` thick, both in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BorderLine {
    pub offset: f32,
    pub width: f32,
    pub shade: BorderShade,
}

/// One border line.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Border {
    pub style: BorderStyle,
    /// Word line width, points; exact double strokes are held by the style.
    pub width: f32,
    pub color: Option<Rgb>,
    /// Distance from the text, points.
    pub space: f32,
}

// Border sits in every run's and paragraph's properties; exact widths must not enlarge it.
const _: () = assert!(std::mem::size_of::<Border>() == 16);

impl Border {
    /// The border as an exact double line of `widths` (ODF 1.3 §20.243: inner stroke, gap,
    /// outer stroke, points), kept to a twentieth of a point within a 12 point band; its width
    /// becomes that of the nearest Word line ([`BorderStyle::word`]). `None` for a non-finite,
    /// negative or over-large part, or no stroke.
    pub fn double_widths(mut self, widths: [f32; 3]) -> Option<Border> {
        if !widths.iter().all(|part| part.is_finite() && (0.0..=1584.0).contains(part)) {
            return None;
        }
        let total: f32 = widths.iter().sum();
        if total <= 0.0 || (widths[0] == 0.0 && widths[2] == 0.0) {
            return None;
        }
        let scale = (12.0 / total).min(1.0);
        let mut parts = widths.map(|part| if part > 0.0 { (part * scale * 20.0).round().clamp(1.0, 240.0) as u8 } else { 0 });
        let excess = parts.iter().map(|part| u16::from(*part)).sum::<u16>().saturating_sub(240);
        if let Some(largest) = parts.iter_mut().max() {
            *largest = largest.saturating_sub(u8::try_from(excess).unwrap_or(u8::MAX));
        }
        let [inner, gap, outer] = parts;
        self.style = BorderStyle::DoubleWidths { inner, gap, outer };
        let band = (f32::from(inner) + f32::from(gap) + f32::from(outer)) / 20.0;
        self.width = band / (0.6 * self.style.word().compound_pattern()?.iter().sum::<f32>());
        Some(self)
    }

    /// The thinnest line Word draws, points (1/8 pt): a width-0 border (`w:sz="0"` or no `w:sz`)
    /// is drawn at it while taking no room.
    pub const THINNEST: f32 = 0.125;
    pub fn single(width: f32) -> Border {
        Border { style: BorderStyle::Single, width, color: None, space: 0.0 }
    }
    /// The width the border's band takes across its direction when drawn, points: the end of the
    /// last of its [`Border::lines`] (Word: a double border is 3 x its width, a triple 5 x, a
    /// thin-thick large gap 3 pt border 5.25 pt), or the width itself for a thick line.
    pub fn drawn_width(&self) -> f32 {
        if self.style == BorderStyle::Thick {
            return self.width;
        }
        self.lines().iter().map(|l| l.offset + l.width).fold(self.width.max(0.0), f32::max)
    }
    /// The border has a line that takes room (width above 0).
    pub fn is_visible(&self) -> bool {
        self.style != BorderStyle::None && self.width > 0.0
    }
    /// The border draws a line: a style other than none, at any width. A width-0 border is drawn
    /// as Word's thinnest line ([`Border::THINNEST`]) and takes no room beyond its space.
    pub fn is_drawn(&self) -> bool {
        self.style != BorderStyle::None && self.width >= 0.0
    }
    /// The width the border's line is written or drawn at: its own, or [`Border::THINNEST`] for a
    /// drawn width-0 border.
    pub fn line_width(&self) -> f32 {
        if self.is_drawn() && self.width <= 0.0 { Border::THINNEST } else { self.width }
    }
    /// The border as a format without width-0 lines writes it: a drawn border at its
    /// [`Border::line_width`], `None` for one that draws nothing.
    pub fn drawn_line(&self) -> Option<Border> {
        self.is_drawn().then_some(Border { width: self.line_width(), ..*self })
    }
    /// The parallel lines the border is drawn as, across its direction, from the top (horizontal
    /// borders) or left (vertical borders) edge of its band: the same order on every side, so a
    /// thin-thick border's thick line is the upper line of a top and of a bottom border. With
    /// `w` the width, as Word draws them: a double is `w`, gap `w`, `w`; a triple three such lines;
    /// the small-gap compound lines put a 0.75 pt line 0.75 pt from the `w` one, the medium-gap
    /// ones a `w / 2` line `w / 2` away, the large-gap ones a 0.75 pt line and a 1.5 pt one
    /// `0.75` apart with `w` between (thin-thick: 1.5 pt, `w` gap, 0.75 pt); a 3-D emboss is a
    /// light, a mid and a dark line, the outer two 0.75 pt (1.5 pt above a 1.5 pt width), an
    /// engrave the same dark to light. The dashed and wavy styles, inset and outset are one line.
    /// Empty for an invisible border.
    pub fn lines(&self) -> Vec<BorderLine> {
        use BorderShade::{Dark, Light, Mid, Own};
        if !self.is_visible() || !self.width.is_finite() {
            return Vec::new();
        }
        let w = self.width;
        let line = |offset: f32, width: f32, shade: BorderShade| BorderLine { offset, width, shade };
        let own = |v: &[(f32, f32)]| v.iter().map(|&(o, t)| line(o, t, Own)).collect();
        let o = if w <= 1.5 { 0.75 } else { 1.5 };
        if let Some([inner, gap, outer]) = self.style.stroke_widths() {
            // Exact strokes, outer one first; a zero-width stroke is not drawn.
            return [(0.0, outer), (outer + gap, inner)].into_iter().filter(|&(_, t)| t > 0.0).map(|(o, t)| line(o, t, Own)).collect();
        }
        match self.style {
            BorderStyle::Double => own(&[(0.0, w), (2.0 * w, w)]),
            BorderStyle::Triple => own(&[(0.0, w), (2.0 * w, w), (4.0 * w, w)]),
            BorderStyle::ThinThickSmallGap => own(&[(0.0, w), (w + 0.75, 0.75)]),
            BorderStyle::ThickThinSmallGap => own(&[(0.0, 0.75), (1.5, w)]),
            BorderStyle::ThinThickThinSmallGap => own(&[(0.0, 0.75), (1.5, w), (w + 2.25, 0.75)]),
            BorderStyle::ThinThickMediumGap => own(&[(0.0, w), (1.5 * w, 0.5 * w)]),
            BorderStyle::ThickThinMediumGap => own(&[(0.0, 0.5 * w), (w, w)]),
            BorderStyle::ThinThickThinMediumGap => own(&[(0.0, 0.5 * w), (w, w), (2.5 * w, 0.5 * w)]),
            BorderStyle::ThinThickLargeGap => own(&[(0.0, 1.5), (w + 1.5, 0.75)]),
            BorderStyle::ThickThinLargeGap => own(&[(0.0, 0.75), (w + 0.75, 1.5)]),
            BorderStyle::ThinThickThinLargeGap => own(&[(0.0, 0.75), (w + 0.75, 1.5), (2.0 * w + 2.25, 0.75)]),
            BorderStyle::ThreeDEmboss => vec![line(0.0, o, Light), line(o, w, Mid), line(o + w, o, Dark)],
            BorderStyle::ThreeDEngrave => vec![line(0.0, o, Dark), line(o, w, Mid), line(o + w, o, Light)],
            _ => own(&[(0.0, w)]),
        }
    }
    /// Whether the border is drawn as more than one line or in a 3-D shade (a stack of
    /// [`Border::lines`]) rather than one stroke of its style.
    pub fn is_stacked(&self) -> bool {
        let lines = self.lines();
        lines.len() > 1 || lines.iter().any(|l| l.shade != BorderShade::Own)
    }
    /// The colour of a line drawn in `shade`: the border's colour (black for auto) for `Own`; for
    /// the 3-D shades, as Word draws them, auto gives light grey (192), dark grey (96) and black,
    /// and a colour `c` gives `c`, 0.42 x `c` and `c / 3` per channel (red: 255, 107, 85).
    pub fn shade_color(&self, shade: BorderShade) -> Rgb {
        let Some(c) = self.color else {
            return match shade {
                BorderShade::Own | BorderShade::Dark => Rgb::BLACK,
                BorderShade::Light => Rgb(192, 192, 192),
                BorderShade::Mid => Rgb(96, 96, 96),
            };
        };
        let scale = |k: f32| {
            let ch = |v: u8| (f32::from(v) * k).round().clamp(0.0, 255.0) as u8;
            Rgb(ch(c.0), ch(c.1), ch(c.2))
        };
        match shade {
            BorderShade::Own | BorderShade::Light => c,
            BorderShade::Mid => scale(0.42),
            BorderShade::Dark => scale(1.0 / 3.0),
        }
    }
}

/// Borders on the four sides (plus inner borders for tables and runs of bordered paragraphs).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Borders {
    pub top: Option<Border>,
    pub left: Option<Border>,
    pub bottom: Option<Border>,
    pub right: Option<Border>,
    /// Between paragraphs / inside horizontal (tables).
    pub between: Option<Border>,
    /// Inside vertical (tables).
    pub inside_v: Option<Border>,
}

impl Borders {
    pub fn all(b: Border) -> Borders {
        Borders { top: Some(b), left: Some(b), bottom: Some(b), right: Some(b), between: Some(b), inside_v: Some(b) }
    }
    pub fn box_(b: Border) -> Borders {
        Borders { top: Some(b), left: Some(b), bottom: Some(b), right: Some(b), between: None, inside_v: None }
    }
    pub fn any_visible(&self) -> bool {
        [self.top, self.left, self.bottom, self.right, self.between, self.inside_v].iter().flatten().any(Border::is_visible)
    }
    /// The borders with each width-0 drawn side at [`Border::THINNEST`] (for formats without
    /// width-0 lines); other sides as they are.
    pub fn thinnest_drawn(&self) -> Borders {
        let side = |b: Option<Border>| b.map(|b| b.drawn_line().unwrap_or(b));
        Borders {
            top: side(self.top),
            left: side(self.left),
            bottom: side(self.bottom),
            right: side(self.right),
            between: side(self.between),
            inside_v: side(self.inside_v),
        }
    }
    /// Any side draws a line, width-0 sides included ([`Border::is_drawn`]).
    pub fn any_drawn(&self) -> bool {
        [self.top, self.left, self.bottom, self.right, self.between, self.inside_v].iter().flatten().any(Border::is_drawn)
    }
    /// A side is drawn, or a paragraph side without a line holds padding (ODF's, which keeps
    /// its room in LibreOffice's layout).
    pub fn takes_room(&self) -> bool {
        self.any_visible() || [self.top, self.left, self.bottom, self.right].iter().flatten().any(|b| b.space.is_finite() && b.space > 0.0)
    }
    /// Apply every `Some` side of `patch` on top of `self`.
    pub fn overlay(&mut self, patch: &Borders) {
        if patch.top.is_some() {
            self.top = patch.top;
        }
        if patch.left.is_some() {
            self.left = patch.left;
        }
        if patch.bottom.is_some() {
            self.bottom = patch.bottom;
        }
        if patch.right.is_some() {
            self.right = patch.right;
        }
        if patch.between.is_some() {
            self.between = patch.between;
        }
        if patch.inside_v.is_some() {
            self.inside_v = patch.inside_v;
        }
    }
}

/// A reference to a numbering definition and level.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct NumRef {
    /// `Numbering::nums` id; 0 removes numbering inherited from a style.
    pub num: u32,
    pub level: u8,
}

/// A text frame's placement (`w:framePr`, ECMA-376 §17.3.1.11), in points. Offsets apply when
/// the matching alignment is unset; anchors and the wrap keep OOXML's names.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TextFrame {
    /// Width; `None` fits the text.
    pub w: Option<f32>,
    /// Height, with `h_exact` exact rather than at least; `None` fits the text.
    pub h: Option<f32>,
    pub h_exact: bool,
    pub x: f32,
    pub y: f32,
    /// `left`, `center`, `right`, `inside`, `outside`.
    pub x_align: Option<Box<str>>,
    /// `top`, `center`, `bottom`, `inside`, `outside` (`inline` is no alignment).
    pub y_align: Option<Box<str>>,
    /// `text` (the column), `margin` or `page`.
    pub h_anchor: String,
    /// `text` (the paragraph), `margin` or `page`.
    pub v_anchor: String,
    /// `around`, `auto`, `notBeside`, `none`, `tight` or `through`.
    pub wrap: String,
    /// Whether the frame stays fixed to its page anchor when its paragraph moves.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchor_lock: Option<bool>,
    /// Distance from the text left and right, and above and below.
    pub h_space: f32,
    pub v_space: f32,
}

/// Paragraph formatting. `None` = inherit.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ParaProps {
    /// Paragraph style id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub align: Option<Align>,
    /// Kashida justification level of a justified paragraph (set and inherited with `align`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kashida: Option<Kashida>,
    /// Left indent, points.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub indent_left: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub indent_right: Option<f32>,
    /// First-line indent, points; negative = hanging.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub indent_first: Option<f32>,
    /// Left (start) indent in characters (`w:leftChars` / `w:startChars`, stored by Word in
    /// hundredths). A non-zero value wins over `indent_left`; one character is the size of the
    /// paragraph mark's font. `Some(0.0)` cancels an inherited value. Common in East Asian documents.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub indent_left_chars: Option<f32>,
    /// Right (end) indent in characters (`w:rightChars` / `w:endChars`), like `indent_left_chars`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub indent_right_chars: Option<f32>,
    /// First-line indent in characters (`w:firstLineChars`; negative = `w:hangingChars`), like
    /// `indent_left_chars`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub indent_first_chars: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space_before: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space_after: Option<f32>,
    /// Space before in lines (`w:beforeLines`, stored by Word in hundredths). A non-zero value
    /// wins over `space_before`; one line is 12 pt, or the line pitch of a document grid with
    /// lines. `Some(0.0)` cancels an inherited value. Written by WPS Office and East Asian Word.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space_before_lines: Option<f32>,
    /// Space after in lines (`w:afterLines`), like `space_before_lines`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space_after_lines: Option<f32>,
    /// HTML-style automatic space before (`w:beforeAutospacing`): 14 pt, none at the top of the
    /// document or of a table cell, and collapsing with the space after the paragraph above.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space_before_auto: Option<bool>,
    /// HTML-style automatic space after (`w:afterAutospacing`): 14 pt, none at the end of a cell.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space_after_auto: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line_spacing: Option<LineSpacing>,
    /// Ignore space before/after between paragraphs of the same style.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contextual_spacing: Option<bool>,
    /// `w:mirrorIndents` (ECMA-376 §17.3.1.18): the left and right indents are the inside and
    /// outside ones, so they swap sides on even (left-hand) pages.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mirror_indents: Option<bool>,
    /// `w:adjustRightInd`: automatically adjust the right indent for the document grid when enabled; keep the specified right indent when disabled.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub adjust_right_indent: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keep_next: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keep_lines: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_break_before: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub widow_control: Option<bool>,
    /// 0..=8 = Level 1..9; 9 = body text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outline_level: Option<u8>,
    /// "Collapsed by default" ([MS-DOCX] `w15:collapsed`): a heading (a paragraph with an outline
    /// level) hides what is under it, up to the next heading of its level or higher. Ignored on
    /// body text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collapsed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub numbering: Option<NumRef>,
    /// Tab stops (replaces the inherited list; `TabAlign::Clear` stops remove inherited ones).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tabs: Option<Vec<TabStop>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shading: Option<Rgb>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub borders: Option<Borders>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suppress_hyphens: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suppress_line_numbers: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bidi: Option<bool>,
    /// Paragraph text direction (`w:textDirection`); `None` inherits from the paragraph style.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_direction: Option<ParagraphTextDirection>,
    /// Drop cap: lines to drop — applies to the first character(s).
    /// `None` inherits from the style; `Some(0)` explicitly disables its drop cap.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drop_cap: Option<u8>,
    /// Drop cap "In margin" (`w:dropCap="margin"`): the letter hangs in the left margin and the
    /// text keeps its indent. Unset = dropped into the text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drop_cap_margin: Option<bool>,
    /// The drop cap's distance from the text, in points (`w:hSpace`). Unset = 0.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drop_cap_distance: Option<f32>,
    /// The drop cap letter's font family (the cap run's `w:rFonts`). Unset = the text's font.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drop_cap_font: Option<Box<str>>,
    /// The margin cap frame's first-line indent, points; negative = hanging.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drop_cap_indent_first: Option<f32>,
    /// The drop cap letter's run already has the size the letter is drawn at, as Word 97-2003
    /// stores it (its sprmCHps). Unset = the letter is in the text's size and is drawn large
    /// enough to span its lines.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drop_cap_sized: Option<bool>,
    /// A text frame (`w:framePr` other than a drop cap): the paragraph is placed apart from the
    /// text, which may wrap around it — a footer's page number in a frame, for instance.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame: Option<TextFrame>,
    /// Asian typography (`w:kinsoku`): East Asian line-breaking rules — no line starts with
    /// closing punctuation such as 、。」 or ends with opening punctuation such as 「（.
    /// Unset = on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kinsoku: Option<bool>,
    /// `w:wordWrap`: Latin words wrap whole; `false` lets them break at any character (Word's
    /// "Allow Latin text to wrap in the middle of a word"). Unset = on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub word_wrap: Option<bool>,
    /// `w:overflowPunct`: punctuation may hang past the line end. Unset = on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overflow_punct: Option<bool>,
    /// `w:topLinePunct`: compress punctuation at the start of a line. Unset = off.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top_line_punct: Option<bool>,
    /// `w:autoSpaceDE`: automatic space between Asian and Latin text. Unset = on.
    #[serde(rename = "autoSpaceDE", skip_serializing_if = "Option::is_none")]
    pub auto_space_de: Option<bool>,
    /// `w:autoSpaceDN`: automatic space between Asian text and numbers. Unset = on.
    #[serde(rename = "autoSpaceDN", skip_serializing_if = "Option::is_none")]
    pub auto_space_dn: Option<bool>,
    /// Tracked change of the list numbering (`w:numberingChange`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub num_change: Option<Box<NumChange>>,
    /// Tracked formatting change (`w:pPrChange`): the paragraph properties before it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fmt_change: Option<Box<PropChange<ParaProps>>>,
    /// `w:snapToGrid`: lines snap to the section's document grid. Unset = on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snap_to_grid: Option<bool>,
    /// `w:divId` (ECMA-376 §17.3.1.10): the HTML div (`Settings::web_divs`) the paragraph
    /// belongs to; its left and right margins add to the indents.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub div_id: Option<Box<str>>,
    /// `w:textAlignment`: how characters of different sizes line up on a line. Kept for the
    /// file (not laid out yet); Word sizes a line by it, so dropping it changes Word's pages.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_alignment: Option<TextAlignment>,
}

impl ParaProps {
    pub fn overlay(&mut self, patch: &ParaProps) {
        self.overlay_layout(patch);
        self.overlay_pagination(patch);
        self.overlay_script_layout(patch);
    }

    fn overlay_layout(&mut self, patch: &ParaProps) {
        // The kashida level is part of the alignment: a patch that sets one sets (or clears) both.
        if patch.align.is_some() {
            self.kashida = patch.kashida;
        }
        overlay_fields!(self, patch; style, align, indent_left, indent_right, indent_first, indent_left_chars, indent_right_chars, indent_first_chars,
            space_before, space_after, space_before_lines, space_after_lines, space_before_auto, space_after_auto, line_spacing, contextual_spacing, mirror_indents,
            adjust_right_indent, tabs, shading, borders, div_id);
    }

    fn overlay_pagination(&mut self, patch: &ParaProps) {
        overlay_fields!(self, patch; keep_next, keep_lines, page_break_before, widow_control, outline_level, collapsed, numbering, suppress_hyphens, suppress_line_numbers,
            drop_cap, drop_cap_margin, drop_cap_distance, drop_cap_font, drop_cap_indent_first, drop_cap_sized, frame, snap_to_grid);
    }

    fn overlay_script_layout(&mut self, patch: &ParaProps) {
        overlay_fields!(self, patch; bidi, text_direction, kinsoku, word_wrap, overflow_punct, top_line_punct, auto_space_de, auto_space_dn);
        overlay_fields!(self, patch; bidi, kinsoku, word_wrap, overflow_punct, top_line_punct, auto_space_de, auto_space_dn, text_alignment);
    }
    /// The part of the resolved set `self` (a style's base chain with its own settings applied)
    /// that belongs to the style itself: each field `own` (its own settings alone) sets, or that
    /// differs from `inherited` (the base chain alone). Every other field is left unset, so it
    /// comes from the base style. Exhaustive: a new field must be added here.
    pub fn own_part(self, own: &ParaProps, inherited: &ParaProps) -> ParaProps {
        fn keep<T: Clone + PartialEq>(full: Option<T>, own: &Option<T>, inherited: &Option<T>) -> Option<T> {
            if own.is_some() || full != *inherited { full } else { None }
        }
        let ParaProps {
            style,
            align,
            indent_left,
            indent_right,
            indent_first,
            indent_left_chars,
            indent_right_chars,
            indent_first_chars,
            space_before,
            space_after,
            space_before_lines,
            space_after_lines,
            space_before_auto,
            space_after_auto,
            line_spacing,
            contextual_spacing,
            mirror_indents,
            adjust_right_indent,
            keep_next,
            keep_lines,
            page_break_before,
            widow_control,
            outline_level,
            collapsed,
            numbering,
            tabs,
            shading,
            borders,
            suppress_hyphens,
            suppress_line_numbers,
            bidi,
            text_direction,
            drop_cap,
            drop_cap_margin,
            drop_cap_distance,
            drop_cap_font,
            drop_cap_indent_first,
            drop_cap_sized,
            frame,
            kinsoku,
            word_wrap,
            overflow_punct,
            top_line_punct,
            auto_space_de,
            auto_space_dn,
            num_change,
            fmt_change,
            snap_to_grid,
            div_id,
            text_alignment,
            kashida,
        } = self;
        ParaProps {
            style: keep(style, &own.style, &inherited.style),
            align: keep(align, &own.align, &inherited.align),
            indent_left: keep(indent_left, &own.indent_left, &inherited.indent_left),
            indent_right: keep(indent_right, &own.indent_right, &inherited.indent_right),
            indent_first: keep(indent_first, &own.indent_first, &inherited.indent_first),
            indent_left_chars: keep(indent_left_chars, &own.indent_left_chars, &inherited.indent_left_chars),
            indent_right_chars: keep(indent_right_chars, &own.indent_right_chars, &inherited.indent_right_chars),
            indent_first_chars: keep(indent_first_chars, &own.indent_first_chars, &inherited.indent_first_chars),
            space_before: keep(space_before, &own.space_before, &inherited.space_before),
            space_after: keep(space_after, &own.space_after, &inherited.space_after),
            space_before_lines: keep(space_before_lines, &own.space_before_lines, &inherited.space_before_lines),
            space_after_lines: keep(space_after_lines, &own.space_after_lines, &inherited.space_after_lines),
            space_before_auto: keep(space_before_auto, &own.space_before_auto, &inherited.space_before_auto),
            space_after_auto: keep(space_after_auto, &own.space_after_auto, &inherited.space_after_auto),
            line_spacing: keep(line_spacing, &own.line_spacing, &inherited.line_spacing),
            contextual_spacing: keep(contextual_spacing, &own.contextual_spacing, &inherited.contextual_spacing),
            mirror_indents: keep(mirror_indents, &own.mirror_indents, &inherited.mirror_indents),
            adjust_right_indent: keep(adjust_right_indent, &own.adjust_right_indent, &inherited.adjust_right_indent),
            keep_next: keep(keep_next, &own.keep_next, &inherited.keep_next),
            keep_lines: keep(keep_lines, &own.keep_lines, &inherited.keep_lines),
            page_break_before: keep(page_break_before, &own.page_break_before, &inherited.page_break_before),
            widow_control: keep(widow_control, &own.widow_control, &inherited.widow_control),
            outline_level: keep(outline_level, &own.outline_level, &inherited.outline_level),
            collapsed: keep(collapsed, &own.collapsed, &inherited.collapsed),
            numbering: keep(numbering, &own.numbering, &inherited.numbering),
            tabs: keep(tabs, &own.tabs, &inherited.tabs),
            shading: keep(shading, &own.shading, &inherited.shading),
            borders: keep(borders, &own.borders, &inherited.borders),
            suppress_hyphens: keep(suppress_hyphens, &own.suppress_hyphens, &inherited.suppress_hyphens),
            suppress_line_numbers: keep(suppress_line_numbers, &own.suppress_line_numbers, &inherited.suppress_line_numbers),
            bidi: keep(bidi, &own.bidi, &inherited.bidi),
            text_direction: keep(text_direction, &own.text_direction, &inherited.text_direction),
            drop_cap: keep(drop_cap, &own.drop_cap, &inherited.drop_cap),
            drop_cap_margin: keep(drop_cap_margin, &own.drop_cap_margin, &inherited.drop_cap_margin),
            drop_cap_distance: keep(drop_cap_distance, &own.drop_cap_distance, &inherited.drop_cap_distance),
            drop_cap_font: keep(drop_cap_font, &own.drop_cap_font, &inherited.drop_cap_font),
            drop_cap_indent_first: keep(drop_cap_indent_first, &own.drop_cap_indent_first, &inherited.drop_cap_indent_first),
            drop_cap_sized: keep(drop_cap_sized, &own.drop_cap_sized, &inherited.drop_cap_sized),
            frame: keep(frame, &own.frame, &inherited.frame),
            kinsoku: keep(kinsoku, &own.kinsoku, &inherited.kinsoku),
            word_wrap: keep(word_wrap, &own.word_wrap, &inherited.word_wrap),
            overflow_punct: keep(overflow_punct, &own.overflow_punct, &inherited.overflow_punct),
            top_line_punct: keep(top_line_punct, &own.top_line_punct, &inherited.top_line_punct),
            auto_space_de: keep(auto_space_de, &own.auto_space_de, &inherited.auto_space_de),
            auto_space_dn: keep(auto_space_dn, &own.auto_space_dn, &inherited.auto_space_dn),
            num_change: keep(num_change, &own.num_change, &inherited.num_change),
            fmt_change: keep(fmt_change, &own.fmt_change, &inherited.fmt_change),
            snap_to_grid: keep(snap_to_grid, &own.snap_to_grid, &inherited.snap_to_grid),
            div_id: keep(div_id, &own.div_id, &inherited.div_id),
            text_alignment: keep(text_alignment, &own.text_alignment, &inherited.text_alignment),
            kashida: keep(kashida, &own.kashida, &inherited.kashida),
        }
    }
    pub fn overlaid(mut self, patch: &ParaProps) -> ParaProps {
        self.overlay(patch);
        self
    }
    pub fn is_empty(&self) -> bool {
        *self == ParaProps::default()
    }
    /// After setting indents in points: keep the indents in characters (left, right, first line)
    /// an inherited style may set from winning over them, as Word does (`w:firstLineChars="0"`).
    pub fn cancel_char_indents(&mut self, left: bool, right: bool, first: bool) {
        for (on, chars) in [(left, &mut self.indent_left_chars), (right, &mut self.indent_right_chars), (first, &mut self.indent_first_chars)] {
            if on {
                *chars = Some(0.0);
            }
        }
    }
    /// Just the formatting: without the tracked changes.
    pub fn formatting(&self) -> ParaProps {
        ParaProps { num_change: None, fmt_change: None, ..self.clone() }
    }
}

#[cfg(test)]
mod double_width_tests {
    use super::*;

    #[test]
    fn double_widths_keep_exact_strokes_and_word_fallbacks() {
        for (widths, word) in [
            ([0.7, 0.2, 0.05], BorderStyle::ThinThickSmallGap),
            ([0.1, 0.2, 0.45], BorderStyle::ThickThinSmallGap),
            ([0.1, 0.2, 0.1], BorderStyle::Double),
        ] {
            let border = Border::default().double_widths(widths).unwrap();
            assert_eq!(border.style.stroke_widths(), Some(widths));
            assert_eq!(border.style.word(), word);
        }
        assert_eq!(std::mem::size_of::<Border>(), 16);
        assert_eq!(std::mem::size_of::<Option<Border>>(), 16);
        assert_eq!(std::mem::size_of::<Borders>(), 96);
        assert_eq!(Border::default().double_widths([0.33; 3]).unwrap().style.stroke_widths(), Some([0.35; 3]));
        assert_eq!(Border::default().double_widths([8.0; 3]).unwrap().style.stroke_widths(), Some([4.0; 3]));
        assert_eq!(Border::default().double_widths([1584.0, 0.001, 0.001]).unwrap().style.stroke_widths(), Some([11.9, 0.05, 0.05]));
        assert_eq!(Border::default().double_widths([0.001, 0.0, 1.0]).unwrap().style.stroke_widths(), Some([0.05, 0.0, 1.0]));
    }

    #[test]
    fn double_widths_reject_invalid_parts_and_missing_strokes() {
        for widths in [[f32::NAN, 1.0, 1.0], [-1.0, 1.0, 1.0], [0.0; 3], [1584.1, 1.0, 1.0], [0.0, 1.0, 0.0], [f32::INFINITY; 3]] {
            assert!(Border::default().double_widths(widths).is_none(), "{widths:?}");
        }
    }
}
