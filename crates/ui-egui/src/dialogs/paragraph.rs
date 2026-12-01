use super::{BTreeSet, Dialog, MeasureExt, Ui, Value, WordApp, json};
use std::cell::Cell;

/// The Paragraph dialog's outline level for body text (the model's `outline_level` 9).
pub(super) const BODY_LEVEL: u8 = 9;

/// The Outline level box's entries, in Word's order: Body Text, then Level 1 .. Level 9.
pub(super) const OUTLINE_LEVELS: [&str; 10] =
    ["Body Text", "Level 1", "Level 2", "Level 3", "Level 4", "Level 5", "Level 6", "Level 7", "Level 8", "Level 9"];

/// The Outline level box's entry for a model level (0..8 = Level 1..9, 9 = Body Text).
pub(super) fn outline_entry(level: u8) -> usize {
    if level < 9 { usize::from(level) + 1 } else { 0 }
}

/// Whether `style` is one of the built-in headings (`Heading1` .. `Heading9`), whose outline
/// level comes from the style and is greyed in the Paragraph dialog, as in Word.
pub(super) fn is_builtin_heading(style: Option<&str>) -> bool {
    style.and_then(|s| s.strip_prefix("Heading")).is_some_and(|n| n.len() == 1 && matches!(n.as_bytes().first(), Some(b'1'..=b'9')))
}

/// The Paragraph dialog as one paragraph's formatting fills it, on page `tab`; `style` is the
/// paragraph's own style id.
pub(super) fn paragraph_dialog(rp: &wordcraft_doc::resolve::ResolvedPara, style: Option<&str>, tab: u8) -> Dialog {
    let (line_rule, line_at) = line_box(rp.line_spacing);
    let (vl, vr) = rp.visual_indents();
    let unit = crate::options::unit().pt_per_unit();
    // Indents in characters show as characters (`2 ch`), the rest in the measurement unit.
    let [start, end, first] = rp.indent_chars;
    let (cl, cr) = if rp.bidi { (end, start) } else { (start, end) };
    let shown = |chars: f32, pt: f32| if chars != 0.0 { chars } else { pt / unit };
    Dialog::Paragraph {
        rtl: rp.bidi,
        align: match (rp.align, rp.kashida) {
            (wordcraft_doc::props::Align::Justify, Some(k)) => kashida_value(k).to_string(),
            _ => format!("{:?}", rp.align.visual(rp.bidi)).to_lowercase(),
        },
        left: shown(cl, vl),
        right: shown(cr, vr),
        first: shown(first, rp.indent_first),
        chars: [cl, cr, first].map(|c| c != 0.0),
        before: rp.space_before,
        after: rp.space_after,
        line_rule,
        line_at,
        keep_next: rp.keep_next,
        keep_lines: rp.keep_lines,
        page_break: rp.page_break_before,
        widow: rp.widow_control,
        tab,
        outline: rp.outline_level.filter(|l| *l < 9).unwrap_or(9),
        outline_fixed: is_builtin_heading(style),
        asian: [rp.kinsoku, rp.word_wrap, rp.overflow_punct, rp.top_line_punct, rp.auto_space_de, rp.auto_space_dn],
        text_align: rp.text_alignment.unwrap_or(wordcraft_doc::props::TextAlignment::Auto),
        opts: [rp.mirror_indents, rp.contextual_spacing, rp.suppress_line_numbers, rp.suppress_hyphens, rp.adjust_right_indent, rp.snap_to_grid],
        collapsed: rp.collapsed,
        start: serde_json::Map::new(),
        mixed: BTreeSet::new(),
    }
}

/// The indent fields as `para.set` names them, left, right and first line: the length (points)
/// and the characters.
const INDENTS: [(&str, &str); 3] = [("left", "leftChars"), ("right", "rightChars"), ("indentFirst", "indentFirstChars")];

