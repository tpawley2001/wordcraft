//! Design tokens (light and dark), UI fonts and the egui style.

use std::sync::Arc;

use crate::suite_themes::{ColorTheme, Roles};
use egui::{Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Rect, Stroke, Visuals};

/// Parchment's app colour, brass (and its darker ink for brass text on parchment). These are
/// PIRATE_SPEC.md's colours; the suite's other themes come from [`crate::suite_themes`].
pub const APP_COLOR: Color32 = Color32::from_rgb(0xB8, 0x86, 0x0B);
pub const APP_INK: Color32 = Color32::from_rgb(0x68, 0x4A, 0x00);
/// Spec colours: parchment, ink, deep-sea navy, weathered wood, oxblood, bright brass.
pub const PARCHMENT: Color32 = Color32::from_rgb(0xF4, 0xE9, 0xD0);
pub const INK: Color32 = Color32::from_rgb(0x2B, 0x1D, 0x0E);
pub const NAVY: Color32 = Color32::from_rgb(0x1F, 0x3A, 0x4D);
pub const WOOD: Color32 = Color32::from_rgb(0x8C, 0x6D, 0x46);
pub const OXBLOOD: Color32 = Color32::from_rgb(0x8B, 0x1E, 0x1E);
pub const BRASS_BRIGHT: Color32 = Color32::from_rgb(0xD4, 0xA0, 0x17);
/// Midnight Sea spec colours.
pub const SEA: Color32 = Color32::from_rgb(0x0F, 0x1B, 0x24);
pub const SEA_PANEL: Color32 = Color32::from_rgb(0x16, 0x26, 0x2F);
pub const SEA_RIBBON: Color32 = Color32::from_rgb(0x0A, 0x14, 0x1B);
pub const SEA_TEXT: Color32 = Color32::from_rgb(0xE8, 0xDC, 0xC0);
pub const SEA_BORDER: Color32 = Color32::from_rgb(0x3A, 0x4F, 0x5C);

/// The interface theme setting (File › Options › General, View › Interface Theme): a fixed light or
/// dark palette, or `System`, which follows the OS light/dark appearance live (#115). Dark page
/// (View › Switch Modes) is separate: it changes how pages are drawn, never the interface (#312).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(from = "String", into = "String")]
pub enum Appearance {
    Light,
    Dark,
    #[default]
    System,
}

impl Appearance {
    /// In menu order.
    pub const ALL: [Appearance; 3] = [Appearance::System, Appearance::Light, Appearance::Dark];

    /// The value used in `ui.json` and by the `ui.theme` command.
    pub fn code(self) -> &'static str {
        match self {
            Appearance::Light => "light",
            Appearance::Dark => "dark",
            Appearance::System => "system",
        }
    }

    pub fn from_code(code: &str) -> Option<Appearance> {
        Appearance::ALL.into_iter().find(|a| a.code().eq_ignore_ascii_case(code.trim()))
    }

    /// The English label (translated with `tl!` where shown).
    pub fn label(self) -> &'static str {
        match self {
            Appearance::Light => "Light",
            Appearance::Dark => "Dark",
            Appearance::System => "Use system setting",
        }
    }

    /// Whether the interface is dark, given the OS appearance egui reports (`Context::system_theme`).
    /// `System` falls back to light when the OS reports none.
    pub fn is_dark(self, system: Option<egui::Theme>) -> bool {
        match self {
            Appearance::Light => false,
            Appearance::Dark => true,
            Appearance::System => system == Some(egui::Theme::Dark),
        }
    }

    /// The egui theme preference: `System` stays automatic rather than resolving to a fixed theme.
    pub fn preference(self) -> egui::ThemePreference {
        match self {
            Appearance::Light => egui::ThemePreference::Light,
            Appearance::Dark => egui::ThemePreference::Dark,
            Appearance::System => egui::ThemePreference::System,
        }
    }
}

/// An unknown saved value reads as the default rather than discarding the whole `ui.json`.
impl From<String> for Appearance {
    fn from(s: String) -> Self {
        Appearance::from_code(&s).unwrap_or_default()
    }
}

impl From<Appearance> for String {
    fn from(a: Appearance) -> Self {
        a.code().to_string()
    }
}

/// Interface size (File › Options › General, `ui.interfaceSize`): how large the ribbon, menus, panes
/// and dialogs are drawn, through egui's zoom factor. Document zoom (View › Zoom) is a separate
/// setting and never changes with it.
///
/// `Auto` (the default) keeps the display scale the system reports. A chosen size is absolute, as in
/// PhotoCraft and PdfCraft (#822): "100%" is one screen pixel per point whatever the display reports,
/// so a system that guesses 200 % (a bare window manager on X11, where winit falls back to the
/// monitor's DPI) doesn't make "100%" draw at 200 %. The display's scale is divided back out in
/// [`InterfaceSize::zoom_factor`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(from = "serde_json::Value", into = "serde_json::Value")]
pub struct InterfaceSize(Option<u16>);

impl InterfaceSize {
    pub const MIN: u16 = 50;
    pub const MAX: u16 = 300;
    /// Follow the display scale the system reports.
    pub const AUTO: InterfaceSize = InterfaceSize(None);
    /// The sizes File › Options offers after Auto, in percent (PhotoCraft's and PdfCraft's).
    pub const PRESETS: [u16; 12] = [75, 80, 85, 90, 95, 100, 125, 150, 175, 200, 250, 300];

    /// A chosen size from any number: rounded and clamped to 50–300 %; `None` for NaN or infinity.
    pub fn from_percent(percent: f64) -> Option<InterfaceSize> {
        percent.is_finite().then(|| InterfaceSize(Some(percent.round().clamp(f64::from(Self::MIN), f64::from(Self::MAX)) as u16)))
    }

    /// The chosen size in percent, or `None` for Auto.
    pub fn percent(self) -> Option<u16> {
        self.0
    }

    pub fn is_auto(self) -> bool {
        self.0.is_none()
    }

    /// The egui zoom factor on a display whose own scale (native pixels per point) is `native`:
    /// 1.0 for Auto, or the chosen size with the display's scale divided back out.
    pub fn zoom_factor(self, native: f32) -> f32 {
        match self.0 {
            None => 1.0,
            Some(pct) => f32::from(pct) / 100.0 / usable_scale(native),
        }
    }

    /// The size the interface is drawn at on that display, in percent (screen pixels per point × 100).
    pub fn drawn_percent(self, native: f32) -> u16 {
        self.drawn_percent_within(native, f32::INFINITY)
    }

    /// [`InterfaceSize::zoom_factor`] on a screen that [`auto_scale_limit`] caps at `limit` pixels
    /// per point: Auto never draws larger than that.
    pub fn zoom_factor_within(self, native: f32, limit: f32) -> f32 {
        match self.0 {
            None => (limit / usable_scale(native)).min(1.0),
            Some(_) => self.zoom_factor(native),
        }
    }

    /// [`InterfaceSize::drawn_percent`] within [`auto_scale_limit`]'s cap.
    pub fn drawn_percent_within(self, native: f32, limit: f32) -> u16 {
        let drawn = usable_scale(native) * self.zoom_factor_within(native, limit) * 100.0;
        drawn.round().clamp(0.0, f32::from(u16::MAX)) as u16
    }
}

/// The smallest window, in points, the interface is laid out for under Auto.
pub const AUTO_MIN_POINTS: (f32, f32) = (900.0, 460.0);

/// The largest pixels-per-point Auto may draw at on a screen of `screen_px` pixels (#4030): the
/// one that still leaves [`AUTO_MIN_POINTS`], so the ribbon and the window's controls stay on
/// screen. Never below 1.0, and unlimited when the screen size is unknown.
pub fn auto_scale_limit(screen_px: Option<(f32, f32)>) -> f32 {
    screen_px
        .filter(|(w, h)| w.is_finite() && h.is_finite() && *w > 0.0 && *h > 0.0)
        .map_or(f32::INFINITY, |(w, h)| (w / AUTO_MIN_POINTS.0).min(h / AUTO_MIN_POINTS.1).max(1.0))
}

/// [`auto_scale_limit`] for the several windows that share one zoom, expressed as pixels per point
/// at the scale `native` (the one [`InterfaceSize::zoom_factor_within`] divides by). Each window
/// is a monitor size in points and its own native scale; `zoom` is the zoom factor those points
/// were made with, so the size in pixels is the three multiplied. Every window must stay within
/// its own screen, so the allowed zoom is worked out per window and the smallest one is shared.
/// Unlimited when no screen is known.
pub fn auto_scale_limit_over(monitors: impl IntoIterator<Item = ((f32, f32), f32)>, zoom: f32, native: f32) -> f32 {
    let shared_zoom = monitors
        .into_iter()
        .map(|((w, h), own)| auto_scale_limit(Some((w * zoom * own, h * zoom * own))) / usable_scale(own))
        .fold(f32::INFINITY, f32::min);
    shared_zoom * usable_scale(native)
}

/// The display's scale, or 1.0 when egui doesn't know it (or reports nonsense).
pub fn usable_scale(native: f32) -> f32 {
    if native.is_finite() && native > 0.0 { native } else { 1.0 }
}

/// `"auto"`, or a percentage; anything else reads as Auto rather than discarding the whole `ui.json`.
impl From<serde_json::Value> for InterfaceSize {
    fn from(v: serde_json::Value) -> Self {
        v.as_f64().and_then(InterfaceSize::from_percent).unwrap_or_default()
    }
}

impl From<InterfaceSize> for serde_json::Value {
    fn from(s: InterfaceSize) -> Self {
        s.0.map_or_else(|| serde_json::Value::from("auto"), serde_json::Value::from)
    }
}

/// A `ui.json` from before #822 saved `interfaceSize` as a percentage on top of the display scale.
/// Its default, 100, meant "the display's scale", which is Auto now (`None`); another value was
/// picked on purpose and is returned, to become an absolute size once the display's scale is
/// known ([`migrate_legacy_interface_size`]). Junk reads as Auto.
pub fn legacy_interface_percent(v: &serde_json::Value) -> Option<f64> {
    v.as_f64().filter(|p| p.is_finite() && (p - 100.0).abs() >= 0.5)
}

/// The absolute size a pre-#822 `interfaceSize` of `old` percent drew at on a display whose own
/// scale is `native`: `old × native`, clamped to 50–300 %. A 2× display with 125 % drew at 250 %,
/// and keeps drawing there.
pub fn migrate_legacy_interface_size(old: f64, native: f32) -> InterfaceSize {
    InterfaceSize::from_percent(old * f64::from(usable_scale(native))).unwrap_or_default()
}

/// The Animation effects setting (File › Options › Accessibility, `ui.animations`): on, off, or
/// `System`, which follows the system's own setting as the host reports it
/// ([`Services::animations_enabled`](crate::Services::animations_enabled): Windows' Animation
/// effects, macOS' Reduce motion, the Linux/BSD desktop's setting, a browser's
/// `prefers-reduced-motion`).
/// Off: wheel notches scroll and zoom at once ([`crate::scroll`]) and nothing fades or glides
/// ([`apply_animations`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(from = "String", into = "String")]
pub enum Animations {
    #[default]
    System,
    On,
    Off,
}

impl Animations {
    /// In menu order.
    pub const ALL: [Animations; 3] = [Animations::System, Animations::On, Animations::Off];

