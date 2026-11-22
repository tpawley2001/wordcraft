//! Font › Text Effects…: Format Text Effects, applied with the Font dialog's OK.

use super::text_effects::{FillKind, GlowForm, LineKind, ReflectionForm, TextEffectsForm};
use super::*;
use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use wordcraft_doc::Rgb;
use wordcraft_doc::wordart::{TextEffects, TextFill};
use wordcraft_engine::Session;

/// `text` with every character selected.
fn selected(text: &str) -> WordApp {
    let mut app = WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    let _ = app.run("document.setText", json!({"text": text}));
    let _ = app.run("select.all", json!({}));
    app
}

fn effects_at(app: &WordApp, i: usize) -> Option<TextEffects> {
    app.session.doc.para_at(&wordcraft_doc::Pos::body(0, 0)).and_then(|p| p.props_of_char(i).text_effects.as_deref().cloned())
}

fn harness(app: WordApp) -> egui_kittest::Harness<'static, WordApp> {
    egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 1000.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    )
}

/// The Font dialog open on `app`'s selection, with Format Text Effects open above it.
fn with_text_effects_open(mut app: WordApp) -> egui_kittest::Harness<'static, WordApp> {
    app.dialog = Dialog::open("font", &mut app);
    let mut h = harness(app);
    h.run_steps(4);
    h.get_by_role_and_label(Role::Button, "Text Effects…").click();
    h.run_steps(3);
    let _ = h.get_by_label("Text Fill & Outline");
    h
}

/// The open Format Text Effects form.
fn form<'a>(h: &'a mut egui_kittest::Harness<'static, WordApp>) -> &'a mut TextEffectsForm {
    match &mut h.state_mut().dialog {
        Some(Dialog::Font { effects_edit: Some(f), .. }) => f,
        _ => panic!("Format Text Effects isn't open"),
    }
}

/// Format Text Effects' OK (Enter), then the Font dialog's OK.
fn ok_both(h: &mut egui_kittest::Harness<'static, WordApp>) {
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert!(matches!(&h.state().dialog, Some(Dialog::Font { effects_edit: None, .. })), "Format Text Effects closed, the Font dialog stays");
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run_steps(4);
    assert!(h.state().dialog.is_none());
}

/// Edits the form of a fresh "Example" run (`setup` formats it first), OKs both dialogs and
/// returns the run's effects.
fn applied(setup: &[Value], edit: impl FnOnce(&mut TextEffectsForm)) -> Option<TextEffects> {
    let mut app = selected("Example");
    for v in setup {
        let _ = app.run("format.textEffects", v.clone());
    }
    let mut h = with_text_effects_open(app);
    edit(form(&mut h));
    ok_both(&mut h);
    effects_at(h.state(), 0)
}

#[test]
fn font_dialog_has_a_text_effects_button() {
    let mut app = selected("Example");
    app.dialog = Dialog::open("font", &mut app);
    let mut h = harness(app);
    h.run_steps(4);
    let _ = h.get_by_role_and_label(Role::Button, "Text Effects…");
}

#[test]
fn solid_fill_from_format_text_effects_applies_with_font_ok() {
    let fx = applied(&[], |f| {
        f.fill = FillKind::Solid;
        f.fill_color = "FF0000".into();
        f.fill_transparency = 25.0;
    });
    assert_eq!(fx.and_then(|fx| fx.fill), Some(TextFill::Solid { color: Rgb(0xFF, 0, 0), transparency: 25.0 }));
}

#[test]
fn no_fill_and_gradient_fill_apply() {
    let fx = applied(&[], |f| f.fill = FillKind::None);
    assert_eq!(fx.and_then(|fx| fx.fill), Some(TextFill::None));
    let fx = applied(&[], |f| {
        f.fill = FillKind::Gradient;
        (f.grad_a, f.grad_b, f.grad_angle) = ("000000".into(), "FFFFFF".into(), 90.0);
    });
    let Some(TextFill::Gradient { stops, angle, .. }) = fx.and_then(|fx| fx.fill) else { panic!("no gradient fill") };
    let colours: Vec<Rgb> = stops.iter().map(|s| s.color).collect();
    assert_eq!((colours, angle), (vec![Rgb::BLACK, Rgb::WHITE], 90.0));
}

