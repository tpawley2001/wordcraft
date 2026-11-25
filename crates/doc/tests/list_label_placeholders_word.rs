//! How a level's text (`w:lvlText`, ECMA-376 Part 1 §17.9.11) becomes the label, as Microsoft 365 Word draws it
//! (Word's own PDF, 2026-11-24): a two-level list, level 0 decimal from 12 with text `<%1>`, level 1 from 3.

use wordcraft_doc::numbering::{Counters, ListKind, Numbering};
use wordcraft_doc::section::NumFormat;

/// The labels of one paragraph on level 0 then one on level 1.
fn labels(l0: (NumFormat, &str), l1: (NumFormat, &str)) -> (String, String) {
    let mut n = Numbering::default();
    let id = n.add_list(ListKind::Numbered);
    let abs = n.nums.iter().find(|x| x.id == id).unwrap().abstract_id;
    let a = n.abstracts.iter_mut().find(|a| a.id == abs).unwrap();
    a.levels.truncate(2);
    (a.levels[0].format, a.levels[0].text, a.levels[0].start) = (l0.0, l0.1.to_string(), 12);
    (a.levels[1].format, a.levels[1].text, a.levels[1].start) = (l1.0, l1.1.to_string(), 3);
    let mut c = Counters::default();
    let first = c.next_label(&n, id, 0).map(|x| x.0).unwrap_or_default();
    let second = c.next_label(&n, id, 1).map(|x| x.0).unwrap_or_default();
    (first, second)
}

const DEC: (NumFormat, &str) = (NumFormat::Decimal, "<%1>");

#[test]
fn numbered_level_placeholders_match_word() {
    for (text, word) in
        [("[%1.%2]", "[12.c]"), ("{%3}", ""), ("%0x", ""), ("x%9", ""), ("5%x", "5%x"), ("% end", "% end"), ("%", "%"), ("a%%b", "a%%b")]
    {
        let (first, second) = labels(DEC, (NumFormat::LowerLetter, text));
        assert_eq!(first, "<12>", "{text}");
        assert_eq!(second, word, "level 1 text {text:?}");
    }
}

#[test]
fn bullet_level_placeholders_match_word() {
    for (text, word) in
        [("[%1.%2]", "[12.]"), ("{%3}", ""), ("%0x", ""), ("x%9", ""), ("5%x", "5%x"), ("% end", "% end"), ("%", "%"), ("a%%b", "a%%b")]
    {
        let (_, second) = labels(DEC, (NumFormat::Bullet, text));
        assert_eq!(second, word, "bullet level 1 text {text:?}");
    }
}

#[test]
fn bullet_levels_have_no_number_of_their_own() {
    assert_eq!(labels((NumFormat::Bullet, "<%1>"), (NumFormat::Bullet, "[%1.%2]")), ("<>".to_string(), "[.]".to_string()));
}

#[test]
fn a_plain_bullet_keeps_its_character() {
    assert_eq!(labels(DEC, (NumFormat::Bullet, "\u{F0B7}")).1, "\u{F0B7}");
}
