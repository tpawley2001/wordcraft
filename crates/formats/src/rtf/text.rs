use super::state::{Dest, MARK_CLOSE, MARK_OPEN, MAX_FAMILY_FONTS, MAX_FONT_ALTS, MAX_PANOSE_TEXT, MAX_PICT, St};
use super::{Fmt, Inline, Reader, Rgb, make_img, model};
use std::sync::Arc;

/// The encoding of an East Asian multibyte code page (932 Shift-JIS, 936 GBK, 949 UHC, 950 Big5),
/// which [`Reader::finish_multibyte`] decodes a run with; `None` for the single-byte code pages.
fn multibyte_encoding(code_page: u16) -> Option<&'static encoding_rs::Encoding> {
    let label = wordcraft_doc::encoding::multibyte_encoding_name(code_page)?;
    encoding_rs::Encoding::for_label(label.as_bytes())
}

impl Reader {
    pub(super) fn commit_font(&mut self) {
        let name = std::mem::take(&mut self.font_name).trim().to_string();
        if let Some(name) = model::kept_font(&name).filter(|n| !n.is_empty())
            && self.fonts.len() < 4096
        {
            if wordcraft_doc::panose_from_hex(&self.font_panose).is_some_and(|p| wordcraft_doc::is_symbol_class_font(self.font_charset_cur, &p)) {
                // Capped as the font table is: a redefined index adds no font but may add a name.
                if self.doc_set.symbol_class_fonts.len() < 4096 {
                    self.doc_set.symbol_class_fonts.push(name.to_lowercase());
                }
            }
            self.keep_font_alt(&name);
            self.keep_font_family(&name);
            let listed = &mut self.doc_set.listed_fonts;
            if listed.len() < MAX_FAMILY_FONTS && !listed.iter().any(|f| f.eq_ignore_ascii_case(&name)) {
                listed.push(name.to_string());
            }
            self.fonts.insert(self.font_cur, name);
            if let Some(cp) = self.font_cp_cur.take() {
                self.font_cps.insert(self.font_cur, cp);
            }
        }
        self.font_panose.clear();
        self.font_alt.clear();
        self.font_charset_cur = 0;
        self.font_family_cur = None;
    }

    /// Lists the font `name` as roman (`\froman`) or modern (`\fmodern`, not in an East Asian
    /// character set: 128, 129, 134, 136, as the DOCX reader leaves them out), so a missing one is
    /// drawn as Word draws it: in table order, a name once, at most [`MAX_FAMILY_FONTS`] each.
    fn keep_font_family(&mut self, name: &str) {
        use super::reader::FontFamily;
        let Some(family) = self.font_family_cur else { return };
        let list = match family {
            FontFamily::Roman => &mut self.doc_set.roman_fonts,
            FontFamily::Modern if !matches!(self.font_charset_cur, 128 | 129 | 134 | 136) => &mut self.doc_set.modern_fonts,
            _ => return,
        };
        if list.len() >= MAX_FAMILY_FONTS || !self.font_family_seen.insert((family, name.to_string())) {
            return;
        }
        list.push(name.to_string());
    }

    /// Text of a `{\*\falt …}` group, held to one byte past [`model::MAX_FONT_NAME`].
    fn font_alt_text(&mut self, s: &str) {
        for c in s.chars() {
            if self.font_alt.len() > model::MAX_FONT_NAME {
                break;
            }
            self.font_alt.push(c);
        }
    }

    /// Keeps the entry's alternate name (`{\*\falt …}`) for the font `name`, as Word reads it:
    /// trimmed; not when empty, equal to the name, or longer than [`model::MAX_FONT_NAME`]; only
    /// the first alternate of a name, and at most [`MAX_FONT_ALTS`] pairs.
    fn keep_font_alt(&mut self, name: &str) {
        let alt = self.font_alt.trim();
        let pairs = &mut self.doc_set.font_alt_names;
        if alt.is_empty()
            || alt.len() > model::MAX_FONT_NAME
            || alt.eq_ignore_ascii_case(name)
            || pairs.len() >= MAX_FONT_ALTS
            || !self.font_alt_seen.insert(name.to_string())
        {
            return;
        }
        pairs.push((name.to_string(), alt.to_string()));
    }

