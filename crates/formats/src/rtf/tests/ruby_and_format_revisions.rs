//! Tracked character-formatting changes (#7205) and phonetic guides (ruby, #7425) in RTF, as
//! Microsoft 365 Word reads them (measured 2026-11-24 on hand-written RTF files that Word opened
//! and saved as .docx): Word sees a formatting change only when `\crauth`/`\crdate` are among the
//! run's own control words, and opens an `EQ` field with `\* jcN`, `\* hpsN` and
//! `\o\aX(\s\up N(reading),base)` as a phonetic guide.

use super::*;
use wordcraft_doc::para::{InlineObject, RubyAlign};
use wordcraft_doc::props::{CharProps, PropChange};
use wordcraft_doc::{Document, Paragraph, Revision, RevisionKind};

const HEAD: &str = r"{\rtf1\ansi\ansicpg1252\deff0{\fonttbl{\f0 Times New Roman;}{\f1\fcharset128 MS Mincho;}}";
const KANJI: &str = "漢字";
const KANA: &str = "かんじ";

fn open(body: &str) -> Document {
    import(format!("{HEAD}{body}}}").as_bytes()).unwrap()
}

/// `{\field{\*\fldinst {\f1\fs24 <code>}}{\fldrslt {\f1\fs24 }}}` between `A ` and a bold ` B`.
fn eq_para(code: &str) -> String {
    format!(r"\pard\plain A {{\field{{\*\fldinst {{\f1\fs24 {code}}}}}{{\fldrslt {{\f1\fs24 }}}}}}{{\b  B}}\par ")
}

