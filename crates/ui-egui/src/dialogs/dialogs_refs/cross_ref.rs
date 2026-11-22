use super::common::{BUILT_IN_LABELS, choice};
use super::shell::Next;
use super::{Serialize, Ui, Value, WordApp, json, vec2};
use crate::dialogs::buttons_with_cancel;

// ---------------------------------------------------------------------------------------------
// Cross-reference

/// Reference types: (`insert.crossReference`'s `to`, label).
const REF_TYPES: [(&str, &str); 8] = [
    ("numbered", "Numbered item"),
    ("heading", "Heading"),
    ("bookmark", "Bookmark"),
    ("footnote", "Footnote"),
    ("endnote", "Endnote"),
    ("equation", "Equation"),
    ("figure", "Figure"),
    ("table", "Table"),
];

/// The Reference types to pick from: [`REF_TYPES`], then each caption label of the person's own
/// (Insert Caption › New Label, or already in the document's captions) as `label:<Name>` (#2940).
pub(super) fn ref_types(app: &WordApp) -> Vec<(String, String)> {
    let mut types: Vec<(String, String)> = REF_TYPES.iter().map(|(v, l)| (v.to_string(), l.to_string())).collect();
    let in_document = wordcraft_engine::cmd::citations::caption_labels(&app.session);
    for l in app.ui.caption_labels.iter().chain(&in_document) {
        let value = format!("label:{l}");
        if !BUILT_IN_LABELS.contains(&l.as_str()) && !types.iter().any(|(v, _)| *v == value) {
            types.push((value, l.clone()));
        }
    }
    types
}

/// The Cross-reference dialog's fields.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CrossRefForm {
    /// `numbered`, `heading`, `bookmark`, `footnote`, `endnote`, `equation`, `figure`, `table`, or
    /// `label:<Name>` for a caption label of the person's own.
    pub to: String,
    /// `text`, `page`, `number`, `aboveBelow`, (numbered items, headings, bookmarks)
    /// `numberNoContext` or `numberFullContext`, or (notes) `formattedNumber`.
    pub show: String,
    /// Insert as hyperlink: the field's `\h` switch (on by default).
    pub hyperlink: bool,
    /// Include above/below: the field's `\p` switch, for a page or a number only (off by default).
    pub above_below: bool,
    /// Whether Insert has put a reference in: the dialog stays open, and Cancel reads Close.
    pub inserted: bool,
    /// The document's targets of this type.
    pub targets: Vec<String>,
    pub selected: Option<usize>,
}

impl CrossRefForm {
    pub fn read(app: &WordApp, to: &str) -> CrossRefForm {
        let targets: Vec<String> = wordcraft_engine::cmd::citations::ref_targets(&app.session, to).into_iter().map(|(t, _)| t).collect();
        let selected = (!targets.is_empty()).then_some(0);
        let show = if matches!(to, "footnote" | "endnote" | "numbered") { "number" } else { "text" };
        CrossRefForm { to: to.into(), show: show.into(), targets, selected, hyperlink: true, above_below: false, inserted: false }
    }

    /// What can be inserted for this type: (`show`, label).
    pub fn shows(&self) -> &'static [(&'static str, &'static str)] {
        match self.to.as_str() {
            "numbered" => &[
                ("page", "Page number"),
                ("number", "Paragraph number"),
                ("numberNoContext", "Paragraph number (no context)"),
                ("numberFullContext", "Paragraph number (full context)"),
                ("text", "Paragraph text"),
                ("aboveBelow", "Above/below"),
            ],
            "heading" => &[
                ("text", "Heading text"),
                ("page", "Page number"),
                ("number", "Heading number"),
                ("numberNoContext", "Heading number (no context)"),
                ("numberFullContext", "Heading number (full context)"),
                ("aboveBelow", "Above/below"),
            ],
            "bookmark" => &[
                ("text", "Bookmark text"),
                ("page", "Page number"),
                ("number", "Paragraph number"),
                ("numberNoContext", "Paragraph number (no context)"),
                ("numberFullContext", "Paragraph number (full context)"),
                ("aboveBelow", "Above/below"),
            ],
            "footnote" => &[
                ("number", "Footnote number"),
                ("page", "Page number"),
                ("aboveBelow", "Above/below"),
                ("formattedNumber", "Footnote number (formatted)"),
            ],
            "endnote" => &[
                ("number", "Endnote number"),
                ("page", "Page number"),
                ("aboveBelow", "Above/below"),
                ("formattedNumber", "Endnote number (formatted)"),
            ],
            _ => &[("text", "Entire caption"), ("number", "Only label and number"), ("page", "Page number"), ("aboveBelow", "Above/below")],
        }
    }

    /// Whether Include above/below applies to the chosen show: a page number, a paragraph or
    /// heading number, or a note's number; not text, Above/below or a caption's label and number.
    pub fn above_below_enabled(&self) -> bool {
        match self.show.as_str() {
            "page" | "numberNoContext" | "numberFullContext" => true,
            "number" => matches!(self.to.as_str(), "numbered" | "heading" | "bookmark" | "footnote" | "endnote"),
            "formattedNumber" => true,
            _ => false,
        }
    }

    /// `insert.crossReference` parameters, or `None` with nothing picked.
    pub fn params(&self) -> Option<Value> {
        let target = self.targets.get(self.selected?)?;
        let above_below = self.above_below && self.above_below_enabled();
        Some(json!({"to": self.to, "target": target, "show": self.show, "hyperlink": self.hyperlink, "aboveBelow": above_below}))
    }
}

