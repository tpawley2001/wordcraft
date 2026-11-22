use super::shell::{Next, go};
use super::{RefsDialog, Serialize, Ui, Value, WordApp, buttons, json, vec2};

// ---------------------------------------------------------------------------------------------
// Mark Citation

/// Word's names for citation categories 1–7 (8–16 have no name and show their number).
const CATEGORIES: [&str; 7] = ["Cases", "Statutes", "Other Authorities", "Rules", "Treatises", "Regulations", "Constitutional Provisions"];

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
    let mut category = false;
    crate::rtl::Table::new("ta").columns(2).spacing(vec2(10.0, 6.0)).show(ui, |t| {
        t.row(|r| {
            let long_label = r.cell(|ui| ui.label(tl!("Long citation:")));
            r.cell(|ui| ui.add(egui::TextEdit::multiline(&mut f.long).desired_rows(3).desired_width(320.0)).labelled_by(long_label.id));
        });
        t.row(|r| {
            let category_label = r.cell(|ui| ui.label(tl!("Category:")));
            let names = shown_category_names(app);
            let name = |c: u64| names.get(c.saturating_sub(1) as usize).cloned().unwrap_or_else(|| c.to_string());
            r.cell(|ui| {
                ui.horizontal(|ui| {
                    let combo = craft_ui::ComboBox::from_id_salt("ta_cat").selected_text(name(f.category)).width(200.0).show_ui(ui, |ui| {
                        for c in 1..=16 {
                            ui.selectable_value(&mut f.category, c, name(c));
                        }
                    });
                    combo.response.labelled_by(category_label.id);
                    if ui.button(tl!("Category…")).clicked() {
                        category = true;
                    }
                })
            });
        });
        t.row(|r| {
            let short_label = r.cell(|ui| ui.label(tl!("Short citation:")));
            r.cell(|ui| ui.add(egui::TextEdit::singleline(&mut f.short).desired_width(320.0)).labelled_by(short_label.id));
        });
    });
    if category {
        return go(RefsDialog::EditCategory { form: EditCategoryForm::read(app, f), citation: Box::new(f.clone()) });
    }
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
/// names and "8".."16" unless the user renamed them. Read from the session's preferences, where
/// `references.editCategory` keeps the renames, since drawing has no `&mut` app to run a command.
pub fn category_names(app: &WordApp) -> Vec<String> {
    (1..=16u32)
        .map(|c| match app.session.prefs.toa_categories.get(&c) {
            Some(name) => name.clone(),
            None => CATEGORIES.get(c as usize - 1).map_or_else(|| c.to_string(), |n| (*n).to_string()),
        })
        .collect()
}

/// [`category_names`] as the lists show them: Word's names in the interface language, the user's
/// renames as typed.
pub(super) fn shown_category_names(app: &WordApp) -> Vec<String> {
    category_names(app).into_iter().map(|n| if CATEGORIES.contains(&n.as_str()) { tl!(&n).to_string() } else { n }).collect()
}

/// Mark Citation › Category…: Word's Edit Category dialog.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditCategoryForm {
    /// The 16 names, with the renames made in this dialog so far.
    pub names: Vec<String>,
    /// The picked category, 1-16.
    pub picked: u64,
    /// The Replace with box.
    pub replace_with: String,
    /// The names as the dialog opened, so OK saves only what changed.
    #[serde(skip)]
    saved: Vec<String>,
}

impl EditCategoryForm {
    /// Opens on the Mark Citation form's category, with its name in Replace with.
    pub fn read(app: &WordApp, citation: &CitationForm) -> EditCategoryForm {
        let names = category_names(app);
        let mut f = EditCategoryForm { saved: names.clone(), names, picked: 1, replace_with: String::new() };
        f.pick(citation.category);
        f
    }

    /// Picks a category in the list and puts its name into Replace with.
    pub fn pick(&mut self, category: u64) {
        let category = category.clamp(1, 16);
        self.picked = category;
        self.replace_with = self.names.get(category as usize - 1).cloned().unwrap_or_default();
    }

    /// Whether Replace is enabled: Replace with is not blank.
    pub fn can_replace(&self) -> bool {
        !self.replace_with.trim().is_empty()
    }

    /// Replace: renames the picked category in the list (not saved yet); nothing when Replace with is blank.
    pub fn replace(&mut self) {
        if !self.can_replace() {
            return;
        }
        let name = self.replace_with.trim().to_string();
        if let Some(slot) = self.names.get_mut(self.picked.saturating_sub(1) as usize) {
            *slot = name;
        }
    }

