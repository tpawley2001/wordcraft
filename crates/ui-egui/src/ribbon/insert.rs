use super::common::{mi, mi_icon, stack};
use super::language::mi_check;
use super::{Ui, WordApp, big, group, json, menu_button, small};

/// The basic shapes of Insert › Shapes: tooltip and `insert.shape` kind.
pub(super) const SHAPE_TILES: [(&str, &str); 9] = [
    ("Rectangle", "rectangle"),
    ("Rounded Rectangle", "roundedRectangle"),
    ("Oval", "ellipse"),
    ("Triangle", "triangle"),
    ("Diamond", "diamond"),
    ("Line", "line"),
    ("Arrow", "arrow"),
    ("Star", "star"),
    ("Heart", "heart"),
];

/// Insert › Quick Parts › Document Property, in Word's order: the menu name and the
/// `insert.documentProperty` property, `None` for the cover-page properties (not yet offered).
pub(super) const DOCUMENT_PROPERTIES: [(&str, Option<&str>); 15] = [
    ("Abstract", None),
    ("Author", Some("author")),
    ("Category", Some("category")),
    ("Comments", Some("comments")),
    ("Company", Some("company")),
    ("Company Address", None),
    ("Company E-mail", None),
    ("Company Fax", None),
    ("Company Phone", None),
    ("Keywords", Some("keywords")),
    ("Manager", Some("manager")),
    ("Publish Date", None),
    ("Status", Some("status")),
    ("Subject", Some("subject")),
    ("Title", Some("title")),
];

/// The Document Property submenu: each entry inserts a content control bound to the property;
/// the cover-page properties are shown, disabled.
pub(super) fn document_property_menu(ui: &mut Ui, app: &mut WordApp) {
    for (label, property) in DOCUMENT_PROPERTIES {
        match property {
            Some(p) => mi(ui, app, label, "insert.documentProperty", json!({"property": p})),
            None => {
                ui.add_enabled_ui(false, |ui| mi(ui, app, label, "insert.documentProperty", json!({})));
            }
        }
    }
}

/// Shapes per row of the Insert › Shapes grid.
const SHAPE_TILES_PER_ROW: usize = 5;

/// The basic shapes as a grid of drawn tiles (#4349), each named by its tooltip; a click inserts it.
pub(super) fn shape_gallery(ui: &mut Ui, app: &mut WordApp) {
    use crate::{icons, theme::Tokens};
    use egui::{Rect, Sense, vec2};
    let t = Tokens::get(ui.ctx());
    let enabled = crate::widgets::enabled(app, "insert.shape");
    ui.add_enabled_ui(enabled, |ui| {
        ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
        for row in SHAPE_TILES.chunks(SHAPE_TILES_PER_ROW) {
            ui.horizontal(|ui| {
                for (label, kind) in row {
                    let (r, resp) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::click());
                    let name = crate::tl!(label);
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), name));
                    crate::widgets::bg(ui, r, &resp, false, &t);
                    icons::paint(ui.painter(), Rect::from_center_size(r.center(), vec2(24.0, 24.0)), &format!("shape.{kind}"), t.icon, t.accent);
                    if resp.on_hover_text(name).clicked() {
                        crate::widgets::run_from_ribbon(app, "insert.shape", json!({"kind": kind}));
                        ui.close();
                    }
                }
            });
        }
    });
}

