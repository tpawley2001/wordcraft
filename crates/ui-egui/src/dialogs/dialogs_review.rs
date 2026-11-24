//! Review dialogs and the Restrict Editing pane (#412): Compare / Combine Documents (with the
//! More >> comparison settings), AutoCorrect Options (AutoCorrect, AutoFormat As You Type and
//! Math AutoCorrect) and the Restrict Editing side pane. Each ends by running a command
//! (`review.compare`, `review.combine`, `tools.autocorrect`, `review.restrict`), so scripts and
//! agents get the same result without them. Shown through [`crate::dialogs::Dialog::Review`] and
//! [`crate::panes`].

use egui::{Ui, vec2};
use serde::Serialize;
use serde_json::{Value, json};
use wordcraft_engine::Password;
use wordcraft_engine::cmd::tools::AutoCorrectPrefs;

use crate::WordApp;
use crate::theme::{Tokens, semibold};

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "form", rename_all = "camelCase")]
pub enum ReviewDialog {
    Compare(CompareForm),
    AutoCorrect(Box<AutoCorrectForm>),
}

impl ReviewDialog {
    pub fn name(&self) -> &'static str {
        match self {
            ReviewDialog::Compare(f) if f.combine => "combine",
            ReviewDialog::Compare(_) => "compare",
            ReviewDialog::AutoCorrect(_) => "autoCorrect",
        }
    }

    /// The window title (English; the caller translates it).
    pub fn title(&self) -> &'static str {
        match self {
            ReviewDialog::Compare(f) if f.combine => "Combine Documents",
            ReviewDialog::Compare(_) => "Compare Documents",
            ReviewDialog::AutoCorrect(_) => "AutoCorrect",
        }
    }
}

/// The dialog `ui.dialog` opens by `name`: `compare`, `combine` or `autoCorrect`.
/// `restrictEditing` opens the Restrict Editing pane instead (no dialog).
pub fn open(name: &str, app: &mut WordApp) -> Option<ReviewDialog> {
    Some(match name {
        "compare" | "combine" => ReviewDialog::Compare(CompareForm::new(app, name == "combine")),
        "autoCorrect" => ReviewDialog::AutoCorrect(Box::new(AutoCorrectForm::new(app))),
        "restrictEditing" => {
            app.restrict.open = true;
            return None;
        }
        _ => return None,
    })
}

/// Draws the dialog; returns true to close it.
pub fn body(app: &mut WordApp, ui: &mut Ui, d: &mut ReviewDialog) -> bool {
    match d {
        ReviewDialog::Compare(f) => compare_ui(app, ui, f),
        ReviewDialog::AutoCorrect(f) => autocorrect_ui(app, ui, f),
    }
}

/// OK / Cancel; returns (ok, cancel). `ok_enabled` greys OK out.
fn buttons(ui: &mut Ui, ok_enabled: bool) -> (bool, bool) {
    let mut r = (false, false);
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.with_layout(crate::rtl::far_side(ui, egui::Align::Center), |ui| {
            let (okb, cancelb) = crate::dialogs::ok_cancel_responses(
                ui,
                |ui| ui.add_enabled(ok_enabled, crate::widgets::primary_button(ui, tl!("OK"))),
                tl!("Cancel"),
            );
            if cancelb.clicked() || crate::dialogs::cancel_key_pressed(ui) {
                r.1 = true;
            }
            if okb.clicked() {
                r.0 = true;
            }
        });
    });
    r
}

fn heading(ui: &mut Ui, s: &str) {
    ui.add_space(6.0);
    ui.label(egui::RichText::new(tl!(s)).font(semibold(12.5)));
}

fn error(ui: &mut Ui, message: &str) {
    if !message.is_empty() {
        ui.label(egui::RichText::new(message).small().color(ui.visuals().error_fg_color));
    }
}

// ---------------------------------------------------------------------------------------------
// Compare / Combine

/// The comparison settings (More >>), in the order the dialog shows them, with their
/// `review.compare` parameter names.
pub const COMPARE_SETTINGS: [(&str, &str); 10] = [
    ("moves", "Moves"),
    ("comments", "Comments"),
    ("formatting", "Formatting"),
    ("caseChanges", "Case changes"),
    ("whiteSpace", "White space"),
    ("tables", "Tables"),
    ("headersFooters", "Headers and footers"),
    ("footnotes", "Footnotes and endnotes"),
    ("textBoxes", "Text boxes"),
    ("fields", "Fields"),
];

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareForm {
    pub combine: bool,
    /// The original is the open document (else the file `original`).
    pub original_current: bool,
    pub original: String,
    pub revised: String,
    /// Label changes with.
    pub author: String,
    /// More >> shown.
    pub more: bool,
    /// [`COMPARE_SETTINGS`], all on by default as in Word.
    pub settings: [bool; 10],
    pub character_level: bool,
    /// Show changes in: `original`, `revised` or `new`.
    pub show_in: String,
    pub message: String,
}

impl CompareForm {
    pub fn new(app: &WordApp, combine: bool) -> CompareForm {
        CompareForm {
            combine,
            original_current: true,
            original: String::new(),
            revised: String::new(),
            author: app.session.author.clone(),
            more: false,
            settings: [true; 10],
            character_level: false,
            show_in: "new".into(),
            message: String::new(),
        }
    }

    /// The `review.compare` / `review.combine` parameters; `None` until a revised document is
    /// chosen.
    pub fn params(&self) -> Option<Value> {
        let revised = self.revised.trim();
        if revised.is_empty() || (!self.original_current && self.original.trim().is_empty()) {
            return None;
        }
        let mut v = json!({
            "path": revised,
            "author": self.author.trim(),
            "level": if self.character_level { "character" } else { "word" },
            "showIn": self.show_in,
        });
        if !self.original_current {
            v["original"] = json!(self.original.trim());
        }
        for ((key, _), on) in COMPARE_SETTINGS.iter().zip(self.settings) {
            v[*key] = json!(on);
        }
        Some(v)
    }
}

/// Can this front end pick files (desktop), rather than only receive them (web)?
fn can_browse(app: &WordApp) -> bool {
    app.services.file_dialog.is_some() || app.services.pick_open.is_some()
}

/// Put a picked file into the open Compare dialog (`revised`: the revised document's box).
pub(crate) fn set_compare_path(app: &mut WordApp, revised: bool, path: String) {
    if let Some(crate::dialogs::Dialog::Review(d)) = app.dialog.as_mut()
        && let ReviewDialog::Compare(f) = &mut **d
    {
        if revised {
            f.revised = path;
        } else {
            f.original = path;
            f.original_current = false;
        }
    }
}