/// The Alignment box's entries as `(value, English label)`: Left, Center, Right and Justify, then
/// Word's Arabic Justify Low, Justify Medium and Justify High when the paragraph reads right to
/// left, the editing language is written in Arabic script, or the paragraph already has a level.
pub(super) fn alignment_choices(rtl: bool, editing_lang: Option<&str>, current: &str) -> Vec<(&'static str, &'static str)> {
    let mut choices = vec![("left", "Left"), ("center", "Center"), ("right", "Right"), ("justify", "Justify")];
    let arabic_script = editing_lang.is_some_and(|l| {
        let primary = l.split(['-', '_']).next().unwrap_or("").to_ascii_lowercase();
        matches!(primary.as_str(), "ar" | "fa" | "ur" | "ps" | "sd" | "ug" | "ckb")
    });
    if rtl || arabic_script || KASHIDA_ALIGNS.iter().any(|(v, _, _)| *v == current) {
        choices.extend(KASHIDA_ALIGNS.iter().map(|(v, l, _)| (*v, *l)));
    }
    choices
}

/// The Alignment box's kashida entries: value, English label and `ParaProps.kashida` level.
const KASHIDA_ALIGNS: [(&str, &str, &str); 3] =
    [("justifyLow", "Justify Low", "low"), ("justifyMedium", "Justify Medium", "medium"), ("justifyHigh", "Justify High", "high")];

/// The Alignment box's value for a justified paragraph's kashida level.
fn kashida_value(k: wordcraft_doc::props::Kashida) -> &'static str {
    use wordcraft_doc::props::Kashida;
    match k {
        Kashida::Low => "justifyLow",
        Kashida::Medium => "justifyMedium",
        Kashida::High => "justifyHigh",
    }
}

/// The Paragraph dialog's fields as `para.set` takes them: `align`, `left` and `right` as seen
/// on the page (its `onPage`), the rest as paragraph properties. An indent in characters is just
/// those (`leftChars`); one in a length also clears the characters (`leftChars: 0`), as they
/// would win over it. No characters (`0 ch`) is no indent, a length of 0, so it replaces one in
/// points too.
pub(super) fn para_fields(d: &Dialog) -> serde_json::Map<String, Value> {
    let Dialog::Paragraph {
        rtl,
        align,
        left,
        right,
        first,
        chars,
        before,
        after,
        line_rule,
        line_at,
        keep_next,
        keep_lines,
        page_break,
        widow,
        asian,
        text_align,
        opts,
        outline,
        outline_fixed,
        collapsed,
        mixed,
        ..
    } = d
    else {
        return serde_json::Map::new();
    };
    let unit = crate::options::unit().pt_per_unit();
    let [kinsoku, word_wrap, overflow, top_line, de, dn] = asian;
    let [mirror, contextual, no_numbers, no_hyphens, adjust_right, snap] = opts;
    // Justify Low, Medium and High justify the paragraph and set its kashida level; any other
    // alignment clears the level, unless the box is blank (the paragraphs differ) and untouched.
    let kashida = KASHIDA_ALIGNS.iter().find(|(v, _, _)| v == align).map(|(_, _, level)| *level);
    let align = if kashida.is_some() { "justify" } else { align.as_str() };
    let fields = json!({
        "bidi": rtl, "align": align,
        "spaceBefore": before, "spaceAfter": after, "lineSpacing": line_spacing(*line_rule, *line_at),
        "keepNext": keep_next, "keepLines": keep_lines, "pageBreakBefore": page_break, "widowControl": widow,
        "mirrorIndents": mirror, "contextualSpacing": contextual, "suppressLineNumbers": no_numbers, "suppressHyphens": no_hyphens,
        "adjustRightIndent": adjust_right, "snapToGrid": snap,
        "kinsoku": kinsoku, "wordWrap": word_wrap, "overflowPunct": overflow, "topLinePunct": top_line, "autoSpaceDE": de, "autoSpaceDN": dn,
        "textAlignment": text_align.ooxml(),
        "collapsed": collapsed,
    });
    let mut fields = match fields {
        Value::Object(m) => m,
        _ => serde_json::Map::new(),
    };
    // A greyed box (a built-in heading's level) never sends another heading level; Body Text
    // set over it (only programmatically: the box is greyed) takes the paragraph out of the
    // outline, and so out of folding (#1745).
    for (((length, in_chars), value), is_chars) in INDENTS.iter().zip([left, right, first]).zip(chars) {
        if *is_chars && *value != 0.0 {
            fields.insert(in_chars.to_string(), json!(*value));
        } else {
            let pt = if *is_chars { 0.0 } else { *value * unit };
            fields.insert(length.to_string(), json!(pt));
            fields.insert(in_chars.to_string(), json!(0.0));
        }
    }
    if !mixed.contains("align") {
        fields.insert("kashida".into(), json!(kashida));
    }
    if !outline_fixed || *outline >= BODY_LEVEL {
        fields.insert("outlineLevel".into(), json!((*outline).min(BODY_LEVEL)));
    }
    fields
}