/// Render the Insert ribbon tab controls.
pub(super) fn insert(app: &mut WordApp, ui: &mut Ui) {
    group(ui, "Pages", None, app, |ui, app| {
        stack(ui, |ui| {
            menu_button(
                ui,
                app,
                crate::widgets::MenuButtonOptions::new("coverPage", Some("Cover Page"), "Cover Page", false, "insert.coverPage"),
                |ui, app| {
                    mi(ui, app, "Studio cover", "insert.coverPage", json!({}));
                    gallery_entries(ui, app, "coverPg", "insert.coverPage");
                    ui.separator();
                    mi(ui, app, "Remove Current Cover Page", "insert.removeCoverPage", json!({}));
                    let selected = !app.session.sel.is_collapsed();
                    ui.add_enabled_ui(selected, |ui| {
                        mi(ui, app, "Save Selection to Cover Page Gallery…", "ui.dialog", json!({"name": "newBuildingBlock", "gallery": "coverPg"}))
                    });
                },
            );
            small(ui, app, "blankPage", Some("Blank Page"), "Blank Page", crate::widgets::ButtonAction::new("insert.blankPage", json!({}), false));
            small(ui, app, "pageBreak", Some("Page Break"), "Page Break", crate::widgets::ButtonAction::new("insert.pageBreak", json!({}), false));
        });
    });
    group(ui, "Tables", None, app, |ui, app| {
        menu_button(ui, app, crate::widgets::MenuButtonOptions::new("table", Some("Table"), "Add a Table", true, "insert.table"), |ui, app| {
            crate::dialogs::table_grid_picker(ui, app);
            ui.separator();
            mi(ui, app, "Insert Table…", "ui.dialog", json!({"name": "insertTable"}));
            let drawing = app.canvas.table_tool == Some(crate::table_pen::TableTool::Draw);
            mi_check(ui, app, "Draw Table", drawing, "table.draw", json!({}));
            mi(ui, app, "Convert Text to Table…", "table.fromText", json!({}));
            ui.menu_button(tl!("Quick Tables"), |ui| crate::rtl::root(ui, |ui| quick_tables_items(ui, app)));
        });
    });
    group(ui, "Illustrations", None, app, |ui, app| {
        big(ui, app, "picture", "Pictures", "insert.picture", json!({}), false);
        menu_button(ui, app, crate::widgets::MenuButtonOptions::new("shapes", Some("Shapes"), "Shapes", true, "insert.shape"), |ui, app| {
            shape_gallery(ui, app);
            ui.separator();
            mi_icon(ui, app, "canvas", "New Drawing Canvas", "insert.canvas", json!({}));
            // Connectors: glue their ends to shapes by dragging them (shape.connect).
            for (l, k, arrow) in [
                ("Straight Connector", "straightConnector", "none"),
                ("Straight Arrow Connector", "straightConnector", "end"),
                ("Elbow Connector", "elbowConnector", "none"),
                ("Elbow Arrow Connector", "elbowConnector", "end"),
                ("Curved Connector", "curvedConnector", "none"),
                ("Curved Arrow Connector", "curvedConnector", "end"),
            ] {
                let icon = if arrow == "end" { k.replace("Connector", "ArrowConnector") } else { k.to_string() };
                mi_icon(ui, app, &format!("shape.{icon}"), l, "insert.shape", json!({"kind": k, "arrow": arrow}));
            }
        });
        stack(ui, |ui| {
            small(ui, app, "icons", Some("Icons"), "Icons", crate::widgets::ButtonAction::new("insert.icon", json!({}), false));
            small(ui, app, "smartArt", Some("Diagram"), "Diagram", crate::widgets::ButtonAction::new("insert.smartArt", json!({}), false));
            small(ui, app, "chart", Some("Chart"), "Chart", crate::widgets::ButtonAction::new("insert.chart", json!({}), false));
        });
    });
    group(ui, "Links", None, app, |ui, app| {
        stack(ui, |ui| {
            // A split button, as in Word: the button opens Insert Hyperlink; its menu links to a
            // recent document (named after the file) or opens the same dialog.
            crate::widgets::split_labeled_named_arrow(
                ui,
                app,
                "link",
                "Link",
                crate::widgets::ButtonAction::new("ui.dialog", json!({"name": "link"}), false),
                link_menu,
            );
            small(
                ui,
                app,
                "bookmark",
                Some("Bookmark"),
                "Bookmark",
                crate::widgets::ButtonAction::new("ui.dialog", json!({"name": "bookmark"}), false),
            );
            small(
                ui,
                app,
                "crossRef",
                Some("Cross-reference"),
                "Cross-reference",
                crate::widgets::ButtonAction::new("insert.crossReference", json!({}), false),
            );
        });
    });
    group(ui, "Comments", None, app, |ui, app| {
        big(ui, app, "newComment", "Comment", "review.newComment", json!({}), false);
    });
    group(ui, "Header & Footer", None, app, |ui, app| {
        menu_button(ui, app, crate::widgets::MenuButtonOptions::new("header", Some("Header"), "Header", true, "insert.header"), |ui, app| {
            mi(ui, app, "Blank", "insert.header", json!({"preset": "blank"}));
            mi(ui, app, "Blank (Three Columns)", "insert.header", json!({"preset": "blankThree"}));
            mi(ui, app, "Document Title", "insert.header", json!({"preset": "title"}));
            gallery_entries(ui, app, "hdrs", "insert.header");
            ui.separator();
            mi(ui, app, "Edit Header", "insert.editHeader", json!({}));
            mi(ui, app, "Remove Header", "insert.removeHeader", json!({}));
            let selected = !app.session.sel.is_collapsed();
            ui.add_enabled_ui(selected, |ui| {
                mi(ui, app, "Save Selection to Header Gallery…", "ui.dialog", json!({"name": "newBuildingBlock", "gallery": "hdrs"}))
            });
        });
        menu_button(ui, app, crate::widgets::MenuButtonOptions::new("footer", Some("Footer"), "Footer", true, "insert.footer"), |ui, app| {
            mi(ui, app, "Blank", "insert.footer", json!({"preset": "blank"}));
            mi(ui, app, "Blank (Three Columns)", "insert.footer", json!({"preset": "blankThree"}));
            mi(ui, app, "Page Number", "insert.footer", json!({"preset": "pageNumber"}));
            gallery_entries(ui, app, "ftrs", "insert.footer");
            ui.separator();
            mi(ui, app, "Edit Footer", "insert.editFooter", json!({}));
            mi(ui, app, "Remove Footer", "insert.removeFooter", json!({}));
            let selected = !app.session.sel.is_collapsed();
            ui.add_enabled_ui(selected, |ui| {
                mi(ui, app, "Save Selection to Footer Gallery…", "ui.dialog", json!({"name": "newBuildingBlock", "gallery": "ftrs"}))
            });
        });
        menu_button(
            ui,
            app,
            crate::widgets::MenuButtonOptions::new("pageNumber", Some("Page\nNumber"), "Page Number", true, "insert.pageNumber"),
            |ui, app| {
                ui.menu_button(tl!("Top of Page"), |ui| page_number_items(ui, app, "top", "pgNumT"));
                ui.menu_button(tl!("Bottom of Page"), |ui| page_number_items(ui, app, "bottom", "pgNumB"));
                ui.menu_button(tl!("Page Margins"), |ui| {
                    mi(ui, app, "Left", "insert.pageNumber", json!({"position": "margins", "align": "left"}));
                    mi(ui, app, "Right", "insert.pageNumber", json!({"position": "margins", "align": "right"}));
                    page_number_saved(ui, app, "margins", "pgNumMargins");
                });
                ui.menu_button(tl!("Current Position"), |ui| {
                    mi(ui, app, "Plain Number", "insert.pageNumber", json!({"position": "current"}));
                    mi(ui, app, "Bold Numbers", "insert.pageNumber", json!({"position": "current", "format": "x of y"}));
                    page_number_saved(ui, app, "current", "pgNum");
                });
                mi(ui, app, "Format Page Numbers…", "ui.dialog", json!({"name": "pageNumbers"}));
                mi(ui, app, "Remove Page Numbers", "insert.removePageNumbers", json!({}));
            },
        );
    });
    group(ui, "Text", None, app, |ui, app| {
        menu_button(ui, app, crate::widgets::MenuButtonOptions::new("textBox", Some("Text\nBox"), "Text Box", true, "insert.textBox"), |ui, app| {
            ui.label(tl!("Built-In"));
            mi(ui, app, "Simple Text Box", "insert.textBox", json!({"preset": "simple"}));
            gallery_entries(ui, app, "txtBox", "insert.textBox");
            ui.separator();
            mi(ui, app, "Draw Text Box", "insert.textBox", json!({}));
            let selected = !app.session.sel.is_collapsed();
            ui.add_enabled_ui(selected, |ui| {
                mi(ui, app, "Save Selection to Text Box Gallery…", "ui.dialog", json!({"name": "newBuildingBlock", "gallery": "txtBox"}))
            });
        });
        stack(ui, |ui| {
            menu_button(
                ui,
                app,
                crate::widgets::MenuButtonOptions::new("quickParts", Some("Quick Parts"), "Quick Parts", false, "insert.quickParts"),
                |ui, app| {
                    // This session's building blocks, then the document's own Quick Parts.
                    let mut parts: Vec<String> = app.session.building_blocks.keys().cloned().collect();
                    let mut seen: std::collections::HashSet<String> = parts.iter().cloned().collect();
                    let glossary = app.session.doc.glossary.iter().filter(|e| e.gallery == wordcraft_doc::QUICK_PARTS_GALLERY);
                    parts.extend(glossary.filter(|e| seen.insert(e.name.clone())).map(|e| e.name.clone()));
                    for name in parts {
                        if ui.button(&name).clicked() {
                            let _ = app.run("insert.quickParts", json!({"insert": name}));
                            ui.close();
                        }
                    }
                    // The document's AutoText, and saving the selection to it.
                    ui.menu_button(tl!("AutoText"), |ui| {
                        let auto: Vec<String> = app
                            .session
                            .doc
                            .glossary
                            .iter()
                            .filter(|e| e.gallery == wordcraft_doc::AUTO_TEXT_GALLERY)
                            .map(|e| e.name.clone())
                            .collect();
                        for name in auto {
                            if ui.button(&name).clicked() {
                                let _ = app.run("insert.autoText", json!({"insert": name}));
                                ui.close();
                            }
                        }
                        let selected = !app.session.sel.is_collapsed();
                        ui.add_enabled_ui(selected, |ui| {
                            mi(ui, app, "Save Selection to AutoText Gallery…", "ui.dialog", json!({"name": "newAutoText"}));
                        });
                    });
                    ui.menu_button(tl!("Document Property"), |ui| document_property_menu(ui, app));
                    mi(ui, app, "Field…", "ui.dialog", json!({"name": "field"}));
                    ui.separator();
                    mi(ui, app, "Building Blocks Organizer…", "ui.dialog", json!({"name": "buildingBlocks"}));
                    let selected = !app.session.sel.is_collapsed();
                    ui.add_enabled_ui(selected, |ui| {
                        mi(ui, app, "Save Selection to Quick Part Gallery…", "ui.dialog", json!({"name": "newBuildingBlock"}));
                    });
                },
            );
            menu_button(
                ui,
                app,
                crate::widgets::MenuButtonOptions::new("wordArt", Some("Decorative Text"), "Decorative Text", false, ""),
                |ui, app| crate::wordart_menus::style_gallery(ui, app, "insert.wordArt"),
            );
            menu_button(
                ui,
                app,
                crate::widgets::MenuButtonOptions::new("dropCap", Some("Drop Cap"), "Drop Cap", false, "insert.dropCap"),
                drop_cap_items,
            );
        });
        stack(ui, |ui| {
            small(ui, app, "signature", None, "Signature Line", crate::widgets::ButtonAction::new("insert.signatureLine", json!({}), false));
            small(ui, app, "dateTime", None, "Date & Time", crate::widgets::ButtonAction::new("ui.dialog", json!({"name": "dateTime"}), false));
            // Icon only, like its neighbours; the arrow on the same row keeps the stack's height.
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let action = crate::widgets::ButtonAction::new("insert.object", json!({}), false);
                crate::widgets::split(ui, app, "object", "Object", action, None, object_items);
            });
        });
    });
    group(ui, "Symbols", None, app, |ui, app| {
        crate::equation_tab::insert_button(ui, app);
        menu_button(ui, app, crate::widgets::MenuButtonOptions::new("symbol", Some("Symbol"), "Symbol", true, "insert.symbol"), |ui, app| {
            // Recently used symbols first (their font on hover), then common ones.
            let mut items: Vec<(String, String)> = app.ui.recent_symbols.iter().map(|r| (r.ch.clone(), r.font.clone())).collect();
            for c in [
                "©", "®", "™", "§", "¶", "€", "£", "¥", "°", "±", "≠", "≤", "≥", "÷", "×", "∞", "µ", "α", "β", "π", "Ω", "∑", "√", "→", "←", "✓",
                "★", "♥", "—", "…",
            ] {
                if !items.iter().any(|(ch, f)| ch == c && f.is_empty()) {
                    items.push((c.to_string(), String::new()));
                }
            }
            items.truncate(30);
            crate::rtl::grid(ui, egui::Grid::new("syms"), |ui| {
                for (i, (c, font)) in items.iter().enumerate() {
                    let b = ui.button(egui::RichText::new(c).size(16.0));
                    let b = if font.is_empty() { b } else { b.on_hover_text(font) };
                    if b.clicked() {
                        let params = if font.is_empty() { json!({"char": c}) } else { json!({"char": c, "font": font}) };
                        if app.run("insert.symbol", params).is_ok() {
                            crate::dialogs_insert::remember_symbol(app, c, font);
                        }
                        ui.close();
                    }
                    if i % 6 == 5 {
                        ui.end_row();
                    }
                }
            });
            ui.separator();
            mi(ui, app, "More Symbols…", "ui.dialog", json!({"name": "symbol"}));
        });
    });
}

