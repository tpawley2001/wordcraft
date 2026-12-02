use super::{
    AbstractNum, DocxError, El, LegacyLevel, Level, LevelSuffix, Num, NumFormat, PartFormat, PropChange, Reader, RevisionKind, Style, StyleKind,
    StyleSheet, TablePart, TableStyleParts, VAlign, flag, int, props, tw, u32_of,
};
use crate::units::{MAX_LEN_PT, measure, on_off, tw_i16};
use std::sync::Arc;
use wordcraft_doc::numbering::PictureBullet;

/// Word's own run font when a file's `w:docDefaults` names no Latin font.
const BUILTIN_DEFAULT_FONT: &str = "Times New Roman";

/// Built-in style names Word stores in lower case, and how the UI shows them.
pub(crate) const LOWER_NAMES: &[(&str, &str)] = &[
    ("caption", "Caption"),
    ("header", "Header"),
    ("footer", "Footer"),
    ("footnote text", "Footnote Text"),
    ("footnote reference", "Footnote Reference"),
    ("endnote text", "Endnote Text"),
    ("endnote reference", "Endnote Reference"),
    ("annotation text", "Annotation Text"),
    ("annotation reference", "Annotation Reference"),
    ("annotation subject", "Annotation Subject"),
    ("table of figures", "Table of Figures"),
    ("normal indent", "Normal Indent"),
    ("line number", "Line Number"),
    ("page number", "Page Number"),
    ("index heading", "Index Heading"),
    ("envelope address", "Envelope Address"),
    ("envelope return", "Envelope Return"),
    ("toa heading", "TOA Heading"),
    ("table of authorities", "Table of Authorities"),
];

/// File style name → display name.
pub(crate) fn ui_style_name(n: &str) -> String {
    if let Some((_, ui)) = LOWER_NAMES.iter().find(|(f, _)| *f == n) {
        return (*ui).to_string();
    }
    for (pre, ui) in [("heading ", "Heading "), ("toc ", "TOC "), ("index ", "Index ")] {
        if let Some(d) = n.strip_prefix(pre)
            && d.len() == 1
            && d.chars().all(|c| c.is_ascii_digit())
        {
            return format!("{ui}{d}");
        }
    }
    n.to_string()
}

/// A table style's `w:vAlign` value.
fn v_align_of(v: &str) -> VAlign {
    match v {
        "center" => VAlign::Center,
        "bottom" => VAlign::Bottom,
        _ => VAlign::Top,
    }
}

/// The outline level (0 for Heading 1) of Word's built-in style named `heading 1` … `heading 9`.
fn builtin_heading_level(name: &str) -> Option<u8> {
    let name = name.trim();
    let digit = name.get(..8).filter(|p| p.eq_ignore_ascii_case("heading ")).and(name.get(8..))?;
    digit.parse::<u8>().ok().filter(|d| digit.len() == 1 && (1..=9).contains(d)).map(|d| d - 1)
}

/// Hidden until used is what the writer gives a style hidden in the app: read it back as that.
fn hidden_until_used(st: &mut Style) {
    if st.semi_hidden && st.unhide_when_used && !st.hidden_everywhere {
        st.semi_hidden = false;
        st.unhide_when_used = false;
    }
}

