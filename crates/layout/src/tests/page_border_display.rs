//! `w:pgBorders/@w:display` (ECMA-376 §17.6.10) values other than `firstPage` and `notFirstPage`
//! leave a section's page borders on every page.

use crate::*;
use wordcraft_doc::props::{Border, Borders};

/// #3076: a value the schema doesn't name (`w:display="bogus"`) is read as `allPages`, so the
/// borders stay on every page instead of vanishing.
#[test]
fn an_unknown_display_draws_page_borders_on_every_page() {
    let mut d = Document::from_text(&"Body line\n".repeat(90));
    d.last_section.page_borders = Some(Borders::box_(Border::single(1.0)));
    d.last_section.page_borders_display = Some("bogus".into());
    let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
    assert!(l.pages.len() >= 3, "{}", l.pages.len());
    for (i, p) in l.pages.iter().enumerate() {
        let rules = p.items.iter().filter(|it| matches!(it, Placed::Rule { .. })).count();
        assert!(rules >= 4 && p.borders >= 4, "page {i}: {rules} rules, {} borders", p.borders);
    }
}