    /// The value used in `ui.json` and by the `ui.animations` command.
    pub fn code(self) -> &'static str {
        match self {
            Animations::System => "system",
            Animations::On => "on",
            Animations::Off => "off",
        }
    }

    pub fn from_code(code: &str) -> Option<Animations> {
        Animations::ALL.into_iter().find(|a| a.code().eq_ignore_ascii_case(code.trim()))
    }

    /// The English label (translated with `tl!` where shown).
    pub fn label(self) -> &'static str {
        match self {
            Animations::System => "Use system setting",
            Animations::On => "On",
            Animations::Off => "Off",
        }
    }

    /// Whether animation effects are on, given what the system reports (`None`: it doesn't say).
    /// `System` falls back to on when the system reports nothing.
    pub fn enabled(self, system: Option<bool>) -> bool {
        match self {
            Animations::System => system.unwrap_or(true),
            Animations::On => true,
            Animations::Off => false,
        }
    }
}

/// An unknown saved value reads as the default rather than discarding the whole `ui.json`.
impl From<String> for Animations {
    fn from(s: String) -> Self {
        Animations::from_code(&s).unwrap_or_default()
    }
}

impl From<Animations> for String {
    fn from(a: Animations) -> Self {
        a.code().to_string()
    }
}

/// Every colour the UI uses; widgets never hard-code colours.
#[derive(Clone, Copy, Debug)]
pub struct Tokens {
    pub dark: bool,
    pub title_bar: Color32,
    pub ribbon: Color32,
    pub tab_strip: Color32,
    pub canvas: Color32,
    pub panel: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub text: Color32,
    pub text_dim: Color32,
    pub text_disabled: Color32,
    pub icon: Color32,
    pub hover: Color32,
    pub pressed: Color32,
    pub checked: Color32,
    pub accent: Color32,
    /// Filled accent controls under the pointer (Share, keytips); `on_accent` reads on it too.
    pub accent_hover: Color32,
    /// The File page's side bar; white text and icons sit on it in both themes.
    pub nav: Color32,
    pub accent_text: Color32,
    /// Text/icon colour drawn on top of `accent` (e.g. keytip badge letters).
    pub on_accent: Color32,
    pub input: Color32,
    pub input_border: Color32,
    pub group_label: Color32,
    pub ruler: Color32,
    pub ruler_margin: Color32,
    pub ruler_tick: Color32,
    pub status_bar: Color32,
    pub selection: Color32,
    /// Find › Reading Highlight.
    pub find_highlight: Color32,
    /// The match the selection is on, among the marked ones: stronger, to tell it apart.
    pub find_current: Color32,
    pub page_shadow: Color32,
    /// Selection-frame handles (pictures, shapes, text boxes) and their shadow.
    pub handle: Color32,
    pub handle_shadow: Color32,
    /// Alignment guides while moving a picture or shape: drawn on the page, so legible on white
    /// paper in both themes.
    pub guide: Color32,
    /// The frame around the equation the caret is in, its grip and its options strip: drawn on
    /// the page, so the same light blue in both themes.
    pub equation_box: Color32,
    /// Crop mode: the crop handles, and the dim over the cropped-away part of a picture.
    pub crop_handle: Color32,
    pub crop_dim: Color32,
    /// Comment and revision balloons in the markup area beside the page (#2045): the card, the
    /// area behind it and its edge. The card holds `text`, so it is dark in the dark theme.
    pub balloon: Color32,
    pub markup_area: Color32,
    pub markup_edge: Color32,
    /// "Resolved" on a balloon: `green` is only 4.2:1 on the light card.
    pub resolved_text: Color32,
    /// One stripe and leader colour per comment author, in turn.
    pub author_colors: [Color32; 5],
    /// The same colours for the leader line across the page: the paper stays white in the dark
    /// theme, so these are the light-theme colours in both.
    pub leader_colors: [Color32; 5],
    pub menu: Color32,
    pub blue: Color32,
    pub red: Color32,
    pub green: Color32,
    pub orange: Color32,
    /// A window's close box while the pointer is over it (the red of a Windows caption button),
    /// while pressed, and the ✕ drawn on it then (#1885).
    pub close_hover: Color32,
    pub close_pressed: Color32,
    pub on_close: Color32,
    /// The keyboard focus ring around a drawn control (#4495): near-black in the light theme and
    /// near-white in the dark one, as the system focus outline is, so it reads on the ribbon and
    /// on hover, pressed and checked fills, and never looks like a checked control's accent.
    pub focus: Color32,
    /// The colour theme's roles, for [`Tokens::band`]; none for Parchment, whose colours are here.
    roles: Option<&'static Roles>,
}

impl Tokens {
    /// The default colour theme's light palette.
    pub fn light() -> Self {
        Tokens::of(ColorTheme::default(), false)
    }

    /// The default colour theme's dark palette.
    pub fn dark() -> Self {
        Tokens::of(ColorTheme::default(), true)
    }

    /// `theme`'s light or dark palette.
    pub fn of(theme: ColorTheme, dark: bool) -> Self {
        match (theme.is_parchment(), dark) {
            (true, false) => Tokens::parchment(),
            (true, true) => Tokens::midnight_sea(),
            _ => Tokens::from_roles(theme.theme().roles(dark), dark),
        }
    }