    /// The code page 8-bit text is read in: the current font's, else the default font's while no
    /// `\f` has chosen another, else the document's (Windows-1252 when none is named). The symbol
    /// page is for document text set in a symbol font, so it never applies outside the body (names
    /// in the font table, `\info` and other destinations).
    fn code_page(&self) -> u16 {
        let document = if self.ansicpg == 0 { 1252 } else { self.ansicpg };
        let symbol = wordcraft_doc::encoding::SYMBOL_CODE_PAGE;
        let body = self.st.dest == Dest::Body;
        let current = self.st.cp.filter(|&cp| cp != symbol || body);
        // The default font's page applies only while the default font is current: no `\f` since
        // the group or `\plain` began. A chosen font with no charset uses the document's page.
        let default = self.font_cps.get(&self.deff).copied().filter(|&cp| !self.st.font_set && (cp != symbol || body));
        current.or(default).unwrap_or(document)
    }

    /// A byte of 8-bit text (`\'hh` or raw): a single-byte code page decodes it at once; a
    /// multibyte one is fed to a streaming decoder ([`Reader::finish_multibyte`]), so a lead byte decodes
    /// together with its trail byte.
    pub(super) fn byte(&mut self, b: u8) {
        if self.skip_chars > 0 {
            self.skip_chars -= 1;
            return;
        }
        // `\'3b` in a font name is a `;` in every code page, and part of the name (see `ch`).
        if b == b';' && self.st.dest == Dest::FontTbl {
            self.ch(';');
            return;
        }
        let cp = self.code_page();
        let Some(encoding) = multibyte_encoding(cp) else {
            self.finish_multibyte();
            let c = wordcraft_doc::encoding::code_page_byte(cp, b);
            self.ch(c);
            return;
        };
        // A code page switch ends the previous run (a lead byte left then becomes U+FFFD, as Word
        // writes it) before the new decoder starts.
        if self.mb_cp != cp || self.mb_decoder.is_none() {
            self.finish_multibyte();
            self.mb_cp = cp;
            self.mb_decoder = Some(encoding.new_decoder_without_bom_handling());
        }
        self.decode_run(&[b]);
    }

    /// Feed 8-bit text bytes to the open multibyte decoder and append what it emits. A single
    /// `\'hh` byte decodes into a stack buffer (no heap allocation per byte of escaped text); a
    /// raw run decodes in one call, so a long ASCII run in a Japanese, Chinese or Korean document
    /// costs one append instead of one per byte. The destination's spare capacity is all
    /// `decode_to_*` writes into, so a full buffer is drained and decoding continues.
    fn decode_run(&mut self, bytes: &[u8]) {
        // The decoder is taken out so the text it produced can be appended (which borrows the
        // reader) before it goes back.
        let Some(mut decoder) = self.mb_decoder.take() else { return };
        let mut read = 0;
        if bytes.len() <= 16 {
            // A character is at most 4 UTF-8 bytes, and a byte may also replace a pending lead
            // byte (3 more), so one escaped byte always fits the stack buffer.
            let mut buf = [0u8; 16];
            let (result, got, written, _) = decoder.decode_to_utf8(bytes, &mut buf, false);
            read = got;
            let full = matches!(result, encoding_rs::CoderResult::OutputFull);
            if written > 0
                && let Ok(s) = std::str::from_utf8(&buf[..written])
            {
                self.text(s);
            }
            if !full {
                self.mb_decoder = Some(decoder);
                return;
            }
        }
        let mut out = String::with_capacity(bytes.len().saturating_mul(2));
        let mut rest = bytes.get(read..).unwrap_or_default();
        loop {
            let (result, got, _) = decoder.decode_to_string(rest, &mut out, false);
            rest = rest.get(got..).unwrap_or_default();
            if !matches!(result, encoding_rs::CoderResult::OutputFull) {
                break;
            }
            out.reserve(16.max(rest.len().saturating_mul(2)));
        }
        self.mb_decoder = Some(decoder);
        if !out.is_empty() {
            self.text(&out);
        }
    }