/// What a Drop Cap menu choice sends: the position, and `keep` so each selected paragraph that has
/// a drop cap keeps its own lines, distance and font (None takes it all away).
pub(super) fn drop_cap_payload(position: &str) -> serde_json::Value {
    if position == "none" { json!({"position": position}) } else { json!({"position": position, "keep": true}) }
}

/// Insert › Table › Quick Tables: the built-in tables, the document's own Tables gallery entries
/// and Save Selection to Quick Tables Gallery… (with a selection only).
pub(super) fn quick_tables_items(ui: &mut Ui, app: &mut WordApp) {
    mi(ui, app, "Calendar 1", "table.quick", json!({"kind": "calendar1"}));
    mi(ui, app, "Calendar 2", "table.quick", json!({"kind": "calendar2"}));
    mi(ui, app, "Calendar 3", "table.quick", json!({"kind": "calendar3"}));
    mi(ui, app, "Calendar 4", "table.quick", json!({"kind": "calendar4"}));
    mi(ui, app, "Double Table", "table.quick", json!({"kind": "doubleTable"}));
    mi(ui, app, "Matrix", "table.quick", json!({"kind": "matrix"}));
    mi(ui, app, "Tabular List", "table.quick", json!({"kind": "tabular"}));
    mi(ui, app, "With Subheads 1", "table.quick", json!({"kind": "withSubheads1"}));
    mi(ui, app, "With Subheads 2", "table.quick", json!({"kind": "withSubheads2"}));
    gallery_entries(ui, app, "tbls", "table.quick");
    ui.separator();
    let selected = !app.session.sel.is_collapsed();
    ui.add_enabled_ui(selected, |ui| {
        mi(ui, app, "Save Selection to Quick Tables Gallery…", "ui.dialog", json!({"name": "newBuildingBlock", "gallery": "tbls"}))
    });
}