    /// A palette from a colour theme's roles. What is drawn on the page (guides, handles, find
    /// highlights, author colours) is the same in every theme.
    fn from_roles(r: &'static Roles, dark: bool) -> Self {
        let c = |v: u32| Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8);
        let either = |light: u32, night: u32| c(if dark { night } else { light });
        let accent = c(r.accent);
        Tokens {
            dark,
            title_bar: c(r.band),
            ribbon: c(r.bg),
            tab_strip: c(r.band),
            canvas: c(r.canvas),
            panel: c(r.panel),
            border: c(r.divider),
            border_strong: c(r.border),
            text: c(r.text),
            text_dim: c(r.muted),
            text_disabled: c(r.disabled),
            icon: c(r.text),
            hover: c(r.hover),
            pressed: c(r.pressed),
            checked: c(r.checked),
            accent,
            accent_hover: c(r.accent_hover),
            nav: c(r.band),
            accent_text: c(r.accent_text),
            on_accent: c(r.on_accent),
            input: c(r.field),
            input_border: c(r.field_border),
            group_label: c(r.muted),
            ruler: either(r.field, r.pressed),
            ruler_margin: either(r.pressed, r.panel),
            ruler_tick: c(r.muted),
            status_bar: either(r.panel, r.band),
            selection: Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 0x55),
            page_shadow: Color32::from_black_alpha(if dark { 0x60 } else { 0x30 }),
            balloon: either(r.field, r.panel),
            markup_area: either(r.panel, r.canvas),
            markup_edge: c(r.divider),
            menu: either(r.field, r.panel),
            red: c(r.danger),
            // Lighter than Midnight Sea's: some themes' selected card is lighter.
            resolved_text: either(0x155A37, 0x74D3A0),
            roles: Some(r),
            ..if dark { Tokens::midnight_sea() } else { Tokens::parchment() }
        }
    }

    /// "Parchment" (PIRATE_SPEC.md): parchment panels, ink text, brass accents, and a deep-sea navy
    /// band for the title bar and the ribbon tabs ([`Tokens::band`]).
    fn parchment() -> Self {
        Tokens {
            dark: false,
            title_bar: NAVY,
            ribbon: PARCHMENT,
            tab_strip: NAVY,
            canvas: Color32::from_rgb(0xDD, 0xCB, 0xA3),
            panel: Color32::from_rgb(0xEA, 0xDB, 0xB8),
            border: Color32::from_rgb(0xD4, 0xC0, 0x98),
            border_strong: WOOD,
            text: INK,
            text_dim: Color32::from_rgb(0x5A, 0x45, 0x2C),
            text_disabled: Color32::from_rgb(0xA8, 0x95, 0x74),
            icon: Color32::from_rgb(0x3A, 0x2A, 0x16),
            hover: Color32::from_rgb(0xE4, 0xD2, 0xA8),
            pressed: Color32::from_rgb(0xD8, 0xC0, 0x8E),
            checked: Color32::from_rgb(0xE9, 0xD4, 0x9C),
            accent: APP_COLOR,
            accent_hover: BRASS_BRIGHT,
            nav: NAVY,
            accent_text: APP_INK,
            // Ink on brass: white on #B8860B is only 3.2:1.
            on_accent: INK,
            input: Color32::from_rgb(0xFB, 0xF6, 0xEA),
            input_border: WOOD,
            group_label: Color32::from_rgb(0x6B, 0x52, 0x35),
            ruler: Color32::from_rgb(0xFB, 0xF6, 0xEA),
            ruler_margin: Color32::from_rgb(0xDC, 0xC9, 0xA0),
            ruler_tick: Color32::from_rgb(0x5A, 0x45, 0x2C),
            status_bar: Color32::from_rgb(0xEA, 0xDB, 0xB8),
            // The spec's selection: #C9A227 at 35 %.
            selection: Color32::from_rgba_unmultiplied(0xC9, 0xA2, 0x27, 0x59),
            find_highlight: Color32::from_rgba_unmultiplied(0xFF, 0xE0, 0x3D, 0x90),
            find_current: Color32::from_rgba_unmultiplied(0xFF, 0x8C, 0x00, 0xB0),
            page_shadow: Color32::from_rgba_unmultiplied(0x2B, 0x1D, 0x0E, 0x30),
            handle: Color32::WHITE,
            handle_shadow: Color32::from_rgba_unmultiplied(0, 0, 0, 0x28),
            guide: Color32::from_rgb(0xC0, 0x28, 0x8C),
            equation_box: Color32::from_rgb(0x6E, 0x9B, 0xE6),
            crop_handle: Color32::BLACK,
            crop_dim: Color32::from_rgba_unmultiplied(0x30, 0x30, 0x30, 0xE0),
            balloon: Color32::from_rgb(0xFB, 0xF6, 0xEA),
            markup_area: Color32::from_rgb(0xEF, 0xE3, 0xC6),
            markup_edge: Color32::from_rgb(0xD4, 0xC0, 0x98),
            resolved_text: Color32::from_rgb(0x15, 0x5A, 0x37),
            author_colors: [
                Color32::from_rgb(0x2F, 0x6F, 0xD0),
                Color32::from_rgb(0xB0, 0x3A, 0x2E),
                Color32::from_rgb(0x2E, 0x7D, 0x32),
                Color32::from_rgb(0x8E, 0x44, 0xAD),
                Color32::from_rgb(0xE0, 0x7B, 0x1F),
            ],
            leader_colors: [
                Color32::from_rgb(0x2F, 0x6F, 0xD0),
                Color32::from_rgb(0xB0, 0x3A, 0x2E),
                Color32::from_rgb(0x2E, 0x7D, 0x32),
                Color32::from_rgb(0x8E, 0x44, 0xAD),
                Color32::from_rgb(0xE0, 0x7B, 0x1F),
            ],
            menu: Color32::from_rgb(0xFB, 0xF6, 0xEA),
            blue: Color32::from_rgb(0x1F, 0x5A, 0x7A),
            red: OXBLOOD,
            green: Color32::from_rgb(0x2E, 0x6B, 0x3A),
            orange: Color32::from_rgb(0xB5, 0x65, 0x1D),
            close_hover: Color32::from_rgb(0xC4, 0x2B, 0x1C),
            close_pressed: Color32::from_rgb(0xA6, 0x23, 0x16),
            on_close: Color32::WHITE,
            focus: Color32::from_rgb(0x1A, 0x1A, 0x1A),
            roles: None,
        }
    }

    /// "Midnight Sea" (PIRATE_SPEC.md): dark sea panels, parchment text, bright brass accents.
    fn midnight_sea() -> Self {
        Tokens {
            dark: true,
            title_bar: SEA_RIBBON,
            ribbon: SEA_PANEL,
            tab_strip: SEA_RIBBON,
            canvas: SEA,
            panel: SEA_PANEL,
            border: SEA_BORDER,
            border_strong: Color32::from_rgb(0x55, 0x70, 0x80),
            text: SEA_TEXT,
            text_dim: Color32::from_rgb(0xB9, 0xAE, 0x94),
            text_disabled: Color32::from_rgb(0x5E, 0x6A, 0x70),
            icon: Color32::from_rgb(0xE0, 0xD4, 0xB6),
            hover: Color32::from_rgb(0x21, 0x38, 0x45),
            pressed: Color32::from_rgb(0x2A, 0x45, 0x54),
            checked: Color32::from_rgb(0x3A, 0x34, 0x20),
            accent: BRASS_BRIGHT,
            accent_hover: Color32::from_rgb(0xE6, 0xB8, 0x3A),
            nav: Color32::from_rgb(0x13, 0x30, 0x3F),
            accent_text: Color32::from_rgb(0xE0, 0xB5, 0x3A),
            on_accent: SEA,
            input: Color32::from_rgb(0x0B, 0x16, 0x1D),
            input_border: Color32::from_rgb(0x7E, 0x95, 0xA3),
            group_label: Color32::from_rgb(0xA8, 0x9E, 0x86),
            // The text area is lighter than the margins, as in the light theme (#1148).
            ruler: Color32::from_rgb(0x2A, 0x3F, 0x4C),
            ruler_margin: SEA_PANEL,
            ruler_tick: Color32::from_rgb(0xC8, 0xBC, 0xA0),
            status_bar: SEA_RIBBON,
            selection: Color32::from_rgba_unmultiplied(0xD4, 0xA0, 0x17, 0x55),
            find_highlight: Color32::from_rgba_unmultiplied(0xC8, 0xA8, 0x00, 0x70),
            find_current: Color32::from_rgba_unmultiplied(0xF0, 0x80, 0x00, 0xA0),
            page_shadow: Color32::from_rgba_unmultiplied(0, 0, 0, 0x60),
            handle: Color32::from_rgb(0xF2, 0xF2, 0xF2),
            handle_shadow: Color32::from_rgba_unmultiplied(0, 0, 0, 0x5A),
            guide: Color32::from_rgb(0xE0, 0x4C, 0xB0),
            equation_box: Color32::from_rgb(0x6E, 0x9B, 0xE6),
            crop_handle: Color32::BLACK,
            crop_dim: Color32::from_rgba_unmultiplied(0x30, 0x30, 0x30, 0xE0),
            balloon: Color32::from_rgb(0x1C, 0x30, 0x3B),
            markup_area: SEA,
            markup_edge: SEA_BORDER,
            resolved_text: Color32::from_rgb(0x5B, 0xC0, 0x8A),
            author_colors: [
                Color32::from_rgb(0x7F, 0xA8, 0xF2),
                Color32::from_rgb(0xE5, 0x78, 0x6B),
                Color32::from_rgb(0x6F, 0xBF, 0x73),
                Color32::from_rgb(0xC0, 0x8F, 0xE0),
                Color32::from_rgb(0xF0, 0xA0, 0x50),
            ],
            leader_colors: [
                Color32::from_rgb(0x2F, 0x6F, 0xD0),
                Color32::from_rgb(0xB0, 0x3A, 0x2E),
                Color32::from_rgb(0x2E, 0x7D, 0x32),
                Color32::from_rgb(0x8E, 0x44, 0xAD),
                Color32::from_rgb(0xE0, 0x7B, 0x1F),
            ],
            menu: SEA_PANEL,
            blue: Color32::from_rgb(0x6C, 0x9B, 0xEA),
            red: Color32::from_rgb(0xC0, 0x39, 0x2B),
            green: Color32::from_rgb(0x5B, 0xC0, 0x8A),
            orange: Color32::from_rgb(0xF0, 0xA0, 0x50),
            // A little lighter than the light theme's red, so it reads against the dark window.
            close_hover: Color32::from_rgb(0xD6, 0x3C, 0x2C),
            close_pressed: Color32::from_rgb(0xB3, 0x30, 0x23),
            on_close: Color32::WHITE,
            focus: Color32::from_rgb(0xF2, 0xF2, 0xF2),
            roles: None,
        }
    }

    /// The same palette for chrome drawn on the title bar and the ribbon's tab strip: the navy
    /// band (light) or the darkest sea (dark). Text and icons are parchment there, and the
    /// controls' fills are shades of the band.
    pub fn band(self) -> Self {
        let mut t = self;
        if let Some(r) = t.roles {
            return t.themed_band(r);
        }
        if t.dark {
            t.ribbon = Color32::from_rgb(0x12, 0x21, 0x2B);
            t.input = Color32::from_rgb(0x1A, 0x2D, 0x39);
            t.hover = Color32::from_rgb(0x1A, 0x2A, 0x35);
            t.pressed = Color32::from_rgb(0x22, 0x39, 0x4A);
            t.border = Color32::from_rgb(0x2E, 0x42, 0x50);
        } else {
            t.text = PARCHMENT;
            t.text_dim = Color32::from_rgb(0xC9, 0xBF, 0xA8);
            t.text_disabled = Color32::from_rgb(0x7D, 0x8C, 0x96);
            t.icon = PARCHMENT;
            t.ribbon = Color32::from_rgb(0x17, 0x30, 0x3F);
            t.input = Color32::from_rgb(0x22, 0x44, 0x5A);
            // Darker than the band, so brass and parchment text keep their contrast on them.
            t.hover = Color32::from_rgb(0x12, 0x28, 0x3A);
            t.pressed = Color32::from_rgb(0x0C, 0x1C, 0x28);
            t.checked = Color32::from_rgb(0x10, 0x23, 0x32);
            t.border = Color32::from_rgb(0x4A, 0x6A, 0x80);
            t.border_strong = Color32::from_rgb(0x6F, 0x8D, 0xA0);
            t.input_border = Color32::from_rgb(0x8F, 0xA7, 0xB6);
            t.accent_text = BRASS_BRIGHT;
            // The near-black ring vanishes on the navy band: near-white there, as the text is.
            t.focus = Color32::from_rgb(0xF2, 0xF2, 0xF2);
        }
        t
    }

    /// [`Tokens::band`] for a theme with roles.
    fn themed_band(self, r: &Roles) -> Self {
        let c = |v: u32| Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8);
        let (band, muted) = (c(r.band), c(r.band_muted));
        Tokens {
            text: c(r.band_text),
            text_dim: muted,
            text_disabled: band.lerp_to_gamma(muted, 0.6),
            icon: c(r.band_text),
            ribbon: c(r.band_hover),
            input: c(r.band_hover),
            hover: c(r.band_hover),
            pressed: c(r.band_pressed),
            checked: c(r.band_pressed),
            border: band.lerp_to_gamma(muted, 0.35),
            border_strong: band.lerp_to_gamma(muted, 0.55),
            input_border: band.lerp_to_gamma(muted, 0.8),
            accent_text: c(r.band_accent),
            // The light theme's near-black ring vanishes on the band: near-white there, as the text is.
            focus: Color32::from_rgb(0xF2, 0xF2, 0xF2),
            ..self
        }
    }

    /// The palette for the current theme, or its [`Tokens::band`] variant while the title bar or
    /// the tab strip is being drawn ([`on_band`]).
    pub fn get(ctx: &egui::Context) -> Tokens {
        let t = Tokens::of(installed_theme(ctx), ctx.global_style().visuals.dark_mode);
        if BAND.with(std::cell::Cell::get) > 0 { t.band() } else { t }
    }
}

/// Where the installed colour theme is kept in the egui context, for [`Tokens::get`].
fn color_theme_id() -> egui::Id {
    egui::Id::unique("wordcraft_color_theme")
}

/// The colour theme [`apply_theme`] installed last.
pub fn installed_theme(ctx: &egui::Context) -> ColorTheme {
    ctx.data(|d| d.get_temp(color_theme_id())).unwrap_or_default()
}

/// A menu row for a colour theme: a swatch of its band, background and accent, and its name. The
/// name is a proper noun, so it isn't translated.
pub fn color_theme_row(ui: &mut egui::Ui, theme: ColorTheme, chosen: bool) -> egui::Response {
    let of = Tokens::of(theme, ui.visuals().dark_mode);
    let edge = Tokens::get(ui.ctx()).border_strong;
    // Room for the swatch before the name.
    let button = egui::Button::selectable(chosen, format!("          {}", theme.name)).min_size(egui::vec2(200.0, 0.0));
    let resp = ui.add(button);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, chosen, theme.name));
    let swatch = Rect::from_min_size(egui::pos2(resp.rect.left() + 8.0, resp.rect.center().y - 6.0), egui::vec2(26.0, 12.0));
    let third = |i: f32| Rect::from_min_size(swatch.min + egui::vec2(swatch.width() * i / 3.0, 0.0), egui::vec2(swatch.width() / 3.0, 12.0));
    for (i, fill) in [(0.0, of.title_bar), (1.0, of.panel), (2.0, of.accent)] {
        ui.painter().rect_filled(third(i), 0.0, fill);
    }
    ui.painter().rect_stroke(swatch, 0.0, Stroke::new(1.0, edge), egui::StrokeKind::Outside);
    resp.on_hover_text(theme.about)
}