fn compare_ui(app: &mut WordApp, ui: &mut Ui, f: &mut CompareForm) -> bool {
    let browse = can_browse(app);
    let mut pick: Option<bool> = None;
    if !browse {
        ui.label(egui::RichText::new(tl!("Comparing with another file needs the desktop app.")).small().weak());
    }
    crate::rtl::Table::new("compare_files").columns(2).spacing(vec2(16.0, 4.0)).top().show(ui, |t| {
        t.row(|r| {
            r.cell(|ui| {
                crate::rtl::vertical(ui, |ui| {
                    heading(ui, "Original document");
                    ui.radio_value(&mut f.original_current, true, tl!("This document"));
                    ui.horizontal(|ui| {
                        // Empty visible label (the path field carries "Another file"); name the radio for the a11y check.
                        ui.radio_value(&mut f.original_current, false, "").on_hover_text(tl!("Another file"));
                        ui.add_enabled(browse, egui::TextEdit::singleline(&mut f.original).desired_width(170.0).hint_text(tl!("Another file")));
                        if ui.add_enabled(browse, egui::Button::new(tl!("Browse…"))).clicked() {
                            pick = Some(false);
                        }
                    });
                });
            });
            r.cell(|ui| {
                crate::rtl::vertical(ui, |ui| {
                    heading(ui, "Revised document");
                    ui.horizontal(|ui| {
                        ui.add_enabled(browse, egui::TextEdit::singleline(&mut f.revised).desired_width(170.0))
                            .on_hover_text(tl!("Revised document"));
                        if ui.add_enabled(browse, egui::Button::new(tl!("Browse…"))).clicked() {
                            pick = Some(true);
                        }
                    });
                    ui.horizontal(|ui| {
                        let lab = ui.label(tl!("Label changes with:"));
                        ui.add(egui::TextEdit::singleline(&mut f.author).desired_width(120.0)).labelled_by(lab.id);
                    });
                });
            });
        });
    });
    ui.add_space(4.0);
    if ui.button(crate::rtl::arrows(if f.more { tl!("<< Less") } else { tl!("More >>") })).clicked() {
        f.more = !f.more;
    }
    if f.more {
        heading(ui, "Comparison settings");
        crate::rtl::Table::new("compare_settings").columns(2).spacing(vec2(16.0, 2.0)).show(ui, |t| {
            for (pair, labels) in COMPARE_SETTINGS.chunks(2).enumerate() {
                t.row(|r| {
                    for (j, (_, label)) in labels.iter().enumerate() {
                        r.cell(|ui| {
                            if let Some(on) = f.settings.get_mut(pair * 2 + j) {
                                ui.checkbox(on, tl!(label));
                            }
                        });
                    }
                });
            }
        });
        ui.label(
            egui::RichText::new(tl!("Formatting, case changes, white space and tables are compared; the other settings are kept for later."))
                .small()
                .weak(),
        );
        crate::rtl::Table::new("compare_show").columns(2).spacing(vec2(24.0, 2.0)).top().show(ui, |t| {
            t.row(|r| {
                r.cell(|ui| {
                    // Not the grid's last column: it starts at the grid's minimum cell width, so
                    // text that wraps would wrap to that and keep the column that narrow (#6046).
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                    crate::rtl::vertical(ui, |ui| {
                        heading(ui, "Show changes at:");
                        ui.radio_value(&mut f.character_level, false, tl!("Word level"));
                        ui.radio_value(&mut f.character_level, true, tl!("Character level"));
                    });
                });
                r.cell(|ui| {
                    crate::rtl::vertical(ui, |ui| {
                        heading(ui, "Show changes in:");
                        for (v, l) in [("original", "Original document"), ("revised", "Revised document"), ("new", "New document")] {
                            ui.radio_value(&mut f.show_in, v.to_string(), tl!(l));
                        }
                    });
                });
            });
        });
    }
    if let Some(revised) = pick {
        // A blocking picker answers now, while this dialog is out of `app.dialog`: fill it here.
        if app.services.file_dialog.is_none()
            && let Some(pick_open) = &app.services.pick_open
        {
            if let Some(path) = pick_open("document") {
                if revised {
                    f.revised = path;
                } else {
                    f.original = path;
                    f.original_current = false;
                }
            }
        } else {
            let _ = app.ask_file(
                crate::file_dialogs::FileDialogRequest::Open { purpose: "document".into() },
                crate::file_dialogs::AfterPick::ComparePath { revised },
            );
        }
    }
    error(ui, &f.message);
    let params = f.params();
    let (ok, cancel) = buttons(ui, params.is_some());
    if ok && let Some(params) = params {
        let id = if f.combine { "review.combine" } else { "review.compare" };
        match app.run(id, params) {
            Ok(v) => {
                let n = v.get("changes").and_then(Value::as_u64).unwrap_or(0).to_string();
                app.status(crate::i18n::fmt(tl!("Compared: {changes} changes"), &[("changes", &n)]));
                return true;
            }
            Err(e) => {
                f.message = e;
                return false;
            }
        }
    }
    cancel
}

// ---------------------------------------------------------------------------------------------
// AutoCorrect Options

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoCorrectForm {
    /// 0 AutoCorrect, 1 AutoFormat As You Type, 2 Math AutoCorrect.
    pub tab: u8,
    /// The options as edited (applied on OK); the lists change at once, as in Word.
    pub options: AutoCorrectPrefs,
    /// Replace / With boxes.
    pub from: String,
    pub to: String,
    /// Exceptions shown, and the exception being typed.
    pub show_exceptions: bool,
    pub exception: String,
    /// Math AutoCorrect's Replace / With boxes.
    pub math_from: String,
    pub math_to: String,
    /// The Replace text the list last scrolled to.
    #[serde(skip)]
    pub math_scrolled: Option<String>,
    /// Recognized Functions… was pressed: the AutoCorrect dialog gives way to it.
    #[serde(skip)]
    pub open_functions: bool,
    pub message: String,
}

impl AutoCorrectForm {
    pub fn new(app: &WordApp) -> AutoCorrectForm {
        AutoCorrectForm {
            tab: 0,
            options: app.session.prefs.autocorrect.clone(),
            from: String::new(),
            to: String::new(),
            show_exceptions: false,
            exception: String::new(),
            math_from: String::new(),
            math_to: String::new(),
            math_scrolled: None,
            open_functions: false,
            message: String::new(),
        }
    }

