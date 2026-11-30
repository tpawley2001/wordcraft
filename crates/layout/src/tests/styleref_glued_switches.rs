//! STYLEREF switches written straight after an unquoted style name (`STYLEREF Title\l`).
//!
//! Measured in Word for Microsoft 365 (16.0.20625): a document whose first paragraph is
//! "Alpha Title Text" in the Title style, then one paragraph per field code below, each with a
//! stale stored result. Word reads a backslash as the start of a switch even with no space
//! before it; a one-letter switch takes only its letter, and text glued after that letter
//! continues the interrupted argument (`Tit\le` looks for a style named `Tite`).

use crate::styleref::{At, StyleIndex, not_defined, parse};
use wordcraft_doc::{Document, StoryRef};

fn title_document() -> Document {
    let mut d = Document::from_text("Alpha Title Text\nbody");
    let path = d.para_paths(StoryRef::Body).into_iter().next().unwrap();
    d.para_mut(StoryRef::Body, &path).unwrap().props.style = Some("Title".into());
    d
}

#[test]
fn a_switch_glued_to_the_name_is_parsed_as_a_switch() {
    crate::test_fonts();
    // (field code, style name, \l, \p, extra argument)
    let rows: [(&str, &str, bool, bool, bool); 6] = [
        (r" STYLEREF Title\l  \* MERGEFORMAT ", "Title", true, false, false),
        (r" STYLEREF Title \* MERGEFORMAT ", "Title", false, false, false),
        (r#" STYLEREF "Title"\l "#, "Title", true, false, false),
        (r" STYLEREF Title\p ", "Title", false, true, false),
        (r" STYLEREF Tit\le ", "Tite", true, false, false),
        (r" STYLEREF Title\* Upper ", "Title", false, false, false),
    ];
    for (code, style, last, position, extra) in rows {
        let c = parse(code);
        assert_eq!((c.style.as_str(), c.last, c.position, c.extra), (style, last, position, extra), "{code}");
    }
}

#[test]
fn a_styleref_with_a_glued_switch_shows_what_word_shows() {
    crate::test_fonts();
    let d = title_document();
    let ix = StyleIndex::build(&d, Default::default());
    // The fields sit in body paragraph 1, below the Title paragraph.
    let at = At::Body(1);
    let rows: [(&str, String); 6] = [
        (r" STYLEREF Title\l  \* MERGEFORMAT ", "Alpha Title Text".into()),
        (r" STYLEREF Title \* MERGEFORMAT ", "Alpha Title Text".into()),
        (r#" STYLEREF "Title"\l "#, "Alpha Title Text".into()),
        (r" STYLEREF Title\p ", "above".into()),
        (r" STYLEREF Tit\le ", not_defined("Tite")),
        (r" STYLEREF Title\* Upper ", "ALPHA TITLE TEXT".into()),
    ];
    for (code, want) in rows {
        let got = crate::fields::apply_case_switch(code, ix.eval(code, at));
        assert_eq!(got, want, "{code}");
    }
}
