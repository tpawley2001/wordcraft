use super::{Archival, NumeralMode, WriteError, imposition};

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum PdfError {
    #[error("the document has no pages to export")]
    NoPages,
    #[error("page {0} does not exist")]
    BadPage(usize),
    #[error("PDF writing failed: {0}")]
    Write(String),
    /// The document can't be written in the requested PDF/A conformance level (why, readably).
    #[error("{0}")]
    Conformance(String),
}

/// A PDF/A conformance level (ISO 19005). Level A (2a, 3a) is not offered: it requires a complete
/// logical structure (lists, tables, reading order) beyond the best-effort tagging written here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PdfA {
    /// PDF/A-2b (ISO 19005-2, basic): the visual appearance is preserved.
    A2b,
    /// PDF/A-2u: 2b, and every glyph maps to Unicode text.
    A2u,
    /// PDF/A-3b (ISO 19005-3, basic): as 2b, with embedded files allowed (none are written).
    A3b,
}

impl PdfA {
    /// Every level, in the order they are listed to people.
    pub const ALL: [PdfA; 3] = [PdfA::A2b, PdfA::A2u, PdfA::A3b];

    /// The short id used by commands and the CLI: `2b`, `2u`, `3b`.
    pub fn id(self) -> &'static str {
        match self {
            PdfA::A2b => "2b",
            PdfA::A2u => "2u",
            PdfA::A3b => "3b",
        }
    }

    /// The display name: `PDF/A-2b`…
    pub fn name(self) -> &'static str {
        match self {
            PdfA::A2b => "PDF/A-2b",
            PdfA::A2u => "PDF/A-2u",
            PdfA::A3b => "PDF/A-3b",
        }
    }

    /// Parse `2b`, `A-2b`, `PDF/A-2b`… (any case, surrounding spaces ignored).
    pub fn parse(s: &str) -> Option<PdfA> {
        let s = s.trim().to_ascii_lowercase();
        let s = s.strip_prefix("pdf/a").or_else(|| s.strip_prefix("pdfa")).or_else(|| s.strip_prefix('a')).unwrap_or(&s);
        let s = s.strip_prefix('-').unwrap_or(s);
        PdfA::ALL.into_iter().find(|level| level.id() == s)
    }

    pub(crate) fn archival(self) -> Archival {
        match self {
            PdfA::A2b => Archival::A2_B,
            PdfA::A2u => Archival::A2_U,
            PdfA::A3b => Archival::A3_B,
        }
    }
}

impl From<WriteError> for PdfError {
    fn from(error: WriteError) -> Self {
        Self::Write(error.to_string())
    }
}

