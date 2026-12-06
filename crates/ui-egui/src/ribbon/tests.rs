use super::arrange::group_menu_command;
use super::*;
use wordcraft_engine::Session;

/// #2601: Dropped / In margin send just the position and `keep`, so every selected paragraph keeps
/// its own lines, distance and font; None sends only the position.
#[test]
fn drop_cap_menu_keeps_the_options() {
    use super::insert::drop_cap_payload;
    assert_eq!(drop_cap_payload("dropped"), json!({"position": "dropped", "keep": true}));
    assert_eq!(drop_cap_payload("margin"), json!({"position": "margin", "keep": true}));
    assert_eq!(drop_cap_payload("none"), json!({"position": "none"}), "None takes it all away");
    let mut app = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Once")), crate::Services::default());
    app.run("insert.dropCap", json!({"position": "dropped", "lines": 5, "distance": 7.0, "font": "Liberation Mono"})).unwrap();
    app.run("insert.dropCap", drop_cap_payload("margin")).unwrap();
    let state = wordcraft_engine::cmd::insert::drop_cap_state(&app.session);
    assert_eq!((state.position, state.lines, state.distance, state.font.as_deref()), ("margin", 5, 7.0, Some("Liberation Mono")));
}

/// #4349: Insert › Shapes offers the basic shapes as a grid of drawn tiles, each named for
/// screen readers and by its tooltip; a click inserts that shape.
#[test]
fn the_shapes_menu_offers_its_basic_shapes_as_a_grid_of_tiles() {
    use egui_kittest::kittest::Queryable;
    let app = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Lanterns")), crate::Services::default());
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(400.0, 300.0))
        .build_ui_state(|ui, app: &mut WordApp| super::insert::shape_gallery(ui, app), app);
    h.run_steps(2);
    let rects: Vec<Rect> = super::insert::SHAPE_TILES.iter().map(|(label, _)| h.get_by_label(label).rect()).collect();
    // A grid, not a list: tiles sit side by side, wrapping into rows.
    assert_eq!(rects[0].top(), rects[1].top(), "the first two shapes share a row");
    assert!(rects[0].right() <= rects[1].left(), "side by side");
    let rows = rects.iter().map(|r| r.top().round() as i32).collect::<std::collections::BTreeSet<_>>().len();
    assert!(rows >= 2 && rows < super::insert::SHAPE_TILES.len(), "{rows} rows for {} shapes", super::insert::SHAPE_TILES.len());
    assert!(rects.iter().all(|r| r.width() >= 24.0 && r.height() >= 24.0), "tiles are big enough to read and hit");
    // Every tile inserts its own shape.
    for (label, kind) in super::insert::SHAPE_TILES {
        let before = h.state().session.undo_depth();
        h.get_by_label(label).click();
        h.run_steps(2);
        assert_eq!(h.state().session.undo_depth(), before + 1, "{label} inserts a shape");
        let doc = serde_json::to_string(&h.state().session.doc).unwrap();
        assert!(doc.contains(&format!("\"{kind}\"")), "{label} inserts a {kind}");
        assert!(h.state_mut().session.undo());
    }
}

/// #4412: the Shading button's bar is the colour a click applies (the last one picked), as
/// the Font Color and Text Highlight Color buttons' bars are, not always the icon's yellow.
#[test]
fn the_shading_button_shows_the_last_picked_colour() {
    let mut a = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Text")), crate::Services::default());
    a.run("view.commentsPane", json!({"value": false})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    let ribbon_bars = |h: &egui_kittest::Harness<'_, WordApp>, hex: &str| {
        let want = crate::theme::c32(wordcraft_doc::Rgb::parse(hex).unwrap());
        h.output().shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.fill == want && r.rect.height() < 4.0 && r.rect.width() > 10.0))
    };
    h.run_steps(6);
    assert!(ribbon_bars(&h, "FFF2CC"), "the default colour");
    h.state_mut().canvas.last_shading = "00B0F0".into();
    h.run_steps(3);
    assert!(ribbon_bars(&h, "00B0F0"), "the picked colour");
    assert!(!ribbon_bars(&h, "FFF2CC"), "and not the old one");
}

/// Two clicks arm and disarm the painter; the double-click handling then leaves it sticky (#2785).
#[test]
fn double_click_on_format_painter_makes_it_sticky() {
    let mut app = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Text")), crate::Services::default());
    app.run("edit.formatPainter", json!({})).unwrap();
    assert!(matches!(app.session.painter, Some((_, _, false))), "one click arms it for one use");
    app.run("edit.formatPainter", json!({})).unwrap();
    assert!(app.session.painter.is_none(), "the second click of a double-click turns it off");
    painter_double_click(&mut app);
    assert!(matches!(app.session.painter, Some((_, _, true))), "the double-click leaves it sticky");
}

fn png_data() -> String {
    let img = image::RgbaImage::from_fn(20, 10, |x, y| {
        if x > 2 && x < 17 && y > 2 && y < 7 { image::Rgba([200, 30, 30, 255]) } else { image::Rgba([255, 255, 255, 255]) }
    });
    let mut b = Vec::new();
    image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut b), image::ImageFormat::Png).unwrap();
    wordcraft_engine::cmd::insert::base64_encode(&b)
}

/// The style set gallery fills exactly its own box and the next control starts after a gap,
/// so Colors and Fonts can't overlap the thumbnails (#638).
#[test]
fn design_style_set_gallery_stays_in_its_box() {
    let mut app = WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    let mut seen = None;
    let mut h = egui_kittest::Harness::builder().with_size(vec2(1440.0, 200.0)).build_ui(|ui| {
        ui.horizontal_top(|ui| {
            let (gallery, used) = style_set_box(&mut app, ui);
            seen = Some((gallery, used, ui.cursor().min.x));
        });
    });
    h.run_steps(2);
    drop(h);
    let (gallery, used, next_x) = seen.unwrap();
    assert!((gallery.width() - crate::previews::STYLE_SET_GALLERY_W).abs() < 0.01);
    assert!(used.right() <= gallery.right() + 0.01, "{used:?} {gallery:?}");
    assert!(next_x >= gallery.right() + 8.0 - 0.01, "{next_x} {gallery:?}");
}

/// #5043: Home › Paragraph Tools: the drop-down's entries each run their own command over the
/// selection; "in the Whole Document" entries run the same command with `scope: "all"`.
#[test]
fn paragraph_tools_menu_entries_run_their_commands() {
    use egui_kittest::kittest::Queryable;
    let a = WordApp::new(Session::new(wordcraft_doc::Document::from_text("a  b\n\nc   d")), crate::Services::default());
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(900.0, 300.0))
        .with_context_setup(|ctx| ctx.set_fonts(crate::theme::font_definitions(false, false)))
        .build_ui_state(|ui, app: &mut WordApp| super::home::home(app, ui), a);
    h.run_steps(2);
    // The accessible label is the menu button's tip, "Paragraph Tools".
    h.get_by_label("Paragraph Tools").click();
    h.run_steps(2);
    // Items carry their (empty) shortcut text in the label, so match by containment.
    for name in [
        "Split Lines into Paragraphs",
        "Add Blank Paragraphs Between",
        "Separate Paragraphs",
        "Delete Blank Paragraphs",
        "Remove Leading Spaces",
        "Remove Extra Spaces",
        "Indent Leading Spaces",
        "Indents to Leading Spaces",
        "Join Lines",
        "Delete Blank Paragraphs in the Whole Document",
        "Remove Leading Spaces in the Whole Document",
        "Remove Extra Spaces in the Whole Document",
    ] {
        assert!(!h.query_all_by_label_contains(name).collect::<Vec<_>>().is_empty(), "{name} is a named entry");
    }
    // A caret, not a selection: the whole-document entries cover both paragraphs.
    h.get_by_label_contains("Remove Extra Spaces in the Whole Document").click();
    h.run_steps(2);
    assert_eq!(h.state().session.doc.plain_text(wordcraft_doc::StoryRef::Body), "a b\n\nc d");
    // The menu closed with the click; open it again for the next entry.
    h.get_by_label("Paragraph Tools").click();
    h.run_steps(2);
    // Both entries match by containment; the plain one is first in the menu.
    h.query_all_by_label_contains("Delete Blank Paragraphs").min_by(|a, b| a.rect().min.y.total_cmp(&b.rect().min.y)).unwrap().click();
    h.run_steps(2);
    assert_eq!(h.state().session.undo_depth(), 2, "the second entry is its own undo step");
}

/// #5750: in a right-to-left interface, the Design tab's style-set gallery lays out from the
/// right: the first style set ("default") is at the right edge, the remaining thumbnails read to
/// the left, and the next controls start after a gap to the left of the gallery.
#[test]
fn design_style_set_gallery_reads_from_the_right_in_rtl() {
    crate::i18n::set_current(crate::i18n::fixture_lang("ar", "\tHome\tالرئيسية\n"));
    let mut app = WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    let mut seen = None;
    let mut h = egui_kittest::Harness::builder().with_size(vec2(1440.0, 200.0)).build_ui(|ui| {
        crate::rtl::root(ui, |ui| {
            crate::rtl::horizontal_top(ui, |ui| {
                let (gallery, used) = style_set_box(&mut app, ui);
                seen = Some((gallery, used, ui.cursor().max.x));
            });
        });
    });
    h.run_steps(2);
    let tiles: Vec<Rect> = h.ctx.viewport(|v| {
        v.prev_pass
            .widgets
            .layers()
            .flat_map(|(_, w)| w.iter())
            .filter(|w| (w.rect.width() - crate::previews::STYLE_SET_W).abs() < 0.1 && (w.rect.height() - CONTENT_H).abs() < 0.1)
            .map(|w| w.rect)
            .collect()
    });
    drop(h);
    crate::i18n::set_current(crate::i18n::Lang::EN);

    let (gallery, used, next_x) = seen.unwrap();
    assert!((gallery.width() - crate::previews::STYLE_SET_GALLERY_W).abs() < 0.01);
    assert!(used.left() >= gallery.left() - 0.01, "{used:?} {gallery:?}");
    assert!(used.right() <= gallery.right() + 0.01, "{used:?} {gallery:?}");
    assert!(next_x <= gallery.left() - 8.0 + 0.01, "{next_x} {gallery:?}");

    assert_eq!(tiles.len(), 7, "7 style set tiles");
    assert!((tiles[0].right() - gallery.right()).abs() < 0.01, "default tile at the right edge: {tiles:?} {gallery:?}");
    assert!((tiles[6].left() - gallery.left()).abs() < 0.01, "minimalist tile at the left edge: {tiles:?} {gallery:?}");
    for i in 1..tiles.len() {
        assert!(tiles[i].right() <= tiles[i - 1].left(), "tile {i} is to the left of tile {}", i - 1);
    }
}

/// #3917: an outline's Weight submenu offers Word's nine weights, each a named entry with a
/// line sample drawn at its weight; the current weight is highlighted, and choosing one sets it.
#[test]
fn weight_menu_draws_each_weight_and_applies_it() {
    use egui::accesskit::Toggled;
    use egui_kittest::kittest::{NodeT, Queryable};
    let mut a = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Lanterns")), crate::Services::default());
    a.run("select.all", json!({})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(vec2(400.0, 400.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let current = crate::wordart_menus::current_outline(app).map(|c| c.1);
            weight_menu(ui, app, "format.textEffects", current, |w| json!({"outline": {"color": "1F4E79", "width": w}}));
        },
        a,
    );
    h.run_steps(2);
    let labels = ["0.25 pt", "0.5 pt", "0.75 pt", "1 pt", "1.5 pt", "2.25 pt", "3 pt", "4.5 pt", "6 pt"];
    for label in labels {
        let node = h.get_by_label(label);
        assert_eq!(node.accesskit_node().toggled(), Some(Toggled::False), "{label} not highlighted with no outline set");
    }
    // One line sample per weight, at that weight.
    let widths: Vec<f32> = h
        .output()
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::LineSegment { stroke, .. } => Some(stroke.width),
            _ => None,
        })
        .collect();
    assert_eq!(widths, [0.25, 0.5, 0.75, 1.0, 1.5, 2.25, 3.0, 4.5, 6.0].map(|w: f32| w.max(1.0)), "samples, a pixel at least");
    let outline = |h: &egui_kittest::Harness<'_, WordApp>| crate::wordart_menus::current_outline(h.state());
    for (label, width) in [("6 pt", 6.0), ("0.25 pt", 0.25)] {
        h.get_by_label(label).click();
        h.run_steps(2);
        assert_eq!(outline(&h), Some((wordcraft_doc::Rgb::parse("1F4E79").unwrap(), width)), "{label}");
        assert_eq!(h.get_by_label(label).accesskit_node().toggled(), Some(Toggled::True), "{label} is highlighted once chosen");
        assert_eq!(h.get_by_label("1 pt").accesskit_node().toggled(), Some(Toggled::False));
    }
}

/// #3917 review: Shape Outline › Weight on a drawing canvas reads the canvas's border, so its
/// weight is highlighted and a new weight keeps the border's colour instead of turning it black.
#[test]
fn shape_outline_weight_keeps_a_canvas_borders_colour() {
    use super::shape::{selected_outline, shape_weight_menu};
    use egui::accesskit::Toggled;
    use egui_kittest::kittest::{NodeT, Queryable};
    let mut a = WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    a.run("insert.canvas", json!({})).unwrap();
    a.run("shape.outline", json!({"color": "1F4E79", "width": 1.5})).unwrap();
    let blue = wordcraft_doc::Rgb::parse("1F4E79");
    assert_eq!(selected_outline(&a.session), blue.map(|c| (c, 1.5)), "the canvas's border");
    let mut h = egui_kittest::Harness::builder().with_size(vec2(400.0, 400.0)).build_ui_state(|ui, app: &mut WordApp| shape_weight_menu(ui, app), a);
    h.run_steps(2);
    assert_eq!(h.get_by_label("1.5 pt").accesskit_node().toggled(), Some(Toggled::True), "the border's weight");
    h.get_by_label("3 pt").click();
    h.run_steps(2);
    assert_eq!(selected_outline(&h.state().session), blue.map(|c| (c, 3.0)), "a new weight keeps the border blue");
}

