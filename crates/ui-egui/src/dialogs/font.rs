use super::{Dialog, Ui, Value, WordApp, json, vec2};

/// The Font dialog preview's size: the Size box's points between 5 (八号, the smallest Chinese size) and 72, else 12. `"NaN"` and
/// `"inf"` parse as floats too, and a NaN font size trips epaint's glyph assertion (#3663).
pub(super) fn preview_size(size: &str) -> f32 {
    crate::font_sizes::parse(size, crate::i18n::current()).map_or(12.0, |pt| pt as f32).clamp(5.0, 72.0)
}

/// The page colour the sample sits on.
pub(super) fn sample_paper(app: &WordApp) -> wordcraft_doc::Rgb {
    app.session.doc.settings.page_color.unwrap_or(wordcraft_doc::Rgb(255, 255, 255))
}

const SAMPLE_WIDTH: f32 = 300.0;

/// The sample's character properties: the dialog's fields as the document reads them.
#[allow(clippy::too_many_arguments)]
pub(super) fn font_sample_props(
    app: &mut WordApp,
    paper: wordcraft_doc::Rgb,
    font: &str,
    size: &str,
    color: &str,
    (bold, italic, underline, strike): (bool, bool, bool, bool),
    (small_caps, caps, hidden): (bool, bool, bool),
    spacing: f32,
) -> wordcraft_doc::props::CharProps {
    use wordcraft_doc::props::{CharProps, TextColor, Underline};
    // Automatic text is black, or white on a dark page.
    let dark = u32::from(paper.0) * 299 + u32::from(paper.1) * 587 + u32::from(paper.2) * 114 < 128_000;
    let auto = if dark { 255 } else { 0 };
    let ink = wordcraft_doc::Rgb::parse(color).unwrap_or(wordcraft_doc::Rgb(auto, auto, auto));
    // A hidden run is dotted, as Word draws hidden text when it is shown.
    let line = if underline {
        Underline::Single
    } else if hidden {
        Underline::Dotted
    } else {
        Underline::None
    };
    CharProps {
        font: Some(app.previews.font_stored(font)),
        size: Some(preview_size(size).min(40.0)),
        bold: Some(bold),
        italic: Some(italic),
        underline: Some(line),
        strike: Some(strike),
        color: Some(TextColor::Rgb(ink)),
        caps: Some(caps),
        small_caps: Some(small_caps),
        spacing: Some(spacing),
        ..Default::default()
    }
}

/// Draws the Font dialog's sample. A raised or lowered "2" follows the text
/// when Superscript or Subscript is on.
pub(super) fn font_sample_box(
    app: &mut WordApp,
    ui: &mut Ui,
    paper: wordcraft_doc::Rgb,
    props: &wordcraft_doc::props::CharProps,
    (sup, sub): (bool, bool),
    hidden: bool,
) {
    use wordcraft_doc::props::VertAlign;
    let dark = app.session.view.dark_mode;
    let mut render_options = crate::canvas::screen_render_options();
    render_options.dark = dark;
    render_options.dark_paper = wordcraft_render::DARK_PAPER;
    let display_paper = render_options.paper_of(&app.session.doc);
    let mark = if sup {
        Some(VertAlign::Superscript)
    } else if sub {
        Some(VertAlign::Subscript)
    } else {
        None
    };
    // A fixed width: sizing it from the dialog's width would grow the dialog frame by frame.
    let (w, h) = (SAMPLE_WIDTH, 56.0);
    let ppp = ui.ctx().pixels_per_point();
    let text = tl!("AaBbYyZz");
    let key = format!("fontsample:{text}:{props:?}:{mark:?}:{paper:?}:{display_paper:?}:{dark}:{w}:{ppp}");
    let tex = app.previews.get_or(ui.ctx(), &key, || crate::previews::font_sample(text, props, mark, (w, h, ppp), paper, dark));
    let (r, _) = ui.allocate_exact_size(vec2(w + 4.0, h + 2.0), egui::Sense::hover());
    let t = crate::theme::Tokens::get(ui.ctx());
    let page = crate::theme::c32(display_paper);
    ui.painter().rect(r, 6.0, page, egui::Stroke::new(1.0, t.border), egui::StrokeKind::Inside);
    if let Some(tex) = tex {
        let full = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        ui.painter().image(tex.id(), egui::Rect::from_min_size(r.min, tex.size_vec2() / ppp), full, egui::Color32::WHITE);
    }
    if hidden {
        ui.label(egui::RichText::new(tl!("Hidden text is not shown unless you display it.")).small().weak());
    }
}

