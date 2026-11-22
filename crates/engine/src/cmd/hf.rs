//! Header & Footer tab: which section's header or footer the caret is in, moving between
//! sections' headers and footers, linking a section's header to the previous one, and the
//! distances from the page edge.

use serde_json::{Value, json};
use wordcraft_doc::section::HeaderSet;
use wordcraft_doc::{Document, PartKind, StoryRef};

use super::page::{hf_section_of_focus, section_index_of_focus};
use super::sel_result;
use crate::{CmdError, CmdResult, CommandSpec, Selection, Session, p};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("hf.next", "Next Section", "Header & Footer › Navigation", |s, _| go(s, true)).pure(),
        CommandSpec::new("hf.previous", "Previous Section", "Header & Footer › Navigation", |s, _| go(s, false)).pure(),
        CommandSpec::new("hf.position", "Header/Footer Position", "Header & Footer › Position", position).params(
            r#"{"header"?: pt (Header from Top: the page's top edge to the header), "footer"?: pt (Footer from Bottom: the bottom edge to the footer)} — each clamped to half the page height, for the section of the header or footer the caret is in (the caret's section in the body); returns both"#,
        ),
        CommandSpec::new("layout.linkToPrevious", "Link to Previous", "Header & Footer › Navigation", link_to_previous)
            .key(super::non_mac("Alt+Shift+R"))
            .params(r#"{"value"?: bool (true: the header or footer the caret is in shows the previous section's; false: it gets its own copy; without a value it toggles), "footer"?: bool (in the body: the caret's section's footer instead of its header)}"#),
    ]
}

/// Which section's header or footer the caret is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HfAt {
    /// Index in `Document::sections()`.
    pub section: usize,
    pub header: bool,
}

fn holds(set: &HeaderSet, id: u32) -> bool {
    [set.default, set.first, set.even].contains(&Some(id))
}

/// The section and kind of the header or footer the caret is in. A part shown by several linked
/// sections belongs to the one whose page is being edited.
pub fn hf_at(s: &mut Session) -> Option<HfAt> {
    if !s.in_header_footer() {
        return None;
    }
    let StoryRef::Part(id) = s.sel.focus.story else { return None };
    let header = s.doc.parts.get(&id).is_some_and(|p| p.kind == PartKind::Header);
    Some(HfAt { section: hf_section_of_focus(s), header })
}

/// Whether the header (or footer) the caret is in is linked to the previous section's.
pub fn linked_to_previous(s: &mut Session) -> bool {
    hf_at(s).is_some_and(|at| linked(&s.doc, at))
}

fn linked(doc: &Document, at: HfAt) -> bool {
    doc.sections().get(at.section).is_some_and(|(_, sp)| (if at.header { sp.headers } else { sp.footers }).default.is_none())
}

/// What section `section` shows: its own header (or footer) parts, with those it leaves out taken
/// from the sections before it, as the layout does.
fn effective(doc: &Document, section: usize, header: bool) -> HeaderSet {
    let sections = doc.sections();
    let mut set = HeaderSet::default();
    for (_, sp) in sections.iter().take(section.saturating_add(1)).rev() {
        let own = if header { sp.headers } else { sp.footers };
        set.default = set.default.or(own.default);
        set.first = set.first.or(own.first);
        set.even = set.even.or(own.even);
    }
    let live = |id: Option<u32>| id.filter(|id| doc.parts.contains_key(id));
    HeaderSet { default: live(set.default), first: live(set.first), even: live(set.even) }
}

/// Puts the caret at the end of header or footer `id`, on the first page of section `section`.
fn enter(s: &mut Session, id: u32, section: usize) -> CmdResult {
    s.touch();
    // Laid out again, so which page shows this part (and so which section it is for) is current.
    if let Some(page) = s.layout().pages.iter().position(|pg| pg.section == section) {
        s.page_hint = page;
    }
    s.sel = Selection::caret(s.doc.end_of(StoryRef::Part(id)));
    Ok(json!({"story": id, "section": section}))
}

