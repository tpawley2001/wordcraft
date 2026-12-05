//! References: citations and bibliography (APA, MLA, Chicago, IEEE, Harvard, ISO 690, Turabian,
//! GB/T 7714, GOST, SIST02), source manager, index, table of figures, cross-references, table
//! of authorities, footnote options.

use serde_json::{Value, json};
use wordcraft_doc::collate::{SortKey, heading_letter, sort_key};
use wordcraft_doc::para::InlineObject;
use wordcraft_doc::props::{CharProps, TabAlign, TabLeader, TabStop};
use wordcraft_doc::{Block, Document, Paragraph, Path, Pos, Source, StoryRef};

use super::references::FieldCode;
use super::{delete_selection, sel_result};
use crate::{CmdError, CmdResult, CommandSpec, Selection, Session, p};

mod authorities;
mod cross_refs;
mod generated;
mod render;
mod sources;
mod styles;

use authorities::{categories, edit_category, insert_authorities, mark_citation, next_citation};
use cross_refs::cross_ref;
pub(crate) use cross_refs::leading_breaks;
pub use cross_refs::{caption_labels, ref_targets};
#[cfg(test)]
use generated::ENTRY_STYLE;
pub(crate) use generated::generated_list;
use generated::table_of_figures;
pub use generated::{figures_instr, update_generated};
pub(super) use generated::{is_list_entry, wrapped_list};
pub use render::{Suppress, cite, cite_with, entry};
use sources::{citation, citation_info, edit_citation, sources};
pub use sources::{next_placeholder_tag, update_citations};
pub use styles::{Cite, CiteStyle, Name, Names, Order, STYLES, find_style, style};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("references.sources", "Manage Sources", "References › Citations & Bibliography", sources)
            .params(r#"{"add"?: Source, "remove"?: tag, "import"?: path (a Word bibliography file, `b:Sources` / `Sources.xml`)} → list"#),
        CommandSpec::new("references.citation", "Insert Citation", "References › Citations & Bibliography", citation).params(r#"{"tag"?: string, "source"?: Source (added, or edited when its tag exists, and cited when no tag is given), "pages"?: string}"#),
        CommandSpec::new("references.editCitation", "Edit Citation", "References › Citations & Bibliography", edit_citation).params(
            r#"{"pages"?: string (Add pages; "" removes them), "author"?: bool, "year"?: bool, "title"?: bool (true suppresses that part)} — the CITATION field at the caret or the selected one; omitted values keep the field's own → {"tag", "instr", "result", "redrawn"}"#,
        ),
        CommandSpec::new("references.citationInfo", "Citation Info", "References › Citations & Bibliography", citation_info)
            .params(r#"{} → {"tag", "pages", "author", "year", "title"} for the CITATION field at the caret (author/year/title: suppressed)"#)
            .pure(),
        CommandSpec::new("references.citationStyle", "Style", "References › Citations & Bibliography", |s, v| {
            let st = p::str(v, "style").unwrap_or("APA");
            let st = find_style(st).ok_or_else(|| {
                CmdError::Params(format!("style must be one of {:?}", STYLES.iter().map(|x| x.name).collect::<Vec<_>>()))
            })?;
            s.bib_style = st.name.to_string();
            // Recorded in the document too, so a save keeps it.
            s.doc.settings.bib_style = Some(st.name.to_string());
            update_citations(s)?;
            Ok(json!({"style": s.bib_style}))
        })
        .params(
            r#"{"style": "APA|Chicago|GB/T 7714|GOST (name sort)|GOST (title sort)|Harvard (Anglia)|IEEE|ISO 690 (author-date)|ISO 690 (numerical)|MLA|SIST02|Turabian" (Word's style names work too)}"#,
        ),
        CommandSpec::new("references.bibliography", "Bibliography", "References › Citations & Bibliography", |s, v| {
            if let Some(name) = p::str(v, "entry") {
                // A Bibliographies gallery entry, inserted with its own behaviour like any building block.
                let e = crate::cmd::tools::gallery_entry(&s.doc, name, "bib")
                    .ok_or_else(|| CmdError::Params(format!("no Bibliographies entry `{name}`")))?;
                let (frag, behavior) = crate::cmd::tools::entry_fragment(&s.doc, e);
                crate::cmd::tools::insert_with_behavior(s, &frag, &behavior)?;
                return sel_result(s);
            }
            let title = p::str(v, "title").unwrap_or(style(&s.bib_style).bib_title).to_string();
            generated_list(s, "BIBLIOGRAPHY", &title)?;
            sel_result(s)
        })
        .params(r#"{"title"?: string, "entry"?: "name of a Bibliographies gallery building block (inserted instead)"}"#),
        CommandSpec::new("references.tableOfFigures", "Insert Table of Figures", "References › Captions", |s, v| {
            super::references::list_formats::with_format(s, v, super::references::list_formats::ListKind::Figures, table_of_figures)
        })
        .params(
            r#"{"label"?: "Figure|Table|Equation" or a caption label of your own, "includeLabel"?: bool, "hyperlinks"?: bool (default true), "pageNumbers"?: bool, "rightAlign"?: bool, "tabLeader"?: "dot|hyphen|underscore|none", "style"?: paragraph style name (list that style's paragraphs, `\t`), "entryFields"?: "A".."Z" (list the TC fields with that identifier, `\f`); with either, label and includeLabel are ignored; "format"?: "template|classic|distinctive|centered|formal|simple" (Formats: a named one rewrites the Table of Figures style and sets the leader and rightAlign when absent; default template)}"#,
        ),
        CommandSpec::new("references.updateFigures", "Update Table", "References › Captions", |s, _| {
            update_generated(s)?;
            sel_result(s)
        }),
        CommandSpec::new("references.markCitation", "Mark Citation", "References › Table of Authorities", mark_citation)
            .params(
                r#"{"long"?: string (the citation as the table lists it; default: the selected text), "short"?: string (default: the long citation), "category"?: 1-16 (1 Cases, 2 Statutes, 3 Other Authorities, 4 Rules, 5 Treatises, 6 Regulations, 7 Constitutional Provisions (names as `references.categories` lists them); default 1), "all"?: bool (Mark All: also every other place the long or short citation appears, exactly as typed; at most 1000 marks, `capped` in the result says more were left), "entry"?: string (same as long)}"#,
            )
            .key(super::non_mac("Alt+Shift+I")),
        CommandSpec::new("references.nextCitation", "Next Citation", "References › Table of Authorities", next_citation).params(
            r#"{} → {"found": true, "text": string} with the next citation-like text after the selection selected (in re, v., Id., , supra, Ibid, , infra, Cong., Sess., §, a year 18xx or 19xx before ")", or a short citation a long-citation mark defines where it isn't marked yet; case-insensitive, main text only, no wrap) or {"found": false} with the selection kept"#,
        ),
        CommandSpec::new("references.tableOfAuthorities", "Insert Table of Authorities", "References › Table of Authorities", |s, v| {
            super::references::list_formats::with_format(s, v, super::references::list_formats::ListKind::Authorities, insert_authorities)
        })
            .params(r#"{"category"?: 0-16 (0, the default: All, one table per category that has citations, as Word inserts them), "passim"?: bool (Use passim: five pages or more read "passim"; default true), "keepFormatting"?: bool (Keep original formatting; default true, false writes the field's \f switch), "tabLeader"?: "dot|hyphen|underscore|none" (the entries' leader; default dot), "format"?: "template|classic|distinctive|formal|simple" (Formats: a named one rewrites the TOA Heading style and sets the leader when tabLeader is absent; default template)}"#),
        CommandSpec::new("references.updateAuthorities", "Update Table", "References › Table of Authorities", |s, _| {
            update_generated(s)?;
            sel_result(s)
        }),
        CommandSpec::new("insert.crossReference", "Cross-reference", "Insert › Links", cross_ref)
            .params(r#"{"to": "numbered|heading|bookmark|figure|table|equation|footnote|endnote|label:<Name> (a caption label of your own)", "target": string (text / name / number; a note's mark as shown; a numbered item as listed), "show"?: "text|page|number|aboveBelow" | "numberNoContext|numberFullContext" (numbered items, headings, bookmarks: number is the relative-context paragraph number, \r; no context \n; full context \w; for captions number is the label and number) | "formattedNumber" (footnotes and endnotes), "aboveBelow"?: bool (Include above/below, the \p switch: page and paragraph or note numbers only; default false), "hyperlink"?: bool (default true: the field's \h switch)} or {"to"} without "target" to list targets"#),
        CommandSpec::new("references.editCategory", "Edit Category", "References › Table of Authorities", edit_category)
            .params(
                r#"{"category": 1-16, "name"?: string (Replace with; spaces tidied, at most 255 characters), "reset"?: bool (back to Word's name)} → {"category", "name"} — a per-user preference; the document keeps the number"#,
            )
            .pure(),
        CommandSpec::new("references.categories", "Citation Categories", "References › Table of Authorities", categories).pure(),
        CommandSpec::new("references.noteOptions", "Footnote and Endnote", "References › Footnotes", super::references::note_options).params(
            r#"{"kind"?: "footnote|endnote", "pos"?: "pageBottom|beneathText" (footnotes) | "sectEnd|docEnd" (endnotes), "numFmt"?: "decimal|lowerRoman|upperRoman|lowerLetter|upperLetter|…", "numStart"?: 1-32767, "numRestart"?: "continuous|eachSect|eachPage" (each page: footnotes only), "scope"?: "document|section", "footnoteFormat"?: …, "endnoteFormat"?: …} — no settings: the options in effect at the caret"#,
        ),
        CommandSpec::new("references.researcher", "Researcher", "References › Research", |s, _| {
            s.status = "Researcher needs an online service; WordCraft keeps your documents offline.".into();
            Ok(json!({"available": false}))
        })
        .pure(),
    ]
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_edit_citation;
#[cfg(test)]
mod tests_figures_options;
#[cfg(test)]
mod tests_imported_lists;
#[cfg(test)]
mod tests_next_citation;
#[cfg(test)]
mod tests_toa_categories;
#[cfg(test)]
mod tests_toa_dialog;
