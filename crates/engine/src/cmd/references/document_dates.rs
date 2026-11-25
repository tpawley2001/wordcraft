//! The text Word gives a CREATEDATE, SAVEDATE or PRINTDATE field that has no `\@` picture: the
//! language's short date and long time (Word-measured, Microsoft 365 Word 16.0.20625).

use crate::cmd::insert::format_date_parts_in;

/// The picture used for a language Word was not measured in (and for US English).
const US_PICTURE: &str = "M/d/yyyy h:mm:ss AM/PM";

/// The default picture for `lang`, `None` for a language not measured (US form). Matched by
/// primary subtag, except British English and Mexican Spanish, which have their own forms.
fn language_picture(lang: &str) -> Option<&'static str> {
    let lower = lang.to_ascii_lowercase().replace('_', "-");
    if lower == "en-gb" {
        return Some("dd/MM/yyyy HH:mm:ss");
    }
    if lower == "es-mx" {
        return Some("dd/MM/yyyy hh:mm:ss am/pm");
    }
    let primary = lower.split('-').next().unwrap_or("");
    Some(match primary {
        "fr" | "it" | "pt" | "he" => "dd/MM/yyyy HH:mm:ss",
        "es" => "dd/MM/yyyy H:mm:ss",
        "de" | "nb" => "dd.MM.yyyy HH:mm:ss",
        "ru" | "cs" => "dd.MM.yyyy H:mm:ss",
        "nl" => "d-M-yyyy HH:mm:ss",
        "da" => "dd-MM-yyyy HH:mm:ss",
        "sv" => "yyyy-MM-dd HH:mm:ss",
        "pl" | "tr" => "d.MM.yyyy HH:mm:ss",
        "fi" => "d.M.yyyy H.mm.ss",
        "hu" => "yyyy. MM. dd. H:mm:ss",
        "el" => "d/M/yyyy h:mm:ss am/pm",
        "ar" => "dd/MM/yyyy hh:mm:ss am/pm",
        "ja" => "yyyy/MM/dd H:mm:ss",
        "zh" => "yyyy/M/d H:mm:ss",
        "ko" => "yyyy-MM-dd",
        _ => return None,
    })
}

/// The default text of a document date field for `lang` at the given date and time
/// (`days_since` = days since 1970-01-01, for the weekday). A language Word was not measured in
/// keeps the US form.
pub fn document_date_text(lang: Option<&str>, y: i64, m: usize, d: u32, hms: (u32, u32, u32), days_since: i64) -> String {
    let Some(picture) = lang.and_then(language_picture) else {
        return format_date_parts_in(US_PICTURE, None, y, m, d, hms, days_since);
    };
    let text = format_date_parts_in(picture, lang, y, m, d, hms, days_since);
    if picture == "yyyy-MM-dd" {
        // Korean: Word writes the English designator before a 12-hour time.
        let time = format_date_parts_in("h:mm:ss", None, y, m, d, hms, days_since);
        let designator = if hms.0 < 12 { "AM" } else { "PM" };
        return format!("{text} {designator} {time}");
    }
    text
}
