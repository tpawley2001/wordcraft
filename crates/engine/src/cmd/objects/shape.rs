use super::select::{all_objects, edit_each, edit_obj, picked_objects, selected, selected_all, with_obj};
use super::{CmdError, CmdResult, InlineObject, Pos, Rgb, Session, StoryRef, TextBody, Value, json, p};

/// Shape styles (the shape's right-click Style button, `shape.style`): our own presets, built from
/// the document's theme colours so they follow Design › Colors. Id and English name; one row of
/// the gallery each.
pub const SHAPE_STYLES: [(&str, &str); 6] = [
    ("outline", "Outline Only"),
    ("fill", "Solid Fill"),
    ("fillLight", "Solid Fill, Light Outline"),
    ("subtle", "Light Fill"),
    ("moderate", "Fill, No Outline"),
    ("intense", "Dark Fill with Shadow"),
];

/// The theme colours the gallery's columns are built from: id and `Settings::theme_colors` index
/// (dk1 lt1 dk2 lt2 accent1..6).
pub const SHAPE_STYLE_COLORS: [(&str, usize); 7] =
    [("dark1", 0), ("accent1", 4), ("accent2", 5), ("accent3", 6), ("accent4", 7), ("accent5", 8), ("accent6", 9)];

/// What a shape style sets: fill, outline colour and weight, and whether it casts a shadow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShapeStyle {
    pub fill: Option<Rgb>,
    pub stroke: Option<Rgb>,
    pub width: f32,
    pub shadow: bool,
}

/// Shape style `style` in theme colour `color` (ids from [`SHAPE_STYLES`] and
/// [`SHAPE_STYLE_COLORS`]); `None` for an unknown id. A theme short of colours falls back to
/// black, white and a mid blue.
pub fn shape_style(style: &str, color: &str, theme: &[Rgb]) -> Option<ShapeStyle> {
    let &(_, slot) = SHAPE_STYLE_COLORS.iter().find(|(id, _)| *id == color)?;
    let fallback = if slot == 0 { Rgb::BLACK } else { Rgb(0x3A, 0x6E, 0xB5) };
    let base = theme.get(slot).copied().unwrap_or(fallback);
    let light = theme.get(1).copied().unwrap_or(Rgb(0xFF, 0xFF, 0xFF));
    // Towards white for k > 0, towards black for k < 0 (as the colour grid's tints and shades).
    let tint = |c: Rgb, k: f32| {
        let f = |v: u8| if k >= 0.0 { v as f32 + (255.0 - v as f32) * k } else { v as f32 * (1.0 + k) };
        Rgb(f(c.0).round().clamp(0.0, 255.0) as u8, f(c.1).round().clamp(0.0, 255.0) as u8, f(c.2).round().clamp(0.0, 255.0) as u8)
    };
    let st = |fill: Option<Rgb>, stroke: Option<Rgb>, width: f32, shadow: bool| ShapeStyle { fill, stroke, width, shadow };
    Some(match style {
        "outline" => st(Some(light), Some(base), 1.0, false),
        "fill" => st(Some(base), Some(tint(base, -0.5)), 1.0, false),
        "fillLight" => st(Some(base), Some(light), 1.0, false),
        "subtle" => st(Some(tint(base, 0.8)), Some(base), 1.0, false),
        "moderate" => st(Some(base), None, 0.0, false),
        "intense" => st(Some(tint(base, -0.25)), None, 0.0, true),
        _ => return None,
    })
}

/// Comma-separated list of valid shape style ids for error messages.
pub(super) fn style_ids() -> String {
    SHAPE_STYLES.iter().map(|(id, _)| *id).collect::<Vec<_>>().join(", ")
}

/// Comma-separated list of valid shape style theme colour ids for error messages.
pub(super) fn color_ids() -> String {
    SHAPE_STYLE_COLORS.iter().map(|(id, _)| *id).collect::<Vec<_>>().join(", ")
}

pub(super) const NO_TEXT_BOX: &str = "select a text box first";

