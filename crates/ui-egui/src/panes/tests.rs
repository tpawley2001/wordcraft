use super::{Content, Pane};
use craft_ui::panes::PaneContent;
use egui::vec2;

/// Editing before a Navigation hit must not leave the old byte range highlighted (#4891).
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn navigation_results_follow_edits_without_moving_the_caret() {
    use serde_json::json;
    use wordcraft_doc::{Document, Pos, StoryRef};

    let mut app = crate::WordApp::new(wordcraft_engine::Session::new(Document::from_text("identity and identity")), crate::Services::default());
    app.run("view.navigationPane", json!({"value": true})).unwrap();
    app.run("edit.find", json!({"text": "identity"})).unwrap();
    app.ui.nav_tab = "results".into();
    let mut h = pane_harness(app);
    h.state_mut().run("caret.set", json!({"pos": Pos::body(0, 0)})).unwrap();
    h.state_mut().run("text.insert", json!({"text": "Earlier words "})).unwrap();
    let selection = h.state().session.sel.clone();
    let undo = h.state().session.undo_depth();
    let revision = h.state().session.rev();
    h.run_steps(3);
    let s = &h.state().session;
    assert_eq!(s.find.results.len(), 2);
    for (a, b) in &s.find.results {
        assert_eq!(a.story, StoryRef::Body);
        assert_eq!(s.doc.para_at(a).unwrap().text.get(a.off..b.off), Some("identity"));
    }
    assert_eq!(s.sel, selection, "refresh must not select the first hit again");
    assert_eq!(s.undo_depth(), undo, "refresh is not an edit");
    assert_eq!(s.rev(), revision, "refresh does not invalidate layout");
    h.state_mut().run("edit.undo", json!({})).unwrap();
    h.run_steps(2);
    assert_eq!(h.state().session.find.results.iter().map(|(a, _)| a.off).collect::<Vec<_>>(), [0, 13]);
    h.state_mut().run("edit.redo", json!({})).unwrap();
    h.run_steps(2);
    assert_eq!(h.state().session.find.results.iter().map(|(a, _)| a.off).collect::<Vec<_>>(), [14, 27]);
    let qid = h.state().window_id("nav_query");
    h.ctx.data_mut(|d| d.insert_temp(qid, "identity".to_string()));
    h.state_mut().nav_search_focus = true;
    h.run_steps(2);
    press(&mut h, egui::Key::Backspace, egui::Modifiers::NONE);
    assert!(h.state().session.find.results.is_empty());
    h.state_mut().run("text.insert", json!({"text": "identity"})).unwrap();
    h.run_steps(2);
    assert!(h.state().session.find.results.is_empty(), "cleared Navigation results stay cleared after edits");
}

/// Replace keeps selection-limited and explicitly cleared Navigation results (#4891).
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn navigation_keeps_its_scope_and_cleared_state_after_replacement() {
    use serde_json::json;
    use wordcraft_doc::{Document, Pos};

    for clear in [false, true] {
        let mut app = crate::WordApp::new(wordcraft_engine::Session::new(Document::from_text("cat cat cat")), crate::Services::default());
        app.run("view.navigationPane", json!({"value": true})).unwrap();
        app.run("select.range", json!({"anchor": Pos::body(0, 4), "focus": Pos::body(0, 7)})).unwrap();
        app.run("edit.advancedFind", json!({"text": "cat", "in": "selection"})).unwrap();
        app.ui.nav_tab = "results".into();
        let mut h = pane_harness(app);
        h.run_steps(3);
        assert_eq!(h.state().session.find.results.len(), 1);
        if clear {
            let qid = h.state().window_id("nav_query");
            h.ctx.data_mut(|d| d.insert_temp(qid, "cat".to_string()));
            h.state_mut().nav_search_focus = true;
            h.run_steps(2);
            press(&mut h, egui::Key::Backspace, egui::Modifiers::NONE);
            assert!(h.state().session.find.results.is_empty());
            assert!(h.state().session.find.results_revision.is_none());
        }
        let result = h.state_mut().run("edit.replace", json!({"with": "dog"})).unwrap();
        assert_eq!(result["remaining"], 2);
        let selection = h.state().session.sel.clone();
        let revision = h.state().session.rev();
        let undo = h.state().session.undo_depth();
        h.run_steps(3);
        assert!(h.state().session.find.results.is_empty(), "Navigation must not show either out-of-scope match");
        assert_eq!(h.state().session.sel, selection);
        assert_eq!(h.state().session.rev(), revision);
        assert_eq!(h.state().session.undo_depth(), undo);
        h.state_mut().run("edit.undo", json!({})).unwrap();
        h.run_steps(2);
        assert_eq!(h.state().session.find.results.len(), if clear { 0 } else { 1 });
        h.state_mut().run("edit.redo", json!({})).unwrap();
        h.run_steps(2);
        assert!(h.state().session.find.results.is_empty());
    }
}

/// #1902: Clipboard Delete returns focus to the document like paste does.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn clipboard_delete_returns_focus_to_the_document() {
    use egui_kittest::kittest::Queryable;

    let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("Hello")), crate::Services::default());
    app.run("select.all", serde_json::json!({})).unwrap();
    app.run("edit.copy", serde_json::json!({})).unwrap();
    assert_eq!(app.session.clip_history.items().len(), 1);
    app.run("edit.clipboardPane", serde_json::json!({"value": true})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut crate::WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    );
    h.run_steps(4);
    // Focus the button for real: a bare accesskit click leaves egui focus empty, and an
    // unrelated chrome-click helper would hand focus to the canvas on its own.
    h.get_by_label("Delete").focus();
    h.run_steps(2);
    h.state_mut().canvas.want_focus = false;
    h.get_by_label("Delete").click();
    h.run_steps(4);
    assert!(h.state().canvas.focused, "Delete returns focus to the document");
    assert!(h.state().session.clip_history.items().is_empty(), "the item was deleted");
}

/// F6 past the last pane goes to the status bar and the ribbon, then gives the document the
/// keyboard, and typing reaches it (#1756, P0515).
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn f6_past_the_last_pane_types_into_the_document() {
    let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("")), crate::Services::default());
    app.run("view.navigationPane", serde_json::json!({"value": true})).unwrap();
    app.run("edit.clipboardPane", serde_json::json!({"value": true})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut crate::WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    );
    h.run_steps(4);
    assert!(h.state().canvas.focused);
    let f6 = egui::Event::Key { key: egui::Key::F6, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
    for pane in ["Navigation", "Clipboard"] {
        h.input_mut().events.push(f6.clone());
        h.run_steps(2);
        assert!(!h.state().canvas.focused, "F6 moved the keyboard to the {pane} pane");
    }
    for stop in ["status bar", "ribbon"] {
        h.input_mut().events.push(f6.clone());
        h.run_steps(2);
        assert!(!h.state().canvas.focused, "F6 past the last pane visits the {stop}");
    }
    h.input_mut().events.push(f6);
    h.run_steps(2);
    assert!(h.state().canvas.focused, "F6 after the ribbon returns to the document");
    h.input_mut().events.push(egui::Event::Text("typed".into()));
    h.run_steps(2);
    assert_eq!(h.state().session.doc.plain_text(wordcraft_doc::StoryRef::Body).trim(), "typed");
}

/// The Pages tab shows each page as a picture, the caret's page outlined; a click on one goes
/// to that page. Thumbnails are drawn a couple a frame, and only for pages in the pane's view.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn pages_tab_shows_page_thumbnails_that_go_to_their_page() {
    use egui_kittest::kittest::Queryable;
    let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("One")), crate::Services::default());
    for text in ["Two", "Three"] {
        app.run("insert.pageBreak", serde_json::json!({})).unwrap();
        app.run("text.insert", serde_json::json!({"text": text})).unwrap();
    }
    app.run("view.navigationPane", serde_json::json!({"value": true})).unwrap();
    app.ui.nav_tab = "pages".into();
    let mut h = pane_harness(app);
    h.run_steps(4);
    assert_eq!(h.state_mut().session.layout().pages.len(), 3);
    let drawn = h.state().canvas.thumbnail_pages();
    assert!(drawn.starts_with(&[0, 1]), "the pages in the pane's view have their pictures: {drawn:?}");
    assert_eq!(h.state().session.page_hint, 2, "the caret is on the last page");
    assert!(h.query_by_label("Page 3").is_some());

    h.get_by_label("Page 1").click();
    h.run_steps(4);
    assert_eq!(h.state().session.page_hint, 0, "a click goes to its page");

    // An edit leaves the pictures in place until they are drawn again.
    h.state_mut().run("text.insert", serde_json::json!({"text": "Edited "})).unwrap();
    h.run_steps(4);
    assert_eq!(h.state().canvas.thumbnail_pages(), drawn);
}

