//! Word 2003 XML settings conversion; planning stub awaiting implementation.
use crate::xml::{El, Node};
pub(crate) fn convert(_doc_pr: Option<&El>) -> Vec<Node> {
    Vec::new()
}
#[cfg(test)]
#[path = "tests_wml2003_import_hyphen.rs"]
mod tests;
