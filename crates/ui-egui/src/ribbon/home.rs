use super::common::{mi, mi_text, stack};
use super::underline::underline_menu;
use super::{Remember, Stroke, Target, Tokens, Ui, Value, WordApp, big, group, json, menu_button, small, split, vec2};

/// The Format Painter button. A click arms it for one use (blue border only); a double-click keeps
/// it on across several uses (full checked look), like Word. Esc or another click turns it off.
fn format_painter_button(ui: &mut Ui, app: &mut WordApp) {
    let sticky = app.session.painter_sticky();
    let armed = app.session.painter_armed();
    let resp =
        small(ui, app, "painter", Some("Format"), "Format Painter", crate::widgets::ButtonAction::new("edit.formatPainter", json!({}), sticky));
    if resp.double_clicked() {
        painter_double_click(app);
    } else if armed && !sticky {
        let t = Tokens::get(ui.ctx());
        ui.painter().rect_stroke(resp.rect, egui::CornerRadius::same(4), Stroke::new(1.0, t.accent.linear_multiply(0.5)), egui::StrokeKind::Inside);
    }
}

/// A double-click fires `clicked()` twice, so by now the painter has been armed and disarmed again.
/// Arm it once more, this time sticky.
pub(super) fn painter_double_click(app: &mut WordApp) {
    if app.session.painter_armed() {
        let _ = app.run("edit.formatPainter", json!({}));
    }
    let _ = app.run("edit.formatPainter", json!({"sticky": true}));
}

/// A step in the ribbon box `id` (the field [`crate::widgets::combo`] draws for that id in `ui`): `1` for Down
/// or a wheel notch down over the box, `-1` for Up or a notch up, `0` for none. Only while the box has the
/// keyboard and no list is open (an open list's Up and Down move its highlight), and not in a pass with
/// Enter or Escape, which commit or cancel instead. The step's keys and wheel are taken, and the box's typed
/// draft dropped so it shows the stepped value.
fn box_step(ui: &mut Ui, id: &str) -> i32 {
    let field = ui.scope_id().with(("combo_edit", id));
    if !ui.memory(|m| m.has_focus(field)) || egui::Popup::is_any_open(ui.ctx()) {
        return 0;
    }
    if ui.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Escape)) {
        return 0;
    }
    let over = ui.ctx().read_response(field).is_some_and(|r| ui.input(|i| i.pointer.latest_pos()).is_some_and(|p| r.rect.contains(p)));
    let step = ui.input_mut(|i| {
        let mut step = 0i32;
        if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) {
            step = step.saturating_add(1);
        }
        if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp) {
            step = step.saturating_sub(1);
        }
        if over {
            let mut wheel = 0i32;
            for e in &i.events {
                if let egui::Event::MouseWheel { delta, .. } = e {
                    if delta.y < 0.0 {
                        wheel = wheel.saturating_add(1);
                    } else if delta.y > 0.0 {
                        wheel = wheel.saturating_sub(1);
                    }
                }
            }
            if wheel != 0 {
                // The wheel steps the box; it does not scroll the ribbon too.
                i.smooth_scroll_delta = egui::Vec2::ZERO;
                step = step.saturating_add(wheel);
            }
        }
        step.signum()
    });
    if step != 0 {
        ui.data_mut(|d| d.remove::<String>(ui.scope_id().with(("combo_text", id))));
    }
    step
}

/// The entry of the sorted `items` one `step` on from the current value, which `cmp` compares each entry with:
/// the first entry after it for a positive step, the last one before it for a negative step. `None` at the end
/// of the list or without a step.
fn stepped<T>(items: &[T], step: i32, cmp: impl Fn(&T) -> std::cmp::Ordering) -> Option<&T> {
    use std::cmp::Ordering;
    match step {
        1.. => items.iter().find(|v| cmp(v) == Ordering::Greater),
        ..=-1 => items.iter().rev().find(|v| cmp(v) == Ordering::Less),
        0 => None,
    }
}

