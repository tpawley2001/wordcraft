//! The Format Frame dialog (right-click a framed paragraph › Format Frame…): text wrapping, size,
//! horizontal and vertical position, distance from text, Move with text, Lock anchor and
//! Remove Frame. It reads `format.frameInfo` and its OK runs `format.frame` with only what
//! changed; Remove Frame runs `format.removeFrame`.

use super::{MeasureExt, Rect, Sense, Serialize, Stroke, Tokens, Ui, Value, WordApp, buttons, json, semibold, vec2};

/// Horizontal position names, as `format.frame` takes them, with their labels.
const X_NAMES: [(&str, &str); 5] = [("left", "Left"), ("right", "Right"), ("center", "Center"), ("inside", "Inside"), ("outside", "Outside")];
/// Vertical position names.
const Y_NAMES: [(&str, &str); 5] = [("top", "Top"), ("bottom", "Bottom"), ("center", "Center"), ("inside", "Inside"), ("outside", "Outside")];
const X_ANCHORS: [(&str, &str); 3] = [("margin", "Margin"), ("page", "Page"), ("column", "Column")];
const Y_ANCHORS: [(&str, &str); 3] = [("margin", "Margin"), ("page", "Page"), ("paragraph", "Paragraph")];
/// The largest length the engine takes, points.
const MAX_PT: f32 = 1584.0;

/// One axis of the dialog. `position` is the combo box's text: a position's (translated) name or
/// a length in the interface unit.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FrameAxis {
    pub position: String,
    pub relative_to: String,
    /// In the interface unit.
    pub distance: f32,
}

/// The Format Frame dialog's fields. Lengths are in the interface unit.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FrameForm {
    /// `none` or `around`.
    pub wrap: String,
    pub width_exact: bool,
    pub width: f32,
    /// `auto`, `atLeast` or `exactly`.
    pub height_rule: String,
    pub height: f32,
    pub horizontal: FrameAxis,
    pub vertical: FrameAxis,
    pub move_with_text: bool,
    pub lock_anchor: bool,
    /// The values the dialog opened with: OK sends only what differs from them.
    #[serde(skip)]
    pub initial: Option<Box<FrameForm>>,
}

/// A position for the combo box's text: a name's label or a length.
fn position_text(v: &Value, names: &[(&str, &str)]) -> String {
    match v {
        Value::String(n) => names.iter().find(|(k, _)| k == n).map(|(_, l)| tl!(*l).to_string()).unwrap_or_default(),
        v => crate::options::length(v.as_f64().unwrap_or_default() as f32),
    }
}

/// The combo box's text as `format.frame` takes it: a name, or a length in points.
fn position_value(text: &str, names: &[(&str, &str)]) -> Option<Value> {
    let t = text.trim();
    if let Some((k, _)) = names.iter().find(|(k, l)| t.eq_ignore_ascii_case(tl!(*l)) || t.eq_ignore_ascii_case(k)) {
        return Some(json!(k));
    }
    let unit = crate::options::unit();
    let pt = crate::options::parse_length(t, unit)? as f32 * unit.pt_per_unit();
    (pt.is_finite() && pt.abs() <= MAX_PT).then(|| json!(pt))
}

impl FrameAxis {
    fn read(v: &Value, names: &[(&str, &str)]) -> FrameAxis {
        let unit = crate::options::unit().pt_per_unit();
        FrameAxis {
            position: position_text(v.get("position").unwrap_or(&Value::Null), names),
            relative_to: v.get("relativeTo").and_then(Value::as_str).unwrap_or_default().to_string(),
            distance: v.get("distance").and_then(Value::as_f64).unwrap_or_default() as f32 / unit,
        }
    }

    /// What changed since `was`, as `format.frame`'s axis object; `None` when nothing did.
    fn changes(&self, was: &FrameAxis, names: &[(&str, &str)]) -> Option<Value> {
        let unit = crate::options::unit().pt_per_unit();
        let mut o = serde_json::Map::new();
        if self.position != was.position
            && let Some(p) = position_value(&self.position, names)
        {
            o.insert("position".into(), p);
        }
        if self.relative_to != was.relative_to {
            o.insert("relativeTo".into(), json!(self.relative_to));
        }
        if self.distance != was.distance {
            o.insert("distance".into(), json!((self.distance * unit).clamp(0.0, MAX_PT)));
        }
        (!o.is_empty()).then_some(Value::Object(o))
    }
}

