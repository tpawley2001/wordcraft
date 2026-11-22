use super::{CmdError, CmdResult, Float, GraphicKind, InlineObject, Pos, Selection, Session, Spin, StoryRef, Value, Wrap, json, p};

pub(super) fn has_picture(s: &Session) -> Option<&'static str> {
    match selected(s) {
        Some((_, InlineObject::Image { .. })) => None,
        _ => Some("select a picture first"),
    }
}

/// The media key of the one picture Save as Picture acts on: the picture in the selection, or
/// just before a collapsed caret. A selection holding more than one picture (or a shape beside
/// it) is refused, so a drag across the page can't silently save the first of several.
pub(super) fn save_picture_target(s: &Session) -> Option<(Pos, String)> {
    match selected_all(s, 2).as_slice() {
        [(pos, InlineObject::Image { media, .. })] => Some((pos.clone(), media.clone())),
        _ => None,
    }
}

pub(super) fn has_save_picture(s: &Session) -> Option<&'static str> {
    if save_picture_target(s).is_some() { None } else { Some("select one picture first") }
}

/// The media key of the picture Save as Picture would write, for the suggested file name.
pub fn save_picture_media(s: &Session) -> Option<String> {
    save_picture_target(s).map(|(_, media)| media)
}

pub(super) fn has_object(s: &Session) -> Option<&'static str> {
    if selected(s).is_some() { None } else { Some("select a picture or shape first") }
}

pub(super) fn has_floating(s: &Session) -> Option<&'static str> {
    // A canvas member moves inside its canvas.
    if crate::cmd::canvas::selected_member(s).is_some() {
        return None;
    }
    match selected(s) {
        Some((_, InlineObject::Graphic { .. })) => Some(FROZEN),
        Some((_, o)) if o.is_floating() => None,
        _ => Some("select a floating picture or shape first"),
    }
}

/// Stories whose objects can be moved, resized and arranged: the body and headers/footers.
/// Objects in table cells (deeper paths), notes and text boxes stay where their text is.
pub(super) fn movable_story(s: &Session, story: StoryRef) -> bool {
    match story {
        StoryRef::Body => true,
        StoryRef::Part(id) => {
            s.doc.parts.get(&id).is_some_and(|p| matches!(p.kind, wordcraft_doc::PartKind::Header | wordcraft_doc::PartKind::Footer))
        }
    }
}

/// Charts and diagrams are not written back on save yet, so their size, position and wrapping stay
/// as imported: they can be selected and deleted, not moved, resized or arranged.
pub(super) const FROZEN: &str = "charts and diagrams can't be moved or resized yet";

/// `has_movable` for Size: charts and SmartArt WordCraft can edit are laid out again at their
/// new size.
pub(super) fn has_sizable(s: &Session) -> Option<&'static str> {
    match selected(s) {
        Some((_, InlineObject::Graphic { graphic, .. })) if graphic.chart.is_some() || graphic.smart_art.is_some() => None,
        _ => has_movable(s),
    }
}

/// `has_object` for the geometry commands: a chart or diagram is frozen.
pub(super) fn has_movable(s: &Session) -> Option<&'static str> {
    match selected(s) {
        Some((_, InlineObject::Graphic { .. })) => Some(FROZEN),
        _ => has_object(s),
    }
}

/// `has_movable` for what places an object in the text (wrapping, position, alignment, Move with
/// Text): not for a member picked inside a drawing canvas, which the canvas places.
pub(super) fn has_placeable(s: &Session) -> Option<&'static str> {
    if crate::cmd::canvas::selected_member(s).is_some() {
        return Some("a shape inside a drawing canvas is placed by the canvas");
    }
    has_movable(s)
}

/// Word's own ink in a group is kept in the form a group member takes; it can't stand on its own
/// yet, so such a group stays whole.
pub(super) const INK_GROUP: &str = "a group holding Word ink can't be ungrouped yet";

/// Does group `o` hold a member that can't stand on its own (Word's ink)?
pub(super) fn holds_ink(o: &InlineObject) -> bool {
    matches!(o, InlineObject::Group { children, .. } if children.iter().any(|c| matches!(&c.obj, InlineObject::Graphic { graphic, .. } if graphic.kind == GraphicKind::Ink)))
}

