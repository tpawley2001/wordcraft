//! File › Options › Advanced › Display: Show horizontal scroll bar, Show vertical scroll bar and
//! Show vertical ruler in Print Layout view (all on, as in Word). Per-user, screen-only settings.

use egui::{Rect, pos2};
use serde_json::{Value, json};

use crate::{UiState, WordApp};

fn app() -> WordApp {
    WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("Body")), crate::Services::default())
}

fn run(a: &mut WordApp, id: &str, v: Value) -> Value {
    a.run(id, v).unwrap_or_else(|e| panic!("{id}: {e}"))
}

const OPTIONS: [(&str, &str); 3] =
    [("ui.horizontalScrollBar", "horizontalScrollBar"), ("ui.verticalScrollBar", "verticalScrollBar"), ("ui.verticalRuler", "verticalRuler")];

#[test]
fn all_three_are_on_by_default() {
    let mut a = app();
    for (id, key) in OPTIONS {
        assert_eq!(run(&mut a, id, json!({})), json!({ (key): true }), "{id}");
    }
}

#[test]
fn each_option_sets_and_refuses_junk() {
    for (id, key) in OPTIONS {
        let mut a = app();
        assert_eq!(run(&mut a, id, json!({"value": false})), json!({ (key): false }), "{id}");
        for junk in [json!({"value": "no"}), json!({"value": 0}), json!({"value": null})] {
            assert!(a.run(id, junk.clone()).is_err(), "{id} {junk}");
        }
        assert_eq!(run(&mut a, id, json!({}))[key], false, "{id}: a rejected value keeps the setting");
    }
}

#[test]
fn the_options_survive_a_restart_and_old_settings_have_them_on() {
    let mut a = app();
    for (id, _) in OPTIONS {
        run(&mut a, id, json!({"value": false}));
    }
    let saved = serde_json::to_string(&a.prefs()).unwrap();
    let mut b = app();
    b.apply_prefs(serde_json::from_str(&saved).unwrap());
    for (id, key) in OPTIONS {
        assert_eq!(run(&mut b, id, json!({})), json!({ (key): false }), "{id}");
    }
    let old: UiState = serde_json::from_str(r#"{"tab":"Insert"}"#).unwrap();
    let mut c = app();
    c.ui = old;
    for (id, key) in OPTIONS {
        assert_eq!(run(&mut c, id, json!({})), json!({ (key): true }), "{id}");
    }
}

#[test]
fn the_options_are_not_edits() {
    let mut a = app();
    a.session.dirty = false;
    let undo = a.session.can_undo();
    for (id, _) in OPTIONS {
        run(&mut a, id, json!({"value": false}));
    }
    assert!(!a.session.dirty);
    assert_eq!(a.session.can_undo(), undo);
}

/// The scroll bars the document window shows: (horizontal, vertical). Read Mode shows neither,
/// whatever the options say.
#[test]
fn scroll_bars_follow_the_options() {
    let mut a = app();
    assert_eq!(crate::canvas::scroll_bars_shown(&a), (true, true));
    run(&mut a, "ui.horizontalScrollBar", json!({"value": false}));
    assert_eq!(crate::canvas::scroll_bars_shown(&a), (false, true));
    run(&mut a, "ui.verticalScrollBar", json!({"value": false}));
    assert_eq!(crate::canvas::scroll_bars_shown(&a), (false, false));
    run(&mut a, "ui.horizontalScrollBar", json!({"value": true}));
    assert_eq!(crate::canvas::scroll_bars_shown(&a), (true, false));
    run(&mut a, "ui.verticalScrollBar", json!({"value": true}));
    a.session.view.read_mode = true;
    assert_eq!(crate::canvas::scroll_bars_shown(&a), (false, false), "Read Mode");
}

/// Where the rulers go in the document window, and what is left for the pages. With the vertical
/// ruler off the pages take its strip; the horizontal ruler still runs across the top.
#[test]
fn the_vertical_ruler_strip_goes_with_the_option() {
    let full = Rect::from_min_max(pos2(0.0, 0.0), pos2(800.0, 600.0));
    let r = crate::canvas::RULER;
    let (h, v, area) = crate::canvas::ruler_split(full, true, true);
    assert_eq!(h, Some(Rect::from_min_max(pos2(r, 0.0), pos2(800.0, r))));
    assert_eq!(v, Some(Rect::from_min_max(pos2(0.0, r), pos2(r, 600.0))));
    assert_eq!(area, Rect::from_min_max(pos2(r, r), pos2(800.0, 600.0)));

    let (h, v, area) = crate::canvas::ruler_split(full, true, false);
    assert_eq!(h, Some(Rect::from_min_max(pos2(0.0, 0.0), pos2(800.0, r))), "the horizontal ruler starts at the left edge");
    assert_eq!(v, None);
    assert_eq!(area, Rect::from_min_max(pos2(0.0, r), pos2(800.0, 600.0)));

    // No rulers at all (View › Ruler off, or not Print Layout).
    assert_eq!(crate::canvas::ruler_split(full, false, true), (None, None, full));
    assert_eq!(crate::canvas::ruler_split(full, false, false), (None, None, full));
}
