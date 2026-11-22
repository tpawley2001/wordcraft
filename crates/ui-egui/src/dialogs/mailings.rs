use super::chrome::buttons;
use super::{Dialog, FilterOp, FilterRule, Sense, Serialize, SortKey, Tokens, Ui, Value, WordApp, json, vec2};
use wordcraft_engine::cmd::mailings::{
    ADDRESS_NAME_FORMATS, AddressBlockChoice, COUNTRY_CHOICES, GREETING_INVALID, GREETING_NAMES, GREETING_PUNCTUATION, GREETING_SALUTATIONS,
    GreetingLineChoice,
};

/// The address parts Match Fields lists, with their keys in `mailings.matchFields`' `address`.
pub const ADDRESS_PARTS: [(&str, &str); 9] = [
    ("Courtesy Title", "title"),
    ("First Name", "firstName"),
    ("Last Name", "lastName"),
    ("Company", "company"),
    ("Address", "address"),
    ("City", "city"),
    ("State", "state"),
    ("Postal Code", "postal"),
    ("Country", "country"),
];

/// The `mailings.rules` parameters a Merge Rule dialog stands for, once it names a field.
pub fn rule_params(d: &Dialog) -> Option<Value> {
    let Dialog::MergeRule { rule, field, op, value, then, els, .. } = d else { return None };
    let field = field.trim();
    if field.is_empty() {
        return None;
    }
    Some(if rule == "SKIPIF" {
        json!({"rule": "SKIPIF", "field": field, "op": op, "value": value})
    } else {
        json!({"rule": "IF", "field": field, "op": op, "value": value, "then": then, "else": els})
    })
}

/// One change in Customize Address List (Type a New List › Customize Columns…).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ColumnOp {
    /// A new field right after `after` (at the end with none).
    Add {
        after: Option<usize>,
        name: String,
    },
    Delete(usize),
    Rename(usize, String),
    MoveUp(usize),
    MoveDown(usize),
}

/// The most fields a typed list holds, and the longest field name.
const MAX_FIELDS: usize = 255;
const MAX_FIELD_NAME: usize = 255;

/// A field name for Add or Rename, trimmed; `own` is the field being renamed, which may keep
/// its name in another case.
fn column_name(fields: &[String], name: &str, own: Option<usize>) -> Result<String, &'static str> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Type a field name.");
    }
    if name.chars().count() > MAX_FIELD_NAME {
        return Err("A field name can have at most 255 characters.");
    }
    let lower = name.to_lowercase();
    if fields.iter().enumerate().any(|(i, f)| Some(i) != own && f.trim().to_lowercase() == lower) {
        return Err("A field with this name already exists.");
    }
    Ok(name.to_string())
}

/// Apply `op` to a new list's fields and every row's cells; returns the field selected after it.
/// An error leaves both untouched and says what to fix.
pub fn customize_columns(fields: &mut Vec<String>, rows: &mut [Vec<String>], op: ColumnOp) -> Result<usize, &'static str> {
    const NONE: &str = "No field is selected.";
    let n = fields.len();
    let check = |i: usize| if i < n { Ok(i) } else { Err(NONE) };
    // Validate first, so an error changes nothing.
    match &op {
        ColumnOp::Add { after, name } => {
            if let Some(a) = after {
                check(*a)?;
            }
            if n >= MAX_FIELDS {
                return Err("A list can have at most 255 fields.");
            }
            column_name(fields, name, None)?;
        }
        ColumnOp::Delete(i) => {
            check(*i)?;
            if n <= 1 {
                return Err("A list needs at least one field.");
            }
        }
        ColumnOp::Rename(i, name) => {
            check(*i)?;
            column_name(fields, name, Some(*i))?;
        }
        ColumnOp::MoveUp(i) | ColumnOp::MoveDown(i) => {
            check(*i)?;
        }
    }
    // Every row gets a cell per field, so cells move with their field.
    for r in rows.iter_mut() {
        r.resize(n.max(r.len()), String::new());
    }
    Ok(match op {
        ColumnOp::Add { after, name } => {
            let at = after.map_or(n, |a| a + 1);
            fields.insert(at, name.trim().to_string());
            for r in rows.iter_mut() {
                r.insert(at.min(r.len()), String::new());
            }
            at
        }
        ColumnOp::Delete(i) => {
            fields.remove(i);
            for r in rows.iter_mut() {
                if i < r.len() {
                    r.remove(i);
                }
            }
            i.min(fields.len().saturating_sub(1))
        }
        ColumnOp::Rename(i, name) => {
            if let Some(f) = fields.get_mut(i) {
                *f = name.trim().to_string();
            }
            i
        }
        ColumnOp::MoveUp(i) | ColumnOp::MoveDown(i) => {
            let j = if matches!(op, ColumnOp::MoveUp(_)) { i.saturating_sub(1) } else { (i + 1).min(n - 1) };
            fields.swap(i, j);
            for r in rows.iter_mut() {
                if i < r.len() && j < r.len() {
                    r.swap(i, j);
                }
            }
            j
        }
    })
}

/// The fields a new recipient list starts with: Word's New Address List columns.
pub const NEW_LIST_FIELDS: [&str; 13] = [
    "Title",
    "First Name",
    "Last Name",
    "Company Name",
    "Address Line 1",
    "Address Line 2",
    "City",
    "State",
    "ZIP Code",
    "Country or Region",
    "Home Phone",
    "Work Phone",
    "E-mail Address",
];

/// What Customize Address List is asking about, over its field list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ColumnPrompt {
    /// Add Field: the name typed so far.
    Add(String),
    /// Rename Field: the new name typed so far.
    Rename(String),
    /// Delete: asking to confirm.
    Delete,
}

/// Customize Address List (Type a New List › Customize Columns…): a copy of the new list's
/// fields and cells, changed with [`customize_columns`]; OK puts them back, Cancel drops them.
#[derive(Clone, Debug, Default)]
pub struct CustomizeColumnsForm {
    pub fields: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub selected: usize,
    pub prompt: Option<ColumnPrompt>,
    pub message: String,
}

impl CustomizeColumnsForm {
    pub fn new(fields: &[String], rows: &[Vec<String>]) -> Self {
        Self { fields: fields.to_vec(), rows: rows.to_vec(), ..Default::default() }
    }

    fn apply(&mut self, op: ColumnOp) -> bool {
        match customize_columns(&mut self.fields, &mut self.rows, op) {
            Ok(i) => {
                self.selected = i;
                self.message.clear();
                true
            }
            Err(e) => {
                self.message = tl!(e).to_string();
                false
            }
        }
    }
}

