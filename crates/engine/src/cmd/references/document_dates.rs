//! The text Word gives a CREATEDATE, SAVEDATE or PRINTDATE field that has no `\@` picture.

/// The default text of a document date field for `lang` at the given date and time
/// (`days_since` = days since 1970-01-01, for the weekday).
pub fn document_date_text(lang: Option<&str>, y: i64, m: usize, d: u32, hms: (u32, u32, u32), days_since: i64) -> String {
    crate::cmd::insert::format_date_parts_in("M/d/yyyy h:mm:ss AM/PM", lang, y, m, d, hms, days_since)
}
