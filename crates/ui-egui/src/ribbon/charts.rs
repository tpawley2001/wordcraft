use super::common::{graphic_size, mi, stack};
use super::language::{mi_check, mi_check_if};
use super::{Rect, Sense, Stroke, Tokens, Ui, WordApp, big, group, json, menu_button, pos2, small, vec2};

/// SmartArt Design: the selected graphic's items (Add Shape, Add Bullet, Promote, Demote, Text Pane), its
/// layout (a gallery of previews), its colours and Reset.
pub(super) fn smart_art_design(app: &mut WordApp, ui: &mut Ui) {
    use wordcraft_doc::smart_art::{SmartArtColors, SmartArtLayout};
    let Some(g) = wordcraft_engine::cmd::smart_art::selected_smart_art(&app.session) else { return };
    let theme = app.session.doc.settings.theme_colors.clone();
    // The Text Pane's current item, else the last.
    let current = app.smart_art_item.filter(|i| *i < g.items.len());
    group(ui, "Create Graphic", None, app, |ui, app| {
        let at = |position: &str| match current {
            Some(i) => json!({"index": i, "position": position}),
            None => json!({"position": position}),
        };
        // A split button, as in Word: the icon adds a shape after; the menu offers the four places.
        let action = crate::widgets::SplitAction { id: "smartArt.addShape", params: at("after"), tip: "Add Shape After", menu: "Add Shape" };
        crate::widgets::big_split(ui, app, "addShape", "Add\nShape", action, |ui, app| {
            mi(ui, app, "Add Shape After", "smartArt.addShape", at("after"));
            mi(ui, app, "Add Shape Before", "smartArt.addShape", at("before"));
            mi(ui, app, "Add Shape Above", "smartArt.addShape", at("above"));
            mi(ui, app, "Add Shape Below", "smartArt.addShape", at("below"));
        });
        stack(ui, |ui| {
            let idx = current.map_or(json!({}), |i| json!({"index": i}));
            small(
                ui,
                app,
                "addBullet",
                Some("Add Bullet"),
                "Add Bullet",
                crate::widgets::ButtonAction::new("smartArt.addBullet", idx.clone(), false),
            );
            small(ui, app, "promote", Some("Promote"), "Promote", crate::widgets::ButtonAction::new("smartArt.promote", idx.clone(), false));
            small(ui, app, "demote", Some("Demote"), "Demote", crate::widgets::ButtonAction::new("smartArt.demote", idx, false));
            small(
                ui,
                app,
                "textPane",
                Some("Text Pane"),
                "Text Pane",
                crate::widgets::ButtonAction::new("smartArt.textPane", json!({}), app.session.view.smart_art_pane),
            );
        });
    });
    group(ui, "Layouts", None, app, |ui, app| {
        let t = Tokens::get(ui.ctx());
        crate::rtl::Table::new("smart_art_layout_gallery").columns(0).spacing(vec2(2.0, 2.0)).show(ui, |table| {
            for layouts in SmartArtLayout::ALL.chunks(4) {
                table.row(|row| {
                    for layout in layouts.iter().copied() {
                        row.cell(|ui| {
                            let (r, resp) = ui.allocate_exact_size(vec2(46.0, 31.0), Sense::click());
                            let on = g.layout == layout;
                            let fill = if on {
                                t.checked
                            } else if resp.hovered() {
                                t.hover
                            } else {
                                t.ribbon
                            };
                            ui.painter().rect(r, 3.0, fill, Stroke::new(1.0, if on { t.accent } else { t.border }), egui::StrokeKind::Inside);
                            crate::widgets::focus_ring_with(ui, r, &resp, 3, t.focus);
                            crate::dialogs_smart_art::preview(ui.painter(), r.shrink(2.0), layout, g.colors, &theme, t.text_dim);
                            if resp.on_hover_text(tl!(layout.label())).clicked() && !on {
                                let _ = app.run("smartArt.layout", json!({"layout": layout.id()}));
                            }
                        });
                    }
                });
            }
        });
    });
    group(ui, "Diagram Styles", None, app, |ui, app| {
        menu_button(
            ui,
            app,
            crate::widgets::MenuButtonOptions::new("smartArtColors", Some("Change\nColors"), "Change Colors", true, ""),
            |ui, app| {
                let custom = g.has_custom_colors();
                for colors in SmartArtColors::ALL {
                    let on = g.colors == colors && !custom;
                    let resp = ui.add(egui::Button::new(crate::dialogs_smart_art::colors_label(colors)).selected(on).min_size(vec2(200.0, 24.0)));
                    let sw = Rect::from_min_size(pos2(resp.rect.right() - 74.0, resp.rect.center().y - 6.0), vec2(66.0, 12.0));
                    crate::dialogs_smart_art::swatches(ui.painter(), sw, colors, &theme);
                    if resp.clicked() {
                        let _ = app.run("smartArt.colors", json!({"variant": colors.id()}));
                        ui.close();
                    }
                }
                // Active while items carry their own colours; set in the Text Pane.
                let resp = ui.add_enabled(custom, egui::Button::new(tl!("Custom")).selected(custom).min_size(vec2(200.0, 24.0)));
                let sw = Rect::from_min_size(pos2(resp.rect.right() - 74.0, resp.rect.center().y - 6.0), vec2(66.0, 12.0));
                crate::dialogs_smart_art::custom_swatches(ui.painter(), sw, &g, &theme);
                if !custom {
                    resp.on_disabled_hover_text(tl!("Set the colors in the Text Pane to use custom colors."));
                }
            },
        );
    });
    group(ui, "Reset", None, app, |ui, app| {
        big(ui, app, "resetGraphic", "Reset\nGraphic", "smartArt.reset", json!({}), false);
    });
    graphic_size(ui, app);
}

