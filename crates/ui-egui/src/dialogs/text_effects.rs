//! Font › Text Effects…: Format Text Effects, the text fill and outline and the shadow,
//! reflection and glow of the Font dialog's text. Its OK keeps the form in the Font dialog, whose
//! OK applies it (`format.textEffects`, only the parts changed) in the same undo step as the rest
//! of the dialog; either dialog's Cancel drops it.

use super::chrome::color_field;
use super::{Ui, Value, WordApp, json, vec2};
use wordcraft_doc::Rgb;
use wordcraft_doc::effects::{Glow, Shadow};
use wordcraft_doc::wordart::{GradStop, Reflection, TextEffects, TextFill, TextOutline};

/// Transparency, percent.
const PERCENT: std::ops::RangeInclusive<f32> = 0.0..=100.0;
/// Outline width, points (Word's line width limit).
const LINE_WIDTH: std::ops::RangeInclusive<f32> = 0.0..=1584.0;
/// Shadow blur, points.
const BLUR: std::ops::RangeInclusive<f32> = 0.0..=100.0;
/// Shadow and reflection distance, points.
const DISTANCE: std::ops::RangeInclusive<f32> = 0.0..=200.0;
/// Shadow and gradient angle, degrees.
const ANGLE: std::ops::RangeInclusive<f32> = 0.0..=359.9;
/// Glow size, points.
const GLOW_SIZE: std::ops::RangeInclusive<f32> = 0.0..=150.0;

/// Text Fill's choice. `Unchanged`: none chosen (the text's own colour, or the selection's own
/// fills), and OK leaves the fill alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FillKind {
    Unchanged,
    None,
    Solid,
    Gradient,
}

