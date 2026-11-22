//! Settings added after #4038 must remain inside the restored section panels.

use super::*;
use egui_kittest::kittest::Queryable;
use wordcraft_engine::Session;

fn app() -> WordApp {
    WordApp::new(Session::new(wordcraft_doc::Document::from_text("Example")), crate::Services::default())
}

fn drawn(app: WordApp, name: &str) -> egui_kittest::Harness<'static, (WordApp, Dialog)> {
    drawn_with(app, name, true)
}

/// Some older layout dialogs still have controls without an accessible name (they predate
/// #4038 and are unchanged here); their section checks run without kittest's name check.
fn drawn_unnamed(app: WordApp, name: &str) -> egui_kittest::Harness<'static, (WordApp, Dialog)> {
    drawn_with(app, name, false)
}

fn drawn_with(mut app: WordApp, name: &str, accessibility: bool) -> egui_kittest::Harness<'static, (WordApp, Dialog)> {
    let dialog = Dialog::open(name, &mut app).expect("dialog opens");
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(1100.0, 1800.0))
        .with_accessibility_check(accessibility)
        .with_context_setup(crate::theme::install_fonts)
        .build_ui_state(
            |ui, (app, dialog): &mut (WordApp, Dialog)| {
                ui.set_width(1000.0);
                dispatch::body(app, ui, dialog);
            },
            (app, dialog),
        );
    h.run_steps(4);
    h
}

/// Match the section's painted frame, rather than merely finding its heading: a control
/// rendered below a closed section would still be accessible, but would fail this check.
fn in_panel(h: &egui_kittest::Harness<'_, (WordApp, Dialog)>, label: &str, heading: Option<&str>) {
    let control = h.get_by_label(label).rect();
    let title = heading.map(|text| h.get_by_label(text).rect());
    let tokens = Tokens::get(&h.ctx);
    let fill = h.ctx.global_style().visuals.window_fill.lerp_to_gamma(tokens.text, 0.04);
    fn contains(shape: &egui::epaint::Shape, control: egui::Rect, title: Option<egui::Rect>, fill: egui::Color32) -> bool {
        match shape {
            egui::epaint::Shape::Rect(r) => {
                r.corner_radius == egui::CornerRadius::same(6)
                    && r.fill == fill
                    && r.stroke.width == 1.0
                    && r.rect.contains_rect(control)
                    && title.is_none_or(|title| r.rect.contains_rect(title))
            }
            egui::epaint::Shape::Vec(shapes) => shapes.iter().any(|s| contains(s, control, title, fill)),
            _ => false,
        }
    }
    assert!(h.output().shapes.iter().any(|s| contains(&s.shape, control, title, fill)), "{label} belongs inside its section panel");
}

#[test]
fn font_sections_keep_double_strike_and_opentype() {
    // P0220 / P0279, November 2026: double strike and OpenType feature rows.
    let h = drawn(app(), "font");
    in_panel(&h, "Double strikethrough", Some("Effects"));
    in_panel(&h, "Use Contextual Alternates", Some("OpenType Features"));
}

#[test]
fn paragraph_sections_keep_grid_options() {
    // P0241, November 2026: the two grid-related paragraph options.
    let h = drawn(app(), "paragraph");
    in_panel(&h, "Automatically adjust right indent when document grid is defined", Some("Indentation"));
    in_panel(&h, "Snap to grid when document grid is defined", Some("Spacing"));
}

#[test]
fn page_setup_sections_keep_suppress_endnotes_and_gutter() {
    // P0271 / P0230, November 2026: section endnotes and gutter settings.
    let h = drawn(app(), "pageSetup");
    in_panel(&h, "Suppress endnotes", Some("Document Grid"));
    in_panel(&h, "Gutter position:", Some("Margins"));
    in_panel(&h, "Header:", Some("Headers and footers"));
}

#[test]
fn table_properties_sections_keep_measure_and_alt_text() {
    // P0252, 2026-11-11: preferred-width units and table alternative text.
    let mut a = app();
    a.run("insert.table", json!({"rows": 2, "cols": 2})).unwrap();
    let h = drawn(a, "tableProperties");
    in_panel(&h, "Measure in:", Some("Table"));
    in_panel(&h, "Description", Some("Alt Text"));
}

#[test]
fn page_number_sections_keep_chapter_number() {
    // P0115, November 2026: chapter numbering controls.
    let h = drawn_unnamed(app(), "pageNumbers");
    in_panel(&h, "Include chapter number", None);
}

#[test]
fn label_sections_keep_custom_label_details() {
    // P0127, November 2026: custom label dimensions; New Label… lives in Label Options (P0916).
    let mut h = drawn_unnamed(app(), "labels");
    h.get_by_label("Options…").click();
    h.run_steps(4);
    h.get_by_label("New Label…").click();
    h.run_steps(4);
    in_panel(&h, "Label name:", None);
}

#[test]
fn sort_sections_keep_key_types() {
    // P0029, November 2026: three sort keys with Text, Number or Date types.
    let mut a = app();
    a.run("insert.table", json!({"rows": 2, "cols": 2})).unwrap();
    let h = drawn_unnamed(a, "tableSort");
    let types = h.query_all_by_label("Type:").collect::<Vec<_>>();
    assert_eq!(types.len(), 3);
    for control in types {
        let rect = control.rect();
        assert!(
            h.output().shapes.iter().any(|shape| matches!(&shape.shape,
                egui::epaint::Shape::Rect(r) if r.corner_radius == egui::CornerRadius::same(6) && r.stroke.width == 1.0 && r.rect.contains_rect(rect)
            )),
            "each key's Type belongs in a section"
        );
    }
}

#[test]
fn note_sections_keep_formatted_start() {
    // P0260, 2026-11-11: Start at displays the selected number format.
    let mut h = drawn_unnamed(app(), "noteOptions");
    let Dialog::NoteOptions { form } = &mut h.state_mut().1 else { panic!("note dialog") };
    form.fmt[0] = "chicago".into();
    h.run_steps(4);
    in_panel(&h, "Start at:", Some("Format"));
    assert!(
        h.query(egui_kittest::kittest::By::new().role(egui::accesskit::Role::SpinButton).value("*")).is_some(),
        "Start at keeps its symbol formatter"
    );
}
