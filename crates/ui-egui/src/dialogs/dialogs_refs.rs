//! References dialogs (#402): Caption (with New Label, Numbering and AutoCaption), Cross-reference (#916),
//! Index and Mark Index Entry, Mark Citation, Table of Authorities, Custom Table of Contents (with Options and the TOC
//! styles), Table of Figures (#3013), and the Source Manager with Create / Edit Source. Each fills a
//! form from the session and ends in a command (`references.caption`, `insert.crossReference`,
//! `references.index`, `references.markEntry`, `references.markCitation`, `references.tableOfAuthorities`, `references.toc`,
//! `references.tableOfFigures`, `references.sources`, `references.citation`), so
//! agents get the same result without the dialog. Shown through [`crate::dialogs::Dialog::Refs`].

use egui::{Sense, Ui, vec2};
use serde::Serialize;
use serde_json::{Value, json};
use wordcraft_doc::{Block, Source, StyleKind};
use wordcraft_engine::cmd::references::FieldCode;

use crate::WordApp;
use crate::dialogs::{Dialog, buttons};
#[cfg(not(target_arch = "wasm32"))]
use crate::file_dialogs::{AfterPick, Asked, FileDialogRequest};
use crate::theme::{Tokens, semibold};

mod authorities;
mod auto_caption;
mod caption;
mod citation;
mod common;
mod cross_ref;
mod index;
mod shell;
mod sources;
mod toc;

pub use authorities::AuthoritiesForm;
pub use auto_caption::{AutoCaptionForm, AutoCaptionRow};
pub use caption::CaptionForm;
pub use citation::{CitationForm, EditCategoryForm, EditCitationForm, category_names, edit_citation_ui};
pub use cross_ref::CrossRefForm;
#[cfg(test)]
use cross_ref::ref_types;
pub use index::{IndexForm, MarkForm};
pub use shell::{body, open};
pub use sources::SourceForm;
#[cfg(test)]
use sources::field_mut;
pub use toc::{FiguresForm, TocForm};

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "refs", rename_all = "camelCase")]
pub enum RefsDialog {
    Caption(CaptionForm),
    /// Caption › Numbering…; `was` comes back on Cancel.
    CaptionNumbering {
        form: CaptionForm,
        #[serde(skip)]
        was: Box<CaptionForm>,
    },
    /// Caption › New Label….
    NewLabel(CaptionForm),
    /// Caption › AutoCaption….
    AutoCaption(Box<AutoCaptionForm>),
    CrossRef(CrossRefForm),
    Index(IndexForm),
    MarkEntry(MarkForm),
    MarkCitation(CitationForm),
    /// Mark Citation › Category… (Edit Category); Mark Citation's form comes back on OK and Cancel.
    EditCategory {
        form: EditCategoryForm,
        #[serde(skip)]
        citation: Box<CitationForm>,
    },
    /// Insert Table of Authorities.
    Authorities(AuthoritiesForm),
    Toc(TocForm),
    /// Table of Contents › Options…; `was` comes back on Cancel.
    TocOptions {
        form: TocForm,
        #[serde(skip)]
        was: Box<TocForm>,
    },
    /// Table of Contents › Modify…: the TOC 1–9 styles.
    TocStyles {
        form: TocForm,
        level: u8,
    },
    Figures(FiguresForm),
    /// Table of Figures › Options…; `was` comes back on Cancel.
    FiguresOptions {
        form: FiguresForm,
        #[serde(skip)]
        was: Box<FiguresForm>,
    },
    /// Update Table of Contents: page numbers only (the default) or the entire table, then the
    /// command `then` (`references.updateToc` or `references.updateFields`) with `pageNumbersOnly`.
    UpdateToc {
        then: String,
        entire: bool,
    },
    Sources {
        selected: Option<usize>,
    },
    Source(Box<SourceForm>),
    /// Insert Citation › Add New Placeholder…: the tag of a source to fill in later.
    PlaceholderName {
        tag: String,
    },
}

impl RefsDialog {
    pub fn name(&self) -> &'static str {
        match self {
            RefsDialog::Caption(_) => "caption",
            RefsDialog::CaptionNumbering { .. } => "captionNumbering",
            RefsDialog::NewLabel(_) => "newLabel",
            RefsDialog::AutoCaption(_) => "autoCaption",
            RefsDialog::CrossRef(_) => "crossReference",
            RefsDialog::Index(_) => "index",
            RefsDialog::MarkEntry(_) => "markEntry",
            RefsDialog::MarkCitation(_) => "markCitation",
            RefsDialog::EditCategory { .. } => "editCategory",
            RefsDialog::Authorities(_) => "tableOfAuthorities",
            RefsDialog::Toc(_) => "toc",
            RefsDialog::TocOptions { .. } => "tocOptions",
            RefsDialog::TocStyles { .. } => "tocStyles",
            RefsDialog::Figures(_) => "tableOfFigures",
            RefsDialog::FiguresOptions { .. } => "tableOfFiguresOptions",
            RefsDialog::UpdateToc { .. } => "updateToc",
            RefsDialog::Sources { .. } => "sourceManager",
            RefsDialog::Source(f) if f.edit => "editSource",
            RefsDialog::Source(_) => "createSource",
            RefsDialog::PlaceholderName { .. } => "placeholderName",
        }
    }

    /// The window title (English; the caller translates it).
    pub fn title(&self) -> &'static str {
        match self {
            RefsDialog::Caption(_) => "Caption",
            RefsDialog::CaptionNumbering { .. } => "Caption Numbering",
            RefsDialog::NewLabel(_) => "New Label",
            RefsDialog::AutoCaption(_) => "AutoCaption",
            RefsDialog::CrossRef(_) => "Cross-reference",
            RefsDialog::Index(_) => "Index",
            RefsDialog::MarkEntry(_) => "Mark Index Entry",
            RefsDialog::MarkCitation(_) => "Mark Citation",
            RefsDialog::EditCategory { .. } => "Edit Category",
            RefsDialog::Authorities(_) => "Table of Authorities",
            RefsDialog::Toc(_) => "Table of Contents",
            RefsDialog::TocOptions { .. } => "Table of Contents Options",
            RefsDialog::TocStyles { .. } => "Table of Contents Styles",
            RefsDialog::Figures(_) => "Table of Figures",
            RefsDialog::FiguresOptions { .. } => "Table of Figures Options",
            RefsDialog::UpdateToc { .. } => "Update Table of Contents",
            RefsDialog::Sources { .. } => "Source Manager",
            RefsDialog::Source(f) if f.edit => "Edit Source",
            RefsDialog::Source(_) => "Create Source",
            RefsDialog::PlaceholderName { .. } => "Placeholder Name",
        }
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_edit_citation;
#[cfg(test)]
mod tests_list_formats;
#[cfg(test)]
mod tests_toa_dialog;
