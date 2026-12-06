use super::common::{mi, stack};
use super::{MeasureExt, Remember, Sense, Stroke, Target, Tokens, Ui, WordApp, big, big_toggle, group, json, menu_button, pos2, small, vec2};

pub(super) fn table_design(app: &mut WordApp, ui: &mut Ui) {
    let look = app.session.sel.focus.path.cell().and_then(|(tp, _, _)| app.session.doc.table(app.session.sel.focus.story, &tp).map(|t| t.props.look));
    group(ui, "Table Style Options", None, app, |ui, app| {
        let Some(l) = look else { return };
        crate::rtl::grid(ui, egui::Grid::new("look"), |ui| {
            for (row, items) in [
                [("Header Row", "headerRow", l.header_row), ("First Column", "firstColumn", l.first_column)],
                [("Total Row", "totalRow", l.total_row), ("Last Column", "lastColumn", l.last_column)],
                [("Banded Rows", "bandedRows", l.banded_rows), ("Banded Columns", "bandedColumns", l.banded_columns)],
            ]
            .iter()
            .enumerate()
            {
                let _ = row;
                for (label, key, val) in items {
                    let mut v = *val;
                    if ui.checkbox(&mut v, tl!(label)).changed() {
                        let _ = app.run("table.look", json!({ *key: v }));
                    }
                }
                ui.end_row();
            }
        });
    });
    group(ui, "Table Styles", None, app, |ui, app| {
        // The document's own styles first, so a new one shows without scrolling.
        let mut styles: Vec<(bool, String, String)> = app
            .session
            .doc
            .styles
            .styles
            .iter()
            .filter(|s| s.kind == wordcraft_doc::StyleKind::Table && !s.hidden)
            .map(|s| (s.builtin, s.id.clone(), crate::i18n::style_name(s)))
            .collect();
        styles.sort_by_key(|(builtin, _, _)| *builtin);
        crate::rtl::island(ui, |ui| {
            egui::ScrollArea::horizontal().max_width(420.0).show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (_, id, name) in styles {
                        let tile = crate::previews::table_style_tile(ui, app, &id).on_hover_text(name.as_str());
                        if tile.clicked() {
                            let _ = app.run("table.style", json!({"style": id}));
                        }
                        // Right-click: Set as Default (the document's default table style).
                        tile.context_menu(|ui| {
                            if ui.button(tl!("Set as Default")).clicked() {
                                app.dialog = Some(crate::dialogs::Dialog::DefaultTableStyle { id: id.clone(), name: name.clone() });
                                ui.close();
                            }
                        });
                    }
                });
            })
        });
        stack(ui, |ui| {
            let current = look.and_then(|_| {
                let (tp, _, _) = app.session.sel.focus.path.cell()?;
                let id = app.session.doc.table(app.session.sel.focus.story, &tp)?.props.style.clone()?;
                app.session
                    .doc
                    .styles
                    .get(&id)
                    .filter(|st| st.kind == wordcraft_doc::StyleKind::Table)
                    .map(wordcraft_engine::cmd::table_style::is_builtin_table_style)
            });
            let can_modify = current.is_some();
            // Built-in table styles can't be deleted.
            let can_delete = current == Some(false);
            menu_button(
                ui,
                app,
                crate::widgets::MenuButtonOptions::new("styles", Some("Styles"), "Table Styles", false, "table.style"),
                |ui, app| {
                    mi(ui, app, "New Table Style…", "ui.dialog", json!({"name": "newTableStyle"}));
                    if ui.add_enabled(can_modify, egui::Button::new(tl!("Modify Table Style…")).min_size(vec2(200.0, 0.0))).clicked() {
                        let _ = app.run("ui.dialog", json!({"name": "modifyTableStyle"}));
                        ui.close();
                    }
                    if ui.add_enabled(can_delete, egui::Button::new(tl!("Delete Table Style")).min_size(vec2(200.0, 0.0))).clicked() {
                        if let Err(e) = app.run("table.deleteStyle", json!({})) {
                            app.status(e);
                        }
                        ui.close();
                    }
                },
            );
            let sw = wordcraft_doc::Rgb::parse(&app.canvas.last_shading).map(crate::theme::c32);
            // Labelled, with its arrow on the same row (#1726).
            crate::widgets::split_labeled(
                ui,
                app,
                "shadingNoBar",
                "Shading",
                crate::widgets::ButtonAction::new("table.shading", json!({"color": app.canvas.last_shading.clone()}), false),
                sw,
                |ui, app| {
                    mi(ui, app, "No Color", "table.shading", json!({"color": null}));
                    let theme = app.session.doc.settings.theme_colors.clone();
                    crate::colors::menu(ui, app, &theme, Target::cmd("table.shading").remember(Remember::Shading));
                },
            );
        });
    });
    group(ui, "Borders", None, app, |ui, app| {
        menu_button(
            ui,
            app,
            crate::widgets::MenuButtonOptions::new("borderStyles", Some("Border\nStyles"), "Border Styles", true, "ui.borderStyles"),
            border_styles_gallery,
        );
        // The pen (#4589): Draw Table, the Borders menu and Border Painter draw with it.
        let pen = app.canvas.table_pen.clone();
        stack(ui, |ui| {
            let style = crate::table_pen::LINE_STYLES.iter().find(|(_, s)| *s == pen.style).map_or("Single", |(l, _)| *l);
            menu_button(
                ui,
                app,
                crate::widgets::MenuButtonOptions::new("lineStyle", Some(style), "Line Style", false, "table.borders"),
                |ui, app| {
                    for (label, s) in crate::table_pen::LINE_STYLES {
                        if ui.selectable_label(pen.style == s, tl!(label)).clicked() {
                            let _ = app.run("ui.tablePen", json!({"style": s}));
                            ui.close();
                        }
                    }
                },
            );
            let weight = crate::table_pen::Pen::weight_label(pen.width);
            menu_button(
                ui,
                app,
                crate::widgets::MenuButtonOptions::new("lineWeight", Some(&weight), "Line Weight", false, "table.borders"),
                |ui, app| {
                    for w in crate::table_pen::LINE_WEIGHTS {
                        if ui.selectable_label((pen.width - w).abs() < 0.01, crate::table_pen::Pen::weight_label(w)).clicked() {
                            let _ = app.run("ui.tablePen", json!({"width": w}));
                            ui.close();
                        }
                    }
                },
            );
            menu_button(ui, app, crate::widgets::MenuButtonOptions::new("pen", Some("Pen Color"), "Pen Color", false, "table.borders"), |ui, app| {
                if ui.selectable_label(pen.color.is_none(), tl!("Automatic")).clicked() {
                    let _ = app.run("ui.tablePen", json!({"color": "auto"}));
                    ui.close();
                }
                let theme = app.session.doc.settings.theme_colors.clone();
                crate::colors::menu(ui, app, &theme, Target::cmd("ui.tablePen"));
            });
        });
        let pen = pen.params();
        menu_button(ui, app, crate::widgets::MenuButtonOptions::new("borders", Some("Borders"), "Borders", true, "table.borders"), |ui, app| {
            for (l, k) in [
                ("All Borders", "all"),
                ("Outside Borders", "outside"),
                ("Inside Borders", "inside"),
                ("No Border", "none"),
                ("Top Border", "top"),
                ("Bottom Border", "bottom"),
            ] {
                let mut params = pen.clone();
                params["kind"] = json!(k);
                mi(ui, app, l, "table.borders", params);
            }
        });
        let painting = app.canvas.table_tool == Some(crate::table_pen::TableTool::Paint);
        big_toggle(ui, app, "borderPainter", "Border\nPainter", "table.borderPainter", painting);
    });
}

