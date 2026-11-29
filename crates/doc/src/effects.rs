//! Shape effects (DrawingML `a:effectLst`, ECMA-376 Part 1 §20.1.8): an outer shadow, an inner
//! shadow, a glow and soft edges, and a reflection. Lengths are points, angles degrees, transparencies percent (0 = opaque).
//!
//! Renderers approximate the blurs with [`bands`]: a few copies of the shape's silhouette, grown
//! or shrunk by steps and overlaid with partial opacity, so the screen and PDF output (which has
//! no blur filter) match.

use serde::{Deserialize, Serialize};

use crate::props::Rgb;
use crate::wordart::Reflection;

/// Largest blur radius, points.
pub const MAX_BLUR: f32 = 100.0;
/// Largest shadow distance, points.
pub const MAX_DISTANCE: f32 = 200.0;
/// Largest shadow scale, percent either way (`sx`, `sy`).
pub const MAX_SHADOW_SCALE_PERCENT: f32 = 10_000.0;
/// Largest shadow skew, degrees either way (`kx`, `ky`).
pub const MAX_SHADOW_SKEW: f32 = 89.0;
/// Largest glow size, points.
pub const MAX_GLOW: f32 = 150.0;
/// Largest soft-edge radius, points.
pub const MAX_SOFT_EDGE: f32 = 100.0;

/// The effects on a shape. Empty (the default) draws the shape plainly.
#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShapeEffects {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow: Option<Shadow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glow: Option<Glow>,
    /// Soft-edge radius, points: the shape fades out over this distance inside its outline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub soft_edge: Option<f32>,
    /// An inner shadow (`a:innerShdw`): the shape's inner edges shaded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inner_shadow: Option<InnerShadow>,
    /// A mirror image of the shape below it, fading out (`a:reflection`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reflection: Option<Reflection>,
    /// Top bevel (DrawingML `a:sp3d/a:bevelT`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bevel: Option<Bevel>,
    /// The rest of 3-D Format and 3-D Rotation (`a:scene3d`, `a:sp3d`), as read from a file;
    /// `None` when the shape has none beyond a top bevel (all defaults count as none: a front
    /// camera, a three-point light from the top, no depth or contour, warm matte).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub three_d: Option<Shape3d>,
}

/// Largest bevel width or height, points.
pub const MAX_BEVEL: f32 = 1584.0;

/// A bevel's profile (ECMA-376 ST_BevelPresetType).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BevelPreset {
    #[default]
    Circle,
    RelaxedInset,
    Cross,
    CoolSlant,
    Angle,
    SoftRound,
    Convex,
    Slope,
    Divot,
    Riblet,
    HardEdge,
    ArtDeco,
}

/// Shape Effects › Bevel's gallery, row by row: (preset, file id, label).
pub const BEVEL_PRESETS: [(BevelPreset, &str, &str); 12] = [
    (BevelPreset::Circle, "circle", "Circle"),
    (BevelPreset::RelaxedInset, "relaxedInset", "Relaxed Inset"),
    (BevelPreset::Cross, "cross", "Cross"),
    (BevelPreset::CoolSlant, "coolSlant", "Cool Slant"),
    (BevelPreset::Angle, "angle", "Angle"),
    (BevelPreset::SoftRound, "softRound", "Soft Round"),
    (BevelPreset::Convex, "convex", "Convex"),
    (BevelPreset::Slope, "slope", "Slope"),
    (BevelPreset::Divot, "divot", "Divot"),
    (BevelPreset::Riblet, "riblet", "Riblet"),
    (BevelPreset::HardEdge, "hardEdge", "Hard Edge"),
    (BevelPreset::ArtDeco, "artDeco", "Art Deco"),
];

impl BevelPreset {
    /// The file id (`prst`), e.g. `relaxedInset`.
    pub fn id(self) -> &'static str {
        BEVEL_PRESETS.iter().find(|p| p.0 == self).map_or("circle", |p| p.1)
    }
    /// The preset with file id `id`.
    pub fn from_id(id: &str) -> Option<BevelPreset> {
        BEVEL_PRESETS.iter().find(|p| p.1 == id).map(|p| p.0)
    }
    /// The gallery label, e.g. `Relaxed Inset`.
    pub fn label(self) -> &'static str {
        BEVEL_PRESETS.iter().find(|p| p.0 == self).map_or("Circle", |p| p.2)
    }
}

/// A shape's top bevel: `width` and `height` in points.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Bevel {
    pub preset: BevelPreset,
    pub width: f32,
    pub height: f32,
}

impl Default for Bevel {
    fn default() -> Self {
        Bevel { preset: BevelPreset::Circle, width: 6.0, height: 6.0 }
    }
}

impl Bevel {
    /// A gallery preset by file id, 6 × 6 pt; `None` for an unknown id.
    pub fn preset(id: &str) -> Option<Bevel> {
        BevelPreset::from_id(id).map(|preset| Bevel { preset, ..Bevel::default() })
    }
    /// Finite, in range (0..=MAX_BEVEL).
    pub fn sanitized(self) -> Bevel {
        Bevel { preset: self.preset, width: clamp(self.width, 0.0, MAX_BEVEL, 6.0), height: clamp(self.height, 0.0, MAX_BEVEL, 6.0) }
    }
}

/// Largest 3-D depth or contour width, points, either way (`a:sp3d`, as for bevels).
pub const MAX_DEPTH: f32 = MAX_BEVEL;
/// A full turn in 60000ths of a degree; `a:rot` angles are below it.
pub const FULL_TURN: u32 = 21_600_000;
/// Largest camera field of view (`fov`), 60000ths of a degree.
pub const MAX_FOV: u32 = 10_800_000;

