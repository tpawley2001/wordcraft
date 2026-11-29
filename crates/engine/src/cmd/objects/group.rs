use super::arrange::{MAX_OFFSET, move_object, unalign};
use super::select::{
    FROZEN, INK_GROUP, PICTURE_FILL_GROUP, holds_ink, min_size, movable_story, object_ref, object_selection, picked_objects, selected, shown_members,
};
use super::{CmdError, CmdResult, Float, InlineObject, Pos, Selection, Session, Spin, Value, Wrap, json, sel_result};

/// Add objects to the selection (Shift+click): the first one is selected if no object is yet;
/// one already selected is taken out again.
pub(super) fn add_object(s: &mut Session, v: &Value) -> CmdResult {
    let mut items: Vec<Value> = match v.get("objects").and_then(Value::as_array) {
        Some(a) => a.iter().take(1000).cloned().collect(),
        None => Vec::new(),
    };
    if let Some(p) = v.get("pos") {
        items.push(p.clone());
    }
    if let Some(i) = v.get("index") {
        items.push(i.clone());
    }
    if items.is_empty() {
        return Err(CmdError::Params("`pos`, `index` or `objects` required".into()));
    }
    for it in &items {
        let pos = object_ref(s, it)?;
        match object_selection(s).map(|(p, _)| p) {
            None => {
                s.also_selected.clear();
                s.sel = Selection { anchor: pos.clone(), focus: Pos { off: pos.off + wordcraft_doc::para::OBJ.len_utf8(), ..pos } };
            }
            Some(first) if first == pos => {}
            Some(_) => {
                if let Some(i) = s.also_selected.iter().position(|p| *p == pos) {
                    s.also_selected.remove(i);
                } else {
                    s.also_selected.push(pos);
                }
            }
        }
    }
    Ok(json!({"selected": picked_objects(s).iter().map(crate::cmd::pos_json).collect::<Vec<_>>()}))
}

