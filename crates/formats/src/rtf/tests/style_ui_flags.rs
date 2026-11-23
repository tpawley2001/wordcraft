//! A style's user-interface flags through RTF (RTF 1.9.1, "Style sheet"): `\sautoupd`
//! (Automatically update), `\ssemihidden`, `\sunhideused` and `\shidden` each land in their own
//! model field and are written back. Expected values measured in Microsoft 365 Word: it saves
//! `\shidden` as `w:hidden` alone and `\ssemihidden` as `w:semiHidden` alone.

use super::*;
use wordcraft_doc::Document;
use wordcraft_doc::styles::Style;

fn open(stylesheet: &str) -> Document {
    import(
        format!(r"{{\rtf1\ansi\deff0{{\fonttbl{{\f0 Times New Roman;}}}}{{\stylesheet{{\s0 Normal;}}{stylesheet}}}\pard\s20 One\par\pard\s0 Two\par}}")
            .as_bytes(),
    )
    .unwrap()
}

/// (auto_redefine, semi_hidden, unhide_when_used, hidden_everywhere, hidden)
fn flags(s: &Style) -> (bool, bool, bool, bool, bool) {
    (s.auto_redefine, s.semi_hidden, s.unhide_when_used, s.hidden_everywhere, s.hidden)
}

fn style<'a>(d: &'a Document, id: &str) -> &'a Style {
    d.styles.get(id).unwrap_or_else(|| panic!("style {id}"))
}

const SHEET: &str = r"{\s20\sautoupd\sbasedon0 AutoUp;}{\s21\sunhideused\ssemihidden\sbasedon0 SemiUnhide;}{\s22\shidden\sbasedon0 HiddenAll;}{\s23\ssemihidden\sbasedon0 SemiOnly;}{\*\cs24\additive\ssemihidden\sunhideused Quiet Char;}";

/// (style id, auto_redefine, semi_hidden, unhide_when_used, hidden_everywhere, hidden)
const EXPECTED: [(&str, (bool, bool, bool, bool, bool)); 5] = [
    ("AutoUp", (true, false, false, false, false)),
    ("SemiUnhide", (false, true, true, false, true)),
    ("HiddenAll", (false, false, false, true, true)),
    ("SemiOnly", (false, true, false, false, true)),
    ("QuietChar", (false, true, true, false, true)),
];

#[test]
fn each_style_flag_is_read_into_its_own_field() {
    let d = open(SHEET);
    for (id, want) in EXPECTED {
        assert_eq!(flags(style(&d, id)), want, "{id}");
    }
}

#[test]
fn a_zero_parameter_turns_a_flag_off() {
    let d = open(r"{\s20\sautoupd0\shidden0\ssemihidden0\sunhideused0\sbasedon0 Off;}");
    assert_eq!(flags(style(&d, "Off")), (false, false, false, false, false));
}

#[test]
fn export_writes_each_flag_once_and_import_reads_them_back() {
    let d = open(SHEET);
    let rtf = export(&d);
    let entry = |name: &str| -> String {
        let end = rtf.find(&format!(" {name};}}")).unwrap_or_else(|| panic!("{name} entry in {rtf}"));
        let start = rtf[..end].rfind('{').unwrap();
        rtf[start..end].to_string()
    };
    let auto = entry("AutoUp");
    assert!(auto.contains(r"\sautoupd"), "{auto}");
    assert!(!auto.contains("hidden") && !auto.contains("unhide"), "{auto}");
    let hidden = entry("HiddenAll");
    assert!(hidden.contains(r"\shidden"), "{hidden}");
    assert!(!hidden.contains(r"\ssemihidden") && !hidden.contains(r"\sunhideused"), "{hidden}");
    let semi = entry("SemiOnly");
    assert_eq!(semi.matches(r"\ssemihidden").count(), 1, "{semi}");
    assert!(!semi.contains(r"\sunhideused") && !semi.contains(r"\shidden"), "{semi}");
    let both = entry("SemiUnhide");
    assert_eq!(both.matches(r"\ssemihidden").count(), 1, "{both}");
    assert_eq!(both.matches(r"\sunhideused").count(), 1, "{both}");
    let back = import(rtf.as_bytes()).unwrap();
    for (id, want) in EXPECTED {
        assert_eq!(flags(style(&back, id)), want, "{id} after export");
    }
}

#[test]
fn a_style_hidden_without_a_visibility_flag_exports_semi_hidden_and_unhide_when_used() {
    let mut d = open(r"{\s20\sbasedon0 Plain Hidden;}");
    let id = "PlainHidden";
    let s = std::sync::Arc::make_mut(&mut d.styles).get_mut(id).expect("style PlainHidden");
    s.hidden = true;
    let rtf = export(&d);
    let end = rtf.find(" Plain Hidden;}").expect("entry");
    let entry = &rtf[rtf[..end].rfind('{').unwrap()..end];
    assert!(entry.contains(r"\ssemihidden") && entry.contains(r"\sunhideused"), "{entry}");
    assert!(!entry.contains(r"\shidden"), "{entry}");
}
