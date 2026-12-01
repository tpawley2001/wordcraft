use super::common::{mi, stack};
use super::language::language_menu;
use super::{Ui, WordApp, big, big_toggle, group, json, menu_button, small};

pub(super) fn review(app: &mut WordApp, ui: &mut Ui) {
    // The ribbon row is already horizontal; anywhere else (a test drawing the tab on its own)
    // the groups still sit side by side, as on the ribbon.
    if ui.layout().is_horizontal() { review_groups(app, ui) } else { crate::rtl::horizontal_top(ui, |ui| review_groups(app, ui)).inner }
}

fn review_groups(app: &mut WordApp, ui: &mut Ui) {
    group(ui, "Proofing", None, app, |ui, app| {
        big(ui, app, "spelling", "Spelling &\nGrammar", "review.spelling", json!({}), false);
        stack(ui, |ui| {
            small(ui, app, "thesaurus", Some("Thesaurus"), "Thesaurus", crate::widgets::ButtonAction::new("review.thesaurus", json!({}), false));
            small(
                ui,
                app,
                "wordCount",
                Some("Word Count"),
                "Word Count",
                crate::widgets::ButtonAction::new("ui.dialog", json!({"name": "wordCount"}), false),
            );
        });
    });
    group(ui, "Speech", None, app, |ui, app| {
        big(ui, app, "readAloud", "Read\nAloud", "review.readAloud", json!({}), false);
    });
    group(ui, "Accessibility", None, app, |ui, app| {
        big(ui, app, "accessibility", "Check\nAccessibility", "file.accessibility", json!({}), false);
    });
    group(ui, "Language", None, app, |ui, app| {
        big(ui, app, "translate", "Translate", "review.translate", json!({}), false);
        menu_button(ui, app, crate::widgets::MenuButtonOptions::new("language", Some("Language"), "Language", true, ""), language_menu);
    });
    group(ui, "Comments", None, app, |ui, app| {
        big(ui, app, "newComment", "New\nComment", "review.newComment", json!({}), false);
        stack(ui, |ui| {
            // A split button, as in Word: the icon deletes the comment at the caret, the arrow
            // offers the whole-document deletes.
            crate::widgets::split_labeled_tip(
                ui,
                app,
                "deleteComment",
                "Delete",
                "Delete Comment",
                crate::widgets::ButtonAction::new("review.deleteComment", json!({}), false),
                |ui, app| {
                    mi(ui, app, "Delete", "review.deleteComment", json!({}));
                    mi(ui, app, "Delete All Comments Shown", "review.deleteComment", json!({"all": true, "shown": true}));
                    mi(ui, app, "Delete All Comments in Document", "review.deleteComment", json!({"all": true}));
                    mi(ui, app, "Delete All Resolved Comments", "review.deleteComment", json!({"resolved": true}));
                },
            );
            small(
                ui,
                app,
                "prevComment",
                Some("Previous"),
                "Previous Comment",
                crate::widgets::ButtonAction::new("review.previousComment", json!({}), false),
            );
            small(ui, app, "nextComment", Some("Next"), "Next Comment", crate::widgets::ButtonAction::new("review.nextComment", json!({}), false));
        });
        let shown = app.session.view.comments_pane;
        big(ui, app, "showComments", "Show\nComments", "view.commentsPane", json!({"value": !shown}), false);
    });
    group(ui, "Tracking", Some("review.trackingOptions"), app, |ui, app| {
        let on = app.session.doc.settings.track_changes;
        let r = big(ui, app, "trackChanges", if on { "Track\nChanges ✓" } else { "Track\nChanges" }, "review.trackChanges", json!({}), false);
        let _ = r;
        stack(ui, |ui| {
            // Review › Track Changes › Lock Tracking: keeps Track Changes on under a password.
            let locked = app.session.doc.settings.protection.as_deref() == Some("trackedChanges");
            let label = if locked { "Lock Tracking ✓" } else { "Lock Tracking…" };
            small(
                ui,
                app,
                "lockTracking",
                Some(label),
                "Lock Tracking",
                crate::widgets::ButtonAction::new("ui.dialog", json!({"name": "lockTracking"}), false),
            );
            menu_button(
                ui,
                app,
                crate::widgets::MenuButtonOptions::new(
                    "markup",
                    Some(app.session.view.markup_mode().label()),
                    "Display for Review",
                    false,
                    "review.markup",
                ),
                |ui, app| {
                    for m in wordcraft_engine::Markup::ALL {
                        mi(ui, app, m.label(), "review.markup", json!({"value": m.id()}));
                    }
                },
            );
            small(
                ui,
                app,
                "reviewingPane",
                Some("Reviewing Pane"),
                "Reviewing Pane",
                crate::widgets::ButtonAction::new("review.changes", json!({}), false),
            );
        });
    });
    group(ui, "Changes", None, app, |ui, app| {
        // Split buttons, as in Word (#4205): the icon accepts (rejects) and moves to the next change.
        let next = |id, tip, menu| crate::widgets::SplitAction { id, params: json!({"next": true}), tip, menu };
        // All Changes Shown acts on the kinds Show Markup shows; greyed while it shows them all.
        let m = &app.session.prefs.markup;
        let some_hidden = !(m.insertions_deletions && m.formatting);
        crate::widgets::big_split(ui, app, "accept", "Accept", next("review.accept", "Accept and Move to Next", "Accept"), |ui, app| {
            mi(ui, app, "Accept and Move to Next", "review.accept", json!({"next": true}));
            mi(ui, app, "Accept This Change", "review.accept", json!({}));
            ui.add_enabled_ui(some_hidden, |ui| mi(ui, app, "Accept All Changes Shown", "review.acceptAll", json!({"shown": true})));
            mi(ui, app, "Accept All Changes", "review.acceptAll", json!({}));
            mi(ui, app, "Accept All Changes and Stop Tracking", "review.acceptAll", json!({"stopTracking": true}));
        });
        crate::widgets::big_split(ui, app, "reject", "Reject", next("review.reject", "Reject and Move to Next", "Reject"), |ui, app| {
            mi(ui, app, "Reject and Move to Next", "review.reject", json!({"next": true}));
            mi(ui, app, "Reject Change", "review.reject", json!({}));
            ui.add_enabled_ui(some_hidden, |ui| mi(ui, app, "Reject All Changes Shown", "review.rejectAll", json!({"shown": true})));
            mi(ui, app, "Reject All Changes", "review.rejectAll", json!({}));
            mi(ui, app, "Reject All Changes and Stop Tracking", "review.rejectAll", json!({"stopTracking": true}));
        });
        stack(ui, |ui| {
            small(
                ui,
                app,
                "prevChange",
                Some("Previous"),
                "Previous Change",
                crate::widgets::ButtonAction::new("review.previousChange", json!({}), false),
            );
            small(ui, app, "nextChange", Some("Next"), "Next Change", crate::widgets::ButtonAction::new("review.nextChange", json!({}), false));
        });
    });
    group(ui, "Compare", None, app, |ui, app| {
        // A menu, as in Word: Compare… and Combine… open their dialogs.
        menu_button(ui, app, crate::widgets::MenuButtonOptions::new("compare", Some("Compare"), "Compare", true, "review.compare"), |ui, app| {
            mi(ui, app, "Compare…", "ui.dialog", json!({"name": "compare"}));
            mi(ui, app, "Combine…", "ui.dialog", json!({"name": "combine"}));
            show_source_documents_menu(ui, app);
        });
    });
    group(ui, "Protect", None, app, |ui, app| {
        big(ui, app, "blockAuthors", "Block\nAuthors", "review.blockAuthors", json!({}), false);
        big(ui, app, "restrict", "Restrict\nEditing", "review.restrict", json!({}), false);
    });
    group(ui, "Ink", None, app, |ui, app| {
        let hidden = app.session.view.hide_ink;
        big_toggle(ui, app, "hideInk", "Hide\nInk", "review.hideInk", hidden);
    });
}

