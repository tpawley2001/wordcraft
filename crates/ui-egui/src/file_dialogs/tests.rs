use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::{Sender, channel};

use super::*;
use crate::Services;
use wordcraft_engine::Session;

/// #4721: command search uses the same desktop picker as a Text from File ribbon action.
#[test]
fn text_from_file_search_and_ribbon_request_a_picker() {
    let (mut a, shown) = async_app();
    a.run("ui.language", json!({"value": "en"})).unwrap();
    a.dialog = Some(crate::dialogs::Dialog::Commands { query: "insert.textFromFile".into(), swallow: false });
    let before = a.session.doc.clone();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(4);
    h.event(egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE });
    h.run_steps(3);
    assert!(h.state().file_dialog_open(), "Text from File search must request a picker instead of reporting a missing path");
    assert_eq!(shown.borrow()[0].0, FileDialogRequest::Open { purpose: "document".into() });
    assert_eq!(h.state().session.doc, before);
    answer(&shown, None);
    h.run_steps(3);
    assert!(!h.state().file_dialog_open());
    assert_eq!(h.state().session.doc, before);
    assert!(!h.state().session.can_undo());
    crate::widgets::run_from_ribbon(h.state_mut(), "insert.textFromFile", json!({}));
    assert!(h.state().file_dialog_open());
    assert_eq!(shown.borrow()[0].0, FileDialogRequest::Open { purpose: "document".into() });
}

