//! Picture Format, Shape Format and Arrange: commands on the selected inline object.
//!
//! The selected object is the first picture/shape inside the selection (or right before the
//! caret). Picture adjustments re-encode the bitmap (originals are kept for Reset Picture).

use serde_json::{Value, json};
use wordcraft_doc::graphic::GraphicKind;
use wordcraft_doc::para::{Float, InlineObject, Wrap, WrapText};
use wordcraft_doc::props::{Rgb, TextVert, VAlign};
use wordcraft_doc::{Pos, StoryRef, TextBody};
use wordcraft_geom::Spin;

use super::sel_result;
use crate::{CmdError, CmdResult, CommandSpec, Selection, Session, p};

mod align;
mod arrange;
mod group;
mod picture;
mod position;
mod select;
mod shape;
mod specs;
mod stacking;
mod wrap_points;

pub(crate) use arrange::{anchor_paragraph, nearest_line, shifted_float_offset};
pub use arrange::{drop_anchor, moves_with_text};
pub(crate) use group::Ungrouped;
#[cfg(test)]
use group::ungroup;
pub use picture::{OriginalSize, PictureLook, cropped_original_size, fit_size, has_picture_format_target, original_size};
#[cfg(test)]
use picture::{clear_background, grown, picture_style};
pub use position::position_state;
#[cfg(test)]
pub(crate) use select::all_objects;
pub(crate) use select::{edit_each, edit_obj, has_shape_or_canvas, styleable_targets};
#[cfg(test)]
use select::{has_group, holds_ink, obj_size, with_obj};
pub use select::{min_size, object_selection, picked_objects, save_picture_media, selected, selected_all};
#[cfg(test)]
use shape::can_link;
pub(crate) use shape::merge_three_d_parts;
pub(crate) use shape::picture_fill;
pub(crate) use shape::set_text_body;
pub use shape::{SHAPE_STYLE_COLORS, SHAPE_STYLES, ShapeStyle, shape_style, text_box_target};
pub use specs::specs;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_align;
#[cfg(test)]
mod tests_align_selected;
#[cfg(test)]
mod tests_lock_aspect;
#[cfg(test)]
mod tests_outcrop;
#[cfg(test)]
mod tests_position_menu;
#[cfg(test)]
mod tests_position_options;
#[cfg(test)]
mod tests_rel_size;
#[cfg(test)]
mod tests_stacking;
#[cfg(test)]
mod tests_wrap_points;

/// `arrange.position`'s presets: the nine places of the margin box, top row first.
pub const POSITION_PRESETS: [&str; 9] =
    ["topLeft", "topCenter", "topRight", "middleLeft", "middleCenter", "middleRight", "bottomLeft", "bottomCenter", "bottomRight"];

/// Where `arrange.position`'s `preset` puts an object of `size` (width, height) in a margin box
/// of `text` (width, height): its offsets from the margins, points.
fn preset_offsets(preset: &str, size: (f32, f32), text: (f32, f32)) -> (f32, f32) {
    let (tw, th) = text;
    let col = if preset.ends_with("Left") {
        0.0
    } else if preset.ends_with("Right") {
        tw - size.0
    } else {
        (tw - size.0) / 2.0
    };
    let row = if preset.starts_with("top") {
        0.0
    } else if preset.starts_with("bottom") {
        th - size.1
    } else {
        (th - size.1) / 2.0
    };
    (col, row)
}

/// The Position gallery item the selected object matches: "inline" when it is In Line with Text,
/// one of [`POSITION_PRESETS`] when it is Square-wrapped exactly where `arrange.position` puts it
/// for its size, or None (another wrapping or place, or no single object selected).
pub fn position_preset(s: &Session) -> Option<&'static str> {
    use wordcraft_doc::para::Anchor;
    let (_, o) = object_selection(s)?;
    let (w, h, f) = o.frame()?;
    match f.wrap {
        Wrap::Inline => return Some("inline"),
        Wrap::Square => {}
        _ => return None,
    }
    if f.h_rel != Anchor::Margin || f.v_rel != Anchor::Margin || f.h_align.is_some() || f.v_align.is_some() {
        return None;
    }
    let sect = crate::cmd::page::laid_out_sect(s);
    let text = (sect.text_width(), sect.text_height());
    POSITION_PRESETS.into_iter().find(|preset| {
        let (x, y) = preset_offsets(preset, (w, h), text);
        (f.x - x).abs() <= 0.5 && (f.y - y).abs() <= 0.5
    })
}
