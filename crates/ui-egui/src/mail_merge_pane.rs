//! Mailings › Start Mail Merge › Step-by-Step Mail Merge Wizard…: the Mail Merge task pane, six
//! steps from choosing the kind of document to finishing the merge. Every button runs the
//! Mailings command the ribbon runs; `ui.mailMergeWizard` opens, moves and closes the pane.

use egui::Ui;
use serde_json::{Value, json};

use crate::WordApp;

/// The wizard's place: whether its pane is open and the step it shows (1-6), kept while closed so
/// it opens again where it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MailMergeWizard {
    pub open: bool,
    pub step: u8,
    /// Step 4's More items… list of the recipient list's fields is showing.
    pub fields_open: bool,
}

impl Default for MailMergeWizard {
    fn default() -> Self {
        Self { open: false, step: 1, fields_open: false }
    }
}

/// The number of steps.
pub const STEPS: u8 = 6;

/// The kinds step 1 offers, in Word's order, with the `mailings.start` kind each starts.
const KINDS: [(&str, &str); 5] =
    [("Letters", "letters"), ("E-mail messages", "emails"), ("Envelopes", "envelopes"), ("Labels", "labels"), ("Directory", "directory")];

/// Step `n`'s heading, worded for the merge `kind` where Word words it so.
pub fn step_name(n: u8, kind: &str) -> &'static str {
    match (n, kind) {
        (1, _) => "Select document type",
        (2, _) => "Select starting document",
        (3, _) => "Select recipients",
        (4, "labels") => "Arrange your labels",
        (4, "envelopes") => "Arrange your envelope",
        (4, "directory") => "Arrange your directory",
        (4, "emails") => "Write your e-mail message",
        (4, _) => "Write your letter",
        (5, "labels") => "Preview your labels",
        (5, "envelopes") => "Preview your envelopes",
        (5, "directory") => "Preview your directory",
        (5, "emails") => "Preview your e-mail messages",
        (5, _) => "Preview your letters",
        _ => "Complete the merge",
    }
}

/// Step 2's question, worded for the merge `kind` as `step_name` is.
fn starting_document_question(kind: &str) -> &'static str {
    match kind {
        "labels" => "How do you want to set up your mailing labels?",
        "envelopes" => "How do you want to set up your envelopes?",
        "directory" => "How do you want to set up your directory?",
        "emails" => "How do you want to set up your e-mail messages?",
        _ => "How do you want to set up your letters?",
    }
}

impl WordApp {
    /// The open Mail Merge wizard's step (1-6); None while its pane is closed.
    pub fn mail_merge_wizard_step(&self) -> Option<u8> {
        self.mail_merge_wizard.open.then_some(self.mail_merge_wizard.step)
    }

    /// `ui.mailMergeWizard`: `{}` opens the pane at the step it was on, `{"step": 1-6}` goes to
    /// that step, `{"close": true}` closes it.
    pub(crate) fn mail_merge_wizard_command(&mut self, p: &Value) -> Result<Value, String> {
        if p.get("close").and_then(Value::as_bool) == Some(true) {
            self.mail_merge_wizard.open = false;
            return Ok(json!({"step": null}));
        }
        if let Some(v) = p.get("step").filter(|v| !v.is_null()) {
            let step = v.as_u64().filter(|n| (1..=u64::from(STEPS)).contains(n)).ok_or("`step` must be 1 to 6")?;
            self.mail_merge_wizard.step = u8::try_from(step).map_err(|e| e.to_string())?;
        }
        self.mail_merge_wizard.open = true;
        // Step 5 shows the merged records, as Preview Results does.
        if self.mail_merge_wizard.step == 5 && has_recipients(self) && !self.session.merge.preview {
            let _ = self.run("mailings.preview", json!({"value": true}));
        }
        Ok(json!({"step": self.mail_merge_wizard.step}))
    }
}