/// Group the selected objects (Layout › Arrange › Group): one floating group object, anchored
/// where the first of them was, in the box around them all; they keep their places and sizes.
/// A group among them is merged in (its members join the new group).
pub(super) fn group(s: &mut Session, _: &Value) -> CmdResult {
    use wordcraft_doc::para::GroupChild;
    let mut picks = picked_objects(s);
    if picks.len() < 2 {
        return Err(CmdError::Disabled("select two or more pictures or shapes first".into()));
    }
    picks.sort();
    let layout = s.layout();
    let mut found = Vec::new();
    let story = picks.first().cloned().map(|p| p.story).ok_or_else(|| CmdError::Failed("nothing to group".into()))?;
    if picks.iter().any(|p| p.story != story) {
        return Err(CmdError::Disabled("objects in different stories (body, header, footer) can't be grouped".into()));
    }
    for pos in &picks {
        if pos.path.depth() > 0 || !movable_story(s, pos.story) {
            return Err(CmdError::Disabled("only objects in the body text, headers and footers (not in tables) can be grouped".into()));
        }
        let obj = s.doc.para_at(pos).and_then(|p| p.object_at(pos.off)).cloned().ok_or_else(|| CmdError::Failed("object vanished".into()))?;
        if matches!(obj, InlineObject::Graphic { .. }) {
            return Err(CmdError::Disabled(FROZEN.into()));
        }
        if obj.is_canvas() {
            return Err(CmdError::Disabled("a drawing canvas can't be grouped".into()));
        }
        if !obj.is_floating() {
            return Err(CmdError::Disabled("objects in line with text can't be grouped: choose a text wrapping for them first".into()));
        }
        let hit = layout.object(pos, s.page_hint).ok_or_else(|| CmdError::Failed("the object isn't laid out".into()))?;
        found.push((obj, hit));
    }
    let page = found.first().map(|(_, h)| h.page).unwrap_or(0);
    if found.iter().any(|(_, h)| h.page != page) {
        return Err(CmdError::Disabled("objects on different pages can't be grouped".into()));
    }
    // The members as they show on the page: each one's unturned frame and turn (a group among
    // them gives its members, its turn taken into theirs).
    let mut shown: Vec<([f32; 4], Spin, &InlineObject)> = Vec::new();
    for (obj, hit) in &found {
        let r = hit.rect;
        match obj {
            InlineObject::Group { .. } => shown.extend(shown_members(obj, [r.x, r.y, r.w, r.h])),
            _ => shown.push(([r.x, r.y, r.w, r.h], hit.spin, obj)),
        }
    }
    // The group's box takes in what they cover, turned.
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for ([x, y, w, h], spin, _) in &shown {
        let b = spin.bounds(wordcraft_geom::Rect::new(*x, *y, *w, *h));
        (x0, y0) = (x0.min(b.x), y0.min(b.y));
        (x1, y1) = (x1.max(b.right()), y1.max(b.bottom()));
    }
    if shown.is_empty() {
        return Err(CmdError::Failed("nothing to group".into()));
    }
    // `shown` already has the members of any picked group merged in, so this counts the
    // flattened members. Readers stop at the cap and would drop the rest.
    if shown.len() > wordcraft_doc::para::MAX_GROUP_CHILDREN {
        return Err(CmdError::Disabled(format!("too many objects to group (at most {})", wordcraft_doc::para::MAX_GROUP_CHILDREN)));
    }
    let (w, h) = ((x1 - x0).clamp(1.0, MAX_OFFSET), (y1 - y0).clamp(1.0, MAX_OFFSET));
    // Each member keeps its turn: the group itself starts unturned.
    let children: Vec<GroupChild> = shown
        .into_iter()
        .map(|([x, y, cw, ch], spin, obj)| {
            let mut obj = obj.clone();
            obj.set_size(cw, ch);
            if let Some(f) = obj.float_mut() {
                // Each member keeps its own alt text and name.
                let (alt, name) = (std::mem::take(&mut f.alt), std::mem::take(&mut f.name));
                *f = Float { alt, name, ..Float::default() };
                f.set_spin(spin);
            }
            GroupChild { link: None, x: x - x0, y: y - y0, obj }
        })
        .collect();
    // The group takes the first member's placement; its members keep their own alt text.
    let mut float = found.first().and_then(|(o, _)| o.frame()).map(|(_, _, f)| Float { alt: Default::default(), ..f.clone() }).unwrap_or_default();
    float.set_spin(Spin::default());
    let grouped = InlineObject::Group { w, h, float, ch_w: w, ch_h: h, children, canvas: None, picture_fill: false };
    // Grouped again by hand or by Regroup: an Ungroup they came from is forgotten.
    forget(s, &picks);
    // Take the members out, last first so the earlier positions hold, and put the group where
    // the first one was.
    let len = wordcraft_doc::para::OBJ.len_utf8();
    for pos in picks.iter().rev() {
        s.doc.delete_range(pos, &Pos { off: pos.off + len, ..pos.clone() })?;
    }
    let first = picks.first().cloned().ok_or_else(|| CmdError::Failed("nothing to group".into()))?;
    let at = s.doc.clamp(&first);
    s.doc.insert_object(&at, grouped, &wordcraft_doc::CharProps::default())?;
    s.touch();
    let pos = move_object(s, at, Some(page as u64), x0, y0, (w, h))?;
    s.also_selected.clear();
    s.sel = Selection { anchor: pos.clone(), focus: Pos { off: pos.off + len, ..pos.clone() } };
    let o = s.doc.para_at(&pos).and_then(|p| p.object_at(pos.off)).cloned();
    Ok(json!({"object": serde_json::to_value(o).unwrap_or(Value::Null), "pos": crate::cmd::pos_json(&pos)}))
}

