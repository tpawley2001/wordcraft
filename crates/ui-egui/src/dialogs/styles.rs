use super::chrome::close_button;
use super::{Dialog, Tokens, Ui, Value, WordApp, json, vec2};

/// Manage Styles' body. Reads the list from `styles.manage`'s data (never re-running the command,
/// which would ask to open this dialog again) and acts through commands.
pub(super) fn manage_styles(app: &mut WordApp, ui: &mut Ui, alphabetical: &mut bool, selected: &mut String) -> bool {
    let list = wordcraft_engine::cmd::para::manage_list(&app.session, *alphabetical);
    let list = list.as_array().cloned().unwrap_or_default();
    let str_of = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    if !list.iter().any(|x| str_of(x, "id") == *selected) {
        *selected = list.first().map(|x| str_of(x, "id")).unwrap_or_default();
    }
    ui.horizontal(|ui| {
        ui.label(tl!("Sort order:"));
        craft_ui::ComboBox::from_id_salt("manage_styles_sort")
            .selected_text(if *alphabetical { tl!("Alphabetical") } else { tl!("As Recommended") })
            .show_ui(ui, |ui| {
                ui.selectable_value(alphabetical, false, tl!("As Recommended"));
                ui.selectable_value(alphabetical, true, tl!("Alphabetical"));
            });
    });
    let t = Tokens::get(ui.ctx());
    let shown = egui::Id::unique("manage_styles_shown");
    egui::Frame::NONE.stroke(egui::Stroke::new(1.0, t.border)).inner_margin(4).show(ui, |ui| {
        egui::ScrollArea::vertical().id_salt("manage_styles_list").max_height(200.0).auto_shrink([false, false]).show(ui, |ui| {
            ui.set_width(380.0);
            for st in &list {
                let id = str_of(st, "id");
                let glyph = match st.get("type").and_then(Value::as_str) {
                    Some("character") => "a",
                    Some("linked") => "¶a",
                    Some("table") => "⊞",
                    _ => "¶",
                };
                let hidden = st.get("hidden").and_then(Value::as_bool).unwrap_or(false);
                let mut name = egui::RichText::new(format!("{glyph}  {}", str_of(st, "name")));
                if hidden {
                    name = name.weak();
                }
                let r = ui.selectable_label(*selected == id, name);
                // Bring the selection into view once, when it changes (opening, New Style…).
                if *selected == id && ui.data(|d| d.get_temp::<String>(shown)).as_deref() != Some(id.as_str()) {
                    r.scroll_to_me(Some(egui::Align::Center));
                    ui.data_mut(|d| d.insert_temp(shown, id.clone()));
                }
                if r.clicked() {
                    ui.data_mut(|d| d.insert_temp(shown, id.clone()));
                    *selected = id.clone();
                }
                if r.double_clicked() {
                    *selected = id;
                    if let Some(Dialog::ModifyStyle { id, name, font, size, bold, italic, color, before, after, auto_update, .. }) =
                        Dialog::modify_style(app, selected)
                    {
                        app.dialog = Some(Dialog::ModifyStyle {
                            back: true,
                            resume: None,
                            id,
                            name,
                            font,
                            size,
                            bold,
                            italic,
                            color,
                            before,
                            after,
                            auto_update,
                        });
                    }
                }
            }
        });
    });
    let leave = |ui: &mut Ui| {
        ui.data_mut(|d| d.remove::<String>(shown));
        true
    };
    if app.dialog.is_some() {
        return leave(ui);
    }
    let Some(cur) = list.iter().find(|x| str_of(x, "id") == *selected).cloned() else { return close_button(ui) && leave(ui) };
    let ty = str_of(&cur, "type");
    ui.add_space(6.0);
    crate::previews::style_preview(app, ui, selected, &ty, vec2(388.0, if ty == "table" { 64.0 } else { 40.0 }));
    ui.add_space(4.0);
    ui.add(egui::Label::new(egui::RichText::new(describe(&cur)).small()).wrap());
    ui.add_space(6.0);
    let builtin = cur.get("builtIn").and_then(Value::as_bool).unwrap_or(true);
    if ty != "table" {
        let mut gallery = cur.get("inGallery").and_then(Value::as_bool).unwrap_or(false);
        if ui.checkbox(&mut gallery, tl!("Show in the Styles gallery")).changed() {
            let _ = app.run("styles.setVisibility", json!({"style": selected, "gallery": gallery}));
        }
    }
    let mut hidden = cur.get("hidden").and_then(Value::as_bool).unwrap_or(false);
    if ui.checkbox(&mut hidden, tl!("Hide from style lists")).changed() {
        let _ = app.run("styles.setVisibility", json!({"style": selected, "hidden": hidden}));
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        // Table styles are edited from Table Design.
        if ui.add_enabled(ty != "table", egui::Button::new(tl!("Modify…"))).clicked()
            && let Some(Dialog::ModifyStyle { id, name, font, size, bold, italic, color, before, after, auto_update, .. }) =
                Dialog::modify_style(app, selected)
        {
            app.dialog =
                Some(Dialog::ModifyStyle { back: true, resume: None, id, name, font, size, bold, italic, color, before, after, auto_update });
        }
        if ui.button(tl!("New Style…")).clicked() {
            app.dialog = Some(Dialog::NewStyle { name: "Style1".into(), based_on: str_of(&cur, "name"), back: true });
        }
        let del = ui.add_enabled(!builtin, egui::Button::new(tl!("Delete")));
        let del = if builtin { del.on_disabled_hover_text(tl!("Built-in styles can't be deleted.")) } else { del };
        if del.clicked() {
            let _ = app.run("styles.delete", json!({"style": selected}));
            selected.clear();
        }
    });
    (app.dialog.is_some() || close_button(ui)) && leave(ui)
}

