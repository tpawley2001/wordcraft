//! Home › Editing › Select lists Word's items in Word's order (Select All, Select Objects, Select All
//! Text With Similar Formatting, Selection Pane…), with WordCraft's Select Paragraph and Select
//! Sentence after them; Select Objects is a mode with a check mark.
use super::home::select_items;
use super::*;
use egui_kittest::kittest::{By, NodeT, Queryable};
use wordcraft_engine::Session;

type H = egui_kittest::Harness<'static, WordApp>;

fn app(text: &str) -> WordApp {
    WordApp::new(Session::new(wordcraft_doc::Document::from_text(text)), crate::Services::default())
}

fn harness(app: WordApp) -> H {
    let mut h = egui_kittest::Harness::builder().with_size(vec2(400.0, 600.0)).build_ui_state(|ui, app: &mut WordApp| select_items(ui, app), app);
    h.run_steps(2);
    h
}

fn clean(l: &str) -> String {
    l.trim_start_matches('✓').trim().to_string()
}

/// The labels, top to bottom; panics when one is missing.
fn in_order(h: &H, labels: &[&str]) -> Vec<String> {
    let mut found: Vec<(f32, String)> = labels
        .iter()
        .map(|l| {
            let node = h
                .query_all(By::new().predicate(move |n| n.label().is_some_and(|x| clean(&x) == *l)))
                .next()
                .unwrap_or_else(|| panic!("menu has no `{l}`"));
            (node.rect().center().y, (*l).to_string())
        })
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, l)| l).collect()
}

/// Labels of the toggled-on items.
fn checked(h: &H) -> Vec<String> {
    h.query_all(By::new().predicate(|n| n.toggled() == Some(egui::accesskit::Toggled::True)))
        .filter_map(|n| n.accesskit_node().label())
        .map(|l| clean(&l))
        .collect()
}

const ITEMS: [&str; 6] =
    ["Select All", "Select Objects", "Select All Text With Similar Formatting", "Selection Pane…", "Select Paragraph", "Select Sentence"];

#[test]
fn select_menu_lists_words_items_in_words_order_then_paragraph_and_sentence() {
    let h = harness(app("Text"));
    assert_eq!(in_order(&h, &ITEMS), ITEMS);
}

#[test]
fn select_objects_is_off_and_unchecked_at_start() {
    let h = harness(app("Text"));
    assert!(!h.state().select_objects_mode());
    assert!(!checked(&h).iter().any(|l| l == "Select Objects"), "{:?}", checked(&h));
}

#[test]
fn select_objects_click_turns_the_mode_on_with_a_check_and_again_turns_it_off() {
    let mut h = harness(app("Text"));
    h.get_by(|n| n.label().is_some_and(|x| clean(&x) == "Select Objects")).click();
    h.run_steps(2);
    assert!(h.state().select_objects_mode());
    assert!(checked(&h).iter().any(|l| l == "Select Objects"), "{:?}", checked(&h));
    h.get_by(|n| n.label().is_some_and(|x| clean(&x) == "Select Objects")).click();
    h.run_steps(2);
    assert!(!h.state().select_objects_mode());
}

#[test]
fn set_select_objects_mode_shows_the_check_mark() {
    let mut a = app("Text");
    a.set_select_objects_mode(true);
    let h = harness(a);
    assert!(checked(&h).iter().any(|l| l == "Select Objects"), "{:?}", checked(&h));
}

/// Runs frames of the whole window, with a steady clock.
struct Window {
    ctx: egui::Context,
    t: f64,
}

impl Window {
    const SCREEN: egui::Rect = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1400.0, 1000.0));

    fn frame(&mut self, a: &mut WordApp, events: Vec<egui::Event>) {
        self.t += 1.0 / 60.0;
        let input = egui::RawInput { events, time: Some(self.t), screen_rect: Some(Self::SCREEN), ..Default::default() };
        self.ctx
            .run_ui(input, |ui| {
                a.logic(ui.ctx());
                a.ui(ui);
            })
            .drop_without_applying_deltas();
    }
}

fn button(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE }
}

/// Two floating shapes side by side on page 1, nothing selected; their screen frames once drawn.
fn two_shapes() -> (WordApp, Window, Vec<(wordcraft_doc::Pos, egui::Rect)>) {
    let mut a = app("one\ntwo\nthree\nfour\nfive");
    for (kind, x) in [("rectangle", 100), ("ellipse", 300)] {
        a.run("insert.shape", json!({"kind": kind, "width": 80, "height": 40})).unwrap();
        a.run("arrange.bounds", json!({"page": 0, "x": x, "y": 150})).unwrap();
        a.run("select.collapse", json!({"end": true})).unwrap();
    }
    a.run("caret.docStart", json!({})).unwrap();
    let mut w = Window { ctx: egui::Context::default(), t: 0.0 };
    for _ in 0..3 {
        w.frame(&mut a, vec![]);
    }
    let page = a.canvas.page_rects[0];
    let scale = a.canvas.scale;
    let shapes = a.session.layout().page_objects(0).iter().map(|o| (o.pos(), crate::frame::to_screen(page, scale, o.bounds()))).collect::<Vec<_>>();
    assert_eq!(shapes.len(), 2, "two floating shapes on the page");
    (a, w, shapes)
}

/// Presses at `from`, drags through the middle to `to` and lets go there.
fn drag(a: &mut WordApp, w: &mut Window, from: egui::Pos2, to: egui::Pos2) {
    w.frame(a, vec![egui::Event::PointerMoved(from)]);
    w.frame(a, vec![button(from, true)]);
    w.frame(a, vec![egui::Event::PointerMoved(from.lerp(to, 0.5))]);
    w.frame(a, vec![egui::Event::PointerMoved(to)]);
    w.frame(a, vec![button(to, false)]);
    w.frame(a, vec![]);
}

