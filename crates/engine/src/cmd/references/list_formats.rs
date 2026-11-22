//! The Formats list of the Table of Contents, Table of Figures, Index and Table of Authorities
//! dialogs. "From template" leaves the entry styles as the document has them; a named format
//! rewrites them (from their built-in definition) when the list is inserted, in the same undo
//! step. The field code does not record the format, so updating a list never reapplies one.
//!
//! The lists and their order follow Word's (Microsoft's `WdTocFormat`, `WdTofFormat`,
//! `WdIndexFormat` and `WdToaFormat`). The look of each named format is unverified: no Microsoft
//! page states it. Every definition is in [`STYLES`] and [`FORMATS`], so a measurement against
//! Word edits only these tables.

use std::sync::Arc;

use serde_json::Value;
use wordcraft_doc::props::{Align, Border, Borders, CharProps, ParaProps, Rgb};
use wordcraft_doc::{Style, StyleKind, StyleSheet};

use crate::{CmdError, CmdResult, Session, p};

/// Which References list a format is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListKind {
    Toc,
    Figures,
    Index,
    Authorities,
}

/// What picking a format sets in its dialog besides the styles; `None` leaves the box alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FormatOptions {
    /// The tab leader: `dot` or `none`.
    pub leader: Option<&'static str>,
    /// Page numbers at the right margin.
    pub right_align: Option<bool>,
    /// Letter headings (index).
    pub headings: Option<bool>,
}

const fn opts(leader: &'static str) -> FormatOptions {
    FormatOptions { leader: Some(leader), right_align: None, headings: None }
}

const KEEP: FormatOptions = FormatOptions { leader: None, right_align: None, headings: None };

/// The formats each list offers, in the dialog's order (after "template", From template), with
/// the dialog options they set.
const FORMATS: &[(ListKind, &[(&str, FormatOptions)])] = &[
    (
        ListKind::Toc,
        &[
            ("classic", opts("dot")),
            ("distinctive", opts("none")),
            ("fancy", opts("dot")),
            ("modern", opts("none")),
            ("formal", opts("dot")),
            ("simple", opts("none")),
        ],
    ),
    (
        ListKind::Figures,
        &[
            ("classic", opts("dot")),
            ("distinctive", opts("none")),
            ("centered", FormatOptions { leader: Some("none"), right_align: Some(false), headings: None }),
            ("formal", opts("dot")),
            ("simple", opts("none")),
        ],
    ),
    (
        ListKind::Index,
        &[
            ("classic", KEEP),
            ("fancy", KEEP),
            ("modern", KEEP),
            ("bulleted", KEEP),
            ("formal", FormatOptions { leader: Some("dot"), right_align: Some(true), headings: None }),
            ("simple", FormatOptions { leader: None, right_align: None, headings: Some(false) }),
        ],
    ),
    (ListKind::Authorities, &[("classic", opts("dot")), ("distinctive", opts("dot")), ("formal", opts("dot")), ("simple", opts("none"))]),
];

/// One style change: the style id (`TOC1`; `TOC3+` means levels 3 to 9) and what the format
/// sets on top of its built-in definition.
struct Look {
    style: &'static str,
    chr: fn() -> CharProps,
    para: fn() -> ParaProps,
}

fn plain() -> CharProps {
    CharProps::default()
}
fn none() -> ParaProps {
    ParaProps::default()
}
fn bold() -> CharProps {
    CharProps { bold: Some(true), bold_cs: Some(true), ..Default::default() }
}
fn italic() -> CharProps {
    CharProps { italic: Some(true), italic_cs: Some(true), ..Default::default() }
}
fn bold_italic() -> CharProps {
    CharProps { italic: Some(true), italic_cs: Some(true), ..bold() }
}
fn small_caps() -> CharProps {
    CharProps { small_caps: Some(true), ..Default::default() }
}
fn bold_caps() -> CharProps {
    CharProps { caps: Some(true), ..bold() }
}
fn bold_small_caps() -> CharProps {
    CharProps { small_caps: Some(true), ..bold() }
}
fn bold_12() -> CharProps {
    CharProps { size: Some(12.0), size_cs: Some(12.0), ..bold() }
}
fn bold_14() -> CharProps {
    CharProps { size: Some(14.0), size_cs: Some(14.0), ..bold() }
}
fn not_bold() -> CharProps {
    CharProps { bold: Some(false), bold_cs: Some(false), ..Default::default() }
}
fn before_12() -> ParaProps {
    ParaProps { space_before: Some(12.0), ..Default::default() }
}
fn before_6_rule_below() -> ParaProps {
    ParaProps { space_before: Some(6.0), borders: Some(Borders { bottom: Some(Border::single(0.5)), ..Default::default() }), ..Default::default() }
}
fn rule_above() -> ParaProps {
    ParaProps { borders: Some(Borders { top: Some(Border::single(0.5)), ..Default::default() }), ..Default::default() }
}
fn centered() -> ParaProps {
    ParaProps { align: Some(Align::Center), ..Default::default() }
}
fn centered_before_12() -> ParaProps {
    ParaProps { align: Some(Align::Center), ..before_12() }
}
fn boxed_shaded() -> ParaProps {
    // Light grey, 15 %.
    ParaProps { shading: Some(Rgb(0xD9, 0xD9, 0xD9)), borders: Some(Borders::all(Border::single(0.5))), ..Default::default() }
}

