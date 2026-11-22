//! Columns, Symbol and Field dialogs (#321): Layout › Columns › More Columns…, Insert › Symbol ›
//! More Symbols… and Insert › Quick Parts › Field…. Each ends by running one command
//! (`layout.columns`, `insert.symbol`, `insert.field`), so scripts and agents get the same result
//! without the dialog. Shown through [`crate::dialogs::Dialog::Insert`].

use egui::{Color32, Rect, Sense, Stroke, Ui, pos2, vec2};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::WordApp;
use crate::options::MeasureExt;
use crate::theme::{Tokens, regular, semibold};

mod alignment_tab;
mod columns;
mod date_time;
mod field;
mod frame;
mod symbol;

use alignment_tab::alignment_tab_ui;
pub use alignment_tab::{ALIGNMENT_TAB_LEADERS, AlignmentTabForm, alignment_tab_ok};
pub use columns::{ColumnsForm, DropCapForm};
use columns::{columns_ui, drop_cap_ui};
pub use date_time::DateTimeForm;
#[cfg(test)]
pub(crate) use date_time::date_time_preview_matches;
use date_time::date_time_ui;
use field::field_ui;
pub use field::{DATE_FORMATS, FIELD_CATEGORIES, FIELDS, FieldForm, FieldKind, NUMBER_FORMATS, STYLEREF_SWITCHES, field_kind};
use frame::frame_ui;
pub use frame::{FrameAxis, FrameForm};
use symbol::symbol_ui;
pub use symbol::{
    RECENT_SYMBOLS, RecentSymbol, SPECIAL, SUBSETS, SymbolForm, SymbolFrom, char_from_code, code_text, cp1252_byte, grid_chars, remember_symbol,
    subset_of, symbol_autocorrect, symbol_shortcut,
};

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "form", rename_all = "camelCase")]
pub enum InsertDialog {
    /// Date & Time insertion dialog.
    DateTime(DateTimeForm),
    Columns(ColumnsForm),
    Symbol(SymbolForm),
    Field(FieldForm),
    SmartArt(crate::dialogs_smart_art::SmartArtForm),
    ChartType(crate::dialogs_chart::ChartTypeForm),
    ChartData(crate::dialogs_chart::ChartDataForm),
    AddTrendline(crate::dialogs_chart::AddTrendlineForm),
    DefineBullet(crate::dialogs_bullet::DefineBulletForm),
    DropCap(DropCapForm),
    /// Format Frame (right-click a framed paragraph).
    Frame(FrameForm),
    AlignmentTab(AlignmentTabForm),
}

impl InsertDialog {
    /// The dialog name used in command dispatch and UI state.
    pub fn name(&self) -> &'static str {
        match self {
            InsertDialog::DateTime(_) => "dateTime",
            InsertDialog::Columns(_) => "columns",
            InsertDialog::Symbol(_) => "symbol",
            InsertDialog::Field(_) => "field",
            InsertDialog::SmartArt(_) => "insertSmartArt",
            InsertDialog::ChartType(f) if f.change => "changeChartType",
            InsertDialog::ChartType(_) => "insertChart",
            InsertDialog::ChartData(_) => "chartData",
            InsertDialog::AddTrendline(_) => "addTrendline",
            InsertDialog::DefineBullet(_) => "defineBullet",
            InsertDialog::DropCap(_) => "dropCap",
            InsertDialog::Frame(_) => "formatFrame",
            InsertDialog::AlignmentTab(_) => "alignmentTab",
        }
    }

    /// The window title (English; the caller translates it).
    pub fn title(&self) -> &'static str {
        match self {
            InsertDialog::DateTime(_) => "Date and Time",
            InsertDialog::Columns(_) => "Columns",
            InsertDialog::Symbol(_) => "Symbol",
            InsertDialog::Field(_) => "Field",
            InsertDialog::SmartArt(_) => "Insert Diagram",
            InsertDialog::ChartType(f) if f.change => "Change Chart Type",
            InsertDialog::ChartType(_) => "Insert Chart",
            InsertDialog::ChartData(_) => "Edit Data",
            InsertDialog::AddTrendline(_) => "Add Trendline",
            InsertDialog::DefineBullet(_) => "Define New Bullet",
            InsertDialog::DropCap(_) => "Drop Cap",
            InsertDialog::Frame(_) => "Frame",
            InsertDialog::AlignmentTab(_) => "Alignment Tab",
        }
    }
}

