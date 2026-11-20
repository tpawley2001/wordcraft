//! Font database: bundled OFL fonts, user fonts, the installed system fonts (cataloged the first
//! time a lookup needs them, native only), outline cache.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use kurbo::BezPath;
use skrifa::instance::{Location, LocationRef, Size};
use skrifa::outline::{
    DrawSettings, Engine, GlyphStyles, Hinting, HintingInstance, HintingOptions, OutlineGlyphFormat, OutlinePen, SmoothMode, Target,
};
use skrifa::raw::FileRef;
use skrifa::string::StringId;
use skrifa::{GlyphId, MetadataProvider};

pub(crate) mod user;
pub use user::{FONT_FILE_EXTS, FontFormat, Installed, MAX_FONT_FILE_BYTES, UserFont, UserFontError, decode_font_file, is_font_file_name, sniff};

mod catalog;
mod face;
mod fallback;
mod fallback_data;
mod lookup;
mod names;

use face::{BUNDLED, FontBytes};
pub use face::{FALLBACK_FAMILY, FaceRef, FontFace, bundled};
#[cfg(test)]
use fallback_data::{Coverage, RUN_FALLBACK_CACHE_CHARS, SYS_FALLBACK_MAX_FILE, file_coverage, ranges_hold};
#[cfg(not(target_arch = "wasm32"))]
use fallback_data::{CoverageIndex, SysFallback};
use fallback_data::{FallbackCache, RunFallbackCache};
#[cfg(not(target_arch = "wasm32"))]
use names::CatalogEntry;
pub(crate) use names::face_names;
pub use names::{LocalName, base_style, name_language_matches, system_font_dirs};
use names::{MAX_FILE_FACES, enumerate_faces, make_face};
#[cfg(test)]
use names::{MAX_NAME_CHARS, file_face_names, font_faces, mini_font, name};
#[cfg(test)]
pub(crate) use names::{last_resort_face, legacy_family};

static GLOBAL: std::sync::OnceLock<FontDb> = std::sync::OnceLock::new();

/// Process-wide font database.
pub struct FontDb {
    faces: RwLock<Vec<Arc<FontFace>>>,
    outlines: Mutex<HashMap<(u32, u32), Arc<BezPath>>>,
    /// Screen-hinted outlines per (face, glyph, ppem bits); `None` where the face can't be hinted.
    hinted: Mutex<HashMap<(u32, u32, u32), Option<Arc<BezPath>>>>,
    /// Light hinting instances per (face, ppem bits); `None` where the face can't be hinted.
    hinters: Mutex<HashMap<(u32, u32), Option<Arc<HintingInstance>>>>,
    /// Fallback faces found per (character, excluded face), valid while the face count is the
    /// one stored (faces are only ever added) and dropped when the system fonts are cataloged
    /// again. Layout asks once per uncovered character, and the search sorts every loaded face,
    /// so without this text in a script the requested font lacks (Thai, #59) got slower with
    /// every font loaded.
    fallbacks: RwLock<FallbackCache>,
    run_fallbacks: RwLock<RunFallbackCache>,
    #[cfg(not(target_arch = "wasm32"))]
    catalog: RwLock<Vec<CatalogEntry>>,
    /// Fonts the user added at run time, and the folder they are stored in (#582).
    user: RwLock<user::UserFonts>,
    /// Bumped whenever user fonts are added or removed ([`FontDb::generation`]).
    generation: AtomicU64,
    /// The folders the system font scan reads (the platform's font folders for [`FontDb::global`]).
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    font_dirs: Vec<std::path::PathBuf>,
    /// Set once the font folders have been scanned. Lookups by family name wait for the first
    /// scan, so what they find doesn't depend on what ran before them.
    #[cfg(not(target_arch = "wasm32"))]
    cataloged: std::sync::OnceLock<()>,
    /// Held while an installed family's files load, so two lookups don't load it twice.
    #[cfg(not(target_arch = "wasm32"))]
    loading: Mutex<()>,
    /// System fallback state: enabled, and characters no system font covers.
    #[cfg(not(target_arch = "wasm32"))]
    sys: Mutex<SysFallback>,
    /// Held through a system fallback search, so searches run one at a time. Without it a search
    /// racing another that was still loading a preferred family ("Padauk" for Myanmar) skipped
    /// that family as already tried and loaded whatever the coverage index found first (only
    /// Padauk Bold), so which face a character fell back to depended on thread timing.
    #[cfg(not(target_arch = "wasm32"))]
    searching: Mutex<()>,
    /// The characters each installed font file maps, read the first time a fallback search
    /// needs that file. Held through a search, so two searches never read a file twice.
    #[cfg(not(target_arch = "wasm32"))]
    coverage: Mutex<CoverageIndex>,
    /// Counts the font folder scans, so the coverage index notices a rescan, and a fallback
    /// chosen from an older catalog is not cached.
    #[cfg(not(target_arch = "wasm32"))]
    catalog_gen: AtomicU32,
}

impl FontDb {
    /// A database holding the bundled fonts, then the craft-fonts Japanese faces (Mincho first,
    /// so they are the fallback for Japanese text after the requested and bundled fonts), then the
    /// other craft-fonts faces: Simplified Chinese, for the ideographs the Japanese fonts lack, and
    /// Arabic, so Arabic and Persian text draws without system fonts (#1652) (all empty without
    /// `CRAFT_FONTS_DIR`), whose system font scan reads `font_dirs`.
    pub fn with_font_dirs(font_dirs: Vec<std::path::PathBuf>) -> Self {
        let others = crate::CRAFT_FONTS.iter().filter(|f| !f.scripts.contains(&"Jpan"));
        let craft = crate::japanese_document_fonts().into_iter().chain(others).map(|f| f.bytes);
        Self::with_static_fonts(font_dirs, BUNDLED.iter().copied().chain(craft))
    }

    fn with_static_fonts(font_dirs: Vec<std::path::PathBuf>, fonts: impl Iterator<Item = &'static [u8]>) -> Self {
        let mut faces = Vec::new();
        for data in fonts {
            for f in enumerate_faces(data, MAX_FILE_FACES) {
                if let Some(mut face) = make_face(FontBytes::Static(data), f.index, f.family, f.style, f.legacy, f.coords) {
                    face.local_names = f.local;
                    faces.push(Arc::new(face));
                }
            }
        }
        Self {
            faces: RwLock::new(faces),
            outlines: Mutex::new(HashMap::new()),
            hinted: Mutex::new(HashMap::new()),
            hinters: Mutex::new(HashMap::new()),
            fallbacks: RwLock::new(FallbackCache::default()),
            run_fallbacks: RwLock::new(RunFallbackCache::default()),
            #[cfg(not(target_arch = "wasm32"))]
            catalog: RwLock::new(Vec::new()),
            user: RwLock::new(user::UserFonts::default()),
            generation: AtomicU64::new(0),
            font_dirs,
            #[cfg(not(target_arch = "wasm32"))]
            cataloged: std::sync::OnceLock::new(),
            #[cfg(not(target_arch = "wasm32"))]
            loading: Mutex::new(()),
            #[cfg(not(target_arch = "wasm32"))]
            sys: Mutex::new(SysFallback { enabled: true, ..Default::default() }),
            #[cfg(not(target_arch = "wasm32"))]
            searching: Mutex::new(()),
            #[cfg(not(target_arch = "wasm32"))]
            coverage: Mutex::new(CoverageIndex::default()),
            #[cfg(not(target_arch = "wasm32"))]
            catalog_gen: AtomicU32::new(0),
        }
    }

    /// Enable or disable the lazy system-font fallback for characters the loaded fonts lack
    /// (native only; on by default).
    pub fn set_system_fallback(&self, on: bool) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.sys.lock().unwrap_or_else(std::sync::PoisonError::into_inner).enabled = on;
        }
        // Misses remembered while it was off may be found now.
        self.drop_fallback_caches();
        #[cfg(target_arch = "wasm32")]
        let _ = on;
    }

    /// Forget the cached fallback choices (per character and per run), so the next lookups search
    /// again.
    fn drop_fallback_caches(&self) {
        self.fallbacks.write().unwrap_or_else(std::sync::PoisonError::into_inner).map.clear();
        *self.run_fallbacks.write().unwrap_or_else(std::sync::PoisonError::into_inner) = RunFallbackCache::default();
    }

    /// Process-wide database: the bundled fonts, then the installed system fonts, cataloged the
    /// first time a lookup by family name needs them (or ahead of time by
    /// [`FontDb::scan_in_background`]).
    pub fn global() -> &'static FontDb {
        GLOBAL.get_or_init(|| FontDb::with_font_dirs(system_font_dirs()))
    }

    /// Initialize a test process with only the repository's pinned bundled fonts: no optional
    /// craft-fonts, user fonts or system font directories. Call before any global font lookup.
    /// Returns false if a normal global database was already initialized; never replaces it.
    /// Repeated/concurrent calls are safe. Merely enabling `test-support` changes nothing.
    #[cfg(feature = "test-support")]
    pub fn init_test_fonts() -> bool {
        static INIT: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *INIT.get_or_init(|| {
            let mut installed = false;
            GLOBAL.get_or_init(|| {
                installed = true;
                let db = Self::with_static_fonts(Vec::new(), BUNDLED.iter().copied());
                db.set_system_fallback(false);
                db
            });
            installed
        })
    }

    fn read_faces(&self) -> std::sync::RwLockReadGuard<'_, Vec<Arc<FontFace>>> {
        self.faces.read().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The system font catalog, scanned first if it hasn't been yet.
    #[cfg(not(target_arch = "wasm32"))]
    fn read_catalog(&self) -> std::sync::RwLockReadGuard<'_, Vec<CatalogEntry>> {
        self.ensure_catalog();
        self.catalog.read().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
