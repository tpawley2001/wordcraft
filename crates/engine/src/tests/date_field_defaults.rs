//! CREATEDATE, SAVEDATE and PRINTDATE with no `\@` switch show the date and the time
//! (`M/d/yyyy h:mm:ss AM/PM`), and their times are kept to the minute (seconds show `00`), as in
//! Microsoft 365 Word: files Word saved show `2/3/2024 3:05:00 PM`, `6/7/2025 6:09:00 PM` and
//! `1/2/2025 2:04:00 PM` for these fields, and stored times with seconds come out as `:00`.

use chrono::{FixedOffset, TimeZone};
use serde_json::json;
use wordcraft_doc::{CharProps, Document, InlineObject, StoryRef};

use crate::Session;
use crate::cmd::references::output_fields;

/// `unix` truncated to the minute, in local time, formatted with chrono's `fmt` (independent of
/// the crate's own date picture code).
fn local_minute(unix: i64, fmt: &str) -> String {
    let whole = unix - unix.rem_euclid(60);
    let offset = crate::cmd::local_offset_secs(whole as u64);
    let tz = FixedOffset::east_opt(offset as i32).expect("offset");
    tz.timestamp_opt(whole, 0).single().expect("instant").format(fmt).to_string()
}

const DEFAULT: &str = "%-m/%-d/%Y %-I:%M:%S %p";

fn session_with(instrs: &[&str]) -> Session {
    let mut s = Session::new(Document::new());
    for instr in instrs {
        s.run("insert.field", &json!({"instr": instr, "result": "stale"})).unwrap();
    }
    s
}

fn results(doc: &Document) -> Vec<String> {
    let mut out = Vec::new();
    for path in doc.para_paths(StoryRef::Body) {
        for o in &doc.para(StoryRef::Body, &path).unwrap().objects {
            if let InlineObject::Field { result, .. } = o {
                out.push(result.clone());
            }
        }
    }
    out
}

const MODIFIED: &str = "2025-06-07T08:09:10Z";
const MODIFIED_UNIX: i64 = 1_749_283_750;
const PRINTED: &str = "2025-01-02T03:04:05Z";
const PRINTED_UNIX: i64 = 1_735_787_045;
const CREATED: &str = "2024-02-03T15:05:59Z";
const CREATED_UNIX: i64 = 1_706_972_759;

#[test]
fn the_stored_instants_are_what_the_constants_say() {
    for (iso, unix) in [(MODIFIED, MODIFIED_UNIX), (PRINTED, PRINTED_UNIX), (CREATED, CREATED_UNIX)] {
        assert_eq!(chrono::DateTime::parse_from_rfc3339(iso).unwrap().timestamp(), unix, "{iso}");
    }
}

#[test]
fn bare_savedate_shows_date_and_time_to_the_minute_on_update() {
    let mut s = session_with(&["SAVEDATE"]);
    s.doc.core.modified = MODIFIED.into();
    s.run("references.updateFields", &json!({})).unwrap();
    assert_eq!(results(&s.doc), [local_minute(MODIFIED_UNIX, DEFAULT)]);
}

#[test]
fn bare_printdate_shows_date_and_time_to_the_minute_on_update() {
    let mut s = session_with(&["PRINTDATE"]);
    s.doc.core.last_printed = PRINTED.into();
    s.run("references.updateFields", &json!({})).unwrap();
    assert_eq!(results(&s.doc), [local_minute(PRINTED_UNIX, DEFAULT)]);
}

#[test]
fn bare_createdate_shows_date_and_time_to_the_minute_on_update() {
    let mut s = session_with(&["CREATEDATE"]);
    s.doc.core.created = CREATED.into();
    s.run("references.updateFields", &json!({})).unwrap();
    let got = results(&s.doc);
    assert_eq!(got, [local_minute(CREATED_UNIX, DEFAULT)]);
    assert!(got[0].ends_with(":00 AM") || got[0].ends_with(":00 PM"), "{got:?}");
}

#[test]
fn a_picture_with_seconds_shows_zero_seconds() {
    let mut s = session_with(&[r#"CREATEDATE \@ "yyyy-MM-dd HH:mm:ss""#, r#"SAVEDATE \@ "yyyy-MM-dd HH:mm:ss""#]);
    s.doc.core.created = CREATED.into();
    s.doc.core.modified = MODIFIED.into();
    s.run("references.updateFields", &json!({})).unwrap();
    assert_eq!(results(&s.doc), [local_minute(CREATED_UNIX, "%Y-%m-%d %H:%M:%S"), local_minute(MODIFIED_UNIX, "%Y-%m-%d %H:%M:%S")]);
}

#[test]
fn bare_savedate_and_printdate_at_output_show_date_and_time() {
    let mut doc = Document::from_text("Saved: ");
    let path = doc.para_paths(StoryRef::Body).remove(0);
    let para = doc.para_mut(StoryRef::Body, &path).unwrap();
    for instr in ["SAVEDATE", "PRINTDATE"] {
        let end = para.len();
        let f = InlineObject::Field {
            instr: instr.into(),
            result: "1/1/2001".into(),
            locked: false,
            dirty: false,
            code: false,
            form: String::new(),
            code_paras: None,
        };
        para.insert_object(end, f, &CharProps::default()).unwrap();
    }
    let out = output_fields(&doc).expect("stale SAVEDATE/PRINTDATE change on output");
    let got = results(&out);
    assert_eq!(got.len(), 2);
    let re = regex_lite(&got[0]);
    assert!(re, "SAVEDATE at output: {got:?}");
    assert!(regex_lite(&got[1]), "PRINTDATE at output: {got:?}");
    assert_eq!(got[0], got[1], "one output instant for both");
}

/// `^\d{1,2}/\d{1,2}/\d{4} \d{1,2}:\d{2}:00 (AM|PM)$` without a regex dependency.
fn regex_lite(s: &str) -> bool {
    let Some((date, rest)) = s.split_once(' ') else { return false };
    let Some((time, ampm)) = rest.split_once(' ') else { return false };
    let digits = |p: &str, lo: usize, hi: usize| (lo..=hi).contains(&p.len()) && p.chars().all(|c| c.is_ascii_digit());
    let d: Vec<&str> = date.split('/').collect();
    let t: Vec<&str> = time.split(':').collect();
    d.len() == 3
        && digits(d[0], 1, 2)
        && digits(d[1], 1, 2)
        && digits(d[2], 4, 4)
        && t.len() == 3
        && digits(t[0], 1, 2)
        && digits(t[1], 2, 2)
        && t[2] == "00"
        && (ampm == "AM" || ampm == "PM")
}

#[test]
fn docproperty_dates_keep_their_own_default() {
    // Out of scope: DOCPROPERTY's date picture and seconds are unchanged by this task.
    let mut s = session_with(&[r#"DOCPROPERTY CreateTime \@ "HH:mm:ss""#]);
    s.doc.core.created = CREATED.into();
    s.run("references.updateFields", &json!({})).unwrap();
    let got = results(&s.doc);
    assert_eq!(got.len(), 1);
    assert!(got[0] == "stale" || got[0].ends_with(":59"), "DOCPROPERTY keeps the seconds: {got:?}");
}