/// Customize Address List's body. Some(true) to apply, Some(false) to cancel, None to stay open.
pub(crate) fn customize_address_list(ui: &mut Ui, form: &mut CustomizeColumnsForm) -> Option<bool> {
    ui.label(tl!("Field Names"));
    let mut pressed = None;
    ui.horizontal(|ui| {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_min_size(vec2(200.0, 220.0));
            egui::ScrollArea::vertical().id_salt("customize_columns").max_height(220.0).show(ui, |ui| {
                for (i, f) in form.fields.iter().enumerate() {
                    let r = ui.selectable_label(form.selected == i, f.as_str());
                    if r.clicked() {
                        form.selected = i;
                        r.request_focus();
                    }
                    if form.selected == i && form.prompt.is_none() && r.has_focus() {
                        // Up and Down move the selection by keyboard.
                        let (up, down) = ui.input(|inp| (inp.key_pressed(egui::Key::ArrowUp), inp.key_pressed(egui::Key::ArrowDown)));
                        if up && i > 0 {
                            pressed = Some(i - 1);
                        } else if down {
                            pressed = Some(i + 1);
                        }
                    }
                }
            });
        });
        ui.vertical(|ui| {
            let idle = form.prompt.is_none();
            let mut op = None;
            if ui.add_enabled(idle, egui::Button::new(tl!("Add…"))).clicked() {
                form.prompt = Some(ColumnPrompt::Add(String::new()));
            }
            if ui.add_enabled(idle, egui::Button::new(tl!("Delete"))).clicked() {
                form.prompt = Some(ColumnPrompt::Delete);
            }
            if ui.add_enabled(idle, egui::Button::new(tl!("Rename…"))).clicked() {
                let name = form.fields.get(form.selected).cloned().unwrap_or_default();
                form.prompt = Some(ColumnPrompt::Rename(name));
            }
            ui.add_space(6.0);
            if ui.add_enabled(idle && form.selected > 0, egui::Button::new(tl!("Move Up"))).clicked() {
                op = Some(ColumnOp::MoveUp(form.selected));
            }
            if ui.add_enabled(idle && form.selected + 1 < form.fields.len(), egui::Button::new(tl!("Move Down"))).clicked() {
                op = Some(ColumnOp::MoveDown(form.selected));
            }
            if let Some(op) = op {
                form.apply(op);
            }
        });
    });
    if let Some(i) = pressed.filter(|i| *i < form.fields.len()) {
        form.selected = i;
    }
    let selected_name = form.fields.get(form.selected).cloned().unwrap_or_default();
    let mut done = None;
    match form.prompt.clone() {
        Some(ColumnPrompt::Add(mut name) | ColumnPrompt::Rename(mut name)) => {
            let add = matches!(form.prompt, Some(ColumnPrompt::Add(_)));
            ui.add_space(6.0);
            ui.label(tl!(if add { "Type a name for your field" } else { "Rename Field To" }));
            let r = ui.add(egui::TextEdit::singleline(&mut name).desired_width(240.0)).accessible_name(tl!(if add {
                "Type a name for your field"
            } else {
                "Rename Field To"
            }));
            if !r.has_focus() && !r.lost_focus() {
                r.request_focus();
            }
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let (ok, cancel) = buttons(ui, tl!("OK"));
            if ok || enter {
                let after = Some(form.selected).filter(|i| *i < form.fields.len());
                let op = if add { ColumnOp::Add { after, name: name.clone() } } else { ColumnOp::Rename(form.selected, name.clone()) };
                done = Some(form.apply(op));
            } else if cancel {
                done = Some(true);
            }
            if done == Some(true) {
                form.prompt = None;
            } else {
                form.prompt = Some(if add { ColumnPrompt::Add(name) } else { ColumnPrompt::Rename(name) });
            }
        }
        Some(ColumnPrompt::Delete) => {
            ui.add_space(6.0);
            ui.label(crate::i18n::fmt(tl!("Are you sure you want to delete the field \"{name}\"?"), &[("name", &selected_name)]));
            let (yes, no) = buttons(ui, tl!("Yes"));
            if yes {
                form.apply(ColumnOp::Delete(form.selected));
            }
            if yes || no {
                form.prompt = None;
            }
        }
        None => {}
    }
    if !form.message.is_empty() {
        ui.label(egui::RichText::new(form.message.as_str()).color(Tokens::get(ui.ctx()).red));
    }
    if form.prompt.is_some() {
        return None;
    }
    ui.add_space(6.0);
    let (ok, cancel) = buttons(ui, tl!("OK"));
    if ok {
        Some(true)
    } else if cancel {
        Some(false)
    } else {
        None
    }
}

/// A typed recipient list ready for `mailings.recipients`: field names trimmed, blank rows
/// dropped. An error says what to fix.
pub fn recipient_table(fields: &[String], rows: &[Vec<String>]) -> Result<Value, &'static str> {
    let fields: Vec<&str> = fields.iter().map(|f| f.trim()).collect();
    if fields.is_empty() {
        return Err("Add at least one field.");
    }
    if fields.iter().any(|f| f.is_empty()) {
        return Err("Every field needs a name.");
    }
    for (i, f) in fields.iter().enumerate() {
        if fields.iter().skip(i + 1).any(|g| g.eq_ignore_ascii_case(f)) {
            return Err("Field names must be different.");
        }
    }
    let rows: Vec<&Vec<String>> = rows.iter().filter(|r| r.iter().any(|c| !c.trim().is_empty())).collect();
    if rows.is_empty() {
        return Err("Type at least one recipient.");
    }
    Ok(json!({"fields": fields, "rows": rows}))
}

/// The Recipient List dialog's Filter and Sort section (#778).
#[derive(Clone, Debug, Default, Serialize)]
pub struct RecipientFilter {
    /// Whether the section is shown.
    pub open: bool,
    pub rules: Vec<FilterRow>,
    /// Sort by, then by, then by: a field (empty: none) and descending.
    pub sort: [(String, bool); 3],
    /// Find in list (#1576): only rows with a cell containing this (any case) are shown.
    /// View only, like `only_merged`: neither changes the list or the merge.
    pub find: String,
    /// Show only the records the filter keeps (#1576).
    pub only_merged: bool,
    /// The grid's rows held while one of its cells is edited (see [`hold_rows`]).
    #[serde(skip)]
    pub(crate) held: Option<Vec<usize>>,
    /// The grid cell that had the keyboard last frame.
    #[serde(skip)]
    pub(crate) editing: Option<egui::Id>,
    /// The last merge order worked out, keyed by a hash of the list, filter and sort, so a long
    /// list isn't filtered and sorted again on every frame.
    #[serde(skip)]
    pub(crate) order_cache: Option<(u64, Vec<Option<usize>>)>,
}

/// One filter condition row: `field op value`, joined to the row above with And or Or.
#[derive(Clone, Debug, Serialize)]
pub struct FilterRow {
    pub field: String,
    #[serde(serialize_with = "op_id")]
    pub op: FilterOp,
    pub value: String,
    pub or: bool,
}

