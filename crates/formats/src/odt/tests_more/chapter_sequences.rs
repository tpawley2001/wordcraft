//! Chapter-numbered sequences (ODF 1.3 `text:sequence-decl` with `text:display-outline-level` and
//! `text:separation-character`): a caption numbered `1-2` opens as Word's chapter caption,
//! `{ STYLEREF 1 \s }-{ SEQ Figure \* ARABIC \s 1 }`, and saves back as one chapter-numbered sequence (#7521).

use crate::odt::import;
use crate::odt::tests::{NS_T, content_of, export_model, package};
use wordcraft_doc::Document;
use wordcraft_doc::para::{InlineObject, OBJ};

/// Each paragraph's fields (code = result) and bookmarks ("[name", "]name"), in order.
fn items(d: &Document) -> Vec<Vec<String>> {
    d.body
        .iter()
        .filter_map(|b| b.as_para())
        .map(|p| {
            p.objects
                .iter()
                .filter_map(|o| match o {
                    InlineObject::Field { instr, result, .. } => Some(format!("{} = {result}", instr.trim())),
                    InlineObject::BookmarkStart { name } => Some(format!("[{name}")),
                    InlineObject::BookmarkEnd { name } => Some(format!("]{name}")),
                    _ => None,
                })
                .collect()
        })
        .collect()
}

/// Each paragraph's text without its object marks.
fn texts(d: &Document) -> Vec<String> {
    d.body.iter().filter_map(|b| b.as_para()).map(|p| p.text.chars().filter(|c| *c != OBJ).collect()).collect()
}

fn open(decls: &str, paras: &str) -> Document {
    let content = format!(
        r#"<office:document-content {NS_T}><office:body><office:text>
<text:sequence-decls>{decls}</text:sequence-decls>
{paras}
</office:text></office:body></office:document-content>"#
    );
    import(&package(&content, None)).unwrap()
}

const CHAPTERS: &str = r#"<text:h text:outline-level="1">One</text:h>
<text:p>Figure <text:sequence text:name="Figure" text:formula="ooow:Figure+1" style:num-format="1">1-1</text:sequence>: a cat</text:p>
<text:p>Figure <text:sequence text:name="Figure" text:formula="ooow:Figure+1" style:num-format="1">1-2</text:sequence>: a dog</text:p>
<text:h text:outline-level="1">Two</text:h>
<text:p>Figure <text:sequence text:name="Figure" text:formula="ooow:Figure+1" style:num-format="1">2-1</text:sequence>: a bird</text:p>"#;

const FIGURE_L1: &str = r#"<text:sequence-decl text:display-outline-level="1" text:name="Figure" text:separation-character="-"/>"#;

#[test]
fn a_chapter_numbered_sequence_opens_as_styleref_and_seq() {
    let d = open(FIGURE_L1, CHAPTERS);
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    assert_eq!(
        items(&d),
        [
            vec![],
            s(&[r"STYLEREF 1 \s = 1", r"SEQ Figure \* ARABIC \s 1 = 1"]),
            s(&[r"STYLEREF 1 \s = 1", r"SEQ Figure \* ARABIC \s 1 = 2"]),
            vec![],
            s(&[r"STYLEREF 1 \s = 2", r"SEQ Figure \* ARABIC \s 1 = 1"]),
        ]
    );
    // The separator is plain text between the two fields.
    assert_eq!(texts(&d), ["One", "Figure -: a cat", "Figure -: a dog", "Two", "Figure -: a bird"]);
}

#[test]
fn level_zero_and_undeclared_sequences_stay_one_seq() {
    let paras = r#"<text:p>Figure <text:sequence text:name="Figure" text:formula="ooow:Figure+1" style:num-format="1">3</text:sequence></text:p>
<text:p>Table <text:sequence text:name="Table" text:formula="ooow:Table+1" style:num-format="1">4</text:sequence></text:p>"#;
    let d = open(r#"<text:sequence-decl text:display-outline-level="0" text:name="Figure"/>"#, paras);
    assert_eq!(items(&d), [vec![r"SEQ Figure \* ARABIC = 3".to_string()], vec![r"SEQ Table \* ARABIC = 4".to_string()]]);
}

#[test]
fn the_separator_defaults_to_a_full_stop_and_the_level_is_kept() {
    let paras = r#"<text:p>Table <text:sequence text:name="Table" text:formula="ooow:Table+1" style:num-format="I">2.III</text:sequence></text:p>"#;
    let d = open(r#"<text:sequence-decl text:display-outline-level="2" text:name="Table"/>"#, paras);
    assert_eq!(items(&d), [vec![r"STYLEREF 2 \s = 2".to_string(), r"SEQ Table \* ROMAN \s 2 = III".to_string()]]);
    assert_eq!(texts(&d), ["Table ."]);
}

#[test]
fn a_named_sequence_bookmark_covers_the_chapter_number_too() {
    let paras = r#"<text:p>Figure <text:sequence text:ref-name="refFigure0" text:name="Figure" text:formula="ooow:Figure+1" style:num-format="1">1-1</text:sequence>: a cat</text:p>"#;
    let d = open(FIGURE_L1, paras);
    let got = items(&d).concat();
    let at = |s: &str| got.iter().position(|x| x == s).unwrap_or_else(|| panic!("{s} in {got:?}"));
    let (start, end) = (at("[refFigure0"), at("]refFigure0"));
    let (chapter, seq) = (at(r"STYLEREF 1 \s = 1"), at(r"SEQ Figure \* ARABIC \s 1 = 1"));
    assert!(start < chapter && chapter < seq && seq < end, "{got:?}");
}

#[test]
fn a_chapter_caption_saves_as_one_chapter_numbered_sequence() {
    let d = open(FIGURE_L1, CHAPTERS);
    let xml = content_of(&export_model(&d).unwrap());
    assert!(xml.contains(r#"text:display-outline-level="1""#), "{xml}");
    assert!(xml.contains(r#"text:separation-character="-""#), "{xml}");
    for v in ["1-1", "1-2", "2-1"] {
        assert!(xml.contains(&format!(">{v}</text:sequence>")), "{v}: {xml}");
    }
    // No separate chapter field for the prefix.
    assert!(!xml.contains("<text:chapter"), "{xml}");
    // And it opens again as it was.
    let again = import(&export_model(&d).unwrap()).unwrap();
    assert_eq!(items(&again), items(&d));
    assert_eq!(texts(&again), texts(&d));
}

#[test]
fn plain_sequences_still_save_at_level_zero() {
    let paras = r#"<text:p>Figure <text:sequence text:name="Figure" text:formula="ooow:Figure+1" style:num-format="1">3</text:sequence></text:p>"#;
    let d = open("", paras);
    let xml = content_of(&export_model(&d).unwrap());
    assert!(xml.contains(r#"text:display-outline-level="0""#), "{xml}");
    assert!(!xml.contains("text:separation-character"), "{xml}");
}