/// Home › Borders: the paragraph border kinds of its menu (`para.borders` kind), with their labels.
const BORDER_KINDS: [(&str, &str); 8] = [
    ("Bottom Border", "bottom"),
    ("Top Border", "top"),
    ("Left Border", "left"),
    ("Right Border", "right"),
    ("No Border", "none"),
    ("All Borders", "all"),
    ("Outside Borders", "outside"),
    ("Inside Borders", "inside"),
];

/// The border kind a `para.borders` call picked from the Home › Borders menu, if it is one of its
/// kinds, so the Borders button can repeat it (#2718). Dialog calls (`{}` or `{"sides": …}`) have
/// no `kind` and leave the button alone.
pub(crate) fn applied_border(id: &str, params: &Value) -> Option<&'static str> {
    let kind = params.get("kind").and_then(Value::as_str).filter(|_| id == "para.borders")?;
    BORDER_KINDS.iter().find(|(_, k)| *k == kind).map(|(_, k)| *k)
}

/// The Borders button's tooltip and params: it applies the kind last picked from its menu, as
/// Word's does, and is named for it (#2718). An unknown kind is Bottom Border, the default.
pub(super) fn border_button(kind: &str) -> (&'static str, Value) {
    let (label, k) = BORDER_KINDS.iter().find(|(_, k)| *k == kind).copied().unwrap_or(("Bottom Border", "bottom"));
    (label, json!({"kind": k}))
}

/// Change List Level › and Define New Bullet… at the foot of the Bullets drop-down (#2786).
/// Change List Level is for a paragraph in a list of its own numbering, the one `para.listLevel`
/// changes (a style's numbering it leaves alone).
fn bullet_list_items(ui: &mut Ui, app: &mut WordApp) {
    ui.separator();
    let in_list = app.session.doc.para_at(&app.session.sel.focus).and_then(|p| p.props.numbering).is_some_and(|n| n.num != 0);
    ui.add_enabled_ui(in_list, |ui| {
        ui.menu_button(tl!("Change List Level"), |ui| {
            for level in 0..9u8 {
                let label = format!("{} {}", tl!("Level"), level + 1);
                mi_text(ui, app, &label, "para.listLevel", json!({"level": level}));
            }
        });
    });
    mi(ui, app, "Define New Bullet…", "ui.dialog", json!({"name": "defineBullet"}));
}

