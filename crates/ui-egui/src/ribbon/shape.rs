use super::arrange::{align_menu, position_menu, rotate_menu, rotation_field, wrap_menu};
use super::common::{mi, size_field, stack, weight_menu};
use super::language::mi_check;
use super::{Target, Ui, WordApp, big, group, json, menu_button, small, vec2};

/// Shape Fill › Gradient: No Gradient, Light and Dark Variations of the shape's colour, More
/// Gradients… (the Format Shape pane).
pub(crate) fn gradient_menu(ui: &mut Ui, app: &mut WordApp, fill: Option<&wordcraft_doc::fill::Fill>) {
    use wordcraft_engine::cmd::shape_fill;
    let pos = wordcraft_engine::cmd::objects::selected(&app.session).map(|(p, _)| p);
    let main = match (fill, &pos) {
        (Some(f), Some(p)) => crate::format_shape::variation_base(ui.ctx(), p, f),
        (Some(f), None) => f.main_color(),
        _ => app.session.doc.settings.theme_colors.get(4).copied().unwrap_or(wordcraft_doc::Rgb(68, 114, 196)),
    };
    // No Gradient: the shape's colour, solid.
    ui.label(egui::RichText::new(tl!("No Gradient")).small().weak());
    if crate::format_shape::swatch(ui, &wordcraft_doc::fill::Fill::solid(main), "No Gradient") {
        let _ = app.run("shape.fill", json!({"color": main.hex()}));
        ui.close();
    }
    for (title, tiles) in ["Light Variations", "Dark Variations"].into_iter().zip(shape_fill::variations(main)) {
        ui.label(egui::RichText::new(tl!(title)).small().weak());
        crate::rtl::grid(ui, egui::Grid::new(title).spacing(vec2(4.0, 4.0)), |ui| {
            for (i, (f, name)) in tiles.iter().enumerate() {
                if crate::format_shape::swatch(ui, f, name) {
                    let _ = app.run("shape.fill", shape_fill::params(Some(f)));
                    if let (Some(p), Some(Some(now))) = (pos.clone(), crate::format_shape::current(app)) {
                        crate::format_shape::remember_variation(ui.ctx(), p, now, main);
                    }
                    ui.close();
                }
                if i % 5 == 4 {
                    ui.end_row();
                }
            }
        });
    }
    ui.separator();
    if ui.button(tl!("More Gradients…")).clicked() {
        let _ = app.run("view.formatShapePane", json!({"value": true}));
        ui.close();
    }
}

/// The outline (colour, width) Shape Outline changes: the selected shape's, or the selected
/// drawing canvas's border.
pub(super) fn selected_outline(s: &wordcraft_engine::Session) -> Option<(wordcraft_doc::Rgb, f32)> {
    match wordcraft_engine::cmd::objects::selected(s)?.1 {
        wordcraft_doc::para::InlineObject::Shape { stroke, stroke_width, .. } => stroke.map(|c| (c, stroke_width)),
        o => o.canvas_style().and_then(|c| c.stroke.map(|stroke| (stroke, c.stroke_width))),
    }
}

/// Shape Outline › Weight: a new weight keeps the outline's colour (black when it has none).
pub(super) fn shape_weight_menu(ui: &mut Ui, app: &mut WordApp) {
    let outline = selected_outline(&app.session);
    let color = outline.map_or(wordcraft_doc::Rgb::BLACK, |o| o.0).hex();
    weight_menu(ui, app, "shape.outline", outline.map(|o| o.1), |w| json!({"color": color, "width": w}));
}