thread_local! {
    /// How many [`on_band`] guards are alive on this thread.
    static BAND: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// While the returned guard lives, [`Tokens::get`] gives the band palette: for drawing the title
/// bar and the ribbon's tab strip, which sit on the navy band.
#[must_use]
pub fn on_band() -> BandGuard {
    let before = BAND.with(|b| b.replace(b.get().saturating_add(1)));
    BandGuard(before)
}

/// Run `f` with the ordinary palette: for menus and popups opened from the band, which are drawn
/// on the menu colour.
pub fn off_band<R>(f: impl FnOnce() -> R) -> R {
    let before = BAND.with(|b| b.replace(0));
    let r = f();
    BAND.with(|b| b.set(before));
    r
}

/// Restores the band depth when dropped ([`on_band`]).
pub struct BandGuard(u32);

impl Drop for BandGuard {
    fn drop(&mut self) {
        BAND.with(|b| b.set(self.0));
    }
}

/// Install the UI fonts (Inter, JetBrains Mono) and the craft-fonts CJK interface faces if built
/// in, Japanese first.
pub fn install_fonts(ctx: &egui::Context) {
    install_fonts_for(ctx, false);
}

/// [`install_fonts`] with the Chinese or Japanese CJK fallback order. The new fonts apply from the
/// next frame.
pub fn install_fonts_for(ctx: &egui::Context, prefer_hans: bool) {
    install_fonts_with(ctx, prefer_hans, false);
}

/// [`install_fonts_for`] with the CJK fallback order for a Korean interface.
pub fn install_fonts_language(ctx: &egui::Context, prefer_hans: bool, prefer_korean: bool) {
    install_fonts_language_with(ctx, prefer_hans, prefer_korean, false, false);
}

/// [`install_fonts_for`], also adding an installed CJK font after the embedded faces when
/// `system_cjk` is set and the embedded faces leave CJK characters of the interface text without
/// a glyph (#241, #486). Reading that font is a large file read, so callers ask for it only when
/// CJK text is on screen: a CJK interface language, or the language names in Options.
pub fn install_fonts_with(ctx: &egui::Context, prefer_hans: bool, system_cjk: bool) {
    install_fonts_extra(ctx, prefer_hans, system_cjk, &[]);
}

/// [`install_fonts_with`] with the CJK font order selected for the interface language.
pub fn install_fonts_language_with(ctx: &egui::Context, prefer_hans: bool, prefer_korean: bool, prefer_hant: bool, system_cjk: bool) {
    install_fonts_language_extra(ctx, prefer_hans, prefer_korean, prefer_hant, system_cjk, &[]);
}

/// [`install_fonts_with`], also adding document-font `faces` as last-resort fallbacks (#565): the
/// faces that cover text the interface fonts cannot draw (an input method's composition, or a
/// file name in the window caption).
pub fn install_fonts_extra(ctx: &egui::Context, prefer_hans: bool, system_cjk: bool, faces: &[Arc<wordcraft_fonts::FontFace>]) {
    install_fonts_language_extra(ctx, prefer_hans, false, false, system_cjk, faces);
}

/// [`install_fonts_extra`] with the CJK font order selected for the interface language.
pub fn install_fonts_language_extra(
    ctx: &egui::Context,
    prefer_hans: bool,
    prefer_korean: bool,
    prefer_hant: bool,
    system_cjk: bool,
    faces: &[Arc<wordcraft_fonts::FontFace>],
) {
    install_fonts_language_arabic(ctx, prefer_hans, prefer_korean, prefer_hant, system_cjk, false, faces);
}

/// [`install_fonts_language_extra`], also adding an installed Arabic font when `system_arabic` is
/// set and no embedded face has Arabic letters. Asked for by an Arabic interface only, apart from
/// the installed CJK font: reading either is a font file read the other languages never need.
pub fn install_fonts_language_arabic(
    ctx: &egui::Context,
    prefer_hans: bool,
    prefer_korean: bool,
    prefer_hant: bool,
    system_cjk: bool,
    system_arabic: bool,
    faces: &[Arc<wordcraft_fonts::FontFace>],
) {
    let mut fonts = font_definitions_language_arabic(prefer_hans, prefer_korean, prefer_hant, system_cjk, system_arabic);
    add_fallback_faces(&mut fonts, faces);
    ctx.set_fonts(fonts);
}

/// The font family window `window`'s input method composition is drawn in: the document's face
/// at the caret, then the interface fonts for what it lacks. The fonts are the app's, one set for
/// every window, so each window has a family of its own, bound to its own document's face.
pub fn composition_family(window: u64) -> FontFamily {
    FontFamily::Name(format!("composition {window}").into())
}

/// Bind window `window`'s [`composition_family`] to `face` followed by the interface fonts, so a
/// composition looks like the text around it, as in Word. A face larger than the composition
/// borrows (see [`faces_for_preedit`]) is left out: the interface fonts draw the composition then.
pub fn set_composition_face(fonts: &mut FontDefinitions, window: u64, face: Option<wordcraft_fonts::FaceRef>) {
    let mut family = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    if let Some(f) = face.filter(|f| f.data().len() <= 16 << 20) {
        let f = f.get();
        let name = format!("composition {} {} {}", f.family, f.style, f.id());
        let mut data = FontData::from_static(f.data());
        data.index = f.index();
        fonts.font_data.insert(name.clone(), Arc::new(data));
        family.insert(0, name);
    }
    fonts.families.insert(composition_family(window), family);
}

/// Add `faces` after every other font of the interface families. A name already in a family is not
/// added again, so calling this twice with the same faces is harmless.
pub fn add_fallback_faces(fonts: &mut FontDefinitions, faces: &[Arc<wordcraft_fonts::FontFace>]) {
    for f in faces {
        let name = format!("fallback {} {} {}", f.family, f.style, f.id());
        let mut data = FontData::from_owned(f.data().to_vec());
        data.index = f.index();
        fonts.font_data.insert(name.clone(), Arc::new(data));
        for fam in [FontFamily::Proportional, FontFamily::Name("medium".into()), FontFamily::Name("semibold".into())] {
            if let Some(v) = fonts.families.get_mut(&fam)
                && !v.contains(&name)
            {
                v.push(name.clone());
            }
        }
    }
}

/// A character the window caption can already draw without a document fallback: the Latin range
/// the interface faces cover, or CJK, which uses the CJK UI font ([`install_fonts_with`]) rather
/// than a document face. System CJK collections are larger than [`faces_for_preedit`] will load.
pub fn caption_char_covered(c: char) -> bool {
    (c as u32) < 0x250 || wordcraft_fonts::is_cjk(c)
}

/// Document faces needed to draw `text` (the input method's composition, or a file name in the
/// window caption), one for each character the interface fonts cannot draw, skipping faces in
/// `have` (#565). Characters of the embedded interface fonts are not looked up; very large faces
/// (system CJK collections) are left to the CJK fallback.
pub fn faces_for_preedit(
    text: &str,
    have: &[Arc<wordcraft_fonts::FontFace>],
    covered: impl Fn(char) -> bool,
    lookup: impl Fn(char) -> Option<Arc<wordcraft_fonts::FontFace>>,
) -> Vec<Arc<wordcraft_fonts::FontFace>> {
    let mut out: Vec<Arc<wordcraft_fonts::FontFace>> = Vec::new();
    for c in text.chars().filter(|c| !c.is_ascii() && !c.is_whitespace() && !covered(*c)) {
        if have.iter().chain(&out).any(|f| f.covers(c)) {
            continue;
        }
        if let Some(f) = lookup(c).filter(|f| f.data().len() <= 16 << 20 && !have.iter().chain(&out).any(|h| h.id() == f.id())) {
            out.push(f);
        }
    }
    out
}

/// The interface fonts; see [`install_fonts_with`].
pub fn font_definitions(prefer_hans: bool, system_cjk: bool) -> FontDefinitions {
    font_definitions_language(prefer_hans, false, false, system_cjk)
}

/// The interface fonts, ordered for the preferred CJK writing system.
pub fn font_definitions_language(prefer_hans: bool, prefer_korean: bool, prefer_hant: bool, system_cjk: bool) -> FontDefinitions {
    font_definitions_language_arabic(prefer_hans, prefer_korean, prefer_hant, system_cjk, false)
}

/// [`font_definitions_language`], also with an installed Arabic font when `system_arabic` is set
/// and the build embeds none.
pub fn font_definitions_language_arabic(
    prefer_hans: bool,
    prefer_korean: bool,
    prefer_hant: bool,
    system_cjk: bool,
    system_arabic: bool,
) -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let add = |fonts: &mut FontDefinitions, name: &str, bytes: &'static [u8]| {
        fonts.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
    };
    add(&mut fonts, "Inter", include_bytes!("../../../assets/fonts/Inter-Regular.ttf"));
    add(&mut fonts, "InterMedium", include_bytes!("../../../assets/fonts/Inter-Medium.ttf"));
    add(&mut fonts, "InterSemiBold", include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf"));
    add(&mut fonts, "SourceSans", include_bytes!("../../../assets/fonts/SourceSans3-Regular.ttf"));
    add(&mut fonts, "Mono", include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf"));
    if let Some(prop) = fonts.families.get_mut(&FontFamily::Proportional) {
        prop.insert(0, "Inter".into());
        prop.push("SourceSans".into());
    }
    if let Some(m) = fonts.families.get_mut(&FontFamily::Monospace) {
        m.insert(0, "Mono".into());
    }
    fonts.families.insert(FontFamily::Name("medium".into()), vec!["InterMedium".into(), "Inter".into(), "SourceSans".into()]);
    fonts.families.insert(FontFamily::Name("semibold".into()), vec!["InterSemiBold".into(), "Inter".into(), "SourceSans".into()]);
    let add_cjk = |fonts: &mut FontDefinitions, name: String, data: FontData| {
        fonts.font_data.insert(name.clone(), Arc::new(data));
        for fam in [FontFamily::Proportional, FontFamily::Name("medium".into()), FontFamily::Name("semibold".into())] {
            if let Some(v) = fonts.families.get_mut(&fam) {
                v.push(name.clone());
            }
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    if prefer_hant
        && system_cjk
        && let Some(f) = system_hant_font()
    {
        let mut data = FontData::from_static(&f.bytes);
        data.index = f.index;
        add_cjk(&mut fonts, format!("system hant {}", f.family), data);
    }
    #[cfg(target_arch = "wasm32")]
    let _ = prefer_hant;
    let cjk = wordcraft_fonts::ui_cjk_fonts_for(prefer_hans, prefer_korean);
    for f in &cjk {
        // The same static bytes the document fonts use: one copy in the binary.
        add_cjk(&mut fonts, format!("{} {}", f.family, f.style), FontData::from_static(f.bytes));
    }
    // Georgian has no glyphs in Inter, Source Sans or the CJK faces: the craft-fonts Geor face.
    for f in wordcraft_fonts::georgian_fonts() {
        add_cjk(&mut fonts, format!("{} {}", f.family, f.style), FontData::from_static(f.bytes));
    }
    // The embedded faces leave interface characters without a glyph (a build without craft-fonts,
    // without its Chinese face, #241, or with faces lacking catalog characters, #486): an
    // installed CJK font after them, so the menus don't show boxes or `?`.
    #[cfg(not(target_arch = "wasm32"))]
    if system_cjk && let Some(f) = system_cjk_font(prefer_hans, prefer_korean) {
        let mut data = FontData::from_static(&f.bytes);
        data.index = f.index;
        add_cjk(&mut fonts, format!("system {}", f.family), data);
    }
    #[cfg(target_arch = "wasm32")]
    let _ = system_cjk;
    // Arabic-script faces last: the Arabic interface, its name in the language list, Arabic file
    // names. Without an embedded one (a build without craft-fonts), an installed font, read when
    // `system_arabic` is set: for an Arabic interface.
    let arabic = wordcraft_fonts::ui_arabic_fonts();
    for f in &arabic {
        add_cjk(&mut fonts, format!("{} {}", f.family, f.style), FontData::from_static(f.bytes));
    }
    #[cfg(not(target_arch = "wasm32"))]
    if system_arabic
        && arabic.is_empty()
        && let Some(f) = system_arabic_font()
    {
        let mut data = FontData::from_static(&f.bytes);
        data.index = f.index;
        add_cjk(&mut fonts, format!("system {}", f.family), data);
    }
    // Symbols and emoji fall back to egui's defaults (kept in the families).
    fonts
}

/// The installed Arabic interface font, read once.
#[cfg(not(target_arch = "wasm32"))]
fn system_arabic_font() -> Option<&'static wordcraft_fonts::SystemUiFont> {
    static ARABIC: std::sync::OnceLock<Option<wordcraft_fonts::SystemUiFont>> = std::sync::OnceLock::new();
    ARABIC.get_or_init(wordcraft_fonts::system_arabic_ui_font).as_ref()
}

/// The installed CJK interface font for a Chinese (`hans`) or other interface, chosen once:
/// `None` when the embedded faces already cover the interface text
/// ([`cjk_font_text`](crate::i18n::Lang::cjk_font_text)). The font is picked for the catalogs'
/// missing characters, or for the language names when only those are missing; see
/// [`system_cjk_needed`].
#[cfg(not(target_arch = "wasm32"))]
fn system_cjk_font(hans: bool, korean: bool) -> Option<&'static wordcraft_fonts::SystemUiFont> {
    static ZH: std::sync::OnceLock<Option<wordcraft_fonts::SystemUiFont>> = std::sync::OnceLock::new();
    static OTHER: std::sync::OnceLock<Option<wordcraft_fonts::SystemUiFont>> = std::sync::OnceLock::new();
    static KO: std::sync::OnceLock<Option<wordcraft_fonts::SystemUiFont>> = std::sync::OnceLock::new();
    (if hans {
        &ZH
    } else if korean {
        &KO
    } else {
        &OTHER
    })
    .get_or_init(|| {
        let embedded = wordcraft_fonts::ui_cjk_fonts_for(hans, korean);
        let (catalogs, names) = crate::i18n::Lang::cjk_font_text_for(hans, korean);
        let needed = system_cjk_needed(&catalogs, &names, &embedded)?;
        log::debug!("interface: {} CJK characters lack an embedded glyph", needed.len());
        let found = wordcraft_fonts::system_cjk_ui_font_for(hans, korean, &needed);
        if found.is_none() && needed.is_empty() && !hans && !korean {
            // No Japanese or Chinese font installed: a Korean one (NanumGothic alone on Linux)
            // still draws Korean document text.
            return wordcraft_fonts::system_cjk_ui_font_for(false, true, &needed);
        }
        found
    })
    .as_ref()
}

/// The CJK characters an installed interface font is picked for: those of the catalogs, or of
/// the language names, that the embedded faces lack. `None` when the embedded faces draw them all.
///
/// The interface asks for this font only when CJK is on screen: the interface language, or CJK
/// document text drawn as interface text (an input method's composition, a file name in the
/// caption). A build with neither craft-i18n's CJK catalogs nor craft-fonts' CJK faces has no CJK
/// text of its own to measure, and that text drew as boxes. It gets the font picked for the
/// language's own characters (an empty list: [`wordcraft_fonts::system_cjk_ui_font_for`] probes
/// one, `の` for a Japanese or other interface), or failing that a Korean font.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn system_cjk_needed(catalogs: &[&str], names: &str, embedded: &[&wordcraft_fonts::CraftFont]) -> Option<Vec<char>> {
    let needed = wordcraft_fonts::ui_uncovered_cjk(catalogs, embedded);
    if !needed.is_empty() {
        return Some(needed);
    }
    let needed = wordcraft_fonts::ui_uncovered_cjk(&[names], embedded);
    if !needed.is_empty() {
        return Some(needed);
    }
    embedded.is_empty().then(Vec::new)
}

