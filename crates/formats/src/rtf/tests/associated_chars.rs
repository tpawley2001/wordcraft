//! RTF associated characters (RTF 1.9.1, "Special Characters"): `\chdate`, `\chtime`, `\chdpl`,
//! `\chdpa` and `\chpgn` open as DATE, TIME and PAGE fields, as Microsoft 365 Word opens them
//! (measured: `\chdpl` -> `DATE \@ "dddd, MMMM d, yyyy"`, `\chdpa` -> `DATE \@ "ddd, MMM d, yyyy"`,
//! `\chpgn` -> the page number in body and header), and `\webhidden` text stays web-hidden.

use super::*;
use wordcraft_doc::para::{InlineObject, OBJ, Paragraph};
use wordcraft_doc::{Document, PartKind};

fn open(body: &str) -> Document {
    import(format!(r"{{\rtf1\ansi\deff0{{\fonttbl{{\f0 Times New Roman;}}}}{body}}}").as_bytes()).unwrap()
}

/// Trimmed instructions of every simple field in `p`, in order.
fn instrs(p: &Paragraph) -> Vec<String> {
    p.objects_with_offsets()
        .filter_map(|(_, o)| if let InlineObject::Field { instr, .. } = o { Some(instr.trim().to_string()) } else { None })
        .collect()
}

/// The paragraph's text without its object placeholders.
fn plain(p: &Paragraph) -> String {
    p.text.chars().filter(|c| *c != OBJ).collect()
}

fn body_para(d: &Document, i: usize) -> &Paragraph {
    d.body[i].as_para().expect("paragraph")
}

const LINE: &str = r"\pard Date: \chdate  Time: \chtime  Long: \chdpl  Abbr: \chdpa  Pg: \chpgn  end.\par";

const WANT: [&str; 5] = ["DATE", "TIME", r#"DATE \@ "dddd, MMMM d, yyyy""#, r#"DATE \@ "ddd, MMM d, yyyy""#, "PAGE"];

#[test]
fn each_associated_character_opens_as_its_field() {
    let d = open(LINE);
    assert_eq!(instrs(body_para(&d, 0)), WANT);
}

#[test]
fn the_text_around_the_fields_is_kept() {
    let d = open(LINE);
    assert_eq!(plain(body_para(&d, 0)), "Date:  Time:  Long:  Abbr:  Pg:  end.");
}

#[test]
fn the_fields_sit_where_the_words_were() {
    let d = open(LINE);
    let p = body_para(&d, 0);
    let offs: Vec<usize> = p.objects_with_offsets().filter(|(_, o)| matches!(o, InlineObject::Field { .. })).map(|(k, _)| k).collect();
    // Byte offsets of the placeholders in the paragraph's text: each just after "Date: ", "Time: ", "Long: ", "Abbr: ", "Pg: ".
    let text = p.text.as_str();
    let want: Vec<usize> = ["Date: ", " Time: ", " Long: ", " Abbr: ", " Pg: "]
        .iter()
        .scan(0usize, |from, label| {
            let at = text[*from..].find(label).map(|i| *from + i + label.len())?;
            *from = at;
            Some(at)
        })
        .collect();
    assert_eq!(offs, want, "{text:?}");
}

#[test]
fn a_page_number_character_in_a_header_opens_as_a_page_field() {
    let d = open(r"{\header \pard\qc Page \chpgn  of doc\par}\pard Body.\par");
    let header: Vec<&Paragraph> =
        d.parts.values().filter(|p| p.kind == PartKind::Header).flat_map(|p| &p.blocks).filter_map(|b| b.as_para()).collect();
    assert!(header.iter().any(|p| instrs(p) == ["PAGE"] && plain(p) == "Page  of doc"), "{:?}", header.iter().map(|p| plain(p)).collect::<Vec<_>>());
    assert_eq!(body_para(&d, 0).text, "Body.");
}

#[test]
fn the_fields_are_not_locked_and_survive_export() {
    let d = open(LINE);
    for (_, o) in body_para(&d, 0).objects_with_offsets() {
        if let InlineObject::Field { locked, .. } = o {
            assert!(!locked);
        }
    }
    let back = import(export(&d).as_bytes()).unwrap();
    assert_eq!(instrs(body_para(&back, 0)), WANT);
    assert_eq!(plain(body_para(&back, 0)), "Date:  Time:  Long:  Abbr:  Pg:  end.");
}

#[test]
fn associated_characters_inside_a_field_instruction_are_not_doubled() {
    let d = open(r"\pard A {\field{\*\fldinst PAGE}{\fldrslt 3}} B\par");
    assert_eq!(instrs(body_para(&d, 0)), ["PAGE"]);
}

fn web_hidden_text(p: &Paragraph) -> Vec<&str> {
    p.run_ranges().filter(|(_, c)| c.web_hidden == Some(true)).map(|(r, _)| &p.text[r]).collect()
}

#[test]
fn web_hidden_text_is_kept_on_open_and_export() {
    let d = open(r"\pard D {\webhidden WH} E {\webhidden\webhidden0 NOT} F\par");
    let p = body_para(&d, 0);
    assert_eq!(p.text, "D WH E NOT F");
    assert_eq!(web_hidden_text(p), ["WH"]);
    let rtf = export(&d);
    assert!(rtf.contains(r"\webhidden"), "{rtf}");
    let back = import(rtf.as_bytes()).unwrap();
    assert_eq!(web_hidden_text(body_para(&back, 0)), ["WH"]);
}

#[test]
fn plain_resets_web_hidden() {
    let d = open(r"\pard\webhidden A\plain  B\par");
    assert_eq!(web_hidden_text(body_para(&d, 0)), ["A"]);
}