/// The Text alignment box's entries, in Word's order, with their `w:textAlignment` values.
pub(super) const TEXT_ALIGNMENTS: [(wordcraft_doc::props::TextAlignment, &str); 5] = {
    use wordcraft_doc::props::TextAlignment as T;
    [(T::Top, "Top"), (T::Center, "Centered"), (T::Baseline, "Baseline"), (T::Bottom, "Bottom"), (T::Auto, "Auto")]
};

/// Pick `value` (`"auto"`, `"top"`, `"center"`, `"baseline"` or `"bottom"`) in Asian Typography's
/// Text alignment box, as picking it in the list does; any other value changes nothing.
#[cfg(test)]
pub(super) fn set_text_alignment(d: &mut Dialog, value: &str) {
    if let (Dialog::Paragraph { text_align, mixed, .. }, Some(t)) = (d, wordcraft_doc::props::TextAlignment::from_ooxml(value)) {
        *text_align = t;
        mixed.remove("textAlignment");
    }
}

/// Asian Typography's Text alignment box. While the selected paragraphs differ it shows blank,
/// and OK leaves each its own until an entry is picked.
pub(super) fn text_alignment_box(ui: &mut Ui, text_align: &mut wordcraft_doc::props::TextAlignment, mixed: &mut BTreeSet<String>) {
    ui.horizontal(|ui| {
        let label = ui.label(tl!("Text alignment:"));
        let blank = mixed.contains("textAlignment");
        let shown = if blank { "" } else { TEXT_ALIGNMENTS.iter().find(|(t, _)| t == text_align).map_or("", |(_, l)| tl!(l)) };
        let combo = craft_ui::ComboBox::from_id_salt("para_text_alignment").selected_text(shown).show_ui(ui, |ui| {
            for (t, l) in TEXT_ALIGNMENTS {
                if ui.selectable_label(!blank && *text_align == t, tl!(l)).clicked() {
                    *text_align = t;
                    mixed.remove("textAlignment");
                }
            }
        });
        combo.response.labelled_by(label.id);
    });
}

/// The Line spacing box's entries, in Word's order: the index is the dialog's `line_rule`.
pub(super) const LINE_RULES: [&str; 6] = ["Single", "1.5 lines", "Double", "At least", "Exactly", "Multiple"];
pub(super) const LINE_AT_LEAST: u8 = 3;
pub(super) const LINE_EXACTLY: u8 = 4;
pub(super) const LINE_MULTIPLE: u8 = 5;

/// The Line spacing box's entry and the At box's value for a paragraph's line spacing: 1, 1.5
/// and 2 lines have entries of their own, any other multiple is Multiple with At in lines.
pub(super) fn line_box(spacing: wordcraft_doc::props::LineSpacing) -> (u8, f32) {
    use wordcraft_doc::props::LineSpacing;
    match spacing {
        LineSpacing::Multiple(m) => {
            let rule = [1.0, 1.5, 2.0].iter().position(|x| (m - x).abs() < 1e-4).and_then(|i| u8::try_from(i).ok());
            (rule.unwrap_or(LINE_MULTIPLE), m)
        }
        LineSpacing::AtLeast(pt) => (LINE_AT_LEAST, pt),
        LineSpacing::Exactly(pt) => (LINE_EXACTLY, pt),
    }
}

/// Whether the At box holds points (At least, Exactly) rather than lines.
pub(super) fn line_in_points(rule: u8) -> bool {
    matches!(rule, LINE_AT_LEAST | LINE_EXACTLY)
}

