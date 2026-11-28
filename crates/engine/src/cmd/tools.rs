//! Tools and the long tail: Repeat, macros, AutoCorrect, Compare, accessibility checker,
//! document inspector, restrict editing, versions, templates, Quick Parts, and more.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Arc;
use wordcraft_doc::para::InlineObject;
use wordcraft_doc::props::CharProps;

use wordcraft_doc::{Block, Document, Paragraph, Pos, RevisionKind, StoryRef, para_block};

use super::{delete_selection, sel_result};
use crate::{CmdError, CmdResult, CommandSpec, Selection, Session, p};

mod actions;
mod autocorrect;
mod building_blocks;
pub(crate) use building_blocks::{entry_fragment, find_auto_text, gallery_entry, insert_with_behavior};
mod compare;
mod compat;
mod inspect;
mod specs;
mod typing;

pub use autocorrect::{AUTOCORRECT, AutoCap, AutoCorrectPrefs, SYMBOL_ENTRIES, lenient_autocorrect, symbol_display_text};
#[cfg(test)]
use compare::{Op, collapse_noise_matches, lcs_len, lcs_ops};
pub use compat::{compatibility_mode, mode_version};
pub use specs::specs;
pub use typing::{INITIAL_CAPS_EXCEPTIONS, autocorrect, autocorrect_word, emphasis_autoformat, has_emphasis};
pub(crate) use typing::{is_german, is_turkic, lower_char, para_lang, text_lang, upper_char};

#[cfg(test)]
mod compat_tests;
#[cfg(test)]
mod tests;
