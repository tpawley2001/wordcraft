//! The suite's colour themes, shared by Jolly Roger Office, Captain's Log, Plunder Ledger and
//! Broadside: eight themes, each with a light and a dark palette, and the one place the chosen
//! theme is kept so that picking it in any app picks it in all of them.
//!
//! This file is the same, byte for byte, in every repo of the suite (`bundle/build.sh` refuses to
//! build otherwise): edit `bundle/shared/suite_themes.rs` and run `bundle/sync-themes.sh`.
//!
//! Light or dark is each app's own setting; a theme only says which colours either of them means.

use serde::{Deserialize, Serialize};

/// The colours of one palette, as `0xRRGGBB`, by what they are for. Each app derives its own
/// design tokens from these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Roles {
    /// The window's background.
    pub bg: u32,
    /// Panes, cards and strips set apart from the background.
    pub panel: u32,
    /// Text fields and menus.
    pub field: u32,
    /// Around the page or slide.
    pub canvas: u32,
    /// The band behind the title bar and the ribbon's tabs, and what is drawn on it.
    pub band: u32,
    pub band_text: u32,
    pub band_muted: u32,
    pub band_hover: u32,
    pub band_pressed: u32,
    pub band_accent: u32,
    /// Accent fills, and the text drawn on them.
    pub accent: u32,
    pub accent_hover: u32,
    /// Accent-coloured text on the background, panels and fields.
    pub accent_text: u32,
    pub on_accent: u32,
    /// A faint accent wash: selected text and list rows.
    pub accent_soft: u32,
    pub danger: u32,
    pub text: u32,
    pub muted: u32,
    pub disabled: u32,
    pub border: u32,
    pub divider: u32,
    pub hover: u32,
    pub pressed: u32,
    pub checked: u32,
    /// A selected row or column header.
    pub header_sel: u32,
    /// Gridlines on the white sheet.
    pub sheet_line: u32,
    /// The outline of a text field, 3:1 against every surface.
    pub field_border: u32,
}

/// One theme: what it is called and its two palettes.
#[derive(Debug, PartialEq, Eq)]
pub struct SuiteTheme {
    /// The value kept in settings files; never change one that has shipped.
    pub id: &'static str,
    pub name: &'static str,
    /// The colours in plain words, shown beside the name.
    pub about: &'static str,
    pub light: Roles,
    pub dark: Roles,
}

impl SuiteTheme {
    pub fn roles(&self, dark: bool) -> &Roles {
        if dark { &self.dark } else { &self.light }
    }

    /// The theme as a craft-libs theme file, for the apps drawn with that framework.
    pub fn craft_theme_json(&self) -> String {
        let hex = |c: u32| format!("#{c:06x}");
        let mode = |r: &Roles| {
            serde_json::json!({
                "accent.solid": hex(r.accent),
                "accent.text": hex(r.accent_text),
                "line.border": hex(r.border),
                "line.divider": hex(r.divider),
                "state.hover": hex(r.hover),
                "state.pressed": hex(r.pressed),
                "surface.background": hex(r.bg),
                "surface.canvas": hex(r.canvas),
                "surface.panel": hex(r.panel),
                "surface.sunken": hex(r.field),
                "status.bad.fg": hex(r.danger),
                "text.faint": hex(r.muted),
                "text.muted": hex(r.muted),
                "text.normal": hex(r.text),
            })
        };
        let status = serde_json::json!({"bad": hex(self.light.danger), "good": "#2e6b3a", "info": hex(self.light.accent), "warn": "#b8860b"});
        let file = serde_json::json!({
            "schema": "craft-design-theme",
            "schema_version": 1,
            "id": format!("jolly-roger.{}", self.id),
            "name": self.name,
            "version": 1,
            "variants": "both",
            "contrast_intent": "standard",
            "seeds": {"accent": hex(self.light.accent), "neutral": hex(self.light.border), "status": status},
            "shape": null,
            "light": mode(&self.light),
            "dark": mode(&self.dark),
        });
        file.to_string()
    }
}

/// The original look. Apps keep its exact colours rather than deriving them.
pub const PARCHMENT_ID: &str = "parchment";

