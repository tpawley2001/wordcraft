//! A font table entry's alternate name (`{\*\falt Name}`): read into `Settings::font_alt_names`
//! (Word draws a font that isn't installed in its alternate) and written back on save.

use super::*;
use wordcraft_doc::{Document, Path, StoryRef};

fn open_with(fonttbl: &str, body: &str) -> Document {
    import(format!(r"{{\rtf1\ansi\deff0{{\fonttbl{fonttbl}}}{body}}}").as_bytes()).unwrap()
}

fn alts(d: &Document) -> Vec<(&str, &str)> {
    d.settings.font_alt_names.iter().map(|(f, a)| (f.as_str(), a.as_str())).collect()
}

fn first_run_font(d: &Document) -> Option<String> {
    d.body[0].as_para().unwrap().runs[0].props.font.clone()
}

#[test]
fn b1_an_alternate_is_read_and_the_name_stays_as_it_is() {
    let d = open_with(r"{\f0\fswiss\fcharset0 Zzyzx Sans{\*\falt Courier New};}", r"\f0 Probe one two three.\par");
    assert_eq!(alts(&d), [("Zzyzx Sans", "Courier New")]);
    assert_eq!(first_run_font(&d).as_deref(), Some("Zzyzx Sans"));
}

#[test]
fn b2_only_entries_with_an_alternate_are_listed() {
    let d = open_with(r"{\f0\froman Zzyzx Roman{\*\falt Arial};}{\f1\fswiss Arial;}", r"\f0 Probe.\par");
    assert_eq!(alts(&d), [("Zzyzx Roman", "Arial")]);
    assert_eq!(first_run_font(&d).as_deref(), Some("Zzyzx Roman"));
}

#[test]
fn b3_an_empty_alternate_is_skipped() {
    let d = open_with(r"{\f0\fnil Zzyzx Sans{\*\falt };}", r"\f0 Probe.\par");
    assert!(alts(&d).is_empty(), "{:?}", alts(&d));
    assert_eq!(first_run_font(&d).as_deref(), Some("Zzyzx Sans"));
}

#[test]
fn b4_an_alternate_before_the_name_still_belongs_to_the_entry() {
    let d = open_with(r"{\f0\fnil{\*\falt Arial} Zzyzx Sans;}", r"\f0 Probe.\par");
    assert_eq!(alts(&d), [("Zzyzx Sans", "Arial")]);
    assert_eq!(first_run_font(&d).as_deref(), Some("Zzyzx Sans"));
}

#[test]
fn b5_falt_outside_the_font_table_is_skipped() {
    let d = open_with(r"{\f0 Arial;}", r"\f0 Before{\*\falt Arial}After\par");
    assert!(alts(&d).is_empty(), "{:?}", alts(&d));
    assert_eq!(d.body[0].as_para().unwrap().text, "BeforeAfter");
}

#[test]
fn b6_an_alternate_over_the_name_limit_is_skipped() {
    let long = "A".repeat(300);
    let d = open_with(&format!(r"{{\f0\fnil Zzyzx Sans{{\*\falt {long}}};}}"), r"\f0 Probe.\par");
    assert!(alts(&d).is_empty());
    assert_eq!(first_run_font(&d).as_deref(), Some("Zzyzx Sans"));
}

#[test]
fn b7_an_alternate_equal_to_the_name_is_skipped() {
    let d = open_with(r"{\f0 Arial{\*\falt arial};}", r"\f0 Probe.\par");
    assert!(alts(&d).is_empty(), "{:?}", alts(&d));
}

#[test]
fn b8_at_most_two_thousand_pairs_are_kept() {
    let table: String = (0..3000).map(|i| format!(r"{{\f{i}\fnil Zzyzx {i}{{\*\falt Arial}};}}")).collect();
    let d = open_with(&table, r"\f0 Probe.\par");
    assert_eq!(d.settings.font_alt_names.len(), 2000);
    assert_eq!(d.settings.font_alt_names[0], ("Zzyzx 0".to_string(), "Arial".to_string()));
}

fn doc_in(font: &str, alt_names: Vec<(String, String)>) -> Document {
    let mut d = Document::from_text("Probe one two three.");
    d.settings.font_alt_names = alt_names;
    d.para_mut(StoryRef::Body, &Path::top(0)).unwrap().runs[0].props.font = Some(font.into());
    d
}

#[test]
fn c5_alternates_survive_an_rtf_save_and_reopen() {
    let d = doc_in("Geneva", vec![("Geneva".into(), "Arial".into())]);
    let rtf = export(&d);
    assert!(rtf.contains(r"{\*\falt Arial}"), "{rtf}");
    let back = import(rtf.as_bytes()).unwrap();
    assert_eq!(alts(&back), [("Geneva", "Arial")]);
    assert_eq!(first_run_font(&back).as_deref(), Some("Geneva"));
}

#[test]
fn c6_names_with_rtf_specials_survive() {
    let (name, alt) = ("Semi;Colon {Sans}", r"Back\Slash; {Alt}");
    let d = doc_in(name, vec![(name.into(), alt.into())]);
    let back = import(export(&d).as_bytes()).unwrap();
    assert_eq!(alts(&back), [(name, alt)]);
    assert_eq!(first_run_font(&back).as_deref(), Some(name));
}

#[test]
fn c7_no_alternates_writes_no_falt() {
    let d = doc_in("Geneva", Vec::new());
    assert!(!export(&d).contains(r"\falt"));
}