/// `lineSpacing` as `para.set` takes it for the Line spacing entry `rule` and the At value, kept
/// to the ranges Word's At box allows (ECMA-376 §17.3.1.33 `w:line`, `w:lineRule`).
pub(super) fn line_spacing(rule: u8, at: f32) -> Value {
    let (rule, value) = match rule {
        0 => ("multiple", 1.0),
        1 => ("multiple", 1.5),
        2 => ("multiple", 2.0),
        LINE_AT_LEAST => ("atLeast", at.clamp(0.0, 1584.0)),
        LINE_EXACTLY => ("exactly", at.clamp(0.7, 1584.0)),
        _ => ("multiple", at.clamp(0.06, 132.0)),
    };
    json!({"rule": rule, "value": value})
}

/// Pick `rule` in the Line spacing box: a points rule after a lines one starts At at Word's
/// 12 pt, Multiple after another rule at 3 lines.
pub(super) fn pick_line_rule(rule: &mut u8, at: &mut f32, picked: u8, was_shown: bool) {
    let before = if was_shown { Some(*rule) } else { None };
    if line_in_points(picked) && !before.is_some_and(line_in_points) {
        *at = 12.0;
    } else if picked == LINE_MULTIPLE && before != Some(LINE_MULTIPLE) {
        *at = 3.0;
    }
    *rule = picked;
}

/// The Paragraph dialog's Line spacing and At boxes. While the selected paragraphs differ in
/// line spacing both show blank, and OK leaves each its own until a rule is picked.
pub(super) fn line_spacing_boxes(ui: &mut Ui, rule: &mut u8, at: &mut f32, mixed: &mut BTreeSet<String>, label: &egui::Response) {
    let blank = mixed.contains("lineSpacing");
    let shown = if blank { "" } else { LINE_RULES.get(usize::from(*rule)).map_or("", |l| tl!(l)) };
    let combo = craft_ui::ComboBox::from_id_salt("para_line_rule").selected_text(shown).show_ui(ui, |ui| {
        for (k, l) in (0u8..).zip(LINE_RULES) {
            if ui.selectable_label(!blank && *rule == k, tl!(l)).clicked() {
                pick_line_rule(rule, at, k, !blank);
                mixed.remove("lineSpacing");
            }
        }
    });
    combo.response.labelled_by(label.id);
    let at_label = ui.label(tl!("At:"));
    let enabled = !blank && (line_in_points(*rule) || *rule == LINE_MULTIPLE);
    let field = if line_in_points(*rule) {
        egui::DragValue::new(at).speed(1.0).range(0.0..=1584.0).clamp_existing_to_range(false)
    } else {
        egui::DragValue::new(at).speed(0.05).range(0.06..=132.0).clamp_existing_to_range(false)
    };
    let field = if !enabled {
        field.custom_formatter(|_, _| String::new())
    } else if !line_in_points(*rule) {
        field
    } else if crate::rtl::on() {
        field.suffix(format!("{} {RLM}", tl!("pt")))
    } else {
        field.suffix(format!(" {}", tl!("pt")))
    };
    ui.add_enabled(enabled, field).labelled_by(at_label.id);
}

/// The Paragraph dialog's number boxes in points (spacing).
#[derive(Clone, Copy)]
pub(super) enum ParaNumber {
    Points,
}

/// The right-to-left mark.
const RLM: char = '\u{200F}';

/// A Paragraph dialog number box for the field `key`. While the selected paragraphs differ in
/// it, it shows nothing, not even the unit, until a value is typed or dragged in.
pub(super) fn para_number(ui: &mut Ui, value: &mut f32, kind: ParaNumber, key: &str, mixed: &mut BTreeSet<String>, label: &egui::Response) {
    let blank = mixed.contains(key);
    // A value from the document outside the range stays until edited.
    let field = match kind {
        ParaNumber::Points => egui::DragValue::new(value).speed(1.0).range(0.0..=1584.0).clamp_existing_to_range(false),
    };
    let field = match kind {
        _ if blank => field.custom_formatter(|_, _| String::new()),
        // Right to left, the unit's space goes after the word and a right-to-left mark closes it: a
        // plain leading space between the digits and an Arabic unit is drawn with no width.
        ParaNumber::Points if crate::rtl::on() => field.suffix(format!("{} {RLM}", tl!("pt"))),
        ParaNumber::Points => field.suffix(format!(" {}", tl!("pt"))),
    };
    if ui.add(field).labelled_by(label.id).changed() {
        mixed.remove(key);
    }
}