pub(super) fn has_text_box(s: &Session) -> Option<&'static str> {
    if text_box_target(s).is_some() { None } else { Some(NO_TEXT_BOX) }
}

fn is_text_box(s: &Session, id: u32) -> bool {
    s.doc.parts.get(&id).is_some_and(|p| p.kind == wordcraft_doc::PartKind::TextBox)
}

/// The text box the Shape Format › Text commands work on: the selected one, or the one whose
/// text the caret is in. Its U+FFFC's position and its story.
pub fn text_box_target(s: &Session) -> Option<(Pos, u32)> {
    if let Some((pos, InlineObject::Shape { story: Some(id), .. })) = selected(s)
        && is_text_box(s, id)
    {
        return Some((pos, id));
    }
    let StoryRef::Part(id) = s.sel.focus.story else { return None };
    if !is_text_box(s, id) {
        return None;
    }
    let after = s.doc.text_box_anchor(id)?;
    let off = after.off.checked_sub(wordcraft_doc::para::OBJ.len_utf8())?;
    Some((Pos { off, ..after }, id))
}

/// Change the target text box's text direction, alignment or link.
pub(crate) fn set_text_body(s: &mut Session, f: impl Fn(&mut TextBody)) -> CmdResult {
    let (pos, id) = text_box_target(s).ok_or_else(|| CmdError::Disabled(NO_TEXT_BOX.into()))?;
    let part = s.doc.parts.get_mut(&id).ok_or_else(|| CmdError::Failed("text box vanished".into()))?;
    f(&mut part.body);
    let body = part.body;
    // Its paragraph is laid out again.
    edit_obj(s, &pos, |_| {})?;
    Ok(json!({"textBox": id, "body": body}))
}

/// `shape.addText` (the shape's right-click Add Text / Edit Text): gives the selected shape a text
/// box story when it has none, then puts the caret at the end of its text (the first box of a
/// linked chain, whose story the box shows).
pub(super) fn add_text(s: &mut Session, _: &Value) -> CmdResult {
    let (pos, o) = selected(s).ok_or_else(|| CmdError::Disabled("select a shape first".into()))?;
    let id = match o {
        InlineObject::Shape { story: Some(id), .. } if is_text_box(s, id) => id,
        InlineObject::Shape { .. } => {
            let empty = wordcraft_doc::Paragraph::with_text("", wordcraft_doc::props::CharProps::default());
            let id = s.doc.try_add_part(wordcraft_doc::PartKind::TextBox, vec![std::sync::Arc::new(wordcraft_doc::Block::Para(empty))])?;
            edit_obj(s, &pos, |o| {
                if let InlineObject::Shape { story, .. } = o {
                    *story = Some(id);
                }
            })?;
            id
        }
        _ => return Err(CmdError::Disabled("select a shape first".into())),
    };
    let first = s.doc.text_box_chain(id).and_then(|c| c.first().copied()).unwrap_or(id);
    s.sel = crate::Selection::caret(s.doc.end_of(StoryRef::Part(first)));
    Ok(json!({"textBox": id}))
}

pub(super) fn can_link(s: &Session) -> Option<&'static str> {
    match text_box_target(s) {
        None => Some(NO_TEXT_BOX),
        Some((_, id)) if s.doc.parts.get(&id).is_some_and(|p| p.body.next.is_some()) => Some("this text box is already linked: break the link first"),
        Some(_) => None,
    }
}