/// Whether the merge has recipients, which steps 5 and 6 need.
fn has_recipients(app: &WordApp) -> bool {
    !app.session.merge.rows.is_empty()
}

/// A button that runs command `id`, disabled while the command is.
fn command_button(ui: &mut Ui, app: &mut WordApp, label: &str, id: &str, params: Value) {
    let on = crate::widgets::enabled(app, id);
    if ui.add_enabled(on, egui::Button::new(tl!(label))).clicked() {
        let _ = app.run(id, params);
    }
}

fn note(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(tl!(text)).weak());
}

/// The pane's body: the step's heading and content, then "Step N of 6" with Next and Previous.
pub fn show(app: &mut WordApp, ui: &mut Ui) {
    let step = app.mail_merge_wizard.step.clamp(1, STEPS);
    let kind = app.session.merge.kind.clone();
    egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
        ui.heading(tl!(step_name(step, &kind)));
        ui.add_space(4.0);
        match step {
            1 => kind_step(app, ui, &kind),
            2 => starting_document_step(app, ui, &kind),
            3 => recipients_step(app, ui),
            4 => write_step(app, ui),
            5 => preview_step(app, ui),
            _ => complete_step(app, ui),
        }
    });
    ui.separator();
    foot(app, ui, step, &kind);
}

fn kind_step(app: &mut WordApp, ui: &mut Ui, kind: &str) {
    note(ui, "What type of document are you working on?");
    for (label, k) in KINDS {
        if ui.radio(kind == k, tl!(label)).clicked() && kind != k {
            let _ = app.run("mailings.start", json!({"kind": k}));
        }
    }
}

fn starting_document_step(app: &mut WordApp, ui: &mut Ui, kind: &str) {
    note(ui, starting_document_question(kind));
    let _ = ui.radio(true, tl!("Use the current document"));
    ui.add_space(4.0);
    // Merging into another document is not supported: this opens it, to start its own merge.
    note(ui, "Start from existing document: open it, then start the merge there.");
    if ui.button(tl!("Open…")).clicked() {
        let _ = app.run("ui.openFileDialog", json!({}));
    }
}

fn recipients_step(app: &mut WordApp, ui: &mut Ui) {
    note(ui, "Use an existing list");
    if ui.button(tl!("Browse…")).clicked() {
        let _ = app.run("ui.openRecipientList", json!({}));
    }
    ui.add_space(4.0);
    note(ui, "Type a new list");
    if ui.button(tl!("Create…")).clicked() {
        let _ = app.run("ui.dialog", json!({"name": "newRecipientList"}));
    }
    let m = &app.session.merge;
    if !m.headers.is_empty() || !m.rows.is_empty() {
        let n = m.rows.len();
        ui.add_space(6.0);
        ui.label(crate::i18n::fmt(tl!("Your recipients come from a list of {n} records."), &[("n", &n.to_string())]));
        command_button(ui, app, "Edit recipient list…", "mailings.editRecipients", json!({}));
    }
}

fn write_step(app: &mut WordApp, ui: &mut Ui) {
    note(ui, "Click where you want an item in the document, then choose it below.");
    command_button(ui, app, "Address block…", "ui.dialog", json!({"name": "addressBlock"}));
    command_button(ui, app, "Greeting line…", "ui.dialog", json!({"name": "greetingLine"}));
    more_items(app, ui);
}

/// More items…: the recipient list's fields, each inserting its merge field at the caret; with no
/// list attached it opens Insert Merge Field, which asks for the field's name.
fn more_items(app: &mut WordApp, ui: &mut Ui) {
    let on = crate::widgets::enabled(app, "mailings.insertField");
    if ui.add_enabled(on, egui::Button::new(tl!("More items…")).selected(app.mail_merge_wizard.fields_open)).clicked() {
        if app.session.merge.headers.is_empty() {
            let _ = app.run("mailings.insertField", json!({}));
        } else {
            app.mail_merge_wizard.fields_open = !app.mail_merge_wizard.fields_open;
        }
    }
    if !app.mail_merge_wizard.fields_open || app.session.merge.headers.is_empty() {
        return;
    }
    let mut chosen = None;
    ui.indent("mergeFields", |ui| {
        note(ui, "Insert a field from your list:");
        for field in &app.session.merge.headers {
            if ui.add_enabled(on, egui::Button::new(field.as_str())).clicked() {
                chosen = Some(field.clone());
            }
        }
    });
    if let Some(field) = chosen {
        app.mail_merge_wizard.fields_open = false;
        let _ = app.run("mailings.insertField", json!({"field": field}));
    }
}

