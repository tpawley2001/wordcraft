use super::parts::push_part;
use super::{CT_WML, Document, PartRels, W, Writer, math, rt, story, xml};
use wordcraft_doc::section::MultiplePages;

/// The file id of the first footnote or endnote: after the separators (-1, 0) and the
/// continuation notice (1), when the document has one.
pub(super) fn note_id_base(doc: &Document, foot: bool) -> usize {
    let seps = if foot { &doc.footnote_separators } else { &doc.endnote_separators };
    if seps.continuation_notice.is_some() { 2 } else { 1 }
}

/// Whether the footnotes (or endnotes) part is written: there are notes, or separators of the
/// document's own to keep.
pub(super) fn notes_part(doc: &Document, wr: &Writer<'_>, foot: bool) -> bool {
    let (ids, seps) = if foot { (&wr.footnotes, &doc.footnote_separators) } else { (&wr.endnotes, &doc.endnote_separators) };
    !ids.is_empty() || !seps.is_empty()
}

/// `w:stylePaneFormatFilter` (with the attribute form when the file had it) and
/// `w:stylePaneSortMethod` (ECMA-376 Part 1 §17.15.1.85, §17.15.1.86).
fn write_style_pane(w: &mut W, pane: &wordcraft_doc::StylePaneOptions) {
    let f = pane.filter;
    let val = format!("{f:04X}");
    let bit = |b: u16| if f & b == b { "1" } else { "0" };
    // The four direct-formatting attributes are one group of bits in `w:val`.
    let direct = bit(0x0F00);
    let mut a: Vec<(&str, &str)> = vec![("w:val", &val)];
    if pane.filter_attrs {
        a.extend([
            ("w:allStyles", bit(0x0001)),
            ("w:customStyles", bit(0x0002)),
            ("w:latentStyles", bit(0x0004)),
            ("w:stylesInUse", bit(0x0008)),
            ("w:headingStyles", bit(0x0020)),
            ("w:numberingStyles", bit(0x0010)),
            ("w:tableStyles", bit(0x0040)),
            ("w:directFormattingOnRuns", direct),
            ("w:directFormattingOnParagraphs", direct),
            ("w:directFormattingOnNumbering", direct),
            ("w:directFormattingOnTables", direct),
            ("w:clearFormatting", bit(0x1000)),
            ("w:top3HeadingStyles", bit(0x2000)),
            ("w:visibleStyles", bit(0x4000)),
            ("w:alternateStyleNames", bit(0x8000)),
        ]);
    }
    w.empty("w:stylePaneFormatFilter", &a);
    if let Some(sort) = pane.sort {
        w.empty("w:stylePaneSortMethod", &[("w:val", &format!("{:04X}", sort.code()))]);
    }
}

/// `w:view` (§17.15.1.92), between `w:writeProtection` and `w:zoom`; Print Layout writes none.
fn write_view(w: &mut W, view: Option<wordcraft_doc::SavedView>) {
    let Some(view) = view else { return };
    let val = match view {
        wordcraft_doc::SavedView::Web => "web",
        wordcraft_doc::SavedView::Outline => "outline",
        wordcraft_doc::SavedView::Draft => "normal",
    };
    w.empty("w:view", &[("w:val", val)]);
}

/// `w:zoom` (§17.15.1.95): the saved zoom, 100% when there is none.
fn write_zoom(w: &mut W, zoom: Option<wordcraft_doc::Zoom>) {
    let zoom = zoom.unwrap_or(wordcraft_doc::Zoom { percent: 100, fit: None });
    let percent = zoom.percent.clamp(10, 500).to_string();
    match zoom.fit {
        Some(fit) => {
            let val = match fit {
                wordcraft_doc::ZoomFit::OnePage => "fullPage",
                wordcraft_doc::ZoomFit::PageWidth => "bestFit",
                wordcraft_doc::ZoomFit::TextWidth => "textFit",
            };
            w.empty("w:zoom", &[("w:val", val), ("w:percent", &percent)]);
        }
        None => w.empty("w:zoom", &[("w:percent", &percent)]),
    }
}

/// File › Options › Save › Embed fonts in the file and its sub-options (§17.8.3.8, §17.8.3.7,
/// §17.8.3.16), in CT_Settings order, after `w:printFormsData`.
fn write_font_embedding(w: &mut W, s: &wordcraft_doc::Settings) {
    for (on, el) in
        [(s.embed_true_type_fonts, "w:embedTrueTypeFonts"), (s.embed_system_fonts, "w:embedSystemFonts"), (s.save_subset_fonts, "w:saveSubsetFonts")]
    {
        if on {
            w.empty(el, &[]);
        }
    }
}

