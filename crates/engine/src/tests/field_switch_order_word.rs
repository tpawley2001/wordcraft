//! Field switch order as Microsoft 365 Word applies it (ECMA-376 §17.16.1, §17.16.4): one picture
//! switch (`\#` or `\@`) at most, and it must come before any `\*` switch, else the field shows an
//! error text; an unquoted picture ends at white space; `%` binds tighter than `*`, `/` and `^`.
//! Expected results measured in Word 16.0 (en-US), 2026-11-29 (fields rebuilt by Word on open).

use serde_json::json;
use wordcraft_doc::Document;
use wordcraft_doc::para::InlineObject;

use crate::Session;

const PICTURE_FIRST: &str = "Error! Picture switch must be first formatting switch.";
const TOO_MANY: &str = "Error! Too many picture switches defined.";

/// The result Update Field gives the field `code` alone in a paragraph.
fn updated(code: &str) -> String {
    let mut s = Session::new(Document::from_text("x"));
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("insert.field", &json!({"instr": code, "result": "OLD"})).unwrap();
    s.run("references.updateFields", &json!({"all": true})).unwrap();
    let mut found = Vec::new();
    for b in &s.doc.body {
        let Some(p) = b.as_para() else { continue };
        for o in &p.objects {
            if let InlineObject::Field { result, .. } = o {
                found.push(result.clone());
            }
        }
    }
    assert_eq!(found.len(), 1, "{code}: one field");
    found.remove(0)
}

/// `(field code, Word's result)`.
const ROWS: &[(&str, &str)] = &[
    (r##"= 5 \# "0.00""##, "5.00"),
    (r##"= 5 \# 0.00"##, "5.00"),
    (r##"= 5 \* MERGEFORMAT \# "0.00""##, PICTURE_FIRST),
    (r##"= 5 \* Arabic \# "0.00""##, PICTURE_FIRST),
    (r##"= 1234.5 \* MERGEFORMAT \# "#,##0.0""##, PICTURE_FIRST),
    (r##"= 5 \* CardText \# "0.00""##, PICTURE_FIRST),
    (r##"= 5 \* MERGEFORMATINET \# "0.0""##, PICTURE_FIRST),
    (r##"= 1234.5 \# "#,##0.0" \* MERGEFORMAT"##, "1,234.5"),
    (r##"= 5 \# "0.00" \* CardText"##, "five"),
    (r##"= 5 \# "0.00" \# "0.0""##, TOO_MANY),
    (r##"QUOTE "2026-11-29" \@ "dd/MM/yyyy" \@ "yyyy""##, TOO_MANY),
    (r##"QUOTE "2026-11-29" \* MERGEFORMAT \@ "dd/MM/yyyy""##, PICTURE_FIRST),
    (r##"= 100/50%"##, "200"),
    (r##"= 2^200%"##, "4"),
    (r##"= 3*50%"##, "1.5"),
    (r##"= 50%*4"##, "2"),
    (r##"= 50%^2"##, "0.25"),
    (r##"= 10-50%"##, "9.5"),
];

#[test]
fn switch_order_and_count_match_word() {
    let bad: Vec<String> = ROWS
        .iter()
        .filter_map(|(code, want)| {
            let got = updated(code);
            (got != *want).then(|| format!("{code}: got {got:?}, Word {want:?}"))
        })
        .collect();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// A date picture with a space must be quoted: unquoted, it ends at the space.
const DATE_ROWS: &[(&str, &str)] = &[
    (r##"QUOTE "2026-11-29" \@ "yyyy MM""##, "2026 11"),
    (r##"QUOTE "2026-11-29" \@ yyyy MM"##, "2026"),
];

#[test]
fn unquoted_date_picture_ends_at_white_space() {
    for (code, want) in DATE_ROWS {
        assert_eq!(updated(code), *want, "{code}");
    }
}