/// A VML rectangle or text box filled with a picture is read as a group of its layers, but it is
/// one shape, as Word has it: there is nothing to ungroup (its text box, on its own over the
/// picture, would no longer take clicks inside it).
pub(super) const PICTURE_FILL_GROUP: &str = "a shape filled with a picture is one shape: it can't be ungrouped";

pub(super) fn has_group(s: &Session) -> Option<&'static str> {
    match selected(s) {
        Some((_, o)) if o.is_canvas() => Some("a drawing canvas can't be ungrouped"),
        Some((_, o)) if holds_ink(&o) => Some(INK_GROUP),
        Some((_, InlineObject::Group { picture_fill: true, .. })) => Some(PICTURE_FILL_GROUP),
        Some((_, InlineObject::Group { .. })) => None,
        _ => Some("select a group first"),
    }
}

/// Shape Fill and Shape Outline: a shape, or a Drawing Canvas's background and border.
pub(crate) fn has_shape_or_canvas(s: &Session) -> Option<&'static str> {
    if !styleable_targets(s).is_empty() { None } else { Some("select a shape first") }
}

pub(super) fn can_group(s: &Session) -> Option<&'static str> {
    if picked_objects(s).len() >= 2 { None } else { Some("select two or more pictures or shapes first (Shift+click)") }
}

pub(super) fn has_shape(s: &Session) -> Option<&'static str> {
    match selected(s) {
        Some((_, InlineObject::Shape { .. })) => None,
        _ => Some("select a shape first"),
    }
}

/// The selection when it is exactly one picture, shape or text box (its U+FFFC), rather than
/// text: what clicking an object selects.
pub fn object_selection(s: &Session) -> Option<(Pos, &InlineObject)> {
    let (a, b) = s.sel.ordered();
    if a.story != b.story || a.path != b.path || b.off != a.off + wordcraft_doc::para::OBJ.len_utf8() {
        return None;
    }
    let o = s.doc.para_at(&a)?.object_at(a.off)?;
    o.is_drawing().then_some((a, o))
}

/// The first picture/shape in the selection, or just before a collapsed caret. With a canvas
/// member picked ([`crate::cmd::canvas::selected_member`]), that member, at its canvas's position:
/// the commands that change it go through [`edit_obj`], which changes the member.
pub fn selected(s: &Session) -> Option<(Pos, InlineObject)> {
    selected_all(s, 1).into_iter().next()
}

/// The pictures and shapes in the selection (at most `max`), or the one just before a collapsed
/// caret. With canvas members picked, those members (the primary first), each at its canvas's
/// position.
pub fn selected_all(s: &Session, max: usize) -> Vec<(Pos, InlineObject)> {
    if let Some((pos, _, _)) = crate::cmd::canvas::selected_member(s) {
        return crate::cmd::canvas::selected_members(s).into_iter().take(max.max(1)).map(|(_, o)| (pos.clone(), o.clone())).collect();
    }
    let mut out = Vec::new();
    let (a, b) = s.sel.ordered();
    let max = if a == b { 1 } else { max };
    let story = a.story;
    let paths = if a == b { vec![a.path.clone()] } else { s.doc.paths_between(&a, &b) };
    for path in paths {
        let Some(p) = s.doc.para(story, &path) else { continue };
        for (off, o) in p.objects_with_offsets() {
            let inside = if a == b {
                off + wordcraft_doc::para::OBJ.len_utf8() == a.off || off == a.off
            } else {
                (path != a.path || off >= a.off) && (path != b.path || off < b.off)
            };
            if !inside {
                continue;
            }
            if o.is_drawing() {
                out.push((Pos { story, path: path.clone(), off }, o.clone()));
                if out.len() >= max {
                    return out;
                }
            }
        }
    }
    out
}

/// Smallest width/height an object can be resized to, points (a text box keeps room for a line).
pub fn min_size(o: &InlineObject) -> f32 {
    if matches!(o, InlineObject::Shape { story: Some(_), .. }) { 18.0 } else { 4.0 }
}

/// Select the object whose character is at `pos`.
pub(super) fn select_object(s: &mut Session, pos: &Pos) {
    s.sel = Selection { anchor: pos.clone(), focus: Pos { off: pos.off + wordcraft_doc::para::OBJ.len_utf8(), ..pos.clone() } };
}

pub(super) fn obj_size(o: &InlineObject) -> (f32, f32) {
    o.frame().map_or((0.0, 0.0), |(w, h, _)| (w, h))
}

