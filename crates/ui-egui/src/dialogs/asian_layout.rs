//! Home › Paragraph › Asian Layout: the Fit Text, Two Lines in One and Horizontal in Vertical
//! dialogs. Each ends in `format.fitText`, `format.twoLinesInOne` or
//! `format.horizontalInVertical`, and opens on what `format.asianLayout` reports.

use super::chrome::buttons;
use super::{Dialog, MeasureExt, Sense, Tokens, Ui, WordApp, json, vec2};

/// The width Fit Text offers when the selection has none, points (1 in).
const DEFAULT_FIT_WIDTH: f32 = 72.0;

/// Bracket pairs as the file stores them, with the opening and closing characters the lists show.
const PAIRS: [(&str, &str, &str); 4] = [("round", "(", ")"), ("square", "[", "]"), ("angle", "<", ">"), ("curly", "{", "}")];

/// The dialog `name` for the selection.
pub(super) fn open(name: &str, app: &mut WordApp) -> Dialog {
    let st = app.session.run("format.asianLayout", &json!({})).unwrap_or_default();
    let text = app.session.selected_text();
    match name {
        "fitText" => {
            let width = st["fitText"]["width"].as_f64().map(|w| w as f32);
            Dialog::FitText { width: width.unwrap_or(DEFAULT_FIT_WIDTH), has: width.is_some() }
        }
        "twoLinesInOne" => {
            let two = &st["twoLinesInOne"];
            let brackets = two["brackets"].as_str().unwrap_or("none");
            let has = !two.is_null();
            Dialog::TwoLinesInOne {
                on: true,
                enclose: has && brackets != "none",
                pair: if PAIRS.iter().any(|p| p.0 == brackets) { brackets.to_string() } else { "round".to_string() },
                text,
                has,
            }
        }
        _ => {
            let hv = &st["horizontalInVertical"];
            Dialog::HorizontalInVertical { fit: hv["fitInLine"].as_bool().unwrap_or(true), text, has: !hv.is_null() }
        }
    }
}

/// Returns true to close.
pub(super) fn body(app: &mut WordApp, ui: &mut Ui, d: &mut Dialog) -> bool {
    match d {
        Dialog::FitText { width, has } => fit_text(app, ui, width, *has),
        Dialog::TwoLinesInOne { on, enclose, pair, text, has } => two_lines(app, ui, on, enclose, pair, text, *has),
        Dialog::HorizontalInVertical { fit, text, has } => horizontal(app, ui, fit, text, *has),
        _ => false,
    }
}

/// A Remove button on its own row; true when pressed.
fn remove_button(ui: &mut Ui, enabled: bool) -> bool {
    ui.add_space(6.0);
    ui.add_enabled(enabled, egui::Button::new(crate::tl!("Remove"))).clicked()
}

fn fit_text(app: &mut WordApp, ui: &mut Ui, width: &mut f32, has: bool) -> bool {
    let unit = crate::options::unit();
    let per = unit.pt_per_unit();
    let mut shown = *width / per;
    ui.horizontal(|ui| {
        let label = ui.label(crate::tl!("New text width:"));
        let field = egui::DragValue::new(&mut shown)
            .speed(1.0 / per)
            .range(0.1 / per..=wordcraft_engine::cmd::asian_layout::MAX_FIT_WIDTH / per)
            .max_decimals(2)
            .update_while_editing(false)
            .measure(unit);
        if ui.add(field).labelled_by(label.id).changed() {
            *width = (shown * per).clamp(0.1, wordcraft_engine::cmd::asian_layout::MAX_FIT_WIDTH);
        }
    });
    if remove_button(ui, has) {
        let _ = app.run("format.fitText", json!({"remove": true}));
        return true;
    }
    let (ok, cancel) = buttons(ui, crate::tl!("OK"));
    if ok {
        let _ = app.run("format.fitText", json!({"width": *width}));
    }
    ok || cancel
}

