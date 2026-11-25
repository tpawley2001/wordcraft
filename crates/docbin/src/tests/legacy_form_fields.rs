//! Legacy form fields (`FORMTEXT`, `FORMCHECKBOX`, `FORMDROPDOWN`) keep their settings (#7339):
//! the `U+0001` character in the field code with sprmCFData points at a `NilPICFAndBinData` in
//! the Data stream ([MS-DOC] §2.9.158) whose binary data is an `FFData` (§2.9.78, bits §2.9.79).
//! The reader turns it into the field's `w:ffData` XML (ECMA-376 Part 1 §17.16.17), kept in
//! `InlineObject::Field::form`, as the DOCX reader keeps it.

use wordcraft_doc::legacy_form::LegacyForm;
use wordcraft_doc::para::InlineObject;

use super::{StructSpec, grpprl, read, struct_doc, structured_spec};

const PIC_LOCATION: u16 = 0x6A03;
const F_DATA: u16 = 0x0806;
const F_SPEC: u16 = 0x0855;

/// An `Xstz`: length, UTF-16 characters, a 0 terminator.
fn xstz(s: &str) -> Vec<u8> {
    let u: Vec<u16> = s.encode_utf16().collect();
    let mut v = (u.len() as u16).to_le_bytes().to_vec();
    for c in u {
        v.extend_from_slice(&c.to_le_bytes());
    }
    v.extend_from_slice(&0u16.to_le_bytes());
    v
}

/// An extended `STTB` of plain strings (no extra data).
fn sttb(items: &[&str]) -> Vec<u8> {
    let mut v = 0xFFFFu16.to_le_bytes().to_vec();
    v.extend_from_slice(&(items.len() as u16).to_le_bytes());
    v.extend_from_slice(&0u16.to_le_bytes());
    for s in items {
        let u: Vec<u16> = s.encode_utf16().collect();
        v.extend_from_slice(&(u.len() as u16).to_le_bytes());
        for c in u {
            v.extend_from_slice(&c.to_le_bytes());
        }
    }
    v
}

#[derive(Default)]
struct Ff {
    /// 0 text, 1 check box, 2 drop-down.
    kind: u16,
    res: u16,
    own_help: bool,
    own_stat: bool,
    prot: bool,
    size_auto: bool,
    txt_type: u16,
    recalc: bool,
    cch: u16,
    hps: u16,
    name: &'static str,
    text_def: &'static str,
    def: u16,
    format: &'static str,
    help: &'static str,
    stat: &'static str,
    entry: &'static str,
    exit: &'static str,
    entries: Vec<&'static str>,
}

/// The `FFData` bytes for `f`.
fn ffdata(f: &Ff) -> Vec<u8> {
    let bits = f.kind
        | (f.res << 2)
        | (u16::from(f.own_help) << 7)
        | (u16::from(f.own_stat) << 8)
        | (u16::from(f.prot) << 9)
        | (u16::from(f.size_auto) << 10)
        | (f.txt_type << 11)
        | (u16::from(f.recalc) << 14)
        | (u16::from(f.kind == 2) << 15);
    let mut v = 0xFFFF_FFFFu32.to_le_bytes().to_vec();
    v.extend_from_slice(&bits.to_le_bytes());
    v.extend_from_slice(&f.cch.to_le_bytes());
    v.extend_from_slice(&f.hps.to_le_bytes());
    v.extend(xstz(f.name));
    if f.kind == 0 {
        v.extend(xstz(f.text_def));
    } else {
        v.extend_from_slice(&f.def.to_le_bytes());
    }
    for s in [f.format, f.help, f.stat, f.entry, f.exit] {
        v.extend(xstz(s));
    }
    if f.kind == 2 {
        v.extend(sttb(&f.entries));
    }
    v
}

/// `bin` wrapped as a `NilPICFAndBinData`: lcb, cbHeader 0x44, 62 zero bytes, the data.
fn nil_picf(bin: &[u8]) -> Vec<u8> {
    let mut v = vec![0u8; 0x44];
    v[0..4].copy_from_slice(&((0x44 + bin.len()) as u32).to_le_bytes());
    v[4..6].copy_from_slice(&0x44u16.to_le_bytes());
    v.extend_from_slice(bin);
    v
}