fn op_id<S: serde::Serializer>(op: &FilterOp, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(op.id())
}

impl RecipientFilter {
    /// The session's current filter and sort.
    pub fn from_session(m: &wordcraft_engine::cmd::mailings::MergeState) -> Self {
        let mut sort: [(String, bool); 3] = Default::default();
        for (slot, k) in sort.iter_mut().zip(&m.sort) {
            *slot = (k.field.clone(), k.descending);
        }
        let rules: Vec<FilterRow> =
            m.filter.iter().map(|r| FilterRow { field: r.field.clone(), op: r.op, value: r.value.clone(), or: r.or }).collect();
        RecipientFilter { open: !rules.is_empty() || !m.sort.is_empty(), rules, sort, ..Default::default() }
    }

    /// The rules and sort keys on `fields` (a rule on a field renamed or removed in the table
    /// drops, as the engine drops it when the list is edited).
    fn engine(&self, fields: &[String]) -> (Vec<FilterRule>, Vec<SortKey>) {
        let known = |f: &str| !f.trim().is_empty() && fields.iter().any(|h| h.trim().eq_ignore_ascii_case(f.trim()));
        let rules = self
            .rules
            .iter()
            .filter(|r| known(&r.field))
            .map(|r| FilterRule { field: r.field.clone(), op: r.op, value: r.value.clone(), or: r.or })
            .collect();
        let sort = self.sort.iter().filter(|(f, _)| known(f)).map(|(f, d)| SortKey { field: f.clone(), descending: *d }).collect();
        (rules, sort)
    }

    /// Each record's place in the merge (None: filtered out), from the cache when the list,
    /// filter and sort haven't changed.
    fn order(&mut self, fields: &[String], rows: &[Vec<String>]) -> &[Option<usize>] {
        use std::hash::{Hash, Hasher};
        let (rules, sort) = self.engine(fields);
        let mut h = std::collections::hash_map::DefaultHasher::new();
        fields.hash(&mut h);
        rows.hash(&mut h);
        for r in &rules {
            (&r.field, r.op.id(), &r.value, r.or).hash(&mut h);
        }
        for k in &sort {
            (&k.field, k.descending).hash(&mut h);
        }
        let key = h.finish();
        if self.order_cache.as_ref().is_none_or(|(k, _)| *k != key) {
            let mut order = vec![None; rows.len()];
            for (n, i) in wordcraft_engine::cmd::mailings::select_records(fields, rows, &rules, &sort).into_iter().enumerate() {
                if let Some(slot) = order.get_mut(i) {
                    *slot = Some(n + 1);
                }
            }
            self.order_cache = Some((key, order));
        }
        self.order_cache.as_ref().map_or(&[], |(_, o)| o.as_slice())
    }

    fn is_empty(&self) -> bool {
        self.rules.iter().all(|r| r.field.is_empty()) && self.sort.iter().all(|(f, _)| f.is_empty())
    }

    /// `mailings.filterRecipients` params for a list with `fields`.
    pub fn params(&self, fields: &[String]) -> Value {
        let (rules, sort) = self.engine(fields);
        json!({
            "rules": rules.iter().map(|r| json!({"field": r.field, "op": r.op.id(), "value": r.value, "join": if r.or { "or" } else { "and" }})).collect::<Vec<_>>(),
            "sort": sort.iter().map(|k| json!({"field": k.field, "descending": k.descending})).collect::<Vec<_>>(),
        })
    }
}

/// Each record's place in the merge (None: filtered out), when `filter` filters or sorts.
#[cfg(test)]
pub(crate) fn merge_order(fields: &[String], rows: &[Vec<String>], filter: &RecipientFilter) -> Option<Vec<Option<usize>>> {
    (!filter.is_empty()).then(|| {
        let (rules, sort) = filter.engine(fields);
        let mut order = vec![None; rows.len()];
        for (k, i) in wordcraft_engine::cmd::mailings::select_records(fields, rows, &rules, &sort).into_iter().enumerate() {
            if let Some(slot) = order.get_mut(i) {
                *slot = Some(k + 1);
            }
        }
        order
    })
}

/// The Recipient List grid's rows (#1576): real indices into `rows`, in list order, matching
/// `find` and, with `only_merged`, kept by the filter (`order` from [`merge_order`]).
pub(crate) fn visible_recipients(rows: &[Vec<String>], order: Option<&[Option<usize>]>, find: &str, only_merged: bool) -> Vec<usize> {
    let needle: Vec<char> = find.trim().chars().flat_map(fold_char).collect();
    let kept = |i: usize| !only_merged || order.is_none_or(|o| o.get(i).copied().flatten().is_some());
    let found = |row: &Vec<String>| needle.is_empty() || row.iter().any(|c| contains_folded(c, &needle));
    rows.iter().enumerate().filter(|(i, row)| kept(*i) && found(row)).map(|(i, _)| i).collect()
}

/// The rows the grid shows (#1576): `fresh`, except while a grid cell is being edited, when the
/// rows shown as the edit began stay put, so a row the edit stops matching doesn't vanish (or
/// slide another record under the cursor) mid-edit. `rows` is the list's length.
pub(crate) fn hold_rows(fresh: Vec<usize>, held: &mut Option<Vec<usize>>, editing: bool, rows: usize) -> Vec<usize> {
    if !editing {
        *held = None;
        return fresh;
    }
    match held {
        Some(h) => h.iter().copied().filter(|&r| r < rows).collect(),
        None => {
            *held = Some(fresh.clone());
            fresh
        }
    }
}

impl RecipientFilter {
    /// New Entry: show every row again, so the new, empty entry can't be hidden by the view.
    pub(crate) fn show_all(&mut self) {
        self.find.clear();
        self.only_merged = false;
        self.held = None;
    }
}

/// Lower-cases a char for searching; final sigma `ς` counts as `σ`, so `ΟΣ` matches `ος`.
fn fold_char(c: char) -> impl Iterator<Item = char> {
    c.to_lowercase().map(|l| if l == 'ς' { 'σ' } else { l })
}

/// Whether `hay` contains `needle` (folded chars) in any case, without allocating.
fn contains_folded(hay: &str, needle: &[char]) -> bool {
    hay.char_indices().any(|(i, _)| {
        let mut h = hay.get(i..).unwrap_or_default().chars().flat_map(fold_char);
        needle.iter().all(|n| h.next() == Some(*n))
    })
}

/// The Recipient List dialog's body: a file button, the editable table, OK/Cancel. True to close.
pub(crate) fn recipient_list(
    app: &mut WordApp,
    ui: &mut Ui,
    fields: &mut Vec<String>,
    rows: &mut Vec<Vec<String>>,
    message: &mut String,
    filter: &mut RecipientFilter,
) -> bool {
    recipient_list_body(app, ui, fields, rows, message, filter, None)
}