/// Text Outline's choice. `Unchanged`: none chosen, and OK leaves the outline alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    Unchanged,
    None,
    Solid,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShadowForm {
    pub color: String,
    pub transparency: f32,
    pub blur: f32,
    pub angle: f32,
    pub distance: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReflectionForm {
    pub transparency: f32,
    pub size: f32,
    pub distance: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GlowForm {
    pub color: String,
    pub size: f32,
    pub transparency: f32,
}

/// Format Text Effects. Colours are `RRGGBB`; lengths points, angles degrees, transparencies
/// percent.
#[derive(Clone, Debug, PartialEq)]
pub struct TextEffectsForm {
    /// 0 Text Fill & Outline, 1 Text Effects.
    pub tab: u8,
    pub fill: FillKind,
    pub fill_color: String,
    pub fill_transparency: f32,
    pub grad_a: String,
    pub grad_b: String,
    pub grad_angle: f32,
    pub outline: LineKind,
    pub line_color: String,
    pub line_transparency: f32,
    pub line_width: f32,
    pub shadow: Option<ShadowForm>,
    pub reflection: Option<ReflectionForm>,
    pub glow: Option<GlowForm>,
    /// The form as it opened on the text's effects: OK sends only what differs from it.
    start: Option<Box<TextEffectsForm>>,
    /// The text's effects when it opened, for the Font dialog's preview.
    base: Option<Box<TextEffects>>,
}

impl TextEffectsForm {
    /// The form for the text the Font dialog formats: a selected shape's or text box's text from
    /// its start, otherwise the caret's run or the selection's first (as typing reads it).
    pub fn read(app: &WordApp) -> TextEffectsForm {
        let s = &app.session;
        let props = match wordcraft_engine::cmd::wordart::box_story(s) {
            Some(id) => s.doc.para_at(&s.doc.start_of(wordcraft_doc::StoryRef::Part(id))).map(|p| p.props_at(0).clone()).unwrap_or_default(),
            None => s.typing_props(),
        };
        TextEffectsForm::of(props.text_effects.as_deref())
    }

    /// The form showing `fx` (`None`: no effects).
    pub fn of(fx: Option<&TextEffects>) -> TextEffectsForm {
        let black = || Rgb::BLACK.hex();
        let mut f = TextEffectsForm {
            tab: 0,
            fill: FillKind::Unchanged,
            fill_color: black(),
            fill_transparency: 0.0,
            grad_a: black(),
            grad_b: Rgb::WHITE.hex(),
            grad_angle: 90.0,
            outline: LineKind::Unchanged,
            line_color: black(),
            line_transparency: 0.0,
            line_width: TextOutline::default().width,
            shadow: None,
            reflection: None,
            glow: None,
            start: None,
            base: fx.map(|fx| Box::new(fx.clone())),
        };
        if let Some(fx) = fx {
            match &fx.fill {
                Some(TextFill::None) => f.fill = FillKind::None,
                Some(TextFill::Solid { color, transparency }) => {
                    (f.fill, f.fill_color, f.fill_transparency) = (FillKind::Solid, color.hex(), *transparency);
                }
                Some(TextFill::Gradient { stops, angle, .. }) => {
                    f.fill = FillKind::Gradient;
                    if let (Some(a), Some(b)) = (stops.first(), stops.last()) {
                        (f.grad_a, f.grad_b) = (a.color.hex(), b.color.hex());
                    }
                    f.grad_angle = angle.rem_euclid(360.0).min(*ANGLE.end());
                }
                None => {}
            }
            match fx.outline {
                Some(TextOutline { color: None, .. }) => f.outline = LineKind::None,
                Some(TextOutline { color: Some(c), width, transparency }) => {
                    (f.outline, f.line_color, f.line_width, f.line_transparency) = (LineKind::Solid, c.hex(), width, transparency);
                }
                None => {}
            }
            f.shadow = fx.shadow.as_ref().map(|s| ShadowForm {
                color: s.color.hex(),
                transparency: s.transparency,
                blur: s.blur,
                angle: s.angle.rem_euclid(360.0).min(*ANGLE.end()),
                distance: s.distance,
            });
            f.reflection = fx.reflection.map(|r| ReflectionForm { transparency: r.transparency, size: r.size, distance: r.distance });
            f.glow = fx.glow.map(|g| GlowForm { color: g.color.hex(), size: g.size, transparency: g.transparency });
        }
        let start = f.clone();
        f.start = Some(Box::new(start));
        f
    }

    /// Each part as `format.textEffects` takes it; a fill or outline left unchosen is absent.
    fn parts(&self) -> serde_json::Map<String, Value> {
        let hex = |c: &str| Rgb::parse(c).unwrap_or(Rgb::BLACK).hex();
        let mut m = serde_json::Map::new();
        match self.fill {
            FillKind::Unchanged => {}
            FillKind::None => {
                m.insert("fill".into(), json!("none"));
            }
            FillKind::Solid => {
                m.insert("fill".into(), json!({"color": hex(&self.fill_color), "transparency": self.fill_transparency}));
            }
            FillKind::Gradient => {
                m.insert("fill".into(), json!({"gradient": [hex(&self.grad_a), hex(&self.grad_b)], "angle": self.grad_angle}));
            }
        }
        match self.outline {
            LineKind::Unchanged => {}
            LineKind::None => {
                m.insert("outline".into(), json!("none"));
            }
            LineKind::Solid => {
                m.insert("outline".into(), json!({"color": hex(&self.line_color), "width": self.line_width, "transparency": self.line_transparency}));
            }
        }
        m.insert(
            "shadow".into(),
            self.shadow.as_ref().map_or(
                Value::Null,
                |s| json!({"color": hex(&s.color), "transparency": s.transparency, "blur": s.blur, "distance": s.distance, "angle": s.angle}),
            ),
        );
        m.insert(
            "reflection".into(),
            self.reflection.as_ref().map_or(Value::Null, |r| json!({"transparency": r.transparency, "size": r.size, "distance": r.distance})),
        );
        m.insert(
            "glow".into(),
            self.glow.as_ref().map_or(Value::Null, |g| json!({"color": hex(&g.color), "size": g.size, "transparency": g.transparency})),
        );
        m
    }

    /// The `format.textEffects` params for what the user changed: empty when nothing was.
    pub fn params(&self) -> serde_json::Map<String, Value> {
        let was = self.start.as_deref().map(TextEffectsForm::parts).unwrap_or_default();
        self.parts().into_iter().filter(|(k, v)| was.get(k) != Some(v)).collect()
    }

    /// The effects the text would have, for the Font dialog's preview.
    pub fn preview(&self) -> Option<TextEffects> {
        let params = self.params();
        let mut fx = self.base.as_deref().cloned().unwrap_or_default();
        let rgb = |c: &str| Rgb::parse(c).unwrap_or(Rgb::BLACK);
        if params.contains_key("fill") {
            fx.fill = match self.fill {
                FillKind::Unchanged => fx.fill,
                FillKind::None => Some(TextFill::None),
                FillKind::Solid => Some(TextFill::Solid { color: rgb(&self.fill_color), transparency: self.fill_transparency }),
                FillKind::Gradient => Some(TextFill::Gradient {
                    stops: vec![
                        GradStop { pos: 0.0, color: rgb(&self.grad_a), transparency: 0.0 },
                        GradStop { pos: 100.0, color: rgb(&self.grad_b), transparency: 0.0 },
                    ],
                    angle: self.grad_angle,
                    path: None,
                }),
            };
        }
        if params.contains_key("outline") {
            fx.outline = match self.outline {
                LineKind::Unchanged => fx.outline,
                LineKind::None => Some(TextOutline { color: None, ..TextOutline::default() }),
                LineKind::Solid => {
                    Some(TextOutline { color: Some(rgb(&self.line_color)), width: self.line_width, transparency: self.line_transparency })
                }
            };
        }
        if params.contains_key("shadow") {
            fx.shadow = self.shadow.as_ref().map(|s| Shadow {
                color: rgb(&s.color),
                transparency: s.transparency,
                blur: s.blur,
                distance: s.distance,
                angle: s.angle,
                ..Shadow::default()
            });
            fx.shadow_extra = None;
        }
        if params.contains_key("reflection") {
            fx.reflection = self.reflection.as_ref().map(|r| Reflection {
                transparency: r.transparency,
                size: r.size,
                distance: r.distance,
                ..Reflection::default()
            });
        }
        if params.contains_key("glow") {
            fx.glow = self.glow.as_ref().map(|g| Glow { color: rgb(&g.color), size: g.size, transparency: g.transparency });
        }
        let fx = fx.sanitized();
        (!fx.is_empty()).then_some(fx)
    }
}

/// A number box in `range`, labelled by `label`, with `unit` after it.
fn number(ui: &mut Ui, label: &egui::Response, value: &mut f32, range: std::ops::RangeInclusive<f32>, unit: &str) {
    if !value.is_finite() {
        *value = *range.start();
    }
    *value = value.clamp(*range.start(), *range.end());
    ui.horizontal(|ui| {
        ui.add(egui::DragValue::new(value).speed(0.5).range(range).max_decimals(1)).labelled_by(label.id);
        ui.label(unit);
    });
}

/// One row of a section's table: a label and its control.
fn row(t: &mut crate::rtl::Rows<'_>, text: &str, add: impl FnOnce(&mut Ui, &egui::Response)) {
    t.row(|r| {
        let label = r.cell(|ui| ui.label(text));
        r.cell(|ui| add(ui, &label));
    });
}

/// A labelled colour box, scoped by `salt` so each keeps its own Colors dialog.
fn colour(ui: &mut Ui, theme: &[Rgb], salt: &str, value: &mut String) {
    ui.push_id(salt, |ui| color_field(ui, theme, value, "Automatic", "000000"));
}

/// Format Text Effects, open above the Font dialog while `edit` holds the form. OK keeps it in
/// `kept`; Cancel (or Escape) leaves `kept` as it was.
pub(super) fn modal(app: &WordApp, ui: &mut Ui, kept: &mut Option<Box<TextEffectsForm>>, edit: &mut Option<Box<TextEffectsForm>>) {
    let Some(f) = edit.as_deref_mut() else { return };
    let theme = app.session.doc.settings.theme_colors.clone();
    let mut answer = None;
    let modal = egui::Modal::new(egui::Id::unique("wordcraft.formatTextEffects")).show(ui.ctx(), |ui| {
        ui.set_min_width(360.0);
        ui.heading(tl!("Format Text Effects"));
        let names = [tl!("Text Fill & Outline").to_string(), tl!("Text Effects").to_string()];
        if let Some(k) = crate::widgets::dialog_tabs(ui, &names, usize::from(f.tab)) {
            f.tab = u8::try_from(k).unwrap_or(0);
        }
        ui.add_space(6.0);
        if f.tab == 0 {
            fill_and_outline(ui, &theme, f);
        } else {
            effects(ui, &theme, f);
        }
        ui.add_space(8.0);
        ui.with_layout(crate::rtl::far_side(ui, egui::Align::Center), |ui| {
            let keys = !crate::colors::is_open(ui.ctx());
            let (okb, cancelb) = crate::dialogs::ok_cancel_responses(ui, |ui| ui.add(crate::widgets::primary_button(ui, tl!("OK"))), tl!("Cancel"));
            if okb.clicked() || (keys && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                answer = Some(true);
            }
            if cancelb.clicked() {
                answer = Some(false);
            }
        });
    });
    if modal.should_close() && !crate::colors::is_open(ui.ctx()) {
        answer = answer.or(Some(false));
    }
    match answer {
        Some(true) => *kept = edit.take(),
        Some(false) => *edit = None,
        None => {}
    }
}

fn fill_and_outline(ui: &mut Ui, theme: &[Rgb], f: &mut TextEffectsForm) {
    crate::widgets::section(ui, tl!("Text Fill"), |ui| {
        ui.horizontal_wrapped(|ui| {
            for (k, l) in [(FillKind::None, tl!("No fill")), (FillKind::Solid, tl!("Solid fill")), (FillKind::Gradient, tl!("Gradient fill"))] {
                if ui.radio(f.fill == k, l).clicked() {
                    f.fill = k;
                }
            }
        });
        match f.fill {
            FillKind::Solid => {
                crate::rtl::Table::new("fxdlg_fill").columns(2).spacing(vec2(10.0, 6.0)).show(ui, |t| {
                    row(t, tl!("Color:"), |ui, _| colour(ui, theme, "fill", &mut f.fill_color));
                    row(t, tl!("Transparency:"), |ui, l| number(ui, l, &mut f.fill_transparency, PERCENT, "%"));
                });
            }
            FillKind::Gradient => {
                crate::rtl::Table::new("fxdlg_grad").columns(2).spacing(vec2(10.0, 6.0)).show(ui, |t| {
                    row(t, tl!("Start color:"), |ui, _| colour(ui, theme, "grad_a", &mut f.grad_a));
                    row(t, tl!("End color:"), |ui, _| colour(ui, theme, "grad_b", &mut f.grad_b));
                    row(t, tl!("Angle:"), |ui, l| number(ui, l, &mut f.grad_angle, ANGLE, "°"));
                });
            }
            FillKind::None | FillKind::Unchanged => {}
        }
    });
    crate::widgets::section(ui, tl!("Text Outline"), |ui| {
        ui.horizontal_wrapped(|ui| {
            for (k, l) in [(LineKind::None, tl!("No line")), (LineKind::Solid, tl!("Solid line"))] {
                if ui.radio(f.outline == k, l).clicked() {
                    f.outline = k;
                }
            }
        });
        if f.outline == LineKind::Solid {
            crate::rtl::Table::new("fxdlg_line").columns(2).spacing(vec2(10.0, 6.0)).show(ui, |t| {
                row(t, tl!("Color:"), |ui, _| colour(ui, theme, "line", &mut f.line_color));
                row(t, tl!("Transparency:"), |ui, l| number(ui, l, &mut f.line_transparency, PERCENT, "%"));
                row(t, tl!("Width:"), |ui, l| number(ui, l, &mut f.line_width, LINE_WIDTH, tl!("pt")));
            });
        }
    });
}

fn effects(ui: &mut Ui, theme: &[Rgb], f: &mut TextEffectsForm) {
    crate::widgets::section(ui, tl!("Shadow"), |ui| {
        let mut on = f.shadow.is_some();
        if ui.checkbox(&mut on, tl!("Shadow")).changed() {
            f.shadow = on.then(|| {
                let d = Shadow::default();
                ShadowForm { color: d.color.hex(), transparency: d.transparency, blur: d.blur, angle: d.angle, distance: d.distance }
            });
        }
        if let Some(s) = f.shadow.as_mut() {
            crate::rtl::Table::new("fxdlg_shadow").columns(2).spacing(vec2(10.0, 6.0)).show(ui, |t| {
                row(t, tl!("Color:"), |ui, _| colour(ui, theme, "shadow", &mut s.color));
                row(t, tl!("Transparency:"), |ui, l| number(ui, l, &mut s.transparency, PERCENT, "%"));
                row(t, tl!("Blur:"), |ui, l| number(ui, l, &mut s.blur, BLUR, tl!("pt")));
                row(t, tl!("Angle:"), |ui, l| number(ui, l, &mut s.angle, ANGLE, "°"));
                row(t, tl!("Distance:"), |ui, l| number(ui, l, &mut s.distance, DISTANCE, tl!("pt")));
            });
        }
    });
    crate::widgets::section(ui, tl!("Reflection"), |ui| {
        let mut on = f.reflection.is_some();
        if ui.checkbox(&mut on, tl!("Reflection")).changed() {
            f.reflection = on.then(|| {
                let d = Reflection::default();
                ReflectionForm { transparency: d.transparency, size: d.size, distance: d.distance }
            });
        }
        if let Some(r) = f.reflection.as_mut() {
            crate::rtl::Table::new("fxdlg_reflection").columns(2).spacing(vec2(10.0, 6.0)).show(ui, |t| {
                row(t, tl!("Transparency:"), |ui, l| number(ui, l, &mut r.transparency, PERCENT, "%"));
                row(t, tl!("Size:"), |ui, l| number(ui, l, &mut r.size, PERCENT, "%"));
                row(t, tl!("Distance:"), |ui, l| number(ui, l, &mut r.distance, DISTANCE, tl!("pt")));
            });
        }
    });
    crate::widgets::section(ui, tl!("Glow"), |ui| {
        let mut on = f.glow.is_some();
        if ui.checkbox(&mut on, tl!("Glow")).changed() {
            f.glow = on.then(|| {
                let d = Glow::default();
                GlowForm { color: d.color.hex(), size: d.size, transparency: d.transparency }
            });
        }
        if let Some(g) = f.glow.as_mut() {
            crate::rtl::Table::new("fxdlg_glow").columns(2).spacing(vec2(10.0, 6.0)).show(ui, |t| {
                row(t, tl!("Color:"), |ui, _| colour(ui, theme, "glow", &mut g.color));
                row(t, tl!("Size:"), |ui, l| number(ui, l, &mut g.size, GLOW_SIZE, tl!("pt")));
                row(t, tl!("Transparency:"), |ui, l| number(ui, l, &mut g.transparency, PERCENT, "%"));
            });
        }
    });
}