/// Word's ruby field code (as RTF text: `\\` is one backslash) with alignment switch `jc`
/// (None: no `\* jc`), `\o` alignment letter `a`, raise `up` points and reading size `hps`.
fn ruby_code(jc: Option<u8>, a: char, up: u32, hps: u32) -> String {
    let jc = jc.map(|n| format!(r"\\* jc{n} ")).unwrap_or_default();
    format!(r#"EQ {jc}\\* "Font:MS Mincho" \\* hps{hps} \\o\\a{a}(\\s\\up {up}(\u12363?\u12435?\u12376?),\u28450?\u23383?)"#)
}

/// Every ruby in the body: (base, reading, align, size, raise, base_size).
fn rubies(d: &Document) -> Vec<(String, String, RubyAlign, f32, f32, f32)> {
    let mut out = Vec::new();
    for p in doc_paras(d) {
        for (_, o) in p.objects_with_offsets() {
            if let InlineObject::Ruby { base, ruby, align, size, raise, base_size, .. } = o {
                out.push((base.clone(), ruby.clone(), *align, *size, *raise, *base_size));
            }
        }
    }
    out
}

/// Trimmed instructions of every field in the body.
fn fields(d: &Document) -> Vec<String> {
    let mut out = Vec::new();
    for p in doc_paras(d) {
        for (_, o) in p.objects_with_offsets() {
            if let InlineObject::Field { instr, .. } = o {
                out.push(instr.trim().to_string());
            }
        }
    }
    out
}

// ---- #7205: tracked character formatting -------------------------------------------------

fn changed_doc() -> Document {
    let rev = vec![Revision::new(RevisionKind::Format, "Alice", "2024-03-15T10:30:00Z")];
    let old = CharProps { bold: Some(true), size: Some(14.0), ..Default::default() };
    let cp = CharProps { italic: Some(true), size: Some(18.0), fmt_change: PropChange::boxed(0, old), ..Default::default() };
    doc_with(vec![Paragraph::with_text("changed", cp)], rev)
}

/// `rtf` without its `{\*\oldcprops …}` groups.
fn without_oldcprops(rtf: &str) -> String {
    let mut out = String::new();
    let mut rest = rtf;
    while let Some(i) = rest.find(r"{\*\oldcprops") {
        out.push_str(&rest[..i]);
        let after = &rest[i..];
        let end = after.find('}').expect("closed group");
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

#[test]
fn a_formatting_change_writes_its_author_and_date_among_the_runs_own_words() {
    let rtf = export(&changed_doc());
    // Word reads the change only from the run's own `\crauth`/`\crdate` (measured).
    let outside = without_oldcprops(&rtf);
    assert!(outside.contains(r"\crauth1"), "no run-level \\crauth: {rtf}");
    assert!(outside.contains(r"\crdate-1480361314"), "no run-level \\crdate: {rtf}");
    // The copy inside the group stays.
    let i = rtf.find(r"{\*\oldcprops").expect("oldcprops group");
    let group = &rtf[i..i + rtf[i..].find('}').unwrap()];
    assert!(group.contains(r"\crauth1\crdate-1480361314"), "{group}");
}

#[test]
fn a_saved_formatting_change_reopens_as_one_change_by_its_author() {
    let back = import(export(&changed_doc()).as_bytes()).unwrap();
    let p = doc_paras(&back)[0];
    assert_eq!(p.text, "changed");
    let c = p.props_of_char(2);
    assert_eq!((c.italic, c.size), (Some(true), Some(18.0)));
    let ch = c.fmt_change.as_deref().expect("formatting change");
    assert_eq!(rev_of(&back, Some(ch.rev)), Some((RevisionKind::Format, "Alice".into(), "2024-03-15T10:30:00Z".into())));
    assert_eq!((ch.old.bold, ch.old.size), (Some(true), Some(14.0)));
    assert_eq!(back.revisions.iter().filter(|r| r.kind == RevisionKind::Format).count(), 1, "{:?}", back.revisions);
}

#[test]
fn word_style_runs_with_the_words_outside_or_in_both_places_open_as_one_change() {
    for run in [
        r"{\i\fs36\crauth1\crdate-1480361314{\*\oldcprops \b\i0\fs28}changed}",
        r"{\i\fs36\crauth1\crdate-1480361314{\*\oldcprops \b\i0\fs28\crauth1\crdate-1480361314}changed}",
        r"{\i\fs36{\*\oldcprops \b\i0\fs28\crauth1\crdate-1480361314}changed}",
    ] {
        let d = import(format!(r"{{\rtf1\ansi\deff0{{\fonttbl{{\f0 Times New Roman;}}}}{{\*\revtbl {{Unknown;}}{{Alice;}}}}\pard\plain Plain {run}\par}}").as_bytes()).unwrap();
        let p = doc_paras(&d)[0];
        let c = p.props_of_char(7);
        let ch = c.fmt_change.as_deref().unwrap_or_else(|| panic!("no change: {run}"));
        assert_eq!(rev_of(&d, Some(ch.rev)), Some((RevisionKind::Format, "Alice".into(), "2024-03-15T10:30:00Z".into())), "{run}");
        assert_eq!((ch.old.bold, ch.old.size), (Some(true), Some(14.0)), "{run}");
        assert!(p.props_of_char(0).fmt_change.is_none(), "{run}");
    }
}

// ---- #7425: phonetic guides ---------------------------------------------------------------

#[test]
fn words_ruby_field_opens_as_a_phonetic_guide() {
    let d = open(&eq_para(&ruby_code(Some(2), 'd', 9, 10)));
    assert_eq!(rubies(&d), [(KANJI.into(), KANA.into(), RubyAlign::DistributeSpace, 5.0, 9.0, 12.0)]);
    assert!(fields(&d).is_empty(), "{:?}", fields(&d));
    // The text around it keeps its own runs.
    let p = doc_paras(&d)[0];
    assert!(p.text.starts_with("A "), "{:?}", p.text);
    assert!(p.text.ends_with(" B"), "{:?}", p.text);
    assert_eq!(p.props_of_char(p.text.char_indices().last().map_or(0, |(i, _)| i)).bold, Some(true));
    assert_ne!(p.props_of_char(0).bold, Some(true));
}

#[test]
fn the_jc_switch_sets_the_alignment_and_the_o_letter_is_ignored() {
    // Measured: jc0..jc5 = center, distributeLetter, distributeSpace, left, right, rightVertical,
    // whatever letter follows `\o\a`.
    let want = [
        RubyAlign::Center,
        RubyAlign::DistributeLetter,
        RubyAlign::DistributeSpace,
        RubyAlign::Left,
        RubyAlign::Right,
        RubyAlign::RightVertical,
    ];
    for (jc, align) in want.into_iter().enumerate() {
        let d = open(&eq_para(&ruby_code(Some(jc as u8), 'c', 9, 10)));
        assert_eq!(rubies(&d).first().map(|r| r.2), Some(align), "jc{jc}");
    }
    let d = open(&eq_para(&ruby_code(Some(0), 'r', 9, 10)));
    assert_eq!(rubies(&d).first().map(|r| r.2), Some(RubyAlign::Center));
}

#[test]
fn up_sets_the_raise_and_hps_the_reading_size() {
    let d = open(&eq_para(&ruby_code(Some(2), 'd', 11, 10)));
    assert_eq!(rubies(&d).first().map(|r| (r.3, r.4)), Some((5.0, 11.0)));
    let d = open(&eq_para(&ruby_code(Some(1), 'd', 9, 12)));
    assert_eq!(rubies(&d).first().map(|r| (r.3, r.4)), Some((6.0, 9.0)));
}

#[test]
fn other_eq_fields_stay_fields() {
    // Measured: without `\* jc` Word keeps the EQ field.
    let d = open(&eq_para(&ruby_code(None, 'l', 9, 10)));
    assert!(rubies(&d).is_empty());
    assert_eq!(fields(&d).len(), 1, "{:?}", fields(&d));
    assert!(fields(&d)[0].starts_with("EQ"), "{:?}", fields(&d));
    for code in [r"EQ \\o\\ac(A,B)", r"EQ \\* jc0 \\* hps10 \\o\\ac(\\s\\up 9(),\u28450?\u23383?)", r"EQ \\* jc0 \\* hps10 \\o\\ac(\\s\\up 9(\u12363?\u12435?\u12376?,\u28450?\u23383?)"] {
        let d = open(&eq_para(code));
        assert!(rubies(&d).is_empty(), "{code}");
        assert_eq!(fields(&d).len(), 1, "{code}: {:?}", fields(&d));
    }
}

/// A paragraph `x ` + a ruby + ` y` built in the document model.
fn ruby_model_doc(base: &str, ruby: &str, align: RubyAlign, size: f32, raise: f32, base_size: f32) -> Document {
    let props = CharProps { size: Some(base_size), ..Default::default() };
    let mut p = Paragraph::with_text("x ", props.clone());
    let n = p.len();
    let obj = InlineObject::Ruby { base: base.into(), ruby: ruby.into(), align, size, raise, base_size, lang: String::new(), props: Default::default() };
    p.insert_object(n, obj, &props).unwrap();
    let n = p.len();
    p.insert_text(n, " y", &props).unwrap();
    doc_with(vec![p], Vec::new())
}

#[test]
fn a_phonetic_guide_saves_as_words_eq_field() {
    let rtf = export(&ruby_model_doc("KJ", "kan", RubyAlign::Left, 6.0, 11.0, 12.0));
    assert!(rtf.contains(r"\field"), "{rtf}");
    assert!(rtf.contains(r"EQ \\* jc3 "), "{rtf}");
    assert!(rtf.contains(r"\\* hps12 "), "{rtf}");
    assert!(rtf.contains(r"\\o\\al(\\s\\up 11(kan),KJ)"), "{rtf}");
}

#[test]
fn a_phonetic_guide_round_trips_through_rtf() {
    for align in RubyAlign::ALL {
        let rtf = export(&ruby_model_doc(KANJI, KANA, align, 6.0, 11.0, 12.0));
        let back = import(rtf.as_bytes()).unwrap();
        assert_eq!(rubies(&back), [(KANJI.into(), KANA.into(), align, 6.0, 11.0, 12.0)], "{align:?}: {rtf}");
        let p = doc_paras(&back)[0];
        assert!(p.text.starts_with("x ") && p.text.ends_with(" y"), "{:?}", p.text);
    }
}

#[test]
fn words_ruby_field_survives_open_save_open() {
    let d = open(&eq_para(&ruby_code(Some(4), 'r', 9, 10)));
    let back = import(export(&d).as_bytes()).unwrap();
    assert_eq!(rubies(&back), [(KANJI.into(), KANA.into(), RubyAlign::Right, 5.0, 9.0, 12.0)]);
}
