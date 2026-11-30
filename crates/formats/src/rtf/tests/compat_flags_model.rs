//! Word's RTF layout compatibility words are also read into `Settings::compat_flags`, the options
//! a DOCX file keeps in `w:compat`, so they carry over between RTF and DOCX. Measured in Microsoft
//! 365 Word (2026-11-28): Word opens every RTF with the first twelve options below on and the word
//! turns its option off; the other nine are off unless the word is there.

use super::*;
use wordcraft_doc::{CompatFlags, Document};

/// (RTF word, the option it controls, is the option on in an RTF without the word?)
fn table() -> Vec<(&'static str, fn(&mut CompatFlags) -> &mut bool, bool)> {
    vec![
        ("nospaceforul", |f| &mut f.space_for_ul, true),
        ("noultrlspc", |f| &mut f.ul_trail_space, true),
        ("alntblind", |f| &mut f.align_tables_row_by_row, true),
        ("lytcalctblwd", |f| &mut f.layout_raw_table_width, true),
        ("splytwnine", |f| &mut f.shape_layout_like_ww8, true),
        ("useltbaln", |f| &mut f.forget_last_tab_alignment, true),
        ("nobrkwrptbl", |f| &mut f.do_not_break_wrapped_tables, true),
        ("snaptogridincell", |f| &mut f.do_not_snap_to_grid_in_cell, true),
        ("cachedcolbal", |f| &mut f.cached_col_balance, true),
        ("hwelev", |f| &mut f.display_hangul_fixed_width, true),
        ("notbrkcnstfrctbl", |f| &mut f.do_not_break_constrained_forced_table, true),
        ("notcvasp", |f| &mut f.do_not_vert_align_cell_with_sp, true),
        ("lytprtmet", |f| &mut f.use_printer_metrics, false),
        ("bdrrlswsix", |f| &mut f.do_not_suppress_paragraph_borders, false),
        ("brkfrm", |f| &mut f.show_breaks_in_frames, false),
        ("noextrasprl", |f| &mut f.no_space_raise_lower, false),
        ("oldas", |f| &mut f.auto_space_like_word95, false),
        ("prcolbl", |f| &mut f.print_col_black, false),
        ("sprsspbf", |f| &mut f.suppress_sp_bf_after_pg_brk, false),
        ("swpbdr", |f| &mut f.swap_borders_facing_pages, false),
        ("nojkernpunct", |f| &mut f.no_punctuation_kerning, false),
    ]
}

fn doc_with(words: &str) -> String {
    format!(r"{{\rtf1\ansi\deff0{{\fonttbl{{\f0 Times New Roman;}}}}{words}\pard\plain\f0\fs24 Some text.\par}}")
}

fn count_word(out: &str, word: &str) -> usize {
    let pat = format!("\\{word}");
    out.match_indices(&pat).filter(|(i, _)| !out[i + pat.len()..].starts_with(|c: char| c.is_ascii_alphabetic())).count()
}

fn rtf_defaults() -> CompatFlags {
    let mut f = CompatFlags::default();
    for (_, get, on) in table() {
        *get(&mut f) = on;
    }
    f
}

#[test]
fn an_rtf_without_the_words_has_words_defaults() {
    let d = import(doc_with("").as_bytes()).unwrap();
    assert_eq!(d.settings.compat_flags, rtf_defaults());
}

#[test]
fn each_word_flips_its_option() {
    for (w, get, on) in table() {
        let d = import(doc_with(&format!("\\{w}")).as_bytes()).unwrap();
        let mut want = rtf_defaults();
        *get(&mut want) = !on;
        assert_eq!(d.settings.compat_flags, want, "\\{w}");
    }
}

#[test]
fn a_zero_parameter_counts_as_absent() {
    let d = import(doc_with(r"\nobrkwrptbl0\swpbdr0\lytprtmet1").as_bytes()).unwrap();
    let mut want = rtf_defaults();
    want.use_printer_metrics = true;
    assert_eq!(d.settings.compat_flags, want);
}