/// The Pages tab keeps thumbnails only for pages near its view, however many pages were drawn
/// before, and drops them all once the tab or the pane closes.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn page_thumbnails_are_kept_near_the_view_and_dropped_when_the_tab_closes() {
    let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("1")), crate::Services::default());
    for n in 2..=40 {
        app.run("insert.pageBreak", serde_json::json!({})).unwrap();
        app.run("text.insert", serde_json::json!({"text": n.to_string()})).unwrap();
    }
    app.run("view.navigationPane", serde_json::json!({"value": true})).unwrap();
    app.ui.nav_tab = "pages".into();
    let mut h = pane_harness(app);
    let layout = h.state_mut().session.layout();
    assert_eq!(layout.pages.len(), 40);
    // Pictures of every page, as scrolling through the whole document would leave them.
    let ctx = h.ctx.clone();
    let mut budget = usize::MAX;
    for i in 0..layout.pages.len() {
        crate::canvas::page_thumbnail(h.state_mut(), &ctx, &layout, i, 60.0, &mut budget);
    }
    assert_eq!(h.state().canvas.thumbnail_pages().len(), 40);
    h.run_steps(2);
    let kept = h.state().canvas.thumbnail_pages();
    assert!(kept.contains(&0) && kept.len() < 40, "only pages near the view keep theirs: {kept:?}");
    assert!(kept.iter().all(|&i| i <= 10 + super::nav::THUMBNAILS_KEPT), "{kept:?}");

    h.state_mut().ui.nav_tab = "headings".into();
    h.run_steps(2);
    assert!(h.state().canvas.thumbnail_pages().is_empty(), "the Headings tab drops them");

    h.state_mut().ui.nav_tab = "pages".into();
    h.run_steps(4);
    assert!(!h.state().canvas.thumbnail_pages().is_empty());
    h.state_mut().run("view.navigationPane", serde_json::json!({"value": false})).unwrap();
    h.run_steps(2);
    assert!(h.state().canvas.thumbnail_pages().is_empty(), "closing the pane drops them");
}

fn pane_harness(app: crate::WordApp) -> egui_kittest::Harness<'static, crate::WordApp> {
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut crate::WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    );
    h.run_steps(4);
    h
}

fn press(h: &mut egui_kittest::Harness<'static, crate::WordApp>, key: egui::Key, modifiers: egui::Modifiers) {
    h.input_mut().events.push(egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers });
    h.run_steps(2);
}

/// F6 and Shift+F6 with a dialog open leave the keyboard in the dialog: no pane title bar and
/// no document behind it takes it.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn f6_in_an_open_dialog_keeps_focus_there() {
    for panes in [true, false] {
        let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("")), crate::Services::default());
        app.run("view.navigationPane", serde_json::json!({"value": panes})).unwrap();
        app.run("ui.dialog", serde_json::json!({"name": "replace"})).unwrap();
        let mut h = pane_harness(app);
        let focused = h.ctx.memory(|m| m.focused());
        for shift in [false, true] {
            press(&mut h, egui::Key::F6, if shift { egui::Modifiers::SHIFT } else { egui::Modifiers::NONE });
            assert_eq!(h.ctx.memory(|m| m.focused()), focused, "panes open: {panes}, shift: {shift}");
            assert!(!h.state().canvas.focused && h.state().dialog.is_some(), "panes open: {panes}, shift: {shift}");
        }
    }
}

/// Ctrl and F-key shortcuts run while F6 has put the keyboard on a pane's title bar; a pane's
/// text field keeps Ctrl+H for itself.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn shortcuts_run_while_a_pane_title_bar_has_focus() {
    let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("")), crate::Services::default());
    app.run("view.navigationPane", serde_json::json!({"value": true})).unwrap();
    let mut h = pane_harness(app);
    press(&mut h, egui::Key::F6, egui::Modifiers::NONE);
    assert!(!h.state().canvas.focused && h.ctx.memory(|m| m.focused()).is_some(), "the title bar has the keyboard");
    press(&mut h, egui::Key::H, egui::Modifiers::COMMAND);
    assert_eq!(h.state().dialog.as_ref().map(|d| d.name()), Some("replace"), "Ctrl+H opened Replace");
    press(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    assert!(h.state().dialog.is_none());

    h.state_mut().nav_search_focus = true;
    h.run_steps(2);
    assert!(h.ctx.text_edit_focused());
    // Ctrl itself: on macOS ⌘H isn't the field's, and runs from it as other ⌘ shortcuts do.
    press(&mut h, egui::Key::H, egui::Modifiers { ctrl: true, command: !cfg!(target_os = "macos"), ..Default::default() });
    assert!(h.state().dialog.is_none(), "the search field keeps Ctrl+H");
}

/// Word's search box doesn't swallow the window's shortcuts: with the Navigation pane's search
/// focused, Mod+D opens the Font dialog, while Mod+A, the arrows and Mod+Z stay with the field.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn shortcuts_run_from_the_navigation_search_box() {
    let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("kept")), crate::Services::default());
    app.run("view.navigationPane", serde_json::json!({"value": true})).unwrap();
    let mut h = pane_harness(app);
    h.state_mut().nav_search_focus = true;
    h.run_steps(2);
    assert!(h.ctx.text_edit_focused() && !h.state().canvas.focused, "the search box has the keyboard");
    let sel = h.state().session.sel.clone();
    for (key, m) in
        [(egui::Key::A, egui::Modifiers::COMMAND), (egui::Key::ArrowLeft, egui::Modifiers::COMMAND), (egui::Key::Z, egui::Modifiers::COMMAND)]
    {
        press(&mut h, key, m);
        assert!(h.state().dialog.is_none() && h.ctx.text_edit_focused(), "{key:?} stays with the field");
        assert_eq!(h.state().session.sel, sel, "{key:?} left the document's selection alone");
    }
    assert_eq!(h.state().session.doc.plain_text(wordcraft_doc::StoryRef::Body).trim(), "kept", "Mod+Z left the document alone");
    press(&mut h, egui::Key::D, egui::Modifiers::COMMAND);
    assert_eq!(h.state().dialog.as_ref().map(|d| d.name()), Some("font"), "Mod+D opened Font from the search box");
}

/// Alt stays with the search box: Mod+Alt+N (Draft) and Mod+Alt+- (Em Dash) from the Navigation
/// pane's search leave the view and the document alone, as AltGr and Option type characters.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn mod_alt_keys_stay_with_the_navigation_search_box() {
    let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("kept")), crate::Services::default());
    app.run("view.navigationPane", serde_json::json!({"value": true})).unwrap();
    let mut h = pane_harness(app);
    h.state_mut().nav_search_focus = true;
    h.run_steps(2);
    assert!(h.ctx.text_edit_focused() && !h.state().canvas.focused, "the search box has the keyboard");
    let mode = h.state().session.view.mode;
    let mod_alt = egui::Modifiers { alt: true, ..egui::Modifiers::COMMAND };
    for key in [egui::Key::N, egui::Key::Minus] {
        press(&mut h, key, mod_alt);
        assert!(h.state().dialog.is_none() && h.ctx.text_edit_focused(), "Mod+Alt+{key:?} stays with the field");
    }
    assert_eq!(h.state().session.view.mode, mode, "Mod+Alt+N left the view alone");
    assert_eq!(h.state().session.doc.plain_text(wordcraft_doc::StoryRef::Body).trim(), "kept", "Mod+Alt+- left the document alone");
}

/// Copy and Paste Formatting run from the Navigation pane's search box: the box keeps Mod+C and
/// Mod+V (Copy and Paste), not Mod+Shift+C and Mod+Shift+V.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn copy_and_paste_formatting_run_from_the_navigation_search_box() {
    let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("kept")), crate::Services::default());
    app.run("view.navigationPane", serde_json::json!({"value": true})).unwrap();
    let mut h = pane_harness(app);
    h.state_mut().nav_search_focus = true;
    h.run_steps(2);
    assert!(h.ctx.text_edit_focused() && !h.state().canvas.focused, "the search box has the keyboard");
    let mod_shift = egui::Modifiers { shift: true, ..egui::Modifiers::COMMAND };
    press(&mut h, egui::Key::C, egui::Modifiers::COMMAND);
    assert!(h.state().session.copied_format.is_none(), "Mod+C stays with the field");
    press(&mut h, egui::Key::C, mod_shift);
    assert!(h.state().session.copied_format.is_some(), "Mod+Shift+C copied the formatting");
    // Copied formatting stays for further pastes (#5616); the paste's effect on the text is
    // checked in tests_search_shortcuts.rs.
    press(&mut h, egui::Key::V, egui::Modifiers::COMMAND);
    press(&mut h, egui::Key::V, mod_shift);
    assert!(h.ctx.text_edit_focused(), "the search box keeps the keyboard");
}

