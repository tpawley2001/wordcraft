//! The Formats list in the Table of Contents, Table of Figures, Index and Table of Authorities
//! dialogs: Word's lists in Word's order, From template when the dialog opens, Modify… only
//! with From template, and a picked format setting the tab leader.

use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use wordcraft_engine::Session;
use wordcraft_engine::cmd::references::list_formats::ListKind;

use super::common::format_list;
use super::*;
use crate::Services;

fn app() -> WordApp {
    WordApp::new(Session::new(wordcraft_doc::Document::from_text("One\nbody")), Services::default())
}

type H = egui_kittest::Harness<'static, (WordApp, Dialog)>;

fn drawn(d: RefsDialog) -> H {
    let mut h = egui_kittest::Harness::builder().with_size(vec2(700.0, 900.0)).with_context_setup(crate::theme::install_fonts).build_ui_state(
        |ui, (app, dialog): &mut (WordApp, Dialog)| {
            ui.set_width(600.0);
            crate::dialogs::dispatch::body(app, ui, dialog);
        },
        (app(), Dialog::Refs(Box::new(d))),
    );
    h.run_steps(3);
    h
}

fn refs(h: &H) -> RefsDialog {
    match &h.state().1 {
        Dialog::Refs(d) => (**d).clone(),
        d => panic!("not a references dialog: {d:?}"),
    }
}

/// Picks `label` in the Formats drop-down.
fn pick(h: &mut H, label: &str) {
    h.get_by_role_and_label(Role::ComboBox, "Formats:").click();
    h.run_steps(2);
    h.get_by_label(label).click();
    h.run_steps(3);
}

fn modify_enabled(h: &H) -> bool {
    !h.get_by_role_and_label(Role::Button, "Modify…").accesskit_node().is_disabled()
}

#[test]
fn forms_open_at_from_template_and_send_the_format() {
    let a = app();
    let mut toc = TocForm::read(&a);
    let mut tof = FiguresForm::read(&a);
    let mut idx = IndexForm::read(&a);
    let mut toa = AuthoritiesForm::read(&a);
    assert_eq!([&toc.format, &tof.format, &idx.format, &toa.format], ["template"; 4]);
    toc.format = "modern".into();
    tof.format = "centered".into();
    idx.format = "bulleted".into();
    toa.format = "formal".into();
    assert_eq!(
        [&toc.params()["format"], &tof.params()["format"], &idx.params()["format"], &toa.params()["format"]],
        ["modern", "centered", "bulleted", "formal"]
    );
}

#[test]
fn format_lists_are_words() {
    let labels = |k| format_list(k).into_iter().map(|(_, l)| l).collect::<Vec<_>>();
    assert_eq!(labels(ListKind::Toc), ["From template", "Classic", "Distinctive", "Fancy", "Modern", "Formal", "Simple"]);
    assert_eq!(labels(ListKind::Figures), ["From template", "Classic", "Distinctive", "Centered", "Formal", "Simple"]);
    assert_eq!(labels(ListKind::Index), ["From template", "Classic", "Fancy", "Modern", "Bulleted", "Formal", "Simple"]);
    assert_eq!(labels(ListKind::Authorities), ["From template", "Classic", "Distinctive", "Formal", "Simple"]);
}

#[test]
fn toc_modify_only_from_template_and_formats_set_the_leader() {
    let mut h = drawn(RefsDialog::Toc(TocForm::read(&app())));
    assert!(modify_enabled(&h));
    pick(&mut h, "Simple");
    let RefsDialog::Toc(f) = refs(&h) else { panic!("left the dialog") };
    assert_eq!((f.format.as_str(), f.leader.as_str()), ("simple", "none"));
    assert!(!modify_enabled(&h), "Modify… is greyed out for a named format");
    pick(&mut h, "Formal");
    let RefsDialog::Toc(f) = refs(&h) else { panic!("left the dialog") };
    assert_eq!(f.leader, "dot");
    pick(&mut h, "From template");
    assert!(modify_enabled(&h));
}

#[test]
fn figures_centered_turns_right_alignment_off() {
    let mut h = drawn(RefsDialog::Figures(FiguresForm::read(&app())));
    pick(&mut h, "Centered");
    let RefsDialog::Figures(f) = refs(&h) else { panic!("left the dialog") };
    assert_eq!((f.format.as_str(), f.right_align, f.leader.as_str()), ("centered", false, "none"));
}
