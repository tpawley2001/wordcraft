//! Design › Page Color › Fill Effects…: the page's gradient, texture, pattern or picture background
//! (from storytold/wordcraft#5991). The dialog edits a draft of the fill, with a preview of the
//! page; OK runs `design.pageFill` as one undo step and Cancel leaves the document as it was. The
//! Texture tab tiles a picture file over the page at its own size and the Picture tab stretches one
//! over the whole page; a picked file stays in the draft until OK.

use egui::{Color32, Id, Rect, Sense, Stroke, Ui, pos2, vec2};
use serde::Serialize;
use serde_json::{Value, json};
use std::sync::Arc;
use wordcraft_doc::fill::{Fill, Gradient, GradientFlip, GradientKind, PathShape};
use wordcraft_doc::wordart::{GradStop, MAX_STOPS};
use wordcraft_doc::{Document, PagePattern, Rgb};

use crate::WordApp;
use crate::theme::Tokens;

/// The fill the dialog will apply on OK.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "fill", rename_all = "camelCase")]
pub enum DraftFill {
    None,
    Solid {
        color: Rgb,
    },
    Gradient(GradientDraft),
    Pattern {
        preset: String,
        fore: Rgb,
        back: Rgb,
        transparency: f32,
    },
    /// A picture stretched over the page (Picture tab) or tiled at its own size (`tile`: Texture
    /// tab); `source` is `None` until one is chosen.
    Picture {
        source: Option<PictureSource>,
        tile: bool,
    },
}

/// The Gradient tab: Colors, Transparency From and To, and a shading style with its variant.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GradientDraft {
    /// Color 1.
    pub c1: Rgb,
    /// Color 2 (Two colors).
    pub c2: Rgb,
    /// One color: Color 2 is Color 1 made darker or lighter by `shade`.
    pub one_color: bool,
    /// The One color Dark (0) to Light (1) slider; 0.5 is Color 1 itself.
    pub shade: f32,
    /// Transparency From (every Color 1 stop) and To (every Color 2 stop), 0-100 %.
    pub from: f32,
    pub to: f32,
    /// The shading style, or `None` for a document's gradient that is none of them, which keeps
    /// its own `kind` and `stops` until a style is picked.
    pub style: Option<Shading>,
    /// The variant, 0-based (4 per style; From center has 2).
    pub variant: usize,
    /// The document's own gradient (used while `style` is `None`).
    pub kind: GradientKind,
    pub stops: Vec<GradStop>,
}

/// Word's gradient shading styles, in the dialog's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Shading {
    Horizontal,
    Vertical,
    DiagonalUp,
    DiagonalDown,
    FromCorner,
    FromCenter,
}

impl Shading {
    pub const ALL: [Shading; 6] =
        [Shading::Horizontal, Shading::Vertical, Shading::DiagonalUp, Shading::DiagonalDown, Shading::FromCorner, Shading::FromCenter];

    fn label(self) -> &'static str {
        match self {
            Shading::Horizontal => tl!("Horizontal"),
            Shading::Vertical => tl!("Vertical"),
            Shading::DiagonalUp => tl!("Diagonal up"),
            Shading::DiagonalDown => tl!("Diagonal down"),
            Shading::FromCorner => tl!("From corner"),
            Shading::FromCenter => tl!("From center"),
        }
    }

    /// How many variants the style has.
    pub fn variants(self) -> usize {
        if self == Shading::FromCenter { 2 } else { 4 }
    }

    /// Variant `variant`'s gradient kind and its stops as (position, is Color 2).
    fn shape(self, variant: usize) -> (GradientKind, &'static [(f32, bool)]) {
        const ONE: &[(f32, bool)] = &[(0.0, false), (100.0, true)];
        const TWO: &[(f32, bool)] = &[(0.0, true), (100.0, false)];
        const THREE: &[(f32, bool)] = &[(0.0, false), (50.0, true), (100.0, false)];
        const FOUR: &[(f32, bool)] = &[(0.0, true), (50.0, false), (100.0, true)];
        let linear = |angle: f32| {
            let stops = match variant {
                0 => ONE,
                1 => TWO,
                2 => THREE,
                _ => FOUR,
            };
            (GradientKind::Linear { angle, scaled: false }, stops)
        };
        let path = |focus: [f32; 4], stops| (GradientKind::Path { shape: PathShape::Rect, focus }, stops);
        match self {
            Shading::Horizontal => linear(90.0),
            Shading::Vertical => linear(0.0),
            Shading::DiagonalUp => linear(45.0),
            Shading::DiagonalDown => linear(135.0),
            Shading::FromCorner => {
                let focus = match variant {
                    0 => [0.0, 0.0, 100.0, 100.0],
                    1 => [100.0, 0.0, 0.0, 100.0],
                    2 => [0.0, 100.0, 100.0, 0.0],
                    _ => [100.0, 100.0, 0.0, 0.0],
                };
                path(focus, ONE)
            }
            Shading::FromCenter => path([50.0; 4], if variant == 0 { ONE } else { TWO }),
        }
    }
}

/// `c` mixed toward `target` by `k` (0-1), per channel.
fn mix(c: Rgb, target: Rgb, k: f32) -> Rgb {
    let ch = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * k).round().clamp(0.0, 255.0) as u8;
    Rgb(ch(c.0, target.0), ch(c.1, target.1), ch(c.2, target.2))
}

impl GradientDraft {
    /// A new gradient: Color 1 to white, Horizontal, the first variant.
    pub fn new(c1: Rgb) -> GradientDraft {
        let (kind, _) = Shading::Horizontal.shape(0);
        GradientDraft {
            c1,
            c2: Rgb::WHITE,
            one_color: false,
            shade: 0.5,
            from: 0.0,
            to: 0.0,
            style: Some(Shading::Horizontal),
            variant: 0,
            kind,
            stops: Vec::new(),
        }
    }

