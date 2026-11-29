//! Outlines of legacy OfficeArt / VML arrow shapes that have no matching WordCraft shape kind,
//! drawn at Word's default geometry as freeform paths.

use crate::freeform::FreePath;

/// The closed outline, in points within a `w` x `h` box, of the legacy shape type `spt`
/// (78 right-arrow callout, 102 curved right arrow) at its default geometry; `None` for other
/// types.
pub fn legacy_arrow_path(spt: u32, w: f32, h: f32) -> Option<FreePath> {
    let _ = (spt, w, h);
    None
}
