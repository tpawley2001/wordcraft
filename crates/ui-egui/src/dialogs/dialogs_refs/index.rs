use wordcraft_engine::cmd::references::list_formats::ListKind;

use super::common::{LEADERS, LineLook, choice, formats_choice, leader_char, line_look, sample_looks};
use super::shell::{Next, go};
use super::{FieldCode, RefsDialog, Serialize, Ui, Value, WordApp, buttons, json, vec2};

// ---------------------------------------------------------------------------------------------
// Index and Mark Index Entry

/// The Index dialog's fields.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexForm {
    /// `indented` or `runIn`.
    pub kind: String,
    pub columns: u32,
    pub right_align: bool,
    pub leader: String,
    pub headings: bool,
    /// Formats: `template` or a named format.
    pub format: String,
}

/// The first field in the body whose name is `name`.
pub(super) fn body_field(app: &WordApp, name: &str) -> Option<FieldCode> {
    app.session.doc.body.iter().filter_map(|b| b.as_para()).flat_map(|p| p.objects.iter()).find_map(|o| match o {
        wordcraft_doc::InlineObject::Field { instr, .. } => {
            Some(FieldCode::parse(instr)).filter(|f| f.name == name && (name != "TOC" || !f.is_table_of_figures()))
        }
        _ => None,
    })
}

/// The tab leader the document's index entries use, as the dialog names it, so OK without edits
/// keeps it; "dot" when no entry has a tab stop.
fn index_leader(app: &WordApp) -> &'static str {
    use wordcraft_doc::props::TabLeader;
    let doc = &app.session.doc;
    // As `read`: an inline INDEX field first, else a range one.
    let holds = |range: bool| {
        doc.body.iter().position(|b| {
            b.as_para().is_some_and(|p| {
                p.objects.iter().any(|o| match o {
                    wordcraft_doc::InlineObject::Field { instr, .. } if !range => FieldCode::parse(instr).name == "INDEX",
                    wordcraft_doc::InlineObject::FieldStart { instr, .. } if range => FieldCode::parse(instr).name == "INDEX",
                    _ => false,
                })
            })
        })
    };
    let at = holds(false).or_else(|| holds(true));
    match at.and_then(|i| wordcraft_engine::cmd::index::entry_leader(doc, i)) {
        Some(TabLeader::Hyphen) => "hyphen",
        Some(TabLeader::Underscore) => "underscore",
        Some(TabLeader::None) => "none",
        _ => "dot",
    }
}

impl IndexForm {
    /// The index in the document, or Word's defaults for a new one (two columns).
    pub fn read(app: &WordApp) -> IndexForm {
        // Insert Index updates an inline index first. Otherwise it rebuilds the range field
        // before writing the settings, so the dialog needs to read those switches too.
        let index = body_field(app, "INDEX").or_else(|| {
            app.session.doc.body.iter().filter_map(|b| b.as_para()).flat_map(|p| p.objects.iter()).find_map(|o| {
                let wordcraft_doc::InlineObject::FieldStart { instr, .. } = o else { return None };
                let field = FieldCode::parse(instr);
                (field.name == "INDEX").then_some(field)
            })
        });
        match index {
            Some(f) => IndexForm {
                leader: index_leader(app).into(),
                kind: if f.has('r') { "runIn" } else { "indented" }.into(),
                columns: f.arg('c').and_then(|c| c.trim().parse().ok()).unwrap_or(1).clamp(1, 4),
                right_align: f.arg('e').is_some_and(|e| e.contains('\t')),
                headings: f.has('h'),
                format: "template".into(),
            },
            None => {
                IndexForm { kind: "indented".into(), columns: 2, right_align: false, leader: "dot".into(), headings: true, format: "template".into() }
            }
        }
    }

    /// `references.index` parameters.
    pub fn params(&self) -> Value {
        json!({"type": self.kind, "columns": self.columns, "rightAlign": self.right_align, "tabLeader": self.leader, "headings": self.headings, "format": self.format})
    }
}

