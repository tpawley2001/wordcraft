//! The stacking order of the body's floating objects across paragraphs. [`crate::floats::place_objects`]
//! orders the floating objects of one paragraph by `relativeHeight` (`Float::z`, ECMA-376 Part 1
//! §20.4.2.3: higher on top); objects anchored in different paragraphs of a page are drawn in that
//! order too, here, once the page is laid out.

use super::placed::Placed;
use super::{Document, HashMap, Path, StoryRef, Wrap};

/// The layer an item of a floating object is drawn in: its drawing behind the text, its area (for
/// hit testing) of a behind-text object, or everything of one in front of the text.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Layer {
    Behind,
    BehindArea,
    Front,
}

/// Reorder the items of the body's floating objects on a page by their stacking order, each layer
/// within the slots its items already take: text, inline objects and everything else keep their
/// places. An object without an order stacks above the objects before it in document order, as
/// the writer numbers it. Items whose object can't be told stay where they are.
pub(crate) fn restack(doc: &Document, items: &mut [Placed]) {
    // The floating objects with their area on this page, and their text boxes' stories.
    let mut owners: HashMap<(Path, usize), (bool, u32)> = HashMap::new();
    let mut boxes: HashMap<u32, Option<(Path, usize)>> = HashMap::new();
    for it in items.iter() {
        let Placed::Object { story: StoryRef::Body, path, off, wrap, text_box, group_boxes, .. } = it else { continue };
        if *wrap == Wrap::Inline {
            continue;
        }
        let key = (path.clone(), *off);
        owners.insert(key.clone(), (*wrap == Wrap::BehindText, 0));
        for id in text_box.iter().copied().chain(group_boxes.iter().map(|(_, id)| *id)) {
            // A story shown by two boxes (linked) can't be told apart: it stays put.
            let e = boxes.entry(id).or_insert_with(|| Some(key.clone()));
            if e.as_ref() != Some(&key) {
                *e = None;
            }
        }
    }
    let paths: std::collections::HashSet<&Path> = owners.keys().map(|(p, _)| p).collect();
    if paths.len() < 2 {
        // One paragraph's objects are in order already.
        return;
    }
    // Their order: an object without one takes the highest before it in document order.
    let mut keys: Vec<(Path, usize)> = owners.keys().cloned().collect();
    keys.sort();
    let mut top = 0u32;
    for key in &keys {
        let z = doc.para(StoryRef::Body, &key.0).and_then(|p| p.object_at(key.1)).and_then(|o| o.frame()).map_or(0, |(_, _, f)| f.z);
        if z > 0 {
            top = top.max(z);
        }
        if let Some(o) = owners.get_mut(key) {
            o.1 = if z > 0 { z } else { top };
        }
    }
    // Equal orders keep document order.
    let rank: HashMap<&(Path, usize), usize> = keys.iter().enumerate().map(|(i, k)| (k, i)).collect();
    let owner = |it: &Placed| -> Option<(Layer, u32, usize)> {
        let key = owner_of(it, &boxes)?;
        let (behind, z) = *owners.get(&key)?;
        let r = rank.get(&key).copied().unwrap_or(0);
        let layer = match (behind, matches!(it, Placed::Object { .. })) {
            (false, _) => Layer::Front,
            (true, true) => Layer::BehindArea,
            (true, false) => Layer::Behind,
        };
        Some((layer, z, r))
    };
    for layer in [Layer::Behind, Layer::BehindArea, Layer::Front] {
        let mut slots = Vec::new();
        let mut keyed = Vec::new();
        for (i, it) in items.iter().enumerate() {
            if let Some((l, z, r)) = owner(it)
                && l == layer
            {
                slots.push(i);
                keyed.push((z, r, i));
            }
        }
        // Stable: one object's items keep their own order.
        keyed.sort_by_key(|(z, r, _)| (*z, *r));
        if keyed.iter().map(|k| k.2).eq(slots.iter().copied()) {
            continue;
        }
        let taken: Vec<Placed> = keyed.iter().filter_map(|(_, _, i)| items.get(*i).cloned()).collect();
        for (slot, it) in slots.into_iter().zip(taken) {
            if let Some(s) = items.get_mut(slot) {
                *s = it;
            }
        }
    }
}

/// The body object (paragraph path, byte offset) an item draws, if it can be told.
fn owner_of(it: &Placed, boxes: &HashMap<u32, Option<(Path, usize)>>) -> Option<(Path, usize)> {
    match it {
        Placed::Object { story: StoryRef::Body, path, off, .. }
        | Placed::Image { story: StoryRef::Body, path, off, .. }
        | Placed::Graphic { story: StoryRef::Body, path, off, .. } => Some((path.clone(), *off)),
        Placed::Shape { object: Some(pos), .. } if pos.story == StoryRef::Body => Some((pos.path.clone(), pos.off)),
        Placed::Clip { items, .. } => items.iter().find_map(|i| owner_of(i, boxes)),
        Placed::Lines { story: StoryRef::Part(id), .. } => boxes.get(id).cloned().flatten(),
        _ => None,
    }
}
