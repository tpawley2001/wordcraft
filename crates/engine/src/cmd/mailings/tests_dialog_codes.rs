//! Insert Address Block and Insert Greeting Line: the codes their choices make, and
//! `mailings.previewField`, which shows them for a recipient as a merge would.
use super::merge::greeting;
use super::*;
use crate::cmd::references::FieldCode;

fn session() -> Session {
    let mut s = Session::new(Document::new());
    let fields = ["Title", "First Name", "Last Name", "Suffix", "Company", "Address 1", "City", "State", "ZIP Code", "Country or Region"];
    let rows = [
        ["Mr", "Joshua", "Randall", "Jr.", "Contoso", "1 Main St", "Springfield", "IL", "62701", "United States"],
        ["Ms", "Ana", "Silva", "", "", "2 Rua A", "Lisboa", "", "1000", "Portugal"],
    ];
    s.run("mailings.recipients", &json!({"fields": fields, "rows": rows})).unwrap();
    s
}

fn preview(s: &mut Session, code: &str, record: u64) -> String {
    let v = s.run("mailings.previewField", &json!({"code": code, "record": record})).unwrap();
    v["text"].as_str().unwrap().to_string()
}

/// The field codes in the body, in order.
fn codes(s: &Session) -> Vec<String> {
    let (doc, body) = (&s.doc, StoryRef::Body);
    doc.para_paths(body)
        .into_iter()
        .filter_map(|p| doc.para(body, &p).cloned())
        .flat_map(|p| p.objects)
        .filter_map(|o| if let InlineObject::Field { instr, .. } = o { Some(instr) } else { None })
        .collect()
}

#[test]
fn default_greeting_code_is_unchanged() {
    let mut s = Session::new(Document::new());
    s.run("mailings.greetingLine", &json!({})).unwrap();
    assert_eq!(codes(&s), [GreetingLineChoice::default().code()]);
    assert_eq!(GreetingLineChoice::default().format(), DEFAULT_GREETING_FORMAT);
}

#[test]
fn greeting_preview_formats() {
    let mut s = session();
    let code = GreetingLineChoice::default().code();
    let shown = preview(&mut s, &code, 1);
    assert_eq!(shown, greeting(&s, 0, &FieldCode::parse(&code)));
    let title = &s.merge.rows[0][0];
    assert_eq!(shown, format!("Dear {title} Randall,"));
    let pick = |salutation: &str, name: &str, punctuation: &str| GreetingLineChoice {
        salutation: GREETING_SALUTATIONS.iter().position(|(l, _)| *l == salutation).unwrap(),
        name: GREETING_NAMES.iter().position(|(l, _)| *l == name).unwrap(),
        punctuation: GREETING_PUNCTUATION.iter().position(|(l, _)| *l == punctuation).unwrap(),
        invalid: 0,
    };
    let to = pick("To", "Joshua", ":");
    assert!(to.format().contains("<<_BEFORE_ To >><<_FIRST0_>><<_AFTER_ :>>"));
    assert_eq!(preview(&mut s, &to.code(), 1), "To Joshua:");
    assert_eq!(preview(&mut s, &pick("(none)", "Joshua Randall Jr.", "(none)").code(), 1), "Joshua Randall Jr.");
    // Every name the dialog offers is one the field shows, not the invalid-name greeting (the
    // list has no Nickname column, so the nickname formats have nothing to show).
    for name in (0..GREETING_NAMES.len()).filter(|n| !GREETING_NAMES[*n].1.contains("_NICK0_")) {
        let c = GreetingLineChoice { name, ..GreetingLineChoice::default() };
        assert_ne!(preview(&mut s, &c.code(), 1), c.alt(), "{}", GREETING_NAMES[name].0);
    }
}

#[test]
fn address_preview_country_rules() {
    let mut s = session();
    let lines = |s: &mut Session, c: &AddressBlockChoice, r: u64| preview(s, &c.code(), r).lines().map(str::to_string).collect::<Vec<_>>();
    let only_foreign = AddressBlockChoice::default();
    let first = lines(&mut s, &only_foreign, 1);
    assert!(first.first().is_some_and(|l| l.contains("Joshua") && l.contains("Randall")), "{first:?}");
    assert!(first.iter().any(|l| l.contains("Contoso")) && first.iter().any(|l| l.contains("Springfield")), "{first:?}");
    assert!(!first.iter().any(|l| l.contains("United States")), "{first:?}");
    assert_eq!(lines(&mut s, &only_foreign, 2).last().map(String::as_str), Some("Portugal"));
    let never = AddressBlockChoice { country: 0, ..AddressBlockChoice::default() };
    assert!(!preview(&mut s, &never.code(), 1).contains("United States"));
    assert!(!preview(&mut s, &never.code(), 2).contains("Portugal"));
    let always = AddressBlockChoice { country: 1, ..AddressBlockChoice::default() };
    assert!(preview(&mut s, &always.code(), 1).ends_with("United States"));
    assert!(preview(&mut s, &always.code(), 2).ends_with("Portugal"));
    let no_postal = AddressBlockChoice { postal: false, ..AddressBlockChoice::default() };
    let with_company = lines(&mut s, &no_postal, 1);
    assert_eq!(with_company.len(), 2, "{with_company:?}");
    assert!(with_company.get(1).is_some_and(|l| l == "Contoso"));
    let without_company = lines(&mut s, &no_postal, 2);
    assert_eq!(without_company.len(), 1, "{without_company:?}");
}

#[test]
fn address_block_destination_switch() {
    for destination in [true, false] {
        let mut s = Session::new(Document::new());
        let choice = AddressBlockChoice { destination, ..AddressBlockChoice::default() };
        s.run("mailings.addressBlock", &choice.params()).unwrap();
        let code = codes(&s).pop().unwrap();
        assert_eq!(code, choice.code());
        assert_eq!(FieldCode::parse(&code).switches.iter().any(|(c, _)| *c == 'd'), destination, "{code}");
    }
}

#[test]
fn preview_field_rejects_other_fields() {
    let mut s = session();
    for code in ["MERGEFIELD City", "DATE", ""] {
        assert!(matches!(s.run("mailings.previewField", &json!({"code": code})), Err(CmdError::Params(_))), "{code}");
    }
}

#[test]
fn preview_without_recipients_is_empty() {
    let mut s = Session::new(Document::new());
    for code in [AddressBlockChoice::default().code(), GreetingLineChoice::default().code()] {
        assert_eq!(s.run("mailings.previewField", &json!({"code": code})).unwrap(), json!({"text": ""}));
    }
}