/// Draws the index preview and type, columns, right-alignment, tab-leader and heading controls,
/// jumps to Mark Entry, and runs `references.index` on OK.
pub(super) fn index_ui(app: &mut WordApp, ui: &mut Ui, f: &mut IndexForm) -> Next {
    let page = |p: &str| p.to_string();
    let lines: Vec<(usize, String, String)> = {
        let mut v = Vec::new();
        if f.headings {
            v.push((0, "A".to_string(), String::new()));
        }
        if f.kind == "runIn" {
            v.push((0, format!("{}: {}, 4; {}", tl!("Atmosphere"), tl!("Ionosphere"), tl!("Mesosphere")), page("3")));
        } else {
            v.push((0, tl!("Atmosphere").to_string(), page("1")));
            v.push((1, tl!("Ionosphere").to_string(), page("3")));
            v.push((1, tl!("Mesosphere").to_string(), page("4")));
        }
        v
    };
    let heading = line_look(app, ListKind::Index, &f.format, "IndexHeading");
    let looks: Vec<LineLook> = lines.iter().enumerate().map(|(k, _)| if k == 0 && f.headings { heading } else { LineLook::default() }).collect();
    sample_looks(ui, &lines, f.right_align, leader_char(&f.leader), &looks);
    ui.add_space(6.0);
    if let Some(o) = formats_choice(ui, "idx_format", ListKind::Index, &mut f.format) {
        if let Some(l) = o.leader {
            f.leader = l.into();
        }
        if let Some(r) = o.right_align {
            f.right_align = r;
        }
        if let Some(h) = o.headings {
            f.headings = h;
        }
    }
    crate::rtl::Table::new("idx").columns(2).spacing(vec2(10.0, 6.0)).show(ui, |t| {
        t.row(|r| {
            r.cell(|ui| ui.label(tl!("Type:")));
            r.cell(|ui| {
                ui.horizontal(|ui| {
                    ui.radio_value(&mut f.kind, "indented".to_string(), tl!("Indented"));
                    ui.radio_value(&mut f.kind, "runIn".to_string(), tl!("Run-in"));
                });
            });
        });
        t.row(|r| {
            let columns_label = r.cell(|ui| ui.label(tl!("Columns:")));
            r.cell(|ui| ui.add(egui::DragValue::new(&mut f.columns).range(1..=4)).labelled_by(columns_label.id));
        });
        t.row(|r| {
            r.cell(|ui| ui.label(""));
            r.cell(|ui| ui.checkbox(&mut f.right_align, tl!("Page numbers at the right margin")));
        });
        t.row(|r| {
            let leader_label = r.cell(|ui| ui.label(tl!("Tab leader:")));
            r.cell(|ui| {
                ui.add_enabled_ui(f.right_align, |ui| {
                    let opts: Vec<(String, &str)> = LEADERS.iter().map(|(v, l)| (v.to_string(), *l)).collect();
                    choice(ui, "idx_leader", &mut f.leader, &opts, &leader_label);
                });
            });
        });
        t.row(|r| {
            r.cell(|ui| ui.label(""));
            r.cell(|ui| ui.checkbox(&mut f.headings, tl!("Letter headings")));
        });
    });
    ui.add_space(4.0);
    let mut mark_entry = false;
    ui.horizontal(|ui| {
        mark_entry = ui.button(tl!("Mark Entry…")).clicked();
        #[cfg(not(target_arch = "wasm32"))]
        if ui.button(tl!("AutoMark…")).clicked()
            && let super::Asked::Done(Err(e)) =
                app.ask_file(super::FileDialogRequest::Open { purpose: "document".into() }, super::AfterPick::AutoMark)
        {
            app.status(e);
        }
    });
    if mark_entry {
        return go(RefsDialog::MarkEntry(MarkForm::read(app)));
    }
    let (ok, cancel) = buttons(ui, tl!("OK"));
    if ok && let Err(e) = app.run("references.index", f.params()) {
        app.status(e);
    }
    if ok || cancel { Next::Close } else { Next::Stay }
}

/// The Mark Index Entry dialog's fields.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MarkForm {
    pub entry: String,
    pub subentry: String,
    /// `page` (current page), `see` (cross-reference) or `range` (page range bookmark).
    pub option: String,
    pub see: String,
    pub bookmark: String,
    pub bookmarks: Vec<String>,
    pub bold: bool,
    pub italic: bool,
    pub message: String,
}