pub(super) fn home(app: &mut WordApp, ui: &mut Ui) {
    let st = app.session.run("format.state", &json!({})).unwrap_or_default();
    let flag = |k: &str| st.get(k).and_then(Value::as_bool).unwrap_or(false);
    group(ui, "Clipboard", Some("edit.clipboardPane"), app, |ui, app| {
        // A split button, as in Word (#4205): the icon pastes, the label opens the paste options.
        let paste = crate::widgets::SplitAction { id: "edit.paste", params: json!({}), tip: "Paste", menu: "Paste Options" };
        crate::widgets::big_split(ui, app, "paste", "Paste", paste, |ui, app| {
            mi(ui, app, "Paste", "edit.paste", json!({}));
            mi(ui, app, "Keep Text Only", "edit.pasteText", json!({}));
            mi(ui, app, "Merge Formatting", "edit.pasteMerge", json!({}));
            mi(ui, app, "Paste as Nested Table", "edit.pasteNestedTable", json!({}));
            mi(ui, app, "Paste Special…", "edit.pasteSpecial", json!({}));
            mi(ui, app, "Set Default Paste…", "file.options", json!({"pane": "advanced"}));
        });
        stack(ui, |ui| {
            small(ui, app, "cut", Some("Cut"), "Cut", crate::widgets::ButtonAction::new("edit.cut", json!({}), false));
            small(ui, app, "copy", Some("Copy"), "Copy", crate::widgets::ButtonAction::new("edit.copy", json!({}), false));
            format_painter_button(ui, app);
        });
    });
    group(ui, "Font", Some("format.fontDialog"), app, |ui, app| {
        stack(ui, |ui| {
            crate::widgets::row(ui, |ui| {
                let font = st.get("fontShown").and_then(Value::as_str).unwrap_or("").to_string();
                let warning = app.font_box_warning(&font);
                let mut font = app.previews.font_shown(&font);
                let fams = app.previews.families();
                // Up, Down or the wheel in the focused box applies the next or previous family at once and
                // leaves the keyboard in the box, so the next step goes on from there, as in Word (#9247).
                let step = box_step(ui, "font");
                if let Some(next) = stepped(&fams, step, |f| f.to_lowercase().cmp(&font.to_lowercase())).cloned() {
                    let stored = app.previews.font_stored(&next);
                    let _ = app.run("format.font", json!({"name": stored}));
                    font = next;
                }
                let recent: Vec<String> = app.ui.recent_fonts.iter().map(|f| app.previews.font_shown(f)).collect();
                let prev = app.previews.font_preview_fn();
                if let Some(f) = crate::widgets::font_combo_with_recent_hint(
                    ui,
                    crate::widgets::FontComboOptions {
                        id: "font",
                        width: 150.0,
                        current: &font,
                        items: &fams,
                        recent: &recent,
                        preview: Some(&*prev),
                        tip: tl!("Font"),
                        shown_as: warning.as_deref(),
                    },
                ) {
                    let _ = if f == crate::widgets::ADD_FONT {
                        app.run("font.add", json!({}))
                    } else if f == crate::widgets::LOAD_SYSTEM_FONTS {
                        app.run("font.loadSystem", json!({}))
                    } else {
                        let f = app.previews.font_stored(&f);
                        // Applied, the keyboard goes back to the page, as in Word (#9233).
                        app.canvas.want_focus = true;
                        app.run("format.font", json!({"name": f}))
                    };
                }
                let lang = crate::i18n::current();
                let shown = st.get("size").and_then(Value::as_f64);
                let mut size = shown.map(|s| crate::font_sizes::label(s, lang)).unwrap_or_default();
                let sizes = crate::font_sizes::items(lang);
                // A step applies the next or previous size and keeps the keyboard in the box (#9247, #9248);
                // only Enter, Escape or a pick from the list hands it back to the page.
                let step = box_step(ui, "size");
                let mut values: Vec<f64> = sizes.iter().filter_map(|v| crate::font_sizes::parse(v, lang)).collect();
                values.sort_by(f64::total_cmp);
                if let Some(&x) = stepped(&values, step, |v| shown.map_or(std::cmp::Ordering::Greater, |s| v.total_cmp(&s))) {
                    let _ = app.run("format.size", json!({"size": x}));
                    size = crate::font_sizes::label(x, lang);
                }
                if let Some(v) = crate::widgets::combo_hint(ui, "size", 52.0, &size, &sizes, None, tl!("Font Size"))
                    && let Some(x) = crate::font_sizes::parse(&v, lang)
                {
                    // Applied, the keyboard goes back to the page, so the wheel scrolls the page
                    // instead of stepping the size and typing reaches the document (#9233).
                    app.canvas.want_focus = true;
                    let _ = app.run("format.size", json!({"size": x}));
                }
                ui.add_space(3.0);
                small(ui, app, "grow", None, "Increase Font Size", crate::widgets::ButtonAction::new("format.growFont", json!({}), false));
                small(ui, app, "shrink", None, "Decrease Font Size", crate::widgets::ButtonAction::new("format.shrinkFont", json!({}), false));
                menu_button(ui, app, crate::widgets::MenuButtonOptions::new("case", None, "Change Case", false, "format.changeCase"), |ui, app| {
                    mi(ui, app, "Sentence case.", "format.changeCase", json!({"mode": "sentence"}));
                    mi(ui, app, "lowercase", "format.changeCase", json!({"mode": "lower"}));
                    mi(ui, app, "UPPERCASE", "format.changeCase", json!({"mode": "upper"}));
                    mi(ui, app, "Capitalize Each Word", "format.changeCase", json!({"mode": "title"}));
                    mi(ui, app, "tOGGLE cASE", "format.changeCase", json!({"mode": "toggle"}));
                });
                small(ui, app, "clear", None, "Clear All Formatting", crate::widgets::ButtonAction::new("format.clear", json!({}), false));
                small(ui, app, "phonetic", None, "Phonetic Guide", crate::widgets::ButtonAction::new("format.phonetic", json!({}), false));
            });
            ui.add_space(3.0);
            crate::widgets::row(ui, |ui| {
                small(ui, app, "bold", None, "Bold", crate::widgets::ButtonAction::new("format.bold", json!({}), flag("bold")));
                small(ui, app, "italic", None, "Italic", crate::widgets::ButtonAction::new("format.italic", json!({}), flag("italic")));
                split(
                    ui,
                    app,
                    "underline",
                    "Underline",
                    crate::widgets::ButtonAction::new("format.underline", json!({}), flag("underline")),
                    None,
                    underline_menu,
                );
                small(ui, app, "strike", None, "Strikethrough", crate::widgets::ButtonAction::new("format.strikethrough", json!({}), flag("strike")));
                small(ui, app, "subscript", None, "Subscript", crate::widgets::ButtonAction::new("format.subscript", json!({}), flag("subscript")));
                small(
                    ui,
                    app,
                    "superscript",
                    None,
                    "Superscript",
                    crate::widgets::ButtonAction::new("format.superscript", json!({}), flag("superscript")),
                );
                small(ui, app, "charborder", None, "Character Border", crate::widgets::ButtonAction::new("format.border", json!({}), flag("border")));
                small(ui, app, "enclose", None, "Enclose Characters", crate::widgets::ButtonAction::new("format.enclose", json!({}), false));
                ui.add_space(4.0);
                menu_button(ui, app, crate::widgets::MenuButtonOptions::new("effects", None, "Text Effects and Typography", false, ""), |ui, app| {
                    let theme = app.session.doc.settings.theme_colors.clone();
                    crate::wordart_menus::style_gallery(ui, app, "format.textEffects");
                    ui.separator();
                    ui.menu_button(tl!("Text Fill"), |ui| crate::wordart_menus::fill_menu(ui, app, &theme));
                    let outline = crate::wordart_menus::current_outline(app);
                    ui.menu_button(tl!("Text Outline"), |ui| crate::wordart_menus::outline_menu(ui, app, &theme, outline));
                    crate::wordart_menus::effects_menu(ui, app, &theme, false);
                    typography_menus(ui, app);
                    ui.separator();
                    mi(ui, app, "Outline", "format.outline", json!({}));
                    mi(ui, app, "Shadow", "format.shadow", json!({}));
                    mi(ui, app, "Small Caps", "format.smallCaps", json!({}));
                    mi(ui, app, "All Caps", "format.allCaps", json!({}));
                    mi(ui, app, "Double Strikethrough", "format.doubleStrikethrough", json!({}));
                });
                let hl = app.canvas.last_highlight.clone();
                let (icon, sw, color) = crate::mini_toolbar::highlight_button_appearance(&hl);
                split(
                    ui,
                    app,
                    icon,
                    "Text Highlight Color",
                    crate::widgets::ButtonAction::new("format.highlight", json!({"color": color}), false),
                    sw,
                    crate::mini_toolbar::highlight_menu,
                );
                let fc = app.canvas.last_font_color.clone();
                let sw = wordcraft_doc::Rgb::parse(&fc).map(crate::theme::c32);
                split(
                    ui,
                    app,
                    "fontcolor",
                    "Font Color",
                    crate::widgets::ButtonAction::new("format.color", json!({"color": fc}), false),
                    sw,
                    |ui, app| {
                        mi(ui, app, "Automatic", "format.color", json!({"color": "auto"}));
                        let theme = app.session.doc.settings.theme_colors.clone();
                        crate::colors::menu(ui, app, &theme, Target::cmd("format.color").remember(Remember::FontColor));
                        ui.separator();
                        let base = wordcraft_doc::Rgb::parse(&app.canvas.last_font_color).unwrap_or(wordcraft_doc::Rgb::BLACK);
                        ui.menu_button(tl!("Gradient"), |ui| crate::wordart_menus::font_gradient_menu(ui, app, base));
                    },
                );
            });
        });
    });
    group(ui, "Paragraph", Some("para.dialog"), app, |ui, app| {
        let rp = app.session.doc.para_at(&app.session.sel.focus).map(|_| wordcraft_engine::cmd::para::selection_para(&app.session));
        // The buttons show alignment as seen on the page (Align Right is a right-to-left paragraph's start).
        let align = rp.as_ref().map(|r| r.align.visual(r.bidi)).unwrap_or_default();
        let rtl = rp.as_ref().is_some_and(|r| r.bidi);
        let lists = wordcraft_engine::cmd::para::list_buttons(&app.session.doc, rp.as_ref().and_then(|r| r.numbering));
        // Word centres the two rows across the group.
        stack(ui, |ui| {
            super::common::centred_rows(ui, 2, 3.0, |ui, at| {
                if at == 1 {
                    paragraph_second_row(ui, app, align, rtl);
                    return;
                }
                split(ui, app, "bullets", "Bullets", crate::widgets::ButtonAction::new("para.bullets", json!({}), lists.bullets), None, |ui, app| {
                    ui.label(egui::RichText::new(tl!("Bullet Library")).small().weak());
                    ui.horizontal(|ui| {
                        for c in ["•", "○", "▪", "◆", "➢", "✓", "–"] {
                            // The interface fonts have no ➢, so its tile draws the arrowhead.
                            let label = if c == "➢" { " " } else { c };
                            let resp = ui.button(egui::RichText::new(label).size(16.0));
                            if c == "➢" {
                                let m = resp.rect.center();
                                let pts = [(-4.0, -5.0), (5.0, 0.0), (-4.0, 5.0), (-1.5, 0.0)].map(|(x, y)| m + vec2(x, y));
                                ui.painter().add(egui::Shape::convex_polygon(vec![pts[0], pts[1], pts[3]], Tokens::get(ui.ctx()).text, Stroke::NONE));
                                ui.painter().add(egui::Shape::convex_polygon(vec![pts[3], pts[1], pts[2]], Tokens::get(ui.ctx()).text, Stroke::NONE));
                            }
                            if resp.clicked() {
                                let _ = app.run("para.bullets", json!({"kind": c}));
                                ui.close();
                            }
                        }
                    });
                    mi(ui, app, "None", "para.bullets", json!({"off": true}));
                    bullet_list_items(ui, app);
                });
                split(
                    ui,
                    app,
                    "numbering",
                    "Numbering",
                    crate::widgets::ButtonAction::new("para.numbering", json!({}), lists.numbering),
                    None,
                    |ui, app| {
                        for (l, k) in [
                            ("1. 2. 3.", "numbered"),
                            ("1) 2) 3)", "numberedParen"),
                            ("I. II. III.", "outline"),
                            ("A. B. C.", "upperLetter"),
                            ("a) b) c)", "lowerLetter"),
                            ("a. b. c.", "lowerLetterDot"),
                            ("i. ii. iii.", "lowerRoman"),
                        ] {
                            mi(ui, app, l, "para.numbering", json!({"kind": k}));
                        }
                        ui.separator();
                        mi(ui, app, "Restart at 1", "para.restartNumbering", json!({}));
                        mi(ui, app, "Continue Numbering", "para.continueNumbering", json!({}));
                        // Only an item that shows a number has one to set.
                        let numbered = wordcraft_engine::cmd::lists::caret_number(&app.session).is_some();
                        ui.add_enabled_ui(numbered, |ui| mi(ui, app, "Set Numbering Value…", "ui.dialog", json!({"name": "numberingValue"})));
                        mi(ui, app, "None", "para.numbering", json!({"off": true}));
                        ui.separator();
                        mi(ui, app, "Define New Number Format…", "para.defineNumber", json!({}));
                    },
                );
                split(
                    ui,
                    app,
                    "multilevel",
                    "Multilevel List",
                    crate::widgets::ButtonAction::new("para.multilevel", json!({}), lists.multilevel),
                    None,
                    |ui, app| {
                        mi(ui, app, "1. 1.1. 1.1.1.", "para.multilevel", json!({"kind": "legal"}));
                        mi(ui, app, "I. A. 1. a.", "para.multilevel", json!({"kind": "outline"}));
                        ui.separator();
                        // Lists linked to the heading styles: the headings carry the numbers. Each item
                        // reads as its first three levels, number then (translated) style name.
                        for (numbers, k) in [
                            (["1", "1.1", "1.1.1"], "headings"),
                            (["Article I.", "Section 1.01", "(a)"], "article"),
                            (["I.", "A.", "1."], "outlineHeadings"),
                            (["Chapter 1", "", ""], "chapter"),
                        ] {
                            let text = numbers
                                .iter()
                                .zip(["Heading 1", "Heading 2", "Heading 3"])
                                .map(|(n, h)| if n.is_empty() { tl!(h).to_string() } else { format!("{} {}", tl!(n), tl!(h)) })
                                .collect::<Vec<_>>()
                                .join(" / ");
                            mi_text(ui, app, &text, "list.multilevelPreset", json!({"preset": k}));
                        }
                        ui.separator();
                        mi(ui, app, "Define New Multilevel List…", "list.define", json!({}));
                        ui.separator();
                        for lv in 0..5u64 {
                            let label = crate::i18n::fmt(tl!("Change to Level {n}"), &[("n", &(lv + 1).to_string())]);
                            mi_text(ui, app, &label, "para.listLevel", json!({"level": lv}));
                        }
                    },
                );
                ui.add_space(4.0);
                small(ui, app, "outdent", None, "Decrease Indent", crate::widgets::ButtonAction::new("para.outdent", json!({}), false));
                small(ui, app, "indent", None, "Increase Indent", crate::widgets::ButtonAction::new("para.indent", json!({}), false));
                ui.add_space(4.0);
                small(ui, app, "sort", None, "Sort", crate::widgets::ButtonAction::new("para.sort", json!({}), false));
                let marks = app.session.view.marks;
                small(ui, app, "pilcrow", None, "Show/Hide ¶", crate::widgets::ButtonAction::new("view.marks", json!({}), marks));
            });
        });
    });
    // Advanced paragraph tools (#5043): conversions and cleanup over the selection, or the
    // whole document with Ctrl+A first (the commands take `scope: "all"` for that as well).
    group(ui, "Paragraph Tools", None, app, |ui, app| {
        menu_button(ui, app, crate::widgets::MenuButtonOptions::new("pilcrow", Some("Paragraph\nTools"), "Paragraph Tools", true, ""), |ui, app| {
            mi(ui, app, "Split Lines into Paragraphs", "para.convertBreaks", json!({}));
            mi(ui, app, "Add Blank Paragraphs Between", "para.blankBetween", json!({}));
            mi(ui, app, "Separate Paragraphs", "para.separateParagraphs", json!({}));
            ui.separator();
            mi(ui, app, "Delete Blank Paragraphs", "para.removeBlank", json!({}));
            mi(ui, app, "Remove Leading Spaces", "para.trimLeadingSpaces", json!({}));
            mi(ui, app, "Remove Extra Spaces", "para.removeExtraSpaces", json!({}));
            ui.separator();
            mi(ui, app, "Indent Leading Spaces", "para.spacesToIndent", json!({}));
            mi(ui, app, "Indents to Leading Spaces", "para.indentToSpaces", json!({}));
            mi(ui, app, "Join Lines", "para.removeLineBreaks", json!({}));
            ui.separator();
            // The whole document, not just the selection.
            for (l, id) in [
                ("Delete Blank Paragraphs in the Whole Document", "para.removeBlank"),
                ("Remove Leading Spaces in the Whole Document", "para.trimLeadingSpaces"),
                ("Remove Extra Spaces in the Whole Document", "para.removeExtraSpaces"),
            ] {
                mi(ui, app, l, id, json!({"scope": "all"}));
            }
        });
    });
    group(ui, "Styles", Some("styles.pane"), app, |ui, app| {
        crate::previews::style_gallery(app, ui, &st);
    });
    group(ui, "Editing", None, app, |ui, app| {
        stack(ui, |ui| {
            menu_button(ui, app, crate::widgets::MenuButtonOptions::new("find", Some("Find"), "Find", false, "edit.find"), |ui, app| {
                // As in Word: Find searches in the Navigation pane; Advanced Find is the dialog (#712).
                mi(ui, app, "Find", "edit.find", json!({}));
                mi(ui, app, "Advanced Find…", "edit.advancedFind", json!({}));
                mi(ui, app, "Go To…", "ui.dialog", json!({"name": "goto"}));
            });
            small(ui, app, "replace", Some("Replace"), "Replace", crate::widgets::ButtonAction::new("ui.dialog", json!({"name": "replace"}), false));
            menu_button(ui, app, crate::widgets::MenuButtonOptions::new("select", Some("Select"), "Select", false, "select.all"), select_items);
        });
    });
    group(ui, "Voice", None, app, |ui, app| {
        big(ui, app, "dictate", "Dictate", "tools.dictate", json!({}), false);
    });
    group(ui, "Editor", None, app, |ui, app| {
        big(ui, app, "editor", "Editor", "review.spelling", json!({}), false);
    });
}