/// One of the Font dialog's font boxes: type to find a font, with the missing-font warning
/// `shown_as` (the families drawn instead of `current`, see [`WordApp::font_dialog_warning`]).
pub(super) fn font_box(
    ui: &mut egui::Ui,
    (id, current): (&str, &str),
    items: &[String],
    preview: &dyn Fn(&mut egui::Ui, &str) -> egui::Response,
    shown_as: Option<&str>,
) -> Option<String> {
    let options =
        crate::widgets::FontComboOptions { id, width: 220.0, current, items, recent: &[], preview: Some(preview), tip: tl!("Font"), shown_as };
    crate::widgets::font_combo_with_recent_hint(ui, options)
}

/// The character properties the Font dialog's fields stand for.
pub(super) fn font_props(d: &Dialog) -> serde_json::Map<String, Value> {
    let Dialog::Font {
        font,
        font_ea,
        size,
        bold,
        italic,
        underline,
        underline_color,
        strike,
        double_strike,
        sup,
        sub,
        small_caps,
        caps,
        hidden,
        color,
        spacing,
        scale,
        position,
        kern,
        kern_at,
        ligatures,
        num_spacing,
        num_form,
        stylistic_set,
        contextual_alternates,
        ..
    } = d
    else {
        return serde_json::Map::new();
    };
    let mut props = serde_json::Map::new();
    props.insert("bold".into(), json!(*bold));
    props.insert("italic".into(), json!(*italic));
    props.insert("strike".into(), json!(*strike));
    props.insert("doubleStrike".into(), json!(*double_strike));
    // A blank style box (the selection mixes styles) sends no style, so each run keeps its own;
    // the colour goes with a style that draws a line, or with the blank box (the field is enabled
    // then, as in Word).
    let style = underline_style(underline);
    if let Some(u) = style {
        props.insert("underline".into(), json!(u.ooxml()));
    }
    if style != Some(wordcraft_doc::props::Underline::None) {
        if let Some(c) = wordcraft_doc::Rgb::parse(underline_color) {
            props.insert("underlineColor".into(), json!(c.hex()));
        } else if underline_color.eq_ignore_ascii_case("auto") {
            props.insert("underlineColor".into(), json!("auto"));
        }
    }
    let vert = if *sup {
        "superscript"
    } else if *sub {
        "subscript"
    } else {
        "baseline"
    };
    props.insert("vertAlign".into(), json!(vert));
    props.insert("smallCaps".into(), json!(*small_caps));
    props.insert("caps".into(), json!(*caps));
    props.insert("hidden".into(), json!(*hidden));
    props.insert("spacing".into(), json!(*spacing));
    props.insert("scale".into(), json!(*scale));
    props.insert("position".into(), json!(*position));
    match kern {
        Some(true) => {
            props.insert("kern".into(), json!(kern_at.clamp(1.0, 1638.0)));
        }
        Some(false) => {
            props.insert("kern".into(), json!(0.0));
        }
        None => {}
    }
    // OpenType Features: a box showing nothing (the selected text differs) sends nothing.
    if let Some(l) = ligatures.as_deref().and_then(wordcraft_doc::props::Ligatures::from_ooxml) {
        props.insert(
            "ligatures".into(),
            json!({"standard": l.standard, "contextual": l.contextual, "historical": l.historical, "discretional": l.discretional}),
        );
    }
    if let Some(v) = num_spacing.as_deref().and_then(wordcraft_doc::props::NumSpacing::from_ooxml) {
        props.insert("numSpacing".into(), json!(v.ooxml()));
    }
    if let Some(v) = num_form.as_deref().and_then(wordcraft_doc::props::NumForm::from_ooxml) {
        props.insert("numForm".into(), json!(v.ooxml()));
    }
    match stylistic_set {
        Some(0) => {
            props.insert("stylisticSets".into(), json!([]));
        }
        Some(n) if *n <= STYLISTIC_SET_MAX => {
            props.insert("stylisticSets".into(), json!([{"id": n, "on": true}]));
        }
        _ => {}
    }
    if let Some(on) = contextual_alternates {
        props.insert("contextualAlternates".into(), json!(*on));
    }
    if !font.trim().is_empty() {
        props.insert("font".into(), json!(font.trim()));
    }
    if !font_ea.trim().is_empty() {
        props.insert("fontEa".into(), json!(font_ea.trim()));
    }
    if let Some(s) = crate::font_sizes::parse(size, crate::i18n::current()) {
        props.insert("size".into(), json!(s));
    }
    if let Some(c) = wordcraft_doc::Rgb::parse(color) {
        props.insert("color".into(), json!({"Rgb": [c.0, c.1, c.2]}));
    } else if color.eq_ignore_ascii_case("auto") {
        // Automatic, from the colour field's drop-down (#606).
        props.insert("color".into(), json!("Auto"));
    }
    props
}