#[test]
fn select_objects_drag_around_one_shape_selects_only_that_one() {
    let (mut a, mut w, shapes) = two_shapes();
    a.set_select_objects_mode(true);
    let (first, r) = shapes.iter().min_by(|x, y| x.1.left().total_cmp(&y.1.left())).cloned().unwrap();
    let around = r.expand(12.0);
    assert!(shapes.iter().all(|(_, s)| s == &r || !around.intersects(*s)), "the rectangle reaches no other shape");
    drag(&mut a, &mut w, around.left_top(), around.right_bottom());
    assert_eq!(wordcraft_engine::cmd::objects::picked_objects(&a.session), vec![first]);
    assert!(a.select_objects_mode(), "the mode stays on after a selection");
}

#[test]
fn select_objects_drag_around_both_shapes_selects_both() {
    let (mut a, mut w, shapes) = two_shapes();
    a.set_select_objects_mode(true);
    let around = shapes.iter().fold(egui::Rect::NOTHING, |acc, (_, r)| acc.union(*r)).expand(12.0);
    drag(&mut a, &mut w, around.left_top(), around.right_bottom());
    let mut picked = wordcraft_engine::cmd::objects::picked_objects(&a.session);
    picked.sort();
    let mut want: Vec<_> = shapes.into_iter().map(|(p, _)| p).collect();
    want.sort();
    assert_eq!(picked, want);
}

#[test]
fn select_objects_a_shape_cut_by_the_rectangle_is_not_selected() {
    let (mut a, mut w, shapes) = two_shapes();
    a.set_select_objects_mode(true);
    let r = shapes[0].1;
    let before = a.session.sel.clone();
    // Over the shape's left half only, starting above it.
    drag(&mut a, &mut w, egui::pos2(r.left() - 12.0, r.top() - 12.0), egui::pos2(r.center().x, r.bottom() + 12.0));
    assert!(wordcraft_engine::cmd::objects::picked_objects(&a.session).is_empty());
    assert_eq!(a.session.sel, before, "the selection is left as it was");
}

#[test]
fn without_select_objects_a_drag_selects_text_not_shapes() {
    let (mut a, mut w, shapes) = two_shapes();
    let around = shapes[0].1.expand(12.0);
    drag(&mut a, &mut w, around.left_top(), around.right_bottom());
    assert!(wordcraft_engine::cmd::objects::picked_objects(&a.session).is_empty());
}

#[test]
fn select_objects_a_click_on_text_leaves_the_caret() {
    let (mut a, mut w, _) = two_shapes();
    a.run("caret.docEnd", json!({})).unwrap();
    a.set_select_objects_mode(true);
    w.frame(&mut a, vec![]);
    let before = a.session.sel.clone();
    let caret = a.session.layout().caret(&wordcraft_doc::Pos::body(0, 1)).unwrap();
    let page = a.canvas.page_rects[caret.page];
    let at = egui::pos2(page.min.x + caret.x * a.canvas.scale, page.min.y + (caret.top + caret.height / 2.0) * a.canvas.scale);
    w.frame(&mut a, vec![egui::Event::PointerMoved(at)]);
    w.frame(&mut a, vec![button(at, true)]);
    w.frame(&mut a, vec![button(at, false)]);
    w.frame(&mut a, vec![]);
    assert_eq!(a.session.sel, before, "the caret doesn't move");
    // Off again, the same click moves it.
    a.set_select_objects_mode(false);
    w.frame(&mut a, vec![button(at, true)]);
    w.frame(&mut a, vec![button(at, false)]);
    w.frame(&mut a, vec![]);
    assert_ne!(a.session.sel, before, "without the mode the click puts the caret there");
}

fn key_frame(ctx: &egui::Context, a: &mut WordApp, events: Vec<egui::Event>) {
    ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| crate::keys::canvas_events(a, ui.ctx())).drop_without_applying_deltas();
}

fn key(key: egui::Key) -> egui::Event {
    egui::Event::Key { key, physical_key: Some(key), pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }
}

#[test]
fn escape_leaves_select_objects() {
    let mut a = app("Text");
    a.run("ui.selectObjects", json!({})).unwrap();
    assert!(a.select_objects_mode(), "no value toggles it on");
    let ctx = egui::Context::default();
    key_frame(&ctx, &mut a, vec![key(egui::Key::Escape)]);
    assert!(!a.select_objects_mode());
}

#[test]
fn typing_leaves_select_objects_and_types() {
    let mut a = app("Text");
    a.set_select_objects_mode(true);
    let ctx = egui::Context::default();
    key_frame(&ctx, &mut a, vec![egui::Event::Text("x".into())]);
    assert!(!a.select_objects_mode());
    assert!(a.session.doc.plain_text(wordcraft_doc::StoryRef::Body).contains('x'), "the key is typed");
}

#[test]
fn select_objects_command_sets_reads_and_refuses_junk() {
    let mut a = app("Text");
    assert_eq!(a.run("ui.selectObjects", json!({"value": true})).unwrap(), json!({"selectObjects": true}));
    assert!(a.select_objects_mode());
    assert!(a.run("ui.selectObjects", json!({"value": "yes"})).is_err());
    assert!(a.select_objects_mode(), "junk changes nothing");
    assert_eq!(a.run("ui.selectObjects", json!({})).unwrap(), json!({"selectObjects": false}));
}