/// `shape.link`: the selected text box's text continues in the target box, which must be an
/// empty text box no other box links to, and not one of those the text already runs through.
pub(super) fn link_text_box(s: &mut Session, v: &Value) -> CmdResult {
    let (pos, from) = text_box_target(s).ok_or_else(|| CmdError::Disabled(NO_TEXT_BOX.into()))?;
    let target = v.get("target").ok_or_else(|| CmdError::Params("`target`: the text box to link to".into()))?;
    let at = match target.as_u64() {
        Some(n) => all_objects(s).into_iter().nth(usize::try_from(n).unwrap_or(usize::MAX)).map(|(p, _)| p),
        None => crate::cmd::parse_pos(target),
    }
    .ok_or_else(|| CmdError::Params("no object there".into()))?;
    let to = match s.doc.para_at(&at).and_then(|q| q.object_at(at.off)) {
        Some(InlineObject::Shape { story: Some(id), .. }) if is_text_box(s, *id) => *id,
        _ => return Err(CmdError::Params("the target isn't a text box".into())),
    };
    if s.doc.parts.get(&from).is_some_and(|p| p.body.next.is_some()) {
        return Err(CmdError::Failed("this text box is already linked: break the link first".into()));
    }
    if to == from || s.doc.text_box_chain(from).is_some_and(|c| c.contains(&to)) {
        return Err(CmdError::Failed("a text box can't link to itself or to a box its text already runs through".into()));
    }
    if s.doc.text_box_chains().iter().any(|c| c.iter().skip(1).any(|id| *id == to)) {
        return Err(CmdError::Failed("another text box already links to that one".into()));
    }
    if !s.doc.plain_text(StoryRef::Part(to)).trim().is_empty() {
        return Err(CmdError::Failed("the text box to link to must be empty".into()));
    }
    if let Some(p) = s.doc.parts.get_mut(&from) {
        p.body.next = Some(to);
    }
    edit_obj(s, &pos, |_| {})?;
    edit_obj(s, &at, |_| {})?;
    Ok(json!({"textBox": from, "next": to}))
}

/// Most shapes one `shape.effects` changes.
const MAX_EFFECT_SHAPES: usize = 10_000;