/// The most characters an indent box takes, Word's (`para.indents` keeps to it too).
const MAX_INDENT_CHARS: f32 = 327.67;

/// What an indent box reads from typed text: characters (`2 ch`, or a number alone while the box
/// shows characters) or a length in `unit`. `typed` says which it read, so the box can switch.
fn indent_parser<'a>(was_chars: bool, unit: wordcraft_geom::Unit, typed: &'a Cell<Option<bool>>) -> impl Fn(&str) -> Option<f64> + 'a {
    move |text: &str| {
        if let Some(n) = crate::options::parse_chars(text, was_chars) {
            typed.set(Some(true));
            return Some(n);
        }
        let n = crate::options::parse_length(text, unit)?;
        typed.set(Some(false));
        Some(n)
    }
}

/// A Paragraph dialog indent box, indent `i` of [`INDENTS`]: a length in the measurement unit,
/// or characters when `in_chars` (`2 ch`, Word's unit for East Asian indents, one character
/// being the font size). A value typed in the other unit (`2 ch`, `1 cm`) switches the box; a
/// number alone stays in its unit. While the selected paragraphs differ in it, it shows nothing,
/// not even the unit, until a value is typed or dragged in.
pub(super) fn para_indent(ui: &mut Ui, value: &mut f32, in_chars: &mut bool, i: usize, mixed: &mut BTreeSet<String>, label: &egui::Response) {
    let Some(&(length, chars)) = INDENTS.get(i) else { return };
    let unit = crate::options::unit();
    let blank = mixed.contains(length) || mixed.contains(chars);
    let was_chars = *in_chars;
    // The unit of the text the box read this frame, if it read any.
    let typed = Cell::new(None);
    let field = egui::DragValue::new(value).max_decimals(2);
    let field = match was_chars {
        _ if blank => field.measure_blank(unit),
        true => field.speed(0.1).measure_chars(),
        false => field.speed(3.6 / unit.pt_per_unit()).measure(unit),
    };
    let changed = ui.add(field.custom_parser(indent_parser(was_chars, unit, &typed))).labelled_by(label.id).changed();
    if let Some(now) = typed.get() {
        *in_chars = now;
    }
    if changed || typed.get().is_some() {
        mixed.remove(length);
        mixed.remove(chars);
    }
}

