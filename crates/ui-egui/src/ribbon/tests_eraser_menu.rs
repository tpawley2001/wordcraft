//! Draw › Eraser is a split toggle, as in Word: the icon half picks up the eraser, the arrow
//! chooses the Stroke Eraser or the Point Eraser.

use super::*;
use egui_kittest::kittest::Queryable;
use wordcraft_doc::Document;
use wordcraft_engine::Session;
use wordcraft_engine::cmd::draw::{DrawMode, EraserKind};

fn harness() -> egui_kittest::Harness<'static, WordApp> {
    let a = WordApp::new(Session::new(Document::from_text("Ink")), crate::Services::default());
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(1800.0, 400.0))
        .with_context_setup(|ctx| ctx.set_fonts(crate::theme::font_definitions(false, false)))
        .build_ui_state(|ui, app: &mut WordApp| super::draw::draw(app, ui), a);
    h.run_steps(2);
    h
}

/// The Eraser's halves, the arrow lowest.
fn halves(h: &egui_kittest::Harness<'static, WordApp>) -> (egui::Rect, egui::Rect) {
    let rects: Vec<egui::Rect> = h.query_all_by_label("Eraser").map(|n| n.rect()).collect();
    assert!(rects.len() >= 2, "Eraser is a split button: {rects:?}");
    let key = |r: &egui::Rect| r.max.y;
    let arrow = *rects.iter().max_by(|a, b| key(a).total_cmp(&key(b))).unwrap();
    let main = *rects.iter().min_by(|a, b| key(a).total_cmp(&key(b))).unwrap();
    (main, arrow)
}

fn click_at(h: &mut egui_kittest::Harness<'static, WordApp>, r: egui::Rect) {
    h.query_all_by_label("Eraser").find(|n| n.rect() == r).unwrap().click();
    h.run_steps(2);
}

#[test]
fn eraser_arrow_lists_the_two_erasers_and_picks_one() {
    let mut h = harness();
    let (_, arrow) = halves(&h);
    click_at(&mut h, arrow);
    let y = |name: &str| h.query_all_by_label(name).map(|n| n.rect().min.y).fold(f32::NAN, f32::max);
    let (stroke, point) = (y("Stroke Eraser"), y("Point Eraser"));
    assert!(stroke.is_finite() && point.is_finite(), "both erasers are menu items");
    assert!(stroke < point, "Stroke Eraser comes first");
    assert_eq!(h.query_all_by_label_contains(" Eraser").count(), 2, "and nothing else");
    h.get_by_label("Point Eraser").click();
    h.run_steps(2);
    let draw = &h.state().session.view.draw;
    assert_eq!((draw.eraser, draw.mode), (EraserKind::Point, DrawMode::Eraser), "the point eraser is picked up");
}

#[test]
fn eraser_main_half_picks_up_the_eraser() {
    let mut h = harness();
    let (main, _) = halves(&h);
    click_at(&mut h, main);
    let draw = &h.state().session.view.draw;
    assert_eq!((draw.mode, draw.eraser), (DrawMode::Eraser, EraserKind::Stroke));
}
