//! #8160: a zoom change without the pointer (a Page Width window resized, the zoom slider, the
//! Zoom dialog) keeps the text at the top of the window there. The wheel zoom, which keeps the
//! place under the pointer, is pinned by `ctrl_wheel_zoom_keeps_the_place_under_the_pointer`.

use serde_json::json;

use crate::WordApp;

/// The page shown on the 25th sheet of a 40-page document.
const PAGE: usize = 24;

struct Driver {
    ctx: egui::Context,
    t: f64,
}

impl Driver {
    fn frames(&mut self, a: &mut WordApp, size: egui::Vec2, n: usize) {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
        for _ in 0..n {
            self.t += 1.0 / 60.0;
            let input = egui::RawInput { time: Some(self.t), screen_rect: Some(screen), ..Default::default() };
            self.ctx
                .run_ui(input, |ui| {
                    a.logic(ui.ctx());
                    a.ui(ui);
                })
                .drop_without_applying_deltas();
        }
    }
}

fn long_document() -> WordApp {
    let mut a = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), Default::default());
    a.ui.animations = crate::theme::Animations::Off;
    for n in 0..40 {
        a.run("text.insert", json!({"text": format!("Page {n}: {}", "lorem ipsum dolor sit amet ".repeat(30))})).unwrap();
        if n < 39 {
            a.run("layout.break", json!({"kind": "page"})).unwrap();
        }
    }
    a.run("view.commentsPane", json!({"value": false})).unwrap();
    a.run("caret.docStart", json!({})).unwrap();
    a
}

/// The point of `PAGE` at the window's top edge, in screen pixels from the page's top left.
fn top_of_page(a: &WordApp) -> egui::Vec2 {
    let vp = a.canvas.viewport.expect("the canvas is shown");
    let page = a.canvas.page_rects.get(PAGE).expect("the page is laid out");
    vp.min - page.min
}

/// Scrolls `PAGE`'s top 40 px above the window's top edge.
fn scroll_to_page(d: &mut Driver, a: &mut WordApp, size: egui::Vec2) {
    let vp = a.canvas.viewport.expect("the canvas is shown");
    let page = a.canvas.page_rects[PAGE];
    a.canvas.scroll_request = Some(egui::vec2(a.canvas.scroll_offset.x, a.canvas.scroll_offset.y + page.min.y - vp.min.y + 40.0));
    d.frames(a, size, 4);
    let at = top_of_page(a);
    assert!((at.y - 40.0).abs() < 1.0, "scrolled into page {}: {at:?}", PAGE + 1);
}

fn keeps_the_top(a: &WordApp, before: egui::Vec2, scale_before: f32, what: &str) {
    let vp = a.canvas.viewport.expect("the canvas is shown");
    let page = a.canvas.page_rects[PAGE];
    assert!(page.min.y <= vp.min.y && page.max.y > vp.min.y, "{what}: page {} is still at the top: {page:?} in {vp:?}", PAGE + 1);
    // The same place on the page, in document points, within 2 screen pixels.
    let now = top_of_page(a).y / a.canvas.scale;
    let was = before.y / scale_before;
    assert!(((now - was) * a.canvas.scale).abs() < 2.0, "{what}: {now} pt down the page, was {was}");
}

#[test]
fn resizing_a_page_width_window_keeps_the_text_at_the_top() {
    let mut d = Driver { ctx: egui::Context::default(), t: 0.0 };
    let mut a = long_document();
    let mut size = egui::vec2(1280.0, 800.0);
    a.run("view.pageWidth", json!({})).unwrap();
    d.frames(&mut a, size, 4);
    scroll_to_page(&mut d, &mut a, size);
    for width in [1700.0, 1000.0] {
        let (before, scale) = (top_of_page(&a), a.canvas.scale);
        size.x = width;
        d.frames(&mut a, size, 4);
        assert!((a.canvas.scale - scale).abs() > 0.05, "{width} wide: Page Width zooms with the window");
        keeps_the_top(&a, before, scale, &format!("{width} wide"));
    }
}

#[test]
fn the_zoom_command_keeps_the_text_at_the_top() {
    let mut d = Driver { ctx: egui::Context::default(), t: 0.0 };
    let mut a = long_document();
    let size = egui::vec2(1280.0, 800.0);
    a.run("view.zoom", json!({"value": 100})).unwrap();
    d.frames(&mut a, size, 4);
    scroll_to_page(&mut d, &mut a, size);
    for pct in [150.0, 60.0] {
        let (before, scale) = (top_of_page(&a), a.canvas.scale);
        a.run("view.zoom", json!({"value": pct})).unwrap();
        d.frames(&mut a, size, 4);
        assert!((a.canvas.scale - scale).abs() > 0.05, "{pct}%: the zoom changed");
        keeps_the_top(&a, before, scale, &format!("{pct}%"));
    }
}