/// A dialog button with the keyboard keeps Ctrl+Z away from the document behind the dialog.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn shortcuts_stay_out_of_the_document_while_a_dialog_button_has_focus() {
    use egui_kittest::kittest::Queryable;

    let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("")), crate::Services::default());
    app.run("text.insert", serde_json::json!({"text": "kept"})).unwrap();
    app.run("ui.dialog", serde_json::json!({"name": "wordCount"})).unwrap();
    let mut h = pane_harness(app);
    // Two buttons are labelled Close (the dialog's title bar and its own row); either will do.
    if let Some(close) = h.query_all_by_label("Close").next() {
        close.focus();
    }
    h.run_steps(2);
    assert!(!h.state().canvas.focused, "the document gave up the keyboard");
    assert!(!h.ctx.text_edit_focused() && h.ctx.memory(|m| m.focused()).is_some(), "Close has the keyboard");
    press(&mut h, egui::Key::Z, egui::Modifiers::COMMAND);
    assert_eq!(h.state().session.doc.plain_text(wordcraft_doc::StoryRef::Body).trim(), "kept", "Ctrl+Z left the document alone");
    assert_eq!(h.state().dialog.as_ref().map(|d| d.name()), Some("wordCount"));
}

/// Escape during a pane's title-bar drag cancels the drag and leaves full screen on.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn escape_during_a_pane_drag_keeps_full_screen() {
    use egui_kittest::kittest::Queryable;

    let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("")), crate::Services::default());
    app.run("view.navigationPane", serde_json::json!({"value": true})).unwrap();
    app.run("view.fullScreen", serde_json::json!({"value": true})).unwrap();
    let mut h = pane_harness(app);
    let title = h.get_by_label_contains("Move Pane: ").rect().center();
    let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    h.input_mut().events.extend([egui::Event::PointerMoved(title), button(title, true)]);
    h.run_steps(2);
    let away = title + egui::vec2(300.0, 200.0);
    h.input_mut().events.push(egui::Event::PointerMoved(away));
    h.run_steps(2);
    assert!(h.ctx.dragged_id().is_some(), "the title bar is dragged");
    press(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    assert!(h.state().session.view.full_screen);
    h.input_mut().events.push(button(away, false));
    h.run_steps(2);
    assert!(h.state().session.view.full_screen);
    let docked = craft_ui::panes::Place::Docked(craft_ui::panes::Edge::Start);
    assert_eq!(super::pane_state(h.state(), Pane::Navigation).place, docked, "the drag was cancelled");
}

/// With Navigation docked left, Comments dropped over Navigation's outer third docks left of
/// it, where the preview showed, and the order survives a restart; over Navigation's inner
/// third it goes back inside.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn comments_dropped_over_navigations_outer_third_docks_left_of_it() {
    use egui_kittest::kittest::Queryable;

    let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("")), crate::Services::default());
    app.run("view.navigationPane", serde_json::json!({"value": true})).unwrap();
    app.run("view.commentsPane", serde_json::json!({"value": true})).unwrap();
    let mut h = pane_harness(app);
    // A docked pane's title bar starts at its panel's left edge.
    let panel = |h: &egui_kittest::Harness<'static, crate::WordApp>, pane: Pane| h.get_by_label(&format!("Move Pane: {}", pane.title())).rect();
    let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    let drag = |h: &mut egui_kittest::Harness<'static, crate::WordApp>, to: egui::Pos2| {
        let from = h.get_by_label("Move Pane: Comments").rect().center();
        h.input_mut().events.extend([egui::Event::PointerMoved(from), button(from, true)]);
        h.run_steps(1);
        h.input_mut().events.push(egui::Event::PointerMoved(from + egui::vec2(-8.0, 6.0)));
        h.run_steps(1);
        h.input_mut().events.push(egui::Event::PointerMoved(to));
        h.run_steps(1);
        h.input_mut().events.push(button(to, false));
        h.run_steps(3);
    };
    let nav = panel(&h, Pane::Navigation);
    drag(&mut h, egui::pos2(nav.left() + 60.0, nav.center().y));
    let (comments, nav_after) = (panel(&h, Pane::Comments), panel(&h, Pane::Navigation));
    assert_eq!(comments.left(), nav.left(), "Comments is outermost");
    assert!(nav_after.left() > comments.right(), "Navigation sits inside it");
    assert_eq!(super::open(h.state()), vec![Pane::Comments, Pane::Navigation]);

    let saved = serde_json::to_vec(&h.state().prefs()).unwrap();
    let mut next = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    next.apply_prefs(serde_json::from_slice(&saved).unwrap());
    next.session.view.comments_pane = true;
    assert_eq!(super::open(&next), vec![Pane::Comments, Pane::Navigation], "the order is kept");

    let nav = panel(&h, Pane::Navigation);
    let width = Pane::Navigation.default_state().size.unwrap();
    drag(&mut h, egui::pos2(nav.left() + width * 0.85, nav.center().y));
    assert_eq!(super::open(h.state()), vec![Pane::Navigation, Pane::Comments]);
    assert!(panel(&h, Pane::Comments).left() > panel(&h, Pane::Navigation).right(), "back inside Navigation");

    let mut junk = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    junk.apply_prefs(serde_json::from_str(r#"{"paneOrder": ["comments", 3, "nope", "comments", "navigation"], "navPane": true}"#).unwrap());
    assert_eq!(junk.ui.pane_order, vec!["comments", "navigation"], "unknown and repeated keys are dropped");
    for bad in [serde_json::json!({"pane": "comments", "before": "comments"}), serde_json::json!({"pane": "comments", "before": 7})] {
        assert!(junk.run("ui.paneDock", bad.clone()).is_err(), "{bad}");
    }
    junk.run("ui.paneDock", serde_json::json!({"pane": "navigation", "before": null})).unwrap();
    assert_eq!(junk.ui.pane_order.last().map(String::as_str), Some("navigation"));
}

/// An F6 the user bound runs its command; plain F6 still moves to the panes when only
/// Shift+F6 is bound.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn a_user_bound_f6_runs_its_command() {
    for key in ["F6", "Shift+F6"] {
        let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("")), crate::Services::default());
        app.run("view.navigationPane", serde_json::json!({"value": true})).unwrap();
        app.session.keymap = wordcraft_engine::keymap::KeyMap::from_value(&serde_json::json!({"assigned": {key: "view.focus"}}));
        let mut h = pane_harness(app);
        assert!(h.state().canvas.focused);
        let m = if key == "F6" { egui::Modifiers::NONE } else { egui::Modifiers::SHIFT };
        press(&mut h, egui::Key::F6, m);
        assert!(h.state().session.view.focus_mode, "{key} ran its command");
        press(&mut h, egui::Key::F6, m);
        assert!(!h.state().session.view.focus_mode, "{key} ran its command again");
        if key == "Shift+F6" {
            h.state_mut().canvas.want_focus = true;
            h.run_steps(2);
            press(&mut h, egui::Key::F6, egui::Modifiers::NONE);
            assert!(!h.state().canvas.focused, "plain F6 moved the keyboard to the pane");
        }
    }
}

/// #3910 review: an F6 bound to a style applies the style instead of cycling the panes; plain F6
/// still cycles when only Shift+F6 is bound to one.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn a_style_bound_f6_applies_the_style() {
    for key in ["F6", "Shift+F6"] {
        let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("Chapter")), crate::Services::default());
        app.run("view.navigationPane", serde_json::json!({"value": true})).unwrap();
        app.run("tools.customizeKeyboard", serde_json::json!({"assign": {"style": "Heading 2", "key": key}})).unwrap();
        let mut h = pane_harness(app);
        assert!(h.state().canvas.focused);
        let m = if key == "F6" { egui::Modifiers::NONE } else { egui::Modifiers::SHIFT };
        press(&mut h, egui::Key::F6, m);
        let style = h.state().session.doc.para_at(&wordcraft_doc::Pos::body(0, 0)).and_then(|p| p.props.style.clone());
        assert_eq!(style.as_deref(), Some("Heading2"), "{key} applied the style");
        assert!(h.state().canvas.focused, "{key} left the keyboard in the document");
        if key == "Shift+F6" {
            press(&mut h, egui::Key::F6, egui::Modifiers::NONE);
            assert!(!h.state().canvas.focused, "plain F6 moved the keyboard to the pane");
        }
    }
}