    /// The `tools.autocorrect` switches.
    pub fn params(&self) -> Value {
        let o = &self.options;
        json!({
            "replaceText": o.replace_text,
            "twoInitialCaps": o.two_initial_caps,
            "capSentences": o.cap_sentences,
            "capCells": o.cap_cells,
            "capDays": o.cap_days,
            "capsLock": o.caps_lock,
            "smartQuotes": o.smart_quotes,
            "fractions": o.fractions,
            "ordinals": o.ordinals,
            "boldItalic": o.bold_italic,
            "dashes": o.dashes,
            "links": o.links,
            "bullets": o.bullets,
            "numbering": o.numbering,
            "borderLines": o.border_lines,
            "tabIndent": o.tab_indent,
            "headingStyles": o.heading_styles,
            "doubleSpacePeriod": o.double_space_period,
            "autoAddFirstLetter": o.auto_add_first_letter,
            "autoAddInitialCaps": o.auto_add_initial_caps,
            "mathReplaceText": o.math_replace_text,
            "mathOutside": o.math_outside,
        })
    }
}

/// Run a list change at once and take the lists it reports back.
fn list_change(app: &mut WordApp, f: &mut AutoCorrectForm, params: Value) -> bool {
    match app.run("tools.autocorrect", params) {
        Ok(_) => {
            let now = app.session.prefs.autocorrect.clone();
            f.options.entries = now.entries;
            f.options.removed = now.removed;
            f.options.exceptions = now.exceptions;
            f.options.exceptions_removed = now.exceptions_removed;
            f.options.math_entries = now.math_entries;
            f.options.math_removed = now.math_removed;
            f.message.clear();
            true
        }
        Err(e) => {
            f.message = e;
            false
        }
    }
}

fn autocorrect_ui(app: &mut WordApp, ui: &mut Ui, f: &mut AutoCorrectForm) -> bool {
    let names = [tl!("AutoCorrect").to_string(), tl!("AutoFormat As You Type").to_string(), tl!("Math AutoCorrect").to_string()];
    if let Some(k) = crate::widgets::dialog_tabs(ui, &names, f.tab as usize) {
        f.tab = k as u8;
    }
    ui.add_space(6.0);
    match f.tab {
        0 => autocorrect_tab(app, ui, f),
        1 => {
            let o = &mut f.options;
            heading(ui, "Replace as you type");
            ui.checkbox(&mut o.smart_quotes, tl!("Smart quotes instead of straight quotes"));
            ui.checkbox(&mut o.fractions, tl!("Fractions (1/2) as fraction characters (½)"));
            ui.checkbox(&mut o.ordinals, tl!("Ordinals (1st) as superscript"));
            ui.checkbox(&mut o.bold_italic, tl!("*Bold* and _italic_ as real formatting"));
            ui.checkbox(&mut o.dashes, tl!("Hyphens (--) as dashes (—)"));
            ui.checkbox(&mut o.links, tl!("Internet addresses as links"));
            ui.checkbox(&mut o.double_space_period, tl!("Add a period with double-space"));
            heading(ui, "Apply as you type");
            ui.checkbox(&mut o.bullets, tl!("Automatic bulleted lists"));
            ui.checkbox(&mut o.numbering, tl!("Automatic numbered lists"));
            ui.checkbox(&mut o.border_lines, tl!("Border lines"));
            ui.checkbox(&mut o.heading_styles, tl!("Built-in Heading styles"));
            heading(ui, "Automatically as you type");
            ui.checkbox(&mut o.tab_indent, tl!("Set left- and first-indent with tabs and backspaces"));
        }
        _ => math_tab(app, ui, f),
    }
    if f.open_functions {
        // Recognized Functions… opens over this dialog, which comes back as it was when it closes.
        f.open_functions = false;
        let back = crate::dialogs::Dialog::Review(Box::new(ReviewDialog::AutoCorrect(Box::new(f.clone()))));
        app.dialog = Some(crate::dialogs::Dialog::RecognizedFunctions { form: Box::new(FunctionsForm::new(app)), resume: Some(Box::new(back)) });
        return true;
    }
    error(ui, &f.message);
    let (ok, cancel) = buttons(ui, true);
    if ok {
        if let Err(e) = app.run("tools.autocorrect", f.params()) {
            f.message = e;
            return false;
        }
        return true;
    }
    cancel
}

/// Draws AutoCorrect's capitalization and replacement checkboxes, the replace list with its
/// filter and add, replace and delete actions, and the exceptions editor.
fn autocorrect_tab(app: &mut WordApp, ui: &mut Ui, f: &mut AutoCorrectForm) {
    let o = &mut f.options;
    ui.checkbox(&mut o.two_initial_caps, tl!("Correct TWo INitial CApitals"));
    ui.checkbox(&mut o.cap_sentences, tl!("Capitalize first letter of sentences"));
    ui.horizontal(|ui| {
        ui.add_space(18.0);
        if ui.small_button(tl!("Exceptions…")).clicked() {
            f.show_exceptions = !f.show_exceptions;
        }
    });
    if f.show_exceptions {
        exceptions(app, ui, f);
    }
    let o = &mut f.options;
    ui.checkbox(&mut o.cap_cells, tl!("Capitalize first letter of table cells"));
    ui.checkbox(&mut o.cap_days, tl!("Capitalize names of days"));
    ui.checkbox(&mut o.caps_lock, tl!("Correct accidental usage of cAPS LOCK key"));
    ui.checkbox(&mut o.replace_text, tl!("Replace text as you type"));
    crate::rtl::Table::new("ac_boxes").columns(2).spacing(vec2(8.0, 2.0)).show(ui, |t| {
        let (replace_label, with_label) = t.row(|r| (r.cell(|ui| ui.label(tl!("Replace:"))), r.cell(|ui| ui.label(tl!("With:")))));
        t.row(|r| {
            r.cell(|ui| ui.add(egui::TextEdit::singleline(&mut f.from).desired_width(110.0)).labelled_by(replace_label.id));
            r.cell(|ui| ui.add(egui::TextEdit::singleline(&mut f.to).desired_width(260.0)).labelled_by(with_label.id));
        });
    });
    // The list, filtered to what's typed in Replace (as Word scrolls to it).
    // Symbol-font entries (Word's Wingdings arrows) show a Unicode look-alike: the interface
    // fonts have no glyph for their private-use characters.
    let list: Vec<(String, String, bool)> =
        f.options.list().into_iter().map(|(a, b, builtin)| (a, wordcraft_engine::cmd::tools::symbol_display_text(&b), builtin)).collect();
    let typed = f.from.trim().to_lowercase();
    let mut picked: Option<(String, String)> = None;
    egui::ScrollArea::vertical().id_salt("ac_list").max_height(170.0).auto_shrink([false, true]).show(ui, |ui| {
        if !list.iter().any(|(a, _, _)| typed.is_empty() || a.to_lowercase().starts_with(&typed)) {
            // #3036: the filter matches nothing — say so instead of showing an empty box.
            ui.label(egui::RichText::new(tl!("(none)")).small().color(Tokens::get(ui.ctx()).text_dim));
        }
        crate::rtl::Table::new("ac_list_grid").columns(2).spacing(vec2(8.0, 1.0)).striped(true).show(ui, |t| {
            for (a, b, _) in list.iter().filter(|(a, _, _)| typed.is_empty() || a.to_lowercase().starts_with(&typed)).take(500) {
                let selected = f.from == *a;
                t.row(|r| {
                    r.cell(|ui| {
                        if ui.add_sized(vec2(110.0, 16.0), egui::Button::selectable(selected, a.as_str())).clicked() {
                            picked = Some((a.clone(), b.clone()));
                        }
                    });
                    r.cell(|ui| ui.label(b.as_str()));
                });
            }
        });
    });
    if let Some((a, b)) = picked {
        f.from = a;
        f.to = b;
    }
    let exists = list.iter().any(|(a, _, _)| *a == f.from);
    let same = list.iter().any(|(a, b, _)| *a == f.from && *b == f.to);
    ui.horizontal(|ui| {
        let label = if exists { tl!("Replace") } else { tl!("Add") };
        if ui.add_enabled(!f.from.trim().is_empty() && !same, egui::Button::new(label)).clicked() {
            let p = json!({"add": {"from": f.from, "to": f.to}});
            if list_change(app, f, p) {
                f.from.clear();
                f.to.clear();
            }
        }
        if ui.add_enabled(exists, egui::Button::new(tl!("Delete"))).clicked() {
            let p = json!({"delete": f.from});
            if list_change(app, f, p) {
                f.from.clear();
                f.to.clear();
            }
        }
    });
}