fn no_recipients(ui: &mut Ui) {
    note(ui, "Select recipients in step 3 first.");
}

fn preview_step(app: &mut WordApp, ui: &mut Ui) {
    if !has_recipients(app) {
        no_recipients(ui);
        return;
    }
    let n = app.session.merge.record + 1;
    ui.horizontal(|ui| {
        if ui.button("<<").on_hover_text(tl!("Previous Record")).clicked() {
            let _ = app.run("mailings.previous", json!({}));
        }
        ui.label(crate::i18n::fmt(tl!("Recipient: {n}"), &[("n", &n.to_string())]));
        if ui.button(">>").on_hover_text(tl!("Next Record")).clicked() {
            let _ = app.run("mailings.next", json!({}));
        }
    });
    command_button(ui, app, "Find a recipient…", "mailings.findRecipient", json!({}));
    command_button(ui, app, "Exclude this recipient", "mailings.excludeRecipient", json!({}));
    command_button(ui, app, "Edit recipient list…", "mailings.editRecipients", json!({}));
}

fn complete_step(app: &mut WordApp, ui: &mut Ui) {
    if !has_recipients(app) {
        no_recipients(ui);
        return;
    }
    note(ui, "Merge the records into a new document to print it or to change each copy.");
    command_button(ui, app, "Print…", "mailings.printDocuments", json!({}));
    command_button(ui, app, "Edit individual letters…", "mailings.finish", json!({}));
}