/// A style's description: its type, the formatting it sets and what it is based on.
fn describe(st: &Value) -> String {
    let f = st.get("format").cloned().unwrap_or_default();
    let fs = |k: &str| f.get(k).and_then(Value::as_str);
    let fnum = |k: &str| f.get(k).and_then(Value::as_f64);
    let pt = |x: f64| format!("{}", (x * 10.0).round() / 10.0);
    let mut parts: Vec<String> = vec![
        match st.get("type").and_then(Value::as_str) {
            Some("character") => tl!("Character style"),
            Some("linked") => tl!("Linked style (paragraph and character)"),
            Some("table") => tl!("Table style"),
            _ => tl!("Paragraph style"),
        }
        .to_string(),
    ];
    if st.get("builtIn").and_then(Value::as_bool).unwrap_or(false) {
        parts.push(tl!("Built-in style").to_string());
    }
    if let Some(x) = fs("font") {
        parts.push(crate::i18n::fmt(tl!("Font: {font}"), &[("font", x)]));
    }
    if let Some(x) = fnum("size") {
        parts.push(crate::i18n::fmt(tl!("{size} pt"), &[("size", &pt(x))]));
    }
    if f.get("bold").and_then(Value::as_bool) == Some(true) {
        parts.push(tl!("Bold").to_string());
    }
    if f.get("italic").and_then(Value::as_bool) == Some(true) {
        parts.push(tl!("Italic").to_string());
    }
    if let Some(x) = fs("color") {
        parts.push(crate::i18n::fmt(tl!("Color: {color}"), &[("color", &format!("#{x}"))]));
    }
    if let Some(x) = fnum("spaceBefore") {
        parts.push(crate::i18n::fmt(tl!("Space before: {pt} pt"), &[("pt", &pt(x))]));
    }
    if let Some(x) = fnum("spaceAfter") {
        parts.push(crate::i18n::fmt(tl!("Space after: {pt} pt"), &[("pt", &pt(x))]));
    }
    if let Some(b) = st.get("basedOn").and_then(Value::as_str) {
        parts.push(crate::i18n::fmt(tl!("Based on: {style}"), &[("style", b)]));
    }
    parts.join(", ")
}

/// Format menu shared by the paragraph and character style dialogs.
/// New styles must exist before their shortcut can be selected in the document's style list.
pub(super) fn shortcut_menu(app: &mut WordApp, ui: &mut Ui, style: Option<&str>) -> bool {
    let mut open = false;
    ui.menu_button(tl!("Format"), |ui| {
        let shortcut = ui
            .add_enabled(style.is_some(), egui::Button::new(tl!("Shortcut key…")))
            .on_disabled_hover_text(tl!("Create the style before assigning a shortcut."));
        if shortcut.clicked() {
            open = true;
            ui.close();
        }
    });
    if open && let Some(style) = style {
        let name = app.session.doc.styles.find(style).map(|s| s.name.clone()).unwrap_or_else(|| style.to_string());
        let form =
            crate::dialogs_keyboard::KeyboardForm { category: crate::dialogs_keyboard::STYLES.to_string(), command: name, ..Default::default() };
        app.dialog = Some(Dialog::CustomizeKeyboard { form: Box::new(form), resume: None });
    }
    open
}