#[cfg(not(target_arch = "wasm32"))]
fn system_hant_font() -> Option<&'static wordcraft_fonts::SystemUiFont> {
    static HANT: std::sync::OnceLock<Option<wordcraft_fonts::SystemUiFont>> = std::sync::OnceLock::new();
    HANT.get_or_init(|| {
        let f = wordcraft_fonts::system_hant_ui_font(&crate::i18n::Lang::hant_font_chars());
        log::debug!("interface: Traditional Chinese font {:?}", f.as_ref().map(|f| &f.family));
        f
    })
    .as_ref()
}

pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("medium".into()))
}
pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}
pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

/// A UI type rung: size, weight pairing, and size-specific letter-spacing (large text is
/// tightened, small text opened). Use these instead of raw `regular(size)`/`semibold(size)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TypeRung {
    /// Tab strip, title bar, centred window title.
    Chrome,
    /// Ribbon buttons, menus, dialogs.
    Control,
    /// Group labels, status bar, tooltips.
    Caption,
}

impl TypeRung {
    /// Font size in points.
    pub fn size(self) -> f32 {
        match self {
            TypeRung::Chrome => 12.5,
            TypeRung::Control => 11.5,
            TypeRung::Caption => 11.0,
        }
    }
    /// Extra letter-spacing in points (em-relative, so it scales with the size).
    pub fn tracking(self) -> f32 {
        match self {
            TypeRung::Chrome => -0.012 * self.size(),
            TypeRung::Control => 0.0,
            TypeRung::Caption => 0.018 * self.size(),
        }
    }
    /// Line height in points; tighter leading as the text grows.
    pub fn line_height(self) -> f32 {
        match self {
            TypeRung::Chrome => 1.25 * self.size(),
            TypeRung::Control => 1.42 * self.size(),
            TypeRung::Caption => 1.5 * self.size(),
        }
    }

    pub fn regular(self) -> FontId {
        regular(self.size())
    }
    pub fn medium(self) -> FontId {
        medium(self.size())
    }
    pub fn semibold(self) -> FontId {
        semibold(self.size())
    }
}

/// Width in points of one line of `tracking`-spaced text. `layout_no_wrap` ignores
/// letter-spacing, so non-zero tracking goes through an explicit `LayoutJob`.
pub fn text_width(painter: &egui::Painter, text: &str, font: &FontId, tracking: f32, color: Color32) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    if tracking.abs() <= 1e-6 {
        return painter.layout_no_wrap(text.to_string(), font.clone(), color).size().x;
    }
    painter.layout_job(tracked_job(text, font, tracking, color)).size().x
}

/// The text as it fits in `width` (points), drawn on one line with `font` and `tracking`.
///
/// - Text that already fits is returned as it is.
/// - Otherwise: the longest beginning that still fits with `…` after it, so the reader still sees
///   what the message is about (#2402). It is found by halving, in about log2(n) layouts, so it is
///   exact however uneven the letters are.
/// - When only `…` fits the result is `…`. When not even that fits, when the text is empty, or
///   when `width` is not a positive number, it is empty.
pub fn fit_text(painter: &egui::Painter, text: &str, font: &FontId, tracking: f32, color: Color32, width: f32) -> String {
    if text.is_empty() || width <= 0.0 {
        return String::new();
    }
    if text_width(painter, text, font, tracking, color) <= width {
        return text.to_string();
    }
    // The longest beginning that still fits with the ellipsis after it. A longer beginning is never
    // narrower, so halving finds it in about log2(n) layouts, however uneven the letters are.
    let chars: Vec<char> = text.chars().collect();
    let with_ellipsis = |n: usize| format!("{}…", chars.iter().take(n).collect::<String>());
    let (mut fits, mut too_long) = (0, chars.len());
    while fits < too_long {
        let mid = (fits + too_long).div_ceil(2);
        if text_width(painter, &with_ellipsis(mid), font, tracking, color) <= width {
            fits = mid;
        } else {
            too_long = mid.saturating_sub(1);
        }
    }
    if fits == 0 {
        // Only the ellipsis is left: it stands for the whole text when it fits.
        return if text_width(painter, "…", font, tracking, color) <= width { "…".to_string() } else { String::new() };
    }
    with_ellipsis(fits)
}

/// Paint one line of tracked text with the given anchor and return its rect.
pub fn paint_text(painter: &egui::Painter, pos: egui::Pos2, anchor: Align2, text: &str, font: &FontId, tracking: f32, color: Color32) -> Rect {
    if tracking.abs() <= 1e-6 {
        return painter.text(pos, anchor, text.to_string(), font.clone(), color);
    }
    let galley = painter.layout_job(tracked_job(text, font, tracking, color));
    let rect = anchor.anchor_size(pos, galley.size());
    painter.galley(rect.min, galley, color);
    rect
}

/// A single-section, no-wrap `LayoutJob` carrying `tracking` (egui 0.36 has no `default_format`).
fn tracked_job(text: &str, font: &FontId, tracking: f32, color: Color32) -> egui::text::LayoutJob {
    let format = egui::text::TextFormat { font_id: font.clone(), extra_letter_spacing: tracking, line_height: None, color, ..Default::default() };
    egui::text::LayoutJob::single_section(text.to_string(), format)
}

/// Apply the interface theme setting to egui. Both palettes go in, our light one as egui's light
/// style and our dark one as its dark style, and egui picks between them each frame: `System`
/// leaves egui's theme preference on `System`, so it follows the OS appearance it reports (light
/// when the OS reports none, like [`Appearance::is_dark`]) and the native window keeps its own
/// appearance; a manual Light or Dark pins egui (and the window decorations) to that theme.
/// Setting a concrete theme for `System` would pin the native window too, and macOS then stops
/// reporting appearance changes (#311).
pub fn apply(ctx: &egui::Context, appearance: Appearance) {
    apply_theme(ctx, ColorTheme::default(), appearance);
}

/// [`apply`] with a colour theme other than the default.
pub fn apply_theme(ctx: &egui::Context, theme: ColorTheme, appearance: Appearance) {
    ctx.data_mut(|d| d.insert_temp(color_theme_id(), theme));
    ctx.set_visuals_of(egui::Theme::Light, visuals(&Tokens::of(theme, false)));
    ctx.set_visuals_of(egui::Theme::Dark, visuals(&Tokens::of(theme, true)));
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = egui::vec2(6.0, 4.0);
        s.spacing.button_padding = egui::vec2(8.0, 3.0);
        s.spacing.interact_size = egui::vec2(24.0, 22.0);
        s.spacing.menu_margin = egui::Margin::same(6);
        s.text_styles.insert(egui::TextStyle::Body, regular(12.5));
        s.text_styles.insert(egui::TextStyle::Button, regular(12.5));
        s.text_styles.insert(egui::TextStyle::Small, regular(10.5));
        s.text_styles.insert(egui::TextStyle::Heading, semibold(17.0));
        s.interaction.tooltip_delay = 0.45;
    });
    ctx.options_mut(|o| {
        o.fallback_theme = egui::Theme::Light;
        o.theme_preference = appearance.preference();
    });
}

/// Turn egui's own animations on or off: hover and press fades, menus, tooltips and windows fading
/// in, sections sliding open, and the glide when a scroll area brings the caret or a list item
/// into view. Off, each of them happens at once.
pub fn apply_animations(ctx: &egui::Context, on: bool) {
    let defaults = egui::Style::default();
    ctx.all_styles_mut(|s| {
        s.animation_time = if on { defaults.animation_time } else { 0.0 };
        s.scroll_animation = if on { defaults.scroll_animation } else { egui::style::ScrollAnimation::none() };
    });
}

/// Coverage exponent for light-on-dark interface text on Linux and the BSDs (see [`visuals`]).
const DARK_TEXT_GAMMA: f32 = 0.8;

