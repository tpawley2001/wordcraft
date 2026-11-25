//! A heading that restarts its outline numbering (ODF 1.3 §19.863 `text:restart-numbering`,
//! §19.874 `text:start-value` on `text:h`, #7513), and list levels in the older
//! label-width-and-position mode (§19.880 `text:list-level-position-and-space-mode` absent or
//! `label-width-and-position`; `text:space-before` §19.858, `text:min-label-width` §19.857, #7386).

use crate::odt::tests::{NS_T, package};
use crate::odt::{export, import};
use wordcraft_doc::Document;
use wordcraft_doc::numbering::Counters;

const OUTLINE: &str = r#"<text:outline-style style:name="Outline"><text:outline-level-style text:level="1" style:num-format="1" style:num-suffix="."/><text:outline-level-style text:level="2" style:num-format="1" style:num-suffix="." text:display-levels="2"/></text:outline-style>"#;

fn open_headings(body: &str) -> Document {
    let styles = format!(
        r#"<office:document-styles {NS_T}><office:styles><style:style style:name="Standard" style:family="paragraph"/><style:style style:name="Heading_20_1" style:display-name="Heading 1" style:family="paragraph" style:default-outline-level="1"/><style:style style:name="Heading_20_2" style:display-name="Heading 2" style:family="paragraph" style:default-outline-level="2"/>{OUTLINE}</office:styles></office:document-styles>"#
    );
    let content =
        format!(r#"<office:document-content {NS_T}><office:body><office:text>{body}</office:text></office:body></office:document-content>"#);
    import(&package(&content, Some(&styles))).unwrap()
}

/// Every numbered paragraph's label, in document order, counted as Word counts them.
fn labels(d: &Document) -> Vec<String> {
    let mut c = Counters::default();
    d.body
        .iter()
        .filter_map(|b| b.as_para())
        .filter_map(|p| {
            let r = p.props.numbering.or_else(|| p.props.style.as_deref().and_then(|s| d.styles.para_style_props(s).0.numbering))?;
            c.next_label(&d.numbering, r.num, r.level).map(|(l, _)| l)
        })
        .collect()
}

fn h(level: u8, text: &str, attrs: &str) -> String {
    format!(r#"<text:h text:style-name="Heading_20_{level}" text:outline-level="{level}" {attrs}>{text}</text:h>"#)
}

fn restarted() -> String {
    [
        h(1, "One", ""),
        h(1, "Two", ""),
        h(1, "Eight", r#"text:restart-numbering="true" text:start-value="8""#),
        h(2, "Eight one", ""),
        h(1, "Nine", ""),
    ]
    .concat()
}

#[test]
fn headings_number_without_a_restart() {
    let d = open_headings(&[h(1, "One", ""), h(1, "Two", ""), h(2, "Two one", ""), h(1, "Three", "")].concat());
    assert_eq!(labels(&d), ["1.", "2.", "2.1.", "3."]);
}

#[test]
fn a_heading_restarts_its_numbering() {
    assert_eq!(labels(&open_headings(&restarted())), ["1.", "2.", "8.", "8.1.", "9."]);
}

#[test]
fn a_restart_without_a_start_value_counts_from_the_level_start() {
    let d = open_headings(&[h(1, "One", ""), h(1, "Two", ""), h(1, "Again", r#"text:restart-numbering="true""#), h(1, "Next", "")].concat());
    assert_eq!(labels(&d), ["1.", "2.", "1.", "2."]);
}

#[test]
fn a_heading_restart_survives_odt_save() {
    let d = open_headings(&restarted());
    let again = import(&export(&d).unwrap()).unwrap();
    assert_eq!(labels(&again), ["1.", "2.", "8.", "8.1.", "9."]);
}

#[test]
fn hostile_heading_start_values_are_bounded() {
    for v in ["99999999999", "-4", "x"] {
        let d = open_headings(&[h(1, "A", &format!(r#"text:restart-numbering="true" text:start-value="{v}""#)), h(1, "B", "")].concat());
        let l = labels(&d);
        assert_eq!(l.len(), 2, "{v}");
        let _ = export(&d).unwrap();
    }
}

fn open_list(level_props: &str) -> Document {
    let styles = format!(
        r#"<text:list-style style:name="L"><text:list-level-style-number text:level="1" style:num-format="1" style:num-suffix=".">{level_props}</text:list-level-style-number></text:list-style>"#
    );
    let content = format!(
        r#"<office:document-content {NS_T}><office:automatic-styles>{styles}</office:automatic-styles><office:body><office:text><text:list text:style-name="L"><text:list-item><text:p>Item</text:p></text:list-item></text:list></office:text></office:body></office:document-content>"#
    );
    import(&package(&content, None)).unwrap()
}

/// The first list paragraph's level: (indent, hanging), points, rounded to 0.01.
fn position(d: &Document) -> (f32, f32) {
    let p = d.body.iter().filter_map(|b| b.as_para()).next().unwrap();
    let n = p.props.numbering.expect("numbered");
    let lv = d.numbering.level(n.num, n.level).unwrap();
    let r = |v: f32| (v * 100.0).round() / 100.0;
    (r(lv.indent), r(lv.hanging))
}

#[test]
fn legacy_label_width_and_position_levels_are_placed() {
    // Text at space-before + min-label-width from the paragraph's indent; the label hangs by the
    // minimum label width. 0.37in + 0.61in = 70.56 pt, hanging 43.92 pt.
    let d = open_list(r#"<style:list-level-properties text:space-before="0.37in" text:min-label-width="0.61in"/>"#);
    assert_eq!(position(&d), (70.56, 43.92));
    // Only the label width changes: the text moves (0.37in + 1.03in = 100.8 pt).
    let d = open_list(r#"<style:list-level-properties text:space-before="0.37in" text:min-label-width="1.03in"/>"#);
    assert_eq!(position(&d), (100.8, 74.16));
    // The mode stated explicitly reads the same.
    let d = open_list(
        r#"<style:list-level-properties text:list-level-position-and-space-mode="label-width-and-position" text:space-before="0.25in" text:min-label-width="0.25in"/>"#,
    );
    assert_eq!(position(&d), (36.0, 18.0));
}

#[test]
fn label_alignment_mode_ignores_the_legacy_attributes() {
    let d = open_list(
        r#"<style:list-level-properties text:list-level-position-and-space-mode="label-alignment" text:space-before="1in" text:min-label-width="1in"><style:list-level-label-alignment text:label-followed-by="listtab" fo:text-indent="-0.25in" fo:margin-left="0.5in"/></style:list-level-properties>"#,
    );
    assert_eq!(position(&d), (36.0, 18.0));
}

#[test]
fn legacy_positions_survive_odt_save_and_hostile_lengths_are_bounded() {
    let d = open_list(r#"<style:list-level-properties text:space-before="0.37in" text:min-label-width="0.61in"/>"#);
    assert_eq!(position(&import(&export(&d).unwrap()).unwrap()), (70.56, 43.92));
    let d = open_list(r#"<style:list-level-properties text:space-before="1e30in" text:min-label-width="-5in"/>"#);
    let (indent, hanging) = position(&d);
    assert!(indent.is_finite() && hanging.is_finite() && indent.abs() <= 1584.0 && hanging.abs() <= 1584.0, "{indent} {hanging}");
}
