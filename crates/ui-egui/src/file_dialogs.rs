//! File dialogs (Open, Save As, Export, Insert/Change Picture) that don't freeze the window (#94).
//!
//! A host with [`Services::file_dialog`](crate::Services::file_dialog) shows the native dialog
//! without blocking the UI thread and sends the answer back later; [`WordApp::logic`] picks it up
//! on a later frame and finishes what the dialog was for (open the file, save and carry on with a
//! pending New/Open/Close, export, insert the picture). A host with only the blocking
//! `pick_open` / `pick_save` gets the same follow-up straight away. One dialog at a time: asking
//! for another while one is open does nothing.
//!
//! When the host can't show a system dialog at all (a Linux desktop with neither a file chooser
//! portal nor zenity, #576) it answers with an error, and the app finishes the job in its own
//! [`file_browser`](crate::file_browser) instead.

use std::sync::mpsc::{Receiver, TryRecvError};

use serde_json::{Value, json};

use crate::WordApp;

/// A file dialog the app asks the host to show ([`Services::file_dialog`](crate::Services::file_dialog)).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileDialogRequest {
    /// Pick a file to open; `purpose` says what for (`document`, `picture`, `recipients`, `font`,
    /// `sources`), as for `pick_open`.
    Open { purpose: String },
    /// Pick one or more files (Add Font…); the answer lists every one picked.
    OpenMany { purpose: String },
    /// Pick a path to save to, given a suggested file name and, if it matters, the folder to
    /// start in (Save as Word Template starts in the user templates folder, #2852).
    Save { name: String, dir: Option<String> },
}

/// The host's answer to a [`FileDialogRequest`]: the picked paths (one for everything but
/// [`FileDialogRequest::OpenMany`]), empty when the user cancelled, or an error when no system
/// dialog could be shown (the app then shows its own).
pub type FileDialogAnswer = Result<Vec<String>, String>;

/// Most font files one Add Font pick tries; the rest of a bigger selection is skipped.
const MAX_FONTS_PER_PICK: usize = 2000;

const PICTURES: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp", "wmf", "emf"];
const DOCUMENTS: &[&str] =
    &["docx", "docm", "dotx", "dotm", "doc", "dot", "odt", "ott", "fodt", "rtf", "txt", "md", "html", "htm", "mht", "mhtml", "tex", "json", "xml"];

/// The file types Open offers, as (label, extensions; `*` is any file): pictures for Insert/Change
/// Picture, recipient lists for Select Recipients › Use an Existing List…, documents otherwise.
/// The host's system dialog and the built-in browser offer the same.
pub fn open_filters(purpose: &str) -> &'static [(&'static str, &'static [&'static str])] {
    match purpose {
        "picture" => &[("Pictures", PICTURES)],
        "font" => &[("Fonts", wordcraft_fonts::FONT_FILE_EXTS)],
        "sources" => &[("Word sources", &["xml"]), ("All files", &["*"])],
        "recipients" => &[("Recipient lists", wordcraft_engine::cmd::mailings::RECIPIENT_EXTENSIONS), ("All files", &["*"])],
        "theme" => &[("Theme files", &["thmx"]), ("Documents", &["docx", "docm", "dotx", "dotm"]), ("All files", &["*"])],
        _ => &[("Documents", DOCUMENTS), ("Word document", &["docx"]), ("All files", &["*"])],
    }
}

/// The suggested name's extension, lower case, when the engine saves it (a format's own
/// extension or one of its [`wordcraft_engine::io::SAVE_ALIASES`]).
fn suggested_ext(name: &str) -> Option<String> {
    std::path::Path::new(name)
        .extension()
        .and_then(std::ffi::OsStr::to_str)
        .map(str::to_ascii_lowercase)
        // A .markdown file is under Markdown's one entry in the list.
        .map(|e| if e == "markdown" { "md".to_string() } else { e })
        .filter(|e| is_saved_ext(e))
}

/// Whether `ext` (lower case) is an extension the engine saves: a format's own extension or one
/// of its [`wordcraft_engine::io::SAVE_ALIASES`].
pub fn is_saved_ext(ext: &str) -> bool {
    wordcraft_engine::io::SAVE_EXTS.contains(&ext) || wordcraft_engine::io::SAVE_ALIASES.iter().any(|(alias, _)| *alias == ext)
}

/// The format a saved extension belongs to: an alias's format, else the extension itself.
fn format_of(ext: &str) -> &str {
    wordcraft_engine::io::SAVE_ALIASES.iter().find(|(alias, _)| *alias == ext).map_or(ext, |(_, format)| format)
}