/// The Border Styles gallery's colours: Automatic, then the theme's Accent 1 to 6 (slots 4 to 9);
/// a slot the document's theme lacks takes the default theme's colour there.
pub(super) fn gallery_colors(theme: &[wordcraft_doc::Rgb]) -> Vec<(String, Option<wordcraft_doc::Rgb>)> {
    let mut colors = vec![(tl!("Automatic").to_string(), None)];
    for n in 1..=6usize {
        let name = crate::i18n::fmt(tl!("Accent {n}"), &[("n", &n.to_string())]);
        let slot = n + 3;
        colors.push((name, theme.get(slot).or_else(|| wordcraft_doc::THEME_COLORS.get(slot)).copied()));
    }
    colors
}

/// The Theme Borders rows: single ½ pt, single 1½ pt and double ½ pt.
const GALLERY_LINES: [(&str, f32); 3] = [("single", 0.5), ("single", 1.5), ("double", 0.5)];

/// A pen's accessible name, "Single line, ½ pt, Accent 1".
fn pen_name(style: &str, width: f32, color: &str) -> String {
    let line = match style {
        "double" => tl!("Double line"),
        "single" => tl!("Single line"),
        other => crate::table_pen::LINE_STYLES.iter().find(|(_, s)| *s == other).map_or(tl!("Single line"), |(l, _)| tl!(l)),
    };
    format!("{line}, {}, {color}", crate::table_pen::Pen::weight_label(width))
}

