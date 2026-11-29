//! Word's layout compatibility options survive RTF -> DOCX -> RTF: the DOCX keeps them in
//! `w:compat`, and the RTF written from it carries the same words, so the options reopen the same.

#[test]
fn rtf_compat_words_survive_a_trip_through_docx() {
    let rtf = r"{\rtf1\ansi\deff0{\fonttbl{\f0 Times New Roman;}}\nobrkwrptbl\splytwnine\lytprtmet\nojkernpunct\pard\plain\f0\fs24 Some text.\par}";
    let from_rtf = wordcraft_formats::import("rtf", rtf.as_bytes()).unwrap().unwrap();
    let f = from_rtf.settings.compat_flags;
    assert!(!f.do_not_break_wrapped_tables && !f.shape_layout_like_ww8 && f.space_for_ul);
    assert!(f.use_printer_metrics && f.no_punctuation_kerning && !f.swap_borders_facing_pages);
    let docx = wordcraft_docx::read(&wordcraft_docx::write(&from_rtf).unwrap()).unwrap();
    assert_eq!(docx.settings.compat_flags, f);
    assert!(docx.settings.rtf_compat_words.is_empty());
    let out = wordcraft_formats::export("rtf", &docx).unwrap().unwrap();
    let back = wordcraft_formats::import("rtf", &out).unwrap().unwrap();
    // The .docx drops the space before of a paragraph that opens with a page break (Word), so
    // the RTF saved from it says so with `\sprsspbf`; every other option comes back as it was.
    assert!(!docx.settings.space_before_after_page_break && !back.settings.space_before_after_page_break);
    let want = wordcraft_doc::CompatFlags { suppress_sp_bf_after_pg_brk: true, ..f };
    assert_eq!(back.settings.compat_flags, want, "{}", String::from_utf8_lossy(&out));
}
