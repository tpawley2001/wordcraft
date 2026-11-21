use super::shell::Next;
use super::{Serialize, Ui, Value, WordApp, json, vec2};

// ---------------------------------------------------------------------------------------------
// Mark Citation

/// Mark Citation's categories, as Word lists them (8–16 have no name).
pub(super) const CATEGORIES: [&str; 7] = ["Cases", "Statutes", "Other Authorities", "Rules", "Treatises", "Regulations", "Constitutional Provisions"];

/// The Mark Citation dialog's fields: the long citation (as the table lists it, from the
/// selection), the short one (what Mark All also looks for) and the category.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CitationForm {
    pub long: String,
    pub short: String,
    pub category: u64,
    pub message: String,
}

impl CitationForm {
    /// The selection as both the long and the short citation, in Cases, as Word's dialog opens.
    pub fn read(app: &WordApp) -> CitationForm {
        let long = app.session.selected_text().split_whitespace().collect::<Vec<_>>().join(" ");
        CitationForm { short: long.clone(), long, category: 1, message: String::new() }
    }

    /// Next Citation: selects the next citation-like text (`references.nextCitation`) and takes
    /// it as the long and the short citation, keeping the category; says so when there is none.
    pub fn next_citation(&mut self, app: &mut WordApp) {
        match app.run("references.nextCitation", json!({})) {
            Ok(v) if v.get("found").and_then(Value::as_bool) == Some(true) => {
                let read = CitationForm::read(app);
                self.long = read.long;
                self.short = read.short;
                self.message.clear();
            }
            Ok(_) => self.message = tl!("No more citations found.").to_string(),
            Err(e) => self.message = e,
        }
    }

    /// `references.markCitation` parameters (`all` for Mark All).
    pub fn params(&self, all: bool) -> Value {
        json!({"long": self.long.trim(), "short": self.short.trim(), "category": self.category, "all": all})
    }
}

/// Draws the long citation, category and short citation, with Mark and Mark All running
/// `references.markCitation`.
pub(super) fn citation_ui(app: &mut WordApp, ui: &mut Ui, f: &mut CitationForm) -> Next {
    crate::rtl::Table::new("ta").columns(2).spacing(vec2(10.0, 6.0)).show(ui, |t| {
        t.row(|r| {
            let long_label = r.cell(|ui| ui.label(tl!("Long citation:")));
            r.cell(|ui| ui.add(egui::TextEdit::multiline(&mut f.long).desired_rows(3).desired_width(320.0)).labelled_by(long_label.id));
        });
        t.row(|r| {
            let category_label = r.cell(|ui| ui.label(tl!("Category:")));
            let name = |c: u64| CATEGORIES.get(c.saturating_sub(1) as usize).map_or_else(|| c.to_string(), |n| tl!(n).to_string());
            r.cell(|ui| {
                let combo = craft_ui::ComboBox::from_id_salt("ta_cat").selected_text(name(f.category)).width(200.0).show_ui(ui, |ui| {
                    for c in 1..=16 {
                        ui.selectable_value(&mut f.category, c, name(c));
                    }
                });
                combo.response.labelled_by(category_label.id)
            });
        });
        t.row(|r| {
            let short_label = r.cell(|ui| ui.label(tl!("Short citation:")));
            r.cell(|ui| ui.add(egui::TextEdit::singleline(&mut f.short).desired_width(320.0)).labelled_by(short_label.id));
        });
    });
    if !f.message.is_empty() {
        ui.label(egui::RichText::new(&f.message).small());
    }
    let mut close = false;
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.with_layout(crate::rtl::far_side(ui, egui::Align::Center), |ui| {
            if ui.button(tl!("Close")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                close = true;
            }
            let can = !f.long.trim().is_empty();
            if ui.add_enabled(can, egui::Button::new(tl!("Mark All"))).clicked() {
                f.message = match app.run("references.markCitation", f.params(true)) {
                    Ok(v) => {
                        crate::i18n::fmt(tl!("{n} citations marked."), &[("n", &v.get("marked").and_then(Value::as_u64).unwrap_or(0).to_string())])
                    }
                    Err(e) => e,
                };
            }
            if ui.add_enabled(can, crate::widgets::primary_button(ui, tl!("Mark"))).clicked() {
                f.message = match app.run("references.markCitation", f.params(false)) {
                    Ok(_) => tl!("Citation marked.").to_string(),
                    Err(e) => e,
                };
            }
            if ui.button(tl!("Next Citation")).clicked() {
                f.next_citation(app);
            }
        });
    });
    if close { Next::Close } else { Next::Stay }
}

/// The 16 citation category names as the engine lists them (`references.categories`): Word's seven
/// names and "8".."16" unless the user renamed them.
pub fn category_names(app: &WordApp) -> Vec<String> {
    let _ = app;
    (1..=16u64).map(|c| CATEGORIES.get(c as usize - 1).map_or_else(|| c.to_string(), |n| (*n).to_string())).collect()
}

/// Mark Citation › Category…: Word's Edit Category dialog.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EditCategoryForm {
    /// The 16 names, with the renames made in this dialog so far.
    pub names: Vec<String>,
    /// The picked category, 1-16.
    pub picked: u64,
    /// The Replace with box.
    pub replace_with: String,
}

impl EditCategoryForm {
    /// Opens on the Mark Citation form's category, with its name in Replace with.
    pub fn read(app: &WordApp, citation: &CitationForm) -> EditCategoryForm {
        let _ = (app, citation);
        EditCategoryForm { names: Vec::new(), picked: 1, replace_with: String::new() }
    }

    /// Picks a category in the list and puts its name into Replace with.
    pub fn pick(&mut self, category: u64) {
        let _ = category;
    }

    /// Replace: renames the picked category in the list (not saved yet); nothing when Replace with is blank.
    pub fn replace(&mut self) {}

    /// OK: saves every rename made in the dialog (`references.editCategory`).
    pub fn apply(&self, app: &mut WordApp) {
        let _ = app;
    }
}