/// A colour's name in the gallery: a theme slot's, else its hex code.
fn colour_name(colors: &[(String, Option<wordcraft_doc::Rgb>)], color: Option<&str>) -> String {
    let rgb = color.and_then(wordcraft_doc::Rgb::parse);
    colors.iter().find(|(_, c)| *c == rgb).map_or_else(|| color.unwrap_or_default().to_string(), |(n, _)| n.clone())
}

/// One gallery cell: a piece of paper with the pen's line across it, a focusable button named
/// after the pen. Arrow keys move the focus to the neighbouring cell. Returns whether it was
/// picked (click, Enter or Space).
fn gallery_cell(ui: &mut Ui, t: &Tokens, (row, col): (usize, usize), pen: &crate::table_pen::Pen, name: &str) -> bool {
    let id = ui.make_persistent_id(("borderStyle", row, col));
    let (r, _) = ui.allocate_exact_size(vec2(34.0, 20.0), Sense::hover());
    let resp = ui.interact(r, id, Sense::click()).on_hover_text(name);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, false, name));
    // The sample is document ink on paper, as the page draws it (automatic is black).
    ui.painter().rect_filled(r, 2.0, egui::Color32::WHITE);
    let focused = resp.has_focus();
    let edge = if resp.hovered() || focused { Stroke::new(2.0, t.accent) } else { Stroke::new(1.0, t.border) };
    ui.painter().rect_stroke(r, 2.0, edge, egui::StrokeKind::Inside);
    let ink = pen.color.as_deref().and_then(wordcraft_doc::Rgb::parse).map_or(egui::Color32::BLACK, |c| egui::Color32::from_rgb(c.0, c.1, c.2));
    let (x0, x1, y) = (r.min.x + 5.0, r.max.x - 5.0, r.center().y);
    if pen.style == "double" {
        for dy in [-1.5, 1.5] {
            ui.painter().line_segment([pos2(x0, y + dy), pos2(x1, y + dy)], Stroke::new(1.0, ink));
        }
    } else {
        ui.painter().line_segment([pos2(x0, y), pos2(x1, y)], Stroke::new((pen.width * 4.0 / 3.0).max(1.0), ink));
    }
    if focused {
        let step = ui.input(|i| {
            [(egui::Key::ArrowLeft, (0, -1)), (egui::Key::ArrowRight, (0, 1)), (egui::Key::ArrowUp, (-1, 0)), (egui::Key::ArrowDown, (1, 0))]
                .into_iter()
                .find(|(k, _)| i.key_pressed(*k))
                .map(|(_, d)| d)
        });
        if let Some((dr, dc)) = step {
            let next = (row.saturating_add_signed(dr), col.saturating_add_signed(dc));
            ui.memory_mut(|m| m.request_focus(ui.make_persistent_id(("borderStyle", next.0, next.1))));
        }
    }
    resp.clicked()
}

/// A row of pens in the gallery; the one picked, if any.
fn gallery_row(ui: &mut Ui, t: &Tokens, row: usize, pens: &[(crate::table_pen::Pen, String)]) -> Option<crate::table_pen::Pen> {
    let mut picked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
        for (col, (pen, name)) in pens.iter().enumerate() {
            if gallery_cell(ui, t, (row, col), pen, name) {
                picked = Some(pen.clone());
            }
        }
    });
    picked
}

