use super::common::{mi, stack};
use super::language::mi_check;
use super::{Ui, WordApp, big, group, json, menu_button, small};

pub(super) fn mailings(app: &mut WordApp, ui: &mut Ui) {
    group(ui, "Create", None, app, |ui, app| {
        big(ui, app, "envelope", "Envelopes", "mailings.envelopes", json!({}), false);
        big(ui, app, "labels", "Labels", "mailings.labels", json!({}), false);
    });
    group(ui, "Start Mail Merge", None, app, |ui, app| {
        // The kinds of merge document the engine makes, the current one checked.
        menu_button(
            ui,
            app,
            crate::widgets::MenuButtonOptions::new("mailMerge", Some("Start Mail\nMerge"), "Start Mail Merge", true, "mailings.start"),
            start_mail_merge_items,
        );
        // The command needs data, so the button offers the two ways to give it (#240).
        menu_button(
            ui,
            app,
            crate::widgets::MenuButtonOptions::new("recipients", Some("Select\nRecipients"), "Select Recipients", true, "mailings.recipients"),
            |ui, app| {
                mi(ui, app, "Type a New List…", "ui.dialog", json!({"name": "newRecipientList"}));
                mi(ui, app, "Use an Existing List…", "ui.openRecipientList", json!({}));
            },
        );
        big(ui, app, "editRecipients", "Edit\nRecipient List", "mailings.editRecipients", json!({}), false);
    });
    group(ui, "Write & Insert Fields", None, app, |ui, app| {
        big(ui, app, "highlightFields", "Highlight\nMerge Fields", "mailings.highlightFields", json!({}), false);
        big(ui, app, "addressBlock", "Address\nBlock", "ui.dialog", json!({"name": "addressBlock"}), false);
        big(ui, app, "greetingLine", "Greeting\nLine", "ui.dialog", json!({"name": "greetingLine"}), false);
        // A split button, as in Word: the icon half opens the dialog, the label half lists the
        // recipient list's fields in its column order and inserts the one chosen.
        let field =
            crate::widgets::SplitAction { id: "mailings.insertField", params: json!({}), tip: "Insert Merge Field", menu: "Insert Merge Field" };
        crate::widgets::big_split(ui, app, "mergeField", "Insert Merge\nField", field, |ui, app| {
            let headers = app.session.merge.headers.clone();
            if headers.is_empty() {
                ui.label(egui::RichText::new(tl!("Select recipients first to choose from their fields.")).small().weak());
            }
            for name in &headers {
                // The field name alone: the command's shortcut opens the dialog, not this field.
                if ui.add(egui::Button::new(name.as_str()).min_size(egui::vec2(200.0, 0.0))).clicked() {
                    crate::widgets::run_from_ribbon(app, "mailings.insertField", json!({"field": name}));
                    ui.close();
                }
            }
        });
        stack(ui, |ui| {
            // Word's nine rules, in its order; the ones with "…" ask for their input.
            menu_button(ui, app, crate::widgets::MenuButtonOptions::new("rules", Some("Rules"), "Rules", false, "mailings.rules"), |ui, app| {
                mi(ui, app, "Ask…", "mailings.rules", json!({"rule": "ASK"}));
                mi(ui, app, "Fill-in…", "mailings.rules", json!({"rule": "FILLIN"}));
                mi(ui, app, "If…Then…Else…", "mailings.rules", json!({"rule": "IF"}));
                mi(ui, app, "Merge Record #", "mailings.rules", json!({"rule": "MERGEREC"}));
                mi(ui, app, "Merge Sequence #", "mailings.rules", json!({"rule": "MERGESEQ"}));
                mi(ui, app, "Next Record", "mailings.rules", json!({"rule": "NEXT"}));
                mi(ui, app, "Next Record If…", "mailings.rules", json!({"rule": "NEXTIF"}));
                mi(ui, app, "Set Bookmark…", "mailings.rules", json!({"rule": "SET"}));
                mi(ui, app, "Skip Record If…", "mailings.rules", json!({"rule": "SKIPIF"}));
            });
            small(
                ui,
                app,
                "matchFields",
                Some("Match Fields"),
                "Match Fields",
                crate::widgets::ButtonAction::new("mailings.matchFields", json!({}), false),
            );
            // Copies the first label into the others (labels merges only).
            small(
                ui,
                app,
                "labels",
                Some("Update Labels"),
                "Update Labels",
                crate::widgets::ButtonAction::new("mailings.updateLabels", json!({}), false),
            );
        });
    });
    group(ui, "Preview Results", None, app, |ui, app| {
        big(ui, app, "preview", "Preview\nResults", "mailings.preview", json!({}), false);
        stack(ui, |ui| {
            crate::widgets::row(ui, |ui| {
                small(ui, app, "first", None, "First Record", crate::widgets::ButtonAction::new("mailings.first", json!({}), false));
                small(ui, app, "previous", None, "Previous Record", crate::widgets::ButtonAction::new("mailings.previous", json!({}), false));
                record_box(ui, app);
                small(ui, app, "next", None, "Next Record", crate::widgets::ButtonAction::new("mailings.next", json!({}), false));
                small(ui, app, "last", None, "Last Record", crate::widgets::ButtonAction::new("mailings.last", json!({}), false));
            });
            small(
                ui,
                app,
                "find",
                Some("Find Recipient"),
                "Find Recipient",
                crate::widgets::ButtonAction::new("mailings.findRecipient", json!({}), false),
            );
            small(
                ui,
                app,
                "checkErrors",
                Some("Check for Errors"),
                "Check for Errors",
                crate::widgets::ButtonAction::new("mailings.checkErrors", json!({}), false),
            );
        });
    });
    group(ui, "Finish", None, app, |ui, app| {
        menu_button(
            ui,
            app,
            crate::widgets::MenuButtonOptions::new("finish", Some("Finish &\nMerge"), "Finish & Merge", true, "mailings.finish"),
            |ui, app| {
                mi(ui, app, "Edit Individual Documents…", "mailings.finish", json!({}));
                mi(ui, app, "Print Documents…", "mailings.printDocuments", json!({}));
            },
        );
    });
}

