//! The picture Word uses for a DATE field without `\@` when it depends on the text's region or on a
//! language without its own date names: a static table measured in Word 16.0 (no system locale lookup).

/// Exact language-region matches, lowercase with `-`.
const BY_REGION: &[(&str, &str)] = &[
    ("en-gb", "dd/MM/yyyy"),
    ("en-au", "d/MM/yyyy"),
    ("en-ca", "yyyy-MM-dd"),
    ("en-in", "dd-MM-yyyy"),
    ("fr-ca", "yyyy-MM-dd"),
    ("fr-ch", "dd.MM.yyyy"),
    ("fr-be", "dd-MM-yy"),
    ("it-ch", "dd.MM.yyyy"),
    ("nl-be", "dd/MM/yyyy"),
    ("zh-hk", "d/M/yyyy"),
];

/// Languages with one default whatever the region, by primary subtag.
const BY_LANGUAGE: &[(&str, &str)] = &[
    ("de", "dd.MM.yyyy"),
    ("it", "dd/MM/yyyy"),
    ("cs", "dd.MM.yyyy"),
    ("sk", "d. M. yyyy"),
    ("el", "d/M/yyyy"),
    ("uk", "dd.MM.yyyy"),
    ("ro", "dd.MM.yyyy"),
    ("hr", "dd.MM.yyyy."),
    ("ja", "yyyy/MM/dd"),
    ("zh", "yyyy/M/d"),
    ("ko", "yyyy-MM-dd"),
    ("he", "dd/MM/yyyy"),
    ("ar", "dd/MM/yyyy"),
];

/// The default DATE picture for `lang` (a `w:lang` tag such as `en-GB`), or `None` when the language's
/// own default from its date names applies.
pub(crate) fn region_date_picture(lang: &str) -> Option<&'static str> {
    let tag = lang.trim().replace('_', "-").to_ascii_lowercase();
    let primary = tag.split('-').next().unwrap_or_default();
    let mut parts = tag.split('-');
    let region = match (parts.next(), parts.next()) {
        (Some(l), Some(r)) => format!("{l}-{r}"),
        _ => tag.clone(),
    };
    BY_REGION.iter().find(|(k, _)| *k == region).or_else(|| BY_LANGUAGE.iter().find(|(k, _)| *k == primary)).map(|&(_, picture)| picture)
}