/// The Border Styles gallery (Table Design › Borders and the table's context menu): Recently Used
/// Borders (once something was picked), then Theme Borders, single ½ pt, single 1½ pt and double
/// ½ pt in Automatic and the theme's six accents, and Border Sampler. Picking a pen sets it
/// (`ui.borderStyles`) and turns on the Border Painter.
pub(crate) fn border_styles_gallery(ui: &mut Ui, app: &mut WordApp) {
    let t = Tokens::get(ui.ctx());
    let colors = gallery_colors(&app.session.doc.settings.theme_colors);
    let mut picked = None;
    let mut row = 0;
    let recent: Vec<_> = app
        .canvas
        .recent_pens
        .iter()
        .map(|p| {
            let name = pen_name(p.style, p.width, &colour_name(&colors, p.color.as_deref()));
            (p.clone(), name)
        })
        .collect();
    if !recent.is_empty() {
        ui.label(egui::RichText::new(tl!("Recently Used Borders")).small().weak());
        picked = gallery_row(ui, &t, row, &recent);
        row += 1;
    }
    ui.label(egui::RichText::new(tl!("Theme Borders")).small().weak());
    for (style, width) in GALLERY_LINES {
        let pens: Vec<_> = colors
            .iter()
            .map(|(name, c)| {
                let style = crate::table_pen::LINE_STYLES.iter().find(|(_, s)| *s == style).map_or("single", |(_, s)| *s);
                (crate::table_pen::Pen { style, width, color: c.map(|c| c.hex()) }, pen_name(style, width, name))
            })
            .collect();
        picked = gallery_row(ui, &t, row, &pens).or(picked);
        row += 1;
    }
    ui.separator();
    if ui.button(tl!("Border Sampler")).clicked() {
        if let Err(e) = app.run("table.borderAt", json!({"on": true})) {
            app.status(e);
        }
        ui.close();
    }
    if let Some(pen) = picked {
        if let Err(e) = app.run("ui.borderStyles", pen.params()) {
            app.status(e);
        }
        ui.close();
    }
}

/// The row height and column width a Cell Size box accepts, in points (0.02 to 22 inches).
const CELL_SIZE_RANGE: std::ops::RangeInclusive<f32> = 1.44..=1584.0;