/// Split the selected group back into its pictures and shapes (Layout › Arrange › Ungroup), in
/// the places and sizes the group shows them, anchored where the group was. They stay
/// selected, so Group puts them back together.
pub(super) fn ungroup(s: &mut Session, _: &Value) -> CmdResult {
    let (pos, obj) = selected(s).ok_or_else(|| CmdError::Disabled("select a group first".into()))?;
    let InlineObject::Group { w, h, float, .. } = &obj else { return Err(CmdError::Disabled("select a group first".into())) };
    if holds_ink(&obj) {
        return Err(CmdError::Disabled(INK_GROUP.into()));
    }
    if matches!(obj, InlineObject::Group { picture_fill: true, .. }) {
        return Err(CmdError::Disabled(PICTURE_FILL_GROUP.into()));
    }
    // Its offsets, explicit: the members are placed from the same anchor.
    let pos = if float.wrap == Wrap::Inline {
        if pos.path.depth() > 0 || !movable_story(s, pos.story) {
            return Err(CmdError::Disabled("only groups in the body text, headers and footers can be ungrouped in line with text".into()));
        }
        let hit = s.layout().object(&pos, s.page_hint).ok_or_else(|| CmdError::Failed("the object isn't laid out".into()))?;
        move_object(s, pos, Some(hit.page as u64), hit.rect.x, hit.rect.y, (*w, *h))?
    } else {
        unalign(s)?;
        pos
    };
    let obj = s.doc.para_at(&pos).and_then(|p| p.object_at(pos.off)).cloned().ok_or_else(|| CmdError::Failed("object vanished".into()))?;
    let Some((w, h, float)) = obj.frame() else { return Err(CmdError::Failed("object vanished".into())) };
    let float = float.clone();
    // Each member where the group shows it: the group's turn moves its centre about the group's
    // centre and adds to its own turn.
    let members: Vec<InlineObject> = shown_members(&obj, [0.0, 0.0, w, h])
        .into_iter()
        .map(|([x, y, cw, ch], spin, c)| {
            let mut c = c.clone();
            let (mw, mh) = (cw.max(min_size(&c)), ch.max(min_size(&c)));
            c.set_size(mw, mh);
            // Grown to its smallest size about its centre, so it stays centred where it was.
            let (x, y) = (x - (mw - cw) / 2.0, y - (mh - ch) / 2.0);
            if let Some(f) = c.float_mut() {
                // Each member keeps its own alt text and name; the group's placement is shared out.
                let (alt, name) = (std::mem::take(&mut f.alt), std::mem::take(&mut f.name));
                *f = Float {
                    x: (float.x + x).clamp(-MAX_OFFSET, MAX_OFFSET),
                    y: (float.y + y).clamp(-MAX_OFFSET, MAX_OFFSET),
                    alt,
                    name,
                    ..float.clone()
                };
                f.set_spin(spin);
            }
            c
        })
        .collect();
    if members.is_empty() {
        return Err(CmdError::Failed("the group is empty".into()));
    }
    let len = wordcraft_doc::para::OBJ.len_utf8();
    s.doc.delete_range(&pos, &Pos { off: pos.off + len, ..pos.clone() })?;
    let mut at = s.doc.clamp(&pos);
    let mut placed = Vec::new();
    for m in members {
        placed.push(at.clone());
        at = s.doc.insert_object(&at, m, &wordcraft_doc::CharProps::default())?;
    }
    let first = placed.first().cloned().unwrap_or(pos);
    s.sel = Selection { anchor: first.clone(), focus: Pos { off: first.off + len, ..first } };
    remember(s, &placed);
    s.also_selected = placed.into_iter().skip(1).collect();
    sel_result(s)
}

/// How many Ungroups Regroup remembers.
const MAX_UNGROUPED: usize = 16;

/// The objects one Ungroup took out of a group, for Group › Regroup: each one as Ungroup placed
/// it, and where. They are found again by what they are, since typing elsewhere shifts where
/// they are anchored but not the objects; the place only tells identical copies apart.
#[derive(Clone, Debug)]
pub(crate) struct Ungrouped {
    members: Vec<(Pos, InlineObject)>,
}

/// Remember the members an Ungroup just placed at `placed`.
fn remember(s: &mut Session, placed: &[Pos]) {
    let members: Vec<(Pos, InlineObject)> =
        placed.iter().filter_map(|p| s.doc.para_at(p).and_then(|q| q.object_at(p.off)).map(|o| (p.clone(), o.clone()))).collect();
    if members.len() < 2 {
        return;
    }
    s.ungrouped.push(Ungrouped { members });
    let extra = s.ungrouped.len().saturating_sub(MAX_UNGROUPED);
    s.ungrouped.drain(..extra);
}

/// The same object, but for where it is placed (moved after the Ungroup).
fn same_but_place(a: &InlineObject, b: &InlineObject) -> bool {
    let (Some((_, _, fa)), Some((_, _, fb))) = (a.frame(), b.frame()) else { return false };
    if (fa.x, fa.y) == (fb.x, fb.y) {
        return a == b;
    }
    let mut b = b.clone();
    if let Some(f) = b.float_mut() {
        (f.x, f.y) = (fa.x, fa.y);
    }
    *a == b
}