    /// Color 2 as applied: the chosen one, or (One color) Color 1 darker or lighter.
    pub fn color2(&self) -> Rgb {
        if !self.one_color {
            return self.c2;
        }
        let t = if self.shade.is_finite() { self.shade.clamp(0.0, 1.0) } else { 0.5 };
        if t < 0.5 {
            mix(self.c1, Rgb::BLACK, (0.5 - t) * 2.0)
        } else if t > 0.5 {
            mix(self.c1, Rgb::WHITE, (t - 0.5) * 2.0)
        } else {
            self.c1
        }
    }

    /// The gradient OK applies.
    pub fn gradient(&self) -> Gradient {
        let (c1, c2) = (self.c1, self.color2());
        let (from, to) = (self.from.clamp(0.0, 100.0), self.to.clamp(0.0, 100.0));
        let (kind, stops) = match self.style {
            Some(style) => {
                let (kind, shape) = style.shape(self.variant);
                let stops = shape
                    .iter()
                    .map(|&(pos, second)| GradStop { pos, color: if second { c2 } else { c1 }, transparency: if second { to } else { from } })
                    .collect();
                (kind, stops)
            }
            None => (self.kind, self.kept_stops(c1, c2, from, to)),
        };
        Gradient { stops, kind, tile: None, rot_with_shape: false, flip: GradientFlip::None }
    }

    /// A document's own stops (2 or more) with Color 1 first and Color 2 last; From and To move
    /// the first and last stop's transparency only once they are changed, so an untouched gradient
    /// keeps its stops' own values.
    fn kept_stops(&self, c1: Rgb, c2: Rgb, from: f32, to: f32) -> Vec<GradStop> {
        if !(2..=MAX_STOPS).contains(&self.stops.len()) {
            return vec![GradStop { pos: 0.0, color: c1, transparency: from }, GradStop { pos: 100.0, color: c2, transparency: to }];
        }
        let mut kept = self.stops.clone();
        if let Some(first) = kept.first_mut() {
            first.color = c1;
            if (first.transparency - from).abs() > 0.01 {
                first.transparency = from;
            }
        }
        if let Some(last) = kept.last_mut() {
            last.color = c2;
            if (last.transparency - to).abs() > 0.01 {
                last.transparency = to;
            }
        }
        kept
    }

    /// The dialog's state for a document's gradient: the shading style and variant it is, with
    /// Two colors and From/To from its stops, else (`style: None`) the gradient as it is.
    fn from_gradient(g: &Gradient) -> Option<GradientDraft> {
        let stops: Vec<GradStop> = g.stops.iter().take(MAX_STOPS).copied().collect();
        let (first, last) = (stops.first()?, stops.last()?);
        let kind = match g.kind {
            GradientKind::Linear { angle, scaled } => {
                GradientKind::Linear { angle: if angle.is_finite() { angle.rem_euclid(360.0) } else { 90.0 }, scaled }
            }
            k => k,
        };
        let mut draft = GradientDraft {
            c1: first.color,
            c2: last.color,
            one_color: false,
            shade: 0.5,
            from: first.transparency.clamp(0.0, 100.0),
            to: last.transparency.clamp(0.0, 100.0),
            style: None,
            variant: 0,
            kind,
            stops: stops.clone(),
        };
        for style in Shading::ALL {
            for variant in 0..style.variants() {
                if let Some((c1, c2, from, to)) = matches_style(&kind, &stops, style, variant) {
                    draft = GradientDraft { c1, c2, from, to, style: Some(style), variant, ..draft };
                    return Some(draft);
                }
            }
        }
        Some(draft)
    }
}

/// Whether a gradient is `style`'s `variant`: its (Color 1, Color 2, From, To) when it is.
fn matches_style(kind: &GradientKind, stops: &[GradStop], style: Shading, variant: usize) -> Option<(Rgb, Rgb, f32, f32)> {
    let close = |a: f32, b: f32| (a - b).abs() < 0.5;
    let (want, shape) = style.shape(variant);
    let same_kind = match (kind, want) {
        (GradientKind::Linear { angle, .. }, GradientKind::Linear { angle: w, .. }) => {
            let d = (angle - w).rem_euclid(360.0);
            d < 0.5 || d > 359.5
        }
        (GradientKind::Path { shape: PathShape::Rect, focus }, GradientKind::Path { focus: w, .. }) => focus.iter().zip(w).all(|(a, b)| close(*a, b)),
        _ => false,
    };
    if !same_kind || stops.len() != shape.len() {
        return None;
    }
    let mut one: Option<(Rgb, f32)> = None;
    let mut two: Option<(Rgb, f32)> = None;
    for (stop, &(pos, second)) in stops.iter().zip(shape) {
        if !close(stop.pos, pos) {
            return None;
        }
        let slot = if second { &mut two } else { &mut one };
        match slot {
            Some((c, t)) if *c != stop.color || !close(*t, stop.transparency) => return None,
            Some(_) => {}
            None => *slot = Some((stop.color, stop.transparency)),
        }
    }
    let ((c1, from), (c2, to)) = (one?, two?);
    Some((c1, c2, from.clamp(0.0, 100.0), to.clamp(0.0, 100.0)))
}

/// Where a picture fill's picture comes from.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PictureSource {
    /// The document's own picture (its media key), written back as it is.
    Media(String),
    /// A file picked in the dialog: its bytes, added to the document only on OK.
    Picked(#[serde(serialize_with = "byte_count")] Arc<[u8]>),
}

/// A picked picture's size rather than its bytes, in the dialog's state.
fn byte_count<S: serde::Serializer>(b: &Arc<[u8]>, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_u64(b.len() as u64)
}

