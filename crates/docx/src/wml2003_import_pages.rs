//! Facing-page and booklet settings from namespace-normalized Word 2003 XML.
use crate::xml::{El, Node};

/// Produce settings children only; the existing DOCX reader applies booklet limits
/// and reverse-booklet normalization when this preparatory converter is integrated.
pub(crate) fn convert(doc_pr: Option<&El>) -> Vec<Node> {
    // Match wordml2003's direct-settings budget, including unrecognized elements.
    const MAX_SETTINGS: usize = 256;
    doc_pr
        .into_iter()
        .flat_map(El::els)
        .take(MAX_SETTINGS)
        .filter_map(|setting| {
            let val = setting.attrs.iter().find(|(name, _)| name == "w:val").map(|(_, value)| value.as_str());
            let value = match setting.name.as_str() {
                "w:mirrorMargins"
                | "w:evenAndOddHeaders"
                | "w:gutterAtTop"
                | "w:bookFoldPrinting"
                | "w:bookFoldRevPrinting"
                | "w:printTwoOnOne" => match val {
                    None | Some("on" | "true" | "1") => "1".to_string(),
                    Some("off" | "false" | "0") => "0".to_string(),
                    _ => return None,
                },
                "w:bookFoldPrintingSheets" => val?.trim().parse::<u64>().ok()?.to_string(),
                _ => return None,
            };
            Some(Node::El(El { name: setting.name.clone(), attrs: vec![("w:val".into(), value)], kids: Vec::new() }))
        })
        .collect()
}
#[cfg(test)]
#[path = "tests_wml2003_import_pages.rs"]
mod tests;

#[cfg(test)]
mod validation_tests {
    use super::*;

    fn converted(body: &str) -> Vec<Node> {
        let input = format!(r#"<q:docPr xmlns:q="{}" xmlns:f="urn:foreign">{body}</q:docPr>"#, crate::flat::W2003_NS);
        let doc_pr = crate::xml::parse_ns(input.as_bytes(), &[("w", crate::flat::W2003_NS)]).unwrap();
        convert(Some(&doc_pr))
    }

    #[test]
    fn invalid_values_are_skipped_and_counts_are_not_capped() {
        for value in ["", "invalid", "-1", "18446744073709551616"] {
            assert!(converted(&format!(r#"<q:bookFoldPrintingSheets q:val="{value}"/>"#)).is_empty());
        }
        assert!(converted(r#"<q:bookFoldPrintingSheets/><q:mirrorMargins q:val="invalid"/>"#).is_empty());
        for value in ["0", "41", "18446744073709551615"] {
            let nodes = converted(&format!(r#"<q:bookFoldPrintingSheets q:val="{value}"/>"#));
            let Some(Node::El(setting)) = nodes.first() else { panic!("valid count was dropped") };
            assert_eq!(setting.attr("w:val"), Some(value));
        }
    }

    #[test]
    fn only_owned_direct_elements_and_attributes_are_emitted() {
        assert!(converted(r#"<f:mirrorMargins/><q:wrapper><q:gutterAtTop/></q:wrapper><q:compatSetting/>"#).is_empty());
        let nodes = converted(r#"<q:mirrorMargins q:val="off" f:extra="ignored"><q:gutterAtTop/></q:mirrorMargins>"#);
        let Some(Node::El(setting)) = nodes.first() else { panic!("flag was dropped") };
        assert_eq!(nodes.len(), 1);
        assert_eq!(setting.attrs, vec![("w:val".to_string(), "0".to_string())]);
        assert!(setting.kids.is_empty());
    }

    #[test]
    fn unknown_settings_count_towards_the_scan_budget() {
        let prefix = "<q:unknown/>".repeat(255);
        assert_eq!(converted(&format!("{prefix}<q:mirrorMargins/><q:gutterAtTop/>")).len(), 1);
        assert!(converted(&format!("{prefix}<q:unknown/><q:mirrorMargins/>")).is_empty());
    }
}
