use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::json;
use wordcraft_geom::Unit;

use super::{decimal, length, parse_length, unit};

use crate::theme::Appearance;
use crate::{Services, StatusCount, UiState, WordApp};

#[test]
fn unknown_settings_keys_load_in_linear_time() {
    let mut map = serde_json::Map::new();
    for i in 0..20_000 {
        map.insert(format!("unknownKey{i}"), json!(i));
    }
    map.insert("miniToolbar".into(), json!(false));
    let bytes = serde_json::to_vec(&serde_json::Value::Object(map)).unwrap();
    let state = UiState::from_json(&bytes).unwrap();
    assert!(!state.mini_toolbar);
}

fn app() -> WordApp {
    WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), Services::default())
}

fn nav_harness(language: &str, percent: u16) -> egui_kittest::Harness<'static, WordApp> {
    let mut a = app();
    a.run("ui.language", json!({"value": language})).unwrap();
    a.run("ui.interfaceSize", json!({"percent": percent})).unwrap();
    a.run("file.options", json!({"pane": "general"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).with_pixels_per_point(2.0).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(4);
    h
}

/// File › Options must not offer a way around the protected document's author check.
#[test]
fn user_name_field_disables_when_protection_starts() {
    let mut h = nav_harness("en", 100);
    let user_name = || egui_kittest::kittest::By::new().role(egui::accesskit::Role::TextInput).value(crate::brand::DEFAULT_AUTHOR);
    assert!(!h.get(user_name()).accesskit_node().is_disabled());
    h.state_mut().run("review.restrict", json!({"mode": "readOnly"})).unwrap();
    h.run_steps(4);
    assert!(h.get(user_name()).accesskit_node().is_disabled());
}

/// #1266: check the actual painted text and renderer clip, including the bold selected
/// label. AccessKit must still expose the full name and the row must keep its fixed size.
#[test]
fn options_nav_labels_stay_inside_their_rows() {
    if !crate::i18n::catalogs_embedded() {
        return;
    }
    for language in ["en", "ru"] {
        for percent in [100, 125, 150] {
            let mut h = nav_harness(language, percent);
            // An interface size is absolute (#822): `percent` points per 100 screen pixels,
            // whatever the display's own scale (2.0 here).
            assert_eq!(h.ctx.pixels_per_point(), f32::from(percent) / 100.0);
            for selected in ["general", "accessibility"] {
                h.state_mut().run("file.options", json!({"pane": selected})).unwrap();
                h.run_steps(4);
                for id in wordcraft_engine::cmd::options::PANES {
                    let label = crate::i18n::tr(crate::i18n::Lang::from_pref(language), super::pane_label(id));
                    let node =
                        h.query_all_by_label(label).find(|n| n.accesskit_node().toggled().is_some()).expect("pane has its full accessible name");
                    assert_eq!(
                        node.accesskit_node().toggled(),
                        Some(if id == selected { egui::accesskit::Toggled::True } else { egui::accesskit::Toggled::False })
                    );
                    let row = node.rect();
                    assert_eq!(row.size(), egui::vec2(170.0, 30.0));
                    let (clip, text) = h
                        .output()
                        .shapes
                        .iter()
                        .find_map(|s| match &s.shape {
                            egui::Shape::Text(text) if text.galley.text() == label && row.contains(text.pos) => Some((s.clip_rect, text)),
                            _ => None,
                        })
                        .expect("navigation label is painted");
                    let bounds = text.visual_bounding_rect();
                    assert!(row.contains_rect(bounds.intersect(clip)), "{language} {percent}% {selected}: {label} paints outside {row:?}");
                    if language == "en" && ["general", "display", "save"].contains(&id) {
                        assert!(clip.contains_rect(bounds), "short labels must remain fully visible");
                    }
                }
            }
        }
    }
}

/// Clipping only the painter must leave the entire row clickable, its hover/selection
/// backgrounds intact, and the selected pane's settings visible at every interface size.
#[test]
fn options_nav_rows_keep_hover_and_selection() {
    if !crate::i18n::catalogs_embedded() {
        return;
    }
    for language in ["en", "ru"] {
        for percent in [100, 125, 150] {
            let mut h = nav_harness(language, percent);
            for (id, setting) in [("display", "Spaces"), ("save", "Save documents"), ("accessibility", "Visual effects"), ("general", "Interface")] {
                let lang = crate::i18n::Lang::from_pref(language);
                let row = h
                    .query_all_by_label(crate::i18n::tr(lang, super::pane_label(id)))
                    .find(|n| n.accesskit_node().toggled().is_some())
                    .expect("pane has its full accessible name")
                    .rect();
                // Both ends of the row, including its empty left inset, stay clickable.
                for x in [row.left() + 2.0, row.right() - 2.0] {
                    h.state_mut().run("file.options", json!({"pane": "agents"})).unwrap();
                    h.hover_at(egui::pos2(x, row.center().y));
                    h.run_steps(4);
                    let t = crate::theme::Tokens::get(&h.ctx);
                    let background = |h: &egui_kittest::Harness<'_, WordApp>, color| {
                        h.output().shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.rect == row && r.fill == color))
                    };
                    assert!(background(&h, t.hover), "{language} {percent}%: hover covers the row");
                    for pressed in [true, false] {
                        h.input_mut().events.push(egui::Event::PointerButton {
                            pos: egui::pos2(x, row.center().y),
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: Default::default(),
                        });
                        h.run_steps(1);
                    }
                    h.run_steps(4);
                    assert_eq!(h.state().ui.options_pane, id);
                    assert!(background(&h, t.checked), "{language} {percent}%: selection covers the row");
                    assert!(h.query_by_label(crate::i18n::tr(lang, setting)).is_some(), "{id} settings are shown");
                }
            }
        }
    }
}

