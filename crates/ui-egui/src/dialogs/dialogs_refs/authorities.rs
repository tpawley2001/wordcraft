use super::citation::shown_category_names;
use wordcraft_engine::cmd::references::list_formats::ListKind;

use super::common::{LEADERS, LineLook, choice, formats_choice, leader_char, line_look, sample_looks};
use super::shell::{Next, go};
use super::{CitationForm, Dialog, RefsDialog, Serialize, Ui, Value, WordApp, buttons, json, vec2};

// ---------------------------------------------------------------------------------------------
// Table of Authorities

/// The Table of Authorities dialog's fields.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthoritiesForm {
    /// 0 for All (a table per category that has citations), else 1–16.
    pub category: u64,
    pub passim: bool,
    pub keep_formatting: bool,
    pub leader: String,
    /// Formats: `template` or a named format.
    pub format: String,
}

impl AuthoritiesForm {
    /// Word's defaults: All categories, Use passim and Keep original formatting checked, dots.
    pub fn read(_app: &WordApp) -> AuthoritiesForm {
        AuthoritiesForm { category: 0, passim: true, keep_formatting: true, leader: "dot".into(), format: "template".into() }
    }

    /// `references.tableOfAuthorities` parameters.
    pub fn params(&self) -> Value {
        json!({"category": self.category, "passim": self.passim, "keepFormatting": self.keep_formatting, "tabLeader": self.leader, "format": self.format})
    }
}

/// Word's style for the entries of a table of authorities.
const TOA_STYLE: &str = "TableofAuthorities";

/// The category list's names: All, then the 16 categories as Mark Citation names them.
fn category_list(app: &WordApp) -> Vec<String> {
    std::iter::once(tl!("All").to_string()).chain(shown_category_names(app)).collect()
}

/// Draws the preview, category list, Use passim, Keep original formatting and tab leader, jumps
/// to Mark Citation, and runs `references.tableOfAuthorities` on OK.
pub(super) fn authorities_ui(app: &mut WordApp, ui: &mut Ui, f: &mut AuthoritiesForm) -> Next {
    let passim = if f.passim { tl!("passim").to_string() } else { "1, 4, 5, 6, 9".to_string() };
    let lines = vec![
        (0, tl!("Cases").to_string(), String::new()),
        (0, tl!("Doe v. Roe").to_string(), "1, 4".to_string()),
        (0, tl!("Smith v. Jones").to_string(), passim),
    ];
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.label(tl!("Print Preview"));
            let heading = line_look(app, ListKind::Authorities, &f.format, "TOAHeading");
            sample_looks(ui, &lines, true, leader_char(&f.leader), &[heading, LineLook::default(), LineLook::default()]);
        });
        ui.add_space(10.0);
        ui.vertical(|ui| {
            let category_label = ui.label(tl!("Category:"));
            let names = category_list(app);
            egui::ScrollArea::vertical().id_salt("toa_cat").max_height(140.0).show(ui, |ui| {
                ui.set_min_width(180.0);
                for (c, name) in (0..=16u64).zip(names) {
                    ui.selectable_value(&mut f.category, c, name).labelled_by(category_label.id);
                }
            });
        });
    });
    ui.add_space(6.0);
    if let Some(o) = formats_choice(ui, "toa_format", ListKind::Authorities, &mut f.format)
        && let Some(l) = o.leader
    {
        f.leader = l.into();
    }
    ui.checkbox(&mut f.passim, tl!("Use passim"));
    ui.checkbox(&mut f.keep_formatting, tl!("Keep original formatting"));
    ui.horizontal(|ui| {
        let leader_label = ui.label(tl!("Tab leader:"));
        let opts: Vec<(String, &str)> = LEADERS.iter().map(|(v, l)| (v.to_string(), *l)).collect();
        choice(ui, "toa_leader", &mut f.leader, &opts, &leader_label);
    });
    ui.add_space(4.0);
    ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
    let mut mark = false;
    let mut modify = false;
    ui.horizontal(|ui| {
        mark = ui.button(tl!("Mark Citation…")).clicked();
        // Modify… edits the Table of Authorities style, which only From template uses as it is;
        // the style is there once the document has a table of authorities.
        let can = f.format == "template" && app.session.doc.styles.get(TOA_STYLE).is_some();
        modify = ui.add_enabled(can, egui::Button::new(tl!("Modify…"))).clicked();
    });
    if mark {
        return go(RefsDialog::MarkCitation(CitationForm::read(app)));
    }
    if modify && let Some(mut d) = Dialog::modify_style(app, TOA_STYLE) {
        if let Dialog::ModifyStyle { resume, .. } = &mut d {
            *resume = Some(Box::new(Dialog::Refs(Box::new(RefsDialog::Authorities(f.clone())))));
        }
        app.dialog = Some(d);
        return Next::Close;
    }
    let (ok, cancel) = buttons(ui, tl!("OK"));
    if ok && let Err(e) = app.run("references.tableOfAuthorities", f.params()) {
        app.status(e);
    }
    if ok || cancel { Next::Close } else { Next::Stay }
}
