//! Review › Compare › Show Source Documents: after Compare or Combine the session keeps the two
//! documents it compared, read-only, so the compared document can show them beside itself
//! (Hide Source Documents, Show Original, Show Revised, Show Both), as in Word.
//!
//! The sources live only in the session: they are never saved with the document.

use std::sync::Arc;

use serde_json::{Value, json};
use wordcraft_doc::{Document, StoryRef};

use crate::{CmdError, CmdResult, Session, p};

/// Which of a compared document's sources show beside it (Word's WdShowSourceDocuments).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SourcesShown {
    /// Hide Source Documents.
    None,
    /// Show Original.
    Original,
    /// Show Revised.
    Revised,
    /// Show Both (the default after a comparison).
    #[default]
    Both,
}

impl SourcesShown {
    /// Every choice, in the order Word's menu lists them.
    pub const ALL: [SourcesShown; 4] = [SourcesShown::None, SourcesShown::Original, SourcesShown::Revised, SourcesShown::Both];

    /// The code commands take and report: `none`, `original`, `revised` or `both`.
    pub fn code(self) -> &'static str {
        match self {
            SourcesShown::None => "none",
            SourcesShown::Original => "original",
            SourcesShown::Revised => "revised",
            SourcesShown::Both => "both",
        }
    }

    /// The choice a code names.
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.code() == code)
    }

    /// Whether the original document shows.
    pub fn original(self) -> bool {
        matches!(self, SourcesShown::Original | SourcesShown::Both)
    }

    /// Whether the revised document shows.
    pub fn revised(self) -> bool {
        matches!(self, SourcesShown::Revised | SourcesShown::Both)
    }
}

/// The two documents a comparison compared, as they were before it.
#[derive(Clone, Debug)]
pub struct CompareSources {
    pub original: Arc<Document>,
    pub revised: Arc<Document>,
    /// The file name the original came from (`Contract v1.docx`), else `Original`.
    pub original_name: String,
    /// The file name the revised document came from, else `Revised`.
    pub revised_name: String,
    /// Page counts, laid out once: the sources never change.
    pub original_pages: usize,
    pub revised_pages: usize,
}

impl CompareSources {
    /// Keep `original` and `revised` and count their pages.
    pub fn new(original: Document, revised: Document, original_name: String, revised_name: String) -> Self {
        let original_pages = page_count(&original);
        let revised_pages = page_count(&revised);
        CompareSources { original: Arc::new(original), revised: Arc::new(revised), original_name, revised_name, original_pages, revised_pages }
    }

    /// The source `which` names (`original` or `revised`), with its name and page count.
    pub fn get(&self, which: &str) -> Option<(&Arc<Document>, &str, usize)> {
        match which {
            "original" => Some((&self.original, &self.original_name, self.original_pages)),
            "revised" => Some((&self.revised, &self.revised_name, self.revised_pages)),
            _ => None,
        }
    }
}

fn page_count(doc: &Document) -> usize {
    let l = wordcraft_layout::layout(doc, &mut wordcraft_layout::LayoutCache::new(), &wordcraft_layout::LayoutOptions::default());
    l.pages.len().max(1)
}

/// The name a source shows under: the file name of `path` (no folder), else `fallback`.
pub(crate) fn source_name(path: Option<&std::path::Path>, fallback: &str) -> String {
    path.and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).filter(|n| !n.is_empty()).unwrap_or_else(|| fallback.to_string())
}

/// `review.showSourceDocuments`: which sources show beside the compared document.
pub(crate) fn show_source_documents(s: &mut Session, v: &Value) -> CmdResult {
    let code = p::str(v, "show").ok_or_else(|| CmdError::Params("`show` (\"none|original|revised|both\") is required".into()))?;
    let show = SourcesShown::from_code(code)
        .ok_or_else(|| CmdError::Params(format!("`show` is \"none\", \"original\", \"revised\" or \"both\", not `{code}`")))?;
    if s.compare_sources.is_none() {
        return Err(CmdError::Failed("Show Source Documents is for a compared or combined document".into()));
    }
    s.sources_shown = show;
    Ok(json!({"show": show.code()}))
}

/// `review.sourceDocuments`: whether the document has sources, which show, and what they are.
pub(crate) fn source_documents(s: &mut Session, _: &Value) -> CmdResult {
    let show = s.sources_shown.code();
    let Some(src) = &s.compare_sources else {
        return Ok(json!({"available": false, "show": show}));
    };
    let one = |doc: &Document, name: &str, pages: usize| json!({"name": name, "pages": pages, "text": doc.plain_text(StoryRef::Body)});
    Ok(json!({
        "available": true,
        "show": show,
        "original": one(&src.original, &src.original_name, src.original_pages),
        "revised": one(&src.revised, &src.revised_name, src.revised_pages),
    }))
}

impl Session {
    /// A PNG of page `page` of the compared document's `which` source ("original" or
    /// "revised") at `scale` px/pt (Review › Compare › Show Source Documents).
    pub fn source_document_png(&self, which: &str, page: usize, scale: f32) -> Result<Vec<u8>, String> {
        let src = self.compare_sources.as_ref().ok_or("this document is not a compared or combined document")?;
        let (doc, _, pages) = src.get(which).ok_or_else(|| format!("no source document `{which}` (original or revised)"))?;
        if !(scale.is_finite() && scale > 0.0 && scale <= 8.0) {
            return Err(format!("scale {scale} is outside 0–8 px/pt"));
        }
        if page >= pages {
            return Err(format!("no page {}", page + 1));
        }
        crate::io_ext::render_png(doc, page, scale, &crate::io::ExportOptions::default())
    }
}
