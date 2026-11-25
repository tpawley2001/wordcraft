//! AM/PM designators and the picture of a TIME field without `\@` follow the text's language AND region, as
//! Word does. Every expected text was measured in Microsoft 365 Word (16.0.20625) on 2026-11-25:
//! `QUOTE "2026-03-05 09:07:09" \@ "h:mm AM/PM"` (and 21:07:09, and `am/pm`) and a bare `TIME` field in runs
//! whose `w:lang` is the tag; the TIME results are at the minute Word updated them.

use crate::cmd::insert::{default_time_picture, format_date_parts_in};

/// 2026-03-05 is 20517 days after 1970-01-01.
const DAYS: i64 = 20517;

fn at(pic: &str, lang: &str, h: u32, m: u32) -> String {
    format_date_parts_in(pic, Some(lang), 2026, 3, 5, (h, m, 9), DAYS)
}

/// `(w:lang, [h:mm AM/PM at 09:07, h:mm AM/PM at 21:07, h:mm am/pm at 21:07])`.
const DESIGNATORS: &[(&str, [&str; 3])] = &[
    ("de-DE", ["9:07 ", "9:07 ", "9:07 "]),
    ("it-IT", ["9:07 ", "9:07 ", "9:07 "]),
    ("uk-UA", ["9:07 ", "9:07 ", "9:07 "]),
    ("hr-HR", ["9:07 ", "9:07 ", "9:07 "]),
    ("fr-CA", ["9:07 ", "9:07 ", "9:07 "]),
    ("fr-BE", ["9:07 ", "9:07 ", "9:07 "]),
    ("nl-BE", ["9:07 ", "9:07 ", "9:07 "]),
    ("pt-PT", ["9:07 ", "9:07 ", "9:07 "]),
    ("de-AT", ["9:07 AM", "9:07 PM", "9:07 PM"]),
    ("de-CH", ["9:07 AM", "9:07 PM", "9:07 PM"]),
    ("fr-CH", ["9:07 AM", "9:07 PM", "9:07 PM"]),
    ("it-CH", ["9:07 AM", "9:07 PM", "9:07 PM"]),
    ("sk-SK", ["9:07 AM", "9:07 PM", "9:07 PM"]),
    ("en-GB", ["9:07 AM", "9:07 PM", "9:07 PM"]),
    ("es-MX", ["9:07 A. M.", "9:07 P. M.", "9:07 p. m."]),
    ("es-AR", ["9:07 A.\u{202f}M.", "9:07 P.\u{202f}M.", "9:07 p.\u{202f}m."]),
    ("ro-RO", ["9:07 A.M.", "9:07 P.M.", "9:07 p.m."]),
    ("cs-CZ", ["9:07 DOP.", "9:07 ODP.", "9:07 odp."]),
    ("el-GR", ["9:07 ΠΜ", "9:07 ΜΜ", "9:07 μμ"]),
    ("zh-TW", ["9:07 上午", "9:07 下午", "9:07 下午"]),
    ("ja-JP", ["9:07 午前", "9:07 午後", "9:07 午後"]),
    ("zh-CN", ["9:07 上午", "9:07 下午", "9:07 下午"]),
    ("ko-KR", ["9:07 오전", "9:07 오후", "9:07 오후"]),
    ("he-IL", ["9:07 לפנה\"צ", "9:07 אחה\"צ", "9:07 אחה\"צ"]),
    ("ar-SA", ["9:07 ص", "9:07 م", "9:07 م"]),
];

/// `(w:lang, (hour, minute) Word updated the field at, what Word showed)`.
const TIME: &[(&str, (u32, u32), &str)] = &[
    ("de-DE", (11, 45), "11:45 "),
    ("it-IT", (11, 45), "11:45 "),
    ("uk-UA", (11, 45), "11:45 "),
    ("hr-HR", (11, 45), "11:45 "),
    ("fr-CA", (11, 45), "11:45 "),
    ("fr-BE", (11, 45), "11:45 "),
    ("nl-BE", (11, 45), "11:45 "),
    ("pt-PT", (11, 45), "11:45 "),
    ("de-AT", (11, 45), "11:45 AM"),
    ("de-CH", (11, 45), "11:45 AM"),
    ("fr-CH", (11, 45), "11:45 AM"),
    ("it-CH", (11, 45), "11:45 AM"),
    ("sk-SK", (11, 45), "11:45 AM"),
    ("es-MX", (11, 45), "11:45 a. m."),
    ("es-AR", (11, 45), "11:45 a.\u{202f}m."),
    ("ro-RO", (11, 45), "11:45 a.m."),
    ("cs-CZ", (11, 45), "11:45 dop."),
    ("el-GR", (11, 45), "11:45 πμ"),
    ("en-GB", (11, 44), "11:44 AM"),
    ("he-IL", (11, 44), "11:44 לפנה\"צ"),
    ("ar-SA", (11, 44), "11:44 ص"),
    ("ja-JP", (11, 44), "午前11時44分"),
    ("zh-CN", (11, 44), "11时44分"),
    ("ko-KR", (11, 44), "오전 11시 44분"),
];

#[test]
fn am_pm_follows_language_and_region_as_in_word() {
    for (lang, [am, pm, pm_low]) in DESIGNATORS {
        assert_eq!(at("h:mm AM/PM", lang, 9, 7), *am, "{lang} AM/PM at 9:07");
        assert_eq!(at("h:mm AM/PM", lang, 21, 7), *pm, "{lang} AM/PM at 21:07");
        assert_eq!(at("h:mm am/pm", lang, 21, 7), *pm_low, "{lang} am/pm at 21:07");
    }
}

#[test]
fn a_time_field_without_a_picture_follows_language_and_region_as_in_word() {
    for (lang, (h, m), want) in TIME {
        let pic = default_time_picture(Some(lang));
        assert_eq!(at(pic, lang, *h, *m), *want, "{lang} TIME default picture {pic:?}");
    }
}

#[test]
fn region_tags_match_in_any_case_and_with_underscores() {
    assert_eq!(at("h:mm AM/PM", "DE_ch", 21, 7), "9:07 PM");
    assert_eq!(at("h:mm AM/PM", "es_mx", 21, 7), "9:07 P. M.");
    assert_eq!(default_time_picture(Some("zh-TW")), default_time_picture(None), "zh-TW keeps the general default");
}