/// #2738: Home › Underline's drop-down: every line sample is a named entry (assistive
/// technology, tooltips) that applies its own style; Words only, None and Underline Color ›
/// Automatic do what they say.
#[test]
fn underline_menu_entries_apply_their_style() {
    use egui_kittest::kittest::Queryable;
    use wordcraft_doc::props::Underline;
    let mut a = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Lanterns")), crate::Services::default());
    a.run("select.all", json!({})).unwrap();
    // The app's real interface fonts carry the macOS shortcut symbols (⌘⇧⌥⌃); egui's
    // bare test defaults do not.
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(400.0, 700.0))
        .with_context_setup(|ctx| ctx.set_fonts(crate::theme::font_definitions(false, false)))
        .build_ui_state(|ui, app: &mut WordApp| underline_menu(ui, app), a);
    h.run_steps(2);
    let run = |h: &egui_kittest::Harness<'_, WordApp>| h.state().session.doc.para_at(&wordcraft_doc::Pos::body(0, 0)).unwrap().runs[0].props.clone();
    for (_, name) in UNDERLINE_STYLES {
        assert!(h.query_by_label(name).is_some(), "{name} is a named entry");
    }
    // Entries made with `mi` carry their shortcut text in their label (Words only: Ctrl+Shift+W).
    for (name, want) in
        [("Double", Underline::Double), ("Dot-dot-dash", Underline::DotDotDash), ("Wave", Underline::Wave), ("Words only", Underline::Words)]
    {
        h.get_by_label_contains(name).click();
        h.run_steps(2);
        assert_eq!(run(&h).underline, Some(want), "{name}");
    }
    h.get_by_label("None").click();
    h.run_steps(2);
    assert_eq!(run(&h).underline, Some(Underline::None));
    h.get_by_label("Double").click();
    h.run_steps(2);
    // The submenu opens on a click once the pointer is on it.
    let open_colors = |h: &mut egui_kittest::Harness<'_, WordApp>| {
        h.get_by_label("Underline Color").hover();
        h.run();
        h.get_by_label("Underline Color").click();
        h.run();
    };
    open_colors(&mut h);
    // Standard Colors' first swatch (C00000) sits just under its heading; swatches have no label.
    let heading = h.get_by_label("Standard Colors").rect();
    let at = egui::pos2(heading.left() + 7.0, heading.bottom() + 10.0);
    h.event(egui::Event::PointerMoved(at));
    h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() });
    h.step();
    h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() });
    h.run_steps(3);
    assert_eq!(run(&h).underline_color, wordcraft_doc::Rgb::parse("C00000"));
    assert_eq!(run(&h).underline, Some(Underline::Double), "a colour keeps the style");
    open_colors(&mut h);
    h.get_by_label_contains("Automatic").click();
    h.run_steps(2);
    assert_eq!(run(&h).underline_color, None);
    assert_eq!(run(&h).underline, Some(Underline::Double));
}

/// #658: menu buttons grey out (and don't open) while the command their menu is about is
/// disabled: the Table Layout menus outside a table; menus with no command stay on.
#[test]
fn menu_buttons_follow_their_command() {
    use crate::widgets::menu_enabled;
    let mut a = crate::WordApp::new(Session::new(wordcraft_doc::Document::from_text("Text")), crate::Services::default());
    for id in ["table.selectTable", "table.deleteTable", "table.autofit"] {
        assert!(!menu_enabled(&a, id), "{id} is off outside a table");
    }
    assert!(menu_enabled(&a, ""), "a menu without a command is always on");
    assert!(menu_enabled(&a, "insert.header"));
    a.run("insert.table", json!({"rows": 2, "cols": 2})).unwrap();
    for id in ["table.selectTable", "table.deleteTable", "table.autofit"] {
        assert!(menu_enabled(&a, id), "{id} is on inside a table");
    }
}

/// #4229: with a group selected the Group button stays on, so Ungroup in its menu can be
/// reached; with nothing selected it is off, and with two objects it offers Group.
#[test]
fn the_group_menu_stays_on_for_a_selected_group() {
    use crate::widgets::{enabled, menu_enabled};
    let mut a = crate::WordApp::new(
        Session::new(wordcraft_doc::Document::from_text(
            "one
two
three",
        )),
        crate::Services::default(),
    );
    assert!(!menu_enabled(&a, group_menu_command(&a)), "nothing selected");
    a.run("insert.shape", json!({"kind": "rectangle", "width": 80, "height": 40})).unwrap();
    a.run("arrange.bounds", json!({"page": 0, "x": 100, "y": 150})).unwrap();
    a.run("select.collapse", json!({"end": true})).unwrap();
    a.run("insert.shape", json!({"kind": "ellipse", "width": 80, "height": 40})).unwrap();
    a.run("arrange.bounds", json!({"page": 0, "x": 300, "y": 150})).unwrap();
    a.run("select.addObject", json!({"index": 0})).unwrap();
    assert_eq!(group_menu_command(&a), "arrange.group");
    assert!(menu_enabled(&a, group_menu_command(&a)), "two objects to group");
    a.run("arrange.group", json!({})).unwrap();
    assert!(!enabled(&a, "arrange.group"), "one group: nothing to group");
    assert_eq!(group_menu_command(&a), "arrange.ungroup");
    assert!(menu_enabled(&a, group_menu_command(&a)), "the menu reaches Ungroup");
    // Ungrouped, one of the objects alone keeps the menu on for Regroup.
    a.run("arrange.ungroup", json!({})).unwrap();
    a.run("select.collapse", json!({"end": true})).unwrap();
    assert!(!menu_enabled(&a, group_menu_command(&a)), "nothing selected");
    a.run("arrange.selectObject", json!({"index": 0})).unwrap();
    assert_eq!(group_menu_command(&a), "arrange.regroup");
    assert!(menu_enabled(&a, group_menu_command(&a)), "the menu reaches Regroup");
    a.run("arrange.regroup", json!({})).unwrap();
    assert_eq!(group_menu_command(&a), "arrange.ungroup", "grouped again");
}

