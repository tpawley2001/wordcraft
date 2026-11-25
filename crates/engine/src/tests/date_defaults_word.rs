//! A DATE field with no picture shows the date in the default of its text's language and region, as Word
//! does. Every expected text was measured in Microsoft 365 Word (16.0.20625) on 2026-11-25: a ` DATE ` field
//! with no switches in a run whose `w:lang` is the tag.

use crate::cmd::insert::{default_date_picture, format_date_parts_in};

/// 2026-11-25 (a Wednesday) through the default picture of `lang`.
fn nov25(lang: Option<&str>) -> String {
    // 20758 = days from 1970-01-01 to 2026-11-01.
    format_date_parts_in(default_date_picture(lang), lang, 2026, 11, 25, (12, 0, 0), 20758 + 24)
}

/// `(w:lang, what Word showed on 2026-11-25)`.
const WORD: &[(&str, &str)] = &[
    ("en-US", "11/25/2026"),
    ("en-GB", "25/11/2026"),
    ("en-AU", "25/11/2026"),
    ("en-CA", "2026-11-25"),
    ("en-IN", "25-11-2026"),
    ("fr-FR", "25/11/2026"),
    ("fr-CA", "2026-11-25"),
    ("fr-CH", "25.11.2026"),
    ("fr-BE", "25-11-26"),
    ("de-DE", "25.11.2026"),
    ("de-AT", "25.11.2026"),
    ("de-CH", "25.11.2026"),
    ("it-IT", "25/11/2026"),
    ("it-CH", "25.11.2026"),
    ("es-ES", "25/11/2026"),
    ("es-MX", "25/11/2026"),
    ("es-AR", "25/11/2026"),
    ("pt-PT", "25/11/2026"),
    ("pt-BR", "25/11/2026"),
    ("nl-NL", "25-11-2026"),
    ("nl-BE", "25/11/2026"),
    ("sv-SE", "2026-11-25"),
    ("pl-PL", "25.11.2026"),
    ("ru-RU", "25.11.2026"),
    ("tr-TR", "25.11.2026"),
    ("da-DK", "25-11-2026"),
    ("nb-NO", "25.11.2026"),
    ("fi-FI", "25.11.2026"),
    ("hu-HU", "2026. 11. 25."),
    ("cs-CZ", "25.11.2026"),
    ("sk-SK", "25. 11. 2026"),
    ("el-GR", "25/11/2026"),
    ("uk-UA", "25.11.2026"),
    ("ro-RO", "25.11.2026"),
    ("hr-HR", "25.11.2026."),
    ("ja-JP", "2026/11/25"),
    ("zh-CN", "2026/11/25"),
    ("zh-TW", "2026/11/25"),
    ("zh-HK", "25/11/2026"),
    ("ko-KR", "2026-11-25"),
    ("he-IL", "25/11/2026"),
    ("ar-SA", "25/11/2026"),
];

#[test]
fn a_date_field_without_a_picture_follows_language_and_region_as_in_word() {
    let wrong: Vec<String> = WORD
        .iter()
        .filter_map(|&(lang, want)| {
            let got = nov25(Some(lang));
            (got != want).then(|| format!("{lang}: got {got:?}, Word {want:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{} of {} differ from Word:\n{}", wrong.len(), WORD.len(), wrong.join("\n"));
}

#[test]
fn an_unlisted_region_takes_its_language_default() {
    assert_eq!(nov25(Some("fr-LU")), "25/11/2026");
    assert_eq!(nov25(Some("de-LI")), "25.11.2026");
    assert_eq!(nov25(Some("de")), "25.11.2026");
    assert_eq!(nov25(Some("ja")), "2026/11/25");
    assert_eq!(nov25(Some("en-NZ")), "11/25/2026");
}

#[test]
fn tags_match_whatever_their_case_or_separator() {
    assert_eq!(nov25(Some("en_GB")), "25/11/2026");
    assert_eq!(nov25(Some("EN-gb")), "25/11/2026");
    assert_eq!(nov25(Some(" fr-ca ")), "2026-11-25");
}

#[test]
fn no_language_keeps_the_us_default() {
    assert_eq!(nov25(None), "11/25/2026");
    assert_eq!(nov25(Some("")), "11/25/2026");
    assert_eq!(nov25(Some("xx-YY")), "11/25/2026");
}
