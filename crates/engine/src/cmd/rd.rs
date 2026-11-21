//! RD fields (ECMA-376 §17.16.5.50): a table of contents, an index, a table of authorities or of
//! figures also lists the entries of the documents the body's RD fields name, each with the page
//! number it has in its own document's layout, as in Word.
//!
//! Word's relative-path switch is `\f` ([MS-OI29500] 2.1.494; the standard says `\p`). A relative
//! path is resolved against the folder of the document holding the field, with or without the
//! switch; an absolute one is used as written. Files that are missing, unreadable, too large or
//! in a format we don't open are skipped. RD fields inside a referenced document are not followed.

use wordcraft_doc::{InlineObject, StoryRef};

use super::references::FieldCode;

use crate::Session;

/// The most RD files one update reads.
const MAX_FILES: usize = 64;

/// The paths the body's RD fields name, in body order, resolved against the folder of the
/// document (relative paths are skipped while it has none). At most [`MAX_FILES`].
fn rd_paths(s: &Session) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for path in s.doc.para_paths(StoryRef::Body) {
        let Some(p) = s.doc.para(StoryRef::Body, &path) else { continue };
        for o in &p.objects {
            let InlineObject::Field { instr, .. } = o else { continue };
            let f = FieldCode::parse(instr);
            if f.name != "RD" {
                continue;
            }
            let Some(name) = f.args.first().map(|a| a.trim()).filter(|a| !a.is_empty()) else { continue };
            let named = std::path::Path::new(name);
            let full = if named.is_absolute() {
                named.to_path_buf()
            } else {
                let Some(dir) = s.path.as_deref().and_then(std::path::Path::parent) else { continue };
                dir.join(named)
            };
            out.push(full);
            if out.len() >= MAX_FILES {
                return out;
            }
        }
    }
    out
}

/// Calls `each` with a session on every document the body's RD fields name, in field order: the
/// same file named twice is read twice. Read afresh on every call (nothing is cached).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn each_referenced(s: &Session, mut each: impl FnMut(&mut Session)) {
    for path in rd_paths(s) {
        // Opened as Open opens a path: inside the automation read root, up to its size limit.
        let Ok(doc) = crate::io::open_path(&path) else { continue };
        let mut sub = Session::with_registry(doc, s.registry.clone());
        sub.path = Some(path);
        each(&mut sub);
    }
}

/// On the web files are opened through the browser, never by path: RD fields read nothing.
#[cfg(target_arch = "wasm32")]
pub(crate) fn each_referenced(s: &Session, _each: impl FnMut(&mut Session)) {
    let _ = rd_paths(s);
}
