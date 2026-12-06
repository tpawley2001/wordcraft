//! WordCraft PDF export through the shared `craft-pdf` writer and Krilla drawing primitives.
//!
//! [`export`] lays the document out and draws each page's display list
//! ([`wordcraft_layout::display::page_display`]) into a PDF page:
//!
//! - **Text as real text:** glyph runs are written with embedded, subsetted fonts and a Unicode
//!   mapping taken from the paragraph text, so text is selectable, searchable and extractable.
//!   Synthetic bold (fill + stroke) and italic (skew) follow the renderer.
//! - **Graphics:** fills (highlight, shading, cell fills), rules and underlines (solid, dotted,
//!   dashed, double, wave), shapes, pictures (decoded with `image`; JPEG passed through, the rest
//!   embedded losslessly; WMF and EMF drawn as vector paths and embedded bitmaps) with cropping and
//!   opacity, the page colour and the watermark.
//! - **Interactive:** link annotations for hyperlinked runs (URLs and internal `#bookmark`
//!   links) and a document outline built from the headings (outline levels).
//! - **Metadata:** title, author, subject, keywords, language, creation date.
//! - **PDF/A (optional):** [`PdfOptions::pdfa`] writes PDF/A-2b, 2u or 3b: krilla adds the XMP
//!   identification, the sRGB output intent and ICC-based colour, and checks what it can (fonts
//!   embedded and licensed for embedding, no `.notdef` glyph, no interpolated images…). A document
//!   that can't conform fails with [`PdfError::Conformance`] instead of writing a PDF that claims to.
//! - **Tagged PDF (best effort):** one structure element per paragraph (`H1`–`H6` for headings,
//!   `P` otherwise), `Figure` for pictures with their alt text, lists as `L` and tables as `Table`
//!   (header rows `TH`, merged cells spanning); headers, footers, decorations and
//!   the watermark are artifacts.
//!
//! Nothing here panics on hostile documents: sizes are clamped, unknown fonts or undecodable
//! pictures are skipped (a grey box stands in for a picture).
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

pub mod imposition;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::num::{NonZeroU16, NonZeroU32};
use std::sync::Arc;

use craft_pdf::write::{self, Metadata, WriteError, Writer, backend as krilla};
use krilla::annotation::{Annotation, LinkAnnotation, Target};
use krilla::color::rgb;
use krilla::configure::{Archival, PdfVersion, ValidationError};
use krilla::destination::XyzDestination;
use krilla::error::KrillaError;
use krilla::geom::{Path, PathBuilder, Point, Size, Transform};
use krilla::image::Image;
use krilla::metadata::DateTime;
use krilla::num::NormalizedF32;
use krilla::outline::{Outline, OutlineNode};
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule, LineCap, LineJoin, Stroke, StrokeDash};
use krilla::surface::Surface;
use krilla::tagging::{
    Artifact, ArtifactType, ContentTag, Identifier, ListNumbering, Node, SpanTag, TableHeaderScope, Tag, TagGroup, TagKind, TagTree,
};
use krilla::text::{Font, GlyphId, KrillaGlyph};
use wordcraft_doc::graphic::GraphicKind;
use wordcraft_doc::para::{InlineObject, ShapeKind};
use wordcraft_doc::{Document, Path as DocPath, Rgb, StoryRef};
use wordcraft_fonts::FaceRef;
use wordcraft_geom::Rect;
use wordcraft_layout::display::Paint;
use wordcraft_layout::display::{Draw, ItemDisplay, MissingWidths, Stroke as LineStyle};
use wordcraft_layout::para::{ClKind, LineEnd};
use wordcraft_layout::{DocLayout, LayoutCache, NumeralMode, Page, Placed, layout};
use wordcraft_metafile::{Picture, PlacedItem};

mod advances;
mod export;
mod exporter;
mod glyphs;
mod metadata;
mod options;
mod paint;
mod picture;
mod tags;

use advances::with_advances;
#[cfg(test)]
use export::Fit;
pub use export::{export, export_layout, export_layout_with_appendix};
#[cfg(test)]
use exporter::Exporter;
#[cfg(test)]
use glyphs::{baseline, cluster_ends, left_to_right, split_clusters, split_clusters_with_actual, visual_order};
pub use metadata::reads_as_date;
#[cfg(test)]
use metadata::{civil, parse_iso};
pub use options::{PdfA, PdfError, PdfOptions, WATERMARK_MAX_CHARS};
#[cfg(test)]
use paint::shape_path;
#[cfg(test)]
use picture::{load_image, load_image_within};

#[cfg(test)]
mod collapsed_heading_tests;
#[cfg(test)]
mod field_glyph_tests;
#[cfg(test)]
mod missing_font_mixed_run_tests;
#[cfg(test)]
mod missing_font_width_tests;
#[cfg(test)]
mod note_link_tests;
#[cfg(test)]
mod rotated_link_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_run_lang;
#[cfg(test)]
mod tests_run_lang_scripts;
#[cfg(test)]
mod turned_row_link_tests;

#[cfg(test)]
mod appendix_forms_tests;
#[cfg(test)]
mod print_background_tests;

#[cfg(test)]
mod fill_alpha_tests;
#[cfg(test)]
mod form_shading_tests;