/// A paragraph holding one form field of type `code` whose code `U+0001` points at `data`
/// (offset 0 of the Data stream), result `result`.
fn form_doc(code: &'static str, result: &'static str, data: Vec<u8>) -> Vec<u8> {
    let text: &'static str = Box::leak(format!("\u{13} {code} \u{1}\u{14}{result}\u{15}\r").into_boxed_str());
    let one = (code.chars().count() + 3) as u32;
    let spec = StructSpec {
        text,
        data_stream: data,
        chpx_runs: vec![
            (0, Vec::new()),
            (one, grpprl(&[(F_SPEC, &[1]), (F_DATA, &[1]), (PIC_LOCATION, &0u32.to_le_bytes())])),
            (one + 1, Vec::new()),
        ],
        ..structured_spec(text, text.chars().count() as u32)
    };
    struct_doc(&spec)
}

/// The `form` (raw `w:ffData`) of the first field in the body, and the field's code.
fn form_of(doc: &[u8]) -> (String, String) {
    let d = read(doc).expect("opens");
    d.body
        .iter()
        .filter_map(|b| b.as_para())
        .flat_map(|p| p.objects.iter())
        .find_map(|o| match o {
            InlineObject::Field { instr, form, .. } => Some((form.clone(), instr.clone())),
            _ => None,
        })
        .expect("a field")
}

fn has(xml: &str, frag: &str) {
    assert!(xml.contains(frag), "missing {frag} in {xml}");
}