const fn look(style: &'static str, chr: fn() -> CharProps, para: fn() -> ParaProps) -> Look {
    Look { style, chr, para }
}

/// The styles each named format rewrites and how. A style a format of its list doesn't name
/// goes back to its built-in definition.
const STYLES: &[(ListKind, &str, &[Look])] = &[
    (ListKind::Toc, "classic", &[look("TOC1", bold_caps, before_12), look("TOC2", small_caps, none), look("TOC3+", italic, none)]),
    (ListKind::Toc, "distinctive", &[look("TOC1", bold_12, before_12), look("TOC2", bold, none)]),
    (ListKind::Toc, "fancy", &[look("TOC1", bold_italic, before_12), look("TOC2", italic, none)]),
    (ListKind::Toc, "modern", &[look("TOC1", bold, before_6_rule_below)]),
    (ListKind::Toc, "formal", &[]),
    (ListKind::Toc, "simple", &[]),
    (ListKind::Figures, "classic", &[look("TableofFigures", small_caps, none)]),
    (ListKind::Figures, "distinctive", &[look("TableofFigures", bold, none)]),
    (ListKind::Figures, "centered", &[look("TableofFigures", plain, centered)]),
    (ListKind::Figures, "formal", &[]),
    (ListKind::Figures, "simple", &[]),
    (ListKind::Index, "classic", &[look("IndexHeading", bold, centered_before_12)]),
    (ListKind::Index, "fancy", &[look("IndexHeading", bold, boxed_shaded)]),
    (ListKind::Index, "modern", &[look("IndexHeading", bold, rule_above)]),
    (ListKind::Index, "bulleted", &[look("IndexHeading", bold_14, none)]),
    (ListKind::Index, "formal", &[look("IndexHeading", bold, none)]),
    (ListKind::Index, "simple", &[]),
    (ListKind::Authorities, "classic", &[look("TOAHeading", bold_small_caps, none)]),
    (ListKind::Authorities, "distinctive", &[look("TOAHeading", bold_12, none)]),
    (ListKind::Authorities, "formal", &[look("TOAHeading", bold_caps, none)]),
    (ListKind::Authorities, "simple", &[look("TOAHeading", not_bold, none)]),
];

/// The styles a list's formats rewrite.
fn rewritten(kind: ListKind) -> Vec<String> {
    match kind {
        ListKind::Toc => (1..=9).map(|n| format!("TOC{n}")).collect(),
        ListKind::Figures => vec!["TableofFigures".into()],
        ListKind::Index => vec!["IndexHeading".into()],
        ListKind::Authorities => vec!["TOAHeading".into()],
    }
}

/// The built-in definition of a style a format rewrites: the document's built-in style sheet,
/// or Word's definition for the list styles it doesn't hold.
fn built_in(id: &str) -> Option<Style> {
    if let Some(st) = StyleSheet::builtin().get(id) {
        return Some(st.clone());
    }
    let (name, chr, para) = match id {
        "TableofFigures" => ("Table of Figures", CharProps::default(), ParaProps::default()),
        "IndexHeading" => ("Index Heading", CharProps::default(), ParaProps::default()),
        // As Insert Table of Authorities adds it: bold, 12 pt, 6 pt before.
        "TOAHeading" => (
            "TOA Heading",
            CharProps { bold: Some(true), size: Some(12.0), ..Default::default() },
            ParaProps { space_before: Some(6.0), ..Default::default() },
        ),
        _ => return None,
    };
    Some(Style {
        id: id.into(),
        name: name.into(),
        kind: StyleKind::Paragraph,
        based_on: Some("Normal".into()),
        next: Some("Normal".into()),
        chr,
        para,
        ..Default::default()
    })
}