/// The underline style named `name` (its `w:u` name), if any.
pub(super) fn underline_style(name: &str) -> Option<wordcraft_doc::props::Underline> {
    wordcraft_doc::props::Underline::ALL.into_iter().find(|u| u.ooxml() == name)
}

/// The Underline style box's entries, in Word's order: (none), Words only, then the lines.
pub(super) const UNDERLINE_STYLES: [(&str, &str); 18] = [
    ("none", "(none)"),
    ("words", "Words only"),
    ("single", "Single"),
    ("double", "Double"),
    ("thick", "Thick"),
    ("dotted", "Dotted"),
    ("dottedHeavy", "Dotted heavy"),
    ("dash", "Dashed"),
    ("dashedHeavy", "Dashed heavy"),
    ("dashLong", "Long dash"),
    ("dashLongHeavy", "Long dash heavy"),
    ("dotDash", "Dot dash"),
    ("dashDotHeavy", "Dot-dash heavy"),
    ("dotDotDash", "Dot dot dash"),
    ("dashDotDotHeavy", "Dot-dot-dash heavy"),
    ("wave", "Wave"),
    ("wavyHeavy", "Wavy heavy"),
    ("wavyDouble", "Double wave"),
];

/// The sample with the Underline style and color boxes and Double strikethrough applied: a
/// blank style box keeps the line [`font_sample_props`] chose.
pub(super) fn font_sample_lines(props: &mut wordcraft_doc::props::CharProps, underline: &str, underline_color: &str, double_strike: bool) {
    if let Some(u) = underline_style(underline)
        && (u != wordcraft_doc::props::Underline::None || props.underline != Some(wordcraft_doc::props::Underline::Dotted))
    {
        props.underline = Some(u);
    }
    props.underline_color = wordcraft_doc::Rgb::parse(underline_color);
    props.double_strike = Some(double_strike);
}

/// Is `c` Chinese, Japanese or Korean text (ideographs, kana, Hangul, CJK punctuation, fullwidth
/// forms)?
pub(super) fn east_asian_char(c: char) -> bool {
    matches!(u32::from(c), 0x1100..=0x11FF | 0x2E80..=0x9FFF | 0xA960..=0xA97F | 0xAC00..=0xD7FF | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFFEF | 0x20000..=0x3FFFF)
}

