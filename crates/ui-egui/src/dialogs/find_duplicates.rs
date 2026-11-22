//! Mailings › Edit Recipient List › Find duplicates…: the records `mailings.findDuplicates`
//! groups, each with a check box; OK runs `mailings.excludeRecipient {"source", "include"}` for
//! every box changed, then Edit Recipient List shows again.

use serde::Serialize;
use serde_json::{Value, json};

use super::chrome::buttons;
use super::{Tokens, Ui, WordApp};

/// One record in a group: its number in the list as loaded (1 = the first), its fields, and
/// whether it merges (as it was when the dialog opened, and as ticked now).
#[derive(Clone, Debug, Serialize)]
pub struct DuplicateRow {
    pub source: usize,
    pub cells: Vec<String>,
    pub was: bool,
    pub include: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct FindDuplicates {
    pub fields: Vec<String>,
    pub groups: Vec<Vec<DuplicateRow>>,
    pub truncated: bool,
    pub message: String,
}

impl FindDuplicates {
    /// The duplicates in the session's list (`mailings.findDuplicates`); an error says why there is
    /// nothing to show.
    pub fn open(app: &mut WordApp) -> Self {
        match app.run("mailings.findDuplicates", json!({})) {
            Ok(v) => Self::from_reply(&v, &app.session.merge.source),
            Err(message) => FindDuplicates { message, ..Default::default() },
        }
    }

    fn from_reply(v: &Value, source: &[Vec<String>]) -> Self {
        let list = |k: &str| v.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
        let fields = list("fields").iter().filter_map(Value::as_str).map(str::to_string).collect();
        let included = list("included");
        let groups = list("groups")
            .iter()
            .enumerate()
            .map(|(g, group)| {
                let shown = included.get(g).and_then(Value::as_array);
                group
                    .as_array()
                    .map(|a| a.as_slice())
                    .unwrap_or_default()
                    .iter()
                    .enumerate()
                    .filter_map(|(i, n)| {
                        let source_n = usize::try_from(n.as_u64()?).ok()?;
                        let cells = source.get(source_n.checked_sub(1)?)?.clone();
                        let inc = shown.and_then(|s| s.get(i)).and_then(Value::as_bool).unwrap_or(true);
                        Some(DuplicateRow { source: source_n, cells, was: inc, include: inc })
                    })
                    .collect::<Vec<_>>()
            })
            .filter(|g| !g.is_empty())
            .collect();
        let truncated = v.get("truncated").and_then(Value::as_bool).unwrap_or(false);
        FindDuplicates { fields, groups, truncated, message: String::new() }
    }

    /// The `mailings.excludeRecipient` params for every box changed since the dialog opened.
    pub fn changes(&self) -> Vec<Value> {
        self.groups.iter().flatten().filter(|r| r.include != r.was).map(|r| json!({"source": r.source, "include": r.include})).collect()
    }
}

/// The dialog body; true when it closes (Edit Recipient List shows again).
pub(crate) fn find_duplicates(app: &mut WordApp, ui: &mut Ui, d: &mut FindDuplicates) -> bool {
    const CELL_W: f32 = 120.0;
    if d.groups.is_empty() {
        let text = if d.message.is_empty() { tl!("No duplicate entries were found.").to_string() } else { d.message.clone() };
        ui.label(text);
        let (ok, cancel) = buttons(ui, tl!("OK"));
        return finish(app, ok || cancel);
    }
    ui.label(tl!("These entries appear to be duplicates. Use the check boxes to choose which entries to include in your mail merge."));
    ui.add_space(6.0);
    let tokens = Tokens::get(ui.ctx());
    egui::ScrollArea::both().max_height(360.0).max_width(720.0).show(ui, |ui| {
        egui::Grid::new("find_duplicates").striped(false).spacing([8.0, 4.0]).show(ui, |ui| {
            ui.label("");
            for f in &d.fields {
                ui.add_sized([CELL_W, 18.0], egui::Label::new(egui::RichText::new(f.as_str()).strong()).truncate());
            }
            ui.end_row();
            for (g, group) in d.groups.iter_mut().enumerate() {
                if g > 0 {
                    // A blank row between groups.
                    ui.add_space(6.0);
                    ui.end_row();
                }
                for row in group.iter_mut() {
                    let name = crate::i18n::fmt(tl!("Include record {n}"), &[("n", &row.source.to_string())]);
                    ui.checkbox(&mut row.include, "").accessible_name(name);
                    for c in &row.cells {
                        ui.add_sized([CELL_W, 18.0], egui::Label::new(c.as_str()).truncate());
                    }
                    ui.end_row();
                }
            }
        });
    });
    if d.truncated {
        ui.label(egui::RichText::new(tl!("Only the first 10,000 groups are shown.")).weak());
    }
    if !d.message.is_empty() {
        ui.label(egui::RichText::new(d.message.as_str()).color(tokens.red));
    }
    let (ok, cancel) = buttons(ui, tl!("OK"));
    if ok {
        for params in d.changes() {
            if let Err(e) = app.run("mailings.excludeRecipient", params) {
                d.message = e;
                return false;
            }
        }
    }
    finish(app, ok || cancel)
}

/// Back to Edit Recipient List when the dialog closes, as in Word.
fn finish(app: &mut WordApp, close: bool) -> bool {
    if close {
        let _ = app.run("ui.dialog", json!({"name": "recipientList"}));
    }
    close
}
