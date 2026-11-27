//! The text Word gives a CREATEDATE, SAVEDATE or PRINTDATE field that has no `\@` picture: the
//! language's short date and long time (Word-measured, Microsoft 365 Word 16.0.20625).

use crate::cmd::insert::format_date_parts_in;

/// The picture used for a language Word was not measured in (and for US English).
const US_PICTURE: &str = "M/d/yyyy h:mm:ss AM/PM";

/// A date-time picture and the `(morning, afternoon)` designators written after a 12-hour time.
type Form = (&'static str, Option<(&'static str, &'static str)>);

/// Forms by exact language-region (lowercase, `-`) that differ from their language's: the picture
/// and, for a 12-hour time, the `(morning, afternoon)` designators Word writes after it.
const REGION_FORMS: &[(&str, Form)] = &[
    ("en-gb", ("dd/MM/yyyy HH:mm:ss", None)),
    ("en-au", ("d/MM/yyyy h:mm:ss", Some((" AM", " PM")))),
    ("en-ca", ("yyyy-MM-dd h:mm:ss", Some((" AM", " PM")))),
    ("en-in", ("dd-MM-yyyy HH:mm:ss", None)),
    ("es-mx", ("dd/MM/yyyy hh:mm:ss", Some((" a. m.", " p. m.")))),
    ("es-ar", ("d/M/yyyy HH:mm:ss", None)),
    ("es-co", ("d/MM/yyyy h:mm:ss", Some(("\u{202f}a.\u{202f}m.", "\u{202f}p.\u{202f}m.")))),
    ("fr-ca", ("yyyy-MM-dd HH:mm:ss", None)),
    ("fr-ch", ("dd.MM.yyyy HH:mm:ss", None)),
    ("fr-be", ("dd-MM-yy HH:mm:ss", None)),
    ("it-ch", ("dd.MM.yyyy HH:mm:ss", None)),
    ("nl-be", ("d/MM/yyyy H:mm:ss", None)),
    ("zh-tw", ("yyyy/M/d h:mm:ss", Some((" AM", " PM")))),
    ("zh-hk", ("d/M/yyyy H:mm:ss", None)),
];

/// Forms by primary subtag, for a region not listed in [`REGION_FORMS`].
const LANGUAGE_FORMS: &[(&str, Form)] = &[
    ("fr", ("dd/MM/yyyy HH:mm:ss", None)),
    ("it", ("dd/MM/yyyy HH:mm:ss", None)),
    ("pt", ("dd/MM/yyyy HH:mm:ss", None)),
    ("he", ("dd/MM/yyyy HH:mm:ss", None)),
    ("es", ("dd/MM/yyyy H:mm:ss", None)),
    ("de", ("dd.MM.yyyy HH:mm:ss", None)),
    ("nb", ("dd.MM.yyyy HH:mm:ss", None)),
    ("ro", ("dd.MM.yyyy HH:mm:ss", None)),
    ("ru", ("dd.MM.yyyy H:mm:ss", None)),
    ("cs", ("dd.MM.yyyy H:mm:ss", None)),
    ("uk", ("dd.MM.yyyy H:mm:ss", None)),
    ("nl", ("d-M-yyyy HH:mm:ss", None)),
    ("da", ("dd-MM-yyyy HH:mm:ss", None)),
    ("sv", ("yyyy-MM-dd HH:mm:ss", None)),
    ("pl", ("d.MM.yyyy HH:mm:ss", None)),
    ("tr", ("d.MM.yyyy HH:mm:ss", None)),
    ("fi", ("d.M.yyyy H.mm.ss", None)),
    ("hu", ("yyyy. MM. dd. H:mm:ss", None)),
    ("sr", ("d.M.yyyy. HH:mm:ss", None)),
    ("hr", ("d.M.yyyy. H:mm:ss", None)),
    ("sk", ("d. M. yyyy H:mm:ss", None)),
    ("bg", ("d.M.yyyy 'г.' H:mm:ss", None)),
    ("id", ("dd/MM/yyyy HH.mm.ss", None)),
    ("el", ("d/M/yyyy h:mm:ss am/pm", None)),
    ("ar", ("dd/MM/yyyy hh:mm:ss am/pm", None)),
    ("vi", ("dd/MM/yyyy h:mm:ss", Some((" SA", " CH")))),
    ("ja", ("yyyy/MM/dd H:mm:ss", None)),
    ("zh", ("yyyy/M/d H:mm:ss", None)),
    ("ko", ("yyyy-MM-dd", None)),
];

/// The default picture and trailing designators for `lang`, `None` for a language not measured
/// (US form): the exact language-region first, then the primary subtag.
fn language_form(lang: &str) -> Option<Form> {
    let lower = lang.trim().to_ascii_lowercase().replace('_', "-");
    let mut parts = lower.split('-');
    let primary = parts.next().unwrap_or("");
    let region = parts.next().map(|r| format!("{primary}-{r}")).unwrap_or_default();
    REGION_FORMS
        .iter()
        .find(|(tag, _)| *tag == lower || *tag == region)
        .or_else(|| LANGUAGE_FORMS.iter().find(|(tag, _)| *tag == primary))
        .map(|&(_, form)| form)
}

/// The default text of a document date field for `lang` at the given date and time
/// (`days_since` = days since 1970-01-01, for the weekday). A language Word was not measured in
/// keeps the US form.
pub fn document_date_text(lang: Option<&str>, y: i64, m: usize, d: u32, hms: (u32, u32, u32), days_since: i64) -> String {
    let Some((picture, designators)) = lang.and_then(language_form) else {
        return format_date_parts_in(US_PICTURE, None, y, m, d, hms, days_since);
    };
    let text = format_date_parts_in(picture, lang, y, m, d, hms, days_since);
    if let Some((am, pm)) = designators {
        return format!("{text}{}", if hms.0 < 12 { am } else { pm });
    }
    if picture == "yyyy-MM-dd" {
        // Korean: Word writes the English designator before a 12-hour time.
        let time = format_date_parts_in("h:mm:ss", None, y, m, d, hms, days_since);
        let designator = if hms.0 < 12 { "AM" } else { "PM" };
        return format!("{text} {designator} {time}");
    }
    text
}