/// egui's visuals for one of our palettes.
fn visuals(t: &Tokens) -> Visuals {
    let mut v = if t.dark { Visuals::dark() } else { Visuals::light() };
    // Light text on a dark background, on Linux and the BSDs: egui's dark default thickens every
    // glyph edge, about a fifth more ink than FreeType gives it in Firefox and the other apps
    // there, so the interface looked semi-bold. Plain coverage (Firefox's weight) left the thin
    // light strokes on the darkest strips (the tab row) looking soft; a light boost, about 7 %
    // more ink, was chosen side by side on a 145 % desktop.
    if t.dark && cfg!(all(unix, not(target_os = "macos"))) {
        v.text_options.color_transfer_function = egui::epaint::FontColorTransferFunction::Gamma(DARK_TEXT_GAMMA);
    }
    v.panel_fill = t.ribbon;
    v.window_fill = t.menu;
    v.extreme_bg_color = t.input;
    v.faint_bg_color = t.panel;
    v.window_stroke = Stroke::new(1.0, t.border_strong);
    v.window_corner_radius = CornerRadius::same(8);
    v.menu_corner_radius = CornerRadius::same(6);
    v.selection.bg_fill = t.selection;
    v.selection.stroke = Stroke::new(1.0, t.accent);
    v.hyperlink_color = t.accent_text;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, t.border);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, t.text);
    v.widgets.inactive.bg_fill = t.input;
    v.widgets.inactive.weak_bg_fill = t.input;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, t.input_border);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, t.text);
    v.widgets.inactive.corner_radius = CornerRadius::same(4);
    v.widgets.hovered.bg_fill = t.hover;
    v.widgets.hovered.weak_bg_fill = t.hover;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, t.border_strong);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, t.text);
    v.widgets.hovered.corner_radius = CornerRadius::same(4);
    v.widgets.active.bg_fill = t.pressed;
    v.widgets.active.weak_bg_fill = t.pressed;
    v.widgets.active.fg_stroke = Stroke::new(1.0, t.text);
    v.widgets.active.corner_radius = CornerRadius::same(4);
    v.widgets.open.bg_fill = t.pressed;
    v.widgets.open.weak_bg_fill = t.pressed;
    v.popup_shadow = egui::Shadow { offset: [0, 4], blur: 16, spread: 0, color: Color32::from_black_alpha(if t.dark { 120 } else { 40 }) };
    v.window_shadow = egui::Shadow { offset: [0, 8], blur: 28, spread: 0, color: Color32::from_black_alpha(if t.dark { 140 } else { 50 }) };
    v
}