/// #1206: Margins, Orientation, Size and Columns mark the caret section's setting, as Word
/// does. Every value differs from a new document's, so a default can't satisfy it.
#[test]
fn page_setup_menus_mark_the_current_setting() {
    use egui_kittest::kittest::{By, NodeT, Queryable};
    let mut app = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Text")), crate::Services::default());
    app.run("layout.margins", json!({"preset": "narrow"})).unwrap();
    app.run("layout.orientation", json!({"value": "landscape"})).unwrap();
    app.run("layout.size", json!({"name": "A4"})).unwrap();
    app.run("layout.columns", json!({"preset": "right"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(vec2(400.0, 1200.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            margins_items(ui, app);
            orientation_items(ui, app);
            size_menu(ui, app);
            columns_items(ui, app);
        },
        app,
    );
    h.run_steps(2);
    let checked: Vec<String> = h
        .query_all(By::new().predicate(|n| n.toggled() == Some(egui::accesskit::Toggled::True)))
        .filter_map(|n| n.accesskit_node().label())
        .collect();
    let first_words: Vec<&str> = checked.iter().filter_map(|l| l.trim_start_matches('✓').split_whitespace().next()).collect();
    assert_eq!(first_words, ["Narrow", "Landscape", "A4", "Right"], "{checked:?}");
}

/// The Language menu's built-in short list, as `language_checks` takes it.
fn short() -> Vec<(String, String)> {
    PROOFING_LANGUAGES.iter().map(|(t, n)| ((*t).to_string(), (*n).to_string())).collect()
}

/// Check marks with only `tag` checked.
fn listed_only(tag: &str) -> Vec<bool> {
    PROOFING_LANGUAGES.iter().map(|(t, _)| *t == tag).collect()
}

/// CP4.3: the menu's check marks are worked out one way (the tag, or the same proofing language
/// named alike), not by a case per language: a bare or ISO 639-2 tag checks its language, and a
/// region WordCraft proofs like another (New Zealand like the UK) doesn't check that one.
#[test]
fn language_menu_checks_by_tag_or_proofing_language() {
    for (current, tag) in [
        ("pl", "pl-PL"),
        ("pt", "pt-BR"),
        ("it", "it-IT"),
        ("hr", "hr-HR"),
        ("tr", "tr-TR"),
        ("ces", "cs-CZ"),
        ("in", "id-ID"),
        ("es", "es-ES"),
        ("en", "en-US"),
        ("RU-ru", "ru-RU"),
    ] {
        let c = language_checks(current, &short());
        assert_eq!((c.extra, c.listed), (None, listed_only(tag)), "{current}");
    }
    let c = language_checks("en-NZ", &short());
    assert_eq!(c.extra.as_deref(), Some("English (New Zealand)"));
    assert!(!c.listed.contains(&true), "English (New Zealand) doesn't check English (United Kingdom)");
    // A pack language in the list (once installed) is checked for its bare tag too.
    let mut entries = short();
    entries.push(("bg-BG".into(), "Bulgarian".into()));
    let c = language_checks("bg", &entries);
    assert_eq!((c.extra, c.listed.last().copied()), (None, Some(true)));
    // CP4.3 review: a bare pack-language tag checks the regioned row of the same pack, however
    // the packs are known (`nl` and `nl-NL` are both the `nl` pack's), and shows no second Dutch.
    entries.push(("nl-NL".into(), "Dutch".into()));
    for current in ["nl", "NL-nl"] {
        let c = language_checks(current, &entries);
        assert_eq!((c.extra, c.listed.last().copied()), (None, Some(true)), "{current}");
    }
    let c = language_checks("nl-BE", &entries);
    assert_eq!((c.extra.as_deref(), c.listed.last().copied()), (Some("Dutch (Belgium)"), Some(false)));
    assert!(super::language::same_language("sv", "sv-SE") && !super::language::same_language("sv-FI", "sv-SE"));
    // Nothing set (mixed selection): nothing checked, nothing above.
    let c = language_checks("", &entries);
    assert_eq!((c.extra, c.listed.contains(&true)), (None, false));
}

/// CP4.3 review: rows are matched by tag, never by the name shown. Serbian in Latin and in
/// Cyrillic letters of Bosnia show under the same name but are two languages, so neither checks
/// the other's row; a name that is translated or different doesn't matter to the match.
#[test]
fn rows_are_matched_by_tag_not_by_display_name() {
    use super::language::same_language;
    assert_eq!(language_name(Some("sr-Latn-BA")), language_name(Some("sr-Cyrl-BA")), "same display name");
    assert!(!same_language("sr-Latn-BA", "sr-Cyrl-BA"));
    let entries = vec![("sr-Latn-BA".to_string(), "Serbian".to_string()), ("sr-Cyrl-BA".to_string(), "Serbian".to_string())];
    assert_eq!(language_checks("sr-Cyrl-BA", &entries).listed, [false, true]);
    // A variant on an otherwise equal tag is the row without it, unless a pack or the lists name
    // the variant (Valencian is not Catalan); a language WordCraft has nothing for keeps its regions apart.
    assert!(same_language("de-DE-1996", "de-DE") && same_language("de-DE", "de-DE-1996"));
    assert!(!same_language("ca-ES-valencia", "ca-ES"));
    assert!(!same_language("xx", "xx-AA"), "xx vs xx-AA");
    assert!(same_language("xx-AA", "XX_aa"), "xx-AA vs XX_aa");
    assert_eq!(language_checks("de-DE-1996", &[("de-DE".to_string(), "German (Germany)".to_string())]).listed, [true]);
    // Two unknown languages never merge, though neither has a name but its tag.
    assert!(!same_language("xx", "yy") && !same_language("xx-AA", "yy-AA"));
    // The row's name can be anything (translated): the tag decides.
    let renamed = vec![("pl-PL".to_string(), "Polski".to_string())];
    assert_eq!(language_checks("pl", &renamed).listed, [true]);
    assert_eq!(language_checks("PL_pl", &renamed).listed, [true]);
    assert_eq!(language_checks("pt", &[("pt-PT".to_string(), "Portuguese (Brazil)".to_string())]).listed, [false]);
}

/// CP4.3 review: a name built from a language and a region (`Swedish (Finland)`) has no catalog row
/// of its own, so the language, the region and the `{language} ({region})` template are looked up
/// separately and joined. English stays as `language_name` builds it.
#[test]
fn a_language_and_region_name_is_translated_in_parts() {
    use super::language::display_name_with;
    let fake = |s: &str| -> String {
        match s {
            "Swedish" => "X".into(),
            "Finland" => "Y".into(),
            "{language} ({region})" => "{language} \u{2013} {region}".into(),
            other => other.to_string(),
        }
    };
    assert_eq!(display_name_with(Some("sv-FI"), &fake), "X \u{2013} Y");
    // A whole name is looked up as it is; the template isn't used for it.
    assert_eq!(display_name_with(Some("sv-SE"), &fake), "X");
    // Without a catalogue (English) the name is byte-identical to the English name.
    for tag in ["sv-FI", "es-CU", "fr-CA", "de-CH", "pt-AO", "en-SG", "sr-Latn-BA", "pl-PL", "nl", "xx-YY", "xx", "ca-valencia"] {
        assert_eq!(super::language::display_name(Some(tag)), language_name(Some(tag)), "{tag}");
    }
    assert_eq!(language_name(Some("sv-FI")), "Swedish (Finland)");
    // Matching never uses a translated name: Finnish Swedish and Swedish of Sweden stay two rows.
    assert!(!super::language::same_language("sv-FI", "sv-SE"));
}

/// #860 review: a tag the language list doesn't have shows by language and region, not as
/// the tag; Portuguese (Angola) isn't Brazil's, and no name shows twice in the menu.
#[test]
fn other_regions_show_by_name_once() {
    assert_eq!(language_name(Some("fr-CA")), "French (Canada)");
    assert_eq!(language_name(Some("en-AU")), "English (Australia)");
    assert_eq!(language_name(Some("de_AT")), "German (Austria)");
    assert_eq!(language_name(Some("pt-AO")), "Portuguese (Angola)");
    assert_eq!(language_name(Some("sr-Latn-BA")), "Serbian (Bosnia and Herzegovina)");
    assert_eq!(language_name(Some("en-ZZ")), "English (ZZ)");
    assert_eq!(language_name(Some("xx-YY")), "xx-YY");
    for tag in ["fr-CA", "pt-AO", "en-SG"] {
        let c = language_checks(tag, &short());
        let name = c.extra.expect("shown above the list");
        assert!(!PROOFING_LANGUAGES.iter().any(|(_, n)| *n == name), "{name} is listed once");
        assert!(!c.listed.contains(&true), "{tag}: nothing in the list checked");
    }
    // A tag named like a list entry checks that entry instead of showing it again.
    let c = language_checks("PT-br-x-test", &short());
    assert_eq!(c.extra, None);
    assert_eq!(c.listed, listed_only("pt-BR"));
}

/// The Englishes WordCraft proofs differently are in the menu, checked by their tags, and
/// every English region has a name (#1281, #1045).
#[test]
fn english_dialects_are_in_the_language_menu() {
    for (tag, name) in
        [("en-US", "English (United States)"), ("en-GB", "English (United Kingdom)"), ("en-AU", "English (Australia)"), ("en-CA", "English (Canada)")]
    {
        assert!(PROOFING_LANGUAGES.contains(&(tag, name)), "{tag}");
        assert_eq!(language_name(Some(tag)), name);
        let c = language_checks(&tag.to_ascii_lowercase(), &short());
        assert_eq!((c.extra, c.listed), (None, listed_only(tag)), "{tag}");
    }
    for (tag, name) in
        [("en-NZ", "English (New Zealand)"), ("en-IE", "English (Ireland)"), ("en-ZA", "English (South Africa)"), ("en-IN", "English (India)")]
    {
        assert!(crate::dialogs_layout::LANGUAGES.contains(&(tag, name)), "{tag}");
        assert_eq!(language_name(Some(tag)), name);
    }
    assert_eq!(language_name(Some("en-SG")), "English (Singapore)");
}

#[test]
fn indonesian_has_a_name_in_the_language_menu() {
    assert!(PROOFING_LANGUAGES.contains(&("id-ID", "Indonesian")));
    for tag in ["id", "id-ID", "ID-id", "ind", "in"] {
        assert_eq!(language_name(Some(tag)), "Indonesian", "{tag}");
    }
}

/// #3360, #3553: the Spanishes WordCraft proofs are in the menu, checked by their tags; other
/// Spanish regions show by name, and a bare `es` is Spain's.
#[test]
fn spanish_varieties_are_in_the_language_menu() {
    for (tag, name) in
        [("es-ES", "Spanish (Spain)"), ("es-MX", "Spanish (Mexico)"), ("es-419", "Spanish (Latin America)"), ("es-UY", "Spanish (Uruguay)")]
    {
        assert!(PROOFING_LANGUAGES.contains(&(tag, name)), "{tag}");
        assert!(crate::dialogs_layout::LANGUAGES.contains(&(tag, name)), "{tag}");
        assert_eq!(language_name(Some(tag)), name);
        let c = language_checks(&tag.to_ascii_lowercase(), &short());
        assert_eq!((c.extra, c.listed), (None, listed_only(tag)), "{tag}");
    }
    assert_eq!(language_name(Some("es")), "Spanish (Spain)");
    assert_eq!(language_name(Some("es-AR")), "Spanish (Argentina)");
    let c = language_checks("es-AR", &short());
    assert_eq!(c.extra.as_deref(), Some("Spanish (Argentina)"));
    assert!(!c.listed.contains(&true));
}

#[test]
fn czech_has_a_name_in_the_language_menu() {
    assert!(PROOFING_LANGUAGES.contains(&("cs-CZ", "Czech")));
    for tag in ["cs", "cs-CZ", "CS-cz", "ces", "CZE"] {
        assert_eq!(language_name(Some(tag)), "Czech", "{tag}");
    }
}

#[test]
fn portuguese_has_a_name_in_the_language_menu() {
    assert!(PROOFING_LANGUAGES.iter().any(|(t, _)| *t == "pt-BR"));
    assert_eq!(language_name(Some("pt-BR")), "Portuguese (Brazil)");
    assert_eq!(language_name(Some("pt")), "Portuguese (Brazil)");
    assert_eq!(language_name(Some("PT-BR".to_string().as_str())), "Portuguese (Brazil)");
}

#[test]
fn turkish_has_a_name_in_the_language_menu() {
    assert!(PROOFING_LANGUAGES.iter().any(|(t, _)| *t == "tr-TR"));
    assert_eq!(language_name(Some("tr-TR")), "Turkish");
    assert_eq!(language_name(Some("tr")), "Turkish");
    assert_eq!(language_name(Some("TR-TR")), "Turkish");
}

#[test]
fn picture_format_tab_appears_when_picture_selected() {
    let mut s = Session::new(wordcraft_doc::Document::new());
    assert!(!has_picture_selected(&s));
    assert!(!contextual_tabs(&s).contains(&"Picture Format"));
    s.run("insert.picture", &json!({"data": png_data()})).unwrap();
    assert!(has_picture_selected(&s));
    assert!(contextual_tabs(&s).contains(&"Picture Format"));
    s.run("select.collapse", &json!({"end": true})).unwrap();
    s.run("text.insert", &json!({"text": "x"})).unwrap();
    assert!(!has_picture_selected(&s));
}

#[test]
fn shape_format_tab_appears_when_shape_selected() {
    let mut s = Session::new(wordcraft_doc::Document::new());
    s.run("insert.shape", &json!({"kind": "rectangle"})).unwrap();
    assert!(contextual_tabs(&s).contains(&"Shape Format"));
    assert!(!contextual_tabs(&s).contains(&"Picture Format"));
    s.run("select.collapse", &json!({"end": true})).unwrap();
    s.run("text.insert", &json!({"text": "x"})).unwrap();
    assert!(!contextual_tabs(&s).contains(&"Shape Format"));
}

#[test]
fn page_setup_launcher_opens_the_dialog() {
    // A group launcher runs its command with no parameters (#471).
    let mut app = crate::WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    app.run("layout.pageSetup", json!({})).unwrap();
    assert!(matches!(app.dialog, Some(crate::dialogs::Dialog::PageSetup { .. })));
    // `ui.dialog` needs a dialog name, so it can't be a launcher.
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let ribbon: String = crate::rust_sources(&src)
        .iter()
        .filter(|p| **p == src.join("ribbon.rs") || p.starts_with(src.join("ribbon")))
        .map(|p| std::fs::read_to_string(p).unwrap())
        .collect();
    let launchers: Vec<&str> =
        ribbon.split("group(ui, \"").filter_map(|g| g.split_once('"')?.1.strip_prefix(", Some(\"")?.split('"').next()).collect();
    assert!(launchers.contains(&"layout.pageSetup"), "{launchers:?}");
    assert!(!launchers.contains(&"ui.dialog"), "{launchers:?}");
}

#[test]
fn smart_art_picker_inserts_and_design_tab_follows_the_selection() {
    let mut app = crate::WordApp::new(Session::new(wordcraft_doc::Document::new()), Default::default());
    // Insert › Diagram without a layout opens the picker.
    let _ = app.run("insert.smartArt", json!({}));
    assert_eq!(app.dialog.as_ref().map(crate::dialogs::Dialog::name), Some("insertSmartArt"));
    app.dialog = None;
    app.run("insert.smartArt", json!({"layout": "cycle"})).unwrap();
    assert!(contextual_tabs(&app.session).contains(&"SmartArt Design"));
    app.run("ui.tab", json!({"tab": "SmartArt Design"})).unwrap();
    assert_eq!(app.ui.tab, "SmartArt Design");
    assert_eq!(crate::i18n::tr(crate::i18n::Lang::EN, &app.ui.tab), "Diagram Design");
    app.run("smartArt.textPane", json!({})).unwrap();
    assert!(app.session.view.smart_art_pane);
    app.session.run("select.collapse", &json!({"end": true})).unwrap();
    app.session.run("text.insert", &json!({"text": "x"})).unwrap();
    assert!(!contextual_tabs(&app.session).contains(&"SmartArt Design"));
}

#[test]
fn chart_design_tab_appears_when_chart_selected_and_buttons_open_dialogs() {
    let mut app = crate::WordApp::new(Session::new(wordcraft_doc::Document::new()), Default::default());
    // Insert › Chart without a type opens the gallery; choosing inserts.
    let _ = app.run("insert.chart", json!({}));
    assert_eq!(app.dialog.as_ref().map(crate::dialogs::Dialog::name), Some("insertChart"));
    app.dialog = None;
    app.run("insert.chart", json!({"type": "doughnut"})).unwrap();
    assert!(contextual_tabs(&app.session).contains(&"Chart Design"));
    let _ = app.run("chart.editData", json!({}));
    assert_eq!(app.dialog.as_ref().map(crate::dialogs::Dialog::name), Some("chartData"));
    let _ = app.run("chart.type", json!({}));
    assert_eq!(app.dialog.as_ref().map(crate::dialogs::Dialog::name), Some("changeChartType"));
    app.session.run("select.collapse", &json!({"end": true})).unwrap();
    app.session.run("text.insert", &json!({"text": "x"})).unwrap();
    assert!(!contextual_tabs(&app.session).contains(&"Chart Design"));
}

/// No group's content runs into its label: View › Show stacked four check boxes in a column
/// made for three, so "Hide White Space" was drawn under "Show". Every tab, every language.
#[test]
fn ribbon_groups_fit_above_their_labels() {
    let app = WordApp::new(Session::new(wordcraft_engine::sample::sample_document()), crate::Services::default());
    // Wide enough that no tab hides groups behind its scroll arrows.
    let mut h = egui_kittest::Harness::builder().with_size(vec2(2560.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    );
    let mut tall = Vec::new();
    for lang in crate::i18n::Lang::all() {
        h.state_mut().run("ui.language", json!({"value": lang.code()})).unwrap();
        for tab in TABS.iter().filter(|t| **t != "File") {
            h.state_mut().run("ui.tab", json!({"tab": tab})).unwrap();
            h.run_steps(2);
            crate::widgets::TALL_GROUPS.with(|g| g.borrow_mut().clear());
            h.run_steps(1);
            let found = crate::widgets::TALL_GROUPS.with(|g| g.take());
            tall.extend(found.into_iter().map(|g| format!("{} {tab} › {g}", lang.code())));
        }
    }
    tall.sort();
    tall.dedup();
    assert!(tall.is_empty(), "groups taller than the ribbon: {tall:#?}");
}

/// Collapsing and restoring the ribbon from its tabs, as in Word for Mac: a double-click on a
/// tab collapses it, a single click on any tab but File brings it back and keeps it open, and a
/// double-click on a tab of a collapsed ribbon leaves it collapsed (the first click opens it,
/// the double-click closes it again). File opens the Backstage and leaves the ribbon collapsed.
#[test]
fn tab_clicks_collapse_and_restore_the_ribbon() {
    use egui_kittest::kittest::{NodeT, Queryable};
    // The tab on the strip: the topmost node with its label (a group or command lower down
    // can share it).
    fn strip_tab<'t>(h: &'t egui_kittest::Harness<'_, WordApp>, tab: &'t str) -> egui_kittest::Node<'t> {
        h.query_all_by_label(tl!(tab)).min_by(|a, b| a.rect().top().total_cmp(&b.rect().top())).unwrap()
    }
    let app = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Text")), crate::Services::default());
    // 1/60 s frames: a double-click is two clicks within 0.3 s, and the default 0.25 s step
    // would let a frame or two run the clicks apart.
    let mut h = egui_kittest::Harness::builder().with_size(vec2(1280.0, 900.0)).with_step_dt(1.0 / 60.0).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    );
    // Half a second between gestures, so one never extends the last into a double-click.
    let settle = |h: &mut egui_kittest::Harness<WordApp>| h.run_steps(30);
    let click = |h: &mut egui_kittest::Harness<WordApp>, tab: &str, times: usize| {
        let node = strip_tab(h, tab);
        for _ in 0..times {
            node.click();
        }
        settle(h);
    };
    // egui reports a tab's active state to accessibility as `toggled`.
    let selected =
        |h: &egui_kittest::Harness<WordApp>, tab: &str| strip_tab(h, tab).accesskit_node().toggled().map(|t| t == egui::accesskit::Toggled::True);
    settle(&mut h);
    assert!(!h.state().ui.ribbon_collapsed);
    assert_eq!(selected(&h, "Home"), Some(true), "the active tab is selected while the ribbon is shown");

    click(&mut h, "Home", 2);
    assert!(h.state().ui.ribbon_collapsed, "a double-click on a tab collapses the ribbon");
    assert_eq!(selected(&h, "Home"), Some(false), "no tab is active while the ribbon is minimized");

    click(&mut h, "Insert", 1);
    assert_eq!(h.state().ui.tab, "Insert");
    assert!(!h.state().ui.ribbon_collapsed, "one click on a tab shows the ribbon and keeps it open");
    assert_eq!(selected(&h, "Insert"), Some(true), "the clicked tab is active again");
    assert_eq!(selected(&h, "Home"), Some(false));

    click(&mut h, "Layout", 2);
    assert!(h.state().ui.ribbon_collapsed, "a double-click on an expanded ribbon's tab collapses it");
    assert_eq!(h.state().ui.tab, "Layout");
    // Starting collapsed: the first click opens the ribbon and the double-click closes it again.
    click(&mut h, "Layout", 2);
    assert!(h.state().ui.ribbon_collapsed, "a double-click on a collapsed ribbon's tab leaves it minimized");
    assert_eq!(selected(&h, "Layout"), Some(false), "and no tab is active");
    assert_eq!(h.state().ui.tab, "Layout");

    click(&mut h, "File", 1);
    assert!(h.state().ui.backstage, "File opens the Backstage");
    assert!(h.state().ui.ribbon_collapsed, "and leaves the ribbon collapsed");
}

/// #897: the tabs that didn't fit were drawn under Comments / Editing / Share, so at 1280 pt
/// in Polish the table tabs were out of reach. They stay on the strip and a click opens them.
#[test]
fn table_tabs_stay_clickable_when_the_tab_strip_overflows() {
    if !crate::i18n::catalogs_embedded() {
        return;
    }
    use egui_kittest::kittest::Queryable;
    let mut app = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Text")), crate::Services::default());
    app.run("insert.table", json!({"rows": 3, "cols": 3})).unwrap();
    app.run("ui.language", json!({"value": "pl"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(vec2(1280.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    );
    h.run_steps(3);
    let buttons = [tl!("Comments"), tl!("Editing")].map(|b| h.get_by_label(b).rect());
    for tab in ["Table Design", "Table Layout"] {
        let r = h.get_by_label(tl!(tab)).rect();
        assert!(r.right() <= 1280.0 && buttons.iter().all(|b| !b.intersects(r)), "{tab} {r:?} under {buttons:?}");
        h.get_by_label(tl!(tab)).click();
        h.run_steps(2);
        assert_eq!(h.state().ui.tab, tab);
    }
}

/// #2026: at every width and in the longest languages no tab is drawn over Comments /
/// Editing / Share, the tabs stay inside the window, and the buttons keep their room.
#[test]
fn tab_strip_never_overlaps_the_right_buttons() {
    if !crate::i18n::catalogs_embedded() {
        return;
    }
    use egui_kittest::kittest::Queryable;
    for lang in ["en", "pl", "de"] {
        for width in [300.0, 420.0, 520.0, 640.0, 765.0, 1280.0] {
            let mut app = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Text")), crate::Services::default());
            app.run("insert.table", json!({"rows": 3, "cols": 3})).unwrap();
            app.run("ui.language", json!({"value": lang})).unwrap();
            app.run("ui.tab", json!({"tab": "Table Layout"})).unwrap();
            let mut h = egui_kittest::Harness::builder().with_size(vec2(width, 600.0)).build_ui_state(
                |ui, app: &mut WordApp| {
                    let ctx = ui.ctx().clone();
                    app.logic(&ctx);
                    app.ui(ui);
                },
                app,
            );
            h.run_steps(3);
            let buttons: Vec<Rect> =
                [tl!("Comments"), tl!("Editing"), tl!("Share")].iter().filter_map(|b| h.query_by_label(b).map(|n| n.rect())).collect();
            assert_eq!(buttons.len(), 3, "{lang} {width}: the three buttons are on the strip");
            assert!(buttons.iter().all(|b| b.right() <= width + 0.5 && b.left() >= 0.0), "{lang} {width}: buttons inside {buttons:?}");
            for tab in crate::ribbon::TABS.iter().copied().chain(["Table Design", "Table Layout"]) {
                // A group folded into a button can share the tab's name (Draw): only the node on
                // the strip is the tab.
                let Some(r) = h.query_all_by_label(tl!(tab)).map(|n| n.rect()).find(|r| r.top() <= 40.0) else { continue };
                assert!(r.right() <= width + 0.5, "{lang} {width}: {tab} {r:?} past the window");
                assert!(buttons.iter().all(|b| !b.intersects(r)), "{lang} {width}: {tab} {r:?} under {buttons:?}");
            }
            assert!(h.query_by_label(tl!("File")).is_some(), "{lang} {width}: File stays on the strip");
        }
    }
}

#[test]
fn plan_strip_gives_way_in_order() {
    let spec = |text_w, file, active, contextual| TabSpec { text_w, file, active, contextual };
    let tabs = [spec(20.0, true, false, false), spec(30.0, false, true, false), spec(30.0, false, false, false), spec(40.0, false, false, true)];
    let buttons = [200.0, 150.0, 60.0];
    // Plenty of room: nothing gives way.
    let p = plan_strip(&tabs, buttons, 600.0, 26.0);
    assert_eq!((p.pad, p.buttons, p.fits.iter().all(|f| *f)), (18.0, 0, true));
    // Tighter: the padding goes first, then the Comments / Editing labels, then Share's.
    let p = plan_strip(&tabs, buttons, 380.0, 26.0);
    assert_eq!((p.pad, p.buttons), (10.0, 0));
    let p = plan_strip(&tabs, buttons, 330.0, 26.0);
    assert_eq!((p.pad, p.buttons), (10.0, 1));
    let p = plan_strip(&tabs, buttons, 240.0, 26.0);
    assert_eq!((p.pad, p.buttons), (10.0, 2));
    // Then the plain tab goes into »; File, the active and the contextual tab stay.
    let p = plan_strip(&tabs, buttons, 215.0, 26.0);
    assert_eq!(p.fits, [true, true, false, true]);
    // Then the labels of the active and contextual tabs are cut down.
    let p = plan_strip(&tabs, buttons, 208.0, 26.0);
    assert_eq!(p.fits, [true, true, false, true]);
    assert!(p.widths[3] < 52.0 && p.widths[3] >= MIN_TAB_W - 0.01, "{:?}", p.widths);
    // No room for that either: the contextual one goes into », the active one last.
    let p = plan_strip(&tabs, buttons, 190.0, 26.0);
    assert_eq!(p.fits, [true, true, false, false]);
    let p = plan_strip(&tabs, buttons, 140.0, 26.0);
    assert_eq!(p.fits, [true, false, false, false]);
    // The buttons' room is never taken, and hostile numbers don't panic.
    for avail in [0.0, -5.0, f32::NAN, f32::INFINITY] {
        let _ = plan_strip(&tabs, buttons, avail, 26.0);
    }
    let _ = plan_strip(&[], buttons, 100.0, 26.0);
    let _ = plan_strip(&[spec(f32::NAN, false, true, false)], [f32::NAN; 3], 100.0, f32::NAN);
}

/// #1110: the strip's drawn buttons have names for screen readers: Share, and the "»" that
/// holds the tabs that don't fit ("More tabs", not a glyph).
#[test]
fn the_tab_strip_buttons_have_names() {
    use egui_kittest::kittest::Queryable;
    let app = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Text")), crate::Services::default());
    let mut h = egui_kittest::Harness::builder().with_size(vec2(760.0, 700.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    );
    h.run_steps(3);
    h.get_by_role_and_label(egui::accesskit::Role::Button, tl!("Share"));
    let more = h.get_by_role_and_label(egui::accesskit::Role::Button, tl!("More tabs"));
    more.click();
    h.run_steps(2);
    // The menu lists a tab that didn't fit (View is among the last on a narrow strip).
    assert!(h.query_by_label(tl!("View")).is_some(), "the » menu lists the tabs left out");
}

#[test]
fn fit_tabs_keeps_the_kept_tabs_and_drops_from_the_end() {
    let tabs = [(40.0, true), (50.0, false), (50.0, false), (50.0, false), (60.0, true)];
    assert_eq!(fit_tabs(&tabs, 250.0, 20.0), [true; 5]);
    // 250 doesn't fit 240 with room for »: the last plain tabs give way, the kept ones stay.
    assert_eq!(fit_tabs(&tabs, 240.0, 20.0), [true, true, true, false, true]);
    // 200 would fit 210, but not with the » button too.
    assert_eq!(fit_tabs(&tabs, 210.0, 20.0), [true, true, false, false, true]);
    assert_eq!(fit_tabs(&tabs, 150.0, 20.0), [true, false, false, false, true]);
    // Nothing but the kept tabs fits: they stay anyway.
    assert_eq!(fit_tabs(&tabs, 10.0, 20.0), [true, false, false, false, true]);
    // Hostile numbers don't panic.
    let _ = fit_tabs(&[(f32::NAN, false), (f32::INFINITY, false)], f32::NAN, 20.0);
}

/// #860: Review › Language (and the status bar) reach every proofing language, not just the
/// short list: Set Proofing Language… opens the Language dialog (French, Set As Default),
/// Language Preferences… opens Options › Language, and French text shows by name, checked.
#[test]
fn language_menu_reaches_every_language() {
    use egui_kittest::kittest::{By, NodeT, Queryable};
    let item = |label: &'static str| By::new().label_contains(label);
    let app = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Bonjour")), crate::Services::default());
    let mut h = egui_kittest::Harness::builder().with_size(vec2(400.0, 600.0)).build_ui_state(|ui, app: &mut WordApp| language_menu(ui, app), app);
    h.run();
    assert!(h.query(item("French (France)")).is_none(), "the short list only, on an English document");
    assert!(!h.get(item("Set Proofing Language…")).accesskit_node().is_disabled(), "never greyed out on a fresh document");
    assert!(!h.get(item("English (United States)")).accesskit_node().is_disabled());
    h.get(item("Set Proofing Language…")).click();
    h.run();
    assert_eq!(h.state().dialog.as_ref().map(crate::dialogs::Dialog::name), Some("language"));
    h.state_mut().dialog = None;
    // French for the whole document: the menu and the status bar name it.
    h.state_mut().run("review.language", json!({"lang": "fr-FR", "default": true})).unwrap();
    h.run();
    assert_eq!(caret_language(h.state()), "French (France)");
    assert!(h.query(item("French (France)")).is_some(), "the current language is listed (only while it is the current one)");
    h.get(item("Language Preferences…")).click();
    h.run();
    assert!(h.state().ui.backstage, "File › Options opened");
    assert_eq!(h.state().ui.options_pane, "language");
    assert_eq!(language_name(Some("de-DE")), "German (Germany)");
}

/// #1281: every short-list entry (the four Englishes, Indonesian…) is picked in the menu:
/// clicking it sets the selection's proofing language, and the entry is then the checked one.
#[test]
fn every_proofing_language_is_picked_from_the_language_menu() {
    use egui_kittest::kittest::{By, NodeT, Queryable};
    let mut app = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Colour")), crate::Services::default());
    app.run("select.all", json!({})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(vec2(400.0, 600.0)).build_ui_state(|ui, app: &mut WordApp| language_menu(ui, app), app);
    h.run();
    for (tag, name) in PROOFING_LANGUAGES {
        h.get(By::new().label_contains(name)).click();
        h.run();
        let st = h.state_mut().session.run("format.state", &json!({})).unwrap();
        assert_eq!(st.get("lang").and_then(Value::as_str), Some(tag), "{name}");
        for (_, other) in PROOFING_LANGUAGES {
            let ticked = h.get(By::new().label_contains(other)).accesskit_node().toggled();
            assert_eq!(ticked == Some(egui::accesskit::Toggled::True), other == name, "{name}: {other} ticked {ticked:?}");
        }
    }
}

#[test]
fn resolve_tab_falls_back_when_contextual_tab_expires() {
    let all = ["Home", "Table Design", "Picture Format"];
    assert_eq!(resolve_tab("Picture Format", &all), "Picture Format");
    assert_eq!(resolve_tab("Picture Format", &["Home"]), "Home");
    assert_eq!(resolve_tab("Table Design", &["Home"]), "Home");
    assert_eq!(resolve_tab("Home", &["Home"]), "Home");
}

/// #9422: an ordinary text range holding a shape and then a picture shows Picture Format, with
/// Picture Border on and the one-picture commands (Change Picture, Crop) left out.
#[test]
fn picture_format_offers_border_for_a_shape_first_text_range() {
    use egui_kittest::kittest::{By, NodeT, Queryable};
    use wordcraft_doc::Pos;

    let mut app = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Lead ")), crate::Services::default());
    app.run("caret.docEnd", json!({})).unwrap();
    app.run("insert.shape", json!({"kind": "rectangle"})).unwrap();
    app.run("caret.docEnd", json!({})).unwrap();
    app.run("insert.picture", json!({"data": png_data()})).unwrap();
    app.run("caret.docEnd", json!({})).unwrap();
    app.run("text.insert", json!({"text": " tail"})).unwrap();
    let focus = app.session.doc.end_of(wordcraft_doc::StoryRef::Body);
    app.run("select.range", json!({"anchor": Pos::body(0, 0), "focus": focus})).unwrap();

    assert!(app.session.also_selected.is_empty());
    let tabs = contextual_tabs(&app.session);
    assert!(tabs.contains(&"Picture Format") && tabs.contains(&"Shape Format"), "{tabs:?}");
    let mut h = egui_kittest::Harness::builder()
        .with_size(egui::vec2(2000.0, 700.0))
        .build_ui_state(|ui, app: &mut crate::WordApp| super::picture::picture_format(app, ui), app);
    h.run();
    assert!(!h.get(By::new().label("Picture border")).accesskit_node().is_disabled());
    assert!(h.query(By::new().label_contains("Change")).is_none());
    assert!(h.query(By::new().label_contains("Crop")).is_none());
    h.get(By::new().label("Picture border")).click();
    h.run_steps(2);
    assert!(h.query(By::new().label_contains("Thin")).is_some(), "the Picture Border menu can be opened");
}

/// #2573, #1901: Picture Format › Size's width shows the interface unit and takes a size typed
/// in pixels. It applies once typed (Enter), not while typing, keeping the picture's proportions, as one
/// undo step.
#[test]
fn picture_width_typed_in_pixels_keeps_the_proportions() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    let mut a = crate::WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    a.run("file.options", json!({"units": "centimeters"})).unwrap();
    a.run("insert.picture", json!({"data": png_data()})).unwrap();
    a.run("ui.tab", json!({"tab": "Picture Format"})).unwrap();
    let size = |a: &crate::WordApp| wordcraft_engine::cmd::objects::selected(&a.session).and_then(|(_, o)| o.frame().map(|(w, h, _)| (w, h)));
    assert_eq!(size(&a), Some((15.0, 7.5)), "20×10 px at 96 ppi");
    // Wide enough for the whole tab: the Size group is its last.
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(2560.0, 900.0)).build_ui_state(
        |ui, app: &mut crate::WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(4);
    let shown = h.get_by_role_and_label(Role::SpinButton, "W:").value().unwrap_or_default();
    assert!(shown.ends_with(" cm"), "the interface unit: {shown:?}");
    h.get_by_role_and_label(Role::SpinButton, "W:").click();
    h.run_steps(2);
    // Editing, the field is still a spin button, now showing the bare number to type over.
    let editing = h.get_by_role_and_label(Role::SpinButton, "W:");
    assert!(editing.is_focused() && editing.value().is_some_and(|v| !v.ends_with(" cm")), "a click starts typing");
    editing.type_text("300 px");
    h.run_steps(2);
    assert_eq!(size(h.state()), Some((15.0, 7.5)), "nothing applies while typing");
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    let (w, ht) = size(h.state()).unwrap();
    assert!((w - 225.0).abs() < 0.01 && (ht - 112.5).abs() < 0.01, "300 px = 225 pt, the height follows: {w}×{ht}");
    h.state_mut().run("edit.undo", json!({})).unwrap();
    assert_eq!(size(h.state()), Some((15.0, 7.5)), "one undo step");
    // Esc throws a typed size away.
    h.get_by_role_and_label(Role::SpinButton, "W:").click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::SpinButton, "W:").type_text("500 px");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert_eq!(size(h.state()), Some((15.0, 7.5)), "Esc cancels the typing");
}

/// #4196: Shape Format › Size shows the interface unit, in every unit, and takes a size typed in
/// any unit once typed (Enter, Tab), each side on its own, as one undo step; Esc throws it away.
/// A field focused and left without typing changes nothing, in Picture Format too, where the
/// size it shows is rounded.
#[test]
fn shape_size_fields_use_the_interface_unit() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    let size = |a: &crate::WordApp| wordcraft_engine::cmd::objects::selected(&a.session).and_then(|(_, o)| o.frame().map(|(w, h, _)| (w, h)));
    let harness = |units: &str, picture: Option<&str>, wh: Option<(f32, f32)>| {
        let mut a = crate::WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
        a.run("file.options", json!({"units": units})).unwrap();
        if let Some(data) = picture {
            a.run("insert.picture", json!({"data": data})).unwrap();
        } else {
            a.run("insert.shape", json!({"kind": "rectangle"})).unwrap();
        }
        if let Some((w, h)) = wh {
            a.run("picture.size", json!({"width": w, "height": h, "lockAspect": false})).unwrap();
        }
        a.run("ui.tab", json!({"tab": if picture.is_some() { "Picture Format" } else { "Shape Format" }})).unwrap();
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(2560.0, 900.0)).build_ui_state(
            |ui, app: &mut crate::WordApp| {
                let ctx = ui.ctx().clone();
                app.logic(&ctx);
                app.ui(ui);
            },
            a,
        );
        h.run_steps(4);
        h
    };
    for (units, suffix) in [("centimeters", " cm"), ("inches", "\""), ("millimeters", " mm"), ("points", " pt"), ("picas", " pi")] {
        let h = harness(units, None, None);
        for side in ["W:", "H:"] {
            let shown = h.get_by_role_and_label(Role::SpinButton, side).value().unwrap_or_default();
            assert!(shown.ends_with(suffix), "{units}, {side} {shown:?}");
        }
    }
    // Sizes the fields show rounded: 100×50 pt is 1.39"×0.69", a 3000×1 pt line's height
    // shows 0.01" (below the fields' 1 pt), a 20×10 px picture is 0.21"×0.1".
    for units in ["inches", "centimeters", "picas"] {
        for (picture, wh) in [(false, Some((100.0, 50.0))), (false, Some((3000.0, 1.0))), (true, None)] {
            let mut h = harness(units, picture.then(png_data).as_deref(), wh);
            let (before, undo) = (size(h.state()), h.state().session.undo_depth());
            assert!(wh.is_none() || before == wh, "showing the tab changes nothing: {before:?}");
            for (side, key) in [("W:", egui::Key::Enter), ("H:", egui::Key::Tab)] {
                h.get_by_role_and_label(Role::SpinButton, side).click();
                h.run_steps(2);
                h.key_press(key);
                h.run_steps(3);
            }
            let after = (size(h.state()), h.state().session.undo_depth());
            assert_eq!(after, (before, undo), "{units}, picture {picture}, {wh:?}: left without typing");
        }
    }
    let mut h = harness("centimeters", None, None);
    let (w0, h0) = size(h.state()).unwrap();
    let undo = h.state().session.undo_depth();
    for (side, typed, key, want) in [("W:", "3 cm", egui::Key::Enter, (85.04, h0)), ("H:", "300 px", egui::Key::Tab, (85.04, 225.0))] {
        let before = size(h.state());
        h.get_by_role_and_label(Role::SpinButton, side).click();
        h.run_steps(2);
        h.get_by_role_and_label(Role::SpinButton, side).type_text(typed);
        h.run_steps(2);
        assert_eq!(size(h.state()), before, "{side}: nothing applies while typing");
        h.key_press(key);
        h.run_steps(2);
        let (w, ht) = size(h.state()).unwrap();
        assert!((w - want.0).abs() < 0.01 && (ht - want.1).abs() < 0.01, "{side} {typed}: {w}×{ht}, want {want:?}");
    }
    assert_eq!(h.state().session.undo_depth(), undo + 2, "one undo step a side");
    h.state_mut().run("edit.undo", json!({})).unwrap();
    h.state_mut().run("edit.undo", json!({})).unwrap();
    assert_eq!(size(h.state()), Some((w0, h0)));
    h.run_steps(2);
    h.get_by_role_and_label(Role::SpinButton, "W:").click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::SpinButton, "W:").type_text("10 cm");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert_eq!(size(h.state()), Some((w0, h0)), "Esc cancels the typing");
    // A size typed at the range's bound applies although the field shows that bound: a 1×1 px
    // picture (0.75 pt, below the fields' 1 pt) typed to 1 pt.
    let img = image::RgbaImage::from_pixel(1, 1, image::Rgba([0, 0, 0, 255]));
    let mut png = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let mut h = harness("points", Some(&wordcraft_engine::cmd::insert::base64_encode(&png)), None);
    assert_eq!(size(h.state()), Some((0.75, 0.75)));
    h.get_by_role_and_label(Role::SpinButton, "W:").click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::SpinButton, "W:").type_text("1");
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    assert_eq!(size(h.state()), Some((1.0, 1.0)), "1 pt typed at the bound");
    // A character and Enter in one frame (a slow frame, a paste and Enter) still apply.
    h.get_by_role_and_label(Role::SpinButton, "H:").click();
    h.run_steps(2);
    let enter = egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
    h.input_mut().events.extend([egui::Event::Text("2".into()), enter]);
    h.step();
    h.run_steps(2);
    assert_eq!(size(h.state()), Some((2.0, 2.0)), "typed and confirmed in one frame");
}

/// #2573 review: showing Picture Format never resizes a picture whose size is outside the
/// fields' range (a 1×1 px spacer is 0.75 pt): egui clamps such a value by default and reports
/// it as a change.
#[test]
fn picture_format_leaves_a_tiny_picture_alone() {
    let mut a = crate::WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    let img = image::RgbaImage::from_pixel(1, 1, image::Rgba([0, 0, 0, 255]));
    let mut png = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    a.run("insert.picture", json!({"data": wordcraft_engine::cmd::insert::base64_encode(&png)})).unwrap();
    a.run("ui.tab", json!({"tab": "Picture Format"})).unwrap();
    let size = |a: &crate::WordApp| wordcraft_engine::cmd::objects::selected(&a.session).and_then(|(_, o)| o.frame().map(|(w, h, _)| (w, h)));
    assert_eq!(size(&a), Some((0.75, 0.75)));
    let undo = a.session.undo_depth();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(2560.0, 900.0)).build_ui_state(
        |ui, app: &mut crate::WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(6);
    assert_eq!(size(h.state()), Some((0.75, 0.75)), "shown, not resized");
    assert_eq!(h.state().session.undo_depth(), undo, "no undo step");
}

/// #9231: Picture Format › Picture Border offers No Outline and the colour palette, as Word's
/// does; a colour sets the selected picture's border colour and a weight keeps it.
#[test]
fn picture_border_menu_offers_no_outline_and_colours() {
    use egui_kittest::kittest::{By, Queryable};
    let mut a = crate::WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    a.run("insert.picture", json!({"data": png_data()})).unwrap();
    let border = |a: &crate::WordApp| match wordcraft_engine::cmd::objects::selected(&a.session) {
        Some((_, wordcraft_doc::para::InlineObject::Image { media, .. })) => a.session.picture_looks.get(&media).and_then(|l| l.border),
        _ => None,
    };
    let mut h = egui_kittest::Harness::builder()
        .with_size(egui::vec2(2000.0, 700.0))
        .build_ui_state(|ui, app: &mut crate::WordApp| super::picture::picture_format(app, ui), a);
    h.run();
    let open = |h: &mut egui_kittest::Harness<'_, crate::WordApp>| {
        h.get(By::new().label("Picture border")).click();
        h.run_steps(2);
    };
    open(&mut h);
    assert!(h.query(By::new().label_contains("No Outline")).is_some(), "No Outline");
    // Standard Colors' first swatch, named by its hex.
    h.get(By::new().label("#C00000")).click();
    h.run_steps(3);
    let red = wordcraft_doc::Rgb::parse("C00000").unwrap();
    assert_eq!(border(h.state()).map(|b| b.0), Some(red), "a colour sets the border colour");
    open(&mut h);
    h.get(By::new().label_contains("Thick")).click();
    h.run();
    let (colour, thick) = border(h.state()).unwrap();
    assert_eq!(colour, red, "a weight keeps the colour");
    open(&mut h);
    h.get(By::new().label_contains("Thin")).click();
    h.run();
    assert!(border(h.state()).is_some_and(|(c, w)| c == red && w < thick));
    open(&mut h);
    h.get(By::new().label_contains("No Outline")).click();
    h.run();
    assert_eq!(border(h.state()), None, "No Outline removes the border");
}