/// An enum over one ECMA-376 simple type's ids: `id()`, `from_id()`, serde as the id.
macro_rules! id_enum {
    ($(#[$m:meta])* $name:ident, $all:ident, default $d:ident, { $($v:ident = $id:literal,)* }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
        pub enum $name {
            $(#[serde(rename = $id)] $v,)*
        }
        impl Default for $name {
            fn default() -> Self {
                $name::$d
            }
        }
        /// Every value with its file id.
        pub const $all: &[($name, &str)] = &[$(($name::$v, $id),)*];
        impl $name {
            /// The file id.
            pub fn id(self) -> &'static str {
                $all.iter().find(|p| p.0 == self).map_or("", |p| p.1)
            }
            /// The value with file id `id`; `None` for an unknown id.
            pub fn from_id(id: &str) -> Option<$name> {
                $all.iter().find(|p| p.1 == id).map(|p| p.0)
            }
        }
    };
}

id_enum!(
    /// A 3-D camera preset (ECMA-376 ST_PresetCameraType, §20.1.10.47).
    CameraPreset, CAMERA_PRESETS, default OrthographicFront, {
    LegacyObliqueTopLeft = "legacyObliqueTopLeft",
    LegacyObliqueTop = "legacyObliqueTop",
    LegacyObliqueTopRight = "legacyObliqueTopRight",
    LegacyObliqueLeft = "legacyObliqueLeft",
    LegacyObliqueFront = "legacyObliqueFront",
    LegacyObliqueRight = "legacyObliqueRight",
    LegacyObliqueBottomLeft = "legacyObliqueBottomLeft",
    LegacyObliqueBottom = "legacyObliqueBottom",
    LegacyObliqueBottomRight = "legacyObliqueBottomRight",
    LegacyPerspectiveTopLeft = "legacyPerspectiveTopLeft",
    LegacyPerspectiveTop = "legacyPerspectiveTop",
    LegacyPerspectiveTopRight = "legacyPerspectiveTopRight",
    LegacyPerspectiveLeft = "legacyPerspectiveLeft",
    LegacyPerspectiveFront = "legacyPerspectiveFront",
    LegacyPerspectiveRight = "legacyPerspectiveRight",
    LegacyPerspectiveBottomLeft = "legacyPerspectiveBottomLeft",
    LegacyPerspectiveBottom = "legacyPerspectiveBottom",
    LegacyPerspectiveBottomRight = "legacyPerspectiveBottomRight",
    OrthographicFront = "orthographicFront",
    IsometricTopUp = "isometricTopUp",
    IsometricTopDown = "isometricTopDown",
    IsometricBottomUp = "isometricBottomUp",
    IsometricBottomDown = "isometricBottomDown",
    IsometricLeftUp = "isometricLeftUp",
    IsometricLeftDown = "isometricLeftDown",
    IsometricRightUp = "isometricRightUp",
    IsometricRightDown = "isometricRightDown",
    IsometricOffAxis1Left = "isometricOffAxis1Left",
    IsometricOffAxis1Right = "isometricOffAxis1Right",
    IsometricOffAxis1Top = "isometricOffAxis1Top",
    IsometricOffAxis2Left = "isometricOffAxis2Left",
    IsometricOffAxis2Right = "isometricOffAxis2Right",
    IsometricOffAxis2Top = "isometricOffAxis2Top",
    IsometricOffAxis3Left = "isometricOffAxis3Left",
    IsometricOffAxis3Right = "isometricOffAxis3Right",
    IsometricOffAxis3Bottom = "isometricOffAxis3Bottom",
    IsometricOffAxis4Left = "isometricOffAxis4Left",
    IsometricOffAxis4Right = "isometricOffAxis4Right",
    IsometricOffAxis4Bottom = "isometricOffAxis4Bottom",
    ObliqueTopLeft = "obliqueTopLeft",
    ObliqueTop = "obliqueTop",
    ObliqueTopRight = "obliqueTopRight",
    ObliqueLeft = "obliqueLeft",
    ObliqueRight = "obliqueRight",
    ObliqueBottomLeft = "obliqueBottomLeft",
    ObliqueBottom = "obliqueBottom",
    ObliqueBottomRight = "obliqueBottomRight",
    PerspectiveFront = "perspectiveFront",
    PerspectiveLeft = "perspectiveLeft",
    PerspectiveRight = "perspectiveRight",
    PerspectiveAbove = "perspectiveAbove",
    PerspectiveBelow = "perspectiveBelow",
    PerspectiveAboveLeftFacing = "perspectiveAboveLeftFacing",
    PerspectiveAboveRightFacing = "perspectiveAboveRightFacing",
    PerspectiveContrastingLeftFacing = "perspectiveContrastingLeftFacing",
    PerspectiveContrastingRightFacing = "perspectiveContrastingRightFacing",
    PerspectiveHeroicLeftFacing = "perspectiveHeroicLeftFacing",
    PerspectiveHeroicRightFacing = "perspectiveHeroicRightFacing",
    PerspectiveHeroicExtremeLeftFacing = "perspectiveHeroicExtremeLeftFacing",
    PerspectiveHeroicExtremeRightFacing = "perspectiveHeroicExtremeRightFacing",
    PerspectiveRelaxed = "perspectiveRelaxed",
    PerspectiveRelaxedModerately = "perspectiveRelaxedModerately",
});

/// Shape Effects › 3-D Rotation's gallery in order: (group, camera preset, label). Group names and
/// counts follow Word's Parallel, Perspective and Oblique sections; exact labels and order are
/// unverified (most likely).
pub const ROTATION_PRESETS: [(&str, CameraPreset, &str); 25] = [
    ("Parallel", CameraPreset::IsometricLeftDown, "Isometric: Left Down"),
    ("Parallel", CameraPreset::IsometricRightUp, "Isometric: Right Up"),
    ("Parallel", CameraPreset::IsometricTopUp, "Isometric: Top Up"),
    ("Parallel", CameraPreset::IsometricBottomDown, "Isometric: Bottom Down"),
    ("Parallel", CameraPreset::IsometricOffAxis1Left, "Off Axis 1: Left"),
    ("Parallel", CameraPreset::IsometricOffAxis1Right, "Off Axis 1: Right"),
    ("Parallel", CameraPreset::IsometricOffAxis1Top, "Off Axis 1: Top"),
    ("Parallel", CameraPreset::IsometricOffAxis2Left, "Off Axis 2: Left"),
    ("Parallel", CameraPreset::IsometricOffAxis2Right, "Off Axis 2: Right"),
    ("Parallel", CameraPreset::IsometricOffAxis2Top, "Off Axis 2: Top"),
    ("Perspective", CameraPreset::PerspectiveFront, "Perspective: Front"),
    ("Perspective", CameraPreset::PerspectiveLeft, "Perspective: Left"),
    ("Perspective", CameraPreset::PerspectiveRight, "Perspective: Right"),
    ("Perspective", CameraPreset::PerspectiveBelow, "Perspective: Below"),
    ("Perspective", CameraPreset::PerspectiveAbove, "Perspective: Above"),
    ("Perspective", CameraPreset::PerspectiveRelaxedModerately, "Perspective: Relaxed Moderately"),
    ("Perspective", CameraPreset::PerspectiveRelaxed, "Perspective: Relaxed"),
    ("Perspective", CameraPreset::PerspectiveContrastingLeftFacing, "Perspective: Contrasting Left"),
    ("Perspective", CameraPreset::PerspectiveContrastingRightFacing, "Perspective: Contrasting Right"),
    ("Perspective", CameraPreset::PerspectiveHeroicExtremeLeftFacing, "Perspective: Heroic Extreme Left"),
    ("Perspective", CameraPreset::PerspectiveHeroicExtremeRightFacing, "Perspective: Heroic Extreme Right"),
    ("Oblique", CameraPreset::ObliqueTopLeft, "Oblique: Top Left"),
    ("Oblique", CameraPreset::ObliqueTopRight, "Oblique: Top Right"),
    ("Oblique", CameraPreset::ObliqueBottomLeft, "Oblique: Bottom Left"),
    ("Oblique", CameraPreset::ObliqueBottomRight, "Oblique: Bottom Right"),
];

id_enum!(
    /// A 3-D light rig (ECMA-376 ST_LightRigType, §20.1.10.30).
    LightRigType, LIGHT_RIGS, default ThreePt, {
    LegacyFlat1 = "legacyFlat1",
    LegacyFlat2 = "legacyFlat2",
    LegacyFlat3 = "legacyFlat3",
    LegacyFlat4 = "legacyFlat4",
    LegacyNormal1 = "legacyNormal1",
    LegacyNormal2 = "legacyNormal2",
    LegacyNormal3 = "legacyNormal3",
    LegacyNormal4 = "legacyNormal4",
    LegacyHarsh1 = "legacyHarsh1",
    LegacyHarsh2 = "legacyHarsh2",
    LegacyHarsh3 = "legacyHarsh3",
    LegacyHarsh4 = "legacyHarsh4",
    ThreePt = "threePt",
    Balanced = "balanced",
    Soft = "soft",
    Harsh = "harsh",
    Flood = "flood",
    Contrasting = "contrasting",
    Morning = "morning",
    Sunrise = "sunrise",
    Sunset = "sunset",
    Chilly = "chilly",
    Freezing = "freezing",
    Flat = "flat",
    TwoPt = "twoPt",
    Glow = "glow",
    BrightRoom = "brightRoom",
});

id_enum!(
    /// Where a light rig points from (ECMA-376 ST_LightRigDirection, §20.1.10.29).
    LightDirection, LIGHT_DIRECTIONS, default Top, {
    TopLeft = "tl",
    Top = "t",
    TopRight = "tr",
    Left = "l",
    Right = "r",
    BottomLeft = "bl",
    Bottom = "b",
    BottomRight = "br",
});

id_enum!(
    /// A 3-D surface material (ECMA-376 ST_PresetMaterialType, §20.1.10.49).
    Material, MATERIALS, default WarmMatte, {
    LegacyMatte = "legacyMatte",
    LegacyPlastic = "legacyPlastic",
    LegacyMetal = "legacyMetal",
    LegacyWireframe = "legacyWireframe",
    Matte = "matte",
    Plastic = "plastic",
    Metal = "metal",
    WarmMatte = "warmMatte",
    TranslucentPowder = "translucentPowder",
    Powder = "powder",
    DkEdge = "dkEdge",
    SoftEdge = "softEdge",
    Clear = "clear",
    Flat = "flat",
    Softmetal = "softmetal",
});

/// A 3-D rotation (`a:rot`, ECMA-376 CT_SphereCoords §20.1.5.11): latitude, longitude and
/// revolution in 60000ths of a degree, each below [`FULL_TURN`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Rotation3d {
    pub lat: u32,
    pub lon: u32,
    pub rev: u32,
}