impl FrameForm {
    /// The frame at the selection; `None` when the selection isn't in one.
    pub fn read(app: &WordApp) -> Option<FrameForm> {
        let info = wordcraft_engine::cmd::frames::frame_info(&app.session)?;
        let unit = crate::options::unit().pt_per_unit();
        let num = |v: Option<&Value>| v.and_then(Value::as_f64).map(|x| x as f32 / unit);
        let height = info.get("height").filter(|h| !h.is_null());
        let mut f = FrameForm {
            wrap: info.get("wrap").and_then(Value::as_str).unwrap_or("around").to_string(),
            width_exact: num(info.get("width")).is_some(),
            width: num(info.get("width")).unwrap_or(0.0),
            height_rule: height.and_then(|h| h.get("rule")).and_then(Value::as_str).unwrap_or("auto").to_string(),
            height: num(height.and_then(|h| h.get("value"))).unwrap_or(0.0),
            horizontal: FrameAxis::read(info.get("horizontal").unwrap_or(&Value::Null), &X_NAMES),
            vertical: FrameAxis::read(info.get("vertical").unwrap_or(&Value::Null), &Y_NAMES),
            move_with_text: info.get("moveWithText").and_then(Value::as_bool).unwrap_or(false),
            lock_anchor: info.get("lockAnchor").and_then(Value::as_bool).unwrap_or(false),
            initial: None,
        };
        f.initial = Some(Box::new(f.clone()));
        Some(f)
    }

    /// Both position boxes hold a name or a length.
    pub fn valid(&self) -> bool {
        position_value(&self.horizontal.position, &X_NAMES).is_some() && position_value(&self.vertical.position, &Y_NAMES).is_some()
    }

    /// `format.frame` parameters: only what differs from what the dialog opened with.
    pub fn params(&self) -> Value {
        let unit = crate::options::unit().pt_per_unit();
        let was = self.initial.as_deref().cloned().unwrap_or_else(|| FrameForm { initial: None, wrap: String::new(), ..self.clone() });
        let mut o = serde_json::Map::new();
        if self.wrap != was.wrap {
            o.insert("wrap".into(), json!(self.wrap));
        }
        if self.width_exact != was.width_exact || (self.width_exact && self.width != was.width) {
            let w = self.width_exact.then(|| (self.width * unit).clamp(1.0, MAX_PT));
            o.insert("width".into(), json!(w));
        }
        let auto = self.height_rule == "auto";
        if self.height_rule != was.height_rule || (!auto && self.height != was.height) {
            let h = if auto { Value::Null } else { json!({"rule": self.height_rule, "value": (self.height * unit).clamp(1.0, MAX_PT)}) };
            o.insert("height".into(), h);
        }
        if let Some(h) = self.horizontal.changes(&was.horizontal, &X_NAMES) {
            o.insert("horizontal".into(), h);
        }
        if let Some(v) = self.vertical.changes(&was.vertical, &Y_NAMES) {
            o.insert("vertical".into(), v);
        }
        if self.move_with_text != was.move_with_text {
            o.insert("moveWithText".into(), json!(self.move_with_text));
        }
        if self.lock_anchor != was.lock_anchor {
            o.insert("lockAnchor".into(), json!(self.lock_anchor));
        }
        Value::Object(o)
    }
}