/// Review › Compare › Show Source Documents: which of a compared document's sources show beside
/// it, as radio items in Word's order; off for a document that is not a comparison.
fn show_source_documents_menu(ui: &mut Ui, app: &mut WordApp) {
    use wordcraft_engine::compare_sources::SourcesShown;
    let available = app.session.compare_sources.is_some();
    let current = app.session.sources_shown;
    ui.menu_button(tl!("Show Source Documents"), |ui| {
        for (show, label) in SourcesShown::ALL.into_iter().zip(["Hide Source Documents", "Show Original", "Show Revised", "Show Both"]) {
            let resp = ui.add_enabled(available, egui::Button::selectable(available && current == show, tl!(label)));
            if resp.clicked() {
                crate::widgets::run_from_ribbon(app, "review.showSourceDocuments", json!({"show": show.code()}));
                ui.close();
            }
        }
    });
}

/// Developer › Controls: content controls, Design Mode, Properties and Legacy Tools.
pub(super) fn developer(app: &mut WordApp, ui: &mut Ui) {
    let design = app.session.view.design_mode;
    group(ui, "Controls", None, app, |ui, app| {
        let rows: [[(&str, &str, &str); 3]; 3] = [
            [
                ("ccRichText", "Rich Text Content Control", "developer.richText"),
                ("ccPlainText", "Plain Text Content Control", "developer.plainText"),
                ("ccPicture", "Picture Content Control", "developer.picture"),
            ],
            [
                ("ccGallery", "Building Block Gallery Content Control", "developer.buildingBlock"),
                ("ccCheckBox", "Check Box Content Control", "developer.checkBox"),
                ("ccComboBox", "Combo Box Content Control", "developer.comboBox"),
            ],
            [
                ("ccDropDown", "Drop-Down List Content Control", "developer.dropDown"),
                ("ccDate", "Date Picker Content Control", "developer.datePicker"),
                ("ccRepeat", "Repeating Section Content Control", "developer.repeatingSection"),
            ],
        ];
        // Three rows of small buttons fill the group's height, like every other stack.
        stack(ui, |ui| {
            for row in rows {
                crate::widgets::row(ui, |ui| {
                    for (icon, tip, id) in row {
                        small(ui, app, icon, None, tip, crate::widgets::ButtonAction::new(id, json!({}), false));
                    }
                });
            }
        });
        stack(ui, |ui| {
            small(
                ui,
                app,
                "designMode",
                Some("Design Mode"),
                "Design Mode",
                crate::widgets::ButtonAction::new("developer.designMode", json!({}), design),
            );
            small(
                ui,
                app,
                "properties",
                Some("Properties"),
                "Properties",
                crate::widgets::ButtonAction::new("developer.properties", json!({}), false),
            );
            // Legacy Tools: Word's older form tools; here, Insert Frame.
            menu_button(ui, app, crate::widgets::MenuButtonOptions::new("legacyTools", None, "Legacy Tools", false, ""), |ui, app| {
                mi(ui, app, "Insert Frame", "insert.frame", json!({}));
            });
        });
    });
}

pub(super) fn help(app: &mut WordApp, ui: &mut Ui) {
    group(ui, "Help", None, app, |ui, app| {
        big(ui, app, "help", "Help", "ui.dialog", json!({"name": "about"}), false);
        big(ui, app, "checkForUpdates", "Check for\nUpdates…", "ui.checkForUpdates", json!({}), false);
    });
    group(ui, "Agents", None, app, |ui, app| {
        big(ui, app, "macros", "Commands", "ui.dialog", json!({"name": "commands"}), false);
    });
}
