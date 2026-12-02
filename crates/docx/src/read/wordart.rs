//! WordArt text effects in `w:rPr` ([MS-DOCX] §2.6.1: `w14:textFill`, `w14:textOutline`,
//! `w14:shadow`, `w14:glow`, `w14:reflection`). Lengths are EMUs, angles 60000ths of a degree,
//! percentages 1000ths of a percent.

use wordcraft_doc::effects::{Bevel, BevelPreset, Glow, LightDirection, LightRigType, Material, Rotation3d, Shadow, ShadowAlign, Shape3d};
use wordcraft_doc::props::Rgb;
use wordcraft_doc::wordart::{GradPath, GradStop, MAX_STOPS, Reflection, TextEffects, TextFill, TextOutline};

use crate::units::{int, measure};
use crate::xml::El;

/// Read one `w14:` run property into `fx`; false when `e` isn't one.
pub(crate) fn read(e: &El, theme: &[Rgb], fx: &mut TextEffects) -> bool {
    match e.name.as_str() {
        "w14:textFill" => fx.fill = fill(e, theme),
        "w14:textOutline" => {
            let (color, transparency) = match e.els().find(|c| matches!(c.name.as_str(), "w14:solidFill" | "w14:gradFill" | "w14:noFill")) {
                Some(f) if f.name == "w14:noFill" => (None, 0.0),
                Some(f) => match fill(f, theme) {
                    Some(TextFill::Solid { color, transparency }) => (Some(color), transparency),
                    Some(t) => (t.main_color(), 0.0),
                    None => (None, 0.0),
                },
                None => (Some(Rgb::BLACK), 0.0),
            };
            fx.outline = Some(TextOutline { color, width: emu(e, "w14:w"), transparency });
        }
        "w14:shadow" => {
            let (color, transparency) = color(e, theme).unwrap_or((Rgb::BLACK, 60.0));
            // `sx`, `sy`: 1000ths of a percent (absent = unscaled); `kx`, `ky`: 60000ths of a
            // degree; `algn` absent or `none` = derived from the offset.
            let num = |n: &str, scale: f32, dflt: f32| e.attr(n).and_then(int).map_or(dflt, |v| v as f32 / scale);
            let s = Shadow {
                color,
                transparency,
                blur: emu(e, "w14:blurRad"),
                distance: emu(e, "w14:dist"),
                angle: angle(e, "w14:dir"),
                rot_with_shape: false,
                scale_x: num("w14:sx", 1000.0, 100.0),
                scale_y: num("w14:sy", 1000.0, 100.0),
                skew_x: num("w14:kx", 60_000.0, 0.0),
                skew_y: num("w14:ky", 60_000.0, 0.0),
                align: None,
            }
            .sanitized();
            // Keep the anchor only when it isn't the one the writer derives, so a shadow made here
            // reopens equal.
            let (dx, dy) = s.offset();
            let align = e.attr("w14:algn").and_then(ShadowAlign::from_ooxml).filter(|a| *a != ShadowAlign::derived(dx, dy));
            fx.shadow = Some(Shadow { align, ..s });
        }
        "w14:glow" => {
            let (color, transparency) = color(e, theme).unwrap_or((Glow::default().color, 60.0));
            fx.glow = Some(Glow { color, size: emu(e, "w14:rad"), transparency }.sanitized()).filter(|g| g.size > 0.0);
        }
        "w14:reflection" => {
            // Start opacity and the end position of the fade (both 1000ths of a percent).
            let pct = |n: &str, d: f32| e.attr(n).and_then(int).map_or(d, |v| v.clamp(0, 100_000) as f32 / 1000.0);
            fx.reflection = Some(Reflection {
                transparency: 100.0 - pct("w14:stA", 50.0),
                size: pct("w14:endPos", 50.0),
                distance: emu(e, "w14:dist"),
                blur: emu(e, "w14:blurRad"),
            });
        }
        // [MS-DOCX] §2.6.1.22: the camera is ignored (Word reads it as orthographicFront).
        "w14:scene3d" => {
            let three_d = fx.three_d.get_or_insert_with(Shape3d::default);
            if let Some(l) = e.child("w14:lightRig") {
                three_d.light.rig = l.attr("w14:rig").and_then(LightRigType::from_id).unwrap_or_default();
                three_d.light.dir = l.attr("w14:dir").and_then(LightDirection::from_id).unwrap_or_default();
                three_d.light.rot = l.child("w14:rot").map(|r| {
                    let a = |n: &str| r.attr(n).and_then(int).map_or(0, |v| v.rem_euclid(21_600_000) as u32);
                    Rotation3d { lat: a("w14:lat"), lon: a("w14:lon"), rev: a("w14:rev") }
                });
            }
            *three_d = three_d.sanitized();
        }
        // [MS-DOCX] §2.6.1.20 (CT_Props3D).
        "w14:props3d" => {
            let three_d = fx.three_d.get_or_insert_with(Shape3d::default);
            three_d.depth = length(e, "w14:extrusionH");
            three_d.contour = length(e, "w14:contourW");
            three_d.material = e.attr("w14:prstMaterial").and_then(Material::from_id).unwrap_or_default();
            three_d.bottom_bevel = e.child("w14:bevelB").map(bevel);
            three_d.depth_color = e.child("w14:extrusionClr").and_then(|c| color(c, theme)).map(|c| c.0);
            three_d.contour_color = e.child("w14:contourClr").and_then(|c| color(c, theme)).map(|c| c.0);
            *three_d = three_d.sanitized();
            fx.bevel = e.child("w14:bevelT").map(bevel);
        }
        _ => return false,
    }
    true
}