/// The document's print settings, in CT_Settings order: `w:printPostScriptOverText`
/// (§17.15.1.63, after `w:displayBackgroundShape`), then `w:printFormsData` (§17.15.1.67, after
/// `w:printFractionalCharacterWidth` and before `w:embedTrueTypeFonts`).
fn write_print_flags(w: &mut W, s: &wordcraft_doc::Settings) {
    if s.print_postscript_over_text {
        w.empty("w:printPostScriptOverText", &[]);
    }
    if s.print_forms_data {
        w.empty("w:printFormsData", &[]);
    }
}

/// `w:settings`, its children in the schema's order (CT_Settings is a sequence). `template_rel`
/// is the id of the attached template's relationship, when there is one.
pub(super) fn settings_xml(doc: &Document, footnotes: bool, endnotes: bool, template_rel: Option<&str>, mail_merge: Option<&str>) -> Vec<u8> {
    let s = &doc.settings;
    let s_notes = (&doc.footnote_separators, &doc.endnote_separators);
    let mut w = W::new();
    let ns = xml::body_ns();
    let ns_refs: Vec<(&str, &str)> = ns.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    w.open("w:settings", &ns_refs);
    // §17.15.1.93: the first child of CT_Settings, before `w:view` and `w:zoom`.
    write_protection(&mut w, s.write_protection.as_ref());
    write_view(&mut w, s.view);
    write_zoom(&mut w, s.zoom);
    // §17.15.1.70 / §17.15.1.69, right after `w:zoom` in CT_Settings.
    if s.remove_personal_info {
        w.empty("w:removePersonalInformation", &[]);
    }
    if s.remove_date_time {
        w.empty("w:removeDateAndTime", &[]);
    }
    if s.page_color.is_some() || s.page_picture.is_some() || s.page_gradient.is_some() || s.page_pattern.is_some() {
        w.empty("w:displayBackgroundShape", &[]);
    }
    write_print_flags(&mut w, s);
    write_font_embedding(&mut w, s);
    if s.mirror_margins {
        w.empty("w:mirrorMargins", &[]);
    }
    // §17.15.1.16 / §17.15.1.17, after `w:alignBordersAndEdges` and before `w:gutterAtTop`.
    if s.borders_do_not_surround_header {
        w.empty("w:bordersDoNotSurroundHeader", &[]);
    }
    if s.borders_do_not_surround_footer {
        w.empty("w:bordersDoNotSurroundFooter", &[]);
    }
    write_gutter_at_top(&mut w, doc);
    if let Some(id) = template_rel {
        w.empty("w:attachedTemplate", &[("r:id", id)]);
    }
    if s.link_styles {
        w.empty("w:linkStyles", &[]);
    }
    if let Some(pane) = &s.style_pane {
        write_style_pane(&mut w, pane);
    }
    if let Some(xml) = mail_merge {
        w.raw(xml);
    }
    if s.track_changes {
        w.empty("w:trackRevisions", &[]);
    }
    if !s.track_moves {
        w.empty("w:doNotTrackMoves", &[]);
    }
    if !s.track_formatting {
        w.empty("w:doNotTrackFormatting", &[]);
    }
    write_document_protection(&mut w, s);
    write_formatting_locks(&mut w, s);
    w.val("w:defaultTabStop", &crate::units::twips(s.default_tab.clamp(1.0, 1584.0)));
    write_hyphenation(&mut w, s);
    write_style_defaults(&mut w, s);
    if s.even_odd_headers {
        w.empty("w:evenAndOddHeaders", &[]);
    }
    write_book_fold(&mut w, s);
    write_drawing_grid(&mut w, s);
    if s.do_not_shade_form_data {
        w.empty("w:doNotShadeFormData", &[]);
    }
    if s.compat_flags.no_punctuation_kerning {
        w.empty("w:noPunctuationKerning", &[]);
    }
    // Word saves a document opened from RTF with Compress punctuation in compatibility mode 11
    // (see `write_compatibility_settings`), so the reopened copy keeps squeezing spaces like RTF.
    let char_spacing = if s.rtf_justification && s.char_spacing == wordcraft_doc::CharSpacing::DoNotCompress {
        wordcraft_doc::CharSpacing::CompressPunctuation
    } else {
        s.char_spacing
    };
    w.val("w:characterSpacingControl", char_spacing.to_ooxml());
    // §17.15.1.65, after `w:characterSpacingControl`.
    if s.two_per_sheet {
        w.empty("w:printTwoOnOne", &[]);
    }
    write_kinsoku(&mut w, &s.kinsoku);
    write_note_settings(&mut w, s, s_notes, footnotes, endnotes);
    write_compatibility_settings(&mut w, doc);
    write_doc_vars(&mut w, &s.doc_vars);
    if let Some(m) = &s.math {
        math::math_pr(&mut w, m);
    }
    write_captions(&mut w, &s.captions);
    w.close("w:settings");
    w.into_bytes()
}