#[test]
fn a_text_form_field_keeps_name_default_length_format_help_status_and_macros() {
    let f = Ff {
        kind: 0,
        own_help: true,
        own_stat: true,
        recalc: true,
        cch: 40,
        name: "Name1",
        text_def: "Type here",
        format: "Uppercase",
        help: "Help me",
        stat: "Status line",
        entry: "MacroIn",
        exit: "MacroOut",
        ..Ff::default()
    };
    let (form, instr) = form_of(&form_doc("FORMTEXT", "Type here", nil_picf(&ffdata(&f))));
    assert!(instr.contains("FORMTEXT"), "{instr:?}");
    assert!(form.starts_with("<w:ffData>") && form.ends_with("</w:ffData>"), "{form}");
    has(&form, r#"<w:name w:val="Name1"/>"#);
    has(&form, "<w:enabled/>");
    has(&form, "<w:calcOnExit/>");
    has(&form, r#"<w:entryMacro w:val="MacroIn"/>"#);
    has(&form, r#"<w:exitMacro w:val="MacroOut"/>"#);
    has(&form, r#"<w:helpText w:type="text" w:val="Help me"/>"#);
    has(&form, r#"<w:statusText w:type="text" w:val="Status line"/>"#);
    has(&form, r#"<w:textInput><w:default w:val="Type here"/><w:maxLength w:val="40"/><w:format w:val="Uppercase"/></w:textInput>"#);
    assert_eq!(LegacyForm::parse(&form), Some(LegacyForm::Text { name: "Name1".into(), max_len: Some(40) }));
}

#[test]
fn text_form_field_types_and_a_protected_field() {
    // (iTypeTxt, textDef, expected w:type, expected default)
    let cases = [
        (1u16, "", Some("number"), None),
        (2, "", Some("date"), None),
        (3, "", Some("currentDate"), None),
        (4, "", Some("currentTime"), None),
        (5, "=A+B", Some("calculated"), Some("=A+B")),
        (0, "", None, None),
    ];
    for (t, def, ty, default) in cases {
        let f = Ff { kind: 0, txt_type: t, prot: true, name: "T", text_def: def, ..Ff::default() };
        let (form, _) = form_of(&form_doc("FORMTEXT", "x", nil_picf(&ffdata(&f))));
        has(&form, r#"<w:enabled w:val="0"/>"#);
        match ty {
            Some(ty) => has(&form, &format!(r#"<w:textInput><w:type w:val="{ty}"/>"#)),
            None => assert!(!form.contains("<w:type"), "regular text writes no type: {form}"),
        }
        match default {
            Some(d) => has(&form, &format!(r#"<w:default w:val="{d}"/>"#)),
            None => assert!(!form.contains("<w:default"), "an empty default is left out: {form}"),
        }
        assert!(!form.contains("<w:helpText") && !form.contains("<w:statusText") && !form.contains("Macro"), "{form}");
    }
}

#[test]
fn check_boxes_keep_size_default_and_state() {
    // Explicit 12 pt size, default off, checked.
    let f = Ff { kind: 1, res: 1, hps: 24, name: "Check1", def: 0, ..Ff::default() };
    let (form, _) = form_of(&form_doc("FORMCHECKBOX", "", nil_picf(&ffdata(&f))));
    has(&form, r#"<w:checkBox><w:size w:val="24"/><w:default w:val="0"/><w:checked/></w:checkBox>"#);
    assert_eq!(LegacyForm::parse(&form), Some(LegacyForm::CheckBox { name: "Check1".into(), checked: true, size: Some(12.0) }));
    // Size follows the text, default on, state undefined (25): no w:checked, so the default shows.
    let f = Ff { kind: 1, res: 25, size_auto: true, hps: 20, name: "Check2", def: 1, ..Ff::default() };
    let (form, _) = form_of(&form_doc("FORMCHECKBOX", "", nil_picf(&ffdata(&f))));
    has(&form, r#"<w:checkBox><w:sizeAuto/><w:default w:val="1"/></w:checkBox>"#);
    assert_eq!(LegacyForm::parse(&form), Some(LegacyForm::CheckBox { name: "Check2".into(), checked: true, size: None }));
    // Checked state 0 against a default of 1: w:checked w:val="0".
    let f = Ff { kind: 1, res: 0, hps: 20, name: "Check3", def: 1, ..Ff::default() };
    let (form, _) = form_of(&form_doc("FORMCHECKBOX", "", nil_picf(&ffdata(&f))));
    has(&form, r#"<w:default w:val="1"/><w:checked w:val="0"/>"#);
    assert_eq!(LegacyForm::parse(&form), Some(LegacyForm::CheckBox { name: "Check3".into(), checked: false, size: Some(10.0) }));
}

#[test]
fn drop_downs_keep_entries_default_and_selection_escaped() {
    let f = Ff { kind: 2, res: 1, name: "List1", def: 0, entries: vec!["Alpha", "B & C", "<x>"], ..Ff::default() };
    let (form, _) = form_of(&form_doc("FORMDROPDOWN", "B & C", nil_picf(&ffdata(&f))));
    has(
        &form,
        r#"<w:ddList><w:result w:val="1"/><w:default w:val="0"/><w:listEntry w:val="Alpha"/><w:listEntry w:val="B &amp; C"/><w:listEntry w:val="&lt;x&gt;"/></w:ddList>"#,
    );
    assert_eq!(
        LegacyForm::parse(&form),
        Some(LegacyForm::DropDown { name: "List1".into(), entries: vec!["Alpha".into(), "B & C".into(), "<x>".into()], selected: 1 })
    );
    // Selection undefined (25): no w:result.
    let f = Ff { kind: 2, res: 25, name: "List2", def: 1, entries: vec!["A", "B"], ..Ff::default() };
    let (form, _) = form_of(&form_doc("FORMDROPDOWN", "B", nil_picf(&ffdata(&f))));
    assert!(!form.contains("<w:result"), "{form}");
    has(&form, r#"<w:ddList><w:default w:val="1"/>"#);
}

#[test]
fn bad_form_data_keeps_the_field_without_settings() {
    let good = ffdata(&Ff { kind: 2, res: 0, name: "L", entries: vec!["A", "B"], ..Ff::default() });
    let mut wrong_version = good.clone();
    wrong_version[0] = 0;
    let truncated = good[..good.len() - 3].to_vec();
    let mut huge_name = good.clone();
    huge_name[10..12].copy_from_slice(&0xFFFFu16.to_le_bytes());
    let mut past_end = nil_picf(&good);
    past_end[0..4].copy_from_slice(&0x7FFF_FFF0u32.to_le_bytes());
    let mut bad_header = nil_picf(&good);
    bad_header[4..6].copy_from_slice(&0x7FFFu16.to_le_bytes());
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("wrong version", nil_picf(&wrong_version)),
        ("truncated", nil_picf(&truncated)),
        ("name length past the end", nil_picf(&huge_name)),
        ("lcb past the stream", past_end),
        ("cbHeader past the stream", bad_header),
        ("empty Data stream", Vec::new()),
    ];
    for (what, data) in cases {
        let (form, instr) = form_of(&form_doc("FORMDROPDOWN", "A", data));
        assert!(instr.contains("FORMDROPDOWN"), "{what}: {instr:?}");
        assert_eq!(form, "", "{what}: no settings are made up");
    }
}

#[test]
fn a_field_that_is_not_a_form_field_keeps_no_form_data() {
    let f = Ff { kind: 0, name: "N", ..Ff::default() };
    let (form, instr) = form_of(&form_doc("REF bm", "x", nil_picf(&ffdata(&f))));
    assert!(instr.contains("REF"), "{instr:?}");
    assert_eq!(form, "");
}