/// A chosen theme: a handle to one of [`THEMES`]. Settings files hold its id; an unknown id (or
/// anything that isn't one) reads as the default instead of losing the whole file.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(from = "serde_json::Value", into = "String")]
pub struct ColorTheme(&'static SuiteTheme);

impl ColorTheme {
    /// Every theme, in menu order. The first is the default.
    pub fn all() -> impl ExactSizeIterator<Item = ColorTheme> {
        THEMES.iter().map(ColorTheme)
    }

    pub fn from_id(id: &str) -> Option<ColorTheme> {
        THEMES.iter().find(|t| t.id.eq_ignore_ascii_case(id.trim())).map(ColorTheme)
    }

    /// The theme itself.
    pub fn theme(self) -> &'static SuiteTheme {
        self.0
    }

    pub fn is_parchment(self) -> bool {
        self.0.id == PARCHMENT_ID
    }

    /// The ids, for the message about a wrong one.
    pub fn ids() -> String {
        THEMES.iter().map(|t| t.id).collect::<Vec<_>>().join(", ")
    }
}

impl std::ops::Deref for ColorTheme {
    type Target = SuiteTheme;
    fn deref(&self) -> &SuiteTheme {
        self.0
    }
}

impl Default for ColorTheme {
    fn default() -> Self {
        ColorTheme(&THEMES[0])
    }
}

impl PartialEq for ColorTheme {
    fn eq(&self, other: &Self) -> bool {
        self.0.id == other.0.id
    }
}

impl Eq for ColorTheme {}

impl From<serde_json::Value> for ColorTheme {
    fn from(v: serde_json::Value) -> Self {
        v.as_str().and_then(ColorTheme::from_id).unwrap_or_default()
    }
}

impl From<ColorTheme> for String {
    fn from(t: ColorTheme) -> Self {
        t.id.to_string()
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use store::ThemeStore;

/// The suite-wide choice on disk. Only a desktop `main` opens the user's own file, so tests and
/// embedders never read or write it.
#[cfg(not(target_arch = "wasm32"))]
mod store {
    use std::io::Read as _;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, PoisonError};
    use std::time::{Duration, Instant};

    use super::ColorTheme;

    /// How often an app looks at the file.
    const POLL: Duration = Duration::from_secs(1);
    /// More than this is not our file.
    const MAX_BYTES: u64 = 64 << 10;

    /// `theme.json` in the suite's settings folder: `{"theme": "<id>"}`.
    #[derive(Debug)]
    pub struct ThemeStore {
        path: PathBuf,
        polled: Option<Instant>,
        shared: Arc<Shared>,
    }

    /// What the store and the thread of [`ThemeStore::waking`] both use.
    #[derive(Debug, Default)]
    struct Shared {
        /// The choice last read or written. What the file says is compared with this, not its time
        /// or size, so a save by another app right after ours is never missed.
        known: Mutex<Option<ColorTheme>>,
        /// Set by the thread: the next poll looks without waiting.
        changed: AtomicBool,
    }

    impl Shared {
        fn knows(&self, theme: ColorTheme) -> bool {
            *self.known.lock().unwrap_or_else(PoisonError::into_inner) == Some(theme)
        }

        fn learn(&self, theme: ColorTheme) {
            *self.known.lock().unwrap_or_else(PoisonError::into_inner) = Some(theme);
        }
    }

    impl ThemeStore {
        /// The user's own file: in `JOLLY_ROGER_OFFICE_CONFIG_DIR` when set, else in
        /// `jolly-roger-office` under the OS's per-user settings root. `None` without one.
        pub fn user() -> Option<ThemeStore> {
            let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
            let dir = var("JOLLY_ROGER_OFFICE_CONFIG_DIR").or_else(|| {
                let root = if cfg!(target_os = "macos") {
                    var("HOME").map(|h| h.join("Library/Application Support"))
                } else if cfg!(windows) {
                    var("APPDATA")
                } else {
                    var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|h| h.join(".config")))
                };
                root.map(|r| r.join("jolly-roger-office"))
            })?;
            Some(ThemeStore::at(&dir))
        }

        /// The file in `dir`.
        pub fn at(dir: &Path) -> ThemeStore {
            ThemeStore { path: dir.join("theme.json"), polled: None, shared: Arc::default() }
        }