/// #3242: Align used to run `arrange.align` directly with no `value`, which always centers
/// (`crates/engine/src/cmd/objects.rs`) — there was no way to reach Left or Right from the
/// ribbon short of dragging. Align now opens a menu, like Word's own Align dropdown.
#[test]
fn align_menu_reaches_left_and_right_not_just_center() {
    use egui_kittest::kittest::{By, Queryable};
    let item = |label: &'static str| By::new().label_contains(label);
    let mut a = crate::WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    a.run("insert.picture", json!({"data": png_data()})).unwrap();
    let frame = |a: &crate::WordApp| wordcraft_engine::cmd::objects::selected(&a.session).and_then(|(_, o)| o.frame().map(|(_, _, f)| (f.wrap, f.x)));
    assert!(matches!(frame(&a), Some((wordcraft_doc::para::Wrap::Inline, _))), "a freshly inserted picture is inline");
    let mut h = egui_kittest::Harness::builder()
        .with_size(egui::vec2(300.0, 300.0))
        .build_ui_state(|ui, app: &mut crate::WordApp| align_menu(ui, app, None), a);
    h.run();
    h.get(item("Align")).click();
    h.run();
    assert!(h.query(item("Align Left")).is_some(), "Align opens a menu, instead of running arrange.align with no value");
    h.get(item("Align Right")).click();
    h.run();
    let (wrap, right_x) = frame(h.state()).unwrap();
    assert_eq!(wrap, wordcraft_doc::para::Wrap::Square, "aligning floats an inline picture, as arrange.align already does");
    // A positive x alone doesn't pin Right down: Center's x is positive too whenever the
    // picture is narrower than the text column, so Right could silently dispatch Center.
    h.get(item("Align")).click();
    h.run();
    h.get(item("Align Center")).click();
    h.run();
    let center_x = frame(h.state()).unwrap().1;
    h.get(item("Align")).click();
    h.run();
    h.get(item("Align Left")).click();
    h.run();
    let left_x = frame(h.state()).unwrap().1;
    assert!(left_x < center_x && center_x < right_x, "Left, Center and Right each land at a distinct x: {left_x} < {center_x} < {right_x}");
}