impl Reader<'_> {
    /// Reads the file's default paragraph style under the model id `Normal`. Word applies the last
    /// paragraph style marked `w:default` (ECMA-376 §17.7.4.17), else the one named `Normal`, else
    /// the one with the id `Normal` (Word-measured, #8064). Word in other languages gives it a
    /// translated id (Italian `Normale`); a different style that has the id `Normal` (a custom
    /// `[Normal]` from a pasted template) is then read as `Normal0` (or the next free number), as
    /// Word saves it, and every reference to either follows the alias.
    /// True when the default was renamed `Normal`.
    fn alias_default_para_style(&mut self, root: &El) -> bool {
        /// Highest number tried for the renamed custom `Normal`.
        const MAX_RENAME: u32 = 9_999;
        let paras = || root.children("w:style").take(10_000).filter(|s| s.attr("w:type") == Some("paragraph"));
        let marked = |s: &&El| s.attr("w:default").is_some_and(|v| v == "1" || v == "true" || v == "on");
        let named_normal = |s: &&El| s.child_val("w:name").is_some_and(|n| n.trim().eq_ignore_ascii_case("Normal"));
        let def = paras()
            .filter(marked)
            .last()
            .or_else(|| paras().find(named_normal))
            .and_then(|s| s.attr("w:styleId"))
            .filter(|id| !id.is_empty() && *id != "Normal");
        let Some(def) = def else { return false };
        let ids: std::collections::HashSet<&str> = root.children("w:style").take(10_000).filter_map(|s| s.attr("w:styleId")).collect();
        if ids.contains("Normal") {
            let Some(free) =
                (0..=MAX_RENAME).map(|n| format!("Normal{n}")).find(|c| !ids.contains(c.as_str()) && !self.pc.alias.values().any(|v| v == c))
            else {
                return false;
            };
            self.pc.alias.insert("Normal".into(), free);
        }
        self.pc.alias.insert(def.to_string(), "Normal".into());
        true
    }

    pub(super) fn read_styles(&mut self, path: &str) -> Result<bool, DocxError> {
        /// Largest `w:latentStyles` kept (Word's has ~380 exceptions, ~40 KB).
        const MAX_LATENT_STYLES_XML: usize = 1 << 20;
        let Some(root) = self.xml(path)? else { return Ok(false) };
        self.pc.styles_read = true;
        // The default paragraph style must be called `Normal` in our model.
        let renamed_default = self.alias_default_para_style(&root);
        // Word in other languages names the TOC styles' ids in that language (`toc 1` is `Sumrio1`
        // in Portuguese): they take the engine's ids, which Update Table and the writer's TOC
        // recognise the entries by (#3889). Not when the file or an earlier style has that id.
        let mut taken: Vec<String> = root.children("w:style").take(10_000).filter_map(|s| s.attr("w:styleId")).map(str::to_string).collect();
        for s in root.children("w:style").take(10_000).filter(|s| s.attr("w:type").is_none_or(|t| t == "paragraph")) {
            let (Some(id), Some(name)) = (s.attr("w:styleId"), s.child_val("w:name")) else { continue };
            let canonical = match name.trim().to_ascii_lowercase().as_str() {
                "toc heading" => "TOCHeading".to_string(),
                n => match n.strip_prefix("toc ").and_then(|d| d.parse::<u8>().ok()).filter(|d| (1..=9).contains(d)) {
                    Some(d) => format!("TOC{d}"),
                    None => continue,
                },
            };
            if !taken.contains(&canonical) && !self.pc.alias.contains_key(id) {
                taken.push(canonical.clone());
                self.pc.alias.insert(id.to_string(), canonical);
            }
        }
        let mut sheet = StyleSheet::empty();
        sheet.default_para_present = root.child("w:docDefaults").and_then(|dd| dd.child("w:pPrDefault")).is_some();
        if let Some(dd) = root.child("w:docDefaults") {
            self.read_doc_defaults(dd, &mut sheet);
        }
        if sheet.default_chr.size.is_none() {
            sheet.default_chr.size = Some(10.0);
        }
        // Built-in styles' behaviour (gallery, priority, visibility), written back as is.
        sheet.latent_styles = root.child("w:latentStyles").map(|l| l.to_xml()).filter(|x| x.len() <= MAX_LATENT_STYLES_XML);
        // A style written without a `w:styleId` (Reporting Services' `EmptyCellLayoutStyle`) is
        // referenced by its name with the spaces removed, as Word finds it; a style that has that
        // id explicitly wins, whatever the order.
        let explicit: std::collections::HashSet<&str> =
            root.children("w:style").take(10_000).filter_map(|s| s.attr("w:styleId")).filter(|i| !i.is_empty()).collect();
        let mut default_table_styles = std::collections::HashMap::new();
        let mut english_defaults: Vec<String> = Vec::new();
        for (order, s) in root.children("w:style").take(10_000).enumerate() {
            let raw_id: String = match s.attr("w:styleId").filter(|i| !i.is_empty()) {
                Some(i) => i.to_string(),
                None => {
                    let Some(derived) = s.child_val("w:name").map(|n| n.chars().filter(|c| !c.is_whitespace()).collect::<String>()) else {
                        continue;
                    };
                    if derived.is_empty() || explicit.contains(derived.as_str()) {
                        continue;
                    }
                    derived
                }
            };
            let id = self.pc.style_id(&raw_id);
            let kind = match s.attr("w:type").unwrap_or("paragraph") {
                "character" => StyleKind::Character,
                "table" => StyleKind::Table,
                "numbering" => StyleKind::Numbering,
                _ => StyleKind::Paragraph,
            };
            let name = s.child_val("w:name").map(ui_style_name).unwrap_or_else(|| id.clone());
            let r = |n: &str| s.child_val(n).filter(|v| !v.is_empty()).map(|v| self.pc.style_id(v));
            let mut st = Style {
                id: id.clone(),
                name,
                kind,
                based_on: r("w:basedOn").filter(|b| *b != id),
                next: r("w:next"),
                linked: r("w:link"),
                priority: s.child_val("w:uiPriority").and_then(u32_of),
                quick: flag(s, "w:qFormat").unwrap_or(false),
                hidden: flag(s, "w:semiHidden").unwrap_or(false) || flag(s, "w:hidden").unwrap_or(false),
                builtin: !s.attr("w:customStyle").is_some_and(|v| matches!(v.trim(), "1" | "true" | "on")),
                semi_hidden: flag(s, "w:semiHidden").unwrap_or(false),
                unhide_when_used: flag(s, "w:unhideWhenUsed").unwrap_or(false),
                hidden_everywhere: flag(s, "w:hidden").unwrap_or(false),
                aliases: s.child_val("w:aliases").filter(|a| !a.trim().is_empty() && a.len() <= 4096).map(str::to_string),
                auto_redefine: flag(s, "w:autoRedefine").unwrap_or(false),
                personal: flag(s, "w:personal").unwrap_or(false),
                personal_compose: flag(s, "w:personalCompose").unwrap_or(false),
                personal_reply: flag(s, "w:personalReply").unwrap_or(false),
                rsid: s
                    .child_val("w:rsid")
                    .map(str::trim)
                    .filter(|v| v.len() == 8 && v.chars().all(|c| c.is_ascii_hexdigit()))
                    .map(str::to_ascii_uppercase),
                locked: flag(s, "w:locked").unwrap_or(false),
                // Only where the writer couldn't tell from the id (it flags the English ids), but
                // see `english_defaults` below.
                // Another paragraph style marked default once the default was renamed `Normal` is
                // not the default any more: saved with the flag, it would win on reopen.
                default: s.attr("w:default").is_some_and(|v| v == "1" || v == "true")
                    && !(renamed_default && kind == StyleKind::Paragraph)
                    && !english_default(kind, &id),
                ..Default::default()
            };
            hidden_until_used(&mut st);
            // Word ignores everything inside the built-in Default Paragraph Font and No List
            // styles, keyed on the id whether or not the style is marked default ([MS-OI29500]
            // 2.1.242): a bold Default Paragraph Font leaves its runs plain.
            let formatless = matches!((kind, id.as_str()), (StyleKind::Character, "DefaultParagraphFont") | (StyleKind::Numbering, "NoList"));
            self.note_table_style(s, &st);
            let mut old_para = None;
            let mut old_chr = None;
            if let Some(p) = s.child("w:pPr").filter(|_| !formatless) {
                st.para = self.pc.ppr(p).0;
                if let Some(ch) = p.child("w:pPrChange") {
                    let old = ch.child("w:pPr").map(|o| self.pc.ppr(o).0.formatting()).unwrap_or_default();
                    old_para = Some((self.revision(RevisionKind::Format, ch), old));
                }
            }
            // Word gives its built-in heading styles their outline level whether or not the file
            // writes `w:outlineLvl` (some producers leave it out): "heading 2" is level 2 in the
            // Navigation pane and the table of contents, whatever its id (#4696).
            if kind == StyleKind::Paragraph
                && st.builtin
                && let Some(level) = s.child_val("w:name").and_then(builtin_heading_level)
            {
                if st.para.outline_level.is_none() {
                    st.para.outline_level = Some(level);
                }
                if let Some((_, old)) = &mut old_para
                    && old.outline_level.is_none()
                {
                    old.outline_level = Some(level);
                }
            }
            if let Some(rp) = s.child("w:rPr").filter(|_| !formatless) {
                st.chr = self.pc.rpr(rp);
                if let Some(ch) = rp.child("w:rPrChange") {
                    let old = ch.child("w:rPr").map(|o| self.pc.rpr(o).formatting()).unwrap_or_default();
                    old_chr = Some((self.revision(RevisionKind::Format, ch), old));
                }
            }
            if kind == StyleKind::Table {
                let parts = self.table_style_parts(s);
                st.table = (parts != TableStyleParts::default()).then_some(parts);
            }
            // CT_Style has no `stylePrChange`. Keep its two valid revision carriers separate: a
            // foreign document may attribute paragraph and run changes to different authors.
            if let Some((rev, old)) = old_para {
                st.para_change = PropChange::boxed(rev, old);
            }
            if let Some((rev, old)) = old_chr {
                st.chr_change = PropChange::boxed(rev, old);
            }
            // A style defined twice (some generators write their own Heading 1 after a
            // placeholder one) is the last definition, whole: Word drops the earlier one rather
            // than merging the two (observed with synthetic documents).
            if kind == StyleKind::Table && s.attr("w:default").is_some_and(|v| v == "1" || v == "true") {
                let name = s.child_val("w:name").unwrap_or("").trim();
                let applies = !name.eq_ignore_ascii_case("Normal Table") && name != "Table Normal";
                default_table_styles.insert(id.clone(), (order, applies));
            } else {
                default_table_styles.remove(&id);
            }
            if english_default(kind, &id) && s.attr("w:default").is_some_and(|v| v == "1" || v == "true") {
                english_defaults.push(id.clone());
            }
            match sheet.styles.iter_mut().find(|s| s.id == id) {
                Some(earlier) => *earlier = st,
                None => sheet.styles.push(st),
            }
        }
        // An English default the file flags beside a localized style of its kind keeps its flag:
        // the writer would otherwise flag only the localized one, and Word takes the last flagged.
        let flagged: Vec<StyleKind> = sheet.styles.iter().filter(|s| s.default).map(|s| s.kind).collect();
        for st in sheet.styles.iter_mut().filter(|s| flagged.contains(&s.kind) && english_defaults.contains(&s.id)) {
            st.default = true;
        }
        cut_based_on_loops(&mut sheet);
        // Styles that give only a list level take the list from the style they are based on
        // (Heading 3: level 3 of Heading 2's outline list).
        // With no list in the chain, Word shows no number but keeps the level in the style, so
        // it is held aside for the save (`list_level_only`).
        let fixed: Vec<(Option<wordcraft_doc::props::NumRef>, Option<u8>)> = sheet
            .styles
            .iter()
            .map(|s| match s.para.numbering {
                Some(n) if n.num == props::LEVEL_ONLY => {
                    let base = s.based_on.as_deref().and_then(|b| props::chain_list(&sheet, b));
                    match base {
                        Some(num) => (Some(wordcraft_doc::props::NumRef { num, level: n.level }), None),
                        None => (None, Some(n.level)),
                    }
                }
                other => (other, None),
            })
            .collect();
        for (s, (n, level_only)) in sheet.styles.iter_mut().zip(fixed) {
            s.para.numbering = n;
            s.list_level_only = level_only;
        }
        let old_fixed: Vec<Option<Option<wordcraft_doc::props::NumRef>>> = sheet
            .styles
            .iter()
            .map(|s| {
                s.para_change.as_ref().map(|ch| match ch.old.numbering {
                    Some(n) if n.num == props::LEVEL_ONLY => {
                        let base = s.based_on.as_deref().and_then(|b| props::chain_list(&sheet, b));
                        base.map(|num| wordcraft_doc::props::NumRef { num, level: n.level })
                    }
                    other => other,
                })
            })
            .collect();
        for (s, n) in sheet.styles.iter_mut().zip(old_fixed) {
            if let (Some(ch), Some(n)) = (&mut s.para_change, n) {
                ch.old.numbering = n;
            }
        }
        if sheet.default_para.numbering.is_some_and(|n| n.num == props::LEVEL_ONLY) {
            sheet.default_para.numbering = None;
        }
        // A producer that never writes `w:qFormat` (LibreOffice) still gets Word's usual gallery.
        // References in the stories to the styles it adds are ignored (Word-measured: an
        // undefined `Heading1` reads as plain text).
        if !sheet.styles.iter().any(|s| s.quick) {
            let defined: std::collections::HashSet<String> = sheet.styles.iter().map(|s| s.id.clone()).collect();
            sheet.add_default_gallery();
            self.pc.unreferenced_styles = sheet.styles.iter().map(|s| s.id.clone()).filter(|id| !defined.contains(id)).collect();
        }
        base_table_grid_on_normal_table(&mut sheet);
        self.has_default_table_style = !default_table_styles.is_empty();
        self.doc.styles = Arc::new(sheet);
        // Redefinitions replace the whole style; choose by the surviving definition's order.
        self.default_table_style_id = default_table_styles
            .into_iter()
            .max_by_key(|(_, (order, _))| *order)
            .filter(|(id, (_, applies))| *applies && self.doc.styles.table_style(id).is_some())
            .map(|(id, _)| id);
        Ok(root.child("w:docDefaults").is_some())
    }

    /// What deciding where a table starts needs from a table style as the file wrote it.
    fn note_table_style(&mut self, s: &El, st: &Style) {
        if st.kind != StyleKind::Table {
            return;
        }
        if s.attr("w:default").is_some_and(|v| v == "1" || v == "true") {
            self.pc.default_normal_table |= st.is_normal_table();
            if self.pc.default_table_styles.len() < 10_000 {
                self.pc.default_table_styles.push(st.id.clone());
            }
        }
        if !st.is_normal_table()
            && s.child("w:tblPr").is_some_and(|p| p.child("w:tblInd").is_some())
            && self.pc.table_styles_with_indent.len() < 10_000
        {
            self.pc.table_styles_with_indent.push(st.id.clone());
        }
    }

    /// The document defaults (`w:docDefaults`, ECMA-376 §17.7.5.1) into `sheet`.
    fn read_doc_defaults(&self, dd: &El, sheet: &mut StyleSheet) {
        let rpr = dd.child("w:rPrDefault").and_then(|d| d.child("w:rPr"));
        if let Some(r) = rpr {
            sheet.default_chr = self.pc.rpr(r);
        }
        // A present `w:docDefaults` supplies the file's own defaults (ECMA-376 §17.7.5.1); a
        // Latin font it leaves out is Word's built-in Times New Roman, not a new document's
        // template font (measured in Word's PDF of such a file). Its omitted size is the
        // 10 pt set below.
        let names_latin_font = rpr
            .and_then(|r| r.child("w:rFonts"))
            .is_some_and(|f| ["w:ascii", "w:hAnsi", "w:asciiTheme", "w:hAnsiTheme"].iter().any(|a| f.attr(a).is_some()));
        if !names_latin_font && sheet.default_chr.font.is_none() {
            sheet.default_chr.font = Some(BUILTIN_DEFAULT_FONT.to_string());
        }
        if let Some(p) = dd.child("w:pPrDefault").and_then(|d| d.child("w:pPr")) {
            sheet.default_para = self.pc.ppr(p).0;
            // Word makes no paragraph a text frame from the document defaults: the sizeless
            // top-left `w:framePr` Apple Pages writes there would put every paragraph, the
            // headers' and footers' included, at the page's corner (#2360).
            sheet.default_para.frame = None;
        } else if dd.child("w:pPrDefault").is_none() {
            // A `w:docDefaults` without `w:pPrDefault` gets Word's own paragraph defaults
            // (measured in Microsoft 365 Word, which also writes them back on save); an empty
            // `w:pPrDefault` keeps none.
            sheet.default_para = StyleSheet::word_builtin_default_para();
        }
    }

    /// ECMA-376 §17.7.5.1 leaves omitted document defaults to the application.
    /// Current Word uses these values for unthemed files without an older explicit mode.
    pub(super) fn apply_missing_doc_defaults(&mut self) {
        let sheet = Arc::make_mut(&mut self.doc.styles);
        // Discard the reader's 10 pt or new-document fallbacks, not source formatting:
        // this path is entered only when the entire docDefaults element was absent.
        sheet.default_chr = Default::default();
        sheet.default_para = Default::default();
        sheet.default_para_present = false;
        sheet.builtin_word_defaults = true;
    }

    /// A table style's table-level formatting and conditional formats. Word reads nothing from a
    /// `wholeTable` region, in any compatibility mode, and drops it on save (MS-OI29500 2.1.557):
    /// what covers every cell is the style's own `w:pPr`, `w:rPr`, `w:trPr` and `w:tcPr`.
    fn table_style_parts(&self, s: &El) -> TableStyleParts {
        let mut t = TableStyleParts::default();
        if let Some(tp) = s.child("w:tblPr") {
            if let Some(b) = tp.child("w:tblBorders") {
                t.borders = Some(self.pc.table_borders(b));
            }
            t.table_shading = tp.child("w:shd").and_then(|e| self.pc.shd_fill(e));
            t.cell_margins = tp.child("w:tblCellMar").map(props::margins);
            t.indent = tp.child("w:tblInd").and_then(|k| tw(k, "w:w"));
            t.band_size = tp.child_val("w:tblStyleRowBandSize").and_then(u32_of).map(|n| n.min(1000));
            t.col_band_size = tp.child_val("w:tblStyleColBandSize").and_then(u32_of).map(|n| n.min(1000));
        }
        // Row properties (§17.7.6.11): Word keeps a header row and can't-split there.
        let row_flags = |tr: Option<&El>| {
            let flag = |name: &str| tr.and_then(|r| r.child(name)).map(on_off);
            (flag("w:tblHeader"), flag("w:cantSplit"))
        };
        let (header, cant_split) = row_flags(s.child("w:trPr"));
        let tc = s.child("w:tcPr");
        let v_align = tc.and_then(|p| p.child_val("w:vAlign")).map(v_align_of);
        let whole = PartFormat { header, cant_split, v_align, ..PartFormat::default() };
        if !whole.is_empty() {
            t.regions.insert(TablePart::WholeTable, whole);
        }
        // The diagonals of every cell (a table's borders have no place for them).
        if let Some(b) = tc.and_then(|p| p.child("w:tcBorders")) {
            t.diagonals = self.pc.cell_diagonals(b);
        }
        if let Some(e) = tc.and_then(|p| p.child("w:shd")) {
            t.fill = self.pc.shd_fill(e);
            if let Some(off) = props::PropCtx::shd_off(e, t.fill) {
                t.fills_off.insert(TablePart::WholeTable, off);
            }
        }
        for c in s.children("w:tblStylePr").take(64) {
            let Some(part) = c.attr("w:type").and_then(TablePart::from_ooxml).filter(|p| *p != TablePart::WholeTable) else { continue };
            let tc = c.child("w:tcPr");
            let ppr = c.child("w:pPr").map(|p| self.pc.ppr(p).0);
            let (header, cant_split) = row_flags(c.child("w:trPr"));
            let f = PartFormat {
                header,
                cant_split,
                chr: c.child("w:rPr").map(|r| self.pc.rpr(r)).unwrap_or_default(),
                fill: tc.and_then(|p| p.child("w:shd")).and_then(|e| self.pc.shd_fill(e)),
                borders: tc.and_then(|p| p.child("w:tcBorders")).map(|b| self.pc.table_borders(b)),
                diagonals: tc.and_then(|p| p.child("w:tcBorders")).map(|b| self.pc.cell_diagonals(b)).unwrap_or_default(),
                align: ppr.as_ref().and_then(|p| p.align),
                v_align: tc.and_then(|p| p.child_val("w:vAlign")).map(v_align_of),
            };
            let fill = f.fill;
            // Word counts a part for the table's bands by anything in these, even what isn't
            // kept here: an empty one or a `w:tblPr` doesn't make it count.
            let stated = ["w:pPr", "w:rPr", "w:trPr", "w:tcPr"].iter().any(|n| c.child(n).is_some_and(|e| e.els().next().is_some()));
            t.set_part(part, f);
            if let Some(off) = tc.and_then(|p| p.child("w:shd")).and_then(|e| props::PropCtx::shd_off(e, fill)) {
                t.fills_off.insert(part, off);
            }
            // What's left once stored: a total row's empty borders aren't kept.
            if stated && !t.has_part(part) {
                t.parts_present.insert(part);
            }
        }
        t
    }

    pub(super) fn read_numbering(&mut self, path: &str) -> Result<(), DocxError> {
        let Some(root) = self.xml(path)? else { return Ok(()) };
        let pictures = self.picture_bullets(&root, path);
        let pic = |lv: &mut Level, l: &El| {
            lv.picture = l.child_val("w:lvlPicBulletId").and_then(u32_of).and_then(|id| pictures.get(&id)).cloned();
        };
        let mut abstracts = Vec::new();
        let mut links: Vec<(u32, String)> = Vec::new();
        for a in root.children("w:abstractNum").take(10_000) {
            let Some(id) = a.attr("w:abstractNumId").and_then(u32_of) else { continue };
            let mut levels: Vec<Level> = (0..9).map(default_level).collect();
            for l in a.children("w:lvl") {
                let i = l.attr("w:ilvl").and_then(u32_of).unwrap_or(0) as usize;
                if let Some(slot) = levels.get_mut(i) {
                    *slot = self.level(l, i);
                    pic(slot, l);
                }
            }
            if let Some(link) = a.child_val("w:numStyleLink") {
                links.push((id, link.to_string()));
            }
            let hex = |v: &str| v.len() == 8 && v.bytes().all(|b| b.is_ascii_hexdigit());
            abstracts.push(AbstractNum {
                id,
                name: a.child_val("w:name").map(str::to_string),
                levels,
                nsid: a.child_val("w:nsid").filter(|v| hex(v)).map(str::to_ascii_uppercase),
                tmpl: a.child_val("w:tmpl").filter(|v| hex(v)).map(str::to_ascii_uppercase),
                multi_level_type: a
                    .child_val("w:multiLevelType")
                    // `multilevel` is what the writer derives for the nine levels read here.
                    .filter(|v| matches!(*v, "singleLevel" | "hybridMultilevel"))
                    .map(str::to_string),
                // ST_OnOff; absent is off.
                restart_after_break: a.attr("w15:restartNumberingAfterBreak").is_some_and(|v| matches!(v.trim(), "1" | "true" | "on")),
            });
        }
        let mut nums = Vec::new();
        for n in root.children("w:num").take(10_000) {
            let (Some(id), Some(abs)) = (n.attr("w:numId").and_then(u32_of), n.child_val("w:abstractNumId").and_then(u32_of)) else { continue };
            let (mut start_overrides, mut level_overrides) = (Vec::new(), Vec::new());
            for o in n.children("w:lvlOverride").take(9) {
                let lvl = o.attr("w:ilvl").and_then(u32_of).unwrap_or(0).min(8) as u8;
                // Word restarts a level override only with a `w:startOverride`; the restart value is
                // then the override `w:lvl`'s own `w:start` when it has one. A `w:start` in the
                // `w:lvl` alone doesn't restart the count ([MS-OI29500] 2.1.292).
                if let Some(s) = o.child_val("w:startOverride").and_then(u32_of) {
                    let lvl_start = o.child("w:lvl").and_then(|l| l.child_val("w:start")).and_then(u32_of);
                    start_overrides.push((lvl, lvl_start.unwrap_or(s)));
                }
                // A whole level definition replaces the abstract list's for this list.
                if let Some(l) = o.child("w:lvl") {
                    let mut def = self.level(l, lvl as usize);
                    pic(&mut def, l);
                    level_overrides.push((lvl, def));
                }
            }
            nums.push(Num { id, abstract_id: abs, start_overrides, level_overrides });
        }
        // Abstracts that only link to a numbering style take that style's list levels.
        for (aid, style) in links {
            let num = self.doc.styles.get(&self.pc.style_id(&style)).and_then(|s| s.para.numbering).map(|n| n.num);
            let src = num.and_then(|n| nums.iter().find(|x: &&Num| x.id == n)).map(|x| x.abstract_id);
            let levels = src.filter(|s| *s != aid).and_then(|s| abstracts.iter().find(|a: &&AbstractNum| a.id == s)).map(|a| a.levels.clone());
            if let (Some(levels), Some(a)) = (levels, abstracts.iter_mut().find(|a| a.id == aid)) {
                a.levels = levels;
            }
        }
        // Word ignores `w:lvlRestart` in a level override ([MS-OI29500] 2.1.282): the level keeps
        // its abstract list's restart rule.
        for n in &mut nums {
            let Some(a) = abstracts.iter().find(|a| a.id == n.abstract_id) else { continue };
            for (lvl, def) in &mut n.level_overrides {
                if let Some(base) = a.levels.get(*lvl as usize) {
                    def.restart = base.restart;
                    def.restart_after = base.restart_after;
                }
            }
        }
        Arc::make_mut(&mut self.doc.numbering).abstracts = abstracts;
        Arc::make_mut(&mut self.doc.numbering).nums = nums;
        Arc::make_mut(&mut self.doc.numbering).num_id_mac_at_cleanup = root.child_val("w:numIdMacAtCleanup").and_then(u32_of);
        Ok(())
    }

    /// A list a paragraph or paragraph style names (`w:numPr`, ECMA-376 §17.3.1.19) that the
    /// numbering part doesn't define (no part, no `w:num` of that id, or one whose abstract list
    /// is missing) is numbered as Word numbers it (measured in Microsoft 365 Word): with one
    /// made-up list, decimal `%1.` to `%9.`, each level 0.5" further in with a 0.5" hanging
    /// indent. Each such list counts on its own. List 0 is "no list".
    pub(super) fn add_default_lists(&mut self) {
        /// Most lists given the default list per file.
        const MAX_DEFAULT_LISTS: usize = 10_000;
        let mut named = std::mem::take(&mut self.named_lists);
        let styles = &self.doc.styles;
        named.extend(styles.styles.iter().map(|s| &s.para).chain([&styles.default_para]).filter_map(|p| p.numbering).map(|n| n.num));
        let index = wordcraft_doc::numbering::NumberingIndex::new(&self.doc.numbering);
        let missing: Vec<u32> =
            named.into_iter().filter(|&n| n != 0 && n != props::LEVEL_ONLY && index.abstract_of(n).is_none()).take(MAX_DEFAULT_LISTS).collect();
        if missing.is_empty() {
            return;
        }
        let numbering = Arc::make_mut(&mut self.doc.numbering);
        let largest = numbering.abstracts.iter().map(|a| a.id).max();
        let Some(abstract_id) = wordcraft_doc::free_id(largest, numbering.abstracts.iter().map(|a| a.id), 0) else { return };
        let levels = (0..9u8)
            .map(|i| {
                let n = f32::from(i) + 1.0;
                Level {
                    text: format!("%{}.", i + 1),
                    indent: 36.0 * n,
                    hanging: 36.0,
                    // Word's saved list sets a number tab at the indent.
                    tab: Some(36.0 * n),
                    ..Level::default()
                }
            })
            .collect();
        numbering.abstracts.push(AbstractNum { id: abstract_id, levels, ..AbstractNum::default() });
        for id in missing {
            // The first `w:num` of an id is the one used; one whose abstract list is missing
            // takes the made-up one.
            match numbering.nums.iter_mut().find(|n| n.id == id) {
                Some(n) => n.abstract_id = abstract_id,
                None => numbering.nums.push(Num { id, abstract_id, ..Num::default() }),
            }
        }
    }

    /// The picture bullets of numbering part `path` (`w:numPicBullet`, ECMA-376 §17.9.20) by id:
    /// a VML `w:pict` (`v:imagedata r:id`) or a DrawingML `w:drawing` (`a:blip r:embed`), the
    /// latter also as an `mc:AlternateContent` choice with the VML as its fallback. The picture is
    /// a relationship of the numbering part. One that is missing or not a picture format is left
    /// out, so its levels keep their character bullet.
    fn picture_bullets(&mut self, root: &El, path: &str) -> std::collections::HashMap<u32, PictureBullet> {
        let mut out = std::collections::HashMap::new();
        let mut rels = None;
        for pb in root.children("w:numPicBullet").take(10_000) {
            let Some(id) = pb.attr("w:numPicBulletId").and_then(u32_of) else { continue };
            let Some((rid, w, h)) = picture_bullet_ref(pb) else { continue };
            let rels = rels.get_or_insert_with(|| self.pkg.rels(path));
            let Some(media) = self.media_for(rels, &rid) else { continue };
            if !self.doc.media.get(&media).is_some_and(|b| picture_format(b)) {
                continue;
            }
            out.entry(id).or_insert(PictureBullet { media, w, h });
        }
        out
    }

    fn level(&self, l: &El, i: usize) -> Level {
        let mut lv = default_level(i);
        // A level without `w:start` starts at 0, the schema default (ECMA-376 §17.9.25).
        lv.start = l.child_val("w:start").and_then(u32_of).unwrap_or(0);
        if let Some(f) = l.child_val("w:numFmt") {
            lv.format = NumFormat::from_ooxml(f);
        }
        lv.text = l.child_val("w:lvlText").map(|t| t.chars().take(64).collect()).unwrap_or_default();
        if let Some(j) = l.child_val("w:lvlJc") {
            lv.align = props::align(j);
        }
        if let Some(ind) = l.child("w:pPr").and_then(|p| p.child("w:ind")) {
            if let Some(v) = tw_i16(ind, "w:left").or_else(|| tw_i16(ind, "w:start")) {
                lv.indent = v;
            }
            if let Some(h) = tw_i16(ind, "w:hanging") {
                lv.hanging = h;
            } else if let Some(f) = tw_i16(ind, "w:firstLine") {
                lv.hanging = -f;
            }
        }
        if let Some(r) = l.child("w:rPr") {
            lv.chr = self.pc.rpr(r);
        }
        lv.suffix = match l.child_val("w:suff") {
            Some("space") => LevelSuffix::Space,
            Some("nothing") => LevelSuffix::Nothing,
            _ => LevelSuffix::Tab,
        };
        lv.legal = flag(l, "w:isLgl").unwrap_or(false);
        let restart = l.child_val("w:lvlRestart").and_then(int);
        lv.restart = restart.is_none_or(|v| v != 0);
        lv.restart_after = restart.filter(|v| (1..=9).contains(v)).map(|v| v as u8);
        // The tab stop after the number ("num" tab in the level's paragraph properties).
        lv.tab = l
            .child("w:pPr")
            .and_then(|p| p.child("w:tabs"))
            .and_then(|t| t.children("w:tab").find(|t| t.attr("w:val") == Some("num")))
            .and_then(|t| tw(t, "w:pos"))
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(-1584.0, 1584.0));
        lv.style = l.child_val("w:pStyle").filter(|s| !s.is_empty()).map(|s| self.pc.style_id(s));
        // Kept from the file (ECMA-376 §17.9.6, §17.9.10): the template code (ST_LongHexNumber),
        // the tentative flag (ST_OnOff) and a Word 6/95 level's settings.
        lv.tplc = l.attr("w:tplc").filter(|v| v.len() == 8 && v.bytes().all(|b| b.is_ascii_hexdigit())).map(str::to_ascii_uppercase);
        lv.tentative = l.attr("w:tentative").is_some_and(|v| matches!(v.trim(), "1" | "true" | "on"));
        lv.legacy = l.child("w:legacy").map(|g| {
            let twips = |k: &str| g.attr(k).and_then(int).map(|v| v.clamp(-31_680, 31_680) as i32);
            LegacyLevel {
                legacy: g.attr("w:legacy").map(|v| !matches!(v.trim(), "0" | "false" | "off")),
                space: twips("w:legacySpace"),
                indent: twips("w:legacyIndent"),
            }
        });
        lv
    }
}