/// Alt Text: the selected object's description, title and decorative mark, in one undo step.
pub(super) fn alt_text(s: &mut Session, v: &Value) -> CmdResult {
    let (text, title, decorative) = (p::str(v, "text"), p::str(v, "title"), p::bool(v, "decorative"));
    if text.is_none() && title.is_none() && decorative.is_none() {
        return Err(CmdError::Params("`text`, `title` or `decorative` is required".into()));
    }
    with_obj(s, |o| {
        if let Some(t) = text {
            o.set_alt_text(t);
        }
        if let Some(f) = o.float_mut() {
            if let Some(t) = title {
                f.alt.title = wordcraft_doc::para::cap_alt(t);
            }
            if let Some(d) = decorative {
                f.alt.decorative = d;
            }
        }
    })
}

pub(super) fn with_obj(s: &mut Session, f: impl Fn(&mut InlineObject)) -> CmdResult {
    let (pos, _) = selected(s).ok_or_else(|| CmdError::Disabled("no picture or shape selected".into()))?;
    let o = edit_obj(s, &pos, f)?;
    Ok(json!({"object": serde_json::to_value(o).unwrap_or(Value::Null)}))
}

/// Change the object at `pos`; returns it afterwards. With a member of the canvas at `pos`
/// picked, the member changes.
pub(crate) fn edit_obj(s: &mut Session, pos: &Pos, f: impl Fn(&mut InlineObject)) -> Result<InlineObject, CmdError> {
    if let Some(r) = crate::cmd::canvas::edit_member_object(s, pos, &f) {
        return r;
    }
    let para = s.doc.para_mut(pos.story, &pos.path)?;
    let o = para.object_at_mut(pos.off).ok_or_else(|| CmdError::Failed("object vanished".into()))?;
    f(o);
    let o = o.clone();
    para.touch();
    Ok(o)
}

/// [`edit_obj`] for the commands that change every selected object (Shape Fill, Outline, Styles,
/// Effects): with several members of the canvas at `pos` picked, each of them changes.
pub(crate) fn edit_each(s: &mut Session, pos: &Pos, f: impl Fn(&mut InlineObject)) -> Result<InlineObject, CmdError> {
    if let Some(r) = crate::cmd::canvas::edit_picked_objects(s, pos, &f) {
        return r;
    }
    edit_obj(s, pos, f)
}

pub(super) fn edit_float(s: &mut Session, pos: &Pos, f: impl Fn(&mut Float)) -> Result<InlineObject, CmdError> {
    edit_obj(s, pos, |o| {
        if let Some(float) = o.float_mut() {
            f(float);
        }
    })
}

pub(super) fn with_float(s: &mut Session, f: impl Fn(&mut Float)) -> CmdResult {
    with_obj(s, |o| {
        if let Some(float) = o.float_mut() {
            let was_inline = float.wrap == Wrap::Inline;
            f(float);
            // Word's distance from text for a newly wrapped object: 0.125" at the sides.
            if was_inline && float.wrap != Wrap::Inline && float.dist == 0.0 {
                float.dist = 9.0;
            }
        }
    })
}

/// The selected pictures, shapes, text boxes and groups: the one the selection holds, then
/// those added to it ([`Session::also_selected`]), each once, in the body.
pub fn picked_objects(s: &Session) -> Vec<Pos> {
    let Some((first, _)) = object_selection(s) else { return Vec::new() };
    let mut out = vec![first];
    for p in &s.also_selected {
        if !out.contains(p) && s.doc.para_at(p).and_then(|q| q.object_at(p.off)).is_some_and(InlineObject::is_drawing) {
            out.push(p.clone());
        }
    }
    out
}

/// Most objects one formatting command changes (a selection over a whole document).
const MAX_STYLED: usize = 10_000;

/// The shapes and drawing canvases Shape Fill, Outline and Style change: those in the selection
/// and those added to it (Shift+click).
pub(crate) fn styleable_targets(s: &Session) -> Vec<Pos> {
    let styleable = |o: &InlineObject| matches!(o, InlineObject::Shape { .. }) || o.is_canvas();
    // Canvas members picked together share their canvas's position: it is listed once.
    let mut targets: Vec<Pos> = Vec::new();
    for (pos, _) in selected_all(s, MAX_STYLED).into_iter().filter(|(_, o)| styleable(o)) {
        if !targets.contains(&pos) {
            targets.push(pos);
        }
    }
    for pos in picked_objects(s) {
        if !targets.contains(&pos) && s.doc.para_at(&pos).and_then(|q| q.object_at(pos.off)).is_some_and(styleable) {
            targets.push(pos);
        }
    }
    targets
}

