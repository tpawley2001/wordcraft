//! Comment ranges that run over several paragraphs (from storytold/wordcraft#2316): which
//! paragraphs start inside a range begun in an earlier one, so the shade over commented text
//! continues there and on every page the range spans.

use std::collections::HashMap;

use wordcraft_doc::para::InlineObject;
use wordcraft_doc::{Document, Path, StoryRef};

use crate::{Page, Placed};

/// How a paragraph starts inside comment ranges begun in an earlier paragraph of its story.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct CommentCarry {
    /// A range began before the paragraph and ends after it: all of the paragraph is commented.
    pub through: bool,
    /// The comments whose range began before the paragraph and ends in it.
    pub ending: Vec<u32>,
}

/// A page's carry: the paragraphs it shows that start inside a comment range, sorted by story
/// and path ([`crate::Page::comment_carry`]).
pub type PageCarry = Vec<(StoryRef, Path, CommentCarry)>;

/// The paragraphs that start inside a comment range begun in an earlier paragraph, by story and
/// path. Only ranges of comments the document has count, and only when the end follows the start
/// in the same story: a start whose end is gone shades the rest of its own paragraph only, and an
/// end with no start shades nothing. One pass over each story's paragraphs.
pub fn comment_carry(doc: &Document) -> HashMap<(StoryRef, Path), CommentCarry> {
    let mut out = HashMap::new();
    if doc.comments.is_empty() {
        return out;
    }
    let stories = std::iter::once(StoryRef::Body).chain(doc.parts.keys().map(|k| StoryRef::Part(*k)));
    for story in stories {
        let paths = doc.para_paths(story);
        // The paragraph each open range began in, by comment id; and the ranges that end in a
        // later paragraph than they begin in: (first, last paragraph, id).
        let mut open: HashMap<u32, usize> = HashMap::new();
        let mut spans: Vec<(usize, usize, u32)> = Vec::new();
        for (k, path) in paths.iter().enumerate() {
            let Some(p) = doc.para(story, path) else { continue };
            for o in &p.objects {
                match o {
                    InlineObject::CommentStart { id } if doc.comments.contains_key(id) => {
                        open.entry(*id).or_insert(k);
                    }
                    InlineObject::CommentEnd { id } => {
                        if let Some(start) = open.remove(id)
                            && start < k
                        {
                            spans.push((start, k, *id));
                        }
                    }
                    _ => {}
                }
            }
        }
        if spans.is_empty() {
            continue;
        }
        // The paragraphs strictly inside a range: a running count of the ranges over each.
        let mut delta = vec![0i64; paths.len() + 1];
        let mut ending: HashMap<usize, Vec<u32>> = HashMap::new();
        for (a, b, id) in spans {
            if let Some(d) = delta.get_mut(a + 1) {
                *d += 1;
            }
            if let Some(d) = delta.get_mut(b) {
                *d -= 1;
            }
            ending.entry(b).or_default().push(id);
        }
        let mut inside = 0i64;
        for (k, path) in paths.into_iter().enumerate() {
            inside += delta.get(k).copied().unwrap_or(0);
            let ending = ending.remove(&k).unwrap_or_default();
            if inside > 0 || !ending.is_empty() {
                out.insert((story, path), CommentCarry { through: inside > 0, ending });
            }
        }
    }
    out
}

/// The entries of `carry` for the paragraphs `page` shows (body, header, footer, and text drawn
/// in clips), sorted by story and path.
pub(crate) fn page_carry(carry: &HashMap<(StoryRef, Path), CommentCarry>, page: &Page) -> PageCarry {
    fn collect(items: &[Placed], carry: &HashMap<(StoryRef, Path), CommentCarry>, depth: usize, out: &mut PageCarry) {
        for it in items {
            match it {
                Placed::Lines { story, path, .. } => {
                    if let Some(c) = carry.get(&(*story, path.clone())) {
                        out.push((*story, path.clone(), c.clone()));
                    }
                }
                Placed::Clip { items, .. } if depth < 16 => collect(items, carry, depth + 1, out),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    for items in [&page.items, &page.header, &page.footer] {
        collect(items, carry, 0, &mut out);
    }
    out.sort_by(|x, y| (x.0, &x.1).cmp(&(y.0, &y.1)));
    out.dedup_by(|x, y| x.0 == y.0 && x.1 == y.1);
    out
}

/// Fills in every page's [`crate::Page::comment_carry`] for `doc`.
pub(crate) fn set_page_carry(doc: &Document, pages: &mut [Page]) {
    let carry = comment_carry(doc);
    for p in pages {
        p.comment_carry = if carry.is_empty() { Vec::new() } else { page_carry(&carry, p) };
    }
}

/// The carry of paragraph `path` of `story` in a page's sorted carry.
pub(super) fn carry_of<'a>(carry: &'a [(StoryRef, Path, CommentCarry)], story: StoryRef, path: &Path) -> Option<&'a CommentCarry> {
    let i = carry.binary_search_by(|(s, q, _)| (*s, q).cmp(&(story, path))).ok()?;
    carry.get(i).map(|(.., c)| c)
}