/// Every pane's body fits a pane at the 200 pt minimum width (the host clips what doesn't):
/// button rows wrap and fields narrow. Restrict Editing shows its style list and password
/// fields.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn pane_bodies_fit_the_narrowest_pane() {
    // 200 pt less the 10 pt body margins and the frame's 1 pt strokes.
    const BODY: f32 = 178.0;
    let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("Hello")), crate::Services::default());
    app.run("select.all", serde_json::json!({})).unwrap();
    app.run("edit.copy", serde_json::json!({})).unwrap();
    app.restrict =
        crate::dialogs_review::RestrictPane { open: true, formatting: true, show_styles: true, editing: true, asking: true, ..Default::default() };
    let panes = [
        Pane::Navigation,
        Pane::Clipboard,
        Pane::Styles,
        Pane::StyleInspector,
        Pane::RevealFormatting,
        Pane::Accessibility,
        Pane::AltText,
        Pane::FormatShape,
        Pane::RestrictEditing,
        Pane::Comments,
    ];
    let widths = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let seen = widths.clone();
    let mut fonts = false;
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(400.0, 1200.0)).build_ui_state(
        move |ui, app: &mut crate::WordApp| {
            // Fonts take effect the frame after they are installed.
            if !fonts {
                crate::theme::install_fonts(ui.ctx());
                fonts = true;
                return;
            }
            let mut row = Vec::new();
            for pane in panes {
                let width = ui
                    .allocate_ui_with_layout(vec2(BODY, 1200.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.set_max_width(BODY);
                        Content { app: &mut *app }.body(ui, &pane);
                        ui.min_rect().width()
                    })
                    .inner;
                row.push((pane, width));
            }
            *seen.borrow_mut() = row;
        },
        app,
    );
    h.run_steps(3);
    let widths = widths.borrow();
    assert_eq!(widths.len(), panes.len());
    let wide: Vec<_> = widths.iter().filter(|(_, width)| *width > BODY + 0.5).collect();
    assert!(wide.is_empty(), "wider than the pane: {wide:?}");
}

/// #4482: at the 200 pt minimum width every Navigation tab is whole, in the longest labels. The
/// fixture puts the longest translation of each tab in craft-i18n (at `craft-i18n.rev`) side by
/// side; with the catalogs built in, every interface language is checked too, and none may have
/// a wider tab than the fixture (else the fixture needs the new longest label).
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn navigation_tabs_fit_the_narrowest_pane_in_every_language() {
    use egui_kittest::kittest::Queryable;
    // The language is thread-local: put English back even when an assertion fails.
    struct English;
    impl Drop for English {
        fn drop(&mut self) {
            crate::i18n::set_current(crate::i18n::Lang::EN);
        }
    }
    let _english = English;
    // 200 pt less the 10 pt body margins and the frame's 1 pt strokes.
    const BODY: f32 = 178.0;
    let longest = crate::i18n::fixture_lang("x-fixture", "\tHeadings\tÜberschriften\n\tPages\tСтраницы\n\tResults\tEredmények\n");
    let mut widest = Vec::new();
    let mut langs = vec![longest];
    if crate::i18n::catalogs_embedded() {
        // Chinese, Japanese and Korean need a craft-fonts build (their labels are short anyway).
        let cjk = !wordcraft_fonts::ui_cjk_fonts(false).is_empty();
        langs.extend(crate::i18n::Lang::all().filter(|l| cjk || !l.uses_cjk()));
    }
    for (n, lang) in langs.into_iter().enumerate() {
        let app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("Hello")), crate::Services::default());
        let body = std::rc::Rc::new(std::cell::Cell::new(egui::Rect::NOTHING));
        let seen = body.clone();
        let mut fonts = false;
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(400.0, 600.0)).build_ui_state(
            move |ui, app: &mut crate::WordApp| {
                crate::i18n::set_current(lang);
                // Fonts take effect the frame after they are installed.
                if !fonts {
                    crate::theme::apply(ui.ctx(), crate::theme::Appearance::Light);
                    crate::theme::install_fonts_language(ui.ctx(), lang.prefers_hans(), lang.prefers_korean());
                    fonts = true;
                    return;
                }
                let r = ui.allocate_ui_with_layout(vec2(BODY, 600.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_max_width(BODY);
                    Content { app: &mut *app }.body(ui, &Pane::Navigation);
                });
                seen.set(egui::Rect::from_min_size(r.response.rect.min, vec2(BODY, 600.0)));
            },
            app,
        );
        h.run_steps(3);
        for (i, tab) in ["Headings", "Pages", "Results"].into_iter().enumerate() {
            let label = crate::i18n::tr(lang, tab);
            let r = h.get_by_label(label).rect();
            assert!(body.get().expand(0.5).contains_rect(r), "{}: {label} at {r:?} is cut off by the {BODY} pt body", lang.code());
            let font = egui::TextStyle::Button.resolve(&h.ctx.global_style());
            let text = h.ctx.fonts_mut(|f| f.layout_no_wrap(label.to_string(), font, egui::Color32::WHITE).size().x);
            // A tab that shrank to fit would have elided or wrapped its label inside a rect that
            // still fits the body.
            assert!(r.width() + 0.5 >= text, "{}: {label} is {:.1} pt wide, narrower than its {text:.1} pt label", lang.code(), r.width());
            if n == 0 {
                widest.push(text);
            } else {
                assert!(
                    text <= widest[i] + 0.5,
                    "{}: {label} is wider than the fixture's {tab} label; put {label:?} in the fixture as the longest {tab}",
                    lang.code()
                );
            }
        }
    }
}

/// A pane other than Styles floated from its menu comes back floating, at the same rect, after
/// a restart; junk in `panePlaces` reads as the defaults (#1756).
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn a_floated_pane_floats_again_after_a_restart() {
    use craft_ui::panes::Place;
    use egui_kittest::kittest::Queryable;
    let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("")), crate::Services::default());
    app.run("view.navigationPane", serde_json::json!({"value": true})).unwrap();
    let mut h = pane_harness(app);
    let bar = h.get_by_label_contains("Move Pane: ").rect();
    let on_row = |r: egui::Rect| r.center().y > bar.top() && r.center().y < bar.bottom();
    h.get_all_by_label("Pane Options").find(|n| on_row(n.rect())).expect("the menu button beside the title bar").click();
    h.run_steps(2);
    h.get_by_label("Float").click();
    h.run_steps(3);
    assert_eq!(super::pane_state(h.state(), Pane::Navigation).place, Place::Floating);
    let rect = h.state().ui.pane_places.get("navigation").and_then(|p| p.float).expect("the float rect is kept");

    let saved = serde_json::to_vec(&h.state().prefs()).unwrap();
    let mut next = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    next.apply_prefs(serde_json::from_slice(&saved).unwrap());
    let state = super::pane_state(&next, Pane::Navigation);
    assert_eq!((state.place, state.float_rect), (Place::Floating, Some(rect)));
    assert_eq!(super::pane_state(&next, Pane::Clipboard), Pane::Clipboard.default_state(), "other panes keep their defaults");

    let mut junk = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    junk.apply_prefs(
        serde_json::from_str(
            r#"{"panePlaces": {"navigation": {"dock": "top", "float": [1, "x", 3, 4]}, "clipboard": 7, "nope": {}}, "navPane": true}"#,
        )
        .unwrap(),
    );
    assert_eq!(super::pane_state(&junk, Pane::Navigation), Pane::Navigation.default_state(), "junk reads as the default");
    assert!(junk.session.view.nav_pane, "the rest of the file still loads");
    let mut odd = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    odd.apply_prefs(serde_json::from_str(r#"{"panePlaces": [1, 2], "navPane": true}"#).unwrap());
    assert!(odd.ui.pane_places.is_empty() && odd.session.view.nav_pane);
}

/// `ui.paneDock` docks or floats any pane and reads its place, as the pane's menu does
/// (#1756); Styles goes through `view.stylesPaneDock`; junk is refused and changes nothing.
#[test]
fn pane_dock_command_docks_floats_and_reads_each_pane() {
    use craft_ui::panes::{Edge, Place};
    use serde_json::json;
    let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("")), crate::Services::default());
    assert_eq!(app.run("ui.paneDock", json!({"pane": "navigation"})).unwrap(), json!({"pane": "navigation", "dock": "left"}));
    assert_eq!(app.run("ui.paneDock", json!({"pane": "comments"})).unwrap(), json!({"pane": "comments", "dock": "right"}));
    assert_eq!(app.run("ui.paneDock", json!({"pane": "navigation", "dock": "float"})).unwrap()["dock"], "float");
    assert_eq!(super::pane_state(&app, Pane::Navigation).place, Place::Floating);
    app.run("ui.paneDock", json!({"pane": "comments", "dock": "left"})).unwrap();
    assert_eq!(super::pane_state(&app, Pane::Comments).place, Place::Docked(Edge::Start));
    assert_eq!(app.run("ui.paneDock", json!({"pane": "styles", "dock": "float"})).unwrap(), json!({"pane": "styles", "dock": "float"}));
    assert_eq!(app.session.view.styles_pane_dock, wordcraft_engine::StylesPaneDock::Floating);
    assert!(!app.ui.pane_places.contains_key("styles"), "Styles keeps its place in the view state");
    for junk in [
        json!({}),
        json!({"pane": "nope", "dock": "left"}),
        json!({"pane": 3}),
        json!({"pane": "navigation", "dock": "top"}),
        json!({"pane": "navigation", "dock": 1}),
        json!({"pane": "navigation", "dock": null}),
    ] {
        assert!(app.run("ui.paneDock", junk.clone()).is_err(), "{junk}");
    }
    assert_eq!(super::pane_state(&app, Pane::Navigation).place, Place::Floating, "junk changed nothing");
}

