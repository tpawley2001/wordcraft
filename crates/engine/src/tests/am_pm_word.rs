//! Time pictures write AM/PM in the field's language, and a TIME field without a picture takes the language's
//! default picture, as Word does (P1117). Every expected text was measured in Microsoft 365 Word (16.0.20625) on
//! 2026-11-25: `QUOTE "2026-03-05 09:07:09" \@ "h:mm AM/PM"` (and `am/pm`, `a/p`, 21:07:09) in runs of each
//! language, and a `TIME` field with no picture at 9:39. `None` = not measured.

use crate::cmd::insert::{default_time_picture, format_date_parts_in};

/// 2026-03-05 is 20517 days after 1970-01-01.
const DAYS: i64 = 20517;

fn at(pic: &str, lang: &str, h: u32, m: u32) -> String {
    format_date_parts_in(pic, Some(lang), 2026, 3, 5, (h, m, 9), DAYS)
}

/// `(language, [h:mm AM/PM at 09:07, h:mm am/pm at 09:07, h:mm AM/PM at 21:07, h:mm am/pm at 21:07, TIME at 09:39])`.
#[allow(clippy::type_complexity)]
const WORD: &[(&str, [Option<&str>; 5])] = &[
    ("en-US", [Some("9:07 AM"), Some("9:07 AM"), Some("9:07 PM"), Some("9:07 PM"), Some("9:39 AM")]),
    ("fr-FR", [Some("9:07 "), Some("9:07 "), Some("9:07 "), Some("9:07 "), Some("9:39 ")]),
    ("es-ES", [Some("9:07 "), Some("9:07 "), Some("9:07 "), Some("9:07 "), Some("9:39 ")]),
    ("nl-NL", [Some("9:07 "), Some("9:07 "), Some("9:07 "), Some("9:07 "), Some("9:39 ")]),
    ("sv-SE", [Some("9:07 "), Some("9:07 "), Some("9:07 "), Some("9:07 "), Some("9.39 ")]),
    ("pl-PL", [Some("9:07 AM"), Some("9:07 AM"), Some("9:07 PM"), Some("9:07 PM"), Some("9:39 AM")]),
    ("ru-RU", [Some("9:07 "), Some("9:07 "), Some("9:07 "), None, Some("9:39 ")]),
    ("tr-TR", [Some("9:07 ÖÖ"), Some("9:07 ÖÖ"), Some("9:07 ÖS"), Some("9:07 ÖS"), Some("9:39 ÖÖ")]),
    ("da-DK", [Some("9:07 "), Some("9:07 "), Some("9:07 "), Some("9:07 "), Some("9:39 ")]),
    ("nb-NO", [Some("9:07 A.M."), Some("9:07 a.m."), Some("9:07 P.M."), Some("9:07 p.m."), Some("9:39 a.m.")]),
    ("fi-FI", [Some("9:07 AP."), Some("9:07 ap."), Some("9:07 IP."), Some("9:07 ip."), Some("9.39 ap.")]),
    ("hu-HU", [Some("9:07 DE."), Some("9:07 de."), Some("9:07 DU."), Some("9:07 du."), Some("de. 9:39")]),
    ("pt-BR", [Some("9:07 "), Some("9:07 "), Some("9:07 "), Some("9:07 "), Some("9:39 ")]),
    ("el-GR", [None, Some("9:07 πμ"), Some("9:07 ΜΜ"), Some("9:07 μμ"), Some("9:39 πμ")]),
    ("ja-JP", [Some("9:07 午前"), Some("9:07 午前"), Some("9:07 午後"), Some("9:07 午後"), None]),
    ("zh-CN", [Some("9:07 上午"), None, Some("9:07 下午"), Some("9:07 下午"), None]),
    ("ko-KR", [Some("9:07 오전"), Some("9:07 오전"), Some("9:07 오후"), Some("9:07 오후"), None]),
];

#[test]
fn am_pm_follows_the_field_language_as_in_word() {
    for (lang, row) in WORD {
        let cases = [("h:mm AM/PM", 9, 7, row[0]), ("h:mm am/pm", 9, 7, row[1]), ("h:mm AM/PM", 21, 7, row[2]), ("h:mm am/pm", 21, 7, row[3])];
        for (pic, h, m, want) in cases {
            if let Some(want) = want {
                assert_eq!(at(pic, lang, h, m), want, "{lang} {pic} at {h}:{m:02}");
            }
        }
    }
}

#[test]
fn lowercase_a_p_writes_what_am_pm_writes() {
    for (lang, row) in WORD {
        if let Some(want) = row[1] {
            assert_eq!(at("h:mm a/p", lang, 9, 7), want, "{lang} a/p in the morning");
        }
        if let Some(want) = row[3] {
            assert_eq!(at("h:mm a/p", lang, 21, 7), want, "{lang} a/p in the evening");
        }
    }
}

#[test]
fn a_time_field_without_a_picture_uses_the_language_default_as_in_word() {
    for (lang, row) in WORD {
        if let Some(want) = row[4] {
            let pic = default_time_picture(Some(lang));
            assert_eq!(at(pic, lang, 9, 39), want, "{lang} TIME default picture {pic:?}");
        }
    }
    assert_eq!(default_time_picture(None), "h:mm am/pm");
    assert_eq!(default_time_picture(Some("SV")), default_time_picture(Some("sv-FI")), "the primary subtag decides, in any case");
}

#[test]
fn twenty_four_hour_pictures_and_other_languages_are_unchanged() {
    for (lang, _) in WORD {
        assert_eq!(at("HH:mm", lang, 9, 7), "09:07", "{lang}");
        assert_eq!(at("HH:mm", lang, 21, 7), "21:07", "{lang}");
    }
    assert_eq!(at("h:mm AM/PM", "xx-YY", 21, 7), "9:07 PM", "a language without its own designators keeps AM/PM");
}