/// A Text wrapping picture button: a frame with text lines beside it (Around) or only above and
/// below it (None).
fn wrap_button(ui: &mut Ui, f: &mut FrameForm, value: &str, label: &str) {
    let t = Tokens::get(ui.ctx());
    let on = f.wrap == value;
    ui.vertical(|ui| {
        let (r, resp) = ui.allocate_exact_size(vec2(56.0, 56.0), Sense::click());
        let label = tl!(label);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, label));
        let p = ui.painter();
        p.rect_filled(r, 2.0, if on { t.checked } else { t.input });
        let border = if resp.has_focus() {
            t.focus
        } else if on {
            t.accent
        } else {
            t.border
        };
        p.rect_stroke(r, 2.0, Stroke::new(if on || resp.has_focus() { 2.0 } else { 1.0 }, border), egui::StrokeKind::Inside);
        let line = Stroke::new(1.5, t.text_dim);
        let inner = r.shrink(8.0);
        let frame = Rect::from_min_size(inner.left_top() + vec2(0.0, 14.0), vec2(18.0, 12.0));
        for i in 0..6 {
            let y = inner.top() + 3.0 + i as f32 * 7.0;
            let beside = y > frame.top() - 2.0 && y < frame.bottom() + 2.0;
            let x0 = if beside { frame.right() + 4.0 } else { inner.left() };
            if !beside || value == "around" {
                p.line_segment([egui::pos2(x0, y), egui::pos2(inner.right(), y)], line);
            }
        }
        p.rect_stroke(frame, 0.0, Stroke::new(1.5, t.accent), egui::StrokeKind::Inside);
        ui.label(label);
        if resp.clicked() {
            f.wrap = value.to_string();
        }
    });
}

/// A labelled drop-down of `(value, label)` choices.
fn choice(ui: &mut Ui, id: &str, label: &egui::Response, value: &mut String, items: &[(&str, &str)]) {
    let shown = items.iter().find(|(k, _)| k == value).map(|(_, l)| tl!(*l).to_string()).unwrap_or_default();
    let combo = craft_ui::ComboBox::from_id_salt(id).width(120.0).selected_text(shown).show_ui(ui, |ui| {
        for (k, l) in items {
            if ui.selectable_label(value == k, tl!(*l)).clicked() {
                *value = k.to_string();
            }
        }
    });
    combo.response.labelled_by(label.id);
}

/// A length box in the interface unit.
fn length_box(ui: &mut Ui, value: &mut f32, lo: f32, label: &egui::Response) {
    let unit = crate::options::unit();
    let per = unit.pt_per_unit();
    ui.add(egui::DragValue::new(value).speed(3.6 / per).range(lo / per..=MAX_PT / per).max_decimals(2).measure(unit)).labelled_by(label.id);
}

/// One of the Horizontal / Vertical sections.
fn axis_ui(ui: &mut Ui, id: &'static str, a: &mut FrameAxis, names: &[(&str, &str)], anchors: &[(&str, &str)]) {
    crate::rtl::Table::new(id).columns(4).spacing(vec2(10.0, 6.0)).show(ui, |t| {
        t.row(|r| {
            r.cell(|ui| ui.label(tl!("Position:")));
            r.cell(|ui| {
                let items: Vec<String> = names.iter().map(|(_, l)| tl!(*l).to_string()).collect();
                let current = a.position.clone();
                if let Some(v) = crate::widgets::combo_hint(ui, &format!("{id}_pos"), 120.0, &current, &items, None, tl!("Position:")) {
                    a.position = v;
                }
            });
            let mut rel = None;
            r.cell(|ui| rel = Some(ui.label(tl!("Relative to:"))));
            r.cell(|ui| {
                if let Some(rel) = &rel {
                    choice(ui, &format!("{id}_rel"), rel, &mut a.relative_to, anchors);
                }
            });
        });
        t.row(|r| {
            r.cell(|_| {});
            r.cell(|_| {});
            let mut dist = None;
            r.cell(|ui| dist = Some(ui.label(tl!("Distance from text:"))));
            r.cell(|ui| {
                if let Some(dist) = &dist {
                    length_box(ui, &mut a.distance, 0.0, dist);
                }
            });
        });
    });
}