/// Whether the engine takes `bytes` as a picture (as `design.pageFill` checks them).
fn is_picture(bytes: &[u8]) -> bool {
    wordcraft_geom::picture::probe(bytes).is_ok() || wordcraft_render::metafile_size(bytes).is_some()
}

impl DraftFill {
    /// The document's current fill.
    pub fn from_doc(doc: &Document) -> DraftFill {
        let s = &doc.settings;
        if let Some(p) = &s.page_picture {
            return DraftFill::Picture { source: Some(PictureSource::Media(p.media.clone())), tile: p.fill_type.eq_ignore_ascii_case("tile") };
        }
        if let Some(g) = s.page_gradient.as_ref().and_then(GradientDraft::from_gradient) {
            return DraftFill::Gradient(g);
        }
        if let Some(p) = &s.page_pattern {
            let p = p.sanitized();
            return DraftFill::Pattern { preset: p.preset, fore: p.fore, back: p.back, transparency: p.transparency };
        }
        match s.page_color {
            Some(color) => DraftFill::Solid { color },
            None => DraftFill::None,
        }
    }

    /// The `design.pageFill` parameters that make this fill.
    pub fn params(&self) -> Value {
        match self {
            DraftFill::None => json!({"fill": "none"}),
            DraftFill::Solid { color } => json!({"fill": "solid", "color": color.hex()}),
            DraftFill::Gradient(d) => {
                let g = d.gradient();
                let list: Vec<Value> =
                    g.stops.iter().map(|s| json!({"pos": s.pos, "color": s.color.hex(), "transparency": s.transparency})).collect();
                match g.kind {
                    GradientKind::Linear { angle, .. } => json!({"fill": "gradient", "angle": angle, "stops": list}),
                    GradientKind::Path { shape, focus: [l, t, r, b] } => {
                        let shape = if shape == PathShape::Rect { "rect" } else { "circle" };
                        json!({"fill": "gradient", "shape": shape, "focus": {"l": l, "t": t, "r": r, "b": b}, "stops": list})
                    }
                }
            }
            DraftFill::Pattern { preset, fore, back, transparency } => {
                json!({"fill": "pattern", "preset": preset, "fore": fore.hex(), "back": back.hex(), "transparency": transparency})
            }
            DraftFill::Picture { source: Some(PictureSource::Media(media)), tile } => json!({"fill": "picture", "media": media, "tile": tile}),
            DraftFill::Picture { source: Some(PictureSource::Picked(bytes)), tile } => {
                json!({"fill": "picture", "data": wordcraft_engine::cmd::insert::base64_encode(bytes), "tile": tile})
            }
            // Nothing chosen yet: OK is off, and the engine refuses a picture fill without one.
            DraftFill::Picture { source: None, tile } => json!({"fill": "picture", "tile": tile}),
        }
    }

    /// A picture or texture picked from a file (Picture tab's Select Picture…, Texture tab's
    /// Other Texture…); `None` when the bytes are not a picture.
    pub fn from_picked(bytes: &[u8], texture: bool) -> Option<DraftFill> {
        is_picture(bytes).then(|| DraftFill::Picture { source: Some(PictureSource::Picked(Arc::from(bytes))), tile: texture })
    }

    /// True for a tiled picture fill (the Texture tab).
    pub fn is_texture(&self) -> bool {
        matches!(self, DraftFill::Picture { tile: true, .. })
    }

    /// Whether OK has something to apply (a picture tab needs a picture).
    fn complete(&self) -> bool {
        !matches!(self, DraftFill::Picture { source: None, .. })
    }

    /// The tab, in Word's order: No fill, Solid, Gradient, Texture, Pattern, Picture.
    fn kind(&self) -> usize {
        match self {
            DraftFill::None => 0,
            DraftFill::Solid { .. } => 1,
            DraftFill::Gradient { .. } => 2,
            DraftFill::Picture { tile: true, .. } => 3,
            DraftFill::Pattern { .. } => 4,
            DraftFill::Picture { tile: false, .. } => 5,
        }
    }
}

/// The Fill Effects dialog's body; true when it closes.
pub(crate) fn dialog(app: &mut WordApp, ui: &mut Ui, fill: &mut DraftFill) -> bool {
    let theme = app.session.doc.settings.theme_colors.clone();
    let accent = theme.get(4).copied().unwrap_or(Rgb(0x15, 0x60, 0x82));
    let kind = fill.kind();
    let mut pick = kind;
    ui.horizontal(|ui| {
        ui.radio_value(&mut pick, 0, tl!("No fill"));
        ui.radio_value(&mut pick, 1, tl!("Solid"));
        ui.radio_value(&mut pick, 2, tl!("Gradient"));
        ui.radio_value(&mut pick, 3, tl!("Texture"));
        ui.radio_value(&mut pick, 4, tl!("Pattern"));
        ui.radio_value(&mut pick, 5, tl!("Picture"));
    });
    if pick != kind {
        // Between Texture and Picture the chosen picture stays; only how it covers the page changes.
        let picture = if let DraftFill::Picture { source, .. } = fill { source.take() } else { None };
        *fill = match pick {
            1 => DraftFill::Solid { color: accent },
            2 => DraftFill::Gradient(GradientDraft::new(accent)),
            3 => DraftFill::Picture { source: picture, tile: true },
            4 => DraftFill::Pattern { preset: "ltDnDiag".into(), fore: Rgb::BLACK, back: Rgb::WHITE, transparency: 0.0 },
            5 => DraftFill::Picture { source: picture, tile: false },
            _ => DraftFill::None,
        };
    }
    ui.add_space(6.0);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(250.0);
            if let Some(texture) = controls(ui, &theme, fill) {
                ask_picture(app, fill, texture);
            }
        });
        ui.add_space(8.0);
        preview(app, ui, fill);
    });
    let (ok, cancel) = crate::dialogs_insert::buttons(ui, tl!("OK"), tl!("Cancel"), fill.complete());
    if ok {
        let _ = app.run("design.pageFill", fill.params());
    }
    ok || cancel
}