fn exceptions(app: &mut WordApp, ui: &mut Ui, f: &mut AutoCorrectForm) {
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.checkbox(&mut f.options.auto_add_first_letter, tl!("Automatically add words to list (First Letter)"));
        ui.checkbox(&mut f.options.auto_add_initial_caps, tl!("Automatically add words to list (INitial CAps)"));
        ui.label(tl!("Don't capitalize after:"));
        let list = f.options.exception_list();
        let mut picked = None;
        egui::ScrollArea::vertical().id_salt("ac_exceptions").max_height(90.0).auto_shrink([false, true]).show(ui, |ui| {
            for e in &list {
                if ui.add(egui::Button::selectable(f.exception == *e, e.as_str())).clicked() {
                    picked = Some(e.clone());
                }
            }
        });
        if let Some(e) = picked {
            f.exception = e;
        }
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut f.exception).desired_width(110.0));
            let known = list.contains(&f.exception.trim().to_lowercase());
            if ui.add_enabled(!f.exception.trim().is_empty() && !known, egui::Button::new(tl!("Add"))).clicked() {
                let p = json!({"addException": f.exception});
                if list_change(app, f, p) {
                    f.exception.clear();
                }
            }
            if ui.add_enabled(known, egui::Button::new(tl!("Delete"))).clicked() {
                let p = json!({"deleteException": f.exception});
                if list_change(app, f, p) {
                    f.exception.clear();
                }
            }
        });
    });
}

/// Math AutoCorrect, laid out as Word's: the two switches (applied on OK), Replace and With,
/// the list (typing in Replace scrolls to the first entry starting with it; a click fills both
/// boxes), Add or Replace and Delete (at once, as in Word) and Recognized Functions….
fn math_tab(app: &mut WordApp, ui: &mut Ui, f: &mut AutoCorrectForm) {
    ui.checkbox(&mut f.options.math_outside, tl!("Use Math AutoCorrect rules outside of math regions"));
    ui.checkbox(&mut f.options.math_replace_text, tl!("Replace text as you type"));
    crate::rtl::Table::new("ac_math_boxes").columns(2).spacing(vec2(8.0, 2.0)).show(ui, |t| {
        let (replace_label, with_label) = t.row(|r| (r.cell(|ui| ui.label(tl!("Replace:"))), r.cell(|ui| ui.label(tl!("With:")))));
        t.row(|r| {
            r.cell(|ui| ui.add(egui::TextEdit::singleline(&mut f.math_from).desired_width(140.0)).labelled_by(replace_label.id));
            r.cell(|ui| ui.add(egui::TextEdit::singleline(&mut f.math_to).desired_width(230.0)).labelled_by(with_label.id));
        });
    });
    let list = f.options.math().list();
    // The first entry starting with what's typed in Replace is selected and scrolled to.
    let typed = f.math_from.clone();
    let first = (!typed.is_empty()).then(|| list.iter().position(|(n, _, _)| n.starts_with(typed.as_str()))).flatten();
    let scroll = f.math_scrolled.as_deref() != Some(typed.as_str());
    f.math_scrolled = Some(typed);
    let mut picked: Option<(String, String)> = None;
    let row_h = 18.0;
    let mut area = egui::ScrollArea::vertical().id_salt("ac_math").max_height(200.0).auto_shrink([false, true]);
    if scroll && let Some(i) = first {
        area = area.vertical_scroll_offset(i as f32 * (row_h + ui.spacing().item_spacing.y));
    }
    area.show_rows(ui, row_h, list.len(), |ui, rows| {
        for (i, (name, value, _)) in list.iter().enumerate().skip(rows.start).take(rows.len()) {
            ui.horizontal(|ui| {
                let selected = first == Some(i) || f.math_from == *name;
                if ui.add_sized(vec2(140.0, row_h), egui::Button::selectable(selected, name.as_str())).clicked() {
                    picked = Some((name.clone(), value.clone()));
                }
                ui.label(value.as_str());
            });
        }
    });
    if let Some((name, value)) = picked {
        f.math_from = name.clone();
        f.math_to = value;
        f.math_scrolled = Some(name);
    }
    let exists = list.iter().any(|(n, _, _)| *n == f.math_from);
    let same = list.iter().any(|(n, v, _)| *n == f.math_from && *v == f.math_to);
    ui.horizontal(|ui| {
        let label = if exists { tl!("Replace") } else { tl!("Add") };
        let can_add = wordcraft_doc::math_autocorrect::valid_name(&f.math_from) && wordcraft_doc::math_autocorrect::valid_value(&f.math_to);
        if ui.add_enabled(can_add && !same, egui::Button::new(label)).clicked() {
            math_add(app, f);
        }
        if ui.add_enabled(exists, egui::Button::new(tl!("Delete"))).clicked() {
            math_delete(app, f);
        }
        if ui.button(tl!("Recognized Functions…")).clicked() {
            f.open_functions = true;
        }
    });
}