/// The header (or footer) of the next / previous section that differs from this one's.
fn go(s: &mut Session, forward: bool) -> CmdResult {
    let not_in = || CmdError::Disabled("the caret is not in a header or footer".into());
    let at = hf_at(s).ok_or_else(not_in)?;
    let StoryRef::Part(cur) = s.sel.focus.story else { return Err(not_in()) };
    let n = s.doc.sections().len();
    let order: Vec<usize> = if forward { (at.section.saturating_add(1)..n).collect() } else { (0..at.section).rev().collect() };
    let found = order.into_iter().find_map(|j| effective(&s.doc, j, at.header).default.filter(|id| *id != cur).map(|id| (j, id)));
    match found {
        Some((j, id)) => enter(s, id, j),
        None => Err(CmdError::Failed(format!(
            "no {} section with another {}",
            if forward { "next" } else { "previous" },
            if at.header { "header" } else { "footer" }
        ))),
    }
}

fn position(s: &mut Session, v: &Value) -> CmdResult {
    let end = super::page::section_end_of_focus(s);
    let sec = s.doc.section_mut(end);
    let max = (sec.page_h / 2.0).max(0.0);
    if let Some(x) = p::f32(v, "header") {
        sec.header = x.clamp(0.0, max);
    }
    if let Some(x) = p::f32(v, "footer") {
        sec.footer = x.clamp(0.0, max);
    }
    let out = json!({"header": sec.header, "footer": sec.footer});
    s.touch();
    Ok(out)
}