/// The object a `select.addObject` item names: a position, or a Selection Pane index.
pub(super) fn object_ref(s: &Session, v: &Value) -> Result<Pos, CmdError> {
    let pos = match v.as_u64() {
        Some(n) => all_objects(s).into_iter().nth(usize::try_from(n).unwrap_or(usize::MAX)).map(|(p, _)| p),
        None => crate::cmd::parse_pos(v),
    };
    pos.filter(|p| movable_story(s, p.story) && s.doc.para_at(p).and_then(|q| q.object_at(p.off)).is_some_and(InlineObject::is_drawing))
        .ok_or_else(|| CmdError::Params("no picture or shape there".into()))
}

/// A group's members as it shows them in its frame `[x, y, w, h]`: each member's unturned frame
/// and the turn it is drawn with (its own inside the group's). The group's turn, about its
/// centre, moves each member's centre. Empty for anything but a group.
pub(super) fn shown_members(group: &InlineObject, [x, y, w, h]: [f32; 4]) -> Vec<([f32; 4], Spin, &InlineObject)> {
    let outer = group.frame().map(|(_, _, f)| f.spin()).unwrap_or_default();
    let [x, y, w, h] = [x, y, w, h].map(wordcraft_geom::finite);
    let (gx, gy) = (x + w / 2.0, y + h / 2.0);
    group
        .group_rects(x, y, w, h)
        .into_iter()
        .map(|([mx, my, mw, mh], c)| {
            let own = c.frame().map(|(_, _, f)| f.spin()).unwrap_or_default();
            let (cx, cy) = outer.apply(gx, gy, mx + mw / 2.0, my + mh / 2.0);
            ([cx - mw / 2.0, cy - mh / 2.0, mw, mh], own.within(outer), c)
        })
        .collect()
}

pub(crate) fn all_objects(s: &Session) -> Vec<(Pos, InlineObject)> {
    let mut v = Vec::new();
    for path in s.doc.para_paths(StoryRef::Body) {
        let Some(p) = s.doc.para(StoryRef::Body, &path) else { continue };
        for (off, o) in p.objects_with_offsets() {
            if o.is_drawing() {
                v.push((Pos { story: StoryRef::Body, path: path.clone(), off }, o.clone()));
            }
        }
    }
    v
}

/// The body's drawings as the Selection Pane lists them, front-most first: floating objects by
/// stacking order (`relativeHeight`, highest first; equal ones later in the document first, as
/// they are drawn on top), then inline ones in document order. Each with its document-order index.
pub(crate) fn pane_objects(s: &Session) -> Vec<(usize, Pos, InlineObject)> {
    let mut v: Vec<(usize, Pos, InlineObject)> = all_objects(s).into_iter().enumerate().map(|(i, (pos, o))| (i, pos, o)).collect();
    v.sort_by(|(ia, _, a), (ib, _, b)| match (a.is_floating(), b.is_floating()) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        (false, false) => ia.cmp(ib),
        (true, true) => {
            let z = |o: &InlineObject| o.frame().map_or(0, |(_, _, f)| f.z);
            z(b).cmp(&z(a)).then(ib.cmp(ia))
        }
    });
    v
}

/// The position of Selection Pane entry `index` (`{"index": n}`).
fn pane_pos(s: &Session, v: &Value) -> Result<Pos, CmdError> {
    let n = p::u64(v, "index").ok_or_else(|| CmdError::Params("`index` is required".into()))?;
    let n = usize::try_from(n).unwrap_or(usize::MAX);
    pane_objects(s).into_iter().nth(n).map(|(_, pos, _)| pos).ok_or_else(|| CmdError::Params(format!("no object {n} in the Selection Pane")))
}