/// Math AutoCorrect's Add (or Replace): the Replace / With boxes become an entry.
pub(crate) fn math_add(app: &mut WordApp, f: &mut AutoCorrectForm) -> bool {
    let p = json!({"mathAdd": {"from": f.math_from, "to": f.math_to}});
    let done = list_change(app, f, p);
    if done {
        f.math_from.clear();
        f.math_to.clear();
    }
    done
}

/// Math AutoCorrect's Delete: the entry named in Replace goes.
pub(crate) fn math_delete(app: &mut WordApp, f: &mut AutoCorrectForm) -> bool {
    let p = json!({"mathDelete": f.math_from});
    let done = list_change(app, f, p);
    if done {
        f.math_from.clear();
        f.math_to.clear();
    }
    done
}

/// Recognized Math Functions: the names typing sets upright as functions in equations. Add and
/// Delete change the list shown; OK applies them (`tools.autocorrect`'s `addFunction` and
/// `deleteFunction`), Cancel forgets them.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FunctionsForm {
    /// The name box.
    pub name: String,
    /// The list as edited.
    pub functions: Vec<String>,
    /// The changes to apply on OK, in order: `(add, name)`.
    pub changes: Vec<(bool, String)>,
    pub message: String,
}

impl FunctionsForm {
    pub fn new(app: &WordApp) -> FunctionsForm {
        let functions = app.session.prefs.autocorrect.math().functions().into_iter().map(str::to_string).collect();
        FunctionsForm { name: String::new(), functions, changes: Vec::new(), message: String::new() }
    }

    /// Add the name in the box to the list (applied on OK).
    pub fn add(&mut self) {
        let name = self.name.trim().to_string();
        if !wordcraft_doc::math_autocorrect::valid_function(&name) {
            self.message = tl!("A function name is letters only (up to 31).").to_string();
            return;
        }
        if !self.functions.contains(&name) {
            self.functions.push(name.clone());
            self.changes.push((true, name));
        }
        self.name.clear();
        self.message.clear();
    }

    /// Delete the name in the box from the list (applied on OK).
    pub fn delete(&mut self) {
        let name = self.name.trim().to_string();
        if let Some(i) = self.functions.iter().position(|f| *f == name) {
            self.functions.remove(i);
            self.changes.push((false, name));
            self.name.clear();
        }
    }

    /// Apply the changes; `Err` with the first command error.
    pub fn apply(&self, app: &mut WordApp) -> Result<(), String> {
        for (add, name) in &self.changes {
            let key = if *add { "addFunction" } else { "deleteFunction" };
            app.run("tools.autocorrect", json!({ key: name }))?;
        }
        Ok(())
    }
}

/// Draws Recognized Math Functions; returns true to close.
pub fn functions_ui(app: &mut WordApp, ui: &mut Ui, f: &mut FunctionsForm) -> bool {
    ui.add(egui::TextEdit::singleline(&mut f.name).desired_width(200.0));
    let mut picked = None;
    egui::ScrollArea::vertical().id_salt("ac_functions").max_height(200.0).auto_shrink([false, true]).show(ui, |ui| {
        for name in &f.functions {
            if ui.add(egui::Button::selectable(f.name == *name, name.as_str())).clicked() {
                picked = Some(name.clone());
            }
        }
    });
    if let Some(name) = picked {
        f.name = name;
    }
    let known = f.functions.iter().any(|n| *n == f.name.trim());
    ui.horizontal(|ui| {
        if ui.add_enabled(!f.name.trim().is_empty() && !known, egui::Button::new(tl!("Add"))).clicked() {
            f.add();
        }
        if ui.add_enabled(known, egui::Button::new(tl!("Delete"))).clicked() {
            f.delete();
        }
    });
    error(ui, &f.message);
    let (ok, cancel) = buttons(ui, true);
    if ok {
        if let Err(e) = f.apply(app) {
            f.message = e;
            return false;
        }
        return true;
    }
    cancel
}

// ---------------------------------------------------------------------------------------------
// Restrict Editing pane

/// The Restrict Editing pane's own state: what is being set up before protection starts, and
/// the passwords being typed.
#[derive(Clone, Debug, Default)]
pub struct RestrictPane {
    pub open: bool,
    /// 1. Formatting restrictions: limit formatting to a selection of styles.
    pub formatting: bool,
    /// Its style list shown, and the styles allowed (by id); `None` until first shown (all).
    pub show_styles: bool,
    pub allowed: Option<Vec<String>>,
    /// Ordered source names are window-owned; labels are translated live when drawn.
    pub(crate) styles: RestrictStyleCache,
    /// 2. Editing restrictions on, and which (index into [`EDIT_MODES`]).
    pub editing: bool,
    pub mode: usize,
    /// 3. Asking for the password to start (or to stop) protection.
    pub asking: bool,
    pub password: Password,
    pub confirm: Password,
    pub message: String,
    /// Filling in forms › Select sections…: the Section Protection dialog's check boxes while it
    /// is open (one per section, checked = protected).
    pub sections: Option<Vec<bool>>,
}

/// The editing restrictions, with their `review.restrict` modes.
pub const EDIT_MODES: [(&str, &str); 4] =
    [("readOnly", "No changes (read only)"), ("trackedChanges", "Tracked changes"), ("comments", "Comments"), ("forms", "Filling in forms")];

type RestrictStyleRows = std::sync::Arc<Vec<(String, String)>>;

/// Reuse the pane's ordered metadata while the document identity and revision are unchanged.
#[derive(Clone, Debug, Default)]
pub(crate) struct RestrictStyleCache {
    stamp: Option<(u64, u64)>,
    rows: RestrictStyleRows,
}

/// The styles the formatting restriction lists: paragraph and character styles not hidden.
fn listed_styles(app: &WordApp, cache: &mut RestrictStyleCache) -> RestrictStyleRows {
    let stamp = (app.session.document_id(), app.session.rev());
    if cache.stamp == Some(stamp) {
        return cache.rows.clone();
    }
    #[cfg(test)]
    RESTRICT_LIST_BUILDS.with(|n| n.set(n.get() + 1));
    use wordcraft_doc::StyleKind;
    let mut v: Vec<(String, String)> = app
        .session
        .doc
        .styles
        .styles
        .iter()
        .filter(|s| matches!(s.kind, StyleKind::Paragraph | StyleKind::Character) && !s.hidden)
        .map(|s| (s.id.clone(), if s.name.is_empty() { s.id.clone() } else { s.name.clone() }))
        .collect();
    v.sort_by_key(|a| a.1.to_lowercase());
    cache.rows = std::sync::Arc::new(v);
    cache.stamp = Some(stamp);
    cache.rows.clone()
}

