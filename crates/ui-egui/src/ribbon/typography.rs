//! Home › Text Effects and Typography: the Number Styles, Ligatures and Stylistic Sets submenus'
//! rows, each `(label, props for format.set, checked)`, from `format.state`'s JSON.
//! Labels are the English catalog keys; a mixed selection (`null` in the state) checks nothing.
use serde_json::{Value, json};

/// Number Styles: Default, Proportional Lining, Tabular Lining, Proportional Old-style, Tabular Old-style.
pub(crate) fn number_style_items(state: &Value) -> Vec<(String, Value, bool)> {
    const ROWS: [(&str, &str, &str); 5] = [
        ("Default", "default", "default"),
        ("Proportional Lining", "proportional", "lining"),
        ("Tabular Lining", "tabular", "lining"),
        ("Proportional Old-style", "proportional", "oldStyle"),
        ("Tabular Old-style", "tabular", "oldStyle"),
    ];
    let spacing = state.get("numSpacing").and_then(Value::as_str);
    let form = state.get("numForm").and_then(Value::as_str);
    ROWS.iter()
        .map(|&(label, sp, fm)| (label.to_string(), json!({"numSpacing": sp, "numForm": fm}), spacing == Some(sp) && form == Some(fm)))
        .collect()
}

/// Ligatures: None, Standard Only, Standard and Contextual, Historical and Discretionary, All.
pub(crate) fn ligature_items(state: &Value) -> Vec<(String, Value, bool)> {
    // (label, `w14:ligatures` name, standard, contextual, historical, discretional)
    const ROWS: [(&str, &str, bool, bool, bool, bool); 5] = [
        ("None", "none", false, false, false, false),
        ("Standard Only", "standard", true, false, false, false),
        ("Standard and Contextual", "standardContextual", true, true, false, false),
        ("Historical and Discretionary", "historicalDiscretional", false, false, true, true),
        ("All", "all", true, true, true, true),
    ];
    let current = state.get("ligatures").and_then(Value::as_str);
    ROWS.iter()
        .map(|&(label, name, standard, contextual, historical, discretional)| {
            let props =
                json!({"ligatures": {"standard": standard, "contextual": contextual, "historical": historical, "discretional": discretional}});
            (label.to_string(), props, current == Some(name))
        })
        .collect()
}

/// Stylistic Sets: Default, then Stylistic Set 1 to 20.
pub(crate) fn stylistic_set_items(state: &Value) -> Vec<(String, Value, bool)> {
    let current = state.get("stylisticSet").and_then(Value::as_u64);
    std::iter::once(("Default".to_string(), json!({"stylisticSets": []}), current == Some(0)))
        .chain((1..=20u64).map(|n| (format!("Stylistic Set {n}"), json!({"stylisticSets": [{"id": n, "on": true}]}), current == Some(n))))
        .collect()
}

/// Use Contextual Alternates, a check item that toggles.
pub(crate) fn contextual_alternates_item(state: &Value) -> (String, Value, bool) {
    let on = state.get("contextualAlternates").and_then(Value::as_bool) == Some(true);
    ("Use Contextual Alternates".to_string(), json!({"contextualAlternates": !on}), on)
}