    /// A run of raw 8-bit text from the file (not `\'hh` escapes): a single-byte code page maps
    /// each byte to a char; a multibyte one decodes the whole run in one pass, so a long ASCII run
    /// in a Japanese, Chinese or Korean document costs one decode and one append instead of one
    /// per byte.
    ///
    /// The decoder is created without BOM handling: the code page comes from `\ansicpg`, `\cpg` or
    /// `\fcharset` and must not change. With BOM sniffing, a run that starts `EF BB BF` in GBK,
    /// Big5 or UHC (a valid character pair followed by a lead byte) would be dropped as a UTF-8
    /// BOM and the rest decoded as UTF-8.
    pub(super) fn run(&mut self, chunk: &[u8]) {
        // The fallback bytes after `\uN` are skipped; the rest of the run is text like any other.
        let skip = self.skip_chars.min(chunk.len());
        self.skip_chars -= skip;
        let chunk = chunk.get(skip..).unwrap_or_default();
        if chunk.is_empty() {
            return;
        }
        let cp = self.code_page();
        let Some(encoding) = multibyte_encoding(cp) else {
            self.finish_multibyte();
            let mut out = String::with_capacity(chunk.len());
            for b in chunk {
                out.push(wordcraft_doc::encoding::code_page_byte(cp, *b));
            }
            if !out.is_empty() {
                self.text(&out);
            }
            return;
        };
        if self.mb_cp != cp || self.mb_decoder.is_none() {
            self.finish_multibyte();
            self.mb_cp = cp;
            self.mb_decoder = Some(encoding.new_decoder_without_bom_handling());
        }
        self.decode_run(chunk);
    }

    /// Ends the current multibyte run: the streaming decoder emits whatever it still holds (a lone
    /// lead byte becomes U+FFFD, as Word writes it) and is dropped. A code page switch, a single-byte
    /// run, a group end and the end of the document finish the run this way.
    pub(super) fn finish_multibyte(&mut self) {
        let Some(mut decoder) = self.mb_decoder.take() else { return };
        let mut out = String::with_capacity(16);
        let _ = decoder.decode_to_string(&[], &mut out, true);
        if !out.is_empty() {
            self.text(&out);
        }
    }

    /// A high surrogate from `\uN` pairs only with a low one in the very next `\u`. Anything else
    /// after it (text, another high surrogate, a paragraph end, the end of the document) first
    /// emits it as U+FFFD, in the formatting the surrogate was read in.
    pub(super) fn flush_high_surrogate(&mut self) {
        let Some((_, fmt)) = self.pending_high.take() else { return };
        // Multibyte text read before the surrogate comes first.
        self.finish_multibyte();
        self.with_fmt(fmt, |r| r.emit_text("\u{FFFD}"));
    }

    /// Runs `f` with `fmt` as the character formatting, then puts the current formatting back.
    pub(super) fn with_fmt(&mut self, fmt: Fmt, f: impl FnOnce(&mut Self)) {
        let current = std::mem::replace(&mut self.st.fmt, fmt);
        f(self);
        self.st.fmt = current;
    }