/// Home › Paragraph › Asian Layout, in Word's order. The dialogs act on selected text, so they
/// are greyed out at a caret (Combine Characters also opens beside combined characters).
pub(super) fn asian_layout_items(ui: &mut Ui, app: &mut WordApp) {
    let dialog = |ui: &mut Ui, app: &mut WordApp, label: &str, name: &str, cmd: &str| {
        let on = crate::widgets::enabled(app, cmd);
        if ui.add_enabled(on, egui::Button::new(tl!(label))).clicked() {
            crate::widgets::run_from_ribbon(app, "ui.dialog", json!({"name": name}));
            ui.close();
        }
    };
    dialog(ui, app, "Combine Characters…", "combineCharacters", "format.combineCharacters");
    dialog(ui, app, "Two Lines in One…", "twoLinesInOne", "format.twoLinesInOne");
    dialog(ui, app, "Fit Text…", "fitText", "format.fitText");
    ui.menu_button(tl!("Character Scaling"), |ui| {
        for pct in [200, 150, 100, 90, 80, 66, 50, 33] {
            mi_text(ui, app, &format!("{pct}%"), "format.scale", json!({"percent": pct}));
        }
        ui.separator();
        mi(ui, app, "More…", "format.fontDialog", json!({}));
    });
    dialog(ui, app, "Horizontal in Vertical…", "horizontalInVertical", "format.horizontalInVertical");
}