/// Insert › Drop Cap's menu (#2601): None, Dropped and In margin (the current one checked),
/// then the Drop Cap dialog.
fn drop_cap_items(ui: &mut Ui, app: &mut WordApp) {
    let state = wordcraft_engine::cmd::insert::drop_cap_state(&app.session);
    for (label, v) in [("None", "none"), ("Dropped", "dropped"), ("In margin", "margin")] {
        mi_check(ui, app, label, state.position == v, "insert.dropCap", drop_cap_payload(v));
    }
    ui.separator();
    mi(ui, app, "Drop Cap Options…", "ui.dialog", json!({"name": "dropCap"}));
}

/// Insert › Text › Object's menu: the Object dialog, then Text from File (a file picker on the
/// desktop when no path is given).
pub(super) fn object_items(ui: &mut Ui, app: &mut WordApp) {
    mi(ui, app, "Object…", "insert.object", json!({}));
    mi(ui, app, "Text from File…", "insert.textFromFile", json!({}));
}

/// Page Number › Top of Page / Bottom of Page: Plain Number 1-3 (left, centre, right), Bold
/// Numbers 1-3 (Page X of Y), then the document's own entries and Save Selection.
pub(super) fn page_number_items(ui: &mut Ui, app: &mut WordApp, position: &str, gallery: &str) {
    for (label, align) in [("Plain Number 1", "left"), ("Plain Number 2", "center"), ("Plain Number 3", "right")] {
        mi(ui, app, label, "insert.pageNumber", json!({"position": position, "align": align}));
    }
    for (label, align) in [("Bold Numbers 1", "left"), ("Bold Numbers 2", "center"), ("Bold Numbers 3", "right")] {
        mi(ui, app, label, "insert.pageNumber", json!({"position": position, "align": align, "format": "x of y"}));
    }
    page_number_saved(ui, app, position, gallery);
}

