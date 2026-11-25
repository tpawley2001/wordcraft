//! A MERGEFIELD's `\@` date picture and `\#` numeric picture format the record's value in Preview
//! Results and Finish & Merge, before its `\*` capitalization switch; a value that isn't a date
//! (or a number) stays as it is.

use super::*;

/// The body text one merge field `instr` shows for a record whose `Value` column is `value`, in
/// Preview Results and after Finish & Merge (both must agree).
fn shows(value: &str, instr: &str) -> String {
    let mut s = Session::new(Document::new());
    s.run("mailings.recipients", &json!({"rows": [{"Value": value}]})).unwrap();
    s.run("insert.field", &json!({"instr": instr, "result": ""})).unwrap();
    s.run("mailings.preview", &json!({"value": true})).unwrap();
    let preview = s.doc.plain_text(StoryRef::Body);
    s.run("mailings.finish", &json!({})).unwrap();
    let merged = s.doc.plain_text(StoryRef::Body);
    assert_eq!(preview, merged, "{value} {instr}");
    merged
}

#[test]
fn a_date_picture_formats_the_records_date() {
    for (value, instr, want) in [
        ("2026-10-01", r#"MERGEFIELD Value \@ "MMMM d, yyyy""#, "October 1, 2026"),
        ("10/1/2026", r#"MERGEFIELD Value \@ "d MMM yyyy""#, "1 Oct 2026"),
        ("2026-10-01 14:30:00", r#"MERGEFIELD Value \@ "HH:mm""#, "14:30"),
        ("2026-10-01", r#"MERGEFIELD Value \@ "d 'de' MMMM""#, "1 de October"),
        ("2026-10-01", r#"MERGEFIELD Value \@ "MMMM" \* Upper"#, "OCTOBER"),
        ("2026-10-01", r#"MERGEFIELD Value \@ "MMMM d, yyyy" \* MERGEFORMAT"#, "October 1, 2026"),
    ] {
        assert_eq!(shows(value, instr), want, "{value} {instr}");
    }
}

#[test]
fn a_value_that_is_not_a_date_ignores_the_date_picture() {
    assert_eq!(shows("soon", r#"MERGEFIELD Value \@ "MMMM d, yyyy""#), "soon");
    assert_eq!(shows("2026-02-30", r#"MERGEFIELD Value \@ "MMMM d, yyyy""#), "2026-02-30");
    assert_eq!(shows("", r#"MERGEFIELD Value \@ "MMMM d, yyyy""#), "");
}

#[test]
fn a_numeric_picture_formats_the_records_number() {
    for (value, instr, want) in [
        ("1234.5", r##"MERGEFIELD Value \# "$#,##0.00""##, "$1,234.50"),
        ("1234567", r##"MERGEFIELD Value \# "#,##0""##, "1,234,567"),
        ("-42", r##"MERGEFIELD Value \# "#,##0.00;(#,##0.00)""##, "(  42.00)"),
    ] {
        assert_eq!(shows(value, instr), want, "{value} {instr}");
    }
}

#[test]
fn a_value_that_is_not_a_number_ignores_the_numeric_picture() {
    assert_eq!(shows("n/a", r#"MERGEFIELD Value \# "0.00""#), "n/a");
}

#[test]
fn outside_preview_the_placeholder_is_unchanged() {
    let mut s = Session::new(Document::new());
    s.run("mailings.recipients", &json!({"rows": [{"Value": "2026-10-01"}]})).unwrap();
    s.run("insert.field", &json!({"instr": r#"MERGEFIELD Value \@ "MMMM d, yyyy""#, "result": ""})).unwrap();
    s.run("mailings.preview", &json!({"value": false})).unwrap();
    assert_eq!(s.doc.plain_text(StoryRef::Body), "«Value»");
}