/// Type a New List: the Recipient List body with Customize Columns…, or Customize Address List
/// over it while that is open. True to close.
pub(crate) fn new_address_list(
    app: &mut WordApp,
    ui: &mut Ui,
    fields: &mut Vec<String>,
    rows: &mut Vec<Vec<String>>,
    message: &mut String,
    filter: &mut RecipientFilter,
    customize: &mut Option<Box<CustomizeColumnsForm>>,
) -> bool {
    if let Some(form) = customize.as_deref_mut() {
        match customize_address_list(ui, form) {
            Some(true) => {
                *fields = std::mem::take(&mut form.fields);
                *rows = std::mem::take(&mut form.rows);
                // The grid's held rows and focused cell name old places: let them go.
                filter.held = None;
                filter.editing = None;
                *customize = None;
            }
            Some(false) => *customize = None,
            None => {}
        }
        return false;
    }
    recipient_list_body(app, ui, fields, rows, message, filter, Some(customize))
}

fn recipient_list_body(
    app: &mut WordApp,
    ui: &mut Ui,
    fields: &mut Vec<String>,
    rows: &mut Vec<Vec<String>>,
    message: &mut String,
    filter: &mut RecipientFilter,
    customize: Option<&mut Option<Box<CustomizeColumnsForm>>>,
) -> bool {
    const CELL_W: f32 = 120.0;
    const X_W: f32 = 18.0;
    const ROW_H: f32 = 24.0;
    const NUM_W: f32 = 34.0;
    // Each record's place in the merge (None: filtered out), when there is a filter or sort.
    let order: Option<Vec<Option<usize>>> = (!filter.is_empty()).then(|| filter.order(fields, rows).to_vec());
    // Wide enough for every field (up to a limit; more scroll sideways).
    let gap = ui.spacing().item_spacing.x;
    // Plus the rows' scroll bar, so each row's remove button stays in view (#1576).
    let scroll = ui.spacing().scroll;
    let bar = scroll.bar_width + scroll.bar_inner_margin + scroll.bar_outer_margin;
    let table_w = NUM_W + gap + fields.len() as f32 * (CELL_W + X_W + 2.0 * gap) + X_W + 2.0 * gap + bar + X_W;
    ui.set_min_width(table_w.clamp(340.0, 720.0));
    ui.label(tl!("Type the recipients, or load them from a file."));
    if ui.button(tl!("Use an Existing List…")).clicked() {
        // The picker takes over; the list it loads replaces this one.
        let _ = app.run("ui.openRecipientList", json!({}));
        return true;
    }
    ui.add_space(6.0);
    // Find in list and the merged-only view (#1576) hide rows from the grid, never change them.
    // Nothing to leave out without a filter: the box shows unticked.
    if order.is_none() {
        filter.only_merged = false;
    }
    // A grid cell still has the keyboard: its rows stay put (see `hold_rows`).
    let editing = filter.editing.is_some_and(|id| ui.memory(|m| m.has_focus(id)));
    if !editing {
        filter.editing = None;
    }
    ui.add_enabled_ui(order.is_some(), |ui| ui.checkbox(&mut filter.only_merged, tl!("Show only records that will be merged")));
    let visible = ui
        .horizontal(|ui| {
            ui.label(tl!("Find in list:"));
            ui.add(egui::TextEdit::singleline(&mut filter.find).desired_width(180.0).hint_text(tl!("Any field")));
            // The rows the grid shows, by real index: edits and removes go to the right record.
            let fresh = visible_recipients(rows, order.as_deref(), &filter.find, filter.only_merged);
            let visible = hold_rows(fresh, &mut filter.held, editing, rows.len());
            if !filter.find.trim().is_empty() {
                let count = visible.len().to_string();
                ui.label(egui::RichText::new(crate::i18n::fmt(tl!("Matches: {count}"), &[("count", &count)])).weak());
            }
            visible
        })
        .inner;
    ui.add_space(4.0);
    let mut remove_field = None;
    let can_remove = fields.len() > 1;
    let mut remove_row = None;
    let mut x_w = X_W;
    let mut focused = None;
    crate::rtl::island(ui, |ui| {
        egui::ScrollArea::horizontal().id_salt("recipients_h").max_width(720.0).show(ui, |ui| {
            crate::rtl::vertical(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.allocate_exact_size(vec2(NUM_W, ROW_H - 4.0), Sense::hover());
                    for (i, f) in fields.iter_mut().enumerate() {
                        ui.add_sized([CELL_W, ROW_H - 4.0], egui::TextEdit::singleline(f).font(egui::TextStyle::Button).hint_text(tl!("Field name")))
                            .accessible_name(format!("{} {}", tl!("Field name"), i + 1));
                        let x =
                            ui.add_enabled(can_remove, egui::Button::new("×").small().min_size(vec2(X_W, X_W))).on_hover_text(tl!("Remove field"));
                        x_w = x.rect.width();
                        if x.clicked() {
                            remove_field = Some(i);
                        }
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical().id_salt("recipients_v").max_height(260.0).show_rows(ui, ROW_H, visible.len(), |ui, range| {
                    for k in range {
                        let Some(&r) = visible.get(k) else { continue };
                        let Some(row) = rows.get_mut(r) else { continue };
                        // Striped rows, like a data grid: painted under the row once its size is known.
                        let stripe = ui.painter().add(egui::Shape::Noop);
                        let line = ui.horizontal(|ui| {
                            // The record's number in the merge, a dash when the filter leaves it out.
                            let (num, kept) = match order.as_ref().map(|o| o.get(r).copied().flatten()) {
                                None => ((r + 1).to_string(), true),
                                Some(Some(n)) => (n.to_string(), true),
                                Some(None) => ("–".to_string(), false),
                            };
                            let num = egui::RichText::new(num).weak();
                            let (rect, _) = ui.allocate_exact_size(vec2(NUM_W, ROW_H - 4.0), Sense::hover());
                            ui.put(rect, egui::Label::new(if kept { num } else { num.strikethrough() }));
                            for (j, c) in row.iter_mut().enumerate() {
                                // Keyed on the record, not its place in the grid: when the view hides
                                // or moves rows, the keyboard can't land in another record (#1576).
                                let field_name = fields.get(j).map_or("", String::as_str);
                                let cell = ui
                                    .add_sized([CELL_W, ROW_H - 4.0], egui::TextEdit::singleline(c).id_salt(("recipient_cell", r, j)))
                                    .accessible_name(crate::i18n::fmt(
                                        tl!("{field}, record {n}"),
                                        &[("field", field_name), ("n", &(r + 1).to_string())],
                                    ));
                                if cell.has_focus() {
                                    focused = Some(cell.id);
                                }
                                // Under the field's remove button.
                                ui.allocate_exact_size(vec2(x_w, X_W), Sense::hover());
                            }
                            if ui.add(egui::Button::new("×").small().min_size(vec2(X_W, X_W))).on_hover_text(tl!("Remove recipient")).clicked() {
                                remove_row = Some(r);
                            }
                        });
                        if k % 2 == 1 {
                            let half = ui.spacing().item_spacing.y / 2.0;
                            let rect = line.response.rect.expand2(vec2(0.0, half));
                            ui.painter().set(stripe, egui::Shape::rect_filled(rect, 2.0, ui.visuals().faint_bg_color));
                        }
                    }
                });
            });
        });
    });
    if focused.is_some() {
        filter.editing = focused;
    }
    if remove_field.is_some() || remove_row.is_some() {
        // Row numbers move: hold nothing, and let go of the focused cell (its id names a row).
        filter.held = None;
        if let Some(id) = filter.editing.take() {
            ui.memory_mut(|m| m.surrender_focus(id));
        }
    }
    if let Some(i) = remove_field.filter(|_| fields.len() > 1) {
        fields.remove(i);
        for r in rows.iter_mut() {
            if i < r.len() {
                r.remove(i);
            }
        }
    }
    if let Some(r) = remove_row.filter(|r| *r < rows.len()) {
        rows.remove(r);
    }
    ui.horizontal(|ui| {
        if ui.button(tl!("New Entry")).clicked() {
            // The view would hide the new, empty entry.
            filter.show_all();
            rows.push(vec![String::new(); fields.len()]);
        }
        if ui.button(tl!("Add Field")).clicked() {
            fields.push(String::new());
            for r in rows.iter_mut() {
                r.push(String::new());
            }
        }
        if let Some(customize) = customize
            && ui.button(tl!("Customize Columns…")).clicked()
        {
            *customize = Some(Box::new(CustomizeColumnsForm::new(fields, rows)));
        }
    });
    ui.add_space(4.0);
    let mut find_duplicates = false;
    ui.horizontal(|ui| {
        let toggle = egui::Button::new(tl!("Filter and Sort")).selected(filter.open);
        if ui.add(toggle).clicked() {
            filter.open = !filter.open;
        }
        find_duplicates = ui.button(tl!("Find duplicates…")).clicked();
    });
    if filter.open {
        recipient_filter(ui, fields, filter);
    }
    if let Some(order) = &order {
        let count = order.iter().flatten().count().to_string();
        let total = rows.len().to_string();
        ui.label(
            egui::RichText::new(crate::i18n::fmt(tl!("{count} of {total} recipients will be merged."), &[("count", &count), ("total", &total)]))
                .weak(),
        );
    }
    if !message.is_empty() {
        ui.label(egui::RichText::new(message.as_str()).color(Tokens::get(ui.ctx()).red));
    }
    let (ok, cancel) = buttons(ui, tl!("OK"));
    if !ok && !find_duplicates {
        return cancel;
    }
    // An unchanged list isn't loaded again, so the records left out of the merge stay out.
    let m = &app.session.merge;
    let unchanged = !m.headers.is_empty() && *fields == m.headers && *rows == m.source;
    let r = if unchanged {
        Ok(Value::Null)
    } else {
        recipient_table(fields, rows).map_err(|e| tl!(e).to_string()).and_then(|params| app.load_recipients(params))
    };
    // A new list starts unfiltered; the dialog's filter and sort apply to it.
    let r =
        r.and_then(|_| if filter.is_empty() && !unchanged { Ok(Value::Null) } else { app.run("mailings.filterRecipients", filter.params(fields)) });
    match r {
        // Find duplicates… works on the list as applied; Edit Recipient List shows again after.
        Ok(_) if find_duplicates => {
            let _ = app.run("ui.dialog", json!({"name": "findDuplicates"}));
            true
        }
        Ok(_) => true,
        Err(e) => {
            *message = e;
            false
        }
    }
}