/// `w:strictFirstAndLastChars`, `w:noLineBreaksAfter` and `w:noLineBreaksBefore` (§17.15.1.82,
/// §17.15.1.58, §17.15.1.59), in CT_Settings order, each list in the order the file had it.
fn write_kinsoku(w: &mut W, k: &wordcraft_doc::KinsokuSettings) {
    if k.strict {
        w.empty("w:strictFirstAndLastChars", &[]);
    }
    for c in &k.custom {
        if let Some(v) = &c.no_end {
            w.empty("w:noLineBreaksAfter", &[("w:lang", &c.lang), ("w:val", v)]);
        }
    }
    for c in &k.custom {
        if let Some(v) = &c.no_start {
            w.empty("w:noLineBreaksBefore", &[("w:lang", &c.lang), ("w:val", v)]);
        }
    }
}

/// `w:documentProtection` (§17.15.1.29): the editing restriction, when there is one.
// CT_Settings order (§17.15.1.78): clickAndTypeStyle, defaultTableStyle, evenAndOddHeaders.
fn write_style_defaults(w: &mut W, s: &wordcraft_doc::Settings) {
    if let Some(style) = s.click_and_type_style.as_deref().filter(|v| !v.is_empty()) {
        w.val("w:clickAndTypeStyle", style);
    }
    if let Some(id) = s.default_table_style.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
        w.val("w:defaultTableStyle", id);
    }
}

fn write_document_protection(w: &mut W, s: &wordcraft_doc::Settings) {
    if let Some(p) = &s.protection {
        let mut a: Vec<(&str, &str)> = Vec::new();
        if p != "none" {
            a.push(("w:edit", p));
        }
        if s.protect_formatting {
            a.push(("w:formatting", "1"));
        }
        a.push(("w:enforcement", "1"));
        // Only the hash attributes the reader keeps, each once.
        for name in crate::read::PROTECTION_HASH_ATTRS {
            if let Some((_, v)) = s.protect_hash.iter().find(|(k, _)| k == name) {
                a.push((name, v));
            }
        }
        w.empty("w:documentProtection", &a);
    }
}

/// The hyphenation settings, in schema order: autoHyphenation, consecutiveHyphenLimit,
/// hyphenationZone, doNotHyphenateCaps.
fn write_hyphenation(w: &mut W, s: &wordcraft_doc::Settings) {
    if s.auto_hyphenation {
        w.empty("w:autoHyphenation", &[]);
    }
    // Schema order: consecutiveHyphenLimit, hyphenationZone, doNotHyphenateCaps.
    if s.consecutive_hyphen_limit > 0 {
        w.val("w:consecutiveHyphenLimit", &s.consecutive_hyphen_limit.min(32_767).to_string());
    }
    if s.hyphenation_zone.is_finite() && (s.hyphenation_zone - wordcraft_doc::DEFAULT_HYPHENATION_ZONE).abs() > 0.01 {
        w.val("w:hyphenationZone", &crate::units::twips(s.hyphenation_zone.clamp(0.0, 1584.0)));
    }
    if !s.hyphenate_caps {
        w.empty("w:doNotHyphenateCaps", &[]);
    }
}

/// The drawing grid's spacing, display intervals and origin (§17.15.1.43-48), in schema order.
fn write_drawing_grid(w: &mut W, s: &wordcraft_doc::Settings) {
    for (tag, v) in [("w:drawingGridHorizontalSpacing", s.grid_h), ("w:drawingGridVerticalSpacing", s.grid_v)] {
        if v.is_finite() && (v - wordcraft_doc::DEFAULT_GRID).abs() > 0.01 {
            w.val(tag, &crate::units::twips(v.clamp(0.5, 1584.0)));
        }
    }
    w.val("w:displayHorizontalDrawingGridEvery", &s.grid_every_h.min(127).to_string());
    w.val("w:displayVerticalDrawingGridEvery", &s.grid_every_v.min(127).to_string());
    if !s.grid_use_margins {
        w.empty("w:doNotUseMarginsForDrawingGridOrigin", &[]);
        for (tag, v) in [("w:drawingGridHorizontalOrigin", s.grid_origin_x), ("w:drawingGridVerticalOrigin", s.grid_origin_y)] {
            if v.is_finite() && v.abs() > 0.01 {
                w.val(tag, &crate::units::twips(v.clamp(0.0, 1584.0)));
            }
        }
    }
}