/// `shape.effects`: set or clear the shadow, inner shadow, reflection, glow, soft edges and bevel of
/// the selected shapes. As in Word's menu, a shape gets an outer or an inner shadow: setting one (or
/// clearing the outer shadow, No Shadow) removes the other unless the same call sets it too.
pub(super) fn shape_effects(s: &mut Session, v: &Value) -> CmdResult {
    use wordcraft_doc::effects::{Bevel, BevelPreset, Glow, InnerShadow, Shadow, ShapeEffects};
    use wordcraft_doc::wordart::Reflection;
    let color = |o: &Value| p::str(o, "color").and_then(Rgb::parse);
    // Each change is `None` (leave as it is) or `Some(new value)`.
    let shadow: Option<Option<Shadow>> = match v.get("shadow") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(Value::Bool(b)) => Some(b.then(Shadow::default)),
        Some(Value::String(id)) if id == "none" => Some(None),
        Some(Value::String(id)) => Some(Some(Shadow::preset(id).ok_or_else(|| CmdError::Params(format!("unknown shadow preset `{id}`")))?)),
        Some(o @ Value::Object(_)) => {
            let mut sh = match p::str(o, "preset") {
                Some(id) => Shadow::preset(id).ok_or_else(|| CmdError::Params(format!("unknown shadow preset `{id}`")))?,
                None => Shadow::default(),
            };
            sh.color = color(o).unwrap_or(sh.color);
            sh.transparency = p::f32(o, "transparency").unwrap_or(sh.transparency);
            sh.blur = p::f32(o, "blur").unwrap_or(sh.blur);
            sh.distance = p::f32(o, "distance").unwrap_or(sh.distance);
            sh.angle = p::f32(o, "angle").unwrap_or(sh.angle);
            sh.rot_with_shape = p::bool(o, "rotWithShape").unwrap_or(sh.rot_with_shape);
            sh.scale_x = p::f32(o, "scaleX").unwrap_or(sh.scale_x);
            sh.scale_y = p::f32(o, "scaleY").unwrap_or(sh.scale_y);
            sh.skew_x = p::f32(o, "skewX").unwrap_or(sh.skew_x);
            sh.skew_y = p::f32(o, "skewY").unwrap_or(sh.skew_y);
            if let Some(a) = p::str(o, "align") {
                sh.align = Some(
                    wordcraft_doc::effects::ShadowAlign::from_ooxml(a)
                        .ok_or_else(|| CmdError::Params(format!("`align`: one of tl t tr l ctr r bl b br, not `{a}`")))?,
                );
            }
            Some(Some(sh.sanitized()))
        }
        Some(_) => return Err(CmdError::Params("`shadow`: a preset name, an object or null".into())),
    };
    let inner_preset = |id: &str| InnerShadow::preset(id).ok_or_else(|| CmdError::Params(format!("unknown inner shadow preset `{id}`")));
    let mut inner: Option<Option<InnerShadow>> = match v.get("innerShadow") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(Value::String(id)) if id == "none" => Some(None),
        Some(Value::String(id)) => Some(Some(inner_preset(id)?)),
        Some(o @ Value::Object(_)) => {
            let mut sh = match p::str(o, "preset") {
                Some(id) => inner_preset(id)?,
                None => InnerShadow::default(),
            };
            sh.color = color(o).unwrap_or(sh.color);
            sh.transparency = p::f32(o, "transparency").unwrap_or(sh.transparency);
            sh.blur = p::f32(o, "blur").unwrap_or(sh.blur);
            sh.distance = p::f32(o, "distance").unwrap_or(sh.distance);
            sh.angle = p::f32(o, "angle").unwrap_or(sh.angle);
            Some(Some(sh.sanitized()))
        }
        Some(_) => return Err(CmdError::Params("`innerShadow`: a preset name, an object or null".into())),
    };
    let mut shadow = shadow;
    // One kind of shadow at a time, as Word's Shadow menu applies them.
    if inner.is_none() && shadow.is_some() {
        inner = Some(None);
    }
    if shadow.is_none() && matches!(inner, Some(Some(_))) {
        shadow = Some(None);
    }
    let glow: Option<Option<Glow>> = match v.get("glow") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(Value::String(id)) if id == "none" => Some(None),
        Some(n @ Value::Number(_)) => Some(Some(Glow { size: n.as_f64().unwrap_or(0.0) as f32, ..Glow::default() }.sanitized())),
        Some(o @ Value::Object(_)) => {
            let d = Glow::default();
            Some(Some(
                Glow {
                    color: color(o).unwrap_or(d.color),
                    size: p::f32(o, "size").unwrap_or(d.size),
                    transparency: p::f32(o, "transparency").unwrap_or(d.transparency),
                }
                .sanitized(),
            ))
        }
        Some(_) => return Err(CmdError::Params("`glow`: a size in points, an object or null".into())),
    };
    let reflection: Option<Option<Reflection>> = match v.get("reflection") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(Value::String(id)) if id == "none" => Some(None),
        Some(Value::String(id)) => Some(Some(Reflection::preset(id).ok_or_else(|| CmdError::Params(format!("unknown reflection preset `{id}`")))?)),
        Some(o @ Value::Object(_)) => {
            let d = Reflection::default();
            Some(Some(
                Reflection {
                    transparency: p::f32(o, "transparency").unwrap_or(d.transparency),
                    size: p::f32(o, "size").unwrap_or(d.size),
                    distance: p::f32(o, "distance").unwrap_or(d.distance),
                    blur: p::f32(o, "blur").unwrap_or(d.blur),
                }
                .sanitized(),
            ))
        }
        Some(_) => return Err(CmdError::Params("`reflection`: a preset name, an object or null".into())),
    };
    let soft: Option<Option<f32>> = match v.get("softEdge") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(n @ Value::Number(_)) => Some(n.as_f64().map(|x| x as f32)),
        Some(_) => return Err(CmdError::Params("`softEdge`: a radius in points or null".into())),
    };
    let unknown_bevel = |id: &str| CmdError::Params(format!("unknown bevel preset `{id}`"));
    let bevel: Option<Option<Bevel>> = match v.get("bevel") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(Value::String(id)) if id == "none" => Some(None),
        Some(Value::String(id)) => Some(Some(Bevel::preset(id).ok_or_else(|| unknown_bevel(id))?)),
        Some(o @ Value::Object(_)) => {
            let d = Bevel::default();
            let preset = match p::str(o, "preset") {
                Some(id) => BevelPreset::from_id(id).ok_or_else(|| unknown_bevel(id))?,
                None => d.preset,
            };
            Some(Some(Bevel { preset, width: p::f32(o, "width").unwrap_or(d.width), height: p::f32(o, "height").unwrap_or(d.height) }.sanitized()))
        }
        Some(_) => return Err(CmdError::Params("`bevel`: a preset name, an object or null".into())),
    };
    // 3-D Format and 3-D Rotation: checked here, merged into each shape's own settings below.
    let three_d = v.get("three_d");
    if let Some(t) = three_d {
        merge_three_d(&mut ShapeEffects::default(), t)?;
    }
    // The shapes in the selection and those added to it (Shift+click).
    // Canvas members picked together share their canvas's position: it is listed once.
    let mut targets: Vec<Pos> = Vec::new();
    for (pos, _) in selected_all(s, MAX_EFFECT_SHAPES).into_iter().filter(|(_, o)| matches!(o, InlineObject::Shape { .. })) {
        if !targets.contains(&pos) {
            targets.push(pos);
        }
    }
    for pos in picked_objects(s) {
        if !targets.contains(&pos) && matches!(s.doc.para_at(&pos).and_then(|q| q.object_at(pos.off)), Some(InlineObject::Shape { .. })) {
            targets.push(pos);
        }
    }
    if targets.is_empty() {
        return Err(CmdError::Disabled("no shape selected".into()));
    }
    let mut last = ShapeEffects::default();
    for pos in &targets {
        let o = edit_each(s, pos, |o| {
            if let InlineObject::Shape { effects, float, w, h, .. } = o {
                let mut e = *effects;
                if let Some(x) = shadow {
                    e.shadow = x;
                }
                if let Some(x) = inner {
                    e.inner_shadow = x;
                }
                if let Some(x) = glow {
                    e.glow = x;
                }
                if let Some(x) = soft {
                    e.soft_edge = x;
                }
                if let Some(x) = reflection {
                    e.reflection = x;
                }
                if let Some(x) = bevel {
                    e.bevel = x;
                }
                if let Some(t) = three_d {
                    // Checked above, so it applies.
                    merge_three_d(&mut e, t).ok();
                }
                *effects = e.sanitized();
                // Room around the shape for its shadow and glow, as Word's effect extent.
                float.effect = effects.extent_in(*w, *h);
            }
        })?;
        if let InlineObject::Shape { effects, .. } = o {
            last = effects;
        }
    }
    Ok(json!({"shapes": targets.len(), "effects": serde_json::to_value(last).unwrap_or(Value::Null)}))
}