/// Ask for a picture file for the draft (`texture`: Other Texture…, else Select Picture…). A
/// blocking host answers here; a non-blocking one later, through [`take_picked`].
fn ask_picture(app: &mut WordApp, fill: &mut DraftFill, texture: bool) {
    use crate::file_dialogs::{AfterPick, Asked, FileDialogRequest};
    let asked = app.ask_file(FileDialogRequest::Open { purpose: "picture".into() }, AfterPick::PageFill { texture });
    // The dialog is not in `app.dialog` while its body runs, so an answer given straight away
    // comes back here as the picked path.
    if let Asked::Done(Ok(v)) = asked
        && let Some(path) = v.get("picked").and_then(Value::as_str)
    {
        load_picked(app, fill, path, texture);
    }
}

/// Put the picture file at `path` into the open Fill Effects dialog's draft (a non-blocking file
/// dialog's answer). `false` when no Fill Effects dialog is open: the pick is dropped.
pub(crate) fn take_picked(app: &mut WordApp, path: &str, texture: bool) -> bool {
    let Some(crate::dialogs::Dialog::FillEffects { fill }) = app.dialog.as_mut() else { return false };
    let mut draft = fill.clone();
    load_picked(app, &mut draft, path, texture);
    if let Some(crate::dialogs::Dialog::FillEffects { fill }) = app.dialog.as_mut() {
        *fill = draft;
    }
    true
}

/// Read the picture file at `path` into `fill`, up to the size `design.pageFill` takes; a file
/// that can't be read or is not a picture leaves `fill` as it was and says why in the status bar.
fn load_picked(app: &mut WordApp, fill: &mut DraftFill, path: &str, texture: bool) {
    let max = wordcraft_engine::cmd::design::MAX_PAGE_PICTURE_BYTES;
    match wordcraft_engine::io::read_file_capped(path, max, "image") {
        Ok(bytes) => match DraftFill::from_picked(&bytes, texture) {
            Some(d) => *fill = d,
            None => {
                let name = crate::i18n::isolate_path(path);
                app.status(crate::i18n::fmt(tl!("{path} is not a picture (PNG, JPEG, GIF, WebP, BMP, WMF, EMF)."), &[("path", &name)]));
            }
        },
        Err(e) => app.status(e),
    }
}

/// The controls for the chosen kind of fill; `Some(texture)` when Other Texture… (`true`) or
/// Select Picture… (`false`) was clicked.
fn controls(ui: &mut Ui, theme: &[Rgb], fill: &mut DraftFill) -> Option<bool> {
    match fill {
        DraftFill::None => {
            ui.label(egui::RichText::new(tl!("No page background.")).weak());
        }
        DraftFill::Solid { color } => color_button(ui, theme, "solid", tl!("Color"), color),
        DraftFill::Gradient(d) => gradient_controls(ui, theme, d),
        DraftFill::Pattern { preset, fore, back, transparency } => {
            ui.label(tl!("Pattern"));
            egui::ScrollArea::vertical().max_height(120.0).show(ui, |ui| {
                crate::rtl::grid(ui, egui::Grid::new("fillEffects.patterns").num_columns(5).spacing(vec2(4.0, 4.0)), |ui| {
                    for (i, p) in wordcraft_doc::PATTERN_PRESETS.iter().enumerate() {
                        if pattern_swatch(ui, p.name, p.label, *fore, *back, *preset == p.name).clicked() {
                            *preset = p.name.to_string();
                        }
                        if i % 5 == 4 {
                            ui.end_row();
                        }
                    }
                });
            });
            color_button(ui, theme, "fore", tl!("Foreground"), fore);
            color_button(ui, theme, "back", tl!("Background"), back);
            percent(ui, tl!("Transparency"), transparency);
        }
        DraftFill::Picture { source, tile: true } => {
            let note = if source.is_some() { tl!("The texture is repeated over the page.") } else { tl!("No texture chosen.") };
            ui.label(egui::RichText::new(note).weak());
            if ui.button(tl!("Other Texture…")).clicked() {
                return Some(true);
            }
        }
        DraftFill::Picture { source, tile: false } => {
            let note = if source.is_some() { tl!("The picture is stretched over the page.") } else { tl!("No picture chosen.") };
            ui.label(egui::RichText::new(note).weak());
            if ui.button(tl!("Select Picture…")).clicked() {
                return Some(false);
            }
        }
    }
    None
}