/// The Font dialog formatting Define New Bullet's bullet (#2786): it opens on the bullet's font,
/// size, bold, italic and colour, and carries the form back (see `Dialog::Font::bullet`).
pub fn font_for_bullet(app: &mut WordApp, form: crate::dialogs_bullet::DefineBulletForm) -> Option<Dialog> {
    let mut d = Dialog::open("font", app)?;
    if let Dialog::Font { font, font_was, size, bold, italic, color, .. } = &mut d {
        if !form.font.is_empty() {
            *font = app.previews.font_shown(&form.font);
            *font_was = font.clone();
        }
        *size = form.size.clone();
        *bold = form.bold;
        *italic = form.italic;
        *color = form.color.clone();
    }
    let props = font_props(&d);
    if let Dialog::Font { start, bullet, .. } = &mut d {
        *start = props;
        *bullet = Some(Box::new(form));
    }
    Some(d)
}

/// The Font dialog's OK or Cancel while it formats Define New Bullet's bullet (#2786): back to
/// that dialog, with the font (its stored English name, and only when the user changed it, so a
/// bullet in the text's font keeps following the text), size, bold, italic and colour on OK.
/// False when the dialog isn't formatting a bullet.
pub(super) fn hand_back_bullet(app: &mut WordApp, d: &mut Dialog, ok: bool) -> bool {
    let Dialog::Font { bullet, font, font_was, size, bold, italic, color, .. } = d else { return false };
    let Some(mut form) = bullet.take() else { return false };
    if ok {
        if font.trim() != font_was.trim() {
            form.font = app.previews.font_stored(font.trim());
        }
        form.size = size.trim().to_string();
        form.bold = *bold;
        form.italic = *italic;
        form.color = color.clone();
    }
    app.dialog = Some(Dialog::Insert(Box::new(crate::dialogs_insert::InsertDialog::DefineBullet(*form))));
    true
}

/// The Font dialog's OK: one formatting step that sets only the properties the user changed, so
/// formatting the dialog can't show or left alone stays as it is. Fonts are set by their stored
/// (English) names, the Latin font for Persian/Arabic text too (as `format.font`).
pub(super) fn apply_font(app: &mut WordApp, d: &Dialog) {
    let Dialog::Font { start, effects, .. } = d else { return };
    let mut changed: serde_json::Map<String, Value> = font_props(d).into_iter().filter(|(k, v)| start.get(k) != Some(v)).collect();
    if let Some(f) = changed.get("font").and_then(Value::as_str).map(str::to_string) {
        let f = app.previews.font_stored(&f);
        changed.insert("font".into(), json!(f));
        changed.insert("fontCs".into(), json!(f));
    }
    if let Some(f) = changed.get("fontEa").and_then(Value::as_str).map(str::to_string) {
        changed.insert("fontEa".into(), json!(app.previews.font_stored(&f)));
    }
    // Automatic underline colour drops the run's own colour, which `format.set` can't do; both
    // commands make one undo step.
    let auto_line = changed.get("underlineColor").and_then(Value::as_str) == Some("auto");
    if auto_line {
        changed.remove("underlineColor");
    }
    let mark = app.session.undo_mark();
    if !changed.is_empty() {
        let _ = app.run("format.set", json!({"props": changed}));
    }
    if auto_line {
        let _ = app.run("format.underlineColor", json!({"color": "auto"}));
        app.session.merge_undo_since(mark);
    }
    // Format Text Effects' changes, after the font's, in the same undo step.
    let fx = effects.as_deref().map(super::text_effects::TextEffectsForm::params).unwrap_or_default();
    if !fx.is_empty() {
        let _ = app.run("format.textEffects", Value::Object(fx));
        app.session.merge_undo_since(mark);
    }
}

/// The Scale box's list, percent, in Word's order; any whole percent in `SCALE_RANGE` can be typed.
pub(super) const SCALES: [f32; 8] = [200.0, 150.0, 100.0, 90.0, 80.0, 66.0, 50.0, 33.0];