/// Explicit `left` / `right` stay on the physical window sides in an Arabic (RTL) interface;
/// defaults still flip to the reading-start side. Covers `ui.paneDock` and `view.stylesPaneDock`.
#[test]
fn pane_dock_left_and_right_are_physical_in_rtl() {
    use craft_ui::panes::{Edge, Place};
    use serde_json::json;
    let arabic = crate::i18n::fixture_lang("ar", "\tHome\tالرئيسية\n");
    crate::i18n::set_current(arabic);
    let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("")), crate::Services::default());
    // Defaults: Navigation's Start opens on the physical right (reading start) until set.
    assert_eq!(super::pane_state(&app, Pane::Navigation).place, Place::Docked(Edge::End));
    assert_eq!(app.run("ui.paneDock", json!({"pane": "navigation"})).unwrap()["dock"], "right");
    // Explicit left stays physical left and is reported as left.
    assert_eq!(app.run("ui.paneDock", json!({"pane": "navigation", "dock": "left"})).unwrap()["dock"], "left");
    assert_eq!(super::pane_state(&app, Pane::Navigation).place, Place::Docked(Edge::Start));
    assert_eq!(app.run("ui.paneDock", json!({"pane": "navigation"})).unwrap()["dock"], "left");
    assert_eq!(app.run("ui.paneDock", json!({"pane": "comments", "dock": "right"})).unwrap()["dock"], "right");
    assert_eq!(super::pane_state(&app, Pane::Comments).place, Place::Docked(Edge::End));
    // Styles through view.stylesPaneDock — same physical contract.
    assert_eq!(app.run("view.stylesPaneDock", json!({"dock": "left"})).unwrap()["dock"], "left");
    assert_eq!(super::pane_state(&app, Pane::Styles).place, Place::Docked(Edge::Start));
    assert_eq!(app.run("view.stylesPaneDock", json!({})).unwrap()["dock"], "left");
    assert_eq!(app.run("view.stylesPaneDock", json!({"dock": "right"})).unwrap()["dock"], "right");
    assert_eq!(super::pane_state(&app, Pane::Styles).place, Place::Docked(Edge::End));
    // A host Place request (Dock Left menu / drag) saves physical left without flipping.
    super::apply(&mut app, craft_ui::panes::PaneRequest::Place(Pane::Clipboard, Place::Docked(Edge::Start)));
    assert_eq!(app.ui.pane_places.get("clipboard").and_then(|p| p.dock), Some(super::SavedDock::Left));
    assert_eq!(super::pane_state(&app, Pane::Clipboard).place, Place::Docked(Edge::Start));
    crate::i18n::set_current(crate::i18n::Lang::EN);
}

/// #3032: Delete is greyed out for built-in styles in the Styles pane (the engine refuses
/// them — `crates/engine/src/cmd/para.rs`), while custom styles keep it enabled.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn built_in_styles_grey_out_delete_in_the_styles_pane() {
    use egui_kittest::kittest::{NodeT, Queryable};

    /// Draw only the pane, so each style name labels exactly one node — the ribbon's Styles
    /// gallery shows the same names — right-click the row, and report whether its Delete is
    /// greyed out.
    fn delete_is_disabled(style: &str) -> bool {
        let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("Hello")), crate::Services::default());
        app.run("styles.create", serde_json::json!({"name": "Callout"})).unwrap();
        // The pane writes in the "semibold" family, which the app installs with the rest of the
        // interface fonts (`chrome::title_bar`). Fonts take effect the frame after they are set,
        // so the first frame only installs them and the pane is drawn from the second on.
        let mut fonts = false;
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(400.0, 1200.0)).build_ui_state(
            |ui, app: &mut crate::WordApp| {
                if !fonts {
                    crate::theme::install_fonts(ui.ctx());
                    fonts = true;
                    return;
                }
                super::styles(app, ui);
            },
            app,
        );
        h.run_steps(4);
        h.get_by_label(style).click_secondary();
        h.run_steps(3);
        h.get_by_label("Delete").accesskit_node().is_disabled()
    }
    assert!(delete_is_disabled("Normal"), "the built-in style's Delete is greyed out");
    assert!(!delete_is_disabled("Callout"), "the custom style's Delete stays enabled");
}

/// Shift+F1 toggles Reveal Formatting through the same shortcut path as the keyboard.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn shift_f1_toggles_reveal_formatting() {
    let app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("Hello")), crate::Services::default());
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut crate::WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    );
    h.run_steps(4);
    assert!(!super::open(h.state()).contains(&Pane::RevealFormatting));
    for visible in [true, false] {
        h.event(egui::Event::Key { key: egui::Key::F1, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::SHIFT });
        h.run_steps(2);
        assert_eq!(super::open(h.state()).contains(&Pane::RevealFormatting), visible);
        assert!(!h.state().session.view.style_inspector);
        h.event(egui::Event::Key { key: egui::Key::F1, physical_key: None, pressed: false, repeat: false, modifiers: egui::Modifiers::SHIFT });
        h.run_steps(2);
    }
}

/// #3382: a long comment's card in the Comments pane stops at ten lines of text, so its buttons
/// and the card after it stay in view.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn a_long_comment_card_keeps_its_buttons_and_the_next_card_in_view() {
    use egui_kittest::kittest::Queryable;

    let mut app = crate::WordApp::new(
        wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("Alpha paragraph one.\n\nBeta paragraph two.")),
        crate::Services::default(),
    );
    app.run("select.text", serde_json::json!({"text": "Alpha"})).unwrap();
    let long = (1..=200).map(|i| format!("Line {i}")).collect::<Vec<_>>().join("\n");
    app.run("review.newComment", serde_json::json!({"text": long})).unwrap();
    app.run("select.text", serde_json::json!({"text": "Beta"})).unwrap();
    app.run("review.newComment", serde_json::json!({"text": "Short note."})).unwrap();
    app.run("view.commentsPane", serde_json::json!({"value": true})).unwrap();
    let h = pane_harness(app);
    let go_to: Vec<egui::Rect> = h.get_all_by_label("Go to").map(|n| n.rect()).collect();
    assert_eq!(go_to.len(), 2, "one Go to button per card");
    assert!(go_to.iter().all(|r| r.max.y < 900.0), "both cards' buttons are in view: {go_to:?}");
}

/// Alt+F10 opens the Selection Pane (Windows and Linux), and the eye of its first row hides the
/// front-most object.
#[test]
#[cfg(all(not(target_arch = "wasm32"), not(target_os = "macos")))]
fn alt_f10_opens_the_selection_pane_and_the_eye_hides_an_object() {
    use egui_kittest::kittest::Queryable;

    let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("Hello")), crate::Services::default());
    app.run("insert.shape", serde_json::json!({"kind": "rectangle"})).unwrap();
    app.run("select.collapse", serde_json::json!({"end": true})).unwrap();
    app.run("insert.shape", serde_json::json!({"kind": "ellipse"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut crate::WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    );
    h.run_steps(4);
    assert!(!super::open(h.state()).contains(&Pane::Selection));
    h.event(egui::Event::Key { key: egui::Key::F10, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::ALT });
    h.run_steps(2);
    h.event(egui::Event::Key { key: egui::Key::F10, physical_key: None, pressed: false, repeat: false, modifiers: egui::Modifiers::ALT });
    h.run_steps(2);
    assert!(super::open(h.state()).contains(&Pane::Selection), "Alt+F10 opened the pane");
    let hidden = |h: &mut egui_kittest::Harness<'_, crate::WordApp>| -> Vec<bool> {
        let list = h.state_mut().session.run("arrange.selectionPane", &serde_json::json!({})).unwrap();
        list.as_array().unwrap().iter().map(|e| e["hidden"].as_bool().unwrap()).collect()
    };
    assert_eq!(hidden(&mut h), [false, false]);
    h.get_all_by_label("Hide").next().unwrap().click();
    h.run_steps(4);
    assert_eq!(hidden(&mut h), [true, false], "the eye of row 0 hid the front-most object");
}