/// Preview Results' record number: shows the previewed record; a number typed and Enter go there.
fn record_box(ui: &mut Ui, app: &mut WordApp) {
    let on = !app.session.merge.rows.is_empty();
    let shown = if on { (app.session.merge.record + 1).to_string() } else { String::new() };
    // The draft lives in temp memory while typing (frame-local text would lose keystrokes).
    let key = egui::Id::unique("merge_record_box");
    let mut text = ui.data(|d| d.get_temp::<String>(key)).unwrap_or_else(|| shown.clone());
    let r = ui.add_enabled(on, egui::TextEdit::singleline(&mut text).desired_width(36.0).align(egui::Align2::CENTER_TOP));
    let r = r.on_hover_text(tl!("Go to Record"));
    if r.changed() {
        ui.data_mut(|d| d.insert_temp(key, text.clone()));
    }
    if r.lost_focus() {
        ui.data_mut(|d| d.remove::<String>(key));
        if ui.input(|i| i.key_pressed(egui::Key::Enter)) && text.trim() != shown {
            let _ = app.run("mailings.goToRecord", json!({"record": text.trim()}));
        }
    }
}

/// Mailings › Start Mail Merge: the kinds of merge document, the current one checked.
pub(super) fn start_mail_merge_items(ui: &mut Ui, app: &mut WordApp) {
    let kind = app.session.merge.kind.clone();
    for (label, k) in [
        ("Letters", "letters"),
        ("E-mail Messages", "emails"),
        ("Envelopes…", "envelopes"),
        ("Labels…", "labels"),
        ("Directory", "directory"),
        ("Normal Word Document", "normal"),
    ] {
        let current = kind == k || (k == "normal" && kind.is_empty());
        let clicked = mi_check(ui, app, label, current, "mailings.start", json!({"kind": k}));
        // Envelopes… and Labels… then open their options dialog, as Word does.
        let dialog = match k {
            "envelopes" => Some("mailings.envelopes"),
            "labels" => Some("mailings.labels"),
            _ => None,
        };
        if let Some(dialog) = dialog.filter(|_| clicked) {
            crate::widgets::run_from_ribbon(app, dialog, json!({}));
        }
    }
    mi(ui, app, "Step-by-Step Mail Merge Wizard…", "ui.mailMergeWizard", json!({}));
}