/// The picture relationship id and own size (points, 0 when not given) of a `w:numPicBullet`.
fn picture_bullet_ref(pb: &El) -> Option<(String, f32, f32)> {
    let size = |v: Option<&str>, per_pt: f32| v.and_then(|v| measure(v, per_pt)).filter(|v| v.is_finite()).unwrap_or(0.0).clamp(0.0, MAX_LEN_PT);
    let drawing = |d: &El| {
        let blip = d.find("a:blip")?;
        let rid = blip.attr("r:embed").filter(|r| !r.is_empty())?;
        let ext = d.find("wp:extent");
        Some((rid.to_string(), size(ext.and_then(|e| e.attr("cx")), 12_700.0), size(ext.and_then(|e| e.attr("cy")), 12_700.0)))
    };
    let vml = |p: &El| {
        let data = p.find("v:imagedata")?;
        let rid = data.attr("r:id").or_else(|| data.attr("o:relid")).filter(|r| !r.is_empty())?;
        let style = p.find("v:shape").and_then(|s| s.attr("style")).unwrap_or("");
        let css = |k: &str| style.split(';').filter_map(|d| d.split_once(':')).find(|(n, _)| n.trim().eq_ignore_ascii_case(k)).map(|(_, v)| v.trim());
        Some((rid.to_string(), size(css("width"), 1.0), size(css("height"), 1.0)))
    };
    let direct = |e: &El| e.child("w:drawing").and_then(drawing).or_else(|| e.child("w:pict").and_then(vml));
    direct(pb).or_else(|| {
        let alt = pb.child("mc:AlternateContent")?;
        alt.children("mc:Choice").find_map(direct).or_else(|| alt.child("mc:Fallback").and_then(direct))
    })
}