/// Shape Format: fill, outline and effects of the selected shape, and its arrangement.
pub(super) fn shape_format(app: &mut WordApp, ui: &mut Ui) {
    let (glow_size, fill) = match wordcraft_engine::cmd::objects::selected(&app.session) {
        Some((_, wordcraft_doc::para::InlineObject::Shape { effects, fill, .. })) => (effects.glow.map(|g| g.size), fill),
        Some((_, o)) => (None, o.canvas_style().and_then(|c| c.fill.clone())),
        _ => (None, None),
    };
    let theme = app.session.doc.settings.theme_colors.clone();
    group(ui, "Shape Styles", None, app, |ui, app| {
        stack(ui, |ui| {
            menu_button(
                ui,
                app,
                crate::widgets::MenuButtonOptions::new("shading", Some("Shape Fill"), "Shape Fill", false, "shape.fill"),
                |ui, app| {
                    mi(ui, app, "No Color", "shape.fill", json!({"color": null}));
                    crate::colors::menu(ui, app, &theme, Target::cmd("shape.fill"));
                    ui.separator();
                    mi(ui, app, "Picture…", "shape.fill", json!({"picture": {}}));
                    ui.menu_button(tl!("Gradient"), |ui| gradient_menu(ui, app, fill.as_ref()));
                },
            );
            menu_button(
                ui,
                app,
                crate::widgets::MenuButtonOptions::new("pen", Some("Shape Outline"), "Shape Outline", false, "shape.outline"),
                |ui, app| {
                    mi(ui, app, "No Color", "shape.outline", json!({"color": null}));
                    crate::colors::menu(ui, app, &theme, Target::cmd("shape.outline"));
                    ui.separator();
                    ui.menu_button(tl!("Weight"), |ui| shape_weight_menu(ui, app));
                },
            );
            menu_button(
                ui,
                app,
                crate::widgets::MenuButtonOptions::new(
                    "shapeEffects",
                    Some("Shape Effects"),
                    "Shadow, reflection, glow, soft edges and bevel",
                    false,
                    "shape.effects",
                ),
                |ui, app| shape_effects_menu(ui, app, &theme, glow_size),
            );
        });
    });
    alt_text_group(ui, app);
    if wordcraft_engine::cmd::canvas::selected_canvas(&app.session).is_some() {
        group(ui, "Drawing Canvas", None, app, |ui, app| {
            menu_button(ui, app, crate::widgets::MenuButtonOptions::new("canvas", Some("Drawing\nCanvas"), "Drawing Canvas", true, ""), |ui, app| {
                mi(ui, app, "Fit", "canvas.fit", json!({}));
                mi(ui, app, "Expand", "canvas.expand", json!({}));
                ui.menu_button(tl!("Scale Drawing"), |ui| {
                    for pct in [50, 75, 125, 150, 200] {
                        mi(ui, app, &format!("{pct}%"), "canvas.scale", json!({"factor": pct as f32 / 100.0}));
                    }
                });
            });
        });
    }
    group(ui, "Decorative Text Styles", None, app, |ui, app| {
        menu_button(ui, app, crate::widgets::MenuButtonOptions::new("wordArt", Some("Styles"), "Decorative Text Styles", true, ""), |ui, app| {
            crate::wordart_menus::style_gallery(ui, app, "wordArt.style")
        });
        stack(ui, |ui| {
            menu_button(ui, app, crate::widgets::MenuButtonOptions::new("textFill", Some("Text Fill"), "Text Fill", false, ""), |ui, app| {
                crate::wordart_menus::fill_menu(ui, app, &theme)
            });
            let outline = crate::wordart_menus::current_outline(app);
            menu_button(
                ui,
                app,
                crate::widgets::MenuButtonOptions::new("textOutline", Some("Text Outline"), "Text Outline", false, ""),
                |ui, app| crate::wordart_menus::outline_menu(ui, app, &theme, outline),
            );
            menu_button(ui, app, crate::widgets::MenuButtonOptions::new("transform", Some("Text Effects"), "Text Effects", false, ""), |ui, app| {
                crate::wordart_menus::effects_menu(ui, app, &theme, true)
            });
        });
    });
    shape_text_group(app, ui);
    group(ui, "Arrange", None, app, |ui, app| {
        position_menu(ui, app);
        wrap_menu(ui, app);
        stack(ui, |ui| {
            rotate_menu(ui, app, Some("Rotate"));
            align_menu(ui, app, Some("Align"));
        });
    });
    group(ui, "Size", None, app, |ui, app| {
        let (w0, h0) =
            wordcraft_engine::cmd::objects::selected(&app.session).and_then(|(_, o)| o.frame().map(|(w, h, _)| (w, h))).unwrap_or((0.0, 0.0));
        // As Picture Format › Size, each side on its own.
        stack(ui, |ui| {
            crate::widgets::row(ui, |ui| {
                for (label, key, v0) in [("W:", "width", w0), ("H:", "height", h0)] {
                    let hint = tl!("Type a size in any unit, such as 3 cm or 300 px.");
                    if let Some(v) = size_field(ui, app, label, v0, egui::Id::unique(("shape_size_field", key)), hint) {
                        let _ = app.run("picture.size", json!({key: v, "lockAspect": false}));
                    }
                }
            });
            ui.add_space(2.0);
            crate::widgets::row(ui, |ui| rotation_field(ui, app));
        });
    });
}

