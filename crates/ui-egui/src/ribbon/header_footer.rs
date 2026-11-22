//! The Header & Footer contextual tab, shown while the caret is in a header or footer (from
//! storytold/wordcraft#3367): Word's Header & Footer, Insert, Navigation, Options, Position and
//! Close groups. Its section options act on the section the edited header or footer belongs to.

use super::common::{mi, stack};
use super::insert::{document_property_menu, header_footer_group, quick_parts_menu};
use super::{MeasureExt, Ui, WordApp, big, group, json, menu_button, small};
use wordcraft_engine::cmd::hf;

/// Header & Footer › Insert › Document Info: the menu name and the field it inserts at the caret
/// (ECMA-376 §17.16.5: AUTHOR, FILENAME, FILENAME \p, TITLE).
const DOCUMENT_INFO_FIELDS: [(&str, &str); 4] =
    [("Author", "AUTHOR"), ("File Name", "FILENAME"), ("File Path", r"FILENAME \p"), ("Document Title", "TITLE")];

/// The Header & Footer tab's content: its groups in one row (also when drawn on its own).
pub(super) fn header_footer(app: &mut WordApp, ui: &mut Ui) {
    crate::rtl::horizontal_top(ui, |ui| {
        ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
        groups(app, ui);
    });
}

fn groups(app: &mut WordApp, ui: &mut Ui) {
    let at = hf::hf_at(&mut app.session);
    let in_header = at.is_some_and(|a| a.header);
    let in_footer = at.is_some_and(|a| !a.header);
    let first_section = at.is_none_or(|a| a.section == 0);
    let linked = hf::linked_to_previous(&mut app.session);
    let sect = wordcraft_engine::cmd::page::sect_of_focus(&mut app.session);
    let odd_even = app.session.doc.settings.even_odd_headers;
    let show_text = app.session.view.show_document_text;

    header_footer_group(ui, app);
    group(ui, "Insert", None, app, |ui, app| {
        big(ui, app, "dateTime", "Date &\nTime", "ui.dialog", json!({"name": "dateTime"}), false);
        menu_button(
            ui,
            app,
            crate::widgets::MenuButtonOptions::new("info", Some("Document\nInfo"), "Document Info", true, "insert.field"),
            |ui, app| {
                for (label, instr) in DOCUMENT_INFO_FIELDS {
                    mi(ui, app, label, "insert.field", json!({"instr": instr}));
                }
                ui.menu_button(tl!("Document Property"), |ui| document_property_menu(ui, app));
                mi(ui, app, "Field…", "ui.dialog", json!({"name": "field"}));
            },
        );
        menu_button(
            ui,
            app,
            crate::widgets::MenuButtonOptions::new("quickParts", Some("Quick\nParts"), "Quick Parts", true, "insert.quickParts"),
            quick_parts_menu,
        );
        big(ui, app, "picture", "Pictures", "insert.picture", json!({}), false);
    });
    group(ui, "Navigation", None, app, |ui, app| {
        // The one for the story the caret is already in has nowhere to go.
        ui.add_enabled_ui(!in_header, |ui| {
            big(ui, app, "header", "Go to\nHeader", "insert.editHeader", json!({}), false);
        });
        ui.add_enabled_ui(!in_footer, |ui| {
            big(ui, app, "footer", "Go to\nFooter", "insert.editFooter", json!({}), false);
        });
        stack(ui, |ui| {
            small(ui, app, "previous", Some("Previous"), "Previous", crate::widgets::ButtonAction::new("hf.previous", json!({}), false));
            small(ui, app, "next", Some("Next"), "Next", crate::widgets::ButtonAction::new("hf.next", json!({}), false));
            // The first section has nothing before it to link to.
            ui.add_enabled_ui(!first_section, |ui| {
                small(
                    ui,
                    app,
                    "link",
                    Some("Link to Previous"),
                    "Link to Previous",
                    crate::widgets::ButtonAction::new("layout.linkToPrevious", json!({}), linked && !first_section),
                );
            });
        });
    });
    group(ui, "Options", None, app, |ui, app| {
        stack(ui, |ui| {
            for (label, id, on) in [
                ("Different First Page", "layout.differentFirstPage", sect.title_page),
                ("Different Odd & Even Pages", "layout.differentOddEven", odd_even),
                ("Show Document Text", "view.showDocumentText", show_text),
            ] {
                let mut v = on;
                let enabled = crate::widgets::enabled(app, id);
                if ui.add_enabled(enabled, egui::Checkbox::new(&mut v, tl!(label))).changed() {
                    let _ = app.run(id, json!({"value": v}));
                }
            }
        });
    });
    group(ui, "Position", None, app, |ui, app| {
        stack(ui, |ui| {
            let max = (sect.page_h / 2.0).max(0.0);
            for (label, key, pt) in [("Header from Top", "header", sect.header), ("Footer from Bottom", "footer", sect.footer)] {
                crate::widgets::row(ui, |ui| {
                    if let Some(v) = length_field(ui, app, label, pt, max) {
                        let _ = app.run("hf.position", json!({ key: v }));
                    }
                });
            }
            small(
                ui,
                app,
                "alignLeft",
                Some("Insert Alignment Tab"),
                "Insert Alignment Tab",
                crate::widgets::ButtonAction::new("insert.alignmentTab", json!({}), false),
            );
        });
    });
    group(ui, "Close", None, app, |ui, app| {
        big(ui, app, "close", "Close Header\nand Footer", "insert.closeHeader", json!({}), false);
    });
}

/// A distance from the page edge in the File › Options unit, labelled; returns the new value in
/// points once it changes (a drag is one undo step).
fn length_field(ui: &mut Ui, app: &mut WordApp, label: &str, pt: f32, max_pt: f32) -> Option<f32> {
    let unit = crate::options::unit();
    let k = unit.pt_per_unit();
    let name = ui.label(egui::RichText::new(tl!(label)).small());
    let mut v = pt / k;
    let field = egui::DragValue::new(&mut v).speed(1.0 / k).range(0.0..=max_pt / k).clamp_existing_to_range(false).measure(unit).max_decimals(2);
    let enabled = crate::widgets::enabled(app, "hf.position");
    let r = ui.add_enabled(enabled, field).labelled_by(name.id);
    if !r.changed() {
        return None;
    }
    if r.dragged() && !r.drag_started() {
        app.session.join_next_undo();
    }
    Some(v * k)
}