/// The end of a Page Number submenu: the document's entries in `gallery`, inserted at
/// `position`, then Save Selection as Page Number… (enabled with a selection).
fn page_number_saved(ui: &mut Ui, app: &mut WordApp, position: &str, gallery: &str) {
    gallery_entries_with(ui, app, gallery, "insert.pageNumber", &json!({"position": position}));
    ui.separator();
    let selected = !app.session.sel.is_collapsed();
    let label = match position {
        "top" => "Save Selection as Page Number (Top)",
        "bottom" => "Save Selection as Page Number (Bottom)",
        _ => "Save Selection as Page Number",
    };
    ui.add_enabled_ui(selected, |ui| mi(ui, app, label, "ui.dialog", json!({"name": "newBuildingBlock", "gallery": gallery})));
}

/// The document's own entries in building-block gallery `gallery`, sorted by name, each running
/// `cmd` with its name (`{"entry": name}`).
pub(super) fn gallery_entries(ui: &mut Ui, app: &mut WordApp, gallery: &str, cmd: &str) {
    gallery_entries_with(ui, app, gallery, cmd, &json!({}));
}

/// [`gallery_entries`] with `extra` params sent alongside the entry's name.
fn gallery_entries_with(ui: &mut Ui, app: &mut WordApp, gallery: &str, cmd: &str, extra: &serde_json::Value) {
    let mut names: Vec<String> = app.session.doc.glossary.iter().filter(|e| e.gallery == gallery).map(|e| e.name.clone()).collect();
    names.sort_by_cached_key(|n| n.to_lowercase());
    names.dedup();
    for name in names {
        if ui.button(&name).clicked() {
            let mut params = extra.clone();
            if let Some(map) = params.as_object_mut() {
                map.insert("entry".into(), name.into());
            }
            crate::widgets::run_from_ribbon(app, cmd, params);
            ui.close();
        }
    }
}