/// The dialog `ui.dialog` opens by `name`: `columns`, `symbol`, `specialCharacters`, `field`,
/// `insertChart`, `changeChartType`, `chartData` or `addTrendline` (the last three for the selected
/// chart; Add Trendline picks the series for a linear trendline),
/// `insertSmartArt`, `defineBullet` (Home › Bullets › Define New Bullet…), `dropCap` (Drop Cap
/// Options…, where the paragraph can take one), `formatFrame` (Format Frame…, in a text frame), or `alignmentTab` (Header & Footer › Insert
/// Alignment Tab).
pub fn open(name: &str, app: &WordApp) -> Option<InsertDialog> {
    Some(match name {
        "dateTime" => InsertDialog::DateTime(DateTimeForm::new(app)),
        "columns" => InsertDialog::Columns(ColumnsForm::read(app)),
        "symbol" => InsertDialog::Symbol(SymbolForm::new(app, 0)),
        "specialCharacters" => InsertDialog::Symbol(SymbolForm::new(app, 1)),
        "field" => InsertDialog::Field(FieldForm::new(app)),
        "insertSmartArt" => InsertDialog::SmartArt(crate::dialogs_smart_art::SmartArtForm::new(app)),
        "insertChart" => InsertDialog::ChartType(crate::dialogs_chart::ChartTypeForm::new(app, false)?),
        "changeChartType" => InsertDialog::ChartType(crate::dialogs_chart::ChartTypeForm::new(app, true)?),
        "chartData" => InsertDialog::ChartData(crate::dialogs_chart::ChartDataForm::new(app)?),
        "addTrendline" => InsertDialog::AddTrendline(crate::dialogs_chart::AddTrendlineForm::new(app, wordcraft_doc::chart::Trendline::Linear)?),
        "defineBullet" => InsertDialog::DefineBullet(crate::dialogs_bullet::DefineBulletForm::new(app)),
        "dropCap" => InsertDialog::DropCap(DropCapForm::read(app)?),
        "formatFrame" => InsertDialog::Frame(FrameForm::read(app)?),
        "alignmentTab" => InsertDialog::AlignmentTab(AlignmentTabForm::default()),
        _ => return None,
    })
}

/// Draws the dialog; returns true to close it.
pub fn body(app: &mut WordApp, ui: &mut Ui, d: &mut InsertDialog) -> bool {
    match d {
        InsertDialog::DateTime(f) => date_time_ui(app, ui, f),
        InsertDialog::Columns(f) => columns_ui(app, ui, f),
        InsertDialog::Symbol(f) => symbol_ui(app, ui, f),
        InsertDialog::Field(f) => field_ui(app, ui, f),
        InsertDialog::SmartArt(f) => crate::dialogs_smart_art::picker_ui(app, ui, f),
        InsertDialog::ChartType(f) => crate::dialogs_chart::type_ui(app, ui, f),
        InsertDialog::ChartData(f) => crate::dialogs_chart::data_ui(app, ui, f),
        InsertDialog::AddTrendline(f) => crate::dialogs_chart::trendline_ui(app, ui, f),
        InsertDialog::DefineBullet(f) => crate::dialogs_bullet::body(app, ui, f),
        InsertDialog::DropCap(f) => drop_cap_ui(app, ui, f),
        InsertDialog::Frame(f) => frame_ui(app, ui, f),
        InsertDialog::AlignmentTab(f) => alignment_tab_ui(app, ui, f),
    }
}

/// OK / Cancel (or another OK label); returns (ok, cancel). `ok_enabled` greys OK out.
pub(crate) fn buttons(ui: &mut Ui, ok: &str, cancel: &str, ok_enabled: bool) -> (bool, bool) {
    let mut r = (false, false);
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.with_layout(crate::rtl::far_side(ui, egui::Align::Center), |ui| {
            let (okb, cancelb) =
                crate::dialogs::ok_cancel_responses(ui, |ui| ui.add_enabled(ok_enabled, crate::widgets::primary_button(ui, tl!(ok))), tl!(cancel));
            if cancelb.clicked() || crate::dialogs::cancel_key_pressed(ui) {
                r.1 = true;
            }
            if okb.clicked() || (ok_enabled && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                r.0 = true;
            }
        });
    });
    r
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_alignment_tab;
#[cfg(test)]
mod tests_new_column;
#[cfg(test)]
mod tests_symbol_from;
#[cfg(test)]
mod tests_symbol_recent;
/// The Break dialog's OK: insert the break `kind` (a `layout.break` kind) and close the dialog.
pub fn break_dialog_ok(app: &mut WordApp, kind: &str) {
    match app.run("layout.break", json!({"kind": kind})) {
        Ok(_) => app.dialog = None,
        Err(message) => app.status(message),
    }
}

/// Draws Insert › Break, keeping command errors visible until OK succeeds or Cancel closes it.
pub(super) fn break_dialog(app: &mut WordApp, ui: &mut Ui, kind: &mut &'static str) -> bool {
    ui.group(|ui| {
        ui.label(tl!("Break types"));
        ui.radio_value(kind, "page", tl!("Page break"));
        ui.radio_value(kind, "column", tl!("Column break"));
        ui.radio_value(kind, "textWrapping", tl!("Text wrapping break"));
    });
    ui.add_space(8.0);
    ui.group(|ui| {
        ui.label(tl!("Section break types"));
        ui.radio_value(kind, "nextPage", tl!("Next page"));
        ui.radio_value(kind, "continuous", tl!("Continuous"));
        ui.radio_value(kind, "evenPage", tl!("Even page"));
        ui.radio_value(kind, "oddPage", tl!("Odd page"));
    });
    if let Some((message, _)) = &app.status_msg {
        ui.colored_label(ui.visuals().error_fg_color, message);
    }
    let (ok, cancel) = buttons(ui, "OK", "Cancel", true);
    if cancel {
        return true;
    }
    if ok {
        // The modal host temporarily takes the dialog while drawing its body. Put it back so
        // the same OK helper can close it on success and retain it on a refused command.
        app.dialog = Some(super::Dialog::Break { kind });
        break_dialog_ok(app, kind);
        return app.dialog.is_none();
    }
    false
}
