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
mod select;
mod shape;
mod specs;
mod wrap_points;

pub(crate) use arrange::{anchor_paragraph, nearest_line};
pub use arrange::{drop_anchor, moves_with_text};
#[cfg(test)]
use group::ungroup;
pub use picture::{OriginalSize, PictureLook, cropped_original_size, fit_size, original_size};
#[cfg(test)]
use picture::{clear_background, grown, picture_style};
#[cfg(test)]
pub(crate) use select::all_objects;
pub(crate) use select::{edit_obj, has_shape_or_canvas, styleable_targets};
#[cfg(test)]
use select::{has_group, holds_ink, obj_size, with_obj};
pub use select::{min_size, object_selection, picked_objects, save_picture_media, selected, selected_all};
#[cfg(test)]
use shape::can_link;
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
mod tests_position_menu;
#[cfg(test)]
mod tests_wrap_points;

/// The Position gallery item the selected object matches: "inline", one of `arrange.position`'s
/// presets, or None. (Stub: the task implements it.)
pub fn position_preset(_s: &Session) -> Option<&'static str> {
    None
}
