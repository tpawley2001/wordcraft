use super::face::{FALLBACK_FAMILY, FontFace};
use super::fallback_data::{
    BALLOT_BOXES, DiagramFallbackKey, FALLBACK_CACHE_MAX, RTL_FALLBACKS, RUN_FALLBACK_CACHE_CHARS, RUN_FALLBACK_CACHE_MAX, arabic_block,
    fallback_order,
};
#[cfg(not(target_arch = "wasm32"))]
use super::fallback_data::{CoverageIndex, IndexedFile, SYS_MISSES_MAX, SYSTEM_FALLBACKS, file_stamp, ranges_hold, read_fallback_file};
use super::{Arc, FontDb};
#[cfg(not(target_arch = "wasm32"))]
use super::{HashMap, Ordering};

impl FontDb {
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
        Some(if styled.family.eq_ignore_ascii_case(&base.family) && styled_covers(&styled, &base, &[c]) && styled.id != exclude {
            styled
        } else {
            base
        })
    }

    /// The fallback search, cached per (character, excluded face) until more faces load, fonts
    /// are added or removed ([`FontDb::generation`]) or the system fonts are cataloged again.
    fn cached_fallback(&self, c: char, exclude: u32) -> Option<Arc<FontFace>> {
        let generation = self.catalog_generation();
        let fonts = self.generation();
        let n = self.read_faces().len();
        {
            let cache = self.fallbacks.read().unwrap_or_else(std::sync::PoisonError::into_inner);
            if cache.faces == n
                && cache.generation == fonts
                && let Some(hit) = cache.map.get(&(c, exclude))
            {
                return hit.clone();
            }
        }
        let (found, n) = self.search_fallback(c, exclude);
        // Keyed by the face count the answer was chosen from (a system fallback may have loaded
        // fonts, and another thread may have loaded more since: an answer from before that load
        // is returned but not cached under the new count). Likewise a font added or removed meanwhile.
        if n != self.read_faces().len() || fonts != self.generation() {
            return found;
        }
        let mut cache = self.fallbacks.write().unwrap_or_else(std::sync::PoisonError::into_inner);
        // Checked under the lock: a rescan or a font change counts itself before it drops the
        // caches, so an answer chosen before it is either refused here or dropped by it.
        if generation != self.catalog_generation() || fonts != self.generation() || n != self.read_faces().len() {
            return found;
        }
        if cache.faces != n || cache.generation != fonts || cache.map.len() >= FALLBACK_CACHE_MAX {
            cache.map.clear();
            cache.faces = n;
            cache.generation = fonts;
        }
        cache.map.insert((c, exclude), found.clone());
        found
    }

    /// The fallback face for `c`, and the number of loaded faces it was chosen from.
    fn search_fallback(&self, c: char, exclude: u32) -> (Option<Arc<FontFace>>, usize) {
        if let Some(face) = self.circle_fallback(c, exclude) {
            return (Some(face), self.read_faces().len());
        }
        if let Some((face, n)) = self.ballot_box_fallback(c, exclude) {
            return (Some(face), n);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if crate::is_rtl(c) || arabic_block(c) {
            self.load_rtl_fallbacks();
        }
        let (found, n) = self.loaded_fallback(c, exclude);
        if found.is_some() {
            return (found, n);
        }
        self.system_search(c, exclude)
    }

    /// How many times the system fonts have been cataloged: a fallback chosen under an older count
    /// is not cached (a rescan may have cataloged a family that ranks above it).
    fn catalog_generation(&self) -> u32 {
        #[cfg(not(target_arch = "wasm32"))]
        return self.catalog_gen.load(Ordering::Acquire);
        #[cfg(target_arch = "wasm32")]
        0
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

    /// A ballot box (☐ ☑ ☒, a check box's symbols) the face lacks: the first of the symbol faces
    /// ([`crate::word::SYMBOL`], in that order) that has all three, so a check box looks the same
    /// ticked and unticked (#7863). The UI fallback has ☐, drawn with a drop shadow, and ☑ but no
    /// ☒, which put a box's two states in different fonts. `None` when no listed face has all
    /// three: the ordinary fallback then. With the face, the number of loaded faces before the
    /// search: a face loaded during it (by it, or by another thread for a family it had passed)
    /// leaves that number behind, so the answer isn't cached for the new face list.
    fn ballot_box_fallback(&self, c: char, exclude: u32) -> Option<(Arc<FontFace>, usize)> {
        if !BALLOT_BOXES.contains(&c) {
            return None;
        }
        let n = self.read_faces().len();
        let all = |f: &Arc<FontFace>| f.id != exclude && BALLOT_BOXES.iter().all(|b| f.covers(*b));
        for family in crate::word::SYMBOL {
            if let Some(face) = self.find(family, "Regular").filter(all) {
                return Some((face, n));
            }
            // An installed family is loaded only when its files map all three.
            #[cfg(not(target_arch = "wasm32"))]
            {
                let enabled = self.sys.lock().unwrap_or_else(std::sync::PoisonError::into_inner).enabled;
                if enabled && !self.is_loaded(family) && BALLOT_BOXES.iter().all(|b| self.family_maps(family, *b)) {
                    self.load_cataloged(family);
                    if let Some(face) = self.find(family, "Regular").filter(all) {
                        return Some((face, n));
                    }
                }
            }
        }
        None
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
    /// change or the system fonts are cataloged again, like [`Self::fallback_for`], so relayout
    /// doesn't repeat the search.
    pub fn fallback_for_run(&self, chars: &[char], exclude: u32, bold: bool, italic: bool) -> Option<Arc<FontFace>> {
        let mut set: Vec<char> = chars.iter().copied().filter(|c| !crate::is_default_ignorable(*c)).collect();
        if set.is_empty() {
            return None;
        }
        set.sort_unstable();
        set.dedup();
        let key = (set, exclude, bold, italic);
        let generation = self.catalog_generation();
        let fonts = self.generation();
        let n = self.read_faces().len();
        {
            let cache = self.run_fallbacks.read().unwrap_or_else(std::sync::PoisonError::into_inner);
            if cache.faces == n
                && cache.generation == fonts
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
        // A rescan or a font added or removed since the search began: not cached (see
        // `cached_fallback`).
        if generation != self.catalog_generation() || fonts != self.generation() {
            return found;
        }
        if cache.faces != n
            || cache.generation != fonts
            || cache.map.len() >= RUN_FALLBACK_CACHE_MAX
            || cache.chars.saturating_add(key.0.len()) > RUN_FALLBACK_CACHE_CHARS
        {
            cache.map.clear();
            cache.faces = n;
            cache.generation = fonts;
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
        // Right-to-left text: the ranked families loaded first, as in `search_fallback`, or a
        // loaded face that covers the whole run would win by what loaded before it (#4300).
        #[cfg(not(target_arch = "wasm32"))]
        if chars.iter().any(|c| crate::is_rtl(*c) || arabic_block(*c)) {
            self.load_rtl_fallbacks();
        }
        // A run of ballot boxes draws in their one face, as each of them alone does (#7863).
        let ballot = chars.first().filter(|_| chars.iter().all(|c| BALLOT_BOXES.contains(c))).and_then(|c| self.ballot_box_fallback(*c, exclude));
        #[cfg_attr(target_arch = "wasm32", allow(unused_mut))]
        let (mut base, mut checked) = match ballot {
            Some((face, n)) => (Some(face), n),
            None => self.loaded_covering(chars, exclude),
        };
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
        #[cfg(test)]
        if let Some(hook) = self.run_style_hook.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take() {
            hook(self);
        }
        let face = if styled.family.eq_ignore_ascii_case(&base.family) && styled_covers(&styled, &base, chars) && styled.id != exclude {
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

    /// One fallback face for every character a graphic's labels (a SmartArt diagram's nodes, a
    /// chart's labels) lack, so they don't mix a serif face in one node with a sans face in the
    /// next: the first face covering all of `chars` in the run fallback order, those whose
    /// [`FontFace::is_serif`] is `prefer_serif` first, the way Word keeps a sans diagram's
    /// Chinese labels in one sans face (#5672). When the best loaded face is of the other kind,
    /// installed fonts are searched for one of the right kind before settling for it. The face
    /// is upright and regular; `None` when no face covers them all.
    ///
    /// Cached per (character set, excluded face, preference) until the loaded faces change, fonts
    /// are added or removed ([`FontDb::generation`]) or the system fonts are cataloged again, so a
    /// redraw doesn't repeat the system search. Body text never uses it.
    pub fn fallback_for_diagram(&self, chars: &[char], exclude: u32, prefer_serif: bool) -> Option<Arc<FontFace>> {
        let mut set: Vec<char> = chars.iter().copied().filter(|c| !crate::is_default_ignorable(*c)).collect();
        if set.is_empty() {
            return None;
        }
        set.sort_unstable();
        set.dedup();
        let key: DiagramFallbackKey = (set, exclude, prefer_serif);
        {
            let n = self.read_faces().len();
            let cache = self.diagram_fallbacks.read().unwrap_or_else(std::sync::PoisonError::into_inner);
            if cache.faces == n
                && cache.generation == self.generation()
                && let Some(hit) = cache.map.get(&key)
            {
                return hit.clone();
            }
        }
        // The search may look at the installed fonts: cataloged first, so the first scan doesn't
        // count as a rescan during the search and keep its answer out of the cache.
        #[cfg(not(target_arch = "wasm32"))]
        if self.sys.lock().unwrap_or_else(std::sync::PoisonError::into_inner).enabled {
            self.ensure_catalog();
        }
        let generation = self.catalog_generation();
        let fonts = self.generation();
        // Keyed by the face count the search chose from: a face loaded meanwhile (by another
        // thread, or `add_font`) may be a better answer, so an older one isn't cached under the
        // newer count; nor one chosen before fonts were added or removed or cataloged again.
        let (found, n) = self.search_diagram(&key.0, exclude, prefer_serif);
        if n != self.read_faces().len() || fonts != self.generation() || key.0.len() > RUN_FALLBACK_CACHE_CHARS {
            return found;
        }
        #[cfg(test)]
        if let Some(hook) = self.diagram_publish_hook.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take() {
            hook(self);
        }
        let mut cache = self.diagram_fallbacks.write().unwrap_or_else(std::sync::PoisonError::into_inner);
        if n != self.read_faces().len() || fonts != self.generation() || generation != self.catalog_generation() {
            return found;
        }
        if cache.faces != n
            || cache.generation != fonts
            || cache.map.len() >= RUN_FALLBACK_CACHE_MAX
            || cache.chars.saturating_add(key.0.len()) > RUN_FALLBACK_CACHE_CHARS
        {
            cache.map.clear();
            cache.faces = n;
            cache.generation = fonts;
            cache.chars = 0;
        }
        cache.chars = cache.chars.saturating_add(key.0.len());
        cache.map.insert(key, found.clone());
        found
    }

    /// The face for a graphic's missing characters, and the number of loaded faces it was chosen
    /// from. A loaded face of the wrong kind (or none) sends the search to the installed fonts:
    /// first per character, then for the whole set; the loaded face stays the answer when none of
    /// the right kind covers them all.
    fn search_diagram(&self, chars: &[char], exclude: u32, prefer_serif: bool) -> (Option<Arc<FontFace>>, usize) {
        #[cfg(test)]
        self.diagram_searches.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        #[cfg(not(target_arch = "wasm32"))]
        if chars.iter().any(|c| crate::is_rtl(*c) || arabic_block(*c)) {
            self.load_rtl_fallbacks();
        }
        #[cfg_attr(target_arch = "wasm32", allow(unused_mut))]
        let (mut base, mut checked) = self.loaded_diagram_covering(chars, exclude, prefer_serif);
        #[cfg(not(target_arch = "wasm32"))]
        {
            let fits = |f: &Option<Arc<FontFace>>| f.as_ref().is_some_and(|f| f.is_serif() == prefer_serif);
            let style = Some((exclude, prefer_serif));
            if !fits(&base) {
                for c in chars {
                    if self.read_faces().iter().any(|f| f.id != exclude && f.covers(*c) && f.is_serif() == prefer_serif) {
                        continue;
                    }
                    if self.system_fallback_matching(*c, style) {
                        let (found, n) = self.loaded_diagram_covering(chars, exclude, prefer_serif);
                        if found.is_some() || base.is_none() {
                            (base, checked) = (found, n);
                        }
                        if fits(&base) {
                            break;
                        }
                    }
                }
            }
            if !fits(&base) {
                self.indexed_run_fallback_matching(chars, style);
                let (found, n) = self.loaded_diagram_covering(chars, exclude, prefer_serif);
                if found.is_some() || base.is_none() {
                    (base, checked) = (found, n);
                }
            }
        }
        #[cfg(test)]
        if let Some(hook) = self.diagram_search_hook.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take() {
            hook(self);
        }
        (base, checked)
    }

    /// The first loaded face covering every char, in the run fallback order with faces of the
    /// preferred kind ranked before the others of the same script rank, and the number of loaded
    /// faces it was chosen from.
    fn loaded_diagram_covering(&self, chars: &[char], exclude: u32, prefer_serif: bool) -> (Option<Arc<FontFace>>, usize) {
        let faces = self.read_faces();
        let rtl = chars.iter().any(|c| crate::is_rtl(*c) || arabic_block(*c));
        let complex = chars.iter().copied().find(|c| crate::needs_layout_tables(*c));
        let mut order: Vec<&Arc<FontFace>> = faces.iter().filter(|f| f.id != exclude && chars.iter().all(|c| f.covers(*c))).collect();
        let rank =
            |f: &FontFace| if rtl { RTL_FALLBACKS.iter().position(|n| f.family.eq_ignore_ascii_case(n)).unwrap_or(RTL_FALLBACKS.len()) } else { 0 };
        let shaping = |f: &FontFace| match complex {
            Some(c) => (!f.has_layout_tables(), crate::fallback_rank(c, &f.family)),
            None => (false, 0),
        };
        order.sort_by_cached_key(|f| {
            (
                rank(f),
                shaping(f),
                f.is_serif() != prefer_serif,
                !f.family.eq_ignore_ascii_case(FALLBACK_FAMILY),
                f.italic,
                (f.weight - 400.0).abs() as i32,
            )
        });
        (order.first().map(|f| Arc::clone(f)), faces.len())
    }

    /// Load every installed [`RTL_FALLBACKS`] family (each tried once). The right-to-left
    /// fallback ranks those families above the other loaded faces, but only chooses among faces
    /// already loaded: without this, Hebrew or Arabic text fell back to whatever loaded face
    /// happened to cover it first (Liberation Sans once a document had asked for Arial), and to
    /// the ranked family only after something else loaded it. The same text then drew in
    /// different fonts depending on what was laid out before it, even within one document (#4300).
    ///
    /// Both fallback searches call it, per character and per run, when they miss their cache. It
    /// does the work once per catalog generation (twice when the first call is what catalogs the
    /// fonts): later calls only compare the generation, under the `sys` lock, until the font
    /// folders are scanned again. A family installed later is not marked tried (only cataloged
    /// families are), and a rescan drops the cached choices, so it loads at the next right-to-left
    /// lookup after the rescan, also for text looked up before.
    #[cfg(not(target_arch = "wasm32"))]
    fn load_rtl_fallbacks(&self) {
        let done = |generation: u32| {
            let sys = self.sys.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            !sys.enabled || sys.rtl_loaded == Some(generation)
        };
        if done(self.catalog_generation()) {
            return;
        }
        // One search at a time (see `searching`): a search racing one that is still loading a
        // family would skip it as tried and choose without it.
        let _searching = self.searching.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        // Read before the catalog: a scan this read starts (or one racing it) counts after, so
        // the next call does the work again rather than skip a family it didn't see.
        let generation = self.catalog_generation();
        if done(generation) {
            return;
        }
        let cataloged: Vec<String> = self.read_catalog().iter().map(|e| e.family.clone()).collect();
        for fam in RTL_FALLBACKS {
            if self.is_loaded(fam) || !cataloged.iter().any(|f| f.eq_ignore_ascii_case(fam)) {
                continue;
            }
            if !self.sys.lock().unwrap_or_else(std::sync::PoisonError::into_inner).tried.insert(fam) {
                continue;
            }
            self.load_cataloged(fam);
        }
        self.sys.lock().unwrap_or_else(std::sync::PoisonError::into_inner).rtl_loaded = Some(generation);
    }

    /// Load a system font covering `c` (preferred fallback families first, then any cataloged
    /// file under 40 MB, both found through the coverage index). Returns true if one was loaded.
    /// Misses are remembered.
    #[cfg(not(target_arch = "wasm32"))]
    fn system_fallback(&self, c: char) -> bool {
        self.system_fallback_matching(c, None)
    }

    /// [`Self::system_fallback`], with `style` = (excluded face, serif preference) counting only a
    /// face other than the excluded one of that kind as covering `c`, so a loaded face of the
    /// other kind doesn't end the search before the installed fonts are looked at (#5672). Such a
    /// search remembers `c` as a miss only when no loaded face covers it at all.
    #[cfg(not(target_arch = "wasm32"))]
    fn system_fallback_matching(&self, c: char, style: Option<(u32, bool)>) -> bool {
        if c.is_control() || c.is_whitespace() {
            return false;
        }
        {
            let sys = self.sys.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if !sys.enabled || sys.misses.contains(&c) {
                return false;
            }
        }
        let covered = |db: &FontDb| db.read_faces().iter().any(|f| f.covers(c) && fits_style(f, style));
        let cataloged: Vec<String> = self.read_catalog().iter().map(|e| e.family.clone()).collect();
        let rtl = crate::is_rtl(c) || arabic_block(c);
        let preferred = RTL_FALLBACKS.iter().filter(|_| rtl);
        for fam in crate::script_fallbacks(c).iter().chain(preferred).chain(SYSTEM_FALLBACKS.iter()) {
            // Each family is tried once: one that fails to load isn't read again per character.
            if self.is_loaded(fam) || !cataloged.iter().any(|f| f.eq_ignore_ascii_case(fam)) {
                continue;
            }
            // A family none of whose files maps `c` is not loaded for it: it would stay loaded
            // and help nothing (an emoji loaded every CJK family a Mac has first, 500 MB).
            if !self.family_maps(fam, c) {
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
        if self.indexed_fallback(c, style) {
            return true;
        }
        if style.is_none() || !self.read_faces().iter().any(|f| f.covers(c)) {
            let mut sys = self.sys.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if sys.misses.len() >= SYS_MISSES_MAX {
                sys.misses.clear();
            }
            sys.misses.insert(c);
        }
        false
    }

    /// Does a file of the installed `family` map `c`? Answered by the coverage index, which reads
    /// a file's character maps the first time it is asked about it.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn family_maps(&self, family: &str, c: char) -> bool {
        let paths = self.family_paths(family);
        let mut index = self.coverage_index();
        paths.iter().any(|p| index.file_holds(p, u32::from(c)))
    }

    /// The coverage index, its file list brought up to date with the catalog.
    #[cfg(not(target_arch = "wasm32"))]
    fn coverage_index(&self) -> std::sync::MutexGuard<'_, CoverageIndex> {
        let mut index = self.coverage.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let generation = self.catalog_gen.load(Ordering::Acquire);
        if index.generation != Some(generation) {
            // A new scan (or the first search): keep what is known of files still installed,
            // unless a file was replaced since its character maps were read.
            let mut known: HashMap<std::path::PathBuf, IndexedFile> =
                std::mem::take(&mut index.files).into_iter().map(|f| (f.path.clone(), f)).collect();
            let mut paths: Vec<std::path::PathBuf> =
                self.catalog.read().unwrap_or_else(std::sync::PoisonError::into_inner).iter().map(|e| e.path.clone()).collect();
            paths.sort();
            paths.dedup();
            let files = paths.into_iter().map(|path| match known.remove(&path) {
                Some(mut file) => {
                    if file.ranges.is_some() && file.stamp != file_stamp(&file.path) {
                        file.ranges = None;
                    }
                    file
                }
                None => IndexedFile { used: index.loaded.contains(&path), path, ranges: None, stamp: None },
            });
            index.files = files.collect();
            index.generation = Some(generation);
        }
        index
    }

    /// Load the first cataloged font file (in path order) that maps `c`, reading the character
    /// maps of each file not yet indexed as the search reaches it. Returns whether a loaded face
    /// now covers `c` (one fitting `style`, see [`Self::system_fallback_matching`]).
    #[cfg(not(target_arch = "wasm32"))]
    fn indexed_fallback(&self, c: char, style: Option<(u32, bool)>) -> bool {
        self.load_indexed(&[c], false, style)
    }

    /// Load the family of the first cataloged font file (in path order) that maps every char of a
    /// run no loaded face covers whole: all its styles, as path order may reach the Bold file
    /// before the Regular.
    #[cfg(not(target_arch = "wasm32"))]
    fn indexed_run_fallback(&self, chars: &[char]) {
        self.indexed_run_fallback_matching(chars, None);
    }

    /// [`Self::indexed_run_fallback`], stopping only at a loaded face that fits `style` (see
    /// [`Self::system_fallback_matching`]).
    #[cfg(not(target_arch = "wasm32"))]
    fn indexed_run_fallback_matching(&self, chars: &[char], style: Option<(u32, bool)>) {
        if !self.sys.lock().unwrap_or_else(std::sync::PoisonError::into_inner).enabled || chars.iter().any(|c| c.is_control()) {
            return;
        }
        self.load_indexed(chars, true, style);
    }

    /// Load the cataloged font files (in path order) that map every char of `chars`, reading the
    /// character maps of each file not yet indexed as the search reaches it, until a loaded face
    /// covers them all; with `whole_family`, each such file's family is loaded with it (whatever
    /// of it isn't loaded yet). A collection's faces only together may map them: the search then
    /// goes on. Returns whether a loaded face now covers them all (one fitting `style`, see
    /// [`Self::system_fallback_matching`]).
    #[cfg(not(target_arch = "wasm32"))]
    fn load_indexed(&self, chars: &[char], whole_family: bool, style: Option<(u32, bool)>) -> bool {
        let covered = |db: &FontDb| db.read_faces().iter().any(|f| fits_style(f, style) && chars.iter().all(|c| f.covers(*c)));
        let cps: Vec<u32> = chars.iter().map(|c| u32::from(*c)).collect();
        let maps_all = |ranges: &[(u32, u32)]| cps.iter().all(|cp| ranges_hold(ranges, *cp));
        let mut index = self.coverage_index();
        let CoverageIndex { files, reads, .. } = &mut *index;
        for i in 0..files.len() {
            let Some(file) = files.get_mut(i).filter(|f| !f.used) else { continue };
            if !maps_all(file.ranges(reads)) {
                continue;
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
                if self.add_fonts(fonts) > 0 && covered(self) {
                    return true;
                }
                continue;
            }
            if let Some(data) = read_fallback_file(&file.path)
                && self.add_font(data) > 0
                && covered(self)
            {
                return true;
            }
        }
        false
    }
}

/// Is `f` a face a styled system search may stop at: any face without a style, else one other
/// than the excluded face whose serif kind is the preferred one.
#[cfg(not(target_arch = "wasm32"))]
fn fits_style(f: &FontFace, style: Option<(u32, bool)>) -> bool {
    style.is_none_or(|(exclude, prefer_serif)| f.id != exclude && f.is_serif() == prefer_serif)
}

/// Can `styled`, a bold or italic face of `base`'s family, draw `chars` in its place? It must map
/// them all, and all three ballot boxes when they are ballot boxes and `base` has all three, so a
/// check box's states stay in one face in bold or italic text too (#7863).
fn styled_covers(styled: &FontFace, base: &FontFace, chars: &[char]) -> bool {
    let boxes = chars.iter().all(|c| BALLOT_BOXES.contains(c)) && BALLOT_BOXES.iter().all(|b| base.covers(*b));
    chars.iter().chain(BALLOT_BOXES.iter().filter(|_| boxes)).all(|c| styled.covers(*c))
}