impl Rotation3d {
    /// Each angle below a full turn.
    pub fn sanitized(self) -> Rotation3d {
        Rotation3d { lat: self.lat % FULL_TURN, lon: self.lon % FULL_TURN, rev: self.rev % FULL_TURN }
    }
}

/// A 3-D camera (`a:camera`, ECMA-376 §20.1.5.5): preset, field of view (60000ths of a degree),
/// zoom (1000ths of a percent) and rotation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Camera3d {
    pub preset: CameraPreset,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fov: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zoom: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rot: Option<Rotation3d>,
}

/// A 3-D light rig (`a:lightRig`, ECMA-376 §20.1.5.9).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LightRig3d {
    pub rig: LightRigType,
    pub dir: LightDirection,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rot: Option<Rotation3d>,
}

/// A shape's 3-D Format and 3-D Rotation beyond its top bevel (DrawingML `a:scene3d` and
/// `a:sp3d`, ECMA-376 §20.1.4.1.26, §20.1.5.12). Lengths are points: `z` (distance from the
/// ground, may be negative), `depth` (`extrusionH`) and `contour` (`contourW`).
#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Shape3d {
    pub camera: Camera3d,
    pub light: LightRig3d,
    pub z: f32,
    pub depth: f32,
    pub contour: f32,
    pub material: Material,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bottom_bevel: Option<Bevel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub depth_color: Option<Rgb>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contour_color: Option<Rgb>,
}

