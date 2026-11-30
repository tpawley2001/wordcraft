//! WordCraft document model.
//!
//! A [`Document`] holds the main story (`body`) and secondary stories (`parts`: headers,
//! footers, notes, comments, text boxes). A story is a list of [`Block`]s: paragraphs and tables;
//! table cells hold block lists of their own. Blocks, the style sheet and the list definitions
//! are `Arc`-shared, so cloning a document is cheap (undo snapshots, handing a frozen copy to the
//! renderer) and edits copy only what they touch (`Arc::make_mut`).
//!
//! Positions ([`Pos`]) name a story, a [`Path`] to a paragraph and a byte offset in it. Paths
//! compare in document order.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

pub mod bidi;
mod byte_store;
pub mod cfb_guard;
pub mod cfb_repair;
pub mod chart;
mod cjk_numbers;
pub mod cluster;
pub mod collate;
pub mod connector;
pub mod control;
pub mod cover;
pub mod edit;
pub mod effects;
pub mod encoding;
pub mod eq;
pub mod fields;
pub mod fill;
pub mod freeform;
pub mod graphic;
pub mod ime_text;
pub mod kept;
pub mod legacy_arrows;
pub mod legacy_form;
pub mod line_dash;
pub mod link;
pub mod locale_number;
pub mod math;
pub mod math_autocorrect;
pub mod math_edit;
pub mod math_latex;
pub mod math_linear;
pub mod math_symbols;
pub mod numbering;
pub mod para;
pub mod pattern;
pub mod picfx;
pub mod preset;
pub mod props;
pub mod resolve;
pub mod section;
pub mod shrink;
pub mod smart_art;
pub mod styles;
pub mod symbol_fonts;
pub mod table;
pub mod wordart;
pub mod work;
pub mod wrap;
pub mod zip_guard;

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

pub use control::{ContentControl, ControlKind, ControlLock, ControlRange, ControlWrap};
pub use cover::CoverProps;
pub use fields::FieldRange;
pub use numbering::{ListKind, Numbering};
pub use para::{InlineObject, Paragraph, Run};
pub use props::{Align, CharProps, ParaProps, Rgb, TextColor};
pub use section::SectionProps;
pub use shrink::FitState;
pub use styles::{Style, StyleKind, StyleSheet};
pub use table::{Cell, Row, Table};

mod review;

pub use review::{AUTO_TEXT_GALLERY, BuildingBlock, Comment, QUICK_PARTS_GALLERY, Revision, RevisionKind};

mod block;
mod compare;
mod document;
mod error;
mod missing;
mod parts;
mod position;
mod rel_size;
mod settings;
mod text_walk;

pub use block::{Block, Blocks, BoxBudget, MAX_TEXT_BOX_DEPTH, SubDocument};
pub use compare::para_block;
use document::MediaIndex;
pub use error::{DocError, Result};
pub use missing::{MAX_MISSING_PICTURES, MissingPicture, MissingPictureReason, MissingPictures, picture_hash};
pub use parts::{MAX_LINKED_BOXES, MAX_TEXT_BOX_INSET, NoteSeparators, Part, PartKind, PermRange, TEXT_BOX_INSET, TextBody, free_id};
pub use pattern::{PATTERN_PRESETS, PagePattern, PatternPreset, PatternTile};
pub use position::{Path, Pos, StoryRef};
pub use rel_size::relative_size;
pub use settings::{
    APP_KEPT, APP_KEPT_PROPS, AutoCaption, BUILTIN_CAPTION_LABELS, CAPTION_NUM_FORMATS, COMPAT_MODE_CURRENT, CaptionLabel, CaptionSep, Captions,
    CharSpacing, CompatFlags, CoreProps, CustomProp, DEFAULT_GRID, DEFAULT_HYPHENATION_ZONE, DocVar, InFile, KinsokuCustom, KinsokuSettings,
    LEGACY_COMPAT_MODE, MAX_BOOKLET_SHEETS, MAX_CAPTION_ENTRIES, MAX_DEFAULT_TABLE_STYLE_LEN, MAX_DIV_DEPTH, MAX_KINSOKU_CHARS, OdfLayout,
    PANE_ALL_STYLES, PANE_IN_USE, PagePicture, SavedView, Settings, Source, StylePaneOptions, StylePaneSort, SummaryInFile, THEME_COLORS,
    WORD2003_COMPAT_MODE, Watermark, WebDiv, WriteProtection, Zoom, ZoomFit, div_margins, is_symbol_class_font, panose_from_hex,
    total_editing_minutes,
};
pub(crate) use text_walk::walk_between;
pub use text_walk::{PARA_WALK_DEPTH, count_chars, count_chars_no_spaces, count_words};