/// Whether `bytes` start like a picture format a bullet can show (PNG, JPEG, GIF, BMP, TIFF,
/// WMF, EMF).
fn picture_format(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG")
        || bytes.starts_with(&[0xFF, 0xD8])
        || bytes.starts_with(b"GIF8")
        || bytes.starts_with(b"BM")
        || bytes.starts_with(b"II*\0")
        || bytes.starts_with(b"MM\0*")
        || bytes.starts_with(&[0xD7, 0xCD, 0xC6, 0x9A])
        || bytes.starts_with(&[1, 0, 9, 0])
        || bytes.starts_with(&[2, 0, 9, 0])
        || bytes.get(40..44) == Some(b" EMF")
}

/// The English id of the default style of its kind, which the writer flags on its own.
fn english_default(kind: StyleKind, id: &str) -> bool {
    matches!(
        (kind, id),
        (StyleKind::Paragraph, "Normal")
            | (StyleKind::Character, "DefaultParagraphFont")
            | (StyleKind::Table, "TableNormal")
            | (StyleKind::Numbering, "NoList")
    )
}

/// A level as the file defines it before its own elements: no indents (a level without `w:ind`
/// leaves the label at the paragraph's left edge, as Word shows it), no text.
fn default_level(_i: usize) -> Level {
    Level { indent: 0.0, hanging: 0.0, text: String::new(), ..Level::default() }
}

