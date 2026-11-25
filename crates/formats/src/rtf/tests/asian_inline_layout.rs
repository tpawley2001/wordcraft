//! Asian line-breaking options (`\nocwrap`, `\nowwrap`, `\nooverflow`), two lines in one
//! (`\twoinoneN`), horizontal in vertical (`\horzvertN`), Fit Text (`\fittextN`) and special vanish
//! (`\spv`), RTF 1.9.1: read into the model and written back, the RTF form of DOCX `w:kinsoku`,
//! `w:wordWrap`, `w:overflowPunct`, `w:eastAsianLayout`, `w:fitText` and `w:specVanish` (#7424).

use super::*;
use wordcraft_doc::Document;
use wordcraft_doc::props::{CharProps, CombineBrackets, ParaProps};

fn open(body: &str) -> Document {
    import(format!(r"{{\rtf1\ansi\deff0{{\fonttbl{{\f0 Times New Roman;}}}}{body}}}").as_bytes()).unwrap()
}

fn para(d: &Document, i: usize) -> ParaProps {
    d.body[i].as_para().unwrap().props.clone()
}

/// The properties of the run holding `needle` in paragraph 0.
fn run(d: &Document, needle: &str) -> CharProps {
    let p = d.body[0].as_para().unwrap();
    let chars: Vec<char> = p.text.chars().collect();
    let mut at = 0;
    for r in &p.runs {
        let s: String = chars[at..(at + r.len).min(chars.len())].iter().collect();
        at += r.len;
        if s.contains(needle) {
            return r.props.clone();
        }
    }
    panic!("no run with {needle:?} in {:?}", p.text);
}

/// (combine, brackets, vert, vert_compress) of the run holding `needle`; no layout = all `None`.
type Eal = (Option<bool>, Option<CombineBrackets>, Option<bool>, Option<bool>);
fn eal(d: &Document, needle: &str) -> Eal {
    match run(d, needle).east_asian_layout {
        Some(l) => (l.combine, l.combine_brackets, l.vert, l.vert_compress),
        None => (None, None, None, None),
    }
}

fn eal_id(d: &Document, needle: &str) -> Option<i32> {
    run(d, needle).east_asian_layout.and_then(|l| l.id)
}

/// (width in points, id) of the run's Fit Text.
fn fit(d: &Document, needle: &str) -> Option<(f32, Option<u32>)> {
    run(d, needle).fit_text.map(|f| (f.width, f.id))
}

fn round_trip(d: &Document) -> (String, Document) {
    let out = export(d);
    let again = import(out.as_bytes()).unwrap();
    (out, again)
}

// ---- paragraph line-breaking options ----

#[test]
fn line_breaking_options_off_are_read() {
    let d = open(r"\pard\nocwrap\nowwrap\nooverflow Off\par\pard On\par");
    let p = para(&d, 0);
    assert_eq!((p.kinsoku, p.word_wrap, p.overflow_punct), (Some(false), Some(false), Some(false)));
    let q = para(&d, 1);
    assert_eq!((q.kinsoku, q.word_wrap, q.overflow_punct), (None, None, None), "\\pard resets them; unset = Word's default (on)");
}

#[test]
fn each_line_breaking_option_is_read_on_its_own() {
    let d = open(r"\pard\nocwrap A\par\pard\nowwrap B\par\pard\nooverflow C\par");
    assert_eq!(para(&d, 0).kinsoku, Some(false));
    assert_eq!(para(&d, 0).word_wrap, None);
    assert_eq!(para(&d, 1).word_wrap, Some(false));
    assert_eq!(para(&d, 1).overflow_punct, None);
    assert_eq!(para(&d, 2).overflow_punct, Some(false));
    assert_eq!(para(&d, 2).kinsoku, None);
}

#[test]
fn line_breaking_options_survive_export() {
    let d = open(r"\pard\nocwrap\nowwrap\nooverflow Off\par\pard On\par");
    let (out, again) = round_trip(&d);
    for w in ["\\nocwrap", "\\nowwrap", "\\nooverflow"] {
        assert_eq!(out.matches(w).count(), 1, "{w} written once, only for the paragraph that has it: {out}");
    }
    let p = para(&again, 0);
    assert_eq!((p.kinsoku, p.word_wrap, p.overflow_punct), (Some(false), Some(false), Some(false)));
    let q = para(&again, 1);
    assert_eq!((q.kinsoku, q.word_wrap, q.overflow_punct), (None, None, None));
}

// ---- two lines in one / horizontal in vertical ----

#[test]
fn two_lines_in_one_reads_its_brackets() {
    let d = open(r"\pard{\twoinone0 Aa}{\twoinone1 Bb}{\twoinone2 Cc}{\twoinone3 Dd}{\twoinone4 Ee} plain\par");
    let two = |b| (Some(true), Some(b), None, None);
    assert_eq!(eal(&d, "Aa"), two(CombineBrackets::None));
    assert_eq!(eal(&d, "Bb"), two(CombineBrackets::Round));
    assert_eq!(eal(&d, "Cc"), two(CombineBrackets::Square));
    assert_eq!(eal(&d, "Dd"), two(CombineBrackets::Angle));
    assert_eq!(eal(&d, "Ee"), two(CombineBrackets::Curly));
    assert_eq!(eal(&d, "plain"), (None, None, None, None));
}