/// Ctrl+Alt+5, then Tab / Shift+Tab: select the next (`backward`: previous) floating drawing of the
/// body in document order, skipping those hidden in the Selection Pane and wrapping around. From
/// anything but one of them selected, the first (`backward`: the last).
pub(super) fn next_floating_shape(s: &mut Session, v: &Value) -> CmdResult {
    let backward = p::bool(v, "backward").unwrap_or(false);
    let shapes: Vec<Pos> =
        all_objects(s).into_iter().filter(|(_, o)| o.is_floating() && !o.frame().is_some_and(|(_, _, f)| f.hidden)).map(|(pos, _)| pos).collect();
    let n = shapes.len();
    if n == 0 {
        return Err(CmdError::Failed("no floating shapes".into()));
    }
    let current = object_selection(s).and_then(|(pos, _)| shapes.iter().position(|p| *p == pos));
    let i = match (current, backward) {
        (Some(i), false) => (i + 1) % n,
        (Some(i), true) => (i + n - 1) % n,
        (None, false) => 0,
        (None, true) => n - 1,
    };
    let pos = shapes.get(i).cloned().ok_or_else(|| CmdError::Failed("no floating shapes".into()))?;
    s.also_selected.clear();
    select_object(s, &pos);
    Ok(json!({"pos": crate::cmd::pos_json(&pos)}))
}

/// Selection Pane: click an entry to select its object.
pub(super) fn pane_select(s: &mut Session, v: &Value) -> CmdResult {
    let pos = pane_pos(s, v)?;
    s.also_selected.clear();
    select_object(s, &pos);
    Ok(json!({"pos": crate::cmd::pos_json(&pos)}))
}

/// Selection Pane: the eye button, showing or hiding one object.
pub(super) fn pane_visible(s: &mut Session, v: &Value) -> CmdResult {
    let visible = p::bool(v, "visible").ok_or_else(|| CmdError::Params("`visible` is required".into()))?;
    let pos = pane_pos(s, v)?;
    set_hidden(s, &pos, !visible)?;
    Ok(json!({"hidden": !visible}))
}

/// Selection Pane: Show All / Hide All.
pub(super) fn pane_all(s: &mut Session, hidden: bool) -> CmdResult {
    for (pos, _) in all_objects(s) {
        set_hidden(s, &pos, hidden)?;
    }
    Ok(json!({"hidden": hidden}))
}

fn set_hidden(s: &mut Session, pos: &Pos, hidden: bool) -> Result<(), CmdError> {
    let para = s.doc.para_mut(pos.story, &pos.path)?;
    let f = para.object_at_mut(pos.off).and_then(InlineObject::float_mut).ok_or_else(|| CmdError::Failed("object vanished".into()))?;
    if f.hidden != hidden {
        f.hidden = hidden;
        para.touch();
    }
    Ok(())
}

/// Selection Pane: rename an object (its `wp:docPr/@name`).
pub(super) fn pane_rename(s: &mut Session, v: &Value) -> CmdResult {
    let name = p::req_str(v, "name")?.trim();
    if name.is_empty() {
        return Err(CmdError::Params("the name can't be empty".into()));
    }
    let name = wordcraft_doc::para::cap_alt(name);
    let pos = pane_pos(s, v)?;
    let para = s.doc.para_mut(pos.story, &pos.path)?;
    let f = para.object_at_mut(pos.off).and_then(InlineObject::float_mut).ok_or_else(|| CmdError::Failed("object vanished".into()))?;
    f.name = name.clone();
    para.touch();
    Ok(json!({"name": name}))
}

pub(super) fn objects_list(s: &mut Session, _: &Value) -> CmdResult {
    let picked = picked_objects(s);
    Ok(Value::Array(
        pane_objects(s)
            .into_iter()
            .enumerate()
            .map(|(index, (i, pos, o))| {
                let (kind, default) = match &o {
                    InlineObject::Image { alt, .. } => ("picture", if alt.is_empty() { format!("Picture {}", i + 1) } else { alt.clone() }),
                    InlineObject::Shape { kind, .. } => ("shape", format!("{kind:?} {}", i + 1)),
                    InlineObject::Graphic { graphic, .. } => ("graphic", format!("{:?} {}", graphic.kind, i + 1)),
                    InlineObject::Group { .. } => ("group", format!("Group {}", i + 1)),
                    _ => ("object", format!("Object {}", i + 1)),
                };
                let (hidden, name) = match o.frame() {
                    Some((_, _, f)) if !f.name.is_empty() => (f.hidden, f.name.clone()),
                    Some((_, _, f)) => (f.hidden, default),
                    None => (false, default),
                };
                let selected = picked.contains(&pos);
                json!({"index": index, "kind": kind, "name": name, "pos": crate::cmd::pos_json(&pos), "size": obj_size(&o), "hidden": hidden, "selected": selected})
            })
            .collect(),
    ))
}