/// `w:docVars` (§17.15.1.32): the document variables, in order; nothing when there are none.
fn write_doc_vars(w: &mut W, vars: &[wordcraft_doc::DocVar]) {
    if vars.is_empty() {
        return;
    }
    w.open("w:docVars", &[]);
    for v in vars {
        w.empty("w:docVar", &[("w:name", &v.name), ("w:val", &v.value)]);
    }
    w.close("w:docVars");
}

/// Formatting restriction switches follow document protection in CT_Settings order.
fn write_formatting_locks(w: &mut W, s: &wordcraft_doc::Settings) {
    for (on, name) in
        [(s.auto_format_override, "w:autoFormatOverride"), (s.style_lock_theme, "w:styleLockTheme"), (s.style_lock_qf_set, "w:styleLockQFSet")]
    {
        if on {
            w.empty(name, &[]);
        }
    }
}

/// `w:writeProtection` (§17.15.1.93): Read-only recommended and the password to modify's hash.
fn write_protection(w: &mut W, wp: Option<&wordcraft_doc::WriteProtection>) {
    let Some(wp) = wp.filter(|wp| !wp.is_empty()) else { return };
    let mut a: Vec<(&str, &str)> = Vec::new();
    if wp.recommended {
        a.push(("w:recommended", "1"));
    }
    // Only the hash attributes the reader keeps, each once.
    for name in crate::read::PROTECTION_HASH_ATTRS {
        if let Some((_, v)) = wp.hash.iter().find(|(k, _)| k == name) {
            a.push((name, v));
        }
    }
    w.empty("w:writeProtection", &a);
}

fn write_note_settings(
    w: &mut W,
    settings: &wordcraft_doc::Settings,
    separators: (&wordcraft_doc::NoteSeparators, &wordcraft_doc::NoteSeparators),
    footnotes: bool,
    endnotes: bool,
) {
    // A footnote placement read from settings.xml (which Word ignores) goes back as it was read.
    let foot = wordcraft_doc::section::NoteProps { pos: settings.footnote_pr.pos.or(settings.docx_footnote_pos), ..settings.footnote_pr };
    for (tag, fmt, pr, used, el) in [
        ("w:footnotePr", settings.footnote_format, &foot, footnotes, "w:footnote"),
        ("w:endnotePr", settings.endnote_format, &settings.endnote_pr, endnotes, "w:endnote"),
    ] {
        w.open(tag, &[]);
        story::note_pr_inner(w, &wordcraft_doc::section::NoteProps { num_fmt: Some(fmt), ..*pr });
        if used {
            w.empty(el, &[("w:id", "-1")]);
            w.empty(el, &[("w:id", "0")]);
            let seps = if el == "w:footnote" { separators.0 } else { separators.1 };
            if seps.continuation_notice.is_some() {
                w.empty(el, &[("w:id", "1")]);
            }
        }
        w.close(tag);
    }
}

/// `w:captions` (ECMA-376 §17.15.1.18), when the document has caption labels or AutoCaption.
pub(crate) fn write_captions(w: &mut W, c: &wordcraft_doc::Captions) {
    if c.is_empty() {
        return;
    }
    w.open("w:captions", &[]);
    for l in c.labels.iter().take(wordcraft_doc::MAX_CAPTION_ENTRIES) {
        let heading = l.heading.min(9).to_string();
        let mut a: Vec<(&str, &str)> = vec![("w:name", &l.name), ("w:pos", if l.above { "above" } else { "below" })];
        if wordcraft_doc::CAPTION_NUM_FORMATS.contains(&l.num_fmt.as_str()) {
            a.push(("w:numFmt", &l.num_fmt));
        }
        if l.chapter {
            a.push(("w:chapNum", "1"));
        }
        if l.heading > 0 {
            a.push(("w:heading", &heading));
        }
        a.push(("w:sep", l.separator.ooxml()));
        if l.no_label {
            a.push(("w:noLabel", "1"));
        }
        w.empty("w:caption", &a);
    }
    if !c.auto.is_empty() {
        w.open("w:autoCaptions", &[]);
        for a in c.auto.iter().take(wordcraft_doc::MAX_CAPTION_ENTRIES) {
            w.empty("w:autoCaption", &[("w:name", &a.object), ("w:caption", &a.label)]);
        }
        w.close("w:autoCaptions");
    }
    w.close("w:captions");
}