/// "Step N of 6", then Next and Previous with the step each goes to. Next is off while the next
/// step needs recipients the merge doesn't have.
fn foot(app: &mut WordApp, ui: &mut Ui, step: u8, kind: &str) {
    let of = crate::i18n::fmt(tl!("Step {n} of {total}"), &[("n", &step.to_string()), ("total", &STEPS.to_string())]);
    ui.label(egui::RichText::new(of).strong());
    let mut go = None;
    if step < STEPS {
        let next = step + 1;
        let can = next < 5 || has_recipients(app);
        let text = crate::i18n::fmt(tl!("Next: {step}"), &[("step", tl!(step_name(next, kind)))]);
        if ui.add_enabled(can, egui::Link::new(text)).clicked() {
            go = Some(next);
        }
    }
    if step > 1 {
        let prev = step - 1;
        let text = crate::i18n::fmt(tl!("Previous: {step}"), &[("step", tl!(step_name(prev, kind)))]);
        if ui.link(text).clicked() {
            go = Some(prev);
        }
    }
    if let Some(n) = go {
        let _ = app.run("ui.mailMergeWizard", json!({"step": n}));
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::kittest::Queryable;
    use serde_json::json;
    use wordcraft_engine::Session;

    use crate::WordApp;

    type H = egui_kittest::Harness<'static, WordApp>;

    fn harness() -> H {
        let mut app = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Dear")), crate::Services::default());
        app.run("ui.mailMergeWizard", json!({})).unwrap();
        let mut h =
            egui_kittest::Harness::builder().with_size(egui::vec2(300.0, 600.0)).build_ui_state(|ui, app: &mut WordApp| super::show(app, ui), app);
        h.run_steps(2);
        h
    }

    #[test]
    fn step_one_lists_the_five_kinds_and_choosing_one_starts_that_merge() {
        let mut h = harness();
        for kind in ["Letters", "E-mail messages", "Envelopes", "Labels", "Directory"] {
            assert!(h.query_by_label(kind).is_some(), "step 1 has no `{kind}`");
        }
        h.get_by_label("Labels").click();
        h.run_steps(2);
        assert_eq!(h.state().session.merge.kind, "labels");
    }

    #[test]
    fn next_and_previous_move_between_steps() {
        let mut h = harness();
        h.get_by_label("Next: Select starting document").click();
        h.run_steps(2);
        assert_eq!(h.state().mail_merge_wizard_step(), Some(2));
        h.get_by_label("Next: Select recipients").click();
        h.run_steps(2);
        assert_eq!(h.state().mail_merge_wizard_step(), Some(3));
        h.get_by_label("Previous: Select starting document").click();
        h.run_steps(2);
        assert_eq!(h.state().mail_merge_wizard_step(), Some(2));
    }

    fn with_list(h: &mut H) {
        let app = h.state_mut();
        app.run("mailings.recipients", json!({"csv": "First,City\nAda,London\nAlan,Wilmslow\nGrace,New York"})).unwrap();
    }

    fn merge_fields(app: &WordApp) -> Vec<String> {
        let (doc, body) = (&app.session.doc, wordcraft_doc::StoryRef::Body);
        let paras = doc.para_paths(body).into_iter().filter_map(|p| doc.para(body, &p).cloned());
        paras
            .flat_map(|p| p.objects)
            .filter_map(|o| if let wordcraft_doc::para::InlineObject::Field { instr, .. } = o { Some(instr.trim().to_string()) } else { None })
            .collect()
    }

    /// Step 4's More items… lists the recipient list's fields; picking one inserts its merge field.
    #[test]
    fn more_items_inserts_the_chosen_merge_field() {
        let mut h = harness();
        with_list(&mut h);
        h.state_mut().run("ui.mailMergeWizard", json!({"step": 4})).unwrap();
        h.run_steps(2);
        assert!(h.query_by_label("City").is_none(), "the fields show only after More items…");
        h.get_by_label("More items…").click();
        h.run_steps(2);
        h.get_by_label("City").click();
        h.run_steps(2);
        assert!(merge_fields(h.state()).iter().any(|f| f == "MERGEFIELD City"), "{:?}", merge_fields(h.state()));
    }

    /// Step 5's Exclude this recipient takes the previewed record out of the merge.
    #[test]
    fn exclude_this_recipient_leaves_the_record_out() {
        let mut h = harness();
        with_list(&mut h);
        h.state_mut().run("ui.mailMergeWizard", json!({"step": 5})).unwrap();
        h.run_steps(2);
        let before = h.state().session.merge.rows.len();
        h.get_by_label("Exclude this recipient").click();
        h.run_steps(2);
        let m = &h.state().session.merge;
        assert!(m.rows.len() < before);
        assert!(m.rows.iter().all(|r| r.first().map(String::as_str) != Some("Ada")), "Ada still merges");
    }

    /// Steps 5 and 6 need recipients: without them Next from step 4 stays where it is.
    #[test]
    fn next_waits_for_recipients_before_the_preview() {
        let mut h = harness();
        h.state_mut().run("ui.mailMergeWizard", json!({"step": 4})).unwrap();
        h.run_steps(2);
        h.get_by_label("Next: Preview your letters").click();
        h.run_steps(2);
        assert_eq!(h.state().mail_merge_wizard_step(), Some(4));
    }

    /// Step 2 asks about the kind of merge document started, not always letters.
    #[test]
    fn step_two_is_worded_for_the_merge_kind() {
        let mut h = harness();
        h.state_mut().run("mailings.start", json!({"kind": "labels"})).unwrap();
        h.state_mut().run("ui.mailMergeWizard", json!({"step": 2})).unwrap();
        h.run_steps(2);
        assert!(h.query_by_label("How do you want to set up your mailing labels?").is_some());
        assert!(h.query_by_label("How do you want to set up your letters?").is_none());
    }
}
