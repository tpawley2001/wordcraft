use serde_json::json;
use wordcraft_doc::{InlineObject, StoryRef};
use wordcraft_engine::Session;

use super::*;
use crate::Services;

fn app(text: &str) -> WordApp {
    WordApp::new(Session::new(wordcraft_doc::Document::from_text(text)), Services::default())
}

fn form(a: &WordApp) -> RefsDialog {
    match &a.dialog {
        Some(Dialog::Refs(d)) => (**d).clone(),
        d => panic!("no references dialog: {d:?}"),
    }
}

fn instrs(a: &WordApp) -> Vec<String> {
    let doc = &a.session.doc;
    doc.para_paths(StoryRef::Body)
        .iter()
        .filter_map(|p| doc.para(StoryRef::Body, p))
        .flat_map(|p| p.objects.iter())
        .filter_map(|o| match o {
            InlineObject::Field { instr, .. } => Some(instr.clone()),
            _ => None,
        })
        .collect()
}

/// #402: Insert Caption opens the dialog; a new label is kept with the interface settings,
/// and Numbering's chapter options become `STYLEREF` and `SEQ … \s` fields.
#[test]
fn caption_dialog_numbers_with_chapters() {
    let mut a = app("Results\nA chart");
    a.run("select.text", json!({"text": "Results"})).unwrap();
    a.run("styles.apply", json!({"style": "Heading 1"})).unwrap();
    a.run("select.text", json!({"text": "A chart"})).unwrap();
    assert_eq!(a.run("references.caption", json!({})).unwrap(), json!({"pending": "caption"}));
    let RefsDialog::Caption(mut f) = form(&a) else { panic!() };
    assert_eq!((f.label.as_str(), f.labels.len()), ("Figure", 3));
    // New Label…, then Numbering… with a chapter number.
    f.new_label = "Plate".into();
    a.dialog = None;
    a.ui.caption_labels.push(f.new_label.clone());
    f.label = "Plate".into();
    f.format = "ALPHABETIC".into();
    f.chapter = true;
    f.separator = ".".into();
    f.text = "Growth".into();
    assert_eq!(f.preview(), "Plate 1.A");
    a.run("references.caption", f.params()).unwrap();
    assert!(instrs(&a).contains(&"SEQ Plate \\* ALPHABETIC \\s 1".to_string()), "{:?}", instrs(&a));
    assert!(a.session.doc.plain_text(StoryRef::Body).contains("Plate 1.A: Growth"));
    // The label is offered next time and saved with the preferences.
    assert!(CaptionForm::read(&a).labels.contains(&"Plate".to_string()));
    assert_eq!(a.prefs().caption_labels, vec!["Plate".to_string()]);
}

#[test]
fn caption_preview_matches_the_inserted_sequence_after_changing_label() {
    let mut a = app("Results\nA chart\nAnother chart");
    a.ui.caption_labels.push("Plate".into());
    a.run("select.text", json!({"text": "Results"})).unwrap();
    a.run("styles.apply", json!({"style": "Heading 1"})).unwrap();
    a.run("select.text", json!({"text": "A chart"})).unwrap();
    a.run("references.caption", json!({"label": "Plate", "text": "First chart", "chapter": 1, "separator": ".", "format": "ALPHABETIC"})).unwrap();
    a.run("select.text", json!({"text": "Another chart"})).unwrap();

    let mut f = CaptionForm::read(&a);
    f.label = "Figure".into();
    f.format = "ALPHABETIC".into();
    f.chapter = true;
    f.separator = ".".into();
    f.prepare(&a);
    assert_eq!(f.preview(), "Figure 1.A");

    f.label = "Plate".into();
    f.text = "Second chart".into();
    let before = a.session.doc.plain_text(StoryRef::Body);
    let selection = a.session.sel.clone();
    f.prepare(&a);
    let prefix = f.preview();
    assert_eq!(prefix, "Plate 1.B");
    assert_eq!(a.session.doc.plain_text(StoryRef::Body), before);
    assert_eq!(a.session.sel, selection);
    a.run("references.caption", f.params()).unwrap();
    assert!(a.session.doc.plain_text(StoryRef::Body).contains(&format!("{prefix}: Second chart")));
}