/// Layout › Align ends with View Gridlines and Grid Settings…, as Word's Align menu does.
#[test]
fn align_menu_ends_with_view_gridlines_and_grid_settings() {
    use egui_kittest::kittest::{By, Queryable};
    let item = |label: &'static str| By::new().label_contains(label);
    let mut a = crate::WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    a.run("insert.picture", json!({"data": png_data()})).unwrap();
    // Tall enough for the whole menu (Word's: six aligns, two distributes, three choices, three more).
    let mut h = egui_kittest::Harness::builder()
        .with_size(egui::vec2(300.0, 520.0))
        .build_ui_state(|ui, app: &mut crate::WordApp| align_menu(ui, app, None), a);
    h.run();
    h.get(item("Align")).click();
    h.run();
    assert!(h.query(item("View Gridlines")).is_some(), "the menu ends with View Gridlines");
    assert!(h.query(item("Grid Settings")).is_some(), "and Grid Settings…");
    h.get(item("View Gridlines")).click();
    h.run();
    assert!(h.state().session.view.gridlines, "View Gridlines turns the drawing grid on");
    // The menu closed with the click; open it again for the dialog.
    h.get(item("Align")).click();
    h.run();
    h.get(item("Grid Settings")).click();
    h.run();
    assert_eq!(h.state().dialog.as_ref().map(|d| d.name()), Some("gridSettings"), "Grid Settings… opens the Grid and Guides dialog");
}

/// #2573 review: Shape Format and Chart Design leave sizes outside their fields' ranges alone
/// too (a 0.5 pt high line; a chart narrower than 36 pt), as Picture Format does.
#[test]
fn shape_and_chart_formats_leave_out_of_range_sizes_alone() {
    let size = |a: &crate::WordApp| wordcraft_engine::cmd::objects::selected(&a.session).and_then(|(_, o)| o.frame().map(|(w, h, _)| (w, h)));
    let shown = |a: crate::WordApp| {
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(2560.0, 900.0)).build_ui_state(
            |ui, app: &mut crate::WordApp| {
                let ctx = ui.ctx().clone();
                app.logic(&ctx);
                app.ui(ui);
            },
            a,
        );
        h.run_steps(6);
        let a = h.state();
        (size(a), a.session.undo_depth())
    };
    let mut a = crate::WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    a.run("insert.shape", json!({"kind": "rectangle"})).unwrap();
    a.run("picture.size", json!({"width": 3000.0, "height": 1.0, "lockAspect": false})).unwrap();
    a.run("ui.tab", json!({"tab": "Shape Format"})).unwrap();
    let before = (size(&a), a.session.undo_depth());
    assert_eq!(before.0, Some((3000.0, 1.0)));
    assert_eq!(shown(a), before, "Shape Format shown, the shape untouched");

    let mut a = crate::WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    a.run("insert.chart", json!({"type": "doughnut"})).unwrap();
    a.run("picture.size", json!({"width": 20.0, "height": 2500.0, "lockAspect": false})).unwrap();
    a.run("ui.tab", json!({"tab": "Chart Design"})).unwrap();
    let before = (size(&a), a.session.undo_depth());
    assert_eq!(before.0, Some((20.0, 2500.0)));
    assert_eq!(shown(a), before, "Chart Design shown, the chart untouched");
}