/// Home › Editing › Select: Word's items in Word's order, then WordCraft's Select Paragraph and
/// Select Sentence. Select Objects is a mode, checked while on. As in Word, the menu shows no
/// shortcuts (Ctrl+A, Alt+F10 are in the commands' tooltips elsewhere).
pub(super) fn select_items(ui: &mut Ui, app: &mut WordApp) {
    select_item(ui, app, "Select All", "select.all");
    // The check mark is drawn, so it needs no font glyph.
    let on = app.select_objects_mode();
    super::language::mi_check(ui, app, "Select Objects", on, "ui.selectObjects", json!({"value": !on}));
    select_item(ui, app, "Select All Text With Similar Formatting", "select.similar");
    select_item(ui, app, "Selection Pane…", "view.selectionPane");
    ui.separator();
    select_item(ui, app, "Select Paragraph", "select.paragraph");
    select_item(ui, app, "Select Sentence", "select.sentence");
}

/// A Select menu item: its label and command, without shortcut text.
fn select_item(ui: &mut Ui, app: &mut WordApp, label: &str, id: &str) {
    let enabled = crate::widgets::enabled(app, id);
    if ui.add_enabled(enabled, crate::rtl::menu_item(ui, tl!(label), "", 200.0)).clicked() {
        crate::widgets::run_from_ribbon(app, id, json!({}));
        ui.close();
    }
}