#[test]
fn outline_glow_and_reflection_apply() {
    let fx = applied(&[], |f| {
        f.outline = LineKind::Solid;
        (f.line_color, f.line_width) = ("0000FF".into(), 1.5);
        f.glow = Some(GlowForm { color: "00FF00".into(), size: 5.0, transparency: 60.0 });
        f.reflection = Some(ReflectionForm { transparency: 50.0, size: 30.0, distance: 2.0 });
    })
    .unwrap_or_default();
    let o = fx.outline.unwrap_or_default();
    assert_eq!((o.color, o.width), (Some(Rgb(0, 0, 0xFF)), 1.5));
    let g = fx.glow.unwrap_or_default();
    assert_eq!((g.color, g.size, g.transparency), (Rgb(0, 0xFF, 0), 5.0, 60.0));
    let r = fx.reflection.unwrap_or_default();
    assert_eq!((r.transparency, r.size, r.distance), (50.0, 30.0, 2.0));
}

#[test]
fn turning_shadow_off_removes_it() {
    let fx = applied(&[json!({"shadow": {"color": "000000", "blur": 4, "distance": 3, "angle": 45}})], |f| {
        assert!(f.shadow.is_some(), "the form shows the run's shadow");
        f.shadow = None;
    });
    assert!(fx.and_then(|fx| fx.shadow).is_none());
}

#[test]
fn unchanged_form_sends_nothing() {
    let mut app = selected("Example");
    let _ = app.run("format.textEffects", json!({"glow": {"color": "00FF00", "size": 5}}));
    let (doc, depth) = (app.session.doc.clone(), app.session.undo_depth());
    let mut h = with_text_effects_open(app);
    ok_both(&mut h);
    assert_eq!(h.state().session.undo_depth(), depth, "no undo step");
    assert!(h.state().session.doc == doc, "document unchanged");
}

#[test]
fn cancel_in_either_dialog_discards() {
    // Format Text Effects' Cancel (Escape), then the Font dialog's OK.
    let mut h = with_text_effects_open(selected("Example"));
    form(&mut h).fill = FillKind::None;
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(matches!(&h.state().dialog, Some(Dialog::Font { effects_edit: None, effects: None, .. })), "the Font dialog stays");
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run_steps(4);
    assert!(effects_at(h.state(), 0).is_none());
    // Format Text Effects' OK, then the Font dialog's Cancel.
    let app = selected("Example");
    let (doc, depth) = (app.session.doc.clone(), app.session.undo_depth());
    let mut h = with_text_effects_open(app);
    form(&mut h).fill = FillKind::None;
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "Cancel").click();
    h.run_steps(4);
    assert!(h.state().dialog.is_none());
    assert_eq!(h.state().session.undo_depth(), depth);
    assert!(h.state().session.doc == doc, "document unchanged");
}

#[test]
fn form_reads_the_current_effects() {
    let mut app = selected("Example");
    let _ = app.run("format.textEffects", json!({"fill": {"color": "FF0000"}}));
    let mut h = with_text_effects_open(app);
    let f = form(&mut h);
    assert_eq!((f.fill, f.fill_color.as_str()), (FillKind::Solid, "FF0000"));
    assert!(f.params().is_empty(), "nothing changed yet");
    let _ = h.get_by_label("Solid fill");
}

#[test]
fn font_dialog_and_text_effects_are_one_undo_step() {
    let mut app = selected("Example");
    let depth = app.session.undo_depth();
    let mut h = with_text_effects_open({
        app.dialog = None;
        app
    });
    let f = form(&mut h);
    (f.fill, f.fill_color) = (FillKind::Solid, "FF0000".into());
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    if let Some(Dialog::Font { bold, .. }) = &mut h.state_mut().dialog {
        *bold = true;
    }
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run_steps(4);
    let props = |app: &WordApp| app.session.doc.para_at(&wordcraft_doc::Pos::body(0, 0)).map(|p| p.props_of_char(0).clone()).unwrap_or_default();
    let p = props(h.state());
    assert_eq!(p.bold, Some(true));
    assert!(p.text_effects.is_some(), "red fill applied");
    assert_eq!(h.state().session.undo_depth(), depth + 1, "one undo step");
    let _ = h.state_mut().run("edit.undo", json!({}));
    let p = props(h.state());
    assert!(p.bold != Some(true) && p.text_effects.is_none(), "one Undo removes both");
}