/// #4205: Review › Accept and Reject are split buttons, as in Word: the icon half accepts
/// (rejects) the change and moves to the next, and the label half opens the menu. Home › Paste
/// is split the same way.
#[test]
fn accept_and_reject_are_split_buttons() {
    use egui_kittest::kittest::Queryable;
    let mut a = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Lanterns")), crate::Services::default());
    a.run("review.trackChanges", json!({"value": true})).unwrap();
    a.run("text.insert", json!({"text": "Paper "})).unwrap();
    a.run("review.trackChanges", json!({"value": false})).unwrap();
    a.run("select.text", json!({"text": "Paper "})).unwrap();
    a.run("ui.tab", json!({"tab": "Review"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(4);
    let text = |h: &egui_kittest::Harness<'_, WordApp>| h.state().session.doc.plain_text(wordcraft_doc::StoryRef::Body);
    let has = |h: &egui_kittest::Harness<'_, WordApp>, l: &str| h.query_all_by_label_contains(l).next().is_some();
    assert_eq!(text(&h), "Paper Lanterns", "the tracked insertion shows");
    assert!(!has(&h, "Reject All Changes"), "no menu yet");
    // The label half opens the menu without changing anything.
    h.get_by_label("Reject").click();
    h.run_steps(4);
    assert!(has(&h, "Reject All Changes"), "the label half opens the menu");
    assert_eq!(text(&h), "Paper Lanterns", "opening the menu changes nothing");
    h.key_press(egui::Key::Escape);
    h.run_steps(4);
    // The icon half rejects the change right away.
    h.get_by_label("Reject and Move to Next").click();
    h.run_steps(4);
    assert_eq!(text(&h), "Lanterns", "the icon half rejects the insertion");
    assert!(h.query_by_label("Accept and Move to Next").is_some(), "Accept is split too");
    // Home › Paste: Paste Options opens the paste menu.
    h.state_mut().run("ui.tab", json!({"tab": "Home"})).unwrap();
    h.run_steps(4);
    assert!(!has(&h, "Keep Text Only"));
    h.get_by_label("Paste Options").click();
    h.run_steps(4);
    assert!(has(&h, "Keep Text Only"), "Paste Options opens the paste menu");
}

/// View › Immersive Reader brings up the Immersive Reader tab, and only while it is open.
#[test]
fn immersive_reader_tab_shows_only_while_immersive_reader_is_open() {
    let mut a = crate::WordApp::new(Session::new(wordcraft_doc::Document::from_text("Text")), crate::Services::default());
    assert!(!super::contextual_tabs(&a.session).contains(&"Immersive Reader"));
    a.run("view.immersive", json!({})).unwrap();
    assert!(super::contextual_tabs(&a.session).contains(&"Immersive Reader"));
    a.run("view.closeImmersive", json!({})).unwrap();
    assert!(!super::contextual_tabs(&a.session).contains(&"Immersive Reader"));
    a.run("view.immersive", json!({})).unwrap();
    a.run("view.readMode", json!({})).unwrap();
    assert!(!super::contextual_tabs(&a.session).contains(&"Immersive Reader"), "Read Mode closes it");
}

/// #3943: showing a ribbon tab only shows its fields. A value outside a field's range (a −1000 pt
/// indent, a column wider than 22 mm) stays as it is: no edit, no undo step, until the person changes it.
#[test]
fn showing_a_ribbon_tab_leaves_values_outside_a_fields_range_alone() {
    let show = |a: crate::WordApp| {
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(2560.0, 900.0)).build_ui_state(
            |ui, app: &mut crate::WordApp| {
                let ctx = ui.ctx().clone();
                app.logic(&ctx);
                app.ui(ui);
            },
            a,
        );
        h.run_steps(6);
        h
    };
    // Layout › Paragraph: a −1000 pt left indent (the field's range starts at −792 pt).
    let mut a = crate::WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    a.run("text.insert", json!({"text": "Indented"})).unwrap();
    a.run("para.indents", json!({"left": -1000.0, "right": -900.0})).unwrap();
    a.run("ui.tab", json!({"tab": "Layout"})).unwrap();
    let (undo, rev) = (a.session.undo_depth(), a.session.rev());
    let h = show(a);
    let para = h.state().session.doc.para_at(&h.state().session.sel.focus).map(|p| (p.props.indent_left, p.props.indent_right));
    assert_eq!(para, Some((Some(-1000.0), Some(-900.0))), "the indents are as they were");
    assert_eq!((h.state().session.undo_depth(), h.state().session.rev()), (undo, rev), "no edit, no undo step");

    // Table Layout › Cell Size: a column wider than 22 mm, with millimetres as the unit.
    let mut a = crate::WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    a.run("file.options", json!({"units": "millimeters"})).unwrap();
    a.run("insert.table", json!({"rows": 2, "cols": 2})).unwrap();
    a.run("table.columnWidth", json!({"width": 100.0})).unwrap();
    a.run("ui.tab", json!({"tab": "Table Layout"})).unwrap();
    let widths = |a: &crate::WordApp| {
        let story = a.session.sel.focus.story;
        a.session.sel.focus.path.cell().and_then(|(tp, _, _)| a.session.doc.table(story, &tp).map(|t| t.grid.clone()))
    };
    let (before, undo, rev) = (widths(&a), a.session.undo_depth(), a.session.rev());
    assert!(before.as_ref().is_some_and(|g| g.iter().any(|w| *w > 70.0)), "a column wider than 22 mm: {before:?}");
    let h = show(a);
    assert_eq!(widths(h.state()), before, "the column keeps its width");
    assert_eq!((h.state().session.undo_depth(), h.state().session.rev()), (undo, rev), "no edit, no undo step");
}

/// #4281: the Numbering drop-down lists "a. b. c." and applies it, then switching to another
/// preset changes the list instead of turning it off.
#[test]
fn the_numbering_menu_offers_a_dot_b_dot_c_dot() {
    use egui_kittest::kittest::{By, Queryable};
    let item = |label: &'static str| By::new().label_contains(label);
    let mut a = crate::WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    a.run("text.insert", json!({"text": "One"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut crate::WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    for _ in 0..4 {
        h.step();
    }
    let label = |h: &mut egui_kittest::Harness<'_, crate::WordApp>| {
        let l = h.state_mut().session.layout();
        l.pages.iter().flat_map(|p| &p.items).find_map(|i| match i {
            wordcraft_layout::Placed::Lines { para, l0: 0, .. } => para.label.as_ref().map(|lb| lb.text.clone()),
            _ => None,
        })
    };
    h.get_by_label("Numbering options").click();
    h.run();
    for want in ["1. 2. 3.", "a) b) c)", "a. b. c.", "i. ii. iii."] {
        assert!(h.query(item(want)).is_some(), "the menu lists {want}");
    }
    h.get(item("a. b. c.")).click();
    h.run();
    assert_eq!(label(&mut h).as_deref(), Some("a."));
    h.get_by_label("Numbering options").click();
    h.run();
    h.get(item("A. B. C.")).click();
    h.run();
    assert_eq!(label(&mut h).as_deref(), Some("A."), "another preset changes the list");
}

fn table_design_harness(language: &str, theme: egui::Theme) -> egui_kittest::Harness<'static, WordApp> {
    let mut app = WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    app.run("insert.table", json!({"rows": 2, "cols": 2})).unwrap();
    app.run("ui.language", json!({"value": language})).unwrap();
    app.run("ui.theme", json!({"value": if theme == egui::Theme::Dark { "dark" } else { "light" }})).unwrap();
    egui_kittest::Harness::builder().with_size(vec2(1600.0, 700.0)).with_theme(theme).build_ui_state(
        move |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            assert_eq!(ctx.global_style().visuals.dark_mode, theme == egui::Theme::Dark, "the requested palette is active while drawing");
            ui.horizontal_top(|ui| table_design(app, ui));
        },
        app,
    )
}

/// The Shading arrow's name: "Shading options", in the interface language (#3172).
fn shading_options() -> String {
    crate::i18n::fmt(tl!("{name} options"), &[("name", tl!("Shading"))])
}

/// #1726: the text must actually be painted, and both hit targets must share one row in
/// Table Styles' vertical stack. Accessibility labels alone cannot prove visible text.
#[test]
fn table_shading_label_is_painted_beside_its_arrow() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    // Vietnamese and German labels need the embedded catalogs (CI has them); English always runs.
    let languages: &[&str] = if crate::i18n::catalogs_embedded() { &["en", "vi", "de"] } else { &["en"] };
    for &language in languages {
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            let mut h = table_design_harness(language, theme);
            h.run_steps(3);
            let label = tl!("Shading");
            let main = h.get_by_role_and_label(Role::Button, label).rect();
            let arrow = h.get_by_role_and_label(Role::Button, &shading_options()).rect();
            assert!((main.top() - arrow.top()).abs() < 0.01 && (main.bottom() - arrow.bottom()).abs() < 0.01);
            assert!((main.right() - arrow.left()).abs() < 0.01, "{language}: {main:?}, {arrow:?}");
            let text = h
                .output()
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == label => Some(t),
                    _ => None,
                })
                .expect("Shading is drawn as text, not just a hover tip");
            let text_rect = Rect::from_min_size(text.pos, text.galley.size());
            assert!(main.contains_rect(text_rect), "{language}: {text_rect:?} outside {main:?}");
            assert!(text_rect.left() >= main.left() + 24.0, "the label starts after the icon");
        }
    }
    crate::i18n::set_current(crate::i18n::Lang::EN);
}

fn first_cell_shading(app: &WordApp) -> Option<wordcraft_doc::Rgb> {
    app.session.doc.body.iter().find_map(|b| b.as_table()).unwrap().rows[0].cells[0].props.shading
}

fn painted_text_rect(output: &egui::FullOutput, text: &str) -> Option<Rect> {
    output.shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Text(t) if t.galley.text() == text => Some(Rect::from_min_size(t.pos, t.galley.size())),
        _ => None,
    })
}

/// #1726: the arrow opens the real colour menu without applying the remembered colour;
/// picking a swatch remembers it, and the command half reapplies it after one-step undo.
#[test]
fn table_shading_split_keeps_palette_and_apply_separate() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    let mut h = table_design_harness("en", egui::Theme::Light);
    h.state_mut().canvas.last_shading = "0070C0".into();
    h.run_steps(3);
    let original = first_cell_shading(h.state());
    h.get_by_role_and_label(Role::Button, &shading_options()).click();
    h.run();
    assert_eq!(first_cell_shading(h.state()), original, "opening the palette must not apply the last colour");
    assert!(painted_text_rect(h.output(), "No Color").is_some(), "the arrow opens the shading palette");
    // Swatches are drawn controls; locate the red standard swatch from its painted box.
    let red = h
        .output()
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Rect(r) if r.fill == egui::Color32::RED && r.rect.size() == vec2(15.0, 15.0) => Some(r.rect.center()),
            _ => None,
        })
        .expect("red standard colour is visible in the palette");
    h.hover_at(red);
    h.drag_at(red);
    h.drop_at(red);
    h.run();
    assert_eq!(first_cell_shading(h.state()), Some(wordcraft_doc::Rgb(255, 0, 0)));
    assert_eq!(h.state().canvas.last_shading, "FF0000");
    assert!(painted_text_rect(h.output(), "No Color").is_none(), "a colour pick closes the palette");
    h.state_mut().run("edit.undo", json!({})).unwrap();
    h.run_steps(2);
    assert_eq!(first_cell_shading(h.state()), original);
    h.get_by_role_and_label(Role::Button, "Shading").click();
    h.run();
    assert_eq!(first_cell_shading(h.state()), Some(wordcraft_doc::Rgb(255, 0, 0)));
    assert!(painted_text_rect(h.output(), "No Color").is_none(), "the command half must not open the palette");
    h.state_mut().run("edit.undo", json!({})).unwrap();
    assert_eq!(first_cell_shading(h.state()), original);
    h.get_by_role_and_label(Role::Button, "Shading").click();
    h.run();
    assert_eq!(first_cell_shading(h.state()), Some(wordcraft_doc::Rgb(255, 0, 0)));
    h.get_by_role_and_label(Role::Button, &shading_options()).click();
    h.run();
    let clear = painted_text_rect(h.output(), "No Color").expect("No Color is visible in the palette").center();
    h.hover_at(clear);
    h.drag_at(clear);
    h.drop_at(clear);
    h.run();
    assert_eq!(first_cell_shading(h.state()), None);
    h.state_mut().run("edit.undo", json!({})).unwrap();
    assert_eq!(first_cell_shading(h.state()), Some(wordcraft_doc::Rgb(255, 0, 0)), "No Color is undone in one step");
}

/// #1726 with #662: in a compact group the labelled split button drops its label and keeps only
/// its icon and arrow, as small buttons do; its name stays for the tooltip and screen readers.
#[test]
fn a_labelled_split_button_shows_only_its_icon_when_compact() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    for compact in [false, true] {
        let mut app = WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
        app.run("insert.table", json!({"rows": 2, "cols": 2})).unwrap();
        let mut h = egui_kittest::Harness::builder().with_size(vec2(400.0, 100.0)).build_ui_state(
            move |ui, app: &mut WordApp| {
                crate::ribbon_fit::set_compact(ui.ctx(), compact);
                let action = crate::widgets::ButtonAction::new("table.shading", json!({}), false);
                crate::widgets::split_labeled(ui, app, "shadingNoBar", "Shading", action, None, |_, _| {});
            },
            app,
        );
        h.run_steps(2);
        let button = h.get_by_role_and_label(Role::Button, "Shading").rect();
        assert_eq!(painted_text_rect(h.output(), "Shading").is_some(), !compact, "compact: {compact}");
        if compact {
            assert_eq!(button.width(), 24.0, "only the icon");
        } else {
            assert!(button.width() > 30.0, "icon and label: {button:?}");
        }
    }
}

/// As in Word, a shape inserted from the ribbon brings up Shape Format, where its Shape Fill and
/// Shape Outline colours are; a failed insert leaves the tab alone.
#[test]
fn inserting_a_shape_from_the_ribbon_opens_shape_format() {
    let mut a = WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    a.run("ui.tab", json!({"tab": "Insert"})).unwrap();
    crate::widgets::run_from_ribbon(&mut a, "insert.shape", json!({"kind": "nonsense"}));
    assert_eq!(a.ui.tab, "Insert", "nothing inserted");
    crate::widgets::run_from_ribbon(&mut a, "insert.shape", json!({"kind": "rectangle"}));
    assert_eq!(a.ui.tab, "Shape Format");
    a.run("shape.fill", json!({"color": "FF0000"})).unwrap();
    assert!(
        matches!(wordcraft_engine::cmd::objects::selected(&a.session), Some((_, wordcraft_doc::para::InlineObject::Shape { fill: Some(_), .. }))),
        "Shape Fill colours the shape just inserted"
    );
}

/// Insert › Quick Parts › Document Property lists Word's fifteen properties in Word's order, all
/// enabled; an entry inserts a content control bound to its property.
#[test]
fn the_document_property_menu_lists_the_properties_in_order() {
    use egui_kittest::kittest::{NodeT, Queryable};
    let app = WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(300.0, 600.0))
        .build_ui_state(|ui, app: &mut WordApp| super::insert::document_property_menu(ui, app), app);
    h.run_steps(2);
    let names = [
        "Abstract",
        "Author",
        "Category",
        "Comments",
        "Company",
        "Company Address",
        "Company E-mail",
        "Company Fax",
        "Company Phone",
        "Keywords",
        "Manager",
        "Publish Date",
        "Status",
        "Subject",
        "Title",
    ];
    // A menu item's label carries its (empty) shortcut text: the shortest label holding the name.
    let item = |h: &egui_kittest::Harness<'_, WordApp>, n: &str| {
        h.query_all_by_label_contains(n)
            .min_by_key(|x| x.accesskit_node().label().map(|l| l.len()).unwrap_or(usize::MAX))
            .map(|x| (x.rect().min.y, x.accesskit_node().is_disabled()))
            .unwrap_or_else(|| panic!("{n} is in the menu"))
    };
    let tops: Vec<f32> = names.iter().map(|n| item(&h, n).0).collect();
    assert!(tops.windows(2).all(|w| w[0] < w[1]), "top to bottom in Word's order: {tops:?}");
    for n in names {
        assert!(!item(&h, n).1, "{n} is enabled");
    }
    h.get_by_label_contains("Title").click();
    h.run_steps(2);
    let ranges = h.state().session.doc.control_ranges(wordcraft_doc::StoryRef::Body);
    assert_eq!(ranges.iter().map(|r| r.control.title.as_str()).collect::<Vec<_>>(), ["Title"]);
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(300.0, 600.0))
        .build_ui_state(|ui, app: &mut WordApp| super::insert::document_property_menu(ui, app), h.into_state());
    h.run_steps(2);
    h.get_by_label_contains("Abstract").click();
    h.run_steps(2);
    let ranges = h.state().session.doc.control_ranges(wordcraft_doc::StoryRef::Body);
    assert!(ranges.iter().any(|r| r.control.title == "Abstract"), "Abstract inserts a cover-page property control");
}