    pub(super) fn finish_pict(&mut self) {
        if self.pict_half.take().is_some() {
            // Odd hex digit count: drop the dangling nibble.
        }
        let data = std::mem::take(&mut self.pict_hex);
        if self.pict_kind == 0 || data.is_empty() {
            return;
        }
        let sx = if self.pict_sx > 0.0 { self.pict_sx / 100.0 } else { 1.0 };
        let sy = if self.pict_sy > 0.0 { self.pict_sy / 100.0 } else { 1.0 };
        // `\piccrop*` cut twips off each side of the goal size; the scale applies after the crop.
        let [cl, ct, cr, cb] = self.pict_crop;
        let (w, crop_x) = crop_axis(self.pict_w, cl, cr);
        let (h, crop_y) = crop_axis(self.pict_h, ct, cb);
        let w = w.map(|v| v * sx);
        let h = h.map(|v| v * sy);
        let crop = [crop_x.0, crop_y.0, crop_x.1, crop_y.1];
        // The control word only says "a metafile": the bytes decide what it is (#4259).
        let img = if matches!(self.pict_kind, 3 | 4) && wordcraft_metafile::is_metafile(&data) {
            // An EMF starts with its header record, type 1.
            let ext = if data.get(..4) == Some(&[1, 0, 0, 0]) { "emf" } else { "wmf" };
            // `\picw`/`\pich` are in the units of the `\wmetafileN` mapping mode; 0.01 mm for the
            // isotropic and anisotropic modes and for EMF.
            let unit = match (self.pict_kind, self.pict_mm) {
                (3, 1) => 0.75,         // MM_TEXT: pixels
                (3, 2) => 72.0 / 254.0, // MM_LOMETRIC: 0.1 mm
                (3, 4) => 0.72,         // MM_LOENGLISH: 0.01 in
                (3, 5) => 0.072,        // MM_HIENGLISH: 0.001 in
                (3, 6) => 0.05,         // MM_TWIPS
                _ => 72.0 / 2540.0,     // MM_HIMETRIC, MM_ISOTROPIC, MM_ANISOTROPIC
            };
            let pt = |v: i32| (v > 0).then(|| v.min(1_000_000) as f32 * unit);
            // `\picscalex`/`\picscaley` scale the natural size too, when no goal size is given.
            let natural = pt(self.pict_nat.0).zip(pt(self.pict_nat.1)).map(|(a, b)| (a * sx, b * sy));
            Some(model::sized_img(Arc::new(data), ext, natural, w, h, ""))
        } else if self.pict_kind == 5 {
            // `\macpict`: the bytes are a QuickDraw picture (no file header). Its natural size is
            // its frame (72 dpi), else `\picw`/`\pich`; kept as read even when it can't be drawn,
            // so it still takes its box and is saved again.
            let stated =
                (self.pict_nat.0 > 0 && self.pict_nat.1 > 0).then(|| (self.pict_nat.0.min(31_680) as f32, self.pict_nat.1.min(31_680) as f32));
            let natural = wordcraft_metafile::size(&data).ok().filter(|(a, b)| *a > 0.0 && *b > 0.0).or(stated).map(|(a, b)| (a * sx, b * sy));
            Some(model::sized_img(Arc::new(data), "pict", natural, w, h, ""))
        } else {
            make_img(data, w, h, "")
        };
        if let Some(mut img) = img {
            img.crop = crop;
            img.float = self.shape_picture_float();
            self.para.inlines.push(Inline::Image(img));
            self.para_has = true;
        }
    }

    /// Document text: a run in the current formatting, or a shape field's result.
    fn body_text(&mut self, s: &str) {
        if s.contains([MARK_OPEN, MARK_CLOSE]) {
            let mut f = self.st.fmt.clone();
            super::styles::mark_stated_off(&mut f, self.st.off);
            self.para.push_text(&s.replace([MARK_OPEN, MARK_CLOSE], "\u{FFFD}"), &f);
            self.para_has = true;
            return;
        }
        // A phonetic guide's cached result (Word writes it empty) is not text of its own.
        if self.st.field.is_some_and(|i| self.ruby_fields.contains(&i)) {
            return;
        }
        let f = self.text_fmt();
        if self.field_inline()
            && let Some(instr) =
                self.st.field.and_then(|i| self.fields.get(i)).filter(|s| !s.trim().is_empty() && super::word::hyperlink(s).is_none())
        {
            if let Some(Inline::Field { instr: old, result, .. }) = self.para.inlines.last_mut()
                && old == instr
            {
                result.push_str(s);
            } else {
                let form = self.st.field.and_then(|i| self.forms.get(&i)).map(|ff| ff.to_xml()).unwrap_or_default();
                let locked = self.st.field.is_some_and(|i| self.locked_fields.contains(&i));
                self.para.inlines.push(Inline::Field { instr: instr.clone(), result: s.to_string(), fmt: f, locked, form });
            }
        } else {
            self.para.push_text(s, &f);
        }
        self.para_has = true;
    }

    /// A field instruction's text, and the formatting of its first run.
    fn instruction_text(&mut self, s: &str) {
        if let Some(i) = self.st.field
            && !s.trim().is_empty()
            && !self.field_fmt.contains_key(&i)
        {
            let f = self.text_fmt();
            self.field_fmt.insert(i, f);
        }
        if let Some(f) = self.st.field.and_then(|i| self.fields.get_mut(i))
            && f.len() < 4096
        {
            f.push_str(s);
        }
    }

    /// An associated character (RTF 1.9.1, "Special Characters": `\chdate`, `\chpgn`…) in the
    /// document's text: a field with instruction `instr` and no result yet, in the current
    /// formatting, as Word opens it. Outside a field and the text's destinations, nothing.
    pub(super) fn associated_field(&mut self, instr: &str) {
        if self.st.dest != Dest::Body || self.st.field.is_some() {
            return;
        }
        self.flush_high_surrogate();
        let fmt = self.text_fmt();
        self.para.inlines.push(Inline::Field { instr: instr.to_string(), result: String::new(), fmt, locked: false, form: String::new() });
        self.para_has = true;
    }