/// The file types Save As offers: every format the engine saves, with the suggested name's own
/// format first. rfd makes a filter's first extension the dialog's default, which the Windows,
/// macOS and Linux panels append to a file name the user typed without one; with no filter at
/// all the name came back bare and the save failed, since the format is chosen by extension
/// (#689). The built-in browser lists them too (#5368).
pub(crate) fn save_exts(name: &str) -> Vec<String> {
    let suggested = suggested_ext(name).map(|e| format_of(&e).to_string()).unwrap_or_else(|| "docx".to_string());
    let mut exts: Vec<String> = Vec::with_capacity(wordcraft_engine::io::SAVE_EXTS.len());
    exts.push(suggested.clone());
    exts.extend(wordcraft_engine::io::SAVE_EXTS.iter().filter(|e| **e != suggested).map(|e| (*e).to_string()));
    exts
}

/// The "Save as type" list (#1399): one named entry per format, the suggested one first (see
/// [`save_exts`] for why the order matters).
///
/// On Linux and the BSDs, the app asks the desktop portal directly over D-Bus and gives a name
/// the dialog left alone the chosen type's extension (#6180). When falling back to `rfd`, the
/// extension in the name wins, as `rfd` doesn't report which entry the user picked.
///
/// A format saved under more than one extension (Single File Web Page: `.mht`, `.mhtml`) is one
/// entry listing them all, the suggested name's own first so the dialog keeps it.
pub fn save_filters(name: &str) -> Vec<(String, Vec<String>)> {
    let suggested = suggested_ext(name);
    save_exts(name)
        .into_iter()
        .map(|format| {
            let mut exts = vec![format.clone()];
            exts.extend(wordcraft_engine::io::SAVE_ALIASES.iter().filter(|(_, f)| *f == format).map(|(alias, _)| (*alias).to_string()));
            if let Some(i) = suggested.as_ref().and_then(|s| exts.iter().position(|e| e == s)) {
                let own = exts.remove(i);
                exts.insert(0, own);
            }
            let patterns: Vec<String> = exts.iter().map(|e| format!("*.{e}")).collect();
            (format!("{} ({})", format_name(&format), patterns.join("; ")), exts)
        })
        .collect()
}

/// A readable name for a save format's extension.
pub(crate) fn format_name(ext: &str) -> String {
    match ext {
        "docx" => "Word Document".into(),
        "docm" => "Word Macro-Enabled Document".into(),
        "dotx" => "Word Template".into(),
        "dotm" => "Word Macro-Enabled Template".into(),
        "pdf" => "PDF".into(),
        "txt" => "Plain Text".into(),
        "md" => "Markdown".into(),
        "html" => "Web Page".into(),
        "mht" | "mhtml" => "Single File Web Page".into(),
        "rtf" => "Rich Text Format".into(),
        "odt" => "OpenDocument Text".into(),
        "ott" => "OpenDocument Text Template".into(),
        "fodt" => "Flat OpenDocument Text".into(),
        "tex" => "LaTeX".into(),
        "png" => "PNG Image".into(),
        "json" => "JSON".into(),
        "xml" => "XML".into(),
        other => other.to_ascii_uppercase(),
    }
}

/// The shape a pending Shape Fill › Picture is for: its document, position and content, so a
/// replaced shape at the same place isn't taken for it.
pub(crate) type FillTarget = (u64, wordcraft_doc::Pos, wordcraft_doc::para::InlineObject);

/// What to do with the path picked in a dialog.
pub(crate) enum AfterPick {
    /// Open the picked document from the window showing `document` ([`WordApp::open_file`]).
    OpenDocument { document: u64 },
    /// Insert the picked document's text into the document that requested it (#4721); with
    /// `link`, as an INCLUDETEXT field (Insert as Link).
    #[cfg(not(target_arch = "wasm32"))]
    TextFromFile { document: u64, link: bool },
    /// Insert the picked picture, or replace the pending Change Picture target.
    Picture,
    /// Insert the picked document's text at the caret (Insert › Object, #4843).
    Object,
    /// Put the picked picture into the open Fill Effects dialog's draft, as a texture (tiled) or
    /// a picture (stretched); dropped when the dialog was closed meanwhile.
    PageFill { texture: bool },
    /// Fill the shape that was selected when the dialog opened with the picked picture (Shape
    /// Fill › Picture): the document's identity, the shape's position and the shape itself, checked again on return.
    FillPicture { target: Option<Box<FillTarget>> },
    /// Save the document there, then carry on. A name with no extension WordCraft saves gets
    /// `ext`, the suggested name's (#5368).
    SaveAs { after: AfterSave, document: u64, ext: String },
    /// Save a copy there in this format (`pdf`, `docx`, `png`…).
    Export { ext: String },
    /// Write the selected picture's original bytes there (Save as Picture…).
    SavePicture,
    /// Write the PDF of these print settings there (File › Print › Save these pages as PDF).
    PrintPdf { settings: Value },
    /// Load the picked CSV/TSV/text file or spreadsheet as the mail-merge recipients (#240, #334).
    Recipients,
    /// Add every picked font file (#582, #1789).
    Font,
    /// Import the picked Word bibliography file (`b:Sources`: Word's `Sources.xml`) into the
    /// document through Manage Sources (#2640).
    #[cfg(not(target_arch = "wasm32"))]
    Sources,
    /// Mark index entries from a concordance document.
    #[cfg(not(target_arch = "wasm32"))]
    AutoMark,
    /// Hand the picked path to the open dialog (`WordApp::dialog_pick`): Templates and Add-ins,
    /// Organizer (#377).
    ForDialog,
    /// Put the picked document into the Compare dialog (original or revised, #412).
    ComparePath { revised: bool },
    /// Save the current theme there (`save`), or apply the theme of the picked file (#1869).
    Theme { save: bool },
}

