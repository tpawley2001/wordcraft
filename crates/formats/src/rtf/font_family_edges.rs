//! A font table entry's family word (`\froman`, `\fmodern`, `\fswiss`…): roman and modern fonts are
//! read into `Settings::roman_fonts` / `Settings::modern_fonts`, as the DOCX and .doc readers do, so a
//! missing roman font is drawn in Cambria as Word draws it (Word for Microsoft 365, measured: a missing
//! `\froman` font is drawn in Cambria; `\fswiss`, `\fnil` and `\fmodern` without an alternate in
//! Calibri). An RTF save writes `\froman` back.

use super::*;
use wordcraft_doc::{Document, Path, StoryRef};

fn open_with(fonttbl: &str, body: &str) -> Document {
    import(format!(r"{{\rtf1\ansi\deff0{{\fonttbl{fonttbl}}}{body}}}").as_bytes()).unwrap()
}

#[test]
fn f1_a_roman_entry_is_listed_as_roman() {
    let d = open_with(r"{\f0\froman\fcharset0 Zzqx Bookface;}", r"\f0 Probe one two three.\par");
    assert_eq!(d.settings.roman_fonts, ["Zzqx Bookface"]);
    assert!(d.settings.modern_fonts.is_empty(), "{:?}", d.settings.modern_fonts);
}

#[test]
fn f2_a_roman_entry_with_a_panose_is_listed() {
    let d = open_with(r"{\f0\froman{\*\panose 02020603050405020304}Zzqx Panose;}", r"\f0 Probe.\par");
    assert_eq!(d.settings.roman_fonts, ["Zzqx Panose"]);
}

#[test]
fn f3_other_families_are_not_roman() {
    for fam in [r"\fnil", r"\fswiss", r"\fscript", r"\fdecor", r"\ftech", r"\fbidi", ""] {
        let d = open_with(&format!(r"{{\f0{fam} Zzqx Other;}}"), r"\f0 Probe.\par");
        assert!(d.settings.roman_fonts.is_empty(), "{fam}: {:?}", d.settings.roman_fonts);
        assert!(d.settings.modern_fonts.is_empty(), "{fam}: {:?}", d.settings.modern_fonts);
    }
}

#[test]
fn f4_the_family_does_not_carry_over_to_the_next_entry() {
    let d = open_with(r"{\f0\froman Zzqx One;}{\f1 Zzqx Two;}{\f2\fswiss Zzqx Three;}{\f3\froman Zzqx Four;}", r"\f0 Probe.\par");
    assert_eq!(d.settings.roman_fonts, ["Zzqx One", "Zzqx Four"]);
}

#[test]
fn f5_modern_entries_are_listed_except_east_asian_charsets() {
    let d = open_with(
        r"{\f0\fmodern\fcharset0 Zzqx Mono;}{\f1\fmodern\fcharset128 Zzqx Gothic;}{\f2\fmodern\fcharset129 Zzqx Hangul;}{\f3\fmodern\fcharset134 Zzqx Hei;}{\f4\fmodern\fcharset136 Zzqx Ming;}{\f5\fmodern\fcharset238 Zzqx Mono CE;}",
        r"\f0 Probe.\par",
    );
    assert_eq!(d.settings.modern_fonts, ["Zzqx Mono", "Zzqx Mono CE"]);
    assert!(d.settings.roman_fonts.is_empty());
}

#[test]
fn f6_a_name_listed_twice_is_kept_once() {
    let d = open_with(r"{\f0\froman Zzqx Book;}{\f1\froman Zzqx Book;}", r"\f0 Probe.\par");
    assert_eq!(d.settings.roman_fonts, ["Zzqx Book"]);
}

#[test]
fn f7_caps_two_thousand_names_and_256_bytes() {
    let table: String = (0..2500).map(|i| format!(r"{{\f{i}\froman Zzqx {i};}}")).collect();
    let d = open_with(&table, r"\f0 Probe.\par");
    assert_eq!(d.settings.roman_fonts.len(), 2000);
    assert_eq!(d.settings.roman_fonts[0], "Zzqx 0");
    assert_eq!(d.settings.roman_fonts[1999], "Zzqx 1999");

    let long = "Z".repeat(257);
    let ok = "Y".repeat(256);
    let d = open_with(&format!(r"{{\f0\froman {long};}}{{\f1\froman {ok};}}{{\f2\froman ;}}"), r"\f0 Probe.\par");
    assert_eq!(d.settings.roman_fonts, [ok]);
}

#[test]
fn f8_roman_survives_an_rtf_save_and_reopen() {
    let mut d = Document::from_text("Probe one two three.");
    d.settings.roman_fonts = vec!["Zzqx Bookface".into()];
    d.para_mut(StoryRef::Body, &Path::top(0)).unwrap().runs[0].props.font = Some("Zzqx Bookface".into());
    let rtf = export(&d);
    assert!(rtf.contains(r"\froman"), "{rtf}");
    let back = import(rtf.as_bytes()).unwrap();
    assert_eq!(back.settings.roman_fonts, ["Zzqx Bookface"]);
}

#[test]
fn f9_a_font_not_listed_as_roman_is_not_written_roman() {
    let mut d = Document::from_text("Probe one two three.");
    d.para_mut(StoryRef::Body, &Path::top(0)).unwrap().runs[0].props.font = Some("Zzqx Grotesk".into());
    let rtf = export(&d);
    assert!(!rtf.contains(r"\froman Zzqx Grotesk") && !rtf.contains(r"\froman\fcharset0 Zzqx Grotesk"), "{rtf}");
    let back = import(rtf.as_bytes()).unwrap();
    assert!(!back.settings.roman_fonts.iter().any(|f| f == "Zzqx Grotesk"), "{:?}", back.settings.roman_fonts);
}

#[test]
fn f9_every_font_table_entry_is_listed() {
    let d = open_with(r"{\f0\froman FooSerif;}{\f1\fswiss FooSans;}{\f2\fswiss FooSans;}", r"\f1 Probe.\par");
    assert_eq!(d.settings.roman_fonts, ["FooSerif"]);
    assert_eq!(d.settings.listed_fonts.as_deref(), Some(&["FooSerif".to_string(), "FooSans".to_string()][..]));
}