/// Insert › Link's arrow menu: Recent Items (the recent documents, most recent first), each
/// inserting a link to the file named after it, then Insert Link….
fn link_menu(ui: &mut egui::Ui, app: &mut WordApp) {
    ui.label(egui::RichText::new(tl!("Recent Items")).small().weak());
    let recent: Vec<(String, String)> = app
        .ui
        .recent
        .iter()
        .take(10)
        .map(|path| {
            let name = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.clone());
            (path.clone(), name)
        })
        .collect();
    if recent.is_empty() {
        ui.label(egui::RichText::new(tl!("No recent items")).weak());
    }
    let enabled = crate::widgets::enabled(app, "insert.link");
    for (path, name) in recent {
        let resp = ui.add_enabled(enabled, link_menu_item(ui, &name)).on_hover_text(&path);
        if resp.clicked() {
            crate::widgets::run_from_ribbon(app, "insert.link", json!({"url": path, "text": name}));
            ui.close();
        }
    }
    ui.separator();
    let enabled = crate::widgets::enabled(app, "ui.dialog");
    if ui.add_enabled(enabled, link_menu_item(ui, tl!("Insert Link…"))).clicked() {
        crate::widgets::run_from_ribbon(app, "ui.dialog", json!({"name": "link"}));
        ui.close();
    }
}

/// An item of the Link menu, which has no shortcuts: named by its text alone.
fn link_menu_item<'a>(ui: &egui::Ui, text: &'a str) -> egui::Button<'a> {
    if crate::rtl::flows(ui) { crate::rtl::menu_item(ui, text, "", 200.0) } else { egui::Button::new(text).min_size(egui::vec2(200.0, 0.0)) }
}