/// Draws the Cross-reference dialog's reference-type and insert-reference-to selectors and the
/// target list, reloading the form when the type changes, and runs `insert.crossReference` on
/// Insert.
pub(super) fn cross_ref_ui(app: &mut WordApp, ui: &mut Ui, f: &mut CrossRefForm) -> Next {
    let was = f.to.clone();
    crate::rtl::Table::new("xref_opts").columns(2).spacing(vec2(10.0, 6.0)).show(ui, |t| {
        t.row(|r| {
            let type_label = r.cell(|ui| ui.label(tl!("Reference type:")));
            r.cell(|ui| {
                let types = ref_types(app);
                let types: Vec<(String, &str)> = types.iter().map(|(v, l)| (v.clone(), l.as_str())).collect();
                choice(ui, "xref_type", &mut f.to, &types, &type_label)
            });
        });
        t.row(|r| {
            let show_label = r.cell(|ui| ui.label(tl!("Insert reference to:")));
            r.cell(|ui| {
                let shows: Vec<(String, &str)> = f.shows().iter().map(|(v, l)| (v.to_string(), *l)).collect();
                choice(ui, "xref_show", &mut f.show, &shows, &show_label)
            });
        });
    });
    if f.to != was {
        let (hyperlink, above_below, inserted) = (f.hyperlink, f.above_below, f.inserted);
        *f = CrossRefForm::read(app, &f.to);
        // Insert as hyperlink and Include above/below stay as set while the dialog is open.
        (f.hyperlink, f.above_below, f.inserted) = (hyperlink, above_below, inserted);
    }
    ui.horizontal(|ui| {
        ui.checkbox(&mut f.hyperlink, tl!("Insert as hyperlink"));
        let enabled = f.above_below_enabled();
        ui.add_enabled(enabled, egui::Checkbox::new(&mut f.above_below, tl!("Include above/below")));
    });
    ui.add_space(4.0);
    ui.label(match f.to.as_str() {
        "footnote" => tl!("For which footnote:"),
        "endnote" => tl!("For which endnote:"),
        _ => tl!("For which item:"),
    });
    egui::Frame::group(ui.style()).show(ui, |ui| {
        egui::ScrollArea::vertical().max_height(180.0).auto_shrink([false, false]).show(ui, |ui| {
            ui.set_width(320.0);
            if f.targets.is_empty() {
                ui.weak(tl!("Nothing of this type in the document."));
            }
            for (i, t) in f.targets.iter().enumerate() {
                if ui.selectable_label(f.selected == Some(i), t).clicked() {
                    f.selected = Some(i);
                }
            }
        });
    });
    // As in Word, the dialog stays open after Insert for more references, and Cancel becomes Close.
    let (ok, cancel) = buttons_with_cancel(ui, tl!("Insert"), if f.inserted { tl!("Close") } else { tl!("Cancel") });
    if ok && let Some(params) = f.params() {
        match app.run("insert.crossReference", params) {
            Ok(_) => f.inserted = true,
            Err(e) => app.status(e),
        }
        return Next::Stay;
    }
    if cancel { Next::Close } else { Next::Stay }
}