impl Shape3d {
    /// Finite, in range; a zero-size bottom bevel dropped.
    pub fn sanitized(self) -> Shape3d {
        Shape3d {
            camera: Camera3d { fov: self.camera.fov.map(|f| f.min(MAX_FOV)), rot: self.camera.rot.map(Rotation3d::sanitized), ..self.camera },
            light: LightRig3d { rot: self.light.rot.map(Rotation3d::sanitized), ..self.light },
            z: clamp(self.z, -MAX_DEPTH, MAX_DEPTH, 0.0),
            depth: clamp(self.depth, 0.0, MAX_DEPTH, 0.0),
            contour: clamp(self.contour, 0.0, MAX_DEPTH, 0.0),
            bottom_bevel: self.bottom_bevel.map(Bevel::sanitized).filter(|b| b.width > 0.0 || b.height > 0.0),
            ..self
        }
    }
}

/// An inner shadow (DrawingML `a:innerShdw`, ECMA-376 Part 1 §20.1.8.40): the shape's inner edges
/// shaded, as if the outline cast a blurred shadow `distance` points in direction `angle` (degrees
/// clockwise from the positive x axis, y down) onto the shape's own face. The shade shows on the
/// side the angle points away from. It stays inside the shape, so it adds nothing to the extent.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct InnerShadow {
    pub color: Rgb,
    pub transparency: f32,
    pub blur: f32,
    pub distance: f32,
    pub angle: f32,
}

impl Default for InnerShadow {
    /// "Inside: Top Left".
    fn default() -> Self {
        InnerShadow { color: Rgb::BLACK, transparency: 50.0, blur: 5.0, distance: 4.0, angle: 45.0 }
    }
}

/// Word's Inner shadow presets (id, label), row by row of its 3 × 3 grid.
pub const INNER_SHADOW_PRESETS: [(&str, &str); 9] = [
    ("insideTopLeft", "Inside: Top Left"),
    ("insideTop", "Inside: Top"),
    ("insideTopRight", "Inside: Top Right"),
    ("insideLeft", "Inside: Left"),
    ("insideCenter", "Inside: Center"),
    ("insideRight", "Inside: Right"),
    ("insideBottomLeft", "Inside: Bottom Left"),
    ("insideBottom", "Inside: Bottom"),
    ("insideBottomRight", "Inside: Bottom Right"),
];

impl InnerShadow {
    /// A preset by id (see [`INNER_SHADOW_PRESETS`]).
    pub fn preset(id: &str) -> Option<InnerShadow> {
        let d = InnerShadow::default();
        let angle = match id {
            "insideTopLeft" => 45.0,
            "insideTop" => 90.0,
            "insideTopRight" => 135.0,
            "insideLeft" => 0.0,
            "insideRight" => 180.0,
            "insideBottomLeft" => 315.0,
            "insideBottom" => 270.0,
            "insideBottomRight" => 225.0,
            "insideCenter" => return Some(InnerShadow { transparency: 0.0, blur: 9.0, distance: 0.0, angle: 0.0, ..d }),
            _ => return None,
        };
        Some(InnerShadow { angle, ..d })
    }
    /// Finite, in range (the same limits as [`Shadow::sanitized`]).
    pub fn sanitized(self) -> InnerShadow {
        let angle = clamp(self.angle, -1e6, 1e6, 45.0).rem_euclid(360.0);
        InnerShadow {
            color: self.color,
            transparency: clamp(self.transparency, 0.0, 100.0, 50.0),
            blur: clamp(self.blur, 0.0, MAX_BLUR, 0.0),
            distance: clamp(self.distance, 0.0, MAX_DISTANCE, 0.0),
            angle: if angle.is_finite() && angle < 360.0 { angle } else { 0.0 },
        }
    }
    /// The shadow's offset, points (x right, y down).
    pub fn offset(&self) -> (f32, f32) {
        let s = self.sanitized();
        let a = s.angle.to_radians();
        (s.distance * a.cos(), s.distance * a.sin())
    }
    /// Opacity 0..1.
    pub fn opacity(&self) -> f32 {
        1.0 - self.sanitized().transparency / 100.0
    }
}

/// An outer shadow: a blurred copy of the shape's silhouette cast `distance` points away in
/// direction `angle` (degrees clockwise from the positive x axis, y pointing down).
///
/// `rot_with_shape` (DrawingML `rotWithShape`, true when absent) says whether that direction is
/// the shape's own, turning with it when it is rotated or flipped, or the page's. Word's shadow
/// presets write `rotWithShape="0"`: the light stays put as the shape turns.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Shadow {
    pub color: Rgb,
    pub transparency: f32,
    pub blur: f32,
    pub distance: f32,
    pub angle: f32,
    pub rot_with_shape: bool,
    /// Horizontal and vertical scale, percent (`sx`, `sy`; negative mirrors). 100 = unscaled.
    pub scale_x: f32,
    pub scale_y: f32,
    /// Horizontal and vertical skew, degrees (`kx`, `ky`).
    pub skew_x: f32,
    pub skew_y: f32,
    /// The point of the shape's box the scale and skew are anchored at (`algn`); `None` = derived
    /// from the offset when written.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub align: Option<ShadowAlign>,
}

/// `ST_RectAlignment` (ECMA-376 Part 1 §20.1.10.53): where a shadow's scale and skew are anchored.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ShadowAlign {
    TopLeft,
    Top,
    TopRight,
    Left,
    Center,
    Right,
    BottomLeft,
    #[default]
    Bottom,
    BottomRight,
}