/// An angle in degrees as 60000ths of a degree, wrapped below a full turn; `None` unless finite.
fn turn_units(deg: f32) -> Option<u32> {
    deg.is_finite().then(|| (f64::from(deg).rem_euclid(360.0) * 60_000.0).round() as u32 % wordcraft_doc::effects::FULL_TURN)
}

/// Format Shape › 3-D Format and 3-D Rotation (`shape.effects {"three_d": ..}`): merges the
/// object's keys into `e`'s 3-D settings (from the defaults when it has none) and its top bevel;
/// `null` is Word's Reset, clearing both. Sizes are clamped by `sanitized()`; angles wrap.
fn merge_three_d(e: &mut wordcraft_doc::effects::ShapeEffects, t: &Value) -> Result<(), CmdError> {
    merge_three_d_parts(&mut e.bevel, &mut e.three_d, t, true)
}

/// The 3-D Rotation keys of `three_d`, which only a shape has: text keeps the front camera.
const ROTATION_KEYS: [&str; 8] = ["preset", "x", "y", "z_rot", "perspective", "distance", "z", "keep_flat"];

/// [`merge_three_d`] on a top bevel and 3-D settings pair, as a shape and text effects
/// (`format.textEffects {"three_d": ..}`) both keep them. Without `rotation`, the 3-D Rotation
/// keys are refused, as Word has no 3-D Rotation for text. On an error nothing is changed.
pub(crate) fn merge_three_d_parts(
    bevel: &mut Option<wordcraft_doc::effects::Bevel>,
    three_d: &mut Option<wordcraft_doc::effects::Shape3d>,
    t: &Value,
    rotation: bool,
) -> Result<(), CmdError> {
    use wordcraft_doc::effects::{Bevel, BevelPreset, CameraPreset, LightRigType, MAX_FOV, Material, Rotation3d, Shape3d};
    let o = match t {
        Value::Null => {
            *three_d = None;
            *bevel = None;
            return Ok(());
        }
        Value::Object(o) => o,
        _ => return Err(CmdError::Params("`three_d`: an object or null".into())),
    };
    if !rotation && let Some(k) = ROTATION_KEYS.iter().find(|k| o.contains_key(**k)) {
        return Err(CmdError::Params(format!("`three_d.{k}`: text has no 3-D Rotation")));
    }
    let mut d = three_d.unwrap_or_default();
    let mut top = *bevel;
    // A bevel's preset, width and height merged into `cur`; null removes it.
    let merge_bevel = |key: &str, cur: Option<Bevel>| -> Result<Option<Bevel>, CmdError> {
        match o.get(key) {
            None => Ok(cur),
            Some(Value::Null) => Ok(None),
            Some(Value::String(id)) if id == "none" => Ok(None),
            Some(b @ Value::Object(_)) => {
                let base = cur.unwrap_or_default();
                let preset = match p::str(b, "preset") {
                    Some(id) => BevelPreset::from_id(id).ok_or_else(|| CmdError::Params(format!("unknown bevel preset `{id}`")))?,
                    None => base.preset,
                };
                Ok(Some(
                    Bevel { preset, width: p::f32(b, "width").unwrap_or(base.width), height: p::f32(b, "height").unwrap_or(base.height) }.sanitized(),
                ))
            }
            Some(_) => Err(CmdError::Params(format!("`{key}`: {{\"preset\"?, \"width\"?, \"height\"?}} or null"))),
        }
    };
    top = merge_bevel("top_bevel", top)?;
    d.bottom_bevel = merge_bevel("bottom_bevel", d.bottom_bevel)?;
    // Depth and Contour: a size in points and a colour (null: the shape's own colour).
    let sized = |key: &str, size: &mut f32, color: &mut Option<Rgb>| -> Result<(), CmdError> {
        let Some(x) = o.get(key) else { return Ok(()) };
        if !x.is_object() {
            return Err(CmdError::Params(format!("`{key}`: {{\"size\"?: pt, \"color\"?: \"RRGGBB\"|null}}")));
        }
        if let Some(n) = p::f32(x, "size") {
            *size = n;
        }
        match x.get("color") {
            None => {}
            Some(Value::Null) => *color = None,
            Some(c) => *color = Some(c.as_str().and_then(Rgb::parse).ok_or_else(|| CmdError::Params(format!("`{key}.color`: \"RRGGBB\" or null")))?),
        }
        Ok(())
    };
    sized("depth", &mut d.depth, &mut d.depth_color)?;
    sized("contour", &mut d.contour, &mut d.contour_color)?;
    let id = |key: &str| -> Result<Option<&str>, CmdError> {
        match o.get(key) {
            None => Ok(None),
            Some(Value::String(s)) => Ok(Some(s.as_str())),
            Some(_) => Err(CmdError::Params(format!("`{key}`: a preset id"))),
        }
    };
    if let Some(m) = id("material")? {
        d.material = Material::from_id(m).ok_or_else(|| CmdError::Params(format!("unknown material `{m}`")))?;
    }
    if let Some(l) = id("lighting")? {
        d.light.rig = LightRigType::from_id(l).ok_or_else(|| CmdError::Params(format!("unknown lighting `{l}`")))?;
    }
    if let Some(c) = id("preset")? {
        d.camera.preset = CameraPreset::from_id(c).ok_or_else(|| CmdError::Params(format!("unknown 3-D rotation preset `{c}`")))?;
    }
    let angle = |key: &str| -> Result<Option<u32>, CmdError> {
        match o.get(key) {
            None => Ok(None),
            Some(x) => x.as_f64().and_then(|f| turn_units(f as f32)).map(Some).ok_or_else(|| CmdError::Params(format!("`{key}`: degrees"))),
        }
    };
    let mut rot = d.camera.rot.unwrap_or_default();
    rot.lon = angle("x")?.unwrap_or(rot.lon);
    rot.lat = angle("y")?.unwrap_or(rot.lat);
    rot.rev = angle("z_rot")?.unwrap_or(rot.rev);
    d.camera.rot = (rot != Rotation3d::default()).then_some(rot);
    if let Some(a) = angle("light_angle")? {
        let r = Rotation3d { rev: a, ..d.light.rot.unwrap_or_default() };
        d.light.rot = (r != Rotation3d::default()).then_some(r);
    }
    match o.get("perspective") {
        None => {}
        Some(Value::Null) => d.camera.fov = None,
        Some(x) => {
            let deg = x.as_f64().filter(|f| f.is_finite()).ok_or_else(|| CmdError::Params("`perspective`: degrees or null".into()))?;
            d.camera.fov = Some((deg.clamp(0.0, 180.0) * 60_000.0).round().min(f64::from(MAX_FOV)) as u32);
        }
    }
    if let Some(z) = o.get("distance") {
        d.z = z.as_f64().map(|f| f as f32).ok_or_else(|| CmdError::Params("`distance`: points".into()))?;
    }
    *bevel = top;
    // A chosen rotation preset (No Rotation's front view too) is kept, as Word keeps its camera;
    // otherwise settings that are all defaults leave no 3-D at all.
    let chosen = o.contains_key("preset");
    *three_d = Some(d.sanitized()).filter(|d| chosen || *d != Shape3d::default());
    Ok(())
}