impl MarkForm {
    pub fn read(app: &WordApp) -> MarkForm {
        let bookmarks: Vec<String> = app.session.doc.bookmarks().into_iter().map(|(n, _)| n).filter(|n| !n.starts_with('_')).collect();
        MarkForm {
            entry: app.session.selected_text().trim().to_string(),
            subentry: String::new(),
            option: "page".into(),
            see: format!("{} ", tl!("See")),
            bookmark: bookmarks.first().cloned().unwrap_or_default(),
            bookmarks,
            bold: false,
            italic: false,
            message: String::new(),
        }
    }

    /// `references.markEntry` parameters (`all` for Mark All).
    pub fn params(&self, all: bool) -> Value {
        let mut v = json!({"entry": self.entry.trim(), "subentry": self.subentry.trim(), "bold": self.bold, "italic": self.italic, "all": all});
        match self.option.as_str() {
            "see" => v["crossReference"] = json!(self.see.trim()),
            "range" => v["bookmark"] = json!(self.bookmark),
            _ => {}
        }
        if all {
            v["text"] = json!(self.entry.trim());
        }
        v
    }
}

/// Draws the index-entry fields and page, cross-reference or bookmark-range options, with Mark
/// and Mark All running `references.markEntry`.
pub(super) fn mark_ui(app: &mut WordApp, ui: &mut Ui, f: &mut MarkForm) -> Next {
    crate::widgets::section(ui, tl!("Index"), |ui| {
        crate::rtl::Table::new("xe").columns(2).spacing(vec2(10.0, 6.0)).show(ui, |t| {
            t.row(|r| {
                let entry_label = r.cell(|ui| ui.label(tl!("Main entry:")));
                r.cell(|ui| ui.add(egui::TextEdit::singleline(&mut f.entry).desired_width(220.0)).labelled_by(entry_label.id));
            });
            t.row(|r| {
                let subentry_label = r.cell(|ui| ui.label(tl!("Subentry:")));
                r.cell(|ui| ui.add(egui::TextEdit::singleline(&mut f.subentry).desired_width(220.0)).labelled_by(subentry_label.id));
            });
        });
    });
    crate::widgets::section(ui, tl!("Options"), |ui| {
        ui.horizontal(|ui| {
            let see_label = ui.radio_value(&mut f.option, "see".to_string(), tl!("Cross-reference:"));
            ui.add_enabled(f.option == "see", egui::TextEdit::singleline(&mut f.see).desired_width(160.0)).labelled_by(see_label.id);
        });
        ui.radio_value(&mut f.option, "page".to_string(), tl!("This page"));
        ui.horizontal(|ui| {
            let bookmark_label =
                ui.add_enabled_ui(!f.bookmarks.is_empty(), |ui| ui.radio_value(&mut f.option, "range".to_string(), tl!("Pages of bookmark:"))).inner;
            ui.add_enabled_ui(f.option == "range", |ui| {
                let opts: Vec<(String, &str)> = f.bookmarks.iter().map(|b| (b.clone(), b.as_str())).collect();
                let combo = craft_ui::ComboBox::from_id_salt("xe_bm").selected_text(f.bookmark.clone()).width(140.0).show_ui(ui, |ui| {
                    for (v, l) in &opts {
                        ui.selectable_value(&mut f.bookmark, v.clone(), *l);
                    }
                });
                combo.response.labelled_by(bookmark_label.id);
            });
        });
    });
    crate::widgets::section(ui, tl!("Page number style"), |ui| {
        ui.horizontal(|ui| {
            ui.checkbox(&mut f.bold, tl!("Bold"));
            ui.checkbox(&mut f.italic, tl!("Italic"));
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
            let can = !f.entry.trim().is_empty();
            if ui.add_enabled(can, egui::Button::new(tl!("Mark All"))).clicked() {
                f.message = match app.run("references.markEntry", f.params(true)) {
                    Ok(v) => {
                        crate::i18n::fmt(tl!("{n} entries marked."), &[("n", &v.get("marked").and_then(Value::as_u64).unwrap_or(0).to_string())])
                    }
                    Err(e) => e,
                };
            }
            if ui.add_enabled(can, crate::widgets::primary_button(ui, tl!("Mark"))).clicked() {
                f.message = match app.run("references.markEntry", f.params(false)) {
                    Ok(_) => tl!("Entry marked.").to_string(),
                    Err(e) => e,
                };
            }
        });
    });
    if close { Next::Close } else { Next::Stay }
}
