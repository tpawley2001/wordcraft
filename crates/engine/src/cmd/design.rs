//! Design tab: themes, style sets, colours, fonts, paragraph spacing, watermark, page colour, borders.

use serde_json::{Value, json};
use std::sync::Arc;
use wordcraft_doc::fill::{Gradient, GradientFlip, GradientKind, PathShape};
use wordcraft_doc::props::{Border, BorderStyle, Borders, CharProps, LineSpacing, Rgb, TextColor};
use wordcraft_doc::wordart::{GradStop, MAX_STOPS};
use wordcraft_doc::{PagePattern, PagePicture, StyleKind, Watermark, styles};

use super::sel_result;
use crate::{CmdError, CmdResult, CommandSpec, Session, p};

/// Our own themes: (name, heading font, body font, accent colours).
pub const THEMES: &[(&str, &str, &str, [Rgb; 6])] = &[
    (
        "Craft",
        styles::HEADING_FONT,
        styles::BODY_FONT,
        [Rgb(0x15, 0x60, 0x82), Rgb(0xE9, 0x71, 0x32), Rgb(0x19, 0x6B, 0x24), Rgb(0x0F, 0x9E, 0xD5), Rgb(0xA0, 0x2B, 0x93), Rgb(0x4E, 0xA7, 0x2E)],
    ),
    (
        "Studio",
        "Georgia",
        "Georgia",
        [Rgb(0x8C, 0x2F, 0x39), Rgb(0xC9, 0x8B, 0x2E), Rgb(0x3E, 0x5C, 0x76), Rgb(0x6B, 0x8F, 0x71), Rgb(0x9A, 0x6F, 0xB0), Rgb(0x4A, 0x4A, 0x4A)],
    ),
    (
        "Gallery",
        "Helvetica Neue",
        "Helvetica Neue",
        [Rgb(0x22, 0x22, 0x22), Rgb(0xE6, 0x39, 0x46), Rgb(0x45, 0x7B, 0x9D), Rgb(0x1D, 0x35, 0x57), Rgb(0xA8, 0xDA, 0xDC), Rgb(0xF4, 0xA2, 0x61)],
    ),
    (
        "Atelier",
        "Palatino",
        "Palatino",
        [Rgb(0x6D, 0x59, 0x7A), Rgb(0xB5, 0x65, 0x76), Rgb(0xE5, 0x6B, 0x6F), Rgb(0xEA, 0xAC, 0x8B), Rgb(0x35, 0x50, 0x70), Rgb(0x8E, 0x9A, 0xAF)],
    ),
    (
        "Darkroom",
        "Futura",
        "Avenir Next",
        [Rgb(0x26, 0x46, 0x53), Rgb(0x2A, 0x9D, 0x8F), Rgb(0xE9, 0xC4, 0x6A), Rgb(0xF4, 0xA2, 0x61), Rgb(0xE7, 0x6F, 0x51), Rgb(0x5E, 0x54, 0x8E)],
    ),
    (
        "Sketchbook",
        "Gill Sans",
        "Gill Sans",
        [Rgb(0x58, 0x81, 0x57), Rgb(0x3A, 0x5A, 0x40), Rgb(0xA3, 0xB1, 0x8A), Rgb(0xDA, 0xD7, 0xCD), Rgb(0x34, 0x4E, 0x41), Rgb(0xBC, 0x6C, 0x25)],
    ),
];

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("design.theme", "Themes", "Design › Document Formatting", theme).params(r#"{"name": string (a built-in or custom theme)}"#),
        CommandSpec::new("design.themeFonts", "Fonts", "Design › Document Formatting", theme_fonts)
            .params(r#"{"name": string (a built-in theme's or a custom font set)} | {"heading": string, "body"?: string}"#),
        CommandSpec::new("design.themeColors", "Colors", "Design › Document Formatting", theme_colors)
            .params(r#"{"name": string (a built-in theme's or a custom colour set)}"#),
        CommandSpec::new("design.styleSet", "Style Set", "Design › Document Formatting", style_set)
            .params(r#"{"name": "default|basic|lines|shaded|casual|centered|minimalist|title"}"#),
        CommandSpec::new("design.paragraphSpacing", "Paragraph Spacing", "Design › Document Formatting", para_spacing)
            .params(r#"{"value": "default|none|compact|tight|open|relaxed|double"}"#),
        CommandSpec::new("design.scaleFontSizes", "Scale Font Sizes", "Design › Document Formatting", scale_font_sizes)
            .params(r#"{"delta": pt (-1638..1638, not 0) | "percent": number (-99..1000, not 0; 10 = +10%)} (exactly one)"#),
        CommandSpec::new("design.watermark", "Watermark", "Design › Page Background", watermark)
            .params(r#"{"text"?: string, "remove"?: bool, "diagonal"?: bool, "color"?: "RRGGBB"}"#),
        CommandSpec::new("design.pageColor", "Page Color", "Design › Page Background", |s, v| {
            s.doc.settings.page_color = p::str(v, "color").and_then(Rgb::parse);
            clear_page_fills(s);
            sel_result(s)
        })
        .params(r#"{"color": "RRGGBB" | null}"#),
        CommandSpec::new("design.pageFill", "Fill Effects", "Design › Page Background", page_fill).params(
            r#"{"fill": "none|solid|gradient|pattern|picture", "color"?: "RRGGBB" (solid), "start"?: "RRGGBB", "end"?: "RRGGBB", "stops"?: [{"pos": 0-100, "color": "RRGGBB", "transparency"?: 0-100}] (2-10, instead of start and end), "angle"?: degrees (0 = left to right, 90 = top to bottom), "radial"?: bool (a circle from the centre), "shape"?: "circle"|"rect" (a path gradient, instead of angle), "focus"?: {"l", "t", "r", "b"} (path: each side 0-100 % in from that edge; default 50, the centre; a corner is a zero-size focus there), "preset"?: pattern name (see design.pageFills), "fore"?: "RRGGBB", "back"?: "RRGGBB", "media"?: media key | "path"?: image file | "data"?: base64 image (picture: exactly one), "tile"?: bool, "transparency"?: 0-100}"#,
        ),
        CommandSpec::new("design.pageFills", "Fill Effects Patterns", "Design › Page Background", |_, _| {
            Ok(json!({
                "patterns": wordcraft_doc::PATTERN_PRESETS.iter().map(|p| json!({"name": p.name, "label": p.label})).collect::<Vec<_>>(),
            }))
        })
        .pure(),
        CommandSpec::new("design.pageBorders", "Page Borders", "Design › Page Background", page_borders).params(
            r#"{"kind"?: "box|none", "width"?: pt, "color"?: "RRGGBB", "style"?: "single|double|dotted|dashed|thick|triple|dotDash|wave", "sides"?: {"top"|"left"|"bottom"|"right": {"style"?, "width"?: pt, "color"?: "RRGGBB"} | null} (exactly these sides, instead of `kind`), "applyTo"?: "section|document|firstPage|notFirstPage"} (firstPage / notFirstPage: this section, on its first page only or on every page but its first)"#,
        ),
        CommandSpec::new("design.setDefault", "Set as Default", "Design › Document Formatting", |s, _| {
            s.status = "These settings will be used for new documents.".into();
            sel_result(s)
        })
        .pure(),
        CommandSpec::new("design.themes", "Theme List", "Design › Document Formatting", |_, _| {
            Ok(json!(THEMES.iter().map(|t| t.0).collect::<Vec<_>>()))
        })
        .pure(),
    ]
}

pub(crate) fn set_fonts(s: &mut Session, heading: &str, body: &str) {
    s.doc.settings.major_font = heading.into();
    s.doc.settings.minor_font = body.into();
    Arc::make_mut(&mut s.doc.styles).default_chr.font = Some(body.into());
    for st in &mut Arc::make_mut(&mut s.doc.styles).styles {
        if let Some(f) = &st.chr.font
            && (f == styles::HEADING_FONT || st.id.starts_with("Heading") || st.id == "Title")
        {
            st.chr.font = Some(heading.into());
        } else if st.chr.font.is_some() && st.chr.font.as_deref() != Some(heading) {
            st.chr.font = Some(body.into());
        }
    }
}

pub(crate) fn set_accent(s: &mut Session, accent: Rgb) {
    for st in &mut Arc::make_mut(&mut s.doc.styles).styles {
        if st.id.starts_with("Heading") && st.id.len() == 8 && st.id.as_bytes().get(7).is_some_and(|d| *d <= b'5')
            || st.id == "IntenseQuote"
            || st.id == "IntenseEmphasis"
            || st.id == "IntenseReference"
        {
            st.chr.color = Some(TextColor::Rgb(accent));
            if let Some(b) = st.para.borders.as_mut() {
                for e in [&mut b.top, &mut b.bottom].into_iter().flatten() {
                    e.color = Some(accent);
                }
            }
        }
    }
    if let Some(c) = s.doc.settings.theme_colors.get_mut(4) {
        *c = accent;
    }
}

fn theme_fonts(s: &mut Session, v: &Value) -> CmdResult {
    let (heading, body) = match p::str(v, "name") {
        Some(name) => match THEMES.iter().find(|t| t.0.eq_ignore_ascii_case(name)) {
            Some(t) => (t.1.to_string(), t.2.to_string()),
            None => {
                let f = s.custom_themes.find_fonts(name).ok_or_else(|| CmdError::Params(format!("unknown fonts `{name}`")))?;
                (f.heading.clone(), f.body.clone())
            }
        },
        None => {
            let heading = p::req_str(v, "heading")?.to_string();
            let body = p::str(v, "body").unwrap_or(&heading).to_string();
            (heading, body)
        }
    };
    set_fonts(s, &heading, &body);
    sel_result(s)
}

fn theme_colors(s: &mut Session, v: &Value) -> CmdResult {
    let name = p::req_str(v, "name")?;
    if let Some(t) = THEMES.iter().find(|t| t.0.eq_ignore_ascii_case(name)) {
        super::themes::apply_colors(s, &builtin_colors(&t.3));
    } else {
        let c = s.custom_themes.find_colors(name).ok_or_else(|| CmdError::Params(format!("unknown colours `{name}`")))?.colors;
        super::themes::apply_colors(s, &c);
    }
    sel_result(s)
}

fn theme(s: &mut Session, v: &Value) -> CmdResult {
    let name = p::req_str(v, "name")?;
    let Some(t) = THEMES.iter().find(|t| t.0.eq_ignore_ascii_case(name)) else {
        let t = s.custom_themes.find_theme(name).cloned().ok_or_else(|| CmdError::Params(format!("unknown theme `{name}`")))?;
        super::themes::apply_theme(s, &t);
        return sel_result(s);
    };
    set_fonts(s, t.1, t.2);
    super::themes::apply_colors(s, &builtin_colors(&t.3));
    s.doc.settings.theme_name = t.0.into();
    sel_result(s)
}

/// A built-in theme's 12 colours: our default dark, light and hyperlink colours with its six
/// accents. All 12 are replaced, so a custom set's colours don't linger (#1869).
pub(crate) fn builtin_colors(accents: &[Rgb; 6]) -> [Rgb; 12] {
    let mut colors = wordcraft_doc::THEME_COLORS;
    for (slot, c) in colors.iter_mut().skip(4).zip(accents) {
        *slot = *c;
    }
    colors
}

fn style_set(s: &mut Session, v: &Value) -> CmdResult {
    let name = p::req_str(v, "name")?;
    let accent = s.doc.settings.theme_colors.get(4).copied().unwrap_or(styles::HEADING_BLUE);
    let mut fresh = wordcraft_doc::StyleSheet::builtin();
    let line = Border { style: BorderStyle::Single, width: 0.75, color: Some(accent), space: 1.0 };
    for st in &mut fresh.styles {
        let heading = st.id.starts_with("Heading") || st.id == "Title";
        match name {
            "basic" if heading => {
                st.chr.color = Some(TextColor::Rgb(Rgb(0x26, 0x26, 0x26)));
                // Both scripts, as Word's own heading styles carry `w:b` with `w:bCs`: a Thai
                // heading in a run marked `w:cs` is drawn bold too.
                st.chr.bold = Some(true);
                st.chr.bold_cs = Some(true);
            }
            "lines" if st.id == "Heading1" || st.id == "Title" => st.para.borders = Some(Borders { bottom: Some(line), ..Default::default() }),
            "shaded" if st.id == "Heading1" => {
                st.para.shading = Some(accent);
                st.chr.color = Some(TextColor::Rgb(Rgb::WHITE));
            }
            "casual" if heading => {
                st.chr.italic = Some(true);
                st.chr.italic_cs = Some(true);
            }
            "centered" if heading => st.para.align = Some(wordcraft_doc::Align::Center),
            "minimalist" if heading => {
                st.chr.caps = Some(true);
                st.chr.spacing = Some(1.0);
                st.chr.color = Some(TextColor::Rgb(Rgb(0x40, 0x40, 0x40)));
            }
            "title" if st.id == "Title" => {
                st.chr.size = Some(36.0);
                st.chr.size_cs = Some(36.0);
            }
            _ => {}
        }
    }
    // Overlay the set onto the document's sheet: every other style, the latent styles and the
    // document defaults stay as they are (no set defines its own defaults).
    let sheet = Arc::make_mut(&mut s.doc.styles);
    for mut st in fresh.styles {
        match sheet.styles.iter_mut().find(|x| x.id == st.id) {
            Some(old) => {
                st.default = old.default;
                st.locked = old.locked;
                st.builtin = old.builtin;
                *old = st;
            }
            None => sheet.styles.push(st),
        }
    }
    let (h, b) = (s.doc.settings.major_font.clone(), s.doc.settings.minor_font.clone());
    set_fonts(s, &h, &b);
    set_accent(s, accent);
    sel_result(s)
}

/// Design › Paragraph Spacing: a named preset sets the document defaults' space before, space
/// after and line spacing, replacing any defaults' spacing in lines.
fn para_spacing(s: &mut Session, v: &Value) -> CmdResult {
    let (before, after, line) = match p::req_str(v, "value")? {
        "none" => (0.0, 0.0, 1.0),
        "compact" => (0.0, 4.0, 1.0),
        "tight" => (0.0, 6.0, 1.15),
        "open" => (0.0, 10.0, 1.15),
        "relaxed" => (0.0, 6.0, 1.5),
        "double" => (0.0, 8.0, 2.0),
        _ => (0.0, 8.0, 1.15),
    };
    let apply = |p: &mut wordcraft_doc::props::ParaProps| {
        p.space_before = Some(before);
        p.space_after = Some(after);
        (p.space_before_lines, p.space_after_lines) = (None, None);
        p.line_spacing = Some(LineSpacing::Multiple(line));
    };
    let sheet = Arc::make_mut(&mut s.doc.styles);
    apply(&mut sheet.default_para);
    // Word's presets set Normal and the built-in paragraph styles (the headings) too, so a
    // heading's own spacing doesn't outlast the preset (#1913); custom styles keep theirs.
    for style in sheet.styles.iter_mut().filter(|style| style.builtin && style.kind == StyleKind::Paragraph) {
        apply(&mut style.para);
    }
    sel_result(s)
}

/// Grow or shrink every style's font size at once. Only explicit style sizes change (including
/// table style parts); styles that inherit one (via `based_on` or the defaults) follow, and runs
/// keep their own direct formatting.
fn scale_font_sizes(s: &mut Session, v: &Value) -> CmdResult {
    let (delta, percent) = (p::f32(v, "delta"), p::f32(v, "percent"));
    // A field that is present but not a number is an error, not "absent".
    if (v.get("delta").is_some() && delta.is_none()) || (v.get("percent").is_some() && percent.is_none()) {
        return Err(CmdError::Params("`delta` and `percent` must be numbers".into()));
    }
    if delta.is_some() == percent.is_some() {
        return Err(CmdError::Params("give exactly one of `delta` (points) or `percent`".into()));
    }
    if delta.is_some_and(|d| !(-1638.0..=1638.0).contains(&d) || d == 0.0) || percent.is_some_and(|x| !(-99.0..=1000.0).contains(&x) || x == 0.0) {
        return Err(CmdError::Params("`delta` must be non-zero within ±1638 pt and `percent` non-zero within -99..1000".into()));
    }
    let factor = 1.0 + percent.unwrap_or(0.0) / 100.0;
    let scale = |size: f32| ((size * factor + delta.unwrap_or(0.0)).clamp(1.0, 1638.0) * 2.0).round() / 2.0;
    let scale_chr = |c: &mut CharProps| {
        c.size = c.size.map(scale);
        c.size_cs = c.size_cs.map(scale);
    };
    let st = Arc::make_mut(&mut s.doc.styles);
    // An unset document default resolves to the fallback size; make it explicit so inheriting styles follow.
    st.default_chr.size = Some(scale(st.default_chr.size.unwrap_or(wordcraft_doc::props::DEFAULT_FONT_SIZE)));
    st.default_chr.size_cs = st.default_chr.size_cs.map(scale);
    for style in &mut st.styles {
        scale_chr(&mut style.chr);
        if let Some(t) = style.table.as_mut() {
            for c in [&mut t.header_chr, &mut t.band_chr, &mut t.first_col_chr, &mut t.last_col_chr, &mut t.total_chr, &mut t.col_band_chr] {
                scale_chr(c);
            }
            for part in t.regions.values_mut() {
                scale_chr(&mut part.chr);
            }
        }
    }
    sel_result(s)
}

/// Drop the page's gradient, pattern and picture fills (the page colour stays).
fn clear_page_fills(s: &mut Session) {
    s.doc.settings.page_picture = None;
    s.doc.settings.page_gradient = None;
    s.doc.settings.page_pattern = None;
}

/// Design › Page Color › Fill Effects: no fill, a solid colour, a gradient, a pattern or a
/// picture. Each replaces the page's previous fill, in one undo step. A gradient keeps its first
/// colour and a pattern its back colour as the page colour, the colour older readers show.
fn page_fill(s: &mut Session, v: &Value) -> CmdResult {
    let kind = p::req_str(v, "fill")?;
    let transparency = percent(v.get("transparency"), "transparency")?.unwrap_or(0.0);
    match kind {
        "none" => {
            s.doc.settings.page_color = None;
            clear_page_fills(s);
        }
        "solid" => {
            let color = hex(v, "color").ok_or_else(|| CmdError::Params("`color` (RRGGBB) is required for a solid fill".into()))?;
            clear_page_fills(s);
            s.doc.settings.page_color = Some(color);
        }
        "gradient" => {
            let stops = gradient_stops(s, v, transparency)?;
            let kind = if let Some(shape) = path_shape(v)? {
                GradientKind::Path { shape, focus: path_focus(v.get("focus"))? }
            } else if p::bool(v, "radial").unwrap_or(false) {
                GradientKind::Path { shape: PathShape::Circle, focus: [50.0; 4] }
            } else {
                let angle = p::f32(v, "angle").filter(|a| a.is_finite()).unwrap_or(90.0).clamp(-1e6, 1e6).rem_euclid(360.0);
                GradientKind::Linear { angle, scaled: false }
            };
            let first = stops.first().map(|s| s.color);
            clear_page_fills(s);
            s.doc.settings.page_gradient = Some(Gradient { stops, kind, tile: None, rot_with_shape: false, flip: GradientFlip::None });
            s.doc.settings.page_color = first;
        }
        "pattern" => {
            let preset = p::str(v, "preset").unwrap_or("ltDnDiag");
            if !PagePattern::known(preset) {
                return Err(CmdError::Params(format!("unknown pattern `{preset}` (see design.pageFills)")));
            }
            let fore = hex(v, "fore").unwrap_or(Rgb::BLACK);
            let back = hex(v, "back").unwrap_or(Rgb::WHITE);
            clear_page_fills(s);
            s.doc.settings.page_pattern = Some(PagePattern { preset: preset.to_string(), fore, back, transparency });
            s.doc.settings.page_color = Some(back);
        }
        "picture" => {
            let media = picture_media(s, v)?;
            let tile = p::bool(v, "tile").unwrap_or(false);
            clear_page_fills(s);
            s.doc.settings.page_picture = Some(PagePicture { media, fill_type: if tile { "tile" } else { "frame" }.into(), title: String::new() });
        }
        other => return Err(CmdError::Params(format!("unknown fill `{other}` (none, solid, gradient, pattern or picture)"))),
    }
    sel_result(s)
}

/// A `RRGGBB` parameter; None when absent or not a colour.
fn hex(v: &Value, k: &str) -> Option<Rgb> {
    p::str(v, k).and_then(Rgb::parse)
}

/// A percent parameter (0–100, clamped); an absent one is None, a value that isn't a finite
/// number is refused.
fn percent(x: Option<&Value>, what: &str) -> Result<Option<f32>, CmdError> {
    match x {
        None | Some(Value::Null) => Ok(None),
        Some(x) => match x.as_f64() {
            Some(n) if n.is_finite() => Ok(Some((n as f32).clamp(0.0, 100.0))),
            _ => Err(CmdError::Params(format!("`{what}` must be a percent (0-100)"))),
        },
    }
}

/// A path gradient's `shape` (`circle` or `rect`), if given.
fn path_shape(v: &Value) -> Result<Option<PathShape>, CmdError> {
    match v.get("shape") {
        None | Some(Value::Null) => Ok(None),
        Some(x) => match x.as_str() {
            Some("circle") => Ok(Some(PathShape::Circle)),
            Some("rect") => Ok(Some(PathShape::Rect)),
            _ => Err(CmdError::Params("`shape` must be \"circle\" or \"rect\"".into())),
        },
    }
}

/// A path gradient's focus rectangle: each side `l`, `t`, `r`, `b` 0-100 % in from that edge
/// (clamped; 50 when left out, the centre).
fn path_focus(x: Option<&Value>) -> Result<[f32; 4], CmdError> {
    let mut focus = [50.0; 4];
    let Some(x) = x.filter(|x| !x.is_null()) else { return Ok(focus) };
    if !x.is_object() {
        return Err(CmdError::Params("`focus` must be {\"l\", \"t\", \"r\", \"b\"}".into()));
    }
    for (side, key) in focus.iter_mut().zip(["l", "t", "r", "b"]) {
        if let Some(n) = percent(x.get(key), &format!("focus.{key}"))? {
            *side = n;
        }
    }
    Ok(focus)
}

/// A gradient's stops: `stops` (2 to [`MAX_STOPS`], sorted by position), else `start` (the
/// theme's accent by default) to `end` (white).
fn gradient_stops(s: &Session, v: &Value, transparency: f32) -> Result<Vec<GradStop>, CmdError> {
    let Some(list) = v.get("stops") else {
        let accent = s.doc.settings.theme_colors.get(4).copied().unwrap_or(Rgb(0x15, 0x60, 0x82));
        let start = hex(v, "start").unwrap_or(accent);
        let end = hex(v, "end").unwrap_or(Rgb::WHITE);
        return Ok(vec![GradStop { pos: 0.0, color: start, transparency }, GradStop { pos: 100.0, color: end, transparency }]);
    };
    let list = list
        .as_array()
        .filter(|a| (2..=MAX_STOPS).contains(&a.len()))
        .ok_or_else(|| CmdError::Params(format!("`stops` needs 2 to {MAX_STOPS} stops")))?;
    let mut stops = Vec::with_capacity(list.len());
    for stop in list {
        let pos = percent(stop.get("pos"), "pos")?.ok_or_else(|| CmdError::Params("each stop needs a `pos`".into()))?;
        let color = hex(stop, "color").ok_or_else(|| CmdError::Params("each stop needs a `color` (RRGGBB)".into()))?;
        let t = percent(stop.get("transparency"), "transparency")?.unwrap_or(transparency);
        stops.push(GradStop { pos, color, transparency: t });
    }
    stops.sort_by(|a, b| a.pos.total_cmp(&b.pos));
    Ok(stops)
}

/// The largest page picture taken, as for an inserted picture.
pub const MAX_PAGE_PICTURE_BYTES: u64 = 200 << 20;

/// The media key of a page picture: an existing `media` key, base64 `data` or a file at `path`.
/// Only an image the renderer can draw is taken.
fn picture_media(s: &mut Session, v: &Value) -> Result<String, CmdError> {
    let supported = |b: &[u8]| wordcraft_geom::picture::probe(b).is_ok() || wordcraft_render::metafile_size(b).is_some();
    let unsupported = || CmdError::Failed("not a supported image (PNG, JPEG, GIF, WebP, BMP, WMF, EMF)".into());
    if let Some(key) = p::str(v, "media") {
        let bytes = s.doc.media.get(key).ok_or_else(|| CmdError::Params("`media` is not a picture in this document".into()))?;
        return if supported(bytes) { Ok(key.to_string()) } else { Err(unsupported()) };
    }
    let bytes = if let Some(d) = p::str(v, "data") {
        if d.len() as u64 > MAX_PAGE_PICTURE_BYTES / 3 * 4 + 4096 {
            return Err(CmdError::Failed("image is larger than 200 MB".into()));
        }
        let bytes = super::insert::base64_decode(d).ok_or_else(|| CmdError::Params("bad base64 data".into()))?;
        if bytes.len() as u64 > MAX_PAGE_PICTURE_BYTES {
            return Err(CmdError::Failed("image is larger than 200 MB".into()));
        }
        bytes
    } else if let Some(path) = p::str(v, "path") {
        crate::io::read_file_capped(path, MAX_PAGE_PICTURE_BYTES, "image")
            .map_err(|e| CmdError::Failed(if e.contains("is larger than") { "image is larger than 200 MB".into() } else { e }))?
    } else {
        return Err(CmdError::Params("`media`, `data` or `path` is required for a picture fill".into()));
    };
    if !supported(&bytes) {
        return Err(unsupported());
    }
    let ext = wordcraft_render::metafile_size(&bytes).map(|(_, _, ext)| ext).unwrap_or_else(|| super::insert::image_ext(&bytes));
    Ok(s.doc.add_media(bytes, ext))
}

fn watermark(s: &mut Session, v: &Value) -> CmdResult {
    if p::bool(v, "remove").unwrap_or(false) {
        s.doc.settings.watermark = None;
        return sel_result(s);
    }
    let mut wm = s.doc.settings.watermark.clone().unwrap_or_default();
    if let Some(t) = p::str(v, "text") {
        wm.text = t.chars().take(200).collect();
    }
    if let Some(d) = p::bool(v, "diagonal") {
        wm.diagonal = d;
    }
    if let Some(c) = p::str(v, "color").and_then(Rgb::parse) {
        wm.color = c;
    }
    s.doc.settings.watermark = Some(Watermark { ..wm });
    sel_result(s)
}

/// Page borders of the caret's section (or every section with `applyTo: "document"`), on every
/// page of it or (`applyTo: "firstPage"` / `"notFirstPage"`) its first page only or all but it.
fn page_borders(s: &mut Session, v: &Value) -> CmdResult {
    let borders = match v.get("sides") {
        Some(sides) => Some(super::para::border_sides(sides, 24.0, 24.0)?).filter(Borders::any_visible),
        None => {
            let kind = p::str(v, "kind").unwrap_or("box");
            let width = p::f32(v, "width").unwrap_or(1.0).clamp(0.25, 6.0);
            let color = p::str(v, "color").and_then(Rgb::parse);
            let style = p::str(v, "style").map(BorderStyle::from_ooxml).unwrap_or(BorderStyle::Single);
            (kind != "none").then(|| Borders::box_(Border { style, width, color, space: 24.0 }))
        }
    };
    // Which sections, and on which of their pages (`w:display`, ECMA-376 §17.6.10; `None` is every
    // page), as Word's Apply to: whole document, this section, its first page only, all but it.
    let (blocks, display): (Vec<usize>, Option<&str>) = match p::str(v, "applyTo") {
        Some("document") => (s.doc.sections().iter().map(|(end, _)| *end).collect(), None),
        Some("section") | None => (vec![super::page::section_end_of_focus(s)], None),
        Some(d @ ("firstPage" | "notFirstPage")) => (vec![super::page::section_end_of_focus(s)], Some(d)),
        Some(x) => return Err(CmdError::Params(format!("unknown `applyTo` `{x}`"))),
    };
    for block in blocks {
        let sect = s.doc.section_mut(block);
        sect.page_borders = borders;
        sect.page_borders_display = display.filter(|_| borders.is_some()).map(str::to_string);
    }
    sel_result(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use wordcraft_doc::{Document, Style};

    #[test]
    fn paragraph_spacing_preset_updates_builtin_styles_and_keeps_custom_styles() {
        let mut s = Session::new(Document::new());
        Arc::make_mut(&mut s.doc.styles).styles.push(Style {
            id: "CustomSpacing".into(),
            name: "Custom Spacing".into(),
            kind: StyleKind::Paragraph,
            builtin: false,
            para: wordcraft_doc::props::ParaProps { space_after: Some(24.0), ..Default::default() },
            ..Default::default()
        });

        s.run("design.paragraphSpacing", &json!({"value": "double"})).unwrap();

        let normal = s.doc.styles.get("Normal").unwrap();
        assert_eq!(normal.para.line_spacing, Some(LineSpacing::Multiple(2.0)));
        let heading = s.doc.styles.get("Heading1").unwrap();
        assert_eq!((heading.para.space_before, heading.para.space_after), (Some(0.0), Some(8.0)));
        assert_eq!(heading.para.line_spacing, Some(LineSpacing::Multiple(2.0)));
        let custom = s.doc.styles.get("CustomSpacing").unwrap();
        assert_eq!(custom.para.space_after, Some(24.0));
        assert_eq!(custom.para.line_spacing, None);
    }
}
