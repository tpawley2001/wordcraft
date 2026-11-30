//! Which entry a drop-down form field (`w:ddList`, ECMA-376 §17.16.9) shows when its `w:result`
//! or `w:default` points past its entries, as measured in Microsoft 365 Word (2026-11-30): an
//! out-of-range result is ignored, then the default decides; a default past the list but at most
//! 24 shows nothing, a default of 25 or more shows the first entry. All markup is synthetic.

use wordcraft_doc::legacy_form::LegacyForm;

fn ff(result: Option<usize>, default: Option<usize>, n: usize) -> String {
    let r = result.map(|v| format!(r#"<w:result w:val="{v}"/>"#)).unwrap_or_default();
    let d = default.map(|v| format!(r#"<w:default w:val="{v}"/>"#)).unwrap_or_default();
    let names = ["one", "two", "three"];
    let e: String =
        (0..n).map(|i| format!(r#"<w:listEntry w:val="{}"/>"#, names.get(i).map_or_else(|| format!("E{i:02}"), |s| (*s).to_string()))).collect();
    format!(r#"<w:ffData><w:name w:val="L"/><w:enabled/><w:calcOnExit w:val="0"/><w:ddList>{r}{d}{e}</w:ddList></w:ffData>"#)
}

fn shown(result: Option<usize>, default: Option<usize>, n: usize) -> String {
    let form = LegacyForm::parse(&ff(result, default, n)).expect("a drop-down");
    assert!(matches!(form, LegacyForm::DropDown { .. }));
    form.shown_text().unwrap_or("").to_string()
}

#[test]
fn in_range_result_and_default_are_unchanged() {
    // | result | default | entries | Word shows |
    for (result, default, n, want) in
        [(None, None, 3, "one"), (Some(1), None, 3, "two"), (None, Some(2), 3, "three"), (Some(0), Some(2), 3, "one"), (None, Some(3), 25, "E03")]
    {
        assert_eq!(shown(result, default, n), want, "result {result:?} default {default:?} n {n}");
    }
}

#[test]
fn default_past_the_list_up_to_24_shows_nothing() {
    for (default, n) in [(3, 3), (5, 3), (24, 3)] {
        assert_eq!(shown(None, Some(default), n), "", "default {default} n {n}");
    }
}

#[test]
fn default_of_25_or_more_shows_the_first_entry() {
    for (default, n) in [(25, 3), (26, 3), (30, 25)] {
        assert_eq!(shown(None, Some(default), n), "one", "default {default} n {n}");
    }
}

#[test]
fn out_of_range_result_falls_back_to_the_default() {
    // | result | default | Word shows |
    for (result, default, want) in [(5, None, "one"), (30, None, "one"), (5, Some(1), "two"), (3, Some(2), "three")] {
        assert_eq!(shown(Some(result), default, 3), want, "result {result} default {default:?}");
    }
}
