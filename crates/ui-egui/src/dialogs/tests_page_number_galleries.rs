//! Create New Building Block offers Word's page-number galleries (ST_DocPartGallery, ECMA-376
//! §17.18.15): Insert › Page Number › … › Save Selection as Page Number opens it on one of them.

use super::GALLERIES;

fn label(g: &str) -> Option<&'static str> {
    GALLERIES.iter().find(|(v, _)| *v == g).map(|(_, l)| *l)
}

#[test]
fn the_page_number_galleries_have_words_names() {
    for (g, name) in [
        ("pgNum", "Page Numbers"),
        ("pgNumT", "Page Numbers (Top of Page)"),
        ("pgNumB", "Page Numbers (Bottom of Page)"),
        ("pgNumMargins", "Page Numbers (Margins)"),
    ] {
        assert_eq!(label(g), Some(name), "{g}");
    }
}

#[test]
fn the_other_galleries_are_kept() {
    for g in ["docParts", "autoTxt", "bib", "coverPg", "eq", "ftrs", "hdrs", "tbls", "txtBox", "watermarks"] {
        assert!(label(g).is_some(), "{g} kept");
    }
}