/// #9312: Caption Numbering's example is the number the caption gets with the chosen format and
/// chapter numbering, not a fixed `1`.
#[test]
fn numbering_form_prepare_computes_real_next_caption_example() {
    use egui_kittest::kittest::Queryable;
    let mut a = app("Results\nA chart\nAnother chart");
    a.ui.caption_labels.push("Plate".into());
    a.run("select.text", json!({"text": "Results"})).unwrap();
    a.run("styles.apply", json!({"style": "Heading 1"})).unwrap();
    a.run("select.text", json!({"text": "A chart"})).unwrap();
    a.run("references.caption", json!({"label": "Plate", "text": "First chart", "chapter": 1, "separator": ".", "format": "ALPHABETIC"})).unwrap();
    a.run("select.text", json!({"text": "Another chart"})).unwrap();

    let mut f = CaptionForm::read(&a);
    f.label = "Plate".into();
    f.format = "ALPHABETIC".into();
    f.chapter = true;
    f.separator = ".".into();
    f.prepare(&a);
    assert_eq!(f.preview(), "Plate 1.B");

    // Opening Numbering… with a form that has not been numbered yet: its example is computed.
    let mut g = CaptionForm::read(&a);
    g.label = "Plate".into();
    g.format = "ALPHABETIC".into();
    g.chapter = true;
    g.separator = ".".into();
    a.dialog = Some(Dialog::Refs(Box::new(RefsDialog::CaptionNumbering { was: Box::new(g.clone()), form: g })));
    let mut h = egui_kittest::Harness::builder().with_size(vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(4);
    h.get_by_label("Example: Plate 1.B");
}

/// #3120: Insert Caption picks the label used last, and saves it with the preferences.
#[test]
fn caption_dialog_remembers_the_last_label() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    let mut a = app("A chart\nA photo");
    a.ui.caption_labels.push("Diagram".into());
    a.run("select.text", json!({"text": "A chart"})).unwrap();
    a.run("references.caption", json!({})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(4);
    h.get_by_value("Figure").click();
    h.run_steps(3);
    h.get_by_label("Diagram").click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run_steps(3);
    assert!(h.state().dialog.is_none(), "OK closes the dialog");
    assert!(h.state().session.doc.plain_text(StoryRef::Body).contains("Diagram 1"));
    h.state_mut().run("select.text", json!({"text": "A photo"})).unwrap();
    h.state_mut().run("references.caption", json!({})).unwrap();
    h.run_steps(4);
    h.get_by_value("Diagram");
    assert_eq!(h.state().prefs().last_caption_label, "Diagram");
    // In a table it is still Table; a deleted label falls back to Figure.
    let a = h.state_mut();
    a.run("insert.table", json!({"rows": 1, "cols": 2})).unwrap();
    assert_eq!(CaptionForm::read(a).label, "Table");
    a.run("select.text", json!({"text": "A chart"})).unwrap();
    a.ui.caption_labels.clear();
    assert_eq!(CaptionForm::read(a).label, "Figure");
}

/// #916: Cross-reference from the ribbon opens a dialog listing the targets of each type
/// (equation captions too) and inserts a `REF` field to the one picked.
#[test]
fn cross_reference_dialog_lists_targets_and_inserts_a_ref_field() {
    let mut a = app("Kilns\nE=mc2\nSee ");
    a.run("select.text", json!({"text": "Kilns"})).unwrap();
    a.run("styles.apply", json!({"style": "Heading 1"})).unwrap();
    a.run("select.text", json!({"text": "E=mc2"})).unwrap();
    a.run("references.caption", json!({"label": "Equation", "text": "energy"})).unwrap();
    a.run("caret.docEnd", json!({})).unwrap();
    assert_eq!(a.run("insert.crossReference", json!({})).unwrap(), json!({"pending": "crossReference"}));
    let RefsDialog::CrossRef(f) = form(&a) else { panic!() };
    assert_eq!((f.targets.clone(), f.selected), (vec!["Kilns".to_string()], Some(0)));
    let mut f = CrossRefForm::read(&a, "equation");
    assert_eq!(f.targets, vec!["Equation 1: energy".to_string()]);
    f.show = "number".into();
    a.dialog = None;
    a.run("insert.crossReference", f.params().unwrap()).unwrap();
    assert!(instrs(&a).iter().any(|i| i.starts_with("REF _Ref")), "{:?}", instrs(&a));
    assert!(a.session.doc.plain_text(StoryRef::Body).ends_with("See Equation 1"));
    // Nothing to pick: nothing to insert.
    assert_eq!(CrossRefForm::read(&a, "table").params(), None);
}

/// #2940: a label made with Insert Caption › New Label is a Reference type of the
/// Cross-reference dialog, whether the document has a caption with it yet or came with one.
#[test]
fn cross_reference_dialog_offers_custom_caption_labels() {
    let mut a = app("Rock\nSee ");
    let types = |a: &WordApp| ref_types(a).into_iter().map(|(v, _)| v).collect::<Vec<_>>();
    assert_eq!(types(&a), ["numbered", "heading", "bookmark", "footnote", "endnote", "equation", "figure", "table"]);
    // Made in the Caption dialog but not used yet: listed, with nothing to pick.
    a.ui.caption_labels.push("Plate".into());
    assert!(types(&a).contains(&"label:Plate".to_string()));
    assert_eq!(CrossRefForm::read(&a, "label:Plate").params(), None);
    // A document's own captions bring theirs, once, and Figure stays the built-in one.
    a.ui.caption_labels.clear();
    a.run("select.text", json!({"text": "Rock"})).unwrap();
    a.run("references.caption", json!({"label": "Specimen", "text": "A rock"})).unwrap();
    a.run("caret.docEnd", json!({})).unwrap();
    a.run("references.caption", json!({"label": "Figure", "text": "Another"})).unwrap();
    let t = types(&a);
    assert_eq!(t.iter().filter(|v| v.as_str() == "label:Specimen").count(), 1, "{t:?}");
    assert!(!t.iter().any(|v| v == "label:Figure"), "{t:?}");
    let mut f = CrossRefForm::read(&a, "label:Specimen");
    assert_eq!(f.targets, vec!["Specimen 1: A rock".to_string()]);
    f.show = "number".into();
    a.dialog = None;
    a.run("caret.docEnd", json!({})).unwrap();
    a.run("insert.crossReference", f.params().unwrap()).unwrap();
    assert!(a.session.doc.plain_text(StoryRef::Body).ends_with("Specimen 1"), "{}", a.session.doc.plain_text(StoryRef::Body));
}

/// #2940: through the window: the dialog open on a custom label lists its caption, and the
/// Insert button puts a reference to it in the text. (The Reference type box and its items
/// are not in the accessibility tree the test harness clicks, so the type is set on the form.)
#[test]
fn cross_reference_dialog_inserts_a_reference_to_a_custom_label() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    let mut a = app("Rock\nSee ");
    a.run("select.text", json!({"text": "Rock"})).unwrap();
    a.run("references.caption", json!({"label": "Specimen", "text": "A rock", "format": "ROMAN"})).unwrap();
    a.run("caret.docEnd", json!({})).unwrap();
    assert_eq!(a.run("insert.crossReference", json!({})).unwrap(), json!({"pending": "crossReference"}));
    let form = CrossRefForm::read(&a, "label:Specimen");
    assert_eq!(form.targets, vec!["Specimen I: A rock".to_string()]);
    a.dialog = Some(Dialog::Refs(Box::new(RefsDialog::CrossRef(form))));
    let mut h = egui_kittest::Harness::builder().with_size(vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(4);
    h.get_by_role_and_label(Role::Window, "Cross-reference");
    h.get_all_by_role_and_label(Role::Button, "Insert").last().expect("the dialog's Insert button").click();
    h.run_steps(3);
    // As in Word, the dialog stays open for more references, and Cancel now reads Close.
    assert!(h.state().dialog.is_some(), "Insert keeps the dialog open");
    let text = h.state().session.doc.plain_text(StoryRef::Body);
    assert!(text.ends_with("See Specimen I: A rock"), "{text}");
    assert!(instrs(h.state()).iter().any(|i| i.starts_with("REF _Ref")), "{:?}", instrs(h.state()));
    assert!(h.query_by_role_and_label(Role::Button, "Cancel").is_none(), "Cancel reads Close after Insert");
    h.get_all_by_role_and_label(Role::Button, "Close").last().expect("the dialog's Close button").click();
    h.run_steps(3);
    assert!(h.state().dialog.is_none(), "Close closes the dialog");
}

/// Numbered item is the first Reference type; it and Heading and Bookmark offer Word's paragraph
/// number choices, and Include above/below is enabled for a page or a number, never for text,
/// Above/below or a caption's label and number.
#[test]
fn cross_reference_dialog_offers_numbers_and_include_above_below() {
    let mut a = app("Scope\nTerms\nSee ");
    for text in ["Scope", "Terms"] {
        a.run("select.text", json!({"text": text})).unwrap();
        a.run("styles.apply", json!({"style": "Heading 1"})).unwrap();
    }
    a.run("list.multilevelPreset", json!({"preset": "headings"})).unwrap();
    a.run("caret.docEnd", json!({})).unwrap();
    assert_eq!(ref_types(&a).first().map(|(v, _)| v.as_str()), Some("numbered"));
    let mut f = CrossRefForm::read(&a, "numbered");
    assert_eq!((f.targets.clone(), f.show.as_str()), (vec!["1 Scope".to_string(), "2 Terms".to_string()], "number"));
    let shows = |f: &CrossRefForm| f.shows().iter().map(|(v, _)| *v).collect::<Vec<_>>();
    assert_eq!(shows(&f), ["page", "number", "numberNoContext", "numberFullContext", "text", "aboveBelow"]);
    for to in ["heading", "bookmark"] {
        let s = shows(&CrossRefForm::read(&a, to));
        assert!(["number", "numberNoContext", "numberFullContext"].iter().all(|n| s.contains(n)), "{to}: {s:?}");
    }
    assert!(f.above_below_enabled());
    f.above_below = true;
    f.selected = Some(1);
    f.show = "numberFullContext".into();
    a.run("insert.crossReference", f.params().unwrap()).unwrap();
    assert!(instrs(&a).iter().any(|i| i.starts_with("REF _Ref") && i.ends_with("\\w \\p \\h")), "{:?}", instrs(&a));
    // Text and Above/below take no Include above/below: off in what Insert sends.
    for show in ["text", "aboveBelow"] {
        f.show = show.into();
        assert!(!f.above_below_enabled(), "{show}");
        assert_eq!(f.params().unwrap()["aboveBelow"], json!(false), "{show}");
    }
    let mut cap = CrossRefForm::read(&a, "figure");
    cap.show = "number".into();
    assert!(!cap.above_below_enabled(), "a caption's label and number");
    cap.show = "page".into();
    assert!(cap.above_below_enabled());
}

/// Mark Citation opens with the selection as the long and the short citation and Cases as the
/// category, as Word's does; Mark writes the long mark and Mark All the short ones.
#[test]
fn mark_citation_dialog_marks_long_and_short_citations() {
    let mut a = app("Doe v. Roe, 123 So. 3d 456 (Ala. 2020) held it.\nAs in Doe v. Roe, we agree.");
    a.run("select.text", json!({"text": "Doe v. Roe, 123 So. 3d 456 (Ala. 2020)"})).unwrap();
    assert_eq!(a.run("references.markCitation", json!({})).unwrap(), json!({"pending": "markCitation"}));
    let RefsDialog::MarkCitation(mut f) = form(&a) else { panic!() };
    assert_eq!(
        (f.long.as_str(), f.short.as_str(), f.category),
        ("Doe v. Roe, 123 So. 3d 456 (Ala. 2020)", "Doe v. Roe, 123 So. 3d 456 (Ala. 2020)", 1)
    );
    f.short = "Doe v. Roe".into();
    let v = a.run("references.markCitation", f.params(true)).unwrap();
    assert_eq!(v["marked"], 2, "{v}");
    assert_eq!(
        instrs(&a),
        ["TA \\l \"Doe v. Roe, 123 So. 3d 456 (Ala. 2020)\" \\s \"Doe v. Roe\" \\c 1".to_string(), "TA \\s \"Doe v. Roe\"".to_string()]
    );
}

/// Next Citation selects the next citation-like text and refills the long and short citation
/// with it; at the end it says there are no more.
#[test]
fn next_citation_refills_the_mark_citation_form() {
    let mut a = app("Intro.\nSee Doe v. Roe there.");
    a.run("caret.docStart", json!({})).unwrap();
    a.run("references.markCitation", json!({})).unwrap();
    let RefsDialog::MarkCitation(mut f) = form(&a) else { panic!() };
    f.category = 3;
    f.next_citation(&mut a);
    assert_eq!((f.long.as_str(), f.short.as_str(), f.category), ("v.", "v.", 3));
    assert!(f.message.is_empty(), "{}", f.message);
    f.next_citation(&mut a);
    assert_eq!(f.long, "v.", "the form keeps the last citation");
    assert!(!f.message.is_empty(), "says nothing more was found");
}

/// #402: Mark Entry opens with the selection; Insert Index opens with Word's defaults and
/// reads the index back; both write their switches.
#[test]
fn index_and_mark_entry_dialogs_write_switches() {
    let mut a = app("Kilns are hot.\nMore text.");
    a.run("select.text", json!({"text": "Kilns"})).unwrap();
    assert_eq!(a.run("references.markEntry", json!({})).unwrap(), json!({"pending": "markEntry"}));
    let RefsDialog::MarkEntry(mut m) = form(&a) else { panic!() };
    assert_eq!(m.entry, "Kilns");
    m.subentry = "firing".into();
    m.italic = true;
    a.run("references.markEntry", m.params(false)).unwrap();
    assert!(instrs(&a).contains(&"XE \"Kilns:firing\" \\i".to_string()), "{:?}", instrs(&a));
    a.run("caret.docEnd", json!({})).unwrap();
    assert_eq!(a.run("references.index", json!({})).unwrap(), json!({"pending": "index"}));
    let RefsDialog::Index(mut f) = form(&a) else { panic!() };
    assert_eq!((f.columns, f.kind.as_str(), f.headings), (2, "indented", true));
    f.kind = "runIn".into();
    f.right_align = true;
    a.run("references.index", f.params()).unwrap();
    assert!(instrs(&a).contains(&"INDEX \\h \"A\" \\c \"2\" \\e \"\t\" \\r".to_string()), "{:?}", instrs(&a));
    assert_eq!(IndexForm::read(&a), f, "the dialog shows the index's settings");
}

/// #8958: Insert Index reads an existing index's tab leader from its entries, so OK without
/// edits keeps it rather than turning it into dots; a new index starts with dots.
#[test]
fn index_dialog_keeps_the_entries_tab_leader() {
    use wordcraft_doc::props::TabLeader;
    let entry_leaders = |a: &WordApp| -> Vec<TabLeader> {
        a.session.doc.body.iter().filter_map(|b| b.as_para()).filter_map(|p| p.props.tabs.as_ref().and_then(|t| t.last()).map(|t| t.leader)).collect()
    };
    for (name, leader) in [("hyphen", TabLeader::Hyphen), ("underscore", TabLeader::Underscore), ("none", TabLeader::None)] {
        let mut a = app("Kilns are hot.");
        a.run("select.text", json!({"text": "Kilns"})).unwrap();
        a.session.run("references.markEntry", &json!({})).unwrap();
        a.run("caret.docEnd", json!({})).unwrap();
        a.session.run("references.index", &json!({"tabLeader": name, "rightAlign": true})).unwrap();
        assert_eq!(entry_leaders(&a), [leader], "setup: one entry with the {name} leader");
        assert_eq!(a.run("references.index", json!({})).unwrap(), json!({"pending": "index"}));
        let RefsDialog::Index(f) = form(&a) else { panic!("the Index dialog is open") };
        assert_eq!(f.leader, name, "the dialog shows the index's leader");
        a.run("references.index", f.params()).unwrap();
        assert_eq!(entry_leaders(&a), [leader], "OK without edits keeps the {name} leader");
    }
    let a = app("Kilns are hot.");
    assert_eq!(IndexForm::read(&a).leader, "dot", "a new index starts with dots");
}

#[test]
fn index_dialog_keeps_range_field_settings_when_confirmed_without_edits() {
    use egui::accesskit::{Role, Toggled};
    use egui_kittest::kittest::{NodeT, Queryable};
    use wordcraft_doc::{Block, Paragraph, Path};

    let mut a = app("Kilns are hot.");
    a.run("select.text", json!({"text": "Kilns"})).unwrap();
    a.session.run("references.markEntry", &json!({})).unwrap();

    // Original synthetic range field with non-default type, columns, alignment and headings.
    let instr = "INDEX \\c \"3\" \\e \"\t\" \\r";
    let mut para = Paragraph::new();
    para.insert_object(0, InlineObject::FieldEnd, &Default::default()).unwrap();
    para.insert_object(0, InlineObject::FieldStart { instr: instr.into(), locked: false, dirty: false }, &Default::default()).unwrap();
    let last = a.session.doc.body.len();
    a.session.doc.insert_block(StoryRef::Body, &Path::top(last), Block::Para(para)).unwrap();
    a.session.touch();

    assert_eq!(a.run("references.index", json!({})).unwrap(), json!({"pending": "index"}));
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(4);
    h.get_by_role_and_label(Role::Window, "Index");
    let RefsDialog::Index(opened) = form(h.state()) else { panic!("the Index dialog is open") };
    assert_eq!((opened.kind.as_str(), opened.columns, opened.right_align, opened.headings), ("runIn", 3, true, false));
    assert_eq!(h.state().session.doc.field_ranges(StoryRef::Body)[0].instr, instr, "opening leaves the range field intact");
    let right_aligned = h.get_by_role_and_label(Role::CheckBox, "Page numbers at the right margin").accesskit_node().toggled();
    assert_eq!(right_aligned, Some(Toggled::True));
    assert_eq!(h.get_by_role_and_label(Role::CheckBox, "Letter headings").accesskit_node().toggled(), Some(Toggled::False));
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run_steps(3);
    assert!(h.state().dialog.is_none(), "OK closes the dialog");
    let indexes: Vec<_> = instrs(h.state()).into_iter().filter(|i| i.starts_with("INDEX")).collect();
    assert_eq!(indexes, [instr.to_string()], "the rebuilt index keeps the same switches");
    assert!(h.state().session.doc.field_ranges(StoryRef::Body).is_empty(), "the range was replaced in place");
}

#[test]
fn index_dialog_keeps_range_field_settings_when_confirmed_without_edits_upstream() {
    use std::sync::Arc;

    use egui::accesskit::{Role, Toggled};
    use egui_kittest::kittest::{NodeT, Queryable};
    use wordcraft_doc::Path;
    use wordcraft_doc::props::{TabAlign, TabLeader};

    let mut a = app("Kilns are hot.");
    a.run("select.text", json!({"text": "Kilns"})).unwrap();
    a.session.run("references.markEntry", &json!({})).unwrap();

    // Wrap a generated entry so the imported field has a real result with a non-dot leader.
    a.session.run("caret.docEnd", &json!({})).unwrap();
    a.session.run("references.index", &json!({"type": "runIn", "columns": 3, "rightAlign": true, "headings": false, "tabLeader": "hyphen"})).unwrap();
    let instr = "INDEX \\c \"3\" \\e \"\t\" \\r";
    let is_index = |o: &InlineObject| matches!(o, InlineObject::Field { instr: code, .. } if code == instr);
    let header = a.session.doc.body.iter().position(|b| b.as_para().is_some_and(|p| p.objects.iter().any(is_index))).unwrap();
    let p = a.session.doc.para_mut(StoryRef::Body, &Path::top(header)).unwrap();
    let field_offset = p.objects_with_offsets().find(|(_, o)| is_index(o)).unwrap().0;
    p.delete(0, field_offset).unwrap();
    *p.objects.iter_mut().find(|o| is_index(o)).unwrap() = InlineObject::FieldStart { instr: instr.into(), locked: false, dirty: false };
    let entry = a.session.doc.para_mut(StoryRef::Body, &Path::top(header + 1)).unwrap();
    entry.insert_object(entry.len(), InlineObject::FieldEnd, &Default::default()).unwrap();
    a.session.touch();

    let entry_tab = |a: &WordApp| {
        let p = a.session.doc.body.get(header + 1).and_then(|b| b.as_para()).expect("the generated entry");
        assert!(p.plain_text().contains("Kilns\t"));
        *p.props.tabs.as_ref().unwrap().last().unwrap()
    };
    let expected_tab = entry_tab(&a);
    assert_eq!((expected_tab.align, expected_tab.leader), (TabAlign::Right, TabLeader::Hyphen));
    assert_eq!(a.run("references.index", json!({})).unwrap(), json!({"pending": "index"}));
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    let index_form = |a: &WordApp| {
        let RefsDialog::Index(f) = form(a) else { panic!("the Index dialog is open") };
        f
    };
    h.run_steps(4);
    h.get_by_role_and_label(Role::Window, "Index");
    let opened = index_form(h.state());
    assert_eq!((opened.kind.as_str(), opened.columns, opened.right_align, opened.headings), ("runIn", 3, true, false));
    assert_eq!(opened.leader, "hyphen");
    assert_eq!(h.state().session.doc.field_ranges(StoryRef::Body)[0].instr, instr, "opening leaves the range field intact");
    let right_aligned = h.get_by_role_and_label(Role::CheckBox, "Page numbers at the right margin").accesskit_node().toggled();
    assert_eq!(right_aligned, Some(Toggled::True));
    assert_eq!(h.get_by_role_and_label(Role::CheckBox, "Letter headings").accesskit_node().toggled(), Some(Toggled::False));
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run_steps(3);
    assert!(h.state().dialog.is_none(), "OK closes the dialog");
    let indexes: Vec<_> = instrs(h.state()).into_iter().filter(|i| i.starts_with("INDEX")).collect();
    assert_eq!(indexes, [instr.to_string()], "the rebuilt index keeps the same switches");
    assert!(h.state().session.doc.field_ranges(StoryRef::Body).is_empty(), "the range was replaced in place");
    assert_eq!(entry_tab(h.state()), expected_tab, "OK preserves the leader, alignment and stop");

    // The converted inline index keeps the leader on a second unedited confirmation.
    h.state_mut().run("references.index", json!({})).unwrap();
    h.run_steps(3);
    assert_eq!(index_form(h.state()).leader, "hyphen");
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run_steps(3);
    assert_eq!(entry_tab(h.state()), expected_tab);

    // The inline entry can also get its tab stop from its paragraph style.
    let a = h.state_mut();
    let doc = &mut a.session.doc;
    let entry = doc.para_mut(StoryRef::Body, &Path::top(header + 1)).unwrap();
    assert_eq!(entry.props.style.as_deref(), Some("ListEntry"));
    let tabs = entry.props.tabs.take().expect("the generated entry's tab");
    entry.touch();
    Arc::make_mut(&mut doc.styles).get_mut("ListEntry").unwrap().para.tabs = Some(tabs);
    a.session.touch();

    h.state_mut().run("references.index", json!({})).unwrap();
    h.run_steps(3);
    assert_eq!(index_form(h.state()).leader, "hyphen", "the dialog reads the inherited leader");
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run_steps(3);
    assert_eq!(entry_tab(h.state()), expected_tab, "OK preserves the inherited leader");

    h.state_mut().run("references.index", json!({})).unwrap();
    h.run_steps(3);
    if let Some(Dialog::Refs(d)) = &mut h.state_mut().dialog
        && let RefsDialog::Index(f) = &mut **d
    {
        f.leader = "underscore".into();
    }
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run_steps(3);
    let changed_tab = entry_tab(h.state());
    assert_eq!(changed_tab.leader, TabLeader::Underscore);
    assert_eq!((changed_tab.align, changed_tab.pos), (expected_tab.align, expected_tab.pos));
    assert_eq!(instrs(h.state()).into_iter().filter(|i| i.starts_with("INDEX")).collect::<Vec<_>>(), [instr.to_string()]);
}

#[test]
fn index_dialog_and_update_preserve_the_leader_for_a_hidden_tab() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    use wordcraft_doc::Path;
    use wordcraft_doc::props::{CharProps, TabAlign, TabLeader, TabStop};

    let mut a = app("Kilns are hot.");
    a.session.view.marks = false;
    a.session.prefs.marks.hidden = false;
    a.session.run("references.markEntry", &json!({"entry": "Kilns"})).unwrap();
    a.session.run("caret.docEnd", &json!({})).unwrap();
    a.session.run("references.index", &json!({"rightAlign": true, "headings": false, "tabLeader": "hyphen"})).unwrap();
    let header = a
        .session
        .doc
        .body
        .iter()
        .position(|b| {
            b.as_para().is_some_and(|p| p.objects.iter().any(|o| matches!(o, InlineObject::Field { instr, .. } if instr.starts_with("INDEX"))))
        })
        .unwrap();
    let path = Path::top(header + 1);
    let add_hidden_tab = |a: &mut WordApp| {
        let p = a.session.doc.para_mut(StoryRef::Body, &path).unwrap();
        assert_eq!(p.plain_text(), "Kilns\t1");
        // A full hidden-text render would move the separator past the 90-point stop.
        p.insert_text(0, &"W".repeat(24), &CharProps { hidden: Some(true), ..Default::default() }).unwrap();
        p.props.tabs = Some(vec![
            TabStop { pos: 5.0, align: TabAlign::Right, leader: TabLeader::Dot },
            TabStop { pos: 90.0, align: TabAlign::Right, leader: TabLeader::Hyphen },
            TabStop { pos: 380.0, align: TabAlign::Right, leader: TabLeader::Underscore },
        ]);
        let offset = p.text.rfind('\t').unwrap();
        a.session.touch();
        assert_eq!(IndexForm::read(a).leader, "hyphen", "the visible tab uses the 90-point stop");
        let p = a.session.doc.para_mut(StoryRef::Body, &path).unwrap();
        p.format(offset, offset + 1, &|props| props.hidden = Some(true)).unwrap();
        a.session.touch();
        offset
    };
    let tab_offset = add_hidden_tab(&mut a);
    assert_eq!(a.run("references.index", json!({})).unwrap(), json!({"pending": "index"}));
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(4);
    let RefsDialog::Index(opened) = form(h.state()) else { panic!("the Index dialog is open") };
    assert_eq!(opened.leader, "hyphen");
    let before = h.state().session.doc.para(StoryRef::Body, &path).unwrap();
    assert_eq!(before.props_of_char(tab_offset).hidden, Some(true), "opening the dialog leaves the original tab hidden");
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run_steps(3);
    assert!(h.state().dialog.is_none());
    let leader = |a: &WordApp| a.session.doc.para(StoryRef::Body, &path).unwrap().props.tabs.as_ref().unwrap()[0].leader;
    assert_eq!(leader(h.state()), TabLeader::Hyphen, "unchanged OK preserves the hidden tab's leader");

    add_hidden_tab(h.state_mut());
    h.state_mut().session.run("references.updateIndex", &json!({})).unwrap();
    assert_eq!(leader(h.state()), TabLeader::Hyphen, "Update Index preserves the hidden tab's leader");
}