/// Table Layout › Cell Size: the caret cell's row height and column width, in the measurement unit. The height
/// shows the size on the page (a row without a set height shows the height its text gives it);
/// the width shows the grid column `table.columnWidth` edits, the cell's starting one (#9321).
/// Editing runs `table.rowHeight` / `table.columnWidth`; dragging one is a single Undo, and a
/// typed number is applied when it is committed (Enter or leaving the box), not per keystroke.
fn cell_size_boxes(ui: &mut Ui, app: &mut WordApp) {
    let story = app.session.sel.focus.story;
    let Some((tp, r, c)) = app.session.sel.focus.path.cell() else { return };
    let Some(t) = app.session.doc.table(story, &tp) else { return };
    let row = t.rows.get(r).map(|x| x.props.clone()).unwrap_or_default();
    let stored_w = t.grid.get(t.grid_col(r, c)).copied();
    let laid = || {
        app.session.layout().pages.iter().flat_map(|pg| pg.items.iter()).find_map(|it| match it {
            wordcraft_layout::Placed::Cell { rect, table, row, cell, story: st, .. } if *table == tp && *row == r && *cell == c && *st == story => {
                Some(rect.w)
            }
            _ => None,
        })
    };
    let w0 = stored_w.or_else(laid).unwrap_or(0.0);
    // The row's own height: a vertically merged cell's box spans several rows, so take the
    // shortest box in this row.
    let row_h = app
        .session
        .layout()
        .pages
        .iter()
        .flat_map(|pg| pg.items.iter())
        .filter_map(|it| match it {
            wordcraft_layout::Placed::Cell { rect, table, row, story: st, .. } if *table == tp && *row == r && *st == story => Some(rect.h),
            _ => None,
        })
        .reduce(f32::min);
    let unit = crate::options::unit();
    let k = unit.pt_per_unit();
    let h0 = row.height.or(row_h).unwrap_or(0.0);
    let exact = row.height_rule == wordcraft_doc::props::HeightRule::Exact;
    // The edited value in points, and whether it continues a drag (joins the previous Undo step).
    let boxed = |ui: &mut Ui, label: &str, pt: f32| -> Option<(f32, bool)> {
        let mut out = None;
        crate::widgets::row(ui, |ui| {
            let name = ui.add_sized(vec2(48.0, 18.0), egui::Label::new(egui::RichText::new(tl!(label)).small()));
            let shown = pt / k;
            let mut v = shown;
            // Typing stays in the box until it is committed (Enter or focus leaves); a scrub updates the table
            // during the drag. The range is 0.02 to 22 inches in the current unit.
            let r = ui
                .add_sized(
                    vec2(72.0, 18.0),
                    egui::DragValue::new(&mut v)
                        .speed(0.01)
                        .range(CELL_SIZE_RANGE.start() / k..=CELL_SIZE_RANGE.end() / k)
                        .clamp_existing_to_range(false)
                        .measure(unit)
                        .max_decimals(2)
                        .update_while_editing(false),
                )
                .labelled_by(name.id);
            // Esc discards the draft, and a commit that keeps the shown (two-decimal) number changes nothing, so an
            // automatic row stays automatic.
            let cancelled = super::common::esc_cancelled(ui, &r, r.id.with("cellSize"));
            if r.changed() && !cancelled && (r.dragged() || (v - shown).abs() >= 0.005) {
                out = Some((v * k, r.dragged() && !r.drag_started()));
            }
        });
        ui.add_space(2.0);
        out
    };
    stack(ui, |ui| {
        if let Some((h, join)) = boxed(ui, "Height:", h0) {
            if join {
                app.session.join_next_undo();
            }
            let _ = app.run("table.rowHeight", json!({"height": h, "rule": if exact { "exact" } else { "atLeast" }}));
        }
        if let Some((w, join)) = boxed(ui, "Width:", w0) {
            if join {
                app.session.join_next_undo();
            }
            let _ = app.run("table.columnWidth", json!({"width": w}));
        }
    });
}