/// The Clipboard pane's Options ▾ menu sets its options through `edit.clipboardOptions`.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn clipboard_options_menu_sets_the_options() {
    use egui_kittest::kittest::Queryable;

    let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("Hello")), crate::Services::default());
    app.run("edit.clipboardPane", serde_json::json!({"value": true})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut crate::WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    );
    h.run_steps(4);
    assert!(!h.state().session.prefs.clipboard.show_automatically);
    h.get_by_label("Options ▾").click();
    h.run_steps(4);
    h.get_by_label("Show Clipboard Automatically").click();
    h.run_steps(4);
    assert!(h.state().session.prefs.clipboard.show_automatically, "the check item turned the option on");
    assert!(h.state().session.prefs.clipboard.collect_without_showing, "the others are unchanged");
}

/// A collected copy shows "Item N of 24 Clipboard collected" in the status bar.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn collected_copy_shows_its_item_number() {
    let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("Hello")), crate::Services::default());
    app.run("select.all", serde_json::json!({})).unwrap();
    app.run("edit.copy", serde_json::json!({})).unwrap();
    assert_eq!(app.status_msg.as_ref().map(|(m, _)| m.as_str()), Some("Item 1 of 24 Clipboard collected"));
}

/// #3573: right-clicking a heading in the Navigation pane offers Delete, which removes the
/// heading with everything under it, and Collapse All / Expand All, which fold and open every
/// heading that has headings under it.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn a_navigation_pane_heading_can_be_deleted_from_its_menu() {
    use egui_kittest::kittest::Queryable;

    let mut app = crate::WordApp::new(
        wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("One\na\nTwo\nb\nThree\nc")),
        crate::Services::default(),
    );
    for (i, style) in [(0, "Heading1"), (2, "Heading2"), (4, "Heading1")] {
        app.session.sel = wordcraft_engine::Selection::caret(wordcraft_doc::Pos::body(i, 0));
        app.run("para.style", serde_json::json!({"style": style})).unwrap();
    }
    app.ui.nav_tab = "headings".into();
    // Fonts take effect the frame after they are set (see the Styles pane test above).
    let mut fonts = false;
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(300.0, 600.0)).build_ui_state(
        |ui, app: &mut crate::WordApp| {
            if !fonts {
                crate::theme::install_fonts(ui.ctx());
                fonts = true;
                return;
            }
            super::nav::nav(app, ui);
        },
        app,
    );
    h.run_steps(4);
    let texts = |h: &egui_kittest::Harness<'_, crate::WordApp>| -> Vec<String> {
        h.state().session.doc.body.iter().filter_map(|b| b.as_para()).map(|p| p.text.clone()).collect()
    };

    // Menu items are labelled with their shortcut after the name (none here), so by prefix.
    h.get_by_label("One").click_secondary();
    h.run_steps(3);
    h.get_by_label_contains("Collapse All").click();
    h.run_steps(3);
    assert_eq!(h.state().ui.nav_collapsed.len(), 1, "One has Two under it; Three has no heading under it");
    assert!(h.query_by_label("Two").is_none(), "Two is folded away under One");
    h.get_by_label("One").click_secondary();
    h.run_steps(3);
    h.get_by_label_contains("Expand All").click();
    h.run_steps(3);
    assert!(h.state().ui.nav_collapsed.is_empty());

    h.get_by_label("Two").click_secondary();
    h.run_steps(3);
    h.get_by_label_contains("Delete").click();
    h.run_steps(3);
    assert_eq!(texts(&h), ["One", "a", "Three", "c"], "Two and its text are gone");
    assert!(h.query_by_label("Two").is_none(), "and so is its row");
    h.state_mut().run("edit.undo", serde_json::json!({})).unwrap();
    assert_eq!(texts(&h), ["One", "a", "Two", "b", "Three", "c"], "one undo step brings them back");
}

/// #3573 review: collapsed headings are kept by body index, so a Delete forgets the ones it took
/// out and moves the ones after it up with their headings.
#[test]
fn deleting_a_heading_moves_the_collapsed_headings_after_it() {
    use wordcraft_doc::Path;
    let paths = |v: &[&[u32]]| v.iter().map(|p| Path(p.to_vec())).collect::<std::collections::HashSet<_>>();
    // Blocks 2..5 went: 0 stays, 2 and 4 were in what went, 5 and 9 move up 3, a heading in a
    // table at block 7 moves with its table.
    let mut collapsed = paths(&[&[0], &[2], &[4], &[5], &[9], &[7, 0, 1, 0]]);
    super::nav::shift_collapsed(&mut collapsed, 2, 3);
    assert_eq!(collapsed, paths(&[&[0], &[2], &[6], &[4, 0, 1, 0]]));
    // Nothing removed (a tracked deletion keeps its paragraphs): nothing moves.
    let mut collapsed = paths(&[&[3]]);
    super::nav::shift_collapsed(&mut collapsed, 2, 0);
    assert_eq!(collapsed, paths(&[&[3]]));
}

/// #4753: the Styles pane's scroll bar has a column of its own, so with the pointer over it the
/// "a" and "¶" markers at the right of each row stay clear of it; its handle still shows, light
/// or dark.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn the_styles_pane_scroll_bar_leaves_the_style_markers_clear() {
    use egui_kittest::kittest::Queryable;
    for appearance in [crate::theme::Appearance::Light, crate::theme::Appearance::Dark] {
        let app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("Hello")), crate::Services::default());
        let size = egui::vec2(240.0, 400.0);
        let right = std::rc::Rc::new(std::cell::Cell::new(0.0));
        let edge = right.clone();
        let mut fonts = false;
        let mut h = egui_kittest::Harness::builder().with_size(size).build_ui_state(
            move |ui, app: &mut crate::WordApp| {
                if !fonts {
                    crate::theme::install_fonts(ui.ctx());
                    crate::theme::apply(ui.ctx(), appearance);
                    fonts = true;
                    return;
                }
                edge.set(ui.max_rect().right());
                super::styles(app, ui);
            },
            app,
        );
        h.run_steps(4);
        // On the bar, along the pane's right edge, where it is at its widest.
        h.hover_at(egui::pos2(right.get() - 3.0, size.y - 60.0));
        h.run_steps(20);
        let markers: Vec<egui::Rect> = h.get_all_by_label("¶").chain(h.get_all_by_label("a")).map(|n| n.rect()).collect();
        assert!(markers.len() > 5, "{appearance:?}: the list shows its markers: {markers:?}");
        // Only a scroll bar is a narrow, tall filled rectangle along the list's right edge.
        let bars: Vec<(egui::Rect, egui::Color32)> = h
            .output()
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Rect(r) if r.fill.a() > 0 && r.rect.width() < 20.0 && r.rect.height() > 3.0 * r.rect.width() => {
                    Some((r.rect.intersect(c.clip_rect), r.fill))
                }
                _ => None,
            })
            .collect();
        assert!(bars.iter().any(|(b, _)| b.x_range().contains(right.get() - 3.0)), "{appearance:?}: the pointer is on the bar: {bars:?}");
        let covered: Vec<_> = markers.iter().filter(|m| bars.iter().any(|(b, _)| b.intersects(**m))).collect();
        assert!(covered.is_empty(), "{appearance:?}: the scroll bar {bars:?} covers markers {covered:?}");
        // The track is the pane's field colour; the handle stands out from it.
        let track = h.ctx.global_style().visuals.extreme_bg_color;
        assert!(
            bars.iter().any(|(_, fill)| fill.r().abs_diff(track.r()) > 60),
            "{appearance:?}: the handle shows against the track {track:?}: {bars:?}"
        );
    }
}

