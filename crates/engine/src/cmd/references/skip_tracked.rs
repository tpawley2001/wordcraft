//! Allow fields containing tracked changes to update before printing (File › Options › Advanced ›
//! Print), turned off: `references.updateFields` with `skipTracked` leaves every field whose code
//! or result holds a tracked insertion or deletion as it is. Those fields are locked for the
//! update, then get their lock state and stored result back.

use wordcraft_doc::para::InlineObject;
use wordcraft_doc::{Document, Path, StoryRef};

use super::fields::update_stories;
use crate::{CmdError, Session};

/// A field marker (`Field` or `FieldStart`): its story, paragraph and object index.
type At = (StoryRef, Path, usize);

/// What a skipped field had before the update.
struct Kept {
    locked: bool,
    /// A simple field's result and `w:dirty` flag (SEQ and STYLEREF renumbering ignores locks).
    result: Option<(String, bool)>,
}

/// Run `update` with every field in the stories it reaches that holds a tracked change left as
/// it was.
pub(super) fn without_tracked(s: &mut Session, all: bool, update: impl FnOnce(&mut Session) -> Result<(), CmdError>) -> Result<(), CmdError> {
    let stories = update_stories(s, all);
    let tracked = tracked_fields(&s.doc, &stories);
    let mut kept = Vec::with_capacity(tracked.len());
    for at in &tracked {
        let Some(obj) = object_mut(&mut s.doc, at) else { continue };
        let k = match obj {
            InlineObject::Field { locked, result, dirty, .. } => {
                let k = Kept { locked: *locked, result: Some((result.clone(), *dirty)) };
                *locked = true;
                k
            }
            InlineObject::FieldStart { locked, .. } => {
                let k = Kept { locked: *locked, result: None };
                *locked = true;
                k
            }
            _ => continue,
        };
        kept.push(k);
    }
    let out = update(s);
    // Locked fields are not touched, so the tracked fields come back in the same order.
    let after = tracked_fields(&s.doc, &stories);
    for (at, k) in after.iter().zip(kept) {
        let Some(obj) = object_mut(&mut s.doc, at) else { continue };
        match obj {
            InlineObject::Field { locked, result, dirty, .. } => {
                *locked = k.locked;
                if let Some((r, d)) = k.result {
                    *result = r;
                    *dirty = d;
                }
            }
            InlineObject::FieldStart { locked, .. } => *locked = k.locked,
            _ => {}
        }
        if let Ok(p) = s.doc.para_mut(at.0, &at.1) {
            p.touch();
        }
    }
    out
}

fn object_mut<'a>(doc: &'a mut Document, (story, path, k): &At) -> Option<&'a mut InlineObject> {
    doc.para_mut(*story, path).ok()?.objects.get_mut(*k)
}

/// The fields in `stories`, in document order, whose code or result holds a tracked insertion or
/// deletion: a simple field whose character is tracked, or a field range with a tracked character
/// anywhere from its start marker to its end marker.
fn tracked_fields(doc: &Document, stories: &[StoryRef]) -> Vec<At> {
    let mut out = Vec::new();
    for &story in stories {
        // Open field ranges: where each starts, where it starts in the current paragraph and
        // whether a tracked character has been seen in it.
        // Each marker's place in document order goes first, so the list keeps that order.
        let mut open: Vec<(usize, At, usize, bool)> = Vec::new();
        let mut found: Vec<(usize, At, bool)> = Vec::new();
        let mut n = 0usize;
        for path in doc.para_paths(story) {
            let Some(p) = doc.para(story, &path) else { continue };
            for e in &mut open {
                e.2 = 0;
            }
            for (k, (off, o)) in p.objects_with_offsets().enumerate() {
                match o {
                    InlineObject::Field { .. } => {
                        found.push((n, (story, path.clone(), k), is_tracked(p, off, off.saturating_add(1))));
                        n += 1;
                    }
                    InlineObject::FieldStart { .. } => {
                        open.push((n, (story, path.clone(), k), off, false));
                        n += 1;
                    }
                    InlineObject::FieldEnd => {
                        if let Some((i, at, from, seen)) = open.pop() {
                            found.push((i, at, seen || is_tracked(p, from, off.saturating_add(1))));
                        }
                    }
                    _ => {}
                }
            }
            let end = p.text.len();
            for e in &mut open {
                e.3 = e.3 || is_tracked(p, e.2, end);
            }
        }
        // A range left open at the story's end runs to it.
        found.extend(open.into_iter().map(|(i, at, _, seen)| (i, at, seen)));
        found.sort_by_key(|f| f.0);
        out.extend(found.into_iter().filter(|f| f.2).map(|f| f.1));
    }
    out
}

/// Whether any character in `from..to` of `p` is a tracked insertion or deletion.
fn is_tracked(p: &wordcraft_doc::Paragraph, from: usize, to: usize) -> bool {
    let mut start = 0;
    for r in &p.runs {
        let end = start + r.len;
        if end > from && start < to && (r.props.ins.is_some() || r.props.del.is_some()) {
            return true;
        }
        start = end;
    }
    false
}