/// File › Options settings come back after a restart, and a `ui.json` with a wrong value in
/// one setting keeps every other setting (#485).
#[test]
fn options_survive_a_restart_and_junk_in_ui_json() {
    let mut a = app();
    a.run(
        "file.options",
        json!({"initials": "VK", "units": "centimeters", "typingReplacesSelection": false, "marks": {"tabs": true}, "ignoreNumbers": false, "addWords": ["zqxoptionsword"]}),
    )
    .unwrap();
    a.ui.recent_count = 30;
    a.session.prefs.print_background = true;
    a.ui.status_count = StatusCount::CharactersNoSpaces;
    let saved = serde_json::to_vec(&a.prefs()).unwrap();
    let mut b = app();
    b.apply_prefs(UiState::from_json(&saved).unwrap());
    assert_eq!(b.session.prefs, a.session.prefs);
    assert_eq!(b.session.prefs.units, Some(Unit::Centimeters));
    assert_eq!(b.session.initials, "VK");
    assert_eq!((b.ui.recent_count, b.ui.print_backgrounds), (30, true));
    assert_eq!(b.ui.status_count, StatusCount::CharactersNoSpaces, "#2797: what the status bar counts");
    assert!(wordcraft_engine::proof::user_dictionary().contains(&"zqxoptionsword".to_string()));

    let junk = br#"{"theme": "dark", "recentCount": "lots", "printBackgrounds": 7, "optionsPane": ["x"], "dark": true,
            "statusCount": "paragraphs",
            "editing": {"measurementUnits": "furlongs", "typingReplacesSelection": false, "marks": {"tabs": "yes", "spaces": true}}}"#;
    let ui = UiState::from_json(junk).unwrap();
    assert_eq!(ui.theme, Appearance::Dark);
    assert_eq!((ui.recent_count, ui.print_backgrounds, ui.options_pane.as_str()), (12, false, "general"));
    assert_eq!(ui.status_count, StatusCount::Words, "#2797: a wrong value reads the default");
    assert_eq!(ui.legacy_dark, Some(true));
    assert_eq!(ui.editing.units, None);
    assert!(!ui.editing.typing_replaces_selection);
    assert!(ui.editing.marks.spaces && !ui.editing.marks.tabs);
    assert!(UiState::from_json(b"[1, 2]").is_none() && UiState::from_json(b"not json").is_none());
}