/// A selected HTML file replaces the selection once, with formatting and one undo step.
#[test]
fn text_from_file_pick_inserts_once_and_preserves_cancel_and_failure() {
    use wordcraft_doc::{Document, Pos, StoryRef};
    let dir = std::env::temp_dir().join(format!("wordcraft-text-from-file-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let source = dir.join("original.html");
    let bytes = b"<p><b>Inserted</b> body.</p><p><i>Second source.</i></p>";
    std::fs::write(&source, bytes).unwrap();
    let (mut a, shown) = async_app();
    a.session = Session::new(Document::from_text("Before REPLACE after."));
    a.session.sel = wordcraft_engine::Selection { anchor: Pos::body(0, 7), focus: Pos::body(0, 14) };
    let before = a.session.doc.clone();
    let selection = a.session.sel.clone();
    let revision = a.session.rev();
    let mut expected = Session::new(before.clone());
    expected.sel = selection.clone();
    expected.run("insert.textFromFile", &json!({"path": source})).unwrap();

    assert_eq!(a.run("insert.textFromFile", json!({})).unwrap()["pending"], "textFromFile");
    a.run("insert.textFromFile", json!({})).unwrap();
    assert_eq!(shown.borrow().len(), 1, "one pending picker only");
    assert_eq!(a.session.doc, before);
    assert_eq!(a.session.rev(), revision);
    answer(&shown, Some(&source.to_string_lossy()));
    a.poll_file_dialog().unwrap().unwrap();
    assert_eq!(a.session.doc, expected.doc);
    assert!(body_text(&a).contains("Inserted body."));
    assert!(!body_text(&a).contains("REPLACE"));
    a.run("edit.undo", json!({})).unwrap();
    assert_eq!(a.session.doc, before);
    assert!(!a.session.can_undo(), "insertion is one edit");
    a.run("edit.redo", json!({})).unwrap();
    assert_eq!(a.session.doc, expected.doc);

    for outcome in ["cancel", "disconnect", "missing"] {
        let before = a.session.doc.clone();
        let revision = a.session.rev();
        let selection = a.session.sel.clone();
        a.run("insert.textFromFile", json!({})).unwrap();
        match outcome {
            "cancel" => answer(&shown, None),
            "disconnect" => {
                shown.borrow_mut().pop();
            }
            _ => answer(&shown, Some(&dir.join("missing.html").to_string_lossy())),
        }
        let result = a.poll_file_dialog().unwrap();
        assert_eq!(result.is_ok(), outcome != "missing");
        assert_eq!(a.session.doc, before);
        assert_eq!(a.session.sel, selection);
        assert_eq!(a.session.rev(), revision);
    }
    assert_eq!(std::fs::read(&source).unwrap(), bytes);
    assert!(a.execute("insert.textFromFile", json!({})).unwrap_err().contains("`path`"));
    assert!(a.run("insert.textFromFile", json!({"path": 42})).is_err());
    assert!(!a.file_dialog_open(), "agent calls and invalid explicit paths never ask");
    a.execute("insert.textFromFile", json!({"path": source})).unwrap();
    assert!(shown.borrow().is_empty());
    assert_eq!(a.session.doc.plain_text(StoryRef::Body).matches("Inserted").count(), 2);
}

/// A late reply must not insert into a replacement document, and protection is checked twice.
#[test]
fn text_from_file_pick_respects_document_identity_and_protection() {
    use wordcraft_doc::Document;
    let (mut a, shown) = async_app();
    a.run("insert.textFromFile", json!({})).unwrap();
    a.session = Session::new(Document::from_text("Replacement document."));
    let replacement = a.session.doc.clone();
    answer(&shown, Some("missing.html"));
    assert_eq!(a.poll_file_dialog().unwrap().unwrap()["cancelled"], true);
    assert_eq!(a.session.doc, replacement);
    assert!(!a.session.can_undo());

    a.run("review.restrict", json!({"mode": "readOnly"})).unwrap();
    assert!(a.run("insert.textFromFile", json!({})).is_err());
    assert!(shown.borrow().is_empty() && !a.file_dialog_open());
    a.run("review.restrict", json!({"stop": true})).unwrap();
    a.run("insert.textFromFile", json!({})).unwrap();
    a.run("review.restrict", json!({"mode": "readOnly"})).unwrap();
    let protected = a.session.doc.clone();
    answer(&shown, Some("missing.html"));
    assert!(a.poll_file_dialog().unwrap().is_err());
    assert_eq!(a.session.doc, protected, "the reply goes through normal protection checks");
    a.ui.start_screen = true;
    assert!(a.start_screen());
    assert!(!a.has_document());
    assert!(a.run("insert.textFromFile", json!({})).is_err());
    assert!(shown.borrow().is_empty());
}

/// The blocking host and the built-in fallback finish the same insertion operation.
#[test]
fn text_from_file_blocking_and_unavailable_hosts_use_the_same_followup() {
    let dir = std::env::temp_dir().join(format!("wordcraft-text-from-file-hosts-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let source = dir.join("original.txt");
    std::fs::write(&source, "Original imported text.").unwrap();
    let picked = source.to_string_lossy().into_owned();
    let services = Services {
        pick_open: Some(Box::new(move |purpose| {
            assert_eq!(purpose, "document");
            Some(picked.clone())
        })),
        ..Default::default()
    };
    let mut blocking = WordApp::new(Session::new(wordcraft_doc::Document::new()), services);
    blocking.run("insert.textFromFile", json!({})).unwrap();
    assert!(body_text(&blocking).contains("Original imported text."));
    let (mut fallback, shown) = async_app();
    fallback.run("insert.textFromFile", json!({})).unwrap();
    shown.borrow_mut().pop().unwrap().1.send(Err("no original synthetic host".into())).unwrap();
    assert!(fallback.poll_file_dialog().is_none());
    assert!(fallback.file_dialog_open());
    fallback.close_file_browser(Some(source));
    assert!(!fallback.file_dialog_open());
    assert!(body_text(&fallback).contains("Original imported text."));
}

const UNSAVED: &str = "My unsaved novel chapter";

/// Original Word 97 compound file: one compressed text piece, built from MS-DOC's FIB/Clx.
fn legacy_word_bytes() -> Vec<u8> {
    use std::io::{Cursor, Write};
    let text = b"Legacy contract\r";
    let mut word = vec![0u8; 0x600];
    for (at, value) in [(0, 0xA5ECu16), (2, 0x00C1), (0x0A, 0x1000), (0x0C, 0x00BF), (0x20, 14), (0x3E, 22), (0x98, 0x005D)] {
        word[at..at + 2].copy_from_slice(&value.to_le_bytes());
    }
    word[0x40..0x44].copy_from_slice(&0x1000u32.to_le_bytes());
    word[0x4C..0x50].copy_from_slice(&(text.len() as u32).to_le_bytes());
    let mut clx = vec![2];
    clx.extend_from_slice(&16u32.to_le_bytes());
    clx.extend_from_slice(&0u32.to_le_bytes());
    clx.extend_from_slice(&(text.len() as u32).to_le_bytes());
    clx.extend_from_slice(&[0, 0]);
    clx.extend_from_slice(&(0x4000_0000u32 | (2 * 0x600)).to_le_bytes());
    clx.extend_from_slice(&[0, 0]);
    let pair = 0x9A + 33 * 8;
    word[pair..pair + 4].copy_from_slice(&0x40u32.to_le_bytes());
    word[pair + 4..pair + 8].copy_from_slice(&(clx.len() as u32).to_le_bytes());
    word.extend_from_slice(text);
    let mut table = vec![0; 0x40];
    table.extend_from_slice(&clx);
    let mut file = cfb::CompoundFile::create(Cursor::new(Vec::new())).unwrap();
    for (name, data) in [("/WordDocument", word), ("/0Table", table)] {
        file.create_stream(name).unwrap().write_all(&data).unwrap();
    }
    file.into_inner().into_inner()
}

/// #2445: Save on an imported binary Word file asks for DOCX, preserving the import on Cancel.
#[test]
fn imported_word_save_asks_for_docx_and_preserves_the_original() {
    for ext in ["doc", "DOT", "DOC", "dot"] {
        let dir = scratch(&format!("imported-{ext}"));
        let original = dir.join(format!("contract.{ext}"));
        let bytes = legacy_word_bytes();
        std::fs::write(&original, &bytes).unwrap();
        let (mut a, shown) = async_app();
        a.run("file.open", json!({"path": original.to_string_lossy()})).unwrap();
        assert!(a.session.doc.plain_text(wordcraft_doc::StoryRef::Body).contains("Legacy contract"));
        a.run("text.insert", json!({"text": "Revised "})).unwrap();
        let draft = a.session.doc.clone();
        let revision = a.session.rev();
        let result = a.run("file.save", json!({})).unwrap();
        assert_eq!(result["pending"], "saveAs");
        assert_eq!(shown.borrow()[0].0, FileDialogRequest::Save { name: "contract.docx".into(), dir: Some(dir.to_string_lossy().into_owned()) });
        answer(&shown, None);
        assert_eq!(a.poll_file_dialog().unwrap().unwrap()["saved"], false);
        assert_eq!(a.session.doc, draft);
        assert_eq!(a.session.rev(), revision);
        assert!(a.session.dirty);
        assert_eq!(a.session.path.as_deref(), Some(original.as_path()));
        assert_eq!(std::fs::read(&original).unwrap(), bytes);

        a.run("file.save", json!({})).unwrap();
        let saved = dir.join("revised.docx");
        answer(&shown, Some(&saved.to_string_lossy()));
        assert_eq!(a.poll_file_dialog().unwrap().unwrap()["saved"], true);
        assert!(!a.session.dirty);
        assert_eq!(a.session.path.as_deref(), Some(saved.as_path()));
        assert!(saved_text(&saved).contains("Revised Legacy contract"));
        assert_eq!(std::fs::read(&original).unwrap(), bytes);
        // The new supported path saves directly, without another chooser.
        a.run("text.insert", json!({"text": "Again "})).unwrap();
        assert_eq!(a.run("file.save", json!({})).unwrap()["saved"], true);
        assert!(shown.borrow().is_empty());
        assert!(saved_text(&saved).contains("Again "));
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn imported_word_close_waits_for_save_as_and_keeps_failed_or_cancelled_drafts() {
    let dir = scratch("imported-close");
    let original = dir.join("contract.doc");
    let bytes = legacy_word_bytes();
    std::fs::write(&original, &bytes).unwrap();
    let (mut a, shown) = async_app();
    a.run("file.open", json!({"path": original.to_string_lossy()})).unwrap();
    a.run("text.insert", json!({"text": "Revised "})).unwrap();
    let draft = a.session.doc.clone();

    a.run("file.close", json!({})).unwrap();
    assert_eq!(a.run("ui.saveChanges", json!({"answer": "save"})).unwrap()["pending"], "saveAs");
    assert!(a.has_document() && !a.quit_requested);
    answer(&shown, Some(&dir.join("missing").join("contract.docx").to_string_lossy()));
    let error = a.poll_file_dialog().unwrap().unwrap_err();
    assert!(error.contains("still open"), "{error}");
    assert!(matches!(a.dialog, Some(crate::dialogs::Dialog::SaveChanges { .. })));
    assert!(a.has_document() && a.session.dirty && !a.quit_requested);
    assert_eq!(a.session.path.as_deref(), Some(original.as_path()));
    assert_eq!(std::fs::read(&original).unwrap(), bytes);
    assert_eq!(a.session.doc.plain_text(wordcraft_doc::StoryRef::Body), draft.plain_text(wordcraft_doc::StoryRef::Body));

    a.run("ui.saveChanges", json!({"answer": "save"})).unwrap();
    answer(&shown, None);
    assert_eq!(a.poll_file_dialog().unwrap().unwrap()["done"], false);
    assert!(a.has_document() && a.session.dirty && !a.quit_requested);
    assert_eq!(a.session.path.as_deref(), Some(original.as_path()));

    a.run("file.close", json!({})).unwrap();
    a.run("ui.saveChanges", json!({"answer": "save"})).unwrap();
    let saved = dir.join("contract.docx");
    answer(&shown, Some(&saved.to_string_lossy()));
    assert_eq!(a.poll_file_dialog().unwrap().unwrap()["done"], true);
    // File › Close keeps the window (#1712): the document closes once the DOCX save succeeds.
    assert!(!a.has_document() && !a.quit_requested, "Close runs only after the DOCX save succeeds");
    assert!(saved_text(&saved).contains("Revised Legacy contract"));
    assert_eq!(std::fs::read(&original).unwrap(), bytes);
    let _ = std::fs::remove_dir_all(dir);
}

/// A late Save As answer belongs to the imported document that opened the picker: once that
/// document is closed, it writes nothing.
#[test]
fn imported_word_stale_save_as_never_writes_the_replacement_document() {
    for close in [false, true] {
        let dir = scratch(if close { "imported-stale-close" } else { "imported-stale-save" });
        let original = dir.join("contract.doc");
        let bytes = legacy_word_bytes();
        std::fs::write(&original, &bytes).unwrap();
        let destination = dir.join("existing.docx");
        let sentinel = b"Existing destination must survive";
        std::fs::write(&destination, sentinel).unwrap();
        let (mut a, shown) = async_app();
        a.run("file.open", json!({"path": original})).unwrap();
        typed(&mut a);
        if close {
            a.run("file.close", json!({})).unwrap();
            a.run("ui.saveChanges", json!({"answer": "save"})).unwrap();
        } else {
            a.run("file.save", json!({})).unwrap();
        }
        assert!(a.file_dialog_open());
        let previous = a.session.document_id();
        // Automation bypasses the user prompt and can close a document during a picker.
        a.execute("file.closeDocument", json!({"force": true})).unwrap();
        typed(&mut a);
        assert_ne!(previous, a.session.document_id());
        let draft = a.session.doc.clone();
        let revision = a.session.rev();
        answer(&shown, Some(&destination.to_string_lossy()));
        let _ = a.poll_file_dialog().unwrap();
        assert!(std::fs::read(&destination).unwrap() == sentinel, "stale picker overwrote the destination");
        assert_eq!(std::fs::read(&original).unwrap(), bytes);
        assert_eq!(a.session.doc, draft);
        assert_eq!(a.session.rev(), revision);
        assert!(a.session.dirty && a.session.path.is_none() && !a.quit_requested);
    }
}

#[test]
fn imported_word_programmatic_and_explicit_saves_never_open_dialogs() {
    let dir = scratch("imported-explicit");
    let original = dir.join("contract.doc");
    let bytes = legacy_word_bytes();
    std::fs::write(&original, &bytes).unwrap();
    let (mut a, shown) = async_app();
    a.run("file.open", json!({"path": original.to_string_lossy()})).unwrap();
    a.run("text.insert", json!({"text": "Revised "})).unwrap();
    let error = a.execute("file.save", json!({})).unwrap_err();
    assert!(error.contains("can't save as `.doc`"), "{error}");
    let error = a.run("file.save", json!({"path": original.to_string_lossy()})).unwrap_err();
    assert!(error.contains("can't save as `.doc`"), "{error}");
    assert!(shown.borrow().is_empty());
    assert!(a.session.dirty);
    assert_eq!(a.session.path.as_deref(), Some(original.as_path()));
    assert_eq!(std::fs::read(&original).unwrap(), bytes);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn imported_word_save_controls_ask_for_docx() {
    use egui_kittest::kittest::Queryable;
    let dir = scratch("imported-entry-points");
    let original = dir.join("contract.doc");
    let bytes = legacy_word_bytes();
    std::fs::write(&original, &bytes).unwrap();
    let (mut a, shown) = async_app();
    a.run("ui.language", json!({"value": "en"})).unwrap();
    a.run("file.open", json!({"path": original})).unwrap();
    typed(&mut a);
    a.run("ui.backstage", json!({"value": true, "page": "home"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(4);
    h.get_by_label("Save").click();
    h.run_steps(3);
    assert!(h.state().file_dialog_open(), "the Save button asks for a supported target");
    assert_eq!(shown.borrow()[0].0, FileDialogRequest::Save { name: "contract.docx".into(), dir: Some(dir.to_string_lossy().into_owned()) });
    answer(&shown, None);
    h.run_steps(3);

    h.state_mut().run("ui.backstage", json!({"value": false})).unwrap();
    h.state_mut().canvas.want_focus = true;
    h.run_steps(6);
    assert!(h.state().canvas.focused, "Mod+S starts in the editor");
    h.event(egui::Event::Key { key: egui::Key::S, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND });
    h.run_steps(3);
    assert!(h.state().file_dialog_open(), "the focused editor's Mod+S asks too");
    assert_eq!(shown.borrow()[0].0, FileDialogRequest::Save { name: "contract.docx".into(), dir: Some(dir.to_string_lossy().into_owned()) });
    answer(&shown, None);
    h.run_steps(3);
    assert!(h.state().session.dirty);
    assert_eq!(h.state().session.path.as_deref(), Some(original.as_path()));
    assert_eq!(std::fs::read(&original).unwrap(), bytes);
}

/// Dialogs the fake host was asked to show, each with the channel its answer goes through.
type Shown = Rc<RefCell<Vec<(FileDialogRequest, Sender<FileDialogAnswer>)>>>;

/// An app whose host shows dialogs asynchronously: nothing is answered until the test does.
fn async_app() -> (WordApp, Shown) {
    let shown: Shown = Rc::default();
    let log = shown.clone();
    let services = Services {
        file_dialog: Some(Box::new(move |req| {
            let (tx, rx) = channel();
            log.borrow_mut().push((req, tx));
            rx
        })),
        ..Default::default()
    };
    (WordApp::new(Session::new(wordcraft_doc::Document::new()), services), shown)
}

/// Answer the dialog the host is showing (the last one asked for).
fn answer(shown: &Shown, picked: Option<&str>) {
    answer_all(shown, picked.as_slice());
}

/// Answer the dialog with several picked paths (none: cancelled).
fn answer_all(shown: &Shown, picked: &[&str]) {
    let (_, tx) = shown.borrow_mut().pop().unwrap();
    tx.send(Ok(picked.iter().map(|p| p.to_string()).collect())).unwrap();
}

/// Giving the system dialog up (File › Open › Browse in WordCraft…) tells the host to cancel its
/// waiting request, so a portal that stopped answering cannot keep Save As stuck.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn giving_up_a_file_dialog_cancels_the_host_request() {
    let cancelled = Rc::new(std::cell::Cell::new(false));
    let flag = cancelled.clone();
    let services = Services { cancel_file_dialog: Some(Box::new(move || flag.set(true))), ..Default::default() };
    let mut a = WordApp::new(Session::new(wordcraft_doc::Document::new()), services);
    let (tx, rx) = channel();
    a.file_dialog = Some(PendingDialog {
        rx,
        req: FileDialogRequest::Save { name: "Document1.docx".into(), dir: None },
        after: AfterPick::Export { ext: "pdf".into() },
    });
    a.give_up_file_dialog();
    assert!(cancelled.get(), "the host is told to stop waiting");
    assert!(a.file_dialog.is_none(), "the pending dialog is taken as cancelled");
    drop(tx);
}

fn typed(a: &mut WordApp) {
    a.run("text.insert", json!({"text": UNSAVED})).unwrap();
    assert!(a.session.dirty);
}

fn body_text(a: &WordApp) -> String {
    a.session.doc.plain_text(wordcraft_doc::StoryRef::Body)
}

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::path::absolute(std::env::temp_dir().join(format!("wordcraft-ui-dialogs-{name}-{}", std::process::id()))).expect("temp dir");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn saved_text(path: &std::path::Path) -> String {
    wordcraft_engine::io::open_path(path).unwrap().plain_text(wordcraft_doc::StoryRef::Body)
}

/// Save as Word Template (#2852) suggests a .dotx in the user templates folder, which is made
/// on first use; the picked path is saved as a template. A folder named in File › Options
/// replaces the app's own.
#[test]
fn save_as_template_starts_in_the_templates_folder() {
    let dir = scratch("save-template");
    let own = dir.join("Templates");
    let (mut a, shown) = async_app();
    a.services.templates_dir = Some(own.clone());
    typed(&mut a);
    let r = a.run("ui.saveAsTemplate", json!({})).unwrap();
    assert!(own.is_dir(), "the app's templates folder is made on first use");
    assert_eq!(r["dir"], json!(own.to_string_lossy()));
    assert_eq!(shown.borrow()[0].0, FileDialogRequest::Save { name: "Document1.dotx".into(), dir: Some(own.to_string_lossy().into_owned()) });
    let path = own.join("Memo.dotx");
    answer(&shown, Some(&path.to_string_lossy()));
    let ctx = egui::Context::default();
    ctx.run_ui(egui::RawInput::default(), |ui| a.logic(ui.ctx())).drop_without_applying_deltas();
    assert!(path.is_file(), "saved as a template");
    assert_eq!(saved_text(&path), UNSAVED);
    let listed = wordcraft_engine::cmd::user_templates::list_templates(&own.to_string_lossy()).unwrap();
    assert_eq!(listed.templates.iter().map(|t| t.label.as_str()).collect::<Vec<_>>(), ["Memo"]);

    // A folder chosen in Options wins.
    let chosen = dir.join("Chosen");
    std::fs::create_dir_all(&chosen).unwrap();
    a.run("file.options", json!({"userTemplatesFolder": chosen.to_string_lossy()})).unwrap();
    assert_eq!(a.user_templates_dir(), Some(chosen.clone()));
    a.run("ui.saveAsTemplate", json!({})).unwrap();
    assert!(matches!(&shown.borrow()[0].0, FileDialogRequest::Save { name, dir: Some(d) } if name == "Memo.dotx" && *d == chosen.to_string_lossy()));
    answer(&shown, None);
    let _ = std::fs::remove_dir_all(&dir);
}

/// #4143: Save As starts in the folder of the open file, not in the home folder; a document
/// that was never saved has no folder to offer.
#[test]
fn save_as_starts_in_the_folder_of_the_open_file() {
    let dir = scratch("save-as-folder");
    let opened = dir.join("one.docx");
    wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("original"))
        .run("file.save", &json!({"path": opened.to_string_lossy()}))
        .unwrap();
    let (mut a, shown) = async_app();
    a.services.templates_dir = Some(dir.join("Templates"));
    a.run("file.open", json!({"path": opened.to_string_lossy()})).unwrap();
    a.save_as_dialog();
    assert_eq!(shown.borrow()[0].0, FileDialogRequest::Save { name: "one.docx".into(), dir: Some(dir.to_string_lossy().into_owned()) });
    answer(&shown, None);

    let (mut fresh, shown) = async_app();
    typed(&mut fresh);
    fresh.save_as_dialog();
    assert_eq!(shown.borrow()[0].0, FileDialogRequest::Save { name: format!("{UNSAVED}.docx"), dir: None });
    answer(&shown, None);
    let _ = std::fs::remove_dir_all(&dir);
}

/// #7772: a new document saved as plain text is that file from now on, and the next Save As
/// starts from its name, type and folder instead of `.docx` (what a text file merely opened is
/// offered). A save to another file of its own goes on from that file.
#[test]
fn save_as_after_a_plain_text_save_starts_from_that_file() {
    let dir = scratch("save-copy");
    let (mut a, shown) = async_app();
    a.run("text.insert", json!({"text": "Hello"})).unwrap();
    let copy = dir.join("notes.txt");
    a.run("file.saveAs", json!({"path": copy.to_string_lossy()})).unwrap();
    // A plain-text save asks for its encoding first (File Conversion): the default choice.
    a.run("ui.fileConversion", json!({"answer": "ok"})).unwrap();
    assert!(copy.exists(), "the copy is written");
    assert_eq!(a.session.path.as_deref(), Some(copy.as_path()), "plain text is the document's file now");

    a.save_as_dialog();
    let (name, folder) = match &shown.borrow()[0].0 {
        FileDialogRequest::Save { name, dir } => (name.clone(), dir.clone()),
        other => panic!("Save As asked {other:?}"),
    };
    answer(&shown, None);
    let _ = a.poll_file_dialog();
    assert_eq!(name, "notes.txt", "the copy's name");
    let filters = save_filters(&name);
    let first: Vec<&str> = filters.first().map(|f| f.1.iter().map(String::as_str).collect()).unwrap_or_default();
    assert_eq!(first, ["txt"], "the copy's type comes first: {filters:?}");
    assert_eq!(folder.as_deref(), Some(&*dir.to_string_lossy()), "the copy's folder");

    // The in-app chooser asks the same.
    a.run("ui.fileBrowser", json!({"purpose": "save"})).unwrap();
    let browser = a.file_browser.open.take().expect("the chooser is open");
    assert_eq!(browser.name, "notes.txt", "the chooser offers the copy's name");

    let own = dir.join("notes.docx");
    a.run("file.saveAs", json!({"path": own.to_string_lossy()})).unwrap();
    a.save_as_dialog();
    assert!(matches!(&shown.borrow()[0].0, FileDialogRequest::Save { name, .. } if name == "notes.docx"), "a file of its own goes on from that file");
    answer(&shown, None);
    let _ = a.poll_file_dialog();
    let _ = std::fs::remove_dir_all(&dir);
}

/// #7772: a new document saved as a copy (Markdown, #2376) stays untitled, but the next Save As
/// starts from the copy's name, type and folder; a save to a file of its own forgets the copy.
#[test]
fn save_as_after_a_copy_starts_from_the_copy() {
    let dir = scratch("save-md-copy");
    let (mut a, shown) = async_app();
    a.run("text.insert", json!({"text": "Hello"})).unwrap();
    let copy = dir.join("notes.md");
    a.run("file.saveAs", json!({"path": copy.to_string_lossy()})).unwrap();
    assert!(copy.exists(), "the copy is written");
    assert!(a.session.path.is_none(), "Markdown from a new document is a copy: the document stays untitled");
    a.save_as_dialog();
    assert_eq!(shown.borrow()[0].0, FileDialogRequest::Save { name: "notes.md".into(), dir: Some(dir.to_string_lossy().into_owned()) });
    answer(&shown, None);
    let _ = a.poll_file_dialog();

    // A copy saved from a document with a file of its own leaves Save As on that file.
    let own = dir.join("notes.docx");
    a.run("file.saveAs", json!({"path": own.to_string_lossy()})).unwrap();
    a.run("file.saveAs", json!({"path": dir.join("other.md").to_string_lossy()})).unwrap();
    assert_eq!(a.session.path.as_deref(), Some(own.as_path()));
    a.save_as_dialog();
    assert!(matches!(&shown.borrow()[0].0, FileDialogRequest::Save { name, .. } if name == "notes.docx"), "{:?}", shown.borrow()[0].0);
    answer(&shown, None);
    let _ = a.poll_file_dialog();
    let _ = std::fs::remove_dir_all(&dir);
}

/// #7772: a name given after the copy was written wins over the copy's.
#[test]
fn save_as_after_a_copy_then_a_rename_offers_the_new_name() {
    let dir = scratch("save-copy-rename");
    let (mut a, shown) = async_app();
    a.run("text.insert", json!({"text": "Hello"})).unwrap();
    a.run("file.saveAs", json!({"path": dir.join("notes.txt").to_string_lossy()})).unwrap();
    a.run("ui.fileConversion", json!({"answer": "ok"})).unwrap();
    a.run("file.rename", json!({"name": "Revised"})).unwrap();
    a.save_as_dialog();
    assert!(matches!(&shown.borrow()[0].0, FileDialogRequest::Save { name, .. } if name == "Revised.docx"), "{:?}", shown.borrow()[0].0);
    answer(&shown, None);
    let _ = a.poll_file_dialog();
    let _ = std::fs::remove_dir_all(&dir);
}

/// A file opened by a relative path (`wordcraft one.docx`) has an empty parent: Save As starts
/// in the working folder, not with an empty folder the dialog would drop.
#[test]
fn save_as_starts_in_the_working_folder_for_a_relative_path() {
    let (mut a, shown) = async_app();
    typed(&mut a);
    a.session.path = Some(std::path::PathBuf::from("one.docx"));
    a.save_as_dialog();
    let cwd = std::env::current_dir().unwrap().to_string_lossy().into_owned();
    assert_eq!(shown.borrow()[0].0, FileDialogRequest::Save { name: "one.docx".into(), dir: Some(cwd) });
    answer(&shown, None);
}

/// Save As returns at once (the UI keeps running); the frame loop saves once the answer arrives.
#[test]
fn save_as_answer_arriving_later_is_saved() {
    let dir = scratch("later");
    let path = dir.join("novel.docx");
    let (mut a, shown) = async_app();
    typed(&mut a);
    a.save_as_dialog();
    assert!(a.file_dialog_open());
    // A new document is offered its first words as its name, as in Word (#5793).
    assert_eq!(shown.borrow()[0].0, FileDialogRequest::Save { name: format!("{UNSAVED}.docx"), dir: None });
    let ctx = egui::Context::default();
    let frame = |a: &mut WordApp| ctx.run_ui(egui::RawInput::default(), |ui| a.logic(ui.ctx())).drop_without_applying_deltas();
    frame(&mut a);
    assert!(a.session.dirty, "nothing saved before the user answers");
    answer(&shown, Some(&path.to_string_lossy()));
    frame(&mut a);
    assert!(!a.file_dialog_open());
    assert!(!a.session.dirty);
    assert!(saved_text(&path).contains(UNSAVED));
    let _ = std::fs::remove_dir_all(&dir);
}

/// #689: Save As honours the filename typed in the dialog, not just the folder: a document
/// opened as `a/one.docx` and saved as `b/two.docx` is written there and takes that path.
#[test]
fn save_as_with_a_new_filename_saves_under_it() {
    let dir = scratch("rename");
    let opened = dir.join("one.docx");
    let picked = dir.join("sub").join("two.docx");
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("original"))
        .run("file.save", &json!({"path": opened.to_string_lossy()}))
        .unwrap();
    let (mut a, shown) = async_app();
    a.run("file.open", json!({"path": opened.to_string_lossy()})).unwrap();
    assert_eq!(a.session.path.as_deref(), Some(opened.as_path()));
    a.save_as_dialog();
    answer(&shown, Some(&picked.to_string_lossy()));
    let r = a.poll_file_dialog().unwrap().unwrap();
    assert_eq!(r, json!({"saved": true}), "the save-as succeeded");
    assert_eq!(a.session.path.as_deref(), Some(picked.as_path()), "the picked filename is the document's path");
    assert!(picked.is_file(), "the file is written under the picked name");
    assert!(saved_text(&picked).contains("original"));
    // F12 (file.saveAs without a path) lands in the same dialog, suggesting the new name.
    let r = a.run("file.saveAs", json!({})).unwrap();
    assert_eq!(r, json!({"saved": false}));
    assert!(a.file_dialog_open(), "F12's saveAs request opens the dialog");
    assert_eq!(shown.borrow()[0].0, FileDialogRequest::Save { name: "two.docx".into(), dir: Some(dir.join("sub").to_string_lossy().into_owned()) });
    let _ = std::fs::remove_dir_all(&dir);
}

/// Backstage File > Save > Save As page > Browse… picks a folder that can't be written to
/// (missing, no permission...): the write fails, but the page previously said nothing about
/// it, leaving the user with a Browse… button and no document, no clue why. The failure now
/// reaches the status bar, and the document (and its unsaved text) stays open regardless.
#[test]
fn a_failed_save_as_says_so_and_keeps_the_document() {
    let dir = scratch("write-fails");
    let bogus = dir.join("does-not-exist").join("out.docx");
    let (mut a, shown) = async_app();
    typed(&mut a);
    a.run("ui.backstage", json!({"value": true, "page": "saveAs"})).unwrap();
    a.save_as_dialog();
    answer(&shown, Some(&bogus.to_string_lossy()));
    let r = a.poll_file_dialog().unwrap().unwrap();
    assert_eq!(r["saved"], false, "the write failed");
    assert!(!bogus.exists());
    assert!(a.ui.backstage, "backstage stays open: nothing was actually saved");
    assert!(a.has_document() && body_text(&a).contains(UNSAVED), "the document and its text are kept");
    let msg = a.status_msg.as_ref().map(|(m, _)| m.clone()).unwrap_or_default();
    assert!(!msg.is_empty(), "the failure is no longer silent");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The AutoSave switch's own Save As (clicked while blocked on `Unsaved`, chrome.rs) goes
/// through the same `AfterPick::SaveAs` arm as Backstage's, under `AfterSave::AutoSave`
/// instead of `AfterSave::Nothing`: a write failure there must reach the status bar too
/// (visible here, since the switch only shows while Backstage is closed), and AutoSave must
/// stay off rather than claim coverage it doesn't have (the raw `autosave` flag defaults to
/// `true`; what actually governs coverage is `autosaves()`, the flag plus the block).
#[test]
fn a_failed_autosave_switch_save_as_says_so_and_leaves_autosave_off() {
    let dir = scratch("autosave-switch-write-fails");
    let bogus = dir.join("does-not-exist").join("out.docx");
    let (mut a, shown) = async_app();
    typed(&mut a);
    assert!(matches!(a.autosave_block(), Some(crate::AutoSaveBlock::Unsaved)), "a new document blocks AutoSave until saved");
    assert!(!a.autosaves(), "blocked: AutoSave isn't covering the document yet");
    a.save_as(AfterSave::AutoSave);
    answer(&shown, Some(&bogus.to_string_lossy()));
    let r = a.poll_file_dialog().unwrap().unwrap();
    assert_eq!(r["saved"], false, "the write failed");
    assert!(!a.autosaves(), "still blocked: the save that would have lifted it never happened");
    assert!(a.session.path.is_none(), "unsaved: the write never actually landed");
    assert!(a.has_document() && body_text(&a).contains(UNSAVED), "the document and its text are kept");
    let msg = a.status_msg.as_ref().map(|(m, _)| m.clone()).unwrap_or_default();
    assert!(!msg.is_empty(), "the failure is no longer silent");
    let _ = std::fs::remove_dir_all(&dir);
}

/// While a dialog is open, more Save As / Open / Export / Picture clicks don't open a second one.
#[test]
fn a_second_dialog_while_one_is_open_is_ignored() {
    let (mut a, shown) = async_app();
    a.save_as_dialog();
    a.save_as_dialog();
    a.open_dialog();
    a.export_dialog("pdf");
    a.pick_picture();
    assert_eq!(shown.borrow().len(), 1, "only the first dialog was shown");
    answer(&shown, None);
    a.poll_file_dialog();
    assert!(!a.file_dialog_open());
    a.open_dialog();
    assert_eq!(shown.borrow().len(), 1, "a new dialog once the first was answered");
    assert_eq!(shown.borrow()[0].0, FileDialogRequest::Open { purpose: "document".into() });
}

/// #2313: Export PDF from the command search (no path given) asks where to save it, as the
/// Backstage's Export button does, instead of failing with "bad parameters: `path` (string)
/// is required" on the status bar.
#[test]
fn export_pdf_without_a_path_asks_where_to_save() {
    let (mut a, shown) = async_app();
    let r = a.run("file.exportPdf", json!({})).unwrap();
    assert_eq!(r, json!({"exported": false}));
    assert_eq!(shown.borrow()[0].0, FileDialogRequest::Save { name: format!("{}.pdf", a.title_stem()), dir: None });
    let dir = scratch("export-pdf");
    let picked = dir.join("out.pdf");
    answer(&shown, Some(&picked.to_string_lossy()));
    let r = a.poll_file_dialog().unwrap().unwrap();
    assert_eq!(r["path"], json!(picked.to_string_lossy().to_string()));
    let bytes = std::fs::read(&picked).unwrap();
    assert!(bytes.starts_with(b"%PDF"), "a PDF is written to the picked path");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A synchronous web save failure must not stamp a save that never reached its destination.
#[test]
fn failed_web_saves_restore_the_save_stamps() {
    for id in ["file.save", "file.saveAs"] {
        for (name, hosted, dirty, expected_calls) in [
            ("draft.unsupported", false, true, vec![]),
            ("draft.docx", false, true, vec!["download"]),
            ("draft.docx", true, true, vec!["host"]),
            ("draft.docx", false, false, vec!["download"]),
        ] {
            let calls = Rc::new(RefCell::new(Vec::new()));
            let downloaded = calls.clone();
            let host_calls = calls.clone();
            let services = Services {
                download: Some(Box::new(move |_, _| {
                    downloaded.borrow_mut().push("download");
                    Err("download refused".into())
                })),
                host_save: hosted.then(|| {
                    Box::new(move |_: &str, _: &[u8], _: bool| {
                        host_calls.borrow_mut().push("host");
                        Err("host refused".into())
                    }) as crate::HostSaveFn
                }),
                ..Default::default()
            };
            let mut a = WordApp::new(Session::new(wordcraft_doc::Document::from_text(UNSAVED)), services);
            a.session.dirty = dirty;
            a.session.path = Some("original.docx".into());
            a.session.view.zoom = 1.37;
            a.session.doc.core.created.clear();
            a.session.doc.core.modified = "2020-01-02T03:04:05Z".into();
            a.session.doc.core.last_modified_by = "Previous author".into();
            a.session.doc.core.revision = 7;
            let path_before = a.session.path.clone();
            let core_before = a.session.doc.core.clone();
            let zoom_before = a.session.doc.settings.zoom;
            let undo_before = a.session.undo_depth();
            assert!(a.run(id, json!({"path": name})).is_err(), "{id}: {name}");
            assert_eq!(*calls.borrow(), expected_calls, "{id}: {name}");
            assert_eq!(a.session.doc.core, core_before, "{id}: {name}");
            assert_eq!(a.session.doc.settings.zoom, zoom_before, "{id}: {name}");
            assert_eq!(a.session.undo_depth(), undo_before, "{id}: {name}");
            assert_eq!(a.session.dirty, dirty, "{id}: {name}");
            assert_eq!(a.session.path, path_before, "{id}: {name}");
        }
        let services = Services {
            download: Some(Box::new(|_, bytes| {
                assert!(bytes.starts_with(b"PK"));
                Ok(())
            })),
            ..Default::default()
        };
        let mut a = WordApp::new(Session::new(wordcraft_doc::Document::from_text(UNSAVED)), services);
        a.session.dirty = true;
        let revision_before = a.session.doc.core.revision;
        assert_eq!(a.run(id, json!({"path": "draft.docx"})).unwrap()["downloaded"], "draft.docx");
        assert_eq!(a.session.doc.core.revision, revision_before.saturating_add(1));
        assert_eq!(a.session.doc.core.last_modified_by, a.session.author);
        assert!(!a.session.doc.core.created.is_empty() && !a.session.doc.core.modified.is_empty());
        assert!(!a.session.dirty);
    }
}

/// An explicit web PDF export keeps an existing PDF suffix regardless of ASCII case.
#[test]
fn web_pdf_export_keeps_an_existing_suffix_in_any_case() {
    let downloaded = Rc::new(RefCell::new(Vec::new()));
    let captured = downloaded.clone();
    let services = Services {
        download: Some(Box::new(move |name, bytes| {
            captured.borrow_mut().push((name.to_string(), bytes.starts_with(b"%PDF")));
            Ok(())
        })),
        ..Default::default()
    };
    let mut a = WordApp::new(Session::new(wordcraft_doc::Document::new()), services);
    for (name, expected) in [
        ("Report.pdf", "Report.pdf"),
        ("Report.PDF", "Report.PDF"),
        ("Résumé.PdF", "Résumé.PdF"),
        ("😀.PDF", "😀.PDF"),
        (".hidden.PDF", ".hidden.PDF"),
        ("Report..PDF", "Report..PDF"),
        ("é", "é.pdf"),
        ("😀", "😀.pdf"),
        ("Report.pdf.exe", "Report.pdf.exe.pdf"),
        ("Report.ＰＤＦ", "Report.ＰＤＦ.pdf"),
        ("Report.pdf.", "Report.pdf..pdf"),
        ("Report", "Report.pdf"),
    ] {
        let result = a.execute("file.exportPdf", json!({"path": name})).unwrap();
        assert_eq!(result["downloaded"], expected, "{name}");
        assert_eq!(downloaded.borrow().last().cloned(), Some((expected.to_string(), true)), "{name}");
    }
}

/// #3376: Save as Picture suggests the picture's own extension, writes its original bytes
/// (not a re-encode), and cancelling writes nothing.
#[test]
fn save_picture_asks_where_and_writes_the_original_bytes() {
    let dir = scratch("save-picture");
    let (mut a, shown) = async_app();
    let img = image::RgbaImage::from_pixel(3, 2, image::Rgba([200, 30, 30, 255]));
    let mut png = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    a.run("insert.picture", json!({"data": wordcraft_engine::cmd::insert::base64_encode(&png)})).unwrap();
    // Cancelling writes nothing and says so, as the other Save dialogs do.
    let r = a.run("picture.saveAs", json!({})).unwrap();
    assert_eq!(r, json!({"saved": false}));
    assert_eq!(shown.borrow()[0].0, FileDialogRequest::Save { name: "Document1.png".into(), dir: None });
    answer(&shown, None);
    assert_eq!(a.poll_file_dialog().unwrap().unwrap(), json!({"cancelled": true}));
    // Saving writes exactly the picture's original bytes.
    let picked = dir.join("photo.png");
    a.run("picture.saveAs", json!({})).unwrap();
    assert_eq!(shown.borrow()[0].0, FileDialogRequest::Save { name: "Document1.png".into(), dir: None });
    answer(&shown, Some(&picked.to_string_lossy()));
    let r = a.poll_file_dialog().unwrap().unwrap();
    assert_eq!(r["path"], json!(picked.to_string_lossy().to_string()));
    assert_eq!(std::fs::read(&picked).unwrap(), png);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Open, Save As and Export PNG from the command search (no path) ask for a file the same way.
#[test]
fn file_commands_without_a_path_ask_for_one() {
    let (mut a, shown) = async_app();
    a.run("file.open", json!({})).unwrap();
    assert_eq!(shown.borrow()[0].0, FileDialogRequest::Open { purpose: "document".into() });
    // A second dialog can't open while one is up, so cancel before the next command.
    answer(&shown, None);
    a.poll_file_dialog();
    a.run("file.saveAs", json!({})).unwrap();
    assert!(matches!(shown.borrow()[0].0, FileDialogRequest::Save { .. }));
    answer(&shown, None);
    a.poll_file_dialog();
    a.run("file.exportPng", json!({})).unwrap();
    assert!(matches!(shown.borrow()[0].0, FileDialogRequest::Save { ref name, .. } if name.ends_with(".png")));
}

/// #1445: "Save changes?" → Save on a new document while another file dialog is still open:
/// nothing can be asked, so nothing happens, and the status bar says why.
#[test]
fn save_changes_while_a_file_dialog_is_open_says_so() {
    let (mut a, shown) = async_app();
    typed(&mut a);
    a.open_dialog();
    assert_eq!(shown.borrow().len(), 1);
    a.run("file.close", json!({})).unwrap();
    a.status_msg = None;
    let r = a.run("ui.saveChanges", json!({"answer": "save"})).unwrap();
    assert_eq!(r["done"], false);
    assert!(!a.quit_requested);
    assert!(a.session.dirty && body_text(&a).contains(UNSAVED));
    let msg = a.status_msg.as_ref().map(|(m, _)| m.clone()).unwrap_or_default();
    assert!(msg.contains("file dialog is already open"), "the status bar says why: {msg:?}");
}

/// "Save changes?" → Save on a new document: the held-back Close runs only once the later
/// Save As has actually saved; a cancelled Save As cancels it.
#[test]
fn save_changes_waits_for_the_save_as_answer() {
    let dir = scratch("prompt");
    let path = dir.join("novel.docx");
    let (mut a, shown) = async_app();
    typed(&mut a);
    a.run("file.close", json!({})).unwrap();
    a.run("ui.saveChanges", json!({"answer": "save"})).unwrap();
    answer(&shown, None);
    a.poll_file_dialog();
    assert!(body_text(&a).contains(UNSAVED), "cancelled Save As keeps the document");
    assert!(a.session.dirty);

    a.run("file.close", json!({})).unwrap();
    let r = a.run("ui.saveChanges", json!({"answer": "save"})).unwrap();
    assert_eq!(r["pending"], "saveAs");
    a.poll_file_dialog();
    assert!(a.has_document(), "nothing closes before the save");
    answer(&shown, Some(&path.to_string_lossy()));
    a.poll_file_dialog();
    assert!(!a.has_document(), "closed once saved");
    assert!(saved_text(&path).contains(UNSAVED));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Desktop (#240 on #94): Use an Existing List… asks the host's file dialog for a recipient
/// list and, once the answer arrives, loads it as the mail-merge recipients, not as a document.
#[test]
fn a_recipient_list_picked_later_loads_recipients() {
    let dir = scratch("recipients");
    let csv = dir.join("people.csv");
    std::fs::write(&csv, "First Name,City\nAda,London\nAlan,Wilmslow\n").unwrap();
    let (mut a, shown) = async_app();
    typed(&mut a);
    a.run("ui.openRecipientList", json!({})).unwrap();
    assert_eq!(shown.borrow()[0].0, FileDialogRequest::Open { purpose: "recipients".into() });
    assert!(a.file_dialog_open());
    answer(&shown, Some(&csv.to_string_lossy()));
    a.poll_file_dialog().unwrap().unwrap();
    assert_eq!(a.session.merge.headers, vec!["First Name", "City"]);
    assert_eq!(a.session.merge.rows.len(), 2);
    assert!(body_text(&a).contains(UNSAVED), "the document stays open");
    // Cancelling loads nothing.
    a.run("ui.openRecipientList", json!({})).unwrap();
    answer(&shown, None);
    assert_eq!(a.poll_file_dialog().unwrap().unwrap(), json!({"cancelled": true}));
    assert_eq!(a.session.merge.rows.len(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}

/// #2640 (desktop): Manage Sources › Import… hands the picked Word bibliography file
/// (`Sources.xml`, `b:Sources`) to `references.sources`, and the status says how many
/// sources joined the document. Cancelling imports nothing, and importing the same file
/// twice adds nothing the second time.
#[test]
fn an_imported_sources_file_adds_its_sources() {
    let dir = scratch("sources");
    let xml = dir.join("Sources.xml");
    std::fs::write(
        &xml,
        r#"<b:Sources xmlns:b="http://schemas.openxmlformats.org/officeDocument/2006/bibliography">
  <b:Source><b:Tag>Riv21</b:Tag><b:SourceType>Book</b:SourceType><b:Title>Shared Spaces</b:Title><b:Year>2021</b:Year></b:Source>
</b:Sources>"#,
    )
    .unwrap();
    let (mut a, _) = async_app();
    a.finish_pick(AfterPick::Sources, Some(xml.to_string_lossy().to_string())).unwrap();
    assert_eq!(a.session.doc.sources.len(), 1);
    assert_eq!(a.session.doc.sources[0].tag, "Riv21");
    assert!(a.status_msg.as_ref().is_some_and(|(m, _)| m.contains("Imported 1 source")), "{:?}", a.status_msg);
    assert_eq!(a.finish_pick(AfterPick::Sources, None).unwrap(), json!({"cancelled": true}));
    a.finish_pick(AfterPick::Sources, Some(xml.to_string_lossy().to_string())).unwrap();
    assert_eq!(a.session.doc.sources.len(), 1, "the tag is already here");
    assert!(a.status_msg.as_ref().is_some_and(|(m, _)| m == "No new sources in that file"), "{:?}", a.status_msg);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A workbook with several sheets (#334) shows Select Table; its answer loads that sheet.
#[test]
fn a_workbook_with_several_sheets_asks_which_one() {
    use std::io::Write;
    let dir = scratch("workbook");
    let book = dir.join("people.ods");
    let table = |name: &str, cells: &[&str]| {
        let cells: String = cells
            .iter()
            .map(|c| {
                format!(r#"<table:table-row><table:table-cell office:value-type="string"><text:p>{c}</text:p></table:table-cell></table:table-row>"#)
            })
            .collect();
        format!(r#"<table:table table:name="{name}">{cells}</table:table>"#)
    };
    let content = format!(
        r#"<office:document-content xmlns:office="o" xmlns:table="t" xmlns:text="x"><office:body><office:spreadsheet>{}{}</office:spreadsheet></office:body></office:document-content>"#,
        table("Notes", &["n"]),
        table("Guests", &["Name", "Ada", "Alan"])
    );
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, body) in [("mimetype", "application/vnd.oasis.opendocument.spreadsheet"), ("content.xml", content.as_str())] {
        z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(body.as_bytes()).unwrap();
    }
    std::fs::write(&book, z.finish().unwrap().into_inner()).unwrap();
    let (mut a, shown) = async_app();
    a.run("ui.openRecipientList", json!({})).unwrap();
    answer(&shown, Some(&book.to_string_lossy()));
    a.poll_file_dialog().unwrap().unwrap();
    let Some(crate::dialogs::Dialog::SelectTable { sheets, params, headers: true, .. }) = &a.dialog else { panic!("Select Table expected") };
    assert_eq!(sheets, &["Notes", "Guests"]);
    assert!(a.session.merge.headers.is_empty(), "nothing loads before a sheet is chosen");
    let mut p = params.clone();
    p["sheet"] = json!(2);
    a.load_recipients(p).unwrap();
    assert_eq!(a.session.merge.headers, vec!["Name"]);
    assert_eq!(a.session.merge.rows.len(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn load_system_fonts_runs_hook_when_present() {
    use std::cell::Cell;
    let called = Rc::new(Cell::new(false));
    let called2 = called.clone();
    let services = Services { load_system_fonts: Some(Box::new(move || called2.set(true))), ..Default::default() };
    let mut a = WordApp::new(Session::new(wordcraft_doc::Document::new()), services);
    a.run("font.loadSystem", json!({})).unwrap();
    assert!(called.get());
}

#[test]
fn load_system_fonts_without_hook_reports_status() {
    let mut a = WordApp::new(Session::new(wordcraft_doc::Document::new()), Services::default());
    a.run("font.loadSystem", json!({})).unwrap();
    assert_eq!(a.status_msg.as_ref().map(|(s, _)| s.as_str()), Some("All system fonts are already available."));
}

/// Shape Fill › Picture belongs to the shape (and document) that was selected when the dialog
/// opened: if either changed while the dialog was up, the picked picture is dropped, not
/// applied to whatever is selected now.
#[test]
fn picture_fill_stays_with_the_shape_it_was_opened_for() {
    let png = crate::paste_picture::png_from_rgba(2, 2, vec![255; 16]).unwrap();
    let dir = scratch("fill");
    let path = dir.join("fill.png");
    std::fs::write(&path, png).unwrap();
    let path = path.to_string_lossy().into_owned();
    let filled = |a: &WordApp| matches!(wordcraft_engine::cmd::objects::selected(&a.session), Some((_, wordcraft_doc::para::InlineObject::Shape { extra, .. })) if extra.picture.is_some());
    let setup = || {
        let (mut a, shown) = async_app();
        a.run("insert.shape", json!({"kind": "rectangle", "width": 100, "height": 50})).unwrap();
        a.pick_fill_picture();
        assert_eq!(shown.borrow().len(), 1, "the picker opened");
        (a, shown)
    };
    // Nothing changes while the picker is up: the shape is filled.
    let (mut a, shown) = setup();
    answer(&shown, Some(&path));
    assert!(a.poll_file_dialog().is_some());
    assert!(filled(&a));
    // Another shape is selected meanwhile: the picture is dropped, not put on that one.
    let (mut a, shown) = setup();
    a.run("insert.shape", json!({"kind": "ellipse", "width": 40, "height": 40})).unwrap();
    answer(&shown, Some(&path));
    assert_eq!(a.poll_file_dialog().unwrap().unwrap(), json!({"cancelled": true}));
    assert!(!filled(&a));
    // Another document replaces this one, with a shape in the same place: dropped too.
    let (mut a, shown) = setup();
    a.session.set_document(wordcraft_doc::Document::new());
    a.run("insert.shape", json!({"kind": "rectangle", "width": 100, "height": 50})).unwrap();
    answer(&shown, Some(&path));
    assert_eq!(a.poll_file_dialog().unwrap().unwrap(), json!({"cancelled": true}));
    assert!(!filled(&a));
}

/// The ribbon's Shape Fill › Picture… item opens the picker for the selected shape, and the
/// chosen picture fills that shape (through the menu, not a direct call).
#[test]
fn shape_fill_picture_menu_item_opens_the_picker_and_fills() {
    use egui_kittest::kittest::Queryable;
    let png = crate::paste_picture::png_from_rgba(2, 2, vec![255; 16]).unwrap();
    let dir = scratch("fillmenu");
    let path = dir.join("fill.png");
    std::fs::write(&path, png).unwrap();
    let path = path.to_string_lossy().into_owned();
    let (mut a, shown) = async_app();
    a.run("insert.shape", json!({"kind": "rectangle", "width": 100, "height": 50})).unwrap();
    a.ui.tab = "Shape Format".into();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(6);
    h.get_by_label("Shape Fill").click();
    h.run_steps(3);
    h.get_by_label("Picture… ").click();
    h.run_steps(3);
    assert_eq!(shown.borrow().len(), 1, "the picker opened");
    answer(&shown, Some(&path));
    h.run_steps(4);
    let filled = matches!(wordcraft_engine::cmd::objects::selected(&h.state().session), Some((_, wordcraft_doc::para::InlineObject::Shape { extra, .. })) if extra.picture.is_some());
    assert!(filled, "the picture fills the selected shape");
}

/// The bundled face `file` of family `original` renamed `family` (as long as `original`), so it
/// is a font the database doesn't have.
fn renamed_font(file: &str, original: &str, family: &str) -> Vec<u8> {
    assert_eq!(family.len(), original.len());
    let mut data = std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts").join(file)).unwrap();
    let utf16 = |s: &str| s.encode_utf16().flat_map(u16::to_be_bytes).collect::<Vec<u8>>();
    for (from, to) in [(utf16(original), utf16(family)), (original.as_bytes().to_vec(), family.as_bytes().to_vec())] {
        let mut i = 0;
        while let Some(at) = data.get(i..).and_then(|d| d.windows(from.len()).position(|w| w == from)) {
            data[i + at..i + at + to.len()].copy_from_slice(&to);
            i += at + to.len();
        }
    }
    data
}

fn font_families(a: &mut WordApp) -> Vec<String> {
    let list = a.run("font.list", json!({"all": true})).unwrap();
    list["families"].as_array().unwrap().iter().filter_map(|f| f.as_str().map(str::to_string)).collect()
}

/// #1789: Add Font asks for several files, and every one picked is added; an unreadable file
/// is reported and the rest still go in.
#[test]
fn add_font_imports_every_selected_file() {
    const ALPHA: &str = "Mfpick Alpha 1";
    const BRAVO: &str = "Mfpick Bravo 2";
    let dir = scratch("fonts");
    let alpha = dir.join("MfpickAlpha1-Regular.ttf");
    let junk = dir.join("Junk.ttf");
    let bravo = dir.join("MfpickBravo2-Regular.ttf");
    std::fs::write(&alpha, renamed_font("JetBrainsMono-Regular.ttf", "JetBrains Mono", ALPHA)).unwrap();
    std::fs::write(&junk, b"this is not a font").unwrap();
    std::fs::write(&bravo, renamed_font("JetBrainsMono-Regular.ttf", "JetBrains Mono", BRAVO)).unwrap();

    let (mut a, shown) = async_app();
    a.pick_font();
    assert_eq!(shown.borrow()[0].0, FileDialogRequest::OpenMany { purpose: "font".into() }, "Add Font is multi-select");
    let paths: Vec<String> = [&alpha, &junk, &bravo].iter().map(|p| p.to_string_lossy().into_owned()).collect();
    answer_all(&shown, &paths.iter().map(String::as_str).collect::<Vec<_>>());
    let r = a.poll_file_dialog().unwrap().unwrap();
    assert_eq!(r["added"], 2);
    assert_eq!(r["failed"].as_array().map(Vec::len), Some(1));
    let families = font_families(&mut a);
    assert!(families.iter().any(|f| f == ALPHA) && families.iter().any(|f| f == BRAVO), "both valid fonts were added");
    let msg = a.status_msg.as_ref().map(|(m, _)| m.clone()).unwrap_or_default();
    assert_eq!(msg, "Added 2 fonts; 1 couldn't be read: Junk.ttf");
    for f in [ALPHA, BRAVO] {
        a.run("font.remove", json!({"family": f})).unwrap();
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Only Add Font is multi-select; a cancelled pick adds nothing.
#[test]
fn only_add_font_asks_for_several_files() {
    let (mut a, shown) = async_app();
    a.open_dialog();
    assert_eq!(shown.borrow()[0].0, FileDialogRequest::Open { purpose: "document".into() });
    answer(&shown, None);
    a.poll_file_dialog();
    a.pick_picture();
    assert_eq!(shown.borrow()[0].0, FileDialogRequest::Open { purpose: "picture".into() });
    answer(&shown, None);
    a.poll_file_dialog();
    a.pick_font();
    assert!(matches!(shown.borrow()[0].0, FileDialogRequest::OpenMany { .. }));
    answer_all(&shown, &[]);
    assert_eq!(a.poll_file_dialog().unwrap().unwrap(), json!({"cancelled": true}));
    assert!(!a.file_dialog_open());
}

/// #4843: Insert › Object did nothing, as the button ran `insert.object` with no file. It now asks
/// for a document and inserts its text where the caret is, in one undo step. A cancelled picker
/// leaves nothing behind: no edit, no undo step, no Repeat or macro step.
#[test]
fn insert_object_asks_for_a_document_and_inserts_its_text() {
    let dir = scratch("object");
    let file = dir.join("insert-me.txt");
    std::fs::write(&file, "Text from another document").unwrap();
    let (mut a, shown) = async_app();
    a.run("text.insert", json!({"text": "Before. "})).unwrap();
    let (depth, last) = (a.session.undo_depth(), a.session.last_command.clone());
    // The ribbon button: no path, so the app asks for a file.
    assert_eq!(a.run("insert.object", json!({})).unwrap(), json!({"pending": "insertObject"}));
    assert_eq!(shown.borrow().len(), 1, "the picker is shown");
    assert_eq!(shown.borrow()[0].0, FileDialogRequest::Open { purpose: "object".into() });
    answer(&shown, None);
    assert_eq!(a.poll_file_dialog().unwrap().unwrap(), json!({"cancelled": true}));
    assert_eq!(body_text(&a), "Before. ", "cancelling inserts nothing");
    assert_eq!((a.session.undo_depth(), a.session.last_command.clone()), (depth, last), "and records nothing");
    a.run("insert.object", json!({})).unwrap();
    answer(&shown, Some(&file.to_string_lossy()));
    a.poll_file_dialog().unwrap().unwrap();
    assert!(body_text(&a).starts_with("Before. Text from another document"), "{}", body_text(&a));
    assert_eq!(a.session.undo_depth(), depth + 1, "one undo step");
    a.run("edit.undo", json!({})).unwrap();
    assert_eq!(body_text(&a), "Before. ");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A hostile selection is bounded: only the first MAX_FONTS_PER_PICK are tried.
#[test]
fn a_huge_font_selection_is_capped() {
    let (mut a, _) = async_app();
    let paths: Vec<String> = (0..MAX_FONTS_PER_PICK + 50).map(|i| format!("/nonexistent/f{i}.ttf")).collect();
    let r = a.add_fonts(paths).unwrap();
    assert_eq!(r["added"], 0);
    assert_eq!(r["failed"].as_array().map(Vec::len), Some(MAX_FONTS_PER_PICK));
    assert_eq!(r["skipped"], 50);
    let msg = a.status_msg.as_ref().map(|(m, _)| m.clone()).unwrap_or_default();
    assert_eq!(msg, "Added 0 fonts; 2000 couldn't be read: f0.ttf, f1.ttf, f2.ttf and 1997 more; 50 skipped (limit 2000)");
}

/// Past three failures the status line names three and counts the rest.
#[test]
fn many_failed_fonts_end_with_a_count() {
    let (mut a, _) = async_app();
    let paths: Vec<String> = (0..5).map(|i| format!("/nonexistent/f{i}.ttf")).collect();
    a.add_fonts(paths).unwrap();
    let msg = a.status_msg.as_ref().map(|(m, _)| m.clone()).unwrap_or_default();
    assert_eq!(msg, "Added 0 fonts; 5 couldn't be read: f0.ttf, f1.ttf, f2.ttf and 2 more");
}

mod link;

/// #5368: a name typed without an extension WordCraft saves is saved in the suggested format, as
/// Word adds .docx, instead of failing (the format is chosen by extension); a template keeps
/// .dotx and an export its own format.
#[test]
fn save_as_adds_the_format_to_a_name_without_one() {
    let dir = scratch("save-as-ext");
    let (mut a, shown) = async_app();
    typed(&mut a);
    for (name, saved) in [("Report", "Report.docx"), ("Report v1.2", "Report v1.2.docx"), ("Notes.", "Notes.docx"), ("Kept.DOCX", "Kept.DOCX")] {
        a.save_as_dialog();
        answer(&shown, Some(&dir.join(name).to_string_lossy()));
        assert_eq!(a.poll_file_dialog().unwrap().unwrap()["saved"], true, "{name}");
        let path = dir.join(saved);
        assert_eq!(a.session.path.as_deref(), Some(path.as_path()), "{name}");
        assert_eq!(saved_text(&path), UNSAVED, "{name}");
    }

    a.services.templates_dir = Some(dir.join("Templates"));
    a.run("ui.saveAsTemplate", json!({})).unwrap();
    answer(&shown, Some(&dir.join("Templates").join("Memo").to_string_lossy()));
    assert_eq!(a.poll_file_dialog().unwrap().unwrap()["saved"], true);
    assert!(dir.join("Templates").join("Memo.dotx").is_file(), "a template stays a template");

    a.export_dialog("pdf");
    answer(&shown, Some(&dir.join("Handout").to_string_lossy()));
    assert!(a.poll_file_dialog().unwrap().is_ok());
    assert!(std::fs::read(dir.join("Handout.pdf")).unwrap().starts_with(b"%PDF"), "an export keeps its format");
    // A name with another document format's extension is still a PDF, named as the built-in
    // browser names it (`print_page::export_name`).
    a.export_dialog("pdf");
    answer(&shown, Some(&dir.join("Flyer.docx").to_string_lossy()));
    assert!(a.poll_file_dialog().unwrap().is_ok());
    assert!(std::fs::read(dir.join("Flyer.pdf")).unwrap().starts_with(b"%PDF"));
    assert!(!dir.join("Flyer.docx").exists(), "no Word file written for a PDF export");
    let _ = std::fs::remove_dir_all(&dir);
}

/// #5368 (review): the system dialog asks only about the name it returns. When the save adds an
/// extension to it and a file of that name exists, the built-in browser asks before replacing
/// it: Cancel leaves the file alone, OK replaces it. A new name is written straight away.
#[test]
fn a_name_the_save_extends_asks_before_replacing_its_file() {
    use crate::file_browser::Step;
    let dir = scratch("save-as-ext-replace");
    let (mut a, shown) = async_app();
    typed(&mut a);
    let target = dir.join("Handout.pdf");
    std::fs::write(&target, b"old").unwrap();
    let export = |a: &mut WordApp| {
        a.export_dialog("pdf");
        answer(&shown, Some(&dir.join("Handout.docx").to_string_lossy()));
        a.poll_file_dialog()
    };
    assert!(export(&mut a).is_none(), "nothing written yet: the question is open");
    assert_eq!(std::fs::read(&target).unwrap(), b"old");
    assert!(a.file_browser.open.is_some(), "the built-in browser asks");
    a.close_file_browser(None);
    assert_eq!(std::fs::read(&target).unwrap(), b"old", "Cancel keeps the file");
    assert!(export(&mut a).is_none());
    let step = a.file_browser.open.as_mut().map(|b| b.accept());
    assert_eq!(step, Some(Step::Pick(target.clone())), "OK on the name asked about replaces it");
    a.close_file_browser(Some(target.clone()));
    assert!(std::fs::read(&target).unwrap().starts_with(b"%PDF"), "replaced by the export");
    // A name whose extended form doesn't exist yet: no question.
    a.export_dialog("pdf");
    answer(&shown, Some(&dir.join("Fresh.docx").to_string_lossy()));
    assert!(a.poll_file_dialog().is_some_and(|r| r.is_ok()));
    assert!(std::fs::read(dir.join("Fresh.pdf")).unwrap().starts_with(b"%PDF"));
    assert!(a.file_browser.open.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

/// #1399: the Save dialog's type list has one named entry per format, the suggested one first,
/// every savable extension exactly once.
#[test]
fn save_dialog_lists_one_named_type_per_format() {
    let filters = save_filters("report.odt");
    assert_eq!(filters.len(), wordcraft_engine::io::SAVE_EXTS.len());
    assert_eq!(filters[0].1, vec!["odt".to_string()]);
    assert!(filters[0].0.contains("OpenDocument"), "{}", filters[0].0);
    let all: Vec<&String> = filters.iter().flat_map(|(_, e)| e).collect();
    for e in wordcraft_engine::io::SAVE_EXTS {
        assert_eq!(all.iter().filter(|x| x.as_str() == *e).count(), 1, "{e}");
    }
    let aliases = |e: &str| wordcraft_engine::io::SAVE_ALIASES.iter().filter(|(_, f)| *f == e).count();
    assert!(filters.iter().all(|(l, e)| !l.trim().is_empty() && e.len() == 1 + aliases(&e[0])));
    let mut labels: Vec<&String> = filters.iter().map(|(l, _)| l).collect();
    labels.sort();
    labels.dedup();
    assert_eq!(labels.len(), filters.len(), "labels are distinct");
    // Unknown names fall back to Word's format first.
    assert_eq!(save_filters("no extension")[0].1, vec!["docx".to_string()]);
    // A Single File Web Page is one entry for .mht and .mhtml, the suggested one first.
    let s = |v: &[&str]| v.iter().map(|e| (*e).to_string()).collect::<Vec<_>>();
    assert_eq!(save_filters("page.mht")[0], ("Single File Web Page (*.mht; *.mhtml)".to_string(), s(&["mht", "mhtml"])));
    assert_eq!(save_filters("page.MHTML")[0], ("Single File Web Page (*.mhtml; *.mht)".to_string(), s(&["mhtml", "mht"])));
    assert_eq!(save_filters("report.docx").iter().filter(|(l, _)| l.starts_with("Single File Web Page")).count(), 1);
    // The OpenDocument template and flat file have their own names.
    assert!(save_filters("plan.fodt")[0].0.starts_with("Flat OpenDocument Text"));
    assert!(save_filters("form.ott")[0].0.starts_with("OpenDocument Text Template"));
}

/// #689: the Save dialog's default extension is the suggested name's own format, so a file
/// name the user types without one is saved in the document's format instead of coming back
/// bare and failing.
#[test]
fn save_dialog_defaults_to_the_suggested_format() {
    assert_eq!(save_exts("novel.docx")[0], "docx");
    assert_eq!(save_exts("report.odt")[0], "odt");
    assert_eq!(save_exts("annual report.pdf")[0], "pdf");
    assert_eq!(save_exts("notes.md")[0], "md");
    assert_eq!(save_exts("notes.markdown")[0], "md");
    // A suggested name always has an extension; anything unreadable falls back to Word's.
    assert_eq!(save_exts("no extension")[0], "docx");
    assert_eq!(save_exts("mystery.rtf2")[0], "docx");
    // Every savable format is still offered, once.
    let exts = save_exts("novel.docx");
    assert!(wordcraft_engine::io::SAVE_EXTS.iter().all(|e| exts.iter().any(|x| x == e)));
    assert_eq!(exts.len(), wordcraft_engine::io::SAVE_EXTS.len());
}

/// A Single File Web Page's second extension is one WordCraft saves, as each format's own
/// is, so the Linux portal's Save dialog keeps a typed `.mhtml` and replaces one it opened
/// with (`portal_save::with_chosen_type`); other extensions aren't.
#[test]
fn every_extension_a_format_saves_under_counts_as_saved() {
    assert!(wordcraft_engine::io::SAVE_EXTS.iter().all(|e| is_saved_ext(e)));
    assert!(is_saved_ext("mhtml"));
    for other in ["2024", "rtf2", "htm", ""] {
        assert!(!is_saved_ext(other), "{other}");
    }
}