/// Draws the dialog; returns true to close it.
pub(super) fn frame_ui(app: &mut WordApp, ui: &mut Ui, f: &mut FrameForm) -> bool {
    ui.label(egui::RichText::new(tl!("Text wrapping")).font(semibold(12.5)));
    ui.horizontal(|ui| {
        wrap_button(ui, f, "none", "None");
        ui.add_space(12.0);
        wrap_button(ui, f, "around", "Around");
    });
    ui.add_space(6.0);
    ui.label(egui::RichText::new(tl!("Size")).font(semibold(12.5)));
    crate::rtl::Table::new("frame_size").columns(4).spacing(vec2(10.0, 6.0)).show(ui, |t| {
        t.row(|r| {
            let mut wl = None;
            r.cell(|ui| wl = Some(ui.label(tl!("Width:"))));
            r.cell(|ui| {
                let mut rule = if f.width_exact { "exactly" } else { "auto" }.to_string();
                if let Some(wl) = &wl {
                    choice(ui, "frame_width", wl, &mut rule, &[("auto", "Auto"), ("exactly", "Exactly")]);
                }
                if (rule == "exactly") != f.width_exact {
                    f.width_exact = rule == "exactly";
                    if f.width_exact && f.width <= 0.0 {
                        f.width = 72.0 / crate::options::unit().pt_per_unit();
                    }
                }
            });
            let mut at = None;
            r.cell(|ui| at = Some(ui.label(tl!("At:"))));
            r.cell(|ui| {
                ui.add_enabled_ui(f.width_exact, |ui| {
                    if let Some(at) = &at {
                        length_box(ui, &mut f.width, 1.0, at);
                    }
                });
            });
        });
        t.row(|r| {
            let mut hl = None;
            r.cell(|ui| hl = Some(ui.label(tl!("Height:"))));
            r.cell(|ui| {
                if let Some(hl) = &hl {
                    let was = f.height_rule.clone();
                    choice(ui, "frame_height", hl, &mut f.height_rule, &[("auto", "Auto"), ("atLeast", "At least"), ("exactly", "Exactly")]);
                    if was == "auto" && f.height_rule != "auto" && f.height <= 0.0 {
                        f.height = 72.0 / crate::options::unit().pt_per_unit();
                    }
                }
            });
            let mut at = None;
            r.cell(|ui| at = Some(ui.label(tl!("At:"))));
            r.cell(|ui| {
                ui.add_enabled_ui(f.height_rule != "auto", |ui| {
                    if let Some(at) = &at {
                        length_box(ui, &mut f.height, 1.0, at);
                    }
                });
            });
        });
    });
    ui.add_space(6.0);
    ui.label(egui::RichText::new(tl!("Horizontal")).font(semibold(12.5)));
    axis_ui(ui, "frame_h", &mut f.horizontal, &X_NAMES, &X_ANCHORS);
    ui.add_space(6.0);
    ui.label(egui::RichText::new(tl!("Vertical")).font(semibold(12.5)));
    let was_rel = f.vertical.relative_to.clone();
    axis_ui(ui, "frame_v", &mut f.vertical, &Y_NAMES, &Y_ANCHORS);
    // Move with text and Relative to: Paragraph are one setting.
    if f.vertical.relative_to != was_rel {
        f.move_with_text = f.vertical.relative_to == "paragraph";
    }
    ui.horizontal(|ui| {
        if ui.checkbox(&mut f.move_with_text, tl!("Move with text")).changed() {
            f.vertical.relative_to = if f.move_with_text { "paragraph" } else { "margin" }.to_string();
        }
        ui.checkbox(&mut f.lock_anchor, tl!("Lock anchor"));
    });
    if !f.valid() {
        ui.colored_label(Tokens::get(ui.ctx()).red, tl!("Not a valid position."));
    }
    ui.add_space(4.0);
    let mut removed = false;
    ui.horizontal(|ui| {
        if ui.button(tl!("Remove Frame")).clicked() {
            removed = true;
        }
    });
    if removed {
        let _ = app.run("format.removeFrame", json!({}));
        return true;
    }
    let (ok, cancel) = buttons(ui, "OK", "Cancel", f.valid());
    if ok {
        let p = f.params();
        if p.as_object().is_some_and(|o| !o.is_empty()) {
            let _ = app.run("format.frame", p);
        }
    }
    ok || cancel
}