/// Text Effects and Typography's Number Styles, Ligatures and Stylistic Sets submenus: each item sets
/// the selection's OpenType features through `format.set`, the current one checked.
fn typography_menus(ui: &mut Ui, app: &mut WordApp) {
    use super::language::mi_check;
    use super::typography::{contextual_alternates_item, ligature_items, number_style_items, stylistic_set_items};
    let rows = |ui: &mut Ui, app: &mut WordApp, rows: Vec<(String, Value, bool)>| {
        for (label, props, checked) in rows {
            mi_check(ui, app, &label, checked, "format.set", json!({ "props": props }));
        }
    };
    ui.menu_button(tl!("Number Styles"), |ui| rows(ui, app, number_style_items(&wordcraft_engine::cmd::format::state(&app.session))));
    ui.menu_button(tl!("Ligatures"), |ui| rows(ui, app, ligature_items(&wordcraft_engine::cmd::format::state(&app.session))));
    ui.menu_button(tl!("Stylistic Sets"), |ui| {
        let state = wordcraft_engine::cmd::format::state(&app.session);
        for (n, (label, props, checked)) in stylistic_set_items(&state).into_iter().enumerate() {
            // "Stylistic Set {n}" is the catalog key; the row's English label is its fallback.
            let shown = if n == 0 { label } else { crate::i18n::fmt(tl!("Stylistic Set {n}"), &[("n", &n.to_string())]) };
            mi_check(ui, app, &shown, checked, "format.set", json!({ "props": props }));
        }
        ui.separator();
        let (label, props, checked) = contextual_alternates_item(&state);
        mi_check(ui, app, &label, checked, "format.set", json!({ "props": props }));
    });
}