/// #3775: Bring Forward's and Send Backward's menus list Word's three items each, in Word's order.
#[test]
fn stacking_order_menus_list_words_items_in_order() {
    for (items, labels) in [
        (super::BRING_ITEMS, ["Bring Forward", "Bring to Front", "Bring in Front of Text"]),
        (super::SEND_ITEMS, ["Send Backward", "Send to Back", "Send Behind Text"]),
    ] {
        let mut app = WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
        app.run("insert.shape", json!({"kind": "rectangle", "width": 40, "height": 40})).unwrap();
        app.run("arrange.wrap", json!({"wrap": "square"})).unwrap();
        let mut h = egui_kittest::Harness::builder()
            .with_size(vec2(300.0, 200.0))
            .build_ui_state(move |ui, app: &mut WordApp| super::order_items(ui, app, &items, [0, 1, 2]), app);
        h.run_steps(2);
        let ys: Vec<Option<f32>> = labels.iter().map(|l| painted_text_rect(h.output(), l).map(|r| r.top())).collect();
        assert!(ys.iter().all(Option::is_some), "{labels:?} are all drawn: {ys:?}");
        assert!(ys.windows(2).all(|w| w[0] < w[1]), "{labels:?} top to bottom: {ys:?}");
    }
}

/// Arrange › Position is Word's gallery: choosing a place moves the object there and that place
/// is then the one checked; In Line with Text puts it back in the text.
#[test]
fn position_gallery_places_the_object_and_checks_its_place() {
    use super::arrange::position_items;
    use egui::accesskit::Toggled;
    use egui_kittest::kittest::{NodeT, Queryable};
    let mut a = WordApp::new(Session::new(wordcraft_doc::Document::from_text("one")), crate::Services::default());
    a.run("insert.shape", json!({"kind": "rectangle", "width": 100, "height": 50})).unwrap();
    a.run("arrange.wrap", json!({"wrap": "inline"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(vec2(400.0, 400.0)).build_ui_state(position_items, a);
    h.run_steps(2);
    let toggled = |h: &egui_kittest::Harness<'_, WordApp>, label: &str| {
        h.get_by_role_and_label(egui::accesskit::Role::Button, label).accesskit_node().toggled()
    };
    let bottom_right = "Position in Bottom Right with Square Text Wrapping";
    assert_eq!(toggled(&h, "In Line with Text"), Some(Toggled::True));
    assert_eq!(toggled(&h, bottom_right), Some(Toggled::False));
    h.get_by_label(bottom_right).click();
    h.run_steps(2);
    assert_eq!(wordcraft_engine::cmd::objects::position_preset(&h.state().session), Some("bottomRight"));
    assert_eq!(toggled(&h, bottom_right), Some(Toggled::True));
    assert_eq!(toggled(&h, "In Line with Text"), Some(Toggled::False));
    h.get_by_role_and_label(egui::accesskit::Role::Button, "In Line with Text").click();
    h.run_steps(2);
    assert_eq!(wordcraft_engine::cmd::objects::position_preset(&h.state().session), Some("inline"));
}

/// The Border Styles gallery's colours: Automatic, then the theme's accents 1 to 6; a theme
/// missing a slot falls back to the default theme's colour there, never to black (from
/// storytold/wordcraft#1781).
#[test]
fn border_styles_gallery_colours_fall_back_to_the_default_theme() {
    use wordcraft_doc::{Rgb, THEME_COLORS};
    let cols = super::table::gallery_colors(&[]);
    assert_eq!(cols.len(), 7);
    assert_eq!(cols.first().map(|c| c.1), Some(None), "Automatic first");
    assert_eq!(cols.get(2).map(|c| c.1), Some(Some(THEME_COLORS[5])), "accent 2 from the default theme");
    let mut theme = THEME_COLORS.to_vec();
    theme[5] = Rgb(1, 2, 3);
    assert_eq!(super::table::gallery_colors(&theme).get(2).map(|c| c.1), Some(Some(Rgb(1, 2, 3))));
}

#[test]
fn picture_and_shape_size_fields_show_unit_hints() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::{NodeT, Queryable};

    let cases = [
        (false, "Shape Format", "Type a size in any unit, such as 3 cm or 300 px."),
        (true, "Picture Format", "Type a size in any unit, such as 5 cm or 300 px. The other side follows, so the picture keeps its proportions."),
    ];
    for (picture, tab, expected) in cases {
        let mut a = WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
        if picture {
            a.run("insert.picture", json!({"data": png_data()})).unwrap();
        } else {
            a.run("insert.shape", json!({"kind": "rectangle"})).unwrap();
        }
        a.run("ui.tab", json!({"tab": tab})).unwrap();
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(2560.0, 900.0)).build_ui_state(
            |ui, app: &mut crate::WordApp| {
                let ctx = ui.ctx().clone();
                app.logic(&ctx);
                app.ui(ui);
            },
            a,
        );
        h.run_steps(4);
        for side in ["W:", "H:"] {
            let desc = h.get_by_role_and_label(Role::SpinButton, side).accesskit_node().description().unwrap_or_default();
            assert_eq!(desc, expected, "{tab} {side} description");
        }
        h.get_by_role_and_label(Role::SpinButton, "W:").hover();
        for _ in 0..40 {
            h.step();
        }
        assert!(h.query_by_label_contains(expected).is_some(), "{tab} W: hover tooltip shows unit hint");
    }
}

/// #2718: a kind picked from the Home › Borders menu is applied and becomes the split button's:
/// the button is named for that kind and applies it on a click. Bottom until a kind is picked;
/// Horizontal Line isn't a kind and leaves the button alone; an unknown kind falls back to Bottom.
#[test]
fn borders_button_applies_the_last_border_picked() {
    use super::home::border_button;
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;

    let mut app = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Text")), crate::Services::default());
    assert_eq!(border_button(&app.canvas.last_border), ("Bottom Border", json!({"kind": "bottom"})));
    app.run("view.commentsPane", json!({"value": false})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1600.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    );
    h.run_steps(4);
    let top = |app: &WordApp| {
        let b = app.session.doc.para_at(&app.session.sel.focus).and_then(|p| p.props.borders);
        b.and_then(|b| b.top).is_some_and(|t| t.is_visible())
    };
    let options = |name: &str| crate::i18n::fmt(tl!("{name} options"), &[("name", tl!(name))]);

    h.get_by_role_and_label(Role::Button, &options("Bottom Border")).click();
    h.run_steps(3);
    h.get_by_label_contains("Top Border").click();
    h.run_steps(3);
    assert_eq!(h.state().canvas.last_border, "top");
    assert!(top(h.state()), "picking Top Border from the menu applies it");
    assert_eq!(border_button(&h.state().canvas.last_border), ("Top Border", json!({"kind": "top"})));

    // Clicking the Borders button's face repeats Top Border (toggling it off).
    h.get_by_role_and_label(Role::Button, "Top Border").click();
    h.run_steps(3);
    assert!(!top(h.state()), "clicking the Borders button repeats the last border kind");
    assert_eq!(h.state().canvas.last_border, "top");

    // Horizontal Line leaves the remembered border kind unchanged.
    h.get_by_role_and_label(Role::Button, &options("Top Border")).click();
    h.run_steps(3);
    h.get_by_label_contains("Horizontal Line").click();
    h.run_steps(3);
    assert_eq!(h.state().canvas.last_border, "top");

    assert_eq!(border_button("junk"), ("Bottom Border", json!({"kind": "bottom"})));
}

/// #2718: the kind last picked survives switching to another document, like the Shading colour.
#[test]
fn the_last_border_survives_showing_another_document() {
    let mut canvas = crate::canvas::CanvasState::default();
    canvas.last_border = "left".into();
    canvas.show_other_document(false);
    assert_eq!(canvas.last_border, "left");
}

/// #8921: a size typed in the Font Size box and committed with Enter formats the selection.
#[test]
fn a_size_typed_in_the_font_size_box_formats_the_selection() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;

    let mut app = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Sample\n\nafter")), crate::Services::default());
    app.run("select.all", json!({})).unwrap();
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(2400.0, 300.0))
        .with_context_setup(|ctx| ctx.set_fonts(crate::theme::font_definitions(false, false)))
        .build_ui_state(|ui, app: &mut WordApp| super::home::home(app, ui), app);
    h.run_steps(2);
    h.get_all_by_role(Role::TextInput).find(|n| n.value().is_some_and(|v| v.trim().parse::<f64>().is_ok())).expect("the font size box").focus();
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(2);
    h.event(egui::Event::Text("15".into()));
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    let st = wordcraft_engine::cmd::format::state(&h.state().session);
    assert_eq!(st.get("size").and_then(Value::as_f64), Some(15.0));
}

/// #9158: a shape clicked first with a picture added shows Picture Format beside Shape Format,
/// offering the commands that format every selected picture (Picture Border works) but not the
/// one-picture ones (Change Picture, Crop).
#[test]
fn picture_format_offers_multi_picture_commands_for_a_shape_first_selection() {
    use egui_kittest::kittest::{By, NodeT, Queryable};
    let mut app = crate::WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    app.run("insert.picture", json!({"data": png_data()})).unwrap();
    app.run("caret.docEnd", json!({})).unwrap();
    app.run("insert.shape", json!({"kind": "rectangle"})).unwrap();
    app.run("caret.docStart", json!({})).unwrap();
    app.run("select.addObject", json!({"index": 1})).unwrap();
    assert!(!contextual_tabs(&app.session).contains(&"Picture Format"));
    app.run("select.addObject", json!({"index": 0})).unwrap();
    let tabs = contextual_tabs(&app.session);
    assert!(tabs.contains(&"Picture Format") && tabs.contains(&"Shape Format"), "{tabs:?}");
    let mut h = egui_kittest::Harness::builder()
        .with_size(egui::vec2(2000.0, 700.0))
        .build_ui_state(|ui, app: &mut crate::WordApp| super::picture::picture_format(app, ui), app);
    h.run();
    assert!(!h.get(By::new().label("Picture border")).accesskit_node().is_disabled());
    assert!(h.query(By::new().label_contains("Change")).is_none());
    assert!(h.query(By::new().label_contains("Crop")).is_none());
    h.get(By::new().label("Picture border")).click();
    h.run_steps(2);
    assert!(h.query(By::new().label_contains("Thin")).is_some(), "the Picture Border menu can be opened");
}

/// #9233: Enter in the Font Size or Font box applies the value and hands the keyboard back to the
/// page, as in Word: the wheel then scrolls the page rather than changing the size, and typing goes
/// into the document. Escape in either box hands the keyboard back without applying.
#[test]
fn enter_or_escape_in_the_font_boxes_returns_focus_to_the_page() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;

    let text = (1..=60).map(|i| format!("Line {i}")).collect::<Vec<_>>().join("\n\n");
    let mut app = WordApp::new(Session::new(wordcraft_doc::Document::from_text(&text)), crate::Services::default());
    app.run("view.commentsPane", json!({"value": false})).unwrap();
    app.run("select.all", json!({})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1600.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    );
    h.run_steps(4);
    let size = |app: &WordApp| wordcraft_engine::cmd::format::state(&app.session).get("size").and_then(Value::as_f64);
    let page_has_keyboard = |h: &egui_kittest::Harness<'_, WordApp>| {
        let page = h.state().canvas.widget_id.map(|(id, _)| id);
        h.state().canvas.focused && page.is_some() && h.ctx.memory(|m| m.focused()) == page
    };
    let type_into = |h: &mut egui_kittest::Harness<'_, WordApp>, label: &str, typed: &str, key: egui::Key| {
        // The ribbon's box: the topmost one (the mini toolbar can show its own beside the selection).
        let boxes = h.query_all_by_role_and_label(Role::TextInput, label);
        boxes.min_by(|a, b| a.rect().min.y.total_cmp(&b.rect().min.y)).expect("the ribbon's box").focus();
        h.run_steps(2);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.run_steps(2);
        h.event(egui::Event::Text(typed.into()));
        h.run_steps(2);
        h.key_press(key);
        h.run_steps(4);
    };

    // Escape in the size box: nothing applied, the page has the keyboard.
    let before = size(h.state());
    type_into(&mut h, "Font Size", "31", egui::Key::Escape);
    assert_eq!(size(h.state()), before, "Escape does not apply the typed size");
    assert!(page_has_keyboard(&h), "Escape in the Font Size box returns focus to the page");

    // Enter in the size box applies the size and gives the page the keyboard.
    type_into(&mut h, "Font Size", "15", egui::Key::Enter);
    assert_eq!(size(h.state()), Some(15.0));
    assert!(page_has_keyboard(&h), "Enter in the Font Size box returns focus to the page");

    // The wheel over the page scrolls it and leaves the size alone.
    let viewport = h.state().canvas.viewport.expect("the page is drawn");
    let scrolled = h.state().canvas.scroll_offset.y;
    h.event(egui::Event::PointerMoved(viewport.center()));
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -120.0),
        modifiers: Default::default(),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
    });
    h.run_steps(12);
    assert_eq!(size(h.state()), Some(15.0), "the wheel does not change the size");
    assert!(h.state().canvas.scroll_offset.y > scrolled, "the wheel scrolls the page");

    // The same for the Font box: Enter applies the typed family and hands the keyboard back.
    type_into(&mut h, "Font", "Liberation Mono", egui::Key::Enter);
    let font = wordcraft_engine::cmd::format::state(&h.state().session).get("font").and_then(Value::as_str).map(str::to_owned);
    assert_eq!(font.as_deref(), Some("Liberation Mono"));
    assert!(page_has_keyboard(&h), "Enter in the Font box returns focus to the page");
    type_into(&mut h, "Font", "Liberation Serif", egui::Key::Escape);
    let after = wordcraft_engine::cmd::format::state(&h.state().session).get("font").and_then(Value::as_str).map(str::to_owned);
    assert_eq!(after, font, "Escape does not apply the typed family");
    assert!(page_has_keyboard(&h), "Escape in the Font box returns focus to the page");

    // Typing goes into the document.
    h.event(egui::Event::Text("Typed".into()));
    h.run_steps(2);
    assert!(h.state().session.doc.plain_text(wordcraft_doc::StoryRef::Body).contains("Typed"), "typing reaches the document");
}