fn write_compatibility_settings(w: &mut W, doc: &Document) {
    w.open("w:compat", &[]);
    // CT_Compat: the older switches, in schema order, come before the `w:compatSetting`s.
    let s = &doc.settings;
    let f = &s.compat_flags;
    let mut on: Vec<&str> = [
        (s.wp_justification, "w:wpJustification"),
        (s.no_tab_hang_ind, "w:noTabHangInd"),
        (s.no_leading, "w:noLeading"),
        (s.balance_sbcs_dbcs_width, "w:balanceSingleByteDoubleByteWidth"),
        (s.do_not_expand_shift_return, "w:doNotExpandShiftReturn"),
        (s.suppress_top_spacing, "w:suppressTopSpacing"),
        (s.ext_leading_2pt_only, "w:suppressTopSpacingWP"),
        (s.wrap_trail_spaces, "w:wrapTrailSpaces"),
        (s.footnote_layout_like_ww8, "w:footnoteLayoutLikeWW8"),
        (s.sum_paragraph_spacing, "w:doNotUseHTMLParagraphAutoSpacing"),
        (s.use_word97_line_break_rules, "w:useWord97LineBreakRules"),
        (s.grow_autofit, "w:growAutofit"),
        (s.dont_use_indent_as_numbering_tab, "w:doNotUseIndentAsNumberingTabStop"),
        (s.allow_space_of_same_style_in_table, "w:allowSpaceOfSameStyleInTable"),
        (s.split_pg_break_and_para_mark, "w:splitPgBreakAndParaMark"),
        (s.do_not_vert_align_in_txbx, "w:doNotVertAlignInTxbx"),
        (s.adjust_line_height_in_table, "w:adjustLineHeightInTable"),
        (f.space_for_ul, "w:spaceForUL"),
        (f.ul_trail_space, "w:ulTrailSpace"),
        (f.print_col_black, "w:printColBlack"),
        (f.show_breaks_in_frames, "w:showBreaksInFrames"),
        (f.suppress_sp_bf_after_pg_brk, "w:suppressSpBfAfterPgBrk"),
        (f.swap_borders_facing_pages, "w:swapBordersFacingPages"),
        (f.use_printer_metrics, "w:usePrinterMetrics"),
        (f.do_not_suppress_paragraph_borders, "w:doNotSuppressParagraphBorders"),
        (f.shape_layout_like_ww8, "w:shapeLayoutLikeWW8"),
        (f.align_tables_row_by_row, "w:alignTablesRowByRow"),
        (f.forget_last_tab_alignment, "w:forgetLastTabAlignment"),
        (f.auto_space_like_word95, "w:autoSpaceLikeWord95"),
        (f.no_space_raise_lower, "w:noSpaceRaiseLower"),
        (f.layout_raw_table_width, "w:layoutRawTableWidth"),
        (f.do_not_break_wrapped_tables, "w:doNotBreakWrappedTables"),
        (f.do_not_snap_to_grid_in_cell, "w:doNotSnapToGridInCell"),
        (f.display_hangul_fixed_width, "w:displayHangulFixedWidth"),
        (f.do_not_vert_align_cell_with_sp, "w:doNotVertAlignCellWithSp"),
        (f.do_not_break_constrained_forced_table, "w:doNotBreakConstrainedForcedTable"),
        (f.cached_col_balance, "w:cachedColBalance"),
    ]
    .into_iter()
    .filter_map(|(v, name)| v.then_some(name))
    .collect();
    on.sort_by_key(|n| super::settings_merge::compat_rank(n));
    for name in on {
        w.empty(name, &[]);
    }
    // An absent source mode uses legacy layout internally, but must stay absent so
    // reopening still selects the application-defined document defaults.
    // A document opened from RTF keeps the mode it opened in (11, or 12 with `\nouicompat`), as
    // Word saves an RTF file; one still in mode 15 is saved in mode 11. With Compress punctuation
    // that keeps its space squeezing (`Settings::squeezes_like_rtf`).
    let rtf = doc.settings.rtf_justification;
    if !doc.styles.builtin_word_defaults || doc.settings.compat_mode >= 15 || rtf {
        let mode = if rtf && doc.settings.compat_mode >= 15 { 11 } else { doc.settings.compat_mode };
        let mode = mode.clamp(11, 15).to_string();
        w.empty("w:compatSetting", &[("w:name", "compatibilityMode"), ("w:uri", "http://schemas.microsoft.com/office/word"), ("w:val", &mode)]);
    }
    w.close("w:compat");
}