/// Home › Paragraph's second row: alignment, text direction, spacing, Asian Layout, Shading and Borders.
fn paragraph_second_row(ui: &mut Ui, app: &mut WordApp, align: wordcraft_doc::Align, rtl: bool) {
    use wordcraft_doc::Align as A;
    small(ui, app, "alignLeft", None, "Align Left", crate::widgets::ButtonAction::new("para.alignLeft", json!({}), align == A::Left));
    small(ui, app, "alignCenter", None, "Center", crate::widgets::ButtonAction::new("para.alignCenter", json!({}), align == A::Center));
    small(ui, app, "alignRight", None, "Align Right", crate::widgets::ButtonAction::new("para.alignRight", json!({}), align == A::Right));
    small(ui, app, "justify", None, "Justify", crate::widgets::ButtonAction::new("para.justify", json!({}), align == A::Justify));
    ui.add_space(4.0);
    small(ui, app, "textLtr", None, "Left-to-Right Text Direction", crate::widgets::ButtonAction::new("para.ltr", json!({}), !rtl));
    small(ui, app, "textRtl", None, "Right-to-Left Text Direction", crate::widgets::ButtonAction::new("para.rtl", json!({}), rtl));
    ui.add_space(4.0);
    menu_button(
        ui,
        app,
        crate::widgets::MenuButtonOptions::new("lineSpacing", None, "Line and Paragraph Spacing", false, "para.lineSpacing"),
        |ui, app| {
            for v in [1.0, 1.15, 1.5, 2.0, 2.5, 3.0] {
                mi(ui, app, &format!("{v}"), "para.lineSpacing", json!({"value": v}));
            }
            ui.separator();
            mi(ui, app, "Add Space Before Paragraph", "para.addSpaceBefore", json!({}));
            mi(ui, app, "Remove Space After Paragraph", "para.removeSpaceAfter", json!({}));
            mi(ui, app, "Line Spacing Options…", "para.dialog", json!({}));
        },
    );
    menu_button(ui, app, crate::widgets::MenuButtonOptions::new("asianLayout", None, "Asian Layout", false, ""), asian_layout_items);
    let sw = wordcraft_doc::Rgb::parse(&app.canvas.last_shading).map(crate::theme::c32);
    split(
        ui,
        app,
        "shadingNoBar",
        "Shading",
        crate::widgets::ButtonAction::new("para.shading", json!({"color": app.canvas.last_shading.clone()}), false),
        sw,
        |ui, app| {
            mi(ui, app, "No Color", "para.shading", json!({"color": null}));
            let theme = app.session.doc.settings.theme_colors.clone();
            crate::colors::menu(ui, app, &theme, Target::cmd("para.shading").remember(Remember::Shading));
        },
    );
    let (border_tip, border_params) = border_button(&app.canvas.last_border);
    split(ui, app, "borders", border_tip, crate::widgets::ButtonAction::new("para.borders", border_params, false), None, |ui, app| {
        for (l, k) in BORDER_KINDS {
            mi(ui, app, l, "para.borders", json!({"kind": k}));
        }
        ui.separator();
        mi(ui, app, "Horizontal Line", "insert.horizontalLine", json!({}));
        mi(ui, app, "Borders and Shading…", "para.borders", json!({}));
    });
}