/// Home › Paragraph: the two rows of unequal width share the group's horizontal centre, and
/// centring neither resizes, separates nor overlaps the controls of a row (from upstream).
#[test]
fn paragraph_rows_share_a_centre_without_changing_their_controls_upstream() {
    use egui_kittest::kittest::{By, Queryable};
    const ROWS: [&[&str]; 2] = [
        &["Decrease Indent", "Increase Indent", "Sort", "Show/Hide ¶"],
        &["Align Left", "Center", "Align Right", "Justify", "Left-to-Right Text Direction", "Right-to-Left Text Direction"],
    ];
    let a = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Text")), crate::Services::default());
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(6);
    let rect = |h: &egui_kittest::Harness<'_, WordApp>, name: &str| {
        h.query_all(By::new().label(name)).next().unwrap_or_else(|| panic!("{name} is on the Home tab")).rect()
    };
    let bounds = ROWS.map(|names| names.iter().map(|name| rect(&h, name)).collect::<Vec<_>>());
    // A row's full extent: its first control and every button after it, side by side (gaps of a
    // few points between clusters), split buttons' arrows included.
    let buttons: Vec<Rect> = h.query_all(By::new().role(egui::accesskit::Role::Button)).map(|n| n.rect()).collect();
    let extent = |start: Rect| {
        let mut on_row: Vec<Rect> =
            buttons.iter().copied().filter(|r| (r.center().y - start.center().y).abs() <= 0.5 && r.left() >= start.left()).collect();
        on_row.sort_by(|a, b| a.left().total_cmp(&b.left()));
        on_row.iter().fold(start, |all, r| if r.left() - all.right() <= 6.0 { all.union(*r) } else { all })
    };
    let first = extent(rect(&h, "Bullets"));
    let second = extent(rect(&h, "Align Left"));
    assert!(first.right() >= bounds[0][3].right() && second.right() >= bounds[1][5].right(), "the rows reach their last controls");
    assert!(first.center().y < second.center().y, "two rows: {first:?} above {second:?}");
    assert!((first.width() - second.width()).abs() > 2.0, "the rows differ in width: {first:?}, {second:?}");
    assert!((first.center().x - second.center().x).abs() <= 1.0, "the Paragraph rows share a centre: {first:?}, {second:?}");
    for rects in &bounds {
        for r in rects {
            assert!(r.width() >= 16.0 && r.height() >= 16.0, "a control shrank: {r:?}");
        }
        for pair in rects.windows(2) {
            assert!((pair[0].center().y - pair[1].center().y).abs() <= 0.5, "controls left their row: {pair:?}");
            assert!(pair[0].right() <= pair[1].left() + 0.5, "controls stay in order without overlapping: {pair:?}");
        }
    }
}

/// #9321: Table Layout's Width box shows the grid column `table.columnWidth` edits (a merged
/// cell's starting one, not the merged box), typing changes only the box's text, and Enter
/// commits the typed width in one undo step.
#[test]
fn the_width_box_for_a_merged_cell_commits_its_starting_column() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::{NodeT, Queryable};

    let mut app = WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    app.run("file.options", json!({"units": "points"})).unwrap();
    app.run("insert.table", json!({"rows": 2, "cols": 3})).unwrap();
    let table = |app: &WordApp| app.session.doc.body.iter().position(|block| block.as_table().is_some()).expect("inserted table");
    let index = table(&app);
    let grid = |app: &WordApp| app.session.doc.body[index].as_table().expect("inserted table").grid.clone();
    let cell = |col| json!({"story": "body", "path": [index, 0, col, 0], "off": 0});
    app.run("select.range", json!({"anchor": cell(0), "focus": cell(1)})).unwrap();
    app.run("table.merge", json!({})).unwrap();
    app.run("ui.tab", json!({"tab": "Table Layout"})).unwrap();

    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(2560.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    );
    h.run_steps(6);
    let before = grid(h.state());
    let undo = h.state().session.undo_depth();
    let displayed = h.get_by_role_and_label(Role::SpinButton, "Width:").accesskit_node().numeric_value().expect("Width value");
    assert!((displayed - f64::from(before[0])).abs() < 0.01, "the field shows the column it will edit");
    h.get_by_role_and_label(Role::SpinButton, "Width:").click();
    h.run_steps(2);
    let focused = h.ctx.memory(|m| m.focused()).expect("Width took keyboard focus");
    h.key_press(egui::Key::End);
    h.key_press(egui::Key::Delete);
    h.run_steps(2);
    assert_eq!((grid(h.state()), h.state().session.undo_depth()), (before.clone(), undo), "Delete at the end changes nothing");

    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(2);
    for digit in ["5", "0"] {
        h.event(egui::Event::Text(digit.into()));
        h.run_steps(2);
        assert_eq!((grid(h.state()), h.state().session.undo_depth()), (before.clone(), undo), "typing changes only the draft");
        assert_eq!(h.ctx.memory(|m| m.focused()), Some(focused), "Width keeps the keyboard while typing");
    }
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    let mut expected = before.clone();
    expected[0] = 50.0;
    assert_eq!((grid(h.state()), h.state().session.undo_depth()), (expected, undo + 1), "commit changes the starting column in one step");
    h.state_mut().run("edit.undo", json!({})).unwrap();
    assert_eq!(grid(h.state()), before, "undo restores the width");
}

/// The whole app over a short selected document, for the Font and Font Size box step tests.
fn step_harness() -> egui_kittest::Harness<'static, WordApp> {
    let mut app = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Sample\n\nafter")), crate::Services::default());
    app.run("view.commentsPane", json!({"value": false})).unwrap();
    app.run("select.all", json!({})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1600.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    );
    h.run_steps(4);
    h
}

/// The ribbon's box labelled `label` (the topmost: the mini toolbar can show its own) gets the keyboard; returns
/// its centre.
fn focus_ribbon_box(h: &mut egui_kittest::Harness<'_, WordApp>, label: &str) -> egui::Pos2 {
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;

    let node =
        h.query_all_by_role_and_label(Role::TextInput, label).min_by(|a, b| a.rect().min.y.total_cmp(&b.rect().min.y)).expect("the ribbon's box");
    let at = node.rect().center();
    node.focus();
    h.run_steps(2);
    at
}

/// Whether the page has the keyboard.
fn page_has_keyboard(h: &egui_kittest::Harness<'_, WordApp>) -> bool {
    let page = h.state().canvas.widget_id.map(|(id, _)| id);
    h.state().canvas.focused && page.is_some() && h.ctx.memory(|m| m.focused()) == page
}

fn selection_font(h: &egui_kittest::Harness<'_, WordApp>) -> Option<String> {
    wordcraft_engine::cmd::format::state(&h.state().session).get("font").and_then(Value::as_str).map(str::to_owned)
}

/// #9233: Up and Down in the focused Font Size box step the size and leave the box focused, so a second press steps
/// again (from storytold/wordcraft 6cc86be260).
#[test]
fn down_in_the_font_size_box_steps_the_size_again_and_keeps_focus() {
    let mut h = step_harness();
    h.state_mut().run("format.size", json!({"size": 12.0})).unwrap();
    h.run_steps(2);
    let size = |h: &egui_kittest::Harness<'_, WordApp>| wordcraft_engine::cmd::format::state(&h.state().session).get("size").and_then(Value::as_f64);
    focus_ribbon_box(&mut h, "Font Size");
    assert_eq!(size(&h), Some(12.0));
    h.key_press(egui::Key::ArrowDown);
    h.run_steps(3);
    let first = size(&h).expect("a size");
    assert_ne!(first, 12.0, "one Down steps the size");
    h.key_press(egui::Key::ArrowDown);
    h.run_steps(3);
    let second = size(&h).expect("a size");
    assert_ne!(second, first, "a second Down steps again");
    assert!(!page_has_keyboard(&h), "the box keeps the keyboard while stepping");
}

/// #9248: a stray wheel event in the same frame as Enter must not keep focus in the Font Size box (from
/// storytold/wordcraft eaec70d125).
#[test]
fn enter_in_the_font_size_box_returns_focus_even_with_a_stray_wheel_event() {
    let mut h = step_harness();
    focus_ribbon_box(&mut h, "Font Size");
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(2);
    h.event(egui::Event::Text("15".into()));
    h.run_steps(2);
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, 1.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
        source: egui::MouseWheelSource::Trackpad,
    });
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    let st = wordcraft_engine::cmd::format::state(&h.state().session);
    assert_eq!(st.get("size").and_then(Value::as_f64), Some(15.0));
    assert!(page_has_keyboard(&h), "the page has the keyboard after Enter even with a stray wheel event");
}

/// #9247: Up and Down in the focused Font box step the font and leave the box focused, so a second press steps
/// again (from storytold/wordcraft 3c1ea66dd9).
#[test]
fn down_in_the_font_box_steps_the_font_again_and_keeps_focus() {
    let mut h = step_harness();
    focus_ribbon_box(&mut h, "Font");
    let initial = selection_font(&h);
    h.key_press(egui::Key::ArrowDown);
    h.run_steps(3);
    let first = selection_font(&h);
    assert_ne!(first, initial, "one Down steps the font");
    h.key_press(egui::Key::ArrowDown);
    h.run_steps(3);
    let second = selection_font(&h);
    assert_ne!(second, first, "a second Down steps again");
    assert!(!page_has_keyboard(&h), "the box keeps the keyboard while stepping");
}

/// #9247: the wheel over the focused Font box steps the font and leaves the box focused (from storytold/wordcraft
/// 11f830907d).
#[test]
fn the_wheel_in_the_font_box_steps_the_font_and_keeps_focus() {
    let mut h = step_harness();
    let at = focus_ribbon_box(&mut h, "Font");
    let notch = |h: &mut egui_kittest::Harness<'_, WordApp>| {
        h.event(egui::Event::PointerMoved(at));
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, -1.0),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
        });
        h.run_steps(8);
    };
    let initial = selection_font(&h);
    notch(&mut h);
    let first = selection_font(&h);
    assert_ne!(first, initial, "one notch steps the font");
    assert!(!page_has_keyboard(&h), "the box keeps the keyboard while stepping");
    notch(&mut h);
    assert_ne!(selection_font(&h), first, "a second notch steps again");
    assert!(!page_has_keyboard(&h), "the box keeps the keyboard after the second notch");
}

/// #9377 (from storytold/wordcraft b6adce3262): Height preserves automatic rows until the user commits a change, and
/// scrubs live as one step.
#[test]
fn the_height_box_commits_typing_and_scrubs_live() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    use wordcraft_doc::props::HeightRule;
    type Harness = egui_kittest::Harness<'static, WordApp>;

    let mut app = WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    app.run("file.options", json!({"units": "points"})).unwrap();
    app.run("insert.table", json!({"rows": 3, "cols": 2})).unwrap();
    let index = app.session.doc.body.iter().position(|block| block.as_table().is_some()).expect("inserted table");
    let cell = |row| json!({"story": "body", "path": [index, row, 0, 0], "off": 0});
    let select = |app: &mut WordApp, row| {
        app.run("select.range", json!({"anchor": cell(row), "focus": cell(row)})).unwrap();
    };
    select(&mut app, 2);
    app.run("table.rowHeight", json!({"height": 40, "rule": "exact"})).unwrap();
    select(&mut app, 1);
    app.run("table.rowHeight", json!({"height": 30, "rule": "atLeast"})).unwrap();
    app.run("ui.tab", json!({"tab": "Table Layout"})).unwrap();

    let mut h: Harness = egui_kittest::Harness::builder()
        .with_size(vec2(2560.0, 300.0))
        .with_context_setup(|ctx| ctx.set_fonts(crate::theme::font_definitions(false, false)))
        .build_ui_state(|ui, app: &mut WordApp| super::show(app, ui), app);
    h.run_steps(2);
    let frames = |h: &mut Harness, n: usize| h.run_steps(n);
    let rows = |app: &WordApp| {
        app.session.doc.body[index].as_table().unwrap().rows.iter().map(|r| (r.props.height, r.props.height_rule)).collect::<Vec<_>>()
    };
    let before = rows(h.state());
    let undo = h.state().session.undo_depth();
    assert_eq!(before, [(None, HeightRule::Auto), (Some(30.0), HeightRule::AtLeast), (Some(40.0), HeightRule::Exact)]);

    let at = h.get_by_role_and_label(Role::SpinButton, "Height:").rect().center();
    let pointer = |pos, pressed| egui::Event::PointerButton { pos, pressed, button: egui::PointerButton::Primary, modifiers: egui::Modifiers::NONE };
    h.event(egui::Event::PointerMoved(at));
    h.event(pointer(at, true));
    frames(&mut h, 2);
    let mut last = 30.0;
    for distance in [12.0, 24.0] {
        h.event(egui::Event::PointerMoved(at + vec2(distance, 0.0)));
        frames(&mut h, 2);
        let after = rows(h.state());
        let height = after[1].0.expect("scrubbed height");
        assert!(height > last, "each move changes the height before release");
        assert_eq!(after[1].1, HeightRule::AtLeast);
        assert_eq!([after[0], after[2]], [before[0], before[2]]);
        last = height;
    }
    h.event(pointer(at + vec2(24.0, 0.0), false));
    frames(&mut h, 3);
    assert_eq!(rows(h.state())[1], (Some(last), HeightRule::AtLeast));
    assert_eq!(h.state().session.undo_depth(), undo + 1, "one scrub, one undo step");
    h.state_mut().run("edit.undo", json!({})).unwrap();
    assert_eq!(rows(h.state()), before);

    for (row, rule) in [(0, HeightRule::AtLeast), (1, HeightRule::AtLeast), (2, HeightRule::Exact)] {
        select(h.state_mut(), row);
        h.state_mut().run("table.selectRow", json!({})).unwrap();
        frames(&mut h, 2);
        h.get_by_role_and_label(Role::SpinButton, "Height:").click();
        frames(&mut h, 2);
        h.key_press(egui::Key::End);
        h.key_press(egui::Key::Delete);
        frames(&mut h, 2);
        assert_eq!((rows(h.state()), h.state().session.undo_depth()), (before.clone(), undo), "Delete at the end changes nothing");
        h.key_press(egui::Key::Enter);
        frames(&mut h, 3);
        assert_eq!((rows(h.state()), h.state().session.undo_depth()), (before.clone(), undo), "committing unchanged text keeps Auto and undo depth");
        h.get_by_role_and_label(Role::SpinButton, "Height:").click();
        frames(&mut h, 2);

        let type_height = |h: &mut Harness| {
            let focused = h.ctx.memory(|m| m.focused()).expect("Height took keyboard focus");
            h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
            frames(h, 2);
            for digit in ["5", "6"] {
                h.event(egui::Event::Text(digit.into()));
                frames(h, 2);
                assert_eq!((rows(h.state()), h.state().session.undo_depth()), (before.clone(), undo), "typing stays in the draft");
                assert_eq!(h.ctx.memory(|m| m.focused()), Some(focused), "Height keeps the keyboard while typing");
            }
        };
        type_height(&mut h);
        h.key_press(egui::Key::Escape);
        frames(&mut h, 3);
        assert_eq!((rows(h.state()), h.state().session.undo_depth()), (before.clone(), undo), "Escape discards the draft");

        h.get_by_role_and_label(Role::SpinButton, "Height:").click();
        frames(&mut h, 2);
        type_height(&mut h);
        h.key_press(egui::Key::Enter);
        frames(&mut h, 3);
        let mut expected = before.clone();
        expected[row] = (Some(56.0), rule);
        assert_eq!((rows(h.state()), h.state().session.undo_depth()), (expected, undo + 1), "only the selected row changes");
        h.state_mut().run("edit.undo", json!({})).unwrap();
        assert_eq!(rows(h.state()), before, "one Undo restores the original row height and rule");
    }
}