pub(super) fn table_layout(app: &mut WordApp, ui: &mut Ui) {
    group(ui, "Table", None, app, |ui, app| {
        stack(ui, |ui| {
            menu_button(
                ui,
                app,
                crate::widgets::MenuButtonOptions::new("selectTable", Some("Select"), "Select", false, "table.selectTable"),
                |ui, app| {
                    mi(ui, app, "Select Cell", "table.selectCell", json!({}));
                    mi(ui, app, "Select Column", "table.selectColumn", json!({}));
                    mi(ui, app, "Select Row", "table.selectRow", json!({}));
                    mi(ui, app, "Select Table", "table.selectTable", json!({}));
                },
            );
            let g = app.session.view.table_gridlines;
            small(
                ui,
                app,
                "gridlines",
                Some("View Gridlines"),
                "View Gridlines",
                crate::widgets::ButtonAction::new("table.viewGridlines", json!({}), g),
            );
            small(
                ui,
                app,
                "properties",
                Some("Properties"),
                "Table Properties",
                crate::widgets::ButtonAction::new("table.properties", json!({}), false),
            );
        });
    });
    group(ui, "Draw", None, app, |ui, app| {
        use crate::table_pen::TableTool;
        let tool = app.canvas.table_tool;
        crate::widgets::big_toggle(ui, app, "drawTable", "Draw\nTable", "table.draw", tool == Some(TableTool::Draw));
        crate::widgets::big_toggle(ui, app, "eraser", "Eraser", "table.eraser", tool == Some(TableTool::Erase));
    });
    group(ui, "Rows & Columns", Some("table.insertCells"), app, |ui, app| {
        menu_button(
            ui,
            app,
            crate::widgets::MenuButtonOptions::new("deleteTable", Some("Delete"), "Delete", true, "table.deleteTable"),
            |ui, app| {
                mi(ui, app, "Delete Cells…", "ui.dialog", json!({"name": "deleteCells"}));
                mi(ui, app, "Delete Columns", "table.deleteColumn", json!({}));
                mi(ui, app, "Delete Rows", "table.deleteRow", json!({}));
                mi(ui, app, "Delete Table", "table.deleteTable", json!({}));
            },
        );
        big(ui, app, "insertAbove", "Insert\nAbove", "table.insertRowAbove", json!({}), false);
        stack(ui, |ui| {
            small(
                ui,
                app,
                "insertBelow",
                Some("Insert Below"),
                "Insert Below",
                crate::widgets::ButtonAction::new("table.insertRowBelow", json!({}), false),
            );
            small(
                ui,
                app,
                "insertLeft",
                Some("Insert Left"),
                "Insert Left",
                crate::widgets::ButtonAction::new("table.insertColumnLeft", json!({}), false),
            );
            small(
                ui,
                app,
                "insertRight",
                Some("Insert Right"),
                "Insert Right",
                crate::widgets::ButtonAction::new("table.insertColumnRight", json!({}), false),
            );
        });
    });
    group(ui, "Merge", None, app, |ui, app| {
        stack(ui, |ui| {
            small(ui, app, "merge", Some("Merge Cells"), "Merge Cells", crate::widgets::ButtonAction::new("table.merge", json!({}), false));
            small(ui, app, "splitCells", Some("Split Cells"), "Split Cells", crate::widgets::ButtonAction::new("table.split", json!({}), false));
            small(ui, app, "splitTable", Some("Split Table"), "Split Table", crate::widgets::ButtonAction::new("table.splitTable", json!({}), false));
        });
    });
    group(ui, "Cell Size", None, app, |ui, app| {
        menu_button(ui, app, crate::widgets::MenuButtonOptions::new("autofit", Some("AutoFit"), "AutoFit", true, "table.autofit"), |ui, app| {
            mi(ui, app, "AutoFit Contents", "table.autofit", json!({"mode": "contents"}));
            mi(ui, app, "AutoFit Window", "table.autofit", json!({"mode": "window"}));
            mi(ui, app, "Fixed Column Width", "table.autofit", json!({"mode": "fixed"}));
        });
        cell_size_boxes(ui, app);
        stack(ui, |ui| {
            small(
                ui,
                app,
                "distributeRows",
                Some("Distribute Rows"),
                "Distribute Rows",
                crate::widgets::ButtonAction::new("table.distributeRows", json!({}), false),
            );
            small(
                ui,
                app,
                "distributeCols",
                Some("Distribute Columns"),
                "Distribute Columns",
                crate::widgets::ButtonAction::new("table.distributeColumns", json!({}), false),
            );
        });
    });
    group(ui, "Alignment", None, app, |ui, app| {
        crate::rtl::grid(ui, egui::Grid::new("cellalign").spacing(vec2(1.0, 1.0)), |ui| {
            for row in [
                [("topLeft", "Align Top Left"), ("topCenter", "Align Top Center"), ("topRight", "Align Top Right")],
                [("centerLeft", "Align Center Left"), ("center", "Align Center"), ("centerRight", "Align Center Right")],
                [("bottomLeft", "Align Bottom Left"), ("bottomCenter", "Align Bottom Center"), ("bottomRight", "Align Bottom Right")],
            ] {
                for (v, tip) in row {
                    small(ui, app, "cellAlign", None, tip, crate::widgets::ButtonAction::new("table.cellAlign", json!({"value": v}), false));
                }
                ui.end_row();
            }
        });
        big(ui, app, "textDirection", "Text\nDirection", "table.textDirection", json!({}), false);
        big(ui, app, "cellMargins", "Cell\nMargins", "table.cellMargins", json!({}), false);
    });
    group(ui, "Data", None, app, |ui, app| {
        big(ui, app, "sort", "Sort", "table.sort", json!({}), false);
        stack(ui, |ui| {
            small(
                ui,
                app,
                "repeatHeader",
                Some("Repeat Header Rows"),
                "Repeat Header Rows",
                crate::widgets::ButtonAction::new("table.repeatHeader", json!({}), false),
            );
            small(ui, app, "toText", Some("Convert to Text"), "Convert to Text", crate::widgets::ButtonAction::new("table.toText", json!({}), false));
            small(ui, app, "formula", Some("Formula"), "Formula", crate::widgets::ButtonAction::new("table.formula", json!({}), false));
        });
    });
}