/// Applies paragraph style `id` the way a click in the Styles gallery or pane does: with Prompt to
/// update style on and the selection already in the style with direct formatting, asks first
/// (Update Style Prompt); otherwise applies it (`para.style`).
pub fn apply_style_clicked(app: &mut WordApp, id: &str) {
    let ask = app.run("styles.reapplyPrompt", json!({"style": id})).ok().filter(|r| r.get("prompt").and_then(Value::as_bool) == Some(true));
    match ask {
        Some(r) => {
            let name = app
                .session
                .doc
                .styles
                .get(id)
                .map(crate::i18n::style_name)
                .or_else(|| r.get("name").and_then(Value::as_str).map(str::to_string))
                .unwrap_or_else(|| id.to_string());
            app.dialog = Some(Dialog::UpdateStylePrompt { id: id.to_string(), name, update: true, auto_update: false });
        }
        None => {
            let _ = app.run("para.style", json!({"style": id}));
        }
    }
}

/// The Update Style Prompt's body: update the style or reapply it, and optionally turn on its
/// Automatically update. Cancel changes nothing.
pub(super) fn update_style_prompt(app: &mut WordApp, ui: &mut Ui, id: &str, name: &str, update: &mut bool, auto_update: &mut bool) -> bool {
    ui.label(format!("{} {}", tl!("Style:"), name));
    ui.add_space(6.0);
    ui.label(tl!("Do you want to:"));
    ui.radio_value(update, true, tl!("Update the style to reflect recent changes?"));
    ui.radio_value(update, false, tl!("Reapply the formatting of the style to the selection?"));
    ui.add_space(4.0);
    ui.checkbox(auto_update, tl!("Automatically update the style from now on"));
    let (ok, cancel) = super::chrome::buttons(ui, tl!("OK"));
    if ok {
        let _ = if *update { app.run("styles.updateToMatch", json!({"style": id})) } else { app.run("para.style", json!({"style": id})) };
        if *auto_update {
            let _ = app.run("styles.modify", json!({"style": id, "autoUpdate": true}));
        }
        app.canvas.want_focus = true;
    }
    ok || cancel
}

/// Rename Style (Home › Styles gallery › Rename…): a custom style is renamed with
/// `styles.rename`; a built-in style keeps its identity and gets the name as its display name
/// through `styles.modify`, as the Modify Style dialog's Name box does.
pub(super) fn rename_style_dialog(app: &mut WordApp, ui: &mut Ui, d: &mut Dialog) -> bool {
    let Dialog::RenameStyle { id, name, message, focus } = d else {
        return false;
    };
    let label = ui.label(tl!("Name:"));
    let r = ui.add(egui::TextEdit::singleline(name).desired_width(280.0).char_limit(253)).labelled_by(label.id);
    if *focus {
        r.request_focus();
        *focus = false;
    }
    if !message.is_empty() {
        ui.colored_label(ui.visuals().error_fg_color, message.as_str());
    }
    let (ok, cancel) = super::chrome::buttons(ui, tl!("OK"));
    if cancel {
        return true;
    }
    if !ok {
        return false;
    }
    let new = name.trim().to_string();
    if new.is_empty() {
        *message = tl!("Enter a name for the style.").to_string();
        return false;
    }
    let builtin = app.session.doc.styles.get(id).is_some_and(|s| s.builtin);
    let unchanged = app.session.doc.styles.get(id).is_some_and(|s| s.name == new || crate::i18n::style_name(s) == new);
    if unchanged {
        return true;
    }
    if app.session.doc.styles.styles.iter().any(|s| s.id != *id && s.name.eq_ignore_ascii_case(&new)) {
        *message = crate::i18n::fmt(tl!("A style named {name} already exists."), &[("name", &new)]);
        return false;
    }
    let r = if builtin {
        app.run("styles.modify", json!({"style": id, "name": new}))
    } else {
        app.run("styles.rename", json!({"style": id, "name": new}))
    };
    match r {
        Ok(_) => {
            app.canvas.want_focus = true;
            true
        }
        Err(e) => {
            *message = e;
            false
        }
    }
}