/// The Gradient tab: Colors, Transparency, Shading styles and Variants.
fn gradient_controls(ui: &mut Ui, theme: &[Rgb], d: &mut GradientDraft) {
    ui.label(egui::RichText::new(tl!("Colors")).strong());
    ui.horizontal(|ui| {
        ui.radio_value(&mut d.one_color, true, tl!("One color"));
        ui.radio_value(&mut d.one_color, false, tl!("Two colors"));
    });
    color_button(ui, theme, "start", tl!("Color 1"), &mut d.c1);
    if d.one_color {
        ui.horizontal(|ui| {
            let dark = ui.label(tl!("Dark"));
            ui.add(egui::Slider::new(&mut d.shade, 0.0..=1.0).show_value(false)).labelled_by(dark.id);
            ui.label(tl!("Light"));
        });
    } else {
        color_button(ui, theme, "end", tl!("Color 2"), &mut d.c2);
    }
    ui.add_space(4.0);
    ui.label(egui::RichText::new(tl!("Transparency")).strong());
    percent(ui, tl!("From"), &mut d.from);
    percent(ui, tl!("To"), &mut d.to);
    ui.add_space(4.0);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.label(egui::RichText::new(tl!("Shading styles")).strong());
            for style in Shading::ALL {
                if ui.radio(d.style == Some(style), style.label()).clicked() && d.style != Some(style) {
                    d.style = Some(style);
                    d.variant = 0;
                }
            }
        });
        ui.add_space(8.0);
        ui.vertical(|ui| {
            ui.label(egui::RichText::new(tl!("Variants")).strong());
            let Some(style) = d.style else {
                ui.label(egui::RichText::new(tl!("Pick a shading style.")).weak());
                return;
            };
            crate::rtl::grid(ui, egui::Grid::new("fillEffects.variants").num_columns(2).spacing(vec2(4.0, 4.0)), |ui| {
                for v in 0..style.variants() {
                    let mut tile = d.clone();
                    tile.variant = v;
                    if variant_tile(ui, &tile.gradient(), v, d.variant == v).clicked() {
                        d.variant = v;
                    }
                    if v % 2 == 1 {
                        ui.end_row();
                    }
                }
            });
        });
    });
}

/// A variant's tile, painted with its gradient; a click (or Space/Enter with focus) picks it.
fn variant_tile(ui: &mut Ui, g: &Gradient, variant: usize, on: bool) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let (r, resp) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::click());
    let inner = r.shrink(2.0);
    let painter = ui.painter().with_clip_rect(inner.intersect(ui.painter().clip_rect()));
    crate::format_shape::paint_fill(&painter, inner, &Fill::Gradient(Arc::new(g.clone())));
    let ring = if on || resp.has_focus() { Stroke::new(2.0, t.accent) } else { Stroke::new(1.0, t.border_strong) };
    ui.painter().rect_stroke(inner, 2.0, ring, egui::StrokeKind::Inside);
    let name = crate::i18n::fmt(tl!("Variant {n}"), &[("n", &(variant + 1).to_string())]);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, name.clone()));
    resp.on_hover_text(name)
}

/// A labelled 0–100% slider.
fn percent(ui: &mut Ui, label: &str, v: &mut f32) {
    ui.horizontal(|ui| {
        let l = ui.label(label);
        ui.add(egui::Slider::new(v, 0.0..=100.0).suffix("%").fixed_decimals(0)).labelled_by(l.id);
    });
}

/// A labelled colour swatch with the theme colours' drop-down.
fn color_button(ui: &mut Ui, theme: &[Rgb], key: &str, label: &str, c: &mut Rgb) {
    ui.horizontal(|ui| {
        let id = Id::unique(("fillEffects.color", key));
        let mut hex = c.hex();
        crate::colors::take_field(ui.ctx(), id, &mut hex);
        let name = ui.label(label);
        let t = Tokens::get(ui.ctx());
        let (r, _) = ui.allocate_exact_size(vec2(18.0, 14.0), Sense::hover());
        ui.painter().rect_filled(r, 2.0, crate::theme::c32(*c));
        ui.painter().rect_stroke(r, 2.0, Stroke::new(1.0, t.border_strong), egui::StrokeKind::Inside);
        ui.menu_button(format!("{} ▾", c.hex()), |ui| crate::colors::field_menu(ui, theme, id, &mut hex)).response.labelled_by(name.id);
        if let Some(n) = Rgb::parse(&hex) {
            *c = n;
        }
    });
}

/// A pattern's marks repeated over `rect` at `size` points, clipped to it (some marks run past
/// their tile).
fn paint_pattern_marks(p: &egui::Painter, rect: Rect, tile: &wordcraft_doc::PatternTile, size: f32, ink: Color32) {
    let p = &p.with_clip_rect(rect.intersect(p.clip_rect()));
    let mut x = rect.min.x;
    while x < rect.max.x {
        let mut y = rect.min.y;
        while y < rect.max.y {
            for [rx, ry, rw, rh] in &tile.rects {
                p.rect_filled(Rect::from_min_size(pos2(x + rx * size, y + ry * size), vec2(rw * size, rh * size)), 0.0, ink);
            }
            for [cx, cy, rad] in &tile.dots {
                p.circle_filled(pos2(x + cx * size, y + cy * size), (rad * size).max(0.6), ink);
            }
            for [x0, y0, x1, y1, w] in &tile.strokes {
                p.line_segment([pos2(x + x0 * size, y + y0 * size), pos2(x + x1 * size, y + y1 * size)], Stroke::new((w * size).max(0.5), ink));
            }
            y += size;
        }
        x += size;
    }
}

/// A preset's swatch; a click (or Space/Enter with focus) picks it.
fn pattern_swatch(ui: &mut Ui, preset: &str, label: &str, fore: Rgb, back: Rgb, on: bool) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let (r, resp) = ui.allocate_exact_size(vec2(34.0, 28.0), Sense::click());
    let inner = r.shrink(2.0);
    ui.painter().rect_filled(inner, 2.0, crate::theme::c32(back));
    let tile = PagePattern { preset: preset.into(), fore, back, transparency: 0.0 }.tile();
    paint_pattern_marks(ui.painter(), inner.shrink(1.0), &tile, 10.0, crate::theme::c32(fore));
    let ring = if on || resp.has_focus() { Stroke::new(2.0, t.accent) } else { Stroke::new(1.0, t.border_strong) };
    ui.painter().rect_stroke(inner, 2.0, ring, egui::StrokeKind::Inside);
    let name = tl!(label);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, name));
    resp.on_hover_text(name)
}

