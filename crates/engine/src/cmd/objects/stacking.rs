//! Layout › Arrange › Bring Forward / Send Backward and their menus: the stacking order of the
//! floating objects of a story (`Float::z`, `wp:anchor/@relativeHeight`, ECMA-376 Part 1
//! §20.4.2.3: higher is drawn on top). Wrapping, position and size stay as they are.

use super::select::{FROZEN, movable_story, picked_objects, selected};
use super::{CmdError, CmdResult, InlineObject, Pos, Session, json};

/// Where the selected objects move in the stack.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Step {
    /// One place up: each swaps with the object directly above it.
    Forward,
    /// Above every other floating object of the story.
    ToFront,
    /// One place down.
    Backward,
    /// Below every other floating object of the story.
    ToBack,
}

/// The order commands act on one floating object (or several picked together) in the body or a
/// header or footer; inline objects have no stacking order.
pub(super) fn has_stacked(s: &Session) -> Option<&'static str> {
    if crate::cmd::canvas::selected_member(s).is_some() {
        return Some("a shape inside a drawing canvas is placed by the canvas");
    }
    match selected(s) {
        Some((_, InlineObject::Graphic { .. })) => Some(FROZEN),
        Some((pos, o)) if o.is_floating() && movable_story(s, pos.story) => None,
        _ => Some("select a floating picture or shape first"),
    }
}

/// The floating objects of `story`, bottom of the stack first: by order (`z`), an object without
/// one stacking above the objects before it in document order, as layout draws them and the
/// writer numbers them; equal orders keep document order.
fn stack(s: &Session, story: wordcraft_doc::StoryRef) -> Vec<(Pos, u32)> {
    let mut keyed = Vec::new();
    let mut top = 0u32;
    for path in s.doc.para_paths(story) {
        let Some(p) = s.doc.para(story, &path) else { continue };
        for (off, o) in p.objects_with_offsets() {
            if !o.is_drawing() || !o.is_floating() {
                continue;
            }
            let z = o.frame().map_or(0, |(_, _, f)| f.z);
            let key = if z > 0 {
                top = top.max(z);
                z
            } else {
                top
            };
            keyed.push((Pos { story, path: path.clone(), off }, key));
        }
    }
    // Stable: equal keys keep document order.
    keyed.sort_by_key(|(_, key)| *key);
    keyed
}

/// The selected objects' new places in `order` (bottom first), `chosen[i]` telling whether
/// `order[i]` is selected. Selected objects keep their order among themselves.
fn moved<T>(order: Vec<T>, chosen: &[bool], step: Step) -> Vec<T> {
    let mut items: Vec<(T, bool)> = order.into_iter().zip(chosen.iter().copied()).collect();
    match step {
        Step::ToFront | Step::ToBack => {
            let (picked, rest): (Vec<_>, Vec<_>) = items.into_iter().partition(|(_, c)| *c);
            let (first, second) = if step == Step::ToFront { (rest, picked) } else { (picked, rest) };
            return first.into_iter().chain(second).map(|(t, _)| t).collect();
        }
        // From the top down, each selected one swaps with an unselected one above it; one at
        // the top stays (and so does a selected one right under it).
        Step::Forward => {
            for i in (0..items.len().saturating_sub(1)).rev() {
                if items.get(i).is_some_and(|x| x.1) && items.get(i + 1).is_some_and(|x| !x.1) {
                    items.swap(i, i + 1);
                }
            }
        }
        Step::Backward => {
            for i in 1..items.len() {
                if items.get(i).is_some_and(|x| x.1) && items.get(i - 1).is_some_and(|x| !x.1) {
                    items.swap(i, i - 1);
                }
            }
        }
    }
    items.into_iter().map(|(t, _)| t).collect()
}

/// Move the selected floating objects in their story's stack, numbering the story's floating
/// objects 1, 2, 3, … from the bottom so the saved `relativeHeight`s keep the order. Objects of
/// other stories keep theirs. One undo step.
pub(super) fn restack(s: &mut Session, step: Step) -> CmdResult {
    if let Some(why) = has_stacked(s) {
        return Err(CmdError::Disabled(why.into()));
    }
    let Some((first, _)) = selected(s) else { return Err(CmdError::Disabled("no picture or shape selected".into())) };
    let story = first.story;
    let mut picked = picked_objects(s);
    if picked.is_empty() {
        picked.push(first);
    }
    let order: Vec<Pos> = stack(s, story).into_iter().map(|(pos, _)| pos).collect();
    let chosen: Vec<bool> = order.iter().map(|p| picked.contains(p)).collect();
    let order = moved(order, &chosen, step);
    let mut changed = false;
    for (i, pos) in order.iter().enumerate() {
        let z = u32::try_from(i).unwrap_or(u32::MAX - 1).saturating_add(1);
        let para = s.doc.para_mut(pos.story, &pos.path)?;
        let Some(f) = para.object_at_mut(pos.off).and_then(InlineObject::float_mut) else { continue };
        if f.z != z {
            f.z = z;
            para.touch();
            changed = true;
        }
    }
    Ok(json!({"changed": changed}))
}

#[cfg(test)]
mod tests {
    use super::{Step, moved};

    #[test]
    fn several_selected_move_together_and_keep_their_order() {
        let order = vec!['a', 'b', 'c', 'd'];
        let chosen = [true, false, true, false];
        assert_eq!(moved(order.clone(), &chosen, Step::Forward), ['b', 'a', 'd', 'c']);
        assert_eq!(moved(order.clone(), &chosen, Step::ToFront), ['b', 'd', 'a', 'c']);
        assert_eq!(moved(order.clone(), &chosen, Step::ToBack), ['a', 'c', 'b', 'd']);
        assert_eq!(moved(order, &chosen, Step::Backward), ['a', 'c', 'b', 'd']);
        // Two at the top together stay there.
        assert_eq!(moved(vec!['a', 'b', 'c'], &[false, true, true], Step::Forward), ['a', 'b', 'c']);
    }
}