        /// Also calls `wake` (from another thread) when the choice in the file changes, for an app
        /// that draws only when something happens: it should draw a frame, which polls. The watching
        /// ends with the store.
        pub fn waking(self, wake: impl Fn() + Send + 'static) -> ThemeStore {
            let (path, shared) = (self.path.clone(), Arc::downgrade(&self.shared));
            let watch = move || {
                loop {
                    std::thread::sleep(POLL);
                    let Some(shared) = shared.upgrade() else { return };
                    // Compared with what the app knows, so it is woken until it has taken the choice.
                    if read(&path).is_some_and(|theme| !shared.knows(theme)) {
                        shared.changed.store(true, Ordering::Release);
                        wake();
                    }
                }
            };
            // Without the thread the app still follows the theme, on its next frame.
            let _ = std::thread::Builder::new().name("suite-theme".into()).spawn(watch);
            self
        }

        /// The suite's theme when it isn't the one last read or saved here; looks at most once a
        /// second. `None` when nothing changed, and when there is no (readable) choice.
        pub fn poll(&mut self) -> Option<ColorTheme> {
            // Native only (this module), so the clock lint's wasm trap doesn't apply.
            #[allow(clippy::disallowed_methods)]
            let now = Instant::now();
            let woken = self.shared.changed.swap(false, Ordering::Acquire);
            if !woken && self.polled.is_some_and(|t| now.duration_since(t) < POLL) {
                return None;
            }
            self.polled = Some(now);
            self.read_changed()
        }

        /// [`ThemeStore::poll`] without the wait.
        pub fn read_changed(&mut self) -> Option<ColorTheme> {
            let theme = read(&self.path).filter(|t| !self.shared.knows(*t))?;
            self.shared.learn(theme);
            Some(theme)
        }

        /// Make `theme` the suite's choice, replacing the file in one step.
        pub fn save(&mut self, theme: ColorTheme) -> Result<(), String> {
            let fail = |e: std::io::Error| format!("couldn't save the theme in {} ({e})", self.path.display());
            if let Some(dir) = self.path.parent() {
                std::fs::create_dir_all(dir).map_err(fail)?;
            }
            let partial = self.path.with_extension(format!("{}.tmp", std::process::id()));
            let text = format!("{}\n", serde_json::json!({ "theme": theme.id }));
            std::fs::write(&partial, text).and_then(|()| std::fs::rename(&partial, &self.path)).map_err(|e| {
                let _ = std::fs::remove_file(&partial);
                fail(e)
            })?;
            self.shared.learn(theme);
            Ok(())
        }
    }

    fn read(path: &Path) -> Option<ColorTheme> {
        let mut bytes = Vec::new();
        std::fs::File::open(path).ok()?.take(MAX_BYTES + 1).read_to_end(&mut bytes).ok()?;
        if bytes.len() as u64 > MAX_BYTES {
            return None;
        }
        let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
        ColorTheme::from_id(value.get("theme")?.as_str()?)
    }
}

