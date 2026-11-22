use super::common::{mi, mi_text, stack};
use super::language::mi_check;
use super::{Ui, WordApp, big, group, json, menu_button, small};

pub(super) fn references(app: &mut WordApp, ui: &mut Ui) {
    group(ui, "Table of Contents", None, app, |ui, app| {
        menu_button(
            ui,
            app,
            crate::widgets::MenuButtonOptions::new("toc", Some("Table of\nContents"), "Table of Contents", true, "references.toc"),
            toc_items,
        );
        stack(ui, |ui| {
            menu_button(
                ui,
                app,
                crate::widgets::MenuButtonOptions::new("addText", Some("Add Text"), "Add Text", false, "references.addText"),
                add_text_items,
            );
            small(
                ui,
                app,
                "updateTable",
                Some("Update Table"),
                "Update Table",
                crate::widgets::ButtonAction::new("references.updateToc", json!({}), false),
            );
        });
    });
    group(ui, "Footnotes", Some("references.noteOptions"), app, |ui, app| {
        big(ui, app, "footnote", "Insert\nFootnote", "references.footnote", json!({}), false);
        stack(ui, |ui| {
            small(
                ui,
                app,
                "endnote",
                Some("Insert Endnote"),
                "Insert Endnote",
                crate::widgets::ButtonAction::new("references.endnote", json!({}), false),
            );
            // A split button, as in Word: the button goes to the next footnote; its menu also
            // goes back, and through the endnotes.
            crate::widgets::split_labeled(
                ui,
                app,
                "nextFootnote",
                "Next Footnote",
                crate::widgets::ButtonAction::new("references.nextFootnote", json!({}), false),
                None,
                |ui, app| {
                    for (_, name, id) in crate::keytips::menu_items("references.nextFootnote") {
                        mi(ui, app, name, id, json!({}));
                    }
                },
            );
            small(ui, app, "showNotes", Some("Show Notes"), "Show Notes", crate::widgets::ButtonAction::new("references.notes", json!({}), false));
        });
    });
    group(ui, "Research", None, app, |ui, app| {
        big(ui, app, "researcher", "Researcher", "references.researcher", json!({}), false);
    });
    group(ui, "Citations & Bibliography", None, app, |ui, app| {
        // The document's sources to cite, then a new one (Create Source, #402).
        menu_button(ui, app, crate::widgets::MenuButtonOptions::new("citation", Some("Insert\nCitation"), "Insert Citation", true, ""), |ui, app| {
            let sources: Vec<(String, String)> =
                app.session.doc.sources.iter().map(|s| (s.tag.clone(), format!("{} — {}", s.author, s.title))).collect();
            for (tag, label) in sources {
                mi_text(ui, app, &label, "references.citation", json!({"tag": tag}));
            }
            if !app.session.doc.sources.is_empty() {
                ui.separator();
            }
            mi(ui, app, "Add New Source…", "ui.dialog", json!({"name": "createSource"}));
            mi(ui, app, "Add New Placeholder…", "ui.dialog", json!({"name": "placeholderName"}));
        });
        stack(ui, |ui| {
            small(
                ui,
                app,
                "sources",
                Some("Manage Sources"),
                "Manage Sources",
                crate::widgets::ButtonAction::new("references.sources", json!({}), false),
            );
            let current = app.session.bib_style.clone();
            let label = crate::i18n::fmt(tl!("Style: {style}"), &[("style", &current)]);
            menu_button(
                ui,
                app,
                crate::widgets::MenuButtonOptions::new("styles", Some(&label), "Citation Style", false, "references.citationStyle"),
                |ui, app| {
                    for st in &wordcraft_engine::cmd::citations::STYLES {
                        mi_check(ui, app, st.name, st.name == current, "references.citationStyle", json!({"style": st.name}));
                    }
                },
            );
            // Word's built-in bibliographies: a Heading 1 title over the list, or the list alone.
            menu_button(
                ui,
                app,
                crate::widgets::MenuButtonOptions::new("bibliography", Some("Bibliography"), "Bibliography", false, "references.bibliography"),
                |ui, app| {
                    for title in ["Bibliography", "References", "Works Cited"] {
                        mi(ui, app, title, "references.bibliography", json!({"title": title}));
                    }
                    super::insert::gallery_entries(ui, app, "bib", "references.bibliography");
                    ui.separator();
                    mi(ui, app, "Insert Bibliography", "references.bibliography", json!({"title": ""}));
                    let selected = !app.session.sel.is_collapsed();
                    ui.add_enabled_ui(selected, |ui| {
                        mi(ui, app, "Save Selection to Bibliography Gallery…", "ui.dialog", json!({"name": "newBuildingBlock", "gallery": "bib"}))
                    });
                },
            );
        });
    });
    group(ui, "Captions", None, app, |ui, app| {
        big(ui, app, "caption", "Insert\nCaption", "references.caption", json!({}), false);
        stack(ui, |ui| {
            small(
                ui,
                app,
                "tableOfFigures",
                Some("Insert Table of Figures"),
                "Insert Table of Figures",
                crate::widgets::ButtonAction::new("references.tableOfFigures", json!({}), false),
            );
            small(
                ui,
                app,
                "update",
                Some("Update Table"),
                "Update Table of Figures",
                crate::widgets::ButtonAction::new("references.updateFigures", json!({}), false),
            );
            small(
                ui,
                app,
                "crossRef",
                Some("Cross-reference"),
                "Cross-reference",
                crate::widgets::ButtonAction::new("insert.crossReference", json!({}), false),
            );
        });
    });
    group(ui, "Index", None, app, |ui, app| {
        big(ui, app, "markEntry", "Mark\nEntry", "references.markEntry", json!({}), false);
        stack(ui, |ui| {
            small(ui, app, "index", Some("Insert Index"), "Insert Index", crate::widgets::ButtonAction::new("references.index", json!({}), false));
            small(
                ui,
                app,
                "update",
                Some("Update Index"),
                "Update Index",
                crate::widgets::ButtonAction::new("references.updateIndex", json!({}), false),
            );
        });
    });
    group(ui, "Table of Authorities", None, app, |ui, app| {
        big(ui, app, "markCitation", "Mark\nCitation", "references.markCitation", json!({}), false);
        stack(ui, |ui| {
            small(
                ui,
                app,
                "tableOfAuthorities",
                Some("Insert Table of Authorities"),
                "Insert Table of Authorities",
                crate::widgets::ButtonAction::new("references.tableOfAuthorities", json!({}), false),
            );
            small(
                ui,
                app,
                "update",
                Some("Update Table"),
                "Update Table",
                crate::widgets::ButtonAction::new("references.updateAuthorities", json!({}), false),
            );
        });
    });
}