impl AfterPick {
    /// Save As for `document`, suggested as `name`: its extension is the format a name typed
    /// without one is saved in (`.docx` when it has none).
    pub(crate) fn save_as(after: AfterSave, document: u64, name: &str) -> Self {
        let ext = std::path::Path::new(name).extension().and_then(std::ffi::OsStr::to_str).filter(|e| !e.is_empty()).unwrap_or("docx");
        AfterPick::SaveAs { after, document, ext: ext.to_ascii_lowercase() }
    }

    /// The path a save or export writes for the `path` picked (#5368): Save As adds the format's
    /// extension to a name with none it saves; an export names the file as the built-in browser
    /// does (`print_page::export_name`: its format's extension replaces a known document one and
    /// is added to any other); Print's Save as PDF adds `.pdf` to a name without it, as
    /// `file.printPdf` does. Applied before asking to replace a file too, so the file asked about
    /// is the one written.
    pub(crate) fn written_path(&self, path: &str) -> String {
        match self {
            AfterPick::SaveAs { ext, .. } => wordcraft_engine::io::with_save_ext(path, ext),
            AfterPick::Export { ext } => crate::print_page::export_name(path, ext),
            AfterPick::PrintPdf { .. } => wordcraft_engine::io::with_export_ext(path, "pdf"),
            _ => path.to_string(),
        }
    }
}

/// What to do once Save As has written the document.
pub(crate) enum AfterSave {
    Nothing,
    /// The AutoSave switch asked for the save: turn AutoSave on.
    AutoSave,
    /// "Save changes?" answered Save: run the command it held back (New, Open, Close…), as long as
    /// the document is safely written and is still the one the prompt asked about.
    Continue {
        then: String,
        params: Value,
        document: u64,
    },
}

/// A dialog the host is showing; the answer arrives on `rx` (`None`: cancelled).
pub(crate) struct PendingDialog {
    rx: Receiver<FileDialogAnswer>,
    req: FileDialogRequest,
    after: AfterPick,
}

/// How asking for a file went.
pub(crate) enum Asked {
    /// Another file dialog is still open; nothing happened.
    Busy,
    /// The host shows the dialog; the answer is handled on a later frame.
    Pending,
    /// The host answered straight away and the follow-up ran.
    Done(Result<Value, String>),
}

