//! Docked task panes keep their width between runs (#2571), as Word's task panes do; a damaged
//! or hand-edited `ui.json` width is clamped or dropped.

use super::Pane;
use super::state::{MAX_PANE_WIDTH, MIN_PANE_WIDTH, pane_state, styles_state};

fn app() -> crate::WordApp {
    crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("")), crate::Services::default())
}

/// The docked widths (the Navigation pane's among them) are saved with the other preferences and
/// come back on the next run.
#[test]
fn pane_widths_are_kept_between_runs() {
    let mut a = app();
    a.ui.pane_places.entry(Pane::Navigation.key().into()).or_default().width = Some(320.0);
    a.ui.styles_pane_width = Some(280.0);
    let saved = serde_json::to_vec(&a.prefs()).expect("the preferences serialize");

    let mut next = app();
    next.apply_prefs(crate::UiState::from_json(&saved).expect("the saved preferences"));
    assert_eq!(pane_state(&next, Pane::Navigation).size, Some(320.0), "the Navigation pane's width");
    assert_eq!(styles_state(&next).size, Some(280.0), "the Styles pane's width");
}

/// A damaged or hand-edited width is clamped (or dropped), so a pane never takes the window.
#[test]
fn hostile_pane_widths_are_clamped() {
    assert_eq!((MIN_PANE_WIDTH, MAX_PANE_WIDTH), (96.0, 1200.0));
    let ui = crate::UiState::from_json(br#"{"panePlaces":{"navigation":{"width":1e9},"comments":{"width":-20}},"stylesPaneWidth":50000}"#)
        .expect("the preferences");
    assert_eq!(ui.pane_places["navigation"].width, Some(MAX_PANE_WIDTH));
    assert_eq!(ui.pane_places["comments"].width, Some(MIN_PANE_WIDTH));
    assert_eq!(ui.styles_pane_width, Some(MAX_PANE_WIDTH), "a huge but readable width");
    let overflow = crate::UiState::from_json(br#"{"stylesPaneWidth":1e40}"#).expect("the preferences");
    assert_eq!(overflow.styles_pane_width, None, "a width that overflows f32 is dropped");
    let junk = crate::UiState::from_json(br#"{"panePlaces":{"navigation":{"width":"wide","dock":"left"}},"stylesPaneWidth":"x"}"#)
        .expect("an unreadable width does not drop the whole file");
    assert_eq!(junk.pane_places["navigation"].width, None);
    assert_eq!(junk.styles_pane_width, None);
}

/// A ui.json written before widths were kept still loads, with the panes' default widths.
#[test]
fn old_preferences_without_widths_use_the_defaults() {
    let ui = crate::UiState::from_json(br#"{"panePlaces":{"navigation":{"dock":"left"}}}"#).expect("the preferences");
    let mut a = app();
    a.apply_prefs(ui);
    assert_eq!(pane_state(&a, Pane::Navigation).size, Pane::Navigation.default_state().size);
    assert_eq!(styles_state(&a).size, Pane::Styles.default_state().size);
}
