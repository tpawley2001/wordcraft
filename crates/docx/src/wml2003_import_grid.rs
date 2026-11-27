//! Word 2003 XML drawing-grid settings mapped to modern settings children.
use crate::xml::{El, Node};

// Match the legacy settings converter's direct-child budget.
const MAX_SETTINGS: usize = 256;

pub(crate) fn convert(doc_pr: Option<&El>) -> Vec<Node> {
    doc_pr
        .into_iter()
        .flat_map(El::els)
        .take(MAX_SETTINGS)
        .filter_map(|setting| {
            let (name, value) = match setting.name.as_str() {
                "w:drawingGridHorizontalSpacing"
                | "w:drawingGridVerticalSpacing"
                | "w:displayHorizontalDrawingGridEvery"
                | "w:displayVerticalDrawingGridEvery"
                | "w:drawingGridHorizontalOrigin"
                | "w:drawingGridVerticalOrigin" => {
                    let value = setting.attr("w:val")?.trim().parse::<u32>().ok()?;
                    if value == 0 && matches!(setting.name.as_str(), "w:drawingGridHorizontalSpacing" | "w:drawingGridVerticalSpacing") {
                        return None;
                    }
                    (setting.name.as_str(), value.to_string())
                }
                "w:useMarginsForDrawingGridOrigin" => {
                    // ECMA-376 §17.15.1.41–47: enabled modern do-not-use-margins
                    // selects the page origin, so the legacy flag is inverted.
                    let value = match setting.attr("w:val") {
                        None | Some("on" | "true" | "1") => "false",
                        Some("off" | "false" | "0") => "true",
                        _ => return None,
                    };
                    ("w:doNotUseMarginsForDrawingGridOrigin", value.to_string())
                }
                _ => return None,
            };
            Some(Node::El(El { name: name.into(), attrs: vec![("w:val".into(), value)], kids: Vec::new() }))
        })
        .collect()
}
#[cfg(test)]
#[path = "tests_wml2003_import_grid.rs"]
mod tests;

#[cfg(test)]
mod validation_tests {
    use super::{MAX_SETTINGS, convert};
    use crate::xml::{El, Node};

    fn convert_body(body: &str) -> Vec<Node> {
        let input = format!(r#"<q:docPr xmlns:q="{}" xmlns:f="urn:foreign">{body}</q:docPr>"#, crate::flat::W2003_NS);
        let doc_pr = crate::xml::parse_ns(input.as_bytes(), &[("w", crate::flat::W2003_NS)]).unwrap();
        convert(Some(&doc_pr))
    }

    #[test]
    fn rejects_invalid_values_and_unowned_markup() {
        let output = convert_body(
            r#"<q:drawingGridHorizontalSpacing q:val="0"/>
            <q:drawingGridVerticalSpacing q:val="-1"/>
            <q:drawingGridHorizontalOrigin q:val="4294967296"/>
            <q:drawingGridVerticalOrigin q:val="1.5"/>
            <q:displayVerticalDrawingGridEvery q:val="invalid"/>
            <q:useMarginsForDrawingGridOrigin q:val="invalid"/>
            <f:drawingGridHorizontalOrigin q:val="20"/>
            <q:wrapper><q:drawingGridVerticalOrigin q:val="20"/></q:wrapper>
            <q:compatSetting q:val="20"/>
            <q:displayHorizontalDrawingGridEvery f:val="20"/>
            <q:drawingGridHorizontalOrigin q:val="0" f:extra="discard">
                <q:compatSetting q:val="discard"/>
            </q:drawingGridHorizontalOrigin>"#,
        );
        assert_eq!(
            output,
            vec![Node::El(El { name: "w:drawingGridHorizontalOrigin".into(), attrs: vec![("w:val".into(), "0".into())], kids: Vec::new() })]
        );
    }

    #[test]
    fn limits_scan_even_when_earlier_settings_are_unowned() {
        let setting = "<q:useMarginsForDrawingGridOrigin/>";
        let before_limit = format!("{}{setting}", "<q:unowned/>".repeat(MAX_SETTINGS - 1));
        let expected = vec![Node::El(El {
            name: "w:doNotUseMarginsForDrawingGridOrigin".into(),
            attrs: vec![("w:val".into(), "false".into())],
            kids: Vec::new(),
        })];
        assert_eq!(convert_body(&before_limit), expected);
        let after_limit = format!("<q:unowned/>{before_limit}");
        assert!(convert_body(&after_limit).is_empty());
    }
}