/// The named formats `kind` offers, in the dialog's order, with what each sets in the dialog.
pub fn formats(kind: ListKind) -> &'static [(&'static str, FormatOptions)] {
    FORMATS.iter().find(|(k, _)| *k == kind).map_or(&[], |(_, f)| *f)
}

/// What picking format `name` sets in `kind`'s dialog (`None` for "template" or an unknown name).
pub fn format_options(kind: ListKind, name: &str) -> Option<FormatOptions> {
    formats(kind).iter().find(|(n, _)| *n == name).map(|(_, o)| *o)
}

/// Rewrites the entry styles of `kind` for format `name`; "template" changes nothing.
pub fn apply_list_format(s: &mut Session, kind: ListKind, name: &str) -> Result<(), CmdError> {
    if name == "template" {
        return Ok(());
    }
    let Some((_, _, looks)) = STYLES.iter().find(|(k, n, _)| *k == kind && *n == name) else {
        return Err(bad_format(kind, name));
    };
    let sheet = Arc::make_mut(&mut s.doc.styles);
    for id in rewritten(kind) {
        let Some(base) = built_in(&id) else { continue };
        // Keep the document's name, links and visibility; the formatting is the format's.
        let mut st = sheet.get(&id).cloned().unwrap_or_else(|| base.clone());
        (st.chr, st.para) = formatted(&base, looks);
        st.based_on = base.based_on.clone();
        sheet.upsert(st);
    }
    s.touch();
    Ok(())
}

/// A built-in style's formatting with a format's changes on top.
fn formatted(base: &Style, looks: &[Look]) -> (CharProps, ParaProps) {
    let level = base.id.strip_prefix("TOC").and_then(|n| n.parse::<u8>().ok());
    let (mut chr, mut para) = (base.chr.clone(), base.para.clone());
    for l in looks.iter().filter(|l| l.style == base.id || (l.style == "TOC3+" && level.is_some_and(|n| n >= 3))) {
        chr.overlay(&(l.chr)());
        para.overlay(&(l.para)());
    }
    (chr, para)
}

/// The formatting style `id` gets from named format `name` of `kind` (for a dialog's preview);
/// `None` for "template", an unknown format or a style the list's formats don't rewrite.
pub fn format_style(kind: ListKind, name: &str, id: &str) -> Option<(CharProps, ParaProps)> {
    let (_, _, looks) = STYLES.iter().find(|(k, n, _)| *k == kind && *n == name)?;
    if !rewritten(kind).iter().any(|r| r == id) {
        return None;
    }
    Some(formatted(&built_in(id)?, looks))
}

fn bad_format(kind: ListKind, name: &str) -> CmdError {
    let names: Vec<&str> = std::iter::once("template").chain(formats(kind).iter().map(|(n, _)| *n)).collect();
    CmdError::Params(format!("unknown format `{name}`; use one of {}", names.join(", ")))
}

/// Runs a list's insert command with its `format` parameter: an unknown name is refused before
/// anything changes; a named format fills in the leader and boxes the call leaves out, and
/// rewrites the entry styles before the list is built, so its entries are laid out in them.
pub(crate) fn with_format(s: &mut Session, v: &Value, kind: ListKind, insert: fn(&mut Session, &Value) -> CmdResult) -> CmdResult {
    let name = p::str(v, "format").unwrap_or("template");
    if name == "template" {
        return insert(s, v);
    }
    let o = format_options(kind, name).ok_or_else(|| bad_format(kind, name))?;
    let mut v = v.clone();
    if let Some(m) = v.as_object_mut() {
        if let Some(l) = o.leader {
            m.entry("tabLeader").or_insert_with(|| l.into());
        }
        if let Some(r) = o.right_align {
            m.entry("rightAlign").or_insert_with(|| r.into());
        }
        if let Some(h) = o.headings {
            m.entry("headings").or_insert_with(|| h.into());
        }
    }
    apply_list_format(s, kind, name)?;
    insert(s, &v)
}
