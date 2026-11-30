//! Resolve file comment ids against references before building a story's inline objects.
use std::collections::HashMap;

use super::Reader;
use crate::xml::{El, MAX_DEPTH, Node};

#[derive(Default)]
struct Events {
    starts: Vec<usize>,
    ranges: Vec<(usize, usize)>,
    refs: Vec<(usize, u32)>,
}

impl Reader<'_> {
    pub(super) fn prepare_comment_ranges(&mut self, root: &El) -> El {
        let mut root = root.clone();
        let whole = std::mem::take(&mut self.drop_comment_anchors);
        self.strip_comment_anchors(&mut root, whole);
        let mut events: HashMap<String, Events> = HashMap::new();
        let mut text_at = Vec::new();
        let mut text = 0usize;
        fn scan(r: &mut Reader<'_>, e: &mut El, events: &mut HashMap<String, Events>, text_at: &mut Vec<usize>, text: &mut usize, depth: usize) {
            if depth > MAX_DEPTH {
                return;
            }
            let pos = text_at.len();
            text_at.push(*text);
            let text_run = matches!(e.name.as_str(), "w:t" | "w:delText") && e.kids.iter().any(|n| matches!(n, Node::Text(t) if !t.is_empty()));
            if text_run || matches!(e.name.as_str(), "w:tab" | "w:br" | "w:cr" | "w:drawing" | "w:pict") {
                *text = text.saturating_add(1);
            }
            if matches!(e.name.as_str(), "w:commentRangeStart" | "w:commentRangeEnd" | "w:commentReference") && e.attr("::comment").is_none() {
                let id = e.attr("w:id").unwrap_or("").trim().to_string();
                // This private attribute also prevents a nested story from consuming a reference twice.
                e.attrs.push(("::comment".into(), String::new()));
                if r.comment_map.contains_key(&id) {
                    let ev = events.entry(id.clone()).or_default();
                    match e.name.as_str() {
                        "w:commentRangeStart" => ev.starts.push(pos),
                        "w:commentRangeEnd" => {
                            if let Some(start) = ev.starts.pop() {
                                ev.ranges.push((start, pos));
                            }
                        }
                        _ => {
                            if let Some(cid) = r.comment_map.get_mut(&id).and_then(|q| q.pop_front()) {
                                ev.refs.push((pos, cid));
                            }
                        }
                    }
                }
            }
            for kid in &mut e.kids {
                if let Node::El(k) = kid {
                    scan(r, k, events, text_at, text, depth + 1);
                }
            }
        }
        scan(self, &mut root, &mut events, &mut text_at, &mut text, 0);
        let mut assigned: HashMap<usize, (u32, bool)> = HashMap::new();
        for ev in events.values() {
            let mut candidates: HashMap<usize, Option<(usize, usize)>> = HashMap::new();
            for &(start, end) in &ev.ranges {
                let i = ev.refs.partition_point(|(pos, _)| *pos < start);
                let Some(&(pos, _)) = ev.refs.get(i) else { continue };
                let encloses = pos < end && ev.refs.get(i.saturating_add(1)).is_none_or(|(next, _)| *next > end);
                let adjacent = pos > end && text_at.get(pos) == text_at.get(end);
                if encloses || adjacent {
                    candidates.entry(pos).and_modify(|v| *v = None).or_insert(Some((start, end)));
                }
            }
            // Older producers sometimes use the reference itself as the range's end.
            // Preserve that established import when a single open start has one possible mark.
            if let [start] = ev.starts.as_slice() {
                let i = ev.refs.partition_point(|(pos, _)| pos < start);
                if let Some(&(pos, _)) = ev.refs.get(i)
                    && ev.refs.get(i.saturating_add(1)).is_none()
                {
                    candidates.entry(pos).and_modify(|v| *v = None).or_insert(Some((*start, pos)));
                }
            }
            for &(pos, cid) in &ev.refs {
                let range = candidates.get(&pos).copied().flatten();
                // Reference-only replies use their parent's model anchor. The writer still
                // supplies one reference mark for each reply without adding a separate range.
                if range.is_none() && self.doc.comments.get(&cid).is_some_and(|c| c.parent.is_some()) {
                    continue;
                }
                assigned.insert(pos, (cid, range.is_some_and(|(_, end)| end != pos)));
                if let Some((start, end)) = range {
                    assigned.insert(start, (cid, false));
                    assigned.insert(end, (cid, false));
                }
            }
        }
        fn apply(e: &mut El, assigned: &HashMap<usize, (u32, bool)>, pos: &mut usize, depth: usize) {
            if depth > MAX_DEPTH {
                return;
            }
            let here = *pos;
            *pos = pos.saturating_add(1);
            if let Some(&(id, range)) = assigned.get(&here) {
                if let Some((_, value)) = e.attrs.iter_mut().find(|(k, _)| k == "::comment") {
                    *value = id.to_string();
                }
                if range {
                    e.attrs.push(("::range".into(), "1".into()));
                }
            }
            for kid in &mut e.kids {
                if let Node::El(k) = kid {
                    apply(k, assigned, pos, depth + 1);
                }
            }
        }
        apply(&mut root, &assigned, &mut 0, 0);
        root
    }

    /// Remove the comment anchors Word ignores, keeping the text they mark: all of a header,
    /// footer or note story's (`whole`), and in every story those inside a text box
    /// (`w:txbxContent`). A comment whose reference is removed is noted for
    /// [`Reader::remove_dropped_comments`].
    fn strip_comment_anchors(&mut self, root: &mut El, whole: bool) {
        let mut refs: HashMap<String, usize> = HashMap::new();
        strip_anchors(root, whole, &mut refs, 0);
        for (id, n) in refs {
            for _ in 0..n {
                if let Some(cid) = self.comment_map.get_mut(&id).and_then(|q| q.pop_front()) {
                    self.dropped_comments.insert(cid);
                }
            }
        }
    }

    /// Drop the comments anchored only where Word ignores anchors, with every reply to them.
    pub(super) fn remove_dropped_comments(&mut self) {
        let mut dropped = std::mem::take(&mut self.dropped_comments);
        loop {
            let replies: Vec<u32> = self
                .doc
                .comments
                .iter()
                .filter(|(id, c)| !dropped.contains(id) && c.parent.is_some_and(|p| dropped.contains(&p)))
                .map(|(id, _)| *id)
                .collect();
            if replies.is_empty() {
                break;
            }
            dropped.extend(replies);
        }
        for id in dropped {
            if let Some(c) = self.doc.comments.remove(&id) {
                self.doc.parts.remove(&c.part);
            }
        }
    }
}

