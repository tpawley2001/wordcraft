//! WordArt text effects as `w14:` run properties ([MS-DOCX] §2.6.1), in the schema's order:
//! glow, shadow, reflection, text outline, text fill, 3-D scene, 3-D properties. Lengths are EMUs, angles 60000ths of a
//! degree, percentages 1000ths of a percent.

use wordcraft_doc::effects::{Bevel, ShadowAlign, Shape3d};
use wordcraft_doc::props::Rgb;
use wordcraft_doc::wordart::{GradPath, TextEffects, TextFill};

use crate::units::{emu, n};
use crate::xml::W;

fn pct(v: f32) -> String {
    n((wordcraft_geom::finite(v).clamp(0.0, 100.0) * 1000.0).round() as i64)
}

fn ang(deg: f32) -> String {
    n((wordcraft_geom::finite(deg).rem_euclid(360.0) * 60_000.0).round().clamp(0.0, 21_599_999.0) as i64)
}

fn len(pt: f32) -> String {
    emu(wordcraft_geom::finite(pt).clamp(0.0, 2000.0))
}

/// `w14:srgbClr` with its transparency (`w14:alpha` is the transparency, not the opacity).
fn color(w: &mut W, c: Rgb, transparency: f32) {
    if transparency > 0.0 {
        w.open("w14:srgbClr", &[("w14:val", &c.hex())]);
        w.empty("w14:alpha", &[("w14:val", &pct(transparency))]);
        w.close("w14:srgbClr");
    } else {
        w.empty("w14:srgbClr", &[("w14:val", &c.hex())]);
    }
}

fn fill(w: &mut W, f: &TextFill) {
    match f {
        TextFill::None => w.empty("w14:noFill", &[]),
        TextFill::Solid { color: c, transparency } => {
            w.open("w14:solidFill", &[]);
            color(w, *c, *transparency);
            w.close("w14:solidFill");
        }
        TextFill::Gradient { stops, angle, path } => {
            w.open("w14:gradFill", &[]);
            w.open("w14:gsLst", &[]);
            for s in stops {
                w.open("w14:gs", &[("w14:pos", &pct(s.pos))]);
                color(w, s.color, s.transparency);
                w.close("w14:gs");
            }
            w.close("w14:gsLst");
            match path {
                None => w.empty("w14:lin", &[("w14:ang", &ang(*angle)), ("w14:scaled", "0")]),
                Some(GradPath::Circle) => {
                    // [MS-DOCX] w14:path (CT_PathShadeProperties): a circle out from the centre.
                    w.open("w14:path", &[("w14:path", "circle")]);
                    w.empty("w14:fillToRect", &[("w14:l", "50000"), ("w14:t", "50000"), ("w14:r", "50000"), ("w14:b", "50000")]);
                    w.close("w14:path");
                }
            }
            w.close("w14:gradFill");
        }
    }
}