impl WordApp {
    /// Whether a file dialog is open (its answer hasn't arrived yet), the host's or the built-in one.
    pub fn file_dialog_open(&self) -> bool {
        self.file_dialog.is_some() || self.file_browser_open()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn file_browser_open(&self) -> bool {
        self.file_browser.open.is_some()
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn file_browser_open(&self) -> bool {
        false
    }

    /// Ask the host for a file and do `after` with the answer: now for a blocking dialog, on a
    /// later frame for an asynchronous one. Ignored while another dialog is open.
    pub(crate) fn ask_file(&mut self, req: FileDialogRequest, after: AfterPick) -> Asked {
        if self.file_dialog_open() {
            log::debug!("file dialog already open; ignoring {req:?}");
            self.status(tl!("A file dialog is already open."));
            return Asked::Busy;
        }
        if let Some(show) = &self.services.file_dialog {
            let rx = show(req.clone());
            self.file_dialog = Some(PendingDialog { rx, req, after });
            // A host that answered at once (or failed to show anything) is handled right away.
            return self.poll_file_dialog().map_or(Asked::Pending, Asked::Done);
        }
        let picked = match &req {
            FileDialogRequest::Open { purpose } | FileDialogRequest::OpenMany { purpose } => {
                self.services.pick_open.as_ref().and_then(|f| f(purpose))
            }
            FileDialogRequest::Save { name, .. } => self.services.pick_save.as_ref().and_then(|f| f(name)),
        };
        self.finish_system_pick(req, after, picked.into_iter().collect()).map_or(Asked::Pending, Asked::Done)
    }

    /// Pick up the answer of an open file dialog, if it has arrived (every frame, from `logic`),
    /// and finish what it was for. `None` while there is nothing to finish.
    pub(crate) fn poll_file_dialog(&mut self) -> Option<Result<Value, String>> {
        let answer = match self.file_dialog.as_ref().map(|d| d.rx.try_recv()) {
            None | Some(Err(TryRecvError::Empty)) => return None,
            Some(Ok(answer)) => answer,
            // The host dropped the dialog without an answer: as good as cancelled.
            Some(Err(TryRecvError::Disconnected)) => Ok(Vec::new()),
        };
        let d = self.file_dialog.take()?;
        match answer {
            Ok(picked) => self.finish_system_pick(d.req, d.after, picked),
            Err(reason) => {
                log::warn!("no system file dialog ({reason}); showing the built-in file browser");
                self.dialog_unavailable(d.req, d.after)
            }
        }
    }

    /// Treat the system dialog the host is showing as cancelled, e.g. one that never showed up;
    /// returns the format of the export it was for, if any.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn give_up_file_dialog(&mut self) -> Option<String> {
        if let Some(cancel) = &self.services.cancel_file_dialog {
            cancel();
        }
        let d = self.file_dialog.take()?;
        let export = if let AfterPick::Export { ext } = &d.after { Some(ext.clone()) } else { None };
        let _ = self.finish_pick(d.after, None);
        export
    }

    /// The host couldn't show a system dialog (#576): ask in the built-in browser instead, which
    /// finishes the job later. `None` while it is open.
    #[cfg(not(target_arch = "wasm32"))]
    fn dialog_unavailable(&mut self, req: FileDialogRequest, after: AfterPick) -> Option<Result<Value, String>> {
        self.show_file_browser(req, after, true);
        None
    }

    /// The browser has no built-in file browser (it can't list the user's folders): cancelled.
    #[cfg(target_arch = "wasm32")]
    fn dialog_unavailable(&mut self, _req: FileDialogRequest, after: AfterPick) -> Option<Result<Value, String>> {
        Some(self.finish_pick(after, None))
    }

    /// Finish what the system dialog was for with its answer. A save or export that writes another
    /// name than the one picked (its extension added, #5368) asks first when a file of that name
    /// exists: the system dialog only asked about the name it returned. `None` while that
    /// question is open in the built-in browser.
    fn finish_system_pick(&mut self, req: FileDialogRequest, after: AfterPick, picked: Vec<String>) -> Option<Result<Value, String>> {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(p) = picked.first() {
            let written = after.written_path(p);
            if written != *p && std::path::Path::new(&written).exists() {
                self.confirm_replace(req, after, std::path::PathBuf::from(written));
                return None;
            }
        }
        #[cfg(target_arch = "wasm32")]
        let _ = req;
        Some(self.finish_picks(after, picked))
    }

    /// Do what the dialog was for with the picked paths (none: the user cancelled). Only Add Font
    /// takes more than one; the others use the first.
    fn finish_picks(&mut self, after: AfterPick, picked: Vec<String>) -> Result<Value, String> {
        match after {
            AfterPick::Font if !picked.is_empty() => self.add_fonts(picked),
            after => self.finish_pick(after, picked.into_iter().next()),
        }
    }

    /// Add each picked font file, going on past the ones that fail, and say how it went in one
    /// status line (#1789). One file keeps `font.add`'s own result and message.
    fn add_fonts(&mut self, mut paths: Vec<String>) -> Result<Value, String> {
        if paths.len() == 1 {
            return self.run("font.add", json!({"path": paths.remove(0)}));
        }
        let skipped = paths.len().saturating_sub(MAX_FONTS_PER_PICK);
        paths.truncate(MAX_FONTS_PER_PICK);
        let (mut added, mut failed) = (0usize, Vec::new());
        for path in paths {
            match self.run("font.add", json!({"path": path})) {
                Ok(_) => added += 1,
                Err(e) => {
                    log::warn!("couldn't add font {path}: {e}");
                    let name = std::path::Path::new(&path).file_name().map_or(path.clone(), |n| n.to_string_lossy().into_owned());
                    failed.push(name);
                }
            }
        }
        let n = added.to_string();
        let mut msg = if added == 1 { tl!("Added 1 font").to_string() } else { crate::i18n::fmt(tl!("Added {n} fonts"), &[("n", &n)]) };
        if !failed.is_empty() {
            let count = failed.len().to_string();
            let mut names = failed.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
            if failed.len() > 3 {
                let more = (failed.len() - 3).to_string();
                names = crate::i18n::fmt(tl!("{names} and {n} more"), &[("names", &names), ("n", &more)]);
            }
            msg = crate::i18n::fmt(tl!("{added}; {count} couldn't be read: {names}"), &[("added", &msg), ("count", &count), ("names", &names)]);
        }
        if skipped > 0 {
            let (n, max) = (skipped.to_string(), MAX_FONTS_PER_PICK.to_string());
            msg = crate::i18n::fmt(tl!("{added}; {n} skipped (limit {max})"), &[("added", &msg), ("n", &n), ("max", &max)]);
        }
        self.status(msg);
        Ok(json!({"added": added, "failed": failed, "skipped": skipped}))
    }

    /// Do what the dialog was for with the picked path (`None`: the user cancelled).
    pub(crate) fn finish_pick(&mut self, after: AfterPick, picked: Option<String>) -> Result<Value, String> {
        // An export names its file itself, below, and won't replace a file under a new name.
        let picked = if matches!(after, AfterPick::Export { .. }) { picked } else { picked.map(|p| after.written_path(&p)) };
        match after {
            #[cfg(not(target_arch = "wasm32"))]
            AfterPick::TextFromFile { document, link } => {
                let Some(path) = picked else { return Ok(json!({"cancelled": true})) };
                if !self.has_document() || self.session.document_id() != document {
                    return Ok(json!({"cancelled": true}));
                }
                let params = if link { json!({"path": path, "link": true}) } else { json!({"path": path}) };
                self.run("insert.textFromFile", params)
            }
            AfterPick::OpenDocument { document } => {
                let Some(path) = picked else { return Ok(json!({"cancelled": true})) };
                let r = self.open_file(&path, Some(document));
                self.ui.backstage = false;
                r
            }
            AfterPick::Picture => {
                let Some(path) = picked else {
                    self.change_picture_target = None;
                    return Ok(json!({"cancelled": true}));
                };
                self.insert_or_change_picture(json!({"path": path}))
            }
            AfterPick::PageFill { texture } => {
                let Some(path) = picked else { return Ok(json!({"cancelled": true})) };
                if crate::format_background::take_picked(self, &path, texture) {
                    return Ok(json!({"applied": true}));
                }
                // The dialog is drawing (a blocking host answered while it asked) or was closed:
                // it takes the path from this answer, or nobody does and the pick is dropped.
                Ok(json!({"picked": path}))
            }
            AfterPick::Object => {
                let Some(path) = picked else { return Ok(json!({"cancelled": true})) };
                // Insert › Object inserts the picked document's text: one command, one undo step.
                self.run("insert.textFromFile", json!({"path": path}))
            }
            AfterPick::FillPicture { target } => {
                let Some(path) = picked else { return Ok(json!({"cancelled": true})) };
                // The selection (or document) may have changed while the dialog was open.
                if target != self.selected_shape_target() {
                    return Ok(json!({"cancelled": true}));
                }
                self.run("shape.fill", json!({"picture": {"path": path}}))
            }
            AfterPick::Font => {
                let Some(path) = picked else { return Ok(json!({"cancelled": true})) };
                self.add_fonts(vec![path])
            }
            #[cfg(not(target_arch = "wasm32"))]
            AfterPick::Sources => {
                let Some(path) = picked else { return Ok(json!({"cancelled": true})) };
                let before = self.session.doc.sources.len();
                let r = self.run("references.sources", json!({"import": path}));
                if r.is_ok() {
                    let added = self.session.doc.sources.len().saturating_sub(before);
                    let msg = match added {
                        0 => tl!("No new sources in that file").to_string(),
                        1 => tl!("Imported 1 source").to_string(),
                        n => crate::i18n::fmt(tl!("Imported {n} sources"), &[("n", &n.to_string())]),
                    };
                    self.status(msg);
                }
                r
            }
            #[cfg(not(target_arch = "wasm32"))]
            AfterPick::AutoMark => {
                let Some(path) = picked else { return Ok(json!({"cancelled": true})) };
                let r = self.run("references.autoMark", json!({"path": path}));
                match &r {
                    Ok(v) => self.status(crate::i18n::fmt(
                        tl!("{n} entries marked."),
                        &[("n", &v.get("marked").and_then(Value::as_u64).unwrap_or(0).to_string())],
                    )),
                    Err(e) => self.status(e.clone()),
                }
                r
            }
            AfterPick::ForDialog => {
                let picked = picked.filter(|p| !p.is_empty());
                let r = json!({"picked": picked});
                self.dialog_pick = picked;
                Ok(r)
            }
            AfterPick::Recipients => {
                let Some(path) = picked else { return Ok(json!({"cancelled": true})) };
                self.load_recipients(json!({"path": path}))
            }
            AfterPick::Theme { save } => {
                let Some(path) = picked else { return Ok(json!({"cancelled": true})) };
                self.run(if save { "design.saveTheme" } else { "design.openTheme" }, json!({"path": path}))
            }
            AfterPick::ComparePath { revised } => {
                let Some(path) = picked else { return Ok(json!({"cancelled": true})) };
                crate::dialogs_review::set_compare_path(self, revised, path);
                Ok(json!({"picked": true}))
            }
            AfterPick::Export { ext } => {
                let Some(mut path) = picked else {
                    // Cancelled: an earlier refusal is not news any more.
                    self.clear_export_error();
                    return Ok(json!({"cancelled": true}));
                };
                // A system Save dialog lets the user type any name, and the engine picks the format
                // by the extension (an explicit format only for an .xml path): the file is named as
                // the built-in browser names it (`notes.docx` as PDF is `notes.pdf`, `notes.v2`
                // `notes.v2.pdf`, #5368). A file of that name the dialog never confirmed isn't
                // replaced (the system dialog's answer asks first, `finish_system_pick`).
                let named = crate::print_page::export_name(&path, &ext);
                if named != path {
                    path = named;
                    if std::path::Path::new(&path).exists() {
                        // Callers drop the result, so say it where the person sees it.
                        return Err(self.fail_export(format!("{path} already exists; choose another name")));
                    }
                }
                let r = if ext == "png" {
                    self.run("file.exportPng", json!({"path": path}))
                } else if ext == "xml" || ext == crate::print_page::EXPORT_WORD_2003 {
                    // Word XML even over a Word 2003 XML file, which a save by path would keep.
                    let format = if ext == "xml" { wordcraft_engine::cmd::file::FORMAT_FLAT_OPC } else { crate::print_page::EXPORT_WORD_2003 };
                    self.run("file.saveAs", json!({"path": path, "format": format}))
                } else {
                    self.run("file.saveAs", json!({"path": path}))
                };
                match &r {
                    Ok(_) => {
                        self.clear_export_error();
                        self.status(crate::i18n::fmt(tl!("Exported {path}"), &[("path", &crate::i18n::isolate_path(&path))]));
                    }
                    Err(e) => {
                        self.fail_export(e.clone());
                    }
                }
                r
            }
            AfterPick::SavePicture => {
                let Some(path) = picked else { return Ok(json!({"cancelled": true})) };
                let r = self.run("picture.saveAs", json!({"path": path}));
                if let Ok(v) = &r
                    && let Some(saved) = v.get("path").and_then(Value::as_str)
                {
                    self.status(crate::i18n::fmt(tl!("Saved {path}"), &[("path", &crate::i18n::isolate_path(saved))]));
                }
                r
            }
            AfterPick::PrintPdf { settings } => {
                let Some(path) = picked else { return Ok(json!({"cancelled": true})) };
                let mut params = settings;
                params["path"] = json!(path);
                let r = self.run("file.printPdf", params);
                if r.is_ok() {
                    self.status(crate::i18n::fmt(tl!("Exported {path}"), &[("path", &crate::i18n::isolate_path(&path))]));
                }
                r
            }
            AfterPick::SaveAs { after, document, .. } => {
                // The document it was for may wait behind another one: it is shown and saved.
                if document != self.session.document_id() {
                    if !self.session.is_open(document) {
                        return Err("the document for this save has been closed".into());
                    }
                    self.show_document(document)?;
                }
                // The save's error, kept for the Save Changes prompt to explain (#1445). A plain
                // Save As (Backstage's Browse…, AutoSave) has no prompt to carry it to, so it was
                // otherwise dropped: a failed write (no permission, disk full, a bad path) left the
                // Save As page sitting there with nothing to say why, since its own render loop
                // skips the status bar while Backstage is open. `fail_save_as` reaches both.
                let result = picked.map(|path| self.run("file.save", json!({"path": path})));
                let saved = matches!(&result, Some(Ok(v)) if v.get("saved").and_then(Value::as_bool) == Some(true) || v.get("downloaded").is_some());
                if saved {
                    self.ui.backstage = false;
                    self.canvas.want_focus = true;
                    self.clear_save_as_error();
                }
                match after {
                    AfterSave::Nothing => {
                        if let Some(Err(error)) = &result {
                            self.fail_save_as(error);
                        }
                        Ok(json!({"saved": saved}))
                    }
                    AfterSave::AutoSave => {
                        if saved {
                            self.autosave_choice = None;
                            self.autosave = true;
                            self.session.autosave = true;
                        } else if let Some(Err(error)) = &result {
                            self.fail_save_as(error);
                        }
                        Ok(json!({"saved": saved}))
                    }
                    AfterSave::Continue { then, params, document } => {
                        if let Some(Err(error)) = result {
                            return Err(self.save_failed(&error, then, params, document));
                        }
                        // A plain-text copy asks for its encoding first (File Conversion); it never
                        // keeps everything, so what was held back can't go on either way.
                        let converting = matches!(&result, Some(Ok(v)) if v.get("pending").and_then(Value::as_str) == Some("fileConversion"));
                        if !self.safely_saved(saved || converting) || document != self.session.document_id() {
                            return Ok(json!({"done": false}));
                        }
                        self.execute_held_back(&then, params).map(|r| json!({"done": true, "result": r}))
                    }
                }
            }
        }
    }

    /// Ask where to save, then save there (File › Save As).
    pub fn save_as_dialog(&mut self) {
        let _ = self.save_as(AfterSave::Nothing);
    }

    /// A plain Save As (Backstage's Browse…, AutoSave) failed to write: say so on the status bar,
    /// and, if the Save As page is what's showing, there too — its own render loop skips the
    /// status bar while Backstage is open, so that page was otherwise left with nothing to explain
    /// a failed write (no permission, disk full, a bad path).
    fn fail_save_as(&mut self, error: &str) {
        self.status(error.to_string());
        if let Some(ctx) = self.ctx.clone() {
            ctx.data_mut(|d| d.insert_temp(crate::backstage::save_as_error_id(), error.to_string()));
        }
    }

    /// An export failed or was refused: say so on the status bar and, for the Export page,
    /// there too, since Backstage's render loop skips the status bar (callers drop the result).
    fn fail_export(&mut self, error: String) -> String {
        self.status(error.clone());
        self.export_error = error.clone();
        error
    }

    fn clear_export_error(&mut self) {
        self.export_error.clear();
    }

    /// Drop a Save As page error once a later attempt has actually saved.
    fn clear_save_as_error(&mut self) {
        if let Some(ctx) = self.ctx.clone() {
            crate::backstage::forget_save_as_error(&ctx);
        }
    }

    /// Ask where to save, save there, then do `after`.
    pub(crate) fn save_as(&mut self, after: AfterSave) -> Asked {
        let (name, dir) = self.save_as_request();
        let after = AfterPick::save_as(after, self.session.document_id(), &name);
        self.ask_file(FileDialogRequest::Save { name, dir }, after)
    }

    /// What Save As offers: the name (whose type comes first in the type list) and the folder to
    /// start in. Browse… and `ui.fileBrowser` with `purpose="save"` ask the same.
    pub(crate) fn save_as_request(&self) -> (String, Option<String>) {
        // A document saved in this window is offered that file's name and type again (#7772): its
        // own file (a .txt saved, where one merely opened is offered .docx), or, with no file of
        // its own, the copy it was saved as, in the copy's folder. A copy saved from a document
        // with a file of its own leaves Save As on that file.
        let own = self.session.path.as_deref();
        let written = self.last_saved.as_deref().filter(|p| own.is_none_or(|o| o == *p));
        let written_name = written.and_then(std::path::Path::file_name).map(|n| n.to_string_lossy().into_owned());
        let name = written_name.unwrap_or_else(|| self.default_save_name());
        // Start in the open file's folder (#4143), or the copy's; a document never saved has
        // none. A path opened as `one.docx` has an empty parent, so it's made absolute first.
        let dir = own.or(written).and_then(|p| std::path::absolute(p).ok()).and_then(|p| p.parent().map(|d| d.to_string_lossy().into_owned()));
        (name, dir)
    }

    /// The user templates folder (#2852): the one File › Options names, else the app's own.
    /// `None` on the web, which has no folders.
    pub fn user_templates_dir(&self) -> Option<std::path::PathBuf> {
        // The saved folder is checked again (the settings file may have been edited, the folder
        // removed): a network folder is never looked at, and one that's gone gives way to the
        // app's own.
        let saved = self.session.prefs.user_templates_folder.as_deref().map(str::trim).filter(|f| !f.is_empty());
        match saved {
            Some(f) if wordcraft_engine::cmd::user_templates::check_dir(f).is_ok() && std::path::Path::new(f).is_dir() => {
                Some(std::path::PathBuf::from(f))
            }
            Some(f) => {
                log::debug!("user templates folder {f:?} isn't usable; using the app's own");
                self.services.templates_dir.clone()
            }
            None => self.services.templates_dir.clone(),
        }
    }

    /// File › Save As › Save as Word Template (#2852): ask where to save a `.dotx`, starting in
    /// the user templates folder (the app's own is made on first use), then save there as Save As
    /// does. Returns the folder the dialog starts in.
    pub(crate) fn save_as_template_dialog(&mut self) -> Option<String> {
        let dir = self.user_templates_dir();
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(d) = &dir
            && !d.is_dir()
            && let Err(e) = std::fs::create_dir_all(d)
        {
            log::warn!("couldn't make the templates folder {}: {e}", d.display());
        }
        let dir = dir.filter(|d| d.is_dir()).map(|d| d.to_string_lossy().into_owned());
        let name = format!("{}.dotx", self.title_stem());
        let after = AfterPick::save_as(AfterSave::Nothing, self.session.document_id(), &name);
        let _ = self.ask_file(FileDialogRequest::Save { name, dir: dir.clone() }, after);
        dir
    }

    /// File › Export: ask where to save a copy in this format, then write it.
    pub(crate) fn export_dialog(&mut self, ext: &str) {
        let name = format!("{}.{}", self.title_stem(), crate::print_page::export_file_ext(ext));
        // A refusal or failure is reported by `finish_pick` itself (Export page and status bar).
        let _ = self.ask_file(FileDialogRequest::Save { name, dir: None }, AfterPick::Export { ext: ext.to_string() });
    }

    /// Save as Picture…: ask where to save the selected picture, suggesting the document's name
    /// with the picture's own extension, then write the original bytes there.
    pub(crate) fn save_picture_dialog(&mut self) {
        let Some(media) = wordcraft_engine::cmd::objects::save_picture_media(&self.session) else {
            self.status(tl!("Select one picture first."));
            return;
        };
        let ext = media.rsplit_once('.').map(|(_, e)| e).filter(|e| !e.is_empty()).unwrap_or("png");
        let name = format!("{}.{ext}", self.title_stem());
        let _ = self.ask_file(FileDialogRequest::Save { name, dir: None }, AfterPick::SavePicture);
    }

    /// File › Print › Save these pages as PDF: ask where, then write the pages the print
    /// settings choose.
    pub(crate) fn print_pdf_dialog(&mut self) {
        let name = format!("{}.pdf", self.title_stem());
        let settings = self.ui.print.params();
        let _ = self.ask_file(FileDialogRequest::Save { name, dir: None }, AfterPick::PrintPdf { settings });
    }

    pub(crate) fn open_dialog(&mut self) {
        if let Some(f) = &self.services.open_async {
            f("document");
            return;
        }
        let _ =
            self.ask_file(FileDialogRequest::Open { purpose: "document".into() }, AfterPick::OpenDocument { document: self.session.document_id() });
    }

    pub(crate) fn pick_picture(&mut self) {
        if let Some(f) = &self.services.open_async {
            f("picture");
            return;
        }
        let _ = self.ask_file(FileDialogRequest::Open { purpose: "picture".into() }, AfterPick::Picture);
    }

    /// Pick the document whose text Insert › Object inserts (#4843). The web host has no file
    /// system to read it from.
    pub(crate) fn pick_object(&mut self) {
        if self.services.open_async.is_some() {
            self.status(tl!("Insert Object isn't available in the web app."));
            return;
        }
        let _ = self.ask_file(FileDialogRequest::Open { purpose: "object".into() }, AfterPick::Object);
    }

    /// Shape Fill › Picture: pick the picture to fill the selected shape with. The browser has no
    /// paths to hand the command, so it isn't offered there yet.
    pub(crate) fn pick_fill_picture(&mut self) {
        if self.services.open_async.is_some() {
            self.status(tl!("Picture fills aren't available in the browser yet."));
            return;
        }
        let target = self.selected_shape_target();
        let _ = self.ask_file(FileDialogRequest::Open { purpose: "picture".into() }, AfterPick::FillPicture { target });
    }

    /// Which shape is selected, and in which document: what a pending picture fill is bound to.
    fn selected_shape_target(&self) -> Option<Box<FillTarget>> {
        let (pos, shape) = wordcraft_engine::cmd::objects::selected(&self.session)?;
        Some(Box::new((self.session.document_id(), pos, shape)))
    }

    /// Pick a font file to add (Add Font…; web: it arrives through the inbox).
    pub(crate) fn pick_font(&mut self) {
        if let Some(f) = &self.services.open_async {
            f("font");
            return;
        }
        let _ = self.ask_file(FileDialogRequest::OpenMany { purpose: "font".into() }, AfterPick::Font);
    }

    /// Save Current Theme… (`save`) asks where to write the `.thmx`; Browse for Themes… asks for a
    /// theme file or document whose theme to apply (#1869). The browser has neither (its picker
    /// opens what it picks as a document), so there the status bar says so; the ribbon leaves
    /// both out.
    pub(crate) fn pick_theme(&mut self, save: bool) {
        if self.services.open_async.is_some() {
            self.status(tl!("Theme files can't be opened or saved in the browser."));
            return;
        }
        let req = if save {
            // A custom theme's name suggests its file; a built-in's can't be saved over (and a name
            // that makes no file name is no use), so those get Word for Mac's own "Theme1".
            let current = &self.session.doc.settings.theme_name;
            let name = wordcraft_engine::cmd::themes::check_name(current)
                .ok()
                .filter(|n| !wordcraft_engine::cmd::themes::is_builtin(n))
                .unwrap_or_else(|| "Theme1".into());
            FileDialogRequest::Save { name: format!("{name}.thmx"), dir: None }
        } else {
            FileDialogRequest::Open { purpose: "theme".into() }
        };
        let _ = self.ask_file(req, AfterPick::Theme { save });
    }

    /// Request loading local system installed fonts (web: queryLocalFonts).
    pub(crate) fn load_system_fonts(&mut self) {
        if let Some(f) = &self.services.load_system_fonts {
            f();
        } else {
            self.status(tl!("All system fonts are already available."));
        }
    }
}

#[cfg(test)]
mod tests;