#[cfg(test)]
thread_local! {
    static RESTRICT_LIST_BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod restrict_cache_tests;

pub fn restrict_pane(app: &mut WordApp, ui: &mut Ui) {
    let mut st = std::mem::take(&mut app.restrict);
    let enforced = app.session.doc.settings.protection.clone();
    egui::ScrollArea::vertical().id_salt("restrict_pane").show(ui, |ui| match &enforced {
        Some(mode) => enforced_ui(app, ui, &mut st, mode),
        None => setup_ui(app, ui, &mut st),
    });
    app.restrict = st;
}

fn setup_ui(app: &mut WordApp, ui: &mut Ui, st: &mut RestrictPane) {
    heading(ui, "1. Formatting restrictions");
    ui.checkbox(&mut st.formatting, tl!("Limit formatting to a selection of styles"));
    if st.formatting && ui.small_button(tl!("Settings…")).clicked() {
        st.show_styles = !st.show_styles;
    }
    let styles = listed_styles(app, &mut st.styles);
    if st.allowed.is_none() {
        // Start from the document's own locked styles.
        let doc = &app.session.doc.styles;
        st.allowed = Some(styles.iter().filter(|(id, _)| !doc.get(id).is_some_and(|s| s.locked)).map(|(id, _)| id.clone()).collect());
    }
    if st.formatting && st.show_styles {
        let allowed = st.allowed.get_or_insert_with(Vec::new);
        ui.label(egui::RichText::new(tl!("Checked styles are allowed:")).small());
        ui.horizontal_wrapped(|ui| {
            if ui.small_button(tl!("All")).clicked() {
                *allowed = styles.iter().map(|(id, _)| id.clone()).collect();
            }
            if ui.small_button(tl!("None")).clicked() {
                allowed.clear();
            }
        });
        // Keep the ordered selection for commands, but query membership once per row.
        let mut allowed_ids: std::collections::HashSet<String> = allowed.iter().cloned().collect();
        egui::ScrollArea::vertical().id_salt("restrict_styles").max_height(160.0).show(ui, |ui| {
            for (id, name) in styles.iter() {
                let mut on = allowed_ids.contains(id);
                if ui.checkbox(&mut on, tl!(name.as_str())).changed() {
                    if on {
                        allowed.push(id.clone());
                        allowed_ids.insert(id.clone());
                    } else {
                        allowed.retain(|x| x != id);
                        allowed_ids.remove(id);
                    }
                }
            }
        });
    }
    if st.formatting && st.show_styles {
        formatting_switches(app, ui, st, false);
    }
    heading(ui, "2. Editing restrictions");
    let editing = ui.checkbox(&mut st.editing, tl!("Only allow this kind of editing:"));
    ui.add_enabled_ui(st.editing, |ui| {
        let current = EDIT_MODES.get(st.mode).map(|m| m.1).unwrap_or("");
        let combo =
            craft_ui::ComboBox::from_id_salt("restrict_mode").selected_text(tl!(current)).width(ui.available_width().min(220.0)).show_ui(ui, |ui| {
                for (i, (_, label)) in EDIT_MODES.iter().enumerate() {
                    ui.selectable_value(&mut st.mode, i, tl!(label));
                }
            });
        combo.response.labelled_by(editing.id);
    });
    let mode = EDIT_MODES.get(st.mode).map(|m| m.0).unwrap_or("readOnly");
    if st.editing && mode == "forms" && app.session.doc.sections().len() > 1 {
        if ui.button(tl!("Select sections…")).clicked() {
            st.sections = Some(app.session.doc.sections().iter().map(|(_, x)| x.form_prot != Some(false)).collect());
        }
        section_protection(app, ui, st);
    }
    if st.editing && matches!(mode, "readOnly" | "comments") {
        heading(ui, "Exceptions (optional)");
        ui.label(egui::RichText::new(tl!("Select text, then tick who can still edit it.")).small());
        let (a, b) = app.session.sel.ordered();
        let inside = app.session.doc.perm_ranges().iter().any(|r| r.everyone() && r.start <= a && b <= r.end && r.start.story == a.story);
        let mut everyone = inside;
        let can = inside || a != b;
        if ui.add_enabled_ui(can, |ui| ui.checkbox(&mut everyone, tl!("Everyone"))).inner.changed() {
            let p = if everyone { json!({"exception": "add"}) } else { json!({"exception": "remove"}) };
            if let Err(e) = app.run("review.restrict", p) {
                st.message = e;
            }
        }
    }
    heading(ui, "3. Start enforcement");
    let ready = st.formatting || st.editing;
    if !st.asking {
        if ui.add_enabled(ready, egui::Button::new(tl!("Start Enforcing Protection"))).clicked() {
            st.asking = true;
            st.message.clear();
        }
    } else {
        ui.label(egui::RichText::new(tl!("The password is optional; without it anyone can stop the protection.")).small());
        passwords(ui, st, true);
        ui.horizontal_wrapped(|ui| {
            // macOS puts Cancel before OK.
            let mac = cfg!(target_os = "macos");
            let mut cancel = mac && ui.button(tl!("Cancel")).clicked();
            if ui.button(tl!("OK")).clicked() {
                if st.password != st.confirm {
                    st.message = tl!("The passwords don't match.").to_string();
                    st.confirm.as_mut_string().clear();
                } else {
                    let mut p =
                        json!({"mode": if st.editing { mode } else { "none" }, "formatting": st.formatting, "password": st.password.as_str()});
                    if st.formatting {
                        let allowed: std::collections::HashSet<&str> = st.allowed.iter().flatten().map(String::as_str).collect();
                        p["lockedStyles"] =
                            json!(styles.iter().filter(|(id, _)| !allowed.contains(id.as_str())).map(|(id, _)| id.clone()).collect::<Vec<_>>());
                    }
                    match app.run("review.restrict", p) {
                        Ok(_) => {
                            st.asking = false;
                            st.message.clear();
                        }
                        Err(e) => st.message = e,
                    }
                    st.password = Password::default();
                    st.confirm = Password::default();
                }
            }
            cancel |= !mac && ui.button(tl!("Cancel")).clicked();
            if cancel {
                st.asking = false;
                st.password = Password::default();
                st.confirm = Password::default();
            }
        });
    }
    error(ui, &st.message);
}

/// Section Protection (Filling in forms › Select sections…): a check box per section; OK runs
/// `review.restrict` with `"sections"`, Cancel (or Escape) leaves them as they were.
fn section_protection(app: &mut WordApp, ui: &mut Ui, st: &mut RestrictPane) {
    let Some(flags) = st.sections.as_mut() else { return };
    let mut answer = None;
    let modal = egui::Modal::new(egui::Id::unique("wordcraft.sectionProtection")).show(ui.ctx(), |ui| {
        ui.set_max_width(320.0);
        ui.heading(tl!("Section Protection"));
        ui.label(tl!("Protected sections:"));
        egui::ScrollArea::vertical().id_salt("section_protection").max_height(240.0).show(ui, |ui| {
            for (i, on) in flags.iter_mut().enumerate() {
                let name = crate::i18n::fmt(tl!("Section {n}"), &[("n", &(i + 1).to_string())]);
                ui.checkbox(on, name);
            }
        });
        ui.add_space(8.0);
        ui.with_layout(crate::rtl::far_side(ui, egui::Align::Center), |ui| {
            let (okb, cancelb) = crate::dialogs::ok_cancel_responses(ui, |ui| ui.add(crate::widgets::primary_button(ui, tl!("OK"))), tl!("Cancel"));
            if okb.clicked() {
                answer = Some(true);
            }
            if cancelb.clicked() {
                answer = Some(false);
            }
        });
    });
    if modal.should_close() {
        answer = answer.or(Some(false));
    }
    match answer {
        Some(true) => {
            let list = st.sections.take().unwrap_or_default();
            if let Err(e) = app.run("review.restrict", json!({"sections": list})) {
                st.message = e;
            }
        }
        Some(false) => st.sections = None,
        None => {}
    }
}

/// Each label above its field, so both fit the narrowest pane.
fn passwords(ui: &mut Ui, st: &mut RestrictPane, confirm: bool) {
    let width = ui.available_width().min(220.0);
    let label = ui.label(tl!("Password:"));
    ui.add(egui::TextEdit::singleline(st.password.as_mut_string()).password(true).desired_width(width)).labelled_by(label.id);
    if confirm {
        let label = ui.label(tl!("Confirm password:"));
        ui.add(egui::TextEdit::singleline(st.confirm.as_mut_string()).password(true).desired_width(width)).labelled_by(label.id);
    }
}

fn formatting_switches(app: &mut WordApp, ui: &mut Ui, st: &mut RestrictPane, enforced: bool) {
    let settings = &app.session.doc.settings;
    let values = [
        (settings.auto_format_override, "autoFormatOverride", tl!("Allow AutoFormat to override formatting restrictions")),
        (settings.style_lock_theme, "blockTheme", tl!("Block Theme or Scheme switching")),
        (settings.style_lock_qf_set, "blockStyleSet", tl!("Block Quick Style Set switching")),
    ];
    ui.add_enabled_ui(!enforced, |ui| {
        for (mut on, param, label) in values {
            if ui.checkbox(&mut on, label).changed()
                && let Err(e) = app.run("review.restrict", json!({param: on}))
            {
                st.message = e;
            }
        }
    });
}

fn enforced_ui(app: &mut WordApp, ui: &mut Ui, st: &mut RestrictPane, mode: &str) {
    if app.session.doc.settings.protect_formatting {
        formatting_switches(app, ui, st, true);
    }
    ui.label(tl!("Editing in this document is restricted."));
    ui.add_space(4.0);
    let what = match mode {
        "readOnly" => "The document is read only, except for regions marked editable.",
        "comments" => "Only comments can be added, except in regions marked editable.",
        "trackedChanges" => "Every change is recorded as a tracked change.",
        "forms" => "Only form fields can be filled in.",
        _ => "Only the allowed styles can be applied.",
    };
    ui.label(egui::RichText::new(tl!(what)).small());
    // The engine's command decides whether there is a region to find (`review.nextEditableRegion`).
    if app.session.why_disabled("review.nextEditableRegion").is_none() {
        ui.add_space(6.0);
        if ui.button(tl!("Find Next Editable Region")).clicked() && app.run("review.nextEditableRegion", json!({})).is_ok() {
            app.canvas.want_focus = true;
        }
    }
    ui.add_space(10.0);
    let has_password = !app.session.doc.settings.protect_hash.is_empty();
    if !st.asking {
        if ui.button(tl!("Stop Protection")).clicked() {
            if has_password {
                st.asking = true;
                st.message.clear();
            } else {
                stop(app, st);
            }
        }
    } else {
        ui.label(egui::RichText::new(tl!("Type the password to stop the protection.")).small());
        passwords(ui, st, false);
        ui.horizontal_wrapped(|ui| {
            // macOS puts Cancel before OK.
            let mac = cfg!(target_os = "macos");
            let cancel_first = mac && ui.button(tl!("Cancel")).clicked();
            if ui.button(tl!("OK")).clicked() {
                stop(app, st);
            }
            if cancel_first || (!mac && ui.button(tl!("Cancel")).clicked()) {
                st.asking = false;
                st.password = Password::default();
            }
        });
    }
    error(ui, &st.message);
}

fn stop(app: &mut WordApp, st: &mut RestrictPane) {
    let r = app.run("review.restrict", json!({"stop": true, "password": st.password.as_str()}));
    st.password = Password::default();
    match r {
        Ok(_) => {
            st.asking = false;
            st.message.clear();
        }
        Err(e) if e.contains(wordcraft_engine::cmd::protect::UNSUPPORTED_PASSWORD) => {
            st.message = tl!("This password type isn't supported.").to_string();
        }
        Err(e) => st.message = e,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use wordcraft_engine::Session;

    use super::*;
    use crate::{Services, WordApp};

    fn app(text: &str) -> WordApp {
        WordApp::new(Session::new(wordcraft_doc::Document::from_text(text)), Services::default())
    }

    #[test]
    fn autocorrect_entries_persist_in_prefs_and_junk_is_ignored() {
        let mut a = app("");
        a.run("tools.autocorrect", json!({"add": {"from": "brb", "to": "be right back"}, "capDays": false})).unwrap();
        let saved = serde_json::to_string(&a.prefs()).unwrap();
        let mut b = app("");
        b.apply_prefs(serde_json::from_str(&saved).unwrap());
        assert_eq!(b.session.prefs.autocorrect.replacement("brb").as_deref(), Some("be right back"));
        assert!(!b.session.prefs.autocorrect.cap_days);
        for c in "brb ".chars() {
            b.session.run("text.insert", &json!({"text": c.to_string()})).unwrap();
        }
        assert_eq!(b.session.doc.plain_text(wordcraft_doc::StoryRef::Body), "Be right back ");
        // A damaged AutoCorrect section reads as the defaults; the rest of the file still loads.
        let mut v: Value = serde_json::from_str(&saved).unwrap();
        v["editing"]["autocorrect"] = json!({"entries": 7, "capDays": "x"});
        v["author"] = json!("Ada");
        let mut c = app("");
        c.apply_prefs(serde_json::from_value(v).unwrap());
        assert_eq!(c.session.prefs.autocorrect, AutoCorrectPrefs::default());
        assert_eq!(c.session.author, "Ada");
        // Hostile entries are dropped on load.
        let mut v: Value = serde_json::from_str(&saved).unwrap();
        v["editing"]["autocorrect"]["entries"] = json!([["", "x"], ["ok", "fine"], ["ok", "dup"], ["a\nb", "x"]]);
        let mut d = app("");
        d.apply_prefs(serde_json::from_value(v).unwrap());
        assert_eq!(d.session.prefs.autocorrect.entries, vec![("ok".to_string(), "fine".to_string())]);
    }

    #[test]
    fn dialogs_open_by_name_and_run_their_commands() {
        let mut a = app("Original text.");
        a.run("review.compare", json!({})).unwrap();
        assert_eq!(a.dialog.as_ref().map(|d| d.name()), Some("compare"));
        a.run("review.combine", json!({})).unwrap();
        assert_eq!(a.dialog.as_ref().map(|d| d.name()), Some("combine"));
        a.run("tools.autocorrect", json!({})).unwrap();
        assert_eq!(a.dialog.as_ref().map(|d| d.name()), Some("autoCorrect"));
        a.dialog = None;
        // Restrict Editing without settings opens the pane and protects nothing.
        a.run("review.restrict", json!({})).unwrap();
        assert!(a.restrict.open && a.dialog.is_none());
        assert!(a.session.doc.settings.protection.is_none());
        // The form's parameters carry every comparison setting.
        let mut f = CompareForm::new(&a, false);
        assert!(f.params().is_none());
        f.revised = "/tmp/revised.docx".into();
        f.settings[3] = false;
        let p = f.params().unwrap();
        assert_eq!(p["caseChanges"], false);
        assert_eq!(p["showIn"], "new");
        assert!(p.get("original").is_none());
    }

    /// #3036: the Replace list says so when the filter matches nothing instead of going blank.
    #[test]
    fn the_autocorrect_list_says_when_the_filter_matches_nothing() {
        let mut app = app("");
        app.session.prefs.autocorrect.entries.push(("brb".to_string(), "be right back".to_string()));
        app.run("tools.autocorrect", json!({})).unwrap();
        let texts = |h: &egui_kittest::Harness<'static, WordApp>| -> Vec<String> {
            h.output()
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                    _ => None,
                })
                .collect()
        };
        let mut h = egui_kittest::Harness::builder().with_size(vec2(1440.0, 900.0)).build_ui_state(
            |ui, app: &mut WordApp| {
                let ctx = ui.ctx().clone();
                app.logic(&ctx);
                app.ui(ui);
            },
            app,
        );
        for _ in 0..4 {
            h.step();
        }
        assert!(!texts(&h).iter().any(|t| t.contains("(none)")), "entries show, no hint");
        match &mut h.state_mut().dialog {
            Some(crate::dialogs::Dialog::Review(d)) => match &mut **d {
                ReviewDialog::AutoCorrect(f) => f.from = "zzz".to_string(),
                _ => panic!("the AutoCorrect form is open"),
            },
            _ => panic!("the AutoCorrect dialog is open"),
        }
        for _ in 0..2 {
            h.step();
        }
        assert!(texts(&h).iter().any(|t| t.contains("(none)")), "no matches: the hint shows");
    }

    /// #6046: Compare › More shows "Show changes at:" and its two choices each on one line. The
    /// column is not the grid's last, so it first gets the grid's minimum cell width; wrapped to
    /// that, its text broke after every few letters and the column stayed that narrow.
    #[test]
    fn compare_more_keeps_the_show_changes_at_column_on_one_line() {
        use egui_kittest::kittest::Queryable;
        let mut app = app("Original text.");
        app.run("review.compare", json!({})).unwrap();
        let mut h = egui_kittest::Harness::builder().with_size(vec2(1440.0, 900.0)).build_ui_state(
            |ui, app: &mut WordApp| {
                let ctx = ui.ctx().clone();
                app.logic(&ctx);
                app.ui(ui);
            },
            app,
        );
        h.run_steps(4);
        h.get_by_label("More >>").click();
        h.run_steps(4);
        let one_line = h.get_by_label("New document").rect().height();
        for label in ["Show changes at:", "Word level", "Character level"] {
            let r = h.get_by_label(label).rect();
            assert!(r.height() <= one_line + 1.0, "{label} wraps: {r:?}, one line is {one_line}");
        }
        // The next column starts after the widest of them.
        let (left, right) = (h.get_by_label("Character level").rect(), h.get_by_label("Show changes in:").rect());
        assert!(right.left() >= left.right(), "the columns overlap: {left:?} {right:?}");
    }

    /// #2848 through the real dialog: tick "Add a period with double-space" on the AutoFormat As
    /// You Type tab, press OK, and a double Space typed in the page makes a period.
    #[test]
    fn the_double_space_option_is_set_in_the_dialog_and_works_when_typing() {
        use egui_kittest::kittest::Queryable;
        let mut app = app("");
        app.run("tools.autocorrect", json!({})).unwrap();
        let mut h = egui_kittest::Harness::builder().with_size(vec2(1440.0, 900.0)).build_ui_state(
            |ui, app: &mut WordApp| {
                let ctx = ui.ctx().clone();
                app.logic(&ctx);
                app.ui(ui);
            },
            app,
        );
        for _ in 0..4 {
            h.step();
        }
        h.get_by_label("AutoFormat As You Type").click();
        for _ in 0..3 {
            h.step();
        }
        h.get_by_label("Add a period with double-space").click();
        for _ in 0..3 {
            h.step();
        }
        h.get_by_label("OK").click();
        for _ in 0..4 {
            h.step();
        }
        assert!(h.state().dialog.is_none(), "OK closes the dialog");
        assert!(h.state().session.prefs.autocorrect.double_space_period, "the option is on");
        h.state_mut().canvas.focused = true;
        for t in ["Hello", " ", " ", "world"] {
            h.event(egui::Event::Text(t.to_string()));
            h.step();
        }
        assert_eq!(h.state().session.doc.plain_text(wordcraft_doc::StoryRef::Body), "Hello. world");
    }
}