/// Shape Format › Text: the text box's Text Direction and Align Text, and Create Link (Break Link
/// once it is linked to another box).
fn shape_text_group(app: &mut WordApp, ui: &mut Ui) {
    use wordcraft_doc::props::{TextVert, VAlign};
    let target = wordcraft_engine::cmd::objects::text_box_target(&app.session);
    let body = target.and_then(|(_, id)| app.session.doc.parts.get(&id).map(|p| p.body)).unwrap_or_default();
    group(ui, "Text", None, app, |ui, app| {
        stack(ui, |ui| {
            menu_button(
                ui,
                app,
                crate::widgets::MenuButtonOptions::new("textDirection", Some("Text Direction"), "Text Direction", false, ""),
                |ui, app| {
                    for (label, vert) in [
                        ("Horizontal", TextVert::Horz),
                        ("Rotate all text 90°", TextVert::Vert),
                        ("Rotate all text 270°", TextVert::Vert270),
                        ("Stacked", TextVert::Stacked),
                    ] {
                        mi_check(ui, app, label, body.vert == vert, "shape.textDirection", json!({"dir": vert.ooxml()}));
                    }
                },
            );
            menu_button(ui, app, crate::widgets::MenuButtonOptions::new("alignText", Some("Align Text"), "Align Text", false, ""), |ui, app| {
                for (label, anchor) in [("Top", VAlign::Top), ("Middle", VAlign::Center), ("Bottom", VAlign::Bottom)] {
                    mi_check(ui, app, label, body.anchor == anchor, "shape.alignText", json!({"anchor": wordcraft_doc::props::anchor_ooxml(anchor)}));
                }
            });
            if body.next.is_some() {
                small(
                    ui,
                    app,
                    "textBoxUnlink",
                    Some("Break Link"),
                    "Break Link",
                    crate::widgets::ButtonAction::new("shape.breakLink", json!({}), false),
                );
            } else {
                let waiting = app.canvas.link_from.is_some();
                small(
                    ui,
                    app,
                    "textBoxLink",
                    Some("Create Link"),
                    "Create Link",
                    crate::widgets::ButtonAction::new("ui.linkTextBox", json!({}), waiting),
                );
            }
        });
    });
}

/// Picture/Shape Format › Accessibility: Alt Text opens the Alt Text pane.
pub(super) fn alt_text_group(ui: &mut Ui, app: &mut WordApp) {
    group(ui, "Accessibility", None, app, |ui, app| {
        big(ui, app, "altText", "Alt\nText", "view.altTextPane", json!({"value": true}), false);
    });
}