/// The Paragraph dialog's Special box and its By value, as in Word: the first-line indent
/// `first` (in the measurement unit, or in characters when `in_chars`) is a First line indent
/// when above 0 and a Hanging one when below. Picking First line or Hanging from (none), or while
/// the selected paragraphs differ, starts it at half an inch as Word does; switching between the
/// two keeps By. By takes characters too (`2 ch`), as the First line box does.
pub(super) fn para_special(r: &mut crate::rtl::Cells, first: &mut f32, in_chars: &mut bool, mixed: &mut BTreeSet<String>) {
    const SPECIAL: [&str; 3] = ["(none)", "First line", "Hanging"];
    let unit = crate::options::unit();
    let kind_of = |first: f32| {
        if first > 0.0 {
            1
        } else if first < 0.0 {
            2
        } else {
            0
        }
    };
    let is_blank = |mixed: &BTreeSet<String>| mixed.contains("indentFirst") || mixed.contains("indentFirstChars");
    let touched = |mixed: &mut BTreeSet<String>| {
        mixed.remove("indentFirst");
        mixed.remove("indentFirstChars");
    };
    let blank = is_blank(mixed);
    let kind = kind_of(*first);
    let special_label = r.cell(|ui| ui.label(tl!("Special:")));
    let shown = if blank { "" } else { tl!(SPECIAL[kind]) };
    r.cell(|ui| {
        let combo = craft_ui::ComboBox::from_id_salt("para_special").selected_text(shown).show_ui(ui, |ui| {
            for (k, l) in SPECIAL.into_iter().enumerate() {
                if ui.selectable_label(!blank && k == kind, tl!(l)).clicked() && (blank || k != kind) {
                    let by = if blank || kind == 0 {
                        *in_chars = false;
                        36.0 / unit.pt_per_unit()
                    } else {
                        first.abs()
                    };
                    *first = [0.0, by, -by][k];
                    touched(mixed);
                }
            }
        });
        combo.response.labelled_by(special_label.id);
    });
    // A kind just picked counts from this frame on.
    let (blank, kind) = (is_blank(mixed), kind_of(*first));
    let by_label = r.cell(|ui| ui.label(tl!("By:")));
    r.cell(|ui| {
        if blank || kind == 0 {
            // Nothing to set until Special says which way.
            let mut none = 0.0;
            ui.add_enabled(false, egui::DragValue::new(&mut none).measure_blank(unit)).labelled_by(by_label.id);
        } else {
            // Typed values count once committed: the 0 of "0.25" would otherwise turn Special
            // to (none) and disable the box mid-typing.
            let mut by = first.abs();
            let was_chars = *in_chars;
            let typed = Cell::new(None);
            // By stops at 0 when dragged down instead of turning negative for a frame (which the
            // `abs` below would flip back), and at Word's 22" (or its most characters).
            let (speed, max) = if was_chars { (0.1, MAX_INDENT_CHARS) } else { (3.6 / unit.pt_per_unit(), 1584.0 / unit.pt_per_unit()) };
            let field = egui::DragValue::new(&mut by)
                .speed(speed)
                .range(0.0..=max)
                .clamp_existing_to_range(false)
                .max_decimals(2)
                .update_while_editing(false);
            let field = if was_chars { field.measure_chars() } else { field.measure(unit) };
            if ui.add(field.custom_parser(indent_parser(was_chars, unit, &typed))).labelled_by(by_label.id).changed() {
                touched(mixed);
            }
            if let Some(now) = typed.get() {
                *in_chars = now;
            }
            *first = if kind == 2 { -by.abs() } else { by.abs() };
        }
    });
}

/// A Paragraph dialog check box for the field `key`. While the selected paragraphs differ in
/// it, it shows as neither on nor off, and a click turns it on for all of them.
pub(super) fn para_check(ui: &mut Ui, on: &mut bool, text: &str, key: &str, mixed: &mut BTreeSet<String>) {
    if !mixed.contains(key) {
        ui.checkbox(on, text);
    } else if ui.add(egui::Checkbox::new(&mut false, text).indeterminate(true)).clicked() {
        *on = true;
        mixed.remove(key);
    }
}

/// The Paragraph dialog's OK, as one `para.set` and so one undo step (#1346): the fields that
/// differ from what every selected paragraph had when it opened, not the blank ones, which
/// stay as each paragraph has them. The alignment and indents are as seen on the page, so a
/// new direction keeps them where the dialog shows them.
pub(super) fn apply_paragraph(app: &mut WordApp, d: &Dialog) {
    let Dialog::Paragraph { start, mixed, .. } = d else { return };
    let fields = para_fields(d);
    let turned = !mixed.contains("bidi") && fields.get("bidi") != start.get("bidi");
    // "Collapsed by default" is greyed for body text: what it shows isn't sent then (#1745).
    let body_text = matches!(d, Dialog::Paragraph { outline, .. } if *outline >= BODY_LEVEL) || mixed.contains("outlineLevel");
    let (mut props, mut page) = (serde_json::Map::new(), serde_json::Map::new());
    for (k, v) in fields {
        let on_page = matches!(k.as_str(), "align" | "left" | "right" | "leftChars" | "rightChars");
        if mixed.contains(&k) || (start.get(&k) == Some(&v) && !(turned && on_page)) || (k == "collapsed" && body_text) {
            continue;
        }
        if on_page {
            page.insert(k, v);
        } else {
            props.insert(k, v);
        }
    }
    if !props.is_empty() || !page.is_empty() {
        let _ = app.run("para.set", json!({"props": props, "onPage": page}));
    }
}