/// Every theme, in menu order; the first is the default.
pub const THEMES: [SuiteTheme; 8] = [
    SuiteTheme {
        id: "fair-winds",
        name: "Fair Winds",
        about: "White and navy",
        light: Roles {
            bg: 0xFFFFFF,
            panel: 0xF3F5F8,
            field: 0xFFFFFF,
            canvas: 0xE3E7EC,
            band: 0x1F3A5F,
            band_text: 0xFFFFFF,
            band_muted: 0xC6D3E3,
            band_hover: 0x1A3150,
            band_pressed: 0x142741,
            band_accent: 0x9CCBFF,
            accent: 0x1F6FBF,
            accent_hover: 0x1B64AD,
            accent_text: 0x17599C,
            on_accent: 0xFFFFFF,
            accent_soft: 0xD6E6F7,
            danger: 0xB3261E,
            text: 0x1B1F24,
            muted: 0x4F5965,
            disabled: 0x98A2AD,
            border: 0x8A96A3,
            divider: 0xD5DBE2,
            hover: 0xE8EDF3,
            pressed: 0xD5DFEA,
            checked: 0xDCE9F7,
            header_sel: 0xCFE2F6,
            sheet_line: 0xDDE1E6,
            field_border: 0x7F8A96,
        },
        dark: Roles {
            bg: 0x1C1E21,
            panel: 0x26292D,
            field: 0x141618,
            canvas: 0x121416,
            band: 0x101214,
            band_text: 0xE8EAED,
            band_muted: 0xAEB5BE,
            band_hover: 0x1F2327,
            band_pressed: 0x2C3238,
            band_accent: 0x6CB4F5,
            accent: 0x5AA9F0,
            accent_hover: 0x7ABBF5,
            accent_text: 0x7ABBF5,
            on_accent: 0x0B1520,
            accent_soft: 0x27415C,
            danger: 0xF28B82,
            text: 0xE8EAED,
            muted: 0xB4BAC2,
            disabled: 0x6E757D,
            border: 0x5A626B,
            divider: 0x3A3F45,
            hover: 0x32373D,
            pressed: 0x3E454D,
            checked: 0x2A3F55,
            header_sel: 0x2F4F70,
            sheet_line: 0xDDE1E6,
            field_border: 0x737A81,
        },
    },
    SuiteTheme {
        id: "black-flag",
        name: "Black Flag",
        about: "Black and red",
        light: Roles {
            bg: 0xFAFAFA,
            panel: 0xEFEFEF,
            field: 0xFFFFFF,
            canvas: 0xDCDCDC,
            band: 0x1A1A1A,
            band_text: 0xFFFFFF,
            band_muted: 0xC4C4C4,
            band_hover: 0x2B2B2B,
            band_pressed: 0x3A3A3A,
            band_accent: 0xFF8F8F,
            accent: 0xB3202C,
            accent_hover: 0xA41A25,
            accent_text: 0x96141F,
            on_accent: 0xFFFFFF,
            accent_soft: 0xF3D3D5,
            danger: 0xA3261B,
            text: 0x1C1C1C,
            muted: 0x525252,
            disabled: 0x999999,
            border: 0x8C8C8C,
            divider: 0xD4D4D4,
            hover: 0xE6E6E6,
            pressed: 0xD6D6D6,
            checked: 0xF0DADB,
            header_sel: 0xEBC3C6,
            sheet_line: 0xE0E0E0,
            field_border: 0x868686,
        },
        dark: Roles {
            bg: 0x0E0E0E,
            panel: 0x1A1A1A,
            field: 0x060606,
            canvas: 0x000000,
            band: 0x000000,
            band_text: 0xF0F0F0,
            band_muted: 0xB0B0B0,
            band_hover: 0x1C1C1C,
            band_pressed: 0x2A2A2A,
            band_accent: 0xFF7A7A,
            accent: 0xEE5A60,
            accent_hover: 0xF47B80,
            accent_text: 0xFF8A8A,
            on_accent: 0x120404,
            accent_soft: 0x4A1C1F,
            danger: 0xFFA08F,
            text: 0xF0F0F0,
            muted: 0xB8B8B8,
            disabled: 0x6C6C6C,
            border: 0x5A5A5A,
            divider: 0x333333,
            hover: 0x292929,
            pressed: 0x383838,
            checked: 0x40191C,
            header_sel: 0x5A2226,
            sheet_line: 0xE0E0E0,
            field_border: 0x6D6D6D,
        },
    },
    SuiteTheme {
        id: "lagoon",
        name: "Lagoon",
        about: "Sea green and teal",
        light: Roles {
            bg: 0xF5FBFB,
            panel: 0xE6F2F2,
            field: 0xFFFFFF,
            canvas: 0xD0E3E4,
            band: 0x0B5259,
            band_text: 0xFFFFFF,
            band_muted: 0xBFDDDF,
            band_hover: 0x08444A,
            band_pressed: 0x06363B,
            band_accent: 0x7FE3EA,
            accent: 0x0E7680,
            accent_hover: 0x0C6A73,
            accent_text: 0x0A5F67,
            on_accent: 0xFFFFFF,
            accent_soft: 0xCBE8EA,
            danger: 0xA8281F,
            text: 0x10282B,
            muted: 0x40585B,
            disabled: 0x8FA3A5,
            border: 0x7A9799,
            divider: 0xC8DCDD,
            hover: 0xD9EBEC,
            pressed: 0xC4DEE0,
            checked: 0xCDE8EA,
            header_sel: 0xB9DFE2,
            sheet_line: 0xD9E5E6,
            field_border: 0x708B8D,
        },
        dark: Roles {
            bg: 0x0D1C1E,
            panel: 0x15292C,
            field: 0x081416,
            canvas: 0x071113,
            band: 0x061214,
            band_text: 0xE2F1F1,
            band_muted: 0xA6BEC0,
            band_hover: 0x122528,
            band_pressed: 0x1C363A,
            band_accent: 0x4CD0DB,
            accent: 0x3CC4CF,
            accent_hover: 0x63D5DE,
            accent_text: 0x63D5DE,
            on_accent: 0x04191B,
            accent_soft: 0x1B4549,
            danger: 0xF58F84,
            text: 0xE2F1F1,
            muted: 0xAABFC1,
            disabled: 0x64797B,
            border: 0x4B6568,
            divider: 0x28403F,
            hover: 0x1D373A,
            pressed: 0x274548,
            checked: 0x1B444A,
            header_sel: 0x235A60,
            sheet_line: 0xD9E5E6,
            field_border: 0x607779,
        },
    },
    SuiteTheme {
        id: "kraken",
        name: "Kraken",
        about: "Violet",
        light: Roles {
            bg: 0xFBFAFE,
            panel: 0xF1EDF8,
            field: 0xFFFFFF,
            canvas: 0xDED7EB,
            band: 0x3B2560,
            band_text: 0xFFFFFF,
            band_muted: 0xD1C5E6,
            band_hover: 0x301D50,
            band_pressed: 0x251640,
            band_accent: 0xCDB2FF,
            accent: 0x6D45B8,
            accent_hover: 0x623CA9,
            accent_text: 0x57339A,
            on_accent: 0xFFFFFF,
            accent_soft: 0xE3D8F6,
            danger: 0xA3261F,
            text: 0x221A30,
            muted: 0x584E69,
            disabled: 0xA097AF,
            border: 0x9385A9,
            divider: 0xD8D0E5,
            hover: 0xE8E1F3,
            pressed: 0xD9CEEA,
            checked: 0xE3D8F5,
            header_sel: 0xD6C6F1,
            sheet_line: 0xE2DDEB,
            field_border: 0x8D80A2,
        },
        dark: Roles {
            bg: 0x17131F,
            panel: 0x221C2D,
            field: 0x100C16,
            canvas: 0x0D0A12,
            band: 0x0E0A15,
            band_text: 0xEDE8F5,
            band_muted: 0xB7AEC6,
            band_hover: 0x221B2F,
            band_pressed: 0x30273F,
            band_accent: 0xBD9DF7,
            accent: 0xB08CF2,
            accent_hover: 0xC3A6F7,
            accent_text: 0xC3A6F7,
            on_accent: 0x160B28,
            accent_soft: 0x40305F,
            danger: 0xF58F88,
            text: 0xEDE8F5,
            muted: 0xBAB1C8,
            disabled: 0x736A82,
            border: 0x5F5472,
            divider: 0x382F48,
            hover: 0x2F273E,
            pressed: 0x3D3350,
            checked: 0x402F5E,
            header_sel: 0x513C77,
            sheet_line: 0xE2DDEB,
            field_border: 0x716882,
        },
    },
    SuiteTheme {
        id: "emerald-isle",
        name: "Emerald Isle",
        about: "Green",
        light: Roles {
            bg: 0xF8FCF8,
            panel: 0xEAF3EB,
            field: 0xFFFFFF,
            canvas: 0xD4E2D6,
            band: 0x1C4A30,
            band_text: 0xFFFFFF,
            band_muted: 0xC3DCCB,
            band_hover: 0x163D27,
            band_pressed: 0x11301F,
            band_accent: 0x8EE6AE,
            accent: 0x26734A,
            accent_hover: 0x216741,
            accent_text: 0x1D5C38,
            on_accent: 0xFFFFFF,
            accent_soft: 0xCFE9D8,
            danger: 0xA3261F,
            text: 0x14261A,
            muted: 0x455A4B,
            disabled: 0x93A498,
            border: 0x7F9886,
            divider: 0xCCDDD0,
            hover: 0xDDEBDF,
            pressed: 0xC9DECD,
            checked: 0xD2EAD9,
            header_sel: 0xBFE0CA,
            sheet_line: 0xDCE6DE,
            field_border: 0x758C7B,
        },
        dark: Roles {
            bg: 0x101A14,
            panel: 0x19271E,
            field: 0x0A120D,
            canvas: 0x09100C,
            band: 0x08100B,
            band_text: 0xE4F1E7,
            band_muted: 0xA9BFAF,
            band_hover: 0x16241B,
            band_pressed: 0x213629,
            band_accent: 0x62CF8E,
            accent: 0x5CC587,
            accent_hover: 0x7DD6A0,
            accent_text: 0x7DD6A0,
            on_accent: 0x07180D,
            accent_soft: 0x21482F,
            danger: 0xF58F84,
            text: 0xE4F1E7,
            muted: 0xACC0B2,
            disabled: 0x667A6C,
            border: 0x4D6654,
            divider: 0x2B3F31,
            hover: 0x22362A,
            pressed: 0x2D4636,
            checked: 0x1F4A30,
            header_sel: 0x28603E,
            sheet_line: 0xDCE6DE,
            field_border: 0x627868,
        },
    },
    SuiteTheme {
        id: "rose-cove",
        name: "Rose Cove",
        about: "Rose and berry",
        light: Roles {
            bg: 0xFFFBFC,
            panel: 0xFAEDF2,
            field: 0xFFFFFF,
            canvas: 0xEFD9E2,
            band: 0x6B1D3F,
            band_text: 0xFFFFFF,
            band_muted: 0xEBC5D4,
            band_hover: 0x5A1734,
            band_pressed: 0x481128,
            band_accent: 0xFFB3CF,
            accent: 0xB52F68,
            accent_hover: 0xA4285D,
            accent_text: 0x932252,
            on_accent: 0xFFFFFF,
            accent_soft: 0xF8D6E3,
            danger: 0x9E2A17,
            text: 0x2E1620,
            muted: 0x674A56,
            disabled: 0xAF97A1,
            border: 0xAB8493,
            divider: 0xE9D0DA,
            hover: 0xF5E1E9,
            pressed: 0xEBCDD9,
            checked: 0xF7DAE5,
            header_sel: 0xF2C5D6,
            sheet_line: 0xECDFE4,
            field_border: 0x9E7A87,
        },
        dark: Roles {
            bg: 0x1D1318,
            panel: 0x2A1C23,
            field: 0x130C10,
            canvas: 0x100A0D,
            band: 0x12090D,
            band_text: 0xF6E8EE,
            band_muted: 0xC6AFB9,
            band_hover: 0x28191F,
            band_pressed: 0x38242D,
            band_accent: 0xF48DB6,
            accent: 0xEE7FAC,
            accent_hover: 0xF39CBF,
            accent_text: 0xF39CBF,
            on_accent: 0x25060F,
            accent_soft: 0x5A2A3F,
            danger: 0xFFA08C,
            text: 0xF6E8EE,
            muted: 0xC6B1BA,
            disabled: 0x7F6B74,
            border: 0x6C5460,
            divider: 0x43303A,
            hover: 0x38262F,
            pressed: 0x483340,
            checked: 0x552A3C,
            header_sel: 0x6E3650,
            sheet_line: 0xECDFE4,
            field_border: 0x7D6872,
        },
    },
    SuiteTheme {
        id: "ghost-ship",
        name: "Ghost Ship",
        about: "Storm gray",
        light: Roles {
            bg: 0xDCDFE3,
            panel: 0xCED2D7,
            field: 0xFAFBFB,
            canvas: 0xBCC1C8,
            band: 0x3D444D,
            band_text: 0xFFFFFF,
            band_muted: 0xD3D8DE,
            band_hover: 0x353B43,
            band_pressed: 0x2A2F36,
            band_accent: 0xA9D0EE,
            accent: 0x35607F,
            accent_hover: 0x2A5573,
            accent_text: 0x1F4A68,
            on_accent: 0xFFFFFF,
            accent_soft: 0xB9CCDA,
            danger: 0x8E1B14,
            text: 0x171A1E,
            muted: 0x3E454D,
            disabled: 0x7F868E,
            border: 0x6C747D,
            divider: 0xAEB4BB,
            hover: 0xC5CAD1,
            pressed: 0xBAC0C7,
            checked: 0xB4C6D3,
            header_sel: 0xA3BCCC,
            sheet_line: 0xDDE0E4,
            field_border: 0x6C747D,
        },
        dark: Roles {
            bg: 0x2B2F34,
            panel: 0x363B41,
            field: 0x212429,
            canvas: 0x1F2226,
            band: 0x1A1D21,
            band_text: 0xF0F2F4,
            band_muted: 0xBAC0C7,
            band_hover: 0x2A2E33,
            band_pressed: 0x383D44,
            band_accent: 0x8FC1E6,
            accent: 0x86B8DC,
            accent_hover: 0x9FC9E6,
            accent_text: 0x9CCBEC,
            on_accent: 0x0D1A24,
            accent_soft: 0x324A5C,
            danger: 0xFFA79C,
            text: 0xF0F2F4,
            muted: 0xC6CBD1,
            disabled: 0x80868E,
            border: 0x717982,
            divider: 0x4A5057,
            hover: 0x3E444C,
            pressed: 0x484F57,
            checked: 0x314656,
            header_sel: 0x45647B,
            sheet_line: 0xDDE0E4,
            field_border: 0x818890,
        },
    },
    SuiteTheme {
        id: "parchment",
        name: "Parchment",
        about: "The original look",
        light: Roles {
            bg: 0xF4E9D0,
            panel: 0xEADBB8,
            field: 0xFBF6EA,
            canvas: 0xDDCBA3,
            band: 0x1F3A4D,
            band_text: 0xF4E9D0,
            band_muted: 0xCDBF9C,
            band_hover: 0x17304A,
            band_pressed: 0x0C1C28,
            band_accent: 0xD4A017,
            accent: 0xB8860B,
            accent_hover: 0xD4A017,
            accent_text: 0x684A00,
            on_accent: 0x2B1D0E,
            accent_soft: 0xE5D095,
            danger: 0x8B1E1E,
            text: 0x2B1D0E,
            muted: 0x5A452C,
            disabled: 0xA89574,
            border: 0x8C6D46,
            divider: 0xD4C098,
            hover: 0xE4D2A8,
            pressed: 0xD8C08E,
            checked: 0xE9D49C,
            header_sel: 0xDDC27A,
            sheet_line: 0xE4DBC8,
            field_border: 0x8C6D46,
        },
        dark: Roles {
            bg: 0x0F1B24,
            panel: 0x16262F,
            field: 0x0B161D,
            canvas: 0x0B151C,
            band: 0x0A141B,
            band_text: 0xE8DCC0,
            band_muted: 0xB9AE94,
            band_hover: 0x16262F,
            band_pressed: 0x1E3340,
            band_accent: 0xD4A017,
            accent: 0xD4A017,
            accent_hover: 0xE6B83A,
            accent_text: 0xE0B53A,
            on_accent: 0x0F1B24,
            accent_soft: 0x504A25,
            danger: 0xF07A6E,
            text: 0xE8DCC0,
            muted: 0xB9AE94,
            disabled: 0x667680,
            border: 0x3A4F5C,
            divider: 0x2A3D49,
            hover: 0x1E3340,
            pressed: 0x284252,
            checked: 0x3A3420,
            header_sel: 0x4A4222,
            sheet_line: 0xE4DBC8,
            field_border: 0x65757F,
        },
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG 2 contrast ratio.
    fn contrast(a: u32, b: u32) -> f64 {
        let lum = |c: u32| {
            let ch = |shift: u32| {
                let v = f64::from((c >> shift) & 0xFF) / 255.0;
                if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * ch(16) + 0.7152 * ch(8) + 0.0722 * ch(0)
        };
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn every_theme_is_readable_in_light_and_dark() {
        for t in &THEMES {
            for dark in [false, true] {
                let r = t.roles(dark);
                let mut pairs = vec![
                    ("on accent", r.on_accent, r.accent),
                    ("on accent hovered", r.on_accent, r.accent_hover),
                    ("band text pressed", r.band_text, r.band_pressed),
                ];
                for bg in [r.bg, r.panel, r.field, r.hover] {
                    pairs.extend([("text", r.text, bg), ("muted", r.muted, bg), ("danger", r.danger, bg), ("accent text", r.accent_text, bg)]);
                }
                for bg in [r.pressed, r.checked, r.accent_soft, r.header_sel] {
                    pairs.push(("text on a state", r.text, bg));
                }
                for bg in [r.band, r.band_hover] {
                    pairs.extend([("band text", r.band_text, bg), ("band muted", r.band_muted, bg), ("band accent", r.band_accent, bg)]);
                }
                for bg in [r.bg, r.panel, r.field] {
                    let c = contrast(r.field_border, bg);
                    assert!(c >= 3.0, "{} dark={dark}: field border on {bg:06X} is {c:.2}:1", t.id);
                }
                for (what, fg, bg) in pairs {
                    let c = contrast(fg, bg);
                    assert!(c >= 4.5, "{} dark={dark}: {what} {fg:06X} on {bg:06X} is {c:.2}:1", t.id);
                }
            }
        }
    }

    #[test]
    fn ids_and_names_are_unique_and_the_default_is_not_parchment() {
        for (i, a) in THEMES.iter().enumerate() {
            assert!(THEMES.iter().skip(i + 1).all(|b| a.id != b.id && a.name != b.name), "{}", a.id);
        }
        assert_eq!(ColorTheme::default().id, "fair-winds");
        assert!(ColorTheme::from_id(PARCHMENT_ID).is_some_and(ColorTheme::is_parchment));
    }

    #[test]
    fn a_setting_reads_back_and_junk_is_the_default() {
        for t in ColorTheme::all() {
            let text = serde_json::to_string(&t).unwrap();
            assert_eq!(serde_json::from_str::<ColorTheme>(&text).unwrap(), t);
        }
        for junk in ["\"mauve\"", "7", "null", "{}"] {
            assert_eq!(serde_json::from_str::<ColorTheme>(junk).unwrap(), ColorTheme::default(), "{junk}");
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_theme_saved_by_one_app_reaches_another_once() {
        let dir = std::env::temp_dir().join(format!("suite-theme-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (mut a, mut b) = (ThemeStore::at(&dir), ThemeStore::at(&dir));
        assert_eq!(b.read_changed(), None, "no file, no choice");
        let kraken = ColorTheme::from_id("kraken").unwrap();
        a.save(kraken).unwrap();
        assert_eq!(a.read_changed(), None, "its own save is no news");
        assert_eq!(b.read_changed(), Some(kraken));
        assert_eq!(b.read_changed(), None, "told once");
        // Another app saves straight after this one: the file's choice is taken, though ids and times match.
        let lagoon = ColorTheme::from_id("lagoon").unwrap();
        a.save(kraken).unwrap();
        b.save(lagoon).unwrap();
        assert_eq!(a.read_changed(), Some(lagoon));
        std::fs::write(dir.join("theme.json"), b"{not json").unwrap();
        assert_eq!(b.read_changed(), None, "a broken file changes nothing");
        let long = format!("{{\"theme\": \"kraken\"}}{}", " ".repeat(70 << 10));
        std::fs::write(dir.join("theme.json"), long).unwrap();
        assert_eq!(b.read_changed(), None, "nor does one that is too long to be ours");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "no temporary file is left");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn an_idle_app_is_woken_when_the_theme_changes() {
        let dir = std::env::temp_dir().join(format!("suite-theme-wake-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = std::fs::remove_dir_all(&dir);
        ThemeStore::at(&dir).save(ColorTheme::default()).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let mut idle = ThemeStore::at(&dir).waking(move || {
            let _ = tx.send(());
        });
        assert_eq!(idle.poll(), Some(ColorTheme::default()));
        // Picked here, and put back by another app before the thread has looked at all.
        let kraken = ColorTheme::from_id("kraken").unwrap();
        idle.save(ColorTheme::from_id("lagoon").unwrap()).unwrap();
        ThemeStore::at(&dir).save(kraken).unwrap();
        rx.recv_timeout(std::time::Duration::from_secs(20)).expect("woken");
        assert_eq!(idle.poll(), Some(kraken), "at once, though it polled a moment ago");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