/// Chart Design: the selected chart's elements (title, legend, data labels, data table, error
/// bars, axis titles, gridlines, lines, trendline, up/down bars), its data and type,
/// and its size.
pub(super) fn chart_design(app: &mut WordApp, ui: &mut Ui) {
    let Some(chart) = wordcraft_engine::cmd::chart::selected_chart(&app.session) else { return };
    group(ui, "Chart Layouts", None, app, |ui, app| {
        menu_button(ui, app, crate::widgets::MenuButtonOptions::new("chartTitle", Some("Chart Title"), "Chart Title", true, ""), |ui, app| {
            mi_check(ui, app, "None", chart.title.is_none(), "chart.title", json!({"text": null}));
            let text = chart.title.clone().unwrap_or_else(|| tl!("Chart Title").to_string());
            mi_check(ui, app, "Above Chart", chart.title.is_some(), "chart.title", json!({"text": text}));
        });
        menu_button(ui, app, crate::widgets::MenuButtonOptions::new("legend", Some("Legend"), "Legend", true, ""), |ui, app| {
            mi_check(ui, app, "None", chart.legend.is_none(), "chart.legend", json!({"pos": "none"}));
            for (label, pos) in [
                ("Right", wordcraft_doc::chart::LegendPos::Right),
                ("Top", wordcraft_doc::chart::LegendPos::Top),
                ("Left", wordcraft_doc::chart::LegendPos::Left),
                ("Bottom", wordcraft_doc::chart::LegendPos::Bottom),
            ] {
                mi_check(ui, app, label, chart.legend == Some(pos), "chart.legend", json!({"pos": pos.id()}));
            }
        });
        menu_button(ui, app, crate::widgets::MenuButtonOptions::new("dataLabels", Some("Data Labels"), "Data Labels", true, ""), |ui, app| {
            mi_check(ui, app, "None", !chart.data_labels, "chart.dataLabels", json!({"on": false}));
            mi_check(ui, app, "Show", chart.data_labels, "chart.dataLabels", json!({"on": true}));
        });
        let k = chart.kind;
        menu_button(ui, app, crate::widgets::MenuButtonOptions::new("dataTable", Some("Data Table"), "Data Table", true, ""), |ui, app| {
            let (on, t) = (k.takes_data_table(), chart.data_table);
            mi_check_if(ui, app, "None", t.is_none(), on, "chart.dataTable", json!({"show": "none"}));
            mi_check_if(ui, app, "With Legend Keys", t.is_some_and(|t| t.keys), on, "chart.dataTable", json!({"show": "keys"}));
            mi_check_if(ui, app, "No Legend Keys", t.is_some_and(|t| !t.keys), on, "chart.dataTable", json!({"show": "noKeys"}));
        });
        menu_button(ui, app, crate::widgets::MenuButtonOptions::new("errorBars", Some("Error Bars"), "Error Bars", true, ""), |ui, app| {
            use wordcraft_doc::chart::ErrorBars;
            let on = k.takes_error_bars();
            mi_check_if(ui, app, "None", chart.error_bars.is_none(), on, "chart.errorBars", json!({"kind": "none"}));
            for e in ErrorBars::ALL {
                mi_check_if(ui, app, e.label(), chart.error_bars == Some(e), on, "chart.errorBars", json!({"kind": e.id()}));
            }
        });
        // Pie and doughnut charts have no axes.
        if !chart.kind.is_round() {
            let titles = &chart.axis_titles;
            menu_button(ui, app, crate::widgets::MenuButtonOptions::new("axisTitles", Some("Axis Titles"), "Axis Titles", true, ""), |ui, app| {
                for (label, axis, on) in
                    [("Primary Horizontal", "horizontal", titles.horizontal.is_some()), ("Primary Vertical", "vertical", titles.vertical.is_some())]
                {
                    mi_check(ui, app, label, on, "chart.axisTitle", json!({"axis": axis}));
                }
            });
            menu_button(ui, app, crate::widgets::MenuButtonOptions::new("gridlines", Some("Gridlines"), "Gridlines", true, ""), |ui, app| {
                use wordcraft_doc::chart::GridKind;
                for (label, kind) in [
                    ("Primary Major Horizontal", GridKind::MajorHorizontal),
                    ("Primary Major Vertical", GridKind::MajorVertical),
                    ("Primary Minor Horizontal", GridKind::MinorHorizontal),
                    ("Primary Minor Vertical", GridKind::MinorVertical),
                ] {
                    let on = chart.gridlines.get(kind);
                    mi_check(ui, app, label, on, "chart.gridlines", json!({"kind": kind.id(), "on": !on}));
                }
            });
        }
        menu_button(ui, app, crate::widgets::MenuButtonOptions::new("chartLines", Some("Lines"), "Lines", true, ""), |ui, app| {
            let (drop, hilo) = (chart.drop_lines, chart.high_low_lines);
            let none = json!({"dropLines": false, "highLowLines": false});
            mi_check_if(ui, app, "None", !drop && !hilo, k.takes_drop_lines(), "chart.lines", none);
            mi_check_if(ui, app, "Drop Lines", drop, k.takes_drop_lines(), "chart.lines", json!({"dropLines": !drop}));
            mi_check_if(ui, app, "High-Low Lines", hilo, k.takes_high_low_lines(), "chart.lines", json!({"highLowLines": !hilo}));
        });
        menu_button(ui, app, crate::widgets::MenuButtonOptions::new("trendline", Some("Trendline"), "Trendline", true, ""), |ui, app| {
            use wordcraft_doc::chart::Trendline;
            let on = k.takes_trendline();
            let none = chart.series.iter().all(|s| s.trendline.is_none());
            mi_check_if(ui, app, "None", none, on, "chart.trendline", json!({"kind": "none"}));
            for t in Trendline::ALL {
                let checked = !chart.series.is_empty() && chart.series.iter().all(|s| s.trendline == Some(t));
                if chart.series.len() > 1 {
                    // As in Word: which series gets it is asked first.
                    let enabled = on && crate::widgets::enabled(app, "chart.trendline");
                    if ui.add_enabled(enabled, egui::Button::new(tl!(t.label())).selected(checked).min_size(vec2(200.0, 0.0))).clicked() {
                        if let Some(f) = crate::dialogs_chart::AddTrendlineForm::new(app, t) {
                            app.dialog = Some(crate::dialogs::Dialog::Insert(Box::new(crate::dialogs_insert::InsertDialog::AddTrendline(f))));
                        }
                        ui.close();
                    }
                } else {
                    mi_check_if(ui, app, t.label(), checked, on, "chart.trendline", json!({"kind": t.id()}));
                }
            }
        });
        menu_button(ui, app, crate::widgets::MenuButtonOptions::new("upDownBars", Some("Up/Down Bars"), "Up/Down Bars", true, ""), |ui, app| {
            let on = k.takes_high_low_lines() && chart.series.len() >= 2;
            mi_check_if(ui, app, "None", !chart.up_down_bars, on, "chart.upDownBars", json!({"on": false}));
            mi_check_if(ui, app, "Up/Down Bars", chart.up_down_bars, on, "chart.upDownBars", json!({"on": true}));
        });
    });
    group(ui, "Data", None, app, |ui, app| {
        big(ui, app, "chartData", "Edit\nData", "chart.editData", json!({}), false);
        if ui.button(tl!("Switch Row/Column")).clicked() {
            let _ = app.run("chart.switchRowColumn", json!({}));
        }
    });
    group(ui, "Type", None, app, |ui, app| {
        big(ui, app, "changeChartType", "Change\nChart Type", "chart.type", json!({}), false);
    });
    graphic_size(ui, app);
}