/// Remove comment anchors below `e` where `strip` holds or inside a text box, counting the removed
/// references per file id in `refs`. The branches of an `mc:AlternateContent` are alternative copies
/// of the same content, so their references count once: the most any one branch holds.
fn strip_anchors(e: &mut El, strip: bool, refs: &mut HashMap<String, usize>, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    let strip = strip || e.name == "w:txbxContent";
    if strip {
        e.kids.retain(|n| {
            let Node::El(k) = n else { return true };
            match k.name.as_str() {
                "w:commentRangeStart" | "w:commentRangeEnd" => false,
                "w:commentReference" => {
                    let id = k.attr("w:id").unwrap_or("").trim().to_string();
                    let n = refs.entry(id).or_default();
                    *n = n.saturating_add(1);
                    false
                }
                _ => true,
            }
        });
    }
    if e.name == "mc:AlternateContent" {
        let mut most: HashMap<String, usize> = HashMap::new();
        for kid in &mut e.kids {
            if let Node::El(k) = kid {
                let mut branch = HashMap::new();
                strip_anchors(k, strip, &mut branch, depth + 1);
                for (id, n) in branch {
                    let m = most.entry(id).or_default();
                    *m = (*m).max(n);
                }
            }
        }
        for (id, n) in most {
            let m = refs.entry(id).or_default();
            *m = m.saturating_add(n);
        }
        return;
    }
    for kid in &mut e.kids {
        if let Node::El(k) = kid {
            strip_anchors(k, strip, refs, depth + 1);
        }
    }
}