/// The percentages the Scale box accepts (`w:w`).
pub(super) const SCALE_RANGE: std::ops::RangeInclusive<f32> = 1.0..=600.0;

/// The largest Spacing or Position By value, points.
pub(super) const BY_MAX: f32 = 1584.0;

/// What a typed Scale means: a whole percent in 1..=600, with or without `%`; `None` = not a scale.
pub(super) fn parse_scale(text: &str) -> Option<f32> {
    let digits = text.trim().strip_suffix('%').unwrap_or(text.trim()).trim();
    // Plain decimals only: "1e2", "NaN" and "inf" parse as floats but aren't percentages.
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    let v = digits.parse::<f32>().ok()?.round();
    SCALE_RANGE.contains(&v).then_some(v)
}

/// The Scale box: one editable combo box, a field showing the percent with the list of common
/// ones under its arrow. Typed text is taken on Enter or when the field loses the focus; text
/// that isn't a scale gives way to the old value again. A list entry is taken at once.
pub(super) fn scale_box(ui: &mut Ui, scale: &mut f32, label: &egui::Response) {
    if !scale.is_finite() {
        *scale = 100.0;
    }
    let shown = format!("{scale}%");
    let text_id = ui.make_persistent_id("fontdlg_scale_text");
    let mut text = ui.data(|d| d.get_temp::<String>(text_id)).unwrap_or_else(|| shown.clone());
    let t = crate::theme::Tokens::get(ui.ctx());
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        let field = ui.add(egui::TextEdit::singleline(&mut text).desired_width(70.0)).labelled_by(label.id);
        if field.has_focus() {
            ui.data_mut(|d| d.insert_temp(text_id, text.clone()));
        } else {
            if field.lost_focus()
                && let Some(v) = parse_scale(&text)
            {
                *scale = v;
            }
            ui.data_mut(|d| d.remove::<String>(text_id));
        }
        let (arrow, arrow_resp) = ui.allocate_exact_size(vec2(16.0, field.rect.height()), egui::Sense::click());
        let arrow_resp = arrow_resp.labelled_by(label.id);
        let fill = if arrow_resp.hovered() { t.hover } else { t.input };
        ui.painter().rect(arrow, 0.0, fill, egui::Stroke::new(1.0, t.input_border), egui::StrokeKind::Inside);
        let size = crate::widgets::DROPDOWN;
        crate::icons::paint(ui.painter(), egui::Rect::from_center_size(arrow.center(), vec2(size, size)), "dropdown", t.icon, t.accent);
        // The list drops from the field's left edge, under the whole box.
        let mut menu_field = arrow_resp.clone();
        menu_field.rect = field.rect.union(arrow);
        craft_ui::combo::Menu::new(ui, &menu_field).show_ui(|ui| {
            for v in SCALES {
                if ui.selectable_label(*scale == v, format!("{v}%")).clicked() {
                    *scale = v;
                    ui.data_mut(|d| d.remove::<String>(text_id));
                    ui.close();
                }
            }
        });
    });
}

/// The Ligatures box's entries, in Word's order: (`w14:ligatures` name, label).
pub(super) const LIGATURES: [(&str, &str); 5] = [
    ("none", "None"),
    ("standard", "Standard Only"),
    ("standardContextual", "Standard and Contextual"),
    ("historicalDiscretional", "Historical and Discretionary"),
    ("all", "All"),
];

/// The Number spacing box's entries: (`w14:numSpacing` name, label).
pub(super) const NUM_SPACINGS: [(&str, &str); 3] = [("default", "Default"), ("proportional", "Proportional"), ("tabular", "Tabular")];

/// The Number forms box's entries: (`w14:numForm` name, label).
pub(super) const NUM_FORMS: [(&str, &str); 3] = [("default", "Default"), ("lining", "Lining"), ("oldStyle", "Old-style")];