impl ShadowAlign {
    const ALL: [(ShadowAlign, &'static str); 9] = [
        (ShadowAlign::TopLeft, "tl"),
        (ShadowAlign::Top, "t"),
        (ShadowAlign::TopRight, "tr"),
        (ShadowAlign::Left, "l"),
        (ShadowAlign::Center, "ctr"),
        (ShadowAlign::Right, "r"),
        (ShadowAlign::BottomLeft, "bl"),
        (ShadowAlign::Bottom, "b"),
        (ShadowAlign::BottomRight, "br"),
    ];
    /// From an `algn` value.
    pub fn from_ooxml(s: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, v)| *v == s).map(|(a, _)| *a)
    }
    /// The `algn` value.
    pub fn to_ooxml(self) -> &'static str {
        Self::ALL.iter().find(|(a, _)| *a == self).map_or("b", |(_, v)| v)
    }
    /// The anchor as fractions of the box from its centre (x right, y down; -0.5..0.5).
    pub fn origin(self) -> [f32; 2] {
        use ShadowAlign::*;
        let x = match self {
            TopLeft | Left | BottomLeft => -0.5,
            Top | Center | Bottom => 0.0,
            TopRight | Right | BottomRight => 0.5,
        };
        let y = match self {
            TopLeft | Top | TopRight => -0.5,
            Left | Center | Right => 0.0,
            BottomLeft | Bottom | BottomRight => 0.5,
        };
        [x, y]
    }
    /// The anchor a writer derives from a shadow's offset `(dx, dy)` (y down) when none is set:
    /// the side the shadow falls away from.
    pub fn derived(dx: f32, dy: f32) -> ShadowAlign {
        let eps = 0.01;
        let col = if dx > eps {
            0
        } else if dx < -eps {
            2
        } else {
            1
        };
        let row = if dy > eps {
            0
        } else if dy < -eps {
            2
        } else {
            1
        };
        [
            [ShadowAlign::TopLeft, ShadowAlign::Top, ShadowAlign::TopRight],
            [ShadowAlign::Left, ShadowAlign::Center, ShadowAlign::Right],
            [ShadowAlign::BottomLeft, ShadowAlign::Bottom, ShadowAlign::BottomRight],
        ][row][col]
    }
}

/// Word's Perspective shadow presets (id, label), in its menu order.
pub const PERSPECTIVE_SHADOW_PRESETS: [(&str, &str); 5] = [
    ("perspectiveUpperLeft", "Perspective: Upper Left"),
    ("perspectiveUpperRight", "Perspective: Upper Right"),
    ("perspectiveBelow", "Perspective: Below"),
    ("perspectiveLowerLeft", "Perspective: Lower Left"),
    ("perspectiveLowerRight", "Perspective: Lower Right"),
];

type PerspectiveRow = (&'static str, f32, f32, f32, f32, f32, f32, ShadowAlign, f32);

/// The Perspective presets' values, one row per id: blur pt, distance pt, direction deg, scale x %,
/// scale y %, skew x deg, anchor, transparency %. All are black with `rotWithShape="0"`.
///
/// Upper Left is measured from a Word document (`blurRad="76200" dir="13500000" sy="23000"
/// kx="1200000" algn="br"`, alpha 20000); the other four are not verified against Word yet.
const PERSPECTIVE_SHADOW_VALUES: [PerspectiveRow; 5] = [
    ("perspectiveUpperLeft", 6.0, 0.0, 225.0, 100.0, 23.0, 20.0, ShadowAlign::BottomRight, 80.0),
    ("perspectiveUpperRight", 6.0, 0.0, 315.0, 100.0, 23.0, -20.0, ShadowAlign::BottomLeft, 80.0),
    ("perspectiveBelow", 12.0, 25.0, 90.0, 90.0, -19.0, 0.0, ShadowAlign::Bottom, 85.0),
    ("perspectiveLowerLeft", 6.0, 1.0, 135.0, 100.0, -23.0, 13.34, ShadowAlign::BottomLeft, 80.0),
    ("perspectiveLowerRight", 6.0, 1.0, 45.0, 100.0, -23.0, -13.34, ShadowAlign::BottomRight, 80.0),
];

impl Default for Shadow {
    /// "Offset: Bottom Right".
    fn default() -> Self {
        Shadow {
            color: Rgb::BLACK,
            transparency: 60.0,
            blur: 4.0,
            distance: 3.0,
            angle: 45.0,
            rot_with_shape: false,
            scale_x: 100.0,
            scale_y: 100.0,
            skew_x: 0.0,
            skew_y: 0.0,
            align: None,
        }
    }
}

/// A glow: a soft band of colour `size` points wide around the shape's outline.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Glow {
    pub color: Rgb,
    pub size: f32,
    pub transparency: f32,
}

impl Default for Glow {
    fn default() -> Self {
        Glow { color: Rgb(0x15, 0x60, 0x82), size: 5.0, transparency: 60.0 }
    }
}

fn clamp(v: f32, lo: f32, hi: f32, dflt: f32) -> f32 {
    if v.is_finite() { v.clamp(lo, hi) } else { dflt }
}

/// The outer-shadow presets (no perspective shadows): id, label.
pub const SHADOW_PRESETS: [(&str, &str); 9] = [
    ("offsetBottomRight", "Offset: Bottom Right"),
    ("offsetBottom", "Offset: Bottom"),
    ("offsetBottomLeft", "Offset: Bottom Left"),
    ("offsetRight", "Offset: Right"),
    ("offsetCenter", "Offset: Center"),
    ("offsetLeft", "Offset: Left"),
    ("offsetTopRight", "Offset: Top Right"),
    ("offsetTop", "Offset: Top"),
    ("offsetTopLeft", "Offset: Top Left"),
];