<<<<<<< ours
=======

    /// Family names available (loaded plus cataloged system fonts), sorted and deduplicated. Like
    /// Word's font list, this holds each face's legacy family name too ("Roboto Light", "Inter
    /// SemiBold"), which [`FontDb::face`] resolves to that face.
    pub fn families(&self) -> Vec<String> {
        let mut v: Vec<String> = self.read_faces().iter().flat_map(|f| [f.family.clone(), f.legacy_family.clone()]).collect();
        #[cfg(not(target_arch = "wasm32"))]
        v.extend(self.read_catalog().iter().flat_map(|c| [c.family.clone(), c.legacy.clone()]));
        v.sort_by_key(|a| a.to_lowercase());
        v.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        v
    }

    /// The installed Chinese, Japanese and Korean families (English names), for the Font dialog's
    /// Asian text font list.
    pub fn east_asian_families(&self) -> Vec<String> {
        let mut v: Vec<String> = self.read_faces().iter().filter(|f| f.is_east_asian()).map(|f| f.family.clone()).collect();
        #[cfg(not(target_arch = "wasm32"))]
        v.extend(self.read_catalog().iter().filter(|c| c.east_asian).map(|c| c.family.clone()));
        v.sort_by_key(|a| a.to_lowercase());
        v.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        v
    }

    /// Every family's name in the interface language `lang` (`zh-hans`, `zh-hant`, `ja`…), as
    /// (English name, localized name) pairs: SimSun is 宋体 in Simplified Chinese. Families without
    /// a name in that language are left out.
    pub fn localized_names(&self, lang: &str) -> Vec<(String, String)> {
        let mut v: Vec<(String, String)> = Vec::new();
        let mut add = |names: &[LocalName]| {
            for n in names.iter().filter(|n| name_language_matches(lang, &n.lang)) {
                if !v.iter().any(|(e, _)| e.eq_ignore_ascii_case(&n.english)) {
                    v.push((n.english.clone(), n.name.clone()));
                }
            }
        };
        for f in self.read_faces().iter() {
            add(&f.local_names);
        }
        #[cfg(not(target_arch = "wasm32"))]
        for c in self.read_catalog().iter() {
            add(&c.local);
        }
        v
    }

    /// [`FontDb::families`] as the font list shows them in the interface language `lang`: each
    /// family that has a name in that language by that name (宋体, 微软雅黑 in Simplified Chinese),
    /// the others by their English names. Lookups accept either name.
    pub fn families_in(&self, lang: &str) -> Vec<String> {
        let local: HashMap<String, String> = self.localized_names(lang).into_iter().map(|(e, l)| (e.to_lowercase(), l)).collect();
        let mut v: Vec<String> = self.families().into_iter().map(|f| local.get(&f.to_lowercase()).cloned().unwrap_or(f)).collect();
        v.sort_by_key(|a| a.to_lowercase());
        v.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        v
    }

    /// The English family a localized family name stands for (宋体 → SimSun), when no face has
    /// `family` as its English name. `None` for names no font has.
    pub fn english_family(&self, family: &str) -> Option<String> {
        let hit = |names: &[LocalName]| names.iter().find(|n| n.name.eq_ignore_ascii_case(family)).map(|n| n.english.clone());
        if let Some(e) = self.read_faces().iter().find_map(|f| hit(&f.local_names)) {
            return Some(e);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(e) = self.read_catalog().iter().find_map(|c| hit(&c.local)) {
            return Some(e);
        }
        None
    }

    /// Style names available for `family` (Regular first, then by weight). For a legacy family
    /// name ("Roboto Light"), the styles of the faces it names ("Light", "Light Italic"); for a
    /// localized name (宋体), those of the family it names.
    pub fn styles(&self, family: &str) -> Vec<String> {
        let v = self.styles_named(family);
        match self.english_family(family) {
            Some(en) if v.is_empty() => self.styles_named(&en),
            _ => v,
        }
    }

    fn styles_named(&self, family: &str) -> Vec<String> {
        let mut v: Vec<(bool, f32, String)> = Vec::new();
        for legacy in [false, true] {
            let named = |typographic: &str, legacy_name: &str| (if legacy { legacy_name } else { typographic }).eq_ignore_ascii_case(family);
            v.extend(
                self.read_faces()
                    .iter()
                    .filter(|f| named(&f.family, &f.legacy_family) && !f.style.contains('{'))
                    .map(|f| (f.italic, f.weight, f.style.clone())),
            );
            #[cfg(not(target_arch = "wasm32"))]
            for c in self.read_catalog().iter() {
                if named(&c.family, &c.legacy) && !v.iter().any(|(_, _, s)| s.eq_ignore_ascii_case(&c.style)) {
                    v.push((style_italic(&c.style), style_weight(&c.style), c.style.clone()));
                }
            }
            if !v.is_empty() {
                break;
            }
        }
        v.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
        v.dedup_by(|a, b| a.2 == b.2);
        v.into_iter().map(|t| t.2).collect()
    }

    /// Add a user font (TTF/OTF/TTC bytes). Returns the number of faces added (0 if unparseable or
    /// every face was already present).
    pub fn add_font(&self, bytes: Vec<u8>) -> usize {
        self.add_fonts(vec![(bytes, None)])
    }

    /// Add the faces of several font files at once: lookups see all of them or none, never a
    /// family with only some of its styles (which would resolve, and be cached as, the wrong
    /// face). A file given a `name` its faces don't go by (a document's font table's, see
    /// [`FontDb::add_document_fonts`]) has them go by that name instead. Faces already present
    /// (same family and style) are skipped. Returns how many were added.
    fn add_fonts(&self, files: Vec<(Vec<u8>, Option<String>)>) -> usize {
        let mut new = Vec::new();
        for (bytes, name) in files {
            let data = Arc::new(bytes);
            let name: Option<String> = name.map(|n| n.trim().chars().take(MAX_FAMILY_NAME).collect()).filter(|n: &String| !n.is_empty());
            for f in enumerate_faces(&data, MAX_FILE_FACES) {
                if let Some(mut face) = make_face(FontBytes::Owned(data.clone()), f.index, f.family, f.style, f.legacy, f.coords) {
                    face.local_names = f.local;
                    if let Some(n) = name.as_deref().filter(|n| !face.named(n) && !face.local_names.iter().any(|l| l.name.eq_ignore_ascii_case(n))) {
                        face.family = n.to_string();
                        face.legacy_family = n.to_string();
                    }
                    new.push(Arc::new(face));
                }
            }
        }
        let mut faces = self.faces.write().unwrap_or_else(std::sync::PoisonError::into_inner);
        // Indexed: a document's fonts may add hundreds of faces to thousands (#3716).
        let key = |f: &FontFace| (f.family.to_ascii_lowercase(), f.style.to_ascii_lowercase());
        let mut present: std::collections::HashSet<_> = faces.iter().map(|g| key(g)).collect();
        let mut added = 0;
        for f in new {
            if present.insert(key(&f)) {
                faces.push(f);
                added += 1;
            }
        }
        added
    }

    /// Catalog the installed fonts unless that has been done: the first caller scans the font
    /// folders, any other waits for that scan to finish.
    #[cfg(not(target_arch = "wasm32"))]
    fn ensure_catalog(&self) {
        self.cataloged.get_or_init(|| {
            self.scan_font_dirs();
        });
    }

    /// Catalog the installed fonts on a background thread, so the first lookup by family name
    /// (opening a file, the font menus) doesn't wait for the scan. A no-op once they are
    /// cataloged, and on wasm.
    pub fn scan_in_background(&'static self) {
        #[cfg(not(target_arch = "wasm32"))]
        if self.cataloged.get().is_none() {
            // A failed spawn leaves the scan to the first lookup that needs it.
            let _ = std::thread::Builder::new().name("font-scan".into()).spawn(move || self.ensure_catalog());
        }
    }

    /// Scan the font folders again (fonts installed or removed since), cataloging the faces
    /// found (native only). Font data is loaded when a cataloged family is first resolved.
    /// Returns the number of faces cataloged.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn load_system_fonts(&self) -> usize {
        // The first scan, or a rescan once it is done (never both at once).
        let mut first = None;
        self.cataloged.get_or_init(|| first = Some(self.scan_font_dirs()));
        first.unwrap_or_else(|| self.scan_font_dirs())
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn scan_font_dirs(&self) -> usize {
        let mut found = Vec::new();
        let mut stack = self.font_dirs.clone();
        // Each folder once, however links lead back to it.
        let mut visited = std::collections::HashSet::new();
        while let Some(d) = stack.pop() {
            if !visited.insert(std::fs::canonicalize(&d).unwrap_or_else(|_| d.clone())) {
                continue;
            }
            let Ok(rd) = std::fs::read_dir(&d) else { continue };
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                    continue;
                }
                let ext = p.extension().and_then(std::ffi::OsStr::to_str).map(str::to_ascii_lowercase);
                if !matches!(ext.as_deref(), Some("ttf" | "otf" | "ttc" | "otc")) {
                    continue;
                }
                for f in file_face_names(&p) {
                    found.push(CatalogEntry {
                        family: f.family,
                        style: f.style,
                        legacy: f.legacy,
                        full_name: f.full_name,
                        postscript: f.postscript,
                        local: f.local,
                        east_asian: f.east_asian,
                        path: p.clone(),
                    });
                }
            }
        }
        let n = found.len();
        log::debug!("cataloged {n} system font faces");
        *self.catalog.write().unwrap_or_else(std::sync::PoisonError::into_inner) = found;
        self.catalog_gen.fetch_add(1, Ordering::AcqRel);
        n
    }

    /// Load the files of the installed `family`: the whole typographic family, also when asked for
    /// by a legacy name ("Roboto Light" loads Roboto), so a family never loads with only some of
    /// its styles. Returns whether any face was added.
    #[cfg(not(target_arch = "wasm32"))]
    fn load_cataloged(&self, family: &str) -> bool {
        let _loading = self.loading.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        // Another lookup may have loaded it while this one waited.
        if self.is_loaded(family) {
            return true;
        }
        let paths = self.family_paths(family);
        let files = paths.iter().filter_map(|p| std::fs::read(p).ok()).map(|b| (b, None)).collect();
        let added = self.add_fonts(files) > 0;
        // The fallback searches' index: these files are loaded fonts now.
        let mut index = self.coverage.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        for file in index.files.iter_mut().filter(|f| paths.contains(&f.path)) {
            file.used = true;
        }
        index.loaded.extend(paths);
        added
    }

    /// The cataloged files holding `family`'s faces (by typographic, legacy or full name), sorted.
    #[cfg(not(target_arch = "wasm32"))]
    fn family_paths(&self, family: &str) -> Vec<std::path::PathBuf> {
        let cat = self.read_catalog();
        let families: Vec<&str> = cat
            .iter()
            .filter(|c| {
                c.family.eq_ignore_ascii_case(family)
                    || c.legacy.eq_ignore_ascii_case(family)
                    || c.full_name.as_ref().is_some_and(|n| n.eq_ignore_ascii_case(family))
                    || c.postscript.as_ref().is_some_and(|n| n.eq_ignore_ascii_case(family))
            })
            .map(|c| c.family.as_str())
            .collect();
        let mut p: Vec<_> = cat.iter().filter(|c| families.iter().any(|f| c.family.eq_ignore_ascii_case(f))).map(|c| c.path.clone()).collect();
        p.sort();
        p.dedup();
        p
    }

    /// Resolve a family + style to a face, falling back to the closest style of the family, then to
    /// Source Sans 3 Regular. `family` is a typographic family ("Roboto") or a face's legacy family
    /// name ("Roboto Light", whose styles are Light and Light Italic). Installed system fonts are
    /// found by name whatever ran before. An exact full or PostScript name selects its face.
    pub fn face(&self, family: &str, style: &str) -> Arc<FontFace> {
        if let Some(f) = self.find(family, style) {
            return f;
        }
        // Look again even when this load added nothing: another thread may have just loaded it.
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.load_cataloged(family);
            if let Some(f) = self.find(family, style) {
                return f;
            }
        }
        // A localized family name (宋体 → SimSun).
        if let Some(en) = self.english_family(family).filter(|en| !en.eq_ignore_ascii_case(family)) {
            if let Some(f) = self.find(&en, style) {
                return f;
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                self.load_cataloged(&en);
                if let Some(f) = self.find(&en, style) {
                    return f;
                }
            }
        }
        self.find(FALLBACK_FAMILY, style)
            .or_else(|| self.find(FALLBACK_FAMILY, "Regular"))
            .or_else(|| self.read_faces().first().cloned())
            .unwrap_or_else(last_resort_face)
    }

    /// The face a font list entry draws `family`'s name in: its Regular face (or the closest
    /// style), without loading the family (#848). A loaded family's face is shared; an installed
    /// one is read into a face of its own that the database doesn't keep, so its data is freed when
    /// the caller drops it. Browsing the font list (hundreds of families) then costs no lasting
    /// memory; only fonts actually used load for good. `None` when no font has that name, or its
    /// file is too large to read just for a preview.
    pub fn preview_face(&self, family: &str) -> Option<Arc<FontFace>> {
        if let Some(f) = self.find(family, "Regular") {
            return Some(f);
        }
        let english = self.english_family(family).filter(|en| !en.eq_ignore_ascii_case(family));
        if let Some(f) = english.as_deref().and_then(|en| self.find(en, "Regular")) {
            return Some(f);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(f) = self.unshared_face(family).or_else(|| english.as_deref().and_then(|en| self.unshared_face(en))) {
            return Some(f);
        }
        None
    }

    /// The installed `family`'s face closest to Regular, read from its file into a face the
    /// database doesn't keep (see [`FontDb::preview_face`]).
    #[cfg(not(target_arch = "wasm32"))]
    fn unshared_face(&self, family: &str) -> Option<Arc<FontFace>> {
        let (path, fam, style) = {
            let cat = self.read_catalog();
            let mut cands: Vec<&CatalogEntry> = cat.iter().filter(|c| c.family.eq_ignore_ascii_case(family)).collect();
            if cands.is_empty() {
                cands = cat.iter().filter(|c| c.legacy.eq_ignore_ascii_case(family)).collect();
            }
            let score = |c: &CatalogEntry| {
                if matches!(norm(&c.style).as_str(), "regular" | "normal" | "book" | "roman") {
                    -1.0
                } else {
                    (style_weight(&c.style) - 400.0).abs() + if style_italic(&c.style) { 1000.0 } else { 0.0 }
                }
            };
            let best = cands.into_iter().min_by(|a, b| score(a).total_cmp(&score(b)))?;
            (best.path.clone(), best.family.clone(), best.style.clone())
        };
        let data = Arc::new(read_fallback_file(&path)?);
        let found = enumerate_faces(&data, MAX_FILE_FACES)
            .into_iter()
            .find(|f| f.family.eq_ignore_ascii_case(&fam) && f.style.eq_ignore_ascii_case(&style))?;
        let mut face = make_face(FontBytes::Owned(data), found.index, found.family, found.style, found.legacy, found.coords)?;
        face.local_names = found.local;
        Some(Arc::new(face))
    }

    /// Bytes of font data held by loaded faces (each file once; compiled-in fonts not counted).
    /// It grows as families load for use; font list previews leave it as is (#848).
    pub fn loaded_font_bytes(&self) -> usize {
        let mut seen: Vec<*const Vec<u8>> = Vec::new();
        let mut total = 0usize;
        for f in self.read_faces().iter() {
            if let FontBytes::Owned(d) = &f.bytes {
                let p = Arc::as_ptr(d);
                if !seen.contains(&p) {
                    seen.push(p);
                    total = total.saturating_add(d.len());
                }
            }
        }
        total
    }

    /// Is `family` available (loaded, or installed on the system)? English and localized family
    /// names and exact full or PostScript face names count.
    pub fn has_family(&self, family: &str) -> bool {
        if self.is_loaded(family) {
            return true;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.read_catalog().iter().any(|c| {
            c.family.eq_ignore_ascii_case(family)
                || c.legacy.eq_ignore_ascii_case(family)
                || c.full_name.as_ref().is_some_and(|n| n.eq_ignore_ascii_case(family))
                || c.postscript.as_ref().is_some_and(|n| n.eq_ignore_ascii_case(family))
        }) {
            return true;
        }
        self.english_family(family).is_some()
    }

    /// Is a face named `family` (typographic, legacy, full or PostScript) loaded?
    pub fn is_loaded(&self, family: &str) -> bool {
        self.read_faces().iter().any(|f| f.named(family))
    }

    /// A variable font's axes: (tag, name, min, default, max), empty for static fonts.
    pub fn axes(&self, family: &str, style: &str) -> Vec<(String, String, f32, f32, f32)> {
        let face = self.face(family, base_style(style));
        let Some(f) = face.skrifa() else { return vec![] };
        f.axes()
            .iter()
            .map(|a| {
                let tag = String::from_utf8_lossy(&a.tag().to_be_bytes()).to_string();
                let name = f.localized_strings(a.name_id()).english_or_first().map(|s| s.to_string()).unwrap_or_else(|| tag.clone());
                (tag, name, a.min_value(), a.default_value(), a.max_value())
            })
            .collect()
    }

    /// `Style {wght:650,wdth:90}`: the named style's font at those axis values, made on first use.
    fn instance(&self, family: &str, style: &str) -> Option<Arc<FontFace>> {
        let open = style.find('{')?;
        let base = self.find(family, style[..open].trim())?;
        if base.skrifa().is_none_or(|f| f.axes().is_empty()) {
            return Some(base);
        }
        let mut coords = base.coords.clone();
        for kv in style[open + 1..].trim_end_matches('}').split(',') {
            let (k, v) = kv.split_once(':')?;
            let k = k.trim().as_bytes();
            let v: f32 = v.trim().parse().ok()?;
            if k.len() != 4 {
                return None;
            }
            let tag = [k[0], k[1], k[2], k[3]];
            match coords.iter_mut().find(|(t, _)| *t == tag) {
                Some(c) => c.1 = v,
                None => coords.push((tag, v)),
            }
        }
        let mut f = make_face(base.bytes.clone(), base.index, base.family.clone(), style.to_string(), base.legacy_family.clone(), coords)?;
        f.local_names = base.local_names.clone();
        let f = Arc::new(f);
        self.faces.write().unwrap_or_else(std::sync::PoisonError::into_inner).push(f.clone());
        Some(f)
    }

    fn find(&self, family: &str, style: &str) -> Option<Arc<FontFace>> {
        if style.contains('{') {
            {
                let faces = self.read_faces();
                if let Some(f) = faces.iter().find(|f| f.named(family) && f.style == style) {
                    return Some(f.clone());
                }
            }
            return self.instance(family, style);
        }
        let faces = self.read_faces();
        let mut cands: Vec<&Arc<FontFace>> = faces.iter().filter(|f| f.family.eq_ignore_ascii_case(family)).collect();
        if cands.is_empty() {
            // A legacy family name: choose among the faces it names (bold and italic as usual).
            cands = faces.iter().filter(|f| f.legacy_family.eq_ignore_ascii_case(family)).collect();
        }
        if cands.is_empty() {
            // Exact full names keep precedence over PostScript aliases; either selects one face.
            return faces
                .iter()
                .find(|f| f.full_name.as_ref().is_some_and(|n| n.eq_ignore_ascii_case(family)))
                .or_else(|| faces.iter().find(|f| f.postscript.as_ref().is_some_and(|n| n.eq_ignore_ascii_case(family))))
                .cloned();
        }
        let ns = norm(style);
        if let Some(f) = cands.iter().find(|f| norm(&f.style) == ns) {
            return Some((*f).clone());
        }
        let (tw, ti) = (style_weight(style), style_italic(style));
        cands
            .iter()
            .min_by(|a, b| {
                let sa = (a.weight - tw).abs() + if a.italic != ti { 1000.0 } else { 0.0 };
                let sb = (b.weight - tw).abs() + if b.italic != ti { 1000.0 } else { 0.0 };
                sa.total_cmp(&sb)
            })
            .map(|f| (*f).clone())
    }

    /// First face (fallback family first, then load order) that covers `c`; on native, system
    /// fonts are cataloged and loaded lazily the first time no loaded face covers a character.
    pub fn fallback_for(&self, c: char, exclude: u32) -> Option<Arc<FontFace>> {
        self.fallback_styled(c, exclude, false, false)
    }

    /// [`Self::fallback_for`], preferring a bold and/or italic face of the chosen family (so
    /// bold Persian text in a font without Persian letters stays bold).
    pub fn fallback_styled(&self, c: char, exclude: u32, bold: bool, italic: bool) -> Option<Arc<FontFace>> {
        let base = self.cached_fallback(c, exclude)?;
        if !bold && !italic {
            return Some(base);
        }
        let style = match (bold, italic) {
            (true, true) => "Bold Italic",
            (true, false) => "Bold",
            _ => "Italic",
        };
        let styled = self.face(&base.family, style);
        Some(if styled.family.eq_ignore_ascii_case(&base.family) && styled.covers(c) && styled.id != exclude { styled } else { base })
    }

    /// The fallback search, cached per (character, excluded face) until more faces load.
    fn cached_fallback(&self, c: char, exclude: u32) -> Option<Arc<FontFace>> {
        let n = self.read_faces().len();
        {
            let cache = self.fallbacks.read().unwrap_or_else(std::sync::PoisonError::into_inner);
            if cache.faces == n
                && let Some(hit) = cache.map.get(&(c, exclude))
            {
                return hit.clone();
            }
        }
        let (found, n) = self.search_fallback(c, exclude);
        // Keyed by the face count the answer was chosen from (a system fallback may have loaded
        // fonts, and another thread may have loaded more since: an answer from before that load
        // is returned but not cached under the new count).
        if n != self.read_faces().len() {
            return found;
        }
        let mut cache = self.fallbacks.write().unwrap_or_else(std::sync::PoisonError::into_inner);
        if cache.faces != n || cache.map.len() >= FALLBACK_CACHE_MAX {
            cache.map.clear();
            cache.faces = n;
        }
        cache.map.insert((c, exclude), found.clone());
        found
    }

    /// The fallback face for `c`, and the number of loaded faces it was chosen from.
    fn search_fallback(&self, c: char, exclude: u32) -> (Option<Arc<FontFace>>, usize) {
        if let Some(face) = self.circle_fallback(c, exclude) {
            return (Some(face), self.read_faces().len());
        }
        let (found, n) = self.loaded_fallback(c, exclude);
        if found.is_some() {
            return (found, n);
        }
        self.system_search(c, exclude)
    }

    fn circle_fallback(&self, c: char, exclude: u32) -> Option<Arc<FontFace>> {
        if c != '\u{25CF}' {
            return None;
        }
        // Word uses this text face for an uncovered black circle, before a UI sans.
        const FAMILY: &str = "Times New Roman";
        let find = || self.find(FAMILY, "Regular").filter(|f| f.id != exclude && f.covers(c));
        if let Some(face) = find() {
            return Some(face);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let enabled = self.sys.lock().unwrap_or_else(std::sync::PoisonError::into_inner).enabled;
            if enabled {
                self.load_cataloged(FAMILY);
            }
        }
        find()
    }

    /// [`Self::search_fallback`] when no loaded face covers `c`: load a system font that does,
    /// one search at a time.
    #[cfg(not(target_arch = "wasm32"))]
    fn system_search(&self, c: char, exclude: u32) -> (Option<Arc<FontFace>>, usize) {
        let _searching = self.searching.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        // A search that held the lock first may have loaded a font covering `c`: choose among the
        // loaded faces again before loading more.
        let (found, n) = self.loaded_fallback(c, exclude);
        if found.is_none() && self.system_fallback(c) {
            return self.loaded_fallback(c, exclude);
        }
        (found, n)
    }

    #[cfg(target_arch = "wasm32")]
    fn system_search(&self, _c: char, _exclude: u32) -> (Option<Arc<FontFace>>, usize) {
        (None, self.read_faces().len())
    }

    /// The best loaded face covering `c`, and the number of loaded faces it was chosen from.
    fn loaded_fallback(&self, c: char, exclude: u32) -> (Option<Arc<FontFace>>, usize) {
        let faces = self.read_faces();
        let mut order: Vec<&Arc<FontFace>> = faces.iter().filter(|f| f.id != exclude).collect();
        // Right-to-left letters prefer a font made for the script, so a word isn't split across
        // fonts (that breaks Arabic joining). Emoji prefer a colour emoji font.
        let rank = |f: &FontFace| {
            if crate::is_rtl(c) || arabic_block(c) {
                RTL_FALLBACKS.iter().position(|n| f.family.eq_ignore_ascii_case(n)).unwrap_or(RTL_FALLBACKS.len())
            } else if crate::is_emoji(c) {
                crate::fallback_rank(c, &f.family)
            } else {
                0
            }
        };
        // Complex scripts (Myanmar, Khmer, Indic…): a font with OpenType layout tables, preferring
        // the script's own families, so syllables reorder and stack (#604).
        let complex = crate::needs_layout_tables(c);
        let shaping = |f: &FontFace| if complex { (!f.has_layout_tables(), crate::fallback_rank(c, &f.family)) } else { (false, 0) };
        order.sort_by_key(|f| (rank(f), shaping(f), !f.family.eq_ignore_ascii_case(FALLBACK_FAMILY), f.italic, (f.weight - 400.0).abs() as i32));
        (order.into_iter().find(|f| f.covers(c)).cloned(), faces.len())
    }

    /// One fallback face for a run: the first face in the fallback order that covers **every**
    /// given character, so a whole run draws in a single face instead of mixing faces character
    /// by character. East Asian runs: a bundled Japanese Mincho for JIS-covered ideographs beside
    /// a Simplified-Chinese sans for the rest. A missing Thai font (#1549): the Thai letters in
    /// one face and the Latin letters and digits beside them in another, at another size; a Thai
    /// face covers them all, so the run is given every character, Latin ones included.
    /// Complex-script characters prefer the script's own families with OpenType layout tables, as
    /// [`Self::fallback_for`] does. Like it, a system font is loaded lazily the first time no
    /// loaded face covers a character. `None` when no single face covers them all, and the caller
    /// keeps the per-character fallback.
    ///
    /// Default-ignorables (variation selectors, joiners) take no glyph of their own: they neither
    /// choose a face nor disqualify one, so an emoji sequence can be given a colour emoji face
    /// even though that face maps no variation selector.
    ///
    /// Cached per (character set, excluded face, bold, italic) and dropped when the loaded faces
    /// change, like [`Self::fallback_for`], so relayout doesn't repeat the search.
    pub fn fallback_for_run(&self, chars: &[char], exclude: u32, bold: bool, italic: bool) -> Option<Arc<FontFace>> {
        let mut set: Vec<char> = chars.iter().copied().filter(|c| !crate::is_default_ignorable(*c)).collect();
        if set.is_empty() {
            return None;
        }
        set.sort_unstable();
        set.dedup();
        let key = (set, exclude, bold, italic);
        let n = self.read_faces().len();
        {
            let cache = self.run_fallbacks.read().unwrap_or_else(std::sync::PoisonError::into_inner);
            if cache.faces == n
                && let Some(hit) = cache.map.get(&key)
            {
                return hit.clone();
            }
        }
        // Keyed by the face count the search last looked at, not the count after it: a face loaded
        // meanwhile by another thread (one its search, or a family named by a document) must make
        // a miss count as stale, not as the answer for the new count.
        let (found, n) = self.search_run(&key.0, exclude, bold, italic);
        let mut cache = self.run_fallbacks.write().unwrap_or_else(std::sync::PoisonError::into_inner);
        if cache.faces != n || cache.map.len() >= RUN_FALLBACK_CACHE_MAX || cache.chars.saturating_add(key.0.len()) > RUN_FALLBACK_CACHE_CHARS {
            cache.map.clear();
            cache.faces = n;
            cache.chars = 0;
        }
        cache.chars = cache.chars.saturating_add(key.0.len());
        cache.map.insert(key, found.clone());
        found
    }

    /// A face drawing an emoji presentation sequence (`1️⃣`, `⚖️`, `👩‍💻`) as the one emoji it is:
    /// the first colour emoji family that maps every character of the sequence the shaper draws
    /// (the variation selectors and joiners are the shaper's own), else the run's fallback face.
    /// `None` when no loaded face covers the characters.
    ///
    /// Not cached: the colour families are tried first, a handful of lookups, and the run cache
    /// under them already keeps the search cheap.
    pub fn color_emoji_face(&self, chars: &[char], exclude: u32, bold: bool, italic: bool) -> Option<Arc<FontFace>> {
        let need: Vec<char> = chars.iter().copied().filter(|c| !c.is_control() && !c.is_whitespace() && !crate::is_default_ignorable(*c)).collect();
        if need.is_empty() {
            return None;
        }
        let style = match (bold, italic) {
            (true, true) => "Bold Italic",
            (true, false) => "Bold",
            (false, true) => "Italic",
            (false, false) => "Regular",
        };
        for family in crate::COLOR_EMOJI {
            let face = self.face(family, style);
            if face.family.eq_ignore_ascii_case(family) && need.iter().all(|c| face.covers(*c)) {
                return Some(face);
            }
        }
        self.fallback_for_run(&need, exclude, bold, italic)
    }

    /// The face for a run, and the number of loaded faces the search last chose from.
    fn search_run(&self, chars: &[char], exclude: u32, bold: bool, italic: bool) -> (Option<Arc<FontFace>>, usize) {
        #[cfg_attr(target_arch = "wasm32", allow(unused_mut))]
        let (mut base, mut checked) = self.loaded_covering(chars, exclude);
        #[cfg(not(target_arch = "wasm32"))]
        if base.is_none() {
            // A character no loaded face covers: load a system font for it, then retry (the run's
            // other characters may already be covered by loaded faces).
            for c in chars {
                if self.read_faces().iter().any(|f| f.id != exclude && f.covers(*c)) {
                    continue;
                }
                if self.system_fallback(*c) {
                    (base, checked) = self.loaded_covering(chars, exclude);
                    if base.is_some() {
                        break;
                    }
                }
            }
            // Each character has a face now, but the families a script prefers may lack the
            // run's other letters (Noto Sans Thai has no Latin): look for one installed font
            // that maps the whole run.
            if base.is_none() {
                // Look again even when this search loaded nothing: another thread's may just have
                // loaded the font (and taken its files off the index).
                self.indexed_run_fallback(chars);
                (base, checked) = self.loaded_covering(chars, exclude);
            }
        }
        let Some(base) = base else { return (None, checked) };
        if !bold && !italic {
            return (Some(base), checked);
        }
        let style = match (bold, italic) {
            (true, true) => "Bold Italic",
            (true, false) => "Bold",
            _ => "Italic",
        };
        let styled = self.face(&base.family, style);
        let face = if styled.family.eq_ignore_ascii_case(&base.family) && chars.iter().all(|c| styled.covers(*c)) && styled.id != exclude {
            styled
        } else {
            base
        };
        (Some(face), checked)
    }

    /// The first face in the fallback order that covers every char, and the number of loaded
    /// faces it was chosen from.
    fn loaded_covering(&self, chars: &[char], exclude: u32) -> (Option<Arc<FontFace>>, usize) {
        let faces = self.read_faces();
        let rtl = chars.iter().any(|c| crate::is_rtl(*c) || arabic_block(*c));
        // A complex-script character picks the families its script prefers (the lowest one: the
        // run's characters come sorted).
        let complex = chars.iter().copied().find(|c| crate::needs_layout_tables(*c));
        let found = fallback_order(&faces, exclude, rtl, complex).into_iter().find(|f| chars.iter().all(|c| f.covers(*c))).cloned();
        (found, faces.len())
    }

    /// Load a system font covering `c` (preferred fallback families first, then any cataloged
    /// file under 40 MB, found through the coverage index). Returns true if one was loaded.
    /// Misses are remembered.
    #[cfg(not(target_arch = "wasm32"))]
    fn system_fallback(&self, c: char) -> bool {
        if c.is_control() || c.is_whitespace() {
            return false;
        }
        {
            let sys = self.sys.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if !sys.enabled || sys.misses.contains(&c) {
                return false;
            }
        }
        let covered = |db: &FontDb| db.read_faces().iter().any(|f| f.covers(c));
        let cataloged: Vec<String> = self.read_catalog().iter().map(|e| e.family.clone()).collect();
        let rtl = crate::is_rtl(c) || arabic_block(c);
        let preferred = RTL_FALLBACKS.iter().filter(|_| rtl);
        for fam in crate::script_fallbacks(c).iter().chain(preferred).chain(SYSTEM_FALLBACKS.iter()) {
            // Each family is tried once: one that fails to load isn't read again per character.
            if self.is_loaded(fam) || !cataloged.iter().any(|f| f.eq_ignore_ascii_case(fam)) {
                continue;
            }
            if !self.sys.lock().unwrap_or_else(std::sync::PoisonError::into_inner).tried.insert(fam) {
                continue;
            }
            self.load_cataloged(fam);
            if covered(self) {
                return true;
            }
        }
        if self.indexed_fallback(c) {
            return true;
        }
        let mut sys = self.sys.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if sys.misses.len() >= SYS_MISSES_MAX {
            sys.misses.clear();
        }
        sys.misses.insert(c);
        false
    }

    /// Load the first cataloged font file (in path order) that maps `c`, reading each file not
    /// yet indexed as the search reaches it. Returns whether a loaded face now covers `c`.
    #[cfg(not(target_arch = "wasm32"))]
    fn indexed_fallback(&self, c: char) -> bool {
        self.load_indexed(&[c], false)
    }

    /// Load the family of the first cataloged font file (in path order) that maps every char of a
    /// run no loaded face covers whole: all its styles, as path order may reach the Bold file
    /// before the Regular.
    #[cfg(not(target_arch = "wasm32"))]
    fn indexed_run_fallback(&self, chars: &[char]) {
        if !self.sys.lock().unwrap_or_else(std::sync::PoisonError::into_inner).enabled || chars.iter().any(|c| c.is_control()) {
            return;
        }
        self.load_indexed(chars, true);
    }

    /// Load the cataloged font files (in path order) that map every char of `chars`, reading each
    /// file not yet indexed as the search reaches it, until a loaded face covers them all; with
    /// `whole_family`, each such file's family is loaded with it (whatever of it isn't loaded
    /// yet). A collection's faces only together may map them: the search then goes on. Returns
    /// whether a loaded face now covers them all.
    #[cfg(not(target_arch = "wasm32"))]
    fn load_indexed(&self, chars: &[char], whole_family: bool) -> bool {
        let covered = |db: &FontDb| db.read_faces().iter().any(|f| chars.iter().all(|c| f.covers(*c)));
        let cps: Vec<u32> = chars.iter().map(|c| u32::from(*c)).collect();
        let maps_all = |ranges: &[(u32, u32)]| cps.iter().all(|cp| ranges_hold(ranges, *cp));
        let mut index = self.coverage.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let generation = self.catalog_gen.load(Ordering::Acquire);
        if index.generation != Some(generation) {
            // A new scan (or the first search): keep what is known of files still installed.
            let mut known: HashMap<std::path::PathBuf, IndexedFile> =
                std::mem::take(&mut index.files).into_iter().map(|f| (f.path.clone(), f)).collect();
            let mut paths: Vec<std::path::PathBuf> =
                self.catalog.read().unwrap_or_else(std::sync::PoisonError::into_inner).iter().map(|e| e.path.clone()).collect();
            paths.sort();
            paths.dedup();
            let files = paths
                .into_iter()
                .map(|path| known.remove(&path).unwrap_or_else(|| IndexedFile { used: index.loaded.contains(&path), path, ranges: None }));
            index.files = files.collect();
            index.generation = Some(generation);
        }
        let CoverageIndex { files, reads, .. } = &mut *index;
        for i in 0..files.len() {
            let Some(file) = files.get_mut(i).filter(|f| !f.used) else { continue };
            let mut data = None;
            match &file.ranges {
                Some(r) if !maps_all(r) => continue,
                Some(_) => {}
                None => {
                    *reads += 1;
                    data = read_fallback_file(&file.path);
                    let ranges = data.as_deref().map(coverage_ranges).unwrap_or_default();
                    let hit = maps_all(&ranges);
                    file.ranges = Some(ranges);
                    if !hit {
                        continue;
                    }
                }
            }
            // The file maps them: load it (once; its faces are loaded fonts from now on).
            file.used = true;
            if whole_family && let Some(name) = self.read_catalog().iter().find(|e| e.path == file.path).map(|e| e.family.clone()) {
                // With the rest of its family not loaded yet: path order may reach the Bold file
                // before the Regular, and a single-character fallback may have loaded one style.
                let this = file.path.clone();
                let family = self.family_paths(&name);
                let mut load = Vec::new();
                for f in files.iter_mut().filter(|f| f.path == this || !f.used && family.contains(&f.path)) {
                    f.used = true;
                    load.push(f.path.clone());
                }
                let fonts: Vec<(Vec<u8>, Option<String>)> = load.iter().filter_map(|p| read_fallback_file(p)).map(|b| (b, None)).collect();
                *reads += fonts.len();
                if self.add_fonts(fonts) > 0 && covered(self) {
                    return true;
                }
                continue;
            }
            if data.is_none() {
                *reads += 1;
                data = read_fallback_file(&file.path);
            }
            if let Some(data) = data
                && self.add_font(data) > 0
                && covered(self)
            {
                return true;
            }
        }
        false
    }

    /// Glyph outline in font units, y-down (flipped), cached per (face, glyph).
    pub fn outline(&self, face: &FontFace, gid: u32) -> Arc<BezPath> {
        let key = (face.id, gid);
        if let Some(p) = self.outlines.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(&key) {
            return p.clone();
        }
        let p = Arc::new(face.glyph_outline(gid));
        let mut cache = self.outlines.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if cache.len() >= OUTLINE_CACHE_MAX {
            cache.clear();
        }
        cache.insert(key, p.clone());
        p
    }
}

/// Collects an outline flipped to y-down, keeping at most `room` path elements (`over` once it
/// had to drop one).
struct FlipPen {
    path: BezPath,
    room: usize,
    over: bool,
    /// Drawn with the face's TrueType interpreter.
    hinted: bool,
>>>>>>> theirs
}

#[cfg(test)]
<<<<<<< ours
pub(crate) mod tests;
=======
mod tests {
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn occasional_slow_hinted_glyphs_do_not_turn_hinting_off() {
        let off = |pattern: &[bool]| {
            let face =
                super::make_face(super::FontBytes::Static(super::BUNDLED[0]), 0, "T".into(), "Regular".into(), "T".into(), Vec::new()).unwrap();
            pattern.iter().position(|&slow| face.count_hinted(slow))
        };
        // A face slow throughout stops at the third strike.
        assert_eq!(off(&[true; 5]), Some(2));
        // Three draws slowed by a busy machine among many: hinting stays on.
        let mut busy = vec![false; 100];
        busy.extend([true; 3]);
        assert_eq!(off(&busy), None);
        // Slow glyphs spread among fast ones still stop it once they are one in 16.
        let spread: Vec<bool> = (0..64).map(|i| i % 8 == 7).collect();
        assert_eq!(off(&spread), Some(23));
    }
    #[test]
    #[ignore = "requires a locally licensed kaiu.ttf; set WORDCRAFT_TEST_KAI_FONT"]
    fn kai_contours_include_complete_character_body() {
        use kurbo::Shape;
        let path = std::env::var_os("WORDCRAFT_TEST_KAI_FONT").expect("set WORDCRAFT_TEST_KAI_FONT");
        let db = super::FontDb::with_font_dirs(vec![]);
        db.set_system_fallback(false);
        assert!(db.add_font(std::fs::read(path).unwrap()) > 0);
        let face = db.face("DFKai-SB", "Regular");
        assert_eq!(face.family, "DFKai-SB");
        for ch in ['中', '文', '契', '約'] {
            let outline = face.glyph_outline(face.glyph_for(ch));
            let bounds = outline.bounding_box();
            eprintln!("{ch}: {bounds:?}, upem={}", face.upem);
            assert!(bounds.width() > face.upem * 0.5, "{ch}: missing horizontal strokes");
            assert!(bounds.height() > face.upem * 0.5, "{ch}: missing vertical strokes");
            assert!(std::sync::Arc::ptr_eq(&db.outline(&face, face.glyph_for(ch)), &db.outline(&face, face.glyph_for(ch))));
        }
    }

    use super::*;

    #[test]
    #[cfg(all(unix, not(target_os = "macos"), not(target_arch = "wasm32")))]
    fn system_font_dirs_include_the_flatpak_host_folders() {
        // Inside a Flatpak, /usr/share/fonts is the runtime's: the host's fonts are under /run/host (#1937).
        let dirs = system_font_dirs();
        for d in ["/usr/share/fonts", "/run/host/fonts", "/run/host/local-fonts", "/run/host/user-fonts", "/run/host/user-fonts-legacy"] {
            assert!(dirs.contains(&std::path::PathBuf::from(d)), "{d} missing from {dirs:?}");
        }
    }

    #[test]
    fn a_capped_outline_is_refused_while_it_is_drawn() {
        // #3716 review: a colour glyph's clip outline stops growing at the payload left.
        let db = FontDb::with_font_dirs(Vec::new());
        db.set_system_fallback(false);
        let face = db.face(FALLBACK_FAMILY, "Regular");
        let gid = face.glyph_for('g');
        let whole = face.glyph_outline(gid);
        let n = whole.elements().len();
        assert!(n > 4, "{n}");
        assert_eq!(face.glyph_outline_capped(gid, n).as_ref().map(BezPath::elements), Some(whole.elements()));
        assert!(face.glyph_outline_capped(gid, n - 1).is_none());
        assert!(face.glyph_outline_capped(gid, 0).is_none());
    }

    #[test]
    fn run_fallback_is_cached_per_char_set() {
        let db = FontDb::with_font_dirs(Vec::new());
        db.set_system_fallback(false);
        let latin = db.face(FALLBACK_FAMILY, "Regular");
        let a = db.fallback_for_run(&['分', '类', '分'], latin.id(), false, false).map(|f| f.id());
        // The same set in another order (and without the repeat) is the same entry.
        assert_eq!(db.fallback_for_run(&['类', '分'], latin.id(), false, false).map(|f| f.id()), a);
        {
            let cache = db.run_fallbacks.read().unwrap();
            assert_eq!(cache.faces, db.read_faces().len());
            assert_eq!(cache.map.len(), 1);
            assert!(cache.map.contains_key(&(vec!['分', '类'], latin.id(), false, false)));
        }
        // Long hostile runs keep the cache bounded.
        let many: Vec<char> = (0x4E00u32..0x4E00 + 50_000).filter_map(char::from_u32).collect();
        for i in 0..30 {
            let _ = db.fallback_for_run(many.get(i..).unwrap_or(&[]), latin.id(), false, false);
        }
        let cache = db.run_fallbacks.read().unwrap();
        assert!(cache.chars <= RUN_FALLBACK_CACHE_CHARS, "{}", cache.chars);
        // Turning the system fallback on or off forgets remembered misses.
        drop(cache);
        db.set_system_fallback(false);
        assert!(db.run_fallbacks.read().unwrap().map.is_empty());
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn an_emoji_sequence_prefers_a_colour_emoji_face() {
        let db = FontDb::global();
        let colour = crate::COLOR_EMOJI.iter().find(|f| db.face(f, "Regular").family.eq_ignore_ascii_case(f)).copied();
        let Some(colour) = colour else {
            eprintln!("skipped: no colour emoji font installed");
            return;
        };
        let primary = db.face(FALLBACK_FAMILY, "Regular");
        // "1️⃣": the keycap is the digit and the enclosing mark; the variation selector takes no
        // glyph of its own, so a face that maps the two characters draws it as one emoji.
        let keycap: Vec<char> = "1\u{FE0F}\u{20E3}".chars().collect();
        let face = db.color_emoji_face(&keycap, primary.id(), false, false).expect("a colour emoji face");
        assert!(face.family.eq_ignore_ascii_case(colour), "{} is not {colour}", face.family);
        assert!(face.covers('1') && face.covers('\u{20E3}'));
        // The variation selector neither chooses a face nor disqualifies one.
        assert_eq!(
            db.fallback_for_run(&['1', '\u{FE0F}'], primary.id(), false, false).map(|f| f.id()),
            db.fallback_for_run(&['1'], primary.id(), false, false).map(|f| f.id())
        );
        // A text-presentation cluster is not an emoji sequence and keeps the ordinary fallback.
        assert!(!crate::emoji_sequence(&"\u{2764}\u{FE0E}".chars().collect::<Vec<_>>()));
    }

    /// The issue's run (#1549): Thai letters and digits, Latin letters, digits and the baht sign.
    const THAI_RUN: &str = "[D] น้ำ ค่ำ ปั้น ฝั่ง ปู่ ๑๒๓๔๕๖๗๘๙๐ ฿1,250.50";

    #[test]
    fn a_thai_run_with_latin_falls_back_to_one_face() {
        let db = FontDb::global();
        if db.fallback_for('น', 0).is_none() {
            eprintln!("skipped: no Thai font installed");
            return;
        }
        let latin = db.face(FALLBACK_FAMILY, "Regular");
        let chars: Vec<char> = THAI_RUN.chars().filter(|c| !c.is_whitespace()).collect();
        let f = db.fallback_for_run(&chars, latin.id(), false, false).expect("one face covers the run");
        assert_ne!(f.id, latin.id);
        for c in &chars {
            assert!(f.covers(*c), "{} covers {c}", f.family);
        }
        // A Thai font with OpenType tables, as the per-character fallback prefers.
        assert!(f.has_layout_tables(), "{} shapes Thai", f.family);
        // Without system fonts and without craft-fonts' Thai face (built in since craft-fonts
        // 3d9ab3a1) no bundled face covers Thai: the caller keeps the per-character path.
        let bundled = FontDb::with_font_dirs(Vec::new());
        bundled.set_system_fallback(false);
        let latin = bundled.face(FALLBACK_FAMILY, "Regular");
        // Expected from the embedded font list, not from the database under test.
        let thai_bundled = crate::CRAFT_FONTS.iter().any(|f| f.scripts.contains(&"Thai"));
        assert_eq!(bundled.fallback_for('น', 0).is_some(), thai_bundled);
        assert_eq!(bundled.fallback_for_run(&chars, latin.id(), false, false).is_some(), thai_bundled);
    }

    /// With only bundled Latin faces and no system fallback, a Thai run has no single covering face,
    /// so run-level fallback declines. This test asserts that `fallback_for_run` returns `None`; the
    /// caller's per-character path is not exercised here.
    #[test]
    fn a_run_without_a_covering_face_keeps_the_per_character_path() {
        // Use only this repository's Latin faces. Optional craft-fonts inputs can contain a
        // complete Thai face even when system font loading is disabled.
        let bundled = FontDb::with_font_dirs(Vec::new());
        bundled.faces.write().unwrap().retain(|face| BUNDLED.iter().any(|bytes| std::ptr::eq(face.data(), *bytes)));
        bundled.set_system_fallback(false);
        let latin = bundled.face(FALLBACK_FAMILY, "Regular");
        let chars: Vec<char> = THAI_RUN.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(!bundled.faces.read().unwrap().is_empty(), "the negative fixture retains real Latin faces");
        assert!(bundled.faces.read().unwrap().iter().all(|face| !face.covers('น')));
        assert!(bundled.fallback_for_run(&chars, latin.id(), false, false).is_none());
    }

    #[test]
    fn a_family_named_for_a_heavy_weight_is_that_heavy() {
        let face = |bytes: &'static [u8], family: &str| {
            make_face(FontBytes::Static(bytes), 0, family.into(), "Regular".into(), family.into(), Vec::new()).unwrap()
        };
        // The file says 400, as the core-fonts Arial Black does: bold must not embolden it again.
        assert_eq!(face(BUNDLED[0], "Arial Black").weight, 900.0);
        assert_eq!(face(BUNDLED[0], "Franklin Gothic Heavy ").weight, 900.0);
        assert_eq!(face(BUNDLED[0], "Segoe UI ExtraBold").weight, 800.0);
        assert_eq!(face(BUNDLED[0], "Blackadder ITC").weight, 400.0);
        assert_eq!(face(BUNDLED[0], "Arial").weight, 400.0);
        // A file that already says it is heavy keeps its own weight (Lato Heavy is 800, not 900).
        assert_eq!(face(BUNDLED[1], "Source Sans 3 Heavy").weight, 600.0);
    }

    #[test]
    fn legacy_family_keeps_the_style_words_that_are_not_regular_bold_or_italic() {
        for (family, style, legacy) in [
            ("Roboto", "Regular", "Roboto"),
            ("Roboto", "Bold Italic", "Roboto"),
            ("Roboto", "italic", "Roboto"),
            ("Roboto", "Light", "Roboto Light"),
            ("Roboto", "Light Italic", "Roboto Light"),
            ("Roboto", "Condensed Bold", "Roboto Condensed"),
            ("Inter", "SemiBold", "Inter SemiBold"),
            ("Inter", "ExtraBold  Italic", "Inter ExtraBold"),
            ("Inter", "Medium {wght:520}", "Inter Medium"),
            ("Inter", "", "Inter"),
        ] {
            assert_eq!(legacy_family(family, style), legacy, "{family} {style}");
        }
    }

    #[test]
    fn faces_are_found_by_their_legacy_family_name() {
        // Bundled static fonts whose name ID 1 differs from the typographic family (#219).
        let db = FontDb::with_font_dirs(vec![]);
        let families = db.families();
        for name in ["Inter", "Inter Medium", "Inter SemiBold", "Source Sans 3 Semibold", "Source Serif 4 Semibold"] {
            assert!(families.iter().any(|f| f == name), "{name} in {families:?}");
            assert!(db.has_family(name));
        }
        let semibold = db.face("Source Serif 4 Semibold", "Regular");
        assert_eq!((semibold.family.as_str(), semibold.style.as_str()), ("Source Serif 4", "Semibold"));
        assert_eq!(db.face("inter medium", "Regular").style, "Medium");
        assert_eq!(db.face("Inter SemiBold", "Regular").style, "SemiBold");
        // Bold and italic choose within the faces the legacy name covers; the family's own Bold
        // isn't one of them.
        assert_eq!(db.face("Source Serif 4 Semibold", "Bold").style, "Semibold");
        assert_eq!(db.face("Source Serif 4 Semibold", "Italic").style, "Semibold");
        assert_eq!(db.styles("Source Sans 3 Semibold"), ["Semibold"]);
        // The typographic family is unchanged.
        assert_eq!(db.face("Source Serif 4", "Bold").style, "Bold");
        assert_eq!(db.face("Source Serif 4", "Regular").style, "Regular");
        assert_eq!(db.face("Source Serif 4", "Regular").legacy_family, "Source Serif 4");
        // Not a name any face has.
        assert!(!db.has_family("Source Serif 4 Light"));
        assert_eq!(db.face("Source Serif 4 Light", "Regular").family, FALLBACK_FAMILY);
    }

    #[test]
    fn a_legacy_named_instance_with_axis_settings_is_made_once() {
        let db = FontDb::with_font_dirs(vec![]);
        let a = db.face("Inter Medium", "Medium {wght:520}");
        let b = db.face("Inter Medium", "Medium {wght:520}");
        assert_eq!(a.id(), b.id());
        assert_eq!(a.legacy_family, "Inter Medium");
    }

    #[test]
    fn full_names_select_exact_faces() {
        let db = FontDb::with_font_dirs(vec![]);
        for style in ["Regular", "Bold", "Italic", "Bold Italic"] {
            let expected = db.face("Source Serif 4", style);
            let f = expected.skrifa().unwrap();
            let full = name(&f, &[StringId::FULL_NAME]).unwrap();
            assert!(db.has_family(&full), "{full}");
            assert_eq!(db.face(&full, "Regular").id(), expected.id());
            let bold = if full == expected.family { db.face(&full, "Bold") } else { expected.clone() };
            assert_eq!(db.face(&full.to_ascii_lowercase(), "Bold").id(), bold.id());
        }
        assert!(!db.has_family("NotAFont Bold"));
        assert_eq!(db.face("Source Serif 4", "Regular").style, "Regular");
    }

    #[test]
    fn postscript_names_select_faces() {
        let db = FontDb::with_font_dirs(vec![]);
        for style in ["Regular", "Bold", "Italic", "Bold Italic"] {
            let expected = db.face("Source Serif 4", style);
            let f = expected.skrifa().unwrap();
            let ps = name(&f, &[StringId::POSTSCRIPT_NAME]).unwrap();
            assert!(db.has_family(&ps), "{ps}");
            let actual = db.face(&ps, "Regular");
            assert_eq!(actual.id(), expected.id(), "{ps}");
            assert_eq!(db.face(&ps.to_ascii_lowercase(), "Bold").id(), expected.id());
        }
        assert!(!db.has_family("NotAFont-Bold"));
        assert_eq!(db.face("Source Serif 4", "Regular").style, "Regular");
    }

    /// A variable font holding just `name` and `fvar` tables: family "Var Test", one `wght` axis
    /// and `instances` named instances, each with its own style name.
    fn variable_font(instances: u16) -> Vec<u8> {
        let mut names: Vec<(u16, String)> = vec![(1, "Var Test".into()), (2, "Regular".into())];
        names.extend((0..instances).map(|i| (256 + i, format!("Style {i}"))));
        let mut name = vec![0, 0];
        name.extend_from_slice(&(names.len() as u16).to_be_bytes());
        name.extend_from_slice(&(6 + 12 * names.len() as u16).to_be_bytes());
        let mut strings = Vec::new();
        for (id, text) in &names {
            let utf16: Vec<u8> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
            for v in [3, 1, 0x409, *id, utf16.len() as u16, strings.len() as u16] {
                name.extend_from_slice(&v.to_be_bytes());
            }
            strings.extend(utf16);
        }
        name.extend(strings);
        let mut fvar = Vec::new();
        for v in [1u16, 0, 16, 2, 1, 20, instances, 8] {
            fvar.extend_from_slice(&v.to_be_bytes());
        }
        fvar.extend_from_slice(b"wght");
        for v in [100u32 << 16, 400 << 16, 900 << 16] {
            fvar.extend_from_slice(&v.to_be_bytes());
        }
        fvar.extend_from_slice(&[0, 0, 0, 2]); // flags, axisNameId
        for i in 0..instances {
            fvar.extend_from_slice(&(256 + i).to_be_bytes());
            fvar.extend_from_slice(&[0, 0]);
            fvar.extend_from_slice(&(400u32 << 16).to_be_bytes());
        }
        mini_font(&[(*b"fvar", fvar), (*b"name", name)])
    }

    /// A collection listing `font` `members` times.
    fn collection_of(font: &[u8], members: u32) -> Vec<u8> {
        let start = 12 + 4 * members;
        let mut out = b"ttcf\0\x01\0\0".to_vec();
        out.extend_from_slice(&members.to_be_bytes());
        for _ in 0..members {
            out.extend_from_slice(&start.to_be_bytes());
        }
        let mut font = font.to_vec();
        let tables = u16::from_be_bytes([font[4], font[5]]) as usize;
        for i in 0..tables {
            let at = 12 + 16 * i + 8;
            let offset = u32::from_be_bytes(font[at..at + 4].try_into().unwrap()) + start;
            font[at..at + 4].copy_from_slice(&offset.to_be_bytes());
        }
        out.extend(font);
        out
    }

    /// JetBrains Mono renamed "MingLiU JBMono" (a name the interpreter is required for), with its
    /// `maxp` twilight-zone size set to `twilight`.
    fn hint_reliant_font(twilight: u16) -> Vec<u8> {
        let mut data = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/fonts/JetBrainsMono-Regular.ttf")).unwrap();
        let utf16 = |s: &str| s.encode_utf16().flat_map(u16::to_be_bytes).collect::<Vec<u8>>();
        for (from, to) in [(utf16("JetBrains Mono"), utf16("MingLiU JBMono")), (b"JetBrains Mono".to_vec(), b"MingLiU JBMono".to_vec())] {
            while let Some(at) = data.windows(from.len()).position(|w| w == from) {
                data[at..at + to.len()].copy_from_slice(&to);
            }
        }
        let tables = u16::from_be_bytes([data[4], data[5]]) as usize;
        let entry = (0..tables).map(|i| 12 + 16 * i).find(|e| &data[*e..e + 4] == b"maxp").unwrap();
        let maxp = u32::from_be_bytes(data[entry + 8..entry + 12].try_into().unwrap()) as usize;
        data[maxp + 16..maxp + 18].copy_from_slice(&twilight.to_be_bytes());
        data
    }

    #[test]
    fn a_font_asking_for_huge_hinting_zones_is_drawn_unhinted() {
        // #3692: skrifa's budget counts instructions, not the points each one moves.
        let db = FontDb::with_font_dirs(vec![]);
        db.add_font(hint_reliant_font(660));
        let face = db.face("MingLiU JBMono", "Regular");
        assert_eq!(face.family, "MingLiU JBMono");
        assert!(face.hinter().is_some(), "a real font's zones are hinted");
        assert!(!face.glyph_outline(face.glyph_for('a')).elements().is_empty());
        let db = FontDb::with_font_dirs(vec![]);
        db.add_font(hint_reliant_font(u16::MAX));
        let face = db.face("MingLiU JBMono", "Regular");
        assert!(face.hinter().is_none(), "a huge twilight zone is not hinted");
        assert!(!face.glyph_outline(face.glyph_for('a')).elements().is_empty(), "drawn unhinted");
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn the_draw_that_turns_hinting_off_is_redrawn_unhinted_for_the_outline_cache() {
        // #3692: the glyph whose slow hinted draw trips the breaker may be misassembled; it must not be
        // what the outline cache keeps.
        let data = hint_reliant_font(660);
        let mut face = super::make_face(
            super::FontBytes::Owned(std::sync::Arc::new(data)),
            0,
            "MingLiU JBMono".into(),
            "Regular".into(),
            "MingLiU JBMono".into(),
            Vec::new(),
        )
        .unwrap();
        assert!(face.hinter().is_some());
        face.hint_strike = std::time::Duration::ZERO; // every hinted draw is slow
        let gid = face.glyph_for('a');
        assert!(face.draw_outline(gid, usize::MAX).hinted, "hinted while the breaker is closed");
        assert!(face.draw_outline(gid, usize::MAX).hinted);
        let tripping = face.draw_outline(gid, usize::MAX);
        assert!(face.hinting_off.load(std::sync::atomic::Ordering::Relaxed), "the third slow draw trips the breaker");
        assert!(!tripping.hinted, "the tripping draw is returned unhinted");
        assert!(!tripping.path.elements().is_empty());
        // And what the cache keeps is that outline.
        let db = FontDb::with_font_dirs(vec![]);
        assert_eq!(db.outline(&face, gid).elements(), tripping.path.elements());
    }

    #[test]
    fn named_instances_and_collection_members_are_capped() {
        // #3716: a file's faces are capped before they are built, however the file multiplies them.
        let font = variable_font(300);
        let faces = font_faces(&skrifa::FontRef::new(&font).unwrap(), 0);
        assert_eq!(faces.len(), MAX_FILE_FACES + 1, "one more than the cap, so a caller can tell");
        assert_eq!(faces[0].style, "Style 0");
        assert_eq!(enumerate_faces(&font, MAX_FILE_FACES).len(), MAX_FILE_FACES);
        // A million members, all the same font: read once, and no more than the cap.
        let started = std::time::Instant::now();
        let ttc = collection_of(BUNDLED[0], 1_000_000);
        let found = enumerate_faces(&ttc, MAX_FILE_FACES);
        assert_eq!(found.iter().map(|f| (f.family.as_str(), f.style.as_str())).collect::<Vec<_>>(), [(FALLBACK_FAMILY, "Regular")]);
        let db = FontDb::with_font_dirs(vec![]);
        assert_eq!(db.add_font(collection_of(&font, 1_000_000)), MAX_FILE_FACES);
        // A font the user adds is refused instead.
        assert!(matches!(db.install_font("v.ttf", &variable_font(300)), Err(user::UserFontError::Unusable(e)) if e.contains("more than 256")));
        // The face counts above are what tell the old code (a face per member) apart; the time
        // (under 0.1 s on a loaded machine) only backs up "read once", with room for a busy CI.
        assert!(started.elapsed() < std::time::Duration::from_secs(10), "{:?}", started.elapsed());
    }
}
>>>>>>> theirs