/// Export options.
#[derive(Clone, Debug)]
pub struct PdfOptions {
    /// Physical sheet layout used only by printing.
    pub imposition: imposition::Imposition,
    /// Repeat complete sheet plans (padding never spills into another copy).
    pub sheet_copies: u32,
    /// Collate physical sheet sides when repeating a print job.
    pub sheet_collate: bool,
    /// Pages to export (0-based layout page indexes, in output order); `None` = all.
    pub pages: Option<Vec<usize>>,
    /// Title / author overrides (default: the document properties).
    pub title: Option<String>,
    pub author: Option<String>,
    /// Write a structure tree (tagged PDF, best effort).
    pub tagged: bool,
    /// Show tracked changes as markup (coloured, underlined / struck through).
    pub include_markup: bool,
    /// Without markup, the text before the changes (Display for Review › Original): tracked
    /// deletions as plain text, insertions left out. Off: the final text.
    pub original: bool,
    /// Print Markup's comments: each page is scaled down to make room on its right for the
    /// comments in balloons joined to their anchors (Word's "Document showing markup").
    pub comments: bool,
    /// Compress content streams.
    pub compress: bool,
    /// Write hyperlinks and in-document links as link annotations. A print job leaves them out:
    /// they print nothing, and a printer driver can't fit a page with annotations to the paper
    /// (#4734).
    pub links: bool,
    /// Print on this paper (width, height in points) instead of each page's own size: the page
    /// is scaled to fit and centred, the paper turned to the page's orientation (Scale to paper
    /// size, #2108). `None` keeps the document's page sizes.
    pub paper: Option<(f32, f32)>,
    /// Print-only source/target paper pair, matched within 2 pt in either orientation.
    /// Explicit `paper` takes precedence. Other page sizes retain their own dimensions.
    pub paper_substitution: Option<((f32, f32), (f32, f32))>,
    /// How [`export`] shows digits (the Numeral setting; callers resolve `System`, see
    /// [`NumeralMode::resolve`]). [`export_layout`] keeps the layout it is given.
    pub numeral: NumeralMode,
    /// How tracked changes are marked (Track Changes Options): the insertion and deletion marks
    /// and colours the screen shows (#5232). Default: marks as on screen, colours by author.
    pub revisions: wordcraft_layout::display::MarkupOptions,
    /// Draw only what was filled into the legacy form fields, where the full page has it (Print
    /// only the data from a form, `w:printFormsData`): no other text, page colour, watermark,
    /// borders, shading or pictures. Print jobs only. Applies to the document's own pages: the
    /// appendix of [`crate::export_layout_with_appendix`] is drawn in full.
    pub forms_data_only: bool,
    /// Draw the page background (page colour and page picture). Print jobs follow File › Options ›
    /// Display › Print background colors and images; export keeps it on (the default).
    pub background: bool,
    /// Draw shapes, text boxes, WordArt and drawing canvases (File › Options › Display › Print
    /// drawings created in Word). On by default.
    pub drawings: bool,
    /// Draw text highlight. Print jobs follow File › Options › Display › Show highlighter marks;
    /// export keeps it on (the default).
    pub highlight: bool,
    /// What [`export`] shows for a page reference to a bookmark the document doesn't have, in the
    /// interface language (`None`: Word's English "Error! Bookmark not defined."). [`export_layout`]
    /// keeps the layout it is given.
    pub bookmark_error: Option<std::sync::Arc<str>>,
    /// Write PDF/A (validated by krilla); `None` = plain PDF 1.7.
    pub pdfa: Option<PdfA>,
}

/// How many characters of the watermark text the PDF draws.
pub const WATERMARK_MAX_CHARS: usize = 200;

impl PdfOptions {
    /// What a page shows when drawn into the PDF: no marks or dimming, tracked changes as markup
    /// only with `include_markup`. The one place that says so; strict export (#6005) checks the
    /// same display list.
    pub fn display_options(&self) -> wordcraft_layout::display::DisplayOptions {
        wordcraft_layout::display::DisplayOptions {
            marks: false,
            dim_header: false,
            dim_body: false,
            markup: self.include_markup,
            original: self.shows_original(),
            placeholders: false,
            revisions: self.revisions.clone(),
            forms_data_only: self.forms_data_only,
            hide_drawings: !self.drawings,
            hide_highlight: !self.highlight,
            ..Default::default()
        }
    }

    /// Whether the pages show the text before the changes: [`Self::original`] without markup.
    pub fn shows_original(&self) -> bool {
        self.original && !self.include_markup
    }

    /// How [`crate::export`] lays a document out for these options. Page references in the body
    /// show their bookmarks' pages, as Word's export fills them in.
    pub fn layout_options(&self) -> wordcraft_layout::LayoutOptions {
        wordcraft_layout::LayoutOptions {
            hide_deleted: !self.include_markup && !self.original,
            hide_inserted: self.shows_original(),
            hide_marked: self.revisions.hidden_deletions(),
            comment_balloons: self.comments,
            numeral: self.numeral,
            output_page_refs: true,
            bookmark_error: self.bookmark_error.clone(),
            ..Default::default()
        }
    }
}

impl Default for PdfOptions {
    /// Keep ordinary document export unchanged unless a print layout is requested.
    fn default() -> Self {
        PdfOptions {
            imposition: Default::default(),
            sheet_copies: 1,
            sheet_collate: true,
            pages: None,
            title: None,
            author: None,
            tagged: true,
            include_markup: false,
            original: false,
            comments: false,
            compress: true,
            links: true,
            paper: None,
            paper_substitution: None,
            numeral: NumeralMode::Arabic,
            revisions: wordcraft_layout::display::MarkupOptions::default(),
            forms_data_only: false,
            background: true,
            drawings: true,
            highlight: true,
            bookmark_error: None,
            pdfa: None,
        }
    }
}