/// Zotero (`docs/zotero.md`): the Zotero desktop app does the work in its own window.
pub(super) fn zotero(app: &mut WordApp, ui: &mut Ui) {
    group(ui, "Citations", None, app, |ui, app| {
        big(ui, app, "citation", "Add/Edit\nCitation", "ui.zotero.addEditCitation", json!({}), false);
        big(ui, app, "addNote", "Add\nNote", "ui.zotero.addNote", json!({}), false);
        big(ui, app, "pastCitation", "Move Past\nCitation", "caret.pastCitation", json!({}), false);
    });
    group(ui, "Bibliography", None, app, |ui, app| {
        big(ui, app, "bibliography", "Add/Edit\nBibliography", "ui.zotero.addEditBibliography", json!({}), false);
    });
    group(ui, "Document", None, app, |ui, app| {
        big(ui, app, "update", "Refresh", "ui.zotero.refresh", json!({}), false);
        big(ui, app, "docPrefs", "Document\nPreferences", "ui.zotero.setDocPrefs", json!({}), false);
        big(ui, app, "unlinkCitations", "Unlink\nCitations", "ui.zotero.removeCodes", json!({}), false);
    });
}

/// References › Table of Contents › Add Text.
/// The item for the caret paragraph's current level carries a check mark.
pub(super) fn add_text_items(ui: &mut Ui, app: &mut WordApp) {
    let current = u64::from(wordcraft_engine::cmd::references::toc_level(&app.session));
    mi_check(ui, app, "Do Not Show in Table of Contents", current == 0, "references.addText", json!({"level": 0}));
    for (l, label) in [(1u64, "Level 1"), (2, "Level 2"), (3, "Level 3")] {
        mi_check(ui, app, label, current == l, "references.addText", json!({"level": l}));
    }
}

/// References › Table of Contents, in Word's order: the two automatic tables (both three levels,
/// titled `Contents` and `Table of Contents`), Manual Table, the document's own Table of Contents
/// gallery entries, then Custom…, Remove… and Save Selection to Table of Contents Gallery… (with a
/// selection only).
pub(super) fn toc_items(ui: &mut Ui, app: &mut WordApp) {
    mi(ui, app, "Automatic Table 1", "references.toc", json!({"levels": 3, "title": "Contents"}));
    mi(ui, app, "Automatic Table 2", "references.toc", json!({"levels": 3, "title": "Table of Contents"}));
    mi(ui, app, "Manual Table", "references.manualToc", json!({}));
    super::insert::gallery_entries(ui, app, "tblOfContents", "references.toc");
    ui.separator();
    mi(ui, app, "Custom Table of Contents…", "ui.dialog", json!({"name": "toc"}));
    mi(ui, app, "Remove Table of Contents", "references.removeToc", json!({}));
    let selected = !app.session.sel.is_collapsed();
    ui.add_enabled_ui(selected, |ui| {
        mi(ui, app, "Save Selection to Table of Contents Gallery…", "ui.dialog", json!({"name": "newBuildingBlock", "gallery": "tblOfContents"}))
    });
}

// Stub until the Insert Citation menu uses it: drop the allow then.
#[cfg_attr(not(test), allow(dead_code))]
/// One source in the Insert Citation menu: the author line (bold) and the title/year line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CitationEntry {
    pub tag: String,
    pub author_line: String,
    pub detail_line: String,
}

#[cfg_attr(not(test), allow(dead_code))]
/// The Insert Citation menu's entries for the document's sources, in Word's order.
pub(super) fn citation_menu_entries(_doc: &wordcraft_doc::Document) -> Vec<CitationEntry> {
    Vec::new()
}
