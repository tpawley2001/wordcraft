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
    Gradient {
        start: Rgb,
        end: Rgb,
        /// Degrees, 0 = left to right, 90 = top to bottom (ignored when `radial`).
        angle: f32,
        radial: bool,
        transparency: f32,
        /// The document's own stops, so OK keeps a file's interior colours.
        stops: Vec<GradStop>,
    },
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
        if let Some(g) = &s.page_gradient
            && let (Some(first), Some(last)) = (g.stops.first(), g.stops.last())
        {
            let stops: Vec<GradStop> = g.stops.iter().take(MAX_STOPS).copied().collect();
            let (angle, radial) = match g.kind {
                GradientKind::Linear { angle, .. } if angle.is_finite() => (angle.rem_euclid(360.0), false),
                GradientKind::Linear { .. } => (90.0, false),
                GradientKind::Path { .. } => (90.0, true),
            };
            let transparency = (stops.iter().map(|s| s.transparency).sum::<f32>() / stops.len().max(1) as f32).clamp(0.0, 100.0);
            return DraftFill::Gradient { start: first.color, end: last.color, angle, radial, transparency, stops };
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

    /// The gradient's stops: the document's own (2 or more) with the start and end colours from
    /// the dialog, else just the two. The transparency slider moves every stop only once it is
    /// changed, so an untouched gradient keeps its stops' own values.
    fn gradient_stops(stops: &[GradStop], start: Rgb, end: Rgb, transparency: f32) -> Vec<GradStop> {
        if (2..=MAX_STOPS).contains(&stops.len()) {
            let mean = stops.iter().map(|s| s.transparency).sum::<f32>() / stops.len() as f32;
            let mut kept = stops.to_vec();
            if let Some(first) = kept.first_mut() {
                first.color = start;
            }
            if let Some(last) = kept.last_mut() {
                last.color = end;
            }
            if (transparency - mean).abs() > 0.01 {
                kept.iter_mut().for_each(|s| s.transparency = transparency);
            }
            return kept;
        }
        vec![GradStop { pos: 0.0, color: start, transparency }, GradStop { pos: 100.0, color: end, transparency }]
    }

    /// The `design.pageFill` parameters that make this fill.
    pub fn params(&self) -> Value {
        match self {
            DraftFill::None => json!({"fill": "none"}),
            DraftFill::Solid { color } => json!({"fill": "solid", "color": color.hex()}),
            DraftFill::Gradient { start, end, angle, radial, transparency, stops } => {
                let list: Vec<Value> = Self::gradient_stops(stops, *start, *end, *transparency)
                    .iter()
                    .map(|s| json!({"pos": s.pos, "color": s.color.hex(), "transparency": s.transparency}))
                    .collect();
                json!({"fill": "gradient", "angle": angle, "radial": radial, "stops": list})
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

/// Word's gradient directions, as the angle they run at (0° left to right, 90° top to bottom).
const DIRECTIONS: [(&str, f32); 8] = [
    ("Linear Down", 90.0),
    ("Linear Up", 270.0),
    ("Linear Right", 0.0),
    ("Linear Left", 180.0),
    ("Diagonal down-right", 45.0),
    ("Diagonal up-right", 315.0),
    ("Diagonal down-left", 135.0),
    ("Diagonal up-left", 225.0),
];

/// The listed direction at `angle`, if it is one.
fn direction_of(angle: f32) -> Option<usize> {
    DIRECTIONS.iter().position(|(_, a)| (a - angle.rem_euclid(360.0)).abs() < 0.01)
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
            2 => DraftFill::Gradient { start: accent, end: Rgb::WHITE, angle: 90.0, radial: false, transparency: 0.0, stops: Vec::new() },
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
        DraftFill::Gradient { start, end, angle, radial, transparency, .. } => {
            color_button(ui, theme, "start", tl!("Color 1"), start);
            color_button(ui, theme, "end", tl!("Color 2"), end);
            ui.checkbox(radial, tl!("From center"));
            ui.add_enabled_ui(!*radial, |ui| {
                ui.horizontal(|ui| {
                    let label = ui.label(tl!("Direction"));
                    let current = direction_of(*angle);
                    let text = current.and_then(|i| DIRECTIONS.get(i)).map_or_else(|| tl!("Custom").to_string(), |d| tl!(d.0).to_string());
                    let mut dir = current;
                    craft_ui::ComboBox::from_id_salt("fillEffects.direction")
                        .selected_text(text)
                        .show_ui(ui, |ui| {
                            for (i, (name, _)) in DIRECTIONS.iter().enumerate() {
                                ui.selectable_value(&mut dir, Some(i), tl!(name));
                            }
                        })
                        .response
                        .labelled_by(label.id);
                    if dir != current
                        && let Some(d) = dir.and_then(|i| DIRECTIONS.get(i))
                    {
                        *angle = d.1;
                    }
                });
                ui.horizontal(|ui| {
                    let label = ui.label(tl!("Angle"));
                    ui.add(egui::DragValue::new(angle).range(0.0..=359.0).suffix("°").speed(1.0)).labelled_by(label.id);
                });
            });
            percent(ui, tl!("Transparency"), transparency);
        }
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
        DraftFill::Gradient { start, end, .. } => (luminance(*start) + luminance(*end)) / 2.0 < 128.0,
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
        DraftFill::Gradient { start, end, angle, radial, transparency, stops } => {
            let kind = if *radial {
                GradientKind::Path { shape: PathShape::Circle, focus: [50.0; 4] }
            } else {
                GradientKind::Linear { angle: *angle, scaled: false }
            };
            let stops = DraftFill::gradient_stops(stops, *start, *end, *transparency);
            let g = Gradient { stops, kind, tile: None, rot_with_shape: false, flip: GradientFlip::None };
            crate::format_shape::paint_fill(&clipped, page, &Fill::Gradient(Arc::new(g)));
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

    /// Moving the one transparency slider moves every stop; leaving it keeps each stop's own.
    #[test]
    fn the_transparency_slider_moves_every_stop_only_when_changed() {
        let stops = vec![GradStop { pos: 0.0, color: Rgb::BLACK, transparency: 0.0 }, GradStop { pos: 100.0, color: Rgb::WHITE, transparency: 50.0 }];
        let kept = DraftFill::gradient_stops(&stops, Rgb::BLACK, Rgb::WHITE, 25.0);
        assert_eq!(kept.iter().map(|s| s.transparency).collect::<Vec<_>>(), [0.0, 50.0]);
        let moved = DraftFill::gradient_stops(&stops, Rgb::BLACK, Rgb::WHITE, 60.0);
        assert!(moved.iter().all(|s| s.transparency == 60.0));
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