/// A `w:basedOn` loop is an error (ECMA-376 Part 1 §17.7.4.3) that Word repairs by cutting one link
/// per loop, chosen by the order of the styles part (Word-measured): from each style not yet
/// reached, in file order, follow the bases; when the next base is already on the path, the style
/// before the current one on the path loses its base. Paragraph and character styles only; table
/// and numbering styles are resolved as before.
fn cut_based_on_loops(sheet: &mut StyleSheet) {
    let n = sheet.styles.len();
    let mut index: std::collections::HashMap<&str, usize> = std::collections::HashMap::with_capacity(n);
    for (i, s) in sheet.styles.iter().enumerate() {
        index.entry(s.id.as_str()).or_insert(i);
    }
    let walked = |k: StyleKind| matches!(k, StyleKind::Paragraph | StyleKind::Character);
    // 0: not reached, 1: on the current path, 2: finished.
    let mut state = vec![0u8; n];
    let mut cuts = Vec::new();
    for start in 0..n {
        if state.get(start) != Some(&0) || sheet.styles.get(start).is_none_or(|s| !walked(s.kind)) {
            continue;
        }
        let mut path = vec![start];
        if let Some(st) = state.get_mut(start) {
            *st = 1;
        }
        let mut cur = start;
        loop {
            let next = sheet.styles.get(cur).and_then(|s| s.based_on.as_deref()).and_then(|b| index.get(b).copied());
            let Some(next) = next else { break };
            if sheet.styles.get(next).is_none_or(|s| !walked(s.kind)) {
                break;
            }
            match state.get(next) {
                Some(1) => {
                    // The loop closes: cut the link that led to the current style (a style based
                    // on itself loses that base).
                    cuts.push(if path.len() >= 2 { path.get(path.len() - 2).copied().unwrap_or(cur) } else { cur });
                    break;
                }
                Some(0) => {
                    path.push(next);
                    if let Some(st) = state.get_mut(next) {
                        *st = 1;
                    }
                    cur = next;
                }
                _ => break,
            }
        }
        for i in path {
            if let Some(st) = state.get_mut(i) {
                *st = 2;
            }
        }
    }
    for i in cuts {
        if let Some(s) = sheet.styles.get_mut(i) {
            s.based_on = None;
        }
    }
}

/// WordCraft used to save Table Grid with no base, so Word gave those tables no cell margins though
/// they were written with them in view: they keep what WordCraft showed, and Word shows the same
/// after a save. Word itself always writes this base.
fn base_table_grid_on_normal_table(sheet: &mut StyleSheet) {
    let Some(normal) = sheet.styles.iter().find(|s| s.is_normal_table()).map(|s| s.id.clone()) else { return };
    for st in sheet.styles.iter_mut().filter(|s| s.kind == StyleKind::Table && s.based_on.is_none() && s.name.eq_ignore_ascii_case("Table Grid")) {
        st.based_on = Some(normal.clone());
    }
}