/// #402: Custom Table of Contents and its Options make the TOC switches, and the dialog
/// opens again with them.
#[test]
fn custom_table_of_contents_dialog() {
    let mut a = app("Intro\nNote");
    a.run("select.text", json!({"text": "Intro"})).unwrap();
    a.run("styles.apply", json!({"style": "Heading 1"})).unwrap();
    a.run("select.text", json!({"text": "Note"})).unwrap();
    a.run("styles.apply", json!({"style": "Quote"})).unwrap();
    a.run("caret.docStart", json!({})).unwrap();
    a.run("ui.dialog", json!({"name": "toc"})).unwrap();
    let RefsDialog::Toc(mut f) = form(&a) else { panic!() };
    assert_eq!((f.levels, f.hyperlinks, f.right_align, f.heading_styles, f.outline_levels), (3, true, true, true, true));
    f.levels = 2;
    f.hyperlinks = false;
    f.leader = "hyphen".into();
    // Options…: the Quote style at level 2.
    f.style_levels.iter_mut().find(|(n, _)| n == "Quote").unwrap().1 = 2;
    a.run("references.toc", f.params()).unwrap();
    assert_eq!(instrs(&a)[0], "TOC \\o \"1-2\" \\z \\u \\t \"Quote,2\"");
    let text = a.session.doc.plain_text(StoryRef::Body);
    assert!(text.contains("Intro\t1") && text.contains("Note\t1"), "{text}");
    assert_eq!(TocForm::read(&a), f);
}