/// Shape Effects › Shadow: No Shadow, the Outer presets, then the Inner ones (the current one
/// checked). Word gives a shape one or the other: `shape.effects` swaps them.
pub(crate) fn shadow_items(ui: &mut Ui, app: &mut WordApp) {
    use wordcraft_doc::effects::{INNER_SHADOW_PRESETS, InnerShadow, SHADOW_PRESETS};
    let inner = match wordcraft_engine::cmd::objects::selected(&app.session) {
        Some((_, wordcraft_doc::para::InlineObject::Shape { effects, .. })) => effects.inner_shadow,
        _ => None,
    };
    mi(ui, app, "No Shadow", "shape.effects", json!({"shadow": null}));
    ui.separator();
    for (id, label) in SHADOW_PRESETS {
        mi(ui, app, label, "shape.effects", json!({"shadow": id}));
    }
    ui.separator();
    ui.label(egui::RichText::new(tl!("Inner")).small().weak());
    for (id, label) in INNER_SHADOW_PRESETS {
        let on = inner.is_some() && inner == InnerShadow::preset(id);
        mi_check(ui, app, label, on, "shape.effects", json!({"innerShadow": id}));
    }
    ui.separator();
    ui.label(egui::RichText::new(tl!("Perspective")).small().weak());
    let outer = match wordcraft_engine::cmd::objects::selected(&app.session) {
        Some((_, wordcraft_doc::para::InlineObject::Shape { effects, .. })) => effects.shadow,
        _ => None,
    };
    for (id, label) in wordcraft_doc::effects::PERSPECTIVE_SHADOW_PRESETS {
        let on = outer.is_some() && outer == wordcraft_doc::effects::Shadow::preset(id);
        mi_check(ui, app, label, on, "shape.effects", json!({"shadow": id}));
    }
}

/// Shape Format › Shape Effects: Shadow, Reflection, Glow, Soft Edges, Bevel and 3-D Rotation, each with presets, a
/// "No …" entry and, last, its Options… item (the Format Shape pane at that section).
pub(super) fn shape_effects_menu(ui: &mut Ui, app: &mut WordApp, theme: &[wordcraft_doc::Rgb], glow_size: Option<f32>) {
    for (label, section) in EFFECT_MENUS {
        ui.menu_button(tl!(label), |ui| effect_submenu(ui, app, theme, glow_size, section));
    }
}

/// The Shape Effects submenus: label and the Format Shape pane section their Options… opens.
pub(crate) const EFFECT_MENUS: [(&str, &str); 6] = [
    ("Shadow", "shadow"),
    ("Reflection", "reflection"),
    ("Glow", "glow"),
    ("Soft Edges", "softEdges"),
    ("Bevel", "threeDFormat"),
    ("3-D Rotation", "threeDRotation"),
];

/// One Shape Effects submenu (`section` as in [`EFFECT_MENUS`]): its presets, then Options….
pub(crate) fn effect_submenu(ui: &mut Ui, app: &mut WordApp, theme: &[wordcraft_doc::Rgb], glow_size: Option<f32>, section: &str) {
    let options = match section {
        "shadow" => {
            shadow_items(ui, app);
            "Shadow Options…"
        }
        "reflection" => {
            reflection_items(ui, app);
            "Reflection Options…"
        }
        "glow" => {
            glow_items(ui, app, theme, glow_size);
            "Glow Options…"
        }
        "threeDFormat" => {
            bevel_items(ui, app);
            "3-D Options…"
        }
        "threeDRotation" => {
            rotation_items(ui, app);
            "3-D Rotation Options…"
        }
        _ => {
            soft_edge_items(ui, app);
            "Soft Edges Options…"
        }
    };
    ui.separator();
    mi(ui, app, options, "view.formatShapePane", json!({"value": true, "section": section}));
}

/// Shape Effects › Reflection: No Reflection and Word's Reflection Variations.
pub(crate) fn reflection_items(ui: &mut Ui, app: &mut WordApp) {
    mi(ui, app, "No Reflection", "shape.effects", json!({"reflection": "none"}));
    ui.separator();
    ui.label(tl!("Reflection Variations"));
    // Word's 3×3 grid: tight, half and full reflection, each touching, 4 pt and 8 pt away.
    for row in wordcraft_doc::wordart::REFLECTION_PRESETS.chunks(3) {
        ui.horizontal(|ui| {
            for (id, label) in row {
                mi(ui, app, label, "shape.effects", json!({"reflection": id}));
            }
        });
    }
}