impl Shadow {
    /// A preset by id (see [`SHADOW_PRESETS`]).
    pub fn preset(id: &str) -> Option<Shadow> {
        let d = Shadow::default();
        let angle = match id {
            "offsetBottomRight" => 45.0,
            "offsetBottom" => 90.0,
            "offsetBottomLeft" => 135.0,
            "offsetLeft" => 180.0,
            "offsetTopLeft" => 225.0,
            "offsetTop" => 270.0,
            "offsetTopRight" => 315.0,
            "offsetRight" => 0.0,
            "offsetCenter" => return Some(Shadow { distance: 0.0, blur: 5.0, ..d }),
            _ => {
                let &(_, blur, distance, angle, scale_x, scale_y, skew_x, align, transparency) =
                    PERSPECTIVE_SHADOW_VALUES.iter().find(|row| row.0 == id)?;
                return Some(Shadow {
                    color: Rgb::BLACK,
                    transparency,
                    blur,
                    distance,
                    angle,
                    rot_with_shape: false,
                    scale_x,
                    scale_y,
                    skew_x,
                    skew_y: 0.0,
                    align: Some(align),
                });
            }
        };
        Some(Shadow { angle, ..d })
    }
    /// Finite, in range.
    pub fn sanitized(self) -> Shadow {
        let angle = clamp(self.angle, -1e6, 1e6, 45.0).rem_euclid(360.0);
        Shadow {
            color: self.color,
            transparency: clamp(self.transparency, 0.0, 100.0, 60.0),
            blur: clamp(self.blur, 0.0, MAX_BLUR, 0.0),
            distance: clamp(self.distance, 0.0, MAX_DISTANCE, 0.0),
            angle: if angle.is_finite() && angle < 360.0 { angle } else { 0.0 },
            rot_with_shape: self.rot_with_shape,
            scale_x: clamp(self.scale_x, -MAX_SHADOW_SCALE_PERCENT, MAX_SHADOW_SCALE_PERCENT, 100.0),
            scale_y: clamp(self.scale_y, -MAX_SHADOW_SCALE_PERCENT, MAX_SHADOW_SCALE_PERCENT, 100.0),
            skew_x: clamp(self.skew_x, -MAX_SHADOW_SKEW, MAX_SHADOW_SKEW, 0.0),
            skew_y: clamp(self.skew_y, -MAX_SHADOW_SKEW, MAX_SHADOW_SKEW, 0.0),
            align: self.align,
        }
    }
    /// The shadow's offset from the shape, points (x right, y down).
    pub fn offset(&self) -> (f32, f32) {
        let s = self.sanitized();
        let a = s.angle.to_radians();
        (s.distance * a.cos(), s.distance * a.sin())
    }
    /// Opacity 0..1.
    pub fn opacity(&self) -> f32 {
        1.0 - self.sanitized().transparency / 100.0
    }
    /// The anchor the scale and skew are applied about: [`Shadow::align`], or the one derived
    /// from the offset.
    pub fn anchor(&self) -> ShadowAlign {
        let (dx, dy) = self.offset();
        self.align.unwrap_or(ShadowAlign::derived(dx, dy))
    }
    /// The scale and skew as a [`ShadowTransform`] (the one Word 2007 WordArt's perspective
    /// shadow is drawn with), applied before the offset; `None` when the shadow is neither scaled
    /// nor skewed. Scale goes first, then the skew (`kx`: `x' = x + tan(kx)·(y - anchor)`, y down).
    pub fn transform(&self) -> Option<ShadowTransform> {
        let s = self.sanitized();
        if s.scale_x == 100.0 && s.scale_y == 100.0 && s.skew_x == 0.0 && s.skew_y == 0.0 {
            return None;
        }
        let (sx, sy) = (s.scale_x / 100.0, s.scale_y / 100.0);
        let (tx, ty) = (s.skew_x.to_radians().tan(), s.skew_y.to_radians().tan());
        // y-down [[sx, tx·sy], [ty·sx, sy]] in VML's y-up terms (see `ShadowTransform`).
        let t = ShadowTransform { matrix: [sx, -tx * sy, -ty * sx, sy], origin: s.anchor().origin() };
        ShadowExtra { second: None, transform: Some(t) }.sanitized().and_then(|e| e.transform)
    }
}

impl ShadowTransform {
    /// The y-down affine `[a, b, c, d, e, f]` (`x' = a·x + c·y + e`, `y' = b·x + d·y + f`) of this
    /// transform over the box `(x, y, w, h)`.
    pub fn affine(&self, (x, y, w, h): (f64, f64, f64, f64)) -> [f64; 6] {
        let [sxx, sxy, syx, syy] = self.matrix.map(f64::from);
        let (a, b, c, d) = (sxx, -syx, -sxy, syy);
        let ox = x + w / 2.0 + f64::from(self.origin[0]) * w;
        let oy = y + h / 2.0 + f64::from(self.origin[1]) * h;
        [a, b, c, d, ox - a * ox - c * oy, oy - b * ox - d * oy]
    }
}

/// Largest scale or shear term of a [`ShadowTransform`].
pub const MAX_SHADOW_SCALE: f32 = 10.0;

/// Word 2007 WordArt's shadow beyond its first copy (ECMA-376 Part 4 §19.1.2.18, VML `v:shadow`
/// `type` double, emboss and perspective): a second crisp copy and a transform of the first.
#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ShadowExtra {
    /// A second copy, drawn under the first (`double`'s `offset2`, `emboss`'s light copy).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub second: Option<ShadowCopy>,
    /// The first copy's transform (`perspective`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transform: Option<ShadowTransform>,
}

/// A crisp copy of the letters moved by `dx`, `dy` points (y down).
#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ShadowCopy {
    pub dx: f32,
    pub dy: f32,
    pub color: Rgb,
    pub transparency: f32,
}

/// VML's shadow `matrix` 2x2 part (`sxx, sxy, syx, syy`, y pointing up as VML draws it: a negative
/// `sxy` leans the shadow left) applied about `origin`, fractions of the box from its centre
/// (-0.5..0.5; `-0.5, 0.5` is the bottom-left corner), before the shadow's offset.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ShadowTransform {
    pub matrix: [f32; 4],
    pub origin: [f32; 2],
}

impl Default for ShadowTransform {
    fn default() -> Self {
        ShadowTransform { matrix: [1.0, 0.0, 0.0, 1.0], origin: [0.0, 0.0] }
    }
}

impl ShadowExtra {
    /// Finite, in range; `None` when nothing is left.
    pub fn sanitized(self) -> Option<ShadowExtra> {
        let second = self.second.map(|c| ShadowCopy {
            dx: clamp(c.dx, -MAX_DISTANCE, MAX_DISTANCE, 0.0),
            dy: clamp(c.dy, -MAX_DISTANCE, MAX_DISTANCE, 0.0),
            color: c.color,
            transparency: clamp(c.transparency, 0.0, 100.0, 0.0),
        });
        let transform = self.transform.map(|t| {
            let d = ShadowTransform::default();
            let mut matrix = d.matrix;
            for (m, (v, dv)) in matrix.iter_mut().zip(t.matrix.iter().zip(d.matrix)) {
                *m = clamp(*v, -MAX_SHADOW_SCALE, MAX_SHADOW_SCALE, dv);
            }
            ShadowTransform { matrix, origin: t.origin.map(|o| clamp(o, -0.5, 0.5, 0.0)) }
        });
        (second.is_some() || transform.is_some()).then_some(ShadowExtra { second, transform })
    }
}