/// `w:adjustLineHeightInTable` (ECMA-376 Part 1 §17.15.3.1), when on. CT_Compat puts it after
/// `w:forgetLastTabAlignment` and before `w:autoSpaceLikeWord95`.
/// Is `d` a usable `w16cid:durableId`: 1–8 hex digits, below 0x7FFFFFFF, not 0?
pub(crate) fn durable_id_ok(d: &str) -> bool {
    d.len() <= 8 && u32::from_str_radix(d, 16).is_ok_and(|v| v != 0 && v < 0x7FFF_FFFF)
}

/// `commentsIds.xml` (paragraph id → durable id) and `commentsExtensible.xml` (durable id → UTC
/// date) for the comments that got paragraph ids. Durable ids read from the file are kept (unique
/// ones); comments without one get the next free id. Word uses them to keep tracking a comment
/// across saves and for its UTC time.
pub(super) fn write_comment_ids(
    doc: &Document,
    comment_paras: &[(u32, String)],
    entries: &mut Vec<(String, Vec<u8>)>,
    overrides: &mut Vec<(String, String)>,
    rels: &mut PartRels,
) {
    if comment_paras.is_empty() {
        return;
    }
    // Keep the existing exact-string reservation rule, including comments without a written part.
    let reserved: std::collections::HashSet<&str> = doc.comments.values().filter_map(|c| c.durable_id.as_deref()).collect();
    let mut used: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut next = 0x1000_0000u32;
    let mut rows: Vec<(String, String, Option<String>)> = Vec::new();
    for (cid, pid) in comment_paras {
        let Some(c) = doc.comments.get(cid) else { continue };
        let kept = c.durable_id.as_deref().filter(|d| durable_id_ok(d)).map(|d| format!("{:08X}", u32::from_str_radix(d, 16).unwrap_or(0)));
        let durable = match kept.filter(|d| !used.contains(d)) {
            Some(d) => d,
            None => loop {
                next = next.saturating_add(1);
                let d = format!("{next:08X}");
                if !used.contains(&d) && !reserved.contains(d.as_str()) {
                    break d;
                }
            },
        };
        used.insert(durable.clone());
        // Only a known UTC time: `w:date` is local time, often with a `Z` it doesn't mean.
        // Remove date and time on save (#1062): no comment date here either.
        let utc = if doc.settings.remove_date_time { None } else { c.date_utc.clone() };
        rows.push((pid.clone(), durable, utc));
    }
    let mc = "http://schemas.openxmlformats.org/markup-compatibility/2006";
    let mut w = W::new();
    w.open(
        "w16cid:commentsIds",
        &[("xmlns:mc", mc), ("xmlns:w16cid", "http://schemas.microsoft.com/office/word/2016/wordml/cid"), ("mc:Ignorable", "w16cid")],
    );
    for (pid, durable, _) in &rows {
        w.empty("w16cid:commentId", &[("w16cid:paraId", pid), ("w16cid:durableId", durable)]);
    }
    w.close("w16cid:commentsIds");
    rels.add(rt::COMMENTS_IDS, "commentsIds.xml", false);
    push_part(entries, overrides, "word/commentsIds.xml", w.into_bytes(), &format!("{CT_WML}commentsIds+xml"), PartRels::default());

    let mut w = W::new();
    w.open(
        "w16cex:commentsExtensible",
        &[("xmlns:mc", mc), ("xmlns:w16cex", "http://schemas.microsoft.com/office/word/2018/wordml/cex"), ("mc:Ignorable", "w16cex")],
    );
    for (_, durable, utc) in &rows {
        match utc {
            Some(d) => w.empty("w16cex:commentExtensible", &[("w16cex:durableId", durable), ("w16cex:dateUtc", d)]),
            None => w.empty("w16cex:commentExtensible", &[("w16cex:durableId", durable)]),
        }
    }
    w.close("w16cex:commentsExtensible");
    rels.add(rt::COMMENTS_EXTENSIBLE, "commentsExtensible.xml", false);
    push_part(entries, overrides, "word/commentsExtensible.xml", w.into_bytes(), &format!("{CT_WML}commentsExtensible+xml"), PartRels::default());
}

pub(super) fn theme_xml(doc: &Document) -> Vec<u8> {
    // The file's own East Asian, complex-script and per-script fonts, as read
    // (`package::THEME_FONTS`): the theme slots a save keeps resolve through them in Word.
    let kept = doc.passthrough.get(crate::package::THEME_FONTS).map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or_default();
    crate::theme::theme_xml_with(&crate::theme::Theme::of(doc), &kept)
}