fn link_to_previous(s: &mut Session, v: &Value) -> CmdResult {
    // From the body it is the caret's section, header or (with `footer`) footer.
    let at = match hf_at(s) {
        Some(at) => at,
        None => HfAt { section: section_index_of_focus(s), header: !p::bool(v, "footer").unwrap_or(false) },
    };
    if at.section == 0 {
        return Err(CmdError::Disabled("the first section has nothing to link to".into()));
    }
    let end = s.doc.sections().get(at.section).map(|(end, _)| *end).ok_or_else(|| CmdError::Failed("no such section".into()))?;
    let was = linked(&s.doc, at);
    let want = p::bool(v, "value").unwrap_or(!was);
    if want == was {
        return sel_result(s);
    }
    let in_hf = s.in_header_footer();
    let kind = if at.header { PartKind::Header } else { PartKind::Footer };
    if want {
        // Its own parts go; the section shows the previous one's.
        let sec = s.doc.section_mut(end);
        let set = if at.header { &mut sec.headers } else { &mut sec.footers };
        let old = std::mem::take(set);
        for id in [old.default, old.first, old.even].into_iter().flatten() {
            if !s.doc.sections().iter().any(|(_, sp)| holds(&sp.headers, id) || holds(&sp.footers, id)) {
                s.doc.parts.remove(&id);
            }
        }
        s.touch();
        return match effective(&s.doc, at.section, at.header).default {
            Some(id) if in_hf => enter(s, id, at.section),
            _ => sel_result(s),
        };
    }
    // Its own copy of what it showed, so editing it leaves the previous section alone.
    let inherited = effective(&s.doc, at.section, at.header);
    let mut copies = HeaderSet::default();
    for (slot, from) in [(&mut copies.default, inherited.default), (&mut copies.first, inherited.first), (&mut copies.even, inherited.even)] {
        let Some(blocks) = from.and_then(|id| s.doc.parts.get(&id)).map(|part| part.blocks.clone()) else { continue };
        *slot = Some(s.doc.try_add_part(kind, blocks).map_err(|e| CmdError::Failed(e.to_string()))?);
    }
    let sec = s.doc.section_mut(end);
    let set = if at.header { &mut sec.headers } else { &mut sec.footers };
    set.default = set.default.or(copies.default);
    set.first = set.first.or(copies.first);
    set.even = set.even.or(copies.even);
    s.touch();
    match copies.default {
        Some(id) if in_hf => enter(s, id, at.section),
        _ => sel_result(s),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wordcraft_doc::Document;

    /// Two sections of one page each, a header on the first (the second links to it).
    fn two_sections() -> (Session, u32) {
        let mut s = Session::new(Document::new());
        s.run("text.insert", &json!({"text": "One"})).unwrap();
        s.run("layout.break", &json!({"kind": "nextPage"})).unwrap();
        s.run("text.insert", &json!({"text": "Two"})).unwrap();
        assert_eq!(s.layout().pages.len(), 2);
        let id = s.run("insert.editHeader", &json!({"page": 0})).unwrap()["story"].as_u64().unwrap() as u32;
        s.run("text.insert", &json!({"text": "Intro"})).unwrap();
        assert_eq!(s.doc.sections().len(), 2);
        (s, id)
    }

    fn header_text(s: &Session, id: u32) -> String {
        s.doc.plain_text(StoryRef::Part(id))
    }

    #[test]
    fn navigation_needs_a_header_or_footer() {
        let (mut s, _) = two_sections();
        assert!(hf_at(&mut s).is_some());
        s.run("insert.closeHeader", &json!({})).unwrap();
        assert!(hf_at(&mut s).is_none());
        assert!(s.run("hf.next", &json!({})).is_err(), "no header, no navigation");
    }

    #[test]
    fn link_to_previous_unlinks_into_a_copy_and_links_back() {
        let (mut s, first) = two_sections();
        let parts = s.doc.parts.len();
        s.run("insert.editHeader", &json!({"page": 1})).unwrap();
        assert_eq!(hf_at(&mut s), Some(HfAt { section: 1, header: true }));
        assert!(linked_to_previous(&mut s));
        s.run("layout.linkToPrevious", &json!({"value": false})).unwrap();
        assert!(!linked_to_previous(&mut s));
        let StoryRef::Part(copy) = s.sel.focus.story else { panic!("the caret moves into the copy") };
        assert_ne!(copy, first);
        assert_eq!(header_text(&s, copy), "Intro");
        s.run("text.insert", &json!({"text": " two"})).unwrap();
        assert_eq!(header_text(&s, first), "Intro", "the previous section's header is untouched");
        assert_eq!(s.layout().pages[1].header_story, Some(copy));
        // Back: the copy goes, the section shows the first header again.
        s.run("layout.linkToPrevious", &json!({})).unwrap();
        assert!(linked_to_previous(&mut s));
        assert_eq!(s.sel.focus.story, StoryRef::Part(first));
        assert_eq!(s.doc.parts.len(), parts);
        assert_eq!(s.layout().pages[1].header_story, Some(first));
        // One undo step each.
        s.run("edit.undo", &json!({})).unwrap();
        assert!(s.doc.parts.contains_key(&copy));
    }

    #[test]
    fn the_first_section_has_nothing_to_link_to() {
        let (mut s, _) = two_sections();
        s.run("insert.editHeader", &json!({"page": 0})).unwrap();
        assert!(s.run("layout.linkToPrevious", &json!({"value": true})).is_err());
    }

    #[test]
    fn next_and_previous_move_between_the_sections_own_headers() {
        let (mut s, first) = two_sections();
        s.run("insert.editHeader", &json!({"page": 1})).unwrap();
        s.run("layout.linkToPrevious", &json!({"value": false})).unwrap();
        let StoryRef::Part(copy) = s.sel.focus.story else { panic!("in the copy") };
        s.run("hf.previous", &json!({})).unwrap();
        assert_eq!(s.sel.focus.story, StoryRef::Part(first));
        assert_eq!(hf_at(&mut s).map(|a| a.section), Some(0));
        assert!(s.run("hf.previous", &json!({})).is_err(), "nothing before the first section");
        s.run("hf.next", &json!({})).unwrap();
        assert_eq!(s.sel.focus.story, StoryRef::Part(copy));
        assert_eq!(hf_at(&mut s).map(|a| a.section), Some(1));
        assert!(s.run("hf.next", &json!({})).is_err(), "nothing after the last section");
    }

    #[test]
    fn position_is_clamped_to_the_page() {
        let (mut s, _) = two_sections();
        let r = s.run("hf.position", &json!({"header": 36.0, "footer": 1.0e9})).unwrap();
        assert_eq!(r["header"].as_f64(), Some(36.0));
        let half = f64::from(s.doc.last_section.page_h) / 2.0;
        assert!(r["footer"].as_f64().is_some_and(|f| f <= half));
        let r = s.run("hf.position", &json!({"header": -5.0, "footer": "junk"})).unwrap();
        assert!(r["header"].as_f64().is_some_and(|h| h >= 0.0));
    }

    /// Different First Page and the other page-setup commands from a header shared by linked
    /// sections change the section whose page is being edited.
    #[test]
    fn page_setup_from_a_linked_header_acts_on_its_page_section() {
        let (mut s, _) = two_sections();
        s.run("insert.editHeader", &json!({"page": 1})).unwrap();
        s.run("layout.differentFirstPage", &json!({})).unwrap();
        let firsts: Vec<bool> = s.doc.sections().iter().map(|(_, sp)| sp.title_page).collect();
        assert_eq!(firsts, vec![false, true]);
    }
}
