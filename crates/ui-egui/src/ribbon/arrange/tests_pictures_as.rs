//! File › Options › Advanced › Cut, copy, and paste › Insert/paste pictures as, and Wrap Text ›
//! Set as Default Layout, which sets it from the selected picture, as in Word. The setting is the
//! application's (kept between runs), not the document's.
use super::wrap_menu;
use crate::{UiState, WordApp};
use egui_kittest::kittest::{By, Queryable};
use serde_json::json;
use wordcraft_doc::para::Wrap;
use wordcraft_engine::Session;

fn app() -> WordApp {
    WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default())
}

fn png_data() -> String {
    let img = image::RgbaImage::from_fn(20, 10, |x, y| {
        if x > 2 && x < 17 && y > 2 && y < 7 { image::Rgba([200, 30, 30, 255]) } else { image::Rgba([255, 255, 255, 255]) }
    });
    let mut b = Vec::new();
    image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut b), image::ImageFormat::Png).unwrap();
    wordcraft_engine::cmd::insert::base64_encode(&b)
}

fn selected_wrap(a: &WordApp) -> Option<Wrap> {
    wordcraft_engine::cmd::objects::selected(&a.session).and_then(|(_, o)| o.frame().map(|(_, _, f)| f.wrap))
}

#[test]
fn pictures_as_is_a_ui_setting_kept_between_runs() {
    let mut a = app();
    assert_eq!(a.run("ui.picturesAs", json!({})).unwrap(), json!({"picturesAs": "inline"}), "In line with text by default, as in Word");
    for v in ["square", "tight", "through", "topAndBottom", "behindText", "inFrontOfText", "inline"] {
        assert_eq!(a.run("ui.picturesAs", json!({"value": v})).unwrap(), json!({"picturesAs": v}));
    }
    a.run("ui.picturesAs", json!({"value": "behindText"})).unwrap();
    for junk in [json!({"value": "sideways"}), json!({"value": 3}), json!({"value": null})] {
        assert!(a.run("ui.picturesAs", junk).is_err());
    }
    assert_eq!(a.run("ui.picturesAs", json!({})).unwrap(), json!({"picturesAs": "behindText"}), "a rejected value keeps the setting");
    let saved = serde_json::to_string(&a.prefs()).unwrap();
    let mut b = app();
    b.apply_prefs(serde_json::from_str(&saved).unwrap());
    assert_eq!(b.run("ui.picturesAs", json!({})).unwrap(), json!({"picturesAs": "behindText"}));
    let old: UiState = serde_json::from_str(r#"{"tab":"Insert"}"#).unwrap();
    let mut c = app();
    c.apply_prefs(old);
    assert_eq!(c.run("ui.picturesAs", json!({})).unwrap(), json!({"picturesAs": "inline"}), "older settings mean In line with text");
}

#[test]
fn an_inserted_picture_takes_the_setting() {
    let mut a = app();
    a.run("insert.picture", json!({"data": png_data()})).unwrap();
    assert_eq!(selected_wrap(&a), Some(Wrap::Inline), "the default keeps pictures in line");
    for (v, wrap) in [("square", Wrap::Square), ("tight", Wrap::Tight), ("inFrontOfText", Wrap::InFrontOfText)] {
        let mut a = app();
        a.run("ui.picturesAs", json!({"value": v})).unwrap();
        a.run("insert.picture", json!({"data": png_data()})).unwrap();
        assert_eq!(selected_wrap(&a), Some(wrap), "{v}");
        // One undo takes the whole insert away, wrap and all.
        a.run("edit.undo", json!({})).unwrap();
        assert!(selected_wrap(&a).is_none(), "{v}: one undo step");
    }
}

#[test]
fn set_as_default_layout_takes_the_selected_pictures_wrap() {
    let mut a = app();
    a.run("insert.picture", json!({"data": png_data()})).unwrap();
    a.run("arrange.wrap", json!({"wrap": "tight"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(320.0, 520.0)).build_ui_state(|ui, app: &mut WordApp| wrap_menu(ui, app), a);
    h.run();
    h.get(By::new().label_contains("Wrap")).click();
    h.run();
    for label in ["Move with Text", "Fix Position on Page", "Set as Default Layout"] {
        assert!(h.query(By::new().label_contains(label)).is_some(), "the Wrap Text menu has {label}");
    }
    h.get(By::new().label_contains("Set as Default Layout")).click();
    h.run();
    assert_eq!(h.state_mut().run("ui.picturesAs", json!({})).unwrap(), json!({"picturesAs": "tight"}));
    // The next picture comes in Tight.
    h.state_mut().run("insert.picture", json!({"data": png_data()})).unwrap();
    assert_eq!(selected_wrap(h.state()), Some(Wrap::Tight));
}