    /// The formatting of text read now: the group's, with what its own words turned off and its
    /// revision marks.
    pub(super) fn text_fmt(&mut self) -> Fmt {
        let mut f = self.st.fmt.clone();
        super::styles::mark_stated_off(&mut f, self.st.off);
        let r = self.st.rev;
        if r.ins {
            f.ins = Some(self.rev_mark(r.auth, r.dttm));
        }
        if r.del {
            f.del = Some(self.rev_mark(r.authdel, r.dttmdel));
        }
        let c = &self.st.chg_c;
        if let Some(words) = c.old.clone() {
            let mark = self.rev_mark(c.auth, c.date);
            let old = self.old_fmt(&words);
            f.fmt_change = Some(Box::new(model::FmtChange { mark, old }));
        }
        f
    }

    pub(super) fn text(&mut self, s: &str) {
        self.flush_high_surrogate();
        self.emit_text(s);
    }

    /// `text` without first emitting a held high surrogate.
    fn emit_text(&mut self, s: &str) {
        match self.st.dest {
            Dest::ShapeName | Dest::ShapeValue => self.shape_property_text(s),
            Dest::ShapeInst => {}
            Dest::Body => self.body_text(s),
            Dest::ObjClass | Dest::ObjData => self.object_text(s),
            Dest::Math => self.math_text(s),
            Dest::FontTbl => {
                for c in s.chars() {
                    if c == ';' {
                        self.commit_font();
                    } else if self.font_name.len() <= model::MAX_FONT_NAME {
                        // One past the limit is enough for `commit_font` to drop the name.
                        self.font_name.push(c);
                    }
                }
            }
            Dest::ColorTbl => {
                for c in s.chars() {
                    if c == ';' {
                        let (r, g, b, set) = self.color_cur;
                        if self.colors.len() < 4096 {
                            self.colors.push(if set { Some(Rgb(r, g, b)) } else { None });
                        }
                        self.color_cur = (0, 0, 0, false);
                    }
                }
            }
            Dest::StyleSheet => {
                for c in s.chars() {
                    if c == ';' {
                        self.commit_style();
                    } else if self.style_name.len() < model::MAX_FONT_NAME {
                        self.style_name.push(c);
                    } else {
                        model::dropped(model::Dropped::StyleName);
                    }
                }
            }
            // Cut to `MAX_INFO_TEXT` at the group's end; this bounds what a hostile file makes us hold.
            Dest::Info(_) if self.info_text.len() <= super::state::MAX_INFO_TEXT => self.info_text.push_str(s),
            Dest::Info(_) => {}
            // Bounded: a path past `MAX_TEMPLATE_CHARS` is cut at the group's end.
            Dest::Template if self.template_text.len() < super::state::MAX_TEMPLATE_CHARS * 4 => self.template_text.push_str(s),
            Dest::Template => {}
            // Bounded: one past the 20 digits of a PANOSE is enough to reject a longer one.
            // Every character up to the group's end, `;` too, is the alternate's.
            Dest::FontAlt => self.font_alt_text(s),
            Dest::Panose => {
                self.font_panose.extend(s.chars().filter(|c| !c.is_whitespace()).take(MAX_PANOSE_TEXT.saturating_sub(self.font_panose.len())))
            }
            Dest::Generator => {
                if let Some(g) = self.generator.as_mut()
                    && g.len() < 256
                {
                    g.push_str(s);
                }
            }
            Dest::Atn(_) => {
                if self.atn_text.len() < 256 {
                    self.atn_text.push_str(s);
                }
            }
            Dest::FormField => {}
            Dest::FfText(slot) => {
                if let Some(f) = self.st.field.and_then(|i| self.forms.get_mut(&i)) {
                    f.text(slot, s);
                }
            }
            Dest::FldInst => self.instruction_text(s),
            Dest::Pict => {
                for b in s.bytes() {
                    let v = match b {
                        b'0'..=b'9' => b - b'0',
                        b'a'..=b'f' => b - b'a' + 10,
                        b'A'..=b'F' => b - b'A' + 10,
                        _ => continue,
                    };
                    match self.pict_half.take() {
                        Some(h) => {
                            if self.pict_hex.len() < MAX_PICT {
                                self.pict_hex.push((h << 4) | v);
                            }
                        }
                        None => self.pict_half = Some(v),
                    }
                }
            }
            Dest::Bookmark(_) => {
                // At most 256 bytes of a name are kept, cut at a character boundary.
                if let Some((_, n)) = &mut self.bkmk {
                    for c in s.chars() {
                        if n.len() + c.len_utf8() > 256 {
                            break;
                        }
                        n.push(c);
                    }
                }
            }
            Dest::RevTbl => {
                for c in s.chars() {
                    if c == ';' {
                        self.commit_author();
                    } else if self.rev_name.len() < 256 {
                        self.rev_name.push(c);
                    }
                }
            }
            Dest::PnTxtB | Dest::PnTxtA => {
                // The label's own text is short; a longer one is a hostile file's.
                for c in s.chars() {
                    if self.pn_txt.len().saturating_add(c.len_utf8()) > 64 {
                        break;
                    }
                    self.pn_txt.push(c);
                }
            }
            Dest::LsdExcept => self.latent.exception_text(s),
            Dest::LevelText => self.level_text(s),
            Dest::Skip
            | Dest::Object
            | Dest::ListTable
            | Dest::ListOverride
            | Dest::OldProps(_)
            | Dest::OldSect
            | Dest::OldRow
            | Dest::Pn
            | Dest::UserProps
            | Dest::DocVar
            | Dest::LatentStyles => {}
        }
    }

