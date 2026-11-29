//! Word's layout compatibility words that the RTF reader doesn't model (`\nobrkwrptbl`, `\splytwnine`,
//! `\lytcalctblwd`...) are kept in `Settings::rtf_compat_words` and written back on save, so an RTF file
//! opened and saved again keeps the options Word lays it out with.

use super::*;

const WORDS: [&str; 21] = [
    "nospaceforul",
    "noultrlspc",
    "alntblind",
    "lytcalctblwd",
    "splytwnine",
    "useltbaln",
    "nobrkwrptbl",
    "snaptogridincell",
    "cachedcolbal",
    "hwelev",
    "notbrkcnstfrctbl",
    "notcvasp",
    "lytprtmet",
    "nojkernpunct",
    "brkfrm",
    "bdrrlswsix",
    "noextrasprl",
    "oldas",
    "prcolbl",
    "sprsspbf",
    "swpbdr",
];

fn doc_with(words: &str) -> String {
    format!(r"{{\rtf1\ansi\deff0{{\fonttbl{{\f0 Times New Roman;}}}}{words}\pard\plain\f0\fs24 Some text.\par}}")
}

/// `\word` in `out` not followed by more letters (so `\oldas` doesn't match `\oldasx`).
fn count_word(out: &str, word: &str) -> usize {
    let pat = format!("\\{word}");
    out.match_indices(&pat).filter(|(i, _)| !out[i + pat.len()..].starts_with(|c: char| c.is_ascii_alphabetic())).count()
}

#[test]
fn every_word_is_kept_in_file_order() {
    let words: String = WORDS.iter().map(|w| format!("\\{w}")).collect();
    let d = import(doc_with(&words).as_bytes()).unwrap();
    assert_eq!(d.settings.rtf_compat_words, WORDS.iter().map(|w| w.to_string()).collect::<Vec<_>>());
}

#[test]
fn a_parameter_is_kept_with_its_word() {
    let d = import(doc_with(r"\nojkernpunct0\lytcalctblwd\hwelev1").as_bytes()).unwrap();
    assert_eq!(d.settings.rtf_compat_words, ["nojkernpunct0", "lytcalctblwd", "hwelev1"]);
}

#[test]
fn a_repeated_word_is_kept_once_with_its_last_parameter() {
    let d = import(doc_with(r"\nobrkwrptbl\splytwnine\nobrkwrptbl0").as_bytes()).unwrap();
    assert_eq!(d.settings.rtf_compat_words, ["nobrkwrptbl0", "splytwnine"]);
}

#[test]
fn words_in_styles_headers_and_notes_are_not_kept() {
    for rtf in [
        r"{\rtf1\ansi{\stylesheet{\s0\nobrkwrptbl\splytwnine Normal;}}\pard Text.\par}",
        r"{\rtf1\ansi{\header\nobrkwrptbl\splytwnine\pard Head\par}\pard Text.\par}",
        r"{\rtf1\ansi\pard Text{\super\chftn{\footnote\pard\nobrkwrptbl\splytwnine Note.\par}}.\par}",
    ] {
        let d = import(rtf.as_bytes()).unwrap();
        assert!(d.settings.rtf_compat_words.is_empty(), "{rtf}: {:?}", d.settings.rtf_compat_words);
    }
}

#[test]
fn other_unknown_words_are_not_collected() {
    let d = import(doc_with(r"\nobrkwrptbl\zzunknownword\snaptogridincell").as_bytes()).unwrap();
    assert_eq!(d.settings.rtf_compat_words, ["nobrkwrptbl", "snaptogridincell"]);
}

#[test]
fn kept_words_are_written_once_and_reopen_the_same() {
    let src = doc_with(r"\nospaceforul\alntblind\lytcalctblwd\nojkernpunct0\swpbdr");
    let d = import(src.as_bytes()).unwrap();
    let out = export(&d);
    for w in ["nospaceforul", "alntblind", "lytcalctblwd", "swpbdr"] {
        assert_eq!(count_word(&out, w), 1, "{w}: {out}");
    }
    assert!(out.contains("\\nojkernpunct0"), "{out}");
    let back = import(out.as_bytes()).unwrap();
    assert_eq!(back.settings.rtf_compat_words, d.settings.rtf_compat_words, "{out}");
    // A second save writes the same words again (nothing doubles).
    let out2 = export(&back);
    for w in ["nospaceforul", "alntblind", "lytcalctblwd", "swpbdr", "nojkernpunct"] {
        assert_eq!(count_word(&out2, w), 1, "{w}: {out2}");
    }
}

#[test]
fn a_document_without_them_writes_none() {
    let d = import(doc_with("").as_bytes()).unwrap();
    assert!(d.settings.rtf_compat_words.is_empty());
    let out = export(&d);
    for w in WORDS {
        assert_eq!(count_word(&out, w), 0, "{w}: {out}");
    }
}