impl Glow {
    /// Finite, in range.
    pub fn sanitized(self) -> Glow {
        Glow { color: self.color, size: clamp(self.size, 0.0, MAX_GLOW, 0.0), transparency: clamp(self.transparency, 0.0, 100.0, 60.0) }
    }
    /// Opacity 0..1.
    pub fn opacity(&self) -> f32 {
        1.0 - self.sanitized().transparency / 100.0
    }
}

/// Glow Variations' rows, top to bottom (points).
pub const GLOW_VARIATION_SIZES: [f32; 4] = [5.0, 8.0, 11.0, 18.0];

impl Glow {
    /// One Glow Variations cell: `color` (a theme accent) at `size` pt, 60% transparent.
    pub fn variation(color: Rgb, size: f32) -> Glow {
        Glow { color, size, transparency: 60.0 }.sanitized()
    }
}

/// A Glow Variations cell's tooltip: `Glow: 8 point; Accent color 2` (`accent` is 1-based; whole
/// sizes print without decimals).
pub fn glow_variation_tip(size: f32, accent: usize) -> String {
    format!("Glow: {size} point; Accent color {accent}")
}

impl ShapeEffects {
    pub fn is_empty(&self) -> bool {
        self.shadow.is_none()
            && self.glow.is_none()
            && self.soft_edge.is_none()
            && self.inner_shadow.is_none()
            && self.reflection.is_none()
            && self.bevel.is_none()
            && self.three_d.is_none()
    }
    /// Finite, in range; zero-size glows, soft edges and bevels dropped. 3-D settings are kept even
    /// when all default: a chosen front view (Shape Effects › 3-D Rotation › No Rotation) stays.
    pub fn sanitized(self) -> ShapeEffects {
        ShapeEffects {
            shadow: self.shadow.map(Shadow::sanitized),
            glow: self.glow.map(Glow::sanitized).filter(|g| g.size > 0.0),
            soft_edge: self.soft_edge.map(|r| clamp(r, 0.0, MAX_SOFT_EDGE, 0.0)).filter(|r| *r > 0.0),
            inner_shadow: self.inner_shadow.map(InnerShadow::sanitized),
            reflection: self.reflection.map(Reflection::sanitized),
            bevel: self.bevel.map(Bevel::sanitized).filter(|b| b.width > 0.0 || b.height > 0.0),
            three_d: self.three_d.map(Shape3d::sanitized),
        }
    }
    /// How far the effects reach beyond the shape's frame on each side (left, top, right,
    /// bottom), points — what `wp:effectExtent` records. A scaled or skewed shadow's reach
    /// depends on the shape's size: see [`ShapeEffects::extent_in`].
    pub fn extent(&self) -> [f32; 4] {
        self.extent_in(0.0, 0.0)
    }
    /// [`ShapeEffects::extent`] for a shape `w` by `h` points, including a shadow's scale and skew.
    pub fn extent_in(&self, w: f32, h: f32) -> [f32; 4] {
        let e = self.sanitized();
        let mut out = [0.0f32; 4];
        if let Some(g) = e.glow {
            out = [g.size; 4];
        }
        if let Some(s) = e.shadow {
            let (dx, dy) = s.offset();
            let r = s.blur / 2.0;
            let (w, h) = (clamp(w, 0.0, 1e5, 0.0), clamp(h, 0.0, 1e5, 0.0));
            // The transformed box's reach past the frame on each side.
            let mut spill = [0.0f32; 4];
            if let Some(t) = s.transform() {
                let m = t.affine((0.0, 0.0, f64::from(w), f64::from(h)));
                let corners = [(0.0, 0.0), (f64::from(w), 0.0), (0.0, f64::from(h)), (f64::from(w), f64::from(h))]
                    .map(|(x, y)| ((m[0] * x + m[2] * y + m[4]) as f32, (m[1] * x + m[3] * y + m[5]) as f32));
                for (x, y) in corners {
                    spill = [spill[0].max(-x), spill[1].max(-y), spill[2].max(x - w), spill[3].max(y - h)];
                }
            }
            let reach = [r - dx + spill[0], r - dy + spill[1], r + dx + spill[2], r + dy + spill[3]];
            for (o, v) in out.iter_mut().zip(reach) {
                *o = o.max(v.max(0.0));
            }
        }
        out.map(|v| (v * 100.0).round() / 100.0)
    }
}

/// One band of a bevel's lighting: the part of the outline shrunk by `inset` points (on every
/// side) that the same shrunk outline moved by (`dx`, `dy`) does not cover, painted white
/// (`light`) or black at opacity `alpha`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BevelBand {
    pub inset: f32,
    pub dx: f32,
    pub dy: f32,
    pub light: bool,
    pub alpha: f32,
}

/// Bevel lighting from the top for a `w` × `h` point shape: inside its outline, a band `width`
/// points wide (at most half the smaller side) lighter along edges facing up and left, darker
/// along those facing down and right, fading to nothing at the band's inner edge. `height`
/// scales the strength. One profile for every preset. Empty for a zero-size shape or bevel.
pub fn bevel_bands(bevel: Bevel, w: f32, h: f32) -> Vec<BevelBand> {
    let b = bevel.sanitized();
    let side = clamp(w, 0.0, 1e6, 0.0).min(clamp(h, 0.0, 1e6, 0.0));
    let width = b.width.min(side / 2.0);
    let strength = (b.height / 6.0).min(1.5);
    if width < 0.1 || strength <= 0.0 {
        return Vec::new();
    }
    let n = (width.ceil() as usize).clamp(2, 12);
    let step = width / n as f32;
    let mut out = Vec::with_capacity(2 * n);
    for k in 0..n {
        let fade = 1.0 - k as f32 / n as f32;
        let inset = step * k as f32;
        out.push(BevelBand { inset, dx: step, dy: step, light: true, alpha: (0.4 * strength * fade).min(1.0) });
        out.push(BevelBand { inset, dx: -step, dy: -step, light: false, alpha: (0.3 * strength * fade).min(1.0) });
    }
    out
}