fn two_lines(app: &mut WordApp, ui: &mut Ui, on: &mut bool, enclose: &mut bool, pair: &mut String, text: &str, has: bool) -> bool {
    ui.checkbox(on, crate::tl!("Two lines in one"));
    ui.add_enabled_ui(*on, |ui| {
        ui.checkbox(enclose, crate::tl!("Enclose in brackets"));
        ui.add_enabled_ui(*enclose, |ui| {
            ui.horizontal(|ui| {
                // The file stores matched pairs only, so either list picks the pair.
                for (side, title, salt) in [(1usize, "Opening bracket:", "two_lines_open"), (2, "Closing bracket:", "two_lines_close")] {
                    let label = ui.label(crate::tl!(title));
                    let current = PAIRS.iter().find(|p| p.0 == pair.as_str()).map_or("", |p| if side == 1 { p.1 } else { p.2 });
                    let combo = craft_ui::ComboBox::from_id_salt(salt).selected_text(current).show_ui(ui, |ui| {
                        for p in PAIRS {
                            let shown = if side == 1 { p.1 } else { p.2 };
                            ui.selectable_value(pair, p.0.to_string(), shown);
                        }
                    });
                    combo.response.labelled_by(label.id);
                    ui.add_space(8.0);
                }
            });
        });
    });
    ui.add_space(6.0);
    ui.label(crate::tl!("Preview"));
    let brackets = PAIRS.iter().find(|p| *enclose && p.0 == pair.as_str()).map(|p| (p.1, p.2));
    preview(ui, text, *on, brackets, false);
    if remove_button(ui, has) {
        let _ = app.run("format.twoLinesInOne", json!({"on": false}));
        return true;
    }
    let (ok, cancel) = buttons(ui, crate::tl!("OK"));
    if ok {
        let brackets = if *enclose { pair.as_str() } else { "none" };
        let params = if *on { json!({"on": true, "brackets": brackets}) } else { json!({"on": false}) };
        if *on || has {
            let _ = app.run("format.twoLinesInOne", params);
        }
    }
    ok || cancel
}

fn horizontal(app: &mut WordApp, ui: &mut Ui, fit: &mut bool, text: &str, has: bool) -> bool {
    ui.checkbox(fit, crate::tl!("Fit in one line"));
    ui.add_space(6.0);
    ui.label(crate::tl!("Preview"));
    preview(ui, text, true, None, *fit);
    if remove_button(ui, has) {
        let _ = app.run("format.horizontalInVertical", json!({"on": false}));
        return true;
    }
    let (ok, cancel) = buttons(ui, crate::tl!("OK"));
    if ok {
        let _ = app.run("format.horizontalInVertical", json!({"on": true, "fitInLine": *fit}));
    }
    ok || cancel
}

/// A sample of the selected text: as two half-size lines (with `brackets` around them) when
/// `two` is on, else on one line, squeezed into a character's width when `squeeze` is on.
fn preview(ui: &mut Ui, text: &str, two: bool, brackets: Option<(&str, &str)>, squeeze: bool) {
    let t = Tokens::get(ui.ctx());
    let (r, resp) = ui.allocate_exact_size(vec2(260.0, 64.0), Sense::hover());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, crate::tl!("Preview")));
    let p = ui.painter_at(r);
    p.rect_filled(r, 2.0, t.input);
    p.rect_stroke(r, 2.0, egui::Stroke::new(1.0, t.border_strong), egui::StrokeKind::Inside);
    let ink = ui.visuals().text_color();
    let sample: String = text.lines().next().unwrap_or("").chars().take(24).collect();
    let c = r.center();
    let full = 22.0;
    if two {
        let n = sample.chars().count();
        let first: String = sample.chars().take(n.div_ceil(2)).collect();
        let second: String = sample.chars().skip(n.div_ceil(2)).collect();
        let half = egui::FontId::proportional(full / 2.0);
        let w = [&first, &second].iter().map(|s| p.layout_no_wrap((*s).clone(), half.clone(), ink).size().x).fold(0.0, f32::max);
        p.text(c - vec2(0.0, full / 4.0), egui::Align2::CENTER_CENTER, first, half.clone(), ink);
        p.text(c + vec2(0.0, full / 4.0), egui::Align2::CENTER_CENTER, second, half, ink);
        if let Some((open, close)) = brackets {
            let big = egui::FontId::proportional(full);
            p.text(c - vec2(w / 2.0 + 2.0, 0.0), egui::Align2::RIGHT_CENTER, open, big.clone(), ink);
            p.text(c + vec2(w / 2.0 + 2.0, 0.0), egui::Align2::LEFT_CENTER, close, big, ink);
        }
    } else {
        let font = egui::FontId::proportional(if squeeze { full / 2.0 } else { full });
        p.text(c, egui::Align2::CENTER_CENTER, sample, font, ink);
    }
}