/// The highest stylistic set the Stylistic sets box lists (`w14:stylisticSets` ids are 1..=20).
pub(super) const STYLISTIC_SET_MAX: u8 = 20;

/// One of the OpenType Features lists: `value` is the entry's name, `None` (or a name not in
/// `entries`) shows no entry chosen. Labels are translated.
pub(super) fn name_box(ui: &mut Ui, id: &str, value: &mut Option<String>, entries: &[(&str, &str)], label: &egui::Response) {
    let shown = entries.iter().find(|(v, _)| value.as_deref() == Some(*v)).map_or("", |(_, l)| tl!(l));
    let combo = craft_ui::ComboBox::from_id_salt(id).width(220.0).selected_text(shown).show_ui(ui, |ui| {
        for (v, l) in entries {
            if ui.selectable_label(value.as_deref() == Some(*v), tl!(l)).clicked() {
                *value = Some((*v).to_string());
            }
        }
    });
    combo.response.labelled_by(label.id);
}

/// The Stylistic sets list: Default (0) and the sets 1 to 20; `None` shows no entry chosen.
pub(super) fn stylistic_set_box(ui: &mut Ui, value: &mut Option<u8>, label: &egui::Response) {
    let name = |n: u8| if n == 0 { tl!("Default").to_string() } else { n.to_string() };
    let shown = value.map(name).unwrap_or_default();
    let combo = craft_ui::ComboBox::from_id_salt("fontdlg_stylistic_sets").width(220.0).height(400.0).selected_text(shown).show_ui(ui, |ui| {
        for n in 0..=STYLISTIC_SET_MAX {
            if ui.selectable_label(*value == Some(n), name(n)).clicked() {
                *value = Some(n);
            }
        }
    });
    combo.response.labelled_by(label.id);
}

/// The Spacing or Position row: a list of Normal and the two directions (their translated names),
/// then a By box in points.
/// `value` stays signed (`up` positive, `down` negative); choosing a direction from Normal puts
/// `first_by` in By, and Normal empties and disables it.
pub(super) fn signed_by_box(ui: &mut Ui, id: &str, value: &mut f32, (up, down): (&str, &str), first_by: f32, label: &egui::Response) {
    if !value.is_finite() {
        *value = 0.0;
    }
    ui.horizontal(|ui| {
        // 0 = Normal, 1 = `up`, -1 = `down`.
        let mode: i8 = if *value > 0.0 {
            1
        } else if *value < 0.0 {
            -1
        } else {
            0
        };
        let entries: [(i8, &str); 3] = [(0, tl!("Normal")), (1, up), (-1, down)];
        let shown = entries.iter().find(|(m, _)| *m == mode).map_or("", |(_, l)| l);
        let combo = craft_ui::ComboBox::from_id_salt(id).width(110.0).selected_text(shown).show_ui(ui, |ui| {
            for (m, l) in entries {
                if ui.selectable_label(mode == m, l).clicked() && m != mode {
                    let by = if mode == 0 { first_by } else { value.abs() };
                    *value = f32::from(m) * by;
                }
            }
        });
        combo.response.labelled_by(label.id);
        let by_label = ui.label(tl!("By:"));
        ui.add_enabled_ui(mode != 0, |ui| {
            if mode == 0 {
                // Empty while Normal.
                let mut blank = String::new();
                ui.add_sized(vec2(70.0, ui.spacing().interact_size.y), egui::TextEdit::singleline(&mut blank)).labelled_by(by_label.id);
            } else {
                let mut by = value.abs();
                let field = egui::DragValue::new(&mut by).speed(0.1).range(0.0..=BY_MAX).max_decimals(2).suffix(" pt");
                if ui.add(field).labelled_by(by_label.id).changed() {
                    // A By of nothing is Normal: the list keeps in step.
                    *value = f32::from(mode) * by;
                }
            }
        });
    });
}