/// Bands approximating a blurred edge: `(grow, alpha)` pairs. Each is a copy of the silhouette
/// grown outward by `grow` points (negative shrinks it), filled with opacity `alpha`; overlaid in
/// any order, in one colour, they ramp linearly from `opacity` at `from` to nothing at `to`.
pub fn bands(from: f32, to: f32, opacity: f32) -> Vec<(f32, f32)> {
    bands_every(from, to, opacity, 1.5)
}

/// [`bands`] with a band about every `step` points (still 3 to 12 of them): a finer step makes a
/// smoother ramp.
pub fn bands_every(from: f32, to: f32, opacity: f32, step: f32) -> Vec<(f32, f32)> {
    let step = clamp(step, 0.1, 100.0, 1.5);
    let (from, to) = (clamp(from, -1000.0, 1000.0, 0.0), clamp(to, -1000.0, 1000.0, 0.0));
    let opacity = clamp(opacity, 0.0, 1.0, 0.0);
    if opacity <= 0.0 {
        return Vec::new();
    }
    let span = (to - from).max(0.0);
    if span < 0.25 {
        return vec![((from + to) / 2.0, opacity)];
    }
    let n = ((span / step).ceil() as usize).clamp(3, 12);
    let nf = n as f32;
    (1..=n)
        .map(|m| {
            // The m-th band from the outside: after it, coverage is opacity·m/n.
            let grow = to - span * (m as f32 - 0.5) / nf;
            let before = 1.0 - opacity * (m as f32 - 1.0) / nf;
            let after = 1.0 - opacity * m as f32 / nf;
            let alpha = if before > 0.0 { 1.0 - after / before } else { 1.0 };
            (grow, alpha.clamp(0.0, 1.0))
        })
        .collect()
}

/// Bands approximating an inner shadow's blur: `(grow, alpha)` pairs, each the region OUTSIDE
/// the silhouette grown by `grow` points (and moved by the shadow's offset), clipped to the shape
/// and filled with opacity `alpha`. They mirror [`bands`] for the outer shadow, so the shade ramps
/// from nothing `blur / 2` inside the moved outline to the full opacity `blur / 2` outside it.
pub fn inner_shadow_bands(s: &InnerShadow) -> Vec<(f32, f32)> {
    let s = s.sanitized();
    bands(-s.blur / 2.0, s.blur / 2.0, s.opacity()).into_iter().map(|(g, a)| (-g, a)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotation_gallery_groups_distinct_presets() {
        let count = |g: &str| ROTATION_PRESETS.iter().filter(|p| p.0 == g).count();
        assert_eq!((count("Parallel"), count("Perspective"), count("Oblique")), (10, 11, 4));
        for (i, a) in ROTATION_PRESETS.iter().enumerate() {
            assert!(ROTATION_PRESETS[..i].iter().all(|b| b.1 != a.1), "{:?} twice", a.1);
            assert_ne!(a.1, CameraPreset::OrthographicFront, "No Rotation is not a gallery item");
        }
    }

    #[test]
    fn bands_ramp_to_the_requested_opacity() {
        for (from, to, o) in [(-2.0, 2.0, 0.4), (-5.0, 0.0, 1.0), (0.0, 8.0, 0.6)] {
            let b = bands(from, to, o);
            assert!(b.iter().all(|(g, a)| *g > from && *g < to && (0.0..=1.0).contains(a)));
            let covered = 1.0 - b.iter().map(|(_, a)| 1.0 - a).product::<f32>();
            assert!((covered - o).abs() < 1e-4, "{covered} vs {o}");
        }
        assert_eq!(bands(0.0, 0.0, 0.5), vec![(0.0, 0.5)]);
        assert!(bands(f32::NAN, f32::INFINITY, f32::NAN).is_empty());
    }

    #[test]
    fn bevel_bands_stay_inside_and_fade_inward() {
        let b = bevel_bands(Bevel::default(), 100.0, 50.0);
        assert!(!b.is_empty());
        assert!(b.iter().all(|x| x.inset >= 0.0 && x.inset < 6.0 && (0.0..=1.0).contains(&x.alpha)));
        let light: Vec<_> = b.iter().filter(|x| x.light).collect();
        assert!(light.windows(2).all(|p| p[1].inset > p[0].inset && p[1].alpha < p[0].alpha), "fades inward");
        assert!(light.iter().all(|x| x.dx > 0.0 && x.dy > 0.0), "light on the top and left edges");
        // Capped at half the smaller side; nothing for no room or no bevel.
        assert!(bevel_bands(Bevel { width: 500.0, ..Bevel::default() }, 10.0, 8.0).iter().all(|x| x.inset < 4.0));
        assert!(bevel_bands(Bevel::default(), 0.0, 0.0).is_empty());
        assert!(bevel_bands(Bevel { width: 0.0, ..Bevel::default() }, 50.0, 50.0).is_empty());
        assert!(bevel_bands(Bevel::default(), f32::NAN, 50.0).is_empty());
    }

    #[test]
    fn hostile_numbers_are_clamped() {
        let s = Shadow {
            color: Rgb::BLACK,
            transparency: f32::NAN,
            blur: 1e9,
            distance: -4.0,
            angle: -90.0,
            rot_with_shape: false,
            ..Default::default()
        }
        .sanitized();
        assert_eq!((s.transparency, s.blur, s.distance, s.angle), (60.0, MAX_BLUR, 0.0, 270.0));
        let e = ShapeEffects {
            shadow: None,
            glow: Some(Glow { size: 1e9, ..Glow::default() }),
            soft_edge: Some(-1.0),
            inner_shadow: None,
            reflection: None,
            bevel: None,
            three_d: None,
        }
        .sanitized();
        assert_eq!(e.glow.map(|g| g.size), Some(MAX_GLOW));
        assert_eq!(e.soft_edge, None);
        let e = ShapeEffects { glow: Some(Glow { size: f32::INFINITY, ..Glow::default() }), ..Default::default() }.sanitized();
        assert!(e.is_empty(), "a non-finite size is no glow");
        let (dx, dy) = Shadow::preset("offsetBottomRight").unwrap().offset();
        assert!(dx > 2.0 && dy > 2.0);
    }
}