/// The Reveal Formatting pane's Compare to another selection check box turns `view.revealCompare`
/// on, and the pane then lists the formatting differences.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn reveal_formatting_compare_check_box_lists_differences() {
    use egui_kittest::kittest::{NodeT, Queryable};

    let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("One\nTwo")), crate::Services::default());
    app.run("select.range", serde_json::json!({"anchor": {"block": 0, "off": 0}, "focus": {"block": 0, "off": 3}})).unwrap();
    app.run("format.bold", serde_json::json!({"value": true})).unwrap();
    app.run("caret.set", serde_json::json!({"pos": {"block": 0, "off": 1}})).unwrap();
    app.run("view.revealFormattingPane", serde_json::json!({"value": true})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut crate::WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    );
    h.run_steps(4);
    assert!(h.state().session.view.reveal_compare.is_none());
    h.get_by_label("Compare to another selection").click();
    h.run_steps(4);
    assert!(h.state().session.view.reveal_compare.is_some(), "the check box turns compare on");
    h.state_mut().run("caret.set", serde_json::json!({"pos": {"block": 1, "off": 1}})).unwrap();
    h.run_steps(4);
    h.get_by_label("Formatting differences").accesskit_node();
    h.get_by_label("Bold -> Not Bold").accesskit_node();
    h.get_by_label("Compare to another selection").click();
    h.run_steps(4);
    assert!(h.state().session.view.reveal_compare.is_none(), "and off again");
}

/// The Reveal Formatting pane's Distinguish style source check box turns `view.revealStyleSource`
/// on, and the pane then says where each entry comes from.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn reveal_formatting_style_source_check_box_shows_sources() {
    use egui_kittest::kittest::Queryable;

    let mut app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("One\nTwo")), crate::Services::default());
    app.run("styles.modify", serde_json::json!({"style": "Heading1", "chr": {"bold": true}})).unwrap();
    app.run("caret.set", serde_json::json!({"pos": {"block": 0, "off": 1}})).unwrap();
    app.run("para.style", serde_json::json!({"style": "Heading1"})).unwrap();
    app.run("select.range", serde_json::json!({"anchor": {"block": 0, "off": 0}, "focus": {"block": 0, "off": 3}})).unwrap();
    app.run("format.italic", serde_json::json!({"value": true})).unwrap();
    app.run("caret.set", serde_json::json!({"pos": {"block": 0, "off": 1}})).unwrap();
    app.run("view.revealFormattingPane", serde_json::json!({"value": true})).unwrap();
    let heading = app.session.doc.styles.get("Heading1").map(|s| s.name.clone()).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut crate::WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    );
    h.run_steps(4);
    assert!(!h.state().session.view.reveal_style_source);
    assert_eq!(h.query_all_by_label("(direct)").count(), 0, "no sources while the box is clear");
    h.get_by_label("Distinguish style source").click();
    h.run_steps(4);
    assert!(h.state().session.view.reveal_style_source, "the check box turns the sources on");
    assert!(h.query_all_by_label(&format!("({heading})")).count() > 0, "a style source");
    assert!(h.query_all_by_label("(direct)").count() > 0, "a direct source");
    h.get_by_label("Distinguish style source").click();
    h.run_steps(4);
    assert!(!h.state().session.view.reveal_style_source, "and off again");
}

/// The Styles pane's Disable Linked Styles check box runs `styles.disableLinked` and shows the
/// view state.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn the_styles_pane_disables_linked_styles() {
    use egui_kittest::kittest::{NodeT, Queryable};
    let app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("Hello")), crate::Services::default());
    let mut fonts = false;
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(400.0, 1200.0)).build_ui_state(
        |ui, app: &mut crate::WordApp| {
            if !fonts {
                crate::theme::install_fonts(ui.ctx());
                fonts = true;
                return;
            }
            super::styles(app, ui);
        },
        app,
    );
    h.run_steps(4);
    assert_eq!(h.get_by_label("Disable Linked Styles").accesskit_node().toggled(), Some(egui::accesskit::Toggled::False));
    h.get_by_label("Disable Linked Styles").click();
    h.run_steps(3);
    assert!(h.state().session.view.disable_linked_styles);
    assert_eq!(h.get_by_label("Disable Linked Styles").accesskit_node().toggled(), Some(egui::accesskit::Toggled::True));
}

/// Right-clicking a style in the Styles pane opens its context menu without applying the style,
/// while a primary click applies it.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn right_clicking_a_style_in_styles_pane_opens_its_menu_without_applying_it() {
    use egui_kittest::kittest::Queryable;

    let app = crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("Hello")), crate::Services::default());
    let mut fonts = false;
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(400.0, 1200.0)).build_ui_state(
        |ui, app: &mut crate::WordApp| {
            if !fonts {
                crate::theme::install_fonts(ui.ctx());
                fonts = true;
                return;
            }
            super::styles(app, ui);
        },
        app,
    );
    h.run_steps(4);
    let undo_before = h.state().session.undo_depth();
    let style_at_caret = |app: &crate::WordApp| {
        wordcraft_engine::cmd::format::state(&app.session).get("style").and_then(serde_json::Value::as_str).unwrap_or_default().to_string()
    };
    assert_eq!(style_at_caret(h.state()), "Normal");

    let over_list = h.get_by_label("Manage Styles…").rect().center() + egui::vec2(0.0, 120.0);
    h.event(egui::Event::PointerMoved(over_list));
    h.run_steps(1);
    for _ in 0..40 {
        if h.query_by_label("Heading 1").is_some() {
            break;
        }
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -120.0),
            phase: egui::TouchPhase::Move,
            modifiers: Default::default(),
            source: egui::MouseWheelSource::Unknown,
        });
        h.run_steps(2);
    }

    h.get_by_label("Heading 1").click_secondary();
    h.run_steps(3);
    assert!(h.query_by_label("Modify…").is_some(), "right-clicking a style opens its context menu");
    assert_eq!(style_at_caret(h.state()), "Normal", "right-clicking must not apply the style");
    assert_eq!(h.state().session.undo_depth(), undo_before, "right-clicking leaves no undo step");

    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    h.get_by_label("Heading 1").click();
    h.run_steps(3);
    assert_eq!(style_at_caret(h.state()), "Heading1", "primary click applies the style");
}

/// A Navigation pane over just the pane itself, so no status bar or Pages list names a page.
#[cfg(not(target_arch = "wasm32"))]
fn nav_only_harness(app: crate::WordApp) -> egui_kittest::Harness<'static, crate::WordApp> {
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(300.0, 600.0)).build_ui_state(
        |ui, app: &mut crate::WordApp| {
            // The app's fonts apply from the next frame, so the pane is drawn from then on.
            if ui.ctx().cumulative_frame_nr() == 0 {
                crate::theme::install_fonts(ui.ctx());
            } else {
                super::nav::nav(app, ui);
            }
        },
        app,
    );
    h.run_steps(4);
    h
}

/// #3938: pointing at a search result in the Navigation pane shows the page it is on.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn search_results_tell_their_page_on_hover() {
    use egui_kittest::kittest::Queryable;

    let mut app =
        crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("Kilns fire clay.")), crate::Services::default());
    app.run("caret.docEnd", serde_json::json!({})).unwrap();
    for _ in 0..2 {
        app.run("insert.pageBreak", serde_json::json!({})).unwrap();
    }
    app.run("text.insert", serde_json::json!({"text": "Ovens bake bread."})).unwrap();
    app.run("edit.find", serde_json::json!({"text": "bake"})).unwrap();
    assert_eq!(app.session.find.results.len(), 1);
    assert_eq!(app.session.layout().pages.len(), 3);
    app.ui.nav_tab = "results".into();
    let mut h = nav_only_harness(app);
    assert!(h.query_by_label("Page 3").is_none(), "no tip before the pointer is on the result");
    h.get_by_label_contains("Ovens bake bread.").hover();
    // Tooltips wait a moment before they show.
    for _ in 0..40 {
        h.step();
    }
    assert!(h.query_by_label("Page 3").is_some(), "the result found on the third page says so");
}

/// A header repeats on every page, so a match in one names no page.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn a_search_result_in_a_header_tells_no_page() {
    use egui_kittest::kittest::Queryable;

    let mut app =
        crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("Kilns fire clay.")), crate::Services::default());
    app.run("caret.docEnd", serde_json::json!({})).unwrap();
    app.run("insert.pageBreak", serde_json::json!({})).unwrap();
    app.run("insert.header", serde_json::json!({"text": "Ovens bake bread."})).unwrap();
    app.run("edit.find", serde_json::json!({"text": "bake"})).unwrap();
    let results = app.session.find_results().to_vec();
    assert_eq!(results.len(), 1);
    assert!(matches!(results[0].0.story, wordcraft_doc::StoryRef::Part(_)), "the match is in the header");
    assert_eq!(app.session.layout().pages.len(), 2);
    app.ui.nav_tab = "results".into();
    let mut h = nav_only_harness(app);
    h.get_by_label_contains("Ovens bake bread.").hover();
    for _ in 0..40 {
        h.step();
    }
    let paged = h.query_all_by(|n| n.label().is_some_and(|l| l.starts_with("Page "))).count();
    assert_eq!(paged, 0, "a header match has no page tip");
}

