//! Home › Text Effects and Typography: the Number Styles, Ligatures and Stylistic Sets submenus'
//! rows, each `(label, props for format.set, checked)`, from `format.state`'s JSON.
use serde_json::Value;

/// Number Styles: Default, Proportional Lining, Tabular Lining, Proportional Old-style, Tabular Old-style.
pub(crate) fn number_style_items(_state: &Value) -> Vec<(String, Value, bool)> {
    Vec::new()
}

/// Ligatures: None, Standard Only, Standard and Contextual, Historical and Discretionary, All.
pub(crate) fn ligature_items(_state: &Value) -> Vec<(String, Value, bool)> {
    Vec::new()
}

/// Stylistic Sets: Default, then Stylistic Set 1 to 20.
pub(crate) fn stylistic_set_items(_state: &Value) -> Vec<(String, Value, bool)> {
    Vec::new()
}

/// Use Contextual Alternates, a check item that toggles.
pub(crate) fn contextual_alternates_item(_state: &Value) -> (String, Value, bool) {
    (String::new(), Value::Null, false)
}
