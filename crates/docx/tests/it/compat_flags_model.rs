//! Word's layout compatibility options that RTF stores as document words are read from `w:compat`
//! (and `w:noPunctuationKerning`, a direct `w:settings` child) into `Settings::compat_flags` and
//! written back from it, once each, so they carry over between DOCX and RTF (ECMA-376 Part 4
//! §14.8.3; Part 1 §17.15.1.61). CT_OnOff: absent = off, no `w:val` or true/1/on = on.

use wordcraft_doc::{CompatFlags, Document};

fn settings_xml(d: &Document) -> String {
    let bytes = wordcraft_docx::write(d).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("word/settings.xml").unwrap(), &mut xml).unwrap();
    xml
}

fn rt(d: &Document) -> Document {
    wordcraft_docx::read(&wordcraft_docx::write(d).unwrap()).unwrap()
}

/// A saved document whose `w:compat` holds `compat` (inserted as its first children).
fn with_compat(compat: &str) -> Document {
    let mut d = Document::new();
    d.settings.compat_mode = 11;
    let bytes = wordcraft_docx::write(&d).unwrap();
    let mut zin = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for i in 0..zin.len() {
        let mut f = zin.by_index(i).unwrap();
        let name = f.name().to_string();
        let mut data = Vec::new();
        std::io::Read::read_to_end(&mut f, &mut data).unwrap();
        if name == "word/settings.xml" {
            let xml = String::from_utf8(data).unwrap();
            let xml = if xml.contains("<w:compat>") {
                xml.replacen("<w:compat>", &format!("<w:compat>{compat}"), 1)
            } else {
                xml.replacen("</w:settings>", &format!("<w:compat>{compat}</w:compat></w:settings>"), 1)
            };
            data = xml.into_bytes();
        }
        out.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut out, &data).unwrap();
    }
    wordcraft_docx::read(&out.finish().unwrap().into_inner()).unwrap()
}

/// (element, the option it is, sits in `w:compat`?)
fn table() -> Vec<(&'static str, fn(&mut CompatFlags) -> &mut bool, bool)> {
    vec![
        ("spaceForUL", |f| &mut f.space_for_ul, true),
        ("ulTrailSpace", |f| &mut f.ul_trail_space, true),
        ("alignTablesRowByRow", |f| &mut f.align_tables_row_by_row, true),
        ("layoutRawTableWidth", |f| &mut f.layout_raw_table_width, true),
        ("shapeLayoutLikeWW8", |f| &mut f.shape_layout_like_ww8, true),
        ("forgetLastTabAlignment", |f| &mut f.forget_last_tab_alignment, true),
        ("doNotBreakWrappedTables", |f| &mut f.do_not_break_wrapped_tables, true),
        ("doNotSnapToGridInCell", |f| &mut f.do_not_snap_to_grid_in_cell, true),
        ("cachedColBalance", |f| &mut f.cached_col_balance, true),
        ("displayHangulFixedWidth", |f| &mut f.display_hangul_fixed_width, true),
        ("doNotBreakConstrainedForcedTable", |f| &mut f.do_not_break_constrained_forced_table, true),
        ("doNotVertAlignCellWithSp", |f| &mut f.do_not_vert_align_cell_with_sp, true),
        ("usePrinterMetrics", |f| &mut f.use_printer_metrics, true),
        ("doNotSuppressParagraphBorders", |f| &mut f.do_not_suppress_paragraph_borders, true),
        ("showBreaksInFrames", |f| &mut f.show_breaks_in_frames, true),
        ("noSpaceRaiseLower", |f| &mut f.no_space_raise_lower, true),
        ("autoSpaceLikeWord95", |f| &mut f.auto_space_like_word95, true),
        ("printColBlack", |f| &mut f.print_col_black, true),
        ("suppressSpBfAfterPgBrk", |f| &mut f.suppress_sp_bf_after_pg_brk, true),
        ("swapBordersFacingPages", |f| &mut f.swap_borders_facing_pages, true),
        ("noPunctuationKerning", |f| &mut f.no_punctuation_kerning, false),
    ]
}

fn count(xml: &str, el: &str) -> usize {
    xml.matches(&format!("<w:{el}/>")).count() + xml.matches(&format!("<w:{el} ")).count()
}

/// The text of `w:compat` in `xml` ("" when there is none).
fn compat_of(xml: &str) -> &str {
    match (xml.find("<w:compat>"), xml.find("</w:compat>")) {
        (Some(a), Some(b)) if a < b => &xml[a..b],
        _ => "",
    }
}

#[test]
fn each_compat_element_sets_its_option() {
    for (el, get, _) in table().into_iter().filter(|t| t.2) {
        let d = with_compat(&format!("<w:{el}/>"));
        let mut want = CompatFlags::default();
        *get(&mut want) = true;
        assert_eq!(d.settings.compat_flags, want, "{el}");
        let d = with_compat(&format!(r#"<w:{el} w:val="0"/>"#));
        assert_eq!(d.settings.compat_flags, CompatFlags::default(), "{el} w:val=0");
    }
}

#[test]
fn a_document_naming_none_has_them_all_off() {
    assert_eq!(with_compat("").settings.compat_flags, CompatFlags::default());
    assert!(Document::new().settings.compat_flags.is_default());
}

#[test]
fn options_on_in_the_model_are_written_once_where_they_belong() {
    let mut d = Document::new();
    for (_, get, _) in table() {
        *get(&mut d.settings.compat_flags) = true;
    }
    let xml = settings_xml(&d);
    let compat = compat_of(&xml);
    for (el, _, in_compat) in table() {
        assert_eq!(count(&xml, el), 1, "{el}: {xml}");
        assert_eq!(count(compat, el), usize::from(in_compat), "{el} inside w:compat: {xml}");
    }
    assert_eq!(rt(&d).settings.compat_flags, d.settings.compat_flags);
}

#[test]
fn a_new_document_writes_none_of_them() {
    let xml = settings_xml(&Document::new());
    for (el, _, _) in table() {
        assert_eq!(count(&xml, el), 0, "{el}: {xml}");
    }
}

#[test]
fn a_word_file_keeps_them_once_and_loses_one_turned_off() {
    let mut d = with_compat("<w:doNotBreakWrappedTables/><w:usePrinterMetrics/><w:cachedColBalance/>");
    let xml = settings_xml(&d);
    for el in ["doNotBreakWrappedTables", "usePrinterMetrics", "cachedColBalance"] {
        assert_eq!(count(&xml, el), 1, "{el}: {xml}");
    }
    d.settings.compat_flags.use_printer_metrics = false;
    let xml = settings_xml(&d);
    assert_eq!(count(&xml, "usePrinterMetrics"), 0, "{xml}");
    assert_eq!(count(&xml, "doNotBreakWrappedTables"), 1, "{xml}");
    assert!(rt(&d).settings.compat_flags.do_not_break_wrapped_tables);
}

#[test]
fn a_docx_drops_the_space_before_after_an_opening_page_break() {
    // Word puts a paragraph's text after an opening page break at the top of the new page in a
    // .docx, with or without `w:suppressSpBfAfterPgBrk` (Word-measured); that is not a Word
    // setting, so it is not saved.
    assert!(!with_compat("").settings.space_before_after_page_break);
    assert!(!with_compat("<w:suppressSpBfAfterPgBrk/>").settings.space_before_after_page_break);
    let mut d = Document::new();
    d.settings.space_before_after_page_break = true;
    assert!(!rt(&d).settings.space_before_after_page_break);
}