/// A document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Document {
    pub body: Blocks,
    /// Properties of the last section (OOXML's body-level `w:sectPr`).
    pub last_section: SectionProps,
    pub parts: BTreeMap<u32, Part>,
    /// Shared, like the blocks: an undo step copies it only when a command changes it (a full
    /// copy is kilobytes a style, so typing into a document with hundreds of styles cost megabytes
    /// a step).
    pub styles: Arc<StyleSheet>,
    /// Shared like [`Document::styles`].
    pub numbering: Arc<Numbering>,
    pub comments: BTreeMap<u32, Comment>,
    pub revisions: Vec<Revision>,
    pub settings: Settings,
    pub core: CoreProps,
    /// Bibliography sources (References › Manage Sources).
    pub sources: Vec<Source>,
    /// Custom document properties, in file order.
    pub custom_props: Vec<CustomProp>,
    /// The cover-page properties (Abstract, Company Address…, Publish Date).
    pub cover: CoverProps,
    /// The document's own footnote separators and continuation notice.
    #[serde(skip_serializing_if = "NoteSeparators::is_empty")]
    pub footnote_separators: NoteSeparators,
    /// The document's own endnote separators and continuation notice.
    #[serde(skip_serializing_if = "NoteSeparators::is_empty")]
    pub endnote_separators: NoteSeparators,
    /// Embedded media (images) by key. Native JSON writes each as base64 (`byte_store.rs`).
    #[serde(skip_serializing_if = "BTreeMap::is_empty", with = "byte_store")]
    pub media: BTreeMap<String, Arc<Vec<u8>>>,
    /// Pictures linked to a file rather than embedded, by media key: the file's path or URL as
    /// the source recorded it. Their bytes are not in `media` (the file is never fetched); they
    /// keep their size and show as an empty frame, and DOCX saves them as `a:blip r:link`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub linked_media: BTreeMap<String, String>,
    /// Pictures whose embedded image part is missing from the file they came from, by media
    /// key. Their bytes are in neither `media` nor `linked_media`; like an unfetched linked
    /// picture they keep their size and show as an empty frame, and DOCX saves them as a blip
    /// with no relationship (`<a:blip/>`), as Word does.
    #[serde(skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub missing_media: std::collections::BTreeSet<String>,
    /// The SVG version of a picture, by the media key of the picture (its PNG fallback): the key
    /// of the SVG's bytes in `media`. Kept so DOCX saves the SVG again ([MS-ODRAWXML] 2.26.1.1
    /// `asvg:svgBlip`); the fallback is what is drawn.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub svg_media: BTreeMap<String, String>,
    /// Source-format parts we keep verbatim for round-trip (e.g. custom XML), by part name.
    #[serde(skip_serializing_if = "BTreeMap::is_empty", with = "byte_store")]
    pub passthrough: BTreeMap<String, Arc<Vec<u8>>>,
    /// The document's own building blocks (its glossary document), in file order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub glossary: Vec<BuildingBlock>,
    /// Lookup cache for [`Document::add_media`]; not part of the document (never saved, ignored
    /// by `==`).
    #[serde(skip)]
    media_index: MediaIndex,
    /// Markup kept from the file it was opened from, for writing back what isn't edited (see
    /// [`kept`]); never saved, ignored by `==`.
    #[serde(skip)]
    pub kept: kept::Kept,
    /// Pictures a reader dropped because their target is missing, external or link-only (strict
    /// export reports them); never saved, never drawn, ignored by `==`.
    #[serde(skip)]
    pub missing_pictures: MissingPictures,
    /// Cumulative fit-to-page typography reduction state; internal tracking outside user-visible custom properties.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fit_state: Option<shrink::FitState>,
}

#[cfg(test)]
mod test_log;
#[cfg(test)]
mod tests;