/// A small page showing the draft fill behind a few lines of text.
fn preview(app: &WordApp, ui: &mut Ui, fill: &DraftFill) {
    let t = Tokens::get(ui.ctx());
    let (pw, ph) = app.session.doc.sections().first().map(|(_, s)| (s.page_w, s.page_h)).unwrap_or((612.0, 792.0));
    let w = 130.0;
    let h = (w * ph.max(1.0) / pw.max(1.0)).clamp(80.0, 200.0);
    let (page, resp) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(page.translate(vec2(0.0, 2.0)).expand(1.5), 1.0, t.page_shadow);
    painter.rect_filled(page, 0.0, Color32::WHITE);
    let clipped = painter.with_clip_rect(page.intersect(painter.clip_rect()));
    let dark = match fill {
        DraftFill::None | DraftFill::Picture { .. } => false,
        DraftFill::Solid { color } => luminance(*color) < 128.0,
        DraftFill::Gradient(d) => (luminance(d.c1) + luminance(d.color2())) / 2.0 < 128.0,
        DraftFill::Pattern { back, .. } => luminance(*back) < 128.0,
    };
    match fill {
        DraftFill::None => {}
        DraftFill::Picture { source, tile } => {
            if let Some(tex) = source.as_ref().and_then(|s| picture_texture(ui.ctx(), &app.session.doc, s)) {
                paint_picture(&clipped, page, &tex, *tile, w / pw.max(1.0));
            }
        }
        DraftFill::Solid { color } => {
            clipped.rect_filled(page, 0.0, crate::theme::c32(*color));
        }
        DraftFill::Gradient(d) => {
            crate::format_shape::paint_fill(&clipped, page, &Fill::Gradient(Arc::new(d.gradient())));
        }
        DraftFill::Pattern { preset, fore, back, transparency } => {
            let alpha = 1.0 - transparency.clamp(0.0, 100.0) / 100.0;
            clipped.rect_filled(page, 0.0, crate::theme::c32(*back).gamma_multiply(alpha));
            let tile = PagePattern { preset: preset.clone(), fore: *fore, back: *back, transparency: 0.0 }.tile();
            paint_pattern_marks(&clipped, page, &tile, 8.0 * w / pw.max(1.0) * 2.0, crate::theme::c32(*fore).gamma_multiply(alpha));
        }
    }
    // A few lines of text, so the fill is seen behind writing.
    let ink = if dark { Color32::from_gray(230) } else { Color32::from_gray(90) };
    let body = page.shrink2(vec2(page.width() * 0.12, page.height() * 0.1));
    let mut y = body.min.y + 4.0;
    let mut i = 0;
    while y < body.max.y - 2.0 {
        let len = [0.78, 0.92, 0.78, 0.85, 0.55][i % 5];
        painter.rect_filled(Rect::from_min_size(pos2(body.min.x, y), vec2(body.width() * len, 2.0)), 0.5, ink.gamma_multiply(0.6));
        y += 7.0;
        i += 1;
    }
    painter.rect_stroke(page, 0.0, Stroke::new(1.0, t.border_strong), egui::StrokeKind::Inside);
    resp.on_hover_text(tl!("Preview"));
}

/// Largest side, in pixels, of the picture the preview shows.
const PREVIEW_MAX_PX: u32 = 256;

/// The draft's picture as a small texture (its size in pixels before shrinking, and the texture),
/// kept in egui's memory per picture; `None` when it can't be decoded (a metafile).
fn picture_texture(ctx: &egui::Context, doc: &Document, source: &PictureSource) -> Option<([f32; 2], egui::TextureHandle)> {
    let (id, bytes): (Id, &[u8]) = match source {
        PictureSource::Media(key) => (Id::unique(("fillEffects.picture", key)), doc.media.get(key)?),
        // The bytes stay put while the draft holds them: their address names them.
        PictureSource::Picked(b) => (Id::unique(("fillEffects.picked", b.as_ptr() as usize, b.len())), &b[..]),
    };
    type Cached = Option<([f32; 2], egui::TextureHandle)>;
    if let Some(t) = ctx.data(|d| d.get_temp::<Cached>(id)) {
        return t;
    }
    let tex = wordcraft_geom::picture::decode(bytes, wordcraft_geom::MAX_DECODED_BYTES).ok().map(|img| {
        let size = [img.width() as f32, img.height() as f32];
        let img = if img.width().max(img.height()) > PREVIEW_MAX_PX { img.thumbnail(PREVIEW_MAX_PX, PREVIEW_MAX_PX) } else { img };
        let rgba = img.to_rgba8();
        let ci = egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw());
        (size, ctx.load_texture("fillEffects.picture", ci, egui::TextureOptions::LINEAR))
    });
    ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
    tex
}

/// Most copies of a texture the preview draws; a tiny picture is drawn larger instead.
const MAX_PREVIEW_TILES: f32 = 400.0;

/// The picture over `page`: stretched, or tiled at its own size (`px_size` pixels at 96 dpi,
/// `scale` preview points per page point).
fn paint_picture(p: &egui::Painter, page: Rect, (px_size, tex): &([f32; 2], egui::TextureHandle), tile: bool, scale: f32) {
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    if !tile {
        p.image(tex.id(), page, uv, Color32::WHITE);
        return;
    }
    let mut size = vec2(px_size[0] * 0.75 * scale, px_size[1] * 0.75 * scale).max(vec2(0.5, 0.5));
    let tiles = (page.width() / size.x) * (page.height() / size.y);
    if tiles > MAX_PREVIEW_TILES {
        size *= (tiles / MAX_PREVIEW_TILES).sqrt();
    }
    let mut y = page.min.y;
    while y < page.max.y {
        let mut x = page.min.x;
        while x < page.max.x {
            p.image(tex.id(), Rect::from_min_size(pos2(x, y), size), uv, Color32::WHITE);
            x += size.x;
        }
        y += size.y;
    }
}