/// The effects of `fx` (sanitized first).
pub fn rpr_effects(w: &mut W, fx: &TextEffects) {
    let fx = fx.sanitized();
    if let Some(g) = fx.glow {
        w.open("w14:glow", &[("w14:rad", &len(g.size))]);
        color(w, g.color, g.transparency);
        w.close("w14:glow");
    }
    if let Some(s) = fx.shadow {
        // Scale (1000ths of a percent), skew (60000ths of a degree) and the anchor, which is
        // derived from the offset unless the shadow names one.
        let (dx, dy) = s.offset();
        let algn = s.align.unwrap_or(ShadowAlign::derived(dx, dy)).to_ooxml();
        let scale = |v: f32| n((wordcraft_geom::finite(v) * 1000.0).round() as i64);
        let skew = |v: f32| n((wordcraft_geom::finite(v) * 60_000.0).round() as i64);
        let (sx, sy, kx, ky) = (scale(s.scale_x), scale(s.scale_y), skew(s.skew_x), skew(s.skew_y));
        w.open(
            "w14:shadow",
            &[
                ("w14:blurRad", &len(s.blur)),
                ("w14:dist", &len(s.distance)),
                ("w14:dir", &ang(s.angle)),
                ("w14:sx", &sx),
                ("w14:sy", &sy),
                ("w14:kx", &kx),
                ("w14:ky", &ky),
                ("w14:algn", algn),
            ],
        );
        color(w, s.color, s.transparency);
        w.close("w14:shadow");
    }
    if let Some(r) = fx.reflection {
        w.empty(
            "w14:reflection",
            &[
                ("w14:blurRad", &len(r.blur)),
                ("w14:stA", &pct(100.0 - r.transparency)),
                ("w14:stPos", "0"),
                ("w14:endA", "0"),
                ("w14:endPos", &pct(r.size)),
                ("w14:dist", &len(r.distance)),
                ("w14:dir", "5400000"),
                ("w14:fadeDir", "5400000"),
                ("w14:sx", "100000"),
                ("w14:sy", "-100000"),
                ("w14:kx", "0"),
                ("w14:ky", "0"),
                ("w14:algn", "bl"),
            ],
        );
    }
    if let Some(o) = fx.outline {
        w.open("w14:textOutline", &[("w14:w", &len(o.width)), ("w14:cap", "flat"), ("w14:cmpd", "sng"), ("w14:algn", "ctr")]);
        match o.color {
            Some(c) => {
                w.open("w14:solidFill", &[]);
                color(w, c, o.transparency);
                w.close("w14:solidFill");
            }
            None => w.empty("w14:noFill", &[]),
        }
        w.empty("w14:prstDash", &[("w14:val", "solid")]);
        w.empty("w14:round", &[]);
        w.close("w14:textOutline");
    }
    if let Some(f) = &fx.fill {
        w.open("w14:textFill", &[]);
        fill(w, f);
        w.close("w14:textFill");
    }
    if fx.bevel.is_some() || fx.three_d.is_some() {
        three_d(w, fx.bevel, fx.three_d.unwrap_or_default());
    }
}

fn bevel(w: &mut W, name: &str, b: Bevel) {
    w.empty(name, &[("w14:w", &len(b.width)), ("w14:h", &len(b.height)), ("w14:prst", b.preset.id())]);
}

/// `w14:scene3d` then `w14:props3d` ([MS-DOCX] §2.6.1.22, §2.6.1.20). Word writes the camera as
/// orthographicFront; attributes and children at the schema default are left out.
fn three_d(w: &mut W, top: Option<Bevel>, s: Shape3d) {
    w.open("w14:scene3d", &[]);
    w.empty("w14:camera", &[("w14:prst", "orthographicFront")]);
    let rig = [("w14:rig", s.light.rig.id()), ("w14:dir", s.light.dir.id())];
    match s.light.rot {
        Some(r) => {
            w.open("w14:lightRig", &rig);
            w.empty("w14:rot", &[("w14:lat", &n(r.lat.into())), ("w14:lon", &n(r.lon.into())), ("w14:rev", &n(r.rev.into()))]);
            w.close("w14:lightRig");
        }
        None => w.empty("w14:lightRig", &rig),
    }
    w.close("w14:scene3d");
    let (depth, contour) = (len(s.depth), len(s.contour));
    let mut attrs: Vec<(&str, &str)> = Vec::new();
    if depth != "0" {
        attrs.push(("w14:extrusionH", &depth));
    }
    if contour != "0" {
        attrs.push(("w14:contourW", &contour));
    }
    attrs.push(("w14:prstMaterial", s.material.id()));
    if top.is_none() && s.bottom_bevel.is_none() && s.depth_color.is_none() && s.contour_color.is_none() {
        w.empty("w14:props3d", &attrs);
        return;
    }
    w.open("w14:props3d", &attrs);
    if let Some(b) = top {
        bevel(w, "w14:bevelT", b);
    }
    if let Some(b) = s.bottom_bevel {
        bevel(w, "w14:bevelB", b);
    }
    for (name, c) in [("w14:extrusionClr", s.depth_color), ("w14:contourClr", s.contour_color)] {
        if let Some(c) = c {
            w.open(name, &[]);
            color(w, c, 0.0);
            w.close(name);
        }
    }
    w.close("w14:props3d");
}