/// The author the saved file gives a comment or tracked change when the document removes personal
/// information on save (`w:removePersonalInformation`), as Word does.
pub(crate) const ANONYMOUS_AUTHOR: &str = "Author";

pub(crate) const ANONYMOUS_INITIALS: &str = "A";

/// The `w:author` written for an annotation by `author`: "Author" when the document removes
/// personal information on save, "Unknown" when it has none, else at most the 255 characters Word keeps.
pub(crate) fn annotation_author<'a>(doc: &Document, author: &'a str) -> &'a str {
    if doc.settings.remove_personal_info {
        ANONYMOUS_AUTHOR
    } else if author.is_empty() {
        "Unknown"
    } else {
        crate::clip_chars(author, crate::MAX_AUTHOR_CHARS)
    }
}

pub(super) fn core_xml(doc: &Document) -> Vec<u8> {
    let c = &doc.core;
    // Remove personal information (§17.15.1.70): no creator or last-modified-by in the file.
    let personal = |v: &String| if doc.settings.remove_personal_info { String::new() } else { v.clone() };
    let (creator, last_modified_by) = (personal(&c.creator), personal(&c.last_modified_by));
    let mut w = W::new();
    w.open(
        "cp:coreProperties",
        &[
            ("xmlns:cp", "http://schemas.openxmlformats.org/package/2006/metadata/core-properties"),
            ("xmlns:dc", "http://purl.org/dc/elements/1.1/"),
            ("xmlns:dcterms", "http://purl.org/dc/terms/"),
            ("xmlns:dcmitype", "http://purl.org/dc/dcmitype/"),
            ("xmlns:xsi", "http://www.w3.org/2001/XMLSchema-instance"),
        ],
    );
    // An empty summary property the file had (or that was set) stays an empty element, so Word's
    // DOCPROPERTY still shows nothing for it rather than its unknown-name error. The author is left
    // out when personal information is removed.
    use wordcraft_doc::InFile::Present;
    let f = &c.in_file;
    for (tag, v, keep_empty) in [
        ("dc:title", &c.title, f.title == Present),
        ("dc:subject", &c.subject, f.subject == Present),
        ("dc:creator", &creator, f.creator == Present && !doc.settings.remove_personal_info),
        ("cp:keywords", &c.keywords, f.keywords == Present),
        ("dc:description", &c.description, f.description == Present),
        ("cp:lastModifiedBy", &last_modified_by, false),
        ("cp:category", &c.category, false),
    ] {
        if !v.is_empty() || keep_empty {
            w.leaf(tag, &[], v);
        }
    }
    if c.revision > 0 {
        w.leaf("cp:revision", &[], &c.revision.to_string());
    }
    // `cp:lastPrinted` is an `xs:dateTime`, without `xsi:type`.
    if !c.last_printed.is_empty() && crate::w3cdtf::is_w3cdtf(&c.last_printed) {
        w.leaf("cp:lastPrinted", &[], &crate::w3cdtf::normalize(&c.last_printed));
    }
    for (tag, v) in [("dcterms:created", &c.created), ("dcterms:modified", &c.modified)] {
        // Word repairs a file whose W3CDTF-typed date isn't one; leave such a value out.
        if !v.is_empty() && crate::w3cdtf::is_w3cdtf(v) {
            w.leaf(tag, &[("xsi:type", "dcterms:W3CDTF")], &crate::w3cdtf::normalize(v));
        }
    }
    for (tag, v) in [
        ("cp:contentStatus", &c.content_status),
        ("dc:language", &c.language),
        ("cp:version", &c.version),
        ("dc:identifier", &c.identifier),
        ("cp:contentType", &c.content_type),
    ] {
        if !v.is_empty() {
            w.leaf(tag, &[], v);
        }
    }
    w.close("cp:coreProperties");
    w.into_bytes()
}

/// The extended properties (`CT_Properties`, ECMA-376 Part 1 §22.2.2) in the sequence the schema
/// gives them; [`app_xml`] writes its elements in this order.
const APP_ORDER: [&str; 27] = [
    "Template",
    "Manager",
    "Company",
    "Pages",
    "Words",
    "Characters",
    "PresentationFormat",
    "Lines",
    "Paragraphs",
    "Slides",
    "Notes",
    "TotalTime",
    "HiddenSlides",
    "MMClips",
    "ScaleCrop",
    "HeadingPairs",
    "TitlesOfParts",
    "LinksUpToDate",
    "CharactersWithSpaces",
    "SharedDoc",
    "HyperlinkBase",
    "HLinks",
    "HyperlinksChanged",
    "DigSig",
    "Application",
    "AppVersion",
    "DocSecurity",
];