/// A `ui.json` from before Print background colors and images was an editing preference keeps
/// its "Print the page color" choice; one without either prints no background (Word's default).
#[test]
fn an_old_print_the_page_color_choice_turns_print_background_on() {
    let mut b = app();
    b.apply_prefs(UiState::from_json(br#"{"printBackgrounds": true, "editing": {}}"#).unwrap());
    assert!(b.session.prefs.print_background);
    let mut c = app();
    c.apply_prefs(UiState::from_json(br#"{"editing": {}}"#).unwrap());
    assert!(!c.session.prefs.print_background && c.session.prefs.print_drawings);
}

/// The dictionaries folder (#1063) is saved with the settings and searched again after a
/// restart, before any document is checked.
#[test]
fn the_dictionaries_folder_survives_a_restart() {
    let dir = std::env::temp_dir().join(format!("wc-ui-dictionaries-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut a = app();
    a.run("file.options", json!({"dictionariesFolder": dir.to_string_lossy()})).unwrap();
    let saved = serde_json::to_vec(&a.prefs()).unwrap();
    wordcraft_engine::proof::hunspell::set_dictionary_dir(None);
    let mut b = app();
    b.apply_prefs(UiState::from_json(&saved).unwrap());
    assert_eq!(b.session.prefs.dictionaries_folder.as_deref(), Some(dir.to_string_lossy().as_ref()));
    assert_eq!(wordcraft_engine::proof::hunspell::search_dirs(None).first(), Some(&dir), "searched first");
}

/// #1792: Check spelling as you type is saved with the other proofing choices, so after a
/// restart the box comes back the way the user left it.
#[test]
fn check_spelling_survives_a_restart() {
    let mut a = app();
    a.run("file.options", json!({"checkSpelling": false})).unwrap();
    assert!(!a.session.view.proofing, "off right away");
    let saved = serde_json::to_value(a.prefs()).unwrap();
    assert_eq!(saved["editing"]["checkSpelling"], false, "saved in ui.json");
    let mut b = app();
    b.apply_prefs(UiState::from_json(&serde_json::to_vec(&saved).unwrap()).unwrap());
    assert!(!b.session.view.proofing, "spelling stays off after a restart");
}

/// Settings saved before #838 kept the unit under `editing.units` (default inches): a unit
/// the user chose carries over to `measurementUnits`; inches, junk or a newer value don't.
#[test]
fn a_unit_chosen_before_regions_survives_the_rename() {
    let editing = |json: &str| UiState::from_json(format!(r#"{{"editing": {json}}}"#).as_bytes()).unwrap().editing.units;
    assert_eq!(editing(r#"{"units": "centimeters"}"#), Some(Unit::Centimeters));
    assert_eq!(editing(r#"{"units": "picas", "overtype": true}"#), Some(Unit::Picas));
    assert_eq!(editing(r#"{"units": "inches"}"#), None);
    assert_eq!(editing(r#"{"units": "furlongs"}"#), None);
    assert_eq!(editing(r#"{"units": 7}"#), None);
    assert_eq!(editing(r#"{"units": "millimeters", "measurementUnits": "points"}"#), Some(Unit::Points));
    assert_eq!(editing(r#"{"units": "millimeters", "measurementUnits": null}"#), None);
    assert_eq!(editing("{}"), None);
    let mut a = app();
    a.apply_prefs(UiState::from_json(br#"{"editing": {"units": "millimeters"}}"#).unwrap());
    assert_eq!(a.session.units(), Unit::Millimeters);
    // Saved again, it's under the new key.
    let saved = serde_json::to_value(a.prefs()).unwrap();
    assert_eq!(saved["editing"]["measurementUnits"], "millimeters");
}

/// `file.options` opens the page at a pane; the pane list switches panes, and their
/// checkboxes change the settings (#485).
#[test]
fn options_panes_open_and_change_settings() {
    let mut a = app();
    a.run("file.options", json!({"pane": "display"})).unwrap();
    assert!(a.ui.backstage);
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(4);
    h.get_by_label("Spaces").click();
    h.run_steps(2);
    assert!(h.state().session.prefs.marks.spaces, "Display › Spaces");
    // #2797: what the status bar's count shows, chosen here as in its right-click menu. The
    // Display pane's other combo box is Numerals, drawn above this one.
    h.get_all_by_role(egui::accesskit::Role::ComboBox).last().expect("the status bar count picker").click();
    h.run_steps(4);
    h.get_by_label("Characters (with spaces)").click();
    h.run_steps(2);
    assert_eq!(h.state().ui.status_count, StatusCount::Characters, "Display › Status bar count");
    assert_eq!(h.state_mut().run("ui.statusCount", json!({})).unwrap()["statusCount"], "characters", "the command answers the same");
    h.get_by_label("Proofing").click();
    h.run_steps(4);
    assert_eq!(h.state().ui.options_pane, "proofing");
    h.get_by_label("Ignore words in capitals").click();
    h.run_steps(2);
    assert!(!h.state().session.prefs.ignore_uppercase);
    // The AutoCorrect Options dialog opens from this pane.
    assert!(h.state().dialog.is_none());
    h.get_by_label("AutoCorrect Options").click();
    h.run_steps(3);
    assert_eq!(h.state().dialog.as_ref().map(|d| d.name()), Some("autoCorrect"));
    h.state_mut().dialog = None;
    h.run_steps(2);
    // #1063: the dictionaries folder and the dictionary each language found moved to Language
    // (CP4.3); Proofing has no Dictionaries section.
    assert!(h.query_by_label("Dictionaries folder:").is_none() && h.query_by_label_contains("Polish: ").is_none());
    h.get_by_label("Language").click();
    h.run_steps(4);
    assert!(h.query_by_label("Dictionaries folder:").is_some());
    assert!(h.query_by_label("Dictionary files").is_some());
    assert!(h.query_by_label_contains("Polish: ").is_some(), "the Polish dictionary's line");
    h.get_by_label("Advanced").click();
    h.run_steps(4);
    h.get_by_label("Typing replaces selected text").click();
    h.run_steps(2);
    assert!(!h.state().session.prefs.typing_replaces_selection);
    // Show document content › Show bookmarks (#3572).
    h.get_by_label("Show bookmarks").click();
    h.run_steps(2);
    assert!(h.state().session.prefs.show_bookmarks);
    assert!(h.query_by_label("Measurement units:").is_some());
}

/// File › Options › Save, in a harness over `a`.
fn save_options_harness(mut a: WordApp) -> egui_kittest::Harness<'static, WordApp> {
    a.run("file.options", json!({"pane": "save"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(4);
    h
}

/// Ticks File › Options › Save › AutoSave on: one click, or off and on again when it shows on already.
fn enable_autosave_in_options(h: &mut egui_kittest::Harness<'static, WordApp>) {
    let label = crate::brand::named("AutoSave documents you have saved in WordCraft");
    if h.state().autosave {
        h.get_by_label(&label).click();
        h.run_steps(4);
    }
    h.get_by_label(&label).click();
    h.run_steps(4);
    assert!(h.state().autosave, "the Options row is on");
}

#[test]
fn autosave_option_reflects_document_opt_out_and_reenables_on_tick() {
    use egui_kittest::kittest::{NodeT, Queryable};
    let dir = std::env::temp_dir().join(format!("wc-ui-autosave-optout-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (first_path, second_path) = (dir.join("first.docx"), dir.join("second.docx"));

    let mut seed = app();
    seed.run("text.insert", json!({"text": "Second document."})).unwrap();
    seed.run("file.save", json!({"path": second_path.to_string_lossy()})).unwrap();

    let mut a = app();
    a.run("text.insert", json!({"text": "First document."})).unwrap();
    a.run("file.save", json!({"path": first_path.to_string_lossy()})).unwrap();
    let first = a.session.document_id();
    a.run("file.autosave", json!({"value": false})).unwrap();
    a.run("file.open", json!({"path": second_path.to_string_lossy()})).unwrap();
    let second = a.session.document_id();
    a.run("file.autosave", json!({"value": true})).unwrap();
    a.show_document(first).unwrap();
    assert!(!a.autosaves(), "the first document keeps its opt-out");

    let mut h = save_options_harness(a);

    let box_label = crate::brand::named("AutoSave documents you have saved in WordCraft");
    assert_eq!(
        h.get_by_role_and_label(egui::accesskit::Role::CheckBox, &box_label).accesskit_node().toggled(),
        Some(egui::accesskit::Toggled::False),
        "Options must show unticked while the active document's own switch is off"
    );
    h.get_by_role_and_label(egui::accesskit::Role::CheckBox, &box_label).click();
    h.run_steps(4);
    assert_eq!(
        h.get_by_role_and_label(egui::accesskit::Role::CheckBox, &box_label).accesskit_node().toggled(),
        Some(egui::accesskit::Toggled::True),
        "ticking re-enables AutoSave for the active document"
    );
    assert!(h.state().autosaves(), "AutoSave is enabled again for the first document");
    h.state_mut().show_document(second).unwrap();
    assert!(h.state().autosaves(), "the second document stays AutoSaved");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn autosave_option_enables_saved_files_without_authorizing_open_only_files() {
    let dir = std::env::temp_dir().join(format!("wc-ui-autosave-option-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("saved.docx");
    let path = path.to_string_lossy();
    let mut a = app();
    a.run("text.insert", json!({"text": "Saved for the AutoSave test."})).unwrap();
    a.run("file.save", json!({"path": path})).unwrap();
    a.run("file.autosave", json!({"value": false})).unwrap();
    assert!(!a.autosaves());
    let mut h = save_options_harness(a);
    enable_autosave_in_options(&mut h);
    assert!(h.state().autosaves(), "Options re-enables an explicitly saved file");

    let mut opened = app();
    opened.run("file.open", json!({"path": path})).unwrap();
    let mut h = save_options_harness(opened);
    enable_autosave_in_options(&mut h);
    assert!(!h.state().autosaves(), "Options must not grant permission to write an opened file");
    h.state_mut().run("file.autosave", json!({"value": true})).unwrap();
    assert!(h.state().autosaves(), "the document's switch may explicitly grant permission");
    h.state_mut().run("file.autosave", json!({"value": false})).unwrap();
    h.run_steps(4);
    enable_autosave_in_options(&mut h);
    assert!(!h.state().autosaves(), "Options must not restore a withdrawn grant for an opened file");
    let _ = std::fs::remove_dir_all(&dir);
}

/// File › Options › Save › Privacy (#1062): the checkboxes are the document's
/// `file.privacyOptions` settings, and an undoable change like any other.
#[test]
fn save_privacy_checkboxes_set_the_privacy_options() {
    let mut a = app();
    a.run("file.options", json!({"pane": "save"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(4);
    assert!(h.query_by_label("Privacy for this document").is_some(), "the section is there");
    h.get_by_label("Remove my name from comments, changes and file properties when saving").click();
    h.run_steps(4);
    assert!(h.state().session.doc.settings.remove_personal_info);
    assert!(!h.state().session.doc.settings.remove_date_time);
    h.get_by_label("Leave out the date and time of comments and tracked changes when saving").click();
    h.run_steps(4);
    let privacy = h.state_mut().session.run("file.privacy", &json!({})).unwrap();
    assert_eq!(privacy, json!({"removePersonalInfo": true, "removeDateTime": true}));
    h.get_by_label("Remove my name from comments, changes and file properties when saving").click();
    h.run_steps(4);
    assert!(!h.state().session.doc.settings.remove_personal_info, "and off again");
}

/// File › Options › Save › Default Save Format (#6279): choosing a format updates `file.options`,
/// drives `default_save_name()`, and survives the `prefs()` / `apply_prefs()` round trip.
#[test]
fn save_default_format_picker_sets_and_persists_preference() {
    use wordcraft_engine::DefaultSaveFormat;
    let mut a = app();
    a.run("file.options", json!({"pane": "save"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(4);
    assert_eq!(h.state().session.prefs.default_save_format, DefaultSaveFormat::Docx);
    h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Save files in this format:").click();
    h.run_steps(4);
    h.get_by_label("OpenDocument Text (*.odt)").click();
    h.run_steps(4);
    assert_eq!(h.state().session.prefs.default_save_format, DefaultSaveFormat::Odt);
    assert!(h.state().default_save_name().ends_with(".odt"), "{}", h.state().default_save_name());

    let saved = serde_json::to_vec(&h.state().prefs()).unwrap();
    let mut restored = app();
    restored.apply_prefs(UiState::from_json(&saved).unwrap());
    assert_eq!(restored.session.prefs.default_save_format, DefaultSaveFormat::Odt);
    assert!(restored.default_save_name().ends_with(".odt"), "{}", restored.default_save_name());
}

/// File › Options › Save › Preserve fidelity (#6329): Embed fonts in the file runs
/// `document.fontEmbedding`; the other two boxes wait for it.
#[test]
fn save_embed_fonts_checkbox_turns_font_embedding_on() {
    let mut a = app();
    a.run("file.options", json!({"pane": "save"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(4);
    assert!(h.query_by_label("Preserve fidelity when sharing this document").is_some(), "the section is there");
    assert!(h.get_by_label("Do not embed common system fonts").accesskit_node().is_disabled(), "greyed while embedding is off");
    h.get_by_label("Embed fonts in the file").click();
    h.run_steps(4);
    let state = h.state_mut().session.run("document.fontEmbedding", &json!({})).unwrap();
    assert_eq!(state, json!({"embed": true, "subset": false, "skipSystemFonts": true}));
    assert!(!h.get_by_label("Do not embed common system fonts").accesskit_node().is_disabled());
    h.get_by_label("Do not embed common system fonts").click();
    h.run_steps(4);
    assert!(h.state().session.doc.settings.embed_system_fonts);
}

/// File › Options › Accessibility › Animation effects: Use system setting (the default), On
/// or Off, with a line saying what the system's own setting is while it is followed.
#[test]
fn animation_effects_is_an_accessibility_option() {
    use crate::theme::Animations;
    let services = Services { animations_enabled: Some(Box::new(|| Some(false))), ..Default::default() };
    let mut a = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), services);
    a.run("file.options", json!({"pane": "accessibility"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(4);
    assert_eq!(h.state().ui.animations, Animations::System);
    assert!(h.query_by_label("Animation effects:").is_some());
    assert!(h.query_by_label("Your system has animation effects turned off.").is_some());
    assert!(!h.state().animations_on());
    h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Animation effects:").click();
    h.run_steps(4);
    h.get_by_label("On").click();
    h.run_steps(4);
    assert_eq!(h.state().ui.animations, Animations::On);
    assert!(h.state().animations_on());
    assert!(h.query_by_label("Your system has animation effects turned off.").is_none(), "only said while the system is followed");
}

/// File › Options › General › Start-up (#766): the checkbox is the `ui.startScreen` setting.
#[test]
fn general_start_up_turns_the_start_screen_off_and_on() {
    let mut a = app();
    a.run("file.options", json!({"pane": "general"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(4);
    assert!(h.query_by_label("Start-up").is_some(), "the section is there");
    h.get_by_label(&crate::brand::named("Show the Start screen when WordCraft starts")).click();
    h.run_steps(4);
    assert!(!h.state().ui.start_screen, "the checkbox turns it off");
    h.get_by_label(&crate::brand::named("Show the Start screen when WordCraft starts")).click();
    h.run_steps(4);
    assert!(h.state().ui.start_screen, "and on again");
}

/// File › Options › Advanced › Editing: the alignment guides checkbox is the
/// `ui.alignmentGuides` setting.
#[test]
fn advanced_alignment_guides_checkbox_turns_snapping_off_and_on() {
    let mut a = app();
    a.run("file.options", json!({"pane": "advanced"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(4);
    let label = "Show alignment guides when moving pictures and shapes";
    h.get_by_label(label).click();
    h.run_steps(4);
    assert!(!h.state().ui.alignment_guides, "the checkbox turns them off");
    h.get_by_label(label).click();
    h.run_steps(4);
    assert!(h.state().ui.alignment_guides, "and on again");
}

/// File › Options › Advanced › Save: the checkbox is the `alwaysCreateBackup` preference.
#[test]
fn advanced_always_create_backup_copy_checkbox_sets_the_preference() {
    let mut a = app();
    a.run("file.options", json!({"pane": "advanced"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(4);
    assert!(!h.state().session.prefs.always_create_backup, "off by default");
    // The Save section sits below the Editing options: bring it into view before clicking.
    h.get_by_label("Always create backup copy").scroll_to_me();
    h.run_steps(4);
    h.get_by_label("Always create backup copy").click();
    h.run_steps(4);
    assert!(h.state().session.prefs.always_create_backup, "the checkbox turns it on");
    h.get_by_label("Always create backup copy").scroll_to_me();
    h.run_steps(4);
    h.get_by_label("Always create backup copy").click();
    h.run_steps(4);
    assert!(!h.state().session.prefs.always_create_backup, "and off again");
}

/// File › Options › Advanced › Editing: the checkbox is the `normalStyleForLists` preference.
#[test]
fn advanced_normal_style_for_lists_checkbox_sets_the_preference() {
    let mut a = app();
    a.run("file.options", json!({"pane": "advanced"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(4);
    let label = "Use Normal style for bulleted or numbered lists";
    assert!(!h.state().session.prefs.normal_style_for_lists, "off by default");
    h.get_by_label(label).click();
    h.run_steps(4);
    assert!(h.state().session.prefs.normal_style_for_lists, "the checkbox turns it on");
    h.get_by_label(label).click();
    h.run_steps(4);
    assert!(!h.state().session.prefs.normal_style_for_lists, "and off again");
}

/// File › Options › Advanced › Animation: the checkbox is the `ui.caretAnimation` setting,
/// and the section is translated. (A tall window: the section sits below the Editing options.)
#[test]
fn advanced_animation_turns_the_caret_animation_off_and_on() {
    let mut a = app();
    a.run("file.options", json!({"pane": "advanced"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 1100.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(4);
    assert!(h.query_by_label("Animation").is_some(), "the section is there");
    // Additional editing options can put this setting below the visible scroll area.
    // The section sits low in the pane: bring it into view before clicking.
    h.get_by_label("Animate the caret (it glides and fades)").scroll_to_me();
    h.run_steps(4);
    h.get_by_label("Animate the caret (it glides and fades)").click();
    h.run_steps(4);
    assert!(!h.state().ui.caret_animation, "the checkbox turns it off");
    h.get_by_label("Animate the caret (it glides and fades)").scroll_to_me();
    h.run_steps(4);
    h.get_by_label("Animate the caret (it glides and fades)").click();
    h.run_steps(4);
    assert!(h.state().ui.caret_animation, "and on again");
    if !crate::i18n::catalogs_embedded() {
        return;
    }
    h.state_mut().run("ui.language", json!({"value": "es"})).unwrap();
    h.run_steps(4);
    assert!(h.query_by_label("Animación").is_some() && h.query_by_label("Animation").is_none());
}

/// #838: in a Polish region the Page Setup margins read `2,54 cm` (the region's unit and
/// decimal comma), a typed `3,5` or `1 in` is understood, and the Options page shows the
/// region's unit until the user picks another.
#[test]
fn length_fields_follow_the_region() {
    let mut a = app();
    a.run("file.options", json!({"region": "pl-PL"})).unwrap();
    a.run("file.new", json!({})).unwrap();
    assert_eq!(wordcraft_geom::paper_name(a.session.doc.last_section.page_w, a.session.doc.last_section.page_h), Some("A4"));
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(2);
    // The dialog reads the unit when it opens, after a frame has picked up the region.
    h.state_mut().run("ui.dialog", json!({"name": "pageSetup"})).unwrap();
    h.run_steps(4);
    assert_eq!((unit(), decimal()), (Unit::Centimeters, ','));
    assert_eq!(length(72.0), "2,54 cm");
    assert_eq!(h.query_all_by_value("2,54 cm").count(), 4, "four margins in centimetres with a decimal comma");

    h.state_mut().run("file.options", json!({"units": "inches"})).unwrap();
    h.run_steps(4);
    assert_eq!(length(108.0), "1,5\"", "the user's unit, still the region's decimal comma");
    h.state_mut().run("file.options", json!({"units": "auto", "region": "en-US"})).unwrap();
    h.run_steps(4);
    assert_eq!(length(72.0), "1\"");
}

/// #1734: a Russian interface shows centimetres as `см`, as Word does, and a length field
/// takes the unit typed either way.
#[test]
fn length_units_follow_the_interface_language() {
    if !crate::i18n::catalogs_embedded() {
        return;
    }
    let mut a = app();
    a.run("ui.language", json!({"value": "ru"})).unwrap();
    a.run("file.options", json!({"region": "ru-RU"})).unwrap();
    a.run("file.new", json!({})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(2);
    h.state_mut().run("ui.dialog", json!({"name": "pageSetup"})).unwrap();
    h.run_steps(4);
    assert_eq!((unit(), decimal()), (Unit::Centimeters, ','));
    assert_eq!(length(72.0), "2,54 см");
    assert_eq!(h.query_all_by_value("2,54 см").count(), 4, "four margins in centimetres, named in Russian");
    assert_eq!(h.query_all_by_value("2,54 cm").count(), 0);
    assert_eq!(parse_length("3 см", Unit::Centimeters), Some(3.0));
    assert_eq!(parse_length("3cm", Unit::Centimeters), Some(3.0));
    assert_eq!(parse_length("10 мм", Unit::Centimeters).map(|v| (v * 100.0).round() / 100.0), Some(1.0));
    assert_eq!(parse_length("72 пт", Unit::Centimeters).map(|v| (v * 100.0).round() / 100.0), Some(2.54));

    h.state_mut().run("file.options", json!({"units": "millimeters"})).unwrap();
    h.run_steps(4);
    assert_eq!(length(72.0), "25,4 мм");
    h.state_mut().run("ui.language", json!({"value": "en"})).unwrap();
    h.run_steps(4);
    assert_eq!(length(72.0), "25,4 mm", "English keeps the English names");
}

#[test]
fn screen_text_smoothing_options_round_trip_and_work_without_a_document() {
    use wordcraft_engine::cmd::view::TextSmoothing;
    let mut a = app();
    a.start_screen();
    a.run("view.textSmoothing", json!({"value":"grayscale"})).unwrap();
    let saved = serde_json::to_vec(&a.prefs()).unwrap();
    let mut b = app();
    b.apply_prefs(UiState::from_json(&saved).unwrap());
    assert_eq!(b.session.prefs.text_smoothing, TextSmoothing::Grayscale);
    // The Options row: this branch's Options draws a combo box rather than upstream's preferences model.
    b.run("file.options", json!({"pane":"general"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        b,
    );
    h.run_steps(6);
    h.get_by_label("Screen text smoothing:").click();
    h.run_steps(2);
    h.get_by_label("Subpixel (LCD)").click();
    h.run_steps(3);
    assert_eq!(h.state().session.prefs.text_smoothing, TextSmoothing::Subpixel);
    // A value the option doesn't have changes nothing.
    assert!(h.state_mut().run("view.textSmoothing", json!({"value":"lcd"})).is_err());
    assert_eq!(h.state().session.prefs.text_smoothing, TextSmoothing::Subpixel);
}

#[test]
fn screen_paper_color_options_round_trip_and_work_without_a_document() {
    use wordcraft_engine::cmd::view::PaperColor;
    let mut a = app();
    a.start_screen();
    a.run("view.paperColor", json!({"value":"green"})).unwrap();
    let saved = serde_json::to_vec(&a.prefs()).unwrap();
    let mut b = app();
    b.apply_prefs(UiState::from_json(&saved).unwrap());
    assert_eq!(b.session.prefs.paper_color, PaperColor::Green);
    b.run("file.options", json!({"pane":"general"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        b,
    );
    h.run_steps(6);
    h.get_by_label("Screen paper color:").click();
    h.run_steps(2);
    h.get_by_label("Warm cream").click();
    h.run_steps(3);
    assert_eq!(h.state().session.prefs.paper_color, PaperColor::Cream);
}

/// File › Options › Advanced › Cut, copy, and paste: Use smart cut and paste and, under it,
/// Adjust sentence and word spacing automatically are the two preferences.
#[test]
fn advanced_smart_cut_and_paste_checkboxes_set_the_preferences() {
    let mut a = app();
    a.run("file.options", json!({"pane": "advanced"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 1800.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(4);
    assert!(h.state().session.prefs.smart_cut_paste && h.state().session.prefs.paste_adjust_word_spacing, "both on by default");
    h.get_by_label("Adjust sentence and word spacing automatically").click();
    h.run_steps(4);
    assert!(!h.state().session.prefs.paste_adjust_word_spacing, "the checkbox turns it off");
    h.get_by_label("Use smart cut and paste").click();
    h.run_steps(4);
    assert!(!h.state().session.prefs.smart_cut_paste);
}

#[test]
fn advanced_insert_key_paste_checkbox_round_trips() {
    let mut a = app();
    a.run("file.options", json!({"pane": "advanced"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(4);
    assert!(!h.state().session.prefs.insert_key_paste);
    h.get_by_label("Use the Insert key for paste").click();
    h.run_steps(4);
    assert!(h.state().session.prefs.insert_key_paste);
    let saved = serde_json::to_vec(&h.state().prefs()).unwrap();
    let mut restored = app();
    restored.apply_prefs(UiState::from_json(&saved).unwrap());
    assert!(restored.session.prefs.insert_key_paste);
    h.get_by_label("Use the Insert key for paste").click();
    h.run_steps(4);
    assert!(!h.state().session.prefs.insert_key_paste);
    let older: wordcraft_engine::Prefs = serde_json::from_value(json!({})).unwrap();
    assert!(!older.insert_key_paste);
}

/// A harness on File › Options › Advanced, the text "Missing" set in a font that isn't installed
/// when `missing`.
fn font_substitution_harness(missing: bool) -> egui_kittest::Harness<'static, WordApp> {
    let mut a = app();
    if missing {
        a.run("document.setText", json!({"text": "Missing"})).unwrap();
        a.run("select.all", json!({})).unwrap();
        a.run("format.font", json!({"name": "Wordcraft Nowhere Face"})).unwrap();
    }
    a.run("file.options", json!({"pane": "advanced"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(4);
    h.get_by_label("Font Substitution…").click();
    h.run_steps(4);
    h
}

/// File › Options › Advanced › Show document content › Font Substitution…: with every font
/// installed, only the message that nothing is substituted.
#[test]
fn font_substitution_with_nothing_missing_says_so() {
    let h = font_substitution_harness(false);
    match &h.state().dialog {
        Some(crate::dialogs::Dialog::FontSubstitution { form }) => assert!(form.rows.is_empty()),
        d => panic!("no Font Substitution dialog: {d:?}"),
    }
    h.get_by_label("No font substitution is occurring. All the fonts used in this document are available.");
}

/// The dialog lists the missing font; OK applies the font picked for it, Cancel drops it.
#[test]
fn font_substitution_ok_applies_the_choice_and_cancel_drops_it() {
    for ok in [false, true] {
        let mut h = font_substitution_harness(true);
        h.get_by_label("Wordcraft Nowhere Face");
        h.get_by_label("Missing document font: Wordcraft Nowhere Face");
        match &mut h.state_mut().dialog {
            Some(crate::dialogs::Dialog::FontSubstitution { form }) => {
                assert_eq!(form.rows.len(), 1);
                form.rows[0].substitute = Some("JetBrains Mono".into());
            }
            d => panic!("no Font Substitution dialog: {d:?}"),
        }
        h.run_steps(2);
        h.get_by_label(if ok { "OK" } else { "Cancel" }).click();
        h.run_steps(4);
        assert!(h.state().dialog.is_none());
        let chosen = h.state().session.prefs.font_substitutes.get("Wordcraft Nowhere Face").map(str::to_string);
        assert_eq!(chosen.as_deref(), ok.then_some("JetBrains Mono"));
        let font = h.state_mut().session.run("format.state", &json!({})).unwrap()["font"].clone();
        assert_eq!(font, json!("Wordcraft Nowhere Face"), "the document keeps naming the missing font");
    }
}

/// Convert Permanently… (after Yes) replaces the font in the document; the list empties.
#[test]
fn font_substitution_convert_permanently_replaces_the_font() {
    let mut h = font_substitution_harness(true);
    h.get_by_label("Convert Permanently…").click();
    h.run_steps(2);
    h.get_by_label("Yes").click();
    h.run_steps(4);
    match &h.state().dialog {
        Some(crate::dialogs::Dialog::FontSubstitution { form }) => assert!(form.rows.is_empty()),
        d => panic!("no Font Substitution dialog: {d:?}"),
    }
    assert!(h.state_mut().session.run("font.missing", &json!({})).unwrap()["missing"].as_array().unwrap().is_empty());
}

/// File › Options › Advanced › Editing: the checkbox is the `promptUpdateStyle` preference.
#[test]
fn advanced_prompt_to_update_style_checkbox_sets_the_preference() {
    let mut a = app();
    a.run("file.options", json!({"pane": "advanced"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(4);
    let label = "Prompt to update style";
    assert!(!h.state().session.prefs.prompt_update_style, "off by default");
    h.get_by_label(label).scroll_to_me();
    h.run_steps(4);
    h.get_by_label(label).click();
    h.run_steps(4);
    assert!(h.state().session.prefs.prompt_update_style, "the checkbox turns it on");
    h.get_by_label(label).click();
    h.run_steps(4);
    assert!(!h.state().session.prefs.prompt_update_style, "and off again");
}


/// Formatting marks are an application preference: opening another document must not
/// silently reset the ¶ toggle, and the setting must survive an application restart.
#[test]
fn show_formatting_marks_survives_new_document_and_restart() {
    let mut first = app();
    assert!(!first.session.view.marks);
    first.run("view.marks", json!({"value": true})).unwrap();
    assert!(first.session.view.marks);
    assert!(!first.session.dirty);
    first.run("file.new", json!({})).unwrap();
    assert!(first.session.view.marks);
    let bytes = serde_json::to_vec(&first.prefs()).unwrap();
    assert!(String::from_utf8_lossy(&bytes).contains(r#""showFormattingMarks":true"#));
    let mut restored = app();
    restored.apply_prefs(UiState::from_json(&bytes).unwrap());
    assert!(restored.session.view.marks);
    restored.run("view.marks", json!({"value": false})).unwrap();
    let mut again = app();
    again.apply_prefs(UiState::from_json(&serde_json::to_vec(&restored.prefs()).unwrap()).unwrap());
    assert!(!again.session.view.marks);
    assert!(!UiState::from_json(br#"{}"#).unwrap().show_formatting_marks);
}

/// File › Options › Advanced › Cut, copy, and paste: the Pasting within the same document picker
/// sets what a plain Paste does, and Home › Paste › Set Default Paste… follows Paste Special….
#[test]
fn advanced_paste_default_picker_sets_the_preference() {
    let mut a = app();
    a.run("file.options", json!({"pane": "advanced"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 1800.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(4);
    assert_eq!(h.state().session.prefs.paste_within, wordcraft_engine::PasteDefault::KeepSource);
    h.get_by_label("Pasting within the same document:").click();
    h.run_steps(4);
    h.get_by_label("Keep Text Only").click();
    h.run_steps(4);
    assert_eq!(h.state().session.prefs.paste_within, wordcraft_engine::PasteDefault::TextOnly);
    assert_eq!(h.state().session.prefs.paste_between, wordcraft_engine::PasteDefault::KeepSource, "only that picker changed");

    // Home › Paste: Set Default Paste… comes right after Paste Special….
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app(),
    );
    h.state_mut().run("ui.tab", json!({"tab": "Home"})).unwrap();
    h.run_steps(4);
    h.get_by_label("Paste Options").click();
    h.run_steps(4);
    let special = h.get_by_label_contains("Paste Special…").rect();
    let default = h.get_by_label_contains("Set Default Paste…").rect();
    assert!(default.top() >= special.bottom() - 1.0 && default.top() - special.bottom() < special.height(), "{special:?} then {default:?}");
}

/// File › Options › Advanced › Cut, copy, and paste › Insert/paste pictures as: the combo sets
/// `ui.picturesAs`.
#[test]
fn advanced_insert_paste_pictures_as_combo_sets_the_setting() {
    let mut a = app();
    a.run("file.options", json!({"pane": "advanced"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 1800.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(4);
    assert_eq!(h.state().ui.pictures_as, "inline");
    h.get_by_label("Insert/paste pictures as:").click();
    h.run_steps(2);
    h.get_by_label("Behind text").click();
    h.run_steps(3);
    assert_eq!(h.state().ui.pictures_as, "behindText");
}

/// Display › "Always show these formatting marks" lists Optional hyphens and Object anchors
/// between Hidden text and Show all formatting marks, in Word's order; each sets its mark.
#[test]
fn display_lists_optional_hyphens_and_object_anchors_in_words_order() {
    let mut a = app();
    a.run("file.options", json!({"pane": "display"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(4);
    let boxes: Vec<String> = h.get_all_by_role(egui::accesskit::Role::CheckBox).filter_map(|n| n.accesskit_node().label()).collect();
    let order = ["Tab characters", "Spaces", "Paragraph marks", "Hidden text", "Optional hyphens", "Object anchors", "Show all formatting marks"];
    let at: Vec<usize> = order.iter().map(|l| boxes.iter().position(|b| b == l).unwrap_or_else(|| panic!("{l} in {boxes:?}"))).collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]), "{boxes:?}");
    h.get_by_label("Optional hyphens").click();
    h.run_steps(2);
    h.get_by_label("Object anchors").click();
    h.run_steps(2);
    let m = h.state().session.prefs.marks;
    assert!(m.optional_hyphens && m.object_anchors, "{m:?}");
}

/// Advanced › Display has Show horizontal scroll bar, Show vertical scroll bar and Show vertical
/// ruler in Print Layout view, in Word's order; each check box is its setting.
#[test]
fn advanced_display_lists_the_scroll_bar_and_vertical_ruler_boxes_in_words_order() {
    let mut a = app();
    a.run("file.options", json!({"pane": "advanced"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(4);
    let boxes: Vec<String> = h.get_all_by_role(egui::accesskit::Role::CheckBox).filter_map(|n| n.accesskit_node().label()).collect();
    let order = ["Show horizontal scroll bar", "Show vertical scroll bar", "Show vertical ruler in Print Layout view"];
    let at: Vec<usize> = order.iter().map(|l| boxes.iter().position(|b| b == l).unwrap_or_else(|| panic!("{l} in {boxes:?}"))).collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]), "{boxes:?}");
    let label = "Show vertical ruler in Print Layout view";
    h.get_by_label(label).scroll_to_me();
    h.run_steps(4);
    h.get_by_label(label).click();
    h.run_steps(4);
    assert!(!h.state().ui.vertical_ruler, "the check box turns it off");
}