fn luminance(c: Rgb) -> f32 {
    0.2126 * f32::from(c.0) + 0.7152 * f32::from(c.1) + 0.0722 * f32::from(c.2)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> WordApp {
        WordApp::new(wordcraft_engine::Session::new(Document::from_text("x")), Default::default())
    }

    /// The dialog reads the document's fill and OK writes it back unchanged: a file's gradient
    /// with interior stops keeps them, and a pattern keeps its preset and colours.
    #[test]
    fn a_fill_read_from_the_document_applies_back_unchanged() {
        let mut a = app();
        a.run(
            "design.pageFill",
            json!({"fill": "gradient", "angle": 30, "stops": [
                {"pos": 0, "color": "FF0000", "transparency": 10},
                {"pos": 40, "color": "00FF00"},
                {"pos": 100, "color": "0000FF"},
            ]}),
        )
        .unwrap();
        let before = a.session.doc.settings.page_gradient.clone();
        let draft = DraftFill::from_doc(&a.session.doc);
        a.run("design.pageFill", draft.params()).unwrap();
        assert_eq!(a.session.doc.settings.page_gradient, before, "interior stops and transparencies kept");

        a.run("design.pageFill", json!({"fill": "pattern", "preset": "smCheck", "fore": "102030", "back": "F0E0D0", "transparency": 20})).unwrap();
        let before = a.session.doc.settings.page_pattern.clone();
        a.run("design.pageFill", DraftFill::from_doc(&a.session.doc).params()).unwrap();
        assert_eq!(a.session.doc.settings.page_pattern, before);
    }

    /// On a document's gradient that is no shading style, From and To move the first and last
    /// stop only once they are changed; leaving them keeps each stop's own transparency.
    #[test]
    fn from_and_to_move_a_kept_gradients_ends_only_when_changed() {
        let mut a = app();
        let stops = json!([
            {"pos": 0, "color": "000000", "transparency": 0},
            {"pos": 30, "color": "808080", "transparency": 20},
            {"pos": 100, "color": "FFFFFF", "transparency": 50},
        ]);
        a.run("design.pageFill", json!({"fill": "gradient", "angle": 30, "stops": stops})).unwrap();
        let Some(DraftFill::Gradient(mut d)) = Some(DraftFill::from_doc(&a.session.doc)) else { panic!("not a gradient") };
        assert_eq!(d.style, None, "an angle of 30° is no shading style");
        let kept = d.gradient().stops;
        assert_eq!(kept.iter().map(|s| s.transparency).collect::<Vec<_>>(), [0.0, 20.0, 50.0]);
        d.from = 10.0;
        let moved = d.gradient().stops;
        assert_eq!(moved.iter().map(|s| s.transparency).collect::<Vec<_>>(), [10.0, 20.0, 50.0]);
    }

    fn two(c1: Rgb, c2: Rgb, style: Shading, variant: usize) -> GradientDraft {
        GradientDraft { c2, style: Some(style), variant, ..GradientDraft::new(c1) }
    }

    /// Each shading style and variant makes the gradient in its table: kind, angle or focus, and
    /// which colour each stop has.
    #[test]
    fn every_shading_style_and_variant_makes_its_gradient() {
        let (c1, c2) = (Rgb(0x10, 0x20, 0x30), Rgb(0xE0, 0xD0, 0xC0));
        let (a, b) = (c1.hex(), c2.hex());
        let linear = [(Shading::Horizontal, 90.0), (Shading::Vertical, 0.0), (Shading::DiagonalUp, 45.0), (Shading::DiagonalDown, 135.0)];
        let order = [vec![(0, &a), (100, &b)], vec![(0, &b), (100, &a)], vec![(0, &a), (50, &b), (100, &a)], vec![(0, &b), (50, &a), (100, &b)]];
        let stops_of = |v: &Value| -> Vec<(i64, String)> {
            v["stops"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| (s["pos"].as_f64().unwrap().round() as i64, s["color"].as_str().unwrap().to_string()))
                .collect()
        };
        let want = |o: &Vec<(i32, &String)>| o.iter().map(|(p, c)| (i64::from(*p), (*c).clone())).collect::<Vec<_>>();
        for (style, angle) in linear {
            assert_eq!(style.variants(), 4);
            for (v, o) in order.iter().enumerate() {
                let p = DraftFill::Gradient(two(c1, c2, style, v)).params();
                assert_eq!(p["angle"].as_f64(), Some(angle), "{style:?} {v}");
                assert!(p.get("shape").is_none());
                assert_eq!(stops_of(&p), want(o), "{style:?} {v}");
            }
        }
        let corners = [[0, 0, 100, 100], [100, 0, 0, 100], [0, 100, 100, 0], [100, 100, 0, 0]];
        for (v, f) in corners.iter().enumerate() {
            let p = DraftFill::Gradient(two(c1, c2, Shading::FromCorner, v)).params();
            assert_eq!(p["shape"], "rect");
            assert_eq!(p["focus"], json!({"l": f[0] as f32, "t": f[1] as f32, "r": f[2] as f32, "b": f[3] as f32}), "corner {v}");
            assert_eq!(stops_of(&p), want(&order[0]));
        }
        assert_eq!(Shading::FromCenter.variants(), 2);
        for (v, o) in order.iter().take(2).enumerate() {
            let p = DraftFill::Gradient(two(c1, c2, Shading::FromCenter, v)).params();
            assert_eq!(p["shape"], "rect");
            assert_eq!(p["focus"], json!({"l": 50.0, "t": 50.0, "r": 50.0, "b": 50.0}));
            assert_eq!(stops_of(&p), want(o), "centre {v}");
        }
    }

    /// One color: the Dark-Light slider makes Color 2 black at Dark, Color 1 in the middle and
    /// white at Light, and shades between.
    #[test]
    fn one_color_derives_color_2_from_the_slider() {
        let c1 = Rgb(0x40, 0x80, 0xC0);
        let mut d = GradientDraft { one_color: true, c2: Rgb(1, 2, 3), ..GradientDraft::new(c1) };
        let at = |d: &mut GradientDraft, t: f32| {
            d.shade = t;
            d.gradient().stops.last().map(|s| s.color)
        };
        assert_eq!(at(&mut d, 0.0), Some(Rgb::BLACK));
        assert_eq!(at(&mut d, 0.5), Some(c1));
        assert_eq!(at(&mut d, 1.0), Some(Rgb::WHITE));
        let darker = at(&mut d, 0.25).unwrap();
        assert!(darker.0 < c1.0 && darker.2 < c1.2 && darker != Rgb::BLACK);
    }

    /// From applies to every Color 1 stop and To to every Color 2 stop.
    #[test]
    fn from_and_to_apply_to_each_colours_stops() {
        let mut d = two(Rgb::BLACK, Rgb::WHITE, Shading::Vertical, 2);
        d.from = 10.0;
        d.to = 60.0;
        let g = d.gradient();
        let got: Vec<(Rgb, f32)> = g.stops.iter().map(|s| (s.color, s.transparency)).collect();
        assert_eq!(got, [(Rgb::BLACK, 10.0), (Rgb::WHITE, 60.0), (Rgb::BLACK, 10.0)]);
    }

    /// A gradient applied from a shading style opens as that style and variant, with its colours
    /// and transparencies, and applies back unchanged.
    #[test]
    fn a_shading_style_round_trips_through_the_document() {
        let mut a = app();
        for style in Shading::ALL {
            for variant in 0..style.variants() {
                let d = GradientDraft { from: 15.0, to: 40.0, ..two(Rgb(0x11, 0x22, 0x33), Rgb(0xAA, 0xBB, 0xCC), style, variant) };
                a.run("design.pageFill", DraftFill::Gradient(d.clone()).params()).unwrap();
                let before = a.session.doc.settings.page_gradient.clone();
                let DraftFill::Gradient(back) = DraftFill::from_doc(&a.session.doc) else { panic!("not a gradient") };
                assert_eq!(back.style, Some(style), "{style:?} {variant}");
                // Two-stop variants that are each other's mirror read back as the first of them.
                assert_eq!(back.gradient(), d.gradient(), "{style:?} {variant}");
                if variant % 2 == 0 {
                    assert_eq!((back.variant, back.from, back.to, back.c1, back.c2), (variant, 15.0, 40.0, d.c1, d.c2), "{style:?} {variant}");
                }
                a.run("design.pageFill", DraftFill::Gradient(back).params()).unwrap();
                assert_eq!(a.session.doc.settings.page_gradient, before);
            }
        }
    }

    /// A non-blocking file dialog's answer goes into the open Fill Effects dialog's draft; a file
    /// that is not a picture leaves the draft as it was; with the dialog closed the pick is dropped.
    #[test]
    fn a_picked_file_reaches_only_an_open_fill_effects_dialog() {
        let dir = std::env::temp_dir().join(format!("wordcraft-fill-pick-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (pic, text) = (dir.join("p.png"), dir.join("t.txt"));
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(2, 2, image::Rgba([1, 2, 3, 255]))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        std::fs::write(&pic, &png).unwrap();
        std::fs::write(&text, "not a picture").unwrap();
        let mut a = app();
        let pick = |a: &mut WordApp, path: &std::path::Path| {
            a.finish_pick(crate::file_dialogs::AfterPick::PageFill { texture: true }, Some(path.to_string_lossy().into_owned())).unwrap()
        };
        assert!(pick(&mut a, &pic).get("picked").is_some(), "no dialog open: handed back, not applied");
        a.dialog = Some(crate::dialogs::Dialog::FillEffects { fill: DraftFill::None });
        pick(&mut a, &text);
        assert!(matches!(&a.dialog, Some(crate::dialogs::Dialog::FillEffects { fill: DraftFill::None })), "not a picture: draft unchanged");
        pick(&mut a, &pic);
        let Some(crate::dialogs::Dialog::FillEffects { fill }) = &a.dialog else { panic!("dialog closed") };
        assert!(fill.is_texture() && fill.complete());
        assert!(a.session.doc.settings.page_picture.is_none(), "nothing applied before OK");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Pattern marks stop at the rectangle they are painted in, though some presets' strokes run
    /// past their tile.
    #[test]
    fn pattern_marks_are_clipped_to_their_rectangle() {
        let rect = Rect::from_min_size(pos2(100.0, 100.0), vec2(34.0, 30.0));
        let ctx = egui::Context::default();
        let mut out = ctx.run_pass(egui::RawInput::default(), |ctx| {
            let p = ctx.layer_painter(egui::LayerId::background());
            for preset in ["dkDnDiag", "dkUpDiag", "smCheck", "pct90"] {
                let tile = PagePattern { preset: preset.into(), ..Default::default() }.tile();
                paint_pattern_marks(&p, rect, &tile, 10.0, Color32::BLACK);
            }
        });
        let shapes = std::mem::take(&mut out.shapes);
        out.drop_without_applying_deltas();
        assert!(shapes.iter().any(|s| !rect.contains_rect(s.shape.visual_bounding_rect())), "some marks leave the rectangle");
        for s in &shapes {
            assert!(rect.expand(0.1).contains_rect(s.clip_rect), "a mark was not clipped to {rect:?}: {:?}", s.clip_rect);
        }
    }
}

#[cfg(test)]
mod tests_picture;
