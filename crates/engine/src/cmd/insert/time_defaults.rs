//! AM/PM designators and the picture of a TIME field without `\@` where Word's choice depends on the
//! text's region, or on a language the general rules in `items.rs` don't cover: static tables measured in
//! Word 16.0 (no system locale lookup).

/// `(morning, afternoon)` designators in the language's own case, by exact language-region (lowercase, `-`).
const DESIGNATORS_BY_REGION: &[(&str, (&str, &str))] = &[
    ("de-at", ("AM", "PM")),
    ("de-ch", ("AM", "PM")),
    ("fr-ch", ("AM", "PM")),
    ("it-ch", ("AM", "PM")),
    ("es-mx", ("a. m.", "p. m.")),
    ("es-ar", ("a.\u{202f}m.", "p.\u{202f}m.")),
];

/// `(morning, afternoon)` designators by primary subtag, whatever the region.
const DESIGNATORS_BY_LANGUAGE: &[(&str, (&str, &str))] = &[
    ("de", ("", "")),
    ("it", ("", "")),
    ("uk", ("", "")),
    ("hr", ("", "")),
    ("ro", ("a.m.", "p.m.")),
    ("cs", ("dop.", "odp.")),
    ("he", ("לפנה\"צ", "אחה\"צ")),
    ("ar", ("ص", "م")),
];

/// TIME default pictures by exact language-region that keep the general default.
const PICTURE_GENERAL_REGIONS: &[&str] = &["zh-tw", "zh-hk"];

/// TIME default pictures by primary subtag.
const PICTURE_BY_LANGUAGE: &[(&str, &str)] = &[("ja", "am/pmh時mm分"), ("zh", "H时mm分"), ("ko", "am/pm h시 mm분")];

/// `(language-region, primary)` of a tag, lowercase with `-`.
fn split_tag(lang: &str) -> (String, String) {
    let tag = lang.trim().replace('_', "-").to_ascii_lowercase();
    let mut parts = tag.split('-');
    let primary = parts.next().unwrap_or_default().to_string();
    let region = match parts.next() {
        Some(r) => format!("{primary}-{r}"),
        None => primary.clone(),
    };
    (region, primary)
}

/// The designators Word writes for `lang` when they depend on its region or on a language listed here,
/// or `None` when the general rule applies.
pub(crate) fn region_am_pm(lang: &str) -> Option<(&'static str, &'static str)> {
    let (region, primary) = split_tag(lang);
    DESIGNATORS_BY_REGION.iter().find(|(k, _)| *k == region).or_else(|| DESIGNATORS_BY_LANGUAGE.iter().find(|(k, _)| *k == primary)).map(|&(_, d)| d)
}

/// The picture Word gives a TIME field without `\@` in `lang` when it differs from the general rule.
pub(crate) fn region_time_picture(lang: &str) -> Option<&'static str> {
    let (region, primary) = split_tag(lang);
    if PICTURE_GENERAL_REGIONS.contains(&region.as_str()) {
        return None;
    }
    PICTURE_BY_LANGUAGE.iter().find(|(k, _)| *k == primary).map(|&(_, p)| p)
}