/// #3013: Insert Table of Figures opens its dialog, which offers the document's own caption
/// labels, so a list of tables (or of a custom label) can be built next to a list of figures.
#[test]
fn table_of_figures_dialog_picks_the_caption_label() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::{NodeT, Queryable};
    let mut a = app("Kiln\nPress\nRock\n");
    for (text, label) in [("Kiln", "Figure"), ("Press", "Table"), ("Rock", "Specimen")] {
        a.run("select.text", json!({"text": text})).unwrap();
        a.run("references.caption", json!({"label": label, "text": text})).unwrap();
    }
    a.run("caret.docEnd", json!({})).unwrap();
    assert_eq!(a.run("references.tableOfFigures", json!({})).unwrap(), json!({"pending": "tableOfFigures"}));
    let RefsDialog::Figures(mut f) = form(&a) else { panic!() };
    assert_eq!(f.label, "Figure");
    assert!(f.hyperlinks);
    assert_eq!(f.params()["hyperlinks"], true);
    f.hyperlinks = false;
    assert_eq!(f.params()["hyperlinks"], false);
    assert_eq!(f.labels, ["Equation", "Figure", "Table", "Specimen"]);
    f.label = "Table".into();
    f.leader = "underscore".into();
    a.dialog = Some(Dialog::Refs(Box::new(RefsDialog::Figures(f))));
    let mut h = egui_kittest::Harness::builder().with_size(vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(4);
    h.get_by_role_and_label(Role::Window, "Table of Figures");
    // Without page numbers there is nothing to align: the margin choice is off until they are back.
    let margin = |h: &egui_kittest::Harness<'_, WordApp>| {
        h.get_by_role_and_label(Role::CheckBox, "Page numbers at the right margin").accesskit_node().is_disabled()
    };
    assert!(!margin(&h));
    h.get_by_role_and_label(Role::CheckBox, "Use hyperlinks instead of page numbers");
    h.get_by_role_and_label(Role::CheckBox, "Include page numbers").click();
    h.run_steps(2);
    assert!(margin(&h), "no page numbers: no right margin choice");
    h.get_by_role_and_label(Role::CheckBox, "Include page numbers").click();
    h.run_steps(2);
    assert!(!margin(&h));
    h.get_all_by_role_and_label(Role::Button, "OK").last().expect("the dialog's OK button").click();
    h.run_steps(3);
    assert!(h.state().dialog.is_none(), "OK closes the dialog");
    let mut a = h.into_state();
    assert!(instrs(&a).contains(&r#"TOC \c "Table""#.to_string()), "{:?}", instrs(&a));
    let entries: Vec<(String, Option<wordcraft_doc::props::TabLeader>)> = a
        .session
        .doc
        .body
        .iter()
        .filter_map(|b| b.as_para())
        .filter(|p| p.props.style.as_deref() == Some("ListEntry"))
        .map(|p| (p.plain_text(), p.props.tabs.as_ref().and_then(|t| t.last()).map(|t| t.leader)))
        .collect();
    assert_eq!(entries, [("Table 1: Press\t1".to_string(), Some(wordcraft_doc::props::TabLeader::Underscore))]);
    a.run("caret.docEnd", json!({})).unwrap();
    a.run("ui.dialog", json!({"name": "tableOfFigures"})).unwrap();
    let RefsDialog::Figures(mut f) = form(&a) else { panic!() };
    f.label = "Specimen".into();
    f.include_label = false;
    f.right_align = false;
    a.run("references.tableOfFigures", f.params()).unwrap();
    assert!(instrs(&a).contains(&r#"TOC \h \z \a "Specimen" \p " ""#.to_string()), "{:?}", instrs(&a));
    assert!(a.session.doc.plain_text(StoryRef::Body).contains("Rock 1"));
}

/// Table of Figures › Options… builds the list from a paragraph style: its Style box and style
/// list, OK back to Table of Figures (where the caption label is then greyed), OK inserts
/// `TOC \h \z \t "<style>" \c` listing that style's paragraphs.
#[test]
fn table_of_figures_options_build_from_a_style() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::{NodeT, Queryable};
    let mut a = app("Kiln\nPress\nRock\n");
    a.run("select.text", json!({"text": "Press"})).unwrap();
    a.run("styles.apply", json!({"style": "Heading 2"})).unwrap();
    a.run("caret.docEnd", json!({})).unwrap();
    a.run("ui.dialog", json!({"name": "tableOfFigures"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(4);
    h.get_by_role_and_label(Role::Button, "Options…").click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Window, "Table of Figures Options");
    h.get_by_role_and_label(Role::CheckBox, "Style:").click();
    h.run_steps(3);
    let RefsDialog::FiguresOptions { form: f, .. } = form(h.state()) else { panic!("no Options dialog") };
    assert_eq!((f.style.as_deref(), f.entry_fields), (Some("Caption"), None), "the style list starts at Caption");
    // Pick Heading 2 from the style list.
    h.get_by_role_and_label(Role::ComboBox, "Style:").click();
    h.run_steps(3);
    h.get_by_label("Heading 2").click();
    h.run_steps(3);
    h.get_all_by_role_and_label(Role::Button, "OK").last().expect("the Options OK button").click();
    h.run_steps(3);
    let RefsDialog::Figures(f) = form(h.state()) else { panic!("OK goes back to Table of Figures") };
    assert_eq!(f.style.as_deref(), Some("Heading 2"));
    assert!(h.get_by_role_and_label(Role::CheckBox, "Include label and number").accesskit_node().is_disabled());
    h.get_all_by_role_and_label(Role::Button, "OK").last().expect("the dialog's OK button").click();
    h.run_steps(3);
    assert!(h.state().dialog.is_none(), "OK closes the dialog");
    let a = h.into_state();
    assert!(instrs(&a).contains(&r#"TOC \h \z \t "Heading 2" \c"#.to_string()), "{:?}", instrs(&a));
    let entries: Vec<String> = a
        .session
        .doc
        .body
        .iter()
        .filter_map(|b| b.as_para())
        .filter(|p| p.props.style.as_deref() == Some("ListEntry"))
        .map(|p| p.plain_text())
        .collect();
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert!(entries.iter().all(|e| e.starts_with("Press\t")), "{entries:?}");
}

/// Cancel in Table of Figures › Options… goes back with the choice the dialog had.
#[test]
fn table_of_figures_options_cancel_keeps_the_old_choice() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    let mut a = app("Kiln\n");
    a.run("ui.dialog", json!({"name": "tableOfFigures"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(4);
    h.get_by_role_and_label(Role::Button, "Options…").click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::CheckBox, "Table entry fields").click();
    h.run_steps(3);
    let RefsDialog::FiguresOptions { form: f, .. } = form(h.state()) else { panic!("no Options dialog") };
    assert_eq!(f.entry_fields, Some('F'), "the identifier starts at F");
    assert_eq!(f.params()["entryFields"], "F");
    h.get_all_by_role_and_label(Role::Button, "Cancel").last().expect("the Options Cancel button").click();
    h.run_steps(3);
    let RefsDialog::Figures(f) = form(h.state()) else { panic!("Cancel goes back to Table of Figures") };
    assert_eq!((f.style.as_deref(), f.entry_fields), (None, None));
    assert!(f.params().get("entryFields").is_none() && f.params().get("style").is_none());
}

/// #402: Insert Citation without a source opens Create Source; the type picks the fields,
/// "show all" adds the rest, and Edit Source from the Source Manager updates the citation.
#[test]
fn create_and_edit_source() {
    let mut a = app("Studios matter ");
    a.run("caret.docEnd", json!({})).unwrap();
    assert_eq!(a.run("references.citation", json!({})).unwrap(), json!({"pending": "createSource"}));
    let RefsDialog::Source(mut f) = form(&a) else { panic!() };
    let f = &mut *f;
    f.source.kind = "website".into();
    let shown = f.fields().len();
    assert!(f.fields().iter().any(|(k, l)| *k == "url" && *l == "URL"));
    f.show_all = true;
    assert!(f.fields().len() > shown && f.fields().iter().any(|(k, _)| *k == "doi"));
    for (k, v) in [("author", "Rivera, Alex"), ("title", "Kilns Online"), ("year", "2024"), ("url", "https://example.org"), ("doi", "10.1/x")] {
        *field_mut(&mut f.source, k).unwrap() = v.into();
    }
    a.run("references.citation", json!({"source": serde_json::to_value(&f.source).unwrap()})).unwrap();
    assert!(a.session.doc.plain_text(StoryRef::Body).contains("(Rivera, 2024)"));
    assert_eq!(a.session.doc.sources[0].doi, "10.1/x");
    // Manage Sources › Edit…: a new year shows in the citation.
    assert_eq!(a.run("references.sources", json!({})).unwrap(), json!({"pending": "sourceManager"}));
    let mut src = a.session.doc.sources[0].clone();
    src.year = "2025".into();
    a.run("references.sources", json!({"add": src})).unwrap();
    assert!(a.session.doc.plain_text(StoryRef::Body).contains("(Rivera, 2025)"), "{}", a.session.doc.plain_text(StoryRef::Body));
    assert_eq!(a.session.doc.sources.len(), 1);
}

/// #4848: Create Source's Corporate Author box swaps Author for one organisation's name; OK keeps
/// that name whole (a comma doesn't split it) and drops the person authors, and Edit Source opens
/// with the box checked.
#[test]
fn create_source_with_a_corporate_author() {
    let mut a = app("Hearing loss is common ");
    a.run("caret.docEnd", json!({})).unwrap();
    assert_eq!(a.run("references.citation", json!({})).unwrap(), json!({"pending": "createSource"}));
    let RefsDialog::Source(mut f) = form(&a) else { panic!() };
    *field_mut(&mut f.source, "author").unwrap() = "Rivera, Alex".into();
    f.corporate = true;
    *field_mut(&mut f.source, "corporate").unwrap() = "Harbor Guild, Inc.".into();
    f.source.year = "2024".into();
    a.run("references.citation", json!({"source": serde_json::to_value(f.finished()).unwrap()})).unwrap();
    let src = &a.session.doc.sources[0];
    assert_eq!((src.corporate.as_str(), src.author.as_str()), ("Harbor Guild, Inc.", ""));
    assert!(a.session.doc.plain_text(StoryRef::Body).contains("(Harbor Guild, Inc., 2024)"), "{}", a.session.doc.plain_text(StoryRef::Body));
    let edit = SourceForm::of(src.clone(), true, false, true);
    assert!(edit.corporate, "Edit Source shows the corporate author");
    let mut people = edit.clone();
    people.corporate = false;
    people.source.author = "Rivera, Alex".into();
    assert_eq!((people.finished().author.as_str(), people.finished().corporate.as_str()), ("Rivera, Alex", ""));

    // Drawn: the checkbox is there under Author, and checking it relabels the box.
    a.dialog = None;
    a.run("ui.dialog", json!({"name": "createSource"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    for _ in 0..4 {
        h.step();
    }
    {
        use egui_kittest::kittest::Queryable;
        assert!(h.query_by_label("Corporate Author:").is_none());
        h.get_by_label("Corporate Author").click();
    }
    for _ in 0..4 {
        h.step();
    }
    use egui_kittest::kittest::Queryable;
    assert!(h.query_by_label("Corporate Author:").is_some(), "checked, the Author box is the corporate author's");
}

/// #2640: the Source Manager's Import… asks the host's file dialog for a Word bibliography
/// file (`b:Sources`, Word's own `Sources.xml`) and adds its sources to the document, shown
/// in the list at once.
#[test]
fn the_source_manager_imports_a_word_sources_file() {
    use egui_kittest::kittest::Queryable;

    let dir = std::env::temp_dir().join(format!("wc-refs-import-sources-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("Sources.xml");
    std::fs::write(
        &path,
        r#"<b:Sources xmlns:b="http://schemas.openxmlformats.org/officeDocument/2006/bibliography">
  <b:Source><b:Tag>Riv21</b:Tag><b:SourceType>Book</b:SourceType><b:Title>Shared Spaces</b:Title><b:Year>2021</b:Year></b:Source>
  <b:Source><b:Tag>Oka19</b:Tag><b:SourceType>Book</b:SourceType><b:Title>Kilns and Clay</b:Title><b:Year>2019</b:Year></b:Source>
</b:Sources>"#,
    )
    .unwrap();

    let mut a = app("Studios matter ");
    let asked = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
    let (seen, picked) = (asked.clone(), path.to_string_lossy().to_string());
    a.services.pick_open = Some(Box::new(move |purpose| {
        *seen.borrow_mut() = purpose.to_string();
        Some(picked.clone())
    }));
    assert_eq!(a.run("references.sources", json!({})).unwrap(), json!({"pending": "sourceManager"}));
    let mut h = egui_kittest::Harness::builder().with_size(vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    for _ in 0..4 {
        h.step();
    }
    h.get_by_label("Import…").click();
    for _ in 0..4 {
        h.step();
    }
    assert_eq!(*asked.borrow(), "sources", "the host can offer Word sources files");
    assert_eq!(h.state().session.doc.sources.len(), 2);
    assert!(h.state().status_msg.as_ref().is_some_and(|(m, _)| m.contains("Imported 2 sources")), "{:?}", h.state().status_msg);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Insert Caption › AutoCaption…: the form lists the table and equation, and OK turns
/// AutoCaption on with the chosen label and position, so the next table gets its caption. New
/// Label keeps the label in the document.
#[test]
fn auto_caption_dialog_turns_it_on() {
    let mut a = app("Intro");
    let mut f = {
        let c = CaptionForm::read(&a);
        AutoCaptionForm::read(&mut a, c)
    };
    let names: Vec<&str> = f.objects.iter().map(|o| o.name.as_str()).collect();
    assert_eq!(names, ["Microsoft Word Table", "Microsoft Equation"]);
    assert!(f.objects.iter().all(|o| !o.on));
    let row = &mut f.objects[0];
    row.on = true;
    row.label = "Table".into();
    row.position = "above".into();
    f.apply(&mut a).unwrap();
    a.run("caret.docEnd", json!({})).unwrap();
    a.run("insert.table", json!({"rows": 1, "cols": 1})).unwrap();
    assert!(a.session.doc.plain_text(StoryRef::Body).contains("Table 1"));
    let back = {
        let c = CaptionForm::read(&a);
        AutoCaptionForm::read(&mut a, c)
    };
    assert_eq!((back.objects[0].on, back.objects[0].position.as_str()), (true, "above"));

    a.run("references.captionLabel", json!({"add": "Exhibit"})).unwrap();
    assert!(CaptionForm::read(&a).labels.contains(&"Exhibit".to_string()), "the document's label is offered");
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn index_automark_picker_marks_and_reports_count() {
    let dir = std::env::temp_dir().join(format!("wc-index-picker-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("concordance.html");
    std::fs::write(&path, "<table><tr><td>fox</td><td>Animals:Fox</td></tr></table>").unwrap();
    let mut a = app("fox fox");
    let result = a.finish_pick(crate::file_dialogs::AfterPick::AutoMark, Some(path.to_string_lossy().into_owned())).unwrap();
    assert_eq!(result, json!({"marked": 1, "rows": 1}));
    assert_eq!(a.status_msg.as_ref().map(|(text, _)| text.as_str()), Some("1 entries marked."));
    a.run("edit.undo", json!({})).unwrap();
    assert_eq!(a.session.doc.plain_text(StoryRef::Body), "fox fox");
    let _ = std::fs::remove_dir_all(dir);
}

/// An app on "Intro" (Heading 1) and "Body text." with a table of contents at the top; "Intro"
/// then starts page 2, so the entry's number "1" is out of date.
fn app_with_toc() -> WordApp {
    let mut a = app("Intro\nBody text.");
    a.run("select.text", json!({"text": "Intro"})).unwrap();
    a.run("styles.apply", json!({"style": "Heading 1"})).unwrap();
    a.run("caret.docStart", json!({})).unwrap();
    a.run("references.toc", json!({})).unwrap();
    let heading = a
        .session
        .doc
        .body
        .iter()
        .position(|b| b.as_para().is_some_and(|p| p.props.style.as_deref() == Some("Heading1") && p.plain_text() == "Intro"))
        .unwrap();
    a.session.sel = wordcraft_engine::Selection::caret(wordcraft_doc::Pos::body(heading, 0));
    a.run("para.pageBreakBefore", json!({"value": true})).unwrap();
    a
}

fn toc_entries(a: &WordApp) -> Vec<String> {
    a.session
        .doc
        .body
        .iter()
        .filter_map(|b| b.as_para())
        .filter(|p| p.props.style.as_deref().is_some_and(|s| s.starts_with("TOC") && s != "TOCHeading"))
        .map(|p| p.plain_text())
        .collect()
}

/// #1197: Update Table asks Update page numbers only (selected first) or Update entire table;
/// OK runs the update it says, Cancel changes nothing.
#[test]
fn update_table_asks_page_numbers_only_or_entire_table() {
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    for ok in [false, true] {
        let mut a = app_with_toc();
        // Text typed into the entry: page numbers only keeps it.
        let entry = a.session.doc.body.iter().position(|b| b.as_para().is_some_and(|p| p.props.style.as_deref() == Some("TOC1"))).unwrap();
        a.session.sel = wordcraft_engine::Selection::caret(wordcraft_doc::Pos::body(entry, 2));
        a.run("text.insert", json!({"text": "X"})).unwrap();
        assert_eq!(toc_entries(&a), ["InXtro\t1"]);
        let steps = a.session.undo_depth();
        assert_eq!(a.run("references.updateToc", json!({})).unwrap(), json!({"pending": "updateToc"}));
        let RefsDialog::UpdateToc { then, entire } = form(&a) else { panic!("{:?}", a.dialog) };
        assert_eq!((then.as_str(), entire), ("references.updateToc", false), "page numbers only first");
        assert_eq!(a.session.undo_depth(), steps, "nothing ran yet");
        let mut h = egui_kittest::Harness::builder().with_size(vec2(1440.0, 900.0)).build_ui_state(
            |ui, app: &mut WordApp| {
                let ctx = ui.ctx().clone();
                app.logic(&ctx);
                app.ui(ui);
            },
            a,
        );
        h.run_steps(4);
        h.get_by_role_and_label(Role::Window, "Update Table of Contents");
        let button = if ok { "OK" } else { "Cancel" };
        h.get_all_by_role_and_label(Role::Button, button).last().expect("the dialog's button").click();
        h.run_steps(3);
        assert!(h.state().dialog.is_none(), "{button} closes the dialog");
        if ok {
            assert_eq!(toc_entries(h.state()), ["InXtro\t2"], "page numbers only");
            assert_eq!(h.state().session.undo_depth(), steps + 1);
        } else {
            assert_eq!(toc_entries(h.state()), ["InXtro\t1"], "Cancel changes nothing");
            assert_eq!(h.state().session.undo_depth(), steps);
        }
    }
}

/// #1197: F9 with the caret outside the table updates the fields without asking.
#[test]
fn f9_outside_the_table_does_not_ask() {
    let mut a = app_with_toc();
    a.run("select.text", json!({"text": "Body text."})).unwrap();
    let r = a.run("references.updateFields", json!({})).unwrap();
    assert!(r.get("pending").is_none(), "{r}");
    assert!(a.dialog.is_none());
    assert_eq!(toc_entries(&a), ["Intro\t2"], "the table is updated as before");
    // In the table, it asks, and OK updates the fields with the choice.
    let entry = a.session.doc.body.iter().position(|b| b.as_para().is_some_and(|p| p.props.style.as_deref() == Some("TOC1"))).unwrap();
    a.session.sel = wordcraft_engine::Selection::caret(wordcraft_doc::Pos::body(entry, 0));
    assert_eq!(a.run("references.updateFields", json!({})).unwrap(), json!({"pending": "updateToc"}));
    let RefsDialog::UpdateToc { then, .. } = form(&a) else { panic!() };
    assert_eq!(then, "references.updateFields");
}

/// #1197: with `pageNumbersOnly` (scripts, the dialog's OK) Update Table runs without asking.
#[test]
fn update_toc_with_the_key_runs_without_the_dialog() {
    for (pages_only, expected) in [(true, "Intro\t2"), (false, "Intro\t2")] {
        let mut a = app_with_toc();
        let r = a.run("references.updateToc", json!({"pageNumbersOnly": pages_only})).unwrap();
        assert!(r.get("pending").is_none(), "{r}");
        assert!(a.dialog.is_none());
        assert_eq!(toc_entries(&a), [expected]);
    }
    let mut a = app_with_toc();
    let r = a.run("references.updateFields", json!({"pageNumbersOnly": true})).unwrap();
    assert!(r.get("pending").is_none(), "{r}");
    assert_eq!(toc_entries(&a), ["Intro\t2"]);
}

/// The Cross-reference dialog's Footnote type lists the notes with their numbers, offers Word's
/// four choices, and Insert as hyperlink (on by default) decides the field's `\h`.
#[test]
fn cross_reference_dialog_refers_to_footnotes() {
    let mut a = app("Alpha\nSee ");
    a.run("select.text", json!({"text": "Alpha"})).unwrap();
    a.run("caret.right", json!({})).unwrap();
    a.run("references.footnote", json!({"text": "Note one"})).unwrap();
    a.run("caret.set", json!({"pos": {"block": 1, "off": 4}})).unwrap();
    let mut f = CrossRefForm::read(&a, "footnote");
    assert_eq!((f.targets.clone(), f.show.as_str(), f.hyperlink), (vec!["1 Note one".to_string()], "number", true));
    assert_eq!(f.shows().iter().map(|(v, _)| *v).collect::<Vec<_>>(), ["number", "page", "aboveBelow", "formattedNumber"]);
    f.hyperlink = false;
    a.run("insert.crossReference", f.params().unwrap()).unwrap();
    assert!(instrs(&a).iter().any(|i| i.starts_with("NOTEREF _Ref") && !i.contains("\\h")), "{:?}", instrs(&a));
}

/// Add New Placeholder…: OK cites a new tag-only source once; a second OK with a tag a source
/// already has cites that source and adds none.
#[test]
fn the_placeholder_dialog_adds_a_source_only_for_a_new_tag() {
    use egui_kittest::kittest::Queryable;
    let ok_once = |a: WordApp| -> WordApp {
        let mut h = egui_kittest::Harness::builder()
            .with_size(vec2(1440.0, 900.0))
            .with_context_setup(|ctx| ctx.set_fonts(crate::theme::font_definitions(false, false)))
            .build_ui_state(
                |ui, app: &mut WordApp| {
                    let ctx = ui.ctx().clone();
                    app.logic(&ctx);
                    app.ui(ui);
                },
                a,
            );
        h.run_steps(3);
        h.get_by_label("OK").click();
        h.run_steps(3);
        h.into_state()
    };
    let mut a = app("Claim ");
    a.run("caret.docEnd", json!({})).unwrap();
    a.run("ui.dialog", json!({"name": "placeholderName"})).unwrap();
    let mut a = ok_once(a);
    assert_eq!(a.session.doc.sources.iter().map(|s| s.tag.as_str()).collect::<Vec<_>>(), ["Placeholder1"]);
    a.run("ui.dialog", json!({"name": "placeholderName"})).unwrap();
    if let Some(Dialog::Refs(d)) = &mut a.dialog
        && let RefsDialog::PlaceholderName { tag } = &mut **d
    {
        assert_eq!(tag, "Placeholder2", "the next free tag");
        *tag = " Placeholder1 ".into();
    }
    let a = ok_once(a);
    assert_eq!(a.session.doc.sources.len(), 1, "the existing source is cited");
    assert_eq!(instrs(&a).iter().filter(|i| i.contains("Placeholder1")).count(), 2);
}

fn engine_category(a: &mut WordApp, n: u64) -> String {
    let v = a.run("references.categories", json!({})).unwrap();
    let list = v["categories"].as_array().unwrap();
    let row = list.iter().find(|c| c["category"] == n).unwrap();
    row["name"].as_str().unwrap().to_string()
}

/// Category… opens Edit Category on Mark Citation's category, with its name in Replace with.
#[test]
fn edit_category_opens_on_the_mark_citation_category() {
    let mut a = app("Doe v. Roe.");
    a.run("references.markCitation", json!({})).unwrap();
    let RefsDialog::MarkCitation(f) = form(&a) else { panic!() };
    let e = EditCategoryForm::read(&a, &f);
    assert_eq!((e.picked, e.replace_with.as_str(), e.names.len()), (1, "Cases", 16));
    assert_eq!((e.names[6].as_str(), e.names[7].as_str(), e.names[15].as_str()), ("Constitutional Provisions", "8", "16"));
}

/// Replace then OK renames the category for the engine and for Mark Citation's list.
#[test]
fn edit_category_replace_and_ok_renames() {
    let mut a = app("Doe v. Roe.");
    a.run("references.markCitation", json!({})).unwrap();
    let RefsDialog::MarkCitation(f) = form(&a) else { panic!() };
    let mut e = EditCategoryForm::read(&a, &f);
    e.pick(8);
    assert_eq!(e.replace_with, "8");
    e.replace_with = "Ordinances".into();
    e.replace();
    assert_eq!(e.names[7], "Ordinances");
    assert_eq!(engine_category(&mut a, 8), "8", "not saved before OK");
    e.apply(&mut a);
    assert_eq!(engine_category(&mut a, 8), "Ordinances");
    assert_eq!(category_names(&a)[7], "Ordinances");
    let mut e = EditCategoryForm::read(&a, &f);
    e.pick(1);
    e.replace_with = "Case Law".into();
    e.replace();
    e.apply(&mut a);
    assert_eq!(category_names(&a)[0], "Case Law", "the Insert Table of Authorities list uses the same names");
}

/// Cancel (dropping the form) keeps the names; a blank Replace with changes nothing.
#[test]
fn edit_category_cancel_and_blank_replace_keep_names() {
    let mut a = app("Doe v. Roe.");
    a.run("references.markCitation", json!({})).unwrap();
    let RefsDialog::MarkCitation(f) = form(&a) else { panic!() };
    let mut e = EditCategoryForm::read(&a, &f);
    e.pick(2);
    e.replace_with = "Laws".into();
    e.replace();
    drop(e);
    assert_eq!(engine_category(&mut a, 2), "Statutes");
    let mut e = EditCategoryForm::read(&a, &f);
    e.pick(3);
    e.replace_with = "   ".into();
    e.replace();
    assert_eq!(e.names[2], "Other Authorities");
}