#[test]
fn words_in_a_style_or_header_are_not_document_options() {
    let rtf = r"{\rtf1\ansi\deff0{\fonttbl{\f0 Times New Roman;}}{\stylesheet{\s0\swpbdr Normal;}}{\header\pard\nobrkwrptbl Head\par}\pard\plain\f0\fs24 Some text.\par}";
    let d = import(rtf.as_bytes()).unwrap();
    assert_eq!(d.settings.compat_flags, rtf_defaults());
}

#[test]
fn a_docx_default_document_writes_the_twelve_off_words() {
    // All options off (a current DOCX or a new document): every option RTF has on by default
    // is written off; of the others only `\sprsspbf`, since such a document drops the space
    // before of a paragraph that opens with a page break.
    let d = Document::new();
    let out = export(&d);
    for (w, _, on) in table() {
        assert_eq!(count_word(&out, w), usize::from(on || w == "sprsspbf"), "\\{w}: {out}");
    }
}

#[test]
fn options_set_in_the_model_are_written_and_reopen_the_same() {
    let mut d = Document::new();
    d.settings.compat_flags = rtf_defaults();
    // Keeps the space before after a page break, as an RTF without `\sprsspbf` does.
    d.settings.space_before_after_page_break = true;
    d.settings.compat_flags.do_not_break_wrapped_tables = false;
    d.settings.compat_flags.swap_borders_facing_pages = true;
    d.settings.compat_flags.no_punctuation_kerning = true;
    let out = export(&d);
    for (w, _, _) in table() {
        let want = usize::from(matches!(w, "nobrkwrptbl" | "swpbdr" | "nojkernpunct"));
        assert_eq!(count_word(&out, w), want, "\\{w}: {out}");
    }
    let back = import(out.as_bytes()).unwrap();
    assert_eq!(back.settings.compat_flags, d.settings.compat_flags, "{out}");
}

#[test]
fn rtf_to_rtf_writes_each_word_once() {
    let src = doc_with(r"\nospaceforul\alntblind\nojkernpunct0\swpbdr\lytprtmet");
    let d = import(src.as_bytes()).unwrap();
    let out = export(&d);
    for w in ["nospaceforul", "alntblind", "swpbdr", "lytprtmet"] {
        assert_eq!(count_word(&out, w), 1, "\\{w}: {out}");
    }
    // The kept `\nojkernpunct0` is written as it came, and no bare `\nojkernpunct` beside it.
    assert_eq!(count_word(&out, "nojkernpunct"), 1, "{out}");
    assert!(out.contains("\\nojkernpunct0"), "{out}");
    let back = import(out.as_bytes()).unwrap();
    assert_eq!(back.settings.compat_flags, d.settings.compat_flags, "{out}");
}

#[test]
fn sprsspbf_decides_the_space_before_after_an_opening_page_break() {
    // Word keeps the space before of a paragraph that opens with a page break in an RTF without
    // `\sprsspbf`; the word drops it.
    assert!(import(doc_with("").as_bytes()).unwrap().settings.space_before_after_page_break);
    assert!(!import(doc_with(r"\sprsspbf").as_bytes()).unwrap().settings.space_before_after_page_break);
    // A document that drops it (a new one, any .docx) is saved with `\sprsspbf` and reopens so.
    let out = export(&Document::new());
    assert_eq!(count_word(&out, "sprsspbf"), 1, "{out}");
    assert!(!import(out.as_bytes()).unwrap().settings.space_before_after_page_break, "{out}");
    let mut keep = Document::new();
    keep.settings.space_before_after_page_break = true;
    let out = export(&keep);
    assert_eq!(count_word(&out, "sprsspbf"), 0, "{out}");
    assert!(import(out.as_bytes()).unwrap().settings.space_before_after_page_break, "{out}");
}