/// Filter and Sort: condition rows (And/Or, field, comparison, value) and three sort keys.
fn recipient_filter(ui: &mut Ui, fields: &[String], filter: &mut RecipientFilter) {
    let names: Vec<String> = fields.iter().map(|f| f.trim().to_string()).filter(|f| !f.is_empty()).collect();
    let field_combo = |ui: &mut Ui, id: (&str, usize), value: &mut String, none: bool| {
        let shown = if value.is_empty() { tl!("(none)").to_string() } else { value.clone() };
        craft_ui::ComboBox::from_id_salt(id).width(130.0).selected_text(shown).show_ui(ui, |ui| {
            if none {
                ui.selectable_value(value, String::new(), tl!("(none)"));
            }
            for n in &names {
                ui.selectable_value(value, n.clone(), n.as_str());
            }
        });
    };
    let mut remove = None;
    crate::rtl::Table::new("recipient_filter").columns(5).spacing(vec2(6.0, 4.0)).show(ui, |t| {
        t.row(|r| {
            r.cell(|ui| ui.label(""));
            r.cell(|ui| ui.label(egui::RichText::new(tl!("Field")).weak()));
            r.cell(|ui| ui.label(egui::RichText::new(tl!("Comparison")).weak()));
            r.cell(|ui| ui.label(egui::RichText::new(tl!("Compare to")).weak()));
        });
        for (i, rule) in filter.rules.iter_mut().enumerate() {
            t.row(|r| {
                r.cell(|ui| {
                    if i == 0 {
                        ui.label("");
                    } else {
                        craft_ui::ComboBox::from_id_salt(("rf_join", i)).width(60.0).selected_text(tl!(if rule.or { "Or" } else { "And" })).show_ui(
                            ui,
                            |ui| {
                                ui.selectable_value(&mut rule.or, false, tl!("And"));
                                ui.selectable_value(&mut rule.or, true, tl!("Or"));
                            },
                        );
                    }
                });
                r.cell(|ui| field_combo(ui, ("rf_field", i), &mut rule.field, false));
                r.cell(|ui| {
                    craft_ui::ComboBox::from_id_salt(("rf_op", i)).width(150.0).selected_text(tl!(rule.op.label())).show_ui(ui, |ui| {
                        for op in FilterOp::ALL {
                            ui.selectable_value(&mut rule.op, op, tl!(op.label()));
                        }
                    });
                });
                r.cell(|ui| ui.add_enabled(rule.op.has_value(), egui::TextEdit::singleline(&mut rule.value).desired_width(130.0)));
                r.cell(|ui| {
                    if ui.add(egui::Button::new("×").small()).on_hover_text(tl!("Remove condition")).clicked() {
                        remove = Some(i);
                    }
                });
            });
        }
    });
    if let Some(i) = remove.filter(|i| *i < filter.rules.len()) {
        filter.rules.remove(i);
    }
    ui.horizontal(|ui| {
        if ui.button(tl!("Add Condition")).clicked() && filter.rules.len() < 64 {
            let field = names.first().cloned().unwrap_or_default();
            filter.rules.push(FilterRow { field, op: FilterOp::Equal, value: String::new(), or: false });
        }
        if ui.button(tl!("Clear All")).clicked() {
            filter.rules.clear();
            filter.sort = Default::default();
        }
    });
    ui.add_space(4.0);
    crate::rtl::Table::new("recipient_sort").columns(3).spacing(vec2(6.0, 4.0)).show(ui, |t| {
        for (i, (field, desc)) in filter.sort.iter_mut().enumerate() {
            t.row(|r| {
                r.cell(|ui| ui.label(tl!(if i == 0 { "Sort by" } else { "Then by" })));
                r.cell(|ui| field_combo(ui, ("rs_field", i), field, true));
                r.cell(|ui| {
                    ui.add_enabled_ui(!field.is_empty(), |ui| {
                        craft_ui::ComboBox::from_id_salt(("rs_dir", i))
                            .width(110.0)
                            .selected_text(tl!(if *desc { "Descending" } else { "Ascending" }))
                            .show_ui(ui, |ui| {
                                ui.selectable_value(desc, false, tl!("Ascending"));
                                ui.selectable_value(desc, true, tl!("Descending"));
                            });
                    });
                });
            });
        }
    });
}

