//! Floating drawings sized relative to the page or a margin area (`wp14:sizeRelH`/`wp14:sizeRelV`,
//! Office Drawing Extensions): their width or height follows their section's page.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::edit::{each_para, each_para_mut};
use crate::para::{Float, RelSize, SizeFrom, Wrap};
use crate::{Block, Document, InlineObject, SectionProps};

/// The size `float`'s relative axes give a `w` × `h` drawing on a page of section `s` (`mirror`:
/// mirrored margins), clamped to 0..4000 pt as layout does; an absolute axis keeps its size.
pub fn relative_size(s: &SectionProps, mirror: bool, float: &Float, w: f32, h: f32) -> (f32, f32) {
    // Word recomputes inside and outside per page under mirrored margins; this reads them as on
    // an odd page (inside = left, outside = right), once per section.
    let left = s.text_left(mirror);
    let right = s.margin_right + (s.gutter - s.left_gutter(mirror));
    let across = |r: RelSize| match r.from {
        SizeFrom::Page => s.page_w,
        SizeFrom::Margin => s.text_width(),
        SizeFrom::LeftMargin | SizeFrom::InsideMargin | SizeFrom::TopMargin => left,
        SizeFrom::RightMargin | SizeFrom::OutsideMargin | SizeFrom::BottomMargin => right,
    };
    let down = |r: RelSize| match r.from {
        SizeFrom::Page => s.page_h,
        SizeFrom::Margin => s.text_height(),
        SizeFrom::TopMargin | SizeFrom::InsideMargin | SizeFrom::LeftMargin => s.margin_top,
        SizeFrom::BottomMargin | SizeFrom::OutsideMargin | SizeFrom::RightMargin => s.margin_bottom,
    };
    let share = |base: f32, r: RelSize| {
        let pct = wordcraft_geom::finite(r.pct).clamp(0.0, crate::para::MAX_REL_SIZE);
        wordcraft_geom::finite(base * pct).clamp(0.0, 4000.0)
    };
    (float.rel_w.map_or(w, |r| share(across(r), r)), float.rel_h.map_or(h, |r| share(down(r), r)))
}

/// The new size of a floating drawing with a relative axis, when it differs from its own.
fn resized(o: &InlineObject, s: &SectionProps, mirror: bool) -> Option<(f32, f32)> {
    let (w, h, f) = o.frame()?;
    if f.wrap == Wrap::Inline || (f.rel_w.is_none() && f.rel_h.is_none()) {
        return None;
    }
    let (nw, nh) = relative_size(s, mirror, f, w, h);
    ((nw - w).abs() > 1e-3 || (nh - h).abs() > 1e-3).then_some((nw, nh))
}

/// Size the drawings of `blocks` for section `s`, copying only blocks that change; note the part
/// ids their paragraphs show (notes, text boxes) in `refs`.
fn resize_blocks(blocks: &mut [Arc<Block>], s: &SectionProps, mirror: bool, mut refs: impl FnMut(u32)) {
    for b in blocks.iter_mut() {
        let mut change = false;
        each_para(b, 0, &mut |p| {
            for o in &p.objects {
                match o {
                    InlineObject::NoteRef { id, .. } => refs(*id),
                    _ => o.text_boxes().into_iter().for_each(&mut refs),
                }
                change |= resized(o, s, mirror).is_some();
            }
        });
        if change {
            each_para_mut(Arc::make_mut(b), 0, &mut |p| {
                for o in p.objects.iter_mut() {
                    if let Some((w, h)) = resized(o, s, mirror) {
                        // Sized by the page, not by hand: the relative sizes stay.
                        let rel = o.frame().map(|(_, _, f)| (f.rel_w, f.rel_h));
                        o.set_size(w, h);
                        if let (Some((rw, rh)), Some(f)) = (rel, o.float_mut()) {
                            (f.rel_w, f.rel_h) = (rw, rh);
                        }
                    }
                }
            });
        }
    }
}

impl Document {
    /// Set the width and height of every floating drawing sized relative to the page or a margin
    /// area ([`Float::rel_w`], [`Float::rel_h`]) from its section's page: in the body, and in the
    /// headers and footers (the first section that uses them), notes and text boxes (the section
    /// they are shown in). Group members are not sized by this, only the drawing itself. Call it
    /// after reading a file and after a section's page size or margins change.
    pub fn resolve_relative_sizes(&mut self) {
        let mirror = self.settings.mirrors();
        let sections = self.laid_out_sections();
        let Some(first) = sections.first().map(|(_, s)| s.clone()) else { return };
        let ends: Vec<usize> = sections.iter().map(|(e, _)| *e).collect();
        let props: Vec<SectionProps> = sections.into_iter().map(|(_, s)| s).collect();
        // Each part's section: the first that shows it.
        let mut part_sect: BTreeMap<u32, usize> = BTreeMap::new();
        for (i, s) in props.iter().enumerate() {
            for set in [&s.headers, &s.footers] {
                for id in [set.default, set.first, set.even].into_iter().flatten() {
                    part_sect.entry(id).or_insert(i);
                }
            }
        }
        // The body, block by block in its section; a section ends at its mark's block.
        let mut sect = 0;
        for (i, b) in self.body.iter_mut().enumerate() {
            while ends.get(sect).is_some_and(|e| i > *e) && sect + 1 < ends.len() {
                sect += 1;
            }
            let s = props.get(sect).unwrap_or(&first);
            resize_blocks(std::slice::from_mut(b), s, mirror, |id| {
                part_sect.entry(id).or_insert(sect);
            });
        }
        // Parts, nested text boxes and notes after the parts that show them.
        let mut todo: Vec<u32> = self.parts.keys().copied().collect();
        todo.sort_by_key(|id| part_sect.contains_key(id));
        let mut done = std::collections::BTreeSet::new();
        // Shown parts first (pop takes from the end), then any shown nowhere with the first section.
        while let Some(id) = todo.pop() {
            if !done.insert(id) {
                continue;
            }
            let si = part_sect.get(&id).copied().unwrap_or(0);
            let s = props.get(si).unwrap_or(&first);
            let Some(part) = self.parts.get_mut(&id) else { continue };
            let mut found = Vec::new();
            resize_blocks(&mut part.blocks, s, mirror, |r| found.push(r));
            for r in found {
                if !done.contains(&r) {
                    part_sect.entry(r).or_insert(si);
                    todo.push(r);
                }
            }
        }
    }
}