/// Shape Effects › Glow: No Glow, the Glow Variations and Glow Colors.
pub(crate) fn glow_items(ui: &mut Ui, app: &mut WordApp, theme: &[wordcraft_doc::Rgb], glow_size: Option<f32>) {
    mi(ui, app, "No Glow", "shape.effects", json!({"glow": null}));
    ui.separator();
    if let Some(g) = crate::wordart_menus::glow_variations(ui, theme) {
        crate::widgets::run_from_ribbon(app, "shape.effects", crate::wordart_menus::glow_params(g));
        ui.close();
    }
    ui.separator();
    ui.menu_button(tl!("Glow Colors"), |ui| {
        let target = Target::at("shape.effects", json!({"glow": {"color": null, "size": glow_size.unwrap_or(8.0)}}), "/glow/color");
        crate::colors::menu(ui, app, theme, target);
    });
}

/// Shape Effects › Bevel: No Bevel and Word's 12 bevel presets, the current one checked.
pub(crate) fn bevel_items(ui: &mut Ui, app: &mut WordApp) {
    mi(ui, app, "No Bevel", "shape.effects", json!({"bevel": null}));
    ui.separator();
    ui.label(egui::RichText::new(tl!("Bevel")).small().weak());
    let current = match wordcraft_engine::cmd::objects::selected(&app.session) {
        Some((_, wordcraft_doc::para::InlineObject::Shape { effects, .. })) => effects.bevel.map(|b| b.preset),
        _ => None,
    };
    crate::rtl::grid(ui, egui::Grid::new("bevelPresets").spacing(vec2(4.0, 4.0)), |ui| {
        let enabled = crate::widgets::enabled(app, "shape.effects");
        for (i, (preset, id, label)) in wordcraft_doc::effects::BEVEL_PRESETS.into_iter().enumerate() {
            let button = egui::Button::selectable(current == Some(preset), tl!(label)).min_size(vec2(96.0, 22.0));
            if ui.add_enabled(enabled, button).clicked() {
                crate::widgets::run_from_ribbon(app, "shape.effects", json!({"bevel": id}));
                ui.close();
            }
            if i % 3 == 2 {
                ui.end_row();
            }
        }
    });
}

/// Shape Effects › 3-D Rotation: No Rotation and Word's Parallel, Perspective and Oblique presets.
/// A preset replaces any custom X/Y/Z rotation and perspective, keeping depth, bevels, material
/// and lighting; the preset the shape has without a custom rotation is checked.
pub(crate) fn rotation_items(ui: &mut Ui, app: &mut WordApp) {
    use wordcraft_doc::effects::CameraPreset;
    let preset = |id: &str| json!({"three_d": {"preset": id, "x": 0, "y": 0, "z_rot": 0, "perspective": null}});
    let current = match wordcraft_engine::cmd::objects::selected(&app.session) {
        Some((_, wordcraft_doc::para::InlineObject::Shape { effects, .. })) => {
            effects.three_d.filter(|d| d.camera.rot.is_none()).map(|d| d.camera.preset)
        }
        _ => None,
    };
    mi(ui, app, "No Rotation", "shape.effects", preset(CameraPreset::OrthographicFront.id()));
    let mut group = "";
    for (g, camera, label) in wordcraft_doc::effects::ROTATION_PRESETS {
        if g != group {
            group = g;
            ui.separator();
            ui.label(egui::RichText::new(tl!(g)).small().weak());
        }
        mi_check(ui, app, label, current == Some(camera), "shape.effects", preset(camera.id()));
    }
}

/// Shape Effects › Soft Edges: No Soft Edges and Word's radii.
pub(crate) fn soft_edge_items(ui: &mut Ui, app: &mut WordApp) {
    mi(ui, app, "No Soft Edges", "shape.effects", json!({"softEdge": null}));
    ui.separator();
    for r in [1.0, 2.5, 5.0, 10.0, 25.0, 50.0] {
        mi(ui, app, &format!("{r} pt"), "shape.effects", json!({"softEdge": r}));
    }
}