/// Word's Comparison list in the Rules dialogs: `mailings.rules`' `op` and its label.
pub const RULE_COMPARISONS: [(&str, &str); 8] = [
    ("=", "Equal to"),
    ("<>", "Not equal to"),
    ("<", "Less than"),
    (">", "Greater than"),
    ("<=", "Less than or equal"),
    (">=", "Greater than or equal"),
    ("isBlank", "Is blank"),
    ("isNotBlank", "Is not blank"),
];

/// The label of comparison `op` (Equal to for one we don't know).
pub fn comparison_label(op: &str) -> &'static str {
    RULE_COMPARISONS.iter().find(|(o, _)| *o == op).map_or("Equal to", |(_, label)| label)
}

/// Whether comparison `op` compares with the Compare to text (Is blank and Is not blank don't).
pub fn compares_text(op: &str) -> bool {
    !matches!(op, "isBlank" | "isNotBlank")
}

/// Mailings › Rules › Ask…, Fill-in…, Set Bookmark… and Next Record If…: Word's Insert Word Field
/// dialogs. One form serves the four; each shows the boxes its field takes.
#[derive(Clone, Debug, Default, Serialize)]
pub struct WordFieldForm {
    /// `ASK`, `FILLIN`, `SET` or `NEXTIF`.
    pub rule: String,
    /// The document's bookmarks (Ask, Set), to pick from.
    pub bookmarks: Vec<String>,
    /// The recipient list's fields (Next Record If).
    pub fields: Vec<String>,
    pub bookmark: String,
    pub field: String,
    pub op: String,
    /// Ask and Fill-in: the prompt.
    pub prompt: String,
    /// Ask and Fill-in: the default text; Set: the value; Next Record If: Compare to.
    pub text: String,
    /// Ask and Fill-in: Ask once.
    pub once: bool,
    /// The engine's refusal (an invalid bookmark name), shown in the dialog.
    pub message: String,
}

impl WordFieldForm {
    /// A new form for `rule`, with the document's bookmarks and the recipient list's fields.
    pub fn read(rule: &str, app: &WordApp) -> WordFieldForm {
        let fields = app.session.merge.headers.clone();
        WordFieldForm {
            rule: rule.to_string(),
            bookmarks: super::bookmarks::bookmark_names(&app.session.doc, false, false),
            field: fields.first().cloned().unwrap_or_default(),
            fields,
            op: "=".into(),
            ..WordFieldForm::default()
        }
    }

    /// The dialog's name, as `input_dialog` and the control channel know it.
    pub fn name(&self) -> &'static str {
        match self.rule.as_str() {
            "ASK" => "ruleAsk",
            "FILLIN" => "ruleFillin",
            "SET" => "ruleSet",
            _ => "ruleNextIf",
        }
    }

    pub fn title(&self) -> &'static str {
        match self.rule.as_str() {
            "ASK" => "Insert Word Field: Ask",
            "FILLIN" => "Insert Word Field: Fill-in",
            "SET" => "Insert Word Field: Set",
            _ => "Insert Word Field: Next Record If",
        }
    }

    /// The `mailings.rules` parameters the form stands for; `None` while a required box (the
    /// bookmark name, the field) is empty.
    pub fn params(&self) -> Option<Value> {
        let (bookmark, field) = (self.bookmark.trim(), self.field.trim());
        match self.rule.as_str() {
            "ASK" if !bookmark.is_empty() => {
                Some(json!({"rule": "ASK", "bookmark": bookmark, "prompt": self.prompt, "default": self.text, "once": self.once}))
            }
            "FILLIN" => Some(json!({"rule": "FILLIN", "prompt": self.prompt, "default": self.text, "once": self.once})),
            "SET" if !bookmark.is_empty() => Some(json!({"rule": "SET", "bookmark": bookmark, "value": self.text})),
            "NEXTIF" if !field.is_empty() => Some(json!({"rule": "NEXTIF", "field": field, "op": self.op, "value": self.text})),
            _ => None,
        }
    }
}

/// The prompt box FILLIN and ASK show on Update Field (and right after one is inserted): one box
/// per field, in order. The update runs once, after the last box, with every answer.
#[derive(Clone, Debug, Serialize)]
pub struct FieldPromptForm {
    /// The `references.updateFields` parameters to run with the answers.
    pub update: Value,
    /// Each box: the answer it gives (its index in `answers`), its prompt and its default.
    pub queue: Vec<(usize, String, String)>,
    /// The box showing.
    pub at: usize,
    /// One per prompt the update reaches: a string for OK, null for Cancel (or not asked).
    pub answers: Vec<Value>,
    /// The text in the showing box.
    pub text: String,
    /// The box has just opened: select its text and give it the keyboard.
    pub fresh: bool,
}

impl FieldPromptForm {
    /// A prompt box for each of `asked`'s prompts (indexes into the `count` prompts the update
    /// reaches, each with its prompt and default); the others are answered Cancel.
    fn new(update: Value, count: usize, asked: Vec<(usize, String, String)>) -> Option<FieldPromptForm> {
        let text = asked.first()?.2.clone();
        Some(FieldPromptForm { update, queue: asked, at: 0, answers: vec![Value::Null; count], text, fresh: true })
    }