    /// OK: saves every rename made in the dialog (`references.editCategory`); a refused one shows
    /// in the status bar.
    pub fn apply(&self, app: &mut WordApp) {
        for (i, (name, was)) in self.names.iter().zip(&self.saved).enumerate() {
            if name != was
                && let Err(e) = app.run("references.editCategory", json!({"category": i + 1, "name": name}))
            {
                app.status(e);
            }
        }
    }
}

/// Draws Edit Category: the 16 categories, Replace with, Replace, OK (saves the renames) and
/// Cancel; both go back to Mark Citation as it was.
pub(super) fn edit_category_ui(app: &mut WordApp, ui: &mut Ui, f: &mut EditCategoryForm, citation: &CitationForm) -> Next {
    let category_label = ui.label(tl!("Category:"));
    egui::ScrollArea::vertical().id_salt("ta_edit_cat").max_height(180.0).show(ui, |ui| {
        ui.set_min_width(240.0);
        for c in 1..=16u64 {
            let name = f.names.get(c as usize - 1).cloned().unwrap_or_default();
            let shown = if CATEGORIES.contains(&name.as_str()) { tl!(&name).to_string() } else { name };
            if ui.selectable_label(f.picked == c, shown).labelled_by(category_label.id).clicked() {
                f.pick(c);
            }
        }
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let replace_label = ui.label(tl!("Replace with:"));
        ui.add(egui::TextEdit::singleline(&mut f.replace_with).desired_width(240.0)).labelled_by(replace_label.id);
    });
    ui.add_space(4.0);
    if ui.add_enabled(f.can_replace(), egui::Button::new(tl!("Replace"))).clicked() {
        f.replace();
    }
    let (ok, cancel) = buttons(ui, tl!("OK"));
    if ok {
        f.apply(app);
        return go(RefsDialog::MarkCitation(citation.clone()));
    }
    if cancel {
        return go(RefsDialog::MarkCitation(citation.clone()));
    }
    Next::Stay
}

// ---------------------------------------------------------------------------------------------
// Edit Citation

/// The longest Pages entry Edit Citation takes.
const MAX_PAGES: usize = 255;

/// Right-click a citation › Edit Citation: the pages added to it and the parts it leaves out
/// (the CITATION field's `\p`, `\n`, `\y` and `\t` switches).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct EditCitationForm {
    pub pages: String,
    /// Suppress the author.
    pub author: bool,
    /// Suppress the year.
    pub year: bool,
    /// Suppress the title.
    pub title: bool,
    /// The cited source, as the field names it.
    pub tag: String,
}

impl EditCitationForm {
    /// The citation at the caret (`references.citationInfo`), or `None` when there is none.
    pub fn read(app: &mut WordApp) -> Option<EditCitationForm> {
        let v = app.session.run("references.citationInfo", &json!({})).ok()?;
        let flag = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
        let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
        Some(EditCitationForm { pages: text("pages"), author: flag("author"), year: flag("year"), title: flag("title"), tag: text("tag") })
    }

    /// `references.editCitation` parameters: all four values.
    pub fn params(&self) -> Value {
        json!({"pages": self.pages.trim(), "author": self.author, "year": self.year, "title": self.title})
    }
}

/// Draws Edit Citation: Add (Pages) and Suppress (Author, Year, Title), with OK running
/// `references.editCitation`. Returns whether the dialog closes.
pub fn edit_citation_ui(app: &mut WordApp, ui: &mut Ui, f: &mut EditCitationForm) -> bool {
    crate::widgets::section(ui, tl!("Add"), |ui| {
        ui.horizontal(|ui| {
            let pages_label = ui.label(tl!("Pages:"));
            ui.add(egui::TextEdit::singleline(&mut f.pages).char_limit(MAX_PAGES).desired_width(200.0)).labelled_by(pages_label.id);
        });
    });
    crate::widgets::section(ui, tl!("Suppress"), |ui| {
        ui.horizontal(|ui| {
            ui.checkbox(&mut f.author, tl!("Author"));
            ui.checkbox(&mut f.year, tl!("Year"));
            ui.checkbox(&mut f.title, tl!("Title"));
        });
    });
    let (ok, cancel) = buttons(ui, tl!("OK"));
    if ok && let Err(e) = app.run("references.editCitation", f.params()) {
        app.status(e);
    }
    ok || cancel
}