/// Largest picture a shape fill takes (as Insert › Pictures).
const MAX_FILL_PICTURE: usize = 200 << 20;

/// Shape Fill › Picture: fill the selected shape with the picture at `path` or in base64 `data`,
/// in place of its colour. Without either, the app is asked to pick one.
pub(crate) fn picture_fill(s: &mut Session, v: &Value) -> CmdResult {
    if !v.is_object() {
        return Err(CmdError::Params("`picture`: {\"path\": string} or {\"data\": base64}".into()));
    }
    if !matches!(selected(s), Some((_, InlineObject::Shape { .. }))) {
        return Err(CmdError::Disabled("select a shape first".into()));
    }
    let bytes = match (v.get("data"), v.get("path")) {
        (Some(d), _) => {
            let d = d.as_str().ok_or_else(|| CmdError::Params("`data`: base64 text".into()))?;
            // Refused by its size before it is decoded.
            if d.len() / 4 * 3 > MAX_FILL_PICTURE + 3 {
                return Err(CmdError::Failed("image is larger than 200 MB".into()));
            }
            crate::cmd::insert::base64_decode(d).ok_or_else(|| CmdError::Params("bad base64 data".into()))?
        }
        (None, Some(path)) => {
            let path = path.as_str().ok_or_else(|| CmdError::Params("`path`: text".into()))?;
            read_fill_picture(path)?
        }
        (None, None) => {
            s.ui_requests.push(json!({"open": "shapeFillPicture"}));
            return crate::cmd::sel_result(s);
        }
    };
    if bytes.len() > MAX_FILL_PICTURE {
        return Err(CmdError::Failed("image is larger than 200 MB".into()));
    }
    // Only pictures the renderers can draw (bitmaps and metafiles), within Insert › Pictures' limits.
    let (_, _, ext) = crate::cmd::insert::picture_natural_size(&bytes)?;
    let key = s.doc.add_media(bytes, ext);
    with_obj(s, |o| {
        if let InlineObject::Shape { fill, extra, .. } = o {
            *fill = None;
            extra.picture = Some(key.clone());
            extra.picture_tile = false;
        }
    })
}

/// The picture file at `path`, refused by its size before it is read.
fn read_fill_picture(path: &str) -> Result<Vec<u8>, CmdError> {
    crate::io::read_file_capped(path, MAX_FILL_PICTURE as u64, "picture").map_err(CmdError::Failed)
}