    /// The showing box's prompt.
    pub fn prompt(&self) -> &str {
        self.queue.get(self.at).map_or("", |(_, prompt, _)| prompt.as_str())
    }

    /// OK (`Some(text)`) or Cancel (`None`) on the showing box. The next box shows, or after the
    /// last one the update runs; true then (the box closes).
    pub fn answer(&mut self, app: &mut WordApp, answer: Option<String>) -> bool {
        if let Some((k, ..)) = self.queue.get(self.at)
            && let Some(slot) = self.answers.get_mut(*k)
        {
            *slot = answer.map_or(Value::Null, Value::String);
        }
        self.at += 1;
        if let Some((_, _, default)) = self.queue.get(self.at) {
            self.text = default.clone();
            self.fresh = true;
            return false;
        }
        let mut params = self.update.clone();
        if !params.is_object() {
            params = json!({});
        }
        params["answers"] = Value::Array(std::mem::take(&mut self.answers));
        if let Err(e) = app.run("references.updateFields", params) {
            app.status(e);
        }
        true
    }
}

/// The prompts `references.updateFields` with `all` would show, as `(prompt, default)`.
fn listed_prompts(app: &mut WordApp, all: bool) -> Vec<(String, String)> {
    let listed = app.session.run("references.updateFields", &json!({"all": all, "listPrompts": true})).unwrap_or_default();
    let text = |p: &Value, k: &str| p.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    listed.get("prompts").and_then(Value::as_array).map(|a| a.iter().map(|p| (text(p, "prompt"), text(p, "default"))).collect()).unwrap_or_default()
}

/// Update Field run by the user over FILLIN or ASK fields: the first prompt box opens, and the
/// update waits for the answers (`{"pending": "fieldPrompt"}`). `None` when there is nothing to
/// ask (or the update already has its answers, keeps the prompting fields, or only lists them).
pub fn ask_before_update(app: &mut WordApp, id: &str, params: &Value) -> Option<Result<Value, String>> {
    let given = ["answers", "listPrompts", "keepPrompts"].into_iter().any(|k| params.get(k).is_some_and(|v| !v.is_null() && *v != json!(false)));
    if id != "references.updateFields" || given || !crate::widgets::enabled(app, id) {
        return None;
    }
    let prompts = listed_prompts(app, params.get("all").and_then(Value::as_bool).unwrap_or(false));
    let asked = prompts.iter().enumerate().map(|(k, (prompt, default))| (k, prompt.clone(), default.clone())).collect();
    let form = FieldPromptForm::new(params.clone(), prompts.len(), asked)?;
    app.dialog = Some(Dialog::FieldPrompt(Box::new(form)));
    Some(Ok(json!({"pending": "fieldPrompt"})))
}

/// Right after Rules inserts a FILLIN or ASK (the field just before the caret), its prompt box
/// opens, as in Word; OK updates that field. The pending result, when a box opened.
pub fn ask_new_field(app: &mut WordApp, id: &str, result: &Value) -> Option<Value> {
    if id != "mailings.rules" || result.get("pending").is_some() || !app.session.sel.is_collapsed() {
        return None;
    }
    let caret = app.session.sel.focus.clone();
    let fields = wordcraft_engine::cmd::references::prompt_fields(&app.session, false);
    let k = fields
        .iter()
        .position(|(at, _)| at.story == caret.story && at.path == caret.path && at.off + wordcraft_doc::para::OBJ.len_utf8() == caret.off)?;
    let shown = &fields.get(k)?.1;
    let get = |key: &str| shown.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    let form = FieldPromptForm::new(json!({}), fields.len(), vec![(k, get("prompt"), get("default"))])?;
    app.dialog = Some(Dialog::FieldPrompt(Box::new(form)));
    Some(json!({"pending": "fieldPrompt"}))
}

/// The open field prompt box (FILLIN or ASK on Update Field, or right after inserting one): its
/// prompt and the text in its box. `None` when no prompt box is open.
pub fn field_prompt(app: &WordApp) -> Option<(String, String)> {
    let Some(Dialog::FieldPrompt(f)) = &app.dialog else { return None };
    Some((f.prompt().to_string(), f.text.clone()))
}

/// Answers the open field prompt box: `Some(text)` puts `text` in the box and presses OK, `None`
/// presses Cancel. The next prompt box opens, or the update runs after the last one.
pub fn answer_field_prompt(app: &mut WordApp, answer: Option<&str>) {
    if !matches!(app.dialog, Some(Dialog::FieldPrompt(_))) {
        return;
    }
    let Some(Dialog::FieldPrompt(mut f)) = app.dialog.take() else { return };
    if !f.answer(app, answer.map(str::to_string)) {
        app.dialog = Some(Dialog::FieldPrompt(f));
    }
}

/// Mailings › Address Block: Word's Insert Address Block dialog. OK runs `mailings.addressBlock`
/// with the choices; the preview shows the field for a recipient through `mailings.previewField`.
#[derive(Clone, Debug, Serialize)]
pub struct AddressBlockForm {
    /// An index into `ADDRESS_NAME_FORMATS`.
    pub name: usize,
    pub company: bool,
    pub postal: bool,
    /// 0 never, 1 always, 2 only when different from `exclude`.
    pub country: u8,
    pub exclude: String,
    pub destination: bool,
    /// The recipient previewed, 1 = the first.
    pub record: usize,
}

impl Default for AddressBlockForm {
    fn default() -> Self {
        let c = AddressBlockChoice::default();
        AddressBlockForm {
            name: c.name,
            company: c.company,
            postal: c.postal,
            country: c.country,
            // The home country/region, in the interface's language, as Word shows it.
            exclude: tl!(c.exclude.as_str()).to_string(),
            destination: c.destination,
            record: 1,
        }
    }
}

impl AddressBlockForm {
    pub fn choice(&self) -> AddressBlockChoice {
        AddressBlockChoice {
            name: self.name,
            company: self.company,
            postal: self.postal,
            country: self.country,
            exclude: self.exclude.clone(),
            destination: self.destination,
        }
    }
}

/// Mailings › Greeting Line: Word's Insert Greeting Line dialog. OK runs `mailings.greetingLine`.
#[derive(Clone, Debug, Serialize)]
pub struct GreetingLineForm {
    /// Indexes into `GREETING_SALUTATIONS`, `GREETING_NAMES`, `GREETING_PUNCTUATION` and
    /// `GREETING_INVALID`.
    pub salutation: usize,
    pub name: usize,
    pub punctuation: usize,
    pub invalid: usize,
    /// The recipient previewed, 1 = the first.
    pub record: usize,
}

impl Default for GreetingLineForm {
    fn default() -> Self {
        let c = GreetingLineChoice::default();
        GreetingLineForm { salutation: c.salutation, name: c.name, punctuation: c.punctuation, invalid: c.invalid, record: 1 }
    }
}