#[test]
fn horizontal_in_vertical_reads_its_compression() {
    let d = open(r"\pard{\horzvert1 Fit}{\horzvert0 Wide} plain\par");
    assert_eq!(eal(&d, "Fit"), (None, None, Some(true), Some(true)));
    assert_eq!(eal(&d, "Wide"), (None, None, Some(true), Some(false)));
    assert_eq!(eal(&d, "plain"), (None, None, None, None));
}

#[test]
fn plain_ends_the_east_asian_layout() {
    let d = open(r"\pard\twoinone1 Aa\plain Bb\par");
    assert_eq!(eal(&d, "Aa").0, Some(true));
    assert_eq!(eal(&d, "Bb"), (None, None, None, None));
}

#[test]
fn each_group_is_its_own_region_and_split_runs_share_one() {
    let d = open(r"\pard{\twoinone1 Aa{\b Bb}}{\twoinone1 Cc}\par");
    let a = eal_id(&d, "Aa");
    assert!(a.is_some(), "a region has an id");
    assert_eq!(eal_id(&d, "Bb"), a, "a run split by bold stays in its region");
    assert_ne!(eal_id(&d, "Cc"), a, "a second group is a second region");
    assert!(eal_id(&d, "Cc").is_some());
}

#[test]
fn east_asian_layout_survives_export() {
    let d = open(r"\pard{\twoinone1 Aa{\b Bb}}{\twoinone0 Cc}{\horzvert1 Dd}{\horzvert0 Ee}plain\par");
    let (out, again) = round_trip(&d);
    assert!(out.contains("\\twoinone1"), "{out}");
    assert!(out.contains("\\twoinone0"), "{out}");
    assert!(out.contains("\\horzvert1"), "{out}");
    assert!(out.contains("\\horzvert0"), "{out}");
    for n in ["Aa", "Bb", "Cc", "Dd", "Ee", "plain"] {
        assert_eq!(eal(&again, n), eal(&d, n), "{n}");
    }
    assert_eq!(eal_id(&again, "Aa"), eal_id(&again, "Bb"), "one region stays one region");
    assert_ne!(eal_id(&again, "Aa"), eal_id(&again, "Cc"));
}

// ---- Fit Text ----

#[test]
fn fit_text_reads_its_width_in_twips() {
    let d = open(r"\pard{\fittext1440 Fit} plain\par");
    let (w, id) = fit(&d, "Fit").expect("fit text");
    assert!((w - 72.0).abs() < 0.01, "1440 twips = 72 pt, got {w}");
    assert!(id.is_some(), "a region has an id");
    assert_eq!(fit(&d, "plain"), None);
}

#[test]
fn fit_text_minus_one_continues_the_previous_region() {
    let d = open(r"\pard{\fittext720 Aa}{\b\fittext-1 Bb}{\fittext720 Cc}\par");
    let a = fit(&d, "Aa").expect("Aa");
    assert_eq!(fit(&d, "Bb"), Some(a), "\\fittext-1 joins the region before it");
    let c = fit(&d, "Cc").expect("Cc");
    assert!((c.0 - 36.0).abs() < 0.01);
    assert_ne!(c.1, a.1, "a new \\fittextN starts a new region");
}

#[test]
fn fit_text_minus_one_with_no_region_before_is_ignored() {
    let d = open(r"\pard{\fittext-1 Aa} plain\par");
    assert_eq!(fit(&d, "Aa"), None);
}

#[test]
fn fit_text_survives_export() {
    let d = open(r"\pard{\fittext720 Aa}{\b\fittext-1 Bb}{\fittext1000 Cc} plain\par");
    let (out, again) = round_trip(&d);
    assert!(out.contains("\\fittext720"), "{out}");
    assert!(out.contains("\\fittext1000"), "{out}");
    assert!(out.contains("\\fittext-1"), "the second run of a region continues it: {out}");
    let a = fit(&again, "Aa").expect("Aa");
    assert!((a.0 - 36.0).abs() < 0.01);
    assert_eq!(fit(&again, "Bb"), Some(a));
    let c = fit(&again, "Cc").expect("Cc");
    assert!((c.0 - 50.0).abs() < 0.01);
    assert_ne!(c.1, a.1);
    assert_eq!(fit(&again, "plain"), None);
}

// ---- special vanish ----

#[test]
fn special_vanish_is_read_and_written() {
    let d = open(r"\pard Head{\v\spv X}Body\par");
    assert_eq!(run(&d, "X").spec_vanish, Some(true));
    assert_eq!(run(&d, "Body").spec_vanish, None);
    let (out, again) = round_trip(&d);
    assert!(out.contains("\\spv"), "{out}");
    assert_eq!(run(&again, "X").spec_vanish, Some(true));
    assert_eq!(run(&again, "Body").spec_vanish, None);
}