/// Where the members of `set` that are still in the document are now. Each one is matched to
/// an object that is the same (preferring the one at the remembered place), then those left to
/// an object that is the same but moved.
fn members_now(s: &Session, set: &Ungrouped) -> Vec<Pos> {
    let Some(story) = set.members.first().map(|(p, _)| p.story) else { return Vec::new() };
    let objects: Vec<(Pos, &InlineObject)> = s
        .doc
        .para_paths(story)
        .into_iter()
        .filter_map(|path| s.doc.para(story, &path).map(|p| (path, p)))
        .flat_map(|(path, p)| {
            p.objects_with_offsets()
                .filter(|(_, o)| o.is_drawing())
                .map(move |(off, o)| (Pos { story, path: path.clone(), off }, o))
                .collect::<Vec<_>>()
        })
        .collect();
    let mut taken = vec![false; objects.len()];
    let mut found: Vec<Option<usize>> = vec![None; set.members.len()];
    for pass in 0..2 {
        for (k, (was, obj)) in set.members.iter().enumerate() {
            if found.get(k).copied().flatten().is_some() {
                continue;
            }
            let pick = objects
                .iter()
                .enumerate()
                .filter(|(i, (_, o))| !taken.get(*i).copied().unwrap_or(true) && if pass == 0 { *o == obj } else { same_but_place(obj, o) })
                .min_by_key(|(_, (p, _))| p != was)
                .map(|(i, _)| i);
            if let Some(i) = pick {
                if let Some(t) = taken.get_mut(i) {
                    *t = true;
                }
                if let Some(f) = found.get_mut(k) {
                    *f = Some(i);
                }
            }
        }
    }
    found.into_iter().flatten().filter_map(|i| objects.get(i).map(|(p, _)| p.clone())).collect()
}

/// The newest remembered Ungroup one of `picks` came out of, with where its members are now.
fn set_of(s: &Session, picks: &[Pos]) -> Option<(usize, Vec<Pos>)> {
    s.ungrouped.iter().enumerate().rev().find_map(|(k, set)| {
        let now = members_now(s, set);
        picks.iter().any(|p| now.contains(p)).then_some((k, now))
    })
}

/// Forget the Ungroups any of `picks` came out of.
fn forget(s: &mut Session, picks: &[Pos]) {
    while let Some((k, _)) = set_of(s, picks) {
        if k < s.ungrouped.len() {
            s.ungrouped.remove(k);
        } else {
            break;
        }
    }
}

/// Why Regroup is off, if it is: no selected object came out of a remembered group that still
/// has two members.
pub(super) fn can_regroup(s: &Session) -> Option<&'static str> {
    const OFF: &str = "select an object that Ungroup took out of a group";
    if s.ungrouped.is_empty() {
        return Some(OFF);
    }
    match set_of(s, &picked_objects(s)) {
        Some((_, now)) if now.len() >= 2 => None,
        _ => Some(OFF),
    }
}

/// Group the objects an Ungroup took out of a group again, from any one of them selected
/// (Layout › Arrange › Group › Regroup): those still on the selected one's page, as Group would
/// with them all selected.
pub(super) fn regroup(s: &mut Session, v: &Value) -> CmdResult {
    let picks = picked_objects(s);
    let off = || CmdError::Disabled("select an object that Ungroup took out of a group".into());
    let (_, now) = set_of(s, &picks).ok_or_else(off)?;
    let first = picks.iter().find(|p| now.contains(p)).cloned().ok_or_else(off)?;
    let layout = s.layout();
    let page = layout.object(&first, s.page_hint).map(|h| h.page);
    let members: Vec<Pos> = now.into_iter().filter(|p| layout.object(p, s.page_hint).map(|h| h.page) == page).collect();
    if members.len() < 2 {
        return Err(CmdError::Disabled("fewer than two of the objects that were in the group are left".into()));
    }
    let (sel, also) = (s.sel.clone(), std::mem::take(&mut s.also_selected));
    let len = wordcraft_doc::para::OBJ.len_utf8();
    s.sel = Selection { anchor: first.clone(), focus: Pos { off: first.off + len, ..first.clone() } };
    s.also_selected = members.into_iter().filter(|p| *p != first).collect();
    let r = group(s, v);
    if r.is_err() {
        (s.sel, s.also_selected) = (sel, also);
    }
    r
}