    /// Text of a list-table level's `{\leveltext …}`, kept up to its limit.
    fn level_text(&mut self, s: &str) {
        let Some(level) = self.list_cur.last_mut() else { return };
        for c in s.chars() {
            if level.text.len().saturating_add(c.len_utf8()) > super::state::ListLevelDef::MAX_TEXT {
                break;
            }
            level.text.push(c);
        }
    }

    /// The formatting before a tracked character change: the current run's, with the
    /// `\oldcprops` words applied (a `\plain` among them starts from none).
    fn old_fmt(&mut self, words: &[(String, Option<i32>)]) -> Fmt {
        let fmt = Fmt { link: None, link_tip: None, ins: None, del: None, fmt_change: None, ..self.st.fmt.clone() };
        let ch_pattern = self.st.ch_pattern;
        let off = self.st.off;
        let saved = std::mem::replace(&mut self.st, St { dest: Dest::OldProps(false), fmt, ch_pattern, off, ..Default::default() });
        // Border words replayed here describe the old character border, never a page or cell side.
        let sides = (self.page_side.take(), self.cell_side.take());
        for (w, p) in words {
            self.word(w, *p, false, false);
        }
        (self.page_side, self.cell_side) = sides;
        let old_st = std::mem::replace(&mut self.st, saved);
        let mut old = old_st.fmt;
        super::styles::mark_stated_off(&mut old, old_st.off);
        Fmt { link: None, link_tip: None, ..old }
    }

    pub(super) fn ch(&mut self, c: char) {
        if self.skip_chars > 0 {
            self.skip_chars -= 1;
            return;
        }
        self.flush_high_surrogate();
        self.finish_multibyte();
        // Only a literal `;` ends a font name: an escaped one (`\'3b`, `\u59?`) belongs to it.
        if c == ';' && self.st.dest == Dest::FontTbl {
            // Held to the limit as other characters are; one past it drops the name.
            if self.font_name.len() <= model::MAX_FONT_NAME {
                self.font_name.push(c);
            }
            return;
        }
        let mut buf = [0u8; 4];
        self.text(c.encode_utf8(&mut buf));
    }
}

/// One axis of a `\pict` crop: the goal size `goal` (points, uncropped) and the twips `a` and `b`
/// cut off its two ends. Returns the cropped size (points, before scaling) and the two ends as
/// fractions of the goal. A negative crop cuts nothing (the blank band Word adds is not
/// modelled); with no goal, no crop, or a crop leaving under 1 % of the goal, the axis is uncropped.
fn crop_axis(goal: Option<f32>, a: i32, b: i32) -> (Option<f32>, (f32, f32)) {
    let Some(g) = goal.map(|v| v * 20.0).filter(|g| g.is_finite() && *g > 0.0) else { return (goal, (0.0, 0.0)) };
    let (a, b) = (a.max(0) as f32, b.max(0) as f32);
    if a + b <= 0.0 || a + b >= 0.99 * g {
        return (goal, (0.0, 0.0));
    }
    (Some((g - a - b) / 20.0), (a / g, b / g))
}