/// A length in EMUs as points, unclamped beyond the reader's limit (callers sanitize).
fn length(e: &El, n: &str) -> f32 {
    e.attr(n).and_then(|v| measure(v, 12_700.0)).filter(|v| v.is_finite()).unwrap_or(0.0)
}

/// `w14:bevelT` / `w14:bevelB` (CT_Bevel): width and height default 0, preset circle.
fn bevel(e: &El) -> Bevel {
    let preset = e.attr("w14:prst").and_then(BevelPreset::from_id).unwrap_or_default();
    Bevel { preset, width: length(e, "w14:w"), height: length(e, "w14:h") }.sanitized()
}

fn emu(e: &El, n: &str) -> f32 {
    e.attr(n).and_then(|v| measure(v, 12_700.0)).filter(|v| v.is_finite()).unwrap_or(0.0).clamp(0.0, 2000.0)
}

fn angle(e: &El, n: &str) -> f32 {
    e.attr(n).and_then(int).map_or(0.0, |v| v.rem_euclid(21_600_000) as f32 / 60_000.0)
}

/// A fill element (`w14:noFill`, `w14:solidFill`, `w14:gradFill`), or the one inside `e`.
fn fill(e: &El, theme: &[Rgb]) -> Option<TextFill> {
    let f = if matches!(e.name.as_str(), "w14:noFill" | "w14:solidFill" | "w14:gradFill") {
        e
    } else {
        e.els().find(|c| matches!(c.name.as_str(), "w14:noFill" | "w14:solidFill" | "w14:gradFill"))?
    };
    match f.name.as_str() {
        "w14:noFill" => Some(TextFill::None),
        "w14:solidFill" => color(f, theme).map(|(color, transparency)| TextFill::Solid { color, transparency }),
        _ => {
            let stops: Vec<GradStop> = f
                .child("w14:gsLst")
                .into_iter()
                .flat_map(|l| l.children("w14:gs"))
                .take(MAX_STOPS)
                .filter_map(|gs| {
                    let (color, transparency) = color(gs, theme)?;
                    let pos = gs.attr("w14:pos").and_then(int).map_or(0.0, |v| v.clamp(0, 100_000) as f32 / 1000.0);
                    Some(GradStop { pos, color, transparency })
                })
                .collect();
            // Circle, rect and shape paths all shade out from the centre; we draw a circle.
            let path = f.child("w14:path").map(|_| GradPath::Circle);
            let angle = f.child("w14:lin").map_or(if path.is_some() { 0.0 } else { 90.0 }, |l| angle(l, "w14:ang"));
            TextFill::Gradient { stops, angle, path }.sanitized()
        }
    }
}

/// The colour element inside `e` (`w14:srgbClr`, `w14:schemeClr`) with its modifiers, and its
/// transparency (percent, from `w14:alpha`).
fn color(e: &El, theme: &[Rgb]) -> Option<(Rgb, f32)> {
    let c = e.els().find(|c| matches!(c.name.as_str(), "w14:srgbClr" | "w14:schemeClr"))?;
    let val = c.attr("w14:val")?;
    let mut rgb = if c.name == "w14:srgbClr" { Rgb::parse(val)? } else { super::drawing_color::scheme(val, theme)? };
    let mut transparency = 0.0;
    for m in c.els() {
        let v = m.attr("w14:val").and_then(int).map_or(0.0, |v| (v as f64 / 100_000.0).clamp(-10.0, 10.0));
        match m.name.as_str() {
            // Unlike DrawingML's `a:alpha`, `w14:alpha` is the transparency.
            "w14:alpha" => transparency = (v.clamp(0.0, 1.0) * 100.0) as f32,
            // The other `EG_ColorTransform` children, in document order ([MS-DOCX] 2.6.3).
            n => {
                if let Some(t) = n.strip_prefix("w14:") {
                    rgb = rgb.modified(t, v);
                }
            }
        }
    }
    Some((rgb, transparency))
}