pub(super) fn app_xml(doc: &Document) -> Vec<u8> {
    let mut props: Vec<(&str, String)> = vec![
        ("Application", "WordCraft".into()),
        ("Words", doc.word_count().to_string()),
        ("Paragraphs", doc.paragraph_count().to_string()),
        ("DocSecurity", "0".into()),
    ];
    // Kept properties, except the personal ones when the file asks Word to remove personal
    // information on save.
    let private = doc.settings.remove_personal_info;
    if let Some(kept) = doc.passthrough.get(crate::package::APP_KEPT) {
        for line in String::from_utf8_lossy(kept).lines().take(crate::package::APP_KEPT_PROPS.len()) {
            let Some((name, value)) = line.split_once('\t') else { continue };
            let Some(name) = crate::package::APP_KEPT_PROPS.iter().find(|n| **n == name) else { continue };
            if private && matches!(*name, "Company" | "Manager") {
                continue;
            }
            let value = match *name {
                "TotalTime" => match wordcraft_doc::total_editing_minutes(value) {
                    Some(minutes) => minutes.to_string(),
                    None => continue,
                },
                _ => value.to_string(),
            };
            if props.iter().all(|(n, _)| n != name) {
                props.push((name, value));
            }
        }
    }
    props.sort_by_key(|(name, _)| APP_ORDER.iter().position(|n| n == name).unwrap_or(APP_ORDER.len()));
    let mut w = W::new();
    w.open(
        "Properties",
        &[
            ("xmlns", "http://schemas.openxmlformats.org/officeDocument/2006/extended-properties"),
            ("xmlns:vt", "http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes"),
        ],
    );
    for (name, value) in &props {
        w.leaf(name, &[], value);
    }
    w.close("Properties");
    w.into_bytes()
}

/// `w:gutterAtTop`.
fn write_gutter_at_top(w: &mut W, doc: &Document) {
    let s = &doc.settings;
    // §17.15.1.49, after `w:mirrorMargins` and the border settings (which the model does not hold).
    // Word for Mac writes it for 2 pages per sheet on a portrait sheet (user-checked),
    // not on a landscape one nor for Book fold; otherwise it is Page Setup's own choice.
    // "Portrait" is the sheet's orientation flag, the same rule that cuts it in two
    // (`MultiplePages::page_size`), so the gutter sits on the cut whatever the sheet's shape.
    let gutter_at_top = match s.multiple_pages() {
        MultiplePages::Normal | MultiplePages::Mirror => s.gutter_at_top,
        MultiplePages::TwoPerSheet => !doc.last_section.landscape,
        _ => false,
    };
    if gutter_at_top {
        w.empty("w:gutterAtTop", &[]);
    }
}

/// `w:bookFoldRevPrinting`, `w:bookFoldPrinting` and `w:bookFoldPrintingSheets`.
fn write_book_fold(w: &mut W, s: &wordcraft_doc::Settings) {
    // §17.15.1.11-13: a booklet, its direction (right to left) and its sheets.
    // Word's "Reverse book fold" is its own choice: it saves the reverse flag instead of the plain
    // one (Word for Mac 16.114, with a right-to-left input source), and reads back as a book fold.
    if s.book_fold && s.book_fold_reverse {
        w.empty("w:bookFoldRevPrinting", &[]);
    } else if s.book_fold {
        w.empty("w:bookFoldPrinting", &[]);
    }
    if s.book_fold && s.book_fold_sheets > 0 {
        w.val("w:bookFoldPrintingSheets", &s.book_fold_sheets.min(wordcraft_doc::MAX_BOOKLET_SHEETS).to_string());
    }
}

#[cfg(test)]
mod formatting_lock_tests {
    use super::*;

    #[test]
    fn formatting_switches_follow_protection_and_precede_tab_stop() {
        let mut doc = Document::new();
        doc.settings.protection = Some("none".into());
        doc.settings.protect_formatting = true;
        doc.settings.auto_format_override = true;
        doc.settings.style_lock_theme = true;
        doc.settings.style_lock_qf_set = true;
        let xml = String::from_utf8(settings_xml(&doc, false, false, None, None)).unwrap();
        let positions: Vec<_> = ["w:documentProtection", "w:autoFormatOverride", "w:styleLockTheme", "w:styleLockQFSet", "w:defaultTabStop"]
            .iter()
            .map(|name| xml.find(name).unwrap())
            .collect();
        assert!(positions.windows(2).all(|p| p[0] < p[1]), "{xml}");
    }
}