/// A resolved comment's text in the Comments pane can't be edited (focused or typed into) until it
/// is reopened; an open comment's text still is, and a protected document keeps every comment
/// read-only.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn a_resolved_comment_card_stays_read_only_until_reopened() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::{NodeT, Queryable};
    use serde_json::json;
    use wordcraft_doc::StoryRef;
    type H = egui_kittest::Harness<'static, crate::WordApp>;

    const FIRST: &str = "First comment.";
    const SECOND: &str = "Second comment.";
    let mut app = crate::WordApp::new(
        wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("Alpha paragraph one.\n\nBeta paragraph two.")),
        crate::Services::default(),
    );
    app.run("select.text", json!({"text": "Alpha"})).unwrap();
    app.run("review.newComment", json!({"text": FIRST})).unwrap();
    app.run("select.text", json!({"text": "Beta"})).unwrap();
    app.run("review.newComment", json!({"text": SECOND})).unwrap();
    app.run("view.commentsPane", json!({"value": true})).unwrap();
    let mut h = pane_harness(app);
    let ids: Vec<u32> = h.state().session.doc.comments.keys().copied().collect();
    let read = |h: &H, id| {
        let doc = &h.state().session.doc;
        doc.plain_text(StoryRef::Part(doc.comments[&id].part))
    };
    let click_at = |h: &mut H, pos: egui::Pos2| {
        h.event(egui::Event::PointerMoved(pos));
        h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE });
        h.step();
        h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE });
        h.run_steps(3);
    };
    // The pane's card field showing `text` (a balloon may show the same text further right).
    let field = |h: &H, text: &str| {
        h.query_all_by_role(Role::MultilineTextInput)
            .filter(|n| n.value().as_deref() == Some(text))
            .map(|n| n.rect())
            .min_by(|a, b| a.min.x.total_cmp(&b.min.x))
            .expect("the comment's field")
    };
    let attempt_edit = |h: &mut H, text: &str, editable: bool| {
        let at = field(h, text).center();
        click_at(h, at);
        let focused =
            h.query_all_by_role(Role::MultilineTextInput).any(|node| node.value().as_deref() == Some(text) && node.accesskit_node().is_focused());
        assert_eq!(focused, editable, "focus for {text:?}");
        press(h, egui::Key::End, egui::Modifiers::NONE);
        h.event(egui::Event::Text(" Edited.".into()));
        h.run_steps(2);
        let page = h.state().canvas.page_rects[0].center();
        click_at(h, page);
    };
    let resolve = h.query_all_by_role_and_label(Role::Button, "Resolve").map(|node| node.rect().center()).min_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
    click_at(&mut h, resolve);
    assert!(h.state().session.doc.comments[&ids[0]].resolved);

    attempt_edit(&mut h, FIRST, false);
    assert_eq!(read(&h, ids[0]), FIRST);
    assert!(!crate::panes::has_comment_drafts(h.state()));
    attempt_edit(&mut h, SECOND, true);
    assert_eq!(read(&h, ids[1]), "Second comment. Edited.");

    let own_author = h.state().session.doc.comments[&ids[0]].author.clone();
    h.state_mut().run("file.setAuthor", json!({"name": "Different Author"})).unwrap();
    h.run_steps(3);
    assert_ne!(h.state().session.author, own_author);
    attempt_edit(&mut h, FIRST, false);
    assert_eq!(read(&h, ids[0]), FIRST);
    h.state_mut().run("file.setAuthor", json!({"name": own_author})).unwrap();
    h.run_steps(3);

    let reopen = h.get_by_role_and_label(Role::Button, "Reopen").rect().center();
    click_at(&mut h, reopen);
    assert!(!h.state().session.doc.comments[&ids[0]].resolved);
    attempt_edit(&mut h, FIRST, true);
    assert_eq!(read(&h, ids[0]), "First comment. Edited.");

    h.state_mut().run("review.restrict", json!({"mode": "readOnly"})).unwrap();
    h.run_steps(3);
    attempt_edit(&mut h, "First comment. Edited.", false);
    assert_eq!(read(&h, ids[0]), "First comment. Edited.");
    assert!(!crate::panes::has_comment_drafts(h.state()));
}

/// Resolving a comment with a draft typed in its card writes the draft first (#9196).
#[cfg(not(target_arch = "wasm32"))]
mod resolve_drafts {
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    use serde_json::json;
    use wordcraft_doc::StoryRef;
    type H = egui_kittest::Harness<'static, crate::WordApp>;

    /// The Comments pane over two paragraphs, with a comment of `texts` on "Alpha" and then "Beta".
    fn pane(texts: &[&str]) -> H {
        let mut app = crate::WordApp::new(
            wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("Alpha paragraph one.\n\nBeta paragraph two.")),
            crate::Services::default(),
        );
        for (word, text) in ["Alpha", "Beta"].into_iter().zip(texts) {
            app.run("select.text", json!({"text": word})).unwrap();
            app.run("review.newComment", json!({"text": text})).unwrap();
        }
        app.run("view.commentsPane", json!({"value": true})).unwrap();
        super::pane_harness(app)
    }

    fn read(h: &H, id: u32) -> String {
        let doc = &h.state().session.doc;
        doc.plain_text(StoryRef::Part(doc.comments[&id].part))
    }

    fn click_at(h: &mut H, pos: egui::Pos2) {
        h.event(egui::Event::PointerMoved(pos));
        h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE });
        h.step();
        h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE });
        h.run_steps(3);
    }

    /// The pane's card field showing `text` (a balloon may show the same text further right).
    fn field(h: &H, text: &str) -> egui::Rect {
        h.query_all_by_role(Role::MultilineTextInput)
            .filter(|n| n.value().as_deref() == Some(text))
            .map(|n| n.rect())
            .min_by(|a, b| a.min.x.total_cmp(&b.min.x))
            .expect("the comment's field")
    }

    /// Click into the field showing `text` and type `typed` at its end, leaving the field focused.
    fn type_into(h: &mut H, text: &str, typed: &str) {
        let at = field(h, text).center();
        click_at(h, at);
        super::press(h, egui::Key::End, egui::Modifiers::NONE);
        h.event(egui::Event::Text(typed.into()));
        h.run_steps(2);
    }

    /// #9196: resolving a comment while its pane field still holds an uncommitted draft commits
    /// that draft first rather than hiding and dropping it.
    #[test]
    fn resolving_a_comment_while_editing_it_commits_the_pending_draft() {
        const FIRST: &str = "First comment.";
        const SECOND: &str = "Second comment.";
        let mut h = pane(&[FIRST, SECOND]);
        let ids: Vec<u32> = h.state().session.doc.comments.keys().copied().collect();

        type_into(&mut h, FIRST, " Typed.");
        assert!(crate::panes::has_comment_drafts(h.state()));

        h.state_mut().run("review.resolveComment", json!({"id": ids[0]})).unwrap();
        h.run_steps(3);
        assert!(h.state().session.doc.comments[&ids[0]].resolved);
        assert_eq!(read(&h, ids[0]), "First comment. Typed.");
        assert!(!crate::panes::has_comment_drafts(h.state()));

        let page = h.state().canvas.page_rects[0].center();
        click_at(&mut h, page);
        type_into(&mut h, SECOND, " Edited.");
        click_at(&mut h, page);
        assert_eq!(read(&h, ids[0]), "First comment. Typed.");
        assert_eq!(read(&h, ids[1]), "Second comment. Edited.");
    }

    /// #9196: Resolve takes the whole thread, so text typed into a reply is written too, also when a script resolves
    /// the comment at the caret without naming an id.
    #[test]
    fn resolving_a_thread_without_an_id_commits_a_reply_draft() {
        let mut h = pane(&["First comment."]);
        let root = *h.state().session.doc.comments.keys().next().expect("a comment");
        h.state_mut().run("review.reply", json!({"id": root, "text": "A reply."})).unwrap();
        h.state_mut().run("select.text", json!({"text": "Alpha"})).unwrap();
        h.run_steps(3);

        type_into(&mut h, "A reply.", " Typed.");
        assert!(crate::panes::has_comment_drafts(h.state()));

        h.state_mut().execute("review.resolveComment", json!({})).unwrap();
        h.run_steps(3);
        let doc = &h.state().session.doc;
        assert!(doc.comments[&root].resolved);
        let reply = doc.comments.values().find(|c| c.parent == Some(root)).expect("the reply");
        assert_eq!(doc.plain_text(StoryRef::Part(reply.part)), "A reply. Typed.");
        assert!(!crate::panes::has_comment_drafts(h.state()));
    }
}