impl GreetingLineForm {
    pub fn choice(&self) -> GreetingLineChoice {
        GreetingLineChoice { salutation: self.salutation, name: self.name, punctuation: self.punctuation, invalid: self.invalid }
    }
}

/// A drop-down over one of the dialogs' lists (shown, text), named for screen readers.
fn list_box(ui: &mut Ui, salt: &str, name: &str, list: &[(&'static str, &'static str)], at: &mut usize, width: f32) {
    let shown = list.get(*at).map_or("", |(l, _)| l);
    let combo = craft_ui::ComboBox::from_id_salt(salt).width(width).selected_text(tl!(shown)).show_ui(ui, |ui| {
        for (i, (label, _)) in list.iter().enumerate() {
            ui.selectable_value(at, i, tl!(label));
        }
    });
    let name = name.to_string();
    ui.ctx().accesskit_node_builder(combo.response.id, |n| n.set_label(name));
}

/// "Here is a preview from your recipient list:", the record arrows and the field's text for
/// that recipient. Without a list the arrows are off and the preview empty.
fn field_preview(app: &mut WordApp, ui: &mut Ui, code: &str, record: &mut usize) {
    let count = app.session.merge.rows.len();
    *record = (*record).clamp(1, count.max(1));
    let label = ui.label(tl!("Here is a preview from your recipient list:"));
    ui.horizontal(|ui| {
        let back = ui.add_enabled(*record > 1, egui::Button::new("◀"));
        let back_name = tl!("Previous recipient").to_string();
        ui.ctx().accesskit_node_builder(back.id, |n| n.set_label(back_name));
        if back.on_hover_text(tl!("Previous recipient")).clicked() {
            *record -= 1;
        }
        let at = if count == 0 { String::new() } else { record.to_string() };
        ui.label(at);
        let next = ui.add_enabled(*record < count, egui::Button::new("▶"));
        let next_name = tl!("Next recipient").to_string();
        ui.ctx().accesskit_node_builder(next.id, |n| n.set_label(next_name));
        if next.on_hover_text(tl!("Next recipient")).clicked() {
            *record += 1;
        }
    });
    let text = if count == 0 {
        String::new()
    } else {
        app.session
            .run("mailings.previewField", &json!({"code": code, "record": *record}))
            .ok()
            .and_then(|v| v.get("text").and_then(Value::as_str).map(str::to_string))
            .unwrap_or_default()
    };
    let t = Tokens::get(ui.ctx());
    egui::Frame::NONE.stroke(egui::Stroke::new(1.0, t.border)).inner_margin(6).show(ui, |ui| {
        ui.set_width(360.0);
        ui.set_min_height(72.0);
        let shown = ui.add(egui::Label::new(text).wrap());
        let _ = shown.labelled_by(label.id);
    });
}

/// Match Fields…: shows which recipient-list field fills each part (in place of this dialog).
fn match_fields_button(app: &mut WordApp, ui: &mut Ui) -> bool {
    if ui.button(tl!("Match Fields…")).clicked() {
        app.dialog = Dialog::report("mailings.matchFields", &app.session.run("mailings.matchFields", &json!({})).unwrap_or_default());
        return true;
    }
    false
}

/// Insert Address Block. Returns true to close.
pub(super) fn address_block_dialog(app: &mut WordApp, ui: &mut Ui, f: &mut AddressBlockForm) -> bool {
    let name_label = ui.label(tl!("Insert recipient's name in this format:"));
    let t = Tokens::get(ui.ctx());
    egui::Frame::NONE.stroke(egui::Stroke::new(1.0, t.border)).inner_margin(4).show(ui, |ui| {
        ui.set_width(232.0);
        for (i, (label, _)) in ADDRESS_NAME_FORMATS.iter().enumerate() {
            let r = ui.selectable_value(&mut f.name, i, tl!(label));
            let _ = r.labelled_by(name_label.id);
        }
    });
    ui.checkbox(&mut f.company, tl!("Insert company name"));
    ui.checkbox(&mut f.postal, tl!("Insert postal address"));
    ui.add_enabled_ui(f.postal, |ui| {
        ui.indent("address_block_country", |ui| {
            for (i, label) in COUNTRY_CHOICES.iter().enumerate() {
                let i = u8::try_from(i).unwrap_or(0);
                ui.radio_value(&mut f.country, i, tl!(label));
            }
            ui.indent("address_block_exclude", |ui| {
                let r = ui.add_enabled(f.country == 2, egui::TextEdit::singleline(&mut f.exclude).desired_width(200.0));
                let name = tl!("Only include the country/region if different than:").to_string();
                ui.ctx().accesskit_node_builder(r.id, |n| n.set_label(name));
            });
            ui.checkbox(&mut f.destination, tl!("Format address according to the destination country/region"));
        });
    });
    ui.add_space(6.0);
    let choice = f.choice();
    field_preview(app, ui, &choice.code(), &mut f.record);
    ui.add_space(4.0);
    if match_fields_button(app, ui) {
        return true;
    }
    let (ok, cancel) = buttons(ui, tl!("OK"));
    if ok {
        let _ = app.run("mailings.addressBlock", choice.params());
        return true;
    }
    cancel
}

/// Insert Greeting Line. Returns true to close.
pub(super) fn greeting_line_dialog(app: &mut WordApp, ui: &mut Ui, f: &mut GreetingLineForm) -> bool {
    let format = tl!("Greeting line format:").to_string();
    ui.label(format.as_str());
    ui.horizontal(|ui| {
        list_box(ui, "greeting_salutation", &format!("{format} {}", tl!("salutation")), &GREETING_SALUTATIONS, &mut f.salutation, 90.0);
        list_box(ui, "greeting_name", &format!("{format} {}", tl!("name")), &GREETING_NAMES, &mut f.name, 170.0);
        list_box(ui, "greeting_punctuation", &format!("{format} {}", tl!("punctuation")), &GREETING_PUNCTUATION, &mut f.punctuation, 70.0);
    });
    ui.add_space(4.0);
    let invalid = tl!("Greeting line for invalid recipient names:").to_string();
    ui.label(invalid.as_str());
    list_box(ui, "greeting_invalid", &invalid, &GREETING_INVALID, &mut f.invalid, 200.0);
    ui.add_space(6.0);
    let choice = f.choice();
    field_preview(app, ui, &choice.code(), &mut f.record);
    ui.add_space(4.0);
    if match_fields_button(app, ui) {
        return true;
    }
    let (ok, cancel) = buttons(ui, tl!("OK"));
    if ok {
        let _ = app.run("mailings.greetingLine", choice.params());
        return true;
    }
    cancel
}