pub fn c32(c: wordcraft_doc::Rgb) -> Color32 {
    Color32::from_rgb(c.0, c.1, c.2)
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use std::collections::BTreeSet;

    use super::{Animations, Appearance};

    /// Every colour theme, light and dark.
    fn every_palette() -> impl Iterator<Item = super::Tokens> {
        super::ColorTheme::all().flat_map(|t| [super::Tokens::of(t, false), super::Tokens::of(t, true)])
    }

    /// Ink of a line of interface text at 1.45x (a 145 % desktop) in `appearance`, drawn in the
    /// palette's text colour extremes (black on white, white on black) so the two compare.
    #[cfg(all(unix, not(target_os = "macos")))]
    fn interface_text_ink(appearance: super::Appearance) -> u64 {
        let dark = matches!(appearance, super::Appearance::Dark);
        let (fg, bg) = if dark { (egui::Color32::WHITE, egui::Color32::BLACK) } else { (egui::Color32::BLACK, egui::Color32::WHITE) };
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(560.0, 40.0)).with_pixels_per_point(1.45).wgpu().build_ui_state(
            move |ui, set: &mut bool| {
                if !*set {
                    super::apply(ui.ctx(), appearance);
                    ui.ctx().set_fonts(super::font_definitions(false, false));
                    *set = true;
                }
                egui::Frame::new().fill(bg).inner_margin(8.0).show(ui, |ui| {
                    ui.label(egui::RichText::new("Every Thursday evening the old print shop").font(egui::FontId::proportional(12.5)).color(fg));
                });
            },
            false,
        );
        h.run();
        let img = h.render().unwrap();
        // Ink: how far each pixel, laid over the background (the window outside the frame is
        // transparent), is from the background.
        let back = u64::from(bg.r());
        img.pixels()
            .map(|p| {
                let (v, a) = (u64::from(p.0[0]), u64::from(p.0[3]));
                let shown = (v * a + back * (255 - a)) / 255;
                shown.abs_diff(back)
            })
            .sum()
    }

    #[test]
    #[cfg(all(unix, not(target_os = "macos")))]
    fn dark_interface_text_is_only_a_little_heavier_than_light_interface_text() {
        // egui's dark default added about a fifth more ink than FreeType gives the same text in
        // Firefox on Linux (semi-bold); plain coverage, Firefox's weight, looked soft on the dark
        // tab row. The light boost chosen side by side adds about 7 %.
        let (light, dark) = (interface_text_ink(super::Appearance::Light), interface_text_ink(super::Appearance::Dark));
        assert!(light > 0);
        let ratio = dark as f64 / light as f64;
        assert!((1.03..1.12).contains(&ratio), "light {light}, dark {dark}: {ratio:.3}");
    }

    /// WCAG contrast ratio between two opaque colours.
    pub(super) fn contrast(a: egui::Color32, b: egui::Color32) -> f32 {
        let lum = |c: egui::Color32| {
            let ch = |v: u8| {
                let v = f32::from(v) / 255.0;
                if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * ch(c.r()) + 0.7152 * ch(c.g()) + 0.0722 * ch(c.b())
        };
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    /// #1885: the ✕ on a window's close box reads on its hover and pressed reds in both themes.
    #[test]
    fn close_box_glyph_reads_on_its_reds() {
        for t in every_palette() {
            for (name, bg) in [("close_hover", t.close_hover), ("close_pressed", t.close_pressed)] {
                let r = contrast(t.on_close, bg);
                assert!(r >= 4.5, "dark={}: on_close on {name} is {r:.2}:1", t.dark);
            }
        }
    }

    /// #655: text and knobs on filled accent controls (Share, avatar, AutoSave, keytips) reach 4.5:1
    /// on the accent and on its hover shade, in both themes.
    #[test]
    fn on_accent_reads_on_the_accent() {
        for t in every_palette() {
            for (name, bg) in [("accent", t.accent), ("hover", t.accent_hover), ("band accent", t.band().accent)] {
                let r = contrast(t.on_accent, bg);
                assert!(r >= 4.5, "dark={}: on_accent on {name} is {r:.2}:1", t.dark);
            }
        }
    }

    /// The pirate palettes keep PIRATE_SPEC.md's colours, shared by every Jolly Roger Office app.
    #[test]
    fn palettes_use_the_spec_colours() {
        use egui::Color32 as C;
        let l = super::Tokens::parchment();
        assert_eq!(l.ribbon, C::from_rgb(0xF4, 0xE9, 0xD0), "parchment");
        assert_eq!(l.panel, C::from_rgb(0xEA, 0xDB, 0xB8));
        assert_eq!(l.title_bar, C::from_rgb(0x1F, 0x3A, 0x4D), "deep sea navy band");
        assert_eq!(l.accent, C::from_rgb(0xB8, 0x86, 0x0B), "brass");
        assert_eq!(l.accent_hover, C::from_rgb(0xD4, 0xA0, 0x17));
        assert_eq!(l.red, C::from_rgb(0x8B, 0x1E, 0x1E), "oxblood");
        assert_eq!(l.text, C::from_rgb(0x2B, 0x1D, 0x0E), "ink");
        assert_eq!(l.border_strong, C::from_rgb(0x8C, 0x6D, 0x46), "weathered wood");
        assert_eq!(l.selection, C::from_rgba_unmultiplied(0xC9, 0xA2, 0x27, 0x59), "#C9A227 at 35 %");
        assert_eq!(l.band().text, C::from_rgb(0xF4, 0xE9, 0xD0), "ribbon text");
        let d = super::Tokens::midnight_sea();
        assert_eq!(d.canvas, C::from_rgb(0x0F, 0x1B, 0x24));
        assert_eq!(d.panel, C::from_rgb(0x16, 0x26, 0x2F));
        assert_eq!(d.title_bar, C::from_rgb(0x0A, 0x14, 0x1B));
        assert_eq!(d.text, C::from_rgb(0xE8, 0xDC, 0xC0));
        assert_eq!(d.accent, C::from_rgb(0xD4, 0xA0, 0x17));
        assert_eq!(d.red, C::from_rgb(0xC0, 0x39, 0x2B));
        assert_eq!(d.border, C::from_rgb(0x3A, 0x4F, 0x5C));
    }

    /// Body text, dim text, group labels and brass text reach 4.5:1 on every surface they sit
    /// on, in both palettes and on the band.
    #[test]
    fn pirate_text_is_readable() {
        for t in every_palette() {
            for (bg_name, bg) in
                [("ribbon", t.ribbon), ("panel", t.panel), ("menu", t.menu), ("input", t.input), ("status bar", t.status_bar), ("canvas", t.canvas)]
            {
                for (fg_name, fg) in [("text", t.text), ("dim text", t.text_dim), ("accent text", t.accent_text)] {
                    let r = contrast(fg, bg);
                    assert!(r >= 4.5, "dark={}: {fg_name} on {bg_name} is {r:.2}:1", t.dark);
                }
            }
            let r = contrast(t.group_label, t.ribbon);
            assert!(r >= 4.5, "dark={}: group labels on the ribbon are {r:.2}:1", t.dark);
            let b = t.band();
            for (bg_name, bg) in [("title bar", b.title_bar), ("tab strip", b.tab_strip), ("hovered tab", b.hover), ("search field", b.ribbon)] {
                for (fg_name, fg) in [("text", b.text), ("dim text", b.text_dim), ("active tab", b.accent_text)] {
                    let r = contrast(fg, bg);
                    assert!(r >= 4.5, "dark={}: band {fg_name} on {bg_name} is {r:.2}:1", t.dark);
                }
            }
        }
    }

    /// Menus opened from the band are drawn with the ordinary palette; the band ends with its guard.
    #[test]
    fn band_palette_is_scoped() {
        let ctx = egui::Context::default();
        let plain = super::Tokens::get(&ctx).ribbon;
        {
            let _band = super::on_band();
            assert_ne!(super::Tokens::get(&ctx).ribbon, plain, "the band has its own field colour");
            assert_eq!(super::off_band(|| super::Tokens::get(&ctx).ribbon), plain, "menus off the band");
            assert_ne!(super::Tokens::get(&ctx).ribbon, plain, "back on the band after the menu");
        }
        assert_eq!(super::Tokens::get(&ctx).ribbon, plain, "the guard ends the band");
    }

    /// White text and icons on the File page's side bar reach 4.5:1 in both themes.
    #[test]
    fn the_file_sidebar_reads_in_both_themes() {
        for t in every_palette() {
            let r = contrast(egui::Color32::WHITE, t.nav);
            assert!(r >= 4.5, "dark={}: white on the sidebar is {r:.2}:1", t.dark);
        }
    }

    /// #657: text field and combo outlines reach 3:1 against the field and everything it sits on.
    #[test]
    fn input_borders_reach_three_to_one() {
        for t in every_palette() {
            for (name, bg) in [("input", t.input), ("ribbon", t.ribbon), ("panel", t.panel), ("menu", t.menu)] {
                let r = contrast(t.input_border, bg);
                assert!(r >= 3.0, "dark={}: input_border on {name} is {r:.2}:1", t.dark);
            }
            // The title bar's controls are drawn with the band palette.
            let b = t.band();
            for (name, bg) in [("title bar", b.title_bar), ("band input", b.input), ("band field", b.ribbon)] {
                let r = contrast(b.input_border, bg);
                assert!(r >= 3.0, "dark={}: band input_border on {name} is {r:.2}:1", t.dark);
            }
        }
    }

    /// #4495 review: on a colour swatch the focus ring is two-tone (`widgets::swatch_focus_ring`),
    /// the focus colour and its partner inside it: one of the two reaches 3:1 on every colour (each
    /// highlight, the standard colours, greys and a sweep of the colour cube), black and white
    /// included, in both themes. The focus colour alone doesn't: it vanishes on a swatch of its
    /// own lightness.
    #[test]
    fn a_swatchs_focus_ring_reads_on_every_colour() {
        use egui::Color32;
        let mut colors: Vec<Color32> = wordcraft_doc::props::Highlight::ALL.iter().filter_map(|h| h.rgb()).map(super::c32).collect();
        for hex in ["C00000", "FF0000", "FFC000", "FFFF00", "92D050", "00B050", "00B0F0", "0070C0", "002060", "7030A0"] {
            colors.push(super::c32(wordcraft_doc::Rgb::parse(hex).unwrap()));
        }
        colors.extend((0..=255u8).step_by(5).map(Color32::from_gray));
        let steps = [0u8, 51, 102, 153, 204, 255];
        for r in steps {
            for g in steps {
                for b in steps {
                    colors.push(Color32::from_rgb(r, g, b));
                }
            }
        }
        for t in every_palette() {
            let partner = crate::widgets::ring_partner(t.focus);
            for c in &colors {
                let best = contrast(t.focus, *c).max(contrast(partner, *c));
                assert!(best >= 3.0, "dark={}: the swatch ring on {c:?} is {best:.2}:1", t.dark);
            }
            let own = if t.dark { Color32::WHITE } else { Color32::BLACK };
            assert!(contrast(t.focus, own) < 3.0, "dark={}: the partner is needed on {own:?}", t.dark);
        }
    }

    /// #4495: the keyboard focus ring reaches 3:1 against every fill a focused control can have and
    /// everything it sits on, in both themes, and is not the accent a checked control is drawn in.
    /// On the File page's side bar the ring is white, as its text is.
    #[test]
    fn the_focus_ring_reads_on_every_control_fill() {
        for t in every_palette() {
            let fills = [
                ("ribbon", t.ribbon),
                ("hover", t.hover),
                ("pressed", t.pressed),
                ("checked", t.checked),
                ("status bar", t.status_bar),
                ("panel", t.panel),
                ("menu", t.menu),
                ("input", t.input),
            ];
            for (name, bg) in fills {
                let r = contrast(t.focus, bg);
                assert!(r >= 3.0, "dark={}: focus ring on {name} is {r:.2}:1", t.dark);
            }
            // The title bar and the tab strip are drawn with the band palette.
            let b = t.band();
            let band_fills = [
                ("title bar", t.title_bar),
                ("tab strip", t.tab_strip),
                ("band ribbon", b.ribbon),
                ("band hover", b.hover),
                ("band pressed", b.pressed),
                ("band checked", b.checked),
                ("band input", b.input),
            ];
            for (name, bg) in band_fills {
                let r = contrast(b.focus, bg);
                assert!(r >= 3.0, "dark={}: focus ring on the {name} is {r:.2}:1", t.dark);
            }
            assert!(contrast(b.focus, b.accent) > 1.5, "dark={}: the band's focus ring looks like the accent", t.dark);
            assert!(contrast(t.focus, t.accent) > 1.5, "dark={}: the focus ring looks like the accent", t.dark);
            // The side bar's selected row is white at 46/255 over the bar.
            let selected = t.nav.lerp_to_gamma(egui::Color32::WHITE, 46.0 / 255.0);
            for (name, bg) in [("side bar", t.nav), ("selected side bar row", selected)] {
                let r = contrast(egui::Color32::WHITE, bg);
                assert!(r >= 3.0, "dark={}: white focus ring on the {name} is {r:.2}:1", t.dark);
            }
        }
    }

    /// #1148: on both rulers the text area is lighter than the margins in both themes, as in the
    /// light theme, and the numbers drawn on it still reach 4.5:1.
    #[test]
    fn ruler_text_area_is_lighter_than_its_margins() {
        let lum = |c: egui::Color32| contrast(c, egui::Color32::BLACK);
        for t in every_palette() {
            assert!(lum(t.ruler) > lum(t.ruler_margin), "dark={}: ruler text area is darker than its margins", t.dark);
            let r = contrast(t.ruler_tick, t.ruler);
            assert!(r >= 4.5, "dark={}: ruler numbers on the text area are {r:.2}:1", t.dark);
        }
    }

    /// #2045: comment and revision balloons were drawn on a hard-coded white card, so the light
    /// text of the dark theme was near-invisible. Every text colour a balloon uses reaches 4.5:1
    /// on the card, and the author stripes and borders 3:1 on the card and the markup area.
    #[test]
    fn comment_balloons_are_readable() {
        for t in every_palette() {
            for (name, card) in [("card", t.balloon), ("selected card", t.checked)] {
                for (what, fg) in [("text", t.text), ("dim text", t.text_dim), ("resolved label", t.resolved_text)] {
                    let r = contrast(fg, card);
                    assert!(r >= 4.5, "dark={}: {what} on the {name} is {r:.2}:1", t.dark);
                }
            }
            // The light stripes are unchanged; only the dark theme's were unreadable.
            for (i, c) in t.author_colors.iter().enumerate().filter(|_| t.dark) {
                for (name, bg) in [("card", t.balloon), ("selected card", t.checked), ("markup area", t.markup_area)] {
                    let r = contrast(*c, bg);
                    assert!(r >= 3.0, "dark={}: author colour {i} on the {name} is {r:.2}:1", t.dark);
                }
            }
            // The leader's on-page part is drawn at 70% on white paper in both themes, no fainter than before (#2045).
            for (i, c) in t.leader_colors.iter().enumerate() {
                let on_paper = |a: u8| u8::try_from((u16::from(a) * 7 + 255 * 3) / 10).unwrap_or(255);
                let blended = egui::Color32::from_rgb(on_paper(c.r()), on_paper(c.g()), on_paper(c.b()));
                let r = contrast(blended, egui::Color32::WHITE);
                assert!(r >= 2.1, "dark={}: leader colour {i} on the page is {r:.2}:1", t.dark);
            }
            let r = contrast(t.markup_edge, t.markup_area);
            assert!(r >= 1.1, "dark={}: the markup area edge is invisible ({r:.2}:1)", t.dark);
        }
    }

    /// The test root declares egui's `default_fonts` and `monochrome_emoji_fonts` features
    /// explicitly (kittest's own dev-dependencies do not propagate). WordCraft inserts Inter at
    /// the front and SourceSans after egui's complete default fallback block, including the
    /// monochrome emoji faces. Production keeps only `default_fonts` through eframe.
    /// An installed Arabic font is read for an Arabic interface only (`system_arabic`), and the
    /// installed CJK font request alone never brings it in: neither read is paid by the other.
    #[test]
    fn the_installed_arabic_font_is_asked_for_by_arabic_alone() {
        let plain = super::font_definitions_language_arabic(false, false, false, false, false).font_data.len();
        let cjk_only = super::font_definitions_language_arabic(false, false, false, true, false);
        let arabic = super::font_definitions_language_arabic(false, false, false, false, true).font_data.len();
        let installed_arabic = wordcraft_fonts::ui_arabic_fonts().is_empty() && wordcraft_fonts::system_arabic_ui_font().is_some();
        assert_eq!(arabic, plain + usize::from(installed_arabic), "Arabic adds the installed font when nothing is embedded");
        let arabic_named = |defs: &egui::FontDefinitions| defs.font_data.keys().filter(|k| k.starts_with("system ")).count();
        let cjk_font = super::system_cjk_font(false, false).is_some();
        assert_eq!(arabic_named(&cjk_only), usize::from(cjk_font), "the CJK request adds the CJK font and no Arabic one");
    }

    #[test]
    fn interface_font_order_keeps_test_default_fonts_explicit() {
        let defs = super::font_definitions(false, false);
        let prop = &defs.families[&egui::FontFamily::Proportional];
        assert_eq!(
            prop.iter().take(6).map(String::as_str).collect::<Vec<_>>(),
            ["Inter", "Ubuntu-Light", "egui-icons", "NotoEmoji-Regular", "emoji-icon-font", "SourceSans"]
        );
    }

    /// #565: the composition of an input method (Bangla through ibus) drew as boxes because only the
    /// interface fonts were used. Faces found for the uncovered characters are added as fallbacks,
    /// once, and not for characters the interface fonts draw.
    #[test]
    fn preedit_gets_document_fallback_faces() {
        let face = wordcraft_fonts::FontDb::global().face("Source Sans 3", "Regular");
        let lookup = |_: char| Some(face.clone());
        let bangla = "\u{0986}\u{09AE}\u{09BF}";
        let got = super::faces_for_preedit(bangla, &[], |_| false, lookup);
        assert_eq!(got.len(), 1, "one face, not one per character");
        assert!(super::faces_for_preedit(bangla, &got, |_| false, lookup).is_empty(), "already added");
        assert!(super::faces_for_preedit(bangla, &[], |_| true, lookup).is_empty(), "the interface fonts draw it");
        assert!(super::faces_for_preedit("abc", &[], |_| false, lookup).is_empty(), "ASCII never needs one");
        let mut defs = super::font_definitions(false, false);
        let before = defs.font_data.len();
        super::add_fallback_faces(&mut defs, &got);
        assert_eq!(defs.font_data.len(), before + 1);
        assert!(defs.families[&egui::FontFamily::Proportional].last().is_some_and(|n| n.starts_with("fallback ")));
    }

    /// A file name in a script Inter lacks (Hebrew, Arabic, …) is drawn in the window caption,
    /// which uses the semibold face. egui paints a missing glyph as `?`, so the caption borrows
    /// one document fallback face. CJK stays with the CJK UI font: those files are too large to
    /// add here.
    #[test]
    fn caption_borrows_one_fallback_face_for_hebrew() {
        let face = wordcraft_fonts::FontDb::global().face("Source Sans 3", "Regular");
        let lookup = |c: char| {
            assert!(!super::caption_char_covered(c), "{c} is already drawn by the interface fonts");
            Some(face.clone())
        };
        let hebrew = "מסמך";
        let got = super::faces_for_preedit(hebrew, &[], super::caption_char_covered, lookup);
        assert_eq!(got.len(), 1, "one face for the whole file name");
        assert!(super::faces_for_preedit(hebrew, &got, super::caption_char_covered, lookup).is_empty(), "already added");
        assert!(super::faces_for_preedit("文档", &[], super::caption_char_covered, lookup).is_empty(), "CJK uses the CJK UI font");
        assert!(super::faces_for_preedit("report", &[], super::caption_char_covered, lookup).is_empty(), "Latin needs nothing");
        let mut defs = super::font_definitions(false, false);
        super::add_fallback_faces(&mut defs, &got);
        let semi = &defs.families[&egui::FontFamily::Name("semibold".into())];
        assert!(semi.iter().any(|n| n.starts_with("fallback ")), "the caption is painted with semibold");
    }

    /// A build without craft-i18n's CJK catalogs and craft-fonts' CJK faces has no CJK interface
    /// text of its own, so the CJK UI font that CJK document text asks for (a composition, a file
    /// name, a comment) was never loaded, and that text drew as boxes. It is now picked for the
    /// language's own characters.
    #[test]
    fn cjk_text_gets_an_installed_cjk_font_in_a_build_without_one() {
        assert_eq!(super::system_cjk_needed(&[], "English", &[]), Some(Vec::new()), "picked for the language's own characters");
        assert_eq!(super::system_cjk_needed(&["ファイル"], "English", &[]), Some(vec!['ァ', 'イ', 'フ', 'ル']));
        assert_eq!(super::system_cjk_needed(&[], "English 日本語", &[]), Some(vec!['日', '本', '語']));
        let embedded = wordcraft_fonts::ui_cjk_fonts_for(false, false);
        if !embedded.is_empty() {
            assert_eq!(super::system_cjk_needed(&[], "English", &embedded), None, "the embedded faces draw CJK");
        } else {
            // macOS and Windows always have one, and CI runs these tests on both (the Print job).
            let installed = wordcraft_fonts::system_cjk_ui_font_for(false, false, &[]).is_some();
            assert!(installed || cfg!(not(any(target_os = "macos", windows))), "macOS and Windows have a CJK font");
            if installed {
                let defs = super::font_definitions_language(false, false, false, true);
                assert!(defs.font_data.keys().any(|n| n.starts_with("system ")), "the installed CJK font follows the interface fonts");
            }
        }
    }

    /// #656: dialog primary buttons, the Discord pill, the table eraser and the Navigation search
    /// highlight take their colours from the theme, not fixed light-theme values.
    #[test]
    fn interface_colours_come_from_the_theme() {
        let banned = ["fill(crate::theme::APP_COLOR)", "0x58, 0x65, 0xF2", "0x47, 0x52, 0xC4", "0xFF, 0xF1, 0x76", "0xD1, 0x3B, 0x3B"];
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        for path in crate::rust_sources(&dir) {
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            if path == dir.join("theme.rs") || path == dir.join("icons.rs") {
                continue;
            }
            let src = std::fs::read_to_string(&path).unwrap();
            for b in banned {
                assert!(!src.contains(b), "{name} hard-codes {b}; use theme::Tokens");
            }
        }
    }

    /// #2402: text that is too long for the room it has is shortened with an ellipsis, keeping
    /// its beginning; text that fits is left alone.
    #[test]
    fn fit_text_shortens_text_that_does_not_fit() {
        let long = "C:\\Test\\Documents\\Reports\\Final individual test folder\\Second level folder\\Project - Gadgets and sleep of teenagers.docx: The system cannot find the path specified. (os error 3)";
        let font = super::TypeRung::Caption.regular();
        let track = super::TypeRung::Caption.tracking();
        let ctx = egui::Context::default();
        let (mut whole, mut short, mut short_width, mut fitted) = (0.0, String::new(), 0.0, String::new());
        ctx.run_ui(egui::RawInput::default(), |ui| {
            whole = super::text_width(ui.painter(), long, &font, track, egui::Color32::BLACK);
            short = super::fit_text(ui.painter(), long, &font, track, egui::Color32::BLACK, whole / 2.0);
            short_width = super::text_width(ui.painter(), &short, &font, track, egui::Color32::BLACK);
            fitted = super::fit_text(ui.painter(), long, &font, track, egui::Color32::BLACK, whole);
        })
        .drop_without_applying_deltas();
        assert!(short.ends_with('…'), "{short}");
        assert!(long.starts_with(short.trim_end_matches('…')), "{short}");
        assert!(short_width <= whole / 2.0, "{short}");
        assert_eq!(fitted, long, "text that fits is left as it is");
    }

    /// Symbols written as text in the interface code must exist in the interface fonts (Inter and
    /// egui's emoji fallbacks); a missing glyph draws as an empty box, as the panes' "✕" close
    /// button once did. Letters are the catalogs' business (see the i18n font tests).
    #[test]
    fn interface_symbols_have_glyphs() {
        let ctx = egui::Context::default();
        ctx.set_fonts(super::font_definitions(false, false));
        ctx.run_ui(egui::RawInput::default(), |_| {}).drop_without_applying_deltas();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut symbols = BTreeSet::new();
        // The i18n module's literals are catalog and pseudo-locale test text, not interface text.
        for path in crate::rust_sources(&dir).into_iter().filter(|p| !p.starts_with(dir.join("i18n"))) {
            let code = std::fs::read_to_string(&path).unwrap();
            // Characters inside string literals, line by line (good enough for this code base).
            for line in code.lines().filter(|l| !l.trim_start().starts_with("//")) {
                for (i, part) in line.split('"').enumerate() {
                    if i % 2 == 1 {
                        symbols.extend(
                            part.chars()
                                .filter(|c| !c.is_ascii() && !c.is_alphabetic() && !c.is_whitespace())
                                .map(|c| (c, path.strip_prefix(&dir).unwrap().to_string_lossy().replace('\\', "/"))),
                        );
                    }
                }
            }
        }
        // Equation gallery templates are UnicodeMath input (`lim┬(n→∞)`, `≜`) that the math
        // renderer draws with document fonts, not interface text.
        // The ➢ bullet is a value for `para.bullets`; its menu tile draws the shape instead.
        let exempt = |c: char, file: &str| match file {
            "equation_tab.rs" => matches!(c, '≜' | '┬'),
            _ if file == "ribbon.rs" || file.starts_with("ribbon/") => c == '➢',
            _ => false,
        };
        symbols.retain(|(c, file)| !exempt(*c, file));
        let font = super::regular(12.5);
        let missing: Vec<String> = ctx.fonts_mut(|f| {
            symbols.iter().filter(|(c, _)| !f.has_glyph(&font, *c)).map(|(c, file)| format!("{c} U+{:04X} in {file}", *c as u32)).collect()
        });
        assert!(missing.is_empty(), "symbols without a glyph: {missing:#?}");
    }

    /// The AutoCorrect dialog shows Word's Wingdings arrows as Unicode look-alikes; those must be
    /// drawable by the interface fonts (the private-use characters are not).
    #[test]
    fn autocorrect_symbol_look_alikes_have_glyphs() {
        let ctx = egui::Context::default();
        ctx.set_fonts(super::font_definitions(false, false));
        ctx.run_ui(egui::RawInput::default(), |_| {}).drop_without_applying_deltas();
        let font = super::regular(12.5);
        let missing: Vec<char> =
            ctx.fonts_mut(|f| wordcraft_engine::cmd::tools::SYMBOL_ENTRIES.iter().map(|e| e.3).filter(|c| !f.has_glyph(&font, *c)).collect());
        assert!(missing.is_empty(), "look-alikes without a glyph: {missing:?}");
    }

    /// Saved settings read back as written, and junk reads as the default instead of failing the file.
    #[test]
    fn saved_settings_round_trip_and_junk_reads_as_default() {
        for a in Appearance::ALL {
            assert_eq!(serde_json::from_value::<Appearance>(json!(a.code())).ok(), Some(a));
            assert_eq!(serde_json::to_value(a).ok(), Some(json!(a.code())));
            assert_eq!(Appearance::from_code(&a.code().to_uppercase()), Some(a), "case does not matter");
        }
        assert_eq!(Appearance::from_code(" dark "), Some(Appearance::Dark), "spaces do not matter");
        assert_eq!(serde_json::from_value::<Appearance>(json!("sepia")).ok(), Some(Appearance::System));
        for a in Animations::ALL {
            assert_eq!(serde_json::from_value::<Animations>(json!(a.code())).ok(), Some(a));
        }
        assert_eq!(serde_json::from_value::<Animations>(json!("sometimes")).ok(), Some(Animations::System));
    }

    /// `System` follows the OS appearance, is light when the OS reports none (like egui's fallback
    /// theme), and stays automatic towards egui so the native window keeps reporting changes (#311).
    #[test]
    fn the_system_appearance_follows_the_os_and_falls_back_to_light() {
        assert!(Appearance::System.is_dark(Some(egui::Theme::Dark)));
        assert!(!Appearance::System.is_dark(Some(egui::Theme::Light)));
        assert!(!Appearance::System.is_dark(None), "light when the OS reports none");
        assert!(Appearance::Dark.is_dark(Some(egui::Theme::Light)));
        assert!(!Appearance::Light.is_dark(Some(egui::Theme::Dark)));
        assert!(matches!(Appearance::System.preference(), egui::ThemePreference::System));
    }

    /// Animation effects: `System` follows what the host says and is on when it says nothing.
    #[test]
    fn animations_follow_the_system_only_when_asked() {
        assert!(Animations::System.enabled(None));
        assert!(Animations::System.enabled(Some(true)));
        assert!(!Animations::System.enabled(Some(false)));
        assert!(Animations::On.enabled(Some(false)));
        assert!(!Animations::Off.enabled(Some(true)));
    }

    /// The text kept is the longest beginning that fits, also when the letters differ a lot in width
    /// (narrow ones first, wide ones after): the average width of the whole text misjudges the start.
    #[test]
    fn fit_text_keeps_the_longest_beginning_that_fits() {
        let text = format!("{}{}", "i".repeat(40), "W".repeat(40));
        let font = super::TypeRung::Control.regular();
        let ctx = egui::Context::default();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let black = egui::Color32::BLACK;
            let width_of = |s: &str| super::text_width(ui.painter(), s, &font, 0.0, black);
            let whole = width_of(&text);
            for part in [0.3, 0.5, 0.7] {
                let room = whole * part;
                let shown = super::fit_text(ui.painter(), &text, &font, 0.0, black, room);
                assert!(width_of(&shown) <= room, "{part}: {shown} overflows");
                let kept = shown.trim_end_matches('…').chars().count();
                let longer: String = text.chars().take(kept + 1).collect();
                assert!(width_of(&format!("{longer}…")) > room, "{part}: one more character would fit after {shown}");
            }
        })
        .drop_without_applying_deltas();
    }
    /// Text that fits is left alone; no text, no room or less room than the ellipsis gives nothing;
    /// room for just the ellipsis gives the ellipsis. In several scripts, every width from nothing to the
    /// whole text keeps a beginning of the text that fits, and never one character fewer than could fit.
    #[test]
    fn fit_text_handles_the_edges_and_other_scripts() {
        let font = super::TypeRung::Control.regular();
        let ctx = egui::Context::default();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let black = egui::Color32::BLACK;
            let width_of = |s: &str| super::text_width(ui.painter(), s, &font, 0.0, black);
            let fit = |s: &str, room: f32| super::fit_text(ui.painter(), s, &font, 0.0, black, room);
            assert_eq!(fit("", 100.0), "");
            for room in [0.0, -5.0, f32::NAN] {
                assert_eq!(fit("report.docx", room), "", "room {room}");
            }
            assert_eq!(fit("report.docx", width_of("report.docx")), "report.docx");
            let ellipsis = width_of("…");
            assert_eq!(fit("report.docx", ellipsis / 2.0), "");
            assert_eq!(fit("report.docx", ellipsis), "…");
            for text in ["Project - Gadgets and sleep of teenagers.docx", "מסמך חשוב לבדיקה", "文档文件名称很长很长", "naïve café résumé"]
            {
                let whole = width_of(text);
                for step in 0..=20 {
                    let room = whole * step as f32 / 20.0;
                    let shown = fit(text, room);
                    if shown.is_empty() {
                        continue;
                    }
                    assert!(width_of(&shown) <= room + 1e-3, "{text}: {shown} is too wide for {room}");
                    let kept = shown.trim_end_matches('…');
                    assert!(text.starts_with(kept), "{text}: {shown} is not its beginning");
                    if shown.ends_with('…') {
                        let longer: String = text.chars().take(kept.chars().count() + 1).collect();
                        assert!(width_of(&format!("{longer}…")) > room, "{text}: one more character would fit after {shown}");
                    }
                }
            }
        })
        .drop_without_applying_deltas();
    }
}
